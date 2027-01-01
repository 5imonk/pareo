# AGENTS.md — pareo

Kurzer Kontext für Agenten und Beiträge in diesem Ordner.

## Was das Tool tut

`pareo` ist ein eigenständiges Rust-Tool (eigenes Repo, wie `mtree`), das ein beliebiges Eval-CLI (z. B. `sdostream-clust-eval` aus `sdo-eval`) als **Blackbox-Subprozess** aufruft und eine mehrstufige, **regionsbasierte Pareto-Suche** fährt.

- Genau **zwei KPIs** gleichzeitig; Namen und `min`/`max` kommen von außen. Der Kern ist **nicht** an `target_sampling_rate`, `ami` o. Ä. gebunden.
- KPI-Werte kommen aus der **Eval-CSV** (zwei deklarierte Zielspalten; optional Seed-Aggregation). Legacy `source=eval`: Eval-Interna (Suche, Seeds, Aggregation) sind Anwenderverantwortung. v2 `source=pareo`: Pareo startet pro Seed einen Subprozess (`{seed}`, `K=eval.n_repeats`) und aggregiert sense-aware pro Objective. v1: keine `derived`-Sonderfälle im Core.
- Ergebnis: **kumulative** Pareto-Front + Round-Delta; keine Skalarwertung.

Ausführlich: `KONZEPT.md` (Gaps **§14.2** inkl. G21–G26; Challenge **§14.7**; Infrastruktur **§10.0 / §14.8**; Archive **§10.2 / G12**; ε **§7.1 / G17**; Latenz **§5.4 / G16**; GA-Build **§10.1 / G15**; v2-Seeds/Aggregation **§16**). Offene Schwachstellen, Robustheitslücken und zurückgestellte Themen: `OFFENE_PUNKTE.md`.

## Struktur

```
pareo/
├── KONZEPT.md
├── OFFENE_PUNKTE.md      # Review-Backlog: Schwachstellen, Robustheitslücken, offene Themen
├── AGENTS.md
├── src/
│   ├── main.rs
│   ├── space.rs          # SearchSpec, log₂ (Default), optional log₁₀, Validator, Hash
│   ├── region_geom.rs    # Trust-Region (Hyperbox), FPS, Projektion
│   ├── region.rs         # Score, Stammbaum, next_regions
│   ├── moo.rs            # 2D-Pareto
│   ├── sampler.rs        # G19: LHS/Sobol/NSGA-II/SMS-EMOA + Auflösung sampler/auto
│   ├── trial.rs
│   ├── eval_client.rs    # Subprozess, v2 Seed-Gruppe/Timeout + Trait EvalBackend
│   ├── mock_eval.rs      # Tests ohne SDOstream
│   ├── stop.rs
│   ├── orchestrator.rs
│   └── config.rs
├── ci/scenarios/         # Szenarien; Dashboard `#pareo` schreibt hierher
├── benches/              # lokale Mock-Benches; Inventar benches/README.md, Läufe benches/out/
├── scripts/              # CI-Helfer plus bench_local.py / bench_plot.py
├── trials/
└── out/                  # global/archive, round-<k>/…
```

## Wichtige Entscheidungen

| Entscheidung | Begründung |
|--------------|------------|
| Eigenständiges Repo | CI, Versionierung, unabhängig von `sdo-eval`-Releases |
| Rust, direkt | Kein Python-Prototyp für den Orchestrator |
| Subprozess | Kein Link gegen `sdo` / `mtree` |
| Modell B | Shards = Regionen, teure Evals, **GitHub Actions**-Matrix (§10.0); Zustand = Artifacts + CSV. CI-Artefakte tragen nur Vertrags-CSV/JSON; Seed-Reports bleiben lokal bzw. auf dem Runner (`scripts/ci_stage_artifacts.py`) |
| Infrastruktur-First | Kein Always-on Study-DB/Ray; ephemere CI-Runs, ein Run pro Runde; Auto-Chain im Merge (`auto_chain` Default `true`, `chain_max_rounds` Default `50`); Einzelrunde `-f auto_chain=false`; Fallback `scripts/run_until_stop.sh` mit `auto_chain=false` |
| `fill_regions` | Default `false`: freie Slots bleiben leer; `true` füllt alle Slots bis `max_regions` mit `explore` |
| `birth_footprint` | Startbox `center ± L/2`; `L < L_min` ist definitiv und wird nicht von `last_chance` überstimmt; `last_chance` lässt `L` unverändert |
| `run_id` | Neue UUID pro `plan-round`/Runde; `next_regions.json` trägt keine `run_id` weiter; Resample-Status pro Trial zurückgesetzt |
| `trials_per_shard_mode=auto` | `max(1, floor(auto_trials_safety × shard_wall_budget_s / t_eff))`; `t_eff` = Archiv-`p95(elapsed_s)` ab `use_archive_p95_after_round`, sonst `expected_trial_elapsed_s`; Shard stoppt vor Budgetüberschreitung |
| Merge-gesteuerte TR | §6.5 — keine GP/BO pro Trial; Literaturanker TuRBO/MORBO nur Geometrie |
| Trust Regions (Box) | `L` = TuRBO-Volumenlänge; isotrop Box `center ± L/2`; optional `region.anisotropic` setzt `L_i` mit geometrischem Mittel `L`; Überlappung ok; η nur FPS-Zentren |
| `lineage_id` | Stabil bei Refine; `split`/`explore`/`initial` erzeugen neue Lineages; UCB und `n_trials_ok` zählen über die Lineage (§6.4) |
| G4 `bound_lists` | `list`-Werte an die Region binden; fehlendes Feld = volle Liste; `log_list` bleibt kontinuierlich |
| `split` | Success-Region teilt zwei Carry-Slots entlang der längsten aktuellen Boxkante; Kinder bekommen neue Lineage und übernehmen die Form von `L_i` |
| `region.anisotropic` | Default `false`. Nach Merge globales Drop-one-R²; unter 20 ok-Trials oder ähnlicher Achsenrelevanz bleibt die Box isotrop. `L_i`/`axis_scores` in `next_regions.json`, `anisotropic_active` in `merge_meta.json` |
| G13 Rollback | Lokal `plan-round --from-round <k> --round-index <k+1>`; kein Auto-Rollback; `wall_s` bleibt |
| `max_regions` | Cap paralleler Jobs; `n_regions` pro Runde variabel |
| Log-diskret **log₂** | Default; `log_base: 10` pro Parameter optional. `log_int` erlaubt alle ganzen Zahlen in `[lo, hi]` (logarithmisch gesampelt/gesnappt, keine Potenz-Lücken); `range`+`step` und `log_list` sind vollständig erreichbar; `validate-space` warnt bei kollabierten/ausgedünnten Gittern |
| Jeder Param **fixed oder search** | Generischer Suchraum wie Dashboard `spec-row` |
| Aggregator aus Palette | Wie `sdo-eval` (`penalized-median`, `mean-std`, `cvar`, `lower-bound`) plus `median`/`mean`/`min`/`max`/`best`/`worst`; in Pareo **sense-aware** (§5.2). Parameter endlich ≥ 0, `cvar` in `(0,1]`. `source=eval` + `sense: min` → `validate-space`-Warnung |
| v2-Seeds (`source=pareo`) | `eval.n_repeats=K` Subprozesse mit Seeds `seed_base..seed_base+K-1` (common block/CRN), `{seed}` in `eval.args` Pflicht, `repeat_rows=per_seed` Pflicht, `per_objective`-Aggregation in Pareo. Strikt: alle `K` Seeds ok, keine Teilaggregation; `trial_timeout_s` = Gruppenbudget, `elapsed_s` = Gruppenwalltime; Seed-Ordner `seed-<s>`; `eval_seeds` in `trials.csv`; `eval_identity` für `source=pareo` erweitert, `source=eval` unverändert (§16) |
| Merge → `next_regions.json` | Single Source of Truth für Folgerunde |
| Hash-Dedup | Shard gegen Archiv + eigene Hashes; Same-Round erst im Merge. Bester KPI-Vektor gewinnt (Laumanns-ε, §7.1); bei Inkomparabilität oder gegenseitiger ε-Dominanz deterministisches Tie-Breaking |
| `status=timeout` | Kein Eintrag in der Pareto-Front; zählt **nicht** als `n_trials` für UCB und erhöht `fail_streak` bei Timeout-only-Runden |
| `eval_timing` im Szenario | Latenzprofil fast/slow; `runner_class` hosted (Shard unter 6 h) vs. self_hosted (Slow 6–24 h); `shard_job_timeout_s` Default 6 h, Validierung gegen `shard_wall_budget_s + job_overhead_s + trial_timeout_s`, Workflow-Input `shard_timeout_minutes` daraus abgeleitet; steuert Trials und Timeouts (§5.4) |
| `scenario_slug` + `pareo-archive-*` | GA-Fallback ohne State-Bundle; Workflow sucht das Archiv (`actions: read`); Merge setzt `stop_recommended` (G12/G23, §10.2) |
| `pareto.epsilon` | Laumanns additive ε-Dominanz für Front, Archiv-Merge, HV (G17, §7.1); gegenseitige ε-Dominanz → ein Repräsentant |
| `pareto.epsilon_auto` | Optional v1.1 (G17): `ε_i = min(factor × Archiv-Sample-Std_i, max_i)` ab `min_trials` ok-Trials vor der Runde; sonst manuelles `epsilon`; `merge_meta` loggt `pareto_epsilon`/`epsilon_auto_active`/`epsilon_auto_std` |
| `sampler` / `sampler_threshold` | G19: `lhs` (Default) \| `sobol` \| `nsga2` \| `smsemoa` \| `auto`; `auto` = Sobol bis inkl. Schwellwert (Default 32), darüber NSGA-II (≥4 Trials/Shard); `nsga2`/`smsemoa` <4 fallen auf Sobol zurück; SMS-EMOA ist steady-state `(μ+1)` mit HV-Selektion; effektiver Sampler in `shard_meta.json`. Empfehlung nach Fläche: `PARAMETER.md` §5 |
| Eval-Vertrag (G26 geschlossen) | Beliebiges Eval-Binary; Vertrag nur zwei deklarierte CSV-Zielspalten pro Trial. Im Legacy-Pfad `source=eval` sind Eval-Interna Anwenderverantwortung; keine `eval.invocation`-/`forbidden_args`-Prüfung. v2 `source=pareo` nutzt nur den `{seed}`-Platzhalter und je Seed eine CSV-Zeile |
| `eval.mock_model` | Nur Mock: `zdt1` (Default, G20), `multimodal` (P3-8), `zdt3`, `list_basin`, `zdt1_nuisance`. Default-ZDT1 behält den Fingerprint `mock:{slug}`; andere Modelle hängen `:{model}` an. Mock-Koordinaten nutzen dieselbe `[0,1]`-Kodierung wie die Trust-Box |
| `pareto.hv_scale` | `running` (Default) vs. `fixed_after_round` (Produktion oft nach Runde 0, G21) |
| Toolchain-Cache (G25) | `build-eval-toolchain` cached `dist/` unter `eval-toolchain-v1-<os>-<arch>-<sha256(repos-shas)>`; bei Hit kein Cross-Repo-Checkout/Build; Shards laden weiter Artifact |
| External-Cuts | `prepare-data` mapped `external/…` über `sdo-data` `providers/manifest.toml`, fetched nur benötigte Provider, cached `sdo-data-cuts-v1-…` und gibt nur die Cut-Dateien an Plan/Shards. Fehlende `dataset.rel_path`-Datei ist Setup-Fehler in `validate-space` / `run-shard` |

## Wie testen

- **`cargo test`:** Kern mit `MockEvalBackend` — Geometrie inkl. optionaler `L_i`, log₂/`log_int`, Pareto, Merge, Stopp, Region-Score sowie G17 `epsilon_auto`, G19 Sampler/Mock-Benchmark, G20-Gate, P3-8 Multimodal-Stresstest, G4/`split`/G13, generischer Eval-Vertrag, v2 Seed-Gruppe/Timeout/Aggregation/Provenance. **Keine** SDOstream-Abhängigkeit in Unit/Integrationstests.
- **CI:** `MOCK_EVAL=1`, z. B. 2 Regionen × 5 Trials (Plumbing). G20-Mock-Gate vor erstem produktivem Eval-GA (§14.7). P3-8 (`cargo test --test p38`) misst die multimodale Fläche daneben. Python: `python3 tests/test_ci_prepare_data.py` für die Cut→Provider-Auflösung und `python3 tests/test_ci_scripts.py` für Patcher, Pfadnormalisierung, Archivsuche und Artifact-Staging.
- **Lokale Benches:** `python3 scripts/bench_local.py` fährt Mock-Szenarien unter `benches/scenarios/` plus G20/P3-8, Baseline `run-baseline`, schreibt `trials/BENCH.md` und Illustrationen nach `benches/out/<id>/fig/`. Inventar mit Case und Status: `benches/README.md`. Kein GA-Lauf.
- **Rauchtest mit Eval:** optional lokal; kleines ARFF + gebautes `sdostream-clust-eval`.

## Surfaces synchron halten

- CLI / Szenario-JSON (`objectives`, `scenario_slug`, `pareto.epsilon`, `pareto.epsilon_auto`, `sampler`, `sampler_threshold`, `space.specs`, `log_base`, `max_regions`, `region.anisotropic`, `eval_timing`, `eval.csv`, `eval.mock_model`, `eval.n_repeats`, `eval.seed_base`, `eval.repeat_rows`, `repeat_aggregation.source`/`repeat_agg`/`repeat_agg_param`/`per_objective`, `{seed}`-/`{out_dir}`-Platzhalter in `eval.args`, Legacy `eval.invocation`/`eval.forbidden_args` werden ignoriert, `scenario_seed`, Stopp-Liste inkl. `compute_budget_s`). CLI zusätzlich `run-baseline --sampler lhs|sobol --budget N`
- Bench-Inventar `benches/README.md`: jede Fläche mit Case, Status `bestehend`/`erste Umsetzung`/`offen` und Illustrationsart; nach neuen Benches fortschreiben. Sampler- und Budget-Empfehlung: `PARAMETER.md` §5
- GA-Inputs: `auto_chain` (`pareo-round.yml` Default `true`, `pareo-mock.yml` Default `false` und nur `workflow_dispatch`), `chain_max_rounds` (Default `50`, Runden 0 bis 49), `shard_timeout_minutes` (`pareo-round.yml`, Default `360`, aus `eval_timing.shard_job_timeout_s` abgeleitet). Fachlicher Stopp bleibt `stop.max_rounds` im Szenario.
- CSV: `global/archive.csv`, `global/pareto_front_latest.csv`, `round-<k>/trials.csv`, `regions.csv` (`operator` inkl. `split`, optional `bound_lists`, Spalte `L` als Volumenlänge), `shard-*/shard_meta.json` (`sampler`, `sampler_requested`, `trials_per_shard_planned`), `next_regions.json` (`bound_lists`, optional `L_i` und `axis_scores`). Lokal zusätzlich `round-<k>/state_snapshot/` für G13; CI-Artefakte tragen das nicht. `trials.csv` enthält `eval_seeds` (Semikolon-Liste, auch bei Fehlern/Timeouts); v2-Rohdaten je Seed unter `trial-<t>/seed-<s>/` lokal und auf dem Runner, nicht in den CI-Artefakten. Pareo-Walltime heißt `elapsed_s`; ist `elapsed_s` ein Objective, heißt die Walltime-Spalte `pareo_elapsed_s`. Merge-/Stopp-Felder: `merge_meta.json` (`stop_recommended`, `stop_reasons`, `hv_stall_rounds`, `scale_delta`, `round_wall_s`, `timeout_fraction`, `pareto_epsilon`, `epsilon_auto_active`, `epsilon_auto_std`, `anisotropic_active`, `axis_scores`), `archive_meta.json` (`wall_s`, `wall_start_unix_s`, `hv_stall_rounds`, Bounds).
- GA-Workflow: `pareo-round.yml` dispatcht nach erfolgreichem Merge die Folgerunde, bis `stop_recommended=true` oder `chain_max_rounds`. Merge-Job braucht `actions: write`.
- GA-Wrapper: `scripts/run_until_stop.sh` (G23) dispatcht `pareo-round.yml` bis `stop_recommended=true` und setzt immer `auto_chain=false`
- GA-Workflow + Szenario unter `ci/scenarios/`; Eval-GA `prepare-data` für `sdo-data`-Checkout und gitignored `external/`-Cuts
- Dashboard (`sdo-eval`, `#pareo`): Remote-only. Schreibt v2-One-shot-Szenarien nach `ci/scenarios/` (`{seed}`, `--n-repeats 1`, `per_seed`, `source=pareo`). Zwei KPIs mit `min`/`max`: Qualitäts-KPIs, `elapsed_s`, `ts`, sowie Hyperparameter-Spalten `target_sampling_rate` und `k`. Ein Hyperparameter-Objective muss im Dashboard zusätzlich `search` sein. `spec-row` inkl. Log-Toggle. Writer setzt Trial-Meta-Flags in `eval.args`. Play dispatcht mit Token nach Bestätigung, sonst Copy-Paste ohne Secrets. `#pareo-report` liest den gezogenen Studienstand. Vertrag: `--flat-summary`, ein `--file`, zwei CSV-Spalten. v1.1-Felder: `sampler`/`sampler_threshold`, optional `pareto.epsilon_auto` (Fixture: `ci/scenarios/dashboard_v030_smoke.json`; Legacy `eval.invocation` wird ignoriert). Rest in `sdo-eval`: CI-Trial-Drilldown ohne lokales `run.json`. Der `round_index=0`-Aufruf startet die Auto-Chain; Einzelrunde braucht `-f auto_chain=false`. Der Kern bleibt namensunabhängig.

## Nicht in diesem Repo

- Änderungen am Eval-CLI oder `sdo`-Library (nur Aufruf + Parse-Vertrag)
- Änderungen an `mtree`

## Referenz

Getroffene Punkte, Gaps und externe Einordnung: `KONZEPT.md` §0–§16 (§10.0, §14.2, §14.7, §14.8, §16). Links/Literatur: `REFERENZEN.md`.