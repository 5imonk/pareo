use pareo::config::{validate_scenario, Scenario};

fn scenario_with(eval_extra: serde_json::Value) -> Scenario {
    let mut eval = serde_json::json!({
        "csv": "summary.csv",
        "csv_columns": ["f1", "f2"],
        "repeat_rows": "aggregated",
        "args": ["--flat-summary", "--file", "d.arff"]
    });
    if let (Some(dst), Some(src)) = (eval.as_object_mut(), eval_extra.as_object()) {
        for (k, v) in src {
            dst.insert(k.clone(), v.clone());
        }
    }
    serde_json::from_value(serde_json::json!({
        "scenario_slug": "g26_test",
        "space_version": "1",
        "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"max"}],
        "space": {"specs": [
            {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
        ]},
        "eval": eval
    }))
    .unwrap()
}

#[test]
fn invocation_single_shot_is_clean() {
    let sc = scenario_with(serde_json::json!({
        "invocation": {"mode": "single_shot", "calls_per_trial": 1}
    }));
    let r = validate_scenario(&sc);
    assert!(r.errors.is_empty(), "unexpected errors: {:?}", r.errors);
    assert!(!r.warnings.iter().any(|w| w.contains("invocation")));
}

#[test]
fn missing_invocation_warns_but_does_not_fail() {
    let sc = scenario_with(serde_json::json!({}));
    let r = validate_scenario(&sc);
    assert!(r.errors.is_empty(), "unexpected errors: {:?}", r.errors);
    assert!(r
        .warnings
        .iter()
        .any(|w| w.contains("eval.invocation fehlt")));
}

#[test]
fn invocation_rejects_non_single_shot_and_multiple_calls() {
    let sc = scenario_with(serde_json::json!({
        "invocation": {"mode": "tpe", "calls_per_trial": 2}
    }));
    let r = validate_scenario(&sc);
    assert!(r
        .errors
        .iter()
        .any(|e| e.contains("eval.invocation.mode=tpe")));
    assert!(r
        .errors
        .iter()
        .any(|e| e.contains("calls_per_trial=2")));
}

#[test]
fn invocation_forbidden_args_merge_with_scenario_list() {
    let sc = scenario_with(serde_json::json!({
        "args": ["--flat-summary", "--grid-search", "fast"],
        "invocation": {
            "mode": "single_shot",
            "calls_per_trial": 1,
            "forbidden_args": ["--grid-search"]
        }
    }));
    let r = validate_scenario(&sc);
    assert!(r
        .errors
        .iter()
        .any(|e| e.contains("--grid-search") && e.contains("verbotenes Eval-Arg")));
}

#[test]
fn default_forbidden_args_still_reject_eval_search_mode() {
    let sc = scenario_with(serde_json::json!({
        "args": ["--search-mode", "tpe"]
    }));
    let r = validate_scenario(&sc);
    assert!(r
        .errors
        .iter()
        .any(|e| e.contains("--search-mode") && e.contains("verbotenes Eval-Arg")));
}
