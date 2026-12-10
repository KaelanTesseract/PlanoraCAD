# Isokurven und Krümmungskamm an Kanten (10h) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two new Fusion analyses under „Prüfen“ in PlanoraCAD:
- **Isokurvenanalyse** draws the U and V parameter lines of selected faces or bodies, clipped exactly at the face boundary, optionally each with a curvature comb.
- **Krümmungskammanalyse** draws the curvature comb on selected body edges.

Plus the four leftovers from 10g (shared mesh for „Beide“, texture release on tab switch, out-of-memory retry after 5 s, shared dialog module).

**Architecture:**
- **Geometry:** isocurves are evaluated on the real kernel surface (Weg A). The boundary clipping reuses the tested span logic of the sketch isoparametric curve (`planora-feature/src/isoparametric.rs`, `IsoLine::spans`). Comb samples come from derivatives; the comb math (`planora_sketch::comb`) gets a per-analysis normalisation.
- **Model and file:** two new `AnalysisKind`s in `planora-feature`, stored as file format 34 in `planora-project`, only when such an analysis exists.
- **App:** a background cache per `(BodyKey, bodies_revision)` computes polylines and comb samples per face; a memo per analysis builds the teeth only when inputs change; a stroke producer pushes everything as depth-tested 3D strokes every frame. Two windows, built like `min_radius_dialog.rs`.

**Tech Stack:** Rust, egui, wgpu (strokes only, no shader change). No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-09-isokurven-design.md`. 10g basis: `docs/superpowers/plans/2026-12-08-entformung.md`.

## Global Constraints

**Texts and comments**
- Texts only via `tr!`/`msg!`, with keys in `crates/planora-i18n/languages/de.ftl` and `en.ftl`. The existing tests `render_speaks_english`, `kernel_speaks_english` and `no_german_literals_in_code` must stay green.
- Comments in German. Log and assert texts in English.

**Actions, windows and names**
- Actions (in `keymap/defaults.rs`, after `MinimumRadius`, L193):
  - `Action::IsocurveAnalysis`, key `"pruefen.isokurven"`, label `action-isocurve-analysis`, no default key.
  - `Action::CurvatureCombAnalysis`, key `"pruefen.kruemmungskamm"`, label `action-comb-analysis`, no default key.
  - Both are assignable in the settings like every action (Fusion hotkeys configurable).
- Menu texts (Prüfen, directly below „Minimalradius …“, before „Zugänglichkeit …“):
  - `menu-inspect-isocurves` = „Isokurvenanalyse …“ / "Isocurve Analysis…".
  - `menu-inspect-comb` = „Krümmungskammanalyse …“ / "Curvature Comb Analysis…".
- Window titles: `iso-title` = „Isokurvenanalyse“ / "Isocurve Analysis"; `comb-title` = „Krümmungskammanalyse“ / "Curvature Comb Analysis".
- Every new window calls `.dock_key(..)` with a key from `detach::DIALOG_KEYS`: `"isocurves"` and `"curvature_comb"` (added in `detach/place.rs` after `"min_radius"`, L75).
- Names: `analysis-isocurve-name` = `Isokurven{ $n }` / `Isocurves{ $n }`; `analysis-comb-name` = `Krümmungskamm{ $n }` / `CurvatureComb{ $n }`.
- Undo: `undo-iso-add` „Isokurvenanalyse anlegen“ / "Create isocurve analysis", `undo-iso-edit` „Isokurvenanalyse bearbeiten“ / "Edit isocurve analysis", `undo-comb-add` „Krümmungskammanalyse anlegen“ / "Create curvature comb analysis", `undo-comb-edit` „Krümmungskammanalyse bearbeiten“ / "Edit curvature comb analysis".

**Values (Spec)**
- Isokurven count: integer 1–20, default 5.
- Typ: „U und V“ (default), „U“, „V“.
- Krümmungskämme: off by default. Dichte 2–100, default 20. Maßstab 0.01–100, default 1 (the sketch comb values, `COMB_DENSITY`, `COMB_SCALE_MIN/MAX`).
- At most 1000 face targets per isocurve analysis (`MAX_ANALYSIS_FACES`), body targets up to `MAX_ANALYSIS_BODIES`; at most 1000 edges per comb analysis (`MAX_ANALYSIS_EDGES`).
- Line positions, N lines per direction over `[p0, p1]`:
  - open direction: `p_i = p0 + i·(p1−p0)/(N+1)`, i = 1…N;
  - closed direction covering the full turn: `p_i = p0 + i·(p1−p0)/N`, i = 0…N−1.
- Longest tooth `0.15·Länge·Maßstab` (`COMB_MAX_FRACTION`), normalised per analysis, no minimum pixel length.
- Colours: U-Isokurven `#3CC864`, V-Isokurven `#F0B43C`, teeth and hull in the sketch comb colour (`sketch_colors(dark).comb`).
- Widths: lines 1.5 px, teeth 1 px, hull 1.5 px (times `pixels_per_point`).
- Out-of-memory retry for the accessibility maps once after 5 s.

**Shared rules**
- Format 33 (taken by master for compound bodies and taper) is followed by 34, which is used only for files with an isocurve or comb analysis. All other files keep their version and are written byte-identical.
- Isocurves and combs need no GPU analysis slot and never displace Zebra, curvature and the others (`MAX_ANALYSIS_SLOTS` untouched).
- Hidden bodies show nothing. Mesh bodies are rejected in the pick with `iso-mesh-only` = „Nur für Körper mit Flächen“ / "Only for bodies with faces".
- An unresolvable target is skipped; the row shows the warning icon with `analysis-target-missing` = „Ziel nicht gefunden“ / "Target not found".
- No drawing in drawings, exports or thumbnails (strokes only in the 3D view). Plugin API 1.0 stays unchanged.

**Tests**
- No randomness. Geometry tolerances as given per test; exact values use `abs_diff_eq` 1e-9 unless stated.
- Never pipe `cargo test` into `head` (or anything that cuts the output).

**Build and checks (Windows)**
- Every run uses `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`.
- Per crate:
  - `cargo fmt -p <crate> -- --check` (never `cargo fmt --all`);
  - `cargo clippy -p <crate> --all-targets -- -D warnings`;
  - `cargo test -p <crate>`.
- Changed shared types additionally need `cargo check --workspace --all-targets`.
- No CI run (local Windows and WSL only, by the controller).

**Files and commits**
- Files are CRLF via `core.autocrlf`. Do not change line endings. Never commit `.update-test`.
- Commits:
  - Author `Dennis Guse <info@dennis-guse.de>`.
  - German message `Isokurven Task N: …`.
  - Last line exactly `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

**Not a task:** the final hand test at 1920x1080 (after Dennis' go), the full Windows and WSL runs and the WSL cleanup are done by the controller.

## Festlegungen dieses Plans

**Where the geometry lives.** The spec says „im Kernel“. The kernel cannot see `planora_sketch::comb`, and the exact boundary clipping already exists in `planora-feature/src/isoparametric.rs` (`IsoLine::spans`, L268–332: polygon crossings, refinement on the true boundary edge, seam joining, period shifts). So isocurves go into `planora-feature/src/isocurves.rs` and reuse `IsoLine`. They still evaluate the exact kernel `Surface`; only the module location differs. The spec's sampling/bisection recipe is replaced by this proven code; the spec's acceptance tests (Task 2) stay unchanged.

**Parameter range per face and direction**
- Always `isoparametric::iso_range(&face_geom(..))` (hull of the aligned boundary polygons), intersected with `Face.patch` when that is `Some` — so a face trimmed by a boolean gets its lines spread over its own extent, not over the source surface's patch (Ruling, 2026-12-09). A closed direction whose hull spans the full period keeps the full-turn formula.
- Test `small_trimmed_face_gets_all_lines`: a 10×10 mm face cut from a plane/cylinder whose patch is much larger still yields N lines per direction.
- A direction is closed iff its period (`u_period()` / `v_period()`) is `Some(T)` and `p1 − p0 ≥ T·(1 − 1e-6)` (`FULL_TURN`, already in `isoparametric.rs`).
- A U-Isokurve has constant u and runs in v (`IsoDirection::U`), a V-Isokurve constant v, running in u.

**Polyline of a span:** uniform with at least 64 steps, then each segment is halved while the surface midpoint deviates more than `ISO_SAG_MM = 0.01` from the chord; at most `ISO_MAX_POINTS = 4096` points per piece. A full-turn piece without cuts is `closed: true` and does not repeat its first point.

**Comb samples**
- Per piece `density` samples, evenly over the arc length: open `s_i = L·i/(n−1)`, closed `s_i = L·i/n`. The arc-length table comes from the polyline (isocurves) or from 1024 uniform parameter steps (edges).
- Isocurves: `C(t) = S(uv(t))`, numeric derivatives with `h = 1e-4·(t1 − t0)`; central differences inside, the three-point one-sided formulas at the piece ends.
- Edges: `Curve::tangent` / `Curve::second_derivative` over `[edge.t0, edge.t1]` (either order). Closed iff `curve.period() = Some(T)` and `|t1 − t0| ≥ T·(1 − 1e-6)`.
- A sample with `|C'| ≤ 1e-6·L/|t1 − t0|` is skipped (poles, apex).
- `CombSample` via `sample_of` from `comb.rs` (`plane = None`).

**Teeth and hull (`comb_drawing`)**
- `κ_max` = largest κ over all samples of all pieces of one analysis; `L_max` = longest piece (isocurves) or longest edge (comb analysis).
- Flat when `κ_max·L_max ≤ STRAIGHT_TURN` (1e-9) or not finite: no teeth.
- Longest tooth `t_max = COMB_MAX_FRACTION·L_max·scale`; tooth i = `t_max·κ_i/κ_max` along `out`.
- Teeth shorter than `1e-9·L_max` are not emitted.
- One hull per piece through all tips in order (closed pieces repeat the first tip), only if the piece emitted at least one tooth.

**Colours and widths** (new constants in `crates/planora-app/src/theme.rs`, next to `SECTION_CONTOUR`, L796):
- `ISOCURVE_U = Color32::from_rgb(0x3C, 0xC8, 0x64)`, `ISOCURVE_V = Color32::from_rgb(0xF0, 0xB4, 0x3C)`.
- `ISOCURVE_WIDTH = 1.5`, `COMB_TOOTH_WIDTH = 1.0`, `COMB_HULL_WIDTH = 1.5`.
- Depth bias: the default `STROKE_DEPTH_BIAS` of the stroke view.

**Target resolution (app)**
- Solids are all `state.bodies` solids (as `AppState::face_outline`, `state.rs` L4550). `ResolvedFace.body` / `ResolvedEdge.body` index `state.bodies`.
- Skipped without warning: hidden bodies (`is_body_hidden`), mesh bodies, a face whose body is also a `Body` target.
- Counted as missing (warning): a `Face`/`Edge` target that does not resolve, a `Body` target whose key has no body.
- Memo per analysis on `(bodies_revision, def)`.

**Background cache key:** `IsoParams { uv, count, density: Option<u32> }` (scale is not part of it; it only changes teeth). One job per `(BodyKey, bodies_revision)` computes the missing `(face, IsoParams)` requests of that body. Results of the current revision stay even when no longer wanted (cheap; showing a body again needs no new job); a new revision drops everything.

**Picking (Isokurven):** click on a face → `SurfaceTarget::Face`; double click on a face or click on a body in the browser → `SurfaceTarget::Body` (removes that body's face targets); click on an existing entry removes it. **Krümmungskamm:** click on an edge toggles its `EdgeRef`.

**10g leftovers**
- `AccessLayerInput.positions: Arc<Vec<[f32; 3]>>`, `indices: Arc<Vec<u32>>`. „Beide“ gives both layers the same `Arc`; `encode` uploads one buffer pair per distinct `Arc` (`Arc::ptr_eq`).
- `ACCESS_RETRY_AFTER = Duration::from_secs(5)`. `access_failed_key: Option<u64>` becomes `access_failed: Option<AccessFailure { key: u64, at: Instant, retried: bool }>`.
- Tab switch: `GpuScene::release_access(render_state)` drops the map texture, called from `App::logic` when the active tab or the 3D work area changes.

## Review Focus

1. **A target face disappears** (rollback, deleted feature) while the analysis is visible: that face is skipped, the other targets stay drawn, the row shows „Ziel nicht gefunden“, no panic; with no target left nothing is drawn. → Test in Task 7.
2. **A target body is hidden with the eye** and shown again: its lines vanish and come back without a new job. → Test in Task 6 and Task 7.
3. **Face first, then its whole body (and the other way round):** no line is drawn twice; adding the body removes its face entries; a face of an already selected body is not added. → Test in Task 8.
4. **Very small (0.5 mm) and very large (5000 mm) cylinders:** lines stay within 0.01 mm of the surface, the point cap holds, and the longest tooth is exactly `0.15·L_max·scale` for both. → Test in Task 2 and Task 3.
5. **Changing Anzahl, Typ or Dichte with several bodies selected** recomputes only the faces of the edited analysis; changing only Maßstab starts no job at all. → Test in Task 6.

---

### Task 1: Kamm je Analyse normieren (`planora-sketch`)

**Files:**
- Modify: `crates/planora-sketch/src/comb.rs` (`comb_teeth` L68–87, `sample_of` L181)
- Test: `crates/planora-sketch/tests/comb.rs` (extend)

**Interfaces:**
- Produces:
  - `pub fn sample_of(jet: (DVec3, DVec3, DVec3), plane: Option<DVec3>) -> Option<CombSample>` (now public, unchanged behaviour).
  - `pub struct CombPiece { pub samples: Vec<CombSample>, pub length: f64, pub closed: bool }`, with `Clone, Debug, PartialEq`.
  - `pub struct CombDrawing { pub teeth: Vec<(DVec3, DVec3)>, pub hulls: Vec<Vec<DVec3>> }`, with `Clone, Debug, Default, PartialEq`.
  - `pub fn comb_drawing(pieces: &[&CombPiece], scale: f64) -> CombDrawing`, rules in Festlegungen.
  - `comb_teeth` keeps its signature and is rebuilt on the same normalisation helper (no behaviour change).

- [ ] **Step 1: Write the failing tests:**
  - `drawing_circle_teeth_equal_and_outward`: one closed piece, 20 samples on a circle r 5 (`sample_of` from exact jets); all tooth lengths equal within 1e-9, `(tip − foot)·(foot − centre) > 0`, length = `0.15·10π·1`.
  - `drawing_normalises_over_all_pieces`: pieces with κ 0.1 and 0.2, lengths 10 and 30 → longest tooth `0.15·30·scale` on the κ 0.2 piece, the other tooth half as long.
  - `drawing_scale_multiplies` (scale 0.01 and 100).
  - `drawing_flat_has_nothing`: straight piece → `teeth` and `hulls` empty.
  - `hull_per_piece_and_closed_repeats_first` (closed piece: hull has n+1 points, last == first).
  - The existing comb tests stay green.
- [ ] **Step 2: Run** `cargo test -p planora-sketch --test comb` and confirm it fails (does not compile).
- [ ] **Step 3: Implement** in `comb.rs`. No minimum pixel length in `comb_drawing`.
- [ ] **Step 4: Run** and confirm it passes, then fmt and clippy for `planora-sketch`.
- [ ] **Step 5: Commit** `Isokurven Task 1: Kamm je Analyse normieren`.

### Task 2: Isokurven einer Fläche (`planora-feature`)

**Files:**
- Create: `crates/planora-feature/src/isocurves.rs`
- Modify: `crates/planora-feature/src/isoparametric.rs` (`IsoLine` L220–251, `uv` L252, `spans` L268 become `pub(crate)`; `FULL_TURN` L47 `pub(crate)`), `crates/planora-feature/src/lib.rs` (`pub mod isocurves;` plus re-exports)
- Test: `crates/planora-feature/tests/isocurves.rs` (helpers: torus `ring` and NURBS `trimmed_bump` copied from `crates/planora-kernel/tests/min_radius.rs` L72–100 and L209–270; plate with hole from `crates/planora-kernel/tests/uv.rs` L42–48)

**Interfaces:**
- Produces:
  - `pub enum IsoUv { Both, U, V }` (default `Both`), with `Clone, Copy, Debug, PartialEq, Eq, Hash`.
  - `pub struct IsoParams { pub uv: IsoUv, pub count: u8, pub density: Option<u32> }`, `Clone, Copy, Debug, PartialEq, Eq, Hash`.
  - `pub struct IsoPiece { pub dir: IsoDirection, pub points: Vec<DVec3>, pub closed: bool, pub comb: Option<CombPiece> }` (`comb` filled in Task 3; `None` here).
  - `pub struct FaceIso { pub pieces: Vec<IsoPiece> }`.
  - `pub enum IsoError { Cancelled, Failed(String) }`.
  - `pub fn iso_fractions(n: u8, closed: bool) -> Vec<f64>` (`i/(n+1)` for i = 1…n, or `i/n` for i = 0…n−1).
  - `pub fn face_isocurves(solid: &Solid, face: Id<Face>, params: IsoParams, tol: &Tolerance, cancel: &dyn Fn() -> bool) -> Result<FaceIso, IsoError>`. `cancel` is checked at the start and passed as `over_time` into `IsoLine::spans` (`ProjectError::TooSlow` → `IsoError::Cancelled`). A non-finite point gives `Failed`.

- [ ] **Step 1: Write the failing tests:**
  - `fractions_open_and_closed`: `iso_fractions(5, false) == [1/6, 2/6, 3/6, 4/6, 5/6]`, `iso_fractions(4, true) == [0, 0.25, 0.5, 0.75]`, n = 1 and n = 20 lengths.
  - `cylinder_counts` (r 10, h 20, count 5, Both): 5 U pieces (straight, along the axis, at u = i·2π/5) and 5 V pieces (closed circles at v = 20·i/6).
  - `cylinder_v_line_is_circle_r10`: every point at radius 10 ± 1e-9; every segment midpoint at radius ≥ 10 − 0.01 (sag rule).
  - `seam_line_drawn_once`: the U line at u = 0 appears exactly once.
  - `sphere_lines_end_at_poles`: U pieces start and end within 1e-9 of the poles, no NaN; V pieces at `v = −π/2 + i·π/(N+1)`.
  - `plate_hole_splits_line`: plate 20×20, hole r 3 at (10, 10), count 1, Typ U → 2 pieces; the inner ends are 3 ± 1e-6·20 from the hole centre.
  - `lines_stay_inside_face`: every point of every piece on the plate is not `Containment::Outside` (`point_in_face` with the test tolerance).
  - `torus_and_nurbs_points_on_surface`: distance to the surface (via `Surface::project` and `point`) < 1e-6.
  - `typ_u_and_v_alone` (only one direction present).
  - `small_and_large_cylinder` (Review Focus 4): r 0.5 and r 5000; points within 0.01 mm of the surface, no piece above 4096 points.
  - `cancel_returns_cancelled` (cancel always true).
- [ ] **Step 2: Run** `cargo test -p planora-feature --test isocurves` and confirm it fails.
- [ ] **Step 3: Implement** with the range and polyline rules from Festlegungen. Per fraction build `IsoLine::new(&geom, dir, range, f)`, take `spans`, sample each span.
- [ ] **Step 4: Run** and confirm it passes; `cargo test -p planora-feature` keeps the isoparametric tests green. Then fmt and clippy.
- [ ] **Step 5: Commit** `Isokurven Task 2: Isokurven einer Fläche`.

### Task 3: Kammstellen auf Isokurven und Kanten (`planora-feature`)

**Files:**
- Modify: `crates/planora-feature/src/isocurves.rs` (fill `IsoPiece.comb` when `params.density` is `Some`)
- Create: `crates/planora-feature/src/edge_comb.rs`
- Modify: `crates/planora-feature/src/lib.rs`
- Test: `crates/planora-feature/tests/shape_comb.rs`

**Interfaces:**
- Consumes: `CombPiece`, `sample_of`, `comb_drawing` (Task 1); `face_isocurves` (Task 2).
- Produces:
  - `pub fn curve_comb_piece(curve: &Curve, t0: f64, t1: f64, density: u32) -> Option<CombPiece>` (`None` for a degenerate curve).
  - `pub fn edge_comb_piece(solid: &Solid, edge: Id<Edge>, density: u32) -> Option<CombPiece>`.

- [ ] **Step 1: Write the failing tests:**
  - `cylinder_v_comb_kappa_0_1`: r 10, count 1, Typ V, density 20 → 20 samples, every κ = 0.1 ± 1e-6, `out` radial outward.
  - `cylinder_u_comb_is_flat`: Typ U → every κ < 1e-9; `comb_drawing` gives no teeth.
  - `sphere_comb_has_no_nan_at_poles`: all samples finite; skipped samples are allowed.
  - `circle_edge_r5_equal_teeth_outward`: `Curve::Circle` r 5 over [0, 2π], density 20 → closed piece, 20 samples; `comb_drawing(&[&p], 1.0)` teeth equal within 1e-9, pointing away from the centre, length `0.15·10π`.
  - `line_edge_has_no_teeth`.
  - `ellipse_longest_tooth_at_major_vertex`: major 10, minor 5, density 40 → longest tooth foot at (±10, 0, 0) ± 1e-9, κ_max = 0.4 ± 1e-9.
  - `teeth_even_in_arc_length`: on the ellipse, neighbouring foot distances along the curve differ by < 1 % of `L/n`.
  - `reversed_edge_range_works` (t0 > t1 gives the same teeth set).
  - `large_and_small_longest_tooth` (Review Focus 4): circles r 0.5 and r 5000 → longest tooth `0.15·2πr·scale` exactly (1e-9 relative).
- [ ] **Step 2: Run** `cargo test -p planora-feature --test shape_comb` and confirm it fails.
- [ ] **Step 3: Implement** with the sample rules from Festlegungen.
- [ ] **Step 4: Run** and confirm it passes, then fmt and clippy.
- [ ] **Step 5: Commit** `Isokurven Task 3: Kammstellen`.

### Task 4: Analysemodell (`planora-feature`)

**Files:**
- Modify: `crates/planora-feature/src/analyses.rs` (after `MinRadiusDef` L270–305; `AnalysisKind` L400–408; accessors near L485; `check_analyses` L627–650; add/edit next to `add_min_radius` L881–916), `crates/planora-feature/src/lib.rs`
- Modify (new match arms only): `crates/planora-app/src/undo_labels.rs` (L163–254), `history.rs` (L356–362), `properties.rs` (L138, no-op arm), `section_analysis.rs` (L158–164 and L347 ff., `None`), `browser.rs` (`AnalysisRow` L2695–2716 with `Isocurve`, `CurvatureComb`; hints `tree-iso-hint`, `tree-comb-hint`; glyph comes in Tasks 8/9, until then the curvature glyph)
- Modify: `de.ftl`, `en.ftl` (names, undo texts, tree hints)
- Test: `crates/planora-feature/tests/isocurve_model.rs`

**Interfaces:**
- Consumes: `IsoUv` (Task 2), `CombSettings`.
- Produces:
  - `pub type CombDef = planora_sketch::comb::CombSettings;` (same fields, ranges and defaults as the spec's `CombDef { density, scale }`).
  - `pub enum SurfaceTarget { Body(BodyKey), Face(FaceRef) }`, `Clone, Debug, PartialEq`.
  - `pub struct IsocurveDef { pub targets: Vec<SurfaceTarget>, pub uv: IsoUv, pub count: u8, pub comb: Option<CombDef> }`, `new(targets)` (Both, 5, None, duplicates removed in order) and `is_valid()` (count 1–20, comb valid, ≤ `MAX_ANALYSIS_BODIES` body targets, ≤ 1000 face targets).
  - `impl IsocurveDef { pub fn params(&self) -> IsoParams }`.
  - `pub struct CombAnalysisDef { pub edges: Vec<EdgeRef>, pub comb: CombDef }`, `new(edges)` (comb default) and `is_valid()` (≤ 1000 edges, comb valid).
  - Constants `ISO_COUNT_MIN: u8 = 1`, `ISO_COUNT_MAX: u8 = 20`, `ISO_COUNT_DEFAULT: u8 = 5`, `MAX_ANALYSIS_FACES = 1000`, `MAX_ANALYSIS_EDGES = 1000`.
  - `AnalysisKind::Isocurve(IsocurveDef)`, `AnalysisKind::CurvatureComb(CombAnalysisDef)`; not part of `SurfaceRef`.
  - `Analysis::isocurve() -> Option<&IsocurveDef>`, `Analysis::curvature_comb() -> Option<&CombAnalysisDef>`.
  - `Document::add_isocurve(&mut self, IsocurveDef) -> u32`, `edit_isocurve(&mut self, u32, IsocurveDef)`, `add_curvature_comb(&mut self, CombAnalysisDef) -> u32`, `edit_curvature_comb(&mut self, u32, CombAnalysisDef)`, same pattern as `add_min_radius`.

- [ ] **Step 1: Write the failing tests:**
  - `iso_defaults` (Both, 5, comb None) and `comb_defaults` (20, 1.0).
  - `iso_validity_bounds`: count 0 and 21 bad, 1 and 20 ok; comb density 1/101 bad, scale 0.009/100.1/NaN bad; 1001 face targets bad, 1000 ok.
  - `comb_validity_bounds`: 1001 edges bad.
  - `duplicate_targets_removed`.
  - `add_names_and_ids` („Isokurven1“, „Krümmungskamm2“ with the shared counter).
  - `edit_same_is_noop` and `edit_other_kind_is_noop`.
  - `check_analyses_rejects_invalid_isocurve`.
- [ ] **Step 2: Run** `cargo test -p planora-feature --test isocurve_model` and confirm it fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** and confirm it passes. fmt and clippy for `planora-feature` and `planora-app`, plus `cargo check --workspace --all-targets`.
- [ ] **Step 5: Commit** `Isokurven Task 4: Analysemodell`.

### Task 5: Dateiformat 34 (`planora-project`)

**Files:**
- Modify: `crates/planora-project/src/format.rs` (DTOs after `MinimalradiusDto` L564–579; `de_*` next to L233–251; lists in `MaterialienDto` after L340)
- Modify: `crates/planora-project/src/convert.rs` (`FORMAT_VERSION` L71; `format_with` L128 ff.; `*_to` next to `min_radius_to` L3392; `*_from` next to `draft_from` L3467; `materials_from` L3663–3760 with `heads` L3738; older-format check after L5882)
- Modify: the 23 test files with `assert_eq!(FORMAT_VERSION, 32)` → 34 (after the merge with master: 33 → 34) (find with grep)
- Test: `crates/planora-project/tests/format_33.rs` (template `format_32.rs`)

**Interfaces:**
- Consumes: Task 4 types.
- Produces DTOs:
  - `ZielDto`, externally tagged lowercase: `{"koerper":[f, i]}` or `{"flaeche": FaceRefDto}`.
  - `IsoTypDto { Uv, U, V }` serialised `"uv"|"u"|"v"`.
  - `KammDto { dichte: u32, massstab: f64 }`.
  - `IsokurvenDto { kennung, name, aus, ziele: Vec<ZielDto>, typ, anzahl: u32, kamm: Option<KammDto> }` (`kamm` skipped when `None`, `aus` as in the other DTOs).
  - `KruemmungskammDto { kennung, name, aus, kanten: Vec<EdgeRefDto>, dichte, massstab }`.
  - Lists `MaterialienDto.isokurven` and `.kruemmungskaemme`, skipped when empty, `de_bounded` with `MAX_FILE_ANALYSES`.
- Produces texts: `proj-l-material-isocurves`, `proj-l-material-combs`.

- [ ] **Step 1: Write the failing tests:**
  - `newest_format_is_33`;
  - `isocurve_bumps_to_33`, `comb_bumps_to_33`;
  - `format_32_file_writes_byte_identical`;
  - `format_33_roundtrip_both_kinds` (body and face targets, Typ U, comb on and off, `aus`);
  - `invalid_ranges_are_dropped`: anzahl 0 / 21, dichte 1, massstab 0 → the file loads, the bad entry is missing, the valid ones stay;
  - `unknown_typ_is_an_error`;
  - `duplicate_ids_across_lists_rejected`;
  - `too_many_analyses_counts_new_lists`;
  - `format_32_file_with_new_kinds_is_rejected` (`proj-since-format` with 34).
- [ ] **Step 2: Run** `cargo test -p planora-project --test format_33` and confirm it fails.
- [ ] **Step 3: Implement.**
  - `FORMAT_VERSION = 33`; rule `isocurve or comb → 33` at the top of `format_with`, with doc comment.
  - Range-invalid entries (`!def.is_valid()` or name too long) are dropped with `crate::protokoll::warn("Dropped invalid isocurve analysis …")` (English); structural errors (id, duplicates, totals, body index, unknown enum) stay `ProjectError::corrupt`. This is the spec's rule for the new lists only; the older lists keep their behaviour.
  - `heads` grows to 9, the total and the duplicate check include both lists.
- [ ] **Step 4: Run all of** `cargo test -p planora-project` and confirm it passes, then fmt and clippy.
- [ ] **Step 5: Commit** `Isokurven Task 5: Dateiformat 34`.

### Task 6: Isokurven im Hintergrund (`planora-app`)

**Files:**
- Create: `crates/planora-app/src/isocurve_cache.rs` (template `min_radius_cache.rs` L1–283)
- Create: `crates/planora-app/src/shape_targets.rs` (target resolution)
- Modify: `crates/planora-app/src/state.rs` (fields next to `min_radius_preview`/`min_radius_cache` L493–502 and init L1262–1289), `crates/planora-app/src/lib.rs`, `crates/planora-app/src/viewport.rs` (call `update` next to `min_radius_cache::update`, L1290)
- Test: `crates/planora-app/tests/isocurve_cache.rs`

**Interfaces:**
- Consumes: `face_isocurves`, `IsoParams`, `FaceIso` (Tasks 2/3), `IsocurveDef`, `CombAnalysisDef` (Task 4).
- Produces:
  - `pub struct IsoPreview { pub editing: Option<u32>, pub def: IsocurveDef }`, `pub struct CombPreview { pub editing: Option<u32>, pub def: CombAnalysisDef }` (in `shape_targets.rs`); `state.iso_preview`, `state.comb_preview`.
  - `pub struct Resolved<T> { pub items: Vec<T>, pub missing: usize }`.
  - `pub fn resolve_iso(state: &AppState, def: &IsocurveDef) -> Resolved<(usize, Id<Face>)>`, `pub fn resolve_comb(state: &AppState, def: &CombAnalysisDef) -> Resolved<(usize, Id<Edge>)>` (rules in Festlegungen).
  - `pub fn visible_iso(state: &AppState) -> Vec<(Owner, &IsocurveDef)>` (visible analyses, the edited one replaced by the preview, plus a new preview), same for `visible_comb`. `Owner` from `zebra.rs` L38.
  - `pub struct IsoCache { pub started: u32, pub generation: u64, pub delay: Duration, pub fail_faces: bool, .. }` in `state.iso_cache`.
  - `pub fn update(state: &mut AppState) -> bool` (busy), `pub fn settle(state: &mut AppState)`.
  - `pub fn face_result(state: &AppState, key: BodyKey, face: Id<Face>, p: IsoParams) -> Option<Arc<FaceIso>>`.

- [ ] **Step 1: Write the failing tests:**
  - `visible_analysis_starts_one_job_per_body` (two cylinders → `started == 2`, results after `settle`).
  - `hidden_analysis_starts_nothing`.
  - `count_change_recomputes_only_affected_faces` (Review Focus 5): two analyses on two bodies; edit the count of one → exactly one new job, the other body's results untouched.
  - `scale_change_starts_no_job` (Review Focus 5).
  - `hidden_body_and_back_needs_no_job` (Review Focus 2).
  - `new_revision_drops_and_recomputes`.
  - `dropped_request_cancels_job` (with `delay`).
  - `failing_face_is_skipped_and_logged` (`fail_faces`: one face fails, the others are there; the log has one English warning).
  - `face_target_of_selected_body_is_skipped` and `unresolved_face_counts_missing`.
  - `mesh_body_is_skipped`.
- [ ] **Step 2: Run** `cargo test -p planora-app --test isocurve_cache` and confirm it fails.
- [ ] **Step 3: Implement.**
  - The job runs on a clone of the `Solid`, loops over its requests, calls `face_isocurves` per face inside `std::panic::catch_unwind`, and checks `p.is_cancelled()` per face.
  - A failed face is stored as failed (no retry until the next revision), with `crate::diag::warn` naming body, face and revision.
  - `generation` increases whenever results are added or dropped.
- [ ] **Step 4: Run** and confirm it passes, then fmt and clippy for `planora-app`.
- [ ] **Step 5: Commit** `Isokurven Task 6: Isokurven im Hintergrund`.

### Task 7: Linien und Kämme zeichnen (`planora-app`)

**Files:**
- Create: `crates/planora-app/src/shape_view.rs`
- Modify: `crates/planora-app/src/theme.rs` (constants, L796), `crates/planora-app/src/viewport.rs` (`shape_view::sync(state)` after the cache update; `shape_view::strokes(state, &view, &mut strokes)` after `section_contour_strokes`, L1310), `crates/planora-app/src/browser.rs` (`analysis_row_hint` L2722–2800 arms for both kinds), `crates/planora-app/src/state.rs` (`shape_memo`)
- Test: `crates/planora-app/tests/shape_view.rs`

**Interfaces:**
- Consumes: Task 1 (`comb_drawing`), Task 3 (`edge_comb_piece`), Task 6.
- Produces:
  - `pub struct ShapeDrawn { pub u_lines: Vec<Vec<DVec3>>, pub v_lines: Vec<Vec<DVec3>>, pub closed_u: Vec<bool>, pub closed_v: Vec<bool>, pub comb: CombDrawing }`.
  - `pub fn sync(state: &mut AppState)`: rebuilds the entry of each visible analysis in `state.shape_memo: HashMap<Owner, ShapeMemoEntry>` (private: its key plus `Arc<ShapeDrawn>` and the `Resolved` counts) only when the key changes; entries of no longer visible owners are dropped. Iso key `(bodies_revision, iso_cache.generation, def)`; comb key `(bodies_revision, def)` (edge combs computed here on the UI thread).
  - `pub fn drawn(state: &AppState, owner: Owner) -> Option<Arc<ShapeDrawn>>`.
  - `pub fn strokes(state: &AppState, view: &StrokeView, out: &mut Vec<StrokeVertex>)` with colours and widths from Festlegungen.
  - `pub fn has_warning(state: &AppState, id: u32) -> bool` (`missing > 0`) and `pub fn row_hint(state, id) -> String` (`analysis-target-missing`).

- [ ] **Step 1: Write the failing tests:**
  - `cylinder_iso_draws_u_green_v_orange`: stroke vertices exist in `#3CC864` and `#F0B43C` (`stroke_rgba`), widths 1.5·ppp.
  - `comb_on_draws_teeth_and_hull`: teeth width 1·ppp, hull 1.5·ppp, comb colour = `sketch_colors(dark).comb`.
  - `teeth_not_rebuilt_per_frame`: two `sync` calls without change keep the same `Arc` (`Arc::ptr_eq`); changing Maßstab gives a new one.
  - `edge_comb_circle_r5_longest_tooth`: edge comb on a cylinder r 5 top edge → longest tooth `0.15·10π`.
  - `two_analyses_same_face_both_drawn`.
  - `zebra_and_isocurves_coexist`: a zebra on the same body keeps its slot in `zebra::sync`'s draw, and the strokes are there.
  - `lost_face_skipped_others_drawn_and_row_warns` (Review Focus 1): rollback removes one target face → its lines are gone, others remain, `has_warning` true with „Ziel nicht gefunden“; with no target left nothing is drawn and no panic.
  - `hidden_body_draws_nothing` (Review Focus 2).
- [ ] **Step 2: Run** `cargo test -p planora-app --test shape_view` and confirm it fails.
- [ ] **Step 3: Implement.** A piece's `closed` flag closes its stroke path (first point appended).
- [ ] **Step 4: Run** and confirm it passes, then fmt and clippy.
- [ ] **Step 5: Commit** `Isokurven Task 7: Linien und Kämme zeichnen`.

### Task 8: Fenster „Isokurvenanalyse“

**Files:**
- Create: `crates/planora-app/src/iso_dialog.rs` (template `min_radius_dialog.rs`)
- Modify:
  - `keymap/defaults.rs` (L193), `commands.rs` (next to L240), the `app.rs` Prüfen menu (after the Minimalradius entry, L2933–2947), `inspect_windows.rs` (`InspectWindow::Isocurve`, L20–28);
  - `workspace.rs`, `viewport.rs` (pick input and hover outline like min radius), `browser.rs` (glyph, edit request in `Action::EditAnalysis` L3152, body click while the window is open);
  - `detach/place.rs` (`"isocurves"`), `state.rs` (`iso_pick`, `iso_edit_request`), `de.ftl`, `en.ftl`.
- Test: `crates/planora-app/tests/iso_dialog.rs`

**Interfaces:**
- Consumes: Tasks 4, 6, 7.
- Produces:
  - `IsoDialog { def: IsocurveDef, comb_form: CombDef, editing: Option<u32> }`. `comb_form` keeps Dichte and Maßstab while Krümmungskämme is off; `def.comb` is `Some(comb_form)` exactly when the switch is on.
  - `pub fn add_target(state: &AppState, def: &mut IsocurveDef, t: SurfaceTarget) -> Result<(), String>` (dedupe rules from Festlegungen; error texts `iso-mesh-only`, `iso-too-many-faces`).
  - `open`, `open_edit`, `close`, `show_in_ws`, `pick_input`, `pick_outlines`, `paint_row_glyph`, as in `min_radius_dialog.rs`.
- Window texts:
  - `iso-targets` „Körper/Flächen“ / "Bodies/Faces";
  - `iso-pick-targets` „Fläche anklicken; Doppelklick oder Klick im Browser wählt den ganzen Körper.“ / "Click a face; double-click or click in the browser selects the whole body.";
  - `iso-face-of` „Fläche von { $body }“ / "Face of { $body }";
  - `iso-type` „Typ“ / "Type"; `iso-uv` „U und V“ / "U and V"; `iso-u` „U“; `iso-v` „V“;
  - `iso-count` „Isokurven“ / "Isocurves"; `iso-combs` „Krümmungskämme“ / "Curvature Combs";
  - `iso-too-many-faces` „Höchstens 1000 Flächen“ / "At most 1000 faces";
  - plus the existing `sketch-comb-density`, `sketch-comb-scale`, `analysis-remove`, `analysis-ok`;
  - `iso-gone` „Die Isokurvenanalyse gibt es nicht mehr; die Eingaben wurden verworfen.“ / "The isocurve analysis no longer exists; the changes were discarded."

- [ ] **Step 1: Write the failing tests:**
  - `menu_and_action_open_window`;
  - `defaults_shown` (U und V, 5, Krümmungskämme off; Dichte 20 and Maßstab 1 once switched on);
  - `count_clamped_1_to_20`, `density_and_scale_clamped`;
  - `click_face_adds_face_double_click_adds_body`;
  - `body_replaces_its_faces_and_face_of_selected_body_ignored` (Review Focus 3);
  - `browser_body_click_adds_body`;
  - `mesh_body_rejected_with_status`;
  - `list_shows_face_of_body_and_remove_works` („Fläche von Kegel 1“ / „Kegel 1“);
  - `ok_disabled_without_target`;
  - `preview_follows_inputs_and_cancel_leaves_nothing` (no undo step, preview gone);
  - `ok_is_one_undo_step` (label `undo-iso-add`), `edit_replaces_in_one_step` (`undo-iso-edit`);
  - `comb_toggle_keeps_values`;
  - `edited_analysis_gone_closes_with_message`;
  - `command_has_no_default_key_and_a_dock_key`, `shortcut_assignable_in_settings`; `dialog_dock_keys` stays green.
- [ ] **Step 2: Run** `cargo test -p planora-app --test iso_dialog` and confirm it fails.
- [ ] **Step 3: Implement.** Field order as in the spec; count as `DragValue` 1–20; double click via `response.double_clicked()`.
- [ ] **Step 4: Run** and confirm it passes, then fmt and clippy.
- [ ] **Step 5: Commit** `Isokurven Task 8: Fenster Isokurvenanalyse`.

### Task 9: Fenster „Krümmungskammanalyse“

**Files:**
- Create: `crates/planora-app/src/comb_dialog.rs`
- Modify: the same wiring as Task 8, with `InspectWindow::CurvatureComb`, dock key `"curvature_comb"`, menu entry after „Isokurvenanalyse …“, `state.comb_pick`, `state.comb_edit_request`.
- Test: `crates/planora-app/tests/comb_dialog.rs`

**Interfaces:**
- Consumes: Tasks 4, 6, 7.
- Produces: `CombDialog { def: CombAnalysisDef, editing: Option<u32> }`, edge pick with `PickFilter { edges: true, ..}` and `EdgeRef::from_edge`, plus `open`, `open_edit`, `close`, `show_in_ws`, `pick_input`, `pick_outlines`, `paint_row_glyph`.
- Texts: `comb-edges` „Kanten“ / "Edges"; `comb-pick-edges` „Körperkanten anklicken.“ / "Click body edges."; `comb-too-many-edges` „Höchstens 1000 Kanten“ / "At most 1000 edges"; `comb-gone` like `iso-gone`.

- [ ] **Step 1: Write the failing tests:**
  - `menu_and_action_open_window`;
  - `defaults_shown` (20, 1);
  - `click_edge_toggles`;
  - `edge_limit_1000`;
  - `ok_disabled_without_edge`;
  - `ok_is_one_undo_step`, `cancel_leaves_nothing`;
  - `lost_edge_keeps_others` (rollback removes one edge → the others still draw, row warns);
  - `command_has_no_default_key_and_a_dock_key`.
- [ ] **Step 2: Run** `cargo test -p planora-app --test comb_dialog` and confirm it fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** and confirm it passes, then fmt and clippy.
- [ ] **Step 5: Commit** `Isokurven Task 9: Fenster Krümmungskammanalyse`.

### Task 10: Tiefenkarten aus 10g: ein Netz, Freigabe, neuer Versuch

**Files:**
- Modify: `crates/planora-render/src/access_map.rs` (`AccessLayerInput` L34–38, `encode` L262–333)
- Modify: `crates/planora-render/src/gpu.rs` (`access_failed_key` L423/L854, `update_access` L912–981, `GpuScene` L361/L431, unit tests L1567 ff.)
- Modify: `crates/planora-app/src/access_layers.rs` (`layer_input` L186; „Beide“ builds it once), `crates/planora-app/src/app.rs` (`logic` L3574: call the release; repaint after 5 s while an accessibility analysis is drawn)
- Test: `crates/planora-render/src/gpu.rs` (`mod tests`), `crates/planora-render/tests/access_gpu.rs`, `crates/planora-app/tests/access_layers.rs`

**Interfaces:**
- Produces:
  - `pub fn mesh_groups(maps: &AccessMaps) -> Vec<usize>`: per layer the index of the first layer with the same mesh `Arc`.
  - `pub const ACCESS_RETRY_AFTER: Duration`, `pub struct AccessFailure { pub key: u64, pub at: Instant, pub retried: bool }`, `pub enum AccessAttempt { Try, Retry, Skip }`, `pub fn access_attempt(failed: Option<&AccessFailure>, key: u64, now: Instant) -> AccessAttempt`.
  - `impl GpuScene { pub fn release_access(render_state: &egui_wgpu::RenderState) }`.
  - App: `pub fn access_release_due(prev: (usize, bool), now: (usize, bool)) -> bool` (`(active tab, 3D work area shown)`; true iff the previous frame showed 3D and the tab changed or 3D is no longer shown).

- [ ] **Step 1: Write the failing tests:**
  - `both_sides_share_one_mesh` (app): the two layers of „Beide“ have `Arc::ptr_eq` positions and indices.
  - `shared_mesh_grouped_once`: `mesh_groups` gives `[0, 0]` for shared and `[0, 1]` for separate meshes.
  - `both_renders_like_two_uploads` (GPU, `access_gpu.rs`): the uniform and the depth maps equal the old two-upload result.
  - `oom_retries_once_after_5s`: `Try` without failure; `Skip` at 4.9 s; `Retry` at 5.0 s; after the retry is marked, `Skip` forever; a new key → `Try`.
  - `texture_released_without_maps` (`access_step(Some(2), Some(k), None) == Release`, kept as a pin).
  - `release_on_tab_switch_or_leaving_3d` for `access_release_due`.
- [ ] **Step 2: Run** `cargo test -p planora-render` and `cargo test -p planora-app --test access_layers` and confirm they fail.
- [ ] **Step 3: Implement.** A retry runs the normal `Render { create: true }` path; on a second failure keep `retried = true`. The repaint request uses `ctx.request_repaint_after(ACCESS_RETRY_AFTER)`, not a per-frame retry.
- [ ] **Step 4: Run** and confirm they pass, then fmt and clippy for `planora-render` and `planora-app`.
- [ ] **Step 5: Commit** `Isokurven Task 10: Tiefenkarten aus 10g`.

### Task 11: Gemeinsamer Dialogteil aus 10g

**Files:**
- Create: `crates/planora-app/src/pull_dialog.rs`
- Modify: `crates/planora-app/src/draft_dialog.rs` (628 lines), `crates/planora-app/src/access_dialog.rs` (491 lines)
- Test: the existing `crates/planora-app/tests/draft_dialog.rs` and `access_dialog.rs`, unchanged

**Interfaces:**
- Consumes: `pull_pick`, `pull_arrow`, `inspect_windows`.
- Produces: shared pieces for the body list, the direction field with arrow, the opacity row and the OK/Abbrechen flow (`open_with`, `close`, gone check). The split is left to the implementer (spec); both dialogs keep their public functions.

- [ ] **Step 1: Run** `cargo test -p planora-app --test draft_dialog --test access_dialog` and record the green baseline.
- [ ] **Step 2: Move** the duplicated parts into `pull_dialog.rs`.
- [ ] **Step 3: Run** the same tests (all green, no test changed), then fmt and clippy. `git diff --stat` shows fewer lines in the two dialogs than before.
- [ ] **Step 4: Commit** `Isokurven Task 11: Gemeinsamer Dialogteil Entformung`.

### Task 12: Doku

**Files:**
- Modify: `CHANGELOG.md`, `README.md`, `README.en.md` (feature list next to the 10g entries, L83; Ubuntu stays named), `docs/funktionen.md` (table of contents L25–26 and new sections after „Zugänglichkeit“), `docs/superpowers/offene-punkte.md` (new section „## Isokurven (10h) (2026-12-09, Zweig feature/isokurven)“ after the 10g section, L4261).
- The entries in `offene-punkte.md`:
  - format 34;
  - defaults (5, 20, 1), colours and tooth direction are own choices, not confirmed by Fusion;
  - clipping reuses the sketch isoparametric code instead of the spec's sampling recipe;
  - no minimum pixel length of the teeth (unlike the sketch comb);
  - invalid entries of the two new lists are dropped with a log warning, the older lists still fail the load;
  - no plugin access;
  - the 10g leftovers 1–4 are done (move the 10g bullet „Textur bleibt bei nicht gezeichneter 3D-Ansicht“ to done).

- [ ] **Step 1: Write the texts** in simple language, in the style of the 10g entries.
- [ ] **Step 2: Check:** `git diff --stat`.
- [ ] **Step 3: Commit** `Isokurven Task 12: Doku`.

## Selbstprüfung

**Spec coverage**
- Isokurven inputs, positions, clipping, poles: Tasks 2, 8.
- Comb on isocurves and edges, normalisation per analysis, no pixel minimum, cached teeth: Tasks 1, 3, 7.
- Model, names, undo, browser rows, double click to edit: Tasks 4, 7, 8, 9.
- Unresolvable targets, warning icon: Tasks 6, 7, 9.
- Format 34, byte-identical old files, dropped invalid entries: Task 5.
- Background jobs, cancel per face, only affected faces recomputed, failed face logged: Task 6.
- Strokes with depth test, colours, widths, hidden bodies, several analyses per face, coexistence with surface analyses: Task 7.
- Mesh bodies rejected: Tasks 6, 8.
- 10g leftovers 1, 3, 4: Task 10; 2: Task 11.
- Non-goals and docs: Task 12.

**Type names:** `IsoUv`, `IsoParams`, `IsoPiece`, `FaceIso`, `IsoError`, `CombPiece`, `CombDrawing`, `CombDef`, `SurfaceTarget`, `IsocurveDef`, `CombAnalysisDef`, `IsoPreview`, `CombPreview`, `Resolved`, `IsoCache`, `ShapeDrawn`, `AccessFailure`, `AccessAttempt` are used the same way in all tasks. `IsoDirection` is the existing type from `isoparametric.rs`.

**Order:** 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12. Task 5 depends only on 4; Tasks 10 and 11 are independent of 1–9 and may run earlier.
