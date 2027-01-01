# Prompt für einen Agenten in sdo-eval

Arbeite im Repo `sdo-eval`. Pareo bleibt die Quelle für Suche, Merge und Artefakte. Ändere den Pareo-Kern nicht.

## Bereits vorhanden, nicht neu bauen

- `#pareo` schreibt v2-Szenarien nach `../pareo/ci/scenarios/`: `{seed}`, `--n-repeats 1`, `repeat_rows=per_seed`, `source=pareo`, `per_objective`.
- Trial-Meta-Flags stehen in `eval.args`, einschließlich `weighted-observe`.
- Token-Dispatch: Token in Settings, `.dashboard.json` mit Modus `0600`, GET liefert nur `token_set`. Play dispatcht nur mit Token, eingeschaltetem Dispatch und Bestätigung. Commands dispatcht nicht. Ohne Token bleibt Copy-Paste.
- `#pareo-report` liest `out/pareo/<run-id>/` nach `scripts/pull_pareo.sh`.

## Auftrag

1. Doku-Drift schließen. `APP.md` und andere Kurztexte, die noch sagen das Dashboard rufe kein `gh` auf, an den Ist-Stand in `README.md`, `docs/remote-setup.md`, `docs/ui/evaluation-pareo.md` und `viz/js/views/pareo.js` angleichen.
2. Report-Lücke prüfen, nicht den Vertrag aufweichen. `docs/ui/reports-pareo.md` gilt: ein Trial öffnet einen Eval-Lauf nur mit lokalem `run.json`. Ein GitHub-Pull hat keine Seed-Reports. Schließe nur Lücken, die dieser Vertrag noch offen lässt. Lege Seed-Reports nicht still in die schlanken Pareo-CI-Artefakte. Ein optionales Rohartefakt oder ein lokaler Re-Eval nur, wenn das bestehende Zielbild das bereits vorsieht und ohne Pareo-Vertragsbruch geht.
3. Writer, Meta-Flags, Token-Dispatch und den bestehenden Report nicht neu implementieren. Nur Abweichungen vom beschriebenen Vertrag fixen.

## Constraints

- One-Shot bleibt eine Score-Zeile und zwei deklarierte Spalten.
- Dasselbe Szenario nicht parallel zu einer laufenden Kette starten.
- Das Szenario muss committed und gepusht sein, bevor dispatcht wird.
- Token nicht loggen, nicht in Szenarien schreiben, GET liefert ihn nicht.
- Tests `tests/test_viz_server.py` und `tests/test_pull_pareo.py` müssen grün bleiben.
