# Plug-ins Etappe 3: Arbeitsbereiche mit Zeichenfläche – Design

Stand 2026-11-25. Zweig `feature/plugins-etappe-3` ab master `99406491`, Worktree `D:\Testumgebung\PlanoraCAD-plugins-3`. Baut auf [Etappe 1](2026-11-19-plugin-schnittstelle-design.md) (Abschnitt „Arbeitsbereiche und Zeichenfläche (Etappe 3)“) und [Etappe 2](2026-11-22-plugins-etappe-2-design.md) auf. Mit **Vorschlag (Claude)** markierte Festlegungen sind Claudes Entscheidung und dürfen beim Lesen korrigiert werden; alles andere hat Dennis entschieden.

## Warum

Die Elektronik (E1 Bibliothek, E2 Schaltplan, E3 Platine, heute fest eingebaut auf `feature/platinen`) soll als Plug-in laufen. Dennis will das Plug-in-System so weit haben, dass die Plug-ins danach **unabhängig vom Programm** entwickelt werden können: Wer am Platinen-Plug-in arbeitet, soll PlanoraCAD dafür nicht mehr ändern müssen. Etappe 3 liefert dafür das größte fehlende Stück, die eigene Zeichenfläche, und zwei Grundlagen: eine Schnittstelle, die ältere Plug-ins weiter lädt, und keine ungeprüften Riesenkopien aus dem Plug-in-Speicher. Der Maßstab für jede Lücke: Könnte das heutige `board_view.rs`/`schematic_view.rs` von `feature/platinen` damit als Plug-in gebaut werden?

Übersicht aller offenen Punkte: Vault `Projekte/PlanoraCAD/Plugin-System Ideen.md`. Diese Etappe deckt dort die Punkte 1, 2, 5 und 6.

## Gelungen ist Etappe 3, wenn

- `beispiel-flaeche` zwei Arbeitsbereiche anmeldet, die im Umschalter neben „Konstruktion“ und „Zeichnung“ stehen, jeder mit eigener Leiste, eigenem Baum und einer Zeichenfläche;
- man darin Rechtecke und Linien zeichnet (Vorschau folgt dem Zeiger, gerechnet vom Plug-in), auswählt (Klick, Shift/Strg, Rahmen von links und von rechts), verschiebt (flüssig, ohne Plug-in-Aufruf je Bild) und löscht, und jeder dieser Befehle ein Rückgängig-Schritt ist;
- eine Fläche mit 2000 Elementen sich beim Ziehen und Zoomen flüssig anfühlt (Messtest: ≤ 1 ms Programmseite je Bild im Release);
- eine Fläche sich in ein zweites Fenster lösen und mit X wieder andocken lässt, und beide Flächen eines Plug-ins gleichzeitig zu sehen sind;
- ein Dialog des Plug-ins eine Vorschau mit denselben Zeichenbefehlen zeigt;
- `beispiel-hallo` 0.2.0 unverändert weiter lädt und läuft;
- ein Plug-in, das 10 Mio. Elemente oder einen 2-GB-Text schicken will, abgewiesen wird, ohne dass das Programm dafür Speicher anlegt.

**Fehlschlag wäre:** das Programm ruckelt, weil es je Bild auf ein Plug-in wartet; Auswahl, Zoom oder Tasten bedienen sich in der Plug-in-Fläche anders als im Programm; ein Plug-in-Fehler mitten im Ziehen oder Zeichnen hinterlässt Reste im Dokument; 0.2-Plug-ins starten nicht mehr; eine Datei ohne Plug-in-Daten wird nicht mehr bytegleich geschrieben (Etappe 3 bringt **kein** neues Dateiformat).

## Entscheidungen von Dennis

1. **Vorschau beim Zeichnen rechnet das Plug-in (A):** Ein Werkzeug des Plug-ins bekommt jede Mausbewegung und antwortet mit Änderungen an einer Vorschau-Ebene (Leiterbahn mit 45°-Knick, Draht mit Abzweig). Verworfen: feste Gummiband-Werkzeuge im Programm (B), weil jede Sonderform ins Programm müsste.
2. **Verschieben einer Auswahl macht das Programm** (aus der Etappe-1-Spec): Zieh-Ebene, Ergebnis erst beim Loslassen.
3. **Mehrere Arbeitsbereiche je Plug-in (A):** „Schaltplan“ und „Platine“ sind zwei Einträge im Umschalter, jeder mit Leiste, Baum und genau einer Fläche; gleichzeitig sichtbar über Abdocken. Wie heute auf `feature/platinen` und ähnlich wie Fusion. Verworfen: ein Arbeitsbereich mit zwei Flächen (B).
4. **Weg 1: eigene Fläche im Programm über den egui-Painter.** Verworfen: wgpu-Zeichenweg (Weg 2, viel mehr Arbeit, erst wenn Weg 1 nachweislich nicht reicht; die Plug-in-Schnittstelle bliebe gleich) und Bilder vom Plug-in (Weg 3, widerspricht „keine freien Pixel“).
5. Umfang: Etappe 3 der Spec plus Vorschau in Dialogen, Speicherlücke und stabile Schnittstelle (Dennis, 2026-11-25: „fange mit Etappe 3 an“ zur Liste mit dieser Reihenfolge).

## Vorgehen (Approaches)

| Weg | Was | Für | Gegen |
|---|---|---|---|
| **1 (gewählt)** | `CanvasView` in `planora-app`, Ebenen im Programm zwischengespeichert, je Ebene ein fertiges egui-`Mesh`, Raster für Sichtbarkeit und Treffer | gleicher Weg wie die heutige Platine, Programmschrift und Farben gratis, Abdocken wie `Place::Board` | Grenze bei sehr großen Platinen (≫ 100 000 Elemente) |
| 2 | wgpu-Callback wie `stroke.rs` | schnell bei riesigen Mengen | Text, Bilder, Flächen mit Löchern und Abdocken eigens bauen |
| 3 | Plug-in liefert Bilder | einfach im Programm | Anti-Ziel der Spec, sieht fremd aus, Zoom braucht Plug-in |

## Vertrag: API 0.3

- WIT `planora:plugin@0.3.0`, `API_VERSION = "0.3"`. Alle Typen und Aufrufe aus 0.2 bleiben gleich; 0.3 fügt nur hinzu.
- **Stabile Schnittstelle:** Das Programm lädt Plug-ins mit `api = "0.2"` **und** `api = "0.3"`. **Vorschlag (Claude):** Der Host bindet beide Welten (zwei `bindgen!`-Läufe, gemeinsame Host-Dienste; 0.2 ist eine Teilmenge). Ab jetzt gilt die Regel „eine Nebenversion fügt nur hinzu“; ein Programm lädt jede ältere Nebenversion seiner Reihe. `check_api` (`runtime.rs`) wird zur Liste unterstützter Versionen; die Meldung `plugin-api-mismatch` nennt sie. Mit 1.0 (nach dem Umzug der Elektronik) friert der Vertrag ein. Die Regel steht in `docs/plugins/entwickler.md`.
- 0.1 bleibt ausgesperrt (wie in Etappe 2 entschieden).

### Neues in 0.3

- **Anmeldung:** `registration` bekommt `workspaces: list<workspace>`. Ein Arbeitsbereich hat `id`, Namensschlüssel, Symbol aus dem Paket, eine Leiste (Gruppen mit Knöpfen, die Befehle des Plug-ins auslösen; Ausklapp-Knopf für Untergruppen wie in Fusion), einen eigenen Baum (gleiche Knotentypen wie 0.2, aber je Arbeitsbereich) und genau eine Zeichenfläche. `check_registration` prüft das mit.
- **Zeichenfläche (`canvas`, Import):** `upsert(workspace, layer, bytes)`, `remove(workspace, layer, ids-bytes)`, `clear-layer`, `set-layers(workspace, list<layer-info>)` (Name, Reihenfolge, sichtbar, wählbar, Farbe als Rolle oder RGB), `set-snap-points(workspace, layer, bytes)`, `set-drag-layer(workspace, ids)`, `set-selection(workspace, ids)`, `set-cursor-hint(text-key)`, `fit-view`.
- **Ereignisse (Export):** `on-canvas(workspace, canvas-event)` mit `pointer-move`, `pointer-down/up` (Weltkoordinaten nach dem Fangen, Taste, Modifikatoren), `key` (nur Tasten, die keinem Befehl gehören), `escape`, `context` (Rechtsklick), `selection-changed(ids)`, `drag-finished(ids, dx, dy)`, `workspace-activated/deactivated`, `view-changed` (sichtbares Rechteck, Maßstab; höchstens einmal je Bild).
- **Werkzeuge:** Ein Befehl kann ein Werkzeug starten (`canvas.begin-tool(workspace)`); solange es läuft, gehen Zeiger- und Tastenereignisse an das Plug-in statt an die Auswahl. Esc, Rechtsklick und Werkzeugwechsel beenden es; das Plug-in räumt die Vorschau-Ebene, eine offene Transaktion wird verworfen. Ein Befehl = ein Rückgängig-Schritt, Abbruch hinterlässt nichts.
- **Dialog-Vorschau:** neuer Dialogbaustein `preview(id, höhe, bytes)` mit denselben Zeichenbefehlen (eigene kleine Welt, Ansicht passt sich ein, kein Fangen, kein Ziehen).

## Zeichenbefehle (Bytes-Format)

- Elemente gehen als **gepackte Bytes** über die Grenze, nicht als WIT-Listen: Das Programm prüft die Länge des `list<u8>` gegen die Grenze, bevor wasmtime-Werte entstehen, und liest dann Element für Element mit harten Zählern. **Vorschlag (Claude):** kleines eigenes Binärformat (Little Endian, Kopf mit Formatversion und Anzahl, je Element Kennung `u64`, Art, Stil, Geometrie); das SDK bzw. die Beispiele bekommen einen Schreiber dafür (`planora-plugin-api` als reiner Rust-Crate ohne Host-Abhängigkeit, auch für Plug-ins nutzbar).
- Arten: Linie, Polylinie (offen/geschlossen), Bogen (Mitte, Radius, Start-/Endwinkel), Kreis, gefüllte Fläche mit Löchern, Text (Programmschrift, Höhe in Welt- oder Bildschirmeinheiten, Ausrichtung, Drehung), Bild aus dem Paket (PNG, Lage und Größe in Welt).
- Stil: Farbe als **Rolle** aus dem Design (Vordergrund, gedämpft, Auswahl, Hervorhebung, Gitter, Warnung, Fehler; hell/dunkel folgt automatisch) oder RGBA; Strichbreite in Welt- oder Bildschirmeinheiten; durchgezogen/gestrichelt; Füllung.
- Welt: **Vorschlag (Claude):** `f64` in Millimetern, y nach oben (wie CAD); Anzeige in mm oder Zoll folgt der Programmeinstellung (Lineal, Koordinatenanzeige).
- Kennungen sind je Arbeitsbereich eindeutig über alle Ebenen; Elemente ohne Kennung (0) sind nicht wählbar.

## Zeichenfläche im Programm

- **Herkunft des Codes:** **Vorschlag (Claude):** `CanvasView`, `Place::Canvas` und `WorkArea::Plugin` entstehen **neu auf master**, nach dem Vorbild von `feature/platinen`, aber ohne Elektronik-Code zu übernehmen (Regel: Platinen kommen nicht nach master). `feature/platinen` bleibt unangetastet; die Konflikte beim späteren Holen von master dorthin sind in Kauf genommen, weil die Elektronik ohnehin auf die Plug-in-Fläche umzieht.
- `CanvasView` (neues Modul in `planora-app`), gelöst aus den heutigen Vorbildern: Transform wie `ViewXform` (`feature/platinen`, `schematic_state.rs`), Zoom um den Zeiger mit `keymap::mouse` (Mausrad, Pinch), Verschieben mit der mittleren Maustaste bzw. der Programm-Keymap (offener Punkt aus E3, hier richtig), Gitter, Fadenkreuz, Lineal, Koordinatenanzeige. Plug-ins rechnen nie Bildschirmkoordinaten.
- **Zwischenspeicher:** je Ebene die zerlegten Elemente und ein fertiges `egui::Mesh` in Weltkoordinaten; neu gebaut nur bei Änderung der Ebene oder wenn Bildschirm-Strichbreiten einen anderen Maßstab brauchen (**Vorschlag (Claude):** Neuaufbau beim Zoom gedrosselt, dazwischen skaliert). Ein gleichmäßiges Raster je Arbeitsbereich für Sichtbarkeit, Treffer und Rahmenauswahl.
- **Auswahl und Hervorhebung macht das Programm** wie im Modell: Aufleuchten unter dem Zeiger, Klick, Shift/Strg, Rahmen von links (ganz drin) und von rechts (berührt) wie Fusion, Esc leert. Das Plug-in bekommt `selection-changed` und kann die Auswahl setzen.
- **Ziehen:** Ziehen auf einem gewählten Element verschiebt die Auswahl im Programm (die gewählten Elemente werden als Zieh-Ebene versetzt gezeichnet, Fangen am Gitter und an Fangpunkten); beim Loslassen `drag-finished`, das Plug-in schreibt das Ergebnis als ein Rückgängig-Schritt. Das Plug-in kann zusätzlich eine eigene Zieh-Ebene melden (Luftlinien, die mitwandern), die das Programm mitverschiebt.
- **Fangen:** Gitter (Weite vom Plug-in je Arbeitsbereich, an/aus über die Programm-Keymap) und Fangpunkte des Plug-ins; Fangmarke wie in der Skizze.
- **Aufrufe je Bild:** höchstens ein `pointer-move` je Bild und Fläche, nur bei Bewegung und nur während ein Werkzeug läuft oder das Plug-in Hover-Ereignisse verlangt hat. **Vorschlag (Claude):** Die Aufrufe bleiben **synchron im Oberflächen-Thread** wie heute (`PluginHost::invoke`), als `Ui`-Aufruf mit 200 ms Frist; die Frist ist nur die Notbremse für kaputte Plug-ins. Ein gesundes Plug-in braucht für eine Bewegung unter 1 ms; braucht es im Mittel über 8 ms, schreibt das Programm einmal einen Hinweis ins Protokoll (ruckelndes Plug-in). Mehrere Bewegungen eines Bildes werden zur letzten zusammengefasst; `pointer-down/up`, `key`, `escape` und `context` werden nie zusammengefasst und gehen in ihrer Reihenfolge vor der zusammengefassten Bewegung hinaus. Ein Umbau auf einen Arbeits-Thread ist **nicht** Teil dieser Etappe.
- **Transaktionen und Werkzeuge:** **Vorschlag (Claude):** Es bleibt beim heutigen Modell: Eine Transaktion lebt nur innerhalb eines Aufrufs; was am Ende eines Aufrufs offen ist, verwirft das Programm. Ein Werkzeug mit mehreren Klicks (Polylinie, Leiterbahn mit Knicken) hält seinen Zwischenstand im eigenen Speicher und in der Vorschau-Ebene und schreibt das Ergebnis im abschließenden Aufruf in **einem** `begin`/`commit` – ein Befehl, ein Rückgängig-Schritt. Esc, Rechtsklick „Fertig“ und Werkzeugwechsel melden dem Plug-in das Ende; Rückgängig, Tab-Wechsel oder ein Fehler während des Werkzeugs beenden es ohne Ergebnis.
- **Tasten:** **Vorschlag (Claude), wie Fusion:** Tasten, die einem Befehl gehören, lösen auch während eines Plug-in-Werkzeugs den Befehl aus (ein anderes Werkzeugkürzel beendet das laufende Werkzeug, wie in der Skizze). Das Plug-in bekommt per `key` nur Tasten ohne Belegung. Befehle eines Plug-ins können einem Arbeitsbereich zugeordnet werden (`workspace` am Befehl) und sind dann nur dort aktiv; zwei Arbeitsbereiche dürfen dieselbe Taste für verschiedene Befehle nutzen, die Konfliktprüfung der Keymap zählt nur Befehle, die gleichzeitig aktiv sein können.
- **Wiederherstellen:** **Vorschlag (Claude):** Die Ebenen sind reiner Zwischenspeicher des Programms, gehalten **je Tab und Arbeitsbereich**, nie im `Snapshot`. Nach `opened`, `switched`, `changed-by-undo` und dem Aktivieren eines Arbeitsbereichs zeichnet das Plug-in neu (`clear-layer`/`upsert`); bis dahin zeigt die Fläche den letzten Stand dieses Tabs. Nach `drag-finished` bleibt die Auswahl versetzt gezeichnet, bis der Aufruf zurückkommt (synchron, also im selben Bild); scheitert er oder schreibt das Plug-in nichts, springt sie zurück.
- **Leiste und Baum:** Leiste im Fusion-Stil mit den Gruppen des Plug-ins; Baum wie in Etappe 2, nur an den Arbeitsbereich gebunden. Kontextmenü im Baum wie bisher.
- **Umschalter:** `WorkArea` bekommt `Plugin { plugin, workspace }` (je Tab wie `Model` und `Drawing`); Shell-Felder wie im Zeichnungsmodus. Fehlt das Plug-in oder ist es abgeschaltet, verschwindet der Eintrag; ein offener Plug-in-Arbeitsbereich fällt auf „Konstruktion“ zurück.
- **Zweites Fenster:** neuer Platz `Place::Canvas(index)` (**Vorschlag (Claude):** Index in eine Tabelle angemeldeter Arbeitsbereiche, Schlüssel in `config.json` `canvas:<plugin>/<workspace>`), Vorbild `Place::Board` auf `feature/platinen`. Abgedockt zeigt das Fenster die Fläche des Arbeitsbereichs, auch während im Hauptfenster ein anderer Arbeitsbereich aktiv ist; X dockt wieder an.

## Speicherlücke

- Neue Aufrufe mit großen Mengen nehmen nur `list<u8>`; das Programm prüft die Länge vor dem Auslesen (**Vorschlag (Claude):** je Aufruf höchstens 16 MiB, je Arbeitsbereich höchstens 1 Mio. Elemente).
- Für die bestehenden 0.2-Aufrufe mit Listen und Texten (`tree`, `ui.open-dialog`, Filter von `ui.choose-file`, `log.write`, `ui.message`, `document.set`, `files.write`, `folder.write`) wird die Größe **vor dem Kopieren** begrenzt. **Vorschlag (Claude):** Weg (a) aus `offene-punkte.md`: an diesen Stellen `WasmList`/`WasmStr` bzw. typisierte Host-Funktionen, die Länge aus dem Plug-in-Speicher lesen und gegen die Grenze prüfen, bevor kopiert wird; wo wasmtime das für verschachtelte Werte nicht erlaubt (Baum, Dialog), eine Speichergrenze je Aufruf über den `ResourceLimiter`-Zähler. Der Builder wählt je Stelle den gangbaren Weg; Ergebnis muss sein: kein Aufruf legt im Programm mehr als die Grenze plus einen kleinen festen Rest an.
- Test-Plug-in `test-faelle` bekommt Fälle für jede Stelle (Riesenliste, Riesentext, Riesenbaum).

## Beispiel- und Test-Plug-ins

- **`beispiel-flaeche`** (neu, Rust, `api = "0.3"`): zwei Arbeitsbereiche „Fläche A“ und „Fläche B“; Werkzeuge Rechteck und Linie mit Vorschau, Löschen, Verschieben über die Programm-Auswahl, Ebenen „Rahmen“ und „Linien“ mit Augen, Fangpunkte an Ecken, Daten im Dokument (Etappe-2-Abschnitt), Baumknoten je Element, Dialog „Rechteck bearbeiten“ mit Vorschau. Befehl „2000 Elemente erzeugen“ für Messtest und Handtest.
- `beispiel-hallo` bleibt 0.2.0 und dient als Test, dass 0.2 weiter lädt.
- `test-faelle` deckt Fristen bei Canvas-Ereignissen, kaputte Bytes, Grenzen und Fehler mitten im Werkzeug ab.

## Messtests (im Release, `--ignored`)

- 2000 Elemente (gemischt), Ziehen einer Auswahl von 200: Programmseite ≤ 1 ms je Bild.
- 2000 Elemente, Zoom-Schritt mit Neuaufbau: ≤ 5 ms (**Vorschlag (Claude)**).
- `upsert` von 2000 Elementen als Bytes inkl. Prüfen und Zwischenspeicher: ≤ 5 ms (**Vorschlag (Claude)**).

## Nicht-Ziele

`job` (langes Rechnen), `model-write`, SDK-Veröffentlichung, Entwicklermodus, Test-Host, Kontextmenü und Tooltips auf der Fläche, Eigenschaftenfeld, Zwischenablage, Einstellungsseite je Plug-in, Cross-Probing-Hilfen, Installer-Komponente (alles in „Plugin-System Ideen“, spätere Etappen). Kein neues Dateiformat. Kein Umzug der Elektronik (Vorhaben 2). Keine Änderung an `feature/platinen`.

## Rahmen

Kommentare deutsch, Texte über `tr!`/`msg!` in de und en; Tasten belegbar (Werkzeuge der Plug-ins sind Befehle wie in Etappe 2); neue Dialoge mit `dock_key`; Windows und Ubuntu lokal voll prüfen (fmt je Crate, clippy `-D warnings`, alle Tests, deny, Messtests im Release), kein CI; Handtest nur nach Dennis' Go per Doppelklick; Merge nur auf „bitte mergen“, kein Push.

## Dem Builder überlassen

Genaue WIT-Namen und Typen, das Bytes-Format im Einzelnen, Modulaufteilung von `CanvasView`, Rastergröße, wie die beiden WIT-Welten im Host verbunden werden, Teststruktur, Reihenfolge der Tasks.
