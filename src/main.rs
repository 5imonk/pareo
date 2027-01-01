use anyhow::Result;
use clap::{Parser, Subcommand};
use pareo::orchestrator::{
    merge_round_with_start, plan_round, rollback_from_round, run_baseline, run_local, run_shard,
    validate_space,
};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "pareo", about = "Regionsbasierte 2-Ziel-Pareto-Suche")]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Schema, Timing, Hash-Felder und Eval-Args prüfen (ohne Pflicht-Probe)
    ValidateSpace {
        #[arg(long)]
        scenario: PathBuf,
        #[arg(long, default_value_t = false)]
        probe: bool,
        #[arg(long, default_value_t = false)]
        mock_eval: bool,
    },
    /// Regionen für Runde k planen
    PlanRound {
        #[arg(long)]
        scenario: PathBuf,
        #[arg(long, default_value = "out")]
        out_dir: PathBuf,
        #[arg(long)]
        round_index: u32,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, default_value_t = false)]
        recover_from_archive: bool,
        /// Restore merged state of round k, then plan round_index (must be k+1)
        #[arg(long)]
        from_round: Option<u32>,
        #[arg(long, default_value_t = false)]
        mock_eval: bool,
    },
    /// Eine Region / einen Shard auswerten
    RunShard {
        #[arg(long)]
        scenario: PathBuf,
        #[arg(long, default_value = "out")]
        out_dir: PathBuf,
        #[arg(long)]
        round_index: u32,
        #[arg(long)]
        shard_index: u32,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, default_value_t = false)]
        mock_eval: bool,
    },
    /// Shards mergen, Front und next_regions schreiben
    MergeRound {
        #[arg(long)]
        scenario: PathBuf,
        #[arg(long, default_value = "out")]
        out_dir: PathBuf,
        #[arg(long)]
        round_index: u32,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, default_value_t = false)]
        mock_eval: bool,
        /// Workflow-/Rundenstart (Unix-Sekunden) für round_wall_s
        #[arg(long)]
        round_start_unix_s: Option<f64>,
    },
    /// Lokale Schleife über plan/run/merge
    RunLocal {
        #[arg(long)]
        scenario: PathBuf,
        #[arg(long, default_value = "out")]
        out_dir: PathBuf,
        #[arg(long, default_value_t = 2)]
        rounds: u32,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, default_value_t = false)]
        mock_eval: bool,
    },
    /// Globales LHS- oder Sobol-Design bei festem Eval-Budget
    RunBaseline {
        #[arg(long)]
        scenario: PathBuf,
        #[arg(long, default_value = "out")]
        out_dir: PathBuf,
        #[arg(long)]
        budget: u32,
        #[arg(long, default_value = "lhs")]
        sampler: String,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, default_value_t = false)]
        mock_eval: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Command::ValidateSpace {
            scenario,
            probe,
            mock_eval,
        } => {
            validate_space(&scenario, probe, mock_eval)?;
        }
        Command::PlanRound {
            scenario,
            out_dir,
            round_index,
            seed,
            recover_from_archive,
            from_round,
            mock_eval,
        } => {
            if recover_from_archive && from_round.is_some() {
                anyhow::bail!("--from-round und --recover-from-archive schließen sich aus");
            }
            if let Some(k) = from_round {
                if round_index != k + 1 {
                    anyhow::bail!("--from-round {k} verlangt --round-index {}", k + 1);
                }
                rollback_from_round(&scenario, &out_dir, k, mock_eval)?;
            }
            plan_round(
                &scenario,
                &out_dir,
                round_index,
                seed,
                recover_from_archive,
                mock_eval,
            )?;
        }
        Command::RunShard {
            scenario,
            out_dir,
            round_index,
            shard_index,
            seed,
            mock_eval,
        } => {
            run_shard(
                &scenario,
                &out_dir,
                round_index,
                shard_index,
                seed,
                mock_eval,
            )?;
        }
        Command::MergeRound {
            scenario,
            out_dir,
            round_index,
            seed,
            mock_eval,
            round_start_unix_s,
        } => {
            merge_round_with_start(
                &scenario,
                &out_dir,
                round_index,
                seed,
                mock_eval,
                round_start_unix_s,
            )?;
        }
        Command::RunLocal {
            scenario,
            out_dir,
            rounds,
            seed,
            mock_eval,
        } => {
            run_local(&scenario, &out_dir, rounds, seed, mock_eval)?;
        }
        Command::RunBaseline {
            scenario,
            out_dir,
            budget,
            sampler,
            seed,
            mock_eval,
        } => {
            run_baseline(&scenario, &out_dir, budget, seed, mock_eval, &sampler)?;
        }
    }
    Ok(())
}
