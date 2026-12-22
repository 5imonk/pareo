# AGENTS.md — pareo

Kurzer Kontext für Agenten und Beiträge in diesem Ordner.

## Was das Tool tut

`pareo` ist ein eigenständiges Rust-Tool (eigenes Repo, wie `mtree`), das das bestehende Eval-CLI `sdostream-clust-eval` (`sdo-eval`) als Blackbox-Subprozess aufruft und eine mehrstufige, regionsbasierte Pareto-Suche über den SDOstreamclust-Hyperparameter-Suchraum fährt.

Zwei Ziele gleichzeitig:
- Qualität maximieren (Name kommt von außen, z. B. `ami`, `h_ami`; nur Richtung min/max ist relevant)
- `target_sampling_rate` minimieren

Ergebnis: eine Pareto-Front nicht-dominierter Punkte, keine einzelne Skalarwertung.

## Struktur (geplant)

```
pareo/
├── Cargo.toml
├── KONZEPT.md      # Dieses Konzept
├── AGENTS.md       # Diese Datei
├── src/
│   ├── main.rs
│   ├── space.rs    # Suchraum: 8–15 Parameter, Ranges, Log-Scale, Clamping
│   ├── balls.rs    # Farthest Point Sampling, Ball-Zentren, Voronoi
│   ├── region.rs   # Region-Statistik, UCB-Score, Auswahl nächste Runde
│   ├── moo.rs      # Lokaler Pareto-Kern
│   ├── trial.rs    # Trial: params, metrics, status
│   ├── eval_client.rs  # Subprozess-Aufruf sdostream-clust-eval, CSV-Parse
│   ├── orchestrator.rs # Runden-Logik, Merge
│   └── config.rs   # n_balls, trials_per_shard, alpha, beta, …
├── trials/
└── out/
```

## Wichtige Entscheidungen

| Entscheidung | Begründung |
|--------------|------------|
| Eigenständiges Repo | Separate Versionierung, CI, keine Abhängigkeit vom `sdo-eval` Release-Zyklus |
| Rust | Performanz, Typsicherheit, Ökosystem des Projekts |
| Subprozess statt Lib-Link | Entkoppelt, einfacher Fehler-Isolation, kein direktes Linken gegen `../sdo` |
| Modell B (Shards = Regionen, mehrere Runden) | Teure Einzelläufe, Parallelisierung über GitHub-Actions-Jobs nicht über Kerne |
| Ziele von außen (min/max bekannt, Name egal) | Methode ist metrik-agnostisch, nur Richtung ist relevant |
| Aggregator von Maske/CLI vorgegeben | Mehrere Seeds pro Trial werden vor Pareto-Prüfung aggregiert |

## Wie testen

- **Lokal:** `cargo test` für Rust-internen Kern (Ball-Geometrie, Pareto-Filter, Region-Score) ohne Eval-CLI. Ein Rauchtest mit 1–3 Bällen und wenigen Trials pro Ball auf kleinem synthetischem Datensatz.
- **CI:** GitHub-Workflow fährt eine reduzierte Runde (z. B. 2 Bälle, je 5 Trials) auf synthetischem Fixture. Ein zweiter, manuell auslösbarer Workflow fährt eine echte Runde auf echtem ARFF.
- Artefakte (`pareto_front.csv`, `regions.csv`) als CI-Artifacts hochladen.

## Surfaces, die später synchron gehalten werden müssen

Wenn sich das Konzept ändert, prüfen:
- CLI-Flags (`--n-balls`, `--trials-per-shard`, `--alpha`, `--beta`, Ziele, Aggregator)
- CSV-Spalten in `out/` (`pareto_front_round-<k>.csv`, `regions_round-<k>.csv`, `shard-*.csv`)
- GitHub-Actions-Workflows (Shard-Verteilung, Merge-Job, Runden-Trigger)
- Dashboard-Maske (Ziel-Auswahl, Aggregator-Auswahl)

## Nicht in diesem Repo

- Änderungen am `sdo-eval` CLI (nur Subprozess-Aufruf, keine Anpassung nötig)
- Änderungen am `sdo` Library-Code
- Änderungen an `mtree`

## Offene Themen (aus KONZEPT.md)

Siehe Abschnitt 10 in `KONZEPT.md`: Ziele-Standard, Anzahl Bälle, Trials pro Shard, Region-Score, Subprozess-Parsing, Runden-Trigger, Python-Prototyp vs. direkt Rust.