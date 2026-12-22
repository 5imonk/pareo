# Konzept: Regions-basierte Pareto-Hyperparametersuche für SDOstreamclust

**Working Name:** `pareo`  
**Ort:** eigenständiges Rust-Repo neben `sdo` und `sdo-eval` (wie `mtree`)  
**Status:** Entwurf (erster Schritt, kein Code geschrieben)

---

## 1. Ziel

Ein eigenständiges Tool, das das bestehende Eval-CLI `sdostream-clust-eval` als **Blackbox-Subprozess** aufruft und eine **mehrstufige, regionsbasierte Pareto-Suche** über den Hyperparameter-Suchraum fährt.

Die Suche optimiert zwei Ziele gleichzeitig:
- **Qualität maximieren** (z. B. `ami` / `h_ami` — später austauschbar)
- **`target_sampling_rate` minimieren** (weniger Observer-Ersatz → weniger Graph-Last)

Das Ergebnis ist keine einzelne beste Konfiguration, sondern eine **Pareto-Front**: alle nicht-dominierten Punkte (kein anderer Punkt ist gleichzeitig besser in Qualität *und* kleiner in `r`).

---

## 2. Ausgangslage

Das Eval-CLI (`sdostream-clust-eval` in `sdo-eval`) hat bereits:
- `target_sampling_rate` (`r`) als Suchraum-Parameter
- Grid, Random, TPE, DE als Suchmodi
- Rangierung nach **einem Skalar** (`--metric`, default `ari`, Ceiling = 1)
- Wiederholungen (`--n-repeats`) und Repeat-Prune
- `search_detail.csv` / `summary.csv` mit `target_sampling_rate`, Qualität und `elapsed_s`

Es fehlt:
- Ein echter Pareto-Ansatz (zwei Ziele, keine Skalarisierung)
- Parallelisierung über GitHub-Actions-Shards in mehreren Runden
- Ein Tool, das Regionen des Suchraums verwaltet und adaptiv auswählt

---

## 3. Kernidee

Statt einer globalen Skalierwertung wird der Suchraum in **regional begrenzte Bälle** (Zentren + Radius) unterteilt. Jeder Ball wird von einem eigenen GitHub-Action-Shard bearbeitet (Modell B). Innerhalb eines Balls erfolgt eine lokale Pareto-Suche. Nach jeder Runde werden die Regionen bewertet (Exploitation: wo war es schon gut? Exploration: wo wurde wenig probiert?). Die nächste Runde konzentriert sich auf vielversprechende Regionen, behält aber einen Anteil an völlig neuen Bällen für Offenheit bei.

**Ablauf pro Runde:**

1. Initialrunde (Runde 0): `x` Ball-Zentren im Suchraum platzieren (Farthest Point Sampling oder ähnlich).
2. Jeder Ball = ein Shard in GitHub Actions. Shard läuft `n` Trials lokal im Ball aus.
3. Merge-Job: alle Shard-Ergebnisse zusammenführen, globale Pareto-Front berechnen, Regionen-Scores bilden.
4. Nächste Runde: Top-`k` Regionen werden wieder ausgewählt; ein fixer Anteil wird durch neue zufällige Bälle ersetzt (Exploration).

---

## 4. Suchraum

- **8–15 kontinuierliche Parameter** (z. B. `target_sampling_rate`, `k`, `x`, `t`, `chi`, `zeta`, `rho`, `neutral_ratio`, `max_weight`, `e`, …).
- Jeder Parameter hat einen definierten Range (min/max), optional log-skaliert.
- Diskrete Parameter (z. B. `batch_mode` ein/aus) sind möglich, aber nicht primär für die Ball-Geometrie relevant.
- Ein Trial = ein vollständiger Aufruf von `sdostream-clust-eval` mit einem festen Parameter-Vektor über ein Datensatz (oder einen Cut davon).

---

## 5. Ziele & Aggregator

Die zwei Zielgrößen kommen **von außen** (CLI oder Dashboard-Maske). Die Methode muss nur wissen, ob jedes Ziel **minimiert oder maximiert** wird; der Name der Metrik ist egal, es ist eine Zahl.

| Ziel | Richtung | Quelle |
|------|----------|--------|
| Qualität (z. B. `ami`, `h_ami`) | maximieren | Aus `search_detail.csv` / `summary.csv` des Eval-CLI |
| `target_sampling_rate` | minimieren | CLI-Parameter, aus Trial-Konfiguration bekannt |

Ein **Aggregator** (bereits über Maske vorgegeben, z. B. Median über Wiederholungen) fasst mehrere Seeds eines Trials zu einem Wert zusammen, bevor die Pareto-Dominanz geprüft wird.

---

## 6. Algorithmen (Möglichkeiten mit Vor- und Nachteilen)

### 6.1 Initialrunde: Bälle im Suchraum platzieren

Es sollen `x` Bälle (Zentren + Radius) den Suchraum gut abdecken, sich wenig überlappen.

| Methode | Funktionsweise | Vorteile | Nachteile |
|---------|----------------|----------|-----------|
| **Farthest Point Sampling (greedy k-Center)** | Startpunkt zufällig, dann iterativ den Punkt wählen, der am weitesten von allen bisherigen Zentren entfernt ist. | Einfach, deterministisch, gute Raumabdeckung, keine Clusterung nötig, funktioniert in hohen Dimensionen (8–15 Dim). | Kann in ungeeigneten Regionen starten (wenn der erste Punkt schlecht ist); keine Gewichtung nach Vorkenntnissen. |
| **k-Means++ auf Zufallsstichprobe** | Erzeuge N zufällige Punkte, clustere mit k-Means++, nimm Clusterzentren als Ball-Zentren. | Passt sich an Dichte des Suchraums an, wenn manche Regionen „wichtiger“ sind. | Benötigt Stichprobe, k-Means in 8–15 Dim. teuer, Zentren können in ungültigen Parameterkombinationen landen. |
| **Latin Hypercube + Clustering** | Gleichmäßige DoE-Stichprobe, dann Clusterzentren. | Sehr gute gleichmäßige Abdeckung, reproduzierbar. | Mehraufwand für DoE, Clusterzentren nicht unbedingt „beste“ Bereiche. |
| **Poisson-Disk-Sampling** | Punkte mit Mindestabstand zueinander, jeder bekommt festen Radius. | Natürliche, wenig überlappende Bälle, einfache Geometrie. | Radius ist global gleich, passt sich nicht an lokale Struktur an; schwierig in hohen Dimensionen. |
| **Voronoi-Tessellation** | Jeder Punkt im Raum gehört zum nächsten Zentrum; Zellen sind automatisch die Subräume. | Jeder Shard bekommt einen disjunkten Subraum, keine Überlappungsprobleme. | Zellen können sehr unregelmäßig sein; schwierig, wenn Suchraum nicht konvex ist. |

**Empfehlung für den Start:** Farthest Point Sampling + Voronoi-Zuordnung. Einfach zu implementieren, gut kontrollierbar, jede Region ist klar einem Shard zugeordnet.

### 6.2 Innerhalb eines Shards: lokale Pareto-Suche im Ball

Jeder Shard arbeitet nur in seinem Ball (alle Parameter werden auf den Ball geclamped).

| Methode | Funktionsweise | Vorteile | Nachteile |
|---------|----------------|----------|-----------|
| **Gieriger Pareto-Filter (Zufall + Filter)** | Erzeuge N zufällige Punkte im Ball, behalte nur nicht-dominierte. | Extrem einfach, kein evolutionärer Overhead, gut für erste Runde, jeder Einzellauf zählt. | Keine gezielte Verbesserung über Generationen, eher Brute Force. |
| **NSGA-II (lokal)** | Populationsbasierte evolutionäre MOO, Non-dominated Sorting + Crowding Distance, eingeschränkt auf Ball. | Klassisch, robust, gut dokumentiert, funktioniert mit kleinen Populationen (20–50). | Benötigt mehrere Generationen; bei sehr teuren Einzelläufen nur wenige Iterationen möglich. |
| **SMS-EMOA (lokal)** | Wie NSGA-II, aber Selektion nach Hypervolume-Beitrag. | Bei 2 Zielen oft effizienter als NSGA-II, konzentriert sich auf nützliche Front-Erweiterung. | Hypervolume-Berechnung bei vielen Punkten etwas teurer (aber für 2 Ziele trivial). |
| **CMA-ES multiobjektiv** | Kovarianz-Matrix-Adaptation, erweitert für MOO. | Sehr gute lokale Konvergenz bei wenigen Evaluierungen. | Komplex zu implementieren, weniger erprobt für reine Pareto-Fronts. |

**Empfehlung für den Start:** Einfacher gieriger Pareto-Filter oder ein minimaler NSGA-II-Kern. Da jeder Einzellauf teuer ist, reichen pro Shard wenige Trials (z. B. 10–30); eine schwere evolutionäre Maschinerie lohnt sich noch nicht.

### 6.3 Regionen-Auswahl für die nächste Runde (Exploitation vs. Exploration)

Nach jeder Runde wird jeder bisherige Ball bewertet. Score = Exploitation + Exploration.

| Komponente | Idee | Vorteil | Nachteil |
|------------|------|---------|----------|
| **Pareto-Dichte** | Anteil nicht-dominierter Punkte in der Region. | Direkte Belohnung guter Regionen. | Kann Regionen bevorzugen, die zufällig viele Punkte hatten. |
| **Hypervolume-Beitrag** | Wie viel trägt die Region zur globalen Pareto-Front bei? | Mathematisch sauberer MOO-Maßstab. | Berechnung aufwendiger, bei 2 Zielen aber machbar. |
| **Qualität bester Punkt** | Max Qualität in der Region (oder Aggregator). | Einfach, direkt interpretierbar. | Ignoriert Varianz und Unsicherheit. |
| **Anzahl Trials (UCB-Exploration)** | Regionen mit wenigen Trials bekommen Bonus (`c * sqrt(ln(N_total)/n_region)`). | Verhindert, dass Regionen zu früh aufgegeben werden. | `c` muss abgestimmt werden. |
| **Radius / Unbedecktheit** | Große, wenig beprobte Bälle bekommen Bonus. | Erzwingt Exploration in weißen Flecken. | Muss mit Ball-Geometrie gekoppelt sein. |

**Empfehlung:** Ein UCB-ähnlicher Score:

```
region_score = mean_quality_region + alpha * std_quality_region / sqrt(n_trials_region) + beta * radius_region
```

- `alpha` steuert Vertrauensbonus (Exploration bei wenigen Daten).
- `beta` steuert Radius-Bonus (große, unerforschte Bälle).
- Ausgewählt werden die Top-`k` Regionen für die nächste Runde; ein fixer Anteil (z. B. 20–30 %) wird durch völlig neue zufällige Bälle ersetzt.

---

## 7. Architektur (Rust, Subprozess, eigenständiges Repo)

```
pareo/   (eigenständiges Repo wie mtree)
├── Cargo.toml
├── KONZEPT.md      # Dieses Konzept
├── AGENTS.md       # Hinweise für Agenten
├── src/
│   ├── main.rs          # CLI: Runde starten, Bälle definieren, Shard-Listen schreiben, Merge
│   ├── space.rs         # Suchraum: 8–15 Parameter, Ranges, Log-Scale, Clamping an Ball
│   ├── balls.rs         # Farthest Point Sampling, Ball-Zentren, Voronoi-Zuordnung
│   ├── region.rs        # Region-Statistik, UCB-Score, Auswahl für nächste Runde
│   ├── moo.rs           # Lokaler Pareto-Kern (NSGA-II minimal oder gieriger Filter)
│   ├── trial.rs         # Trial: params, metrics, status
│   ├── eval_client.rs   # Ruft sdostream-clust-eval als Subprozess auf (Command)
│   │                      parst search_detail.csv / summary.csv für Ergebnisse
│   ├── orchestrator.rs  # Runden-Logik: Bälle → Shards → lokale Suche → Merge → Region-Score
│   └── config.rs        # Konfiguration: n_balls, trials_per_shard, alpha, beta, etc.
├── trials/              # Pro-Trial-Ausgaben (wie im Eval-CLI)
└── out/                 # pareto_front_round-<k>.csv, regions_round-<k>.csv, shard-*.csv
```

**Warum Subprozess?**
- Entkoppelt: Das Pareto-Tool muss nicht direkt gegen `../sdo` oder `../mtree` linken.
- Unabhängig testbar: Funktioniert auch, wenn das Eval-CLI separat weiterentwickelt wird.
- Einfacher Fehler-Isolation: Ein abgestürzter Trial killt nicht die ganze Suche.

**Warum eigenständiges Repo?**
- Kann separat versioniert, getestet und in CI gefahren werden.
- Keine Abhängigkeit vom Release-Zyklus des Eval-CLI.

---

## 8. GitHub-Actions-Modell B (mehrere Runden, Shards = Regionen)

Da jeder Einzellauf teuer ist, parallelisiert man über **Jobs/Shards**, nicht über Kerne.

### Runde `k`

```
Job: shard-0 (Ball 0)   → n Trials im Ball 0   → out/round-k/shard-0/search_detail.csv
Job: shard-1 (Ball 1)   → n Trials im Ball 1   → out/round-k/shard-1/search_detail.csv
...
Job: merge               → lädt alle shard-*.csv als Artefakte herunter
                         → berechnet globale Pareto-Front
                         → berechnet Region-Scores (UCB)
                         → schreibt pareto_front_round-k.csv + regions_round-k.csv
                         → löst Runde k+1 aus (workflow_dispatch / repository_dispatch)
```

### Wichtige Details

| Aspekt | Lösung |
|--------|--------|
| **Artefakte** | `actions/upload-artifact` pro Shard; `download-artifact` im Merge-Job. |
| **Runden-Trigger** | Manuell (`workflow_dispatch`) oder automatisch via `repository_dispatch` aus dem Merge-Job. |
| **Zeitlimit** | GitHub-Hosted Runner haben Stunden-Limit. Wenige Trials pro Shard (z. B. 10–30), dafür mehr Runden. |
| **Self-hosted Runner** | Optional, falls längere Laufzeiten nötig. |
| **Deduplikation** | Hash über Parameter-Vektor verhindert gleiche Kombination doppelt (über Runden hinweg). |
| **Clipping** | Jeder Shard clipt seine Trial-Parameter an den eigenen Ball, damit keine Region verlassen wird. |
| **Anzahl Jobs pro Runde** | Parameter (gleich der Anzahl Bälle `x`). Lokal ebenso ein Parameter. |

---

## 9. Testbarkeit (lokal + CI)

Das Tool soll **unabhängig** und **einfach testbar** sein:

### Lokal
- Ein einzelner Entwickler kann eine Runde mit 1–3 Bällen und wenigen Trials pro Ball auf seiner Maschine fahren (Debug- oder Release-Build des Eval-CLI nötig).
- `cargo test` für Rust-internen Kern (Ball-Geometrie, Pareto-Filter, Region-Score) ohne Eval-CLI.
- Ein kleines synthetisches Fixture-Datensatz (wenige hundert Zeilen) reicht für einen Rauchtest.

### GitHub Actions
- Ein CI-Workflow fährt eine reduzierte Runde (z. B. 2 Bälle, je 5 Trials) auf einem kleinen synthetischen Datensatz.
- Ein zweiter Workflow (manuell auslösbar) fährt eine echte Runde auf einem echten ARFF.
- Alle Artefakte (`pareto_front.csv`, `regions.csv`) werden als CI-Artifacts hochgeladen und können inspiziert werden.

---

## 10. Offene Themen / Fragen

1. **Welche zwei Ziele genau als Standard?** `h_ami` vs. `target_sampling_rate`, oder erst einmal das aktuelle `--metric`? (Entscheidung: kommen von außen, Name egal, nur min/max relevant.)
2. **Wie viele initiale Bälle (`x`)?** Soll das gleich der Anzahl paralleler GitHub-Jobs sein.
3. **Wie viele Trials pro Shard und Runde?** Abhängig von Einzellauf-Zeit und GA-Limit.
4. **Welcher Region-Score zuerst?** Einfacher UCB-Ansatz (`mean + c * std/sqrt(n) + radius-bonus`) oder Hypervolume-basiert?
5. **Soll das Tool das Eval-CLI über `Command` aufrufen und CSV parsen, oder gibt es eine dünne Rust-API?** Subprozess ist vorgegeben, aber das Parsing muss definiert werden.
6. **Wie wird die nächste Runde ausgelöst?** `workflow_dispatch` (manuell) oder automatisches `repository_dispatch` aus dem Merge-Job?
7. **Sollte es eine Python-Prototyp-Phase geben, bevor der Rust-Kern geschrieben wird?** (Empfehlung: direkt Rust, da das Tool ohnehin in Rust geschrieben werden soll.)

---

## 11. Erste Meilensteine

- [ ] Repo `pareo` anlegen
- [ ] `KONZEPT.md` + `AGENTS.md` schreiben
- [ ] Rust-Grundgerüst: `Cargo.toml`, `src/main.rs`, Config-Struktur
- [ ] `space.rs`: Suchraum-Definition mit Ranges und Log-Scale
- [ ] `balls.rs`: Farthest Point Sampling + Ball-Geometrie
- [ ] `moo.rs`: Lokaler Pareto-Filter (gierig oder minimaler NSGA-II)
- [ ] `eval_client.rs`: Aufruf von `sdostream-clust-eval` als Subprozess, CSV-Parsing
- [ ] `orchestrator.rs`: Runden-Logik und Merge
- [ ] Lokaler Rauchtest mit synthetischem Datensatz
- [ ] GitHub-Actions-Workflow für Modell B (Shards + Merge)