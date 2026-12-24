use pareo::config::{validate_scenario, Scenario};
use std::path::PathBuf;

#[test]
fn dashboard_v030_smoke_fixture_is_compatible() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/dashboard_v030_smoke.json");
    let scenario = Scenario::load(&path).unwrap();

    assert_eq!(scenario.sampler, "auto");
    assert_eq!(scenario.sampler_threshold, 8);

    let invocation = scenario
        .eval
        .invocation
        .as_ref()
        .expect("dashboard writes eval.invocation");
    assert_eq!(invocation.mode, "single_shot");
    assert_eq!(invocation.calls_per_trial, 1);

    let auto = scenario
        .pareto
        .epsilon_auto
        .as_ref()
        .expect("dashboard writes pareto.epsilon_auto");
    assert_eq!(auto.factor, 0.5);
    assert_eq!(auto.min_trials, 6);
    assert_eq!(auto.max, Some([0.2, 2.0]));
    assert_eq!(scenario.pareto.epsilon, [0.0, 0.0]);

    let report = validate_scenario(&scenario);
    assert!(report.errors.is_empty(), "errors: {:?}", report.errors);
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.contains("eval.invocation")),
        "unexpected invocation warning: {:?}",
        report.warnings
    );
}
