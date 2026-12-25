#!/usr/bin/env python3
"""Resolve Pareo dataset paths against an sdo-data checkout.

Committed streams under synthetic/, real/, and example/ need only the
checkout. Paths under external/ are gitignored cuts: this script maps them
to provider ids from data/providers/manifest.toml so CI can fetch once.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
import tomllib
from pathlib import Path


def normalize_path(value: str) -> str:
    path = value.replace("\\", "/")
    while path.startswith("./"):
        path = path[2:]
    path = path.rstrip("/")
    if any(part == ".." for part in path.split("/")):
        raise SystemExit(f"Pfad darf kein '..' enthalten: {value!r}")
    return path


def is_external(path: str) -> bool:
    normalized = normalize_path(path)
    return normalized == "external" or normalized.startswith("external/")


def _flag(args: list[object], name: str) -> str | None:
    for index, arg in enumerate(args):
        if arg == name and index + 1 < len(args) and isinstance(args[index + 1], str):
            return args[index + 1]
        prefix = f"{name}="
        if isinstance(arg, str) and arg.startswith(prefix):
            return arg[len(prefix) :]
    return None


def scenario_dataset_paths(doc: dict) -> list[str]:
    paths: list[str] = []
    dataset = doc.get("dataset") or {}
    rel = dataset.get("rel_path") if isinstance(dataset, dict) else None
    if isinstance(rel, str) and rel.strip():
        paths.append(rel)
    args = (doc.get("eval") or {}).get("args") or []
    if isinstance(args, list):
        file_arg = _flag(args, "--file")
        if file_arg:
            paths.append(file_arg)
    seen: set[str] = set()
    ordered: list[str] = []
    for path in paths:
        key = normalize_path(path)
        if key and key not in seen:
            seen.add(key)
            ordered.append(key)
    if not ordered:
        raise SystemExit("Szenario nennt keinen dataset.rel_path und kein --file")
    return ordered


def load_manifest(data_dir: Path) -> dict:
    path = data_dir / "providers" / "manifest.toml"
    if not path.is_file():
        raise SystemExit(f"manifest fehlt: {path}")
    with path.open("rb") as handle:
        return tomllib.load(handle)


def provider_outputs(manifest: dict) -> dict[str, set[str]]:
    providers = manifest.get("providers")
    if not isinstance(providers, dict) or not providers:
        raise SystemExit("manifest.toml enthält keine providers")
    mapping: dict[str, set[str]] = {}
    for provider_id, spec in providers.items():
        outputs: set[str] = set()
        files = spec.get("files") if isinstance(spec, dict) else None
        if isinstance(files, list):
            for entry in files:
                if isinstance(entry, dict) and isinstance(entry.get("output"), str):
                    outputs.add(normalize_path(entry["output"]))
        if isinstance(spec, dict) and isinstance(spec.get("output"), str):
            outputs.add(normalize_path(spec["output"]))
        mapping[str(provider_id)] = outputs
    return mapping


def provider_for_path(path: str, outputs_by_provider: dict[str, set[str]]) -> str:
    normalized = normalize_path(path)
    if normalized in ("external", "external/*") or normalized.startswith("external/*"):
        raise SystemExit(
            f"external path {path!r} is too wide; name a provider folder or a known cut"
        )
    exact = [
        provider_id
        for provider_id, outputs in outputs_by_provider.items()
        if normalized in outputs
    ]
    if len(exact) == 1:
        return exact[0]
    if len(exact) > 1:
        raise SystemExit(f"Pfad {path!r} gehört zu mehreren Providern: {exact}")
    prefix_hits = []
    for provider_id, outputs in outputs_by_provider.items():
        folders = {str(Path(item).parent).replace("\\", "/") for item in outputs}
        if any(
            folder.startswith("external/")
            and (normalized == folder or normalized.startswith(folder + "/"))
            for folder in folders
        ):
            prefix_hits.append(provider_id)
    if len(prefix_hits) == 1:
        return prefix_hits[0]
    raise SystemExit(f"unknown external path {path!r}")


def resolve_dataset(doc: dict, data_dir: Path | None) -> dict:
    paths = scenario_dataset_paths(doc)
    external_paths = [path for path in paths if is_external(path)]
    providers: list[str] = []
    if external_paths:
        if data_dir is None:
            raise SystemExit("--data-dir ist für external/-Pfade nötig")
        outputs = provider_outputs(load_manifest(data_dir))
        found = {provider_for_path(path, outputs) for path in external_paths}
        providers = sorted(found)
    return {
        "paths": paths,
        "need_external": bool(external_paths),
        "providers": providers,
        "providers_key": "-".join(providers) if providers else "none",
    }


def check_files(paths: list[str], data_dir: Path) -> None:
    missing = [path for path in paths if not (data_dir / path).is_file()]
    if missing:
        raise SystemExit("Dataset-Datei fehlt: " + ", ".join(missing))


def stage_files(paths: list[str], data_dir: Path, out_dir: Path) -> None:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    for path in paths:
        src = data_dir / path
        if not src.is_file():
            raise SystemExit(f"Dataset-Datei fehlt: {path}")
        dest = out_dir / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dest)


def write_github_output(resolved: dict) -> None:
    output = os.environ.get("GITHUB_OUTPUT")
    if not output:
        return
    with open(output, "a", encoding="utf-8") as handle:
        handle.write(f"need_external={'true' if resolved['need_external'] else 'false'}\n")
        handle.write(f"providers={' '.join(resolved['providers'])}\n")
        handle.write(f"providers_key={resolved['providers_key']}\n")
        handle.write(f"paths={' '.join(resolved['paths'])}\n")


def load_scenario(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    describe = sub.add_parser("describe", help="Pfade und Provider ausgeben")
    describe.add_argument("--scenario", required=True)
    describe.add_argument("--data-dir")

    check = sub.add_parser("check", help="Prüfen, dass die Cut-Dateien existieren")
    check.add_argument("--scenario", required=True)
    check.add_argument("--data-dir", required=True)

    stage = sub.add_parser("stage", help="Benötigte Cuts in ein Artifact-Verzeichnis kopieren")
    stage.add_argument("--scenario", required=True)
    stage.add_argument("--data-dir", required=True)
    stage.add_argument("--out", required=True)
    return parser


def main(argv: list[str] | None = None) -> None:
    args = build_parser().parse_args(argv)
    doc = load_scenario(Path(args.scenario))
    data_dir = Path(args.data_dir) if getattr(args, "data_dir", None) else None
    resolved = resolve_dataset(doc, data_dir)
    if args.cmd == "describe":
        write_github_output(resolved)
        json.dump(resolved, sys.stdout, indent=2)
        sys.stdout.write("\n")
        return
    if data_dir is None:
        raise SystemExit("--data-dir fehlt")
    if args.cmd == "check":
        check_files(resolved["paths"], data_dir)
        print("dataset ok: " + ", ".join(resolved["paths"]))
        return
    if args.cmd == "stage":
        stage_files(resolved["paths"], data_dir, Path(args.out))
        print("staged: " + ", ".join(resolved["paths"]))
        return
    raise SystemExit(f"unbekanntes Kommando {args.cmd}")


if __name__ == "__main__":
    main()
