# TP 13 Etappe 2: Drücken/Ziehen und Flächen – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** am 2026-12-24 von Dennis freigegeben, mit den vier Abweichungen unten.

**Goal:** Q öffnet „Drücken/Ziehen“; Flächen lassen sich versetzen, ersetzen und verschieben wie in Autodesk Fusion, jeweils als bearbeitbarer Schritt in der Zeitleiste.

**Architecture:** Das Kernel-Modul `face_ops` bekommt eine gemeinsame Funktion `edit_faces`: Sie gibt den gewählten Flächen neue Träger, zieht die Ränder nach und behält, was die neue Hülle mit positiver Umlaufzahl umschließt. Rundungen und gleichschenklige Fasen an bewegten Flächen werden vorher entfernt und danach mit dem vorhandenen Verrunden-Kern gleich groß neu gesetzt. Darauf sitzen die Schritte `OffsetFaces`, `ReplaceFaces`, `MoveFaces` und die Fenster; Drücken/Ziehen ist nur ein Verteiler.

**Tech Stack:** Rust-Workspace, egui/eframe mit wgpu, cargo-nextest.

**Spec:** `docs/superpowers/specs/2026-12-23-tp13-direkt-aendern-design.md` (§7 Etappe 2, §7.1 Kernel-Regel, §9 Messwerte)

**Ausführung:** in dieser Session selbst (Weg „Native“), mit unabhängiger Prüfung nach Task 4 und am Ende. Grund: Die Kernel-Tasks 1 bis 4 bauen eng aufeinander auf.

## Global Constraints

- Verhalten, Namen und Vorgaben wie Fusion; Abweichungen stehen mit Grund in Spec und `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Kommentare deutsch.
- Alte Dateien bleiben bytegleich. Dateiformat: die nächste freie Nummer (heute 45), nur geschrieben, wenn einer der neuen Schritte im Dokument steht. Mergen TP 9 oder TP 11 vorher, rückt sie weiter.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- `boolean/` und `blend/` werden nur sichtbar gemacht oder herausgezogen, nicht umgeschrieben.
- Vorhandene Tests der Schale bleiben unverändert grün.
- Freiformflächen (NURBS) am bewegten Bereich: Meldung wie bei der Schale, kein halber Körper.
- Gemeinsame Dateien (`model.rs`, `compute.rs`, `app.rs`, `commands.rs`, Menüs, `.ftl`) klein und gezielt ändern; TP 9 und TP 11 arbeiten parallel daran.
- Neue Testdateien mit `python tools/bundle-tests.py` eintragen. Einzeln: `cargo nextest run -p <crate> -E 'test(/^datei::/)'`. Je Crate `cargo fmt -p <crate> -- --check` und `cargo clippy -p <crate> --all-targets -- -D warnings`.
- Vor jedem Volltest prüfen, ob eine andere Session testet.
- Jeder Task endet mit Commit (`git -c user.email=…`, Trailer) und Vault-Notiz.

## Review Focus

1. Eine Formel ändert den Abstand von „geht“ auf „Körper löst sich auf“ und zurück: Fehler am Schritt, danach ist der Körper wieder da (Task 5).
2. Skizze oder Rundung sitzt auf einer versetzten Fläche, danach anderer Abstand: Der Bezug bleibt an derselben Fläche (Task 5).
3. Der Körper liegt schräg und weit vom Ursprung: gleiches Volumen wie gerade am Ursprung (Task 2).
4. Q mit gemischter Auswahl (Fläche und Kante) oder ohne Auswahl: kein falsches Fenster, nichts geht verloren (Task 7).
5. Der Griff wird schnell über den Punkt gezogen, an dem eine Tasche verschwindet und zum Zapfen wird: Die Vorschau zeigt nie einen alten Stand als Ergebnis (Task 6).

## Was bewusst anders ist als in Fusion

Dennis gibt diese Punkte mit dem Plan frei. Sie kommen in `offene-punkte.md`.

| Fall | Fusion | Wir | Grund |
|---|---|---|---|
| Zwei Rundungen passen nicht mehr nebeneinander (N1 −32, N19 +8) | baut eine Form, deren Regel sich aus den Messwerten nicht ableiten lässt | Fehler „Die Rundung passt nicht mehr“ | lieber eine klare Meldung als eine geratene Form |
| Zapfendeckel ganz durch den Körper geschoben (N4 −35) | der Zapfen verschwindet | Durchgangsloch | folgt aus derselben Regel wie N4 −13, das Fusion genauso rechnet |
| Ebene berührt eine Bohrung genau längs einer Linie (N18 −6) | baut den Körper | Fehler „berühren sich nur längs einer Linie“ | Keile mit Winkel null kennt die Gültigkeitsprüfung des Kernels seit TP 5a nicht; 0,01 mm daneben geht es (bei der Umsetzung gefunden) |
| Kegeldeckel genau bis zur Spitze (N16 +10) | Fehler | Kegel mit Spitze | Fusion baut dieselbe Form bei +12 selbst |

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-kernel/src/face_ops/edit.rs` | `edit_faces`, Ablauf, Prüfung des Ergebnisses |
| `planora-kernel/src/face_ops/hull.rs` | nachgezogene Ränder, Umlaufzahl |
| `planora-kernel/src/face_ops/detail.rs` | Rundungen und Fasen erkennen, entfernen, neu setzen |
| `planora-feature/src/face_edit.rs` | Daten und Berechnung der drei Schritte |
| `planora-app/src/offset_face_dialog.rs` | Fenster „Fläche versetzen“ |
| `planora-app/src/replace_face_dialog.rs` | Fenster „Fläche ersetzen“ |
| `planora-app/src/press_pull.rs` | Verteiler für Drücken/Ziehen |

---

### Task 1: Hülle mit neuen Trägern (scharfe Körper)

**Files:** Create `face_ops/{edit,hull}.rs`; Modify `face_ops/mod.rs`, `face_ops/error.rs`; Test `planora-kernel/tests/face_edit_sharp.rs`

**Interfaces – Consumes:** `offset_surface`, `Carrier`, `arrange_in`, `uv::winding`, `split_lumps`.

**Produces:**
```rust
pub enum FaceChange { Offset(f64), Replace(Surface), Move(DMat4) } // Offset: mm, + = aus dem Körper heraus
pub struct FaceEdit { pub faces: Vec<Id<Face>>, pub change: FaceChange }
pub fn edit_faces(solid: &Solid, edit: &FaceEdit, tol: &Tolerance, cancel: Option<&AtomicBool>) -> Result<Vec<Solid>, FaceOpError>;
// neu in FaceOpError: Vanished, SmoothNeighbour, TargetTooSmall, RoundTooBig
pub(crate) struct Hull { /* je Fläche: Träger, Richtung, nachgezogene Ringe */ }
impl Hull { pub(crate) fn winding(&self, p: DVec3) -> i32 }
```

**Regel** (Spec §7.1): Jede Kante wird zur Schnittkurve der neuen Träger ihrer beiden Flächen, jede Ecke zum Schnittpunkt nahe der alten. Ringe dürfen sich dabei umstülpen. `winding(p)` zählt längs eines Strahls die Durchgänge, je Fläche mal Umlaufzahl ihrer Ringe um den Treffer. Material ist, wo `winding > 0`. Ein Zylinder oder eine Kugel mit Radius ≤ 0 fällt mit ihren Ringen weg; ein Kegel endet an seiner Spitze, was dahinter läge, fällt weg.
Die Regel gilt auch, wenn sich zwei Richtungen zugleich umstülpen: Fusion rechnet genauso (U1–U5).
An Ecken mit vier Flächen (Pyramide) entsteht eine kurze neue Kante zwischen den zwei Flächen, die sich dann noch treffen; bei mehr als vier Flächen `Unsupported`, außer alle neuen Träger gehen weiter durch einen Punkt.

- [ ] **Step 1: Failing test** `prisms`: Volumen auf 1e-6 relativ und Flächenzahl für O1 (+5 → 30000, −5 → 18000, −20 → `Vanished`), O6 (+3 → 23800, +5 → 24000, +8 → 24300, −15 und −17 → 22000), O8 (→ 35904), N5 (+3 → 23650/11, +10 und +12 → 24000/6, −15 und −18 → 22750/10), N17 (Stufe +5 → 21000/8, +10 → 24000/6, +13 → 25800/8, −10 und −12 → 12000/6; oben −13 → 10200/8).
- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^face_edit_sharp::/)'` → FAIL.
- [ ] **Step 3: Failing test** `round_faces`: O3 (r3, r5, weg, weg), N4 (Mantel +2 → 25130,9734, −2 → 24125,6637, −4 und −6 → 24000/6; Deckel −5 → 24251,3274, −10 → 24000/6, −13 → 23849,2036/8), N16 (+5 → 2061,6702, +12 → 2094,3951/2, −5 → 1210,8222; Mantel +2 → 3043,3976, −3 → 605,4416, −5 → 179,6074/2), N18 (−6 → Meldung, −8 → 18391,2295/8, −14 → 15600/6), N20 → `Vanished`, N21 (+3 → 22853,3187/9, +4 → 22994,6904/7, +5 → 23104,6461/9, Boden +7 → 23296,2832/9, −15 → 19978,7614/7).
- [ ] **Step 4: Failing test** `split_corner`: N3 (eine Seite +1 → 1474,7547, −1 → 1192,1477, alle +1 → 1982,7900, je 5 Flächen).
- [ ] **Step 5: Failing test** `turned_twice`: U1 (vier Zapfenwände −4 → 24040/11, −5 → 24000/6, −6 → 24040/11), U1b und U1c (→ 24000/6), U2 (→ 23980/11), U2b (vier Wände und Boden +8 → 24108/11), U2c (→ 23608/11), U3 (+3 → 1332/6, +4 → 1333,3333/5, +6 → 1344/10), U4 (−9 → 528/6, −11 und −16 → `Vanished`), U5 (−14 → 480/6, −16 → `Vanished`), U6 (→ `Vanished`).
- [ ] **Step 6:** `hull.rs` und `edit.rs` für `Offset` umsetzen → alle PASS, Tests der Schale grün.
- [ ] **Step 7:** Commit.

**Haltepunkt:** Trägt die Regel einen dieser Fälle nicht, wird nicht still auf einen anderen Weg gewechselt, sondern Dennis gefragt.

### Task 2: Rundungen, Fasen und glatte Übergänge

**Files:** Create `face_ops/detail.rs`; Modify `edit.rs`; Test `planora-kernel/tests/face_edit_detail.rs`

**Interfaces – Produces:**
```rust
pub(crate) enum Detail { Round { radius: f64 }, Chamfer { leg: f64 } }
pub(crate) fn details_at(solid: &Solid, moved: &[Id<Face>], tol: &Tolerance) -> Vec<(Vec<Id<Face>>, Detail)>;
```

**Regel:**
- *Erkannt wird an der Form, nicht am Verlauf* (Y1–Y4). Rundung: Zylinder-, Torus- oder Kugelstück, glatt zwischen zwei Flächen, deren Verlängerungen sich schneiden. Fase: ebener Streifen mit gleichen Winkeln und Schenkeln zu zwei Flächen, die sich schneiden. Ungleiche Fasen (2×4) bleiben liegen und werden verlängert (Y3, Y5).
- Eine Rundung neben einer bewegten Fläche behält ihren Radius, eine Fase ihre Schenkel.
- Ist die Rundung selbst gewählt, wandern ihre glatten Nachbarn mit, und der Radius ändert sich um den Abstand; bei ≤ 0 bleibt die Kante scharf (N2b).
- Glatte Nachbarn, die keine Rundung sind (Langloch), wandern beim Versetzen mit, und zwar die ganze Kette (L1–L5). Beim Ersetzen und Verschieben: `SmoothNeighbour`.
- Eine gewählte Fase wird wie eine gewöhnliche Fläche versetzt (N6 selbst). Eine gewählte Kugelecke ändert nichts (N8).

- [ ] **Step 1: Failing tests** `rounds`: O4 (+3 → 25370,7963, −3 → 21770,7963, −7 → 19370,7963), O5, N1 (−24 → 9170,7963, −29 → 6170,7963, −30 → 5570,7963/6, −32 → `RoundTooBig`), N2 (+2 → 26347,7874, −2 → 20919,4689, −5 → 17178,0972/9, −6 → 15998,0972/9), N2b (+2 → 26669,6902, −5 → 17500/6, −6 → 16320/6), N7 (+5 → 29942,0575, −4 → 19142,0575, Seite +5 → 26942,0575), N8 (+5 → 29302,2210/26, −5 → 17379,4777/26, Ecke +1 unverändert), N9 (+1 → 23430,1670, −1 → 22422,1606, oben +5 → 28737,6682, Randrundung +0,5 → 23799,4325), N19 (+3 → 23667,1681/15, −3 → 23367,1681/15, +8 → `RoundTooBig`), F2 (→ 8910,2935/4).
- [ ] **Step 2: Failing tests** `chamfers_and_slots`: N6 (+5 → 29940, −3 → 20340, selbst +1 → 23994,8528), Y2 (+5 → 27840, −3 → 18240), Y3 (→ 29392,5), Y7 (+5 → 26940, −5 → 20940), F1 (+2 → 1322,6667, −2 → 1045,3333), L1/L2/L3 (+1 → 21994,5133/10, −1 → 20029,2037/10), L4/L5 (+1 → 3970,7963, −1 → 2005,4867).
- [ ] **Step 3: Failing test** `far_and_tilted`: O4 +3, N9 +1 und N3 +1, gedreht um (31°, 17°, 53°) und verschoben um (900, −700, 400): gleiches Volumen auf 1e-6.
- [ ] **Step 4:** FAIL → Details entfernen (Nachbarn verlängern, dieselbe Randregel wie Task 1), bewegen, mit `blend` neu setzen; Flächen behalten ihre Kennung → PASS.
- [ ] **Step 5:** Commit.

### Task 3: Fläche ersetzen (Kernel)

**Files:** Modify `edit.rs`; Test `planora-kernel/tests/face_edit_replace.rs`

**Regel:** Alle gewählten Flächen bekommen den Zielträger. `edit_faces` prüft die Überdeckung nicht selbst, sondern bekommt sie als Fläche:
```rust
pub enum ReplaceTarget<'a> { Plane(Plane), Face(&'a Solid, Id<Face>) }
pub fn replace_faces(solid: &Solid, faces: &[Id<Face>], target: ReplaceTarget<'_>, tol: &Tolerance, cancel: Option<&AtomicBool>) -> Result<Vec<Solid>, FaceOpError>;
```
Liegt ein Punkt der neuen Fläche außerhalb der Zielfläche: `TargetTooSmall`. Schneiden die Nachbarn das Ziel nicht (X3, X4): `SmoothNeighbour` mit dem Text „Ziel schneidet die Nachbarflächen nicht“.

- [ ] **Step 1: Failing tests:** E1 (28 → 33600, 12 → 14400), E2 (→ 33917,25/6; zu klein → `TargetTooSmall`), X2, X3, X4 → Fehler, X5 (→ 15000/8), X10 (→ 29942,0575), Z1 (schräg → 33600, höchster Punkt 32; schneidend → 19200), Z2 (→ 32999,1149/10), Z3 (→ 31150/7), Z4 (→ 30000/6), Z5 (→ 24301,5929/8).
- [ ] **Step 2:** FAIL → **Step 3:** umsetzen → **Step 4:** PASS. Commit.

### Task 4: Flächen verschieben (Kernel)

**Files:** Modify `edit.rs`; Test `planora-kernel/tests/face_edit_move.rs`

**Regel:** Der Träger wird mit der `DMat4` bewegt (nur Drehung und Verschiebung, sonst `Unsupported`). Verschwindet eine gewählte Fläche dabei ganz, obwohl ihr Radius bleibt: `Vanished` (M4b).

- [ ] **Step 1: Failing tests:** M1 (z+5 → 30000; x+5 → unverändert; 10° um Y durch (20,15,20) → 24000, höchster Punkt 23,527), M2 und M3 (Volumen wie vorher, Lage versetzt), M3b (→ 23000), M4 (→ 23191,2295/8), M4b (→ `Vanished`), O4-Quader Seite x+3 per `Move` = `Offset(3)`.
- [ ] **Step 2:** FAIL → **Step 3:** umsetzen → **Step 4:** PASS. Commit.
- [ ] **Step 5:** unabhängige Prüfung von Task 1 bis 4 durch einen frischen Prüfer; Befunde beheben.

### Task 5: Schritte im Dokument, Datei

**Files:** Create `planora-feature/src/face_edit.rs`; Modify `model.rs`, `compute.rs`, `formulas.rs`, `planora-project/src/{convert,format}.rs`; Test `planora-feature/tests/face_edit.rs`, `planora-project/tests/format45.rs`

**Interfaces – Produces:**
```rust
pub struct FacePick { pub body: BodyRef, pub faces: Vec<FaceRef> }
pub struct OffsetFacesSpec { pub picks: Vec<FacePick>, pub distance: f64 }               // Formelfeld „Abstand“
pub enum ReplaceWith { Plane(PlaneBase), Face { body: BodyRef, face: FaceRef } }
pub struct ReplaceFacesSpec { pub picks: Vec<FacePick>, pub tangent_chain: bool, pub target: ReplaceWith }
// FeatureKind::OffsetFaces(OffsetFacesSpec), FeatureKind::ReplaceFaces(ReplaceFacesSpec)
```
`PlaneBase` ist der vorhandene Ebenenbezug aus `planes.rs`. Verlorene Fläche = Fehler am Schritt, wie bei der Schale. Mehrere Körper in einem Schritt sind erlaubt (N13). Abstand 0 wird abgewiesen.

- [ ] **Step 1: Failing tests:** `two_bodies_one_step` (N13: je 1200); `zero_is_rejected`; `formula_to_error_and_back`; `sketch_and_fillet_stay_on_offset_face` (Abstand 5 → 8); `lost_face_is_error`; `target_plane_moves_result_follows`; `body_references_follow_when_step_edited`; `undo_is_one_step`.
- [ ] **Step 2: Failing tests** Format: `old_files_byte_identical`, `new_number_only_with_new_step`, `roundtrip_all_fields`, `hostile_counts_rejected` (Grenze wie `MAX_SHELL_PICKS`).
- [ ] **Step 3:** FAIL → umsetzen nach dem Muster `shell.rs` → PASS. Commit.

### Task 6: Fenster „Fläche versetzen“ und „Fläche ersetzen“

**Files:** Create `offset_face_dialog.rs`, `replace_face_dialog.rs`; Modify `create_dialog.rs`, `extrude_preview.rs`, `commands.rs`, `command_catalog.rs`, `app.rs`, `shell_panels.rs`, `keymap/defaults.rs`, `icons.rs`, `undo_labels.rs`, `browser.rs`, `properties.rs`, `detach/place.rs` (`DIALOG_KEYS`), `.ftl`; Test `planora-app/tests/{offset_face_dialog,replace_face_dialog}.rs`

**Interfaces – Produces:** `Action::OffsetFace` („modell.flaeche_versetzen“), `Action::ReplaceFace` („modell.flaeche_ersetzen“), beide ohne Vorgabetaste; `app::open_offset_face(ws)`, `app::open_replace_face(ws)`; `OffsetFaceForm`, `ReplaceFaceForm` mit `new_create`, `edit`, `run`, `show` wie `ShellForm`.

**Felder:** *Fläche versetzen:* Flächen, Abstand (mit Pfeilgriff längs der Außennormalen). *Fläche ersetzen:* Quellflächen, Tangentenkette, Zielflächen. Ein Ziel kann eine Konstruktionsebene, eine Grundebene, eine Fläche eines Flächenkörpers oder eines anderen Volumenkörpers sein; eine Fläche desselben Körpers ist nicht wählbar.

- [ ] **Step 1 (Abgleich, ohne Code):** Dennis bitten, in Fusion „Fläche versetzen“, „Fläche ersetzen“ und Drücken/Ziehen auf einer Rundung zu öffnen; Felder und Vorgaben dann nur mit `activeCommand` auslesen. Wir öffnen und schließen dort selbst kein Fenster. Offen sind: ein Feld „Versatztyp“ (in Foren erwähnt, in der Hilfe nicht belegt), eine Tangentenkette beim Versetzen und die Vorgaben. Weicht etwas von der Felderliste oben ab, gilt Fusion; die Spec wird angepasst.
- [ ] **Step 2: Failing tests** je Fenster: `fields_in_order_with_defaults`, `preselection_is_taken`, `click_again_removes`, `ok_blocked_at_zero` bzw. `ok_blocked_without_target`, `error_shows_in_window`, `escape_leaves_nothing`, `one_undo_step`, `edit_restores_all_fields`, `edit_shows_original_faces`, `reason_without_body`.
- [ ] **Step 3: Failing tests** Vorschau und Griff: `preview_matches_result`; `grip_drag_sets_distance` (5 mm ziehen → 5,00 mm); `fast_drag_shows_last_value` (Taschenboden +3 → +8 ohne Zwischenbild); `finished_preview_is_drawn_without_mouse`.
- [ ] **Step 4:** FAIL → umsetzen nach dem Muster `shell_dialog.rs` und dem Vorschauweg der Extrusion → PASS, dazu `dialog_dock_keys`, Befehlskatalog- und Sprachtests. Commit.

### Task 7: Drücken/Ziehen mit Q und Markierungsmenü

**Files:** Create `press_pull.rs`; Modify `commands.rs:380`, `command_catalog.rs:107`, `keymap/defaults.rs:235` (`[Q]`), `shell_panels.rs` (Menü „Ändern“, erster Eintrag); Test `planora-app/tests/press_pull.rs`, dazu `command_catalog.rs`, `keymap_model.rs`, `marking_view.rs`, `marking_wheel.rs`

**Interfaces – Produces:**
```rust
pub enum PressPullTarget { Extrude, Fillet, OffsetFace, Ask }
pub fn target(state: &AppState) -> PressPullTarget;
```
Profil → Extrudieren, Kante → Abrunden, Fläche → Fläche versetzen, jeweils mit der Auswahl übernommen. Rundungsfläche oder Endfläche einer Extrusion: Das Fenster „Fläche versetzen“ zeigt mit „Versatztyp: Automatisch“ deren Radius bzw. Abstand und ändert diesen Schritt (Messung in Task 6 Step 1); ohne solchen Schritt (Import) → neuer Versatz. Ohne Auswahl oder gemischt → `Ask`: Fenster „Drücken/Ziehen“ mit einem Auswahlfeld, die erste Wahl entscheidet. „Letzten Befehl wiederholen“ merkt sich Drücken/Ziehen.

- [ ] **Step 1: Failing tests:** `profile_opens_extrude`, `edge_opens_fillet`, `face_opens_offset`, `fillet_face_edits_fillet`, `imported_round_opens_offset`, `mixed_or_empty_asks_and_keeps_selection`, `cancel_leaves_nothing`, `q_is_default_and_rebindable`, `wheel_slot_is_active`, `repeat_last`, `grey_in_old_version`.
- [ ] **Step 2:** Vorhandene Tests anpassen: `press_pull_is_grey_with_reason` und `later_actions_are_grey_and_do_nothing` behalten nur `Hole` und `MoveCopy` (soweit TP 9 und TP 11 sie nicht schon belegt haben).
- [ ] **Step 3:** FAIL → umsetzen → PASS. Commit.

### Task 8: Schritt „Flächen verschieben“ (nur, wenn TP 9 in `master` ist)

**Files:** Modify `planora-feature/src/face_edit.rs`, `planora-project/src/convert.rs`, `planora-app/src/move_dialog.rs`; Test `planora-feature/tests/face_edit.rs`, `planora-app/tests/move_faces.rs`

**Interfaces – Consumes (TP 9):** `Motion`, `Motion::matrix(&self, doc, solids, tol) -> Result<DMat4, FeatureError>`, `MoveObject::ALL`, `MoveSlot`, `MoveTriad`.
**Produces:** `pub struct MoveFacesSpec { pub picks: Vec<FacePick>, pub motion: Motion }`, `FeatureKind::MoveFaces`, `MoveObject::Faces`.

Ist TP 9 bis dahin nicht in `master`, endet diese Etappe mit dem Kernel-Teil aus Task 4. Schritt und Fenstereintrag werden dann ein eigener kleiner Folgeauftrag, denn `Motion` soll es nur einmal geben. Die neuen Flächenarten `EllipticCylinder` und `EllipticCone` aus TP 9 werden in `offset_surface` mit Meldung abgelehnt und in `Move` unterstützt.

- [ ] **Step 1: Failing tests:** `object_faces_shows_field`, `hole_moves_with_triad` (x+5), `hole_off_body_is_error`, `preview_matches_result`, `roundtrip`, `edit_restores_motion`.
- [ ] **Step 2:** FAIL → umsetzen → PASS. Commit.

### Task 9: Zusammenspiel, Dokumentation, Gesamtprüfung, Handtest

- [ ] **Step 1: Tests** `planora-app/tests/face_edit_outputs.rs`: STL und 3MF nach O4 +3 und L1 +1 dicht, Volumen auf 0,1 %; STEP hin und zurück; Schale nach „Fläche versetzen“ und umgekehrt; Masse; Zeichnung. Befunde beheben.
- [ ] **Step 2:** `docs/funktionen.md` (auch Zeilen 1020–1025), `CHANGELOG.md`, `offene-punkte.md` (Abweichungen oben, Freiform, Zeilen 1864 und 5009), PlanoraCAD-`CLAUDE.md`, Vault: `Gegenüberstellung Fusion.md`, Roadmap, Notiz. Wiki-Auftrag an die Session „PlanoraCAD Wiki“.
- [ ] **Step 3:** `master` in den Zweig holen, Formatnummer prüfen, unabhängige Prüfung des ganzen Zweigs, Befunde beheben.
- [ ] **Step 4:** `powershell -File tools\pruefung.ps1`, danach mit `-Linux` → beide GRUEN. WSL aufräumen.
- [ ] **Step 5:** Dennis um das Go für den Handtest bitten. Testliste: Q auf Profil, Kante, Fläche, Rundung und ohne Auswahl; Rad; Tasche bis bündig und darüber hinaus; Langloch; Quader mit Rundung und Fase; Fläche ersetzen durch schräge Ebene; Bearbeiten, Rückgängig, Speichern und Öffnen.
- [ ] **Step 6:** Befunde beheben, Test-Builds und Fotos löschen, fertig melden und auf „bitte mergen“ warten.
