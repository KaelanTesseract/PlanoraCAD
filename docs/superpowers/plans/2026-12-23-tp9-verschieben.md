# TP 9 Verschieben, Ausrichten, Maßstab, Entfernen: Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Körper verschieben, drehen, kopieren, ausrichten, skalieren und entfernen, wie in Fusion (Format 46).

**Architecture:** Die Rechnung liegt rein und ohne Oberfläche in `planora-feature` (`placement.rs`, `align.rs`,
`body_copy.rs`) und im Kern (`scale.rs`). Neue Arten in `FeatureKind` stehen neben dem alten `Move`. Die Dialoge
bauen nur eine `Motion` oder einen `BodyScale` und zeigen die Vorschau als Matrix.

**Tech Stack:** Rust-Workspace (egui/wgpu), eigener B-Rep-Kern, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-23-tp9-verschieben-design.md`, Messwerte (V, S, E, O) in
`docs/superpowers/specs/2026-12-23-tp9-fusion-messung.md`

## Global Constraints

- Arbeitsordner nur `D:\Testumgebung\PlanoraCAD-tp9`, Zweig `feature/tp9-verschieben`. Nie pushen, nie mergen.
- In `model.rs`, `compute.rs`, `recompute.rs`, `timeline.rs`, Menüs und `.ftl` nur kleine Änderungen (TP 11 und TP 13
  arbeiten dort parallel). Neue Logik in eigene Dateien.
- Format 46 nur, wenn ein neuer Schritt im Dokument steht. Alles andere wird bytegleich geschrieben. Eine Datei mit
  Format < 46 und neuem Schritt wird mit `proj-since-format` abgelehnt.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de` und `en`, Namen wie in Fusion. Kommentare deutsch.
- Längen in mm, gespeicherte Winkel in Grad. Maßstab immer > 0.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts. Ausnahme laut O13: Die Kopie aus Strg+V bleibt.
- Neue Dialoge: `.dock_key("…")` mit Eintrag in `detach::DIALOG_KEYS`.
- Neue Testdatei: danach `python tools/bundle-tests.py`. Einzelne Datei: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`.
- Vor jedem Commit: `cargo check --workspace --all-targets`, `cargo clippy -p <crate> --all-targets -- -D warnings`,
  `cargo fmt -p <crate> -- --check`.
- Commits: `git -c user.email=info@dennis-guse.de commit`, Trailer
  `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.
- Kein voller Testlauf in den Aufgaben; der kommt in Task 18. Vorher prüfen, ob eine andere Session testet.

## Festlegungen dieses Plans

- **A: Elliptischer Kegel als Radius mal Verhältnis.** `EllipticCone { frame, radius, slope, ratio }` statt `a, b, k`:
  Radius 0 bei `v = 0` (Spitze) lässt sich sonst nicht schreiben. Die Spec ist angepasst.
- **B: Parameterbereich nach dem Maßstab neu bestimmen.** Bei einem schräg liegenden Zylinder sind Randkreise nach dem
  Maßstab keine Linien mit festem `v`. `Face.patch` wird deshalb aus den Rändern neu berechnet, nie umgerechnet.
- **C: Reihenfolge.** E3 beginnt mit dem Kern. Erst wenn ein skalierter Körper kombinierbar ist, kommt der Schritt.
- **D: Zwischenablage.** `Strg+C` merkt `BodyRef`s in der App, nicht in der Zwischenablage des Systems. Kosten, falls
  falsch: Einfügen in ein anderes Dokument fehlt; das ist in Fusion nicht gemessen.
- **E: Neue Kürzel im Modell.** M, Strg+C, Strg+V bekommen Einträge im Bereich `Model`; die Skizzen-Einträge bleiben.

## Review Focus

1. **Skizze auf der Fläche einer Kopie, danach ändert sich das Original:** Die Skizze bleibt auf der Kopie. Test in
   Task 3: `a_sketch_on_the_copy_stays_on_the_copy`.
2. **Zwei Körper in einem Verschieben, später wird einer der beiden Vorgänger gelöscht:** Fehler nennt den Körper, kein
   Absturz. Test in Task 2: `a_missing_body_names_itself`.
3. **Verschieben zwischen vorhandene Schritte einfügen (Marker zurück):** Spätere Schritte nehmen den richtigen der
   mehreren Körper. Test in Task 2: `later_steps_follow_each_moved_body`.
4. **Maßstab an einem gedrehten Zylinder:** Der Körper bleibt geschlossen, Volumen stimmt. Test in Task 13:
   `an_oblique_cylinder_scales_to_a_closed_solid`.
5. **Alter `Move` im neuen Dialog geöffnet und unverändert bestätigt:** Datei bleibt bytegleich. Test in Task 8:
   `confirming_an_old_move_changes_nothing`.

## Dateien

| Neu | Aufgabe |
|---|---|
| `planora-feature/src/placement.rs` | `Motion`, `LineRef`, Matrix |
| `planora-feature/src/body_copy.rs` | Kopieren: Marken, Namen, Darstellung |
| `planora-feature/src/align.rs` | Ausrichten |
| `planora-kernel/src/scale.rs`, `planora-kernel/src/elliptic.rs` | Maßstab, elliptische Flächen |
| `planora-app/src/move_dialog.rs`, `move_triad.rs`, `align_dialog.rs`, `scale_dialog.rs`, `body_clipboard.rs` | Oberfläche |

---

# Etappe 1: Verschieben, Kopieren, Entfernen

### Task 1: Bewegung rechnen

**Files:** Create `crates/planora-feature/src/placement.rs`; Modify `lib.rs`; Test `crates/planora-feature/tests/placement.rs`

**Interfaces:**
- Consumes: `snap_frame` (`ucs.rs`), `resolve_dir` (`ucs.rs`, dafür `pub(crate)`), `resolve_axis`, `resolve_face`.
- Produces: `Motion` (ohne `Align`, das kommt in Task 9), `Space`, `LineRef`, `BodyMove` wie in der Spec;
  `Motion::matrix(&self, doc: &Document, solids: &[&Solid], tol: &Tolerance) -> Result<DMat4, FeatureError>`;
  `Motion::dependencies(&self) -> Vec<FeatureId>`; `LineRef::resolve(...) -> Result<(DVec3, DVec3), FeatureError>`
  (Punkt und Einheitsrichtung).

- [ ] **Step 1: Tests schreiben** (Genauigkeit 1e-9 mm):
  - `free_rotates_about_the_origin_then_translates`: Drehung 90° um Z, Verschiebung (10,0,0): (1,0,0) → (10,1,0).
  - `translate_component_and_design_are_equal_until_tp17`.
  - `along_an_edge_uses_its_direction`: Quaderkante entlang Y, Abstand 7: (0,0,0) → (0,7,0).
  - `rotate_about_an_edge_keeps_the_edge`: Kante des Quaders 40×30×20 bei x=40, parallel Z, 90°: beide Kantenenden
    unverändert, (0,0,0) → (40,−40,0).
  - `rotate_about_a_cylinder_face_uses_its_axis`.
  - `point_to_point_moves_only`: Drehanteil ist die Einheitsmatrix.
  - `point_to_position_puts_the_point_there`.
  - `every_motion_is_rigid`: je Typ 100 feste Zufallslagen, `RᵀR = 1` und `det = 1` auf 1e-12.
  - `a_round_edge_is_no_rotation_axis`: Fehler `ucs-error-axis-not-line`.
- [ ] **Step 2:** `cargo nextest run -p planora-feature -E 'test(/^placement::/)'`, erwartet: übersetzt nicht.
- [ ] **Step 3: `placement.rs` schreiben.** `LineRef::Revolved` nimmt Zylinder und Kegel. Drehung um eine Gerade:
  `T(p)·R(d, w)·T(−p)`.
- [ ] **Step 4:** Tests erneut, erwartet: PASS.
- [ ] **Step 5:** Commit „TP 9 E1: Bewegung von Körpern rechnen“.

### Task 2: Schritte „Verschieben“ und „Entfernen“

**Files:** Modify `model.rs`, `compute.rs`, `recompute.rs`, `timeline.rs`, `parts.rs`, `formulas.rs`, `face_refs.rs`,
`plugin_bodies.rs`; Test `crates/planora-feature/tests/body_moves.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces: `FeatureKind::MoveBodies(BodyMove)`, `FeatureKind::RemoveBody { body: BodyRef }`;
  `FeatureKind::carried_body(&self, index: usize) -> Option<BodyRef>` (der Körper, dessen Name und Kennung Ergebnis
  `index` trägt; auch für `Move` und `Verrunden`). `naming_origin`, `body_key` und `rewire_consumers` nutzen es.

- [ ] **Step 1: Tests schreiben:**
  - `two_bodies_move_in_one_step`: zwei Quader, `Translate (5,0,0)`: zwei Ergebnisse, jede Hüllbox um 5 verschoben, Originale
    nicht sichtbar.
  - `names_and_keys_survive_for_each_body`.
  - `later_steps_follow_each_moved_body`: Verrunden an Körper 2, Marker davor, Verschieben beider Körper einfügen:
    Verrunden liest `BodyRef { feature: neu, index: 1 }`.
  - `a_missing_body_names_itself`.
  - `the_same_body_twice_is_rejected` und `an_empty_selection_is_rejected`.
  - `formulas_drive_distance_and_angle`: `Along` mit `FieldKey::Abstand`, `Rotate` mit `Winkel`, `Translate` und
    `PointToPosition` mit `X`, `Y`, `Z`; `Free` hat keine Felder.
  - `removing_hides_the_body_and_deleting_brings_it_back`, `the_marker_before_remove_shows_the_body`.
  - `using_a_removed_body_is_an_error`.
  - `a_mesh_body_is_rejected_with_a_reason`.
- [ ] **Step 2:** Lauf `test(/^body_moves::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** `compute.rs` ruft je Körper `Solid::transformed(&matrix)`, danach `check_extent`. Fehlende
  Fälle meldet der Compiler; kein `_ =>` neu einführen.
- [ ] **Step 4:** `cargo nextest run -p planora-feature`, erwartet: alles grün, auch die alten `Move`-Tests unverändert.
- [ ] **Step 5:** Commit „TP 9 E1: Schritte Verschieben und Entfernen“.

### Task 3: Schritt „Körper kopieren/einfügen“

**Files:** Create `crates/planora-feature/src/body_copy.rs`; Modify `model.rs`, `compute.rs`, `parts.rs`,
`planora-kernel/src/blend/topo.rs` (`role_label`); Test `crates/planora-feature/tests/body_copy.rs`

**Interfaces:**
- Produces: `FeatureKind::CopyBodies(BodyCopy)`, `BodyCopy`, `CopyItem` wie in der Spec;
  `Document::copy_name(&self, r: BodyRef) -> String`;
  `Document::add_body_copy(&mut self, bodies: &[BodyRef]) -> Result<FeatureId, FeatureError>` (legt den Schritt an und
  übernimmt Material, Darstellung und Flächendarstellungen);
  `planora_kernel::COPY_ROLE_MARK: char = '\u{29C9}'`. Rolle der Kopie: `<alte Rolle>⧉<Platz>.<alte Herkunft>`.

- [ ] **Step 1: Tests schreiben:**
  - `the_copy_stands_beside_the_original` (beide sichtbar, gleiche Hüllbox).
  - `the_copy_follows_the_original`: Höhe 20 → 30, Kopie ebenfalls 30 (O12).
  - `copy_names_append_one`: „Neu“ → „Neu (1)“ → „Neu (1) (1)“; Umbenennen des Originals ändert keine Kopie (O23).
  - `material_and_appearance_are_taken_once` (O24, auch eine einzelne Fläche).
  - `a_sketch_on_the_copy_stays_on_the_copy`.
  - `face_tags_of_original_and_copy_never_collide`, auch bei der Kopie einer Kopie.
  - `a_fillet_on_a_copy_is_still_a_fillet`: Rolle beginnt mit „Rundung“, `role_label` zeigt den Zusatz nicht.
- [ ] **Step 2:** Lauf `test(/^body_copy::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** Alle Flächen der Kopie bekommen `origin` = Kopierschritt. `consumed_bodies` ist leer.
- [ ] **Step 4:** Lauf `planora-feature` und `planora-kernel`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E1: Schritt Körper kopieren/einfügen“.

### Task 4: Dateiformat 46

**Files:** Modify `planora-project/src/{format,convert,lib}.rs`; Test `crates/planora-project/tests/format_46_bodies.rs`

**Interfaces:**
- Produces: `needs_format_46(&Snapshot) -> bool`, `FORMAT_VERSION = 46`,
  `KindDto::{KoerperVerschieben, KoerperKopieren, KoerperEntfernen}`. `KindDto::Verschieben` bleibt unverändert.

- [ ] **Step 1: Tests schreiben** nach dem Muster von `format43.rs`: `every_motion_roundtrips` (alle Typen, mit
  Formeln), `copies_and_removals_roundtrip`, `documents_without_new_steps_stay_byte_identical` (alle vorhandenen
  Fixtures), `format_43_with_a_new_step_is_rejected`, `non_finite_and_empty_values_are_rejected`.
- [ ] **Step 2:** Lauf `test(/^format_46_bodies::/)`, erwartet: FAIL.
- [ ] **Step 3: Umsetzen.** Drehung als vier Zahlen, beim Lesen normiert; Länge außerhalb 1 ± 1e-6 ist ein Fehler.
- [ ] **Step 4:** `cargo nextest run -p planora-project`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E1: Dateiformat 46“.

### Task 5: Befehle in der App, Entfernen, Strg+C und Strg+V

**Files:** Create `planora-app/src/body_clipboard.rs`; Modify `keymap/defaults.rs`, `commands.rs`,
`command_catalog.rs`, `state.rs`, `browser.rs`, `undo_labels.rs`, `properties.rs`, `.ftl`; Test
`crates/planora-app/tests/body_commands.rs`, vorhandene `command_catalog.rs`, `marking_wheel.rs`, `keymap.rs`

**Interfaces:**
- Produces: `Action::{BodyCopy, BodyPaste, RemoveBody}` im Bereich `Model` (Kennungen `modell.kopieren`,
  `modell.einfuegen`, `modell.entfernen`), `Action::MoveCopy` mit `[key(Key::M)]`;
  `AppState::remove_bodies(&mut self) -> Result<(), String>`, `AppState::copy_bodies(&mut self) -> usize`,
  `AppState::paste_bodies(&mut self) -> Result<Vec<BodyRef>, String>`;
  `AppState::selected_body_refs(&self) -> Vec<BodyRef>` ohne Netzkörper.

- [ ] **Step 1: Tests schreiben:** `remove_adds_one_step_per_body_and_one_undo` (Name „Körper entfernen-KoerperA“),
  `paste_adds_the_copy_step_at_once`, `paste_without_copy_does_nothing`,
  `a_vanished_body_is_skipped_on_paste`, `m_moves_bodies_in_the_model_and_curves_in_the_sketch`,
  `the_new_keys_can_be_rebound`, `mesh_only_selection_gives_a_reason`.
- [ ] **Step 2:** Lauf `test(/^body_commands::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** `availability` gibt für `MoveCopy` `Ok(())`, sobald ein Körper da ist; die beiden Tests, die
  heute „kommt später“ erwarten, nur für `MoveCopy` ändern.
- [ ] **Step 4:** Lauf `body_commands`, `command_catalog`, `marking_wheel`, `keymap`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E1: Entfernen, Kopieren und Einfügen als Befehle“.

### Task 6: Dialog „Verschieben/Kopieren“

**Files:** Create `planora-app/src/move_dialog.rs`; Modify `state.rs` (Feld `move_dialog: Option<MoveDialog>`),
`detach/place.rs` (Schlüssel `move_bodies`), `app.rs`, `.ftl`; Test `crates/planora-app/tests/move_dialog.rs`

**Interfaces:**
- Consumes: Tasks 1 bis 5, `snap_pick::view_input`.
- Produces: `MoveDialog::{new(state), after_paste(state, bodies), edit(state, id) -> Option<_>, sync, show, ok, finish}`
  mit den Signaturen von `UcsDialog`; `MoveDialog::preview(&self, state) -> Result<DMat4, Msg>`;
  `enum MoveType { Free, Translate, Rotate, PointToPoint, PointToPosition }`; `enum MoveObject { Bodies }`, damit TP 13
  „Flächen“ ergänzen kann; bei nur einem Eintrag wird das Feld nicht gezeigt.

- [ ] **Step 1: Tests schreiben:** `fields_match_each_type` (Listen aus O1 bis O3),
  `type_and_direction_are_remembered_but_not_the_copy` (O4), `ok_is_locked_without_motion`,
  `copy_without_motion_adds_only_the_copy_step`, `copy_and_move_are_two_steps_and_one_undo`,
  `escape_after_paste_keeps_the_copy` (O13), `escape_leaves_nothing_otherwise`,
  `position_fields_start_at_the_point` und `reset_position_restores_them`, `the_preview_does_not_recompute`
  (Rechenzähler des Dokuments unverändert), `mesh_bodies_cannot_be_picked`.
- [ ] **Step 2:** Lauf `test(/^move_dialog::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** Vorschau über die vorhandene Körper-Matrix der Darstellung; fehlt sie, je Körper eine
  Modellmatrix im Zeichenaufruf ergänzen.
- [ ] **Step 4:** Lauf `move_dialog` und `dialog_dock_keys`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E1: Dialog Verschieben/Kopieren“.

### Task 7: Triade und Drehpunkt

**Files:** Create `planora-app/src/move_triad.rs`; Modify `move_dialog.rs`; Test `crates/planora-app/tests/move_triad.rs`

**Interfaces:**
- Consumes: `Triad`, `triad_layout`, `triad_hit`, `triad_paint` aus `sketch_triad.rs`.
- Produces: `MoveTriad { triad: Triad, done: DMat4, live: DMat4 }`; `MoveTriad::commit_handle(&mut self)`;
  `drag_step_mm(units_per_px: f64) -> f64` (kleinste Zahl aus 1-2-5·10ⁿ mit mindestens 6 px); `ANGLE_STEP_DEG = 5.0`.

- [ ] **Step 1: Tests schreiben:** `a_click_puts_the_triad_there_with_the_face_normal`,
  `preselection_uses_the_low_corner_of_the_first_body` (O5), `fields_count_along_the_triad` (O6),
  `the_next_handle_starts_at_zero_and_keeps_the_pose` (O8), `dragging_snaps_to_one_millimetre_and_five_degrees`,
  `drag_step_follows_the_zoom` (0,1 mm/px → 1; 1 mm/px → 10), `copy_locks_after_a_free_motion` (O9),
  `set_pivot_moves_the_triad_not_the_body` (O10), `a_drag_is_cancelled_by_escape`.
- [ ] **Step 2:** Lauf `test(/^move_triad::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** Gesamtlage = `live · done`; OK schreibt `Motion::Free` aus dem Produkt.
- [ ] **Step 4:** Lauf, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E1: Triade zum freien Verschieben“.

### Task 8: Bearbeiten und Abschluss Etappe 1

**Files:** Modify `move_dialog.rs`, `feature_dialog.rs`, `history_bar/view.rs`, `browser.rs`, `docs/funktionen.md`,
`CHANGELOG.md`; Test `crates/planora-app/tests/move_edit.rs`

- [ ] **Step 1: Tests schreiben:** `editing_shows_no_copy_field_and_a_fixed_object_type`,
  `free_edits_add_to_the_old_pose` (O11), `type_and_selection_can_change`,
  `confirming_an_old_move_changes_nothing`, `an_old_move_with_a_rotation_becomes_a_new_step_in_place` (gleiche
  `FeatureId`, spätere Schritte bleiben heil), `editing_hides_the_result_and_shows_the_input`.
- [ ] **Step 2:** Lauf `test(/^move_edit::/)`, erwartet: FAIL.
- [ ] **Step 3: Umsetzen.** Doppelklick und „Feature bearbeiten“ öffnen für `Move` und `MoveBodies` den neuen Dialog.
- [ ] **Step 4:** `cargo nextest run -p planora-app -p planora-feature -p planora-project`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E1: Verschieben bearbeiten“. Vault-Notiz zu Etappe 1.
- [ ] **Step 6:** Schnittstelle für TP 13 in den gemeinsamen Notizordner schreiben (`TP9-Schnittstelle-fuer-TP13.md`):
  `Motion`, `Motion::matrix`, `MoveObject`, was TP 13 selbst baut.

---

# Etappe 2: Ausrichten

### Task 9: Ausrichten rechnen

**Files:** Create `crates/planora-feature/src/align.rs`; Modify `placement.rs`, `format.rs`, `convert.rs`; Test
`crates/planora-feature/tests/align.rs`, `format_46_bodies.rs`

**Interfaces:**
- Produces: `AlignRef`, `Motion::Align` wie in der Spec; `AlignFrame { origin, z, x, kind: AlignKind }`,
  `enum AlignKind { Point, Line, Plane, Circle, Axis, Snap }`;
  `align_frame(doc, r: &AlignRef, solids, tol) -> Result<AlignFrame, FeatureError>`;
  `align_matrix(from: &AlignFrame, to: &AlignFrame, flip: bool, quarter_turns: u8) -> DMat4`;
  `angle_allowed(from: AlignKind, to: AlignKind) -> bool` (nur Punkt–Punkt und Fangpunkt–Fangpunkt).

- [ ] **Step 1: Tests schreiben:** je Zeile der Belegtabelle ein Test mit genau diesen Maßen (B ist dort 50 mm hoch),
  Vergleich der Hüllbox auf 1e-6 mm. Dazu `flip_turns_about_x`, `each_click_turns_minus_ninety_degrees`,
  `opposite_axes_turn_about_x`, `it_follows_the_target` (O15), `align_roundtrips_in_format_46`.
- [ ] **Step 2:** Lauf `test(/^align::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** Verschiebung nach der Drehung, Ursprung `o` von „Von“, Ziel `p` mit Achse `d`:
  - Ziel Ebene: `((p−o)·d)·d`. Ziel Linie oder Achse: `(p−o) − ((p−o)·d)·d`.
  - Ziel Punkt, Kreis, Fangpunkt: Quelle Linie oder Achse: Anteil von `p−o` quer zur Achse; Quelle Ebene: Anteil
    entlang der Normalen; sonst `p−o`.
- [ ] **Step 4:** Lauf `align` und `format_46_bodies`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E2: Ausrichten rechnen“.

### Task 10: Dialog „Ausrichten“

**Files:** Create `planora-app/src/align_dialog.rs`; Modify `keymap/defaults.rs` (`Action::Align`,
`modell.ausrichten`, ohne Taste), `commands.rs`, `command_catalog.rs`, `detach/place.rs` (`align`), `.ftl`,
`docs/funktionen.md`, `CHANGELOG.md`; Test `crates/planora-app/tests/align_dialog.rs`

**Interfaces:**
- Produces: `AlignDialog` mit den Methoden von `MoveDialog`;
  `align_pick(state, rect, pos) -> Option<(BodyRef, AlignRef)>` mit der Rangfolge F9 und `ALIGN_CATCH_PX = 8.0`.

- [ ] **Step 1: Tests schreiben:** `corner_before_edge_before_snap_before_face`, `a_corner_is_stored_as_a_point`,
  `the_first_pick_chooses_the_body`, `the_target_must_be_another_body`,
  `angle_button_only_for_point_and_snap_pairs`, `one_undo_and_the_name_ausrichten1`, `escape_leaves_nothing`,
  `editing_restores_both_picks`.
- [ ] **Step 2:** Lauf `test(/^align_dialog::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Lauf, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E2: Dialog Ausrichten“. Vault-Notiz zu Etappe 2.

---

# Etappe 3: Maßstab

### Task 11: Elliptische Flächen im Kern

**Files:** Create `planora-kernel/src/elliptic.rs`; Modify `geometry.rs`, `transform.rs`, `boolean/general.rs`,
`boolean/surfsurf.rs` (`surface_name`), `.ftl`; Test `crates/planora-kernel/tests/elliptic_surfaces.rs`

**Interfaces:**
- Produces: `Surface::EllipticCylinder { frame, major, minor }`, `Surface::EllipticCone { frame, radius, slope, ratio }`
  mit `P = o + (radius + slope·v)(cos u·x + ratio·sin u·y) + v·z`, `0 < ratio < 1`; passende `SurfaceKind`;
  `Surface::elliptic_cylinder(frame, a, b, tol)` und `Surface::elliptic_cone(…)`, die Achsen tauschen und bei gleichen
  Halbachsen die runde Fläche liefern; `bounded_nurbs` deckt beide exakt ab;
  `Surface::round_map(&self) -> Option<DMat4>` (Streckung, die die Fläche rund macht).

- [ ] **Step 1: Tests schreiben:** `points_normals_and_implicit_agree`, `project_finds_the_nearest_point` (gegen
  Abtastung mit 10 000 Punkten, 1e-7), `equal_axes_give_the_round_surface`, `swapped_axes_are_normalised`,
  `nurbs_form_is_exact` (1e-9), `the_cone_stops_at_its_apex`, `similar_transforms_keep_the_type`.
- [ ] **Step 2:** Lauf `test(/^elliptic_surfaces::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** `project`: Newton auf den Winkel mit Startwert aus dem Quadranten, Rückfall Halbierung. In
  Dateien außerhalb dieser Aufgabe bekommt jeder neue Fall vorläufig die benannte Ablehnung wie bei Freiform; sie stehen
  als Liste im Commit-Text und werden in Task 13 und 14 abgearbeitet.
- [ ] **Step 4:** `cargo nextest run -p planora-kernel`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E3: elliptische Zylinder und Kegel im Kern“.

### Task 12: Schneiden mit elliptischen Flächen

**Files:** Modify `boolean/surfsurf.rs`, `boolean/{classify,imprint,uv,section}.rs`; Test
`crates/planora-kernel/tests/elliptic_intersections.rs`

**Interfaces:**
- Consumes: `round_map`, `bounded_nurbs`.
- Produces: `Curve::affine_image(&self, m: &DMat4) -> Result<Curve, KernelError>` (Kreis und Ellipse werden exakt Kreis
  oder Ellipse); `intersect_surfaces` behandelt elliptische Paare.

- [ ] **Step 1: Tests schreiben:** `a_plane_cuts_an_elliptic_cylinder_in_lines_or_an_ellipse`,
  `a_plane_cuts_an_elliptic_cone`, `the_same_elliptic_cylinder_is_coincident`,
  `coaxial_same_ratio_uses_the_round_case`, `other_pairs_go_through_nurbs` (Zylinder quer durch elliptischen Zylinder),
  `every_curve_lies_on_both_surfaces` (1e-6).
- [ ] **Step 2:** Lauf `test(/^elliptic_intersections::/)`, erwartet: FAIL.
- [ ] **Step 3: Umsetzen:** gemeinsame Streckung `m` beider Flächen suchen; gibt es sie, `m⁻¹(A) ∩ m⁻¹(B)` rechnen und
  die Kurven mit `affine_image` zurückbringen; sonst der Freiform-Weg.
- [ ] **Step 4:** `cargo nextest run -p planora-kernel`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E3: Schnitte mit elliptischen Flächen“.

### Task 13: Körper ungleichmäßig skalieren, vernetzen und kombinieren

**Files:** Create `planora-kernel/src/scale.rs`; Modify `bounds.rs`, `curvature.rs`, `validate.rs`, `face_merge.rs`,
`extrude_taper.rs`, `revolve.rs`, `blend/*`, `planora-mesh/src/{discretize,tessellate,trimmed}.rs`; Test
`crates/planora-kernel/tests/scale.rs`, `crates/planora-mesh/tests/scale_boolean.rs`

**Interfaces:**
- Produces: `Solid::scaled(&self, point: DVec3, factors: DVec3) -> Result<Solid, KernelError>`; neuer Fehler
  `KernelError::InvalidScale`.

- [ ] **Step 1: Tests schreiben:**
  - `a_box_scales_exactly`: 40×30×20 mit (2, 1, 0,5) um (0,0,0): Hüllbox 80×30×10.
  - `a_cylinder_scaled_across_is_elliptic`, `along_its_axis_stays_round` (S5), `a_cone_becomes_elliptic` (S6),
    `sphere_and_torus_become_nurbs` (S7).
  - `equal_factors_keep_all_types`, `zero_and_negative_are_rejected`.
  - `an_oblique_cylinder_scales_to_a_closed_solid`: Achse (1,1,1), Faktoren (2,1,1): `validate` ohne Befund, Netz dicht.
  - `the_volume_is_the_product_of_the_factors` für alle Grundkörper, 1e-6 relativ.
  - `tags_and_ids_stay`.
  - in `scale_boolean`: Vereinigen, Abziehen, Schneiden eines skalierten Zylinders mit Quader und rundem Zylinder;
    `two_halves_of_an_elliptic_cylinder_join_again`.
- [ ] **Step 2:** Läufe `test(/^scale::/)` und `test(/^scale_boolean::/)`, erwartet: FAIL.
- [ ] **Step 3: Umsetzen.** Zylinder und Kegel als Quadrik: 4×4-Matrix `M⁻ᵀ Q M⁻¹`, der Achsvektor ist beim Zylinder das
  Bild der alten Achse; beim Kegel liefern die Eigenvektoren der oberen 3×3-Matrix die Achsen, `z` ist der mit
  abweichendem Vorzeichen. `patch` nach Festlegung B. Verrunden lehnt elliptische Flächen benannt ab (F6).
- [ ] **Step 4:** `cargo nextest run -p planora-kernel -p planora-mesh`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E3: Körper ungleichmäßig skalieren“.

### Task 14: Übrige Stellen und STEP

**Files:** Modify alle verbliebenen Treffer von `Surface::Cone` und `SurfaceKind::Cone` in `planora-measure`,
`planora-drawing`, `planora-render`, `planora-feature`, `planora-app`, `planora-step`; Test
`crates/planora-step/tests/elliptic.rs`, `crates/planora-measure/tests/elliptic.rs`,
`crates/planora-drawing/tests/elliptic.rs`

**Interfaces:**
- Produces: `LineRef::Revolved`, Achse „Durch Zylinder/Kegel“ und BKS-Richtung nehmen elliptische Flächen an.

- [ ] **Step 1: Tests schreiben:** `volume_area_and_centroid_match_the_mesh` (1e-4 relativ), `no_radius_is_offered`,
  `a_section_view_through_an_elliptic_cylinder_has_an_ellipse`, `silhouettes_are_the_two_tangent_lines`,
  `the_axis_of_an_elliptic_cylinder_is_pickable`, `step_writes_an_extruded_ellipse`,
  `step_roundtrip_keeps_volume_and_closes`.
- [ ] **Step 2:** Läufe `test(/^elliptic::/)` je Crate, erwartet: FAIL.
- [ ] **Step 3: Umsetzen.** Die Liste aus Task 11 ganz abarbeiten. Export: `SURFACE_OF_LINEAR_EXTRUSION` über `ELLIPSE`,
  Kegel als rationale `B_SPLINE_SURFACE`.
- [ ] **Step 4:** `cargo nextest run --workspace -E 'test(/elliptic/)'` und die Tests der geänderten Crates, erwartet: grün.
- [ ] **Step 5:** Prüfen, dass keine vorläufige Ablehnung aus Task 11 übrig ist; bleibende Ablehnungen in
  `offene-punkte.md` nennen. Commit „TP 9 E3: elliptische Flächen in Messen, Zeichnung, Anzeige und STEP“.

### Task 15: Schritt „Maßstab“

**Files:** Modify `model.rs`, `compute.rs`, `formulas.rs`, `format.rs`, `convert.rs`; Test
`crates/planora-feature/tests/body_scale.rs`, `format_46_bodies.rs`

**Interfaces:**
- Produces: `FeatureKind::ScaleBodies(BodyScale)`, `BodyScale`, `ScaleFactors` wie in der Spec; `FieldKey::{MassstabX,
  MassstabY, MassstabZ}` (einheitlich: vorhandenes `Massstab`); `KindDto::KoerperSkalieren`.

- [ ] **Step 1: Tests schreiben:** `several_bodies_scale_about_one_point`, `the_point_follows_its_body`,
  `formulas_drive_the_factors`, `zero_and_negative_factors_are_errors` (S3, S4), `names_and_keys_stay`,
  `scale_roundtrips_in_format_46`.
- [ ] **Step 2:** Lauf `test(/^body_scale::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen**, `carried_body` ergänzen.
- [ ] **Step 4:** Lauf `planora-feature` und `planora-project`, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E3: Schritt Maßstab“.

### Task 16: Dialog „Maßstab“

**Files:** Create `planora-app/src/scale_dialog.rs`; Modify `keymap/defaults.rs` (`Action::Scale`,
`modell.massstab`, ohne Taste), `commands.rs`, `command_catalog.rs`, `detach/place.rs` (`scale_bodies`), `.ftl`,
`docs/funktionen.md`, `CHANGELOG.md`; Test `crates/planora-app/tests/scale_dialog.rs`

- [ ] **Step 1: Tests schreiben:** `fields_match_the_type` (O19), `switching_the_type_resets_to_one`,
  `the_point_starts_at_a_corner` (F5), `a_body_without_corners_leaves_the_point_empty` (Kugel, OK gesperrt),
  `one_arrow_or_three` (O21), `dragging_does_not_snap`, `ok_is_locked_at_factor_one`,
  `one_undo_and_the_name_massstab1`, `everything_can_be_edited` (O22).
- [ ] **Step 2:** Lauf `test(/^scale_dialog::/)`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** Vorschau als Matrix; die echte Rechnung erst bei OK.
- [ ] **Step 4:** Lauf, erwartet: grün.
- [ ] **Step 5:** Commit „TP 9 E3: Dialog Maßstab“. Vault-Notiz zu Etappe 3.

---

# Abschluss

### Task 17: Gesamtprüfung und Unterlagen

- [ ] **Step 1:** Prüfung des ganzen Zweigs durch einen frischen Prüfer, Funde beheben.
- [ ] **Step 2:** `docs/funktionen.md`, `CHANGELOG.md`, `offene-punkte.md` (F2, F4 bis F10, bleibende Ablehnungen) und
  im Vault `Gegenüberstellung Fusion.md` nachziehen.
- [ ] **Step 3:** `master` einmergen, Formatnummer prüfen (44 und 45 hat dort TP 13 mit Schale und Flächenschritten, deshalb 46).

### Task 18: Volle Läufe und Handtest

- [ ] **Step 1:** Prüfen, dass keine andere Session testet, `Test-Belegung.md` eintragen.
- [ ] **Step 2:** `powershell -File tools\pruefung.ps1` im Hintergrund, erwartet in der letzten Zeile: GRUEN.
- [ ] **Step 3:** `powershell -File tools\pruefung.ps1 -Linux` im Hintergrund, erwartet: GRUEN. Danach WSL aufräumen.
- [ ] **Step 4:** Dennis eigens um das Go für den Handtest bitten (1920×1080, umgeleitete Ordner). Ablauf: je Typ einmal
  verschieben, Kopie mit Strg+V, Ausrichten Fläche auf Fläche und Kreis auf Kreis, Zylinder ungleich skalieren und
  mit einem Quader verbinden, Entfernen und zurückholen, Speichern und Laden.
- [ ] **Step 5:** Übergabe in `Sessions/`, Roadmap, Test-Builds und Fotos löschen. Auf „bitte mergen“ warten.
