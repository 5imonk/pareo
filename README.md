# pareo

Regionsbasierte **Pareto-Hyperparametersuche** (2 KPIs) über einen **Blackbox-Eval-Subprozess** — primär für **GitHub Actions**: Region = Matrix-Shard, Zustand = Artifacts + CSV.

**Status:** v1 lauffähig. Mock-CI, lokaler Eval-Rauchtest und produktiver Eval-GA sind durch. Die erste Synth-Studie (`synth_nonstat_ci`, 4 Runden, 128 Trials) ist abgeschlossen. Dashboard in `sdo-eval` und ein „run until stop“-Wrapper sind der nächste Schritt.

## Kurz

- Ruft z. B. `sdostream-clust-eval` auf, liest zwei Ziel-Spalten aus der Eval-CSV.
- **Merge** baut kumulative Front, Archiv und `next_regions.json` für die nächste Runde.
- Kein zentrales Optuna/Ray-Storage; **Infrastruktur-First** (ephemere CI-Runs).
- Eine GA-Runde ist ein Workflow-Run. Die Folgerunde startet der Operator (oder später ein Wrapper), bis `stop_recommended=true`.

## Dokumentation

| Datei | Inhalt |
|--------|--------|
| [KONZEPT.md](KONZEPT.md) | Vollständige Spezifikation |
| [AGENTS.md](AGENTS.md) | Kurz-Kontext für Beiträge / Agenten |
| [REFERENZEN.md](REFERENZEN.md) | Literatur, Software, Links |
| [trials/G20.md](trials/G20.md) | G20-Gate vor dem ersten produktiven Eval-GA |

## CLI

```text
pareo validate-space --scenario ci/scenarios/mock_smoke.json --mock-eval
pareo plan-round    --scenario … --out-dir out --round-index 0 --mock-eval
pareo run-shard     --scenario … --out-dir out --round-index 0 --shard-index 0 --mock-eval
pareo merge-round   --scenario … --out-dir out --round-index 0 --mock-eval
pareo run-local     --scenario … --out-dir out --rounds 2 --mock-eval
```

`MOCK_EVAL=1` wirkt wie `--mock-eval`. Lokal spiegelt `out/` die GA-Semantik. `run-local --rounds N` fährt mehrere Runden in einem Prozess.

## Testen

```bash
cargo test   # MockEvalBackend, ohne SDOstream
```

CI: Workflow `.github/workflows/pareo-mock.yml` mit `MOCK_EVAL=1`, 2 Regionen × 5 Trials, kein `sdo`-Checkout.

## Eval-GA, eine Runde pro Run

Echter Eval-Lauf, manuell, eine Runde:

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=eval_smoke_ci.json -f round_index=0
```

Produktives Synth-Szenario (`h_ami` max, `elapsed_s` min, 4 Regionen × 8 Trials, bis 4 Runden):

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=0
```

Folgerunde `k+1` mit dem letzten **grünen Merge-Run**. `round_index` muss `last_round_index + 1` sein:

```bash
gh workflow run pareo-round.yml --ref <branch> -f scenario=synth_nonstat_ci.json -f round_index=1 -f prior_workflow_run_id=<run-id>
```

Nach dem Merge `round-<k>/merge_meta.json` lesen. Bei `stop_recommended=true` keine Folgerunde ohne Override. v1 startet jede Runde als eigenen `workflow_dispatch`. Ein Wrapper „run until stop“ ist v1.1 (G23), kein Always-on-Scheduler.

Der Workflow baut `sdostream-clust-eval` einmal (`sdo-eval` Branch `eval/standalone`, `sdo`, `mtree`), checkt `sdo-data` aus und setzt Binary- und Datenpfade absolut. Die Shard-Matrix folgt `n_regions` aus dem Plan; Shard-Jobs haben 350 Minuten Timeout. Mock-CI bleibt getrennt. Private Cross-Repo-Checkouts brauchen wie bei `sdo-eval` ggf. `DATA_TOKEN`.

Fertige Runs kommen mit `scripts/pull_ci.sh <run-id> [round-index]` nach `out/remote/<run-id>/`. Default-Runde ist `0`. Dort liegen `global/pareto_front_latest.csv`, `global/archive.csv` und `round-<k>/merge_meta.json`.

```bash
scripts/pull_ci.sh 51364873051 3
```

G20 (Mock, feste Seeds, gleiches Budget) läuft in `cargo test --test g20` und schreibt `trials/g20_mock.json`. Ein echter Eval-GA gilt erst nach diesem Gate als produktiv.

## Lokaler Eval-Rauchtest

Kein CI-Zwang. `sdo-eval` muss `--flat-summary` können. Binary und `--data-dir` im Szenario absolut setzen, weil Pareo das Eval mit cwd = Trial-Verzeichnis startet. Die Pfade in [`ci/scenarios/eval_smoke.json`](ci/scenarios/eval_smoke.json) gelten für diesen Rechner und sind bei Bedarf anzupassen.

```bash
# in ../sdo-eval, falls das Release-Binary fehlt
cargo build --release

# in pareo, ohne --mock-eval
cargo run -- validate-space --scenario ci/scenarios/eval_smoke.json
cargo run -- run-local --scenario ci/scenarios/eval_smoke.json --out-dir out/eval_smoke --rounds 1
```

Erwartet: `validate-space` ohne Fehler; jeder `ok`-Trial schreibt `out/eval_smoke/round-0/shard-*/trial-*/summary.csv` mit einer Datenzeile; `trials.csv` und `global/archive.csv` enthalten endliche `h_ami` und `h_ari`. `out/` ist gitignored.

Lokales Synth-Szenario mit denselben absoluten Pfadregeln:

```bash
cargo run -- validate-space --scenario ci/scenarios/synth_nonstat.json
cargo run -- run-local --scenario ci/scenarios/synth_nonstat.json --out-dir out/synth_nonstat --rounds 1
```

## Lizenz

Noch nicht festgelegt.
