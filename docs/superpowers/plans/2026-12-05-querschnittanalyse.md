# Querschnittanalyse (10c) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prüfen → Querschnittanalyse …: ein Schnitt durch alle Körper wie in Fusion, flüssig beim Ziehen (Grafikkarte), mit genauen, messbaren Konturen aus dem Kernel (Hintergrund), gespeichert im Ordner „Analyse“.

**Architecture:** `planora-feature` macht die Analysen allgemein (`Analysis` mit `AnalysisKind::{CenterOfMass, Section}`, ein Zähler) und hält die Winkelregel. `planora-project` schreibt Querschnitte ab Format 29, nur bei Bedarf. `planora-render` bekommt eine zweite Schnittebene mit fester Seite, Stencil-Füllung je Körper und Schraffur. `planora-measure` setzt die Stücke von `section_by_plane` zu Kanten und Regionen zusammen; die App rechnet sie in einem Hintergrundjob (Muster `mass_cache.rs`), zeigt sie und lässt sie messen.

**Tech Stack:** Rust, egui/eframe 0.37, wgpu (Depth24PlusStencil8), WGSL; keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2026-12-05-querschnittanalyse-design.md` (verbindlich; „Annahme“-Punkte sind entschieden und gelten).

## Global Constraints

- Verhalten wie Fusion „Querschnittanalyse“ (Prüfen → Querschnittanalyse …, keine Standardtaste, in den Einstellungen belegbar); Abweichungen und Annahmen in `docs/superpowers/offene-punkte.md`, Abschnitt „Querschnittanalyse (10c)“.
- Neue Texte nur über `tr!`/`msg!`, Deutsch (`de.ftl`) und Englisch (`en.ftl`); neue Fenster mit `dock_key("section_analysis")` in `detach::DIALOG_KEYS`; Fußzeilen-Knöpfe in `ui.horizontal(|ui| ui.with_layout(right_to_left…))`; kein `Color32::from_rgb(`-Literal in `planora-app/src` (Test `no_hard_coded_colors`).
- Keine Autodesk-Namen, -Werte oder -Texte.
- Winkelachse (Teil des Dateiformats): Welt-X in die Ebene projiziert; bei weniger als 10° zur Normale Welt-Y; positiver Winkel nach der Rechte-Hand-Regel um diese Achse; Winkel −180…180; Standard XY→X, XZ→X, YZ→Y. Reihenfolge: erst Abstand entlang der Normale, dann Drehung um die Achse durch den Ursprung der verschobenen Ebene.
- Ausgeblendet wird die Normalenseite der gedrehten Ebene (nach „Umkehren“ die andere). Fläche bei Abstand 0: schneidet zunächst nur Luft; Flächen in der Schnittebene geben weder Füllung noch Kontur; die GPU-Ebene liegt um `SLICE_EPS` in die ausgeblendete Seite versetzt.
- Höchstens **ein** Querschnitt sichtbar (Einblenden blendet die anderen aus, ein Rückgängig-Schritt); Schwerpunkte unabhängig. Ebene wird am Zeitleistenmarker aufgelöst (`state.bodies` ist schon der Stand am Marker). Netzkörper werden nur ausgeblendet, nicht gefüllt. Schraffur 45°, 8 px Bildschirmabstand, dunkler als die Füllung; Füllung unbeleuchtet.
- Der Schnitt wirkt auf Körperflächen und -kanten, nicht auf Skizzen, Konstruktionsgeometrie, Ursprung, Analysesymbole; er wirkt in jedem Befehl über denselben Zeichen- und Pick-Weg (zusätzlich zu Slice: beide schneiden).
- Analysen erhöhen `edit_count`, nicht `model_edit_count`; sie ändern nie Modell, Masse, Exporte oder den Modell-Rückgängig-Verlauf.
- Format 29 nur, wenn mindestens ein Querschnitt existiert; alle anderen Dateien (auch nur mit Schwerpunkt) bleiben byteweise gleich. Ältere Programme lehnen 29 mit der üblichen Meldung ab.
- Keine Kernelarbeit im Vordergrund und kein Job, solange ein Griff gezogen wird; Konturen erscheinen erst nach dem Job und fehlen davor (keine alten Konturen an falscher Stelle). Lieber keine Kontur mit Hinweis „Genaue Kontur für N Körper nicht verfügbar“ als eine falsche.
- Feldnamen in Dateien deutsch (`kennung, name, aus, ebene, abstand, winkel, umgekehrt, farbe, schraffur`), Rust-Namen englisch.
- Volle Läufe mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; unter Windows `cargo fmt -p <crate>` je geändertem Crate (nie `--all`); `cargo clippy -p <crate> --all-targets -- -D warnings` wie in `.github/workflows/ci.yml`; kein CI vor dem Merge. UI-Tests bei 1920×1080 nach Muster `tests/center_of_mass.rs`.
- Kommentare und Commit-Texte deutsch. Commits: `git -c user.email=info@dennis-guse.de commit`, Abschluss `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Kein GUI-Handtest in den Tasks (der Handtest nach Dennis’ Go liegt außerhalb des Plans; GPU-Bild wird dort geprüft). Nach jedem Task Vault-Notiz `D:\Vault\Vault\Projekte\PlanoraCAD\2026-MM-TT Querschnitt Task N ….md` (Geändert/Warum/Offen).

## Review Focus

1. Fläche als Ebene bei Abstand 0 und Flächen in der Schnittebene: nur Luft ausgeblendet, Körper unverändert, keine Flimmerfläche, keine Randkontur als „Schnitt“ → `face_offset_zero_cuts_only_air` (Task 5), `in_plane_face_gives_no_contour` (Task 6).
2. Bezugsfläche weg, Konstruktionsebene gelöscht oder am zurückgesetzten Marker nicht vorhanden → kein Absturz, Eintrag bleibt, Warnsymbol, schneidet nicht, Bearbeiten erlaubt neue Ebene → `invalid_base_keeps_entry_and_does_not_cut` (Task 5), `invalid_section_warns_in_browser` (Task 9).
3. Netzkörper (auch offen) neben B-rep-Körpern → ausgeblendet, nie gefüllt, nicht anklickbar auf der ausgeblendeten Seite → `mesh_bodies_get_no_cap` (Task 3).
4. Job-Ergebnis trifft ein, nachdem Ebene, Modell oder Marker sich geändert haben → verworfen, nie Konturen an falscher Stelle → `stale_result_is_dropped` (Task 7).
5. Körper mit Torus/Freiform auf der Ebene (etwa Bohrung mit gerundeter Kante, bekannte Kernel-Lücke) neben rechenbaren Körpern → nur dieser Körper ohne Kontur, Füllung bleibt, Hinweis mit richtiger Anzahl → `failed_body_does_not_hide_others` (Task 7).

---

### Task 1: Datenmodell – allgemeine Analysen und Winkelregel

**Files:**
- Create: `crates/planora-feature/src/analyses.rs` (Analysen aus `materials.rs` hierher verlegt, plus Querschnitt), `crates/planora-feature/tests/section_analysis.rs`
- Modify: `crates/planora-feature/src/materials.rs` (`DocMaterials::analyses: Vec<Analysis>`, `is_default`, `check_materials`), `crates/planora-feature/src/lib.rs` (Exporte), `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`analysis-section-name = Querschnitt{ $n }` / `Section{ $n }`)
- Modify (mechanisch, damit alles übersetzt; Verhalten gleich): `crates/planora-project/src/convert.rs` (`materials_to`/`materials_from`), `crates/planora-app/src/{center_of_mass,browser,state,history,undo_labels}.rs`, Tests `planora-project/tests/format_25.rs`, `planora-app/tests/{center_of_mass,appearance_render}.rs`

**Interfaces:**
- Produces:
  ```rust
  pub struct Analysis { pub id: u32, pub name: String, pub visible: bool, pub kind: AnalysisKind }
  pub enum AnalysisKind { CenterOfMass { bodies: Vec<BodyKey> }, Section(SectionDef) }
  pub struct SectionDef { pub base: PlaneBase, pub offset_mm: f64, pub angle_deg: f64, pub flipped: bool, pub color: SectionColor, pub hatch: bool }
  pub enum SectionColor { FromBody, Custom([u8; 3]) }
  impl Analysis { pub fn center_of_mass(id: u32, name: String, bodies: Vec<BodyKey>, visible: bool) -> Analysis;
                  pub fn bodies(&self) -> &[BodyKey]; /* leer bei Section */ pub fn section(&self) -> Option<&SectionDef>; }
  impl SectionDef { pub fn new(base: PlaneBase) -> SectionDef; /* Abstand 0, Winkel 0, nicht umgekehrt, FromBody, Schraffur an */ }
  pub const SECTION_DEFAULT_GRAY: [u8; 3]; // Hellgrau, Vorgabe von „Eigene“
  /// Gedrehte, verschobene Schnittebene und Normale der ausgeblendeten Seite.
  pub fn section_plane(base: &Frame, def: &SectionDef) -> (Frame, DVec3);
  impl Document { pub fn add_section(&mut self, def: SectionDef) -> u32 /* 0 bei Grenze */; pub fn edit_section(&mut self, id: u32, def: SectionDef);
                  pub fn analysis(&self, id: u32) -> Option<&Analysis>; }
  ```
  `add_center_of_mass`, `edit_center_of_mass`, `rename_analysis`, `set_analysis_visible`, `set_all_analyses_visible`, `delete_analysis` behalten Namen und Rückgabe; ein Zähler `next_analysis`; `set_analysis_visible(id, true)` blendet bei einem Querschnitt alle anderen Querschnitte aus (ein Schritt); `set_all_analyses_visible(true)` blendet alle Schwerpunkte ein und lässt Querschnitte, wie sie sind; `false` blendet alles aus. Alle Setter erhöhen `drawing_edits` (= `edit_count`), nie `model_edit_count`. `check_materials`: Zahlen endlich, `|angle_deg| <= 180`, `|offset_mm|` endlich, Name ≤ `MAX_MATERIAL_TEXT_CHARS`, Kennungen eindeutig, Gesamtzahl ≤ `MAX_ANALYSES`, Fehlerschlüssel `feature-snap-analysis`.
- [ ] **Step 1: Tests** in `section_analysis.rs`: `add_section_names_and_counts_with_center_of_mass` (Schwerpunkt, Querschnitt, Schwerpunkt → Kennungen 1, 2, 3, Namen „Schwerpunkt1“, „Querschnitt2“, „Schwerpunkt3“; Löschen setzt den Zähler nicht zurück), `analyses_bump_edit_count_not_model_edit_count`, `showing_a_section_hides_other_sections` (Schwerpunkt bleibt sichtbar; ein `undo`-Schritt über `snapshot`-Vergleich), `set_all_visible_true_keeps_sections`, `check_rejects_nan_offset_and_angle_181` (`check_materials` Err; 180 und −180 Ok), `check_rejects_duplicate_id_across_kinds`, `limit_counts_both_kinds` (`MAX_ANALYSES` erreicht → `add_section` 0), `section_plane_xy_angle_90_rotates_about_world_x` (Normale (0,−1,0), Punkt (5,0,0) auf der Achse bleibt), `section_plane_yz_uses_world_y` (Winkel 90: Normale (0,0,−1)), `section_plane_xz_uses_world_x`, `axis_switches_below_10_degrees_to_normal` (Ebene mit Normale 5° neben X → Achse Y), `flipped_reverses_hidden_normal_only` (Frame gleich, zweite Rückgabe negiert), `offset_moves_along_base_normal_before_rotation`.
- [ ] **Step 2: Fehlschlag prüfen** – `cargo test -p planora-feature --test section_analysis`; erwartet: Übersetzungsfehler (Typen fehlen).
- [ ] **Step 3: Umsetzen** in `analyses.rs`/`materials.rs`; Zähler und Grenzprüfung wie `add_center_of_mass` heute (Rückgabe 0 bei Überlauf); `CenterOfMassAnalysis` entfällt, Aufrufer wechseln mechanisch auf `Analysis::center_of_mass(..)`/`.bodies()` (in `format_25.rs` und `center_of_mass.rs` ändert sich nur die Schreibweise, nicht die Prüfung).
- [ ] **Step 4: Alles grün** – `cargo test -p planora-feature -p planora-project -p planora-app` (Schwerpunkt-Tests unverändert grün), `cargo fmt -p planora-feature -p planora-project -p planora-app`, Clippy je Crate.
- [ ] **Step 5: Commit** – `Querschnitt T1: allgemeine Analysen, SectionDef, Winkelregel`.

---

### Task 2: Datei – Format 29 `querschnitte`

**Files:**
- Modify: `crates/planora-project/src/format.rs` (`QuerschnittDto`, `MaterialienDto::querschnitte`, `de_sections`, `MAX_FILE_ANALYSES` gemeinsam), `crates/planora-project/src/convert.rs` (`FORMAT_VERSION` = 29, Kommentar Zeilen 77–113, `format_with`, `materials_to`/`materials_from`, Gate in `decode_version` nach dem Format-28-Gate), `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`proj-feat-sections`, `proj-l-material-sections`, `proj-section-bad-angle`)
- Modify (nur die Zahl): alle Tests mit `assert_eq!(FORMAT_VERSION, 28…)` → 29 (19 Dateien in `crates/planora-project/tests`, `format_28.rs`: Test heißt `neuestes_format_ist_29`)
- Test: `crates/planora-project/tests/format_29.rs`

**Interfaces:**
- Consumes: `Analysis`, `SectionDef`, `SectionColor` (Task 1); `base_to`/`base_from` in `convert.rs`.
- Produces: `QuerschnittDto { kennung: u64, name: String, aus: bool /*fehlt = sichtbar*/, ebene: PlaneDto, abstand: f64, winkel: f64, umgekehrt: bool /*fehlt = false*/, farbe: Option<[u8; 3]> /*fehlt = aus Körper*/, schraffur: bool }`. `required_format` liefert 29, sobald eine `AnalysisKind::Section` existiert. Beim Lesen: `analysen` und `querschnitte` nach Kennung zusammengeführt, Zähler `max(naechste_analyse, größte Kennung + 1)`.
- [ ] **Step 1: Tests** in `format_29.rs`: `section_document_is_format_29` (`required_format == 29`, `format` im JSON 29), `center_of_mass_only_stays_format_25` (und byteweise gleich der Ausgabe von vor der Änderung: Vergleichsdatei `tests/fixtures/` aus `encode_version` bei Format 25 mit zwei Schwerpunkten festhalten, Text im Test eingebettet), `old_fixtures_stay_byte_identical` (jede Datei der vorhandenen Fixture-Ordner: laden, schreiben, gleich; Muster aus `format_28.rs`), `sections_round_trip` (Standard-, Flächen- und Ebenen-Bezug; Abstand −12,5, Winkel −180 und 180, umgekehrt, Eigene Farbe, Schraffur aus; Reihenfolge und Zähler bleiben, Löschen und Neuanlegen vergibt die nächste Kennung), `mixed_kinds_keep_creation_order_and_unique_ids`, `format_28_file_with_sections_is_rejected` (Gate: `proj-since-format`), `angle_200_is_rejected`, `nan_offset_is_rejected` (JSON mit `1e999`), `too_many_sections_are_rejected_before_decoding` (Muster `image_limit_tests`), `older_program_message` (Datei mit `format: 30` → übliche Meldung).
- [ ] **Step 2–4:** Fehlschlag, umsetzen (`querschnitte` nur schreiben, wenn nicht leer; `skip_serializing_if`), `cargo test -p planora-project` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T2: Dateiformat 29`.

---

### Task 3: Bild A – Schnittebene, Verwerfen, gemeinsamer Pick-Schnitt

**Files:**
- Modify: `crates/planora-render/src/stroke.rs` (neue Funktionen neben `slice_plane`), `crates/planora-render/src/gpu.rs` (`Uniforms`, `ViewportCallback::section`, Layout-Test), `crates/planora-render/src/shader.wgsl` (`sectioned`), `crates/planora-render/src/pick.rs` (`pick_edge_sliced`/`pick_vertex_sliced` nehmen `Cuts`), `crates/planora-render/src/lib.rs`
- Test: `crates/planora-render/tests/section_clip.rs`

**Interfaces:**
- Produces:
  ```rust
  /// Ebene n·x + d = 0 mit fester Seite: `hidden_normal` zeigt zur ausgeblendeten Seite; Weggeschnitten wird n·p + d > SLICE_EPS.
  /// Die Ebene liegt dabei um SLICE_EPS in die ausgeblendete Seite versetzt (Flächen in der Ebene bleiben).
  pub fn section_plane(origin: DVec3, hidden_normal: DVec3) -> [f32; 4];
  #[derive(Clone, Copy, Debug, Default, PartialEq)]
  pub struct Cuts { pub slice: Option<[f32; 4]>, pub section: Option<[f32; 4]> }
  impl Cuts { pub fn cuts(&self, p: DVec3) -> bool; /* eine der beiden Ebenen */
              pub fn ray_start(&self, origin: DVec3, dir: DVec3) -> Option<f32>; /* größter Start beider Ebenen, None = Strahl liegt ganz im Weggeschnittenen */ }
  pub fn pick_edge_sliced(.., cuts: Cuts) -> ..;  pub fn pick_vertex_sliced(.., cuts: Cuts) -> ..;  // statt `slice: Option<[f32;4]>`
  // ViewportCallback: neues Feld `pub section: Option<SectionDraw>`; SectionDraw hier nur { plane: [f32; 4] }, Task 4 erweitert es.
  ```
  Shader: Uniform um `section: vec4<f32>`, `section_on: f32` erweitert (Offsets im Test `shader_slice_eps_matches_cpu` mitprüfen); `fs_face` und `fs_line` verwerfen, wenn `sliced(p) || sectioned(p)`; Raster, Achsen, Leinwände, Skizzenlinien bleiben unberührt.
- [ ] **Step 1: Tests** in `section_clip.rs`: `section_plane_hides_only_hidden_side` (Ebene z = 5, Normale +Z: Punkt z = 6 weg, z = 4 bleibt), `face_in_plane_stays` (z = 5 und z = 5 + 0,5·`SLICE_EPS` bleiben, z = 5 + 20·`SLICE_EPS` weg), `side_does_not_follow_camera` (gleiche Ebene, Aufruf unabhängig von einem Augenpunkt), `cuts_combine_slice_and_section` (Schnittmenge des Sichtbaren), `ray_start_takes_the_later_plane`, `ray_fully_hidden_gives_none`, `pick_edge_ignores_hidden_side` (Kante des Würfels auf der ausgeblendeten Seite nicht wählbar, die darunter schon), `wgsl_has_section_uniform_and_still_validates` (naga; Offsets wie im bestehenden Test).
- [ ] **Step 2–4:** Fehlschlag, umsetzen (`pick.rs`-Aufrufer in `crates/planora-app/src/state.rs` mechanisch auf `Cuts { slice, section: None }`), `cargo test -p planora-render -p planora-app` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T3: Schnittebene mit fester Seite, Cuts`.

---

### Task 4: Bild B – Stencil-Füllung und Schraffur

**Files:**
- Modify: `crates/planora-render/src/gpu.rs` (`DEPTH_FORMAT` = `Depth24PlusStencil8`; Stencil-Zustände an den vier Stellen `StencilState::default()`: `gpu.rs` Flächen-, Linien-, Raster-/Skizzen-Pipeline und `canvas.rs`; neue Pipelines `cap_mark` und `cap_fill`; Zeichnen nach den Flächen), `crates/planora-render/src/scene.rs` (`SceneData::bodies`, `BodyStyle::no_cap`), `crates/planora-render/src/shader.wgsl` (`vs_cap`, `fs_cap`), `crates/planora-render/src/lib.rs`, `crates/planora-app/src/main.rs` (`depth_buffer: 24`, `stencil_buffer: 8`)
- Create: `crates/planora-render/src/cap.rs` (reine Geometrie ohne GPU)
- Test: `crates/planora-render/tests/section_cap.rs`

**Interfaces:**
- Consumes: `section_plane`, `SectionDraw` (Task 3).
- Produces:
  ```rust
  pub struct BodyRange { pub first_index: u32, pub index_count: u32, pub bounds: (Vec3, Vec3), pub color: [f32; 4] /*Körperfarbe ohne Auswahl*/, pub cap: bool /*false: Netzkörper*/ }
  // SceneData: neues Feld `pub bodies: Vec<BodyRange>` (ein Eintrag je Körper, leere Netze ausgelassen; Index = Körper)
  // BodyStyle: neues Feld `pub no_cap: bool` (Netzkörper)
  pub enum SectionFill { FromBody, Custom([f32; 3]) }
  pub struct SectionDraw { pub plane: [f32; 4], pub origin: DVec3, pub fill: SectionFill, pub hatch: bool }
  pub const SECTION_DARKEN: f32 = 0.82;   // Füllung „Aus Körper“ = Körperfarbe · SECTION_DARKEN
  pub const HATCH_DARKEN: f32 = 0.70;     // Schraffur = Füllung · HATCH_DARKEN
  pub const HATCH_SPACING_PX: f32 = 8.0;
  pub fn cap_bodies(bodies: &[BodyRange], plane: [f32; 4]) -> Vec<usize>;       // nur Körper, deren Hüllquader die Ebene trifft und mit cap == true
  pub fn cap_quad(plane: [f32; 4], origin: DVec3, bounds: (Vec3, Vec3)) -> [[f32; 3]; 6]; // Rechteck in der Ebene, deckt die Hülle ab
  pub fn hatch_on(x_px: f32, y_px: f32) -> bool;  // 45°, Abstand 8 px, Linie 1 px; WGSL rechnet dieselbe Formel (Test vergleicht Stichproben)
  ```
  Ablauf je Körper aus `cap_bodies`: (1) Markieren: alle Dreiecke des Körpers mit demselben Verwerfen, ohne Tiefentest, ohne Farb- und Tiefenschreiben, Stencil `Invert`; (2) Füllen: `cap_quad` mit Tiefentest, Stencil `NotEqual 0`, Pass-Operation `Zero` (setzt für den nächsten Körper zurück), Farbe und Schraffur im Fragment-Shader (`@builtin(position)` für `hatch_on`), unbeleuchtet.
- [ ] **Step 1: Tests** in `section_cap.rs`: `bodies_ranges_follow_body_order_and_skip_hidden`, `mesh_bodies_get_no_cap` (`no_cap` → `cap == false`, nicht in `cap_bodies`), `only_bodies_hit_by_the_plane_cost_a_pass` (Hüllquader links/rechts/durch die Ebene, Berührung innerhalb `SLICE_EPS` zählt nicht), `plane_missing_all_bodies_costs_no_pass` (leere Liste), `cap_quad_covers_bounds_projection` (alle acht Hüllenecken projiziert liegen im Rechteck), `body_color_is_kept_without_selection_tint`, `hatch_is_diagonal_with_8px_period` (`hatch_on(x, y) == hatch_on(x + 8, y)`, `== hatch_on(x, y + 8)`, `hatch_on(x, y) == hatch_on(x + 1, y − 1)`; Anteil gesetzter Pixel zwischen 0,1 und 0,2), `wgsl_cap_entry_points_validate` (naga, `vs_cap`, `fs_cap`), bestehender Test `stroke_bias_covers_half_width_at_grazing_angles` bleibt grün (Tiefenformat 24 Bit: Bias nur erhöhen, wenn dieser Test es verlangt).
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-render -p planora-app` grün (alle Pipelines müssen mit dem neuen Tiefenformat laufen: `cargo run`-Start ist Handtest, nicht Teil des Tasks; stattdessen prüft ein Test, dass `main.rs` und `DEPTH_FORMAT` zueinander passen: `depth_options_match_depth_format`); `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T4: Stencil-Füllung und Schraffur`.

---

### Task 5: App-Kern – Schnitt auflösen, anzeigen, durch Klicks ignorieren

**Files:**
- Create: `crates/planora-app/src/section_analysis.rs` (Kern; der Dialog kommt in Task 8 in dieselbe Datei)
- Modify: `crates/planora-app/src/{lib,state,viewport,sketch_view,measure_target}.rs` (Aufrufer von `active_slice`/`body_hit_distance`/`nearest_face_along` auf `Cuts`), `crates/planora-app/src/plane_dialog.rs` (`solids()` als `pub(crate)`), `crates/planora-app/src/theme.rs` (`section_colors(dark)`)
- Test: `crates/planora-app/tests/section_view.rs`

**Interfaces:**
- Consumes: `section_plane` (Task 1), `Cuts`, `SectionDraw` (Task 3/4), `resolve_plane_base`.
- Produces:
  ```rust
  pub struct SectionLive { pub def: SectionDef }                 // AppState::section_live: Option<SectionLive> (Vorschau des offenen Fensters, geht vor)
  pub enum SectionStatus { Ready, InvalidBase(Msg) }
  pub struct ActiveSection { pub id: Option<u32>, pub frame: Frame, pub hidden: DVec3, pub plane: [f32; 4], pub def: SectionDef }
  impl AppState { pub fn active_section(&self) -> Option<ActiveSection>;      // Vorschau, sonst der erste sichtbare Querschnitt mit gültiger Ebene
                  pub fn section_status(&self, def: &SectionDef) -> SectionStatus;
                  pub fn active_cuts(&self) -> Cuts; }                        // ersetzt active_slice() in allen Pick-Wegen
  ```
  Der Bezugsrahmen wird je (`bodies_revision`, `edit_count`, Bezug) gemerkt; je Bild nur Abstand und Drehung rechnen (keine Kernelarbeit). `ViewportCallback::section` füllt sich aus `active_section()` (Farbe „Aus Körper“/Eigene nach Theme-/Palettenfarbe, Netzkörper `no_cap`). Das Auge der Szene ändert nichts am Szenenbau (`sync_scene_styles` baut wegen Analysen nichts neu). Vorschaukörper offener Befehle laufen heute durch dieselbe Szene; ein Test prüft das, andernfalls wird ihr Weg ebenfalls über `Cuts` geführt.
- [ ] **Step 1: Tests** in `section_view.rs` (Quader 40×20×10, Querschnitt über `Document::add_section`): `face_offset_zero_cuts_only_air` (Bezug = Deckfläche, Abstand 0: `active_cuts().cuts(p)` ist für alle Punkte des Körpers falsch; Abstand −1: schneidet 1 mm der Oberseite, Umkehren: alles darunter), `rotated_section_hides_the_normal_side`, `hidden_side_is_not_pickable` (`nearest_face_along` trifft die darunterliegende Fläche, `pick_edge`/`pick_vertex` ignorieren Kanten und Ecken der ausgeblendeten Seite, Auswahl und Messen-Pick ebenso), `section_and_slice_both_cut`, `live_preview_goes_before_document_section`, `only_first_visible_section_is_drawn` (zwei sichtbare aus einer Hand-Datei), `invalid_base_keeps_entry_and_does_not_cut` (Fläche weg durch Löschen des Features: `section_status` = `InvalidBase`, `active_section` = `None`, Eintrag bleibt im Dokument), `marker_back_resolves_at_marker` (Bezugsfläche eines Features nach dem Marker: ungültig; nach dem Marker-Vorwärts wieder gültig; Lage am Marker verschoben → Schnitt an der neuen Lage), `no_scene_rebuild_for_section_changes` (`scene_version` gleich nach `edit_section`), `preview_body_of_a_command_is_cut` (Extrudieren-Vorschau auf der ausgeblendeten Seite wird nicht gezeichnet/gepickt), `sketches_and_planes_are_not_cut` (`sketch_view::plane_strokes` unverändert).
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-app` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T5: Schnitt in Ansicht und Auswahl`.

---

### Task 6: Kernel – Konturen aus Stücken zusammensetzen

**Files:**
- Create: `crates/planora-measure/src/section.rs`, `crates/planora-measure/tests/section.rs`
- Modify: `crates/planora-measure/src/lib.rs`

**Interfaces:**
- Consumes: `planora_kernel::boolean::section::{section_by_plane, SectionPiece, SectionError}`.
- Produces:
  ```rust
  pub type Seg = (Curve, f64, f64);                       // Kurvenstück wie in Element::Curve
  pub struct SectionRegion { pub loops: Vec<Vec<Seg>> }  // zuerst die Außenschleife, dann Löcher (wie Element::Profile)
  pub struct SectionContour { pub frame: Frame, pub edges: Vec<Seg>, pub regions: Vec<SectionRegion> }
  pub enum ContourError { Section(SectionError), NotClosed }
  /// Schnitt eines Körpers mit der Ebene `plane` (Flächen, die ganz in der Ebene liegen, werden ausgelassen).
  pub fn section_contour(solid: &Solid, plane: &Frame, tol: &Tolerance) -> Result<SectionContour, ContourError>;
  impl SectionRegion { pub fn contains(&self, frame: &Frame, p: DVec3, tol: &Tolerance) -> bool; }  // gerade-ungerade über die Schleifen
  ```
  `NotClosed`: Stücke ergeben keine geschlossenen Schleifen (Berührung, Rechenlücke) → keine Kontur für diesen Körper. Schleifen werden über Endpunkte (`tol.linear`) verkettet, Zuordnung Loch/Außen nach Enthaltensein; leerer Schnitt (Ebene trifft den Körper nicht) = `Ok` mit leeren Listen.
- [ ] **Step 1: Tests** in `section.rs`: `box_gives_one_region_with_four_edges` (Ebene z = 5 durch Quader 40×20×10: vier Kanten, Fläche 800 über `profile_area`), `cylinder_with_bore_gives_ring_region` (Hohlzylinder: eine Region, zwei Schleifen, Fläche π(R²−r²), Wandstärke = Abstand der beiden Kreiskanten R−r über `closest`), `oblique_plane_through_box_closed` (Ebene 30° geneigt, Eckenzahl sechs oder vier, Fläche gegen Handrechnung), `cone_section_is_ellipse` (schräger Kegel: eine Schleife, Fläche gegen π·a·b mit 1e−3 relativ), `two_separate_regions_when_plane_cuts_u_shape`, `in_plane_face_gives_no_contour` (Ebene = Deckfläche: `Ok`, keine Kanten, keine Regionen), `touching_plane_gives_empty`, `freeform_body_returns_section_error` (`ContourError::Section(Freeform)`), `torus_plane_is_unsupported_not_wrong` (Bohrung mit gerundeter Kante, Ebene durch die Rundung: Fehler, nie falsche Kontur), `contains_respects_holes` (Punkt im Loch: falsch, im Ring: wahr).
- [ ] **Step 2–4:** Fehlschlag, umsetzen (Verketten und Enthaltensein über eine Polylinie der Kurven mit der Sehnentoleranz aus `region.rs`), `cargo test -p planora-measure` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T6: Schnittkonturen aus Kernel-Stücken`.

---

### Task 7: Hintergrundjob und Anzeige der Konturen

**Files:**
- Create: `crates/planora-app/src/section_cache.rs`
- Modify: `crates/planora-app/src/{lib,state,viewport,sketch_view}.rs` (`AppState::section_cache`, Aufruf je Bild, Konturlinien als Striche in Kantenstärke), `crates/planora-app/src/theme.rs` (Konturfarbe), `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`section-contour-unavailable = Genaue Kontur für { $n } Körper nicht verfügbar` mit Mehrzahl, `section-contour-pending`)
- Test: `crates/planora-app/tests/section_cache.rs`

**Interfaces:**
- Consumes: `section_contour` (Task 6), `ActiveSection` (Task 5), `Job`, `AppState::bodies_revision`.
- Produces:
  ```rust
  pub const SECTION_DEBOUNCE: Duration; // 150 ms; `delay`-Feld wie in MassCache nur für Tests
  pub struct SectionCache { pub started: u32 /*Zähler gestarteter Jobs, für Tests*/ , .. }
  pub enum BodyContour { Exact(Arc<SectionContour>), Failed }
  pub struct SectionResult { pub frame: Frame, pub bodies: BTreeMap<usize, BodyContour> }
  impl SectionCache {
      /// Je Bild: gewünschter Schnitt (None = keiner), `dragging` = ein Griff wird gezogen.
      pub fn update(&mut self, state: &AppState, want: Option<&ActiveSection>, dragging: bool, now: Instant);
      pub fn result(&self) -> Option<&SectionResult>;   // nur, wenn der Schlüssel zum gewünschten Schnitt passt
      pub fn unavailable(&self) -> usize;               // Zahl der Körper mit Failed
      pub fn busy(&self) -> bool;  pub fn settle(&mut self); // für Tests
  }
  ```
  Schlüssel = Bits von Ursprung und Normale, `bodies_revision`, Marker. Auftrag je geschnittenem Körper (Hüllquader trifft die Ebene, B-rep) auf einer Kopie des Körpers; Netzkörper nie. Start: nach Loslassen sofort; nach Feldänderung nach `SECTION_DEBOUNCE`; beim Einblenden und nach Modelländerung sofort; während `dragging` nie (laufende Jobs abbrechen, `result()` = `None`). Fertige Konturen werden dunkel in Kantenstärke gezeichnet (`push_stroke`, Tiefentest), bis zum Ergebnis fehlen sie.
- [ ] **Step 1: Tests**: `no_job_starts_while_dragging` (`started` bleibt 0 über viele `update`-Aufrufe mit wechselndem Schlüssel und `dragging = true`), `job_starts_on_release`, `field_change_waits_for_debounce` (`now` vor/nach 150 ms), `stale_result_is_dropped` (Job läuft, Ebene geändert, Ergebnis trifft ein: `result()` = `None`; ebenso nach Modelländerung und Marker-Wechsel), `contours_hidden_until_job_done`, `failed_body_does_not_hide_others` (Freiform- und Rechenfehler-Körper neben Quader: Quader `Exact`, der andere `Failed`, `unavailable() == 1`), `plane_missing_bodies_starts_no_job`, `result_not_stored_in_document` (`edit_count` unverändert nach Ergebnis), `hint_text_has_plural` (1 Körper / 3 Körper, de und en), `dropping_cache_cancels_jobs`.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-app` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T7: Konturjob und Anzeige`.

---

### Task 8: Dialog, Griffe, Menü, Einstellung

**Files:**
- Modify: `crates/planora-app/src/section_analysis.rs` (Dialog `SectionDialog`, `open(ws)`, `show_in_ws`), `crates/planora-app/src/{workspace,app,commands,plane_grip,plane_dialog,viewport,undo_labels}.rs`, `crates/planora-app/src/keymap/defaults.rs` (`SectionAnalysis, "pruefen.querschnitt", "action-section-analysis", All, [];`), `crates/planora-app/src/detach/place.rs` (`"section_analysis"` in `DIALOG_KEYS`), `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`menu-inspect-section`, `action-section-analysis`, `section-title`, `section-plane`, `section-offset`, `section-angle`, `section-flip`, `section-color`, `section-color-from-body`, `section-color-custom`, `section-hatch`, `section-pick-plane`, `undo-section-add`, `undo-section-edit`, …)
- Test: `crates/planora-app/tests/section_dialog.rs`

**Interfaces:**
- Consumes: `SectionLive`, `active_section` (Task 5); `SlotKind::Base`, `PickFilter::BASES`, `PlanePick`, `PlaneGrip`/`GripShape::{Distance, Angle}`; `Document::add_section`/`edit_section` (Task 1); `SectionCache::update(.., dragging, ..)` (Task 7).
- Produces: `Workspace::section_dialog: Option<SectionDialog>`; `SectionDialog { base: Option<PlaneBase>, offset: ParamField, angle: ParamField, flipped: bool, color: SectionColor, hatch: bool, editing: Option<u32> }`; `pub fn open(ws: &mut Workspace)` (Vorauswahl: gewählte ebene Fläche, Konstruktionsebene oder Grundebene wie bei den Ebenen-Dialogen), `pub fn open_edit(ws, id)`; `AppState::section_edit_request: Option<u32>`; Menüeintrag „Querschnittanalyse …“ in „Prüfen“ zwischen „Messen …“ und „Schwerpunkt …“ (in alten Versionen gesperrt wie „Schwerpunkt …“). Felder in der Reihenfolge der Spec (Ebene, Abstand mit Pfeil, Winkel −180…180 mit Drehbogen, Umkehren, Schnittfarbe „Aus Körper“/„Eigene“, Farbe nur bei „Eigene“ Standard `SECTION_DEFAULT_GRAY`, Schraffur zeigen Standard an); der Griff gehört zum aktiven Zahlenfeld (wie `plane_dialog`), gezogene Werte springen auf 0,01 mm / 0,1°; Vorschau über `state.section_live` bei Wahl, Ziehen und jeder Feldänderung; OK = ein Rückgängig-Schritt „Querschnittanalyse anlegen“ (Bearbeiten: „Querschnittanalyse bearbeiten“; in `undo_labels::analyses` zunächst nur diese beiden, die volle Unterscheidung folgt in Task 9), Abbrechen/Esc verwirft ohne Rest (Esc zuerst an Griff und Farbwähler); ohne Ebene ist OK gesperrt; Hinweis „Genaue Kontur für N Körper nicht verfügbar“ im Fenster aus `SectionCache::unavailable()`.
- [ ] **Step 1: Tests** (Muster `tests/center_of_mass.rs`, 1920×1080): `menu_entry_sits_between_measure_and_center_of_mass`, `no_default_key_but_assignable` (`Action::SectionAnalysis` ohne Taste, in `config_keys` belegbar), `preselect_takes_planar_face`, `ok_creates_one_undo_step_named_section_analysis_add` (`Querschnitt1`, Standardwerte 0/0/Aus Körper/Schraffur an), `cancel_and_esc_leave_nothing` (`section_live` = `None`, `plane_pick` = `None`), `esc_goes_to_grip_first`, `drag_distance_grip_updates_field_and_preview_without_job` (`SectionCache.started` bleibt 0; nach Loslassen 1), `angle_field_rejects_over_180_and_shows_error`, `custom_color_defaults_to_light_gray`, `flip_button_switches_side`, `edit_existing_keeps_name_and_id`, `dock_key_is_registered`, `menu_entry_disabled_in_drawing_and_old_versions` (wie „Schwerpunkt …“), `new_texts_exist_in_de_and_en` (der vorhandene i18n-Gleichlauftest bleibt grün).
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-app -p planora-i18n` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T8: Dialog, Griffe, Menü`.

---

### Task 9: Browser, Rückgängig-Texte, Eine-sichtbar-Regel

**Files:**
- Modify: `crates/planora-app/src/browser.rs` (`analyses()` Zeile ~2531: Zeile je Art mit eigenem Symbol, Warnsymbol bei ungültiger Ebene, Tooltip mit „Genaue Kontur …“; Aktionen auf die allgemeine Kennung; `Action::EditAnalysis` öffnet je Art das richtige Fenster; Sperre in der Versionsansicht), `crates/planora-app/src/{state,commands,history,undo_labels,icons}.rs` (Ordner-Auge, `selected_analysis_id`, Entf löscht auch Querschnitte), `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`undo-section-visible`, `undo-section-rename`, `undo-section-delete`, `tree-section-hint`, `section-base-invalid`)
- Test: `crates/planora-app/tests/section_browser.rs`

**Interfaces:**
- Consumes: Task 1 (Dokument-API), Task 5 (`section_status`), Task 8 (`section_edit_request`).
- Produces: `undo_labels::analyses` unterscheidet nach `AnalysisKind`: Querschnitt anlegen/bearbeiten/umbenennen/ein-/ausblenden/löschen mit eigenen Texten, Schwerpunkt-Texte unverändert; `center_of_mass::has_warning` bleibt, dazu `section_analysis::has_warning(state, id)`; Symbol je Art (`Icon`).
- [ ] **Step 1: Tests**: `mixed_rows_in_creation_order_with_own_icons`, `eye_on_section_hides_other_sections_in_one_undo_step` (ein Strg+Z stellt beide Augen wieder her; Schwerpunkt-Auge unberührt), `folder_eye_hides_all_and_shows_only_center_of_mass_plus_previous_section`, `double_click_opens_section_dialog_for_section_and_center_of_mass_dialog_for_center_of_mass`, `rename_and_delete_use_shared_id_and_own_undo_texts` (jeweils Text „Querschnittanalyse …“), `delete_key_deletes_selected_section`, `invalid_section_warns_in_browser` (Fläche gelöscht: Warnsymbol, Tooltip `section-base-invalid`, Eintrag bleibt, Bearbeiten erlaubt neue Ebene und heilt), `version_view_allows_eye_only` (Bearbeiten, Umbenennen, Löschen gesperrt; Auge geht und zeigt den Schnitt), `section_does_not_enter_timeline_or_model_undo` (kein Eintrag in der Zeitleiste, `model_edit_count` gleich), `center_of_mass_browser_tests_unchanged` (bestehende `tests/center_of_mass.rs` grün).
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-app` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T9: Browser, Rückgängig, Sichtbarkeit`.

---

### Task 10: Messen auf Schnittkante und Schnittfläche

**Files:**
- Modify: `crates/planora-app/src/{measure_target,measure_dialog,measure_overlay,state,viewport}.rs`, `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`measure-target-section-edge = Schnittkante`, `measure-target-section-region = Schnittfläche`)
- Test: `crates/planora-app/tests/section_measure.rs`, `crates/planora-measure/tests/section.rs` (ergänzen)

**Interfaces:**
- Consumes: `SectionCache::result()` (Task 7), `SectionContour`, `SectionRegion::contains` (Task 6), `Element::{Curve, Profile}` (vorhanden: Länge, Abstand, Winkel, Kreisradius, Fläche, Umfang).
- Produces: `MeasureTarget::SectionEdge { body: usize, edge: usize }` und `MeasureTarget::SectionRegion { body: usize, region: usize }` (beide `Copy`); Auflösung zu `Element::Curve { curve, t0, t1 }` bzw. `Element::Profile { loops, frame }` aus dem aktuellen Ergebnis. Pick: Kante nach Bildschirmabstand, Region durch den Strahl auf die Schnittebene und `contains`; ein Treffer zählt nur, wenn er nicht hinter der ersten sichtbaren Körperfläche liegt; Kante vor Region, beide vor Körperflächen derselben Stelle. Ohne `result()` (Job läuft, Körper `Failed`) trifft der Klick nichts vom Schnitt. Ändert sich das Ergebnis (neue Ebene, Modell), werden gewählte Schnittziele verworfen. Schnittziele gehen nur in „Messen“ und die Statuszeile, nicht in andere Befehle, nicht in die Auswahl.
- [ ] **Step 1: Tests**: in `planora-measure`: `tube_wall_thickness_between_two_section_circles` (Rohr R 10, r 8: `closest` der beiden Kreiskanten = 2,0 mm), `region_area_and_perimeter_of_ring` (Fläche π(100−64), Umfang 2π(10+8)), `section_edge_radius_of_arc`; in der App: `click_on_section_edge_selects_it`, `click_on_ring_region_measures_area`, `two_edges_of_a_pipe_give_wall_thickness` (Statuszeile/Fenster zeigt 2,00 mm), `no_pick_while_job_runs`, `no_pick_for_failed_body`, `hidden_side_edges_not_pickable_in_measure`, `front_face_wins_over_section_behind_it` (Körperfläche der sichtbaren Seite verdeckt), `section_targets_do_not_enter_other_commands` (Befehle sehen sie nicht in `selection`), `target_dropped_when_plane_changes`, `target_labels_in_de_and_en`.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-measure -p planora-app` grün; `cargo fmt`, Clippy.
- [ ] **Step 5: Commit** – `Querschnitt T10: Messen auf dem Schnitt`.

---

### Task 11: Abschluss – Dokumentation und voller Lauf

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (Abschnitt „Querschnittanalyse (10c)“: alle Annahmen der Spec und die Plan-Entscheidungen: Griff je aktivem Feld, Schwerpunkt-API statt `CenterOfMassAnalysis`, Torus-Lücke), `CHANGELOG.md` (Eintrag unter „Neu“ in Laiensprache), `README.md`/`README.en.md` (Funktionsliste, falls sie Prüfen-Befehle nennt)

- [ ] **Step 1: Voller Lauf Windows** – `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt -p` je geändertem Crate (`--check`); erwartet: alles grün, keine neuen Warnungen.
- [ ] **Step 2: Voller Lauf WSL (Ubuntu)** – derselbe Test- und Clippy-Lauf; danach aufräumen: `pgrep -af 'cargo|rustc|wsl-s6'` leer, dann `/root/target-s6` und `/root/PlanoraCAD/target` löschen, `df -h /` prüfen.
- [ ] **Step 3: Gegenprüfung** – `cargo deny check` (keine neuen Abhängigkeiten, Ergebnis unverändert) und `grep -rni "autodesk" crates` ohne Fund.
- [ ] **Step 4: Commit** – `Querschnitt T11: Doku und Abschlusslauf`. Handtest (1920×1080: Quader mit Bohrung, Rohr, mehrere Körper, Umkehren, Farbe, Schraffur, Wandstärke messen, Speichern und Laden, ungültige Bezugsfläche) erst nach Dennis’ Go, außerhalb dieses Plans.
