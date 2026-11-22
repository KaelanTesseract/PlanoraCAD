# Plug-ins Etappe 2: Dateiabschnitte, Befehle, Baum, Dialoge, Rechte – Design

Stand 2026-11-22. Zweite Etappe von Vorhaben 1 (Plug-in-Schnittstelle). Grundlage: `docs/superpowers/specs/2026-11-19-plugin-schnittstelle-design.md` (Etappe 1 und Gesamtplan) und `docs/superpowers/specs/2026-11-20-plugin-katalog-design.md`. Beide sind auf master (Merge `b9d5b04a`). Zweig: `feature/plugins-etappe-2` ab master `51da8974`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-2`.

Entscheidungen von Dennis (Brainstorming 2026-11-22) sind als solche markiert; alles mit **Vorschlag (Claude)** hat Claude festgelegt und Dennis hat den Umfang mit „passt so“ freigegeben.

## Warum

Die Elektronik (E1 Bauteilbibliothek, E2 Schaltplan, E3 Platine auf `feature/platinen`) soll ein Plug-in werden (Vorhaben 2). Dafür muss ein Plug-in seine Daten im Dokument speichern, Befehle mit Tasten anbieten, im Baum erscheinen, richtige Dialoge zeigen, Dateien importieren/exportieren, eine Bauteilbibliothek in einem Ordner lesen und Skizzenprofile aus dem Modell lesen können (verknüpfter Platinenumriss, E3). Etappe 2 liefert genau das. Eigene Arbeitsbereiche mit Zeichenfläche und zweitem Fenster folgen in Etappe 3.

**Gelungen ist es, wenn**
- ein Befehl des Beispiel-Plug-ins Daten im Dokument ändert, das ein Rückgängig-Schritt mit Text ist, Speichern/Laden sie erhält und Rückgängig/Wiederholen das Plug-in mitzieht;
- eine Datei mit Daten eines nicht installierten Plug-ins geöffnet, mechanisch bearbeitet und gespeichert wird und die Plug-in-Daten danach Byte für Byte unverändert sind;
- zehn Versionen eines Dokuments mit einem großen, unveränderten Plug-in-Abschnitt den Abschnitt nur einmal auf der Platte haben;
- ein Plug-in-Befehl in den Einstellungen eine Taste bekommt und sie nach Neustart behält, auch wenn das Plug-in zwischendurch fehlte;
- ein Plug-in-Dialog eine Zahl mit Einheit und Formel (z. B. `Breite/2`) annimmt wie die eingebauten Dialoge;
- ein Plug-in ein Skizzenprofil liest und bei Änderung der Skizze Bescheid bekommt.

**Fehlschlag wäre:**
- Dateien ohne Plug-in-Daten werden nicht mehr bytegleich geschrieben oder bekommen Format 24;
- Daten eines fehlenden Plug-ins gehen verloren, werden verändert oder ein Versionslöschen entfernt noch gebrauchte Daten;
- ein Plug-in kommt an Dateien außerhalb dessen, was der Nutzer gewählt hat, oder an das Modell ohne Recht;
- Rückgängig stellt Modell und Plug-in-Daten auf verschiedene Stände.

## Entscheidungen

1. **„Modell ändern“ kommt später, zusammen mit E6 (3D-Platine)** (Dennis). In Etappe 2 bleibt das Recht gesperrt (Ablehnung ohne Nachfrage, Dialog „in dieser Version noch nicht verfügbar“, wie heute).
2. **Ablage der Plug-in-Daten: eigene Dateien im `.pcad`-Ordner, benannt nach ihrer Prüfsumme** (Dennis, Weg B). Verworfen: Base64 direkt in der Versionsdatei (ein Drittel größer, jede Version speichert den ganzen Abschnitt neu). Hinweis: Das Muster ist im Projekt neu (Leinwand-Bilder liegen heute als Base64 im JSON); Aufräumen beim Löschen von Versionen gehört deshalb dazu.
3. **Daten eines nicht installierten Plug-ins lassen sich mit Rückfrage entfernen** (Dennis), siehe „Plug-in-Abschnitte im Dokument“.
4. **Umfang** (Dennis: „passt so“): Abschnitte mit Rückgängig und Erhalt fremder Daten, Befehle in der Keymap, Baumknoten, Dialogbausteine (Zahl mit Einheit und Formel, Text, Auswahlliste, Haken, Knopfgruppe, Tabelle, aufklappbare Gruppe, Trennlinie, „im Modell wählen“), Datei-Dialog, Rechte „Ordner“ und „Modell lesen“. Vorschau mit Zeichenbefehlen erst in Etappe 3.

## Vertrag: API 0.2

Die WIT-Version wird `planora:plugin@0.2.0`; unter 1.0 lädt das Programm nur genau die eigene `0.y` (Regel aus Etappe 1). **Folge:** `beispiel-hallo`, `test-faelle` und das Katalog-Plug-in-Repo `KaelanTesseract/PlanoraCAD-Plugin-Hallo` müssen für 0.2 neu gebaut werden (Übergabe an die Session „PlanoraCAD Plugin-Pläne“ am Ende). **Vorschlag (Claude)**: alle bisherigen Funktionen des Vertrags bleiben in 0.2 gleich, 0.2 fügt nur hinzu. Installierte 0.1-Plug-ins werden trotzdem nicht geladen (Meldung aus Etappe 1: „braucht PlanoraCAD-Schnittstelle 0.1“); es gibt keinen Übergang.

Neu im Vertrag (Namen sind Vorschlag (Claude), der Plan legt sie fest):
- `interface document`: `get() -> option<section>` (eigener Abschnitt des aktiven Dokuments: `schema: u32`, `bytes: list<u8>`), `begin(label-key: string)`, `set(schema: u32, bytes: list<u8>)`, `commit() -> result<_, string>`, `rollback()`. Nur zwischen `begin` und `commit` darf `set` gerufen werden; `commit` ohne `set` ist kein Schritt. Ein Aufruf, der mit offener Transaktion endet, wird zurückgerollt (Ausfall oder normales Ende).
- Export `on-document(event)`: `opened`, `switched` (anderes Tab aktiv), `changed-by-undo`, `closed`. Das Plug-in liest danach mit `get()` neu.
- Export `section-upgrade(old-schema: u32, bytes: list<u8>) -> result<list<u8>, string>`.
- Baum: Export `tree() -> list<tree-node>` (`id`, `label`, `icon: option<string>`, `visible: option<bool>`, `children`, `commands: list<string>`), Export `on-tree(node-id, tree-event)` mit `select`, `set-visible(bool)`, `command(id)`.
- Dialoge: `field-kind` erweitert um `number(number-field)` mit Einheit (`none`, `length`, `angle`) und Formeltext, `choice(list<option>, selected)`, `buttons(list<option>, selected)`, `table(columns, rows, selected)`, `group(title-key, collapsed, list<field>)`, `separator`, `pick(pick-kind)` mit `sketch` / `profile`. Ereignisse liefern Werte in passender Form (Zahl in mm bzw. Grad plus Formeltext).
- Datei-Dialog: `ui.choose-file(mode: open|save, filters, suggested-name) -> request-id`; Ergebnis über `on-result` als `file(handle)` oder `cancelled`; `files.read(handle) -> result<list<u8>, string>`, `files.write(handle, bytes) -> result<_, string>`. Ein Griff gilt nur für die Instanz und nur für die gewählte Datei.
- Ordner (Recht `fs-folder`): `rights.request(fs-folder)` zeigt die Nachfrage mit Ordnerauswahl und Haken „auch schreiben“; danach `folder.list(rel-path)`, `folder.read(rel-path)`, `folder.write(rel-path, bytes)` (nur mit Schreib-Erlaubnis).
- Modell lesen (Recht `model-read`): `model.sketches() -> list<sketch-info>` (`id`, `name`, Lage der Ebene: Ursprung, x-Richtung, Normale in mm), `model.profiles(sketch-id) -> list<profile>` (äußere Schleife und Löcher; Segmente `line`, `arc` (Mittelpunkt, Radius, Start-/Endwinkel, Richtung), `polyline` für angenäherte Splines/Kegelschnitte, in Skizzenkoordinaten mm); Export `on-model(changed: list<sketch-id>)` einmal je Bild nach Änderungen.

## Programmseite

### Plug-in-Abschnitte im Dokument
- `Snapshot` bekommt `plugin_sections: BTreeMap<String, Arc<PluginSection>>` (`schema: u32`, `bytes: Arc<[u8]>`, `hash: [u8; 32]`). Damit gehören die Abschnitte automatisch zu Rückgängig, Autosave und Versionen; gleiche Bytes werden zwischen Rückgängig-Schritten geteilt.
- Ein `commit` des Plug-ins erzeugt **einen** Rückgängig-Schritt im aktiven Tab mit dem übersetzten Text des Plug-ins.
- Rückgängig/Wiederholen, das einen Abschnitt ändert ⇒ `on-document(changed-by-undo)` an das Plug-in.
- Fehlt das Plug-in: Abschnitt bleibt unverändert im `Snapshot`; beim Öffnen Hinweis „Diese Datei enthält Daten von ‚{name oder id}‘ (nicht installiert). Sie bleiben erhalten.“; grauer Baumknoten „{id} (nicht installiert)“. Rechtsklick darauf bietet **„Daten entfernen …“** (Dennis, 2026-11-22): Rückfrage mit Name und Größe; Entfernen ist ein normaler Rückgängig-Schritt, frühere Versionen behalten die Daten. Dasselbe gilt für einen beschädigten Abschnitt eines installierten Plug-ins (Gesamtprüfung, 2026-11-23): grauer Knoten „{Name} (Daten beschädigt)“ mit „Daten entfernen …“, gleiche Rückfrage, ein Rückgängig-Schritt; sonst wäre er eine Sackgasse, weil das Plug-in ihn weder lesen noch ersetzen kann.
- Schema: älter als das des Plug-ins ⇒ `section-upgrade` beim Öffnen, **bevor** der Stand in den Rückgängig-Verlauf kommt (der Verlauf beginnt beim umgestellten Stand; das Dokument gilt als geändert). Schlägt das Umstellen fehl oder ist das Schema neuer als das des Plug-ins ⇒ Abschnitt nur lesbar, `set`/`remove` geben Fehler, Hinweis „mit neuerer Version von {name} erstellt“ bzw. „konnte nicht umgestellt werden“; der Abschnitt bleibt unverändert erhalten.
- Schema des Plug-ins (Task 4): Manifest-Feld `document-schema` (optional); ohne Angabe keine Schema-Prüfung. Läuft das Plug-in beim Öffnen nicht (lädt, aus, ausgefallen), steht die Umstellung aus: Abschnitt gesperrt wie „nur lesbar“, `get()` liefert `none`, Hinweis „wird umgestellt, sobald {Plug-in} läuft“. Sobald es läuft, wird umgestellt: steht der Verlauf noch auf dem Öffnungsstand, wird dieser ersetzt (Dokument gilt als geändert), sonst ein eigener Rückgängig-Schritt „Daten von {Plug-in} umgestellt“; danach `on-document(changed-by-undo)`. Fehlschlag oder ein Ergebnis über den Grenzen (64 MiB, Summe 512 MiB) ⇒ nur lesbar mit Hinweis „konnte nicht umgestellt werden“.
- Grenze je Abschnitt **Vorschlag (Claude)**: 64 MiB (passt in den Plug-in-Speicher von 512 MB); Summe je Dokument 512 MiB. Für `files.read/write` und `folder.read/write` gilt dieselbe Grenze je Aufruf.
- `document.get/set`, `files.*`, `folder.*` und `model.*` sind **synchrone Host-Aufrufe**, die nicht durch das Postfach (8 MiB) laufen; Grenzen wie oben. Langsame Plattenzugriffe zählen nicht zur Zeitgrenze des Plug-ins (wie Etappe 1: Fristen messen nur Rechnen).
- **Ziel einer Transaktion:** das Tab, das bei `begin` aktiv ist. Wird es vor `commit` gewechselt oder geschlossen, gibt `commit` einen Fehler und nichts wird geändert. Ohne offenes Dokument gibt `begin` einen Fehler.
- **Abschnitt entfernen:** `document.remove()` innerhalb einer Transaktion entfernt den eigenen Abschnitt (ein Rückgängig-Schritt). Sind danach keine Abschnitte mehr im Dokument, wird wieder das niedrigere Format geschrieben (Format richtet sich nach dem Inhalt).
- **Laden:** Beim Öffnen werden alle Abschnitte gelesen und ihre Prüfsumme geprüft (Grenzen wie oben).
- **Keine eigenen Rechte** für `document`, Baum und Befehle (Grundausstattung wie in Etappe 1); Befehle meldet das Plug-in wie bisher zur Laufzeit über `registration`.

### Dateiformat 24
- Versionsdatei: neuer Schlüssel `plugin_abschnitte` (nur wenn nicht leer): `{ "<plugin-id>": { "schema": n, "datei": "<sha256-hex>.bin", "groesse": bytes } }`.
- Daten: `<dokument>.pcad/plugin-daten/<sha256-hex>.bin`, atomar geschrieben **vor** der Versionsdatei; existiert die Datei schon (gleiche Prüfsumme), wird sie nicht neu geschrieben.
- Autosave verweist genauso.
- Lesen: Datei fehlt oder Prüfsumme stimmt nicht ⇒ Version wird mit Hinweis geöffnet, der Abschnitt bleibt als „beschädigt“ mit seinem Verweis erhalten und wird beim Speichern unverändert wieder verwiesen (nichts geht durch das Öffnen verloren); das Plug-in bekommt für diesen Abschnitt `get() = none`, `set`/`remove` geben Fehler, und ein Hinweis erscheint.
- Aufräumen: beim Löschen einer Version oder eines Zweigs und beim Verwerfen des Autosave werden `plugin-daten/*.bin` gelöscht, auf die keine Version und kein Autosave mehr verweist.
- Format 24 nur, wenn `plugin_abschnitte` nicht leer ist; alte Dateien bleiben bytegleich (Konvention des Projekts).
- Ältere Programme lehnen Format 24 als „zu neu“ ab (bestehende Regel).

### Befehle und Tasten
- Keymap: Ziel `Plugin(String)` neben `enum Action` (Etappe-1-Spec); Belegungen in `config.keys` unter der vollen Befehls-id; bleiben erhalten, wenn das Plug-in fehlt; vorgeschlagenes Kürzel nur, wenn frei. Einstellungsseite der Tasten zeigt Plug-in-Befehle in einer eigenen Gruppe je Plug-in.

### Baum
- Je Plug-in mit Knoten ein Wurzelknoten im Browser des Modells (Name des Plug-ins), darunter `tree()`; neu abgefragt nach `commit`, Rückgängig, Tab-Wechsel. Augen wie die bestehenden Augen im Baum; Rechtsklick zeigt die `commands` des Knotens.
- Grenzen **Vorschlag (Claude)**: 10 000 Knoten, Tiefe 32, Texte 256 B.

### Dialogbausteine
- Zahl mit Einheit nutzt das bestehende Formelfeld (`formula_field.rs`) mit den Parametern des Dokuments; Einheit nach Anzeigeeinstellung (mm/Zoll, Grad).
- „Im Modell wählen“: der Dialog startet den bestehenden Wahlmodus für Skizzen bzw. Profile; Ergebnis als Skizzen-id bzw. (Skizzen-id, Profil-Index); verlangt `model-read`.
- Grenzen aus Etappe 1 (200 Felder, 1 KiB je Text) gelten, Tabelle **Vorschlag (Claude)**: 10 000 Zeilen, 32 Spalten.

### Datei-Dialog und Ordner
- Datei-Dialog des Programms (`file_chooser.rs`); Lesen ≤ 256 MiB je Datei.
- Ordner-Recht: Wahl über die Rechte-Nachfrage; Pfade relativ, `..`, absolute Pfade und Verweise (Symlinks, Junctions) aus dem Ordner heraus werden abgelehnt; gespeichert pro Plug-in in `config.plugins[id]` (Ordnerpfad und Schreib-Haken); Zurücknehmen löscht beides, danach geben `folder.*` den Fehler „Recht zurückgenommen“ (es gibt keine offenen Griffe, jeder Aufruf prüft neu).

### Modell lesen
- Liest aus dem Dokument des aktiven Tabs; Profile aus dem bestehenden Profil-Code der Skizzen; Splines/Kegelschnitte als Polylinie mit der Toleranz der Bildschirm-Tessellierung **Vorschlag (Claude)**: 0,01 mm.
- `on-model` höchstens einmal je Bild, nur für das aktive Tab, mit den Skizzen, deren Geometrie, Ebene oder Name sich geändert hat; ein Tab-Wechsel meldet `on-document(switched)` und kein `on-model`.

## Beispiel- und Test-Plug-ins
- `beispiel-hallo` 0.2: Befehl „Hallo zählen“ (Zähler im Dokument, Rückgängig), Baumknoten „Hallo ({n})“, Befehl „Text importieren“ (Datei-Dialog), Befehl „Profil lesen“ („im Modell wählen“ ⇒ Meldung mit Anzahl Segmente).
- `test-faelle`: Fälle für offene Transaktion bei Ausfall, zu großen Abschnitt, Ordner-Ausbruch (`../`), Schreiben ohne Erlaubnis, sehr großen Baum.

## Nicht-Ziele
- „Modell ändern“ (später mit E6), Arbeitsbereiche, Zeichenfläche, zweites Fenster, Vorschau mit Zeichenbefehlen (Etappe 3), langes Rechnen im Hintergrund.

## Rahmen
Wie Etappe 1: Deutsch, Texte de/en, Verhalten wie Fusion, Windows und Ubuntu, cargo-deny, volle Tests mit `CARGO_INCREMENTAL=0`/`CARGO_PROFILE_DEV_DEBUG=0`, WSL danach aufräumen, Handtests nur per Doppelklick-Start, kein Push, Merge nur auf „bitte mergen“. Neue Dialoge mit `dock_key` oder `.fixed()` (Test `dialog_dock_keys`).

## Dem Builder überlassen
Genaue WIT-Namen und Typen, Modulaufteilung, Form der Teil-Updates, Gestaltung im bestehenden Stil, Testaufbau.
