#!/usr/bin/env python3
"""List matrix shard indices whose workflow jobs did not finish successfully."""

from __future__ import annotations

import argparse
import json
import re
import subprocess


SHARD_JOB_RE = re.compile(r"^shard\s*\(([^)]*)\)\s*$")


def shard_index_from_name(name: str) -> int | None:
    match = SHARD_JOB_RE.match(name.strip())
    if not match:
        return None
    raw = match.group(1).strip()
    if raw.startswith("shard_index:"):
        raw = raw.split(":", 1)[1].strip()
    numbers = re.findall(r"\d+", raw)
    if len(numbers) != 1:
        return None
    return int(numbers[0])


def list_jobs(repo: str, run_id: int) -> list[dict]:
    jobs: list[dict] = []
    page = 1
    while True:
        endpoint = (
            f"repos/{repo}/actions/runs/{run_id}/jobs"
            f"?filter=latest&per_page=100&page={page}"
        )
        proc = subprocess.run(
            ["gh", "api", endpoint],
            check=False,
            capture_output=True,
            text=True,
        )
        if proc.returncode != 0:
            raise SystemExit(f"gh api {endpoint} fehlgeschlagen: {proc.stderr.strip()}")
        payload = json.loads(proc.stdout)
        page_jobs = payload.get("jobs") or []
        jobs.extend(page_jobs)
        if len(page_jobs) < 100:
            break
        page += 1
    return jobs


def failed_shards(repo: str, run_id: int) -> list[int]:
    failed: set[int] = set()
    for job in list_jobs(repo, run_id):
        index = shard_index_from_name(str(job.get("name") or ""))
        if index is None:
            continue
        if job.get("conclusion") != "success":
            failed.add(index)
    return sorted(failed)


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--run-id", type=int, required=True)
    args = parser.parse_args(argv)
    for index in failed_shards(args.repo, args.run_id):
        print(index)


if __name__ == "__main__":
    main()
