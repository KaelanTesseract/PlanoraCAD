# TP 13 Etappe 1: Schale – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** zur Freigabe durch Dennis. Bis dahin entsteht kein Produktcode.

**Goal:** Der Befehl „Schale“ höhlt Körper aus wie in Autodesk Fusion, als bearbeitbarer Schritt in der Zeitleiste.

**Architecture:** Ein neues Kernel-Modul `face_ops` versetzt Trägerflächen, ordnet sie an und wählt die Zellen nach Abstand zur Haut aus; den Rest erledigen Vernähen und Boolescher Kern. Darauf sitzt `FeatureKind::Shell` mit eigener Datei, Dateiformat 46 und ein Fenster mit den Feldern aus Fusion.

**Tech Stack:** Rust-Workspace, egui/eframe mit wgpu, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-23-tp13-direkt-aendern-design.md`

**Ausführung:** in dieser Session selbst (Weg „Native“), mit unabhängiger Prüfung nach Task 3 und am Ende. Grund: Die Kernel-Tasks 1 bis 3 hängen eng zusammen; ein Wechsel des Bearbeiters je Task würde dort mehr kosten als bringen.

## Global Constraints

- Verhalten, Namen und Vorgaben wie Fusion; Abweichungen stehen mit Grund in Spec und `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Kommentare deutsch.
- Alte Dateien bleiben bytegleich. Format 46 nur, wenn eine Schale im Dokument steht; belegt `master` die 46 schon, die nächste freie.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- Funktionen in `planora-kernel/src/boolean/` werden nur sichtbar gemacht oder herausgezogen, nicht umgeschrieben.
- Gemeinsame Dateien (`model.rs`, `compute.rs`, `recompute.rs`, `app.rs`, Menüs, `.ftl`) klein und gezielt ändern; TP 9 und TP 11 arbeiten parallel daran.
- Neue Testdateien mit `python tools/bundle-tests.py` eintragen. Einzeln laufen lassen: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`. Je Crate `cargo fmt -p <crate> -- --check` und `cargo clippy -p <crate> --all-targets -- -D warnings`.
- Vor jedem Volltest prüfen, ob eine andere Session testet.
- Jeder Task endet mit Commit (`git -c user.email=…`, Trailer) und Vault-Notiz.

## Review Focus

1. Formel ändert die Dicke von „geht“ auf „zu dick“ und zurück: Der Schritt meldet den Fehler, danach ist der Körper wieder da (Task 5).
2. Eine frühere Skizze ändert sich so, dass die geöffnete Fläche verschwindet: klare Meldung am Schritt, kein anderer Körper wird geöffnet (Task 5).
3. Der Körper liegt schräg und weit vom Ursprung: gleiches Volumen wie gerade am Ursprung (Task 3).
4. Beim Bearbeiten steht die Zeitleiste vor der Schale: Es sind die ursprünglichen Flächen wählbar, und schon gewählte bleiben markiert (Task 7).
5. Skizze oder Rundung auf einer Innenwand, danach andere Dicke: Der Bezug bleibt an derselben Wand (Task 5).

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-kernel/src/face_ops/mod.rs` | öffentliche Schnittstelle, Fehlertexte |
| `planora-kernel/src/face_ops/carrier.rs` | versetzte Träger, Kanten- und Eckenträger, Streifen |
| `planora-kernel/src/face_ops/skin.rs` | Abstandsregel aus Spec §5.1 |
| `planora-kernel/src/face_ops/arrange.rs` | Anordnung und Auswahl der Zellen |
| `planora-kernel/src/face_ops/shell.rs` | Hohlraum, Außenkörper, Differenz, Prüfung |
| `planora-feature/src/shell.rs` | Daten, Berechnung, Aufteilung auf Körper |
| `planora-app/src/shell_dialog.rs` | Fenster |
| `planora-app/src/shell_grip.rs` | Pfeilgriffe |

---

### Task 1: Träger und Abstandsregel

**Files:** Create `face_ops/{mod,carrier,skin}.rs`; Modify `planora-kernel/src/lib.rs`; Test `planora-kernel/tests/face_ops_skin.rs`

**Interfaces – Produces:**
```rust
pub fn offset_surface(s: &Surface, same_sense: bool, d: f64) -> Option<Surface>; // d > 0 nach außen; None: Radius ≤ 0 oder NURBS
pub enum Side { Inside, Outside }
pub enum Corner { Sharp, Round }
pub struct SkinRule<'a> { /* Körper, Versatz je Fläche, Seite, Ecke */ }
impl<'a> SkinRule<'a> {
    pub fn new(solid: &'a Solid, removed: &[Id<Face>], t: f64, side: Side, corner: Corner, tol: &Tolerance) -> Self;
    /// Punkt gehört zum Hohlraum (Inside) bzw. zum Mantel (Outside).
    pub fn contains(&self, p: DVec3) -> bool;
}
pub fn tangent_faces(solid: &Solid, seed: Id<Face>, tol: &Tolerance) -> Vec<Id<Face>>; // samt seed
```

- [ ] **Step 1: Failing tests** in `face_ops_skin.rs`:
  - `offset_keeps_kind`: Zylinder r5, Körper innen, d=−2 → r3; Bohrung r4, d=−2 (in den Körper hinein) → r6; r1, d=−2 → `None`; Kegel behält den Halbwinkel; Torus 20/6, d=−2 → 20/4.
  - `box_rule`: Quader 40×30×20, t=2, oben entfernt: `(2.1,15,19.9)` drin, `(1.9,15,10)` nicht, `(20,15,1.9)` nicht.
  - `pin_rule`: Zapfen r1,5 h10 auf (20,15,20), unten entfernt, scharf: `(20,15,17.9)` drin, `(20,15,18.1)` nicht, `(20,15,25)` nicht.
  - `reflex_corner`: L-Form (Ecke x>20, y>15 weg): `(18.3,13.3,10)` scharf nicht drin, rund drin; `(18.9,13.9,10)` in beiden nicht.
  - `smooth_edge_to_removed`: senkrechte Kanten r5, Fläche x=40 entfernt: `(39.9,5.1,10)` drin, `(39.9,4.9,10)` nicht.
  - `outside_box`: Seite `Outside`, t=2, oben entfernt: `(-1,-1,19)` scharf drin, `(-1.9,-1.9,10)` rund nicht, `(-1,15,20.5)` nicht.
  - `tangent_faces`: r5-Quader ab einer Seite → 8 Flächen; scharfer Quader → 1.
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^face_ops_skin::/)'` → FAIL (Modul fehlt).
- [ ] **Step 3: Umsetzen** nach Spec §5.1. Fußpunkt auf der Fläche über `Surface::project` und `uv::point_in_face`, auf Kanten über `Seg::closest`. Hüllquader als Vorfilter.
- [ ] **Step 4:** Tests → PASS. **Step 5:** Commit `TP 13: Träger und Abstandsregel der Schale`.

### Task 2: Anordnung und Auswahl der Zellen

**Files:** Create `face_ops/arrange.rs`; Modify `boolean/{mod,split,roots,sew}.rs` (nur Sichtbarkeit); Test `planora-kernel/tests/face_ops_arrange.rs`

**Interfaces:**
- Consumes: `SkinRule::contains`, `offset_surface`.
- Produces:
```rust
pub struct Carrier { pub surface: Surface, pub patch: FaceGeom, pub tag: Option<FaceTag>, pub extra: Vec<Seg> } // extra: mitgewanderte glatte Kanten
/// Vernähter Körper aus allen Zellen, vor und hinter denen `inside` verschieden ausfällt. None: keine Zelle.
pub fn arrange(carriers: &[Carrier], inside: &dyn Fn(DVec3) -> bool, tol: &Tolerance) -> Result<Option<Solid>, FaceOpError>;
pub enum FaceOpError { Freeform(Id<Face>), RoundEdge, TooThick, Cavity, Unsupported(String), Boolean(BooleanError), Cancelled }
```

- [ ] **Step 1: Failing tests:**
  - `six_planes_make_a_box`: sechs Ebenen mit zu großen Stücken, `inside` = Quader 36×26×18 → V 16848, F 6.
  - `plane_and_cylinder`: dazu Zylinder r6 bei (7,15), `inside` = Quader ohne Zylinder → V = 16848 − 18·A mit A = Kreisfläche r6 rechts von x=2, F 7.
  - `duplicate_curves`: zwei gleiche Träger doppelt übergeben → dasselbe Ergebnis wie einmal.
  - `nothing_inside`: `inside` immer falsch → `Ok(None)`.
- [ ] **Step 2:** Lauf → FAIL.
- [ ] **Step 3: Umsetzen.** Je Träger: Kurven aus `intersect_surfaces` auf das Stück begrenzen, `extra` dazu, alle gegenseitig mit `seg_intersections` teilen, gleiche Stücke einmal behalten, `split_face`, je Zelle Innenpunkt ± Prüfabstand (100 × `tol.linear`) durch `inside`. Bleibt die Zelle, `Piece` mit Richtung zur `inside`-Seite hin nach innen. Zum Schluss `sew` und `merge_same_faces`.
- [ ] **Step 4:** Tests → PASS; dazu alle Kernel-Tests: `cargo nextest run -p planora-kernel` → PASS. **Step 5:** Commit.

### Task 3: Schale im Kernel (Meilenstein nach Spec §5.5)

**Files:** Create `face_ops/shell.rs`; Modify `planora-kernel/src/{kernel,lib}.rs`, `blend/topo.rs` (`role_label`), `de.ftl`, `en.ftl`; Test `planora-kernel/tests/{shell_fusion,shell_guard,shell_timing}.rs`

**Interfaces – Produces:**
```rust
pub enum ShellWall { Inside(f64), Outside(f64), Both { inside: f64, outside: f64 } }
pub struct ShellRequest { pub removed: Vec<Id<Face>>, pub tangent_chain: bool, pub corner: Corner, pub wall: ShellWall }
fn shell(&self, solid: &Solid, request: &ShellRequest, cancel: Option<&AtomicBool>) -> Result<Vec<Solid>, FaceOpError>; // am Trait Kernel; Stücke nach Spec §6.3 geordnet
```

- [ ] **Step 1: Failing tests** `shell_fusion.rs`: Helfer `check(solid, request, &[(volumen, flaechen)])`, Volumen 1e-6 relativ. Zuerst die Meilenstein-Fälle S1, S5, S5b, S5c, S6b, S8b, S8c, S8d, S10, S16, S21 mit den Werten aus Spec §9; S9b → `Err(TooThick)`; Vierkantzapfen 3×3×10 oben mittig, unten offen, Wand 2 → V 7242 (24000 + 90 − 16848); geschlossener Quader mit 16 → `Err(TooThick)`.
- [ ] **Step 2:** Lauf → FAIL. **Step 3: Umsetzen** nach Spec §5.2 und §5.4. Alle Flächen gewählt = keine gewählt.
- [ ] **Step 4:** Meilenstein-Fälle → PASS. **Klappt einer nicht: anhalten und berichten, kein anderer Weg ohne Freigabe.**
- [ ] **Step 5: Übrige Fälle** S2–S4, S5d, S6, S6c, S6d, S7–S7e, S8, S8e, S9, S9c, S10b, S10c, S14–S15c, S17, S19, S20 als Tests, dann grün. S18 → `Err(Cavity)`.
- [ ] **Step 6:** `shell_guard.rs`: NURBS-Körper → `Err(Freeform)`; „rund“ an Ellipsenkante → `Err(RoundEdge)`; S1, S5b, S8b um (1,2,3) gedreht und um (5000,−3000,800) verschoben → Volumen gleich auf 1e-6; abgebrochen → `Err(Cancelled)`; Kennungen: S1 hat genau 5 Rollen mit `innen/`, alle verschieden, die alten Flächen unverändert.
- [ ] **Step 7:** `shell_timing.rs` (`#[ignore]`, Release): Gehäuse mit rund 60 Flächen < 500 ms. Messwert notieren.
- [ ] **Step 8:** Alle Kernel-Tests und vorhandenen Messtests → PASS. Commit. Unabhängige Prüfung durch frischen Subagenten; Befunde einarbeiten.

### Task 4: Schritt im Dokument und Dateiformat 46

**Files:** Create `planora-feature/src/shell.rs`; Modify `planora-feature/src/{model,compute,face_refs,formulas,parts,plugin_bodies,recompute,timeline,lib}.rs`, `planora-project/src/{convert,format}.rs`; Test `planora-feature/tests/shell_feature.rs`, `planora-project/tests/format46.rs`

**Interfaces – Produces:**
```rust
pub enum ShellKind { Sharp, Rounded }
pub enum ShellDirection { Inside, Outside, Both }
pub struct ShellTarget { pub body: BodyRef, pub faces: Vec<FaceRef> } // leer: hohl ohne Öffnung
pub struct ShellSpec { pub targets: Vec<ShellTarget>, pub tangent_chain: bool, pub kind: ShellKind, pub direction: ShellDirection, pub inside: f64, pub outside: f64 }
FeatureKind::Shell(ShellSpec)
FieldKey::InnereDicke, FieldKey::AeussereDicke
pub(crate) fn compute_shell(doc: &Document, visible: &[…], id: FeatureId, spec: &ShellSpec, kernel: &AnalyticKernel) -> Result<Computed, FeatureError>;
pub fn needs_format_46(s: &Snapshot) -> bool;
```

- [ ] **Step 1: Failing tests** `shell_feature.rs`: `one_body` (V 7152); `two_bodies_mixed` (S11b: 3904 und 3392, Reihenfolge der Ziele); `splits_into_two` (S6: zwei Körper je 2357,0796); `consumes_like_fillet` (`consumed_bodies` liefert alle Ziele); `body_name_survives`; `rejects_zero_negative_empty` (0, −1, NaN, keine Ziele, derselbe Körper zweimal → Fehlertext); `unused_thickness_may_be_zero` (Richtung Innen, außen 0).
- [ ] **Step 2:** Lauf → FAIL. **Step 3: Umsetzen**; `shell.rs` rechnet, die übrigen Dateien bekommen nur ihren Arm.
- [ ] **Step 4: Format-Tests** `format46.rs`: Hin und zurück mit allen Feldern; Dokument ohne Schale schreibt dieselbe Nummer und dieselben Bytes wie vorher (vorhandene Fixtures); Format 46 mit Dicke 0 in gültiger Richtung oder unbekanntem Wandungstyp → verständlicher Ladefehler, kein Absturz.
- [ ] **Step 5:** Umsetzen, Tests beider Crates → PASS. Commit.

### Task 5: Bezüge, Formeln, Folgeschritte

**Files:** Modify `planora-feature/src/{shell,face_refs,formulas}.rs` nach Bedarf; Test `planora-feature/tests/shell_followups.rs`

- [ ] **Step 1: Failing tests:**
  - `formula_too_thick_and_back`: Parameter `wand` 2 → 16 → 2: Körper, Fehler mit Text `feature-shell-too-thick`, wieder V 7152.
  - `lost_face_is_an_error`: geöffnete Fläche verschwindet durch geänderte Skizze → Fehler am Schritt, andere Körper unverändert.
  - `sketch_on_inner_wall_stays`: Skizze auf Innenwand x=2, Dicke 2 → 3: Skizzenebene liegt bei x=3.
  - `fillet_on_open_shell`: äußere senkrechte Kante der S1-Schale mit r1 verrunden → gelingt, V kleiner als 7152.
  - `second_shell` (S19: V 6136); `cut_through_wall`: Bohrung durch eine Wand → gelingt.
  - `undo_redo`: ein Schritt zurück, gleicher Stand vor und zurück.
- [ ] **Step 2:** FAIL → **Step 3:** umsetzen → **Step 4:** PASS. Commit.

### Task 6: Fenster, Befehl und Menüs

**Files:** Create `planora-app/src/shell_dialog.rs`; Modify `workspace.rs`, `commands.rs`, `command_catalog.rs`, `command_box.rs` (Suchwörter), `app.rs` (`edit_menu`, Werkzeugleiste, Klickweg), `marking_menu/list.rs`, `keymap/defaults.rs`, `icons.rs`, `detach/place.rs` (`DIALOG_KEYS` += `"shell"`), `state.rs`, `undo_labels.rs`, `properties.rs`, `browser.rs`, `.ftl`; Test `planora-app/tests/shell_dialog.rs`

**Interfaces – Produces:** `Action::Shell` (Schlüssel `"modell.schale"`, keine Vorgabetaste), `Workspace`-Tab-Feld `shell_dialog: Option<ShellDialog>`, `AppState::add_shell(&mut self, spec: ShellSpec) -> Result<FeatureId, String>`.

Texte (de / en): Schale / Shell; Flächen/Körper / Faces/Body; Tangentenkette / Tangent Chain; Wandungstyp / Shell Type; Scharfkantige Schale / Sharp Offset; Abgerundete Schale / Rounded Offset; Innere Dicke / Inside Thickness; Äußere Dicke / Outside Thickness; Richtung / Direction; Innen, Außen, Beide / Inside, Outside, Both. Suchwörter: Wandstärke, Aushöhlen / wall, hollow. Fehlertext aus Spec §6.2.

- [ ] **Step 1: Failing tests:** `fields_in_order_with_defaults` (Reihenfolge und Vorgaben aus Spec §6.1); `direction_shows_thickness` (je Richtung die richtigen Felder); `ok_blocked_at_zero`; `face_replaces_its_body` und umgekehrt; `click_again_removes`; `preselection_is_taken`; `chain_marks_all_but_stores_one`; `escape_leaves_nothing`; `one_undo_step`; `found_by_wandstaerke`; `reason_without_body` (grau mit Grund).
- [ ] **Step 2:** FAIL → **Step 3:** umsetzen nach dem Muster `blend_dialog.rs` → **Step 4:** PASS, dazu `dialog_dock_keys`, Befehlskatalog- und Sprachtests. Commit.

### Task 7: Vorschau, Griffe, Bearbeiten

**Files:** Create `planora-app/src/shell_grip.rs`; Modify `extrude_preview.rs` (`PreviewSpec::Shell`), `shell_dialog.rs`, `feature_dialog.rs`; Test `planora-app/tests/shell_edit.rs`

- [ ] **Step 1: Failing tests:** `preview_matches_result`; `new_value_cancels_running_preview`; `no_preview_at_zero`; `error_shows_in_window` (Dicke 16); `grip_drag_sets_thickness` (3 mm ziehen → 3,00 mm); `grip_direction` (innen zeigt in den Körper, außen heraus, bei Beide zwei Griffe); `edit_restores_all_fields`; `edit_shows_original_faces` (gewählte Flächen markiert, obwohl die Schale sie entfernt hat); `edit_cancel_keeps_model`.
- [ ] **Step 2:** FAIL → **Step 3:** umsetzen mit `pull_arrow.rs` und dem Hintergrundweg der Extrusion → **Step 4:** PASS. Commit.

### Task 8: Zusammenspiel mit Ausgabe und Ansicht

**Files:** Test `planora-app/tests/shell_outputs.rs` (Produktcode nur bei Befund)

- [ ] **Step 1: Tests:** STL und 3MF der S1- und S4-Schale: Netz geschlossen, Volumen auf 0,1 %; STEP hin und zurück: V 9024 mit Hohlraum; Schnittansicht bei z=10 zeigt einen Ring (Fläche 40·30 − 36·26 = 264); Masse mit Dichte; Zeichnung mit verdeckten Innenkanten.
- [ ] **Step 2:** Befunde beheben, Commit.

### Task 9: Dokumentation, Gesamtprüfung, Handtest

- [ ] **Step 1:** `docs/funktionen.md`, `CHANGELOG.md`, `docs/superpowers/offene-punkte.md` (Freiform, „rund“ an anderen Kanten, offene **[Abgleich]**-Punkte), PlanoraCAD-`CLAUDE.md` (Zeile zu `face_ops` und `shell.rs`), Vault: `Gegenüberstellung Fusion.md`, Roadmap, Notiz. Wiki-Auftrag an die Session „PlanoraCAD Wiki“.
- [ ] **Step 2:** `master` in den Zweig holen, Formatnummer prüfen, unabhängige Prüfung des ganzen Zweigs, Befunde beheben.
- [ ] **Step 3:** `powershell -File tools\pruefung.ps1`, danach mit `-Linux` → beide GRUEN. WSL aufräumen.
- [ ] **Step 4:** Dennis um das Go für den Handtest bitten. Testliste: Quader öffnen, Kette an/aus, alle drei Richtungen, beide Typen, ganzer Körper, zu dick, Griffe, Bearbeiten, Rückgängig, Speichern und Öffnen, STL.
- [ ] **Step 5:** Befunde beheben, Test-Builds und Fotos löschen, fertig melden und auf „bitte mergen“ warten.
