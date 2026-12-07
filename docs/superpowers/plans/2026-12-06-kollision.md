# 10d Kollision (Interferenz) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prüfen → Interferenz … wie Fusion im parametrischen Modus: Körper wählen, alle Paare exakt mit dem Kernel schneiden, Überschneidungen mit Volumen listen und farbig durchscheinend zeigen, wahlweise berührende Flächen; nichts am Dokument ändern.

**Architecture:** Kernel bekommt einen Abbruch für Boolesche Operationen und eine öffentliche Berührprüfung. Die App rechnet Paare in einem `Job` (Rahmen-Vorauswahl, `boolean` Intersection, `mass_properties`, Netz), hält Eingabe/Job/Ergebnis am Tab und zeichnet die Überschneidungen über einen neuen Überlagerungsdurchgang in `planora-render` (Blending, ohne Tiefenprüfung).

**Tech Stack:** Rust-Workspace, egui/eframe 0.37, wgpu; Crates `planora-kernel`, `planora-measure`, `planora-mesh`, `planora-render`, `planora-app`, `planora-i18n`.

**Spec:** `docs/superpowers/specs/2026-12-06-kollision-design.md`

## Global Constraints

- Verhalten genau wie Fusion „Interferenz“ im parametrischen Modus; Abweichungen nur die drei der Spec (Zurück, „nicht berechenbar“, durchscheinende Darstellung) plus Torus-/Freiform-Berührungen, alle in `docs/superpowers/offene-punkte.md`.
- Nichts ins Dokument: kein Snapshot-Feld, kein Dateiformat, kein Rückgängig-Schritt, Dokument bleibt „gespeichert“.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`: „Interferenz“/„Interference“, „Berechnen“/„Compute“, „Berührende Flächen einbeziehen“/„Include Coincident Faces“, „Alle Interferenzen zeigen“/„Show All Interferences“, „Interferenzergebnisse“/„Interference Results“, „Keine Interferenzen gefunden“/„No interferences detected“.
- Kommentare deutsch; Protokoll- und Assert-Texte englisch (Test `no_german_literals_in_code`).
- `Action::Interference`, Schlüssel `pruefen.interferenz`, ohne Standardtaste, belegbar.
- Neue Dialoge mit `.dock_key(…)` aus `detach::DIALOG_KEYS` (Test `dialog_dock_keys`); Dialog-Closures können abgedockt mehrfach je Bild laufen.
- Volumen mit `planora_i18n::fmt_volume`, Genauigkeit `state.mass_cache.accuracy` (wie Fenster „Eigenschaften“).
- Farbreihe: 8 Farben, beginnend mit Rot, in `theme.rs`; Farbe hängt an der Gruppennummer.
- Deckkraft Überschneidung etwa 0,55; Kanten in voller Farbe.
- Kein Autodesk-Material; `cargo deny check` grün; `cargo fmt -p <crate> -- --check` je Crate; clippy `-D warnings`.

## Review Focus

1. Körper wird gelöscht oder ausgeblendet, während Ergebnisse offen sind → „Das Modell hat sich geändert“, kein Absturz, keine Zeile zeigt auf einen falschen Körper (Gruppen halten `BodyKey`, nie Indizes) – Test in Task 6.
2. Ein Körper liegt ganz in einem anderen → Volumen = Volumen des inneren Körpers – Test in Task 3.
3. Viele Körper ohne Berührung (30 getrennte Quader, 435 Paare) → Vorauswahl lässt 0 Paare übrig, Rechnung sofort fertig – Test in Task 3.
4. Nur ein prüfbarer Körper (zweiter ist Netzkörper oder derselbe zweimal geklickt) → „Berechnen“ gesperrt, Hinweis sichtbar – Test in Task 5.
5. Zeichnungsbereich aktiv oder alte Version (nur ansehen) → Menüeintrag gesperrt, `open` tut nichts – Test in Task 5.

---

### Task 1: Abbruch für Boolesche Operationen (Kernel)

**Files:**
- Modify: `crates/planora-kernel/src/boolean/budget.rs`, `crates/planora-kernel/src/boolean/error.rs`, `crates/planora-kernel/src/boolean/mod.rs`
- Modify: `crates/planora-i18n/languages/de.ftl`, `en.ftl` (Text zu `Cancelled`)
- Test: `crates/planora-kernel/tests/boolean_cancel.rs`

**Interfaces:**
- Produces: `pub fn boolean_cancellable(a: &Solid, b: &Solid, op: BoolOp, tol: &Tolerance, cancel: &std::sync::atomic::AtomicBool) -> Result<Solid, BooleanError>` in `boolean/mod.rs` (Arbeitsgrenze `MAX_FREEFORM_EVALUATIONS` wie `boolean`); neue Variante `BooleanError::Cancelled`.

- [ ] **Step 1: Tests schreiben**
  - `cancel_set_before_start_returns_cancelled`: zwei überlappende Quader, Flag schon `true` → `Err(BooleanError::Cancelled)`.
  - `cancel_not_set_gives_same_result_as_boolean`: dieselben Quader, Flag `false` → Ergebnis hat dieselbe Flächenzahl und (über `planora_measure::mass_properties`) dasselbe Volumen wie `boolean(…)`.
  - `cancel_during_freeform_operation_stops_early`: Freiform-Fall aus den vorhandenen Kernel-Tests (Drehkörper aus Spline gegen Zylinder); ein zweiter Thread setzt das Flag nach 50 ms → `Cancelled`, Gesamtdauer < 1 s.
  - `plain_boolean_ignores_foreign_flag`: nach einem abgebrochenen Lauf im selben Thread liefert `boolean` wieder ein Ergebnis (Flag-Zustand wird beim Verlassen zurückgesetzt).
- [ ] **Step 2:** `cargo test -p planora-kernel --test boolean_cancel` → FAIL (Funktion fehlt).
- [ ] **Step 3: Umsetzen.** Thread-lokaler Verweis auf das Flag neben `STOP_AT` in `budget.rs` (eigener Scope-Wert, beim Drop zurück auf den vorigen); `check()` liefert `Cancelled`, sobald das Flag `true` ist, auch ohne Freiformgrenze. `boolean_cancellable` setzt Grenze und Flag und ruft die bestehende Pipeline; `check()` muss auch im analytischen Weg aufgerufen werden, wo die Freiform-Prüfstellen liegen (dort ist es heute schon unbedingt aufgerufen – prüfen, nicht verdoppeln). `boolean`/`boolean_limited` bleiben im Verhalten bitgleich.
- [ ] **Step 4:** Test grün; `cargo test -p planora-kernel` grün.
- [ ] **Step 5:** Commit „Kollision Task 1: Abbruch für Boolesche Operationen“.

### Task 2: Berührprüfung (Kernel)

**Files:**
- Create: `crates/planora-kernel/src/boolean/contact.rs`; Modify: `boolean/mod.rs` (pub use), ggf. `boolean/imprint.rs`, `blend/overlap.rs` (Helfer auf `pub(crate)` heben)
- Test: `crates/planora-kernel/tests/contact.rs`

**Interfaces:**
- Produces: `pub fn coincident_contacts(a: &Solid, b: &Solid, tol: &Tolerance, chord: f64) -> Result<ContactReport, BooleanError>` mit `pub struct ContactReport { pub outlines: Vec<Vec<DVec3>>, pub unsupported_surfaces: bool }`. `outlines` leer = keine Berührung. `unsupported_surfaces` = es gab Flächenpaare (Torus, Freiform) mit möglicher Berührung, die nicht geprüft wurden.

- [ ] **Step 1: Tests schreiben** (Maße in mm, `Tolerance::default()`, `chord = 0.01`):
  - `boxes_face_to_face_touch`: Quader 0..10³ und 10..20 × 0..10 × 0..10 → `outlines` nicht leer, alle Punkte mit x = 10 ± 1e-9, Umriss umschließt Fläche 100 (Polygonfläche ± 1e-6).
  - `boxes_apart_do_not_touch`: Abstand 1 mm → leer.
  - `boxes_touch_only_at_an_edge`: Quader diagonal versetzt, gemeinsame Kante → leer (Fläche 0).
  - `overlapping_boxes_sharing_a_face_with_same_normal`: kleinerer Quader innen an der Bodenfläche des großen (gleiche Normale) → leer.
  - `shaft_in_hole_same_radius`: Quader mit Bohrung r = 5 (über `boolean` Difference) und Zylinder r = 5 gleicher Achse, länger als die Bohrung → nicht leer.
  - `ball_in_socket`: Kugel r = 5 und Quader mit Kugelpfanne r = 5 gleicher Mitte → nicht leer.
  - `cone_in_cone_seat`: Kegel in passender Kegelsenkung → nicht leer.
  - `torus_pair_is_reported_unsupported`: zwei Tori mit gleicher Trägerfläche → `unsupported_surfaces == true`.
- [ ] **Step 2:** `cargo test -p planora-kernel --test contact` → FAIL.
- [ ] **Step 3: Umsetzen.** Je Flächenpaar mit sich überlappenden Rahmen: `intersect_surfaces` → nur `SurfaceIntersection::Coincident` weiter; Flächenart Ebene/Zylinder/Kegel/Kugel, sonst `unsupported_surfaces = true`; Normalen an einem gemeinsamen Punkt entgegengesetzt (Skalarprodukt < 0, Flächenorientierung beachten); Überlappung mit Fläche > 0 über `coincident_overlap(…, strict = true, …)`; Umriss aus `coincident_sections(fa, fb)` und `coincident_sections(fb, fa)`, mit `chord` abgetastet. Prüfstellen `budget::check()` je Flächenpaar.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-kernel` grün.
- [ ] **Step 5:** Commit „Kollision Task 2: Berührprüfung im Kernel“.

### Task 3: Paarrechnung (App, ohne Oberfläche)

**Files:**
- Create: `crates/planora-app/src/interference_job.rs`; Modify: `crates/planora-app/src/lib.rs`
- Test: `crates/planora-app/tests/interference_job.rs`

**Interfaces:**
- Consumes: `boolean_cancellable`, `BooleanError::Cancelled` (Task 1); `coincident_contacts`, `ContactReport` (Task 2).
- Produces:
  - `pub fn candidate_pairs(bounds: &[(DVec3, DVec3)], tol: f64) -> Vec<(usize, usize)>` (Rahmen um `tol` vergrößert, `i < j`).
  - `pub enum PairOutcome { Clear, Overlap { volume: f64, mesh: planora_mesh::Mesh }, Contact { outlines: Vec<Vec<DVec3>> }, Failed(String) }`
  - `pub struct PairCheck { pub outcome: PairOutcome, pub contact_unsupported: bool }`
  - `pub fn check_pair(a: &Solid, b: &Solid, include_contacts: bool, mass_tol: f64, cancel: &AtomicBool) -> Option<PairCheck>` (`None` = abgebrochen).
  - `pub const MIN_OVERLAP_VOLUME: f64` – aus `tol.linear` abgeleitet, im Kommentar begründet.

- [ ] **Step 1: Tests schreiben**
  - `overlapping_boxes_give_exact_volume`: Quader 0..10³ und 5..15 × 0..10 × 0..10 → `Overlap`, Volumen 500 ± 1e-6.
  - `contained_body_gives_inner_volume`: Würfel 2 mm in Würfel 10 mm → Volumen 8 ± 1e-6.
  - `touching_boxes_without_option_are_clear` / `…_with_option_are_contact`.
  - `shaft_in_hole_is_contact_or_clear_never_failed`: Welle r = 5 in Bohrung r = 5 → ohne Option `Clear`, mit Option `Contact` (Weg über `AmbiguousContact`/`ResultInvalid` + Berührprüfung oder direkt `EmptyResult` + Berührprüfung).
  - `disjoint_boxes_are_clear`.
  - `thirty_disjoint_boxes_have_no_candidates`: 30 Quader im Abstand 5 mm → `candidate_pairs` leer.
  - `cancel_flag_returns_none`.
- [ ] **Step 2:** `cargo test -p planora-app --test interference_job` → FAIL.
- [ ] **Step 3: Umsetzen.** `check_pair`: `boolean_cancellable(…, Intersection, …)`; `Ok` → `mass_properties` (Volumen < `MIN_OVERLAP_VOLUME` zählt als Berührung) und Netz mit denselben `TessellationOptions` wie die Körpernetze in `state.rs`; `EmptyResult` → Berührprüfung nur mit Option; `AmbiguousContact | ResultInvalid` → Berührprüfung immer (Spec), Treffer = Berührung (ohne Option `Clear`), sonst `Failed`; `Cancelled` → `None`; übrige Fehler → `Failed(err.to_string())`. Bei `Overlap` werden keine Berührungen mehr gesucht.
- [ ] **Step 4:** Tests grün.
- [ ] **Step 5:** Commit „Kollision Task 3: Paarrechnung“.

### Task 4: Überlagerungsdurchgang (Render)

**Files:**
- Create: `crates/planora-render/src/overlay.rs`; Modify: `crates/planora-render/src/gpu.rs`, `crates/planora-render/src/lib.rs`, ggf. neue `overlay.wgsl`
- Test: `crates/planora-render/tests/overlay.rs`

**Interfaces:**
- Produces:
  - `pub struct OverlayDraw { pub triangles: Vec<LineVertex>, pub lines: Vec<LineVertex> }` (Weltkoordinaten, Farbe mit Alpha; `LineVertex` aus `scene.rs` wiederverwendet), Feld `pub overlay: OverlayDraw` in `ViewportCallback` (Default leer).
  - `pub fn overlay_triangles(meshes: &[(&planora_mesh::Mesh, [f32; 4])], eye: DVec3) -> Vec<LineVertex>` – Dreiecke von hinten nach vorn sortiert (Abstand Schwerpunkt–Auge absteigend).
  - `pub fn overlay_edges(mesh: &planora_mesh::Mesh, color: [f32; 4]) -> Vec<LineVertex>` aus `edge_lines`.

- [ ] **Step 1: Tests schreiben**
  - `triangles_are_sorted_back_to_front`: zwei Würfelnetze, Auge auf +z → erster Dreiecksschwerpunkt am weitesten weg, Abstände monoton fallend.
  - `colors_are_passed_through`: Farbe mit Alpha 0.55 bleibt an jedem Eckpunkt.
  - `edges_have_full_alpha_color_given`.
  - `empty_overlay_is_default`: `OverlayDraw::default()` leer.
- [ ] **Step 2:** `cargo test -p planora-render --test overlay` → FAIL.
- [ ] **Step 3: Umsetzen.** CPU-Helfer in `overlay.rs`; in `gpu.rs` zwei Pipelines (Dreiecke, Linien) mit `ALPHA_BLENDING`, Tiefenvergleich `Always`, ohne Tiefenschreiben, gezeichnet nach den Strichen; Puffer je Bild neu (Größe wie `strokes`). Ohne Daten kein Zeichenaufruf.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-render` grün; App baut (Feld überall mit `Default` befüllt).
- [ ] **Step 5:** Commit „Kollision Task 4: Überlagerung in der Ansicht“.

### Task 5: Befehl und Eingabefenster

**Files:**
- Create: `crates/planora-app/src/interference.rs`
- Modify: `app.rs` (Prüfen-Menü nach „Querschnittanalyse …“), `commands.rs`, `keymap/defaults.rs`, `detach/place.rs` (`DIALOG_KEYS` + "interference", "interference_results"), `workspace.rs` (Feld am Tab), `state.rs` (Wahlzustand), `viewport.rs` und `browser.rs` (Klicks während der Wahl), `lib.rs`, `de.ftl`, `en.ftl`
- Test: `crates/planora-app/tests/interference_dialog.rs` (Muster: `tests/center_of_mass.rs`, ganze App bei 1920 × 1080)

**Interfaces:**
- Consumes: Task 3 (`candidate_pairs`, `check_pair`).
- Produces:
  - `pub struct InterferencePick { pub clicked: Vec<usize>, pub hover: Option<usize> }` in `AppState::interference_pick: Option<InterferencePick>` (wie `ComPick`).
  - `pub struct InterferenceDialog { pub bodies: Vec<BodyKey>, pub include_contacts: bool, pub stage: Stage }`, `pub enum Stage { Input, Running(Run), Results(Results), NothingFound }` am Tab als `interference_dialog: Option<InterferenceDialog>`.
  - `pub fn open(ws: &mut Workspace)`, `pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState)`, `pub fn pick_outlines(state: &AppState, rect: Rect) -> Vec<Shape>`.

- [ ] **Step 1: Tests schreiben**
  - `menu_entry_opens_dialog_with_preselection`: zwei Quader gewählt, Prüfen → Interferenz … → Fenster „Interferenz“ zeigt beide Namen.
  - `clicking_bodies_adds_and_removes`: Klick in der Ansicht fügt hinzu, zweiter Klick nimmt heraus; Klick im Browser ebenso.
  - `compute_disabled_below_two_checkable_bodies`: ein Quader + ein Netzkörper → „Berechnen“ gesperrt, Hinweis mit dem Namen des Netzkörpers.
  - `disabled_in_drawing_area_and_read_only` (Review Focus 5).
  - `cancel_closes_and_leaves_document_unchanged`: Dokument-`marker()` und Rückgängig-Liste unverändert, kein „•“ am Tab.
  - `action_has_no_default_key_and_is_bindable`: `Action::Interference` in der Keymap, ohne Taste.
- [ ] **Step 2:** `cargo test -p planora-app --test interference_dialog` → FAIL.
- [ ] **Step 3: Umsetzen** nach dem Muster `center_of_mass::open`/`pick_input`/`pick_outlines` (andere Prüf-Dialoge und Wahlmodi schließen). „Berechnen“ startet einen `Job` über die prüfbaren, sichtbaren Körper (Netzkörper ausgenommen); Fortschritt = fertige Paare / Kandidatenpaare; „Abbrechen“ setzt das `AtomicBool` und `Job::cancel`, zurück zu `Stage::Input`. Ohne Treffer → `NothingFound` zeigt „Keine Interferenzen gefunden“ im Eingabefenster.
- [ ] **Step 4:** Tests grün; `dialog_dock_keys`, `shell_english`, i18n-Tests grün.
- [ ] **Step 5:** Commit „Kollision Task 5: Befehl und Eingabefenster“.

### Task 6: Ergebnisfenster und Anzeige

**Files:**
- Modify: `crates/planora-app/src/interference.rs`, `viewport.rs` (Overlay befüllen), `theme.rs` (Farbreihe `INTERFERENCE_COLORS: [Color32; 8]`, beginnend mit Rot), `de.ftl`, `en.ftl`
- Test: `crates/planora-app/tests/interference_results.rs`

**Interfaces:**
- Consumes: Task 4 (`OverlayDraw`, `overlay_triangles`, `overlay_edges`), Task 5 (`InterferenceDialog`, `Stage`).
- Produces: `pub struct Group { pub number: usize, pub a: BodyKey, pub b: BodyKey, pub outcome: PairOutcome }`; `pub struct Results { pub key: ResultKey, pub groups: Vec<Group>, pub skipped_meshes: Vec<String>, pub contact_unsupported: bool, pub sort: (Column, bool), pub show_all: bool, pub selected: Option<usize> }`; `pub enum Column { Group, BodyA, BodyB, Volume }`; `ResultKey` = (Körperliste, Option, `bodies_revision`, `document.marker()`).

- [ ] **Step 1: Tests schreiben**
  - `groups_numbered_by_volume_then_failed_then_contacts`: drei Paare (Volumen 500, 8, Berührung) → Nummern 1, 2, 3 in dieser Reihenfolge.
  - `header_click_sorts_and_second_click_reverses`; Gruppennummer bleibt am Paar.
  - `contact_rows_are_grey_and_only_with_option`.
  - `failed_pair_shows_not_computable_with_reason_tooltip`.
  - `show_all_on_draws_every_group_in_its_color`: Overlay enthält Dreiecke in Farbe 1 und 2 der Reihe, Alpha 0,55 ± 0,05.
  - `show_all_off_draws_only_selected_row`; mit `show_all` an und gewählter Zeile sind die anderen blasser (kleineres Alpha).
  - `model_change_marks_results_stale`: Körper nach dem Rechnen gelöscht → Text „Das Modell hat sich geändert“ + „Neu berechnen“, kein Overlay, kein Panik (Review Focus 1).
  - `tab_switch_keeps_results`: Tab wechseln und zurück → Ergebnisse und Overlay wieder da.
  - `back_returns_to_input_with_same_bodies`; `close_removes_overlay`.
  - `volume_uses_fmt_volume`: Zeile zeigt `planora_i18n::fmt_volume(500.0)`.
- [ ] **Step 2:** `cargo test -p planora-app --test interference_results` → FAIL.
- [ ] **Step 3: Umsetzen.** Tabelle mit `egui::Grid` und klickbaren Überschriften; Zeilenklick setzt `selected` und umrandet die beiden Körper wie die Auswahl; Hinweiszeilen unter der Tabelle (übersprungene Netzkörper, `contact_unsupported` mit dem Spec-Text). Berührungen: Umriss als Linien (grau, gewählt in Gruppenfarbe). Overlay je Bild aus den Netzen der Gruppen; Auge aus der Kamera.
- [ ] **Step 4:** Tests grün.
- [ ] **Step 5:** Commit „Kollision Task 6: Ergebnisfenster und Anzeige“.

### Task 7: Doku

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (Abschnitt „Kollision“: drei Abweichungen der Spec, Torus/Freiform-Berührungen, Netzkörper nicht geprüft), `CHANGELOG.md`, `README.md`, `README.en.md`, `docs/funktionen.md` falls dort Prüfen-Befehle stehen

- [ ] **Step 1:** Texte in Laiensprache ergänzen (Muster: Einträge der Querschnittanalyse).
- [ ] **Step 2:** `cargo test -p planora-i18n` grün (keine neuen Texte im Code).
- [ ] **Step 3:** Commit „Kollision Task 7: Doku“.
