# pareo

Regionsbasierte **Pareto-Hyperparametersuche** (2 KPIs) über einen **Blackbox-Eval-Subprozess** — primär für **GitHub Actions**: Region = Matrix-Shard, Zustand = Artifacts + CSV.

**Status:** Konzept; Rust-Implementierung folgt.

## Kurz

- Ruft z. B. `sdostream-clust-eval` auf, liest zwei Ziel-Spalten aus der Eval-CSV.
- **Merge** baut kumulative Front, Archiv und `next_regions.json` für die nächste Runde.
- Kein zentrales Optuna/Ray-Storage; **Infrastruktur-First** (ephemere CI-Runs).

## Dokumentation

| Datei | Inhalt |
|--------|--------|
| [KONZEPT.md](KONZEPT.md) | Vollständige Spezifikation |
| [AGENTS.md](AGENTS.md) | Kurz-Kontext für Beiträge / Agenten |
| [REFERENZEN.md](REFERENZEN.md) | Literatur, Software, Links |

## Geplant (v1)

```text
pareo plan-round | run-shard | merge-round | validate-space
```

Lokal: Arbeitsbaum `out/`; CI: Workflow `build` → Matrix-`shard` → `merge` (siehe KONZEPT §10).

## Testen (geplant)

```bash
cargo test   # MockEvalBackend, ohne SDOstream
```

## Lizenz

Noch nicht festgelegt.