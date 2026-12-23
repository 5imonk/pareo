use crate::config::{Scenario, Sense};
use crate::moo::{
    default_hv_ref, hv_contribution, hypervolume_2d, pareto_front, scale_eps, scale_g, Point,
};
use crate::region_geom::{overlap_ratio, trust_box, union_box, HyperBox};
use crate::trial::{sense_flip, Trial};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Operator {
    Initial,
    Refine,
    Explore,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundOutcome {
    SuccessExpand,
    SuccessDeltaOnly,
    Failure,
    Neutral,
    TimeoutOnly,
}

pub fn current_box(region: &RegionSpec) -> HyperBox {
    trust_box(&region.center, region.l, &region.birth_footprint)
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
    if region.succ_streak >= scenario.region.tau_succ {
        region.l = (region.l * 2.0).min(scenario.region.l_max);
        region.succ_streak = 0;
    } else if region.fail_streak >= scenario.region.tau_fail {
        region.l /= 2.0;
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
        parent_box,
        birth_footprint: footprint,
        succ_streak: 0,
        fail_streak: 0,
        last_chance: false,
        wide_only: false,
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
        parent_box,
        birth_footprint: footprint,
        succ_streak: 0,
        fail_streak: 0,
        last_chance: false,
        wide_only: false,
    }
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
            parent_box: HyperBox::unit(2),
            birth_footprint: HyperBox::unit(2),
            succ_streak: 0,
            fail_streak: 0,
            last_chance: false,
            wide_only: false,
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
}
