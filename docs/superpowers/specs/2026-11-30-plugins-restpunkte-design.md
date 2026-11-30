# Plug-ins: Restpunkte vor dem Push (Design)

Stand 2026-11-30, Zweig `fix/plugins-restpunkte`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-rest`, ab master efe7bfa9.

## Warum

Dennis: Vor dem Push von master sollen alle offenen Plug-in-Punkte aus Etappe 1 bis 7 erledigt sein („Alle abarbeiten“, 2026-11-30). Die Schnittstelle `planora:plugin@1.0.0` ist eingefroren; was jetzt noch an Fehlern, Testlücken und Aufräumarbeit liegt, soll vor der ersten Auslieferung von 1.0 weg.

## Umfang

Quelle sind die Inventare in `.superpowers/sdd/plugins-restpunkte/` (nicht im Git), erstellt aus `docs/superpowers/offene-punkte.md` (Abschnitte „Plug-ins Etappe 1“ bis „Plug-ins Etappe 7“ und „Plug-in-Katalog“) und den geparkten Funden im Ledger von Etappe 7:

- `inventar-e1-katalog.md`: alle Zeilen.
- `inventar-e2.md`: nur Zeilen mit Quellzeile bis L3446. Der Rest (Fusion-Abweichungen, Bibliotheken, Löser, Messen) gehört nicht zu diesem Teilprojekt.
- `inventar-e3-e4.md`, `inventar-e5-e7.md`: alle Zeilen.

Abgearbeitet werden alle Punkte mit Status OFFEN, OPEN oder ZWEIG. Rund 190 Punkte, davon 34 aus dem nie gemergten Zweig `fix/plugins-kleinpunkte`.

## Nicht im Umfang

- HAND-Punkte (Handtests, Entscheidungen von Dennis): Sie kommen gesammelt zu Dennis.
- Z-001 Zeitleiste: Die Verlaufsleiste ist bisher bewusst je Körper gebaut (`offene-punkte.md`, Abschnitt „Verlaufsleiste und Feature-Baum“). Dennis hat am 2026-11-30 entschieden: Sie wird jetzt, noch vor dem Push, zu einer durchgehenden Zeitleiste wie in Fusion umgebaut. Das bekommt eine eigene Spec (`2026-11-30-zeitleiste-wie-fusion-design.md`) und einen eigenen Plan; dieser Plan hier fasst sie nicht an.
- Die übrigen offenen Punkte in `offene-punkte.md` (Fusion-Abweichungen, Bibliotheken, Löser, Messen) kommen nach Dennis' Entscheidung vom 2026-11-30 später, nicht vor diesem Push.
- Keine Änderung an der Schnittstelle `planora:plugin@1.0.0` (WIT): Nach dem Einfrieren ist nur Neues in 1.x erlaubt (Ruling 41). Ein Punkt, der die WIT ändern müsste, wird nicht umgesetzt, sondern als Kandidat für 1.1 in `offene-punkte.md` vermerkt.

## Ansatz

Gewählt wurde, alle Punkte abzuarbeiten statt erst zu sortieren (Dennis, 2026-11-30). Erwogen wurden:

- **Erst sortieren, dann nur das Wichtige:** schneller, aber Dennis wollte keinen Rest.
- **Zweig `fix/plugins-kleinpunkte` mergen:** 21 Konflikte, Paketcode inzwischen in `sdk/planora-plugin-package`. Darum werden seine vier Commits (ac887df7, 65d0f2db, 8b41ec03, 40fab9b3) sinngemäß auf den aktuellen Stand übertragen, nicht gemergt.

## Regeln

- Vor jedem Punkt prüfen, ob er auf dem aktuellen Stand noch zutrifft. Was nicht mehr zutrifft, wird nicht umgebaut, sondern im Bericht als VERALTET mit Grund vermerkt.
- Verhalten wie Autodesk Fusion. Texte nur über `tr!`/`msg!`, de und en. Kommentare deutsch.
- Dateiformat: alte Dateien bytegleich. Kein neues Format für diese Punkte.
- Paket-Prüfsummen (`tests/data/*.quelle-sha256`, `.pcplugin`) neu bauen, wenn ein Beispiel-Plug-in sich ändert.
- Jeder erledigte Punkt wird in `offene-punkte.md` durchgestrichen oder mit „erledigt (Commit)“ versehen.

## Fertig heißt

Alle OFFEN/ZWEIG-Punkte erledigt oder begründet als VERALTET vermerkt. Volle Prüfung grün auf Windows und WSL (fmt, clippy `-D warnings`, alle Tests, deny, Messtests im Release, Plug-ins und SDK). Merge nur auf „bitte mergen“.
