use pareo::orchestrator::run_local;
use std::fs;
use std::path::PathBuf;

fn write_scenario(dir: &std::path::Path, anisotropic: bool, slug: &str) -> PathBuf {
    let mut v: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("benches/scenarios/bench_zdt1_nuisance_d10.json"),
        )
        .unwrap(),
    )
    .unwrap();
    v["scenario_slug"] = serde_json::json!(slug);
    v["max_regions"] = serde_json::json!(4);
    v["trials_per_shard"] = serde_json::json!(8);
    v["eval_timing"]["trials_per_shard"] = serde_json::json!(8);
    v["stop"]["max_rounds"] = serde_json::json!(2);
    v["region"]["anisotropic"] = serde_json::json!(anisotropic);
    let path = dir.join(format!("{slug}.json"));
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    path
}

#[test]
fn anisotropic_off_keeps_isotropic_next_regions() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(tmp.path(), false, "aniso_off");
    let out = tmp.path().join("out");
    run_local(&scenario, &out, 1, Some(11), true).unwrap();
    let next: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/next_regions.json")).unwrap())
            .unwrap();
    assert!(next.get("axis_scores").is_none());
    for region in next["regions"].as_array().unwrap() {
        assert!(region.get("L_i").is_none());
    }
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/merge_meta.json")).unwrap())
            .unwrap();
    assert_eq!(meta["anisotropic_active"], false);
}

#[test]
fn anisotropic_on_logs_scores_and_can_reshape_nuisance_axes() {
    let tmp = tempfile::tempdir().unwrap();
    let scenario = write_scenario(tmp.path(), true, "aniso_on");
    let out = tmp.path().join("out");
    run_local(&scenario, &out, 1, Some(11), true).unwrap();
    let next: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/next_regions.json")).unwrap())
            .unwrap();
    let scores = next["axis_scores"].as_array().expect("axis_scores");
    assert_eq!(scores.len(), 10);
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("round-0/merge_meta.json")).unwrap())
            .unwrap();
    assert!(meta.get("axis_scores").is_some());
    assert_eq!(meta["anisotropic_active"], true);
    let mut saw_l_i = false;
    for region in next["regions"].as_array().unwrap() {
        if let Some(li) = region.get("L_i").and_then(|v| v.as_array()) {
            saw_l_i = true;
            assert_eq!(li.len(), 10);
            let l = region["L"].as_f64().unwrap();
            let logs: f64 = li.iter().map(|v| v.as_f64().unwrap().ln()).sum::<f64>() / 10.0;
            let gm = logs.exp();
            assert!((gm - l).abs() < 1e-6, "gm {gm} vs L {l}");
            assert!(li.iter().all(|v| v.as_f64().unwrap() <= 1.0 + 1e-9));
            let rel = (li[0].as_f64().unwrap() + li[1].as_f64().unwrap()) / 2.0;
            let irr = li[2..].iter().map(|v| v.as_f64().unwrap()).sum::<f64>() / 8.0;
            assert!(rel > irr, "relevante Achsen sollten länger bleiben");
        }
    }
    assert!(saw_l_i);
    assert!(scores[0].as_f64().unwrap() > scores[5].as_f64().unwrap());
}
