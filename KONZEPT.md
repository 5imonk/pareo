# Konzept: Regions-basierte Pareto-Hyperparametersuche

**Working Name:** `pareo`  
**Ort:** eigenständiges Rust-Repo neben `sdo` und `sdo-eval` (wie `mtree`)  
**Status:** v1 lauffähig. Dashboard in `sdo-eval` unter `#pareo`. v1.1: `scripts/run_until_stop.sh` dispatcht Folgerunden bis `stop_recommended=true` (G23); Shard-Sampler `lhs|sobol|nsga2|smsemoa|auto` (G19), optionales `pareto.epsilon_auto` (G17). G26 ist geschlossen: beliebige Evals, Vertrag nur zwei Zielspalten in der Eval-CSV, keine Eval-Arg-Polizei. **v2-Entscheidung A in Pareo und im Dashboard-Writer umgesetzt** (Seed-Hoheit bei Pareo, ein Eval-Subprozess pro Seed, Aggregation in Pareo; §16, §16.8). In `sdo-eval` sind Writer, Trial-Meta-Flags in `eval.args`, Token-Dispatch und `#pareo-report` vorhanden. Restlücke dort: ein CI-Pull ohne lokales `run.json` öffnet keinen Eval-Lauf; Seed-Reports bleiben außerhalb der schlanken Artefakte. Auto-Chain in GitHub Actions ist umgesetzt (§16.9): ein `workflow_dispatch` startet die Studie, der Merge dispatcht die Folgerunde bis `stop_recommended=true`. Weiterhin ein Workflow-Run pro Runde mit paralleler Shard-Matrix. G4 (`bound_lists`), `split` und G13 (`plan-round --from-round`) sind umgesetzt (§16.10).

---

Operator-Referenz für jedes Szenariofeld mit Default, Wirkung und Wechselwirkungen sowie CLI-/GA-Inputs und Artefakte: [`PARAMETER.md`](PARAMETER.md).

## 0. Prinzipien

1. **Zwei Ziele (v1):** Genau zwei KPIs, Namen und `min`/`max` kommen von außen (CLI, Szenario, Dashboard). Der Rust-Kern kennt **keine** domänenspezifischen Metriken (weder `target_sampling_rate` noch `h_ami`).
2. **KPI-Werte aus der Eval-Ausgabe:** Beide Ziele sind Spalten der im Szenario deklarierten Eval-CSV; das Eval darf ein beliebiges Binary sein und intern arbeiten wie es will (Suche, Seeds, Aggregation sind Anwenderverantwortung). Vorerst **nur CSV**, kein `derived: param:…` im Core. Default für `sdostream-clust-eval` im Ein-Schuss: `summary.csv`.
3. **Suchraum generisch:** Jeder Eval-Parameter ist `fixed` oder `search`. Modi: linear, log-kontinuierlich, **log-diskret (Standard-Basis log₂)**, Listen, Kategorien.
4. **Regionen, nicht nur Kugeln:** Überlappende **Trust Regions** (axis-aligned Hyperboxes) im normalisierten Suchraum; Anzahl Regionen pro Runde variabel, gedeckelt durch `max_regions`.
5. **Kumulative Pareto-Front:** Globales Archiv über alle Runden; zusätzlich Round-Delta. Parameter-Hash-Dedup; bei Kollision im Archiv gewinnt der **bessere KPI-Vektor** (Laumanns-ε-Dominanz §7.1; bei Inkomparabilität oder gegenseitiger ε-Dominanz Tie-Breaking, §7).
6. **Subprozess-Eval:** Beliebiges Eval-CLI (Beispiel/Default `sdostream-clust-eval`) als Blackbox; `pareo` orchestriert Regionen, Merge und Stopp. Tests ohne SDOstream über `MockEvalBackend`.
7. **Eval-Budget:** Jeder Trial ist ein voller Subprozess-Lauf (eine Parametrisierung, Seeds typischerweise **im** Eval via `--n-repeats`). `trials_per_shard`, Timeouts und Shard-Wandzeit werden **vom Anwender** an die erwartete Trial-Dauer angepasst (§5.4: ~1 s vs. 60 s+). Algorithmus-Entscheidungen laufen **pro Runde** (nicht pro einzelnem Trial wie im klassischen TuRBO mit vielen BO-Steps).
8. **Infrastruktur-First (v1):** Zielplattform ist **ephemeres CI** wie **GitHub Actions** heute: Matrix-Jobs = Shards, **Artifacts** = einziger zustandsführender Bus zwischen Runs, **kein** dauerhafter Study-Storage-/Head-Worker-Cluster, **kein** Python-Driver-Prozess auf den Workern. Algorithmus und Dateiformate sind so gewählt, dass sie unter diesen Grenzen **ohne Secrets** lauffähig bleiben (§10.0, §14.8). Lokales `out/` spiegelt dieselbe Semantik für Entwicklung.

---

## 1. Ziel

Ein Tool, das ein Eval-CLI als **Blackbox-Subprozess** aufruft und eine **mehrstufige, regionsbasierte Pareto-Suche** fährt — orchestriert über **Runden**, die auf **CI-Infrastruktur** (primär GitHub Actions Modell B) abbildbar sind.

Ergebnis: eine **Pareto-Front** nicht-dominierter Punkte in zwei KPIs — keine Skalarisierung zu einem Rang (Ausgabe-Front); Archiv-Tie-Breaks nutzen bei Hash-Kollision eine **lexikographische** Präferenz über die Zielreihenfolge im Szenario (§5.1, §7, G22).

**Beispiel (nur Doku/CI):** `h_ami` maximieren und `elapsed_s` minimieren. Produktiv sind die KPI-Namen beliebig, solange die Eval-CSV sie liefert. `elapsed_s` ist nur Subprozess-Walltime und Timeout-Begrifflichkeit (§5.4) — kein empfohlenes Pareto-Ziel auf CI-Runnern; die Wahl zweier sinnvoller KPIs liegt allein beim Anwender.

---

## 2. Ausgangslage

Das Eval-CLI (`sdostream-clust-eval` in `sdo-eval`) hat u. a.:

- Hyperparameter-Suche mit **einem** Skalar (`--metric`, TPE/DE/Grid/Random)
- `search_detail.csv` / `summary.csv` mit Metriken und `elapsed_s`
- Wiederholungen (`--n-repeats`) und Aggregatoren (`--repeat-agg`, …)
- Dashboard: `spec-row` mit `fixed` / `range` / `list`, Remote-Szenarien unter `ci/scenarios/`, copy-paste `gh workflow run …`

Es fehlt:

- Pareto über **zwei** KPIs ohne Skalarisierung
- Verwaltung adaptiver **Regionen** über mehrere Runden
- Parallelisierung als **GitHub-Actions-Shards** (Modell B)
- Bewusst **kein** Always-on-Optuna-Storage / Ray-Head: Zustand = **Dateien + CI-Artifacts** (§10.0)

---

## 3. Kernidee

Der Suchraum wird in **Trust Regions** (Zentrum + axis-aligned Box) zerlegt. Regionen **dürfen überlappen**. Jede Region wird von einem **Shard** (GA-Job oder lokaler Prozess) bearbeitet.

**Eval-Jurisdiction:** Jeder **neue** Blackbox-Aufruf muss im Shard in **seiner Region** enden (Sample oder Projektion in die Box).

**Proposal-Inspiration (optional):** Lokale Operatoren dürfen Eltern aus der **globalen** Pareto-Front / dem Archiv nutzen; die Proposal-Pipeline **projiziert** anschließend in die Region (analog TuRBO: Historie kann außerhalb der aktuellen Box liegen, neue Kandidaten starten in der Trust Region).

**Ablauf pro Runde `k`:**

1. **Plan:** Regionenliste (Runde 0: FPS/LHS auf gültigen Punkten; Runde `k>0`: Ausgabe des Merge-Jobs `next_regions.json`, optional manuell überschreibbar).
2. **Shards:** Je Region `n` Trials (`trials_per_shard`), Subprozess-Eval, Ausgabe `trials.csv`.
3. **Merge:** Konkatenieren, Hash-Dedup (Laumanns-ε / Tie-Break §7, auch Same-Round), kumulative Front, Region-Scores, Stammbaum aktualisieren, `next_regions.json` schreiben.
4. **Nächste Runde:** Nach erfolgreichem Merge dispatcht `pareo-round.yml` bei `auto_chain=true` (Default) selbst die Folgerunde, bis `stop_recommended=true` oder `chain_max_rounds`. Einzelrunde: `-f auto_chain=false`. Manuelles Fortsetzen und `scripts/run_until_stop.sh` bleiben Fallback.

---

## 4. Suchraum & Parameter

### 4.1 Rollen

| Rolle | Bedeutung |
|--------|-----------|
| `fixed` | Konstant für alle Trials (nicht in der Region-Geometrie-Dimension) |
| `search` | Teil des normalisierten Suchvektors für Regionen, Sampling, Hash |

Abhängigkeiten zwischen Parametern (wie `fieldActive` in `sdo-eval/viz/js/params.js`) werden in einem **Validator** abgebildet: `invalid_params` → kein Eval.

### 4.2 Such-Spezifikation (`SearchSpec`)

Anlehnung an Dashboard `spec-row` (`fixed` / `range` / `list`):

| Modus | Beschreibung |
|--------|----------------|
| `fixed` | Ein Wert |
| `range` | `lo:hi`, linear, optional `step` |
| `log_range` | Kontinuierlich uniform im **Log-Domain** (siehe Log-Basis unten) |
| `log_int` | Ganzzahlen in `[lo, hi]`; alle Werte erreichbar, uniform über eine approximativ logarithmische Skala |
| `list` | Explizite Werte oder Kategorien (kommagetrennt) |
| `log_list` | Aus `lo`, `hi`, `count` eine geometrische Folge erzeugen (diskret, log-spaced) |

Ein Trial = ein vollständiger Eval-Aufruf mit aufgelöstem Parameter-Vektor (Dataset/Cut wie im Szenario).

### 4.3 Log-Basis: log₂ vs. log₁₀

Für **log-kontinuierlich** und **log-diskret** (`log_int`, `log_list`, `log_range`) gilt:

| Aspekt | Entscheidung |
|--------|----------------|
| **Standard** | **log₂** — Exponenten sind „Verdopplungen/Halbierungen“, gut für Grenzen wie Potenzen von 2 (Fenster, Batch, Nachbarschaft). |
| **Optional** | Pro Parameter `log_base: 2 \| 10` im Szenario; Default **2**. |
| **Unterschied** | Nur die Abbildung zwischen gespeichertem Wert und uniformem \([0,1]\)-Anteil: `log2` zählt in Oktaven, `log10` in Dekaden. Für gleiches `lo`/`hi` liegt bei `log10` die Dichte auf kleinen Werten **stärker** als bei `log2`. |
| **Continuous vs. discrete** | `log_range`: kontinuierlich im Log-Raum. `log_int`: alle ganzen Zahlen in `[lo, hi]` bleiben zulässig; `[0,1]` wird logarithmisch abgebildet und auf die nächste ganze Zahl gerundet (auf `[ceil(lo), floor(hi)]` geclamped). `log_list`: genau `count` logarithmisch verteilte Werte zwischen `lo` und `hi`; `[0,1]` snappt auf den nächsten dieser Gitterpunkte. Werte außerhalb der deklarierten Menge → **reject** (`invalid_params`), danach Resample (§6.2). |
| **Erreichbarkeit** | Jeder deklarierte Suchraum ist vollständig erreichbar: `range` mit `step` trifft jeden Rasterpunkt `lo + k*step ≤ hi`, `log_int` jede ganze Zahl in `[lo, hi]`, `list` genau die deklarierten Werte und `log_list` genau die per `count` erzeugte Folge. `validate-space` warnt bei kollabierten oder unerwartet ausgedünnten Gittern. |

**Beispiel `log_int` mit Basis 2:** `lo=32`, `hi=512` → alle ganzen Zahlen 32…512 sind zulässig; die Abbildung von `[0,1]` ist logarithmisch, also werden kleine Werte dichter gesampelt als bei linearer Skala. Für `lo=250`, `hi=600` sind u. a. `251`, `300` und `500` erreichbar; die Basis skaliert die Log-Abbildung, schließt aber keine Zwischenwerte aus.

Intern: nur **`search`**-Parameter fließen in Region-Geometrie ein (siehe G4 unten). Kontinuierliche Anteile auf \([0,1]\); Listen/Kategorien als Index-Anteil \([0,1]\).

### 4.4 Suchraum-Version & `param_hash`

`space_version` fließt in Parameter-Hash und Szenario ein, damit Range-Änderungen alte Hashes nicht still brechen.

**Entscheidung:** `param_hash` = SHA-256 über

```text
space_version
dataset_fingerprint
kanonische fixed-Params
kanonische search-Params
eval_identity   # n_repeats, Cut/Datei, weitere ergebnisrelevante Eval-Args aus dem Szenario
```

`search` allein reicht nicht: ein geändertes `fixed` oder `--n-repeats` ist ein anderer Trial. Floats nach Snap/Projektion kanonisch serialisieren. `eval_identity` kommt aus dem Szenario, nicht aus der vollen argv-Zeile. Wechsel bei bestehendem Archiv → `validate-space` / Merge **Abbruch**, analog Fingerprint (§14.5).

### 4.5 Region-Geometrie vs. Kategorien (G4)

| Entscheidung | Semantik |
|--------------|----------|
| **Trust-Box** | Gilt nur für **kontinuierliche** `search`-Parameter (`range`, `log_range`, `log_int`, `log_list`). |
| **Listen / Kategorien** | `list` bleibt außerhalb der Box. Ab v2 trägt die Region `bound_lists`: Map `param → erlaubte Werte`. Fehlt das Feld oder ist es leer, gilt die volle deklarierte Liste (v1-kompatibel). Der Shard zieht gebundene Listen nur aus dieser Teilmenge. `log_list` bleibt kontinuierliche Geometrie. |
| **FPS / Abstände** | Nur auf dem Teilvektor der kontinuierlichen `search`-Dims; Default-Metrik: gewichtete L2 (Gewichte Default 1). |
| **`uncovered_volume_proxy`** | Volumen der Box in kontinuierlichen Dims (Produkt der Kantenlängen nach Clip); Kategorien tragen **nicht** ins Volumen ein. |
| **Runde 0 / Explore** | Listenwerte werden über die neuen Regionen verteilt: bei genug Regionen ein Wert je Region (Round-Robin), sonst zusammenhängende Teilmengen, damit jede Kategorie vorkommt. |
| **Refine** | Übernimmt die Bindung des Parents, außer `split` teilt sie. |
| **Hash / Validator** | `param_hash` und der Validator sehen weiter den konkreten Listenwert. `space_version` bleibt, weil der deklarierte Suchraum gleich bleibt. |

Alte `next_regions.json` ohne `bound_lists` bleiben ladbar. Das Dashboard erzeugt das Feld nicht; Pareo schreibt den Regionsstate.

---

## 5. Ziele & Aggregator

### 5.1 Ziele (Manifest)

```yaml
objectives:
  - name: h_ami      # Spaltenname in Eval-CSV
    sense: max
  - name: elapsed_s
    sense: min

# Identität für GA-Artefakte (G12); Default: Dateiname ohne .json
scenario_slug: my_cluster

pareto:
  epsilon: [0.0, 0.0]   # Roh-Einheiten pro Ziel, §7.1 (G17); Fallback bei epsilon_auto
  epsilon_auto:          # optional v1.1 (G17): ε aus Archiv-Std der ok-Trials
    factor: 0.25
    min_trials: 5
    max: [0.002, 0.5]    # optionaler Cap pro Ziel in Roh-Einheiten
  hv_scale: running      # running | fixed_after_round (G21); Produktion oft fixed_after_round: 0
  hv_scale_fixed_after_round: 0   # nur wenn hv_scale=fixed_after_round
```

Beide Werte stammen aus derselben aggregierten Trial-Zeile (nach Seed-Aggregation). Das Eval-Flag `--metric` (Skalar-Suche) ist **orthogonal** — Pareo liest explizit zwei Spalten.

**Reihenfolge `objectives`:** Die Liste ist **semantisch**: `objectives[0]` ist das **primäre** Ziel für Archiv-Tie-Break bei inkomparablen Punkten (G11, G22) und sollte im Dashboard als solches beschriftet werden — das ersetzt **keine** Pareto-Front, sondern deterministisches Dedup/Re-Run-Verhalten.

### 5.2 Seed-Aggregation (vor Pareto)

Palette wie `sdo-eval` (`repeat_agg` + `repeat_agg_param`), konfigurierbar im Szenario. **Entscheidung:** wann immer **Pareo** aggregiert, ist die Palette **sense-aware**. `sdo-eval` bestraft intern in Richtung „höher ist besser“; Pareo darf dieselbe Formel nicht blind auf `sense: min` legen.

Pro **Ziel-Spalte** werden alle Seeds eines Trials auf einen Wert reduziert. Jede Spalte darf einen eigenen Aggregator tragen (z. B. `h_ami` mit `penalized-median`, `elapsed_s` mit `mean`).

**Sense-Flip (nur `source=pareo`):** Für `sense: min` intern \(x' = -x\), Aggregator auf \(x'\) anwenden, Ergebnis zurückdrehen. Wirkung in Roh-Einheiten:

| Aggregator | `sense: max` | `sense: min` |
|------------|--------------|--------------|
| `penalized-median` | Median minus λ·Abstand zum schlechtesten (niedrigsten) Seed | Median plus λ·Abstand zum schlechtesten (höchsten) Seed |
| `mean-std` | Mean minus λ·Std | Mean plus λ·Std |
| `cvar` | Mittel der niedrigsten α-Anteil | Mittel der höchsten α-Anteil |
| `lower-bound` | Mean minus t·SEM | Mean plus t·SEM |
| `median`, `mean` | unverändert | unverändert |
| `best` | Maximum der Seeds | Minimum der Seeds |
| `worst` | Minimum der Seeds | Maximum der Seeds |
| `min`, `max` | wörtlich min/max der Rohwerte | wörtlich min/max der Rohwerte |

**Wer aggregiert Seeds (G6):** Genau **eine** Stelle ist verantwortlich — entweder Eval oder Pareo, nicht beides mit Wirkung:

| `repeat_aggregation.source` | Bedeutung |
|-----------------------------|-----------|
| `eval` (Default wenn Eval `--repeat-agg` setzt) | Eval liefert eine Zeile pro Trial; Pareo-Aggregator = `identity` (nur prüfen, dass eine Zeile da ist). Pareo **vertraut** der Eval-Aggregation und dreht nichts nach. |
| `pareo` | Eval liefert pro Seed eine Zeile (oder Roh-Spalten); Pareo wendet `repeat_agg` / `repeat_agg_param` **sense-aware** an. |

`validate-space`: **Warnung**, wenn `source=eval` und mindestens ein Objective `sense: min` hat — die Eval-Richtung liegt außerhalb von Pareo (aktuelles `sdo-eval`: Qualitäts-Spalten higher-is-better, `elapsed_s` typisch Mittelwert). Produktion mit gemischten Senses: Eval-Spalten prüfen oder `per_seed` + `source=pareo`. Das `sdo-eval`-Dashboard schreibt diesen v2-Pfad bereits.

**Szenario-Feld `eval.repeat_rows` (empfohlen):** `per_seed` | `aggregated` — deklariert, ob das Eval-CSV pro Seed eine Zeile liefert oder bereits eine aggregierte Zeile pro Trial. Im v2-Modus `source=pareo` bedeutet `per_seed`: jeder Seed-Subprozess liefert genau eine Zeile (§16.3). `validate-space` prüft dies statt allein auf CSV-Shape zu schließen. Fehlende Angabe im Legacy-Pfad → `validate-space`-Warnung, Fallback auf Heuristik (Zeilen pro Trial zählen); bei `source=pareo` ist `per_seed` Pflicht.

**Dashboard-Stand:** Der Writer in `sdo-eval` schreibt v2: `--seed {seed}`, `--n-repeats 1`, `repeat_rows=per_seed`, `source=pareo`. Die flache One-Shot-CSV einer Seed-Zeile ist bei `--n-repeats 1` die Score-Zeile dieses Seeds. **v2-Entscheidung A (§16):** Pareo übernimmt die Seed-Hoheit — ein Eval-Subprozess pro Seed, `eval.n_repeats` = Anzahl Seeds `K`, sense-aware Aggregation in Pareo (`source=pareo`, `per_objective`). Legacy `source=eval` bleibt für Bestandszenarien. Variante B (ein Prozess mit expliziter Seed-Liste) bleibt optionale spätere Effizienzstufe. Details: §16.

`validate-space` / Szenario-Laden: **Fehler**, wenn Eval bereits aggregiert und Pareo einen anderen Aggregator als `identity` hat. Kein stilles Doppeln.

**Rauschen & ε (G17):** Aggregation (`penalized-median`, `mean-std`, …) adressiert **Seed-Streuung**; `pareto.epsilon` (§7.1) verdichtet die Front gegen **Residual-Rauschen** nach Aggregation (Float, ähnliche KPIs). ε ersetzt keine schlechte Aggregator-Wahl. Wenn `repeat_aggregation.source ≠ identity` und `pareto.epsilon` noch `[0, 0]` → **Warnung** in `validate-space` (Produktion: ε kalibrieren oder strict bewusst). Optional kalibriert `pareto.epsilon_auto` ε pro Merge aus der **Archiv-Varianz** der `ok`-Trials vor der Runde (§7.1); solange `min_trials` nicht erreicht ist, gilt das manuelle `pareto.epsilon`.

### 5.3 Trial-Status

| Status | Pareto |
|--------|--------|
| `ok` | zählt |
| `timeout` | zählt nicht; **zählt nicht als `n_trials` für UCB** (sonst werden Regionen mit vielen Timeouts systematisch als „erforscht“ abgestraft, obwohl keine Information gewonnen wurde) |
| `eval_error`, `invalid_params` | zählt nicht; **zählt nicht als `n_trials` für UCB**. `invalid_params`: Resample bis `max_proposal_resamples` (§6.2) |
| `invalid_metric` | zählt nicht; Eval lief (Exit 0), CSV ist lesbar, aber der deklarierte Metrikvertrag ist verletzt: Zielspalte fehlt, Zeilenanzahl passt nicht zu `eval.repeat_rows`, Wert nicht auswertbar (NaN/Inf/fehlend) oder Aggregation scheitert; **zählt nicht als `n_trials` für UCB**; Grund in `error_reason`. Abgrenzung zu `eval_error`: Prozess-/Datei-/CSV-Syntaxfehler (Exit ≠ 0, CSV fehlt/unlesbar/inkonsistente Spaltenanzahl) sind `eval_error` |
| `dedup_skipped` | zählt nicht; kein Eval (§6.2, G9) |

### 5.4 Eval-Latenz, Trials & Timeouts (G16)

Der Anwender muss **vor dem Szenario** abschätzen, wie lange **ein Pareo-Trial** (feste Parametrisierung; v1.1 ein Subprozess inkl. Seed-Wiederholungen im Eval, v2 `K` Seed-Subprozesse gemäß §16.4) dauert — typisch **~1 s** bis **60 s+**, je nach Parametern und Datenschnitt. Pareo soll für **beide Regime** nutzbar sein; die Defaults (15 Trials, kurze CI-Läufe) sind **nur** Rauchtest, nicht Produktion.

#### Begriffe

| Begriff | Bedeutung |
|---------|-----------|
| **Pareo-Trial** | Eine **Parametrisierung** → ein Eval-Aufruf; KPI nach Seed-Aggregation (§5.2, §14.6). |
| **`elapsed_s` (Trial)** | Von Pareo gemessene Subprozess-Walltime für diesen Trial (inkl. Prozessstart, aber vor Shard-Overhead); dient als Budget- und Timeout-Basis. Steht oft auch als KPI-Spalte `elapsed_s` im Eval-CSV — dann ist die KPI-Nutzung Sache des Anwenders (§0 Beispiel). |
| **`setup_elapsed_s` / `eval_elapsed_s`** | Optional, von Pareo gemessen: Zeit für Setup/Download/Entpacken vs. reiner Eval-Aufruf; empfohlen für G16/G25-Kalibrierung. |
| **Shard-Wandzeit** | Dauer des Jobs `run-shard` (lokal oder GA); muss **alle** geplanten Trials + Dedup-Resamples abdecken. |
| **`runner_class`** | `hosted` (Default, GitHub-hosted inkl. Larger Runners) oder `self_hosted`. Steuert die harte Obergrenze der Shard-Wandzeit. |

Suchraum-Parameter können die Laufzeit stark streuen (z. B. Fenstergröße). Timeouts und Trial-Anzahl immer mit **oberer Erwartung** (`trial_elapsed_upper_s`) oder nach einer **Kalibrierrunde** mit `p95(elapsed_s)` aus dem Archiv planen — nicht mit dem schnellsten Punkt.

#### Drei Timeout-Ebenen (v1)

| Ebene | Konfiguration (Szenario / CLI) | Wirkung |
|-------|-------------------------------|---------|
| **Pro Trial** | `eval_timing.trial_timeout_s` | Subprozess wird beendet → `status=timeout` (§5.3); kein Pareto. Sollte **> typisches Maximum** einer Parametrisierung sein (inkl. `--n-repeats`). |
| **Pro Shard** | `eval_timing.shard_wall_budget_s` + `trials_per_shard` | `run-shard` plant höchstens so viele Trials, dass die **Summe** unter dem Budget bleibt (bei `trials_per_shard_mode=auto`, s.u.). Rest → Job endet regulär mit partiellem `trials.csv` (kein GA-Job-Kill mitten im letzten Eval, wenn Budget eingehalten). |
| **GA-Job** | `eval_timing.shard_job_timeout_s` (Default `21600` = 6 h) → Workflow-`timeout-minutes` (`pareo-round.yml` Input `shard_timeout_minutes`, Default 360) | Verhindert harten Abbruch durch GitHub Actions, wenn Eval sporadisch über `trial_timeout_s` hinausläuft oder Artifact-Downloads Zeit kosten. **Regel:** `shard_job_timeout_s > shard_wall_budget_s + trial_timeout_s + job_overhead_s` (Default `job_overhead_s` im Szenario, z. B. 600). Auto-Chain und `scripts/run_until_stop.sh` leiten `shard_timeout_minutes = ceil(shard_job_timeout_s / 60)` aus dem Szenario ab. |

**Hosted-Kappe (Entscheidung, G16):** GitHub-hosted Jobs enden nach **6 h** ([Actions limits](https://docs.github.com/en/actions/reference/limits)); Larger Runners eingeschlossen. `GITHUB_TOKEN` auf hosted Runnern gilt ebenfalls 6 h. Self-hosted: bis 5 Tage.

| `runner_class` | Harte Regel v1 |
|----------------|----------------|
| `hosted` (Default) | `shard_wall_budget_s + job_overhead_s + trial_timeout_s` **< 6 h** und `shard_job_timeout_s ≤ 6 h`. Richtwert: `shard_wall_budget_s` ≤ **5 h**, Workflow-`timeout-minutes` **330–350** (wie `sdo-eval`: CSV/Artifact vor dem Kill schreiben). |
| `self_hosted` | Slow-Fenster **6–24 h** erlaubt, sofern `shard_job_timeout_s` entsprechend gesetzt ist (bis 5 Tage = GitHub-Actions-Limit); `shard_timeout_minutes` wird aus dem Szenario abgeleitet. Der Referenz-Workflow bleibt bis zur Einrichtung eigener Runner auf `runs-on: ubuntu-latest`; dann `runs-on` und `shard_job_timeout_s` gemeinsam umstellen. |

`validate-space` (v1): **Warnung**, wenn `trials_per_shard × trial_elapsed_upper_s` (oder `× expected_trial_elapsed_s` bei fehlendem Upper) **>** `shard_wall_budget_s`; **Fehler**, wenn `trial_timeout_s` **>** `shard_wall_budget_s` oder `trial_timeout_s` fehlt und weder `trial_elapsed_upper_s` noch Profil gesetzt ist. **Fehler**, wenn `shard_wall_budget_s + job_overhead_s + trial_timeout_s ≥ shard_job_timeout_s`, `shard_job_timeout_s ≤ 0` oder **> 5 Tage**, bei `runner_class=hosted` wenn die Hosted-Kappe (6 h) oder `shard_job_timeout_s > 6 h` gerissen wird.

#### Szenario-Block `eval_timing` (Skizze)

```yaml
eval_timing:
  # Pflicht: grobe Latenzklasse für Presets und Validierung
  profile: fast | slow | custom   # fast ≈ 1s-Trials, slow ≈ 60s+-Trials
  runner_class: hosted | self_hosted   # Default hosted; hosted ⇒ Shard unter 6h-Kappe

  # Schätzwerte pro Trial (nach --n-repeats, ein Subprozess)
  expected_trial_elapsed_s: 1.0    # Planung / auto trials (Median-Erwartung)
  trial_elapsed_upper_s: 3.0       # Worst-Case für Timeouts (P99 oder bewusst hohes Cap)

  trial_timeout_s: 120             # optional; Default: trial_elapsed_upper_s * per_trial_timeout_margin
  per_trial_timeout_margin: 1.25

  shard_wall_budget_s: 14400       # 4h; hosted: ≤ 5h Richtwert, Summe mit Overhead/Timeout < 6h
  job_overhead_s: 600              # Download/Upload, nicht Eval
  shard_job_timeout_s: 21600       # 6h Default; Workflow-timeout-minutes = ceil(s/60); hosted ≤ 6h

  trials_per_shard: 500            # bei mode=fixed
  trials_per_shard_mode: fixed | auto
  auto_trials_safety: 0.85         # Anteil von shard_wall_budget_s für Evals (Rest Dedup/Puffer)

  # Nach mind. 1 Runde mit ok-Trials: optional trials aus Archiv schätzen
  use_archive_p95_after_round: 1   # 0 = nur expected_trial_elapsed_s
```

**`trials_per_shard_mode=auto`:**

```text
t_eff = use_archive_p95_after_round && archiv.p95(elapsed_s) ? archiv.p95 : expected_trial_elapsed_s
trials_per_shard = max(1, floor(auto_trials_safety * shard_wall_budget_s / t_eff))
```

Feste `trials_per_shard` bleiben erlaubt; dann trägt der Anwender die Verantwortung, dass `trials × t_eff ≤ shard_wall_budget_s`.

#### Referenz-Presets (Startwerte, im Szenario überschreibbar)

| Profil | `expected_trial_elapsed_s` | `trial_elapsed_upper_s` | `trial_timeout_s` (Richtwert) | `trials_per_shard` (fixed) | `shard_wall_budget_s` |
|--------|---------------------------|-------------------------|-------------------------------|----------------------------|------------------------|
| **fast** (`hosted`) | 1 | 5 | 30–60 | 500–2000 | 1–5 h |
| **slow** (`hosted`) | 45 | 120 | 150–300 | 20–80 | ≤ 5 h (mehr Runden statt längerer Jobs) |
| **slow** (`self_hosted`) | 45 | 120 | 150–300 | 20–80 | 6–24 h |

Bei **vielen Seeds** (`--n-repeats` groß) in **einem** Trial: `expected_trial_elapsed_s` und `trial_elapsed_upper_s` beziehen sich auf **den ganzen Subprozess**, nicht auf einen einzelnen Seed.

#### Vermeidung typischer Timeout-Fallen

1. **GA-Job zu kurz:** Shard plant 500×1 s, Job endet nach 30 min → fast alles `timeout` oder abgeschnittenes CSV → Timeout-only (§6.5) und leere Regionen. → `shard_wall_budget_s` und Workflow-`timeout-minutes` anheben oder `trials_per_shard` senken.
2. **Pro-Trial-Timeout zu knapp:** Langsame Parametrisierungen sterben, Front verzerrt sich zu „schnellen“ configs. → `trial_elapsed_upper_s` / `trial_timeout_s` erhöhen.
3. **Pro-Trial-Timeout zu groß:** Ein hängender Subprozess frisst den ganzen Shard. → `trial_timeout_s` endlich lassen; `shard_wall_budget` begrenzt Gesamtarbeit.
4. **`elapsed_s` als KPI und `compute_budget_s` als Stopp:** Summen-Stopp korreliert mit einem Ziel — entweder `elapsed_s` nur Metadatum nutzen oder Stopp anderer KPI wählen (§8). `validate-space` warnt, wenn ein Objective `elapsed_s` heißt und `compute_budget_s` gesetzt ist. Timeout und Budget nutzen immer die Pareo-Messung, nicht die KPI-Spalte.

Nach Runde 0: `merge_meta.json` / stdout **Hinweis**, wenn Anteil `timeout` **>** Schwellwert (Szenario `eval_timing.max_timeout_fraction`, Default 0.05) — Hinweis auf §5.4, nicht automatische Parameteränderung (v1).

#### Runden-Takt vs. Latenzprofil (G2, G16, G23)

| Profil | Typische Shard-Füllung | Runden-Rhythmus | Begründung |
|--------|------------------------|-----------------|------------|
| **fast** | großes `trials_per_shard`, `auto` mit hohem Budget | Auto-Chain startet die nächste Runde nach dem Merge; lange Shards ok | Signal pro Runde für §6.5 (Δ-HV, Success) steigt mit Batch-Größe |
| **slow** (`hosted`) | moderates `trials_per_shard`, Shard ≤ 5 h | **öfter** neue Runde; 60 s-Trials über mehr, kürzere Wellen statt über einen 24-h-Job | Hosted-Kappe 6 h; Taktung = Auto-Chain nach dem Merge, ein Run pro Runde (G23, §16.9) |
| **slow** (`self_hosted`) | volles `shard_wall_budget_s` 6–24 h möglich | seltener mergen, wenn der Operator lange Jobs tragen kann | Eine Runde kann viele Stunden Wandzeit sein — Betriebsmodus, kein BO-Step |

Merge-Heuristiken (§6.5) sind an **abgeschlossene GA-Runs** gekoppelt, nicht an Sample-Efficiency pro Eval wie [Ax `run_trials`](https://ax.dev/docs/tutorials/automating/) oder MORBO.

---

## 6. Algorithmen

### 6.1 Regionen platzieren (Runde 0 und Exploration)

| Methode | Nutzen |
|---------|--------|
| **FPS (greedy k-Center)** | Default auf gültigen Punkten in \([0,1]^d\) |
| **LHS-Anker für ersten Punkt** | Reproduzierbarere Abdeckung |
| **Neue Exploration-Regionen** | Zufälliges / FPS-Zentrum, `operator=explore` |

**Geometrie (Entscheidung: TuRBO-Länge):** `L` ist die **Volumenlänge** der Trust-Box in den kontinuierlichen, normierten `search`-Dims. Isotrop ist die Halbachse je Dim `L/2` und die Box `center ± L/2`. Optional (`region.anisotropic`, Default `false`) darf der Merge nach genug Archivsignal per-Achsen-Kanten `L_i` setzen: Box `center_i ± L_i/2` mit geometrischem Mittel der `L_i` gleich `L`. Danach Clip auf `[0,1]` und auf den Geburts-Footprint (§6.5); nach Clip kann das Volumen kleiner werden, `L` bleibt die Steuergröße. Fehlt `L_i` in alten `next_regions.json`, gilt isotrop `L_i = L`. Initial- und Explore-Regionen starten isotrop. Überlappung **erlaubt**. Keine Pflicht zu Kugeln oder disjunkten Voronoi-Zellen.

**FPS / η:** `η ·` Abstand zum nächsten Zentrum (`η ∈ [0.4, 0.7]`) dient nur der **Platzierung der Zentren** (Mindestabstand, Überdeckung). η setzt **nicht** die Kantenlänge.

**`n_regions`:** Pro Runde `n_regions[k] ≤ max_regions` (Cap = parallele GA-Jobs). Welche Regionen in k+1 entstehen, verwerfen oder erkunden, regelt **§6.5** (G2).

**Runde 0:** `operator=initial`, `L = L_init` (Default **0.8**), Box `center ± L/2` wie oben; `parent_box` = dieselbe Box = **Geburts-Footprint** (Snapshot für Wide-Sampling und Clip).

### 6.2 Lokale Suche im Shard

| Phase | Verhalten |
|-------|-----------|
| **v1 Kern** | Sobol/LHS im Sampling-Split unten. Ein lokaler 2D-Filter im Shard ist nur Logging; Front und Archiv entstehen im Merge |
| **Wiederbesuch** | Optional `sampler=smsemoa` (steady-state HV) mit Pop ≤ Split-Budget; ParEGO bleibt zurückgestellt |

**Budget:** Default `trials_per_shard = 15` (CI: 5). Produktiv: **hunderte bis tausende** Trials pro Shard möglich, wenn `eval_timing.profile=fast` (§5.4). `trials_per_shard_mode=auto` nutzt `shard_wall_budget_s` und `expected_trial_elapsed_s` bzw. Archiv-`p95`. Pro Runde und Region gilt **ein** geplantes Batch — kein inneres TuRBO mit GP; bei großem Budget optional SMS-EMOA (§6.2 oben).

**Sampler (G19, v1.1):** `sampler: lhs | sobol | nsga2 | smsemoa | auto` (Default `lhs`), `sampler_threshold` (Default **32**). `auto` nutzt Sobol bis einschließlich Schwellwert und NSGA-II oberhalb (mindestens 4 Trials/Shard); `nsga2` und `smsemoa` fallen unter 4 Trials/Shard mit Warnung auf Sobol zurück. `sobol` ist eine Owen-gescramblete Sobol-Folge (`sobol_burley`, deterministisch aus `shard_seed`), `lhs` bleibt Latin Hypercube. NSGA-II ist ein leichter lokaler 2-Objektiv-Operator pro Split (fast non-dominated sorting, Crowding, SBX/Polynom-Mutation, `μ ≈ budget/2`); nur `ok`-Trials kommen in die Population, Fehler/Dedup verbrauchen Generation-Slots. SMS-EMOA ist der optionale steady-state `(μ+1)`-Operator mit derselben Box und demselben `μ`; nach jedem `ok`-Trial fällt die schlechteste Front, sonst der kleinste 2D-HV-Beitrag (`moo::hv_contribution`). `auto` bleibt bei NSGA-II und schaltet nicht auf SMS-EMOA. Der effektive Sampler wird pro Shard in `shard_meta.json` (`sampler`, `sampler_requested`, `trials_per_shard_planned`) geloggt. Mock-Benchmark bei Mini-Budget (§14.7, `trials/g19_mock.md`): NSGA-II ist dort nicht automatisch besser als Sobol/LHS; `auto` bleibt konservativ.

**Empfehlung (lokale Mock-Benches, [`PARAMETER.md`](PARAMETER.md) §5):** Default und unbekannte Flächen bleiben `lhs` mit `trials_per_shard=15`. Bei billigen Evals ist `50` der nächste Schritt. `smsemoa` ist optional bei kleiner Dimension und 50–100 Trials/Shard. `nsga2`/`auto` nur nach Messung auf kleiner Dimension. Bei vielen irrelevanten Parametern `lhs` oder Shard-`sobol`. Zahlen: [`trials/BENCH.md`](trials/BENCH.md).

**Sampling-Split (G2, eine `region_id` pro Shard):** Anteile `refine_fraction` / `wide_fraction` (Default **0.65 / 0.35**, Summe 1):

| Anteil | Wo sampleln | Wann |
|--------|-------------|------|
| `refine_fraction` | Aktuelle Trust-Box (`center ± L/2` bzw. `center_i ± L_i/2`, §6.1; §4.5 nur kontinuierliche Dims) | Immer wenn Box definiert |
| `wide_fraction` | **`parent_box`** (vor Verengung gespeicherter Fußabdruck der Region) | Region mit `parent_box` strikt größer als aktuelle Box; sonst Anteil fällt auf Trust-Box zurück |

Jeder Trial ist ein voller Eval; die Anteile sind **fest** pro Shard (z. B. 10+5 bei 15 Trials), nicht adaptiv innerhalb der Runde. Kategorien: gebundene Liste der Region, sonst die volle Liste (§4.5).

**RNG (Entscheidung):** Szenario oder CLI setzt `scenario_seed`. Ableitung:

```text
shard_seed = hash(scenario_seed, round_index, lineage_id, shard_index)
trial_seed = hash(shard_seed, trial_index, resample_index)
```

Plan Runde 0: `hash(scenario_seed, 0, "plan")`. Merge ist deterministisch (Tie-Break §7, kein RNG). Der Eval-Seed (`--seed` / `--n-repeats` im Eval-CLI) bleibt **getrennt**; Pareo überschreibt ihn nicht pro Trial, außer das Szenario das vorsieht. Gleicher Seed + Szenario + State ⇒ gleiche Proposals. G20 nutzt eine feste Seed-Liste.

**Dedup (G9, Entscheidung):** Unter Modell B sind Shards parallel; ein Shard sieht die Hashes der Geschwister derselben Runde **nicht**. „Global“ heißt deshalb **laufübergreifend**, nicht shardübergreifend in derselben Runde.

| Ebene | Prüft gegen | Bei Kollision |
|-------|-------------|---------------|
| **Shard vor Eval** | `global/archive.csv` der Vorrunden ∪ Hashes **dieses** Shards in der aktuellen Runde | Resample in der Region; nach Cap → `dedup_skipped`, kein Eval, zählt nicht für UCB und nicht für `max_evals` |

**`invalid_params` (Entscheidung):** Validator-Fail oder Reject-Snap → Resample in derselben Box, `resample_index` steigt. Cap **`max_proposal_resamples`** (Default **32**) gilt für Dedup **und** Invalid zusammen. Cap erreicht → Slot bleibt geplant, Status `invalid_params` oder `dedup_skipped`, **kein** Eval. `trials_per_shard` = geplante Slots; `ok`-Evals können weniger sein. Shard/`regions.csv`: `n_invalid`, `n_dedup_skipped`.
| **Merge** | alle Shard-CSVs der Runde `k` plus Archiv | Same-Round-Doppelte: Keep-Regel wie §7 (Laumanns-ε, sonst Tie-Break). `merge_meta.json`: Zähler `same_round_hash_collisions` |

Doppel-Evals in überlappenden Boxen derselben Runde sind der Preis ohne Study-DB. Overlap bleibt im Score (§6.3), nicht als hartes Sampling-Verbot.

### 6.3 Region-Score & Auswahl

**v1-Score (kein Qualitäts-Skalar über beide KPIs):**

```
score = w_hv · HV_contrib_2d′ + w_ucb · sqrt(ln N / n_trials) + w_cover · uncovered_volume_proxy
```

`HV_contrib_2d′` = `HV_contrib_2d` nach Überlappungsfaktor (unten).

**Entscheidung: Normierung + Defaults.** Die drei Terme haben verschiedene Skalen. Pro Merge-Runde wird jeder Term durch sein Maximum über die Regionen dieser Runde geteilt (alle 0 → normierter Term 0). Danach:

| Gewicht | Default | Rolle |
|---------|---------|--------|
| `w_hv` | **1.0** | Frontbeitrag dieser Runde |
| `w_ucb` | **0.4** | wenig besuchte Lineages |
| `w_cover` | **0.3** | Box-Volumen / uncovered |

Gewichte im Szenario überschreibbar. Fallback unverändert: unter 5 `ok`-Trials oder degenerierte Skala → `w_hv` effektiv 0, Ranking nur mit den normierten UCB- und Cover-Termen. G20 darf die Defaults später verschieben.

#### `HV_contrib_2d` (G3): volles Δ-Hypervolumen pro Region, nur Runde k

**Zeitfenster:** nur **diese Merge-Runde** `k` (nicht kumuliert über alle Runden). In `regions.csv` zusätzlich `hv_contrib_round` loggen; ältere Runden nur Audit, nicht im Score.

**Gemeinsame HV-Welt (wie §8.1, G21):** Ziele nach Sense auf „maximieren“ drehen, Min/Max gemäß `pareto.hv_scale` auf \([0,1]\) skalieren, Referenzpunkt `hv_ref` (Default Nadir − 5 %). Derselbe Referenzpunkt und dieselbe Skalierung für alle Fronten dieser Berechnung.

**Fronten:**

| Symbol | Definition |
|--------|------------|
| `A_{k-1}` | `global/archive.csv` **vor** Anhängen der Trials von Runde `k` (Merge-Snapshot). |
| `T_k` | Alle `status=ok`-Trials aus Runde `k` (alle Shards), mit `region_id`. |
| `F_k` | 2D-Pareto-Front über `A_{k-1} ∪ T_k` (nach Archiv-Dedup-Regel §7). |
| `F_k^{-R}` | Front über `A_{k-1} ∪ { t ∈ T_k \| t.region_id ≠ R }`. |

**Beitrag der Region R:**

```text
HV_contrib_2d(R) = max(0, HV(F_k) − HV(F_k^{-R}))
```

- Trials von R mit `status≠ok` fließen nicht in `T_k` ein.
- **Dedup:** gleiche `param_hash`-Regel wie §7; `region_id` kommt vom **behaltenen** Trial (Laumanns-ε, sonst Tie-Break §7).
- **Keine Doppel-Attribution auf Punkte:** Es zählt nur der **marginal globale** Effekt „Runde ohne R“; zwei Regionen können beide &gt; 0 haben, aber nicht durch denselben `param_hash`.

**Summe über Regionen:** ∑_R `HV_contrib_2d(R)` kann **größer** sein als `HV(F_k) − HV(F_{k-1})` (gemeinsamer Fortschritt wird mehrfach „erklärt“). Deshalb Überlappungsfaktor auf den Score, nicht auf die Roh-Δ-HV-Logs.

#### Überlappung (kontinuierliche Dims, günstig)

Nur wenn `HV_contrib_2d(R) > 0`:

```text
overlap(R, S) = Vol(B_R ∩ B_S) / min(Vol(B_R), Vol(B_S))   # Boxen aus Region-Spec, §4.5 nur kontinuierliche Dims
HV_contrib_2d′(R) = HV_contrib_2d(R) · (1 − λ · max_{S≠R} overlap(R, S))
```

`λ` im Szenario, Default **0.3** (`region_overlap_lambda`). Explore-Regionen ohne Vorgänger-Box: `overlap = 0` mit nicht-explore-Nachbarn.

#### UCB, Exploration, Fallback

- **UCB:** `n_trials` = Anzahl Trials mit `status=ok` **derselben `lineage_id`** (kumuliert über Runden, aus Archiv). `region_id` darf pro Refine wechseln; die Lineage nicht. `timeout`, `eval_error`, `invalid_params`, `dedup_skipped` zählen nicht (§5.3, G8). Term: `sqrt(ln N / max(1, n_trials))` mit globalem `N` = alle `ok`-Trials im Lauf.
- **explore_fraction:** Anteil komplett neuer Regionen (z. B. 0.2–0.3, optional Decay).
- **Fallback:** Weniger als **5** `ok`-Trials im Gesamtarchiv **oder** degenerierte Skalierung → `w_hv` effektiv 0, Ranking nur UCB + `uncovered_volume_proxy`.

### 6.4 Stammbaum (leichtgewichtig)

Jede Region: `region_id`, `lineage_id`, `parent_region_id`, `birth_round`, `operator ∈ {initial, refine, explore, split}`, optional `bound_lists`.

**`lineage_id` (Entscheidung):** bleibt bei `operator=refine` erhalten. `initial`, `explore` und `split` erzeugen eine **neue** Lineage. Split-Kinder erben nicht die Parent-Lineage, damit UCB sie nicht wie eine bereits teure Linie behandelt. `parent_region_id` zeigt auf den Parent. UCB (§6.3), `n_trials_ok(R)` und die Gegenprobe (§6.5) zählen über `lineage_id`, nicht über die aktuelle `region_id`.

### 6.5 Merge → `next_regions.json` (G2, merge-gesteuerte Trust-Regionen)

**Benennung:** v1 ist **merge-gesteuerte Trust-Regionen ohne Surrogat** (regionalisierter Batch-Search mit Box-Adaptation) — **nicht** TuRBO/MORBO im engeren Sinn (kein GP, kein Acquisition pro Trial). TuRBO/MORBO liefern die Metapher für `L`, Success/Failure und Restart.

Anlehnung an TuRBO / MORBO (Expand/Shrink, Restart), aber **ohne GP** und **ohne Success/Failure pro Trial** — nur **pro abgeschlossener Runde** `k`. Merge-Entscheidungen sind damit an die **Shard-Fertigstellung** / **CI-Run-Ende** gekoppelt (§10.0); große `trials_per_shard` (§5.4) verbessern die Signalqualität pro Runde, verlängern aber die Wandzeit bis zum nächsten Merge.

#### Region-State (in `next_regions.json` / Stammbaum)

| Feld | Bedeutung |
|------|-----------|
| `center` | Anker in normierten kontinuierlichen `search`-Dims |
| `L` | TuRBO-Volumenlänge der Trust-Box (`L_init` … `L_max`, §6.1) |
| `L_i` | optional per-Achsen-Kantenlänge; fehlt das Feld, gilt `L_i = L` |
| `parent_box` | Äußere Box für Wide-Sampling (Snapshot) |
| `succ_streak`, `fail_streak` | Aufeinanderfolgende Erfolgs-/Misserfolgs-**Runden** |
| `operator` | `initial` \| `refine` \| `explore` \| `split` |
| `bound_lists` | optionale Map Listenparameter → erlaubte Werte (G4) |
| `region_id` | ID dieser Runde; bei Refine neu |
| `lineage_id` | stabile ID der Linie; bei Refine unverändert (§6.4) |
| `birth_round` | Runde, in der die Lineage entstand (Geburts-Footprint) |

#### Erfolg / Misserfolg (Runde k)

| | Kriterium |
|---|-----------|
| **Success** | `HV_contrib_2d(R) > hv_success_eps` (Default **0**, Produktion: &gt; 0 setzen, G17) **oder** mindestens ein Punkt in `pareto_front_delta` mit Trial `region_id=R` |
| **Expand-fähig** (`L` verdoppeln, `τ_succ`) | **nur** wenn `HV_contrib_2d(R) > hv_success_eps`. Rein **Delta-Punkt** ohne positiven Δ-HV-Beitrag: zählt als Success (`fail_streak = 0`), erhöht **`succ_streak` nicht** — verhindert Rausch-Expand (§14.7) |
| **Failure** | `HV_contrib_2d(R) = 0` **und** mindestens ein `ok`-Trial von R in Runde `k` (Region hat Budget verbraucht ohne messbaren Front-Fortschritt) |
| **Neutral** | Kein `ok`-Trial in k (Shard ausgefallen / nur Dedup) → Streaks **nicht** ändern |
| **Timeout-only** | Mindestens ein `timeout`-Trial von R in k, aber kein `ok`-Trial → `fail_streak += 1` (Region verbraucht Budget ohne KPI-Information; verhinderte Endlos-Exploration durch Timeouts) |

Nach Merge: **Expand-fähig** oder `HV_contrib_2d > hv_success_eps` → `succ_streak += 1`, `fail_streak = 0`; **Success nur Delta-Punkt** → `fail_streak = 0`, `succ_streak` **unverändert**; Failure → `fail_streak += 1`, `succ_streak = 0`; Neutral → Streaks unverändert.

#### Kantenlänge `L` (nach Runde k, vor Planung k+1)

| Bedingung | Aktion |
|-----------|--------|
| `succ_streak ≥ τ_succ` (Default **1**) | `L ← min(L_max, 2L)` — **vergrößern**, nicht weiter fokussieren |
| `fail_streak ≥ τ_fail` (Default **2**) | `L ← L/2` |
| `L < L_min` (Default **0.08**) | Region **terminieren** (verwerfen); Slot in k+1 für `explore` |

Default `L_max = 1.0`, `L_init = 0.8`. Schwellen im Szenario; CI mit `trials_per_shard=5` darf `τ_fail = 1` setzen.

**Trust-Box vs. Ausbreitung:** `L` ist die TuRBO-Volumenlänge (§6.1). Die aktuelle Refine-Box ist isotrop `center ± L/2` bzw. bei aktivem `region.anisotropic` `center_i ± L_i/2` in kontinuierlichen Dims. Expand verdoppelt `L` und skaliert vorhandene `L_i` mit; Shrink halbiert analog. Eine erfolgreiche Region darf `L` bis `L_max` vergrößern (verdiente Expansion). Das ist **kein** Rettungsmechanismus für schlechte Regionen: bei `fail_streak ≥ τ_fail` schrumpft/terminiert die Region statt auszuweichen. Slots werden über `explore` neu vergeben, nicht über Ausbreitung misslungener Boxen.

**Anisotropes Achsensignal:** Ist `region.anisotropic=true`, berechnet der Merge nach Expand/Shrink ein globales Drop-one-lineares R² je kontinuierlicher Achse gegen beide KPIs aus den kumulierten `ok`-Archivtrials. Unter 20 `ok`-Trials oder wenn alle Achsen ähnlich relevant sind (Score ≥ 0.01), bleibt die Box isotrop. Sonst erhalten relevante Achsen Gewicht 1 und die übrigen einen Boden; das geometrische Mittel bleibt `L`, und der Boden steigt so weit, dass keine Kante `l_max` sprengt. Das Signal gilt für die ganze Folgerunde, nicht pro Region. `next_regions.json` trägt `L_i` und `axis_scores`; `merge_meta.json` trägt `anisotropic_active` und die Scores. `regions.csv` behält die Spalte `L` als Volumenlänge.

**Beide** Sampling-Boxen werden auf den Geburts-Footprint geclippt: die `refine`-Box und die `wide`-Box (`parent_box`) dürfen nie außerhalb des Geburts-Footprints der Region (Box bei `birth_round`) liegen. Reallokation außerhalb des Footprints erfolgt nur durch Terminierung der Region und Neubelegung des Slots mit `explore`.

**Expand und Clip:** Mit `L_init = 0.8` ist die Startbox groß; Expand auf `L_max = 1.0` ändert die Sampling-Menge oft wenig, solange der Anker in der Mitte bleibt. Wirksam wird größeres `L` vor allem, wenn der Anker wandert: `center ± L/2` schneidet dann andere Teile des Footprints. Wer Expand früh spüren will, senkt `L_init` im Szenario (z. B. 0.4–0.5).

**Kein** automatisches Halbieren jeder Runde bei „gutem“ HV — Fokus nur über Failure-Streak oder explizites Refine-Geometry (Anker + `L`), Success kann weiten.

#### Verwerfen vs. letzte Gegenprobe

**Entscheidung:** eine Regel für Prosa und Slot-Schritt. Region **kommt nicht** nach k+1, wenn:

- terminiert (`L < L_min` nach Shrink), **oder**
- `fail_streak ≥ τ_fail` **und** `n_trials_ok(R) ≥ min_trials_to_discard` (Default **`trials_per_shard`**, ein volles Shard-Budget) **und** die letzte relevante Runde **Failure oder Timeout-only** war.

**Neutral** (kein `ok`-Trial, Streaks unverändert) verwirft allein **nicht**, auch wenn `fail_streak` schon ≥ `τ_fail` ist.

`n_trials_ok(R)` = `ok`-Trials derselben **`lineage_id`**, kumuliert über Runden.

**Letzte Gegenprobe** (optional, Default **an**): wenn `n_trials_ok(R) < min_trials_to_discard` und Failure in k, **einmal** noch in k+1 mit `wide_fraction = 1.0`, `L` unverändert, `operator=refine`, **gleiche `lineage_id`** — nur `parent_box`, kein engeres Refine. Danach gilt normale Verwerf-Regel.

#### Refine-Geometrie für k+1 (Region überlebt oder Gegenprobe)

1. **Anker:** unter den `pareto_front_delta`-Punkten derselben `region_id` (behaltene Trials dieser Runde) der mit dem **größten Einzel-HV-Beitrag** auf `F_k`; Gleichstand → Tie-Break §7. Kein Delta-Punkt → bester `ok`-Archiv-Trial derselben `lineage_id` auf `F_k` (HVC-Tie-Break: höherer Δ-HV-Round-Beitrag).
2. `center` = Anker (kontinuierliche Dims); Refine-Box = isotrop `center ± L/2` bzw. anisotrop `center_i ± L_i/2` (§6.1), geclippt auf `[0,1]` und den Geburts-Footprint.
3. `parent_box` = bisherige `parent_box` **vereint** mit alter Trust-Box, aber auf maximal den Geburts-Footprint der Region begrenzt (Snap auf die Box von Runde `birth_round`). **Kein Ausbreiten schlechter Regionen:** `parent_box` dient nur als Wide-Sampling-Fußabdruck innerhalb des bekannten Geburtsgebiets; es wird nie über den Geburts-Footprint hinaus ausgedehnt, auch nicht bei Repeated-Failure. Slot-Neubelegung erfolgt stattdessen über verworfene/terminierte Regionen → `explore` (siehe §6.5 Slots).

#### Slots für Runde k+1

```text
E_explore = max(1, floor(explore_fraction · max_regions))   wenn max_regions ≥ 2, sonst 0
E_carry   = max_regions − E_explore
```

1. Alle Regionen von Runde k bewerten (§6.3 `score`).
2. **Terminierte / verworfene** Regionen entfernen — dieselbe Regel wie oben (`L < L_min`, oder `fail_streak ≥ τ_fail` **und** `n_trials_ok ≥ min_trials_to_discard` **und** letzte relevante Runde Failure oder Timeout-only). Freie Slots werden **nicht** automatisch als Refine wiederbesetzt; ein hoher UCB-Score schützt eine verworfene Region **nicht** vor dem Rauswurf.
3. **Carry-Slots `E_carry`:** überlebende, nicht-terminierte Regionen nach `score`. Eine Region mit Success (`SuccessExpand` oder `SuccessDeltaOnly`), die nicht in der Last-Chance ist, darf **splitten**, wenn zwei Carry-Slots frei sind und die Teilung den Suchraum trennt: eine gebundene oder volle `list` mit mindestens zwei Werten, oder zwei verschiedene kontinuierliche Punkte derselben `region_id` und `L/2 ≥ L_min`. Die zwei Kinder belegen zwei Slots, erhalten `operator=split`, neue `region_id`, **neue `lineage_id`**, `parent_region_id` und entweder disjunkte Listen-Teilmengen oder halbierte Boxen entlang der längsten Kante, geclippt auf den Geburts-Footprint. Sonst Refine wie oben: `operator=refine`, gleiche `lineage_id`. `L < L_min` ist dabei **immer** definitiv und wird nicht von `last_chance` überstimmt. Last-Chance splittet nicht.
4. **`E_explore`** neue `operator=explore`-Regionen — Zentrum per FPS auf Archiv bzw. uncovered (kontinuierliche Dims), `L = L_init`, `parent_box` = Startbox §6.1, **neue `lineage_id`**, `birth_round = k+1`, Listenbindung nach §4.5. Es werden unabhängig von der Zahl freier Slots **höchstens `E_explore`** neue Explore-Regionen angelegt.
5. `n_regions[k+1] ≤ max_regions` (Default: **Slots nicht zwingend voll füllen**); freie Slots verbleiben unbesetzt, wenn zu wenige überlebende Regionen vorhanden sind. `fill_regions: true` erzwingt Auffüllen **aller verbleibenden Slots bis `max_regions`** mit `explore`-Regionen (Vorsicht: starker Explorations-Bias in späten Runden). Split zählt gegen `max_regions` und gegen die Carry-Slots.

#### Literatur

TuRBO: Expand bei Success, Shrink/Restart bei Failure ([Eriksson et al., NeurIPS 2019](https://arxiv.org/html/1910.01739v4)). MORBO: Success wenn Kandidaten aus einer TR die **globale HV** verbessern; Zentrum oft max. HVC auf der PF ([Daulton et al.](https://arxiv.org/abs/2109.10964)). Neuere TR-MOBO-Richtungen: **NOSTRA** (Trust Regions bei noisy/sparse MOBO, 2025), **MORBES** (regionalisiert, Entropy statt HV, 2024). Pareo v1: **kein** Surrogat; TuRBO/MORBO nur für **Geometrie** (`L`, Terminierung) und Literatur-Vergleich (§14.7).

**Abweichung MORBO (bewusst):** Success in §6.5 ist **pro Merge-Runde** und lockerer (**Δ-HV′ > 0 oder** Punkt in `pareto_front_delta`), nicht „jeder Batch verbessert globale HV“. Bei großem `trials_per_shard` (§5.4) nähern sich die Kriterien der MORBO-Idee; bei CI-Defaults nicht.

---

## 7. Merge & globale Pareto-Front

1. Alle `round-<k>/shard-<i>/trials.csv` laden.
2. **Kumulatives** `global/archive.csv`: anhängen, pro `param_hash` **bester KPI-Vektor behalten** (Laumanns-ε-Dominanz §7.1). ε-dominiert der neue Vektor den alten **strikt** (und nicht umgekehrt), ersetzt er ihn. Bei **inkomparablen** Punkten oder **gegenseitiger** ε-Dominanz gilt deterministisches Tie-Breaking: erst primäres Ziel (nach `sense`), dann sekundäres Ziel, dann älterer `run_id` / Zeitstempel gewinnt. Ein Re-Lauf darf einen bestehenden `ok`-Eintrag nicht durch einen strikt ε-dominierten Vektor überschreiben.
3. Nur `status=ok` → Zielvektoren; **2D-ND-Sweep** mit `pareto.epsilon` (§7.1). Dieselbe ε-Regel für `HV_contrib_2d` und kumulative Front wie für die Ausgabe-CSVs. Punkte, die einander gegenseitig ε-dominieren, zählen als eine Gruppe: auf der Front bleibt **ein** Repräsentant (gleicher Tie-Break wie oben).
4. Schreiben:
   - `global/pareto_front_latest.csv`
   - `round-<k>/pareto_front_delta.csv` (Eintritt in die kumulative Front, §7.2)
   - `round-<k>/regions.csv` (Scores, Stammbaum-Felder)
   - `round-<k>/next_regions.json` (**Single Source of Truth** für Runde k+1; Erzeugung §6.5)

**Kumulativ — Pro/Con:** Eine Front für Entscheidungen und HV-Stopp; Merge lädt immer Archiv. Round-Delta hält Runden vergleichbar.

### 7.1 ε-Dominanz (G17, v1)

**Entscheidung:** v1 nutzt **additive ε-Dominanz nach Laumanns et al.** (nicht die strengere Relation „besser um mindestens ε auf jedem Ziel“, kein ε-Gitter). ε verdichtet die Front gegen Residual-Rauschen nach der Seed-Aggregation.

Ziele werden für den Vergleich auf „**größer ist besser**“ gedreht (wie §8.1). Sei \(g_i\) der so transformierte Wert und \(\varepsilon_i \geq 0\) aus `pareto.epsilon[i]` in **Roh-Einheiten** der jeweiligen KPI-Spalte (vor Min/Max-Normierung).

**ε-Dominanz (Laumanns, additiv):** Punkt **a** ε-dominiert **b**, wenn für alle \(i\):

\[
g_i(a) + \varepsilon_i \ge g_i(b)
\]

**a** darf also auf einem Ziel um bis zu \(\varepsilon_i\) schlechter sein und **b** trotzdem verdrängen. Bei \(\varepsilon = [0,0]\) fällt die Relation auf die klassische schwache Dominanz zurück; die strikte Pareto-Bedingung (mindestens ein Ziel echt besser) bleibt über den Repräsentanten-Schritt erhalten. Identische \(g\)-Vektoren gelten als gegenseitig ε-dominant.

**Strikt vs. gegenseitig:**

| Lage | Bedeutung | Front / Archiv |
|------|-----------|----------------|
| **a** ε-dominiert **b**, **b** ε-dominiert **a** nicht | strikte ε-Dominanz | **b** fällt weg |
| beide ε-dominieren einander, oder \(g(a)=g(b)\) | ε-äquivalent (Abstand je Ziel \(\le \varepsilon_i\)) | **ein** Repräsentant, Tie-Break §7 |
| keiner ε-dominiert den anderen | inkomparabel | beide dürfen auf der Front bleiben |

**Ausgabe vs. HV:** `pareto_front_latest.csv` und `pareto_front_delta.csv` nutzen \(\varepsilon_i\) in **Roh-KPI-Einheiten**. Hypervolume (§8.1) und Region-Score (§6.3) nutzen dieselbe Relation auf der **normierten** Skala: \(\varepsilon_i' = \varepsilon_i / \max(\Delta_i, \epsilon_{floor})\), wobei \(\Delta_i\) die Archiv-Spannweite von Ziel \(i\) (nach Sense-Flip) und `epsilon_floor` ein Szenario-Default (z. B. `1e-9`) gegen degenerierte Intervalle ist.

| Default v1 | Wert | Nutzen |
|------------|------|--------|
| `pareto.epsilon` | `[0.0, 0.0]` | Exakte 2D-ND (CI, deterministischer Mock) |
| Produktion (Empfehlung) | manuell, z. B. `[0.002, 0.5]` | AMI vs. `elapsed_s` — domänenspezifisch kalibrieren |

**Optional v1.1 (`pareto.epsilon_auto`, G17):** Pro Merge wird aus den endlichen `ok`-Werten des Archivs **vor** der Runde je Ziel die Stichproben-Std \(\sigma_i\) berechnet; aktiv, sobald mindestens `min_trials` (Default **5**, mindestens 2) Werte vorliegen:

\[
\varepsilon_i = \min(\text{factor}\cdot\sigma_i,\ \text{max}_i) \quad (\text{factor Default } 0.25)
\]

`max` ist optional (Cap in Roh-Einheiten); ohne ausreichende Werte bleibt das manuelle `pareto.epsilon` als Fallback. `merge_meta.json` loggt `pareto_epsilon`, `epsilon_auto_active` und `epsilon_auto_std`. `validate-space` prüft `factor > 0`, `min_trials ≥ 2`, `max ≥ 0`.

**Nicht in v1/v2:** ε-Gitter/Box-Archiv; probabilistische / unsichere Pareto-Menge (vgl. NOSTRA, §14.7).

**Tests:** `moo` — zwei Punkte innerhalb ε (gegenseitige ε-Dominanz) → genau einer auf der Front; ein Punkt, der einen anderen strikt ε-dominiert → nur der bessere bleibt; HV(ε) ≤ HV(strict) bei gleicher Menge; \(\varepsilon = 0\) reproduziert die exakte 2D-ND.

### 7.2 `pareto_front_delta` (Entscheidung)

`pareto_front_delta.csv` enthält die Repräsentanten von `F_k`, deren `param_hash` **nicht** schon auf `F_{k-1}` lag, plus Punkte, die einen bisherigen Frontpunkt **strikt ε-verdrängt** haben. Das ist der **Eintritt** in die kumulative Front, nicht der Schnitt „alle Frontpunkte aus Trials dieser Runde“.

Success (§6.5) und Ankerwahl nutzen dieselbe Menge. `region_id` / `lineage_id` kommen vom behaltenen Trial nach Archiv-Dedup.

---

## 8. Stopp-Bedingungen

Konfigurierbare Liste (einzeln testbar in `cargo test`). Merge wertet die Liste nach jeder Runde aus und schreibt `stop_recommended` plus `stop_reasons[]` nach `merge_meta.json` und stdout (§10.2). Bei `auto_chain=true` startet der Merge keine Folgerunde, wenn `stop_recommended=true`. Manuelles Fortsetzen danach nur mit Override.

| ID | Bedingung |
|----|-----------|
| `max_rounds` | |
| `max_evals` | Zeilen in `global/archive` mit `ok` |
| `hv_eps` | Relativer HV-Gewinn unter Schwellwert (§8.1) |
| `hv_patience` | Mehrere Runden unter `hv_eps` |
| `compute_budget_s` | Summe der **Pareo-gemessenen** Trial-`elapsed_s` im Archiv (`ok`). Das ist Compute-Zeit, nicht Study-Wanduhr. (früher `time_budget_s`) |
| `wall_budget_s` | Optional: Study-Wandzeit `wall_s` vom Studienstart bis zum Merge-Abschluss (inkl. Build/Prepare/Download, Warten auf Runner und Dispatch-Pausen zwischen Runden). In GA ist der Studienstart der `run_started_at` von Runde 0, lokal der `plan-round`-Start; `round_wall_s` je Runde misst analog ab dem Run-Start der Runde. Gespeichert in `archive_meta.json` (`wall_s`, `wall_start_unix_s`) |
| `incomplete_round` | **Default v1:** Merge mit Flag `incomplete_round=true` in `round-<k>/merge_meta.json`, wenn erwartete Shards fehlen oder leer sind; `next_regions.json` trotzdem aus vorhandenen Daten (Scores konservativ). Hart abbrechen nur wenn **kein** Shard-Daten liefert. |
| `incomplete_round` TR-Policy (G24) | Default **`merge.freeze_tr_on_incomplete: true`:** bei `incomplete_round=true` **keine** Verwerfung/Termination und **kein** `L`-Shrink/Expand aus Runde k — Geometrie und Streaks der überlebenden Regionen **einfrieren** (Kopie aus Eingabe-State); nur Scores/Archiv aktualisieren. Bei `false`: normale §6.5-Regeln (riskant: fehlende Shards bestrafen andere Regionen). |
| `incomplete_round` Operator (G24) | **Kein** empfohlenes „Replay“ derselben Runde: fehlende/leere Shards haben meist **Ursache** (Job-`timeout-minutes`, `shard_wall_budget_s`, `trial_timeout_s`, OOM, Artifact — §5.4). Merge liefert `missing_shards` + Hinweis auf Timing; nächster Schritt = **Ursache beheben**, dann **k+1** mit eingefrorener oder regulärer TR-Geometrie — nicht dieselbe Runde wiederholen in der Hoffnung auf Vollständigkeit. |

### 8.1 Hypervolume-Stopp (G5, G17, G21, v1-Default)

2D-HV nur über **normalisierte** Ziele (nach Sense: „größer ist besser“), auf der **ε-Pareto-Menge** nach §7.1:

1. Pro Ziel Min/Max für die Normierung (G21):
   - **`pareto.hv_scale: running`** (Default v1, CI): Min/Max aus allen `ok`-Zeilen im Archiv **bis Runde k** (laufend).
   - **`pareto.hv_scale: fixed_after_round`** mit `hv_scale_fixed_after_round: r` ( **Empfehlung Produktion**, oft `r: 0`): Min/Max nach Abschluss von Runde `r` in `merge_meta`/`global` persistieren (`hv_scale_bounds.json` o. Ä.) und für HV-Stopp, `HV_contrib_2d` (§6.3) und relative `hv_eps` **unverändert** weiterverwenden — weniger Sprünge durch neue Extreme in späteren Runden.
2. Linear skalieren; degeneriertes Intervall → Stopp inaktiv. Mindestens **5** `ok`-Trials, sonst HV-Stopp **inaktiv**.
   - **`running`:** Min/Max aus dem Archiv bis k; Werte liegen typisch in \([0,1]\).
   - **`fixed_after_round` (Entscheidung):** Bounds bleiben eingefroren. **Kein Clip** auf \([0,1]\). Neue Bestwerte dürfen \(g' > 1\) und HV erhöhen. Punkte mit \(g' <\) `hv_ref` tragen 0 zum HV bei, bleiben aber auf der Roh-Front. `merge_meta.json`: Warnung `hv_bounds_exceeded`, wenn die aktuelle Front die eingefrorenen Bounds verlässt.
3. ε auf normierte Skala (§7.1); ND-Sweep → Menge für HV.
4. **Referenzpunkt** für HV: `ref_i = -0.05` (5 % unter dem normalisierten Nadir) — oder im Szenario `hv_ref: [r0, r1]` überschreiben.
5. `hv_eps`: relativer Zuwachs \((HV_k - HV_{k-1}) / HV_{k-1}\) der kumulativen Front; unter Schwellwert zählt die Runde als Stall für `hv_patience`.
   - Ohne `hv_patience` stoppt ein Unterschreiter sofort (`hv_eps`).
   - Mit `hv_patience` wird erst nach `hv_patience` aufeinanderfolgenden Stall-Runden gestoppt (Grund `hv_patience`); ein Erreichen/Überschreiten des Schwellwerts setzt den Stall-Zähler auf 0.
   - Ist nur `hv_patience` gesetzt (ohne `hv_eps`), gilt als Stall ein nicht-positiver HV-Zuwachs.
   - `hv_stall_rounds` wird in `archive_meta.json` persistiert und in `merge_meta.json` als `hv_stall_rounds` sichtbar gemacht.

Zu großes `pareto.epsilon` kann `hv_eps` früh auslösen — dann `hv_patience` / ε gemeinsam tunen. Feintuning der Schwellen → Implementierung/CI; Semantik hier fixiert.

**Nicht-stationäre Skalierung (G21):** Bei `hv_scale: running` können relativer `hv_eps` und `HV_contrib_2d` Fortschritt mit **Skalenverschiebung** verwechseln. Interpretation: Stopp und Region-Score messen **interne** Konsistenz des Laufs, nicht absolute Domänen-Qualität ohne Hold-out-Referenz. `merge_meta.json`: Feld `scale_delta` (max. relative Änderung der gespeicherten Bounds ggü. k−1) + **Warnung** über Schwellwert (Implementierung).

**Gemeinsame HV-Welt (§6.3):** Region-Score nutzt dieselbe `hv_scale`-Policy wie §8.1 (nicht separate Skala).

---

## 9. Architektur (Rust)

```
pareo/
├── Cargo.toml
├── KONZEPT.md
├── AGENTS.md
├── src/
│   ├── main.rs           # CLI: plan-round, run-shard, merge-round, validate-space
│   ├── space.rs          # SearchSpec, log₂/log₁₀, Validator, Hash
│   ├── region_geom.rs    # Trust-Box, FPS, Projektion (früher „balls.rs“)
│   ├── region.rs         # Score, Stammbaum, next_regions
│   ├── moo.rs            # 2D-ND, ε-Dominanz, optional SMS-EMOA
│   ├── trial.rs
│   ├── eval_client.rs    # Subprozess + CSV, v2 Seed-Gruppe/Restbudget; Trait EvalBackend
│   ├── mock_eval.rs      # Analytische KPIs für Tests
│   ├── stop.rs           # Stopp-Policies
│   ├── orchestrator.rs
│   └── config.rs
├── ci/scenarios/         # Szenarien; Dashboard `#pareo` schreibt hierher
├── trials/
└── out/
    ├── global/archive.csv
    ├── global/pareto_front_latest.csv
    └── round-<k>/…
```

**CLI (Skizze):** `--objective name:sense`, `--max-regions`, `--trials-per-shard`, `--explore-fraction`, Score-Gewichte, `--aggregator`, `--seed`, `--mock-eval`.

**Subprozess-Parsing:** Szenario deklariert `eval.csv`, `eval.csv_columns`, `eval.repeat_rows`. Exit-Code ≠ 0, CSV fehlt oder ist nicht lesbar/parsebar → `eval_error`; `error_reason` enthält den Exit-Code und die erste Stderr-Zeile, falls vorhanden, bzw. den CSV-Fehler. Exit 0 mit lesbarer CSV, aber fehlender Zielspalte, falscher Zeilenanzahl oder nicht auswertbaren Werten → `invalid_metric` (§5.3, §14.6).

**`trials.csv`-Pflichtspalten (G10, v1; v2-Ergänzung `eval_seeds`):** `run_id`, `round_index`, `region_id`, `lineage_id`, `shard_index`, `param_hash`, `status`, beide Ziel-Spalten, `elapsed_s`, `scenario_name`, `space_version`, `dataset_fingerprint`, `pareo_version` (Cargo-Version oder `git describe`), `scenario_seed`, `eval_seeds` (Semikolon-Liste der versuchten Modell-Seeds; bei `source=pareo` gefüllt, auch bei Fehlern/Timeouts). Heißt ein Objective `elapsed_s`, steht die Pareo-Walltime in `pareo_elapsed_s`, damit die Spalten eindeutig bleiben. Optional: `eval_git_sha`, `pareo_git_sha`, `workflow_run_id`, `shard_seed`, `setup_elapsed_s`, `eval_elapsed_s` (Setup vs. reiner Eval-Zeit; empfohlen für G16/G25-Kalibrierung).

---

## 10. GitHub Actions (Modell B)

### 10.0 Infrastruktur-Profil (warum GA, was v1 voraussetzt)

Pareo ist **primär** für die Art Parallelität und Zustandslosigkeit ausgelegt, die **GitHub Actions (und vergleichbares CI)** heute typischerweise bietet — nicht für einen dauerhaften HPO-Cluster.

#### Was GA (v1) hergibt — und was Pareo daraus macht

| CI-Fähigkeit | Rolle in Pareo | Bewusste Nicht-Nutzung |
|--------------|----------------|-------------------------|
| **Matrix-Job** pro Region (`n_regions`, Cap `max_regions`) | ein Shard = eine Region | dynamische Worker-Skalierung wie Ray (`num_workers`) |
| **`needs` / Job-Graph** | Shards → Merge seriell pro Runde | Closed Loop innerhalb eines Runs (Ax Scheduler) |
| **Artifacts** Upload/Download | `pareo-state-round-<k>`, `pareo-archive-<slug>`, `trials.csv`, Toolchain-Binaries (G1, G12) | zentrales RDB (Optuna Storage), Ray `storage_path` |
| **`workflow_dispatch`** + Inputs | Start einer Studie oder einer Einzelrunde; Merge dispatcht bei `auto_chain=true` die Folgerunde mit `prior_workflow_run_id` (G23, §16.9). Übrige Jobs: `contents: read`, `actions: read`. Merge zusätzlich `actions: write` | `repository_dispatch`-Kette, Single-Job-Loop |
| **Job-`timeout-minutes`** | äußere Kappe über `shard_wall_budget_s` (G16); hosted zusätzlich harte **6-h**-Jobgrenze | Unbegrenzte Worker-Lifetime |
| **Concurrency** | `concurrency: group: pareo-${{ inputs.scenario_slug }}`, `cancel-in-progress: false` — verhindert überlappende Runs für dasselbe Szenario/Artifact-Slot | Parallele Runs für ein Szenario |
| **Kein Secrets in Maske** | Szenario im Git, `gh workflow run …` copy-paste (§11) | Dashboard ruft API mit Token |

**Kernidee:** Der **Merge-Job** ist der einzige Ort, an dem globaler Zustand zusammenfließt — analog zu einem reduzierten „Reducer“, während Matrix-Jobs **embarrassingly parallel** nur `run-shard` ausführen. Zwischen **Workflow-Runs** ist der **Artifact-Store** die Study-Datenbank.

#### Grenzen der GA-Welt (offene Flanken → G7, G12, G23, G25)

- **Artifact-Retention** und Größenlimits: State-Bundle + Archiv müssen geplant werden (§10.2); kein Ersatz für Langzeit-DB.
- **Matrix-Größe = `n_regions`:** Die Workflow-Matrix wird aus `plan.json` abgeleitet (`≤ max_regions`); leere Slots erzeugen keine Jobs. `run-shard` bleibt für manuelle/größere Matrizen No-Op-fähig (`i >= n_regions` → Exit 0 + `shard_meta.json` `status=noop`, G7).
- **Cold start pro Shard:** Download Toolchain + `pareo` + ggf. Daten; in `job_overhead_s` einkalkulieren (G25).
- **Kein Inter-Trial-Callback:** innerhalb eines Shard-Jobs nur Batch-Sampling (§6.2), kein Modell-Update nach jedem Eval — strukturell anders als qNEHVI-Batches in [BoTorch/Ax](https://botorch.org/docs/tutorials/multi_objective_bo).

#### Datenzugriff auf dem Runner (nach sdo-eval-Muster)

Pareo folgt dem etablierten Muster aus `sdo-eval` und packt große Daten **nicht** in eigene Artifacts:

- **Daten-Repo** (z. B. `5imonk/sdo-data` oder ein lokales Äquivalent) wird im Job `prepare-data` und in den Shard-Jobs über `actions/checkout` ausgecheckt, typisch unter `$GITHUB_WORKSPACE/data` (Token `DATA_TOKEN || github.token`).
- Das Szenario referenziert **relative Pfade** in diesen ausgecheckten Tree (z. B. `--file external/rialto.arff`, `--data-dir .../data`, `--cut synthetic/...`). Pareo reicht diese Pfade unverändert an das Eval-Binary weiter.
- Committed Streams unter `synthetic/`, `real/` und `example/` liegen im Checkout. Gitignored Cuts unter `external/` entstehen erst durch `python3 providers/fetch.py` im Datenbaum. `prepare-data` mapped `dataset.rel_path` / `--file` über `data/providers/manifest.toml` auf Provider-Ids und fetched nur diese Provider.
- **`dataset_fingerprint`** (kanonisch, §14.5): `{data_repo_sha|content_sha256}:{normalized_rel_path}[:{dataset_id}]`. Der Pfad allein reicht nicht (gleicher Pfad, anderer Inhalt). Der Pfad dient der Anzeige; der Hash trägt SHA bzw. Content-Hash. Für gefetchte Cuts bleibt der Fingerprint `data_repo_sha:rel_path`, weil das Manifest im Daten-SHA die Cut-Rezeptur festlegt.
- **Daten-Cache:** `prepare-data` cached `data/external` und `data/cache` unter `sdo-data-cuts-v1-<os>-<arch>-<data_sha>-<providers>`. Bei Hit entfällt der Fetch. Nur die benötigten Cut-Dateien gehen als Artifact `pareo-data-<data_sha>` an Plan und Shards; der volle Datenbaum wird nicht gepackt. Der Checkout bleibt die autoritative Quelle für committed Streams.
- Fehlt die deklarierte Datei nach Checkout/Fetch, brechen `prepare-data`, `validate-space` und `run-shard` ab. Eine fehlende Pflichtdatei ist ein Setup-Fehler, kein stiller `eval_error` über die ganze Matrix.

#### Portabilität (später, nicht v1-Spec)

Gleiches **Modell B** lässt sich auf **GitLab CI Matrix**, **Buildkite**, **Slurm-Array + gemeinsames NFS/Objekt-Store** mappen, solange: (1) parallele Worker, (2) deterministischer Merge-Schritt, (3) versionierter Datei-Zustand zwischen Wellen. v1 standardisiert auf GA-Syntax in `ci/`.

---

Analog `sdo-eval/.github/workflows/eval.yml`, aber **kein Build pro Shard** (G15, §10.1).

**Job-Kette (Eval-Workflow):** `build-eval-toolchain` ∥ `build-pareo` ∥ `prepare-data` → `plan` → `shard` (Matrix) → `merge`.

| Job | Aufgabe |
|-----|---------|
| `build-eval-toolchain` | Toolchain-SHAs auflösen, `dist/` per `actions/cache` (`eval-toolchain-v1-<os>-<arch>-<cache_key>`) laden; nur bei Miss Checkout `sdo-eval`, `sdo`, `mtree` + Release-Build; Upload Artifact **`eval-toolchain-<cache_key>`** |
| `build-pareo` | Checkout **dieses** Repo; `cargo build --release`; Upload **`pareo-<pareo_sha>`** |
| `prepare-data` | `sdo-data` auschecken; committed Cuts prüfen; bei `external/…` Provider aus `manifest.toml` auflösen, Cuts cachen/fetchen und nur die benötigten Dateien als **`pareo-data-<data_sha>`** hochladen |
| `plan` | State laden, Dataset-Datei prüfen, **`pareo plan-round`**; schlankes Artifact `pareo-plan-<k>` (`plan.json`, bei k>0 plus `global/`) |
| `shard` | Download von `pareo`, Toolchain, Plan und ggf. Cut-Artifact + Lauf **`pareo run-shard`** (Eval dominiert Laufzeit). Upload nur `trials.csv` und `shard_meta.json`. Job-`timeout-minutes` **>** Szenario `shard_wall_budget_s` + Puffer (§5.4). |
| `merge` | Shard-CSVs, **`pareo merge-round`**; Upload des schlanken `pareo-state-round-<k>` **und** `pareo-archive-<scenario_slug>` (G12, §10.2) |

`cache_key` für Eval: Hash aus den eingecheckten Git-SHAs (und ggf. Rust-Toolchain) von `sdo-eval`, `sdo`, `mtree` — Rebuild nur bei Dependency-Wechsel. **v1.1 (G25):** `actions/cache` auf dem Build-Job speichert `dist/` unter dem versionierten Key `eval-toolchain-v1-<os>-<arch>-<cache_key>`; bei Cache-Hit entfallen Cross-Repo-Checkouts und Release-Build, das Artifact bleibt die Schnittstelle für Shards.

**Mock-Workflow (`MOCK_EVAL=1`, §12.2):** nur `build-pareo` → `shard` → `merge`; **kein** `build-eval-toolchain`, kein `sdo`-Checkout.

### 10.1 Build-Artifacts (G15, v1-Default)

**Warum zwei Artifacts statt einem Monolith:** `pareo`-PRs ändern sich oft, die Sdo-Toolchain selten — getrennte Cache-Lebensdauer, trotzdem **null** Sdo-Builds in Shards.

| Artifact | Inhalt (min.) | Wann neu |
|----------|----------------|----------|
| `eval-toolchain-*` | `sdostream-clust-eval` Binary, Metadaten `eval_git_sha` (Repos + SHAs), Hinweis auf `sdo-data` (Pfad oder separater Download); **der volle `sdo-data`-Baum wird nicht ins Artifact gepackt** (zu groß) – Shards checken committed Streams aus und laden bei `external/…` nur die benötigten Cuts als `pareo-data-<data_sha>` | `cache_key` ändert sich |
| `pareo-data-<data_sha>` | Nur die vom Szenario benötigten gitignored Cut-Dateien unter `external/…` | `data_sha` oder Szenario-Pfad ändert sich |
| `pareo-*` | `pareo` Binary, `pareo_git_sha`, `pareo_version` | Jeder Commit auf dem Workflow-`ref` |

**Shard-Job:** beide Artifacts laden; `PATH` oder Szenario-Feld `eval.binary` zeigt auf entpacktes Eval-Binary. **`trials.csv`** trägt `eval_git_sha` / `pareo_git_sha` (G10).

### 10.2 Run-State-Artefakte (G1, G12, v1-Pflicht)

**`scenario_slug`:** stabiler Kurzname pro Szenario (Feld im JSON oder Dateiname `ci/scenarios/<slug>.json` ohne Extension). Trennt Archive verschiedener Suchläufe.

| Artefakt | Inhalt (min.) | Retention (Richtwert) |
|----------|----------------|------------------------|
| `pareo-state-round-<k>` | `global/` plus Runden-CSVs/JSONs und je Shard nur `trials.csv`/`shard_meta.json`; keine Seed-Reports | 14–30 Tage |
| **`pareo-archive-<scenario_slug>`** | `archive.csv` (= `global/archive.csv`), `archive_meta.json` (`space_version`, `dataset_fingerprint`, `last_round_index`, `scenario_slug`, `hv_bounds_min`/`hv_bounds_max`) sowie bei `hv_scale=fixed_after_round` die Sidecar-Datei `hv_scale_bounds.json` | `retention-days` setzen; **private** bis Policy-Max (oft 90, max. 400); **public max. 90 Tage**. Artifact ist keine Langzeitablage. Fehlt die Sidecar nach einem Archiv-Fallback, rekonstruiert Merge die festen HV-Bounds aus `archive_meta.json`. |

Jeder erfolgreiche **Merge** aktualisiert **beide** Artefakte. Das Archiv-Artefakt überschreibt den vorherigen Stand **dieses** `scenario_slug` (ein Slot pro Szenario im Repo).

**Laden vor Runde k>0** (Plan/Merge/Shard mit State, Priorität):

1. `prior_workflow_run_id` gesetzt → Artifact `pareo-state-round-<k-1>` von diesem Run.
2. Sonst → **`pareo-archive-<scenario_slug>`** vom letzten erfolgreichen Merge-Workflow **desselben** Szenarios (Repository-Default-Branch oder explizit konfigurierter Ref).
3. Beides nicht verfügbar → **Abbruch** (kein stiller Runde-0-Reset). Lokal: `out/global/archive.csv` oder `plan-round --recover-from-archive`.

Workflow-Input `archive_fallback` (Default **true**): erlaubt Schritt 2. Bei `false` nur Schritt 1 (strikt gekettete Runs).

**Cross-Run-Download (Entscheidung, G12/G23):** `actions/download-artifact` braucht `github-token` **und** `run-id`. v1 nutzt `GITHUB_TOKEN` mit

```yaml
permissions:
  contents: read
  actions: read
```

Ohne `actions: read` scheitert der Download aus einem anderen Run. Der Merge-Job braucht zusätzlich `actions: write`, damit `GITHUB_TOKEN` die Folgerunde per `workflow_dispatch` starten kann. Private Cross-Repo-Checkouts können weiter `DATA_TOKEN || github.token` nutzen (wie `sdo-eval`); die Dashboard-Maske bleibt ohne Secrets.

**Archiv-Suche (Fallback Schritt 2):** eigener Workflow-Schritt listet per Actions-API die Runs dieses Workflows, filtert Artifact-Name `pareo-archive-<scenario_slug>`, `expired=false`, neuester erfolgreicher Merge. Treffer-`run_id` geht an den Download. Kein Treffer → Abbruch.

**Stopp sichtbar:** Merge schreibt `stop_recommended` (bool) und `stop_reasons[]` nach `merge_meta.json` und stdout. Checkliste: bei `true` keine Folgerunde ohne explizites Override.

**Auto-Chain (G23, §16.9):** `pareo-round.yml` nimmt `auto_chain` (Default `true`) und `chain_max_rounds` (Default `50`). Nach Artifact-Upload dispatcht der Merge-Job die Folgerunde nur wenn `auto_chain=true`, alle Shards erfolgreich waren, `stop_recommended=false` und `round_index + 1 < chain_max_rounds`. Weitergegeben werden dieselben Refs plus `prior_workflow_run_id=<aktueller Run>` und `shard_timeout_minutes` (aus `eval_timing.shard_job_timeout_s` des Szenarios abgeleitet). `chain_max_rounds=50` erlaubt die Runden 0 bis 49. Fachlicher Stopp bleibt `stop.max_rounds` im Szenario. Concurrency `pareo-<scenario>` mit `queue: max` lässt die Folgerunde warten, bis der aktuelle Run fertig ist. `GITHUB_TOKEN` reicht; die Workflow-Datei muss auf dem Default-Branch liegen, und die Repo-Einstellung muss `actions: write` zulassen.

**Run until stop (v1.1, G23):** `scripts/run_until_stop.sh <scenario> [--ref REF] [--start-round K] [--prior-run-id ID] [--max-rounds N]` bleibt Fallback für externe Steuerung, Fortsetzen und Repos ohne `actions: write`. Jeder Dispatch setzt `auto_chain=false`, sonst startet der Workflow parallel eine zweite Kette. Das Script ermittelt die neue Run-ID, wartet mit `gh run watch --exit-status`, lädt `pareo-state-round-<k>` und liest `merge_meta.json`. Bei `stop_recommended=false` startet es Runde `k+1` mit `prior_workflow_run_id=<run-id>`; bei `true` endet es (Fortsetzen nur mit `--ignore-stop`). Fehlgeschlagener Run oder fehlendes Artifact → Abbruch. Der betreuende Host muss während des Laufs erreichbar bleiben.

**Retention / Export:** `retention-days` am State- und Archiv-Upload setzen. Produktion exportiert nach Studienende `archive.csv` + `pareto_front_latest.csv` (Release, Daten-Repo oder lokales `out/`). Public-Repos: nach 90 Tagen ist das Artifact weg.

**Nachteile (bewusst):** zentraler Build-Job = Single Point of Failure (Retry); Cross-Repo-Pinning im Workflow nötig; lokal meist zwei Builds, CI zwei Downloads — dafür keine `max_regions`-fache Sdo-Kompilation.

**Umgesetzt (v1.1, G25):** versionierter Toolchain-Cache (`actions/cache`, SHA-Key) mit gleicher Semantik wie `eval-toolchain-*`; Cross-Repo-Checkout und Build laufen nur noch bei Cache-Miss. Ein Docker-/Container-Image bleibt optionale weitere Stufe; optional drittes Artifact nur für große Daten-Snapshots.

**Anti-Pattern:** Matrix-Job baut Sdo + `pareo` selbst (nur Notfall/Doku).

**Orchestrierung:** `workflow_dispatch` mit `scenario=….json`; Maske liefert copy-paste:

```text
git add ci/scenarios/<name>.json
git commit -m "Add scenario <name>"
git push
gh workflow run pareo-round.yml --ref <branch> -f scenario=<name>.json -f round_index=0
```

Dieser Start reicht bis `stop_recommended=true`, weil `auto_chain` Default `true` ist. Einzelrunde: zusätzlich `-f auto_chain=false`. Manuelles Fortsetzen nach Abbruch: `-f round_index=<k+1> -f prior_workflow_run_id=<letzter grüner Merge-Run>`. Pull: `scripts/pull_ci.sh <run-id> <round-index>`. Kette abbrechen: laufenden Run und bereits wartende Folgerunde abbrechen. Während einer Kette dasselbe Szenario nicht parallel starten. Studien möglichst auf Tag oder unverändertem Branch, weil Folgerunden denselben `--ref` neu auschecken.

(keine Secrets, kein direkter GitHub-API-Zugriff aus der Maske.)

**Runde k+1:** Liest **`round-<k>/next_regions.json`** vom Merge — nicht parallel von der Maske überschreiben. Manueller Rollback: lokal `plan-round --from-round <k>` mit `--round-index <k+1>` stellt Archiv, Front, Meta und `next_regions` von Runde k wieder her und verschiebt spätere `round-*` in ein Backup. `wall_s` wird nicht zurückgedreht. Auto-Chain und Workflows rufen das Flag nicht auf.

**Zustand zwischen Runden (Skizze, Details §14.3):** Szenario liegt im Git-Repo; kumulatives Archiv und `next_regions.json` kommen aus dem **Merge-Artefakt** der Vorrun.de (oder lokal aus `out/`). Runde k+1 übergibt `round_index=k+1` und einen Verweis auf den vorherigen Run (z. B. `prior_workflow_run_id` + Download des Bundles `pareo-state-round-<k>`).

---

## 11. Dashboard / Maske

Vorhanden in `sdo-eval` unter `#pareo` (Evaluation-Modus). Remote-only. Play schreibt ein One-shot-Szenario nach `pareo/ci/scenarios/<name>.json`. Commands-Dialog ohne Secrets. Mit Token in den Settings und eingeschaltetem Dispatch darf Play nach Bestätigung `gh` aufrufen; ohne Token bleibt Copy-Paste. Commands dispatcht nicht.

One-shot-Vertrag gegen `sdostream-clust-eval`:

- `--flat-summary`, genau ein `--file`, kein `--search` / `--experiment` / `--glob`
- `eval.csv=summary.csv`, zwei Spalten = die Objective-Namen. Später darf die Datei `scores.csv` heißen, sobald Pareo `eval.csv` darauf zeigt
- v2: `--seed {seed}`, `--n-repeats 1`, `eval.n_repeats=K`, `eval.seed_base`, `repeat_rows=per_seed`, `repeat_aggregation.source=pareo`
- Qualitätsziele: `penalized-median` mit Parameter `0.0`; `elapsed_s`: `mean`. Die Palette steht in `sdo-eval/docs/aggregation.md`
- `--compute-ts false`, außer ein Objective braucht `ts`
- Platzhalter `__EVAL_BINARY__` / `__DATA_DIR__`; der Workflow `pareo-round.yml` ersetzt sie
- Legacy `source=eval` bleibt für alte Szenarien ladbar

Jede Seed-CSV hat genau eine Score-Zeile. Der verschachtelte Eval-Report liegt lokal bzw. auf dem Runner unter dem Trial, nicht in den CI-Artefakten. Ein späterer Bericht, der den Eval-Lauf über die Run-ID öffnet, braucht deshalb ein optionales Rohartefakt oder einen lokalen Re-Eval. `archive.csv` allein reicht dafür nicht.

Maske:

- Zwei KPI-Selects + `max`/`min`; `objectives[0]` ist die Tie-Break-Präferenz (Default `h_ami` max, `elapsed_s` min)
- Erlaubte Dashboard-Objectives: Qualitäts-KPIs, `elapsed_s`, `ts`, sowie die Hyperparameter-Spalten `target_sampling_rate` (Label `rate`) und `k`. Sense-Default für `k` und `rate`: `min`
- Ein Hyperparameter-Objective muss in der Maske zusätzlich `search` sein; sonst lehnt Play ab. Die Prüfung gehört nach `sdo-eval`. Der Pareo-Kern bleibt namensunabhängig und liest nur die deklarierten CSV-Spalten
- `scenario_slug`, `max_regions`, `trials_per_shard`, `eval_timing`, `pareto.epsilon`, Stopp-Liste, `seed_base`, `n_repeats`
- v1.1-Felder im One-shot: `sampler` (`lhs` Default / `sobol` / `nsga2` / `smsemoa` / `auto`), `sampler_threshold` (Default 32), optional `pareto.epsilon_auto` (`factor`/`min_trials` Default 0.25/5, optional `max`); manuelles `pareto.epsilon` bleibt Fallback. `eval.invocation` wird nicht geschrieben
- Produktion: `hv_scale=fixed_after_round`, `hv_scale_fixed_after_round=0`
- Suchraum heute: `spec-row` `fixed` / `range` / `list`; Log-Toggle → `log_range` bzw. `log_int`, Default-Basis **2**. `log_int` erlaubt jede ganze Zahl in `[lo, hi]`. Zielmaske: Add-Liste statt Stern, feste Werte im Param-Editor
- Feste Hyperparameter als `role: fixed` in `space.specs`
- Trial-Schalter, die nicht Suchdimension sind, schreibt der Writer nach `eval.args`, mindestens `weighted_sampling`, `weighted_observe`, `sample_repair`, Ratio-Aggregatoren, Batch, Fenster und Label-Flags.

Commands (Arbeitsverzeichnis Pareo-Repo): Runde 0 mit `round_index=0` startet die Auto-Chain; Einzelrunde mit `-f auto_chain=false`; manuelles Fortsetzen mit `round_index=<k+1>` und `prior_workflow_run_id`; Pull mit `scripts/pull_ci.sh`. Der Commands-Dialog in `sdo-eval` beschreibt denselben Kettenstart. Das Szenario muss committed und gepusht sein. Dasselbe Szenario startet nicht parallel zu einer laufenden Kette.

Bericht in `sdo-eval`: `#pareo-report` zeigt HV-Verlauf, 2D-Front, Archiv, Stoppgründe, Timeout-/Fail-Anteil und Regionen. Ein Front-Punkt füllt Trial-Werte. Ein Trial öffnet den Eval-Lauf nur, wenn lokal `run.json` liegt; ein GitHub-Pull trägt keine Seed-Reports.

---

## 12. Testbarkeit

### 12.1 Ohne SDOstream (`cargo test`)

| Modul | Inhalt |
|--------|--------|
| `space` | log₂/log₁₀, `log_int`-Gitter, fixed/search, Validator |
| Aggregation | sense-aware Palette §5.2; Min-Ziel flippt Straf-Richtung |
| `region_geom` | Box-Clip, Überlappung, Projektion global → Region |
| `moo` | 2D-ND, ε-Dominanz (G17), HV auf ε-Front |
| `region` | Δ-HV (G3), `next_regions` (G2), Overlap, UCB, `HV_contrib_2d′` |
| `merge` | Archiv: Dominanz + Tie-Break (G11); kumulative Front |
| `stop` | jede Policy isoliert |
| `mock_eval` | KPIs als Funktion der Params; Default ZDT1, optional `multimodal` (P3-8), `zdt3`, `list_basin`, `zdt1_nuisance`. Kodierung wie die Trust-Box |

### 12.2 CI

- Workflow mit `MOCK_EVAL=1`: 2 Regionen × 5 Trials, **kein** `sdo`-Checkout.
- Optional zweiter Workflow (manuell): echtes Eval auf kleinem ARFF.

### 12.3 Lokal mit Eval

1–3 Regionen, wenige Trials; synthetisches ARFF wie in `sdo-eval`.

---

## 13. Getroffene Entscheidungen (ehem. §10 offen)

| Thema | Entscheidung |
|--------|----------------|
| Standard-KPIs im Code | **Keine** — nur Doku-Beispiele |
| Regionen-Anzahl | `n_regions ≤ max_regions`, variabel pro Runde |
| Trust-Box `L` | TuRBO-Kantenlänge; Halbachse `L/2`; η nur FPS-Zentren; Clip auf Geburts-Footprint |
| UCB / Lineage | `lineage_id` stabil bei Refine; Split, Explore und Initial erzeugen neue Lineages; UCB und `n_trials_ok` über die Lineage |
| Trials / Latenz | Defaults nur CI (15 / 5 Trials); Produktion via `eval_timing` (§5.4): fast ~1 s vs. slow 60 s+; `timeout` → kein Pareto; hosted Shard unter 6 h |
| Region-Score | HV-Beitrag + UCB (+ Volumen); Terme pro Runde max-normiert; Defaults 1.0 / 0.4 / 0.3; kein `mean_quality`-Skalar über 2 KPIs |
| Eval-Anbindung | Subprozess + CSV-Vertrag (zwei deklarierte Zielspalten); keine Prüfung von Eval-Interna/Argumenten |
| Seed-Aggregation | Eine Stelle (G6); Pareo-Palette sense-aware; `source=eval` + `sense: min` → Warnung |
| Runden-Trigger | Auto-Chain per `workflow_dispatch` aus dem Merge; Einzelrunde und Wrapper als Opt-out |
| Implementierung | **Rust direkt**; Python nur Analyse-Notebooks |
| Log-diskret | **Default log₂**, optional `log_base: 10` pro Parameter |
| Front | **Kumulativ** + `pareto_front_delta` pro Runde |
| Dedup / Archiv | Shard: Archiv + eigene Hashes; Merge: Same-Round + Keep-Regel §7. Re-Run → besserer KPI-Vektor (Laumanns-ε §7.1); inkomparabel oder gegenseitig ε-dominant → Tie-Break §7 (G11) |
| ε-Dominanz | Laumanns additiv; Roh-ε für Ausgabe-Front, normiertes ε′ für HV/Score; gegenseitige ε-Dominanz → ein Repräsentant |
| Verwerfen | Streak + genug ok-Trials + letzte relevante Runde Failure oder Timeout-only; Neutral allein wirft nicht |
| Front-Delta / Anker | Delta = Eintritt in die kumulative Front; Anker = Delta-Punkt mit max. HV-Beitrag |
| RNG | `scenario_seed` → `shard_seed` → `trial_seed`; Eval-Seed getrennt |
| `invalid_params` | Resample mit Cap 32, analog Dedup; Slot bleibt geplant |
| HV-Bounds | `fixed_after_round` ohne Clip; `hv_bounds_exceeded`-Warnung |
| `param_hash` | Version + Fingerprint + fixed + search + `eval_identity` |
| Eval-CSV | Szenario deklariert Datei+Spalten; Dashboard-Default `summary.csv` mit `per_seed` und `source=pareo`; Probe optional |
| Zeit-Stopp | `compute_budget_s` = Summe Trial-`elapsed_s`; optional `wall_budget_s` |

---

## 14. v1-Scope, Positionierung, offene Präzisierungen

### 14.1 Was v1 bewusst ist (und was nicht)

**Positionierung:** Pareo ist **kein** Ersatz für allgemeine MO-HPO-Stacks ([Optuna](https://optuna.readthedocs.io/en/latest/tutorial/20_recipes/002_multi_objective.html) MO-TPE/NSGA-II, [Ax/BoTorch](https://archive.ax.dev/versions/latest/tutorials/multiobjective_optimization.html) [qNEHVI](https://botorch.org/docs/tutorials/multi_objective_bo), [MORBO](https://arxiv.org/abs/2109.10964) — Referenz-Repo seit Okt 2023 archiviert; produktiv eher Ax). **Produktkern:** MO-Pareto-Suche unter **CI-Infrastruktur** (§10.0, §14.8): **festem Eval-Subprozess-Vertrag** (`sdostream-clust-eval`), **Region = GA-Shard**, **merge-zentriertem Zustand** (Artifacts/`archive.csv`, `next_regions.json`, Provenance G10), **`sdo-eval`-Szenario/Dashboard** — nicht maximale Sample-Efficiency pro Eval bei kleinem Budget auf dem Laptop.

**Wann externe Tools statt (oder neben) Pareo:** reine Sample-Efficiency ohne CI-Runden, ≥3 Ziele, stark kategoriale Räume mit TPE-Distanzen, **Multi-Fidelity** (MO-ASHA, [Syne Tune](https://syne-tune.readthedocs.io/en/latest/_modules/syne_tune/optimizer/schedulers/multiobjective/moasha.html)), oder durchgängiger Cluster (Ray Tune + Optuna [Storage](https://optuna.readthedocs.io/en/latest/tutorial/10_key_features/004_distributed.html)) mit **closed-loop** Scheduler (Ax `run_trials`). Details §14.7.

| Aspekt | v1 (Zielbild) | Bewusst später / außerhalb |
|--------|----------------|----------------------------|
| **Infrastruktur** | GitHub Actions Modell B (§10.0); Zustand = Artifacts + CSV | Always-on Study-DB, Ray-Head, K8s-Operator |
| Shard-Suche | Sobol/LHS (Split Refine/Wide); optional NSGA-II oder `smsemoa` bei großem `trials_per_shard` (G19: nicht automatisch besser bei Mini-Budget) | GP, EHVI/qNEHVI |
| Trust Regions | **Merge-gesteuerte** Boxen: `L` expand/shrink/terminieren, Refine+`parent_box`, `split` mit zwei Slots, §6.5 | TR mit Surrogat (NOSTRA [2025](https://arxiv.org/abs/2508.16476), MORBES 2024) |
| Lernen über Shards | Nur **nach** Merge (Archiv, kumulative Front) | Parallele TR-Koordination wie MORBO innerhalb einer Runde |
| Ziele | Genau **zwei** KPIs, 2D-ND | 3+ Ziele, generisches HV |
| Eval pro Pareo-Trial | **Ein** Subprozess, Wiederholungen typischerweise `--n-repeats` im Eval (§5.4); Seed-Kontrolle durch Pareo + Aggregation in Pareo ist v2-Kandidat | Fidelity-Rungs / MO-ASHA ([Docker et al. 2021](https://arxiv.org/abs/2106.12639), G18) |
| Kaltstart | FPS/LHS über `[0,1]^d` | Warm-Start, Surrogat-Init |
| Orchestrierung | GA Modell B, ein Run pro Runde, Auto-Chain im Merge (§14.3, §16.9); Fallback `scripts/run_until_stop.sh` | Single-Job-Loop, Ray head/worker, Ax Scheduler |

TuRBO/MORBO in §3 und §6 sind **literarische Anker** — v1 ist **merge-gesteuerte Trust-Regionen ohne Surrogat** (§6.5), nicht BO-Sample-Efficiency (§14.7).

### 14.2 Bekannte Lücken & Challenge-Antworten

Jede Zeile: **Status** nach Spec, **Challenge** (Forschung/Software), **Antwort v1** (oder bewusst offen). Ausführliche Alternativen-Tabelle §14.7.

| ID | Thema | Challenge (kurz) | Antwort / Status |
|----|--------|------------------|------------------|
| G1 | **Round-State** | Ray/Optuna: zentrales Storage; Pareo: verteilte Shards | **geschlossen v1** — `pareo-state-round-<k>` Bundle §14.3; SSoT `next_regions.json` |
| G2 | **Merge → `next_regions`** | MORBO passt TR **pro BO-Step** an; Pareo **pro Runde** | **geschlossen v1** — §6.5; großes `trials_per_shard` mildert Taktungs-Gap (§5.4) |
| G3 | **Region-Score** `HV_contrib_2d` | ∑ Region-Δ ≠ globales Δ; Shapley/EHVI teuer | **geschlossen v1** — Leave-one-R + Overlap auf Score §6.3; 2D-HV bleibt billig |
| G4 | **Kategorien** | Optuna TPE: kategoriale Distanz; volle Kreuzprodukt-Suche redundant | **v2 umgesetzt** — §4.5 `bound_lists`; fehlendes Feld bleibt v1 (volle Liste) |
| G5 | **HV-Stopp** | Ax: Objective-Thresholds; relative `hv_eps` instabil bei kleinem HV | **geschlossen v1** — §8.1; Schwellen tunable; Mindest-`ok`-Trials |
| G6 | **Doppel-Aggregation** | Noisy MO (NOSTRA): falsches Rauschmodell | **geschlossen v1** — eine Aggregationsstelle §5.2; Pareo-Palette sense-aware; `source=eval` + `sense: min` → Warnung |
| G7 | **GA-Matrix / No-Ops** | Feste `max_regions`-Matrix vs. dynamische Worker | **geschlossen v1** — Matrix = `n_regions` aus `plan.json`, `max_regions` als Cap; `run-shard`-No-Op für `i >= n_regions` §14.3 |
| G8 | **Timeout/UCB** | Timeouts dürfen Exploration nicht als „besucht“ zählen | **geschlossen** — §5.3, Timeout-only §6.5 |
| G9 | **Dedup** | Parallele Regionen: gleiche Params | **geschlossen v1** — Shard gegen Archiv+eigene Hashes; Same-Round erst Merge; `same_round_hash_collisions` (§6.2) |
| G10 | **Provenance** | Repro & Paper-Tauglichkeit | **geschlossen v1** — Pflichtspalten §9 |
| G11 | **Hash-Kollision** | Re-Run überschreibt; inkomparable Punkte | **geschlossen v1** — §7 Laumanns-ε + Tie-Break; gegenseitige ε-Dominanz → ein Repräsentant |
| G12 | **Fall-back State** | GA Artifact-Retention; Bundle fehlt | **geschlossen v1** — §10.2 Archiv-Slot + API-Suche; `actions: read`; public 90 Tage + Export; lokal `recover-from-archive` |
| G13 | **Rollback Regionen** | TR-Drift ohne History-Rollback | **v2 umgesetzt** — manuell `plan-round --from-round <k>`; stellt den gemergten Stand von Runde k wieder her; kein Auto-HV-Rollback; `wall_s` bleibt |
| G14 | **Dataset im Hash** | Multi-Dataset-Fronten | **geschlossen v1** — §14.5 SHA/Content-Hash + Pfad; eine Front ≠ ein Dataset |
| G15 | **Build pro Shard** | CI-Zeit | **geschlossen v1** — zwei Artifacts §10.1 |
| G16 | **Latenz / Timeouts** | Fast vs. slow Evals; Job-Kill | **geschlossen v1** — §5.4; hosted 6h-Kappe, Slow 6–24h nur `self_hosted` |
| G17 | **Noisy / Seed-Varianz** | NOSTRA, BO mit intrinsischem Noise | **geschlossen v1, optional v1.1** — Aggregatoren §5.2 + Laumanns-`pareto.epsilon` §7.1; `pareto.epsilon_auto` aus Archiv-Std §7.1; probabilistisches PF **v2** |
| G18 | **Multi-Fidelity** | MO-ASHA, Hyperband MO | **bewusst außerhalb v1** — kein `--n-repeats`-Rung-Scheduler; später wenn Fidelity im Szenario |
| G19 | **Shard-adaptive Suche** | Nevergrad/pymoo NSGA-II bei großem Budget | **umgesetzt v1.1** — `sampler: lhs \| sobol \| nsga2 \| smsemoa \| auto` + `sampler_threshold` §6.2; NSGA-II und SMS-EMOA optional, Default LHS; Mock-Benchmark `trials/g19_mock.md` (§14.7) |
| G20 | **Empirie / Regression** | Ohne Ground-Truth PF unklar ob Merge hilft | **Gate vor erstem produktivem Eval-GA** — Mock, mehrere feste Seeds, gleiches Budget: Median-HV(Pareo voll) ≥ Median-HV(global Sobol/LHS); Ablation `w_hv=0` darf nicht klar besser sein. Kein Optuna-Vergleich, kein Paper-Niveau (§14.7). Plumbing-CI 2×5 bleibt getrennt. |
| G21 | **Nicht-stationäre HV-Skalierung** | Archiv-Min/Max verschiebt normiertes HV / `hv_eps` | **geschlossen v1** — `hv_scale` §8.1; Default `running`; **Produktion:** `fixed_after_round: 0`; `scale_delta`-Warnung in `merge_meta` (Implementierung) |
| G22 | **Lexikographischer Tie-Break** | `objectives[0]` bricht Pareto-Neutralität bei Dedup | **geschlossen v1** — §5.1, §7; Dashboard-Label „Tie-Break-Präferenz“ |
| G23 | **Manuelle Runden / Operator** | Vergessene `prior_workflow_run_id`, falsches `round_index`, Abbruch langer Läufe | **geschlossen** — Archiv-Suche + `stop_recommended` §10.2/§14.3; Auto-Chain im Merge dispatcht die Folgerunde (§16.9); Fallback `scripts/run_until_stop.sh` mit `auto_chain=false` |
| G24 | **`incomplete_round` TR-Drift** | Fehlende Shards → asymmetrische Verwerfung; Replay selten sinnvoll | **geschlossen v1** — `freeze_tr_on_incomplete` §8; Operator: Ursache §5.4 beheben, dann k+1 — **kein** Replay-Workflow |
| G25 | **Shard Cold-Start** | Download/Entpacken frisst `job_overhead_s` | **teilweise v1 / v1.1** — §5.4 `job_overhead_s`; Toolchain-Cache (SHA-Key) spart Cross-Repo-Build in Folgerunden; Artifact bleibt Shard-Schnittstelle; Docker-Image optional offen |
| G26 | **Doppel-Suche Eval∧Pareo** | Eval-internes TPE/Grid plus Pareo-Suchraum | **geschlossen (kein Pareo-Gap)** — §14.6: Eval-Interna (Suche, Seeds, Aggregation) sind Anwender-/Produktverantwortung; Pareo-Vertrag sind nur Prozess + zwei deklarierte CSV-Spalten. Keine `eval.invocation`-/Arg-Prüfung |

Änderungen an G1–G17, G21–G24 gehören in `KONZEPT.md` und Szenario-Schema; G18–G20, G25–G26 steuern v1.1/v2-Prioritäten.

### 14.7 Externe Einordnung, Workflows & gehärtete Entscheidungen

Stand Recherche ca. 2024/2026 — dient der **Challenge**, nicht der Implementierungsvorgabe.

#### Vergleich typischer Workflows (inkl. Infrastruktur)

| Workflow | Parallelität | MO-Pareto | Eval bei euch | Zustand zwischen Schritten | CI / Cluster-Fit |
|----------|--------------|-----------|---------------|------------------------------|------------------|
| **Pareo (Modell B)** | GA-Matrix = Regionen | 2 KPI, kum. CSV, ε | Subprozess `sdostream-clust-eval` | Artifacts + `next_regions.json`, Auto-Chain | **Ziel:** GA ohne Secrets |
| **Optuna** ([distributed](https://optuna.readthedocs.io/en/latest/tutorial/10_key_features/004_distributed.html)) | `n_jobs` / RDB / gRPC | MO-TPE, NSGA-II (Dist-Bugfix 2025) | Python-`objective()` | Study-Storage (Postgres…) | GA möglich, aber **DB + Driver** |
| **Ax + BoTorch** ([Automating](https://ax.dev/docs/tutorials/automating/)) | `parallelism`, Scheduler | qNEHVI (noisy MO) | `IRunner`/`IMetric` | Ax DB / JSON | Closed Loop; **kein** natives GA-Runden-Modell |
| **Ray Tune** + Optuna | Cluster workers | MO Study | Trainable | Ray storage | Always-on Cluster |
| **DeepHyper** CBO/MPI | MPI/Ray evaluators | oft Skalarisierung pro Step | Subprocess möglich | `results.csv` | HPC; weniger echtes Pareto-Archiv |
| **OpenBox** | Service / REST | MO + MF + constraints | Callback | Server-DB | Generalist |
| **MO-ASHA** / Syne Tune | Async workers | Pareto auf Rungs | Trainable + Fidelity | Trial store | Braucht **Fidelity-Achse** (G18) |
| **Nevergrad / pymoo** | `num_workers` | NSGA-II | User-Callback | selbst bauen | In-Process |

**Pareo gewinnt**, wenn: **GitHub-Actions-artige** Wellen (Build einmal, viele Shards, Merge), Eval-Toolchain + Szenario **versioniert** am Merge, Rust-Subprozess **ohne** Python auf Workern, reproduzierbare CSV/Artifacts. **Pareo verliert**, wenn: minimale Evals bis zur PF auf einem Rechner/Cluster mit Study-DB, Multi-Fidelity, oder Sample-Efficiency mit qNEHVI/TPE ohne CI-Runden-Takt.

#### Algorithmus-Landkarte (Trust Regions & MO)

```text
TuRBO (SO, TR) ──► MORBO (MO, TR + lokales GP + HV-basierte TR-Erfolge)
       │                    │
       │                    ├── NOSTRA (noisy/sparse, TR + Uncertainty)
       │                    └── MORBES (Entropy-Regionen, 2024)
       │
       └── TuRBO-M / MOCOBO: M parallele TR (Coverage / multi-local)

Pareo v1: merge-gesteuerte TR + GA-Runden, KEIN GP; Form nahe parallelem Multi-Start + Box-Control, nicht MORBO-Sample-Efficiency
```

#### Infrastruktur vs. Algorithmus (Lesart)

| Frage | Antwort v1 |
|-------|------------|
| Ist Pareo „TuRBO für Clustering"? | **Nein** — Trust-Box-Metapher, aber **kein** sequentielles BO pro Region. |
| Was ist das eigentliche Produkt? | **Orchestrierung + Vertrag + Artefakte** unter **GA-Constraints** (§10.0). |
| Warum nicht Optuna auf GA-Matrix? | Study braucht **gemeinsame Storage** und Python-Objective; Shards wären entkoppelt ohne DB. |
| Warum ein Run pro Runde? | Entspricht **ephemeren** Runs; Auto-Chain startet die Folgerunde ohne Dauerprozess auf GH-hosted Runnern. |

#### Konkrete Design-Checks (aus Challenge übernommen)

| Thema | Risiko | v1-Mitigation im Konzept |
|-------|--------|---------------------------|
| Success §6.5 zu locker (Delta-Punkt OR Δ-HV) | Falsches `L`-Expand | **Expand-fähig** nur bei Δ-HV §6.5; `hv_success_eps`; große Shards |
| Überlappende Boxen, kein Intra-Round-Lernen | Doppel-Evals ähnlicher Params | Dedup G9; Overlap im **Score**, nicht im Sampling |
| `elapsed_s` als KPI + `compute_budget_s` | Doppelsteuerung | §5.4 Punkt 4; Szenario-Wahl |
| Kumulative Front multi-dataset | Fehlinterpretation | §14.5 explizit |
| Relative HV-Stopp | Noise | G5 + G17; ε-Pareto-Menge §7.1 / §8.1 |
| Manuelle Runden | Abbruch langer Läufe | §14.3, G23, §16.9 Auto-Chain; Fallback `scripts/run_until_stop.sh` |
| GA Artifact-Limits | State verloren | G12 Archiv-Slot; Retention §10.2 |
| HV-Indikatoren real-world | Ref-Punkt-Wahl verzerrt Vergleich | G21 intern konsistent; externe Papers: mehrere Indikatoren |

#### Validierung (schließt G20)

**Entscheidung:** G20 ist **Gate vor dem ersten produktiven GA-Lauf mit echtem Eval**, nicht vor dem Rust-Grundgerüst. Plumbing-CI (`MOCK_EVAL=1`, 2×5) prüft nur Jobs und Dateien.

Protokoll (Mock, `ε = 0`, feste Seeds, gleiches Eval-Budget):

1. Analytische 2D-Pareto-Fläche (z. B. invertiertes ZDT1-Segment), bekannte optimale HV.
2. Mindestens **5** feste Seeds (empfohlen 5–10).
3. Drei Arme: global Sobol/LHS + 2D-Filter; Pareo voller Score; Pareo `w_hv = 0` (nur UCB+Volumen).
4. **Bestehen:** Median-HV(Pareo voll) **≥** Median-HV(global Sobol/LHS) über die Seeds. Wenn `w_hv = 0` **klar besser** ist als der volle Score, Score-Gewichte oder HV-Term vor Produktion nachziehen.
5. Ergebnis nach `trials/` oder CI-Log. Optional zusätzlich NSGA-II/SMS-EMOA-Äquivalent; **kein** Benchmark gegen Optuna/Ax in v1.
6. Latency-Mocks `fast|slow` und optionaler Eval-Rauchtest (Artefakt-Vollständigkeit) bleiben ergänzend.

#### Multimodaler Stresstest (P3-8)

G20 bleibt das unimodale Produktions-Gate. P3-8 ergänzt eine zweite, billige 2-Ziel-Fläche mit mehreren lokalen Fronten (`eval.mock_model=multimodal`, Szenario `ci/scenarios/p38_multimodal_mock.json`, Protokoll `trials/P38.md`):

1. Drei Suchparameter; `(x1, x2)` wählt eines von vier Becken, `x0` ist die Trade-off-Achse.
2. Nur ein Becken ist global gut; ein attraktives Becken ist strikt dominiert; zwei Gebiete sind klar schlecht.
3. Fünf feste Seeds, gleiches Budget wie G20. Gemessen werden Runde-0-Abdeckung, Trial-Anteile in guten vs. schlechten Boxen, Front-Treffer des guten Beckens, Median-HV gegen globales LHS/Sobol sowie Ablationen `w_hv=0` und `explore_fraction`.
4. **Bestehen:** das gute Becken liegt auf jedem Seed auf der Front; Runde 0 deckt den Raum; nach Runde 0 sinkt der Anteil in den schlechten Boxen; `w_hv=0` ist nicht klar besser. Der HV-Vergleich gegen globales Sampling ist eine Messgröße, kein zweites Produktions-Gate.
5. Ergebnis nach `trials/p38_multimodal.json`. Default-Mock bleibt ZDT1; `mock_model` wirkt nur mit `--mock-eval` / `MOCK_EVAL=1`.

#### Lokale Messsuite mit Illustration

Neben G20/P3-8 gibt es lokale Mock-Benches ohne GA: `python3 scripts/bench_local.py`. Jede Fläche hat einen Case, eine Illustration (Zielraum, Entscheidungsraum, Anytime-HV) und einen Status im Inventar [`benches/README.md`](benches/README.md). Die erste Welle misst 2D-Illustration, ZDT1 mit 3 und 10 relevanten Dims, irrelevante Dims (`zdt1_nuisance`), Multimodalität, ZDT3, gemischte Log-/Integer-Typen und `list_basin`. Baseline ist `pareo run-baseline` (LHS/Sobol). Offene Cases stehen im Inventar. Die Suite ist Messung, kein zweites Produktions-Gate. Letzter Lauf: [`trials/BENCH.md`](trials/BENCH.md).

#### v1.1 / v2 Prioritäten (G18–G20, G13)

| Prio | Gap | Richtung |
|------|-----|----------|
| Hoch | G20 | Mock-Gate vor erstem produktivem Eval-GA: Median-HV vs. Sobol, Ablation `w_hv=0` (§14.7) |
| Mittel | G23 | Auto-Chain im Merge (§16.9); Fallback `scripts/run_until_stop.sh` und Checkliste `round_index` + `prior_workflow_run_id` |
| Mittel | G19 | umgesetzt v1.1: `sampler: lhs \| sobol \| nsga2 \| smsemoa \| auto` + `sampler_threshold`; Mock-Benchmark `trials/g19_mock.md` |
| Mittel | G17 | umgesetzt v1.1: optionales `pareto.epsilon_auto` aus Archiv-Varianz |
| Mittel | G25 | Toolchain-Cache (`actions/cache`, SHA-Key) umgesetzt v1.1; Docker-Image optional |
| Niedrig | G18 | Fidelity-Feld im Szenario (MO-ASHA-artig) |
| Niedrig | G13 | umgesetzt: manueller `plan-round --from-round`; kein Auto-Rollback |
| Niedrig | G12 | Artefakt-Suche über API über mehrere Runs/Branches (Zusatz zu festem `scenario_slug`-Slot) |
| Niedrig | G26 | geschlossen: kein Schema/Guard; Eval-Interna liegen beim Anwender, Vertrag nur zwei CSV-Zielspalten |
| Hoch | v2-Seeds (§16) | **Entscheidung A umgesetzt:** Pareo-Kern und Dashboard-Writer. `{seed}`, K Subprozesse, `source=pareo` + `per_objective`. In `sdo-eval` vorhanden: Writer, Meta-Flags, Token-Dispatch, `#pareo-report`. Rest: CI-Trial ohne `run.json` |
| Mittel | v2-Multi-Round (§16.9) | Auto-Chain umgesetzt: ein Workflow-Run pro Runde, Merge dispatcht die Folgerunde; Single-Job-Loop bleibt optional und ohne Shard-Matrix |
| Mittel | v2-G4/`split` (§16.10) | umgesetzt: `bound_lists`, `split`-Operator |
| Niedrig | v2-G17/G18/G12/G25 | probabilistische Front (Widerspruch §7.1 klären), Multi-Fidelity, Multi-Run-Artefaktsuche, Docker optional |

### 14.8 Zusammenfassung Infrastruktur-First

1. **Design beginnt bei GA:** Matrix-Obergrenze, Artifact-Übergabe, Dispatch pro Runde — Algorithmus (Merge-only-Lernen, CSV-SSoT, Rust-Shard-Binary) folgt daraus.
2. **Kein Wettbewerb mit Ax auf einem Laptop:** Pareo zielt auf **Run-übergreifende** Reproduzierbarkeit und **Sdo-Toolchain-Pinning**, nicht qNEHVI-Schritte pro Trial.
3. **Lokales `out/`** ist Entwicklungs-Spiegel; Produktionsstory = **Szenario im Git + Artefakte zwischen Workflow-Runs** (§14.3).
4. **Andere Plattformen** können Modell B nutzen, wenn dieselbe Triade gilt: parallele Worker, Merge-Schritt, Datei-Zustand — GA ist v1-Referenzimplementierung.

### 14.3 v1-Default: Zustand & Ablauf (GitHub, vorläufig)

**Lokal:** Arbeitsverzeichnis `out/` (oder `--out-dir`); `plan-round` / `run-shard` / `merge-round` lesen und schreiben dort. Runde k+1 startet mit demselben `out/`-Baum.

**GitHub Actions (empfohlen für v1):**

1. **Szenario** bleibt im Repo unter `ci/scenarios/<name>.json` (versioniert mit `space_version` im JSON).
2. Pro Workflow-Run: Eingabe `scenario`, `round_index` (0, 1, …), optional `prior_workflow_run_id`, `archive_fallback` (Default **true**, §10.2), `auto_chain` (Default **true**), `chain_max_rounds` (Default **50**). `scenario_slug` aus Szenario-JSON. Permissions: `contents: read`, `actions: read`; Merge zusätzlich `actions: write`. Fehlt `prior_workflow_run_id` und `archive_fallback=true`, sucht der Workflow das Archiv (§10.2).
3. **Runde 0 / k>0:** Job `prepare-data` materialisiert das Szenario-Dataset (Checkout; bei `external/…` Fetch + Cut-Artifact). `plan-round` schreibt `round-<k>/plan.json` mit `n_regions` und Region-Specs. Matrix: **`n_regions` Jobs** aus `plan.json` (Cap `max_regions`, G7), `strategy.fail-fast: false`. Job `i`: `run-shard --shard-index=i`. `run-shard` bleibt für manuelle/größere Matrizen No-Op-fähig: bei `i >= n_regions` Exit 0, `trials.csv` mit Header aber 0 Datenzeilen, dazu `shard_meta.json` mit `{"shard_index":i,"status":"noop","reason":"index>=n_regions"}`; Merge wertet nur `0..n_regions` aus.
4. Jeder Shard: Download `eval-toolchain-*` + `pareo-*` (§10.1, außer Mock) und ggf. `pareo-data-<data_sha>`, dann `pareo run-shard` → Artefakt `trials-round-<k>-shard-<i>.csv`.
5. **Merge:** lädt Shard-CSVs + bei `k>0` Prior-State (§10.2: `pareo-state-round-<k-1>` oder gesuchtes `pareo-archive-<scenario_slug>`); `merge-round` schreibt `round-<k>/…`, aktualisiert `global/`; setzt `stop_recommended` / `stop_reasons`; Upload **`pareo-state-round-<k>`** und **`pareo-archive-<scenario_slug>`** (v1-Pflicht).
6. **Runde k+1:** bei `auto_chain=true` dispatcht der Merge nach den Uploads selbst `round_index=k+1` und `prior_workflow_run_id=<aktueller Run>`, sofern alle Shards erfolgreich waren, `stop_recommended=false` und die Kappe `chain_max_rounds` noch nicht erreicht ist. Sonst kein Dispatch. Manuelles Fortsetzen bleibt möglich; Archive-Fallback wenn `archive_fallback=true`. Bei `stop_recommended=true` nur mit explizitem Override fortsetzen.

**Operator-Checkliste (G23):** Auto-Chain setzt `round_index` und `prior_workflow_run_id` selbst. Beim manuellen Fortsetzen: `round_index` monoton und `== last_round_index + 1` (außer explizitem Recover-Pfad); `scenario_slug` unverändert; `prior_workflow_run_id` = letzter **Merge-grüner** Run; Szenario-`space_version`/`dataset_fingerprint` passen zum geladenen Archiv; `stop_recommended` gelesen. Kette abbrechen: laufenden Run und bereits wartende Folgerunde abbrechen. **Harte Validierung im Merge:** Abweichungen führen zum Abbruch, nicht zur Warnung.

**Mehrere Runden in Actions (Status):** Auto-Chain ist umgesetzt (§16.9). `pareo-round.yml` und `pareo-mock.yml` führen pro Workflow-Run genau **eine** Runde aus (`round_index` ist Input; Jobs `plan` → Matrix-`shard` → `merge`). Danach kann der Merge die Folgerunde als neuen Run dispatchen. Mehrere Runden in einem Prozess gibt es lokal über `pareo run-local --rounds N`. `scripts/run_until_stop.sh` bleibt der externe Fallback und setzt `auto_chain=false`. Ein Loop innerhalb eines Actions-Jobs wäre möglich, verliert aber die parallele Shard-Matrix und unterliegt der 6-h-Grenze für die gesamte Rundenkette.

**Nicht v1:** Automatisches Committen von `out/` auf einen Bot-Branch; mehrere Runden in einem Workflow-Run. Auto-Chain über `workflow_dispatch` aus dem Merge ist der Produktionsweg (§16.9).

```mermaid
sequenceDiagram
    participant Dev as Entwickler
    participant GH as GitHub Actions
    participant Sh as Shard Jobs
    participant Mg as Merge Job
    participant Art as Artefakte

    Dev->>GH: workflow_dispatch scenario, round_index=0
    GH->>GH: plan-round (Runde 0)
    loop n_regions Shards
        GH->>Sh: run-shard region i
        Sh->>Art: trials-round-0-shard-i.csv
    end
    Sh-->>Mg: needs alle Shards
    Mg->>Mg: merge-round k=0
    Mg->>Art: pareo-state-round-0 global + next_regions.json
    Mg->>GH: auto_chain dispatch round_index=1, prior_run_id=aktueller Run
    GH->>Art: download state-round-0 oder pareo-archive-scenario_slug
    GH->>Sh: run-shard aus next_regions.json
    Sh->>Art: trials-round-1-shard-i.csv
    Mg->>Mg: merge-round k=1
    Mg->>Art: pareo-state-round-1
```

**Fall-back (G12):** Fehlt das State-Bundle, liefert **`pareo-archive-<scenario_slug>`** oder lokales **`global/archive.csv`** weiterhin Merge/Plan — ohne `next_regions.json` aus dem Bundle: `plan-round --recover-from-archive` (Regionen wie Kaltstart auf Archiv, FPS §6.1). **Warnung** in stdout + `merge_meta.json` (`recovered_state=true`, `recovered_from=archive`). Merge mit vollem State-Bundle: `recovered_from=state`. Ohne State **und** ohne Archiv: **Abbruch**.

### 14.5 Dataset-Fingerprint & Lauf-Identität (G14)

**Entscheidung:** eine Definition für Hash, Archiv und Front.

```text
dataset_fingerprint = {data_repo_sha | content_sha256} : {normalized_rel_path} [: {dataset_id}]
```

| Umgebung | Linker Teil |
|----------|-------------|
| GA / lokal mit Git-Data-Repo | Commit-SHA des ausgecheckten Data-Refs (`data_ref`) |
| Lokal ohne Git | SHA-256 über die konkret gelesene Datei bzw. den Cut |
| Mock (`MOCK_EVAL=1`) | `mock:{scenario_slug}` (Default-ZDT1) bzw. `mock:{scenario_slug}:{mock_model}` bei `eval.mock_model=multimodal`, optional `:{dataset_id}` |

- Optional `dataset_id` aus dem Szenario hängt hinten an. Der relative Pfad bleibt im String, ist allein aber **nicht** ausreichend.
- Fließt in **`param_hash`** und jede `trials.csv`-Zeile.
- **`run_id`:** UUID pro `plan-round`/Workflow-Dispatch; alle Trials einer Runde teilen `run_id` + `round_index`. Lokal erzeugt `run-local --rounds N` pro Runde eine neue `run_id`. `next_regions.json` trägt keine `run_id` in die Folgerunde weiter.
- Archiv-Merge gleicher `param_hash` nur bei gleichem `dataset_fingerprint` und `space_version`. Fingerprint-, `fixed`- oder `eval_identity`-Wechsel bei bestehendem Archiv → **Abbruch** in `validate-space` / Merge, außer neuem `out/` bzw. neuem `scenario_slug`.
- **Kumulative Front über Datensätze:** Die kumulierte Pareto-Front mischt **implizit** verschiedene Datensätze, solange deren `param_hash` unterschiedlich ist (durch `dataset_fingerprint` getrennt). Die Front ist daher nicht mehr als „eine Front für ein Dataset" interpretierbar, sondern als über alle gelaufenen Datensätze hinweg. Pro-Dataset-Fronts erfordern separate `out/`-Bäume oder Szenarien (v2).

### 14.6 Eval-Vertrag (v1)

- **G26 geschlossen (kein Pareo-Gap):** Pareo ist auf **beliebige Evals** anwendbar. Vertrag ist nur: das konfigurierte Binary wird pro Trial mit der aufgelösten Parametrisierung gestartet und schreibt eine CSV mit den zwei deklarierten Objective-Spalten. Ob das Eval intern sucht, mehrere Seeds mittelt oder eine unsinnige Kennzahl liefert, ist Verantwortung des Anwenders; Pareo fängt das nicht ab und prüft keine Eval-Argumente auf Suchmodi. „Ein Trial = ein Pareo-Subprozessaufruf" ist die mechanische Struktur, keine Garantie über das Verhalten innerhalb des Evals.
- **Frühere v1.1-Prüfung entfernt:** `eval.invocation` (`mode`, `calls_per_trial`, `forbidden_args`) und `eval.forbidden_args` sind kein Szenario-Schema mehr. Alte Szenarien/Dashboard-Ausgaben mit diesen Feldern bleiben ladbar; die Felder werden ignoriert.
- **Dashboard-Stand Seeds/Aggregation:** Der Writer in `sdo-eval` schreibt v2: `{seed}` in `eval.args`, `--n-repeats 1`, `eval.n_repeats=K`, `repeat_rows=per_seed`, `source=pareo`. Legacy `source=eval` bleibt für Bestandszenarien. **v2 (Entscheidung A, §16):** Pareo kontrolliert die Modell-Seeds pro Einzellauf und aggregiert die Seed-Zeilen selbst sense-aware. Das ist v2, nicht Teil von G26.
- **Was Pareo trotzdem prüft:** Nur die deklarierte Schnittstelle — Schema, Hash-Felder, Timing, Objective-Namen gegen `eval.csv_columns`, CSV-Existenz und auswertbare Zielwerte. Ist `dataset.rel_path` gesetzt und kein Mock aktiv, müssen `validate-space` und `run-shard` die Datei unter `--data-dir` finden. `validate-space` prüft **keine** Eval-Args und warnt nicht über eine fehlende `eval.invocation`. Optional fährt `validate-space --probe` einen Mini-Eval; ohne Probe: fehlende Spalte im ersten Shard → `invalid_metric`; `validate-space` warnt, wenn `eval.csv_columns` fehlt.
- **Zielspalten:** beide `objectives` verschieden, `sense ∈ {min, max}`. Deklarierte Spalten müssen die Objective-Namen enthalten.
- **Nicht-auswertbare KPI-Werte:** NaN, Inf oder fehlende Zielwerte bei Exit 0 → `status=invalid_metric` (kein Pareto/HV-Eintrag), Grund in `error_reason`. Kein Ersatzwert, kein stilles Ignorieren.
- **CSV-Fehlerklassifikation (P3-6):** `eval_error` sind Prozess-/Datei-/Syntaxfehler: Spawn-Fehler, Exit-Code ≠ 0, CSV fehlt, CSV kann nicht geöffnet werden, Header-/Datensatz-Syntax- oder I/O-Fehler des CSV-Readers. `invalid_metric` ist eine lesbare CSV nach Exit 0 mit verletztem Metrikvertrag: fehlende Objective-Spalte, leere CSV, Zeilenanzahl passt nicht zu `eval.repeat_rows` (Legacy: `aggregated` = genau 1 Zeile; `per_seed` mit `n_repeats>1` = mehr als 1 Zeile), nicht-numerische/fehlende/NaN/Inf-Werte oder Aggregationsfehler. Beide Status zählen nicht zu Pareto/HV/`n_trials`.
- **`eval.repeat_rows`-Mismatch:** Szenario deklariert `per_seed` oder `aggregated` (§5.2). Im Legacy-Pfad (`source=eval`): mehrere Zeilen bei `aggregated` oder genau eine Zeile bei `per_seed` mit mehreren erwarteten Seeds → `invalid_metric` (Schema-Mismatch), nicht stiller Erfolg. Im v2-Pfad (`source=pareo`) muss **jede Seed-CSV genau eine Zeile** liefern; Abweichung → `invalid_metric` mit Seed-Bezug, keine Teilaggregation (§16.4).
- **Exit-Code ≠ 0** → `eval_error`; `error_reason` enthält den Exit-Code und die erste Stderr-Zeile, falls vorhanden.
- **Subprozess überschreitet `eval_timing.trial_timeout_s`** (oder CLI-Äquivalent) → `timeout` (kein Pareto-Eintrag).
- **GA-Job-Limit ohne Pareo-internes Abfangen** → laufender Trial kann `timeout` werden; geplanter Shard-Umfang soll `shard_wall_budget_s` einhalten (§5.4), damit der Job **vor** dem Workflow-Limit regulär endet.
- **Kein CSV-Metadatum nötig:** Weder `eval_mode` noch eine Invocation-Deklaration werden verlangt oder ausgewertet.

---

## 15. Erste Meilensteine

- [x] Repo `pareo` anlegen
- [x] `KONZEPT.md` + `AGENTS.md` schreiben / verfeinern
- [x] Rust-Grundgerüst: `Cargo.toml`, CLI-Subcommands, Config/Szenario-JSON
- [x] `space.rs`: SearchSpec, **log₂**-Default, `log_base`, Validator, Hash
- [x] `region_geom.rs`: FPS, Trust-Box, Projektion
- [x] `moo.rs`: 2D-Pareto-Filter
- [x] `mock_eval.rs` + Kern-Tests ohne SDOstream
- [x] `eval_client.rs`: Subprozess, CSV-Parsing
- [x] `orchestrator.rs`: Merge, kumulative Front, `next_regions.json`
- [x] `stop.rs`: Stopp-Policies
- [x] Lokaler Mock-End-to-End (`plan/run/merge` ohne GA) als Gate vor GA-Workflow
- [x] Optional Eval-Rauchtest
- [x] GitHub-Actions-Workflow + Szenario-Beispiel (§10.1 Toolchain, §10.2 State + `pareo-archive-<scenario_slug>`, §14.3)
- [x] Mock-Benchmark + Score-Ablations + `moo` ε-Tests (G17, G20-Gate vor erstem Eval-GA, §14.7)
- [x] Dashboard-Erweiterung in `sdo-eval` (`#pareo`, Remote-only, schreibt nach `pareo/ci/scenarios/`)
- [x] v1.1: `validate-space --probe`, `trials_per_shard_mode=auto` (Archiv-`p95`), `fill_regions`, `hv_patience`/`hv_eps`-Semantik, `scale_delta`-Warnung, `run_id` pro Runde, `scripts/run_until_stop.sh` (G23), Toolchain-Cache (G25)
- [x] v1.1: Shard-Sampler `lhs|sobol|nsga2|smsemoa|auto` + `sampler_threshold` (G19, Mock-Benchmark), optionales `pareto.epsilon_auto` (G17); G26 geschlossen (beliebige Evals, keine `eval.invocation`-/Arg-Prüfung)
- [x] v2 (Pareo-Kern): Seed-Hoheit **A** umgesetzt (§16): `{seed}`-Platzhalter, K Subprozesse pro Trial, `source=pareo` + `per_objective`, Provenance/Hash, Validierung, Mock/Tests
- [x] v2 (Dashboard `sdo-eval`): `#pareo` schreibt v2-Szenarien (`{seed}`, `source=pareo`, `per_seed`, `per_objective`) und entfernt Legacy-`eval.invocation`. Meta-Flags, Token-Dispatch und `#pareo-report` sind vorhanden
- [x] v2: Auto-Chain in GitHub Actions (§16.9): ein Run pro Runde, Merge dispatcht die Folgerunde bis `stop_recommended`
- [x] v2: G4/`split` (§16.10), G13-Rollback
- [ ] v2 (optional/später): Single-Job-Loop in Actions (§16.9 B), G18/G17/G12/G25, CI-Trial-Drilldown ohne Seed-Reports

---

## 16. v2: Seed-Hoheit, Aggregation und Multi-Round-Betrieb

### 16.0 Beschluss und Einordnung

**Entscheidung A ist gesetzt** (Nutzerentscheidung, empfohlen): Ein Pareo-Trial = eine Parametrisierung × `K` von Pareo gewählte Modell-Seeds. Pareo startet **pro Seed einen Eval-Subprozess**, übergibt den Seed explizit über einen Platzhalter in `eval.args` und aggregiert die `K` Einzelzeilen selbst sense-aware (§5.2). Das Eval bleibt Blackbox im Sinne von G26; Pareo prüft keine Eval-internen Argumente.

**Warum A als erster v2-Schritt:** generisch für beliebige Evals (kein Sondervertrag für `sdo-eval`), keine Änderung an der Eval-Ausgabe nötig, Seed-Politik und Aggregation sind vollständig in Pareo reproduzierbar und hashbar. Preis: `K` Prozessstarts inkl. Laden/Report pro Seed. Das ist akzeptiert; bei sehr schnellen Evals kann später **Variante B** (ein Prozess mit expliziter Seed-Liste, z. B. `sdo-eval --seeds 11,23,47` + `per_seed.csv`) als optionale Effizienzstufe ergänzt werden. B ist **kein** Bestandteil des ersten v2-Schnitts.

**Umsetzungsstand (Pareo):** Die Detailentscheidungen zu A sind im Pareo-Kern umgesetzt (§16.1–§16.7): Schema/Validierung, `K` Seed-Subprozesse mit Restbudget und strikter Gruppenfehlersemantik, sense-aware Aggregation pro Objective, `seed-<s>`-Unterordner, `eval_seeds`-Provenance, `eval_identity`-Signatur und Mock/Tests. Der Legacy-Pfad `source=eval` bleibt unverändert. Auto-Chain in Actions ist umgesetzt (§16.9). Der Dashboard-Writer in `sdo-eval` schreibt v2 (§16.8). Meta-Flags, Token-Dispatch und `#pareo-report` sind in `sdo-eval` vorhanden. Rest dort: CI-Trial-Drilldown ohne Seed-Reports.

### 16.1 Schema: Seed-Übergabe und Anzahl Seeds

| Feld | Empfehlung | Bedeutung |
|------|------------|-----------|
| `eval.args` | **`{seed}`-Platzhalter** (Empfehlung) | Wird pro Subprozess durch den konkreten Seed ersetzt. `{out_dir}` und Parameter-Platzhalter bleiben wie bisher. Beispiel: `["--flat-summary", "--seed", "{seed}", "--n-repeats", "1", "--file", "…"]`. |
| `eval.n_repeats` | **als `K` wiederverwenden** (Empfehlung) | Anzahl Modell-Seeds pro Pareo-Trial; Default `1`. Bei `source=pareo` sind das `K` Pareo-Subprozesse mit je einem Seed, nicht `K` Wiederholungen innerhalb eines Eval-Aufrufs. |
| `eval.seed_base` | **neu, `u64`, Default `0`** (Empfehlung) | Startwert des gemeinsamen Seed-Blocks (§16.2). |
| `eval.repeat_rows` | **bei `source=pareo` `per_seed`** (Empfehlung) | Jeder Seed-Subprozess liefert genau **eine** Datenzeile; Pareo sammelt `K` Zeilen. `aggregated` mit `source=pareo` ist Validierungsfehler (außer ggf. `K=1`-Sonderfall, siehe unten). |

**Optionen zur Seed-Übergabe:**

1. **`{seed}`-Platzhalter in `eval.args` (empfohlen):** explizit, funktioniert mit jedem Eval, das einen Seed-Flag hat; kein Raten von Flag-Namen. `validate-space` verlangt bei `source=pareo` mindestens ein `{seed}` in `eval.args` (Fehler, kein Auto-Append).
2. Automatisch `--seed` anhängen: verworfen — binärspezifisch, widerspricht dem G26-Grundsatz „keine Arg-Polizei“, kollidiert mit Evals ohne `--seed`.
3. Seed über Umgebungsvariable (z. B. `PAREO_SEED`): als zusätzlicher Komfort möglich, aber weniger sichtbar/reproduzierbar als `eval.args`; nicht nötig.

**Optionen zu `K`:**

1. **`eval.n_repeats` als `K` (empfohlen):** bereits im Schema und in `eval_identity`; minimale Szenario-Änderung. Missverständnisrisiko wird durch Doku/Validierung („bei `source=pareo`: Anzahl Subprozesse“) aufgefangen.
2. Neues Feld `eval.n_seeds`: semantisch sauberer, aber doppelt zu `n_repeats` und mehr Migrationsfläche. Später denkbar, wenn `n_repeats` im Eval-Aufruf selbst noch gebraucht wird.

**Pflicht-/Fehlerregeln (Vorschlag):**
- `source=pareo` und `{seed}` fehlt in `eval.args` → Validierungsfehler.
- `source=pareo` und `eval.repeat_rows=aggregated` (oder fehlend) → Validierungsfehler; `per_seed` ist Pflicht. Bei `K=1` bleibt die Regel empfehlenswert, um den Modus eindeutig zu halten; `identity` mit `K=1` kann als Passthrough erlaubt sein (Warnung), mit `K>1` Fehler (§16.3).
- `source=eval` (Legacy): unverändert; `{seed}` ist dort nicht erforderlich und wird nicht besonders behandelt. Alte Szenarien bleiben gültig.

### 16.2 Seed-Schedule

**Empfehlung:** gemeinsamer, zusammenhängender Seed-Block `seed_base, seed_base+1, …, seed_base+K-1` für **alle** Trials eines Szenarios (Common Random Numbers). Das entspricht exakt dem heutigen `sdo-eval`-Verhalten `--seed S --n-repeats K` und macht Vergleiche zwischen Parametern/Regionen varianzärmer; `scenario_seed` bleibt ausschließlich Proposal-RNG und wird nicht mit Eval-Seeds vermischt.

| Option | Beschreibung | Bewertung |
|--------|--------------|-----------|
| **Gemeinsamer Block (empfohlen)** | Alle Trials nutzen dieselben `K` Seeds ab `eval.seed_base`. | Deterministisch, CRN, kompatibel zum bisherigen Eval-Verhalten, einfach zu loggen und zu hashen. |
| Pro Parameter abgeleitet (`hash(scenario_seed, space_version, param_hash, i)`) | Jeder Parameterkandidat bekommt eigene, pseudo-zufällige Seeds. | Reduziert Kopplung an gemeinsame Seeds, verliert aber CRN; als optionaler Modus `eval.seed_schedule: per_param` später möglich. |
| Pro Trial zufällig aus Proposal-RNG | Seeds hängen von Shard-/Trial-RNG ab. | Nicht reproduzierbar über Resume/Dedup/Shard-Reihenfolge; für v2 verworfen. |

Der effektive Seed-Block wird pro Trial als `eval_seeds` geloggt (§16.5) und in `eval_identity` abgebildet (§16.6). Wrapping von `u64` ist definiert (`wrapping_add`), in der Praxis irrelevant.

### 16.3 CSV, Aggregation und Sense

- **Rohdaten pro Trial:** `K` Subprozesse, jeder mit eigenem Arbeitsverzeichnis; jeder muss genau **eine** Datenzeile in der deklarierten CSV liefern. Pareo sammelt `K` Zeilen und aggregiert sie **einmal** sense-aware über `repeat_aggregation.per_objective` (Fallback `repeat_agg`).
- **Deklaration:** `eval.repeat_rows=per_seed` bedeutet in v2 „eine Zeile pro Seed-Subprozess“; Pareo führt die `K` Zeilen zur Trial-Zeile zusammen. `repeat_aggregation.source=pareo`.
- **Empfohlene Szenario-Konfiguration** (Dashboard-kompatibles Verhalten: Qualität Median, `elapsed_s` Mittel):

```json
"eval": {
  "args": ["--flat-summary", "--seed", "{seed}", "--n-repeats", "1", "--file", "..."],
  "n_repeats": 5,
  "seed_base": 0,
  "repeat_rows": "per_seed"
},
"repeat_aggregation": {
  "source": "pareo",
  "repeat_agg": "median",
  "repeat_agg_param": 0.5,
  "per_objective": {
    "h_ami": {"repeat_agg": "penalized-median", "repeat_agg_param": 0.0},
    "elapsed_s": {"repeat_agg": "mean", "repeat_agg_param": 0.0}
  }
}
```

  (`penalized-median` mit Parameter `0.0` ist der Median; der Parameter bleibt für spätere Strafvarianten explizit. Die `sdo-eval`-Spalte `elapsed_s` ist die Seed-Mittel-Laufzeit des Evals, unabhängig von Pareos eigener Walltime.)

- **Validierung:**
  - `source=pareo` + effektiver Aggregator `identity`/`eval` + `K>1` → **Fehler** (keine Aggregation). Bei `K=1` ist Passthrough möglich, aber mit Warnung, dass `source=pareo` ohne Aggregator läuft.
  - `source=pareo` + `repeat_rows=aggregated` → **Fehler** (siehe §16.1).
  - `per_objective`: unbekannter Objective-Name → Warnung; Qualitätsziel typischerweise Median/`penalized-median`, `elapsed_s` → `mean`. Warnung, wenn ein Objective `elapsed_s` heißt und der effektive Aggregator nicht `mean` ist.
  - `pareto.epsilon=[0,0]` mit aktiver Aggregation → bestehende Warnung (§5.2) bleibt.
- **Parser-Anpassung:** `parse_eval_csv` prüft künftig pro Subprozess genau eine Zeile (bei `per_seed`); die frühere Regel „`per_seed` + `n_repeats>1` + nur eine Zeile = Fehler“ entfällt auf Subprozess-Ebene und wird durch die Orchestrierung ersetzt: `K` erfolgreiche Subprozesse müssen `K` Zeilen liefern. Zeilen-Mismatch in einem Subprozess → `invalid_metric` für den ganzen Trial (§16.4).
- **Kompatibilität mit `sdo-eval --repeat-agg`:** Die vier `sdo-eval`-Aggregatoren sind in Pareo **1:1 verfügbar**: `penalized-median`, `mean-std`, `cvar`, `lower-bound`. Formeln und Parameterdefaults entsprechen `sdo-eval` (`penalized-median` 0.0, `mean-std` 0.5, `cvar` 0.25, `lower-bound` 1.0); bei `sense: min` wird zusätzlich der Sense-Flip aus §5.2 angewandt (`sdo-eval` rechnet nur „höher ist besser“). Pareo validiert künftig wie `sdo-eval`: Parameter endlich und ≥ 0, bei `cvar` zusätzlich `(0, 1]`. Zusätzlich zu den vier Operatoren kennt Pareo `median`, `mean`, `min`, `max`, `best`, `worst` (sowie `identity`/`eval` als Passthrough, unzulässig bei `K>1`).
  - **Wichtig für Parität:** `sdo-eval --repeat-agg` steuert nur Such-Ranking/`kpi.csv`; `summary.csv` liefert weiterhin Seed-Median (Qualität) und Seed-Mittel (`elapsed_s`). Für exakt dieses bisherige Verhalten wählt man in Pareo `median` bzw. `penalized-median` mit Parameter `0.0` und für `elapsed_s` `mean`. Achtung Parameterdefault: `sdo-eval` nutzt operator-spezifische Defaults (`penalized-median` 0.0, `mean-std` 0.5, `cvar` 0.25, `lower-bound` 1.0), Pareos generischer Default ist `repeat_agg_param=0.5`. Empfehlung: in `per_objective` den Parameter immer explizit angeben; optional können die operator-spezifischen Defaults aus `sdo-eval` übernommen werden (dann ist z. B. `penalized-median` ohne Parameter der Median).
  - **Keine Teil-/Imputationssemantik:** `sdo-eval` kann fehlende/abgebrochene Repeats für Such-Bounds padden/prunen; Pareo v2 aggregiert nur vollständige `K` Seed-Zeilen (ein fehlender/fehlerhafter Seed ⇒ ganzer Trial fehlerhaft, §16.4). Bei vollständigen `K` Seeds sind die Formeln identisch.
- **Kompatibilität:** `source=eval` bleibt unverändert (ein Subprozess, eine aggregierte Zeile, Passthrough); `source=pareo` mit `K=1` ist funktional gleichwertig, aber eigener Modus.

### 16.4 Timeout, Fehler und Teilaggregation

**Empfehlung: strikte Gruppe, keine Teilaggregation.** `eval_timing.trial_timeout_s` gilt als **Gesamtbudget für alle `K` Seed-Aufrufe** eines Trials. Vor jedem Seed wird das Restbudget bestimmt und dem Subprozess als Timeout übergeben; ist es aufgebraucht, wird abgebrochen.

| Ereignis eines Seeds | Status des gesamten Trials | Umgang |
|----------------------|----------------------------|--------|
| Timeout (Restbudget überschritten) | `timeout` | laufendes Kind beenden, keine weiteren Seeds, kein Pareto-Eintrag |
| Exit-Code ≠ 0, CSV fehlt/unlesbar/CSV-Syntaxfehler | `eval_error` | `error_reason` enthält Seed-Index/Seed und Ursache |
| Exit 0, Zielspalte fehlt, Zeilen-Mismatch, NaN/Inf | `invalid_metric` | `error_reason` mit Seed-Bezug; keine Aggregation aus Teilmenge |
| alle `K` Seeds ok | `ok` | `K` Zeilen sense-aware aggregieren |

- **Keine Teilaggregation, kein Ersatzwert, kein Retry** in v2 (Retries pro Seed wären eine spätere Option).
- **`elapsed_s` in `trials.csv`:** Gesamt-Walltime der Seed-Gruppe (Summe der sequentiellen Subprozesszeiten inkl. Start-Overhead), nicht nur eines Seeds. Das ist die Budget-/`p95`-Basis für `trials_per_shard`. Heißt ein Objective `elapsed_s`, steht Pareos Walltime weiterhin in `pareo_elapsed_s`; die Objective-Spalte `elapsed_s` wird aus den Eval-Zeilen aggregiert (z. B. `mean`).
- **Planung:** `expected_trial_elapsed_s`, `trial_elapsed_upper_s` und Archiv-`p95(elapsed_s)` beziehen sich ab v2 auf die **gesamte Seed-Gruppe** (≈ `K` × Einzel-Eval). `trial_timeout_s` muss entsprechend oberhalb der typischen Gruppenlaufzeit liegen. Alternative „Timeout pro Seed = `trial_timeout_s / K`“ ist verworfen, weil sie langsame Seeds unnötig bestraft und das Gruppenbudget nicht garantiert.
- **Fehlerdiagnose:** `error_reason` sollte `seed=<s>` (und bei Schedule ggf. Index) nennen, damit Shard-Logs die Ursache zuordnen können.

### 16.5 Arbeitsverzeichnisse, Provenance und Artefakte

- **Verzeichnisse:** pro Trial und Seed ein eigener Unterordner, z. B. `round-<k>/shard-<i>/trial-<t>/seed-<s>/`. `{out_dir}` zeigt für jeden Subprozess auf seinen Seed-Unterordner, damit Evals ihre `summary.csv`/Reports nicht überschreiben. Empfehlung: `seed-<s>` (konkreter Seed) statt `seed-<j>` (Index), da der Seed eindeutig und im Pfad selbstdokumentierend ist; bei späteren Schedules mit nicht-kontiguierlichen Seeds bleibt der Pfad stabil.
- **Provenance in `trials.csv`:** neue Spalte `eval_seeds` mit der für diesen Trial verwendeten Seed-Liste, z. B. `0;1;2;3;4` (Semikolon vermeidet CSV-Quoting). Zusätzlich empfohlen (optional): `eval_seed_base`/`n_eval_seeds` nur falls Schedule nicht aus der Liste ableitbar; die Liste selbst ist die Wahrheit. `eval_seeds` ist auch bei Fehlern/Timeouts gefüllt (die versuchte Gruppe).
- **Rohdaten:** pro Seed bleibt die Eval-CSV im Seed-Unterordner lokal und auf dem Runner. CI-Artefakte (`trials-round-<k>-shard-<i>`, `pareo-plan-<k>`, `pareo-state-round-<k>`) tragen nur den CSV/JSON-Vertrag; Seed-Reports gehen nicht nach GitHub. Ein zusätzliches GA-Artefakt für Roh-CSVs oder `run.json` ist nicht v2-Pflicht; falls ein späterer Bericht sie braucht, später opt-in.
- **Dedup/Hash:** `param_hash` bleibt parameter-/dataset-basiert; Seed-Schedule und Aggregation stecken in `eval_identity` (§16.6), damit gleiche Parameter mit anderer Seed-Politik nicht als identisch gelten.

### 16.6 `eval_identity` und Archiv-Kompatibilität

**Empfehlung:** Für `source=eval` die heutige Hash-Bildung **unverändert** lassen (Bestandsarchive bleiben gültig). Für `source=pareo` zusätzlich in `eval_identity` aufnehmen:

- `seed_mode=pareo` (Modus-Tag),
- `eval.seed_base`,
- `K` (`eval.n_repeats`, bereits vorhandener Schlüssel; bei `source=pareo` explizit),
- `eval.seed_schedule` (aktuell `common`),
- effektive Aggregatoren inkl. Parameter pro Objective, kanonisch sortiert und mit Präfix (z. B. `pareo_agg_h_ami=penalized-median:0.0`), damit sie nicht mit Nutzer-`eval.identity`-Schlüsseln kollidieren.

| Option | Bewertung |
|--------|-----------|
| **Nur bei `source=pareo` erweitern (empfohlen)** | Keine Hash-Änderung für `source=eval`; v2-Archive sind von eval-aggregierten Archiven und von anderer Aggregation getrennt. |
| Immer `source`/Seed-Infos einrechnen | Würde bestehende `source=eval`-Archive invalidieren; verworfen. |
| Aggregation nicht hashen | Verschiedene Aggregatoren würden fälschlich als gleiche Läufe gelten; verworfen. |

Wechselt ein Szenario von `source=eval` auf `source=pareo` (oder umgekehrt), ändert sich `eval_identity`; der bestehende Archiv-Guard (§14.5) bricht bei vorhandenem `out/`/Archiv ab, bis ein neues `out/` bzw. neuer `scenario_slug` verwendet wird. Das ist gewollt (keine Vermischung der Aggregationssemantik).

### 16.7 Mock und Tests

- **Mock:** `MockEvalBackend` führt pro Seed einen deterministischen Lauf aus und schreibt pro Seed eine CSV. Empfehlung: ZDT1-Wert bleibt für `K=1, seed_base=0` exakt wie bisher (bestehende Tests bleiben stabil); für Seed-Varianten wird ein deterministischer, dokumentierter Seed-Term (z. B. kleine, seed-abhängige Verschiebung) aktiviert, damit Aggregatoren (`median`, `mean`, `penalized-median`, `min/max`, Sense-Flip) im E2E-Test unterscheidbar sind. Keine Zufallsquelle ohne Seed.
- **Neue/angepasste Tests:**
  - `{seed}`-Substitution in `eval.args`, `{out_dir}` zeigt auf Seed-Unterordner; pro Seed ein Subprozess.
  - `K` Einzel-CSVs → sense-aware Aggregation pro Objective (`per_objective` mit Median/Mean); `identity`/`eval` + `K>1` Validierungsfehler.
  - Fail-fast: Timeout/Exit-Fehler/invalid_metric eines Seeds ⇒ ganzer Trial mit Status, keine Teilaggregation, Folge-Seeds nicht gestartet; `error_reason` enthält Seed.
  - Budget: Restbudget wird übergeben; Gesamt-`elapsed_s` = Gruppenwalltime.
  - `eval_identity`: `source=eval`-Hashes bleiben wie in Bestandstests; `source=pareo` unterscheidet `K`, `seed_base`, Aggregatoren.
  - Provenance: `eval_seeds` in `trials.csv`; Fehlerfall gefüllt.
  - Mock-E2E mit `K>1` und `source=pareo`.
  - `tests/eval_subprocess.rs` an Per-Seed-Schleife/Parser anpassen; alte `source=eval`-Tests bleiben grün.

### 16.8 Dashboard v2 (`sdo-eval`, `#pareo`)

**Status:** Writer umgesetzt. Neue Szenarien aus dem Dashboard sind v2: `eval.args` mit `--seed {seed}` und `--n-repeats 1`, `eval.n_repeats=K`, `eval.seed_base`, `eval.repeat_rows=per_seed`, `repeat_aggregation.source=pareo`, `per_objective` (Qualität `penalized-median` mit Parameter `0.0`, `elapsed_s` → `mean`). Kein `eval.invocation`-Feld. `eval.csv` bleibt `summary.csv`.

- **Parität:** Qualitäts-KPIs bleiben Median über Seeds, `elapsed_s` bleibt Mittel — identisch zur heutigen `sdo-eval`-`summary.csv`-Semantik bei `--n-repeats 1` je Seed, nur die Aggregation über `K` liegt in Pareo.
- **Legacy:** `source=eval` bleibt für Bestandszenarien ladbar.
- Szenario-Slot bleibt unverändert. Der Copy-paste-Aufruf mit `round_index=0` startet die Auto-Chain (§16.9); Einzelrunde braucht `-f auto_chain=false`.
- **Stand `sdo-eval`:** Writer, Trial-Schalter in `eval.args`, Token-Dispatch und `#pareo-report` sind umgesetzt. `log_int` blockiert das Dashboard nicht. Rest: ein CI-Trial öffnet den Eval-Lauf nur mit lokalem `run.json`; Seed-Reports bleiben außerhalb der schlanken Artefakte.

### 16.9 Mehrere Runden innerhalb eines GitHub-Actions-Runs

**Status:** **Auto-Chain umgesetzt.** `pareo-round.yml` und `pareo-mock.yml` führen pro Workflow-Run weiterhin genau eine Runde aus (Jobs `plan` → Matrix-`shards` → `merge`). Nach erfolgreichem Merge und Artifact-Upload kann der Merge-Job die Folgerunde per `workflow_dispatch` starten. Parallel bleibt die Shard-Matrix erhalten; das 6-h-Hosted-Limit gilt weiter pro Job. Mehrere Runden in einem Prozess kann lokal `pareo run-local --rounds N`. `scripts/run_until_stop.sh` bleibt Fallback und setzt `auto_chain=false`.

| Option | Vorgehen | Trade-off |
|--------|----------|-----------|
| **A – Ein Workflow-Run pro Runde plus Auto-Chain (Produktion)** | `pareo-round.yml` pro Runde; Merge dispatcht bei `auto_chain=true` die Folgerunde; Shards als parallele Matrix; State/Archiv als Artefakte zwischen Runs. | Maximale Parallelität, 6-h-Hosted-Limit gilt pro Runde/Job, abbrechbar/fortsetzbar, saubere Audit-/Artefaktkette, `prior_workflow_run_id`/Archiv-Fallback. Ein Start reicht bis `stop_recommended`. |
| **B – Ein Job mit lokalem Runden-Loop (optional, später)** | Ein Workflow-Job ruft z. B. `pareo run-local --rounds N --out-dir out` (oder neuen Subcommand) auf; Shards laufen sequentiell im selben Job. | Nur ein Dispatch/Kontext, aber **keine** parallele Shard-Matrix, gesamte Rundenkette gegen die 6-h-Hosted-Grenze; bei langen Läufen ungeeignet. Sinnvoll für Mock-CI, sehr schnelle Evals oder Self-hosted-Runner. |
| C – Matrix über Runden | GitHub-Matrix mit einem Job pro Runde. | Matrix-Jobs haben keine sequentielle Abhängigkeit (Runde k+1 braucht Merge von k); ohne externen Orchestrator/Reusable-Workflow nicht tragfähig. Verworfen. |

**Auto-Chain-Vertrag:** Inputs `auto_chain` (Eval-Workflow Default `true`, Mock Default `false` und nur bei `workflow_dispatch`) und `chain_max_rounds` (Default `50`, Runden 0 bis 49). Dispatch nur wenn Merge und alle Shards erfolgreich, `stop_recommended=false` und `round_index + 1 < chain_max_rounds`. Weitergabe: `scenario`, `round_index+1`, `prior_workflow_run_id`, `archive_fallback`, Eval-Refs, `auto_chain`, `chain_max_rounds`, derselbe Git-Ref. Drei Dispatch-Versuche; danach bleibt die gemergte Runde erhalten und der Merge-Job wird rot. `GITHUB_TOKEN` mit `actions: write` im Merge-Job reicht. Mock-Push/PR ketten nie.

**Empfehlung:** A ist Produktionsdefault. Option B höchstens als explizit opt-in für kleine/schnelle Szenarien oder Self-hosted; dabei müssen pro Runde neues `run_id`, `out/`-Persistenz, `stop_recommended`-Abbruch und Artefakt-Upload erhalten bleiben.

### 16.10 Weitere v2-Bausteine (priorisiert)

| Thema | Status / Richtung |
|-------|-------------------|
| **G4 Kategorien↔Region** | Umgesetzt: `bound_lists` bindet `list`-Werte an die Region; fehlendes Feld bleibt volle Liste. `log_list` bleibt kontinuierlich. Kopplung mit `split`. |
| **`split`-Operator** | Umgesetzt: Success-Region teilt zwei Carry-Slots in zwei Kinder mit neuer Lineage, wenn Listen oder zwei kontinuierliche Anker die Teilung tragen. |
| **G13 Rollback/Replay** | Umgesetzt: manuelles `plan-round --from-round <k>`; kein automatisches HV-Rollback. Replay derselben unvollständigen Runde bleibt unerwünscht (G24). |
| **G18 Multi-Fidelity** | Außerhalb v1: Fidelity-Feld/Rungs (z. B. weniger Seeds `K`, Teilstrom) und MO-ASHA-artige Planung. Überschneidet sich mit Seed-Anzahl als Fidelity-Rung; erst nach stabilem v2-Seed-Modell. |
| **G17 probabilistische Front** | Widerspruch klären: §7.1 sagt „Nicht in v1/v2“ für unsichere/probabilistische Pareto-Menge, die Gap-Tabelle nennt es v2. Empfehlung: nach hinten schieben, bis Bedarf/Kriterien konkret sind; ε-Dominanz und `epsilon_auto` bleiben der v2-Stand. |
| **Per-Dataset-Fronten** | Kumulative Front mischt derzeit Datensätze über `dataset_fingerprint` hinweg. v2-Option: explizite Pro-Dataset-Archive/Fronten oder getrennte Läufe; Default bleibt global, solange Anwender Datasets trennen. |
| **G12 Multi-Run-Artefaktsuche** | Niedrige Prio: Archivsuche über mehrere Runs/Branches per API; v1.1 fester `scenario_slug`-Slot reicht. |
| **G25 Docker-Image** | Optionale Betriebsstufe; Toolchain-Cache ist umgesetzt. |
| **Dashboard-Legacy-Cleanup** | Der Writer schreibt kein `eval.invocation` mehr. Pareo ignoriert das Feld in alten Szenarien weiter. |

**Reihenfolge (Empfehlung):** (1) Seed-Hoheit/Aggregation nach Entscheidung A: Pareo-Kern (§16.1–§16.7) und Dashboard-Writer (§16.8) erledigt; (2) G4 + `split` umgesetzt; (3) G13 umgesetzt; (4) G18/G17 nur bei konkretem Bedarf; (5) optionale Effizienzstufe B (`sdo-eval --seeds` + `per_seed.csv`). Auto-Chain (§16.9 A) ist umgesetzt; der Single-Job-Loop (§16.9 B) bleibt optional. In `sdo-eval` bleibt der CI-Trial-Drilldown ohne Seed-Reports.