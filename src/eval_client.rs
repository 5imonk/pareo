use crate::agg::aggregate_objectives;
use crate::config::{RepeatRows, Scenario};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum EvalOutcome {
    Ok { obj: [f64; 2], elapsed_s: f64 },
    Timeout { elapsed_s: f64 },
    EvalError { reason: String, elapsed_s: f64 },
    InvalidMetric { reason: String, elapsed_s: f64 },
}

pub trait EvalBackend {
    fn evaluate(
        &self,
        params: &BTreeMap<String, String>,
        work_dir: &Path,
        timeout: Duration,
    ) -> EvalOutcome;
}

pub struct SubprocessEval {
    pub scenario: Scenario,
}

impl SubprocessEval {
    pub fn new(scenario: Scenario) -> Self {
        Self { scenario }
    }
}

impl EvalBackend for SubprocessEval {
    fn evaluate(
        &self,
        params: &BTreeMap<String, String>,
        work_dir: &Path,
        timeout: Duration,
    ) -> EvalOutcome {
        let start = Instant::now();
        match run_subprocess(&self.scenario, params, work_dir, timeout) {
            Ok(outcome) => outcome,
            Err(e) => EvalOutcome::EvalError {
                reason: e.to_string(),
                elapsed_s: start.elapsed().as_secs_f64(),
            },
        }
    }
}

fn absolute_work_dir(work_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(work_dir)?;
    if work_dir.is_absolute() {
        Ok(work_dir.to_path_buf())
    } else {
        Ok(std::env::current_dir()
            .context("aktuelles Verzeichnis")?
            .join(work_dir))
    }
}

fn run_subprocess(
    scenario: &Scenario,
    params: &BTreeMap<String, String>,
    work_dir: &Path,
    timeout: Duration,
) -> Result<EvalOutcome> {
    let work_dir = absolute_work_dir(work_dir)?;
    let binary = scenario
        .eval
        .binary
        .clone()
        .unwrap_or_else(|| "sdostream-clust-eval".into());
    let mut cmd = Command::new(&binary);
    cmd.current_dir(&work_dir);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    for arg in &scenario.eval.args {
        cmd.arg(substitute(arg, params, &work_dir));
    }
    for (k, v) in params {
        let flag = format!("--{}", k.replace('_', "-"));
        if !scenario
            .eval
            .args
            .iter()
            .any(|a| a == &flag || a.starts_with(&format!("{flag}=")))
        {
            cmd.arg(flag);
            cmd.arg(v);
        }
    }

    let start = Instant::now();
    let mut child = cmd
        .spawn()
        .with_context(|| format!("Eval starten: {binary}"))?;
    loop {
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(EvalOutcome::Timeout {
                elapsed_s: start.elapsed().as_secs_f64(),
            });
        }
        match child.try_wait()? {
            Some(status) => {
                let elapsed_s = start.elapsed().as_secs_f64();
                let stderr = read_child_stderr(&mut child);
                if !status.success() {
                    return Ok(EvalOutcome::EvalError {
                        reason: eval_exit_reason(status.code(), &stderr),
                        elapsed_s,
                    });
                }
                return parse_eval_csv(scenario, &work_dir, elapsed_s);
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn read_child_stderr(child: &mut std::process::Child) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.read_to_end(&mut buf);
    }
    if let Some(mut out) = child.stdout.take() {
        let _ = std::io::copy(&mut out, &mut std::io::sink());
    }
    buf
}

fn eval_exit_reason(code: Option<i32>, stderr: &[u8]) -> String {
    let code = code.unwrap_or(-1);
    let text = String::from_utf8_lossy(stderr);
    match text.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(line) => format!("exit {code}: {line}"),
        None => format!("exit {code}"),
    }
}

fn substitute(arg: &str, params: &BTreeMap<String, String>, work_dir: &Path) -> String {
    let mut out = arg.replace("{out_dir}", &work_dir.display().to_string());
    for (k, v) in params {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

pub fn parse_eval_csv(scenario: &Scenario, work_dir: &Path, elapsed_s: f64) -> Result<EvalOutcome> {
    let csv_path = work_dir.join(&scenario.eval.csv);
    if !csv_path.exists() {
        return Ok(EvalOutcome::EvalError {
            reason: format!("CSV fehlt: {}", csv_path.display()),
            elapsed_s,
        });
    }
    let mut rdr = csv::Reader::from_path(&csv_path)?;
    let headers = rdr.headers()?.clone();
    let col = |name: &str| headers.iter().position(|h| h == name);
    let i0 = match col(&scenario.objectives[0].name) {
        Some(i) => i,
        None => {
            return Ok(EvalOutcome::InvalidMetric {
                reason: format!("Spalte {} fehlt", scenario.objectives[0].name),
                elapsed_s,
            })
        }
    };
    let i1 = match col(&scenario.objectives[1].name) {
        Some(i) => i,
        None => {
            return Ok(EvalOutcome::InvalidMetric {
                reason: format!("Spalte {} fehlt", scenario.objectives[1].name),
                elapsed_s,
            })
        }
    };
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        let p0 = rec.get(i0).unwrap_or("").parse::<f64>().unwrap_or(f64::NAN);
        let p1 = rec.get(i1).unwrap_or("").parse::<f64>().unwrap_or(f64::NAN);
        rows.push(vec![p0, p1]);
    }
    if rows.is_empty() {
        return Ok(EvalOutcome::InvalidMetric {
            reason: "CSV ohne Datenzeilen".into(),
            elapsed_s,
        });
    }
    match scenario.eval.repeat_rows {
        Some(RepeatRows::Aggregated) if rows.len() != 1 => {
            return Ok(EvalOutcome::EvalError {
                reason: format!("repeat_rows=aggregated, aber {} Zeilen", rows.len()),
                elapsed_s,
            });
        }
        Some(RepeatRows::PerSeed)
            if rows.len() == 1 && scenario.eval.n_repeats.unwrap_or(1) > 1 =>
        {
            return Ok(EvalOutcome::EvalError {
                reason: "repeat_rows=per_seed, aber nur eine Zeile".into(),
                elapsed_s,
            });
        }
        _ => {}
    }
    match aggregate_objectives(&rows, &scenario.objectives, &scenario.repeat_aggregation) {
        Ok(obj) => {
            if !obj[0].is_finite() || !obj[1].is_finite() {
                Ok(EvalOutcome::InvalidMetric {
                    reason: "NaN/Inf in Zielwerten".into(),
                    elapsed_s,
                })
            } else {
                Ok(EvalOutcome::Ok { obj, elapsed_s })
            }
        }
        Err(e) => Ok(EvalOutcome::InvalidMetric {
            reason: e.to_string(),
            elapsed_s,
        }),
    }
}

pub fn trial_work_dir(base: &Path, round: u32, shard: u32, trial: u32) -> PathBuf {
    base.join(format!("round-{round}"))
        .join(format!("shard-{shard}"))
        .join(format!("trial-{trial}"))
}

pub fn mock_requested(cli_flag: bool) -> bool {
    cli_flag || std::env::var("MOCK_EVAL").ok().as_deref() == Some("1")
}
