use pareo::config::Scenario;
use pareo::moo::{pareto_front, Point};
use pareo::orchestrator::{hv_of_trials_fixed, run_global_lhs, run_global_sobol, run_local};
use pareo::trial::{read_trials, Trial};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Sense-Flip min: g=-f. Multimodal-Mock: f1,f2 ∈ [0, 2.57] auf dem Einheitswürfel.
const P38_MIN: [f64; 2] = [-2.6, -2.6];
const P38_MAX: [f64; 2] = [0.0, 0.0];
const GOOD: &str = "good";
const TRAP: &str = "trap";
const BAD: &str = "bad";

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = xs.len();
    if n % 2 == 1 {
        xs[n / 2]
    } else {
        0.5 * (xs[n / 2 - 1] + xs[n / 2])
    }
}

fn base_scenario() -> serde_json::Value {
    serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/p38_multimodal_mock.json"),
        )
        .unwrap(),
    )
    .unwrap()
}

fn write_scenario(dir: &Path, slug: &str, w_hv: f64, explore_fraction: f64) -> PathBuf {
    let mut v = base_scenario();
    v["scenario_slug"] = serde_json::json!(slug);
    v["score"]["w_hv"] = serde_json::json!(w_hv);
    v["explore_fraction"] = serde_json::json!(explore_fraction);
    let path = dir.join(format!("{slug}.json"));
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path
}

fn basin_of(cont: &[f64]) -> &'static str {
    if cont.len() < 3 {
        return "unknown";
    }
    let (b1, b2) = (cont[1] >= 0.5, cont[2] >= 0.5);
    if !b1 && !b2 {
        GOOD
    } else if b1 && b2 {
        TRAP
    } else {
        BAD
    }
}

#[derive(Debug, Clone, Serialize, Default)]
struct BasinShares {
    trials: usize,
    good: usize,
    trap: usize,
    bad: usize,
    good_share: f64,
    trap_share: f64,
    bad_share: f64,
}

fn basin_shares(trials: &[Trial]) -> BasinShares {
    let mut s = BasinShares {
        trials: trials.len(),
        ..BasinShares::default()
    };
    for t in trials {
        match basin_of(&t.continuous) {
            GOOD => s.good += 1,
            TRAP => s.trap += 1,
            BAD => s.bad += 1,
            _ => {}
        }
    }
    let total = s.trials.max(1) as f64;
    s.good_share = s.good as f64 / total;
    s.trap_share = s.trap as f64 / total;
    s.bad_share = s.bad as f64 / total;
    s
}

#[derive(Debug, Clone, Serialize, Default)]
struct Coverage {
    grid_bins_per_dim: usize,
    unique_cells: usize,
    total_cells: usize,
    coverage: f64,
    basin_boxes_hit: usize,
    basin_coverage: f64,
}

fn coverage(trials: &[Trial], bins: usize) -> Coverage {
    let mut cells = BTreeSet::new();
    let mut basins = BTreeSet::new();
    for t in trials {
        let c = &t.continuous;
        if c.len() < 3 || !c[..3].iter().all(|v| v.is_finite()) {
            continue;
        }
        let mut idx = 0usize;
        for v in &c[..3] {
            let b = ((v.clamp(0.0, 1.0)) * bins as f64).floor() as usize;
            idx = idx * bins + b.min(bins - 1);
        }
        cells.insert(idx);
        let b = basin_of(c);
        if b != "unknown" {
            basins.insert(b);
        }
    }
    let total = bins * bins * bins;
    Coverage {
        grid_bins_per_dim: bins,
        unique_cells: cells.len(),
        total_cells: total,
        coverage: cells.len() as f64 / total as f64,
        basin_boxes_hit: basins.len(),
        basin_coverage: basins.len() as f64 / 4.0,
    }
}

fn front_basin_shares(trials: &[Trial], scenario: &Scenario) -> serde_json::Value {
    let ok: Vec<&Trial> = trials.iter().filter(|t| t.is_ok()).collect();
    let pts: Vec<Point> = ok
        .iter()
        .enumerate()
        .map(|(i, t)| Point::from_trial(t, &scenario.objectives, i))
        .collect();
    let front = pareto_front(&pts, scenario.pareto.epsilon);
    let front_trials: Vec<Trial> = front.iter().map(|p| ok[p.index].clone()).collect();
    let shares = basin_shares(&front_trials);
    serde_json::json!({
        "front_size": front_trials.len(),
        "good": shares.good,
        "trap": shares.trap,
        "bad": shares.bad,
        "good_on_front": shares.good > 0,
        "good_basins_total": 1,
        "good_basins_on_front": usize::from(shares.good > 0),
        "all_good_basins_on_front": shares.good > 0,
    })
}

fn evaluate_pareo(
    scenario_path: &Path,
    out_dir: &Path,
    seed: u64,
    rounds: u32,
) -> serde_json::Value {
    let scenario = Scenario::load(scenario_path).unwrap();
    run_local(scenario_path, out_dir, rounds, Some(seed), true).unwrap();

    let archive = read_trials(&out_dir.join("global/archive.csv"), &scenario.objectives).unwrap();
    let hv = hv_of_trials_fixed(&archive, &scenario, P38_MIN, P38_MAX);

    let mut round_stats = Vec::new();
    let mut round0_trials = Vec::new();
    for k in 0..rounds {
        let trials = read_trials(
            &out_dir.join(format!("round-{k}/trials.csv")),
            &scenario.objectives,
        )
        .unwrap();
        if k == 0 {
            round0_trials = trials.clone();
        }
        let mut sh = serde_json::to_value(basin_shares(&trials)).unwrap();
        sh["round"] = serde_json::json!(k);
        round_stats.push(sh);
    }
    let front = read_trials(
        &out_dir.join("global/pareto_front_latest.csv"),
        &scenario.objectives,
    )
    .unwrap();
    let front_shares = basin_shares(&front);
    serde_json::json!({
        "hv": hv,
        "rounds": round_stats,
        "round0_coverage_2": coverage(&round0_trials, 2),
        "round0_coverage_4": coverage(&round0_trials, 4),
        "final_coverage_2": coverage(&archive, 2),
        "final_coverage_4": coverage(&archive, 4),
        "front": {
            "front_size": front.len(),
            "good": front_shares.good,
            "trap": front_shares.trap,
            "bad": front_shares.bad,
            "good_on_front": front_shares.good > 0,
            "good_basins_total": 1,
            "good_basins_on_front": usize::from(front_shares.good > 0),
            "all_good_basins_on_front": front_shares.good > 0,
        },
    })
}

fn mean(vals: &[f64]) -> f64 {
    if vals.is_empty() {
        0.0
    } else {
        vals.iter().sum::<f64>() / vals.len() as f64
    }
}

fn summarize_arm(per_seed: &[serde_json::Value], rounds: u32) -> serde_json::Value {
    let hvs: Vec<f64> = per_seed.iter().map(|v| v["hv"].as_f64().unwrap()).collect();
    let round0_2: Vec<f64> = per_seed
        .iter()
        .map(|v| v["round0_coverage_2"]["coverage"].as_f64().unwrap())
        .collect();
    let round0_4: Vec<f64> = per_seed
        .iter()
        .map(|v| v["round0_coverage_4"]["coverage"].as_f64().unwrap())
        .collect();
    let round0_basins: Vec<f64> = per_seed
        .iter()
        .map(|v| v["round0_coverage_2"]["basin_coverage"].as_f64().unwrap())
        .collect();
    let final_2: Vec<f64> = per_seed
        .iter()
        .map(|v| v["final_coverage_2"]["coverage"].as_f64().unwrap())
        .collect();
    let final_4: Vec<f64> = per_seed
        .iter()
        .map(|v| v["final_coverage_4"]["coverage"].as_f64().unwrap())
        .collect();
    let mut by_round = Vec::new();
    for k in 0..rounds as usize {
        let get = |key: &str| -> f64 {
            mean(
                &per_seed
                    .iter()
                    .map(|v| v["rounds"][k][key].as_f64().unwrap())
                    .collect::<Vec<_>>(),
            )
        };
        by_round.push(serde_json::json!({
            "round": k,
            "good_share": get("good_share"),
            "trap_share": get("trap_share"),
            "bad_share": get("bad_share"),
        }));
    }
    let after_round0_bad = mean(
        &per_seed
            .iter()
            .map(|v| {
                let rs = v["rounds"].as_array().unwrap();
                mean(
                    &rs.iter()
                        .skip(1)
                        .map(|r| r["bad_share"].as_f64().unwrap())
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
    );
    let after_round0_good = mean(
        &per_seed
            .iter()
            .map(|v| {
                let rs = v["rounds"].as_array().unwrap();
                mean(
                    &rs.iter()
                        .skip(1)
                        .map(|r| r["good_share"].as_f64().unwrap())
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
    );
    let front_good_on = per_seed
        .iter()
        .filter(|v| v["front"]["good_on_front"].as_bool().unwrap_or(false))
        .count();
    serde_json::json!({
        "median_hv": median(hvs.clone()),
        "hv_per_seed": hvs,
        "round0_grid_2_coverage_mean": mean(&round0_2),
        "round0_grid_4_coverage_mean": mean(&round0_4),
        "round0_basin_coverage_mean": mean(&round0_basins),
        "final_grid_2_coverage_mean": mean(&final_2),
        "final_grid_4_coverage_mean": mean(&final_4),
        "shares_by_round": by_round,
        "round0_good_share_mean": by_round[0]["good_share"],
        "round0_bad_share_mean": by_round[0]["bad_share"],
        "after_round0_good_share_mean": after_round0_good,
        "after_round0_bad_share_mean": after_round0_bad,
        "final_good_share_mean": by_round[rounds as usize - 1]["good_share"],
        "final_bad_share_mean": by_round[rounds as usize - 1]["bad_share"],
        "good_on_front_seeds": front_good_on,
        "all_good_basins_on_front_all_seeds": front_good_on == per_seed.len(),
        "per_seed": per_seed,
    })
}

fn evaluate_global(
    scenario: &Scenario,
    seed: u64,
    budget: u32,
    round0_budget: u32,
    sobol: bool,
) -> serde_json::Value {
    let trials = if sobol {
        run_global_sobol(scenario, budget, seed, true).unwrap()
    } else {
        run_global_lhs(scenario, budget, seed, true).unwrap()
    };
    let hv = hv_of_trials_fixed(&trials, scenario, P38_MIN, P38_MAX);
    let round0: Vec<Trial> = trials
        .iter()
        .take(round0_budget as usize)
        .cloned()
        .collect();
    serde_json::json!({
        "hv": hv,
        "shares": basin_shares(&trials),
        "round0_budget_coverage_2": coverage(&round0, 2),
        "round0_budget_coverage_4": coverage(&round0, 4),
        "total_coverage_2": coverage(&trials, 2),
        "total_coverage_4": coverage(&trials, 4),
        "front": front_basin_shares(&trials, scenario),
    })
}

fn summarize_global(per_seed: &[serde_json::Value]) -> serde_json::Value {
    let hvs: Vec<f64> = per_seed.iter().map(|v| v["hv"].as_f64().unwrap()).collect();
    let mean_field = |path: &[&str]| -> f64 {
        mean(
            &per_seed
                .iter()
                .map(|v| {
                    let mut x = v;
                    for key in path {
                        x = &x[*key];
                    }
                    x.as_f64().unwrap()
                })
                .collect::<Vec<_>>(),
        )
    };
    serde_json::json!({
        "median_hv": median(hvs.clone()),
        "hv_per_seed": hvs,
        "round0_budget_coverage_2_mean": mean_field(&["round0_budget_coverage_2", "coverage"]),
        "round0_budget_coverage_4_mean": mean_field(&["round0_budget_coverage_4", "coverage"]),
        "round0_budget_basin_coverage_mean": mean_field(&["round0_budget_coverage_2", "basin_coverage"]),
        "total_coverage_2_mean": mean_field(&["total_coverage_2", "coverage"]),
        "total_coverage_4_mean": mean_field(&["total_coverage_4", "coverage"]),
        "good_share_mean": mean_field(&["shares", "good_share"]),
        "trap_share_mean": mean_field(&["shares", "trap_share"]),
        "bad_share_mean": mean_field(&["shares", "bad_share"]),
        "good_on_front_seeds": per_seed
            .iter()
            .filter(|v| v["front"]["good_on_front"].as_bool().unwrap_or(false))
            .count(),
        "per_seed": per_seed,
    })
}

#[test]
fn p38_multimodal_stress_test() {
    let seeds = [11u64, 22, 33, 44, 55];
    let rounds = 4u32;
    let tmp = tempfile::tempdir().unwrap();
    let base = Scenario::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ci/scenarios/p38_multimodal_mock.json"),
    )
    .unwrap();
    let budget = base.trials_per_shard() * base.max_regions * rounds;
    let round0_budget = base.trials_per_shard() * base.max_regions;

    let full_path = write_scenario(tmp.path(), "p38_mm_full", 1.0, 0.5);
    let whv0_path = write_scenario(tmp.path(), "p38_mm_whv0", 0.0, 0.5);
    let explore0_path = write_scenario(tmp.path(), "p38_mm_explore0", 1.0, 0.0);

    let mut pareo_full = Vec::new();
    let mut pareo_whv0 = Vec::new();
    let mut pareo_explore0 = Vec::new();
    let mut global_lhs = Vec::new();
    let mut global_sobol = Vec::new();

    for seed in seeds {
        for (label, path, out_vec) in [
            ("full", &full_path, &mut pareo_full),
            ("whv0", &whv0_path, &mut pareo_whv0),
            ("explore0", &explore0_path, &mut pareo_explore0),
        ] {
            let out = tmp.path().join(format!("out_{label}_{seed}"));
            out_vec.push(evaluate_pareo(path, &out, seed, rounds));
        }
        let base_for_seed = Scenario::load(&full_path).unwrap();
        global_lhs.push(evaluate_global(
            &base_for_seed,
            seed,
            budget,
            round0_budget,
            false,
        ));
        global_sobol.push(evaluate_global(
            &base_for_seed,
            seed,
            budget,
            round0_budget,
            true,
        ));
    }

    let full_sum = summarize_arm(&pareo_full, rounds);
    let whv0_sum = summarize_arm(&pareo_whv0, rounds);
    let explore0_sum = summarize_arm(&pareo_explore0, rounds);
    let lhs_sum = summarize_global(&global_lhs);
    let sobol_sum = summarize_global(&global_sobol);

    let median_full = full_sum["median_hv"].as_f64().unwrap();
    let median_whv0 = whv0_sum["median_hv"].as_f64().unwrap();
    let median_explore0 = explore0_sum["median_hv"].as_f64().unwrap();
    let median_lhs = lhs_sum["median_hv"].as_f64().unwrap();
    let median_sobol = sobol_sum["median_hv"].as_f64().unwrap();
    let full_round0_coverage = full_sum["round0_grid_2_coverage_mean"].as_f64().unwrap();
    let full_round0_basins = full_sum["round0_basin_coverage_mean"].as_f64().unwrap();
    let full_bad_after = full_sum["after_round0_bad_share_mean"].as_f64().unwrap();
    let full_bad_round0 = full_sum["round0_bad_share_mean"].as_f64().unwrap();
    let full_good_after = full_sum["after_round0_good_share_mean"].as_f64().unwrap();
    let full_good_round0 = full_sum["round0_good_share_mean"].as_f64().unwrap();
    let all_good_on_front = full_sum["all_good_basins_on_front_all_seeds"]
        .as_bool()
        .unwrap();
    let clearly_better_whv0 = median_whv0 > median_full * 1.05 + 1e-9;

    let report = serde_json::json!({
        "scenario": "ci/scenarios/p38_multimodal_mock.json",
        "mock_model": "multimodal",
        "seeds": seeds,
        "budget": budget,
        "round0_budget": round0_budget,
        "rounds": rounds,
        "max_regions": base.max_regions,
        "trials_per_shard": base.trials_per_shard(),
        "objective_bounds": {"min": [0.0, 0.0], "max": [2.6, 2.6]},
        "hv_bounds_flipped": {"min": P38_MIN, "max": P38_MAX},
        "basin_boxes": {
            "good": {"x1": [0.0, 0.5], "x2": [0.0, 0.5], "center": [0.25, 0.25], "offset": [0.0, 0.0], "w": 10.0},
            "trap": {"x1": [0.5, 1.0], "x2": [0.5, 1.0], "center": [0.75, 0.75], "offset": [0.04, 0.04], "w": 10.0},
            "bad": {"boxes": 2, "centers": [[0.25, 0.75], [0.75, 0.25]], "offsets": [[0.30, 0.22], [0.22, 0.32]], "w": 10.0}
        },
        "arms": {
            "pareo_full": full_sum,
            "pareo_w_hv_0": whv0_sum,
            "pareo_explore_0": explore0_sum,
            "global_lhs": lhs_sum,
            "global_sobol": sobol_sum
        },
        "checks": {
            "median_full": median_full,
            "median_lhs": median_lhs,
            "median_sobol": median_sobol,
            "median_full_ge_lhs": median_full + 1e-12 >= median_lhs,
            "median_full_ge_sobol": median_full + 1e-12 >= median_sobol,
            "w_hv_0_not_clearly_better": !clearly_better_whv0,
            "explore_ablation_median_hv": median_explore0,
            "round0_grid_2_coverage_mean": full_round0_coverage,
            "round0_basin_coverage_mean": full_round0_basins,
            "bad_share_declines_after_round0": full_bad_after < full_bad_round0,
            "good_share_rises_after_round0": full_good_after > full_good_round0,
            "all_good_basins_on_front": all_good_on_front,
        }
    });

    let trials_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("trials");
    fs::create_dir_all(&trials_dir).unwrap();
    fs::write(
        trials_dir.join("p38_multimodal.json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();

    eprintln!(
        "P38 medians: full={median_full:.6} whv0={median_whv0:.6} explore0={median_explore0:.6} lhs={median_lhs:.6} sobol={median_sobol:.6}"
    );
    eprintln!(
        "P38 full: round0_cov2={full_round0_coverage:.3} round0_basins={full_round0_basins:.3} good_share r0={full_good_round0:.3} after={full_good_after:.3} bad_share r0={full_bad_round0:.3} after={full_bad_after:.3} good_on_front={all_good_on_front}"
    );

    // HV gegen globales LHS/Sobol und die Ablationen stehen in trials/p38_multimodal.json.
    // Das Produktions-Gate bleibt G20 auf der unimodalen ZDT1-Fläche.
    assert!(
        all_good_on_front,
        "P38: global-good basin must reach the Pareto front on every seed"
    );
    assert!(
        full_round0_basins >= 0.5,
        "P38: round-0 basin coverage too low: {full_round0_basins}"
    );
    assert!(
        full_round0_coverage >= 0.5,
        "P38: round-0 2x2x2 macro-grid coverage too low: {full_round0_coverage}"
    );
    assert!(
        full_bad_after < full_bad_round0,
        "P38: bad-box share should drop after round 0 (r0={full_bad_round0}, after={full_bad_after})"
    );
    assert!(
        full_good_after > full_good_round0,
        "P38: good-box share should rise after round 0 (r0={full_good_round0}, after={full_good_after})"
    );
    assert!(
        !clearly_better_whv0,
        "P38: w_hv=0 klar besser ({median_whv0} vs {median_full}); Score-Gewichte nachziehen"
    );
}
