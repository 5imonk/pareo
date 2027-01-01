# pareo

Regionsbasierte **Pareto-Hyperparametersuche** für genau zwei KPIs über einen beliebigen **Blackbox-Eval-Subprozess**. Regionen werden als Trust-Regions (Hyperboxen) verwaltet, als Shards parallel ausgewertet und pro Runde zu einer kumulativen Pareto-Front, einem Archiv und `next_regions.json` gemergt. Der Zustand liegt in CSV-Dateien und Artefakten — kein zentraler Study-Server, geeignet für ephemere CI- und GitHub-Actions-Läufe.

**Status:** v0.3.0; Mock- und Eval-Workflow, automatische Runden-Verkettung in GitHub Actions und v2-Seed-Hoheit (`source=pareo`) sind im Kern umgesetzt. Die vollständige Spezifikation steht in [`KONZEPT.md`](KONZEPT.md).

## Was Pareo macht

- **Eval-Vertrag:** Pareo startet `eval.binary` mit den aufgelösten Parametern (`eval.args`) und liest zwei deklarierte Spalten aus der CSV (`eval.csv`, `eval.csv_columns`). Das Eval ist ein beliebiges CLI; Pareo prüft keine Eval-internen Such- oder Seed-Argumente.
- **Regionen und Merge:** `plan-round` plant Regionen, `run-shard` wertet eine Region aus, `merge-round` dedupliziert (Hash und ε-Dominanz), aktualisiert Front/Archiv und schreibt `next_regions.json` für die Folgerunde.
- **Seeds (v2):** Mit `repeat_aggregation.source = "pareo"` startet Pareo pro Trial `K = eval.n_repeats` Eval-Subprozesse mit den Seeds `eval.seed_base .. eval.seed_base+K-1` (`{seed}` in `eval.args`) und aggregiert die Zeilen sense-aware pro Objective. Alle `K` Seeds müssen erfolgreich sein; es gibt keine Teilaggregation.
- **Stopp und Budget:** `stop.max_rounds`, `stop.max_evals`, `hv_eps`/`hv_patience`, `compute_budget_s` und `wall_budget_s` steuern das Ende. `eval_timing.trial_timeout_s` begrenzt einen Trial (bei v2 die gesamte Seed-Gruppe).
- **Orchestrierung:** Pro Runde entsteht ein Plan, eine Shard-Matrix und ein Merge. In GitHub Actions kann der Merge-Job die Folgerunde automatisch starten; alternativ steuert `scripts/run_until_stop.sh` die Runden von einem Host aus.

## Dokumentation

| Datei | Inhalt |
|--------|--------|
| [KONZEPT.md](KONZEPT.md) | Vollständige Spezifikation, Schema, Stopp-/Merge-Semantik, v2-Seeds (§16) |
| [PARAMETER.md](PARAMETER.md) | Operator-Referenz: jedes Szenariofeld mit Default, Wirkung und Wechselwirkungen, CLI-/GA-Inputs, Artefakte |
| [OFFENE_PUNKTE.md](OFFENE_PUNKTE.md) | Review-Backlog: Schwachstellen, Robustheitslücken und zurückgestellte Themen |
| [REFERENZEN.md](REFERENZEN.md) | Literatur, Software und Links |
| [AGENTS.md](AGENTS.md) | Kurzkontext für Beiträge und Agenten |
| [trials/](trials/) | Messberichte und Protokolle zu Mock-/Live-Läufen |
| [benches/README.md](benches/README.md) | Inventar lokaler Mock-Benches: Case, Status, Illustration |

## Build und CLI

```bash
cargo build --release
```

```text
pareo validate-space --scenario <scenario.json> [--mock-eval] [--probe]
pareo plan-round     --scenario <scenario.json> --out-dir out --round-index 0 [--mock-eval]
pareo plan-round     --scenario <scenario.json> --out-dir out --round-index <k+1> --from-round <k> [--mock-eval]
pareo run-shard      --scenario <scenario.json> --out-dir out --round-index 0 --shard-index 0 [--mock-eval]
pareo merge-round    --scenario <scenario.json> --out-dir out --round-index 0 [--mock-eval]
pareo run-local      --scenario <scenario.json> --out-dir out --rounds N [--mock-eval]
pareo run-baseline   --scenario <scenario.json> --out-dir out --budget N --sampler lhs|sobol [--mock-eval]
```

- `MOCK_EVAL=1` wirkt wie `--mock-eval` und ersetzt das Eval durch deterministische Mock-Werte (ohne externen Prozess).
- `validate-space` prüft Schema, Aggregatoren, Timing, Hash-Felder und — ohne Mock — die deklarierte `dataset.rel_path`-Datei. `--probe` fährt zusätzlich einen Mini-Eval.
- `run-local --rounds N` führt Plan, Shards und Merge sequenziell in einem Prozess aus und beendet vorzeitig bei `stop_recommended=true`.
- `plan-round --from-round k --round-index k+1` stellt lokal den gemergten Stand nach Runde k wieder her. Spätere Rundenordner wandern nach `rollback-backup-*`. Auto-Chain nutzt das Flag nicht.
- Ausgaben: `out/global/archive.csv`, `out/global/pareto_front_latest.csv`, `out/global/archive_meta.json` sowie pro Runde `out/round-<k>/trials.csv`, `regions.csv`, `next_regions.json`, `merge_meta.json` und `shard-<i>/…`. `trials.csv` enthält `eval_seeds`; heißt ein Objective `elapsed_s`, steht die Pareo-Walltime in `pareo_elapsed_s`.

## Szenario

Ein Szenario ist eine JSON-Datei. Die wichtigsten Felder:

- **`objectives`:** genau zwei `{ "name": …, "sense": "min" | "max" }`. Die Reihenfolge bestimmt die Tie-Break-Präferenz.
- **`space.specs`:** `role` (`fixed` oder `search`) und `mode` (`fixed`, `range`, `log_range`, `log_int`, `list`, `log_list`), optional `step`, `values`, `count` und `log_base` (`2` Default oder `10`). `log_int` erlaubt alle ganzen Zahlen in `lo..=hi`; `range` mit `step` trifft jeden Rasterpunkt `lo + k*step ≤ hi`; `list`/`log_list` nutzen genau die deklarierten bzw. per `count` erzeugten Werte. Mindestens ein `search`-Parameter ist nötig; `validate-space` warnt bei kollabierten oder ausgedünnten Gittern.
- **`eval`:** `binary`, `args` mit Platzhaltern `{out_dir}`, `{seed}` und `{<param>}`, `csv` (Default `summary.csv`), `csv_columns` (muss beide Objective-Namen enthalten), `repeat_rows` (`per_seed` oder `aggregated`), `n_repeats`, `seed_base`, optional `identity` (freie Provenance-Map). Absolute Pfade sind empfohlen, weil das Eval im Trial-Verzeichnis läuft.
- **`repeat_aggregation`:**
  - Legacy `source = "eval"`: Das Eval liefert bereits aggregierte Werte (`repeat_rows = "aggregated"`, typischerweise `repeat_agg = "identity"`); `eval.invocation`/`eval.forbidden_args` werden ignoriert.
  - v2 `source = "pareo"`: Pflicht sind `eval.repeat_rows = "per_seed"` und ein `{seed}`-Platzhalter in `eval.args`. Jeder Seed-Subprozess schreibt genau eine CSV-Zeile unter `trial-<t>/seed-<s>/`. Datei-/CSV-Syntaxfehler (CSV fehlt/unlesbar, Exit ≠ 0) werden `eval_error`; eine lesbare CSV mit fehlender Zielspalte, falscher Zeilenanzahl oder NaN/Inf-Werten wird `invalid_metric`. Aggregiert wird pro Objective über `per_objective` (Fallback: `repeat_agg`/`repeat_agg_param`, Default `0.5`). Unterstützt werden `median`, `mean`, `min`, `max`, `best`, `worst`, `penalized-median`, `mean-std`, `cvar`, `lower-bound` sowie `identity`/`eval` (Passthrough nur bei einer Zeile/K=1). Parameter müssen endlich und ≥ 0 sein, `cvar` in `(0, 1]`; `min`/`max` sind wörtlich, die übrigen Aggregatoren sense-aware. Für ein `elapsed_s`-Objective ist `mean` empfohlen.
- **`sampler` / `sampler_threshold`:** `lhs` (Default), `sobol`, `nsga2`, `smsemoa` oder `auto`; `auto` nutzt Sobol bis einschließlich `sampler_threshold` (Default 32) und darüber NSGA-II (mindestens 4 Trials/Shard). `smsemoa` ist ein optionaler steady-state HV-Sampler für große Shards; unter 4 Trials/Shard Fallback Sobol. Empfehlung nach Fläche und Shard-Budget: [`PARAMETER.md`](PARAMETER.md) Abschnitt 5.
- **`pareto`:** `epsilon` (Laumanns-ε), optional `epsilon_auto` (`factor`, `min_trials`, optional `max`), `hv_scale` (`running` oder `fixed_after_round` mit `hv_scale_fixed_after_round`).
- **`eval_timing`:** `expected_trial_elapsed_s`, `trial_timeout_s`, `shard_wall_budget_s`, `shard_job_timeout_s` (Default 21600 = 6 h; Workflow-`timeout-minutes` wird daraus abgeleitet), `trials_per_shard`, `trials_per_shard_mode` (`fixed` oder `auto`; `auto` schätzt aus Archiv-`p95(elapsed_s)` ab `use_archive_p95_after_round`).
- **`max_regions`, `max_evals`, `stop`, `dataset.rel_path`, `scenario_seed`, `fill_regions`, `region.anisotropic`:** Regionen-/Budgetgrenzen, Stopp-Kriterien, Datensatzdatei für Validierung/Hash, Proposal-RNG-Seed, optionales Auffüllen freier Slots und optional anisotrope Trust-Boxen (`L_i`, Default aus).

Das vollständige Schema steht in [`KONZEPT.md`](KONZEPT.md) §5 und §16; jedes Feld mit Default, Wirkung und Wechselwirkungen in [`PARAMETER.md`](PARAMETER.md).

## Tests

```bash
cargo test                              # Kern + MockEvalBackend, ohne externes Eval
python3 tests/test_ci_prepare_data.py   # Cut-/Provider-Auflösung für die Referenz-CI
python3 tests/test_ci_scripts.py        # Szenario-Patcher, Pfadnormalisierung, Archivsuche, Artifact-Staging
python3 scripts/bench_local.py          # lokale Mock-Benches + Illustration, Inventar benches/README.md
```

Die Integrationstests unter `tests/` decken unter anderem Eval-Vertrag, v2-Seed-Gruppen, Timeouts, Aggregation, Provenance, den Mock-E2E-Lauf, das G20-Gate und den multimodalen Stresstest P3-8 ab. Der Mock-CI-Workflow `.github/workflows/pareo-mock.yml` läuft mit `MOCK_EVAL=1` (2 Regionen × 5 Trials) und braucht kein externes Eval. Protokolle: [`trials/G20.md`](trials/G20.md), [`trials/P38.md`](trials/P38.md). Lokale Messsuite mit Illustration: [`benches/README.md`](benches/README.md), letzter Lauf [`trials/BENCH.md`](trials/BENCH.md).

## GitHub Actions

Die mitgelieferten Workflows sind ein Referenz-Setup mit `pareo-round.yml`: Ein Workflow-Run führt genau **eine Runde** aus (`plan` → Matrix-`shard` → `merge`).

Ein Start mit `round_index=0` verkettet die Folgerunden automatisch, solange `auto_chain=true` (Default), alle Shards erfolgreich sind, `stop_recommended=false` und `round_index + 1 < chain_max_rounds` (Default 50, also Runden 0 bis 49). Der fachliche Stopp bleibt `stop.max_rounds` im Szenario. Der Merge-Job braucht `actions: write`; die Workflow-Datei muss auf dem Default-Branch liegen. Die harte Shard-Grenze kommt aus `eval_timing.shard_job_timeout_s` (Default 6 h) und wird über den Dispatch-Input `shard_timeout_minutes` gesetzt; Auto-Chain und `run_until_stop.sh` leiten ihn automatisch aus dem Szenario ab.

```bash
# Eval-Lauf starten: läuft bis stop_recommended=true
gh workflow run pareo-round.yml --ref <branch> -f scenario=eval_smoke_ci.json -f round_index=0

# Nur eine Runde
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=0 -f auto_chain=false

# Nach einem Abbruch mit dem letzten grünen Merge-Run fortsetzen
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=1 -f prior_workflow_run_id=<run-id>
```

- Während einer Kette dasselbe Szenario nicht parallel starten. Zum Abbrechen den laufenden Run und eine bereits wartende Folgerunde abbrechen.
- Studien möglichst auf einem Tag oder unveränderten Branch starten, weil Folgerunden denselben Git-Ref erneut auschecken.
- Der Merge lädt `pareo-state-round-<k>` (State/Archiv) und behält `pareo-archive-<slug>` 90 Tage. Shard- und State-Artefakte tragen nur CSV/JSON; Seed-Reports bleiben lokal auf dem Runner. Mit `scripts/pull_ci.sh <run-id> [round-index]` landet der gemergte schlanke Stand unter `out/remote/<run-id>/`.
- Die Referenz-Workflows verdrahten ein konkretes Eval-Binary samt Toolchain- und Daten-Checkout (Refs `sdo_eval_ref`, `sdo_ref`, `mtree_ref`, `data_ref`). Für andere Evals die Build-/Checkout-Schritte und Pfade in `.github/workflows/pareo-round.yml` und `scripts/ci_prepare_eval_scenario.py` anpassen; der Pareo-Kern bleibt eval-unabhängig.
- Mock-Kette testen (nur per `workflow_dispatch`, `auto_chain` ist dort Default `false`):

```bash
gh workflow run pareo-mock.yml --ref <branch> -f scenario=mock_smoke.json -f round_index=0 -f auto_chain=true -f chain_max_rounds=2
```

**Fallback mit lokalem Host:** `scripts/run_until_stop.sh <scenario> [--ref REF] [--start-round N] [--prior-run-id ID] [--max-rounds N]` dispatcht jede Runde selbst, wartet auf den Merge, übergibt `prior_workflow_run_id` und setzt immer `auto_chain=false`, damit der Workflow keine zweite Kette startet. `--dry-run` zeigt die geplanten Aufrufe. Der Wrapper bricht bei fehlgeschlagenem Run oder fehlendem Artefakt ab und stoppt bei `stop_recommended=true` (Fortsetzen nur mit `--ignore-stop`).

## Lokaler Smoke-Test

Das Szenario `ci/scenarios/eval_smoke.json` ist ein Beispiel für ein beliebiges Eval-CLI; `eval.binary` und die Pfade in `eval.args` müssen auf die lokale Umgebung angepasst werden. Das Eval läuft mit Arbeitsverzeichnis im Trial-Ordner und muss zwei CSV-Spalten gemäß `eval.csv`/`eval.csv_columns` schreiben.

```bash
cargo run -- validate-space --scenario ci/scenarios/eval_smoke.json
cargo run -- run-local --scenario ci/scenarios/eval_smoke.json --out-dir out/eval_smoke --rounds 1
```

Bei v2-Szenarien (`source=pareo`) liegen die Rohdaten je Seed unter `out/eval_smoke/round-0/shard-<i>/trial-<t>/seed-<s>/summary.csv`; `trials.csv` und `global/archive.csv` enthalten die Zielwerte und `eval_seeds`. Mock-Lauf ohne externes Eval:

```bash
MOCK_EVAL=1 cargo run -- run-local --scenario ci/scenarios/mock_smoke.json --out-dir out/mock_smoke --rounds 1
```

## Lizenz

MIT — Copyright (c) 2026 Simon Konzett. Siehe [`LICENSE`](LICENSE). Die Angabe in `Cargo.toml` ist `license = "MIT"`.
