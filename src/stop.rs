use crate::config::StopConfig;

#[derive(Debug, Clone, Default)]
pub struct StopInput {
    pub round_index: u32,
    pub n_ok: u32,
    pub hv: Option<f64>,
    pub hv_prev: Option<f64>,
    pub hv_stall_rounds: u32,
    pub compute_s: f64,
    pub wall_s: f64,
    pub hv_scale_ok: bool,
}

#[derive(Debug, Clone, Default)]
pub struct StopDecision {
    pub stop_recommended: bool,
    pub reasons: Vec<String>,
}

pub fn evaluate_stop(cfg: &StopConfig, input: &StopInput) -> StopDecision {
    let mut reasons = Vec::new();
    if let Some(max_rounds) = cfg.max_rounds {
        if input.round_index + 1 >= max_rounds {
            reasons.push("max_rounds".into());
        }
    }
    if let Some(max_evals) = cfg.max_evals {
        if input.n_ok >= max_evals {
            reasons.push("max_evals".into());
        }
    }
    if let Some(budget) = cfg.compute_budget_s {
        if input.compute_s >= budget {
            reasons.push("compute_budget_s".into());
        }
    }
    if let Some(budget) = cfg.wall_budget_s {
        if input.wall_s >= budget {
            reasons.push("wall_budget_s".into());
        }
    }
    let hv_ready = input.n_ok >= 5 && input.hv_scale_ok;
    if hv_ready {
        if let (Some(hv), Some(prev)) = (input.hv, input.hv_prev) {
            // Relative HV gain is undefined for a non-positive previous HV;
            // in that case no hv_eps/hv_patience reason is derived from it.
            if prev > 0.0 {
                let rel = (hv - prev) / prev;
                let below = match cfg.hv_eps {
                    Some(eps) => rel < eps,
                    None => rel <= 0.0,
                };
                if below {
                    match cfg.hv_patience {
                        Some(pat) => {
                            if input.hv_stall_rounds >= pat {
                                reasons.push("hv_patience".into());
                            }
                        }
                        None => {
                            if cfg.hv_eps.is_some() {
                                reasons.push("hv_eps".into());
                            }
                        }
                    }
                }
            }
        } else if let Some(pat) = cfg.hv_patience {
            // No previous HV yet: only an existing persisted stall can stop.
            if input.hv_stall_rounds >= pat {
                reasons.push("hv_patience".into());
            }
        }
    }
    StopDecision {
        stop_recommended: !reasons.is_empty(),
        reasons,
    }
}

pub fn hv_relative_gain(hv: f64, prev: f64) -> Option<f64> {
    if prev > 0.0 {
        Some((hv - prev) / prev)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_rounds_triggers() {
        let cfg = StopConfig {
            max_rounds: Some(2),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                round_index: 1,
                n_ok: 10,
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(d.stop_recommended);
        assert!(d.reasons.iter().any(|r| r == "max_rounds"));
    }

    #[test]
    fn hv_eps_inactive_below_five_ok() {
        let cfg = StopConfig {
            hv_eps: Some(0.01),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                n_ok: 3,
                hv: Some(1.0),
                hv_prev: Some(1.0),
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(!d.reasons.iter().any(|r| r == "hv_eps"));
    }

    #[test]
    fn compute_budget_triggers() {
        let cfg = StopConfig {
            compute_budget_s: Some(10.0),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                compute_s: 10.5,
                ..StopInput::default()
            },
        );
        assert!(d.reasons.iter().any(|r| r == "compute_budget_s"));
    }

    #[test]
    fn hv_eps_without_patience_stops_immediately() {
        let cfg = StopConfig {
            hv_eps: Some(0.01),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                n_ok: 10,
                hv: Some(1.0),
                hv_prev: Some(1.0),
                hv_stall_rounds: 1,
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(d.reasons.iter().any(|r| r == "hv_eps"));
    }

    #[test]
    fn hv_patience_waits_for_threshold() {
        let cfg = StopConfig {
            hv_eps: Some(0.01),
            hv_patience: Some(2),
            ..StopConfig::default()
        };
        let one = evaluate_stop(
            &cfg,
            &StopInput {
                n_ok: 10,
                hv: Some(1.0),
                hv_prev: Some(1.0),
                hv_stall_rounds: 1,
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(!one.stop_recommended);
        let two = evaluate_stop(
            &cfg,
            &StopInput {
                n_ok: 10,
                hv: Some(1.0),
                hv_prev: Some(1.0),
                hv_stall_rounds: 2,
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(two.reasons.iter().any(|r| r == "hv_patience"));
    }

    #[test]
    fn hv_patience_without_eps_treats_zero_gain_as_stall() {
        let cfg = StopConfig {
            hv_patience: Some(1),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                n_ok: 10,
                hv: Some(1.0),
                hv_prev: Some(1.0),
                hv_stall_rounds: 1,
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(d.reasons.iter().any(|r| r == "hv_patience"));
    }

    #[test]
    fn non_positive_previous_hv_does_not_trigger_hv_stop() {
        let cfg = StopConfig {
            hv_eps: Some(0.01),
            hv_patience: Some(1),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                n_ok: 10,
                hv: Some(0.0),
                hv_prev: Some(0.0),
                hv_stall_rounds: 3,
                hv_scale_ok: true,
                ..StopInput::default()
            },
        );
        assert!(!d.stop_recommended, "{d:?}");
    }

    #[test]
    fn wall_budget_triggers() {
        let cfg = StopConfig {
            wall_budget_s: Some(120.0),
            ..StopConfig::default()
        };
        let d = evaluate_stop(
            &cfg,
            &StopInput {
                wall_s: 121.0,
                ..StopInput::default()
            },
        );
        assert!(d.reasons.iter().any(|r| r == "wall_budget_s"));
    }
}
