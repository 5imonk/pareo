# PARAMETER.md — Szenario- und Betriebsparameter

Operator-Referenz für jedes Szenariofeld sowie CLI- und GitHub-Actions-Inputs. Die Defaults sind aus `src/config.rs` abgeleitet; die fachliche Spezifikation bleibt [`KONZEPT.md`](KONZEPT.md). `validate-space` prüft Schema, Bereiche und Wechselwirkungen; die Tabellen nennen Fehler und Warnungen, wo sie für den Betrieb relevant sind.

Unbekannte JSON-Felder ignoriert Serde. Insbesondere die früheren Felder `eval.invocation` und `eval.forbidden_args` sind kein Schema mehr und werden nicht ausgewertet.

## 1. Identität und Metadaten

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `scenario_slug` | Dateiname ohne `.json` | Stabiler Kurzname für Artefakte (`pareo-archive-<slug>`), `scenario_name` in `trials.csv` und Archiv-Identität. Ein Wechsel bei vorhandenem Archiv bricht `plan-round`/`merge-round` ab; neues `out/` oder neuer Slug nötig. |
| `space_version` | **Pflicht**, nicht leer | Geht in `param_hash` und in die Archiv-Identität ein. Bei geänderter Suchraum-Semantik erhöhen; ein Wechsel gegen ein bestehendes Archiv bricht ab. |
| `scenario_seed` | `1` | Seed für Planung, Shard- und Trial-RNG (`plan_seed`/`shard_seed`/`trial_seed`). Gleicher Seed + Szenario + Zustand ⇒ gleiche Proposals. Unabhängig von den Eval-Seeds (`eval.seed_base`/`n_repeats`). CLI `--seed` überschreibt ihn zur Laufzeit (dann für alle Runden/Phasen konsistent übergeben). |
| `objectives` | **Pflicht** | Genau zwei Objekte `{ "name": …, "sense": "min" \| "max" }` mit verschiedenen Namen. Die Namen sind die CSV-Zielspalten. Die Reihenfolge ist der Tie-Break: besserer Wert in `objectives[0]`, dann `objectives[1]`, dann lexikografisch kleinere/ältere `run_id`. Heißt ein Objective `elapsed_s`, steht die Pareo-Walltime in `pareo_elapsed_s`⚠. |

⚠ Konkret heißt die Walltime-Spalte in `trials.csv` `pareo_elapsed_s`, sobald ein Objective `elapsed_s` heißt; sonst `elapsed_s`. Ein Objective `elapsed_s` zusammen mit `stop.compute_budget_s` erzeugt eine Warnung (Budget korreliert mit einem Ziel).

### `dataset` (Dataset-Fingerprint)

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `rel_path` | `null` | Relative Datensatzdatei. Ohne Mock verlangen `validate-space` und `run-shard`, dass sie auflösbar ist: Kandidaten sind `--data-dir` aus `eval.args` + `rel_path`, dann `rel_path` ab Arbeitsverzeichnis, dann relativ zum Szenario-Verzeichnis. Fehlt sie, Abbruch. Wird nicht automatisch an das Eval übergeben; Eval-Pfade stehen in `eval.args`. |
| `data_repo_sha` | `null` | Linker Teil des `dataset_fingerprint`; im Referenz-Workflow auf den `sdo-data`-Commit-SHA gesetzt. |
| `content_sha256` | `null` | Fallback für den linken Teil. Sind `data_repo_sha` **und** `content_sha256` leer und ist `rel_path` lokal auflösbar, berechnet `Scenario::load` automatisch den SHA-256 der Datei. Ohne Mock muss `validate-space` mindestens einen SHA/Fingerprint haben. |
| `dataset_id` | `null` | Optionaler Suffix im Fingerprint, z. B. für mehrere Varianten desselben Pfads. |

`dataset_fingerprint` ist ohne Mock `{data_repo_sha \| content_sha256}:{normalized_rel_path}[:{dataset_id}]`, im Mock `mock:{scenario_slug}[:{dataset_id}]` für Default-ZDT1 und `mock:{scenario_slug}:{mock_model}[:{dataset_id}]` bei jedem anderen `eval.mock_model`. Er geht in `param_hash` und jede Trial-Zeile ein. Ein Wechsel von `space_version`, `dataset_fingerprint`, `eval_identity` oder `scenario_slug` bei bestehendem Archiv bricht ab (Archiv-Identitätsprüfung in Plan/Merge).

## 2. Suchraum

`space.specs` ist eine nichtleere Liste von `SearchSpec`-Objekten mit eindeutigen Namen und mindestens einem `role: "search"`. Jeder Eintrag wird im laufenden Trial automatisch als `--<name-mit-bindestrichen>` `Wert` an das Eval angehängt, sofern `eval.args` nicht bereits genau diesen Flag enthält (siehe Abschnitt 3).

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `name` | **Pflicht** | Eindeutiger Parametername; Platzhalter `{<name>}` in `eval.args`, automatischer CLI-Flag `--<name>` (Unterstriche → Bindestriche). |
| `role` | **Pflicht** | `fixed` (Festwert, nimmt nicht an der Suche teil) oder `search` (Suchdimension). |
| `mode` | **Pflicht** | `fixed`, `range`, `log_range`, `log_int`, `list`, `log_list`. |
| `lo`, `hi` | `null` | Grenzen für `range`, `log_range`, `log_int`, `log_list`. Es muss `lo < hi` gelten; Log-Modi verlangen `lo > 0`. |
| `step` | `null` | Nur `range`: positive Schrittweite. Treffer sind `lo + k*step ≤ hi`; jeder Rasterpunkt ist erreichbar. Warnt bei kollabiertem Gitter oder wenn `hi` nicht auf dem Raster liegt. |
| `value` | `null` | Pflicht für `mode: "fixed"`; kanonischer fester Wert (typisch bei `role: "fixed"`). |
| `values` | `null` | Pflicht für `mode: "list"`, nicht leer; genau diese Werte sind im Suchraum (Duplikate warnen). Regionen binden Teilmengen in `bound_lists`; fehlt die Bindung, gilt die volle Liste. `validate-space` warnt bei `search`+`list`. `log_list` bleibt kontinuierliche Geometrie. |
| `count` | `null` | Für `log_list` Pflicht, ≥ 2: Anzahl logarithmisch verteilter Gitterpunkte zwischen `lo` und `hi`. |
| `log_base` | `2` | `2` oder `10`; steuert die logarithmische Abbildung von `log_int`. Andere Werte sind Validierungsfehler. |

| `mode` | Anforderungen | Erreichbarkeit / Sampling |
|--------|---------------|---------------------------|
| `fixed` | `value` | Kein Suchraum; Wert wird unverändert eingesetzt. |
| `range` | `lo`, `hi`; `step` optional | Ohne `step` linear kontinuierlich. Mit `step` genau die Rasterpunkte `lo + k*step ≤ hi`; Off-Grid-Werte werden abgelehnt. |
| `log_range` | `lo > 0`, `lo < hi` | Kontinuierlich logarithmisch zwischen `lo` und `hi`. Basisunabhängig in der normierten `[0,1]`-Abbildung. |
| `log_int` | `lo > 0`, `hi > lo` | **Jede ganze Zahl** in `[ceil(lo), floor(hi)]` ist zulässig und erreichbar; die Abbildung ist logarithmisch (`log_base`) und rundet/clamped auf ganze Zahlen. Warnt bei kollabiertem Gitter oder gerundeten Grenzen. |
| `list` | `values` nicht leer | Genau die deklarierten Werte. |
| `log_list` | `lo > 0`, `lo < hi`, `count ≥ 2` | Genau `count` logarithmisch verteilte Punkte `lo * (hi/lo)^(i/(count-1))`; nur diese Gitterpunkte sind gültig. Warnt bei ausgedünntem Gitter. |

Nur kontinuierliche `search`-Dims (`range`, `log_range`, `log_int`, `log_list`) fließen in Trust-Box-Geometrie, FPS und `uncovered_volume_proxy` ein. `list`-Kategorien und `fixed` bleiben von der Box ausgenommen: Kategorien werden pro Trial unabhängig über die volle erlaubte Liste gesampelt (G4). `validate-space` warnt bei kollabierten/ausgedünnten Gittern.

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `max_proposal_resamples` | `32` | Gemeinsames Resample-Budget pro Trial-Slot für `invalid_params` und `dedup_skipped`: nach dem initialen Proposal bis zu `max_proposal_resamples` weitere Versuche. Ist das Budget erschöpft, bleibt der Slot geplant, aber ohne Eval (`invalid_params` bzw. `dedup_skipped`); zählt nicht für UCB/Pareto/`max_evals`. Muss ≥ 1 sein. |

## 3. Eval-Vertrag und v2-Seeds

### `eval`

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `binary` | `null` | Eval-Binary. Ohne Mock (`--mock-eval`/`MOCK_EVAL=1`) in `validate-space`/`run-shard` Pflicht; kein Default-Binary. Relative Pfade sind riskant, weil das Eval mit Arbeitsverzeichnis im Trial-/Seed-Ordner läuft; absolute Pfade empfohlen. Der Referenz-Workflow setzt es auf das gebaute Toolchain-Binary. |
| `mock_model` | `zdt1` | Nur im Mock: `zdt1` (invertiertes ZDT1-Segment, G20), `multimodal` (vier Becken, P3-8), `zdt3` (unterbrochene Front), `list_basin` (`list` wählt das Becken), `zdt1_nuisance` (ZDT1 nur auf den ersten zwei Suchdims). `multimodal` erwartet mindestens drei `search`-Parameter; `list_basin` zwei kontinuierliche plus eine `search`-`list`; sonst warnt `validate-space`. Mock-Koordinaten nutzen dieselbe `[0,1]`-Kodierung wie die Trust-Box. Ohne Mock ohne Wirkung. |
| `args` | `[]` | Explizite Argumente vor den automatisch angehängten Parameter-Flags. Platzhalter: `{out_dir}` (Arbeitsverzeichnis des Subprozesses; bei v2 der **Seed-Ordner**), `{<param>}` (aufgelöster Wert jedes deklarierten `space.specs`-Params), `{seed}` (nur v2, numerischer Seed). Unbekannte, leere oder unbalancierte Platzhalter sind Validierungsfehler. Danach hängt Pareo alle Params als `--<name-mit-bindestrichen> <wert>` an, sofern `"args"` nicht schon `--<flag>` oder `--<flag>=…` enthält. |
| `csv` | `"summary.csv"` | CSV-Dateiname relativ zum Arbeitsverzeichnis des Subprozesses (Legacy: `trial-<t>/`; v2: `seed-<s>/`). |
| `csv_columns` | `null` | Optionale Deklaration der erwarteten Spalten. Fehlt sie, warnt `validate-space`; ist sie gesetzt, müssen beide Objective-Namen enthalten sein (sonst Fehler). Der Parser sucht die Objective-Spalten im CSV-Header und klassifiziert fehlende Spalten als `invalid_metric`. |
| `repeat_rows` | `null` (bei komplett fehlendem `eval`-Block: `aggregated`) | `per_seed` oder `aggregated`. Legacy `source=eval`: fehlender Wert warnt und nutzt die Zeilenprüfung; deklariert `aggregated` genau eine Datenzeile, `per_seed` mit `n_repeats > 1` lehnt eine einzelne Zeile ab. v2 `source=pareo`: **zwingend `per_seed`**, jeder Seed-Subprozess liefert genau eine Datenzeile. Zeilen-Mismatch → `invalid_metric`. |
| `n_repeats` | `null` | Bei v2 Anzahl `K` der Seeds pro Trial (`null` ⇒ `K = 1`); muss ≥ 1 sein. Bei Legacy optional; falls gesetzt ≥ 1, fließt es in `eval_identity`/Hash ein und wird für die Zeilenprüfung herangezogen. |
| `seed_base` | `0` | Erster Modell-Seed bei `source=pareo`: Seeds sind `seed_base .. seed_base + K - 1`. Bei Legacy ohne Wirkung auf die Subprozessaufrufe. |
| `identity` | `{}` | Freie Provenance-Map `key → string`, geht in `eval_identity` und `param_hash` ein. Bei v2 kommen `n_repeats`, `seed_mode=pareo`, `seed_base`, `seed_schedule=common` und pro Objective `pareo_agg_<name>=<agg>:<param>` hinzu (überschreiben gleiche Schlüssel). Legacy-`eval_identity` bleibt ohne v2-Zusätze; ein gesetztes Legacy-`n_repeats` wird eingetragen. |

**Wichtig für den `eval`-Block:** Wird `eval` ganz weggelassen, gilt `EvalConfig::default()` (inkl. `csv = "summary.csv"`, `repeat_rows = Some("aggregated")`). Wird `eval` als Objekt geschrieben, sind nicht deklarierte Option-Felder (`csv_columns`, `repeat_rows`, `n_repeats`) leer; `repeat_rows` fehlt dann effektiv und wird im Legacy-Pfad gewarnt.

**Arbeitsverzeichnis und Prozess:** Das Eval läuft mit `current_dir` im Arbeitsordner (`out/round-<k>/shard-<i>/trial-<t>` bzw. v2 `…/seed-<s>`), schreibt `stdout` nach `/dev/null`, `stderr` in eine temporäre Logdatei (maximal 16 KiB gelesen, danach entfernt). Exit ≠ 0 wird mit Exit-Code und erster nichtleerer `stderr`-Zeile in `error_reason` gemeldet. Timeout beendet unter Unix die Prozessgruppe (`SIGKILL`) und wartet kurz nach.

### Status- und Fehlerklassifikation (P3-6)

| `status` | Auslöser / Bedeutung | Zählt zu Pareto/HV/UCB/`max_evals`? |
|----------|----------------------|--------------------------------------|
| `ok` | Prozess Exit 0 und gültige Zielwerte (zwei endliche Werte, Metrikvertrag erfüllt). | Ja (nur `ok` zählt). |
| `timeout` | Subprozess (bzw. v2 Seed-Gruppe) überschreitet `trial_timeout_s` (aufgelöst). | Nein; zählt nicht als `n_trials` für UCB. Timeout-only-Runde erhöht `fail_streak`. |
| `eval_error` | Prozess-/Datei-/CSV-Syntaxfehler: Spawn/Prozessstart, Exit ≠ 0, CSV fehlt/nicht lesbar, Reader-/Header-/Datensatz-Syntax- oder I/O-Fehler, Stderr-/Arbeitsordnerfehler. | Nein. |
| `invalid_metric` | Eval lief mit Exit 0 und die CSV ist lesbar, aber der Metrikvertrag ist verletzt: fehlende Objective-Spalte, leere CSV, falsche Zeilenanzahl für `repeat_rows`/v2-Seed, nicht-numerische/fehlende/NaN/Inf-Werte, Aggregationsfehler. | Nein; Grund in `error_reason` (bei v2 mit `seed=<s>`-Bezug). |
| `invalid_params` | Dekodierter/snappter Wert verletzt den Validator (z. B. `range`-Step, `log_int` außerhalb, `list`-Wert) und Resample-Budget ist erschöpft. | Nein; Slot bleibt geplant, kein Eval. |
| `dedup_skipped` | `param_hash` ist bereits im Archiv oder früher in diesem Shard bekannt; Resample-Budget erschöpft. | Nein; kein Eval. Same-Round-Kollisionen zwischen Shards werden erst im Merge gezählt (`same_round_hash_collisions`). |

Alle Nicht-`ok`-Zeilen tragen leere Zielzellen in `trials.csv` und werden nie in `archive.csv`/Front übernommen. `compute_budget_s` summiert nur `ok`-Archivzeilen; `max_evals` zählt nur `ok`-Archivzeilen.

### v2-Seed-Gruppe (`repeat_aggregation.source = "pareo"`)

- Pflichtfelder: `repeat_aggregation.source = "pareo"`, `eval.repeat_rows = "per_seed"`, `{seed}` in `eval.args`. `eval.n_repeats = K` (Default 1) bestimmt die Seed-Anzahl; `eval.seed_base` den ersten Seed.
- Pareo startet pro Trial **`K` Subprozesse** nacheinander im gemeinsamen Gruppenbudget `eval_timing.resolved_trial_timeout_s()`. Seed `s` läuft in `…/trial-<t>/seed-<s>/`; `{out_dir}` zeigt auf diesen Seed-Ordner. Jeder Seed muss Exit 0 liefern und in `eval.csv` **genau eine Datenzeile** mit beiden endlichen Objective-Werten schreiben.
- Jeder Fehler/Timeout eines Seeds lässt den ganzen Trial scheitern (keine Teilaggregation): fehlende/unlesbare/Syntax-CSV → `eval_error`; lesbare CSV mit falscher Zeilenzahl/fehlender Spalte/NaN/Inf → `invalid_metric`. Timeout eines Seeds oder des Gruppenbudgets → `timeout`.
- Nach allen `K` Seed-Zeilen aggregiert Pareo pro Objective gemäß `repeat_aggregation` (Abschnitt 4). `elapsed_s` ist die Walltime der **gesamten Seed-Gruppe**. `eval_seeds` in `trials.csv` enthält die Seed-Liste (`s0;s1;…`) auch bei Fehlern/Timeouts; bei Legacy ist die Spalte leer.

## 4. Aggregation (`repeat_aggregation`)

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `source` | `"eval"` | `eval`: das Eval liefert bereits eine aggregierte Zeile pro Trial; Pareo vertraut ihr und darf nicht doppelt aggregieren. `pareo`: Pareo startet pro Seed einen Prozess (v2) und aggregiert die Seed-Zeilen sense-aware pro Objective. |
| `repeat_agg` | `"identity"` | Standard-Aggregator für Objectives ohne `per_objective`-Eintrag. Bei `source=eval` sind nur `identity`/`eval` erlaubt. |
| `repeat_agg_param` | `0.5` | Parameter des Standard-Aggregators; endlich und ≥ 0, für `cvar` in `(0, 1]`. |
| `per_objective` | `{}` | Map `Objective-Name → { "repeat_agg": …, "repeat_agg_param": … }`. Überschreibt `repeat_agg`/`repeat_agg_param` je Ziel; `repeat_agg_param` dort hat ebenfalls Default `0.5`. Unbekannte Objective-Namen warnen; unbekannte Aggregatoren/ungültige Parameter sind Fehler. Bei `source=eval` ist auch pro Objective nur `identity`/`eval` erlaubt (sonst Fehler: Doppelaggregation). |

### Palette (sense-aware, sobald Pareo aggregiert)

Alle Aggregatoren außer `identity`/`eval` und den wörtlichen `min`/`max` werden für `sense: min` intern auf `-x` angewandt und das Ergebnis zurückgedreht, sodass die Strafe in Richtung „schlechter“ wirkt:

| Aggregator | Parameter | Wirkung (schematisch; `max` / `min`) |
|------------|-----------|---------------------------------------|
| `identity`, `eval` | ignoriert; muss ≥ 0 sein | Passthrough; akzeptiert genau einen Wert/eine Zeile. Bei `source=pareo` mit `K > 1` Validierungsfehler; mit `K = 1` nur Warnung (wirkungslos). |
| `median` | ignoriert | Median der Seeds (`max` und `min` gleich). |
| `mean` | ignoriert | Arithmetisches Mittel (`max` und `min` gleich). Für ein `elapsed_s`-Objective empfohlen; andere Aggregatoren warnen bei `source=pareo`. |
| `min`, `max` | ignoriert | Wörtliches Roh-Minimum/Maximum über die Seeds, **ohne** Sense-Flip (unabhängig von `sense`). |
| `best`, `worst` | ignoriert | Bestes/schlechtestes Seed-Ergebnis gemäß `sense` (bei `max`: Maximum/Minimum; bei `min`: Minimum/Maximum). |
| `penalized-median` (Alias `penalized_median`) | λ ≥ 0 | Median minus λ·Abstand zum schlechtesten Seed; bei `min` entsprechend Median plus λ·Abstand nach oben. |
| `mean-std` (Alias `mean_std`) | λ ≥ 0 | Mittel minus λ·Stichproben-Std (`max`); bei `min` Mittel plus λ·Std. |
| `cvar` | α in `(0, 1]` | Mittel der schlechtesten `ceil(α·n)` Seed-Werte (bei `max` die niedrigsten, bei `min` die höchsten Rohwerte). |
| `lower-bound` (Alias `lower_bound`) | Multiplikator ≥ 0 | Mittel minus Parameter·Standardfehler (`max`); bei `min` Mittel plus Parameter·SEM. |

### Wechselwirkungen

- **`source=eval`:** `repeat_rows` sollte gesetzt sein; fehlt es, warnt `validate-space` (Legacy-Fallback auf Zeilenprüfung). Hat mindestens ein Objective `sense: min`, warnt `validate-space`: die Aggregationsrichtung des Evals liegt außerhalb von Pareo. Pareo akzeptiert nur `identity`/`eval`; andere Aggregatoren (global oder in `per_objective`) sind Fehler.
- **`source=pareo`:** verlangt `eval.repeat_rows=per_seed` und `{seed}` in `eval.args` (sonst Fehler). `identity`/`eval` mit `K > 1` ist Fehler, mit `K = 1` Warnung. Ein Objective `elapsed_s` mit Aggregator ≠ `mean` warnt. Ist Aggregation aktiv (Pareo-Quelle mit nicht-`identity` global oder in `per_objective`) und `pareto.epsilon = [0, 0]` ohne `epsilon_auto`, warnt `validate-space` (Produktion: ε kalibrieren oder strict bewusst).
- Parameterprüfung: unbekannter Aggregator oder Parameter nicht endlich/negativ ist Fehler; `cvar` verlangt `0 < param ≤ 1`.

## 5. Sampler

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `sampler` | `"lhs"` | `lhs`, `sobol`, `nsga2`, `smsemoa` oder `auto` (Parsing ohne Groß-/Kleinschreibung). Unbekannter Wert ist Validierungsfehler. |
| `sampler_threshold` | `32` | Muss ≥ 1 sein. Bei `auto`: Sobol bis einschließlich `trials_per_shard ≤ sampler_threshold`; darüber NSGA-II, sofern mindestens 4 Trials/Shard. |

- **`lhs`:** Latin-Hypercube in der jeweiligen Box; deterministisch aus `shard_seed`.
- **`sobol`:** Owen-gescramblete Sobol-Folge (`sobol_burley`), deterministisch aus `shard_seed`.
- **`nsga2`:** lokaler 2-Ziel-NSGA-II-Operator pro Split (Refine- und Wide-Box getrennt): initiale LHS-Population, schnelle nichtdominierte Sortierung, Crowding, SBX/Polynom-Mutation; Population ca. halbes Split-Budget. Nur `ok`-Trials gehen in die Population ein, Fehler/Dedup verbrauchen dennoch Generation-Slots. Bei weniger als 4 Trials/Shard fällt `nsga2` mit Warnung auf Sobol zurück.
- **`smsemoa`:** lokaler 2-Ziel-SMS-EMOA pro Split, steady-state `(μ+1)`: initiale LHS-Population `μ ≈ budget/2`, danach je ein Nachkomme (SBX/Polynom-Mutation) in der Box. Ist die Population größer als `μ`, fällt zuerst die schlechteste Front; bei mehreren Punkten dort der kleinste 2D-HV-Beitrag (`hv_contribution`). Nur `ok`-Trials gehen in die Population. Bei weniger als 4 Trials/Shard fällt `smsemoa` mit Warnung auf Sobol zurück. Default bleibt `lhs`; `auto` schaltet nicht auf SMS-EMOA.
- **`auto`:** löst pro Shard anhand der **aufgelösten** Trial-Anzahl `n_trials` auf: `n_trials > sampler_threshold && n_trials ≥ 4` ⇒ NSGA-II, sonst Sobol. Die Auflösung erfolgt nach `trials_per_shard_mode` (Abschnitt 7).
- Der effektive Algorithmus, der angeforderte Wert und die geplante Trial-Anzahl stehen in `shard_meta.json` (`sampler`, `sampler_requested`, `trials_per_shard_planned`). Die tatsächliche Trial-Anzahl kann durch das Shard-Budget oder Timeout kleiner sein.

### Empfehlung

Die Defaults bleiben `sampler=lhs`, `trials_per_shard=15` und `sampler_threshold=32`. Die Wahl darunter kommt aus den lokalen Mock-Benches in [`trials/BENCH.md`](trials/BENCH.md) (fünf Seeds, gleiches Gesamtbudget gegen globales LHS/Sobol). Sie ist eine Betriebshilfe, kein zweites Produktions-Gate.

| Lage | Empfehlung |
|------|------------|
| Unbekannte Fläche, Produktion, hohe Dimension | `sampler=lhs`, `trials_per_shard=15`, mehrere Merge-Runden. Wenn Evals billig genug sind: `50`. |
| Kleine Dimension, glatte oder multimodale Front, 50–100 Trials/Shard | optional `smsemoa`; auf ZDT1 d=3 und multimodal lag es in den Benches vor `lhs`. |
| Kleine Dimension, 50 Trials/Shard | `nsga2` oder `auto` nur nach eigener Messung; auf d=3 half es leicht, auf d=10 lag es hinter `lhs`. |
| Viele irrelevante Parameter | `lhs` oder Shard-`sobol`. Auf Nuisance d=10 mit 50 Trials war Shard-`sobol` die beste Pareo-Variante; `nsga2`/`auto`/`smsemoa` holten die globale Baseline dort nicht. |
| Mini-Budget unter 4 Trials/Shard | `lhs` oder `sobol`. `nsga2`/`smsemoa` fallen auf Sobol zurück; `auto` bleibt bei Sobol bis einschließlich `sampler_threshold`. |

Gleichbudget 240 auf ZDT1 d=3: Schnitt `4` Regionen × `15` Trials × `4` Runden lag vor `2×30×4`. Mehr Regionen mit dem Default-Shardbudget sind hier der bessere Schnitt. `trials_per_shard=100` hebt das HV weiter, schließt die Lücke zu globalem Sobol auf d=10 und Nuisance aber nicht zuverlässig.

## 6. ε/HV (`pareto`)

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `epsilon` | `[0.0, 0.0]` | Manuelle Laumanns-ε-Dominanz in **Roh-Einheiten** je Ziel (≥ 0, endlich). Für `pareto_front_latest.csv`, `pareto_front_delta.csv` und Archiv-Dedup; für HV/Score wird auf die normierte Skala umgerechnet (`ε_i / max(span_i, epsilon_floor)`). `[0,0]` = exakte 2D-Nichtdominiertheit. |
| `epsilon_auto` | `null` | Optional: pro Merge aus der Standardabweichung (Stichprobe, n−1) der endlichen `ok`-Archivwerte **vor** der Runde. `epsilon_i = min(factor · std_i, max_i)`; erst ab `min_trials` Werten aktiv, sonst bleibt `epsilon` Fallback. Loggt `pareto_epsilon`, `epsilon_auto_active`, `epsilon_auto_std` in `merge_meta.json`. |
| `epsilon_auto.factor` | `0.25` | > 0 und endlich (Validierungsfehler sonst). |
| `epsilon_auto.min_trials` | `5` | ≥ 2; darunter bleibt `epsilon_auto` inaktiv. |
| `epsilon_auto.max` | `null` | Optionaler Cap `[max0, max1]` in Roh-Einheiten, beide ≥ 0 und endlich. |
| `hv_scale` | `"running"` | `running`: Min/Max der HV-Normierung laufen mit dem Archiv bis Runde k. `fixed_after_round`: ab `hv_scale_fixed_after_round` eingefrorene Bounds für HV, Score und relative HV-Gewinne; verhindert Skalensprünge. |
| `hv_scale_fixed_after_round` | `null` | Pflicht bei `hv_scale = "fixed_after_round"` (sonst Fehler); Rundenindex `r`, bis einschließlich Runde `r` laufende Bounds, danach eingefroren. Wird bei `fixed_after_round` in `global/hv_scale_bounds.json` persistiert und in `archive_meta.json` gespiegelt. |
| `hv_ref` | `null` | Optionaler Referenzpunkt `[r0, r1]` in normierter Skala (endlich); ohne Angabe `[-0.05, -0.05]` (5 % unter dem normierten Minimum). Punkte auf/unter dem Referenzpunkt tragen 0 zum HV bei, bleiben ggf. auf der Rohfront. |
| `epsilon_floor` | `1e-9` | > 0 und endlich. Schutz gegen degenerierte Spannen bei Normierung, ε-Skalierung und `scale_delta`. |
| `scale_delta_warn` | `0.1` | ≥ 0 und endlich. Warnschwelle für max. relative Änderung der gespeicherten HV-Bounds gegenüber der Vorrunde (`merge_meta.scale_delta`); die Änderung wird nicht automatisch rückgängig gemacht und stoppt nicht. |

**ε-Dominanz und Tie-Break:** `a` ε-dominiert `b`, wenn `g_i(a) + ε_i ≥ g_i(b)` für beide Ziele (nach Sense-Flip auf „größer ist besser“). Strikte ε-Dominanz verdrängt; gegenseitige ε-Dominanz/ε-Äquivalenz behält genau einen Repräsentanten mit deterministischem Tie-Break: größeres primäres Ziel (`objectives[0]`), dann sekundäres Ziel, dann lexikografisch kleinere/ältere `run_id`. `pareto_front_delta.csv` enthält neue Repräsentanten sowie Punkte, die einen bisherigen Frontpunkt strikt ε-dominiert haben.

**HV-Welt:** HV wird über die ε-Front in normierter Skala berechnet (`running`: Min/Max aus `ok`-Archiv; `fixed_after_round`: eingefrorene Bounds, kein Clipping auf `[0,1]`; neue Extreme dürfen `> 1` gehen und lösen nur `hv_bounds_exceeded` in `merge_meta.warnings` aus). Mindestens 5 `ok`-Archivtrials und eine nicht-degenerierte Skala (beide Spannen > `epsilon_floor`) sind nötig: sonst bleibt der HV-Stopp inaktiv, `w_hv` wird effektiv 0 und `scale_ok=false`; der Score nutzt dann nur UCB + Cover. `scale_delta` wird bei vorhandenen Vorrunden-Bounds als max. relative Änderung von Min/Max berechnet und gegen `scale_delta_warn` gewarnt.

## 7. Timing (`eval_timing`)

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `profile` | `"fast"` | `fast`, `slow` oder `custom`. Latenz-Einordnung/Dokumentation; **die Zahlenfelder werden nicht automatisch aus dem Profil gefüllt**. Bei `custom` ist ein aufgelöster Timeout nötig (Fehler, wenn `trial_timeout_s` und `trial_elapsed_upper_s` fehlen). |
| `runner_class` | `"hosted"` | `hosted` oder `self_hosted`. Steuert die harte Kappe: `hosted` verlangt `shard_job_timeout_s ≤ 6 h` und `shard_wall_budget_s + job_overhead_s + trial_timeout_s < 6 h`; `self_hosted` erlaubt bis 5 Tage GitHub-Actions-Limit, sofern `shard_job_timeout_s` entsprechend gesetzt ist. Der Referenz-Workflow bleibt auf `ubuntu-latest`; self-hosted braucht eigenes `runs-on`. |
| `expected_trial_elapsed_s` | `1.0` | > 0 und endlich. Planungs-/Fallback-Dauer `t_eff` für `trials_per_shard_mode=auto`, Budget-Reserve im Shard und die Warnung `trials_per_shard × Dauer > shard_wall_budget_s`. Bezieht sich auf den ganzen Trial-Aufruf (bei v2 inkl. aller K Seeds). |
| `trial_elapsed_upper_s` | `5.0` (nur bei komplett weggelassenem `eval_timing`) | > 0 und endlich, optional. Worst-Case pro Trial für Timeout-Fallback (`× per_trial_timeout_margin`) und für die Budgetwarnung (`n_trials × upper`). |
| `trial_timeout_s` | `30.0` (nur bei komplett weggelassenem `eval_timing`) | > 0 und endlich, optional. Harte Obergrenze pro Trial (bei v2 für die ganze Seed-Gruppe); Überschreitung → `timeout`. Auflösung: expliziter Wert, sonst `trial_elapsed_upper_s × per_trial_timeout_margin`. Muss ≤ `shard_wall_budget_s` sein. |
| `per_trial_timeout_margin` | `1.25` | > 0 und endlich; nur für die Fallback-Berechnung des Timeouts aus `trial_elapsed_upper_s`. |
| `shard_wall_budget_s` | `14400.0` | > 0 und endlich. Weiches Shard-Budget: `run-shard` plant/startet keine weiteren Trials, wenn `trial_index > 0` und `elapsed + t_est > budget` (oder `elapsed > budget`); das Ergebnis ist ein reguläres partielles `trials.csv`. Grundlage der Auto-Trial-Formel. |
| `job_overhead_s` | `600.0` | ≥ 0 und endlich. Overhead-Reserve (Download/Upload/Setup) in der Workflow-Job-Kappenprüfung; kein harter Laufzeitwert. |
| `shard_job_timeout_s` | `21600.0` (6 h) | > 0, endlich, ≤ 5 Tage (GitHub-Limit); bei `hosted` ≤ 6 h. Regelt Job-`timeout-minutes` im Workflow (`pareo-round.yml`-Input `shard_timeout_minutes`, abgeleitet `ceil(s/60)`; manueller Default 360). Validierungsfehler, wenn `shard_wall_budget_s + job_overhead_s + trial_timeout_s ≥ shard_job_timeout_s` (bzw. `≥ 6 h` bei hosted). |
| `trials_per_shard` | `null` | Optionaler Alias; die effektive Trial-Anzahl kommt vom Root-Feld `trials_per_shard`, sonst von hier, sonst `15`. Beide expliziten Felder müssen ≥ 1 sein. |
| `trials_per_shard_mode` | `"fixed"` | `fixed`: effektive Trial-Anzahl wie oben (`15` Default). `auto`: `max(1, floor(auto_trials_safety × shard_wall_budget_s / t_eff))` pro Shard; `t_eff` ist `p95(elapsed_s)` der `ok`-Archivtrials, sofern `use_archive_p95_after_round` für die Runde aktiv ist, sonst `expected_trial_elapsed_s`. Explizite `trials_per_shard`-Felder bleiben bei `auto` für die Formel ungenutzt, werden aber auf ≥ 1 geprüft. |
| `auto_trials_safety` | `0.85` | > 0 und endlich; Anteil des Shard-Budgets für geplante Trials im `auto`-Modus. |
| `use_archive_p95_after_round` | `1` | Ganzzahl. `0` deaktiviert die Archiv-`p95`-Schätzung; ab `round_index ≥ Wert` (und Wert > 0) wird `p95` der `ok`-Archiv-`elapsed_s` (Nearest-Rank) als `t_eff` genutzt, sofern Werte existieren. |
| `max_timeout_fraction` | `0.05` | In `[0,1]`; nur Warnschwelle pro Merge-Runde: Anteil `timeout` unter den Runden-Trials > Schwelle erzeugt eine Warnung in `merge_meta.warnings`, keine automatische Änderung/Stopp. |

| Root-Feld | Default | Wirkung |
|-----------|---------|---------|
| `trials_per_shard` | `null` → `eval_timing.trials_per_shard` → `15` | Bevorzugte Trial-Anzahl pro Shard. Gilt als Obergrenze der geplanten Slots; tatsächlich ausgeführte Trials können durch Dedup/Invalid-Params/Resample oder das Shard-Budget kleiner sein. Bei `mode=auto` wird der Wert durch die Formel ersetzt (explizite 0 ist trotzdem Fehler). Empfehlung und Samplerwahl: Abschnitt 5. |

**Option-Falle bei `eval_timing`:** Wird der ganze Block weggelassen, gelten `EvalTiming::default()`-Werte inkl. `trial_elapsed_upper_s = Some(5.0)` und `trial_timeout_s = Some(30.0)`. Wird `eval_timing` als Objekt geschrieben und Felder weggelassen, sind optionale Felder (`trial_timeout_s`, `trial_elapsed_upper_s`, `trials_per_shard`) leer. Dann gilt `resolved_trial_timeout_s = trial_elapsed_upper_s × per_trial_timeout_margin` (falls Upper gesetzt) oder `None`; `run-shard`/Probe verwenden dann 30 s Fallback, und `validate-space` prüft die Timeout-Kappen nicht (außer `profile=custom`). Für Produktion Timeout explizit setzen.

**Validation und Laufzeit:** Fehler bei `trial_timeout_s > shard_wall_budget_s`, bei gerissener Job-/Hosted-Kappe, `shard_job_timeout_s ≤ 0` oder > 5 Tage, nicht-positiven/finiten Zahlen. Warnung, wenn `trials_per_shard × (trial_elapsed_upper_s oder expected_trial_elapsed_s) > shard_wall_budget_s`, und wenn ein Objective `elapsed_s` heißt und `stop.compute_budget_s` gesetzt ist. Im Shard wird `trial_est_s = min(effective_trial_elapsed_s(archive_p95), timeout)` als Reserve verwendet; die Auto-Formel und die `use_archive_p95_after_round`-Freigabe gelten pro Runde.

## 8. Regionen, Score und `fill_regions`

### Root-Felder für Regionen

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `max_regions` | `2` | ≥ 1; harte Obergrenze für Regionen/Shards pro Runde und Größe der GA-Matrix. `n_regions` kann kleiner sein. |
| `explore_fraction` | `0.25` | In `[0,1]` (endlich). Zahl neuer Explore-Regionen pro Runde: `E_explore = max(1, floor(explore_fraction × max_regions))` für `max_regions ≥ 2`, sonst `0`. `E_carry = max_regions − E_explore` ist die maximale Zahl überlebender Refine-Regionen. Wegen `max(1, …)` entsteht bei `max_regions ≥ 2` immer mindestens eine neue Explore-Region, auch bei `explore_fraction=0`. Neue Explore-Regionen bekommen neue `lineage_id` und `L = region.l_init`. |
| `refine_fraction` | `0.65` | In `[0,1]`; Anteil der Shard-Trials in der aktuellen Trust-Box. `refine_fraction + wide_fraction` muss (Toleranz 1e-6) genau 1 ergeben, sonst Fehler. Pro Shard: `n_refine = round(n_trials × refine_fraction)`, außer bei `wide_only` (letzte Chance): `n_refine = 0`. |
| `wide_fraction` | `0.35` | In `[0,1]`; komplementärer Anteil `n_wide = n_trials − n_refine`, gesampelt aus `parent_box`. Nur über die Summenbedingung mit `refine_fraction` wirksam. Kategorien werden unabhängig von der Box immer über die volle Liste gesampelt. |
| `fill_regions` | `false` | `false`: nur `E_explore` neue Explore-Regionen; freie Slots können leer bleiben (sind keine überlebenden Regionen vorhanden, wird mindestens 1 Explore angelegt, sofern das Limit es erlaubt). `true`: füllt alle verbleibenden Slots bis `max_regions` mit Explore-Regionen auf (Achtung: starker Explorationsbias in späten Runden). |

### `region`

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `l_init` | `0.8` | > 0, endlich; Kantenlänge `L` für Initial- und neue Explore-Regionen. Es muss `l_min ≤ l_init ≤ l_max` gelten. |
| `l_max` | `1.0` | > 0, endlich; Obergrenze für Expand (`L ← min(l_max, 2L)`). |
| `l_min` | `0.08` | > 0, endlich; Unterschreitung `L < l_min` terminiert die Region definitiv (wird nicht von `last_chance` gerettet). |
| `tau_succ` | `1` | ≥ 1; Anzahl aufeinanderfolgender Expand-fähiger Erfolgsrunden, bis `L` verdoppelt wird (danach wird `succ_streak` zurückgesetzt). |
| `tau_fail` | `2` | ≥ 1; ab `fail_streak ≥ tau_fail` wird `L` halbiert (jede weitere Failure-Runde kann erneut halbieren); Voraussetzung für Verwerfen nach genügend `ok`-Trials. |
| `min_trials_to_discard` | `null` | Optional ≥ 1; Default ist die für die Runde aufgelöste `trials_per_shard` (inkl. Auto-/Archiv-p95-Ergebnis). `n_trials_ok` zählt kumuliert über die **Lineage**, nicht nur die aktuelle `region_id`. |
| `last_chance` | `true` | Bei `Failure` mit `n_trials_ok(lineage) < min_trials_to_discard`, `L ≥ l_min` und noch nicht absolvierter Gegenprobe: eine einmalige Refine-Region mit `wide_only=true` (nur `parent_box`-Sampling, `L` unverändert, gleiche `lineage_id`). Keine Gegenprobe bei `TimeoutOnly`/`Neutral` und nie bei `L < l_min`. |
| `hv_success_eps` | `0.0` | ≥ 0 und endlich. `HV_contrib_2d(R) > hv_success_eps` macht eine Runde **Expand-fähig**; ein reiner `pareto_front_delta`-Punkt ohne positiven HV-Beitrag zählt als Erfolg (setzt `fail_streak=0`), erhöht aber `succ_streak` nicht (kein Expand). |
| `anisotropic` | `false` | Optional anisotrope Trust-Box. Bei `true` setzt der Merge nach Expand/Shrink globale Drop-one-R²-Scores aus den kumulierten `ok`-Archivtrials und formt `L_i` je kontinuierlicher Achse. `L` bleibt die Volumenlänge: Expand/Shrink, `l_min`-Abbruch und `last_chance` arbeiten weiter auf dem Skalar. Fehlt das Signal (unter 20 `ok`-Trials oder alle Achsen ähnlich relevant), bleibt die Box isotrop. Default bleibt `false`: in den lokalen Benches half der Schalter Nuisance d=10 bei 50 Trials leicht, bei 100 Trials blieb das HV gleich, und multimodal d=3 wurde schlechter. |

**Geometrie und Stammbaum:** `L` ist die Volumenlänge der axis-aligned Trust-Box. Isotrop gilt `center ± L/2`; bei `region.anisotropic=true` und aktivem Signal gilt `center_i ± L_i/2` mit geometrischem Mittel der `L_i` gleich `L`. Die Box wird weiter auf `[0,1]` und den `birth_footprint` geclippt. Initial- und Explore-Regionen starten isotrop mit `L = l_init` und setzen `parent_box = birth_footprint = trust_box(center, l_init)` (Operator `initial`/`explore`; Explore erhält neue `lineage_id`). Alte `next_regions.json` ohne `L_i` laden isotrop. Refine behält `lineage_id`, setzt `operator=refine`, wählt als `center` den Anker (bestes Delta-Trial der Region nach HV-Beitrag, sonst bester Archiv-Front-/Lineage-Trial) und setzt `parent_box = union(alter parent_box, alte Trust-Box)`, geclippt auf `birth_footprint`. Split folgt der längsten aktuellen Boxkante; Kinder übernehmen die Form und setzen das geometrische Mittel auf das neue `L`. Kategorien bleiben außerhalb der Box (volle Liste). Runde 0 platziert `max_regions` Initial-Zentren per FPS auf LHS-Kandidaten; `run_id` ist pro Runde neu.

**Empfehlung `region.anisotropic`:** Default und unbekannte Flächen bleiben isotrop. `true` ist eine optionale Messung auf Flächen mit vielen irrelevanten Parametern. Auf Nuisance d=10 erkannte das Signal `x0`/`x1` und hob das Median-HV bei 50 Trials von 10.476 auf 10.509; bei 100 Trials blieb es bei 10.611 gegen 10.613. ZDT1 d=10 und d=3 blieben isotrop und unverändert. Multimodal d=3 fiel von 6.476 auf 6.428. Zahlen: [`trials/BENCH.md`](trials/BENCH.md).

**Runden-Ergebnis und Streaks:**

| Outcome | Bedingung | Wirkung |
|---------|-----------|---------|
| `SuccessExpand` | `hv_contrib_round > hv_success_eps` | `succ_streak++`, `fail_streak=0`; bei `succ_streak ≥ tau_succ`: `L ← min(l_max, 2L)`, `succ_streak=0`. |
| `SuccessDeltaOnly` | Kein positiver HV-Beitrag, aber mindestens ein Delta-Punkt der Region | `fail_streak=0`, `succ_streak` unverändert. |
| `Failure` | Kein positiver HV-Beitrag, kein Delta-Punkt, aber mindestens ein `ok`-Trial der Region | `fail_streak++`, `succ_streak=0`; ggf. Shrink/Verwerfen/letzte Gegenprobe. |
| `Neutral` | Kein `ok`-Trial (aber auch kein Timeout) | Streaks unverändert; keine Verwerfung allein durch `Neutral`. |
| `TimeoutOnly` | Kein `ok`-Trial, aber mindestens ein Timeout | `fail_streak++`, `succ_streak=0`; zählt als failure-artig für Verwerfen, löst aber keine `last_chance`-Gegenprobe aus. |

Verwerfen (`should_discard`): `L < l_min` **oder** (`fail_streak ≥ tau_fail` **und** `n_trials_ok(lineage) ≥ min_trials_to_discard` **und** letzte relevante Runde war `Failure`/`TimeoutOnly`). Eine verworfene Region kommt nicht nach `next_regions.json`; ihr Slot kann durch `E_explore` (oder `fill_regions`) neu belegt werden. Überlebende werden nach `score` sortiert; die besten `E_carry` werden zu Refine-Regionen.

### `score`

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `w_hv` | `1.0` | ≥ 0, endlich; Gewicht des normierten überlappungsbereinigten HV-Beitrags dieser Runde. Effektiv 0, wenn `< 5` `ok`-Trials im Archiv oder die HV-Skala degeneriert ist. |
| `w_ucb` | `0.4` | ≥ 0, endlich; Gewicht des normierten UCB-Terms `sqrt(ln N / max(1, n_trials_lineage_ok))` (`N` = globale `ok`-Trials im Archiv, `n_trials` über die Lineage). Timeouts/Fehler/Dedup zählen nicht. |
| `w_cover` | `0.3` | ≥ 0, endlich; Gewicht des normierten Box-Volumens (`uncovered_volume_proxy`, kontinuierliche Dims). |
| `region_overlap_lambda` | `0.3` | In `[0,1]`, endlich; Dämpfung des HV-Beitrags `HV_contrib_2d′ = HV_contrib_2d · (1 − λ · max_overlap_mit_Gruppe)`. Überlappung wird nur zwischen Regionen derselben Operator-Gruppe (Explore vs. Nicht-Explore) berechnet; Explore hat keinen Vorgänger-Box-Overlap. |

Jeder Term wird pro Merge-Runde durch sein Maximum über die Regionen dieser Runde geteilt (alle 0 ⇒ Term 0). `HV_contrib_round` ist der marginale globale 2D-HV-Beitrag der Region in **dieser** Runde (nur `ok`-Trials, gemeinsame HV-Welt wie Abschnitt 6, `T_k`-Region entfernbar); `HV_contrib_prime` ist der überlappungsbereinigte Wert. Der Score dient nur der Auswahl/Bestimmung der überlebenden Refine-Reihenfolge; er schützt eine verworfene Region nicht vor dem Rauswurf. Explore-Regionen zählen für UCB/Cover mit, `w_hv` wirkt für ihre Geometrie nur über den HV-Beitrag. `regions.csv` protokolliert Score, Beiträge, `n_trials_ok`, Runden-/Statuszähler, Streaks und `outcome`.

### `merge`

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `freeze_tr_on_incomplete` | `true` | Bei `incomplete_round=true` (mindestens ein erwarteter Shard fehlt/leer, aber mindestens ein Shard liefert Daten): Regionen/Streaks/Geometrie aus `plan.json` einfrieren, keine Verwerfung/Expand/Shrink und keine neuen Explore-Regionen in `next_regions.json`; nur Archiv/Front/Scores/Stop aktualisieren. `false`: normale §6.5-Regeln trotz incomplete (riskant). Liefert **kein** Shard Daten, bricht der Merge unabhängig davon ab. |

## 9. Stopp (`stop`)

Alle Felder sind optional (`null` = deaktiviert). Nach jedem Merge werden alle passenden Gründe gesammelt; `stop_recommended = !stop_reasons.is_empty()` und landet in `merge_meta.json` sowie stdout.

| Feld | Default | Wirkung / Wechselwirkung |
|------|---------|--------------------------|
| `max_rounds` | `null` | ≥ 1; stoppt, sobald `round_index + 1 ≥ max_rounds` (z. B. `1` = nach Runde 0). Fachlicher Stopp; unabhängig von der GA-Sicherheitskappe `chain_max_rounds`. |
| `max_evals` | `null` | ≥ 1; stoppt, sobald die Anzahl `ok`-Zeilen im kumulierten Archiv `≥ max_evals`. Nicht-`ok`/Dedup/Timeout zählen nicht. |
| `hv_eps` | `null` | ≥ 0, endlich. Relativer HV-Gewinn `(HV_k − HV_{k-1}) / HV_{k-1}`. Aktiv nur bei `n_ok ≥ 5` `ok`-Archivtrials, `scale_ok=true` und `HV_{k-1} > 0`; ohne `hv_patience` stoppt ein Gewinn **<** `hv_eps` sofort (`hv_eps`). Bei `HV_{k-1} ≤ 0` ist der relative Gewinn undefiniert und löst keinen HV-Stopp aus. |
| `hv_patience` | `null` | ≥ 1. Anzahl aufeinanderfolgender Stall-Runden, bis `hv_patience` stoppt. Mit `hv_eps` zählt ein Gewinn `< hv_eps` als Stall; ohne `hv_eps` gilt ein nicht-positiver Gewinn (`≤ 0`) als Stall. Nicht-Stall setzt `hv_stall_rounds` auf 0; der Zähler wird in `archive_meta.json` persistiert. |
| `compute_budget_s` | `null` | > 0 und endlich; stoppt, sobald die Summe der `ok`-Trial-`elapsed_s` im Archiv `≥ Budget` ist (Pareo-gemessene Compute-Zeit, nicht Study-Wanduhr). Warnung mit Objective `elapsed_s` (Korrelation). |
| `wall_budget_s` | `null` | > 0 und endlich; stoppt, sobald die kumulierte Study-Wandzeit `wall_s ≥ Budget` ist. `round_wall_s` misst in GA vom `run_started_at` des Workflow-Runs (inkl. Build, Prepare/Download und Warten auf Runner) bis Merge-Ende, lokal ab `plan-round`-Start; `wall_s` läuft ab Studienstart (`wall_start_unix_s`, inkl. Dispatch-Pausen zwischen Runden) bis zum aktuellen Merge und wird in `archive_meta.json` persistiert. |

`hv_stall_rounds`, `hv_prev`, `wall_s` stehen in `archive_meta.json`, die aktuelle Runde/`scale_delta`/`stop_reasons` in `merge_meta.json`. `hv_eps`/`hv_patience` greifen nie, solange weniger als 5 `ok`-Archivtrials oder eine degenerierte Skala vorliegen.

## 10. CLI- und GitHub-Actions-Inputs

### CLI (`pareo`)

| Subcommand | Optionen (Default) | Wirkung |
|------------|---------------------|---------|
| `validate-space` | `--scenario <pfad>` (Pflicht), `--probe`, `--mock-eval` | Lädt und validiert Szenario; ohne Mock zusätzlich `eval.binary`, Fingerprint und `dataset.rel_path`-Datei, letzteres unter `--data-dir`/cwd/Szenarioverzeichnis. Gibt Warnungen aus, bricht bei Fehlern ab. `--probe` dekodiert den Mittelpunkt (`0.5` je Suchdim) und führt einen Eval-Lauf im Temp-Verzeichnis mit `resolved_trial_timeout_s` (Fallback 30 s) aus. |
| `plan-round` | `--scenario`, `--out-dir out`, `--round-index <k>` (Pflicht), `--seed <u64>`, `--recover-from-archive`, `--from-round <j>`, `--mock-eval` | Schreibt `round-<k>/plan.json`. Runde 0: FPS-Initialregionen plus `bound_lists` für `list`-Parameter. Runde k>0: `next_regions.json` aus Runde k−1; fehlt es, Fallback auf `global/archive.csv` (Recovery) oder Abbruch; prüft Archiv-Identität. `--recover-from-archive` erzwingt Recovery. `--from-round j` verlangt `--round-index j+1`, stellt den gemergten Stand von Runde j wieder her, verschiebt spätere `round-*` nach `rollback-backup-*` und lässt `wall_s` unverändert. `--from-round` und `--recover-from-archive` schließen sich aus. `--seed` überschreibt `scenario_seed`. |
| `run-shard` | `--scenario`, `--out-dir out`, `--round-index <k>`, `--shard-index <i>` (beide Pflicht), `--seed <u64>`, `--mock-eval` | Lädt `plan.json`, prüft Binary/Datensatz (ohne Mock), führt die Shard-Trials bis Budget/Ende aus und schreibt `round-<k>/shard-<i>/trials.csv` + `shard_meta.json`. Bei `i ≥ n_regions`: Noop (Header-only-CSV, `shard_meta.status="noop"`, Exit 0). |
| `merge-round` | `--scenario`, `--out-dir out`, `--round-index <k>` (Pflicht), `--seed <u64>`, `--mock-eval`, `--round-start-unix-s <s>` | Liest `plan.json` und Shard-CSVs, prüft Vor-Archiv/Identität, dedupliziert, aktualisiert `global/` und `round-<k>/`, erzeugt `next_regions.json`, `merge_meta.json` und Stopp-Entscheidung. `--round-start-unix-s` überschreibt den Rundenstart für `round_wall_s` (Workflows: Workflow-Run-Start; sonst `plan.json.started_at_unix_s`). |
| `run-local` | `--scenario`, `--out-dir out`, `--rounds 2`, `--seed <u64>`, `--mock-eval` | Führt Runden sequenziell aus (Plan, alle Shards, Merge) und bricht vorzeitig bei `stop_recommended=true` ab. |
| `run-baseline` | `--scenario`, `--out-dir out`, `--budget <n>` (Pflicht), `--sampler lhs` (`lhs` oder `sobol`), `--seed <u64>`, `--mock-eval` | Globales LHS- oder Sobol-Design mit festem Eval-Budget. Schreibt `trials.csv` und `baseline_meta.json`. Für lokale Benches neben `run-local`. |

`--mock-eval` und die Umgebungsvariable `MOCK_EVAL=1` sind äquivalent; im Mock-Modus werden kein Eval-Prozess und keine Datensatzdatei benötigt. `--seed` überschreibt `scenario_seed` in der jeweiligen Phase; für reproduzierbare manuelle Läufe in allen Phasen gleich setzen.

### GitHub Actions (`pareo-round.yml`)

| Input | Default | Wirkung |
|-------|---------|---------|
| `scenario` | `eval_smoke_ci.json` | Dateiname unter `ci/scenarios/`. |
| `round_index` | `0` | Rundenindex; muss monoton zur Archiv-/State-Folge passen. |
| `prior_workflow_run_id` | `""` | Vorheriger erfolgreicher Merge-Run; lädt `pareo-state-round-<k-1>` als State. |
| `archive_fallback` | `true` | Ohne `prior_workflow_run_id` erlaubt die Suche nach dem neuesten `pareo-archive-<slug>`-Artifact (sonst Abbruch). |
| `sdo_eval_ref` | `eval/standalone` | Ref für `sdo-eval`-Checkout/Toolchain. |
| `sdo_ref` | `main` | Ref für `sdo`-Library. |
| `mtree_ref` | `main` | Ref für `mtree`. |
| `data_ref` | `main` | Ref für `sdo-data`-Checkout. |
| `auto_chain` | `true` | Nach erfolgreichem Merge die Folgerunde per `workflow_dispatch` starten, wenn alle Shards erfolgreich sind, `stop_recommended=false` und `round_index+1 < chain_max_rounds`. |
| `chain_max_rounds` | `50` | ≥ 1; Sicherheitskappe der Kette (erlaubt Runden 0 bis `chain_max_rounds-1`). |
| `shard_timeout_minutes` | `360` | Job-`timeout-minutes` für Shards. Auto-Chain leitet `ceil(eval_timing.shard_job_timeout_s/60)` aus dem Szenario ab (Default `21600` ⇒ 360); manueller Default ebenfalls 360. |

Der Referenz-Workflow patcht das Szenario vor Plan/Shard/Merge: `eval.binary` auf das gebaute Eval-Binary, `eval.args` mit absolutem `--data-dir` und `dataset.data_repo_sha` auf den `sdo-data`-SHA. Die Jobs sind `build-eval-toolchain` ∥ `build-pareo` ∥ `prepare-data` → `plan` → Matrix `shard` → `merge`; Concurrency-Gruppe ist pro Szenario, `cancel-in-progress: false`. Ein Workflow-Run führt genau eine Runde aus; die nächste Runde ist ein neuer Run.

`.github/workflows/pareo-mock.yml` ist nur `workflow_dispatch` (plus Push/PR-Tests mit `MOCK_EVAL=1`, die keinen Eval-/Daten-Checkout brauchen). Inputs: `scenario` (Default `mock_smoke.json`), `round_index` (`0`), `prior_workflow_run_id` (`""`), `archive_fallback` (`true`), `auto_chain` (dort Default **`false`**), `chain_max_rounds` (`50`). Die Shard-Grenze ist fest 360 Minuten.

### Wrapper `scripts/run_until_stop.sh`

`run_until_stop.sh <scenario>` dispatcht `pareo-round.yml` pro Runde, wartet auf den Merge und stoppt bei `stop_recommended=true`; jeder Dispatch setzt `auto_chain=false`, damit der Workflow keine parallele Kette startet. Optionen: `--repo OWNER/REPO` (Default `$PAREO_REPO` oder `5imonk/pareo`), `--ref` (Default aktueller Branch), `--start-round N` (0), `--prior-run-id ID`, `--max-rounds N` (50, ≥1), `--workflow NAME` (`pareo-round.yml`), `--poll-seconds N` (5, ≥1), `--ignore-stop` (bei `stop_recommended=true` weiterlaufen), `--dry-run` (nur geplante Befehle, kein `gh`). Für `pareo-round`-Workflows leitet es `shard_timeout_minutes = ceil(eval_timing.shard_job_timeout_s/60)` aus dem Szenario ab (Fallback 21600 s). Bei fehlgeschlagenem Run, fehlendem State-Artifact oder fehlendem `merge_meta.json` bricht es ab; wird `--max-rounds` ohne Stopp erreicht, endet es mit Exit 2. `scripts/pull_ci.sh <run-id> [round-index]` lädt `pareo-state-round-<k>` nach `out/remote/<run-id>/` und druckt die Merge-Zusammenfassung, falls vorhanden. Der gezogene State enthält den CSV/JSON-Vertrag, keine Seed-Reports. `scripts/ci_stage_artifacts.py` staged Plan-, Shard- und State-Uploads auf genau diese Vertragsdateien.

## 11. Artefakt-Dateien

### Lokaler `out/`-Baum

```text
out/
├── global/
│   ├── archive.csv                 # kumuliertes Archiv, nur status=ok, pro param_hash bester Eintrag
│   ├── pareto_front_latest.csv     # kumulative ε-Pareto-Front, nur ok
│   ├── archive_meta.json           # Identität, letzte Runde, HV-/Stall-/Wall-Zustand
│   └── hv_scale_bounds.json        # nur bei hv_scale=fixed_after_round
└── round-<k>/
    ├── plan.json                   # Regionen, run_id, Startzeit dieser Runde
    ├── trials.csv                  # alle Trials der Runde (inkl. Nicht-ok), je Region
    ├── regions.csv                 # Score/Stammbaum/Outcome je Region
    ├── next_regions.json           # Single Source of Truth für Runde k+1
    ├── merge_meta.json             # HV, Stopp, Warnungen, incomplete/Recovery-Flags
    ├── pareto_front_delta.csv      # Front-Eintritt dieser Runde
    ├── state_snapshot/             # lokaler gemergter Global-Stand für --from-round
    └── shard-<i>/
        ├── trials.csv              # alle Trials dieses Shards
        ├── shard_meta.json         # Status/Sampler/Trial-Plan
        └── trial-<t>/
            ├── <eval.csv>          # source=eval: CSV des Trial-Aufrufs
            └── seed-<s>/<eval.csv> # source=pareo: CSV je Seed-Subprozess
```

`<eval.csv>` ist der Wert von `eval.csv` (Default `summary.csv`). Merge schreibt nach erfolgreichem Einlesen aller vorhandenen Shards `global/*` und `round-<k>/*`; `next_regions.json` wird von `plan-round` der Folgerunde gelesen. Der lokale `out/`-Baum und der Runner behalten die Seed-Reports unter `trial-<t>/`. CI-Artefakte tragen diese Reports nicht: `scripts/ci_stage_artifacts.py` kopiert vor dem Upload nur die Vertragsdateien. Bei `recover-from-archive` werden Regionen aus `global/archive.csv` (FPS auf Archivpunkten, neue Lineage/Explore) neu aufgebaut; `merge_meta.recovered_state=true`, `recovered_from="archive"`; `archive_meta.json` und optional `hv_scale_bounds.json` genügen für die Archiv-Rekonstruktion.

### CSV-Spalten

`trials.csv` (Shard, Runde, Archiv, Front, Delta) hat in dieser Reihenfolge:

`run_id`, `round_index`, `region_id`, `lineage_id`, `shard_index`, `param_hash`, `status`, `<objective[0].name>`, `<objective[1].name>`, `elapsed_s` **oder** `pareo_elapsed_s` (wenn ein Objective `elapsed_s` heißt), `scenario_name`, `space_version`, `dataset_fingerprint`, `pareo_version`, `scenario_seed`, `eval_seeds`, `shard_seed`, `error_reason`, `params_json`, `continuous_json`.

- `status` ∈ `ok`, `timeout`, `eval_error`, `invalid_metric`, `invalid_params`, `dedup_skipped`.
- Nicht-`ok`-Zeilen haben leere Zielspalten; `error_reason` trägt den Grund. `eval_seeds` ist eine Semikolon-Liste (bei v2 auch bei Fehlern/Timeouts; Legacy leer).
- `params_json` ist die Map aller aufgelösten Parameterwerte, `continuous_json` der Vektor der normierten kontinuierlichen Such-Dims.
- `global/archive.csv` und die Front-CSVs enthalten nur `ok`-Zeilen; Shard- und `round-<k>/trials.csv` enthalten auch Nicht-`ok`-Zeilen. `pareto_front_latest.csv` ist die kumulative ε-Front; `pareto_front_delta.csv` die Eintritte/verdrängenden Punkte der Runde.

`regions.csv`:

`region_id`, `lineage_id`, `operator`, `L`, `score`, `hv_contrib_round`, `hv_contrib_prime`, `n_trials_ok`, `n_ok_round`, `n_timeout_round`, `n_invalid`, `n_dedup_skipped`, `uncovered_volume_proxy`, `succ_streak`, `fail_streak`, `outcome`, `bound_lists`.

`operator` ∈ `initial`, `refine`, `explore`, `split`; `outcome` ∈ `SuccessExpand`, `SuccessDeltaOnly`, `Failure`, `Neutral`, `TimeoutOnly`. `n_trials_ok` ist lineage-kumuliert; die Runden-Zähler zählen nur Runde `k`. `bound_lists` ist leer ohne Listenbindung, sonst `param=v1|v2;…`.

### JSON-Dateien

| Datei | Inhalt (wichtigste Felder) |
|-------|----------------------------|
| `plan.json` / `next_regions.json` | `round_index`, `run_id` (in `plan.json` neue UUID; in `next_regions.json` leer), `n_regions`, `regions[]` mit `region_id`, `lineage_id`, `parent_region_id`, `birth_round`, `operator`, `center`, `L`, optional `L_i`, `parent_box` (`lo`/`hi`), `birth_footprint` (`lo`/`hi`), `succ_streak`, `fail_streak`, `last_chance`, `wide_only`, optional `bound_lists`; `recovered_state`, `started_at_unix_s`, optional `axis_scores`. `next_regions.json` ist die einzige Quelle für die Folgerunde. |
| `merge_meta.json` | `round_index`, `stop_recommended`, `stop_reasons[]`, `same_round_hash_collisions`, `incomplete_round`, `missing_shards[]`, `recovered_state`, `recovered_from` (`state`/`archive`), `hv`, `hv_prev`, `pareto_epsilon`, `epsilon_auto_active`, `epsilon_auto_std`, `scale_delta`, `round_wall_s`, `hv_stall_rounds`, `hv_bounds_exceeded`, `timeout_fraction`, `n_ok`, `warnings[]`, `anisotropic_active`, optional `axis_scores`. |
| `archive_meta.json` | `space_version`, `dataset_fingerprint`, `last_round_index`, `scenario_slug`, `eval_identity`, `hv_prev`, `hv_stall_rounds`, `wall_s`, `wall_start_unix_s`, `hv_bounds_min`, `hv_bounds_max`. Grundlage für Stopp-Zähler, Archiv-Identitätsprüfung und Recovery. |
| `shard_meta.json` | `shard_index`, `status` (`ok`/`noop`), `reason` (bei Noop `index>=n_regions`), `sampler` (effektiv), `sampler_requested`, `trials_per_shard_planned`. |
| `hv_scale_bounds.json` | `min`, `max`, `round`; nur bei `fixed_after_round` geschrieben, im Archiv-Artefakt mitgeführt; fehlt die Sidecar nach Archiv-Fallback, rekonstruiert der Merge sie aus `archive_meta.json`. |

### GitHub-Actions-Artefakte

| Artefakt | Inhalt | Retention im Referenz-Workflow |
|----------|--------|-------------------------------|
| `pareo-plan-<k>` | `round-<k>/plan.json`; bei `k>0` zusätzlich `global/` (`archive.csv`, `archive_meta.json`, optional `pareto_front_latest.csv` und `hv_scale_bounds.json`) | 14 Tage |
| `trials-round-<k>-shard-<i>` | nur `trials.csv` und `shard_meta.json` | 14 Tage |
| `pareo-state-round-<k>` | `global/` plus Runden-CSVs/JSONs (`plan.json`, `trials.csv`, `regions.csv`, `next_regions.json`, `merge_meta.json`, `pareto_front_delta.csv`) und je Shard nur `trials.csv`/`shard_meta.json`; keine `trial-*`-Bäume | 30 Tage |
| `pareo-archive-<scenario_slug>` | `archive.csv`, `archive_meta.json`, optional `hv_scale_bounds.json` | 90 Tage |
| `pareo-<sha>` | gebautes `pareo`-Binary | 14 Tage |
| `pareo-data-<data_sha>` | nur benötigte Cut-Dateien für `external/…` | 14 Tage |
| `eval-toolchain-<cache_key>` | gecachte Toolchain (`dist/`) | 14 Tage |

Ein Merge aktualisiert `pareo-state-round-<k>` und `pareo-archive-<slug>`; die Archivsuche für `archive_fallback` findet das neueste nicht abgelaufene Archiv-Artifact desselben Workflows/Branches.
