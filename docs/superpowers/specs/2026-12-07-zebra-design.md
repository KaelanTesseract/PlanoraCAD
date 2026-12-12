# 10e Flächenanalyse-Grundlage und Zebra – Entwurf

Stand: 2026-12-07. Teilprojekt 10e aus „Teilprojekte Prüfen und Messen“ (Vault). Zweig `feature/zebra`, Worktree `D:\Testumgebung\PlanoraCAD-zebra`.

## Absicht

Dennis will sehen, wie sauber Flächen ineinander übergehen, bevor er Teile fertigt. Die Zebra-Analyse zeigt das mit Spiegelstreifen:
- Springen die Streifen an einer Kante, hat sie einen Knick (G0).
- Laufen sie durch, aber mit Ecke, ist der Übergang nur tangential (G1).
- Laufen sie weich weiter, ist er krümmungsstetig (G2).

Der Befehl soll sich **genau wie „Zebra-Analyse“ in Autodesk Fusion** verhalten.

Zugleich entsteht der **gemeinsame Darstellungsweg für Flächenanalysen**. Krümmungskarte und Minimalradius (10f), Entformschräge und Zugänglichkeit (10g) sowie Isokurven (10h) bauen darauf auf.

## Entscheidung zum Weg (Dennis, 2026-12-07): Weg C, exakt je Pixel

Die Streifen hängen an der Flächennormale. Die Anzeige kennt die Normale heute nur an den Netzpunkten (Sehnenfehler 0,05 mm) und mittelt dazwischen. Gerade bei der G2-Prüfung täuscht das Wellen vor. Darum rechnet die Grafikkarte die Normale **für jedes Pixel aus der exakten Fläche** aus.

| Weg | Inhalt | Warum nicht / warum |
|---|---|---|
| A | Vorhandenes Netz, Streifen aus gemittelten Normalen | Täuscht Wellen vor, verfehlt den Zweck |
| B | Analysierte Körper zusätzlich nach Normalenwinkel feiner vernetzen | Gut testbar, bleibt aber eine Näherung |
| **C** | **Fläche je Pixel auf der GPU auswerten (alle Flächenarten, auch NURBS)** | **Gewählt: genau, wie ein CAD-Werkzeug es braucht. Grundlage für 10f–10h.** |

## Ziele

- **Befehl:** Prüfen → **Zebra-Analyse** öffnet das Fenster „Zebra-Analyse“ (englisch: „Zebra Analysis“). Tastenkürzel wie Fusion ohne Vorgabe, in den Einstellungen belegbar (`pruefen.zebra`).
- **Eingaben wie Fusion:**
  - **Körper:** Auswahl, mindestens einer. Ausgewählte Körper werden beim Öffnen übernommen. Weitere kommen per Klick in der Ansicht oder im Browser dazu, ein zweiter Klick nimmt sie heraus. Jede Zeile hat „Entfernen“.
  - **Richtung:** Senkrecht (Vorgabe) oder Waagerecht.
  - **Wiederholungen:** ganze Zahl 1–100, Vorgabe 20.
  - **Deckkraft:** 0–100 %, Vorgabe 100.
  - **Streifen fixieren:** Ankreuzfeld, Vorgabe aus.
  - **Hohe Qualität:** Ankreuzfeld, Vorgabe aus.
  - Knöpfe „OK“ und „Abbrechen“.
- **Vorschau:** Solange das Fenster offen ist, zeigt die Ansicht die Streifen schon mit den aktuellen Werten. „Abbrechen“ verwirft alles.
- **Ordner „Analyse“:** „OK“ legt einen Eintrag „Zebra1“, „Zebra2“ … an, mit einem Rückgängig-Schritt.
  - Jeder Eintrag hat ein Auge, lässt sich umbenennen, löschen und per Doppelklick oder Rechtsklick → Bearbeiten bearbeiten. Dabei öffnet sich das Fenster mit den gespeicherten Werten, „OK“ ersetzt sie in einem Rückgängig-Schritt.
  - Die Ordner-, Auge- und Rückgängig-Logik aus 10c wird mitbenutzt.
  - Anders als beim Querschnitt dürfen **mehrere Zebra-Analysen gleichzeitig sichtbar** sein (Fusion-API: Sammlung von Zebra-Analysen, jede mit eigener Sichtbarkeit).
  - Liegt ein Körper in mehreren sichtbaren Analysen, gilt die zuletzt angelegte.
- **Gespeichert** wird in Dateiformat 30 (heute 29): Körper, Richtung, Wiederholungen, Deckkraft, fixiert samt fixierter Blickrichtung, hohe Qualität, Name, Sichtbarkeit. Ältere Dateien laden unverändert.
- **Löschen und Wiederherstellen:** Wird ein Körper gelöscht oder in der Zeitleiste zurückgestellt, bleibt die Analyse erhalten und zeigt diesen Körper nicht. Gibt es keinen ihrer Körper mehr, wird sie rot mit Warnsymbol markiert, wie ein ungültiger Querschnitt in 10c.
- **Zeichnungen, Export, Vorschaubild:** keine Streifen, wie in Fusion. Die Analyse gibt es nur in der Ansicht.

## Darstellung der Streifen (Festlegung von Claude, Fusion-Verhalten nachgebaut)

- Für jedes Pixel:
  - Normale `n` exakt aus der Fläche (siehe unten), zum Betrachter gedreht. Die Anzeige ist zweiseitig wie heute.
  - Blickrichtung `v` zum Auge, Spiegelrichtung `r = reflect(-v, n)`.
- `r` wird in eine Streifenbasis umgerechnet:
  - **Ohne „fixieren“** ist das die aktuelle Kamera (rechts, oben, nach hinten). Die Streifen wandern beim Drehen mit, wie Spiegelungen; so beschreibt Fusion es.
  - **Mit „fixieren“** wird die ganze Kamera im Moment des Ankreuzens eingefroren und mit der Analyse gespeichert: **Augenpunkt und Basis** (rechts, oben, hinten). Gespeichert wird also nicht nur eine Richtung, denn die Kamera ist perspektivisch.
    - Auch die Blickrichtung `v` kommt dann vom gespeicherten Augenpunkt zum Flächenpunkt (Weltlage des Pixels), nicht von der aktuellen Kamera.
    - So hängen die Streifen nur noch von der Geometrie ab und bleiben beim Drehen, Zoomen und Verschieben auf dem Körper stehen („wie sie auf dem Körper erscheinen“, Fusion-Hilfe). Festlegung von Claude.
    - Test: Dasselbe Flächenpixel ergibt unter zwei verschiedenen aktuellen Kameras denselben Streifenwert.
- **Senkrechte Streifen** hängen am Winkel von `r` um die Oben-Achse, **waagerechte** am Höhenwinkel von `r`.
  - Die Streifenfolge ist schwarz/weiß.
  - **Wiederholungen** = Zahl der Streifenpaare über die volle Umdrehung (senkrecht) bzw. über den halben Kreis (waagerecht).
  - Die Streifen selbst sind unbeleuchtet, wie bei Fusion.
- **Deckkraft:** Das Ergebnis mischt die normale beleuchtete Körperfarbe mit dem Streifenbild (100 % = nur Streifen).
- **Kantenglättung:** Streifenkanten werden über die Pixelbreite der Streifenfunktion (`fwidth`) weich gezeichnet.
- **Hohe Qualität:** Die Streifenfunktion wird je Pixel an 4 Unterpunkten ausgewertet (Unterabtastung). Das glättet feine Streifen bei vielen Wiederholungen und flachen Blickwinkeln. Kostet Leistung, darum aus.
- Nicht analysierte Körper erscheinen unverändert. Auswahl und Überfahren bleiben sichtbar: Der Auswahlton wird über die Streifen gemischt.

## Exakte Normale je Pixel (Kern des Darstellungswegs)

- **Eigene Pipeline „Analyse“** in `planora-render`. Nur Flächen analysierter Körper werden damit gezeichnet. Der normale Flächenweg bleibt für alle anderen Körper unverändert und wird für diese Körper übersprungen.
- **Netzpunkte der Analyse-Pipeline** tragen zusätzlich:
  - Flächennummer (Index in eine Flächentabelle).
  - Flächenparameter `(u, v)` aus der Vernetzung.
  - Die bisherige Netznormale als Rückfall.
  Die GPU interpoliert `(u, v)` und die Weltlage je Pixel.
- **Nachbessern von `(u, v)` je Pixel** (Festlegung von Claude nach der Umsetzerprüfung): Lineares Interpolieren über die Dreiecke hätte an jeder Dreieckskante einen feinen Knick in der Zuordnung, genau dort, wo man G1 und G2 unterscheiden will. Darum macht der Shader **zwei Newton-Schritte**, die die interpolierte Weltlage auf die Fläche projizieren (nächster Punkt, mit `S_u` und `S_v`, die er ohnehin rechnet). Der Parameterfehler wird so von der Größe der Sehnenabweichung auf deren Quadrat gedrückt, und das Ergebnis hängt nicht mehr sichtbar am Netz. Berichtigt in TP 10 Paket 3 (P3-7): Ein Schritt ließ am Kegelstumpf noch 5,7e-4 Parameterfehler, zwei Schritte drücken ihn auf etwa 1e-6.
  - Kosten: eine zusätzliche Flächenauswertung je Pixel. Das ist mit dem Anti-Ziel „flüssig“ vereinbar.
  - Bleibt der Schritt außerhalb des Parameterbereichs oder ist er nicht endlich, gilt das interpolierte `(u, v)`.
  - Test: Für Punkte auf Sehnen (Mitten von Dreieckskanten des echten Netzes) liefert der Schritt eine Normale, die um weniger als 1e-4 rad von der exakten Normale am nächsten Flächenpunkt abweicht. Ohne den Schritt schlägt derselbe Test fehl.
- **Flächentabelle** als Speicherpuffer: je Fläche Art, Lage (Frame), Maße und Orientierung. Die Orientierung muss zur Kernel-Normale passen, `same_sense` bzw. umgedrehte Flächen eingeschlossen.
  - **Ebene, Zylinder, Kegel, Kugel, Torus:** geschlossene Formeln im Shader, wie `Surface::normal` im Kernel.
  - **NURBS:** Steuerpunkte (homogen) und Knoten liegen in eigenen Speicherpuffern. Der Shader rechnet mit de Boor die ersten Ableitungen `S_u` und `S_v` der rationalen Fläche, die Normale ist `S_u × S_v`. Gerechnet wird im eigenen Frame der Fläche (Ursprung abgezogen), damit `f32` reicht.
  - **Rückfall auf die Netznormale**, wenn die exakte Normale entartet (`|S_u × S_v|` zu klein, z. B. an Polen) oder die Fläche Grenzen überschreitet (Grad oder Puffergröße; Grenzen legt der Plan fest). Der Rückfall kommt nur selten vor und wird im Protokoll vermerkt.
- **Grafikkarten ohne Speicherpuffer im Fragment-Shader** (Festlegung von Claude): Die App lässt eframe/wgpu das Backend wählen. Unter Windows (DX12/Vulkan) und Ubuntu mit Vulkan gibt es Speicherpuffer im Fragment-Shader. Nur das GL-Backend (alte Hardware, manche VMs) hat sie nicht immer.
  - Meldet der Adapter keine Speicherpuffer im Fragment-Shader, läuft die Analyse mit der Netznormale.
  - Das Fenster zeigt dann einen Hinweis: „Diese Grafikkarte unterstützt die genaue Darstellung nicht; die Streifen sind genähert.“
  - Texturen statt Speicherpuffern wären überall lauffähig, machen aber das Modul für 10f–10h deutlich umständlicher (Adressrechnung, Größengrenzen je Textur). Der Rückfall hält Ubuntu lauffähig.
  - Test: Die Wahl der Pipeline hängt am gemeldeten Limit, geprüft mit einer nachgestellten Adapter-Fähigkeit.
- **Netzkörper** (importierte Netze, `MeshBody`) haben keine exakte Fläche. Dort gilt immer die Netznormale, wie bei Fusion, das Netzkörper ebenfalls analysiert.
- **Wiederverwendung für 10f–10h:** Flächentabelle, Puffer und Auswertung (Punkt, erste Ableitungen) liegen in einem eigenen WGSL-Modul. Die Analyse-Pipeline wählt per Analyseart-Uniform die Färbung. 10e liefert nur „Zebra“; 10f ergänzt später zweite Ableitungen und eine Farblegende.

## Nicht-Ziele

- Keine Farblegende und keine Krümmungsrechnung (kommt mit 10f).
- Kein „radial“: Fusion bietet nur senkrecht und waagerecht.
- Keine Auswahl einzelner Flächen und keine Komponenten (Fusion wählt Körper; Komponenten erst mit TP 17).
- Keine Plugin-Schnittstelle, weil die Plugin-API 1.0 eingefroren ist. Das kommt als Punkt in `docs/superpowers/offene-punkte.md`.
- Keine Streifen in Zeichnungen, Exporten oder Vorschaubildern.

## Anti-Ziele

- Streifen, die an glatten (G2-)Übergängen Wellen oder Facetten zeigen, die die Fläche nicht hat.
- Ein Ruckeln beim Drehen eines normal großen Modells (Ziel: wie heute flüssig, solange „Hohe Qualität“ aus ist).
- Eine geänderte Darstellung nicht analysierter Körper.

## Rahmen

- Texte nur über `tr!`/`msg!` mit Schlüsseln in `de.ftl` und `en.ftl`. Deutsche Kommentare, englische Log- und assert-Texte.
- Lizenzen: keine neuen Abhängigkeiten ohne `cargo deny`-Prüfung. Kein Autodesk-Material, auch keine Bilder oder Texte aus der Fusion-Hilfe.
- Oberfläche für 1920x1080 ausgelegt und dort von Hand getestet.
- Lokal Windows und WSL voll testen, kein CI vor dem Merge.

## Tests (Pflicht)

- **Genauigkeit der Normale:** Das WGSL-Modul wird über einen Compute-Einstiegspunkt auf der GPU ausgeführt und mit `Surface::normal` des Kernels verglichen. Geprüft werden alle sechs Flächenarten, umgedrehte Flächen und NURBS mit Gewichten und mehrfachen Knoten. Schranke: Winkel unter 1e-4 rad (f32).
  - Unter Windows muss dieser Test laufen.
  - Gibt es keinen GPU-Adapter (z. B. WSL ohne Mesa), darf er nur überspringen, wenn `PLANORA_NO_GPU=1` gesetzt ist. Sonst schlägt er fehl.
- **Shader:** Gültigkeit mit naga, wie bei `section_cap.rs`.
- **Szenenaufbau:** Nur analysierte Körper landen in der Analyse-Pipeline, Flächentabelle und Orientierung stimmen, der Rückfall greift bei zu großen NURBS.
- **Streifenfunktion:** Zahl der Wechsel über einen Kreis = Wiederholungen. Richtung senkrecht/waagerecht. Fixierte Basis bleibt beim Kamerawechsel gleich.
- **Dokument:** Anlegen, Bearbeiten, Umbenennen, Löschen, Auge und Rückgängig. Mehrere Analysen gleichzeitig sichtbar. Fehlender Körper → Warnung.
- **Datei:** Format 30 rund laden und speichern, Format 29 lädt weiter.
- **Fenster:** Grenzen der Eingaben (1–100, 0–100), Vorschau, Abbrechen ändert nichts.

## Festlegungen von Claude (zum Gegenlesen)

- Streifenbild schwarz/weiß und unbeleuchtet. Deckkraft mischt mit der beleuchteten Körperfarbe.
- „Hohe Qualität“ = 4 Unterabtastungen der Streifenfunktion je Pixel.
- Mehrere Zebra-Analysen gleichzeitig sichtbar; bei Überschneidung gilt die zuletzt angelegte.
- „Fixieren“ speichert Augenpunkt und Basis der Kamera.
- Zwei Newton-Schritte je Pixel gegen Knicke an Dreieckskanten (ein Schritt ließ 5,7e-4 Parameterfehler, zwei etwa 1e-6).
- Rückfall auf die Netznormale samt Hinweis bei Grafikkarten ohne Speicherpuffer im Fragment-Shader.

## Dem Plan überlassen

- Genaue Struktur der Puffer, Grenzen für NURBS-Grad und Puffergröße, Schwelle für entartete Normalen.
- Ob die Analyse-Pipeline eigene Puffer je Körper oder einen gemeinsamen Puffer nutzt.
- Aufteilung in Tasks. Ausführung wie bei 10c/10d: subagent-driven, Prüfung nach jedem Task, Gesamtprüfung am Ende.
