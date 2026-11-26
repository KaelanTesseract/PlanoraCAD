# Plug-in-Schnittstelle 1.0: vollständig vor der Plug-in-Entwicklung – Design

Stand 2026-11-26. Zweig `feature/plugins-1-0` ab master `b16db124`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-1-0`. Baut auf den Etappen 1–3 auf ([Etappe 1](2026-11-19-plugin-schnittstelle-design.md), [Etappe 2](2026-11-22-plugins-etappe-2-design.md), [Etappe 3](2026-11-25-plugins-etappe-3-design.md)). Mit **Vorschlag (Claude)** markierte Festlegungen sind Claudes Entscheidung; alles andere hat Dennis entschieden.

## Warum

Dennis will, dass die Plug-ins – zuerst Schaltplan und Platine – entstehen können, **ohne auf neue PlanoraCAD-Versionen zu warten**. Nicht nur der Vertrag soll stabil bleiben, sondern PlanoraCAD selbst: Alles, was die Elektronik-Plug-ins je vom Programm brauchen, ist vorher drin. Danach wird die Schnittstelle als 1.0 eingefroren.

## Gelungen ist das Vorhaben, wenn

- eine freigegebene **Bedarfsanalyse** jede Funktion von E1–E3 (gebaut auf `feature/platinen`), die geplanten E4–E12 und die Elektronik-Funktionen von Fusion einem Aufruf der Schnittstelle zuordnet, und jede Lücke einer Etappe;
- alle Lücken in den Etappen 4 bis n gebaut sind;
- ein **Probe-Plug-in „Platine“** ohne jede Programmänderung kann: ein Bauteil aus einer KiCad-Bibliothek (Ordner-Recht) platzieren, eine Leiterbahn verlegen, die Designregelprüfung im Hintergrund mit Fortschritt und Abbrechen laufen lassen, eine Gerber-Datei schreiben, den 3D-Körper der Platine mit Bohrungen und ein Bauteilmodell ins mechanische Modell setzen, Schaltplan und Platine nebeneinander mit gegenseitiger Hervorhebung zeigen;
- danach die Schnittstelle als **1.0** eingefroren ist (Versionsregel: ab dann nur Nebenversionen, die hinzufügen).

**Fehlschlag wäre:** Die Elektronik-Plug-ins brauchen nach 1.0 doch neue Programmfunktionen für Dinge, die schon in E1–E12 oder in Fusion standen; oder 1.0 bricht 0.2/0.3-Plug-ins; oder die Etappen bauen Funktionen auf Vorrat, die kein Plug-in braucht.

## Entscheidungen von Dennis

1. Ziel ist „PlanoraCAD selbst ändert sich nicht“, nicht nur „der Vertrag bricht nicht“ (2026-11-26).
2. **Weg C:** Bedarf erst vollständig auf Papier erfassen, dann bauen, und vor dem Einfrieren mit einem Probe-Plug-in beweisen (2026-11-26).

## Vorgehen (Approaches)

| Weg | Was | Für | Gegen |
|---|---|---|---|
| A | Bedarf auf Papier, dann bauen, einfrieren | alles vorab sichtbar | Papier scheitert an der Praxis (Gefühl, Tempo, umständliche Abläufe) |
| B | Elektronik sofort umziehen, unterwegs ergänzen | jede Lücke ist echt | Plug-in-Arbeit wartet ständig auf Programmversionen – genau das soll nicht sein |
| **C (gewählt)** | A plus Probe-Plug-in vor dem Einfrieren | Papier und Praxis | ein Wegwerf-Plug-in mehr |

## Ablauf

1. **Bedarfsanalyse** (eigenes Dokument `docs/superpowers/specs/2026-11-26-plugin-bedarfsanalyse.md`, Dennis gibt frei). Quellen:
   - der Code und die Specs auf `feature/platinen` (E1 Bibliotheken, E2 Schaltplan, E3 Platine), nur lesen;
   - der Grobplan `2026-11-13-platinen-grobplan.md` für E4–E12;
   - die Elektronik von Fusion (Schaltplan, Platine, Bibliotheken, Fertigung, 3D-Platine) als Maßstab;
   - die Liste „Plugin-System Ideen“ im Vault.
   Je Funktion eine Zeile: Funktion → benötigte Fähigkeit der Schnittstelle → vorhanden (Aufruf) / Lücke → Etappe. Dazu querliegende Anforderungen (Leistung bei großen Platinen, Speicher, Rückgängig, Dateigrößen, zwei Fenster).
2. **Etappen 4 bis n**: jede mit eigener Spec, eigenem Plan, Subagent-driven, Gesamtprüfung, Handtest nach Dennis' Go, Merge auf „bitte mergen“. **Vorschlag (Claude):** Schnitt nach Themen, etwa (a) Rechnen und Daten (`job`, Speicherbudget, Arbeitsbereich in `run-command`, große Daten), (b) Bedienung (Kontextmenü, Tooltips, Eigenschaftenfeld, Zwischenablage, Einstellungsseite, Statuszeile), (c) Modell (`model-write`, 3D-Körper, STEP), (d) Entwicklerwerkzeuge (SDK, Packwerkzeug, Entwicklermodus, Test-Host). Die endgültige Reihenfolge legt die Bedarfsanalyse fest.
3. **Probe-Plug-in „Platine“** (Wegwerfcode in `plugins/probe-platine`, nicht ausgeliefert): die Schritte aus „Gelungen“. Was dabei fehlt, kommt als letzte Etappe vor 1.0 dazu; dann erneut prüfen.
4. **Einfrieren als 1.0**: WIT `planora:plugin@1.0.0`, Doku „Stand 1.0“, Versionsregel ab 1.0 verbindlich.

## Festlegungen für die Planung (Vorschlag (Claude))

- **Umfang des ersten Plans:** nur Schritt 1, die Bedarfsanalyse. Ihre Freigabe durch Dennis ist ein harter Halt; die Etappen 4 bis n bekommen danach je eigene Spec und eigenen Plan.
- **Stichtag der Quellen:** der Stand von `feature/platinen` zu Beginn der Analyse (Commit wird im Dokument genannt); E4–E12 so, wie der Grobplan sie heute beschreibt. Ändert sich eins davon später, wird die Analyse nachgetragen.
- **Abwärtskompatibilität:** 1.0 lädt 0.2- und 0.3-Plug-ins weiter (der Host bindet dann drei Welten, wie heute zwei). Damit ist der Widerspruch zu „Fehlschlag“ aufgelöst.
- **Wo die Fachlogik liegt:** im Plug-in. Die Elektronik-Crates (`planora-eda`, `planora-eda-lib`, `planora-eda-convert`) sind reines Rust und werden später in das Plug-in gebaut; Gerber-Schreiber, Designregelprüfung, Entflechten und KiCad-Lesen sind Plug-in-Code. Das Programm stellt nur bereit, was ein Plug-in nicht selbst kann: Oberfläche, Modell und 3D-Körper, Dateien und Ordner, Hintergrund-Rechnen, Speicher und Zeit. Die Analyse prüft dabei, ob diese Crates nach `wasm32-wasip2` bauen und welche Programm-Crates sie brauchen (z. B. Geometrie aus `planora-kernel`); was nicht nach WebAssembly geht, wird als Lücke geführt (Programmdienst oder Auslagern).
- **Zielwerte:** mindestens die Messwerte der heutigen Platine auf `feature/platinen` (`board_perf.rs`: 2000 Bauteile, 6000 Pads, Ziehen unter 5 ms; `schematic_perf.rs`: 2000 Bauteile, 20 Blätter, 8000 Drähte), als Ziel für große Platinen das Fünffache (10 000 Bauteile). Die Analyse leitet daraus Grenzen für Speicher, Elemente und Hintergrund-Rechnen ab.
- **Was zählt als nötig:** eine Funktion, die in E1–E12 vorkommt oder die Fusion Electronics hat (Projektregel „genau wie Fusion“). Funktionen von Fusion außerhalb von E1–E12 werden mit Priorität „später“ geführt, aber ihre Schnittstellen-Lücken trotzdem vor 1.0 geschlossen, wenn sie den Vertrag betreffen. Nichts darüber hinaus.
- **Testdaten für das Probe-Plug-in:** eigene, kleine Daten im Repo (ein paar selbst geschriebene Footprints im KiCad-Format, eine Beispielplatine); kein Platinen-Code von `feature/platinen`, keine fremden Bibliotheken. Gebaut und geprüft auf `feature/plugins-1-0`.

## Nicht-Ziele

Der eigentliche Umzug der Elektronik (Vorhaben 2) – er beginnt erst nach 1.0. Keine Funktionen auf Vorrat, die weder E1–E12 noch Fusion Electronics braucht. Kein Merge von Platinen-Code nach master (Regel bleibt). Keine Änderung an `feature/platinen`.

## Rahmen

Wie in den Etappen 1–3: deutsch, Texte über `tr!`/`msg!` (de/en), jede Taste belegbar, wie Fusion, kein neues Dateiformat ohne Inhalt, Windows und Ubuntu voll prüfen, kein CI, Handtest nur nach Go, Merge nur auf „bitte mergen“, kein Push. 0.2- und 0.3-Plug-ins laufen auch unter 1.0 weiter (siehe Festlegungen).

## Dem Builder überlassen

Form der Bedarfsanalyse im Einzelnen, Schnitt der Etappen nach der Analyse, Umfang des Probe-Plug-ins über die genannten Schritte hinaus.
