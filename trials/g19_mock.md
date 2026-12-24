# G19 — Mock-Benchmark der Shard-Sampler

Vergleich von `lhs`, `sobol` und `nsga2` bei identischem Mini-Budget auf dem
invertierten ZDT1-Mock (feste Bounds `[-1, -10]`…`[0, 0]`, `ε = 0`). Kein
Optuna/Ax-Vergleich, sondern ein Determinismus-/Plausibilitäts-Check (§14.7).

## Aufbau

- Szenario-Basis: `ci/scenarios/g20_mock.json`
- Seeds: `11, 22, 33`
- Budget: 2 Regionen × 8 Trials × 2 Runden = **32 Evals** pro Arm
- Arme: `sampler=lhs`, `sampler=sobol`, `sampler=nsga2`
- `sampler_threshold=4`, `trials_per_shard=8` → `auto` würde hier `nsga2` wählen
- Wiederholter Lauf mit gleichem Seed liefert identische Hashes/Punkte (Test
  `sampler_modes_are_recorded_and_deterministic`)

## Ergebnis

| Arm | Median-HV (3 Seeds) | HV je Seed |
|-----|--------------------:|------------|
| `sobol` | **0.8419** | 0.8326, 0.8419, 0.9422 |
| `lhs` | 0.8312 | 0.8312, 0.7760, 0.9431 |
| `nsga2` | 0.7895 | 0.7521, 0.7895, 0.8741 |

Rohdaten: [`g19_mock.json`](g19_mock.json) (vom Test geschrieben).

## Einordnung

- Bei diesem kleinen Budget ist der leichte NSGA-II-Operator **nicht**
  automatisch besser als Sobol/LHS. Deshalb bleibt `lhs` der Default,
  `auto` schaltet erst oberhalb `sampler_threshold` (Default 32) auf NSGA-II,
  und `nsga2` fällt unter 4 Trials/Shard auf Sobol zurück.
- `sobol` liefert hier die beste Median-HV; der Unterschied zu `lhs` ist bei
  drei Seeds aber kein Signifikanzanspruch.
- Der effektive Sampler wird pro Shard in `shard_meta.json` dokumentiert.

## Ausführen

```bash
cargo test --test g19 -- --nocapture
```
