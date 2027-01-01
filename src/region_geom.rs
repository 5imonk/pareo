use rand::Rng;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HyperBox {
    pub lo: Vec<f64>,
    pub hi: Vec<f64>,
}

impl HyperBox {
    pub fn unit(d: usize) -> Self {
        Self {
            lo: vec![0.0; d],
            hi: vec![1.0; d],
        }
    }

    pub fn dim(&self) -> usize {
        self.lo.len()
    }

    pub fn volume(&self) -> f64 {
        if self.lo.is_empty() {
            return 1.0;
        }
        self.lo
            .iter()
            .zip(self.hi.iter())
            .map(|(l, h)| (h - l).max(0.0))
            .product()
    }

    pub fn contains(&self, x: &[f64]) -> bool {
        self.lo
            .iter()
            .zip(self.hi.iter())
            .zip(x.iter())
            .all(|((l, h), v)| *v >= *l - 1e-12 && *v <= *h + 1e-12)
    }
}

pub fn trust_box(center: &[f64], l: f64, clip_to: &HyperBox) -> HyperBox {
    trust_box_lengths(center, &vec![l; center.len()], clip_to)
}

/// Axis-aligned trust box with per-dimension edge lengths `L_i`.
pub fn trust_box_lengths(center: &[f64], lengths: &[f64], clip_to: &HyperBox) -> HyperBox {
    let d = center.len();
    let mut lo = Vec::with_capacity(d);
    let mut hi = Vec::with_capacity(d);
    for i in 0..d {
        let half = lengths.get(i).copied().unwrap_or(0.0) / 2.0;
        let mut a = center[i] - half;
        let mut b = center[i] + half;
        a = a.max(0.0).max(clip_to.lo.get(i).copied().unwrap_or(0.0));
        b = b.min(1.0).min(clip_to.hi.get(i).copied().unwrap_or(1.0));
        if a > b {
            a = clip_to.lo.get(i).copied().unwrap_or(0.0);
            b = clip_to.hi.get(i).copied().unwrap_or(1.0);
        }
        lo.push(a);
        hi.push(b);
    }
    HyperBox { lo, hi }
}

pub fn geometric_mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut log_sum = 0.0;
    for v in values {
        if *v <= 0.0 {
            return 0.0;
        }
        log_sum += v.ln();
    }
    (log_sum / values.len() as f64).exp()
}

pub fn union_box(a: &HyperBox, b: &HyperBox, clip_to: &HyperBox) -> HyperBox {
    let d = a.dim();
    let mut lo = Vec::with_capacity(d);
    let mut hi = Vec::with_capacity(d);
    for i in 0..d {
        lo.push(a.lo[i].min(b.lo[i]).max(clip_to.lo[i]).max(0.0));
        hi.push(a.hi[i].max(b.hi[i]).min(clip_to.hi[i]).min(1.0));
    }
    HyperBox { lo, hi }
}

pub fn project_to_box(x: &[f64], b: &HyperBox) -> Vec<f64> {
    x.iter()
        .enumerate()
        .map(|(i, v)| v.clamp(b.lo[i], b.hi[i]))
        .collect()
}

pub fn intersection_volume(a: &HyperBox, b: &HyperBox) -> f64 {
    if a.dim() == 0 {
        return 1.0;
    }
    let mut vol = 1.0;
    for i in 0..a.dim() {
        let lo = a.lo[i].max(b.lo[i]);
        let hi = a.hi[i].min(b.hi[i]);
        let w = (hi - lo).max(0.0);
        if w == 0.0 {
            return 0.0;
        }
        vol *= w;
    }
    vol
}

pub fn overlap_ratio(a: &HyperBox, b: &HyperBox) -> f64 {
    let inter = intersection_volume(a, b);
    let denom = a.volume().min(b.volume());
    if denom <= 0.0 {
        0.0
    } else {
        (inter / denom).clamp(0.0, 1.0)
    }
}

pub fn l2(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
}

pub fn lhs(n: usize, d: usize, rng: &mut impl Rng) -> Vec<Vec<f64>> {
    if d == 0 {
        return vec![Vec::new(); n];
    }
    let cols: Vec<Vec<f64>> = (0..d)
        .map(|_| {
            let mut bins: Vec<f64> = (0..n)
                .map(|i| (i as f64 + rng.gen::<f64>()) / n as f64)
                .collect();
            // Fisher-Yates
            for i in (1..n).rev() {
                let j = rng.gen_range(0..=i);
                bins.swap(i, j);
            }
            bins
        })
        .collect();
    (0..n)
        .map(|i| (0..d).map(|j| cols[j][i]).collect())
        .collect()
}

pub fn fps(n: usize, candidates: &[Vec<f64>], first: Vec<f64>) -> Vec<Vec<f64>> {
    if n == 0 {
        return Vec::new();
    }
    let mut chosen = vec![first.clone()];
    let mut used = vec![false; candidates.len()];
    for (idx, c) in candidates.iter().enumerate() {
        if l2(&first, c) <= 1e-12 {
            used[idx] = true;
        }
    }
    while chosen.len() < n {
        let mut best: Option<usize> = None;
        let mut best_d = 0.0;
        for (idx, c) in candidates.iter().enumerate() {
            if used[idx] {
                continue;
            }
            let d = chosen
                .iter()
                .map(|p| l2(p, c))
                .fold(f64::INFINITY, f64::min);
            if d > best_d + 1e-12 {
                best_d = d;
                best = Some(idx);
            }
        }
        match best {
            Some(idx) => {
                used[idx] = true;
                chosen.push(candidates[idx].clone());
            }
            None => break,
        }
    }
    chosen
}

pub fn sample_in_box(b: &HyperBox, rng: &mut impl Rng) -> Vec<f64> {
    b.lo.iter()
        .zip(b.hi.iter())
        .map(|(l, h)| {
            if (h - l).abs() < 1e-15 {
                *l
            } else {
                rng.gen_range(*l..=*h)
            }
        })
        .collect()
}

pub fn lhs_in_box(n: usize, b: &HyperBox, rng: &mut impl Rng) -> Vec<Vec<f64>> {
    let d = b.dim();
    lhs(n, d, rng)
        .into_iter()
        .map(|u| {
            u.into_iter()
                .enumerate()
                .map(|(i, t)| b.lo[i] + t * (b.hi[i] - b.lo[i]))
                .collect()
        })
        .collect()
}

/// Map continuous coords into a full search-unit vector; categories filled independently.
pub fn embed_continuous(
    continuous: &[f64],
    n_search: usize,
    continuous_index: &[usize],
    rng: &mut impl Rng,
) -> Vec<f64> {
    let mut unit = vec![0.0; n_search];
    for (k, &idx) in continuous_index.iter().enumerate() {
        if idx < n_search && k < continuous.len() {
            unit[idx] = continuous[k];
        }
    }
    for (i, slot) in unit.iter_mut().enumerate().take(n_search) {
        if !continuous_index.contains(&i) {
            *slot = rng.gen::<f64>();
        }
    }
    unit
}

pub fn continuous_indices(specs: &[crate::config::SearchSpec]) -> Vec<usize> {
    crate::space::search_specs(specs)
        .iter()
        .enumerate()
        .filter(|(_, s)| crate::space::is_continuous(s))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn anisotropic_trust_box_uses_per_axis_lengths() {
        let b = trust_box_lengths(&[0.5, 0.5], &[0.8, 0.2], &HyperBox::unit(2));
        assert!((b.hi[0] - b.lo[0] - 0.8).abs() < 1e-12);
        assert!((b.hi[1] - b.lo[1] - 0.2).abs() < 1e-12);
    }

    #[test]
    fn trust_box_clips_to_unit_and_footprint() {
        let foot = HyperBox {
            lo: vec![0.1, 0.1],
            hi: vec![0.9, 0.9],
        };
        let b = trust_box(&[0.15, 0.85], 0.8, &foot);
        assert!(b.lo[0] >= 0.1 - 1e-12);
        assert!(b.hi[1] <= 0.9 + 1e-12);
        assert!(b.lo[0] >= 0.0);
        assert!(b.hi[0] <= 1.0);
    }

    #[test]
    fn projection_stays_in_box() {
        let b = HyperBox {
            lo: vec![0.2, 0.2],
            hi: vec![0.4, 0.5],
        };
        let p = project_to_box(&[0.0, 0.9], &b);
        assert_eq!(p, vec![0.2, 0.5]);
    }

    #[test]
    fn overlap_identical_is_one() {
        let b = HyperBox::unit(2);
        assert!((overlap_ratio(&b, &b) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn fps_spreads() {
        let cands = vec![
            vec![0.0, 0.0],
            vec![1.0, 0.0],
            vec![0.0, 1.0],
            vec![1.0, 1.0],
            vec![0.5, 0.5],
        ];
        let pts = fps(3, &cands, vec![0.0, 0.0]);
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[0], vec![0.0, 0.0]);
    }

    #[test]
    fn fps_dedups_and_stops_when_candidates_are_exhausted() {
        let cands = vec![
            vec![0.0, 0.0],
            vec![0.0, 0.0],
            vec![1.0, 0.0],
            vec![1.0, 0.0],
        ];
        let pts = fps(5, &cands, vec![0.0, 0.0]);
        assert_eq!(pts, vec![vec![0.0, 0.0], vec![1.0, 0.0]]);
    }

    #[test]
    fn lhs_covers_bins() {
        let mut rng = ChaCha8Rng::seed_from_u64(1);
        let pts = lhs(8, 2, &mut rng);
        assert_eq!(pts.len(), 8);
        assert!(pts.iter().all(|p| p.iter().all(|v| *v >= 0.0 && *v <= 1.0)));
    }
}
