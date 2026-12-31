# Restpunkte vor dev.10: Entwurf für den Kernel (Etappe 4 und 5)

Stand 2026-12-28. Gelesen am Code von `feature/restpunkte-dev10` (69942463), nichts gebaut und nichts ausgeführt.
Grundlagen: [Plan](../plans/2026-12-28-restpunkte-dev10.md), [Bestand](../plans/2026-12-28-restpunkte-bestand.md), [Messung](2026-12-28-restpunkte-messung.md), Entwürfe zu [Rundungen](2026-10-13-rundungen-und-fasen-design.md), [TP 9](2026-12-23-tp9-verschieben-design.md) und [TP 13](2026-12-23-tp13-direkt-aendern-design.md).

Die mit [R] markierten Zahlen sind mit Formeln nachgerechnet (Taschenrechnung), nicht mit PlanoraCAD.
Pfade ohne Zusatz liegen unter `crates/planora-kernel/src`. Kennzeichen: **[G]** am Code gelesen, **[R]** von Hand nachgerechnet, **[V]** Vermutung, vor dem Bau mit einem Test zu belegen.

## 0. Grundsätze

- **Nie ein falscher Körper.** Jeder neue Weg endet in `sew`, `validate_with` und der Volumenprobe `check_blend_volume` (planora-feature `compute.rs`). Scheitert eines davon, gibt es eine Meldung.
- **Alte Wege bleiben.** Was heute gelingt, läuft unverändert durch denselben Code. Neue Wege greifen nur, wo heute eine Ablehnung steht. So bleiben Ergebnisse und Flächenmarken alter Dateien gleich.
- **Toleranzen.** Exakte Flächen: `tol.linear` = 1e-6 mm. Genäherte Flächen: `NURBS_FIT_TOL` = 1e-5 (Fläche), `NURBS_EDGE_TOL` = 1e-5 (Kante auf Fläche), `NURBS_NODE_TOL` = 2e-5 (Knoten, `boolean/mod.rs:124`). Eine genäherte Fläche kann die 1e-6 nicht halten. Der Nachweis läuft gegen 1e-5, wie bei allen Freiformschnitten heute.
- **Dateiformat.** Kein neues Format. Alle Punkte ändern Rechenwege, keine gespeicherten Felder (heute `FORMAT_VERSION` 54). Schritte, die bisher einen Fehler trugen, können nach dem Öffnen gelingen; das gehört in die Release-Notizen. Eine ältere Version öffnet die Datei und zeigt an diesen Schritten weiter ihren Fehler.

## 1. Ecken und Enden von Rundung und Fase

### 1.1 Ursachen

Es ist **nicht eine** Ursache, sondern sechs. Der Bestand nennt für M-F1 dieselbe Ursache wie für M-E1; das stimmt nicht.

| | Ursache | Stelle | Betrifft |
|---|---|---|---|
| U1 | Eine Naht teilt eine glatte Kante. An der Teilungsecke liegen nur **zwei** Flächen, `smooth_pair` verlangt aber drei. [G] | `blend/build.rs:379` ruft `three_faces` (`:99-107`) | O-A2 Fälle 8 bis 11, T-C7 |
| U2 | Nach U1 verdeckt: Die Naht wird bis zum Ende des Endquerschnitts gekürzt. Dieser Punkt liegt nur bei symmetrischer Lage auf der Naht. [G] | `reconnect` `build.rs:511` → `retarget` `:479-492`, Meldung `kernel-blend-edge-mismatch`. Ein Test hält das fest: `tests/blend_freeform.rs:424-432` („Um x gekippt“) | T-C15, O-A2, T-C7 |
| U3 | Die Kante endet an der Körperkante. Dort treffen **vier** Flächen zusammen, und der Abschluss darf nur eine Kurve auf einer Fläche sein. [G] | `cap_cut` `build.rs:265`; `EndCut::curve` `:54`; `insert_cap` `:555` | M-E1 |
| U4 | Zwei gerundete Kanten an einer Ecke mit **drei** Flächen, nicht spiegelgleich (Kreiskante gegen Gerade). [G] | `blend/corner.rs:78` `miter_pair`, Ende mit `kernel-corner-not-mirrored`; bei Freiform schon `build.rs:406` | M-F1, Teile von T-B29 |
| U5 | Die Wand ist genau so hoch wie die Rundung. Ihre Naht schrumpft auf Länge 0, `retarget` meldet `TooLarge`. Die Fläche müsste entfallen. [G] | `build.rs:497-505`, dazu die Berührkurve auf der Gegenkante in `assemble` ab `:1047` | M-F2 |
| U6 | Die Bahn steht senkrecht auf der **Kante**. Am Knick in der Kegelspitze gibt es keine solche Ebene; über das Kantenende hinaus gibt es keine Fläche. [G] | `blend/march.rs:591` `march_geom`; `build.rs:301` `skin_cap` (nur senkrechte Ebene) | O-A2 Fall 13, schräge Enden aller Freiformrundungen |

Belege aus der Messung [R]:
- **M-E1** (Q2: Platte 100×40×10, Zapfen r 4 h 5 halb über der Kante, Fußrundung 1). Eine ganze Fußrundung bringt 5,695 mm³. 40502,654 + 1,5 · 5,695 = 40511,197, gemessen 40511,20. Die Rundung endet also gerade an der Ebene der Plattenseite. Die Seite wächst dort um ein kleines Stück nach oben.
- **M-F1** (g5b: Loch r 4, Randrundung 1). Gerundet werden der halbe Rand **und** die beiden senkrechten Kanten. Ohne die senkrechten wären es 39237,475; der Unterschied von 2,95 mm³ passt zu zwei Rundungen r 1 zwischen Ebene und Wand. 13 Flächen heißt: kein Eckstück, beide Rundungsflächen schneiden sich direkt.
- **M-F2** (k2: Zapfen r 6, Loch r 2,5, Fußrundung 2, noch 2 hoch). 56000 + Original 773,045 + Kopie 226,195 − 39,270 + 34,771 = 56994,74. Der Zapfenmantel entfällt ganz, die Rundung stößt an die Deckfläche.
- **O-A2 Fall 13:** Die Kugelmitte läuft auf dem Zylinder r 9. Ihr tiefster Punkt ist z −10,19; dort liegt der Fußpunkt auf dem Kegel bei z ≈ −9,82, also oberhalb der Spitze. Die Kugel berührt die Spitze nie. Darum entsteht **eine** glatte Fläche über beide Kanten, wie gemessen (6 F).
- **T-C7, q 3, r 1:** Fusion scheitert, weil die Bahn auf zwei gleich dicken Zylindern liegt (5 − 1 = 3 + 1). Zwei gleich dicke gekreuzte Zylinder schneiden sich in Kurven mit Kreuzungspunkten. Das ist eine echte Grenze und wird unsere Meldung.

**T-C15 besteht aus zwei Fällen:**
1. Runden der gekippten Bohrung: U2. Liegt die Naht in der Kippebene, geht es schon heute.
2. Fläche versetzen, ersetzen oder verjüngen an einem Körper, der eine solche Rundung trägt: `face_ops/motion.rs:303` `check_details` (`kernel-face-op-tilted-detail`) und `edit.rs` `check_input`. Lösung in 1.5.

**T-C14 und O-A-II 4505** (gekrümmte Flächen, die sich nur berühren und keine Nachbarn sind) hängen nicht an der Ecke, sondern am Booleschen Schnitt. In Fusion nicht gemessen. Mit U5 lösbar ist nur der Fall, dass eine Fläche genau verschwindet. Der Rest bleibt eine begründete Abweichung mit der vorhandenen Meldung.

### 1.2 Gewählter Weg

Der lokale Umbau (`EdgeGeom`, `EndPlan`, `assemble`, `sew`) bleibt und wird an fünf Stellen erweitert.

**K1 Kantenzug (löst U1).** Kanten zwischen denselben zwei Flächen werden vor dem Rechnen zu einem Zug verbunden, wenn an der gemeinsamen Ecke außer ihnen nur Nähte enden. Der Zug ergibt **eine** Rundungsfläche. Nur so stimmt die Flächenzahl der Messung (T-C7: 6 F, davon 2 Freiform). `ArcTable` läuft über alle Stücke des Zugs.

```rust
// blend/chain.rs
pub struct Rail { pub parts: Vec<(Id<Edge>, bool)>, pub closed: bool }
pub fn rails(solid: &Solid, chained: &[ChainedEdge]) -> Vec<Rail>;
// blend/analytic.rs: EdgeGeom bekommt `rail: Rail`, `edge` bleibt die erste Kante
```

**K2 Naht neu ansetzen (löst U2).** Der Schnitt der Naht mit der Berührkurve wird berechnet, nicht der Endquerschnitt genommen. Die Berührkurve wird dort geteilt, in der Nachbarfläche und in der Rundungsfläche gleich, damit `sew` dieselben Stücke findet. Der Endquerschnitt der Rundung bleibt als deren eigene Naht stehen, wo er ist.

```rust
// blend/seam.rs (neu)
pub(super) struct SeamHit { pub seam_t: f64, pub contact_s: f64 }
pub(super) fn seam_hits(contact: &Curve, range: (f64, f64), seam: &Seg, tol: &Tolerance)
    -> Result<Vec<SeamHit>, BlendError>;
```
Reicht die alte Naht nicht bis zur Berührkurve (konkave Kante, die Wand wächst), wird sie auf ihrer Trägerkurve verlängert. Kein oder mehrdeutiger Treffer: Meldung wie heute.

**K3 Abschlusskette (löst U3).** Ein Ende besteht aus einem oder mehreren Stücken, jedes auf einer eigenen Fläche. `EndCut::curve` und `cap` werden zu einer Liste.

```rust
// blend/build.rs
pub enum CapOn { Face(Id<Face>), Blend(usize), Own }
pub struct CapPiece { pub on: CapOn, pub curve: Seg }
pub struct EndCut { pub sa: f64, pub sb: f64, pub pieces: Vec<CapPiece>, pub at: Option<Id<Vertex>>,
                    /// Neue Kanten zwischen zwei alten Flächen, von der Ecke zum Berührpunkt.
                    pub links: Vec<(Id<Face>, Id<Face>, Seg)> }
fn cap_chain(solid: &Solid, g: &EdgeGeom, at_end: bool, tol: &Tolerance) -> Result<EndCut, BlendError>;
```
Ablauf an der Ecke `v`:
1. Flächen um `v` in Umlaufrichtung ordnen (`vertex_ring`, neu in `topo.rs`), die beiden Kantenflächen ausgenommen.
2. Die Rundung mit jeder dieser Flächen schneiden (`cut_within`). Es gilt die, deren Kurve von A nach B führt. Trifft eine Kurve vorher eine Grenze zur nächsten Fläche, wird sie dort geteilt.
3. Liegt ein Berührpunkt auf keiner vorhandenen Kante, entsteht eine neue Kante `links` vom Berührpunkt zur alten Ecke, als Schnitt der beiden alten Flächen. Bei M-E1 ist das die Mantellinie zwischen Zapfen und Plattenseite (z 10 bis 11).
4. Flächen, die an `v` nur eine Ecke haben, bleiben unverändert.

Mehr als eine Lösung oder ein offener Ring: `BlendError::Corner`. Die Ebene x = 100 genügt für M-E1, die Ordnung in 1. und 2. trägt aber auch fünf Flächen.

**K4 Allgemeine Gehrung (löst U4).** Zwei Rundungen gleicher Art enden an der Schnittkurve ihrer beiden Flächen. Diese beginnt im Treffpunkt der Berührkurven auf der gemeinsamen Fläche. Wo sie eine der beiden anderen Flächen verlässt, folgt als zweites Stück der Schnitt der weiter reichenden Rundung mit dieser Fläche. Bei M-F1 berührt die senkrechte Rundung die Seite bei y 24,899, der Torus bei y 25; dazwischen endet der Torus an der Seitenfläche. Der Beweis bleibt der aus P6: Bei konvexen Kanten ist das Ergebnis die Schnittmenge der einzeln gerundeten Körper, bei konkaven ihre Vereinigung.

```rust
// blend/corner.rs
pub fn miter_general(solid: &Solid, geoms: &[EdgeGeom], v: Id<Vertex>, x: (usize, bool), y: (usize, bool),
                     tol: &Tolerance) -> Result<CornerCuts, BlendError>;
```
`miter_pair` läuft zuerst; nur bei `kernel-corner-not-mirrored` oder Freiform folgt der neue Weg. Der Schnitt nutzt `intersect_surfaces`, dann `quadric_quadric`, zuletzt `intersect_general`. Gemischt konvex und konkav bleibt eine Meldung. Drei Rundungen mit Freiform an einer Ecke (`corner_many`) ebenso.

**K5 Verschwindende Fläche (löst U5).** Fällt die Berührkurve im Rahmen von `ON_CURVE_FACTOR · tol` ganz auf den gegenüberliegenden Rand der Fläche, entfällt die Fläche und der Nachbar hinter diesem Rand grenzt direkt an die Rundung. Der Vergleich ist beidseitig: Bleibt mehr stehen, gilt der alte Weg, ist es weniger, bleibt `TooLarge`.

```rust
// blend/build.rs
fn vanishing_faces(solid: &Solid, geoms: &[EdgeGeom], plan: &EndPlan, tol: &Tolerance)
    -> Vec<(Id<Face>, Vec<(Id<Edge>, Seg)>)>;
```
Nur ganze Ringe und ganze Kanten. Verschwindet eine Fläche nur zum Teil, bleibt die Meldung. Die Fläche hinter der Rundung stößt mit Knick an; Fusion macht es ebenso.

**K6 Bahn über die Leitkurve (löst U6).** Statt Ebenen senkrecht zur Kante folgt der neue Weg der Kurve der Kugelmitten: Schnitt der beiden um r versetzten Träger, schrittweise mit Prädiktor längs `∇a × ∇b` und Newton auf `outside_a = outside_b = ∓r`. Der Bogen zwischen den Fußpunkten ist derselbe Kreis wie bisher, unabhängig von der Parametrisierung. Die Bahn darf über das Kantenende hinauslaufen; so entstehen schräge Enden und der Übergang an der Kegelspitze.

```rust
// blend/spine.rs (neu)
pub struct SpineRequest<'a> { pub a: Side<'a>, pub b: Side<'a>, pub kind: SectionKind, pub convex: bool,
                              pub rail: &'a [Seg], pub extend: (f64, f64) }
pub fn spine_geom(solid: &Solid, rail: &Rail, sides: &EdgeSides, req: &SpineRequest, tol: &Tolerance)
    -> Result<EdgeGeom, BlendError>;
```
Hautfläche, Nachprüfung und Volumen kommen aus `march.rs` (`march_adaptive`, `finish`), das dafür den Querschnitt als Funktion übergeben bekommt. Fasen haben keine Kugelmitte: Sie bleiben beim alten Weg, verlängert wird dort auf der Schnittkurve der Träger; am Knick (Fall 13) geben Fasen eine Meldung, Fusion ist dafür nicht gemessen. Abbruch, wenn `|∇a × ∇b|` gegen null geht: Das ist T-C7 mit q 3, r 1, Text wie Fusion „Größe nicht möglich“.

K6 läuft nur, wenn der alte Weg an Knick oder schrägem Ende scheitert.

### 1.2a Abweichungen beim Bau von 4.1 und 4.2

- **`EndCut::links`** kam erst mit 4.4 (siehe 1.2b). Die Stücke des Abschlusses (`pieces`) sind da.
- **`Rail`** trägt zusätzlich `joints` (Bogenlänge der Teilungen). `rails` liefert je Zug auch den `ChainedEdge` für das Maß. Ein geteilter Kreis oder eine geteilte Gerade wird wieder zu einer analytischen Kante. Alle Stücke eines Zugs kommen auch ohne Tangentenkette mit.
- **`seam_hits`** bekommt die Fläche und liefert alle Treffer ohne Fehler; die Auswahl trifft `trimming_hit`.
- **Zwei Lagen kamen dazu**, die der Entwurf nicht kennt: Eine Naht läuft neben der Kante durch den abgetragenen Bereich (`cut_passing_seams`), oder sie endet an einem Pol darin (`drop_lost_spurs`, O-A2 Fall 11).
- **Vergleich mit Fusion (1.6):** Verglichen wird das Volumen mit Rundung, nicht die Differenz. Die Fusion-Volumen der Körper ohne Rundung liegen bis 0,12 mm³ neben dem exakten Integral, mit Rundung stimmen sie. Grenze 0,02 mm³. Nur die Fasen am Querloch (T-C7) weichen bis 0,18 mm³ ab; dort gilt 2e-4 relativ, dazu prüft der Test die Fasenränder auf 2e-5 mm.
- **T-C15** mit der Naht in der Kippebene ging schon vorher.

### 1.2b Abweichungen beim Bau von 4.3, 4.4 und 5.1

- **K5 (`vanish.rs`)** gilt auch an konvexen Kanten: Ein Würfel 10 mit Radius genau 10 wird ein Viertelzylinder mit fünf Flächen. In Fusion ist das nicht gemessen.
- **K3 (`cap.rs`)** gilt nur an Ecken mit einer anderen Zahl als drei Flächen; Ecken mit drei gehen den alten Weg. Konvexe Kanten teilen den Abschluss auf mehrere Flächen auf (`cut_end`). Konkave setzen genau eine Fläche fort (`fill_end`); passen mehrere, kommt die Meldung `kernel-blend-end-ambiguous`.
- **`EndCut::links`** hat zwei Plätze, je Berührkurve einen: die neue Kante von der Ecke zum Berührpunkt. `a_incoming` sagt, auf welcher Seite die Rundung ankommt.
- **`trace` statt `intersect_general`:** Der Abschluss wird längs des Rundungszugs punktweise genau gerechnet und als Kurve angenähert. Das geht nur bei analytischen Rundungen; Freiformrundungen bekommen an solchen Ecken eine Meldung (Aufgabe 4.6).
- **Schleifennummern:** `EdgeUse::loop_index` zählt Eckenschleifen mit, `face_geom().loops` nicht. Wer Schleifen nachschlägt, nimmt `loop_indices`.
- **5.1:** Ovale laufen über den Freiformweg (`march::is_freeform`). `check_oval` prüft den Radius vorab längs der Kante und nennt die Grenze (`BlendError::RadiusAboveOval`); die Prüfung je Station bleibt. Rundung 7 am Oval 32 × 20 bleibt wie geplant eine Meldung.

### 1.2c Abweichungen beim Bau von 4.5, 4.6 und 4.7

- **K4 (`corner.rs`):** `miter_pair` versucht zuerst die winkelhalbierende Ebene, dann `miter_general`. Das Reststück der langen Rundung ist ein `CapLink` der kurzen; die dritte Kante wird dahinter gekürzt (`Source::Miter`). Einspringende Ecken (die dritte Kante hat die andere Art) gehen mit. Trifft eine konvexe Rundung auf eine konkave, bleibt es bei der Meldung. Ein Abzug bei der Volumenschätzung war nicht nötig.
- **Knick an vier Flächen (`corner.rs`, `kink_pair`):** gab es im Entwurf nur als Satz. Zwei Rundungen setzen sich über eine Trennfuge fort. Die weiter reichende läuft auf beiden Seiten über die Fuge hinaus. Reicht jede auf einer anderen Seite weiter, kommt eine Meldung.
- **K6 (`spine.rs`):** Die Haut läuft über beide Enden hinaus (`EdgeGeom::free_ends`) und wird mit `cap::cut_skin` abgeschnitten. `chain::join_kinks` verbindet zwei Kanten an einer Ecke mit nur zwei Flächen, nur bei Rundungen. Schräge Enden gehen auch bei Fasen, aber nur, wenn an beiden Enden keine andere Rundung ankommt.
- **Schräger glatter Übergang (`mod.rs`, `join_leaning`):** Eine Freiformrundung geht neben der Ecke in eine analytische über, wenn die Grenze der Nachbarfläche schräg zur Kante steht (`build::smooth_join`). Eine Fase misst ihren Abstand auf der Fläche, die an der Stelle wirklich liegt: `Side::beyond` nennt dafür die Nachbarfläche hinter der Grenze. Liegt der Berührpunkt an der Ecke noch auf der Nachbarwand, beginnt die Freiformfase schon dort und läuft ein kurzes Stück auf ihr (`Join::early`).
- **Rundungen neu bilden (`face_ops/reblend.rs`):** Vor dem Neigen wird der scharfe Körper ohne Änderung wieder gerundet. Nur wenn dabei genau der alte Körper entsteht, gilt der neue Weg, sonst der alte samt Meldung. Fasen werden auch neu gesetzt, wo der alte Weg ohne Meldung durchlief: Er ließ sie liegen, Fusion setzt sie mit gleichem Abstand neu (T-D2, 23340,582). Als Fase gilt hier nur eine Fläche mit der Marke eines Fasenschritts (`without_drawn_chamfers`). Der alte Weg erkennt Fasen weiter nur an der Form.
- **Versetzen, Verschieben, Ersetzen** nehmen den Weg über den scharfen Körper nur, wenn die Boolesche Rechnung scheitert. Nötig war das an den kleinen Reststücken der Trennfuge. Gelingt es nicht, werden alle Rundungen des Körpers entfernt (`Reach::All`): Knicke stehen gebliebener gekippter Eckrundungen sind sonst nicht sicher auszuwerten.
- **T-C15 beim Ändern (`face_ops/unround.rs`):** Freiformrundungen findet `skins` über ihre Rolle; das Maß folgt aus den Berührpunkten an fünf Querlinien. Die Hülle kann sie nicht auf null laufen lassen. `unround` bildet die scharfe Kante darum unmittelbar aus den Stützflächen. Auch dieser Körper gilt nur, wenn erneutes Runden den alten ergibt.
- **Schale:** Scheitert der Versatz, entsteht der Hohlraum am scharfen Körper und wird mit r ∓ t gerundet (`Job::skin_of_sharp`).
- **5.2:** Ovale laufen wie runde Flächen durch die Hülle; Strahlen werden im rund gestreckten Raum geschnitten. Ein Umweg über `round_map` für die Zählung war nicht nötig. Auch eine ovale Zielfläche beim Ersetzen geht.

### 1.3 Verworfen

- **Rundungskörper bauen und per Boolescher Operation abziehen:** Er berührt beide Nachbarn tangential, genau das kann der Schnittrechner nicht (`Touch`), und M-E1 verlangt trotzdem eine Regel für das Ende.
- **Naht vor dem Runden wegdrehen:** Die Naht des zweiten Zylinders und alte Bezüge auf Kanten würden mitwandern.
- **`three_faces` einfach auf zwei und vier lockern:** U2 und die fehlende neue Kante bleiben; das Ergebnis wäre meist `NotClosed`.
- **Für M-E1 die Fläche hinter der Ecke per Sonderfall „koplanar“:** hilft nur beim Zapfen, nicht an einer schrägen Seite.

### 1.4 Fehlernachweis und Folgen

- `check_holes`, `check_crossings`, `check_piercing` und `overlap::crossing` laufen über alle Stücke der Kette. Rundungen, die sich eine Gehrung teilen, gelten dort als Nachbarn.
- Die Volumenschätzung (`edge_volume`, `volume_change`) zählt bei Gehrung den doppelten Bereich doppelt. K4 zieht ihn ab, sonst meldet die Probe `ImplausibleBlend`.
- **Flächenmarken:** Rollen „Rundung i“ und „Fase i“ zählen heute je Kante. Mit Kantenzug zählen sie je Zug. Das ändert keine alte Marke, denn Züge mit Teilungsecke wurden bisher immer abgelehnt. `Blended::edges` enthält weiter alle Kanten.
- `paste.rs` (`round`, ab `:941`) braucht für M-F1 und M-F2 keine Änderung: Die senkrechten Kanten sind dort schon gewählt, es fehlt nur der Kern. Der Test `tests/face_paste.rs:528-533` wird von „Meldung“ auf 39234,525 umgestellt.

### 1.5 Rundungen entfernen und neu bilden (T-B29, zweiter Teil von T-C15)

Fusion rechnet laut Messung, als wären die Rundungen weg, ändert die scharfen Flächen und rundet mit dem alten Radius neu. Genau das wird nachgebaut.

```rust
// face_ops/reblend.rs (neu)
pub(super) struct Stripped { pub solid: Solid, pub rounds: Vec<Reblend> }
pub(super) struct Reblend { pub supports: [FaceTag; 2], pub kind: BlendKind, pub tag: Option<FaceTag> }
pub(super) fn strip_rounds(solid: &Solid, details: &Details, wanted: &[Id<Face>], tol: &Tolerance)
    -> Result<Stripped, FaceOpError>;
pub(super) fn round_again(solids: Vec<Solid>, rounds: &[Reblend], tol: &Tolerance)
    -> Result<Vec<Solid>, FaceOpError>;
```
- **Entfernen:** Der Radius aller betroffenen Rundungen läuft auf null. Die Hülle kennt das schon (`hull.rs:51` `Path::sharpened`). Eckkugeln entfallen mit.
- **Wiederfinden:** über die Marken der beiden Stützflächen und die Lage der alten Rundung. Wird eine Stützfläche an der Fuge geteilt, entstehen zwei Kanten; beide bekommen den Radius. Ihr Knick ist ein Fall für K4: gleiche Zylinder mit gekreuzten Achsen treffen sich in einer Ebene, bei 5°/3° leicht über der Fuge (gemessen z 8,036).
- **Wann:** nur, wo der heutige Weg eine Meldung gibt. Ausnahme ist die Trennfuge: Heute entstehen dort Kegel, Fusion nimmt gekippte Zylinder (T-D2, offene-punkte 5561-5567). Diese Umstellung ändert das Ergebnis alter Dateien mit solchen Schritten. Sie ist gewollt („genau wie Fusion“), die Flächenmarken bleiben, und sie gehört in die Release-Notizen.
- **Freiformrundungen** erkennt `Details` nicht (`detail.rs:438-499`: nur Zylinder und Torus). Sie werden über die Rolle „Rundung“ oder „Fase“ gefunden und geprüft: an fünf Querlinien muss der Radius gleich sein. Ohne Rolle (STEP) bleibt die Meldung.
- Verworfen: Rundungen als Kegel und Torus mitführen, wie der Bestand vorschlägt. Es widerspricht den gemessenen Zylindern.

### 1.6 Tests

Verglichen wird die **Differenz** zum Körper ohne Rundung, Grenze 0,02 mm³, dazu Flächenzahl, `validate` und Kugelabstand an einem Raster.

| Punkt | Aufbau | Sollwert (mm³) |
|---|---|---|
| O-A2 8 | r 1 / r 0,5 | 12092,954 / 12098,840 aus 12100,653 (5 F) |
| O-A2 9 | r 1 / r 0,5 | 12910,981 / 12909,145 aus 12908,377 (5 F) |
| O-A2 10 | r 1 / r 0,5 | 6570,458 / 6595,948 aus 6602,552 (6 F) |
| O-A2 11 | r 1 / r 0,5 | 7130,890 / 7136,143 aus 7137,891 (5 F) |
| O-A2 12 | r 1, r 0,5 | Meldung wie Fusion |
| O-A2 13 | r 1 / r 0,5 | 11970,952 / 11979,337 aus 11982,445 (6 F) |
| T-C7 q 1,5 | Rundung 0,3 / 0,5 / 1; Fase ebenso | 2285,712 / 2284,484 / 2276,856; 2285,406 / 2283,729 / 2274,872 aus 2286,307 (6 F) |
| T-C7 q 3 | wie oben | 2084,846 / 2080,617 / Meldung; 2085,018 / 2081,943 / 2067,175 aus 2086,723 |
| T-C7 eine Mündung | q 1,5, r 0,5 | 2285,396 (5 F) |
| T-C15 | 5° / 15° / 30°, Rundung 2 | 70393,514 / 70341,543 / 70144,375 (8 F) |
| T-C15 | 5° / 15° / 30°, Fase 2; 45° Rundung 4 | 70352,032 / 70302,893 / 70115,782; 69513,420 |
| M-E1 | Q2 | 40511,197 gerechnet, 40511,20 gemessen (13 F) |
| M-F1 | g5b | 39234,525 (13 F) |
| M-F2 | k2 | 56994,74 (16 F) |
| T-B29 | acht Fälle der Messung | 23231,623; 21440,960; 23297,012; 23045,045; 22476,851; 23094,113; 22207,087; 20987,732 |

Alle Fälle mit gedrehter Naht (0°, 37°, 90°) und verschobenem Körper wiederholen: U2 zeigt sich nur dort. Die alten Werte der O-A2-Tabelle in `offene-punkte.md` 4688 bis 4692 sind durch die Messung überholt.

### 1.7 Risiken

- K3 und K4 ändern `EndCut`, das `corner.rs`, `overlap.rs` und die Tests benutzen. Deshalb kommt zuerst ein reiner Umbau ohne neues Verhalten.
- Der Torus gegen Zylinder in allgemeiner Lage läuft über den Freiformschnitt. Bei M-F1 schneiden sich beide am Anfang fast tangential (gemeinsame Berührung mit der Wand). [V] Der Startpunkt ist bekannt und muss vorgegeben werden, statt ihn zu suchen.
- Fall 13: Die Rundungsfläche läuft nahe an der Kegelspitze vorbei; die Fußpunktsuche am Kegel wird dort empfindlich.

## 2. Versatz von Freiform- und ovalen Flächen

### 2.1 Was wirklich fehlt

Laut Messung bleiben Ovale beim **Ersetzen und Verschieben oval**. Beim Versetzen eines Nachbarn (Deckel) bleiben sie es auch. Eine Freiformfläche entsteht nur, wenn die ovale oder freie Fläche **selbst** versetzt wird. Das teilt die Arbeit:

- **2A exakt:** Ovale Träger durch die Hülle führen (Ersetzen, Verschieben, Deckel versetzen, Nachbarn verlängern).
- **2B genähert:** Versatzfläche als NURBS (Mantel versetzen, Schale).

Sperren heute [G]: `shell.rs:59-70`, `edit.rs` `check_input` und `replace_faces`, `carrier.rs:72-74` (`offset_surface`), `:107-109` (`feet`), `motion.rs:97/98/117` (`Approach`), `:214` (`scaled`), `:228` (`carried`), `:249` (`same_place`), `arrange.rs` am Anfang von `arrange_in`, `hull.rs:1251` (`contact_surface`).

### 2.2 Weg 2A

- `carried` und `scaled` bekommen die ovalen Flächen: Rahmen bewegen, Halbachsen strecken. `carried` auch NURBS über die Kontrollpunkte (`NurbsSurfaceData::transformed`).
- `same_place` vergleicht Achse, Halbachsen und deren Richtung; NURBS nur bei gleichem `Arc` oder gleichen Kontrollpunkten.
- Der Zwischenweg der Hülle (`meet`, `hull.rs:141`) braucht nur `implicit`, `project` und `normal`. Das können Ovale und NURBS schon.
- `exact_curves` (`imprint.rs:1125`) kennt keine begrenzten Träger. Für Ovale und NURBS tritt `intersect_bounded` an seine Stelle, mit den verfolgten Punkten als Bereich. Die Schranke `ON_CURVE` gilt dann als `pipeline_tol`.
- Zählung der Umläufe (`HullFace::turns`, `chart`): Ovale werden im runden Raum gezählt (`round_map`). Die Umlaufzahl ändert sich unter der Abbildung nicht.

### 2.3 Weg 2B: die Versatzfläche

```rust
// face_ops/offset_fit.rs (neu)
pub struct OffsetFit { pub surface: Surface, pub error: f64, pub spans: (usize, usize) }
pub fn offset_fitted(s: &Surface, same_sense: bool, d: f64, range: UvRect, tol: &Tolerance)
    -> Result<OffsetFit, OffsetError>;
pub enum OffsetError { Curvature { at: DVec3, radius: f64 }, Pole, Inaccurate, TooExpensive }
/// Kleinster Krümmungsradius zur Seite `d` im Bereich, mit unterer Schranke.
pub fn least_radius(s: &Surface, same_sense: bool, side: f64, range: UvRect) -> Option<f64>;
/// Natürliche Fortsetzung einer NURBS-Fläche über ihren Bereich hinaus (Bézier-Randstück).
pub fn extended(d: &NurbsSurfaceData, range: UvRect) -> Result<NurbsSurface, KernelError>;
```

Exakter Punkt der Versatzfläche: `O(u,v) = S(u,v) + d·n(u,v)`.

- **Ovaler Zylinder und Kegel:** Die Normale ist längs jeder Mantellinie gleich. Die Versatzfläche ist also eine Regelfläche, **in v exakt linear**. Zu nähern ist nur die Kurve in u, einmal beim Zylinder, am unteren und oberen Rand beim Kegel mit gemeinsamen Knoten.
- **Freiform:** bikubische Hermite-Stücke auf den Knoten von `S`. Punkte und erste Ableitungen von `O` sind exakt aus den zweiten Ableitungen von `S` (`derivs`, Grenze `MAX_SURFACE_DERIV` = 2), die gemischte Ableitung aus Differenzen. Ein Stück mit zu großem Fehler wird in der Richtung halbiert, in der er größer ist. Knoten gelten für die ganze Zeile oder Spalte.
- **Pole** (Ellipsoid): Die Reihe am Pol fällt auf `P + d·n(P)`; die Normale liefert `nurbs_surface/pole.rs`. Weicht sie je nach Richtung ab (echte Spitze), kommt eine Meldung.
- **Glatte Knoten:** Hat `S` innen einen Knick (C0), wird die Fläche dort als zwei Flächen behandelt oder abgelehnt.

**Fehlernachweis.**
1. Je Stück 4×4 innere Stellen: Abstand der genäherten zur exakten Versatzfläche, **Punkt gegen Punkt** beim selben Parameter. Das ist eine Schranke in beide Richtungen. Grenze `0,5 · NURBS_FIT_TOL` = 5e-6 mm, dieselbe Reserve wie bei `march.rs` (`SKIN_TOL`).
2. Danach unabhängig davon ein versetztes Raster 5×5. Liegt es über 7,5e-6 mm, wird weiter geteilt.
3. Am fertigen Körper: Der Abstand der neuen Fläche zur alten muss `|d|` ± 5e-5 mm sein (`check_distance` der Schale, für Versetzen neu).

Das ist eine dichte Messung, **kein Beweis**: Für eine strenge Schranke bräuchte es dritte Ableitungen von `S`. So steht es auch im Kopf von `march.rs`. Die Modelltoleranz 1e-6 wird bewusst nicht erreicht; der Körper gilt danach als Freiform und rechnet mit `pipeline_tol`.

**Selbstüberschneidung und Krümmung.**
- Örtlich: Der Versatz klappt um, sobald `d · κ ≥ 1` zur Seite der Bewegung. `least_radius` rechnet für Ovale geschlossen (Zylinder `b²/a`, hier 100/16 = 6,25; Kegel am engsten Rand) und nutzt für Freiform `curvature_bound.rs`. Zugelassen wird bis zum 0,999-fachen (`FREEFORM_CURVATURE_MARGIN`). Belegt durch T-C1: Der kleinste Krümmungsradius des Ellipsoids 30/20/16 ist 256/30 = 8,53; innen 3 geht, innen 10 scheitert in Fusion. [R]
- Geprüft wird nur der **benutzte** Bereich samt Verlängerung bis zum Nachbarn, nicht der ganze Träger.
- Global (zwei entfernte Teile laufen ineinander): Bei der Schale entscheidet die Anordnung mit der Abstandsregel. Beim Versetzen prüft `overlap::crossing` nicht benachbarte Flächen; ein Treffer ist eine Meldung.

**Rand und neue Schnittkanten.**
- Ovale Träger sind unbegrenzt; ihr Bereich reicht bis zum Nachbarn plus Zugabe.
- Freiform: Ist der Träger größer als die Fläche (halbes Ellipsoid), reicht er selbst. Sonst setzt `extended` das letzte Bézier-Stück fort. Das ist die Regel von Fusion (Boden +2 gibt genau das weitergeführte Ellipsoid). Grenze: höchstens die halbe Stücklänge und nur, solange Gewichte positiv bleiben und die Normale nicht umklappt. Danach Meldung.
- Neue Kanten sind Schnittkurven der neuen Träger (`intersect_bounded`, sonst `intersect_nurbs`).
- An **glatten** Kanten berühren sich beide Versatzflächen nur; der Schnitt findet sie nicht. Dort ist die neue Kante die alte, um `d·n` versetzt. `offset_edge` (`shell.rs:634`) bekommt dafür einen genäherten Zweig, `same_curve` (`arrange.rs:44`) einen Vergleich an Stützstellen.

**Einbau.**
- `offset_surface` bleibt für runde Flächen wie es ist. Ein neues `offset_carrier` ruft bei `None` und ovaler oder freier Fläche `offset_fitted`.
- Beim Versetzen darf nicht für jeden Zwischenschritt eine Fläche angepasst werden. Die Hülle bekommt einen gedachten Träger: `implicit = signed_distance(S) − s·d`, Normale vom Fußpunkt. Nur bei `s = 1` entsteht die NURBS.

```rust
// face_ops/hull.rs
pub(crate) enum Track { Exact(Surface), Offset { base: Surface, by: f64 } }
impl Track { fn implicit(&self, p: DVec3) -> f64; fn normal_at(&self, p: DVec3) -> DVec3; }
```
- Körper mit Freiform gehen durch einen **strengen** Umbau: Kein Ring darf sich umkehren, keine Kante verschwinden. Sonst Meldung. Fusion verhält sich hier ebenso („große Änderung der Topologie“). Der volle Weg über Umlaufzahlen bleibt den runden und ovalen Flächen vorbehalten.
- **Schale:** `arrange_in` und `SkinRule` rechnen mit Abständen und sind im Kern unabhängig von der Flächenart. Neu nötig: `patch_face` und `patch_near` für Ovale und NURBS, `feet` über `elliptic_stationary_points` und `closest`.

### 2.4 Meldungen

| Schlüssel (neu, de und en) | Wann |
|---|---|
| `kernel-face-op-offset-curvature` | `d` erreicht den Krümmungsradius; nennt Fläche und größtes Maß |
| `kernel-face-op-topology` | strenger Umbau scheitert; Rat: kleineres Maß |
| `kernel-face-op-extend-freeform` | Nachbar lässt sich nicht verlängern |
| `kernel-face-op-offset-inaccurate` | Fehlergrenze oder Arbeitsgrenze (`MAX_CONTROL_TOTAL`) erreicht |

### 2.5 Verworfen

- **Eigener Flächentyp „Versatzfläche“:** exakt, aber jeder Schnitt, Export und jede Anzeige müsste ihn kennen.
- **Oval als Oval mit größeren Halbachsen:** falsch, der Fehler liegt bei r 2 weit über der Toleranz.
- **Ausgleich nach kleinsten Quadraten über die ganze Fläche:** schwingt an engen Stellen und lässt sich nicht örtlich verfeinern.

### 2.6 Folgen

Flächenmarken: Versetzte Flächen behalten ihre Marke, bei der Schale gilt weiter `innen/…` und `aussen/…`. Bezüge bleiben gültig; ein Bezug, der eine ovale Fläche verlangt (Achse, Mittelpunkt), findet nach dem Versetzen eine Freiformfläche und meldet das, wie in Fusion [V]. STEP-Export schreibt sie als B-Spline-Fläche wie jede andere.

### 2.7 Tests

Für den ovalen Zylinder gibt es exakte Werte [R]: Umfang 82,772550, Fläche 160π; versetzte Grundfläche `A + P·d + π·d²`.

| Fall | exakt gerechnet | Fusion |
|---|---|---|
| Mantel +2 / −2 | 20422,989 / 10490,283 | 20422,989 / 10490,283 |
| Schale innen 1, oben offen | 2811,953 | 2811,933 |
| Schale außen 1, oben offen | 3165,993 | 3165,981 |
| Schale geschlossen, innen 1 | 3234,976 | 3235,020 |
| Deckel +2 | 16084,954 | 16084,954 |

**Folge:** Fusion weicht bei Schalen selbst bis 0,044 mm³ vom exakten Wert ab. Unsere Tests prüfen gegen den exakten Wert (Grenze 0,002) und gegen Fusion nur auf 0,1. Eine Grenze von 0,01 gegen Fusion wäre falsch.

- Ovaler Kegel: Mantel ±2 12994,395 / 5389,684; Deckel +2 9031,404; Schale 2216,061 / 2599,573 / 2306,309.
- Ersetzen mit 10° (T-C2 Nachtrag): 15079,645 / 8792,280, Flächen bleiben oval. Verschieben: Mantel x+5 15079,645, Deckel z+5 17592,919 und 9325,876, Platte 46053,096 unverändert und 49053,096.
- Ellipsoid ganz: innen 1 / außen 1 5694,315 / 6258,748. Gegenprobe ohne Fusion: Nach Steiner folgt daraus S = 5972,34 und M = 282,22 [R]; außen 2 muss 2S + 4M + 33,51 ergeben.
- Halb: 2847,120 / 7744,991 / 3129,425; geschlossen 4574,011; innen 10 Meldung; Boden +2 / −2 23856,353 / 16355,890; Fläche +2 / −2 26659,710 / 14681,519.
- Splinequader offen, innen 1, scharf: 2763,342 (11 F).
- Eigenschaftstest für `offset_fitted`: hin und zurück um `d` trifft die alte Fläche auf 2e-5; 200 zufällige Ovale und Freiformflächen.

### 2.8 Risiken

- Zwei fast parallele Freiformflächen (Wand und ihre Versatzfläche) im Booleschen Schnitt: Laufzeit und `MAX_SUBDIVISION_DEPTH`. Die Schale kennt die Paare und kann sie als `Apart` melden (heute `|_, _| false`).
- Körper mit modellierten Gewinden haben viele Freiformflächen; sie fallen in den strengen Umbau. Dort gelten weiter die eigenen Wege aus `thread_form`. T-C1 für Gewindekörper wird nur geöffnet, wenn die bewegte Fläche keine Gänge berührt.

## 3. Rundung und Fase an ovalen und freien Flächen

### 3.1 Befund

Die Rollkugel für Freiform **gibt es schon** (`march.rs`, Task 15). Gezogene Ellipsen lassen sich heute runden (`tests/blend_freeform.rs`, `ellipse_fillets_and_chamfers_give_valid_bodies`), weil sie als NURBS geführt werden. Ovale Flächen werden nur an zwei Stellen abgelehnt [G]:
- `blend/mod.rs:533-538` über `elliptic::unsupported_at` (Festlegung F6),
- `blend/section.rs:267-271` in `check_curvature`.

`implicit`, `project`, `normal` und die Krümmung (`elliptic.rs:71`) sind für Ovale exakt vorhanden. T-C4 ist deshalb deutlich kleiner als im Bestand geschätzt.

### 3.2 Weg

- Sperren entfernen. `check_curvature` rechnet für Ovale mit `Surface`-Krümmung am Fußpunkt wie `check_freeform_curvature`. `march_geom` behandelt Ovale als `freeform`.
- Enden, Nähte und Ecken kommen aus Teil 1 (K1, K2). Die Rundung am Deckel eines Ovals liegt meist symmetrisch; die gedrehte Naht muss trotzdem gehen.
- Aus Punkt 2 wird wiederverwendet: `least_radius` für die Vorabprüfung mit Nennung des größten Radius, und der gedachte Träger `Track::Offset` als Startwert in K6.
- **Schale „Abgerundet“ (T-C3):** Rohr um die Kante als Freiform.

```rust
// face_ops/pipe_fit.rs (neu)
/// Rohrstück vom Radius `t` um eine beliebige Kante, zwischen den Versatzrichtungen beider Nachbarn.
pub(super) fn pipe_fitted(e: &Edge, normals: &dyn Fn(f64) -> [DVec3; 2], t: f64, tol: &Tolerance)
    -> Result<(Surface, [Curve; 2]), FaceOpError>;
```
  Die Fläche entsteht mit `skin_sided` aus Kreisbögen, die Ränder sind die versetzten Kanten aus 2.3. `pipe` (`shell.rs:616`) bleibt für Gerade und Kreis. Kugeln an den Ecken bleiben Kugeln (`corner_balls`), gemessen am Splinequader: 8 Kugeln, 10 Zylinder, 4 Freiform. Grenze: konkave Kanten runden nicht, und `t` muss unter dem Krümmungsradius der Kante auf der Innenseite des Rohrs bleiben, sonst Meldung.

Verworfen: Ovale vorab in NURBS umwandeln. Das ginge schneller, verliert aber die exakte Fläche im Ergebnis; laut Messung bleibt der Rest des Körpers oval.

### 3.3 Grenze, die nicht wie Fusion wird

Oval 32×20, Rundung **7** oben: Der Radius liegt über dem kleinsten Krümmungsradius 6,25. Fusion baut die Fläche in mehreren Stücken (7 F, 14309,721). Rechnet man die Rollkugel ohne Umklappen weiter, ergibt sich 14312,557 [R], also 2,8 mm³ mehr. Fusion macht an den Spitzen demnach etwas anderes, und welche Regel gilt, zeigt die Messung nicht. **Hier kommt eine Meldung** mit dem größten möglichen Radius. Eintrag als begründete Abweichung.

### 3.4 Tests

| Fall | exakt gerechnet [R] | Fusion |
|---|---|---|
| ovaler Zylinder, Rundung 2 oben | 15011,002 | 15011,000 (4 F) |
| Fase 2 oben | 14922,477 | 14922,477 |
| Rundung 2 oben und unten | 14942,359 | 14942,357 (5 F) |
| Rundung 6 oben | 14505,228 | 14505,229 |
| Rundung 7 oben | – | 14309,721; bei uns Meldung |
| Loch, Rundung 2 / Fase 2 | 30899,990 / 30799,529 | 30899,991 / 30799,529 (8 F) |
| Zapfen, Fußrundung 2 | 46126,558 | 46126,560 (9 F) |
| Schale außen 1 rund, offen / geschlossen | 3147,183 / 3716,942 | 3147,183 / 3716,942 |

Formel: Zwickelfläche `(1 − π/4)·r²` mal `P ∓ 2π·0,22337·r`. Dazu nur gegen Fusion: ovaler Kegelstumpf 8775,328 / 8721,777 / 8669,439, Rundung 6 und 7 Meldung; Schale rund: ovaler Kegel 2729,979 (8 F), Halbellipsoid 5141,088 (6 F), Splinequader 4192,382 (32 F), innen rund 2811,947 wie scharf.

## 4. Teilen, Silhouette, Ziel „Bis“

### 4.1 Ovale als Werkzeug und Ziel (T-C16)

- **Werkzeugkörper:** `cutter.rs:158` `from_face` baut den runden Körper zu `round_counterpart` und staucht ihn mit `round_unmap`. `Solid::stretched` (`scale.rs:70`) liefert dabei exakte ovale Flächen; es wird `pub(crate)`. Schnitte von Ovalen mit Ebene, Zylinder und Kegel rechnet `elliptic_pair.rs` schon.
- **Silhouette:** `section.rs:871` `elliptic_lines` kann die Umrisslinien quer zur Achse bereits; nur `parting.rs:560-566` lehnt ab. `outline_curves` bekommt den allgemeinen Fall: Im runden Raum mit der abgebildeten Normalbedingung ist es dieselbe Gleichung `cos(u − m) = c` wie beim runden Kegel. Damit gehen auch schräge Richtungen.
- **Wände:** `is_wall` (`parting.rs:151`) und `Wall` nehmen den ovalen Zylinder längs der Ansicht auf. Das gibt Silhouette Z in halber Höhe. Der ovale Kegel bei Z hat weder Umriss noch Wand: „Volumenkörper“ Meldung, „Nur Flächen“ unverändert, beides wie Fusion.
- **Freiform:** neue Umrisssuche. Nullstellen von `g(u,v) = (S_u × S_v)·view` auf den Bézier-Stücken einschließen, verfolgen, mit `NurbsCurve::fit` annähern.

```rust
// boolean/outline.rs (neu)
pub(crate) fn nurbs_outline(d: &NurbsSurfaceData, view: DVec3, tol: &Tolerance)
    -> Result<Vec<Curve>, SectionError>;
```
  `Body::new` (`parting.rs:213`) lässt Freiform dann zu; `gap()` nutzt `pipeline_tol`. Liegt `g` auf einem Stück überall nahe null (Fläche längs der Ansicht), Meldung.
- **Freiform als Teilungswerkzeug** ohne Verlängerung: über `trim_by_sheet` (4.2). Mit „Erweitern“ nur, soweit `extended` reicht, sonst Meldung.

### 4.2 „Bis“ an Torus, Oval und Freiform (T-B4, T-C17)

Heute scheitern sie an drei Stellen [G]: `hole_target.rs:290-296` (`hits`), `:61-64` (Ovale), `:665` (`body`, Hilfskörper).

- **Treffer:** `curve_surface_roots` (`boolean/roots.rs:87`) schneidet eine Gerade mit jeder Flächenart. `hits` ruft sie mit dem Bereich des Körpers. Die runden Flächen behalten ihre Formeln.
- **Abdeckung:** `floor` nimmt je Randgerade höchstens einen Treffer an (konvexer Körper). Beim Torus sind es bis zu vier. Neu: vom Achstreffer aus stetig nach außen verfolgen und den jeweils nächsten Treffer nehmen; reißt die Folge ab oder verlässt sie den Flecken, „nur teilweise“.
- **Boden:** Statt eines Hilfskörpers je Flächenart wird das Bohrwerkzeug direkt am Flächenstück abgeschnitten.

```rust
// face_ops/sheet_trim.rs (neu, öffentlich über face_ops)
/// Der Teil von `body` vor dem Flächenstück `sheet` (gegen `dir`); `sheet` wird zu seinem Deckel.
/// Fehler, wenn das Stück den Körper nicht ganz durchtrennt.
pub fn trim_by_sheet(body: &Solid, sheet: &FaceGeom, dir: DVec3, cap: FaceTag, tol: &Tolerance)
    -> Result<Solid, FaceOpError>;
```
  Bausteine sind vorhanden: `mutual_sections`, `split_face`, `sew`, `validate_with`. Zylinder, Kegel, Kugel und Ebene bleiben beim alten Weg.
- Die Meldung `hole-error-target-elliptic` entfällt; `hole-error-target-surface` bleibt für Lagen, die nicht rechnen. Fehlertext bei Teiltreffer wie heute (`partial()`).
- Verworfen: Vollkörper aus Torus und Freiform bauen. Eine Freiformfläche begrenzt keinen Körper.

### 4.3 Sonderfälle T-C13

| Fall | Weg |
|---|---|
| Kegelspitze genau auf einem Zylindermantel, oval | Paar in den runden Raum des Kegels abbilden, Spitze als bekannten Haltepunkt vorgeben. Die Richtungen der Äste folgen dort aus der Tangentialebene des Zylinders. Für runde Paare geht es schon (`tests/quadric_cones.rs:270`). |
| Extreme Faktoren (100; 0,02; 1) | Schnitt im runden Raum (`in_the_round`) auch für Ebene–NURBS und Oval–Quadrik versuchen, bevor abgelehnt wird. Bleibt es ungelöst: Meldung. |
| Kegel schräg gestreckt | bleibt Freiform; Durchdringung geht, reine Berührung bleibt Meldung. |
| Überlappung ≤ 1e-4 mm | nicht hier. Gehört zu Prädikaten und Toleranzen in Etappe 6; bis dahin Meldung. |
| Sehr flache Körper in der Zeichnung | nicht im Kernel; Meldung bleibt, Abweichung begründen. |

### 4.4 Folgen und Tests

Neue Teilflächen erben ihre Marken wie bei runden Werkzeugen. Alte Dateien mit einem Fehler an diesen Schritten rechnen nach dem Öffnen.

- T-C16: 6065,779 + 20934,221 (nachgerechnet: Grundfläche 404,385 · 15 [R]) und 4145,460 + 22854,540; Oberseite 7 F; Mantel mit z = 12 4 F; Silhouette X und Y 2 × 7539,822 und 2 × 4398,230, nur Flächen 6 F; Z 2 × 7539,822, Kegel Meldung; höherer Quader ohne „Erweitern“ Meldung, mit 16175,410 + 55824,590; Halbellipsoid X 5 F.
- Ellipsoid Silhouette Z: exakt 2 × 20106,193. Fusion misst 20105,993 + 20105,848 und verfehlt damit die eigene Summe um 0,5 mm³; geprüft wird gegen den exakten Wert.
- T-B4, T-C17: Torus 195,635; Freiform 153,595; Oval 154,545; Meldung bei Torus x 30, 49, 51, Oval x 41, Freiform x 44. Zylinder 159,176 und Kugel 132,874 unverändert.

Risiken: Der Umriss einer Freiformfläche kann sich kreuzen (Sattel); dort Meldung. Bei `trim_by_sheet` darf der Rand des Flächenstücks den Bohrungsrand nicht berühren (`RIM_TOUCH`).

## 5. Was voraussichtlich nicht genau wie Fusion wird

| Fall | Was geschieht |
|---|---|
| Rundung am Oval über dem kleinsten Krümmungsradius (r 7, T-C4) | Meldung mit größtem Radius |
| T-C14, O-A-II 4505: gekrümmte Flächen berühren sich, ohne Nachbarn zu sein | geht; auch die Bohrung von innen an runder Wand mit beiden Nähten auf der Berührlinie (6c) |
| Ecke aus drei Rundungen mit Freiform oder verschiedenen Radien | Meldung |
| Ecke mit konvexer und konkaver Rundung zugleich | Meldung |
| Fase über die Kegelspitze (Fall 13) | Meldung; in Fusion nicht gemessen |
| Versatz mit geänderter Topologie an Freiform | Meldung, wie Fusion |
| Freiform weit über ihren Rand verlängern | Meldung; wie weit Fusion geht, ist nicht gemessen |
| Rundungen aus STEP ohne Rolle beim Versetzen neu bilden | Zylinder, Torus und Kugel ja, Freiform Meldung |
| Überlappung ≤ 1e-4 mm, sehr flache Körper in der Zeichnung, extrem gestreckter Ring mit Bohrung | Meldung, teils Etappe 6 |
| Volumen von Schalen an Ovalen | wir rechnen genauer als Fusion (bis 0,044 mm³ Unterschied) |

## 6. Aufgaben

Größe: **S** eine Stelle, **M** mehrere Funktionen, **L** neues Modul mit eigener Testreihe. Jede Aufgabe beginnt mit dem Test, der den Fehler zeigt, und endet mit grünen Tests von `planora-kernel`; alte Volumen und Marken der vorhandenen Tests dürfen sich nicht ändern.

| Nr | Aufgabe | Größe | Braucht | Fertig, wenn |
|---|---|---|---|---|
| 4.1 | `EndCut` auf Liste umbauen, ohne neues Verhalten | M | – | alle Tests unverändert grün |
| 4.2 | K1 Kantenzug und K2 Naht | L | 4.1 | O-A2 8 bis 11, T-C7, T-C15 Runden; Naht gedreht |
| 4.3 | K5 verschwindende Fläche | M | 4.1 | M-F2, alle k- und e7-Fälle |
| 4.4 | K3 Abschlusskette | L | 4.1 | M-E1, dazu schräge Plattenseite |
| 4.5 | K4 allgemeine Gehrung, Volumenschätzung | L | 4.4 | M-F1; `face_paste.rs:528` umgestellt |
| 4.6 | K6 Bahn über die Leitkurve, schräge Enden | L | 4.2, 4.4 | O-A2 13; Freiformkante an schräger Ebene |
| 4.7 | Rundungen entfernen und neu bilden, Verjüngung | L | 4.5 | acht Fälle T-B29, T-C15 beim Ändern |
| 5.1 | Ovale runden und fasen | M | 4.2 | Tabelle 3.4 ohne Schale, Meldung bei r 7 |
| 5.2 | Ovale in der Hülle: Ersetzen, Verschieben, Deckel | M | – | T-C2 Nachtrag, Deckel +2 |
| 5.3 | `offset_fitted`, `least_radius`, `extended` | L | – | **fertig**, siehe Abschnitt 8 |
| 5.4 | Mantel und Freiform versetzen, `Track`, strenger Umbau | L | 5.2, 5.3 | **fertig** ohne die erste Lücke, siehe Abschnitt 8 |
| 5.5 | Schale an Oval und Freiform, scharf | L | 5.3 | **fertig**, siehe Abschnitt 8 |
| 5.6 | Schale „Abgerundet“ | M | 5.5 | **fertig**, siehe Abschnitt 8 |
| 5.7 | Ovale teilen, Silhouette für Ovale | M | – | **fertig**, siehe Abschnitt 8 |
| 5.8 | `trim_by_sheet`, „Bis“ | M | – | **fertig**, siehe Abschnitt 8 |
| 5.9 | Umriss von Freiform, Freiform als Werkzeug | L | 5.8 | **fertig**, siehe Abschnitt 8 |
| 5.10 | Sonderfälle T-C13 | M | 5.7 | **fertig**, siehe Abschnitt 8 |
| 5.11 | Texte de/en, `offene-punkte.md`, Abweichungen aus Abschnitt 5 | S | alle | **fertig**, siehe Abschnitt 8 und 9 |

**Reihenfolge:** 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, dann 5.1. Unabhängig davon können 5.2, 5.3, 5.7 und 5.8 laufen, sie berühren `blend/` nicht. Den größten Nutzen für wenig Arbeit bringen 4.2, 5.1, 5.7 und 5.8.
**Abbruchregel:** Besteht 4.6 oder 5.9 die Messwerte nicht, bleibt dort die heutige Meldung. Alle übrigen Aufgaben hängen nicht daran.

## 7. Vor dem Bau zu klären

1. Ein Test je Ursache U1 bis U6, der genau die genannte Meldung zeigt. U1 bis U6 sind am Code gelesen, aber nicht ausgeführt.
2. Naht am Bolzen in T-C7: Liegt eine Mündung auf der Naht des Bolzens, enden dort zwei Nähte an einer Ecke. K1 muss das als Naht erkennen.
3. Nachmessen in Fusion, wenn Zeit ist: Fase in Fall 13; Verlängerung einer Freiformfläche, deren Bereich an der Kante endet; Schale am Oval mit Dicke zwischen 6,25 und 10. Bis dahin gilt die Meldung.

## 8. Nach dem Bau: Abweichungen und offene Lücken (28.12.2026)

**Feste Regel: Eine Versatzfläche entsteht immer aus der ursprünglichen Fläche, nie aus einer schon versetzten.** Hin und zurück um dasselbe Maß trifft sonst nur auf bis zu 6e-4 mm (siehe 5.3). Innerhalb eines Schritts hält der Umbau das ein. Zwei Schritte „Fläche versetzen“ hintereinander gehen weiter von der Fläche des ersten Schritts aus; ein Merker dafür ist bewusst nicht eingebaut.

**Die drei Lücken aus 4.7:**

1. Eine einzelne Wand versetzen, wenn oben und unten ungleich geneigt ist: **erledigt in Paket 6c** (`face_ops/bar_round.rs`). Nach dem Versatz liegen die beiden Fugen an der Ecke auseinander, 0,0175 mm je mm Versatz; die Trennkurven der drei Zylinder kreuzen sich innerhalb der Rundung r 5. Ist die Ecke ringsum nach außen gewölbt, nimmt jede Kante für sich weg, was außerhalb ihrer Rundung liegt. Test `one_wall_moves_over_a_split_taper`: 23062,488 / 22769,641 / 21891,091 mm³ bei +1 / +0,5 / −1 mm, unabhängig in Scheiben nachgerechnet, nicht in Fusion gemessen. Läuft eine der Wände nach innen gewölbt, bleibt die Meldung `kernel-face-op-rounds-miss`.
2. Schale an einem Körper mit einer Fase am stehenden Deckel: **gelöst** (5.5).
3. Schale „Abgerundet“ über einer elliptischen Kante: **gelöst** (5.6), auch an einem schrägen Schnitt.

**5.4 Versetzen** (`face_ops/rebuild.rs`, `tests/face_offset_free.rs`):
- Statt `Track` in der Hülle gibt es einen eigenen „strengen Umbau“: dieselben Ecken, Kanten und Flächen, jede Fläche mit ihrem Versatz, keine Boolesche Rechnung. Ecken und Kantenpunkte wandern auf dem genauen Abstand zur alten Fläche; erst danach entsteht die genäherte Fläche. Verschwindet eine Kante oder laufen zwei Flächen ineinander, kommt die neue Meldung `kernel-face-op-topology`, wie in Fusion.
- Zum Schluss wird an bis zu 64 Stellen je Fläche nachgemessen, dass sie überall um ihr Maß neben der alten liegt (Spielraum 2e-5 mm).
- Eine Freiformfläche ohne Marke, die glatt an die gewählte Fläche anschließt, könnte eine Rundung sein: Meldung.
- Der Abbruch wirkt während der Rechnung (Test `cancelling_stops_the_offset`).
- **Laufzeit** (Testbau, `opt-level 1`): Versetzen eines Ovals etwa 0,1 s, des Ellipsoids 0,9 bis 1,5 s. Weitere Boolesche Schnitte an der versetzten Fläche (Bohrung längs und quer, Quader): Oval 0,06 bis 0,2 s, Splinequader 0,06 bis 0,4 s, Ellipsoid mit 128×64 Stücken 0,4 bis 1,0 s. Eine gröbere Teilung war nicht nötig, die Fehlergrenze ist unverändert.
- **Ausnahme:** Fast gleich gekrümmte Flächen in festem Abstand (Rohr um die alte Kante gegen den alten Mantel) überschreiten die Arbeitsgrenze des Flächenschnitts. Darum baut die Schale den Körper ohne Schnitt zusammen.

**5.5 Schale scharf** (`Job::skin_rebuilt`, `Job::join`, `tests/shell_free.rs`):
- Hohlraum und gewachsener Körper sind strenge Umbauten; entfernte Flächen haben den Versatz 0. Der Rand des Hohlraums wird zum Loch in der geöffneten Fläche. Berühren sich die Ränder (zwei benachbarte Öffnungen) oder hat die Öffnung Löcher, rechnet der Boolesche Schnitt.
- Körper ohne ovale und freie Flächen gehen weiter den alten Weg. Nur wo er bisher scheiterte, folgt der Umbau. So gelingt jetzt auch die Wand außen an einem runden Kegelstumpf mit offener schmaler Seite.
- `check_distance` misst beim Umbau zusätzlich an Rand und Innerem jeder neuen Fläche.
- Eine Spitze eines ovalen Kegels bleibt eine Meldung.

**5.6 Schale abgerundet** (`face_ops/round_out.rs`):
- Zuerst wird der scharf gewachsene Körper mit der Wanddicke gerundet; das ist genau das Rohr um die alte Kante. Kann das Runden eine Ecke nicht (Freiformkante trifft Freiformkante oder Gerade), entsteht die Haut Stück für Stück: Flächen, Rohre, Kugeln. Alle Kanten müssen dafür nach außen zeigen; sonst Meldung.
- Bei Öffnungen wächst der Körper dort erst um 2·t weiter und wird danach in der Ebene der Öffnung abgeschnitten. Gekrümmte Öffnungen und Körper, die über die Ebene hinausreichen, bleiben bei der Meldung.
- Das geschlossene Halbellipsoid hat 5 Flächen, in Fusion 6: Fusion teilt eine Fläche. Das Volumen stimmt.

**Nicht in Fusion gemessen**, sondern unabhängig gerechnet: alle Werte am Splinequader (sein Spline ist ein natürlicher und verläuft anders als der von Fusion: 14693,312 statt 14900,945), die Schale beidseitig, mit Querloch, mit Deckelrundung, an gekippten Eckrundungen, am schrägen Schnitt und am runden Kegelstumpf. Bei abgerundeten Wänden dient die Steiner-Formel V + S·t + M·t² + 4π/3·t³ als Gegenprobe.

**5.7 Teilen und Silhouette:**
- Das ovale Werkzeug entsteht rund in den Koordinaten seiner Fläche und wird mit `Solid::stretched` gestaucht. Seine Naht zählt bei der Frage „reicht das Werkzeug?“ nicht als Loch (`is_seam`).
- Die genaue Trennhöhe an schrägen Deckeln wird nur bei ovalen Wänden gerechnet. Bei runden bleibt der alte Weg, damit sich alte Modelle nicht ändern.

**5.8 „Bis“:**
- Ovale Ziele laufen über den alten Hilfskörper (rund gebaut, dann gestaucht), nicht über `trim_by_sheet`. Torus und Freiform nutzen `trim_by_sheet`.
- Die Funktion hat statt `dir` ein Paar `(keep, facing)`: ein Punkt, dessen Seite bleibt, und die Richtung, zu der die Schnittfläche zeigen muss. Ohne das zweite schnitt bei einem Loch, das teils außen beginnt, die vordere Flächenhälfte mit.
- Fusions Volumen sind hier nur auf etwa 0,2 mm³ genau (Zylinder 159,176 statt 159,136, Kugel 132,874 statt 132,847). Die Tests prüfen gegen das Integral und gegen Fusion nur auf 0,2.

**5.3 Versatzfläche** (`face_ops/offset_fit.rs`, `tests/offset_fit.rs`):
- Signatur ohne `tol`: Die Fehlergrenzen sind fest (5e-6 auf 4×4, 7,5e-6 auf 5×5 Stellen je Stück). Die Parameter der neuen Fläche sind die der alten.
- `OffsetError` hat zusätzlich `Kink` (Knick in der Fläche) und `Range` (Verlängern geht nicht). Die Meldung dazu heißt `kernel-face-op-offset-corner`.
- **Hin und zurück um `d` trifft nicht auf 2e-5**, sondern auf bis zu 6e-4 mm (200 zufällige Flächen, `d` bis zum Doppelten der Halbachse). Grund: Die Annäherung hält den Ort auf 7,5e-6, ihre Normale aber nur auf bis zu 9e-5 rad, und der Rückweg vergrößert das mit `d`. Der Test prüft genau diesen Zusammenhang. Folge für 5.4 und 5.5: immer von der **ursprünglichen** Fläche aus versetzen, nie eine schon versetzte noch einmal.
- `least_radius` liefert eine sichere untere Schranke nur, wenn die engste Stelle zur gefragten Seite zeigt und die Schrankensuche in 4096 Schritten fertig wird, sonst den kleinsten gemessenen Wert. `offset_fitted` sucht die Schranke erst ab 95 % des Radius, weil sie bis zu mehrere Sekunden kostet.
- Bei ovalen Kegeln gehört die Spitze nicht in den Bereich (`Pole`), auch nach außen nicht.
- Größe: Ovale brauchen je nach Form etwa 10 bis 260 Stücke rundum. Freiform braucht oft 40×40 bis 130×130 Stücke, das Ellipsoid 128×64; der Bau dauert dort im Testbau etwa 2 s. Für Boolesche Schnitte in 5.4 und 5.5 ist das viel, dort zuerst die Laufzeit messen.

**M-F3, Kegelspitze im Material** (`face_ops/paste.rs` `tipped`, 29.12.2026): Liegt die Spitze vor dem Ende des verlängerten Werkzeugs, schrumpft sein Deckelkreis auf sie und der Deckel entfällt. Der Umweg über einen angesetzten Kegel ging nicht, weil eine Naht am alten Kreis stehen blieb. Gilt nur für Löcher.

**5.9 Freiform teilen** (`face_ops/free_outline.rs`, `face_ops/free_split.rs`, `tests/parting_free.rs`):
- Der Umriss entsteht nicht auf Bézier-Stücken, sondern auf einem Raster über den Parameterbereich (mindestens 32 Zellen je Richtung, bis 512). Vorzeichenwechsel werden genau nachgerechnet und zu Kurven verbunden, die höchstens 5e-6 mm neben dem Umriss liegen. Knickt eine Kette, wird das Raster feiner; bleibt der Knick, kreuzen sich dort zwei Umrisse: Meldung.
- Eine gezogene Fläche längs der Ansicht zählt als Wand.
- Als Werkzeug dient das Flächenstück selbst (`split_by_sheet`), nicht `trim_by_sheet`: Beide Seiten entstehen in einem Gang, auch wenn das Werkzeug ganz im Körper liegt oder der Körper Hohlräume hat. Innen ist die Gegenseite der Außennormale.
- Das Halbellipsoid hat nach „Silhouette X, nur Flächen“ 4 Flächen, in Fusion 5: Fusion teilt eine Fläche des Körpers von sich aus (siehe 5.6). Das Ellipsoid in Z ergibt 2 × 20106,193.

**5.10 Sonderfälle** (`boolean/apex_section.rs`, `boolean/flat.rs`, `tests/stretched_corner_cases.rs`):
- Kegelspitze auf dem Zylindermantel: Jede Mantellinie des Kegels trifft den Zylinder in der Spitze und noch einmal; die zweite Stelle folgt aus einer linearen Gleichung. Die Kurve ist damit eine genaue rationale vierten Grades. Der Weg kommt nur zum Zug, wo die anderen ablehnen, und dort, wo die Kurve die Spitze längs der Kegelnaht verlässt. Er löst auch runde Paare, die bisher eine Meldung gaben.
- Extreme Faktoren: Statt einzelner Schnitte geht die ganze Verknüpfung in einen Raum, in dem der flache Körper in allen Richtungen gleich groß ist. Das geschieht nur nach einem Fehler und nur, wenn ein ovaler oder freier Körper mehr als 50-mal so lang wie dick ist.

**T-C14:** Die meisten Lagen gingen schon; die Einträge waren veraltet. `tests/touching_curved.rs` hält 13 davon fest.

Alle Werte zu 5.10 und T-C14 und die Werkzeugfälle aus 5.9 sind **nicht in Fusion gemessen**, sondern nachgerechnet.

**Punkt 18 (Paket 6e), eindeutige Kennungen je Körper:**

- **Stempel:** `Id` trägt Nummer und Stempel. Jede `Arena` zieht ihren Stempel aus einem Zähler, der im ganzen Programm läuft; er steht je Abschnitt, nicht je Element. `clone()` übernimmt die Abschnitte: Was es beim Kopieren gab, gilt in beiden Körpern, später Angehängtes nur in seinem. `truncate` macht die Kennungen der abgeschnittenen Elemente für immer ungültig.
- **Unsichtbar:** Vergleich, Hash, Ordnung und Ausgabe kennen nur die Nummer. Dateien (Format 54), Reihenfolgen und die Tests auf bitgleiche Körper bleiben, wie sie sind. `Id::is_same` vergleicht mit Stempel.
- **Umrechnung:** `counterpart` nennt das Element gleicher Nummer im anderen Körper, `nth` und `id_at` die Kennung zu einer hier gezählten Nummer. Benutzt beim Bewegen, Strecken und Wegräumen.
- **Fremde Kennung:** `get` und `contains` finden sie nicht. Der direkte Zugriff `arena[id]` bricht ab, mit Ort. `compute_feature` fängt das ab (`catch_foreign`, auch über Rechenfäden): Der Schritt scheitert mit Meldung, alles andere läuft weiter. Im ausgelieferten Programm entsteht dabei kein Absturzbericht.
- **Gefunden:** Nach einer Neuberechnung behielt die App Auswahl und Hervorhebung unter der alten Nummer, auch wenn dort jetzt eine andere Fläche lag. Beim Messen galt das für Eck- und Fangpunkte. Beides sucht jetzt das Element wieder (`measure_topo`). Im Kernel gab es keine Verwechslung, nur gewollte Nutzung gleicher Nummern.
- **Verworfen:** Stempel je Element (Speicher), Körper als Typparameter (jede Signatur), Prüfung nur im Testbau (im Programm bliebe die Verwechslung still).

## 9. Änderungen an alten Dateien (für die Versionshinweise)

Das Dateiformat ändert sich nicht. In Dateien aus dev.9 gibt es von den betroffenen Schritten nur Runden, Fase und das Verknüpfen von Körpern. Alle anderen Schritte sind neu in dev.10 und betreffen nur Dateien aus Zwischenständen.

**Schritte, die bisher einen Fehler trugen und nach dem Öffnen gelingen können** (danach folgende Schritte rechnen dann mit):

| Schritt | Lage | Aufgabe |
|---|---|---|
| Runden, Fase | geteilte Kanten und Kanten über eine Naht, Querloch, gekippte Bohrung | 4.2 |
| Runden | der Radius ist genau so groß wie die Fläche daneben; sie verschwindet | 4.3 |
| Runden, Fase | die Kante endet an einer Ecke mit mehr als drei Flächen, etwa ein Zapfen über der Plattenkante | 4.4 |
| Runden, Fase | zwei Kanten treffen sich schräg, auch in einer Innenecke | 4.5 |
| Runden | an einer Kegelspitze und an freien Kanten mit schrägem Ende | 4.6 |
| Runden, Fase | an ovalen Flächen | 5.1 |
| Verknüpfen | Kegelspitze auf der Wand eines Zylinders, extrem flach gedrückte Körper | 5.10 |
| Verjüngung | neben Rundungen und Fasen | 4.7 |
| Fläche versetzen, verschieben, ersetzen | neben schrägen Rundungen, an ovalen und (nur versetzen) freien Flächen | 4.7, 5.2, 5.4 |
| Fläche versetzen | eine einzelne Wand nach geteilter Verjüngung mit ungleichen Winkeln und runden Ecken | 6c |
| Schale | an ovalen und freien Flächen, mit Fase am Deckel, abgerundet über ovale Kanten, nach außen am runden Kegelstumpf mit offener schmaler Seite | 5.5, 5.6 |
| Muster und Spiegeln von Flächen | Loch mit gerundetem Rand, dessen Kopie über die Körperkante ragt | 4.5 |
| Bohrung „Bis“ | an Ring, ovaler und freier Fläche | 5.8 |
| Körper teilen, Fläche teilen, Silhouette geteilt | mit ovalen und freien Flächen | 5.7, 5.9 |
| Verknüpfen, Extrusion, Drehung u. a. mit Schnitt zweier Freiformflächen | Flächen, die nur knapp nebeneinander liegen oder stark schräg gezogen sind (bisher „nahezu tangential“ oder Arbeitsgrenze) | 6a.1 |
| Gewinde, modelliert | quer in eine enge Bohrung, Austritt an einer Freiformfläche | 6a.1 |
| Gewinde, modelliert | im Langloch, am ovalen Zapfen, auf dem glatten Rest neben einem anderen Gewinde | 6c, T-C5 |
| Runden, Fase | an der Stirn eines fertigen modellierten Gewindes, alle vier Kanten gewählt | 6d, T-C5 |
| Verknüpfen | zwei Körper berühren sich an einer Kante, an der ihre Wände in dieselbe Richtung laufen | 6d |
| Verknüpfen, Bohrung u. a. | Querloch durch ein fertiges Gewinde, dessen Schnittkurve ganz knapp vor dem Rand einer Flanke endet (15 von 1440 Lagen) | 6c |
| Verknüpfen | ebene oder runde Fläche mit einer Freiformkante, die zwischen eng liegenden Knoten weit ausholt | 6c, T-B14 |

**Schritte, die schon gelangen und jetzt etwas anderes ergeben:**

- **Verjüngung neben einer Fase:** Die Fase wird mit gleichem Abstand neu gesetzt, wie in Fusion. Bisher blieb sie liegen (T-D2, 23340,582 mm³).
- **Schnitte zweier Freiformflächen:** Die Startpunktsuche teilt in anderer Reihenfolge. Die Schnittkurven bleiben innerhalb der Toleranz, sind aber nicht mehr Ziffer für Ziffer dieselben (6a.1).
- **„Fläche versetzen“ am gebogenen Langloch:** Bisher verschwand das Loch ohne Meldung. Jetzt wandern beide Enden und der äußere Bogen mit, der innere Bogen behält seinen Radius (6c). Nicht in Fusion gemessen.
- **Modelliertes Gewindeloch in eine weite Querbohrung:** Der Gang endet in der Höhe des Wandendes, nicht erst am Rand der Bohrung (T-B9). Betrifft nur Zwischenstände, dev.9 kennt keine Gewinde.
- **Muster und Spiegeln von Flächen, „Optimiert“:** Die Kopie eines Kegellochs, dessen Spitze im Material liegt, fiel bisher ohne Hinweis weg. Jetzt ist sie da (M-F3).

**Geänderte Meldungen:** Beim Versetzen neben einer Rundung, die sich nicht mehr bilden lässt, nennt sie die Rundung.
