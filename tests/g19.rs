use pareo::config::Scenario;
use pareo::orchestrator::{hv_of_trials_fixed, run_local, validate_space};
use pareo::trial::read_trials;
use std::fs;
use std::path::{Path, PathBuf};

fn base_json() -> serde_json::Value {
    serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/g20_mock.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

fn write_scenario(
    dir: &Path,
    slug: &str,
    sampler: &str,
    threshold: u32,
    trials: u32,
    max_regions: u32,
    max_rounds: u32,
) -> PathBuf {
    let mut v = base_json();
    v["scenario_slug"] = serde_json::json!(slug);
    v["sampler"] = serde_json::json!(sampler);
    v["sampler_threshold"] = serde_json::json!(threshold);
    v["trials_per_shard"] = serde_json::json!(trials);
    v["eval_timing"]["trials_per_shard"] = serde_json::json!(trials);
    v["max_regions"] = serde_json::json!(max_regions);
    v["stop"] = serde_json::json!({"max_rounds": max_rounds, "max_evals": 100000});
    let path = dir.join(format!("{slug}.json"));
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path
}

#[test]
fn sampler_modes_are_recorded_and_deterministic() {
    let cases = [
        ("lhs", 32u32, "lhs"),
        ("sobol", 32, "sobol"),
        ("auto", 4, "nsga2"),
        ("auto", 8, "sobol"),
        ("smsemoa", 32, "smsemoa"),
    ];
    for (req, threshold, expected) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let scenario = write_scenario(
            tmp.path(),
            &format!("g19_{req}_{threshold}"),
            req,
            threshold,
            8,
            2,
            1,
        );
        let out_a = tmp.path().join("out_a");
        let out_b = tmp.path().join("out_b");
        run_local(&scenario, &out_a, 1, Some(11), true).unwrap();
        run_local(&scenario, &out_b, 1, Some(11), true).unwrap();

        let meta: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(out_a.join("round-0/shard-0/shard_meta.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            meta["sampler"], expected,
            "request {req} threshold {threshold}"
        );
        assert_eq!(meta["sampler_requested"], req);
        assert_eq!(meta["trials_per_shard_planned"], 8);

        let scen = Scenario::load(&scenario).unwrap();
        let ta = read_trials(&out_a.join("round-0/trials.csv"), &scen.objectives).unwrap();
        let tb = read_trials(&out_b.join("round-0/trials.csv"), &scen.objectives).unwrap();
        assert_eq!(ta.len(), 16);
        assert!(ta.iter().all(|t| t.is_ok()));
        let hashes_a: Vec<_> = ta.iter().map(|t| t.param_hash.clone()).collect();
        let hashes_b: Vec<_> = tb.iter().map(|t| t.param_hash.clone()).collect();
        assert_eq!(
            hashes_a, hashes_b,
            "sampler must be deterministic for a seed"
        );
        let cont_a: Vec<_> = ta.iter().map(|t| t.continuous.clone()).collect();
        let cont_b: Vec<_> = tb.iter().map(|t| t.continuous.clone()).collect();
        assert_eq!(cont_a, cont_b);
    }
}

#[test]
fn unknown_sampler_fails_validation() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(tmp.path(), "g19_bad", "bogus", 32, 4, 2, 1);
    let err = validate_space(&scenario, false, true).unwrap_err();
    assert!(err.to_string().contains("unbekannter sampler"));
}

#[test]
fn nsga2_fallback_warns_below_four_trials() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(tmp.path(), "g19_small", "nsga2", 32, 3, 1, 1);
    let report = pareo::orchestrator::validate_space(&scenario, false, true).unwrap();
    assert!(report.warnings.iter().any(|w| w.contains("Fallback sobol")));
}

#[test]
fn smsemoa_fallback_warns_below_four_trials() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(tmp.path(), "g19_sms_small", "smsemoa", 32, 3, 1, 1);
    let report = pareo::orchestrator::validate_space(&scenario, false, true).unwrap();
    assert!(report.warnings.iter().any(|w| w.contains("Fallback sobol")));
}

#[test]
fn g19_mock_sampler_benchmark() {
    let seeds = [11u64, 22, 33];
    let rounds = 2u32;
    let trials = 8u32;
    let regions = 2u32;
    let budget = trials * regions * rounds;
    let mut report = serde_json::Map::new();
    for sampler in ["lhs", "sobol", "nsga2"] {
        let tmp = tempfile::tempdir().unwrap();
        let scenario = write_scenario(
            tmp.path(),
            &format!("g19_bench_{sampler}"),
            sampler,
            4,
            trials,
            regions,
            rounds,
        );
        let scen = Scenario::load(&scenario).unwrap();
        let mut hvs = Vec::new();
        for seed in seeds {
            let out = tmp.path().join(format!("out_{seed}"));
            run_local(&scenario, &out, rounds, Some(seed), true).unwrap();
            let archive = read_trials(&out.join("global/archive.csv"), &scen.objectives).unwrap();
            hvs.push(hv_of_trials_fixed(
                &archive,
                &scen,
                [-1.0, -10.0],
                [0.0, 0.0],
            ));
        }
        let mut sorted = hvs.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = sorted[sorted.len() / 2];
        report.insert(
            sampler.into(),
            serde_json::json!({"hv_per_seed": hvs, "median_hv": median}),
        );
    }
    let out = serde_json::json!({
        "seeds": seeds,
        "budget": budget,
        "note": "G19 Mock-Benchmark (invertiertes ZDT1, feste Bounds); kein Optuna/Ax-Vergleich (§14.7)",
        "arms": report,
    });
    let trials_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("trials");
    fs::create_dir_all(&trials_dir).unwrap();
    fs::write(
        trials_dir.join("g19_mock.json"),
        serde_json::to_string_pretty(&out).unwrap(),
    )
    .unwrap();
    for arm in ["lhs", "sobol", "nsga2"] {
        let m = out["arms"][arm]["median_hv"].as_f64().unwrap();
        assert!(m > 0.5, "{arm} median HV {m} unexpectedly low");
    }
}
