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
