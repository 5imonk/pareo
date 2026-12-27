#!/usr/bin/env python3
"""Copy only CI contract files into an upload folder.

Shard- and state artifacts must stay slim: merge, the next round, and
``pull_ci.sh`` read CSV/JSON only. Seed reports stay on the runner.
A fat restore of an older state is filtered the same way.
"""

from __future__ import annotations

import argparse
import shutil
import sys
from pathlib import Path

ROUND_FILES = (
    "plan.json",
    "trials.csv",
    "regions.csv",
    "next_regions.json",
    "merge_meta.json",
    "pareto_front_delta.csv",
)
SHARD_FILES = ("trials.csv", "shard_meta.json")
GLOBAL_REQUIRED = ("archive.csv", "archive_meta.json", "pareto_front_latest.csv")
GLOBAL_PLAN_REQUIRED = ("archive.csv", "archive_meta.json")
GLOBAL_OPTIONAL = ("pareto_front_latest.csv", "hv_scale_bounds.json")


def copy_file(src: Path, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dest)


def require_file(path: Path) -> Path:
    if not path.is_file():
        raise SystemExit(f"Vertragsdatei fehlt: {path}")
    return path


def reset_dest(dest: Path) -> None:
    if dest.exists():
        shutil.rmtree(dest)
    dest.mkdir(parents=True)


def copy_global(
    src_global: Path,
    dest_global: Path,
    *,
    required_names: tuple[str, ...] | None,
) -> None:
    if not src_global.is_dir():
        if required_names:
            raise SystemExit(f"global/ fehlt: {src_global}")
        return
    names = list(required_names or ())
    for name in GLOBAL_REQUIRED + GLOBAL_OPTIONAL:
        if name not in names:
            names.append(name)
    for name in names:
        path = src_global / name
        if path.is_file():
            copy_file(path, dest_global / name)
        elif required_names and name in required_names:
            raise SystemExit(f"Vertragsdatei fehlt: {path}")


def stage_plan(out_dir: Path, round_index: int, dest: Path) -> None:
    reset_dest(dest)
    plan = require_file(out_dir / f"round-{round_index}" / "plan.json")
    copy_file(plan, dest / f"round-{round_index}" / "plan.json")
    required = GLOBAL_PLAN_REQUIRED if round_index > 0 else None
    copy_global(out_dir / "global", dest / "global", required_names=required)


def stage_shard(out_dir: Path, round_index: int, shard_index: int, dest: Path) -> None:
    reset_dest(dest)
    shard = out_dir / f"round-{round_index}" / f"shard-{shard_index}"
    for name in SHARD_FILES:
        copy_file(require_file(shard / name), dest / name)


def stage_state(out_dir: Path, round_index: int, dest: Path) -> None:
    reset_dest(dest)
    copy_global(out_dir / "global", dest / "global", required_names=GLOBAL_REQUIRED)
    round_dir = out_dir / f"round-{round_index}"
    for name in ROUND_FILES:
        copy_file(require_file(round_dir / name), dest / f"round-{round_index}" / name)
    if not round_dir.is_dir():
        raise SystemExit(f"Rundenordner fehlt: {round_dir}")
    for shard in sorted(round_dir.glob("shard-*")):
        if not shard.is_dir():
            continue
        shard_dest = dest / f"round-{round_index}" / shard.name
        for name in SHARD_FILES:
            path = shard / name
            if path.is_file():
                copy_file(path, shard_dest / name)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="kind", required=True)

    plan = sub.add_parser("plan", help="Plan-Bundle fuer diese Runde")
    plan.add_argument("--out-dir", type=Path, required=True)
    plan.add_argument("--round-index", type=int, required=True)
    plan.add_argument("--dest", type=Path, required=True)

    shard = sub.add_parser("shard", help="Shard-Bundle mit trials.csv und shard_meta.json")
    shard.add_argument("--out-dir", type=Path, required=True)
    shard.add_argument("--round-index", type=int, required=True)
    shard.add_argument("--shard-index", type=int, required=True)
    shard.add_argument("--dest", type=Path, required=True)

    state = sub.add_parser("state", help="State-Bundle ohne Seed-Reports")
    state.add_argument("--out-dir", type=Path, required=True)
    state.add_argument("--round-index", type=int, required=True)
    state.add_argument("--dest", type=Path, required=True)

    args = parser.parse_args(argv)
    if args.round_index < 0:
        raise SystemExit("round-index muss >= 0 sein")
    if args.kind == "plan":
        stage_plan(args.out_dir, args.round_index, args.dest)
    elif args.kind == "shard":
        if args.shard_index < 0:
            raise SystemExit("shard-index muss >= 0 sein")
        stage_shard(args.out_dir, args.round_index, args.shard_index, args.dest)
    else:
        stage_state(args.out_dir, args.round_index, args.dest)
    return 0


if __name__ == "__main__":
    sys.exit(main())
