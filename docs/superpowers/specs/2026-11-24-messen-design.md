# Teilprojekt 10a – Messen (I)

Stand: Entwurf 2026-11-24, Zweig `feature/messen` (von master 9f4ef15b).
Einordnung: erster Schritt von Teilprojekt 10 „Prüfen und Material“ (Vault: `Projekte/PlanoraCAD/2026-11-23 Teilprojekte Pruefen und Messen.md`).

## 1. Absicht

Dennis will, dass PlanoraCAD die Fusion-Funktionen nach und nach genau so anbietet, wie Fusion sie hat. Messen ist im Alltag (3D-Druck, Hobby) der meistgebrauchte Befehl aus dem Fusion-Menü **Prüfen (Inspect)**, und PlanoraCAD kann bisher nur Volumen, Fläche und Schwerpunkt im Eigenschaftenfeld anzeigen, und die auch nur über das Netz. 10a baut den Befehl **Messen** mit der Taste **I** und legt dabei Bausteine an, die die nächsten Prüf-Teilprojekte nutzen: das Menü „Prüfen“, eine genaue Abstandsrechnung im Kernel, eine Auswahl mit Fangpunkten und die Anzeige von Messlinien im Ansichtsfenster.

Maßstab für das Verhalten ist die Fusion-Hilfe: „Measure reference“ (help.autodesk.com, Fusion-Model, GUID-D070A3CB-…) und „Measure objects“ (SLD-MEASURE). Kein Autodesk-Material (Texte, Symbole, Bilder) wird übernommen.

## 2. Ziele

1. Menü **Prüfen** in der Menüleiste nach „Konstruieren“, darin **Messen …** mit der Taste **I** (Fusion-Taste, änderbar über Einstellungen → Tastenkürzel, neue Zeile in `action_table!`).
2. Fenster **Messen** mit den Feldern wie in Fusion (§5).
3. **Ergebnisse je Auswahl** wie in Fusion (§6), Werte **genau** auf der echten Geometrie, nicht auf dem Netz.
4. **Kürzester Abstand** zwischen zwei beliebigen wählbaren Elementen, Winkel, XYZ-Abstand, bei zwei Kreisen Mitte/min/max.
5. **Fangpunkte** mit Strg (einrasten) und Umschalt (ausblenden).
6. **Anzeige im Ansichtsfenster**: Messlinie mit Wert, XYZ-Schenkel, Hervorheben beim Überfahren eines Werts im Fenster.
7. **Kopieren** eines Werts per Klick.
8. Messen auch **im Skizzenmodus** (Elemente der offenen Skizze und Modellgeometrie) und in **schreibgeschützten Versionen** (Messen ändert nichts).

## 3. Nicht-Ziele (kommen später)

- Komponenten-Filter und XYZ in „Komponente 1/2“: es gibt noch keine Komponenten (TP 17). Die Knöpfe/Einträge sind sichtbar, aber ausgegraut, mit Tooltip „gibt es erst mit Komponenten“.
- Masse, Dichte, Trägheit, Schwerpunkt-Befehl → 10b.
- Messen im Arbeitsbereich Zeichnung → mit „Zeichnungen Stufe 2“.
- Gespeicherte Messungen: Messungen werden nicht im Dokument gespeichert (Fusion auch nicht).
- Messen an Netz-Körpern genauer als ihr Netz: Netz-Körper sind selbst Dreiecke, dort ist das Netz die echte Geometrie.

## 4. Anti-Ziele (wäre ein Fehlschlag, auch wenn es läuft)

- Werte, die um die Netzgenauigkeit danebenliegen (Zylinder Ø 10 misst 9,998). Jede Zahl muss mit der Formel bzw. mit Fusion übereinstimmen (bis zur angezeigten Stelle).
- Ein lokales Minimum als „kürzester Abstand“ (z. B. zwei gewellte Freiformflächen, die richtige Stelle liegt woanders).
- Das Fenster friert ein, weil zwei große Körper gemessen werden.
- Messen ändert das Dokument oder legt einen Rückgängig-Schritt an.

## 5. Fenster „Messen“

Ein Dialog wie die Konstruktionsebenen (`plane_dialog.rs`: Auswahlfelder, aktives Feld nimmt den nächsten Klick), Felder von oben nach unten:

| Feld | Inhalt |
|---|---|
| **Auswahlfilter** | drei Knöpfe: Fläche/Kante/Punkt (Standard), Körper, Komponente (ausgegraut). |
| **Genauigkeit** | Auswahlliste der Nachkommastellen 0 bis 8 (Anzeige wie „0,000“). |
| **Zweite Einheit** | Auswahl: keine, mm, cm, m, in, ft. Wert erscheint in Klammern hinter dem Hauptwert. Die Haupteinheit ist die Einheit aus den Einstellungen bzw. der Zeichnung (mm/Zoll, `DisplayUnit`). |
| **Auswahl neu** | Knopf (Symbol „Neustart“): leert beide Auswahlen, Feld 1 wird aktiv. |
| **Fangpunkte zeigen** | Schalter, nur aktiv beim Filter Fläche/Kante/Punkt. |
| **XYZ-Abstand** | Auswahl: keiner, Komponente 1 (ausgegraut), Komponente 2 (ausgegraut), Globales Koordinatensystem. |
| **Auswahl 1 / Auswahl 2** | zwei Auswahlfelder mit je eigenem Ergebnisblock (§6). |
| **Ergebnisse** | Block für das Paar (§6), erst wenn beide gewählt sind. |
| Fuß | nur „Schließen“ (keine OK/Abbrechen-Logik; Messen ändert nichts). Esc und ✕ schließen. |

Bedienung: Klick ins Modell füllt Auswahl 1, der nächste Auswahl 2. Ein dritter Klick ersetzt Auswahl 2 (wie Fusion). Klick auf ein gefülltes Feld macht es aktiv; der nächste Klick ersetzt es. Die Einstellungen Genauigkeit, zweite Einheit, Fangpunkte und XYZ-Abstand werden in `config.json` gemerkt (Fusion merkt die zweite Einheit; die übrigen merken wir zusätzlich – unsere Entscheidung).

## 6. Ergebnisse

### Eine Auswahl (Block „Auswahl 1“ bzw. „Auswahl 2“)

| Gewählt | Werte |
|---|---|
| Eckpunkt, Skizzenpunkt, Fangpunkt | Lage X, Y, Z |
| gerade Kante, Skizzenlinie, Spline, offene Kante | Länge |
| Kreisbogen (Kante oder Skizze) | Länge, Radius, Durchmesser |
| Kreiskante (geschlossen) | Länge, Radius, Durchmesser, Mittelpunkt X/Y/Z |
| Fläche (nicht kreisförmig), geschlossenes Skizzenprofil | Fläche, Randlänge |
| kreisförmige ebene Fläche, Kreisprofil | Fläche, Randlänge, Mittelpunkt X/Y/Z |
| Zylinder- oder Rundungsfläche (konstanter Radius) | Radius, Durchmesser, Fläche, Randlänge |
| Konstruktionsebene | keine Werte |
| Körper | keine Werte (wie Fusion) |

Fläche, Länge und Randlänge werden genau gerechnet (Integration über die echte Fläche/Kurve, §8.3), nicht aus dem Netz.

### Zwei Auswahlen (Block „Ergebnisse“)

- **Abstand**: kürzester Abstand der beiden Elemente (0, wenn sie sich berühren oder schneiden). Bei Körper–Körper zwischen den Oberflächen.
- **Winkel**: wenn beide Elemente eine Richtung haben – gerade Kante/Skizzenlinie, ebene Fläche, Konstruktionsebene, Zylinder-/Kegelfläche (Achse). Winkel zwischen Richtungen in 0–90° bei Linien, 0–180° zwischen Flächen über die Normalen (unsere Entscheidung nach Fusion-Beispielen; im Handtest gegen Fusion prüfen).
- **Zwei Kreise/Kreisflächen/Zylinder**: Abstand der Mittelpunkte (bei Zylindern der Achsen), dazu min. und max. Abstand aus den Durchmessern.
- **ΔX, ΔY, ΔZ**: wenn XYZ-Abstand „Global“ ist, zwischen den beiden Endpunkten der kürzesten Strecke (bei Punkt–Punkt zwischen den Punkten). Fusions Hilfe nennt das an einer Stelle „nur für Punkte“, an einer anderen allgemein; wir zeigen es immer (unsere Entscheidung, im Handtest gegen Fusion prüfen und ggf. auf Punkte einschränken).

Jeder Wert: Zahl in Haupteinheit mit gewählter Genauigkeit, dazu ggf. „(Wert zweite Einheit)“. Flächen in Einheit², Winkel in ° (keine zweite Einheit). Dezimalzeichen nach Sprache (`fmt_num`).

**Kopieren**: Klick auf einen Wert kopiert ihn so, wie er angezeigt wird, ohne Klammerteil, mit Einheit (unsere Entscheidung), kurzer Hinweis „Kopiert“ neben dem Wert.

## 7. Anzeige im Ansichtsfenster

- Auswahl 1 und 2 hervorgehoben (Hervorhebungsfarbe der Auswahl; Auswahl 2 etwas heller – unsere Entscheidung).
- **Messlinie** zwischen den beiden Endpunkten des kürzesten Abstands, Endpunkte als kleine Punkte, Wert als Schild in der Mitte (immer zum Betrachter, nicht verdeckt).
- Bei XYZ-Abstand: drei Schenkel in den Achsfarben (wie das Achsenkreuz der App) mit Werten.
- Bei Winkel: Bogen mit Wert, wo sinnvoll (zwei Kanten mit gemeinsamem Punkt; sonst nur Wert im Fenster).
- **Überfahren eines Werts im Fenster** hebt die zugehörige Messung (Linie/Bogen/Element) kräftiger hervor.
- Fangpunkte: beim Überfahren eines Elements kleine Symbole an Endpunkten, Kantenmitte, Kreis-/Bogenmittelpunkt, Mitte kreisförmiger Flächen. **Strg gehalten**: der Klick rastet auf den nächsten Fangpunkt ein. **Umschalt gehalten**: keine Fangpunkte, der Klick wählt das ganze Element.
- Beim Schließen verschwindet alles.

## 8. Genaue Rechnung (Weg 1, von Dennis gewählt)

### 8.1 Wege, die geprüft wurden

1. **Grob über das Netz, dann genau auf der echten Geometrie** – gewählt. Schnell, genau, für alle Flächenarten (Ebene, Zylinder, Kegel, Kugel, Torus, NURBS) und beschnittene Flächen, nutzt vorhandene Bausteine (`tessellate`, `Surface::project_near`, `NurbsSurface::closest`, `Curve::project`, `point_in_face`).
2. Nur geschlossene Formeln je Flächenpaar – viele Paare, an beschnittenen Flächen fehleranfällig, Freiform bräuchte trotzdem Weg 1.
3. Nur über das Netz – ungenau um die Sehnenabweichung, widerspricht „genau wie Fusion“.

### 8.2 Kürzester Abstand

Neues Modul im Kernel (z. B. `planora-kernel/src/measure/`), reine Funktionen, keine Änderung an geschützten Pfaden (`boolean/**`, Netz `tessellate/trimmed/discretize/check`).

- **Elemente**: Punkt, Kante (Kurve mit Parameterbereich), Fläche (Fläche mit Rand), Körper (alle Flächen), Ebene (unbeschränkt), Skizzenkurve (als Raumkurve).
- **Stufe 1, grob**: Netz der Flächen (Dreiecke) und Polylinien der Kanten; Hüllboxen-Baum je Element; Suche aller Kandidatenpaare (Dreieck/Strecke), deren Grobabstand höchstens *bester Grobabstand + 2 × Sehnenabweichung* ist. So wird nicht nur ein Minimum betrachtet, sondern jede Stelle, an der das wahre Minimum liegen kann.
- **Stufe 2, genau**: aus jedem Kandidaten (zusammengefasst zu Gruppen benachbarter Paare) wechselweises Lot / Newton auf der echten Fläche bzw. Kurve. Verlässt der Fußpunkt den Flächenrand (`point_in_face`), liegt das Minimum auf dem Rand: dann wird gegen die Randkanten der Fläche weitergerechnet (Kante–Fläche, Kante–Kante, Punkt). Ergebnis: beide Fußpunkte und der Abstand.
- **Garantie**: Das Ergebnis ist nie größer als der Grobabstand, und für die Prüffälle (§10) stimmt es auf 1e-9 mm (bzw. 1e-9 relativ) mit der Formel überein. Berühren oder schneiden sich Elemente, ist der Abstand 0 (Erkennung über Grobabstand 0 plus genaue Bestätigung).
- **Kreise/Zylinder**: Mittelpunkt und Achse direkt aus der Geometrie (`Curve::Circle`, `Surface::Cylinder`), keine Näherung.
- **Netz-Körper**: genau auf den Dreiecken, siehe §12.3.
- Netz, Schranken und Kandidatenwahl genauer in §12.4.

### 8.3 Einzelwerte

- Kantenlänge: Formel bei Gerade/Kreis(bogen), sonst adaptive Gauß-Integration über den Parameterbereich bis Änderung < 1e-12 relativ.
- Flächeninhalt: Formel bei ebenen Flächen mit geraden/Kreis-Rändern ist nicht nötig; allgemein Integration von |Sᵤ × Sᵥ| über den beschnittenen Parameterbereich (Dreiecke des Parameterbereichs, Gauß-Punkte je Dreieck, verfeinert bis Änderung < 1e-10 relativ). Prüfung gegen Formeln (Zylinder, Kugel, Torus, Kegel).
- Randlänge: Summe der genauen Längen aller Randkanten der Fläche.

### 8.4 Laufzeit

- Ziel: einfache Paare < 20 ms, Körper–Körper mit je ~500 Flächen < 300 ms (Release).
- Die Rechnung läuft in einem Hintergrund-Thread; das Fenster zeigt solange „rechnet …“ an der Stelle der Werte. Eine neue Auswahl verwirft eine laufende Rechnung. Das Fenster friert nie ein.
- Die Netze der Szene werden wiederverwendet, nicht neu vernetzt.

## 9. Einbau in die App

- `keymap`: neue Aktion `Measure` („pruefen.messen“, Taste I, Bereiche Modell und Skizze).
- Menü „Prüfen“ (`app.rs` Menüleiste, nach „Konstruieren“; auch in schreibgeschützten Versionen bedienbar).
- Auswahl: `PickFilter` bekommt eine Belegung für das Messen (Flächen, Kanten, Eckpunkte, Ebenen, Skizzenpunkte/-kurven). Körper, Profile und die Elemente der offenen Skizze kommen über das eigene Auswahlergebnis `MeasureTarget` dazu (§12.1).
- Neue Datei `measure_dialog.rs` (Fenster), Anzeige als Überlagerung des Ansichtsfensters wie die Vorschau der Konstruktionsebenen; `Dialog::new(..).dock_key(..)` (Test `dialog_dock_keys`).
- Alle Texte über `tr!` in `de.ftl` und `en.ftl`.
- `config.json`: neuer Abschnitt `measure` (Genauigkeit, zweite Einheit, Fangpunkte, XYZ), tolerant geladen.
- Kein neues Dateiformat (nichts wird gespeichert). Keine neuen Abhängigkeiten.

## 10. Prüfung

- Kernel: Formelfälle – parallele Ebenen, Ebene–Kugel, Kugel–Kugel, Zylinder–Zylinder (parallel, gekreuzt), Torus–Ebene, Kegel–Punkt, Kreis–Kreis, beschnittene Fläche mit Minimum auf dem Rand, Fläche mit Bohrung (Minimum am Bohrungsrand), berührende und sich schneidende Körper (0), NURBS gegen Ebene/Kugel gegen dichte Abtastung, zwei Wellenflächen mit mehreren lokalen Minima. Mutationsbeweis je Regressionstest wie üblich.
- Einzelwerte gegen Formeln (Kreis, Zylinder, Kugel, Torus, Kegel, Rundungsfläche).
- App: Fenster-Tests mit echten Tasten/Klicks (Filter, Neu, dritter Klick ersetzt Auswahl 2, Strg/Umschalt, Kopieren, Schließen, schreibgeschützt, Skizzenmodus), Einstellungen gemerkt.
- Handtest (Dennis fragen vor jedem Handtest): gleiche Teile als STEP in Fusion öffnen und mit Fusions Messen vergleichen, insbesondere Winkel-Fälle und ΔXYZ-Verhalten (§6).
- Lokal Windows und WSL voll, kein CI vor dem Merge; `cargo deny` sauber.

## 11. Etappen (Vorschlag für den Plan)

1. Kernel: kürzester Abstand (§8.2) mit Tests.
2. Kernel: genaue Einzelwerte (§8.3) mit Tests.
3. App: Menü, Taste, Fenster, Auswahl, Ergebnisse, Kopieren, Einstellungen.
4. App: Anzeige im Ansichtsfenster, Fangpunkte, Strg/Umschalt.
5. App: Skizzenmodus, schreibgeschützt, Hintergrund-Thread.
6. Doku (README-Funktionsliste, offene-punkte), Handtest, Merge-Vorbereitung.

## 12. Entscheidungen nach dem Gegenlesen (Claudes Entscheidungen, von Dennis prüfbar)

1. **Auswahl**: `Pick` im Render-Crate bleibt unverändert. Messen bekommt in der App ein eigenes Auswahlergebnis `MeasureTarget` (Punkt mit Herkunft, Fangpunkt, Kante, Fläche, Körper, Ebene, Skizzenpunkt, Skizzenkurve, Skizzenprofil – fertige und offene Skizze). Es wird aus `Pick` plus eigenen Treffertests gebildet (Körper = Körper der getroffenen Fläche; Profil = Profil der Skizze unter dem Zeiger; offene Skizze über die Treffertests von `sketch_view.rs`). Hervorhebung: Flächen/Kanten über `Highlight`, alles andere als Überlagerung (`ViewportCallback::strokes`).
2. **Trefferpunkt**: Den 3D-Punkt (für Fangpunkte und Strg) rechnet Messen selbst: Strahl gegen das Netz der getroffenen Fläche, dann Lot auf die echte Fläche; bei Kanten Lot des Strahls auf die echte Kurve (`Curve::project`). `pick.rs` bleibt unverändert.
3. **Netz-Körper**: Mit jedem Filter wählt ein Klick den ganzen Netz-Körper (er hat keine Flächen oder Kanten im Sinn des Kernels). Einzelwert: Fläche (Summe aller Dreiecke). Abstand: zu allen Dreiecken des vollen Netzes, auch wenn die Ansicht nur einen Teil zeigt (`Body.preview`). Ergebnis genau auf den Dreiecken.
4. **Grobnetz und Garantie**: Messen nutzt nicht das Szenennetz (0,05 mm), sondern baut für die gewählten Flächen ein eigenes Netz mit `tessellate` und einer Sehnenabweichung von 1 % der Hüllenlänge, höchstens 0,01 mm, zwischengespeichert je Fläche und Dokumentstand. Untere Schranke je Dreiecks-/Streckenpaar = Grobabstand − Abweichung beider Seiten; Kandidat ist jedes Paar, dessen untere Schranke ≤ bester genauer Abstand ist (Verzweigen und Abschneiden statt fester Spanne). Flächen in `inexact_faces` bekommen als untere Schranke den Abstand ihrer Hülle (`bounds`) und werden notfalls vollständig verfeinert; so bleibt das Ergebnis auch dort das wahre Minimum, nur langsamer.
5. **Skizzenkurven genau**: Gerade, Kreis, Bogen, Ellipse (mit Lage in 3D) werden zu `Curve::Line/Circle/Ellipse`. Der kubische Skizzenspline mit Griffen wird abschnittsweise als kubischer Bézier genau zu `Curve::Nurbs` (Grad 3, ein Knoten je Stützpunkt) – das ist exakt, keine Polylinie. Gibt es schon eine solche Umwandlung (Profil → Kernel beim Extrudieren), wird sie wiederverwendet.
6. **Winkelregeln für die Tests** (Handtest gegen Fusion prüft sie, Abweichungen kommen in `offene-punkte.md`):
   - Linie–Linie (auch Zylinder-/Kegelachse als Linie): 0–90°, spitzer Winkel der Richtungen.
   - Linie–Ebene (ebene Fläche, Konstruktionsebene): 0–90°, Winkel zwischen Linie und Ebene (90° = senkrecht).
   - Ebene–Ebene: 0–180°, Winkel zwischen den nach außen zeigenden Normalen (`same_sense` beachtet); bei Konstruktionsebenen ohne Außenseite 0–90°.
   - Gekrümmte Fläche ohne Achse, Freiformfläche, Kreis mit Kreis in verschiedenen Ebenen: kein Winkel.
7. **Zwei Kreise/Zylinder**: Mittenabstand = Abstand der Mittelpunkte (Kreise) bzw. kürzester Abstand der Achsen (Zylinder, auch gekreuzt). min. = echter kürzester Abstand der Kreise, nie negativ: nebeneinander Mittenabstand − r₁ − r₂, ineinander |r₁ − r₂| − Mittenabstand, schneidend oder berührend 0 (geändert nach dem Handtest; vorher „Mittenabstand − r₁ − r₂, auch negativ“, beim Rohr R 20/R 5 kam −25 statt 15 heraus), max. = Mittenabstand + r₁ + r₂. Bei Kreis und Zylinder: Mittelpunkt gegen Achse.
8. **Hintergrund-Thread**: Nach dem Muster von `jobs.rs`. Der Auftrag bekommt Kopien nur der gewählten `Solid`s bzw. Netze (keine ganze Szene), dazu einen Abbruchschalter (`AtomicBool`), den die Schleifen der Stufen 1 und 2 regelmäßig prüfen. Neue Auswahl oder ein neuer Dokumentstand bricht ab und startet neu; verschwindet ein gewähltes Element (Neuberechnung, Rückgängig), wird nur diese Auswahl geleert.
9. **Koordinaten**: Körper und Netze der App liegen in Weltkoordinaten (Verschieben geht über Features bzw. die Lage des Netz-Körpers, `bounds` ist in Welt). Der Plan prüft das in Etappe 1 mit einem Test an einem verschobenen Körper.

## 13. Dem Umsetzer überlassen

Genaue Datenstrukturen im Kernel, Gruppierung der Kandidatenpaare, Abbruchschranken der Newton-Schritte, Aussehen der Symbole (selbst gezeichnet), Lage des Werteschilds, Aufteilung in Dateien.
