# Plug-in-Schnittstelle 1.0 – Design (neu zugeschnitten)

Stand 2026-11-26. Zweig `feature/plugins-1-0` ab master `b16db124`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-1-0`. Baut auf den Etappen 1–3 auf ([Etappe 1](2026-11-19-plugin-schnittstelle-design.md), [Etappe 2](2026-11-22-plugins-etappe-2-design.md), [Etappe 3](2026-11-25-plugins-etappe-3-design.md)) und auf der [Bedarfsanalyse](2026-11-26-plugin-bedarfsanalyse.md) (Kennungen Lü01–Lü53). Mit **Vorschlag (Claude)** markierte Festlegungen sind Claudes Entscheidung; alles andere hat Dennis entschieden.

## Warum

Die Bedarfsanalyse hat gezeigt: Für Schaltplan und Platine bräuchte die Schnittstelle 53 Ergänzungen, fast alle nur für die Elektronik. Dennis hat deshalb entschieden (2026-11-26): **Die Elektronik kommt fest ins Programm**, abwählbar in der Installation (der Code ist immer im Programm, die großen Daten – Bibliotheken, Footprints, 3D-Modelle – sind eine eigene Installer-Komponente „Elektronik“; ohne sie sind Schaltplan und Platine ausgeblendet). Die Plug-in-Schnittstelle bleibt für **kleinere Erweiterungen von Dennis und von Fremden**. Sie soll so vollständig werden, dass solche Plug-ins ohne neue PlanoraCAD-Versionen entstehen können, und dann als **1.0** eingefroren werden.

## Gelungen ist das Vorhaben, wenn

- die allgemein nötigen Lücken (unten) in den Etappen 4–7 gebaut sind;
- ein **Beispiel-Plug-in** ohne Programmänderung zeigt: Befehl im Kontextmenü und im Programm-Menü, Tooltip, Statuszeile mit Fortschritt, Einstellungsseite, Hintergrund-Aufgabe mit Abbrechen und Ergebnis als ein Rückgängig-Schritt, Datei stückweise lesen, einen Körper als Bauanleitung ins Modell setzen und nach einer Parameteränderung ersetzen (z. B. ein Zahnrad);
- die Schnittstelle als `planora:plugin@1.0.0` eingefroren ist; 0.2- und 0.3-Plug-ins laden weiter.

**Fehlschlag wäre:** Ein typisches Fusion-Add-in (Befehl mit Dialog, das Geometrie erzeugt oder Daten im Dokument hält) braucht nach 1.0 doch eine Programmänderung; 1.0 bricht 0.2/0.3; Funktionen nur für die Elektronik landen in der Schnittstelle.

## Entscheidungen von Dennis

1. Elektronik fest im Programm, Daten als abwählbare Installer-Komponente (2026-11-26). Die alte Entscheidung „Elektronik ist das erste Plug-in“ ist aufgehoben, Vorhaben 2 (Umzug) entfällt.
2. Die Schnittstelle wird für kleinere Plug-ins vervollständigt und als 1.0 eingefroren (2026-11-26).
3. **`model-write` gehört vor 1.0** (2026-11-26).

## Umfang (Etappen)

**Etappe 4 – Bedienung wie in Fusion:** Kontextmenü auf der Fläche (Lü16), Tooltips (Lü17), Statuszeile mit Meldung und Fortschritt (Lü20), Befehle in Programm-Menüs und Werkzeugleiste des Modells (Lü22), Einstellungsseite je Plug-in (Lü24), Zwischenablage für Text (Lü23), Ereignis bei Wechsel von Design, Einheit und Sprache (Lü12), Symbole für hell/dunkel und hohe DPI (Lü46), Arbeitsbereich in `run-command` (Lü15).

**Etappe 5 – Rechnen und Daten:** Hintergrund-Aufgaben `job` mit Fortschritt und Abbrechen (Lü01), Dateien stückweise (Lü03), eigener Datenordner (Lü04), Rückgängig über mehrere Aufrufe mit Schritt-Text samt Argumenten (Lü40), Dokument-Kennung und Stand mit „Ergebnis veraltet“ (Lü41), Wiederaufnahme nach Absturz (Lü48), Speicherbudget für Texte und Bildpfade (offen aus Etappe 3), Datum/Uhrzeit (Lü06, nach Frage 1).

**Etappe 6 – Modell schreiben (`model-write`):** wie in Etappe 1 skizziert: Körper als **Bauanleitung**, nicht als fertige Geometrie – (a) Profil aus Linien und Bögen mit Löchern, ausgetragen um eine Dicke, (b) mitgebrachtes Modell als STEP-Bytes oder Dreiecksnetz mit Lage (Lü29). Das Programm baut daraus echte Körper mit dem eigenen Kern, als Feature im Verlauf, ein Befehl = ein Rückgängig-Schritt. Nur Körper, die das Plug-in selbst eingefügt hat, darf es ersetzen und entfernen. Dazu: stabile Kennungen für Profile und Kurven beim Lesen (Lü42); Körper lesen und Abstände/Überschneidung durch das Programm (Lü30, soweit allgemein); Verhalten ohne installiertes Plug-in (Körper bleiben als eingefrorene Geometrie erhalten, Bezüge von Nutzer-Features überleben ein Ersetzen, soweit die Topologie gleich bleibt – **Vorschlag (Claude)**, Spec der Etappe legt es fest). Recht `model-write` mit Nachfrage beim ersten Gebrauch.

**Etappe 7 – Entwicklerwerkzeuge und 1.0:** SDK zum Mitnehmen und Packwerkzeug, Entwicklermodus (aus Ordner laden, neu laden, Protokoll), Test-Host für `cargo test` (Lü37), Absturz-Diagnose mit Stacktrace (Lü52), Lizenzhinweise in der Verwaltung (Lü51), Beispiel-Plug-in (siehe „Gelungen“), Einfrieren als 1.0.

**Nicht im Umfang (nur Elektronik, jetzt im Programm):** Lü02, Lü05, Lü07–Lü11, Lü13, Lü14, Lü18, Lü19, Lü21, Lü25–Lü28, Lü31–Lü36, Lü38, Lü39 (bleibt als Pflege in `offene-punkte.md`), Lü43–Lü45, Lü47, Lü49, Lü50, Lü53. Kommen sie später für fremde Plug-ins doch, gehen sie als Nebenversion nach 1.0 (Versionsregel).

## Offene Fragen an Dennis (vor Etappe 4/5)

1. Datum und Uhrzeit für Plug-ins (heute absichtlich 0) – Empfehlung: ja, auf die Sekunde gerundet, ohne eigenes Recht.
2. Speicher für Hintergrund-Aufgaben – Empfehlung: ein Budget je Plug-in, höchstens 4 GB.
3. Zwischenablage lesen – Empfehlung: nur beim Befehl „Einfügen“.
4. Netz-Hosts – Empfehlung: zusätzlich zur Liste im Manifest frei gewählte Hosts, jeder einzeln vom Nutzer freigegeben.

## Vorgehen je Etappe

Wie Etappe 3: eigene Spec (Brainstorming), Plan, Subagent-driven, Gesamtprüfung, Windows und Ubuntu voll prüfen, Handtest nach Dennis' Go, Merge auf „bitte mergen“, kein Push.

## Rahmen

Deutsch, Texte über `tr!`/`msg!` (de/en), jede Taste belegbar, wie Fusion, kein neues Dateiformat ohne Inhalt (`model-write` braucht voraussichtlich ein neues Format – nur für Dokumente mit Plug-in-Körpern), Versionsregel aus Etappe 3, kein CI, kein Push.

## Nicht-Ziele

Die Installer-Komponente „Elektronik“ (eigene Aufgabe, wenn die Platine nach master kommt). Elektronik-Funktionen in der Schnittstelle. Änderungen an `feature/platinen`.
