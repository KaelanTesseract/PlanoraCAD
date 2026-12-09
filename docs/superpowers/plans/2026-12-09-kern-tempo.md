# Kern-Tempo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Boolesche Operationen im Kern so beschleunigen, dass der Gridfinity-Messtest grün wird (Behälter 3×3×6 < 1 s, Grundplatte 6×6 < 3 s), bei unveränderten Ergebnissen.

**Architecture:** Drei Stufen, nach jeder wird gemessen: (1) Ebene–Kegel-Paare im Einprägen über den vorhandenen exakten Löser `plane_cone_conic` statt über den numerischen Schnittrechner; (2) ein Hüllquader-Index (`boolean/index.rs`), der überall dort, wo heute über alle Elemente geschleift wird, genau dieselben Kandidaten in aufsteigender Reihenfolge liefert; (3) Lage über Kanten weitergeben und Löcher im Umlauftest überspringen. Reserve: Parallelrechnen ohne Freiform (Task 9), nur wenn die Messung nach Task 8 die Grenzen reißt.

**Tech Stack:** Rust (Workspace PlanoraCAD), `planora-kernel`, `planora-compound` (Messtest), optional `rayon` (nur Task 9).

**Spec:** `docs/superpowers/specs/2026-12-09-kern-tempo-design.md`

## Global Constraints

- Messung: `cargo test -p planora-compound --release --test messung -- --ignored --nocapture`, Median aus 5, Grenzen 1 s / 3 s, beide Tests gleichzeitig wie im Testlauf.
- Kennwerte im Messtest bleiben unverändert (`BEHAELTER_3X3X6`, `GRUNDPLATTE_6X6`, `BEHAELTER_KLEIN`, `GRUNDPLATTE_KLEIN`). Weicht einer ab: anhalten, Dennis fragen, Referenz nicht anpassen.
- Grundregel des Index: An jeder Stelle genau den heutigen Filter nachbilden. Der Index liefert Kandidaten; die genaue Prüfung jedes Kandidaten bleibt die heutige Funktion (`overlaps`, `in_box`, `ray_meets_box`, `surely_beyond`, `surely_farther`, `closest`, …). Treffer immer aufsteigend nach ursprünglichem Index.
- Zuschläge unverändert: `BBOX_MARGIN_FRACTION` = 0,01 (`breaks.rs`), `Seg::sound_box` ohne Zuschlag, `SOUND_BOX_SLACK`, `BOX_MARGIN_REL` = 1e-3 in `planora-compound` unberührt.
- Weitergabe der Lage (Task 7) und Parallelrechnen (Task 9) nur für Operationen ohne Freiformflächen (`has_freeform(a) || has_freeform(b)` in `run` ist `false`).
- `plane_cone` in `surfsurf.rs` bleibt unverändert; `plane_cone_conic` in `section.rs` wird nicht in seinem Verhalten geändert (nur Sichtbarkeit, falls nötig).
- Kein neues Dateiformat, keine neue Kurvenart.
- Vergleichsschalter `pub` + `#[doc(hidden)]`, wie `cancel_at_check_for_tests`.
- Testläufe: Windows zuerst; WSL nur in eigener Kopie `~/PlanoraCAD-kern` mit eigenem Build-Ordner, danach Kopie und Build-Ordner löschen und `df -h /` prüfen; vorher sicherstellen, dass kein anderer Lauf aktiv ist (`pgrep -af 'cargo|rustc|wsl-s6'`).
- Kein CI vor dem Merge. Merge nach master nur auf „bitte mergen“.
- Commits mit Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **Freiformkörper in einer Booleschen Operation:** Ergebnis, Arbeitsgrenze (`TooExpensive`) und Meldungen bleiben wie heute. Test: Vergleichstest (Task 1) enthält einen Fall mit NURBS-Fläche; die bestehenden `blend_freeform*`- und Booleschen Freiform-Tests bleiben grün.
2. **Flächen, die den anderen Körper nur an einer Kante oder in einer Ebene berühren** (aufeinanderliegende Fußstufen, Lippe auf dem Rand): Die Weitergabe darf über eine solche Kante keine Lage tragen. Test in Task 7: `weitergabe_stoppt_an_beruehrender_kante`.
3. **Ebene durch die Kegelspitze oder entlang einer Mantellinie** (Fase neben Kegelecke): `Touch` bzw. zwei Geraden wie im Querschnitt; kein Fehler. Test in Task 1: `ebene_kegel_mantellinie_und_spitze`.
4. **Abbrechen mitten in einer Booleschen Operation** bleibt an derselben Prüfstelle (`abbruch_greift_mitten_im_booleschen_schritt`, `planora-compound/tests/build.rs`). Test: läuft in jedem Task mit; in Task 9 ausdrücklich.
5. **Periodische Flächen (Zylinder, Kegel mit Naht) mit Löchern um eine Periode versetzt:** Index in `split_at_points` und Lochüberspringen im Umlauftest liefern dasselbe. Test in Task 6: `loch_ueberspringen_mit_periodenversatz`.

---

### Task 0: Spike entfernen, Ausgangslage festhalten

**Files:**
- Revert: `crates/planora-kernel/src/boolean/{mod,imprint,classify,sew}.rs`, `crates/planora-compound/src/build.rs`, `crates/planora-compound/tests/messung.rs`
- Delete: `crates/planora-kernel/src/boolean/prof.rs`
- Create: Vault-Notiz `Projekte/PlanoraCAD/2026-12-09 Kern-Tempo Ledger.md`

- [ ] **Step 1:** Spike als Patch sichern: `git diff > <scratchpad>/prof-spike.patch` und `prof.rs` dorthin kopieren (zum erneuten Profilieren, nie committen).
- [ ] **Step 2:** `git checkout -- crates/` und `prof.rs` löschen. `git status` zeigt nur die Doku-Dateien.
- [ ] **Step 3:** Ledger anlegen mit Ausgangszahlen aus der Spec (8,25 s / 25,1 s; Profiltabelle) und im Index des Vault verlinken.

### Task 1: Ebene–Kegel über `plane_cone_conic`, Vergleichsschalter

**Files:**
- Modify: `crates/planora-kernel/src/boolean/imprint.rs` (Paarschleife, Zweig vor `intersect_general`)
- Modify: `crates/planora-kernel/src/boolean/section.rs` (nur Sichtbarkeit `pub(super)`, falls nötig)
- Modify: `crates/planora-kernel/src/boolean/general.rs` (`#[cfg(test)]`-Zähler `calls_for_tests() -> u64`)
- Create: `crates/planora-kernel/src/boolean/compare.rs`
- Modify: `crates/planora-kernel/src/boolean/mod.rs` (Modul, `pub use compare::{legacy_paths_for_tests, LegacyPathsGuard}`)
- Test: `imprint.rs` (Testmodul), `crates/planora-compound/tests/messung.rs`

**Interfaces:**
- Produces: `pub fn legacy_paths_for_tests() -> LegacyPathsGuard` (`#[doc(hidden)]`, setzt ein `thread_local` bis zum Drop); `pub(crate) fn shortcuts() -> bool` (true, solange kein Guard lebt). Jede Abkürzung dieses Plans fragt `shortcuts()` ab und nimmt sonst den alten Weg.
- Consumes: `section::plane_cone_conic(plane: &Frame, cone: &Frame, radius: f64, slope: f64, bounds: (DVec3, DVec3), tol: &Tolerance) -> SurfaceIntersection`.

- [ ] **Step 1: Failing tests schreiben** (in `imprint.rs`):
  - `ebene_kegel_ohne_schnittrechner`: Kegel (`radius` 3,75, `slope` 1, Achse z) gegen senkrechte Ebene im Abstand 3,0 von der Achse, Flächen aus einem kleinen Körperpaar (Quader minus verjüngte Extrusion mit 45°, wie `extrude_tapered` in `tests/extrude_taper.rs`). Erwartung: `imprint` liefert dieselben Schnittstücke wie mit `legacy_paths_for_tests()` (gleiche Zahl je Fläche, Enden je ≤ `NURBS_NODE_TOL` gleich), und der numerische Weg läuft im neuen Weg nicht: ein `#[cfg(test)]`-Zähler `general::calls_for_tests()` (Aufrufe von `intersect_general` im laufenden Thread) bleibt 0, im alten Weg ist er > 0.
  - `ebene_kegel_mantellinie_und_spitze`: Ebene tangential an einer Mantellinie → kein Schnittstück, kein Fehler; Ebene durch die Spitze, schräg → zwei Geradenstücke, beide mit `implicit` ≤ `tol.linear` auf beiden Flächen.
- [ ] **Step 2:** `cargo test -p planora-kernel ebene_kegel` → FAIL (Schalter und Zähler fehlen).
- [ ] **Step 3: Umsetzen.** In der Paarschleife von `imprint`: Ist `meeting` `Unsupported`, beide Flächen analytisch, eine Ebene und die andere ein Kegel, und `shortcuts()`, dann `meeting = plane_cone_conic(plane_frame, cone_frame, radius, slope, bounds, tol)` mit `bounds` = Schnittmenge von `fa.bbox` und `fb.bbox` (komponentenweise `max` der Unterecken, `min` der Oberecken). `freeform = true`, sobald eine Kurve `Curve::Nurbs` ist. Liefert der Löser `Unsupported`, weiter wie heute zum numerischen Weg.
- [ ] **Step 4:** `cargo test -p planora-kernel ebene_kegel` → PASS.
- [ ] **Step 5: Vergleichstest** in `messung.rs` (nicht ignoriert): `abkuerzungen_wie_alter_weg` baut Behälter 2×1×3 und Grundplatte 2×1 (Rezepte von `ergebnis_wie_vor_der_optimierung`) einmal normal, einmal unter `legacy_paths_for_tests()`; vergleicht Flächenzahl, Rollenmenge (`kennwerte`) exakt und Volumen relativ ≤ 1e-9. Dazu ein Kernfall mit NURBS-Fläche (Boolesche Differenz Quader minus Drehkörper aus Spline, aus den bestehenden Kern-Tests übernehmen) mit demselben Vergleich.
- [ ] **Step 6:** `cargo test -p planora-kernel` und `cargo test -p planora-compound` → PASS.
- [ ] **Step 7: Messen.** Messtest im Release; Zahlen ins Ledger. Kennwerte müssen passen.
- [ ] **Step 8: Commit** `Kern-Tempo Task 1: Ebene–Kegel über plane_cone_conic, Vergleichsschalter`.

### Task 2: Hüllquader-Index

**Files:**
- Create: `crates/planora-kernel/src/boolean/index.rs` (mit Testmodul)
- Modify: `crates/planora-kernel/src/boolean/mod.rs` (`mod index;`)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) type Aabb = (DVec3, DVec3);
  pub(crate) struct BoxIndex { /* BVH oder Raster, dem Umsetzer überlassen */ }
  impl BoxIndex {
      pub(crate) fn new(boxes: &[Aabb]) -> Self;
      /// Alle i mit `pred(i)`, deren Quader `b` grob trifft; Ergebnis aufsteigend, ohne Doppel.
      pub(crate) fn near_box(&self, b: &Aabb, slack: f64, out: &mut Vec<usize>);
      pub(crate) fn near_point(&self, p: DVec3, slack: f64, out: &mut Vec<usize>);
      pub(crate) fn along_ray(&self, p: DVec3, dir: DVec3, reach: f64, out: &mut Vec<usize>);
      pub(crate) fn len(&self) -> usize;
  }
  ```
  Vertrag: Kandidatenmenge ⊇ alle `i`, deren Quader `b` (um `slack` vergrößert) schneidet bzw. `p` enthält bzw. vom Strahl getroffen wird — gemessen mit denselben Formeln wie `imprint::overlaps`, `classify::in_box`, `classify::ray_meets_box`. Der Aufrufer prüft danach selbst genau. Nicht endliche Quader landen immer in der Kandidatenmenge.

- [ ] **Step 1: Failing tests** in `index.rs`: `gleich_wie_schleife_quader`, `gleich_wie_schleife_punkt`, `gleich_wie_schleife_strahl`: 2000 Zufallsquader (fester Seed, eigener kleiner LCG, keine neue Abhängigkeit), 500 Abfragen je Art; Kandidaten gefiltert mit der genauen Funktion == Schleife über alle mit derselben Funktion, gleiche Reihenfolge. Dazu `leer_und_einzeln` und `nicht_endlich_immer_kandidat`.
- [ ] **Step 2:** `cargo test -p planora-kernel index::` → FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** → PASS.
- [ ] **Step 5: Commit** `Kern-Tempo Task 2: Hüllquader-Index`.

### Task 3: Index im Einprägen

**Files:**
- Modify: `crates/planora-kernel/src/boolean/imprint.rs:306-316` (Paarschleife)

**Interfaces:**
- Consumes: `BoxIndex::new`, `BoxIndex::near_box(&fa.bbox, 0.0, &mut js)`.

- [ ] **Step 1:** Mit `shortcuts()`: Index über `pb.iter().map(|p| p.bbox)` einmal bauen; je `i` nur die `j` aus `near_box` (aufsteigend), danach unveränderte Prüfung `overlaps(&fa.bbox, &fb.bbox)` und `beside_plane`. Ohne `shortcuts()` die alte Doppelschleife.
- [ ] **Step 2:** `cargo test -p planora-kernel` und `cargo test -p planora-compound --test messung abkuerzungen_wie_alter_weg` → PASS.
- [ ] **Step 3: Commit** `Kern-Tempo Task 3: Index im Einprägen`.

### Task 4: Flächen-Begleiter (Randindex, Parameter-Polygone) für Punkt-in-Fläche

**Files:**
- Modify: `crates/planora-kernel/src/boolean/uv.rs` (neuer Typ, neue Varianten von `point_in_face`, `on_face_boundary`, `winding_containment`)
- Modify: `crates/planora-kernel/src/boolean/imprint.rs` (`Prepared` bekommt `accel`, `coincident_pieces`, `classify`)
- Modify: `crates/planora-kernel/src/boolean/breaks.rs` (`classify_seg` nimmt optional den Begleiter)
- Modify: `crates/planora-kernel/src/boolean/classify.rs` (`Prefilter` hält je Fläche einen Begleiter; `on_surface_face` und `cast` nutzen ihn)

**Interfaces:**
- Produces (in `uv.rs`):
  ```rust
  pub(crate) struct FaceAccel {
      pub(crate) polys: Vec<Vec<DVec2>>,      // = face_polys(f)
      pub(crate) poly_boxes: Vec<(DVec2, DVec2)>, // Parameterquader je Polygon
      pub(crate) edges: BoxIndex,             // über Seg::sound_box der Randstücke (loops flach, in Reihenfolge)
  }
  impl FaceAccel { pub(crate) fn new(f: &FaceGeom) -> Self; }
  pub(crate) fn point_in_face_with(f: &FaceGeom, a: &FaceAccel, p: DVec3, tol: &Tolerance) -> Containment;
  pub(crate) fn on_face_boundary_with(f: &FaceGeom, a: &FaceAccel, p: DVec3, tol: &Tolerance) -> bool;
  ```
  `on_face_boundary_with`: Kandidaten `near_point(p, tol.linear + SOUND_BOX_SLACK)`, dann wie heute `closest(p).1 <= tol.linear`; `point_in_face_with` = `point_in_face` mit vorab berechneten `polys`. Freie Funktionen `point_in_face`/`on_face_boundary` bleiben für alle anderen Aufrufer unverändert.
- Consumes: `BoxIndex` (Task 2).

- [ ] **Step 1: Failing test** `begleiter_gleich_wie_direkt` (in `uv.rs`): für eine Deckfläche mit 36 Löchern (Ebene, gerundete Rechtecke als Löcher), einen Zylindermantel mit Naht und eine NURBS-Fläche je 1000 Punkte (auf Rand, nahe Rand, innen, außen): `point_in_face_with == point_in_face`, `on_face_boundary_with == on_face_boundary`.
- [ ] **Step 2:** → FAIL. **Step 3:** umsetzen. **Step 4:** → PASS.
- [ ] **Step 5:** Einsatz mit `shortcuts()`: `Prepared` baut `FaceAccel`; `classify_seg` und `coincident_pieces` nutzen `point_in_face_with`; `coincident_pieces` fragt die Randstücke von `target` über `accel.edges.near_box(&e.sound_box(), tol.linear + SOUND_BOX_SLACK)` ab statt alle `target.geom.loops` (Reihenfolge der `fs` vor dem Sortieren ist egal, sie wird sortiert und entdoppelt). `Prefilter::new` baut die Begleiter; `on_surface_face` und `cast` (Treffer-Prüfung) nutzen `point_in_face_with` / `point_in_face_at` mit `accel.polys`.
- [ ] **Step 6:** `cargo test -p planora-kernel`, Vergleichstest → PASS.
- [ ] **Step 7: Messen**, Ledger. **Commit** `Kern-Tempo Task 4: Flächen-Begleiter für Punkt-in-Fläche`.

### Task 5: Nähen und Zerlegen über den Index

**Files:**
- Modify: `crates/planora-kernel/src/boolean/sew.rs` (`Sewer::vertex`, `Sewer::half_edge`, `split_at_vertices`, `sew`)
- Modify: `crates/planora-kernel/src/boolean/split.rs:58-90` (`split_at_points`)

**Interfaces:**
- Consumes: `BoxIndex` (Task 2) über Punktquader `(p, p)`.

- [ ] **Step 1: Failing tests:** `split_at_vertices_gleich` und `split_at_points_gleich`: Zufallsstücke (Gerade, Kreisbogen, Ellipse, NURBS) und 2000 Punkte, davon ein Teil auf den Stücken; neue Funktion == alte Funktion (Stücke gleich: gleiche Kurve, `t0`, `t1` bitgleich).
- [ ] **Step 2:** → FAIL.
- [ ] **Step 3: Umsetzen** (je mit `shortcuts()`, sonst alter Weg):
  - `split_at_vertices(lp, pts, idx: Option<&BoxIndex>, tol)`: Kandidaten `near_box(&s.sound_box(), tol.linear + SOUND_BOX_SLACK)` aufsteigend, dann die heutige Prüfung unverändert. Index einmal in `sew` über `corners`.
  - `split_at_points(segs, pts, idx: Option<&BoxIndex>, tol)`: Kandidaten `near_box(&s.sound_box(), tol.linear + SOUND_BOX_SLACK)` aufsteigend (die heutige Prüfung `surely_farther` und `closest` bleibt); Index einmal je `split_face` über `all_pts`.
  - `Sewer::vertex`: Raster mit Zellgröße `4·tol.linear` über die angelegten Ecken (Zelle → Indizes in Anlegereihenfolge); gesucht wird in den 27 Nachbarzellen, genommen wird der kleinste Index mit `distance <= 4·tol.linear` — wie das heutige `find`.
  - `Sewer::half_edge`: `HashMap<(Id<Vertex>, Id<Vertex>) sortiert, Vec<usize>>` auf `edges`; geprüft werden nur die Einträge dieses Eckenpaars, in Anlegereihenfolge, mit dem heutigen Prädikat (das verlangt ohnehin gleiche Ecken).
- [ ] **Step 4:** Tests und Vergleichstest → PASS.
- [ ] **Step 5: Messen**, Ledger. **Commit** `Kern-Tempo Task 5: Nähen und Zerlegen über den Index`.

### Task 6: Lagebestimmung über den Index, Löcher überspringen

**Files:**
- Modify: `crates/planora-kernel/src/boolean/classify.rs` (`Prefilter`, `on_surface_face`, `cast`, `cast_all`, `interior_point`)
- Modify: `crates/planora-kernel/src/boolean/uv.rs` (`winding_containment`, falls dort ebenfalls über Löcher summiert wird)

**Interfaces:**
- Produces: `Prefilter` hält `faces: BoxIndex` über `boxes`; unsichere Flächen (`safe[i] == false`) sind immer Kandidaten (nach dem Abfragen aufsteigend einsortiert).

- [ ] **Step 1: Failing test** `loch_ueberspringen_mit_periodenversatz` (in `classify.rs`): Zylindermantel mit zwei Löchern, eines um eine Periode versetzt aufgerollt; `interior_point` mit und ohne `legacy_paths_for_tests()` liefert bitgleich denselben Punkt. Dazu `lage_gleich_mit_index`: `classify_region_in` für alle Flächenstücke eines Gridfinity-Zwischenkörpers (kleine Grundplatte, Schritt „tasche-mitte“) mit und ohne Schalter gleich.
- [ ] **Step 2:** → FAIL.
- [ ] **Step 3: Umsetzen** (mit `shortcuts()`):
  - `on_surface_face`: Kandidaten = `near_point(p, 0.0)` ∪ unsichere, aufsteigend; erster Treffer wie heute.
  - `cast`: Schleife nur über `along_ray(p, dir, reach)` ∪ unsichere, aufsteigend; Treffer-Logik unverändert. Ohne `pre` (öffentliche Aufrufer ohne Vorfilter) alter Weg.
  - `cast_all` / `reach`: unverändert lassen. (Grund: `reach` bestimmt die Strahllänge; eine andere Länge ändert die Treffermenge zwar nicht, ist aber nicht nötig, solange das Profil sie nicht als teuer zeigt. Zeigt die Messung nach Task 6 `reach` als merklich, als eigener Commit: obere Schranke über die Ecken des Quaders aller Randpunkte, mit Begründung im Kommentar.)
  - `interior_point` und `winding_containment`: Ein Loch (mit Periodenversatz `s`) wird übersprungen, wenn `uv + s` außerhalb seines Parameterquaders liegt (Quader einmal je Aufruf aus den Polygonen); sein Beitrag ist dann 0.
- [ ] **Step 4:** Tests und Vergleichstest → PASS.
- [ ] **Step 5: Messen**, Ledger. **Commit** `Kern-Tempo Task 6: Lagebestimmung über den Index`.

### Task 7: Lage über Kanten weitergeben

**Files:**
- Modify: `crates/planora-kernel/src/boolean/mod.rs` (`run`, Schleife über `works`)
- Create: `crates/planora-kernel/src/boolean/propagate.rs` (Gruppenbildung)

**Interfaces:**
- Produces:
  ```rust
  /// Gruppen von Flächen, deren Lage gleich ist: je Fläche der Index des Vertreters
  /// (kleinster Index der Gruppe) oder `None`, wenn sie einzeln bestimmt wird.
  pub(super) fn shared_class_groups(
      solid: &Solid,             // Körper, zu dem `works` gehört (Flächenreihenfolge = solid.faces)
      works: &[FaceWork],
      other_faces: &BoxIndex,    // Flächenquader des anderen Körpers (aus dessen `FaceWork::bbox`)
      other_safe: &[bool],       // false = Freiform, gilt als getroffen
  ) -> Vec<Option<usize>>;
  ```
- Consumes: `BoxIndex` (Task 2); Kanten-Nachbarschaft aus `solid.faces[..].outer/inner` → `half_edges` → `edge`.

- [ ] **Step 1: Failing tests** (in `propagate.rs` bzw. `mod.rs`):
  - `weitergabe_gleich_wie_einzeln`: Behälter 2×1×3 und Grundplatte 2×1 über den Verbund-Bau einmal normal, einmal mit `legacy_paths_for_tests()`: gleich (deckt der Vergleichstest ab; hier zusätzlich auf Kernebene ein Quader minus 4 Zylinderlöcher).
  - `weitergabe_stoppt_an_beruehrender_kante`: Quader A, Quader B liegt mit einer Fläche genau auf A (gemeinsame Ebene, B kleiner): Flächen von A, deren Kanten B berühren, sind nicht in einer Gruppe mit Flächen jenseits davon; Ergebnis der Vereinigung gleich wie ohne Schalter.
  - `weitergabe_nicht_bei_freiform`: Mit NURBS-Fläche im anderen Körper liefert `run` dieselben Auswertungszahlen (`planora_math::nurbs::evaluations()`) wie mit Schalter.
- [ ] **Step 2:** → FAIL.
- [ ] **Step 3: Umsetzen.** Zwei Flächen werden vereinigt (Union-Find, Vertreter = kleinster Index), wenn beide `sections.is_empty()` haben, nicht `far` sind und für ihre gemeinsame Kante gilt: `other_faces.near_box(&seg.sound_box(), 0.0)` liefert keine Fläche, deren Quader die Kante mit `overlaps` trifft, und keine unsichere Fläche existiert. In `run` (nur `!freeform && shortcuts()`): Für eine Fläche mit Vertreter `r < i` wird die Lage von `r` übernommen (gespeichert, als `r` bestimmt wurde); `split_face` läuft weiter wie heute.
- [ ] **Step 4:** Alle Kern-, Compound- und Feature-Tests → PASS. Erwartet ein Test `AmbiguousClassification` und bekommt jetzt ein Ergebnis: Weitergabe für Flächen ohne Innenpunkt abschalten (Vertreter muss einen Innenpunkt haben, sonst Einzelbestimmung) und im Ledger festhalten.
- [ ] **Step 5: Messen**, Ledger. **Commit** `Kern-Tempo Task 7: Lage über Kanten weitergeben`.

### Task 8: Messung bewerten

- [ ] **Step 1:** Messtest dreimal im Release (Windows), Median je Lauf ins Ledger, dazu ein Profil mit dem Spike-Patch aus Task 0 (nicht committen, danach wieder entfernen).
- [ ] **Step 2:** Beide Grenzen gehalten → weiter mit Task 10. Sonst: die drei größten Restposten ins Ledger, Dennis informieren und mit Task 9 fortfahren (Reserve ist freigegeben).

### Task 9 (Reserve): Parallelrechnen ohne Freiform

**Files:**
- Modify: `crates/planora-kernel/Cargo.toml` (`[target.'cfg(not(target_arch = "wasm32"))'.dependencies] rayon = "1"`)
- Modify: `crates/planora-kernel/src/boolean/budget.rs` (Abbruchflag in Arbeits-Threads), `imprint.rs` (Paare), `mod.rs` (Lagebestimmung)

**Interfaces:**
- Produces: `budget::Scope::fork(&self) -> ScopeHandle` (o. ä.): trägt das Abbruchflag in einen Arbeits-Thread; dort startet `ScopeHandle::enter()` einen `Scope` nur mit Flag. Parallel nur, wenn `!freeform`, `shortcuts()`, keine `cancel_at_check_for_tests`-Wache aktiv und nicht `wasm32`.

- [ ] **Step 1: Failing test** `abbruch_in_arbeits_threads`: Grundplatte 2×1, Abbruchflag nach 50 ms setzen; `build` endet mit Abbruch-Meldung binnen 1 s.
- [ ] **Step 2:** → FAIL (Flag wird in Arbeits-Threads nicht gesehen, sobald parallel).
- [ ] **Step 3: Umsetzen.** Einprägen: Paare `(i, j)` parallel berechnen (Ergebnis je Paar: Stücke für `sa[i]` und `sb[j]`), danach seriell in Reihenfolge `(i, j)` mit `push_unique` einfügen. Lagebestimmung: Flächen parallel (`split_face` + Lage), Ergebnisse in Reihenfolge der Flächen zusammenführen; Weitergabe (Task 7) erst danach anwenden. Fehler: der erste in serieller Reihenfolge gewinnt.
- [ ] **Step 4:** Alle Tests, dazu `abbruch_greift_mitten_im_booleschen_schritt` → PASS. Vergleichstest → PASS.
- [ ] **Step 5: Messen**, Ledger. **Commit** `Kern-Tempo Task 9: Parallelrechnen ohne Freiform`.

### Task 10: Volle Prüfung, Abschluss

- [ ] **Step 1: Windows:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (Release, wie in früheren Projekten), Messtest grün. Ergebnisse ins Ledger.
- [ ] **Step 2: WSL:** Kein anderer Lauf aktiv (`pgrep -af 'cargo|rustc|wsl-s6'`); Kopie nach `~/PlanoraCAD-kern`, `CARGO_TARGET_DIR=~/target-kern`; dieselben Befehle. Danach `rm -rf ~/PlanoraCAD-kern ~/target-kern`, `df -h /`.
- [ ] **Step 3: Doku:** `docs/superpowers/offene-punkte.md`: A7 erledigt (mit Zahlen); Vault-Notiz `2026-12-09 Kern-Tempo umgesetzt.md`, Projektnotiz PlanoraCAD aktualisieren, Index verlinken.
- [ ] **Step 4: Commit** `Kern-Tempo: Abschluss und Doku`. Merge erst auf „bitte mergen“.
