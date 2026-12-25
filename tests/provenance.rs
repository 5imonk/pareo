use pareo::config::Scenario;
use pareo::orchestrator::{merge_round, plan_round, run_local, run_shard, validate_space};
use pareo::trial::{read_trials, write_trials, TrialStatus};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn mock_scenario() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/mock_smoke.json")
}

#[test]
fn run_id_is_fresh_per_round_and_next_regions_has_none() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let scenario = mock_scenario();
    run_local(&scenario, out, 2, Some(42), true).unwrap();

    let p0: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/plan.json")).unwrap()).unwrap();
    let p1: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-1/plan.json")).unwrap()).unwrap();
    let id0 = p0["run_id"].as_str().unwrap().to_string();
    let id1 = p1["run_id"].as_str().unwrap().to_string();
    assert!(!id0.is_empty());
    assert!(!id1.is_empty());
    assert_ne!(id0, id1);

    let scen = Scenario::load(&scenario).unwrap();
    let t0 = read_trials(&out.join("round-0/trials.csv"), &scen.objectives).unwrap();
    let t1 = read_trials(&out.join("round-1/trials.csv"), &scen.objectives).unwrap();
    assert!(!t0.is_empty() && !t1.is_empty());
    assert!(t0.iter().all(|t| t.run_id == id0));
    assert!(t1.iter().all(|t| t.run_id == id1));

    let next0: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/next_regions.json")).unwrap())
            .unwrap();
    assert_eq!(next0["run_id"].as_str().unwrap_or(""), "");

    let meta1: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-1/merge_meta.json")).unwrap())
            .unwrap();
    assert!(meta1.get("hv_stall_rounds").is_some());
    assert!(meta1.get("scale_delta").is_some());
    assert!(meta1.get("round_wall_s").is_some());
}

#[test]
fn merge_keeps_non_ok_rows_once_and_counts_timeouts() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let scenario = mock_scenario();
    plan_round(&scenario, out, 0, Some(3), false, true).unwrap();
    run_shard(&scenario, out, 0, 0, Some(3), true).unwrap();
    run_shard(&scenario, out, 0, 1, Some(3), true).unwrap();

    let scen = Scenario::load(&scenario).unwrap();
    let shard_path = out.join("round-0/shard-0/trials.csv");
    let mut ts = read_trials(&shard_path, &scen.objectives).unwrap();
    let mut timeout_trial = ts[0].clone();
    timeout_trial.param_hash = "timeout-only-hash".into();
    timeout_trial.status = TrialStatus::Timeout;
    timeout_trial.obj = [f64::NAN, f64::NAN];
    timeout_trial.error_reason = Some("timeout".into());
    timeout_trial.elapsed_s = 1.0;
    ts.push(timeout_trial);
    write_trials(&shard_path, &scen.objectives, &ts).unwrap();

    let meta = merge_round(&scenario, out, 0, Some(3), true).unwrap();
    let round_rows = read_trials(&out.join("round-0/trials.csv"), &scen.objectives).unwrap();
    let timeout_count = round_rows
        .iter()
        .filter(|t| t.param_hash == "timeout-only-hash" && t.status == TrialStatus::Timeout)
        .count();
    assert_eq!(
        timeout_count, 1,
        "non-ok row must not be duplicated by merge"
    );
    let expected_fraction = 1.0 / round_rows.len() as f64;
    assert!((meta.timeout_fraction - expected_fraction).abs() < 1e-12);

    let archive = read_trials(&out.join("global/archive.csv"), &scen.objectives).unwrap();
    assert!(!archive.iter().any(|t| t.param_hash == "timeout-only-hash"));
}

#[test]
fn validate_space_probe_runs_a_mock_eval() {
    validate_space(&mock_scenario(), true, true).unwrap();
}

#[test]
fn validate_space_fails_when_declared_dataset_file_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = tmp.path().join("missing.json");
    fs::write(
        &scenario,
        r#"{
          "scenario_slug": "missing-cut",
          "space_version": "1",
          "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
          "space": {"specs": [{"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0}]},
          "eval": {
            "binary": "/bin/true",
            "csv": "summary.csv",
            "csv_columns": ["f1","f2"],
            "args": ["--data-dir", "DATA_DIR", "--file", "external/rialto.arff"]
          },
          "dataset": {
            "rel_path": "external/rialto.arff",
            "data_repo_sha": "deadbeef"
          },
          "eval_timing": {
            "expected_trial_elapsed_s": 1.0,
            "trial_timeout_s": 5.0,
            "shard_wall_budget_s": 60,
            "trials_per_shard": 1
          }
        }"#
        .replace("DATA_DIR", &tmp.path().display().to_string()),
    )
    .unwrap();
    let err = validate_space(&scenario, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("Dataset-Datei fehlt"), "{err}");

    let out = tmp.path().join("out");
    let shard_err = run_shard(&scenario, &out, 0, 0, None, false)
        .unwrap_err()
        .to_string();
    assert!(shard_err.contains("Dataset-Datei fehlt"), "{shard_err}");
}

#[test]
fn v2_failed_trial_still_logs_attempted_eval_seeds() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join("failing-eval.sh");
    fs::write(
        &bin,
        "#!/usr/bin/env bash\necho 'seed run failed' >&2\nexit 4\n",
    )
    .unwrap();
    let mut perm = fs::metadata(&bin).unwrap().permissions();
    perm.set_mode(0o755);
    fs::set_permissions(&bin, perm).unwrap();

    let scenario_path = tmp.path().join("v2_fail.json");
    fs::write(
        &scenario_path,
        format!(
            r#"{{
              "scenario_slug": "v2-fail-provenance",
              "space_version": "1",
              "objectives": [{{"name":"f1","sense":"max"}},{{"name":"f2","sense":"min"}}],
              "space": {{"specs": [
                {{"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0}}
              ]}},
              "eval": {{
                "binary": "{}",
                "csv": "summary.csv",
                "csv_columns": ["f1","f2"],
                "repeat_rows": "per_seed",
                "n_repeats": 2,
                "seed_base": 10,
                "args": ["--seed", "{{seed}}"]
              }},
              "repeat_aggregation": {{
                "source": "pareo",
                "repeat_agg": "median",
                "repeat_agg_param": 0.0
              }},
              "max_regions": 1,
              "trials_per_shard": 1
            }}"#,
            bin.display()
        ),
    )
    .unwrap();

    let out = tmp.path().join("out");
    plan_round(&scenario_path, &out, 0, Some(42), false, false).unwrap();
    run_shard(&scenario_path, &out, 0, 0, Some(42), false).unwrap();
    let scen = Scenario::load(&scenario_path).unwrap();
    let trials = read_trials(&out.join("round-0/shard-0/trials.csv"), &scen.objectives).unwrap();
    assert!(!trials.is_empty());
    for trial in &trials {
        assert_eq!(trial.status, TrialStatus::EvalError);
        assert_eq!(trial.eval_seeds, vec![10, 11]);
        let reason = trial.error_reason.as_deref().unwrap_or("");
        assert!(reason.contains("seed=10"), "{reason}");
    }
}
