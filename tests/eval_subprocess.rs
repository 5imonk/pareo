use pareo::config::Scenario;
use pareo::eval_client::{parse_eval_csv, EvalBackend, EvalOutcome, SubprocessEval};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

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
fn aggregated_row_mismatch_is_eval_error() {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("summary.csv"), "f1,f2\n0.1,0.2\n0.3,0.4\n").unwrap();
    let scenario = scenario_with_binary(Path::new("unused"));
    match parse_eval_csv(&scenario, tmp.path(), 0.1).unwrap() {
        EvalOutcome::EvalError { reason, .. } => assert!(reason.contains("aggregated")),
        other => panic!("{other:?}"),
    }
}
