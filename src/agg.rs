use crate::config::{AggSource, Objective, RepeatAggregation, Sense};
use anyhow::{bail, Result};

pub fn is_known_aggregator(agg: &str) -> bool {
    matches!(
        agg,
        "identity"
            | "eval"
            | "median"
            | "mean"
            | "min"
            | "max"
            | "best"
            | "worst"
            | "penalized-median"
            | "penalized_median"
            | "mean-std"
            | "mean_std"
            | "cvar"
            | "lower-bound"
            | "lower_bound"
    )
}

pub fn aggregate_column(
    values: &[f64],
    sense: Sense,
    agg: &str,
    param: f64,
    source: AggSource,
) -> Result<f64> {
    if values.is_empty() {
        bail!("keine Seed-Werte");
    }
    if values.iter().any(|v| !v.is_finite()) {
        bail!("NaN/Inf in Seed-Werten");
    }
    if source == AggSource::Eval || agg == "identity" || agg == "eval" {
        if values.len() != 1 {
            bail!(
                "identity/eval erwartet genau eine aggregierte Zeile (gefunden {})",
                values.len()
            );
        }
        return Ok(values[0]);
    }
    // `min`/`max` are literal raw min/max per §5.2 (no sense flip).
    if agg == "min" || agg == "max" {
        return reduce(values, agg, param);
    }

    let flip = sense == Sense::Min;
    let signed: Vec<f64> = if flip {
        values.iter().map(|v| -v).collect()
    } else {
        values.to_vec()
    };
    let reduced = reduce(&signed, agg, param)?;
    Ok(if flip { -reduced } else { reduced })
}

fn reduce(values: &[f64], agg: &str, param: f64) -> Result<f64> {
    let n = values.len() as f64;
    match agg {
        "median" => Ok(median(values)),
        "mean" => Ok(values.iter().sum::<f64>() / n),
        "min" => Ok(values.iter().copied().fold(f64::INFINITY, f64::min)),
        "max" => Ok(values.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        "best" => Ok(values.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
        "worst" => Ok(values.iter().copied().fold(f64::INFINITY, f64::min)),
        "penalized-median" | "penalized_median" => {
            let med = median(values);
            let worst = values.iter().copied().fold(f64::INFINITY, f64::min);
            Ok(med - param * (med - worst).abs())
        }
        "mean-std" | "mean_std" => {
            let mean = values.iter().sum::<f64>() / n;
            Ok(mean - param * stddev(values, mean))
        }
        "cvar" => {
            let mut s = values.to_vec();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let alpha = param.clamp(0.0, 1.0);
            let k = ((alpha * n).ceil() as usize).clamp(1, values.len());
            Ok(s[..k].iter().sum::<f64>() / k as f64)
        }
        "lower-bound" | "lower_bound" => {
            let mean = values.iter().sum::<f64>() / n;
            let sem = stddev(values, mean) / n.sqrt();
            Ok(mean - param * sem)
        }
        other => bail!("unbekannter Aggregator {other}"),
    }
}

fn median(values: &[f64]) -> f64 {
    let mut s = values.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    if n % 2 == 1 {
        s[n / 2]
    } else {
        0.5 * (s[n / 2 - 1] + s[n / 2])
    }
}

fn stddev(values: &[f64], mean: f64) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (values.len() as f64 - 1.0);
    var.sqrt()
}

pub fn aggregate_objectives(
    rows: &[Vec<f64>],
    objectives: &[Objective],
    cfg: &RepeatAggregation,
) -> Result<[f64; 2]> {
    if rows.is_empty() {
        bail!("keine CSV-Zeilen");
    }
    let mut out = [0.0; 2];
    for (i, obj) in objectives.iter().enumerate() {
        let col: Vec<f64> = rows.iter().map(|r| r[i]).collect();
        let (agg, param) = cfg
            .per_objective
            .get(&obj.name)
            .map(|o| (o.repeat_agg.as_str(), o.repeat_agg_param))
            .unwrap_or((cfg.repeat_agg.as_str(), cfg.repeat_agg_param));
        out[i] = aggregate_column(&col, obj.sense, agg, param, cfg.source)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Sense;

    #[test]
    fn min_sense_flips_penalized_median() {
        let seeds = [1.0, 2.0, 10.0];
        let maxed = aggregate_column(
            &seeds,
            Sense::Max,
            "penalized-median",
            0.5,
            AggSource::Pareo,
        )
        .unwrap();
        let mined = aggregate_column(
            &seeds,
            Sense::Min,
            "penalized-median",
            0.5,
            AggSource::Pareo,
        )
        .unwrap();
        // max: median 2 minus 0.5*|2-1| = 1.5
        assert!((maxed - 1.5).abs() < 1e-9);
        // min: internal flip → values -1,-2,-10; median -2; worst -10; reduced -2 - 0.5*8 = -6; flip back 6
        assert!((mined - 6.0).abs() < 1e-9);
        assert!(mined > maxed);
    }

    #[test]
    fn mean_std_min_adds_penalty() {
        let seeds = [1.0, 3.0];
        let mined =
            aggregate_column(&seeds, Sense::Min, "mean-std", 1.0, AggSource::Pareo).unwrap();
        let maxed =
            aggregate_column(&seeds, Sense::Max, "mean-std", 1.0, AggSource::Pareo).unwrap();
        assert!(mined > 2.0);
        assert!(maxed < 2.0);
    }

    #[test]
    fn identity_eval_passthrough() {
        let v = aggregate_column(&[4.2], Sense::Min, "identity", 0.5, AggSource::Eval).unwrap();
        assert_eq!(v, 4.2);
    }

    #[test]
    fn literal_min_max_ignore_sense() {
        let seeds = [1.0, 5.0, 3.0];
        assert_eq!(
            aggregate_column(&seeds, Sense::Min, "min", 0.5, AggSource::Pareo).unwrap(),
            1.0
        );
        assert_eq!(
            aggregate_column(&seeds, Sense::Max, "max", 0.5, AggSource::Pareo).unwrap(),
            5.0
        );
    }

    #[test]
    fn best_worst_are_sense_aware() {
        let seeds = [1.0, 5.0, 3.0];
        assert_eq!(
            aggregate_column(&seeds, Sense::Min, "best", 0.5, AggSource::Pareo).unwrap(),
            1.0
        );
        assert_eq!(
            aggregate_column(&seeds, Sense::Min, "worst", 0.5, AggSource::Pareo).unwrap(),
            5.0
        );
        assert_eq!(
            aggregate_column(&seeds, Sense::Max, "best", 0.5, AggSource::Pareo).unwrap(),
            5.0
        );
        assert_eq!(
            aggregate_column(&seeds, Sense::Max, "worst", 0.5, AggSource::Pareo).unwrap(),
            1.0
        );
    }
}
