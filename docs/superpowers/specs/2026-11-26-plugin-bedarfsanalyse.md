# Plug-in-Schnittstelle 1.0: Bedarfsanalyse

Stand 2026-11-26, nach Prüfung überarbeitet. Zweig `feature/plugins-1-0`. Gehört zum Design [Plug-in-Schnittstelle 1.0](2026-11-26-plugin-schnittstelle-1-0-design.md) (Schritt 1, „Bedarfsanalyse“). Dennis gibt dieses Dokument frei; erst danach beginnen die Etappen.

## 1. Kopf

**Zweck.** Die Elektronik (Schaltplan, Platine und alles danach) soll als Plug-in entstehen, ohne dass PlanoraCAD selbst sich dabei noch ändert. Dieses Dokument sagt deshalb für jede Elektronik-Funktion: Was muss das **Programm** dafür bereitstellen? Gibt es das in der Schnittstelle 0.3 schon? Wenn nicht: In welcher Etappe kommt es dazu? Die Fachlogik (Netzliste, Prüfregeln, Gerber, KiCad lesen, Entflechten) liegt im Plug-in und ist hier nie eine Lücke.

**Quellen und Stichtag.**

- Elektronik E1 bis E3: Zweig `feature/platinen`, Commit `da98ee68` (Specs, Code, Tastenbelegung; nur gelesen).
- E4 bis E12: Grobplan `2026-11-13-platinen-grobplan.md` auf demselben Stand, dazu die Roadmap im Vault (E12 steht nur dort).
- Fusion Electronics: eigene Beschreibung der Funktionen von Fusion (Schaltplan, Bibliothek, Platine, Entflechten, Flächen, Regeln, 3D-Platine, Mechanik, Fertigung, Simulation, Skripte), in eigenen Worten, ohne Material von Autodesk.
- Schnittstelle heute: `crates/planora-plugin-api/wit-0.3/plugin.wit` (Paket `planora:plugin@0.3.0`), `docs/plugins/entwickler.md`, `docs/superpowers/offene-punkte.md` (Plug-ins Etappe 1 bis 3), Vault „Plugin-System Ideen“; dazu Host-Code: `crates/planora-plugin-host/src/runtime.rs` (WASI-Einstellungen), `crates/planora-app/src/plugin_canvas.rs` (wohin Flächen-Aufrufe wirken), `crates/planora-app/src/plugin_dialog.rs` (Dialogplatz), `crates/planora-project` (Autosave mit Plug-in-Abschnitten).
- Bauversuch: `cargo build --locked --target wasm32-wasip2 -p <crate>` für `planora-eda`, `planora-eda-lib`, `planora-eda-convert` auf `da98ee68`, in einem eigenen Zielordner.

Ändert sich `feature/platinen` oder der Grobplan, wird diese Analyse nachgetragen.

**Lesehilfe.**

- **K01 … K61** sind Fähigkeiten des Programms (Abschnitt 3). **Lü01 … Lü53** sind Lücken (Abschnitt 8).
- Funktions-Kennungen kommen aus den Teilberichten: `E1-01` … `E3-27` (gebaut auf `feature/platinen`), `E4.1` … `E12.1` (Grobplan), `S`, `L`, `P`, `R`, `F`, `D`, `T`, `C`, `M`, `Si`, `A` (Fusion; `L01` ist eine Fusion-Funktion, keine Lücke).
- **vorhanden** heißt: Es gibt den Aufruf in der WIT 0.3, und er reicht; der Name steht wörtlich in Backticks (`schnittstelle.funktion`, Exporte ohne Punkt, Typen mit `typ::fall`).
- **teilweise** heißt: Ein Teil ist da, der Rest ist eine Lücke. **Lücke** heißt: fehlt ganz. **Plug-in** heißt: Das Programm muss dafür nichts liefern.
- **vertragsrelevant ja** heißt: Die Lücke ändert die WIT (neue Funktion, neues Feld, neuer Export) **oder eine dokumentierte Regel des Vertrags** (Grenzen, Verhalten der Fläche, Rechte). Solche Lücken schließen alle vor 1.0, auch wenn die Funktion nur „später“ kommt.
- **Etappe 4 … 11** sind die Bau-Etappen der Schnittstelle (Abschnitt 9). Nicht zu verwechseln mit den Elektronik-Teilprojekten E4 … E12.
- **Priorität:** „nötig“ = steht in E1 bis E12 (bei Fusion-Zeilen mit dem Teilprojekt). „später h/m/n“ = Fusion hat es, E1 bis E12 nicht (hoch, mittel, niedrig).
- **Annahme:** Die Elektronik ist **ein** Plug-in mit den Arbeitsbereichen Schaltplan und Platine (Frage 1). Werden es mehrere, kommt Lü53 dazu.

## 2. Kurzfassung

- Die Schnittstelle 0.3 trägt die Grundlagen: Arbeitsbereiche mit Fläche und Ebenen, Werkzeuge, Auswahl und Ziehen durch das Programm, Dialoge mit Tabelle und Vorschau, Dokumentabschnitt mit Rückgängig, Datei- und Ordnerzugriff, Netz-Abruf, Skizzenprofile lesen. Von 61 Fähigkeiten sind aber nur 6 ohne Einschränkung vorhanden, 20 teilweise, 34 fehlen, eine braucht das Programm nicht.
- Die wichtigsten Lücken: **Hintergrund-Rechnen** (`job`, Lü01), **Dokument-Kennung und Rückgängig über mehrere Aufrufe** (Lü40, Lü41), **große Daten** (Lü02–Lü04), **Modell schreiben** samt Verhalten ohne Plug-in (Lü28–Lü31), **Bedienelemente** (Lü16–Lü24, Lü49), **zwei Fenster** (Lü25), **Ziehen, Maustasten und Hervorheben wie in Fusion** (Lü08, Lü09, Lü43).
- WebAssembly: Alle drei Elektronik-Crates bauen unverändert nach `wasm32-wasip2`. Zur Laufzeit fehlen Dateien (kein `std::fs`), Datum (die Wanduhr steht absichtlich auf 0) und Fäden; ein Absturz in einem fremden Leser lässt sich nicht abfangen.
- Bei 10 000 Bauteilen reichen mehrere Grenzen nicht (Punkte, Abschnitt, Dateizugriff, Befehle, Zeit). Die Zahlen sind geschätzt; eine **Leistungs-Probe am Ende von Etappe 5** misst sie, bevor die Grenzen endgültig sind.
- 53 Lücken, davon 50 vertragsrelevant. Etappen: 4 Rechnen, Daten, Dokument · 5 Fläche und Eingabe (mit Leistungs-Probe) · 6 Bedienelemente · 7 Fenster, Dateien von außen, Ausgabe · 8 Modell · 9 Netz und Außenwelt · 10 Entwicklerwerkzeuge · 11 Probe-Plug-in, Nacharbeit, Einfrieren.
- Das Probe-Plug-in „Platine“ kann die sechs Schritte aus dem Design und zusätzlich: 10 000 Bauteile flüssig ziehen, speichern und zurücknehmen; Kontextmenü, Eigenschaften-Seitenleiste, Feld auf der Fläche und Zwischenablage; eine 80-MB-Datei stückweise lesen; ein Blatt als PDF. 0.2- und 0.3-Plug-ins laufen daneben weiter.
- Zehn Fragen an Dennis (Abschnitt 10), allen voran: ein Plug-in oder mehrere, externe Programme, Datenordner ohne Rückfrage.

## 3. Fähigkeiten-Katalog

Spalte „WIT 0.3“ nennt die Aufrufe wörtlich. „Vertr.“ = vertragsrelevant.

### 3.1 Zeichenfläche und Lagen

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K01 | Arbeitsbereich mit eigener Fläche und Werkzeugleiste | teilweise | `registration` (`workspaces`), `workspace`, `toolbar-group`, `on-canvas` (`workspace-activated`, `workspace-deactivated`); fehlt: Symbole für hell/dunkel und hohe DPI (heute ein PNG bis 256 × 256) | ja |
| K02 | Zeichenelemente: Linie, Linienzug, Bogen, Kreis, Fläche mit Löchern, Text (Drehung, 9 Anker), Bild | teilweise | `canvas.upsert`, `canvas.remove`, `canvas.clear-layer`; fehlt: gespiegelter Text, Bild aus Bytes (heute nur Pfad im Paket) | ja |
| K03 | Ebenen mit Farbe, Sichtbarkeit, Wählbarkeit, Reihenfolge | vorhanden | `canvas.set-layers`, `layer-info`, `layer-color`, `color-role` | nein |
| K04 | Ansicht, Raster, Fang | teilweise | `canvas.fit-view`, `canvas.set-grid`, `canvas.set-snap-points`, `view-changed`; `set-grid` kennt nur eine Weite. Fehlt: Sprung/Zoom auf einen Bereich; feines Raster mit Alt, Zoll-Raster, Ursprung, Darstellung Punkte/Linien | ja |
| K05 | Ansicht von unten (gespiegelt) | Lücke | – | ja |
| K06 | Textmaß (Breite eines Texts in mm) | Lücke | – | ja |
| K07 | Thema hell/dunkel und Anzeigeeinheit (mm/Zoll, Dezimaltrenner), mit Änderungsereignis | Lücke | `host-info` hat nur `language` | ja |

### 3.2 Eingabe und Werkzeuge

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K08 | Werkzeuge mit Zeiger- und Tasten-Ereignissen | teilweise | `canvas.begin-tool`, `canvas.end-tool`, `on-canvas` (`pointer-down`, `pointer-up`, `pointer-move`, `key`, `tool-ended`), `pointer` (`raw`, `snap`, `mods`); fehlt: Taste losgelassen (`key` meldet nur Drücken) | ja |
| K09 | Auswahl durch das Programm, Aufleuchten unter dem Zeiger, Hervorheben | teilweise | `selection-changed`, `canvas.set-selection`, `canvas.want-hover` (meldet nur Bewegungen), `color-role` (`highlight`). Fehlt: eine Menge von Kennungen hervorheben, ohne neu zu senden; heute hieße „Netz GND hell“ alle seine Elemente neu `upsert`, bei 100 000 Elementen über 200 ms | ja |
| K10 | Ziehen durch das Programm | teilweise | `canvas.set-drag-layer`, `drag-finished`; fehlt: Zwischenstand beim Ziehen (Luftlinien folgen), Drehen/Spiegeln während des Ziehens | ja |
| K11 | Rechts- und Mittelklick im Werkzeug selbst behandeln, Doppelklick | Lücke | Rechtsklick beendet heute jedes Werkzeug (`tool-ended` mit `context`); kein Doppelklick-Ereignis | ja |
| K12 | Hinweis am Zeiger | teilweise | `canvas.set-cursor-hint`: ein Hinweis je Plug-in, ohne `workspace` und ohne Argumente (`plugin_canvas.rs`); mit zwei Fenstern zu wenig | ja |
| K13 | Befehle mit belegbaren Tasten, je Arbeitsbereich | teilweise | `command` (`shortcut`, `workspace`), `run-command`; fehlt: Arbeitsbereich in `run-command`, mehr als 100 Befehle, Pfeiltasten belegbar | ja |
| K14 | Befehlsplätze: Programm-Menüs (Einfügen, Datei), Modell-Werkzeugleiste, Registerkarten im Arbeitsbereich | Lücke | heute nur Menü „Zusatzmodule“ und `toolbar-group` | ja |
| K15 | Arbeitsbereich wechseln (Strg+1/2, „Zum Modell“) | Lücke | – | ja |

### 3.3 Bedienelemente

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K16 | Kontextmenü auf der Fläche (und Auswahlliste am Zeiger) | teilweise | Ereignis `context` in `canvas-event`; das Menü selbst fehlt | ja |
| K17 | Tooltips an Flächen-Elementen | Lücke | – | ja |
| K18 | Seitenleisten: nicht modal, andockbar, mehrere zugleich (Eigenschaften, Lagen, Übersicht, Fehler, Platzieren), Mehrfachwerte „verschieden“, Fortschrittsbalken | teilweise | `ui.open-dialog`; alle Plug-in-Dialoge teilen einen Platz (`plugin_dialog`), höchstens 200 Felder | ja |
| K19 | Tabellen und lange Listen: sortieren, filtern, gruppieren, mehrere wählen, Doppelklick, Zellen bearbeiten, virtuell über 10 000 Zeilen | teilweise | `field-kind` (`table`), eine Zeile wählbar, höchstens 10 000 Zeilen | ja |
| K20 | Statuszeile, Meldung mit Knopf („Zeigen“) und Verlauf, Fortschritt | teilweise | `ui.message` | ja |
| K21 | Dokumentbaum mit Ordnern, Symbolen, Rechtsklick-Befehlen, Auge, Auswahlzustand | teilweise | `tree`, `on-tree`, `workspace-tree`, `on-workspace-tree`, `tree-node` (`commands`, `visible`); fehlt: Zeile als gewählt markieren | ja |
| K22 | Befehlszeile | teilweise | über eine Seitenleiste mit Textfeld (K18) machbar | nein |
| K57 | Eingabefelder direkt auf der Fläche wie in Fusion (Bahnbreite, Maß, Winkel beim Zeichnen; Tab wechselt) | Lücke | – | ja |
| K58 | Barrierefreiheit: Seitenleisten, Tabellen und Felder ganz mit der Tastatur bedienbar, Namen für Bildschirmleser | Lücke | – | ja |

### 3.4 Dialoge

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K23 | Dialoge: Text, Zahl mit Einheit und Formel, Auswahl, Schalter, Knöpfe, Gruppe, Tabelle, Vorschau, „Im Modell wählen“; Rückfrage-Schleife | vorhanden | `ui.open-dialog`, `ui.close-dialog`, `handle-dialog`, `field-kind` (`text`, `number`, `choice`, `toggle`, `buttons`, `table`, `group`, `preview`, `pick`). Grenze 200 Einträge je Auswahl: lange Listen (Bauformen) gehen als Tabelle | nein |
| K24 | 3D-Vorschau eines Bauteilmodells (STEP) im Dialog | Lücke | – | ja |

### 3.5 Fenster, zwei Flächen, Cross-Probing

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K25 | Arbeitsbereich in eigenem Fenster, zwei Flächen gleichzeitig sichtbar, mit Fokus, Tastenziel und Zeigerhinweis je Fenster | Lücke | – | ja |
| K26 | Cross-Probing: Auswahl einer Fläche färbt die andere | teilweise | geprüft in `plugin_canvas.rs` (`apply`): `canvas.set-selection` und `canvas.upsert` schreiben in den Speicher des genannten `workspace` **im aktiven Tab**, auch wenn er gerade nicht gezeigt wird; zu sehen ist das erst nach dem Wechsel. Braucht K25 und zum Färben K09 | nein |

### 3.6 Dokument, Rückgängig, Datei

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K27 | Eigener Abschnitt im Dokument; ein Befehl = ein Rückgängig-Schritt; Undo-Ereignis; Schema-Umstellung | vorhanden | `document.get`, `document.begin`, `document.set`, `document.commit`, `document.rollback`, `document.remove`, `on-document` (`changed-by-undo`), `section-upgrade` | nein |
| K28 | Großer Abschnitt in Teilen (nur Geändertes speichern und im Verlauf halten), Grenze 512 MiB, Schema je Teil | Lücke | heute ein Block, 64 MiB je Plug-in | ja |
| K53 | Rückgängig-Schritt über mehrere Aufrufe (Live-Änderung in der Seitenleiste, Job-Ergebnis) und Schritt-Text mit Argumenten („R12 verschieben“) | Lücke | eine Transaktion lebt nur in einem Aufruf (`entwickler.md`, Abschnitt Werkzeuge); `document.begin` nimmt nur einen Schlüssel ohne Argumente | ja |
| K54 | Dokument-Kennung und Stand: Aufrufe und Ergebnisse einem Dokument und Stand zuordnen, Regel „Ergebnis veraltet“ | Lücke | `document.*` wirkt immer im aktiven Tab (`entwickler.md`, Regeln 1 und 2) | ja |
| K56 | Wiederherstellung nach Absturz | teilweise | Autosave des Programms schreibt die Plug-in-Abschnitte mit (`planora-project`, Test `plugin_sections.rs`); fehlt: atomares Schreiben im Datenordner, Zustand des Plug-ins (offenes Werkzeug, ungespeicherte Seitenleiste) nach einer Panik der Hauptinstanz wieder aufnehmen | ja |

### 3.7 Dateien, Ordner, Formate

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K29 | Datei wählen, lesen, schreiben | vorhanden | `ui.choose-file`, `files.read`, `files.write`, `request-result` (`file`) | nein |
| K30 | Ordner auflisten, lesen, schreiben | teilweise | `folder.list`, `folder.read`, `folder.write`, Recht `fs-folder`; fehlt: mehrere Ordner, Ordner je Aktion wählen (Ausgabe), löschen/umbenennen, Filterwahl im Datei-Dialog | ja |
| K31 | Große Dateien stückweise lesen und schreiben (Position, Länge) | Lücke | heute 64 MiB je Aufruf, immer ganz | ja |
| K32 | Eigener Daten- und Zwischenspeicher-Ordner des Plug-ins, dauerhafte Benutzerdaten (Favoriten, eigene Bibliothek) | Lücke | – | ja |
| K33 | Fremdformate (KiCad, Gerber, Excellon, CSV, ZIP, DSN/SES, IPC-2581) | Plug-in | Fachlogik; braucht nur K29 bis K31 | nein |
| K55 | Dateien von außen: Ziehen und Ablegen auf Fläche oder Fenster, Dateizuordnung (Doppelklick auf `.kicad_pro`), Fremdformat in „Öffnen“/„Importieren“ des Programms anmelden (neuer Export) | Lücke | – | ja |

### 3.8 Netz

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K34 | HTTPS-Abruf an Hosts aus dem Manifest | vorhanden | `net.get`, Recht `net`, `request-result` (`http`) | nein |
| K35 | Netz erweitert: Methode, Kopfzeilen, Rumpf (POST, Schlüssel); Download direkt in eine Datei mit Fortschritt und Abbruch; vom Nutzer freigegebene Hosts | Lücke | – | ja |
| K36 | Geheimnisse speichern (API-Schlüssel) | Lücke | – | ja |
| K37 | Link im Browser öffnen | Lücke | – | ja |

### 3.9 Hintergrund-Rechnen und Außenwelt

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K38 | Hintergrund-Rechnen (`job`): eigene Instanz, Fortschritt, Abbrechen, Ergebnis über `on-result`, mehrere parallel, ohne 5-s-Grenze; ein Absturz trifft nur den Job | Lücke | heute 5 s je Befehl | ja |
| K39 | Externes Programm starten (Freerouting, ngspice) mit Ein- und Ausgabedateien, Abbruch | Lücke | – | ja |
| K61 | Plug-in-Kommunikation und gemeinsames Rückgängig zwischen Plug-ins | Lücke | – (nur nötig, wenn die Elektronik mehrere Plug-ins wird, Frage 1) | ja |

### 3.10 Modell lesen, schreiben, 3D

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K40 | Modell lesen: Skizzen, Profile, Änderungen | teilweise | `model.sketches`, `model.profiles`, `on-model`, Recht `model-read`, `field-kind` (`pick`); `picked` (`profile`) ist ein Index in der Profilliste und nach einer Skizzenänderung nicht stabil. Fehlt: stabile Kennung für Profil und Kurve | ja |
| K41 | Körper schreiben: aus Profil und Dicke mit Löchern (auch Drehen), Name, Farbe/Textur, Stücklisten-Angaben, im Baum, ändern, löschen, ein Rückgängig-Schritt; Verhalten ohne installiertes Plug-in; Bezüge von Nutzer-Features auf Plug-in-Körper über Updates | Lücke | `right` (`model-write`) gibt es, aber keine Funktion; `rights.request` antwortet `denied` | ja |
| K42 | STEP-Teile einsetzen mit Lage (Matrix, Rückseite gespiegelt), Instanzen teilen die Geometrie, Lage einzeln nachführen | Lücke | – | ja |
| K43 | Körper lesen (Hülle, Löcher), Überschneidung durch das Programm prüfen, Körper im 3D hervorheben | Lücke | – | ja |
| K44 | STEP-Export gewählter Körper | Lücke | – | ja |

### 3.11 Zwischenablage, Drucken, Einstellungen

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K45 | Zwischenablage (Text mit eigener Kennung) lesen und schreiben, Strg+C/X/V an das Plug-in | Lücke | – | ja |
| K46 | PDF aus Zeichenbytes (Seiten, Maßstab), Drucken | Lücke | – | ja |
| K47 | Einstellungsseite des Plug-ins in den Programm-Einstellungen | Lücke | – | ja |

### 3.12 Uhr, Leistung, Grundlagen, Werkzeuge

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K48 | Monotonuhr und Warten | vorhanden | WASI `monotonic-clock` (auf 1 ms gerundet), Warten nur innerhalb der Frist | nein |
| K49 | Datum und Uhrzeit | Lücke | WASI-Wanduhr steht **absichtlich** fest auf 0 („damit es keine Uhrzeit erfährt“, `FesteWanduhr` in `runtime.rs`); Frage 4 | ja |
| K50 | Grenzen für große Platinen (Punkte, Texte, Befehle, Zeit, Netz, Arbeitsbereiche, Felder) | teilweise | Grenzen in `entwickler.md`; Werte siehe Abschnitt 6 | ja |
| K51 | Texte, Sprache, Protokoll, Rechte | teilweise | `i18n.text`, `host-info` (`language`), `log.write`, `ui.message`, `rights.request`, `rights.granted`; fehlt: Ereignis bei Sprachwechsel | ja |
| K52 | Entwicklerwerkzeuge: SDK, Packwerkzeug, Entwicklermodus (aus Ordner laden, neu laden), Test-Host ohne Oberfläche | Lücke | – | nein |
| K59 | Lizenzhinweise mitgelieferter und geladener Bibliotheken in der Plug-in-Verwaltung | Lücke | Manifest kennt keine solchen Angaben | ja |
| K60 | Absturz-Diagnose für Autoren (Trap mit Stacktrace und Funktionsnamen) | Lücke | – | nein |

**Zählung:** 61 Fähigkeiten: 6 vorhanden, 20 teilweise, 34 Lücke, 1 Plug-in. Beim fehlenden Teil betreffen 50 den Vertrag (Spalte „Vertr.“ = ja).

## 4. Zuordnung Funktion → Fähigkeit → Status → Etappe → Priorität

„Et.“ = Etappe, in der die letzte nötige Lücke schließt; „–“ = alles vorhanden.

### 4.1 E1 Bauteile und Bibliotheken (24)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E1-01 | Fenster Bauteilbibliothek, Menü Einfügen, überall | K13, K14, K18 | Lücke Lü18, Lü22 | 6 | nötig |
| E1-02 | Suche mit Werterkennung | K23 | vorhanden (`field-kind::text`, `handle-dialog`) | – | nötig |
| E1-03 | Filter (Art, Montage, Quelle) | K23 | vorhanden (`field-kind::choice`, `toggle`) | – | nötig |
| E1-04 | Favoriten, zuletzt benutzt (dauerhaft) | K32 | Lücke Lü04 | 4 | nötig |
| E1-05 | Trefferliste bis 300 000 Zeilen, virtuell | K19 | Lücke Lü19 | 6 | nötig |
| E1-06 | 2D-Vorschau Symbol und Lötfläche | K23 | vorhanden (`field-kind::preview`) | – | nötig |
| E1-07 | 3D-Vorschau STEP, Laden im Hintergrund | K24, K38, K35 | Lücke Lü32, Lü01, Lü33 | 9 | nötig |
| E1-08 | Detailanzeige, Werteingabe mit Einheit | K23 | vorhanden (`field-kind::label`, `text`) | – | nötig |
| E1-09 | Zum Dokument hinzufügen (Kopie bis 64 MiB je Bauteil) | K27, K28 | Lücke Lü02 | 4 | nötig |
| E1-10 | Bibliothek im Hintergrund laden, Download (Linux), Fehlertext | K38, K32, K35, K20 | Lücke Lü01, Lü04, Lü33, Lü20 | 9 | nötig |
| E1-11 | Große Bibliothek (80 MB) mit Positionslesen | K31, K32 | Lücke Lü03, Lü04 | 4 | nötig |
| E1-12 | Fenster „Bauteil importieren“ (Menü Datei, auch Datei ablegen) | K29, K14, K55 | Lücke Lü22, Lü47 | 7 | nötig |
| E1-13 | Import Schritt 2, fremde Leser mit Absturzschutz | K29, K23, K38, K54 | Lücke Lü01, Lü41 | 4 | nötig |
| E1-14 | Eigene Bauteile im Benutzerordner | K32 | Lücke Lü04 | 4 | nötig |
| E1-15 | Baum „Elektronik → Bauteile“ mit Symbol | K21, K01 | Lücke Lü46 (sonst `tree`, `tree-node`) | 6 | nötig |
| E1-16 | Rechtsklick im Baum: Bauform, Wert, Entfernen | K21, K23 | vorhanden (`tree-node.commands`, `on-tree`, `ui.open-dialog`) | – | nötig |
| E1-17 | Baumzeile ↔ Auswahl im Plan | K21, K09 | Lücke Lü21, Lü43 | 6 | nötig |
| E1-18 | Hinweis „neuere Fassung“ (Hintergrundprüfung) | K38, K21 | Lücke Lü01 | 4 | nötig |
| E1-19 | Einstellungsabschnitt Bibliothek mit Fortschritt | K47, K20, K38, K32 | Lücke Lü24, Lü20, Lü01, Lü04 | 6 | nötig |
| E1-20 | 3D-Modelle bei Bedarf laden, 3 parallel, Cache | K35, K32, K38 | Lücke Lü33, Lü04, Lü01 | 9 | nötig |
| E1-21 | Bauteil-Kopien im Dokument (zusammen bis 256 MiB) | K27, K28 | Lücke Lü02 | 4 | nötig |
| E1-22 | Werte, Einheiten, Sprache | K51, K07 | Lücke Lü12 | 5 | nötig |
| E1-23 | Texte de/en (auch Sprachwechsel), jede Taste belegbar | K51, K13 | Lücke Lü07, Lü12 | 5 | nötig |
| E1-24 | Leser fremder Formate, Umwandler (Bauzeit), Lizenzangaben | K33, K59 | Lücke Lü51 | 10 | nötig |

### 4.2 E2 Schaltplan (42)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E2-01 | Entwurf neu, umbenennen, entfernen | K21, K23, K27 | vorhanden (`on-tree`, `ui.open-dialog`, `document.commit`) | – | nötig |
| E2-02 | Arbeitsbereich Schaltplan, Strg+1 von überall | K01, K15 | Lücke Lü26 | 7 | nötig |
| E2-03 | Zoom, Verschieben, F6, Sprung zum Blattpunkt | K04 | Lücke Lü13 | 5 | nötig |
| E2-04 | Zeichnen mit 10 Farbrollen hell/dunkel, Textbreite | K02, K03, K06, K07 | Lücke Lü11, Lü12 | 5 | nötig |
| E2-05 | Raster 1,27 mm als Punkte, fein mit Alt, mm/Zoll | K04, K07 | Lücke Lü12, Lü44 | 5 | nötig |
| E2-06 | Registerkarten Entwurf/Prüfen/Dokument, Symbole, Tooltips mit Taste | K01, K14 | Lücke Lü22, Lü46 | 6 | nötig |
| E2-07 | Hinweise am Zeiger, abschaltbar | K12, K47 | Lücke Lü24 | 6 | nötig |
| E2-08 | Blattrahmen, Schriftfeld (Text einpassen) | K02, K06 | Lücke Lü11 | 5 | nötig |
| E2-09 | Seitenleisten, andock- und abdockbar, mit Tastatur bedienbar | K18, K58 | Lücke Lü18, Lü50 | 6 | nötig |
| E2-10 | Kontextmenü | K16 | Lücke Lü16 | 6 | nötig |
| E2-11 | 63 Tasten-Aktionen, Pfeil-Schieben | K13 | Lücke Lü07, Lü15 | 5 | nötig |
| E2-12 | Bauteile platzieren (Seitenleiste, Geisterbild) | K18, K08 | Lücke Lü18 | 6 | nötig |
| E2-13 | Rechtsklick dreht, Mittelklick spiegelt am Zeiger | K11 | Lücke Lü09 | 5 | nötig |
| E2-14 | Gatter nacheinander setzen | K08 | vorhanden (`canvas.begin-tool`) | – | nötig |
| E2-15 | Verschieben, Gummiband, Pfeile, Alt fein, Schritt „R12 verschieben“ | K10, K13, K53 | Lücke Lü08, Lü15, Lü40 | 5 | nötig |
| E2-16 | Kopieren/Einfügen (JSON) | K45 | Lücke Lü23 | 6 | nötig |
| E2-17 | Löschen (Entf im Arbeitsbereich) | K13, K27 | Lücke Lü15 | 5 | nötig |
| E2-18 | Ersetzen mit Pin-Liste | K23 | vorhanden (`field-kind::table`) | – | nötig |
| E2-19 | Bauform ändern | K18 | Lücke Lü18 | 6 | nötig |
| E2-20 | Ausrichten, Verteilen (auch auf der Platine) | K13 | Lücke Lü15 | 5 | nötig |
| E2-21 | Eigenschaften-Leiste mit Mehrfachwerten, Live-Änderung | K18, K53 | Lücke Lü18, Lü40 | 6 | nötig |
| E2-22 | Bauteiltext neu setzen | K08 | vorhanden (`canvas.begin-tool`) | – | nötig |
| E2-23 | Neu nummerieren mit Vorschau | K23 | vorhanden (`field-kind::table`, `preview`) | – | nötig |
| E2-24 | Draht-Werkzeug (Fang, Doppelklick, Knickform per Rechtsklick) | K08, K11 | Lücke Lü09 | 5 | nötig |
| E2-25 | Verbindungspunkte | K02 | vorhanden (`canvas.upsert`) | – | nötig |
| E2-26 | Name mit Rückfrage „Netze verbinden?“ | K23, K27 | vorhanden (`handle-dialog`, `document.begin`) | – | nötig |
| E2-27 | Wert eintippen (Feld am Bauteil) | K57 | Lücke Lü49 | 6 | nötig |
| E2-28 | Querverweis, Klick springt aufs Blatt | K08, K04 | Lücke Lü13 | 5 | nötig |
| E2-29 | Text, Linie, Texteingabe | K08, K23 | vorhanden (`canvas.begin-tool`, `ui.open-dialog`) | – | nötig |
| E2-30 | Versorgungssymbole, Hinweis beim Darüberfahren | K17 | Lücke Lü17 | 6 | nötig |
| E2-31 | Nicht-verbinden-Marke | K08 | vorhanden (`canvas.begin-tool`) | – | nötig |
| E2-32 | Bus, Mitgliederliste am Abzweig, Auffächern | K16, K23 | Lücke Lü16 | 6 | nötig |
| E2-33 | Blätter (Liste, Dialoge, Baum) | K21, K18 | Lücke Lü18 | 6 | nötig |
| E2-34 | Module, Doppelklick öffnet | K08, K11 | Lücke Lü09 | 5 | nötig |
| E2-35 | Entwurfsübersicht mit Filter und Sprung | K18, K19, K04 | Lücke Lü18, Lü19, Lü13 | 6 | nötig |
| E2-36 | Auswahl, Rahmen, Auswahlfilter, Durchschalten | K09 | Lücke Lü39 (sonst `selection-changed`, `layer-info`); Durchschalten im Probe prüfen | 5 | nötig |
| E2-37 | Mitlaufende Prüfung mit Markern | K02 | vorhanden (`canvas.upsert`) | – | nötig |
| E2-38 | Volle Prüfung, Fehler-Leiste gruppiert, Sprung, Hervorheben | K18, K19, K04, K09 | Lücke Lü18, Lü19, Lü13, Lü43 | 6 | nötig |
| E2-39 | Prüf-Matrix, Netzklassen-Tabelle | K19 | Lücke Lü19 | 6 | nötig |
| E2-40 | Meldungen genehmigen | K27 | vorhanden (`document.set`) | – | nötig |
| E2-41 | PDF aller Blätter | K46, K29 | Lücke Lü27 | 7 | nötig |
| E2-42 | „Zum Modell“ | K15 | Lücke Lü26 | 7 | nötig |

### 4.3 E3 Platine (27)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E3-01 | Arbeitsbereich Platine, Strg+2, Baum | K01, K15, K21 | Lücke Lü26 | 7 | nötig |
| E3-02 | Zoom, F6, Raster 0,5/0,1 mm, Ansicht von unten | K04, K05 | Lücke Lü10, Lü44 | 5 | nötig |
| E3-03 | Zeichnen mit Farben je Lage, gespiegelter Text | K02, K03, K07 | Lücke Lü10, Lü12 | 5 | nötig |
| E3-04 | Registerkarten, Zähler „12 von 18 platziert“ | K14, K20 | Lücke Lü22, Lü20 | 6 | nötig |
| E3-05 | Seitenleiste Lagen, nächste/vorige Lage | K18, K03 | Lücke Lü18 | 6 | nötig |
| E3-06 | Seitenleisten Eigenschaften, Übersicht, Fehler | K18, K58 | Lücke Lü18, Lü50 | 6 | nötig |
| E3-07 | Schaltplan und Platine in zwei Fenstern | K25, K54 | Lücke Lü25, Lü41 | 7 | nötig |
| E3-08 | Umriss-Werkzeuge, Griffe ziehen, Maß eingeben | K08, K10, K57 | Lücke Lü08, Lü49 | 6 | nötig |
| E3-09 | Umriss aus Skizze, folgt, verlorener Bezug | K40 | Lücke Lü42 (sonst `model.profiles`, `on-model`, `field-kind::pick`) | 8 | nötig |
| E3-10 | „Platine erzeugen“ im Modell-Menü | K14, K40 | Lücke Lü22 | 6 | nötig |
| E3-11 | Lagenaufbau-Dialog mit Tabelle bis 32 Lagen | K19 | Lücke Lü19 | 6 | nötig |
| E3-12 | Abgleich im selben Rückgängig-Schritt | K27, K28, K50 | Lücke Lü02, Lü07 | 4 | nötig |
| E3-13 | Rückmeldung mit „Zeigen“, Verlauf | K20 | Lücke Lü20 | 6 | nötig |
| E3-14 | Ladeprüfung mit Meldung | K27, K51 | vorhanden (`on-document`, `ui.message`) | – | nötig |
| E3-15 | Bauteile wählen, ziehen, drehen beim Ziehen, Unterseite per Mittelklick | K09, K10, K11, K53 | Lücke Lü08, Lü09, Lü40 | 5 | nötig |
| E3-16 | Ziehen mit Vorschau und Teilneuberechnung | K10, K50 | Lücke Lü08, Lü07 | 5 | nötig |
| E3-17 | Luftlinien je Netz ausblenden (Rechtsklick) | K16, K23 | Lücke Lü16 | 6 | nötig |
| E3-18 | Gruppen, Ausrichten, Verteilen | K13 | Lücke Lü15 | 5 | nötig |
| E3-19 | Mechanisches Teil setzen, Löschen | K08, K23 | vorhanden (`canvas.begin-tool`, `ui.open-dialog`) | – | nötig |
| E3-20 | Bohrung, Text, Maß mit Einheit und Dezimaltrenner | K08, K07, K57 | Lücke Lü12, Lü49 | 6 | nötig |
| E3-21 | Einsteigerhilfen (Überlappung rot) | K02 | vorhanden (`canvas.upsert`, `color-role` `error`) | – | nötig |
| E3-22 | Mitauswahl Schaltplan ↔ Platine | K26, K25, K09 | Lücke Lü25, Lü43 | 7 | nötig |
| E3-23 | „Zum Modell“ | K15 | Lücke Lü26 | 7 | nötig |
| E3-24 | 50 Tasten-Aktionen | K13 | Lücke Lü07, Lü15 | 5 | nötig |
| E3-25 | Hinweise am Zeiger (je Fenster) | K12 | Lücke Lü25 | 7 | nötig |
| E3-26 | Platine im Dateiabschnitt, alte Dateien bytegleich, Autosave | K27, K28, K56 | Lücke Lü02, Lü48 | 4 | nötig |
| E3-27 | Rückgängig, Zwischenspeicher nach Wiederherstellen leeren | K27 | vorhanden (`on-document` `changed-by-undo`) | – | nötig |

### 4.4 E4 bis E12 (33)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E4.1 | Leiterbahnen, Breite auf der Fläche, Kontextmenü, Eigenschaften, Statuszeile, Netzklassen | K08, K16, K18, K19, K20, K57 | Lücke Lü16, Lü18, Lü19, Lü20, Lü49 | 6 | nötig |
| E4.2 | Durchkontaktierungen, Vorgaben in Einstellungen | K08, K47 | Lücke Lü24 | 6 | nötig |
| E4.3 | Kupferflächen (lange Rechnung, viele Polygone, Ergebnis als Schritt) | K38, K02, K50, K53, K54 | Lücke Lü01, Lü07, Lü40, Lü41 | 4 | nötig |
| E4.4 | Neu füllen bei Änderung, abbrechbar, veraltetes Ergebnis verwerfen | K38, K54 | Lücke Lü01, Lü41 | 4 | nötig |
| E4.5 | Designregeln mit Vorlagen, Import/Export | K19, K29 | Lücke Lü19 | 6 | nötig |
| E4.6 | Designregelprüfung, Fehlerliste, Sprung | K38, K19, K18, K04, K54 | Lücke Lü01, Lü19, Lü18, Lü13, Lü41 | 6 | nötig |
| E5.1 | Gerber X2 je Lage in einen Ordner | K30, K38 | Lücke Lü05, Lü01 | 4 | nötig |
| E5.2 | Excellon | K30 | Lücke Lü05 | 4 | nötig |
| E5.3 | Stückliste CSV | K29 | vorhanden (`ui.choose-file`, `files.write`) | – | nötig |
| E5.4 | Bestückungsliste | K29 | vorhanden (`files.write`) | – | nötig |
| E5.5 | ZIP für den Hersteller | K29, K33 | vorhanden (`files.write`; ZIP im Plug-in) | – | nötig |
| E5.6 | Vorschau der Ausgabe | K02, K03 | vorhanden (`canvas.upsert`, `canvas.set-layers`) | – | nötig |
| E6.1 | Platine als Körper mit Bohrungen | K41 | Lücke Lü28 | 8 | nötig |
| E6.2 | Bauteile als STEP mit Lage, Download bei Bedarf | K42, K35, K32 | Lücke Lü29, Lü33, Lü04 | 9 | nötig |
| E6.3 | Körper folgt der Platine | K41, K42 | Lücke Lü28, Lü29 | 8 | nötig |
| E6.4 | Kollision mit Gehäuse | K43, K38 | Lücke Lü30, Lü01 | 8 | nötig |
| E6.5 | STEP-Export der Baugruppe | K44 | Lücke Lü31 | 8 | nötig |
| E7.1 | Symbol-Editor | K01, K16, K18, K19, K45 | Lücke Lü16, Lü18, Lü19, Lü23 | 6 | nötig |
| E7.2 | Footprint-Editor mit 3D-Vorschau | K01, K03, K18, K24 | Lücke Lü18, Lü32 | 8 | nötig |
| E7.3 | Footprint-Assistent mit Live-Vorschau | K23 | vorhanden (`field-kind::preview`, `handle-dialog`) | – | nötig |
| E7.4 | Parametrische 3D-Modelle | K41, K44, K24 | Lücke Lü28, Lü31, Lü32 | 8 | nötig |
| E8.1 | Wegschieben beim Routen (Echtzeit) | K08, K50 | Lücke Lü07 (Messung) | 4 | nötig |
| E8.2 | Differenzpaare | K08, K18, K19 | Lücke Lü18, Lü19 | 6 | nötig |
| E8.3 | Längenabgleich mit Anzeige | K08, K20 | Lücke Lü20 | 6 | nötig |
| E8.4 | Freerouting (DSN/SES) oder eigener Router | K39, K38, K30 | Lücke Lü36, Lü01, Lü05 | 9 | nötig |
| E9.1 | KiCad-Projekte öffnen (auch per Doppelklick/Ablegen) | K30, K38, K54, K55 | Lücke Lü05, Lü01, Lü41, Lü47 | 7 | nötig |
| E9.2 | Import SnapEDA/Ultra Librarian | K29, K32 | Lücke Lü04 | 4 | nötig |
| E9.3 | Export als KiCad-Projekt | K30 | Lücke Lü05 | 4 | nötig |
| E9.4 | IPC-2581 (bis 100 MB) | K31, K38 | Lücke Lü03, Lü01 | 4 | nötig |
| E10.1 | Online-Suche mit eigenem Schlüssel, Bilder, Links | K35, K36, K37, K19, K02, K38 | Lücke Lü33, Lü34, Lü35, Lü19, Lü14, Lü01 | 9 | nötig |
| E10.2 | InvenTree (frei gewählter Host) | K35 | Lücke Lü33 | 9 | nötig |
| E11.1 | ngspice, Diagramm in eigenem Fenster | K39, K38, K01, K25 | Lücke Lü36, Lü01, Lü25 | 9 | nötig |
| E12.1 | Schaltungsbausteine speichern und einfügen | K32, K23, K08, K45 | Lücke Lü04, Lü23 | 6 | nötig |

### 4.5 Fusion Electronics (134)

**Schaltplan**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| S01 | Platzieren, drehen, spiegeln | K18, K08, K11, K16 | Lücke Lü18, Lü09, Lü16 | 6 | nötig E2 |
| S02 | Draht mit Knickmodi, Netz beim Überfahren hell | K08, K09, K11, K17 | Lücke Lü09, Lü17, Lü43 | 6 | nötig E2 |
| S03 | Netznamen, Netzklassen | K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E2 |
| S04 | Versorgungssymbole | K18 | Lücke Lü18 | 6 | nötig E2 |
| S05 | Busse | K08, K16 | Lücke Lü16 | 6 | nötig E2 |
| S06 | Automatische Namen, neu nummerieren | K23 | vorhanden (`field-kind::table`) | – | nötig E2 |
| S07 | Mehrere Blätter, Blattverweise | K21, K16, K04 | Lücke Lü16, Lü13 | 6 | nötig E2 |
| S08 | ERC mit Fehlerliste | K19, K04, K09 | Lücke Lü19, Lü13, Lü43 | 6 | nötig E2 |
| S09 | Druck und PDF | K46 | Lücke Lü27 | 7 | nötig E2 |
| S10 | Schriftfeld mit Variablen (Datum) | K02, K49 | Lücke Lü06 | 4 | später n |
| S11 | Gatter-/Pin-Tausch | K16, K19 | Lücke Lü16, Lü19 | 6 | später m |
| S12 | Bestückungsvarianten | K18, K19 | Lücke Lü18, Lü19 | 6 | später m |
| S13 | Bauteil ersetzen, Bibliotheksstand aktualisieren | K23, K38 | Lücke Lü01 | 4 | später m |
| S14 | Auswahl, Verschieben, Kopieren, Gruppen | K09, K10, K45, K16 | Lücke Lü08, Lü23, Lü16 | 6 | nötig E2 |
| S15 | Ausschnitt in andere Projekte kopieren | K45 | Lücke Lü23 | 6 | später n |
| S16 | Netzliste ausgeben | K29 | vorhanden (`files.write`) | – | nötig E11 |
| S17 | Suchen im Plan mit Sprung | K18, K04 | Lücke Lü18, Lü13 | 6 | später m |
| S18 | Wiederverwendbare Teilschaltungen | K21, K32 | Lücke Lü04 | 4 | später m |

**Bibliothek und Editoren**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| L01 | Bibliotheksfenster mit 2D/3D-Vorschau | K23, K19, K24 | Lücke Lü19, Lü32 | 8 | nötig E1 |
| L02 | Bauteil = Symbol + Footprint + 3D + Hersteller | K27, K28 | Lücke Lü02 | 4 | nötig E1 |
| L03 | Favoriten, Bibliotheken ein/aus | K32, K47 | Lücke Lü04, Lü24 | 6 | nötig E1 |
| L04 | Fremde Bibliotheken lesen, Lizenzhinweise | K33, K30, K59 | Lücke Lü05, Lü51 | 10 | nötig E1 |
| L05 | Symbol-Editor | K01, K16, K18, K19 | Lücke Lü16, Lü18, Lü19 | 6 | nötig E7 |
| L06 | Footprint-Editor | K01, K03, K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E7 |
| L07 | Padstacks | K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E1/E7 |
| L08 | Footprint-Assistent | K23 | vorhanden (`field-kind::preview`) | – | nötig E7 |
| L09 | Pin-Zuordnung Symbol ↔ Footprint | K19, K25 | Lücke Lü19, Lü25 | 7 | nötig E1/E7 |
| L10 | Parametrische 3D-Modelle | K41 | Lücke Lü28 | 8 | nötig E7 |
| L11 | 3D-Modell zuordnen und ausrichten | K24, K18 | Lücke Lü32, Lü18 | 8 | nötig E1/E6 |
| L12 | Import aus Herstellerportalen (auch Datei ablegen) | K29, K32, K55 | Lücke Lü04, Lü47 | 7 | nötig E9 |
| L13 | Online-Teilesuche mit Preis | K35, K36, K19 | Lücke Lü33, Lü34, Lü19 | 9 | nötig E10 |
| L14 | Bibliotheksprüfung | K19 | Lücke Lü19 | 6 | später m |
| L15 | Bibliotheksverwaltung (Ordner, kopieren) | K21, K32, K30 | Lücke Lü04, Lü05 | 4 | später m |
| L16 | Eigene Attribute, Artikelnummern | K18, K19 | Lücke Lü18, Lü19 | 6 | später n |

**Platine (2D)**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| P01 | Umriss aus Skizze, Linien, Aussparungen | K40, K08 | Lücke Lü42 (sonst `model.profiles`, `canvas.begin-tool`) | 8 | nötig E3 |
| P02 | Lagenaufbau | K19 | Lücke Lü19 | 6 | nötig E3 |
| P03 | Bauteile aus dem Schaltplan übernehmen | K27, K28 | Lücke Lü02 | 4 | nötig E3 |
| P04 | Platzieren, drehen, Rückseite, ausrichten | K10, K11, K16 | Lücke Lü08, Lü09, Lü16 | 6 | nötig E3 |
| P05 | Luftlinien live, Hervorhebung je Netz | K10, K09 | Lücke Lü08, Lü43 | 5 | nötig E3 |
| P06 | Abgleich mit Änderungsliste | K27, K23 | vorhanden (`document.commit`, `field-kind::table`) | – | nötig E3 |
| P07 | Cross-Probing | K25, K26, K09 | Lücke Lü25, Lü43 | 7 | nötig E3 |
| P08 | Raster, Fang, Einheit, Messen | K04, K07, K08 | Lücke Lü12, Lü44 | 5 | nötig E3 |
| P09 | Lagenanzeige, Sets, aktive Lage | K03, K18 | Lücke Lü18 | 6 | nötig E3 |
| P10 | Bohrungen | K08 | vorhanden (`canvas.begin-tool`) | – | nötig E3 |
| P11 | Bemaßung | K08, K07 | Lücke Lü12 | 5 | nötig E3 |
| P12 | Texte, Logos, Bilder auf Kupfer | K02, K29 | Lücke Lü14 | 5 | später n |
| P13 | Starr-flex | K41 | Lücke Lü28 | 8 | später n |
| P14 | Nutzen/Panelisierung | K41, K29 | Lücke Lü28 | 8 | später m |
| P15 | Platzierungsgruppen | K13 | Lücke Lü15 | 5 | später n |
| P16 | Platzieren aus CSV | K29 | vorhanden (`files.read`) | – | später n |
| P17 | Live-Abstandsanzeige | K10 | Lücke Lü08 | 5 | später n |
| P18 | Platine je Lage drucken/PDF | K46 | Lücke Lü27 | 7 | später n |

**Entflechten**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| R01 | Manuell routen, Winkelmodi, Netz hell, Breite auf der Fläche | K08, K09, K11, K57 | Lücke Lü09, Lü43, Lü45, Lü49 | 6 | nötig E4 |
| R02 | Durchkontaktierungen | K08, K16 | Lücke Lü16 | 6 | nötig E4 |
| R03 | Lagenwechsel beim Routen | K08 | vorhanden (`on-canvas` `key`) | – | nötig E4 |
| R04 | Wegschieben (Push and Shove) | K08, K50 | Lücke Lü07 (Messung) | 4 | nötig E8 |
| R05 | Differenzpaare | K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E8 |
| R06 | Längenabgleich mit Anzeige | K20 | Lücke Lü20 | 6 | nötig E8 |
| R07 | Autorouter | K39, K38 | Lücke Lü36, Lü01 | 9 | nötig E8 |
| R08 | Bahn bearbeiten (Knick ziehen) | K10, K16 | Lücke Lü08, Lü16 | 6 | später h |
| R09 | Auftrennen, Ripup | K16 | Lücke Lü16 | 6 | später h |
| R10 | Netzklassen | K19 | Lücke Lü19 | 6 | nötig E4 |
| R11 | Tränen | K38 | Lücke Lü01 | 4 | später n |
| R12 | Gebogene Bahnen | K02 | vorhanden (`canvas.upsert`) | – | später n |
| R13 | Impedanz aus Lagenaufbau | K19, K38 | Lücke Lü19, Lü01 | 6 | später m |
| R14 | Bus-Routing | K08 | vorhanden (`canvas.begin-tool`) | – | später n |
| R15 | Netz zeigen, alle Bahnen wählen | K09, K16 | Lücke Lü16, Lü43 | 6 | später m |

**Flächen**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| F01 | Kupferfläche zeichnen, Netz, Lage | K08, K18 | Lücke Lü18 | 6 | nötig E4 |
| F02 | Abstand, Wärmefallen, Inseln | K38 | Lücke Lü01 | 4 | nötig E4 |
| F03 | Neu füllen im Hintergrund | K38, K16, K20, K54 | Lücke Lü01, Lü16, Lü20, Lü41 | 6 | nötig E4 |
| F04 | Sperrflächen | K08, K18 | Lücke Lü18 | 6 | später h |
| F05 | Schraffierte Flächen | K38 | Lücke Lü01 | 4 | später n |
| F06 | Via-Stitching | K38 | Lücke Lü01 | 4 | später n |
| F07 | Umwandeln, zusammenführen | K16 | Lücke Lü16 | 6 | später n |

**Regeln und Prüfung**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| D01 | Designregeln | K19 | Lücke Lü19 | 6 | nötig E4 |
| D02 | Herstellervorlagen | K29 | vorhanden (`files.read`; Vorlagen im `.wasm`) | – | nötig E4 |
| D03 | DRC mit Fehlerliste und Sprung | K38, K19, K04, K09 | Lücke Lü01, Lü19, Lü13, Lü43 | 6 | nötig E4 |
| D04 | Live-Prüfung beim Routen | K08, K50 | Lücke Lü07 | 4 | nötig E4 |
| D05 | Regeln mit Vorrang | K19 | Lücke Lü19 | 6 | später m |
| D06 | Fehler als geprüft markieren | K19, K16 | Lücke Lü19, Lü16 | 6 | später m |
| D07 | Abgleichsprüfung | K19 | Lücke Lü19 | 6 | nötig E3/E4 |
| D08 | Fertigbarkeitsprüfung | K38, K19 | Lücke Lü01, Lü19 | 6 | später m |
| D09 | Signalintegrität | K38 | Lücke Lü01 | 4 | später n |

**3D-Platine**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| T01 | Platine als 3D-Körper | K41 | Lücke Lü28 | 8 | nötig E6 |
| T02 | STEP-Modelle mit Lage | K42 | Lücke Lü29 | 8 | nötig E6 |
| T03 | Körper folgt Änderungen | K41, K42 | Lücke Lü28, Lü29 | 8 | nötig E6 |
| T04 | Kollision und Höhe mit Gehäuse | K43 | Lücke Lü30 | 8 | nötig E6 |
| T05 | STEP-Export | K44 | Lücke Lü31 | 8 | nötig E6 |
| T06 | Kupfer/Druck als Textur | K41 | Lücke Lü28 (Textur am Körper) | 8 | später m |
| T07 | Platzhalterquader | K41 | Lücke Lü28 | 8 | später m |
| T08 | Cross-Probing 2D ↔ 3D | K43, K25 | Lücke Lü30, Lü25 | 8 | später m |
| T09 | Starr-flex-Biegung | K41 | Lücke Lü28 | 8 | später n |
| T10 | Bahnen als 3D-Körper | K41, K42, K50 | Lücke Lü28 | 8 | später n |

**Elektronik und Mechanik**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| C01 | Umriss aus Skizze/Gehäuse | K40 | Lücke Lü42 (sonst `model.profiles`, `on-model`) | 8 | nötig E3 |
| C02 | Platine als Bauteil, verknüpft, Bezüge bleiben über Updates | K41 | Lücke Lü28 | 8 | nötig E6 |
| C03 | Änderungen aus der Mechanik zurück | K40, K43 | Lücke Lü30, Lü42 | 8 | nötig E3/E6 |
| C04 | Höhen-Sperrzonen aus Gehäuse | K43 | Lücke Lü30 | 8 | später m |
| C05 | Versionen im Projektverlauf | K27 | vorhanden (`document.set`; Versionen macht das Programm) | – | nötig E3 |
| C06 | Platinen-Stückliste in Gesamt-Stückliste | K41 | Lücke Lü28 (Stücklisten-Angaben am Körper) | 8 | später m |
| C07 | Kabelbaum zwischen Platinen | K41 | Lücke Lü28 | 8 | später n |
| C08 | KiCad-Projekte lesen/schreiben | K30, K55 | Lücke Lü05, Lü47 | 7 | nötig E9 |
| C09 | IPC-2581 | K31 | Lücke Lü03 | 4 | nötig E9 |
| C10 | Zusammenarbeit (Cloud) | K35 | Lücke Lü33 | 9 | später n |

**Fertigung und Stücklisten**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| M01 | Gerber X2 | K30, K38 | Lücke Lü05, Lü01 | 4 | nötig E5 |
| M02 | Excellon | K30 | Lücke Lü05 | 4 | nötig E5 |
| M03 | Stückliste mit Tabelle, CSV, Zwischenablage | K19, K45 | Lücke Lü19, Lü23 | 6 | nötig E5 |
| M04 | Bestückungsliste | K29 | vorhanden (`files.write`) | – | nötig E5 |
| M05 | ZIP-Paket | K29 | vorhanden (`files.write`) | – | nötig E5 |
| M06 | Gerber-Vorschau | K02, K03 | vorhanden (`canvas.upsert`) | – | nötig E5 |
| M07 | Ausgabe-Profile je Fertiger | K32 | Lücke Lü04 | 4 | nötig E5 |
| M08 | Bohrplan als PDF | K46 | Lücke Lü27 | 7 | später n |
| M09 | Bestückungsplan als PDF | K46 | Lücke Lü27 | 7 | später m |
| M10 | IPC-2581, ODB++ | K31 | Lücke Lü03 | 4 | nötig E9 (ODB++ später n) |
| M11 | Direktbestellung | K35, K36, K37 | Lücke Lü33, Lü34, Lü35 | 9 | später n |
| M12 | Preis und Verfügbarkeit live | K35, K19 | Lücke Lü33, Lü19 | 9 | nötig E10 |
| M13 | Stücklisten-Varianten | K19 | Lücke Lü19 | 6 | später m |
| M14 | Ausgabe in einem Schritt | K30, K38 | Lücke Lü05, Lü01 | 4 | nötig E5 |
| M15 | Freier CAM-Prozessor | K19 | Lücke Lü19 | 6 | später n |
| M16 | Ausgabe prüfen | K38 | Lücke Lü01 | 4 | nötig E5 |

**Simulation**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| Si01 | SPICE-Simulation | K39, K38 | Lücke Lü36, Lü01 | 9 | nötig E11 |
| Si02 | Signalintegritäts-Simulation | K38 | Lücke Lü01 | 4 | später n |
| Si03 | Thermische Simulation | K38, K43 | Lücke Lü30 | 8 | später n |
| Si04 | Spannungsabfall, Stromdichte | K38, K02 | Lücke Lü01 | 4 | später n |
| Si05 | Wellenform-Ansicht | K01, K25 | Lücke Lü25 | 7 | nötig E11 |

**Skripte und Allgemeines**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| A01 | Befehlszeile | K22 | Lücke Lü38 (Frage 10) | nach 1.0 | später m |
| A02 | Skripte für Auswertungen | K33 | Plug-in (Frage 10) | – | später h |
| A03 | Belegbare Tasten | K13 | Lücke Lü07, Lü15 | 5 | nötig E1–E6 |
| A04 | Rückgängig über beide Ansichten, nach Absturz | K27, K28, K53, K56 | Lücke Lü02, Lü40, Lü48 | 4 | nötig E2–E4 |
| A05 | Mehrfachauswahl gemeinsam ändern | K18 | Lücke Lü18 | 6 | später m |
| A06 | Auswahlfilter | K09, K18 | Lücke Lü18 | 6 | später m |
| A07 | Suchen und Ersetzen | K23 | vorhanden (`ui.open-dialog`) | – | später n |
| A08 | Platzierungsmuster wiederverwenden | K45 | Lücke Lü23 | 6 | später n |
| A09 | Mehrsprachig, Einheiten | K51, K07 | Lücke Lü12 | 5 | nötig E1–E6 |
| A10 | Auslaufhinweise zu Bauteilen | K35 | Lücke Lü33 | 9 | nötig E10 |

## 5. Abgleich

| Quelle | Funktionen | in der Tabelle |
|---|---|---|
| E1 (Bericht 2) | 24 | 24 |
| E2 (Bericht 2) | 42 | 42 |
| E3 (Bericht 2) | 27 | 27 |
| E4–E12 (Bericht 3: E4 6, E5 6, E6 5, E7 4, E8 4, E9 4, E10 2, E11 1, E12 1) | 33 | 33 |
| Fusion (Bericht 4: S 18, L 16, P 18, R 15, F 7, D 9, T 10, C 10, M 16, Si 5, A 10; davon 79 im Plan, 55 „später“) | 134 | 134 |
| **Zusammen** | **260** | **260** |

- Zusammengelegt wurde **nichts**: Jede Funktion hat eine eigene Zeile, auch wenn sie doppelt vorkommt (etwa E7.1 und L05, E6.1 und T01, E10.1 und L13). So bleibt jede Quelle einzeln prüfbar.
- Gegen die Modul- und Befehlsliste von `feature/platinen` geprüft: Alle Dokument-Befehle (`add_design` … `delete_design_module`, `create_board`, `link_outline`, `create_board_from_sketch` u. a.) und alle 31 Dialogschlüssel der Elektronik stecken in einer Zeile: `eda_import` E1-12, `eda_variant`/`eda_value` E1-16, `sch_design_*` E2-01, `sch_props` E2-21, `sch_replace` E2-18, `sch_renumber` E2-23, `sch_net_merge` E2-26, `sch_text_prompt` E2-29, `sch_breakout` E2-32, `sch_sheet_*`/`sch_sheets` E2-33, `sch_module_*` E2-34, `sch_overview` E2-35, `sch_errors` E2-38, `sch_net_classes` E2-39, `sch_pdf` E2-41, `brd_layers` E3-05, `brd_props`/`brd_overview`/`brd_errors` E3-06, `brd_outline_value` E3-08, `brd_outline_sketch` E3-09, `brd_stack` E3-11, `brd_notices` E3-13, `brd_hide_airwires` E3-17, `brd_item_prompt` E3-20.
- Die zehn WIT-Lücken aus Bericht 1 finden sich wieder: `model-write` → Lü28, langes Rechnen → Lü01, Bereich in `run-command` → Lü15, Eigenschaftenfeld → Lü18, Statuszeile → Lü20, Zwischenablage → Lü23, Einstellungsseite → Lü24, Cross-Probing → Lü25, Kontextmenü/Tooltips → Lü16/Lü17, Einfrieren → Etappe 11. Das Textbudget (Etappe 3, offen) ist Teil von Lü07.
- Status der 260 Zeilen: 40 alles vorhanden, 1 nur Plug-in (A02), 219 mit mindestens einer Lücke.
- Jede Lücke kommt in mindestens einer Zeile vor, außer Lü37 (Entwicklerwerkzeuge) und Lü52 (Absturz-Diagnose), die für alle Funktionen gelten, und Lü53 (Plug-in-Kommunikation), die nur bei mehreren Plug-ins nötig wird. Es gibt also keine Lücke „auf Vorrat“.

## 6. Querliegende Anforderungen und Zielwerte

Grundlage: die Messtests auf `feature/platinen` (`crates/planora-eda/tests/schematic_perf.rs`, `crates/planora-app/tests/board_perf.rs`, `crates/planora-eda-lib/tests/search_perf.rs`), Ziel das Fünffache. Für WebAssembly rechne ich mit Faktor 1,5 bis 2 gegenüber nativ. **Alle Werte für WASM und für 10 000 Bauteile sind geschätzt, nicht gemessen.** Die Leistungs-Probe am Ende von Etappe 5 misst sie (Abschnitt 9); erst danach werden die Grenzen aus Lü07 endgültig gesetzt.

### 6.1 Mengen

| Größe | heute gemessen | Ziel ×5 |
|---|---|---|
| Bauteile | 2000 | 10 000 |
| Pads | 6000 | 30 000 |
| Blätter / Drähte | 20 / 8000 | 100 / 40 000 |
| Bibliothek (Suche) | 60 000 Teile synthetisch, echte Datei rund 80 MB | gleich (hängt nicht an der Platine) |

### 6.2 Leistung

| Vorgang | heute | Ziel ×5, abgeleitet | Grenze heute | Folge |
|---|---|---|---|---|
| Netzliste | 13,0 ms für 2000 (Grenze 20 ms) | linear rund 65 ms nativ, 100–130 ms in WASM | 200 ms je Oberflächen-Aufruf | reicht knapp |
| Schaltplan-Befehl mit Platinen-Abgleich | 32,5 ms (ohne Grenze) | rund 160 ms nativ, 250–320 ms in WASM | 200 ms, wenn er aus `on-canvas` kommt (Klick im Werkzeug) | **reicht nicht** → Lü07 (Frage 9); Ziel: Plug-in rechnet schrittweise, unter 100 ms |
| Ziehen eines Teils | 9,4 µs je Bild, erstes Greifen 19 ms | Ziel bleibt unter 5 ms je Bild; Greifen rund 100 ms | Ereignisse im Mittel unter 1 ms | reicht; braucht aber Zwischenereignisse (Lü08) |
| Netz hervorheben (GND) | – | bis 100 000 Elemente | 200 ms; heute nur durch neues `upsert` | braucht Hervorheben nach Kennung (Lü43) |
| Zeichenliste je Blatt | 0,17 ms | unverändert (ein Blatt wächst nicht) | – | reicht |
| Bibliothekssuche | unter 50 ms nativ | bis 100 ms in WASM | 200 ms (`handle-dialog`) | reicht; sonst als Job |
| Kupferflächen füllen | geschätzt 10–60 s (alle Flächen) | bis rund 5 min | 5 s je Befehl | nur mit `job` (Lü01) |
| Designregelprüfung | geschätzt 1–30 s | bis rund 2,5 min | 5 s | nur mit `job` |
| Neuzeichnen der ganzen Platine | – | Ziel unter 1 s (geschätzt 31 MB Zeichenbytes, also 2 bis 3 `canvas.upsert` zu je höchstens 16 MiB) | 16 MiB je Aufruf | in der Leistungs-Probe messen |

Ein Job meldet mindestens einmal je Sekunde Fortschritt. Abbrechen wirkt in unter 1 s; am einfachsten verwirft das Programm die Job-Instanz.

### 6.3 Elemente auf der Fläche

Abschätzung für 10 000 Bauteile auf der Platine:

- je Bauteil rund 25 Elemente (3 Pads, 6 Lötstopp- und Pastenöffnungen, rund 8 Druckstriche, Platzbedarf, 2 Texte, Montage) → 250 000;
- Leiterbahnen rund 5 Stücke je Pad → 150 000; Durchkontaktierungen 10 000; Luftlinien bis 30 000;
- **zusammen rund 440 000 Elemente**; Grenze 1 000 000 reicht (Reserve gut das Doppelte).
- **Punkte:** ohne Flächen rund 1,5 Mio. Kupferflächen auf 4 Lagen mit rund 40 Punkten je Aussparung: 30 000 × 4 × 40 ≈ 4,8 Mio. **Zusammen rund 6,3 Mio. – die Grenze von 4 Mio. reicht nicht.** Vorschlag: 16 Mio. Punkte je Arbeitsbereich und Tab; Speicher des Programms dafür in der Leistungs-Probe messen (Lü07).
- **Texte:** heute ohne eigene Grenze (bis etwa 4 GB je Bereich möglich, offener Punkt aus Etappe 3). Bedarf bei 10 000 Bauteilen unter 2 MB. Vorschlag: 64 MiB Text- und Bildbytes je Arbeitsbereich und Tab (Lü07).
- **Ebenen:** 32 Kupfer + je Seite Druck, Lötstopp, Paste, Montage, Platzbedarf (10) + Umriss, Bohrungen, Maße, Luftlinien, Fehler, Vorschau, Gruppen (7) ≈ 49. Grenze 64 reicht, Reserve 15.
- **Fangpunkte:** 30 000 Pads plus Bahnenden, unter 200 000; Grenze 1 000 000 reicht.
- **Baum:** 10 000 Knoten reichen für Bauteil-Kopien und Blätter, nicht für alle 10 000 Bauteil-Instanzen; die gehören in die Übersicht (Tabelle, Lü19).
- **Befehle:** heute 116 Tasten-Aktionen für E1–E3 (3 + 63 + 50), E4 bis E12 bringen mehr. Grenze 100 reicht nicht. Vorschlag: 1000 (Lü07).

### 6.4 Grenzen der Oberfläche

| Grenze | heute | Bedarf | Bewertung |
|---|---|---|---|
| Arbeitsbereiche je Plug-in (`MAX_WORKSPACES`) | 8 | Schaltplan, Platine, Symbol-Editor, Footprint-Editor, Gerber-Vorschau, Diagramm (6), dazu vielleicht Bausteine | reicht knapp; Vorschlag 16 (Lü07) |
| Felder je Dialog (`MAX_FIELDS`) | 200 | Lagenaufbau mit 32 Lagen × 4 Werten = 128 plus Kopf; Eigenschaften mit vielen Attributen | knapp; für Seitenleisten Vorschlag 1000 (Lü07, Lü18) |
| Einträge je Auswahl (`MAX_OPTIONS`) | 200 | Bauformen eines großen Steckverbinders bis rund 800 | reicht nicht als Auswahlliste; solche Listen gehen als Tabelle (10 000 Zeilen) oder virtuelle Liste (Lü19) |
| Tabelle | 10 000 Zeilen × 32 Spalten | Trefferliste 300 000, Fehlerliste mehrere 1000 | virtuelle Liste nötig (Lü19) |

### 6.5 Speicher

- Plug-in im Speicher bei 10 000 Bauteilen: Bauteil-Kopien bis 256 MiB (Grenze aus E1), Platine mit Flächen 50–250 MB (Bericht 3: 1–50 MB bei 2000, mal 5), räumlicher Index der Designregelprüfung einige 100 MB. **Spitze rund 1 GB.**
- Heute: `memory-mb` bis 2048 MB **für das ganze Plug-in**. Ein Job braucht eine eigene Kopie der Daten. Hätte jeder von 4 Jobs 2 GB plus die Hauptinstanz 2 GB, wären das 10 GB – zu viel für viele Rechner. Darum Frage 6 (gemeinsames Budget je Plug-in).
- **Abschnitt im Dokument:** heute 64 MiB je Plug-in. Bedarf: Bauteil-Kopien bis 256 MiB + Platine bis 128 MiB ≈ 384 MiB. Vorschlag: 512 MiB je Plug-in, in Teilen zu je höchstens 64 MiB, alle Plug-ins zusammen 1 GiB (Lü02).

### 6.6 Rückgängig und Dokument

Annahme: ein Plug-in (Frage 1). Mit mehreren Plug-ins bräuchte ein Schritt Daten aus zwei Abschnitten (Lü53).

- Heute speichert jedes `document.commit` den ganzen Abschnitt. Bei 300 MB und 100 Schritten wären das 30 GB. Mit Teilen (Lü02) ändert ein Ziehen nur den Teil „Platzierung“ (einige MB): 100 Schritte unter 1 GB. Ziel: Verlauf eines Plug-ins höchstens 1 GiB bei 100 Schritten; `commit` schreibt nur geänderte Teile und dauert unter 50 ms.
- Eine Transaktion lebt heute nur in **einem** Aufruf. Wie in Fusion soll aber eine Änderung in der Eigenschaften-Leiste, die über mehrere Tastendrücke läuft, ein Schritt sein, und das Ergebnis eines Jobs muss später als Schritt ankommen (Lü40). Der Text des Schritts braucht Argumente („R12 verschieben“).
- `document.*` wirkt immer im aktiven Tab. Kommt ein Job-Ergebnis an, nachdem der Nutzer das Tab gewechselt oder weitergearbeitet hat, kann das Plug-in es heute keinem Dokument und Stand zuordnen. Nötig: Kennung des Dokuments und ein Stand je Abschnitt; ein Ergebnis zu einem alten Stand wird abgelehnt („Ergebnis veraltet“) oder neu gerechnet (Lü41).
- Ein Befehl = ein Rückgängig-Schritt bleibt; der Abgleich Schaltplan → Platine steckt im selben Schritt (geht heute, weil beides im selben Abschnitt liegt).
- **Teile und Schema** (Teil von Lü02): Jeder Teil hat ein eigenes Schema und wird einzeln umgestellt (`section-upgrade` je Teil). Ist ein Teil neuer als das installierte Plug-in (Datei aus einer neueren Version), bleibt er unverändert erhalten und gesperrt, das Plug-in sieht die übrigen Teile; heute wird der ganze Abschnitt gesperrt.
- **Absturz:** Das Autosave des Programms schreibt die Plug-in-Abschnitte schon mit. Stürzt die Hauptinstanz des Plug-ins ab (eine Panik genügt, siehe 7), ist das Dokument sicher, aber offene Werkzeuge und ungespeicherte Seitenleisten sind weg; nach „Neu starten“ muss das Plug-in seinen Zustand aus dem Dokument wieder aufbauen können (Lü48).

### 6.7 Dateigrößen

| Datei | Größe | heute | Bedarf |
|---|---|---|---|
| Bauteilbibliothek `.pcadlib` | rund 80 MB, Index in rund 60 ms, Bauteil per Sprung (`seek`) | 64 MiB je `files.read`, immer ganz | **Positionslesen** (Lü03) aus dem Datenordner (Lü04); das Paket darf höchstens 64 MiB groß sein, die Bibliothek passt nicht hinein (Frage 3) |
| 3D-Modelle | einige GB insgesamt, je Paket bis 200 MiB | `net.get` liefert den ganzen Rumpf in den Speicher | Download in eine Datei mit Fortschritt (Lü33) in den Zwischenspeicher (Lü04) |
| Gerber, Excellon, CSV | 50 KB bis 20 MB je Datei, mehrere Dateien | eine Datei je Datei-Dialog | Ausgabeordner wählen (Lü05) |
| KiCad-Projekt, DSN/SES | 0,1 bis 50 MB | reicht | Ordner (Lü05) |
| IPC-2581, Simulations-Rohdaten | bis 100 bzw. 500 MB | 64 MiB je Aufruf | stückweise (Lü03) |
| STEP-Export | 5 bis 500 MB | – | Programmdienst (Lü31) |
| `plugin.wasm` | `planora-eda-convert.wasm` 22,8 MB (Release mit Debuginfo) | höchstens 32 MiB | reicht voraussichtlich nach `strip`; in der Leistungs-Probe messen |

### 6.8 Zwei Fenster

Annahme: ein Plug-in mit zwei Arbeitsbereichen (Frage 1). Schaltplan und Platine müssen gleichzeitig sichtbar sein (heute ist nur die eingebaute Platine abdockbar, `Place::Board`). Ein Klick in der einen Fläche färbt die andere im selben Bild (unter 16 ms): Das Plug-in setzt beide in einem Aufruf. Geprüft: `canvas.set-selection` und `canvas.upsert` schreiben schon heute in den Speicher eines nicht gezeigten Arbeitsbereichs im aktiven Tab. Es fehlen das zweite Fenster selbst, je Fenster Fokus und Tastenziel (welche Fläche bekommt `key` und die Befehlstasten) und ein Zeigerhinweis je Arbeitsbereich statt je Plug-in (alles Lü25), dazu das Hervorheben nach Kennung (Lü43).

### 6.9 Netz parallel

Heute 4 gleichzeitige `net.get`. Bedarf: 3 Modell-Downloads (E1-20) plus Online-Suche plus Bibliotheks-Download. Vorschlag: 8 Anfragen, Downloads in Dateien zählen getrennt (Lü07, Lü33). Ratenbegrenzung (Mouser 30 je Minute) macht das Plug-in.

### 6.10 Fäden unter WASI

`wasm32-wasip2` hat keine Fäden. Parallel rechnen geht nur über mehrere Job-Instanzen (Lü01); jede hat ihren eigenen Speicher und bekommt ihre Daten als Bytes.

## 7. WebAssembly-Befund

**Was baut.** `planora-eda` (15 s), `planora-eda-lib` (12 s) und `planora-eda-convert` (4 s) bauen mit `cargo build --locked --target wasm32-wasip2 -p <crate>` ohne Fehler und ohne Warnungen. Sie brauchen keine Programm-Crates außer `planora-i18n` (nicht `planora-kernel`, `planora-math`, `planora-sketch`, `planora-feature`); kein rayon, kein mmap, keine Oberfläche. `planora-eda-convert.wasm` ist im Release 22,8 MB groß (mit Debuginfo, ohne `strip`). Nicht geprüft: Lauf unter wasmtime, Tests unter WASM, `wasm-opt`.

**Was zur Laufzeit scheitert** (Host-Einstellungen aus `runtime.rs`: „Leeres WASI: keine Ordner, keine Umgebung, keine Argumente, kein Netz“):

| Stelle | Verhalten im Plug-in | Folge |
|---|---|---|
| `std::fs` in `planora-eda-lib` (Bibliothek, Import, LibrePCB, Horizon) und `planora-eda-convert` | kein freigegebener Ordner: jeder Zugriff schlägt fehl | Dateiarbeit über `files`/`folder`; dafür nötig: Positionslesen (Lü03), Datenordner (Lü04), mehrere Ordner (Lü05). Der Lesecode bekommt Bytes oder einen Leser über die Schnittstelle |
| `SystemTime` (Zeitstempel beim Import) | Wanduhr steht absichtlich fest auf 0 (1970), damit ein Plug-in die Uhrzeit nicht erfährt | falsche Daten im Dokument → Lü06; ob und wie grob das Datum frei wird, entscheidet Dennis (Frage 4) |
| `Instant` | Monotonuhr auf 1 ms gerundet | geht |
| `thread::sleep` (Warten auf Sperrdateien, `import.rs`) | geht nur innerhalb der Frist, sonst Abbruch | Sperrdatei-Warten im Plug-in streichen; der Host schreibt atomar |
| `thread::scope` in `par_map` (`planora-eda-convert`) | ein Faden lässt sich nicht starten → Panik | `par_map` unter `target_os = "wasi"` seriell (Änderung im Plug-in); parallel nur über Jobs (Lü01) |
| `catch_unwind` um fremde Leser | Rust baut `wasm32-wasip2` nach heutigem Stand mit `panic = abort` (nicht ausprobiert): eine Panik beendet die ganze Instanz | ein kaputter KiCad- oder STEP-Leser zählt als Ausfall des Plug-ins (drei Ausfälle: aus bis zum Neustart), und der Zustand der Editoren geht verloren. Fremde Dateien deshalb in einem Job lesen; ein abgestürzter Job zählt nicht als Ausfall (Teil von Lü01); Wiederaufnahme nach Absturz Lü48; Diagnose für Autoren Lü52 |
| `planora-i18n` (Fluent) | baut | die rund 284 Schlüssel `eda-*` ziehen ins `.ftl` des Plug-ins und laufen über `i18n.text` |

**Folgen.** Die Fachlogik kann ins Plug-in. Kein Programm-Crate muss mit. Drei kleine Änderungen liegen im Plug-in (seriell statt Fäden, kein Sperrdatei-Warten, Dateizugriff über die Schnittstelle). Vom Programm braucht es: Lü01, Lü03 bis Lü06, Lü48.

## 8. Lückenliste

„Vertr.“ = vertragsrelevant (WIT oder dokumentierte Regel). Etappe siehe Abschnitt 9.

| Nr | Lücke | Fähigkeit | Vertr. | Etappe |
|---|---|---|---|---|
| Lü01 | **Hintergrund-Rechnen** `job`: Job aus einem Befehl starten (eigene Instanz, Daten als Bytes), Fortschritt, Abbrechen, Ergebnis über `on-result`; ohne 5-s-Grenze; bis 4 parallel; Speicher aus dem Budget des Plug-ins (Frage 6); Absturz eines Jobs ist kein Ausfall des Plug-ins | K38 | ja | 4 |
| Lü02 | **Abschnitt in Teilen**: Teile mit Schlüssel lesen und schreiben, Verlauf hält nur geänderte Teile; 512 MiB je Plug-in, Teil höchstens 64 MiB, zusammen 1 GiB; Schema und Umstellen je Teil; ein Teil mit neuerem Schema als das installierte Plug-in bleibt erhalten und gesperrt | K28 | ja | 4 |
| Lü03 | **Große Dateien stückweise**: lesen ab Position, Länge erfragen, anhängend schreiben; für Datei-Griffe und Ordner | K31 | ja | 4 |
| Lü04 | **Eigener Daten- und Zwischenspeicher-Ordner** des Plug-ins mit Obergrenze, Anzeige und „Zwischenspeicher leeren“ in der Verwaltung; Rechtemodell nach Frage 3 | K32 | ja | 4 |
| Lü05 | **Mehrere Ordner**: Ordner je Aktion wählen (Ausgabe, Bibliothek, KiCad-Projekt), merken, löschen und umbenennen darin; Filterwahl im Datei-Dialog | K30 | ja | 4 |
| Lü06 | **Datum und Uhrzeit** über die WASI-Wanduhr, Form nach Frage 4 | K49 | ja | 4 |
| Lü07 | **Grenzen für 10 000 Bauteile**: 16 Mio. Punkte, 64 MiB Texte/Bilder je Bereich und Tab, 1000 Befehle, 16 Arbeitsbereiche, 1000 Felder in Seitenleisten, 8 Netzanfragen, Zeitgrenze für schreibende Flächen-Aufrufe (Frage 9); Messtests im Release; Werte nach der Leistungs-Probe endgültig | K50 | ja | 4 |
| Lü08 | **Ziehen mit Rückmeldung**: Zwischenereignis während des Ziehens (Plug-in zeichnet Luftlinien, Gummiband), Drehen und Spiegeln während des Ziehens | K10 | ja | 5 |
| Lü09 | **Maustasten im Werkzeug**: Werkzeug darf Rechts- und Mittelklick selbst behandeln (statt Ende mit `context`), Doppelklick als Ereignis | K11 | ja | 5 |
| Lü10 | **Ansicht von unten** (Fläche gespiegelt, Auswahl und Ziehen passend) und gespiegelter Text | K05, K02 | ja | 5 |
| Lü11 | **Textmaß**: Breite und Höhe eines Texts in mm | K06 | ja | 5 |
| Lü12 | **Thema, Anzeigeeinheit und Sprache** mit Änderungsereignis (hell/dunkel, mm/Zoll, Dezimaltrenner, Sprachwechsel) | K07, K51 | ja | 5 |
| Lü13 | **Sprung auf einen Bereich** (zoomen und mittig zeigen) | K04 | ja | 5 |
| Lü14 | **Bild aus Bytes** (PNG aus dem Netz, Logo) in Fläche und Dialog | K02 | ja | 5 |
| Lü15 | **Arbeitsbereich in `run-command`**; Pfeiltasten (heute fest vergeben) für Plug-in-Befehle belegbar | K13 | ja | 5 |
| Lü16 | **Kontextmenü** auf der Fläche (Menü aus Befehlen, auch Untermenü) und Auswahlliste am Zeiger | K16 | ja | 6 |
| Lü17 | **Tooltips** an Elementen (Text je Kennung oder auf Anfrage beim Darüberfahren) | K17 | ja | 6 |
| Lü18 | **Seitenleisten**: nicht modal, andockbar, mehrere gleichzeitig, Felder ohne Neuaufbau ändern, Mehrfachwert „verschieden“, Fortschrittsbalken | K18 | ja | 6 |
| Lü19 | **Tabellen und lange Listen**: sortieren, filtern, gruppieren, mehrere wählen, Doppelklick, Zellen bearbeiten, virtuell (Zeilen auf Anfrage, bis 1 Mio.) | K19 | ja | 6 |
| Lü20 | **Statuszeile**: Meldung mit Knopf, Ablaufzeit, Verlauf; Fortschritt eines Jobs | K20 | ja | 6 |
| Lü21 | **Baum mit Auswahlzustand** (Zeile gewählt, vom Plug-in gesetzt) | K21 | ja | 6 |
| Lü22 | **Befehlsplätze**: Programm-Menüs (Einfügen, Datei), Werkzeugleiste des Modells, Registerkarten im Arbeitsbereich | K14 | ja | 6 |
| Lü23 | **Zwischenablage**: Text mit eigener Kennung schreiben; lesen nach Frage 7 (Vorschlag: nur beim Einfügen-Befehl); Strg+C/X/V als Ereignis | K45 | ja | 6 |
| Lü24 | **Einstellungsseite** des Plug-ins (beschriebene Felder wie im Dialog, Werte im Datenordner) | K47 | ja | 6 |
| Lü25 | **Zweites Fenster**: Arbeitsbereich abdocken (vom Nutzer und per Befehl), zwei Flächen gleichzeitig mit eigenen Ereignissen; Fokus und Tastenziel je Fenster; `set-cursor-hint` je Arbeitsbereich und mit Argumenten | K25, K12 | ja | 7 |
| Lü26 | **Arbeitsbereich wechseln** per Aufruf (auch „Zum Modell“) | K15 | ja | 7 |
| Lü27 | **PDF und Drucken** aus Zeichenbytes (Seitengröße, Maßstab, mehrere Seiten) über die vorhandene PDF-Ausgabe | K46 | ja | 7 |
| Lü28 | **Körper schreiben** (`model-write`): Körper aus Profil und Dicke mit Löchern, Drehen, Name, Farbe/Textur, Stücklisten-Angaben, Ordner im Baum, ändern, löschen, ein Rückgängig-Schritt. Dazu die Regeln: Ohne installiertes Plug-in bleiben die Körper als eingefrorene Geometrie im Modell (mit Hinweis), nichts geht verloren; Nutzer-Features (Bohrung ins Gehäuse an der Platine) behalten ihre Bezüge über Plug-in-Updates, weil der Körper eine stabile Kennung hat und ein verlorener Bezug wie bei Projektionen nur warnt | K41 | ja | 8 |
| Lü29 | **STEP-Teile** einsetzen (Bytes), Lage als Matrix, Instanzen teilen Geometrie, Lage einzeln nachführen | K42 | ja | 8 |
| Lü30 | **Körper lesen und prüfen**: Hülle und Löcher lesen, Überschneidung und Abstand durch das Programm, Körper im 3D hervorheben | K43 | ja | 8 |
| Lü31 | **STEP-Export** gewählter Körper | K44 | ja | 8 |
| Lü32 | **3D-Vorschau** eines STEP-Modells im Dialog | K24 | ja | 8 |
| Lü33 | **Netz erweitert**: Methode, Kopfzeilen, Rumpf; Download in Datei mit Fortschritt und Abbruch; Hosts, die der Nutzer zur Laufzeit freigibt (Frage 8) | K35 | ja | 9 |
| Lü34 | **Geheimnisse** (API-Schlüssel) sicher speichern | K36 | ja | 9 |
| Lü35 | **Link im Browser öffnen** (mit Rückfrage) | K37 | ja | 9 |
| Lü36 | **Externes Programm starten**: Nutzer wählt das Programm, Ein- und Ausgabe über einen Arbeitsordner, Fortschritt aus der Ausgabe, Abbrechen (Frage 2) | K39 | ja | 9 |
| Lü37 | **Entwicklerwerkzeuge**: SDK zum Mitnehmen, Packwerkzeug, Entwicklermodus (aus Ordner laden, neu laden, Protokoll), Test-Host für `cargo test` | K52 | nein | 10 |
| Lü38 | **Befehlszeile** als eigenes Bedienelement (Fusion A01, „später“; geht vorerst über eine Seitenleiste). Gilt nur, wenn Frage 10 mit „ja“ beantwortet wird; bei „nein“ (das Programm liefert Befehlszeile und Skripte) wird sie **vertragsrelevant und muss vor 1.0** kommen | K22 | nein | nach 1.0 |
| Lü39 | **Regeln der Fläche** aus Etappe 3 nachschärfen: 3 bis 6 px Bewegung wird Rahmen statt Klick, Fang-Ausschluss nur ab Zugbeginn, Rückgängig beendet kein Plug-in-Werkzeug, Esc ohne Fokus | K08, K09 | ja | 5 |
| Lü40 | **Rückgängig über mehrere Aufrufe**: ein Schritt, der in einem Aufruf beginnt und in einem späteren endet (Live-Änderung in der Seitenleiste, Job-Ergebnis), mit Abbruchregel; Schritt-Text mit Argumenten | K53 | ja | 4 |
| Lü41 | **Dokument-Kennung und Stand**: jeder Aufruf und jedes Job-Ergebnis nennt Dokument und Stand; ein Ergebnis zu einem alten Stand wird abgelehnt („Ergebnis veraltet“) | K54 | ja | 4 |
| Lü42 | **Stabile Kennungen** für Profile und Kurven einer Skizze (über Skizzenänderungen hinweg; verloren = Warnung) | K40 | ja | 8 |
| Lü43 | **Hervorheben nach Kennung**: eine Menge von Kennungen hell zeigen oder dämpfen, ohne die Elemente neu zu senden | K09 | ja | 5 |
| Lü44 | **Raster genauer**: feines Raster mit Alt, Zoll-Raster, Ursprung, Darstellung als Punkte oder Linien | K04 | ja | 5 |
| Lü45 | **Taste losgelassen** als Ereignis (vorübergehende Modi beim Routen) | K08 | ja | 5 |
| Lü46 | **Symbole** für hell und dunkel und für hohe DPI (SVG oder mehrere Größen) | K01 | ja | 6 |
| Lü47 | **Dateien von außen**: Ablegen auf Fläche oder Fenster, Dateizuordnung (Doppelklick auf `.kicad_pro`), Fremdformat in „Öffnen“/„Importieren“ anmelden (neuer Export, der die Datei bekommt) | K55 | ja | 7 |
| Lü48 | **Wiederaufnahme nach Absturz**: atomares Schreiben im Datenordner, nach „Neu starten“ Ereignis „wiederhergestellt“, damit das Plug-in Werkzeug- und Leistenzustand aus dem Dokument neu aufbaut; Autosave mit Teilen (Lü02) | K56 | ja | 4 |
| Lü49 | **Eingabefelder auf der Fläche** am Zeiger wie in Fusion (Zahl mit Einheit, Tab wechselt, Eingabe übernimmt) | K57 | ja | 6 |
| Lü50 | **Barrierefreiheit**: Seitenleisten, Tabellen und Felder ganz mit der Tastatur bedienbar, Namen für Bildschirmleser | K58 | ja | 6 |
| Lü51 | **Lizenzhinweise** mitgelieferter und geladener Bibliotheken im Manifest und in der Verwaltung | K59 | ja | 10 |
| Lü52 | **Absturz-Diagnose**: Trap mit Stacktrace und Funktionsnamen im Protokoll (Entwicklermodus) | K60 | nein | 10 |
| Lü53 | **Plug-in-Kommunikation** und gemeinsamer Rückgängig-Schritt über zwei Plug-ins; nur wenn Frage 1 „mehrere Plug-ins“ ergibt, sonst entfällt sie | K61 | ja | 7 |

**Zählung:** 53 Lücken, davon 50 vertragsrelevant (alle außer Lü37, Lü38, Lü52). Keine vertragsrelevante Lücke liegt nach 1.0 (Lü38 nur unter der Bedingung aus Frage 10).

## 9. Etappenschnitt 4 bis 11

Jede Etappe bekommt eigene Spec, eigenen Plan, Gesamtprüfung (Windows und Ubuntu), Handtest nach Dennis' Go und Merge auf „bitte mergen“. Jede Etappe erweitert die WIT nur hinzufügend und baut ein Test-Plug-in, das ihre neuen Aufrufe benutzt; der Test-Host wächst dabei mit. Die Arbeitsversion heißt `planora:plugin@0.4.0`, `@0.5.0` usw.; 0.2 und 0.3 laden weiter.

| Etappe | Inhalt | Lücken | Warum hier |
|---|---|---|---|
| **4 Rechnen, Daten, Dokument** | `job`, Abschnitt in Teilen mit Schema je Teil, Rückgängig über mehrere Aufrufe, Dokument-Kennung und Stand, Dateien stückweise, Datenordner, mehrere Ordner, Uhrzeit, Wiederaufnahme nach Absturz, Grenzen (vorläufig) | Lü01–Lü07, Lü40, Lü41, Lü48 | Größtes Risiko und Grundlage für fast alles: Kupferflächen, Prüfung, Bibliothek, Import und die WebAssembly-Hindernisse hängen daran. Job-Ergebnisse brauchen von Anfang an Dokument-Kennung und Schritte über Aufrufe; das gehört in denselben Entwurf. |
| **5 Fläche und Eingabe** | Ziehen mit Rückmeldung, Maustasten und Doppelklick, Taste losgelassen, Ansicht von unten, Textmaß, Thema/Einheit/Sprache, Sprung, Raster, Hervorheben nach Kennung, Bild aus Bytes, Bereich in `run-command`, Pfeiltasten, Regeln der Fläche. **Am Ende: Leistungs-Probe** (kleines Mess-Plug-in mit synthetischen 10 000 Bauteilen: WASM-Faktor, Ziehen, Neuzeichnen, Hervorheben, `commit` mit Teilen, Speicher); danach die Grenzen aus Lü07 endgültig setzen | Lü08–Lü15, Lü39, Lü43–Lü45 | Baut direkt auf der Fläche von 0.3 auf; ohne sie lässt sich weder Schaltplan noch Platine wie in Fusion bedienen. Nach 4 und 5 stehen alle Teile, die die Leistung bestimmen; so liegen die Messwerte vor, bevor 6 bis 9 darauf bauen. |
| **6 Bedienelemente** | Kontextmenü, Tooltips, Seitenleisten, Tabellen, Statuszeile mit Fortschritt, Baum-Auswahl, Befehlsplätze, Zwischenablage, Einstellungsseite, Symbole hell/dunkel, Felder auf der Fläche, Barrierefreiheit | Lü16–Lü24, Lü46, Lü49, Lü50 | Braucht den Job-Fortschritt aus 4 und die Ereignisse aus 5 (Rechtsklick, Doppelklick). Größter Block für E2 bis E4. |
| **7 Fenster, Dateien von außen, Ausgabe** | zweites Fenster mit Fokus, Tastenziel und Zeigerhinweis je Fenster; Arbeitsbereich wechseln; Ablegen, Dateizuordnung, Fremdformat im Öffnen-Menü; PDF und Drucken; Plug-in-Kommunikation nur bei Frage 1 „mehrere“ | Lü25–Lü27, Lü47, (Lü53) | Cross-Probing setzt Seitenleisten und Hervorheben voraus; PDF nutzt die fertigen Zeichenbytes. Fenster und Öffnen-Wege betreffen beide die Hülle des Programms. |
| **8 Modell** | Körper schreiben samt Regeln ohne Plug-in und für Bezüge, STEP-Teile, Körper lesen und Kollision, STEP-Export, 3D-Vorschau, stabile Profil- und Kurvenkennungen | Lü28–Lü32, Lü42 | Eigener großer Bereich im Programm (Kernel, Verlauf, Baum). Die Kollision läuft als Job (4). Danach ist E6 möglich. |
| **9 Netz und Außenwelt** | Netz erweitert mit Downloads, Geheimnisse, Link öffnen, externe Programme | Lü33–Lü36 | Downloads schreiben in den Datenordner (4) und zeigen Fortschritt (6); externe Programme brauchen Job-artigen Fortschritt und Ordner. Sicherheitsfragen gebündelt (Fragen 2 und 8). |
| **10 Entwicklerwerkzeuge** | SDK, Packwerkzeug, Entwicklermodus, Test-Host auslieferbar, Absturz-Diagnose, Lizenzangaben im Manifest | Lü37, Lü51, Lü52 | Erst wenn der Vertrag vollständig ist, lohnt das SDK; das Probe-Plug-in wird damit gebaut. Lizenzangaben gehören zum Packwerkzeug. |
| **11 Probe-Plug-in, Nacharbeit, Einfrieren** | Probe-Plug-in „Platine“ bauen; was fehlt, nachrüsten; neu prüfen; WIT `planora:plugin@1.0.0`, Doku „Stand 1.0“, Versionsregel verbindlich | was das Probe findet | Beweis vor dem Einfrieren (Weg C). |

**Umfang des Probe-Plug-ins** (Wegwerfcode in `plugins/probe-platine`, eigene kleine Testdaten). Bestätigt aus dem Design:

1. Ein Bauteil aus einer KiCad-Bibliothek (Ordner-Recht) platzieren.
2. Eine Leiterbahn verlegen.
3. Die Designregelprüfung im Hintergrund mit Fortschritt und Abbrechen laufen lassen.
4. Eine Gerber-Datei schreiben.
5. Den 3D-Körper der Platine mit Bohrungen und ein Bauteilmodell ins Modell setzen.
6. Schaltplan und Platine nebeneinander mit gegenseitiger Hervorhebung zeigen.

Erweitert (Vorschlag), damit auch die Querschnitts-Anforderungen bewiesen sind:

7. Eine selbst erzeugte Platine mit 10 000 Bauteilen und 30 000 Pads: Ziehen unter 5 ms je Bild, ganz neu zeichnen unter 1 s, speichern und 20-mal zurücknehmen; Speicher von Plug-in und Programm messen (Wiederholung der Leistungs-Probe mit echtem Plug-in-Code).
8. Am Bauteil: Kontextmenü, Eigenschaften-Seitenleiste (Änderung über mehrere Eingaben = ein Schritt), Tooltip, Bahnbreite im Feld auf der Fläche, Kopieren und Einfügen, ein Wert auf der Einstellungsseite.
9. Eine selbst erzeugte 80-MB-Datei im Datenordner stückweise lesen.
10. Ein Blatt als PDF schreiben.
11. Ein DRC-Ergebnis, das nach einem Tab-Wechsel ankommt, wird als veraltet erkannt.
12. Die Beispiel-Plug-ins für 0.2 und 0.3 laufen unverändert daneben.

Regel dazu: Jede vertragsrelevante Lücke wird vor 1.0 mindestens einmal aufgerufen, vom Probe-Plug-in oder vom Test-Plug-in ihrer Etappe (Netz und externe Programme gegen einen lokalen Testserver bzw. ein Testprogramm). Der Plan von Etappe 11 führt die Liste.

## 10. Offene Fragen an Dennis

Wichtigste zuerst. Jede mit Empfehlung und dem, was die Antwort ändert.

1. **Ein Elektronik-Plug-in oder mehrere** (etwa Schaltplan und Platine getrennt)? Empfehlung: **eins** mit mehreren Arbeitsbereichen. Ändert: Bei „mehrere“ kommt Lü53 (Plug-in-Kommunikation, gemeinsamer Rückgängig-Schritt über zwei Abschnitte) in Etappe 7 dazu, und Abschnitte 6.6 und 6.8 gelten so nicht mehr.
2. **Externe Programme** (Freerouting für E8, ngspice für E11): Dienst „Programm starten“ in 1.0 (Nutzer wählt das Programm, Recht wie beim Ordner)? Empfehlung: **ja**. Ändert: Bei „nein“ entfällt Lü36, Router und Simulation müssen ganz ins Plug-in (eigener Router, ngspice als WebAssembly).
3. **Datenordner ohne Rückfrage und Bibliothek dort:** Darf jedes Plug-in einen eigenen Daten- und Zwischenspeicher-Ordner ohne Rückfrage bekommen (mit Obergrenze, sichtbar in der Verwaltung), und wird die Bauteilbibliothek (rund 80 MB, passt nicht ins Paket mit höchstens 64 MiB) auf allen Systemen beim ersten Start dorthin geladen? Empfehlung: **ja zu beidem**. Ändert: Bei „Rückfrage“ kommt ein neues Recht in Lü04; ohne Download braucht es einen anderen Weg (Installer legt die Datei ab).
4. **Datum und Uhrzeit:** Die Wanduhr steht heute absichtlich auf 0 (Datenschutz). Empfehlung: **Datum und Uhrzeit auf die Sekunde gerundet freigeben, ohne Recht** (Zeitstempel in Bibliothek und Ausgabedateien). Ändert: Form von Lü06; bei „nur mit Recht“ ein neues Recht, bei „nein“ müssen Zeitstempel vom Programm kommen.
5. **Job-Ergebnis als eigener Rückgängig-Schritt?** Empfehlung: **ja**, eigener Schritt („Flächen füllen“); ein Ergebnis zu einem alten Stand wird verworfen und neu gerechnet. Ändert: Entwurf von Lü40 und Lü41; bei „nein“ müsste das Ergebnis in den Schritt des auslösenden Befehls, der dann bis zum Ende des Jobs offen bliebe.
6. **Speicher der Jobs:** 4 Jobs mit je 2 GB plus Hauptinstanz wären 10 GB. Empfehlung: **ein Budget je Plug-in** (Standard 2 GB, höchstens 4 GB), Jobs teilen es; reicht es nicht, lehnt das Programm den Job mit Meldung ab. Ändert: Lü01, Lü07 und die Manifest-Angabe `memory-mb`.
7. **Zwischenablage lesen** (Datenschutz): Empfehlung: **das Plug-in bekommt den Inhalt nur beim Einfügen-Befehl** (Strg+V oder Menü), kein freies Lesen. Ändert: Form von Lü23.
8. **Frei gewählte Hosts und Anmeldung** (E10: InvenTree, auch `http` im lokalen Netz; Digi-Key und Nexar mit OAuth über Browser und Rückruf an `127.0.0.1`): Empfehlung: **ja, jeder Host einzeln vom Nutzer freigegeben**. Ändert: Umfang von Lü33; bei „nein“ gehen nur Hosts aus dem Manifest, InvenTree fällt weg.
9. **Zeitgrenze für schreibende Flächen-Aufrufe:** Bei 10 000 Bauteilen kann ein Klick mit Platinen-Abgleich über 200 ms brauchen. Empfehlung: **Grenze für solche Aufrufe 1 s**, Ziel bleibt 100 ms (das Plug-in rechnet schrittweise); endgültig nach der Leistungs-Probe. Ändert: Lü07 und die Zeitgrenzen in `entwickler.md`.
10. **Skripte und Befehlszeile** (Fusion A02, A01): Sache des Elektronik-Plug-ins (es kann selbst eine Skriptsprache einbauen und eine Seitenleiste als Befehlszeile nutzen)? Empfehlung: **ja**. Ändert: Bei „ja“ bleibt Lü38 für nach 1.0 und ist nicht vertragsrelevant; bei „nein“ muss das Programm Befehlszeile und Skript-Schnittstelle liefern, Lü38 wird vertragsrelevant und kommt vor 1.0 (vermutlich in Etappe 6).
