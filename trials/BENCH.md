# Lokale Mock-Benches

Läufe mit `python3 scripts/bench_local.py`. Parallelität bleibt algorithmisch: eine Runde plant unabhängige Shards, lokal nacheinander. Messgröße ist das Eval-Budget.

HV hier ist 2D-Minimierungs-HV gegen eine feste Referenz je Mock-Modell, nicht die intern normierte Merge-HV aus `merge_meta.json`. Inventar mit offenen Cases: [`benches/README.md`](../benches/README.md).

Illustrationen liegen unter `benches/out/<id>/fig/` (nicht versioniert).

| Id | Case | Status | Budget | Regionen | Trials/Shard | Runden | Sampler | Median-HV Pareo | LHS | Sobol |
|----|------|--------|-------:|---------:|-------------:|-------:|---------|----------------:|----:|------:|
| `g20_mock` | Unimodale konvexe Front bei kleinem Budget; bestehendes G20-Gate. | bestehend | 64 | 4 | 4 | 4 | lhs | 9.8052 | 9.5504 | 9.4405 |
| `p38_multimodal_mock` | Mehrere Becken, eine globale Front und eine Falle; bestehender P3-8-Stresstest. | bestehend | 64 | 4 | 4 | 4 | lhs | 5.7037 | 6.0086 | 5.8024 |
| `bench_zdt1_d2` | 2D-Illustration: Trust-Boxen, Refine gegen Explore auf unimodaler konvexer Front. | erste Umsetzung | 96 | 4 | 4 | 6 | lhs | 10.3638 | 10.1777 | 10.2257 |
| `bench_zdt1_d3` | Gleiche ZDT1-Fläche wie G20, lokale Messsuite mit Sobol-Baseline. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 9.8052 | 9.5504 | 9.4405 |
| `bench_zdt1_d10` | Skalierung: zehn relevante ZDT1-Parameter bei festem Budget. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 8.0361 | 8.0547 | 7.9617 |
| `bench_zdt1_nuisance_d10` | Irrelevante Parameter: nur x0,x1 tragen die Front, x2..x9 ändern die KPIs nicht. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 9.7709 | 10.0461 | 10.1591 |
| `bench_multimodal_d3` | Multimodale Becken: findet die Suche das gute Becken und verlässt die Falle. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 5.7037 | 6.0086 | 5.8024 |
| `bench_zdt3_d3` | Unterbrochene Front: Abdeckung mehrerer Frontstücke. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 9.9140 | 9.7478 | 9.4897 |
| `bench_mixed_log_d3` | Gemischte Typen range + log_range + log_int auf ZDT1 in kodierten Koordinaten. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 9.8071 | 9.5541 | 9.4462 |
| `bench_list_basin` | Kategoriale list außerhalb der Trust-Box; die Kategorie wählt das Becken. | erste Umsetzung | 64 | 4 | 4 | 4 | lhs | 27.9858 | 28.2259 | 28.7719 |
| `bench_budget_split_4x15x4` | Gleichbudget-Schnitt 240 auf ZDT1 d=3: 4 Regionen × 15 Trials × 4 Runden. | erste Umsetzung | 240 | 4 | 15 | 4 | lhs | 10.0693 | 9.7924 | 10.0370 |
| `bench_budget_split_2x30x4` | Gleichbudget-Schnitt 240 auf ZDT1 d=3: 2 Regionen × 30 Trials × 4 Runden. | erste Umsetzung | 240 | 2 | 30 | 4 | lhs | 9.8031 | 9.7924 | 10.0370 |
| `bench_budget_split_4x30x2` | Gleichbudget-Schnitt 240 auf ZDT1 d=3: 4 Regionen × 30 Trials × 2 Runden. | erste Umsetzung | 240 | 4 | 30 | 2 | lhs | 10.0523 | 9.7924 | 10.0370 |
| `bench_budget_split_8x15x2` | Gleichbudget-Schnitt 240 auf ZDT1 d=3: 8 Regionen × 15 Trials × 2 Runden. | erste Umsetzung | 240 | 8 | 15 | 2 | lhs | 10.0340 | 9.7924 | 10.0370 |
| `bench_zdt1_d3_t15` | ZDT1 d=3, produktionsnahes Shard-Budget: 4 Regionen × 15 Trials × 4 Runden. | erste Umsetzung | 240 | 4 | 15 | 4 | lhs | 10.0693 | 9.7924 | 10.0370 |
| `bench_zdt1_d3_t50` | ZDT1 d=3, produktionsnahes Shard-Budget: 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 10.3036 | 10.1681 | 10.2772 |
| `bench_zdt1_d3_t100` | ZDT1 d=3, produktionsnahes Shard-Budget: 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | lhs | 10.3553 | 10.2812 | 10.3878 |
| `bench_zdt1_d10_t15` | ZDT1 d=10, produktionsnahes Shard-Budget: 4 Regionen × 15 Trials × 4 Runden. | erste Umsetzung | 240 | 4 | 15 | 4 | lhs | 8.3080 | 8.4824 | 8.3164 |
| `bench_zdt1_d10_t50` | ZDT1 d=10, produktionsnahes Shard-Budget: 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 8.7643 | 8.7541 | 8.7324 |
| `bench_zdt1_d10_t100` | ZDT1 d=10, produktionsnahes Shard-Budget: 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | lhs | 8.6729 | 8.8722 | 8.9676 |
| `bench_zdt1_nuisance_d10_t15` | Nuisance d=10, produktionsnahes Shard-Budget: 4 Regionen × 15 Trials × 4 Runden. | erste Umsetzung | 240 | 4 | 15 | 4 | lhs | 10.4180 | 10.4264 | 10.4417 |
| `bench_zdt1_nuisance_d10_t50` | Nuisance d=10, produktionsnahes Shard-Budget: 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 10.4755 | 10.5524 | 10.5674 |
| `bench_zdt1_nuisance_d10_t100` | Nuisance d=10, produktionsnahes Shard-Budget: 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | lhs | 10.6130 | 10.5995 | 10.6111 |
| `bench_multimodal_d3_t15` | Multimodal d=3, produktionsnahes Shard-Budget: 4 Regionen × 15 Trials × 4 Runden. | erste Umsetzung | 240 | 4 | 15 | 4 | lhs | 6.2984 | 6.2312 | 6.1541 |
| `bench_multimodal_d3_t50` | Multimodal d=3, produktionsnahes Shard-Budget: 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 6.4758 | 6.4614 | 6.4477 |
| `bench_multimodal_d3_t100` | Multimodal d=3, produktionsnahes Shard-Budget: 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | lhs | 6.5690 | 6.5427 | 6.5720 |
| `bench_zdt1_d3_t50_lhs` | ZDT1 d=3, produktionsnahes Shard-Budget: Sampler lhs bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 10.3036 | 10.1681 | 10.2772 |
| `bench_zdt1_d3_t50_sobol` | ZDT1 d=3, produktionsnahes Shard-Budget: Sampler sobol bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | sobol | 10.3221 | 10.1681 | 10.2772 |
| `bench_zdt1_d3_t50_nsga2` | ZDT1 d=3, produktionsnahes Shard-Budget: Sampler nsga2 bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | nsga2 | 10.3274 | 10.1681 | 10.2772 |
| `bench_zdt1_d3_t50_auto` | ZDT1 d=3, produktionsnahes Shard-Budget: Sampler auto bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | auto | 10.3274 | 10.1681 | 10.2772 |
| `bench_zdt1_d10_t50_lhs` | ZDT1 d=10, produktionsnahes Shard-Budget: Sampler lhs bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 8.7643 | 8.7541 | 8.7324 |
| `bench_zdt1_d10_t50_sobol` | ZDT1 d=10, produktionsnahes Shard-Budget: Sampler sobol bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | sobol | 8.7211 | 8.7541 | 8.7324 |
| `bench_zdt1_d10_t50_nsga2` | ZDT1 d=10, produktionsnahes Shard-Budget: Sampler nsga2 bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | nsga2 | 8.6015 | 8.7541 | 8.7324 |
| `bench_zdt1_d10_t50_auto` | ZDT1 d=10, produktionsnahes Shard-Budget: Sampler auto bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | auto | 8.6015 | 8.7541 | 8.7324 |
| `bench_zdt1_nuisance_d10_t50_lhs` | Nuisance d=10, produktionsnahes Shard-Budget: Sampler lhs bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 10.4755 | 10.5524 | 10.5674 |
| `bench_zdt1_nuisance_d10_t50_sobol` | Nuisance d=10, produktionsnahes Shard-Budget: Sampler sobol bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | sobol | 10.5737 | 10.5524 | 10.5674 |
| `bench_zdt1_nuisance_d10_t50_nsga2` | Nuisance d=10, produktionsnahes Shard-Budget: Sampler nsga2 bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | nsga2 | 10.5297 | 10.5524 | 10.5674 |
| `bench_zdt1_nuisance_d10_t50_auto` | Nuisance d=10, produktionsnahes Shard-Budget: Sampler auto bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | auto | 10.5297 | 10.5524 | 10.5674 |
| `bench_multimodal_d3_t50_lhs` | Multimodal d=3, produktionsnahes Shard-Budget: Sampler lhs bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 6.4758 | 6.4614 | 6.4477 |
| `bench_multimodal_d3_t50_sobol` | Multimodal d=3, produktionsnahes Shard-Budget: Sampler sobol bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | sobol | 6.5300 | 6.4614 | 6.4477 |
| `bench_multimodal_d3_t50_nsga2` | Multimodal d=3, produktionsnahes Shard-Budget: Sampler nsga2 bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | nsga2 | 6.5121 | 6.4614 | 6.4477 |
| `bench_multimodal_d3_t50_auto` | Multimodal d=3, produktionsnahes Shard-Budget: Sampler auto bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | auto | 6.5121 | 6.4614 | 6.4477 |
| `bench_zdt1_d3_t50_smsemoa` | ZDT1 d=3, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | smsemoa | 10.3880 | 10.1681 | 10.2772 |
| `bench_zdt1_d3_t100_smsemoa` | ZDT1 d=3, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | smsemoa | 10.3724 | 10.2812 | 10.3878 |
| `bench_zdt1_d10_t50_smsemoa` | ZDT1 d=10, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | smsemoa | 8.6527 | 8.7541 | 8.7324 |
| `bench_zdt1_d10_t100_smsemoa` | ZDT1 d=10, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | smsemoa | 8.8341 | 8.8722 | 8.9676 |
| `bench_zdt1_nuisance_d10_t50_smsemoa` | Nuisance d=10, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | smsemoa | 10.5446 | 10.5524 | 10.5674 |
| `bench_zdt1_nuisance_d10_t100_smsemoa` | Nuisance d=10, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | smsemoa | 10.5918 | 10.5995 | 10.6111 |
| `bench_multimodal_d3_t50_smsemoa` | Multimodal d=3, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | smsemoa | 6.5343 | 6.4614 | 6.4477 |
| `bench_multimodal_d3_t100_smsemoa` | Multimodal d=3, produktionsnahes Shard-Budget: Sampler smsemoa bei 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | smsemoa | 6.6060 | 6.5427 | 6.5720 |
| `bench_zdt1_nuisance_d10_t50_aniso` | bench_zdt1_nuisance_d10: region.anisotropic=true, Sampler lhs, 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 10.5094 | 10.5524 | 10.5674 |
| `bench_zdt1_nuisance_d10_t100_aniso` | bench_zdt1_nuisance_d10: region.anisotropic=true, Sampler lhs, 4 Regionen × 100 Trials × 4 Runden. | erste Umsetzung | 1600 | 4 | 100 | 4 | lhs | 10.6114 | 10.5995 | 10.6111 |
| `bench_zdt1_d10_t50_aniso` | bench_zdt1_d10: region.anisotropic=true, Sampler lhs, 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 8.7643 | 8.7541 | 8.7324 |
| `bench_zdt1_d3_t50_aniso` | bench_zdt1_d3: region.anisotropic=true, Sampler lhs, 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 10.3036 | 10.1681 | 10.2772 |
| `bench_multimodal_d3_t50_aniso` | bench_multimodal_d3: region.anisotropic=true, Sampler lhs, 4 Regionen × 50 Trials × 4 Runden. | erste Umsetzung | 800 | 4 | 50 | 4 | lhs | 6.4277 | 6.4614 | 6.4477 |

Rohdaten: [`bench_local.json`](bench_local.json).

## Anisotropes `L_i`

Seeds `11,22,33,44,55`, Sampler `lhs`, Schalter `region.anisotropic`. Default bleibt `false`.

| Fläche | aus | an | Delta |
|--------|----:|---:|------:|
| Nuisance d=10, 50 Trials | 10.4755 | 10.5094 | +0.0339 |
| Nuisance d=10, 100 Trials | 10.6130 | 10.6114 | −0.0016 |
| ZDT1 d=10, 50 Trials | 8.7643 | 8.7643 | 0.0000 |
| ZDT1 d=3, 50 Trials | 10.3036 | 10.3036 | 0.0000 |
| Multimodal d=3, 50 Trials | 6.4758 | 6.4277 | −0.0481 |

Nuisance erkennt `x0`/`x1` und formt `L_i`. ZDT1 d=10/d=3 bleiben isotrop, weil die Extra-Achsen über der Relevanzschwelle 0.01 liegen. Multimodal wird schlechter, deshalb bleibt der Default aus. Empfehlung: [`PARAMETER.md`](../PARAMETER.md) Abschnitt 8.

