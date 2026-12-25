# OFFENE PUNKTE — Review-Backlog

Dieses Dokument hält Schwachstellen, Robustheitslücken und offene Themen fest, die aus dem fachlichen Review gegen `KONZEPT.md` stammen. Es ist die Arbeitsliste für spätere Beiträge und ergänzt die Spezifikation, ohne sie zu ersetzen.

Prioritäten:

- **P1:** vor Produktiveinsatz beheben (Datenverlust, Fehlklassifikation, falsche Optimierungsentscheidung)
- **P2:** wichtige Robustheits- und Spezifikationslücken
- **P3:** kleinere Robustheits- oder Komfortpunkte
- **Offen (extern):** Themen außerhalb dieses Repos oder bewusst zurückgestellte Ausbaustufen

Stand: P1 und der Großteil von P2/P3 aus dem Review sind im Code umgesetzt und mit Regressionstests abgedeckt. Unten stehen die erledigten Punkte kurz als Nachweis und danach die noch offenen Themen.

## Erledigt aus dem Review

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

## Noch offen

### P2-9 Deklarierter Suchraum ist nicht vollständig erreichbar

**Dateien:** `src/space.rs` (`log_int_grid`, Snap/Encode), `KONZEPT.md` §4.3, Szenarien mit `log_int`

- **Grundsatz:** Jeder im Szenario deklarierte Suchraum muss vollständig erreichbar sein. `lo`/`hi`, `step`, `values` und `count` legen die erlaubte Menge fest; Log-Abbildung, Gitter und Snap dürfen Kandidaten daraus nicht stillschweigend streichen.
- **Ist (`log_int`):** Das Gitter enthält nur Potenzen der Log-Basis. Default `log_base=2` erlaubt also nur Exponenten von 2. Beispiel `k` mit `lo=250`, `hi=500` → nur `{256}`. Im Rialto-Lauf [`51779244748`](https://github.com/5imonk/pareo/actions/runs/51779244748) hatten alle 1862 OK-Trials `k=256`; die als `search` deklarierte Dimension war faktisch tot. `KONZEPT.md` §4.3 und der Test `log2_int_grid_powers_of_two` beschreiben genau dieses Ist-Verhalten.
- **Soll (`log_int`):** Alle ganzen Zahlen in `[lo, hi]` bleiben zulässig. Sampling, Trust-Region-Mapping und Hash nutzen weiter eine approximativ logarithmische Skala (Default log₂, optional `log_base: 10`), ohne Zwischenwerte auszuschließen.
- **Generalisierung:** Dieselbe Erreichbarkeitsregel gilt für alle Modi. `range` mit `step` muss jeden Rasterpunkt in `[lo, hi]` treffen. `list`/`log_list` dürfen nur die bewusst deklarierte bzw. per `count` verdünnte Menge meinen, nicht ein unbemerktes Teilgitter von `lo`/`hi`. `validate-space` soll kollabierte oder unerwartet ausgedünnte Gitter als Fehler oder Warnung melden, bis das neue `log_int`-Raster steht.
- **Folge:** `space_version` anheben, sobald sich die erreichbare Menge ändert; Snap, Encode, Hash, Tests und Dashboard-Log-Toggle anpassen. Bestehende Archive mit `log_int` sind danach ein anderer Suchraum.

### P3-2 Workflow-Timeout vs. Szenario-Budget

**Datei:** `.github/workflows/pareo-round.yml`, `src/config.rs`

- Hosted-Shards nutzen jetzt `timeout-minutes: 360`, passend zur 6-h-Kappe in `validate_scenario`.
- `runner_class=self_hosted` darf fachlich 6–24 h laufen, der Referenz-Workflow bricht den Shard aber weiter nach 360 Minuten ab. Entweder Timeout aus dem Szenario ableiten oder die Workflow-Grenze für Self-Hosted in der Validierung abbilden.

### P3-3 `round_wall_s` erfasst nur Plan-Start bis Merge-Ende

**Dateien:** Workflows, `src/orchestrator.rs`

- Build-/Prepare-/Download-Zeit vor dem Plan und Dispatch-Overhead werden bei `wall_budget_s` nicht erfasst. Als Näherung in `KONZEPT.md` §8 beschrieben; eine vollständige GA-Wanduhr wäre eine spätere Erweiterung.

### P3-6 Gemischte CSV-Fehlerklassifikation

- `csv::Reader`-Fehler werden als `EvalError` propagiert, Spalten-/Werteprobleme als `InvalidMetric`, Zeilenmismatch als `EvalError`. Bei Bedarf vereinheitlichen und dokumentieren.

### P3-7 Mock-Pfadfilter lässt `pareo-round.yml` aus

- Änderungen nur am Eval-Workflow triggern `pareo-mock.yml` nicht. Bei Bedarf den Pfadfilter um `.github/workflows/pareo-round.yml` ergänzen.

### P3-8 Multimodaler Stresstest

**Dateien:** `src/mock_eval.rs`, `ci/scenarios/g20_mock.json`, `trials/G20.md`, `KONZEPT.md` §14.7

- **Ist:** G20 prüft HV gegen globales LHS auf dem invertierten ZDT1-Segment. Die Fläche ist analytisch und billig, aber im Wesentlichen unimodal: übrige Dimensionen erhöhen nur `g`.
- **Soll:** Ein zweites, billiges 2-Ziel-Mock mit mehreren Parametern und mehreren lokalen Pareto-Fronten. Nur ein Becken ist global gut; mindestens ein attraktives Becken ist dominiert; ein klar schlechtes Gebiet soll früh verlassen werden.
- **Messgrößen:** Abdeckung in Runde 0 über den ganzen Raum; Anteil Trials in bekannten guten vs. schlechten Boxen über die Runden; ob alle guten Becken in der Front auftauchen; Vergleich gegen globales Sobol/LHS bei gleichem Budget; Ablation `w_hv=0` und `explore_fraction`.
- **Lauf:** lokal mit Mock oder Mini-Eval-CLI, ohne SDOstream. ZDT4 oder ein eigenes Mock mit mehreren Gauß-Becken reichen.

### P3-9 Parameterdoku neben `README.md`

**Dateien:** `README.md`, `KONZEPT.md`, `src/config.rs`

- `README.md` fasst das Szenario knapp; `KONZEPT.md` bleibt die Spezifikation.
- Offen: `PARAMETER.md` als Operator-Doku jedes Szenariofelds mit Default, Wirkung und Wechselwirkung. Defaults aus `src/config.rs`.
- Abschnitte: Identität, Suchraum, Eval-Vertrag und v2-Seeds, Aggregation, Sampler, ε/HV, Timing, Regionen/Score/`fill_regions`, Stopp, CLI/GA-Inputs, Artefakt-Dateien.

## Offene Themen außerhalb dieses Repos / zurückgestellt

- **Dashboard v2 (§16.8):** `sdo-eval`-Dashboard schreibt noch Legacy `source=eval`; Umstellung auf `source=pareo` steht aus. Pareo unterstützt beide Pfade; Legacy-`eval_identity` bleibt bewusst unverändert.
- **§16.10 v2-Ausbaustufen:** Kategorien↔Regionen (G4), `split`-Operator, Rollback/Replay (G13), optionale Seed-Variante B mit Seed-Liste.
- **Archiv-Fallback ohne State:** Lineage-/Regions-Historie wird naturgemäß nicht rekonstruiert (`recover_plan` startet Regionen auf Archivpunkten); bei Interpretation von `recovered_from=archive` berücksichtigen.
- **UI-Start einer Studie:** `#pareo` schreibt das Szenario und zeigt Copy-Paste; der Server ruft `gh` nicht auf. Auto-Chain braucht nur `gh workflow run pareo-round.yml -f scenario=<name>.json -f round_index=0`. `scripts/run_until_stop.sh` bleibt Host-Fallback und pollt stundenlang; ein Browser-Play soll diesen Loop nicht halten. Offen in `sdo-eval`: Commands um beide Starts ergänzen; optional lokaler Dispatch über `gh`, Status über `gh run list` / `gh run watch`. Dasselbe Szenario während einer Kette nicht parallel starten; das Szenario muss committed und gepusht sein.
- **Laufbericht:** Nach `scripts/pull_ci.sh` liegen `pareto_front_latest.csv`, `archive.csv`, `trials.csv`, `regions.csv`, `merge_meta.json` und `next_regions.json` vor. Remote-Pareo-Läufe erscheinen in `sdo-eval` `#results` nicht. Offen: Ansicht in `sdo-eval` (Front, Archiv, Trial-Drilldown in Scatter/`summary.csv`) und/oder eigene Pareo-Ansicht (Regionen, Lineages, HV-Verlauf, Coverage). Mindestinhalt: HV-Verlauf, 2D-Front, Archiv-Tabelle, Stoppgründe, Timeout-/Fail-Anteil, Regionen pro Runde.
- **`#pareo` Meta-Parameter:** Die Maske zeigt nur suchbare SDO-Hyperparameter (`k`, `x`, `rho`, Sampling-/Observe-Kurve, `t`, Rate, `outlier_ref_ratio`, `chi`, `zeta`, `e`, `chi_buffer`). Schalter der Trial-Seite fehlen. Pareo hängt `space.specs` automatisch als `--flag value` an; Flags außerhalb von `space.specs` und `eval.args` bleiben Eval-Defaults. Deshalb bleibt `--weighted-observe` bei `false`. Observe-Kurvenparameter können dann wirkungslos gesucht werden. Offen in `sdo-eval`: Trial-Seiten-Flags als feste Studienwerte nach `eval.args` schreiben, mindestens `weighted_sampling`, `weighted_observe`, `sample_repair`, `ratio_agg`, `observe_ratio_agg`, `batch_mode`, `chunk_size`, Outlier-Aggregation, Label-Flags, `horizon`, `window`, `score_offset`; optional `reverse_warmup`, `initial_points`. Boolesche Schalter später als `list` mit `true`/`false` suchbar machen.
