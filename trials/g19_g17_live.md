# G19/G17 — Live-Verifikation der Sampler und `epsilon_auto`

Stand: 2026-12-24, Commit `c4ee703`, Version `0.3.0`.
Gegen das echte Eval (`sdostream-clust-eval`, Smoke-Datensatz) über
`pareo-round.yml`; Mock-/Unit-Tests deckten zuvor nur den Mock-Eval ab.

## Szenarien

| Szenario | Sampler | Budget/Runde | Zweck |
|----------|---------|--------------|-------|
| `ci/scenarios/g19_sobol_g17_live.json` | `sobol` (Schwelle 32) | 2 Regionen × 3 Trials | `sampler=sobol`, 2 Runden, `pareto.epsilon_auto` |
| `ci/scenarios/g19_auto_nsga2_live.json` | `auto` (Schwelle 2) | 2 Regionen × 4 Trials | `auto` → `nsga2` bei 4 Trials/Shard, 2 Runden |

Beide nutzen `eval.invocation` (`single_shot`, `calls_per_trial: 1`),
`max_rounds: 2` (Stopp nach Runde 1) und das echte Eval. Die niedrige Schwelle
im Auto-Szenario ist Absicht: bei 4 Trials/Shard muss `auto` auf `nsga2`
auflösen, ohne 33+ Trials/Shard im CI zu fahren.

## Läufe

| Zweck | Run | Runde | Ergebnis |
|-------|-----|-------|----------|
| Sobol | [`51561307592`](https://github.com/5imonk/pareo/actions/runs/51561307592) | 0 | success, `n_ok=6`, `stop_recommended=false` |
| Sobol | [`51561717522`](https://github.com/5imonk/pareo/actions/runs/51561717522) | 1 | success, `n_ok=12`, `stop_recommended=true` (`max_rounds`) |
| Sobol Wiederholung | [`51562102579`](https://github.com/5imonk/pareo/actions/runs/51562102579) | 0 | success, `n_ok=6`, identisch zu Run 1 |
| Auto/NSGA-II | [`51561333804`](https://github.com/5imonk/pareo/actions/runs/51561333804) | 0 | success, `n_ok=8`, `stop_recommended=false` |
| Auto/NSGA-II | [`51561735823`](https://github.com/5imonk/pareo/actions/runs/51561735823) | 1 | success, `n_ok=16`, `stop_recommended=true` (`max_rounds`) |

Alle Läufe: `incomplete_round=false`, `missing_shards=[]`,
`timeout_fraction=0.0`, keine Workflow-/Artifact-Fehler, `pareo_version=0.3.0`.

## Befunde

- **Sampler-Metadaten:** Beide Shards je Runde in `shard_meta.json`:
  - Sobol-Szenario: `sampler="sobol"`, `sampler_requested="sobol"`,
    `trials_per_shard_planned=3`.
  - Auto-Szenario: `sampler="nsga2"`, `sampler_requested="auto"`,
    `trials_per_shard_planned=4`.
- **Reproduzierbarkeit:** Zwei unabhängige Runde-0-Läufe des Sobol-Szenarios
  mit gleichem `scenario_seed` liefern in `trials.csv` identische Zeilenreihenfolge,
  `param_hash`, `params_json`, `continuous_json`, `shard_seed`, Status und
  Zielwerte (`h_ami`, `h_ari`).
- **`pareto.epsilon_auto`:**
  - Runde 0: `epsilon_auto_active=false`, `pareto_epsilon=[0.0, 0.0]`,
    `epsilon_auto_std=null` (Archiv vor Runde hat 0 ok-Trials).
  - Runde 1: `epsilon_auto_active=true`, `epsilon_auto_std=[0.044404, 0.069273]`,
    `pareto_epsilon=[0.011101, 0.017320]` = `0.25 × std` (6 ok-Trials ≥ `min_trials: 5`).
- **Hinweis:** In Runde 1 meldet Merge `scale_delta`-Warnungen
  (`0.2749` im Sobol-, `0.1280` im Auto-Szenario; Schwelle `0.10`). Das ist
  erwartet bei der kleinen Smoke-Aufgabe und verändert `hv=1.1025` nicht; die
  Warnung ist kein Sampler-/ε-Fehler.
