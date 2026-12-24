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

pub fn log_int_grid(spec: &SearchSpec) -> Vec<i64> {
    let lo = spec.lo.unwrap_or(1.0);
    let hi = spec.hi.unwrap_or(lo);
    let base = log_base(spec) as f64;
    let mut out = Vec::new();
    let start = lo.log(base).ceil() as i32 - 1;
    let end = hi.log(base).floor() as i32 + 1;
    for exp in start..=end {
        let v = base.powi(exp).round() as i64;
        if v as f64 >= lo - 1e-12
            && v as f64 <= hi + 1e-12
            && v > 0
            && out.last().copied() != Some(v)
        {
            out.push(v);
        }
    }
    if out.is_empty() {
        let snapped = lo.round() as i64;
        if snapped as f64 >= lo && snapped as f64 <= hi {
            out.push(snapped);
        }
    }
    out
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

fn json_to_string(v: &Value) -> String {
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
            let mut v = lo + u * (hi - lo);
            if let Some(step) = spec.step {
                if step > 0.0 {
                    v = lo + ((v - lo) / step).round() * step;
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
            let grid = log_int_grid(spec);
            if grid.is_empty() {
                bail!("leeres log_int-Gitter {}", spec.name);
            }
            let idx = ((u * (grid.len() as f64 - 1e-12)).floor() as usize).min(grid.len() - 1);
            let v = grid[idx];
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            if (v as f64) < lo - 1e-9 || (v as f64) > hi + 1e-9 {
                bail!("snap reject {}", spec.name);
            }
            Ok(v.to_string())
        }
        SpecMode::LogList => {
            let grid = log_list_grid(spec);
            let idx = ((u * (grid.len() as f64 - 1e-12)).floor() as usize).min(grid.len() - 1);
            Ok(canonical_float(grid[idx]))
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
            Ok(((v - lo) / (hi - lo)).clamp(0.0, 1.0))
        }
        SpecMode::LogRange | SpecMode::LogList => {
            let lo = spec.lo.unwrap();
            let hi = spec.hi.unwrap();
            Ok(((v / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0))
        }
        SpecMode::LogInt => {
            let grid = log_int_grid(spec);
            let iv = v.round() as i64;
            let idx = grid.iter().position(|g| *g == iv).unwrap_or(0);
            if grid.len() <= 1 {
                Ok(0.0)
            } else {
                Ok(idx as f64 / (grid.len() - 1) as f64)
            }
        }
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
            }
            SpecMode::LogRange => {
                let v: f64 = raw.parse()?;
                if v < spec.lo.unwrap() - 1e-12 || v > spec.hi.unwrap() + 1e-12 {
                    bail!("{} außerhalb log_range", spec.name);
                }
            }
            SpecMode::LogInt => {
                let v: i64 = raw.parse()?;
                if !log_int_grid(spec).contains(&v) {
                    bail!("{} nicht auf log_int-Gitter", spec.name);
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
        _ => raw.to_string(),
    }
}

pub fn n_search_dims(specs: &[SearchSpec]) -> usize {
    search_specs(specs).len()
}

pub fn n_continuous_dims(specs: &[SearchSpec]) -> usize {
    continuous_specs(specs).len()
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
    fn log2_int_grid_powers_of_two() {
        let g = log_int_grid(&spec_log_int(2));
        assert_eq!(g, vec![32, 64, 128, 256, 512]);
    }

    #[test]
    fn log10_int_grid_differs() {
        let mut s = spec_log_int(10);
        s.lo = Some(10.0);
        s.hi = Some(1000.0);
        let g = log_int_grid(&s);
        assert_eq!(g, vec![10, 100, 1000]);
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
