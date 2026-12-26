use crate::agg::aggregate_objectives;
use crate::config::{RepeatRows, Scenario};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum EvalOutcome {
    Ok { obj: [f64; 2], elapsed_s: f64 },
    Timeout { elapsed_s: f64, reason: String },
    EvalError { reason: String, elapsed_s: f64 },
    InvalidMetric { reason: String, elapsed_s: f64 },
}

/// Result of one seed subprocess in v2 `source=pareo` mode.
#[derive(Debug, Clone)]
pub enum SeedOutcome {
    Ok { row: Vec<f64>, elapsed_s: f64 },
    Timeout { elapsed_s: f64, reason: String },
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
        if self.scenario.uses_pareo_seeds() {
            return run_seeded_group(
                &self.scenario,
                work_dir,
                timeout,
                |seed, seed_dir, remaining| {
                    run_subprocess_seed(&self.scenario, params, seed_dir, remaining, seed)
                },
            );
        }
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

/// Run `K` seed subprocesses under one group timeout, then aggregate their rows in Pareo.
/// Strict semantics (§16.4): any seed timeout/error/invalid metric fails the whole trial.
pub fn run_seeded_group<F>(
    scenario: &Scenario,
    work_dir: &Path,
    timeout: Duration,
    mut run_seed: F,
) -> EvalOutcome
where
    F: FnMut(u64, &Path, Duration) -> SeedOutcome,
{
    let group_start = Instant::now();
    let work_dir = match absolute_work_dir(work_dir) {
        Ok(d) => d,
        Err(e) => {
            return EvalOutcome::EvalError {
                reason: e.to_string(),
                elapsed_s: group_start.elapsed().as_secs_f64(),
            }
        }
    };
    let seeds = scenario.eval_seed_block();
    if seeds.is_empty() {
        return EvalOutcome::InvalidMetric {
            reason: "keine Seeds (n_repeats=0)".into(),
            elapsed_s: group_start.elapsed().as_secs_f64(),
        };
    }
    let mut rows: Vec<Vec<f64>> = Vec::with_capacity(seeds.len());
    for seed in seeds {
        let remaining = timeout
            .checked_sub(group_start.elapsed())
            .unwrap_or_default();
        if remaining.is_zero() {
            return EvalOutcome::Timeout {
                elapsed_s: group_start.elapsed().as_secs_f64(),
                reason: format!("seed={seed}: timeout (Gruppenbudget)"),
            };
        }
        let seed_dir = work_dir.join(format!("seed-{seed}"));
        if let Err(e) = fs::create_dir_all(&seed_dir) {
            return EvalOutcome::EvalError {
                reason: format!("seed={seed}: {}", e),
                elapsed_s: group_start.elapsed().as_secs_f64(),
            };
        }
        let elapsed = || group_start.elapsed().as_secs_f64().max(1e-6);
        match run_seed(seed, &seed_dir, remaining) {
            SeedOutcome::Ok { row, .. } => {
                if row.len() != scenario.objectives.len() || row.iter().any(|v| !v.is_finite()) {
                    return EvalOutcome::InvalidMetric {
                        reason: format!("seed={seed}: NaN/Inf in Zielwerten"),
                        elapsed_s: elapsed(),
                    };
                }
                rows.push(row);
            }
            SeedOutcome::Timeout { reason, .. } => {
                return EvalOutcome::Timeout {
                    elapsed_s: elapsed(),
                    reason: if reason.starts_with("seed=") {
                        reason
                    } else {
                        format!("seed={seed}: {reason}")
                    },
                }
            }
            SeedOutcome::EvalError { reason, .. } => {
                return EvalOutcome::EvalError {
                    reason: if reason.starts_with("seed=") {
                        reason
                    } else {
                        format!("seed={seed}: {reason}")
                    },
                    elapsed_s: elapsed(),
                }
            }
            SeedOutcome::InvalidMetric { reason, .. } => {
                return EvalOutcome::InvalidMetric {
                    reason: if reason.starts_with("seed=") {
                        reason
                    } else {
                        format!("seed={seed}: {reason}")
                    },
                    elapsed_s: elapsed(),
                }
            }
        }
    }
    let elapsed_s = group_start.elapsed().as_secs_f64().max(1e-6);
    match aggregate_objectives(&rows, &scenario.objectives, &scenario.repeat_aggregation) {
        Ok(obj) if obj.iter().all(|v| v.is_finite()) => EvalOutcome::Ok { obj, elapsed_s },
        Ok(_) => EvalOutcome::InvalidMetric {
            reason: "NaN/Inf in aggregierten Zielwerten".into(),
            elapsed_s,
        },
        Err(e) => EvalOutcome::InvalidMetric {
            reason: e.to_string(),
            elapsed_s,
        },
    }
}

enum RawRun {
    Timeout { elapsed_s: f64 },
    Failed { reason: String, elapsed_s: f64 },
    Exited { elapsed_s: f64 },
}

fn run_subprocess(
    scenario: &Scenario,
    params: &BTreeMap<String, String>,
    work_dir: &Path,
    timeout: Duration,
) -> Result<EvalOutcome> {
    let work_dir = absolute_work_dir(work_dir)?;
    match run_raw_process(scenario, params, &work_dir, timeout, None)? {
        RawRun::Timeout { elapsed_s } => Ok(EvalOutcome::Timeout {
            elapsed_s,
            reason: "timeout".into(),
        }),
        RawRun::Failed { reason, elapsed_s } => Ok(EvalOutcome::EvalError { reason, elapsed_s }),
        RawRun::Exited { elapsed_s } => parse_eval_csv(scenario, &work_dir, elapsed_s),
    }
}

fn run_subprocess_seed(
    scenario: &Scenario,
    params: &BTreeMap<String, String>,
    work_dir: &Path,
    timeout: Duration,
    seed: u64,
) -> SeedOutcome {
    let start = Instant::now();
    let work_dir = match absolute_work_dir(work_dir) {
        Ok(d) => d,
        Err(e) => {
            return SeedOutcome::EvalError {
                reason: e.to_string(),
                elapsed_s: start.elapsed().as_secs_f64(),
            }
        }
    };
    match run_raw_process(scenario, params, &work_dir, timeout, Some(seed)) {
        Err(e) => SeedOutcome::EvalError {
            reason: e.to_string(),
            elapsed_s: start.elapsed().as_secs_f64(),
        },
        Ok(RawRun::Timeout { .. }) => SeedOutcome::Timeout {
            elapsed_s: start.elapsed().as_secs_f64(),
            reason: "timeout".into(),
        },
        Ok(RawRun::Failed { reason, elapsed_s }) => SeedOutcome::EvalError { reason, elapsed_s },
        Ok(RawRun::Exited { elapsed_s }) => parse_seed_row(scenario, &work_dir, elapsed_s),
    }
}

fn run_raw_process(
    scenario: &Scenario,
    params: &BTreeMap<String, String>,
    work_dir: &Path,
    timeout: Duration,
    seed: Option<u64>,
) -> Result<RawRun> {
    let binary = scenario
        .eval
        .binary
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .ok_or_else(|| {
            anyhow::anyhow!("eval.binary fehlt (Nicht-Mock-Modus verlangt ein Eval-Binary)")
        })?;
    let capture_path = work_dir.join(format!(".pareo-stderr-{}.log", Uuid::new_v4()));
    let result = (|| -> Result<RawRun> {
        let stderr_file = File::create(&capture_path)
            .with_context(|| format!("Stderr-Datei anlegen: {}", capture_path.display()))?;
        let mut cmd = Command::new(binary);
        cmd.current_dir(work_dir);
        // File/null redirection avoids pipe-buffer deadlocks and lingering reader threads.
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::from(stderr_file));
        for arg in &scenario.eval.args {
            cmd.arg(substitute(arg, params, work_dir, seed));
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

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            unsafe {
                cmd.pre_exec(|| {
                    if libc::setpgid(0, 0) == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }

        let mut spawn_attempts = 0u32;
        let mut child = loop {
            match cmd.spawn() {
                Ok(child) => break child,
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock
                    ) && spawn_attempts < 20 =>
                {
                    spawn_attempts += 1;
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e).with_context(|| format!("Eval starten: {binary}")),
            }
        };
        let start = Instant::now();
        loop {
            if start.elapsed() > timeout {
                kill_process_tree(&mut child);
                wait_after_kill(&mut child);
                return Ok(RawRun::Timeout {
                    elapsed_s: start.elapsed().as_secs_f64(),
                });
            }
            match child.try_wait() {
                Ok(Some(status)) => {
                    let elapsed_s = start.elapsed().as_secs_f64();
                    let stderr = read_capped(&capture_path, 16 * 1024);
                    if !status.success() {
                        return Ok(RawRun::Failed {
                            reason: eval_exit_reason(status.code(), &stderr),
                            elapsed_s,
                        });
                    }
                    return Ok(RawRun::Exited { elapsed_s });
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    kill_process_tree(&mut child);
                    wait_after_kill(&mut child);
                    return Ok(RawRun::Failed {
                        reason: format!("wait failed: {e}"),
                        elapsed_s: start.elapsed().as_secs_f64(),
                    });
                }
            }
        }
    })();
    // On Unix removing open files is fine; descendants are terminated with the process group.
    let _ = fs::remove_file(&capture_path);
    result
}

fn kill_process_tree(child: &mut Child) {
    #[cfg(unix)]
    unsafe {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

fn wait_after_kill(child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
        }
    }
}

fn read_capped(path: &Path, limit: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Ok(file) = File::open(path) {
        let _ = file.take(limit).read_to_end(&mut buf);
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

fn substitute(
    arg: &str,
    params: &BTreeMap<String, String>,
    work_dir: &Path,
    seed: Option<u64>,
) -> String {
    let mut out = arg.replace("{out_dir}", &work_dir.display().to_string());
    for (k, v) in params {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    if let Some(seed) = seed {
        out = out.replace("{seed}", &seed.to_string());
    }
    out
}

/// Parse one legacy (`source=eval`) Eval CSV.
///
/// Classification (P3-6):
/// - `EvalError`: invocation/process/file/CSV-format failure (CSV missing,
///   cannot be opened, header/record syntax or I/O error).
/// - `InvalidMetric`: Eval exited 0 and the CSV is readable, but the declared
///   metric contract is not met (missing objective column, wrong row count
///   for `repeat_rows`, non-numeric/NaN/Inf values, aggregation error).
pub fn parse_eval_csv(scenario: &Scenario, work_dir: &Path, elapsed_s: f64) -> Result<EvalOutcome> {
    let csv_path = work_dir.join(&scenario.eval.csv);
    if !csv_path.exists() {
        return Ok(EvalOutcome::EvalError {
            reason: format!("CSV fehlt: {}", csv_path.display()),
            elapsed_s,
        });
    }
    let mut rdr = match csv::Reader::from_path(&csv_path) {
        Ok(r) => r,
        Err(e) => {
            return Ok(EvalOutcome::EvalError {
                reason: format!("CSV öffnen: {e}"),
                elapsed_s,
            })
        }
    };
    let headers = match rdr.headers() {
        Ok(h) => h.clone(),
        Err(e) => {
            return Ok(EvalOutcome::EvalError {
                reason: format!("CSV-Header: {e}"),
                elapsed_s,
            })
        }
    };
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
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                return Ok(EvalOutcome::EvalError {
                    reason: format!("CSV-Zeile: {e}"),
                    elapsed_s,
                })
            }
        };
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
            return Ok(EvalOutcome::InvalidMetric {
                reason: format!(
                    "repeat_rows=aggregated erwartet genau eine Datenzeile, gefunden {}",
                    rows.len()
                ),
                elapsed_s,
            });
        }
        Some(RepeatRows::PerSeed)
            if rows.len() == 1 && scenario.eval.n_repeats.unwrap_or(1) > 1 =>
        {
            return Ok(EvalOutcome::InvalidMetric {
                reason: format!(
                    "repeat_rows=per_seed erwartet {} Zeilen, gefunden 1",
                    scenario.eval.n_repeats.unwrap_or(1)
                ),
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

/// Parse the single row produced by one seed subprocess (`source=pareo`).
///
/// Uses the same classification as `parse_eval_csv`: CSV I/O/syntax errors are
/// `EvalError`, metric-content errors (missing column, row-count mismatch,
/// NaN/Inf) are `InvalidMetric`.
pub fn parse_seed_row(scenario: &Scenario, work_dir: &Path, elapsed_s: f64) -> SeedOutcome {
    let csv_path = work_dir.join(&scenario.eval.csv);
    if !csv_path.exists() {
        return SeedOutcome::EvalError {
            reason: format!("CSV fehlt: {}", csv_path.display()),
            elapsed_s,
        };
    }
    let mut rdr = match csv::Reader::from_path(&csv_path) {
        Ok(r) => r,
        Err(e) => {
            return SeedOutcome::EvalError {
                reason: format!("CSV öffnen: {e}"),
                elapsed_s,
            }
        }
    };
    let headers = match rdr.headers() {
        Ok(h) => h.clone(),
        Err(e) => {
            return SeedOutcome::EvalError {
                reason: format!("CSV-Header: {e}"),
                elapsed_s,
            }
        }
    };
    let col = |name: &str| headers.iter().position(|h| h == name);
    let i0 = match col(&scenario.objectives[0].name) {
        Some(i) => i,
        None => {
            return SeedOutcome::InvalidMetric {
                reason: format!("Spalte {} fehlt", scenario.objectives[0].name),
                elapsed_s,
            }
        }
    };
    let i1 = match col(&scenario.objectives[1].name) {
        Some(i) => i,
        None => {
            return SeedOutcome::InvalidMetric {
                reason: format!("Spalte {} fehlt", scenario.objectives[1].name),
                elapsed_s,
            }
        }
    };
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                return SeedOutcome::EvalError {
                    reason: format!("CSV-Zeile: {e}"),
                    elapsed_s,
                }
            }
        };
        let p0 = rec.get(i0).unwrap_or("").parse::<f64>().unwrap_or(f64::NAN);
        let p1 = rec.get(i1).unwrap_or("").parse::<f64>().unwrap_or(f64::NAN);
        rows.push(vec![p0, p1]);
    }
    if rows.len() != 1 {
        return SeedOutcome::InvalidMetric {
            reason: format!(
                "repeat_rows=per_seed: pro Seed genau eine Datenzeile erwartet, gefunden {}",
                rows.len()
            ),
            elapsed_s,
        };
    }
    let row = rows.pop().unwrap_or_default();
    if row.len() != scenario.objectives.len() || row.iter().any(|v| !v.is_finite()) {
        return SeedOutcome::InvalidMetric {
            reason: "NaN/Inf in Zielwerten".into(),
            elapsed_s,
        };
    }
    SeedOutcome::Ok { row, elapsed_s }
}

pub fn trial_work_dir(base: &Path, round: u32, shard: u32, trial: u32) -> PathBuf {
    base.join(format!("round-{round}"))
        .join(format!("shard-{shard}"))
        .join(format!("trial-{trial}"))
}

pub fn mock_requested(cli_flag: bool) -> bool {
    cli_flag || std::env::var("MOCK_EVAL").ok().as_deref() == Some("1")
}
