use pareo::config::Scenario;
use pareo::orchestrator::{merge_round, plan_round, run_local, run_shard, validate_space};
use pareo::trial::read_trials;
use std::fs;
use std::path::PathBuf;

fn scenario_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json")
}

#[test]
fn validate_space_mock_ok() {
    validate_space(&scenario_path(), false, true).unwrap();
}

#[test]
fn two_mock_rounds_write_archive_front_and_next_regions() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let scenario = scenario_path();
    run_local(&scenario, out, 2, Some(42), true).unwrap();

    assert!(out.join("global/archive.csv").exists());
    assert!(out.join("global/pareto_front_latest.csv").exists());
    assert!(out.join("round-0/next_regions.json").exists());
    assert!(out.join("round-1/next_regions.json").exists());
    assert!(out.join("round-0/merge_meta.json").exists());
    assert!(out.join("round-1/regions.csv").exists());

    let scen = Scenario::load(&scenario).unwrap();
    let archive = read_trials(&out.join("global/archive.csv"), &scen.objectives).unwrap();
    assert!(!archive.is_empty());
    assert!(archive.iter().all(|t| t.is_ok()));
    assert!(archive.iter().all(|t| !t.lineage_id.is_empty()));
    assert!(archive.iter().all(|t| t.scenario_seed == 42));

    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-1/merge_meta.json")).unwrap())
            .unwrap();
    assert!(meta.get("stop_recommended").is_some());
    assert!(meta.get("same_round_hash_collisions").is_some());
}

#[test]
fn incomplete_round_freezes_geometry() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let scenario = scenario_path();
    plan_round(&scenario, out, 0, Some(7), false, true).unwrap();
    run_shard(&scenario, out, 0, 0, Some(7), true).unwrap();
    // shard 1 fehlt absichtlich
    let meta = merge_round(&scenario, out, 0, Some(7), true).unwrap();
    assert!(meta.incomplete_round);
    assert_eq!(meta.missing_shards, vec![1]);
    let next: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/next_regions.json")).unwrap())
            .unwrap();
    assert_eq!(next["n_regions"], 2);
}

#[test]
fn merge_rejects_without_any_shard() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let scenario = scenario_path();
    plan_round(&scenario, out, 0, Some(1), false, true).unwrap();
    let err = merge_round(&scenario, out, 0, Some(1), true).unwrap_err();
    assert!(err.to_string().contains("kein Shard"));
}

#[test]
fn mock_v2_seed_contract_runs_and_logs_eval_seeds() {
    let tmp = tempfile::tempdir().unwrap();
    let mut v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(scenario_path()).unwrap()).unwrap();
    v["scenario_slug"] = serde_json::json!("mock_v2_smoke");
    v["eval"]["repeat_rows"] = serde_json::json!("per_seed");
    v["eval"]["n_repeats"] = serde_json::json!(3);
    v["eval"]["seed_base"] = serde_json::json!(0);
    v["eval"]["args"] = serde_json::json!(["--seed", "{seed}"]);
    v["repeat_aggregation"] = serde_json::json!({
        "source": "pareo",
        "repeat_agg": "median",
        "repeat_agg_param": 0.0,
        "per_objective": {
            "f1": {"repeat_agg": "median", "repeat_agg_param": 0.0},
            "f2": {"repeat_agg": "mean", "repeat_agg_param": 0.0}
        }
    });
    let scenario_file = tmp.path().join("mock_v2_smoke.json");
    fs::write(&scenario_file, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    validate_space(&scenario_file, false, true).unwrap();

    let out = tmp.path().join("out");
    run_local(&scenario_file, &out, 1, Some(42), true).unwrap();
    let scen = Scenario::load(&scenario_file).unwrap();
    let round = read_trials(&out.join("round-0/trials.csv"), &scen.objectives).unwrap();
    assert!(!round.is_empty());
    assert!(round.iter().all(|t| t.eval_seeds == vec![0, 1, 2]));
    assert!(round.iter().any(|t| t.is_ok()));
    let archive = read_trials(&out.join("global/archive.csv"), &scen.objectives).unwrap();
    assert!(!archive.is_empty());
    assert!(archive.iter().all(|t| t.eval_seeds == vec![0, 1, 2]));
    let has_seed_csv = fs::read_dir(out.join("round-0/shard-0"))
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|entry| {
            entry.file_name().to_string_lossy().starts_with("trial-")
                && entry.path().join("seed-0/summary.csv").exists()
        });
    assert!(
        has_seed_csv,
        "expected per-seed summary.csv under a trial dir"
    );
}
