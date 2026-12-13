# TP 10 Nacharbeit (Zweig 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Alle Punkte von „Zweig 1 – Nacharbeit“ (N1–N10) erledigen: genaue Hülle in den Eigenschaften, Strg-Fang „sichtbar vor verdeckt“, deutliche Griffe, Neu-Prüfen beim Netzimport, Netzkrümmung nur bei Bedarf, Texturgrenze im Rückfall, Kämme und Isolinien ohne Ruckeln, Pipeline-Start, kleine Review-Punkte. Jeder Punkt ist danach behoben und getestet oder als begründete Entscheidung in `offene-punkte.md` vermerkt.

**Architecture:** Erst die risikoarmen Kleinpunkte (N10, N4, N5, N7), dann N6 und N1 (Kernel-Funktion), dann N2 (Fang). Danach N8 in zwei Tasks: `planora-render` bekommt Weltstriche (Breite im Shader, Instanzen je Strecke), `planora-app` liefert sie je Geometriestand. N9 beginnt mit einer Messung und einem Entscheidungstor. Zum Schluss Doku, Volltest und Handtest-Liste.
- `planora-kernel`: neues Modul `bounds.rs` (genaue Hülle).
- `planora-render`: `world_stroke.rs` + `world_stroke.wgsl`, `pick.rs` (Kanten in Reichweite), `analysis.rs` (Krümmung bei Bedarf, Texturgrenze), `gpu.rs` (Pipelines, Neuversuch).
- `planora-app`: `state.rs`, `properties.rs`, `measure_target.rs`, `plane_grip.rs`, `import_dialog.rs`/`file_chooser.rs`, `zebra.rs`, `shape_view.rs`, `viewport.rs`, `inspect_windows.rs` und die sieben Analysefenster, `app.rs`.

**Tech Stack:** Rust-Workspace PlanoraCAD (egui 0.37/eframe, wgpu, WGSL, cargo-nextest). Keine neue Abhängigkeit.

**Spec:** `docs/superpowers/specs/2026-12-12-tp10-nacharbeit-design.md`. Gilt Z. 1–169 (Zweig 1 und Handtest) sowie Z. 196–209 (Rahmen, Umsetzer). Zweig 2 (Spindeltorus, Z. 170–194) ist **nicht** Teil dieses Plans.

## Global Constraints

- **Arbeitsort:** Worktree `D:\Testumgebung\PlanoraCAD-tp10-nach`, Zweig `feature/tp10-nacharbeit` von master `a565ee2e` (Spec-Kopf nennt `3faa48f7`; `a565ee2e` ist der Commit des freigegebenen Entwurfs darauf). Anlegen: `git worktree add -b feature/tp10-nacharbeit D:\Testumgebung\PlanoraCAD-tp10-nach a565ee2e`. Zeilennummern in diesem Plan stammen von `a565ee2e`; vor dem Ändern prüfen.
- **Code-Fragen:** zuerst `graphify query "<frage>"` im Repo `D:\Testumgebung\PlanoraCAD`, dann Grep/Read.
- Texte nur über `tr!`/`msg!` in de und en (`crates/planora-i18n/languages/de.ftl` und `en.ftl`).
- Kommentare deutsch. Log-, Panic- und Assert-Texte englisch (`*_speaks_english` bleibt grün).
- Kein Dateiformatwechsel nötig. Nichts davon steht im `Snapshot`.
- Ubuntu bleibt unterstützt.
- Ein Messwert, der falsch, aber plausibel aussieht, ist verboten: lieber ungenau mit Hinweis als still daneben.
- Neue Dialoge (`Dialog::new`) brauchen `.dock_key("…")` aus `detach::DIALOG_KEYS`. Dieser Plan legt keinen neuen Dialog an.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- **Cargo:** jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Nie `cargo … | head`; Ausgabe ganz lesen oder in eine Datei im Scratchpad leiten.
- **Tests:** cargo-nextest, gebündelt in `tests/all.rs` je Crate. Neue Testdatei → `python tools/bundle-tests.py`. Eine Datei: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`; ein Test: `-E 'test(=datei::name)'`; Unit-Tests: `cargo nextest run -p <crate> --lib -E 'test(/name/)'`.
- **Standardprüfung** am Ende jedes Code-Tasks: `cargo nextest run -p <crate>` je geänderter Crate; `cargo fmt -p <crate> -- --check` je Crate (nie `--all`); `cargo clippy --workspace --all-targets -- -D warnings`.
- **Messtests:** `#[ignore = "Laufzeit, nur im Release"]`, Aufruf `cargo nextest run -p <crate> --cargo-profile release --run-ignored only --no-capture -E 'test(=…)'`; sie geben Zahlen aus und prüfen keine Schwelle.
- **GPU-Tests:** über `analysis_common::{gpu, gpu_lock}` (`crates/planora-render/tests/analysis_common/mod.rs`); ohne Adapter nur mit `PLANORA_NO_GPU=1` übersprungen.
- **Commits:** Autor `Dennis Guse <info@dennis-guse.de>`; Nachricht `TP 10 Nacharbeit Task N: <Titel>`; letzte Zeile genau `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Kein Push, kein `git stash` ohne Pfad. Testaufnahmen aus `.update-test` nie committen.
- **Handtest:** nur nach ausdrücklichem Go von Dennis, jedes Mal neu fragen; bei 1920×1080, mit `tools/gui-drive.ps1`, APPDATA/USERPROFILE auf einen Testordner umgeleitet.
- **Merge** nur auf „bitte mergen“. Vault-Notiz nach jedem Task macht der Controller.

## Review Focus

1. **Freiformkörper in den Eigenschaften:** Abmessungen mit „≈“, Positionsfelder ohne Zeichen und weiter eingebbar; Verschieben über das Feld nutzt die (ungenaue) genaue Hülle, nicht die Netzhülle. Test in Task 8: `freeform_body_dimensions_show_approx_but_position_does_not`.
2. **Strg-Fang über einem Skizzenprofil:** Nachbarkanten hinter einem Profil dürfen das Profil nicht verdrängen (die Regel „Kante hinter Profil gewinnt nicht“ bleibt). Test in Task 9: `neighbour_snaps_do_not_override_a_profile_under_the_cursor`.
3. **Kamera ganz nah, Strecke reicht hinter die Kamera:** Der Weltstrich wird an der Nahebene gekürzt, nicht gespiegelt über das Bild gezogen. Test in Task 10: `segment_crossing_the_near_plane_is_clipped_not_flipped`.
4. **Bildschirm mit Skalierung 150 %:** Strichbreite in Pixeln = Breite in Punkten × `pixels_per_point`, wie beim alten Weg. Test in Task 10: `width_scales_with_pixels_per_point`.
5. **Netzkörper skalieren, während die Krümmungskarte offen ist:** Der Cache darf die alte Krümmung nicht weiterverwenden. Test in Task 7: `scaled_mesh_body_does_not_reuse_stale_curvature`.

---

### Task 1: Kleine Review-Punkte ohne Verhalten (N10.4–N10.7)

**Files:**
- Modify: `crates/planora-render/src/surface_eval.wgsl` (Kommentar Z. 50, Kommentar Z. 147–150)
- Modify: `crates/planora-render/src/gpu.rs` (Test `access_bookkeeping_resets_only_when_idle` Z. 2084–2096)
- Modify: `crates/planora-app/tests/side_field_width.rs` (Kopf Z. 1–5, `settle` Z. 93–111)
- Modify (nur Kommentare): `crates/planora-app/src/app.rs` Z. 476–478, `crates/planora-app/tests/shell_app.rs` Z. 975, `crates/planora-app/tests/about_dialog.rs` Z. 1–3

**Interfaces:** keine neuen.

- [ ] **Step 1: N10.4 Negativtest** in `access_bookkeeping_resets_only_when_idle` ergänzen (heute fehlt der Fall):
```rust
let with_layers = AccessMaps {
    key: 2,
    layers: vec![AccessLayerInput {
        direction: Vec3::Z,
        positions: Arc::new(vec![[0.0; 3]; 3]),
        indices: Arc::new(vec![0, 1, 2]),
    }],
};
// Karten mit Ebenen und ohne Textur: Es gibt zu zeichnen, also nicht zurücksetzen.
assert!(!access_bookkeeping_idle(Some(&with_layers), None));
```
- [ ] **Step 2:** `cargo nextest run -p planora-render --lib -E 'test(/access_bookkeeping/)'` → PASS (Absicherung, kein Fehlverhalten).
- [ ] **Step 3: N10.5** Kommentar über `struct GpuFace` (Z. 50) ersetzen durch: „Eine Zeile der Flächentabelle, Byte für Byte wie `analysis::GpuFace`. Sie muss genau 128 Byte bleiben: Ein neues Feld kann den llvmpipe-Fehler (siehe `basis_d2`) zurückbringen; `analysis_scene.rs` und `analysis_shader.rs` prüfen die Größe.“ Kommentar an `basis_d2` (Z. 147–150) ergänzen: „Belegt ist die Grenze nur für diese Rückgabestruktur (132 Byte falsch, 120 Byte richtig); für Tabellenzeilen ist sie nicht geprüft.“
- [ ] **Step 4: N10.6** `settle` umbauen: fertig erst, wenn **zwei Bilder hintereinander** mit `!mass_cache.busy()` vor und nach dem Bild liefen **und** kein Text des letzten Bilds `tr("properties-computing")` enthält (`texts.iter().all(|t| !t.text.contains(&computing))`). Zähler `idle_frames` (0 bei jedem Auftrag), Frist `MASS_TIMEOUT` bleibt. Doc-Kommentar entsprechend.
- [ ] **Step 5: N10.7** Kommentare umschreiben, die 800×600 als Ziel oder Auslegung nennen:
  - `side_field_width.rs` Kopf Z. 5: „Prüfauflösung ist 1920 × 1080; der Test prüft zusätzlich absichtlich kleinere Fenster (1400 × 900, 1100 × 700, 800 × 600), dunkel und hell.“ `SIZES` (Z. 233) bleibt.
  - `app.rs` Z. 477: „Die Felder sind in Punkten auf die Prüfauflösung 1920 × 1080 ausgelegt und müssen auch in kleineren Fenstern passen; ein Zoom ließe sie dort nicht mehr hineinpassen.“
  - `shell_app.rs` Z. 975: „(die Felder sind in Punkten ausgelegt; ein Zoom ließe sie in kleinen Fenstern nicht passen)“.
  - `about_dialog.rs` Z. 3: „Feldbreite bei der Prüfauflösung 1920 × 1080 und absichtlich bei 1100 × 700 und 800 × 600“.
  - Unverändert, weil sie Verhalten in kleinen Fenstern beschreiben oder Testcode sind: `keymap/overview.rs` Z. 133, `keymap/settings_ui.rs` Z. 143, `balloon_tool.rs` Z. 514/548/1331, `dialog_frame.rs` Z. 215/514 und alle Tests mit `800x600` im Namen.
- [ ] **Step 6:** `cargo nextest run -p planora-app -E 'test(/^side_field_width::/) | test(/^shell_app::/) | test(/^about_dialog::/)'` → PASS; Standardprüfung.
- [ ] **Step 7: Commit** `TP 10 Nacharbeit Task 1: Kleine Review-Punkte (Kommentare, Negativtest, settle)`.

### Task 2: Neuversuch zeichnet nur bei sichtbarem Fenster (N10.3)

**Files:**
- Modify: `crates/planora-render/src/gpu.rs` (neben `access_attempt` Z. 257; Unit-Test im `tests`-Modul ~Z. 2100)
- Modify: `crates/planora-app/src/app.rs` (`access_tick` Z. 628–638)

**Interfaces:**
- Produces: `pub fn access_retry_repaint(attempt: AccessAttempt, minimized: bool) -> bool` – `true` genau bei `attempt == AccessAttempt::Retry && !minimized`.
- Consumes: `ctx.input(|i| i.viewport().minimized == Some(true))` (wie `app.rs` Z. 3614).

- [ ] **Step 1: Failing Test** `retry_repaint_only_while_window_visible` (gpu.rs, Unit-Test):
```rust
assert!(access_retry_repaint(AccessAttempt::Retry, false));
assert!(!access_retry_repaint(AccessAttempt::Retry, true));
assert!(!access_retry_repaint(AccessAttempt::Try, false));
assert!(!access_retry_repaint(AccessAttempt::Skip, false));
```
- [ ] **Step 2:** `cargo nextest run -p planora-render --lib -E 'test(/retry_repaint_only/)'` → FAIL (Funktion fehlt).
- [ ] **Step 3: Implementieren.** In `access_tick` ersetzt `access_retry_repaint(access_attempt(…), minimized)` die Bedingung vor `ctx.request_repaint()`. `request_repaint_after(after)` bleibt (alle 5 s, keine Dauerschleife). Minimiert bleibt der Zustand `Retry` stehen, bis wieder gemalt wird; Doc-Kommentar von `access_tick` ergänzen.
- [ ] **Step 4:** Test → PASS; dazu `cargo nextest run -p planora-app -E 'test(/^access_dialog::/) | test(/^access_layers::/)'`.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 2: Neuversuch zeichnet nur bei sichtbarem Fenster`.

### Task 3: Fenster verbindet sich nach Wiederholen wieder (N10.1)

**Files:**
- Modify: `crates/planora-app/src/inspect_windows.rs` (`edited_gone` Z. 145–152)
- Modify: die sieben Aufrufer: `access_dialog.rs:364`, `comb_dialog.rs:483`, `curvature_map_dialog.rs:475`, `draft_dialog.rs:514`, `iso_dialog.rs:720`, `min_radius_dialog.rs:410`, `zebra_dialog.rs:413` (je Dialogstruktur ein Feld)
- Test: `crates/planora-app/tests/analysis_undo.rs` (`redo_after_undo_keeps_the_window_new` Z. ~385 wird ersetzt)

**Interfaces:**
- Produces (ersetzt `edited_gone`):
```rust
/// Stimmt das Fenster mit der bearbeiteten Analyse ab (jedes Bild): verschwindet sie,
/// merkt `gone` ihre Kennung, `editing` wird `None`, `message` der Hinweis; kommt sie durch
/// Wiederholen oder Rückgängig zurück, wird wieder sie bearbeitet und der Hinweis verschwindet.
pub fn track_edited(
    editing: &mut Option<u32>,
    gone: &mut Option<u32>,
    message: &mut Option<String>,
    exists: impl Fn(u32) -> bool,
)
```
- Jeder der sieben Dialoge bekommt `pub gone_id: Option<u32>` (Vorgabe `None`); `exists` ist die heutige Prüfung am Aufrufort (etwa `state.document.analysis(id).and_then(|a| a.curvature()).is_some()`).

- [ ] **Step 1: Failing Test** `redo_after_undo_relinks_the_window` (ersetzt `redo_after_undo_keeps_the_window_new`), Schleife über alle `WINDOWS` (sieben):
```rust
a.undo_key();
assert_eq!((w.editing)(a.t()), Some(None), "{}: gone after undo", w.name);
let f = a.redo_key(); // liefert das Bild (Frame) wie undo_key, Z. 197–203
assert_eq!(a.analyses().len(), 1, "{}: redo brought it back", w.name);
assert_eq!((w.editing)(a.t()), Some(Some(id)), "{}: window edits it again", w.name);
assert!(!f.has(&tr("analysis-gone-recreate")), "{}: hint gone", w.name);
assert!((w.changed)(a.t()), "{}: input kept", w.name);
a.click_text(&tr("analysis-ok"));
assert_eq!(a.analyses().len(), 1, "{}: OK creates no second analysis", w.name);
assert!((w.stored_changed)(&a.analyses()[0]), "{}: OK stores the edit", w.name);
```
  `undo_removing_the_edited_analysis_keeps_window_and_inputs` bleibt unverändert grün.
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^analysis_undo::/)'` → FAIL (heute legt OK eine zweite an).
- [ ] **Step 3: Implementieren** wie oben; an allen sieben Stellen `if gone { edited_gone(…) }` durch `track_edited(&mut dialog.editing, &mut dialog.gone_id, &mut dialog.gone_message, |id| …)` ersetzen. Ein Wiederverbinden setzt die Vorschau nicht zurück (die Eingaben des Fensters bleiben).
- [ ] **Step 4:** `analysis_undo::` → PASS.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 3: Analysefenster verbinden sich nach Wiederholen wieder`.

### Task 4: Griffe unter der Maus deutlich (N4)

**Files:**
- Modify: `crates/planora-app/src/plane_grip.rs` (`paint_one` Z. 331–375)
- Test: `crates/planora-app/tests/plane_grip.rs`

**Interfaces:**
- Produces:
```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GripLook { pub width: f32, pub head_len: f32, pub head_half: f32, pub disc: f32, pub halo_width: f32 }
/// Maße eines Griffs; `busy` = unter dem Zeiger oder im Zug (`PlaneGrip::busy`).
pub fn grip_look(busy: bool) -> GripLook
```
- Werte: kalt `{ width: 2.0, head_len: 12.0, head_half: 6.0, disc: 3.5, halo_width: 0.0 }`; heiß `{ width: 4.0, head_len: 16.8, head_half: 8.4, disc: 4.9, halo_width: 10.0 }`. Halo: Auswahlfarbe `col.selected` mit Deckkraft `HALO_ALPHA: u8 = 90`, unter Linie/Bogen gezeichnet (gleicher Pfad, `halo_width`). Farbe heiß: dunkel `lighten(col.selected)`, hell `col.selected` (Aufhellen senkt im Hellmodus den Kontrast). Gilt für Abstand und Winkel, also alle `PlaneGrip`-Griffe. `HIT_PX` bleibt.

- [ ] **Step 1: Failing Test** `hot_grip_is_wider_larger_and_has_a_halo`:
```rust
let (cold, hot) = (plane_grip::grip_look(false), plane_grip::grip_look(true));
assert_eq!((cold.width, hot.width), (2.0, 4.0));
assert!((hot.head_len - cold.head_len * 1.4).abs() < 1e-6);
assert!((hot.disc - cold.disc * 1.4).abs() < 1e-6);
assert_eq!(cold.halo_width, 0.0);
assert!(hot.halo_width > hot.width);
```
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(=plane_grip::hot_grip_is_wider_larger_and_has_a_halo)'` → FAIL.
- [ ] **Step 3: Implementieren:** `paint_one` liest alle Maße aus `grip_look(g.busy())`.
- [ ] **Step 4:** `plane_grip::` und `section_tool::` → PASS.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 4: Griffe unter der Maus deutlich hervorheben`.

### Task 5: Netz importieren prüft bei jedem Wählen neu (N5)

**Files:**
- Modify: nach Befund `crates/planora-app/src/import_dialog.rs` (`show_in` Z. 231–359) und/oder `crates/planora-app/src/file_chooser.rs` (`show_body` Z. 734–872, `confirm` Z. 680–710)
- Test: `crates/planora-app/tests/import_dialog.rs`

**Interfaces:** keine neuen öffentlichen; Testhelfer `struct Rig { ctx: egui::Context, dir: Option<PathBuf>, places: Places }` mit `fn frame(&mut self, d: &mut ImportDialog, s: &mut AppState, events: Vec<egui::Event>) -> Vec<Seen>` (ein Kontext über alle Bilder, wie `Harness` in `file_chooser_folder.rs` Z. 62–150).

- [ ] **Step 1: Failing Test** `choosing_the_same_file_again_rechecks_it`: `teil.stl` = `cube()` schreiben; Eintrag „teil.stl“ doppelklicken (Lage aus den Texten des Bilds), `d.tick(true)`, Bild → Prüfung zeigt geschlossen (`d.loaded.as_ref().unwrap().report.closed`). Datei mit offenem Netz überschreiben (`indices.truncate(33)` wie Z. 243); erneut doppelklicken, `tick(true)`, Bild:
```rust
let l = d.loaded.as_ref().expect("read again");
assert!(!l.report.closed, "the check shows the new file state");
```
  Zweite Variante im selben Test: Einfachklick auf den Eintrag und Klick auf `tr("chooser-open")`.
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(=import_dialog::choosing_the_same_file_again_rechecks_it)'` → FAIL (Befund 5).
- [ ] **Step 3: Ursache finden**, in dieser Reihenfolge prüfen und das Ergebnis im Commit-Text nennen:
  1. Läuft der Körper-Closure von `show_with_footer` mehr als einmal je Bild und überschreibt ein späterer Lauf `body_action` mit `ChooserAction::None`? Behebung: `body_action` nur setzen, wenn die neue Aktion nicht `None` ist (gilt auch für `footer_action`).
  2. Meldet `FileChooser` bei einem Eintrag, dessen Name schon in `file_name` steht, kein `Chosen` (Doppelklick- oder Klickzustand, `select`)? Behebung in `file_chooser.rs` an der gefundenen Stelle; `file_chooser_folder.rs` bleibt grün.
  3. Liest `planora_exchange::import_file` (`crates/planora-exchange/src/file.rs:133`) aus einem Zwischenspeicher? Behebung dort.
  Trifft keiner zu: Ablauf mit `eprintln!` im Test verfolgen, bis die Stelle gefunden ist; die Ausgaben vor dem Commit entfernen.
- [ ] **Step 4:** Test → PASS; dazu `import_dialog::`, `file_chooser_folder::`, `file_dialog_size::`, `file_places_layout::`.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 5: Netz importieren prüft bei jedem Wählen neu`.

### Task 6: Rückfall plant die Texturgrenze ein (N7)

**Files:**
- Modify: `crates/planora-render/src/analysis.rs` (`AnalysisLimits` Z. 556–590, `for_device` Z. 598, `plan_upload` Z. 709–748)
- Test: `crates/planora-render/tests/analysis_scene.rs` (neben `upload_plan_takes_the_bodies_that_fit_in_order` Z. 843)

**Interfaces:**
- Produces: neues Feld `pub max_texture_dimension_2d: u32` in `AnalysisLimits` (Vorgabe `u32::MAX`, `for_device`: `limits.max_texture_dimension_2d`). In `plan_upload` gilt ein Körper nur als passend, wenn zusätzlich bei `limits.vertex_evals` gilt: `crate::gpu::vertex_eval_size(ends.vertices, limits.max_texture_dimension_2d).is_some()`.
- Consumes: `pub fn vertex_eval_size(count: usize, max_dim: u32) -> Option<(u32, u32)>` (gpu.rs Z. 321).

- [ ] **Step 1: Failing Test** `upload_plan_respects_the_vertex_texture_limit` (Aufbau wie Z. 843–870, `vertex_evals: true`):
```rust
let two = full.body_ends[1].vertices;
let dim = (1..=u32::MAX).find(|&d| vertex_eval_size(two, d).is_some()).unwrap();
assert!(vertex_eval_size(full.body_ends[2].vertices, dim).is_none(), "test needs a limit between body 2 and 3");
let small = AnalysisLimits { max_texture_dimension_2d: dim, ..limits };
let report = plan_upload(&full, &small);
assert_eq!(report.uploaded, vec![0, 1]);
assert_eq!(report.too_large, vec![2]);
let mut cut = full.clone();
cut.keep_bodies(report.uploaded.len());
// Keiner wird grau: die Eckenwerte der behaltenen Körper passen in die Textur.
assert!(vertex_eval_size(cut.vertex_evals.len(), dim).is_some());
```
  Ohne Rückfall (`vertex_evals: false`) ändert die Grenze nichts: `plan_upload(&full, &AnalysisLimits { vertex_evals: false, ..small }).uploaded == vec![0, 1, 2]`.
- [ ] **Step 2:** `cargo nextest run -p planora-render -E 'test(/^analysis_scene::upload_plan/)'` → FAIL (Feld fehlt).
- [ ] **Step 3: Implementieren** wie oben. Die App braucht keine Änderung: `zebra::rebuild` meldet zu große Körper schon über `upload.too_large` („nicht alle Körper“).
- [ ] **Step 4:** `analysis_scene::`, `analysis_gpu::`, `analysis_pipeline::` → PASS.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 6: Rückfall plant die Texturgrenze ein`.

### Task 7: Netzkrümmung nur bei Bedarf, mit Cache (N6)

**Files:**
- Modify: `crates/planora-render/src/analysis.rs` (`AnalysisBody` Z. 752, Netzzweig in `build_analysis` Z. 1028–1041 und Z. 1065–1074, `mesh_vertex_curvatures` Z. 1092)
- Modify: `crates/planora-app/src/zebra.rs` (`ZebraMemo` Z. 94, `analysis_bodies` Z. 338, `rebuild` Z. 422)
- Modify: alle Literale `AnalysisBody { … }` (14 Stellen, `grep -rn "AnalysisBody {" crates`): Feld `curvature` ergänzen
- Test: `crates/planora-app/tests/curvature_view.rs`, `crates/planora-render/tests/analysis_scene.rs`

**Interfaces:**
- Produces (render):
```rust
pub type MeshCurvatures = Arc<[Option<(f32, f32)>]>;
/// Diskrete Hauptkrümmungen je Netzpunkt (wie bisher), zählt jeden Aufruf mit.
pub fn mesh_vertex_curvatures(mesh: &Mesh) -> MeshCurvatures;
#[doc(hidden)] pub fn mesh_curvature_runs() -> usize; // thread_local Cell, wie COMB_PIECE_BUILDS
```
  `AnalysisBody` bekommt `pub curvature: Option<MeshCurvatures>`. Netzkörper mit `None`: Ecken bekommen `uv = [VERTEX_INVALID_K; 2]`, im Rückfall `VertexEval::NONE`; die Zeile `MESH_VERTEX_CURVATURE` bleibt. `build_analysis` ruft `mesh_vertex_curvatures` nie selbst.
- Produces (app): `ZebraMemo` bekommt `mesh_curvatures: HashMap<(BodyRef, u64), MeshCurvatures>` (Schlüssel: `Body.source`, `Body.stamp`). `analysis_bodies(bodies, entries, kinds, cache)` setzt `curvature` nur für Netzkörper mit `kinds[slot]` ∈ {`SurfaceKind::Curvature`, `SurfaceKind::MinRadius`}; fehlt der Eintrag, wird er berechnet und gemerkt. Nach jedem `rebuild` fallen Einträge weg, deren Schlüssel kein gebauter Körper mehr hat (anderer Stand = anderer Schlüssel, also verworfen).

- [ ] **Step 1: Failing Tests.**
  - App `zebra_on_a_mesh_body_computes_no_curvature`: wie `mesh_body_gets_discrete_curvature_colours` (Z. 446) einen Netzkörper anlegen, `a.zebra_on(&[mesh])`; `assert_eq!(mesh_curvature_runs(), 0)`.
  - App `two_curvature_rebuilds_compute_once`: `curvature_on(&[mesh])`, dann einen zweiten Neubau erzwingen (zweiten Würfel ein- und ausblenden, `settle`); `assert_eq!(mesh_curvature_runs(), 1)`; Farben wie Z. 470 weiter gültig.
  - App `scaled_mesh_body_does_not_reuse_stale_curvature` (Review Focus 5): Kugel r 5 mit Krümmungskarte, dann `set_mesh_transform` mit Maßstab 2; `mesh_curvature_runs() == 2`, und das mittlere `v.uv[0]` ist danach halb so groß wie vorher (±20 %).
  - Render `mesh_body_without_curvature_gets_invalid_k`: `AnalysisBody { solid: None, curvature: None, … }` → alle Ecken `uv == [VERTEX_INVALID_K; 2]`, `mesh_curvature_runs() == 0`.
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^curvature_view::/)'` → FAIL (Zähler fehlt).
- [ ] **Step 3: Implementieren** wie oben.
- [ ] **Step 4:** `curvature_view::`, `zebra_*`, `analysis_*` beider Crates → PASS.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 7: Netzkrümmung nur bei Bedarf, mit Cache`.

### Task 8: Position und Abmessungen aus der genauen Geometrie (N1)

**Files:**
- Create: `crates/planora-kernel/src/bounds.rs`; `pub mod bounds;` in `crates/planora-kernel/src/lib.rs` (nach Z. 4)
- Modify: `crates/planora-app/src/state.rs` (`Body` Z. 189–212, `make_body` Z. 3165–3190, neue Methode bei `move_body` Z. 2878), `crates/planora-app/src/mesh_body.rs` (Literal Z. 87), `crates/planora-app/src/properties.rs` (`body()` Z. 1044–1089)
- Test: Create `crates/planora-kernel/tests/bounds.rs`, Create `crates/planora-app/tests/body_extent.rs` (beide → `python tools/bundle-tests.py`), Modify `crates/planora-app/tests/properties_dialog.rs`

**Interfaces:**
- Produces (kernel):
```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExactBounds { pub min: DVec3, pub max: DVec3, pub exact: bool }
/// Genaue Hülle: Vereinigung aus Ecken, genauen Kantenhüllen (Kreis/Ellipse über ihre
/// Scheitel, NURBS über Kurvenpunkte), `points` (Netzpunkte) und den Extrempunkten im Inneren
/// von Kugel- und Torusflächen, soweit sie in der beschnittenen Fläche liegen.
/// `exact == false`, sobald eine NURBS-Fläche oder NURBS-Kante beteiligt ist.
pub fn exact_bounds(solid: &Solid, points: &[DVec3], tol: &Tolerance) -> Option<ExactBounds>
```
- Regeln: Kanten wie `planora-drawing/src/section.rs` `curve_bounds` (Z. 112–150), aber NURBS-Kanten über 64 Kurvenpunkte statt Kontrollpunkte (Kontrollpunkte lägen außen → zu groß, also „still falsch“). Kugel: 6 Punkte `origin ± r·e_k`; Torus mit Achse `z`: für Richtung `d = ±e_k`, `d⊥ = d − (d·z)z`; ist `|d⊥| > 1e-12`: Punkt `origin + R·d⊥/|d⊥| + r·d`; sonst 16 gleich verteilte Punkte des Kreises `origin + R·ρ + r·d` (ρ ⊥ z); liegt dabei keiner in der Fläche, `exact = false`. „In der Fläche“: `boolean::uv::point_in_face(&face_geom(solid, f), p, tol) != Containment::Outside`. Ebene, Zylinder, Kegel liefern keine Innenpunkte.
- Produces (app): `Body` bekommt `pub exact_bounds: Option<ExactBounds>` (B-Rep: aus `make_body` mit `mesh.positions` und `self.kernel.tolerance`; Netzkörper: `None`). `pub fn body_extent(&self, index: usize) -> Option<ExactBounds>`: B-Rep → `exact_bounds`, sonst `ExactBounds { min, max: bounds, exact: false }`; Netzkörper → `bounds` mit `exact: true`. `Body.bounds` bleibt unverändert (Zeichnen, Bildausschnitt, Auswahl, Bereichsprüfung in `move_body_with`).
- `properties.rs` `body()`: `size` und `min` aus `state.body_extent(index)`; Abmessungen `if exact { times(size) } else { format!("≈ {}", times(size)) }`; Positionsfelder ohne Zeichen, `moved = to − extent.min`. `mesh_body()` bleibt bei `bounds`.
- Unverändert: `planora-feature/src/plane_rect.rs` `solid_bounds`, `drawing_state.rs` `exact_bounds`, `planora-drawing/src/section.rs` `solid_bounds` (Entscheidung: diese ist eine sichere Obergrenze mit Kontrollpunkten und ganzer Kugel; mit der neuen Funktion änderten sich ihre Ergebnisse).

- [ ] **Step 1: Failing Tests (kernel `bounds.rs`).**
```rust
// Zylinder r 15, Höhe 10: Abmessungen 30 ± 1e-9, genau.
let b = exact_bounds(&make_cylinder(15.0, 10.0, &tol).unwrap(), &[], &tol).unwrap();
assert!(((b.max - b.min) - DVec3::new(30.0, 30.0, 10.0)).abs().max_element() < 1e-9);
assert!(b.exact);
```
  - `sphere_r20_is_40_cubed`: `make_sphere(20.0)` → Größe (40, 40, 40) ± 1e-9, genau.
  - `torus_extremes_inside_the_face`: `make_torus(10.0, 3.0)` → (26, 26, 6) ± 1e-9, genau.
  - `filleted_box_keeps_its_box`: Quader 10, Kante „Deckel“/„Wand 1“ mit Radius 2 verrundet (Helfer wie `blend_api.rs` Z. 13–40) → min 0, max 10 je Achse ± 1e-9, genau.
  - `nurbs_face_is_not_exact`: Quader, dessen erste Fläche `common::nurbs_cylinder_surface(…)` trägt → `exact == false`.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^bounds::/)'` → FAIL.
- [ ] **Step 3: Kernel implementieren.**
- [ ] **Step 4: Failing Tests (app `body_extent.rs`).**
  - `cylinder_r15_dimensions_are_exactly_30`: `create_cylinder(15.0, 10.0)`; `body_extent(0)` Größe x/y 30 ± 1e-9; die Netzhülle `bounds` bleibt kleiner (heute 29,95).
  - `setting_the_position_puts_the_exact_hull_there`: `move_body(0, DVec3::splat(5.0) - e.min)`; neues `body_extent(0).min` = (5, 5, 5) ± 1e-9.
  - `sphere_r20_is_40_cubed_in_the_app`.
  - Properties (`properties_dialog.rs`) `freeform_body_dimensions_show_approx_but_position_does_not` (Review Focus 1): Körper aus `degree8_cylinder(5.0, 10.0)` wie `App::add_step_body` in `curvature_view.rs` Z. 522–564; Eigenschaftenfenster: Text der Abmessungen beginnt mit „≈ “, kein Positionsfeld enthält „≈“; Eingabe 5 in „Position x“ verschiebt den Körper so, dass `body_extent(i).min.x` = 5 ± 1e-9.
- [ ] **Step 5:** `cargo nextest run -p planora-app -E 'test(/^body_extent::/) | test(/^properties_dialog::/)'` → FAIL.
- [ ] **Step 6: App implementieren.**
- [ ] **Step 7:** PASS; dazu `boolean_state::`, `measure_target::`, `mesh_body_state::`, `mesh_body_ui::`, `properties_dialog::` und `planora-drawing` komplett.
- [ ] **Step 8:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 8: Position und Abmessungen aus der genauen Geometrie`.

### Task 9: Strg-Fang – sichtbar vor verdeckt (N2)

**Files:**
- Modify: `crates/planora-render/src/pick.rs` (neben `pick_edge_sliced` Z. 158)
- Modify: `crates/planora-app/src/measure_target.rs` (`measure_pick` Z. 343–379, `with_snap` Z. 561–575, `snapped` Z. 755–779; neue Hilfen nach `snap_candidates` Z. 803)
- Test: `crates/planora-app/tests/section_measure.rs` (Helfer `tube`, `cut` Z. 31–86), `crates/planora-app/tests/measure_target.rs`, Unit-Tests im Modul `measure_target`

**Interfaces:**
- Produces (render): `pub fn edges_near(mesh: &Mesh, camera: &OrbitCamera, viewport: Vec2, cursor: Vec2, reach_px: f32, cuts: Cuts) -> Vec<Id<Edge>>` – Kanten, deren Bildschirmhülle (über alle nicht weggeschnittenen Punkte von `edge_lines`, um `reach_px` erweitert) den Cursor enthält.
- Produces (app):
```rust
const SNAP_NEIGHBOUR_PX: f32 = 12.0;   // Reichweite der Nachbarkandidaten (mit Strg)
const SNAP_VISIBLE_SLACK_PX: f32 = 4.0;
const SNAP_TIE_PX: f32 = 0.5;
const CIRCLE_VISIBILITY_SAMPLES: usize = 16;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapCandidate { pub px: f32, pub visible: bool, pub depth: f64 }
/// Bester = kleinster `px`; unter allen mit `px ≤ best + 4` gewinnen sichtbare; darunter der
/// kleinste `px`, bei Unterschied ≤ 0,5 px der mit kleinerem `depth`. Kein sichtbarer im
/// Fenster: derselbe Vergleich über alle.
#[doc(hidden)] pub fn choose_snap(c: &[SnapCandidate]) -> Option<usize>
```
- Kandidaten: Fangpunkte des Elements unter der Maus (Reichweite: Strg `∞`, sonst `PICK_VERTEX_PX` = 8) plus Fangpunkte aller Modellkanten aus `edges_near(…, SNAP_NEIGHBOUR_PX, state.active_cuts())` je sichtbarem B-Rep-Körper und aller Schnittkanten (`section_cache.edge_paths`, gleiche Hüllenregel), Reichweite mit Strg 12 px, ohne Strg 8 px. Eine Kreisfläche liefert ihre Mitte über ihre Randkreiskante (gleicher Punkt). Weggeschnittene Punkte (`active_cuts().cuts(p)`) fallen weg, außer Punkten von Schnittkanten.
- Nachbarkandidaten nur, wenn das Ziel `None`, `Edge`, `Face` oder `SectionEdge` ist; bei Skizzenkurve, Profil, Symbol unverändert (Review Focus 2). Umschalt: wie heute kein Fang. Ist das Ziel `None` und gibt es Kandidaten, wird ein Punkt gefangen.
- Sichtbarkeit: Strahl durch den Bildpunkt von `p` (`ray`), `front = body_hit_distance(o, d, active_cuts())`, `t = (p − o)·d / |d|²`, sichtbar bei `t > 0 && t <= front + depth_tolerance(t)` (wie `section_edge_under` Z. 494). Kreismitte: sichtbar, wenn einer von 16 gleich verteilten Kreispunkten sichtbar ist. Punkte auf Schnittkanten und Mitten von Schnittkreisen: immer sichtbar. `depth = t`.

- [ ] **Step 1: Failing Tests.**
  - Unit `choose_snap_prefers_visible_within_four_pixels`: `[{px: 1.0, visible: false, depth: 1.0}, {px: 4.5, visible: true, depth: 9.0}]` → `Some(1)`; mit `px: 5.5` statt 4.5 → `Some(0)`; Gleichstand `[{2.0, true, 9.0}, {2.3, true, 3.0}]` → `Some(1)`; nur verdeckt → kleinster `px`.
  - `section_measure.rs::ctrl_near_the_centre_snaps_the_section_circle_from_above`: `tube()`, Kamera senkrecht von oben (`look_along(-Vec3::Z, Vec3::Y)`), `cut(&mut s, 15.0)`, Cursor 2 px neben dem Bild von (0, 0, 15), `Mods { ctrl: true, .. }` → `MeasureTarget::Point { at, snap: Some(SnapKind::Center), .. }` mit `at.distance(DVec3::new(0.0, 0.0, 15.0)) < 1e-6`.
  - `section_measure.rs::without_section_ctrl_snaps_the_top_centre`: wie oben ohne Schnitt → (0, 0, 20) ± 1e-6.
  - `measure_target.rs::a_lone_hidden_point_is_still_snapped`: `cube()`, Cursor auf dem Bild der verdeckten Ecke (0, 10, 0), Strg → Punkt (0, 10, 0) ± 1e-9. Liegt in dieser Ansicht ein sichtbarer Fangpunkt näher als 12 px, die Kamera im Test verschieben, nicht die Regel.
  - `measure_target.rs::neighbour_snaps_do_not_override_a_profile_under_the_cursor`: Aufbau wie `edge_behind_a_profile_does_not_win` (Z. 650), Strg → Ergebnis ist das Profil wie heute.
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^section_measure::/) | test(/^measure_target::/)'` und `--lib -E 'test(/choose_snap/)'` → FAIL.
- [ ] **Step 3: Implementieren** wie oben.
- [ ] **Step 4:** PASS; dazu alle `measure_*`, `section_*` in `planora-app/tests` und `pick` in `planora-render`.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 9: Strg-Fang sichtbar vor verdeckt`.

### Task 10: Weltstriche mit Breite im Shader (N8, Teil 1: planora-render)

**Files:**
- Create: `crates/planora-render/src/world_stroke.rs`, `crates/planora-render/src/world_stroke.wgsl`; `pub mod world_stroke;` und Re-Exporte in `crates/planora-render/src/lib.rs`
- Modify: `crates/planora-render/src/gpu.rs` (`GpuScene`-Felder Z. 601–640, `new` Z. 1007–1050 neben `stroke_pipeline`, `upload_strokes` Z. 1718, Zeichnen Z. 1833, `ViewportCallback` Z. 1945, `prepare` Z. 1977)
- Modify: Literale `ViewportCallback { … }` in `tests/analysis_gpu.rs` Z. 1461/1970, `tests/section_cap_gpu.rs` Z. 202 (`world_strokes: None`)
- Test: Create `crates/planora-render/tests/world_stroke.rs` (→ `python tools/bundle-tests.py`)

**Interfaces:**
- Produces:
```rust
pub const SEGMENT_KEEP_CUT: u32 = 1; // Schnittebene gilt nicht (Zähne; ihr Fuß entscheidet)
pub const WORLD_CUT_EPS: f32 = 1e-4; // mm
#[repr(C)] #[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct WorldSegment { pub a: [f32; 3], pub b: [f32; 3], pub color: [f32; 4], pub width_pt: f32, pub flags: u32 } // 48 B
#[derive(Clone, Debug, Default)]
pub struct WorldStrokes { pub segments: Vec<WorldSegment>, pub version: u64 }
impl WorldStrokes { pub fn push_path(&mut self, path: &[DVec3], width_pt: f32, color: [f32; 4], flags: u32) }
#[repr(C)] #[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WorldStrokeUniform { pub view_proj: [[f32; 4]; 4], pub cut: [f32; 4], pub size_px: [f32; 2], pub pixels_per_point: f32, pub depth_bias: f32 } // 96 B
impl WorldStrokeUniform { pub fn new(view: &StrokeView, cut: Option<(DVec3, DVec3)>) -> Self }
pub struct WorldStrokeDraw { pub strokes: Arc<WorldStrokes>, pub uniform: WorldStrokeUniform }
/// CPU-Spiegel von `vs_world_stroke` (für Tests); `None`, wenn die Strecke ganz hinter der Kamera liegt.
pub fn expand_cpu(seg: &WorldSegment, u: &WorldStrokeUniform) -> Option<[StrokeVertex; 6]>
```
  `ViewportCallback` bekommt `pub world_strokes: Option<WorldStrokeDraw>`.
- Shader `vs_world_stroke` (Instanz = Strecke, `vertex_index` 0..6 = zwei Dreiecke): `a`, `b` mit `view_proj` projizieren; liegt ein Ende hinter der Nahebene, wird es auf der Strecke bis zur Grenze verschoben (dieselben Grenzen wie `clip_segment`, `stroke.rs` Z. 191–219); beide dahinter: entartetes Dreieck. Bildschirmpunkte wie `StrokeView::screen`, Tiefe wie `biased_depth`. Halbe Breite `width_pt · pixels_per_point / 2 + STROKE_FEATHER_PX`; quer verschoben um ±Halbbreite, längs an beiden Enden um die halbe Linienbreite verlängert (eckiger Abschluss statt Verbindungsstücken). `edge` = ±1 quer. Ausgabe `clip = vec4(ndc.xy · w, depth · w, w)` mit `w` des Endpunkts (perspektivisch richtige Weltposition), Weltposition als Varying.
- `cut = [n, −n·o]` mit `n` = Normale der weggeschnittenen Seite; ohne Schnitt `[0, 0, 0, −1]`. `fs_world_stroke`: `discard`, wenn `flags & SEGMENT_KEEP_CUT == 0` und `dot(cut.xyz, world) + cut.w > WORLD_CUT_EPS`; Deckkraft wie `fs_stroke` (`stroke_alpha`).
- GPU: `world_stroke_pipeline` (Instanzpuffer, eigene Bind-Gruppe mit dem Uniform, Tiefe und Mischung wie `stroke_pipeline`). Der Instanzpuffer wird nur neu beschrieben, wenn `strokes.version` vom zuletzt hochgeladenen abweicht (Kapazität wächst wie `stroke_capacity`; über `max_buffer_size / 48` einmal `protokoll::warn` wie `stroke_limit_warned`); das Uniform jedes Bild. Gezeichnet direkt **vor** den CPU-Strichen (Z. 1833), damit Skizzen und Messlinien darüber liegen. Slice wirkt nicht (wie bei den CPU-Strichen).

- [ ] **Step 1: Failing Tests** (`world_stroke.rs`):
  - `segment_and_uniform_sizes`: `size_of::<WorldSegment>() == 48`, `size_of::<WorldStrokeUniform>() == 96`.
  - `quad_width_and_depth_match_the_cpu_stroke`: gerade Strecke quer im Bild, `StrokeView` 1920×1080, ppp 1; Abstand der beiden Querecken eines Endes in Pixeln = `width_pt + 2 · STROKE_FEATHER_PX` ± 1e-3; Tiefe jedes Endes = Tiefe der Ecken desselben Endes aus `push_stroke` ± 1e-6.
  - `width_scales_with_pixels_per_point` (Review Focus 4): ppp 1,5 → Querabstand `1.5 · width_pt + 2 · STROKE_FEATHER_PX`.
  - `segment_crossing_the_near_plane_is_clipped_not_flipped` (Review Focus 3): `a` vor, `b` hinter der Kamera → alle Ecken haben `w > 0` und liegen auf der Seite von `a` im Bild (kein Vorzeichenwechsel der Bildrichtung); beide hinter → `None`.
  - GPU `cut_plane_discards_only_unflagged_segments`: zwei waagerechte Strecken über `x = 0` (eine mit `SEGMENT_KEEP_CUT`), Schnitt verwirft `x > 0`; Offscreen-Bild wie `render` in `section_cap_gpu.rs` Z. 74: links beide Farben, rechts nur die markierte.
  - GPU `instances_upload_only_on_new_version`: zwei Bilder mit gleicher `version` und anderer Kamera → `GpuScene::world_stroke_uploads()` (`#[doc(hidden)]`, Zähler) bleibt 1.
- [ ] **Step 2:** `cargo nextest run -p planora-render -E 'test(/^world_stroke::/)'` → FAIL.
- [ ] **Step 3: Implementieren** wie oben.
- [ ] **Step 4:** `world_stroke::`, `section_cap_gpu::`, `analysis_gpu::`, `stroke` → PASS.
- [ ] **Step 5:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 10: Weltstriche mit Breite im Shader`.

### Task 11: Kämme und Isolinien über Weltstriche, Messtest „Drehen“ (N8, Teil 2: planora-app)

**Files:**
- Modify: `crates/planora-app/src/shape_view.rs` (`sync` Z. 243, `section_cut` Z. 322, `strokes` Z. 538 bleibt als CPU-Bezugsweg), `crates/planora-app/src/state.rs` (neues Feld), `crates/planora-app/src/viewport.rs` (Z. 1329 und Literal Z. 1340)
- Test: `crates/planora-app/tests/shape_view.rs`, `crates/planora-app/tests/shape_section.rs`, `crates/planora-app/tests/stroke_timing.rs`

**Interfaces:**
- Consumes: Task 10.
- Produces: `AppState.shape_world: Option<Arc<WorldStrokes>>` mit Schlüssel `(Vec<(Owner, Arc<ShapeDrawn>)>` per `Arc::ptr_eq`, Schnitt `Option<(DVec3, DVec3)>`, `dark`)`; `shape_view::sync` baut neu nur bei geändertem Schlüssel, `version` aus einem fortlaufenden Zähler. `pub fn world_strokes(state: &AppState) -> Option<Arc<WorldStrokes>>`; `pub fn section_cut(state: &AppState) -> Option<(DVec3, DVec3)>` (öffentlich).
- Aufbau je Besitzer (sortiert wie heute): U-/V-Linien und Hüllen **ungeschnitten** mit `flags = 0` (Schnitt im Shader), Zähne mit Fuß auf der weggeschnittenen Seite fallen auf der CPU weg (Regel aus `cut_drawn` Z. 413–419), übrige Zähne mit `SEGMENT_KEEP_CUT`. Breiten/Farben wie `strokes()` (`ISOCURVE_WIDTH`, `COMB_TOOTH_WIDTH`, `COMB_HULL_WIDTH`, `ISOCURVE_U/V`, `comb`).
- `viewport.rs`: `shape_view::strokes(…)` entfällt dort; `ViewportCallback.world_strokes = world_strokes(state).map(|s| WorldStrokeDraw { strokes: s, uniform: WorldStrokeUniform::new(&view, section_cut(state)) })`. Skizzen, Raster, Profile, Ebenen behalten den CPU-Weg.

- [ ] **Step 1: Failing Tests.**
  - `shape_view.rs::world_strokes_are_built_once_per_geometry_state`: nach `frame`, `let a = world_strokes(&s).unwrap()`; `s.camera.yaw += 0.3; shape_view::sync(&mut s)`; `Arc::ptr_eq(&a, &world_strokes(&s).unwrap())`. Nach Änderung des Kamm-Maßstabs: neue `version`.
  - `shape_view.rs::world_segments_match_the_drawn_lines`: Zylinder mit Isokurven und Kamm; Zahl der Segmente je Farbe = Σ(`len − 1`) der Linien bzw. Zähne + Hüllenstrecken aus `drawn`.
  - `shape_section.rs::world_teeth_follow_cut_drawn`: Aufbau wie `comb_teeth_on_the_cut_side_are_dropped` (Z. 116); Segmente mit `SEGMENT_KEEP_CUT` = `drawn_cut(s, owner).comb.teeth.len()`; Liniensegmente = ungeschnittene Zahl.
  - Alle bestehenden Tests in `shape_view.rs` und `shape_section.rs` bleiben unverändert grün (`strokes()` bleibt der CPU-Bezugsweg).
- [ ] **Step 2:** `cargo nextest run -p planora-app -E 'test(/^shape_view::/) | test(/^shape_section::/)'` → FAIL.
- [ ] **Step 3: Implementieren** wie oben.
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Messtest** in `stroke_timing.rs`, `stroke_world_curved_combs` (ignored): Szene `scene_of(true)` + `add_analyses_of(&mut s, true)`; Fall „stehend“ je Bild `shape_view::sync` + `world_strokes` + `WorldStrokeUniform::new`; Fall „Drehen“ dasselbe mit `s.camera.yaw += 0.01` je Bild; danach beide Fälle mit Querschnitt bei z = 5 (wie Z. 297–303). Zum Vergleich läuft `stroke_cost_curved_combs` unverändert weiter. Ausgabe über `measure`, keine Schwelle.
- [ ] **Step 6:** `cargo nextest run -p planora-app --cargo-profile release --run-ignored only --no-capture -E 'test(/^stroke_timing::stroke_/)'`; die Mediane (alt, stehend, Drehen, je mit/ohne Schnitt) in den Commit-Text.
- [ ] **Step 7:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 11: Kämme und Isolinien über Weltstriche`.

### Task 12: Pipeline-Bau beim Start – messen, dann entscheiden (N9)

**Files:**
- Create: `crates/planora-render/tests/pipeline_timing.rs` (→ `python tools/bundle-tests.py`)
- Nur bei Umbau: `crates/planora-render/src/gpu.rs` (`GpuScene` Z. 601, `install` Z. 683, `new` Z. 772–1165, Zeichnen der Analyse/Kappen), `crates/planora-app/src/main.rs` (`NativeOptions` Z. 63), `crates/planora-render/tests/analysis_gpu.rs`

**Interfaces:**
- Messung: `scene_pipelines_build_time` (ignored): Instanz und Adapter wie egui-wgpu 0.37 beim Programmstart (Backends und Leistungswahl aus dem Quelltext von `egui-wgpu` unter `~/.cargo/registry` übernehmen), Gerät mit `adapter.limits()`, Zeit von `GpuScene::new(&device, wgpu::TextureFormat::Bgra8Unorm, exact_from(&adapter, &device))`; Ausgabe `eprintln!("pipelines: backend {:?}, adapter {}, {:.1} ms", …)`.
- Nur bei Umbau: `struct LazyPipelines { analysis, access…, cap_mark, cap_fill, cap_reset }` (die heutigen Felder), `GpuScene.lazy: Option<LazyPipelines>`, gebaut in `prepare` beim ersten Bild mit `analysis`, `section` oder Zugänglichkeitskarten; `#[doc(hidden)] pub fn has_lazy_pipelines(&self) -> bool`. `pub fn pipeline_cache_path(info: &wgpu::AdapterInfo, base: &Path) -> Option<PathBuf>` = `base.join(wgpu::util::pipeline_cache_key(info)?)` nur bei `Backend::Vulkan`; `base` = `%LOCALAPPDATA%\PlanoraCAD\cache` (Linux `$XDG_CACHE_HOME/planora-cad` bzw. `~/.cache/planora-cad`).

- [ ] **Step 1: Messtest schreiben**, `cargo nextest run -p planora-render --cargo-profile release --run-ignored only --no-capture -E 'test(=pipeline_timing::scene_pipelines_build_time)'` einmal zum Bauen.
- [ ] **Step 2: Windows kalt:** Treiber-Shader-Caches leeren, ohne Neustart. Erst auflisten, dann nur die vorhandenen Ordner löschen: `%LOCALAPPDATA%\NVIDIA\DXCache`, `%LOCALAPPDATA%\NVIDIA\GLCache`, `%LOCALAPPDATA%\D3DSCache`, `%LOCALAPPDATA%\AMD\DxCache`, `%LOCALAPPDATA%\AMD\VkCache`, `%LOCALAPPDATA%\Intel\ShaderCache`. Messtest einmal → kalt. **Warm:** sofort zweimal → warm (der kleinere Wert). Backend und Zahlen notieren.
- [ ] **Step 3: WSL (nur vermerken):** Erst prüfen, dass kein Lauf aktiv ist (`wsl -- pgrep -af 'cargo|rustc|wsl-s6'`). Nach dem Commit von Step 1: `wsl -u ci -- bash -lc "git clone -q -b feature/tp10-nacharbeit /mnt/d/Testumgebung/PlanoraCAD ~/nach-mess && cd ~/nach-mess && CARGO_TARGET_DIR=~/target-nach-mess cargo nextest run -p planora-render --cargo-profile release --run-ignored only --no-capture -E 'test(=pipeline_timing::scene_pipelines_build_time)'"`; danach `~/nach-mess` und `~/target-nach-mess` löschen, `df -h /` prüfen.
- [ ] **Step 4: Tor.** Windows kalt **und** warm < 0,5 s → nur die Messung (Backend, kalt, warm, WSL) in `offene-punkte.md` beim Punkt „Bau der Pipelines beim Start …“ vermerken, Steps 5–8 entfallen, weiter mit Step 9. Sonst Steps 5–8.
- [ ] **Step 5: Failing Tests (Umbau).**
  - `analysis_gpu.rs::lazy_pipelines_are_built_on_first_use`: `GpuScene::new` → `!has_lazy_pipelines()`; ein Bild ohne Analyse und ohne Schnitt → weiter `false`; ein Bild mit `frame_with(draw)` (Z. 1460) → `true`. Die Körper erscheinen schon im ersten Bild (Pixel der Körperfarbe vorhanden).
  - Unit `pipeline_cache_path_only_on_vulkan`: `AdapterInfo` mit `Backend::Vulkan` → `Some(base.join(key))`; mit `Backend::Gl` und `Backend::Dx12` → `None`.
- [ ] **Step 6:** Tests → FAIL.
- [ ] **Step 7: Umbau.** Lazy-Pipelines wie oben (Layouts und Shader-Module bleiben in `new`). Pipeline-Cache: in `main.rs` über die Geräteeinstellung von egui-wgpu `Features::PIPELINE_CACHE` anfordern, nur wenn `adapter.features()` es enthält; `install` lädt die Datei (fehlend oder unlesbar: leer), legt den Cache mit `fallback: true` an (`unsafe` mit `// SAFETY:`-Kommentar: Daten aus unserer eigenen Datei, wgpu prüft Kopf und Schlüssel), gibt ihn allen `RenderPipelineDescriptor { cache: Some(&cache), … }` und schreibt `cache.get_data()` nach dem Bau der Start- und der Lazy-Pipelines (Schreiben über Temp-Datei und Umbenennen; Fehler nur ins Programmprotokoll).
- [ ] **Step 8:** Tests → PASS; Messung von Step 2 wiederholen und beide Zahlenreihen notieren.
- [ ] **Step 9:** Standardprüfung, **Commit** `TP 10 Nacharbeit Task 12: Pipeline-Start gemessen` (bei Umbau: `… Task 12: Analyse-Pipelines beim ersten Gebrauch, Pipeline-Cache`), Messwerte im Commit-Text.

### Task 13: Bestandsliste, Funktionsdoku und Änderungsliste

**Files:**
- Modify: `docs/superpowers/offene-punkte.md`, `docs/funktionen.md`, `CHANGELOG.md`

- [ ] **Step 1: `offene-punkte.md`** – neuer Abschnitt `## TP 10 Nacharbeit (2026-12-12, Zweig feature/tp10-nacharbeit)` mit den Befunden 1–5 des Handtests Paket 2 (N1, N3, N2, N4, N5) je mit Status; bestehende Einträge bekommen ihren Vermerk ` — *TP 10 Nacharbeit: …*`:
  - 10h „Krümmung der Netze wird bei jedem Neubau gerechnet“ → `erledigt (Task 7)`; „Rückfall ohne Speicherpuffer beachtet die Grenze der Eckenwert-Textur nicht“ → `erledigt (Task 6)`; „Eckpunkte der Striche werden je Bild neu gebildet“ → `erledigt (Task 10/11), Messwerte …`; „Bau der Pipelines beim Start …“ → Messung und Entscheid aus Task 12; „Kosten der Striche bei sehr großen Zielen im Handtest messen“ → Verweis auf Task 11 und Handtest.
  - N2 und E2-118 (Z. 4153): Regel „Bildschirmabstand statt 3D-Nähe“ ergänzt: Kandidaten bis 12 px, sichtbar vor verdeckt innerhalb 4 px, Gleichstand näher zur Kamera, einzelner verdeckter Punkt bleibt fangbar → `TP 10 Nacharbeit: Regel ergänzt (Task 9)`.
  - N3 im Abschnitt 10c (Z. 4162 ff.): „Abstandspfeil dreht beim Umkehren nicht mit“ – **Entscheidung, kein offener Punkt**: Der Pfeil ist der Abstandsgriff; dreht er mit, bewirkte dieselbe Mausbewegung das Gegenteil.
  - N10.2 im Abschnitt 10h: „Veraltete Auftragsparameter in `isocurve_cache.rs`“ – **Entscheidung, kein offener Punkt**: Ein laufender Auftrag rechnet höchstens einmal zu Ende, das Ergebnis wird verworfen; zeigt nie Falsches, ein Teilabbruch verkomplizierte den Cache.
  - N10.1, N10.3–N10.7 je eine Zeile `erledigt (Task 1/2/3)`; Abweichungen dieses Plans: Isokurven/Kämme zeichnen in anderer Reihenfolge (vor Ebenen und Schnittkonturen, Task 11); Netzkrümmung auch für Minimalradius berechnet (Task 7).
- [ ] **Step 2: `funktionen.md`** – Messen „Fangen“ (Z. 853): Regel aus Task 9 in einfacher Sprache; Eigenschaften (Z. 879): Abmessungen und Lage aus der genauen Form, „≈“ bei Freiformflächen; Querschnittanalyse: deutlicher Griff unter der Maus; Netz importieren (Z. 368–380): erneutes Wählen liest neu.
- [ ] **Step 3: `CHANGELOG.md`** unter `## 0.0.2-dev.7` (noch ohne Tag): „Behoben“ – Abmessungen/Position genau (Zylinder 30 statt 29,95), Strg-Fang nimmt sichtbare Punkte vor verdeckten, Netz importieren prüft eine geänderte Datei neu, Analysefenster finden nach Wiederholen ihre Analyse wieder; „Geändert“ – Griffe unter der Maus deutlich, Krümmungskämme und Isokurven ruckeln nicht mehr bei vielen Flächen, Netzkrümmung nur für die Krümmungskarte, Rückfall auf alter Grafik lässt hintere Körper weg statt alles grau; N9 nur bei Umbau.
- [ ] **Step 4: Commit** `TP 10 Nacharbeit Task 13: Bestandsliste, Doku und Änderungsliste`.

### Task 14: Volltest und Handtest-Liste

- [ ] **Step 1:** `graphify . --update --code-only` im Worktree.
- [ ] **Step 2:** `powershell -File tools\pruefung.ps1` im Worktree, im Hintergrund; Ergebnis in der letzten Zeile (GRUEN/ROT), Protokoll in `%USERPROFILE%\pruefung-logs`. Bei ROT: Fehler beheben, eigener Commit `TP 10 Nacharbeit Task 14: Korrektur …`, erneut.
- [ ] **Step 3:** Danach `powershell -File tools\pruefung.ps1 -Linux`, im Hintergrund; danach WSL-Platz prüfen (`df -h /`). Kippt nach einer Speicherpause („Speicher: …“) ein Zeittest, erst erneut laufen lassen.
- [ ] **Step 4: Handtest-Liste** an Dennis (Meldung beginnt mit „Session PlanoraCAD: …“), Durchführung nur nach seinem Go, bei 1920×1080:
  - N1, N2, N4 und N5 an den Beispielen aus dem Handtest Paket 2;
  - Kollision (Ring in Nut, Freiform-Gegenstücke), aus Paket 2 noch offen;
  - Rest Paket 3: Vorzeichen der Entformschräge an einem Quader; Ruckeln bei großen Modellen (N8, Release, stehend und Drehen, Ziel ≤ 4 ms je Bild); Startzeit (N9);
  - nicht von Hand erzwingbar, nur über Tests abgedeckt und so in `offene-punkte.md` vermerkt: OOM-Schaltfläche, GL-Rückfall unter Linux.
- [ ] **Step 5:** Merge nur auf „bitte mergen“.
