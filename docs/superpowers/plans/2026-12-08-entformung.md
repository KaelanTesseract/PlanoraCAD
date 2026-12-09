# Entformschräge und Zugänglichkeit (10g) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two new Fusion analyses under „Prüfen“ in PlanoraCAD:
- **Entformschräge** colours each pixel by its draft angle to a pull direction.
- **Zugänglichkeit** colours each pixel by whether it can be reached from a direction. The test runs against a GPU depth map.

**Architecture:**
- **Model:** a shared direction reference (`DirectionRef`, `PullDirection`) plus two new `AnalysisKind`s in `planora-feature`, stored as file format 32 in `planora-project`.
- **Draft rendering:** a new mode 5 in the existing analysis pipeline. It uses the exact normal per pixel from 10e (`face_normal`).
- **Accessibility rendering:** mode 6 reads a depth texture array with up to 4 layers. A separate orthographic depth pass draws only the selected visible bodies into it.
- **App:** extends the 10e/10f assignment in `zebra.rs` and adds two windows. They are built like `curvature_map_dialog.rs`, plus a direction field and a direction arrow.

**Tech Stack:** Rust, wgpu/WGSL, egui. No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-08-entformung-design.md`. 10f basis: `docs/superpowers/plans/2026-12-07-kruemmung.md`, `docs/superpowers/specs/2026-12-07-kruemmung-design.md`.

## Global Constraints

**Texts and comments**
- Texts only via `tr!`/`msg!`, with keys in `crates/planora-i18n/languages/de.ftl` and `en.ftl`. The existing tests `render_speaks_english`, `kernel_speaks_english` and `no_german_literals_in_code` must stay green.
- Comments in German. Log and assert texts in English.

**Actions, windows and names**
- Actions:
  - `Action::DraftAnalysis`, key `"pruefen.entformschraege"`, label `action-draft-analysis`, no default key.
  - `Action::AccessibilityAnalysis`, key `"pruefen.zugaenglichkeit"`, label `action-accessibility-analysis`, no default key.
- Menu texts:
  - `menu-inspect-draft` = „Entformschräge …“ / "Draft Analysis…".
  - `menu-inspect-accessibility` = „Zugänglichkeit …“ / "Accessibility Analysis…".
- Window titles:
  - `draft-title` = „Entformschräge“ / "Draft Analysis".
  - `access-title` = „Zugänglichkeit“ / "Accessibility Analysis".
- Dock keys `"draft"` and `"accessibility"`. Both go into `detach/place.rs` `DIALOG_KEYS`.
- Names:
  - `analysis-draft-name` = `Entformschräge{ $n }` / `DraftAnalysis{ $n }`.
  - `analysis-access-name` = `Zugänglichkeit{ $n }` / `Accessibility{ $n }`.

**Defaults (Spec)**
- Draft:
  - Start −2°, Stopp +2°.
  - Toleranzzone off. When switched on: Start −3°, Stopp +3°.
  - Opacity 100. Hohe Qualität off.
- Accessibility: „Richtung 1“, opacity 100.

**Angle limits (Spec)**
- −90 ≤ Start ≤ 0 ≤ Stopp ≤ 90.
- −90 ≤ Toleranz-Start ≤ Start.
- Stopp ≤ Toleranz-Stopp ≤ 90.
- Angles are always in degrees, regardless of the document unit.
- The tolerance values are stored even when the Toleranzzone is off.

**Direction sign (Spec)**
- Planar body face: the outward normal (`plane_of_face`, which already respects `same_sense`).
- Construction or origin plane: the `Frame.z` of `resolve_plane_base`.
- Cylinder or cone: the `frame.z` of the kernel surface, never flipped.
- Straight edge: start → end.
- `StdAxis`: +X, +Y or +Z.
- `flip` negates the result.

**Accessibility**
- At most `MAX_ACCESS_LAYERS = 4` depth maps at the same time.
- Map size `min(4096, max_texture_dimension_2d)`.
- Only selected bodies that are currently visible go into the map. The section analysis does not affect the map.
- Layers are reassigned every frame, newest analysis first.
- „Beide“ needs 2 layers. With fewer free layers it stays completely grey.
- Every accessibility analysis without a layer is grey and gets the row hint `access-too-many` = „Zu viele Zugänglichkeitsanalysen sichtbar“ / "Too many accessibility analyses visible".

**Shared rules (as 10e/10f)**
- At most 32 analyses drawn together (`MAX_ANALYSIS_SLOTS`). A body in several analyses shows the newest one.
- No colouring in drawings, exports or thumbnails.
- Format 31 becomes 32.
  - Old files are written byte-identical.
  - Format 32 is written only if a draft or accessibility analysis exists.
- A missing direction or no remaining body makes the row red with a warning icon, and nothing is coloured.
- Plugin API 1.0 stays unchanged.

**GL fallback (`exact == false`)**
- Draft uses the stub normal (mesh normal).
- Accessibility uses the interpolated world position and mesh normal.
- Both still work, so there is no "unsupported" notice for these two windows.

**Tests**
- GPU tests really run on Windows. They are skipped only with `PLANORA_NO_GPU=1` (`analysis_common::gpu()`).
- No randomness.
- Colour tests use 5e-3 absolute tolerance and sample at least 0.01° away from zone edges, except the explicit edge tests.

**Build and checks (Windows)**
- Every run uses `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`.
- Per crate:
  - `cargo fmt -p <crate> -- --check` (never `cargo fmt --all`);
  - `cargo clippy -p <crate> --all-targets -- -D warnings`;
  - `cargo test -p <crate>`.
- Changed shared types additionally need `cargo check --workspace --all-targets`.

**Files and commits**
- Files are CRLF via `core.autocrlf`. Do not change line endings. Never commit `.update-test`.
- Commits:
  - Author `Dennis Guse <info@dennis-guse.de>`.
  - German message `Entformung Task N: …`.
  - Last line exactly `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

**Not a task:** the final hand test, the full Windows and WSL runs and the WSL cleanup are done by the controller.

## Festlegungen dieses Plans

**Modes in `AnalysisParams.mode.x`:** `ANALYSIS_DRAFT = 5.0`, `ANALYSIS_ACCESS = 6.0`.

**Draft params (`AnalysisParams::draft(&DraftLook)`)**
- `mode = [5, Toleranz 0/1, 0, Deckkraft]`
- `flags = [hohe Qualität 0/1, 0, 0, 0]`
- `eye = [Start, Stopp, Toleranz-Start, Toleranz-Stopp]` in degrees. With the Toleranzzone off, the tolerance fields carry Start and Stopp.
- `right = [d.x, d.y, d.z, 0]` (unit vector, flip already applied).

**Access params (`AnalysisParams::access(&AccessLook)`)**
- `mode = [6, Ebene A, Ebene B, Deckkraft]`. A layer is 0..3, and −1 means none.
- A = −1 and B = −1 means grey (no layer).
- For „Richtung 1“, A is the layer of +d and B = −1.
- For „Richtung 2 (umgekehrt)“, A is the layer of −d.
- For „Beide“, A is +d and B is −d. The pixel is green if either layer reaches it.

**Draft colour:** `α = degrees(asin(clamp(dot(n, d), -1, 1)))`. Zones as in the spec. Within a zone, linear interpolation over `t ∈ [0,1]` from colour 1 to colour 2:

| Zone | t = 0 at | Colour 1 | t = 1 at | Colour 2 |
|---|---|---|---|---|
| Grün | Toleranz-Stopp | `[0.55, 0.85, 0.45]` | +90 | `[0.10, 0.55, 0.15]` |
| Gelb | Stopp | `[1.00, 0.90, 0.20]` | Toleranz-Stopp | `[0.80, 0.80, 0.10]` |
| Rot (both halves) | 0 | `[0.65, 0.05, 0.05]` | Start or Stopp | `[0.95, 0.35, 0.30]` |
| Türkis | Start | `[0.25, 0.90, 0.95]` | Toleranz-Start | `[0.10, 0.70, 0.85]` |
| Blau | Toleranz-Start | `[0.45, 0.60, 0.95]` | −90 | `[0.10, 0.20, 0.70]` |

- A zone with zero width uses colour 1.
- With the Toleranzzone off, there is no yellow or cyan zone, and Grün and Blau start at Stopp and Start.
- Edge assignment:
  - α ≥ Stopp is no longer red; α ≤ Start likewise.
  - α ≥ Toleranz-Stopp is green; α ≤ Toleranz-Start is blue.
- Final colour: `lit` and opacity mixing as for curvature (`ANALYSIS_LIGHT`).
- Hohe Qualität uses `SUBSAMPLE_OFFSETS` as in 10f.

**Access colours:** reachable `[0.15, 0.70, 0.20]`, hidden `[0.85, 0.12, 0.12]`, grey `[0.5, 0.5, 0.5]`. Lit and opacity as above.

**Depth map geometry, per layer with direction d (tool comes from the +d side)**
- **Basis:** `right = normalize(any_orthogonal(d))`, `up = d × right`.
- **Projection bounds:** taken from all vertices of the occluding bodies.
  - `x = p·right`, `y = p·up`, `s = p·d`.
  - The xy rectangle grows by `ACCESS_MAP_MARGIN = 0.02` of its larger edge plus 2 texels on each side, and is made square (larger edge).
  - The s range gets 1 % margin, at least 1e-3 mm.
- **Depth value:** `z = (s_max − s) / (s_max − s_min)`. The pipeline uses depth compare `Less`, cleared to 1.0, format `Depth32Float`, no culling.
- **Texel size (world):** `texel = edge / size`.
- **Pixel test (`access_visible(world, n, layer) -> bool` in `access.wgsl`):**
  - `q = world + n · ACCESS_NORMAL_OFFSET_TEXELS · texel`, with `ACCESS_NORMAL_OFFSET_TEXELS = 1.5`.
  - Map q to (u, v, z_q).
  - Outside [0,1]² counts as reachable.
  - Reachable iff `z_q ≤ map(u,v) + ACCESS_DEPTH_BIAS_TEXELS · texel / (s_max − s_min)`, with `ACCESS_DEPTH_BIAS_TEXELS = 1.0`.
  - The read uses `textureLoad` on the nearest texel, without a comparison sampler.

**Bindings:** group 1 gains, always (exact or not):
- binding 4 `texture_depth_2d_array`;
- binding 5 uniform `AccessMaps { view_proj: array<mat4x4<f32>, 4>, scale: array<vec4<f32>, 4> }`, where `scale = [texel, s_max − s_min, 0, 0]`.

Without accessibility analyses, a 1×1×1 dummy texture is bound. The real texture (size × size × 4) is created only while at least one accessibility analysis is drawn, and released when the last one goes.

**Map rebuild key:** `(geometry_version, sorted (Owner, direction, sides, visible body list) of all layers)`. Camera changes do not trigger a rebuild.

**GL fallback:** in mode 6, `surface_stub` gives `normalize(fallback)` as the normal and the interpolated position as `world`. No special case is needed.

**Direction picking**
- Allowed are `PickFilter { planes, edges, faces }` (no sketch elements).
- A click on a curved edge, a sphere, a torus or a NURBS face is rejected. The status line then shows `pull-direction-bad` = „Als Richtung gehen gerade Kanten, ebene, zylindrische oder kegelige Flächen, Ebenen und Achsen.“ / "Use a straight edge, a planar, cylindrical or conical face, a plane or an axis as direction."
- Origin axes come from the browser's origin folder, as in the plane window.

**Direction arrow:** starts at the centre of the bounding box of the selected bodies, 70 px long (`ARROW_PX` from `plane_grip.rs`). Draft shows one arrow; accessibility shows one per active side.

**`has_warning`** also becomes true when `resolve_direction` fails.

## Review Focus

1. **Direction reference lost** (the face is deleted, rolled back, or no longer planar after a change): the row is red, nothing is coloured, there is no panic, and the edit window opens with an empty direction field and OK disabled. → Test in Task 1 and Task 8.
2. **An analysed body is hidden with the eye** while an accessibility analysis is visible: the map is rebuilt, the body no longer occludes, and the other body turns green. → Test in Task 7.
3. **„Beide“ with only one free layer:** completely grey plus hint. After another analysis is deleted, it is coloured again. → Test in Task 7.
4. **Very small (2 mm) and very large (5000 mm) part:** no shadow acne on a flat top face perpendicular to d, and no red flicker on vertical walls. → Test in Task 6.
5. **Toleranzzone toggled off and on in the window:** the last tolerance values are kept and saved. Angles at exactly Start or Stopp get the defined zone. → Test in Task 2 and Task 5.

---

### Task 1: Richtungsbezug (`planora-feature`)

**Files:**
- Create: `crates/planora-feature/src/pull_direction.rs`
- Modify: `crates/planora-feature/src/lib.rs` (re-exports)
- Test: `crates/planora-feature/tests/pull_direction.rs`

**Interfaces:**
- Produces:
  - `pub enum DirectionRef { Axis(StdAxis), Plane(PlaneBase), Edge(EdgeRef), Face(FaceRef) }`, with `Clone, Debug, PartialEq`.
  - `pub struct PullDirection { pub reference: DirectionRef, pub flip: bool }`, with `Clone, Debug, PartialEq`.
  - `pub fn resolve_direction(doc: &Document, r: &DirectionRef, solids: &[&Solid], tol: &Tolerance) -> Result<DVec3, FeatureError>`, returning a unit vector.
  - `impl PullDirection { pub fn resolve(&self, doc, solids, tol) -> Result<DVec3, FeatureError> }`, with flip applied.
  - `pub fn direction_kind_ok(solid: &Solid, face: Id<Face>) -> bool` (planar, cylinder or cone), used by the picker.

- [ ] **Step 1: Write the failing tests**
  - `std_axes_point_positive` (X→(1,0,0) …).
  - `origin_plane_gives_normal` (XY → +Z).
  - `top_face_of_box_points_up`.
  - `reversed_planar_face_still_points_outward` (face with `same_sense == false`).
  - `cylinder_and_cone_give_kernel_axis`.
  - `straight_edge_runs_start_to_end`.
  - `flip_negates`.
  - Errors:
    - `curved_edge_is_invalid_input` (`FeatureError::InvalidInput`);
    - `sphere_face_is_invalid_input`;
    - `deleted_face_is_face_not_found`.

  Values are exact (`abs_diff_eq` 1e-12).
- [ ] **Step 2: Run and verify they fail.** Run `cargo test -p planora-feature --test pull_direction`. Expected: does not compile.
- [ ] **Step 3: Implement.**
  - `Plane` goes through `resolve_plane_base(...)?.z`.
  - `Face` goes through `resolve_face`, then:
    - planar → `plane_of_face(..).z`;
    - `Surface::Cylinder|Cone { frame, .. }` → `frame.z`;
    - otherwise `InvalidInput(tr!("pull-direction-bad"))`.
  - `Edge` goes through `resolve_edge`. It requires `Curve::Line`, otherwise `InvalidInput`. Direction is `vertices[end] − vertices[start]`.
  - Add the text `pull-direction-bad` (see Festlegungen) to both `.ftl` files.
- [ ] **Step 4: Run and verify they pass**, then run fmt and clippy for `planora-feature`.
- [ ] **Step 5: Commit** `Entformung Task 1: Richtungsbezug`.

### Task 2: Analysemodell (`planora-feature`)

**Files:**
- Modify: `crates/planora-feature/src/analyses.rs`, `crates/planora-feature/src/lib.rs`
- Modify: `crates/planora-app/src/undo_labels.rs` (new match arms, `undo-draft-add/-edit`, `undo-access-add/-edit`)
- Modify: `de.ftl`, `en.ftl`
- Test: `crates/planora-feature/tests/draft_access_model.rs`

**Interfaces:**
- Consumes: `PullDirection`, `DirectionRef` (Task 1).
- Produces:
  - `pub struct DraftDef { pub bodies: Vec<BodyKey>, pub direction: PullDirection, pub angle_neg: f64, pub angle_pos: f64, pub tolerance: bool, pub tolerance_neg: f64, pub tolerance_pos: f64, pub opacity_pct: u32, pub high_quality: bool }`, with `new(bodies, direction)` and `is_valid()`.
  - `pub enum AccessSides { One, Flipped, Both }` (default `One`).
  - `pub struct AccessibilityDef { pub bodies: Vec<BodyKey>, pub direction: DirectionRef, pub sides: AccessSides, pub opacity_pct: u32 }`, with `new` and `is_valid()`.
  - `AnalysisKind::Draft(DraftDef)` and `AnalysisKind::Accessibility(AccessibilityDef)`.
  - `SurfaceRef::Draft(&DraftDef)` and `SurfaceRef::Accessibility(&AccessibilityDef)`.
  - `Analysis::draft()`, `Analysis::accessibility()`.
  - `Document::add_draft(&mut self, DraftDef) -> u32`, `edit_draft(&mut self, u32, DraftDef)`, `add_accessibility`, `edit_accessibility`, with the same pattern as `add_curvature`.
  - Constants `DRAFT_ANGLE_DEFAULT = 2.0`, `DRAFT_TOLERANCE_DEFAULT = 3.0`, `DRAFT_ANGLE_MAX = 90.0`.

- [ ] **Step 1: Write the failing tests:**
  - `draft_defaults_match_fusion` (−2, 2, off, −3, 3, 100, false).
  - `access_defaults` (One, 100).
  - `draft_validity_bounds`: −90/90 ok; Start > 0 bad; Toleranz-Start > Start bad; Toleranz-Stopp < Stopp bad; NaN bad; opacity 101 bad; Toleranzzone off with tolerance values still checked.
  - `add_names_and_ids` („Entformschräge1“, „Zugänglichkeit2“ with the shared counter).
  - `edit_same_is_noop`.
  - `undo_roundtrip`.
  - `check_analyses_rejects_invalid_draft`.
  - `tolerance_values_survive_toggle_off` (set off, then on: the values are unchanged).
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
  - Add the arms in `check_analyses`, `surface()` and `AnalysisRow::of`.
  - Do not touch `browser.rs` beyond the `AnalysisRow` arm. The glyph comes in Task 8 and Task 9; until then the row uses the curvature glyph.
- [ ] **Step 4: Run them and confirm they pass.** Run fmt and clippy for `planora-feature` and `planora-app`, plus `cargo check --workspace --all-targets`.
- [ ] **Step 5: Commit** `Entformung Task 2: Analysemodell`.

### Task 3: Dateiformat 32 (`planora-project`)

**Files:**
- Modify: `crates/planora-project/src/format.rs`, `crates/planora-project/src/convert.rs`
- Modify: the 22 tests with `FORMAT_VERSION, 31`, changed to 32 (list in `planora-project/tests/`, found by grep)
- Test: `crates/planora-project/tests/format_32.rs` (template `format_31.rs`)

**Interfaces:**
- Consumes: Task 2 types.
- Produces DTOs:
  - `RichtungDto`, serde externally tagged: `{"achse":"x"|"y"|"z"}`, `{"ebene": PlaneDto}`, `{"kante": EdgeRefDto}`, `{"flaeche": FaceRefDto}`.
  - `EntformungDto { kennung, name, sichtbar, koerper, richtung, umkehren, winkel_start, winkel_stopp, toleranz, toleranz_start, toleranz_stopp, deckkraft, hohe_qualitaet }`.
  - `ZugaenglichkeitDto { kennung, name, sichtbar, koerper, richtung, seiten: "eins"|"umgekehrt"|"beide", deckkraft }`.
  - Lists `MaterialienDto.entformungen` and `.zugaenglichkeiten`. Both are skipped when empty and use `de_*` with a limit.
- Produces texts: `proj-draft-bad`, `proj-access-bad`, `proj-l-material-drafts`, `proj-l-material-accesses`.

- [ ] **Step 1: Write the failing tests:**
  - `format_32_roundtrip_all_direction_kinds`;
  - `format_31_file_writes_byte_identical`;
  - `draft_bumps_to_32`, `access_bumps_to_32`;
  - `bad_draft_angles_are_corrupt`;
  - `duplicate_ids_across_lists_rejected`;
  - `too_many_analyses_counts_new_lists`;
  - `toleranz_off_keeps_values`.
- [ ] **Step 2: Run** `cargo test -p planora-project --test format_32`. Expected: does not compile.
- [ ] **Step 3: Implement.**
  - Set `FORMAT_VERSION = 32`.
  - Put the rule `draft or accessibility → 32` at the top of `required_format`, with a doc comment.
  - Write and read like `curvature_to`/`curvature_from`.
  - In `materials_from`, extend `heads` to 7, the sum and the duplicate check.
  - Bump the 22 old tests.
- [ ] **Step 4: Run all of `cargo test -p planora-project` and confirm it passes**, then fmt and clippy.
- [ ] **Step 5: Commit** `Entformung Task 3: Dateiformat 32`.

### Task 4: Entformwinkel im Shader (`planora-render`)

**Files:**
- Create: `crates/planora-render/src/draft.wgsl` (`draft_rgb(alpha_deg: f32, p: AnalysisParams) -> vec3<f32>`, `draft_pixel(...)`)
- Modify: `crates/planora-render/src/analysis.rs`, `analysis.wgsl`, `analysis_params.wgsl` (only if needed)
- Test: `crates/planora-render/tests/draft_gpu.rs`, `crates/planora-render/tests/probe_draft.wgsl`

**Interfaces:**
- Produces:
  - `pub const ANALYSIS_DRAFT: f32 = 5.0`.
  - `pub struct DraftLook { pub direction: Vec3, pub angle_neg: f32, pub angle_pos: f32, pub tolerance: Option<(f32, f32)>, pub opacity: f32, pub high_quality: bool }`.
  - `AnalysisParams::draft(&DraftLook) -> AnalysisParams`, with the layout from Festlegungen.
  - `pub fn draft_rgb_cpu(alpha_deg: f32, look: &DraftLook) -> [f32; 3]`, the CPU mirror for tests and the reference.

- [ ] **Step 1: Write the failing tests.**
  - `draft_params_layout` (fields as in Festlegungen; `flags[0]`).
  - `draft_zones_cpu` (exact edge tests):
    - Without tolerance: α = 2 is green, 1.99 red, −2 blue, −1.99 red, 0 → `[0.65,0.05,0.05]`, 90 → `[0.10,0.55,0.15]`.
    - With tolerance ±3: 2 yellow `[1.00,0.90,0.20]`, 2.99 yellow, 3 green `[0.55,0.85,0.45]`, −2 cyan, −3 blue.
    - Zero-width zone: Start = 0 = Stopp.
  - `draft_gpu_matches_cpu`: compute probe `probe_draft.wgsl` with 41 angles from −90 to 90 and both look variants, 5e-3.
  - `draft_angle_from_exact_normal`: plane, cylinder along d (α = 0 everywhere → red), cone with half angle 10° along d (α = ±10°), sphere, via `face_normal` in a probe against the CPU `Surface` normal. Tolerance 1e-3°·(1 + |α|).
  - `analysis_pipeline_builds_on_this_adapter` stays green.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
  - Include `draft.wgsl` in `analysis_shader_source` (exact and stub).
  - In `fs_analysis`, branch on `mode.x` 4.5..5.5 to `draft_pixel`, using `face_normal`, subsamples and `lit` as for curvature.
- [ ] **Step 4: Run** `cargo test -p planora-render` and confirm it passes, then fmt and clippy.
- [ ] **Step 5: Commit** `Entformung Task 4: Entformwinkel im Shader`.

### Task 5: Entformschräge in der App (Zuordnung und Darstellung)

**Files:**
- Modify: `crates/planora-app/src/zebra.rs` (`kind_of`, `active_preview`, `params_for`, `counts_of`, `has_warning`)
- Modify: `crates/planora-app/src/curvature_map.rs` (add `draft_look(state, &DraftDef) -> Option<DraftLook>`; `None` if the direction does not resolve)
- Modify: `crates/planora-app/src/state.rs` (`draft_preview: Option<DraftPreview>`, `draft_pick`, `draft_edit_request`, as with curvature)
- Test: `crates/planora-app/tests/draft_assignment.rs`

**Interfaces:**
- Consumes: Task 1, 2, 4.
- Produces:
  - `pub struct DraftPreview { pub editing: Option<u32>, pub def: DraftDef }` in `curvature_map.rs`.
  - `has_warning(state, id)` returns true even when the direction is missing.

- [ ] **Step 1: Write the failing tests:**
  - `draft_body_gets_slot_and_params` (`mode[0] == 5`, `right` = +Z for the top face);
  - `newest_wins_across_kinds` (Zebra older, draft newer);
  - `missing_direction_warns_and_draws_nothing`;
  - `flip_reverses_direction_param`;
  - `toggle_tolerance_keeps_values_in_preview`.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.** Without a resolvable direction, the body gets no slot (the body colour stays). The `has_warning` row hint is `draft-direction-gone` = „Richtung fehlt“ / "Direction missing".
- [ ] **Step 4: Run them and confirm they pass,** then fmt and clippy for `planora-app`.
- [ ] **Step 5: Commit** `Entformung Task 5: Entformschräge zuordnen`.

### Task 6: Tiefenkarten für die Zugänglichkeit (`planora-render`)

**Files:**
- Create: `crates/planora-render/src/access_map.rs`, `crates/planora-render/src/access.wgsl`, `crates/planora-render/src/access_depth.wgsl`
- Modify: `crates/planora-render/src/gpu.rs` (group 1 bindings 4 and 5; dummy texture; render the depth pass in `prepare` before the main pass)
- Modify: `crates/planora-render/src/analysis.rs` (`ANALYSIS_ACCESS`, `AccessLook`, `AnalysisParams::access`), `analysis.wgsl`
- Test: `crates/planora-render/tests/access_gpu.rs`, `crates/planora-render/tests/probe_access.wgsl`

**Interfaces:**
- Produces:
  - `pub const ANALYSIS_ACCESS: f32 = 6.0`, `pub const MAX_ACCESS_LAYERS: usize = 4`, `pub const ACCESS_MAP_SIZE: u32 = 4096`, `ACCESS_MAP_MARGIN`, `ACCESS_NORMAL_OFFSET_TEXELS`, `ACCESS_DEPTH_BIAS_TEXELS` (values from Festlegungen).
  - `pub struct AccessLayerInput { pub direction: Vec3, pub positions: Vec<[f32; 3]>, pub indices: Vec<u32> }` (occluders, world coordinates).
  - `pub struct AccessMaps { pub key: u64, pub layers: Vec<AccessLayerInput> }` (≤ 4).
  - `pub fn access_frame(direction: Vec3, positions: &[[f32;3]], size: u32) -> AccessFrame`, where `AccessFrame { view_proj: Mat4, texel: f32, depth_range: f32 }` (pure, CPU-testable).
  - `AnalysisDraw` gains the field `access: Option<Arc<AccessMaps>>`. The map is rebuilt only when `key` changes.
  - `pub struct AccessLook { pub layers: [i32; 2], pub opacity: f32 }`, `AnalysisParams::access(&AccessLook)`.
  - `pub fn access_map_size(limits: &wgpu::Limits) -> u32`.

- [ ] **Step 1: Write the failing tests.**
  - CPU:
    - `access_frame_is_square_with_margin`;
    - `access_frame_depth_is_zero_at_top` (point with max s → z ≈ 0, min s → z ≈ 1);
    - `access_params_layout`.
  - GPU, each through `probe_access.wgsl`: render the maps with the real depth pass, then evaluate `access_visible` at fixed points.
    - `pocket_from_top`: box 40×40×20 with a 20×20×10 pocket open at the top. Pocket floor, pocket walls (points 0.1 mm from the wall, n horizontal) and the top face are reachable. The underside (n = −Z) and a point inside the material are not.
    - `undercut_is_hidden`: an L-shaped overhang; the point under the overhang is not reachable.
    - `both_sides_box_all_green`: box, layers +Z and −Z; all six sides are reachable in A or B.
    - `second_body_occludes`: a plate above the box.
    - `no_acne_small_and_large` (Review Focus 4): a box with edge 2 mm and one with edge 5000 mm, 25 sample points on the top face, all reachable. Ten points on vertical walls 1 texel away from the top edge are reachable.
  - `analysis_pipeline_builds_on_this_adapter` with bindings 4 and 5.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
  - Depth pass: its own pipeline (vertex only, `access_depth.wgsl`), one render pass per layer onto the array layer.
  - Group 1 bindings 4 and 5 always exist, with a 1×1×1 dummy when no maps exist. Create the texture lazily and release it.
  - `access.wgsl` holds `access_visible` and `access_pixel`. Include it in `analysis_shader_source`, and branch to it in `fs_analysis` on mode 5.5..6.5.
- [ ] **Step 4: Run all of `cargo test -p planora-render` and confirm it passes,** then fmt and clippy.
- [ ] **Step 5: Commit** `Entformung Task 6: Tiefenkarten`.

### Task 7: Zugänglichkeit in der App (Zuordnung, Ebenen, Karteninhalt)

**Files:**
- Create: `crates/planora-app/src/access_layers.rs`
- Modify: `crates/planora-app/src/zebra.rs`, `crates/planora-app/src/curvature_map.rs` (`AccessPreview`, `access_look`), `crates/planora-app/src/state.rs`
- Modify: `crates/planora-app/src/browser.rs` (row hint `access-too-many`)
- Test: `crates/planora-app/tests/access_layers.rs`

**Interfaces:**
- Consumes: Task 1, 2, 6.
- Produces:
  - `pub fn allocate_layers(order: &[(Owner, AccessSides)]) -> Vec<(Owner, [i32; 2])>`. `order` is sorted newest first; a pure function.
  - `pub fn access_maps(state: &AppState) -> Option<Arc<AccessMaps>>`, cached on the rebuild key from Festlegungen.
  - `pub fn lacks_layer(state, id) -> bool` for the browser hint.

- [ ] **Step 1: Write the failing tests:**
  - `four_single_layers_fit`;
  - `fifth_is_grey`;
  - `both_needs_two_and_stays_grey_with_one_left` (Review Focus 3);
  - `freed_layer_recolours_after_delete`;
  - `hidden_body_leaves_map_and_rebuilds` (Review Focus 2; the key changes, and the layer positions no longer contain the body);
  - `section_does_not_change_map`;
  - `camera_change_keeps_key`;
  - `flipped_uses_minus_d`;
  - `missing_direction_warns`.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
  - Layer positions come from the display meshes of the visible selected bodies (world coordinates as in `build_analysis`).
  - `params_for` uses `AnalysisParams::access` with the allocated layers.
  - `draw()` passes `access_maps(state)` into `AnalysisDraw.access`.
- [ ] **Step 4: Run them and confirm they pass,** then fmt and clippy.
- [ ] **Step 5: Commit** `Entformung Task 7: Zugänglichkeit zuordnen`.

### Task 8: Fenster „Entformschräge“ mit Richtungswahl und Pfeil

**Files:**
- Create: `crates/planora-app/src/draft_dialog.rs` (template `curvature_map_dialog.rs`), `crates/planora-app/src/pull_pick.rs`, `crates/planora-app/src/pull_arrow.rs`
- Modify:
  - `keymap/defaults.rs`, `commands.rs`, the `app.rs` Prüfen menu, `inspect_windows.rs` (`InspectWindow::Draft`);
  - `workspace.rs`, `viewport.rs` (pick branch and arrow painting), `browser.rs` (glyph, edit request);
  - `detach/place.rs`, `de.ftl`, `en.ftl`.
- Test: `crates/planora-app/tests/draft_dialog.rs`

**Interfaces:**
- Consumes: Task 1, 2, 5.
- Produces:
  - `pull_pick`: `pub enum PickField { Bodies, Direction }` and `pub struct PullPick { pub field: PickField, pub clicked: Option<DirectionRef>, pub rejected: bool }`.
    - `pub fn filter_for(field) -> PickFilter` returns SELECT for bodies and `{planes, edges, faces}` for the direction.
    - `pub fn direction_from_pick(state, Pick) -> Option<DirectionRef>` returns `None` for an invalid kind and sets the status text `pull-direction-bad`.
  - `pull_arrow::paint(painter, rect, state, origin: DVec3, dirs: &[DVec3])`, built on `plane_grip::screen_of`.
  - `DraftDialog { form: DraftForm, editing: Option<u32>, pick: PickField }`, where `DraftForm` mirrors `DraftDef` but has `direction: Option<DirectionRef>` and `flip: bool`. `DraftForm::to_def() -> Option<DraftDef>` returns `None` without a body or direction, or with invalid angles.
  - Functions `open`, `open_edit`, `show_in_ws`, `pick_input`, `pick_outlines`, `paint_row_glyph`, like `CurvatureMapDialog`. Task 9 uses `AccessForm` the same way.
- Window texts:
  - `draft-direction` „Richtung“;
  - `draft-flip` „Richtung umkehren“;
  - `draft-angle` „Entformschräge“, with `draft-start` „Start“ / `draft-stop` „Stopp“;
  - `draft-tolerance` „Toleranzzone“;
  - plus `analysis-opacity`, `analysis-high-quality`, `analysis-ok` (existing). EN as in Fusion: "Direction", "Flip", "Draft Angle", "Start", "Stop", "Tolerance Zone".

- [ ] **Step 1: Write the failing tests:**
  - `menu_and_action_open_window`;
  - `defaults_shown`;
  - `ok_disabled_without_body_or_direction`;
  - `ok_disabled_for_bad_angles` (Start 1°; Toleranz-Start −1° with Start −2°);
  - `pick_top_face_sets_direction`;
  - `pick_sphere_is_rejected_with_status`;
  - `cancel_leaves_nothing` (no undo step);
  - `ok_is_one_undo_step`;
  - `edit_lost_direction_opens_empty_and_ok_disabled` (Review Focus 1);
  - `tolerance_toggle_keeps_values` (Review Focus 5);
  - `dialog_dock_keys` stays green;
  - `shortcut_assignable_in_settings`.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
  - Field order as in the spec.
  - Angles use `DragValue` in degrees with the `°` suffix.
  - The preview runs through `state.draft_preview`.
  - The arrow is painted only while the window is open and the direction resolves.
- [ ] **Step 4: Run them and confirm they pass,** then fmt and clippy for `planora-app`.
- [ ] **Step 5: Commit** `Entformung Task 8: Fenster Entformschräge`.

### Task 9: Fenster „Zugänglichkeit“

**Files:**
- Create: `crates/planora-app/src/access_dialog.rs`
- Modify: the same wiring as Task 8, with `InspectWindow::Accessibility` and dock key `"accessibility"`.
- Test: `crates/planora-app/tests/access_dialog.rs`

**Interfaces:**
- Consumes: `pull_pick`, `pull_arrow` (Task 8), Task 7.
- Texts:
  - `access-direction` „Richtung“;
  - `access-sides` „Richtung ändern“;
  - `access-one` „Richtung 1“;
  - `access-flipped` „Richtung 2 (umgekehrt)“;
  - `access-both` „Beide“.

  EN: "Direction", "Change Direction", "Direction 1", "Direction 2 (Flipped)", "Both".

- [ ] **Step 1: Write the failing tests:**
  - `menu_and_action_open_window`;
  - `defaults_shown`;
  - `both_shows_two_arrows`;
  - `ok_is_one_undo_step`;
  - `cancel_leaves_nothing`;
  - `too_many_hint_in_browser_row`;
  - `edit_lost_direction_opens_empty`.
- [ ] **Step 2: Run them and confirm they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run them and confirm they pass,** then fmt and clippy.
- [ ] **Step 5: Commit** `Entformung Task 9: Fenster Zugänglichkeit`.

### Task 10: Doku

**Files:**
- Modify: `CHANGELOG.md`, `README.md`, `README.en.md` (feature list; Ubuntu stays named), `docs/funktionen.md` (section „Prüfen“: both analyses, inputs, colours, limit of 4 maps), `docs/superpowers/offene-punkte.md`.
- The entries in `offene-punkte.md`:
  - format 32;
  - at most 4 depth maps;
  - no tool diameter;
  - no sketch lines as direction;
  - no plugin access;
  - tolerance default ±3° not confirmed by Fusion.

- [ ] **Step 1: Write the texts** in simple language, in the style of the 10f entries.
- [ ] **Step 2: Check:** `cargo test -p planora-app --test docs` (if present) and `git diff --stat`.
- [ ] **Step 3: Commit** `Entformung Task 10: Doku`.

## Selbstprüfung

**Spec coverage**
- Entformschräge inputs, colours, Hohe Qualität: Tasks 2, 4, 8.
- Directions and sign: Task 1.
- Zugänglichkeit and depth map: Tasks 6, 7, 9.
- Limits, 4 layers, visibility and section: Task 7.
- Analyse folder, undo, warning: Tasks 2, 5, 7.
- Format 32: Task 3.
- GL fallback: Festlegungen and Task 4/6 (stub path).
- Mesh bodies: draft through the stub normal (the existing `fallback_faces` path); accessibility occludes through display meshes. Task 7 takes `MeshBody` positions too.
- Non-goals and docs: Task 10.

**Type names:** `DirectionRef`, `PullDirection`, `DraftDef`, `AccessibilityDef`, `AccessSides`, `DraftLook`, `AccessLook`, `AccessMaps`, `AccessLayerInput` are used the same way in all tasks.

**Order:** 1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10. Task 3 depends only on 2, and Task 6 only on the render types.
