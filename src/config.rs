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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MockModel {
    Zdt1,
    Multimodal,
    Zdt3,
    ListBasin,
    Zdt1Nuisance,
}

impl Default for MockModel {
    fn default() -> Self {
        Self::Zdt1
    }
}

impl MockModel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Zdt1 => "zdt1",
            Self::Multimodal => "multimodal",
            Self::Zdt3 => "zdt3",
            Self::ListBasin => "list_basin",
            Self::Zdt1Nuisance => "zdt1_nuisance",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalConfig {
    #[serde(default)]
    pub binary: Option<String>,
    /// Analytic objective model used only with `--mock-eval` / `MOCK_EVAL=1`.
    #[serde(default)]
    pub mock_model: MockModel,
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
    /// First model seed when `repeat_aggregation.source = "pareo"`.
    #[serde(default)]
    pub seed_base: u64,
    #[serde(default)]
    pub identity: BTreeMap<String, String>,
}

fn default_csv() -> String {
    "summary.csv".into()
}

impl Default for EvalConfig {
    fn default() -> Self {
        Self {
            binary: None,
            mock_model: MockModel::Zdt1,
            args: Vec::new(),
            csv: default_csv(),
            csv_columns: None,
            repeat_rows: Some(RepeatRows::Aggregated),
            n_repeats: None,
            seed_base: 0,
            identity: BTreeMap::new(),
        }
    }
}

impl RepeatAggregation {
    /// Effective aggregator and parameter for one objective name.
    pub fn effective(&self, objective: &str) -> (&str, f64) {
        self.per_objective
            .get(objective)
            .map(|o| (o.repeat_agg.as_str(), o.repeat_agg_param))
            .unwrap_or((self.repeat_agg.as_str(), self.repeat_agg_param))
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
    /// Harte Workflow-Grenze des Shard-Jobs; muss `shard_wall_budget_s +
    /// job_overhead_s + trial_timeout_s` übersteigen. Default 6 h = hosted-Kappe;
    /// `pareo-round.yml` setzt `timeout-minutes` aus dem Szenario abgeleitet.
    #[serde(default = "default_shard_job_timeout")]
    pub shard_job_timeout_s: f64,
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
pub const HOSTED_JOB_CAP_S: f64 = 6.0 * 3600.0;
pub const MAX_WORKFLOW_JOB_TIMEOUT_S: f64 = 5.0 * 24.0 * 3600.0;
pub fn default_shard_job_timeout() -> f64 {
    HOSTED_JOB_CAP_S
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
            shard_job_timeout_s: default_shard_job_timeout(),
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
    /// Optional anisotropic trust-box edges `L_i`. Implementation default stays off
    /// until the bench gate decides otherwise.
    #[serde(default)]
    pub anisotropic: bool,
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
            anisotropic: false,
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
            // Default-ZDT1 bleibt `mock:{slug}`, damit bestehende Mock-Archive gültig bleiben.
            let mut fp = match self.eval.mock_model {
                MockModel::Zdt1 => format!("mock:{}", self.slug()),
                other => format!("mock:{}:{}", self.slug(), other.as_str()),
            };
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

    pub fn uses_pareo_seeds(&self) -> bool {
        self.repeat_aggregation.source == AggSource::Pareo
    }

    /// Common model-seed block for v2 (`source=pareo`); legacy mode does not use it.
    pub fn eval_seed_block(&self) -> Vec<u64> {
        let k = self.eval.n_repeats.unwrap_or(1) as usize;
        (0..k)
            .map(|i| self.eval.seed_base.wrapping_add(i as u64))
            .collect()
    }

    pub fn eval_identity(&self) -> String {
        let mut parts: BTreeMap<String, String> = self.eval.identity.clone();
        if self.repeat_aggregation.source == AggSource::Pareo {
            let k = self.eval.n_repeats.unwrap_or(1);
            // Explicit v2 seed/aggregation signature; legacy source=eval hashes stay unchanged.
            parts.insert("n_repeats".into(), k.to_string());
            parts.insert("seed_mode".into(), "pareo".into());
            parts.insert("seed_base".into(), self.eval.seed_base.to_string());
            parts.insert("seed_schedule".into(), "common".into());
            for obj in &self.objectives {
                let (agg, param) = self.repeat_aggregation.effective(&obj.name);
                parts.insert(format!("pareo_agg_{}", obj.name), format!("{agg}:{param}"));
            }
        } else if let Some(n) = self.eval.n_repeats {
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

fn eval_data_dir(scenario: &Scenario) -> Option<PathBuf> {
    let args = &scenario.eval.args;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data-dir" && i + 1 < args.len() {
            return Some(PathBuf::from(&args[i + 1]));
        }
        if let Some(rest) = args[i].strip_prefix("--data-dir=") {
            return Some(PathBuf::from(rest));
        }
        i += 1;
    }
    None
}

pub fn resolve_dataset_file(scenario: &Scenario, scenario_path: &Path) -> Option<PathBuf> {
    let rel = scenario.dataset.rel_path.as_ref()?;
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(d) = eval_data_dir(scenario) {
        candidates.push(d.join(rel));
    }
    candidates.push(PathBuf::from(rel));
    if let Some(parent) = scenario_path.parent() {
        candidates.push(parent.join(rel));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn require_dataset_file(scenario: &Scenario, scenario_path: &Path) -> Result<()> {
    let Some(rel) = scenario
        .dataset
        .rel_path
        .as_deref()
        .filter(|rel| !rel.is_empty())
    else {
        return Ok(());
    };
    if resolve_dataset_file(scenario, scenario_path).is_some() {
        return Ok(());
    }
    let data_dir = eval_data_dir(scenario)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| ".".into());
    bail!("Dataset-Datei fehlt: {data_dir}/{rel}")
}

fn local_dataset_sha256(scenario: &Scenario, scenario_path: &Path) -> Option<String> {
    let path = resolve_dataset_file(scenario, scenario_path)?;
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
    let check_agg_param = |agg: &str, param: f64, label: &str, errors: &mut Vec<String>| {
        if !crate::agg::is_known_aggregator(agg) {
            return;
        }
        if !param.is_finite() || param < 0.0 {
            errors.push(format!(
                "Aggregator-Parameter für {label} ({agg}) muss endlich und ≥ 0 sein"
            ));
        }
        if agg == "cvar" && (!param.is_finite() || param <= 0.0 || param > 1.0) {
            errors.push(format!("cvar-Parameter für {label} muss in (0, 1] liegen"));
        }
    };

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
        report.warnings.extend(crate::space::grid_warnings(spec));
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

    if scenario
        .pareto
        .epsilon
        .iter()
        .any(|e| !e.is_finite() || *e < 0.0)
    {
        report
            .errors
            .push("pareto.epsilon muss ≥ 0 und endlich sein".into());
    }
    if !scenario.pareto.epsilon_floor.is_finite() || scenario.pareto.epsilon_floor <= 0.0 {
        report
            .errors
            .push("pareto.epsilon_floor muss > 0 und endlich sein".into());
    }
    if let Some(href) = scenario.pareto.hv_ref {
        if href.iter().any(|v| !v.is_finite()) {
            report.errors.push("pareto.hv_ref muss endlich sein".into());
        }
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

    if scenario.eval.n_repeats.is_some_and(|n| n == 0) {
        report.errors.push("eval.n_repeats muss ≥ 1 sein".into());
    }

    let mut allowed_placeholders: std::collections::BTreeSet<String> = scenario
        .space
        .specs
        .iter()
        .map(|s| s.name.clone())
        .collect();
    allowed_placeholders.insert("out_dir".into());
    allowed_placeholders.insert("seed".into());
    for arg in &scenario.eval.args {
        let mut rest = arg.as_str();
        while let Some(start) = rest.find('{') {
            if rest[..start].contains('}') {
                report.errors.push(format!(
                    "eval.args enthält eine unpassende '}}'-Klammer: {arg}"
                ));
                break;
            }
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                report.errors.push(format!(
                    "eval.args enthält einen unvollständigen Platzhalter: {arg}"
                ));
                break;
            };
            let token = &after[..end];
            if token.is_empty() || token.contains('{') || token.contains('}') {
                report.errors.push(format!(
                    "eval.args enthält einen ungültigen Platzhalter {{{token}}}: {arg}"
                ));
            } else if !allowed_placeholders.contains(token) {
                report.errors.push(format!(
                    "eval.args enthält unbekannten Platzhalter {{{token}}} (erlaubt: {})",
                    allowed_placeholders
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            rest = &after[end + 1..];
        }
        if rest.contains('}') {
            report.errors.push(format!(
                "eval.args enthält eine unpassende '}}'-Klammer: {arg}"
            ));
        }
    }

    if scenario.eval.repeat_rows.is_none() && scenario.repeat_aggregation.source != AggSource::Pareo
    {
        report
            .warnings
            .push("eval.repeat_rows fehlt; Fallback auf Zeilen-Heuristik".into());
    }

    if scenario.eval.mock_model == MockModel::Multimodal {
        let n_search = scenario
            .space
            .specs
            .iter()
            .filter(|s| s.role == Role::Search)
            .count();
        if n_search < 3 {
            report.warnings.push(
                "eval.mock_model=multimodal erwartet mindestens drei search-Parameter (x0..x2)"
                    .into(),
            );
        }
    }

    if scenario.eval.mock_model == MockModel::Zdt1Nuisance {
        let n_search = scenario
            .space
            .specs
            .iter()
            .filter(|s| s.role == Role::Search)
            .count();
        if n_search < 2 {
            report.warnings.push(
                "eval.mock_model=zdt1_nuisance erwartet mindestens zwei search-Parameter (x0,x1); weitere Dims sind irrelevant"
                    .into(),
            );
        }
    }

    if scenario.eval.mock_model == MockModel::ListBasin {
        let n_cont = scenario
            .space
            .specs
            .iter()
            .filter(|s| crate::space::is_continuous(s))
            .count();
        let has_list = scenario
            .space
            .specs
            .iter()
            .any(|s| s.role == Role::Search && s.mode == crate::config::SpecMode::List);
        if n_cont < 2 || !has_list {
            report.warnings.push(
                "eval.mock_model=list_basin erwartet zwei kontinuierliche search-Parameter und eine search-list"
                    .into(),
            );
        }
    }

    if !crate::agg::is_known_aggregator(&scenario.repeat_aggregation.repeat_agg) {
        report.errors.push(format!(
            "unbekannter Aggregator {}",
            scenario.repeat_aggregation.repeat_agg
        ));
    } else {
        check_agg_param(
            &scenario.repeat_aggregation.repeat_agg,
            scenario.repeat_aggregation.repeat_agg_param,
            "default",
            &mut report.errors,
        );
    }
    for (name, agg) in &scenario.repeat_aggregation.per_objective {
        if !crate::agg::is_known_aggregator(&agg.repeat_agg) {
            report.errors.push(format!(
                "unbekannter Aggregator {} für Objective {name}",
                agg.repeat_agg
            ));
        } else {
            check_agg_param(
                &agg.repeat_agg,
                agg.repeat_agg_param,
                name,
                &mut report.errors,
            );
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
            if scenario.eval.repeat_rows != Some(RepeatRows::PerSeed) {
                report.errors.push(
                    "source=pareo verlangt eval.repeat_rows=per_seed (ein Seed-Subprozess liefert eine Zeile)"
                        .into(),
                );
            }
            if !scenario.eval.args.iter().any(|a| a.contains("{seed}")) {
                report
                    .errors
                    .push("source=pareo verlangt {seed}-Platzhalter in eval.args".into());
            }
            let k = scenario.eval.n_repeats.unwrap_or(1);
            for obj in &scenario.objectives {
                let (agg, _) = scenario.repeat_aggregation.effective(&obj.name);
                if agg == "identity" || agg == "eval" {
                    if k > 1 {
                        report.errors.push(format!(
                            "source=pareo mit n_repeats={k}>1 und Aggregator {agg} für {} ist wirkungslos",
                            obj.name
                        ));
                    } else {
                        report.warnings.push(format!(
                            "source=pareo mit n_repeats=1 und Aggregator {agg} für {} (Passthrough)",
                            obj.name
                        ));
                    }
                }
                if obj.name == "elapsed_s" && agg != "mean" {
                    report.warnings.push(format!(
                        "Objective elapsed_s nutzt Aggregator {agg}; erwartet ist mean"
                    ));
                }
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

    let timing = &scenario.eval_timing;
    if !timing.shard_wall_budget_s.is_finite() || timing.shard_wall_budget_s <= 0.0 {
        report
            .errors
            .push("eval_timing.shard_wall_budget_s muss > 0 sein".into());
    }
    let job_timeout_valid =
        timing.shard_job_timeout_s.is_finite() && timing.shard_job_timeout_s > 0.0;
    if !job_timeout_valid {
        report
            .errors
            .push("eval_timing.shard_job_timeout_s muss > 0 sein".into());
    } else if timing.shard_job_timeout_s > MAX_WORKFLOW_JOB_TIMEOUT_S {
        report.errors.push(format!(
            "eval_timing.shard_job_timeout_s ({:.0}s) > GitHub-Actions-Limit 5 Tage ({:.0}s)",
            timing.shard_job_timeout_s, MAX_WORKFLOW_JOB_TIMEOUT_S
        ));
    }
    if timing.runner_class == RunnerClass::Hosted
        && job_timeout_valid
        && timing.shard_job_timeout_s > HOSTED_JOB_CAP_S
    {
        report.errors.push(format!(
            "hosted-Kappe: eval_timing.shard_job_timeout_s ({:.0}s) > 6h",
            timing.shard_job_timeout_s
        ));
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
        let cap = timing.shard_wall_budget_s + timing.job_overhead_s + t;
        if timing.runner_class == RunnerClass::Hosted && cap >= HOSTED_JOB_CAP_S {
            report.errors.push(format!(
                "hosted-Kappe gerissen: shard_wall_budget_s + job_overhead_s + trial_timeout_s = {cap:.0}s ≥ 6h"
            ));
        } else if job_timeout_valid && cap >= timing.shard_job_timeout_s {
            report.errors.push(format!(
                "Workflow-Job-Timeout gerissen: shard_wall_budget_s + job_overhead_s + trial_timeout_s = {cap:.0}s ≥ shard_job_timeout_s {:.0}s",
                timing.shard_job_timeout_s
            ));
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

    for (label, value) in [
        ("explore_fraction", scenario.explore_fraction),
        ("refine_fraction", scenario.refine_fraction),
        ("wide_fraction", scenario.wide_fraction),
    ] {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            report
                .errors
                .push(format!("{label} muss endlich und in [0, 1] liegen"));
        }
    }
    if (scenario.refine_fraction + scenario.wide_fraction - 1.0).abs() > 1e-6 {
        report
            .errors
            .push("refine_fraction + wide_fraction muss 1 ergeben".into());
    }

    if scenario.max_regions == 0 {
        report.errors.push("max_regions muss ≥ 1 sein".into());
    }
    if scenario.max_proposal_resamples == 0 {
        report
            .errors
            .push("max_proposal_resamples muss ≥ 1 sein".into());
    }
    if let Some(n) = scenario.trials_per_shard {
        if n == 0 {
            report.errors.push("trials_per_shard muss ≥ 1 sein".into());
        }
    }
    if let Some(n) = scenario.eval_timing.trials_per_shard {
        if n == 0 {
            report
                .errors
                .push("eval_timing.trials_per_shard muss ≥ 1 sein".into());
        }
    }
    if scenario.sampler_threshold == 0 {
        report.errors.push("sampler_threshold muss ≥ 1 sein".into());
    }

    let region = &scenario.region;
    for (label, value) in [
        ("region.l_init", region.l_init),
        ("region.l_min", region.l_min),
        ("region.l_max", region.l_max),
    ] {
        if !value.is_finite() || value <= 0.0 {
            report
                .errors
                .push(format!("{label} muss > 0 und endlich sein"));
        }
    }
    if region.l_min > region.l_init || region.l_init > region.l_max {
        report
            .errors
            .push("region muss l_min ≤ l_init ≤ l_max erfüllen".into());
    }
    if region.tau_succ == 0 {
        report.errors.push("region.tau_succ muss ≥ 1 sein".into());
    }
    if region.tau_fail == 0 {
        report.errors.push("region.tau_fail muss ≥ 1 sein".into());
    }
    if region.min_trials_to_discard == Some(0) {
        report
            .errors
            .push("region.min_trials_to_discard muss ≥ 1 sein".into());
    }
    if !region.hv_success_eps.is_finite() || region.hv_success_eps < 0.0 {
        report
            .errors
            .push("region.hv_success_eps muss ≥ 0 und endlich sein".into());
    }

    let score = &scenario.score;
    for (label, value) in [
        ("score.w_hv", score.w_hv),
        ("score.w_ucb", score.w_ucb),
        ("score.w_cover", score.w_cover),
    ] {
        if !value.is_finite() || value < 0.0 {
            report
                .errors
                .push(format!("{label} muss ≥ 0 und endlich sein"));
        }
    }
    if !score.region_overlap_lambda.is_finite()
        || !(0.0..=1.0).contains(&score.region_overlap_lambda)
    {
        report
            .errors
            .push("score.region_overlap_lambda muss endlich und in [0, 1] liegen".into());
    }

    let stop = &scenario.stop;
    if stop.max_rounds == Some(0) {
        report.errors.push("stop.max_rounds muss ≥ 1 sein".into());
    }
    if stop.max_evals == Some(0) {
        report.errors.push("stop.max_evals muss ≥ 1 sein".into());
    }
    if let Some(eps) = stop.hv_eps {
        if !eps.is_finite() || eps < 0.0 {
            report
                .errors
                .push("stop.hv_eps muss ≥ 0 und endlich sein".into());
        }
    }
    if stop.hv_patience == Some(0) {
        report.errors.push("stop.hv_patience muss ≥ 1 sein".into());
    }
    for (label, value) in [
        ("stop.compute_budget_s", stop.compute_budget_s),
        ("stop.wall_budget_s", stop.wall_budget_s),
    ] {
        if let Some(v) = value {
            if !v.is_finite() || v <= 0.0 {
                report
                    .errors
                    .push(format!("{label} muss > 0 und endlich sein"));
            }
        }
    }

    let timing = &scenario.eval_timing;
    for (label, value) in [
        ("eval_timing.trial_timeout_s", timing.trial_timeout_s),
        (
            "eval_timing.trial_elapsed_upper_s",
            timing.trial_elapsed_upper_s,
        ),
    ] {
        if let Some(v) = value {
            if !v.is_finite() || v <= 0.0 {
                report
                    .errors
                    .push(format!("{label} muss > 0 und endlich sein"));
            }
        }
    }
    if !timing.per_trial_timeout_margin.is_finite() || timing.per_trial_timeout_margin <= 0.0 {
        report
            .errors
            .push("eval_timing.per_trial_timeout_margin muss > 0 und endlich sein".into());
    }
    if !timing.job_overhead_s.is_finite() || timing.job_overhead_s < 0.0 {
        report
            .errors
            .push("eval_timing.job_overhead_s muss ≥ 0 und endlich sein".into());
    }
    if !timing.max_timeout_fraction.is_finite()
        || !(0.0..=1.0).contains(&timing.max_timeout_fraction)
    {
        report
            .errors
            .push("eval_timing.max_timeout_fraction muss endlich und in [0, 1] liegen".into());
    }

    if scenario.space_version.is_empty() {
        report.errors.push("space_version fehlt".into());
    }
    if scenario
        .space
        .specs
        .iter()
        .any(|s| s.role == Role::Search && s.mode == SpecMode::List)
    {
        report.warnings.push(
            "G4: search-list wird an Regionen gebunden (bound_lists); log_list bleibt kontinuierlich"
                .into(),
        );
    }

    match crate::sampler::SamplerRequest::parse(&scenario.sampler) {
        None => report.errors.push(format!(
            "unbekannter sampler {} (erlaubt: lhs, sobol, nsga2, smsemoa, auto)",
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
            if req == crate::sampler::SamplerRequest::SmsEmoa
                && alg != crate::sampler::SamplerAlgorithm::SmsEmoa
            {
                report.warnings.push(format!(
                    "sampler=smsemoa braucht >=4 Trials/Shard (aktuell {n}); Fallback sobol"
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

    #[test]
    fn validate_workflow_shard_job_timeout() {
        let scenario = |timing: serde_json::Value| -> Scenario {
            serde_json::from_value(serde_json::json!({
                "space_version": "1",
                "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
                "space": {"specs": [
                    {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
                ]},
                "eval_timing": timing
            }))
            .unwrap()
        };
        let base = scenario(serde_json::json!({
            "expected_trial_elapsed_s": 1.0,
            "trial_timeout_s": 60.0,
            "shard_wall_budget_s": 7200.0,
            "job_overhead_s": 600.0
        }));
        assert_eq!(base.eval_timing.shard_job_timeout_s, HOSTED_JOB_CAP_S);
        let report = validate_scenario(&base);
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        let too_short = scenario(serde_json::json!({
            "expected_trial_elapsed_s": 1.0,
            "trial_timeout_s": 60.0,
            "shard_wall_budget_s": 7200.0,
            "job_overhead_s": 600.0,
            "shard_job_timeout_s": 7000.0
        }));
        let report = validate_scenario(&too_short);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("Workflow-Job-Timeout gerissen")),
            "{:?}",
            report.errors
        );

        let self_hosted_default_cap = scenario(serde_json::json!({
            "runner_class": "self_hosted",
            "expected_trial_elapsed_s": 45.0,
            "trial_timeout_s": 300.0,
            "shard_wall_budget_s": 43200.0,
            "job_overhead_s": 600.0
        }));
        let report = validate_scenario(&self_hosted_default_cap);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("Workflow-Job-Timeout gerissen")),
            "{:?}",
            report.errors
        );

        let self_hosted_ok = scenario(serde_json::json!({
            "runner_class": "self_hosted",
            "expected_trial_elapsed_s": 45.0,
            "trial_timeout_s": 300.0,
            "shard_wall_budget_s": 43200.0,
            "job_overhead_s": 600.0,
            "shard_job_timeout_s": 46800.0
        }));
        let report = validate_scenario(&self_hosted_ok);
        assert!(report.errors.is_empty(), "{:?}", report.errors);

        let hosted_too_last_job = scenario(serde_json::json!({
            "expected_trial_elapsed_s": 1.0,
            "trial_timeout_s": 60.0,
            "shard_wall_budget_s": 7200.0,
            "job_overhead_s": 600.0,
            "shard_job_timeout_s": 25200.0
        }));
        let report = validate_scenario(&hosted_too_last_job);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("hosted-Kappe: eval_timing.shard_job_timeout_s")),
            "{:?}",
            report.errors
        );

        let invalid = scenario(serde_json::json!({"shard_job_timeout_s": 0}));
        let report = validate_scenario(&invalid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("eval_timing.shard_job_timeout_s muss > 0 sein")),
            "{:?}",
            report.errors
        );

        let beyond_actions_limit = scenario(serde_json::json!({"shard_job_timeout_s": 432001}));
        let report = validate_scenario(&beyond_actions_limit);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("GitHub-Actions-Limit 5 Tage")),
            "{:?}",
            report.errors
        );
    }

    fn pareo_scenario(extra: serde_json::Value) -> Scenario {
        let mut eval = serde_json::json!({
            "csv": "summary.csv",
            "csv_columns": ["f1", "f2"],
            "repeat_rows": "per_seed",
            "n_repeats": 3,
            "seed_base": 7,
            "args": ["--flat-summary", "--seed", "{seed}", "--n-repeats", "1"]
        });
        let mut repeat = serde_json::json!({
            "source": "pareo",
            "repeat_agg": "median",
            "per_objective": {
                "f1": {"repeat_agg": "penalized-median", "repeat_agg_param": 0.0},
                "f2": {"repeat_agg": "mean", "repeat_agg_param": 0.0}
            }
        });
        if let Some(eval_extra) = extra.get("eval").and_then(|v| v.as_object()) {
            let dst = eval.as_object_mut().unwrap();
            for (k, v) in eval_extra {
                dst.insert(k.clone(), v.clone());
            }
        }
        if let Some(rep_extra) = extra.get("repeat_aggregation").and_then(|v| v.as_object()) {
            let dst = repeat.as_object_mut().unwrap();
            for (k, v) in rep_extra {
                dst.insert(k.clone(), v.clone());
            }
        }
        serde_json::from_value(serde_json::json!({
            "scenario_slug": "v2_test",
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"max"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval": eval,
            "repeat_aggregation": repeat
        }))
        .unwrap()
    }

    #[test]
    fn pareo_seed_mode_accepts_valid_contract_and_exposes_seed_block() {
        let sc = pareo_scenario(serde_json::json!({}));
        let report = validate_scenario(&sc);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(sc.eval_seed_block(), vec![7, 8, 9]);
        assert!(sc.uses_pareo_seeds());
    }

    #[test]
    fn pareo_seed_mode_validation_rejects_contract_violations() {
        let missing_placeholder = pareo_scenario(serde_json::json!({
            "eval": {"args": ["--flat-summary", "--n-repeats", "1"]}
        }));
        let r = validate_scenario(&missing_placeholder);
        assert!(r.errors.iter().any(|e| e.contains("{seed}")), "{r:?}");

        let aggregated = pareo_scenario(serde_json::json!({
            "eval": {"repeat_rows": "aggregated"}
        }));
        let r = validate_scenario(&aggregated);
        assert!(
            r.errors.iter().any(|e| e.contains("repeat_rows=per_seed")),
            "{r:?}"
        );

        let identity_multi = pareo_scenario(serde_json::json!({
            "repeat_aggregation": {"repeat_agg": "identity", "per_objective": {}}
        }));
        let r = validate_scenario(&identity_multi);
        assert!(r.errors.iter().any(|e| e.contains("wirkungslos")), "{r:?}");

        let bad_cvar = pareo_scenario(serde_json::json!({
            "repeat_aggregation": {
                "repeat_agg": "cvar",
                "repeat_agg_param": 0.0,
                "per_objective": {}
            }
        }));
        let r = validate_scenario(&bad_cvar);
        assert!(r.errors.iter().any(|e| e.contains("cvar")), "{r:?}");
    }

    #[test]
    fn eval_identity_is_stable_for_eval_source_and_signed_for_pareo() {
        let legacy: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval": {"n_repeats": 5, "identity": {"file":"d.arff"}}
        }"#,
        )
        .unwrap();
        assert_eq!(legacy.eval_identity(), "file=d.arff;n_repeats=5");
        assert!(!legacy.uses_pareo_seeds());

        let base = pareo_scenario(serde_json::json!({}));
        let id = base.eval_identity();
        assert!(id.contains("seed_mode=pareo"), "{id}");
        assert!(id.contains("seed_base=7"), "{id}");
        assert!(id.contains("n_repeats=3"), "{id}");
        assert!(id.contains("seed_schedule=common"), "{id}");
        assert!(id.contains("pareo_agg_f1=penalized-median:0"), "{id}");
        assert!(id.contains("pareo_agg_f2=mean:0"), "{id}");

        let other_base = pareo_scenario(serde_json::json!({"eval": {"seed_base": 8}}));
        assert_ne!(id, other_base.eval_identity());
        let other_agg = pareo_scenario(serde_json::json!({
            "repeat_aggregation": {"repeat_agg": "median", "per_objective": {}}
        }));
        assert_ne!(id, other_agg.eval_identity());
    }

    #[test]
    fn unknown_eval_placeholder_is_rejected_and_known_ones_pass() {
        let mut sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval": {"args": ["--out-dir", "{out_dir}", "--x", "{x}", "--seed", "{seed}"]}
        }"#,
        )
        .unwrap();
        assert!(validate_scenario(&sc).errors.is_empty());
        sc.eval.args.push("{bogus}".into());
        let r = validate_scenario(&sc);
        assert!(
            r.errors
                .iter()
                .any(|e| e.contains("unbekannten Platzhalter")),
            "{r:?}"
        );
    }

    #[test]
    fn numeric_validation_rejects_out_of_range_and_inconsistent_values() {
        let base: serde_json::Value = serde_json::json!({
            "space_version": "1",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]}
        });
        let cases = [
            (
                serde_json::json!({"explore_fraction": 1.5}),
                "explore_fraction",
            ),
            (
                serde_json::json!({"refine_fraction": 0.5, "wide_fraction": 0.2}),
                "refine_fraction + wide_fraction",
            ),
            (serde_json::json!({"max_regions": 0}), "max_regions"),
            (
                serde_json::json!({"max_proposal_resamples": 0}),
                "max_proposal_resamples",
            ),
            (
                serde_json::json!({"region": {"l_min": 0.9, "l_init": 0.5, "l_max": 1.0}}),
                "l_min",
            ),
            (serde_json::json!({"region": {"tau_fail": 0}}), "tau_fail"),
            (
                serde_json::json!({"region": {"hv_success_eps": -0.1}}),
                "hv_success_eps",
            ),
            (serde_json::json!({"score": {"w_hv": -1.0}}), "w_hv"),
            (
                serde_json::json!({"score": {"region_overlap_lambda": 2.0}}),
                "region_overlap_lambda",
            ),
            (serde_json::json!({"stop": {"max_rounds": 0}}), "max_rounds"),
            (serde_json::json!({"stop": {"hv_eps": -0.1}}), "hv_eps"),
            (
                serde_json::json!({"stop": {"hv_patience": 0}}),
                "hv_patience",
            ),
            (
                serde_json::json!({"stop": {"wall_budget_s": 0.0}}),
                "wall_budget_s",
            ),
            (
                serde_json::json!({"pareto": {"epsilon_floor": 0.0}}),
                "epsilon_floor",
            ),
            (
                serde_json::json!({"pareto": {"epsilon": [-0.1, 0.0]}}),
                "pareto.epsilon",
            ),
        ];
        for (override_json, needle) in cases {
            let mut v = base.clone();
            if let (Some(dst), Some(src)) = (v.as_object_mut(), override_json.as_object()) {
                for (k, val) in src {
                    dst.insert(k.clone(), val.clone());
                }
            }
            let sc: Scenario = serde_json::from_value(v).unwrap();
            let r = validate_scenario(&sc);
            assert!(
                r.errors.iter().any(|e| e.contains(needle)),
                "expected {needle} for {override_json}, got {:?}",
                r.errors
            );
        }
    }

    #[test]
    fn validate_scenario_reports_collapsed_and_thinned_grids() {
        let scenario = |spec: serde_json::Value| -> Scenario {
            serde_json::from_value(serde_json::json!({
                "space_version": "2",
                "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
                "space": {"specs": [spec]}
            }))
            .unwrap()
        };

        let full = validate_scenario(&scenario(serde_json::json!({
            "name":"k","role":"search","mode":"log_int","lo":250,"hi":500
        })));
        assert!(full.errors.is_empty(), "{:?}", full.errors);
        assert!(
            !full.warnings.iter().any(|w| w.contains("log_int")),
            "{:?}",
            full.warnings
        );

        let fractional = validate_scenario(&scenario(serde_json::json!({
            "name":"k","role":"search","mode":"log_int","lo":250.2,"hi":500.8
        })));
        assert!(fractional.errors.is_empty(), "{:?}", fractional.errors);
        assert!(
            fractional.warnings.iter().any(|w| w.contains("abgebildet")),
            "{:?}",
            fractional.warnings
        );

        let empty_int = validate_scenario(&scenario(serde_json::json!({
            "name":"k","role":"search","mode":"log_int","lo":250.2,"hi":250.8
        })));
        assert!(
            empty_int
                .errors
                .iter()
                .any(|e| e.contains("keine ganze Zahl")),
            "{:?}",
            empty_int.errors
        );

        let collapsed_range = validate_scenario(&scenario(serde_json::json!({
            "name":"x","role":"search","mode":"range","lo":0,"hi":1,"step":2
        })));
        assert!(
            collapsed_range
                .warnings
                .iter()
                .any(|w| w.contains("kollabiertes range-step-Gitter")),
            "{:?}",
            collapsed_range.warnings
        );

        let thinned_range = validate_scenario(&scenario(serde_json::json!({
            "name":"x","role":"search","mode":"range","lo":0,"hi":1,"step":0.3
        })));
        assert!(
            thinned_range
                .warnings
                .iter()
                .any(|w| w.contains("ausgedünnt")),
            "{:?}",
            thinned_range.warnings
        );

        let duplicate_list = validate_scenario(&scenario(serde_json::json!({
            "name":"algo","role":"search","mode":"list","values":["a","a","b"]
        })));
        assert!(
            duplicate_list
                .warnings
                .iter()
                .any(|w| w.contains("doppelte Werte")),
            "{:?}",
            duplicate_list.warnings
        );
    }

    #[test]
    fn elapsed_objective_warns_when_aggregator_is_not_mean() {
        let sc: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "objectives": [{"name":"h_ami","sense":"max"},{"name":"elapsed_s","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]},
            "eval": {
                "repeat_rows": "per_seed",
                "n_repeats": 3,
                "args": ["--seed", "{seed}"]
            },
            "repeat_aggregation": {
                "source": "pareo",
                "repeat_agg": "median"
            }
        }"#,
        )
        .unwrap();
        let r = validate_scenario(&sc);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("elapsed_s") && w.contains("mean")),
            "{r:?}"
        );
    }

    #[test]
    fn mock_fingerprint_keeps_zdt1_legacy_and_signs_multimodal() {
        let zdt1: Scenario = serde_json::from_str(
            r#"{
            "space_version": "1",
            "scenario_slug": "mock_smoke",
            "objectives": [{"name":"f1","sense":"min"},{"name":"f2","sense":"min"}],
            "space": {"specs": [
                {"name":"x","role":"search","mode":"range","lo":0.0,"hi":1.0}
            ]}
        }"#,
        )
        .unwrap();
        assert_eq!(zdt1.dataset_fingerprint(true), "mock:mock_smoke");

        let mut multimodal = zdt1.clone();
        multimodal.eval.mock_model = MockModel::Multimodal;
        multimodal.scenario_slug = Some("p38_multimodal_mock".into());
        assert_eq!(
            multimodal.dataset_fingerprint(true),
            "mock:p38_multimodal_mock:multimodal"
        );

        multimodal.space.specs = zdt1.space.specs.clone();
        let r = validate_scenario(&multimodal);
        assert!(
            r.warnings
                .iter()
                .any(|w| w.contains("mock_model=multimodal")),
            "{r:?}"
        );
    }
}
