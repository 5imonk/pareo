use crate::config::{Scenario, Sense};
use crate::moo::{
    default_hv_ref, hv_contribution, hypervolume_2d, pareto_front, scale_eps, scale_g, Point,
};
use crate::region_geom::{
    geometric_mean, overlap_ratio, trust_box, trust_box_lengths, union_box, HyperBox,
};
use crate::space::{list_canonical_values, list_search_specs};
use crate::trial::{sense_flip, Trial};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Operator {
    Initial,
    Refine,
    Explore,
    Split,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionSpec {
    pub region_id: String,
    pub lineage_id: String,
    #[serde(default)]
    pub parent_region_id: Option<String>,
    pub birth_round: u32,
    pub operator: Operator,
    pub center: Vec<f64>,
    #[serde(rename = "L")]
    pub l: f64,
    /// Per-axis edge lengths. Empty means isotropic `L_i = L`.
    #[serde(default, rename = "L_i", skip_serializing_if = "Vec::is_empty")]
    pub l_i: Vec<f64>,
    pub parent_box: HyperBox,
    pub birth_footprint: HyperBox,
    #[serde(default)]
    pub succ_streak: u32,
    #[serde(default)]
    pub fail_streak: u32,
    #[serde(default)]
    pub last_chance: bool,
    #[serde(default)]
    pub wide_only: bool,
    /// G4: allowed `list` values. Empty map means the full declared list (v1).
    #[serde(default)]
    pub bound_lists: BTreeMap<String, Vec<String>>,
}

impl RegionSpec {
    pub fn bound_lists_csv(&self) -> String {
        if self.bound_lists.is_empty() {
            return String::new();
        }
        self.bound_lists
            .iter()
            .map(|(k, vs)| format!("{k}={}", vs.join("|")))
            .collect::<Vec<_>>()
            .join(";")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanFile {
    pub round_index: u32,
    pub run_id: String,
    pub n_regions: u32,
    pub regions: Vec<RegionSpec>,
    #[serde(default)]
    pub recovered_state: bool,
    #[serde(default)]
    pub started_at_unix_s: f64,
    /// Global drop-one R² scores written by merge when anisotropy is evaluated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axis_scores: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionScoreRow {
    pub region_id: String,
    pub lineage_id: String,
    pub operator: Operator,
    pub l: f64,
    pub score: f64,
    pub hv_contrib_round: f64,
    pub hv_contrib_prime: f64,
    pub n_trials_ok: u32,
    pub n_ok_round: u32,
    pub n_timeout_round: u32,
    pub n_invalid: u32,
    pub n_dedup_skipped: u32,
    pub uncovered_volume_proxy: f64,
    pub succ_streak: u32,
    pub fail_streak: u32,
    pub outcome: String,
    #[serde(default)]
    pub bound_lists_csv: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundOutcome {
    SuccessExpand,
    SuccessDeltaOnly,
    Failure,
    Neutral,
    TimeoutOnly,
}

pub fn region_lengths(region: &RegionSpec) -> Vec<f64> {
    if region.l_i.len() == region.center.len() && !region.l_i.is_empty() {
        region.l_i.clone()
    } else {
        vec![region.l; region.center.len()]
    }
}

pub fn current_box(region: &RegionSpec) -> HyperBox {
    trust_box_lengths(&region.center, &region_lengths(region), &region.birth_footprint)
}

pub fn scale_lengths(region: &mut RegionSpec, factor: f64) {
    if region.l_i.len() == region.center.len() {
        for v in &mut region.l_i {
            *v *= factor;
        }
    }
}

fn coupled_lengths(l: f64, relevant: &[bool], floor: f64) -> Vec<f64> {
    let weights: Vec<f64> = relevant
        .iter()
        .map(|rel| if *rel { 1.0 } else { floor })
        .collect();
    let gm = geometric_mean(&weights).max(1e-12);
    weights
        .into_iter()
        .map(|w| (l * w / gm).max(1e-6))
        .collect()
}

/// Map axis relevance onto edge lengths with geometric mean `L`.
pub fn lengths_from_scores(l: f64, scores: &[f64], l_max: f64) -> Vec<f64> {
    const FLOOR: f64 = 0.25;
    const REL_ABS: f64 = 0.01;
    if scores.is_empty() {
        return Vec::new();
    }
    let relevant: Vec<bool> = scores.iter().map(|s| *s >= REL_ABS).collect();
    let n_rel = relevant.iter().filter(|v| **v).count();
    if n_rel == 0 || n_rel == scores.len() {
        return vec![l; scores.len()];
    }
    let cap = l_max.max(l);
    let mut floor = FLOOR;
    for _ in 0..24 {
        let lengths = coupled_lengths(l, &relevant, floor);
        let max_len = lengths.iter().copied().fold(0.0_f64, f64::max);
        if max_len <= cap + 1e-12 {
            return lengths;
        }
        floor = 0.5 * (floor + 1.0);
    }
    vec![l; scores.len()]
}

pub fn anisotropy_active(scores: &[f64], n_ok: usize) -> bool {
    const REL_ABS: f64 = 0.01;
    if scores.is_empty() || n_ok < scores.len() + 3 || n_ok < 20 {
        return false;
    }
    let n_rel = scores.iter().filter(|s| **s >= REL_ABS).count();
    n_rel > 0 && n_rel < scores.len()
}

pub fn apply_anisotropic_lengths(region: &mut RegionSpec, scores: &[f64], l_max: f64) {
    if scores.len() != region.center.len() {
        region.l_i.clear();
        return;
    }
    let lengths = lengths_from_scores(region.l, scores, l_max);
    if lengths.len() == region.center.len()
        && lengths.iter().all(|v| (*v - region.l).abs() <= 1e-12)
    {
        region.l_i.clear();
    } else {
        region.l_i = lengths;
    }
}

/// Drop-one linear R² of each continuous axis against both sense-flipped KPIs.
pub fn axis_drop_r2(archive: &[Trial], scenario: &Scenario) -> Vec<f64> {
    let rows: Vec<(&Trial, [f64; 2])> = archive
        .iter()
        .filter(|t| t.is_ok())
        .map(|t| {
            (
                t,
                [
                    sense_flip(t.obj[0], scenario.objectives[0].sense),
                    sense_flip(t.obj[1], scenario.objectives[1].sense),
                ],
            )
        })
        .filter(|(t, _)| {
            t.continuous.len() == crate::space::n_continuous_dims(&scenario.space.specs)
        })
        .collect();
    let d = crate::space::n_continuous_dims(&scenario.space.specs);
    if d == 0 || rows.len() < d + 3 {
        return vec![0.0; d];
    }
    let xs: Vec<Vec<f64>> = rows.iter().map(|(t, _)| t.continuous.clone()).collect();
    let y0: Vec<f64> = rows.iter().map(|(_, g)| g[0]).collect();
    let y1: Vec<f64> = rows.iter().map(|(_, g)| g[1]).collect();
    let all: Vec<usize> = (0..d).collect();
    let base0 = linear_r2(&xs, &y0, &all);
    let base1 = linear_r2(&xs, &y1, &all);
    (0..d)
        .map(|drop| {
            let rest: Vec<usize> = all.iter().copied().filter(|i| *i != drop).collect();
            let d0 = (base0 - linear_r2(&xs, &y0, &rest)).max(0.0);
            let d1 = (base1 - linear_r2(&xs, &y1, &rest)).max(0.0);
            d0.max(d1)
        })
        .collect()
}

fn linear_r2(xs: &[Vec<f64>], y: &[f64], axes: &[usize]) -> f64 {
    let n = y.len();
    if n == 0 {
        return 0.0;
    }
    let p = axes.len() + 1;
    let mut xtx = vec![vec![0.0; p]; p];
    let mut xty = vec![0.0; p];
    for (row, yi) in xs.iter().zip(y.iter()) {
        let mut feat = vec![1.0];
        for &a in axes {
            feat.push(row.get(a).copied().unwrap_or(0.0));
        }
        for i in 0..p {
            xty[i] += feat[i] * yi;
            for j in 0..p {
                xtx[i][j] += feat[i] * feat[j];
            }
        }
    }
    for i in 0..p {
        xtx[i][i] += 1e-8;
    }
    let coef = solve_linear(xtx, xty);
    let mean = y.iter().sum::<f64>() / n as f64;
    let mut sst = 0.0;
    let mut sse = 0.0;
    for (row, yi) in xs.iter().zip(y.iter()) {
        let mut yhat = coef[0];
        for (k, &a) in axes.iter().enumerate() {
            yhat += coef[k + 1] * row.get(a).copied().unwrap_or(0.0);
        }
        sst += (yi - mean).powi(2);
        sse += (yi - yhat).powi(2);
    }
    if sst <= 1e-15 {
        0.0
    } else {
        (1.0 - sse / sst).clamp(0.0, 1.0)
    }
}

fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for i in 0..n {
        let mut piv = i;
        for r in (i + 1)..n {
            if a[r][i].abs() > a[piv][i].abs() {
                piv = r;
            }
        }
        a.swap(i, piv);
        b.swap(i, piv);
        let diag = a[i][i];
        if diag.abs() < 1e-18 {
            continue;
        }
        for c in i..n {
            a[i][c] /= diag;
        }
        b[i] /= diag;
        for r in 0..n {
            if r == i {
                continue;
            }
            let f = a[r][i];
            for c in i..n {
                a[r][c] -= f * a[i][c];
            }
            b[r] -= f * b[i];
        }
    }
    b
}

pub fn hv_world(
    trials: &[Trial],
    scenario: &Scenario,
    frozen_bounds: Option<([f64; 2], [f64; 2])>,
) -> HvWorld {
    let ok: Vec<&Trial> = trials.iter().filter(|t| t.is_ok()).collect();
    let flipped: Vec<[f64; 2]> = ok
        .iter()
        .map(|t| {
            [
                sense_flip(t.obj[0], scenario.objectives[0].sense),
                sense_flip(t.obj[1], scenario.objectives[1].sense),
            ]
        })
        .collect();
    let (min, max, scale_ok) = if let Some((mn, mx)) = frozen_bounds {
        (mn, mx, true)
    } else if let Some((mn, mx)) = crate::moo::normalize_bounds(&flipped) {
        let ok_scale = (0..2).all(|i| (mx[i] - mn[i]) > scenario.pareto.epsilon_floor);
        (mn, mx, ok_scale)
    } else {
        ([0.0, 0.0], [1.0, 1.0], false)
    };
    let eps_n = scale_eps(
        scenario.pareto.epsilon,
        min,
        max,
        scenario.pareto.epsilon_floor,
    );
    let href = scenario.pareto.hv_ref.unwrap_or_else(default_hv_ref);
    HvWorld {
        min,
        max,
        scale_ok,
        eps_n,
        href,
        floor: scenario.pareto.epsilon_floor,
    }
}

#[derive(Debug, Clone)]
pub struct HvWorld {
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub scale_ok: bool,
    pub eps_n: [f64; 2],
    pub href: [f64; 2],
    pub floor: f64,
}

impl HvWorld {
    pub fn points(&self, trials: &[Trial], scenario: &Scenario) -> Vec<Point> {
        trials
            .iter()
            .enumerate()
            .filter(|(_, t)| t.is_ok())
            .map(|(i, t)| {
                let mut p = Point::from_trial(t, &scenario.objectives, i);
                p.g = scale_g(p.g, self.min, self.max, self.floor);
                p
            })
            .collect()
    }

    pub fn hv(&self, trials: &[Trial], scenario: &Scenario) -> f64 {
        if !self.scale_ok {
            return 0.0;
        }
        let pts = self.points(trials, scenario);
        let front = pareto_front(&pts, self.eps_n);
        hypervolume_2d(&front, self.href)
    }

    pub fn bounds_exceeded(&self, trials: &[Trial], scenario: &Scenario) -> bool {
        trials.iter().filter(|t| t.is_ok()).any(|t| {
            let g = [
                sense_flip(t.obj[0], scenario.objectives[0].sense),
                sense_flip(t.obj[1], scenario.objectives[1].sense),
            ];
            let s = scale_g(g, self.min, self.max, self.floor);
            s[0] > 1.0 + 1e-12 || s[1] > 1.0 + 1e-12 || s[0] < -1e-12 || s[1] < -1e-12
        })
    }
}

pub fn hv_contrib_region(
    region_id: &str,
    archive_before: &[Trial],
    round_ok: &[Trial],
    scenario: &Scenario,
    world: &HvWorld,
) -> f64 {
    let mut all = archive_before.to_vec();
    all.extend(round_ok.iter().cloned());
    let mut without = archive_before.to_vec();
    without.extend(
        round_ok
            .iter()
            .filter(|t| t.region_id != region_id)
            .cloned(),
    );
    let hv_all = world.hv(&all, scenario);
    let hv_wo = world.hv(&without, scenario);
    (hv_all - hv_wo).max(0.0)
}

pub fn classify_round(
    hv_contrib: f64,
    n_ok: u32,
    n_timeout: u32,
    in_delta: bool,
    hv_success_eps: f64,
) -> RoundOutcome {
    if n_ok == 0 && n_timeout > 0 {
        return RoundOutcome::TimeoutOnly;
    }
    if n_ok == 0 {
        return RoundOutcome::Neutral;
    }
    if hv_contrib > hv_success_eps {
        return RoundOutcome::SuccessExpand;
    }
    if in_delta {
        return RoundOutcome::SuccessDeltaOnly;
    }
    RoundOutcome::Failure
}

pub fn apply_streaks(region: &mut RegionSpec, outcome: RoundOutcome) {
    match outcome {
        RoundOutcome::SuccessExpand => {
            region.succ_streak += 1;
            region.fail_streak = 0;
        }
        RoundOutcome::SuccessDeltaOnly => {
            region.fail_streak = 0;
        }
        RoundOutcome::Failure | RoundOutcome::TimeoutOnly => {
            region.fail_streak += 1;
            region.succ_streak = 0;
        }
        RoundOutcome::Neutral => {}
    }
}

pub fn adapt_length(region: &mut RegionSpec, scenario: &Scenario) {
    let old = region.l;
    if region.succ_streak >= scenario.region.tau_succ {
        region.l = (region.l * 2.0).min(scenario.region.l_max);
        region.succ_streak = 0;
    } else if region.fail_streak >= scenario.region.tau_fail {
        region.l /= 2.0;
    }
    if old > 0.0 && (region.l - old).abs() > 1e-15 {
        scale_lengths(region, region.l / old);
    }
}

pub fn should_discard(
    region: &RegionSpec,
    n_trials_ok: u32,
    last: RoundOutcome,
    min_trials: u32,
    l_min: f64,
    tau_fail: u32,
) -> bool {
    if region.l < l_min {
        return true;
    }
    let failish = matches!(last, RoundOutcome::Failure | RoundOutcome::TimeoutOnly);
    region.fail_streak >= tau_fail && n_trials_ok >= min_trials && failish
}

pub fn max_norm(values: &[f64]) -> Vec<f64> {
    let m = values.iter().copied().fold(0.0, f64::max);
    if m <= 0.0 {
        vec![0.0; values.len()]
    } else {
        values.iter().map(|v| v / m).collect()
    }
}

pub fn score_regions(
    regions: &[RegionSpec],
    hv_prime: &[f64],
    n_lineage_ok: &[u32],
    n_global_ok: u32,
    scenario: &Scenario,
    n_ok_archive: u32,
    scale_ok: bool,
) -> Vec<f64> {
    let ucb: Vec<f64> = n_lineage_ok
        .iter()
        .map(|&n| {
            let nn = n.max(1) as f64;
            let ntot = (n_global_ok.max(1) as f64).ln().max(0.0);
            (ntot / nn).sqrt()
        })
        .collect();
    let cover: Vec<f64> = regions.iter().map(|r| current_box(r).volume()).collect();
    let hv_n = max_norm(hv_prime);
    let ucb_n = max_norm(&ucb);
    let cover_n = max_norm(&cover);
    let fallback = n_ok_archive < 5 || !scale_ok;
    let w_hv = if fallback { 0.0 } else { scenario.score.w_hv };
    (0..regions.len())
        .map(|i| {
            w_hv * hv_n[i] + scenario.score.w_ucb * ucb_n[i] + scenario.score.w_cover * cover_n[i]
        })
        .collect()
}

pub fn overlap_adjusted(regions: &[RegionSpec], hv: &[f64], lambda: f64) -> Vec<f64> {
    let boxes: Vec<HyperBox> = regions.iter().map(current_box).collect();
    (0..regions.len())
        .map(|i| {
            if hv[i] <= 0.0 {
                return 0.0;
            }
            let mut max_ov: f64 = 0.0;
            for j in 0..regions.len() {
                if i == j {
                    continue;
                }
                // Explore has no predecessor box: overlap with non-explore neighbors is 0.
                if (regions[i].operator == Operator::Explore)
                    != (regions[j].operator == Operator::Explore)
                {
                    continue;
                }
                max_ov = max_ov.max(overlap_ratio(&boxes[i], &boxes[j]));
            }
            hv[i] * (1.0 - lambda * max_ov)
        })
        .collect()
}

pub fn pick_anchor(
    region: &RegionSpec,
    delta: &[Trial],
    archive: &[Trial],
    front_trials: &[Trial],
    scenario: &Scenario,
    world: &HvWorld,
) -> Option<Vec<f64>> {
    let delta_r: Vec<&Trial> = delta
        .iter()
        .filter(|t| t.region_id == region.region_id && t.is_ok())
        .collect();
    if !delta_r.is_empty() {
        let pts = world.points(front_trials, scenario);
        let front = pareto_front(&pts, world.eps_n);
        let mut best: Option<(&Trial, f64)> = None;
        for t in &delta_r {
            let p = world
                .points(&[(*t).clone()], scenario)
                .into_iter()
                .next()
                .unwrap();
            let c = hv_contribution(&front, &p, world.href, world.eps_n);
            match best {
                None => best = Some((*t, c)),
                Some((bt, bc)) => {
                    if c > bc + 1e-15 {
                        best = Some((*t, c));
                    } else if (c - bc).abs() <= 1e-15 {
                        let gp = [
                            sense_flip(t.obj[0], scenario.objectives[0].sense),
                            sense_flip(t.obj[1], scenario.objectives[1].sense),
                        ];
                        let gb = [
                            sense_flip(bt.obj[0], scenario.objectives[0].sense),
                            sense_flip(bt.obj[1], scenario.objectives[1].sense),
                        ];
                        if gp[0] > gb[0] || ((gp[0] - gb[0]).abs() < 1e-15 && gp[1] > gb[1]) {
                            best = Some((*t, c));
                        }
                    }
                }
            }
        }
        return best.map(|(t, _)| t.continuous.clone());
    }
    let lineage_front: Vec<&Trial> = front_trials
        .iter()
        .filter(|t| t.lineage_id == region.lineage_id && t.is_ok())
        .collect();
    let pool: Vec<&Trial> = if lineage_front.is_empty() {
        archive
            .iter()
            .filter(|t| t.lineage_id == region.lineage_id && t.is_ok())
            .collect()
    } else {
        lineage_front
    };
    let pts = world.points(front_trials, scenario);
    let front = pareto_front(&pts, world.eps_n);
    let mut best: Option<(&Trial, f64)> = None;
    for t in pool {
        let p = world
            .points(std::slice::from_ref(t), scenario)
            .into_iter()
            .next()
            .unwrap();
        let c = hv_contribution(&front, &p, world.href, world.eps_n);
        match best {
            None => best = Some((t, c)),
            Some((_, bc)) if c > bc + 1e-15 => best = Some((t, c)),
            _ => {}
        }
    }
    best.map(|(t, _)| t.continuous.clone())
}

pub fn refine_region(
    old: &RegionSpec,
    new_id: String,
    anchor: Vec<f64>,
    scenario: &Scenario,
    wide_only: bool,
) -> RegionSpec {
    let mut next = old.clone();
    next.parent_region_id = Some(old.region_id.clone());
    next.region_id = new_id;
    next.operator = Operator::Refine;
    if !anchor.is_empty() {
        next.center = anchor;
    }
    let old_box = current_box(old);
    next.parent_box = union_box(&old.parent_box, &old_box, &old.birth_footprint);
    next.wide_only = wide_only;
    next.last_chance = wide_only;
    let _ = scenario;
    next
}

pub fn new_explore(
    region_id: String,
    lineage_id: String,
    center: Vec<f64>,
    birth_round: u32,
    scenario: &Scenario,
    dim: usize,
) -> RegionSpec {
    let l = scenario.region.l_init;
    let parent_box = trust_box(&center, l, &HyperBox::unit(dim));
    let footprint = parent_box.clone();
    RegionSpec {
        region_id,
        lineage_id,
        parent_region_id: None,
        birth_round,
        operator: Operator::Explore,
        center,
        l,
        l_i: Vec::new(),
        parent_box,
        birth_footprint: footprint,
        succ_streak: 0,
        fail_streak: 0,
        last_chance: false,
        wide_only: false,
        bound_lists: BTreeMap::new(),
    }
}

pub fn initial_region(idx: usize, center: Vec<f64>, scenario: &Scenario, dim: usize) -> RegionSpec {
    let l = scenario.region.l_init;
    let parent_box = trust_box(&center, l, &HyperBox::unit(dim));
    let footprint = parent_box.clone();
    RegionSpec {
        region_id: format!("r0-{idx}"),
        lineage_id: format!("lin-{idx}"),
        parent_region_id: None,
        birth_round: 0,
        operator: Operator::Initial,
        center,
        l,
        l_i: Vec::new(),
        parent_box,
        birth_footprint: footprint,
        succ_streak: 0,
        fail_streak: 0,
        last_chance: false,
        wide_only: false,
        bound_lists: BTreeMap::new(),
    }
}

/// Effective list values for a region: bound subset, otherwise the full declared list.
pub fn effective_list_values(region: &RegionSpec, spec_name: &str, full: &[String]) -> Vec<String> {
    match region.bound_lists.get(spec_name) {
        Some(vals) if !vals.is_empty() => vals.clone(),
        _ => full.to_vec(),
    }
}

/// Bind list values across a batch of new regions so categories stay covered.
pub fn assign_bound_lists(
    regions: &mut [RegionSpec],
    scenario: &Scenario,
    occupied: &[RegionSpec],
) {
    let lists = list_search_specs(&scenario.space.specs);
    if lists.is_empty() || regions.is_empty() {
        return;
    }
    for spec in lists {
        let full = list_canonical_values(spec);
        if full.is_empty() {
            continue;
        }
        if regions.len() >= full.len() {
            let mut usage = vec![0usize; full.len()];
            for r in occupied {
                if let Some(bound) = r.bound_lists.get(&spec.name) {
                    for v in bound {
                        if let Some(i) = full.iter().position(|x| x == v) {
                            usage[i] += 1;
                        }
                    }
                }
            }
            for region in regions.iter_mut() {
                let mut best = 0usize;
                for i in 1..full.len() {
                    if usage[i] < usage[best] {
                        best = i;
                    }
                }
                region
                    .bound_lists
                    .insert(spec.name.clone(), vec![full[best].clone()]);
                usage[best] += 1;
            }
        } else {
            let n = regions.len();
            for (i, region) in regions.iter_mut().enumerate() {
                let start = i * full.len() / n;
                let end = ((i + 1) * full.len() / n).max(start + 1).min(full.len());
                region
                    .bound_lists
                    .insert(spec.name.clone(), full[start..end].to_vec());
            }
        }
    }
}

pub fn can_split_region(region: &RegionSpec, scenario: &Scenario, points: &[Vec<f64>]) -> bool {
    if region.last_chance || region.wide_only {
        return false;
    }
    for spec in list_search_specs(&scenario.space.specs) {
        let full = list_canonical_values(spec);
        if effective_list_values(region, &spec.name, &full).len() >= 2 {
            return true;
        }
    }
    if region.l / 2.0 + 1e-15 < scenario.region.l_min {
        return false;
    }
    distinct_continuous_points(points).len() >= 2 && longest_box_edge(&current_box(region)) > 1e-12
}

fn distinct_continuous_points(points: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let mut out: Vec<Vec<f64>> = Vec::new();
    for p in points {
        if !out
            .iter()
            .any(|q| q.len() == p.len() && q.iter().zip(p).all(|(a, b)| (a - b).abs() < 1e-12))
        {
            out.push(p.clone());
        }
    }
    out
}

fn longest_box_edge(b: &crate::region_geom::HyperBox) -> f64 {
    b.lo.iter()
        .zip(b.hi.iter())
        .map(|(l, h)| (h - l).max(0.0))
        .fold(0.0, f64::max)
}

fn longest_box_dim(b: &crate::region_geom::HyperBox) -> usize {
    let mut best = 0usize;
    let mut best_len = -1.0;
    for (i, (l, h)) in b.lo.iter().zip(b.hi.iter()).enumerate() {
        let len = (h - l).max(0.0);
        if len > best_len {
            best_len = len;
            best = i;
        }
    }
    best
}

/// Split a parent into two children with new lineages.
pub fn split_region(
    parent: &RegionSpec,
    scenario: &Scenario,
    next_round: u32,
    child_index_a: usize,
    child_index_b: usize,
    points: &[Vec<f64>],
) -> Option<(RegionSpec, RegionSpec)> {
    if !can_split_region(parent, scenario, points) {
        return None;
    }
    let mut a = parent.clone();
    let mut b = parent.clone();
    a.parent_region_id = Some(parent.region_id.clone());
    b.parent_region_id = Some(parent.region_id.clone());
    a.region_id = format!("r{next_round}-{child_index_a}");
    b.region_id = format!("r{next_round}-{child_index_b}");
    a.lineage_id = format!("lin-split-{next_round}-{child_index_a}");
    b.lineage_id = format!("lin-split-{next_round}-{child_index_b}");
    a.operator = Operator::Split;
    b.operator = Operator::Split;
    a.birth_round = next_round;
    b.birth_round = next_round;
    a.succ_streak = 0;
    b.succ_streak = 0;
    a.fail_streak = 0;
    b.fail_streak = 0;
    a.last_chance = false;
    b.last_chance = false;
    a.wide_only = false;
    b.wide_only = false;

    let mut split_list = false;
    for spec in list_search_specs(&scenario.space.specs) {
        let full = list_canonical_values(spec);
        let allowed = effective_list_values(parent, &spec.name, &full);
        if allowed.len() >= 2 {
            let mid = allowed.len() / 2;
            a.bound_lists
                .insert(spec.name.clone(), allowed[..mid].to_vec());
            b.bound_lists
                .insert(spec.name.clone(), allowed[mid..].to_vec());
            split_list = true;
            break;
        }
    }
    if split_list {
        return Some((a, b));
    }

    let box_ = current_box(parent);
    if box_.dim() == 0 {
        return None;
    }
    let dim = longest_box_dim(&box_);
    let mid = 0.5 * (box_.lo[dim] + box_.hi[dim]);
    let mut ca = parent.center.clone();
    let mut cb = parent.center.clone();
    if ca.len() <= dim {
        ca.resize(box_.dim(), 0.5);
        cb.resize(box_.dim(), 0.5);
    }
    ca[dim] = 0.5 * (box_.lo[dim] + mid);
    cb[dim] = 0.5 * (mid + box_.hi[dim]);
    let child_l = (parent.l / 2.0).max(scenario.region.l_min);
    a.center = ca;
    b.center = cb;
    a.l = child_l;
    b.l = child_l;
    if parent.l > 0.0 {
        scale_lengths(&mut a, child_l / parent.l);
        scale_lengths(&mut b, child_l / parent.l);
    }
    a.birth_footprint = current_box_unclipped_to(&a, &parent.birth_footprint);
    b.birth_footprint = current_box_unclipped_to(&b, &parent.birth_footprint);
    a.parent_box = a.birth_footprint.clone();
    b.parent_box = b.birth_footprint.clone();
    Some((a, b))
}

fn current_box_unclipped_to(region: &RegionSpec, footprint: &HyperBox) -> HyperBox {
    trust_box_lengths(&region.center, &region_lengths(region), footprint)
}

pub fn write_regions_csv(path: &std::path::Path, rows: &[RegionScoreRow]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut w = csv::Writer::from_path(path)?;
    w.write_record([
        "region_id",
        "lineage_id",
        "operator",
        "L",
        "score",
        "hv_contrib_round",
        "hv_contrib_prime",
        "n_trials_ok",
        "n_ok_round",
        "n_timeout_round",
        "n_invalid",
        "n_dedup_skipped",
        "uncovered_volume_proxy",
        "succ_streak",
        "fail_streak",
        "outcome",
        "bound_lists",
    ])?;
    for r in rows {
        w.write_record([
            r.region_id.clone(),
            r.lineage_id.clone(),
            format!("{:?}", r.operator).to_lowercase(),
            format!("{}", r.l),
            format!("{}", r.score),
            format!("{}", r.hv_contrib_round),
            format!("{}", r.hv_contrib_prime),
            r.n_trials_ok.to_string(),
            r.n_ok_round.to_string(),
            r.n_timeout_round.to_string(),
            r.n_invalid.to_string(),
            r.n_dedup_skipped.to_string(),
            format!("{}", r.uncovered_volume_proxy),
            r.succ_streak.to_string(),
            r.fail_streak.to_string(),
            r.outcome.clone(),
            r.bound_lists_csv.clone(),
        ])?;
    }
    w.flush()?;
    Ok(())
}

#[allow(dead_code)]
fn _sense(_: Sense) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region_geom::HyperBox;

    fn dummy_region() -> RegionSpec {
        RegionSpec {
            region_id: "r0-0".into(),
            lineage_id: "lin-0".into(),
            parent_region_id: None,
            birth_round: 0,
            operator: Operator::Initial,
            center: vec![0.5, 0.5],
            l: 0.8,
            l_i: Vec::new(),
            parent_box: HyperBox::unit(2),
            birth_footprint: HyperBox::unit(2),
            succ_streak: 0,
            fail_streak: 0,
            last_chance: false,
            wide_only: false,
            bound_lists: BTreeMap::new(),
        }
    }

    #[test]
    fn timeout_only_increments_fail() {
        let mut r = dummy_region();
        apply_streaks(&mut r, RoundOutcome::TimeoutOnly);
        assert_eq!(r.fail_streak, 1);
        apply_streaks(&mut r, RoundOutcome::Neutral);
        assert_eq!(r.fail_streak, 1);
    }

    #[test]
    fn max_norm_zeros() {
        assert_eq!(max_norm(&[0.0, 0.0]), vec![0.0, 0.0]);
        assert_eq!(max_norm(&[2.0, 1.0]), vec![1.0, 0.5]);
    }

    #[test]
    fn birth_footprint_is_start_box_and_clips_refine() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0},
                {"name":"x1","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]}
        }"#,
        )
        .unwrap();
        let r = initial_region(0, vec![0.5, 0.5], &sc, 2);
        assert_eq!(r.birth_footprint, r.parent_box);
        assert_ne!(r.birth_footprint, HyperBox::unit(2));
        let refined = refine_region(&r, "r1-0".into(), vec![0.0, 1.0], &sc, false);
        let b = current_box(&refined);
        assert!(b.lo[0] >= r.birth_footprint.lo[0] - 1e-12);
        assert!(b.hi[1] <= r.birth_footprint.hi[1] + 1e-12);
    }

    #[test]
    fn explore_overlap_with_non_explore_is_zero_both_ways() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]}
        }"#,
        )
        .unwrap();
        let mut refine = initial_region(0, vec![0.5], &sc, 1);
        refine.operator = Operator::Refine;
        let exp = new_explore("e".into(), "le".into(), vec![0.5], 1, &sc, 1);
        let adj = overlap_adjusted(&[refine, exp], &[1.0, 1.0], 0.3);
        assert_eq!(adj, vec![1.0, 1.0]);
    }

    #[test]
    fn split_partitions_bound_list_into_new_lineages() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0},
                {"name":"cat","role":"search","mode":"list","values":["a","b"]}
            ]}
        }"#,
        )
        .unwrap();
        let mut parent = initial_region(0, vec![0.5], &sc, 1);
        parent
            .bound_lists
            .insert("cat".into(), vec!["a".into(), "b".into()]);
        let (a, b) = split_region(&parent, &sc, 1, 0, 1, &[]).unwrap();
        assert_eq!(a.operator, Operator::Split);
        assert_ne!(a.lineage_id, b.lineage_id);
        assert_eq!(a.bound_lists.get("cat").unwrap(), &vec!["a".to_string()]);
        assert_eq!(b.bound_lists.get("cat").unwrap(), &vec!["b".to_string()]);
    }

    fn scenario_nd(d: usize) -> Scenario {
        let specs: Vec<_> = (0..d)
            .map(|i| {
                serde_json::json!({"name": format!("x{i}"), "role":"search", "mode":"range", "lo":0.0, "hi":1.0})
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": specs}
        }))
        .unwrap()
    }

    fn ok_trial(continuous: Vec<f64>, obj: [f64; 2], hash: &str) -> Trial {
        serde_json::from_value(serde_json::json!({
            "run_id": "r",
            "round_index": 0,
            "region_id": "r0-0",
            "lineage_id": "lin-0",
            "shard_index": 0,
            "param_hash": hash,
            "status": "ok",
            "obj": obj,
            "elapsed_s": 0.01,
            "scenario_name": "s",
            "space_version": "1",
            "dataset_fingerprint": "mock:s",
            "pareo_version": "t",
            "scenario_seed": 1,
            "continuous": continuous
        }))
        .unwrap()
    }

    #[test]
    fn old_json_without_l_i_loads_isotropic() {
        let r: RegionSpec = serde_json::from_str(
            r#"{
            "region_id":"r0-0","lineage_id":"lin-0","birth_round":0,"operator":"initial",
            "center":[0.5,0.5],"L":0.8,
            "parent_box":{"lo":[0.1,0.1],"hi":[0.9,0.9]},
            "birth_footprint":{"lo":[0.1,0.1],"hi":[0.9,0.9]}
        }"#,
        )
        .unwrap();
        assert!(r.l_i.is_empty());
        assert_eq!(region_lengths(&r), vec![0.8, 0.8]);
        let b = current_box(&r);
        assert!((b.hi[0] - b.lo[0] - 0.8).abs() < 1e-12 || b.hi[0] <= 0.9 + 1e-12);
    }

    #[test]
    fn volume_coupling_keeps_geometric_mean_equal_to_l() {
        let lengths = lengths_from_scores(0.8, &[0.55, 0.60, 0.0, 0.0], 1.0);
        let gm = crate::region_geom::geometric_mean(&lengths);
        assert!((gm - 0.8).abs() < 1e-9);
        assert!(lengths.iter().all(|v| *v <= 1.0 + 1e-12));
        assert!(lengths[0] > lengths[2]);
        assert!(lengths[1] > lengths[3]);
    }

    #[test]
    fn nuisance_signal_shrinks_irrelevant_axes() {
        let sc = scenario_nd(4);
        let mut archive = Vec::new();
        for i in 0..40 {
            let x0 = (i as f64) / 39.0;
            let x1 = ((i * 7) % 40) as f64 / 39.0;
            let x2 = ((i * 3) % 40) as f64 / 39.0;
            let x3 = ((i * 11) % 40) as f64 / 39.0;
            archive.push(ok_trial(
                vec![x0, x1, x2, x3],
                [x0, 1.0 - x1],
                &format!("h{i}"),
            ));
        }
        let scores = axis_drop_r2(&archive, &sc);
        assert_eq!(scores.len(), 4);
        assert!(scores[0] > 0.2, "x0 score {}", scores[0]);
        assert!(scores[1] > 0.2, "x1 score {}", scores[1]);
        assert!(scores[2] < 0.05, "x2 score {}", scores[2]);
        assert!(scores[3] < 0.05, "x3 score {}", scores[3]);
        assert!(anisotropy_active(&scores, archive.len()));
        let lengths = lengths_from_scores(0.8, &scores, 1.0);
        assert!(lengths[0] > lengths[2]);
        assert!(lengths[1] > lengths[3]);
    }

    #[test]
    fn zdt1_like_scores_stay_nearly_isotropic() {
        let scores = vec![0.60, 0.04, 0.05, 0.03, 0.04, 0.03, 0.05, 0.04, 0.03, 0.04];
        assert!(!anisotropy_active(&scores, 80));
        let lengths = lengths_from_scores(0.8, &scores, 1.0);
        assert!(lengths.iter().all(|v| (*v - 0.8).abs() < 1e-12));
    }

    #[test]
    fn expand_scales_all_l_i() {
        let sc = scenario_nd(2);
        let mut r = initial_region(0, vec![0.5, 0.5], &sc, 2);
        r.l = 0.4;
        r.l_i = vec![0.6, 0.2666666667];
        r.succ_streak = 1;
        r.fail_streak = 0;
        adapt_length(&mut r, &sc);
        assert!((r.l - 0.8).abs() < 1e-12);
        assert!((r.l_i[0] - 1.2).abs() < 1e-9);
        assert!((r.l_i[1] - 0.5333333334).abs() < 1e-9);
    }

    #[test]
    fn split_follows_longest_current_edge() {
        let sc = scenario_nd(2);
        let mut parent = initial_region(0, vec![0.5, 0.5], &sc, 2);
        parent.l = 0.4;
        parent.l_i = vec![0.9, 0.2];
        parent.birth_footprint = HyperBox::unit(2);
        let points = vec![vec![0.2, 0.5], vec![0.8, 0.51]];
        let (a, b) = split_region(&parent, &sc, 1, 0, 1, &points).unwrap();
        assert!((a.center[0] - b.center[0]).abs() > (a.center[1] - b.center[1]).abs());
        assert!((a.l - 0.2).abs() < 1e-12);
        assert!((a.l_i[0] - 0.45).abs() < 1e-12);
        assert!((a.l_i[1] - 0.1).abs() < 1e-12);
    }
}
