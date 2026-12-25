use crate::config::{Objective, Scenario, Sense};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialStatus {
    Ok,
    Timeout,
    EvalError,
    InvalidParams,
    InvalidMetric,
    DedupSkipped,
}

impl TrialStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Timeout => "timeout",
            Self::EvalError => "eval_error",
            Self::InvalidParams => "invalid_params",
            Self::InvalidMetric => "invalid_metric",
            Self::DedupSkipped => "dedup_skipped",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "ok" => Self::Ok,
            "timeout" => Self::Timeout,
            "eval_error" => Self::EvalError,
            "invalid_params" => Self::InvalidParams,
            "invalid_metric" => Self::InvalidMetric,
            "dedup_skipped" => Self::DedupSkipped,
            _ => Self::EvalError,
        }
    }

    pub fn counts_for_pareto(self) -> bool {
        self == Self::Ok
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trial {
    pub run_id: String,
    pub round_index: u32,
    pub region_id: String,
    pub lineage_id: String,
    pub shard_index: u32,
    pub param_hash: String,
    pub status: TrialStatus,
    pub obj: [f64; 2],
    pub elapsed_s: f64,
    pub scenario_name: String,
    pub space_version: String,
    pub dataset_fingerprint: String,
    pub pareo_version: String,
    pub scenario_seed: u64,
    #[serde(default)]
    pub eval_seeds: Vec<u64>,
    #[serde(default)]
    pub shard_seed: Option<u64>,
    #[serde(default)]
    pub error_reason: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    #[serde(default)]
    pub continuous: Vec<f64>,
}

impl Trial {
    pub fn is_ok(&self) -> bool {
        self.status == TrialStatus::Ok && self.obj[0].is_finite() && self.obj[1].is_finite()
    }
}

pub fn pareo_elapsed_column(objectives: &[Objective]) -> &'static str {
    if objectives.iter().any(|o| o.name == "elapsed_s") {
        "pareo_elapsed_s"
    } else {
        "elapsed_s"
    }
}

pub fn trial_headers(objectives: &[Objective]) -> Vec<String> {
    let h = vec![
        "run_id".into(),
        "round_index".into(),
        "region_id".into(),
        "lineage_id".into(),
        "shard_index".into(),
        "param_hash".into(),
        "status".into(),
        objectives[0].name.clone(),
        objectives[1].name.clone(),
        pareo_elapsed_column(objectives).into(),
        "scenario_name".into(),
        "space_version".into(),
        "dataset_fingerprint".into(),
        "pareo_version".into(),
        "scenario_seed".into(),
        "eval_seeds".into(),
        "shard_seed".into(),
        "error_reason".into(),
        "params_json".into(),
        "continuous_json".into(),
    ];
    h
}

pub fn write_trials(path: &Path, objectives: &[Objective], trials: &[Trial]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut wtr = csv::Writer::from_path(path)
        .with_context(|| format!("CSV schreiben: {}", path.display()))?;
    wtr.write_record(trial_headers(objectives))?;
    for t in trials {
        wtr.write_record([
            t.run_id.clone(),
            t.round_index.to_string(),
            t.region_id.clone(),
            t.lineage_id.clone(),
            t.shard_index.to_string(),
            t.param_hash.clone(),
            t.status.as_str().to_string(),
            fmt_opt(t.obj[0]),
            fmt_opt(t.obj[1]),
            format!("{:.6}", t.elapsed_s),
            t.scenario_name.clone(),
            t.space_version.clone(),
            t.dataset_fingerprint.clone(),
            t.pareo_version.clone(),
            t.scenario_seed.to_string(),
            t.eval_seeds
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(";"),
            t.shard_seed.map(|s| s.to_string()).unwrap_or_default(),
            t.error_reason.clone().unwrap_or_default(),
            serde_json::to_string(&t.params).unwrap_or_else(|_| "{}".into()),
            serde_json::to_string(&t.continuous).unwrap_or_else(|_| "[]".into()),
        ])?;
    }
    wtr.flush()?;
    Ok(())
}

fn fmt_opt(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        String::new()
    }
}

pub fn read_trials(path: &Path, objectives: &[Objective]) -> Result<Vec<Trial>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut rdr =
        csv::Reader::from_path(path).with_context(|| format!("CSV lesen: {}", path.display()))?;
    let headers = rdr.headers()?.clone();
    let idx = |name: &str| headers.iter().position(|h| h == name);
    let i_run = idx("run_id").context("run_id")?;
    let i_round = idx("round_index").context("round_index")?;
    let i_region = idx("region_id").context("region_id")?;
    let i_lineage = idx("lineage_id").context("lineage_id")?;
    let i_shard = idx("shard_index").context("shard_index")?;
    let i_hash = idx("param_hash").context("param_hash")?;
    let i_status = idx("status").context("status")?;
    let i_o0 = idx(&objectives[0].name).with_context(|| objectives[0].name.clone())?;
    let i_o1 = idx(&objectives[1].name).with_context(|| objectives[1].name.clone())?;
    let elapsed_col = pareo_elapsed_column(objectives);
    let i_elapsed = idx(elapsed_col)
        .or_else(|| idx("elapsed_s"))
        .with_context(|| elapsed_col.to_string())?;
    let i_scen = idx("scenario_name").context("scenario_name")?;
    let i_space = idx("space_version").context("space_version")?;
    let i_fp = idx("dataset_fingerprint").context("dataset_fingerprint")?;
    let i_ver = idx("pareo_version").context("pareo_version")?;
    let i_seed = idx("scenario_seed").context("scenario_seed")?;
    let i_eval_seeds = idx("eval_seeds");
    let i_shard_seed = idx("shard_seed");
    let i_err = idx("error_reason");
    let i_params = idx("params_json");
    let i_cont = idx("continuous_json");

    let mut out = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        let parse_f = |i: usize| rec.get(i).unwrap_or("").parse::<f64>().unwrap_or(f64::NAN);
        out.push(Trial {
            run_id: rec.get(i_run).unwrap_or("").to_string(),
            round_index: rec.get(i_round).unwrap_or("0").parse().unwrap_or(0),
            region_id: rec.get(i_region).unwrap_or("").to_string(),
            lineage_id: rec.get(i_lineage).unwrap_or("").to_string(),
            shard_index: rec.get(i_shard).unwrap_or("0").parse().unwrap_or(0),
            param_hash: rec.get(i_hash).unwrap_or("").to_string(),
            status: TrialStatus::parse(rec.get(i_status).unwrap_or("")),
            obj: [parse_f(i_o0), parse_f(i_o1)],
            elapsed_s: parse_f(i_elapsed),
            scenario_name: rec.get(i_scen).unwrap_or("").to_string(),
            space_version: rec.get(i_space).unwrap_or("").to_string(),
            dataset_fingerprint: rec.get(i_fp).unwrap_or("").to_string(),
            pareo_version: rec.get(i_ver).unwrap_or("").to_string(),
            scenario_seed: rec.get(i_seed).unwrap_or("0").parse().unwrap_or(0),
            eval_seeds: i_eval_seeds
                .and_then(|i| rec.get(i))
                .map(|s| {
                    s.split(';')
                        .filter(|part| !part.is_empty())
                        .filter_map(|part| part.parse::<u64>().ok())
                        .collect()
                })
                .unwrap_or_default(),
            shard_seed: i_shard_seed
                .and_then(|i| rec.get(i))
                .and_then(|s| s.parse().ok()),
            error_reason: i_err
                .and_then(|i| rec.get(i))
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
            params: i_params
                .and_then(|i| rec.get(i))
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default(),
            continuous: i_cont
                .and_then(|i| rec.get(i))
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default(),
        });
    }
    Ok(out)
}

pub fn sense_flip(value: f64, sense: Sense) -> f64 {
    match sense {
        Sense::Max => value,
        Sense::Min => -value,
    }
}

pub fn flipped(obj: [f64; 2], scenario: &Scenario) -> [f64; 2] {
    [
        sense_flip(obj[0], scenario.objectives[0].sense),
        sense_flip(obj[1], scenario.objectives[1].sense),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Objective, Sense};

    fn obj(name: &str, sense: Sense) -> Objective {
        Objective {
            name: name.into(),
            sense,
        }
    }

    #[test]
    fn elapsed_objective_keeps_unique_walltime_column() {
        let objectives = [obj("h_ami", Sense::Max), obj("elapsed_s", Sense::Min)];
        let headers = trial_headers(&objectives);
        assert_eq!(headers.iter().filter(|h| *h == "elapsed_s").count(), 1);
        assert!(headers.iter().any(|h| h == "pareo_elapsed_s"));
    }

    #[test]
    fn default_walltime_column_stays_elapsed_s() {
        let objectives = [obj("h_ami", Sense::Max), obj("h_ari", Sense::Max)];
        let headers = trial_headers(&objectives);
        assert!(headers.iter().any(|h| h == "elapsed_s"));
        assert!(!headers.iter().any(|h| h == "pareo_elapsed_s"));
    }
}
