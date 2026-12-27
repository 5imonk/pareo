#!/usr/bin/env python3
"""Tests für CI-Helferskripte (Szenario-Patcher, Pfadnormalisierung, Archivsuche)."""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import ci_prepare_data as prep  # noqa: E402
import ci_prepare_eval_scenario as patcher  # noqa: E402
import ci_stage_artifacts as stage  # noqa: E402
import failed_shard_jobs as shards  # noqa: E402
import find_archive_run as finder  # noqa: E402


class PrepareDataPathTests(unittest.TestCase):
    def test_normalize_strips_only_explicit_dot_slash(self) -> None:
        self.assertEqual(prep.normalize_path("./external/rialto.arff"), "external/rialto.arff")
        self.assertEqual(prep.normalize_path(".hidden/file.arff"), ".hidden/file.arff")
        self.assertEqual(prep.normalize_path("external/./rialto.arff"), "external/./rialto.arff")

    def test_normalize_rejects_parent_traversal(self) -> None:
        for value in ("../secret.arff", "external/../secret.arff", "external/.."):
            with self.assertRaises(SystemExit):
                prep.normalize_path(value)


class WorkflowContractTests(unittest.TestCase):
    def test_mock_path_filter_includes_round_workflow(self) -> None:
        text = (ROOT / ".github/workflows/pareo-mock.yml").read_text(encoding="utf-8")
        self.assertEqual(text.count("'.github/workflows/pareo-round.yml'"), 2)

    def test_round_workflow_timeout_uses_dispatch_input(self) -> None:
        text = (ROOT / ".github/workflows/pareo-round.yml").read_text(encoding="utf-8")
        self.assertIn("shard_timeout_minutes:", text)
        self.assertIn(
            "timeout-minutes: ${{ fromJSON(inputs.shard_timeout_minutes) }}", text
        )
        self.assertEqual(text.count("shard_timeout_minutes=${SHARD_TIMEOUT_MINUTES}"), 2)
        self.assertIn("eval_timing", text)

    def test_merge_jobs_pass_workflow_run_start(self) -> None:
        for name in ("pareo-round.yml", "pareo-mock.yml"):
            text = (ROOT / ".github/workflows" / name).read_text(encoding="utf-8")
            self.assertIn("/actions/runs/${GITHUB_RUN_ID}", text, name)
            self.assertIn("--round-start-unix-s", text, name)

    def test_workflows_stage_slim_artifacts_and_node24_pins(self) -> None:
        for name in ("pareo-round.yml", "pareo-mock.yml"):
            text = (ROOT / ".github/workflows" / name).read_text(encoding="utf-8")
            self.assertIn("scripts/ci_stage_artifacts.py plan", text, name)
            self.assertIn("scripts/ci_stage_artifacts.py shard", text, name)
            self.assertIn("scripts/ci_stage_artifacts.py state", text, name)
            self.assertIn("path: artifact-plan", text, name)
            self.assertIn("path: artifact-shard", text, name)
            self.assertIn("path: artifact-state", text, name)
            self.assertNotIn("path: out\n          retention-days", text, name)
            self.assertNotIn(
                "path: out/round-${{ inputs.round_index }}/shard-", text, name
            )
            self.assertNotIn(
                "path: out/round-${{ github.event_name == 'workflow_dispatch' && inputs.round_index || '0' }}/shard-",
                text,
                name,
            )
            self.assertNotIn("actions/checkout@v4", text, name)
            self.assertNotIn("actions/upload-artifact@v4", text, name)
            self.assertNotIn("actions/download-artifact@v4", text, name)
            self.assertIn("actions/checkout@v6", text, name)
            self.assertIn("actions/upload-artifact@v6", text, name)
            self.assertIn("actions/download-artifact@v7", text, name)
        round_text = (ROOT / ".github/workflows/pareo-round.yml").read_text(encoding="utf-8")
        self.assertNotIn("actions/cache/restore@v4", round_text)
        self.assertNotIn("actions/cache/save@v4", round_text)
        self.assertIn("actions/cache/restore@v5", round_text)
        self.assertIn("actions/cache/save@v5", round_text)

    def test_run_until_stop_forwards_shard_timeout(self) -> None:
        result = subprocess.run(
            [
                "bash",
                str(ROOT / "scripts/run_until_stop.sh"),
                "mock_smoke.json",
                "--ref",
                "main",
                "--max-rounds",
                "1",
                "--dry-run",
            ],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        )
        self.assertIn("shard_timeout_minutes=360", result.stdout)


class PrepareEvalScenarioTests(unittest.TestCase):
    def test_replaces_separate_and_equals_data_dir(self) -> None:
        self.assertEqual(
            patcher.patch_eval_args(["--data-dir", "/old", "--file", "x"], "/new"),
            ["--data-dir", "/new", "--file", "x"],
        )
        self.assertEqual(
            patcher.patch_eval_args(["--data-dir=/old", "--file", "x"], "/new"),
            ["--data-dir", "/new", "--file", "x"],
        )

    def test_prepends_data_dir_when_absent(self) -> None:
        self.assertEqual(
            patcher.patch_eval_args(["--file", "x"], "/new"),
            ["--data-dir", "/new", "--file", "x"],
        )


class FindArchiveRunTests(unittest.TestCase):
    def test_filters_workflow_success_expired_and_branch_with_pagination(self) -> None:
        calls: list[str] = []

        def fake_gh(endpoint: str) -> dict:
            calls.append(endpoint)
            if "workflows/pareo-round.yml/runs" in endpoint:
                if "&page=1" in endpoint:
                    return {
                        "workflow_runs": [
                            {
                                "id": 10,
                                "path": ".github/workflows/pareo-round.yml",
                                "event": "workflow_dispatch",
                                "conclusion": "success",
                                "head_branch": "main",
                                "created_at": "2026-01-03T00:00:00Z",
                            }
                        ]
                        + [
                            {
                                "id": 100 + i,
                                "path": ".github/workflows/pareo-round.yml",
                                "event": "workflow_dispatch",
                                "conclusion": "success",
                                "head_branch": "main",
                                "created_at": "2026-01-01T00:00:00Z",
                            }
                            for i in range(99)
                        ]
                    }
                return {
                    "workflow_runs": [
                        {
                            "id": 11,
                            "path": ".github/workflows/pareo-round.yml",
                            "event": "workflow_dispatch",
                            "conclusion": "success",
                            "head_branch": "main",
                            "created_at": "2026-01-04T00:00:00Z",
                        }
                    ]
                }
            if "/runs/10/artifacts" in endpoint:
                return {
                    "artifacts": [
                        {"name": "pareo-archive-slug", "expired": True}
                    ]
                }
            if "/runs/11/artifacts" in endpoint:
                return {
                    "artifacts": [
                        {"name": "pareo-archive-slug", "expired": False}
                    ]
                }
            return {"artifacts": []}

        original = finder.gh_json
        finder.gh_json = fake_gh
        try:
            run_id = finder.find_archive_run(
                "o/r", "pareo-round.yml", "slug", "main"
            )
        finally:
            finder.gh_json = original
        self.assertEqual(run_id, 11)
        self.assertTrue(any("page=2" in c for c in calls))


class FailedShardJobsTests(unittest.TestCase):
    def test_extracts_failed_matrix_shard_indices(self) -> None:
        self.assertEqual(shards.shard_index_from_name("shard (0)"), 0)
        self.assertEqual(shards.shard_index_from_name("shard (shard_index: 12)"), 12)
        self.assertIsNone(shards.shard_index_from_name("merge"))

        original = shards.list_jobs
        shards.list_jobs = lambda repo, run_id: [
            {"name": "build-pareo", "conclusion": "success"},
            {"name": "shard (0)", "conclusion": "success"},
            {"name": "shard (1)", "conclusion": "failure"},
            {"name": "shard (2)", "conclusion": "cancelled"},
        ]
        try:
            self.assertEqual(shards.failed_shards("o/r", 1), [1, 2])
        finally:
            shards.list_jobs = original


class StageArtifactsTests(unittest.TestCase):
    def _write(self, path: Path, text: str = "x") -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def _fat_tree(self, root: Path, round_index: int) -> None:
        self._write(root / "global" / "archive.csv", "archive")
        self._write(root / "global" / "archive_meta.json", "{}")
        self._write(root / "global" / "pareto_front_latest.csv", "front")
        round_dir = root / f"round-{round_index}"
        for name in stage.ROUND_FILES:
            self._write(round_dir / name, name)
        shard = round_dir / "shard-0"
        self._write(shard / "trials.csv", "trials")
        self._write(shard / "shard_meta.json", "{}")
        self._write(shard / "trial-0" / "seed-0" / "runs" / "run.json", "{}")
        self._write(round_dir / "round-secret.txt", "no")

    def test_fat_tree_keeps_only_contract_files(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "out"
            dest = Path(tmp) / "artifact-state"
            self._fat_tree(root, 0)
            stage.stage_state(root, 0, dest)
            files = sorted(
                str(path.relative_to(dest)).replace("\\", "/")
                for path in dest.rglob("*")
                if path.is_file()
            )
            self.assertEqual(
                files,
                [
                    "global/archive.csv",
                    "global/archive_meta.json",
                    "global/pareto_front_latest.csv",
                    "round-0/merge_meta.json",
                    "round-0/next_regions.json",
                    "round-0/pareto_front_delta.csv",
                    "round-0/plan.json",
                    "round-0/regions.csv",
                    "round-0/shard-0/shard_meta.json",
                    "round-0/shard-0/trials.csv",
                    "round-0/trials.csv",
                ],
            )

    def test_plan_round_gt_zero_keeps_global(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "out"
            dest = Path(tmp) / "artifact-plan"
            self._fat_tree(root, 0)
            self._write(root / "round-1" / "plan.json", "plan")
            stage.stage_plan(root, 1, dest)
            files = sorted(
                str(path.relative_to(dest)).replace("\\", "/")
                for path in dest.rglob("*")
                if path.is_file()
            )
            self.assertEqual(
                files,
                [
                    "global/archive.csv",
                    "global/archive_meta.json",
                    "global/pareto_front_latest.csv",
                    "round-1/plan.json",
                ],
            )

    def test_missing_optional_hv_scale_bounds_is_ok(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "out"
            dest = Path(tmp) / "artifact-state"
            self._fat_tree(root, 0)
            self.assertFalse((root / "global" / "hv_scale_bounds.json").exists())
            stage.stage_state(root, 0, dest)
            self.assertFalse((dest / "global" / "hv_scale_bounds.json").exists())
            self.assertTrue((dest / "global" / "archive.csv").is_file())

    def test_shard_stage_drops_seed_reports(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "out"
            dest = Path(tmp) / "artifact-shard"
            self._fat_tree(root, 0)
            stage.stage_shard(root, 0, 0, dest)
            files = sorted(path.name for path in dest.iterdir())
            self.assertEqual(files, ["shard_meta.json", "trials.csv"])


if __name__ == "__main__":
    unittest.main()
