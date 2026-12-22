# Referenzen & Quellen

Überblick für Einordnung von `pareo` (Stand Recherche ca. 2024–2026). Vollständige Spec: [KONZEPT.md](KONZEPT.md) §14.7.

---

## Trust Regions & Multi-Objective BO

| Thema | Referenz |
|--------|-----------|
| TuRBO (single-objective TR) | Eriksson et al., NeurIPS 2019 — [arXiv:1910.01739](https://arxiv.org/html/1910.01739v4) |
| MORBO (MO + multi-TR + HV) | Daulton et al., UAI 2022 — [arXiv:2109.10964](https://arxiv.org/abs/2109.10964); Code [facebookresearch/morbo](https://github.com/facebookresearch/morbo) (archiviert Okt 2023) |
| MORBES (MO regionalized, Entropy) | James & Thomas, OPT / NeurIPS 2024 — [OPT2024 PDF](https://opt-ml.org/papers/2024/paper24.pdf) |
| NOSTRA (noisy/sparse MOBO + TR) | arXiv 2025 — [2508.16476](https://arxiv.org/abs/2508.16476) |
| qEHVI / qNEHVI (parallel MOBO) | Daulton, Balandat, Bakshy — NeurIPS 2020/2021; Tutorial [BoTorch MO](https://botorch.org/docs/tutorials/multi_objective_bo) |
| MOTRDFO (MO derivative-free, TR) | Mohammadi et al., Optimization Letters 2024 — [Springer](https://link.springer.com/article/10.1007/s11590-024-02173-2) |

Pareo v1: TR-**Geometrie** und Merge-Runden angelehnt an TuRBO/MORBO; **kein** GP/Surrogat (KONZEPT §6.5).

---

## Hyperparameter / Blackbox-Orchestrierung (Software)

| Tool | Link | Anmerkung |
|------|------|-----------|
| Optuna MO | [Multi-objective tutorial](https://optuna.readthedocs.io/en/latest/tutorial/20_recipes/002_multi_objective.html) | Study-Storage, distributed |
| Optuna distributed | [Tutorial](https://optuna.readthedocs.io/en/latest/tutorial/10_key_features/004_distributed.html) | RDB/gRPC |
| Ax | [Multi-objective](https://archive.ax.dev/versions/latest/tutorials/multiobjective_optimization.html), [Automating / Scheduler](https://ax.dev/docs/tutorials/automating/) | Closed loop, qNEHVI |
| Ray Tune + Optuna | [Ray PR 48547](https://github.com/ray-project/ray/pull/48547) (Storage) | Cluster |
| BoTorch | [botorch.org](https://botorch.org/) | Unterbau von Ax |
| DeepHyper MO | [MOO tutorial](https://deephyper.readthedocs.io/en/latest/examples/examples_bbo/plot_multi_objective_optimization.html) | MPI/Ray; oft Skalarisierung |
| OpenBox | [PKU-DAIR/open-box](https://github.com/PKU-DAIR/open-box) | MO, MF, Service |
| Nevergrad / pymoo | [nevergrad](https://github.com/facebookresearch/nevergrad), [pymoo](https://pymoo.org/) | Evolutionär, Callback |

---

## Multi-Fidelity & MO-HPO

| Thema | Referenz |
|--------|-----------|
| MO-ASHA | Schmucker et al. — [arXiv:2106.12639](https://arxiv.org/abs/2106.12639) |
| Syne Tune MO-ASHA | [moasha module](https://syne-tune.readthedocs.io/en/latest/_modules/syne_tune/optimizer/schedulers/multiobjective/moasha.html) |
| MO-HPO Survey | [arXiv:2206.07438](https://arxiv.org/html/2206.07438v3) (Updates bis 2024) |
| MO-PBT | [arXiv:2306.01436](https://arxiv.org/abs/2306.01436) |

Pareo v1: kein Rung-Scheduler (G18); `--n-repeats` pro Trial ≠ Fidelity-Hyperband.

---

## Pareto-Front, ε-Dominanz, Indikatoren

| Thema | Referenz |
|--------|-----------|
| Additive ε-Dominanz / ε-Archiv | Laumanns, Thiele, Deb, Zitzler, EMO 2001 / Evol. Comput. 2002 — [PDF](https://www.sop.tik.ee.ethz.ch/publicationListFiles/ltdz2002a.pdf) |
| SMS-EMOA (2–3 Ziele, HV-Selection) | Beume et al., EJOR 2007 — [PDF-Mirror](https://img.atwiki.jp/emowiki/attach/13/20/SMS-EMOA_EJOR.pdf) |
| Repeated ε-Sampling (many-objective) | IEEE CEC 2024 — [DOI 10.1109/CEC60901.2024.10612127](https://doi.org/10.1109/cec60901.2024.10612127) |
| Indikator-Zuverlässigkeit (HV, IGD, …) | CityU 2024 — [Publication page](https://scholars.cityu.edu.hk/en/publications/reliability-of-indicator-based-comparison-results-of-evolutionary/) |
| Real-world MOEA Benchmarking | Engineering Optimization 2024 (Borg, ε-archiving) — [Taylor & Francis](https://www.tandfonline.com/doi/full/10.1080/0305215X.2024.2381818) |

Pareo v1: 2D, `pareto.epsilon`, Hypervolume-Stopp — KONZEPT §7.1, §8.1, G21.

---

## Domänen-Kontext (dieses Ökosystem)

| Komponente | Rolle |
|------------|--------|
| `sdostream-clust-eval` (`sdo-eval`) | Blackbox-Eval-CLI, CSV, Szenarien, Dashboard |
| `sdo` / `mtree` | Toolchain-Build (nicht in `pareo` verlinkt) |

Eval-Vertrag und Blackbox-Grenze: KONZEPT §14.6 (G26).

---

## Meta / Benchmarks (optional lesen)

| Thema | Referenz |
|--------|-----------|
| YAHPO Gym (MO + MF HPO benchmark) | Pfisterer et al., MLSys 2022 — [PMLR 188](https://proceedings.mlr.press/v188/pfisterer22a/pfisterer22a.pdf) |
| D-MoBO (parallel MOBO HPO, normalized objectives) | [Zenodo / deephyper/dmobo-sc24](https://doi.org/10.5281/zenodo.10964423) |
| Meta MO NAS mit Ax (Blog 2024) | [PyTorch Blog](https://pytorch.org/blog/effective-multi-objective-nueral-architecture/) |

---

*Ergänzungen gehören hier und ggf. als Kurzverweis in KONZEPT.md §14.7.*