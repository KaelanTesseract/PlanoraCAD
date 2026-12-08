# 10f Krümmungskarte und Minimalradius – Entwurf

Zweig `feature/kruemmung`, Worktree `D:\Testumgebung\PlanoraCAD-kruemmung`. Stand: von Dennis im Grundsatz freigegeben („passt“, 2026-12-07), Entwurf zur Freigabe.

## Absicht

PlanoraCAD bekommt die zwei Krümmungsanalysen aus Fusion: „Krümmungskarte“ und „Minimalradius“. Beide färben die echten Flächen eines Körpers nach ihrer Krümmung ein. Die Krümmungskarte zeigt, wie eine Fläche gewölbt ist (kugelig, flach, sattelförmig). Der Minimalradius zeigt, wo eine Fläche enger gekrümmt ist als ein Fräser mit gegebenem Radius fahren kann, und nennt den kleinsten Radius des Körpers. Verhalten wie in Fusion. Grundlage ist 10e: dieselbe Analyse-Pipeline, dieselbe exakte Flächenauswertung je Pixel, derselbe Ordner „Analyse“.

## Weg (Dennis, 2026-12-07): Weg C wie in 10e

Die GPU berechnet je Pixel die exakten Hauptkrümmungen aus der echten Fläche, für alle Flächenarten einschließlich NURBS. Eine Schätzung aus dem Netz (Krümmung je Netzpunkt) wäre billiger, ist aber gerade an kleinen Radien und Übergängen ungenau, also dort, wo die Analyse etwas sagen soll. Darum verworfen.

## Ziele

### Befehl „Krümmungskarte“
- Prüfen → „Krümmungskarte …“, Fenster „Krümmungskarte“ (englisch „Curvature Map“), Einstellungsschlüssel `pruefen.kruemmung`, ohne Standardtaste.
- Eingaben in dieser Reihenfolge:
  - Körper: mindestens einer, Auswahl wie bei Zebra.
  - Art: „Gauß“ (Vorgabe), „Hauptkrümmung Minimum“, „Hauptkrümmung Maximum“.
  - Nur bei Gauß: Darstellung „Glatt“ (Vorgabe) oder „Bänder“; Skala 0–100 (Vorgabe 50).
  - Nur bei Hauptkrümmung Minimum: „Höchstgrenze“, eine Krümmung in 1/mm (Vorgabe 0,1, also Radius 10 mm), größer als 0.
  - Nur bei Hauptkrümmung Maximum: „Mindestgrenze“, Krümmung in 1/mm (Vorgabe 0,1), größer als 0.
  - Deckkraft 0–100 % (Vorgabe 100), „Hohe Qualität“ (Vorgabe aus).
  - Knöpfe OK und Abbrechen. Vorschau, solange das Fenster offen ist; Abbrechen verwirft alles.
- Werte in 1/mm werden in der Einheit des Dokuments angezeigt (1/cm, 1/in usw.), gespeichert in 1/mm.

### Befehl „Minimalradius“
- Prüfen → „Minimalradius …“, Fenster „Minimalradius“ (englisch „Minimum Radius“), Einstellungsschlüssel `pruefen.minimalradius`, ohne Standardtaste.
- Eingaben:
  - Körper: mindestens einer.
  - „Größter Werkzeugradius“ in mm (Vorgabe 25), größer als 0.
  - „Minimalradius“ in mm (Vorgabe 1), größer als 0 und höchstens der größte Werkzeugradius.
  - Deckkraft 0–100 % (Vorgabe 100).
  - „Scharfe Kanten“ (Vorgabe aus): nicht tangentiale Kanten der Körper werden rot nachgezeichnet.
  - Nur lesbar: „Kleinster Radius“ des gewählten Körpers, z. B. „0,8 mm“; „–“, wenn alle Flächen eben sind. Während der Berechnung „wird berechnet …“.
  - Knöpfe OK und Abbrechen, Vorschau wie oben.
- „Kleinster Radius“ steht auch in den Eigenschaften, wenn die Analyse im Baum gewählt ist.

### Gemeinsam (wie 10e)
- OK legt im Ordner „Analyse“ „Krümmung1“, „Krümmung2“ … bzw. „Minimalradius1“ … an, je ein Rückgängig-Schritt mit eigenem Text. Bearbeiten per Doppelklick oder Rechtsklick → Bearbeiten, dazu Umbenennen, Löschen, Auge.
- Mehrere Analysen dürfen gleichzeitig sichtbar sein, auch verschiedener Arten. Liegt ein Körper in mehreren sichtbaren Analysen, zeigt er die zuletzt angelegte (Regel aus 10e, gilt jetzt über alle Analysearten mit Flächenfarbe). Entschieden wird wie in 10e je Körper auf der CPU (`zebra.rs`-Zuordnung, verallgemeinert), nicht je Pixel. Höchstens 32 gleichzeitig gezeichnete Analysen, gemeinsam mit Zebra.
- Gelöschter oder zurückgerollter Körper: Die Analyse bleibt, zeigt ihn nicht. Kein Körper mehr da: Zeile rot mit Warnsymbol, wie Zebra.
- Dateiformat 31. Gespeichert werden alle Eingaben, Name und Sichtbarkeit. Dateien bis Format 30 laden unverändert.
- Keine Färbung in Zeichnungen, Export und Vorschaubildern.
- Querschnitt und Krümmungsanalysen wirken zusammen wie Querschnitt und Zebra.

## Krümmung je Pixel

- Die Flächenauswertung aus 10e (`surface_eval.wgsl`) wird um zweite Ableitungen erweitert: geschlossene Formeln für Ebene, Zylinder, Kegel, Kugel, Torus; für NURBS rationaler de Boor bis zur zweiten Ableitung.
- Aus erster und zweiter Grundform folgen Gauß-Krümmung K, mittlere Krümmung H und die Hauptkrümmungen k1 ≥ k2. Vorzeichen bezogen auf die nach außen zeigende Flächennormale (mit `same_sense`): nach außen gewölbt (konvex, z. B. Kugel von außen) ist positiv.
- Der Punkt wird wie in 10e mit zwei Newton-Schritten auf die Fläche gezogen.
- Rückfall, wenn die Auswertung entartet (Pol, Spitze, NaN): Das Pixel wird grau (neutral) gezeichnet und der Fall einmal je Geometriestand protokolliert. Grenzen dafür legt der Plan fest.
- Ohne Speicherpuffer im Fragment-Shader (GL) gibt es keine Krümmung aus dem Netz: Die Fläche wird grau gezeichnet und das Fenster zeigt „Diese Grafikkarte unterstützt die Krümmungsanalyse nicht.“ Das gilt für beide Analysen mit demselben Text. Der „Kleinste Radius“ wird trotzdem angezeigt, weil er auf der CPU entsteht. Ein Netz-Rückfall wie bei Zebra wäre für Krümmung zu falsch.
- Reine Netzkörper (`MeshBody`) haben keine Flächengleichung: grau, mit Hinweis im Fenster.

### Farben der Krümmungskarte
- Gauß: Bezugslänge L = Raumdiagonale der Hüllbox der Körper dieser Analyse (nur dieser), neu berechnet, sobald sich die Körperauswahl oder ihre Geometrie ändert. g = K · L² · 10^((Skala − 50) / 25). c = (2/π) · atan(g), also −1 … +1. Farbverlauf: c = 0 grün; zu +1 über gelb, orange nach rot; zu −1 über blau, indigo nach violett. „Bänder“: c auf 7 gleich breite Stufen gerundet (rot, orange, gelb, grün, blau, indigo, violett), harte Grenzen.
- Hauptkrümmung Minimum: Wert a = kleinerer Betrag der beiden Hauptkrümmungen. Verlauf grün (a = 0) über gelb (a = Grenze/2) nach rot (a ≥ Höchstgrenze).
- Hauptkrümmung Maximum: Wert a = größerer Betrag der Hauptkrümmungen. Derselbe Verlauf mit der Mindestgrenze.
- Deckkraft mischt beleuchtete Körperfarbe und Analysefarbe wie bei Zebra. Die Analysefarbe selbst wird leicht beleuchtet (wie die Körperfarbe), damit die Form lesbar bleibt.
- Hohe Qualität: 4 Unterpunkte je Pixel wie bei Zebra, gemittelt.

### Farben des Minimalradius
- R = 1 / (größerer Betrag der Hauptkrümmungen); eben: R = ∞.
- R < Minimalradius: rot. Minimalradius ≤ R < größter Werkzeugradius: gelb. Sonst grün.
- Gezählt werden konvexe und konkave Stellen gleich (wie Fusion: „engere Krümmung als der Minimalradius“).
- „Scharfe Kanten“: Kanten, an denen die Normalen der beiden Nachbarflächen um mehr als `CHAIN_ANGLE` (0,5°, `planora-kernel/src/blend/chain.rs`) abweichen, geprüft an mehreren Punkten der Kante im Kernel, werden als rote Linien gezeichnet, auf dieselbe Art und mit derselben Tiefenprüfung wie die normalen Körperkanten. Sie gehen nicht in den kleinsten Radius ein und färben keine Flächen.
- Eben (R = ∞) ist grün; im Feld „Kleinster Radius“ steht dann „–“.

## Kleinster Radius (Kernel, CPU)

- Neu im Kernel: `Surface::curvature(u, v) -> Curvature { k1, k2, d1, d2, gauss, mean }` für alle Flächenarten, NURBS über `planora-math` mit zweiten Ableitungen.
- Kleinster Radius eines Körpers = Minimum von 1/|k1| bzw. 1/|k2| über alle Flächen, nur innerhalb der begrenzten Fläche:
  - Ebene: keiner. Zylinder: Radius. Kugel: Radius. Torus: Minimum von kleinem Radius und dem Radius der zweiten Hauptkrümmung innerhalb der Fläche, geschlossen berechnet. Kegel: analytisch. Der Krümmungsradius wächst linear entlang der Achse, also liegt das Minimum auf dem Rand der Fläche; es wird aus der Kantengeometrie bestimmt (Kanten abgetastet und verfeinert), nicht aus Netzpunkten.
  - NURBS: Startwerte aus den Netzpunkten (u, v) der Fläche und einem regelmäßigen Raster in ihrem Parameterbereich (nur Punkte innerhalb der Fläche), danach Verfeinerung auf |k| je Startwert. Ein Ergebnis zählt, wenn es innerhalb der Fläche liegt (Prüfung mit der Kernel-Toleranz); fällt die Verfeinerung aus der Fläche, zählt der beste Punkt auf dem Weg dorthin. Eine beweisbare globale Schranke ist nicht verlangt.
- Rechnet im Hintergrund wie die genauen Konturen in 10c, abbrechbar, Ergebnis zwischengespeichert je Geometriestand.

## Nicht-Ziele
- Keine Legende mit Zahlen (Fusion hat keine).
- Keine Krümmung von Kanten oder Kurven, kein Krümmungskamm an Flächen (10h).
- Keine Auswahl einzelner Flächen; Komponenten erst mit TP 17.
- Kein Plugin-Zugriff (Plugin-API 1.0 eingefroren), Eintrag in `docs/superpowers/offene-punkte.md`.

## Anti-Ziele
- Keine Flecken, Streifen oder Facetten auf Flächen mit gleichmäßiger Krümmung (Kugel muss einfarbig sein, Zylinder in Gauß grün).
- Kein spürbares Ruckeln bei normalen Modellen ohne „Hohe Qualität“.
- Nicht analysierte Körper sehen aus wie vorher.
- Der angezeigte kleinste Radius ist nie größer als ein fein abgetasteter Vergleichswert (lieber zu klein gemeldet als ein Fräser, der nicht passt).

## Rahmen
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Deutsche Kommentare, englische Log- und assert-Texte.
- Neue Abhängigkeiten nur mit `cargo deny check`. Kein Autodesk-Material.
- Oberfläche bei 1920x1080 geprüft.
- Volltests lokal unter Windows und WSL, kein CI vor dem Merge.

## Tests (Pflicht)
- Kernel: `Surface::curvature` gegen geschlossene Werte für Ebene, Zylinder, Kegel, Kugel, Torus (außen und innen), umgedrehte Flächen (Vorzeichen) und einen gewichteten NURBS (Kugelstück als rationaler NURBS: k1 = k2 = 1/R). Grenze relativ 1e-9.
- GPU-Rechenprüfung wie in 10e: Krümmung je Pixel gegen `Surface::curvature` für alle sechs Arten, relativ 1e-3 (f32). Läuft unter Windows; ohne GPU nur mit `PLANORA_NO_GPU=1` übersprungen.
- Farbfunktionen (Gauß glatt und Bänder, Hauptkrümmungen, Minimalradius) als WGSL-Rechenprüfung mit festen Eingaben, wie die Streifentests in 10e.
- Kleinster Radius: Quader mit Verrundung r 2 → 2 mm; Torus R 20 r 5 → 5 mm; Kegelstumpf; NURBS aus `rational_bspline.step` gegen einen feinen Abtastwert (nie größer als dieser); nur Ebenen → „–“.
- Dokument, Rückgängig, Format 31/30, Fenster-Eingabegrenzen, Baumzeile und rote Zeile wie bei Zebra.

## Festlegungen von Claude (zum Gegenlesen)
- Vorgaben: Gauß, Glatt, Skala 50, Grenzen 0,1 1/mm, Minimalradius 1 mm, größter Werkzeugradius 25 mm, Deckkraft 100 %, Hohe Qualität aus. Fusion nennt keine Vorgaben.
- Gauß-Skala über die Bezugslänge der Körpergröße, damit die Farben unabhängig von Einheit und Größe sind.
- Hauptkrümmungen nach Betrag, Verlauf grün → gelb → rot bis zur Grenze; die Fusion-Hilfe sagt nur „grün erfüllt, rot überschreitet“.
- Minimalradius mit drei Farben (rot, gelb, grün) über Minimalradius und größten Werkzeugradius; die Fusion-Hilfe nennt die Farben nicht.
- Scharfe Kanten als rote Linien, nicht im kleinsten Radius.
- Kein Netz-Rückfall für Krümmung; grau mit Hinweis, für beide Analysen.
- Scharfe Kanten über `CHAIN_ANGLE` (0,5°), gezeichnet wie Körperkanten.
- Kleinster Radius beim Kegel analytisch über den Flächenrand, bei NURBS über Raster und Verfeinerung ohne beweisbare Schranke.
- Hauptkrümmung Minimum/Maximum heißt: kleinerer/größerer Betrag, nicht k2/k1 mit Vorzeichen.

## Dem Plan überlassen
Aufteilung in Tasks, Namen der Typen, Speicherlayout der Parameter, Grenzen für entartete Stellen, Wahl des Verfeinerungsverfahrens für NURBS. Umsetzung subagent-gesteuert mit Prüfung nach jedem Task.
