use crate::config::{Objective, Sense};
use crate::trial::{sense_flip, Trial};

#[derive(Debug, Clone)]
pub struct Point {
    pub raw: [f64; 2],
    pub g: [f64; 2],
    pub run_id: String,
    pub param_hash: String,
    pub index: usize,
}

impl Point {
    pub fn from_trial(trial: &Trial, objectives: &[Objective], index: usize) -> Self {
        Self {
            raw: trial.obj,
            g: [
                sense_flip(trial.obj[0], objectives[0].sense),
                sense_flip(trial.obj[1], objectives[1].sense),
            ],
            run_id: trial.run_id.clone(),
            param_hash: trial.param_hash.clone(),
            index,
        }
    }
}

/// Laumanns additive ε-dominance on already sense-flipped values (larger is better).
pub fn eps_dominates(a: [f64; 2], b: [f64; 2], eps: [f64; 2]) -> bool {
    a[0] + eps[0] >= b[0] && a[1] + eps[1] >= b[1]
}

pub fn mutually_eps(a: [f64; 2], b: [f64; 2], eps: [f64; 2]) -> bool {
    eps_dominates(a, b, eps) && eps_dominates(b, a, eps)
}

pub fn strictly_eps_dominates(a: [f64; 2], b: [f64; 2], eps: [f64; 2]) -> bool {
    eps_dominates(a, b, eps) && !eps_dominates(b, a, eps)
}

/// Tie-break: better primary (g0), then secondary (g1), then older run_id (lexicographically smaller).
/// Returns true if `a` should be kept over `b`.
pub fn prefer_a(a: &Point, b: &Point) -> bool {
    if (a.g[0] - b.g[0]).abs() > 1e-15 {
        return a.g[0] > b.g[0];
    }
    if (a.g[1] - b.g[1]).abs() > 1e-15 {
        return a.g[1] > b.g[1];
    }
    a.run_id <= b.run_id
}

pub fn better_kpi(new: &Point, old: &Point, eps: [f64; 2]) -> bool {
    if strictly_eps_dominates(new.g, old.g, eps) {
        return true;
    }
    if strictly_eps_dominates(old.g, new.g, eps) {
        return false;
    }
    prefer_a(new, old)
}

/// 2D non-dominated set with Laumanns ε and one representative per mutual-ε group.
pub fn pareto_front(points: &[Point], eps: [f64; 2]) -> Vec<Point> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut kept: Vec<Point> = Vec::new();
    for p in points {
        let mut dominated = false;
        let mut drop = Vec::new();
        for (i, q) in kept.iter().enumerate() {
            if strictly_eps_dominates(q.g, p.g, eps) {
                dominated = true;
                break;
            }
            if strictly_eps_dominates(p.g, q.g, eps) {
                drop.push(i);
                continue;
            }
            if mutually_eps(p.g, q.g, eps) {
                if prefer_a(q, p) {
                    dominated = true;
                    break;
                } else {
                    drop.push(i);
                }
            }
        }
        if dominated {
            continue;
        }
        for i in drop.into_iter().rev() {
            kept.remove(i);
        }
        kept.push(p.clone());
    }
    kept
}

/// Exact 2D ND (ε=0) via sort sweep, then representative handling is included in pareto_front.
pub fn hypervolume_2d(front: &[Point], ref_point: [f64; 2]) -> f64 {
    let mut pts: Vec<[f64; 2]> = front
        .iter()
        .filter(|p| p.g[0] > ref_point[0] && p.g[1] > ref_point[1])
        .map(|p| p.g)
        .collect();
    if pts.is_empty() {
        return 0.0;
    }
    pts.sort_by(|a, b| {
        b[0].partial_cmp(&a[0])
            .unwrap()
            .then(b[1].partial_cmp(&a[1]).unwrap())
    });
    let mut hv = 0.0;
    let mut best_y = ref_point[1];
    let mut prev_x = None;
    // Sweep from high x to low x; each point contributes a slab down to ref.
    let mut cleaned = Vec::new();
    for p in pts {
        if p[1] > best_y {
            cleaned.push(p);
            best_y = p[1];
        }
    }
    // cleaned is decreasing in x, increasing in y
    cleaned.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
    let mut last_y = ref_point[1];
    // walk from right (max x) to left
    for p in cleaned.iter().rev() {
        let width = p[0] - ref_point[0];
        let height = p[1] - last_y;
        if width > 0.0 && height > 0.0 {
            hv += width * height;
        }
        last_y = last_y.max(p[1]);
        prev_x = Some(p[0]);
    }
    let _ = prev_x;
    hv
}

pub fn hv_contribution(front: &[Point], point: &Point, ref_point: [f64; 2], eps: [f64; 2]) -> f64 {
    let hv_all = hypervolume_2d(&pareto_front(front, eps), ref_point);
    let without: Vec<Point> = front
        .iter()
        .filter(|p| p.param_hash != point.param_hash)
        .cloned()
        .collect();
    let hv_wo = hypervolume_2d(&pareto_front(&without, eps), ref_point);
    (hv_all - hv_wo).max(0.0)
}

pub fn normalize_bounds(values: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2])> {
    if values.is_empty() {
        return None;
    }
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for v in values {
        for i in 0..2 {
            min[i] = min[i].min(v[i]);
            max[i] = max[i].max(v[i]);
        }
    }
    Some((min, max))
}

pub fn scale_g(g: [f64; 2], min: [f64; 2], max: [f64; 2], floor: f64) -> [f64; 2] {
    let mut out = [0.0; 2];
    for i in 0..2 {
        let delta = (max[i] - min[i]).max(floor);
        out[i] = (g[i] - min[i]) / delta;
    }
    out
}

/// G17: per-objective additive ε from archive sample standard deviation.
/// Returns `(epsilon, std)` or `None` while fewer than `min_trials` values exist.
pub fn variance_epsilon(
    values: &[[f64; 2]],
    factor: f64,
    min_trials: u32,
    max: Option<[f64; 2]>,
) -> Option<([f64; 2], [f64; 2])> {
    let n = values.len();
    if n < 2 || (n as u32) < min_trials {
        return None;
    }
    let mut std = [0.0; 2];
    for i in 0..2 {
        let mean = values.iter().map(|v| v[i]).sum::<f64>() / n as f64;
        let var = values.iter().map(|v| (v[i] - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
        if !var.is_finite() || var < 0.0 {
            return None;
        }
        std[i] = var.sqrt();
    }
    let mut eps = [factor * std[0], factor * std[1]];
    if let Some(cap) = max {
        eps[0] = eps[0].min(cap[0]);
        eps[1] = eps[1].min(cap[1]);
    }
    if !eps[0].is_finite() || !eps[1].is_finite() || eps[0] < 0.0 || eps[1] < 0.0 {
        return None;
    }
    Some((eps, std))
}

pub fn scale_eps(eps: [f64; 2], min: [f64; 2], max: [f64; 2], floor: f64) -> [f64; 2] {
    [
        eps[0] / (max[0] - min[0]).max(floor),
        eps[1] / (max[1] - min[1]).max(floor),
    ]
}

pub fn default_hv_ref() -> [f64; 2] {
    [-0.05, -0.05]
}

pub fn objectives_senses(objectives: &[Objective]) -> [Sense; 2] {
    [objectives[0].sense, objectives[1].sense]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(g0: f64, g1: f64, id: &str, idx: usize) -> Point {
        Point {
            raw: [g0, g1],
            g: [g0, g1],
            run_id: id.into(),
            param_hash: format!("h{idx}"),
            index: idx,
        }
    }

    #[test]
    fn mutual_eps_keeps_one() {
        let pts = vec![pt(1.0, 1.0, "a", 0), pt(1.04, 0.97, "b", 1)];
        let front = pareto_front(&pts, [0.05, 0.05]);
        assert_eq!(front.len(), 1);
    }

    #[test]
    fn strict_eps_drops_worse() {
        let pts = vec![pt(1.0, 1.0, "a", 0), pt(0.5, 0.5, "b", 1)];
        let front = pareto_front(&pts, [0.0, 0.0]);
        assert_eq!(front.len(), 1);
        assert_eq!(front[0].run_id, "a");
    }

    #[test]
    fn eps_zero_is_exact_nd() {
        let pts = vec![
            pt(1.0, 0.0, "a", 0),
            pt(0.0, 1.0, "b", 1),
            pt(0.2, 0.0, "c", 2),
        ];
        let front = pareto_front(&pts, [0.0, 0.0]);
        assert_eq!(front.len(), 2);
        assert!(front.iter().all(|p| p.run_id != "c"));
    }

    #[test]
    fn hv_eps_le_hv_strict() {
        let pts = vec![
            pt(1.0, 0.2, "a", 0),
            pt(0.8, 0.4, "b", 1),
            pt(0.2, 1.0, "c", 2),
            pt(0.81, 0.39, "d", 3),
        ];
        let strict = pareto_front(&pts, [0.0, 0.0]);
        let eps = pareto_front(&pts, [0.05, 0.05]);
        let href = [-0.05, -0.05];
        let hv_s = hypervolume_2d(&strict, href);
        let hv_e = hypervolume_2d(&eps, href);
        assert!(hv_e <= hv_s + 1e-12);
        assert!(eps.len() <= strict.len());
    }

    #[test]
    fn variance_epsilon_scales_sample_std_and_respects_min_and_cap() {
        let vals = [[0.0, 10.0], [2.0, 12.0], [4.0, 14.0]];
        let (eps, std) = variance_epsilon(&vals, 0.25, 3, None).unwrap();
        // sample std of [0,2,4] = 2.0; of [10,12,14] = 2.0
        assert!((std[0] - 2.0).abs() < 1e-12 && (std[1] - 2.0).abs() < 1e-12);
        assert!((eps[0] - 0.5).abs() < 1e-12 && (eps[1] - 0.5).abs() < 1e-12);
        assert!(variance_epsilon(&vals, 0.25, 4, None).is_none());
        let (capped, _) = variance_epsilon(&vals, 0.25, 3, Some([0.1, 0.2])).unwrap();
        assert!((capped[0] - 0.1).abs() < 1e-12 && (capped[1] - 0.2).abs() < 1e-12);
    }

    #[test]
    fn incomparable_both_stay() {
        let pts = vec![pt(1.0, 0.1, "a", 0), pt(0.1, 1.0, "b", 1)];
        let front = pareto_front(&pts, [0.0, 0.0]);
        assert_eq!(front.len(), 2);
    }

    #[test]
    fn hv_contribution_uses_stable_identity_not_slice_index() {
        let pts = vec![
            pt(1.0, 0.2, "a", 0),
            pt(0.8, 0.4, "b", 1),
            pt(0.2, 1.0, "c", 2),
        ];
        let front = pareto_front(&pts, [0.0, 0.0]);
        let mut probe = front[1].clone();
        // A standalone point slice always starts at index 0; contribution must still find it.
        probe.index = 0;
        let c = hv_contribution(&front, &probe, [-0.05, -0.05], [0.0, 0.0]);
        assert!(c > 1e-9, "middle front point must contribute, got {c}");
        let absent = pt(0.5, 0.5, "missing", 99);
        assert_eq!(
            hv_contribution(&front, &absent, [-0.05, -0.05], [0.0, 0.0]),
            0.0
        );
    }
}
