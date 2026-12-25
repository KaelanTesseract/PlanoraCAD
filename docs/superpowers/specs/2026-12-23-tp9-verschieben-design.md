# TP 9 Verschieben, Ausrichten, Maßstab, Entfernen: Entwurf

Stand 2026-12-23, Zweig `feature/tp9-verschieben`, Dateiformat 46. Grundlage ist die Messung in
`2026-12-23-tp9-fusion-messung.md` (Nummern V, A, S, E, O verweisen dorthin).
Status: **freigegeben von Dennis am 2026-12-23**, samt den eigenen Festlegungen F1 bis F10. Vorher entschieden: der Weg beim ungleichmäßigen Maßstab
(„So wie in Fusion“).

## Absicht

Körper lassen sich in PlanoraCAD bisher nur entlang X, Y, Z verschieben, einzeln und ohne eigenes Werkzeug. TP 9 bringt
die vier Fusion-Befehle, mit denen man fertige Körper anordnet: „Verschieben/Kopieren“ (Taste M), „Ausrichten“,
„Maßstab“ und „Entfernen“. Bedienung, Namen und Ergebnis sollen genau wie in Fusion sein.

## Ziele

1. Verschieben/Kopieren für einen oder mehrere Körper mit allen fünf Typen und „Kopie erstellen“.
2. Strg+C und Strg+V für Körper wie in O13.
3. Ausrichten eines Körpers mit Punkt, Linie, Ebene, Kreis, Zylinder und Fangpunkt.
4. Maßstab einheitlich und nicht einheitlich, mit elliptischen Zylindern und Kegeln als eigenen Flächen.
5. „Entfernen“ als Schritt in der Zeitleiste.
6. Alle Schritte sind bearbeitbar, folgen ihren Quellen und stehen in Rückgängig, Datei und Zeitleiste.
7. Der graue Platz „Verschieben/Kopieren“ im Markierungsmenü (Modell) wird belegt.

## Nicht-Ziele

- Flächen verschieben (TP 13) und Komponenten verschieben oder ausrichten (TP 17). Der Dialog zeigt diese Einträge
  erst, wenn sie funktionieren. Auch „Objekte skizzieren“ fehlt vorerst im 3D-Dialog; in der Skizze gibt es
  „Verschieben/Kopieren“ schon.
- Ausschneiden (Strg+X) von Körpern: in Fusion nicht gemessen.
- Netzkörper: Sie haben im Dokument keinen Ergebniskörper und können deshalb kein Ziel eines Schritts sein. Die neuen
  Befehle lehnen sie mit Grund ab; die Position im Eigenschaftenfenster geht weiter wie bisher.
- Maßstab für Skizzen und Komponenten.
- Eigene Schnittformeln für jedes Paar mit elliptischen Flächen.

**Darf nicht passieren:** Alte Dateien ändern sich beim Speichern. Eine Kopie und ihr Original werden verwechselt. Ein
Körper wird beim Maßstab still ungenau.

## Rahmen

- Parallel laufen TP 11 (nächste freie Formatnummer) und TP 13 (Schale, Format 44; Flächenschritte, Format 45). In `model.rs`, `compute.rs`, `recompute.rs`, Menüs und
  `.ftl` nur kleine, gezielte Änderungen; neue Logik in eigenen Dateien.
- Ein altes Dokument wird bytegleich geschrieben. Format 46 nur, wenn ein neuer Schritt darin steht.
- Texte nur über `tr!`/`msg!`, deutsch und englisch, Namen wie in Fusion. Jede Taste ist einstellbar.
- Ein Befehl ist ein Rückgängig-Schritt, Abbruch hinterlässt nichts. Strg+V ist ein eigener, sofort fertiger Befehl;
  das anschließende Verschieben ist der nächste. Deshalb bleibt die Kopie nach Esc stehen, genau wie in Fusion (O13).

## Ansätze

### Ungleichmäßiger Maßstab

| Weg | Für | Gegen |
|---|---|---|
| A. Alles in Freiformflächen umwandeln | wenig neuer Code | Zylinder verlieren Achse und Art, anders als Fusion |
| **B. Elliptischer Zylinder und Kegel als eigene Flächen, Kugel und Torus als Freiform** | wie Fusion (S5 bis S7) | rund 50 Stellen im Code kennen heute die Flächenarten einzeln |

**Gewählt: B** (Dennis: „So wie in Fusion“). Damit der Aufwand beherrschbar bleibt, bekommen elliptische Flächen keine
neuen Schnittformeln: Paare, die sich gemeinsam rund rechnen lassen (Ebene mit elliptischer Fläche, zwei elliptische
Flächen mit gleicher Achse und gleichem Verhältnis), werden auf den runden Fall zurückgerechnet. Alle anderen nutzen den vorhandenen Schnittrechner für Freiformflächen.

### Schritte im Datenmodell

| Weg | Für | Gegen |
|---|---|---|
| A. Den vorhandenen Schritt `Move` erweitern | ein Schritt weniger | jede alte Datei und rund 80 Teststellen betroffen |
| **B. Neue Schritte neben `Move`** | alte Dateien bleiben von selbst gleich | zwei Arten für „Verschieben“ |

**Gewählt: B** (mein Vorschlag). Der alte `Move` bleibt für alte Dateien und für das Ziehen der Position im
Eigenschaftenfenster. Der neue Dialog kann ihn öffnen; lässt sich das Ergebnis weiter als ein Körper mit X/Y/Z
schreiben, bleibt er ein alter `Move`.

## Teil 1: Datenmodell (`planora-feature`)

Neue Datei `placement.rs` mit den Typen und der Berechnung. Neue Arten in `FeatureKind`:

```rust
MoveBodies(BodyMove),     // „Verschieben1“ oder „Ausrichten1“
CopyBodies(BodyCopy),     // „Körper kopieren/einfügen1“
ScaleBodies(BodyScale),   // „Maßstab1“
RemoveBody { body: BodyRef },                     // „Körper entfernen-<Name>“

pub struct BodyMove { pub bodies: Vec<BodyRef>, pub motion: Motion }

pub struct BodyCopy { pub items: Vec<CopyItem> }
pub struct CopyItem { pub body: BodyRef, pub name: String }   // Name steht fest (O23)

/// Gerade mit Lage im Raum: Achse oder Kante, sonst die Achse einer Drehfläche.
pub enum LineRef { Axis(AxisRef), Revolved(FaceRef) }

pub enum Motion {
    Free { rotation: DQuat, translation: DVec3 },
    Translate { space: Space, delta: DVec3 },
    Along { dir: DirRef, distance: f64 },
    Rotate { axis: LineRef, angle_deg: f64 },
    PointToPoint { from: SnapRef, to: SnapRef },
    PointToPosition { point: SnapRef, space: Space, position: DVec3 },
    Align { from: AlignRef, to: AlignRef, flip: bool, quarter_turns: u8 },
}
pub enum Space { Component, Design }   // bis TP 17 gleich
pub enum AlignRef { Point(PointRef), Edge(EdgeRef), Face(FaceRef), Snap(SnapRef) }

pub struct BodyScale { pub bodies: Vec<BodyRef>, pub point: PointRef, pub factors: ScaleFactors }
pub enum ScaleFactors { Uniform(f64), Axes(DVec3) }
```

- `Motion::matrix(&self, ctx) -> Result<DMat4, Msg>` liefert immer eine starre Bewegung (Drehung und Verschiebung). Das
  ist die Schnittstelle für TP 13: „Flächen verschieben“ nimmt dieselbe `Motion`, aber einen eigenen Schritt.
- **Ergebnis:** Körper `i` des Schritts gehört zu `bodies[i]`. `MoveBodies` und `ScaleBodies` ersetzen ihre Körper,
  `CopyBodies` lässt die Originale stehen, `RemoveBody` ersetzt seinen Körper durch nichts.
- **Verweise:** Punkte, Kanten und Flächen sind harte Bezüge auf den Stand direkt vor dem Schritt. Fehlt einer, hat der
  Schritt einen Fehler mit Namen des fehlenden Teils. Damit sind V10, V11 und O15 erfüllt.
- **Formeln** gibt es für Abstände, Winkel, Positionen und Maßstäbe, mit den Feldnamen der Messung. Freie Verschiebung
  hat keine (V6). Ein Maßstab ist einheitenlos.
- **Grenzen:** Maßstab größer 0 (S3, S4). Das Ergebnis muss im darstellbaren Bereich liegen (`check_extent`).

### Namen und Kennungen

- Verschieben und Maßstab behalten Name und Kennung des Körpers (`naming_origin`, `body_key`), auch bei mehreren
  Körpern je Schritt. Die heutigen Stellen für `Move` nehmen dafür `bodies[index]`.
- Eine Kopie ist ein neuer Körper mit eigener Kennung. Ihr Name wird beim Kopieren gebildet und gespeichert (O23): Name
  des Originals plus „ (1)“, wiederholt, bis er frei ist. In der Stückliste ist sie deshalb eine eigene Zeile.
- Material, Darstellung und Flächendarstellungen werden beim Kopieren einmal übernommen und sind danach unabhängig (O24).
- **Flächenmarken der Kopie:** Original und Kopie sind gleichzeitig sichtbar, und Verweise suchen über die Marke
  (`origin`, `role`). Die Kopie bekommt deshalb `origin` = Kopierschritt und die alte Rolle mit einem **angehängten**
  Zusatz aus Platz und alter Herkunft. Er steht hinten, weil Messen und Anzeige den Anfang der Rolle lesen („Rundung…“,
  „korpus/…“); `role_label` blendet ihn aus. So bleiben die Marken eindeutig und bei jeder Neuberechnung gleich.

### Weiterleiten in der Zeitleiste

`rewire_consumers` hängt spätere Schritte beim Einfügen um. Für `MoveBodies` und `ScaleBodies` geschieht das je Körper,
für `CopyBodies` nie. Schritte, die einen entfernten Körper später brauchen, bekommen einen verständlichen Fehler.

## Teil 2: Verschieben/Kopieren (Oberfläche)

Neue Datei `move_dialog.rs` (Fenster), `move_triad.rs` (Triade in 3D). Die Zeichen- und Treffer-Funktionen aus
`sketch_triad.rs` werden wiederverwendet, die Punktwahl aus `snap_pick.rs`.

```
┌ VERSCHIEBEN/KOPIEREN ─────────┐
│ Auswahl        [1 ausgewählt]x│
│ Typ verschieben [▣][↔][⟳][⁄][⌖]│
│ Drehpunkt      [⌗]            │
│ Abstand X      [0,00 mm]      │
│ Abstand Y      [0,00 mm]      │
│ Abstand Z      [0,00 mm]      │
│ X-Winkel       [0,0 deg]      │
│ Y-Winkel       [0,0 deg]      │
│ Z-Winkel       [0,0 deg]      │
│ Kopie erstellen [ ]           │
│              [OK] [Abbrechen] │
└───────────────────────────────┘
```

- **Start:** Taste M, Menü „Ändern“, Markierungsmenü, Befehlsbox, Rechtsklick auf einen Körper. In der Skizze bleibt M
  das Verschieben der Skizze. Vorgewählte Körper werden übernommen.
- **Felder je Typ:** genau wie O1 bis O3. Typ und Richtung bleiben bis zum nächsten Aufruf gemerkt (nur in der
  laufenden Sitzung), „Kopie erstellen“ ist jedes Mal aus (O4).
- **Triade:** Bei Klick auf den Körper an der Klickstelle mit Z = Flächennormale, sonst weltparallel an der kleinsten
  Ecke des ersten Körpers (O5). Sie hat drei Pfeile, drei Ebenen und drei Drehgriffe.
- **Felder und Griffe:** Die Felder zählen entlang der Triade (O6). Der nächste Griff übernimmt die bisherige Bewegung,
  die Felder beginnen wieder bei 0 (O8). OK macht daraus einen Schritt.
- **Raster beim Ziehen:** Winkel 5°. Abstand die kleinste Stufe aus 1-2-5-10…, die auf dem Bildschirm mindestens
  6 Pixel breit ist; das ergibt die gemessene Stufe von 1 mm. Getippte Werte gelten genau.
- **Drehpunkt festlegen:** wie O10.
- **Kopie erstellen:** legt vor dem Verschieben einen Kopierschritt an; beide zusammen sind ein Rückgängig-Schritt. Bei
  freier Verschiebung ist das Feld gesperrt, sobald bewegt wurde (O9).
- **OK** ist bei Bewegung 0 gesperrt, außer mit „Kopie erstellen“ oder nach Strg+V. Dann entsteht kein leerer
  Verschiebeschritt (O13).
- **Vorschau:** Der Körper wird beim Ziehen nur mit einer Matrix gezeichnet, ohne Neuberechnung des Dokuments. Erst OK
  rechnet.
- **Bearbeiten:** wie O11. Bei freier Verschiebung kommt Neues zur alten Lage dazu.

## Teil 3: Ausrichten

Neue Datei `align.rs` (`planora-feature`, reine Rechnung) und `align_dialog.rs`.

Jede Auswahl wird zu Ursprung und Achse nach O16. Die X-Richtung ist Welt-X, in die Ebene quer zur Achse gelegt, und
Welt-Z, wenn die Achse selbst X ist (F8). Dann:

1. Kleinste Drehung um den Ursprung von „Von“, die seine Achse gleichgerichtet auf die Achse von „Nach“ stellt. Bei
   genau entgegengesetzten Achsen wird um die X-Richtung von „Von“ gedreht.
2. „Umkehren“ dreht um 180° um die X-Richtung, „Winkel“ je Klick um −90° um die Achse. Winkel gibt es nur bei Punkt auf
   Punkt und Fangpunkt auf Fangpunkt (O14).
3. Kürzeste Verschiebung, bis die Geometrie aufeinanderliegt (O18). Eine Ebene auf Linie oder Achse verschiebt sich
   nicht: Die Linie steht nach der Drehung quer zur Ebene und schneidet sie immer.

**Was der Klick wählt** (F9): eine Ecke innerhalb von 8 Pixeln, sonst eine Kante innerhalb von 8 Pixeln, sonst den
angezeigten Fangpunkt der Fläche innerhalb von 8 Pixeln, sonst die Fläche. Eine runde Kante zählt als Kreis. Eine Ecke
wird immer als `Point` gespeichert, nie als Fangpunkt.

Fangpunkt auf Fangpunkt stellt zusätzlich die X-Richtungen gleich. Die Belegtabelle in der Messung ist die
Testvorlage: Jede Zeile wird ein Test mit denselben Maßen.

Der Dialog hat „Objekt“ (vorerst nur Körper, daher ausgeblendet), „Von“, „Nach“, „Umkehren“ und „Winkel“. Die
Beschriftung „aus“/„Bis“ der deutschen Fusion ist ein Übersetzungsfehler dort; siehe Festlegung F4.

## Teil 4: Maßstab

### Oberfläche

`scale_dialog.rs`: Objekte, Punkt, Skalierungstyp, Skalierungsfaktor oder X-/Y-/Z-Maßstab (O19). Der Punkt ist mit einer
Ecke des ersten Körpers vorbelegt (O20). Ein Pfeil oder drei Pfeile als Griffe, ohne Raster (O21).

### Kern

Zwei neue Flächen in `planora-kernel`:

```rust
/// P = origin + major·cos u·x + minor·sin u·y + v·z
EllipticCylinder { frame: Frame, major: f64, minor: f64 },
/// P = origin + (radius + slope·v)·(cos u·x + ratio·sin u·y) + v·z
EllipticCone { frame: Frame, radius: f64, slope: f64, ratio: f64 },
```

- Immer `major > minor` und `0 < ratio < 1`. Sind beide Halbachsen im Rahmen der Toleranz gleich, entsteht der normale Zylinder oder Kegel (S5).
- **Neuer Weg `Solid::scaled(point, factors)`** in `scale.rs`. Gleiche Faktoren laufen über `transformed`. Sonst:
  Gerade und Ebene bleiben, Kreis und Ellipse werden Kreis oder Ellipse, Freiform bleibt Freiform. Zylinder und Kegel
  werden rund oder elliptisch, auch wenn sie schräg zu den Weltachsen liegen; dafür werden die Hauptachsen aus der
  Flächengleichung bestimmt. Kugel und Torus werden exakte Freiformflächen (S7). Marken und Aufbau bleiben.
- **Schnitte:** Lassen sich beide Flächen mit derselben Streckung rund oder eben machen, wird dort geschnitten und das
  Ergebnis zurückgerechnet. Das deckt Ebenen ab und zusammenfallende Flächen, etwa zwei Hälften desselben elliptischen
  Zylinders. Alle anderen Paare: elliptische Fläche exakt in Freiform umwandeln (`bounded_nurbs`) und den
  vorhandenen Schnittrechner nehmen.
- **Alle übrigen Stellen**, die Flächenarten unterscheiden (Netz, Grenzen, Messen, Zeichnung, Darstellung, Verrunden,
  Konstruktion, STEP), bekommen eine von drei Antworten: eigene Formel, exakte Freiformfläche, oder eine benannte
  Ablehnung wie heute bei Freiform. Stilles Übergehen ist nicht erlaubt.
- **STEP-Export:** elliptischer Zylinder als gezogene Ellipse, elliptischer Kegel als Freiformfläche. Beim Einlesen
  bleibt alles wie heute; ein eingelesener elliptischer Zylinder ist also eine Freiformfläche.
- **Konstruktion:** Die Achse eines elliptischen Zylinders ist wählbar wie beim runden. Ein Radiusmaß gibt es nicht.

## Teil 5: Entfernen

Menü „Ändern“, Rechtsklick auf den Körper im Baum und in der Ansicht. Je Körper ein Schritt „Körper entfernen-<Name>“
(E1, E3), ein Rückgängig-Schritt für alle. Kein Dialog. Marker davor oder Löschen des Schritts bringt den Körper zurück
(E2). Der vorhandene Befehl „Löschen“ bleibt unverändert.

## Etappen

| Etappe | Inhalt |
|---|---|
| E1 | Datenmodell, Dateiformat, Verschieben/Kopieren, Strg+C/V, Entfernen |
| E2 | Ausrichten |
| E3 | Maßstab mit den neuen Flächen im Kern |

Jede Etappe wird einzeln geplant, geprüft und gesichert. Es gibt **einen** Merge am Ende, mit einem Format (46). „Entfernen“
kommt gegenüber der ersten Nennung nach vorn, weil es das Datenmodell von E1 braucht und klein ist.

## Prüfen

- Rechnung: jede Zeile der Messung mit Zahlen als Test, dazu Zufallslagen (starr bleibt starr, Volumen gleich; beim
  Maßstab Volumen = Produkt der Faktoren).
- Kern: neue Flächen gegen ihre Freiform-Fassung (Punkte, Normalen, Volumen), Kombinieren mit Quader und Zylinder,
  Netz dicht, `validate` ohne Befund.
- Datei: alte Dateien bytegleich, neue rundherum gleich, Format 43 mit neuem Schritt wird abgelehnt.
- Kopie: Skizze auf der Fläche der Kopie bleibt auf der Kopie, auch wenn sich das Original ändert.
- Oberfläche: Dialogfelder je Typ, Übernehmen beim Griffwechsel, OK-Sperre, ein Rückgängig-Schritt, Esc.
- Voller Lauf Windows und Linux, Handtest nur nach eigenem Go.

## Eigene Festlegungen (bitte beim Lesen prüfen)

- **F1:** Neue Schritte neben dem alten `Move`, der alte bleibt für alte Dateien.
- **F2:** Raster beim Ziehen passt sich dem Zoom an. Gemessen ist nur eine Zoomstufe.
- **F3:** „Objekt verschieben“ und „Objekt“ erscheinen erst, wenn es mehr als „Körper“ gibt.
- **F4:** „Von“ und „Nach“ statt „aus“ und „Bis“ beim Ausrichten.
- **F5:** Welche Ecke Fusion beim Maßstab vorbelegt, ist nicht erkennbar. PlanoraCAD nimmt die Ecke der angeklickten
  Fläche, die dem Klick am nächsten liegt, sonst die erste Ecke des Körpers. Hat der Körper keine, bleibt das Feld leer.
- **F6:** Verrunden an elliptischen Flächen darf in TP 9 mit Grund abgelehnt werden.
- **F7:** Ein Merge am Ende statt drei.
- **F8:** X-Richtung beim Ausrichten wie oben. Sie bestimmt nur „Umkehren“, den Fall genau entgegengesetzter Achsen und
  Fangpunkt auf Fangpunkt. Gemessen ist sie nur an einer Ebene; „Winkel“ gibt es bei Kreisen nicht (nicht abgelesen).
- **F9:** Rangfolge beim Anklicken im Befehl „Ausrichten“.
- **F10:** Keine Netzkörper in den neuen Befehlen.

## Dem Umsetzer überlassen

Aufteilung in Funktionen, genaue Kodierung der Rolle bei Kopien, Symbole, Farben der Griffe im Rahmen des vorhandenen
Stils, Wortlaut der Fehlertexte.
