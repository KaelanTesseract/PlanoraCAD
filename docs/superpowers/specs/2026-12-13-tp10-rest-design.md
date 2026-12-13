# TP 10 Restpunkte – Entwurf

Stand 2026-12-13, Zweig `feature/tp10-rest` von master 75c6bd3b. Freigegeben von Dennis („passt“).

## Absicht und Warum

TP 10 (Prüfen und Messen) soll ohne Reste abgeschlossen sein, bevor ein externer Tester die App bekommt (nächstes Release). Dennis: „Bitte alles fertig machen“; Entscheidungen trifft Claude nach der besten Erfahrung für den Nutzer, nicht nach dem, was Fusion vorgibt.

Quelle der Punkte: `docs/superpowers/offene-punkte.md`, Abschnitte „10h Isokurven – Offen“ (Zeilen um 4312–4338) und „TP 10 Nacharbeit – Offen“ (um 4364–4370), dazu der Vermerk in 10c (um 4203).

## Ziele

1. **Beenden während des Kaltbaus** der Analyse-Pipeline ist sauber und sofort: Fenster zu → Prozess endet, ohne Hängen oder Absturz, auf Windows und WSL.
2. **Erste Analyse schnell:** Statt einem Über-Shader für alle 6 Farbanalysen (Zebra, Krümmung Gauß/min/max, Minimalradius, Entformschräge, Zugänglichkeit; `p.mode.x` 0–6) gibt es je Analyseart eine eigene Pipeline. Die erste nutzbare Analyse nach frischem Treiber-Cache ist nicht mehr an ~54 s gebunden.
3. **Pipeline-Cache wächst nicht über Versionen:** alte Cache-Daten werden bei neuer Programmversion verworfen; liegengebliebene `*.tmp` werden aufgeräumt.
4. **Auswahl unter der Maus** (`pick_with`) bei `freiform_platte_500` unter 0,5 ms je Mausbewegung (heute ~3,75 ms), ohne Änderung des Ergebnisses.
5. **Test `keymap_dispatch::undo_redo_stay_blocked_by_open_windows_and_pressed_mouse_button`** ist nicht mehr wackelig – Ursache gefunden und behoben, Prüfumfang nicht verkleinert.
6. **Messungen** liegen vor: GPU-Zeit der Isokurven-/Kammstriche (Weltstriche) und Laufzeit der genauen Hülle bei vielen Kugel- und Torusflächen mit NURBS-Rand. Ergebnisse stehen in `offene-punkte.md`; wenn eine Messung ein Ziel klar verfehlt (Striche: 4 ms je Bild; Hülle: Eigenschaftenfeld spürbar verzögert, > 100 ms), wird es im selben Zweig behoben oder als begründeter Punkt dokumentiert.
7. **Z-10h-1a:** `node_frame` (`boolean/split.rs`) ordnet abgehende Kurven an einem Spitzen-Pol (Horntorus v = π) eindeutig; die Seite der Ersatznormale hängt nicht mehr an `sin π`.
8. **Vermerk 10c** „Handtest Paket 2 steht aus“ wird berichtigt (der Handtest ist gelaufen, die Befunde 1–5 stammen daraus).

## Nicht-Ziele

- F5 (Rundung wie in Fusion) – Dennis' Fusion-Vergleich.
- Punkte, die nach TP 17, TP 29, Zeichnungen Stufe 2 oder Plug-in-Schnittstelle 1.1 verschoben sind.
- Neue Analysefunktionen oder sichtbare Änderungen an Farben/Ergebnissen der Analysen.

## Anti-Ziele

- Kein Verlust gespeicherter Daten beim harten Beenden (Projekt, Einstellungen, Pipeline-Cache sind vorher geschrieben oder bewusst verworfen).
- Analysen sehen nach dem Umbau pixelgleich bzw. im Rahmen der bestehenden Testtoleranzen gleich aus.
- Der wackelige Test wird nicht durch Lockern, `#[ignore]` oder Wiederholen „grün gemacht“.
- Auswahl trifft nach dem Umbau dasselbe wie vorher (gleiche Fläche, Kante, Ecke).

## Ansätze

**Beenden:** (a) Faden beim Beenden abwarten – Fenster hängt bis 53 s, schlecht. (b) Unsichtbar weiterlaufen lassen, bis der Bau fertig ist – Prozess geistert, ein Neustart trifft auf ihn. (c) **Gewählt:** `JoinHandle` und Abbruch-Flag behalten; in `on_exit` nach allem Speichern prüfen, ob der Bau noch läuft; wenn ja, Prozess hart beenden (Windows `TerminateProcess` auf den eigenen Prozess, Linux `_exit`), damit keine DLL-/Treiber-Aufräumroutine in einen halben Compile läuft. Läuft er nicht mehr, normales Ende wie heute.

**Über-Shader:** (a) Nur die 4-fach-Kantenglättung als Schleife – billig, Wirkung unsicher. (b) **Gewählt:** WGSL-`override`-Konstante `KIND` je Pipeline (ein Modul, je Analyseart eine Pipeline, der Treiber entfernt tote Zweige) plus (a) als Schleife. Pipelines entstehen im Hintergrund nacheinander, eine Analyseart ist nutzbar, sobald ihre Pipeline fertig ist; Reihenfolge: zuerst die Arten, die im Dokument vorkommen, dann Zebra, Krümmung, Entformschräge, Zugänglichkeit. Gezeichnet wird gruppiert nach Art. (c) Getrennte Quelltexte je Art – mehr Pflege, gleicher Effekt wie (b).

**Cache-Version:** (a) Version im Pfad (`cache/<version>/…`, alte Ordner löschen). (b) **Gewählt:** Beidatei `<key>.version` mit der Programmversion; passt sie nicht, Daten verwerfen und neu schreiben. Einfacher, kein Ordner-Aufräumen.

**Auswahl:** (a) Nur Hüllquader je Körper/Fläche – hilft wenig bei einer großen Platte mit 500 Flächen. (b) **Gewählt:** Dreiecks-Suchbaum (BVH, f32) je Netz, einmal beim Netzbau erzeugt und am Körper zwischengespeichert, nach dem Muster `planora-drawing/src/raycast.rs`; Kanten und Ecken bekommen Hüllquader je Kantenzug als Vorfilter.

**Wackeliger Test:** erst reproduzieren (Schleife über viele Läufe, auch unter Last), dann Ursache beheben. Verdächtig: echtes Dateisystem in `%TEMP%`, Hintergrund-Fäden (`ThumbWorker`), Fall 5 (Druck in der Ansichtsmitte).

**Messungen:** GPU-Zeit per `wgpu::Features::TIMESTAMP_QUERY` in einem Release-Messtest (`#[ignore]`, wie die anderen Messtests); fehlt die Funktion auf dem Adapter, meldet der Test das und überspringt. Hülle: Messtest mit Kugel-/Torusflächen mit NURBS-Rand.

**Horn-Punkt:** abgehende Kurven an einem Spitzen-Pol nach einem Punkt kurz hinter dem Abgang (projiziert auf die Ebene senkrecht zur Achse) sortieren; die Normalenseite aus der Torus-Geometrie (`same_sense`, Lage des Pols) statt aus `normal(0, π)·z`. Test direkt an `node_frame`/Sortierung, weil Boolean den Punkt heute nicht erreicht.

## Randbedingungen

- Regeln aus `CLAUDE.md` des Repos: Texte nur über `tr!`/`msg!` (de/en), Kommentare deutsch, Logs englisch, ein Befehl = ein Rückgängig-Schritt, `cargo deny`, kein Autodesk-Material, Ubuntu bleibt unterstützt.
- Messtests laufen nur im Release (`#[ignore]`), Volltest `tools\pruefung.ps1` und `-Linux` vor dem Merge.
- Speicher beim Testen ≤ 80 %.
- Handtest nur nach Dennis' Go: Schließen während des Kaltbaus (Windows und WSL), erste Analyse nach frischem Treiber-Cache, Auswahl am großen Modell.

## Festlegungen nach der Umsetzer-Prüfung (Claudes Entscheidung)

1. **Hartes Beenden und Schreibvorgänge:** `PipelineCacheFile::save` schreibt schon über tmp + rename, und der Lader verwirft kaputte Dateien (`bad_pipeline_cache_files_are_ignored`). Beim Beenden setzt `on_exit` das Abbruch-Flag und nimmt die `SAVE`-Sperre. Erst dann wird hart beendet, so dass kein Speichern halb läuft. `_exit` unter Linux ist zulässig, weil alle App-Daten in `on_exit` schon geschrieben sind.
2. **Erst messen:** Die erste Aufgabe beim Shader misst die Kaltbauzeit je Analyseart, einmal mit `override`, einmal mit getrennter Quelle (frischer Cache-Ordner, Release, RTX 5080). Danach wird die schnellere Variante umgesetzt. Ziel: erste nutzbare Analyse kalt in höchstens 15 s; gesamter Bau nicht länger als heute. Wird das Ziel verfehlt, steht die Messung mit Begründung in `offene-punkte.md`.
3. **„Gleich aussehen“:** Vor dem Umbau rendert ein GPU-Test jede der 7 Modusstufen mit dem alten Shader als Referenzbild. Danach muss jede Stufe je Kanal um höchstens 1/255 abweichen. Eine andere Summenreihenfolge durch die Schleife ist erlaubt, solange diese Grenze hält.
4. **Pipeline noch nicht fertig:** Wie heute zeichnet die Ansicht den Körper normal, und die Statuszeile zeigt „Analyse wird vorbereitet …“. Das gilt künftig je Analyseart. Es gibt keine neuen Texte.
5. **Suchbaum:** Er entsteht zusammen mit dem Netz und hängt an ihm. Ein neues Netz bedeutet also einen neuen Baum, auch nach Rückgängig. Bei Gleichstand gilt dieselbe Reihenfolge wie bei der heutigen Brute-Force-Suche (kleinstes t, dann Flächen- und Dreiecksreihenfolge). Gemessen wird im Release mit `snap_timing.rs`. Ein Vergleichstest prüft, dass Brute Force und Baum auf vielen Strahlen dasselbe Ergebnis liefern.
6. **Wackeliger Test:** Abnahme sind 300 Läufe hintereinander, unter Last, alle grün. Lässt er sich nicht reproduzieren, werden die gefundenen Ursachen trotzdem beseitigt und die Läufe dokumentiert.
7. **Horn-Punkt:** Die Sortierung folgt derselben Regel wie sonst in `node_frame`, also dem Winkel um n ab e1. Am Spitzen-Pol zählt die Richtung zu einem Punkt kurz hinter dem Abgang, projiziert auf die Ebene senkrecht zur Achse. Der Test prüft, dass die Reihenfolge der Reihenfolge dieser projizierten Richtungen entspricht und dass sie gespiegelt und bei kleinen Störungen stabil bleibt.

## Was dem Umsetzer bleibt

- Genaue Form des BVH (Blattgröße, Aufteilung) und wo der Cache am Körper hängt.
- Ob der Kaltbau-Treiber-Cache für Messungen gezielt geleert werden kann; sonst Messung über einen frischen Cache-Ordner.
- Einzelheiten der Zeichenreihenfolge bei mehreren Analysearten gleichzeitig.
