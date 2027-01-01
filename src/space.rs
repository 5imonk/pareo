use crate::config::{Role, SearchSpec, Sense, SpecMode};
use anyhow::{bail, Result};
use rand::Rng;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct ResolvedParams {
    pub values: BTreeMap<String, String>,
    pub continuous: Vec<f64>,
    pub search_unit: Vec<f64>,
}

pub fn validate_spec(spec: &SearchSpec) -> Result<(), String> {
    match spec.mode {
        SpecMode::Fixed => {
            if spec.value.is_none() {
                return Err(format!("{}: fixed braucht value", spec.name));
            }
        }
        SpecMode::Range | SpecMode::LogRange | SpecMode::LogInt => {
            let lo = spec.lo.ok_or_else(|| format!("{}: lo fehlt", spec.name))?;
            let hi = spec.hi.ok_or_else(|| format!("{}: hi fehlt", spec.name))?;
            if lo.is_nan() || hi.is_nan() || lo >= hi {
                return Err(format!("{}: lo muss < hi sein", spec.name));
            }
            if matches!(spec.mode, SpecMode::LogRange | SpecMode::LogInt) && lo <= 0.0 {
                return Err(format!("{}: log-Modus braucht lo > 0", spec.name));
            }
            if let Some(step) = spec.step {
                if !step.is_finite() || step <= 0.0 {
                    return Err(format!("{}: step muss > 0 sein", spec.name));
                }
            }
            if spec.mode == SpecMode::LogInt && log_int_bounds(spec).is_none() {
                return Err(format!(
                    "{}: log_int-Gitter enthält keine ganze Zahl in [lo, hi]",
                    spec.name
                ));
            }
        }
        SpecMode::List => {
            if spec.values.as_ref().map(|v| v.is_empty()).unwrap_or(true) {
                return Err(format!("{}: list braucht values", spec.name));
            }
        }
        SpecMode::LogList => {
            let lo = spec.lo.ok_or_else(|| format!("{}: lo fehlt", spec.name))?;
            let hi = spec.hi.ok_or_else(|| format!("{}: hi fehlt", spec.name))?;
            let count = spec.count.unwrap_or(0);
            if !(lo > 0.0 && lo < hi) || count < 2 {
                return Err(format!(
                    "{}: log_list braucht lo>0, hi>lo, count≥2",
                    spec.name
                ));
            }
        }
    }
    if spec.role == Role::Fixed && spec.mode != SpecMode::Fixed && spec.value.is_none() {
        // fixed role may still declare a range; then value is required
        if spec.value.is_none() && spec.values.is_none() {
            return Err(format!("{}: role=fixed braucht value", spec.name));
        }
    }
    Ok(())
}

pub fn log_base(spec: &SearchSpec) -> u32 {
    spec.log_base.unwrap_or(2)
}

fn effective_log_base(spec: &SearchSpec) -> f64 {
    let base = log_base(spec) as f64;
    if base.is_finite() && base > 1.0 {
        base
    } else {
        2.0
    }
}

/// Integer bounds actually reachable for `log_int`: ceil(lo)..=floor(hi).
pub fn log_int_bounds(spec: &SearchSpec) -> Option<(i64, i64)> {
    let lo = spec.lo?;
    let hi = spec.hi?;
    if !lo.is_finite() || !hi.is_finite() || lo <= 0.0 || hi < lo {
        return None;
    }
    let low = lo.ceil();
    let high = hi.floor();
    if !low.is_finite() || !high.is_finite() || low > high {
        return None;
    }
    if low < i64::MIN as f64 || high > i64::MAX as f64 {
        return None;
    }
    Some((low as i64, high as i64))
}

pub fn log_int_grid(spec: &SearchSpec) -> Vec<i64> {
    match log_int_bounds(spec) {
        Some((lo, hi)) => (lo..=hi).collect(),
        None => Vec::new(),
    }
}

fn decode_log_int_value(spec: &SearchSpec, u: f64) -> Result<i64> {
    let (low, high) = log_int_bounds(spec)
        .ok_or_else(|| anyhow::anyhow!("leeres log_int-Gitter {}", spec.name))?;
    if low == high {
        return Ok(low);
    }
    let base = effective_log_base(spec);
    let u = u.clamp(0.0, 1.0);
    let log_span = (high as f64 / low as f64).log(base);
    let x = low as f64 * base.powf(u * log_span);
    Ok((x.round() as i64).clamp(low, high))
}

fn encode_log_int_value(spec: &SearchSpec, v: f64) -> Result<f64> {
    let (low, high) = log_int_bounds(spec)
        .ok_or_else(|| anyhow::anyhow!("leeres log_int-Gitter {}", spec.name))?;
    if low == high {
        return Ok(0.0);
    }
    let base = effective_log_base(spec);
    let v = v.clamp(low as f64, high as f64);
    let t = (v / low as f64).log(base) / (high as f64 / low as f64).log(base);
    Ok(t.clamp(0.0, 1.0))
}

/// Number of steps (`n`) for a `range` with `step`: values are `lo + k*step`,
/// `k in 0..=n`, with the last value still inside `[lo, hi]`.
fn range_step_grid(spec: &SearchSpec) -> Option<(f64, usize)> {
    let lo = spec.lo?;
    let hi = spec.hi?;
    let step = spec.step?;
    if !lo.is_finite() || !hi.is_finite() || hi < lo || !step.is_finite() || step <= 0.0 {
        return None;
    }
    let q = (hi - lo) / step;
    if !q.is_finite() || q < 0.0 || q >= usize::MAX as f64 {
        return None;
    }
    let value_tol = 16.0 * f64::EPSILON * lo.abs().max(hi.abs()).max(1.0);
    let limit = hi + value_tol;
    let mut n = q.floor() as usize;
    while n > 0 && lo + n as f64 * step > limit {
        n -= 1;
    }
    if n < usize::MAX && lo + (n + 1) as f64 * step <= limit {
        n += 1;
    }
    Some((lo, n))
}

pub fn log_list_grid(spec: &SearchSpec) -> Vec<f64> {
    let lo = spec.lo.unwrap_or(1.0);
    let hi = spec.hi.unwrap_or(lo);
    let count = spec.count.unwrap_or(2).max(2) as usize;
    (0..count)
        .map(|i| {
            let t = i as f64 / (count - 1) as f64;
            lo * (hi / lo).powf(t)
        })
        .collect()
}

/// Diagnose collapsed or unexpectedly thinned grids in `validate-space`.
pub fn grid_warnings(spec: &SearchSpec) -> Vec<String> {
    let mut out = Vec::new();
    match spec.mode {
        SpecMode::Range => {
            if let (Some(lo), Some(hi), Some(step)) = (spec.lo, spec.hi, spec.step) {
                if lo.is_finite() && hi.is_finite() && step.is_finite() && step > 0.0 && hi > lo {
                    if let Some((_, n)) = range_step_grid(spec) {
                        if n == 0 {
                            out.push(format!(
                                "{}: kollabiertes range-step-Gitter: nur {} erreichbar",
                                spec.name,
                                canonical_float(lo)
                            ));
                        } else {
                            let last = lo + n as f64 * step;
                            let tol = 1e-9 * (hi - lo).abs().max(step);
                            if (last - hi).abs() > tol {
                                out.push(format!(
                                    "{}: range mit step {} ist ausgedünnt: hi {} liegt nicht auf dem Raster, letzter erreichbarer Wert ist {}",
                                    spec.name,
                                    canonical_float(step),
                                    canonical_float(hi),
                                    canonical_float(last)
                                ));
                            }
                        }
                    }
                }
            }
        }
        SpecMode::LogInt => {
            if let (Some(lo), Some(hi)) = (spec.lo, spec.hi) {
                if lo.is_finite() && hi.is_finite() && lo > 0.0 && hi > lo {
                    if let Some((low, high)) = log_int_bounds(spec) {
                        if low == high {
                            out.push(format!(
                                "{}: kollabiertes log_int-Gitter: nur {} erreichbar",
                                spec.name, low
                            ));
                        } else if (lo - low as f64).abs() > 1e-9 || (hi - high as f64).abs() > 1e-9
                        {
                            out.push(format!(
                                "{}: log_int-Grenzen {}..{} werden auf ganze Zahlen {}..{} abgebildet",
                                spec.name,
                                canonical_float(lo),
                                canonical_float(hi),
                                low,
                                high
                            ));
                        }
                    }
                }
            }
        }
        SpecMode::List => {
            if let Some(values) = &spec.values {
                let mut seen = std::collections::BTreeSet::new();
                let mut duplicates = 0usize;
                for value in values {
                    if !seen.insert(json_to_string(value)) {
                        duplicates += 1;
                    }
                }
                if duplicates > 0 {
                    out.push(format!(
                        "{}: list enthält {} doppelte Werte ({} eindeutige von {})",
                        spec.name,
                        duplicates,
                        seen.len(),
                        values.len()
                    ));
                }
                if seen.len() == 1 {
                    out.push(format!(
                        "{}: kollabiertes list-Gitter: nur ein eindeutiger Wert erreichbar",
                        spec.name
                    ));
                }
            }
        }
        SpecMode::LogList => {
            if let (Some(lo), Some(hi), Some(count)) = (spec.lo, spec.hi, spec.count) {
                if lo.is_finite() && hi.is_finite() && lo > 0.0 && hi > lo && count >= 2 {
                    let grid = log_list_grid(spec);
                    let distinct = grid
                        .iter()
                        .map(|v| v.to_bits())
                        .collect::<std::collections::BTreeSet<_>>()
                        .len();
                    if distinct < grid.len() {
                        out.push(format!(
                            "{}: log_list ist ausgedünnt: count {} ergibt nur {} unterschiedliche Gitterpunkte",
                            spec.name,
                            count,
                            distinct
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    out
}

pub fn is_continuous(spec: &SearchSpec) -> bool {
    spec.role == Role::Search
        && matches!(
            spec.mode,
            SpecMode::Range | SpecMode::LogRange | SpecMode::LogInt | SpecMode::LogList
        )
}

pub fn continuous_specs(specs: &[SearchSpec]) -> Vec<&SearchSpec> {
    specs.iter().filter(|s| is_continuous(s)).collect()
}

pub fn search_specs(specs: &[SearchSpec]) -> Vec<&SearchSpec> {
    specs.iter().filter(|s| s.role == Role::Search).collect()
}

pub fn json_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn canonical_float(v: f64) -> String {
    if (v - v.round()).abs() < 1e-12 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        format!("{:.12}", v)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

pub fn decode_unit(specs: &[SearchSpec], unit: &[f64]) -> Result<ResolvedParams> {
    let search: Vec<&SearchSpec> = search_specs(specs);
    if unit.len() != search.len() {
        bail!(
            "unit-Vektor Länge {} ≠ search-Dims {}",
            unit.len(),
            search.len()
        );
    }
    let mut values = BTreeMap::new();
    for spec in specs {
        if spec.role == Role::Fixed {
            let v = spec
                .value
                .as_ref()
                .map(json_to_string)
                .or_else(|| {
                    spec.values
                        .as_ref()
                        .and_then(|vs| vs.first())
                        .map(json_to_string)
                })
                .unwrap_or_default();
            values.insert(spec.name.clone(), v);
        }
    }
    let mut continuous = Vec::new();
    for (spec, &u) in search.iter().zip(unit.iter()) {
        let u = u.clamp(0.0, 1.0);
        let decoded = decode_one(spec, u)?;
        if is_continuous(spec) {
            continuous.push(encode_continuous(spec, &decoded)?);
        }
        values.insert(spec.name.clone(), decoded);
    }
    Ok(ResolvedParams {
        values,
        continuous,
        search_unit: unit.to_vec(),
    })
}

fn decode_one(spec: &SearchSpec, u: f64) -> Result<String> {
    match spec.mode {
        SpecMode::Fixed => Ok(spec.value.as_ref().map(json_to_string).unwrap_or_default()),
        SpecMode::Range => {
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            let mut v = lo + u.clamp(0.0, 1.0) * (hi - lo);
            if let Some(step) = spec.step {
                if step > 0.0 {
                    let (grid_lo, n) = range_step_grid(spec).ok_or_else(|| {
                        anyhow::anyhow!("ungültiges range-step-Gitter {}", spec.name)
                    })?;
                    let k = if n == 0 {
                        0
                    } else {
                        ((u.clamp(0.0, 1.0) * n as f64).round() as usize).min(n)
                    };
                    v = (grid_lo + k as f64 * step).min(hi).max(lo);
                    if v < lo - 1e-12 || v > hi + 1e-12 {
                        bail!("snap reject {}", spec.name);
                    }
                    v = v.clamp(lo, hi);
                }
            }
            Ok(canonical_float(v))
        }
        SpecMode::LogRange => {
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            let v = lo * (hi / lo).powf(u);
            Ok(canonical_float(v))
        }
        SpecMode::LogInt => {
            let v = decode_log_int_value(spec, u)?;
            Ok(v.to_string())
        }
        SpecMode::LogList => {
            let grid = log_list_grid(spec);
            if grid.is_empty() {
                bail!("leeres log_list-Gitter {}", spec.name);
            }
            let idx = if grid.len() <= 1 {
                0
            } else {
                (u.clamp(0.0, 1.0) * (grid.len() - 1) as f64).round() as usize
            };
            Ok(canonical_float(grid[idx.min(grid.len() - 1)]))
        }
        SpecMode::List => {
            let values = spec.values.as_ref().unwrap();
            let idx = ((u * (values.len() as f64 - 1e-12)).floor() as usize).min(values.len() - 1);
            Ok(json_to_string(&values[idx]))
        }
    }
}

fn encode_continuous(spec: &SearchSpec, raw: &str) -> Result<f64> {
    let v: f64 = raw.parse().unwrap_or(0.0);
    match spec.mode {
        SpecMode::Range => {
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            if let Some(step) = spec.step {
                if step > 0.0 {
                    let (grid_lo, n) = range_step_grid(spec).ok_or_else(|| {
                        anyhow::anyhow!("ungültiges range-step-Gitter {}", spec.name)
                    })?;
                    if n == 0 {
                        return Ok(0.0);
                    }
                    let k = ((v - grid_lo) / step).round().clamp(0.0, n as f64);
                    return Ok((k / n as f64).clamp(0.0, 1.0));
                }
            }
            Ok(((v - lo) / (hi - lo)).clamp(0.0, 1.0))
        }
        SpecMode::LogRange => {
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            Ok(((v / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0))
        }
        SpecMode::LogList => {
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            Ok(((v / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0))
        }
        SpecMode::LogInt => encode_log_int_value(spec, v),
        _ => Ok(0.0),
    }
}

pub fn encode_params(specs: &[SearchSpec], values: &BTreeMap<String, String>) -> Result<Vec<f64>> {
    let mut unit = Vec::new();
    for spec in search_specs(specs) {
        let raw = values.get(&spec.name).cloned().unwrap_or_default();
        unit.push(encode_one(spec, &raw)?);
    }
    Ok(unit)
}

fn encode_one(spec: &SearchSpec, raw: &str) -> Result<f64> {
    match spec.mode {
        SpecMode::List => {
            let values = spec.values.as_ref().unwrap();
            let idx = values
                .iter()
                .position(|v| json_to_string(v) == raw)
                .unwrap_or(0);
            if values.len() <= 1 {
                Ok(0.0)
            } else {
                Ok(idx as f64 / (values.len() - 1) as f64)
            }
        }
        _ => encode_continuous(spec, raw),
    }
}

pub fn validate_params(specs: &[SearchSpec], values: &BTreeMap<String, String>) -> Result<()> {
    for spec in specs {
        let raw = values
            .get(&spec.name)
            .ok_or_else(|| anyhow::anyhow!("fehlender Parameter {}", spec.name))?;
        match spec.mode {
            SpecMode::Fixed => {
                if spec.role == Role::Fixed {
                    if let Some(v) = &spec.value {
                        if json_to_string(v) != *raw {
                            bail!("fixed {} weicht ab", spec.name);
                        }
                    }
                }
            }
            SpecMode::Range => {
                let v: f64 = raw.parse()?;
                let lo = spec.lo.unwrap();
                let hi = spec.hi.unwrap();
                if v < lo - 1e-9 || v > hi + 1e-9 {
                    bail!("{} außerhalb [{lo},{hi}]", spec.name);
                }
                if let Some(step) = spec.step {
                    if step > 0.0 {
                        let (grid_lo, n) = range_step_grid(spec).ok_or_else(|| {
                            anyhow::anyhow!("ungültiges range-step-Gitter {}", spec.name)
                        })?;
                        let k = ((v - grid_lo) / step).round();
                        let snapped = grid_lo + k * step;
                        let tol = 1e-9 * snapped.abs().max(1.0);
                        if k < 0.0 || k > n as f64 || (v - snapped).abs() > tol {
                            bail!("{} nicht auf step-Raster", spec.name);
                        }
                    }
                }
            }
            SpecMode::LogRange => {
                let v: f64 = raw.parse()?;
                if v < spec.lo.unwrap() - 1e-12 || v > spec.hi.unwrap() + 1e-12 {
                    bail!("{} außerhalb log_range", spec.name);
                }
            }
            SpecMode::LogInt => {
                let v: i64 = raw.parse()?;
                let (low, high) = log_int_bounds(spec)
                    .ok_or_else(|| anyhow::anyhow!("leeres log_int-Gitter {}", spec.name))?;
                if v < low || v > high {
                    bail!("{} außerhalb [{low},{high}]", spec.name);
                }
            }
            SpecMode::LogList => {
                let v: f64 = raw.parse()?;
                if !log_list_grid(spec).iter().any(|g| (g - v).abs() < 1e-9) {
                    bail!("{} nicht auf log_list-Gitter", spec.name);
                }
            }
            SpecMode::List => {
                let ok = spec
                    .values
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|x| json_to_string(x) == *raw);
                if !ok {
                    bail!("{} nicht in list", spec.name);
                }
            }
        }
    }
    Ok(())
}

pub fn sample_unit(n_search: usize, rng: &mut impl Rng) -> Vec<f64> {
    (0..n_search).map(|_| rng.gen::<f64>()).collect()
}

pub fn param_hash(
    space_version: &str,
    dataset_fingerprint: &str,
    specs: &[SearchSpec],
    values: &BTreeMap<String, String>,
    eval_identity: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(space_version.as_bytes());
    hasher.update(b"\n");
    hasher.update(dataset_fingerprint.as_bytes());
    hasher.update(b"\n");
    let mut names: Vec<&SearchSpec> = specs.iter().collect();
    names.sort_by(|a, b| a.name.cmp(&b.name));
    hasher.update(b"fixed:");
    for spec in names.iter().filter(|s| s.role == Role::Fixed) {
        hasher.update(spec.name.as_bytes());
        hasher.update(b"=");
        hasher.update(
            values
                .get(&spec.name)
                .map(|s| s.as_str())
                .unwrap_or("")
                .as_bytes(),
        );
        hasher.update(b";");
    }
    hasher.update(b"\nsearch:");
    for spec in names.iter().filter(|s| s.role == Role::Search) {
        hasher.update(spec.name.as_bytes());
        hasher.update(b"=");
        let raw = values.get(&spec.name).map(|s| s.as_str()).unwrap_or("");
        let canon = canonicalize_value(spec, raw);
        hasher.update(canon.as_bytes());
        hasher.update(b";");
    }
    hasher.update(b"\n");
    hasher.update(eval_identity.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn canonicalize_value(spec: &SearchSpec, raw: &str) -> String {
    match spec.mode {
        SpecMode::Range | SpecMode::LogRange | SpecMode::LogList => raw
            .parse::<f64>()
            .map(canonical_float)
            .unwrap_or_else(|_| raw.to_string()),
        SpecMode::LogInt => raw
            .parse::<i64>()
            .map(|v| v.to_string())
            .unwrap_or_else(|_| raw.to_string()),
        _ => raw.to_string(),
    }
}

pub fn n_search_dims(specs: &[SearchSpec]) -> usize {
    search_specs(specs).len()
}

pub fn n_continuous_dims(specs: &[SearchSpec]) -> usize {
    continuous_specs(specs).len()
}

pub fn is_list_search(spec: &SearchSpec) -> bool {
    spec.role == Role::Search && spec.mode == SpecMode::List
}

pub fn list_search_specs(specs: &[SearchSpec]) -> Vec<&SearchSpec> {
    specs.iter().filter(|s| is_list_search(s)).collect()
}

pub fn list_canonical_values(spec: &SearchSpec) -> Vec<String> {
    spec.values
        .as_ref()
        .map(|vals| vals.iter().map(json_to_string).collect())
        .unwrap_or_default()
}

/// Restrict decoded `list` values to the region's bound subset.
pub fn apply_bound_lists(
    specs: &[SearchSpec],
    values: &mut BTreeMap<String, String>,
    bound_lists: &BTreeMap<String, Vec<String>>,
    rng: &mut impl Rng,
) {
    if bound_lists.is_empty() {
        return;
    }
    for spec in list_search_specs(specs) {
        let Some(allowed) = bound_lists.get(&spec.name) else {
            continue;
        };
        if allowed.is_empty() {
            continue;
        }
        let pick = if allowed.len() == 1 {
            allowed[0].clone()
        } else {
            let idx = rng.gen_range(0..allowed.len());
            allowed[idx].clone()
        };
        values.insert(spec.name.clone(), pick);
    }
}

/// Sense is unused here; kept for API symmetry with aggregation callers.
#[allow(dead_code)]
fn _sense_marker(_: Sense) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Role, SearchSpec, SpecMode};
    use serde_json::json;

    fn spec_log_int(base: u32) -> SearchSpec {
        SearchSpec {
            name: "k".into(),
            role: Role::Search,
            mode: SpecMode::LogInt,
            lo: Some(32.0),
            hi: Some(512.0),
            step: None,
            value: None,
            values: None,
            count: None,
            log_base: Some(base),
        }
    }

    #[test]
    fn log2_int_grid_reaches_every_integer() {
        let spec = spec_log_int(2);
        let g = log_int_grid(&spec);
        assert_eq!(g.len(), 512 - 32 + 1);
        assert_eq!(g.first(), Some(&32));
        assert_eq!(g.last(), Some(&512));
        for v in 32..=512 {
            assert!(g.contains(&v), "missing {v}");
            let u = encode_one(&spec, &v.to_string()).unwrap();
            let decoded = decode_one(&spec, u).unwrap();
            assert_eq!(decoded, v.to_string(), "roundtrip failed for {v}");
        }
    }

    #[test]
    fn log10_int_grid_also_reaches_every_integer() {
        let mut s = spec_log_int(10);
        s.lo = Some(10.0);
        s.hi = Some(1000.0);
        let g = log_int_grid(&s);
        assert_eq!(g.len(), 1000 - 10 + 1);
        assert_eq!(g.first(), Some(&10));
        assert_eq!(g.last(), Some(&1000));
        for v in [11, 42, 99, 101, 500, 999] {
            let u = encode_one(&s, &v.to_string()).unwrap();
            assert_eq!(decode_one(&s, u).unwrap(), v.to_string());
        }
        let h = param_hash(
            "2",
            "mock:s",
            &[s.clone()],
            &BTreeMap::from([("k".to_string(), "500".to_string())]),
            "n_repeats=1",
        );
        assert_eq!(h.len(), 64);
    }

    #[test]
    fn log_int_decodes_all_integers_from_unit_samples() {
        let mut s = spec_log_int(2);
        s.lo = Some(250.0);
        s.hi = Some(500.0);
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..=20_000 {
            let u = i as f64 / 20_000.0;
            seen.insert(decode_one(&s, u).unwrap().parse::<i64>().unwrap());
        }
        assert_eq!(seen.len(), 251, "not all integers reached: {seen:?}");
        assert_eq!(decode_one(&s, 0.0).unwrap(), "250");
        assert_eq!(decode_one(&s, 1.0).unwrap(), "500");
        assert!(validate_params(
            &[s.clone()],
            &BTreeMap::from([("k".to_string(), "333".to_string())])
        )
        .is_ok());
    }

    #[test]
    fn log_int_rejects_values_outside_declared_bounds() {
        let s = spec_log_int(2);
        assert!(validate_params(
            &[s],
            &BTreeMap::from([("k".to_string(), "513".to_string())])
        )
        .is_err());
    }

    #[test]
    fn range_step_reaches_last_grid_point_when_hi_is_not_aligned() {
        let spec = SearchSpec {
            name: "x".into(),
            role: Role::Search,
            mode: SpecMode::Range,
            lo: Some(0.0),
            hi: Some(1.0),
            step: Some(0.4),
            value: None,
            values: None,
            count: None,
            log_base: None,
        };
        assert_eq!(decode_one(&spec, 0.0).unwrap(), "0");
        assert_eq!(decode_one(&spec, 0.5).unwrap(), "0.4");
        assert_eq!(decode_one(&spec, 1.0).unwrap(), "0.8");
        for v in ["0", "0.4", "0.8"] {
            let u = encode_one(&spec, v).unwrap();
            assert_eq!(decode_one(&spec, u).unwrap(), v);
            assert!(validate_params(
                &[spec.clone()],
                &BTreeMap::from([("x".to_string(), v.to_string())])
            )
            .is_ok());
        }
        assert!(validate_params(
            &[spec],
            &BTreeMap::from([("x".to_string(), "0.5".to_string())])
        )
        .is_err());
    }

    #[test]
    fn log_list_keeps_declared_count_points() {
        let spec = SearchSpec {
            name: "x".into(),
            role: Role::Search,
            mode: SpecMode::LogList,
            lo: Some(1.0),
            hi: Some(1000.0),
            step: None,
            value: None,
            values: None,
            count: Some(4),
            log_base: None,
        };
        let g = log_list_grid(&spec);
        assert_eq!(g.len(), 4);
        assert!((g[0] - 1.0).abs() < 1e-12);
        assert!((g[1] - 10.0).abs() < 1e-9);
        assert!((g[2] - 100.0).abs() < 1e-9);
        assert!((g[3] - 1000.0).abs() < 1e-12);
        assert_eq!(decode_one(&spec, 0.0).unwrap(), "1");
        assert_eq!(decode_one(&spec, 0.5).unwrap(), "100");
        assert_eq!(decode_one(&spec, 1.0).unwrap(), "1000");
    }

    #[test]
    fn log_range_maps_endpoints() {
        let spec = SearchSpec {
            name: "x".into(),
            role: Role::Search,
            mode: SpecMode::LogRange,
            lo: Some(1.0),
            hi: Some(100.0),
            step: None,
            value: None,
            values: None,
            count: None,
            log_base: Some(10),
        };
        let a = decode_one(&spec, 0.0).unwrap();
        let b = decode_one(&spec, 1.0).unwrap();
        assert!((a.parse::<f64>().unwrap() - 1.0).abs() < 1e-9);
        assert!((b.parse::<f64>().unwrap() - 100.0).abs() < 1e-6);
    }

    #[test]
    fn hash_stable_and_changes_with_fixed() {
        let specs = vec![
            SearchSpec {
                name: "x".into(),
                role: Role::Search,
                mode: SpecMode::Range,
                lo: Some(0.0),
                hi: Some(1.0),
                step: None,
                value: None,
                values: None,
                count: None,
                log_base: None,
            },
            SearchSpec {
                name: "tag".into(),
                role: Role::Fixed,
                mode: SpecMode::Fixed,
                lo: None,
                hi: None,
                step: None,
                value: Some(json!("a")),
                values: None,
                count: None,
                log_base: None,
            },
        ];
        let mut vals = BTreeMap::new();
        vals.insert("x".into(), "0.5".into());
        vals.insert("tag".into(), "a".into());
        let h1 = param_hash("1", "mock:s", &specs, &vals, "n_repeats=1");
        let h2 = param_hash("1", "mock:s", &specs, &vals, "n_repeats=1");
        assert_eq!(h1, h2);
        vals.insert("tag".into(), "b".into());
        let h3 = param_hash("1", "mock:s", &specs, &vals, "n_repeats=1");
        assert_ne!(h1, h3);
    }

    #[test]
    fn decode_list_and_range() {
        let specs = vec![
            SearchSpec {
                name: "x".into(),
                role: Role::Search,
                mode: SpecMode::Range,
                lo: Some(0.0),
                hi: Some(10.0),
                step: None,
                value: None,
                values: None,
                count: None,
                log_base: None,
            },
            SearchSpec {
                name: "algo".into(),
                role: Role::Search,
                mode: SpecMode::List,
                lo: None,
                hi: None,
                step: None,
                value: None,
                values: Some(vec![json!("a"), json!("b")]),
                count: None,
                log_base: None,
            },
        ];
        let p = decode_unit(&specs, &[0.0, 0.9]).unwrap();
        assert_eq!(p.values["x"], "0");
        assert_eq!(p.values["algo"], "b");
        assert_eq!(p.continuous.len(), 1);
    }
}
