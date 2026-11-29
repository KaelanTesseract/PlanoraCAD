# Plug-ins Etappe 6 (Modell schreiben, Schnittstelle 0.6) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Plug-ins setzen über den einzigen Vertrag `planora:plugin@0.6.0` eigene Körper ins 3D-Modell (Bauanleitung im Dokument, neu gebaut bei jeder Neuberechnung), bearbeiten sie per Doppelklick wie die „Custom Features“ in Fusion und lesen und prüfen Körper (Hülle, Volumen, Abstand, Überschneidung, Hervorheben); Profile bekommen eine stabile Kennung.

**Architecture:** Ein neues Feature `FeatureKind::PluginBody` (Crate `planora-feature`, Datei `plugin_bodies.rs`) speichert Besitzer, Bauanleitung (`extrude`/`revolve`/`step`/`mesh`), Aussehen mit Nutzer-Flags und die `params` des Plug-ins; gebaut wird über dieselben Kernaufrufe wie Extrudieren/Drehen bzw. aus der Formtabelle/Netztabelle, mit der Feature-Kennung als Herkunft der Flächenmarken. Der Host (`planora-plugin-host`) prüft Recht, Schritt, Größen und hebt die großen Werte roh; die App (`plugin_document.rs`, neu `plugin_bodies.rs`) prüft die Bauanleitung mit derselben Baufunktion, merkt die Körper-Änderungen in der offenen Transaktion und legt sie beim `commit` zusammen mit dem Abschnitt als **einen** Rückgängig-Schritt an. Lesen und Prüfen läuft über den vorhandenen `ModelCache`.

**Tech Stack:** Rust 2024, wasmtime 50.0.3 (Component Model, `bindgen!`), wit-bindgen 0.63 in den Beispiel-Plug-ins (`wasm32-wasip2`), egui/eframe 0.37, eigener B-Rep-Kern (`planora-kernel`), `planora-measure`, `planora-step`.

**Spec:** `docs/superpowers/specs/2026-11-29-plugins-etappe-6-design.md` (freigegeben 2026-11-29). Die Spec entscheidet; die „Festlegungen nach der Prüfung“ 1–5 dort sind bindend und gehen früheren Zeilen vor (u. a. Drehen nur mit den Grenzen des Kerns, Löcher beim Drehen ⇒ `unsupported`).

## Global Constraints

- Worktree `D:\Testumgebung\PlanoraCAD-plugins-6`, Zweig `feature/plugins-etappe-6`. `D:\Testumgebung\PlanoraCAD` (master) nicht anfassen.
- Nur ein Vertrag: WIT `planora:plugin@0.6.0` in `crates/planora-plugin-api/wit/plugin.wit`; `API_VERSION = "0.6"`, `SUPPORTED_APIS = ["0.6"]`, `VERTRAG = "0.6.0"` in `runtime.rs`. 0.5-Plug-ins laden nicht („braucht eine andere Schnittstelle“ wie bisher).
- Grenzen aus der Spec bzw. hier festgelegt: `params` ≤ 1 MiB (`1 << 20`), Name 1–200 Zeichen (Unicode-Zeichen, nach `trim` nicht leer), Ordner ≤ 200 Zeichen, Bemerkung ≤ 1000 Zeichen, STEP-Bytes ≤ `MAX_BYTES` (64 MiB) und die Summengrenze `MAX_STEP_TEXT_SUM_BYTES` (200 MiB), Netz ≤ `MAX_BYTES` (12 Bytes je Punkt + 4 je Index), Profil ≤ `MAX_PROFILE_POINTS` (1 000 000 Punkte wie `model.profiles`), höchstens 1000 Körper-Änderungen je Schritt (`MAX_BODY_OPS`), Drehwinkel 0 < w ≤ 360.
- Feste Fehlerkennungen der neuen Aufrufe (Text, wo nötig, nach `": "`): `no-transaction`, `not-owner`, `unknown-body`, `in-use`, `unsupported: <Meldung>`, `invalid-recipe: <Meldung>`, `params-too-large`, `too-many-bodies`, `document-changed`; vorhanden: `no-document`, `not-in-job`.
- Körper-Kennung ist überall die Kennung des Features, das den Körper angelegt hat (Festlegung 2), auch für `command-context.target` bei `tree.body`.
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`; Kommentare deutsch; jede neue Aktion belegbar (Keymap); neue Dialoge mit `.dock_key(…)` (Test `dialog_dock_keys`).
- Ein Befehl = ein Rückgängig-Schritt; Abbruch (Dialog „Abbrechen“, Esc, `rollback`, verworfener langer Schritt) hinterlässt nichts.
- Dateiformat: Ohne Plug-in-Körper wird jede Datei bytegleich geschrieben wie bisher; Format 26 nur mit Plug-in-Körper (auch unterdrückt).
- Ändert ein Task Quellen unter `plugins/`: mit `tools/build-plugins.ps1` neu bauen, Pakete in `crates/planora-plugin-host/tests/data/` samt `*.quelle-sha256` einchecken (Test `sources_match_packages`).
- Prüfen: `$env:CARGO_INCREMENTAL=0; $env:CARGO_PROFILE_DEV_DEBUG=0`; `cargo fmt -p <crate> -- --check` je Crate (Windows: kein `--all`); `cargo clippy -p <crate> --all-targets -- -D warnings`; App-Tests mit `-j 4`; `cargo deny check` bei neuen Abhängigkeiten (geplant sind keine). Bei LNK1285 die genannte PDB in `target/` löschen.
- Commit je Task: `Plug-ins Etappe 6 Task N: <Titel>` mit Zeile `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Kein Push, kein CI, kein Handtest ohne Dennis' Go.

## Review Focus

1. **Strg+Z, Tab-Wechsel oder Ausfall bei offenem langem Schritt mit eingefügten Körpern** verwirft auch die Körper; kein Feature, keine Form, kein Netz, kein Verlaufsschritt bleibt – Test `langer_schritt_verwirft_koerper` (Task 6).
2. **Das Dokument ändert sich zwischen `insert` und `commit`** (Nutzer legt im langen Schritt ein Feature an, Rückgängig von außen): `commit` liefert `document-changed` und ändert nichts, statt Kennungen zu verschieben – Test `commit_nach_fremder_aenderung_lehnt_ab` (Task 6).
3. **Ein Plug-in-Körper ist als Werkzeug in einen anderen Körper verrechnet**: `own()`/`bodies()` nennen ihn nicht mehr, `replace`/`remove` antworten `unknown-body`, das Ergebnis gehört dem Zielkörper – Test `verrechneter_koerper_ist_weg` (Task 7).
4. **Beschädigte oder übergroße Datei** (Plug-in-Körper mit fehlender Form/fehlendem Netz, `params` über 1 MiB, Name über 200 Zeichen, unbekannte Anleitung) öffnet mit klarer Meldung statt Panik – Test `kaputter_plugin_koerper_in_datei` (Task 4).
5. **Lage mit Spiegelung oder Maßstab** (Determinante ≠ 1, nicht orthonormal, NaN) bei `step`/`mesh` wird mit `invalid-recipe` abgelehnt, statt einen umgestülpten Körper zu bauen – Test `lage_nur_drehung_und_verschiebung` (Task 2).

---

### Task 1: Vertrag 0.6 als einzige Welt

**Files:**
- Modify: `crates/planora-plugin-api/wit/plugin.wit`, `crates/planora-plugin-api/src/lib.rs`
- Modify: `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,raw.rs,lib.rs,services.rs,jobs.rs}`
- Modify: `plugins/{beispiel-hallo,beispiel-flaeche,test-faelle}/{plugin.toml,src/lib.rs}`, Pakete in `crates/planora-plugin-host/tests/data/`
- Test: `crates/planora-plugin-host/tests/runtime.rs`, App-Tests mit `api == "0.5"` (u. a. `tests/plugins.rs`, `tests/beispiel_flaeche.rs`, `planora-update/tests/versions.rs`)

**Interfaces – Produces:** WIT 0.6 = WIT 0.5 mit `package planora:plugin@0.6.0;` und:

```wit
// in interface types
enum pick-kind { sketch, profile, body }
variant picked { none, sketch(u64), profile(tuple<u64, u32, string>), body(u64) }   // Profil: Skizze, Index, key
record profile { outer: list<segment>, holes: list<list<segment>>, key: string }
// Lage: 3×4-Matrix zeilenweise (Drehung | Verschiebung), mm.
record pose { r0: tuple<f64, f64, f64, f64>, r1: tuple<f64, f64, f64, f64>, r2: tuple<f64, f64, f64, f64> }
enum extrude-direction { one-side, symmetric, reverse }
record extrude-recipe { plane: placement, profile: profile, depth: f64, direction: extrude-direction }
// Achse: x1, y1, x2, y2 in der Ebene; Winkel in Grad.
record revolve-recipe { plane: placement, profile: profile, axis: tuple<f64, f64, f64, f64>, angle: f64 }
record step-recipe { bytes: list<u8>, pose: pose }
record mesh-recipe { points: list<tuple<f32, f32, f32>>, indices: list<u32>, pose: pose }
variant body-recipe { extrude(extrude-recipe), revolve(revolve-recipe), step(step-recipe), mesh(mesh-recipe) }
// Farbe RGBA (0xRRGGBBAA).
record body-props { name: string, color: option<u32>, folder: option<string>, note: option<string> }
// Hülle in Weltkoordinaten (mm); Volumen in mm³, `none` bei Netz-Körpern.
record body-info { id: u64, name: string, owner: option<string>, min: tuple<f64, f64, f64>, max: tuple<f64, f64, f64>, volume: option<f64> }

interface bodies {
  use types.{body-recipe, body-props, body-info};
  insert: func(recipe: body-recipe, props: body-props, params: list<u8>) -> result<u64, string>;
  replace: func(body: u64, recipe: body-recipe, props: body-props, params: list<u8>) -> result<_, string>;
  remove: func(body: u64) -> result<_, string>;
  own: func() -> result<list<body-info>, string>;
}
interface model {   // sketches, profiles wie 0.5, dazu:
  bodies: func() -> result<list<body-info>, string>;
  distance: func(a: u64, b: u64) -> result<f64, string>;
  interference: func(a: u64, b: u64) -> result<f64, string>;
  highlight: func(bodies: list<u64>);
  profile: func(sketch: u64, key: string) -> result<option<profile>, string>;
}
// world plugin: zusätzlich `import bodies;` und
export on-edit-body: func(body: u64, params: list<u8>) -> result<_, string>;
```

- `bindings.rs`: Modul `v0_6` statt `v0_5`; alle `use crate::bindings::v0_5` umstellen; neue Typen re-exportieren (`BodyRecipe`, `BodyProps`, `BodyInfo`, `Pose`, `ExtrudeDirection`, `ExtrudeRecipe`, `RevolveRecipe`, `StepRecipe`, `MeshRecipe`).
- Neue Importe in diesem Task nur als Platzhalter: `bodies.*` und neue `model.*` ⇒ `Err(unavailable())`, `highlight` ⇒ nichts. `HostCalls` bekommt die Methoden mit dieser Vorgabe (`JobHost`: `verboten()` bzw. `ignoriert(...)` für `highlight`); echte Fassungen in Task 5, 8, 9.
- `raw.rs`: `PickKind`/`Picked` mit den neuen Fällen; `profile.key` in `Profile` (Platzhalter `String::new()` aus der App bis Task 9).
- Beispiele und `test-faelle`: `api = "0.6"`, Export `on-edit-body` ⇒ `Ok(())`, `Picked::Profile` mit drittem Feld.

- [ ] **Step 1: Failing Tests** (in `crates/planora-plugin-host/tests/runtime.rs`)
  ```rust
  #[test] fn only_api_0_6_is_supported() {
      assert_eq!(planora_plugin_api::API_VERSION, "0.6");
      assert_eq!(planora_plugin_api::SUPPORTED_APIS, &["0.6"]);
  }
  #[test] fn examples_are_0_6() { /* Manifest von beispiel-hallo, beispiel-flaeche, test-faelle: api == "0.6" */ }
  #[test] fn hallo_runs_on_0_6() { /* beispiel-hallo laden, Befehl ausführen ⇒ Meldung wie bisher */ }
  // api_version_mismatch: Liste ["0.1", …, "0.5", "0.7", "1.0"] ⇒ alle abgelehnt
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host --test runtime` → FAIL.
- [ ] **Step 3: Implement** WIT, Konstanten, Host-Bindungen, Platzhalter, Plug-ins auf 0.6, Pakete neu bauen; App- und Update-Tests von `"0.5"` auf `"0.6"` umstellen.
- [ ] **Step 4: Run** `cargo test -p planora-plugin-api; cargo test -p planora-plugin-host; cargo test -p planora-update; cargo test -p planora-app -j 4` → PASS; clippy für die drei Crates und `planora-app` sauber.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 1: Vertrag 0.6 als einzige Welt`.

### Task 2: Bauanleitung und Körperbau in `planora-feature`

**Files:**
- Create: `crates/planora-feature/src/plugin_bodies.rs` (Typen, Prüfung, Bau), Export in `lib.rs`
- Modify: `crates/planora-sketch/src/solid.rs` (`revolve_input` auf freie Funktion `revolve_chain` stützen)
- Test: `crates/planora-feature/tests/plugin_bodies.rs`, `crates/planora-sketch/tests/` (bestehende Drehen-Tests bleiben grün)

**Interfaces – Produces** (alles in `planora_feature::plugin_bodies`, re-exportiert):

```rust
pub const MAX_PARAMS_BYTES: usize = 1 << 20;
pub const MAX_NAME_CHARS: usize = 200;
pub const MAX_FOLDER_CHARS: usize = 200;
pub const MAX_NOTE_CHARS: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtrudeDirection { OneSide, Symmetric, Reverse }

/// Gespeicherte Bauanleitung (Lage starr: nur Drehung und Verschiebung).
#[derive(Clone, Debug, PartialEq)]
pub enum PluginRecipe {
    Extrude { frame: Frame, profile: planora_kernel::Profile, depth: f64, direction: ExtrudeDirection },
    Revolve { frame: Frame, profile: planora_kernel::Profile, axis: (DVec2, DVec2), angle_deg: f64 },
    Step { shape: StepShapeId, rotation: DQuat, offset: DVec3 },
    Mesh { mesh: MeshId, rotation: DQuat, offset: DVec3 },
}

/// Je Wert: hat der Nutzer ihn nach dem `insert` selbst gesetzt (Festlegung 4)?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UserSet { pub name: bool, pub color: bool, pub folder: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct PluginBody {
    pub owner: String,          // Plug-in-Id
    pub owner_name: String,     // Name des Plug-ins beim letzten Schreiben (für Hinweis ohne Plug-in)
    pub recipe: PluginRecipe,
    pub color: Option<u32>,     // RGBA
    pub folder: Option<String>,
    pub note: Option<String>,
    pub user_set: UserSet,
    pub params: Arc<[u8]>,
}

/// Rohfassung beim Schreiben: STEP und Netz noch nicht in den Tabellen.
pub enum NewRecipe {
    Extrude { frame: Frame, profile: planora_kernel::Profile, depth: f64, direction: ExtrudeDirection },
    Revolve { frame: Frame, profile: planora_kernel::Profile, axis: (DVec2, DVec2), angle_deg: f64 },
    Step { shape: Arc<StepShape>, rotation: DQuat, offset: DVec3 },
    Mesh { mesh: Arc<ExchangeMesh>, rotation: DQuat, offset: DVec3 },
}

#[derive(Debug, PartialEq)]
pub enum RecipeError { Unsupported(String), Invalid(String) }

/// Starre Lage aus einer 3×4-Matrix (Zeilen); Fehler `Invalid` bei Maßstab, Spiegelung oder NaN.
pub fn rigid_pose(rows: [[f64; 4]; 3]) -> Result<(DQuat, DVec3), RecipeError>;
/// Baut den Körper (Herkunft `origin` an allen Flächen); dieselbe Funktion prüft beim Schreiben
/// (`origin = 0`) und baut beim Rechnen. Netz: `Ok(None)` nach der Ausdehnungsprüfung.
pub fn build_recipe(kernel: &AnalyticKernel, recipe: &NewRecipe, origin: u64) -> Result<Option<Solid>, RecipeError>;
/// STEP-Bytes eines Plug-ins in eine Form (genau ein Körper, sonst `Invalid`).
pub fn step_shape_from_bytes(bytes: &[u8]) -> Result<Arc<StepShape>, RecipeError>;
/// Prüft Name, Ordner, Bemerkung und `params` (Grenzen oben).
pub fn check_props(name: &str, folder: Option<&str>, note: Option<&str>, params: usize) -> Result<(), RecipeError>;
```

In `planora-sketch/src/solid.rs`:

```rust
/// Kette in der (r, z)-Halbebene und Achssystem für das Drehen eines Profils um die Strecke
/// `pa`–`pb` der Ebene `frame` (dieselben Regeln wie `Sketch::revolve_input`).
pub fn revolve_chain(profile: &Profile, pa: DVec2, pb: DVec2, frame: &Frame, tol: f64) -> Result<(ProfileLoop, Frame), SketchError>;
```

Regeln, die der Bau festlegt:
- `extrude`: Tiefe endlich und > 0; `OneSide` ⇒ `kernel.extrude(profile, frame, depth)`; `Symmetric` ⇒ Ursprung um `−depth/2 · z` versetzt, Höhe `depth`; `Reverse` ⇒ Ursprung um `−depth · z` versetzt, Höhe `depth`. Die Flächenmarken sind die des Kerns („Deckel“, „Boden“, „Wand n“, „Loch j, Wand n“) und folgen der Segmentreihenfolge (Festlegung 3).
- `revolve`: Winkel ∉ (0, 360] oder Achse kürzer als die Toleranz ⇒ `Invalid`; Löcher, Winkel < 360 (Abweichung > 1e-9), kein Linienstück auf der Achse oder Profil auf beiden Seiten ⇒ `Unsupported` mit der Meldung des Kerns/der Skizze; sonst `revolve_chain` + `kernel.revolve`. Marken des Kerns („Flaeche n“).
- `step`: Form mit `rotation`/`offset` verschoben (`kernel.transform`), Marken der Form.
- `mesh`: `check_mesh_extent`; Indizes durch 3 teilbar und < Punktzahl, Punkte endlich, sonst `Invalid`.
- Ergebnis läuft durch `validate` und `assign_origin(origin)` wie `checked` in `compute.rs`.

- [ ] **Step 1: Failing Tests** (in `crates/planora-feature/tests/plugin_bodies.rs`)
  ```rust
  #[test] fn extrude_mit_loch_hat_marken_nach_segmentreihenfolge() { /* Quadrat 4 Linien + Kreisloch ⇒ Rollen „Deckel“, „Boden“, „Wand 1“…„Wand 4“, „Loch 1, Wand 1“; Herkunft = 7 */ }
  #[test] fn extrude_richtungen() { /* OneSide z∈[0,d], Symmetric z∈[−d/2,d/2], Reverse z∈[−d,0] (Hülle) */ }
  #[test] fn extrude_dicke_null_oder_offen_ist_ungueltig() { /* depth 0, NaN, Kontur nicht geschlossen ⇒ RecipeError::Invalid */ }
  #[test] fn drehen_wie_der_kern() { /* Rechteck mit Kante auf der Achse, 360° ⇒ Körper mit Volumen π r² h */ }
  #[test] fn drehen_ausserhalb_der_kerngrenzen_ist_unsupported() { /* Loch, 180°, Profil neben der Achse ⇒ Unsupported; 0° und 400° ⇒ Invalid */ }
  #[test] fn lage_nur_drehung_und_verschiebung() { /* Spiegelung (det −1), Maßstab 2, NaN ⇒ Invalid; Drehung 90° um z + Versatz ⇒ Ok */ }
  #[test] fn step_bytes_mit_einem_koerper() { /* Würfel-STEP ⇒ Form; zwei Körper ⇒ Invalid; Unsinn ⇒ Invalid */ }
  #[test] fn props_grenzen() { /* Name leer, 201 Zeichen, Ordner 201, Bemerkung 1001, params 1 MiB + 1 ⇒ Invalid; Grenzwerte genau ⇒ Ok */ }
  ```
  Dazu in `planora-sketch`: `revolve_chain_gleich_revolve_input` (gleiches Ergebnis wie `Sketch::revolve_input` für ein Skizzenprofil).
- [ ] **Step 2: Run** `cargo test -p planora-feature --test plugin_bodies; cargo test -p planora-sketch` → FAIL.
- [ ] **Step 3: Implement** in `plugin_bodies.rs` und `solid.rs`; neue Meldungstexte (`feature-plugin-body-*`) in de/en.
- [ ] **Step 4: Run** wie Step 2 → PASS; clippy `planora-feature`, `planora-sketch`.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 2: Bauanleitung und Körperbau`.

### Task 3: `FeatureKind::PluginBody` im Dokument

**Files:**
- Modify: `crates/planora-feature/src/{model.rs,compute.rs,recompute.rs,ops.rs,meshes.rs,step_bodies.rs,snapshot.rs,formulas.rs,plugin_bodies.rs}`
- Modify (nur bis es baut, Arme ohne neues Verhalten): `crates/planora-app/src/{feature_dialog.rs,properties.rs,state.rs,undo_labels.rs}` und weitere Stellen, die der Compiler nennt
- Test: `crates/planora-feature/tests/plugin_bodies.rs`

**Interfaces – Consumes:** Task 2 (`PluginBody`, `NewRecipe`, `build_recipe`).

**Interfaces – Produces:**

```rust
// model.rs
FeatureKind::PluginBody(Box<PluginBody>)
impl FeatureKind {
    /// Form der Formtabelle, auf die das Feature verweist (STEP-Körper und Plug-in-Körper `step`).
    pub fn step_shape_ref(&self) -> Option<StepShapeId>;
    /// Netz der Netztabelle (Netz-Körper und Plug-in-Körper `mesh`).
    pub fn mesh_ref(&self) -> Option<MeshId>;
}
// plugin_bodies.rs
pub enum PluginBodyOp {
    /// `id` muss die nächste freie Feature-Kennung sein (vorher reserviert, siehe Task 6).
    Insert { id: FeatureId, name: String, body: NewPluginBody },
    Replace { id: FeatureId, name: String, body: NewPluginBody },
    Remove { id: FeatureId },
}
pub struct NewPluginBody { pub recipe: NewRecipe, pub color: Option<u32>, pub folder: Option<String>, pub note: Option<String>, pub params: Arc<[u8]> }
impl Document {
    /// Wendet alle Änderungen eines Schritts an (alles oder nichts, wie `add_step_bodies`):
    /// STEP-Formen mit gleichem Text und gleicher Genauigkeit teilen sich eine Kennung der
    /// Formtabelle, Netze kommen in die Netztabelle; `Replace` übernimmt Name, Farbe und Ordner
    /// nur, wo `user_set` falsch ist; `Remove` lehnt mit `in-use` ab, wenn andere Features davon
    /// abhängen. Fehlertexte beginnen mit den festen Kennungen (`unknown-body`, `not-owner`,
    /// `document-changed`, `in-use`).
    pub fn apply_plugin_bodies(&mut self, owner: &str, owner_name: &str, ops: Vec<PluginBodyOp>) -> Result<(), FeatureError>;
    /// Das Feature, das den Körper `body` angelegt hat: folgt Verschieben/Verrunden (`body`) und
    /// Boolesch (`target`) rückwärts (Festlegung 2).
    pub fn body_creator(&self, body: BodyRef) -> FeatureId;
    /// Die sichtbaren Körper, die `creator` angelegt hat (leer, wenn verrechnet oder gelöscht).
    pub fn bodies_of_creator(&self, creator: FeatureId) -> Vec<BodyRef>;
    /// Die Plug-in-Körper (Kennung, Besitzer) in Listenordnung.
    pub fn plugin_bodies(&self) -> Vec<(FeatureId, &PluginBody)>;
}
```

- Alle erschöpfenden `match` auf `FeatureKind` bekommen einen Arm: `label()` (`tr!("feature-label-plugin-body")`), `dependencies()`/`weak_dependencies()`/`consumed_bodies()` leer, `mesh_transform()` für `Mesh`, `check_parameters`, `reads_visible` (nein), `blocks`, `produces_body` (ja außer `Mesh`), `compute_unchecked` (Bau über `build_recipe` mit der Form/dem Netz aus den Tabellen; fehlt sie: `StepShapeMissing`/`MeshMissing`).
- Stellen, die heute nur `StepBody`/`MeshBody` kennen (`step_shape`, `mesh_body`, `visible_meshes`, `step_forms_to`-Sammlung im Snapshot, Netze im Snapshot, `check_invariants`), laufen über `step_shape_ref()`/`mesh_ref()`.
- `Document::rename` setzt bei einem Plug-in-Körper `user_set.name = true`; `Document::set_plugin_body_look(id, color, folder, note)` (für Task 12) setzt `user_set.color`/`.folder` bei jeder Änderung des jeweiligen Werts.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn einfuegen_ist_ein_feature_und_rechnet() { /* apply_plugin_bodies(Insert) ⇒ Feature Ok, ein Körper, Marken mit Herkunft = Kennung, edit_count +1 */ }
  #[test] fn mehrere_koerper_alles_oder_nichts() { /* zwei gültige + ein Netz mit falschem Index ⇒ Fehler, Dokument wie vorher (Features, Tabellen, next_id, Marker) */ }
  #[test] fn bohrung_ueberlebt_replace() { /* Plug-in-Quader, Skizze auf „Wand 2“, Kreis extrudieren, Abziehen; Replace mit größerem Quader, gleiche Segmentreihenfolge ⇒ alle Features Ok, Loch sitzt auf der neuen Fläche */ }
  #[test] fn andere_reihenfolge_bricht_bezug_wie_extrusion() { /* Replace mit anderem Startsegment ⇒ Skizze auf Fläche Error, Folgende Skipped */ }
  #[test] fn step_zweimal_eine_form() { /* zwei Inserts mit gleichen STEP-Bytes ⇒ step_shapes.len() == 1, beide Ok, eigene Lage */ }
  #[test] fn nutzername_gewinnt_bei_replace() { /* rename ⇒ user_set.name; Replace mit neuem Namen ⇒ Name bleibt, Farbe (nicht gesetzt) wechselt */ }
  #[test] fn fremder_besitzer_und_unbekannt() { /* Replace auf Körper von „a“ als „b“ ⇒ Fehler beginnt mit „not-owner“; Kennung ohne Feature ⇒ „unknown-body“ */ }
  #[test] fn entfernen_mit_abhaengigen_ist_in_use() { }
  #[test] fn ersteller_folgt_verschieben_und_ziel() { /* Move(PluginBody) ⇒ body_creator = PluginBody; Boolean(target=A, tool=P) ⇒ bodies_of_creator(P) leer, Ergebnis ⇒ A */ }
  #[test] fn rueckgaengig_ueber_snapshot() { /* snapshot vor Insert, restore ⇒ kein Plug-in-Körper, Formtabelle leer */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-feature --test plugin_bodies` → FAIL.
- [ ] **Step 3: Implement**; App nur so weit anpassen, dass sie baut (neue Arme mit Verhalten wie `StepBody`, Bearbeiten-Dialog: keiner).
- [ ] **Step 4: Run** `cargo test -p planora-feature; cargo build -p planora-app` → PASS; clippy `planora-feature`, `planora-app`.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 3: Plug-in-Körper im Dokument`.

### Task 4: Dateiformat 26

**Files:**
- Modify: `crates/planora-project/src/{convert.rs,format.rs}` (`FORMAT_VERSION = 26`, Doku-Kommentar über `required_format`)
- Test: `crates/planora-project/tests/` (neue Datei `plugin_koerper.rs`), bestehende Bytegleich-Tests

**Interfaces – Consumes:** Task 3 (`FeatureKind::PluginBody`, `step_shape_ref`, `mesh_ref`).

**Interfaces – Produces:**
- `KindDto::PluginKoerper(Box<PluginKoerperDto>)` mit `besitzer`, `besitzer_name`, `anleitung: AnleitungDto`, `farbe: Option<u32>`, `ordner: Option<String>`, `bemerkung: Option<String>`, `vom_nutzer: NutzerDto { name: bool, farbe: bool, ordner: bool }` (fehlende Felder = falsch, `skip_serializing_if` bei falsch), `params: String` (Base64, wie die Bilder).
- `AnleitungDto` als Variante `Extrudieren { ebene, profil: ProfilDto, tiefe, richtung }`, `Drehen { ebene, profil, achse: [f64; 4], winkel }`, `Step { form, drehung: [f64; 4], versatz: V3 }`, `Netz { netz, drehung, versatz }`; `ProfilDto { aussen: SchleifeDto, loecher: Vec<SchleifeDto> }`, `SchleifeDto { start: [f64; 2], segmente: Vec<SegmentDto> }`, `SegmentDto::{Linie { bis }, Bogen { mitte, winkel }}` (Kernsegmente; Freiform kommt von Plug-ins nicht vor).
- `fn needs_format_26(k: &FeatureKind) -> bool` (Plug-in-Körper), als oberste Sprosse in `format_with`.
- Lesen begrenzt: `params` > `MAX_PARAMS_BYTES`, Name > 200 Zeichen, Segmente > `MAX_PROFILE_POINTS`, Verweis auf fehlende Form/fehlendes Netz ⇒ Lesefehler mit Text (kein Panik).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn alte_dateien_bleiben_bytegleich() { /* alle Musterdateien in tests/data: lesen, schreiben ⇒ gleiche Bytes */ }
  #[test] fn format_26_nur_mit_plugin_koerper() { /* ohne ⇒ required_format wie vorher (≤ 25); mit (auch unterdrückt) ⇒ 26 */ }
  #[test] fn plugin_koerper_rundreise() { /* je Anleitung extrude/revolve/step/mesh: speichern, lesen ⇒ gleiche SnapshotFeature, params gleich, Flags gleich */ }
  #[test] fn geteilte_step_form_einmal_in_der_datei() { /* zwei Körper, eine Form ⇒ step_formen.len() == 1 */ }
  #[test] fn kaputter_plugin_koerper_in_datei() { /* params 1 MiB + 1, Name 201 Zeichen, Form 99 fehlt, unbekannte Anleitung ⇒ Err mit Text */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-project` → FAIL.
- [ ] **Step 3: Implement**.
- [ ] **Step 4: Run** wie Step 2 → PASS; clippy `planora-project`.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 4: Dateiformat 26`.

### Task 5: Host: Recht `model-write`, Schnittstelle `bodies`, `on-edit-body`

**Files:**
- Modify: `crates/planora-plugin-host/src/{lib.rs,runtime.rs,raw.rs,services.rs,jobs.rs,manifest.rs}`
- Test: `crates/planora-plugin-host/tests/rights.rs`, `crates/planora-plugin-host/tests/host.rs`, `plugins/test-faelle/src/lib.rs`

**Interfaces – Consumes:** Task 1 (WIT-Typen).

**Interfaces – Produces:**

```rust
// services.rs (HostServices, alle mit Vorgabe Err(unavailable()))
fn bodies_insert(&mut self, plugin: &str, recipe: BodyRecipe, props: BodyProps, params: Vec<u8>) -> Result<u64, String>;
fn bodies_replace(&mut self, plugin: &str, body: u64, recipe: BodyRecipe, props: BodyProps, params: Vec<u8>) -> Result<(), String>;
fn bodies_remove(&mut self, plugin: &str, body: u64) -> Result<(), String>;
fn bodies_own(&mut self, plugin: &str) -> Result<Vec<BodyInfo>, String>;
// lib.rs
pub const NO_TRANSACTION: &str = "no-transaction";
pub const PARAMS_TOO_LARGE: &str = "params-too-large";
impl PluginHost {
    /// Ruft `on-edit-body` beim laufenden Plug-in `plugin` (schreibender Aufruf, Frist: Befehl).
    /// `false`, wenn es nicht läuft (nicht installiert, aus, ausgefallen, lädt).
    pub fn edit_body(&mut self, plugin: &str, body: u64, params: Vec<u8>) -> bool;
}
```

- Recht: Ausschlüsse `right != Right::ModelWrite` in `available` (lib.rs:883) und `right_available` (lib.rs:1999) fallen weg; `offered()` nimmt `Right::ModelWrite` auf; Doku-Kommentare („`model-write` nie“) anpassen. Erster Gebrauch wie bei `model-read`: ohne Entscheidung liefert `require` den Fehler, das Plug-in fragt mit `rights.request(model-write)` (Erlauben / Nur diesmal / Ablehnen über `plugin_prompts::show_ask`, Texte vorhanden).
- `Recorder::bodies_*`: `writable()`, `require(Right::ModelWrite)`, bei `insert`/`replace`/`remove` offene Transaktion sonst `Err(NO_TRANSACTION)` (fester Text, nicht `plugin-transaction-not-open`), `params.len() > 1 MiB` ⇒ `Err(PARAMS_TOO_LARGE)`; danach Dienst und `mark_changed()`. `own` ohne Transaktion erlaubt.
- `raw.rs`: rohes Heben von `bodies.insert`/`replace` (`RawBodyRecipe`, `RawBodyProps`) mit Zählen vor dem Kopieren: STEP-Bytes ≤ `MAX_BYTES`, Netz ≤ `MAX_BYTES`, Profilpunkte ≤ `MAX_PROFILE_POINTS` (Wert aus der App übernommen als Konstante `MAX_RECIPE_POINTS = 1_000_000` im Host), Name ≤ 800 Bytes vor der Zeichenprüfung der App, `params` ≥ 1 MiB + 1 werden nicht kopiert.
- `JobHost`: `bodies_*` ⇒ `NOT_IN_JOB`.
- `test-faelle` (Recht `model-write` im Manifest): Befehle `koerper-recht` (`rights.request`), `koerper-ohne-schritt` (insert ohne begin), `koerper-gross` (params 1 MiB + 1 im Schritt).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn model_write_wird_angeboten_und_gefragt() { /* Dienste mit offers(ModelWrite) ⇒ right_available; request ohne Entscheidung ⇒ HostEvent::Ask; Erlauben ⇒ granted */ }
  #[test] fn ohne_recht_kein_koerper() { /* insert ohne Erlaubnis ⇒ Err(plugin-right-missing) */ }
  #[test] fn koerper_ohne_schritt_ist_no_transaction() { /* test-faelle koerper-ohne-schritt ⇒ Meldung „no-transaction“ */ }
  #[test] fn params_ueber_1_mib() { /* koerper-gross ⇒ „params-too-large“, Dienst nicht gerufen */ }
  #[test] fn koerper_im_job_verboten() { /* JobHost ⇒ not-in-job */ }
  #[test] fn edit_body_nur_bei_laufendem_plugin() { /* nicht geladen ⇒ false; geladen ⇒ true und test-faelle meldet „bearbeiten <id> <len>“ */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-plugin-host` → FAIL.
- [ ] **Step 3: Implement**; `test-faelle` `on-edit-body` meldet `bearbeiten <body> <params.len()>`; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS; clippy `planora-plugin-host`.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 5: Recht model-write und Schnittstelle bodies im Host`.

### Task 6: App: Körper im Schritt schreiben

**Files:**
- Create: `crates/planora-app/src/plugin_bodies.rs` (Umrechnung WIT → `NewRecipe`, Prüfung, Körperliste für `own`)
- Modify: `crates/planora-app/src/{plugin_document.rs,workspace.rs,plugins.rs,lib.rs}`
- Test: Create `crates/planora-app/tests/plugin_bodies.rs`; `plugins/test-faelle/src/lib.rs`

**Interfaces – Consumes:** Task 3 (`PluginBodyOp`, `apply_plugin_bodies`, `plugin_bodies`), Task 5 (`HostServices::bodies_*`).

**Interfaces – Produces:**

```rust
// plugin_bodies.rs
/// WIT-Anleitung in die Rohfassung (Ebene aus `placement`: x = x-dir, z = normal, y = z × x;
/// nicht senkrecht oder Länge 0 ⇒ invalid-recipe), danach `build_recipe` mit `origin = 0`.
pub fn recipe_from_wit(r: BodyRecipe) -> Result<NewRecipe, String>;
/// WIT-Profil in ein Kernprofil: Linie, Bogen (Mitte, Radius, Start/Ende, Richtung), Polylinie
/// je Punkt eine Linie; Lücke zwischen Segmenten > 1e-6 mm ⇒ invalid-recipe.
pub fn profile_from_wit(p: &Profile) -> Result<planora_kernel::Profile, String>;
pub fn body_info(doc: &Document, creator: FeatureId) -> Option<BodyInfo>;   // Hülle, Volumen (mass_properties)
// plugin_document.rs
struct Open { /* wie bisher */ bodies: Vec<PluginBodyOp>, first_id: u64 }   // first_id: next_id des Tabs bei begin
struct Commit { /* wie bisher */ bodies: Vec<PluginBodyOp>, label_key_empty: bool }
// Active bekommt: next_id: u64, plugin_bodies: Vec<(u64, String /*owner*/)>
// workspace.rs: apply_plugin_change wird zu
pub(crate) fn apply_plugin_commit(&mut self, plugin: &str, owner_name: &str, section: Option<Option<PluginSection>>, bodies: Vec<PluginBodyOp>, label: String) -> Result<(), String>;
```

- `insert`: Umrechnen, Bauen zur Prüfung (dieselben Prüfungen wie beim Rechnen), `check_props`; Kennung `first_id + Zahl der Inserts im Schritt`; mehr als `MAX_BODY_OPS` ⇒ `too-many-bodies`. `replace`/`remove`: Kennung muss ein Plug-in-Körper des Tabs (`Active.plugin_bodies`) oder ein Insert dieses Schritts sein, sonst `unknown-body`; anderer Besitzer ⇒ `not-owner`. Fehler `unsupported: …`/`invalid-recipe: …` aus `RecipeError`.
- `commit`: hat sich `next_id` des Tabs seit `begin` geändert ⇒ `Err("document-changed")`, nichts angelegt. Sonst eine `Commit` mit Abschnitt und Körpern; `apply_commits` ⇒ `apply_plugin_commit`: Abschnitt setzen, `apply_plugin_bodies`, Szene neu, **ein** `history.record`. Schritt-Name: wie bisher; ist `label-key` leer und der Schritt genau ein `replace`, heißt er `tr!("plugin-body-edit-step", name)` („{ $name } bearbeiten“).
- `rollback`, `cancel_long_steps` (Strg+Z, Tab-Wechsel, Skizze öffnen, Neuladen, Ende des Plug-ins) verwerfen `Open.bodies` mit.
- `own()`: alle Plug-in-Körper des aktiven Tabs mit diesem Besitzer, die noch als eigener Körper sichtbar sind, als `body-info`.
- `offers(Right::ModelWrite)` ⇒ `true`.
- `test-faelle`: `koerper-einfuegen` (begin, insert Quader 10×10×5 mit Loch, commit; meldet `koerper <id>`), `koerper-zwei` (zwei Inserts in einem Schritt), `koerper-ersetzen <id>`, `koerper-entfernen <id>`, `koerper-rollback` (insert, rollback), `koerper-ungueltig` (Dicke 0), `koerper-drehen-loch` (revolve mit Loch), `koerper-step-zweimal` (zwei Inserts mit denselben eingebetteten STEP-Bytes), `koerper-lang` (begin-long + insert, ohne commit), `koerper-eigene` (own, meldet die Kennungen). Ziel-Kennung für `ersetzen`/`entfernen` aus `command-context.target`.

- [ ] **Step 1: Failing Tests** (in `tests/plugin_bodies.rs`, mit `test-faelle` wie in `tests/plugin_document.rs`)
  ```rust
  #[test] fn einfuegen_ist_ein_rueckgaengig_schritt() { /* koerper-zwei ⇒ zwei Features, Verlauf +1; Strg+Z ⇒ beide weg */ }
  #[test] fn rollback_verwirft_koerper() { /* koerper-rollback ⇒ keine Features, kein Schritt */ }
  #[test] fn ungueltige_anleitung_sofort() { /* koerper-ungueltig ⇒ Meldung beginnt mit „invalid-recipe: “; koerper-drehen-loch ⇒ „unsupported: “ */ }
  #[test] fn step_zweimal_eine_form_in_der_app() { /* koerper-step-zweimal ⇒ eine Form in der Formtabelle */ }
  #[test] fn fremden_koerper_ersetzen_abgelehnt() { /* Körper mit Besitzer „planora.anderes“ direkt ins Dokument; koerper-ersetzen ⇒ „not-owner“, nichts geändert */ }
  #[test] fn eigene_koerper() { /* koerper-einfuegen, koerper-eigene ⇒ genau diese Kennung */ }
  #[test] fn langer_schritt_verwirft_koerper() { /* koerper-lang, dann Strg+Z / Tab-Wechsel / Neustart des Plug-ins ⇒ kein Feature, keine Form, Verlauf unverändert */ }
  #[test] fn commit_nach_fremder_aenderung_lehnt_ab() { /* koerper-lang, Nutzer legt Quader an, lang-ende ⇒ „document-changed“, nur der Nutzer-Quader */ }
  #[test] fn bearbeiten_schritt_heisst_name_bearbeiten() { /* replace mit leerem label-key ⇒ Verlauf „Quader bearbeiten“ */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_bodies -j 4` → FAIL.
- [ ] **Step 3: Implement**; Schlüssel `plugin-body-edit-step` in de/en; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-app --test plugin_document -j 4` → PASS; clippy `planora-app`.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 6: Körper im Schritt schreiben`.

### Task 7: Körper-Kennung = Feature-Kennung (`tree.body`, `on-model`)

**Files:**
- Modify: `crates/planora-app/src/{plugin_places.rs,browser.rs,plugin_model.rs}`
- Test: `crates/planora-app/tests/plugin_command_context.rs`, `crates/planora-app/tests/plugin_model.rs`, `crates/planora-app/tests/plugin_bodies.rs`

**Interfaces – Consumes:** Task 3 (`body_creator`, `bodies_of_creator`), Task 6.

**Interfaces – Produces:**
- `BodyRequest = (String, String, FeatureId)` trägt jetzt den **Ersteller** (`body_creator` des sichtbaren Körpers der Zeile), nicht die Spitze; `deliver` setzt `target: Some(creator.0)`. Doku-Kommentar an `command-context` in der WIT anpassen.
- `on-model(changed)`: neben Skizzen auch die Ersteller-Kennungen der Körper, deren Form sich geändert hat, die neu sind oder die als eigener Körper weggefallen sind (gelöscht, verrechnet). `ModelCache` merkt sich je Ersteller den `result_version`-Stand der sichtbaren Körper.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn ziel_ist_der_ersteller() { /* Quader, Verschieben, Befehl am Körper ⇒ „kontext None Some(<Quader-Kennung>)“ */ }
  #[test] fn on_model_meldet_geloeschten_koerper() { /* Plug-in-Körper, Nutzer löscht ihn ⇒ on-model enthält seine Kennung */ }
  #[test] fn verrechneter_koerper_ist_weg() { /* Plug-in-Körper als Werkzeug abgezogen ⇒ on-model meldet ihn, koerper-eigene leer, koerper-ersetzen ⇒ „unknown-body“; Ziel-Körper unverändert Besitz des Nutzers */ }
  #[test] fn verschobener_koerper_bleibt_eigen() { /* Verschieben ⇒ koerper-eigene nennt ihn weiter, bodies() zeigt die neue Hülle */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_command_context --test plugin_model --test plugin_bodies -j 4` → FAIL.
- [ ] **Step 3: Implement**.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 7: Körper-Kennung ist die Feature-Kennung`.

### Task 8: Modell lesen: `bodies`, `distance`, `interference`, `highlight`

**Files:**
- Modify: `crates/planora-plugin-host/src/{lib.rs,runtime.rs,services.rs}`, `crates/planora-app/src/{plugin_model.rs,plugin_document.rs,state.rs}`
- Test: `crates/planora-app/tests/plugin_model.rs`, `plugins/test-faelle/src/lib.rs`

**Interfaces – Produces:**

```rust
// HostServices (Vorgabe: Err(unavailable()) bzw. nichts); Host prüft Right::ModelRead
fn model_bodies(&mut self, plugin: &str) -> Result<Vec<BodyInfo>, String>;
fn model_distance(&mut self, plugin: &str, a: u64, b: u64) -> Result<f64, String>;
fn model_interference(&mut self, plugin: &str, a: u64, b: u64) -> Result<f64, String>;
fn model_highlight(&mut self, plugin: &str, bodies: Vec<u64>);
// ModelCache
pub(crate) fn bodies(&mut self) -> Vec<BodyInfo>;
// AppState
pub plugin_highlight: Vec<FeatureId>,   // Ersteller; ihre Flächen gehen in `marked` von rebuild_scene
```

- `ModelCache::refresh` kopiert je Ersteller die sichtbaren Körper als `Arc<Solid>` (bzw. Netz) nur, wenn sich ihr `result_version` geändert hat; Hülle und Volumen (`mass_properties`, Genauigkeit wie die Messwerkzeuge) erst bei Bedarf und danach behalten. Ein Ersteller mit mehreren Körpern (Extrusion mehrerer Profile) ist **ein** Eintrag: Hülle vereinigt, Volumen summiert; `distance`/`interference` rechnen über alle seine Körper (kleinster Abstand bzw. Summe).
- `distance`: Hüllen getrennt ⇒ `planora_measure::closest` (Netz-Körper über `Element::MeshBody`); sonst erst `interference > 0` ⇒ 0, dann `closest`. `interference`: Hüllen getrennt ⇒ 0; sonst `kernel.boolean(a, b, Intersection)`, `EmptyResult` ⇒ 0, sonst Volumen; Netz-Körper ⇒ `Err` mit Text `plugin-body-mesh-no-volume`; unbekannte Kennung ⇒ `unknown-body`. Abbruch über die Frist des Hauptaufrufs (`cancel` fragt die harte Frist).
- `highlight`: ersetzt die Hervorhebung des Plug-ins; leere Liste löscht; unbekannte Kennungen fallen weg; endet mit der Instanz (dort, wo `cancel_long_steps` beim Ende eines Plug-ins läuft) und beim Tab-Wechsel. Mehrere Plug-ins: Vereinigung.
- `test-faelle`: `koerper-liste` (meldet `id name owner volume` je Körper), `koerper-abstand <a> <b>` aus den ersten zwei Körpern, `koerper-ueberschneidung`, `koerper-hervor`, `koerper-hervor-aus`.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn liste_mit_huelle_und_volumen() { /* Quader 10×10×5 (Nutzer) + Plug-in-Körper ⇒ zwei Einträge, Volumen 500 ± 1e-6, Besitzer None bzw. Some(id) */ }
  #[test] fn abstand_und_beruehrung() { /* zwei Quader 3 mm auseinander ⇒ 3; berührend ⇒ 0; ineinander ⇒ 0 */ }
  #[test] fn ueberschneidung_volumen() { /* 1 mm überlappend ⇒ 50; getrennt ⇒ 0; Netz-Körper ⇒ Err */ }
  #[test] fn hervorheben_bis_naechster_aufruf_oder_ende() { /* hervor ⇒ marked enthält Flächen; hervor-aus ⇒ leer; Plug-in abschalten ⇒ leer */ }
  #[test] fn lesen_braucht_model_read() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_model -j 4` → FAIL.
- [ ] **Step 3: Implement**; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-plugin-host` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 8: Körper lesen und prüfen`.

### Task 9: Stabile Profil-Kennung und `model.profile`

**Files:**
- Modify: `crates/planora-sketch/src/{profile.rs,profile_ref.rs}`, `crates/planora-app/src/plugin_model.rs`, `crates/planora-plugin-host/src/{lib.rs,runtime.rs,services.rs}`
- Test: `crates/planora-sketch/tests/profile_key.rs` (neu), `crates/planora-app/tests/plugin_model.rs`

**Interfaces – Produces:**

```rust
// planora-sketch, profile.rs
/// Text-Kennung eines Profils aus seinem Verweis (`ProfileRef`): je Stück Kurve, u0, u1 (als
/// Bitmuster hexadezimal), Seite, Länge; äußerer Rand und Löcher getrennt; Präfix „p1:“.
pub fn profile_key(r: &ProfileRef) -> String;
/// Umkehrung; `None` bei fremdem Präfix oder kaputtem Text.
pub fn parse_profile_key(key: &str) -> Option<ProfileRef>;
// HostServices
fn model_profile(&mut self, plugin: &str, sketch: u64, key: &str) -> Result<Option<Profile>, String>;
```

- `model.profiles` füllt `key` aus `ExtractedProfiles::refs[i]`; die Reihenfolge der Profile spielt keine Rolle.
- `model.profile(sketch, key)`: Schlüssel lesen, mit `ExtractedProfiles::find` (Maß `J` wie beim Wiederfinden der Extrusionsprofile) suchen; nicht gefunden ⇒ `Ok(None)` (Warnung für das Plug-in, kein Fehler); kaputter Schlüssel ⇒ `Ok(None)`; unbekannte Skizze ⇒ `Err` wie `profiles`. Der `key` im Ergebnis ist der heutige (er kann nach Skizzenänderungen anders lauten als der gesuchte).
- Schlüssellänge zählt zu `MAX_PROFILE_BYTES` der Antwort.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn schluessel_rundreise() { /* profile_key ⇒ parse ⇒ gleicher ProfileRef */ }
  #[test] fn schluessel_unabhaengig_von_der_reihenfolge() { /* zwei Kreise, Reihenfolge der Kurven getauscht ⇒ jedes Profil hat denselben key */ }
  #[test] fn profil_uebersteht_mass_aenderung() { /* Rechteck, key merken, Breite ändern ⇒ model.profile(sketch, key) = Some, neue Breite */ }
  #[test] fn verlorenes_profil_ist_none() { /* Kurve löschen ⇒ Ok(None) */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-sketch --test profile_key; cargo test -p planora-app --test plugin_model -j 4` → FAIL.
- [ ] **Step 3: Implement**; `test-faelle` `profil-key` (merkt den key des ersten Profils im Datenordner) und `profil-wieder` (meldet `profil da`/`profil weg`); Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 9: Stabile Profil-Kennung`.

### Task 10: Dialog-Wahl: `pick-kind::body` und Profil mit `key`

**Files:**
- Modify: `crates/planora-app/src/{state.rs,viewport.rs,plugins.rs,plugin_dialog.rs}`, `crates/planora-plugin-host/src/raw.rs`
- Test: `crates/planora-app/tests/plugin_dialog.rs`

**Interfaces – Produces:**

```rust
// state.rs
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModelPickKind { #[default] Sketch, Profile, Body }
pub struct ModelPick { pub kind: ModelPickKind, /* statt `profile: bool`, Rest wie bisher */ }
pub enum ModelPicked { Cancelled, Sketch(FeatureId), Profile(FeatureId, usize, String /*key*/), Body(FeatureId /*Ersteller*/) }
```

- `Body`: die 3D-Ansicht hebt den Körper unter dem Mauszeiger hervor (wie die Flächenwahl, `PickFilter` für Körperflächen), ein Klick liefert `body_creator` des getroffenen Körpers; Netz-Körper zählen mit.
- `finish_pick`: `ModelPicked::Profile(id, i, key)` ⇒ `Picked::Profile((id.0, i as u32, key))`, `Body(id)` ⇒ `Picked::Body(id.0)`; Hinweistext `plugin-pick-body-hint` und leerer Text `plugin-pick-body-none` in de/en; `plugin_dialog.rs:268` prüft `(PickKind::Body, Picked::Body(_))`.

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn koerper_waehlen_liefert_ersteller() { /* Dialog mit pick(body), Klick auf verschobenen Quader ⇒ changed mit Picked::Body(Quader-Kennung) */ }
  #[test] fn profil_waehlen_liefert_key() { /* Picked::Profile(_, _, key) mit key == model.profiles()[i].key */ }
  #[test] fn esc_beendet_koerperwahl_ohne_wert() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_dialog -j 4` → FAIL.
- [ ] **Step 3: Implement**.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 10: Körper und Profil mit Kennung im Dialog wählen`.

### Task 11: Bearbeiten über das Plug-in

**Files:**
- Modify: `crates/planora-app/src/{browser.rs,history_bar/view.rs,state.rs,app.rs,plugin_bodies.rs,plugin_status.rs}`
- Test: `crates/planora-app/tests/plugin_bodies.rs`

**Interfaces – Consumes:** Task 5 (`PluginHost::edit_body`), Task 3 (`body_creator`).

**Interfaces – Produces:**
- `AppState::plugin_edit_requests: Vec<FeatureId>`; `browser::edit(state, id)`: ist `id` (oder bei einer Körperzeile ihr Ersteller) ein Plug-in-Körper, wird nach `try_close_sketch()` (wie heute) `id` dort eingereiht statt `edit_request`. Gilt für Doppelklick im Baum, Doppelklick in der Verlaufsleiste und Kontextmenü „Bearbeiten“.
- `pub fn deliver_edits(ws: &mut Workspace)` in `plugin_bodies.rs`, aufgerufen in `app.rs` neben `edit_request` (app.rs:3549): je Kennung `publish`, dann `ws.plugins.host.edit_body(owner, id, params)`; danach `apply_commits`. Liefert es `false`: Statuszeile (Stufe Warnung, `StatusLog::push`) mit `tr!("plugin-body-owner-missing", name = owner_name)` = „Der Körper stammt vom Plug-in „{ $name }“, das nicht läuft – Bearbeiten geht erst wieder mit dem Plug-in.“; nichts ändert sich.
- Ein Abbruch im Dialog des Plug-ins hinterlässt nichts (kein Schritt ohne `commit`).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn doppelklick_ruft_on_edit_body() { /* koerper-einfuegen, browser::edit(id) ⇒ Meldung „bearbeiten <id> <len>“ mit den gespeicherten params */ }
  #[test] fn doppelklick_auf_verschobenen_koerper() { /* Körperzeile nach Verschieben ⇒ derselbe Aufruf mit Ersteller-Kennung */ }
  #[test] fn ohne_plugin_meldung_in_der_statuszeile() { /* Plug-in abschalten, edit ⇒ StatusLog enthält den Text, Dokument und Verlauf unverändert */ }
  #[test] fn bearbeiten_bei_offener_skizze_schliesst_sie_zuerst() { }
  #[test] fn bearbeiten_abbrechen_hinterlaesst_nichts() { /* test-faelle on-edit-body öffnet Dialog; cancel ⇒ Verlauf unverändert */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_bodies -j 4` → FAIL.
- [ ] **Step 3: Implement**; `test-faelle` `on-edit-body` öffnet bei params `b"dialog"` einen Dialog, `ok` ⇒ replace mit leerem label-key, `cancel` ⇒ nichts; Pakete neu bauen.
- [ ] **Step 4: Run** wie Step 2 → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 11: Plug-in-Körper bearbeiten`.

### Task 12: Anzeige: Verlauf, Baum, Farbe, Ordner, Bemerkung

**Files:**
- Modify: `crates/planora-app/src/{browser.rs,history_bar/model.rs,history_bar/view.rs,plugin_icons.rs,properties.rs,state.rs}`, `crates/planora-render/src/scene.rs`, `crates/planora-drawing/src/parts.rs` bzw. die Stelle, die Stücklistenzeilen füllt
- Test: `crates/planora-app/tests/plugin_bodies.rs`, `crates/planora-render/src/scene.rs` (Modultest)

**Interfaces – Consumes:** Task 3 (`set_plugin_body_look`, `PluginBody`).

**Interfaces – Produces:**

```rust
// planora-render/src/scene.rs
/// Wie `build_scene_marked`; `base[body]` ersetzt `palette.face_base` (sRGB, RGBA), fehlend = Vorgabe.
pub fn build_scene_styled(meshes: &[&Mesh], highlight: &Highlight, marked: &[Pick], base: &[Option<[f32; 4]>], palette: &Palette) -> SceneData;
```

- Verlauf: Eintrag je Plug-in-Körper mit dem Symbol des Plug-ins (`plugin_icons`), Rückfall allgemeines Plug-in-Symbol; Name = Feature-Name; Tooltip nennt das Plug-in.
- Baum: Plug-in-Körper mit `folder` stehen unter „Körper“ in einem Unterordner je (Besitzer, Ordnername); Läuft der Besitzer nicht (nicht installiert, aus, ausgefallen): Hinweis-Symbol an der Zeile, Tooltip `tr!("plugin-body-owner-missing-tooltip", name = owner_name)`; kommt das Plug-in (gleiche Id) wieder, verschwindet der Hinweis.
- Farbe: `rebuild_scene` übergibt je Körper die Farbe seines Erstellers (`PluginBody::color`), über `build_scene_styled`; Auswahl/Hover gehen weiter vor.
- Bemerkung: füllt die Spalte „Bemerkung“ der Stückliste, solange der Nutzer dort keinen eigenen Text gesetzt hat (`RowOverride::note == Auto`).
- Eigenschaften (`properties.rs`): bei einem Plug-in-Körper Felder Farbe (Farbwahl + „Vorgabe“), Ordner (Text), Bemerkung (Text); jede Änderung ist ein Rückgängig-Schritt über `set_plugin_body_look` und setzt das Nutzer-Flag des Werts (Name über das vorhandene Umbenennen).

- [ ] **Step 1: Failing Tests**
  ```rust
  #[test] fn farbe_des_koerpers_in_der_szene() { /* build_scene_styled mit base[0] = Some(rot) ⇒ Eckpunkte von Körper 0 rot, Körper 1 face_base */ }
  #[test] fn gleicher_ordner_ein_unterordner() { /* zwei Körper „Zahnräder“ ⇒ ein Ordnerknoten mit zwei Zeilen */ }
  #[test] fn hinweis_ohne_plugin() { /* Plug-in entfernt ⇒ Zeile mit Hinweis und Tooltip; wieder installiert ⇒ ohne */ }
  #[test] fn nutzerfarbe_gewinnt_bei_replace() { /* Farbe in Eigenschaften ändern, koerper-ersetzen mit anderer Farbe ⇒ Nutzerfarbe bleibt; Ordner unverändert ⇒ neuer Ordner gilt */ }
  #[test] fn bemerkung_in_der_stueckliste() { }
  #[test] fn dokument_ohne_plugin_oeffnen_rechnen_speichern() { /* Datei mit Plug-in-Körper ohne installiertes Plug-in: öffnen, verschieben, Bohrung, speichern, wieder öffnen ⇒ alles Ok, params bytegleich */ }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test plugin_bodies -j 4; cargo test -p planora-render` → FAIL.
- [ ] **Step 3: Implement**; Schlüssel `plugin-body-owner-missing-tooltip`, Feldbeschriftungen in de/en.
- [ ] **Step 4: Run** wie Step 2 → PASS; clippy `planora-render`, `planora-app`.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 12: Plug-in-Körper im Verlauf, Baum und in der Ansicht`.

### Task 13: Beispiel `beispiel-zahnrad`

**Files:**
- Create: `plugins/beispiel-zahnrad/{Cargo.toml,plugin.toml,src/lib.rs,languages/de.ftl,languages/en.ftl,icons/zahnrad.svg}`
- Modify: `plugins/Cargo.toml` (Mitglied), `tools/build-plugins.ps1` und `tools/build-plugins.sh` (Namensliste), `crates/planora-plugin-host/tests/runtime.rs` (`sources_match_packages`, `examples_are_0_6`), Paket `crates/planora-plugin-host/tests/data/beispiel-zahnrad.pcplugin` + `.quelle-sha256`
- Test: Create `crates/planora-app/tests/beispiel_zahnrad.rs`

**Interfaces – Produces:** `beispiel-zahnrad` (Id `planora.beispiel-zahnrad`, Version 0.1.0, `api = "0.6"`, Rechte `model-read`, `model-write`, Lizenz GPL-3.0-only):
- Befehl `zahnrad` „Zahnrad“ (Platz `menu.create`): Dialog mit Zähne (Zahl, 6–200), Modul (Länge), Dicke (Länge), Bohrung (Länge, 0 = keine), Skizzenprofil (optional, `pick(profile)`: Lage aus der Skizzenebene des gewählten Profils, Mitte = Mitte seiner Hülle; über `key` gemerkt und mit `model.profile` wiedergefunden, verloren ⇒ `ui.status` Warnung und Lage auf der XY-Ebene). „OK“ ⇒ `rights.request(model-write)` beim ersten Mal, dann `begin("zahnrad-einfuegen")`, `insert(extrude, …)` mit Außenkontur als Evolventen-Polylinie (feste Reihenfolge, Start immer am ersten Zahn) und Bohrung als Loch, `params` = die Dialogwerte (kleines eigenes Byteformat mit Versionsbyte), `props.folder = "Zahnräder"`, `commit`.
- `on-edit-body(body, params)`: Dialog mit den gespeicherten Werten; „OK“ ⇒ `begin("")` (Host-Name „<Name> bearbeiten“), `replace`, `commit`; „Abbrechen“ ⇒ nichts.
- Befehl `abstand` „Abstand prüfen“ (Platz `menu.inspect`): Dialog mit zwei Feldern `pick(body)`; zeigt Abstand und Überschneidung (`model.distance`, `model.interference`) als Text im Dialog, hebt beide hervor (`model.highlight`), beim Schließen `highlight([])`.

- [ ] **Step 1: Failing Tests** (in `tests/beispiel_zahnrad.rs`)
  ```rust
  #[test] fn zahnrad_einfuegen_ein_schritt() { /* Dialog ok mit 20 Zähnen, Modul 2, Dicke 10, Bohrung 8 ⇒ ein Plug-in-Körper, Volumen > 0, Verlauf +1, Ordner „Zahnräder“ */ }
  #[test] fn doppelklick_zeigt_gespeicherte_werte_und_ersetzt() { /* edit ⇒ Dialog mit 20; ok mit Dicke 12 ⇒ gleiche Kennung, Verlauf „Zahnrad bearbeiten“ */ }
  #[test] fn bohrung_des_nutzers_ueberlebt_bearbeiten() { /* Skizze auf Seitenfläche, Bohrung abziehen; Dicke ändern ⇒ alle Features Ok */ }
  #[test] fn abstand_pruefen() { /* zwei Zahnräder 5 mm auseinander ⇒ Dialogtext nennt 5 mm und Überschneidung 0; hervorgehoben */ }
  #[test] fn profil_ueber_key_wiedergefunden() { }
  ```
- [ ] **Step 2: Run** `cargo test -p planora-app --test beispiel_zahnrad -j 4` → FAIL.
- [ ] **Step 3: Implement**; Paket bauen und einchecken.
- [ ] **Step 4: Run** wie Step 2, dazu `cargo test -p planora-plugin-host --test runtime` → PASS.
- [ ] **Step 5: Commit** `Plug-ins Etappe 6 Task 13: Beispiel beispiel-zahnrad`.

### Task 14: Doku und Abschlussprüfung

**Files:** Modify `docs/plugins/entwickler.md` (nur noch 0.6: Interface `bodies` mit Regeln und Fehlerkennungen, Bauanleitungen mit Einheiten und Lage, Grenzen-Tabelle um `params`/Name/Ordner/Bemerkung/STEP/Netz/Profil, **Pflicht zur gleichen Segmentreihenfolge und gleichem Startsegment** für Bezüge über `replace` (Festlegung 3), Drehen nur in den Grenzen des Kerns, Kennung = Feature-Kennung, `on-edit-body`, Nutzerwerte gewinnen, `model.bodies/distance/interference/highlight/profile`, `key`, `pick-kind::body`, Beispiel `beispiel-zahnrad`), `docs/plug-ins.md` (Recht „Modell ändern“, Plug-in-Körper bearbeiten, Körper ohne Plug-in mit Hinweis, Farbe/Ordner/Bemerkung), `CHANGELOG.md`, `docs/superpowers/offene-punkte.md` (Abschnitt „Plug-ins Etappe 6“: Drehen mit Löchern/Winkel < 360 wartet auf den Kern, kein Geometrieabgleich der Bezüge, Gruppen im Verlauf, Körper in Jobs, B-Rep lesen; die Abweichungen unten)

- [ ] **Step 1: Doku schreiben** (Plattformen wie bisher einschließlich Ubuntu, wo sie genannt werden).
- [ ] **Step 2: Abschlussprüfung Windows:** je Crate `cargo fmt -p <crate> -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace --no-fail-fast -j 4`; `cargo deny check`; im Ordner `plugins/` `cargo deny check --config ../deny.toml` → alles grün. Ubuntu-Lauf macht der Controller.
- [ ] **Step 3: Commit** `Plug-ins Etappe 6 Task 14: Doku und Abschluss`.

## Spec-Abdeckung

| Spec | Task |
|---|---|
| Vertrag 0.6, nur eine Fassung, 0.5 abgelehnt, Beispiele und `test-faelle` umgestellt | 1 |
| Recht `model-write` angeboten, Abfrage beim ersten Gebrauch | 5 |
| `body-recipe` extrude/revolve/step/mesh, Drehen in Kerngrenzen (Festlegung 1), Lage | 2 |
| `body-props`, Nutzerwerte gewinnen (Festlegung 4) | 2, 3, 12 |
| `bodies` insert/replace/remove/own, nur im Schritt (auch lang und `on-job`), Besitz, `params` ≤ 1 MiB, Prüfung wie beim Bau, `rollback` | 5, 6 |
| `FeatureKind::PluginBody`, Neuberechnung, Flächenmarken, Bezüge überleben `replace` (Festlegung 3) | 3 |
| STEP in der Formtabelle (geteilt), Netze in der Netztabelle | 3, 4 |
| Gewöhnlicher Körper (verschieben, verrechnen, Stückliste, Export), Löschen über `on-model` | 3, 7, 12 |
| Kennung = Feature-Kennung überall, auch `tree.body` (Festlegung 2) | 3, 7 |
| Verlauf: Eintrag je Körper, Symbol, ein Schritt je Befehl | 6, 12 |
| Bearbeiten per Doppelklick/Kontextmenü, „<Name> bearbeiten“, Meldung ohne Plug-in | 6, 11 |
| Ohne Plug-in: bauen, speichern, Hinweis-Symbol, Wiederkehr | 12 |
| `bodies()`, `distance`, `interference`, `highlight` | 8 |
| Stabiler `key`, `model.profile` | 9 |
| `pick-kind::body`, Profil mit `key` (Festlegung 5) | 10 |
| Format 26 nur mit Plug-in-Körper, alte Dateien bytegleich | 4 |
| Beispiel `beispiel-zahnrad` | 13 |
| `test-faelle`-Fälle (fremd ersetzen, ohne Schritt, Rollback, ungültig, STEP zweimal, `params` > 1 MiB) | 5, 6 |
| Host/App-Tests (Bohrung, ohne Plug-in, Format 26, Doppelklick) | 3, 4, 11, 12 |
| Doku inkl. Segmentreihenfolge | 14 |

## Abweichungen vom Wortlaut der Spec (mit Grund)

- `model.bodies` liefert `result<list<body-info>, string>` statt `list<body-info>`: wie `sketches`/`profiles` braucht es einen Fehler für „kein Recht“ und „kein Dokument“.
- Ein STEP-Rezept muss genau einen Körper enthalten: eine Bauanleitung baut genau einen Körper, und die Formtabelle hält je Form einen Körper.
- `remove` eines eigenen Körpers, von dem Features des Nutzers abhängen, lehnt mit `in-use` ab: Das Plug-in kann den Nutzer nicht wie das Löschen im Baum fragen.
- Ein Feature mit mehreren Körpern (Extrusion mehrerer Profile) erscheint in `bodies()` als ein Eintrag (Hülle vereinigt, Volumen summiert): Festlegung 2 gibt allen seinen Körpern dieselbe Kennung.
- Farbe, Ordner und Bemerkung sind neue Eigenschaften nur für Plug-in-Körper (das Programm kennt bisher keine Körperfarbe und keine Körperordner); gesetzt werden sie über die Eigenschaften.

## Selbstprüfung

Abgeglichen mit der Spec und den Festlegungen 1–5: jede Anforderung hat einen Task (Tabelle oben). Die Namen `PluginBody`, `PluginRecipe`, `NewRecipe`, `NewPluginBody`, `PluginBodyOp`, `UserSet`, `RecipeError`, `build_recipe`, `apply_plugin_bodies`, `body_creator`, `bodies_of_creator`, `apply_plugin_commit`, `edit_body`, `ModelPickKind`, `profile_key` sind in allen Tasks gleich geschrieben. Jede Zeile der Review Focus hat ihren Test im zuständigen Task (6, 6, 7, 4, 2).
