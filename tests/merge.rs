use pareo::config::Scenario;
use pareo::orchestrator::{
    merge_round, merge_round_with_start, plan_round, run_shard, validate_space,
};
use pareo::trial::read_trials;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn merge_writes_front_delta_and_archive_meta() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json");
    plan_round(&scenario, tmp.path(), 0, Some(3), false, true).unwrap();
    run_shard(&scenario, tmp.path(), 0, 0, Some(3), true).unwrap();
    run_shard(&scenario, tmp.path(), 0, 1, Some(3), true).unwrap();
    let meta = merge_round(&scenario, tmp.path(), 0, Some(3), true).unwrap();
    assert!(!meta.incomplete_round);
    assert!(tmp.path().join("global/archive.csv").exists());
    assert!(tmp.path().join("global/archive_meta.json").exists());
    assert!(tmp.path().join("round-0/pareto_front_delta.csv").exists());

    let scen = Scenario::load(&scenario).unwrap();
    let archive = read_trials(&tmp.path().join("global/archive.csv"), &scen.objectives).unwrap();
    let mut hashes: Vec<_> = archive.iter().map(|t| t.param_hash.clone()).collect();
    hashes.sort();
    hashes.dedup();
    assert_eq!(hashes.len(), archive.len());

    let stored: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(tmp.path().join("global/archive_meta.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(stored["last_round_index"], 0);
    assert_eq!(stored["scenario_slug"], "mock_smoke");
}

fn write_fixed_scale_scenario(dir: &std::path::Path) -> PathBuf {
    let mut v: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json"),
        )
        .unwrap(),
    )
    .unwrap();
    v["scenario_slug"] = serde_json::json!("mock_fixed_scale");
    v["pareto"]["hv_scale"] = serde_json::json!("fixed_after_round");
    v["pareto"]["hv_scale_fixed_after_round"] = serde_json::json!(0);
    let path = dir.join("mock_fixed_scale.json");
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path
}

#[test]
fn archive_fallback_keeps_fixed_hv_bounds_without_sidecar() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_fixed_scale_scenario(tmp.path());
    let out = tmp.path().join("out");
    plan_round(&scenario, &out, 0, Some(3), false, true).unwrap();
    run_shard(&scenario, &out, 0, 0, Some(3), true).unwrap();
    run_shard(&scenario, &out, 0, 1, Some(3), true).unwrap();
    merge_round(&scenario, &out, 0, Some(3), true).unwrap();

    let bounds_path = out.join("global/hv_scale_bounds.json");
    assert!(bounds_path.exists());
    let frozen: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&bounds_path).unwrap()).unwrap();
    let meta0: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("global/archive_meta.json")).unwrap())
            .unwrap();
    assert_eq!(frozen["min"], meta0["hv_bounds_min"]);
    assert_eq!(frozen["max"], meta0["hv_bounds_max"]);

    // Simulate archive-only restore: keep archive.csv + archive_meta.json, drop sidecar and next_regions.
    fs::remove_file(&bounds_path).unwrap();
    fs::remove_file(out.join("round-0/next_regions.json")).unwrap();
    fs::remove_dir_all(out.join("round-0")).ok();

    plan_round(&scenario, &out, 1, Some(3), false, true).unwrap();
    let plan: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-1/plan.json")).unwrap()).unwrap();
    let n_regions = plan["n_regions"].as_u64().unwrap() as u32;
    for i in 0..n_regions {
        run_shard(&scenario, &out, 1, i, Some(3), true).unwrap();
    }
    merge_round(&scenario, &out, 1, Some(3), true).unwrap();

    assert!(
        bounds_path.exists(),
        "reconstructed frozen bounds must be persisted again"
    );
    let restored: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&bounds_path).unwrap()).unwrap();
    assert_eq!(restored["min"], frozen["min"]);
    assert_eq!(restored["max"], frozen["max"]);
    let meta1: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("global/archive_meta.json")).unwrap())
            .unwrap();
    assert_eq!(meta1["hv_bounds_min"], frozen["min"]);
    assert_eq!(meta1["hv_bounds_max"], frozen["max"]);
}

#[test]
fn non_mock_run_requires_eval_binary() {
    let tmp = tempfile::tempdir().unwrap();
    let mut v: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json"),
        )
        .unwrap(),
    )
    .unwrap();
    v["dataset"] = serde_json::json!({"rel_path": "missing.arff", "content_sha256": "abc"});
    let path = tmp.path().join("no_binary.json");
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();

    let err = validate_space(&path, false, false).unwrap_err().to_string();
    assert!(err.contains("eval.binary fehlt"), "{err}");

    plan_round(&path, tmp.path(), 0, Some(1), false, true).unwrap();
    let err = run_shard(&path, tmp.path(), 0, 0, Some(1), false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("eval.binary fehlt"), "{err}");
}

#[test]
fn merge_wall_accounting_uses_supplied_round_and_study_start() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let tmp = tempfile::tempdir().unwrap();
    let scenario =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json");
    let out = tmp.path().join("out");

    let start0 = now - 600.0;
    plan_round(&scenario, &out, 0, Some(5), false, true).unwrap();
    run_shard(&scenario, &out, 0, 0, Some(5), true).unwrap();
    run_shard(&scenario, &out, 0, 1, Some(5), true).unwrap();
    let meta0 = merge_round_with_start(&scenario, &out, 0, Some(5), true, Some(start0)).unwrap();
    assert!(
        meta0.round_wall_s >= 599.0,
        "round_wall_s={}",
        meta0.round_wall_s
    );
    let archive0: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("global/archive_meta.json")).unwrap())
            .unwrap();
    assert!((archive0["wall_start_unix_s"].as_f64().unwrap() - start0).abs() < 1.0);
    assert!(archive0["wall_s"].as_f64().unwrap() >= 599.0);

    let start1 = now - 5.0;
    plan_round(&scenario, &out, 1, Some(5), false, true).unwrap();
    let plan: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-1/plan.json")).unwrap()).unwrap();
    let n_regions = plan["n_regions"].as_u64().unwrap() as u32;
    for i in 0..n_regions {
        run_shard(&scenario, &out, 1, i, Some(5), true).unwrap();
    }
    let meta1 = merge_round_with_start(&scenario, &out, 1, Some(5), true, Some(start1)).unwrap();
    assert!(meta1.round_wall_s >= 4.0 && meta1.round_wall_s < 100.0);
    let archive1: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("global/archive_meta.json")).unwrap())
            .unwrap();
    assert!((archive1["wall_start_unix_s"].as_f64().unwrap() - start0).abs() < 1.0);
    let wall1 = archive1["wall_s"].as_f64().unwrap();
    assert!(
        wall1 >= 599.0,
        "study wall_s must include dispatch gap: {wall1}"
    );
    assert!(wall1 > meta1.round_wall_s + 500.0);
}
