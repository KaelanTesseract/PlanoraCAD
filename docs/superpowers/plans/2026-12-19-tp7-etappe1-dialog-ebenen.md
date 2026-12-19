# TP 7 Etappe 1: Dialog „Konstruktionsgeometrie“ und alle Ebenen – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein gemeinsamer Dialog „Konstruktionsgeometrie“ (Typ/Methode) für Ebenen und Achsen. Dazu kommen drei neue Ebenenmethoden (senkrecht, durch zwei Kanten, entlang Pfad), „Versatz“, „Bis Objekt“ bei der Versatzebene und die Größe Standard/Erweitert.

**Architecture:** Die Rechnung bleibt rein in `planora-feature/src/planes.rs`. `PlaneDef` bekommt drei Varianten, `PlaneFeature` bekommt `offset` und `size`. Die Datei (`planora-project`) schreibt neue Felder nur, wenn sie vom Standard abweichen, und braucht dann Format 38. In der App legt sich ein neues `ConstructDialog` (`construct_dialog.rs`) als gemeinsamer Rahmen um die Körper von `PlaneDialog` und `AxisDialog`. Deren Wahl-Logik bleibt, nur ihr eigenes Fenster entfällt.

**Tech Stack:** Rust, egui/eframe, serde, cargo-nextest, Fluent (`.ftl`).

**Spec:** `docs/superpowers/specs/2026-12-19-tp7-konstruieren-design.md` (Abschnitte 1–5, 8–11; E2/E3 nicht in diesem Plan)

## Global Constraints

- Verhalten, Namen, Dialoge wie Autodesk Fusion. Abweichungen nur mit Begründung in Spec und `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Namen wie in der deutschen/englischen Fusion.
- Neue Aktionen ohne Vorgabetaste, in den Einstellungen belegbar. Vorhandene Kennungen `konstruieren.*` bleiben unverändert.
- Alte Dateien werden bytegleich geschrieben. Format 38 nur, wenn das Dokument eine neue Methode, `offset != 0`, `size == Extended` oder ein „Bis Objekt“ enthält. Format 37 gehört TP 8; wird vor dem Merge ein Zweig mit höherer Nummer gemergt, wird umnummeriert.
- Ein Befehl ist ein Rückgängig-Schritt. Abbruch (Esc, Rechtsklick, Werkzeugwechsel, Abbrechen, ✕) hinterlässt nichts.
- Neue Dialoge brauchen `.dock_key(…)` aus `detach::DIALOG_KEYS`. Der Test `dialog_dock_keys` prüft das. Dialog-Closures leeren außen angelegte Listen am Anfang.
- Kommentare deutsch, keine Farb-Literale (Farben aus dem Thema), kein Autodesk-Material.
- Neue Testdatei → `python tools/bundle-tests.py`.
- `state.rs` nur minimal ändern (Überschneidung mit TP 8, Spec 8).
- Commits: `git -c user.email=info@dennis-guse.de commit`, Trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nicht pushen, nicht mergen.
- Fusion-Dokumente nie speichern.

## Review Focus

1. Eine bestehende Ebene öffnen und ohne Änderung mit OK schließen. Erwartet: kein Rückgängig-Schritt, Datei bleibt im alten Format und bytegleich. → Test in Task 5.
2. Eine Datei aus Format 36 mit Ebenen und Achsen laden und speichern. Erwartet: bytegleich. → Test in Task 4.
3. „Bis Objekt“ zeigt auf einen Skizzenpunkt, dessen Skizze später gelöscht oder unterdrückt wird. Erwartet: Fehler am Feature mit Namen, Abhängige werden übersprungen, kein Absturz. → Test in Task 2.
4. Methode beim Bearbeiten wechseln (Versatz → Winkel), dann Rückgängig. Erwartet: genau ein Schritt, danach wieder die alte Methode mit alten Werten. → Test in Task 5.
5. Pfad mit Abstand über das Ende hinaus oder mit Proportional > 1. Erwartet: Ebene in gerader Verlängerung der Endtangente, kein Fehler. Pfad aus einer Kante der Länge 0: Fehler mit Meldung. → Test in Task 3.

---

### Task 1: Fusion-Abgleich

Ohne Code. Klärt, was die Hilfe offenlässt (Spec 5.3, 5.4, 10, 11), bevor das Modell festgelegt wird. Laut Dennis' Freigabe darf die Session über die Fusion-Verbindung (`mcp__Autodesk_Fusion__*`) in einem neuen, ungespeicherten Dokument bauen, ohne zu fragen. Nie speichern.

**Files:**
- Create: `docs/superpowers/specs/2026-12-19-tp7-fusion-abgleich.md`

- [ ] **Step 1: Festhalten, was Fusion zeigt** (Dialog „Konstruktionsgeometrie“ bzw. API `ConstructionPlaneInput`/`ConstructionAxisInput`):
  - die Steuerelemente für Typ und Methode (Liste oder Knöpfe);
  - die genauen deutschen und englischen Namen aller 8 Ebenen- und 6 Achsenmethoden sowie aller Felder;
  - die Optionen von „Ausdehnung“ je Methode;
  - wo es „Versatz“ gibt;
  - was „Ausdehnung“ und „Größe“ bei Achsen bewirken;
  - ob sich der Typ beim Bearbeiten ändern lässt;
  - bei der senkrechten Ebene: welche Richtung U bzw. V auf XY, XZ, YZ und auf einer ebenen Körperfläche ist;
  - wie groß „Standard“ eine Ebene zeichnet.
- [ ] **Step 2: Vergleichsfälle messen.** Je neue Methode (senkrecht eben U und V, senkrecht gekrümmt, zwei Kanten parallel und schneidend, entlang Pfad proportional, absolut und Bis Objekt) und für Versatz + „Bis Objekt“: Testkörper (Quader 40×30×20 am Ursprung, Zylinder r=10 h=30) aufbauen und Ursprung, Normale und x-Achse der Ebene ablesen (`geometry.origin`, `normal`, `uDirection`). Werte mit 1e-6 mm Genauigkeit in die Abgleich-Datei schreiben.
- [ ] **Step 3: Ergebnis einordnen.** Gibt es Optionen, die die Spec nicht nennt, werden sie in die Spec (5.3/5.4) als Teil von E1 eingetragen. Wird E1 dadurch deutlich größer (mehr als eine zusätzliche Methode oder ein neuer Ausdehnungs-Typ mit eigener Rechnung), wird Dennis gefragt, bevor Task 2 beginnt. Abweichungen, die wir bewusst behalten, kommen in `offene-punkte.md`.
- [ ] **Step 4: Commit** `TP 7 E1 Task 1: Fusion-Abgleich`.

### Task 2: Modell – Versatz, Größe, „Bis Objekt“

**Files:**
- Modify: `crates/planora-feature/src/planes.rs` (Typen ab Z. 55, `PlaneFeature::dependencies` ab Z. 115, `compute_plane` Z. 207)
- Modify: alle Stellen, die `PlaneDef::Offset { base, distance }` oder `PlaneFeature { def }` bauen bzw. zerlegen (`grep -rn "PlaneDef::Offset\|PlaneFeature {" crates`)
- Test: `crates/planora-feature/tests/planes.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
  pub enum PlaneSize { #[default] Standard, Extended }
  pub struct PlaneFeature { pub def: PlaneDef, pub offset: f64, pub size: PlaneSize }
  impl PlaneFeature { pub fn new(def: PlaneDef) -> PlaneFeature } // offset 0, Standard
  PlaneDef::Offset { base: PlaneBase, distance: f64, to: Option<PointRef> }
  ```
  `to: Some(p)`: Die Ebene liegt parallel zur Basis durch den Punkt `p`, `distance` wird nicht verwendet (bleibt aber gespeichert). `offset` verschiebt danach entlang `frame.z` und gilt für alle Methoden. Mittelebene und senkrechte Ebene bieten ihn im Dialog nicht an, die Rechnung wendet ihn trotzdem an.

- [ ] **Step 1: Failing tests** in `tests/planes.rs`:
  - `offset_applies_after_method`: Winkelebene um die X-Achse, 30°, `offset = 5`; erwartet `origin == frame_ohne_offset.origin + z * 5` (1e-9).
  - `offset_plane_to_object_passes_through_point`: Versatz von XY mit `to = Some(SketchPoint)` bei (3,4,12); erwartet `origin.z == 12`, Normale (0,0,1); mit `offset = 2` dann `origin.z == 14`.
  - `offset_plane_to_object_lost_point_is_error`: Die Skizze des Punkts wird gelöscht. Erwartet: Feature-Fehler (nicht Panik), Abhängige übersprungen (Review Focus 3).
  - `to_object_counts_as_dependency`: `dependencies()` enthält die Skizze von `to`.
- [ ] **Step 2:** `cargo nextest run -p planora-feature -E 'test(/^planes::/)'` → FAIL (Kompilierfehler).
- [ ] **Step 3: Umsetzen.** Typen und `PlaneFeature::new`, `compute_plane` wendet `offset` nach der Methode an, `Offset` mit `to` nutzt `resolve_point`. Alle Baustellen auf `PlaneFeature::new(…)` bzw. `to: None` umstellen.
- [ ] **Step 4:** Gleicher Lauf → PASS; `cargo nextest run -p planora-feature` → PASS.
- [ ] **Step 5: Commit** `TP 7 E1 Task 2: Versatz, Größe und Bis Objekt im Modell`.

### Task 3: Modell – drei neue Ebenenmethoden

**Files:**
- Modify: `crates/planora-feature/src/planes.rs`
- Modify: `crates/planora-feature/src/plane_rect.rs` (`plane_base_face`: senkrechte Ebene auf Fläche → deren Fläche)
- Test: `crates/planora-feature/tests/planes.rs`

**Interfaces:**
- Consumes: `PlaneFeature`, `PlaneSize` aus Task 2; `AxisRef`, `PointRef`, `resolve_axis`, `resolve_point`; `AxisEdgeRef` aus `axes.rs`.
- Produces:
  ```rust
  pub enum UvDirection { U, V }
  pub enum PerpBase { Flat(PlaneBase), Curved { face: FaceRef, at: DVec3 } }
  pub enum PathRef { Edges(Vec<AxisEdgeRef>), Axis(AxisRef) }
  pub enum PathExtent { Proportional, Absolute, ToObject(PointRef) }
  PlaneDef::Perpendicular { base: PerpBase, direction: UvDirection, distance: f64, reference: Option<PointRef> }
  PlaneDef::TwoEdges { a: AxisRef, b: AxisRef }
  PlaneDef::AlongPath { path: PathRef, extent: PathExtent, value: f64, tangent_chain: bool }
  pub fn path_length(doc: &Document, path: &PathRef, solids: &[&Solid], tol: &Tolerance) -> Result<Option<f64>, FeatureError> // None bei Achse
  pub fn two_edges_coplanar(doc: &Document, a: &AxisRef, b: &AxisRef, solids: &[&Solid], tol: &Tolerance) -> Result<bool, FeatureError>
  ```
  Rechnung nach Spec 5.3. U/V nach dem Ergebnis von Task 1, ersatzweise U = `frame.x`, V = `frame.y` der Basis. `PathRef::Edges` ist eine zusammenhängende Kette in Laufrichtung der ersten Kante. `tangent_chain` steuert nur die Wahl im Dialog, nicht die Rechnung. `value` ist ein Anteil (Proportional), mm (Absolut) oder der Versatz entlang der Pfadtangente (ToObject: die Ebene geht durch den Pfadpunkt, der dem Objekt am nächsten liegt).

- [ ] **Step 1: Failing tests** mit den Fusion-Werten aus Task 1 als Sollwerten (Toleranz 1e-6), Namen:
  - `perpendicular_flat_u`, `perpendicular_flat_v`, `perpendicular_curved_follows_normal`, `perpendicular_with_reference_passes_through_point`;
  - `two_edges_parallel`, `two_edges_intersecting`, `two_edges_skew_is_error`;
  - `along_path_proportional_half`, `along_path_absolute`, `along_path_to_object`, `along_path_beyond_end_extends_straight` (Review Focus 5), `along_path_zero_length_is_error`, `along_path_chain_of_two_edges`;
  - `new_methods_dependencies`.
- [ ] **Step 2:** Lauf → FAIL.
- [ ] **Step 3: Umsetzen** in `compute_plane` und `dependencies`. Fehlertexte über `tr!` mit neuen Schlüsseln `feature-plane-edges-skew`, `feature-plane-path-empty`, `feature-plane-perp-face-unsupported` (de + en).
- [ ] **Step 4:** Lauf → PASS, `cargo nextest run -p planora-feature` → PASS.
- [ ] **Step 5: Commit** `TP 7 E1 Task 3: senkrechte Ebene, durch zwei Kanten, entlang Pfad`.

### Task 4: Dateiformat 38

**Files:**
- Modify: `crates/planora-project/src/format.rs` (`PlaneFeatureDto` Z. 1974)
- Modify: `crates/planora-project/src/convert.rs` (`FORMAT_VERSION` Z. 81, `format_with` Z. 145, `plane_to`/`plane_from` Z. 3583ff., Lesegrenze wie bei `has_axis_data` Z. 6448/6964)
- Test: `crates/planora-project/tests/` (bestehende Format-Testdatei der Ebenen erweitern; neue Datei → `python tools/bundle-tests.py`)

**Interfaces:**
- Consumes: Modell aus Task 2 und 3.
- Produces: `fn needs_format_38(s: &Snapshot) -> bool`; DTO-Varianten `Senkrecht`, `ZweiKanten`, `EntlangPfad`; die Felder `versatz` (f64) und `groesse` (`"erweitert"`) am Ebenen-DTO mit `#[serde(default, skip_serializing_if = …)]`; bei `Versatz` das Feld `bis: Option<PunktDto>`, ebenfalls nur geschrieben, wenn es gesetzt ist.

- [ ] **Step 1: Failing tests:**
  - `format36_planes_roundtrip_bytegleich`: Eine vorhandene Format-36-Probe mit Ebenen und Achsen wird gelesen und neu geschrieben, das Ergebnis ist bytegleich (Review Focus 2).
  - `plain_planes_stay_below_38`: Ein Dokument mit nur alten Ebenen ohne Versatz ergibt `required_format < 38`.
  - Je neuer Methode sowie bei `offset`, `size` und `to`: `…_needs_38_and_roundtrips` (gleiches Modell nach Rundlauf, Format 38).
  - `format38_data_in_older_file_is_rejected` wie bei den Achsen (Format 36).
- [ ] **Step 2:** `cargo nextest run -p planora-project` → FAIL.
- [ ] **Step 3: Umsetzen.** `FORMAT_VERSION = 38`. Die Regel in `format_with` steht vor `needs_format_36`. Im Kommentar zur Reihenfolge vermerken, dass 37 an TP 8 vergeben ist.
- [ ] **Step 4:** Lauf → PASS.
- [ ] **Step 5: Commit** `TP 7 E1 Task 4: Dateiformat 38`.

### Task 5: Gemeinsamer Dialog „Konstruktionsgeometrie“

**Files:**
- Create: `crates/planora-app/src/construct_dialog.rs`
- Modify: `crates/planora-app/src/plane_dialog.rs`, `axis_dialog.rs`: Das jeweilige `show` wird zu `pub fn body_ui(&mut self, ui: &mut egui::Ui, state: &mut AppState)`. Den Fensterrahmen, OK und Abbrechen übernimmt der Rahmen.
- Modify: `crates/planora-app/src/workspace.rs` (Felder `plane_dialog`/`axis_dialog` Z. 107–109 → `construct_dialog: Option<ConstructDialog>`; alle `PlaneDialog::finish`/`AxisDialog::finish`/`edit`-Stellen Z. 675–1262)
- Modify: `crates/planora-app/src/app.rs` (`open_plane` Z. 2927, `open_axis` Z. 2950 → `open_construct`)
- Modify: `crates/planora-app/src/detach/place.rs` (`DIALOG_KEYS`: `"construct"` dazu, `plane_*`/`axis_*` weg)
- Modify: `state.rs` nur dort, wo heute einer der beiden Dialoge abgefragt wird (`plane_pick` bleibt).
- Test: Tests der App (bestehende Dialogtests der Ebenen und Achsen auf den neuen Rahmen umstellen)

**Interfaces:**
- Produces:
  ```rust
  pub enum ConstructType { Plane, Axis }
  pub enum ConstructMethod { Plane(PlaneCommand), Axis(AxisCommand) }
  pub struct ConstructDialog { /* body: PlaneDialog | AxisDialog */ }
  impl ConstructDialog {
      pub fn new(method: ConstructMethod) -> ConstructDialog;
      pub fn edit(state: &AppState, id: FeatureId) -> Option<ConstructDialog>;
      pub fn set_method(&mut self, method: ConstructMethod); // nur innerhalb des Typs beim Bearbeiten
      pub fn method(&self) -> ConstructMethod;
      pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool;
      pub fn finish(state: &mut AppState);
  }
  ```
  Titel `tr!("construct-title")` („Konstruktionsgeometrie“), `.dock_key("construct")`. Beim Methodenwechsel werden die Auswahlfelder übernommen, deren `SlotKind` am gleichen Index gleich bleibt; die übrigen werden geleert. Die Zahl wird übernommen, wenn die neue Methode ein Feld mit derselben Einheit hat. Beim Bearbeiten ist die Typ-Liste gesperrt (gedämpft, Spec 5.1).

- [ ] **Step 1: Failing tests:**
  - `construct_dialog_opens_with_preselected_method`;
  - `method_switch_keeps_matching_slots`: Versatz → Tangential behält nichts; Mittelebene → Versatz behält das erste Feld.
  - `edit_type_locked`;
  - `ok_without_change_adds_no_undo_step` (Review Focus 1);
  - `edit_method_switch_is_one_undo_step` (Review Focus 4);
  - `cancel_leaves_nothing`;
  - `dialog_dock_keys` bleibt grün.
- [ ] **Step 2:** `cargo nextest run -p planora-app` → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Lauf → PASS, dazu `cargo clippy -p planora-app -- -D warnings`.
- [ ] **Step 5: Commit** `TP 7 E1 Task 5: gemeinsamer Dialog Konstruktionsgeometrie`.

### Task 6: Felder der neuen Methoden im Dialog, Versatz, Ausdehnung, Größe

**Files:**
- Modify: `crates/planora-app/src/plane_dialog.rs` (`PlaneCommand` Z. 34–146, `SlotKind` Z. 150, `SlotValue` Z. 209, `definition` Z. 634, `property_rows` Z. 365)
- Modify: `crates/planora-app/src/plane_grip.rs` (Griff für Versatz und Pfadabstand)
- Modify: `crates/planora-app/src/state.rs` `plane_rect_for` (Z. 4109): Bei `PlaneSize::Extended` füllt das Rechteck die Ansicht. Die Halbkante ist der Abstand der Kamera zum Ziel mal `tan(fov/2)` mal Seitenverhältnis, mindestens die Standard-Halbkante. Nur die Anzeige ändert sich.
- Test: Tests der App

**Interfaces:**
- Consumes: Modell aus Task 2/3, `ConstructDialog` aus Task 5.
- Produces: `PlaneCommand::{Perpendicular, TwoEdges, AlongPath}`; `SlotKind::{Line, Path, ReferencePoint}` (Line: gerade Kante, Skizzenlinie oder Achse; Path: Kante oder Skizzenlinie, mit Tangentenkette; ReferencePoint: Ecke oder Skizzenpunkt, optional); `SlotValue::{Path(PathRef)}`. Felder im Dialog in der Reihenfolge aus Spec 5.1. „Versatz“ erscheint nur bei den Methoden aus Spec 5.3, „Ausdehnung“ nach dem Ergebnis von Task 1.

- [ ] **Step 1: Failing tests:**
  - `two_edges_second_slot_rejects_skew_edge`;
  - `path_slot_takes_tangent_chain`, und mit `tangent_chain = false` nur eine Kante;
  - `offset_field_hidden_for_mid_and_perpendicular`;
  - `extended_size_changes_display_not_include` (Rechteck größer, `include_plane_half` unverändert);
  - `incomplete_fields_preview_no_panic` (jede Methode mit leeren Feldern).
- [ ] **Step 2:** Lauf → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Lauf → PASS.
- [ ] **Step 5: Commit** `TP 7 E1 Task 6: Felder der neuen Ebenenmethoden`.

### Task 7: Menü, Tasten, Symbole, Texte

**Files:**
- Modify: `crates/planora-app/src/keymap/defaults.rs` (nach Z. 151): `PlaneEdges` → `"konstruieren.ebene_zwei_kanten"`, `PlanePerpendicular` → `"konstruieren.senkrechte_ebene"`, `PlaneAlongPath` → `"konstruieren.ebene_entlang_pfad"`, je `Model, []`
- Modify: `crates/planora-app/src/app.rs` `construct_menu` (Z. 3186): Reihenfolge nach Spec 5.2
- Modify: `crates/planora-app/src/icons.rs` (Symbole der drei Methoden, vorhandener Stil)
- Modify: `crates/planora-i18n/languages/de.ftl`, `en.ftl`: Namen nach Task 1, `construct-title`, `construct-type`, `construct-method`, `construct-offset`, `construct-extent`, `construct-size`, `construct-size-standard`, `construct-size-extended`, Feldnamen und Hinweise
- Test: Keymap-Tests, `feature_speaks_english`, i18n-Vollständigkeit

- [ ] **Step 1: Failing test** `construct_menu_order_matches_fusion` (Liste der Aktionen im Menü gleich der Liste aus Spec 5.2, Ebenen und Achsen).
- [ ] **Step 2:** Lauf → FAIL.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo nextest run -p planora-app -p planora-i18n` → PASS.
- [ ] **Step 5: Commit** `TP 7 E1 Task 7: Menü, Tasten und Texte`.

### Task 8: Doku, Volltests, Handtest

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (Abschnitt „TP 7 Etappe 1“: Abweichungen aus Task 1, „Standard“-Größe, Typwechsel beim Bearbeiten, verlorene Dock-Lage)
- Modify: `CLAUDE.md` (Architekturzeile `planora-app`: `construct_dialog.rs`)
- Vault: Notiz `D:\Vault\Vault\Projekte\PlanoraCAD\JJJJ-MM-TT TP7 Etappe 1 Umsetzung.md`, Link in `PlanoraCAD.md`, Zeile 131–133 in `Gegenüberstellung Fusion.md` und Roadmap anpassen

- [ ] **Step 1:** Doku schreiben, commit `TP 7 E1 Task 8: Doku`.
- [ ] **Step 2:** `powershell -File tools\pruefung.ps1` im Hintergrund. Erwartet: letzte Zeile `GRUEN`.
- [ ] **Step 3:** Danach `powershell -File tools\pruefung.ps1 -Linux`. Erwartet: `GRUEN`. Danach die WSL aufräumen nach `CLAUDE.md` (`pgrep -af 'cargo|rustc|wsl-s6'`, `/root/target-s6` und `/root/PlanoraCAD/target` löschen, `df -h /`).
- [ ] **Step 4:** Dennis um ein Go für den Handtest fragen (1920×1080, `tools/gui-drive.ps1`, APPDATA/LOCALAPPDATA/USERPROFILE im Scratchpad). Geprüft wird je neue Methode einmal anlegen, bearbeiten mit Methodenwechsel, Versatz, Erweitert, Speichern und Laden.
- [ ] **Step 5:** Ergebnis in Vault-Notiz und `offene-punkte.md`, commit. Kein Merge ohne „bitte mergen“.
