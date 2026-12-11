# Querschnittanalyse (Teilprojekt 10c) – Entwurf

Stand 2026-12-05, Zweig `feature/querschnitt`. Gehört zu Teilprojekt 10 „Prüfen und Material“
(Vault: „Teilprojekte Prüfen und Messen“, Schritt 10c). Vorbild ist Fusion, Prüfen →
Querschnittanalyse (Section Analysis); Verhalten wie dort, Abweichungen sind unten als
**Annahme** markiert.

## Warum

Dennis will in Modelle hineinsehen können: Wandstärken, innere Bohrungen, Hohlräume und
Baugruppen im Schnitt prüfen, ohne das Modell zu ändern. Der Schnitt soll beim Ziehen sofort
folgen wie in Fusion. Dazu sollen die Schnittkanten genau sein, damit man auf ihnen messen kann
(Wandstärke im Schnitt messen). Der Schritt legt außerdem den allgemeinen Ordner „Analyse“ an, auf
dem 10e bis 10h aufbauen.

## Ziele

- Befehl **Prüfen → Querschnittanalyse …** mit Dialog wie Fusion.
- Schnitt durch alle sichtbaren Körper, eine Seite ausgeblendet, Schnittflächen gefüllt
  (Farbe, Schraffur), flüssig beim Ziehen.
- Genaue Schnittkonturen aus dem Kernel, im Hintergrund nach dem Loslassen gerechnet, messbar mit
  „Messen“ (I).
- Analysen im Ordner „Analyse“ des Browsers: Auge, Bearbeiten, Umbenennen, Löschen, gespeichert
  in der Datei.

## Nicht-Ziele

- Mehrere Schnittebenen gleichzeitig zu einem Schnitt verbinden (Viertelschnitt).
- Schnittfarbe „aus Komponente“: Komponenten gibt es erst mit TP 17; bis dahin heißt die Wahl
  „aus Körper“ (Körperfarbe nach dem Vorrang des Erscheinungsbilds).
- Wahl des Schraffurmusters (Fusion bietet sie hier auch nicht).
- Schnitt in Zeichnungen, Exporten (STEP, STL, Bild) oder Rendern; diese sehen das ganze Modell.
- Flächenanalysen (Zebra usw.): 10e ff.

## Anti-Ziele (wäre ein Fehlschlag, auch wenn es läuft)

- Der Schnitt ruckelt oder hängt beim Ziehen, weil der Kernel im Vordergrund rechnet.
- Die Analyse ändert das Modell, die Masse, Exporte oder den Rückgängig-Verlauf des Modells.
- Alte Dateien ohne Querschnitt ändern sich beim Speichern.
- Eine falsche „genaue“ Kontur wird angezeigt (lieber keine Kontur mit Hinweis).

## Wege (gewählt: C)

- **A – nur Grafikkarte:** Ausblenden und Füllen auf der GPU (Stencil). Flüssig, jeder Körper,
  aber Schnittkanten nur gezeichnet, nicht messbar.
- **B – nur Kernel:** jeden Körper boolesch zerschneiden. Exakt, aber bei jeder Bewegung volle
  Neuberechnung; ruckelt und kann scheitern. Verworfen.
- **C – Mischung (Dennis, 2026-12-05):** A für das Bild beim Ziehen; nach dem Loslassen rechnet
  der Kernel im Hintergrund die genauen Konturen (`section_by_plane`) und legt sie als messbare
  Kanten und Flächen über die Füllung. Mehr Arbeit, dafür flüssig und messbar.

## Bedienung

### Befehl und Dialog

- Menü **Prüfen**: neuer Eintrag „Querschnittanalyse …“ unter „Messen …“, vor „Schwerpunkt …“.
  Keine Standardtaste (Fusion hat keine), in den Einstellungen belegbar.
- Dialog (andockbar, eigener `dock_key`), Felder in dieser Reihenfolge:
  1. **Ebene:** Auswahlfeld wie in den Ebenen-Dialogen (`SlotKind::Base`, `PickFilter::BASES`):
     Grundebene, Konstruktionsebene oder ebene Fläche. Vorauswahl übernimmt eine passende
     Auswahl beim Öffnen, wie bei den anderen Befehlen.
  2. **Abstand** (Länge, Standard 0): Verschiebung entlang der Ebenennormale. Griff: Pfeil
     (`GripShape::Distance`).
  3. **Winkel** (Grad, Standard 0, −180…180): Drehung um eine Achse in der Ebene durch den
     Drehpunkt. Griff: Drehbogen (`GripShape::Angle`). **Drehpunkt** (Handtest-Korrektur
     2026-12-06, wie Fusion): bei einer ebenen Fläche ihre Mitte (Mitte des Hüllquaders der
     Fläche im Netz mit fester Sehnentoleranz, senkrecht in die Ebene gelegt; dieselbe
     Hüllquader-Regel wie die Mitte des Ebenen-Rechtecks, das aber am Anzeigenetz misst, so dass
     beide bei rundem Rand um die Sehnenabweichung abweichen können), bei Grund- und
     Konstruktionsebenen der Ebenenursprung;
     jeweils um den Abstand verschoben. Pfeil und Drehbogen stehen beide an diesem Punkt
     (`planora_feature::section_base_frame`). **Annahme (Claude):** Die Drehachse
     folgt einer festen Regel, nicht dem Flächenrahmen des Kernels (der sich beim Neuberechnen
     ändern kann): Projektion der Welt-X-Achse in die Ebene, bei weniger als 10° Abstand zur
     Normale die der Welt-Y-Achse; positiver Winkel nach der Rechte-Hand-Regel um diese Achse.
     Bei Grundebenen ergibt das XY→X, XZ→X, YZ→Y. Die Regel gehört zum Dateiformat.
  4. **Umkehren** (Knopf): wechselt die sichtbare Seite.
  5. **Schnittfarbe:** „Aus Körper“ (Standard) oder „Eigene“.
  6. **Farbe** (nur bei „Eigene“): Farbwähler wie im Erscheinungsbild, Standard Hellgrau.
  7. **Schraffur zeigen** (Häkchen, Standard an).
- Vorschau sofort beim Wählen der Ebene, beim Ziehen und bei jeder Feldänderung.
- **OK** legt die Analyse an (ein Rückgängig-Schritt „Querschnittanalyse anlegen“), **Abbrechen**
  oder Esc verwirft alles ohne Rest (Esc zuerst an Griffe und Farbwähler, wie bei den anderen
  Dialogen).
- Name im Browser: „Querschnitt1“, „Querschnitt2“ … (Zähler wie beim Schwerpunkt).

### Browser

- Ordner **Analyse** (gibt es seit 10b) zeigt Schwerpunkte und Querschnitte gemischt in
  Anlege-Reihenfolge, eigenes Symbol je Art.
- Auge je Eintrag und am Ordner; Klick wählt, Doppelklick öffnet „Bearbeiten“, Rechtsklick:
  Bearbeiten, Umbenennen, Löschen, Ein-/Ausblenden.
- **Annahme:** Höchstens **ein** Querschnitt ist gleichzeitig sichtbar. Einblenden eines
  Querschnitts blendet die anderen aus (ein Rückgängig-Schritt). Die Fusion-Hilfe sagt nur, dass
  man über die Sichtbarkeit zwischen mehreren wechselt. Schwerpunkte sind davon unabhängig.
  Das Auge am Ordner blendet beim Einblenden alle Schwerpunkte und genau einen Querschnitt ein:
  den schon sichtbaren, sonst den zuletzt sichtbaren, sonst den neuesten (ein Rückgängig-Schritt;
  Handtest-Korrektur 2026-12-06, ersetzt Ruling K2). Ausblenden blendet alles aus.
- Eigenschaften-Feld bei gewähltem Querschnitt: Name, Ebene (bei ungültigem Bezug mit Hinweis),
  Abstand, Winkel, Umkehren, Schnittfarbe, Schraffur (keine Schwerpunkt-Felder).
- Wird die Bezugsebene ungültig (Fläche weg, Konstruktionsebene gelöscht), bleibt die Analyse
  erhalten, wird im Browser mit Warnsymbol und Hinweis gezeigt und schneidet nicht. Bearbeiten
  erlaubt eine neue Ebene.
- In alten Versionen (Versionsansicht) nur ansehen wie beim Erscheinungsbild: Auge geht,
  Bearbeiten/Löschen gesperrt.
- **Annahme (Claude):** Ein Querschnitt steht nicht in der Zeitleiste. Seine Ebene wird am
  aktuellen Stand aufgelöst, also bei zurückgesetztem Marker am Modell an der Markerposition,
  genau wie andere Bezüge dort. Ist die Bezugsfläche dort nicht vorhanden, gilt er als ungültig;
  liegt sie dort anders, schneidet er an dieser Lage. Der Schlüssel der Hintergrundrechnung
  enthält deshalb den Modellstand an der Markerposition; Marker verschieben rechnet neu.

### Anzeige

- **Ebene auf einer Fläche, Abstand 0 (Annahme Claude, wie das Fusion-Bild):** Die Normale einer
  gewählten Fläche zeigt aus dem Körper; ausgeblendet wird die Normalenseite, also zunächst nur
  Luft, und der Körper sieht unverändert aus. Erst Ziehen des Pfeils in den Körper (negativer
  Abstand) oder Umkehren zeigt einen Schnitt. Flächen, die ganz in der Schnittebene liegen,
  liefern weder Füllung noch Kontur (keine Flimmerfläche, keine Randkontur als „Schnitt“); die
  GPU-Ebene liegt dafür um die vorhandene Slice-Toleranz in die ausgeblendete Seite versetzt.
- Ausgeblendet wird die Seite in Richtung der Ebenennormale (nach Umkehren die andere). Gilt für
  alle Körper, ihre Kanten und Netzkörper; Skizzen, Konstruktionsgeometrie, Ursprung und
  Analysesymbole werden **nicht** geschnitten. **Annahme**, entspricht dem Fusion-Bild.
- Schnittflächen gefüllt in Körperfarbe (bei „Aus Körper“, etwas abgedunkelt, damit Schnitt und
  Außenfläche unterscheidbar sind) oder der eigenen Farbe, unbeleuchtet.
- Schraffur: Linien unter 45° in Bildschirmabstand 8 px, dunkler als die Füllung. **Annahme:**
  fester Bildschirmabstand, damit sie bei jedem Zoom lesbar bleibt.
- Genaue Konturen: dunkle Linien in Kantenstärke, sobald der Hintergrundjob fertig ist; während
  des Ziehens und bis zum Ergebnis fehlen sie (kein Flackern alter Konturen an falscher Stelle).
- Gleichzeitig zum Skizzen-„Slice“: Beide Ebenen schneiden (Schnittmenge des Sichtbaren).
- Ausgeblendete Teile sind nicht anklickbar (Auswahl, Vorauswahl, Messen), wie beim Slice.
- **Annahme (Claude), wie Fusion:** Ein sichtbarer Querschnitt wirkt überall, auch während
  anderer Befehle (Skizze auf einer Fläche, Vorschau von Extrudieren usw.). Dafür kommt die Ebene
  in den gemeinsamen Zeichen- und Pick-Weg der Ansicht, nicht in einzelne Befehle; Vorschaukörper
  der Befehle werden mitgeschnitten.

### Messen auf dem Schnitt

- Konturkanten sind wählbar wie Körperkanten: Länge, Abstand, Winkel, Radius bei Kreisbögen.
- Jede gefüllte Schnittregion (eine Kontur samt Löchern je Körper) ist wählbar wie eine ebene
  Fläche: Fläche, Umfang, Abstand.
- Ohne genaue Kontur (Job läuft oder Körper nicht rechenbar) ist der Schnitt nicht wählbar; ein
  Klick trifft dann nichts.
- Gewählte Schnittelemente sind keine Modellelemente: Sie gehen nicht in andere Befehle, nur in
  „Messen“ (Korrektur TP 10 Abschluss: Messwerte stehen nur im Fenster „Messen“).

## Technik

### Daten (`planora-feature`)

- Der Analyseteil wird allgemein: Liste von `Analysis { id, name, visible, kind }` mit
  `kind: AnalysisKind::{CenterOfMass { bodies }, Section(SectionDef)}` und **einem** gemeinsamen
  Zähler für Kennungen. Die bisherige Schwerpunkt-Schnittstelle bleibt nach außen gleich
  (Wrapper), damit 10b-Code und Tests unverändert laufen.
- `SectionDef { base: PlaneBase, offset_mm: f64, angle_deg: f64, flipped: bool,
  color: SectionColor::{FromBody, Custom([u8; 3])}, hatch: bool }`.
- Prüfung wie bei `check_materials`: endliche Zahlen, Winkel im Bereich, Grenzen wie
  `MAX_ANALYSES`.
- Analysen bleiben Anmerkungen: Sie erhöhen `edit_count`, nicht `model_edit_count`.

### Datei (`planora-project`)

- **Format 29**, nur geschrieben, wenn mindestens ein Querschnitt existiert; sonst bleibt alles
  wie bisher (alte Dateien byteweise gleich, Dateien nur mit Schwerpunkt bleiben auf ihrer
  Fassung).
- Neue Liste `querschnitte` mit `{ kennung, name, aus, ebene, abstand, winkel, umgekehrt, farbe,
  schraffur }`; `ebene` im vorhandenen Format für Ebenen-Bezüge. Gemeinsamer Zähler wird
  geschrieben, damit Kennungen über beide Arten eindeutig bleiben.
- Ältere Programme lehnen Format 29 mit der üblichen Meldung ab.

### Bild (`planora-render`)

- Schnittebene als Uniform mit vom Nutzer festgelegter Seite (Variante von `slice_plane` ohne
  Umdrehen zur Kamera), zusätzlich zum Skizzen-Slice; Verwerfen im Flächen- und Linien-Shader.
- Füllung per Stencil je geschnittenem Körper: Rückseiten des geschnittenen Körpers zählen im
  Stencil, danach ein Ebenen-Rechteck mit Stenciltest in der Schnittfarbe samt Schraffur im
  Fragment-Shader. Nur Körper, deren Hüllquader die Ebene trifft, kosten einen Durchgang.
- Voraussetzung geschlossene Netze; offene Netzkörper (STL mit Löchern) können Fehlfüllungen
  zeigen. **Annahme:** hingenommen, Netzkörper werden nur ausgeblendet, nicht gefüllt.
- CPU-Gegenstück für Picking (`slice_cuts`) bekommt die Ebene ebenfalls.

### Genaue Konturen (Kernel, Hintergrund)

- Nach Loslassen eines Griffs, nach Feldänderung (kurz entprellt), beim Einblenden und nach jeder
  Modelländerung: Hintergrundjob über den vorhandenen Job-Weg; je geschnittenem Körper
  `planora_kernel::boolean::section::section_by_plane` und Zusammensetzen der Stücke zu
  geschlossenen Konturen mit Löchern (Regionen).
- Veraltete Ergebnisse werden verworfen (Schlüssel aus Ebene, Modellstand, Körper).
- Körper mit Freiformflächen auf der Ebene (`SectionError::Freeform`) oder anderem Fehler: keine
  Kontur, Füllung bleibt; Dialog und Tooltip im Browser zeigen „Genaue Kontur für N Körper nicht
  verfügbar“.
- Ergebnis im App-Zustand (wie `com_view`), nicht im Dokument.

### App

- Neuer Dialog `section_analysis.rs` nach dem Muster von `center_of_mass.rs`; Griffe aus
  `plane_grip.rs`; Ebenenwahl aus `plane_dialog.rs`.
- Browser-Aktionen für Analysen werden auf die allgemeine Kennung umgestellt.
- Rückgängig-Schritte: anlegen, bearbeiten, umbenennen, ein-/ausblenden, löschen (eigene Texte).
- Neue Texte nur über `tr!`, Deutsch und Englisch.
- Messen: neue Ziele „Schnittkante“ und „Schnittfläche“ in `planora-measure`.

## Prüfung

- Tests: Datenmodell und Grenzen, Format 29 hin und zurück, alte Dateien byteweise gleich,
  Schwerpunkt-Tests unverändert grün, Konturen für Quader, Zylinder mit Bohrung, schräge Ebene,
  Kegel, Freiform-Fall ohne Kontur, Verwerfen veralteter Jobs, Picking ignoriert ausgeblendete
  Seite, Messen auf Schnittkante (Wandstärke eines Rohrs).
- Leistung: Ziehen ohne Kernelarbeit im Bild-Takt; Test, dass während des Ziehens kein Job
  startet.
- Handtest (nach Go) bei 1920×1080: Quader mit Bohrung, Rohr, mehrere Körper, Umkehren, Farbe,
  Schraffur, Messen der Wandstärke, Speichern und Laden, ungültige Bezugsfläche.

## Dem Bauenden überlassen

- Aufteilung in Tasks, Shader-Details, Entprellzeit, Abdunkelung der Körperfarbe, Symbole.
- Wie die Stücke aus `section_by_plane` zu Regionen zusammengesetzt werden.
