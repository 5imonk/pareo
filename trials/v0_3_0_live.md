# v0.3.0 — Live-Verifikation (Mock-CI + Eval-GA-Smoke)

Stand: 2026-12-24, Commit `1529277`, Tag `v0.3.0`.

## Mock-CI

- Workflow-Run [`51559566369`](https://github.com/5imonk/pareo/actions/runs/51559566369)
  (`pareo-mock`, Push auf `main`) — **success**.
- `cargo test --offline --locked` lokal grün: bestehende Tests plus `tests/g17.rs`,
  `tests/g19.rs`, `tests/g26.rs` und die Unit-Tests in `src/sampler.rs`.

## Eval-GA-Smoke

- `gh workflow run pareo-round.yml --ref main -f scenario=eval_smoke_ci.json -f round_index=0`
- Workflow-Run [`51560057985`](https://github.com/5imonk/pareo/actions/runs/51560057985) — **success**.
- Jobs: `build-eval-toolchain` 12 s (Cache-Hit), `build-pareo` 21 s, `plan` 12 s,
  `shard (0)` 14 s, `shard (1)` 15 s, `merge` 14 s.
- Ergebnis (`scripts/pull_ci.sh 51560057985`):
  - `n_ok = 4`, `hv = 1.1025`, `incomplete_round = false`, `missing_shards = []`,
    `timeout_fraction = 0.0`, `warnings = []`
  - `pareo_version = 0.3.0` in `trials.csv`
  - `shard_meta.json`: `sampler = "lhs"`, `sampler_requested = "lhs"`,
    `trials_per_shard_planned = 2`
  - `merge_meta.json`: `pareto_epsilon = [0.0, 0.0]`, `epsilon_auto_active = false`
  - `eval.invocation` (`single_shot`, `calls_per_trial = 1`) wurde akzeptiert und
    der echte Eval-Aufruf lief normal durch.

## Entscheidung zu offenen Punkten

- **G26-Rest (`eval_mode=single_shot`-Metadatum in der Eval-CSV):** vorerst zurückgestellt.
  Das deklarierte Schema (`eval.invocation` + `forbidden_args`) ist umgesetzt und live
  bestätigt; eine CSV-Prüfung benötigt zuerst eine koordinierte Änderung in `sdo-eval`
  (außerhalb dieses Repos) und bringt ohne Producer keinen Nutzen.
- **G25 Docker-Image:** nicht nötig. Der Toolchain-Cache ist live bestätigt
  (Build-Job 12 s mit Cache-Hit, inklusive Shard-Laufzeit ~14–15 s).
- **G19 Live-Sampler-Run:** nachgeholt und bestätigt (zwei Runden gegen echtes Eval):
  siehe [g19_g17_live.md](g19_g17_live.md) für `sobol`, `auto`→`nsga2`, Determinismus
  und `pareto.epsilon_auto`.
