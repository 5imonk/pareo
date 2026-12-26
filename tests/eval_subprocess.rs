use pareo::config::Scenario;
use pareo::eval_client::{
    parse_eval_csv, parse_seed_row, run_seeded_group, EvalBackend, EvalOutcome, SeedOutcome,
    SubprocessEval,
};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

fn scenario_with_binary(bin: &Path) -> Scenario {
    let json = format!(
        r#"{{
        "space_version": "1",
        "objectives": [{{"name":"f1","sense":"min"}},{{"name":"f2","sense":"min"}}],
        "space": {{"specs": [
            {{"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0}}
        ]}},
        "eval": {{
            "binary": "{}",
            "csv": "summary.csv",
            "csv_columns": ["f1","f2"],
            "repeat_rows": "aggregated",
            "args": ["--out-dir", "{{out_dir}}", "--x0", "{{x0}}"]
        }},
        "repeat_aggregation": {{"source":"eval","repeat_agg":"identity"}}
    }}"#,
        bin.display()
    );
    serde_json::from_str(&json).unwrap()
}

fn write_script(dir: &Path, body: &str) -> std::path::PathBuf {
    let path = dir.join("fake-eval");
    fs::write(&path, body).unwrap();
    let mut perm = fs::metadata(&path).unwrap().permissions();
    perm.set_mode(0o755);
    fs::set_permissions(&path, perm).unwrap();
    path
}

#[test]
fn subprocess_reads_declared_csv() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = write_script(
        tmp.path(),
        r#"#!/usr/bin/env bash
set -euo pipefail
out="."
x0="0.5"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out="$2"; shift 2 ;;
    --x0) x0="$2"; shift 2 ;;
    *) shift ;;
  esac
done
mkdir -p "$out"
printf 'f1,f2\n%s,1.0\n' "$x0" > "$out/summary.csv"
"#,
    );
    let scenario = scenario_with_binary(&bin);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("trial");
    let mut params = BTreeMap::new();
    params.insert("x0".into(), "0.25".into());
    match eval.evaluate(&params, &work, Duration::from_secs(5)) {
        EvalOutcome::Ok { obj, .. } => {
            assert!((obj[0] - 0.25).abs() < 1e-9);
            assert!((obj[1] - 1.0).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn subprocess_large_stdout_and_stderr_do_not_deadlock() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = write_script(
        tmp.path(),
        r#"#!/usr/bin/env bash
set -eu
out="."
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out="$2"; shift 2 ;;
    *) shift ;;
  esac
done
mkdir -p "$out"
printf '%*s' 200000 '' | tr ' ' x >&2
printf '%*s' 200000 '' | tr ' ' y
printf 'f1,f2\n0.25,0.75\n' > "$out/summary.csv"
"#,
    );
    let scenario = scenario_with_binary(&bin);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("t-large-output");
    match eval.evaluate(&BTreeMap::new(), &work, Duration::from_secs(5)) {
        EvalOutcome::Ok { obj, .. } => {
            assert!((obj[0] - 0.25).abs() < 1e-9);
            assert!((obj[1] - 0.75).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn subprocess_timeout_kills_descendants_in_process_group() {
    let tmp = tempfile::tempdir().unwrap();
    let marker = tmp.path().join("descendant-survived");
    let body = format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n( sleep 0.6; touch '{}' ) &\nwait\n",
        marker.display()
    );
    let bin = write_script(tmp.path(), &body);
    let scenario = scenario_with_binary(&bin);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("t-group-timeout");
    match eval.evaluate(&BTreeMap::new(), &work, Duration::from_millis(150)) {
        EvalOutcome::Timeout { .. } => {}
        other => panic!("timeout erwartet, bekam {other:?}"),
    }
    std::thread::sleep(Duration::from_millis(700));
    assert!(!marker.exists(), "descendant process survived timeout");
}

#[test]
fn subprocess_timeout_and_exit_and_nan() {
    let tmp = tempfile::tempdir().unwrap();
    let sleeper = write_script(tmp.path(), "#!/usr/bin/env bash\nsleep 5\n");
    let scenario = scenario_with_binary(&sleeper);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("t-timeout");
    match eval.evaluate(&BTreeMap::new(), &work, Duration::from_millis(200)) {
        EvalOutcome::Timeout { .. } => {}
        other => panic!("timeout erwartet, bekam {other:?}"),
    }

    let fail = write_script(
        tmp.path(),
        "#!/usr/bin/env bash\necho 'file not found: data/external/rialto.arff' >&2\nexit 7\n",
    );
    let scenario = scenario_with_binary(&fail);
    let eval = SubprocessEval::new(scenario);
    match eval.evaluate(
        &BTreeMap::new(),
        &tmp.path().join("t-fail"),
        Duration::from_secs(2),
    ) {
        EvalOutcome::EvalError { reason, .. } => {
            assert!(reason.contains('7'));
            assert!(reason.contains("file not found"));
        }
        other => panic!("{other:?}"),
    }

    let nan_dir = tmp.path().join("nan");
    fs::create_dir_all(&nan_dir).unwrap();
    fs::write(nan_dir.join("summary.csv"), "f1,f2\nNaN,1.0\n").unwrap();
    let scenario = scenario_with_binary(Path::new("unused"));
    match parse_eval_csv(&scenario, &nan_dir, 0.1).unwrap() {
        EvalOutcome::InvalidMetric { .. } => {}
        other => panic!("{other:?}"),
    }
}

#[test]
fn aggregated_row_mismatch_is_invalid_metric() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("summary.csv"), "f1,f2\n0.1,0.2\n0.3,0.4\n").unwrap();
    let scenario = scenario_with_binary(Path::new("unused"));
    match parse_eval_csv(&scenario, tmp.path(), 0.1).unwrap() {
        EvalOutcome::InvalidMetric { reason, .. } => {
            assert!(reason.contains("aggregated"), "{reason}");
            assert!(reason.contains('2'), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn csv_syntax_error_is_eval_error() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("summary.csv"), "f1,f2\n0.1\n").unwrap();
    let scenario = scenario_with_binary(Path::new("unused"));
    match parse_eval_csv(&scenario, tmp.path(), 0.1).unwrap() {
        EvalOutcome::EvalError { reason, .. } => assert!(reason.contains("CSV-Zeile"), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn missing_column_and_empty_csv_are_invalid_metric() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = scenario_with_binary(Path::new("unused"));
    fs::write(tmp.path().join("summary.csv"), "f1,other\n0.1,0.2\n").unwrap();
    match parse_eval_csv(&scenario, tmp.path(), 0.1).unwrap() {
        EvalOutcome::InvalidMetric { reason, .. } => assert!(reason.contains("f2"), "{reason}"),
        other => panic!("{other:?}"),
    }
    fs::write(tmp.path().join("summary.csv"), "f1,f2\n").unwrap();
    match parse_eval_csv(&scenario, tmp.path(), 0.1).unwrap() {
        EvalOutcome::InvalidMetric { reason, .. } => {
            assert!(reason.contains("ohne Datenzeilen"), "{reason}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn per_seed_row_mismatch_is_invalid_metric() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = pareo_scenario_with_binary(Path::new("unused"), 2, 0);
    let work = tmp.path().join("seed-two-rows");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("summary.csv"), "f1,f2\n1,2\n3,4\n").unwrap();
    match parse_seed_row(&scenario, &work, 0.1) {
        SeedOutcome::InvalidMetric { reason, .. } => {
            assert!(reason.contains("per_seed"), "{reason}");
            assert!(reason.contains('2'), "{reason}");
        }
        other => panic!("{other:?}"),
    }
}

fn pareo_scenario_with_binary(bin: &Path, k: u32, seed_base: u64) -> Scenario {
    let json = format!(
        r#"{{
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
            "n_repeats": {k},
            "seed_base": {seed_base},
            "args": ["--out-dir", "{{out_dir}}", "--seed", "{{seed}}", "--x0", "{{x0}}"]
        }},
        "repeat_aggregation": {{
            "source": "pareo",
            "repeat_agg": "median",
            "per_objective": {{
                "f1": {{"repeat_agg": "median", "repeat_agg_param": 0.0}},
                "f2": {{"repeat_agg": "mean", "repeat_agg_param": 0.0}}
            }}
        }}
    }}"#,
        bin.display()
    );
    serde_json::from_str(&json).unwrap()
}

#[test]
fn pareo_seed_group_substitutes_seed_per_subprocess_and_aggregates() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = write_script(
        tmp.path(),
        r#"#!/usr/bin/env bash
set -euo pipefail
out="."
seed=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out="$2"; shift 2 ;;
    --seed) seed="$2"; shift 2 ;;
    *) shift ;;
  esac
done
[[ "$out" == "$PWD" ]] || { echo "out_dir mismatch: $out vs $PWD" >&2; exit 9; }
mkdir -p "$out"
printf 'f1,f2\n%s,%s\n' "$seed" "$seed" > "$out/summary.csv"
"#,
    );
    let scenario = pareo_scenario_with_binary(&bin, 3, 10);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("trial");
    let mut params = BTreeMap::new();
    params.insert("x0".into(), "0.5".into());
    match eval.evaluate(&params, &work, Duration::from_secs(5)) {
        EvalOutcome::Ok { obj, .. } => {
            assert!((obj[0] - 11.0).abs() < 1e-9);
            assert!((obj[1] - 11.0).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
    for seed in 10..=12 {
        assert!(work.join(format!("seed-{seed}/summary.csv")).exists());
    }
    assert!(!work.join("seed-0").exists());
}

#[test]
fn pareo_seed_group_fails_fast_on_seed_error() {
    let tmp = tempfile::tempdir().unwrap();
    let bin = write_script(
        tmp.path(),
        r#"#!/usr/bin/env bash
set -euo pipefail
out="."; seed=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out="$2"; shift 2 ;;
    --seed) seed="$2"; shift 2 ;;
    *) shift ;;
  esac
done
if [[ "$seed" == "1" ]]; then
  echo "boom seed one" >&2
  exit 3
fi
mkdir -p "$out"
printf 'f1,f2\n%s,%s\n' "$seed" "$seed" > "$out/summary.csv"
"#,
    );
    let scenario = pareo_scenario_with_binary(&bin, 3, 0);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("trial-fail");
    let mut params = BTreeMap::new();
    params.insert("x0".into(), "0.5".into());
    match eval.evaluate(&params, &work, Duration::from_secs(5)) {
        EvalOutcome::EvalError { reason, .. } => {
            assert!(reason.contains("seed=1"), "{reason}");
            assert!(reason.contains("boom seed one"), "{reason}");
        }
        other => panic!("{other:?}"),
    }
    assert!(work.join("seed-0/summary.csv").exists());
    assert!(work.join("seed-1").exists());
    assert!(!work.join("seed-2").exists());
}

#[test]
fn pareo_seed_group_fails_fast_on_invalid_metric_and_timeout() {
    let tmp = tempfile::tempdir().unwrap();
    let nan_bin = write_script(
        tmp.path(),
        r#"#!/usr/bin/env bash
set -euo pipefail
out="."; seed=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out="$2"; shift 2 ;;
    --seed) seed="$2"; shift 2 ;;
    *) shift ;;
  esac
done
mkdir -p "$out"
if [[ "$seed" == "1" ]]; then
  printf 'f1,f2\nNaN,0.5\n' > "$out/summary.csv"
else
  printf 'f1,f2\n%s,%s\n' "$seed" "$seed" > "$out/summary.csv"
fi
"#,
    );
    let scenario = pareo_scenario_with_binary(&nan_bin, 3, 0);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("trial-nan");
    let mut params = BTreeMap::new();
    params.insert("x0".into(), "0.5".into());
    match eval.evaluate(&params, &work, Duration::from_secs(5)) {
        EvalOutcome::InvalidMetric { reason, .. } => assert!(reason.contains("seed=1"), "{reason}"),
        other => panic!("{other:?}"),
    }
    assert!(!work.join("seed-2").exists());

    let sleep_bin = write_script(
        tmp.path(),
        r#"#!/usr/bin/env bash
set -euo pipefail
out="."; seed=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --out-dir) out="$2"; shift 2 ;;
    --seed) seed="$2"; shift 2 ;;
    *) shift ;;
  esac
done
if [[ "$seed" == "1" ]]; then
  sleep 2
fi
mkdir -p "$out"
printf 'f1,f2\n%s,%s\n' "$seed" "$seed" > "$out/summary.csv"
"#,
    );
    let scenario = pareo_scenario_with_binary(&sleep_bin, 3, 0);
    let eval = SubprocessEval::new(scenario);
    let work = tmp.path().join("trial-timeout");
    match eval.evaluate(&params, &work, Duration::from_millis(300)) {
        EvalOutcome::Timeout { reason, .. } => assert!(reason.contains("seed=1"), "{reason}"),
        other => panic!("{other:?}"),
    }
    assert!(!work.join("seed-2").exists());
}

#[test]
fn pareo_seed_group_uses_one_budget_and_reports_group_walltime() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = pareo_scenario_with_binary(Path::new("unused"), 2, 5);
    let timeout = Duration::from_millis(500);
    let mut seen = Vec::new();
    let start = Instant::now();
    let out = run_seeded_group(&scenario, tmp.path(), timeout, |seed, dir, remaining| {
        seen.push((
            seed,
            dir.file_name().unwrap().to_string_lossy().into_owned(),
            remaining,
        ));
        std::thread::sleep(Duration::from_millis(80));
        SeedOutcome::Ok {
            row: vec![seed as f64, 1.0],
            elapsed_s: 0.0,
        }
    });
    let wall = start.elapsed();
    match out {
        EvalOutcome::Ok { obj, elapsed_s } => {
            // f1 (max, median): median(5, 6) = 5.5; f2 (min, mean): 1.0
            assert!((obj[0] - 5.5).abs() < 1e-12, "{obj:?}");
            assert!((obj[1] - 1.0).abs() < 1e-12, "{obj:?}");
            assert!(elapsed_s >= 0.14, "group walltime {elapsed_s}");
            assert!(elapsed_s <= wall.as_secs_f64() + 0.05);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].0, 5);
    assert_eq!(seen[0].1, "seed-5");
    assert!(seen[0].2 <= timeout);
    assert_eq!(seen[1].0, 6);
    assert_eq!(seen[1].1, "seed-6");
    assert!(
        seen[1].2 < seen[0].2,
        "remaining budget must shrink per seed"
    );
    assert!(seen[1].2 >= Duration::from_millis(200));
}
