use crate::region_geom::{lhs_in_box, sample_in_box, HyperBox};
use rand::Rng;
use rand_chacha::ChaCha8Rng;

/// Scenario-level sampler request (G19).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SamplerRequest {
    Lhs,
    Sobol,
    Nsga2,
    SmsEmoa,
    Auto,
}

impl SamplerRequest {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.to_ascii_lowercase().as_str() {
            "lhs" => Some(Self::Lhs),
            "sobol" => Some(Self::Sobol),
            "nsga2" => Some(Self::Nsga2),
            "smsemoa" => Some(Self::SmsEmoa),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lhs => "lhs",
            Self::Sobol => "sobol",
            Self::Nsga2 => "nsga2",
            Self::SmsEmoa => "smsemoa",
            Self::Auto => "auto",
        }
    }

    /// Resolve `auto` with the shard trial budget threshold (default 32).
    /// `nsga2` / `smsemoa` with less than 4 trials per shard falls back to `sobol`.
    pub fn resolve(self, n_trials: u32, threshold: u32) -> SamplerAlgorithm {
        match self {
            Self::Lhs => SamplerAlgorithm::Lhs,
            Self::Sobol => SamplerAlgorithm::Sobol,
            Self::Nsga2 => {
                if n_trials >= 4 {
                    SamplerAlgorithm::Nsga2
                } else {
                    SamplerAlgorithm::Sobol
                }
            }
            Self::SmsEmoa => {
                if n_trials >= 4 {
                    SamplerAlgorithm::SmsEmoa
                } else {
                    SamplerAlgorithm::Sobol
                }
            }
            Self::Auto => {
                if n_trials > threshold && n_trials >= 4 {
                    SamplerAlgorithm::Nsga2
                } else {
                    SamplerAlgorithm::Sobol
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SamplerAlgorithm {
    Lhs,
    Sobol,
    Nsga2,
    SmsEmoa,
}

impl SamplerAlgorithm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lhs => "lhs",
            Self::Sobol => "sobol",
            Self::Nsga2 => "nsga2",
            Self::SmsEmoa => "smsemoa",
        }
    }

    pub fn is_online(self) -> bool {
        matches!(self, Self::Nsga2 | Self::SmsEmoa)
    }
}

/// Scrambled Sobol sequence in `[0,1)^d` (Owen-scrambled via `sobol_burley`).
pub fn sobol(n: usize, d: usize, seed: u64) -> Vec<Vec<f64>> {
    if d == 0 {
        return vec![Vec::new(); n];
    }
    let base_seed = (seed as u32) ^ ((seed >> 32) as u32);
    (0..n)
        .map(|i| {
            (0..d)
                .map(|dim| {
                    let set = (dim / 256) as u32;
                    let dim_in_set = (dim % 256) as u32;
                    let s = base_seed.wrapping_add(set.wrapping_mul(0x9E37_79B9));
                    sobol_burley::sample(i as u32, dim_in_set, s) as f64
                })
                .collect()
        })
        .collect()
}

pub fn sobol_in_box(n: usize, b: &HyperBox, seed: u64) -> Vec<Vec<f64>> {
    let d = b.dim();
    sobol(n, d, seed)
        .into_iter()
        .map(|u| {
            u.into_iter()
                .enumerate()
                .map(|(i, t)| b.lo[i] + t.clamp(0.0, 1.0) * (b.hi[i] - b.lo[i]))
                .collect()
        })
        .collect()
}

/// Batch generation used by lhs/sobol split samplers.
pub fn batch_in_box(
    alg: SamplerAlgorithm,
    n: usize,
    b: &HyperBox,
    rng: &mut impl Rng,
) -> Vec<Vec<f64>> {
    match alg {
        SamplerAlgorithm::Lhs => lhs_in_box(n, b, rng),
        SamplerAlgorithm::Sobol => {
            let seed = rng.gen::<u64>();
            sobol_in_box(n, b, seed)
        }
        SamplerAlgorithm::Nsga2 | SamplerAlgorithm::SmsEmoa => Vec::new(),
    }
}

#[derive(Debug, Clone)]
pub struct Individual {
    pub x: Vec<f64>,
    /// Minimization fitness (lower is better), i.e. `-sense_flip(objective)`.
    pub f: [f64; 2],
}

fn dominates(a: [f64; 2], b: [f64; 2]) -> bool {
    let le = a[0] <= b[0] && a[1] <= b[1];
    let lt = a[0] < b[0] || a[1] < b[1];
    le && lt
}

/// NSGA-II fast non-dominated sorting on 2 objectives.
/// Returns (rank per individual, fronts sorted best-first).
pub fn nondominated_sort(fits: &[[f64; 2]]) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = fits.len();
    let mut s: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut np = vec![0usize; n];
    for i in 0..n {
        for j in (i + 1)..n {
            if dominates(fits[i], fits[j]) {
                s[i].push(j);
                np[j] += 1;
            } else if dominates(fits[j], fits[i]) {
                s[j].push(i);
                np[i] += 1;
            }
        }
    }
    let mut rank = vec![usize::MAX; n];
    let mut fronts = Vec::new();
    let mut current: Vec<usize> = (0..n).filter(|&i| np[i] == 0).collect();
    let mut r = 0usize;
    while !current.is_empty() {
        for &i in &current {
            rank[i] = r;
        }
        let mut next = Vec::new();
        for &i in &current {
            for &j in &s[i] {
                np[j] -= 1;
                if np[j] == 0 {
                    next.push(j);
                }
            }
        }
        fronts.push(current);
        current = next;
        r += 1;
    }
    (rank, fronts)
}

pub fn crowding_distances(fits: &[[f64; 2]], fronts: &[Vec<usize>]) -> Vec<f64> {
    let mut dist = vec![0.0; fits.len()];
    for front in fronts {
        if front.is_empty() {
            continue;
        }
        if front.len() <= 2 {
            for &i in front {
                dist[i] = f64::INFINITY;
            }
            continue;
        }
        for m in 0..2 {
            let mut order = front.clone();
            order.sort_by(|&a, &b| {
                fits[a][m]
                    .partial_cmp(&fits[b][m])
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then(a.cmp(&b))
            });
            let lo = order[0];
            let hi = order[order.len() - 1];
            dist[lo] = f64::INFINITY;
            dist[hi] = f64::INFINITY;
            let span = (fits[hi][m] - fits[lo][m]).max(1e-12);
            for w in 1..(order.len() - 1) {
                let idx = order[w];
                if dist[idx].is_finite() {
                    dist[idx] += (fits[order[w + 1]][m] - fits[order[w - 1]][m]) / span;
                }
            }
        }
    }
    dist
}

fn rank_and_crowding(pop: &[Individual]) -> (Vec<usize>, Vec<f64>) {
    let fits: Vec<[f64; 2]> = pop.iter().map(|p| p.f).collect();
    let (rank, fronts) = nondominated_sort(&fits);
    let crowd = crowding_distances(&fits, &fronts);
    (rank, crowd)
}

/// Local NSGA-II state for one sampling box (refine or wide split).
/// The population size is half the split budget (at least 2), so a generation
/// consists of initial LHS points followed by SBX/polynomial-mutation offspring.
pub struct Nsga2State {
    dim: usize,
    box_: HyperBox,
    budget: u32,
    mu: u32,
    initial: Vec<Vec<f64>>,
    proposed: u32,
    recorded: u32,
    population: Vec<Individual>,
    offspring: Vec<Individual>,
    offspring_attempts: u32,
    rng: ChaCha8Rng,
    rank_cache: Option<(Vec<usize>, Vec<f64>)>,
}

impl Nsga2State {
    pub fn new(dim: usize, box_: HyperBox, budget: u32, seed: u64) -> Self {
        let mu = if budget <= 2 {
            budget.max(1)
        } else {
            (budget / 2).max(2).min(budget)
        };
        let mut rng = crate::rng::rng_from_seed(seed);
        let initial = lhs_in_box(mu as usize, &box_, &mut rng);
        Self {
            dim,
            box_,
            budget,
            mu,
            initial,
            proposed: 0,
            recorded: 0,
            population: Vec::new(),
            offspring: Vec::new(),
            offspring_attempts: 0,
            rng,
            rank_cache: None,
        }
    }

    pub fn mu(&self) -> u32 {
        self.mu
    }

    pub fn budget(&self) -> u32 {
        self.budget
    }

    fn scores(&mut self) -> (Vec<usize>, Vec<f64>) {
        if self.rank_cache.is_none() {
            self.rank_cache = Some(rank_and_crowding(&self.population));
        }
        self.rank_cache.clone().unwrap()
    }

    fn tournament(&mut self, rank: &[usize], crowd: &[f64]) -> usize {
        let n = self.population.len();
        let a = self.rng.gen_range(0..n);
        let b = self.rng.gen_range(0..n);
        let better = |x: usize, y: usize| {
            if rank[x] != rank[y] {
                rank[x] < rank[y]
            } else if (crowd[x] - crowd[y]).abs() > 1e-15 {
                crowd[x] > crowd[y]
            } else {
                x < y
            }
        };
        if better(a, b) {
            a
        } else {
            b
        }
    }

    fn make_child(&mut self, p1: &[f64], p2: &[f64]) -> Vec<f64> {
        let d = self.dim;
        let mut child = vec![0.0; d];
        let eta_c = 15.0f64;
        let eta_m = 20.0f64;
        let p_cross = 0.9f64;
        let p_mut = if d == 0 { 0.0 } else { 1.0 / d as f64 };
        for i in 0..d {
            let lo = self.box_.lo[i];
            let hi = self.box_.hi[i];
            let mut v = if self.rng.gen::<f64>() < p_cross {
                let (y1, y2) = if p1[i] <= p2[i] {
                    (p1[i], p2[i])
                } else {
                    (p2[i], p1[i])
                };
                let u = self.rng.gen::<f64>();
                let beta = if u <= 0.5 {
                    (2.0 * u).powf(1.0 / (eta_c + 1.0))
                } else {
                    (0.5 / (1.0 - u).max(1e-12)).powf(1.0 / (eta_c + 1.0))
                };
                let c1 = 0.5 * ((1.0 + beta) * y1 + (1.0 - beta) * y2);
                let c2 = 0.5 * ((1.0 - beta) * y1 + (1.0 + beta) * y2);
                if self.rng.gen::<bool>() {
                    c1
                } else {
                    c2
                }
            } else if self.rng.gen::<bool>() {
                p1[i]
            } else {
                p2[i]
            };
            v = v.clamp(lo, hi);
            if d > 0 && self.rng.gen::<f64>() < p_mut {
                let u = self.rng.gen::<f64>();
                let delta = if u < 0.5 {
                    (2.0 * u).powf(1.0 / (eta_m + 1.0)) - 1.0
                } else {
                    1.0 - (2.0 * (1.0 - u)).powf(1.0 / (eta_m + 1.0))
                };
                v = (v + delta * (hi - lo)).clamp(lo, hi);
            }
            child[i] = v;
        }
        child
    }

    /// Propose the next candidate in this split's budget. Must be paired with `record`.
    pub fn propose(&mut self) -> Vec<f64> {
        let idx = self.proposed;
        self.proposed += 1;
        if idx < self.mu {
            return self
                .initial
                .get(idx as usize)
                .cloned()
                .unwrap_or_else(|| sample_in_box(&self.box_, &mut self.rng));
        }
        if self.dim == 0 {
            return Vec::new();
        }
        if self.population.len() >= 2 {
            let (rank, crowd) = self.scores();
            let ia = self.tournament(&rank, &crowd);
            let ib = self.tournament(&rank, &crowd);
            let pa = self.population[ia].x.clone();
            let pb = self.population[ib].x.clone();
            self.make_child(&pa, &pb)
        } else {
            sample_in_box(&self.box_, &mut self.rng)
        }
    }

    /// Record the trial result for the most recent proposal. Non-ok trials are not
    /// added to the population, but still consume a generation slot.
    pub fn record(&mut self, x: Vec<f64>, fitness: Option<[f64; 2]>) {
        let idx = self.recorded;
        self.recorded += 1;
        if let Some(f) = fitness {
            let ind = Individual { x, f };
            if idx < self.mu {
                self.population.push(ind);
                self.rank_cache = None;
            } else {
                self.offspring.push(ind);
            }
        }
        if idx >= self.mu {
            self.offspring_attempts += 1;
            if self.offspring_attempts >= self.mu.max(1) {
                self.select_next();
                self.offspring_attempts = 0;
            }
        }
    }

    fn select_next(&mut self) {
        let mut combined = std::mem::take(&mut self.population);
        combined.extend(std::mem::take(&mut self.offspring));
        if combined.len() > self.mu as usize {
            let fits: Vec<[f64; 2]> = combined.iter().map(|p| p.f).collect();
            let (rank, fronts) = nondominated_sort(&fits);
            let crowd = crowding_distances(&fits, &fronts);
            let mut idxs: Vec<usize> = (0..combined.len()).collect();
            idxs.sort_by(|&a, &b| {
                rank[a]
                    .cmp(&rank[b])
                    .then_with(|| {
                        crowd[b]
                            .partial_cmp(&crowd[a])
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .then(a.cmp(&b))
            });
            let mut kept = Vec::with_capacity(self.mu as usize);
            for i in idxs.into_iter().take(self.mu as usize) {
                kept.push(combined[i].clone());
            }
            self.population = kept;
        } else {
            self.population = combined;
        }
        self.rank_cache = None;
    }
}

fn fit_as_max_point(idx: usize, fit: [f64; 2]) -> crate::moo::Point {
    crate::moo::Point {
        raw: fit,
        // SMS-EMOA fitness is minimization; moo HV uses sense-flipped maximization.
        g: [-fit[0], -fit[1]],
        run_id: format!("{idx}"),
        param_hash: format!("{idx}"),
        index: idx,
    }
}

fn sms_ref_g(points: &[crate::moo::Point]) -> [f64; 2] {
    let mut ref_g = [f64::INFINITY, f64::INFINITY];
    for p in points {
        ref_g[0] = ref_g[0].min(p.g[0]);
        ref_g[1] = ref_g[1].min(p.g[1]);
    }
    [ref_g[0] - 1.0, ref_g[1] - 1.0]
}

/// Index in `population` to drop: worst front, then least HV contribution.
pub fn sms_emoa_drop_index(fits: &[[f64; 2]]) -> Option<usize> {
    if fits.is_empty() {
        return None;
    }
    let (_rank, fronts) = nondominated_sort(fits);
    let worst = fronts.last()?;
    if worst.len() == 1 {
        return Some(worst[0]);
    }
    let points: Vec<crate::moo::Point> = fits
        .iter()
        .enumerate()
        .map(|(i, f)| fit_as_max_point(i, *f))
        .collect();
    let worst_pts: Vec<crate::moo::Point> = worst.iter().map(|&i| points[i].clone()).collect();
    let ref_g = sms_ref_g(&points);
    let mut best_i = worst[0];
    let mut best_c = f64::INFINITY;
    for &idx in worst {
        let c = crate::moo::hv_contribution(&worst_pts, &points[idx], ref_g, [0.0, 0.0]);
        if c < best_c - 1e-15 || ((c - best_c).abs() <= 1e-15 && idx < best_i) {
            best_c = c;
            best_i = idx;
        }
    }
    Some(best_i)
}

/// Steady-state SMS-EMOA state for one sampling box (refine or wide split).
pub struct SmsEmoaState {
    dim: usize,
    box_: HyperBox,
    budget: u32,
    mu: u32,
    initial: Vec<Vec<f64>>,
    proposed: u32,
    population: Vec<Individual>,
    rng: ChaCha8Rng,
}

impl SmsEmoaState {
    pub fn new(dim: usize, box_: HyperBox, budget: u32, seed: u64) -> Self {
        let mu = if budget <= 2 {
            budget.max(1)
        } else {
            (budget / 2).max(2).min(budget)
        };
        let mut rng = crate::rng::rng_from_seed(seed);
        let initial = lhs_in_box(mu as usize, &box_, &mut rng);
        Self {
            dim,
            box_,
            budget,
            mu,
            initial,
            proposed: 0,
            population: Vec::new(),
            rng,
        }
    }

    pub fn mu(&self) -> u32 {
        self.mu
    }

    pub fn budget(&self) -> u32 {
        self.budget
    }

    pub fn population_len(&self) -> usize {
        self.population.len()
    }

    fn make_child(&mut self, p1: &[f64], p2: &[f64]) -> Vec<f64> {
        let d = self.dim;
        let mut child = vec![0.0; d];
        let eta_c = 15.0f64;
        let eta_m = 20.0f64;
        let p_cross = 0.9f64;
        let p_mut = if d == 0 { 0.0 } else { 1.0 / d as f64 };
        for i in 0..d {
            let lo = self.box_.lo[i];
            let hi = self.box_.hi[i];
            let mut v = if self.rng.gen::<f64>() < p_cross {
                let (y1, y2) = if p1[i] <= p2[i] {
                    (p1[i], p2[i])
                } else {
                    (p2[i], p1[i])
                };
                let u = self.rng.gen::<f64>();
                let beta = if u <= 0.5 {
                    (2.0 * u).powf(1.0 / (eta_c + 1.0))
                } else {
                    (0.5 / (1.0 - u).max(1e-12)).powf(1.0 / (eta_c + 1.0))
                };
                let c1 = 0.5 * ((1.0 + beta) * y1 + (1.0 - beta) * y2);
                let c2 = 0.5 * ((1.0 - beta) * y1 + (1.0 + beta) * y2);
                if self.rng.gen::<bool>() {
                    c1
                } else {
                    c2
                }
            } else if self.rng.gen::<bool>() {
                p1[i]
            } else {
                p2[i]
            };
            v = v.clamp(lo, hi);
            if d > 0 && self.rng.gen::<f64>() < p_mut {
                let u = self.rng.gen::<f64>();
                let delta = if u < 0.5 {
                    (2.0 * u).powf(1.0 / (eta_m + 1.0)) - 1.0
                } else {
                    1.0 - (2.0 * (1.0 - u)).powf(1.0 / (eta_m + 1.0))
                };
                v = (v + delta * (hi - lo)).clamp(lo, hi);
            }
            child[i] = v;
        }
        child
    }

    pub fn propose(&mut self) -> Vec<f64> {
        let idx = self.proposed;
        self.proposed += 1;
        if idx < self.mu {
            return self
                .initial
                .get(idx as usize)
                .cloned()
                .unwrap_or_else(|| sample_in_box(&self.box_, &mut self.rng));
        }
        if self.dim == 0 || self.population.is_empty() {
            return sample_in_box(&self.box_, &mut self.rng);
        }
        if self.population.len() == 1 {
            let parent = self.population[0].x.clone();
            return self.make_child(&parent, &parent);
        }
        let ia = self.rng.gen_range(0..self.population.len());
        let ib = self.rng.gen_range(0..self.population.len());
        let pa = self.population[ia].x.clone();
        let pb = self.population[ib].x.clone();
        self.make_child(&pa, &pb)
    }

    pub fn record(&mut self, x: Vec<f64>, fitness: Option<[f64; 2]>) {
        let Some(f) = fitness else {
            return;
        };
        self.population.push(Individual { x, f });
        if self.population.len() > self.mu as usize {
            let fits: Vec<[f64; 2]> = self.population.iter().map(|p| p.f).collect();
            if let Some(drop) = sms_emoa_drop_index(&fits) {
                self.population.remove(drop);
            } else {
                self.population.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn sobol_is_deterministic_and_in_box() {
        let a = sobol(16, 3, 42);
        let b = sobol(16, 3, 42);
        let c = sobol(16, 3, 43);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a
            .iter()
            .all(|p| p.len() == 3 && p.iter().all(|v| (0.0..1.0).contains(v))));
        let box_ = HyperBox {
            lo: vec![2.0, 10.0],
            hi: vec![4.0, 20.0],
        };
        let pts = sobol_in_box(8, &box_, 7);
        assert!(pts
            .iter()
            .all(|p| p[0] >= 2.0 && p[0] <= 4.0 && p[1] >= 10.0 && p[1] <= 20.0));
    }

    #[test]
    fn resolve_modes_with_threshold() {
        assert_eq!(SamplerRequest::Lhs.resolve(100, 32), SamplerAlgorithm::Lhs);
        assert_eq!(
            SamplerRequest::Sobol.resolve(100, 32),
            SamplerAlgorithm::Sobol
        );
        assert_eq!(
            SamplerRequest::Auto.resolve(32, 32),
            SamplerAlgorithm::Sobol
        );
        assert_eq!(
            SamplerRequest::Auto.resolve(33, 32),
            SamplerAlgorithm::Nsga2
        );
        assert_eq!(
            SamplerRequest::Auto.resolve(31, 32),
            SamplerAlgorithm::Sobol
        );
        assert_eq!(
            SamplerRequest::Nsga2.resolve(3, 32),
            SamplerAlgorithm::Sobol
        );
        assert_eq!(
            SamplerRequest::SmsEmoa.resolve(50, 32),
            SamplerAlgorithm::SmsEmoa
        );
        assert_eq!(
            SamplerRequest::SmsEmoa.resolve(3, 32),
            SamplerAlgorithm::Sobol
        );
        assert_eq!(
            SamplerRequest::parse("smsemoa"),
            Some(SamplerRequest::SmsEmoa)
        );
    }

    #[test]
    fn sms_emoa_drops_least_hv_on_worst_front() {
        // Front 0: (0,2) and (2,0). Dominated: (3,3) contributes least / is worst front.
        let fits = [[0.0, 2.0], [2.0, 0.0], [3.0, 3.0], [1.0, 1.0]];
        let drop = sms_emoa_drop_index(&fits).unwrap();
        assert_eq!(drop, 2);
        // All four points are non-dominated; drop the least exclusive HV contributor.
        let crowded = [[0.0, 3.0], [0.4, 2.6], [0.5, 2.5], [3.0, 0.0]];
        let drop2 = sms_emoa_drop_index(&crowded).unwrap();
        let points: Vec<crate::moo::Point> = crowded
            .iter()
            .enumerate()
            .map(|(i, f)| fit_as_max_point(i, *f))
            .collect();
        let ref_g = sms_ref_g(&points);
        let mut contrib = Vec::new();
        for (i, p) in points.iter().enumerate() {
            contrib.push((
                i,
                crate::moo::hv_contribution(&points, p, ref_g, [0.0, 0.0]),
            ));
        }
        let min_c = contrib
            .iter()
            .map(|(_, c)| *c)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (contrib[drop2].1 - min_c).abs() <= 1e-12,
            "expected least HV contributor, dropped {drop2} contribs={contrib:?}"
        );
    }

    #[test]
    fn smsemoa_population_never_exceeds_mu() {
        let box_ = HyperBox {
            lo: vec![0.0, 0.0],
            hi: vec![1.0, 1.0],
        };
        let mut state = SmsEmoaState::new(2, box_, 24, 3);
        assert_eq!(state.mu(), 12);
        for _ in 0..24 {
            let x = state.propose();
            let f = [x[0], x[1]];
            state.record(x, Some(f));
            assert!(state.population_len() <= state.mu() as usize);
        }
        assert_eq!(state.population_len(), state.mu() as usize);
    }

    #[test]
    fn smsemoa_state_stays_in_box_and_is_deterministic() {
        let box_ = HyperBox {
            lo: vec![0.0, 0.0],
            hi: vec![1.0, 1.0],
        };
        let run = |seed: u64| {
            let mut state = SmsEmoaState::new(2, box_.clone(), 24, seed);
            let mut xs = Vec::new();
            for _ in 0..24 {
                let x = state.propose();
                assert!(x[0] >= 0.0 && x[0] <= 1.0 && x[1] >= 0.0 && x[1] <= 1.0);
                let f = [(x[0] - 0.2).powi(2), (x[1] - 0.8).powi(2)];
                state.record(x.clone(), Some(f));
                xs.push(x);
            }
            xs
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }

    #[test]
    fn nondominated_sort_ranks_and_crowding() {
        let fits = [[0.0, 3.0], [1.0, 2.0], [3.0, 0.0], [2.0, 2.0], [1.0, 2.0]];
        let (rank, fronts) = nondominated_sort(&fits);
        assert_eq!(rank[0], 0);
        assert_eq!(rank[1], 0);
        assert_eq!(rank[2], 0);
        assert_eq!(rank[3], 1);
        assert_eq!(rank[4], 0);
        assert_eq!(fronts[0].len(), 4);
        let crowd = crowding_distances(&fits, &fronts);
        assert!(crowd[0].is_infinite());
        assert!(crowd[2].is_infinite());
        // Interior points get finite crowding distances.
        assert!(crowd[4].is_finite());
        assert!(crowd[0] >= crowd[4]);
    }

    #[test]
    fn nsga2_state_stays_in_box_and_keeps_population() {
        let box_ = HyperBox {
            lo: vec![0.0, 0.0],
            hi: vec![1.0, 1.0],
        };
        let mut state = Nsga2State::new(2, box_.clone(), 32, 123);
        assert_eq!(state.mu(), 16);
        let mut best = f64::INFINITY;
        let mut seen = HashSet::new();
        for i in 0..32 {
            let x = state.propose();
            assert!(x[0] >= 0.0 && x[0] <= 1.0 && x[1] >= 0.0 && x[1] <= 1.0);
            seen.insert(format!("{:.6}:{:.6}", x[0], x[1]));
            let f = [(x[0] - 0.2).powi(2), (x[1] - 0.8).powi(2)];
            best = best.min(f[0] + f[1]);
            state.record(x, Some(f));
            assert!(i < 16 || !state.population.is_empty());
        }
        assert!(seen.len() > 8, "offspring should explore new points");
        assert!(best < 0.5);
    }
}
