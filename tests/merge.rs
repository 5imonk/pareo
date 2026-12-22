use pareo::config::Scenario;
use pareo::orchestrator::{merge_round, plan_round, run_shard};
use pareo::trial::read_trials;
use std::fs;

#[test]
fn merge_writes_front_delta_and_archive_meta() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("ci/scenarios/mock_smoke.json");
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
