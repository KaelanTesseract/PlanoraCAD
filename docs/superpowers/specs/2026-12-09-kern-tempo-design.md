# Kern-Tempo: Verbund-Körper schneller bauen – Entwurf

Stand: Entwurf zur Freigabe (2026-12-09). Worktree `.claude/worktrees/pensive-matsumoto-c223da`, Zweig `claude/pensive-matsumoto-c223da`, von master a3c52035.

## Absicht

Die Plug-in-Schnittstelle 1.1 ist gemergt, aber Anforderung A7 ist nicht erreicht: Der Gridfinity-Behälter 3×3×6 soll in unter 1 s entstehen, die Grundplatte 6×6 in unter 3 s. Bis das erreicht ist, hat ein Plug-in-Befehl mit Verbund-Körper eine feste Frist von 30 s (`compound_deadline`). Die Grundplatte liegt knapp darunter und endet auf langsameren Rechnern mit `cancelled`; sie lässt sich dann gar nicht setzen.

Dieses Projekt macht die Booleschen Operationen im Kern (`crates/planora-kernel/src/boolean/`) so schnell, dass der Messtest grün wird:

```
cargo test -p planora-compound --release --test messung -- --ignored --nocapture
```

Davon profitiert jede Boolesche Operation in PlanoraCAD, nicht nur das Plug-in.

## Ziele, Nicht-Ziele, Anti-Ziele

- **Ziel:** Messtest grün, also Median aus 5 Läufen unter 1 s (Behälter) und 3 s (Grundplatte) auf Dennis' Rechner, Windows, Release, beide Tests wie im Testlauf gleichzeitig.
- **Ziel:** Alle bestehenden Tests bleiben grün, unter Windows und WSL.
- **Nicht-Ziel:** Die Frist `compound_deadline` (30 s) und der Fortschritt beim Plug-in-Befehl bleiben, wie sie sind. Ob die Frist später sinken soll, entscheidet Dennis gesondert.
- **Nicht-Ziel:** Freiformflächen (NURBS) schneller machen. Sie dürfen nicht langsamer werden.
- **Anti-Ziel:** Andere Ergebnisse. Das ist ein Misserfolg, auch wenn die Zeit stimmt. Die Messung prüft Volumen (relativ 1e-9), Zahl der Rollen und Prüfsumme der Rollenmenge (`Kennwerte`). Dazu kommen alle Kern-, Feature- und App-Tests.
- **Anti-Ziel:** Neues Dateiformat oder neue Kurvenart im Datenmodell. Das zöge Änderungen in Austausch, Zeichnung und Speichern nach sich.

## Ausgangslage (gemessen 2026-12-09, a3c52035)

Messtest: Behälter 8,25 s, Grundplatte 25,1 s (Median). Profil eines Baus je Körper (vorübergehende Zähler, nicht committet; die Zeilen überschneiden sich teilweise, die Summe ist also nur ein Anhalt):

| Abschnitt | Behälter | Grundplatte |
|---|---|---|
| Ebene–Kegel über den numerischen Schnittrechner (212 / 584 Paare) | 4,7 s | 12,0 s |
| Stücke dieser Paare (Freiform-Weg) | 0,6 s | 1,9 s |
| Lagebestimmung, davon Innenpunkt-Suche | 0,83 s (0,73) | 5,6 s (4,2) |
| zusammenfallende Flächen (`coincident_sections`) | 1,0 s | 1,55 s |
| Haltepunkte (`breakpoints`, mit Freiform) | 0,56 s | 1,76 s |
| Nähen (fast ganz `split_at_vertices`) | 0,3 s | 1,34 s |
| Flächen zerlegen (`split_face`) | 0,32 s | 1,28 s |
| Kantentreffer (`pair_hits`) | 0,22 s | 0,37 s |

Befunde:

- Von den numerisch berechneten Ebene–Kegel-Kurven landet keine im Ergebnis: 0 behaltene Stücke, 0 Freiformkanten in beiden Körpern. Es sind Paare, deren Hüllquader sich nur am Rand berühren (etwa die senkrechte Wand einer Tasche und die Kegelecke der Fase darüber).
- `plane_cone` kennt nur zwei Lagen: Ebene senkrecht zur Achse (Kreis) und Ebene durch die Achse (Geradenpaar). Alles andere geht über den numerischen Weg (C15, `general.rs`).
- Der Kern hat keine Kurvenart für Hyperbel und Parabel (`Curve`: Gerade, Kreis, Ellipse, NURBS).
- 2979 von 3148 Flächenstücken (Behälter) bzw. 4692 von 5774 (Grundplatte) stammen aus Flächen ganz ohne Schnitt.
- Viele Suchen laufen über alle Elemente: Nähen gegen alle Ecken, `on_face_boundary` gegen alle Randkanten (die Deckfläche der Grundplatte hat 36 Taschen als Löcher), `cast_all` und `on_surface_face` gegen alle Flächen des anderen Körpers.

## Ansätze

Betrachtet wurden:

- **Weg A, exakter Ebene–Kegel-Schnitt und räumliche Suche – gewählt (Dennis).** Grobe Schätzung: etwa 1,4 s und 4 s, also knapp über den Grenzen. Ob Reserve B nötig ist, entscheidet die Messung nach Stufe 3, nicht diese Schätzung. Deshalb ergänzt um zwei kleine Bausteine aus demselben Gedanken: die Lage über Kanten weitergeben und Löcher im Innenpunkt-Test über ihren Parameterquader überspringen.
- **Reserve B, Parallelrechnen – als Reserve zugelassen (Dennis, 2026-12-09).** Nur wenn A nach der Messung nicht reicht. Flächenpaare beim Einprägen und Flächenstücke bei der Lagebestimmung sind voneinander unabhängig. Kosten: eine neue Abhängigkeit (`rayon`), und der Freiform-Arbeitszähler (`budget.rs`) gilt heute je Thread.
- **Verworfen:** Zwischenergebnisse über die Schritte des Verbund-Baus hinweg merken. Das braucht eine Wiedererkennung von Flächen über Boolesche Operationen hinweg und ist viel größer als der Gewinn.
- **Verworfen:** Neue Kurvenarten Hyperbel und Parabel. Das wäre ein neues Dateiformat (siehe Anti-Ziele). Rationale NURBS stellen diese Kegelschnitte exakt dar.

## Entwurf

Die Arbeit läuft in Stufen. Nach jeder Stufe wird gemessen und die Zahl im Plan festgehalten.

### Stufe 1: Exakter Schnitt Ebene–Kegel

Einen exakten Löser für alle Lagen gibt es schon: `plane_cone_conic` in `section.rs` (Skizzen 7, G2). Er liefert die Ellipse als `Curve::Ellipse` (sehr große oder schlanke Stücke als rationale Bézier-Stücke), die Hyperbel je Ast als rationale quadratische Bézier-Stücke, die Parabel als quadratisches Bézier-Stück, durch die Spitze zwei Geraden, eine Berührgerade oder nur die Spitze. Er beschränkt die Kurve auf einen Hüllquader; ein Ast, der den Quader nicht erreicht, entfällt sofort. Bisher nutzen ihn nur die Querschnitte; die Booleschen Operationen blieben damals bewusst beim alten Weg (Skizzen 7, G1).

- `imprint` ruft für Ebene–Kegel-Paare, die `intersect_surfaces` als `Unsupported` meldet, `plane_cone_conic` auf, bevor es zum numerischen Weg (C15) greift. `plane_cone` in `surfsurf.rs` selbst bleibt unverändert; damit bleiben auch alle anderen Aufrufer von `intersect_surfaces` gleich.
- **Begrenzung (eigene Festlegung):** die Schnittmenge der sicheren Quader beider Flächen (`breaks::bbox`). Jeder Punkt, der in beiden Flächen liegt, liegt darin; die Enden der Kurve liegen auf dem Quaderrand und damit außerhalb mindestens einer Fläche. Ist die Schnittmenge leer, gibt es ohnehin kein Paar (Vorfilter).
- **Parabel:** Die Lage gilt nur in einem sehr engen Fenster als Parabel (`PARABOLA_WINDOW` = 1e-9), und nur, solange der Fehler im Quader höchstens 5e-8 mm und höchstens `tol.linear` ist. Das bleibt so; es ist innerhalb der Modelltoleranz exakt.
- Entsteht eine NURBS-Kurve (Bézier-Stück), gilt das Paar wie heute als Freiform-Paar (`freeform = true`, Toleranz `pipeline_tol`). Haltepunkte, Stücke und Lage laufen damit auf demselben Weg wie heute; nur der numerische Schnittrechner entfällt. Bei einer Ellipse als `Curve::Ellipse` läuft das Paar analytisch.
- Liefert `plane_cone_conic` selbst `Unsupported` (Kegel fast ohne Steigung), bleibt es beim numerischen Weg.
- Kegel mit anderen Flächen (etwa Zylinder–Kegel, 8 Paare in der Grundplatte) bleiben auf dem numerischen Weg.

### Stufe 2: Räumliche Suche

Ein kleiner Baustein `boolean/index.rs`: eine Hüllquader-Hierarchie (BVH) über eine feste Liste von Quadern. Abfragen: Quader gegen Quader, Punkt (mit Abstand), Strahl. **Jede Abfrage liefert die Treffer aufsteigend nach ihrem Index in der ursprünglichen Liste.** So bleibt jede Reihenfolge, jedes „erster Treffer“ und jedes `push_unique` genau wie bei der Schleife über alle Elemente, und das Ergebnis ist bitgleich.

**Grundregel: Der Index bildet an jeder Stelle genau den heutigen Filter dieser Stelle nach, nicht mehr und nicht weniger.** Die Quader und Zuschläge bleiben dieselben: Flächenquader aus `breaks::bbox` (`BBOX_MARGIN_FRACTION` = 0,01 der Diagonale plus 10·tol), Kantenquader aus `Seg::sound_box`, im Verbund-Bau `BOX_MARGIN_REL` = 1e-3 (`planora-compound`, bleibt unberührt). Wo heute eine Fläche ohne sicheren Quader (Freiform, `Prefilter.safe = false`) immer geprüft wird, bleibt sie immer Kandidat; wo heute alle Flächen über den Quader gefiltert werden (das Einprägen), werden es auch künftig alle. Die Suche ersetzt nur die Schleife, nicht den Test: Jeder Kandidat durchläuft dieselbe genaue Prüfung wie heute.

Einsatz:

- **Einprägen (`imprint`):** Statt aller Paare `i × j` nur die `j`, deren Quader den von `i` trifft, aufsteigend. Heute filtert `overlaps(&fa.bbox, &fb.bbox)` alle Flächen, auch Freiformflächen; das bleibt so.
- **Zusammenfallende Flächen (`coincident_pieces`) und `point_in_face`/`on_face_boundary`:** Index über die Randkanten einer Fläche (Quader aus `Seg::sound_box`), gebaut einmal je Fläche, statt jeder Kante gegen jede Kante bzw. jeden Punkt gegen jede Kante. Er muss dort liegen, wo ihn beide Seiten erreichen: beim Einprägen (`Prepared`) und bei der Lagebestimmung (`Prefilter`, deren Flächen aus `solid_faces` kommen). Die vielen anderen Aufrufer von `point_in_face` außerhalb von `boolean/` bleiben unverändert.
- **Nähen (`sew`):** `split_at_vertices` fragt nur die Ecken in der Nähe jeder Kante ab; `Sewer::vertex` und `Sewer::half_edge` suchen über ein Raster der bisher angelegten Ecken und Kanten. Gleichstände werden wie heute zugunsten des zuerst angelegten Elements entschieden.
- **Flächen zerlegen (`split_face`):** `split_at_points` fragt nur die Punkte in der Nähe jedes Stücks ab.
- **Lagebestimmung:** `on_surface_face` (Punkt) und `cast_all` (Strahl) fragen den Index über die Flächen des anderen Körpers ab, statt jede Fläche einzeln gegen ihren Quader zu prüfen.

### Stufe 3: Lagebestimmung sparen

- **Lage über Kanten weitergeben.** Zwei Flächen desselben Körpers, die beide keine Schnittstücke haben und eine Kante teilen, haben dieselbe Lage, wenn der sichere Quader dieser Kante keinen Flächenquader des anderen Körpers trifft (Abfrage über den Index). Dann liegt die Umgebung der Kante sicher nicht auf dem anderen Körper; beide Seiten sind innen oder beide außen. Flächen des anderen Körpers ohne sicheren Quader (Freiform) gelten immer als getroffen und sperren die Weitergabe. Je zusammenhängender Gruppe solcher Flächen wird nur die erste (in Flächenreihenfolge) wie heute bestimmt, die anderen übernehmen ihre Lage. Flächen mit Schnittstücken und Flächen, deren Kanten den anderen Körper berühren könnten, werden wie heute einzeln bestimmt. Eine Fläche, die ganz auf einer Fläche des anderen Körpers liegt (`OnSame`/`OnOpposite`), hat ihre Kanten auf dieser Fläche und fällt damit nie unter die Regel.
- **Innenpunkt-Suche:** Im Rastertest (`winding`) wird ein Loch übersprungen, wenn der Rasterpunkt außerhalb des Parameterquaders des Lochs (samt Periodenversatz) liegt; seine Umlaufzahl ist dort 0. Das ist exakt (die Umlaufzahl entsteht aus exakten Orientierungstests), der gewählte Punkt bleibt bitgleich.
- **Nur ohne Freiform (eigene Festlegung):** Die Weitergabe der Lage gilt nur für Operationen ohne Freiformflächen. Mit Freiform würde sie Strahltests gegen NURBS-Flächen sparen; der Arbeitszähler (`budget.rs`) zählte dann weniger, und eine Operation, die heute an der Arbeitsgrenze endet, könnte gelingen. Ohne Freiform gibt es keinen Arbeitszähler.
- **Bekannte Abweichung (eigene Festlegung):** Eine Fläche, deren Lage weitergegeben wird, sucht keinen Innenpunkt. Fände die heutige Suche keinen (`AmbiguousClassification`), endet die Operation künftig mit einem Ergebnis statt mit dieser Meldung. Das betrifft nur Fehlerfälle; ein Test, der genau diese Meldung erwartet, zeigt es an, und dann wird die Weitergabe für diesen Fall abgeschaltet.

### Stufe 4 (Reserve B): Parallelrechnen

Nur wenn die Messung nach Stufe 3 die Grenzen reißt.

- `rayon` als Abhängigkeit des Kerns, nur für Ziele mit Threads. Das SDK (`sdk/planora-plugin`) kann den Kern einbinden; für `wasm32` bleibt alles seriell.
- Parallel laufen nur Operationen **ohne Freiformflächen** (dort gibt es keinen Arbeitszähler). Mit Freiform bleibt alles seriell, damit Arbeitsgrenze und Meldung wie heute nur von den Eingaben abhängen.
- Abbrechen: `budget.rs` hält Flag und Zähler heute in `thread_local!`; `check()` sieht das Flag nur im aufrufenden Thread. Die Arbeits-Threads bekommen das Abbruchflag deshalb ausdrücklich mit (eigener `Scope` je Aufgabe oder geteilter Zustand) und prüfen an denselben Stellen.
- Die Testhilfe `cancel_at_check_for_tests` zählt Prüfstellen und verlangt, dass ein Abbruch an genau einer bestimmten Stelle endet (Test `abbruch_greift_mitten_im_booleschen_schritt`). Solange sie aktiv ist, läuft alles seriell.
- Parallel werden die Flächenpaare beim Einprägen berechnet und die Flächenstücke bei der Lagebestimmung bestimmt. Zusammengeführt wird in der alten Reihenfolge, also bitgleich.

### Prüfen, dass das Ergebnis gleich bleibt

- Messtest mit Kennwerten (Behälter und Grundplatte groß sowie die kleinen Fassungen in `ergebnis_wie_vor_der_optimierung`).
- **Vergleichsschalter nur für Tests:** Ein Schalter im Kern schaltet Abkürzungen ab (alte Schleifen, Lage für jede Fläche, numerischer Weg für Ebene–Kegel). Er ist `pub` mit `#[doc(hidden)]`, wie `cancel_at_check_for_tests`, damit `planora-compound` ihn erreicht. Ein neuer Test baut eine Reihe von Körpern mit beiden Wegen und vergleicht Flächenzahl, Rollen und Volumen: Gridfinity klein, dazu Kegel- und Fasenfälle aus den Kern-Tests. Für Index und Weitergabe gilt: gleich wie heute (Volumen relativ 1e-9). Für Ebene–Kegel darf das Volumen nur so weit abweichen, wie der numerische Weg ungenau ist (Anpassungstoleranz der NURBS, `NURBS_FIT_TOL` bezogen auf die Fläche); Flächenzahl und Rollen müssen gleich sein.
- **Messtest streng:** Die Kennwerte im Messtest bleiben unverändert. Weicht ein Kennwert ab, wird die Arbeit angehalten und Dennis gefragt, statt die Referenz anzupassen.
- Einzeltests für `plane_cone`: jede Lage (Kreis, Ellipse, Parabel, Hyperbel, eine und zwei Mantellinien, Berührung, keine), Punkte der Kurve liegen auf beiden Flächen (`implicit` ≤ `tol.linear`), Gewichte positiv, Kurve stetig.
- Einzeltests für den Index: dieselben Treffer und dieselbe Reihenfolge wie eine Schleife über alle Quader, für Zufallsquader, Punkte und Strahlen.
- Ein Test zur Weitergabe der Lage: eine Fläche ganz auf dem anderen Körper, eine Fläche innen mit Kante knapp am anderen Körper.

## Abschluss

Volle Prüfung wie üblich: alle Tests unter Windows, dann unter WSL in einer eigenen Kopie (`~/PlanoraCAD-kern`, eigener Build-Ordner), danach die WSL-Kopie und ihr Build-Ordner löschen und `df -h /` prüfen. Ergebnis und Zeiten in der Vault-Notiz festhalten. `offene-punkte.md`: A7 als erledigt markieren, falls erreicht. Merge nach master nur auf „bitte mergen“.

## Dem Umsetzer überlassen

- Form der Hierarchie (BVH oder Raster) je Einsatzstelle, solange die Abfragen aufsteigend sortiert liefern.
- Aufteilung des Hyperbelbogens in Bézier-Bögen.
- Wie der Vergleichsschalter innen umgesetzt wird (etwa ein `thread_local`).
- Reihenfolge der Einsatzstellen in Stufe 2, nach Gewinn.
