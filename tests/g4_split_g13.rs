use pareo::config::Scenario;
use pareo::orchestrator::{merge_round, plan_round, rollback_from_round, run_local, run_shard};
use pareo::region::{PlanFile, RegionSpec};
use pareo::trial::read_trials;
use std::fs;
use std::path::{Path, PathBuf};

fn mock_smoke() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json")
}

fn write_list_scenario(dir: &Path) -> PathBuf {
    let mut v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(mock_smoke()).unwrap()).unwrap();
    v["scenario_slug"] = serde_json::json!("mock_list_g4");
    v["max_regions"] = serde_json::json!(4);
    v["explore_fraction"] = serde_json::json!(0.5);
    v["space"]["specs"] = serde_json::json!([
        {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0},
        {"name":"cat","role":"search","mode":"list","values":["a","b","c","d","e","f","g","h"]}
    ]);
    let path = dir.join("mock_list_g4.json");
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path
}

fn load_plan(path: &Path) -> PlanFile {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn round0_binds_list_values_and_shards_respect_them() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_list_scenario(tmp.path());
    let out = tmp.path().join("out");
    plan_round(&scenario, &out, 0, Some(11), false, true).unwrap();
    let plan = load_plan(&out.join("round-0/plan.json"));
    assert_eq!(plan.n_regions, 4);
    let mut covered = Vec::new();
    for region in &plan.regions {
        let bound = region.bound_lists.get("cat").expect("bound cat");
        assert!(!bound.is_empty());
        covered.extend(bound.iter().cloned());
    }
    covered.sort();
    covered.dedup();
    assert_eq!(covered, vec!["a", "b", "c", "d", "e", "f", "g", "h"]);

    for i in 0..plan.n_regions {
        run_shard(&scenario, &out, 0, i, Some(11), true).unwrap();
        let scen = Scenario::load(&scenario).unwrap();
        let trials = read_trials(
            &out.join(format!("round-0/shard-{i}/trials.csv")),
            &scen.objectives,
        )
        .unwrap();
        let allowed = plan.regions[i as usize]
            .bound_lists
            .get("cat")
            .cloned()
            .unwrap();
        for t in trials.iter().filter(|t| t.is_ok() || !t.params.is_empty()) {
            if let Some(v) = t.params.get("cat") {
                assert!(
                    allowed.contains(v),
                    "shard {i} sampled {v} outside {allowed:?}"
                );
            }
        }
    }
}

#[test]
fn refine_keeps_bound_lists_and_split_uses_two_slots() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_list_scenario(tmp.path());
    let out = tmp.path().join("out");
    plan_round(&scenario, &out, 0, Some(5), false, true).unwrap();
    let plan = load_plan(&out.join("round-0/plan.json"));
    for i in 0..plan.n_regions {
        run_shard(&scenario, &out, 0, i, Some(5), true).unwrap();
    }
    merge_round(&scenario, &out, 0, Some(5), true).unwrap();
    let next: PlanFile =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/next_regions.json")).unwrap())
            .unwrap();
    assert!(next.n_regions <= 4);
    let split: Vec<&RegionSpec> = next
        .regions
        .iter()
        .filter(|r| matches!(r.operator, pareo::region::Operator::Split))
        .collect();
    assert!(
        split.len() >= 2,
        "erwartete Split-Kinder, operators={:?}",
        next.regions.iter().map(|r| r.operator).collect::<Vec<_>>()
    );
    assert_eq!(split.len() % 2, 0);
    assert_ne!(split[0].lineage_id, split[1].lineage_id);
    assert!(split[0].parent_region_id.is_some());
    let a = split[0].bound_lists.get("cat").cloned().unwrap_or_default();
    let b = split[1].bound_lists.get("cat").cloned().unwrap_or_default();
    assert!(!a.is_empty() && !b.is_empty());
    assert!(a.iter().all(|v| !b.contains(v)));
    for r in next.regions.iter().filter(|r| {
        matches!(
            r.operator,
            pareo::region::Operator::Refine | pareo::region::Operator::Split
        )
    }) {
        assert!(r.bound_lists.contains_key("cat"));
    }
}

#[test]
fn spaces_without_list_keep_empty_bound_lists() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    plan_round(&mock_smoke(), out, 0, Some(3), false, true).unwrap();
    let plan = load_plan(&out.join("round-0/plan.json"));
    assert!(plan.regions.iter().all(|r| r.bound_lists.is_empty()));
}

#[test]
fn rollback_restores_round0_and_plans_round1() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let scenario = mock_smoke();
    run_local(&scenario, out, 2, Some(42), true).unwrap();
    let before: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("global/archive_meta.json")).unwrap())
            .unwrap();
    assert_eq!(before["last_round_index"], 1);
    let wall_before = before["wall_s"].as_f64().unwrap();

    rollback_from_round(&scenario, out, 0, true).unwrap();
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("global/archive_meta.json")).unwrap())
            .unwrap();
    assert_eq!(meta["last_round_index"], 0);
    assert!(meta["wall_s"].as_f64().unwrap() + 1e-12 >= wall_before);
    assert!(!out.join("round-1").exists());
    assert!(out.join("round-0/next_regions.json").exists());
    let backups: Vec<_> = fs::read_dir(out)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("rollback-backup-0-")
        })
        .collect();
    assert_eq!(backups.len(), 1);
    assert!(backups[0].path().join("round-1").exists());

    plan_round(&scenario, out, 1, Some(42), false, true).unwrap();
    assert!(out.join("round-1/plan.json").exists());
}

#[test]
fn rollback_without_next_regions_aborts() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let err = rollback_from_round(&mock_smoke(), out, 0, true).unwrap_err();
    assert!(err.to_string().contains("next_regions.json"));
}
