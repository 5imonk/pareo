use crate::config::Scenario;
use crate::eval_client::{EvalBackend, EvalOutcome};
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

pub fn zdt1_inverted(params: &BTreeMap<String, String>, scenario: &Scenario) -> [f64; 2] {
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

impl EvalBackend for MockEvalBackend {
    fn evaluate(
        &self,
        params: &BTreeMap<String, String>,
        work_dir: &Path,
        _timeout: Duration,
    ) -> EvalOutcome {
        let start = Instant::now();
        let obj = zdt1_inverted(params, &self.scenario);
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
    use std::path::PathBuf;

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
        let _ = PathBuf::from(dir);
    }
}
