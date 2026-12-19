# TP 6 – Kernel-Raumkurven (Entwurf)

Stand: 2026-12-17. Zweig `feature/tp6-raumkurven`, Worktree `D:\Testumgebung\PlanoraCAD-tp6`.

## Absicht und Warum

Ziel ist laut Dennis: „Wenn es genauso funktioniert wie in Fusion.“ Gemeint ist der Schnitt einfacher Flächen in allgemeiner Lage, vor allem die Querbohrung, also zwei Zylinder mit gekreuzten Achsen. Dazu kommt Beta-Punkt 4: Der Kernel soll Lücken melden, statt still falsch zu rechnen.

TP 6 ist die Voraussetzung für TP 11 (Bohrung und Gewinde), TP 13 und TP 14. Diese Teilprojekte runden und bohren an solchen Schnittkanten weiter. Deshalb müssen die Kanten so genau sein wie bei einfachen Körpern.

### Stand heute (master 8eba1750)

- **Exakte Schnittpaare** (`boolean/surfsurf.rs`, `intersect_surfaces`): Ebene mit allen Flächenarten, Kugel–Kugel, koaxiale Drehflächen (`revolve_pair`) und parallele Zylinder.
  - Ebene–Kegel geht seit Kern-Tempo in jeder Lage (`plane_cone`, exakte Ellipse).
  - Zwei Zylinder mit nicht parallelen Achsen liefern `Unsupported`.
- **Allgemeine Lage (C15, `boolean/general.rs`):** Fehlt ein exakter Weg, wird eine Fläche exakt als NURBS-Drehfläche dargestellt. Der numerische Schnittrechner der Freiformflächen (`boolean/nurbs_ssi/`) rechnet dann den Schnitt. Die Folgen:
  - Die Schnittkante ist eine angenäherte NURBS-Kurve (`NURBS_FIT_TOL = 1e-5`).
  - Das Paar gilt als Freiformpaar. Für Haltepunkte, Stücke und Lage gilt `pipeline_tol` mit 1e-5 bzw. 2e-5 mm statt 1e-6 mm.
  - Gleich dicke Zylinder mit sich schneidenden Achsen (T-Stück) werden mit benanntem Grund abgelehnt: `FreeformLimit` „Zylinder mit Zylinder“, Test `imprint.rs::crossing_equal_cylinders_are_refused_with_a_reason`. Grund sind die zwei Berührstellen, an denen sich die Schnittkurven kreuzen.
  - Querbohrungen mit verschiedenen Durchmessern gelingen schon. Die Doku-Aussage „Querbohrung unmöglich“ (`offene-punkte.md` Z. 28 und 448, `planora-drawing/tests/common/model.rs:1091`, `blend_stage1_fixes.rs:173`) ist veraltet.
- **Stille Lücken** (`offene-punkte.md`, Abschnitt „Seltene stille Fehler“, um Z. 236):
  - Ein kurzes Stück Schnittkurve direkt neben einer schon gefundenen geschlossenen Schnittkurve kann fehlen, ohne dass eine Meldung kommt.
  - Das betrifft etwa 7 von 1000 Fällen (Freiform mit einfacher Fläche) bzw. 1 von 100 (zwei Freiformflächen). Die Lücken sind 0,001 bis 0,003 mm groß.
  - **Berichtigt (Task 2, 2026-12-17):** Die Angabe war vermutlich ein Messfehler (Abstand zum nächsten Abtastpunkt statt zur Kurve, Scheinlücken an der Naht). Mit richtiger Messung gab es in über 1300 Zufallsfällen (260 Schnittpaare, 1100 Boolean-Fälle) keine stille Lücke. Protokoll: `.superpowers/sdd/2026-12-17-tp6-raumkurven-etappe1/task-2-gaps.md`.
  - Die Prüfung des fertigen Körpers fängt die meisten Fälle ab, aber nicht alle.

## Ziele

1. **Exakte Schnitte der Quadriken untereinander:** Zylinder, Kegel und Kugel in jeder Lage zueinander, ohne den Umweg über den Freiform-Rechner. Die Kanten haben dieselbe Genauigkeit wie einfache Körper: Kurvenpunkte liegen auf beiden Flächen innerhalb `tol.linear` (1e-6 mm). Für Haltepunkte, Stücke und Lage gilt die normale Toleranz, nicht `pipeline_tol`.
2. **Singuläre Fälle wie in Fusion:**
   - Gleich dicke Zylinder mit sich schneidenden Achsen (T-Stück, Kreuzstück) zerfallen in zwei ebene Ellipsen, die sich in zwei Punkten kreuzen.
   - Ebenso Zylinder–Kegel und Kegel–Kegel mit gemeinsamer eingeschriebener Kugel (Satz von Monge).
   - Berührungen (Bohrung tangential an der Wand) liefern entweder ein gültiges Ergebnis wie in Fusion oder einen benannten Fehler, nie ein falsches.
3. **Keine stillen Lücken mehr:** Jede Boolesche Operation, die eine Lücke in den Schnittkurven hätte, meldet einen benannten Fehler (`BooleanError`), statt einen Körper zu liefern. Das gilt für alle Flächenpaare, auch Freiform.
4. **Ergebnisse wie Fusion**, gemessen an festen Prüfkörpern:
   - Flächenzahl und Kantenzahl
   - Kantenart (geschlossen, offen, Kreuzungspunkt)
   - Volumen auf 1e-6 relativ
   - dazu, ob die Schnittkante sich runden lässt (Abrundung r = 1 an der Querbohrung)

## Nicht-Ziele

- **Abrundung an der Querbohrungskante** (Entscheidung Dennis, 2026-12-17: „Nur messen, später“): In TP 6 wird nur gemessen, ob eine Abrundung r = 1 gelingt, in Fusion und bei uns. Gelingt sie bei uns nicht, kommt ein Eintrag in `offene-punkte.md` für ein späteres Teilprojekt.

- **Torus mit Zylinder, Kegel oder Kugel in allgemeiner Lage:** Der Schnitt ist eine Kurve achten Grades. Er bleibt auf dem C15-Weg (Freiform-Toleranz), bekommt aber die Lückenprüfung aus Ziel 3.
- **Freiform mit Freiform** bleibt numerisch. Nur die Lückenprüfung kommt dazu.
- **Neue Dialoge oder Bedienung** gehören nicht dazu. Bohrung und Gewinde sind TP 11.
- **Kein neues Dateiformat.** Das Dokument speichert Schritte, nicht die Kanten (`FORMAT_VERSION` bleibt 36).

## Anti-Ziele (Misserfolg, auch wenn es technisch läuft)

- Ein Ergebnis, das in Fusion gelingt, scheitert bei uns mit einer Meldung, obwohl es vorher über C15 gelang. Rückschritte bei Querbohrungen mit verschiedenen Durchmessern sind verboten.
- Die Lückenprüfung lehnt gültige Fälle ab, die heute richtig gelingen. Fehlalarme sind ebenso schlecht wie stille Fehler. Maßstab sind die vorhandenen Testmengen (`nurbs_ssi`, `general`, `boolean_*`), die grün bleiben müssen.
- Das Rechnen wird spürbar langsamer. Die Messtests im Release (Kern-Tempo, Ziel A7) dürfen nicht kippen.

## Ansätze

| Weg | Inhalt | Für | Gegen |
|---|---|---|---|
| A | C15-Weg nachbessern: Kreuzungspunkte im Freiform-Rechner, dazu die Lückenprüfung | wenig Arbeit | Kanten bleiben Näherungen mit 1e-5; Runden und Gewinde (TP 11/13) stoßen eher an Grenzen |
| B | Exakte Schnitte der Quadriken | Kanten wie bei einfachen Körpern, T-Stück exakt | stille Lücken bei Freiform bleiben |
| **C** | **B und die Lückenprüfung aus A** | beide Roadmap-Ziele, am nächsten an Fusion | größtes Paket |

**Gewählt hat Dennis C** (2026-12-17). Umsetzung in zwei Etappen, jede mit eigenem Volltest, Handtest und Merge:
- **Etappe 1:** Zylinder–Zylinder in jeder Lage, dazu die Lückenprüfung für alle Paare.
- **Etappe 2:** Zylinder–Kegel, Kegel–Kegel, Kugel–Zylinder und Kugel–Kegel außerhalb der Achse.

## Entwurf

### 1. Darstellung der exakten Raumkurven (Entscheidung Claude)

Es gibt keine neue Kurvenart in `Curve`.
- Wo die Schnittkurve ein Kegelschnitt ist, entstehen `Curve::Ellipse`, `Circle` oder `Line`, also exakt. Beispiele sind die singulären Fälle aus Ziel 2 und parallele bzw. koaxiale Lagen.
- Sonst entsteht eine `Curve::Nurbs` als **enge Interpolation**. Ihre Stützpunkte werden aus der Parameterdarstellung (Abschnitt 2) **analytisch** berechnet, nicht marschiert. Die Prüfpunkte zwischen den Stützpunkten liegen auf beiden Flächen innerhalb von höchstens 0,5 · `tol.linear`.
- Damit das Paar nicht als Freiformpaar gilt, trägt das Ergebnis eine Markierung „exakt genug“. Beispiel: `SurfaceIntersection::Curves` bekommt einen Begleitwert, oder `meeting()` setzt `freeform = false` für Quadrikpaare. Folglich gilt `pipeline_tol(tol, false)`, und die Kantentoleranz ist `tol.linear`, nicht `NURBS_EDGE_TOL`.
- **Die Markierung bleibt im Körper erhalten (Entscheidung Claude, nach der Builder-Prüfung):** Ziel 1 gilt auch für alle späteren Operationen an diesem Körper, etwa für eine zweite Bohrung, eine Abrundung oder ein Gewinde. Die Kante trägt darum in der Topologie des Kernels ein Kennzeichen „exakte Schnittkante zweier Quadriken“. Es ist kein Dateiinhalt, weil Körper neu berechnet werden.
  - Das Kennzeichen wird beim Transformieren und Kopieren mitgenommen.
  - `face_is_freeform`, `seg_is_freeform`, `has_freeform` (`boolean/mod.rs`), `validate::edge_surface_tol`, `blend/build.rs` und `section.rs` werten das Kennzeichen aus. Gekennzeichnete Kanten zählen dort wie einfache Kanten, also mit `tol.linear`, mit Abkürzungen und mit Parallelisierung.
  - Beim STEP-Import setzt eine geometrische Prüfung das Kennzeichen: Die Kante liegt auf zwei Quadrik-Nachbarflächen innerhalb `tol.linear`.
  - Wo genau das Kennzeichen sitzt (an der Kante oder als Hülle um die Kurve), entscheidet der Umsetzer.
- **Warum so:** Eine neue Kurvenart (prozedurale Schnittkurve) müsste durch alle Wege laufen: Boolean, Blend, STEP, Zeichnung, Netz, Isokurven und Analysen. Die enge Interpolation nutzt die vorhandenen NURBS-Wege. Fusion (ShapeManager) speichert solche Kanten ebenso als Spline mit enger Anpassung.
- **Grenze:** Wird die Kurve so lang oder so stark gekrümmt, dass die Interpolation mehr als `MAX_EXACT_POINTS` Stützpunkte bräuchte, fällt das Paar auf den C15-Weg zurück. Ein falsches Ergebnis entsteht dabei nicht. Den Wert legt der Umsetzer fest, er muss im Test belegt sein.

### 2. Zylinder–Zylinder (Etappe 1)

- **Parameter:** Winkel θ auf Zylinder A. Für jeden Punkt der Mantellinie von A bei θ ergibt der Abstand zur Achse von B eine quadratische Gleichung in der Höhe h. Das liefert 0, 1 oder 2 Lösungen.
- **Äste:** Der Diskriminantenverlauf D(θ) zerlegt den Umlauf in Bereiche mit zwei, einer oder keiner Lösung. Nullstellen von D sind Wendestellen der Äste. Die Fälle:
  - Bohrung ganz durch: zwei geschlossene Kurven
  - Bohrung streift den Rand: eine geschlossene Kurve
  - gleiche Radien mit sich schneidenden Achsen: zwei Ellipsen, die sich kreuzen
  - Berührung: ein Punkt oder eine Linie
- **Singulärer Fall:** Gleiche Radien und sich schneidende Achsen (Abstand der Achsen ≤ `tol.linear`, |r_a − r_b| ≤ `tol.linear`) liefern direkt die zwei Ellipsen in den Winkelhalbierenden-Ebenen. Die Kreuzungspunkte werden als Haltepunkte (`breakpoints`) mitgegeben, damit `split` und `sew` dort Ecken bilden. Fusion zeigt am T-Stück vier Kanten, die sich in zwei Ecken treffen. Das prüft der Umsetzer in der Fusion-Messung (Abschnitt 6).
- **Fast singulär:** Bei kleinem Unterschied der Radien oder kleinem Achsabstand liegen die Äste sehr dicht beieinander. Die analytische Darstellung bleibt richtig, die Interpolation braucht dort mehr Punkte. Fehlt die Genauigkeit, greift die Grenze aus Abschnitt 1 mit Rückfall auf C15. Der Abstand, ab dem „singulär“ gilt, wird aus `Tolerance` abgeleitet, nicht fest gesetzt.
- **Orientierung und Beschnitt** laufen wie bei den vorhandenen exakten Paaren. Die Kurven gelten unbegrenzt bzw. über den ganzen Umlauf, `imprint`/`pieces` beschneiden sie auf die Flächen.

### 3. Weitere Quadrikpaare (Etappe 2)

- **Zylinder–Kegel, Kegel–Kegel, Kugel–Zylinder und Kugel–Kegel außerhalb der Achse:** Gleiches Vorgehen mit dem Winkel auf einer der beiden Flächen als Parameter (Quadrik gegen Gerade ergibt eine quadratische Gleichung). Welche Fläche den Parameter gibt, wählt der Umsetzer so, dass der Umlauf eindeutig ist. Die Kugel taugt dafür nicht, weil sie keine Mantellinien hat.
- **Monge-Fälle** (gemeinsame eingeschriebene Kugel) zerfallen in zwei Kegelschnitte. Sie werden erkannt und exakt gebaut wie in Abschnitt 2.
- **Kegelspitze im Schnitt:** Die Spitze wird als Haltepunkt behandelt. Gibt es dort keinen sicheren Weg, entsteht ein benannter Fehler.

### 4. Lückenprüfung (Etappe 1, alle Paare)

- **Wo:** Nach `imprint`, bevor `split` die Flächen teilt.
- **Was:** Jede Fläche bekommt ihre Schnittstücke. Jedes Ende eines Schnittstücks muss
  - (a) auf dem Rand der Fläche liegen,
  - (b) mit dem Ende eines anderen Stücks derselben Fläche zusammenfallen, oder
  - (c) an einem bekannten Berühr- oder Kreuzungspunkt liegen.
  
  Es gilt die Toleranz des Paars (`ptol`). Ein Ende, das nichts davon erfüllt, ist eine Lücke.
- ~~**Abgleich zwischen den Partnern:** Die Gesamtlänge der Schnittstücke eines Flächenpaars auf Fläche A muss der auf Fläche B entsprechen, innerhalb einer Toleranz, die der Umsetzer ableitet. Fehlt auf einer Seite ein Stück, das die andere hat, ist das eine Lücke.~~ **Entfallen (Task 8):** Beide Seiten kommen aus derselben Stückliste eines Paars, der Abgleich könnte darum nichts prüfen. Ein künftiger Weg, der die Stücke beider Seiten getrennt erzeugt, braucht dort einen echten Abgleich. Siehe `offene-punkte.md`, Abschnitt „TP 6 – Kernel-Raumkurven“, und den Kommentar in `imprint::pair_sections`.
- **Astenden auf dem Partnerrand (Nachbesserung nach der Schlussprüfung):** Ein Ende eines offenen Freiformastes, das auf dem Rand einer der beiden Flächen des Paars liegt, zählt als bekannter Punkt (c). Sonst gäbe ein streifender Austritt über den Rand der Partnerfläche einen Fehlalarm, weil der Kantentreffer dort mehr als `ptol` neben dem Astende liegen kann.
- **Schalter:** Beide Prüfungen (Enden und Vollständigkeit im Schnittrechner) laufen für alle Paare, auch ohne `compare::shortcuts()` auf dem alten C15-Weg.
- **Folge:** Ein neuer benannter Fehler, etwa `BooleanError::IntersectionGap`, mit Text über `tr!` (de/en). Sinngemäß: „Der Schnitt von … mit … ist unvollständig; das Ergebnis wäre falsch.“ Freiform-Paare melden ihn wie die anderen `FreeformLimit`-Fälle.
- **Kein Reparaturversuch in Etappe 1:** Der Freiform-Rechner wird nicht nachgebessert, nur die Lücke gemeldet. Gelingt es dem Umsetzer mit kleinem Aufwand, das fehlende Stück durch einen zweiten Startpunkt am offenen Ende zu finden, darf er das tun. Die Meldung bleibt dann der Rückfall.
- **Vollständigkeit im Schnittrechner (Entscheidung Claude, nach der Builder-Prüfung):** Die Prüfung der Enden findet keinen *ganz* fehlenden kleinen Ast. Der Längenabgleich findet ihn auch nicht, weil beide Seiten aus derselben Kurvenliste stammen. Darum kommt in `nurbs_ssi` eine unabhängige Prüfung der Vollständigkeit dazu:
  - (i) Jeder Randtreffer, den der Kantenlauf findet (`nurbs_ssi/edges.rs`, `seeds.rs`), muss auf einer ausgegebenen Kurve liegen.
  - (ii) Jeder Startpunkt im Inneren, der zu einem Ast führt, muss auf einer ausgegebenen Kurve liegen.
  - (iii) Für Paare mit möglichen inneren Schleifen gilt: Die Zahl der gefundenen geschlossenen Schleifen muss zu den Startpunkten aus den Stellen mit parallelen Normalen passen, die der Rechner schon sucht.
  - Verletzt das etwas, gibt es zuerst einen zweiten Versuch mit zusätzlichem Startpunkt an der Stelle. Gelingt der nicht, folgt die Meldung.
  - Was in den gemessenen Fällen genau fehlt (ein Teil eines Astes oder ein ganzer kleiner Ast), stellt der Umsetzer im ersten Task an der Zufallsmenge fest. Die Prüfung muss beide Fälle abdecken.
- **Abnahme:** In der Zufallsmenge (`tests/nurbs_ssi_stress.rs`) gibt es 0 stille Lücken. Gemessen wird direkt am Schnittrechner und zusätzlich über eine neue Testreihe auf dem Boolean-Weg mit denselben Fällen.
- **Toleranz je Ende (Entscheidung Claude):** Jedes Ende wird mit der Toleranz seines eigenen Paars geprüft. Treffen Enden aus zwei Paaren aufeinander, gilt die größere der beiden Toleranzen. Die Daten werden darum je Fläche gesammelt, mit Herkunft (Paar, `ptol`).
- **Messen:** Die vorhandene Zufallsprüfung, aus der „7 von 1000“ stammt, läuft mit der Prüfung erneut. Ziel sind 0 stille Lücken. Wie viele Fälle jetzt eine Meldung bekommen statt eines Ergebnisses, gehört in die Doku. (Ergebnis: 0 stille Lücken; 0 Fehlalarme der Prüfungen in 260 Schnittpaaren am Schnittrechner und 200 Boolean-Fällen; die Zahl „7 von 1000“ war vermutlich ein Messfehler, siehe „Stand heute“.)

### 5. Doku und Aufräumen

- `offene-punkte.md`: die Abschnitte „Nach Teilprojekt 3“ (Z. 28), die Zeichnungs-Grenze (Z. 448) und „Seltene stille Fehler“ nachziehen.
- Die Prüfkörper in `planora-drawing/tests/common/model.rs` (`cylinder_cross_hole` mit Vierkant-Ersatz) bekommen eine echte runde Querbohrung, wo das die Tests nicht entwertet. Die Referenzen werden neu erzeugt.
- Der Kommentar in `blend_stage1_fixes.rs:173` wird berichtigt.
- CHANGELOG (unveröffentlichter Abschnitt) und die Abweichungen gegenüber Fusion in `offene-punkte.md` werden ergänzt.

### 6. Fusion-Messung (vor der Umsetzung)

Die Messung ist **Task 0** des Plans, gemacht am 2026-12-17 (Ergebnis siehe „Messwerte“ unten).
- Weicht Fusion in Einzelheiten von diesem Entwurf ab, gilt Fusion. Beispiele: Die Kante am T-Stück wird nicht geteilt, oder Fall 3 wird abgelehnt. Der Umsetzer trägt die Messwerte hier ein und passt die betroffenen Tasks an.
- Wächst dadurch der Umfang einer Etappe deutlich, wird angehalten und Dennis gefragt.

Über die Fusion-Schnittstelle (wie in TP 5c) werden diese Prüfkörper gebaut und vermessen: Flächen- und Kantenzahl, Kantenart, Volumen, Ecken an Kreuzungspunkten, Gelingen einer Abrundung r = 1 an der Schnittkante.

| Nr. | Prüfkörper |
|---|---|
| 1 | Welle Ø20, Querbohrung Ø8 durch die Mitte |
| 2 | Wie 1, Bohrung außermittig (Abstand 3) |
| 3 | Wie 1, Bohrung tangential an der Wand (Abstand 6) |
| 4 | T-Stück aus zwei Rohren Ø20 (Vereinigen), Achsen schneiden sich |
| 5 | Kreuzstück Ø20/Ø20 |
| 6 | Gleiche Radien, Achsen um 0,5 versetzt |
| 7 | Schräge Bohrung (60°) Ø8 in Welle Ø20 |
| 8 (Etappe 2) | Kegelsenkung schräg zur Welle |
| 9 (Etappe 2) | Kugel außermittig auf einem Zylinder |
| 10 (Etappe 2) | Kegel durch Kegel |
| 11 (Etappe 2) | Kugel außermittig in einem Kegel |
| 12 (Etappe 2) | Monge-Fall: Kegel und Welle mit gemeinsamer eingeschriebener Kugel |
| 13 (Etappe 2) | Kegelspitze auf dem Wellenmantel |

- **Belege:** Die Ergebnisse stehen in der Spec, als Messwerte und nicht als Fusion-Material.
- **Keine Autodesk-Daten im Repo.** Unsere Prüfkörper werden mit den Maßen nachgebaut.

#### Messwerte (Fusion, 2026-12-17)

Aufbau: Welle r 10, Achse Z, z −20…20 (Deckflächen eben). Werkzeugzylinder durchgehend x −30…30 (Fall 4 nur x 0…30). Fälle 1–3 und 7 Differenz, Fälle 4–6 Vereinigung. Fall 2: Bohrungsachse bei y = 3, Fall 3 bei y = 6, Fall 6 bei y = 0,5. Fall 7: Bohrung in der XZ-Ebene, 60° zur Z-Achse. Volumen in mm³.

| Nr. | Flächen | Kanten | Ecken | Schnittkanten (Art) | Volumen | Abrunden r = 1 |
|---|---|---|---|---|---|---|
| 1 | 4 | 4 | 4 | 2 geschlossen, Freiform | 11582,971379 | gelingt (6 F, 8 K, 11559,015013) |
| 2 | 4 | 4 | 4 | 2 geschlossen, Freiform | 11630,990100 | gelingt (6 F, 8 K, 11599,923821) |
| 3 | 4 | 4 | 3 | 2 geschlossen, Freiform, mit **einer gemeinsamen Ecke** am Berührpunkt (Acht-Form) | 11809,724186 | scheitert („nicht-mannigfaltige Kante“) |
| 4 | 5 | 5 | 5 | 2 offene **Ellipsenbögen**, Ecken an den 2 Kreuzungspunkten; Wellenmantel ungeteilt (1 Fläche mit Loch) | 19324,481908 | gelingt (7 F, 7 K, 19329,858689) |
| 5 | 8 | 8 | 6 | 4 offene **Ellipsenbögen**, 2 Kreuzungsecken; beide Mäntel je in 2 Flächen geteilt | 26082,593203 | gelingt (12 F, 12 K, 26093,346763) |
| 6 | 6 | 5 | 5 | **1** geschlossene Freiformkurve | 26106,624457 | gelingt (7 F, 7 K, 26116,320821) |
| 7 | 4 | 4 | 4 | 2 geschlossen, Freiform | 11429,802324 | gelingt (6 F, 8 K, 11399,268964) |

Jede geschlossene Kante hat genau eine Ecke (Kreis wie Schnittkurve).

**Genauigkeit der Fusion-Volumen (nachgetragen nach Task 5):** Bei den Fällen mit Freiformkanten (1–3, 6, 7) weichen die Fusion-Werte um 3e-5 bis 1,2e-4 relativ vom exakten Integral ab, in beide Richtungen; bei den Ellipsenfällen 4 und 5 stimmen sie auf 1e-6. Unser Volumen stimmt auf 1e-6 mit dem exakten Integral überein. Das Ziel „Volumen auf 1e-6 relativ“ gilt darum gegen das exakte Integral; gegen Fusion vergleicht der Test nur auf 2e-4 (`FUSION_VOLUME_REL` in `boolean_cross_hole.rs`).

#### Messwerte Etappe 2 (Fusion, 2026-12-19)

Aufbau: Welle wie oben (Fälle 8, 9, 12, 13). Kegelstumpf A der Fälle 10 und 11: Achse Z, r 10 bei z −20, r 5 bei z 20. Werkzeuge:
- Fall 8: Kegel, Spitze im Ursprung, Achse in der XZ-Ebene 60° zur Z-Achse, Höhe 30, Grundkreis r 16; Differenz.
- Fall 9: Kugel r 6 um (8, 3, 5); Vereinigung.
- Fall 10: Kegelstumpf B, Achse X, r 2 bei x −30, r 6 bei x 30; Differenz.
- Fall 11: Kugel r 5 um (8, 0, 0); Differenz.
- Fall 12: Kegel, Spitze (−20, 0, 0), Achse X, halber Öffnungswinkel 30°, bis x 30; Differenz.
- Fall 13: Kegel, Spitze (10, 0, −10) auf dem Mantel, Achse Z, Höhe 20, Grundkreis r 8; Differenz.

| Nr. | Flächen | Kanten | Ecken | Schnittkanten (Art) | Volumen | Abrunden r = 1 |
|---|---|---|---|---|---|---|
| 8 | 4 | 4 | 4 | 1 geschlossen, Freiform; dazu eine Kante der Länge 0 an der Kegelspitze | 12100,653487 | gelingt (5 F, 6 K, 12092,939074) |
| 9 | 4 | 3 | 3 | 1 geschlossen, Freiform | 12908,376944 | gelingt (5 F, 5 K, 12910,904057) |
| 10 | 4 | 4 | 4 | 2 geschlossen, Freiform | 6602,511610 | gelingt (6 F, 8 K, 6570,465710) |
| 11 | 4 | 3 | 3 | 1 geschlossen, Freiform | 7137,890752 | gelingt (5 F, 5 K, 7130,890056) |
| 12 | 6 | 6 | 4 | 4 offene **Ellipsenbögen** (zwei Kegelschnitte, Kreuzungsecken) | 6147,971462 | scheitert („nicht-mannigfaltige Kante“) |
| 13 | 5 | 6 | 5 | 2 offene Freiformkanten von der Spitze (Ecke mit 2 Kanten) zum Grundkreis | 11982,445234 | gelingt (6 F, 8 K, 11972,166587) |

Anmerkungen:
- Volumen: Task 0 maß mit geringer Genauigkeit (`BRepBody.volume`); die Spalte „Volumen“ zeigt die Nachmessung mit sehr hoher Genauigkeit (`getPhysicalProperties(VeryHigh)`), höchstens 1,7e-5 neben dem exakten Integral. Die Volumen in der Spalte „Abrunden r = 1“ sind nicht nachgemessen (geringe Genauigkeit).
- Fall 8: Fusion zählt an der Kegelspitze im Inneren der Bohrung eine Kante der Länge 0 mit (Spitze als Kante mit eigener Ecke). Ob unser Kegel dort eine Ecke ohne Kante hat, prüft der Umsetzer; eine Abweichung nur in dieser Zählung wird mit Begründung in `offene-punkte.md` vermerkt.
- Fall 12 bestätigt den Monge-Entwurf: zwei Kegelschnitte als Ellipsenbögen.
- Fall 13: Die erste Fassung (Kegel ganz im Inneren, Spitze berührt den Mantel) schneidet nicht; der Fall ist darum so gewählt, dass der Kegel den Mantel an der Spitze kreuzt.

**Abweichung vom Entwurf (Fusion gilt):**
- **Fall 3 (Abstand 6 = r_a − r_b) ist keine Berührung,** sondern ein innerer Tangentialfall: Die Schnittkurve ist eine Acht aus zwei geschlossenen Schleifen, die sich im Berührpunkt (0, 10, 0) treffen. Fusion baut den Körper mit einer gemeinsamen Ecke. Reine Berührung ohne Schnitt ist nur der äußere Fall (Achsabstand = r_a + r_b). Die Abrundung muss hier nicht gelingen (Fusion scheitert auch).
- **Fall 6 ergibt eine Schnittkurve, nicht zwei:** Bei gleichen Radien und versetzten Achsen ist der Bereich mit D(θ) > 0 ein einziges Intervall.
- Fall 4 und 5 bestätigen den Entwurf: Ellipsen, Kreuzungspunkte als Ecken.

## Einschränkungen

- Die neuen exakten Wege laufen wie `plane_cone` hinter `compare::shortcuts()`. Die Vergleichstests alter gegen neuer Weg (`legacy_paths_for_tests`) vergleichen dann C15-Näherung und exaktes Ergebnis innerhalb der Freiform-Toleranz. Sie werden dafür angepasst, nicht abgeschaltet (Entscheidung Claude).

- Verhalten wie Fusion. Jede Abweichung kommt mit Begründung in `offene-punkte.md`.
- Texte nur über `tr!`, Schlüssel in `de.ftl` und `en.ftl`. Log-, Panic- und Assert-Texte englisch, Kommentare deutsch.
- Schwellen werden aus `Tolerance` abgeleitet. Keine neuen festen Epsilon-Werte (offener Punkt „Benannte Toleranzen“).
- CPU-parallele Wege (`budget::par_map`) und die Abbruch- und Budgetprüfung (`budget::check`) gelten auch für die neuen Wege.
- Keine neue Abhängigkeit (`cargo deny` bleibt grün).
- Volltests mit `tools\pruefung.ps1` und `-Linux` vor jedem Merge, einschließlich der Messtests im Release. Merge nur auf „bitte mergen“. Handtest nur mit Go.

## Was dem Umsetzer überlassen bleibt

- Wie die Markierung „exakt genug“ an das Ergebnis kommt (Feld, Variante oder eigene Funktion).
- Die genaue Interpolation (Grad, Punktwahl, Knoten) und `MAX_EXACT_POINTS`, mit Test der Genauigkeit 0,5 · `tol.linear`.
- Die Toleranz des Längenabgleichs in der Lückenprüfung und ob ein zweiter Startpunkt die Lücke schließt.
- Die Aufteilung der Etappen in Tasks im Plan.

## Folgearbeit (nicht in TP 6)

- Torus in allgemeiner Lage exakt (Kurven achten Grades).
- Projektionsachse aus mit schrägen Achsen und „Auf Objekt“ mit gewölbter Fläche (TP 5c, Nicht-Ziele). Ob TP 6 diese Wege freimacht, prüft der Umsetzer am Ende und vermerkt es.
  - **Prüfvermerk (Etappe 2, Task 6, 2026-12-19): TP 6 macht keinen der beiden Wege frei.** Beide scheitern nicht am Schnitt zweier Flächen, sondern vorher. *Schräge Achse:* `plane_axis` in `planora-feature/src/revolve_build.rs` lehnt eine Achse schräg zur Profilebene ab (`revolve-axis-tilted`, bzw. `RevolveBothSides`, wenn sie das Profil trifft). Eine Profillinie, die zur Achse windschief liegt, ergäbe beim Drehen ein einschaliges Hyperboloid; diese Fläche kennt `Surface` nicht, TP 6 hat keine neue Flächenart gebracht. *„Auf Objekt“ mit gewölbter Fläche oder Körper:* Extrusion (`extrude-target-unsupported`) und Drehung (`revolve-target-unsupported`) lehnen das Ziel im Feature-Weg ab; für den Körper als Ziel fehlt die Modellvariante (braucht ein neues Dateiformat, `FORMAT_VERSION` bleibt in TP 6 bei 36). Was TP 6 dafür beiträgt: Ein gerades Prisma mit Zylinder-, Kegel- oder Kugelziel schneidet der Boolesche Weg jetzt exakt (Ebene–Quadrik gab es schon, Zylinder–Quadrik seit Etappe 1 und 2). Der Rest ist Feature-Arbeit (Ziel-Variante, Abschneiden an der verlängerten Fläche) und bleibt Folgearbeit.
