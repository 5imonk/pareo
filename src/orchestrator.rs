use crate::config::{require_dataset_file, require_valid, HvScale, Scenario, ValidationReport};
use crate::eval_client::{
    mock_requested, trial_work_dir, EvalBackend, EvalOutcome, SubprocessEval,
};
use crate::mock_eval::MockEvalBackend;
use crate::moo::{better_kpi, pareto_front, strictly_eps_dominates, Point};
use crate::region::{
    adapt_length, anisotropy_active, apply_anisotropic_lengths, apply_streaks, assign_bound_lists,
    axis_drop_r2, can_split_region, classify_round, current_box, hv_contrib_region, hv_world,
    initial_region, new_explore, overlap_adjusted, pick_anchor, refine_region, score_regions,
    should_discard, split_region, write_regions_csv, HvWorld, Operator, PlanFile, RegionScoreRow,
    RegionSpec, RoundOutcome,
};
use crate::region_geom::{continuous_indices, embed_continuous, fps, lhs, sample_in_box};
use crate::rng::{plan_seed, rng_from_seed, shard_seed, trial_seed};
use crate::sampler::{
    batch_in_box, sobol, Nsga2State, SamplerAlgorithm, SamplerRequest, SmsEmoaState,
};
use crate::space::{
    apply_bound_lists, decode_unit, n_continuous_dims, n_search_dims, param_hash, sample_unit,
    validate_params,
};
use crate::stop::{evaluate_stop, StopInput};
use crate::trial::{read_trials, sense_flip, write_trials, Trial, TrialStatus};
use crate::PAREO_VERSION;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

fn now_unix_s() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveMeta {
    pub space_version: String,
    pub dataset_fingerprint: String,
    pub last_round_index: u32,
    pub scenario_slug: String,
    pub eval_identity: String,
    #[serde(default)]
    pub hv_prev: Option<f64>,
    #[serde(default)]
    pub hv_stall_rounds: u32,
    #[serde(default)]
    pub wall_s: f64,
    /// Unix timestamp at the start of the study's wall-clock accounting.
    #[serde(default)]
    pub wall_start_unix_s: f64,
    #[serde(default)]
    pub hv_bounds_min: Option<[f64; 2]>,
    #[serde(default)]
    pub hv_bounds_max: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeMeta {
    pub round_index: u32,
    pub stop_recommended: bool,
    pub stop_reasons: Vec<String>,
    pub same_round_hash_collisions: u32,
    pub incomplete_round: bool,
    pub missing_shards: Vec<u32>,
    pub recovered_state: bool,
    pub recovered_from: String,
    pub hv: f64,
    pub hv_prev: Option<f64>,
    #[serde(default)]
    pub pareto_epsilon: [f64; 2],
    #[serde(default)]
    pub epsilon_auto_active: bool,
    #[serde(default)]
    pub epsilon_auto_std: Option<[f64; 2]>,
    pub scale_delta: f64,
    pub round_wall_s: f64,
    pub hv_stall_rounds: u32,
    pub hv_bounds_exceeded: bool,
    pub timeout_fraction: f64,
    pub n_ok: u32,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub anisotropic_active: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub axis_scores: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShardMeta {
    pub shard_index: u32,
    pub status: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler_requested: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trials_per_shard_planned: Option<u32>,
}

pub struct Paths {
    pub out: PathBuf,
}

impl Paths {
    pub fn new(out: impl Into<PathBuf>) -> Self {
        Self { out: out.into() }
    }
    pub fn global(&self) -> PathBuf {
        self.out.join("global")
    }
    pub fn archive(&self) -> PathBuf {
        self.global().join("archive.csv")
    }
    pub fn archive_meta(&self) -> PathBuf {
        self.global().join("archive_meta.json")
    }
    pub fn front(&self) -> PathBuf {
        self.global().join("pareto_front_latest.csv")
    }
    pub fn hv_bounds(&self) -> PathBuf {
        self.global().join("hv_scale_bounds.json")
    }
    pub fn round(&self, k: u32) -> PathBuf {
        self.out.join(format!("round-{k}"))
    }
    pub fn plan(&self, k: u32) -> PathBuf {
        self.round(k).join("plan.json")
    }
    pub fn next_regions(&self, k: u32) -> PathBuf {
        self.round(k).join("next_regions.json")
    }
    pub fn snapshot(&self, k: u32) -> PathBuf {
        self.round(k).join("state_snapshot")
    }
    pub fn shard_dir(&self, k: u32, i: u32) -> PathBuf {
        self.round(k).join(format!("shard-{i}"))
    }
    pub fn shard_trials(&self, k: u32, i: u32) -> PathBuf {
        self.shard_dir(k, i).join("trials.csv")
    }
    pub fn shard_meta(&self, k: u32, i: u32) -> PathBuf {
        self.shard_dir(k, i).join("shard_meta.json")
    }
}

pub fn validate_space(scenario_path: &Path, probe: bool, mock: bool) -> Result<ValidationReport> {
    let scenario = Scenario::load(scenario_path)?;
    let mock = mock_requested(mock);
    let mut report = crate::config::validate_scenario(&scenario);
    if !mock
        && scenario
            .eval
            .binary
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
    {
        report
            .errors
            .push("eval.binary fehlt im Nicht-Mock-Modus (kein Default-Binary)".into());
    }
    if !mock
        && scenario.dataset.data_repo_sha.is_none()
        && scenario.dataset.content_sha256.is_none()
    {
        report.errors.push(
            "dataset_fingerprint fehlt: data_repo_sha/content_sha256 setzen (lokal Datei auflösbar?)".into(),
        );
    }
    if !mock {
        if let Err(e) = require_dataset_file(&scenario, scenario_path) {
            report.errors.push(e.to_string());
        }
    }
    if probe {
        let n_search = n_search_dims(&scenario.space.specs);
        let unit = vec![0.5; n_search];
        match decode_unit(&scenario.space.specs, &unit) {
            Ok(params) => {
                let eval = backend(&scenario, mock);
                let work = std::env::temp_dir().join(format!("pareo-probe-{}", Uuid::new_v4()));
                let timeout_s = scenario
                    .eval_timing
                    .resolved_trial_timeout_s()
                    .unwrap_or(30.0);
                let outcome =
                    eval.evaluate(&params.values, &work, Duration::from_secs_f64(timeout_s));
                let _ = fs::remove_dir_all(&work);
                match outcome {
                    EvalOutcome::Ok { obj, .. } => {
                        if !obj[0].is_finite() || !obj[1].is_finite() {
                            report.errors.push("probe lieferte NaN/Inf".into());
                        }
                    }
                    EvalOutcome::Timeout { .. } => {
                        report.errors.push("probe timeout".into());
                    }
                    EvalOutcome::EvalError { reason, .. } => {
                        if reason.starts_with("repeat_rows=") {
                            report
                                .warnings
                                .push(format!("eval.repeat_rows-Mismatch: {reason}"));
                        } else {
                            report.errors.push(format!("probe eval_error: {reason}"));
                        }
                    }
                    EvalOutcome::InvalidMetric { reason, .. } => {
                        report
                            .errors
                            .push(format!("probe invalid_metric: {reason}"));
                    }
                }
            }
            Err(e) => report
                .errors
                .push(format!("probe Parameter unauflösbar: {e}")),
        }
    }
    for w in &report.warnings {
        eprintln!("Warnung: {w}");
    }
    if !report.ok() {
        bail!(
            "validate-space fehlgeschlagen:\n- {}",
            report.errors.join("\n- ")
        );
    }
    println!("validate-space ok ({})", scenario.slug());
    Ok(report)
}

fn require_eval_binary(scenario: &Scenario) -> Result<()> {
    if scenario
        .eval
        .binary
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .is_empty()
    {
        bail!("eval.binary fehlt im Nicht-Mock-Modus (kein Default-Binary)");
    }
    Ok(())
}

fn backend(scenario: &Scenario, mock: bool) -> Box<dyn EvalBackend> {
    if mock {
        Box::new(MockEvalBackend::new(scenario.clone()))
    } else {
        Box::new(SubprocessEval::new(scenario.clone()))
    }
}

fn load_archive(paths: &Paths, scenario: &Scenario) -> Result<Vec<Trial>> {
    read_trials(&paths.archive(), &scenario.objectives)
}

fn archive_p95_s(trials: &[Trial]) -> Option<f64> {
    let mut xs: Vec<f64> = trials
        .iter()
        .filter(|t| t.is_ok() && t.elapsed_s.is_finite() && t.elapsed_s >= 0.0)
        .map(|t| t.elapsed_s)
        .collect();
    if xs.is_empty() {
        return None;
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((0.95 * xs.len() as f64).ceil() as usize)
        .saturating_sub(1)
        .min(xs.len() - 1);
    Some(xs[idx])
}

fn load_meta(paths: &Paths) -> Result<Option<ArchiveMeta>> {
    let p = paths.archive_meta();
    if !p.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(&fs::read_to_string(p)?)?))
}

fn check_archive_identity(meta: &ArchiveMeta, scenario: &Scenario, mock: bool) -> Result<()> {
    let fp = scenario.dataset_fingerprint(mock);
    if meta.space_version != scenario.space_version
        || meta.dataset_fingerprint != fp
        || meta.eval_identity != scenario.eval_identity()
        || meta.scenario_slug != scenario.slug()
    {
        bail!(
            "Archiv-Identität weicht ab (space_version/fingerprint/eval_identity/slug). Neues out/ oder scenario_slug verwenden."
        );
    }
    Ok(())
}

pub fn plan_round(
    scenario_path: &Path,
    out_dir: &Path,
    round_index: u32,
    seed: Option<u64>,
    recover: bool,
    mock: bool,
) -> Result<PlanFile> {
    let mut scenario = Scenario::load(scenario_path)?;
    if let Some(s) = seed {
        scenario.scenario_seed = s;
    }
    require_valid(&scenario)?;
    let paths = Paths::new(out_dir);
    fs::create_dir_all(paths.round(round_index))?;
    let dim = n_continuous_dims(&scenario.space.specs);

    let mut plan = if round_index == 0 {
        let mut rng = rng_from_seed(plan_seed(scenario.scenario_seed));
        let n = scenario.max_regions.max(1);
        let n_cand = (n * 16).max(32) as usize;
        let cands_full = lhs(n_cand, dim.max(1), &mut rng);
        let first = cands_full[0].clone();
        let centers = fps(n as usize, &cands_full, first);
        let mut regions: Vec<RegionSpec> = centers
            .into_iter()
            .enumerate()
            .map(|(i, c)| initial_region(i, pad_center(c, dim), &scenario, dim))
            .collect();
        assign_bound_lists(&mut regions, &scenario, &[]);
        PlanFile {
            round_index,
            run_id: Uuid::new_v4().to_string(),
            n_regions: regions.len() as u32,
            regions,
            recovered_state: false,
            started_at_unix_s: 0.0,
            axis_scores: Vec::new(),
        }
    } else if recover {
        recover_plan(&scenario, &paths, round_index, mock)?
    } else {
        let next_path = paths.next_regions(round_index - 1);
        if !next_path.exists() {
            if paths.archive().exists() {
                eprintln!("Warnung: next_regions.json fehlt, recover-from-archive");
                recover_plan(&scenario, &paths, round_index, mock)?
            } else {
                bail!("weder next_regions.json noch Archiv für Runde {round_index} — Abbruch");
            }
        } else {
            let mut plan: PlanFile = serde_json::from_str(&fs::read_to_string(&next_path)?)?;
            plan.round_index = round_index;
            if let Some(meta) = load_meta(&paths)? {
                check_archive_identity(&meta, &scenario, mock)?;
            }
            plan
        }
    };
    plan.run_id = Uuid::new_v4().to_string();
    plan.started_at_unix_s = now_unix_s();

    fs::write(
        paths.plan(round_index),
        serde_json::to_string_pretty(&plan)?,
    )?;
    println!(
        "plan-round {} n_regions={} run_id={}",
        round_index, plan.n_regions, plan.run_id
    );
    Ok(plan)
}

fn pad_center(mut c: Vec<f64>, dim: usize) -> Vec<f64> {
    if dim == 0 {
        return Vec::new();
    }
    c.resize(dim, 0.5);
    c
}

fn recover_plan(
    scenario: &Scenario,
    paths: &Paths,
    round_index: u32,
    mock: bool,
) -> Result<PlanFile> {
    if !paths.archive().exists() {
        bail!("recover-from-archive ohne Archiv — Abbruch");
    }
    if let Some(meta) = load_meta(paths)? {
        check_archive_identity(&meta, scenario, mock)?;
    }
    let archive = load_archive(paths, scenario)?;
    let dim = n_continuous_dims(&scenario.space.specs);
    let mut rng = rng_from_seed(plan_seed(scenario.scenario_seed) ^ round_index as u64);
    let mut cands: Vec<Vec<f64>> = archive
        .iter()
        .filter(|t| t.is_ok() && t.continuous.len() == dim)
        .map(|t| t.continuous.clone())
        .collect();
    if cands.is_empty() {
        cands = lhs(
            (scenario.max_regions * 16).max(32) as usize,
            dim.max(1),
            &mut rng,
        );
    }
    let first = cands[0].clone();
    let n = scenario.max_regions.max(1) as usize;
    let centers = fps(n, &cands, first);
    let mut regions = centers
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mut r = initial_region(i, pad_center(c, dim), scenario, dim);
            r.region_id = format!("r{round_index}-{i}");
            r.lineage_id = format!("lin-rec-{round_index}-{i}");
            r.birth_round = round_index;
            r.operator = Operator::Explore;
            r
        })
        .collect::<Vec<_>>();
    assign_bound_lists(&mut regions, scenario, &[]);
    println!("Warnung: recovered_state=true recovered_from=archive");
    Ok(PlanFile {
        round_index,
        run_id: Uuid::new_v4().to_string(),
        n_regions: regions.len() as u32,
        regions,
        recovered_state: true,
        started_at_unix_s: 0.0,
        axis_scores: Vec::new(),
    })
}

pub fn run_shard(
    scenario_path: &Path,
    out_dir: &Path,
    round_index: u32,
    shard_index: u32,
    seed: Option<u64>,
    mock: bool,
) -> Result<()> {
    let mut scenario = Scenario::load(scenario_path)?;
    if let Some(s) = seed {
        scenario.scenario_seed = s;
    }
    require_valid(&scenario)?;
    if !mock_requested(mock) {
        require_eval_binary(&scenario)?;
        require_dataset_file(&scenario, scenario_path)?;
    }
    let paths = Paths::new(out_dir);
    let plan_path = paths.plan(round_index);
    if !plan_path.exists() {
        bail!("plan.json fehlt für Runde {round_index}");
    }
    let plan: PlanFile = serde_json::from_str(&fs::read_to_string(&plan_path)?)?;
    fs::create_dir_all(paths.shard_dir(round_index, shard_index))?;

    if shard_index >= plan.n_regions {
        write_trials(
            &paths.shard_trials(round_index, shard_index),
            &scenario.objectives,
            &[],
        )?;
        let meta = ShardMeta {
            shard_index,
            status: "noop".into(),
            reason: Some("index>=n_regions".into()),
            sampler: None,
            sampler_requested: None,
            trials_per_shard_planned: None,
        };
        fs::write(
            paths.shard_meta(round_index, shard_index),
            serde_json::to_string_pretty(&meta)?,
        )?;
        println!("run-shard {shard_index} noop");
        return Ok(());
    }

    let region = &plan.regions[shard_index as usize];
    let mock = mock_requested(mock);
    let eval = backend(&scenario, mock);
    let archive = load_archive(&paths, &scenario)?;
    let mut known: HashSet<String> = archive.iter().map(|t| t.param_hash.clone()).collect();
    let timeout = Duration::from_secs_f64(
        scenario
            .eval_timing
            .resolved_trial_timeout_s()
            .unwrap_or(30.0),
    );
    let archive_p95 = if scenario.archive_p95_eligible(round_index) {
        archive_p95_s(&archive)
    } else {
        None
    };
    let n_trials = scenario.trials_per_shard_with_p95(archive_p95);
    let sampler_request = SamplerRequest::parse(&scenario.sampler).unwrap_or(SamplerRequest::Lhs);
    let sampler_alg = sampler_request.resolve(n_trials, scenario.sampler_threshold);
    let n_search = n_search_dims(&scenario.space.specs);
    let cont_idx = continuous_indices(&scenario.space.specs);
    let dim = cont_idx.len();
    let fp = scenario.dataset_fingerprint(mock);
    let identity = scenario.eval_identity();
    let sseed = shard_seed(
        scenario.scenario_seed,
        round_index,
        &region.lineage_id,
        shard_index,
    );

    let n_refine = if region.wide_only {
        0
    } else {
        ((n_trials as f64) * scenario.refine_fraction).round() as u32
    };
    let n_wide = n_trials.saturating_sub(n_refine);
    let mut shard_rng = rng_from_seed(sseed);
    let online = sampler_alg.is_online();
    let refine_pts = if dim == 0 || n_refine == 0 || online {
        Vec::new()
    } else {
        batch_in_box(
            sampler_alg,
            n_refine as usize,
            &current_box(region),
            &mut shard_rng,
        )
    };
    let wide_pts = if dim == 0 || n_wide == 0 || online {
        Vec::new()
    } else {
        batch_in_box(
            sampler_alg,
            n_wide as usize,
            &region.parent_box,
            &mut shard_rng,
        )
    };
    let mut refine_nsga = if sampler_alg == SamplerAlgorithm::Nsga2 && dim > 0 && n_refine > 0 {
        Some(Nsga2State::new(
            dim,
            current_box(region),
            n_refine,
            crate::rng::hash_u64(&[&sseed.to_string(), "nsga2", "refine"]),
        ))
    } else {
        None
    };
    let mut wide_nsga = if sampler_alg == SamplerAlgorithm::Nsga2 && dim > 0 && n_wide > 0 {
        Some(Nsga2State::new(
            dim,
            region.parent_box.clone(),
            n_wide,
            crate::rng::hash_u64(&[&sseed.to_string(), "nsga2", "wide"]),
        ))
    } else {
        None
    };
    let mut refine_sms = if sampler_alg == SamplerAlgorithm::SmsEmoa && dim > 0 && n_refine > 0 {
        Some(SmsEmoaState::new(
            dim,
            current_box(region),
            n_refine,
            crate::rng::hash_u64(&[&sseed.to_string(), "smsemoa", "refine"]),
        ))
    } else {
        None
    };
    let mut wide_sms = if sampler_alg == SamplerAlgorithm::SmsEmoa && dim > 0 && n_wide > 0 {
        Some(SmsEmoaState::new(
            dim,
            region.parent_box.clone(),
            n_wide,
            crate::rng::hash_u64(&[&sseed.to_string(), "smsemoa", "wide"]),
        ))
    } else {
        None
    };
    let shard_start = Instant::now();
    let budget_s = scenario.eval_timing.shard_wall_budget_s;
    let budget = Duration::from_secs_f64(budget_s);
    let trial_est_s = scenario
        .effective_trial_elapsed_s(archive_p95)
        .min(timeout.as_secs_f64().max(1e-9));
    let trial_eval_seeds = if scenario.uses_pareo_seeds() {
        scenario.eval_seed_block()
    } else {
        Vec::new()
    };
    let mut trials = Vec::new();

    for trial_index in 0..n_trials {
        if trial_index > 0 && shard_start.elapsed().as_secs_f64() + trial_est_s > budget_s {
            break;
        }
        if shard_start.elapsed() > budget {
            break;
        }
        let use_wide = region.wide_only || trial_index >= n_refine;
        let box_ = if use_wide {
            region.parent_box.clone()
        } else {
            current_box(region)
        };
        let planned_cont = if dim == 0 {
            Vec::new()
        } else if sampler_alg == SamplerAlgorithm::Nsga2 {
            if use_wide {
                wide_nsga
                    .as_mut()
                    .map(|s| s.propose())
                    .unwrap_or_else(|| sample_in_box(&box_, &mut shard_rng))
            } else {
                refine_nsga
                    .as_mut()
                    .map(|s| s.propose())
                    .unwrap_or_else(|| sample_in_box(&box_, &mut shard_rng))
            }
        } else if sampler_alg == SamplerAlgorithm::SmsEmoa {
            if use_wide {
                wide_sms
                    .as_mut()
                    .map(|s| s.propose())
                    .unwrap_or_else(|| sample_in_box(&box_, &mut shard_rng))
            } else {
                refine_sms
                    .as_mut()
                    .map(|s| s.propose())
                    .unwrap_or_else(|| sample_in_box(&box_, &mut shard_rng))
            }
        } else if use_wide {
            wide_pts
                .get((trial_index - n_refine) as usize)
                .cloned()
                .unwrap_or_else(|| sample_in_box(&box_, &mut shard_rng))
        } else {
            refine_pts
                .get(trial_index as usize)
                .cloned()
                .unwrap_or_else(|| sample_in_box(&box_, &mut shard_rng))
        };
        let mut status = TrialStatus::InvalidParams;
        let mut resolved = None;
        let mut hash = String::new();
        let mut last_reason = None;
        for resample in 0..=scenario.max_proposal_resamples {
            hash.clear();
            resolved = None;
            last_reason = None;
            let tseed = trial_seed(sseed, trial_index, resample);
            let mut rng = rng_from_seed(tseed);
            let cont = if dim == 0 {
                Vec::new()
            } else if resample == 0 {
                planned_cont.clone()
            } else {
                sample_in_box(&box_, &mut rng)
            };
            let unit = embed_continuous(&cont, n_search, &cont_idx, &mut rng);
            match decode_unit(&scenario.space.specs, &unit) {
                Ok(mut p) => {
                    apply_bound_lists(
                        &scenario.space.specs,
                        &mut p.values,
                        &region.bound_lists,
                        &mut rng,
                    );
                    if validate_params(&scenario.space.specs, &p.values).is_err() {
                        last_reason = Some("invalid_params".into());
                        status = TrialStatus::InvalidParams;
                        continue;
                    }
                    let h = param_hash(
                        &scenario.space_version,
                        &fp,
                        &scenario.space.specs,
                        &p.values,
                        &identity,
                    );
                    if known.contains(&h) {
                        last_reason = Some("dedup".into());
                        status = TrialStatus::DedupSkipped;
                        hash = h;
                        resolved = Some(p);
                        continue;
                    }
                    hash = h;
                    resolved = Some(p);
                    status = TrialStatus::Ok;
                    break;
                }
                Err(e) => {
                    last_reason = Some(e.to_string());
                    status = TrialStatus::InvalidParams;
                }
            }
        }

        let mut trial = Trial {
            run_id: plan.run_id.clone(),
            round_index,
            region_id: region.region_id.clone(),
            lineage_id: region.lineage_id.clone(),
            shard_index,
            param_hash: hash.clone(),
            status,
            obj: [f64::NAN, f64::NAN],
            elapsed_s: 0.0,
            scenario_name: scenario.slug().to_string(),
            space_version: scenario.space_version.clone(),
            dataset_fingerprint: fp.clone(),
            pareo_version: PAREO_VERSION.into(),
            scenario_seed: scenario.scenario_seed,
            eval_seeds: trial_eval_seeds.clone(),
            shard_seed: Some(sseed),
            error_reason: last_reason,
            params: resolved
                .as_ref()
                .map(|p| p.values.clone())
                .unwrap_or_default(),
            continuous: resolved
                .as_ref()
                .map(|p| p.continuous.clone())
                .unwrap_or_default(),
        };

        if status == TrialStatus::Ok {
            if let Some(p) = &resolved {
                known.insert(hash);
                let work = trial_work_dir(out_dir, round_index, shard_index, trial_index);
                match eval.evaluate(&p.values, &work, timeout) {
                    EvalOutcome::Ok { obj, elapsed_s } => {
                        trial.status = TrialStatus::Ok;
                        trial.obj = obj;
                        trial.elapsed_s = elapsed_s;
                        trial.error_reason = None;
                    }
                    EvalOutcome::Timeout { elapsed_s, reason } => {
                        trial.status = TrialStatus::Timeout;
                        trial.elapsed_s = elapsed_s;
                        trial.error_reason = Some(reason);
                    }
                    EvalOutcome::EvalError { reason, elapsed_s } => {
                        trial.status = TrialStatus::EvalError;
                        trial.elapsed_s = elapsed_s;
                        trial.error_reason = Some(reason);
                    }
                    EvalOutcome::InvalidMetric { reason, elapsed_s } => {
                        trial.status = TrialStatus::InvalidMetric;
                        trial.elapsed_s = elapsed_s;
                        trial.error_reason = Some(reason);
                    }
                }
            }
        }
        if sampler_alg.is_online() && dim > 0 {
            let fitness = if trial.is_ok() {
                Some([
                    -sense_flip(trial.obj[0], scenario.objectives[0].sense),
                    -sense_flip(trial.obj[1], scenario.objectives[1].sense),
                ])
            } else {
                None
            };
            let x = resolved
                .as_ref()
                .map(|p| p.continuous.clone())
                .unwrap_or_else(|| planned_cont.clone());
            if sampler_alg == SamplerAlgorithm::Nsga2 {
                if use_wide {
                    if let Some(st) = wide_nsga.as_mut() {
                        st.record(x, fitness);
                    }
                } else if let Some(st) = refine_nsga.as_mut() {
                    st.record(x, fitness);
                }
            } else if sampler_alg == SamplerAlgorithm::SmsEmoa {
                if use_wide {
                    if let Some(st) = wide_sms.as_mut() {
                        st.record(x, fitness);
                    }
                } else if let Some(st) = refine_sms.as_mut() {
                    st.record(x, fitness);
                }
            }
        }
        trials.push(trial);
    }

    write_trials(
        &paths.shard_trials(round_index, shard_index),
        &scenario.objectives,
        &trials,
    )?;
    let meta = ShardMeta {
        shard_index,
        status: "ok".into(),
        reason: None,
        sampler: Some(sampler_alg.as_str().into()),
        sampler_requested: Some(sampler_request.as_str().into()),
        trials_per_shard_planned: Some(n_trials),
    };
    fs::write(
        paths.shard_meta(round_index, shard_index),
        serde_json::to_string_pretty(&meta)?,
    )?;
    println!(
        "run-shard round={round_index} shard={shard_index} trials={}",
        trials.len()
    );
    Ok(())
}

fn dedup_keep(trials: Vec<Trial>, scenario: &Scenario) -> (Vec<Trial>, u32) {
    let eps = scenario.pareto.epsilon;
    let mut by_hash: BTreeMap<String, Trial> = BTreeMap::new();
    let mut collisions = 0u32;
    let mut rest = Vec::new();
    for t in trials {
        if !t.is_ok() {
            rest.push(t);
            continue;
        }
        match by_hash.get(&t.param_hash) {
            None => {
                by_hash.insert(t.param_hash.clone(), t);
            }
            Some(old) => {
                collisions += 1;
                let pn = Point::from_trial(&t, &scenario.objectives, 0);
                let po = Point::from_trial(old, &scenario.objectives, 1);
                if better_kpi(&pn, &po, eps) {
                    rest.push(old.clone());
                    by_hash.insert(t.param_hash.clone(), t);
                } else {
                    rest.push(t);
                }
            }
        }
    }
    let mut kept: Vec<Trial> = by_hash.into_values().collect();
    kept.extend(rest);
    (kept, collisions)
}

fn raw_front(trials: &[Trial], scenario: &Scenario) -> Vec<Trial> {
    let ok: Vec<&Trial> = trials.iter().filter(|t| t.is_ok()).collect();
    let pts: Vec<Point> = ok
        .iter()
        .enumerate()
        .map(|(i, t)| Point::from_trial(t, &scenario.objectives, i))
        .collect();
    let front = pareto_front(&pts, scenario.pareto.epsilon);
    front.into_iter().map(|p| ok[p.index].clone()).collect()
}

pub fn merge_round(
    scenario_path: &Path,
    out_dir: &Path,
    round_index: u32,
    seed: Option<u64>,
    mock: bool,
) -> Result<MergeMeta> {
    merge_round_with_start(scenario_path, out_dir, round_index, seed, mock, None)
}

/// Merge round `round_index`. `round_start_unix_s` is the workflow-run start in
/// GitHub Actions; local callers use plan-round's start timestamp.
pub fn merge_round_with_start(
    scenario_path: &Path,
    out_dir: &Path,
    round_index: u32,
    seed: Option<u64>,
    mock: bool,
    round_start_unix_s: Option<f64>,
) -> Result<MergeMeta> {
    let started = Instant::now();
    let mut scenario = Scenario::load(scenario_path)?;
    if let Some(s) = seed {
        scenario.scenario_seed = s;
    }
    require_valid(&scenario)?;
    let mock = mock_requested(mock);
    let paths = Paths::new(out_dir);
    fs::create_dir_all(paths.global())?;
    fs::create_dir_all(paths.round(round_index))?;

    let plan: PlanFile = serde_json::from_str(
        &fs::read_to_string(paths.plan(round_index))
            .with_context(|| format!("plan.json Runde {round_index}"))?,
    )?;

    let prev_meta = load_meta(&paths)?;
    if let Some(meta) = prev_meta.as_ref() {
        check_archive_identity(meta, &scenario, mock)?;
        if round_index > 0 && meta.last_round_index + 1 != round_index && !plan.recovered_state {
            bail!(
                "round_index {round_index} ≠ last_round_index+1 ({})",
                meta.last_round_index + 1
            );
        }
    } else if round_index > 0 && !paths.archive().exists() {
        bail!("Merge Runde {round_index} ohne Archiv — Abbruch");
    }

    let archive_before = load_archive(&paths, &scenario)?;
    // G17: optional ε calibration from prior archive variance; manual ε is fallback.
    let mut epsilon_auto_active = false;
    let mut epsilon_auto_std: Option<[f64; 2]> = None;
    if let Some(auto) = &scenario.pareto.epsilon_auto {
        let values: Vec<[f64; 2]> = archive_before
            .iter()
            .filter(|t| t.is_ok() && t.obj[0].is_finite() && t.obj[1].is_finite())
            .map(|t| t.obj)
            .collect();
        if let Some((eps, std)) =
            crate::moo::variance_epsilon(&values, auto.factor, auto.min_trials, auto.max)
        {
            scenario.pareto.epsilon = eps;
            epsilon_auto_active = true;
            epsilon_auto_std = Some(std);
        }
    }
    let front_before = raw_front(&archive_before, &scenario);
    let hashes_before: HashSet<String> =
        front_before.iter().map(|t| t.param_hash.clone()).collect();

    let mut shard_trials = Vec::new();
    let mut missing = Vec::new();
    let mut any_data = false;
    for i in 0..scenario.max_regions {
        let meta_path = paths.shard_meta(round_index, i);
        let trials_path = paths.shard_trials(round_index, i);
        if i >= plan.n_regions {
            continue;
        }
        if !trials_path.exists() {
            missing.push(i);
            continue;
        }
        let ts = read_trials(&trials_path, &scenario.objectives)?;
        if ts.is_empty() {
            if meta_path.exists() {
                let sm: ShardMeta = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
                if sm.status != "noop" {
                    missing.push(i);
                }
            } else {
                missing.push(i);
            }
            continue;
        }
        any_data = true;
        shard_trials.extend(ts);
    }
    if !any_data {
        bail!("kein Shard liefert Daten — Merge-Abbruch");
    }
    let incomplete = !missing.is_empty();

    let (round_kept, same_round_collisions) = dedup_keep(shard_trials.clone(), &scenario);
    let mut combined = archive_before.clone();
    combined.extend(round_kept.iter().filter(|t| t.is_ok()).cloned());
    let (archive_after_ok, archive_collisions) = dedup_keep(combined, &scenario);
    let _ = archive_collisions;
    let mut archive_after: Vec<Trial> =
        archive_after_ok.into_iter().filter(|t| t.is_ok()).collect();
    // keep non-ok round rows in round trials only
    archive_after.sort_by(|a, b| a.param_hash.cmp(&b.param_hash));

    write_trials(&paths.archive(), &scenario.objectives, &archive_after)?;
    // dedup_keep already retains non-ok rows; do not append them a second time.
    let round_all = round_kept.clone();
    write_trials(
        &paths.round(round_index).join("trials.csv"),
        &scenario.objectives,
        &round_all,
    )?;

    let front_after = raw_front(&archive_after, &scenario);
    write_trials(&paths.front(), &scenario.objectives, &front_after)?;

    let mut delta: Vec<Trial> = front_after
        .iter()
        .filter(|t| !hashes_before.contains(&t.param_hash))
        .cloned()
        .collect();
    // strict ε displacement: new point that strictly dominates an old front hash
    for t in &front_after {
        if hashes_before.contains(&t.param_hash) {
            continue;
        }
        if delta.iter().any(|d| d.param_hash == t.param_hash) {
            continue;
        }
        let pt = Point::from_trial(t, &scenario.objectives, 0);
        let displaced = front_before.iter().any(|old| {
            let po = Point::from_trial(old, &scenario.objectives, 1);
            strictly_eps_dominates(pt.g, po.g, scenario.pareto.epsilon)
        });
        if displaced {
            delta.push(t.clone());
        }
    }
    write_trials(
        &paths.round(round_index).join("pareto_front_delta.csv"),
        &scenario.objectives,
        &delta,
    )?;

    let frozen = load_frozen_bounds(&paths, &scenario, round_index)?;
    let world = hv_world(&archive_after, &scenario, frozen);
    let hv = world.hv(&archive_after, &scenario);
    let hv_prev = prev_meta.as_ref().and_then(|m| m.hv_prev);
    let mut stall = prev_meta.as_ref().map(|m| m.hv_stall_rounds).unwrap_or(0);
    let stop_uses_hv = scenario.stop.hv_eps.is_some() || scenario.stop.hv_patience.is_some();
    if stop_uses_hv {
        if let Some(prev) = hv_prev {
            if prev > 0.0 {
                let rel = (hv - prev) / prev;
                let stalled = match scenario.stop.hv_eps {
                    Some(eps) => rel < eps,
                    None => rel <= 0.0,
                };
                if stalled {
                    stall += 1;
                } else {
                    stall = 0;
                }
            }
        }
    }
    let scale_delta = match prev_meta.as_ref() {
        Some(prev) => match (prev.hv_bounds_min, prev.hv_bounds_max) {
            (Some(prev_min), Some(prev_max)) => bounds_scale_delta(
                prev_min,
                prev_max,
                world.min,
                world.max,
                scenario.pareto.epsilon_floor,
            ),
            _ => 0.0,
        },
        None => 0.0,
    };

    persist_bounds_if_needed(&paths, &scenario, round_index, &world, frozen)?;

    let n_ok_archive = archive_after.iter().filter(|t| t.is_ok()).count() as u32;
    let n_timeout = round_all
        .iter()
        .filter(|t| t.status == TrialStatus::Timeout)
        .count() as f64;
    let timeout_fraction = if round_all.is_empty() {
        0.0
    } else {
        n_timeout / round_all.len() as f64
    };

    let mut warnings = Vec::new();
    if timeout_fraction > scenario.eval_timing.max_timeout_fraction {
        warnings.push(format!(
            "timeout-Anteil {timeout_fraction:.3} > {}",
            scenario.eval_timing.max_timeout_fraction
        ));
    }
    if incomplete {
        warnings.push(format!("incomplete_round missing_shards={missing:?}"));
    }
    let bounds_exceeded = scenario.pareto.hv_scale == HvScale::FixedAfterRound
        && world.bounds_exceeded(&archive_after, &scenario);
    if bounds_exceeded {
        warnings.push("hv_bounds_exceeded".into());
    }
    if scale_delta > scenario.pareto.scale_delta_warn {
        warnings.push(format!(
            "scale_delta {scale_delta:.4} > scale_delta_warn {:.4}",
            scenario.pareto.scale_delta_warn
        ));
    }

    let round_ok: Vec<Trial> = round_kept.iter().filter(|t| t.is_ok()).cloned().collect();

    let mut rows = Vec::new();
    let mut hv_raw = Vec::new();
    let mut lineage_ok = Vec::new();
    for region in &plan.regions {
        let n_ok_round = round_all
            .iter()
            .filter(|t| t.region_id == region.region_id && t.is_ok())
            .count() as u32;
        let n_to = round_all
            .iter()
            .filter(|t| t.region_id == region.region_id && t.status == TrialStatus::Timeout)
            .count() as u32;
        let n_inv = round_all
            .iter()
            .filter(|t| t.region_id == region.region_id && t.status == TrialStatus::InvalidParams)
            .count() as u32;
        let n_dd = round_all
            .iter()
            .filter(|t| t.region_id == region.region_id && t.status == TrialStatus::DedupSkipped)
            .count() as u32;
        let n_lin = archive_after
            .iter()
            .filter(|t| t.lineage_id == region.lineage_id && t.is_ok())
            .count() as u32;
        let contrib = hv_contrib_region(
            &region.region_id,
            &archive_before,
            &round_ok,
            &scenario,
            &world,
        );
        hv_raw.push(contrib);
        lineage_ok.push(n_lin);
        let in_delta = delta.iter().any(|t| t.region_id == region.region_id);
        let outcome = classify_round(
            contrib,
            n_ok_round,
            n_to,
            in_delta,
            scenario.region.hv_success_eps,
        );
        rows.push((
            region.clone(),
            n_ok_round,
            n_to,
            n_inv,
            n_dd,
            n_lin,
            contrib,
            outcome,
        ));
    }
    let hv_prime = overlap_adjusted(&plan.regions, &hv_raw, scenario.score.region_overlap_lambda);
    let scores = score_regions(
        &plan.regions,
        &hv_prime,
        &lineage_ok,
        n_ok_archive,
        &scenario,
        n_ok_archive,
        world.scale_ok,
    );

    let mut score_rows = Vec::new();
    for (i, (region, n_ok_round, n_to, n_inv, n_dd, n_lin, contrib, outcome)) in
        rows.iter().enumerate()
    {
        score_rows.push(RegionScoreRow {
            region_id: region.region_id.clone(),
            lineage_id: region.lineage_id.clone(),
            operator: region.operator,
            l: region.l,
            score: scores[i],
            hv_contrib_round: *contrib,
            hv_contrib_prime: hv_prime[i],
            n_trials_ok: *n_lin,
            n_ok_round: *n_ok_round,
            n_timeout_round: *n_to,
            n_invalid: *n_inv,
            n_dedup_skipped: *n_dd,
            uncovered_volume_proxy: current_box(region).volume(),
            succ_streak: region.succ_streak,
            fail_streak: region.fail_streak,
            outcome: format!("{outcome:?}"),
            bound_lists_csv: region.bound_lists_csv(),
        });
    }
    write_regions_csv(&paths.round(round_index).join("regions.csv"), &score_rows)?;

    let merge_p95 = if scenario.archive_p95_eligible(round_index) {
        archive_p95_s(&archive_before)
    } else {
        None
    };
    let min_trials = scenario.min_trials_to_discard_with_p95(merge_p95);
    let freeze = incomplete && scenario.merge.freeze_tr_on_incomplete;
    let mut next = if freeze {
        freeze_next(&plan, round_index + 1)
    } else {
        build_next_regions(
            &plan,
            &rows,
            &scores,
            &delta,
            &archive_after,
            &front_after,
            &scenario,
            &world,
            round_index,
            min_trials,
        )
    };
    let axis_scores = if scenario.region.anisotropic {
        axis_drop_r2(&archive_after, &scenario)
    } else {
        Vec::new()
    };
    let anisotropic_active = scenario.region.anisotropic
        && anisotropy_active(&axis_scores, n_ok_archive as usize);
    if !freeze {
        if anisotropic_active {
            for r in &mut next {
                apply_anisotropic_lengths(r, &axis_scores, scenario.region.l_max);
            }
        } else {
            for r in &mut next {
                r.l_i.clear();
            }
        }
    }
    let next_plan = PlanFile {
        round_index: round_index + 1,
        run_id: String::new(),
        n_regions: next.len() as u32,
        regions: next,
        recovered_state: plan.recovered_state,
        started_at_unix_s: 0.0,
        axis_scores: if freeze {
            plan.axis_scores.clone()
        } else {
            axis_scores.clone()
        },
    };
    fs::write(
        paths.next_regions(round_index),
        serde_json::to_string_pretty(&next_plan)?,
    )?;

    let compute_s: f64 = archive_after.iter().map(|t| t.elapsed_s.max(0.0)).sum();
    let now = now_unix_s();
    let process_start = now - started.elapsed().as_secs_f64();
    let round_start = round_start_unix_s
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| (plan.started_at_unix_s > 0.0).then_some(plan.started_at_unix_s))
        .unwrap_or(process_start);
    let round_wall_s = (now - round_start).max(0.0);
    let prev_wall = prev_meta.as_ref().map(|m| m.wall_s).unwrap_or(0.0);
    let prev_wall_start = prev_meta
        .as_ref()
        .map(|m| m.wall_start_unix_s)
        .unwrap_or(0.0);
    let wall_start_unix_s = if prev_meta.is_none() || round_index == 0 {
        round_start
    } else if prev_wall_start > 0.0 {
        prev_wall_start
    } else {
        // Legacy archives without an anchor: continue from the stored wall_s.
        (now - (prev_wall + round_wall_s)).max(0.0)
    };
    let wall_s = ((now - wall_start_unix_s).max(0.0)).max(prev_wall + round_wall_s);
    let stop = evaluate_stop(
        &scenario.stop,
        &StopInput {
            round_index,
            n_ok: n_ok_archive,
            hv: Some(hv),
            hv_prev,
            hv_stall_rounds: stall,
            compute_s,
            wall_s,
            hv_scale_ok: world.scale_ok,
        },
    );

    let merge_meta = MergeMeta {
        round_index,
        stop_recommended: stop.stop_recommended,
        stop_reasons: stop.reasons.clone(),
        same_round_hash_collisions: same_round_collisions,
        incomplete_round: incomplete,
        missing_shards: missing,
        recovered_state: plan.recovered_state,
        recovered_from: if plan.recovered_state {
            "archive".into()
        } else {
            "state".into()
        },
        hv,
        hv_prev,
        pareto_epsilon: scenario.pareto.epsilon,
        epsilon_auto_active,
        epsilon_auto_std,
        scale_delta,
        round_wall_s,
        hv_stall_rounds: stall,
        hv_bounds_exceeded: bounds_exceeded,
        timeout_fraction,
        n_ok: n_ok_archive,
        warnings: warnings.clone(),
        anisotropic_active,
        axis_scores: axis_scores.clone(),
    };
    fs::write(
        paths.round(round_index).join("merge_meta.json"),
        serde_json::to_string_pretty(&merge_meta)?,
    )?;

    let meta = ArchiveMeta {
        space_version: scenario.space_version.clone(),
        dataset_fingerprint: scenario.dataset_fingerprint(mock),
        last_round_index: round_index,
        scenario_slug: scenario.slug().to_string(),
        eval_identity: scenario.eval_identity(),
        hv_prev: Some(hv),
        hv_stall_rounds: stall,
        wall_s,
        wall_start_unix_s,
        hv_bounds_min: Some(world.min),
        hv_bounds_max: Some(world.max),
    };
    fs::write(paths.archive_meta(), serde_json::to_string_pretty(&meta)?)?;
    write_round_snapshot(&paths, round_index)?;

    println!(
        "merge-round {round_index} hv={hv:.6} n_ok={n_ok_archive} stop_recommended={} reasons={:?}",
        merge_meta.stop_recommended, merge_meta.stop_reasons
    );
    for w in &warnings {
        eprintln!("Warnung: {w}");
    }
    Ok(merge_meta)
}

fn freeze_next(plan: &PlanFile, _next_round: u32) -> Vec<RegionSpec> {
    plan.regions
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut n = r.clone();
            n.parent_region_id = Some(r.region_id.clone());
            n.region_id = format!("r{}-{i}", plan.round_index + 1);
            n
        })
        .collect()
}

fn build_next_regions(
    plan: &PlanFile,
    rows: &[(RegionSpec, u32, u32, u32, u32, u32, f64, RoundOutcome)],
    scores: &[f64],
    delta: &[Trial],
    archive: &[Trial],
    front: &[Trial],
    scenario: &Scenario,
    world: &HvWorld,
    round_index: u32,
    min_trials: u32,
) -> Vec<RegionSpec> {
    let max_r = scenario.max_regions.max(1);
    let e_explore = if max_r >= 2 {
        ((scenario.explore_fraction * max_r as f64).floor() as u32).max(1)
    } else {
        0
    };
    let e_carry = max_r.saturating_sub(e_explore);

    let mut survivors: Vec<(usize, RegionSpec, RoundOutcome, u32)> = Vec::new();
    for (i, (region, _, _, _, _, n_lin, _, outcome)) in rows.iter().enumerate() {
        let mut r = region.clone();
        apply_streaks(&mut r, *outcome);
        if !matches!(outcome, RoundOutcome::Neutral) {
            adapt_length(&mut r, scenario);
        }
        let discard = should_discard(
            &r,
            *n_lin,
            *outcome,
            min_trials,
            scenario.region.l_min,
            scenario.region.tau_fail,
        );
        let low_l = r.l < scenario.region.l_min;
        let last_chance = !low_l
            && scenario.region.last_chance
            && matches!(outcome, RoundOutcome::Failure)
            && *n_lin < min_trials
            && !r.last_chance;
        if discard && !last_chance {
            continue;
        }
        if last_chance {
            // Last chance keeps L unchanged (§6.5) and only widens sampling.
            r.l = region.l;
            r.l_i = region.l_i.clone();
        }
        survivors.push((i, r, *outcome, *n_lin));
    }

    survivors.sort_by(|a, b| scores[b.0].partial_cmp(&scores[a.0]).unwrap());
    let mut next = Vec::new();
    let mut carry_left = e_carry;
    for (_, mut r, outcome, n_lin) in survivors {
        if carry_left == 0 || next.len() as u32 >= max_r {
            break;
        }
        let low_l = r.l < scenario.region.l_min;
        let last_chance = !low_l
            && scenario.region.last_chance
            && matches!(outcome, RoundOutcome::Failure)
            && n_lin < min_trials
            && !region_was_last_chance(plan, &r);
        let success = matches!(
            outcome,
            RoundOutcome::SuccessExpand | RoundOutcome::SuccessDeltaOnly
        );
        let points = region_continuous_points(&r, delta, archive);
        if carry_left >= 2
            && next.len() as u32 + 2 <= max_r
            && success
            && !last_chance
            && can_split_region(&r, scenario, &points)
        {
            if let Some((a, b)) = split_region(
                &r,
                scenario,
                round_index + 1,
                next.len(),
                next.len() + 1,
                &points,
            ) {
                next.push(a);
                next.push(b);
                carry_left -= 2;
                continue;
            }
        }
        let anchor =
            pick_anchor(&r, delta, archive, front, scenario, world).unwrap_or(r.center.clone());
        let new_id = format!("r{}-{}", round_index + 1, next.len());
        r = refine_region(&r, new_id, anchor, scenario, last_chance);
        next.push(r);
        carry_left -= 1;
    }

    let mut n_explore = e_explore;
    if scenario.fill_regions {
        n_explore = max_r.saturating_sub(next.len() as u32);
    } else if next.is_empty() {
        n_explore = n_explore.max(1);
    }
    n_explore = n_explore.min(max_r.saturating_sub(next.len() as u32));
    let dim = n_continuous_dims(&scenario.space.specs);
    let mut rng = rng_from_seed(plan_seed(scenario.scenario_seed) ^ ((round_index + 1) as u64));
    let mut cands: Vec<Vec<f64>> = archive
        .iter()
        .filter(|t| t.is_ok() && t.continuous.len() == dim)
        .map(|t| t.continuous.clone())
        .collect();
    // Uncovered-Kandidaten: FPS sonst nur auf bereits gesehenen Archivpunkten.
    cands.extend(lhs(32, dim.max(1), &mut rng));
    let first = sample_unit(dim.max(1), &mut rng);
    let first = if dim == 0 { Vec::new() } else { first };
    let centers = fps(n_explore as usize, &cands, pad_center(first, dim));
    for (k, c) in centers.into_iter().enumerate() {
        if next.len() as u32 >= max_r {
            break;
        }
        let id = format!("r{}-{}", round_index + 1, next.len());
        let lin = format!("lin-{}-{}", round_index + 1, k);
        next.push(new_explore(
            id,
            lin,
            pad_center(c, dim),
            round_index + 1,
            scenario,
            dim,
        ));
    }
    let n_fixed = next
        .iter()
        .filter(|r| r.operator != Operator::Explore)
        .count();
    if next.len() > n_fixed {
        let (kept, explore) = next.split_at_mut(n_fixed);
        assign_bound_lists(explore, scenario, kept);
    }
    next
}

fn region_continuous_points(
    region: &RegionSpec,
    delta: &[Trial],
    archive: &[Trial],
) -> Vec<Vec<f64>> {
    let mut pts = Vec::new();
    for t in delta.iter().chain(archive.iter()) {
        if t.is_ok() && t.region_id == region.region_id && !t.continuous.is_empty() {
            pts.push(t.continuous.clone());
        }
    }
    pts
}

fn write_round_snapshot(paths: &Paths, round_index: u32) -> Result<()> {
    let dest = paths.snapshot(round_index);
    if dest.exists() {
        fs::remove_dir_all(&dest)?;
    }
    fs::create_dir_all(&dest)?;
    copy_if_exists(&paths.archive(), &dest.join("archive.csv"))?;
    copy_if_exists(&paths.front(), &dest.join("pareto_front_latest.csv"))?;
    copy_if_exists(&paths.archive_meta(), &dest.join("archive_meta.json"))?;
    copy_if_exists(&paths.hv_bounds(), &dest.join("hv_scale_bounds.json"))?;
    Ok(())
}

fn copy_if_exists(src: &Path, dest: &Path) -> Result<()> {
    if src.exists() {
        fs::copy(src, dest)?;
    }
    Ok(())
}

/// Restore the merged study state of round `from_round`. Later round folders move
/// into a backup directory. Wall-clock accounting is kept.
pub fn rollback_from_round(
    scenario_path: &Path,
    out_dir: &Path,
    from_round: u32,
    mock: bool,
) -> Result<()> {
    let scenario = Scenario::load(scenario_path)?;
    require_valid(&scenario)?;
    let mock = mock_requested(mock);
    let paths = Paths::new(out_dir);
    let next_path = paths.next_regions(from_round);
    if !next_path.exists() {
        bail!(
            "Rollback nach Runde {from_round} braucht round-{from_round}/next_regions.json — Abbruch"
        );
    }
    if let Some(meta) = load_meta(&paths)? {
        check_archive_identity(&meta, &scenario, mock)?;
    }

    let kept_wall = load_meta(&paths)?.map(|m| (m.wall_s, m.wall_start_unix_s));
    restore_global_after_round(&paths, &scenario, from_round, mock)?;
    if let Some((wall_s, wall_start)) = kept_wall {
        if let Some(mut meta) = load_meta(&paths)? {
            meta.wall_s = wall_s;
            meta.wall_start_unix_s = wall_start;
            fs::write(paths.archive_meta(), serde_json::to_string_pretty(&meta)?)?;
        }
    }

    let stamp = now_unix_s().round() as u64;
    let backup = paths
        .out
        .join(format!("rollback-backup-{from_round}-{stamp}"));
    let mut moved = false;
    if paths.out.exists() {
        for entry in fs::read_dir(&paths.out)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if let Some(idx) = name
                .strip_prefix("round-")
                .and_then(|s| s.parse::<u32>().ok())
            {
                if idx > from_round {
                    if !moved {
                        fs::create_dir_all(&backup)?;
                        moved = true;
                    }
                    fs::rename(entry.path(), backup.join(entry.file_name()))?;
                }
            }
        }
    }
    println!(
        "rollback from-round {from_round} last_round_index={from_round}{}",
        if moved {
            format!(" backup={}", backup.display())
        } else {
            String::new()
        }
    );
    Ok(())
}

fn restore_global_after_round(
    paths: &Paths,
    scenario: &Scenario,
    from_round: u32,
    mock: bool,
) -> Result<()> {
    fs::create_dir_all(paths.global())?;
    let snap = paths.snapshot(from_round);
    if snap.join("archive.csv").exists() && snap.join("archive_meta.json").exists() {
        copy_if_exists(&snap.join("archive.csv"), &paths.archive())?;
        copy_if_exists(&snap.join("pareto_front_latest.csv"), &paths.front())?;
        copy_if_exists(&snap.join("archive_meta.json"), &paths.archive_meta())?;
        let snap_bounds = snap.join("hv_scale_bounds.json");
        if snap_bounds.exists() {
            fs::copy(&snap_bounds, paths.hv_bounds())?;
        } else if paths.hv_bounds().exists() {
            fs::remove_file(paths.hv_bounds())?;
        }
        return Ok(());
    }
    rebuild_global_from_rounds(paths, scenario, from_round, mock)
}

fn rebuild_global_from_rounds(
    paths: &Paths,
    scenario: &Scenario,
    from_round: u32,
    mock: bool,
) -> Result<()> {
    let mut archive: Vec<Trial> = Vec::new();
    for k in 0..=from_round {
        let p = paths.round(k).join("trials.csv");
        if !p.exists() {
            bail!("Rollback ohne Snapshot: round-{k}/trials.csv fehlt — Abbruch");
        }
        let round_trials = read_trials(&p, &scenario.objectives)?;
        let mut combined = archive.clone();
        combined.extend(round_trials.into_iter().filter(|t| t.is_ok()));
        let (kept, _) = dedup_keep(combined, scenario);
        archive = kept.into_iter().filter(|t| t.is_ok()).collect();
        archive.sort_by(|a, b| a.param_hash.cmp(&b.param_hash));
    }
    write_trials(&paths.archive(), &scenario.objectives, &archive)?;
    let front = raw_front(&archive, scenario);
    write_trials(&paths.front(), &scenario.objectives, &front)?;

    let merge_meta_path = paths.round(from_round).join("merge_meta.json");
    let stall = if merge_meta_path.exists() {
        let m: MergeMeta = serde_json::from_str(&fs::read_to_string(&merge_meta_path)?)?;
        m.hv_stall_rounds
    } else {
        0
    };
    let world = hv_world(&archive, scenario, None);
    let hv = world.hv(&archive, scenario);
    let meta = ArchiveMeta {
        space_version: scenario.space_version.clone(),
        dataset_fingerprint: scenario.dataset_fingerprint(mock),
        last_round_index: from_round,
        scenario_slug: scenario.slug().to_string(),
        eval_identity: scenario.eval_identity(),
        hv_prev: Some(hv),
        hv_stall_rounds: stall,
        wall_s: 0.0,
        wall_start_unix_s: 0.0,
        hv_bounds_min: Some(world.min),
        hv_bounds_max: Some(world.max),
    };
    fs::write(paths.archive_meta(), serde_json::to_string_pretty(&meta)?)?;
    if scenario.pareto.hv_scale == HvScale::FixedAfterRound {
        let after = scenario.pareto.hv_scale_fixed_after_round.unwrap_or(0);
        if from_round >= after {
            let mut frozen_archive: Vec<Trial> = Vec::new();
            for k in 0..=after {
                let p = paths.round(k).join("trials.csv");
                if !p.exists() {
                    bail!("Rollback ohne Snapshot: round-{k}/trials.csv fehlt — Abbruch");
                }
                let round_trials = read_trials(&p, &scenario.objectives)?;
                let mut combined = frozen_archive.clone();
                combined.extend(round_trials.into_iter().filter(|t| t.is_ok()));
                let (kept, _) = dedup_keep(combined, scenario);
                frozen_archive = kept.into_iter().filter(|t| t.is_ok()).collect();
            }
            let frozen_world = hv_world(&frozen_archive, scenario, None);
            persist_bounds_if_needed(paths, scenario, after, &frozen_world, None)?;
        } else if paths.hv_bounds().exists() {
            fs::remove_file(paths.hv_bounds())?;
        }
    }
    Ok(())
}

fn region_was_last_chance(plan: &PlanFile, r: &RegionSpec) -> bool {
    plan.regions
        .iter()
        .find(|p| p.lineage_id == r.lineage_id)
        .map(|p| p.last_chance)
        .unwrap_or(false)
}

fn bounds_scale_delta(
    prev_min: [f64; 2],
    prev_max: [f64; 2],
    new_min: [f64; 2],
    new_max: [f64; 2],
    floor: f64,
) -> f64 {
    let mut delta = 0.0f64;
    for i in 0..2 {
        let span = (prev_max[i] - prev_min[i]).max(floor);
        delta = delta.max((new_min[i] - prev_min[i]).abs() / span);
        delta = delta.max((new_max[i] - prev_max[i]).abs() / span);
    }
    delta
}

fn load_frozen_bounds(
    paths: &Paths,
    scenario: &Scenario,
    round_index: u32,
) -> Result<Option<([f64; 2], [f64; 2])>> {
    if scenario.pareto.hv_scale != HvScale::FixedAfterRound {
        return Ok(None);
    }
    let after = scenario.pareto.hv_scale_fixed_after_round.unwrap_or(0);
    if round_index <= after {
        return Ok(None);
    }
    let p = paths.hv_bounds();
    if p.exists() {
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(p)?)?;
        let min = [
            v["min"][0].as_f64().unwrap_or(0.0),
            v["min"][1].as_f64().unwrap_or(0.0),
        ];
        let max = [
            v["max"][0].as_f64().unwrap_or(1.0),
            v["max"][1].as_f64().unwrap_or(1.0),
        ];
        return Ok(Some((min, max)));
    }
    // Archive fallbacks only carry archive.csv + archive_meta.json; reconstruct
    // frozen HV bounds from the persisted archive metadata when the sidecar is gone.
    if let Some(meta) = load_meta(paths)? {
        if let (Some(min), Some(max)) = (meta.hv_bounds_min, meta.hv_bounds_max) {
            if min.iter().chain(max.iter()).all(|v| v.is_finite()) {
                return Ok(Some((min, max)));
            }
        }
    }
    Ok(None)
}

fn persist_bounds_if_needed(
    paths: &Paths,
    scenario: &Scenario,
    round_index: u32,
    world: &HvWorld,
    frozen: Option<([f64; 2], [f64; 2])>,
) -> Result<()> {
    if scenario.pareto.hv_scale != HvScale::FixedAfterRound {
        return Ok(());
    }
    let after = scenario.pareto.hv_scale_fixed_after_round.unwrap_or(0);
    let bounds = if round_index == after {
        Some((world.min, world.max))
    } else if let Some(frozen) = frozen {
        // After an archive fallback the sidecar may be gone; rewrite it from the
        // reconstructed frozen bounds so later state artifacts keep the scale.
        if paths.hv_bounds().exists() {
            None
        } else {
            Some(frozen)
        }
    } else {
        None
    };
    if let Some((min, max)) = bounds {
        let v = serde_json::json!({"min": min, "max": max, "round": after});
        fs::write(paths.hv_bounds(), serde_json::to_string_pretty(&v)?)?;
    }
    Ok(())
}

pub fn run_local(
    scenario_path: &Path,
    out_dir: &Path,
    rounds: u32,
    seed: Option<u64>,
    mock: bool,
) -> Result<()> {
    let scenario = Scenario::load(scenario_path)?;
    let mock = mock_requested(mock);
    for k in 0..rounds {
        plan_round(scenario_path, out_dir, k, seed, false, mock)?;
        for i in 0..scenario.max_regions {
            run_shard(scenario_path, out_dir, k, i, seed, mock)?;
        }
        let meta = merge_round(scenario_path, out_dir, k, seed, mock)?;
        if meta.stop_recommended {
            println!("Stopp empfohlen nach Runde {k}: {:?}", meta.stop_reasons);
            break;
        }
    }
    Ok(())
}

/// Lokale globale Baseline: schreibt `trials.csv` und `baseline_meta.json`.
pub fn run_baseline(
    scenario_path: &Path,
    out_dir: &Path,
    budget: u32,
    seed: Option<u64>,
    mock: bool,
    sampler: &str,
) -> Result<()> {
    let scenario = Scenario::load(scenario_path)?;
    require_valid(&scenario)?;
    if budget == 0 {
        bail!("run-baseline braucht --budget >= 1");
    }
    let seed = seed.unwrap_or(scenario.scenario_seed);
    let trials = match sampler {
        "lhs" => run_global_lhs(&scenario, budget, seed, mock)?,
        "sobol" => run_global_sobol(&scenario, budget, seed, mock)?,
        other => bail!("run-baseline sampler muss lhs oder sobol sein, got {other}"),
    };
    fs::create_dir_all(out_dir)?;
    write_trials(&out_dir.join("trials.csv"), &scenario.objectives, &trials)?;
    let meta = serde_json::json!({
        "sampler": sampler,
        "budget": budget,
        "seed": seed,
        "n_trials": trials.len(),
        "n_ok": trials.iter().filter(|t| t.is_ok()).count(),
        "mock": mock_requested(mock),
        "scenario_slug": scenario.slug(),
        "mock_model": scenario.eval.mock_model.as_str(),
    });
    fs::write(
        out_dir.join("baseline_meta.json"),
        serde_json::to_string_pretty(&meta)?,
    )?;
    Ok(())
}

/// Global LHS baseline used by G20 and stress tests.
pub fn run_global_lhs(
    scenario: &Scenario,
    budget: u32,
    seed: u64,
    mock: bool,
) -> Result<Vec<Trial>> {
    run_global_sampler(scenario, budget, seed, mock, SamplerRequest::Lhs)
}

/// Global Sobol baseline at equal budget.
pub fn run_global_sobol(
    scenario: &Scenario,
    budget: u32,
    seed: u64,
    mock: bool,
) -> Result<Vec<Trial>> {
    run_global_sampler(scenario, budget, seed, mock, SamplerRequest::Sobol)
}

fn run_global_sampler(
    scenario: &Scenario,
    budget: u32,
    seed: u64,
    mock: bool,
    sampler: SamplerRequest,
) -> Result<Vec<Trial>> {
    let mock = mock_requested(mock);
    let eval = backend(scenario, mock);
    let n_search = n_search_dims(&scenario.space.specs);
    let units = match sampler {
        SamplerRequest::Lhs => {
            let mut rng = rng_from_seed(seed);
            lhs(budget as usize, n_search, &mut rng)
        }
        SamplerRequest::Sobol => sobol(budget as usize, n_search, seed),
        other => bail!(
            "global baseline only supports lhs/sobol, got {}",
            other.as_str()
        ),
    };
    let fp = scenario.dataset_fingerprint(mock);
    let identity = scenario.eval_identity();
    let timeout = Duration::from_secs_f64(
        scenario
            .eval_timing
            .resolved_trial_timeout_s()
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(30.0),
    );
    let mut trials = Vec::new();
    let run_id = match sampler {
        SamplerRequest::Lhs => format!("g20-{seed}"),
        SamplerRequest::Sobol => format!("global-sobol-{seed}"),
        _ => unreachable!(),
    };
    let tmp = std::env::temp_dir().join(format!("pareo-global-{seed}-{}", Uuid::new_v4()));
    fs::create_dir_all(&tmp)?;
    let result = (|| -> Result<Vec<Trial>> {
        for (i, unit) in units.into_iter().enumerate() {
            let p = decode_unit(&scenario.space.specs, &unit)?;
            let hash = param_hash(
                &scenario.space_version,
                &fp,
                &scenario.space.specs,
                &p.values,
                &identity,
            );
            let work = tmp.join(format!("t{i}"));
            let outcome = eval.evaluate(&p.values, &work, timeout);
            let (status, obj, elapsed, reason) = match outcome {
                EvalOutcome::Ok { obj, elapsed_s } => (TrialStatus::Ok, obj, elapsed_s, None),
                EvalOutcome::Timeout { elapsed_s, reason } => {
                    (TrialStatus::Timeout, [f64::NAN; 2], elapsed_s, Some(reason))
                }
                EvalOutcome::EvalError { reason, elapsed_s } => (
                    TrialStatus::EvalError,
                    [f64::NAN; 2],
                    elapsed_s,
                    Some(reason),
                ),
                EvalOutcome::InvalidMetric { reason, elapsed_s } => (
                    TrialStatus::InvalidMetric,
                    [f64::NAN; 2],
                    elapsed_s,
                    Some(reason),
                ),
            };
            trials.push(Trial {
                run_id: run_id.clone(),
                round_index: 0,
                region_id: "global".into(),
                lineage_id: "global".into(),
                shard_index: 0,
                param_hash: hash,
                status,
                obj,
                elapsed_s: elapsed,
                scenario_name: scenario.slug().into(),
                space_version: scenario.space_version.clone(),
                dataset_fingerprint: fp.clone(),
                pareo_version: PAREO_VERSION.into(),
                scenario_seed: seed,
                eval_seeds: if scenario.uses_pareo_seeds() {
                    scenario.eval_seed_block()
                } else {
                    Vec::new()
                },
                shard_seed: None,
                error_reason: reason,
                params: p.values,
                continuous: p.continuous,
            });
        }
        Ok(trials)
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

pub fn hv_of_trials(trials: &[Trial], scenario: &Scenario) -> f64 {
    let world = hv_world(trials, scenario, None);
    world.hv(trials, scenario)
}

/// HV mit festen Bounds, damit G20-Arme vergleichbar bleiben.
pub fn hv_of_trials_fixed(
    trials: &[Trial],
    scenario: &Scenario,
    min: [f64; 2],
    max: [f64; 2],
) -> f64 {
    let world = hv_world(trials, scenario, Some((min, max)));
    world.hv(trials, scenario)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::RoundOutcome;

    fn slot_scenario(fill: bool) -> Scenario {
        let mut sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "max_regions": 4,
            "explore_fraction": 0.25,
            "region": {"l_init": 0.8, "l_min": 0.08, "tau_fail": 1}
        }"#,
        )
        .unwrap();
        sc.fill_regions = fill;
        sc
    }

    #[test]
    fn bounds_scale_delta_detects_relative_change() {
        let d = bounds_scale_delta([0.0, 0.0], [1.0, 2.0], [-0.1, 0.0], [1.1, 2.0], 1e-9);
        assert!((d - 0.1).abs() < 1e-12);
    }

    #[test]
    fn slots_stay_empty_without_fill_regions() {
        let sc = slot_scenario(false);
        let r0 = initial_region(0, vec![0.2], &sc, 1);
        let r1 = initial_region(1, vec![0.8], &sc, 1);
        let rows = vec![
            (r0.clone(), 4, 0, 0, 0, 4, 1.0, RoundOutcome::SuccessExpand),
            (r1.clone(), 4, 0, 0, 0, 4, 0.5, RoundOutcome::SuccessExpand),
        ];
        let plan = PlanFile {
            round_index: 0,
            run_id: "r".into(),
            n_regions: 2,
            regions: vec![r0, r1],
            recovered_state: false,
            started_at_unix_s: 0.0,
            axis_scores: Vec::new(),
        };
        let world = hv_world(&[], &sc, None);
        let next = build_next_regions(&plan, &rows, &[1.0, 0.5], &[], &[], &[], &sc, &world, 0, 4);
        // 2 refine (+ 1 explore) = 3; fourth slot stays empty until fill_regions.
        assert_eq!(next.len(), 3);
        assert_eq!(
            next.iter()
                .filter(|r| r.operator == Operator::Refine)
                .count(),
            2
        );
        assert_eq!(
            next.iter()
                .filter(|r| r.operator == Operator::Explore)
                .count(),
            1
        );

        let sc_fill = slot_scenario(true);
        let next_fill = build_next_regions(
            &plan,
            &rows,
            &[1.0, 0.5],
            &[],
            &[],
            &[],
            &sc_fill,
            &world,
            0,
            4,
        );
        assert_eq!(next_fill.len(), 4);
    }

    #[test]
    fn low_l_is_not_overridden_by_last_chance() {
        let sc = slot_scenario(false);
        let mut r = initial_region(0, vec![0.5], &sc, 1);
        r.l = 0.1; // adapt_length halves to 0.05 < l_min 0.08
        r.succ_streak = 0;
        r.fail_streak = 0;
        r.last_chance = false;
        let rows = vec![(r.clone(), 4, 0, 0, 0, 4, 0.0, RoundOutcome::Failure)];
        let plan = PlanFile {
            round_index: 0,
            run_id: "r".into(),
            n_regions: 1,
            regions: vec![r],
            recovered_state: false,
            started_at_unix_s: 0.0,
            axis_scores: Vec::new(),
        };
        let world = hv_world(&[], &sc, None);
        let next = build_next_regions(&plan, &rows, &[0.0], &[], &[], &[], &sc, &world, 0, 4);
        assert!(next.iter().all(|x| x.lineage_id != "lin-0"));
        assert!(next.iter().any(|x| x.operator == Operator::Explore));
    }

    #[test]
    fn last_chance_runs_once_with_same_lineage_and_wide_box() {
        let sc = slot_scenario(false);
        let mut r = initial_region(0, vec![0.5], &sc, 1);
        r.fail_streak = 0;
        r.succ_streak = 0;
        let rows = vec![(r.clone(), 4, 0, 0, 0, 2, 0.0, RoundOutcome::Failure)];
        let plan = PlanFile {
            round_index: 0,
            run_id: "r".into(),
            n_regions: 1,
            regions: vec![r.clone()],
            recovered_state: false,
            started_at_unix_s: 0.0,
            axis_scores: Vec::new(),
        };
        let world = hv_world(&[], &sc, None);
        // n_trials_ok=2 < min_trials=4 -> last_chance should apply once.
        let next = build_next_regions(&plan, &rows, &[0.0], &[], &[], &[], &sc, &world, 0, 4);
        let refined: Vec<_> = next.iter().filter(|x| x.lineage_id == "lin-0").collect();
        assert_eq!(refined.len(), 1);
        assert!(refined[0].wide_only);
        assert!(refined[0].last_chance);
        // L unchanged from the pre-round region (0.8), not the adapted 0.4.
        assert!((refined[0].l - 0.8).abs() < 1e-12);

        // Following round: was already last_chance and still Failure with too few ok -> discarded.
        let already = refined[0].clone();
        let plan2 = PlanFile {
            round_index: 1,
            run_id: "r2".into(),
            n_regions: 1,
            regions: vec![already.clone()],
            recovered_state: false,
            started_at_unix_s: 0.0,
            axis_scores: Vec::new(),
        };
        let rows2 = vec![(already, 4, 0, 0, 0, 2, 0.0, RoundOutcome::Failure)];
        let next2 = build_next_regions(&plan2, &rows2, &[0.0], &[], &[], &[], &sc, &world, 1, 4);
        // Last chance is not repeated: a surviving lin-0 refines normally again.
        let lin2: Vec<_> = next2.iter().filter(|x| x.lineage_id == "lin-0").collect();
        assert!(lin2.len() <= 1);
        if let Some(r2) = lin2.first() {
            assert!(!r2.wide_only);
            assert!(!r2.last_chance);
            assert!((r2.l - 0.4).abs() < 1e-12);
        }
    }

    #[test]
    fn frozen_bounds_fall_back_to_archive_meta_when_sidecar_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path();
        let paths = Paths::new(out);
        fs::create_dir_all(paths.global()).unwrap();
        let meta = ArchiveMeta {
            space_version: "1".into(),
            dataset_fingerprint: "mock:x".into(),
            last_round_index: 1,
            scenario_slug: "x".into(),
            eval_identity: String::new(),
            hv_prev: Some(0.5),
            hv_stall_rounds: 0,
            wall_s: 1.0,
            wall_start_unix_s: 0.0,
            hv_bounds_min: Some([-2.0, -3.0]),
            hv_bounds_max: Some([4.0, 5.0]),
        };
        fs::write(paths.archive_meta(), serde_json::to_string(&meta).unwrap()).unwrap();
        let scenario: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x0","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "pareto": {"hv_scale": "fixed_after_round", "hv_scale_fixed_after_round": 0}
        }"#,
        )
        .unwrap();
        assert!(!paths.hv_bounds().exists());
        assert_eq!(
            load_frozen_bounds(&paths, &scenario, 2).unwrap(),
            Some(([-2.0, -3.0], [4.0, 5.0]))
        );
    }

    #[test]
    fn archive_p95_uses_nearest_rank_over_ok_trials() {
        let make = |elapsed: f64, status: &str| -> Trial {
            serde_json::from_value(serde_json::json!({
                "run_id": "r",
                "round_index": 0,
                "region_id": "r0-0",
                "lineage_id": "lin-0",
                "shard_index": 0,
                "param_hash": format!("h{elapsed}"),
                "status": status,
                "obj": [1.0, 1.0],
                "elapsed_s": elapsed,
                "scenario_name": "s",
                "space_version": "1",
                "dataset_fingerprint": "mock:s",
                "pareo_version": "t",
                "scenario_seed": 1
            }))
            .unwrap()
        };
        let trials = vec![
            make(1.0, "ok"),
            make(2.0, "ok"),
            make(3.0, "ok"),
            make(4.0, "ok"),
            make(100.0, "timeout"),
        ];
        let p95 = archive_p95_s(&trials).unwrap();
        assert!((p95 - 4.0).abs() < 1e-12);
        assert_eq!(archive_p95_s(&[]), None);
    }
}
