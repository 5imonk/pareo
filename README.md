# pareo

Regionsbasierte **Pareto-Hyperparametersuche** (2 KPIs) über einen **Blackbox-Eval-Subprozess** — primär für **GitHub Actions**: Region = Matrix-Shard, Zustand = Artifacts + CSV.

**Status:** v1 lauffähig. Mock-CI, lokaler Eval-Rauchtest und produktiver Eval-GA sind durch. Die erste Synth-Studie (`synth_nonstat_ci`, 4 Runden, 128 Trials) ist abgeschlossen. Das Dashboard liegt in `sdo-eval` unter `#pareo`. Auto-Chain in GitHub Actions: ein Start von `pareo-round.yml` läuft bis `stop_recommended=true`; der v1.1-Wrapper `scripts/run_until_stop.sh` (G23) bleibt Fallback. v1.1-Zusätze: Shard-Sampler `lhs|sobol|nsga2|auto` (G19) und optionales `pareto.epsilon_auto` (G17). G26 ist geschlossen: Pareo ist auf beliebige Evals anwendbar, Vertrag sind nur zwei Zielspalten in der Eval-CSV. **v2 (Pareo-Kern umgesetzt):** Seed-Hoheit bei Pareo (`source=pareo`), ein Eval-Subprozess pro Seed, `{seed}`-Platzhalter und sense-aware Aggregation pro Objective; Spezifikation/Status in [`KONZEPT.md`](KONZEPT.md) §16. Die Dashboard-Umstellung in `sdo-eval` steht noch aus.

## Kurz

- Ruft ein beliebiges Eval-Binary (z. B. `sdostream-clust-eval`) als Subprozess auf und liest zwei deklarierte Ziel-Spalten aus dessen CSV. Im Legacy-Pfad `source=eval` sind Eval-Interna (Suche, Seeds, Aggregation) Sache des Anwenders; mit v2 `source=pareo` steuert Pareo die Modell-Seeds (`{seed}`, `K` Subprozesse pro Trial) und aggregiert sense-aware.
- **Merge** baut kumulative Front, Archiv und `next_regions.json` für die nächste Runde.
- Kein zentrales Optuna/Ray-Storage; **Infrastruktur-First** (ephemere CI-Runs).
- Eine GA-Runde ist ein Workflow-Run. Ein Start von Runde 0 verkettet die Folgerunden in Actions bis `stop_recommended=true`. Einzelrunde: `-f auto_chain=false`. `scripts/run_until_stop.sh` bleibt Fallback.
- Das Dashboard in `sdo-eval` (`#pareo`) schreibt One-shot-Szenarien nach `ci/scenarios/` und zeigt copy-paste Commands ohne Secrets.

## Dokumentation

| Datei | Inhalt |
|--------|--------|
| [KONZEPT.md](KONZEPT.md) | Vollständige Spezifikation |
| [AGENTS.md](AGENTS.md) | Kurz-Kontext für Beiträge / Agenten |
| [REFERENZEN.md](REFERENZEN.md) | Literatur, Software, Links |
| [trials/G20.md](trials/G20.md) | G20-Gate vor dem ersten produktiven Eval-GA |
| [trials/g19_mock.md](trials/g19_mock.md) | G19-Mock-Benchmark `lhs` / `sobol` / `nsga2` bei Mini-Budget |
| [trials/v0_3_0_live.md](trials/v0_3_0_live.md) | Live-Verifikation v0.3.0 (Mock-CI + Eval-GA-Smoke) |
| [trials/g19_g17_live.md](trials/g19_g17_live.md) | Live-Verifikation G19-Sampler (`sobol`, `auto`→`nsga2`) + G17 `epsilon_auto` |
| [trials/synth_nonstat_ci.md](trials/synth_nonstat_ci.md) | Vergleich der Live-Synth-Läufe, Entscheidung zu `fill_regions` |

## CLI

```text
pareo validate-space --scenario ci/scenarios/mock_smoke.json --mock-eval
pareo plan-round    --scenario … --out-dir out --round-index 0 --mock-eval
pareo run-shard     --scenario … --out-dir out --round-index 0 --shard-index 0 --mock-eval
pareo merge-round   --scenario … --out-dir out --round-index 0 --mock-eval
pareo run-local     --scenario … --out-dir out --rounds 2 --mock-eval
```

`MOCK_EVAL=1` wirkt wie `--mock-eval`. Lokal spiegelt `out/` die GA-Semantik. `run-local --rounds N` fährt mehrere Runden in einem Prozess und beendet vorzeitig bei `stop_recommended=true`. `validate-space` prüft Schema/Aggregatoren/Fingerprint/Timing und, ohne Mock, die deklarierte `dataset.rel_path`-Datei; `--probe` (mit `--mock-eval` oder echtem Binary) fährt zusätzlich einen Mini-Eval.

### Szenario-Optionen (v1.1)

- **Sampler (G19):** `sampler: lhs | sobol | nsga2 | auto` (Default `lhs`), `sampler_threshold` (Default `32`). `auto` nutzt Sobol bis einschließlich Schwellwert, darüber NSGA-II (mindestens 4 Trials/Shard); `nsga2` fällt unter 4 Trials/Shard mit Warnung auf Sobol zurück. Der effektive Sampler steht pro Shard in `shard_meta.json`. Deterministisch aus `scenario_seed`/`shard_seed`; Mock-Benchmark siehe [trials/g19_mock.md](trials/g19_mock.md). Bei Mini-Budget ist NSGA-II nicht automatisch besser als Sobol/LHS.
- **ε-Kalibrierung (G17):** optional `pareto.epsilon_auto: { factor, min_trials, max? }`. Pro Merge wird aus den `ok`-Werten des Archivs vor der Runde `ε_i = min(factor × sample_std_i, max_i)` gesetzt, sobald `min_trials` (≥ 2, Default 5) erreicht ist; sonst gilt `pareto.epsilon` als Fallback. `merge_meta.json` loggt `pareto_epsilon`, `epsilon_auto_active`, `epsilon_auto_std`. Default bleibt manuelles ε.
- **Eval-Vertrag (G26, geschlossen):** Pareo startet das konfigurierte Eval-Binary pro Trial mit den aufgelösten Parametern und liest zwei deklarierte Spalten aus der CSV (`eval.csv`, `eval.csv_columns`). Ob das Eval intern sucht, mehrere Seeds mittelt oder eine unbrauchbare Kennzahl liefert, ist Verantwortung des Anwenders; Pareo prüft keine Eval-Argumente auf Suchmodi und verlangt keine `eval.invocation`-Deklaration. Alte Szenarien mit `eval.invocation`/`eval.forbidden_args` bleiben ladbar (Felder werden ignoriert). Legacy-Seeds (`source=eval`): Eval-Seeds stehen typischerweise in `eval.args` (z. B. `--seed 0 --n-repeats 5`), Pareo steuert nur seine Proposal-RNG.
- **Seed-Hoheit (v2, §16):** Mit `repeat_aggregation.source: "pareo"` startet Pareo pro Trial `K = eval.n_repeats` Eval-Subprozesse mit den Seeds `eval.seed_base .. eval.seed_base+K-1` (Defaults: `K=1`, `seed_base=0`). Pflicht sind `eval.repeat_rows: "per_seed"` und ein `{seed}`-Platzhalter in `eval.args`; jeder Subprozess liefert genau eine CSV-Zeile in `trial-<t>/seed-<s>/`. Alle `K` Seeds müssen ok sein (keine Teilaggregation); `trial_timeout_s` ist das Gesamtbudget der Seed-Gruppe, `elapsed_s` in `trials.csv` die Gruppen-Walltime. Die Zeilen werden sense-aware über `repeat_aggregation.per_objective` (Fallback `repeat_agg`) aggregiert, z. B. Qualität `median`/`penalized-median` mit Parameter `0.0` und `elapsed_s` mit `mean`. Aggregator-Parameter müssen endlich und ≥ 0 sein (`cvar` in `(0,1]`). `eval_identity` signiert Seed-Politik und effektive Aggregatoren für `source=pareo`; `trials.csv` loggt `eval_seeds` auch bei Fehlern/Timeouts. `source=eval` bleibt unverändert.

## Testen

```bash
cargo test   # MockEvalBackend, ohne SDOstream
python3 tests/test_ci_prepare_data.py   # Cut→Provider über Fixture-Manifest
```

CI: Workflow `.github/workflows/pareo-mock.yml` mit `MOCK_EVAL=1`, 2 Regionen × 5 Trials, kein `sdo`-Checkout. Zusätzliche Integrationstests: `tests/g17.rs` (`epsilon_auto`), `tests/g19.rs` (Sampler + Mock-Benchmark), `tests/eval_contract.rs` (generischer Eval-Vertrag), `tests/eval_subprocess.rs` (Subprozess, v2 Seed-Gruppe/Timeout/Aggregation), `tests/mock_e2e.rs` (v2 Mock-E2E inkl. `eval_seeds`), `tests/provenance.rs` (`eval_seeds` auch im Fehlerfall).

## Eval-GA, Auto-Chain bis zum Stopp

Ein Workflow-Run bleibt eine Runde. `pareo-round.yml` dispatcht nach erfolgreichem Merge selbst die Folgerunde, solange `auto_chain=true` (Default), alle Shards erfolgreich waren, `stop_recommended=false` und `round_index + 1 < chain_max_rounds` (Default 50, also Runden 0 bis 49). Der fachliche Stopp bleibt `stop.max_rounds` im Szenario. Nach dem Start muss kein lokaler Rechner weiterlaufen.

Echter Eval-Lauf, ein Start für die ganze Kette:

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=eval_smoke_ci.json -f round_index=0
```

Produktives Synth-Szenario (`h_ami` max, `elapsed_s` min, 4 Regionen × 8 Trials, bis 4 Runden):

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=0
```

Nur eine Runde:

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=0 -f auto_chain=false
```

Manuelles Fortsetzen nach Abbruch mit dem letzten **grünen Merge-Run**. `round_index` muss `last_round_index + 1` sein:

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=1 -f prior_workflow_run_id=<run-id>
```

Kette abbrechen: laufenden Run und bereits wartende Folgerunde abbrechen. Während einer Kette dasselbe Szenario nicht parallel starten. Studien möglichst auf Tag oder unverändertem Branch, weil Folgerunden denselben `--ref` neu auschecken. Die Workflow-Datei muss auf dem Default-Branch liegen; das Repo muss `actions: write` für den Merge-Job zulassen.

Fallback mit lokal laufendem Host: `scripts/run_until_stop.sh` dispatcht jede Runde selbst, wartet auf den Merge und setzt `auto_chain=false`, damit der Workflow keine zweite Kette startet.

```bash
scripts/run_until_stop.sh synth_nonstat_ci.json --ref main --max-rounds 4
# ab Runde 2 eines bestehenden Laufs:
scripts/run_until_stop.sh synth_nonstat_ci.json --ref main --start-round 2 --prior-run-id <run-id>
```

Der Wrapper bricht bei fehlgeschlagenem Workflow-Run oder fehlendem Artifact ab, liest `stop_recommended`/`stop_reasons` aus `merge_meta.json` und respektiert bei `stop_recommended=true` einen Stopp (Fortsetzen nur mit `--ignore-stop`). `--dry-run` zeigt die geplanten Dispatches inklusive `auto_chain=false`. `trials_per_shard_mode: auto` berechnet `trials_per_shard = max(1, floor(auto_trials_safety × shard_wall_budget_s / t_eff))` aus `expected_trial_elapsed_s` bzw. ab `use_archive_p95_after_round` aus dem Archiv-`p95(elapsed_s)` (§5.4); `fill_regions` ist per Default `false`.

Mock-Kette testen, nur per `workflow_dispatch` (`auto_chain` dort Default `false`):

```bash
gh workflow run pareo-mock.yml --ref <branch> -f scenario=mock_smoke.json -f round_index=0 -f auto_chain=true -f chain_max_rounds=2
```

Der Workflow baut `sdostream-clust-eval` einmal pro Toolchain-SHA (`sdo-eval` Branch `eval/standalone`, `sdo`, `mtree`) und cached `dist/` per `actions/cache`; bei Cache-Hit entfallen Cross-Repo-Checkouts und Build, die Shards laden das versionierte Artifact. Parallel materialisiert `prepare-data` das Szenario-Dataset: Checkout von `sdo-data`, bei `external/…` Fetch nur der benötigten Provider über `providers/fetch.py`, Cache der Cuts, Artifact nur der benötigten Dateien. Committed Streams unter `synthetic/`, `real/` und `example/` brauchen keinen Fetch. Binary- und Datenpfade setzt `scripts/ci_prepare_eval_scenario.py` absolut. Fehlt die Datei, bricht der Job ab. Die Shard-Matrix folgt `n_regions` aus dem Plan; Shard-Jobs haben 350 Minuten Timeout. Mock-CI bleibt getrennt. Private Cross-Repo-Checkouts brauchen wie bei `sdo-eval` ggf. `DATA_TOKEN`.

Fertige Runs kommen mit `scripts/pull_ci.sh <run-id> [round-index]` nach `out/remote/<run-id>/`. Default-Runde ist `0`. Dort liegen `global/pareto_front_latest.csv`, `global/archive.csv` und `round-<k>/merge_meta.json`.

```bash
scripts/pull_ci.sh 51364873051 3
```

G20 (Mock, feste Seeds, gleiches Budget) läuft in `cargo test --test g20` und schreibt `trials/g20_mock.json`. Ein echter Eval-GA gilt erst nach diesem Gate als produktiv.

## Dashboard (`sdo-eval`, `#pareo`)

Remote-only. Play schreibt ein One-shot-Szenario nach `ci/scenarios/<name>.json` in diesem Repo. Das Dashboard ruft `gh` nicht auf und speichert keine Secrets. Arbeitsverzeichnis der Commands ist das Pareo-Repo.

One-shot-Vertrag (aktueller Legacy-Stand des Dashboards): `--flat-summary`, genau ein `--file`, zwei CSV-Spalten aus `summary.csv` (`eval.csv_columns` = die Objective-Namen). Kein `--search`, kein `--experiment`, kein `--glob`. `repeat_rows=aggregated`, `repeat_aggregation.source=eval`, `repeat_agg=identity`. Qualitätsspalten sind Seed-Median, `elapsed_s` ist Seed-Mittel. `--compute-ts false`, außer ein Objective braucht `ts`. Die v2-Umstellung in `sdo-eval` (§16.8 in `KONZEPT.md`) steht noch aus: künftig schreibt das Dashboard `--seed {seed}`, `n_repeats=K`, `seed_base=0`, `repeat_rows=per_seed`, `source=pareo` und `per_objective` (Qualität `penalized-median`/`median` mit Parameter `0.0`, `elapsed_s` `mean`); `source=eval` bleibt als Bestandsmodus unterstützt.

Zusätzlich schreibt das Dashboard die v1.1-Felder: `sampler` (`lhs` Default, `sobol`, `nsga2`, `auto`), `sampler_threshold` (Default 32) und optional `pareto.epsilon_auto` (`factor`/`min_trials` Default 0.25/5, optional `max`). Manuelles `pareto.epsilon` bleibt als Fallback erhalten. Aktuell noch geschriebenes `eval.invocation` wird von Pareo ignoriert (G26 geschlossen). Referenz-Smoke-Szenario aus dem Dashboard: [`ci/scenarios/dashboard_v030_smoke.json`](ci/scenarios/dashboard_v030_smoke.json).

`#pareo` erlaubt als Objectives Qualitäts-KPIs, `elapsed_s`, `ts`, sowie die Hyperparameter-Spalten `target_sampling_rate` (Label `rate`) und `k`. Sense-Default für `k` und `rate` ist `min`. Ein Hyperparameter-Objective muss im Dashboard zusätzlich `search` sein; sonst lehnt Play ab. Der Pareo-Kern bleibt namensunabhängig: jede in `summary.csv` deklarierte Spalte ist gültig.

Platzhalter `__EVAL_BINARY__` und `__DATA_DIR__` ersetzt `scripts/ci_prepare_eval_scenario.py` im Workflow `pareo-round.yml`. Feste Hyperparameter stehen als `role: fixed` in `space.specs`; Pareo hängt fehlende `--flag value` an. Log-Float wird `log_range`, Log-Integer `log_int`, Default `log_base` 2. Produktion: `hv_scale=fixed_after_round`, `hv_scale_fixed_after_round=0`. `objectives[0]` ist die Tie-Break-Präferenz; Default `h_ami` max, `elapsed_s` min.

Referenz mit Rate als zweitem Ziel: [`ci/scenarios/synth_nonstat_rate_ci.json`](ci/scenarios/synth_nonstat_rate_ci.json) (`h_ami` max, `target_sampling_rate` min, Suche 0.05–0.4).

Runde 0, manuelles Fortsetzen und Pull stehen im Commands-Dialog. Der Start mit `round_index=0` verkettet bis `stop_recommended`. Falsches `round_index` bricht den Plan-Job ab.

## Lokaler Eval-Rauchtest

Kein CI-Zwang. `sdo-eval` muss `--flat-summary` können. Binary und `--data-dir` im Szenario absolut setzen, weil Pareo das Eval mit cwd = Trial-Verzeichnis startet. Die Pfade in [`ci/scenarios/eval_smoke.json`](ci/scenarios/eval_smoke.json) gelten für diesen Rechner und sind bei Bedarf anzupassen.

```bash
# in ../sdo-eval, falls das Release-Binary fehlt
cargo build --release

# in pareo, ohne --mock-eval
cargo run -- validate-space --scenario ci/scenarios/eval_smoke.json
cargo run -- run-local --scenario ci/scenarios/eval_smoke.json --out-dir out/eval_smoke --rounds 1
```

Erwartet: `validate-space` ohne Fehler; jeder `ok`-Trial schreibt `out/eval_smoke/round-0/shard-*/trial-*/summary.csv` mit einer Datenzeile (bei v2-Szenarien mit `source=pareo` je Seed unter `trial-*/seed-<s>/summary.csv`); `trials.csv` und `global/archive.csv` enthalten endliche `h_ami` und `h_ari` sowie `eval_seeds`. `out/` ist gitignored.

Lokales Synth-Szenario mit denselben absoluten Pfadregeln:

```bash
cargo run -- validate-space --scenario ci/scenarios/synth_nonstat.json
cargo run -- run-local --scenario ci/scenarios/synth_nonstat.json --out-dir out/synth_nonstat --rounds 1
```

## Lizenz

Noch nicht festgelegt.
