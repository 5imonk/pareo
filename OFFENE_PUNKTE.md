# OFFENE PUNKTE — Review-Backlog

Dieses Dokument hält Schwachstellen, Robustheitslücken und offene Themen fest, die aus dem fachlichen Review gegen `KONZEPT.md` stammen. Es ist die Arbeitsliste für spätere Beiträge und ergänzt die Spezifikation, ohne sie zu ersetzen.

Prioritäten:

- **P1:** vor Produktiveinsatz beheben (Datenverlust, Fehlklassifikation, falsche Optimierungsentscheidung)
- **P2:** wichtige Robustheits- und Spezifikationslücken
- **P3:** kleinere Robustheits- oder Komfortpunkte
- **Offen (extern):** Themen außerhalb dieses Repos oder bewusst zurückgestellte Ausbaustufen

Stand: P1 und der Großteil von P2/P3 aus dem Review sind im Code umgesetzt und mit Regressionstests abgedeckt. Unten stehen die erledigten Punkte kurz als Nachweis und danach die noch offenen Themen.

## Erledigt aus dem Review

### Dashboard v2 (§16.8) — Writer erledigt

Der Writer in `sdo-eval` schreibt `source=pareo`, `repeat_rows=per_seed`, `{seed}` und `--n-repeats 1`. Legacy-`eval_identity` bleibt unverändert. Bericht, Meta-Flags und Token-Dispatch stehen weiter unten unter den offenen Themen.

### P1-1 Subprozess-I/O und Prozessbaum — erledigt

**Dateien:** `src/eval_client.rs`

- `stdout` geht nach `/dev/null`, `stderr` in eine begrenzte Datei; kein Pipe-Puffer-Deadlock mehr.
- Timeout beendet unter Unix die Prozessgruppe (`setpgid` + Gruppen-Kill) und wartet begrenzt nach.
- `try_wait`-Unterbrechungen werden wiederholt; Spawn wird bei `EINTR`/`EAGAIN` kurz retried.
- Tests: große `stdout`/`stderr`-Ausgabe, Enkelprozess bei Timeout, bestehende Timeout-/Exit-/NaN-Fälle.

### P1-2 `hv_contribution` identifiziert Punkte falsch — erledigt

**Dateien:** `src/moo.rs`

- Punkte werden über `param_hash` entfernt, nicht über den Slice-Index.
- Test mit drei Frontpunkten und einem Vergleichspunkt mit Index 0.

### P1-3 Archiv-Fallback verliert feste HV-Bounds — erledigt

**Dateien:** `src/orchestrator.rs`, Workflows

- `load_frozen_bounds` rekonstruiert fehlende Sidecar-Bounds aus `archive_meta.json`.
- Nach der Rekonstruktion wird `hv_scale_bounds.json` neu geschrieben.
- Das Archiv-Artefakt nimmt `hv_scale_bounds.json` mit, falls vorhanden.
- Test: Runde 0 mit `fixed_after_round`, Sidecar löschen, Runde 1 per Archiv-Recovery.

### P2-1 Versteckter Fallback auf konkretes Eval-Binary — erledigt

**Dateien:** `src/eval_client.rs`, `src/orchestrator.rs`, `src/config.rs`

- Kein Default `sdostream-clust-eval` mehr. Nicht-Mock-`validate-space` und `run-shard` verlangen `eval.binary`.
- Unbekannte Platzhalter in `eval.args` sind Validierungsfehler.

### P2-2 `fps` erzeugt bei kleinem Kandidatenpool Duplikate — erledigt

**Dateien:** `src/region_geom.rs`

- Gewählte und zum Startpunkt identische Kandidaten werden ausgeschlossen.
- Bei erschöpftem Pool kommen weniger Zentren zurück.
- Test mit `n > candidates.len()` und doppelten Kandidaten.

### P2-3 Workflow-Archivsuche weicht von §10.2 ab — erledigt

**Dateien:** `scripts/find_archive_run.py`, beide Workflows

- Paginierte Suche über erfolgreiche `workflow_dispatch`-Runs desselben Workflows und Branches.
- Artefakt `pareo-archive-<slug>` muss vorhanden und nicht abgelaufen sein.

### P2-4 Fehlgeschlagene Artifact-Downloads werden verschluckt — erledigt

**Dateien:** Workflows, `scripts/failed_shard_jobs.py`

- Fehlende Artefakte werden nur für nicht erfolgreiche Shard-Jobs toleriert.
- Download-Fehler erfolgreicher Shards werden dreimal versucht und führen danach zum Merge-Abbruch.

### P2-5 G20-Baseline nutzt hartes 5-s-Timeout und kollisionsanfälliges Temp-Verzeichnis — erledigt

**Dateien:** `src/orchestrator.rs` (`run_global_lhs`)

- Timeout kommt aus `eval_timing.resolved_trial_timeout_s()` mit Fallback 30 s.
- Temp-Verzeichnis ist eindeutig und wird nach dem Lauf entfernt.

### P2-6 Validierung deckt numerische Szenariowerte nicht ausreichend ab — erledigt

**Datei:** `src/config.rs`

- Finite-/Bereichsprüfungen für Fraktionen, Region, Score, Stopp, Timing, `max_regions`, `max_proposal_resamples`, `hv_ref` und `epsilon_floor`.
- Negativtests für die wichtigsten Verletzungen.

### P2-7 Szenario-Patcher erkennt `--data-dir=DIR` nicht — erledigt

**Datei:** `scripts/ci_prepare_eval_scenario.py`

- Beide Schreibweisen werden ersetzt; Test in `tests/test_ci_scripts.py`.

### P2-8 `run_until_stop.sh` kann bei parallelen Dispatches den falschen Run wählen — erledigt

**Datei:** `scripts/run_until_stop.sh`

- Der neue Run wird über `displayTitle` (`pareo <scenario> r<k>`), Zeitstempel und Branch gesucht.

### P3-1 Datensatzpfad-Normalisierung zu aggressiv — erledigt

**Datei:** `scripts/ci_prepare_data.py`

- Nur führendes `./` wird entfernt; `..` wird abgelehnt.

### P3-4 `pareo-mock.yml` läuft ohne Pfadfilter — erledigt

**Datei:** `.github/workflows/pareo-mock.yml`

- Push/PR laufen nur bei Änderungen an Rust-, Test-, Szenario-, Script- und Mock-Workflow-Dateien.

### P3-5 Flaky Test `subprocess_timeout_and_exit_and_nan` — Diagnose verbessert

**Datei:** `tests/eval_subprocess.rs`

- Die Panikmeldung enthält jetzt den vollständigen Outcome. Der Timeout-Pfad killt die Prozessgruppe und klassifiziert Wait-Fehler nicht mehr pauschal als Spawn-Fehler. Fünf Wiederholungen waren grün; ein erneutes Auftreten bleibt beobachtbar.

### P3-6 `hv_prev <= 0` — dokumentiert und getestet

**Datei:** `src/stop.rs`

- Relativer HV-Gewinn bleibt bei nicht-positivem `hv_prev` undefiniert; `hv_eps`/`hv_patience` greifen dann nicht. Verhalten ist kommentiert und getestet.

### P3-2 Workflow-Timeout vs. Szenario-Budget — erledigt

**Dateien:** `src/config.rs`, `.github/workflows/pareo-round.yml`, `scripts/run_until_stop.sh`, `KONZEPT.md` §5.4/§16.9

- Neues `eval_timing.shard_job_timeout_s` (Default `21600` = 6 h, hosted-kompatibel), validiert gegen `shard_wall_budget_s + job_overhead_s + trial_timeout_s`, hosted ≤ 6 h und GitHub-Actions-Limit 5 Tage.
- `pareo-round.yml` setzt `timeout-minutes: ${{ fromJSON(inputs.shard_timeout_minutes) }}` (Default 360); Auto-Chain und `scripts/run_until_stop.sh` leiten den Input aus `eval_timing.shard_job_timeout_s` ab.
- Self-Hosted-Fenster > 6 h bleiben damit vorbereitet, sobald eigene Runner eingerichtet sind; heute bleibt `runs-on: ubuntu-latest` und der Default 6 h.
- Tests: Validierungsfälle in `src/config.rs`, Workflow-/Wrapper-Vertrag in `tests/test_ci_scripts.py`.

### P3-7 Mock-Pfadfilter lässt `pareo-round.yml` aus — erledigt

**Datei:** `.github/workflows/pareo-mock.yml`

- Push-/PR-Pfadfilter enthalten jetzt `.github/workflows/pareo-round.yml`; Test in `tests/test_ci_scripts.py`.

### P3-6 Gemischte CSV-Fehlerklassifikation — erledigt

**Dateien:** `src/eval_client.rs`, `KONZEPT.md` §5.3/§9/§14.6/§16.3/§16.4, `tests/eval_subprocess.rs`

- Einheitliche Regel: `eval_error` sind Prozess-/Datei-/CSV-Syntaxfehler (Spawn, Exit ≠ 0, CSV fehlt/unlesbar, Reader-/Header-/Datensatzfehler). `invalid_metric` ist eine lesbare CSV nach Exit 0 mit verletztem Metrikvertrag (Zielspalte fehlt, leere CSV, Zeilenanzahl passt nicht zu `repeat_rows`, NaN/Inf, Aggregationsfehler).
- Zeilenmismatch (Legacy `aggregated`/`per_seed` und v2 `per_seed`) liefert jetzt durchgängig `invalid_metric`; Reader-Fehler in `parse_eval_csv` werden explizit als `EvalError`-Outcome gemeldet statt über `?` zu propagieren.
- Tests: Zeilenmismatch, CSV-Syntaxfehler, fehlende Spalte, leere CSV und v2-Zeilenmismatch.

### P2-9 Deklarierter Suchraum nicht vollständig erreichbar — erledigt

**Dateien:** `src/space.rs`, `src/config.rs`, `KONZEPT.md` §4.3, `ci/scenarios/rialto.json`, `ci/scenarios/dashboard_v030_smoke.json`

- `log_int` erlaubt alle ganzen Zahlen in `[lo, hi]`; die bisherige Potenz-Diskretisierung ist entfernt. `[0,1]` wird weiter approximativ logarithmisch abgebildet (Default `log_base=2`, optional `10`) und auf die nächste ganze Zahl gerundet/geclamped.
- `log_int_grid` liefert die vollständige Wertemenge; `validate_params` akzeptiert jeden ganzzahligen Wert in `[lo, hi]` und lehnt Werte außerhalb sowie nicht-ganzzahlige Bounds ohne ganze Zahl ab.
- `range` mit `step` bildet auf die Grid-Indizes `lo + k*step ≤ hi` ab: jeder Rasterpunkt inklusive letztem ist erreichbar, Snap/Encode sind konsistent, Off-Grid-Werte werden in `validate_params` abgelehnt.
- `log_list` bleibt auf die deklarierten `count` logarithmisch verteilten Punkte begrenzt; Decode/Encode snappen konsistent auf den nächsten Gitterpunkt.
- `validate-space` warnt jetzt bei kollabierten oder ausgedünnten Gittern (`range`+`step` ohne hi auf dem Raster, `log_int` ohne mehrere ganze Zahlen/gerundete Grenzen, doppelte `list`-Werte, kollabierte `log_list`-Gitter).
- Szenarien mit `log_int` wurden auf `space_version: "2"` angehoben; bestehende Archive mit Version 1 werden dadurch als anderer Suchraum behandelt.
- Tests: vollständige Erreichbarkeit/Roundtrips für `log_int` (Basis 2 und 10), `range`+`step` inkl. nicht ausgerichtetem `hi`, `log_list`-Countmenge und Grid-Warnungen in `validate_scenario`.

### P3-9 Parameterdoku neben `README.md` — erledigt

**Dateien:** `PARAMETER.md`, `README.md`, `KONZEPT.md`, `src/config.rs`

- `PARAMETER.md` dokumentiert jedes Szenariofeld mit Default (aus `src/config.rs`), Wirkung und Wechselwirkungen sowie CLI-/GA-Inputs, Wrapper und Artefaktdateien.
- Abschnitte: Identität/Metadaten, Suchraum, Eval-Vertrag und v2-Seeds, Aggregation, Sampler, ε/HV, Timing, Regionen/Score/`fill_regions`, Stopp, CLI/GitHub Actions, Artefakte.
- `README.md` und `KONZEPT.md` verlinken die Operator-Referenz; `KONZEPT.md` bleibt die Spezifikation.

### P3-3 `round_wall_s` erfasst nur Plan-Start bis Merge-Ende — erledigt

**Dateien:** `.github/workflows/pareo-round.yml`, `.github/workflows/pareo-mock.yml`, `src/main.rs`, `src/orchestrator.rs`, `KONZEPT.md` §8, `PARAMETER.md`

- Workflows übergeben den Workflow-Run-Start (`run_started_at` über die Actions-API) als `--round-start-unix-s` an `merge-round`; damit umfasst `round_wall_s` Build, Prepare/Download und Warten auf Runner.
- `wall_s` startet einmalig bei Runde 0 (`wall_start_unix_s`, lokal ab `plan-round`) und läuft bis zum aktuellen Merge; Dispatch-Pausen zwischen Runden sind enthalten. Alte Archive ohne Anker akkumulieren weiter wie bisher.
- Test: künstlich vorgezogene Rundenstart-Timestamps für Runde 0/1 prüfen `round_wall_s`, `wall_start_unix_s` und die kumulierte Study-Wandzeit.

## Noch offen

### P3-8 Multimodaler Stresstest

**Dateien:** `src/mock_eval.rs`, `ci/scenarios/g20_mock.json`, `trials/G20.md`, `KONZEPT.md` §14.7

- **Ist:** G20 prüft HV gegen globales LHS auf dem invertierten ZDT1-Segment. Die Fläche ist analytisch und billig, aber im Wesentlichen unimodal: übrige Dimensionen erhöhen nur `g`.
- **Soll:** Ein zweites, billiges 2-Ziel-Mock mit mehreren Parametern und mehreren lokalen Pareto-Fronten. Nur ein Becken ist global gut; mindestens ein attraktives Becken ist dominiert; ein klar schlechtes Gebiet soll früh verlassen werden.
- **Messgrößen:** Abdeckung in Runde 0 über den ganzen Raum; Anteil Trials in bekannten guten vs. schlechten Boxen über die Runden; ob alle guten Becken in der Front auftauchen; Vergleich gegen globales Sobol/LHS bei gleichem Budget; Ablation `w_hv=0` und `explore_fraction`.
- **Lauf:** lokal mit Mock oder Mini-Eval-CLI, ohne SDOstream. ZDT4 oder ein eigenes Mock mit mehreren Gauß-Becken reichen.

## Offene Themen außerhalb dieses Repos / zurückgestellt

- **§16.10 v2-Ausbaustufen:** Kategorien↔Regionen (G4), `split`-Operator, Rollback/Replay (G13), optionale Seed-Variante B mit Seed-Liste.
- **Archiv-Fallback ohne State:** Lineage-/Regions-Historie wird naturgemäß nicht rekonstruiert (`recover_plan` startet Regionen auf Archivpunkten); bei Interpretation von `recovered_from=archive` berücksichtigen.
- **UI-Start / Token-Dispatch:** `#pareo` schreibt das v2-Szenario und zeigt Copy-Paste. Der Server ruft `gh` noch nicht auf. Ziel: Token in den Settings von `sdo-eval`, Datei `.dashboard.json` mit Modus `0600`, GET liefert nur `token_set`. Ohne Token bleibt Copy-Paste. Auto-Chain braucht `gh workflow run pareo-round.yml -f scenario=<name>.json -f round_index=0`. `scripts/run_until_stop.sh` bleibt Host-Fallback; ein Browser-Play soll diesen Loop nicht halten. Dasselbe Szenario während einer Kette nicht parallel starten; das Szenario muss committed und gepusht sein. Anleitung: `sdo-eval/docs/remote-setup.md`.
- **Laufbericht:** Nach `scripts/pull_ci.sh` liegen `pareto_front_latest.csv`, `archive.csv`, `trials.csv`, `regions.csv`, `merge_meta.json` und `next_regions.json` vor. Remote-Pareo-Läufe erscheinen in `sdo-eval` `#results` nicht. `archive.csv` trägt Parameter und die zwei Ziele, aber keinen stabilen Verweis auf den Eval-Report. Offen in `sdo-eval`: Reports-Chip mit HV-Verlauf, 2D-Front, Archiv, Stoppgründen, Timeout-/Fail-Anteil, Regionen pro Runde. Ein Trial öffnet den Eval-Lauf über die Run-ID. Ein Front-Punkt wird Preset. One-Shot bleibt eine Score-Zeile und zwei deklarierte Spalten; der Dateiname darf `scores.csv` werden, wenn `eval.csv` darauf zeigt. Zielbild: `sdo-eval/docs/ui/reports-pareo.md`.
- **`#pareo` Meta-Parameter:** Die Maske zeigt nur suchbare SDO-Hyperparameter (`k`, `x`, `rho`, Sampling-/Observe-Kurve, `t`, Rate, `outlier_ref_ratio`, `chi`, `zeta`, `e`, `chi_buffer`). Schalter der Trial-Seite fehlen. Pareo hängt `space.specs` automatisch als `--flag value` an; Flags außerhalb von `space.specs` und `eval.args` bleiben Eval-Defaults. Deshalb bleibt `--weighted-observe` bei `false`. Observe-Kurvenparameter können dann wirkungslos gesucht werden. Offen in `sdo-eval`: Trial-Seiten-Flags als feste Studienwerte nach `eval.args` schreiben, mindestens `weighted_sampling`, `weighted_observe`, `sample_repair`, `ratio_agg`, `observe_ratio_agg`, `batch_mode`, `chunk_size`, Outlier-Aggregation, Label-Flags, `horizon`, `window`, `score_offset`; optional `reverse_warmup`, `initial_points`. Boolesche Schalter später als `list` mit `true`/`false` suchbar machen.
- **`log_int`:** Pareo erlaubt jede ganze Zahl in `[lo, hi]`. Das Dashboard darf `log_int` über den ganzen deklarierten Bereich anbieten. Eine weitere Kernkorrektur blockiert das Zielbild nicht.
