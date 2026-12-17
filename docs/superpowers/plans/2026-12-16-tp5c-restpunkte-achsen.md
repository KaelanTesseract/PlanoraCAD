# TP 5c Restpunkte und Konstruktionsachsen – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** TP 5 abschließen: Drehen folgt den Fusion-Messungen vom 2026-12-16 (Drehsinn nach der Skizzennormalen, Drehung um eine Raumachse bei ausgeschalteter Projektion), die Restpunkte des Extrudierens sind erledigt, und es gibt Konstruktionsachsen in den sechs Fusion-Arten als eigenen Schritt, nutzbar überall, wo heute eine Achse gewählt wird.

**Architecture:** Zuerst Drehen (Abschnitt 5) und Extrudieren (Abschnitt 6), dann die Achsen (Abschnitt 4). Der Drehsinn wird in `revolve_build.rs` je Profil über die Ausrichtung der Achse gesetzt, nur für Teildrehungen (volle Drehungen bleiben bitgleich, darum kein Merker und keine Formatgrenze). Für eine Achse parallel zur Profilebene außerhalb davon bekommt der Kernel eine neue Datei `revolve_offset.rs` (nur Linien parallel oder senkrecht zur Achse; alles andere benannte Ablehnung). Die Achse ist ein neues `FeatureKind::Axis(AxisFeature)` in `planora-feature/src/axes.rs`, gebaut wie `PlaneFeature`; `AxisRef` und `DirectionRef` bekommen je eine Variante für die Konstruktionsachse. Die App bekommt `axis_dialog.rs` nach dem Muster von `plane_dialog.rs`, Striche und Auswahl in der Ansicht wie die Ebenen und Einträge im Baumordner „Konstruktion“. Dateiformat 36 nur mit Achse.

**Tech Stack:** Rust-Workspace, egui/eframe, eigener B-Rep-Kernel (`planora-kernel`), cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-16-tp5c-restpunkte-achsen-design.md` (Commit 703cae5c), Zweig `feature/tp5c-achsen` von master `b8e152e8`. Messwerte aus §5 und §6 sind die Sollwerte; in den Tests stehen sie in mm (Fusion-cm × 10, cm³ × 1000).

## Global Constraints

- Verhalten wie Fusion und die Messwerte der Spec; jede Abweichung mit Vermerk in `docs/superpowers/offene-punkte.md`, neuer Abschnitt „TP 5c – Restpunkte und Konstruktionsachsen“.
- Keine Änderung unter `crates/planora-kernel/src/boolean/**` und an den geschützten Netz-Pfaden (`planora-mesh` tessellate/trimmed/discretize/check). Aufrufen ist erlaubt (z. B. `face_geom`, `point_in_face_at`), Ändern nicht. Neue Kernel-Dateien außerhalb davon sind erlaubt.
- Dateiformat: `FORMAT_VERSION` = 36, geschrieben **nur**, wenn das Dokument ein `FeatureKind::Axis` enthält. Alle anderen Dokumente werden bytegleich wie bisher geschrieben und rechnen gleich (Golden-Dateien unverändert). Ältere Programmstände melden bei 36 „zu neu“.
- Drehsinn: Ein positiver Winkel schwenkt das Profil zuerst zur Drehnormalen (Task 1) = Fusion-Skizzennormale (`fusion_normal`); die Ebenenrahmen selbst werden nicht umgelegt. `ROTATION_SIGN = −1.0` bleibt die einzige Vorzeichenstelle. Volle Drehungen (`Span::Full`) werden nie umorientiert. Plug-in-Rezepte (Kernel `revolve_about_line` direkt) bleiben unverändert (Rechtsdrehung um ihre Achsrichtung).
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`; keine deutschen Literale im Code, keine Farb-Literale (neue Farben im Thema `crates/planora-app/src/theme.rs` neben `plane_edge`). Namen wie die deutsche/englische Fusion; die englischen Befehlsnamen vor dem Festschreiben gegen die Fusion-Hilfe prüfen.
- Kein Text aus Autodesk-Material, keine Fusion-Meldungen übernehmen; jede Fehlermeldung hat einen eigenen Schlüssel und eigenen Wortlaut. Lizenzen: `cargo deny check` grün, keine neuen Abhängigkeiten.
- Ein Befehl = ein Schritt im Verlauf = ein Rückgängig-Schritt; Esc/Abbrechen/Werkzeugwechsel hinterlassen nichts.
- Neue Fenster: `Dialog::new(..).dock_key(..)` mit Schlüsseln aus `detach::DIALOG_KEYS` (`crates/planora-app/src/detach/place.rs`); neue Schlüssel dort eintragen; `tests/dialog_dock_keys.rs` und `detach/tests.rs` grün.
- Jeder neue Befehl hat eine Zeile in `keymap/defaults.rs` **ohne Vorgabetaste** (Fusion hat keine) und ist in den Einstellungen belegbar. Befehlskennungen bestehender Befehle bleiben (belegte Tasten bleiben erhalten).
- Kommentare deutsch.
- Neue Testdatei → `python tools/bundle-tests.py` (Integrationstests laufen gebündelt in `tests/all.rs`). Einzeltest: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`. Tests von `planora-app` immer mit nextest.
- Commits: `git -c user.email=info@dennis-guse.de commit …`, Nachricht beginnt mit `TP 5c Task N:`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nur auf `feature/tp5c-achsen`, kein Push.
- Vor dem Merge: `powershell -File tools\pruefung.ps1`, danach `-Linux`, beide GRUEN; kein CI vor dem Merge. Handtest nur nach Dennis' Go (1920×1080, `tools/gui-drive.ps1`). Nach jedem Testlauf WSL aufräumen (`pgrep -af 'cargo|rustc|wsl-s6'`, dann `/root/target-s6` und `/root/PlanoraCAD/target` löschen, `df -h /`). Testaufnahmen nie ins Repository. PCB-Zweige bleiben außen vor.

## Review Focus

1. **Alte Datei mit Drehen öffnen, nichts ändern, speichern**: bytegleich, Körper bitgleich (Flächenrollen, Volumen), auch mit umgekehrt gezeichneter Achslinie und Profil links der Achse, weil volle Drehungen nicht umorientiert werden. Tests in Task 1 (`full_turn_is_never_reoriented`) und Task 7 (`old_documents_stay_byte_identical`).
2. **Bezug einer Achse geht verloren** (Skizzenpunkt gelöscht, Fläche verbraucht, Ebene im Fehler): Fehler am Achsschritt und am nutzenden Schritt mit Namen, nie still eine andere Achse. Tests in Task 6 (`lost_reference_is_an_error_not_a_replacement`) und Task 10 (`revolve_about_a_failed_axis_reports_the_axis`).
3. **Entartete Eingaben der Achse**: parallele Ebenen, zweimal derselbe Punkt, Kugel statt Zylinder, Ellipse/Spline als Kante, „Senkrecht an Punkt“ nach einer Änderung neben der Fläche: je eine benannte Meldung. Tests in Task 6.
4. **Raumachse mit Profilen, die der Kern nicht bauen kann** (Bogen, schräge Linie, Profil über der Fußlinie, Teilwinkel, der sich selbst überdeckt, schräge Achse): benannte Ablehnung, nie ein falscher Körper. Tests in Task 2 und 3.
5. **Einfügen am Marker vor späteren Körperbezügen** (Verbinden, Ausschneiden, das den Körper ganz entfernt; Auto-Beteiligte): spätere Bezüge folgen dem Körper oder werden `BodyNotFound`, nie still ein anderer Körper; ein Rückgängig-Schritt. Tests in Task 5 (`insert_join_at_marker_rewires_later_move`, `insert_cut_removing_the_body_at_marker_is_a_named_error`).

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/planora-feature/src/planes.rs`, `revolve_build.rs` | Fusion-Normale der Ebenen, Drehnormale, Ausrichtung der Achse je Profil, Raumachse bei Projektion aus |
| `crates/planora-kernel/src/revolve_offset.rs` (neu) | Drehen um eine Achse parallel zur Profilebene |
| `crates/planora-kernel/src/error.rs`, `lib.rs` | neue `KernelError`-Varianten, Export |
| `crates/planora-feature/src/extrude_options.rs`, `revolve_options.rs` | M3: Beteiligte bei Neuer Körper keine Abhängigkeit; `AxisRef::Construction` in den Abhängigkeiten |
| `crates/planora-feature/src/plugin_bodies.rs`, `timeline.rs`, `recompute.rs`, `snapshot.rs` | `body_creator`, Umhängen beim Einfügen, Bezug nach dem Laden |
| `crates/planora-feature/src/axes.rs` (neu) | `AxisFeature`, `AxisDef`, `AxisLine`, `compute_axis`, `display_segment` |
| `crates/planora-feature/src/planes.rs`, `pull_direction.rs`, `spun_profile.rs`, `model.rs`, `compute.rs`, `face_refs.rs`, `visibility.rs`, `timeline.rs`, `ops.rs`, `formulas.rs`, `lib.rs` | Einbindung der Achse |
| `crates/planora-project/src/format.rs`, `convert.rs` | Format 36 |
| `crates/planora-render/src/scene.rs`, `pick.rs` | `Pick::Axis`, `pick_axis` |
| `crates/planora-app/src/axis_dialog.rs` (neu) | Fenster und Befehle der Achse |
| `crates/planora-app/src/state.rs`, `browser.rs`, `sketch_view.rs`, `viewport.rs`, `theme.rs`, `undo_labels.rs`, `history_bar/model.rs`, `properties.rs`, `feature_dialog.rs`, `commands.rs`, `app.rs`, `icons.rs`, `keymap/defaults.rs`, `detach/place.rs` | Achse in App, Baum, Ansicht, Menü, Tasten |
| `crates/planora-app/src/revolve_dialog.rs`, `plane_dialog.rs`, `spun_profile_dialog.rs`, `pull_dialog.rs`, `pull_pick.rs` | Konstruktionsachse als Achse wählbar |
| `crates/planora-i18n/languages/de.ftl`, `en.ftl` | Texte |
| `docs/funktionen.md`, `docs/superpowers/offene-punkte.md`, `CHANGELOG.md` | Doku |

---

### Task 1: Drehsinn nach der Skizzennormalen (Spec §5.1, §5.3)

**Files:**
- Modify: `crates/planora-feature/src/planes.rs` (`fusion_normal`), `crates/planora-feature/src/revolve_build.rs` (`profile_and_axis`, `tools`, `axis_geometry`, Doku von `ROTATION_SIGN`)
- Test: `crates/planora-feature/tests/planes.rs` (Fusion-Normalen), `crates/planora-feature/tests/revolve_extent.rs` (neue `fusion_…`-Tests), `crates/planora-feature/tests/revolve_build.rs`

**Interfaces:**
- Produces (privat in `revolve_build.rs`, Task 3 nutzt sie):
  - In `planes.rs`: `pub fn fusion_normal(doc: &Document, base: &PlaneBase, solids: &[&Solid], tol: &Tolerance) -> Result<DVec3, FeatureError>` – die Skizzennormale, die Fusion für diese Ebene hat (gemessen über die API, n = xDirection × yDirection). Unsere Rahmen bleiben unverändert (alte Dateien); nur der Drehsinn nutzt diese Normale. Regeln:
    - Grundebenen: XY (0,0,1), XZ **(0,1,0)** (unser Rahmen: z = −Y), YZ (1,0,0). Ebene Körperfläche: Außennormale.
    - `PlaneDef::Offset`: Normale der Basis.
    - `PlaneDef::Angle`: wie `angle_frame`, aber mit der Fusion-Normalen der Bezugsebene als `reference` (`StdAxis::X`/`Y` → XY, `StdAxis::Z` → XZ, also +Y statt −Y; Skizzenlinie → `fusion_normal` der Skizzenebene; Körperkante → Außennormale der angrenzenden ebenen Fläche wie heute; Konstruktionsachse → die Bezugsregel aus Task 6), um die Achse um den Winkel gedreht.
    - `PlaneDef::Mid { a, b }`: parallel → Fusion-Normale von `a`; schneidend → Winkelhalbierende wie `mid_frame`, gerechnet mit den Fusion-Normalen von `a` und `b` (Seite von `a`).
    - `PlaneDef::ThreePoints`: `normalize((p2 − p1) × (p3 − p1))` (gleich unserem Rahmen-z; Fusions x-Richtung ist −(p2 − p1), unsere +(p2 − p1), für die Normale ohne Belang).
    - `PlaneDef::Tangent`: Rahmen-z.
  - `fn turn_normal(doc: &Document, sketch: Option<FeatureId>, frame: &Frame) -> DVec3` (privat in `revolve_build.rs`) – die Drehnormale: bei einem Profil aus Flächen `frame.z` (Außennormale, wie `face_profiles` sie liefert); bei einer Skizze `fusion_normal` ihrer Ebene (`SketchPlane::Standard`/`OnFace`/`OnPlane` → `PlaneBase`).
  - `fn oriented(p: &Profile, pa: DVec2, pb: DVec2, frame: &Frame, normal: DVec3, tol: f64) -> Result<(DVec2, DVec2), FeatureError>` – liefert `(pa, pb)` oder `(pb, pa)`, sodass mit dem Achssystem `af` aus `axis_profile` gilt: `ROTATION_SIGN * af.y.dot(normal) > 0` (`af.y = af.z × af.x`).
- `tools`: je Profil wird `oriented` nur angewandt, wenn `angle_span` `Span::Part` ergibt (also auch für „Auf Objekt“ und beide Seiten); bei `Span::Full` gehen `pa`, `pb` unverändert an `revolve_about_line` (bitgleich, alte Dateien vor Format 35 kennen nur volle Drehungen). Für „Auf Objekt“ wird `af` aus der orientierten Achse gebildet, bevor `target_angle` rechnet.
- `axis_geometry` liefert `axis_dir` der orientierten Achse des ersten Profils (Griffe und Vorschau folgen), außer die Optionen ergeben eine volle Drehung.

- [ ] **Step 1: Failing tests** – zuerst `fusion_normal` mit den Fusion-Messwerten (Versätze in mm statt cm, Toleranz 1e-9):

```rust
// planes.rs (Tests)
#[test] fn fusion_normal_of_the_standard_planes() { /* XY (0,0,1), XZ (0,1,0), YZ (1,0,0) */ }
#[test] fn fusion_normal_of_offset_planes_is_the_base_normal() { /* XY +10, XZ +10, YZ +10: wie die Basis */ }
#[test] fn fusion_normal_of_angle_planes() { /* 30° um X ab XZ (Skizzenlinie entlang X in einer Skizze auf XZ): (0; 0,866; 0,5); 30° um Z (StdAxis::Z, Bezug XZ): (−0,5; 0,866; 0); 30° um X (StdAxis::X, Bezug XY): (0; −0,5; 0,866); 30° um Y ab YZ (Skizzenlinie entlang Welt-Y in einer Skizze auf YZ): (0,866; 0; −0,5) */ }
#[test] fn fusion_normal_of_a_midplane_is_the_first_normal() { /* Mitte XZ / XZ +20: (0,1,0) */ }
#[test] fn fusion_normal_of_three_points() { /* (0,0,0), (10,0,0), (0,0,10): (0,−1,0) */ }
```

Dann die Drehtests (Profil wie `base()` in `revolve_extent.rs`: Rechteck x 10..20, y 0..10 auf XY; `angle(90.0)`; Volumen 750π = 2356,19 mm³)

```rust
// revolve_extent.rs
#[test] fn fusion_reversed_axis_line_still_turns_towards_plus_z() { /* Achslinie (0,10)→(0,0): z 0..20 */ }
#[test] fn fusion_profile_left_of_the_axis_turns_towards_plus_z() { /* Rechteck x −20..−10: z 0..20, x −20..0 */ }
#[test] fn fusion_sketch_on_xz_turns_towards_plus_y() { /* Skizze auf XZ, Rechteck Skizze x 10..20, y 0..10 (Welt x 10..20, z 0..10), Achse Skizzen-y (Welt z): Welt y 0..20, V 2356,19 */ }
#[test] fn sketch_on_an_xz_offset_plane_turns_towards_plus_y() { /* Skizze auf Versatzebene XZ +10, sonst wie oben: Welt y 0..20 (Rahmen-z wäre −Y) */ }
#[test] fn fusion_sketch_on_yz_turns_towards_plus_x() { /* Skizze auf YZ, Rechteck Skizze x 10..20, y 0..10, Achse Skizzen-y: Welt x 0..20 */ }
#[test] fn fusion_axis_x_turns_towards_plus_z() { /* XY, Rechteck x 0..10, y 10..20, Achslinie (0,0)→(10,0): z 0..20 */ }
#[test] fn face_profile_turns_towards_its_outer_normal() { /* Würfel 0..20, Deckfläche z=20 als Profil, Achse obere Kante x=0, z=20 (y-Richtung): z 20..40, x 0..20, V 2000π = 6283,19 */ }
#[test] fn fusion_vertex_opposite_gives_180_degrees() { /* Eckpunkt (−15, 5, 0): V 1500π = 4712,39 */ }
#[test] fn fusion_vertex_above_gives_45_degrees_for_both_line_directions() { /* Eckpunkt (15, 5, 15), Achslinie aufwärts und abwärts: je V 375π = 1178,10 */ }
#[test] fn fusion_vertex_in_the_profile_half_plane_is_refused() { /* Eckpunkt (25, 5, 0): Fehlertext von `revolve-angle-zero` */ }
// revolve_build.rs
#[test] fn full_turn_is_never_reoriented() { /* volle Drehung mit Achslinie abwärts und Profil links: Flächenrollen, Flächenzahl und Volumen 3000π gleich dem Stand vor diesem Task (Werte vorher mit dem alten Code bestimmen und als Konstanten eintragen) */ }
#[test] fn grips_follow_the_oriented_axis() { /* axis_geometry bei Achslinie abwärts, Teilwinkel: start_direction(90.0) ≈ +Z */ }
```

- [ ] **Step 2:** `python tools/bundle-tests.py`, dann `cargo nextest run -p planora-feature -E 'test(/^(revolve_extent|revolve_build)::/)'`. dazu `-E 'test(/^planes::/)'`. Erwartet: FAIL bei `fusion_normal` (fehlt), Linie abwärts, Profil links, XZ, Achse X und dem Eckpunkt bei abwärts gezeichneter Linie.
- [ ] **Step 3:** `fusion_normal`, `turn_normal` und `oriented` implementieren, in `tools` und `axis_geometry` einsetzen; die Doku von `ROTATION_SIGN` um die Regel „zuerst zur Drehnormalen“ ergänzen. Bestehende Tests, die eine Teildrehung mit umgekehrter Linie oder linkem Profil auf der alten Seite erwarten, auf die Fusion-Seite umstellen (im Commit nennen).
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-feature -E 'test(/revolve/)'`.
- [ ] **Step 5: Commit** `TP 5c Task 1: Drehsinn zur Skizzennormalen wie Fusion`

---

### Task 2: Kernel – Drehen um eine Achse parallel zur Profilebene (Spec §5.2)

**Files:**
- Create: `crates/planora-kernel/src/revolve_offset.rs`
- Modify: `crates/planora-kernel/src/error.rs` (Varianten und `tr!`-Schlüssel), `lib.rs` (Export), `de.ftl`/`en.ftl`
- Test: `crates/planora-kernel/tests/revolve_offset.rs`

**Interfaces:**
- Produces: `pub fn revolve_offset_axis(profile: &Profile, frame: &Frame, axis_point: DVec3, axis_dir: DVec3, start: f64, sweep: f64, tol: &Tolerance) -> Result<Solid, KernelError>` – dreht das ebene Profil (in `frame`) um die Raumachse von `start` um `sweep` (Bogenmaß, Rechtsdrehung um `axis_dir`, 0 = Lage des Profils).
- Neue `KernelError`-Varianten mit eigenen Schlüsseln: `RevolveOffsetPlacement` (`kernel-revolve-offset-placement`: Achse nicht parallel zur Ebene oder in der Ebene), `RevolveOffsetShape` (`kernel-revolve-offset-shape`: Profil hat Bögen, Freiformkurven oder Linien, die weder parallel noch senkrecht zur Achse liegen), `RevolveOffsetSide` (`kernel-revolve-offset-side`: Profil berührt oder kreuzt die Fußlinie, die Projektion der Achse in die Ebene), `RevolveOffsetOverlap` (`kernel-revolve-offset-overlap`: der Teilwinkel überdeckt das Profil mit sich selbst).
- Regeln: `|axis_dir · frame.z| ≤ 1e-6` und Abstand der Achse zur Ebene `d > tol.linear`, sonst `RevolveOffsetPlacement`. Jeder Punkt hat in der Ebene den Abstand `x > tol.linear` von der Fußlinie (alle auf derselben Seite), sonst `RevolveOffsetSide`. Polarwinkel eines Punkts um die Achse: `φ0(x) = atan2(d, x)`; bei Teilwinkel muss `sweep + (max φ0 − min φ0) < 2π − tol.angular` gelten, sonst `RevolveOffsetOverlap`. `sweep` außerhalb (0, 2π] oder nicht endlich: `RevolveAngle`.
- Aufbau Teilwinkel: Stirnflächen „Anfang“ (das Profil) und „Ende“ (das gedrehte Profil), je Linie parallel zur Achse ein Zylinderstück (Radius `√(x² + d²)`), je Linie senkrecht zur Achse ein ebenes Stück in der Ebene senkrecht zur Achse (zwei Linien, zwei Kreisbögen), Rollen „Fläche n“ wie `revolve_sweep`; Löcher mit denselben Regeln. Volle Drehung (`sweep ≥ 2π − tol.angular`): jede Linie in die (r, z)-Halbebene abbilden (`r = √(x² + d²)`, z = Lage entlang der Achse; Linien bleiben Linien) und `revolve_sweep(&rz, &axis_frame, 0.0, TAU, tol)` aufrufen. Am Ende `validate`.

- [ ] **Step 1: Failing tests** (Profil Rechteck x 10..20, y 0..10 in `Frame::WORLD`, Achse durch (0, 0, 10) Richtung −Y; Volumen über `mass_properties` wie in `tests/revolve_sweep.rs`)

```rust
#[test] fn measured_case_quarter_turn() { /* sweep π/2: V 750π = 2356,19 (rel. 1e-3), Hülle x 10,000..22,361, z 0,000..30,000, 6 Flächen, wasserdicht */ }
#[test] fn full_turn_maps_to_a_meridian_revolve() { /* sweep 2π: V 3000π = 9424,78, Hülle x −22,361..22,361, z −12,361..32,361 */ }
#[test] fn profile_with_hole_quarter_turn() { /* Rechteck x 10..30, y 0..10 mit Loch x 15..25, y 2..8: V = (π/2)·∫x dA (x = Abstand von der Fußlinie) = (π/2)·(4000 − 1200) = 1400π = 4398,23 */ }
#[test] fn arcs_and_slanted_lines_are_refused() { /* Kreis r 5 um (15, 5); Dreieck: RevolveOffsetShape */ }
#[test] fn profile_over_the_foot_line_is_refused() { /* Rechteck x −5..5: RevolveOffsetSide; Rechteck x 0..10 (berührt): RevolveOffsetSide */ }
#[test] fn self_overlapping_sweep_is_refused() { /* sweep 2π − 0,01 bei Profil x 10..20: RevolveOffsetOverlap */ }
#[test] fn axis_in_or_through_the_plane_is_refused() { /* Achse durch (0,0,0) Richtung Y; Achse Richtung Z: RevolveOffsetPlacement */ }
#[test] fn invalid_sweeps_are_refused() { /* 0.0, −1.0, NaN, TAU + 0.1: RevolveAngle */ }
```

- [ ] **Step 2:** `python tools/bundle-tests.py`, `cargo nextest run -p planora-kernel -E 'test(/^revolve_offset::/)'`. Erwartet: FAIL (Funktion fehlt).
- [ ] **Step 3:** `revolve_offset.rs` implementieren; Hilfen aus `revolve.rs`/`revolve_sweep.rs` (`add_planar_face`, `cap_plane`-Muster, `FaceTag`) wiederverwenden. Prüfungen vor jedem Aufbau.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-kernel -E 'test(/revolve/)'` (alte Drehungen unverändert).
- [ ] **Step 5: Commit** `TP 5c Task 2: Kernel dreht um eine Achse parallel zur Profilebene`

---

### Task 3: Drehen mit Projektionsachse aus (Spec §5.2 im Feature)

**Files:**
- Modify: `crates/planora-feature/src/revolve_build.rs` (`plane_axis`, `profile_and_axis`, `tools`, `axis_geometry`), `de.ftl`/`en.ftl` (Schlüssel `revolve-axis-not-in-plane` entfällt, neu `revolve-axis-tilted`, `revolve-offset-to-object`)
- Test: `crates/planora-feature/tests/revolve_extent.rs`

**Interfaces:**
- Consumes: `revolve_offset_axis` (Task 2), `turn_normal` (Task 1).
- Produces (privat): `enum PlacedAxis { InPlane(DVec2, DVec2), Offset { point: DVec3, dir: DVec3 } }`; `plane_axis(..) -> Result<PlacedAxis, FeatureError>`.
- Regeln bei `project_axis == false`: Achse in der Ebene → `InPlane` wie heute. Achse parallel zur Ebene (`|dir · frame.z| ≤ AXIS_DIR_EPS`) mit Abstand > `tol.linear` → `Offset`. Sonst (schräg zur Ebene): durchstößt die Achse ein Profil → `KernelError::RevolveBothSides` (dieselbe Meldung wie beim Kreuzen der Achse), sonst `revolve-axis-tilted`.
- `Offset` mit „Auf Objekt“ auf einer Seite → `revolve-offset-to-object` (Vermerk in Task 11). Drehsinn: wie Task 1 mit `r0` = Lot von der Achse zum ersten Profilpunkt; `dir` wird so gedreht, dass `ROTATION_SIGN * (dir × r0) · turn_normal > 0`, nur bei Teilwinkel. `axis_geometry` liefert bei `Offset` `origin = point`, `axis_dir` orientiert, `zero_dir = r0`, `radius` = größter Abstand eines Profilpunkts von der Achse.

- [ ] **Step 1: Failing tests** (Achse: Linie (0,0)→(0,10) einer Skizze auf einer Versatzebene XY +10 mm; Profil wie `base()`)

```rust
#[test] fn fusion_offset_axis_without_projection_turns_about_the_space_axis() { /* project_axis false, 90°: V 2356,19, x 10,000..22,361, z 0,000..30,000 */ }
#[test] fn fusion_offset_axis_with_projection_stays_as_today() { /* project_axis true, 90°: x 0..20, z 0..20 */ }
#[test] fn offset_axis_full_turn() { /* Vollständig: V 9424,78 */ }
#[test] fn tilted_axis_is_refused_by_name() { /* Achse = Ursprungsachse Z (steht schräg, hier senkrecht, zur Profilebene und trifft das Profil x 10..20 nicht): `revolve-axis-tilted` */ }
#[test] fn space_axis_through_the_profile_reports_both_sides() { /* Achse = Zylinderfläche eines Zylinders r 2 mit Mitte (15, 5), Achse ‖ Z (durchstößt das Profil): Text von `kernel-revolve-both-sides` */ }
#[test] fn offset_axis_to_object_is_refused_by_name() { /* Auf Objekt Ebene: `revolve-offset-to-object` */ }
#[test] fn offset_axis_with_arc_profile_is_refused_by_name() { /* Kreisprofil: Text von `kernel-revolve-offset-shape` */ }
```

- [ ] **Step 2:** FAIL (`cargo nextest run -p planora-feature -E 'test(/^revolve_extent::/)'`); heute kommt `revolve-axis-not-in-plane`.
- [ ] **Step 3:** Implementieren; `revolve-axis-not-in-plane` aus Code und beiden .ftl entfernen (der Test auf unbenutzte Schlüssel muss grün bleiben). Bestehende Tests, die `revolve-axis-not-in-plane` erwarten, auf den neuen Fall umstellen.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-feature -E 'test(/revolve/)'` und `cargo nextest run -p planora-app -E 'test(/revolve/)'` (Fenstertests der Projektion).
- [ ] **Step 5: Commit** `TP 5c Task 3: Projektionsachse aus dreht um die Raumachse`

---

### Task 4: Extrudieren-Reste im Modell (Spec §6: M3, M4, Bezug nach dem Laden, Namen)

**Files:**
- Modify: `crates/planora-feature/src/extrude_options.rs` und `revolve_options.rs` (`dependencies`), ggf. `snapshot.rs`/`convert.rs`-Ladeweg (nur falls Step 2 rot), `de.ftl`/`en.ftl` (Namen)
- Test: `crates/planora-feature/tests/extrude_model.rs`, `revolve_model.rs`, `extrude_ops.rs`, `crates/planora-project/tests/format_35_revolve.rs`, `crates/planora-app/tests/extrude_dialog.rs` (oder die vorhandene Fenster-Testdatei der Operation)

**Interfaces:**
- `ExtrudeOptions::dependencies` und `RevolveOptions::dependencies`: `Participants::Fixed(list)` zählt nur bei `op != BodyOp::NewBody`. Kein Normalisieren beim Lesen/Schreiben (gespeicherte Listen bei Neuer Körper bleiben in der Datei, bytegleich); geleert wird nur beim Übernehmen im Fenster (`OpChoice::participants` liefert bei `NewBody` schon `Participants::default()`, der Test sichert das).
- Bezug auf eine Extrusion, die beim Merken „Neuer Körper“ war: Erst der Test. Ist er grün (Schutz durch `pin_body_keys_before_edit` und `remember_body_keys` nach dem Laden), nur den Vermerk umschreiben. Ist er rot: beim Laden für jeden Körperbezug auf eine Extrusion/Drehung **ohne** Operation ohne gespeicherten Eintrag `(r, natural_key(r))` in `body_keys` setzen; `stored_body_keys` filtert solche Einträge weiter heraus (kein neues Format, Dateien bytegleich).
- Namen: de `action-extrude-sketch = Extrudieren`, `action-revolve-sketch = Drehen`, `menu-create-extrude = Extrudieren …`, `menu-create-revolve = Drehen …`, `create-revolve-title = Drehen`; en `Extrude`, `Revolve`, `Extrude …`, `Revolve …`, `Revolve`. Alle übrigen Werte mit „Skizze extrudieren“/„Skizze drehen“ bzw. „Extrude sketch“/„Revolve sketch“ als Befehlsname ebenso. Keymap-Kennungen bleiben.

- [ ] **Step 1: Failing tests**

```rust
// extrude_model.rs / revolve_model.rs
#[test] fn new_body_does_not_depend_on_a_stored_participant_list() { /* NewBody + Fixed([Körper von Feature B]): B nicht in dependencies(); Join + dieselbe Liste: B drin */ }
// format_35_revolve.rs
#[test] fn new_body_with_a_stored_list_is_written_unchanged() { /* lesen, schreiben: gleiche Bytes */ }
// extrude_ops.rs
#[test] fn fusion_thin_with_hole_gives_one_body_per_loop() { /* Quadrat 40×40 mit Kreis r 10 in der Mitte, Dünn 2 mm, Seite 1, Höhe 10: 2 Körper, 3040,0 und 1382,30 mm³ (44π·10) */ }
#[test] fn body_ref_to_new_body_extrusion_is_protected_after_reload_like_in_session() { /* Körper B, Extrusion E Neuer Körper, Verschieben F von (E,0); Weg 1: in der Sitzung E auf Verbinden mit Fixed[B] umstellen; Weg 2: erst Snapshot→Datei→Snapshot, dann dieselbe Änderung. Status und Körper von F in beiden Wegen gleich */ }
// planora-app (nextest)
#[test] fn switching_to_new_body_clears_the_participant_list_on_ok() { /* Extrusion mit Verbinden und fester Liste bearbeiten, Neuer Körper wählen, OK: options.participants == Participants::default(); ebenso Drehen */ }
#[test] fn commands_are_named_like_fusion() { /* tr!("action-extrude-sketch") == "Extrudieren", tr!("action-revolve-sketch") == "Drehen" (de), "Extrude"/"Revolve" (en) */ }
```

- [ ] **Step 2:** `python tools/bundle-tests.py`; `cargo nextest run -p planora-feature -p planora-project -E 'test(/extrude_model|revolve_model|extrude_ops|format_35_revolve/)'` und `cargo nextest run -p planora-app -E 'test(/clears_the_participant|named_like_fusion/)'`. Erwartet: FAIL bei der Abhängigkeit und den Namen; Dünn-Test und Fenstertest grün (dann Belegtests); Ladetest grün oder rot (bestimmt den Weg oben).
- [ ] **Step 3:** Implementieren wie oben.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-feature -p planora-project` und die Sprachtests von `planora-app` (`-E 'test(/english|ftl/)'`).
- [ ] **Step 5: Commit** `TP 5c Task 4: Extrudieren-Reste (M3, Dünn mit Loch, Bezug nach dem Laden, Namen)`

---

### Task 5: `body_creator` und Umhängen beim Einfügen (Spec §6)

**Files:**
- Modify: `crates/planora-feature/src/plugin_bodies.rs` (`body_creator`), `timeline.rs` (`rewire_consumers` plus neue Funktion), `recompute.rs` (`add_feature…` am Marker)
- Test: `crates/planora-feature/tests/plugin_bodies.rs`, `crates/planora-feature/tests/timeline.rs`

**Interfaces:**
- `Document::body_creator(&self, body: BodyRef) -> FeatureId` (Signatur bleibt): verfolgt jetzt einen `BodyRef` (nicht nur die Feature-Kennung) und folgt bei `Extrude`/`Revolve` mit Operation `owner_of(r)`: `Owner::Participant(p)` → weiter mit `p`; `Owner::Piece(_)` → das Feature selbst ist der Anleger (ein abgetrenntes Stück ist ein neuer Körper); `None` → Ende.
- `pub(crate) fn rewire_combined_consumers(&mut self, at: usize) -> Vec<FeatureId>` in `timeline.rs`: für das eben eingefügte Feature N an `at` mit `combines_bodies()` und Status `Ok`: `result.participants[i]` → `BodyRef { feature: N, index: i }`; `result.absorbed[j]` → `BodyRef { feature: N, index: joined }`, wenn `joined` gesetzt; sonst kein Umhängen (der spätere Bezug wird `BodyNotFound` bzw. „verbraucht“, nie ein anderer Körper). Liefert die geänderten Features (je neue Version).
- Einfügen am Marker: `rewire_consumers` (vor der Rechnung) bleibt für Verschieben/Verrunden/Boolesch; für Features mit `combines_bodies()` nach der ersten Neuberechnung `rewire_combined_consumers(at)`, und nur wenn sich etwas geändert hat, ein zweites `recompute()`. `edits` steigt einmal (ein Rückgängig-Schritt).

- [ ] **Step 1: Failing tests**

```rust
// plugin_bodies.rs
#[test] fn body_creator_follows_a_joining_extrusion_to_the_plugin_body() { /* Plug-in-Körper P, Extrusion Verbinden Fixed[P]: body_creator((E,0)) == P */ }
#[test] fn body_creator_of_a_split_piece_is_the_combining_feature() { /* Ausschneiden teilt P in zwei Stücke: Stück 2 → E */ }
// timeline.rs
#[test] fn insert_join_at_marker_rewires_later_move() { /* Quader A, Verschieben M von (A,0); Marker vor M; Extrusion Verbinden Fixed[A] einfügen: M zeigt auf (E,0), Status Ok, Volumen = A ∪ Werkzeug; edits +1 */ }
#[test] fn insert_join_with_auto_participants_rewires_later_move() { /* wie oben mit Participants::Auto */ }
#[test] fn insert_cut_removing_the_body_at_marker_is_a_named_error() { /* Ausschneiden entfernt A ganz: M Fehler `BodyNotFound` oder „verbraucht“, nie ein anderer Körper */ }
#[test] fn insert_new_body_extrusion_at_marker_changes_nothing_later() { /* Neuer Körper: M unverändert, keine neue Version */ }
```

- [ ] **Step 2:** FAIL (`cargo nextest run -p planora-feature -E 'test(/^(plugin_bodies|timeline)::/)'`).
- [ ] **Step 3:** Implementieren.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-feature` ganz.
- [ ] **Step 5: Commit** `TP 5c Task 5: Anleger und Umhängen folgen Extrusionen mit Operation`

---

### Task 6: Modell der Konstruktionsachse (Spec §4.1, §4.3)

**Files:**
- Create: `crates/planora-feature/src/axes.rs`
- Modify: `model.rs` (`FeatureKind::Axis`, `label`, `dependencies`, Listen der Nicht-Körper-Features), `compute.rs` (Zahlenprüfung, Berechnung, `Computed.axis`), `FeatureResult.axis`, `planes.rs` (`AxisRef::Construction`, `resolve_axis`, `resolve_point` → `pub(crate)`), `revolve_options.rs` und `spun_profile.rs` (Abhängigkeiten), `pull_direction.rs` (`DirectionRef::ConstructionAxis`), `face_refs.rs`, `recompute.rs` (`reads_bodies`), `timeline.rs`, `visibility.rs`, `ops.rs`, `formulas.rs`, `lib.rs`, `de.ftl`/`en.ftl`
- Test: `crates/planora-feature/tests/axes.rs`

**Interfaces:**
- Produces (`axes.rs`, aus `lib.rs` re-exportiert):
  - `pub enum AxisEdgeRef { Body(EdgeRef), Sketch { sketch: FeatureId, curve: CurveId } }`
  - `pub enum AxisDef { Revolved(FaceRef), PerpAtPoint { face: FaceRef, at: DVec3 }, TwoPlanes(PlaneBase, PlaneBase), TwoPoints(PointRef, PointRef), Edge(AxisEdgeRef), PerpToFace { plane: PlaneBase, point: PointRef } }` (Reihenfolge = Tabelle der Spec; `at` in Weltkoordinaten, mm).
  - `pub struct AxisFeature { pub def: AxisDef }` mit `pub fn dependencies(&self) -> Vec<FeatureId>` (harte Bezüge wie `PlaneFeature`) und `pub(crate) fn reads_bodies(&self) -> bool` (Fläche, Körperkante, Kantenende: `true`).
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct AxisLine { pub point: DVec3, pub dir: DVec3, pub span: Option<(f64, f64)> }` – `dir` Einheitsvektor, `span` = Bereich der Quelle entlang `dir` ab `point` (mm), `None` bei unbegrenzter Quelle.
  - `pub fn compute_axis(doc: &Document, af: &AxisFeature, solids: &[&Solid], tol: &Tolerance) -> Result<AxisLine, FeatureError>` (rein, auch für die Vorschau des Fensters).
  - `pub fn display_segment(line: &AxisLine, half: f64) -> (DVec3, DVec3)`: mit `span (lo, hi)` je Ende um `max(0.1·(hi − lo), AXIS_MIN_OVERHANG_MM)` verlängert, `const AXIS_MIN_OVERHANG_MM: f64 = 2.0`; ohne `span` `point ± dir·half` (`half` liefert die App aus `plane_rect::plane_half_for_bounds`).
  - `impl Document { pub fn axis_line(&self, id: FeatureId) -> Option<AxisLine> }` (nur Status `Ok`, wie `plane_frame`).
- Regeln je Art (Fehlerschlüssel neu, eigener Wortlaut):
  - `Revolved`: Zylinder, Kegel, Torus → `frame.origin`, `frame.z`; `span` aus den Ecken und 16 Proben je Kante der Fläche, auf die Achse projiziert. Andere Fläche (auch Kugel) → `feature-axis-face-kind`.
  - `PerpAtPoint`: `(u, v) = surface.project(at)`, Punkt `surface.point(u, v)`, Richtung `surface.normal(u, v)` nach außen (Flächensinn wie `plane_of_face`). Liegt der Punkt nach `face_geom` + `point_in_face_at` außerhalb der Fläche oder liefert eine Freiformfläche keinen nächsten Punkt → `feature-axis-point-off-face`. `span = None`.
  - `TwoPlanes`: `d = n1 × n2`; `|d| < tol.angular` → `feature-axis-parallel-planes`; Punkt = Punkt der Schnittgeraden, der dem Ursprung am nächsten liegt; `span = None`.
  - `TwoPoints`: Abstand ≤ `tol.linear` → `feature-axis-same-point`; Punkt 1, Richtung 1 → 2, `span (0, Abstand)`.
  - `Edge`: Gerade (Körperkante Anfang → Ende, Skizzenlinie a → b) mit `span (0, Länge)`; Kreis oder Kreisbogen (Körperkante, Skizzenkreis, Skizzenbogen) → Mitte, Normale der Kreisebene, `span = None`. Sonst `feature-axis-edge-kind`.
  - `PerpToFace`: Ebene über `resolve_plane_base` (Fehler wie dort, z. B. `feature-plane-face-not-flat`), Punkt über `resolve_point`, Achse durch den Fußpunkt in Richtung `frame.z`; `span = None`.
- `AxisRef::Construction(FeatureId)`: `resolve_axis` → `(line.point, line.dir, reference)` mit `reference` = Z ohne Anteil längs der Achse (normiert), bei `|dir·Z| > 1 − 1e-6` stattdessen die Normale von XZ ohne Anteil längs der Achse; Achse nicht berechnet → `feature-axis-not-axis` mit Namen. In `dependencies` aller Nutzer (Ebene unter Winkel, `RevolveOptions`, `SpunProfile`) steht die Achs-Kennung.
- `DirectionRef::ConstructionAxis(FeatureId)` → `line.dir`, sonst `pull-direction-bad`.
- `feature-label-axis = Achse` / `Axis`. Name im Baum: `Achse 1`, `Achse 2` … nach dem Namensmuster der App (`next_name`: „{Bezeichnung} {Nummer}“, wie „Ebene 1“).

- [ ] **Step 1: Failing tests** (`axes.rs`)

```rust
#[test] fn through_cylinder_gives_its_axis_and_span() { /* Zylinder r 5, h 20 im Ursprung: Punkt auf der z-Achse, dir ±Z, span Länge 20 */ }
#[test] fn through_sphere_is_refused() { /* `feature-axis-face-kind` */ }
#[test] fn perpendicular_at_point_follows_the_face() { /* Quader 0..20, Deckfläche, at (5,5,20): Punkt (5,5,20), dir +Z; Höhe auf 30: Punkt (5,5,30) */ }
#[test] fn perpendicular_at_point_off_the_face_is_an_error() { /* Quader danach 0..4: `feature-axis-point-off-face` */ }
#[test] fn two_planes_meet_in_a_line() { /* XY und YZ: dir = Z × X = +Y, Punkt Ursprung, span None */ }
#[test] fn parallel_planes_are_refused() { /* XY und Versatz XY +10: `feature-axis-parallel-planes` */ }
#[test] fn two_points_give_direction_and_span() { /* Ursprung, Skizzenpunkt (10,0): dir +X, span (0,10); zweimal derselbe Punkt: `feature-axis-same-point` */ }
#[test] fn edge_line_and_circle() { /* Quaderkante: dir Anfang→Ende, span (0,20); obere Kreiskante des Zylinders: Punkt (0,0,20), dir ±Z; Skizzenbogen: Mitte; Ellipse/Spline: `feature-axis-edge-kind` */ }
#[test] fn perpendicular_to_face_at_point_projects_the_point() { /* XY und Eckpunkt (3,4,7): Punkt (3,4,0), dir +Z; gewölbte Fläche als Ebene: `feature-plane-face-not-flat` */ }
#[test] fn dependencies_are_hard_like_planes() { /* je Art die erwarteten FeatureIds */ }
#[test] fn lost_reference_is_an_error_not_a_replacement() { /* Skizzenpunkt von TwoPoints gelöscht: Fehler `feature-plane-point-missing` am Achsschritt, axis_line None */ }
#[test] fn display_segment_overhangs_the_source() { /* span (0,10): −2..12; span (0,100): −10..110; None mit half 50: point ± 50 */ }
#[test] fn plane_at_angle_about_a_construction_axis() { /* Achse Ursprung→(0,10,0), Ebene unter Winkel 90°: Normale wie bei StdAxis::Y mit 90° */ }
#[test] fn pull_direction_from_a_construction_axis() { /* Achse Ursprung→(10,0,0): resolve_direction == +X */ }
```

- [ ] **Step 2:** `python tools/bundle-tests.py`; FAIL (`cargo nextest run -p planora-feature -E 'test(/^axes::/)'`).
- [ ] **Step 3:** Implementieren. Alle `match` auf `FeatureKind`, `AxisRef`, `DirectionRef` ergänzt der Compiler; die Achse gehört überall zu den Nicht-Körper-Features wie `Plane` (Zeitleiste, Sichtbarkeit, `ops.rs`).
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-feature` ganz.
- [ ] **Step 5: Commit** `TP 5c Task 6: Konstruktionsachse im Modell`

---

### Task 7: Dateiformat 36 (Spec §4.4)

**Files:**
- Modify: `crates/planora-project/src/format.rs`, `convert.rs`
- Test: `crates/planora-project/tests/format_36_axes.rs`

**Interfaces:**
- `FORMAT_VERSION = 36`; `fn needs_format_36(s: &Snapshot) -> bool` = irgendein `FeatureKind::Axis`; steht in `format_with` vor der Regel für 35.
- `KindDto::Konstruktionsachse(Box<AxisFeatureDto>)`; `AxisFeatureDto` (`#[serde(tag = "art", rename_all = "snake_case")]`): `Rotationsflaeche { flaeche: FaceRefDto }`, `SenkrechtAnPunkt { flaeche: FaceRefDto, punkt: [f64; 3] }`, `ZweiEbenen { a: PlaneDto, b: PlaneDto }`, `ZweiPunkte { punkte: [PunktDto; 2] }`, `Kante { kante: AchsKanteDto }`, `SenkrechtZurFlaeche { ebene: PlaneDto, punkt: PunktDto }`; `AchsKanteDto` (`tag = "typ"`): `Koerper { kante: EdgeRefDto }`, `Skizze { skizze: u64, kurve: usize }`.
- `AchseDto::Konstruktionsachse { achse: u64 }`, `RichtungDto::Konstruktionsachse(u64)` (Zugrichtung).
- Lesen: Konstruktionsachse oder einer der beiden Bezüge in einer Datei mit Format < 36 → Ablehnung wie bei den Optionen in Format 35; nicht endliche Zahlen in `punkt` → Ablehnung.

- [ ] **Step 1: Failing tests**

```rust
#[test] fn document_without_axis_keeps_its_format() { /* Drehen, Ebenen, Extrusion: Format ≤ 35, Bytes wie vorher */ }
#[test] fn axis_needs_format_36() { }
#[test] fn format_36_roundtrip_keeps_every_axis_kind() { /* alle sechs Arten, beide Kantenarten */ }
#[test] fn construction_axis_references_roundtrip() { /* Drehen-Optionen, Ebene unter Winkel, Rotationsprofil, Zugrichtung einer Entformungsanalyse */ }
#[test] fn old_documents_stay_byte_identical() { /* alle Dateien unter tests/fixtures* lesen und schreiben: gleiche Bytes */ }
#[test] fn an_old_file_with_an_axis_is_refused() { /* Format 35 mit `konstruktionsachse`: Fehler */ }
#[test] fn invalid_numbers_in_an_axis_are_refused() { /* NaN, unendlich in `punkt` */ }
```

- [ ] **Step 2:** FAIL (`python tools/bundle-tests.py`; `cargo nextest run -p planora-project -E 'test(/^format_36_axes::/)'`).
- [ ] **Step 3:** Implementieren (beide Richtungen, `axis_to`/`axis_from` neben `plane_to`/`plane_from`).
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-project` ganz (Golden-Tests der Formate 16–35 unverändert grün).
- [ ] **Step 5: Commit** `TP 5c Task 7: Dateiformat 36 für Konstruktionsachsen`

---

### Task 8: Achse in App-Zustand, Baum und Ansicht (Spec §4.2 ohne Fenster)

**Files:**
- Modify: `crates/planora-render/src/scene.rs` (`Pick::Axis`), `pick.rs` (`pick_axis`), `crates/planora-app/src/state.rs`, `browser.rs`, `sketch_view.rs`, `viewport.rs`, `lib.rs` (`ViewportCallback::strokes`), `theme.rs`, `undo_labels.rs`, `history_bar/model.rs`, `properties.rs`, `de.ftl`/`en.ftl`
- Test: `crates/planora-render/tests/pick.rs` (oder die vorhandene Testdatei von `pick_plane`), `crates/planora-app/tests/axis_state.rs`

**Interfaces:**
- `Pick::Axis(FeatureId)` (wie `Pick::Plane`, als Overlay der App gezeichnet).
- `pub fn pick_axis(ray: &Ray, a: DVec3, b: DVec3, radius: f64) -> Option<f64>` in `planora-render/src/pick.rs`: kleinster Abstand zwischen Strahl (t ≥ 0) und Strecke `a`–`b` ≤ `radius` → `Some(t)`.
- `AppState`: `pub fn add_axis(&mut self, def: AxisDef) -> Result<FeatureId, String>` (ein Schritt, Name `next_name(tr!("feature-label-axis"))`, Fehlerstatus bleibt stehen wie bei Ebenen), `pub fn update_axis(&mut self, id: FeatureId, def: AxisDef) -> Result<(), String>`, `pub fn axis_segments(&self) -> Vec<(FeatureId, DVec3, DVec3, bool)>` (sichtbare, berechnete Achsen über `display_segment`, `bool` = hervorgehoben: gewählt oder unter dem Zeiger).
- Auswahl in der Ansicht: dort, wo `pick_plane` die Ebenen prüft (`state.rs`), auch die Achsen mit `radius` = Weltmaß von `AXIS_PICK_PX = 6.0` Bildpunkten in der Tiefe der Achse; ausgeblendete Achsen sind nicht wählbar. `PickFilter` bekommt `axes: bool` (in `BASES` aus, in der normalen Auswahl an).
- Ansicht: `sketch_view::axis_strokes(state, view, out)` neben `plane_strokes`, Strichbreite `AXIS_WIDTH = 2.0` / `AXIS_WIDTH_ACTIVE = 3.0`, Farben `theme.rs` `axis_line` und `axis_line_active` (aus der vorhandenen Palette, keine Literale im Zeichencode), mit Tiefenprüfung wie die Ebenen.
- Baum: Achsen im Ordner „Konstruktion“ (wie Ebenen, in Verlaufsreihenfolge), Auge, Umbenennen, Löschen (harte Bezüge wie bei Ebenen), Symbol in Baum und Verlaufsleiste. Rückgängig-Texte `undo-axis-edit` und je Befehl `undo-axis-<befehl>` (Werte in Task 9).

- [ ] **Step 1: Failing tests**

```rust
// planora-render
#[test] fn pick_axis_hits_within_radius_only() { /* Strahl von (0,0,10) nach −Z, Strecke (−5,0,0)–(5,0,0): radius 0.5 trifft bei t 10; Strecke um y 1 versetzt: None; Strecke hinter dem Strahlanfang: None */ }
// planora-app axis_state.rs
#[test] fn add_axis_is_one_step_named_axis_n() { /* zwei Achsen: Namen „Achse 1“, „Achse 2“ (de), ein Rückgängig entfernt genau die zweite */ }
#[test] fn axis_shows_in_the_construction_folder_and_hides_with_the_eye() { }
#[test] fn hidden_axis_is_neither_drawn_nor_picked() { }
#[test] fn deleting_an_axis_used_by_a_plane_follows_the_plane_rules() { /* wie das Löschen einer Ebene mit Nutzer */ }
#[test] fn axis_segment_uses_the_display_rule() { /* TwoPoints (0,0,0)→(10,0,0): Strecke −2..12 auf x */ }
```

- [ ] **Step 2:** FAIL (`cargo nextest run -p planora-render -p planora-app -E 'test(/pick_axis|^axis_state::/)'`).
- [ ] **Step 3:** Implementieren; neue `Pick`-Variante ergänzt der Compiler in allen `match` (Achse ist dort, wo sie nichts bedeutet, wie `Pick::Plane` „nichts Wählbares“).
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-app -E 'test(/plane|visibility|browser/)'`.
- [ ] **Step 5: Commit** `TP 5c Task 8: Achsen in Zustand, Baum und Ansicht`

---

### Task 9: Fenster und Befehle der Achse (Spec §4.2)

**Files:**
- Create: `crates/planora-app/src/axis_dialog.rs`
- Modify: `app.rs` (`construct_menu`), `commands.rs`, `feature_dialog.rs` (Doppelklick/„Bearbeiten“), `keymap/defaults.rs`, `icons.rs` (`IconSource::Axis`), `detach/place.rs` (`DIALOG_KEYS`), `state.rs` (`PlanePick.hit`), `viewport.rs` (Treffpunkt beim Flächenklick), `de.ftl`/`en.ftl`
- Test: `crates/planora-app/tests/axis_dialog.rs`

**Interfaces:**
- Consumes: `AppState::add_axis`, `update_axis` (Task 8), `compute_axis`, `display_segment` (Task 6).
- `pub enum AxisCommand { Revolved, PerpAtPoint, TwoPlanes, TwoPoints, Edge, PerpToFace }` mit `ALL` (Reihenfolge wie die Tabelle der Spec), `label()`, `dock_key()`, `action()`, `for_action(Action)`, `of(&AxisDef)`, `command_name()` (feste englische Namen fürs Protokoll), `slots()`.
- Dock-Schlüssel: `axis_revolved`, `axis_perp_at_point`, `axis_two_planes`, `axis_two_points`, `axis_edge`, `axis_perp_to_face`.
- Aktionen (ohne Vorgabetaste, Bereich `Model`): `AxisRevolved` `"konstruieren.achse_rotationsflaeche"`, `AxisPerpAtPoint` `"konstruieren.achse_senkrecht_an_punkt"`, `AxisTwoPlanes` `"konstruieren.achse_zwei_ebenen"`, `AxisTwoPoints` `"konstruieren.achse_zwei_punkte"`, `AxisEdge` `"konstruieren.achse_kante"`, `AxisPerpToFace` `"konstruieren.achse_senkrecht_zur_flaeche"`.
- Texte (de / en, englisch vor dem Festschreiben gegen die Fusion-Hilfe prüfen): `axis-cmd-revolved` „Achse durch Zylinder/Kegel/Torus“ / „Axis Through Cylinder/Cone/Torus“; `axis-cmd-perp-at-point` „Achse senkrecht an Punkt“ / „Axis Perpendicular at Point“; `axis-cmd-two-planes` „Achse durch zwei Ebenen“ / „Axis Through Two Planes“; `axis-cmd-two-points` „Achse durch zwei Punkte“ / „Axis Through Two Points“; `axis-cmd-edge` „Achse durch Kante“ / „Axis Through Edge“; `axis-cmd-perp-to-face` „Achse senkrecht zur Fläche an Punkt“ / „Axis Perpendicular to Face at Point“; dazu `action-axis-…` (gleiche Werte), `undo-axis-…` („… anlegen“), `undo-axis-edit`, Feld- und Hinweistexte `axis-slot-…`, `axis-pick-…`.
- Menü „Konstruieren“: nach den Ebenen ein Trennstrich, dann die sechs Befehle als eigene Einträge (gleiches Muster wie die Ebenen, wie Fusion; kein Untermenü).
- `pub struct AxisDialog` mit `new(AxisCommand)`, `edit(&AppState, FeatureId) -> Option<AxisDialog>`, `take_click(&mut self, &AppState, PlaneClick) -> bool`, `definition(&self, &AppState) -> Result<AxisDef, Msg>`, `preview(&self, &AppState) -> Result<AxisLine, Msg>`, `ok(&mut self, &mut AppState) -> Result<FeatureId, String>`, `show(&mut self, &egui::Context, &mut AppState) -> bool`. Felder je Befehl: Revolved [Rotationsfläche]; PerpAtPoint [Fläche mit Punkt]; TwoPlanes [Ebene, Ebene]; TwoPoints [Punkt, Punkt]; Edge [Kante]; PerpToFace [Ebene, Punkt]. Ebenen- und Punktfelder nutzen `SlotKind::Base`/`Point` aus `plane_dialog.rs` (auch Grundebenen im Baum).
- Treffpunkt: `PlanePick` bekommt `pub hit: Option<DVec3>` – beim Klick auf eine Fläche der Weltpunkt aus Strahl und `pick_face`-Abstand; „Senkrecht an Punkt“ speichert ihn als `at`.
- Vorschau: solange das Fenster offen ist, die Achse aus `preview` in der Hervorhebungsfarbe. Bearbeiten öffnet dasselbe Fenster mit den Werten; OK ändert die Definition über `update_axis` (ein Rückgängig-Schritt).

- [ ] **Step 1: Failing tests** (`axis_dialog.rs`)

```rust
#[test] fn every_axis_command_creates_one_step() { /* je Befehl Felder per take_click füllen, OK: genau ein neues Feature, ein Rückgängig entfernt es */ }
#[test] fn escape_leaves_nothing() { /* Felder gefüllt, Abbrechen: Feature-Zahl und Rückgängig-Liste unverändert, keine Vorschau */ }
#[test] fn wrong_pick_names_what_is_needed() { /* Kugel bei Revolved, Ellipsenkante bei Edge: Meldung, Feld bleibt leer */ }
#[test] fn perpendicular_at_point_stores_the_clicked_point() { /* Klick auf Deckfläche mit hit (5,5,20): AxisDef::PerpAtPoint { at: (5,5,20), .. } */ }
#[test] fn edit_opens_the_same_dialog_and_keeps_the_id() { }
#[test] fn axis_commands_have_no_default_key_and_are_in_the_settings() { }
#[test] fn axis_dialogs_dock_with_known_keys() { /* jeder dock_key in DIALOG_KEYS */ }
#[test] fn construct_menu_lists_planes_then_axes() { }
```

- [ ] **Step 2:** FAIL (`python tools/bundle-tests.py`; `cargo nextest run -p planora-app -E 'test(/^axis_dialog::|dialog_dock_keys|detach/)'`).
- [ ] **Step 3:** Implementieren nach dem Muster von `plane_dialog.rs` (Fehleranzeige, Formelfelder entfallen: die Achse hat keine Zahl).
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-app -E 'test(/plane_dialog|keymap|settings|menu/)'`.
- [ ] **Step 5: Commit** `TP 5c Task 9: Fenster und Befehle der Konstruktionsachse`

---

### Task 10: Konstruktionsachse als Achse wählen (Spec §4.3)

**Files:**
- Modify: `crates/planora-app/src/revolve_dialog.rs` (`axis_of_click`, `axis_text`), `plane_dialog.rs` (`SlotKind::Axis`: Filter und `convert_raw`, `describe`, `is_later`), `spun_profile_dialog.rs`, `pull_dialog.rs`, `pull_pick.rs`, `state.rs` (Einbeziehen: `SpunAxis::Ref(AxisRef::Construction(_))` → `None`, Projektion in die Skizze ist Nicht-Ziel), `browser.rs` (Klick auf eine Achse im Baum füllt das aktive Achsfeld), `de.ftl`/`en.ftl`
- Test: `crates/planora-feature/tests/revolve_extent.rs`, `crates/planora-app/tests/axis_use.rs`

**Interfaces:**
- Consumes: `AxisRef::Construction`, `DirectionRef::ConstructionAxis`, `Document::axis_line` (Task 6), `Pick::Axis` (Task 8).
- Klick `PlaneClick::View(Pick::Axis(id))`: Drehen → `AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Construction(id)))`; Ebene unter Winkel und Rotationsprofil → `SlotValue::Axis(AxisRef::Construction(id))`; Zugrichtung → `DirectionRef::ConstructionAxis(id)`. Eine Achse, die nach dem bearbeiteten Schritt entsteht, wird wie heute bei Ebenen abgelehnt (`plane-later-geometry`). Anzeige im Feld: Name der Achse.

- [ ] **Step 1: Failing tests**

```rust
// planora-feature revolve_extent.rs
#[test] fn revolve_about_a_construction_axis_matches_the_y_axis() { /* Achse TwoPoints Ursprung→(0,10,0), Profil wie base(), 90°: V 2356,19, z 0..20 */ }
#[test] fn revolve_about_a_failed_axis_reports_the_axis() { /* Bezug der Achse verloren: Drehen meldet `revolve-axis-lost` mit Namen, kein Körper */ }
#[test] fn revolve_depends_on_its_construction_axis() { }
// planora-app axis_use.rs
#[test] fn revolve_dialog_takes_a_construction_axis() { }
#[test] fn plane_at_angle_takes_a_construction_axis() { }
#[test] fn spun_profile_takes_a_construction_axis() { }
#[test] fn pull_direction_takes_a_construction_axis() { }
#[test] fn later_axis_is_refused_when_editing() { }
#[test] fn tree_click_on_an_axis_fills_the_active_axis_field() { }
```

- [ ] **Step 2:** FAIL (`python tools/bundle-tests.py`; `cargo nextest run -p planora-feature -p planora-app -E 'test(/construction_axis|failed_axis|^axis_use::/)'`).
- [ ] **Step 3:** Implementieren.
- [ ] **Step 4:** Tests grün, dazu `cargo nextest run -p planora-app -E 'test(/revolve|plane|spun|pull/)'`.
- [ ] **Step 5: Commit** `TP 5c Task 10: Konstruktionsachse als Dreh-, Ebenen- und Zugachse`

---

### Task 11: Doku, Vermerke, CHANGELOG und Volltest

**Files:**
- Modify: `docs/funktionen.md` (Abschnitte Drehen, Extrudieren, Konstruktionsebenen → „Konstruktionsebenen und -achsen“; Laiensprache; Ubuntu bleibt in den Plattformlisten), `docs/superpowers/offene-punkte.md`, `CHANGELOG.md` (Abschnitt `## 0.0.2-dev.8` ergänzen), `de.ftl`/`en.ftl` (Vollständigkeit)
- Test: bestehende Sprachtests

- [ ] **Step 1:** `offene-punkte.md`, neuer Abschnitt „TP 5c – Restpunkte und Konstruktionsachsen“ und Umschreiben der Einträge in „TP 5a“ und „TP 5b“:
  - TP 5a: M3 erledigt (Abhängigkeit, Leeren beim Übernehmen); M4 „gegen Fusion bestätigt“ (2 Körper, 3,0400 und 1,3823 cm³); `body_creator` und `rewire_consumers` erledigt (Pieces → das Feature, nicht eindeutig → `BodyNotFound`); Bezug auf Neuer-Körper-Extrusion: Ergebnis aus Task 4; „Menüeintrag heißt weiter Skizze extrudieren“ erledigt.
  - TP 5b: „Konstruktionsachsen fehlen“ erledigt; Projektionsachse aus: Drehung um die Raumachse, nur Profile aus Linien parallel/senkrecht zur Achse, Profil ganz auf einer Seite der Fußlinie, keine schräge Achse, kein „Auf Objekt“ (offen, Ziel TP 6 oder Kernel-TP); Eckpunkt in der Halbebene „gegen Fusion bestätigt“ (180° = 4,7124 cm³, 45° = 1,1781 cm³); Kamera beim Menüweg „gegen Fusion bestätigt, bleibt stehen“; Drehrichtung: Regel „zuerst zur Skizzennormalen“, Linienrichtung egal.
  - TP 5c neu: Drehsinn folgt der Fusion-Skizzennormale (`fusion_normal`, gegen Fusion gemessen 2026-12-16, alle Ebenenarten); unsere Rahmen weichen bei XZ und davon abgeleiteten Ebenen ab (z = −Y statt +Y) und bleiben wegen alter Dateien so; Teildrehungen in Dateien mit Format 35 (unveröffentlicht) mit abwärts gezeichneter Linie oder Profil links drehen jetzt auf die Fusion-Seite; Name „Achse 1“ mit Leerzeichen wie „Ebene 1“ in der App (Fusion schreibt „Achse1“; Entscheidung 2026-12-16); Nicht-Ziele aus Spec §2 (Konstruktionspunkte, Achse in Skizze projizieren, Kreismuster, Boolesch-Themen) mit Ziel-TP; ältere Programmstände öffnen Format 36 nicht.
  - Liste für den Handtest: alle sechs Achsarten, Achse als Drehachse, Bearbeiten und Löschen mit Bezügen, Drehsinn bei umgekehrter Linie, Projektionsachse aus, M3.
- [ ] **Step 2:** `funktionen.md` ergänzen (Konstruktionsachsen und wo sie gehen; Drehen: Drehsinn, Raumachse; Extrudieren/Drehen heißen jetzt so). `CHANGELOG.md` unter `## 0.0.2-dev.8`: Konstruktionsachsen, Drehsinn wie Fusion, Projektionsachse aus, neue Namen; Hinweise für Nutzer: ältere Programmstände öffnen Format 35/36 nicht, mehrere sich berührende Profile ergeben einen Körper, Abziehen ohne Volumen (aus den vorhandenen Vermerken). Version in `Cargo.toml` bleibt (das macht das Release).
- [ ] **Step 3:** `cargo nextest run -p planora-i18n -p planora-app -E 'test(/english|ftl/)'` grün; keine deutschen Literale, keine unbenutzten Schlüssel; `cargo deny check` grün.
- [ ] **Step 4: Commit** `TP 5c Task 11: Doku, Vermerke und CHANGELOG`
- [ ] **Step 5:** `powershell -File tools\pruefung.ps1` (Hintergrund), erwartet `GRUEN`; danach `powershell -File tools\pruefung.ps1 -Linux`, erwartet `GRUEN`; danach WSL aufräumen wie in den Global Constraints. Rot → Ursache beheben, eigener Commit.
- [ ] **Step 6:** Dennis um das Go für den Handtest fragen und abwarten (Prüfpunkte aus Step 1). Mergen erst auf „bitte mergen“. Das Release (Spec §8) ist kein Task dieses Plans.
