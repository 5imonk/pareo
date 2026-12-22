use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sense {
    Min,
    Max,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Objective {
    pub name: String,
    pub sense: Sense,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HvScale {
    Running,
    FixedAfterRound,
}

impl Default for HvScale {
    fn default() -> Self {
        Self::Running
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParetoConfig {
    #[serde(default = "default_epsilon")]
    pub epsilon: [f64; 2],
    #[serde(default)]
    pub hv_scale: HvScale,
    #[serde(default)]
    pub hv_scale_fixed_after_round: Option<u32>,
    #[serde(default)]
    pub hv_ref: Option<[f64; 2]>,
    #[serde(default = "default_epsilon_floor")]
    pub epsilon_floor: f64,
}

fn default_epsilon() -> [f64; 2] {
    [0.0, 0.0]
}
fn default_epsilon_floor() -> f64 {
    1e-9
}

impl Default for ParetoConfig {
    fn default() -> Self {
        Self {
            epsilon: default_epsilon(),
            hv_scale: HvScale::Running,
            hv_scale_fixed_after_round: None,
            hv_ref: None,
            epsilon_floor: default_epsilon_floor(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Fixed,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecMode {
    Fixed,
    Range,
    LogRange,
    LogInt,
    List,
    LogList,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchSpec {
    pub name: String,
    pub role: Role,
    pub mode: SpecMode,
    #[serde(default)]
    pub lo: Option<f64>,
    #[serde(default)]
    pub hi: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub value: Option<serde_json::Value>,
    #[serde(default)]
    pub values: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub log_base: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceConfig {
    pub specs: Vec<SearchSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatRows {
    PerSeed,
    Aggregated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AggSource {
    Eval,
    Pareo,
}

impl Default for AggSource {
    fn default() -> Self {
        Self::Eval
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepeatAggregation {
    #[serde(default)]
    pub source: AggSource,
    #[serde(default = "default_repeat_agg")]
    pub repeat_agg: String,
    #[serde(default = "default_repeat_agg_param")]
    pub repeat_agg_param: f64,
    #[serde(default)]
    pub per_objective: BTreeMap<String, ObjectiveAgg>,
}

fn default_repeat_agg() -> String {
    "identity".into()
}
fn default_repeat_agg_param() -> f64 {
    0.5
}

impl Default for RepeatAggregation {
    fn default() -> Self {
        Self {
            source: AggSource::Eval,
            repeat_agg: default_repeat_agg(),
            repeat_agg_param: default_repeat_agg_param(),
            per_objective: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectiveAgg {
    pub repeat_agg: String,
    #[serde(default = "default_repeat_agg_param")]
    pub repeat_agg_param: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalConfig {
    #[serde(default)]
    pub binary: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_csv")]
    pub csv: String,
    #[serde(default)]
    pub csv_columns: Option<Vec<String>>,
    #[serde(default)]
    pub repeat_rows: Option<RepeatRows>,
    #[serde(default)]
    pub n_repeats: Option<u32>,
    #[serde(default)]
    pub identity: BTreeMap<String, String>,
    #[serde(default)]
    pub forbidden_args: Vec<String>,
}

fn default_csv() -> String {
    "summary.csv".into()
}

impl Default for EvalConfig {
    fn default() -> Self {
        Self {
            binary: None,
            args: Vec::new(),
            csv: default_csv(),
            csv_columns: None,
            repeat_rows: Some(RepeatRows::Aggregated),
            n_repeats: None,
            identity: BTreeMap::new(),
            forbidden_args: vec![
                "--search".into(),
                "tpe".into(),
                "--search-mode".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimingProfile {
    Fast,
    Slow,
    Custom,
}

impl Default for TimingProfile {
    fn default() -> Self {
        Self::Fast
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunnerClass {
    Hosted,
    SelfHosted,
}

impl Default for RunnerClass {
    fn default() -> Self {
        Self::Hosted
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrialsMode {
    Fixed,
    Auto,
}

impl Default for TrialsMode {
    fn default() -> Self {
        Self::Fixed
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalTiming {
    #[serde(default)]
    pub profile: TimingProfile,
    #[serde(default)]
    pub runner_class: RunnerClass,
    #[serde(default = "default_expected_elapsed")]
    pub expected_trial_elapsed_s: f64,
    #[serde(default)]
    pub trial_elapsed_upper_s: Option<f64>,
    #[serde(default)]
    pub trial_timeout_s: Option<f64>,
    #[serde(default = "default_timeout_margin")]
    pub per_trial_timeout_margin: f64,
    #[serde(default = "default_shard_budget")]
    pub shard_wall_budget_s: f64,
    #[serde(default = "default_job_overhead")]
    pub job_overhead_s: f64,
    #[serde(default)]
    pub trials_per_shard: Option<u32>,
    #[serde(default)]
    pub trials_per_shard_mode: TrialsMode,
    #[serde(default = "default_auto_safety")]
    pub auto_trials_safety: f64,
    #[serde(default = "default_p95_after")]
    pub use_archive_p95_after_round: u32,
    #[serde(default = "default_timeout_frac")]
    pub max_timeout_fraction: f64,
}

fn default_expected_elapsed() -> f64 {
    1.0
}
fn default_timeout_margin() -> f64 {
    1.25
}
fn default_shard_budget() -> f64 {
    14400.0
}
fn default_job_overhead() -> f64 {
    600.0
}
fn default_auto_safety() -> f64 {
    0.85
}
fn default_p95_after() -> u32 {
    1
}
fn default_timeout_frac() -> f64 {
    0.05
}

impl Default for EvalTiming {
    fn default() -> Self {
        Self {
            profile: TimingProfile::Fast,
            runner_class: RunnerClass::Hosted,
            expected_trial_elapsed_s: default_expected_elapsed(),
            trial_elapsed_upper_s: Some(5.0),
            trial_timeout_s: Some(30.0),
            per_trial_timeout_margin: default_timeout_margin(),
            shard_wall_budget_s: default_shard_budget(),
            job_overhead_s: default_job_overhead(),
            trials_per_shard: None,
            trials_per_shard_mode: TrialsMode::Fixed,
            auto_trials_safety: default_auto_safety(),
            use_archive_p95_after_round: default_p95_after(),
            max_timeout_fraction: default_timeout_frac(),
        }
    }
}

impl EvalTiming {
    pub fn resolved_trial_timeout_s(&self) -> Option<f64> {
        if let Some(t) = self.trial_timeout_s {
            return Some(t);
        }
        self.trial_elapsed_upper_s
            .map(|u| u * self.per_trial_timeout_margin)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreWeights {
    #[serde(default = "default_w_hv")]
    pub w_hv: f64,
    #[serde(default = "default_w_ucb")]
    pub w_ucb: f64,
    #[serde(default = "default_w_cover")]
    pub w_cover: f64,
    #[serde(default = "default_overlap_lambda")]
    pub region_overlap_lambda: f64,
}

fn default_w_hv() -> f64 {
    1.0
}
fn default_w_ucb() -> f64 {
    0.4
}
fn default_w_cover() -> f64 {
    0.3
}
fn default_overlap_lambda() -> f64 {
    0.3
}

impl Default for ScoreWeights {
    fn default() -> Self {
        Self {
            w_hv: default_w_hv(),
            w_ucb: default_w_ucb(),
            w_cover: default_w_cover(),
            region_overlap_lambda: default_overlap_lambda(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StopConfig {
    #[serde(default)]
    pub max_rounds: Option<u32>,
    #[serde(default)]
    pub max_evals: Option<u32>,
    #[serde(default)]
    pub hv_eps: Option<f64>,
    #[serde(default)]
    pub hv_patience: Option<u32>,
    #[serde(default)]
    pub compute_budget_s: Option<f64>,
    #[serde(default)]
    pub wall_budget_s: Option<f64>,
}

impl Default for StopConfig {
    fn default() -> Self {
        Self {
            max_rounds: None,
            max_evals: None,
            hv_eps: None,
            hv_patience: None,
            compute_budget_s: None,
            wall_budget_s: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionConfig {
    #[serde(default = "default_l_init")]
    pub l_init: f64,
    #[serde(default = "default_l_max")]
    pub l_max: f64,
    #[serde(default = "default_l_min")]
    pub l_min: f64,
    #[serde(default = "default_tau_succ")]
    pub tau_succ: u32,
    #[serde(default = "default_tau_fail")]
    pub tau_fail: u32,
    #[serde(default)]
    pub min_trials_to_discard: Option<u32>,
    #[serde(default = "default_true")]
    pub last_chance: bool,
    #[serde(default = "default_hv_success_eps")]
    pub hv_success_eps: f64,
    #[serde(default = "default_eta")]
    pub fps_eta: f64,
}

fn default_l_init() -> f64 {
    0.8
}
fn default_l_max() -> f64 {
    1.0
}
fn default_l_min() -> f64 {
    0.08
}
fn default_tau_succ() -> u32 {
    1
}
fn default_tau_fail() -> u32 {
    2
}
fn default_true() -> bool {
    true
}
fn default_hv_success_eps() -> f64 {
    0.0
}
fn default_eta() -> f64 {
    0.5
}

impl Default for RegionConfig {
    fn default() -> Self {
        Self {
            l_init: default_l_init(),
            l_max: default_l_max(),
            l_min: default_l_min(),
            tau_succ: default_tau_succ(),
            tau_fail: default_tau_fail(),
            min_trials_to_discard: None,
            last_chance: true,
            hv_success_eps: default_hv_success_eps(),
            fps_eta: default_eta(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeConfig {
    #[serde(default = "default_true")]
    pub freeze_tr_on_incomplete: bool,
}

impl Default for MergeConfig {
    fn default() -> Self {
        Self {
            freeze_tr_on_incomplete: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DatasetConfig {
    #[serde(default)]
    pub data_repo_sha: Option<String>,
    #[serde(default)]
    pub content_sha256: Option<String>,
    #[serde(default)]
    pub rel_path: Option<String>,
    #[serde(default)]
    pub dataset_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    #[serde(default)]
    pub scenario_slug: Option<String>,
    pub space_version: String,
    #[serde(default = "default_seed")]
    pub scenario_seed: u64,
    pub objectives: Vec<Objective>,
    #[serde(default)]
    pub pareto: ParetoConfig,
    pub space: SpaceConfig,
    #[serde(default)]
    pub eval: EvalConfig,
    #[serde(default)]
    pub eval_timing: EvalTiming,
    #[serde(default = "default_max_regions")]
    pub max_regions: u32,
    #[serde(default)]
    pub trials_per_shard: Option<u32>,
    #[serde(default = "default_explore")]
    pub explore_fraction: f64,
    #[serde(default = "default_refine")]
    pub refine_fraction: f64,
    #[serde(default = "default_wide")]
    pub wide_fraction: f64,
    #[serde(default)]
    pub score: ScoreWeights,
    #[serde(default)]
    pub stop: StopConfig,
    #[serde(default)]
    pub region: RegionConfig,
    #[serde(default)]
    pub merge: MergeConfig,
    #[serde(default)]
    pub dataset: DatasetConfig,
    #[serde(default = "default_resamples")]
    pub max_proposal_resamples: u32,
    #[serde(default)]
    pub repeat_aggregation: RepeatAggregation,
    #[serde(default)]
    pub fill_regions: bool,
    #[serde(default = "default_sampler")]
    pub sampler: String,
}

fn default_seed() -> u64 {
    1
}
fn default_max_regions() -> u32 {
    2
}
fn default_explore() -> f64 {
    0.25
}
fn default_refine() -> f64 {
    0.65
}
fn default_wide() -> f64 {
    0.35
}
fn default_resamples() -> u32 {
    32
}
fn default_sampler() -> String {
    "lhs".into()
}

impl Scenario {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("Szenario lesen: {}", path.display()))?;
        let mut scenario: Scenario = serde_json::from_str(&text)
            .with_context(|| format!("Szenario parsen: {}", path.display()))?;
        if scenario.scenario_slug.is_none() {
            scenario.scenario_slug = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
        }
        scenario.apply_timing_trials();
        Ok(scenario)
    }

    pub fn slug(&self) -> &str {
        self.scenario_slug.as_deref().unwrap_or("scenario")
    }

    pub fn trials_per_shard(&self) -> u32 {
        self.trials_per_shard
            .or(self.eval_timing.trials_per_shard)
            .unwrap_or(15)
    }

    fn apply_timing_trials(&mut self) {
        if self.trials_per_shard.is_none() {
            self.trials_per_shard = self.eval_timing.trials_per_shard;
        }
    }

    pub fn dataset_fingerprint(&self, mock: bool) -> String {
        if mock {
            let mut fp = format!("mock:{}", self.slug());
            if let Some(id) = &self.dataset.dataset_id {
                fp.push(':');
                fp.push_str(id);
            }
            return fp;
        }
        let left = self
            .dataset
            .data_repo_sha
            .clone()
            .or_else(|| self.dataset.content_sha256.clone())
            .unwrap_or_else(|| "unknown".into());
        let path = self
            .dataset
            .rel_path
            .clone()
            .unwrap_or_else(|| "dataset".into());
        let path = path.replace('\\', "/");
        match &self.dataset.dataset_id {
            Some(id) => format!("{left}:{path}:{id}"),
            None => format!("{left}:{path}"),
        }
    }

    pub fn eval_identity(&self) -> String {
        let mut parts: Vec<String> = self
            .eval
            .identity
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        if let Some(n) = self.eval.n_repeats {
            parts.push(format!("n_repeats={n}"));
        }
        parts.sort();
        parts.join(";")
    }

    pub fn min_trials_to_discard(&self) -> u32 {
        self.region
            .min_trials_to_discard
            .unwrap_or_else(|| self.trials_per_shard())
    }
}

#[derive(Debug, Default)]
pub struct ValidationReport {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl ValidationReport {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

pub fn validate_scenario(scenario: &Scenario) -> ValidationReport {
    let mut report = ValidationReport::default();

    if scenario.objectives.len() != 2 {
        report.errors.push(format!(
            "genau zwei objectives erwartet, gefunden {}",
            scenario.objectives.len()
        ));
    } else if scenario.objectives[0].name == scenario.objectives[1].name {
        report
            .errors
            .push("objectives müssen verschiedene Namen haben".into());
    }

    if scenario.space.specs.is_empty() {
        report.errors.push("space.specs ist leer".into());
    }

    let mut names = std::collections::BTreeSet::new();
    let mut n_search = 0usize;
    for spec in &scenario.space.specs {
        if !names.insert(spec.name.clone()) {
            report
                .errors
                .push(format!("doppelter Parametername {}", spec.name));
        }
        if spec.role == Role::Search {
            n_search += 1;
        }
        if let Err(e) = crate::space::validate_spec(spec) {
            report.errors.push(e);
        }
        if let Some(base) = spec.log_base {
            if base != 2 && base != 10 {
                report.errors.push(format!(
                    "{}: log_base muss 2 oder 10 sein",
                    spec.name
                ));
            }
        }
    }
    if n_search == 0 {
        report
            .errors
            .push("mindestens ein search-Parameter erforderlich".into());
    }

    if scenario.pareto.epsilon.iter().any(|e| *e < 0.0) {
        report
            .errors
            .push("pareto.epsilon muss ≥ 0 sein".into());
    }
    if scenario.pareto.hv_scale == HvScale::FixedAfterRound
        && scenario.pareto.hv_scale_fixed_after_round.is_none()
    {
        report.errors.push(
            "hv_scale=fixed_after_round braucht hv_scale_fixed_after_round".into(),
        );
    }

    if scenario.eval.csv_columns.is_none() {
        report
            .warnings
            .push("eval.csv_columns fehlt; Shard prüft Spalten erst beim ersten Trial".into());
    } else if let Some(cols) = &scenario.eval.csv_columns {
        for obj in &scenario.objectives {
            if !cols.iter().any(|c| c == &obj.name) {
                report.errors.push(format!(
                    "Objective {} fehlt in eval.csv_columns",
                    obj.name
                ));
            }
        }
    }

    if scenario.eval.repeat_rows.is_none() {
        report.warnings.push(
            "eval.repeat_rows fehlt; Fallback auf Zeilen-Heuristik".into(),
        );
    }

    match scenario.repeat_aggregation.source {
        AggSource::Eval => {
            if scenario.repeat_aggregation.repeat_agg != "identity"
                && scenario.repeat_aggregation.repeat_agg != "eval"
            {
                report.errors.push(
                    "source=eval und Pareo-Aggregator ungleich identity: Doppelaggregation verboten"
                        .into(),
                );
            }
            if scenario
                .objectives
                .iter()
                .any(|o| o.sense == Sense::Min)
            {
                report.warnings.push(
                    "source=eval und mindestens ein Objective sense:min — Eval-Richtung liegt außerhalb von Pareo"
                        .into(),
                );
            }
        }
        AggSource::Pareo => {
            if scenario.eval.repeat_rows == Some(RepeatRows::Aggregated) {
                report.warnings.push(
                    "source=pareo, aber eval.repeat_rows=aggregated".into(),
                );
            }
        }
    }

    if scenario.repeat_aggregation.source != AggSource::Eval
        && scenario.pareto.epsilon == [0.0, 0.0]
    {
        report.warnings.push(
            "Aggregation aktiv und pareto.epsilon=[0,0]; Produktion: ε kalibrieren oder strict bewusst"
                .into(),
        );
    }

    for arg in &scenario.eval.args {
        for forbidden in &scenario.eval.forbidden_args {
            if arg == forbidden || arg.contains(forbidden) {
                report.errors.push(format!(
                    "verbotenes Eval-Arg in Szenario: {arg} (Token {forbidden})"
                ));
            }
        }
    }

    let timing = &scenario.eval_timing;
    let timeout = timing.resolved_trial_timeout_s();
    if timeout.is_none()
        && timing.trial_elapsed_upper_s.is_none()
        && timing.profile == TimingProfile::Custom
    {
        report.errors.push(
            "trial_timeout_s fehlt und weder trial_elapsed_upper_s noch Profil gesetzt".into(),
        );
    }
    if let Some(t) = timeout {
        if t > timing.shard_wall_budget_s {
            report.errors.push(format!(
                "trial_timeout_s ({t}) > shard_wall_budget_s ({})",
                timing.shard_wall_budget_s
            ));
        }
        if timing.runner_class == RunnerClass::Hosted {
            let cap = timing.shard_wall_budget_s + timing.job_overhead_s + t;
            if cap >= 6.0 * 3600.0 {
                report.errors.push(format!(
                    "hosted-Kappe gerissen: shard_wall_budget_s + job_overhead_s + trial_timeout_s = {cap:.0}s ≥ 6h"
                ));
            }
        }
    }

    let t_est = timing
        .trial_elapsed_upper_s
        .unwrap_or(timing.expected_trial_elapsed_s);
    let n_trials = scenario.trials_per_shard() as f64;
    if n_trials * t_est > timing.shard_wall_budget_s {
        report.warnings.push(format!(
            "trials_per_shard × trial_elapsed ≈ {:.0}s > shard_wall_budget_s {:.0}s",
            n_trials * t_est,
            timing.shard_wall_budget_s
        ));
    }

    if scenario
        .objectives
        .iter()
        .any(|o| o.name == "elapsed_s")
        && scenario.stop.compute_budget_s.is_some()
    {
        report.warnings.push(
            "Objective elapsed_s und compute_budget_s gesetzt — Budget korreliert mit einem Ziel"
                .into(),
        );
    }

    if (scenario.refine_fraction + scenario.wide_fraction - 1.0).abs() > 1e-6 {
        report
            .errors
            .push("refine_fraction + wide_fraction muss 1 ergeben".into());
    }

    if scenario.space_version.is_empty() {
        report.errors.push("space_version fehlt".into());
    }

    report
}

pub fn require_valid(scenario: &Scenario) -> Result<ValidationReport> {
    let report = validate_scenario(scenario);
    if !report.ok() {
        bail!("validate-space fehlgeschlagen:\n- {}", report.errors.join("\n- "));
    }
    Ok(report)
}
