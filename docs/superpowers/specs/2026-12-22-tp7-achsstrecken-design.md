# TP 7 Nachtrag: Achsstrecken wie Fusion und Achsen als Quelle (Kurzentwurf)

Stand 2026-12-22, Zweig `feature/tp7-achsen`. Gemessen mit Fusion 2707 über die API in ungespeicherten Dokumenten.

## Warum
Der Fusion-Vergleich der BKS-Nutzungen hat zwei Dinge gezeigt:
- Fusion projiziert Achsen auf Flächen, PlanoraCAD nicht.
- Fusion nimmt eine Achse nie unendlich, sondern als endliche Strecke, und zwar beim Anzeigen, Einbeziehen, Projizieren und „Auf Fläche projizieren“ dieselbe. Die Länge folgt einer festen Regel je Achsenart und hängt nicht vom Zoom ab.

PlanoraCAD weicht davon ab:
- Achsen aus Kante und zwei Punkten haben eine Strecke, aber nur zwei Punkte mit falschem Überstand (10 % statt 20 %). Alle anderen gelten als unbegrenzt mit der halben Ebenengröße.
- Einbeziehen zieht Ursprungs- und BKS-Achsen lang über die halbe Ebenengröße.
- Konstruktionsachsen lassen sich gar nicht einbeziehen.

Dennis hat „Weg A: wie Fusion“ gewählt. Weg B (Achsen als Quelle mit der heutigen Länge, Abweichungen nur dokumentiert) ist verworfen.

## Ziele
1. **Eine Regel** in `planora-feature` (`axes.rs`) liefert die Strecke jeder Achse: `compute_axis` legt sie für Konstruktionsachsen als `AxisLine::span` an (gezeichnet über `display_segment`), `origin_axis_segment` und `ucs_axis_segment` geben die festen Strecken der Ursprungs- und BKS-Achsen. Als Quelle von Einbeziehen und „Auf Fläche projizieren“ fasst `axis_source_segment` die drei zusammen.
2. **Anzeige und Auswahl:** Konstruktionsachsen nutzen die Strecke. Die Anzeige der Ursprungs- und BKS-Achsen bleibt wie sie ist (Festlegung A); die feste Strecke gilt bei ihnen nur, wenn die Achse als Quelle dient.
3. **3D-Geometrie einbeziehen** nutzt sie für Ursprungs- und BKS-Achsen. Neu dazu kommen Konstruktionsachsen.
4. **Auf Fläche projizieren** nimmt als Quelle zusätzlich Konstruktions-, Ursprungs- und BKS-Achsen. Ihre Strecke wird projiziert.
5. **Dateiformat 42**, nur wenn ein Dokument eine der neuen Quellen enthält (Konstruktionsachse beim Einbeziehen, Achse bei „Auf Fläche projizieren“). Alte Dateien werden bytegleich geschrieben.

## Nicht-Ziele
- Größe der Ebenenrechtecke wie Fusion. Fusions Ursprungsebenen sind kleine Quadrate, das ist ein eigener Punkt.
- Einfaches „Projizieren“ (P) von Achsen. Fusion kann das (gleiche Strecke, in die Skizzenebene geworfen). In PlanoraCAD bleibt es offen und kommt in `offene-punkte.md`.

## Gemessene Regeln (mm)
`L` ist die Länge der Bezugsstrecke entlang der Achse. Die Strecke ist `[Anfang − p·L, Ende + p·L]`.

| Achsenart | Bezugsstrecke | Überstand p | gemessen |
|---|---|---|---|
| Durch Kante, Skizzenlinie | Kante oder Linie | 10 % | Kante 40 → −4…44; Kante 100 → −10…110; Linie 60 → −6…66 |
| Durch zwei Punkte | Punkt 1 bis Punkt 2 | 20 % | (0,0,0)–(40,30,20) → −20 %…+20 %; (500,0,0)–(520,10,100) ebenso |
| Durch Zylinder/Kegel/Torus | Ausdehnung der Fläche entlang der Achse | 50 % | Zylinder h30 → −15…45; h60 → −30…90; r30 h10 → −5…15 |
| Lotrecht an Punkt (Fläche, Punkt auf ihr) | Ausdehnung des Körpers entlang der Achse | 20 % | Deckfläche h20 → −4…24; h100 → −20…120; Frontfläche y 0…30 → −6…36; Zylindermantel x 90…110 → 86…114 |
| Lotrecht zur Fläche (Fläche, Punkt) | Ausdehnung des Körpers entlang der Achse | 50 % | h2 → −1…3; h20 → −10…30; h100 → −50…150; y 0…30 → −15…45 |
| Durch zwei Ebenen, beide Körperflächen | gemeinsame Kante | 20 %, aber mindestens `M` | Kanten 20, 30, 40, 100 → ±20 %; Kanten 10 und 20 an 100 mm hohen Körpern → 42,3 mm lang, mittig |
| Durch zwei Ursprungsebenen | – | – | XY∩XZ → x −1…23,5 (ebenso für Y und Z) |
| Ursprungsachse X/Y/Z | fest, nur in Plusrichtung | – | 1,75…22,5 |
| BKS-Achse X/Y/Z | fest ab BKS-Ursprung, nur in Plusrichtung | – | 11,75…22,5 |

Weitere Messwerte:
- Zwei Versatzebenen (XY+50, XZ+50) → x −3,45…25,95.
- Deckfläche h20 ∩ XZ → x −4,5…35,75.

## Festlegungen ohne Messung (Claudes Entscheidungen, in `offene-punkte.md`)
1. **Mindestlänge bei zwei Körperflächen:** `M = 0,423 × größte Kante der Körper-Hüllbox`. Die beiden Messungen (42,28 und 42,34 bei 100 mm) passen auf ±0,1 mm.
2. **Zwei Ebenen mit Konstruktions-, BKS- oder Ursprungsebene** (berichtigt am 2026-12-28 nach M-B4): Der Anfang ist das Mittel der beiden Anfänge der Ebenenrechtecke entlang der Schnittgeraden, das Ende das Mittel der beiden Enden, danach ±20 %. Die frühere Annahme (Überlappung) ist widerlegt. Auch die Größe der Rechtecke folgt jetzt Fusion (M-B3, `plane_extent.rs`).
3. **Ausdehnung eines Körpers oder einer Fläche entlang der Achse:** Kleinster und größter Wert der Projektion des Netzes auf die Achse. Bei achsparallelen Körpern ist das gemessen, bei schrägen ist es Annahme.
4. **Lotrecht zur Fläche mit Konstruktions-, Ursprungs- oder BKS-Ebene**, also ohne Körperfläche: Die API nimmt nur Körperflächen. Die Strecke ist Fußpunkt ± halbe Kante des gezeichneten Ebenenrechtecks (`include_plane_half` der Körper an der Stelle der Achse, ohne Körper 25 mm), die heutige Regel. `compute_axis` legt sie als `span` fest an.
5. **Kreis oder Kreisbogen als Kante** (Mittelachse): Die API lehnt das ab. Die Strecke ist Mittelpunkt ± Radius.
6. **Kegel und Torus** folgen der Zylinderregel: Ausdehnung der Fläche ±50 %.
7. **Alte Dokumente:** Einbezogene Ursprungs- und BKS-Achsen werden beim Neuberechnen kürzer und gehen nicht mehr durch den Ursprung bzw. BKS-Ursprung (die Strecke liegt nur in Plusrichtung). Wie in Fusion gilt die neue Strecke überall. Hängen Abhängigkeiten (etwa Bemaßungen) an den Enden der Linie, können sie sich verschieben. Gehört in die Versionshinweise.
8. **A: Anzeige von Ursprungs- und BKS-Achsen bleibt.** Die Anzeigelänge in Fusion ist nicht gemessen; dass Fusion beide in Bildschirmgröße zeichnet, ist eine Beobachtung. Gemessen ist nur Einbeziehen und Projizieren. `Document::ucs_axis` behält `span: None`.
9. **B: Bezugsstrecke bei „Lotrecht an Punkt“ und „Lotrecht zur Fläche“** enthält immer den Achspunkt (t = 0). Liegt der Punkt außerhalb des Körpers, reicht die Achse durch ihn.
10. **C: Zwei Ebenen ohne gemeinsame Überlappung** (berichtigt am 2026-12-28 nach M-B4): auch hier das Mittel aus Festlegung 2, nicht die Hülle beider Intervalle.
11. **D: Mindestlänge bei zwei Körperflächen aus zwei Körpern:** maßgeblich ist die größte Hüllbox-Kante beider Körper.
12. **Auswahl:** Konstruktionsachsen sind im Werkzeug „3D-Geometrie einbeziehen“ und beim Neu-Verknüpfen in der Ansicht wählbar (`PickFilter::INCLUDE_TOOL`). Im Feld „Kurven“ von „Auf Fläche projizieren“ sind Konstruktions-, Ursprungs- und BKS-Achsen wählbar, BKS-Achsen auch im Browserbaum.

## Umsetzung (grob)
- **Rechnung:** `planora-feature/src/axes.rs`: `compute_axis` setzt `AxisLine::span` (die fertige Strecke samt Überstand) für jede Konstruktionsachse; `display_segment(line, half)` zeichnet sie (`half` nur als Rückfall für eine Achse ohne endliche Strecke). Dazu `origin_axis_segment(StdAxis)` und `ucs_axis_segment(frame, StdAxis)` für die festen Strecken und `axis_source_segment` für Einbeziehen und „Auf Fläche projizieren“. Je Aufruf von `compute_axis` wird jeder Körper höchstens einmal trianguliert (`plane_rect::SolidMeshes`).
- **App:** Konstruktionsachsen zeichnen und wählen ihre Strecke (`state.rs`). Die Anzeige der Ursprungs- und BKS-Achsen bleibt (Festlegung A); `AppState::axis_half` bleibt nur als Rückfall von `display_segment` für eine Achse ohne endliche Strecke. Die Vorschau im Achsenfenster wird nur neu gerechnet, wenn sich Felder, Modell, Körper oder Marker ändern.
- **Einbeziehen:** `include.rs` mit `IncludeRef::Axis`, `UcsAxis` und neu `ConstructionAxis(FeatureId)` als loser Verweis wie Konstruktionspunkte.
- **Auf Fläche projizieren:** `surface_project.rs` bekommt `CurveSource::ConstructionAxis(FeatureId)`, `OriginAxis(StdAxis)` und `UcsAxis(FeatureId, StdAxis)`. Die Quelle ist eine Linie. Dazu kommen Dialog und Auswahl in `surface_project_dialog.rs`.
- **Format:** `convert.rs` mit Format 42 und Ladetests.
- **Tests:** Jede Zeile der Messtabelle wird ein Test mit genau den Fusion-Werten. Dazu kommen Tests für Einbeziehen und Auf Fläche projizieren mit Achsen und für das bytegleiche Speichern alter Dateien.

## Prüfung
- Volle Läufe Windows und Linux.
- Handtest: Achsen jeder Art ansehen, einbeziehen und auf eine Fläche projizieren.
