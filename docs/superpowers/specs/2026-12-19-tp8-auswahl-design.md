# TP 8 Etappe 1: 3D-Auswahl wie Fusion – Entwurf

Stand: 2026-12-19 · Zweig `feature/tp8-auswahl` · Worktree `D:\Testumgebung\PlanoraCAD-tp8`

## 1. Absicht

PlanoraCAD soll sich im Modell wählen lassen wie Autodesk Fusion: mehrere Flächen, Kanten,
Körper und Skizzenelemente zugleich, mit Fenster, Freihand oder Malen, gesteuert über
Auswahlfilter und Auswahlpriorität, und wiederholbar über Auswahlsätze. Das ist zugleich das
Fundament für TP 9 (Verschieben/Kopieren, Ausrichten, Skalieren), das mit einer echten
Mehrfachauswahl arbeiten muss.

TP 8 („3D-Auswahl und Bedienung“, Gegenüberstellung Fusion Zeile 330) ist für einen Durchgang
zu groß und wird geteilt:

| Etappe | Inhalt |
|---|---|
| **1 (dieser Entwurf)** | Mehrfachauswahl, Fenster/Freihand/Malen, Auswahlfilter, Auswahlpriorität, Durch alles wählen, Auswahlsätze |
| 2 | Kamera parallel/perspektivisch/perspektivisch mit ortho. Flächen, 6 Darstellungsstile, Fenster-Zoom, Einpassen (F6), Um Punkt drehen, benannte Ansichten |
| → TP 9 | Kopieren/Ausschneiden/Einfügen von Körpern: Einfügen öffnet in Fusion „Verschieben/Kopieren“ und gehört deshalb zu TP 9 |

## 2. Ziele, Nicht-Ziele, Anti-Ziele

**Ziele**
- Eine Auswahl im Modell kann beliebig viele Elemente aller wählbaren Arten enthalten.
- Klick, Strg-Klick, Umschalt-Klick, Fenster, Freihand und Malen verhalten sich wie in Fusion.
- Auswahlfilter, Auswahlpriorität und „Durch alles wählen“ wie in Fusion, soweit PlanoraCAD die
  Objektarten kennt.
- Auswahlsätze werden im Dokument gespeichert und treffen nach einer Neuberechnung dieselbe
  Geometrie wieder.
- Alle neuen Befehle sind in den Einstellungen belegbar; 1/2/3 wie Fusion.

**Nicht-Ziele (Etappe 1)**
- Nach Name, nach Begrenzung, nach Größe, Umkehren, Start und Grenze (Fusion-Auswahlmenü,
  nicht im TP-8-Umfang; Eintrag in `offene-punkte.md`).
- „Klicken und Halten“ für verdeckte Objekte (Fusion-Dialog „Tiefe/Übergeordnet“).
- Fenster/Freihand/Malen in der offenen Skizze: Die Skizze behält ihre eigene Rahmenauswahl.
- Komponenten-Priorität und -Filter (gibt es erst mit TP 17).
- Alles aus Etappe 2 und Kopieren/Einfügen (TP 9).
- Entf auf gemischten Auswahlen neu regeln (bleibt wie heute, siehe §5.7).

**Anti-Ziele (wäre ein Fehlschlag, auch wenn es läuft)**
- Bestehende Dialoge mit eigener Wahl (Verrunden, Messen, Zebra, Schwerpunkt, Ebenen …)
  verhalten sich anders als heute.
- Eine Auswahl, die nach Rückgängig oder Neuberechnung still auf eine *andere* Fläche zeigt.
- Alte Dateien werden nicht mehr bytegleich geschrieben.
- Fensterauswahl ruckelt bei normalen Hobby-Modellen (einige tausend Flächen) spürbar.

## 3. Ansätze (mit Dennis entschieden am 2026-12-19)

**A. Speicherung der Mehrfachauswahl**
- **A1 (gewählt):** `selection: Option<Pick>` und `selected_bodies` werden durch eine einzige
  Auswahlliste ersetzt (`Selection`, geordnet, ohne Doppel). Wer heute „das gewählte Element“
  braucht, nimmt das erste bzw. zuletzt hinzugefügte (`primary()`). Eine Quelle der Wahrheit,
  TP 9 baut direkt darauf. Kostet viele Anpassungen (~170 Stellen mit `.selection`).
- A2 (verworfen): Einzelauswahl behalten, Zusatzliste daneben. Weniger Änderungen, aber zwei
  Listen, die auseinanderlaufen (wie heute `selection` und `selected_bodies`).

**B. Sichtbarkeitsprüfung des Fensters**
- **B1 (gewählt):** auf der CPU. Elemente werden über die Kamera auf den Bildschirm projiziert
  (wie `select_rect3` in der Skizze); ob ein Element sichtbar ist, entscheidet ein Strahl gegen
  den vorhandenen Dreiecks-Suchbaum (`PickBvh`). Testbar ohne GPU, baut auf Vorhandenem auf.
- B2 (verworfen): GPU-Bild mit Objektnummern. Schneller bei riesigen Modellen, aber neue
  Pipeline in `gpu.rs` (3950 Zeilen) und schwer zu testen.

**C. Linksziehen (mit Dennis entschieden):** wie Fusion. Linksziehen im Modell startet das
aktive Auswahlwerkzeug. Die Ansicht dreht man mit Umschalt+Mitte (wie Fusion) und am Würfel.
Wer das alte Verhalten will, belegt „Drehen“ in den Einstellungen wieder auf Linksziehen.

## 4. Fusion-Verhalten (Quelle: Fusion-Hilfe, Seiten SLD-SELECTION*, SLD-SELECTION-FILTERS,
SLD-SELECTION-PRIORITY-FILTERS, SLD-CREATE-SELECTION-SETS, DSN-BROWSER-SELECTION-SETS)

- Werkzeuge im Menü **Auswählen** der Werkzeugleiste; das Symbol zeigt das aktive Werkzeug:
  Fensterauswahl (1, Vorgabe), Freihandauswahl (2), Malauswahl (3).
- Fenster und Freihand: von links nach rechts gezogen → nur vollständig umschlossene Objekte;
  von rechts nach links → auch angeschnittene (Kreuzung).
- Malen: Klicken und über Objekte ziehen; was unter dem Zeiger liegt, kommt dazu.
- Strg: Objekte hinzufügen oder entfernen (umschalten). Umschalt: nur hinzufügen.
- Auswahlpriorität: Körper, Fläche, Kante (Fusion zusätzlich Komponente). Höchstens eine aktiv;
  erneuter Klick hebt sie auf. Aktivieren hakt den passenden Filter an und alle anderen ab;
  Aufheben stellt die vorherigen Filter wieder her.
- Auswahlfilter: Liste zum An-/Abhaken, oben „Durch alles wählen“ und „Alles auswählen“.
  „Durch alles wählen“ erlaubt Fenster und Freihand, verdeckte Objekte zu wählen; aus heißt nur
  Unverdecktes.
- Auswahlsätze: Objekte wählen → Rechtsklick → „Auswahlsatz erstellen“ → Name. Ordner
  „Auswahlsätze“ im Browser. Am Satz: Auswählen, Aktualisieren (ersetzt den Inhalt durch die
  aktuelle Auswahl), Löschen (löscht nur den Satz).

## 5. Entwurf

### 5.1 Auswahlliste (`planora-app`)
- Neuer Typ `Selection` (eigene Datei `selection.rs`): geordnete Liste von `Pick` ohne Doppel,
  mit `primary()`, `contains`, `add`, `toggle`, `remove`, `clear`, `set_single`.
- `Pick` bekommt die Variante `Body(usize)` (Körper als Ganzes) und – wenn nicht schon über
  bestehende Arten abgedeckt – `MeshBody`. Körper werden heute nur über ihre Flächen gewählt;
  `Body` entsteht durch die Priorität „Körper“, das Fenster (§5.3), den Baum und Strg-Klick im
  Baum.
- `Pick` bzw. `Selection` deckt auch Ursprungsebenen, Ursprungsachsen und Leinwände ab; die
  getrennten Zustände `selected_origin`/`select_origin_plane` und `select_canvas` gehen in der
  Auswahl auf (eine Quelle der Wahrheit). Analyse-Glyphen (`select_analysis`) bleiben
  Dialogzustand. *Eigene Entscheidung (Prüferfrage 5).*
- `selection` und `selected_bodies`/`selected_bodies_anchor` gehen in `Selection` auf.
  `selected_body` (aktiver Körper, Baum-Hervorhebung) und `selected_feature` bleiben, werden
  aber aus der Auswahl abgeleitet bzw. mit ihr gesetzt wie heute bei `set_selection`.
- Auswahl, Hover und Kamera bleiben außerhalb von Rückgängig (wie heute). Nach Rückgängig und
  Neuberechnung räumt `forget_deleted`/`refresh` die Liste wie heute auf: Elemente, die es nicht
  mehr gibt, fallen heraus.
- Hervorhebung: `Highlight` nimmt eine Menge gewählter Elemente statt eines einzelnen; gewählte
  Körper werden ganz hervorgehoben (Flächenfarbe `face_selected`).

### 5.2 Klick
- Klick auf ein Element: Auswahl = nur dieses. Klick ins Leere: Auswahl leeren (wie heute),
  wie in Fusion samt aktivem Körper bzw. aus der Auswahl stammender Ebene/Achse (Baumzeile,
  „Eigenschaften“ zeigt „Nichts ausgewählt.“); ebenso ein Ersetzen-Fenster ohne Treffer, wenn
  die Auswahl dadurch leer wird (Handtest 2026-12-19, Befund 3; vor TP 8 blieb der Körper).
- Strg-Klick: umschalten. Umschalt-Klick: hinzufügen (erneuter Umschalt-Klick entfernt nicht).
- Welches Element ein Klick trifft, bestimmt `pick_with` mit dem **Nutzerfilter** (§5.5) statt
  `PickFilter::SELECT`; die Reihenfolge Punkt → Kante → Skizze → Achse → Fläche/Ebene bleibt.
  Mit Priorität „Körper“ wird aus dem Treffer der Körper.
- Dialoge mit eigener Wahl (Verrunden-Kanten, Messen, Zebra, Ebenen, Profile …) behalten ihren
  Klickweg in `viewport.rs`; die Nutzerfilter gelten dort nicht.
- **Linksziehen in solchen Dialogen (Dennis, 2026-12-19: wie Fusion):** Das aktive Werkzeug
  (Fenster/Freihand/Malen) füllt das aktive Auswahlfeld des Dialogs. Statt der Nutzerfilter
  gilt der Filter des Felds (z. B. nur Kanten beim Verrunden, nur Profile beim Extrudieren).
  Ohne Modifikator ersetzt das Ergebnis den Inhalt des Felds, mit Umschalt kommt es dazu, mit
  Strg wird umgeschaltet. Ein Feld, das nur ein Element nimmt, bekommt kein Fenster: Linksziehen
  tut dort nichts (dreht nicht). Welche Dialoge mehrwertige Felder haben, listet der Plan; jeder
  wird über eine gemeinsame Schnittstelle angeschlossen (Feld meldet Filter und nimmt eine Liste
  von Treffern), nicht über je eigenen Code. *Einzelfeld ohne Fenster ist eigene Entscheidung.*
  Ein Fenster ohne Treffer der Feldart ändert das Feld in keinem Modus (auch Ersetzen leert
  nicht); Esc während des Ziehens bricht nur den Rahmen ab, der Dialog bleibt offen.
  *Abschlussprüfung TP 8, eigene Entscheidung.*

### 5.3 Fenster, Freihand, Malen
- Linksziehen im Modell ohne offenen Dialog (Schwelle: egui-Klicktoleranz `max_click_dist`, 6 px; darunter bleibt es ein Klick) startet das aktive Werkzeug, egal ob auf
  leerem Grund oder auf Geometrie (Fusion hat ohne Komponenten kein „Bauteil ziehen“).
- **Fenster:** Rechteck; links→rechts durchgezogen = umschlossen, rechts→links gestrichelt =
  Kreuzung (wie `BoxSelect` der Skizze, gleiche Darstellung).
- **Freihand:** Linienzug, beim Loslassen geschlossen; umschlossen/Kreuzung nach derselben
  Links-rechts-Regel wie das Fenster (letzter Punkt rechts vom ersten = umschlossen). *Die
  Fusion-Hilfe widerspricht sich hier (Umlaufsinn oder links/rechts); im Handtest mit Fusion
  vergleichen.*
- **Malen:** beim Ziehen kommt jedes Element dazu, das `pick_with` unter dem Zeiger findet
  (mit Filter und Priorität); Abtastung je Mausbewegung, Zwischenpunkte im Abstand ≤ 4 px.
- Ohne Strg/Umschalt ersetzt das Ergebnis die Auswahl; mit Umschalt kommt es dazu; mit Strg wird
  jedes gefundene Element umgeschaltet.
- Rechtsklick oder Esc während des Ziehens bricht ab, die Auswahl bleibt unverändert.
- **Was ein Fenster/Freihand findet** (ohne Priorität): die gröbste erlaubte Art. Ein ganz
  umschlossener (bzw. bei Kreuzung berührter) Körper ergibt `Body`, nicht seine Flächen und
  Kanten; dazu Skizzenkurven und -punkte sichtbarer fertiger Skizzen, Konstruktionsebenen,
  -achsen und -punkte, Netzkörper. Flächen, Kanten, Ecken liefert das Fenster nur, wenn der
  Filter „Körper“ aus ist (z. B. durch Priorität Fläche/Kante). *Fusion-Verhalten nicht in der
  Hilfe belegt; im Handtest vergleichen.*
- **Geometrischer Test:**
  - Element → Bildschirm-Linienzug bzw. Punktmenge: Kanten über ihre Polylinie, Flächen über
    ihre Dreiecke, Körper über ihre Kantenpolylinien und Eckpunkte, Skizzen wie in
    `finished_cache`, Ebenen über ihr angezeigtes Rechteck, Achsen über ihre angezeigte Strecke.
  - Umschlossen: alle Punkte im Rechteck/Polygon. Kreuzung: irgendein Punkt drinnen oder ein
    Segment schneidet den Rand (bei Flächen: Dreieck überlappt).
  - Punkte hinter der Kamera: ein Element mit solchen Punkten ist nie „umschlossen“.
  - Slice/Schnittebenen (`Cuts`) und ausgeblendete Objekte werden wie beim Klick beachtet.
- **Durch alles wählen aus (Vorgabe):** ein Element zählt nur, wenn mindestens einer seiner
  Prüfpunkte im Fenster unverdeckt ist (Strahl von der Kamera gegen `PickBvh` aller sichtbaren
  Körper und gegen Ebenen wie `occluder` heute). Prüfpunkte: Kanten-Stützpunkte, Dreiecks-
  Schwerpunkte, Eckpunkte; je Element höchstens eine feste Zahl (Wert im Code benannt). Ist
  keiner davon sichtbar, tastet ein Raster aus Bildpunkt-Proben (Abstand und Höchstzahl im Code
  benannt) die zugewandten Dreiecke bzw. die Kante ab, damit ein schmaler sichtbarer Streifen
  zählt (Handtest 2026-12-19, Befund 1). Die Enden einer Kante sind keine Prüfpunkte: Eine
  verdeckte Kante, die an einer sichtbaren Umrissecke endet, ist nicht sichtbar (Befund 2).
  *Fusion-Hilfe nennt „Durch alles wählen“ nur für Fenster und Freihand; Malen und Klick wählen
  immer das Vorderste.*
- **Vorschau:** Während des Ziehens wird hervorgehoben, was gewählt würde (Hover-Farbe), sofern
  die Rechnung im Bildtakt bleibt; sonst erst beim Loslassen (Entscheidung beim Bau, Messung im
  Release).

### 5.4 Menü „Auswählen“
- Neues Menü in der Werkzeugleiste nach „Einfügen“ (Fusion-Reihenfolge): Fensterauswahl,
  Freihandauswahl, Malauswahl (Häkchen am aktiven), Untermenü **Auswahlpriorität**,
  Untermenü **Auswahlfilter**.
- Das aktive Werkzeug, Filter und Priorität gelten je App-Sitzung für alle Tabs und werden nicht
  gespeichert. *Eigene Entscheidung; Fusion-Verhalten nicht belegt.*

### 5.5 Auswahlfilter und Priorität
> Hinweis 2026-12-19: Entschieden wurde, `PickFilter` **unverändert** zu lassen. `SelectFilter::to_pick_filter` und `resolve` liefern dieselbe Wirkung; die „Erweiterung von `PickFilter`“ unten ist so zu lesen.
- Nutzerfilter ist eine Erweiterung von `PickFilter` um die Arten, die PlanoraCAD hat. Einträge
  (Fusion-Reihenfolge, Fusion-Namen; nur was es in PlanoraCAD gibt):
  Durch alles wählen · Alles auswählen · Körper · Körperkanten · Körperflächen · Körperecken ·
  Leinwand · Netzkörper · Skizzenkurven · Skizzenpunkte · Konstruktionsgeometrie
  (Konstruktionsebenen und -achsen samt Ursprungsebenen und -achsen; Konstruktionspunkte gibt es
  in PlanoraCAD nicht als Objekt).
  Vorgabe: alles an außer „Durch alles wählen“.
  Fehlend gegenüber Fusion mit Grund (Eintrag in `offene-punkte.md`): Komponenten, Gelenke,
  Gelenkursprünge (TP 17/18), Abziehbild, T-Spline, Netzflächen/-gruppen, Bemaßung,
  Features, Skizzenprofile, Skizzenabhängigkeiten, Textauswahl, eigene Grafik (Objektart fehlt
  oder ist im Modell nicht wählbar).
- „Körperecken“: Ecken sind heute im Modell nicht wählbar; mit dem Filter werden sie es
  (Treffer wie `pick_vertex_boxed`, 8 px).
- Priorität Körper / Fläche / Kante: Verhalten genau wie §4; die gesicherten Filter werden beim
  Aufheben wiederhergestellt.
- Hover folgt denselben Filtern.

### 5.6 Auswahlsätze
- Daten (`planora-feature`): `SelectionSet { id, name, items: Vec<SetItem> }`, im `Snapshot`
  als `selection_sets` (zählt nicht zum Modell, keine Neuberechnung). `SetItem` mit stabilen
  Bezügen: `Body(BodyRef)`, `Face(FaceRef)`, `Edge(EdgeRef)`, `Vertex(VertexRef)`,
  `SketchCurve/SketchPoint` (Skizzen-Feature + Arena-Id, die beim Speichern erhalten bleibt),
  `Plane/Axis` (FeatureId), `OriginPlane/OriginAxis` (Grundebene bzw. `StdAxis`), `Canvas`
  (Kennung der Leinwand), `Mesh` (Kennung des Netzkörpers).
- Erstellen: Rechtsklick im Modell oder Baum bei nichtleerer Auswahl → „Auswahlsatz erstellen“;
  Name als Vorgabe „Auswahlsatz1“, „Auswahlsatz2“ … direkt in der Baumzeile änderbar.
- Baum: Ordner „Auswahlsätze“ (nur sichtbar, wenn es Sätze gibt). Klick auf einen Satz wählt
  seinen Inhalt (ersetzt die Auswahl; mit Strg/Umschalt wie §5.2). Kontextmenü: Auswählen,
  Aktualisieren (ersetzt den Inhalt durch die aktuelle Auswahl), Umbenennen, Löschen.
- Auflösen über die vorhandene Bezugsauflösung (`refs.rs`). Was nicht auflösbar ist, bleibt im
  Satz gespeichert (kann nach Rückgängig/Zurückrollen wiederkommen) und wird nicht gewählt; die
  Satzzeile zeigt dann eine Warnung „n Elemente nicht gefunden“ (Regel: verlorener Bezug ist eine
  Warnung, kein Fehler).
- Ein Element, für das kein stabiler Bezug gebildet werden kann (z. B. unmarkierte Fläche),
  kommt nicht in den Satz; der Befehl meldet das in der Statuszeile.
- Erstellen, Aktualisieren, Umbenennen, Löschen = je ein Rückgängig-Schritt. Auswählen ist
  keiner.
- Dateiformat: `selection_sets` wird nur geschrieben, wenn es Sätze gibt; dann Format 37
  (`needs_format_37`). Dateien ohne Sätze bleiben bytegleich.
- Löschen eines Features, auf das ein Satz zeigt, löscht den Satz nicht (schwacher Bezug, wie
  Projektionen).

### 5.7 Bestehende Befehle mit der neuen Auswahl
- Alles, was heute `selection`/`selected_bodies` liest, arbeitet mit `primary()` bzw. der
  Körperliste aus der Auswahl genau wie bisher. **Körperliste der Auswahl** = alle
  `Body`-Einträge plus die Körper aller gewählten Flächen, Kanten und Ecken, ohne Doppel, in
  Auswahlreihenfolge. So wirkt Strg-Klick auf Flächen zweier Körper für Material weiter auf beide
  Körper (10b R4). *Eigene Entscheidung (Prüferfrage 2).* Material/Erscheinungsbild auf mehrere Körper
  (10b R4) nehmen alle gewählten Körper.
- Entf bleibt wie heute (Feature des primären Elements bzw. gewählte Körper). Mehrfachlöschen
  gemischter Auswahlen: offener Punkt.
- Das 3D-Rechtsklickmenü behält eine bestehende Mehrfachauswahl, wenn der Treffer dazugehört
  (wie heute bei Körpern), und bekommt „Auswahlsatz erstellen“.

### 5.8 Tasten (alle belegbar, Bereich Modell)
| Aktion | Vorgabe |
|---|---|
| Fensterauswahl | 1 |
| Freihandauswahl | 2 |
| Malauswahl | 3 |
| Auswahlpriorität Körper / Fläche / Kante | – |
| Durch alles wählen (umschalten) | – |
| Drehen | Umschalt+Mitte (schon heute; Linksziehen entfällt als Vorgabe) |
| Schwenken | Mitte (schon heute; Umschalt+Linksziehen entfällt als Vorgabe, weil Umschalt+Linksziehen jetzt ein Fenster hinzufügt) |

Drehen und Schwenken haben den Bereich „Alle“: Die Streichung gilt daher auch in Skizze und
Zeichnung (dort schwenkt man dann mit der Mitte, wie in Fusion). Gespeicherte eigene Belegungen
bleiben unberührt (es werden nur Abweichungen gespeichert). *Eigene Entscheidung (Prüferfrage 4).*

Der **Würfel** dreht weiter mit Linksziehen, fest und unabhängig von der Belegung (wie in
Fusion, wo man den ViewCube mit links zieht); Umschalt+Linksziehen am Würfel schwenkt nicht mehr.
*Eigene Entscheidung (Prüferfrage 3).*
Die Tastenübersicht (S) und die Hilfe in `docs/funktionen.md` werden nachgezogen.

## 6. Prüfung
- Einheitstests für `Selection`, Fenster-/Freihand-/Malen-Geometrie (umschlossen/Kreuzung,
  Punkte hinter der Kamera, Verdeckung mit und ohne „Durch alles wählen“), Filter und Priorität
  (Sichern/Wiederherstellen), Auswahlsätze (Erstellen, Auflösen nach Neuberechnung, verlorener
  Bezug, Rückgängig, Datei-Rundlauf, alte Dateien bytegleich, Format 37 nur bei Bedarf).
- App-Tests über die bestehenden Viewport-Testhilfen (Klick, Ziehen) für Strg/Umschalt und
  Abbruch.
- Messtest im Release: Fenster über ein Modell mit vielen Flächen bleibt unter einer benannten
  Zeitgrenze.
- Handtest bei 1920×1080 mit `tools/gui-drive.ps1` nach Dennis' Go; Vergleich der markierten
  Punkte mit Fusion.
- Volltest `tools\pruefung.ps1`, danach `-Linux`.

## 7. Dem Bau überlassen
- Formatnummer: Der Zweig `feature/tp6-etappe2` steht ebenfalls auf 36 und braucht nach
  heutigem Stand keine neue Nummer. Wer als Zweiter gemergt wird und eine Nummer braucht, zieht
  nach.
- `Highlight` verliert mit einer Menge vermutlich `Copy`; `rebuild_scene` beim Malen je
  Mausbewegung gehört in die Messung.
- Genaue Namen der Typen und Dateien, Aufteilung von `pick_with`, wie `Highlight` die Menge
  trägt.
- Zahl der Prüfpunkte je Element und Zeitgrenze des Messtests.
- Ob die Vorschau während des Ziehens im Bildtakt geht (§5.3).
- Deutsche und englische Texte mit den Namen der deutschen/englischen Fusion (dort prüfen).

## 8. Im Handtest mit Fusion abzugleichen
1. Was ein Fenster ohne Priorität bei einem ganz umschlossenen Körper liefert (Annahme: den
   Körper, §5.3).
2. Freihand: Richtung links/rechts oder Umlaufsinn (§5.3).
