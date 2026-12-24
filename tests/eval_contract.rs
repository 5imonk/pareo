use pareo::config::{validate_scenario, Scenario};

fn scenario_with_eval(eval_extra: serde_json::Value) -> Scenario {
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
        "scenario_slug": "eval_contract_test",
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
fn arbitrary_eval_args_are_not_policed() {
    let sc = scenario_with_eval(serde_json::json!({
        "args": ["--flat-summary", "--search-mode", "tpe", "--seed", "0"]
    }));
    let r = validate_scenario(&sc);
    assert!(r.errors.is_empty(), "unexpected errors: {:?}", r.errors);
}

#[test]
fn legacy_invocation_fields_are_tolerated() {
    let sc = scenario_with_eval(serde_json::json!({
        "invocation": {"mode": "tpe", "calls_per_trial": 2},
        "forbidden_args": ["--seed"]
    }));
    let r = validate_scenario(&sc);
    assert!(r.errors.is_empty(), "unexpected errors: {:?}", r.errors);
    assert!(!r.warnings.iter().any(|w| w.contains("invocation")));
}
