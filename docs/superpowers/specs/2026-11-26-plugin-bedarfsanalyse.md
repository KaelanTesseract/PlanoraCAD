# Plug-in-Schnittstelle 1.0: Bedarfsanalyse

Stand 2026-11-26. Zweig `feature/plugins-1-0`. Gehört zum Design [Plug-in-Schnittstelle 1.0](2026-11-26-plugin-schnittstelle-1-0-design.md) (Schritt 1, „Bedarfsanalyse“). Dennis gibt dieses Dokument frei; erst danach beginnen die Etappen.

## 1. Kopf

**Zweck.** Die Elektronik (Schaltplan, Platine und alles danach) soll als Plug-in entstehen, ohne dass PlanoraCAD selbst sich dabei noch ändert. Dieses Dokument sagt deshalb für jede Elektronik-Funktion: Was muss das **Programm** dafür bereitstellen? Gibt es das in der Schnittstelle 0.3 schon? Wenn nicht: In welcher Etappe kommt es dazu? Die Fachlogik (Netzliste, Prüfregeln, Gerber, KiCad lesen, Entflechten) liegt im Plug-in und ist hier nie eine Lücke.

**Quellen und Stichtag.**

- Elektronik E1 bis E3: Zweig `feature/platinen`, Commit `da98ee68` (Specs, Code, Tastenbelegung; nur gelesen).
- E4 bis E12: Grobplan `2026-11-13-platinen-grobplan.md` auf demselben Stand, dazu die Roadmap im Vault (E12 steht nur dort).
- Fusion Electronics: eigene Beschreibung der Funktionen von Fusion (Schaltplan, Bibliothek, Platine, Entflechten, Flächen, Regeln, 3D-Platine, Mechanik, Fertigung, Simulation, Skripte), in eigenen Worten, ohne Material von Autodesk.
- Schnittstelle heute: `crates/planora-plugin-api/wit-0.3/plugin.wit` (Paket `planora:plugin@0.3.0`), `docs/plugins/entwickler.md`, `docs/superpowers/offene-punkte.md` (Plug-ins Etappe 1 bis 3), Vault „Plugin-System Ideen“; dazu der Host-Code `crates/planora-plugin-host/src/runtime.rs` (WASI-Einstellungen).
- Bauversuch: `cargo build --locked --target wasm32-wasip2 -p <crate>` für `planora-eda`, `planora-eda-lib`, `planora-eda-convert` auf `da98ee68`, in einem eigenen Zielordner.

Ändert sich `feature/platinen` oder der Grobplan, wird diese Analyse nachgetragen.

**Lesehilfe.**

- **K01 … K52** sind Fähigkeiten des Programms (Abschnitt 3). **Lü01 … Lü39** sind Lücken (Abschnitt 8).
- Funktions-Kennungen kommen aus den Teilberichten: `E1-01` … `E3-27` (gebaut auf `feature/platinen`), `E4.1` … `E12.1` (Grobplan), `S`, `L`, `P`, `R`, `F`, `D`, `T`, `C`, `M`, `Si`, `A` (Fusion; `L01` ist eine Fusion-Funktion, keine Lücke).
- **vorhanden** heißt: Es gibt den Aufruf in der WIT 0.3; der Name steht wörtlich in Backticks (`schnittstelle.funktion`, Exporte ohne Punkt, Typen mit `typ::fall`).
- **teilweise** heißt: Ein Teil ist da, der Rest ist eine Lücke. **Lücke** heißt: fehlt ganz. **Plug-in** heißt: Das Programm muss dafür nichts liefern.
- **vertragsrelevant ja** heißt: Die Lücke ändert die WIT (neue Funktion, neues Feld, neuer Export) oder eine dokumentierte Regel des Vertrags. Solche Lücken schließen alle vor 1.0, auch wenn die Funktion nur „später“ kommt.
- **Etappe 4 … 11** sind die Bau-Etappen der Schnittstelle (Abschnitt 9). Nicht zu verwechseln mit den Elektronik-Teilprojekten E4 … E12.
- **Priorität:** „nötig“ = steht in E1 bis E12 (bei Fusion-Zeilen mit dem Teilprojekt). „später h/m/n“ = Fusion hat es, E1 bis E12 nicht (hoch, mittel, niedrig).

## 2. Kurzfassung

- Die Schnittstelle 0.3 trägt schon viel: Arbeitsbereiche mit Zeichenfläche, Ebenen, Werkzeuge, Auswahl und Ziehen durch das Programm, Dialoge mit Tabelle und Vorschau, Dokumentabschnitt mit Rückgängig, Datei- und Ordnerzugriff, Netz-Abruf, Skizzenprofile lesen. Von 52 Fähigkeiten sind 12 vorhanden, 13 teilweise, 26 fehlen, eine braucht das Programm nicht.
- Die wichtigsten Lücken: **Hintergrund-Rechnen** (`job`, Lü01), **große Daten** (Abschnitt in Teilen, Dateien stückweise, eigener Datenordner; Lü02–Lü04), **Modell schreiben** (Körper, STEP-Teile, Kollision, STEP-Export; Lü28–Lü31), **Bedienelemente** (Seitenleisten, Tabellen, Kontextmenü, Tooltips, Statuszeile, Zwischenablage, Einstellungsseite; Lü16–Lü24), **zwei Fenster** (Lü25) und **Ziehen/Maustasten wie in Fusion** (Lü08, Lü09).
- WebAssembly: Alle drei Elektronik-Crates bauen unverändert nach `wasm32-wasip2`. Zur Laufzeit fehlen Dateien (kein `std::fs`), Datum (die Wanduhr steht auf 0) und Fäden; ein Absturz in einem fremden Leser lässt sich nicht abfangen.
- Bei 10 000 Bauteilen reichen einige Grenzen nicht: 4 Mio. Punkte auf der Fläche (Kupferflächen brauchen etwa 6 Mio.), 64 MiB Abschnitt (Bauteil-Kopien allein bis 256 MiB), 64 MiB je Dateizugriff (Bibliothek 80 MB), 100 Befehle (heute 116 Tasten-Aktionen), 200 ms für schreibende Flächen-Aufrufe.
- 39 Lücken, davon 35 vertragsrelevant. Vorschlag: Etappe 4 Rechnen und Daten, 5 Fläche und Eingabe, 6 Bedienelemente, 7 Fenster und Ausgabe, 8 Modell, 9 Netz und Außenwelt, 10 Entwicklerwerkzeuge, 11 Probe-Plug-in, Nacharbeit, Einfrieren.
- Das Probe-Plug-in „Platine“ muss die sechs Schritte aus dem Design können und zusätzlich: eine Platine mit 10 000 Bauteilen flüssig ziehen, speichern und zurücknehmen; Kontextmenü, Eigenschaften-Seitenleiste und Zwischenablage benutzen; eine 80-MB-Datei stückweise lesen; ein Blatt als PDF schreiben. 0.2- und 0.3-Plug-ins laufen daneben weiter.

## 3. Fähigkeiten-Katalog

Spalte „WIT 0.3“ nennt die Aufrufe wörtlich. „Vertr.“ = vertragsrelevant.

### 3.1 Zeichenfläche und Lagen

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K01 | Arbeitsbereich mit eigener Fläche und Werkzeugleiste | vorhanden | `registration` (`workspaces`), `workspace`, `toolbar-group`, `on-canvas` (`workspace-activated`, `workspace-deactivated`) | nein |
| K02 | Zeichenelemente: Linie, Linienzug, Bogen, Kreis, Fläche mit Löchern, Text (Drehung, 9 Anker), Bild | teilweise | `canvas.upsert`, `canvas.remove`, `canvas.clear-layer`; fehlt: gespiegelter Text, Bild aus Bytes (heute nur Pfad im Paket) | ja |
| K03 | Ebenen mit Farbe, Sichtbarkeit, Wählbarkeit, Reihenfolge | vorhanden | `canvas.set-layers`, `layer-info`, `layer-color`, `color-role` | nein |
| K04 | Ansicht, Raster, Fang | teilweise | `canvas.fit-view`, `canvas.set-grid`, `canvas.set-snap-points`, `view-changed`; fehlt: Sprung/Zoom auf einen Bereich | ja |
| K05 | Ansicht von unten (gespiegelt) | Lücke | – | ja |
| K06 | Textmaß (Breite eines Texts in mm) | Lücke | – | ja |
| K07 | Thema hell/dunkel und Anzeigeeinheit (mm/Zoll, Dezimaltrenner), mit Änderungsereignis | Lücke | `host-info` hat nur `language` | ja |

### 3.2 Eingabe und Werkzeuge

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K08 | Werkzeuge mit Zeiger- und Tasten-Ereignissen | vorhanden | `canvas.begin-tool`, `canvas.end-tool`, `on-canvas` (`pointer-down`, `pointer-up`, `pointer-move`, `key`, `tool-ended`), `pointer` (`raw`, `snap`, `mods`) | nein |
| K09 | Auswahl durch das Programm, Aufleuchten, Hervorheben | vorhanden | `selection-changed`, `canvas.set-selection`, `canvas.want-hover`, `color-role` (`highlight`) | nein |
| K10 | Ziehen durch das Programm | teilweise | `canvas.set-drag-layer`, `drag-finished`; fehlt: Zwischenstand beim Ziehen (Luftlinien folgen), Drehen/Spiegeln während des Ziehens | ja |
| K11 | Rechts- und Mittelklick im Werkzeug selbst behandeln, Doppelklick | Lücke | Rechtsklick beendet heute jedes Werkzeug (`tool-ended` mit `context`); kein Doppelklick-Ereignis | ja |
| K12 | Hinweis am Zeiger | vorhanden | `canvas.set-cursor-hint` | nein |
| K13 | Befehle mit belegbaren Tasten, je Arbeitsbereich | teilweise | `command` (`shortcut`, `workspace`), `run-command`; fehlt: Arbeitsbereich in `run-command`, mehr als 100 Befehle, Pfeiltasten belegbar | ja |
| K14 | Befehlsplätze: Programm-Menüs (Einfügen, Datei), Modell-Werkzeugleiste, Registerkarten im Arbeitsbereich | Lücke | heute nur Menü „Zusatzmodule“ und `toolbar-group` | ja |
| K15 | Arbeitsbereich wechseln (Strg+1/2, „Zum Modell“) | Lücke | – | ja |

### 3.3 Bedienelemente

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K16 | Kontextmenü auf der Fläche (und Auswahlliste am Zeiger) | teilweise | Ereignis `context` in `canvas-event`; das Menü selbst fehlt | ja |
| K17 | Tooltips an Flächen-Elementen | Lücke | – | ja |
| K18 | Seitenleisten: nicht modal, andockbar, mehrere zugleich (Eigenschaften, Lagen, Übersicht, Fehler, Platzieren), Mehrfachwerte „verschieden“, Fortschrittsbalken | teilweise | `ui.open-dialog` (ein Platz `plugin_dialog` für alle Dialoge) | ja |
| K19 | Tabellen und lange Listen: sortieren, filtern, gruppieren, mehrere wählen, Doppelklick, Zellen bearbeiten, virtuell über 10 000 Zeilen | teilweise | `field-kind` (`table`), eine Zeile wählbar, höchstens 10 000 Zeilen | ja |
| K20 | Statuszeile, Meldung mit Knopf („Zeigen“) und Verlauf, Fortschritt | teilweise | `ui.message` | ja |
| K21 | Dokumentbaum mit Ordnern, Symbolen, Rechtsklick-Befehlen, Auge, Auswahlzustand | teilweise | `tree`, `on-tree`, `workspace-tree`, `on-workspace-tree`, `tree-node` (`commands`, `visible`); fehlt: Zeile als gewählt markieren | ja |
| K22 | Befehlszeile | teilweise | über eine Seitenleiste mit Textfeld (K18) machbar | nein |

### 3.4 Dialoge

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K23 | Dialoge: Text, Zahl mit Einheit und Formel, Auswahl, Schalter, Knöpfe, Gruppe, Tabelle, Vorschau, „Im Modell wählen“; Rückfrage-Schleife | vorhanden | `ui.open-dialog`, `ui.close-dialog`, `handle-dialog`, `field-kind` (`text`, `number`, `choice`, `toggle`, `buttons`, `table`, `group`, `preview`, `pick`) | nein |
| K24 | 3D-Vorschau eines Bauteilmodells (STEP) im Dialog | Lücke | – | ja |

### 3.5 Fenster, zwei Flächen, Cross-Probing

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K25 | Arbeitsbereich in eigenem Fenster, zwei Flächen gleichzeitig sichtbar | Lücke | – | ja |
| K26 | Cross-Probing: Auswahl einer Fläche färbt die andere | teilweise | `canvas.set-selection` und `canvas.upsert` nehmen jeden `workspace`; sichtbar erst mit K25 | nein |

### 3.6 Dokument, Rückgängig, Datei

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K27 | Eigener Abschnitt im Dokument; ein Befehl = ein Rückgängig-Schritt; Undo-Ereignis; Schema-Umstellung | vorhanden | `document.get`, `document.begin`, `document.set`, `document.commit`, `document.rollback`, `document.remove`, `on-document` (`changed-by-undo`), `section-upgrade` | nein |
| K28 | Großer Abschnitt in Teilen (nur Geändertes speichern und im Verlauf halten), Grenze 512 MiB | Lücke | heute ein Block, 64 MiB je Plug-in | ja |

### 3.7 Dateien, Ordner, Formate

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K29 | Datei wählen, lesen, schreiben | vorhanden | `ui.choose-file`, `files.read`, `files.write`, `request-result` (`file`) | nein |
| K30 | Ordner auflisten, lesen, schreiben | teilweise | `folder.list`, `folder.read`, `folder.write`, Recht `fs-folder`; fehlt: mehrere Ordner, Ordner je Aktion wählen (Ausgabe), löschen/umbenennen, Filterwahl im Datei-Dialog | ja |
| K31 | Große Dateien stückweise lesen und schreiben (Position, Länge) | Lücke | heute 64 MiB je Aufruf, immer ganz | ja |
| K32 | Eigener Daten- und Zwischenspeicher-Ordner des Plug-ins (ohne Rückfrage, mit Obergrenze), dauerhafte Benutzerdaten (Favoriten, eigene Bibliothek) | Lücke | – | ja |
| K33 | Fremdformate (KiCad, Gerber, Excellon, CSV, ZIP, DSN/SES, IPC-2581) | Plug-in | Fachlogik; braucht nur K29 bis K31 | nein |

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

### 3.10 Modell lesen, schreiben, 3D

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K40 | Modell lesen: Skizzen, Profile, Änderungen | vorhanden | `model.sketches`, `model.profiles`, `on-model`, Recht `model-read`, `field-kind` (`pick`) | nein |
| K41 | Körper schreiben: aus Profil und Dicke mit Löchern (auch Drehen für parametrische Modelle), Name, Farbe/Material, Stücklisten-Angaben, im Baum unter dem Plug-in, ändern und löschen, ein Rückgängig-Schritt | Lücke | `right` (`model-write`) gibt es, aber keine Funktion; `rights.request` antwortet `denied` | ja |
| K42 | STEP-Teile einsetzen mit Lage (Matrix, Rückseite gespiegelt), Instanzen teilen die Geometrie, Lage einzeln nachführen | Lücke | – | ja |
| K43 | Körper lesen (Hülle, Löcher), Überschneidung durch das Programm prüfen, Körper im 3D hervorheben | Lücke | – | ja |
| K44 | STEP-Export gewählter Körper | Lücke | – | ja |

### 3.11 Zwischenablage, Drucken, Einstellungen

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K45 | Zwischenablage (Text mit eigener Kennung) lesen und schreiben, Strg+C/V an das Plug-in | Lücke | – | ja |
| K46 | PDF aus Zeichenbytes (Seiten, Maßstab), Drucken | Lücke | – | ja |
| K47 | Einstellungsseite des Plug-ins in den Programm-Einstellungen | Lücke | – | ja |

### 3.12 Uhr, Leistung, Grundlagen, Werkzeuge

| K | Fähigkeit | Status | WIT 0.3 / was fehlt | Vertr. |
|---|---|---|---|---|
| K48 | Monotonuhr und Warten | vorhanden | WASI `monotonic-clock` (auf 1 ms gerundet), Warten nur innerhalb der Frist | nein |
| K49 | Datum und Uhrzeit | Lücke | WASI-Wanduhr steht fest auf 0 (`FesteWanduhr` im Host) | ja |
| K50 | Grenzen für große Platinen (Punkte, Texte, Befehle, Zeit, Netz) | teilweise | Grenzen in `entwickler.md`; Werte siehe Abschnitt 6 | nein |
| K51 | Texte, Sprache, Protokoll, Rechte | vorhanden | `i18n.text`, `host-info` (`language`), `log.write`, `ui.message`, `rights.request`, `rights.granted` | nein |
| K52 | Entwicklerwerkzeuge: SDK, Packwerkzeug, Entwicklermodus (aus Ordner laden, neu laden), Test-Host ohne Oberfläche | Lücke | – | nein |

**Zählung:** 52 Fähigkeiten: 12 vorhanden, 13 teilweise, 26 Lücke, 1 Plug-in. 35 betreffen beim fehlenden Teil den Vertrag (Spalte „Vertr.“ = ja).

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
| E1-09 | Zum Dokument hinzufügen | K27 | vorhanden (`document.begin`, `document.commit`) | – | nötig |
| E1-10 | Bibliothek im Hintergrund laden, Download (Linux), Fehlertext | K38, K32, K35, K20 | Lücke Lü01, Lü04, Lü33, Lü20 | 9 | nötig |
| E1-11 | Große Bibliothek (80 MB) mit Positionslesen | K31, K32 | Lücke Lü03, Lü04 | 4 | nötig |
| E1-12 | Fenster „Bauteil importieren“ (Menü Datei) | K29, K14 | Lücke Lü22 | 6 | nötig |
| E1-13 | Import Schritt 2, fremde Leser mit Absturzschutz | K29, K23, K38 | Lücke Lü01 | 4 | nötig |
| E1-14 | Eigene Bauteile im Benutzerordner | K32 | Lücke Lü04 | 4 | nötig |
| E1-15 | Baum „Elektronik → Bauteile“ mit Symbol | K21 | vorhanden (`tree`, `tree-node`) | – | nötig |
| E1-16 | Rechtsklick im Baum: Bauform, Wert, Entfernen | K21, K23 | vorhanden (`tree-node.commands`, `on-tree`, `ui.open-dialog`) | – | nötig |
| E1-17 | Baumzeile ↔ Auswahl im Plan | K21, K09 | Lücke Lü21 | 6 | nötig |
| E1-18 | Hinweis „neuere Fassung“ (Hintergrundprüfung) | K38, K21 | Lücke Lü01 | 4 | nötig |
| E1-19 | Einstellungsabschnitt Bibliothek mit Fortschritt | K47, K20, K38, K32 | Lücke Lü24, Lü20, Lü01, Lü04 | 6 | nötig |
| E1-20 | 3D-Modelle bei Bedarf laden, 3 parallel, Cache | K35, K32, K38 | Lücke Lü33, Lü04, Lü01 | 9 | nötig |
| E1-21 | Bauteil-Kopie im Dokument (bis 256 MiB) | K27, K28 | Lücke Lü02 | 4 | nötig |
| E1-22 | Werte, Einheiten, Sprache | K51, K07 | Lücke Lü12 | 5 | nötig |
| E1-23 | Texte de/en, jede Taste belegbar | K51, K13 | Lücke Lü07 | 4 | nötig |
| E1-24 | Leser fremder Formate, Umwandler (Bauzeit) | K33 | Plug-in | – | nötig |

### 4.2 E2 Schaltplan (42)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E2-01 | Entwurf neu, umbenennen, entfernen | K21, K23, K27 | vorhanden (`on-tree`, `ui.open-dialog`, `document.commit`) | – | nötig |
| E2-02 | Arbeitsbereich Schaltplan, Strg+1 von überall | K01, K15 | Lücke Lü26 | 7 | nötig |
| E2-03 | Zoom, Verschieben, F6, Sprung zum Blattpunkt | K04 | Lücke Lü13 | 5 | nötig |
| E2-04 | Zeichnen mit 10 Farbrollen hell/dunkel, Textbreite | K02, K03, K06, K07 | Lücke Lü11, Lü12 | 5 | nötig |
| E2-05 | Raster 1,27 mm, fein mit Alt, mm/Zoll | K04, K07 | Lücke Lü12 | 5 | nötig |
| E2-06 | Registerkarten Entwurf/Prüfen/Dokument, Tooltips mit Taste | K01, K14 | Lücke Lü22 | 6 | nötig |
| E2-07 | Hinweise am Zeiger, abschaltbar | K12, K47 | Lücke Lü24 | 6 | nötig |
| E2-08 | Blattrahmen, Schriftfeld (Text einpassen) | K02, K06 | Lücke Lü11 | 5 | nötig |
| E2-09 | Seitenleisten, andock- und abdockbar | K18 | Lücke Lü18 | 6 | nötig |
| E2-10 | Kontextmenü | K16 | Lücke Lü16 | 6 | nötig |
| E2-11 | 63 Tasten-Aktionen, Pfeil-Schieben | K13 | Lücke Lü07, Lü15 | 5 | nötig |
| E2-12 | Bauteile platzieren (Seitenleiste, Geisterbild) | K18, K08 | Lücke Lü18 | 6 | nötig |
| E2-13 | Rechtsklick dreht, Mittelklick spiegelt am Zeiger | K11 | Lücke Lü09 | 5 | nötig |
| E2-14 | Gatter nacheinander setzen | K08 | vorhanden (`canvas.begin-tool`) | – | nötig |
| E2-15 | Verschieben, Gummiband, Pfeile, Alt fein | K10, K13 | Lücke Lü08, Lü15 | 5 | nötig |
| E2-16 | Kopieren/Einfügen (JSON) | K45 | Lücke Lü23 | 6 | nötig |
| E2-17 | Löschen | K13, K27 | vorhanden (`run-command`, `document.commit`) | – | nötig |
| E2-18 | Ersetzen mit Pin-Liste | K23 | vorhanden (`field-kind::table`) | – | nötig |
| E2-19 | Bauform ändern | K18 | Lücke Lü18 | 6 | nötig |
| E2-20 | Ausrichten, Verteilen | K13 | vorhanden (`run-command`) | – | nötig |
| E2-21 | Eigenschaften-Leiste mit Mehrfachwerten | K18 | Lücke Lü18 | 6 | nötig |
| E2-22 | Bauteiltext neu setzen | K08 | vorhanden (`canvas.begin-tool`) | – | nötig |
| E2-23 | Neu nummerieren mit Vorschau | K23 | vorhanden (`field-kind::table`, `preview`) | – | nötig |
| E2-24 | Draht-Werkzeug (Fang, Doppelklick, Knickform per Rechtsklick) | K08, K11 | Lücke Lü09 | 5 | nötig |
| E2-25 | Verbindungspunkte | K02 | vorhanden (`canvas.upsert`) | – | nötig |
| E2-26 | Name mit Rückfrage „Netze verbinden?“ | K23, K27 | vorhanden (`handle-dialog`, `document.begin`) | – | nötig |
| E2-27 | Wert eintippen | K23 | vorhanden (`field-kind::text`) | – | nötig |
| E2-28 | Querverweis, Klick springt aufs Blatt | K08, K04 | Lücke Lü13 | 5 | nötig |
| E2-29 | Text, Linie, Texteingabe | K08, K23 | vorhanden (`canvas.begin-tool`, `ui.open-dialog`) | – | nötig |
| E2-30 | Versorgungssymbole, Hinweis beim Darüberfahren | K17 | Lücke Lü17 | 6 | nötig |
| E2-31 | Nicht-verbinden-Marke | K08 | vorhanden (`canvas.begin-tool`) | – | nötig |
| E2-32 | Bus, Mitgliederliste am Abzweig, Auffächern | K16, K23 | Lücke Lü16 | 6 | nötig |
| E2-33 | Blätter (Liste, Dialoge, Baum) | K21, K18 | Lücke Lü18 | 6 | nötig |
| E2-34 | Module, Doppelklick öffnet | K08, K11 | Lücke Lü09 | 5 | nötig |
| E2-35 | Entwurfsübersicht mit Filter und Sprung | K18, K19, K04 | Lücke Lü18, Lü19, Lü13 | 6 | nötig |
| E2-36 | Auswahl, Rahmen, Auswahlfilter, Durchschalten | K09 | Lücke Lü39 (sonst vorhanden: `selection-changed`, `layer-info`); Durchschalten im Probe prüfen | 5 | nötig |
| E2-37 | Mitlaufende Prüfung mit Markern | K02 | vorhanden (`canvas.upsert`) | – | nötig |
| E2-38 | Volle Prüfung, Fehler-Leiste gruppiert, Sprung | K18, K19, K04 | Lücke Lü18, Lü19, Lü13 | 6 | nötig |
| E2-39 | Prüf-Matrix, Netzklassen-Tabelle | K19 | Lücke Lü19 | 6 | nötig |
| E2-40 | Meldungen genehmigen | K27 | vorhanden (`document.set`) | – | nötig |
| E2-41 | PDF aller Blätter | K46, K29 | Lücke Lü27 | 7 | nötig |
| E2-42 | „Zum Modell“ | K15 | Lücke Lü26 | 7 | nötig |

### 4.3 E3 Platine (27)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E3-01 | Arbeitsbereich Platine, Strg+2, Baum | K01, K15, K21 | Lücke Lü26 | 7 | nötig |
| E3-02 | Zoom, F6, Raster, Ansicht von unten | K04, K05 | Lücke Lü10 | 5 | nötig |
| E3-03 | Zeichnen mit Farben je Lage, gespiegelter Text | K02, K03, K07 | Lücke Lü10, Lü12 | 5 | nötig |
| E3-04 | Registerkarten, Zähler „12 von 18 platziert“ | K14, K20 | Lücke Lü22, Lü20 | 6 | nötig |
| E3-05 | Seitenleiste Lagen, nächste/vorige Lage | K18, K03 | Lücke Lü18 | 6 | nötig |
| E3-06 | Seitenleisten Eigenschaften, Übersicht, Fehler | K18 | Lücke Lü18 | 6 | nötig |
| E3-07 | Schaltplan und Platine in zwei Fenstern | K25 | Lücke Lü25 | 7 | nötig |
| E3-08 | Umriss-Werkzeuge, Griffe ziehen, Maß eingeben | K08, K10 | Lücke Lü08 | 5 | nötig |
| E3-09 | Umriss aus Skizze, folgt, verlorener Bezug | K40 | vorhanden (`model.profiles`, `on-model`, `field-kind::pick`) | – | nötig |
| E3-10 | „Platine erzeugen“ im Modell-Menü | K14, K40 | Lücke Lü22 | 6 | nötig |
| E3-11 | Lagenaufbau-Dialog mit Tabelle bis 32 Lagen | K19 | Lücke Lü19 | 6 | nötig |
| E3-12 | Abgleich im selben Rückgängig-Schritt | K27, K28, K50 | Lücke Lü02, Lü07 | 4 | nötig |
| E3-13 | Rückmeldung mit „Zeigen“, Verlauf | K20 | Lücke Lü20 | 6 | nötig |
| E3-14 | Ladeprüfung mit Meldung | K27, K51 | vorhanden (`on-document`, `ui.message`) | – | nötig |
| E3-15 | Bauteile wählen, ziehen, drehen beim Ziehen, Unterseite per Mittelklick | K09, K10, K11 | Lücke Lü08, Lü09 | 5 | nötig |
| E3-16 | Ziehen mit Vorschau und Teilneuberechnung | K10, K50 | Lücke Lü08, Lü07 | 5 | nötig |
| E3-17 | Luftlinien je Netz ausblenden (Rechtsklick) | K16, K23 | Lücke Lü16 | 6 | nötig |
| E3-18 | Gruppen, Ausrichten, Verteilen | K13 | vorhanden (`run-command`) | – | nötig |
| E3-19 | Mechanisches Teil setzen, Löschen | K08, K23 | vorhanden (`canvas.begin-tool`, `ui.open-dialog`) | – | nötig |
| E3-20 | Bohrung, Text, Maß mit Einheit und Dezimaltrenner | K08, K07 | Lücke Lü12 | 5 | nötig |
| E3-21 | Einsteigerhilfen (Überlappung rot) | K02 | vorhanden (`canvas.upsert`, `color-role` `error`) | – | nötig |
| E3-22 | Mitauswahl Schaltplan ↔ Platine | K26, K25 | Lücke Lü25 | 7 | nötig |
| E3-23 | „Zum Modell“ | K15 | Lücke Lü26 | 7 | nötig |
| E3-24 | 50 Tasten-Aktionen | K13 | Lücke Lü07, Lü15 | 5 | nötig |
| E3-25 | Hinweise am Zeiger | K12 | vorhanden (`canvas.set-cursor-hint`) | – | nötig |
| E3-26 | Platine im Dateiabschnitt, alte Dateien bytegleich | K27, K28 | Lücke Lü02 | 4 | nötig |
| E3-27 | Rückgängig, Zwischenspeicher nach Wiederherstellen leeren | K27 | vorhanden (`on-document` `changed-by-undo`) | – | nötig |

### 4.4 E4 bis E12 (33)

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| E4.1 | Leiterbahnen, Kontextmenü, Eigenschaften, Statuszeile, Netzklassen | K08, K16, K18, K19, K20 | Lücke Lü16, Lü18, Lü19, Lü20 | 6 | nötig |
| E4.2 | Durchkontaktierungen, Vorgaben in Einstellungen | K08, K47 | Lücke Lü24 | 6 | nötig |
| E4.3 | Kupferflächen (lange Rechnung, viele Polygone) | K38, K02, K50 | Lücke Lü01, Lü07 | 4 | nötig |
| E4.4 | Neu füllen bei Änderung, abbrechbar | K38 | Lücke Lü01 | 4 | nötig |
| E4.5 | Designregeln mit Vorlagen, Import/Export | K19, K29 | Lücke Lü19 | 6 | nötig |
| E4.6 | Designregelprüfung, Fehlerliste, Sprung | K38, K19, K18, K04 | Lücke Lü01, Lü19, Lü18, Lü13 | 6 | nötig |
| E5.1 | Gerber X2 je Lage in einen Ordner | K30, K38 | Lücke Lü05, Lü01 | 4 | nötig |
| E5.2 | Excellon | K30 | Lücke Lü05 | 4 | nötig |
| E5.3 | Stückliste CSV | K29 | vorhanden (`ui.choose-file`, `files.write`) | – | nötig |
| E5.4 | Bestückungsliste | K29 | vorhanden (`files.write`) | – | nötig |
| E5.5 | ZIP für den Hersteller | K29, K33 | vorhanden (`files.write`; ZIP im Plug-in) | – | nötig |
| E5.6 | Vorschau der Ausgabe | K01, K02 | vorhanden (`canvas.upsert`, `canvas.set-layers`) | – | nötig |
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
| E9.1 | KiCad-Projekte öffnen | K30, K38, K27 | Lücke Lü05, Lü01 | 4 | nötig |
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
| S02 | Draht mit Knickmodi, Netz beim Überfahren hell | K08, K09, K11, K17 | Lücke Lü09, Lü17 | 6 | nötig E2 |
| S03 | Netznamen, Netzklassen | K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E2 |
| S04 | Versorgungssymbole | K18 | Lücke Lü18 | 6 | nötig E2 |
| S05 | Busse | K08, K16 | Lücke Lü16 | 6 | nötig E2 |
| S06 | Automatische Namen, neu nummerieren | K23 | vorhanden (`field-kind::table`) | – | nötig E2 |
| S07 | Mehrere Blätter, Blattverweise | K21, K16, K04 | Lücke Lü16, Lü13 | 6 | nötig E2 |
| S08 | ERC mit Fehlerliste | K19, K04 | Lücke Lü19, Lü13 | 6 | nötig E2 |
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
| L04 | Fremde Bibliotheken lesen | K33, K30 | Lücke Lü05 | 4 | nötig E1 |
| L05 | Symbol-Editor | K01, K16, K18, K19 | Lücke Lü16, Lü18, Lü19 | 6 | nötig E7 |
| L06 | Footprint-Editor | K01, K03, K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E7 |
| L07 | Padstacks | K18, K19 | Lücke Lü18, Lü19 | 6 | nötig E1/E7 |
| L08 | Footprint-Assistent | K23 | vorhanden (`field-kind::preview`) | – | nötig E7 |
| L09 | Pin-Zuordnung Symbol ↔ Footprint | K19, K25 | Lücke Lü19, Lü25 | 7 | nötig E1/E7 |
| L10 | Parametrische 3D-Modelle | K41 | Lücke Lü28 | 8 | nötig E7 |
| L11 | 3D-Modell zuordnen und ausrichten | K24, K18 | Lücke Lü32, Lü18 | 8 | nötig E1/E6 |
| L12 | Import aus Herstellerportalen | K29, K32 | Lücke Lü04 | 4 | nötig E9 |
| L13 | Online-Teilesuche mit Preis | K35, K36, K19 | Lücke Lü33, Lü34, Lü19 | 9 | nötig E10 |
| L14 | Bibliotheksprüfung | K19 | Lücke Lü19 | 6 | später m |
| L15 | Bibliotheksverwaltung (Ordner, kopieren) | K21, K32, K30 | Lücke Lü04, Lü05 | 4 | später m |
| L16 | Eigene Attribute, Artikelnummern | K18, K19 | Lücke Lü18, Lü19 | 6 | später n |

**Platine (2D)**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| P01 | Umriss aus Skizze, Linien, Aussparungen | K40, K08 | vorhanden (`model.profiles`, `canvas.begin-tool`) | – | nötig E3 |
| P02 | Lagenaufbau | K19 | Lücke Lü19 | 6 | nötig E3 |
| P03 | Bauteile aus dem Schaltplan übernehmen | K27, K28 | Lücke Lü02 | 4 | nötig E3 |
| P04 | Platzieren, drehen, Rückseite, ausrichten | K10, K11, K16 | Lücke Lü08, Lü09, Lü16 | 6 | nötig E3 |
| P05 | Luftlinien live beim Verschieben | K10 | Lücke Lü08 | 5 | nötig E3 |
| P06 | Abgleich mit Änderungsliste | K27, K23 | vorhanden (`document.commit`, `field-kind::table`) | – | nötig E3 |
| P07 | Cross-Probing | K25, K26 | Lücke Lü25 | 7 | nötig E3 |
| P08 | Raster, Fang, Einheit, Messen | K04, K07, K08 | Lücke Lü12 | 5 | nötig E3 |
| P09 | Lagenanzeige, Sets, aktive Lage | K03, K18 | Lücke Lü18 | 6 | nötig E3 |
| P10 | Bohrungen | K08 | vorhanden (`canvas.begin-tool`) | – | nötig E3 |
| P11 | Bemaßung | K08, K07 | Lücke Lü12 | 5 | nötig E3 |
| P12 | Texte, Logos, Bilder auf Kupfer | K02, K29 | Lücke Lü14 | 5 | später n |
| P13 | Starr-flex | K41 | Lücke Lü28 | 8 | später n |
| P14 | Nutzen/Panelisierung | K41, K29 | Lücke Lü28 | 8 | später m |
| P15 | Platzierungsgruppen | K13 | vorhanden (`run-command`) | – | später n |
| P16 | Platzieren aus CSV | K29 | vorhanden (`files.read`) | – | später n |
| P17 | Live-Abstandsanzeige | K10 | Lücke Lü08 | 5 | später n |
| P18 | Platine je Lage drucken/PDF | K46 | Lücke Lü27 | 7 | später n |

**Entflechten**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| R01 | Manuell routen, Winkelmodi, Netz hell | K08, K09, K11 | Lücke Lü09 | 5 | nötig E4 |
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
| R15 | Netz zeigen, alle Bahnen wählen | K09, K16 | Lücke Lü16 | 6 | später m |

**Flächen**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| F01 | Kupferfläche zeichnen, Netz, Lage | K08, K18 | Lücke Lü18 | 6 | nötig E4 |
| F02 | Abstand, Wärmefallen, Inseln | K38 | Lücke Lü01 | 4 | nötig E4 |
| F03 | Neu füllen im Hintergrund | K38, K16, K20 | Lücke Lü01, Lü16, Lü20 | 6 | nötig E4 |
| F04 | Sperrflächen | K08, K18 | Lücke Lü18 | 6 | später h |
| F05 | Schraffierte Flächen | K38 | Lücke Lü01 | 4 | später n |
| F06 | Via-Stitching | K38 | Lücke Lü01 | 4 | später n |
| F07 | Umwandeln, zusammenführen | K16 | Lücke Lü16 | 6 | später n |

**Regeln und Prüfung**

| ID | Funktion | Fähigkeit | Status | Et. | Prio |
|---|---|---|---|---|---|
| D01 | Designregeln | K19 | Lücke Lü19 | 6 | nötig E4 |
| D02 | Herstellervorlagen | K29 | vorhanden (`files.read`; Vorlagen im `.wasm`) | – | nötig E4 |
| D03 | DRC mit Fehlerliste und Sprung | K38, K19, K04 | Lücke Lü01, Lü19, Lü13 | 6 | nötig E4 |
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
| C01 | Umriss aus Skizze/Gehäuse | K40 | vorhanden (`model.profiles`, `on-model`) | – | nötig E3 |
| C02 | Platine als Bauteil, verknüpft | K41 | Lücke Lü28 | 8 | nötig E6 |
| C03 | Änderungen aus der Mechanik zurück | K40, K43 | Lücke Lü30 | 8 | nötig E3/E6 |
| C04 | Höhen-Sperrzonen aus Gehäuse | K43 | Lücke Lü30 | 8 | später m |
| C05 | Versionen im Projektverlauf | K27 | vorhanden (`document.set`; Versionen macht das Programm) | – | nötig E3 |
| C06 | Platinen-Stückliste in Gesamt-Stückliste | K41 | Lücke Lü28 (Stücklisten-Angaben am Körper) | 8 | später m |
| C07 | Kabelbaum zwischen Platinen | K41 | Lücke Lü28 | 8 | später n |
| C08 | KiCad-Projekte lesen/schreiben | K30 | Lücke Lü05 | 4 | nötig E9 |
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
| M06 | Gerber-Vorschau | K01, K02 | vorhanden (`canvas.upsert`) | – | nötig E5 |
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
| A01 | Befehlszeile | K22 | Lücke Lü38 | nach 1.0 | später m |
| A02 | Skripte für Auswertungen | K33 | Plug-in (siehe Frage 5) | – | später h |
| A03 | Belegbare Tasten | K13 | Lücke Lü07, Lü15 | 5 | nötig E1–E6 |
| A04 | Rückgängig über beide Ansichten | K27, K28 | Lücke Lü02 | 4 | nötig E2–E4 |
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
- Status der 260 Zeilen: 51 alles vorhanden, 2 nur Plug-in, 207 mit mindestens einer Lücke.
- Jede Lücke außer Lü37 (Entwicklerwerkzeuge, gilt für alle Funktionen) kommt in mindestens einer Zeile vor; es gibt also keine Lücke „auf Vorrat“.

## 6. Querliegende Anforderungen und Zielwerte

Grundlage: die Messtests auf `feature/platinen` (`crates/planora-eda/tests/schematic_perf.rs`, `crates/planora-app/tests/board_perf.rs`, `crates/planora-eda-lib/tests/search_perf.rs`), Ziel das Fünffache. Für WebAssembly rechne ich mit Faktor 1,5 bis 2 gegenüber nativ; das ist **nicht gemessen** und wird im Probe-Plug-in geprüft.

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
| Schaltplan-Befehl mit Platinen-Abgleich | 32,5 ms (ohne Grenze) | rund 160 ms nativ, 250–320 ms in WASM | 200 ms, wenn er aus `on-canvas` kommt (Klick im Werkzeug) | **reicht nicht** → Lü07 (Frage 4); Ziel: Plug-in rechnet schrittweise, unter 100 ms |
| Ziehen eines Teils | 9,4 µs je Bild, erstes Greifen 19 ms | Ziel bleibt unter 5 ms je Bild; Greifen rund 100 ms | Ereignisse im Mittel unter 1 ms | reicht; braucht aber Zwischenereignisse (Lü08) |
| Zeichenliste je Blatt | 0,17 ms | unverändert (ein Blatt wächst nicht) | – | reicht |
| Bibliothekssuche | unter 50 ms nativ | bis 100 ms in WASM | 200 ms (`handle-dialog`) | reicht; sonst als Job |
| Kupferflächen füllen | geschätzt 10–60 s (alle Flächen) | bis rund 5 min | 5 s je Befehl | nur mit `job` (Lü01) |
| Designregelprüfung | geschätzt 1–30 s | bis rund 2,5 min | 5 s | nur mit `job` |
| Neuzeichnen der ganzen Platine | – | Ziel unter 1 s (rund 31 MB Zeichenbytes, also 2 bis 3 `canvas.upsert` zu je höchstens 16 MiB) | 16 MiB je Aufruf | reicht; messen im Probe |

Ein Job meldet mindestens einmal je Sekunde Fortschritt. Abbrechen wirkt in unter 1 s; am einfachsten verwirft das Programm die Job-Instanz.

### 6.3 Elemente auf der Fläche

Abschätzung für 10 000 Bauteile auf der Platine:

- je Bauteil rund 25 Elemente (3 Pads, 6 Lötstopp- und Pastenöffnungen, rund 8 Druckstriche, Platzbedarf, 2 Texte, Montage) → 250 000;
- Leiterbahnen rund 5 Stücke je Pad → 150 000; Durchkontaktierungen 10 000; Luftlinien bis 30 000;
- **zusammen rund 440 000 Elemente**; Grenze 1 000 000 reicht (Reserve gut das Doppelte).
- **Punkte:** ohne Flächen rund 1,5 Mio. Kupferflächen auf 4 Lagen mit rund 40 Punkten je Aussparung: 30 000 × 4 × 40 ≈ 4,8 Mio. **Zusammen rund 6,3 Mio. – die Grenze von 4 Mio. reicht nicht.** Vorschlag: 16 Mio. Punkte je Arbeitsbereich und Tab, Speicher des Programms dafür im Probe messen (Lü07).
- **Texte:** heute ohne eigene Grenze (bis etwa 4 GB je Bereich möglich, offener Punkt aus Etappe 3). Bedarf bei 10 000 Bauteilen unter 2 MB. Vorschlag: 64 MiB Text- und Bildbytes je Arbeitsbereich und Tab (Lü07).
- **Ebenen:** 32 Kupfer + je Seite Druck, Lötstopp, Paste, Montage, Platzbedarf (10) + Umriss, Bohrungen, Maße, Luftlinien, Fehler, Vorschau, Gruppen (7) ≈ 49. Grenze 64 reicht, Reserve 15.
- **Fangpunkte:** 30 000 Pads plus Bahnenden, unter 200 000; Grenze 1 000 000 reicht.
- **Baum:** 10 000 Knoten reichen für Bauteil-Kopien und Blätter, nicht für alle 10 000 Bauteil-Instanzen; die gehören in die Übersicht (Tabelle, Lü19).
- **Befehle:** heute 116 Tasten-Aktionen für E1–E3 (3 + 63 + 50), E4 bis E12 bringen mehr. Grenze 100 reicht nicht. Vorschlag: 1000 (Lü07).

### 6.4 Speicher

- Plug-in im Speicher bei 10 000 Bauteilen: Bauteil-Kopien bis 256 MiB (Grenze aus E1), Platine mit Flächen 50–250 MB (Bericht 3: 1–50 MB bei 2000, mal 5), räumlicher Index der Designregelprüfung einige 100 MB. **Spitze rund 1 GB.**
- Heute: `memory-mb` bis 2048 MB **für das ganze Plug-in**. Ein Job braucht eine eigene Kopie der Daten. Vorschlag: Speicher je Instanz bis 2048 MB, Jobs mit eigenem Budget; höchstens 4 Jobs je Plug-in gleichzeitig, und das Programm lehnt einen Job ab, statt den Rechner zu überladen (Lü01).
- **Abschnitt im Dokument:** heute 64 MiB je Plug-in. Bedarf: Bauteil-Kopien bis 256 MiB + Platine bis 128 MiB ≈ 384 MiB. Vorschlag: 512 MiB je Plug-in, in Teilen zu je höchstens 64 MiB, alle Plug-ins zusammen 1 GiB (Lü02).

### 6.5 Rückgängig

- Heute speichert jedes `document.commit` den ganzen Abschnitt. Bei 300 MB und 100 Schritten wären das 30 GB.
- Mit Teilen (Lü02) ändert ein Ziehen nur den Teil „Platzierung“ (einige MB): 100 Schritte unter 1 GB. Ziel: Verlauf eines Plug-ins höchstens 1 GiB bei 100 Schritten; `commit` schreibt nur geänderte Teile und dauert unter 50 ms.
- Ein Befehl = ein Rückgängig-Schritt bleibt; der Abgleich Schaltplan → Platine steckt im selben Schritt (geht heute schon, weil beides im selben Abschnitt liegt).

### 6.6 Dateigrößen

| Datei | Größe | heute | Bedarf |
|---|---|---|---|
| Bauteilbibliothek `.pcadlib` | rund 80 MB, Index in rund 60 ms, Bauteil per Sprung (`seek`) | 64 MiB je `files.read`, immer ganz | **Positionslesen** (Lü03) aus dem Datenordner (Lü04); das Paket darf höchstens 64 MiB groß sein, die Bibliothek passt nicht hinein (Frage 2) |
| 3D-Modelle | einige GB insgesamt, je Paket bis 200 MiB | `net.get` liefert den ganzen Rumpf in den Speicher | Download in eine Datei mit Fortschritt (Lü33) in den Zwischenspeicher (Lü04) |
| Gerber, Excellon, CSV | 50 KB bis 20 MB je Datei, mehrere Dateien | eine Datei je Datei-Dialog | Ausgabeordner wählen (Lü05) |
| KiCad-Projekt, DSN/SES | 0,1 bis 50 MB | reicht | Ordner (Lü05) |
| IPC-2581, Simulations-Rohdaten | bis 100 bzw. 500 MB | 64 MiB je Aufruf | stückweise (Lü03) |
| STEP-Export | 5 bis 500 MB | – | Programmdienst (Lü31) |
| `plugin.wasm` | `planora-eda-convert.wasm` 22,8 MB (Release mit Debuginfo) | höchstens 32 MiB | reicht voraussichtlich nach `strip`; im Probe messen |

### 6.7 Zwei Fenster

Schaltplan und Platine müssen gleichzeitig sichtbar sein, beide mit eigenen Ereignissen (heute nur die eingebaute Platine abdockbar, `Place::Board`). Ein Klick in der einen Fläche färbt die andere im selben Bild (unter 16 ms): Das Plug-in setzt beide in einem Aufruf (`canvas.set-selection` bzw. `canvas.upsert` mit dem anderen `workspace`). Fehlt nur das zweite Fenster (Lü25).

### 6.8 Netz parallel

Heute 4 gleichzeitige `net.get`. Bedarf: 3 Modell-Downloads (E1-20) plus Online-Suche plus Bibliotheks-Download. Vorschlag: 8 Anfragen, Downloads in Dateien zählen getrennt (Lü07, Lü33). Ratenbegrenzung (Mouser 30 je Minute) macht das Plug-in.

### 6.9 Fäden unter WASI

`wasm32-wasip2` hat keine Fäden. Parallel rechnen geht nur über mehrere Job-Instanzen (Lü01); jede hat ihren eigenen Speicher und bekommt ihre Daten als Bytes.

## 7. WebAssembly-Befund

**Was baut.** `planora-eda` (15 s), `planora-eda-lib` (12 s) und `planora-eda-convert` (4 s) bauen mit `cargo build --locked --target wasm32-wasip2 -p <crate>` ohne Fehler und ohne Warnungen. Sie brauchen keine Programm-Crates außer `planora-i18n` (nicht `planora-kernel`, `planora-math`, `planora-sketch`, `planora-feature`); kein rayon, kein mmap, keine Oberfläche. `planora-eda-convert.wasm` ist im Release 22,8 MB groß (mit Debuginfo, ohne `strip`). Nicht geprüft: Lauf unter wasmtime, Tests unter WASM, `wasm-opt`.

**Was zur Laufzeit scheitert** (Host-Einstellungen aus `runtime.rs`: „Leeres WASI: keine Ordner, keine Umgebung, keine Argumente, kein Netz“):

| Stelle | Verhalten im Plug-in | Folge |
|---|---|---|
| `std::fs` in `planora-eda-lib` (Bibliothek, Import, LibrePCB, Horizon) und `planora-eda-convert` | kein freigegebener Ordner: jeder Zugriff schlägt fehl | Dateiarbeit über `files`/`folder`; dafür nötig: Positionslesen (Lü03), Datenordner (Lü04), mehrere Ordner (Lü05). Der Lesecode bekommt Bytes oder einen Leser über die Schnittstelle |
| `SystemTime` (Zeitstempel beim Import) | Wanduhr steht fest auf 0 (1970) | falsche Daten im Dokument → Lü06 (echte Uhrzeit, gern grob auf Sekunden) |
| `Instant` | Monotonuhr auf 1 ms gerundet | geht |
| `thread::sleep` (Warten auf Sperrdateien, `import.rs`) | geht nur innerhalb der Frist, sonst Abbruch | Sperrdatei-Warten im Plug-in streichen; der Host schreibt atomar |
| `thread::scope` in `par_map` (`planora-eda-convert`) | ein Faden lässt sich nicht starten → Panik | `par_map` unter `target_os = "wasi"` seriell (Änderung im Plug-in); parallel nur über Jobs (Lü01) |
| `catch_unwind` um fremde Leser | Rust baut `wasm32-wasip2` nach heutigem Stand mit `panic = abort` (nicht ausprobiert): eine Panik beendet die ganze Instanz | ein kaputter KiCad- oder STEP-Leser zählt als Ausfall des Plug-ins (drei Ausfälle: aus bis zum Neustart). Fremde Dateien deshalb in einem Job lesen; ein abgestürzter Job zählt nicht als Ausfall (Teil von Lü01) |
| `planora-i18n` (Fluent) | baut | die rund 284 Schlüssel `eda-*` ziehen ins `.ftl` des Plug-ins und laufen über `i18n.text` |

**Folgen.** Die Fachlogik kann ins Plug-in. Kein Programm-Crate muss mit. Drei kleine Änderungen liegen im Plug-in (seriell statt Fäden, kein Sperrdatei-Warten, Dateizugriff über die Schnittstelle). Vom Programm braucht es: Lü01, Lü03 bis Lü06.

## 8. Lückenliste

„Vertr.“ = vertragsrelevant. Etappe siehe Abschnitt 9.

| Nr | Lücke | Fähigkeit | Vertr. | Etappe |
|---|---|---|---|---|
| Lü01 | **Hintergrund-Rechnen** `job`: Job aus einem Befehl starten (eigene Instanz, Daten als Bytes), Fortschritt, Abbrechen, Ergebnis über `on-result`; ohne 5-s-Grenze; bis 4 parallel; eigenes Speicherbudget; Absturz eines Jobs ist kein Ausfall des Plug-ins | K38 | ja | 4 |
| Lü02 | **Abschnitt in Teilen**: Teile mit Schlüssel lesen und schreiben, Verlauf hält nur geänderte Teile; 512 MiB je Plug-in, Teil höchstens 64 MiB, zusammen 1 GiB | K28 | ja | 4 |
| Lü03 | **Große Dateien stückweise**: lesen ab Position, Länge erfragen, anhängend schreiben; für Datei-Griffe und Ordner | K31 | ja | 4 |
| Lü04 | **Eigener Daten- und Zwischenspeicher-Ordner** des Plug-ins ohne Rückfrage, mit Obergrenze und „Zwischenspeicher leeren“ in der Verwaltung | K32 | ja | 4 |
| Lü05 | **Mehrere Ordner**: Ordner je Aktion wählen (Ausgabe, Bibliothek, KiCad-Projekt), merken, löschen und umbenennen darin; Filterwahl im Datei-Dialog | K30 | ja | 4 |
| Lü06 | **Datum und Uhrzeit** über die WASI-Wanduhr (grob, etwa auf 1 s) | K49 | ja | 4 |
| Lü07 | **Grenzen für 10 000 Bauteile**: 16 Mio. Punkte, 64 MiB Texte/Bilder je Bereich und Tab, 1000 Befehle, 8 Netzanfragen, Zeitgrenze für schreibende Flächen-Aufrufe (Frage 4); Messtests im Release | K50 | nein | 4 |
| Lü08 | **Ziehen mit Rückmeldung**: Zwischenereignis während des Ziehens (Plug-in zeichnet Luftlinien, Gummiband), Drehen und Spiegeln während des Ziehens | K10 | ja | 5 |
| Lü09 | **Maustasten im Werkzeug**: Werkzeug darf Rechts- und Mittelklick selbst behandeln (statt Ende mit `context`), Doppelklick als Ereignis | K11 | ja | 5 |
| Lü10 | **Ansicht von unten** (Fläche gespiegelt, Auswahl und Ziehen passend) und gespiegelter Text | K05, K02 | ja | 5 |
| Lü11 | **Textmaß**: Breite und Höhe eines Texts in mm | K06 | ja | 5 |
| Lü12 | **Thema und Anzeigeeinheit** im `host-info` mit Änderungsereignis (hell/dunkel, mm/Zoll, Dezimaltrenner) | K07 | ja | 5 |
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
| Lü23 | **Zwischenablage**: Text mit eigener Kennung lesen und schreiben; Strg+C/X/V als Ereignis | K45 | ja | 6 |
| Lü24 | **Einstellungsseite** des Plug-ins (beschriebene Felder wie im Dialog, Werte im Datenordner) | K47 | ja | 6 |
| Lü25 | **Zweites Fenster**: Arbeitsbereich abdocken (vom Nutzer und per Befehl), zwei Flächen gleichzeitig mit eigenen Ereignissen | K25 | ja | 7 |
| Lü26 | **Arbeitsbereich wechseln** per Aufruf (auch „Zum Modell“) | K15 | ja | 7 |
| Lü27 | **PDF und Drucken** aus Zeichenbytes (Seitengröße, Maßstab, mehrere Seiten) über die vorhandene PDF-Ausgabe | K46 | ja | 7 |
| Lü28 | **Körper schreiben** (`model-write`): Körper aus Profil und Dicke mit Löchern, Drehen, Name, Farbe/Textur, Stücklisten-Angaben, Ordner im Baum, ändern, löschen, ein Rückgängig-Schritt | K41 | ja | 8 |
| Lü29 | **STEP-Teile** einsetzen (Bytes), Lage als Matrix, Instanzen teilen Geometrie, Lage einzeln nachführen | K42 | ja | 8 |
| Lü30 | **Körper lesen und prüfen**: Hülle und Löcher lesen, Überschneidung und Abstand durch das Programm, Körper im 3D hervorheben | K43 | ja | 8 |
| Lü31 | **STEP-Export** gewählter Körper | K44 | ja | 8 |
| Lü32 | **3D-Vorschau** eines STEP-Modells im Dialog | K24 | ja | 8 |
| Lü33 | **Netz erweitert**: Methode, Kopfzeilen, Rumpf; Download in Datei mit Fortschritt und Abbruch; Hosts, die der Nutzer zur Laufzeit freigibt (Frage 3) | K35 | ja | 9 |
| Lü34 | **Geheimnisse** (API-Schlüssel) sicher speichern | K36 | ja | 9 |
| Lü35 | **Link im Browser öffnen** (mit Rückfrage) | K37 | ja | 9 |
| Lü36 | **Externes Programm starten**: Nutzer wählt das Programm, Ein- und Ausgabe über einen Arbeitsordner, Fortschritt aus der Ausgabe, Abbrechen (Frage 1) | K39 | ja | 9 |
| Lü37 | **Entwicklerwerkzeuge**: SDK zum Mitnehmen, Packwerkzeug, Entwicklermodus (aus Ordner laden, neu laden, Protokoll), Test-Host für `cargo test` | K52 | nein | 10 |
| Lü38 | **Befehlszeile** als eigenes Bedienelement (Fusion A01, „später“; geht vorerst über eine Seitenleiste) | K22 | nein | nach 1.0 |
| Lü39 | **Restpunkte der Fläche** aus Etappe 3, die Schaltplan und Platine spüren: 3 bis 6 px Bewegung wird Rahmen statt Klick, Fang-Ausschluss nur ab Zugbeginn, Rückgängig beendet kein Plug-in-Werkzeug, Esc ohne Fokus | K08, K09 | nein | 5 |

**Zählung:** 39 Lücken, davon 35 vertragsrelevant (alle außer Lü07, Lü37, Lü38, Lü39). Keine vertragsrelevante Lücke liegt nach 1.0.

## 9. Etappenschnitt 4 bis 11

Jede Etappe bekommt eigene Spec, eigenen Plan, Gesamtprüfung (Windows und Ubuntu), Handtest nach Dennis' Go und Merge auf „bitte mergen“. Jede Etappe erweitert die WIT nur hinzufügend und baut ein Test-Plug-in, das ihre neuen Aufrufe benutzt; der Test-Host wächst dabei mit. Die Arbeitsversion heißt `planora:plugin@0.4.0`, `@0.5.0` usw.; 0.2 und 0.3 laden weiter.

| Etappe | Inhalt | Lücken | Warum hier |
|---|---|---|---|
| **4 Rechnen und Daten** | `job`, Abschnitt in Teilen, Dateien stückweise, Datenordner, mehrere Ordner, Uhrzeit, Grenzen und Messtests für 10 000 Bauteile | Lü01–Lü07 | Größtes Risiko und Grundlage für fast alles: Kupferflächen, Prüfung, Bibliothek, Import und die WebAssembly-Hindernisse hängen daran. Die Messtests geben den späteren Etappen Zahlen. |
| **5 Fläche und Eingabe** | Ziehen mit Rückmeldung, Maustasten und Doppelklick, Ansicht von unten, Textmaß, Thema/Einheit, Sprung, Bild aus Bytes, Bereich in `run-command`, Pfeiltasten, Restpunkte der Fläche | Lü08–Lü15, Lü39 | Baut direkt auf der Fläche von 0.3 auf; ohne sie lässt sich weder Schaltplan noch Platine wie in Fusion bedienen. Klein genug, um früh fertig zu werden. |
| **6 Bedienelemente** | Kontextmenü, Tooltips, Seitenleisten, Tabellen, Statuszeile mit Fortschritt, Baum-Auswahl, Befehlsplätze, Zwischenablage, Einstellungsseite | Lü16–Lü24 | Braucht den Job-Fortschritt aus 4 und die Ereignisse aus 5 (Rechtsklick, Doppelklick). Größter Block für E2 bis E4. |
| **7 Fenster und Ausgabe** | zweites Fenster, Arbeitsbereich wechseln, PDF und Drucken | Lü25–Lü27 | Cross-Probing setzt Seitenleisten und Auswahl voraus; PDF nutzt die fertigen Zeichenbytes. |
| **8 Modell** | Körper schreiben, STEP-Teile, Körper lesen und Kollision, STEP-Export, 3D-Vorschau | Lü28–Lü32 | Eigener großer Bereich im Programm (Kernel, Verlauf, Baum). Die Kollision läuft als Job (4). Danach ist E6 möglich. |
| **9 Netz und Außenwelt** | Netz erweitert mit Downloads, Geheimnisse, Link öffnen, externe Programme | Lü33–Lü36 | Downloads schreiben in den Datenordner (4) und zeigen Fortschritt (6); externe Programme brauchen Job-artigen Fortschritt und Ordner. Sicherheitsfragen gebündelt (Fragen 1 und 3). |
| **10 Entwicklerwerkzeuge** | SDK, Packwerkzeug, Entwicklermodus, Test-Host auslieferbar | Lü37 | Erst wenn der Vertrag vollständig ist, lohnt das SDK; das Probe-Plug-in wird damit gebaut. |
| **11 Probe-Plug-in, Nacharbeit, Einfrieren** | Probe-Plug-in „Platine“ bauen; was fehlt, nachrüsten; neu prüfen; WIT `planora:plugin@1.0.0`, Doku „Stand 1.0“, Versionsregel verbindlich | was das Probe findet | Beweis vor dem Einfrieren (Weg C). |

**Umfang des Probe-Plug-ins** (Wegwerfcode in `plugins/probe-platine`, eigene kleine Testdaten). Bestätigt aus dem Design:

1. Ein Bauteil aus einer KiCad-Bibliothek (Ordner-Recht) platzieren.
2. Eine Leiterbahn verlegen.
3. Die Designregelprüfung im Hintergrund mit Fortschritt und Abbrechen laufen lassen.
4. Eine Gerber-Datei schreiben.
5. Den 3D-Körper der Platine mit Bohrungen und ein Bauteilmodell ins Modell setzen.
6. Schaltplan und Platine nebeneinander mit gegenseitiger Hervorhebung zeigen.

Erweitert (Vorschlag), damit auch die Querschnitts-Anforderungen bewiesen sind:

7. Eine selbst erzeugte Platine mit 10 000 Bauteilen und 30 000 Pads: Ziehen unter 5 ms je Bild, ganz neu zeichnen unter 1 s, speichern und 20-mal zurücknehmen; Speicher von Plug-in und Programm messen.
8. Am Bauteil: Kontextmenü, Eigenschaften-Seitenleiste, Tooltip, Kopieren und Einfügen, ein Wert auf der Einstellungsseite.
9. Eine selbst erzeugte 80-MB-Datei im Datenordner stückweise lesen.
10. Ein Blatt als PDF schreiben.
11. Die Beispiel-Plug-ins für 0.2 und 0.3 laufen unverändert daneben.

Regel dazu: Jede vertragsrelevante Lücke wird vor 1.0 mindestens einmal aufgerufen, vom Probe-Plug-in oder vom Test-Plug-in ihrer Etappe (Netz und externe Programme gegen einen lokalen Testserver bzw. ein Testprogramm). Der Plan von Etappe 11 führt die Liste.

## 10. Offene Fragen an Dennis

1. **Externe Programme** (Freerouting für E8, ngspice für E11): Soll 1.0 einen Dienst „Programm starten“ haben (Nutzer wählt das Programm, Recht wie beim Ordner)? Ohne ihn müssen Router und Simulation ganz im Plug-in laufen (eigener Router, ngspice als WebAssembly), sonst bräuchte es nach 1.0 eine Programmänderung. Vorschlag: Dienst bauen (Lü36).
2. **Bauteilbibliothek ausliefern:** Die Datei (rund 80 MB) passt nicht ins Plug-in-Paket (höchstens 64 MiB). Soll sie auf allen Systemen beim ersten Start in den Datenordner geladen werden, wie heute unter Linux? Vorschlag: ja, mit Fortschritt und „Erneut versuchen“.
3. **Frei gewählte Hosts und Anmeldung** (E10: InvenTree, auch `http` im lokalen Netz; Digi-Key und Nexar mit OAuth über Browser und Rückruf an `127.0.0.1`): in 1.0 zulassen? Vorschlag: ja, jeder Host einzeln vom Nutzer freigegeben.
4. **Zeitgrenze für schreibende Flächen-Aufrufe:** Bei 10 000 Bauteilen kann ein Klick mit Platinen-Abgleich über 200 ms brauchen. Grenze für solche Aufrufe auf 1 s heben (Ziel bleibt 100 ms, das Plug-in rechnet schrittweise)? Vorschlag: ja.
5. **Skripte und Befehlszeile** (Fusion A02, A01): Gelten sie als Sache des Elektronik-Plug-ins (es kann selbst eine Skriptsprache einbauen und eine Seitenleiste als Befehlszeile nutzen), sodass das Programm dafür nichts Eigenes braucht? Vorschlag: ja; dann bleibt nur Lü38 für nach 1.0.
