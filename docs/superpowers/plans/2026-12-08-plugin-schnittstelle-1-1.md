# Plug-in-Schnittstelle 1.1 – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Ziel:** Plug-ins bauen über `bodies.insert-compound`/`replace-compound` einen echten Volumenkörper aus einer Schrittfolge (verjüngte Extrusion, Drehung, Kopien, Verbinden/Ausschneiden/Schnittmenge, Verrunden, Fase) mit stabilen Flächenrollen. Das Feature „Extrudieren“ bekommt einen Verjüngungswinkel.

**Architektur:** Die verjüngte Extrusion kommt in den Kern (`planora-kernel`). Die neue Crate `planora-compound` enthält die Verbund-Anleitung als Datentyp, die Aufbauprüfung und das Bauen. Sie liefert strukturierte Fehler ohne Texte. Das Programm (`planora-feature`) und der SDK-Test-Host (Merkmal `kern`) nutzen sie gemeinsam. Der WIT-Vertrag wird additiv auf `@1.1.0` gehoben, Datei auf Format 32.

**Technik:** Rust 2024, wasmtime-Komponenten (WIT), egui, serde.

**Spec:** `docs/superpowers/specs/2026-12-08-plugin-schnittstelle-1-1-design.md` (freigegeben 2026-12-08). Die Anforderungen stehen im Vault: „2026-12-08 Gridfinity - Anforderungen an die Plug-in-Schnittstelle“.

## Global Constraints

- Verhalten wie Autodesk Fusion. Verjüngung: **positiver Winkel = Querschnitt wird entlang der Extrusionsrichtung größer**, Löcher werden dabei kleiner.
- Texte nur über `tr!`/`msg!`, mit Schlüsseln in de und en (`.ftl`). Namen wie in der deutschen und englischen Fusion: „Verjüngungswinkel“ / „Taper Angle“.
- Kommentare auf Deutsch. Kein Autodesk-Material, kein fremder Gridfinity-Code, nur Maße.
- Alte Dateien werden bytegleich geschrieben. Format 32 nur, wenn das Dokument einen Verbund-Körper oder eine Extrusion mit Verjüngung ≠ 0 enthält.
- WIT nur additiv nach „Was eine Nebenversion 1.x ändern darf“ (`docs/plugins/entwickler.md`). Keine neuen Fälle oder Felder in 1.0-Typen, kein neuer Welt-Export. 1.0-Plug-ins laufen unverändert.
- Ein Befehl ist ein Rückgängig-Schritt. Abbruch hinterlässt nichts.
- Jede neue Taste ist belegbar (hier keine neue Taste vorgesehen).
- Neue Dialoge brauchen `.dock_key(…)` aus `detach::DIALOG_KEYS` (hier nur Felder in vorhandenen Dialogen).
- Grenzen: 10 000 Schritte je Körper, 10 000 Kopien je Körper über alle Schritte, 1 000 `edge-pick` je Schritt, `|taper|` < 89°, Verrunden/Fase-Größe > 1e-6 mm. Schlüssel 1–64 Zeichen aus `a-z 0-9 - _`, eindeutig.
- Rollen: `"<key>/<rolle>"`, bei Kopien `"<key>#<n>/<rolle>"` (n ab 1, Muster: erst Richtung 1, dann 2). Bei `symmetric` heißt die untere Hälfte `"Wand n, unten"`.
- Fehlertext: `Schritt <n> (<key>): <Grund>` (n ab 1) mit Kennung `invalid-recipe` bzw. `unsupported`.
- Lizenzen mit `cargo deny check` (Wurzel und `sdk/`). Bauen mit `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, nie auf C:.
- `cargo fmt` unter Windows je Crate: `cargo fmt -p <crate> -- --check`.
- Prüfsummen der Beispiel-Plug-ins (`tests/data/*.quelle-sha256`, `.pcplugin`) neu bauen, wenn sich ein Beispiel ändert.

## Review Focus

1. **Konkave Profile und Löcher mit Verjüngung:** Ein L-Profil oder ein Ring mit ±30° baut richtig (Volumen nach Formel) oder meldet „Verjüngung zu groß“, aber nie einen ungültigen Körper. Test in Task 1.
2. **Kopien, die sich überlappen oder den Körper durchtrennen:** Überlappende Magnetlöcher werden trotzdem korrekt abgezogen. Zerfällt der Körper durch einen Ausschnitt, gibt es `invalid-recipe` mit dem Schritt. Tests in Task 4.
3. **`edge-pick`, der nach einem Ausschnitt auf geteilte Flächen trifft:** Ein Boden, der durch Löcher geteilt ist, rundet an allen passenden Kanten. Ein `edge-pick` ohne Treffer liefert den Fehler „keine Kante gefunden“. Test in Task 5.
4. **`replace-compound` auf einen 1.0-Körper und `replace` auf einen Verbund-Körper:** Beides geht, das Feature behält seine Id, und Bezüge auf den ganzen Körper laufen weiter. Test in Task 7.
5. **Alte Datei mit Plug-in-Körper (Format 26–31) öffnen und speichern:** Sie wird bytegleich geschrieben. Test in Task 8.

---

### Task 1: Verjüngte Extrusion im Kern

**Files:**
- Create: `crates/planora-kernel/src/extrude_taper.rs` (Versatz der Konturen, schräge Wände)
- Modify: `crates/planora-kernel/src/lib.rs` (Modul und `pub use`), `crates/planora-kernel/src/kernel.rs` (Trait-Methode), `crates/planora-kernel/src/error.rs` o. ä. (neuer Fehler)
- Test: `crates/planora-kernel/tests/extrude_taper.rs`

**Interfaces:**
- Produces: `pub fn extrude_tapered(profile: &Profile, frame: &Frame, height: f64, taper_deg: f64, tol: &Tolerance) -> Result<Solid, KernelError>`. Trait: `fn extrude_tapered(&self, profile: &Profile, frame: &Frame, height: f64, taper_deg: f64) -> Result<Solid, KernelError>`. Neuer Fall `KernelError::TaperTooLarge` (Text über i18n, de „Die Verjüngung ist zu groß für dieses Profil.“, en „The taper is too large for this profile.“).
- Rollen wie `extrude`: „Deckel“, „Boden“, „Wand n“, „Loch j, Wand n“.

- [ ] **Step 1: Tests schreiben** (Volumen über `planora-measure` wie in den übrigen Kerntests)
  - `taper_null_ist_extrude`: Quadrat 10×10, h = 5, taper 0 ergibt dieselben Flächenrollen und dasselbe Volumen (500) wie `extrude`.
  - `quader_positiv_wird_breiter`: Quadrat 10×10, h = 10, +10°. Oben ist die Kante 10 + 2·10·tan 10°. Das Volumen ist das eines Pyramidenstumpfs (`h/3·(A1+A2+√(A1·A2))`), Toleranz 1e-6 relativ. Die Ausdehnung in x am Deckel ist größer als am Boden.
  - `quader_negativ_wird_schmaler`: dasselbe mit −10°.
  - `kreis_wird_kegelstumpf`: Kreis r = 5 aus zwei Bögen, h = 4, −30°. Das Volumen ist das eines Kegelstumpfs. Die Seitenflächen sind `SurfaceKind::Cone`.
  - `abgerundetes_quadrat_45_grad`: Gridfinity-Fuß, Quadrat 41,5 mm mit Eckradius 4, h = 2,15, −45°. Der Körper ist gültig, das Volumen stimmt mit der Formel (Prismatoid aus versetztem Profil) auf 1e-6.
  - `loch_wird_bei_positiv_kleiner`: Ring außen 10, innen 4, +20°. Das Loch ist oben kleiner, das Volumen stimmt.
  - `l_profil_konkav`: L-Profil mit ±30° ist gültig, das Volumen stimmt.
  - `zu_grosse_verjuengung`: Quadrat 10, h = 10, −45° (oben Kante −10) gibt `Err(KernelError::TaperTooLarge)`. Ebenso ein Kreisloch, das zuwächst.
  - `winkel_grenzen`: 89° und NaN geben `InvalidDimension`.
- [ ] **Step 2:** `cargo test -p planora-kernel --test extrude_taper` schlägt fehl (Funktion fehlt).
- [ ] **Step 3: Umsetzen.** Jede Schleife wird in der Ebene um `d = h·tan(taper)` nach außen versetzt (Löcher in Gegenrichtung). Linie → Linie, Bogen → Bogen mit Radius ± d. Bei nicht tangentialen Ecken werden die versetzten Nachbarn geschnitten (Gehrung). Kollaps: Segment kürzer als `tol.linear` oder umgedreht, Radius ≤ `tol.linear`, oder die versetzten Schleifen schneiden sich (`check_self_intersection`/`check_hole_layout` auf dem Deckelprofil) → `TaperTooLarge`. Wände: Linie → `Surface::Plane`, Bogen → `Surface::Cone` (Achse = Bogenmitte entlang `frame.z`). `taper == 0` ruft `extrude`.
- [ ] **Step 4:** Die Tests sind grün, ebenso `cargo test -p planora-kernel` insgesamt.
- [ ] **Step 5:** Commit „Kern: verjüngte Extrusion“.

### Task 2: Kern-Helfer für Verbund-Rollen und Kantenwahl

**Files:**
- Modify: `crates/planora-kernel/src/topology.rs`, `crates/planora-kernel/src/blend/topo.rs` (`role_label`)
- Test: `crates/planora-kernel/tests/roles.rs`

**Interfaces:**
- Produces:
  - `impl Solid { pub fn prefix_roles(&mut self, prefix: &str) }`: Jede Marke mit `origin == 0` bekommt `role = format!("{prefix}/{role}")`.
  - `pub fn edges_between(&self, a: impl Fn(&FaceTag) -> bool, b: impl Fn(&FaceTag) -> bool) -> Vec<Id<Edge>>`: alle Kanten, deren eine Nachbarfläche `a` und andere `b` erfüllt (in beliebiger Reihenfolge), aufsteigend nach Id, ohne Doppelte.
  - `pub fn shell_count(&self) -> usize`, falls es das noch nicht gibt.
  - `role_label` zeigt `korpus#3/Wand 2` lesbar an: de „korpus 3: Wand 2“, en entsprechend.

- [ ] **Step 1: Tests:**
  - `prefix_setzt_nur_unzugewiesene`
  - `edges_between_quader_deckel_wand1` (genau 1 Kante)
  - `edges_between_symmetrisch` (a/b vertauscht ergibt dasselbe)
  - `role_label_verbund`
- [ ] **Step 2:** Die Tests schlagen fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Die Tests sind grün.
- [ ] **Step 5:** Commit.

### Task 3: Crate `planora-compound`: Typen und Aufbauprüfung

**Files:**
- Create: `crates/planora-compound/{Cargo.toml,src/lib.rs,src/types.rs,src/check.rs}`
- Modify: Wurzel-`Cargo.toml` (workspace dependency)
- Test: `crates/planora-compound/tests/check.rs`

**Interfaces:**
- Produces (`planora_compound`):
  - `pub struct CompoundRecipe { pub steps: Vec<Step> }`
  - `pub enum Step { Shape(ShapeStep), Fillet(BlendStep), Chamfer(BlendStep) }`
  - `pub struct ShapeStep { pub key: String, pub op: StepOp, pub shape: Shape, pub copies: Copies }`
  - `pub enum StepOp { New, Join, Cut, Intersect }`
  - `pub enum Shape { Extrude { frame: Frame, profile: Profile, depth: f64, direction: Direction, taper_deg: f64 }, Revolve { frame: Frame, profile: Profile, axis: (DVec2, DVec2), angle_deg: f64 } }`
  - `pub enum Direction { OneSide, Symmetric, Reverse }`
  - `pub enum Copies { Once, Grid { count1: u32, count2: u32, step1: f64, step2: f64 }, At(Vec<DVec3>) }`
  - `pub enum FaceKind { Top, Bottom, Side(u32), HoleSide(u32, u32), AllSides, Any }`
  - `pub struct FacePick { pub key: String, pub instance: Option<u32>, pub face: FaceKind }`
  - `pub struct EdgePick { pub a: FacePick, pub b: FacePick }`
  - `pub struct BlendStep { pub key: String, pub edges: Vec<EdgePick>, pub size: f64 }`
  - `pub const MAX_STEPS: usize = 10_000; MAX_COPIES: usize = 10_000; MAX_EDGE_PICKS: usize = 1_000; MAX_KEY_CHARS: usize = 64; MAX_TAPER_DEG: f64 = 89.0;`
  - `pub struct CompoundError { pub step: usize /* ab 1, 0 = ganze Anleitung */, pub key: String, pub kind: ErrorKind, pub unsupported: bool }`
  - `pub enum ErrorKind { FirstNotNew, LaterNew, FirstIsBlend, BadKey, DuplicateKey, TooManySteps, TooManyCopies, TooManyEdgePicks, BadTaper(f64), BadSize(f64), BadDepth(f64), BadGrid, Empty, NoEdge, Splits, Kernel(String), Boolean(String), Blend(String), TaperTooLarge, Cancelled }`. Die Texte bildet der Aufrufer, die Crate hat kein i18n.
  - `pub fn check_structure(r: &CompoundRecipe) -> Result<(), CompoundError>`: Reihenfolge der Prüfung wie Liste: leer → Anzahl Schritte → je Schritt Schlüssel/Doppelte/Op/Zahlen → Kopien gesamt.
  - `impl CompoundRecipe { pub fn point_count(&self) -> usize }` (für die Punktegrenze).
  - `Cargo.toml`: nur `planora-kernel`, `planora-math` (kein `planora-feature`, kein i18n außer über den Kern). `publish` wie die übrigen.

- [ ] **Step 1: Tests** für jede `ErrorKind` aus der Prüfung (Schrittnummer stimmt, z. B. zweiter `new` an Platz 3 → `step == 3`, `LaterNew`), dazu Grenzwerte genau an der Grenze (10 000 Schritte erlaubt, 10 001 nicht; Schlüssel mit 64 Zeichen erlaubt, mit 65 nicht; `Grid { count1: 0, … }` → `BadGrid`).
- [ ] **Step 2:** Die Tests schlagen fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Grün. `cargo deny check` an der Wurzel ist grün.
- [ ] **Step 5:** Commit.

### Task 4: `planora-compound`: Bauen von Formteilen, Kopien und Booleschen Schritten

**Files:**
- Create: `crates/planora-compound/src/build.rs`
- Test: `crates/planora-compound/tests/build.rs`

**Interfaces:**
- Consumes: Task 1 (`extrude_tapered`), Task 2 (`prefix_roles`), Task 3 (Typen).
- Produces: `pub fn build(kernel: &AnalyticKernel, r: &CompoundRecipe, cancel: Option<&AtomicBool>) -> Result<Solid, CompoundError>`. Es ruft zuerst `check_structure`. Das Ergebnis hat Marken mit `origin == 0` und Rollen nach dem Muster der Global Constraints. Ein Abbruch gibt `ErrorKind::Cancelled` (in Task 3 ergänzen).
- Regeln:
  - `Symmetric` mit Verjüngung entsteht aus zwei Hälften: obere Hälfte normal, untere Hälfte gespiegelt mit Rollen `…, unten`, dann vereint.
  - `Copies::Grid` liegt in der Ebene: Richtung 1 = `frame.x`, Richtung 2 = `frame.z × frame.x`.
  - Kopien werden zuerst untereinander vereint, wenn sie sich nicht überlappen (Hüllquader-Test), sonst im balancierten Baum. Danach folgt eine Boolesche Operation mit dem Stand.
  - Nach jedem Schritt muss der Körper genau eine Schale haben, sonst `Splits` mit diesem Schritt.
  - Kernfehler werden zu `Kernel(..)`, `Boolean(..)` oder `TaperTooLarge`. Was der Kern nicht kann (`BooleanError::TooExpensive`), wird `unsupported: true`.

- [ ] **Step 1: Tests:**
  - `block_mit_tasche`: Block 40×40×20 `new`, Tasche 30×30 Tiefe 15 `cut` ab Oberseite. Das Volumen ist 32000 − 13500 = 18500. Die Rollen `block/Deckel`, `block/Wand 1`, `tasche/Boden` existieren.
  - `magnete_als_raster`: Block 84×84×7 und 4×4 Zylinderlöcher r = 3,25, Tiefe 2,4 (`Grid { 4, 4, 21, 21 }`, `cut`). Das Volumen stimmt, die Rollen `magnete#1/Wand 1` bis `magnete#16/…` existieren.
  - `kopien_ueberlappen`: Zwei überlappende Löcher per `At` geben das richtige Volumen.
  - `schnittmenge`: Würfel ∩ Zylinder ergibt das Zylindervolumen.
  - `rollen_unabhaengig_vom_wegfall`: Rezept mit `korpus`, `magnete`, `innen`, und dasselbe ohne `magnete`. Die Mengen der Rollen mit Präfix `korpus/` und `innen/` sind gleich.
  - `rollen_bleiben_bei_masswechsel`: `korpus` 2×2 statt 3×3 und andere Höhe gibt dieselben Rollen `korpus/*`.
  - `zerfaellt`: Ein Ausschnitt quer durch gibt `Splits`, step = 2.
  - `symmetrisch_verjuengt`: Volumen und `Wand 1, unten` existieren.
  - `abbruch`: Ist `cancel` gesetzt, gibt es `Cancelled`.
- [ ] **Step 2:** Die Tests schlagen fehl.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Grün.
- [ ] **Step 5:** Commit.

### Task 5: `planora-compound`: Verrunden und Fase über `edge-pick`

**Files:**
- Modify: `crates/planora-compound/src/build.rs` (oder neu `blend.rs`)
- Test: `crates/planora-compound/tests/blend.rs`

**Interfaces:**
- Consumes: Task 2 `edges_between`, Kern `blend`/`BlendRequest`/`BlendKind::{Fillet{radius}, ChamferEqual{distance}}`.
- `FacePick` passt auf eine Marke, wenn ihr Präfix `key` (und `#instance`, wenn gesetzt) ist und die Restrolle zu `FaceKind` passt:
  - `Top` = „Deckel“, `Bottom` = „Boden“, `Side(n)` = „Wand n“ oder „Wand n, unten“, `HoleSide(j, n)` = „Loch j, Wand n“ (mit oder ohne „, unten“).
  - `AllSides` = jede Wand, `Any` = alles.
  - Bei Drehung: `Side(n)` = „Fläche n“.
- Die Kanten aller `edge-pick` eines Schritts werden vereinigt, dann folgt ein `blend` mit `tangent_chain: false`. Die neuen Flächen bekommen das Präfix des Schritt-Schlüssels.

- [ ] **Step 1: Tests:**
  - `taschenboden_gerundet`: Rundet `tasche/Boden` gegen `tasche/AllSides` mit r = 2. Das Volumen wächst gegenüber ohne Rundung (Material bleibt in den Ecken stehen), die Rollen `rundung/Rundung 1…` existieren.
  - `fase_aussenkante`: Fase an `block/Deckel` gegen `block/AllSides` mit 1 mm. Das Volumen sinkt um die vier Prismen.
  - `geteilter_boden`: Boden mit 4 Löchern wird gerundet; alle Kanten zwischen Boden und Taschenwänden sind gerundet.
  - `keine_kante`: Ein `edge-pick` mit unbekanntem Schlüssel gibt `NoEdge` mit der richtigen Schrittnummer.
  - `radius_zu_gross`: gibt `Blend(..)`.
- [ ] **Step 2–4:** Die Tests schlagen erst fehl, dann wird umgesetzt, dann sind sie grün.
- [ ] **Step 5:** Commit.

### Task 6: Feature „Extrudieren“ mit Verjüngungswinkel

**Files:**
- Modify: `crates/planora-feature/src/model.rs` (`FeatureKind::Extrude { …, taper: f64 }`, auch als Formel-Parameter wie `height`), `compute.rs` (`extrude_tapered`), `crates/planora-project/src/{format.rs,convert.rs}` (Feld `verjuengung`, `#[serde(default, skip_serializing_if = "is_zero")]`), `crates/planora-app/src/feature_dialog.rs` sowie Erstellen-Dialog und Vorschau (Feld unter der Höhe), `crates/planora-app/src/properties.rs`, `crates/planora-i18n/languages/{de,en}.ftl`
- Test: `crates/planora-feature/tests/extrude_taper.rs`, `crates/planora-project/tests/format_32.rs`, App-Test zum Dialog nach dem Muster der vorhandenen Dialogtests

**Interfaces:**
- Produces: `FeatureKind::Extrude { sketch, profiles, height, taper }`. Alle vorhandenen Konstruktoren setzen `taper: 0.0`.
- ftl-Schlüssel: `extrude-taper` = „Verjüngungswinkel“ / „Taper Angle“. `feature-what-extrude-taper` = „Der Verjüngungswinkel der Extrusion“ / „The taper angle of the extrusion“.
- Format: `format_with` gibt 32, sobald eine Extrusion `taper != 0` hat.

- [ ] **Step 1: Tests:**
  - Die Extrusion einer Rechteckskizze mit +10° hat das Volumen eines Pyramidenstumpfs.
  - Rückgängig nach dem Bearbeiten des Winkels ist ein Schritt.
  - Datei: ohne Verjüngung bytegleich wie vorher (vorhandene Rundreisetests). Mit Verjüngung Format 32 und Rundreise mit gleichem Winkel. Format 31 und älter lesen `taper = 0`.
  - Ein zu großer Winkel gibt einen Fehler am Feature und keinen Absturz.
- [ ] **Step 2–4:** rot, dann umsetzen, dann grün. Volle Tests von `planora-feature`, `planora-project`, `planora-app`.
- [ ] **Step 5:** Commit.

### Task 7: Verbund im Dokument (`planora-feature`) mit den Pflichttests A4

**Files:**
- Modify: `crates/planora-feature/Cargo.toml` (+`planora-compound`), `src/plugin_bodies.rs` (`PluginRecipe::Compound(CompoundRecipe)`, `NewRecipe::Compound(CompoundRecipe)`, `build_recipe`, `check_recipe_range`, `profile_points`), Texte in `crates/planora-i18n/languages/{de,en}.ftl`
- Test: `crates/planora-feature/tests/plugin_compound.rs`

**Interfaces:**
- Consumes: `planora_compound::{build, check_structure, CompoundRecipe, CompoundError}`.
- Produces:
  - `build_recipe` baut `Compound` über `planora_compound::build(kernel, r, None)`, dann `check_extent`, `validate`, `assign_origin(origin)` wie heute.
  - `fn compound_error(e: CompoundError) -> RecipeError` formt `tr!("feature-plugin-compound-step", step, key, reason)` mit `Schritt {step} ({key}): {reason}`. Je `ErrorKind` gibt es einen ftl-Schlüssel `feature-plugin-compound-<kind>`.
- Bei `PluginBodyOp::Replace` darf die Rezeptart wechseln (einfach ↔ Verbund). Die Feature-Id bleibt.

- [ ] **Step 1: Tests (A4 Pflicht, siehe Spec „Rollen“):**
  - `tasche_ueberlebt_masswechsel`: Verbund-Körper (Korpus, Innenraum `cut`, 4 Magnete `cut`, Fase). Skizze auf `korpus/Deckel` (Flächenbezug), Extrudieren-Ausschneiden 5 mm. Danach `Replace` mit größerem Korpus und anderer Höhe. Die Tasche ist da (Volumen kleiner als ohne Tasche), keine Warnung, keine Fehler.
  - `wegfall_verschiebt_nichts`: dasselbe ohne Schritt `magnete`. Die Skizze steht weiter, der Bezug ist aufgelöst.
  - `kombinieren_nach_replace`: Ein Kombinieren-Ausschneiden mit einem Werkzeugkörper rechnet nach `Replace` weiter.
  - `replace_wechselt_rezeptart`: Extrude → Verbund → Extrude, gleiche Feature-Id, Bezug auf den ganzen Körper bleibt.
  - `fehlertext_nennt_schritt`: Ein zweiter `new` an Platz 3 gibt Fehlertext, der mit `Schritt 3 (` beginnt, und Kennung `invalid-recipe`.
  - `abbruch_hinterlaesst_nichts`: Ein ungültiger Verbund in `apply_plugin_bodies` hinterlässt keinen Verlaufsschritt.
- [ ] **Step 2–4:** rot, dann umsetzen, dann grün. Volle Tests von `planora-feature`.
- [ ] **Step 5:** Commit.

### Task 8: Datei: `AnleitungDto::Verbund`, Format 32

**Files:**
- Modify: `crates/planora-project/src/{format.rs,convert.rs}` (`FORMAT_VERSION = 32`, `needs_format_32`, `plugin_body_to/from`)
- Test: `crates/planora-project/tests/format_32.rs` (mit dem Test aus Task 6 zusammenlegen)

**Interfaces:**
- `AnleitungDto::Verbund { schritte: Vec<SchrittDto> }`
- `SchrittDto` (tag `typ`):
  - `form { schluessel, op: "neu"|"verbinden"|"ausschneiden"|"schnittmenge", form: FormDto, kopien: KopienDto }`
  - `verrunden { schluessel, kanten: Vec<KantenwahlDto>, groesse }`
  - `fase { … }`
- `FormDto`: `extrudieren { ebene, profil, tiefe, richtung, verjuengung }` oder `drehen { … }`. `verjuengung` wird nur geschrieben, wenn es ≠ 0 ist. Feldnamen deutsch wie die übrigen DTOs.

- [ ] **Step 1: Tests:**
  - Rundreise eines Verbunds mit allen Fallarten gibt den gleichen Körper und die gleichen Rollen.
  - Das Dokument mit Verbund hat Format 32.
  - **Review Focus 5:** Eine alte Datei mit 1.0-Plug-in-Körper (Format 26–31, vorhandene Fixtures) wird bytegleich geschrieben.
  - Ein Programm mit Format 31 lehnt 32 ab (vorhandene Regel).
- [ ] **Step 2–4:** rot, dann umsetzen, dann grün.
- [ ] **Step 5:** Commit.

### Task 9: Vertrag 1.1 im Programm (WIT, Host, App)

**Files:**
- Modify:
  - `sdk/planora-plugin/wit/plugin.wit` (`@1.1.0`, neue Typen und Funktionen genau wie in der Spec)
  - `crates/planora-plugin-api/src/lib.rs` (`API_MINOR = 1`, `API_VERSION = "1.1"`)
  - `sdk/planora-plugin-package/src/lib.rs` (`API_MINOR`, Test `versionsregel`: "1.1" angenommen, "1.2" abgelehnt)
  - `crates/planora-plugin-host/src/{bindings.rs,runtime.rs,raw.rs,codes.rs,lib.rs}` (`VERTRAG = "1.1.0"`, `bodies::Host::{insert_compound, replace_compound}`, Heben mit Budget und Punktezählung)
  - `crates/planora-app/src/plugin_bodies.rs` (`compound_from_wit`, `bodies_insert_compound`, `bodies_replace_compound`)
  - `crates/planora-app/src/plugin_contract.rs` (Grenzen-Tabelle)
- Test: `crates/planora-plugin-host/tests/vertrag_nebenversion.rs` (+ `plugin_1_0_laeuft_mit_programm_1_1`), `crates/planora-app/tests/plugin_compound.rs`; das Plug-in `plugins/test-faelle` bekommt den Fall `verbund`

**Interfaces:**
- Consumes: Task 7 `NewRecipe::Compound`.
- `compound_from_wit(r: CompoundRecipe /*WIT*/) -> Result<planora_compound::CompoundRecipe, String>` prüft Ebene und Profile wie `recipe_from_wit` und prüft dann `check_structure`. Fehler werden zu `invalid-recipe: Schritt n (key): …`.
- Neue Kennzahlen in `LIMITS`: `compound-steps` 10000, `compound-copies` 10000, `compound-edge-picks` 1000, `compound-key-chars` 64, `taper-deg` 89.

- [ ] **Step 1: Tests:**
  - Ein vorhandenes 1.0-Test-Plug-in lädt und läuft mit Programm 1.1 unverändert (die vorhandenen Tests `tests/data` bleiben grün).
  - Der Fall `verbund` in `test-faelle` setzt einen Block mit Tasche. `own()` liefert ein Volumen ≈ 18500.
  - `on-edit-body` ersetzt den Körper per `replace-compound`.
  - Fehlerfälle über den Vertrag: doppelter Schlüssel, Verjüngung zu groß, keine Kante. Die Kennung und `Schritt n (key)` stimmen.
  - Grenze: 10 001 Schritte geben `invalid-recipe`.
- [ ] **Step 2–4:** rot, dann umsetzen, dann grün. Danach `.pcplugin` und Prüfsummen in `tests/data` neu bauen.
- [ ] **Step 5:** Commit.

### Task 10: SDK: Hülle, Bauer, Test-Host (Aufbau und Merkmal `kern`)

**Files:**
- Modify: `sdk/planora-plugin/src/{imports.rs,limits.rs,lib.rs}`, `sdk/planora-plugin/src/test_host/koerper.rs`, `sdk/planora-plugin/Cargo.toml` (Merkmal `kern = ["dep:planora-compound", "dep:planora-kernel", "dep:planora-measure"]`, Pfad-Abhängigkeiten `../../crates/…`), `sdk/deny.toml` falls nötig
- Create: `sdk/planora-plugin/src/compound.rs` (Bauer)
- Test: `sdk/planora-plugin/tests/compound.rs`

**Interfaces:**
- `bodies::insert_compound(&CompoundRecipe, &BodyProps, &[u8]) -> Result<u64>` und `bodies::replace_compound(u64, &CompoundRecipe, &BodyProps, &[u8]) -> Result<()>` im Makro `schnittstelle!`.
- Bauer:
  - `Compound::new()`
  - `.shape(key: &str, op: StepOp, shape: Shape) -> &mut Self`
  - `.copies(Copies) -> &mut Self` (gilt für das zuletzt hinzugefügte Formteil)
  - `.fillet(key: &str, edges: &[EdgePick], radius: f64)`
  - `.chamfer(key: &str, edges: &[EdgePick], distance: f64)`
  - `.build() -> CompoundRecipe`
  - Helfer `Shape::extrude(plane, profile, depth)` und `.taper(deg)`.
- Test-Host: `insert_compound` und `replace_compound` prüfen in derselben Reihenfolge und mit denselben Kennungen und Schrittnummern wie das Programm. Mit Merkmal `kern` wird der Körper über `planora_compound::build` gebaut, `body-info.volume` und die Hülle werden gesetzt. Ohne `kern` bleibt die Nullhülle.

- [ ] **Step 1: Tests:**
  - Aufbaufehler (je `ErrorKind` aus der Aufbauprüfung einer) geben dieselbe Kennung wie das Programm.
  - Mit `--features kern`: Block mit Tasche hat Volumen 18500 ± 1e-6.
  - `LIMITS`/`CODES` gleich dem Programm (vorhandener Konsistenztest wird erweitert).
- [ ] **Step 2–4:** rot, dann umsetzen, dann grün. In `sdk/`: `cargo fmt`, `clippy -D warnings`, `test` (mit und ohne `--features kern`), `cargo deny check`.
- [ ] **Step 5:** Commit.

### Task 11: Beispiel `beispiel-block` und Doku

**Files:**
- Create: `plugins/beispiel-block/` (nach dem Muster von `beispiel-zahnrad`: `plugin.toml` mit `api = "1.1"`, Recht `model-write`, Befehl „Block mit Tasche“, Dialog mit Breite, Tiefe, Höhe, Taschentiefe, Lochzahl, Rundung; `on-edit-body`; Sprachen de/en)
- Modify: `plugins/Cargo.toml`, Beispielpaket bzw. `tests/data` wie bei den übrigen Beispielen, `docs/plugins/entwickler.md` (neuer Abschnitt „Zusammengesetzte Körper (1.1)“, „Versionen“, Fehlerkennungen, Grenzen-Tabelle, Test-Host mit `kern`), `docs/funktionen.md` (Verjüngungswinkel), `docs/superpowers/offene-punkte.md` (fehlende Fusion-Felder beim Extrudieren, Kern auf crates.io für `kern`), `CHANGELOG.md` (Unreleased)
- Test: Test im App-Crate, der `beispiel-block` lädt, den Befehl ausführt und das Volumen prüft

- [ ] **Step 1:** Test schreiben, rot.
- [ ] **Step 2:** Beispiel bauen, Prüfsummen neu, Test grün.
- [ ] **Step 3:** Doku schreiben. `cargo planora check` auf dem Beispiel ist ohne Befund.
- [ ] **Step 4:** Commit.

### Task 12: Messtests A7 (Release) und ggf. Optimierung

**Files:**
- Create: `crates/planora-compound/tests/messung.rs` (`#[ignore = "Messung, im Release-Build mit --ignored --nocapture"]`), mit den Hilfsfunktionen `gridfinity_behaelter(nx, ny, hu, magnete, lippe, teiler)` und `gridfinity_grundplatte(nx, ny, magnete, schrauben)`

**Maße** (öffentlich beschriebene Gridfinity-Norm, nur Zahlen):
- Raster 42 mm, Behälteraußenmaß 41,5 mm, Eckradius 3,75 mm.
- Höhe 7 mm je Einheit.
- Fußprofil in drei Stufen 0,8 mm (45°), 1,8 mm (senkrecht), 2,15 mm (45°).
- Magnetloch Ø 6,5 × 2,4 mm, 4 je Zelle, 26 mm Abstand.
- Schraubenloch Ø 3 mm.
- Lippe mit 45°-Profil.
- Wand 1,2 mm.
Die Zahl der Schritte, Kopien und Rundungen entspricht dem echten Plug-in.

- [ ] **Step 1:** Messtests schreiben. Sie geben die Zeit aus und prüfen die Grenzen: Behälter 3×3×6 mit Magneten, Lippe und 2 Teilern unter 1 s; Grundplatte 6×6 mit Magnet- und Schraubenlöchern unter 3 s.
- [ ] **Step 2:** `cargo test -p planora-compound --release --test messung -- --ignored --nocapture` unter Windows. Ergebnis ins Ledger.
- [ ] **Step 3:** Wird eine Grenze gerissen: Profil messen und optimieren (Kopien vereinen, Hüllquader-Vorprüfung, Reihenfolge). Danach erneut messen.
- [ ] **Step 4:** Commit mit den gemessenen Zeiten in der Nachricht.

### Task 13 (nur wenn Task 12 die Grenze nach dem Optimieren noch reißt): Fortschritt und Abbrechen

**Files:**
- Modify: `crates/planora-feature/src/{recompute.rs,compute.rs,plugin_bodies.rs}` (Abbruchmarke bis `planora_compound::build`), `crates/planora-app` (Fortschrittsanzeige wie bei anderen langen Schritten, z. B. `interference_job.rs` als Muster), Vertrag: `insert-compound`/`replace-compound` geben bei Abbruch `cancelled` (vorhandene Kennung, falls es sie gibt, sonst neu in `CODES`)

- [ ] **Step 1:** Test: Ein Abbruch während des Bauens hinterlässt keinen Verlaufsschritt und das Dokument unverändert.
- [ ] **Step 2–4:** rot, dann umsetzen, dann grün.
- [ ] **Step 5:** Commit.

### Task 14: Gesamtprüfung

- [ ] **Windows:** `cargo fmt -p <crate> -- --check` je geänderter Crate, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`, `cargo deny check`, dazu dasselbe in `sdk/` (mit `--features kern`) und `plugins/`. Messtests im Release.
- [ ] **WSL (Ubuntu):** `~/wsl-s6-full.sh`. Der bekannte Thumbnail-Test als root zählt nicht. Danach den WSL-Speicher aufräumen, siehe CLAUDE.md.
- [ ] **Vault:** Notiz „2026-12-xx Plug-in-Schnittstelle 1.1“, Roadmap. Danach Meldung an die Session Plugin-Pläne (für Gridfinity): 1.1 ist fertig. Das ist erst nach Dennis' Merge „in master“.
