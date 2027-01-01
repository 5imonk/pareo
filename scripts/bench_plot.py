#!/usr/bin/env python3
"""Einfache Illustration lokaler Pareo-Benches: Zielraum, Entscheidungsraum, Anytime-HV."""

from __future__ import annotations

import argparse
import csv
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def read_trials(path: Path) -> list[dict]:
    if not path.exists():
        return []
    with path.open(encoding="utf-8") as fh:
        return list(csv.DictReader(fh))


def ok_points(rows: list[dict], o0: str, o1: str) -> list[tuple[float, float]]:
    out = []
    for row in rows:
        if row.get("status") != "ok":
            continue
        try:
            out.append((float(row[o0]), float(row[o1])))
        except (KeyError, ValueError):
            continue
    return out


def parse_json_field(raw: str, default):
    if not raw:
        return default
    try:
        return json.loads(raw)
    except json.JSONDecodeError:
        return default


def dominates(a, b) -> bool:
    return a[0] <= b[0] and a[1] <= b[1] and (a[0] < b[0] or a[1] < b[1])


def pareto_front(points: list[tuple[float, float]]) -> list[tuple[float, float]]:
    front = []
    for p in points:
        if any(dominates(q, p) for q in points if q != p):
            continue
        front.append(p)
    front.sort()
    return front


def hypervolume_2d(points: list[tuple[float, float]], ref: tuple[float, float]) -> float:
    """HV for minimization; ref is worse than every kept point."""
    nd = [p for p in pareto_front(points) if p[0] < ref[0] and p[1] < ref[1]]
    nd.sort()
    hv = 0.0
    prev_f1 = ref[0]
    for f1, f2 in reversed(nd):
        hv += max(0.0, prev_f1 - f1) * max(0.0, ref[1] - f2)
        prev_f1 = f1
    return hv


def mock_model(scenario: dict) -> str:
    return (scenario.get("eval") or {}).get("mock_model") or "zdt1"


def hv_ref(model: str) -> tuple[float, float]:
    return {
        "zdt1": (1.05, 10.5),
        "zdt1_nuisance": (1.05, 10.5),
        "zdt3": (1.05, 10.5),
        "multimodal": (2.7, 2.7),
        "list_basin": (5.5, 5.5),
    }.get(model, (1.05, 10.5))


def true_front(model: str, n: int = 200) -> list[tuple[float, float]]:
    xs = [i / (n - 1) for i in range(n)]
    if model in {"zdt1", "zdt1_nuisance"}:
        return [(x, 1.0 - math.sqrt(x)) for x in xs]
    if model == "zdt3":
        pts = []
        for x in xs:
            f2 = 1.0 - math.sqrt(x) - x * math.sin(10.0 * math.pi * x)
            pts.append((x, f2))
        return pareto_front(pts)
    if model in {"multimodal", "list_basin"}:
        return [(x, 1.0 - x) for x in xs]
    return []


def continuous_names(scenario: dict) -> list[str]:
    names = []
    for spec in scenario["space"]["specs"]:
        if spec.get("role") != "search":
            continue
        if spec.get("mode") in {"range", "log_range", "log_int", "log_list"}:
            names.append(spec["name"])
    return names


def list_name(scenario: dict) -> str | None:
    for spec in scenario["space"]["specs"]:
        if spec.get("role") == "search" and spec.get("mode") == "list":
            return spec["name"]
    return None


def trial_xy(row: dict, i: int, j: int) -> tuple[float, float] | None:
    cont = parse_json_field(row.get("continuous_json", ""), [])
    if len(cont) > max(i, j):
        return float(cont[i]), float(cont[j])
    return None


def collect_round_trials(run_dir: Path) -> list[tuple[int, list[dict]]]:
    rounds = []
    k = 0
    while True:
        path = run_dir / f"round-{k}" / "trials.csv"
        if not path.exists():
            break
        rounds.append((k, read_trials(path)))
        k += 1
    return rounds


def pareto_anytime(run_dir: Path, o0: str, o1: str, ref) -> list[tuple[int, float]]:
    curve = []
    n = 0
    k = 0
    while True:
        snap = run_dir / f"round-{k}" / "state_snapshot" / "archive.csv"
        trials_path = run_dir / f"round-{k}" / "trials.csv"
        if not trials_path.exists():
            break
        n += sum(1 for row in read_trials(trials_path) if row.get("status") == "ok")
        rows = read_trials(snap) if snap.exists() else []
        hv = hypervolume_2d(ok_points(rows, o0, o1), ref) if rows else 0.0
        curve.append((n, hv))
        k += 1
    return curve


def baseline_anytime(rows: list[dict], o0: str, o1: str, ref, step: int) -> list[tuple[int, float]]:
    ok = [r for r in rows if r.get("status") == "ok"]
    curve = []
    for n in range(step, len(ok) + 1, step):
        curve.append((n, hypervolume_2d(ok_points(ok[:n], o0, o1), ref)))
    if ok and (not curve or curve[-1][0] != len(ok)):
        curve.append((len(ok), hypervolume_2d(ok_points(ok, o0, o1), ref)))
    return curve


def save_fig(fig, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(path, dpi=120, bbox_inches="tight")


def plot_with_matplotlib(args, scenario, model, o0, o1) -> list[str]:
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib.patches import Rectangle

    written = []
    fig_dir = Path(args.fig_dir)
    run_dir = Path(args.run_dir)
    ref = hv_ref(model)
    names = continuous_names(scenario)
    rounds = collect_round_trials(run_dir)
    archive = read_trials(run_dir / "global" / "archive.csv")
    front = read_trials(run_dir / "global" / "pareto_front_latest.csv")
    all_rows = [row for _, rows in rounds for row in rows]

    fig, ax = plt.subplots(figsize=(5.2, 4.2))
    pts = ok_points(all_rows, o0, o1)
    if pts:
        ax.scatter([p[0] for p in pts], [p[1] for p in pts], s=12, c="#9aa0a6", label="Trials")
    tf = true_front(model)
    if tf:
        ax.plot([p[0] for p in tf], [p[1] for p in tf], color="#111", lw=1.4, label="wahre Front")
    fp = ok_points(front, o0, o1)
    if fp:
        fp = sorted(fp)
        ax.plot([p[0] for p in fp], [p[1] for p in fp], "o-", color="#d9480f", ms=4, label="Pareo-Front")
    ax.set_xlabel(o0)
    ax.set_ylabel(o1)
    ax.set_title(f"{args.slug}: Zielraum")
    ax.legend(fontsize=8)
    path = fig_dir / "objective.png"
    save_fig(fig, path)
    plt.close(fig)
    written.append(str(path))

    ix, iy = 0, 1 if len(names) > 1 else 0
    fig, ax = plt.subplots(figsize=(5.2, 4.2))
    colors = ["#1c7ed6", "#2f9e44", "#f08c00", "#9c36b5", "#e03131", "#0c8599"]
    for k, rows in rounds:
        xs, ys = [], []
        for row in rows:
            xy = trial_xy(row, ix, iy)
            if xy:
                xs.append(xy[0])
                ys.append(xy[1])
        if xs:
            ax.scatter(xs, ys, s=14, color=colors[k % len(colors)], label=f"Runde {k}")
    last_plan = None
    k = 0
    while (run_dir / f"round-{k}" / "plan.json").exists():
        last_plan = load_json(run_dir / f"round-{k}" / "plan.json")
        k += 1
    if last_plan and len(names) >= 1:
        for region in last_plan.get("regions", []):
            center = region.get("center") or []
            length = float(region.get("L") or 0.0)
            if len(center) <= max(ix, iy):
                continue
            lo_x = max(0.0, center[ix] - length / 2.0)
            hi_x = min(1.0, center[ix] + length / 2.0)
            lo_y = max(0.0, center[iy] - length / 2.0)
            hi_y = min(1.0, center[iy] + length / 2.0)
            ax.add_patch(
                Rectangle(
                    (lo_x, lo_y),
                    hi_x - lo_x,
                    hi_y - lo_y,
                    fill=False,
                    lw=1.0,
                    edgecolor="#212529",
                )
            )
    xlab = names[ix] if names else "u0"
    ylab = names[iy] if len(names) > 1 else xlab
    note = "" if len(names) <= 2 else " (Projektion, keine volle Hyperbox)"
    ax.set_xlim(-0.02, 1.02)
    ax.set_ylim(-0.02, 1.02)
    ax.set_xlabel(f"{xlab} kodiert")
    ax.set_ylabel(f"{ylab} kodiert")
    ax.set_title(f"{args.slug}: Entscheidungsraum{note}")
    ax.legend(fontsize=7, loc="best")
    path = fig_dir / "decision.png"
    save_fig(fig, path)
    plt.close(fig)
    written.append(str(path))

    fig, ax = plt.subplots(figsize=(5.2, 4.2))
    step = max(1, int(args.round_budget))
    pareto_curve = pareto_anytime(run_dir, o0, o1, ref)
    if pareto_curve:
        ax.plot([p[0] for p in pareto_curve], [p[1] for p in pareto_curve], "o-", label="Pareo")
    if args.lhs_dir:
        lhs_curve = baseline_anytime(read_trials(Path(args.lhs_dir) / "trials.csv"), o0, o1, ref, step)
        if lhs_curve:
            ax.plot([p[0] for p in lhs_curve], [p[1] for p in lhs_curve], "s--", label="LHS")
    if args.sobol_dir:
        sob_curve = baseline_anytime(read_trials(Path(args.sobol_dir) / "trials.csv"), o0, o1, ref, step)
        if sob_curve:
            ax.plot([p[0] for p in sob_curve], [p[1] for p in sob_curve], "^--", label="Sobol")
    ax.set_xlabel("ok-Evals")
    ax.set_ylabel("HV")
    ax.set_title(f"{args.slug}: Anytime-HV")
    ax.legend(fontsize=8)
    path = fig_dir / "anytime.png"
    save_fig(fig, path)
    plt.close(fig)
    written.append(str(path))

    if model == "multimodal" and len(names) >= 3:
        fig, ax = plt.subplots(figsize=(5.2, 4.2))
        xs, ys, cs = [], [], []
        for row in all_rows:
            xy = trial_xy(row, 1, 2)
            if not xy:
                continue
            xs.append(xy[0])
            ys.append(xy[1])
            cs.append(0 if xy[0] < 0.5 and xy[1] < 0.5 else 1)
        if xs:
            ax.scatter(xs, ys, c=cs, cmap="coolwarm", s=16)
        ax.axvline(0.5, color="#868e96", lw=0.8)
        ax.axhline(0.5, color="#868e96", lw=0.8)
        ax.set_xlim(-0.02, 1.02)
        ax.set_ylim(-0.02, 1.02)
        ax.set_xlabel("x1 kodiert")
        ax.set_ylabel("x2 kodiert")
        ax.set_title(f"{args.slug}: Beckenkarte")
        path = fig_dir / "basins.png"
        save_fig(fig, path)
        plt.close(fig)
        written.append(str(path))

    basin = list_name(scenario)
    if basin:
        fig, ax = plt.subplots(figsize=(5.2, 4.2))
        cats = []
        spec = next(s for s in scenario["space"]["specs"] if s["name"] == basin)
        cats = [str(v) for v in spec.get("values", [])]
        bottoms = [0] * len(rounds)
        width = 0.6
        xs = list(range(len(rounds)))
        acc = [0] * len(rounds)
        palette = {"good": "#2f9e44", "trap": "#f08c00", "bad": "#e03131"}
        for cat in cats:
            heights = []
            for _, rows in rounds:
                heights.append(
                    sum(
                        1
                        for row in rows
                        if parse_json_field(row.get("params_json", ""), {}).get(basin) == cat
                    )
                )
            ax.bar(xs, heights, width, bottom=acc, label=cat, color=palette.get(cat, "#748ffc"))
            acc = [a + h for a, h in zip(acc, heights)]
        ax.set_xticks(xs)
        ax.set_xticklabels([f"R{k}" for k, _ in rounds])
        ax.set_ylabel("Trials")
        ax.set_title(f"{args.slug}: Kategorien je Runde")
        ax.legend(fontsize=8)
        path = fig_dir / "categories.png"
        save_fig(fig, path)
        plt.close(fig)
        written.append(str(path))

    if model == "zdt1_nuisance" and len(names) >= 4:
        fig, ax = plt.subplots(figsize=(5.2, 4.2))
        for k, rows in rounds:
            xs, ys = [], []
            for row in rows:
                xy = trial_xy(row, 2, 3)
                if xy:
                    xs.append(xy[0])
                    ys.append(xy[1])
            if xs:
                ax.scatter(xs, ys, s=14, color=colors[k % len(colors)], label=f"Runde {k}")
        ax.set_xlim(-0.02, 1.02)
        ax.set_ylim(-0.02, 1.02)
        ax.set_xlabel(f"{names[2]} kodiert")
        ax.set_ylabel(f"{names[3]} kodiert")
        ax.set_title(f"{args.slug}: irrelevante Achsen")
        ax.legend(fontsize=7)
        path = fig_dir / "nuisance.png"
        save_fig(fig, path)
        plt.close(fig)
        written.append(str(path))

        fig, ax = plt.subplots(figsize=(5.2, 4.2))
        for dim, name in enumerate(names):
            stds = []
            labels = []
            for k, rows in rounds:
                vals = []
                for row in rows:
                    cont = parse_json_field(row.get("continuous_json", ""), [])
                    if len(cont) > dim:
                        vals.append(float(cont[dim]))
                if vals:
                    mean = sum(vals) / len(vals)
                    var = sum((v - mean) ** 2 for v in vals) / len(vals)
                    stds.append(math.sqrt(var))
                    labels.append(k)
            if stds:
                ax.plot(labels[: len(stds)], stds, marker="o", label=name)
        ax.set_xlabel("Runde")
        ax.set_ylabel("Streuung")
        ax.set_title(f"{args.slug}: Streuung je Dim")
        ax.legend(fontsize=6, ncol=2)
        path = fig_dir / "spread.png"
        save_fig(fig, path)
        plt.close(fig)
        written.append(str(path))

    _ = archive
    return written


def write_svg_fallback(args, scenario, model, o0, o1) -> list[str]:
    fig_dir = Path(args.fig_dir)
    fig_dir.mkdir(parents=True, exist_ok=True)
    run_dir = Path(args.run_dir)
    front = ok_points(read_trials(run_dir / "global" / "pareto_front_latest.csv"), o0, o1)
    tf = true_front(model)
    path = fig_dir / "objective.svg"
    # Minimal SVG: true front polyline plus found front points.
    def sx(x):
        return 40 + 320 * x

    def sy(y, ymin, ymax):
        span = max(ymax - ymin, 1e-9)
        return 260 - 220 * ((y - ymin) / span)

    ys = [p[1] for p in tf + front] or [0.0, 1.0]
    ymin, ymax = min(ys), max(ys)
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300">',
        f"<text x='20' y='20'>{args.slug} Zielraum</text>",
    ]
    if tf:
        pts = " ".join(f"{sx(p[0]):.1f},{sy(p[1], ymin, ymax):.1f}" for p in tf)
        parts.append(f"<polyline fill='none' stroke='#111' points='{pts}'/>")
    for p in front:
        parts.append(
            f"<circle cx='{sx(min(max(p[0], 0), 1)):.1f}' cy='{sy(p[1], ymin, ymax):.1f}' r='3' fill='#d9480f'/>"
        )
    parts.append("</svg>")
    path.write_text("\n".join(parts), encoding="utf-8")
    return [str(path)]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", required=True)
    parser.add_argument("--scenario", required=True)
    parser.add_argument("--fig-dir", required=True)
    parser.add_argument("--slug", default="")
    parser.add_argument("--lhs-dir", default="")
    parser.add_argument("--sobol-dir", default="")
    parser.add_argument("--round-budget", type=int, default=16)
    args = parser.parse_args()
    scenario = load_json(Path(args.scenario))
    if not args.slug:
        args.slug = scenario.get("scenario_slug") or Path(args.scenario).stem
    model = mock_model(scenario)
    o0 = scenario["objectives"][0]["name"]
    o1 = scenario["objectives"][1]["name"]
    try:
        written = plot_with_matplotlib(args, scenario, model, o0, o1)
    except ImportError:
        written = write_svg_fallback(args, scenario, model, o0, o1)
    print(json.dumps({"slug": args.slug, "figures": written}, indent=2))


if __name__ == "__main__":
    main()
