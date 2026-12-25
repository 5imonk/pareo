#!/usr/bin/env python3
"""Find the newest successful workflow run carrying a scenario archive artifact."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys


def gh_json(endpoint: str) -> dict:
    proc = subprocess.run(
        ["gh", "api", endpoint],
        check=False,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise SystemExit(f"gh api {endpoint} fehlgeschlagen: {proc.stderr.strip()}")
    try:
        return json.loads(proc.stdout)
    except json.JSONDecodeError as exc:
        raise SystemExit(f"gh api {endpoint} lieferte ungültiges JSON: {exc}") from exc


def list_successful_runs(repo: str, workflow: str, branch: str | None) -> list[dict]:
    runs: list[dict] = []
    page = 1
    while True:
        query = (
            f"repos/{repo}/actions/workflows/{workflow}/runs"
            f"?event=workflow_dispatch&status=success&per_page=100&page={page}"
        )
        if branch:
            query += f"&branch={branch}"
        payload = gh_json(query)
        page_runs = payload.get("workflow_runs") or []
        if not isinstance(page_runs, list):
            raise SystemExit("Workflow-Runs-Antwort enthält keine Liste")
        runs.extend(page_runs)
        if len(page_runs) < 100:
            break
        page += 1
    return runs


def run_has_artifact(repo: str, run_id: int, artifact_name: str) -> bool:
    page = 1
    while True:
        payload = gh_json(
            f"repos/{repo}/actions/runs/{run_id}/artifacts?per_page=100&page={page}"
        )
        artifacts = payload.get("artifacts") or []
        if not isinstance(artifacts, list):
            return False
        for artifact in artifacts:
            if (
                artifact.get("name") == artifact_name
                and artifact.get("expired") is False
            ):
                return True
        if len(artifacts) < 100:
            return False
        page += 1


def find_archive_run(
    repo: str, workflow: str, scenario_slug: str, branch: str | None
) -> int | None:
    workflow_name = workflow.rsplit("/", 1)[-1]
    artifact_name = f"pareo-archive-{scenario_slug}"
    runs = list_successful_runs(repo, workflow_name, branch)
    runs.sort(key=lambda r: str(r.get("created_at") or ""), reverse=True)
    for run in runs:
        path = str(run.get("path") or "")
        if path and path.rsplit("/", 1)[-1] != workflow_name:
            continue
        if run.get("event") != "workflow_dispatch" or run.get("conclusion") != "success":
            continue
        if branch and run.get("head_branch") and run.get("head_branch") != branch:
            continue
        run_id = run.get("id")
        if not isinstance(run_id, int):
            continue
        if run_has_artifact(repo, run_id, artifact_name):
            return run_id
    return None


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True)
    parser.add_argument("--workflow", required=True)
    parser.add_argument("--scenario-slug", required=True)
    parser.add_argument("--branch")
    args = parser.parse_args(argv)
    run_id = find_archive_run(
        args.repo, args.workflow, args.scenario_slug, args.branch
    )
    if run_id is None:
        print(
            f"Kein erfolgreicher Workflow-Run mit pareo-archive-{args.scenario_slug} gefunden",
            file=sys.stderr,
        )
        raise SystemExit(1)
    print(run_id)


if __name__ == "__main__":
    main()
