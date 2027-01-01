# Lokale Mock-Benches

Lebendes Inventar der analytischen Benches. Jede Zeile nennt den **Case**, den Status und die Illustration. Läufe sind lokal (`pareo run-local` / `run-baseline --mock-eval`); die Shard-Parallelität bleibt algorithmisch, die Ausführung ist sequenziell.

Status: `bestehend` (Regression), `erste Umsetzung`, `offen`.

Aufruf:

```bash
python3 scripts/bench_local.py
python3 scripts/bench_local.py --only bench_zdt1_d2 --seeds 11
python3 scripts/bench_local.py --skip-legacy
```

Plots eines Laufs: `benches/out/<id>/fig/`. Letzte Messwerte: [`trials/BENCH.md`](../trials/BENCH.md).

G20, P3-8 und die Mini-Budget-Suite bleiben bei **4 Trials/Shard**. Die Arbeitsannahme 15–100 Trials/Shard wird in den Schnitt-, Produktions- und Sampler-Zeilen gemessen.

## Inventar

| Id | Case | Mock | Params | d | Budget | Status | Illustration |
|----|------|------|--------|--:|-------:|--------|--------------|
| `g20_mock` | Unimodale konvexe Front, kleines Budget; Produktions-Gate gegen LHS | `zdt1` | 3× `range` | 3 | 64 | bestehend | Zielraum, Entscheidungsraum, Anytime |
| `p38_multimodal_mock` | Mehrere Becken, eine globale Front, eine Falle; Stresstest | `multimodal` | 3× `range` | 3 | 64 | bestehend | plus Beckenkarte `(x1,x2)` |
| G19 | Shard-Sampler `lhs`/`sobol`/`nsga2` bei Mini-Budget | `zdt1` | 3× `range` | 3 | 32 | bestehend | optional dieselben ZDT1-Bilder wie `bench_zdt1_d3` |
| `bench_zdt1_d2` | 2D-Illustration der Methode: Boxen, Refine gegen Explore | `zdt1` | 2× `range` | 2 | 96 | erste Umsetzung | volle Trust-Boxen im Entscheidungsraum |
| `bench_zdt1_d3` | Kontinuität zu G20, lokale Suite mit Sobol-Baseline | `zdt1` | 3× `range` | 3 | 64 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d10` | Skalierung der Parameterzahl; Extra-Dims stecken in `g` und sind relevant | `zdt1` | 10× `range` | 10 | 64 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_nuisance_d10` | Irrelevante Parameter: nur `x0,x1` tragen die Front | `zdt1_nuisance` | 10× `range` | 10 | 64 | erste Umsetzung | relevante vs. irrelevante Projektion, Streuung je Dim |
| `bench_multimodal_d3` | Findet die Suche das gute Becken und verlässt die Falle | `multimodal` | 3× `range` | 3 | 64 | erste Umsetzung | plus Beckenkarte |
| `bench_zdt3_d3` | Unterbrochene Front, mehrere Segmente | `zdt3` | 3× `range` | 3 | 64 | erste Umsetzung | Zielraum zeigt die Lücken |
| `bench_mixed_log_d3` | Gemischte Typen `range` + `log_range` + `log_int` | `zdt1` | gemischt | 3 | 64 | erste Umsetzung | kodierte `[0,1]`-Koordinaten |
| `bench_list_basin` | `list` außerhalb der Box; Kategorie wählt das Becken | `list_basin` | 2× `range` + `list` | 3 | 64 | erste Umsetzung | plus Kategorienanteile je Runde |
| `bench_budget_split_4x15x4` | Gleichbudget-Schnitt 240: 4 Regionen × 15 Trials × 4 Runden | `zdt1` | 3× `range` | 3 | 240 | erste Umsetzung | Anytime je Schnitt |
| `bench_budget_split_2x30x4` | Gleichbudget-Schnitt 240: 2 Regionen × 30 Trials × 4 Runden | `zdt1` | 3× `range` | 3 | 240 | erste Umsetzung | Anytime je Schnitt |
| `bench_budget_split_4x30x2` | Gleichbudget-Schnitt 240: 4 Regionen × 30 Trials × 2 Runden | `zdt1` | 3× `range` | 3 | 240 | erste Umsetzung | Anytime je Schnitt |
| `bench_budget_split_8x15x2` | Gleichbudget-Schnitt 240: 8 Regionen × 15 Trials × 2 Runden | `zdt1` | 3× `range` | 3 | 240 | erste Umsetzung | Anytime je Schnitt |
| `bench_zdt1_d3_t15` | ZDT1 d=3, 4 Regionen × 15 Trials × 4 Runden, Sampler `lhs` | `zdt1` | 3× `range` | 3 | 240 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d3_t50` | ZDT1 d=3, 4 Regionen × 50 Trials × 4 Runden, Sampler `lhs` | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d3_t100` | ZDT1 d=3, 4 Regionen × 100 Trials × 4 Runden, Sampler `lhs` | `zdt1` | 3× `range` | 3 | 1600 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d10_t15` | ZDT1 d=10, 4 Regionen × 15 Trials × 4 Runden, Sampler `lhs` | `zdt1` | 10× `range` | 10 | 240 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d10_t50` | ZDT1 d=10, 4 Regionen × 50 Trials × 4 Runden, Sampler `lhs` | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d10_t100` | ZDT1 d=10, 4 Regionen × 100 Trials × 4 Runden, Sampler `lhs` | `zdt1` | 10× `range` | 10 | 1600 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_nuisance_d10_t15` | Nuisance d=10, 4 Regionen × 15 Trials × 4 Runden, Sampler `lhs` | `zdt1_nuisance` | 10× `range` | 10 | 240 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t50` | Nuisance d=10, 4 Regionen × 50 Trials × 4 Runden, Sampler `lhs` | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t100` | Nuisance d=10, 4 Regionen × 100 Trials × 4 Runden, Sampler `lhs` | `zdt1_nuisance` | 10× `range` | 10 | 1600 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_multimodal_d3_t15` | Multimodal d=3, 4 Regionen × 15 Trials × 4 Runden, Sampler `lhs` | `multimodal` | 3× `range` | 3 | 240 | erste Umsetzung | plus Beckenkarte |
| `bench_multimodal_d3_t50` | Multimodal d=3, 4 Regionen × 50 Trials × 4 Runden, Sampler `lhs` | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_multimodal_d3_t100` | Multimodal d=3, 4 Regionen × 100 Trials × 4 Runden, Sampler `lhs` | `multimodal` | 3× `range` | 3 | 1600 | erste Umsetzung | plus Beckenkarte |
| `bench_zdt1_d3_t50_lhs` | ZDT1 d=3, Sampler `lhs` bei 50 Trials/Shard | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d3_t50_sobol` | ZDT1 d=3, Sampler `sobol` bei 50 Trials/Shard | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d3_t50_nsga2` | ZDT1 d=3, Sampler `nsga2` bei 50 Trials/Shard | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d3_t50_auto` | ZDT1 d=3, Sampler `auto` bei 50 Trials/Shard | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d10_t50_lhs` | ZDT1 d=10, Sampler `lhs` bei 50 Trials/Shard | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d10_t50_sobol` | ZDT1 d=10, Sampler `sobol` bei 50 Trials/Shard | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d10_t50_nsga2` | ZDT1 d=10, Sampler `nsga2` bei 50 Trials/Shard | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d10_t50_auto` | ZDT1 d=10, Sampler `auto` bei 50 Trials/Shard | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_nuisance_d10_t50_lhs` | Nuisance d=10, Sampler `lhs` bei 50 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t50_sobol` | Nuisance d=10, Sampler `sobol` bei 50 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t50_nsga2` | Nuisance d=10, Sampler `nsga2` bei 50 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t50_auto` | Nuisance d=10, Sampler `auto` bei 50 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_multimodal_d3_t50_lhs` | Multimodal d=3, Sampler `lhs` bei 50 Trials/Shard | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_multimodal_d3_t50_sobol` | Multimodal d=3, Sampler `sobol` bei 50 Trials/Shard | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_multimodal_d3_t50_nsga2` | Multimodal d=3, Sampler `nsga2` bei 50 Trials/Shard | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_multimodal_d3_t50_auto` | Multimodal d=3, Sampler `auto` bei 50 Trials/Shard | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_zdt1_d3_t50_smsemoa` | ZDT1 d=3, Sampler `smsemoa` bei 50 Trials/Shard | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d3_t100_smsemoa` | ZDT1 d=3, Sampler `smsemoa` bei 100 Trials/Shard | `zdt1` | 3× `range` | 3 | 1600 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_zdt1_d10_t50_smsemoa` | ZDT1 d=10, Sampler `smsemoa` bei 50 Trials/Shard | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d10_t100_smsemoa` | ZDT1 d=10, Sampler `smsemoa` bei 100 Trials/Shard | `zdt1` | 10× `range` | 10 | 1600 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_nuisance_d10_t50_smsemoa` | Nuisance d=10, Sampler `smsemoa` bei 50 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t100_smsemoa` | Nuisance d=10, Sampler `smsemoa` bei 100 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 1600 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_multimodal_d3_t50_smsemoa` | Multimodal d=3, Sampler `smsemoa` bei 50 Trials/Shard | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_multimodal_d3_t100_smsemoa` | Multimodal d=3, Sampler `smsemoa` bei 100 Trials/Shard | `multimodal` | 3× `range` | 3 | 1600 | erste Umsetzung | plus Beckenkarte |
| `bench_zdt1_nuisance_d10_t50_aniso` | Nuisance d=10, `region.anisotropic=true`, 50 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 800 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_nuisance_d10_t100_aniso` | Nuisance d=10, `region.anisotropic=true`, 100 Trials/Shard | `zdt1_nuisance` | 10× `range` | 10 | 1600 | erste Umsetzung | relevante vs. irrelevante Projektion |
| `bench_zdt1_d10_t50_aniso` | ZDT1 d=10, `region.anisotropic=true`, 50 Trials/Shard | `zdt1` | 10× `range` | 10 | 800 | erste Umsetzung | Projektion `(x0,x1)` |
| `bench_zdt1_d3_t50_aniso` | ZDT1 d=3, `region.anisotropic=true`, 50 Trials/Shard | `zdt1` | 3× `range` | 3 | 800 | erste Umsetzung | Projektion der ersten zwei Dims |
| `bench_multimodal_d3_t50_aniso` | Multimodal d=3, `region.anisotropic=true`, 50 Trials/Shard | `multimodal` | 3× `range` | 3 | 800 | erste Umsetzung | plus Beckenkarte |
| `bench_zdt2_d3` | Nichtkonvexe Front | `zdt2` | 3× `range` | 3 | 64 | offen | Zielraum + Anytime |
| `bench_dtlz2_d10` | Standard-MOO in höherer Dimension, weiter 2 Ziele | `dtlz2` | 10× `range` | 10 | 64 | offen | Projektion + Anytime |
| `bench_zdt1_d20` | Stärkere Skalierung über `d=10` | `zdt1` | 20× `range` | 20 | 64 | offen | Projektion + Anytime |
| `bench_multimodal_nuisance` | Multimodale Becken plus irrelevante Extra-Dims | `multimodal` | gemischt | 6 | 64 | offen | Beckenkarte + Nuisance-Projektion |
| `bench_zdt1_nuisance_d20` | Mehr irrelevante Dims als in der ersten Welle | `zdt1_nuisance` | 20× `range` | 20 | 64 | offen | relevante vs. irrelevante Achsen |
| `bench_step_grid` | `range` mit `step`, erreichbares Raster | `zdt1` | `range`+`step` | 3 | 64 | offen | Entscheidungsraum auf dem Raster |
| `bench_log_list` | Diskretes logarithmisches Gitter | `zdt1` | `log_list` | 3 | 64 | offen | kodierte Gitterpunkte |
| `bench_v2_noise` | Seed-Rauschen und sense-aware Aggregation | `zdt1` | 3× `range` | 3 | 64 | offen | Anytime unter Rauschen |
| `bench_ablation_explore` | `explore_fraction=0` über die neue Suite | diverse | diverse | — | 64 | offen | Entscheidungsraum ohne Explore |

G20, P3-8 und G19 bleiben die bestehende Regression. Die neuen Benches sind Messung, kein zweites Produktions-Gate.

## Messung 15–100 Trials/Shard

Seeds `11,22,33,44,55`. Baseline ist globales LHS/Sobol mit gleichem Gesamtbudget. Default-Sampler bleibt `lhs`. Die Betriebsempfehlung steht in [`PARAMETER.md`](../PARAMETER.md) Abschnitt 5.

- Gleichbudget 240 auf ZDT1 d=3: Schnitt `4×15×4` liegt vorn (Pareo 10.069 gegen LHS 9.792 / Sobol 10.037). `2×30×4` bleibt hinter Sobol.
- ZDT1 d=3 mit 15/50 Trials schlägt die globale Baseline; bei 100 Trials liegt `lhs` 10.355 knapp hinter Sobol 10.388.
- ZDT1 d=10 bleibt bei 15 und 100 Trials hinter der globalen Baseline; bei 50 Trials liegt `lhs` knapp vorn.
- Nuisance d=10: t15/t50 hinter LHS/Sobol; t100 `lhs` 10.613 knapp vor LHS 10.600 und gleichauf mit Sobol 10.611.
- Sampler bei 50 Trials: NSGA-II/`auto` helfen auf d=3, verschlechtern d=10. SMS-EMOA ist auf d=3 t50 (10.388) und multimodal t50/t100 vorn, auf Nuisance t50/t100 weiter hinter globalem Sobol.

## Achsensignal nach Welle 1/2

Nuisance bleibt nach SMS-EMOA hinter der globalen Baseline, deshalb wurde das Archivsignal gemessen. Einfache Achsenkorrelation trennt `x2..x9` nicht sauber. Drop-one lineares R² nach jeder Runde erkennt die Fläche: auf Nuisance fällt das R² nur bei `x0`/`x1` (≈0.50–0.67), bei `x2..x9` ≈0. Auf ZDT1 d=10 bleiben alle Extra-Achsen bei ≈0.03–0.05.

Die TuRBO-Koordinatenstörung mit Wahrscheinlichkeit `min(1, 20/d)` ist bei `d=10` die Identität und ändert die Nuisance-Fläche nicht. Die anisotrope Kantenlänge `L_i` ist als optionaler Schalter `region.anisotropic` umgesetzt und an das bisherige Volumen `L^d` gekoppelt.

## Anisotropes `L_i`

Seeds `11,22,33,44,55`, Sampler `lhs`. Default bleibt `region.anisotropic=false`.

- Nuisance d=10 t50: an 10.509 gegen aus 10.476; weiter hinter LHS 10.552 / Sobol 10.567.
- Nuisance d=10 t100: an 10.611 gegen aus 10.613.
- ZDT1 d=10 t50 und ZDT1 d=3 t50: Signal blieb isotrop, HV unverändert (8.764 bzw. 10.304).
- Multimodal d=3 t50: an 6.428 gegen aus 6.476; der Schalter verschlechterte die Fläche.
