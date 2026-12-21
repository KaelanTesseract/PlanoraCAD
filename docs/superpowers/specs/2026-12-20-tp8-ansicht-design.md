# TP 8 Etappe 2: Ansicht wie Fusion – Entwurf

Stand: 2026-12-20 · Zweig `feature/tp8-ansicht` (von master e673cdcb) · Worktree
`D:\Testumgebung\PlanoraCAD-tp8`

## 1. Absicht

Die 3D-Ansicht von PlanoraCAD soll sich bedienen und einstellen lassen wie in Autodesk Fusion.
Das umfasst:
- Kameraart
- Darstellungsstil
- alle Navigationswerkzeuge der Navigationsleiste
- das Kontextmenü des Ansichtswürfels
- benannte Ansichten
- bis zu vier Ansichtsfenster

Damit schließt TP 8 („3D-Auswahl und Bedienung“, Gegenüberstellung Fusion Zeile 330) die Zeilen
273–278 in Abschnitt 14 der Gegenüberstellung, soweit sie die Ansicht betreffen. Etappe 1
(Auswahl) ist seit 2026-12-20 auf master.

Umfang mit Dennis entschieden am 2026-12-20: Variante **C**. Das ist die Spec-Liste der Etappe 2
plus das, was in Fusion dazugehört (Navigationsleiste, Würfelmenü, eingeschränkter Orbit, Blick
auf), plus bis zu 4 Ansichtsfenster.

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- **Kameraarten:** parallel (orthografisch), perspektivisch und „perspektivisch mit
  orthogonalen Flächen“. Sie gelten je Ansichtsfenster.
- **Darstellungsstile:** sechs, wie in Fusion, ebenfalls je Ansichtsfenster.
- **Navigationsleiste** unten in der Ansicht mit:
  - Orbit (frei und eingeschränkt)
  - Blick auf
  - Schwenken, Zoom, Fenster-Zoom
  - Einpassen
  - Anzeigeeinstellungen (Darstellungsstil, Kamera)
  - Ansichtsfenster
- **Um Punkt drehen:** Ein Drehpunkt lässt sich auf das Modell setzen.
- **Würfelmenü:**
  - Rechtsklick auf den Würfel öffnet es.
  - Es enthält: Start, die drei Kameraarten, „Aktuelle Ansicht als Start festlegen“ (Einpassen
    oder fester Abstand), „Start zurücksetzen“, „Aktuelle Ansicht als Vorne/Oben festlegen“,
    „Vorne zurücksetzen“.
- **Benannte Ansichten:**
  - Ordner im Browser mit Oben, Vorne, Rechts und Start.
  - Eigene Ansichten lassen sich anlegen, anwenden, umbenennen und löschen.
  - Sie werden im Dokument gespeichert.
- **Mehrere Ansichtsfenster:**
  - Umschalten zwischen 1 und 4 Fenstern.
  - Ein aktives Fenster.
  - „Ansichten synchronisieren“ und „Ansichten zurücksetzen“.
- **Tasten:** Alle neuen Befehle sind in den Einstellungen belegbar. Die Vorgaben sind die von
  Fusion, soweit bekannt (§5.10).

**Nicht-Ziele (Etappe 2)**
- Visuelle Effekte: Umgebung, Schatten, Spiegelung, Umgebungsverdeckung und Grundebenenversatz.
  Das ist eine eigene Zeile der Gegenüberstellung.
- Raster und Fang im Raum, schrittweises Verschieben.
- Objektsichtbarkeit je Art: Die Augen im Baum bleiben, wie sie sind.
- Die Navigations-Vorgaben anderer Programme („Pan, Zoom, Orbit shortcuts“ wie Inventor oder
  SolidWorks). Die Maustasten bleiben über die vorhandene Tastenbelegung einstellbar.
- Vollbild.
- Kameraanimation (weicher Übergang). Wechsel springen, wie heute.
- Ansichtsfenster in Zeichnungen und auf Plug-in-Flächen.

**Anti-Ziele**
- **Kamera und Rückgängig:** Eine Kamerabewegung erzeugt keinen Rückgängig-Schritt und markiert
  das Dokument nicht als geändert. Wie in Fusion sind nur benannte Ansichten, Start und
  Vorne/Oben Teil des Dokuments.
- **Dateiformat:** Alte Dateien bleiben bytegleich. Die neue Formatnummer wird nur geschrieben,
  wenn das Dokument eigene benannte Ansichten oder ein geändertes Start/Vorne/Oben enthält.
- **Geschwindigkeit:** Eine Ansicht mit 4 Fenstern darf höchstens 4,5-mal so lange je Bild
  brauchen wie ein Fenster (harte Grenze im Messtest, §6). Ein Fenster darf nicht langsamer werden als heute.
- **Keine Doppelpflege:** Code, der die Kamera nutzt, liest immer die Kamera des Fensters, für
  das er gerade rechnet. Eine stillschweigend „globale“ Kamera darf es nicht mehr geben.

## 3. Ansätze (mit Dennis entschieden am 2026-12-20)

**Mehrere Ansichtsfenster**
- **Weg 1, Fensterliste (gewählt):** Jeder Tab hat eine Liste von 1 bis 4 `ViewPane`. Jedes hat
  Kamera, Kameraart, Darstellungsstil und Rechteck. Auswahl, Hover-Ziel, Dialoge und Dokument
  bleiben gemeinsam. Eingaben gehen an das Fenster unter dem Zeiger, gezeichnet wird je Fenster.
  Der heutige Zugriff `state.camera` wird schrittweise auf „Kamera des aktiven Fensters“
  umgestellt.
  Kosten: Jede Stelle, die heute still von einer Kamera ausgeht, muss angefasst werden, auch
  Zwischenspeicher und Vorschauen.
- **Weg 2, Kamera tauschen (verworfen):** Die anderen Kameras werden zum Zeichnen kurz in
  `state.camera` getauscht. Das gibt weniger Änderungen. Was während des Tauschs nach der Kamera
  rechnet und zwischenspeichert (Fensterauswahl, Fang, Rasterprobe, Vorschau-Budget), kann aber
  im falschen Fenster landen. Solche Fehler zeigen sich erst im Handtest.

**Verdeckte Kanten und Drahtgitter:** Es gibt einen sinnvollen Weg. Die Körperkanten bleiben
GPU-Linien (`planora-lines`, `fs_line`); die GPU zeichnet sie in einem zweiten Durchgang mit
umgekehrter Tiefenprüfung und einem Strichmuster im Linien-Shader. Verworfen: die Körperkanten
auf den CPU-Strichweg (`stroke.rs`, kann schon stricheln) zu legen – das kostet je Bild und je
Fenster CPU-Zeit bei großen Modellen. Ebenso verworfen: eine Verdeckung auf der CPU wie bei den
Zeichnungen (`planora-drawing`).

**Parallelprojektion:** Es gibt einen sinnvollen Weg. `OrbitCamera` bekommt eine
Projektionsart. Alle Stellen, die heute die Pixelgröße aus `fov_y` ableiten, fragen künftig die
Kamera (`world_per_pixel(depth)`):
- `state.rs` ~3990
- `window_select.rs` ~473
- `pick.rs` 255 und 531

Dazu kommen die Stellen, die den Augpunkt als Strahlursprung oder Blickrichtung nutzen. Bei
Parallelprojektion gilt dort der Strahl je Pixel (`ray`) bzw. die feste Blickrichtung
(`view_dir()`), nicht „vom Auge zum Punkt“:
- `window_select.rs` ~397 (Verdeckungsstrahlen)
- `viewport.rs` ~772 (Profil-Hover)
- `state.rs` ~4641 (`active_slice`, Kameraseite)
- `viewcube.rs` ~442
- `analysis.rs` ~384
- Glanzlicht in `common.wgsl` ~58
- Tiefenversatz der Striche (`STROKE_DEPTH_BIAS`, `biased_depth` in `stroke.rs`): Er setzt
  perspektivische Tiefe voraus und braucht bei Parallelprojektion (lineare Tiefe) eine zweite
  Formel.

Der Bau sucht weitere solche Stellen mit `graphify query` und `grep eye()`; die Liste oben ist der
bekannte Stand, nicht abschließend.

## 4. Fusion-Verhalten

Quellen sind die Fusion-Hilfe (Navigation bar reference, ViewCube reference) und Tutorials.
Was hier nicht belegt ist, steht in §8 als Abgleichpunkt.

- **Navigationsleiste** (unten, mittig): Orbit mit Untermenü „Orbit frei“/„Orbit eingeschränkt“,
  Blick auf, Schwenken, Zoom mit Untermenü „Zoom“/„Fenster-Zoom“, Einpassen,
  Anzeigeeinstellungen, Raster und Fang, Ansichtsfenster.
- **Anzeigeeinstellungen:** Darstellungsstil, Visuelle Effekte, Objektsichtbarkeit, Kamera
  (Orthografisch, Perspektivisch, Perspektivisch mit orthogonalen Flächen), Grundebenenversatz,
  Umgebung, Vollbild. Mit mehreren Fenstern gelten Darstellungsstil und Kamera nur für das aktive
  Fenster.
- **Darstellungsstile:**
  - Schattiert
  - Schattiert mit verdeckten Kanten
  - Schattiert mit nur sichtbaren Kanten
  - Drahtgitter
  - Drahtgitter mit verdeckten Kanten
  - Drahtgitter mit nur sichtbaren Kanten
- **Ansichtsfenster:**
  - Einzelansicht / Mehrere Ansichten (bis 4).
  - „Ansichten synchronisieren“ wendet Navigation und Sichtbarkeit auf alle Fenster an.
  - „Ansichten zurücksetzen“ stellt alle Fenster auf Anfang.
- **Benannte Ansichten:** Ab Werk gibt es Oben, Vorne, Rechts und Start. Eigene speichern die
  aktuelle Kamera.
- **Würfel:** Das Kontextmenü enthält Start, die Kameraarten, Start festlegen (Einpassen/fester
  Abstand), Start zurücksetzen, Vorne/Oben festlegen und Vorne zurücksetzen.
- **Maus:**
  - Mitte schwenkt.
  - Umschalt+Mitte dreht.
  - Das Rad zoomt.
  - Doppelklick mit der Mitte passt ein.
  Mitte, Umschalt+Mitte und Rad sind seit Etappe 1 so. Den Doppelklick mit der Mitte gibt es
  noch nicht: Er kommt in Etappe 2 (§5.10), samt neuer Bindungsart „Doppelklick“ in der
  Tastenbelegung, damit er wie jede Taste belegbar ist.

## 5. Entwurf

### 5.1 Kameramodell (`planora-render/camera.rs`)

- **Ausrichtung:** `OrbitCamera` bekommt eine volle Ausrichtung: Ziel, Abstand und Ausrichtung
  als Quaternion samt „oben“. So sind freier Orbit (auch über den Pol), Blick auf mit beliebiger
  Drehung und „Vorne festlegen“ möglich.
  - Mit `yaw`/`pitch` setzt und liest der eingeschränkte Orbit die Ausrichtung weiter, bei Z oben.
  - Ob die Felder bleiben oder zu Methoden werden, entscheidet der Bau (§7).
  - Rund 64 Testdateien setzen `yaw`/`pitch`, etwa 80 Stellen bauen `OrbitCamera { … }` als
    Literal. Sie sollen ohne inhaltliche Änderung weiterlaufen; eine mechanische Umstellung ist
    erlaubt (z. B. ein Konstruktor `OrbitCamera::from_yaw_pitch`).
  - Ausnahme: Heute erreicht „Oben“ den Pol nicht genau (`MAX_PITCH = π/2 − 0.01`). Mit voller
    Ausrichtung ist Oben exakt. Tests, die genau diesen Abstand zum Pol prüfen, dürfen ihre
    Erwartung entsprechend ändern; jede solche Änderung steht im Bericht des Tasks.
- **Projektion:** `Projection { Perspective, Orthographic }` ist die tatsächlich verwendete
  Projektion. Die parallele Bildhöhe leitet sich aus `distance` und `fov_y` ab:
  `h = 2·distance·tan(fov_y/2)`. Ein Wechsel der Kameraart ändert den Maßstab am Ziel also nicht.
- **Zoom bei Parallelprojektion:** Er ändert `distance` wie heute. Die Bildhöhe folgt daraus. Der
  Augpunkt wird für die Tiefenauflösung weit genug zurückgelegt, die Nah- und Fernebene passt der
  Bau an.
- **`ray(ndc)`:** Bei Parallelprojektion liegen die Ursprünge auf der Bildebene, alle Richtungen
  sind gleich.
- **`world_per_pixel(depth, viewport_h)`:** Diese neue Methode ersetzt die vier verstreuten
  Formeln mit `fov_y`.
- **`set_visible`, `ndc_offset`, `frame_bounds`, `frame_points`:** Sie gelten für beide
  Projektionen. Das Einpassen bei Parallelprojektion rechnet über die Bildhöhe.

### 5.2 Kameraarten (je Fenster)

`CameraMode { Orthographic, Perspective, PerspectiveOrthoFaces }` liegt in `ViewPane`.
Bei `PerspectiveOrthoFaces` gilt:
- Die Kamera ist parallel, solange die Blickrichtung genau eine Würfelfläche trifft (die sechs
  Normalansichten, auch über Blick auf, benannte Ansicht oder Würfelklick).
- Jede andere Ausrichtung ist perspektivisch.
- Der Wechsel geschieht, sobald die Ausrichtung die Fläche verlässt oder erreicht.
- Für die Prüfung „trifft genau“ gilt dieselbe Toleranz wie bei `current_region` für die
  Würfelhervorhebung.

Vorgabe für neue Fenster: perspektivisch, wie heute. Die Fusion-Vorgabe wird im Abgleich (§8)
bestätigt und ist dann eine Konstante.

### 5.3 Navigationsleiste

- **Lage:** Eine Leiste, unten mittig im freien Rechteck (der Teil der Ansicht, den schwebende
  Felder frei lassen), auch bei mehreren Fenstern, wie in Fusion. Sie schwebt über der Ansicht
  und verschiebt das freie Rechteck nicht.
- **Knöpfe**, in Fusion-Reihenfolge, mit Untermenüs als Ausklapper:
  - Orbit (frei/eingeschränkt)
  - Blick auf
  - Schwenken
  - Zoom (Zoom/Fenster-Zoom)
  - Einpassen
  - Anzeigeeinstellungen ▸ Darstellungsstil ▸ (6), Kamera ▸ (3)
  - Ansichtsfenster ▸ Einzelansicht / Mehrere Ansichten / Ansichten synchronisieren (Haken) /
    Ansichten zurücksetzen
- **Symbole:** Eigene Symbole in `icons.rs` im Graphit-Stil. Kein Autodesk-Material.
- **Bei offener Skizze:** Die Leiste bleibt sichtbar. In Fusion ist sie immer da.

### 5.4 Navigationswerkzeuge

- **Werkzeuge:** Orbit, Schwenken, Zoom, Fenster-Zoom und Blick auf sind **Werkzeuge**. Solange
  eines aktiv ist, tut die linke Maustaste das. Esc oder Rechtsklick beendet es. Ein Befehl mit
  Dialog bleibt dabei offen: Navigation unterbricht keinen Befehl. Das Werkzeug gilt im Fenster,
  in dem man zieht.
- **Orbit frei:** Er dreht als Trackball um den Drehpunkt. „Oben“ darf kippen. Umschalt+Mitte
  folgt der zuletzt im Orbit-Ausklapper gewählten Art. Die Vorgabe „frei“ wird im Abgleich (§8)
  bestätigt.
- **Orbit eingeschränkt:** Er dreht um die Welt-Z-Achse und die waagerechte Bildachse, „oben“
  bleibt Z. Das entspricht dem heutigen Verhalten.
- **Um Punkt drehen:**
  - Bei aktivem Orbit-Werkzeug setzt ein Klick (ohne Ziehen) auf Geometrie den Drehpunkt. Das
    gilt für Körper, Skizzen und Ebenen, getroffen wie beim Klickwählen.
  - Ein Klick ins Leere setzt ihn zurück auf die Bildmitte, also auf das Ziel.
  - Der Drehpunkt erscheint als kleine Markierung.
  - Er gilt auch für Umschalt+Mitte, bis er zurückgesetzt wird oder das Fenster eine
    Standardansicht anspringt.
  - Drehen um den Punkt verschiebt das Ziel so, dass der Punkt am Bildschirm stehen bleibt.
- **Schwenken und Zoom als Werkzeug:** wie Mitte bzw. Rad, nur mit links gezogen (Zoom: nach
  oben ziehen = näher).
- **Fenster-Zoom:**
  - Ein Rechteck aufziehen. Danach füllt dieser Ausschnitt das Fenster.
  - Das Seitenverhältnis bleibt, und der größere Anteil bestimmt.
  - Das Werkzeug bleibt aktiv bis Esc, wie in Fusion. Das wird im Abgleich bestätigt.
  - Bei Perspektive zoomt es auf die Tiefe des Ziels.
  - Fusion hat das Rad-Zoomen um den Zeiger. Ob das schon so ist, prüft der Bau. Falls nicht,
    steht es in §8.
- **Einpassen:** Taste F6 (§5.10), Doppelklick Mitte und Leistenknopf. Das bestehende
  `frame_all` gilt für das aktive Fenster.
- **Blick auf:**
  - Eine ebene Fläche, Konstruktionsebene oder Skizze wählen. Die Kamera blickt senkrecht darauf.
  - „Oben“ ist die nächstliegende Bildachse, so wenig Drehung wie möglich.
  - Danach wird auf die Auswahl eingepasst.
  - Ist eine passende Auswahl schon da, wirkt der Befehl sofort.
  - Das bestehende `SketchLookAt` bleibt der Skizzenbefehl und nutzt dieselbe Rechnung.

### 5.5 Würfelmenü

Rechtsklick auf den Würfel des Fensters öffnet es. Das Fenster wird dabei aktiv.

| Eintrag | Wirkung |
|---|---|
| Start | Startansicht des Dokuments anspringen und einpassen bzw. den festen Abstand nehmen |
| Orthografisch / Perspektivisch / Perspektivisch mit orthogonalen Flächen | Kameraart dieses Fensters (Optionsgruppe) |
| Aktuelle Ansicht als Start festlegen ▸ Einpassen / Fester Abstand | Startansicht des Dokuments setzen (Rückgängig-Schritt) |
| Start zurücksetzen | Werkseinstellung: Iso, Einpassen (Rückgängig-Schritt) |
| Aktuelle Ansicht als Vorne festlegen / als Oben festlegen | Orientierung des Würfels im Dokument ändern: Die Würfelflächen, die sechs Standardansichten und die benannten Ansichten Oben/Vorne/Rechts folgen (Rückgängig-Schritt). Die Welt-Achsen und das Modell ändern sich nicht. |
| Vorne zurücksetzen | Würfel wieder an den Welt-Achsen (Rückgängig-Schritt) |

Bei „Vorne festlegen“ wird die Blickrichtung auf die nächste Weltachse gerundet. So bleibt der
Würfel achsparallel. Das ist meine Wahl und wird im Abgleich geprüft.

### 5.6 Darstellungsstile (je Fenster)

`VisualStyle` hat sechs Werte. Vorgabe ist „Schattiert mit nur sichtbaren Kanten“, wie heute;
das wird im Abgleich bestätigt.

| Stil | Flächen | Sichtbare Kanten | Verdeckte Kanten |
|---|---|---|---|
| Schattiert | ja | nein | nein |
| Schattiert mit verdeckten Kanten | ja | ja | gestrichelt, gedämpft |
| Schattiert mit nur sichtbaren Kanten | ja | ja | nein |
| Drahtgitter | nein | ja | ja, durchgezogen, wie sichtbare |
| Drahtgitter mit verdeckten Kanten | nein, verdecken aber (Tiefe) | ja | gestrichelt, gedämpft |
| Drahtgitter mit nur sichtbaren Kanten | nein, verdecken aber (Tiefe) | ja | nein |

- **Glatte Kanten:** Tangential stetige Kanten werden wie heute gezeichnet oder weggelassen. Am
  bisherigen Kantenfilter ändert sich nichts.
- **Unberührt:** Skizzen, Ebenen, Achsen, Raster, Profile, Messanzeigen und Analysen bleiben, wie
  sie sind.
- **Analysen und Drahtgitter:** Zebra, Krümmung und die anderen Analysen färben Flächen. Im
  Drahtgitter gibt es keine Flächen, also bleibt die Analyse unsichtbar. Der Analysedialog zeigt
  dann einen Hinweis. Das ist meine Wahl, Fusion wird geprüft.
- **Hervorhebung:** Hover und Auswahl einer Fläche im Drahtgitter heben ihre Kanten hervor.
  Gewählt wird weiter über die Tiefe der unsichtbaren Flächen. Ein Klick in eine Fläche trifft
  sie also weiter.
- **GPU:**
  - Der Kantendurchgang bekommt eine Variante mit `depth_compare: Greater` und Strichmuster im
    Stroke-Shader (Parameter: Strichlänge in Pixeln, Dämpfung).
  - Die Flächen werden in den Drahtgitterstilen nur in den Tiefenpuffer geschrieben: Farbmaske
    aus. Bei „Drahtgitter“ entfällt die Tiefenprüfung der Kanten.

### 5.7 Benannte Ansichten und Start (Dokument)

- **Im `Snapshot`:** neues Feld `views: NamedViews`. Es gehört damit automatisch zu Datei und
  Rückgängig. Es enthält:
  - `home: Option<HomeView>`: Kamera und `fit: bool`; `None` heißt Werkseinstellung.
  - `front_frame: Option<Frame>`: die Würfelorientierung aus §5.5; `None` heißt Weltachsen.
  - `user: Vec<NamedView>` mit Name und Kamera (Ziel, Abstand, Ausrichtung, Kameraart). Die
    Kameraart gehört dazu: Eine benannte Ansicht stellt sie im aktiven Fenster wieder her.
- **Browser-Ordner „Benannte Ansichten“:**
  - Er steht vor „Ursprung“, wie in Fusion vor „Origin“.
  - Er enthält Oben, Vorne, Rechts und Start (fest, nicht löschbar) und die eigenen Ansichten.
- **Kontextmenü des Ordners:** „Neue benannte Ansicht“ speichert die Kamera des aktiven Fensters
  als „Benannte Ansicht1“ usw. Es nimmt die kleinste freie Zahl, wie bei den Auswahlsätzen.
- **Kontextmenü einer Ansicht:**
  - „Anwenden“ (auch Doppelklick).
  - Bei eigenen Ansichten zusätzlich „Umbenennen“ und „Löschen“.
  - Bei Start: „Aktuelle Ansicht als Start festlegen“.
- **Schreibschutz:** Bei schreibgeschützter Version sind die ändernden Einträge gesperrt.
- **Namensprüfung:** wie bei den Auswahlsätzen. Leer, doppelt oder zu lang wird abgelehnt.
  `create` und `rename` liefern `Result`, `check()` prüft Namen beim Lesen.
- **Dateiformat:** Die nächste freie Nummer nach master und TP 7 (TP 7 belegt auf seinem Zweig
  38, also 39). Wer zuerst gemergt wird, behält seine Nummer, der andere rückt beim Merge nach.
  - Geschrieben wird sie nur, wenn `views` von der Vorgabe abweicht (`needs_format_40`; beim Bau 39, nach dem Merge von TP 7 Etappe 2 nachgerückt).
  - Ältere Programme lehnen solche Dateien mit der bekannten Formatmeldung ab.
- **Thumbnail und Projektvorschau:** Sie nutzen die Startansicht des Dokuments, wenn eine gesetzt
  ist.

### 5.8 Mehrere Ansichtsfenster

- **`ViewPane`** (`planora-app`, neue Datei `view_panes.rs`) hat diese Felder:
  - `camera: OrbitCamera`
  - `mode: CameraMode`
  - `style: VisualStyle`
  - `pivot: Option<DVec3>`
  - `rect` (pro Bild gesetzt)
- **`ViewPanes`** im `AppState` (je Tab) enthält:
  - `panes: Vec<ViewPane>` (1 oder 4)
  - `active: usize`
  - `synchronized: bool`
- **Fensterkamera:**
  - `state.camera` wird zu `state.camera()` / `state.camera_mut()`. Das ist die Kamera des
    aktiven Fensters.
  - Funktionen, die für ein bestimmtes Fenster rechnen (Zeichnen, Würfel, Rasterprobe,
    Strichzerlegung), bekommen die Kamera als Parameter.
  - Die Umstellung läuft in einem eigenen ersten Schritt, ohne Verhaltensänderung, mit allen
    Tests grün (§9).
- **Aufteilung:** 2×2, gleich groß, über die ganze Ansichtsfläche (wie in Fusion, wo Browser und
  Zeitleiste über der Zeichenfläche schweben), mit 1 px Trennlinie in Theme-Farbe. Jedes Fenster
  nimmt für Mitte und Einpassen seine Schnittmenge mit dem freien Rechteck (`set_visible` je
  Fenster); ein links angedockter Browser verschiebt also nur die linken Fenster. Würfel und
  Home-Knopf sitzen rechts oben in dieser Schnittmenge. Ziehbare Trenner gibt es
  in Etappe 2 nicht; das wird im Abgleich geprüft.
- **Start der vier Fenster:**
  - links oben: Oben, orthografisch
  - rechts oben: Vorne, orthografisch
  - links unten: Rechts, orthografisch
  - rechts unten: die Kamera der Einzelansicht, ihre Kameraart
  Alle mit dem Stil der Einzelansicht. Zurück zur Einzelansicht bleibt das aktive Fenster.
  Diese Belegung ist meine Wahl; die Fusion-Belegung wird im Abgleich bestätigt.
- **Aktiv:**
  - Jeder Druck einer Maustaste in einem Fenster macht es aktiv: Klick, Ziehen, Mitte, Rad.
  - Das aktive Fenster hat einen 2 px Rahmen in Akzentfarbe, aber nur bei 4 Fenstern.
- **Je Fenster:**
  - Ansichtswürfel, Home-Knopf und Name (wie heute, im Fensterrechteck).
  - Hover: Das Fenster unter dem Zeiger rechnet den Treffer.
  - Fenster-, Freihand- und Malauswahl bleiben in dem Fenster, in dem sie begonnen haben.
  - Die Vorschau zeichnet in allen Fenstern.
- **Gemeinsam:**
  - Auswahl, Hervorhebung, Dialoge, Griffe und Vorschauen.
  - Griffe und Inline-Felder (Skizze, Extrusion) zeichnen und greifen nur im aktiven Fenster.
    Das ist meine Wahl.
  - Das Messoverlay zeichnet in allen Fenstern.
- **Synchronisieren:** Bei „Ansichten synchronisieren“ wirken Schwenken und Zoom auf alle
  Fenster. Das gemeinsame Ziel verschiebt sich um denselben Weltvektor, der Maßstab ändert sich
  um denselben Faktor. Drehen bleibt je Fenster. Fusion wird im Abgleich geprüft.
- **Zurücksetzen:** „Ansichten zurücksetzen“ stellt die vier Fenster auf die Startbelegung und
  passt ein.
- **Skizzen:**
  - Beim Öffnen einer Skizze wirkt die heutige Einpassung, samt gemerkter Kamera und Rücksprung,
    im aktiven Fenster.
  - Die anderen Fenster bleiben, zeigen die Skizze aber mit an.
  - „Slice“ gilt je Fenster für dessen Kameraseite.
- **Nicht gespeichert:** Die Fensteranordnung ist Sitzungszustand je Tab, wie heute die Kamera,
  und kommt nicht in die Datei.
- **Zeichnen:**
  - Ein Render-Callback je Fenster mit eigenem Uniform-Satz.
  - Stroke-Zerlegung und `finished_cache` je Fenster, wo sie von der Kamera abhängen.
  - Die Messtests (§6) belegen das Budget.

### 5.9 Menü „Ansicht“

Neue Einträge:
- Kamera ▸ (3)
- Darstellungsstil ▸ (6)
- Ansichtsfenster ▸ (wie in der Leiste)
- Fenster-Zoom
- Blick auf
- Start

Die vorhandenen Einträge (Blickrichtungen, Iso, Einpassen, Design, Tastenkürzel) bleiben.
Alles wirkt auf das aktive Fenster.

### 5.10 Tasten (alle belegbar)

| Aktion | Vorgabe |
|---|---|
| Einpassen (3D) | F6 (wie die Plug-in-Fläche; Bereich Modell) und Doppelklick Mitte (neue Bindungsart „Doppelklick“ in `keymap`, mit Einstellungsfeld und Speicherung) |
| Start | keine |
| Orbit frei, Orbit eingeschränkt, Schwenken, Zoom, Fenster-Zoom, Blick auf | keine |
| Kameraart × 3, Darstellungsstil × 6 | keine |
| Einzelansicht/Mehrere Ansichten umschalten, Synchronisieren, Zurücksetzen | keine |

Fusion hat für Ansichtsbefehle außer den Mausgesten kaum Vorgabetasten. Bestätigt sind Mitte,
Umschalt+Mitte, Rad und Doppelklick Mitte. Weitere Fusion-Kürzel, die der Abgleich findet,
werden übernommen.

### 5.11 Rückgängig und Datei

- **Rückgängig-Schritte:** Benannte Ansicht anlegen, umbenennen, löschen, Start festlegen bzw.
  zurücksetzen, Vorne/Oben festlegen bzw. zurücksetzen. Jeder dieser Befehle ist genau ein
  Rückgängig-Schritt.
- **Kein Rückgängig-Schritt, keine Dokumentänderung:** alles andere, also Kamera, Stil,
  Kameraart, Fenster und Drehpunkt.

## 6. Prüfung

- **Einheitentests Kamera:**
  - Parallel und perspektivisch: `ray`, `project`, `world_per_pixel`, `frame_bounds`.
  - Gleicher Maßstab beim Wechsel der Kameraart.
  - Freier Orbit über den Pol.
  - „Um Punkt drehen“ hält den Punkt am Bildschirm fest.
  - Fenster-Zoom-Rechteck.
  - Blick auf mit minimaler Drehung.
  - Perspektivisch mit orthogonalen Flächen: Umschalten genau an Würfelflächen.
- **Auswahl bei Parallelprojektion:** Klick, Fenster und Malen über `pick.rs` und
  `window_select.rs`, mit den Tests aus Etappe 1 in parallel wiederholt.
- **Darstellungsstile:** Offscreen-Rendertest (wie `thumbnail_render`). Je Stil wird an einem
  Würfel mit verdeckter Kante geprüft, ob die Pixel der verdeckten Kante erscheinen oder nicht.
  Pixelstichproben reichen.
- **Benannte Ansichten:**
  - Rundlauf in die Datei.
  - Format nur bei Abweichung.
  - Alte Datei bytegleich.
  - Rückgängig je Befehl.
  - Namensprüfung.
  - Browser-Einträge, Schreibschutz.
- **Mehrere Fenster:**
  - Eingabe-Routing: Klick in Fenster 3 macht es aktiv und wählt dort.
  - Fensterauswahl bleibt im Startfenster.
  - Synchronisieren.
  - Zurücksetzen.
  - Skizze öffnen im aktiven Fenster.
  - Würfelmenü je Fenster.
- **Messtests im Release:**
  - 4 Fenster mit dem großen Modell aus `window_select_occluded_perf`: Bildzeit höchstens
    4,5 × Einzelfenster.
  - Einzelfenster nicht langsamer als vor der Etappe: Vergleich mit dem bestehenden
    `stroke_timing` und den Messtests.
- **Volle Läufe:** `tools/pruefung.ps1` Windows und `-Linux`, beide grün. Handtest erst nach Go.

## 7. Dem Bau überlassen

- Ob `yaw`/`pitch` Felder bleiben oder zu Methoden werden. Bedingung: Die Tests drücken dasselbe
  aus wie vorher.
- Nah- und Fernebene bei Parallelprojektion.
- Wie der Linien-Shader die Strichlänge in Bildschirm-Pixeln bekommt (z. B. beide Endpunkte als
  Attribut, Abstand entlang der Linie im Fragment-Shader). Die Linien bleiben 1 px breit wie
  heute.
- Strichlänge und Dämpfung der verdeckten Kanten. Ausgangswert: 6 px Strich, 4 px Lücke, 50 %
  Deckkraft.
- Aussehen der Drehpunktmarkierung.
- Symbole der Leiste.
- Aufteilung der Render-Callbacks.
- Ob die Stroke-Zerlegung je Fenster zwischengespeichert wird.
- Genaue Fensterabstände von Leiste und Würfel.

## 8. Im Handtest mit Fusion abzugleichen

Fusion war beim Schreiben nicht offen. Diese Punkte werden in Fusion nachgesehen und, wo nötig,
im Bau oder als Nacharbeit angepasst:
1. Vorgabe-Kameraart und Vorgabe-Darstellungsstil neuer Designs.
2. Folgt Umschalt+Mitte der gewählten Orbitart? Ist „frei“ die Vorgabe?
3. Drehpunkt: Klick im Orbit-Werkzeug? Bleibt er bestehen? Gilt er auch für Umschalt+Mitte?
4. Bleibt Fenster-Zoom nach einem Rechteck aktiv?
5. Belegung der vier Fenster, ziehbare Trenner, was „Synchronisieren“ genau koppelt.
6. „Vorne festlegen“ bei schräger Blickrichtung: Runden oder schräger Würfel?
7. Analysen im Drahtgitter.
8. Weitere Vorgabetasten für Ansichtsbefehle.
9. Namen der Einträge auf Deutsch und Englisch, wie in der deutschen und englischen Fusion.
10. Mausrad: Es zoomt um das Ziel (Bildmitte), Fusion zoomt um den Zeiger (aus dem Bau, Task 13).
    Die weiteren Funde und eigenen Wahlen aus dem Bau stehen mit Gründen in
    `docs/superpowers/offene-punkte.md`, Abschnitt „TP 8 Etappe 2“.

### 8.1 Ergebnis (2026-12-21)

Handtest und Fusion-Vergleich sind gelaufen, Dennis hat „Alles beheben“ entschieden. Diese Punkte
ersetzen die älteren Angaben in §5:
- **§5.2 Kameraart:** Neue Dokumente beginnen orthogonal.
- **§5.6 Drahtkörper** (früher „Drahtgitter“): Die Flächen verdecken in allen drei Stilen nichts
  außer Kanten. Kanten sind im dunklen Design hell. Umrisse gekrümmter Flächen kommen dazu.
- **§5.8 Fenster:** links oben Oben, rechts oben die einzelne Ansicht (bleibt aktiv), links unten
  Vorne, rechts unten Rechts; die Standardansichten im selben Maßstab. Würfel, Home-Knopf und
  Navigationsleiste nur im aktiven Fenster. „Synchronisieren“ ist ab Werk an und koppelt nur die drei
  Standardansichten.
- **§5.10 Tasten:** Umschalt+1 wechselt zwischen einer und mehreren Ansichten.
- **Mausrad:** Es zoomt auf den Zeiger, nach vorn heraus; „Zoomrichtung umkehren“ in den
  Einstellungen. Strg+Rad behält seine Richtung (Spreizen auf dem Touchpad).
- **Namen:** deutsch wie in Fusion (Anpassen, Ausrichten nach, Ausgangsansicht, Drahtkörper …).

Punkte 2, 3, 4, 6, 7 und die Trenner aus Punkt 5 sind weiter offen (`offene-punkte.md`).

## 9. Reihenfolge (Grundlage für den Plan)

1. **Fensterkamera ohne Verhaltensänderung:** `ViewPanes` mit einem Fenster, `state.camera()`,
   Kamera als Parameter in Zeichnen, Würfel und Auswahl. Groß, aber mechanisch: rund 680
   `.camera`-Zugriffe in gut 100 Testdateien; im Plan in Teilschritte je Crate/Bereich
   aufteilen, jeder mit grünen Tests.
2. **Kameramodell:** Quaternion, Projektion, `world_per_pixel`, Kameraarten, Würfelmenü
   (Kameraart, Start im Sitzungszustand).
3. **Darstellungsstile:** GPU-Durchgänge, Auswahl im Drahtgitter.
4. **Navigationsleiste und Werkzeuge:** Orbit frei/eingeschränkt, Drehpunkt, Schwenken/Zoom als
   Werkzeug, Fenster-Zoom, Einpassen F6, Blick auf, Menü „Ansicht“, Tasten.
5. **Benannte Ansichten, Start, Vorne/Oben im Dokument:** Format, Browser, Rückgängig.
6. **Mehrere Ansichtsfenster:** Aufteilung, Routing, Synchronisieren, Zurücksetzen, Messtests.
7. **Doku:** `funktionen.md`, `offene-punkte.md` (Abschnitt TP 8 Etappe 2), Gegenüberstellung,
   en/de-Texte.
