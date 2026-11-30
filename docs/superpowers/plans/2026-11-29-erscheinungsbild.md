# Erscheinungsbild (A) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Körper in Materialfarbe mit einfachem Glanz zeigen, Erscheinungsbild je Körper/Fläche überschreiben (Fenster, Taste A), und „ohne Zuweisung kein Material“ statt still Stahl.

**Architecture:** `planora-material` bekommt Farbe/Glanz je Material und eine Erscheinungsbild-Bibliothek. `planora-feature` macht `body_material` zu `Option<Material>` und hält Erscheinungsbild-Überschreibungen im Snapshot; `planora-project` speichert sie ab Format 27 nur bei Bedarf. `planora-render` bekommt Glanz je Ecke und ein Blinn-Phong-Glanzlicht; die App reicht Farbe/Glanz je Fläche über `build_scene_styled` durch und zeigt das Fenster.

**Tech Stack:** Rust, egui/eframe 0.37, wgpu; keine neuen Abhängigkeiten.

**Spec:** `docs/superpowers/specs/2026-11-29-erscheinungsbild-design.md` (§5–§11 verbindlich, §11 schlägt bei Widerspruch).

## Global Constraints

- Verhalten wie Fusion „Erscheinungsbild“ (Modify/Ändern = PlanoraCAD-Menü **„Bearbeiten“**), Taste **A** änderbar; Abweichungen in `docs/superpowers/offene-punkte.md`, Abschnitt „Erscheinungsbild“.
- Ohne Zuweisung und ohne bewusst gesetztes Dokument-Standardmaterial: **kein Material** (graublau = `Palette::face_base`, keine Masse). Einstellung „Standardmaterial“ ab Werk „Kein Material“.
- Glanzstufen genau `Matt | Seidig | Glänzend`; Vorrang Fläche > Körper > Material > Graublau.
- Texte nur über `tr!`/`msg!` (de/en). Neue Fenster mit `dock_key("appearance")` (und ggf. `"appearance_custom"`) in `DIALOG_KEYS`. Fußzeilen-Knöpfe immer in `ui.horizontal(|ui| ui.with_layout(right_to_left…))` (Handtest 10b: sonst riesige Fenster).
- `BODY_COLORS` (Browser/Zeitleiste) unverändert; Materialfarben als `[f32; 4]`/Theme-Werte, kein `Color32::from_rgb(`-Literal in `planora-app/src` (Test `no_hard_coded_colors`).
- Format 27 (26 ist von Plug-ins belegt, Entscheidung R4) nur bei Erscheinungsbild-Daten oder abweichender Farbe/Glanz einer Material-Kopie; Dateien ≤ 25 ohne solche Daten bytegleich; „kein Eintrag“ = kein Material.
- Keine Autodesk-Namen/-Werte. Kommentare deutsch. Tests 1920×1080 nach Muster `tests/material_dialog.rs`.
- Prüfen vor dem Merge: lokal Windows und WSL voll, kein CI; WSL danach aufräumen (`pgrep -af 'cargo|rustc|wsl-s6'`, `/root/target-s6`, `/root/PlanoraCAD/target` löschen, `df -h /`). Volle Läufe mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; unter Windows `cargo fmt -p <crate>` statt `--all`.
- Commits mit `info@dennis-guse.de`, Abschluss `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Nach jedem Task Vault-Notiz `D:\Vault\Vault\Projekte\PlanoraCAD\2026-MM-TT Erscheinungsbild Task N ….md` (Geändert/Warum/Offen), verlinkt in `PlanoraCAD.md`.

## Review Focus

1. Auswahl/Hover auf einem farbigen, glänzenden Körper muss deutlich bleiben (Glanzlicht darf die Hervorhebung nicht überstrahlen) → `highlight_wins_over_material_and_gloss` (Task 3).
2. Fläche, deren stabile Marke nach einer Feature-Änderung nicht mehr auflösbar ist → keine Panik, Eintrag bleibt, Fläche fällt auf Körper/Material zurück: `unresolvable_face_override_falls_back` (Task 4).
3. Datei aus 10b (Format 25) mit Zuweisungen → lädt, zugewiesene Körper behalten Material, nicht zugewiesene haben keins: `format25_unassigned_bodies_have_no_material` (Task 2).
4. Netzkörper (STL) als Ziel einer Flächen-Überschreibung → kein Ziel, Hinweis, keine Änderung: `mesh_body_rejects_face_override` (Task 5).
5. Skizzenmodus mit farbigen Körpern → Dämpfung wirkt auf Farbe und Glanz: `sketch_mode_dims_material_colors` (Task 3).

---

### Task 1: Bibliothek – Farbe, Glanz, Erscheinungsbilder

**Files:**
- Modify: `crates/planora-material/data/materials.txt` (zwei Spalten: `#rrggbb`, `matt|seidig|glaenzend`), `src/library.rs`, `src/lib.rs`
- Create: `crates/planora-material/data/appearances.txt`, `src/appearance.rs`
- Modify: `crates/planora-i18n/languages/de.ftl`, `en.ftl` (`appearance-<kennung>`, `appearance-group-<gruppe>`, `gloss-matte|satin|glossy`)
- Test: `crates/planora-material/tests/appearance.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)] pub enum Gloss { Matte, Satin, Glossy }
  #[derive(Clone, Debug, PartialEq)] pub struct Appearance { pub id: String, pub name: String /* leer: tr! */, pub group: AppearanceGroup, pub color: [u8; 3], pub gloss: Gloss }
  pub enum AppearanceGroup { Paint, Plastic, Metal, Other, Custom }
  impl Appearance { pub fn display_name(&self) -> String; pub fn rgba(&self) -> [f32; 4]; /* gleicher Farbraum wie Palette::face_base */ }
  pub fn appearance_library() -> &'static [Appearance];  // ~30, Gruppen nicht leer
  pub fn builtin_appearance(id: &str) -> Option<&'static Appearance>;
  // Material: neue Felder
  pub struct Material { …, pub color: [u8; 3], pub gloss: Gloss }
  impl Material { pub fn appearance(&self) -> Appearance; } // id "mat:<material-id>", Gruppe Other
  ```
  Farbraum wie `Palette::face_base` (gleiche Umrechnung prüfen und übernehmen). `CustomMaterial` (config) bekommt `color`/`gloss` nachsichtig mit Vorgabe aus dem kopierten Material bzw. Grau/Seidig.
- [ ] **Step 1: Tests** – `every_material_has_color_and_gloss` (alle 52, Metalle `Glossy` oder `Satin`, Holz `Matte`), `material_colors_are_distinguishable` (kein Paar innerhalb einer Gruppe mit ΔRGB-Summe < 30), `appearance_library_complete` (≥ 28 Einträge, jede Gruppe ≥ 3, jede Kennung de/en-Text, eindeutig), `steel_is_grey_glossy`, `pla_is_matte_or_satin`.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-material -p planora-i18n` grün.
- [ ] **Step 5: Commit** – `Erscheinungsbild T1: Farben, Glanz, Bibliothek`.

### Task 2: Kein Material (Änderung an 10b)

**Files:**
- Modify: `crates/planora-feature/src/materials.rs` (`body_material`, `default_material` → `Option`, `default: Option<String>` ab Werk `None`, `remove_material(&[BodyKey])`, `clear_default_material()`), `crates/planora-material/src/library.rs` (`DEFAULT_MATERIAL` entfernen oder nur noch für alte Einstellungen), `crates/planora-project/src/convert.rs` (`needs_materials`: gesetzter Standard zählt immer, auch Stahl; Lesen: fehlender Standard = keiner), `crates/planora-project/src/config.rs` (`MaterialConfig.default: Option<String>`, ab Werk `None`, altes `"steel"` bleibt gültig), `crates/planora-app/src/workspace.rs` (Init nur bei `Some`), `settings_window.rs` (Eintrag „Kein Material“ oben), `browser.rs` (Rechtsklick „Material entfernen“, Dokumentknoten „Standardmaterial entfernen“), `material_dialog.rs`, `properties.rs`, `properties_dialog.rs`, `center_of_mass.rs`, `crates/planora-feature/src/parts.rs` (Stückliste/Schriftfeld), `undo_labels.rs`, ftl
- Test: Anpassung der Stahl-Annahmen in `crates/planora-feature/tests/materials.rs`, `crates/planora-app/tests/material_dialog.rs`, `config_material.rs`, `properties_dialog.rs`, `center_of_mass.rs`, `crates/planora-project/tests/format_25.rs`, `crates/planora-feature/tests/parts.rs`

**Interfaces:**
- Produces: `Document::body_material(&self, key: BodyKey) -> Option<Material>`, `Document::default_material(&self) -> Option<Material>`, `Document::remove_material(&mut self, keys: &[BodyKey])`, `Document::clear_default_material(&mut self)`; `MassState` unverändert, Anzeigeebene entscheidet „–“.
- Regeln genau nach Spec §6 (Schwerpunkt: alle ohne → geometrisch; alle mit → massengewichtet; gemischt → kein Symbol, Warnung „Material fehlt bei: <Namen>“).
- [ ] **Step 1: Tests** – `body_without_assignment_has_no_material`, `deliberate_default_applies_and_can_be_cleared` (ein Schritt je, Namen „Standardmaterial ändern“/„Standardmaterial entfernen“), `remove_material_is_one_step`, `properties_without_material_show_dash` (Masse/Dichte „–“, Volumen „6 000,000 mm³“, Hinweis „Kein Material zugewiesen“), `mixed_selection_names_missing_bodies`, `center_of_mass_geometric_when_none_have_material`, `center_of_mass_warns_when_mixed`, `parts_and_title_show_dash_without_material`, `setting_default_is_no_material`, `old_steel_setting_still_valid`, `format25_unassigned_bodies_have_no_material`, `steel_default_is_saved_when_set` (Datei enthält Standard „steel“), `old_files_stay_bytewise`.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-feature -p planora-project -p planora-app` grün.
- [ ] **Step 5: Commit** – `Erscheinungsbild T2: ohne Zuweisung kein Material`.

### Task 3: Zeichnen – Materialfarbe, Glanz, Vorrang

**Files:**
- Modify: `crates/planora-render/src/scene.rs` (`FaceVertex` + `gloss: f32`; `build_scene_styled(..., base: &[Option<[f32;4]>])` → Stil je Körper und je Fläche: `&[BodyStyle]` mit `base: Option<([f32;4], Gloss-Wert)>` und `faces: Vec<(Id<Face>, [f32;4], f32)>`), `gpu.rs` (Vertex-Attribut 3, Uniform `eye: vec4` – 16-Byte-Ausrichtung), `shader.wgsl` (`fs_face`: Blinn-Phong, Glanz 0 = kein Glanzlicht), `crates/planora-app/src/state.rs` (`body_base_colors` → `body_styles`: Vorrang Fläche > Körper > Material > `None`; Plug-in-Farbe bleibt wie bisher vor Material), `viewport.rs` (Auge in Uniform)
- Test: `crates/planora-render/tests/scene_style.rs`, `crates/planora-app/tests/appearance_render.rs`

**Interfaces:**
- Consumes: Task 1 `Material::{color, gloss}`, `Appearance::rgba`; Task 2 `body_material`.
- Produces: `pub struct BodyStyle { pub base: Option<([f32; 4], f32)>, pub faces: Vec<(Id<Face>, [f32; 4], f32)> }`; `pub fn gloss_value(g: Gloss) -> f32` (Matt 0.0, Seidig ~0.35, Glänzend 1.0 – Exponent/Stärke Implementer, so dass Matt ohne Glanzlicht).
- [ ] **Step 1: Tests** – `material_color_reaches_vertex_buffer` (Stahl-Körper: Ecken tragen Stahlfarbe und Glanz 1.0), `no_material_keeps_face_base`, `face_override_beats_body_beats_material`, `highlight_wins_over_material_and_gloss` (Auswahlfarbe, Glanz 0 im Puffer bei Hervorhebung), `sketch_mode_dims_material_colors`, `uniform_layout_is_16_byte_aligned`.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-render -p planora-app --test appearance_render` grün; bestehende Render-/Viewport-Tests grün.
- [ ] **Step 5: Commit** – `Erscheinungsbild T3: Materialfarbe und Glanz`.

### Task 4: Dokument und Format 27

**Files:**
- Create: `crates/planora-feature/src/appearances.rs`, `crates/planora-project/tests/format_27.rs`
- Modify: `snapshot.rs` (Feld `appearances: DocAppearances`, zählt nicht zum Modell wie `materials`), `materials.rs` (Material-Kopie: `set_design_material_look(id, color, gloss)`), `crates/planora-project/src/format.rs` (DTO `erscheinungsbilder`, nachsichtig, Listen begrenzt), `convert.rs` (`FORMAT_VERSION = 27`, Regel `needs_appearances` zuoberst), `undo_labels.rs`, ftl
- Test: `crates/planora-feature/tests/appearances.rs`, `format_27.rs`

**Interfaces:**
- Produces:
  ```rust
  pub struct DocAppearances { pub in_design: Vec<Appearance>, pub bodies: BTreeMap<BodyKey, String>, pub faces: Vec<FaceAppearance> }
  pub struct FaceAppearance { pub body: BodyKey, pub face: planora_feature::FaceRef, pub appearance: String }
  impl Document {
      pub fn appearances(&self) -> &DocAppearances;
      pub fn assign_appearance(&mut self, keys: &[BodyKey], a: &Appearance);
      pub fn assign_face_appearance(&mut self, faces: &[(BodyKey, FaceRef)], a: &Appearance);
      pub fn remove_appearance(&mut self, keys: &[BodyKey]);   // Körper + alle seine Flächen
      pub fn remove_face_appearance(&mut self, body: BodyKey, face: &FaceRef);
      pub fn replace_appearance(&mut self, target_id: &str, source: &Appearance); // Farbe/Glanz übernehmen; "mat:<id>" → Material-Kopie
      pub fn add_custom_appearance(&mut self, name: String, color: [u8;3], gloss: Gloss) -> String;
      pub fn edit_custom_appearance(&mut self, id: &str, name: String, color: [u8;3], gloss: Gloss);
      pub fn remove_unused_appearance(&mut self, id: &str) -> bool;
      pub fn face_appearance(&self, body: BodyKey, face: Id<Face>) -> Option<Appearance>; // über resolve_face
      pub fn body_appearance(&self, body: BodyKey) -> Option<Appearance>;
  }
  ```
  Setter erhöhen `drawing_edits` (ein Schritt, keine Neuberechnung, wie 10b). Undo-Namen genau aus Spec §9. Eigene Kennungen `user-app-<n>`; Zähler mit `checked_add`.
- [ ] **Step 1: Tests** – `body_override_one_step`, `face_override_keeps_with_body_override`, `remove_appearance_clears_body_and_faces`, `replace_changes_all_users`, `replace_material_entry_changes_copy_not_density`, `custom_appearance_lifecycle`, `unresolvable_face_override_falls_back`; `format_27.rs`: `roundtrip`, `old_files_bytewise`, `material_only_stays_25`, `changed_material_look_requires_27`, `bad_data_is_corrupt_not_a_panic`, `unknown_fields_tolerated`.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, `cargo test -p planora-feature -p planora-project` grün (Tests mit „zu neu“-Version auf 27 anheben).
- [ ] **Step 5: Commit** – `Erscheinungsbild T4: Dokument und Format 27`.

### Task 5: Fenster „Erscheinungsbild“

**Files:**
- Create: `crates/planora-app/src/appearance_dialog.rs`
- Modify: `app.rs` (`edit_menu`: „Erscheinungsbild …“ unter „Physisches Material …“), `keymap/defaults.rs` (`Appearance, "bearbeiten.erscheinungsbild", "action-appearance", Model, [key(Key::A)]` – prüfen, dass A in keinem Bereich belegt ist), `commands.rs`, `browser.rs` (Körpermenü „Erscheinungsbild …“, „Erscheinungsbild entfernen“; Ablage auf Körperzeilen), `viewport.rs`/Körper-Rechtsklick (Fläche: „Erscheinungsbild der Fläche entfernen“ nur bei überschriebener Fläche), `detach/place.rs`, ftl
- Test: `crates/planora-app/tests/appearance_dialog.rs`

**Interfaces:**
- Consumes: Task 1 Bibliothek, Task 4 Dokument-API, 10b `MaterialDialog`-Muster (Ziehen, Hervorhebung, `drop_targets`, `body_selection()`), `pick_face_under` (state.rs) + `FaceRef` aus `planora_feature::refs`.
- Produces: `pub struct AppearanceDialog { pub apply_to: ApplyTo, pub search: String, … }`, `pub enum ApplyTo { Bodies, Faces }`, `pub fn open(ws)`, `pub fn show_in_ws(ctx, ws)`.
  Aufbau, Suche, Tooltip (Name, #rrggbb, Glanzstufe), Ziehen, Ersetzen in „In diesem Entwurf“, „Eigene Farbe …“ (kleines Fenster: Name, egui-Farbwähler, Glanzstufe), Rechtsklick bearbeiten/entfernen, schreibgeschützt nur ansehen – genau nach Spec §7.
- [ ] **Step 1: Tests** – Taste A öffnet; Menü öffnet; `drag_onto_body_overrides_look_not_mass`; `drag_onto_preselected_bodies`; `faces_mode_targets_face_under_pointer`; `mesh_body_rejects_face_override`; `replace_in_design_changes_everywhere`; `custom_color_appears_in_design`; `remove_body_appearance_menu`; `remove_face_appearance_menu_only_on_overridden_face`; `read_only_cannot_assign`; `window_is_as_tall_as_its_content`; `dialog_dock_keys`; Sprachprüfung de/en; `keymap` zählt die neue Aktion.
- [ ] **Step 2–4:** Fehlschlag, umsetzen, volle `cargo test -p planora-app` einmal vor dem Commit.
- [ ] **Step 5: Commit** – `Erscheinungsbild T5: Fenster Erscheinungsbild`.

### Task 6: Doku, Gesamtprüfung, Übergabe

**Files:** `README.md` (Erscheinungsbild, „ohne Material keine Masse“; Plattformen Windows und Ubuntu), `README.en.md` falls dort Material steht, `docs/superpowers/offene-punkte.md` (Abschnitt „Erscheinungsbild“: Spec §11, Glas ohne Durchsicht, Rendern TP 29; 10b-Einträge zu „Stahl statt –“ und Standardmaterial korrigieren).
- [ ] **Step 1:** Doku schreiben.
- [ ] **Step 2:** Windows voll (fmt je Crate, clippy `-D warnings`, `cargo test --workspace --no-fail-fast`, Release-Tests, `cargo deny check`).
- [ ] **Step 3:** WSL voll mit `~/wsl-s6-full.sh`, danach aufräumen.
- [ ] **Step 4:** Vault-Übergabe `Sessions/2026-MM-TT Erscheinungsbild Übergabe.md`, Roadmap, `PlanoraCAD.md`.
- [ ] **Step 5: Commit** – `Erscheinungsbild T6: Doku und Abschluss`.
