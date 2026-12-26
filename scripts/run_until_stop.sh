#!/usr/bin/env bash
# G23 wrapper: dispatch pareo-round.yml rounds until merge_meta.json says stop.
# pareo-round.yml can auto-chain itself (auto_chain default true). This script
# always passes auto_chain=false so the workflow does not start a second chain.
set -euo pipefail

usage() {
  cat <<'EOF'
usage: run_until_stop.sh <scenario> [options]

Dispatches pareo-round.yml for round_index = start, start+1, ... and stops when
round-<k>/merge_meta.json reports stop_recommended=true. Each follow-up round
receives the previous successful merge run as prior_workflow_run_id.
Every dispatch sets auto_chain=false. The workflow can otherwise chain itself;
this script remains the external controller and fallback.

Options:
  --repo OWNER/REPO      GitHub repository (default: $PAREO_REPO or 5imonk/pareo)
  --ref REF              Git ref for workflow_dispatch (default: current branch)
  --start-round N        First round index (default: 0)
  --prior-run-id ID      Prior merge run id for start-round > 0 (optional)
  --max-rounds N         Safety cap on dispatched rounds (default: 50)
  --workflow NAME        Workflow file or name (default: pareo-round.yml)
  --poll-seconds N       Seconds between run lookup attempts (default: 5)
  --ignore-stop          Continue even when stop_recommended=true
  --dry-run              Print planned commands without calling gh
  --help                 Show this help

Environment:
  PAREO_REPO             Default repository if --repo is omitted
EOF
}

root="$(cd "$(dirname "$0")/.." && pwd)"
scenario=""
repo="${PAREO_REPO:-5imonk/pareo}"
ref=""
start_round=0
prior_run_id=""
max_rounds=50
workflow="pareo-round.yml"
poll_seconds=5
ignore_stop=false
dry_run=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --repo) repo="${2:?--repo braucht einen Wert}"; shift 2 ;;
    --ref) ref="${2:?--ref braucht einen Wert}"; shift 2 ;;
    --start-round) start_round="${2:?--start-round braucht eine Zahl}"; shift 2 ;;
    --prior-run-id) prior_run_id="${2:?--prior-run-id braucht eine ID}"; shift 2 ;;
    --max-rounds) max_rounds="${2:?--max-rounds braucht eine Zahl}"; shift 2 ;;
    --workflow) workflow="${2:?--workflow braucht einen Wert}"; shift 2 ;;
    --poll-seconds) poll_seconds="${2:?--poll-seconds braucht eine Zahl}"; shift 2 ;;
    --ignore-stop) ignore_stop=true; shift ;;
    --dry-run) dry_run=true; shift ;;
    --help|-h) usage; exit 0 ;;
    --*) echo "Unbekannte Option: $1" >&2; usage >&2; exit 2 ;;
    *)
      if [[ -n "$scenario" ]]; then
        echo "Nur ein Szenario erlaubt (bereits: $scenario)" >&2
        exit 2
      fi
      scenario="$1"
      shift
      ;;
  esac
done

if [[ -z "$scenario" ]]; then
  usage >&2
  exit 2
fi
if ! [[ "$start_round" =~ ^[0-9]+$ ]] || ! [[ "$max_rounds" =~ ^[1-9][0-9]*$ ]] || ! [[ "$poll_seconds" =~ ^[1-9][0-9]*$ ]]; then
  echo "start-round/max-rounds/poll-seconds müssen ganze Zahlen sein (max-rounds, poll-seconds ≥ 1)" >&2
  exit 2
fi
if [[ -z "$ref" ]]; then
  ref="$(git -C "$root" rev-parse --abbrev-ref HEAD 2>/dev/null || true)"
  if [[ -z "$ref" || "$ref" == "HEAD" ]]; then
    echo "--ref fehlt und aktueller Branch ist nicht auflösbar" >&2
    exit 2
  fi
fi
if [[ ! -f "$root/ci/scenarios/$scenario" ]]; then
  echo "Warnung: $root/ci/scenarios/$scenario nicht gefunden (Workflow erwartet Szenario unter ci/scenarios/)" >&2
fi
if ! $dry_run && ! command -v gh >/dev/null 2>&1; then
  echo "gh nicht gefunden" >&2
  exit 127
fi

shard_timeout_args=()
if [[ "$workflow" == *pareo-round* ]]; then
  shard_timeout_s=21600
  if [[ -f "$root/ci/scenarios/$scenario" ]]; then
    shard_timeout_s="$(python3 - "$root/ci/scenarios/$scenario" <<'PY'
import json, math, sys
try:
    data = json.load(open(sys.argv[1], encoding="utf-8"))
    value = float(data.get("eval_timing", {}).get("shard_job_timeout_s", 21600))
    if not math.isfinite(value) or value <= 0:
        value = 21600.0
except Exception:
    value = 21600.0
print(value)
PY
)"
  fi
  shard_timeout_minutes="$(python3 -c 'import math, sys; print(max(1, math.ceil(float(sys.argv[1]) / 60.0)))' "$shard_timeout_s")"
  shard_timeout_args=(-f "shard_timeout_minutes=${shard_timeout_minutes}")
fi

round="$start_round"
prior="$prior_run_id"

for ((dispatched = 0; dispatched < max_rounds; dispatched++)); do
  dispatch=(gh workflow run "$workflow" --repo "$repo" --ref "$ref"
    -f "scenario=$scenario" -f "round_index=$round" -f "auto_chain=false"
    "${shard_timeout_args[@]}")
  if [[ "$round" != "0" && -n "$prior" ]]; then
    dispatch+=(-f "prior_workflow_run_id=$prior")
  fi
  if $dry_run; then
    printf 'DRY-RUN round %s: ' "$round"
    printf '%q ' "${dispatch[@]}"
    printf '\n'
    prior="previous-run-id"
    round=$((round + 1))
    continue
  fi

  dispatch_since="$(python3 -c 'import datetime; print((datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(seconds=30)).strftime("%Y-%m-%dT%H:%M:%SZ"))')"

  echo "Dispatch round $round: scenario=$scenario ref=$ref${prior:+ prior=$prior}"
  "${dispatch[@]}"

  run_id=""
  for ((attempt = 0; attempt < 30; attempt++)); do
    runs_json="$(gh run list --repo "$repo" --workflow "$workflow" \
      --branch "$ref" --event workflow_dispatch --limit 100 \
      --json databaseId,createdAt,displayTitle)"
    run_id="$(python3 - "$runs_json" "$scenario" "$round" "$dispatch_since" <<'PY'
import datetime
import json
import sys

runs = json.loads(sys.argv[1])
scenario, round_index, since_raw = sys.argv[2], sys.argv[3], sys.argv[4]
expected = {
    f"pareo {scenario} r{round_index}",
    f"pareo-mock {scenario} r{round_index}",
}


def parse_ts(value: str) -> datetime.datetime:
    return datetime.datetime.fromisoformat(value.replace("Z", "+00:00"))


since = parse_ts(since_raw)
matches = []
for run in runs:
    title = str(run.get("displayTitle") or "")
    if title not in expected:
        continue
    try:
        created = parse_ts(str(run.get("createdAt") or ""))
    except ValueError:
        continue
    if created >= since:
        matches.append((created, int(run["databaseId"])))
matches.sort(reverse=True)
print(matches[0][1] if matches else "")
PY
)"
    [[ -n "$run_id" ]] && break
    sleep "$poll_seconds"
  done
  if [[ -z "$run_id" ]]; then
    echo "Kein neuer Workflow-Run für Runde $round gefunden" >&2
    exit 1
  fi
  echo "Round $round run_id=$run_id"

  if ! gh run watch "$run_id" --repo "$repo" --exit-status; then
    echo "Workflow-Run $run_id ist fehlgeschlagen (gh run view $run_id --log-failed)" >&2
    exit 1
  fi

  tmp="$(mktemp -d)"
  if ! gh run download "$run_id" --repo "$repo" \
    --name "pareo-state-round-$round" --dir "$tmp"; then
    echo "Artifact pareo-state-round-$round von Run $run_id nicht ladbar" >&2
    rm -rf "$tmp"
    exit 1
  fi
  meta_path="$(find "$tmp" -type f -path "*/round-$round/merge_meta.json" -print -quit)"
  if [[ -z "$meta_path" ]]; then
    echo "merge_meta.json für Runde $round nicht im Artifact gefunden" >&2
    rm -rf "$tmp"
    exit 1
  fi

  stop="$(python3 - "$meta_path" <<'PY'
import json
import sys

meta = json.load(open(sys.argv[1]))
print(
    "merge_meta round={round_index} n_ok={n_ok} hv={hv} "
    "stop_recommended={stop_recommended} reasons={stop_reasons}".format(
        round_index=meta.get("round_index"),
        n_ok=meta.get("n_ok"),
        hv=meta.get("hv"),
        stop_recommended=str(meta.get("stop_recommended")).lower(),
        stop_reasons=meta.get("stop_reasons"),
    ),
    file=sys.stderr,
)
print("1" if meta.get("stop_recommended") else "0")
PY
)"
  rm -rf "$tmp"

  if [[ "$stop" == "1" ]] && ! $ignore_stop; then
    echo "stop_recommended=true nach Runde $round — fertig"
    exit 0
  fi
  if [[ "$stop" == "1" ]]; then
    echo "Warnung: stop_recommended=true nach Runde $round, fahre wegen --ignore-stop fort" >&2
  fi
  prior="$run_id"
  round=$((round + 1))
done

if $dry_run; then
  exit 0
fi
echo "max-rounds=$max_rounds erreicht, ohne stop_recommended=true" >&2
exit 2
