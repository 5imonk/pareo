#!/usr/bin/env python3
"""Pfad→Provider-Auflösung für gitignored sdo-data-Cuts."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))

import ci_prepare_data as prep  # noqa: E402


def write_data_tree(root: Path) -> Path:
    data = root / "data"
    (data / "providers").mkdir(parents=True)
    fixture = Path(__file__).resolve().parent / "fixtures" / "sdo_data_manifest.toml"
    (data / "providers" / "manifest.toml").write_text(fixture.read_text(encoding="utf-8"), encoding="utf-8")
    return data


def scenario(**overrides: object) -> dict:
    doc = {
        "dataset": {"rel_path": "external/rialto.arff"},
        "eval": {"args": ["--file", "external/rialto.arff"]},
    }
    doc.update(overrides)
    return doc


class PrepareDataTests(unittest.TestCase):
    def test_rialto_maps_to_rialto_provider(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            data = write_data_tree(Path(tmp))
            resolved = prep.resolve_dataset(scenario(), data)
            self.assertTrue(resolved["need_external"])
            self.assertEqual(resolved["providers"], ["rialto"])
            self.assertEqual(resolved["paths"], ["external/rialto.arff"])

    def test_committed_stream_needs_no_fetch(self) -> None:
        doc = {
            "dataset": {"rel_path": "synthetic/nonstat_clean/nonstatdata_clean_1.arff"},
            "eval": {"args": ["--file", "synthetic/nonstat_clean/nonstatdata_clean_1.arff"]},
        }
        resolved = prep.resolve_dataset(doc, None)
        self.assertFalse(resolved["need_external"])
        self.assertEqual(resolved["providers"], [])

    def test_skab_file_maps_to_skab_folder_provider(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            data = write_data_tree(Path(tmp))
            doc = {
                "dataset": {"rel_path": "external/skab/valve1_0.arff"},
                "eval": {"args": ["--file", "external/skab/valve1_0.arff"]},
            }
            resolved = prep.resolve_dataset(doc, data)
            self.assertEqual(resolved["providers"], ["skab"])

    def test_unknown_external_path_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            data = write_data_tree(Path(tmp))
            doc = {
                "dataset": {"rel_path": "external/missing.arff"},
                "eval": {"args": ["--file", "external/missing.arff"]},
            }
            with self.assertRaises(SystemExit):
                prep.resolve_dataset(doc, data)

    def test_flat_cut_does_not_claim_unlisted_siblings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            data = write_data_tree(Path(tmp))
            manifest = data / "providers" / "manifest.toml"
            manifest.write_text(
                '[providers.rialto]\n[[providers.rialto.files]]\noutput = "external/rialto.arff"\n',
                encoding="utf-8",
            )
            doc = {
                "dataset": {"rel_path": "external/not-rialto.arff"},
                "eval": {"args": ["--file", "external/not-rialto.arff"]},
            }
            with self.assertRaises(SystemExit):
                prep.resolve_dataset(doc, data)

    def test_check_and_stage_require_the_cut(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = write_data_tree(root)
            paths = ["external/rialto.arff"]
            with self.assertRaises(SystemExit):
                prep.check_files(paths, data)
            cut = data / "external" / "rialto.arff"
            cut.parent.mkdir(parents=True)
            cut.write_text("@data\n", encoding="utf-8")
            prep.check_files(paths, data)
            out = root / "cuts"
            prep.stage_files(paths, data, out)
            self.assertTrue((out / "external" / "rialto.arff").is_file())

    def test_describe_cli_reads_rialto_scenario_shape(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = write_data_tree(root)
            scenario_path = root / "rialto.json"
            scenario_path.write_text(json.dumps(scenario()), encoding="utf-8")
            prep.main(
                [
                    "describe",
                    "--scenario",
                    str(scenario_path),
                    "--data-dir",
                    str(data),
                ]
            )


if __name__ == "__main__":
    unittest.main()
