#!/usr/bin/env python3
"""Patch a Pareo eval scenario with absolute runner paths."""

from __future__ import annotations

import json
import sys
from pathlib import Path


def patch_eval_args(args: list[str], data_dir: str) -> list[str]:
    """Replace --data-dir DIR or --data-dir=DIR, or prepend it when absent."""
    patched: list[str] = []
    i = 0
    saw_data_dir = False
    while i < len(args):
        arg = args[i]
        if arg == "--data-dir" and i + 1 < len(args):
            patched.extend(["--data-dir", data_dir])
            saw_data_dir = True
            i += 2
            continue
        if arg.startswith("--data-dir="):
            patched.extend(["--data-dir", data_dir])
            saw_data_dir = True
            i += 1
            continue
        patched.append(arg)
        i += 1
    if not saw_data_dir:
        patched = ["--data-dir", data_dir, *patched]
    return patched


def main() -> None:
    if len(sys.argv) != 6:
        raise SystemExit(
            "usage: ci_prepare_eval_scenario.py <in.json> <out.json> <eval_binary> <data_dir> <data_sha>"
        )
    src, dst, binary, data_dir, data_sha = sys.argv[1:]
    scenario = json.loads(Path(src).read_text())
    scenario.setdefault("eval", {})["binary"] = binary
    args = [str(a) for a in (scenario["eval"].get("args") or [])]
    scenario["eval"]["args"] = patch_eval_args(args, data_dir)
    dataset = scenario.setdefault("dataset", {})
    dataset["data_repo_sha"] = data_sha
    Path(dst).write_text(json.dumps(scenario, indent=2) + "\n")


if __name__ == "__main__":
    main()
