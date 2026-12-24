use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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
pub struct EpsilonAuto {
    /// ε_i = factor × sample std of archive objective i.
    #[serde(default = "default_epsilon_auto_factor")]
    pub factor: f64,
    /// Require at least this many finite `ok` archive trials.
    #[serde(default = "default_epsilon_auto_min_trials")]
    pub min_trials: u32,
    /// Optional cap per objective in raw objective units.
    #[serde(default)]
    pub max: Option<[f64; 2]>,
}

fn default_epsilon_auto_factor() -> f64 {
    0.25
}
fn default_epsilon_auto_min_trials() -> u32 {
    5
}

impl Default for EpsilonAuto {
    fn default() -> Self {
        Self {
            factor: default_epsilon_auto_factor(),
            min_trials: default_epsilon_auto_min_trials(),
            max: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParetoConfig {
    #[serde(default = "default_epsilon")]
    pub epsilon: [f64; 2],
    /// Optional G17: calibrate ε from archive objective variance per merge.
    /// Manual `epsilon` is used until `min_trials` is reached.
    #[serde(default)]
    pub epsilon_auto: Option<EpsilonAuto>,
    #[serde(default)]
    pub hv_scale: HvScale,
    #[serde(default)]
    pub hv_scale_fixed_after_round: Option<u32>,
    #[serde(default)]
    pub hv_ref: Option<[f64; 2]>,
    #[serde(default = "default_epsilon_floor")]
    pub epsilon_floor: f64,
    #[serde(default = "default_scale_delta_warn")]
    pub scale_delta_warn: f64,
}

fn default_scale_delta_warn() -> f64 {
    0.1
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
            epsilon_auto: None,
            hv_scale: HvScale::Running,
            hv_scale_fixed_after_round: None,
            hv_ref: None,
            epsilon_floor: default_epsilon_floor(),
            scale_delta_warn: default_scale_delta_warn(),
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
pub struct EvalInvocation {
    /// Eval-side mode. Production contract is `single_shot` (G26).
    #[serde(default = "default_invocation_mode")]
    pub mode: String,
    /// Number of eval subprocess calls per Pareo trial; must be 1.
    #[serde(default = "default_invocation_calls")]
    pub calls_per_trial: u32,
    /// Additional forbidden argv tokens merged with `eval.forbidden_args`.
    #[serde(default)]
    pub forbidden_args: Vec<String>,
}

fn default_invocation_mode() -> String {
    "single_shot".into()
}
fn default_invocation_calls() -> u32 {
    1
}

impl Default for EvalInvocation {
    fn default() -> Self {
        Self {
            mode: default_invocation_mode(),
            calls_per_trial: default_invocation_calls(),
            forbidden_args: Vec::new(),
        }
    }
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
    #[serde(default = "default_forbidden_args")]
    pub forbidden_args: Vec<String>,
    #[serde(default)]
    pub invocation: Option<EvalInvocation>,
}

fn default_csv() -> String {
    "summary.csv".into()
}

fn default_forbidden_args() -> Vec<String> {
    vec!["--search".into(), "tpe".into(), "--search-mode".into()]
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
            forbidden_args: default_forbidden_args(),
            invocation: None,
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
    #[serde(default = "default_sampler_threshold")]
    pub sampler_threshold: u32,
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
fn default_sampler_threshold() -> u32 {
    32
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
        if scenario.dataset.data_repo_sha.is_none() && scenario.dataset.content_sha256.is_none() {
            if let Some(hash) = local_dataset_sha256(&scenario, path) {
                scenario.dataset.content_sha256 = Some(hash);
            }
        }
        Ok(scenario)
    }

    pub fn slug(&self) -> &str {
        self.scenario_slug.as_deref().unwrap_or("scenario")
    }

    pub fn trials_per_shard(&self) -> u32 {
        self.trials_per_shard_with_p95(None)
    }

    /// Resolves `trials_per_shard`, including `trials_per_shard_mode=auto`.
    /// `archive_p95` is only used when the caller enables it for this round.
    pub fn trials_per_shard_with_p95(&self, archive_p95: Option<f64>) -> u32 {
        if self.eval_timing.trials_per_shard_mode == TrialsMode::Auto {
            let t_eff = self.effective_trial_elapsed_s(archive_p95);
            let n = (self.eval_timing.auto_trials_safety * self.eval_timing.shard_wall_budget_s
                / t_eff)
                .floor();
            if n.is_finite() {
                return (n.max(1.0)) as u32;
            }
            return 1;
        }
        self.trials_per_shard
            .or(self.eval_timing.trials_per_shard)
            .unwrap_or(15)
    }

    pub fn effective_trial_elapsed_s(&self, archive_p95: Option<f64>) -> f64 {
        archive_p95
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| self.eval_timing.expected_trial_elapsed_s.max(1e-9))
    }

    pub fn archive_p95_eligible(&self, round_index: u32) -> bool {
        self.eval_timing.use_archive_p95_after_round > 0
            && round_index >= self.eval_timing.use_archive_p95_after_round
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
        let mut parts: BTreeMap<String, String> = self.eval.identity.clone();
        if let Some(n) = self.eval.n_repeats {
            // A scenario-declared n_repeats entry must not be duplicated.
            parts.insert("n_repeats".into(), n.to_string());
        }
        parts
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn min_trials_to_discard(&self) -> u32 {
        self.min_trials_to_discard_with_p95(None)
    }

    pub fn min_trials_to_discard_with_p95(&self, archive_p95: Option<f64>) -> u32 {
        self.region
            .min_trials_to_discard
            .unwrap_or_else(|| self.trials_per_shard_with_p95(archive_p95))
    }
}

fn local_dataset_sha256(scenario: &Scenario, scenario_path: &Path) -> Option<String> {
    let rel = scenario.dataset.rel_path.as_ref()?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut data_dir: Option<PathBuf> = None;
    let args = &scenario.eval.args;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" && i + 1 < args.len() {
            data_dir = Some(PathBuf::from(&args[i + 1]));
            break;
        }
        if let Some(rest) = args[i].strip_prefix("--data-dir=") {
            data_dir = Some(PathBuf::from(rest));
            break;
        }
        i += 1;
    }
    if let Some(d) = data_dir {
        candidates.push(d.join(rel));
    }
    candidates.push(PathBuf::from(rel));
    if let Some(parent) = scenario_path.parent() {
        candidates.push(parent.join(rel));
    }
    let path = candidates.into_iter().find(|p| p.is_file())?;
    let bytes = fs::read(&path).ok()?;
    let digest = Sha256::digest(&bytes);
    Some(format!("{:x}", digest))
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
                report
                    .errors
                    .push(format!("{}: log_base muss 2 oder 10 sein", spec.name));
            }
        }
    }
    if n_search == 0 {
        report
            .errors
            .push("mindestens ein search-Parameter erforderlich".into());
    }

    if scenario.pareto.epsilon.iter().any(|e| *e < 0.0) {
        report.errors.push("pareto.epsilon muss ≥ 0 sein".into());
    }
    if let Some(auto) = &scenario.pareto.epsilon_auto {
        if !auto.factor.is_finite() || auto.factor <= 0.0 {
            report
                .errors
                .push("pareto.epsilon_auto.factor muss > 0 und endlich sein".into());
        }
        if auto.min_trials < 2 {
            report
                .errors
                .push("pareto.epsilon_auto.min_trials muss ≥ 2 sein".into());
        }
        if let Some(max) = auto.max {
            if max.iter().any(|m| !m.is_finite() || *m < 0.0) {
                report
                    .errors
                    .push("pareto.epsilon_auto.max muss ≥ 0 und endlich sein".into());
            }
        }
    }
    if !scenario.pareto.scale_delta_warn.is_finite() || scenario.pareto.scale_delta_warn < 0.0 {
        report
            .errors
            .push("pareto.scale_delta_warn muss ≥ 0 sein".into());
    }
    if scenario.pareto.hv_scale == HvScale::FixedAfterRound
        && scenario.pareto.hv_scale_fixed_after_round.is_none()
    {
        report
            .errors
            .push("hv_scale=fixed_after_round braucht hv_scale_fixed_after_round".into());
    }

    if scenario.eval.csv_columns.is_none() {
        report
            .warnings
            .push("eval.csv_columns fehlt; Shard prüft Spalten erst beim ersten Trial".into());
    } else if let Some(cols) = &scenario.eval.csv_columns {
        for obj in &scenario.objectives {
            if !cols.iter().any(|c| c == &obj.name) {
                report
                    .errors
                    .push(format!("Objective {} fehlt in eval.csv_columns", obj.name));
            }
        }
    }

    if scenario.eval.repeat_rows.is_none() {
        report
            .warnings
            .push("eval.repeat_rows fehlt; Fallback auf Zeilen-Heuristik".into());
    }

    if !crate::agg::is_known_aggregator(&scenario.repeat_aggregation.repeat_agg) {
        report.errors.push(format!(
            "unbekannter Aggregator {}",
            scenario.repeat_aggregation.repeat_agg
        ));
    }
    for (name, agg) in &scenario.repeat_aggregation.per_objective {
        if !crate::agg::is_known_aggregator(&agg.repeat_agg) {
            report.errors.push(format!(
                "unbekannter Aggregator {} für Objective {name}",
                agg.repeat_agg
            ));
        }
        if scenario.repeat_aggregation.source == AggSource::Eval
            && agg.repeat_agg != "identity"
            && agg.repeat_agg != "eval"
        {
            report.errors.push(format!(
                "source=eval und Pareo-Aggregator ungleich identity für {name}: Doppelaggregation verboten"
            ));
        }
        if !scenario.objectives.iter().any(|o| &o.name == name) {
            report.warnings.push(format!(
                "repeat_aggregation.per_objective enthält unbekanntes Objective {name}"
            ));
        }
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
            if scenario.objectives.iter().any(|o| o.sense == Sense::Min) {
                report.warnings.push(
                    "source=eval und mindestens ein Objective sense:min — Eval-Richtung liegt außerhalb von Pareo"
                        .into(),
                );
            }
        }
        AggSource::Pareo => {
            if scenario.eval.repeat_rows == Some(RepeatRows::Aggregated) {
                report
                    .warnings
                    .push("source=pareo, aber eval.repeat_rows=aggregated".into());
            }
        }
    }

    let agg_active = match scenario.repeat_aggregation.source {
        AggSource::Eval => false,
        AggSource::Pareo => {
            scenario.repeat_aggregation.repeat_agg != "identity"
                || scenario
                    .repeat_aggregation
                    .per_objective
                    .values()
                    .any(|a| a.repeat_agg != "identity")
        }
    };
    if agg_active && scenario.pareto.epsilon == [0.0, 0.0] && scenario.pareto.epsilon_auto.is_none()
    {
        report.warnings.push(
            "Aggregation aktiv und pareto.epsilon=[0,0]; Produktion: ε kalibrieren oder strict bewusst"
                .into(),
        );
    }

    let mut forbidden_args = scenario.eval.forbidden_args.clone();
    match &scenario.eval.invocation {
        None => report.warnings.push(
            "eval.invocation fehlt; Default mode=single_shot, calls_per_trial=1 angenommen".into(),
        ),
        Some(inv) => {
            if inv.mode.to_ascii_lowercase() != "single_shot" {
                report.errors.push(format!(
                    "eval.invocation.mode={} — Pareo erwartet single_shot (keine Eval-eigene Suche über den Pareo-Suchraum)",
                    inv.mode
                ));
            }
            if inv.calls_per_trial != 1 {
                report.errors.push(format!(
                    "eval.invocation.calls_per_trial={} muss 1 sein (ein Trial = ein Eval-Aufruf)",
                    inv.calls_per_trial
                ));
            }
            forbidden_args.extend(inv.forbidden_args.iter().cloned());
        }
    }
    for arg in &scenario.eval.args {
        for forbidden in &forbidden_args {
            if forbidden.is_empty() {
                continue;
            }
            if arg == forbidden || arg.contains(forbidden) {
                report.errors.push(format!(
                    "verbotenes Eval-Arg in Szenario: {arg} (Token {forbidden})"
                ));
            }
        }
    }

    let timing = &scenario.eval_timing;
    if !timing.shard_wall_budget_s.is_finite() || timing.shard_wall_budget_s <= 0.0 {
        report
            .errors
            .push("eval_timing.shard_wall_budget_s muss > 0 sein".into());
    }
    if !timing.expected_trial_elapsed_s.is_finite() || timing.expected_trial_elapsed_s <= 0.0 {
        report
            .errors
            .push("eval_timing.expected_trial_elapsed_s muss > 0 sein".into());
    }
    if !timing.auto_trials_safety.is_finite() || timing.auto_trials_safety <= 0.0 {
        report
            .errors
            .push("eval_timing.auto_trials_safety muss > 0 sein".into());
    }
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

    if scenario.objectives.iter().any(|o| o.name == "elapsed_s")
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

    match crate::sampler::SamplerRequest::parse(&scenario.sampler) {
        None => report.errors.push(format!(
            "unbekannter sampler {} (erlaubt: lhs, sobol, nsga2, auto)",
            scenario.sampler
        )),
        Some(req) => {
            let n = scenario.trials_per_shard();
            let alg = req.resolve(n, scenario.sampler_threshold);
            if req == crate::sampler::SamplerRequest::Nsga2
                && alg != crate::sampler::SamplerAlgorithm::Nsga2
            {
                report.warnings.push(format!(
                    "sampler=nsga2 braucht >=4 Trials/Shard (aktuell {n}); Fallback sobol"
                ));
            }
        }
    }

    report
}

pub fn require_valid(scenario: &Scenario) -> Result<ValidationReport> {
    let report = validate_scenario(scenario);
    if !report.ok() {
        bail!(
            "validate-space fehlgeschlagen:\n- {}",
            report.errors.join("\n- ")
        );
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_trials_uses_expected_and_archive_p95() {
        let mut sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval_timing": {
                "expected_trial_elapsed_s": 2.0,
                "shard_wall_budget_s": 20.0,
                "trials_per_shard_mode": "auto",
                "auto_trials_safety": 0.5,
                "use_archive_p95_after_round": 1
            }
        }"#,
        )
        .unwrap();
        assert_eq!(sc.trials_per_shard_with_p95(None), 5);
        assert_eq!(sc.trials_per_shard_with_p95(Some(4.0)), 2);
        assert!(!sc.archive_p95_eligible(0));
        assert!(sc.archive_p95_eligible(1));
        // Fixed mode ignores auto settings.
        sc.eval_timing.trials_per_shard_mode = TrialsMode::Fixed;
        sc.eval_timing.trials_per_shard = Some(7);
        sc.trials_per_shard = None;
        assert_eq!(sc.trials_per_shard_with_p95(Some(4.0)), 7);
    }

    #[test]
    fn eval_identity_does_not_duplicate_n_repeats() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval": {
                "n_repeats": 5,
                "identity": {"file":"d.arff","n_repeats":"5"}
            }
        }"#,
        )
        .unwrap();
        let id = sc.eval_identity();
        assert_eq!(id.matches("n_repeats=").count(), 1);
        assert!(id.contains("n_repeats=5"));
    }

    #[test]
    fn local_content_hash_fills_missing_dataset_sha() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        fs::create_dir_all(data.join("sub")).unwrap();
        fs::write(data.join("sub/d.arff"), b"dataset-bytes").unwrap();
        let scenario_path = tmp.path().join("s.json");
        let json = format!(
            r#"{{
            "space_version": "1",
            "objectives": [{{"name":"f1","sense":"min"}},{{"name":"f2","sense":"min"}}],
            "space": {{"specs": [
                {{"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}}
            ]}},
            "eval": {{ "args": ["--data-dir", "{}"] }},
            "dataset": {{ "rel_path": "sub/d.arff" }}
        }}"#,
            data.display()
        );
        fs::write(&scenario_path, json).unwrap();
        let sc = Scenario::load(&scenario_path).unwrap();
        let fp = sc.dataset_fingerprint(false);
        assert!(!fp.starts_with("unknown:"), "fingerprint was {fp}");
        assert_eq!(fp.split(':').next().unwrap().len(), 64);
    }

    #[test]
    fn validate_rejects_unknown_aggregator() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "repeat_aggregation": {"source":"pareo","repeat_agg":"bogus"}
        }"#,
        )
        .unwrap();
        let report = validate_scenario(&sc);
        assert!(report
            .errors
            .iter()
            .any(|e| e.contains("unbekannter Aggregator")));
    }

    #[test]
    fn validate_rejects_per_objective_aggregation_with_eval_source() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "repeat_aggregation": {
                "source":"eval",
                "repeat_agg":"identity",
                "per_objective": {"f1": {"repeat_agg":"median"}}
            }
        }"#,
        )
        .unwrap();
        let report = validate_scenario(&sc);
        assert!(report
            .errors
            .iter()
            .any(|e| e.contains("Doppelaggregation verboten") && e.contains("f1")));
    }

    #[test]
    fn validate_auto_trials_budget_and_safety() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval_timing": {
                "expected_trial_elapsed_s": 1.0,
                "shard_wall_budget_s": 100.0,
                "trials_per_shard_mode": "auto",
                "auto_trials_safety": 0.5
            }
        }"#,
        )
        .unwrap();
        let report = validate_scenario(&sc);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(sc.trials_per_shard(), 50);
    }
}
