# TP 5a Extrudieren komplett – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Extrudieren verhält sich wie in Fusion: Start, Richtungen, Grenztypen, Konus je Seite, dünne Extrusion, ebene Flächen als Profil und die Operation (Verbinden, Ausschneiden, Schnittmenge, Neuer Körper) samt beteiligten Körpern, alles in einem Schritt der Zeitleiste.

**Architecture:** `FeatureKind::Extrude` behält seine Felder (`sketch`, `profiles`, `height` = Abstand Seite 1, `taper` = Konus Seite 1) und bekommt ein Feld `options: Option<Box<ExtrudeOptions>>`; `None` ist genau das heutige Verhalten (bytegleiche Dateien). Die Berechnung teilt sich in Werkzeugkörper bauen (`extrude_build.rs`, `extent.rs`) und mit den beteiligten Körpern verknüpfen (`combine.rs`). Die App bekommt ein gemeinsames Fenster für Anlegen und Bearbeiten (`extrude_dialog.rs`) mit Griffen und Vorschau.

**Tech Stack:** Rust-Workspace, egui/eframe, eigener B-Rep-Kernel (`planora-kernel`), cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-14-extrudieren-drehen-design.md` (Commit 08569186), Abschnitte 4, 6, 6.1, 7, 8.

## Global Constraints

- Verhalten wie die Fusion-Hilfe (Spec §9); Abweichungen nur mit Vermerk in `docs/superpowers/offene-punkte.md`, Abschnitt „TP 5a – Extrudieren“.
- Keine Änderung unter `crates/planora-kernel/src/boolean/**` und an den geschützten Netz-Pfaden (`planora-mesh` tessellate/trimmed/discretize/check). Was mehr bräuchte: benannte Ablehnung + Vermerk.
- Dateiformat 35 nur, wenn ein Dokument die neuen Felder nutzt (`options.is_some()` oder `ProfileSel::Faces`/`ProfileSel::Curves`); alle anderen Dokumente werden bytegleich wie bisher geschrieben (Golden-Dateien unverändert).
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`; Namen wie die deutsche/englische Fusion: Extrusion / Dünne Extrusion, Profilebene / Versatz / Objekt, Eine Seite / Zwei Seiten / Symmetrisch, Halbe Länge / Gesamte Länge, Abstand / Auf Objekt / Alle, Zur ausgewählten Fläche / Zu angrenzenden Flächen, Umkehren, Konuswinkel, Wandstärke, Wandposition Seite 1 / Seite 2 / Mittelpunkt, Verbinden / Schneiden / Schnittmenge / Neuer Körper, Objekte zum Ausschneiden, Automatisch auswählen.
- Ein Befehl = ein Rückgängig-Schritt; Esc/Rechtsklick/Werkzeugwechsel hinterlassen nichts.
- Neue Dialoge: `Dialog::new(..).dock_key("extrude")` (Schlüssel in `detach::DIALOG_KEYS` eintragen).
- Kommentare deutsch. Keine neuen Abhängigkeiten.
- Neue Testdatei → `python tools/bundle-tests.py`. Einzeltest: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`.
- Vor dem Merge: `powershell -File tools\pruefung.ps1`, danach `-Linux`, beide GRUEN. Kein CI. Handtest nur nach Dennis' Go.

## Review Focus

1. **Bearbeiten ändert die Operation, spätere Schritte hängen am Körper** (Verrunden an Ergebnis 0, Operation Neuer Körper → Ausschneiden): erwartet wird Umhängen über `body_key` oder Fehler am späteren Schritt, nie ein still anderer Körper. Test in Task 7 (`edit_op_new_to_cut_never_retargets_silently`).
2. **Ausschneiden zerteilt einen Körper in zwei Stücke**: zwei Körper, das größere behält Namen und Kennung. Test in Task 6 (`cut_through_middle_gives_two_bodies_largest_keeps_key`).
3. **Hohlkörper (Körper mit innerer Schale) wird ausgeschnitten, ohne den Hohlraum zu treffen**: bleibt ein Körper mit Hohlraum, wird nicht in „Stücke“ zerlegt. Test in Task 1 (`void_shell_stays_with_its_lump`).
4. **„Alle“ ohne sichtbaren Körper, „Auf Objekt“ hinter dem Start oder parallel**: klare Meldung am Feature statt Absturz oder Nullkörper. Tests in Task 4.
5. **Alte Datei mit Extrusion + getrenntem Boolean-Schritt öffnen, nichts ändern, speichern**: bytegleich, Format bleibt ≤ 34. Test in Task 2 (`old_documents_stay_byte_identical`).

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/planora-kernel/src/lumps.rs` (neu) | Körper nach äußeren Schalen in getrennte Körper teilen |
| `crates/planora-kernel/src/face_profile.rs` (neu) | ebene Fläche eines Körpers → `(Profile, Frame)` |
| `crates/planora-feature/src/extrude_options.rs` (neu) | Typen der neuen Felder |
| `crates/planora-feature/src/model.rs` | `Extrude.options`, `ProfileSel::Faces/Curves`, Abhängigkeiten, `BodyRef::LOST_INDEX` |
| `crates/planora-feature/src/formulas.rs` | neue Feldschlüssel |
| `crates/planora-feature/src/extrude_build.rs` (neu) | Werkzeugkörper: Start, Richtung, Seiten, Konus, Dünn, Flächenprofile |
| `crates/planora-feature/src/extent.rs` (neu) | Länge bzw. Beschnitt für Auf Objekt und Alle |
| `crates/planora-feature/src/combine.rs` (neu) | Operation mit beteiligten Körpern |
| `crates/planora-feature/src/compute.rs`, `recompute.rs`, `timeline.rs`, `parts.rs` | Einbindung, `consumed_by`, `body_key`/`naming_origin` |
| `crates/planora-project/src/convert.rs` | Format 35 |
| `crates/planora-app/src/extrude_dialog.rs` (neu) | Fenster Anlegen + Bearbeiten |
| `crates/planora-app/src/extrude_grip.rs` (neu) | Pfeile und Konusgriff |
| `crates/planora-app/src/extrude_preview.rs` (neu) | Vorschau im Hintergrund |
| `crates/planora-app/src/state.rs`, `create_dialog.rs`, `feature_dialog.rs`, `boolean_dialog.rs` | Befehle, Umstieg auf das neue Fenster, Umbenennung „Kombinieren“ |

---

### Task 1: Kernel-Hilfen „Stücke trennen“ und „ebene Fläche als Profil“

**Files:**
- Create: `crates/planora-kernel/src/lumps.rs`, `crates/planora-kernel/src/face_profile.rs`
- Modify: `crates/planora-kernel/src/lib.rs` (pub mod + Re-Export)
- Test: `crates/planora-kernel/tests/lumps.rs`, `crates/planora-kernel/tests/face_profile.rs`

**Interfaces:**
- Produces: `pub fn split_lumps(s: &Solid, tol: &Tolerance) -> Vec<Solid>`; `pub fn planar_face_profile(s: &Solid, face: Id<Face>, tol: &Tolerance) -> Result<(Profile, Frame), KernelError>`; neuer Fehler `KernelError::FaceNotPlanar`.

- [ ] **Step 1: Failing tests**

```rust
#[test]
fn two_disjoint_boxes_give_two_lumps() {
    // Vereinigung zweier Quader 10³ mit 20 mm Abstand (kernel.boolean Union)
    let parts = split_lumps(&union, &tol);
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|p| validate(p).is_ok()));
}
#[test]
fn void_shell_stays_with_its_lump() {
    // Quader 20³ minus innenliegender Quader 5³ (innere Schale)
    assert_eq!(split_lumps(&hollow, &tol).len(), 1);
    assert_eq!(split_lumps(&hollow, &tol)[0].shells.len(), 2);
}
#[test]
fn single_body_is_returned_unchanged() { assert_eq!(split_lumps(&cube, &tol).len(), 1); }

#[test]
fn top_face_of_box_becomes_rectangle_profile() {
    let (p, f) = planar_face_profile(&box_10_20_30, top, &tol).unwrap();
    assert_eq!(p.outer.segments.len(), 4);
    assert!(p.holes.is_empty());
    assert!((f.z - DVec3::Z).length() < 1e-12);   // Normale zeigt aus dem Körper
}
#[test]
fn face_with_hole_gives_profile_with_hole() { /* Quader minus Zylinder r 3: Deckfläche → 1 Loch, Bogen-Segmente */ }
#[test]
fn cylinder_mantle_is_rejected() {
    assert!(matches!(planar_face_profile(&cyl, mantle, &tol), Err(KernelError::FaceNotPlanar)));
}
```

- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^lumps::|^face_profile::/)'` → FAIL (nicht definiert).
- [ ] **Step 3: Implementieren.** `split_lumps`: Schalen mit positivem Volumen sind äußere, negative sind Hohlräume; jeder Hohlraum gehört zur kleinsten äußeren Schale, die einen seiner Punkte enthält (Punkt-in-Körper über die vorhandene Klassifikation des Kernels außerhalb von `boolean/**`, sonst Strahltest am Netz der Schale). Jede Gruppe wird ein eigener `Solid` mit kopierten Ecken/Kanten/Flächen; `FaceTag`s bleiben. `planar_face_profile`: Fläche muss `Surface::Plane` sein; Rahmen = Ebene mit `z` = äußere Normale; Randschleifen → `ProfileLoop` (Gerade → `Line`, Kreis/Bogen → `Arc`, Ellipse und Freiform → Freiform-Segment wie beim Profilaufbau der Skizze), größte Schleife außen, übrige Löcher.
- [ ] **Step 4:** Tests grün; `python tools/bundle-tests.py`.
- [ ] **Step 5: Commit** `TP 5a Task 1: Kernel-Hilfen Stücke trennen und ebene Fläche als Profil`

---

### Task 2: Modell und Dateiformat 35

**Files:**
- Create: `crates/planora-feature/src/extrude_options.rs`
- Modify: `crates/planora-feature/src/model.rs`, `formulas.rs`, `lib.rs`; `crates/planora-project/src/convert.rs`
- Test: `crates/planora-feature/tests/extrude_model.rs`, `crates/planora-project/tests/format_35.rs`

**Interfaces:**
- Produces (in `planora_feature`):

```rust
pub enum BodyOp { NewBody, Join, Cut, Intersect }
pub enum Participants { Auto, Fixed(Vec<BodyRef>) }
pub enum ExtrudeStart { ProfilePlane, Offset(f64), Object(PlaneBase) }
pub enum ExtendMode { SelectedFace, AdjacentFaces }
pub enum ExtentTarget { Base(PlaneBase), Vertex(VertexRef) }
pub enum Extent { Distance, ToObject { target: ExtentTarget, extend: ExtendMode, offset: f64 }, All { flip: bool } }
pub struct Side2 { pub extent: Extent, pub distance: f64, pub taper: f64 }
pub enum ExtrudeDirection2 { OneSide, TwoSides(Side2), Symmetric { full_length: bool } }
pub enum WallLocation { Side1, Side2, Center }
pub struct Thin { pub thickness: f64, pub location: WallLocation, pub tangent_chain: bool }
pub struct ExtrudeOptions {
    pub start: ExtrudeStart,
    pub extent: Extent,                // Seite 1; Abstand steht in `height`
    pub direction: ExtrudeDirection2,
    pub thin: Option<Thin>,
    pub op: BodyOp,
    pub participants: Participants,
}
impl Default for ExtrudeOptions // = ProfilePlane, Distance, OneSide, None, NewBody, Fixed(vec![])
```

  `FeatureKind::Extrude { sketch, profiles, height, taper, options: Option<Box<ExtrudeOptions>> }`. `ProfileSel::Faces(Vec<FaceRef>)` (ebene Körperflächen; `sketch` trägt dann das Feature der ersten Fläche und dient nur als Abhängigkeit) und `ProfileSel::Curves(Vec<CurveId>)` (Kurven der Skizze für Dünn). `BodyRef::LOST_INDEX: usize = usize::MAX`. Neue `FieldKey`: `StartVersatz`, `ZielVersatz`, `Wandstaerke`, `Verjuengung2`; Seite-2-Abstand nutzt `Abstand2`. Extrude-Felder in `formulas.rs`: `[Hoehe, Verjuengung]` + je nach Optionen `StartVersatz`, `ZielVersatz`, `Abstand2`, `Verjuengung2`, `Wandstaerke`.
- `dependencies()` nimmt dazu: Flächen aus `ProfileSel::Faces`, `ExtrudeStart::Object`, `ExtentTarget` (Basis bzw. Eckpunkt-Ursprung) und `Participants::Fixed` (Feature der Körper).
- Name der Ausrichtung `ExtrudeDirection2`, weil `ExtrudeDirection` schon der Plug-in-Typ ist.

- [ ] **Step 1: Failing tests**

```rust
#[test]
fn options_none_is_todays_extrude() { /* Dokument mit Extrude{options: None} rechnet bitgleich wie vor der Änderung (Volumen und Flächenzahl gegen festen Wert der heutigen Probe) */ }
#[test]
fn fixed_participants_are_hard_dependencies() {
    assert!(kind_with_fixed(cube_ref).dependencies().contains(&cube_ref.feature));
}
#[test]
fn old_documents_stay_byte_identical() { /* alle vorhandenen Golden-Dateien laden, speichern → Bytes gleich, Format ≤ 34 */ }
#[test]
fn extrude_options_need_format_35() { assert_eq!(required_format(&snap_with_options), 35); }
#[test]
fn format_35_roundtrip_keeps_every_field() { /* jede Variante jedes Enums einmal, speichern/laden, gleich */ }
#[test]
fn format_35_file_rejected_by_reader_34() { /* FORMAT_VERSION-Prüfung: Kopf 35 bei altem Leser → bekannte Meldung „neuere Version“ */ }
```

- [ ] **Step 2:** FAIL (Typen fehlen).
- [ ] **Step 3: Implementieren.** `FORMAT_VERSION = 35`; `needs_format_35(s)` als erste Prüfung in `format_with`. DTO: deutsche Feldnamen wie bisher (`optionen`, `start`, `grenze`, `richtung`, `duenn`, `operation`, `beteiligte`), alle mit `skip_serializing_if` auf Vorgabe. Ein Feld `options` mit lauter Vorgabewerten wird beim Speichern zu `None` normalisiert (damit Format ≤ 34 bleibt). Alle bestehenden `match`-Stellen auf `Extrude { .. }` ergänzen; Profil-Migration ignoriert `Faces`/`Curves`.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-project` vollständig.
- [ ] **Step 5: Commit** `TP 5a Task 2: Modell der Extrusionsoptionen und Dateiformat 35`

---

### Task 3: Werkzeugkörper – Start, Richtung, Abstand, Konus je Seite

**Files:**
- Create: `crates/planora-feature/src/extrude_build.rs`
- Modify: `crates/planora-feature/src/compute.rs` (Arm `Extrude` ruft `extrude_build::tools`), `crates/planora-compound/src/build.rs` (`mirror` und `rename_roles` werden `pub`)
- Test: `crates/planora-feature/tests/extrude_directions.rs`

**Interfaces:**
- Consumes: Task 2 Typen.
- Produces: `pub(crate) fn tools(doc: &Document, kernel: &AnalyticKernel, id: FeatureId, kind: &FeatureKind, visible: &[BodyRef]) -> Result<Vec<Solid>, FeatureError>` (ein Werkzeugkörper je Profilgruppe, Flächen mit `origin = id`); `pub(crate) fn profile_frame(..) -> Result<Frame, FeatureError>` für Task 4.

- [ ] **Step 1: Failing tests** (Profil Rechteck 10 × 20 auf XY, Volumen über `mass_properties`, Toleranz 1e-6 relativ)

```rust
#[test] fn one_side_10() { assert_vol(200.0 * 10.0); assert_z_range(0.0, 10.0); }
#[test] fn negative_distance_goes_down() { /* height −10 → z ∈ [−10, 0] */ }
#[test] fn symmetric_half_length() { /* 10, Halbe Länge → z ∈ [−10, 10] */ }
#[test] fn symmetric_full_length() { /* 10, Gesamte Länge → z ∈ [−5, 5] */ }
#[test] fn two_sides_own_distance_and_taper() { /* S1 10 / 5°, S2 4 / 0° → z ∈ [−4, 10]; Volumen = Pyramidenstumpf S1 + Prisma S2 */ }
#[test] fn start_offset_moves_profile() { /* Versatz 3, Abstand 10 → z ∈ [3, 13] */ }
#[test] fn start_object_parallel_plane() { /* Ebene z = 7 → z ∈ [7, 17] */ }
#[test] fn start_object_tilted_is_named_rejection() { /* Fehlermeldung tr!("extrude-start-not-parallel") */ }
#[test] fn side2_walls_are_named_unten() { /* Rollen „Wand 1, unten“ … wie im Plug-in-Bau */ }
#[test] fn symmetric_taper_reuses_mirror_union() { /* 10 symmetrisch, 5° → beide Hälften gleich, Volumen 2 × Stumpf(5) bei Halber Länge */ }
```

- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementieren.** Rahmen = Skizzenrahmen, verschoben um Start; Seite 1 entlang `+z` (negativer Abstand: Rahmen gespiegelt wie `Reverse` im Plug-in-Bau), Seite 2 = gespiegelter Rahmen; zwei Teile über `kernel.boolean(Union)` an der Profilebene zusammen (wie `build_extrude` Symmetric in `planora-compound`), Rollen der zweiten Hälfte mit `rename_roles` („Deckel“→„Boden“, „Wand n“→„Wand n, unten“). Ohne Konus und bei gleichem Grenztyp auf beiden Seiten: ein einziger `kernel.extrude` über die Gesamtlänge (keine Vereinigung).
- [ ] **Step 4:** Tests grün; bestehende Tests `extrude_taper`, `profile_pick*` unverändert grün.
- [ ] **Step 5: Commit** `TP 5a Task 3: Werkzeugkörper mit Start, Richtung und Konus je Seite`

---

### Task 4: Grenztypen „Auf Objekt“ und „Alle“

**Files:**
- Create: `crates/planora-feature/src/extent.rs`
- Modify: `crates/planora-feature/src/extrude_build.rs`
- Test: `crates/planora-feature/tests/extrude_extent.rs`

**Interfaces:**
- Produces: `pub(crate) enum SideLength { Exact(f64), ClipToPlane { length: f64, plane: Frame } }`; `pub(crate) fn side_length(doc: &Document, frame: &Frame, extent: &Extent, distance: f64, visible: &[BodyRef]) -> Result<SideLength, FeatureError>`.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn to_parallel_plane() { /* Ebene z = 12 → z ∈ [0, 12] */ }
#[test] fn to_plane_with_offset() { /* Ebene z = 12, Versatz 2 → z ∈ [0, 14] */ }
#[test] fn to_vertex() { /* Ecke eines Quaders bei z = 25 → z ∈ [0, 25] */ }
#[test] fn to_tilted_plane_ends_in_plane() { /* Ebene 30° geneigt durch (0,0,10): Endfläche liegt in der Ebene (alle Eckpunkte der Deckfläche Abstand < 1e-9) */ }
#[test] fn to_plane_behind_start_is_error() { /* Ebene z = −5 bei Eine Seite → tr!("extrude-target-behind") */ }
#[test] fn to_plane_parallel_to_direction_is_error() { /* Ebene XZ → tr!("extrude-target-parallel") */ }
#[test] fn to_body_or_curved_face_is_named_rejection() { /* tr!("extrude-target-unsupported") */ }
#[test] fn all_goes_through_every_visible_body() { /* Quader z ∈ [5, 30] → Werkzeug reicht über z = 30 hinaus */ }
#[test] fn all_flip_goes_other_way() { }
#[test] fn all_without_bodies_is_error() { /* tr!("extrude-all-no-bodies") */ }
#[test] fn extend_mode_is_stored_and_both_modes_compute_same_for_planes() { }
```

- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementieren.** Parallele Ziele: Abstand entlang `z` (+ Versatz). Schräges ebenes Ziel: Werkzeug bis zum weitesten Punkt des Profils auf der Ebene plus 1 mm, dann `kernel.boolean(Intersection)` mit einem großen Quader (Kante = 4 × Hüllendiagonale), dessen eine Seite in der Zielebene liegt (`kernel.primitive` + `kernel.transform`). „Alle“: Abstand bis zur fernen Seite der gemeinsamen Hülle aller `visible` + 1 mm. „Dehnen“ wird gespeichert und ist bei ebenen Zielen wirkungslos (Vermerk in Task 10).
- [ ] **Step 4:** Tests grün.
- [ ] **Step 5: Commit** `TP 5a Task 4: Grenztypen Auf Objekt und Alle`

---

### Task 5: Profile aus ebenen Flächen und dünne Extrusion

**Files:**
- Modify: `crates/planora-feature/src/extrude_build.rs`
- Test: `crates/planora-feature/tests/extrude_profiles.rs`

**Interfaces:**
- Consumes: `planar_face_profile` (Task 1), `Sketch::ordered_chains`, `Sketch::offset_plan` (`planora-sketch/src/offset.rs`).

- [ ] **Step 1: Failing tests**

```rust
#[test] fn face_profile_extrudes_from_box_top() { /* Deckfläche Quader 10×20×30, Abstand 5 → neuer Körper z ∈ [30, 35] */ }
#[test] fn lost_face_profile_is_error_not_warning() { /* Quader gelöscht → FeatureStatus::Error */ }
#[test] fn non_coplanar_faces_rejected() { /* Deck- und Seitenfläche → tr!("extrude-profiles-not-coplanar") */ }
#[test] fn thin_open_line_side1() { /* Linie 50 mm, Wand 2, Seite 1, Abstand 10 → Volumen 1000 */ }
#[test] fn thin_open_line_center() { /* wie oben, Mittelpunkt → Wand ±1 um die Linie */ }
#[test] fn thin_closed_rectangle_gives_tube() { /* Rechteck 20×20, Wand 2, Seite 1 → Volumen (20·20 − 16·16)·10 je nach Seite; Seite 2 nach außen */ }
#[test] fn thin_tangent_chain_takes_connected_arc() { /* Linie + tangentialer Bogen, nur Linie gewählt, Häkchen an → beide in der Wand */ }
#[test] fn thin_wall_too_thick_is_named_error() { /* OffsetProblem → tr!("extrude-thin-failed") */ }
```

- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementieren.** Flächenprofil: `FaceRef` → Körper/Fläche über die vorhandene Auflösung (`resolve_face` o. ä. aus `refs.rs`), dann `planar_face_profile`; Rahmen = Flächenrahmen. Dünn: Ketten aus `ProfileSel::Curves` (mit Tangentenkette), Versatz für die zwei Wandlinien (Seite 1: 0 und +t links, Seite 2: 0 und −t, Mitte: ±t/2); offene Kette: beide Versatzlinien + zwei gerade Enden zu einer Schleife; geschlossene: äußere Schleife + Loch. `OffsetGeom::Approx` wird als Linienzug übernommen.
- [ ] **Step 4:** Tests grün.
- [ ] **Step 5: Commit** `TP 5a Task 5: Flächen als Profil und dünne Extrusion`

---

### Task 6: Operation und beteiligte Körper

**Files:**
- Create: `crates/planora-feature/src/combine.rs`
- Modify: `compute.rs` (Arm `Extrude`), `model.rs` (`FeatureResult` bekommt `participants: Vec<BodyRef>`, `warning`), `recompute.rs` + `timeline.rs` (alle fünf Aufrufe von `kind.consumed_bodies()` → `Document::consumed_by(id)`), `parts.rs` (`body_key`, `naming_origin`)
- Test: `crates/planora-feature/tests/extrude_ops.rs`

**Interfaces:**
- Produces: `pub(crate) fn combine(doc: &Document, kernel: &AnalyticKernel, id: FeatureId, op: BodyOp, tools: Vec<Solid>, participants: &[BodyRef]) -> Result<Combined, FeatureError>` mit `pub(crate) struct Combined { pub bodies: Vec<Solid>, pub participants: Vec<BodyRef>, pub warning: Option<String> }`; `pub fn consumed_by(&self, id: FeatureId) -> Vec<BodyRef>` an `Document`.
- Regeln (Spec §6.1):
  - `NewBody`: Ergebnis = Werkzeuge, `participants` leer.
  - `Join`: alles mit allen Beteiligten zu einem Körper vereinigt; Ergebnis 0 gehört zu Beteiligtem 0.
  - `Cut`: je Beteiligtem alle Werkzeuge abziehen; `Intersect`: je Beteiligtem ∩ Vereinigung der Werkzeuge.
  - Danach `split_lumps`: größtes Stück an den Platz des Beteiligten, weitere hinten an.
  - `Auto`: Beteiligte = vor dem Feature sichtbare Körper, deren Hülle die Werkzeughülle schneidet, in Zeitleistenreihenfolge; `consumed_by` liest dafür `result.participants` (vor der ersten Berechnung leer).
  - `Fixed`: verbrauchter oder fehlender Körper → `FeatureError::BodyNotFound`; Werkzeug berührt ihn nicht (Volumen unverändert) → Körper unverändert durchgereicht, Warnung `tr!("extrude-body-untouched", name)`; bei `Cut`/`Intersect` ohne jede Berührung → Fehler `tr!("extrude-no-target")`.
  - `check_volume` nur für Paare mit echtem Schnitt; Fehlertexte wie `boolean_error`.
  - `body_key`/`naming_origin`: `{extrude, i}` mit Operation ≠ NewBody und `i < participants.len()` folgt `participants[i]`.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn join_two_boxes_one_body_keeps_first_key() { }
#[test] fn cut_hole_keeps_name_and_key_of_target() { assert_eq!(doc.body_key(BodyRef{feature: ext, index: 0}), doc.body_key(cube)); }
#[test] fn cut_through_middle_gives_two_bodies_largest_keeps_key() { /* Quader 100×20×20, Schlitz bei x = 30 → 2 Körper, Index 0 = 70er-Stück, Index 1 neu */ }
#[test] fn intersect_keeps_common_part() { }
#[test] fn fixed_untouched_body_passes_with_warning() { }
#[test] fn fixed_consumed_body_is_error() { }
#[test] fn cut_without_any_contact_is_error() { }
#[test] fn auto_picks_touching_bodies_only() { }
#[test] fn consumed_bodies_disappear_from_visible_list() { }
#[test] fn timeline_body_markers_follow_cut() { /* Rückrollstellen: Körpermarker des Quaders läuft über den Extrude-Schritt */ }
#[test] fn face_refs_on_target_survive_cut() { /* Verrunden an Quaderkante nach dem Ausschnitt rechnet weiter */ }
```

- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implementieren nach den Regeln oben.
- [ ] **Step 4:** Tests grün, dazu alle bestehenden Tests von `planora-feature` (Zeitleiste, Booleans) grün.
- [ ] **Step 5: Commit** `TP 5a Task 6: Operation und beteiligte Körper in der Extrusion`

---

### Task 7: App-Zustand – Anlegen, Bearbeiten, Umhängen, Vorschlag der Operation

**Files:**
- Modify: `crates/planora-app/src/state.rs`, `undo_labels.rs`
- Test: `crates/planora-app/tests/extrude_state.rs`

**Interfaces:**
- Produces:
  - `pub struct ExtrudeSpec { pub sketch: FeatureId, pub profiles: ProfileSel, pub height: f64, pub taper: f64, pub options: ExtrudeOptions, pub formulas: Formulas }`
  - `AppState::create_extrude(&mut self, spec: ExtrudeSpec) -> Result<FeatureId, String>`: ein Rückgängig-Schritt „Extrusion“. Die alten `extrude_profiles*` rufen ihn mit Vorgaben auf.
  - `AppState::apply_extrude_edit(&mut self, id: FeatureId, spec: ExtrudeSpec) -> Result<EditOutcome, String>`
  - `pub struct EditOutcome { pub remapped: usize, pub lost: usize }`
  - `pub fn suggest_op(state: &AppState, spec: &ExtrudeSpec) -> BodyOp`
  - `pub fn affected_later_steps(state: &AppState, id: FeatureId, spec: &ExtrudeSpec) -> usize` (für den Hinweis im Fenster)
- Umhängen: Vor der Änderung `body_key` jedes späteren `BodyRef` auf dieses Feature merken. Danach den Index suchen, dessen Ergebnis denselben `body_key` hat. Gibt es keinen, wird `index = BodyRef::LOST_INDEX` gesetzt. Das ergibt `BodyNotFound` mit der Meldung `tr!("feature-body-lost-after-edit")`.
- `suggest_op`:
  - Liegt das Profil auf einer Körperfläche (`SketchPlane::OnFace` oder `ProfileSel::Faces`), entscheidet das Vorzeichen des Abstands entlang der Außennormale: positiv `Join`, negativ `Cut`.
  - Sonst `Join`, wenn die Werkzeughülle einen sichtbaren Körper schneidet.
  - Sonst `NewBody`.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn create_extrude_is_one_undo_step() { }
#[test] fn suggest_cut_when_pushing_into_face() { }
#[test] fn suggest_join_when_pulling_out_of_face() { }
#[test] fn suggest_new_body_in_free_space() { }
#[test] fn edit_op_new_to_cut_never_retargets_silently() { /* Verrunden an {ext,0}, Operation → Schneiden: Verrunden ist Fehler mit feature-body-lost-after-edit ODER hängt am selben body_key, nie an anderem Körper */ }
#[test] fn edit_participants_remaps_by_body_key() { /* Liste [A,B] → [B]: späteres Verschieben von B zeigt danach auf Index 0 */ }
#[test] fn edit_is_one_undo_step_and_undo_restores_refs() { }
#[test] fn old_extrude_api_still_works() { /* extrude_profiles_tapered wie bisher */ }
```

- [ ] **Step 2:** FAIL. **Step 3:** Implementieren. **Step 4:** grün, dazu `-p planora-app` Tests `extrude_taper`, `profile_pick*`, `history_bar`, `redefine` grün.
- [ ] **Step 5: Commit** `TP 5a Task 7: Anlegen und Bearbeiten der Extrusion im App-Zustand`

---

### Task 8: Fenster „Extrudieren“ für Anlegen und Bearbeiten

**Files:**
- Create: `crates/planora-app/src/extrude_dialog.rs`
- Modify: `create_dialog.rs` (Variante `ExtrudeSketch` öffnet das neue Fenster), `feature_dialog.rs` (Extrude → neues Fenster), `detach/keys.rs` (`"extrude"`), `app.rs`/`commands.rs` (Taste E, Menü), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/extrude_dialog.rs`

**Interfaces:**
- Consumes: `ExtrudeSpec`, `create_extrude`, `apply_extrude_edit`, `suggest_op`, `affected_later_steps` (Task 7); Wahlfelder wie `plane_dialog::SlotValue`/`PlaneClick` (Start-Objekt, Ziel), Formelfelder wie `blend_dialog` (`formula_field`).
- Produces: `pub struct ExtrudeForm`; `ExtrudeForm::new_create(state, sketch, picked) -> Self`; `ExtrudeForm::edit(state, id) -> Self`; `ExtrudeForm::show(&mut self, ctx, state) -> bool`; `ExtrudeForm::spec(&self) -> Result<ExtrudeSpec, Msg>`; `ExtrudeForm::grip(&self) -> Option<ExtrudeGripSpec>` (für Task 9).
- Felder und Reihenfolge wie Spec §4.1. Sichtbarkeit je Typ, Richtung und Grenztyp. Zwei Seiten: Gruppen „Seite 1“/„Seite 2“. Beim Bearbeiten: Umschalter „Automatisch auswählen“ / „Anz. Körper“. Hinweiszeile `tr!("extrude-later-steps-affected", n)`, wenn `affected_later_steps > 0`. Operation folgt `suggest_op`, bis der Nutzer sie selbst wählt. Körperliste: Häkchen je Körper, mit dem Auge ausgeblendete Körper anfangs ohne Häkchen. Mittlere Dialogbreite, bei vielen Körpern scrollt die Liste.

- [ ] **Step 1: Failing tests** (echte Tasten, ein Zeichen je Bild, wie `formula_dialogs.rs`)

```rust
#[test] fn e_opens_extrude_with_profile_and_creates_on_enter() { }
#[test] fn switching_direction_shows_side_two_group() { }
#[test] fn thin_shows_wall_fields_and_takes_open_curve() { }
#[test] fn formula_in_start_offset_is_stored() { }
#[test] fn hidden_body_starts_unchecked_in_cut_list() { }
#[test] fn edit_dialog_shows_saved_values_and_toggle_auto() { }
#[test] fn escape_leaves_document_unchanged() { }
#[test] fn picking_whole_sketch_in_browser_takes_all_profiles() { }
#[test] fn english_labels_match_fusion_names() { }
#[test] fn dialog_dock_keys_still_complete() { }   // bestehender Test bleibt grün
```

- [ ] **Step 2:** FAIL. **Step 3:** Implementieren. **Step 4:** grün.
- [ ] **Step 5: Commit** `TP 5a Task 8: Fenster Extrudieren für Anlegen und Bearbeiten`

---

### Task 9: Griffe und Vorschau

**Files:**
- Create: `crates/planora-app/src/extrude_grip.rs`, `crates/planora-app/src/extrude_preview.rs`
- Modify: `viewport.rs` (zeichnen und Eingabe), `extrude_dialog.rs`
- Test: `crates/planora-app/tests/extrude_grip.rs`

**Interfaces:**
- Consumes: `plane_grip::{ARROW_PX, screen_of}` und seine Ziehlogik; `jobs::Job`; `planora_render::{OverlayDraw, overlay_triangles, overlay_edges}` wie in `interference.rs`.
- Produces:
  - `pub struct ExtrudeGripSpec { origin: DVec3, dir: DVec3, side1: f64, side2: Option<f64>, taper_handle: bool }`
  - `pub fn grip_input(..) -> Option<GripMove>` mit `pub enum GripMove { Side1(f64), Side2(f64), Taper(f64) }`
  - `pub struct ExtrudePreview`: rechnet `ExtrudeSpec` in einem Hintergrundauftrag auf einer Kopie des Dokuments, liefert `OverlayDraw`
- Verhalten:
  - Ziehen setzt den Wert ins Feld, zur Laufzeit gerastert auf 0,1 mm bzw. 0,5°. Ist das Feld eine Formel, wird sie durch den Wert ersetzt, wie beim Ebenen-Griff.
  - Die Vorschau zeigt Werkzeug und Ergebnis halbdurchsichtig: Verbinden in Körperfarbe, Ausschneiden rot.
  - Neue Eingaben brechen den laufenden Auftrag ab.
  - Scheitert die Vorschau, zeigt das Fenster dieselbe Meldung wie beim Übernehmen.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn dragging_arrow_changes_distance_field() { }
#[test] fn dragging_into_body_switches_suggested_op_to_cut() { }
#[test] fn taper_handle_sets_angle() { }
#[test] fn preview_is_cancelled_on_new_input() { }
#[test] fn preview_failure_shows_message_in_dialog() { }
```

- [ ] **Step 2:** FAIL. **Step 3:** Implementieren. **Step 4:** grün.
- [ ] **Step 5: Commit** `TP 5a Task 9: Griffe und Vorschau der Extrusion`

---

### Task 10: Kombinieren, Texte, Doku, Vermerke

**Files:**
- Modify: `de.ftl`/`en.ftl` (`boolean-title`, `feature-label-boolean`: „Kombinieren“ / „Combine“), `docs/funktionen.md` (Abschnitt „Extrudieren“), `docs/superpowers/offene-punkte.md` (neuer Abschnitt „TP 5a – Extrudieren“), `CHANGELOG.md`
- Test: bestehende Sprachtests (`*_english.rs`, ftl-Prüfung) grün

- [ ] **Step 1:** Umbenennung der Texte. Die Feature-Art `Boolean` und der Dateischlüssel bleiben gleich.
- [ ] **Step 2:** Vermerke in `offene-punkte.md`:
  - Auge wirkt nicht auf „Automatisch auswählen“
  - „Dehnen“ ist bei ebenen Zielen wirkungslos
  - Ziel Körper oder gekrümmte Fläche wird abgelehnt (nach TP 6)
  - Start-Objekt nur parallel
  - Neue Komponente und Flächen extrudieren fehlen
  - Liste für den Handtest gegen Fusion: Vorgabewerte, Operationsvorschlag, negativer Abstand, Seite 2 bei Dünn, Konus je Seite
- [ ] **Step 3:** `funktionen.md` in Laiensprache ergänzen, CHANGELOG-Eintrag unter der nächsten Dev-Version.
- [ ] **Step 4:** `cargo nextest run -p planora-i18n -p planora-app -E 'test(/english|ftl/)'` grün.
- [ ] **Step 5: Commit** `TP 5a Task 10: Kombinieren, Texte, Doku und Vermerke`

---

### Task 11: Volle Prüfung und Handtest

- [ ] **Step 1:** `powershell -File tools\pruefung.ps1` im Arbeitsordner, Hintergrund. Erwartet: letzte Zeile `GRUEN`.
- [ ] **Step 2:** Danach `powershell -File tools\pruefung.ps1 -Linux`. Erwartet: `GRUEN`.
- [ ] **Step 3:** Proben für den Handtest als STEP nach `D:\Testumgebung\extrude-proben` schreiben: je Grenztyp, Operation, Dünn und Zwei Seiten eine Probe mit erwartetem Volumen.
- [ ] **Step 4:** Dennis um das Go für den Handtest fragen. Getestet wird bei 1920×1080 mit `tools/gui-drive.ps1`, APPDATA/USERPROFILE umgeleitet.
- [ ] **Step 5:** Nach dem Test: WSL-Ordner und Test-Builds aufräumen. Vault-Notiz schreiben, Roadmap pflegen. Mergen erst auf „bitte mergen“.
