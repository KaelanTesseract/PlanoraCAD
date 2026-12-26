# TP 13 Etappe 4 „Verjüngung“ – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** „Ändern › Verjüngung“ neigt Flächen wie Fusion, mit fester Ebene oder Trennfuge.

**Architecture:** Der Kernel bekommt eine neue Änderung „neigen“: Erst teilt `split_faces` die Flächen an Ebene oder Trennfuge, dann bekommt jedes Stück einen neuen Träger, und die vorhandene Hülle (`Hull`, `EditPath`) baut den Körper. Ein neuer Schritt `Taper` verbindet `FacePick` und `PlaneBase` aus Etappe 2 mit `SplitTool` aus Etappe 3. Das Fenster ist ein weiteres `FaceWindow`.

**Tech Stack:** Rust, egui; keine neue Bibliothek.

**Spec:** `docs/superpowers/specs/2026-12-23-tp13-direkt-aendern-design.md` §7 Etappe 4 und §9 (D1–D8), Messung `docs/superpowers/specs/2026-12-26-tp13-verjuengung-messung.md`. Die Messung geht vor.

**Zweig:** `feature/tp13-verjuengung`, Arbeitsordner `D:\Testumgebung\PlanoraCAD-tp13`.

## Global Constraints

- Verhalten wie Fusion; Abweichungen nur mit Begründung hier und in `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`, Schlüssel in `de.ftl` und `en.ftl`. Kommentare deutsch.
- Der Befehl heißt „Verjüngung“ (englisch „Draft“). „Entformschräge“ bleibt der Name der Analyse. Im Code heißt alles Neue `Taper`, weil `Draft` die Analyse ist.
- Ein Befehl = ein Rückgängig-Schritt; Abbruch hinterlässt nichts.
- Dateiformat 51, nur wenn das Dokument `Taper` enthält. Alte Dateien bleiben bytegleich. 49 bleibt für TP 11 gesperrt (`RESERVED_FORMAT`). Vor Task 4 in `master` und in den offenen Zweigen nachsehen.
- `hole_wall.rs` und `cosmetic_thread.rs` ändert nur TP 11.
- Kein Standardkürzel (Fusion hat keins), aber in den Einstellungen belegbar.
- Neue Testdatei → `python tools/bundle-tests.py`.
- Volltests und Handtest nur nach Eintrag in der Belegung, Handtest nur mit Go von Dennis. In Fusion wird nicht weiter gemessen.

## Review Focus

1. Trennlinie kürzer als die Fläche (C5): klare Meldung, kein Hänger. Fusion stürzt hier ab.
2. Eine von mehreren Flächen lässt sich nicht neigen (A7, Kugel): Der ganze Schritt scheitert, der Körper bleibt unverändert.
3. Große Winkel, bei denen Flächen verschwinden oder eine Bohrung zur Spitze wird (D8, A9, G4): richtiger Körper oder Meldung, nie ein kaputter Körper.
4. Umkehren bei zwei Seiten (B7): Winkel 1 und Winkel 2 behalten ihre Seite.
5. Ebene oder Fläche der Zugrichtung wird später gelöscht oder verändert: Der Schritt meldet den verlorenen Bezug und lässt sich neu wählen.

## Abweichungen von Fusion (zur Freigabe)

- **A1 Trennfuge nur mit geradem Schnitt.** Jede gewählte Fläche muss von der Trennfuge in einer geraden Linie geschnitten werden, ein Zylinder in einem Kreis quer zur Achse. Linien mit Bogen, Knick oder Stufe ergeben windschiefe Flächen, die der Kernel nicht bauen kann. Es kommt eine Meldung.
- **A2 „Trennfuge verschieben“ nur, wenn die Fuge parallel zur gegenüberliegenden Kante läuft.** Sonst wird die nachziehende Fläche windschief (C2b).
- **A3 Nur Ebenen sowie Zylinder und Kegel längs der Zugrichtung.** Kugel, Torus, ovale Flächen, Freiform und quer liegende Zylinder gehen nicht.

## Annahmen (nicht gemessen, kommen nach `offene-punkte.md`)

- Winkel von −89° bis 89°.
- Rundungen zwischen geneigten und stehenden Ebenen behalten den Radius, auch am Deckel. Gemessen ist nur die senkrechte Ecke (D5).
- Eine Kante als Trennwerkzeug neigt die gewählten Flächen, an denen sie liegt, ohne zu teilen.
- Sind bei „Beide“ beide Außenkanten fest, kommt eine Meldung.
- Das Fenster öffnet mit Feste Ebene, Eine Seite, Relativ, Tangentenkette an, 0°.

## Geometrie (gilt für Task 1 und 2)

`n` äußere Normale der Fläche, `d` Zugrichtung (Normale der Ebene, bei einer Körperfläche die äußere), `a` Winkel in rad; Umkehren kehrt nur das Vorzeichen von `a` um, nicht `d`.

- **Ebene, relativ:** `g` = Anteil von `d` in der Fläche, auf Länge 1. Neue Ebene durch die Drehlinie, aufgespannt von ihr und `g·cos a − n·sin a`.
- **Ebene, absolut:** `h` = Anteil von `n` quer zu `d`, auf Länge 1. Aufgespannt von Drehlinie und `d·cos a − h·sin a`.
- **Drehlinie:** Schnitt der alten Fläche mit fester Ebene oder Trennfuge, auch außerhalb der Fläche.
- **Unter der Fuge** (zweite Seite): dasselbe mit `−d` statt `d`.
- **Zylinder/Kegel um `d`:** Kegel mit derselben Achse; Radius an der Drehlinie bleibt. Halber Öffnungswinkel relativ um `a` geändert oder absolut `a`. Außen wird der Radius in Zugrichtung kleiner, bei einer Bohrung größer.
- **Quer:** Länge des Anteils von `d` in der Fläche (relativ) oder von `n` quer zu `d` (absolut) unter 1e-9 → Fehler.

## Dateien

| Datei | Aufgabe |
|---|---|
| `planora-kernel/src/face_ops/taper.rs` (neu) | Träger, Teilen, Trennfuge verschieben |
| `planora-kernel/src/face_ops/{motion,edit,error,mod}.rs` | Weg „neigen“, gemeinsamer Bau, neue Fehler |
| `planora-feature/src/taper.rs` (neu) | `TaperSpec`, Prüfen, Rechnen |
| `planora-feature/src/{model,compute,formulas,face_refs,body_ends,timeline,lib}.rs` | Schritt anschließen |
| `planora-project/src/convert.rs`, `tests/format_51_taper.rs` (neu) | Datei |
| `planora-app/src/taper_dialog.rs` (neu), `taper_grip.rs` (neu) | Fenster, Winkelgriff |
| `planora-app/src/{command_catalog,commands,icons,undo_labels,browser,detach,face_source,properties}.rs`, `keymap/defaults.rs` | Befehl anschließen |

---

### Task 1: Kernel neigt ganze Flächen

**Files:** Create: `face_ops/taper.rs` · Modify: `face_ops/{motion,edit,error,mod}.rs` · Test: `crates/planora-kernel/tests/face_taper.rs`

**Interfaces:**
- Consumes: `Hull::new`, `EditPath::new`, `fill` (heute privat in `edit.rs`, wird `pub(super)`), `split_lumps`
- Produces:

```rust
pub enum TaperMode { Relative, Absolute }
pub enum TaperSides { One(f64), Two(f64, f64) }           // rad; symmetrisch = Two(a, a)
pub struct TaperRequest<'a> { pub faces: Vec<Id<Face>>, pub pull: DVec3, pub kind: TaperKind<'a> }
pub enum TaperKind<'a> { Plane { frame: Frame, mode: TaperMode, sides: TaperSides }, /* Task 2: Fixed, Moving */ }
pub fn taper_faces(solid: &Solid, req: &TaperRequest, tol: &Tolerance, cancel: Option<&AtomicBool>) -> Result<Vec<Solid>, FaceOpError>;
// error.rs: FaceOpError::{AcrossPull, TaperSurface, TaperCut, TaperNotParallel}
```

- [ ] **Step 1: Test schreiben**, Volumen auf 1e-3 genau, dazu Flächenzahl und gültiger Körper:

| Test | Fälle |
|---|---|
| `one_side_leans_the_whole_face` | A1, A3, A5, A6, A9, D1, D3b, D8 |
| `cylinders_become_cones` | D4, G1, G3, G4 |
| `corner_rounds_keep_their_radius` | D5 |
| `relative_adds_and_absolute_replaces` | D7, D7b |
| `zero_angle_changes_nothing` | A8 |
| `a_face_across_the_pull_is_refused` | A7 → `AcrossPull` |
| `spheres_and_side_cylinders_are_refused` | → `TaperSurface` |
| `turned_and_shifted_bodies_give_the_same_volume` | A1, D5, G1 unter schiefer Drehung und Verschiebung |

- [ ] **Step 2:** `cargo nextest run -p planora-kernel -E 'test(/^face_taper::/)'` → FAIL (Funktion fehlt).
- [ ] **Step 3:** `Motion::Tilt(HashMap<Id<Face>, Tilt>)` mit `Tilt::at(s) -> Option<Surface>`: Winkel wächst gleichmäßig mit `s`, Drehlinie fest. `taper_faces` baut damit `EditPath`, `Hull`, `fill` und `split_lumps` wie `edit_faces`; leerer Körper → `Vanished`.
- [ ] **Step 4:** Derselbe Aufruf → PASS. Dann `cargo nextest run -p planora-kernel` → alles grün.
- [ ] **Step 5:** Commit „Verjüngung: Kernel neigt Flächen um eine feste Ebene“.

### Task 2: Zwei Seiten und Trennfuge

**Files:** Modify: `face_ops/taper.rs` · Test: `tests/face_taper.rs`

**Interfaces:**
- Consumes: `split_faces(solid, faces, cutters, tol, cancel) -> Result<FacesSplit, FaceOpError>`, `FaceCutter`
- Produces: weitere Arten

```rust
TaperKind::Fixed  { cutters: Vec<FaceCutter<'a>>, edges: Vec<Id<Edge>>, sides: TaperSides }
TaperKind::Moving { cutters: Vec<FaceCutter<'a>>, edges: Vec<Id<Edge>>, angle: f64, side: MovingSide, fixed: Vec<Id<Edge>> }
pub enum MovingSide { Above, Below, Both }
```

- [ ] **Step 1: Test schreiben:**

| Test | Fälle |
|---|---|
| `two_sides_split_at_the_plane` | B6, B7, B8, D2, D3, G2, J4 |
| `a_plane_beside_the_face_splits_nothing` | feste Ebene z = −5, Zwei Seiten 5°/3°: F 6, ganze Fläche mit Winkel 1, oben x = 37,8128 |
| `fixed_line_leans_one_or_both_sides` | B1, B2, B3, B4, C1, C2, C6 |
| `moving_line_keeps_the_outer_edge` | E1–E6 |
| `fixed_edges_only_follow` | E7, E8; beide Kanten fest → Fehler |
| `a_short_line_is_refused` | C5 → `ToolTooShort` |
| `bent_and_curved_lines_are_refused` | Knick, Stufe, Bogen → `TaperCut` |
| `a_slanted_line_cannot_move` | C2b → `TaperNotParallel` |
| `an_edge_works_as_parting_line` | Seite bei z = 8 geteilt, Teilungskante als Werkzeug: gleiches V wie B1 |

- [ ] **Step 2:** Aufruf wie Task 1 → FAIL.
- [ ] **Step 3:** Umsetzen. Nach dem Teilen gehört ein Stück zur Seite 1, wenn sein innerer Punkt auf der Seite `+d` der Drehlinie liegt. „Verschieben“: Außenkante jedes Stücks ist die Kante, die am weitesten von der Fuge weg liegt. Verschiebung der Fuge = Abstand · tan a; bei „Beide“ gilt der größte Wert der nicht festen Seiten. Die folgende Seite liegt auf der Ebene durch neue Fuge und alte Außenkante.
- [ ] **Step 4:** PASS, danach ganzes Crate grün.
- [ ] **Step 5:** Commit „Verjüngung: zwei Seiten, Trennfuge fixieren und verschieben“.

### Task 3: Schritt `Taper`

**Files:** Create: `planora-feature/src/taper.rs` · Modify: siehe Tabelle „Dateien“ · Test: `crates/planora-feature/tests/taper.rs`

**Interfaces:**
- Consumes: `taper_faces`, `FacePick`, `PlaneBase`, `SplitTool`, `EdgeRef`, `compute(…)` aus `face_edit.rs`
- Produces:

```rust
pub enum TaperExtent { One, Two, Symmetric }
pub enum PartingTool { Tool(SplitTool), Edge(EdgeRef) }   // SplitTool::Body wird abgelehnt
pub enum TaperType {
    Plane { absolute: bool, sides: TaperExtent },
    Fixed { tools: Vec<PartingTool>, sides: TaperExtent },
    Moving { tools: Vec<PartingTool>, side: MovingSide, fixed: Vec<EdgeRef> },
}
pub struct TaperSpec { pub picks: Vec<FacePick>, pub pull: PlaneBase, pub flip: bool, pub kind: TaperType, pub angle: f64, pub angle2: f64 } // Grad
FeatureKind::Taper(TaperSpec); FieldKey::{Winkel, Winkel2} (vorhandene Schlüssel nehmen, wenn es sie gibt)
```

- [ ] **Step 1: Test schreiben:** `leaning_two_bodies_in_one_step`, `one_impossible_face_fails_the_step`, `later_steps_follow` (Rundung an geneigter Kante bleibt), `body_keeps_its_place`, `pull_plane_and_tool_are_parents`, `a_lost_pull_plane_is_reported`, `formulas_drive_both_angles`, `angles_outside_89_are_refused`, `changing_the_height_before_the_step_recomputes`.
- [ ] **Step 2:** `cargo nextest run -p planora-feature -E 'test(/^taper::/)'` → FAIL.
- [ ] **Step 3:** Umsetzen, Muster `face_move.rs` und `split.rs`.
- [ ] **Step 4:** PASS, ganzes Crate grün. **Step 5:** Commit „Verjüngung: Schritt mit Formeln und Bezügen“.

### Task 4: Dateiformat 51

**Files:** Modify: `planora-project/src/convert.rs` · Test: `crates/planora-project/tests/format_51_taper.rs`

**Interfaces:** Consumes: `TaperSpec` · Produces: `KindDto::Verjuengung`, `FORMAT_VERSION = 51`

- [ ] **Step 1: Test schreiben,** Muster `format_50_move_faces.rs`: Hin und zurück für alle drei `TaperType` mit jedem Werkzeug; ein Dokument ohne `Taper` behält Format und Bytes; 49 bleibt abgelehnt; Datei mit Winkel 95 wird abgelehnt.
- [ ] **Step 2:** FAIL. **Step 3:** Umsetzen; Tests anderer Formate, die die höchste Nummer nennen, nachziehen.
- [ ] **Step 4:** `cargo nextest run -p planora-project` → alles grün. **Step 5:** Commit.

### Task 5: Fenster, Griff und Befehl

**Files:** Create: `planora-app/src/{taper_dialog,taper_grip}.rs` · Modify: siehe „Dateien“, `de.ftl`, `en.ftl` · Test: `crates/planora-app/tests/taper_dialog.rs`

**Interfaces:**
- Consumes: `FaceWindow`, `FaceList`, `ToolPicks`, `Action`
- Produces: `TaperForm` mit `KEY = "taper"` (in `detach::DIALOG_KEYS`), `Action::Taper` (`"aendern.verjuengung"`)

Felder, Reihenfolge und deutsche Namen wie in der Messung; nicht passende Felder sind weg, nicht grau. Jede Auswahlzeile hat eine eigene Wahl; nach der Zugrichtung springt sie zu „Flächen“, beim Bearbeiten ist „Flächen“ aktiv. Griffe: Pfeil der Zugrichtung (Klick kehrt um) und ein Bogen je Winkel.

- [ ] **Step 1: Test schreiben:**

| Test | Prüft |
|---|---|
| `fields_follow_the_type` | Felder je Typ, Trennfugentyp und Seiten |
| `pull_then_faces_then_angle` | Klickfolge, Vorschau, Enter: ein Rückgängig-Schritt, V wie A1 |
| `flip_button_and_arrow_do_the_same` | V wie A2, Winkel 1 und 2 bleiben |
| `dragging_the_arc_sets_the_angle` | Griff, Esc verwirft |
| `parting_line_from_a_sketch` | B1, E1 |
| `edit_keeps_every_field` | alle Felder nach erneutem Öffnen |
| `quick_enter_refuses_the_impossible` | A7 beim Anlegen und Bearbeiten |
| `lost_pull_plane_can_be_repicked` | Review Focus 5 |
| `press_pull_on_a_leaned_face` | Q legt „Fläche versetzen“ an, ändert nicht die Extrusion |
| `command_is_found_and_can_get_a_key` | Menü „Ändern“, Befehlsbox, Einstellungen |

- [ ] **Step 2:** FAIL. **Step 3:** Umsetzen, Muster `split_face_dialog.rs` (Werkzeuge) und `offset_face_dialog.rs` (Griff).
- [ ] **Step 4:** `cargo nextest run -p planora-app -p planora-i18n` und clippy (`--workspace --all-targets -D warnings`) → grün. **Step 5:** Commit.

### Task 6: Doku, Durchsicht, Prüfung

- [ ] **Step 1:** `docs/funktionen.md`, `CHANGELOG.md`, `offene-punkte.md` (Abweichungen, Annahmen), Vault-Notiz.
- [ ] **Step 2:** Unabhängige Durchsicht des ganzen Zweigs mit „Review Focus“; wichtige Funde mit Test beheben.
- [ ] **Step 3:** `tools\pruefung.ps1`, dann `-Linux` → beide GRUEN.
- [ ] **Step 4:** Dennis um das Go für den Handtest bitten: vier Seiten, Bohrung, Rundung an der Ecke, zwei Seiten, Trennfuge fixieren und verschieben, Griffe, Bearbeiten, Speichern und Öffnen.

## Ausführung

Empfehlung: **Native** (selbst in dieser Session, am Ende eine unabhängige Durchsicht). Die Aufgaben bauen eng aufeinander auf und nutzen Kernel und Fenster aus Etappe 2 und 3, die hier bekannt sind.
