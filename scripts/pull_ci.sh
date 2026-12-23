#!/usr/bin/env bash
# Download the merged Pareo state into out/remote/<run-id>/.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
run_id="${1:?usage: pull_ci.sh <github-run-id> [round-index]}"
round="${2:-0}"
dest="$root/out/remote/$run_id"
mkdir -p "$dest"
gh run download "$run_id" --repo "${PAREO_REPO:-5imonk/pareo}" \
  --name "pareo-state-round-${round}" --dir "$dest"
echo "merged state: $dest"
echo "front: $dest/global/pareto_front_latest.csv"
echo "archive: $dest/global/archive.csv"
python3 - "$dest" "$round" <<'PY'
import json
import sys
from pathlib import Path

dest = Path(sys.argv[1])
round_index = sys.argv[2]
meta = dest / f"round-{round_index}" / "merge_meta.json"
if meta.is_file():
    data = json.loads(meta.read_text())
    print(
        "n_ok={n_ok} hv={hv} stop_recommended={stop} reasons={reasons}".format(
            n_ok=data.get("n_ok"),
            hv=data.get("hv"),
            stop=data.get("stop_recommended"),
            reasons=data.get("stop_reasons"),
        )
    )
PY
