# Synth-Studie `synth_nonstat_ci` — Live-Läufe

Vergleich der ersten Synth-Studie (Stand vor Footprint-/Slot-/`run_id`-Änderungen) mit dem Lauf auf `3ce929d`. Beide über `pareo-round.yml` auf GitHub Actions mit `ci/scenarios/synth_nonstat_ci.json` (4 Regionen × 8 Trials, bis 4 Runden).

## Läufe

- Alt: Runs `51360829449` → `51361865156` → `51363782027` → `51364873051` (Head `7729cfc`, alle `success`)
- Neu: Runs `51447321950` → `51447806510` → `51448328940` → `51448901834` (Head `3ce929d`, `success`), automatisch verkettet über `scripts/run_until_stop.sh`

## Ergebnis

| Kenngröße | Alt | Neu |
|---|---:|---:|
| Trials (`ok`) | 128 | 120 (Runde 3: 24) |
| Regionen je Runde | 4 / 4 / 4 / 4 | 4 / 4 / 4 / 3 |
| HV (eigene, fixe Bounds) | 0.9381 → 1.1255 | 0.9616 → 1.0128 |
| HV auf gemeinsamen Bounds* | 1.0634 | 1.0643 |
| Nicht-dominierte Archivpunkte | 5 | 10 |
| bestes `h_ami` | 0.9288 | 0.9288 |
| schnellstes `elapsed_s` | 0.1118 | 0.0898 |
| Stopp | `max_rounds`, `max_evals` | `max_rounds`, `hv_patience` |

*Gemeinsame Bounds aus beiden Archiven, Referenz `(-0.05, -0.05)`, `hv_scale=fixed_after_round=0`. Die eigenen HV-Werte sind nicht direkt vergleichbar, weil die Bounds nach Runde 0 fixiert werden und sich die Round-0-Stichproben unterscheiden.

## Einordnung und Entscheidung

- Die neue Semantik (Startbox-Footprint, `run_id` pro Runde, leere Slots) ist qualitativ gleichwertig: gemeinsame-Bounds-HV praktisch identisch (neu minimal höher), mehr nicht-dominierte Punkte (10 statt 5), gleiches bestes `h_ami`, schnelleres Minimum `elapsed_s`.
- Runde 3 belegte mit `n_regions=3` nur 3 Slots; `hv_stall_rounds=2` löste `hv_patience` aus und stoppte nach 120 statt 128 Trials.
- **`fill_regions=false` bleibt Default und im Synth-Szenario ungesetzt.** Freie Slots werden nicht mit künstlichen `explore`-Regionen aufgefüllt; der Stopp über `hv_patience` ist gewollt. Für Studien mit exaktem Budget kann `fill_regions: true` explizit gesetzt werden.
- `scale_delta=0.0`, `timeout_fraction=0.0`, `incomplete_round=false`, keine `missing_shards`.

Daten liegen lokal unter `out/remote/<run-id>/` (nicht versioniert), abholbar per `scripts/pull_ci.sh <run-id> <round-index>`.

## G25-Wiederholung (`4a87573`)

- Runs `51453380159` → `51453758521` → `51454109482` → `51454545923` (alle `success`), davor Smoke `51452963384`.
- Erster Lauf (Smoke) füllt den Toolchain-Cache (`eval-toolchain-v1-Linux-X64-0967b83a357a862a`); die Synth-Runden treffen ihn (`Cache restored successfully`). Cross-Repo-Checkouts, Rust-Setup und Build werden in `build-eval-toolchain` übersprungen.
- Dauer `build-eval-toolchain`: vorher 47–51 s pro Runde, jetzt 13 s (Runde 0) bzw. 6–9 s (Folgerunden).
- Ergebnis: **128/128 `ok`** (4 Regionen je Runde), HV 0.9512 → 1.0381 → 1.0742 → 1.0742, Stopp `max_rounds` + `max_evals`, 10 nicht-dominierte Punkte, bestes `h_ami` 0.9288, schnellstes `elapsed_s` 0.091.
- `scale_delta=0.0`, `timeout_fraction=0.0`, `incomplete_round=false`; pro Runde eine eigene `run_id`, in `next_regions.json` bleibt `run_id` leer.
