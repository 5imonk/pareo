use crate::config::{MockModel, Scenario};
use crate::eval_client::{run_seeded_group, EvalBackend, EvalOutcome, SeedOutcome};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

/// Analytische 2D-KPIs: invertiertes ZDT1-Segment.
/// f1 = x0 (min), f2 = g * (1 - sqrt(f1/g)) mit g = 1 + 9 * mean(übrige Dims).
pub struct MockEvalBackend {
    pub scenario: Scenario,
    pub write_csv: bool,
}

impl MockEvalBackend {
    pub fn new(scenario: Scenario) -> Self {
        Self {
            scenario,
            write_csv: true,
        }
    }
}

/// Unit coordinates in the same encoding as the trust-region geometry.
/// `range`/`log_*` use `space::encode_params`; `list` is the index share.
/// `[0,1]`-`range` bleibt numerisch identisch zur früheren linearen Abbildung.
fn search_units(params: &BTreeMap<String, String>, scenario: &Scenario) -> Vec<f64> {
    if let Ok(xs) = crate::space::encode_params(&scenario.space.specs, params) {
        if xs.is_empty() {
            return vec![0.5];
        }
        return xs;
    }
    let mut xs = Vec::new();
    for spec in &scenario.space.specs {
        if spec.role != crate::config::Role::Search {
            continue;
        }
        if let Some(raw) = params.get(&spec.name) {
            if let Ok(v) = raw.parse::<f64>() {
                let lo = spec.lo.unwrap_or(0.0);
                let hi = spec.hi.unwrap_or(1.0);
                let u = if (hi - lo).abs() < 1e-15 {
                    0.0
                } else {
                    ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
                };
                xs.push(u);
            } else {
                xs.push(0.5);
            }
        }
    }
    if xs.is_empty() {
        xs.push(0.5);
    }
    xs
}

fn continuous_units(params: &BTreeMap<String, String>, scenario: &Scenario) -> Vec<f64> {
    let xs = search_units(params, scenario);
    crate::space::search_specs(&scenario.space.specs)
        .into_iter()
        .zip(xs)
        .filter(|(spec, _)| crate::space::is_continuous(spec))
        .map(|(_, u)| u)
        .collect()
}

fn first_list_value<'a>(
    params: &'a BTreeMap<String, String>,
    scenario: &'a Scenario,
) -> Option<&'a str> {
    for spec in &scenario.space.specs {
        if spec.role == crate::config::Role::Search && spec.mode == crate::config::SpecMode::List {
            return params.get(&spec.name).map(String::as_str);
        }
    }
    None
}

pub fn zdt1_inverted(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
    let xs = search_units(params, scenario);
    let f1 = xs[0];
    let rest = if xs.len() > 1 { &xs[1..] } else { &[][..] };
    let mean = if rest.is_empty() {
        0.0
    } else {
        rest.iter().sum::<f64>() / rest.len() as f64
    };
    let g = 1.0 + 9.0 * mean;
    let f2 = g * (1.0 - (f1 / g).sqrt());
    [f1, f2]
}

/// Cheap multimodal 2-objective landscape on three search variables `x0..x2`
/// in unit coordinates. `(x1, x2)` selects one of four quadrant basins;
/// `x0` is the shared trade-off axis. The global-good basin `(0.25, 0.25)` has
/// no offset, the attractive trap `(0.75, 0.75)` has a small offset
/// `(0.04, 0.04)` and is strictly dominated by the good basin, and the two
/// remaining quadrants are clearly bad. Within every basin the same quadratic
/// distance penalty applies, so moving toward its center lowers both objectives.
/// Missing `x1`/`x2` default to the basin boundary `0.5`.
pub fn multimodal(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
    let xs = search_units(params, scenario);
    let x0 = xs.first().copied().unwrap_or(0.5);
    let x1 = xs.get(1).copied().unwrap_or(0.5);
    let x2 = xs.get(2).copied().unwrap_or(0.5);
    let (c1, c2, off1, off2) = if x1 < 0.5 && x2 < 0.5 {
        (0.25, 0.25, 0.0, 0.0)
    } else if x1 >= 0.5 && x2 >= 0.5 {
        (0.75, 0.75, 0.04, 0.04)
    } else if x1 < 0.5 {
        (0.25, 0.75, 0.30, 0.22)
    } else {
        (0.75, 0.25, 0.22, 0.32)
    };
    const W: f64 = 10.0;
    let d2 = (x1 - c1) * (x1 - c1) + (x2 - c2) * (x2 - c2);
    let penalty = W * d2;
    [x0 + off1 + penalty, 1.0 - x0 + off2 + penalty]
}

/// ZDT1 auf den ersten zwei Suchdims; alle weiteren Dims ändern die KPIs nicht.
pub fn zdt1_nuisance(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
    let xs = search_units(params, scenario);
    let f1 = xs.first().copied().unwrap_or(0.5);
    let x1 = xs.get(1).copied().unwrap_or(0.0);
    let g = 1.0 + 9.0 * x1;
    let f2 = g * (1.0 - (f1 / g).sqrt());
    [f1, f2]
}

/// ZDT3-Segment: unterbrochene Front. f1 = x0, g wie ZDT1 über die übrigen Dims.
pub fn zdt3(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
    let xs = search_units(params, scenario);
    let f1 = xs.first().copied().unwrap_or(0.0);
    let rest = if xs.len() > 1 { &xs[1..] } else { &[][..] };
    let mean = if rest.is_empty() {
        0.0
    } else {
        rest.iter().sum::<f64>() / rest.len() as f64
    };
    let g = 1.0 + 9.0 * mean;
    let h = 1.0 - (f1 / g).sqrt() - (f1 / g) * (10.0 * std::f64::consts::PI * f1).sin();
    [f1, g * h]
}

/// Eine `list`-Kategorie wählt das Becken; zwei kontinuierliche Dims tragen
/// Trade-off `x0` und Abstand `x1` (Optimum `x1 = 0`).
pub fn list_basin(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
    let cont = continuous_units(params, scenario);
    let x0 = cont.first().copied().unwrap_or(0.5);
    let x1 = cont.get(1).copied().unwrap_or(0.5);
    let basin = first_list_value(params, scenario).unwrap_or("good");
    let (off1, off2) = match basin {
        "good" => (0.0, 0.0),
        "trap" => (0.04, 0.04),
        _ => (0.30, 0.22),
    };
    let penalty = 4.0 * x1 * x1;
    [x0 + off1 + penalty, 1.0 - x0 + off2 + penalty]
}

pub fn mock_values(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
    match scenario.eval.mock_model {
        MockModel::Zdt1 => zdt1_inverted(params, scenario),
        MockModel::Multimodal => multimodal(params, scenario),
        MockModel::Zdt3 => zdt3(params, scenario),
        MockModel::ListBasin => list_basin(params, scenario),
        MockModel::Zdt1Nuisance => zdt1_nuisance(params, scenario),
    }
}

/// v2 mock value: seed 0 is the exact model value; other seeds get a
/// deterministic shift so aggregation operators are distinguishable in tests.
/// No unseeded randomness.
pub fn seeded_mock_values(
    params: &BTreeMap<String, String>,
    scenario: &Scenario,
    seed: u64,
) -> [f64; 2] {
    let mut obj = mock_values(params, scenario);
    if seed != 0 {
        let h = crate::rng::hash_u64(&["pareo-mock-seed", &seed.to_string()]);
        let delta = 0.001 + ((h % 1000) as f64 / 1000.0) * 0.02;
        obj[0] += delta;
        obj[1] += delta;
    }
    obj
}

impl EvalBackend for MockEvalBackend {
    fn evaluate(
        &self,
        params: &BTreeMap<String, String>,
        work_dir: &Path,
        timeout: Duration,
    ) -> EvalOutcome {
        if self.scenario.uses_pareo_seeds() {
            return run_seeded_group(
                &self.scenario,
                work_dir,
                timeout,
                |seed, seed_dir, _remaining| {
                    let start = Instant::now();
                    let obj = seeded_mock_values(params, &self.scenario, seed);
                    if self.write_csv {
                        let _ = fs::create_dir_all(seed_dir);
                        let path = seed_dir.join(&self.scenario.eval.csv);
                        let header = format!(
                            "{},{}\n",
                            self.scenario.objectives[0].name, self.scenario.objectives[1].name
                        );
                        let row = format!("{},{}\n", obj[0], obj[1]);
                        let _ = fs::write(path, format!("{header}{row}"));
                    }
                    SeedOutcome::Ok {
                        row: vec![obj[0], obj[1]],
                        elapsed_s: start.elapsed().as_secs_f64().max(1e-6),
                    }
                },
            );
        }
        let start = Instant::now();
        let obj = mock_values(params, &self.scenario);
        if self.write_csv {
            let _ = fs::create_dir_all(work_dir);
            let path = work_dir.join(&self.scenario.eval.csv);
            let header = format!(
                "{},{}\n",
                self.scenario.objectives[0].name, self.scenario.objectives[1].name
            );
            let row = format!("{},{}\n", obj[0], obj[1]);
            let _ = fs::write(path, format!("{header}{row}"));
        }
        EvalOutcome::Ok {
            obj,
            elapsed_s: start.elapsed().as_secs_f64().max(1e-6),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Scenario;

    fn scenario() -> Scenario {
        serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0},
                {"name":"x1","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]}
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn mock_front_improves_when_x1_zero() {
        let s = scenario();
        let mut a = BTreeMap::new();
        a.insert("x0".into(), "0.25".into());
        a.insert("x1".into(), "0.0".into());
        let mut b = BTreeMap::new();
        b.insert("x0".into(), "0.25".into());
        b.insert("x1".into(), "1.0".into());
        let fa = zdt1_inverted(&a, &s);
        let fb = zdt1_inverted(&b, &s);
        assert!(fa[1] < fb[1]);
        assert!((fa[0] - 0.25).abs() < 1e-12);
    }

    #[test]
    fn mock_writes_declared_csv() {
        let s = scenario();
        let backend = MockEvalBackend::new(s);
        let dir = std::env::temp_dir().join("pareo-mock-csv");
        let _ = fs::remove_dir_all(&dir);
        let mut p = BTreeMap::new();
        p.insert("x0".into(), "0.1".into());
        p.insert("x1".into(), "0.2".into());
        let out = backend.evaluate(&p, &dir, Duration::from_secs(1));
        match out {
            EvalOutcome::Ok { obj, .. } => {
                assert!(obj[0].is_finite());
                let csv = fs::read_to_string(dir.join("summary.csv")).unwrap();
                assert!(csv.contains("f1,f2"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn mock_pareo_seeds_loop_and_aggregate_per_objective() {
        let mut s = scenario();
        s.repeat_aggregation.source = crate::config::AggSource::Pareo;
        s.repeat_aggregation.repeat_agg = "median".into();
        s.eval.repeat_rows = Some(crate::config::RepeatRows::PerSeed);
        s.eval.n_repeats = Some(3);
        s.eval.seed_base = 0;
        s.repeat_aggregation.per_objective.insert(
            "f1".into(),
            crate::config::ObjectiveAgg {
                repeat_agg: "median".into(),
                repeat_agg_param: 0.0,
            },
        );
        s.repeat_aggregation.per_objective.insert(
            "f2".into(),
            crate::config::ObjectiveAgg {
                repeat_agg: "mean".into(),
                repeat_agg_param: 0.0,
            },
        );
        let backend = MockEvalBackend::new(s.clone());
        let dir = std::env::temp_dir().join("pareo-mock-pareo-seeds");
        let _ = fs::remove_dir_all(&dir);
        let mut p = BTreeMap::new();
        p.insert("x0".into(), "0.25".into());
        p.insert("x1".into(), "0.5".into());
        let values: Vec<[f64; 2]> = (0..3)
            .map(|seed| seeded_mock_values(&p, &s, seed))
            .collect();
        assert_eq!(values[0], zdt1_inverted(&p, &s));
        assert_ne!(values[0], values[1]);
        match backend.evaluate(&p, &dir, Duration::from_secs(1)) {
            EvalOutcome::Ok { obj, .. } => {
                let mut f1s: Vec<f64> = values.iter().map(|v| v[0]).collect();
                f1s.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let f2_mean = values.iter().map(|v| v[1]).sum::<f64>() / 3.0;
                assert!((obj[0] - f1s[1]).abs() < 1e-12);
                assert!((obj[1] - f2_mean).abs() < 1e-12);
            }
            other => panic!("{other:?}"),
        }
        for seed in 0..3 {
            assert!(dir.join(format!("seed-{seed}/summary.csv")).exists());
        }
    }

    #[test]
    fn multimodal_basins_have_expected_offsets_and_domination() {
        let mut s = scenario();
        s.eval.mock_model = crate::config::MockModel::Multimodal;
        s.space.specs.push(
            serde_json::from_value(serde_json::json!({
                "name": "x2",
                "role": "search",
                "mode": "range",
                "lo": 0.0,
                "hi": 1.0
            }))
            .unwrap(),
        );
        let p = |x0: &str, x1: &str, x2: &str| -> BTreeMap<String, String> {
            BTreeMap::from([
                ("x0".into(), x0.into()),
                ("x1".into(), x1.into()),
                ("x2".into(), x2.into()),
            ])
        };
        let good = multimodal(&p("0.4", "0.25", "0.25"), &s);
        assert!((good[0] - 0.4).abs() < 1e-12);
        assert!((good[1] - 0.6).abs() < 1e-12);
        let trap = multimodal(&p("0.4", "0.75", "0.75"), &s);
        assert!(good[0] < trap[0] && good[1] < trap[1]);
        let bad_a = multimodal(&p("0.4", "0.25", "0.75"), &s);
        let bad_b = multimodal(&p("0.4", "0.75", "0.25"), &s);
        assert!(trap[0] < bad_a[0] && trap[1] < bad_a[1]);
        assert!(trap[0] < bad_b[0] && trap[1] < bad_b[1]);
        let away = multimodal(&p("0.4", "0.35", "0.35"), &s);
        assert!(good[0] < away[0] && good[1] < away[1]);
        assert_eq!(mock_values(&p("0.4", "0.25", "0.25"), &s), good);
        let seed1 = seeded_mock_values(&p("0.4", "0.25", "0.25"), &s, 1);
        assert_ne!(seed1, good);
    }

    #[test]
    fn encode_matches_unit_range_and_log_int() {
        let mut s = scenario();
        s.space.specs[1] = serde_json::from_value(serde_json::json!({
            "name": "k",
            "role": "search",
            "mode": "log_int",
            "lo": 32.0,
            "hi": 512.0
        }))
        .unwrap();
        let p_lo = BTreeMap::from([("x0".into(), "0.25".into()), ("k".into(), "32".into())]);
        let p_hi = BTreeMap::from([("x0".into(), "0.25".into()), ("k".into(), "512".into())]);
        let flo = zdt1_inverted(&p_lo, &s);
        let fhi = zdt1_inverted(&p_hi, &s);
        assert!(flo[1] < fhi[1]);
        let encoded = crate::space::encode_params(&s.space.specs, &p_lo).unwrap();
        assert!((encoded[1] - 0.0).abs() < 1e-12);
    }

    #[test]
    fn zdt1_nuisance_ignores_extra_dims() {
        let mut s = scenario();
        s.eval.mock_model = crate::config::MockModel::Zdt1Nuisance;
        s.space.specs.push(
            serde_json::from_value(serde_json::json!({
                "name": "x2",
                "role": "search",
                "mode": "range",
                "lo": 0.0,
                "hi": 1.0
            }))
            .unwrap(),
        );
        let a = BTreeMap::from([
            ("x0".into(), "0.3".into()),
            ("x1".into(), "0.1".into()),
            ("x2".into(), "0.0".into()),
        ]);
        let b = BTreeMap::from([
            ("x0".into(), "0.3".into()),
            ("x1".into(), "0.1".into()),
            ("x2".into(), "1.0".into()),
        ]);
        assert_eq!(zdt1_nuisance(&a, &s), zdt1_nuisance(&b, &s));
        assert_ne!(zdt1_inverted(&a, &s), zdt1_inverted(&b, &s));
    }

    #[test]
    fn zdt3_front_can_be_negative_and_depends_on_distance() {
        let s = scenario();
        let on = BTreeMap::from([("x0".into(), "0.2".into()), ("x1".into(), "0.0".into())]);
        let off = BTreeMap::from([("x0".into(), "0.2".into()), ("x1".into(), "1.0".into())]);
        let a = zdt3(&on, &s);
        let b = zdt3(&off, &s);
        assert!(a[1] < b[1]);
        assert!((a[0] - 0.2).abs() < 1e-12);
    }

    #[test]
    fn list_basin_good_dominates_trap_and_ignores_list_in_box_coords() {
        let mut s = scenario();
        s.eval.mock_model = crate::config::MockModel::ListBasin;
        s.space.specs.push(
            serde_json::from_value(serde_json::json!({
                "name": "basin",
                "role": "search",
                "mode": "list",
                "values": ["good", "trap", "bad"]
            }))
            .unwrap(),
        );
        let p = |basin: &str, x1: &str| {
            BTreeMap::from([
                ("x0".into(), "0.4".into()),
                ("x1".into(), x1.into()),
                ("basin".into(), basin.into()),
            ])
        };
        let good = list_basin(&p("good", "0.0"), &s);
        let trap = list_basin(&p("trap", "0.0"), &s);
        let bad = list_basin(&p("bad", "0.0"), &s);
        assert!(good[0] < trap[0] && good[1] < trap[1]);
        assert!(trap[0] < bad[0] && trap[1] < bad[1]);
        let away = list_basin(&p("good", "1.0"), &s);
        assert!(good[0] < away[0] && good[1] < away[1]);
    }
}
