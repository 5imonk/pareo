#!/usr/bin/env python3
"""Lokale Mock-Benches: Pareo run-local plus globales LHS/Sobol, danach Illustration."""

from __future__ import annotations

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

from bench_plot import (  # noqa: E402
    hv_ref,
    hypervolume_2d,
    mock_model,
    ok_points,
    read_trials,
)

SEEDS = [11, 22, 33, 44, 55]
ILLUSTRATION_SEED = 11

CORE_PROD = [
    (
        "bench_zdt1_d3",
        "benches/scenarios/bench_zdt1_d3.json",
        "ZDT1 d=3, produktionsnahes Shard-Budget",
    ),
    (
        "bench_zdt1_d10",
        "benches/scenarios/bench_zdt1_d10.json",
        "ZDT1 d=10, produktionsnahes Shard-Budget",
    ),
    (
        "bench_zdt1_nuisance_d10",
        "benches/scenarios/bench_zdt1_nuisance_d10.json",
        "Nuisance d=10, produktionsnahes Shard-Budget",
    ),
    (
        "bench_multimodal_d3",
        "benches/scenarios/bench_multimodal_d3.json",
        "Multimodal d=3, produktionsnahes Shard-Budget",
    ),
]


def _legacy_benches() -> list[dict]:
    return [
        {
            "id": "g20_mock",
            "scenario": "ci/scenarios/g20_mock.json",
            "status": "bestehend",
            "case": "Unimodale konvexe Front bei kleinem Budget; bestehendes G20-Gate.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "p38_multimodal_mock",
            "scenario": "ci/scenarios/p38_multimodal_mock.json",
            "status": "bestehend",
            "case": "Mehrere Becken, eine globale Front und eine Falle; bestehender P3-8-Stresstest.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "bench_zdt1_d2",
            "scenario": "benches/scenarios/bench_zdt1_d2.json",
            "status": "erste Umsetzung",
            "case": "2D-Illustration: Trust-Boxen, Refine gegen Explore auf unimodaler konvexer Front.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "bench_zdt1_d3",
            "scenario": "benches/scenarios/bench_zdt1_d3.json",
            "status": "erste Umsetzung",
            "case": "Gleiche ZDT1-Fläche wie G20, lokale Messsuite mit Sobol-Baseline.",
            "illustrate": True,
            "ablation": True,
        },
        {
            "id": "bench_zdt1_d10",
            "scenario": "benches/scenarios/bench_zdt1_d10.json",
            "status": "erste Umsetzung",
            "case": "Skalierung: zehn relevante ZDT1-Parameter bei festem Budget.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "bench_zdt1_nuisance_d10",
            "scenario": "benches/scenarios/bench_zdt1_nuisance_d10.json",
            "status": "erste Umsetzung",
            "case": "Irrelevante Parameter: nur x0,x1 tragen die Front, x2..x9 ändern die KPIs nicht.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "bench_multimodal_d3",
            "scenario": "benches/scenarios/bench_multimodal_d3.json",
            "status": "erste Umsetzung",
            "case": "Multimodale Becken: findet die Suche das gute Becken und verlässt die Falle.",
            "illustrate": True,
            "ablation": True,
        },
        {
            "id": "bench_zdt3_d3",
            "scenario": "benches/scenarios/bench_zdt3_d3.json",
            "status": "erste Umsetzung",
            "case": "Unterbrochene Front: Abdeckung mehrerer Frontstücke.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "bench_mixed_log_d3",
            "scenario": "benches/scenarios/bench_mixed_log_d3.json",
            "status": "erste Umsetzung",
            "case": "Gemischte Typen range + log_range + log_int auf ZDT1 in kodierten Koordinaten.",
            "illustrate": True,
            "ablation": False,
        },
        {
            "id": "bench_list_basin",
            "scenario": "benches/scenarios/bench_list_basin.json",
            "status": "erste Umsetzung",
            "case": "Kategoriale list außerhalb der Trust-Box; die Kategorie wählt das Becken.",
            "illustrate": True,
            "ablation": False,
        },
    ]


def _split_benches() -> list[dict]:
    cuts = [
        (4, 15, 4),
        (2, 30, 4),
        (4, 30, 2),
        (8, 15, 2),
    ]
    out = []
    for regions, trials, rounds in cuts:
        out.append(
            {
                "id": f"bench_budget_split_{regions}x{trials}x{rounds}",
                "scenario": "benches/scenarios/bench_zdt1_d3.json",
                "status": "erste Umsetzung",
                "case": (
                    f"Gleichbudget-Schnitt 240 auf ZDT1 d=3: "
                    f"{regions} Regionen × {trials} Trials × {rounds} Runden."
                ),
                "illustrate": True,
                "ablation": False,
                "overrides": {
                    "max_regions": regions,
                    "trials_per_shard": trials,
                    "max_rounds": rounds,
                },
            }
        )
    return out


def _prod_benches() -> list[dict]:
    out = []
    for base_id, scenario, label in CORE_PROD:
        for trials in (15, 50, 100):
            out.append(
                {
                    "id": f"{base_id}_t{trials}",
                    "scenario": scenario,
                    "status": "erste Umsetzung",
                    "case": f"{label}: 4 Regionen × {trials} Trials × 4 Runden.",
                    "illustrate": True,
                    "ablation": False,
                    "overrides": {
                        "max_regions": 4,
                        "trials_per_shard": trials,
                        "max_rounds": 4,
                    },
                }
            )
    return out


def _sampler_benches() -> list[dict]:
    out = []
    for base_id, scenario, label in CORE_PROD:
        for sampler in ("lhs", "sobol", "nsga2", "auto"):
            out.append(
                {
                    "id": f"{base_id}_t50_{sampler}",
                    "scenario": scenario,
                    "status": "erste Umsetzung",
                    "case": (
                        f"{label}: Sampler {sampler} bei 4 Regionen × 50 Trials × 4 Runden."
                    ),
                    "illustrate": True,
                    "ablation": False,
                    "overrides": {
                        "max_regions": 4,
                        "trials_per_shard": 50,
                        "max_rounds": 4,
                        "sampler": sampler,
                    },
                }
            )
    return out


def _aniso_benches() -> list[dict]:
    cuts = [
        ("bench_zdt1_nuisance_d10", "benches/scenarios/bench_zdt1_nuisance_d10.json", 50),
        ("bench_zdt1_nuisance_d10", "benches/scenarios/bench_zdt1_nuisance_d10.json", 100),
        ("bench_zdt1_d10", "benches/scenarios/bench_zdt1_d10.json", 50),
        ("bench_zdt1_d3", "benches/scenarios/bench_zdt1_d3.json", 50),
        ("bench_multimodal_d3", "benches/scenarios/bench_multimodal_d3.json", 50),
    ]
    out = []
    for base_id, scenario, trials in cuts:
        out.append(
            {
                "id": f"{base_id}_t{trials}_aniso",
                "scenario": scenario,
                "status": "erste Umsetzung",
                "case": (
                    f"{base_id}: region.anisotropic=true, Sampler lhs, "
                    f"4 Regionen × {trials} Trials × 4 Runden."
                ),
                "illustrate": True,
                "ablation": False,
                "overrides": {
                    "max_regions": 4,
                    "trials_per_shard": trials,
                    "max_rounds": 4,
                    "sampler": "lhs",
                    "anisotropic": True,
                },
            }
        )
    return out


def _smsemoa_benches() -> list[dict]:
    out = []
    for base_id, scenario, label in CORE_PROD:
        for trials in (50, 100):
            out.append(
                {
                    "id": f"{base_id}_t{trials}_smsemoa",
                    "scenario": scenario,
                    "status": "erste Umsetzung",
                    "case": (
                        f"{label}: Sampler smsemoa bei 4 Regionen × {trials} Trials × 4 Runden."
                    ),
                    "illustrate": True,
                    "ablation": False,
                    "overrides": {
                        "max_regions": 4,
                        "trials_per_shard": trials,
                        "max_rounds": 4,
                        "sampler": "smsemoa",
                    },
                }
            )
    return out


BENCHES = (
    _legacy_benches()
    + _split_benches()
    + _prod_benches()
    + _sampler_benches()
    + _smsemoa_benches()
    + _aniso_benches()
)


def pareo_bin() -> Path:
    env = os.environ.get("PAREO_BIN")
    if env:
        return Path(env)
    release = ROOT / "target" / "release" / "pareo"
    debug = ROOT / "target" / "debug" / "pareo"
    if release.exists():
        return release
    if debug.exists():
        return debug
    subprocess.check_call(["cargo", "build", "--release"], cwd=ROOT)
    return release


def load_scenario(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def apply_overrides(scenario: dict, bench: dict) -> dict:
    data = json.loads(json.dumps(scenario))
    ov = bench.get("overrides") or {}
    if "trials_per_shard" in ov:
        n = int(ov["trials_per_shard"])
        data["trials_per_shard"] = n
        data.setdefault("eval_timing", {})["trials_per_shard"] = n
        wall = float(data.get("eval_timing", {}).get("shard_wall_budget_s") or 600)
        upper = float(data.get("eval_timing", {}).get("trial_elapsed_upper_s") or 1.0)
        need = n * upper + 30.0
        if need > wall:
            data["eval_timing"]["shard_wall_budget_s"] = need
    if "max_regions" in ov:
        data["max_regions"] = int(ov["max_regions"])
    if "max_rounds" in ov:
        data.setdefault("stop", {})["max_rounds"] = int(ov["max_rounds"])
    if "sampler" in ov:
        data["sampler"] = str(ov["sampler"])
    if "anisotropic" in ov:
        data.setdefault("region", {})["anisotropic"] = bool(ov["anisotropic"])
    data["scenario_slug"] = bench["id"]
    return data


def budget_of(scenario: dict) -> tuple[int, int, int]:
    rounds = int((scenario.get("stop") or {}).get("max_rounds") or 4)
    regions = int(scenario.get("max_regions") or 4)
    trials = int(
        scenario.get("trials_per_shard")
        or scenario.get("eval_timing", {}).get("trials_per_shard")
        or 4
    )
    return rounds, regions, trials


def run_cmd(cmd: list[str]) -> None:
    subprocess.check_call(cmd, cwd=ROOT)


def hv_of_csv(path: Path, scenario: dict) -> float:
    o0 = scenario["objectives"][0]["name"]
    o1 = scenario["objectives"][1]["name"]
    return hypervolume_2d(ok_points(read_trials(path), o0, o1), hv_ref(mock_model(scenario)))


def median(xs: list[float]) -> float:
    return float(statistics.median(xs)) if xs else 0.0


def write_ablation_scenario(src: Path, dest: Path) -> None:
    data = load_scenario(src)
    data["scenario_slug"] = data.get("scenario_slug", src.stem) + "_whv0"
    data.setdefault("score", {})["w_hv"] = 0.0
    dest.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def front_size(path: Path) -> int:
    return sum(1 for row in read_trials(path) if row.get("status") == "ok")


def resolve_scenario(bench: dict, dest_dir: Path) -> tuple[Path, dict]:
    src = ROOT / bench["scenario"]
    scenario = apply_overrides(load_scenario(src), bench)
    dest_dir.mkdir(parents=True, exist_ok=True)
    path = dest_dir / "scenario.json"
    path.write_text(json.dumps(scenario, indent=2) + "\n", encoding="utf-8")
    return path, scenario


def run_one(bin_path: Path, bench: dict, seeds: list[int], out_root: Path) -> dict:
    bench_dir = out_root / bench["id"]
    scenario_path, scenario = resolve_scenario(bench, bench_dir)
    rounds, regions, trials = budget_of(scenario)
    budget = rounds * regions * trials
    model = mock_model(scenario)
    sampler = str(scenario.get("sampler") or "lhs")
    per_seed = []
    for seed in seeds:
        base = bench_dir / f"s{seed}"
        pareo_dir = base / "pareo"
        lhs_dir = base / "lhs"
        sobol_dir = base / "sobol"
        if pareo_dir.exists():
            shutil.rmtree(pareo_dir)
        run_cmd(
            [
                str(bin_path),
                "run-local",
                "--scenario",
                str(scenario_path),
                "--out-dir",
                str(pareo_dir),
                "--rounds",
                str(rounds),
                "--seed",
                str(seed),
                "--mock-eval",
            ]
        )
        run_cmd(
            [
                str(bin_path),
                "run-baseline",
                "--scenario",
                str(scenario_path),
                "--out-dir",
                str(lhs_dir),
                "--budget",
                str(budget),
                "--sampler",
                "lhs",
                "--seed",
                str(seed),
                "--mock-eval",
            ]
        )
        run_cmd(
            [
                str(bin_path),
                "run-baseline",
                "--scenario",
                str(scenario_path),
                "--out-dir",
                str(sobol_dir),
                "--budget",
                str(budget),
                "--sampler",
                "sobol",
                "--seed",
                str(seed),
                "--mock-eval",
            ]
        )
        row = {
            "seed": seed,
            "hv_pareo": hv_of_csv(pareo_dir / "global" / "archive.csv", scenario),
            "hv_lhs": hv_of_csv(lhs_dir / "trials.csv", scenario),
            "hv_sobol": hv_of_csv(sobol_dir / "trials.csv", scenario),
            "front_pareo": front_size(pareo_dir / "global" / "pareto_front_latest.csv"),
        }
        if bench.get("ablation"):
            abl_scen = base / "ablation.json"
            write_ablation_scenario(scenario_path, abl_scen)
            abl_dir = base / "pareo_whv0"
            if abl_dir.exists():
                shutil.rmtree(abl_dir)
            run_cmd(
                [
                    str(bin_path),
                    "run-local",
                    "--scenario",
                    str(abl_scen),
                    "--out-dir",
                    str(abl_dir),
                    "--rounds",
                    str(rounds),
                    "--seed",
                    str(seed),
                    "--mock-eval",
                ]
            )
            row["hv_pareo_w_hv_0"] = hv_of_csv(abl_dir / "global" / "archive.csv", scenario)
        per_seed.append(row)

        if seed == ILLUSTRATION_SEED and bench.get("illustrate"):
            fig_dir = bench_dir / "fig"
            run_cmd(
                [
                    sys.executable,
                    str(ROOT / "scripts" / "bench_plot.py"),
                    "--run-dir",
                    str(pareo_dir),
                    "--scenario",
                    str(scenario_path),
                    "--fig-dir",
                    str(fig_dir),
                    "--slug",
                    bench["id"],
                    "--lhs-dir",
                    str(lhs_dir),
                    "--sobol-dir",
                    str(sobol_dir),
                    "--round-budget",
                    str(regions * trials),
                ]
            )

    summary = {
        "id": bench["id"],
        "case": bench["case"],
        "status": bench["status"],
        "scenario": bench["scenario"],
        "mock_model": model,
        "budget": budget,
        "rounds": rounds,
        "max_regions": regions,
        "trials_per_shard": trials,
        "sampler": sampler,
        "seeds": seeds,
        "median_hv_pareo": median([r["hv_pareo"] for r in per_seed]),
        "median_hv_lhs": median([r["hv_lhs"] for r in per_seed]),
        "median_hv_sobol": median([r["hv_sobol"] for r in per_seed]),
        "per_seed": per_seed,
        "figures": str((bench_dir / "fig").relative_to(ROOT)),
    }
    if bench.get("ablation"):
        summary["median_hv_pareo_w_hv_0"] = median([r["hv_pareo_w_hv_0"] for r in per_seed])
    return summary


def write_report(results: list[dict], path: Path) -> None:
    lines = [
        "# Lokale Mock-Benches",
        "",
        "Läufe mit `python3 scripts/bench_local.py`. Parallelität bleibt algorithmisch: eine Runde plant unabhängige Shards, lokal nacheinander. Messgröße ist das Eval-Budget.",
        "",
        "HV hier ist 2D-Minimierungs-HV gegen eine feste Referenz je Mock-Modell, nicht die intern normierte Merge-HV aus `merge_meta.json`. Inventar mit offenen Cases: [`benches/README.md`](../benches/README.md).",
        "",
        "Illustrationen liegen unter `benches/out/<id>/fig/` (nicht versioniert).",
        "",
        "| Id | Case | Status | Budget | Regionen | Trials/Shard | Runden | Sampler | Median-HV Pareo | LHS | Sobol |",
        "|----|------|--------|-------:|---------:|-------------:|-------:|---------|----------------:|----:|------:|",
    ]
    for row in results:
        lines.append(
            "| `{id}` | {case} | {status} | {budget} | {regions} | {trials} | {rounds} | {sampler} | {p:.4f} | {l:.4f} | {s:.4f} |".format(
                id=row["id"],
                case=row["case"],
                status=row["status"],
                budget=row["budget"],
                regions=row.get("max_regions", ""),
                trials=row.get("trials_per_shard", ""),
                rounds=row.get("rounds", ""),
                sampler=row.get("sampler", "lhs"),
                p=row["median_hv_pareo"],
                l=row["median_hv_lhs"],
                s=row["median_hv_sobol"],
            )
        )
    lines.extend(["", "Rohdaten: [`bench_local.json`](bench_local.json).", ""])
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def merge_results(existing: list[dict], fresh: list[dict]) -> list[dict]:
    by_id = {row["id"]: row for row in existing}
    for row in fresh:
        by_id[row["id"]] = row
    order = [b["id"] for b in BENCHES]
    merged = [by_id[i] for i in order if i in by_id]
    extras = [row for row in existing if row["id"] not in {b["id"] for b in BENCHES}]
    return extras + merged


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--only", default="", help="Komma-Liste von Bench-Ids")
    parser.add_argument("--seeds", default=",".join(str(s) for s in SEEDS))
    parser.add_argument(
        "--skip-legacy",
        action="store_true",
        help="Nur neue Schnitt-/Budget-/Sampler-Benches fahren",
    )
    args = parser.parse_args()
    seeds = [int(s) for s in args.seeds.split(",") if s]
    only = {s for s in args.only.split(",") if s}
    benches = [b for b in BENCHES if not only or b["id"] in only]
    if args.skip_legacy:
        legacy = {b["id"] for b in _legacy_benches()}
        benches = [b for b in benches if b["id"] not in legacy]
    bin_path = pareo_bin()
    out_root = ROOT / "benches" / "out"
    out_root.mkdir(parents=True, exist_ok=True)
    results = []
    for bench in benches:
        print(f"== {bench['id']}: {bench['case']}", flush=True)
        results.append(run_one(bin_path, bench, seeds, out_root))
    json_path = ROOT / "trials" / "bench_local.json"
    existing = []
    if json_path.exists() and (only or args.skip_legacy):
        existing = json.loads(json_path.read_text(encoding="utf-8")).get("benches") or []
    merged = merge_results(existing, results) if existing else results
    payload = {"seeds": seeds, "benches": merged}
    json_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    write_report(merged, ROOT / "trials" / "BENCH.md")
    print("geschrieben: trials/bench_local.json und trials/BENCH.md")


if __name__ == "__main__":
    main()
