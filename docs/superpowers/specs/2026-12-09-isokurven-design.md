# 10h Isokurven und Krümmungskamm an Kanten – Entwurf

Stand: Entwurf zur Freigabe (2026-12-09). Zweig `feature/isokurven`, Worktree `D:\Testumgebung\PlanoraCAD-isokurven`, von master 721668ce.

## Absicht

Zwei Fusion-Analysen aus dem Menü „Prüfen“, mit denen man die Form von Flächen und Kanten beurteilt:

- **Isokurvenanalyse** („Isocurve Analysis“) zeichnet die U- und V-Parameterlinien auf gewählte Flächen oder Körper. Wahlweise trägt jede Linie einen Krümmungskamm. So sieht man Verlauf, Verzerrung und Krümmungssprünge einer Fläche.
- **Krümmungskammanalyse** („Curvature Comb Analysis“) zeichnet den Krümmungskamm auf gewählte Körperkanten. So sieht man die Krümmung einer Kante und den Übergang, wo zwei Kanten zusammenstoßen.

Beide verhalten sich wie in Fusion. Sie liegen im Ordner „Analyse“ wie 10c bis 10g: Auge, Bearbeiten (Doppelklick), Umbenennen, Löschen, Rückgängig, Speichern.

Mit 10h ist TP 10 bis auf die Komponentenfarben (TP 17) vollständig.

## Fusion-Vorbild (Hilfe und API)

**Isokurvenanalyse:**
- Auswahl: Körper oder Flächen. Gemischt ist erlaubt.
- „Typ“: „U und V“, „U“ oder „V“.
- „Isokurven“: eine Anzahl je Richtung, 1–20.
- „Krümmungskämme“: Schalter.
- „Dichte“: Zähne je Kamm, 2–100.
- „Maßstab“: ≥ 0.

**Krümmungskammanalyse:**
- Auswahl: nur Körperkanten.
- „Dichte“ 2–100 und „Maßstab“.

Für Skizzenkurven hat Fusion einen eigenen Weg über das Kontextmenü. PlanoraCAD hat den bereits (Skizzen 11a) und wird hier nicht angefasst.

Nicht belegt sind die Vorgabewerte, die Farben und die Zahnrichtung. Was dafür hier steht, ist eigene Festlegung und als solche markiert.

## Ansätze

- **Weg A, genaue Kurven im Kernel als 3D-Linien – gewählt (Dennis, 2026-12-09).**
  - Isokurven werden auf der echten Fläche ausgewertet und an den Flächengrenzen genau abgeschnitten, im Hintergrund je Körper.
  - Gezeichnet werden sie wie die Querschnittskonturen über den Strich-Weg mit Tiefentest (`push_stroke`).
  - Kämme werden aus den Kurvenableitungen gerechnet. Die Mathematik stammt aus dem Skizzenkamm (`planora_sketch::comb`).
  - Vorteile: genau, nutzt vorhandene Teile, Kämme und Linien entstehen auf einem Weg.
- **Weg B, Färbung auf der GPU wie Zebra:**
  - Die Linien wären Pixel-Färbung, die Kämme müssten trotzdem als Striche entstehen. Das wären zwei Verfahren.
  - Jedes Netz bräuchte zusätzlich die Flächenparameter je Punkt.
  - Verworfen.
- Isokurven aus dem Netz (UV der Zerlegungspunkte) wären an Rundungen ungenau. Nicht weiter betrachtet.

## Befehl „Isokurvenanalyse“

- Prüfen → „Isokurvenanalyse …“, unter „Minimalradius“.
- Fenster „Isokurvenanalyse“ (EN „Isocurve Analysis“), Einstellungsschlüssel `pruefen.isokurven`.
- Kein Standard-Tastenkürzel, wie in Fusion. Das Kürzel ist in den Einstellungen belegbar.
- Das Fenster ist andockbar wie die anderen Analysefenster. Es bekommt einen Eintrag in `detach::DIALOG_KEYS`.

Eingaben:

1. **Körper/Flächen** – mindestens ein Eintrag.
   - Ein Klick auf eine Fläche wählt die Fläche.
   - Doppelklick auf eine Fläche oder Klick im Browser auf einen Körper wählt den ganzen Körper.
   - Die Liste zeigt „Fläche von Kegel 1“ bzw. „Kegel 1“ mit „Entfernen“, wie die Richtungsliste in 10g.
   - Eine Fläche, deren Körper schon ganz gewählt ist, wird nicht doppelt aufgenommen.
   - Obergrenze wie bei den anderen Analysen (`MAX_ANALYSIS_BODIES` für Körper). Flächen dürfen höchstens 1000 sein.
2. **Typ:** „U und V“ (Vorgabe), „U“, „V“.
3. **Isokurven:** ganze Zahl 1–20. *Eigene Festlegung:* Vorgabe 5.
4. **Krümmungskämme:** Schalter, Vorgabe aus. Wenn an:
   - **Dichte** 2–100, Vorgabe 20;
   - **Maßstab** 0,01–100, Vorgabe 1.

   Das sind die Werte des Skizzenkamms (*eigene Festlegung*).

Knöpfe OK und Abbrechen. Vorschau live, solange das Fenster offen ist. Abbrechen verwirft alles.

### Lage der Isokurven

Je Fläche und Richtung ist der Parameterbereich der UV-Hüllbereich der Randschleifen, geschnitten mit `Face.patch`, falls vorhanden. So bekommt auch eine kleine, durch eine Boolesch-Operation beschnittene Fläche alle N Linien.

Isokurven gibt es bei N gleich verteilten Werten:

- **Offene Richtung:** `p_i = p0 + i·(p1−p0)/(N+1)`, i = 1…N. Es liegt keine Linie auf dem Rand, denn der Rand ist schon als Kante sichtbar.
- **Geschlossene Richtung,** die den ganzen Umlauf deckt (Vollzylinder, Kugel u): `p_i = p0 + i·(p1−p0)/N`, i = 0…N−1, also auch an der Naht.

*Eigene Festlegung:* Fusion verteilt ebenfalls gleich über den Parameterbereich, die genaue Formel ist nicht belegt.

Bezeichnungen:
- Eine **U-Isokurve** hat konstantes u und läuft in v.
- Eine **V-Isokurve** hat konstantes v und läuft in u.

Die Isokurve wird an den Randschleifen der Fläche geschnitten:

- Die Linie wird fein abgetastet, mindestens 64 Schritte, angepasst an die Krümmung.
- Jede Stichprobe wird mit `winding_containment` gegen die gecachten `face_polys` geprüft.
- Wechselstellen werden per Bisektion auf 1e-6 der Parameterlänge verfeinert.
- Eine Isokurve kann so in mehrere Stücke zerfallen.
- Punkte am Pol (Kugelpol, Kegelspitze) werden nicht ausgelassen. Die Linie endet dort.

Ergebnis je Fläche: Liste von Polylinien (3D, mm) mit ihrem Richtungskennzeichen U/V und ihren Parameterstücken (für den Kamm).

### Kamm auf Isokurven

- Die Kurve ist `C(t) = S(u(t), v(t))`.
- Krümmung `κ = |C'×C''|/|C'|³`. Die Zähne zeigen vom Krümmungsmittelpunkt weg, also in Richtung `−(C'' − (C''·T)T)`, wie beim Skizzenkamm (`CombSample.out`).
- Stichproben mit |C'| ≈ 0, etwa an einem Pol, werden ausgelassen.
- Ableitungen werden numerisch aus `Surface::point` gebildet: zentrale Differenzen mit relativer Schrittweite 1e-4 der Parameterlänge, einseitig am Stückende. Analytisch geht auch, wenn der Ausführende es einfacher findet.
- Zähne gleich verteilt über die Bogenlänge des Stücks, Anzahl = Dichte.
- Zahnlänge über `comb_teeth` aus `planora_sketch::comb`, die anderen Zähne sind proportional zu κ.
- Die Normierung gilt je Analyse, nicht je Linie, damit Zähne auf verschiedenen Linien und Flächen vergleichbar sind. κ_max ist das größte κ aller Kamm-Stichproben der Analyse. Länge ist die des längsten Stücks der Analyse. Der längste Zahn ist dann `0,15·Länge·Maßstab`.
- Die Länge hängt nicht vom Zoom ab, also wird keine Mindestlänge in Pixeln verwendet (anders als beim Skizzenkamm). So lassen sich fertige Zähne zwischenspeichern.
- Ablauf: Der Hintergrund-Job liefert je Fläche Polylinien und Kamm-Stichproben (Punkt, Richtung, κ). Die Zähne werden je Analyse gebaut, wenn sich Stichproben, Dichte oder Maßstab ändern, und dann gemerkt. Nicht in jedem Bild.
- *Eigene Festlegungen,* weil Fusion hier nichts belegt.
- Die Spitzen bilden zusammen eine Hüllkurve.
- Gerade Stücke (κ ≈ 0) haben Zähne der Länge 0 und zeichnen nichts.

## Befehl „Krümmungskammanalyse“

- Prüfen → „Krümmungskammanalyse …“, unter „Isokurvenanalyse“.
- Fenster „Krümmungskammanalyse“ (EN „Curvature Comb Analysis“), Einstellungsschlüssel `pruefen.kruemmungskamm`. Kein Standard-Kürzel, andockbar.

Eingaben:

1. **Kanten** – mindestens eine Körperkante; Klick wählt oder entfernt sie. Bis zu 1000.
2. **Dichte** 2–100, Vorgabe 20.
3. **Maßstab** 0,01–100, Vorgabe 1.

Weiteres Verhalten:

- Kurvenarten: Linie, Kreis, Ellipse, NURBS. Ableitungen kommen aus `Curve::{tangent, second_derivative}`, der Parameterbereich aus der Kante.
- Zähne und Hülle wie oben.
- Ein Maßstab gilt für alle gewählten Kanten gemeinsam. *Eigene Festlegung:* Sonst wären Übergänge an Stoßstellen nicht vergleichbar.
- Der längste Zahn bezieht sich deshalb auf das größte κ aller gewählten Kanten und auf die Länge der längsten Kante: `0,15·Länge·Maßstab`, ohne Mindestlänge in Pixeln.
- Die Zähne werden je Analyse gemerkt, mit dem Schlüssel `(Revision, Dichte, Maßstab)`.

## Darstellung

- Alle Linien sind 3D-Striche mit Tiefentest über `ViewportCallback::strokes`. Körper verdecken sie. Sie liegen leicht vor der Fläche (`STROKE_DEPTH_BIAS`).
- *Eigene Festlegung zu Farben:*
  - U-Isokurven grün `#3CC864`, V-Isokurven gelb-orange `#F0B43C`.
  - Kammzähne und Hülle in der Farbe des Skizzenkamms.
  - Linienstärke 1,5 px, Kammzähne 1 px, Hülle 1,5 px.
- Ausgeblendete Körper zeigen nichts.
- Bei mehreren sichtbaren Isokurvenanalysen auf derselben Fläche werden alle gezeichnet, ohne Begrenzung auf einen Analyseplatz: Striche brauchen keinen GPU-Analyseplatz.
- Isokurven verdrängen die Färbung anderer Analysen (Zebra, Krümmung usw.) nicht. Beide sind gleichzeitig sichtbar.

## Modell, Datei, Rückgängig

In `planora-feature` kommen neue Arten zu `AnalysisKind`:

- `Isocurve(IsocurveDef { targets: Vec<SurfaceTarget>, uv: IsoUv, count: u8, comb: Option<CombDef> })`. Dabei ist `SurfaceTarget = Body(BodyKey) | Face(FaceRef)` und `IsoUv = Both | U | V`.
- `CurvatureComb(CombAnalysisDef { edges: Vec<EdgeRef>, comb: CombDef })`.
- `CombDef { density: u32, scale: f64 }`.

Je Art gibt es `new()` mit Prüfung, `is_valid()`, `Document::add_*`/`edit_*` mit Rückgängig-Schritt. Namen über `tr!`:
- „Isokurven1“ (EN „Isocurves1“);
- „Krümmungskamm1“ (EN „CurvatureComb1“).

Flächen und Kanten werden über `resolve_face`/`resolve_edge` aufgelöst. Lässt sich ein Ziel nach einer Änderung nicht mehr auflösen:
- Es wird übersprungen. Die übrigen Ziele werden gezeichnet.
- Im Browser zeigt die Analyse ein Warnzeichen mit dem Tooltip „Ziel nicht gefunden“.
- Ist kein Ziel mehr auflösbar, zeichnet sie nichts.

Datei:
- Format 34 (33 gehört auf master dem Verbund-Körper und der Verjüngung), aber nur für Dateien mit einer dieser Analysen. Alle anderen bleiben bei ihrer bisherigen Version und byte-gleich.
- Neue Listen `isokurven` und `kruemmungskaemme` mit `skip_serializing_if` leer, begrenzt durch `MAX_FILE_ANALYSES`.
- Sie werden wie die anderen Arten in der Reihenfolge der IDs zurückgemischt.
- Laden prüft die Bereiche. Ungültige Einträge werden mit einer Warnung im Log verworfen.

Rückgängig-Namen: „Isokurvenanalyse anlegen/bearbeiten“ und „Krümmungskammanalyse anlegen/bearbeiten“.

Im Browser zeigen eigene Zeilensymbole die neuen Analysen. Doppelklick öffnet das Fenster zum Bearbeiten.

## Rechnen im Hintergrund

- Neuer Cache nach dem Muster von `min_radius_cache.rs` mit dem Schlüssel `(BodyKey, bodies_revision)`.
- Der Job rechnet die Isokurven-Polylinien und die Kamm-Abtastwerte für alle gewünschten Flächen dieses Körpers.
- Gewünscht ist, was sichtbare Analysen und die Vorschau anfordern.
- Der Job ist abbrechbar: der Kernel fragt `cancel` je Fläche ab.
- Änderungen an Anzahl, Typ, Dichte oder Maßstab rechnen nur die Polylinien bzw. Zähne der betroffenen Flächen neu. Keine Neuberechnung aller Körper.
- Die Kämme der Kanten-Analyse sind billig und werden im UI-Thread gerechnet, aber nur bei einer Änderung von `(Revision, Dichte, Maßstab)`, nicht in jedem Bild.
- Die Striche selbst entstehen wie alle Striche in jedem Bild aus den gemerkten 3D-Punkten.
- Ein Rechenfehler auf einer Fläche lässt nur diese Fläche aus. Das Log bekommt eine Warnung.

## Kleinigkeiten aus 10g (im selben Zweig)

1. **„Beide“ lädt das Netz zweimal hoch.** Beide Richtungen nutzen denselben hochgeladenen Netzpuffer. Nur die Tiefenkarten unterscheiden sich.
2. **Doppelte Fensterlogik der Dialoge „Entformschräge“ und „Zugänglichkeit“:** Der gemeinsame Teil (Körperliste, Richtungsfeld mit Pfeil, Deckkraft, OK/Abbrechen-Ablauf) wird in ein gemeinsames Modul gezogen. Das Verhalten bleibt gleich, die Tests bleiben grün.
3. **Nach Speichermangel kommt ein neuer Versuch erst bei einer Änderung.**
   - Neu: Ein fehlgeschlagener Versuch wird nach 5 s einmal wiederholt.
   - Schlägt auch der fehl, wird erst wieder bei einer Änderung versucht.
   - Kein Dauerversuch in jedem Bild.
4. **Textur bleibt belegt, solange die 3D-Ansicht nicht gezeichnet wird.** Ist keine Zugänglichkeitsanalyse mehr sichtbar, wird die Tiefenkarten-Textur beim nächsten `prepare` freigegeben. Wird die Ansicht gar nicht gezeichnet (anderer Tab), gibt der Tabwechsel sie frei.

Die übrigen offenen Punkte aus 10a bis 10g folgen in einem eigenen Entwurf „TP 10 Abschluss“ nach dem Merge von 10h.

## Ziele, Nicht-Ziele, Anti-Ziele

**Ziele:**
- Verhalten und Eingaben wie Fusion.
- Genaue Linien auf allen Flächenarten (Ebene, Zylinder, Kegel, Kugel, Torus, NURBS), auch auf beschnittenen Flächen und Flächen mit Löchern.
- Flüssige Ansicht.

**Nicht-Ziele:**
- Kamm auf Skizzenkurven (gibt es schon).
- Isokurven auf Netzkörpern (STL ohne Flächen): Sie werden in der Auswahl abgelehnt, mit dem Hinweis „Nur für Körper mit Flächen“.
- Analysen in der Plug-in-Schnittstelle.

**Anti-Ziele:**
- Die Ansicht ruckelt beim Drehen, weil im UI-Thread gerechnet wird.
- Linien laufen über den Flächenrand hinaus oder durch Löcher.
- Eine ungültige Kante lässt die ganze Analyse verschwinden.

## Prüfung

Kernel-Tests:
- Zylinder mit r 10: V-Isokurve ist ein Kreis mit κ = 0,1; U-Isokurve ist gerade mit κ = 0.
- Kugel: Linien enden an den Polen ohne NaN.
- Ebene mit rundem Loch: Linien durch das Loch zerfallen in zwei Stücke, und die Enden liegen auf dem Lochrand (Abstand < 1e-6·Größe).
- Torus und NURBS-Fläche: Punkte liegen auf der Fläche.
- Anzahl der Linien bei offenen und geschlossenen Richtungen nach den Formeln oben.

Kamm-Tests:
- Kreis mit r 5: alle Zähne gleich lang und vom Mittelpunkt weg.
- Linie: keine Zähne.
- Ellipse: längster Zahn an der Hauptscheitelstelle.

Datei-Tests:
- Hin und zurück für beide Arten.
- Alte Dateien bleiben byte-gleich.
- Ungültige Werte werden verworfen.

Dazu App-Tests für Fenster, Auswahl (Fläche gegen Körper), Rückgängig, Browser-Zeile, Vorschau und Abbrechen.

Abschließend: Handtest bei 1920x1080 nach Go, Windows und WSL voll, kein CI.

## Dem Ausführenden überlassen

- Analytische oder numerische Ableitungen.
- Genaue Abtastdichte, solange die Linie auf 0,01 mm bzw. 0,5 px genau ist.
- Symbolbilder der Menüeinträge, aus vorhandenen Bausteinen.
- Wie der gemeinsame Dialogteil aus 10g aufgeteilt wird.
