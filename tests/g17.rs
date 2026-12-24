use pareo::config::{validate_scenario, Scenario};
use pareo::moo::variance_epsilon;
use pareo::orchestrator::{merge_round, plan_round, run_shard};
use pareo::trial::read_trials;
use std::fs;
use std::path::{Path, PathBuf};

fn write_scenario(dir: &Path, slug: &str, auto: serde_json::Value, manual: [f64; 2]) -> PathBuf {
    let mut v: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/g20_mock.json"),
        )
        .unwrap(),
    )
    .unwrap();
    v["scenario_slug"] = serde_json::json!(slug);
    v["pareto"]["epsilon"] = serde_json::json!(manual);
    v["pareto"]["epsilon_auto"] = auto;
    v["stop"] = serde_json::json!({"max_rounds": 5, "max_evals": 100000});
    let p = dir.join(format!("{slug}.json"));
    fs::write(&p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    p
}

#[test]
fn epsilon_auto_activates_after_min_trials_from_archive_variance() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(
        tmp.path(),
        "g17_auto",
        serde_json::json!({"factor": 0.25, "min_trials": 5}),
        [0.01, 0.02],
    );
    let out = tmp.path().join("out");
    plan_round(&scenario, &out, 0, Some(9), false, true).unwrap();
    for i in 0..4 {
        run_shard(&scenario, &out, 0, i, Some(9), true).unwrap();
    }
    let m0 = merge_round(&scenario, &out, 0, Some(9), true).unwrap();
    assert!(!m0.epsilon_auto_active);
    assert_eq!(m0.pareto_epsilon, [0.01, 0.02]);
    assert!(m0.epsilon_auto_std.is_none());

    let scen = Scenario::load(&scenario).unwrap();
    let archive0 = read_trials(&out.join("global/archive.csv"), &scen.objectives).unwrap();
    let values: Vec<[f64; 2]> = archive0
        .iter()
        .filter(|t| t.is_ok())
        .map(|t| t.obj)
        .collect();
    let (expected_eps, expected_std) = variance_epsilon(&values, 0.25, 5, None).unwrap();
    assert!(expected_eps[0] > 0.0 && expected_eps[1] > 0.0);

    plan_round(&scenario, &out, 1, Some(9), false, true).unwrap();
    for i in 0..4 {
        run_shard(&scenario, &out, 1, i, Some(9), true).unwrap();
    }
    let m1 = merge_round(&scenario, &out, 1, Some(9), true).unwrap();
    assert!(m1.epsilon_auto_active);
    assert_eq!(m1.pareto_epsilon, expected_eps);
    assert_eq!(m1.epsilon_auto_std, Some(expected_std));

    let meta_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-1/merge_meta.json")).unwrap())
            .unwrap();
    assert_eq!(meta_json["epsilon_auto_active"], true);
    assert_eq!(meta_json["pareto_epsilon"], serde_json::json!(expected_eps));
}

#[test]
fn epsilon_auto_respects_min_trials_and_cap() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(
        tmp.path(),
        "g17_cap",
        serde_json::json!({"factor": 5.0, "min_trials": 5, "max": [0.001, 0.002]}),
        [0.0, 0.0],
    );
    let out = tmp.path().join("out");
    plan_round(&scenario, &out, 0, Some(4), false, true).unwrap();
    for i in 0..4 {
        run_shard(&scenario, &out, 0, i, Some(4), true).unwrap();
    }
    let _ = merge_round(&scenario, &out, 0, Some(4), true).unwrap();
    plan_round(&scenario, &out, 1, Some(4), false, true).unwrap();
    for i in 0..4 {
        run_shard(&scenario, &out, 1, i, Some(4), true).unwrap();
    }
    let m1 = merge_round(&scenario, &out, 1, Some(4), true).unwrap();
    assert!(m1.epsilon_auto_active);
    assert_eq!(m1.pareto_epsilon, [0.001, 0.002]);

    // min_trials unreachable (more than this test's archive) -> manual fallback stays.
    let scenario_hi = write_scenario(
        tmp.path(),
        "g17_min_hi",
        serde_json::json!({"factor": 0.25, "min_trials": 100000}),
        [0.03, 0.04],
    );
    let out_hi = tmp.path().join("out_hi");
    plan_round(&scenario_hi, &out_hi, 0, Some(4), false, true).unwrap();
    for i in 0..4 {
        run_shard(&scenario_hi, &out_hi, 0, i, Some(4), true).unwrap();
    }
    let m0 = merge_round(&scenario_hi, &out_hi, 0, Some(4), true).unwrap();
    assert!(!m0.epsilon_auto_active);
    assert_eq!(m0.pareto_epsilon, [0.03, 0.04]);
}

#[test]
fn epsilon_auto_validation_errors() {
    let tmp = tempfile::tempdir().unwrap();
    for (auto, needle) in [
        (
            serde_json::json!({"factor": 0.0, "min_trials": 5}),
            "epsilon_auto.factor",
        ),
        (
            serde_json::json!({"factor": 0.25, "min_trials": 1}),
            "epsilon_auto.min_trials",
        ),
        (
            serde_json::json!({"factor": 0.25, "min_trials": 5, "max": [-1.0, 2.0]}),
            "epsilon_auto.max",
        ),
    ] {
        let scenario = write_scenario(tmp.path(), "g17_bad", auto, [0.0, 0.0]);
        let sc = Scenario::load(&scenario).unwrap();
        let report = validate_scenario(&sc);
        assert!(
            report.errors.iter().any(|e| e.contains(needle)),
            "expected {needle} in {:?}",
            report.errors
        );
    }
}
