use pareo::config::Scenario;
use pareo::orchestrator::{hv_of_trials_fixed, run_global_lhs, run_local};
use pareo::trial::read_trials;
use std::fs;
use std::path::{Path, PathBuf};

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = xs.len();
    if n % 2 == 1 {
        xs[n / 2]
    } else {
        0.5 * (xs[n / 2 - 1] + xs[n / 2])
    }
}

fn write_scenario(dir: &std::path::Path, w_hv: f64) -> PathBuf {
    let mut v: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/g20_mock.json"),
        )
        .unwrap(),
    )
    .unwrap();
    v["score"]["w_hv"] = serde_json::json!(w_hv);
    let path = dir.join(format!("g20_whv_{w_hv}.json"));
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path
}

/// Sense-Flip min: g=-f. ZDT1-Mock: f1∈[0,1], f2∈[0,10].
const G20_MIN: [f64; 2] = [-1.0, -10.0];
const G20_MAX: [f64; 2] = [0.0, 0.0];

fn pareo_hv(scenario: &Path, seed: u64, rounds: u32) -> f64 {
    let tmp = tempfile::tempdir().unwrap();
    run_local(scenario, tmp.path(), rounds, Some(seed), true).unwrap();
    let scen = Scenario::load(scenario).unwrap();
    let archive = read_trials(&tmp.path().join("global/archive.csv"), &scen.objectives).unwrap();
    hv_of_trials_fixed(&archive, &scen, G20_MIN, G20_MAX)
}

#[test]
fn g20_median_hv_beats_global_lhs() {
    let seeds = [11u64, 22, 33, 44, 55];
    let rounds = 4u32;
    let tmp = tempfile::tempdir().unwrap();
    let full = write_scenario(tmp.path(), 1.0);
    let ablate = write_scenario(tmp.path(), 0.0);
    let scen = Scenario::load(&full).unwrap();
    let budget = scen.trials_per_shard() * scen.max_regions * rounds;

    let mut hv_full = Vec::new();
    let mut hv_lhs = Vec::new();
    let mut hv_ablate = Vec::new();
    for seed in seeds {
        hv_full.push(pareo_hv(&full, seed, rounds));
        hv_ablate.push(pareo_hv(&ablate, seed, rounds));
        let lhs = run_global_lhs(&scen, budget, seed, true).unwrap();
        hv_lhs.push(hv_of_trials_fixed(&lhs, &scen, G20_MIN, G20_MAX));
    }

    let m_full = median(hv_full.clone());
    let m_lhs = median(hv_lhs.clone());
    let m_ablate = median(hv_ablate.clone());
    let clearly_better = m_ablate > m_full * 1.05 + 1e-9;

    let report = serde_json::json!({
        "seeds": seeds,
        "budget": budget,
        "hv_pareo_full": hv_full,
        "hv_global_lhs": hv_lhs,
        "hv_pareo_w_hv_0": hv_ablate,
        "median_pareo_full": m_full,
        "median_global_lhs": m_lhs,
        "median_w_hv_0": m_ablate,
        "pass_median": m_full + 1e-12 >= m_lhs,
        "ablation_clearly_better": clearly_better,
    });

    let trials_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("trials");
    fs::create_dir_all(&trials_dir).unwrap();
    fs::write(
        trials_dir.join("g20_mock.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();

    assert!(
        m_full + 1e-12 >= m_lhs,
        "G20: Median-HV Pareo {m_full} < LHS {m_lhs}"
    );
    assert!(
        !clearly_better,
        "G20: w_hv=0 klar besser ({m_ablate} vs {m_full}); Score-Gewichte nachziehen"
    );
}
