#!/usr/bin/env python3
"""Patch a Pareo eval scenario with absolute runner paths."""

from __future__ import annotations

import json
import sys
from pathlib import Path


def main() -> None:
    if len(sys.argv) != 6:
        raise SystemExit(
            "usage: ci_prepare_eval_scenario.py <in.json> <out.json> <eval_binary> <data_dir> <data_sha>"
        )
    src, dst, binary, data_dir, data_sha = sys.argv[1:]
    scenario = json.loads(Path(src).read_text())
    scenario.setdefault("eval", {})["binary"] = binary
    args = list(scenario["eval"].get("args") or [])
    patched: list[str] = []
    i = 0
    saw_data_dir = False
    while i < len(args):
        if args[i] == "--data-dir" and i + 1 < len(args):
            patched.extend(["--data-dir", data_dir])
            saw_data_dir = True
            i += 2
            continue
        patched.append(args[i])
        i += 1
    if not saw_data_dir:
        patched = ["--data-dir", data_dir, *patched]
    scenario["eval"]["args"] = patched
    dataset = scenario.setdefault("dataset", {})
    dataset["data_repo_sha"] = data_sha
    Path(dst).write_text(json.dumps(scenario, indent=2) + "\n")


if __name__ == "__main__":
    main()
