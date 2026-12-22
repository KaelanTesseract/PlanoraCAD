# TP 8 Etappe 3: Bedienung wie Fusion – Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Markierungsmenü (Rad, Skizzenrad, Liste, Rechtsziehen), Befehlsbox S mit Suche und
Anheften, fünf Auswahlwerkzeuge, Isolieren, Auswahlsperre und „In … suchen“ – alles wie Fusion.

**Architecture:** Ein Befehlskatalog (`command_catalog.rs`) liefert zu jeder `keymap::Action`
Symbol, Bereiche und Verfügbarkeit mit Grund; Rad, Liste und Box lesen nur daraus und führen über
`commands::run_action` aus. Rad und Geste sind reine Logik (`marking_menu/`) plus eine dünne
egui-Schicht. Isolieren ist eine Schicht über den Augen in `Visibility`, die Zeichnungen und
Stückliste nicht sehen; Sperre und Isolierung kommen nur bei Bedarf als Format 41 in die Datei.

**Tech Stack:** Rust, egui/eframe 0.37, wgpu, glam, cargo-nextest, Fluent (`tr!`/`msg!`).

**Spec:** `docs/superpowers/specs/2026-12-21-tp8-bedienung-design.md` (freigegeben 2026-12-21,
Umfang A ohne Deckkraft, Weg 1 Katalog). Bei Widerspruch gilt die Spec.

## Global Constraints

- Verhalten wie Fusion; Abweichungen nur mit Grund in Spec und `docs/superpowers/offene-punkte.md`.
- Texte nur über `tr!`/`msg!`, Schlüssel in `crates/planora-i18n/languages/de.ftl` und `en.ftl`.
  Namen (de / en): Wiederholen „Wiederholen {name}“ / „Repeat {name}“; Drücken/Ziehen / Press Pull;
  Bohrung / Hole; Verschieben/Kopieren / Move/Copy; Skizze / Sketch; Skizze fertig stellen / Finish
  Sketch; Konstruktion-Verknüpfungen / Design Shortcuts; Skizze-Verknüpfungen / Sketch Shortcuts;
  Suchen / Search; An Verknüpfungen anheften / Pin to Shortcuts; Von Verknüpfungen lösen / Unpin
  from Shortcuts; Auswahlwerkzeuge / Selection Tools; Nach Name wählen / Select by Name; Nach
  Begrenzung auswählen / Select by Boundary; Auswahl nach Größe / Select by Size; Auswahl invertieren
  / Invert Selection; Anfangsknoten und Umgrenzung / Select Seed and Boundary Faces; Isolieren /
  Isolate; Isolierung aufheben / Unisolate; Alle anzeigen / Show All; Auswählbar/Nicht auswählbar /
  Selectable/Unselectable; In Browser suchen / Find in Browser; In Fenster suchen / Find in Window;
  In Zeitachse suchen / Find in Timeline.
- Jede Taste belegbar: jede neue Aktion steht in `crates/planora-app/src/keymap/defaults.rs`. Neue
  Vorgaben nur: S = Befehlsbox (Bereiche Modell und Skizze); `ShowShortcuts` verliert S. Alle
  anderen neuen Aktionen ohne Vorgabe.
- Ein Befehl = ein Rückgängig-Schritt: Isolieren, Isolierung aufheben, Alle anzeigen, Auswählbar
  umschalten, OK von „Anfangsknoten und Umgrenzung“. Auswahlbefehle, Rad, Box ohne Schritt.
  Abbrechen (Esc, Klick daneben, Werkzeugwechsel) hinterlässt nichts.
- Dateiformat: `FORMAT_VERSION` 41 nur, wenn `Visibility::locked` oder `Visibility::isolation`
  nicht leer ist (`needs_format_41`); alle anderen Dateien bytegleich.
- Isolierung ändert nie `Visibility::bodies/features/folders/origin_planes` und nie die
  Stücklistenblätter; Zeichnungen, Stückliste, Export und Vorschaubilder lesen weiter
  `Document::body_shown` ohne Isolierung.
- Neue Fenster (`Dialog::new`) brauchen `.dock_key("…")` aus `detach::DIALOG_KEYS`; Rad, Liste und
  Box sind keine Dialoge (`egui::Area`).
- Symbole in `crates/planora-app/src/icons.rs`, Graphit-Stil, kein Autodesk-Material. Keine neuen
  Abhängigkeiten.
- Kommentare deutsch. Neue Testdatei → `python tools/bundle-tests.py`.
- Vor jedem Commit: `cargo fmt -p <crate> -- --check`, `cargo clippy -p <crate> --all-targets -- -D
  warnings`, `cargo nextest run -p <crate>` grün.
- Commit mit `git -c user.email=info@dennis-guse.de commit`, letzte Zeile `Co-Authored-By: Claude
  Opus 5.5 <noreply@anthropic.com>`. Nie pushen oder mergen. Ordner `D:\Testumgebung\PlanoraCAD-tp8`,
  Zweig `feature/tp8-bedienung`.
- Handtest in der GUI nur nach ausdrücklichem Go von Dennis.

## Review Focus

1. Rechtsziehen nach oben links (Löschen) ohne Auswahl, aber mit einem Körper unter dem Zeiger:
   nichts wird gelöscht, kein Rückgängig-Schritt (Task 8).
2. Isolieren, dann Speichern und Laden, dann Isolierung aufheben: Augen wie vor dem Isolieren,
   Stücklistenblätter mit denselben Ids (Task 3).
3. Rechtsklick, während links ein Auswahlfenster gezogen wird: nur der Zug bricht ab, kein Menü
   (Task 9).
4. Befehlsbox mit einem angehefteten Plug-in-Befehl, Plug-in danach entfernt: Box öffnet, Eintrag
   fehlt, bleibt aber in `config.json` (Task 5).
5. OK im Rad bei gesperrtem OK des Fensters (Pflichtfeld leer): Platz grau, nichts passiert
   (Task 7).

---

### Task 1: Befehlskatalog

**Files:**
- Create: `crates/planora-app/src/command_catalog.rs`
- Modify: `crates/planora-app/src/keymap/defaults.rs` (neue Aktionen), `crates/planora-app/src/commands.rs` (Ausführung der neuen Aktionen, Herkunft), `crates/planora-app/src/lib.rs`, `de.ftl`, `en.ftl`
- Test: `crates/planora-app/tests/command_catalog.rs`

**Interfaces:**
- Produces:
  - Neue Aktionen in `action_table!` (ohne Vorgabe): je ein Eintrag für jeden Menü- oder
    Werkzeugleistenbefehl, der heute keine Aktion hat (Grundkörper aus `create_menu`, Verrunden/Fase
    aus `shell_panels.rs::Command`, Vereinigen/Abziehen/Schneiden, Parameter, Einfügen DXF/SVG/Netz/
    STEP/Leinwand, die Fenster aus `inspect_menu` und `view_menu` ohne Aktion), dazu `PressPull`,
    `Hole`, `MoveCopy`, `CommandBox`, `SelectByName`, `SelectByBoundary`, `SelectBySize`,
    `SelectInvert`, `SelectSeedBoundary`, `Isolate`, `Unisolate`, `ShowAll`, `ToggleSelectable`,
    `FindInBrowser`, `FindInWindow`, `FindInTimeline`, `MarkingOk`, `MarkingCancel`.
  - `pub enum Origin { Key, Menu }`
  - `pub fn run_action_from(ws: &mut Workspace, a: Action, origin: Origin) -> MenuRequest`;
    `run_action` ruft es mit `Origin::Key`. Bei `Origin::Menu` gilt für Extrusion/Drehen die Regel
    des Menüs (gewählte, sonst offene oder letzte Skizze), nicht die von `run_key`.
  - `pub struct CatalogEntry { pub icon: IconSource, pub areas: &'static [Area], pub searchable: bool }`
  - `pub fn entry(a: Action) -> Option<CatalogEntry>`
  - `pub fn availability(ws: &Workspace, a: Action) -> Result<(), String>` (Grund in der Sprache der
    Oberfläche)
  - `pub fn searchable(area: Area) -> impl Iterator<Item = Action>`
  - `pub const NOT_IN_CATALOG: &[(Action, &str)]` (Aktion, Grund: Mausgeste, Fenstertaste …)
  - `PressPull`, `Hole`, `MoveCopy` (Modell): `availability` = `Err(tr!("catalog-not-yet"))`
    („Kommt mit einem späteren Teilprojekt“ / „Coming in a later stage“); `MoveCopy` in der Skizze =
    `SketchMoveCopy`.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn every_action_is_in_catalog_or_listed() {
    for a in Action::ALL { assert!(entry(*a).is_some() ^ NOT_IN_CATALOG.iter().any(|(x, _)| x == a), "{a:?}"); }
}
#[test] fn every_grey_reason_has_de_and_en() { /* jede Aktion in leerem Workspace, de und en: Err(t) ⇒ !t.is_empty() && !t.starts_with("catalog-") */ }
#[test] fn press_pull_is_grey_with_reason() { assert!(availability(&ws(), Action::PressPull).is_err()); }
#[test] fn extrude_from_menu_uses_last_sketch_without_selection() { /* Dokument mit fertiger Skizze, nichts gewählt: availability Ok; run_action_from(.., Origin::Menu) öffnet das Extrusionsfenster mit dieser Skizze */ }
#[test] fn extrude_key_rule_unchanged() { /* dasselbe mit Origin::Key: Hinweis cmd-need-sketch wie bisher */ }
#[test] fn availability_matches_menu_enabled() { /* Undo, Redo, Save in alter Version (Nur-Lesen): Err; im neuen Dokument Undo Err, Save Ok */ }
```

- [ ] **Step 2: Laufen lassen, schlägt fehl** – `cargo nextest run -p planora-app -E 'test(/^command_catalog::/)'` (Modul fehlt).
- [ ] **Step 3: Umsetzen.** Die Menüs in `app.rs` rufen für die neuen Aktionen `run_action_from(ws, a, Origin::Menu)` statt ihres bisherigen Direktaufrufs; die bisherigen Sperrprüfungen der Menüs wandern in `availability` und die Menüs fragen sie dort ab (Verhalten gleich).
- [ ] **Step 4: Tests grün**, dazu `keymap`-Tests (Vorgaben, Konflikte).
- [ ] **Step 5: Commit** „TP 8 E3: Befehlskatalog“.

### Task 2: Sperre und Isolierung im Dokument, Format 41

**Files:**
- Modify: `crates/planora-feature/src/visibility.rs`, `crates/planora-project/src/convert.rs`, `crates/planora-project/src/format.rs`
- Test: `crates/planora-feature/tests/visibility_layers.rs`, `crates/planora-project/tests/format41.rs`

**Interfaces:**
- Produces (in `Visibility`):
  - `pub locked: LockedSet` mit `pub bodies: BTreeSet<BodyKey>, pub features: BTreeSet<FeatureId>`
    (keine Leinwände: die haben `selectable`; keine Grundebenen)
  - `pub isolation: Option<Isolation>`;
    `pub struct Isolation { pub isolated: BTreeSet<BodyKey>, pub hidden_bodies: BTreeSet<BodyKey>, pub hidden_features: BTreeSet<FeatureId>, pub hidden_groups: BTreeSet<SketchGroupId>, pub hidden_origin: [bool; 3] }`
  - `pruned_visibility` entfernt unbekannte Schlüssel auch aus `locked` und `isolation`; ist
    `isolated` danach leer, wird `isolation` zu `None`.
  - `set_visibility` gleicht die Stücklistenblätter nur ab, wenn sich `bodies` oder `folders.bodies`
    ändert (nicht bei `locked`/`isolation`).
  - `Document::body_shown` bleibt unverändert (ohne Isolierung).
  - `convert.rs`: `pub fn needs_format_41(s: &Snapshot) -> bool`; DTO-Felder `gesperrt` und
    `isolierung`, nur geschrieben wenn nicht leer.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn isolation_does_not_touch_parts_sheets() { /* Dokument mit Stückliste über 2 Blätter; Visibility mit isolation setzen: parts_sheets ids gleich, drawing_edits gleich */ }
#[test] fn deleting_last_isolated_body_ends_isolation() { /* isolated = {A}; A löschen: visibility().isolation == None */ }
#[test] fn deleting_one_of_two_keeps_isolation() { /* isolated = {A, B}; A löschen: isolated == {B} */ }
#[test] fn locked_feature_pruned_on_delete() {}
// format41.rs
#[test] fn old_file_bytes_unchanged() { /* jede Datei in tests/fixtures laden, speichern: bytegleich */ }
#[test] fn locked_needs_41_and_round_trips() { /* locked body: FORMAT 41, laden ergibt dieselbe Visibility */ }
#[test] fn isolation_round_trips() {}
#[test] fn empty_layers_fall_back() { /* lock, unlock: Format wie vorher, bytegleich zur Ausgangsdatei */ }
```

- [ ] **Step 2: fehlschlagen lassen** – `cargo nextest run -p planora-feature -E 'test(/^visibility_layers::/)'`, `cargo nextest run -p planora-project -E 'test(/^format41::/)'`.
- [ ] **Step 3: Umsetzen** (`FORMAT_VERSION = 41`, Kette in `convert.rs` um `needs_format_41` vor 40 ergänzen; Leseweg für 41).
- [ ] **Step 4: grün**, dazu alle Tests von `planora-project`.
- [ ] **Step 5: Commit** „TP 8 E3: Sperre und Isolierung im Dokument (Format 41)“.

### Task 3: Isolieren, Isolierung aufheben, Alle anzeigen

**Files:**
- Create: `crates/planora-app/src/isolate.rs`
- Modify: `crates/planora-app/src/state.rs` (`is_body_hidden`, `is_feature_hidden`, `is_origin_plane_shown`, `set_body_hidden`, `set_feature_hidden`, Gruppenaugen), `crates/planora-app/src/browser.rs` (Kontextmenü Körper), `crates/planora-app/src/commands.rs`
- Test: `crates/planora-app/tests/isolate.rs`

**Interfaces:**
- Consumes: `Visibility::isolation` (Task 2), Aktionen `Isolate`, `Unisolate`, `ShowAll` (Task 1).
- Produces (auf `AppState`):
  - `pub fn isolate(&mut self, bodies: &[usize])` – ein Rückgängig-Schritt; versteckt alle anderen
    Körper, Skizzen, Skizzengruppen, Konstruktionsobjekte, Leinwände, Grundebenen über die Schicht.
  - `pub fn unisolate(&mut self)`, `pub fn show_all(&mut self)` (Spec §8).
  - `pub fn is_isolated(&self, j: usize) -> bool`, `pub fn isolation_active(&self) -> bool`.
  - `is_body_hidden(j)` = bisher **oder** (Isolierung aktiv **und** Körper in `hidden_bodies`)
    **und nicht** isoliert; ein isolierter Körper gilt als sichtbar, auch wenn sein Auge oder der
    Ordner aus ist. Entsprechend für Features, Gruppen, Grundebenen.
  - Auge während der Isolierung: an einem versteckten Objekt → aus der Schicht nehmen und eigenes
    Auge an; am isolierten Körper → aus `isolated` nehmen und eigenes Auge aus.
  - Neue Körper/Features stehen nicht in der Schicht, sind also sichtbar.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn isolate_hides_others_and_shows_isolated_with_own_eye_off() {}
#[test] fn new_body_visible_while_isolated() {}
#[test] fn unisolate_restores_previously_hidden() { /* B war aus, A isolieren, aufheben: B aus, C an */ }
#[test] fn eye_click_on_hidden_leaves_layer() {}
#[test] fn show_all_ends_isolation_and_turns_on_bodies_and_folder() { /* Skizzen behalten eigenes Auge */ }
#[test] fn isolate_is_one_undo_step() { /* isolate; undo: isolation None, Augen wie vorher */ }
#[test] fn isolate_save_load_unisolate_keeps_sheet_ids() { /* Review Focus 2 */ }
#[test] fn browser_menu_shows_unisolate_on_isolated_body() { /* Texte des Kontextmenüs */ }
```

- [ ] **Step 2: fehlschlagen lassen** (`-E 'test(/^isolate::/)'`).
- [ ] **Step 3: Umsetzen**; Kontextmenü der Körperzeile im Browser bekommt „Isolieren“/„Isolierung aufheben“ wie Fusion hinter „Ein-/Ausblenden“.
- [ ] **Step 4: grün**, dazu `browser`- und `visibility`-Tests der App.
- [ ] **Step 5: Commit** „TP 8 E3: Isolieren“.

### Task 4: Auswählbar/Nicht auswählbar

**Files:**
- Modify: `crates/planora-app/src/state.rs` (`pick_with_in`), `crates/planora-app/src/window_select.rs` (`find`), Malen-Auswahl in `select_drag.rs`, `crates/planora-app/src/browser.rs` (Menü, Sperrzeichen am Symbol), `crates/planora-app/src/icons.rs`, `commands.rs`
- Test: `crates/planora-app/tests/selectable.rs`

**Interfaces:**
- Consumes: `Visibility::locked` (Task 2), Aktion `ToggleSelectable`.
- Produces:
  - `AppState::is_pick_locked(&self, p: &Pick) -> bool`: Körper samt Flächen, Kanten, Ecken über
    `locked.bodies`; Skizzenkurven/-punkte, Ebenen, Achsen, Punkte über `locked.features`; Leinwand
    über deren `selectable`; Grundebenen nie.
  - `AppState::toggle_selectable(&mut self, targets: &[Pick])` – ein Rückgängig-Schritt; Fläche oder
    Kante → ihr Körper; Leinwand schaltet `selectable` (ein Schritt wie bisher).
  - Treffer: `pick_with_in` überspringt gesperrte Treffer und liefert den nächsten dahinter;
    Wahlfelder der Fenster ebenso; Browser, Auswahlsätze und Wahl im Browser bleiben möglich.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn locked_body_click_goes_through_to_body_behind() {}
#[test] fn locked_body_not_in_window_or_paint_selection() {}
#[test] fn locked_body_selectable_from_browser_and_set() {}
#[test] fn face_toggle_locks_its_body() {}
#[test] fn browser_shows_lock_mark() { /* Zeile des gesperrten Körpers trägt das Sperrzeichen */ }
#[test] fn canvas_toggle_uses_its_own_flag() { /* kein Eintrag in locked */ }
#[test] fn toggle_is_one_undo_step() {}
#[test] fn locked_body_not_offered_in_dialog_pick_field() { /* Verrunden-Kanten-Feld */ }
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün (`-E 'test(/^selectable::/)'`).
- [ ] **Step 5: Commit** „TP 8 E3: Auswahlsperre“.

### Task 5: Befehlsbox S

**Files:**
- Create: `crates/planora-app/src/command_box.rs` (Zustand, Suche, Anzeige)
- Modify: `crates/planora-project/src/config.rs` (Felder `verknuepfungen_modell`, `verknuepfungen_skizze`: `Option<Vec<String>>`, nur geschrieben wenn abweichend), `keymap/defaults.rs` (S → `CommandBox`, `ShowShortcuts` ohne S), `app.rs` (Anzeige je Bild), `de.ftl`, `en.ftl`
- Test: `crates/planora-app/tests/command_box.rs`

**Interfaces:**
- Consumes: `command_catalog::{entry, availability, searchable}`, `run_action_from(.., Origin::Menu)`.
- Produces:
  - `pub fn search(query: &str, area: Area, ws: &Workspace) -> Vec<Hit>`;
    `pub struct Hit { pub action: HitAction, pub label: String, pub enabled: Result<(), String> }`;
    `pub enum HitAction { App(Action), Plugin(PluginCommandId) }`.
    Ordnung: (verfügbar vor grau), dann Name beginnt mit Anfrage, Wortanfang, Teilwort; darin nach
    Name; höchstens 12; alle Wörter der Anfrage müssen vorkommen; ohne Groß-/Kleinschreibung.
  - `pub fn pins(cfg: &Config, area: Area) -> Vec<HitAction>`; Vorgaben Modell `[ExtrudeSketch,
    Fillet]`, Skizze `[SketchLine, Rechteck mit zwei Punkten, Kreis Mittelpunkt-Durchmesser]`;
    unbekannte Namen werden übersprungen und beim Schreiben behalten.
  - `pub fn pin(cfg: &mut Config, area: Area, a: HitAction)`, `pub fn unpin(...)`.
  - `AppState::command_box: Option<CommandBox>` – öffnet am Zeiger; nicht bei laufendem Befehl
    (Task 7 `running_command`) oder tippendem Feld; schließt bei Esc, Klick daneben, S mit leerem
    Feld, Tabwechsel.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn search_prefix_before_word_before_substring() { /* "ex": Extrusion vor … "Text…"-Treffern mit Teilwort */ }
#[test] fn search_all_words_case_insensitive() { /* "SKIZZE fert" findet „Skizze fertig stellen“ */ }
#[test] fn search_caps_at_12_and_grey_last() {}
#[test] fn default_pins_model_and_sketch() {}
#[test] fn pin_survives_config_round_trip() {}
#[test] fn unknown_pin_skipped_but_kept() { /* Review Focus 4 */ }
#[test] fn s_opens_box_and_shortcuts_lose_s() { /* Vorgabe; eigene Belegung von S bleibt (Konfiguration mit S → ShowShortcuts) */ }
#[test] fn config_without_pins_written_unchanged() { /* config.json bytegleich */ }
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün. Anzeige: Titel, Symbolreihe mit Tooltips,
  Suchfeld mit Fokus, Trefferliste mit Symbol und Kürzel, Pfeiltasten, Enter; Pfeil am Treffer und
  Rechtsklick auf Symbol öffnen Anheften/Lösen.
- [ ] **Step 5: Commit** „TP 8 E3: Befehlsbox“.

### Task 6: Rad und Geste als reine Logik

**Files:**
- Create: `crates/planora-app/src/marking_menu/mod.rs`, `marking_menu/wheel.rs`, `marking_menu/gesture.rs`
- Test: `crates/planora-app/tests/marking_wheel.rs`

**Interfaces:**
- Produces:
  - `pub enum Dir { N, NE, E, SE, S, SW, W, NW }`; `pub fn dir_of(v: Vec2) -> Option<Dir>`
    (`None` unter `GESTURE_MIN_PX = 24.0`; Bildschirm-y nach unten).
  - `pub enum Wheel { Main, Sketch }`; `pub enum Slot { Repeat, PressPull, Redo, Hole, SketchMenu,
    MoveCopy, Undo, Delete, Ok, Cancel, FinishSketch, Rectangle, Spline, Project, Line, Offset,
    Dimension, Circle }`
  - `pub fn slot(wheel: Wheel, d: Dir, running: bool) -> Slot` nach Spec §5.2/§5.3 (bei `running`
    E = `Ok`, W = `Cancel`).
  - `pub fn slot_action(slot: Slot, in_sketch: bool) -> Option<Action>`.
  - `pub struct Gesture` mit `pub fn new(start: Pos2, t: f64) -> Gesture`,
    `pub fn update(&mut self, p: Pos2, t: f64)`, `pub fn release(&mut self, p: Pos2, t: f64) ->
    GestureEnd`, `pub fn wheel_visible(&self, t: f64) -> bool` (ab `HOLD_SECS = 0.25`),
    `pub fn wheel(&self) -> Wheel`. Erreicht der Zug S im Hauptrad, wechselt er ins Skizzenrad mit
    neuem Ursprung an dieser Stelle.
  - `pub enum GestureEnd { Click, Chose(Wheel, Dir), Nothing }`.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn eight_directions() { assert_eq!(dir_of(vec2(0.0,-30.0)), Some(Dir::N)); assert_eq!(dir_of(vec2(30.0,30.0)), Some(Dir::SE)); /* alle acht */ }
#[test] fn under_24px_is_click() { assert_eq!(dir_of(vec2(23.0,0.0)), None); }
#[test] fn main_wheel_layout() { assert_eq!(slot(Wheel::Main, Dir::NW, false), Slot::Delete); /* alle acht */ }
#[test] fn running_swaps_ok_cancel() { assert_eq!(slot(Wheel::Main, Dir::E, true), Slot::Ok); assert_eq!(slot(Wheel::Main, Dir::W, true), Slot::Cancel); }
#[test] fn sketch_wheel_layout() { assert_eq!(slot(Wheel::Sketch, Dir::S, false), Slot::Line); /* alle acht */ }
#[test] fn straight_down_is_line() { /* Zug 0,0 → 0,40 → 0,80, loslassen */ }
#[test] fn down_then_left_is_offset() { /* 0,0 → 0,40 → -40,40 */ }
#[test] fn down_then_back_up_is_finish_sketch() {}
#[test] fn wheel_hidden_before_250ms() {}
#[test] fn quick_right_click_is_click() {}
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün (`-E 'test(/^marking_wheel::/)'`).
- [ ] **Step 5: Commit** „TP 8 E3: Rad und Geste (Logik)“.

### Task 7: Laufender Befehl, OK und Abbrechen von außen

**Files:**
- Create: `crates/planora-app/src/running_command.rs`
- Modify: `crates/planora-app/src/dialog.rs` (`escape_pressed`, neues `ok_requested`), `surface_project_dialog.rs::keys`, die Fensterfunktionen aller Befehlsfenster (Features, Konstruktion, Einfügen, Messen, Schnittanalyse, Auswahlwerkzeuge), `sketch_state.rs` (Werkzeug: OK = Enter-Weg, Abbrechen = `cancel`), `nav_tool.rs`, Wahlmodi in `window_target.rs`
- Test: `crates/planora-app/tests/running_command.rs`

**Interfaces:**
- Produces:
  - `pub enum RunningKind { Window(egui::Id), PickMode, SketchTool, NavTool }`
  - `AppState::running_command(&self) -> Option<RunningCommand>`;
    `pub struct RunningCommand { pub kind: RunningKind, pub ok_ready: bool }` – das zuletzt
    begonnene; Material, Darstellung, Parameter, Eigenschaften, Einstellungen, Projekte,
    Ergebnislisten zählen nicht (Spec §5.2).
  - `AppState::request_confirm(&mut self, c: Confirm)`; `pub enum Confirm { Ok, Cancel }`; gilt ein
    Bild lang. `dialog::ok_requested(ui, id) -> bool` und `dialog::escape_pressed` lesen sie für das
    Fenster `id`; Werkzeuge und Wahlmodi lesen sie an ihrer Enter-/Esc-Stelle.
  - Jedes Befehlsfenster meldet sich beim Öffnen mit seiner Id und `ok_ready` je Bild
    (`AppState::note_window(id, ok_ready)`).

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn material_window_is_not_a_command() {}
#[test] fn last_opened_window_wins() { /* Messen offen, dann Verrunden: running = Verrunden */ }
#[test] fn ok_request_applies_extrude_like_enter() { /* ein Rückgängig-Schritt, Fenster zu */ }
#[test] fn cancel_request_leaves_nothing() {}
#[test] fn ok_not_ready_does_nothing() { /* Verrunden ohne Kante: ok_ready false; request Ok: Fenster bleibt, kein Schritt (Review Focus 5) */ }
#[test] fn every_command_window_reports() { /* Liste aller Dock-Schlüssel der Befehlsfenster aus detach::DIALOG_KEYS minus Ausnahmen: jedes Fenster, geöffnet, erscheint in running_command */ }
#[test] fn sketch_tool_cancel_request_ends_tool() {}
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: Laufender Befehl, OK/Abbrechen von außen“.

### Task 8: Liste des Markierungsmenüs

**Files:**
- Create: `crates/planora-app/src/marking_menu/list.rs`
- Modify: `crates/planora-app/src/viewport.rs` (die drei heutigen Kontextmenüs werden zu Listeneinträgen), `sketch_view.rs` (Kurvenmenü), `material_dialog.rs` (Einträge „entfernen“ als Listeneinträge)
- Test: `crates/planora-app/tests/marking_list.rs`

**Interfaces:**
- Consumes: Katalog (Task 1), `running_command` (Task 7), Isolieren/Sperre (Task 3, 4).
- Produces:
  - `pub enum ListItem { Action(Action), Custom(CustomItem), Separator }`;
    `CustomItem` für die heutigen Sondereinträge (Material entfernen, Darstellung entfernen, Maße
    anzeigen, Leinwandmenü) mit Text und Ausführung.
  - `pub fn list_for(state: &AppState, in_sketch: bool) -> Vec<ListItem>` nach Spec §5.5: Ziel ist
    das zuletzt gewählte Element; nichts gewählt → Zeile „nichts gewählt“; mehrere Arten → nur
    gemeinsame Einträge; laufender Befehl → nur OK, Abbrechen; Pins aus Task 5 am Ende von „nichts
    gewählt“.
  - `pub fn select_under_pointer(state: &mut AppState, pick: Option<Pick>)` (Spec §5.1: nicht
    gewähltes Ziel ersetzt die Auswahl, gewähltes behält sie, leer behält sie; bei laufendem Befehl
    nichts).

- [ ] **Step 1: Tests schreiben** – je eine Zeile der Tabelle §5.5 als Test mit erwarteter Liste in
  Reihenfolge (Namen der Aktionen), dazu:

```rust
#[test] fn empty_space_keeps_selection_and_its_list() { /* Körper gewählt, Rechtsklick leer: Körperliste */ }
#[test] fn mixed_kinds_only_common_entries() { /* Fläche + Kante: OK, Abbrechen, Auswahlsatz, Ein-/Ausblenden, Auswählbar, Suchen */ }
#[test] fn existing_body_menu_entries_kept() { /* Material entfernen erscheint, wenn der Körper Material hat */ }
#[test] fn running_command_only_ok_cancel() {}
#[test] fn right_click_during_command_keeps_selection_and_fields() {}
#[test] fn origin_plane_row_without_edit_lock_timeline() {}
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: Liste des Markierungsmenüs“.

### Task 9: Rad in der Ansicht, Rechtsklick umstellen

**Files:**
- Create: `crates/planora-app/src/marking_menu/view.rs` (egui-Zeichnung, Eingabe)
- Modify: `viewport.rs` (970, 1305, 1455), `sketch_view.rs` (2728, 2847, 3243–3331, 3506), `sketch_triad.rs:725`, `nav_tool.rs:331`, `insert/calibrate.rs:372`, `select_drag.rs` (Abbruch des Linkszugs bleibt), `icons.rs`
- Test: `crates/planora-app/tests/marking_view.rs`

**Interfaces:**
- Consumes: Tasks 6–8.
- Produces: `AppState::marking: Option<MarkingMenu>`; `pub fn input(ui, response, rect, state)` vor
  den Werkzeugen aufgerufen. Rechtsklick ohne Zug öffnet Rad + Liste; Rechtszug nach Task 6
  ausführen, ohne die Auswahl zu ändern; grauer Platz → Grund in der Statuszeile. Ausführung:
  `Slot::Ok/Cancel` → `request_confirm`, Repeat → `RepeatLast`/`SketchRepeatLast`, sonst
  `run_action_from(.., Origin::Menu)`. Ohne offene Skizze: Zeichenbefehle über
  `start_create_sketch`, danach Werkzeug. Randlage: Rad und Liste ganz in `rect`. Liegt
  `ViewPan`/`ViewOrbit` auf der rechten Taste, kein Zug-Menü.
  Linkszug läuft (`drag_select`, Griffe, Punkte ziehen) → Rechtsklick bricht nur den Zug ab.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn right_click_opens_wheel_instead_of_cancel() { /* je Stelle: Skizzenlinie halb gezeichnet, Wahlmodus, Orbit-Werkzeug, Kalibrieren, Triade: nach Rechtsklick marking.is_some(), Werkzeug läuft */ }
#[test] fn drag_left_cancels_tool() { /* Rechtszug nach links in Skizzenlinie: Werkzeug abgebrochen, kein Schritt */ }
#[test] fn left_drag_plus_right_only_aborts_drag() { /* Review Focus 3 */ }
#[test] fn drag_delete_without_selection_does_nothing() { /* Körper unter Zeiger, Auswahl leer, Zug NW: kein Schritt, Körper da (Review Focus 1) */ }
#[test] fn drag_delete_with_selection_deletes_selection_only() {}
#[test] fn wheel_stays_inside_view_at_edge() {}
#[test] fn grey_slot_reports_reason_in_status() { /* Zug NE (Drücken/Ziehen): Statuszeile = Grund */ }
#[test] fn tab_change_or_new_window_closes_wheel_and_box() {}
#[test] fn target_vanishes_closes_menu() { /* Menü offen auf Körper, Strg+Z entfernt ihn: Menü zu */ }
#[test] fn read_only_version_changing_entries_grey() {}
#[test] fn esc_and_outside_click_close_without_change() {}
#[test] fn right_button_bound_to_orbit_no_gesture() {}
#[test] fn sketch_line_from_model_starts_plane_pick() {}
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün; dazu alle Tests von `sketch_view`, `select_drag`, `nav_tool`.
- [ ] **Step 5: Commit** „TP 8 E3: Markierungsmenü in der Ansicht“.

### Task 10: Auswahl invertieren und Auswahl nach Größe

**Files:**
- Create: `crates/planora-app/src/select_tools.rs`
- Modify: `app.rs::select_menu` (Untermenü „Auswahlwerkzeuge“ hinter „Freihand/Malen“), `detach::DIALOG_KEYS` (`"select-by-size"`)
- Test: `crates/planora-app/tests/select_tools.rs`

**Interfaces:**
- Produces:
  - `pub fn invert(state: &mut AppState)` – Spec §7: Art des zuletzt gewählten Elements; leer →
    alles Sichtbare; Filter, Priorität, Sperre und Sichtbarkeit gelten.
  - `pub fn body_size(state: &AppState, j: usize) -> f64` (Diagonale des achsparallelen Hüllquaders).
  - `pub struct SizeDialog { min: f64, max: f64 }`; Vorgabe `0..=größte/2`, Grenzen inklusiv,
    Treffer live gewählt; Abbrechen stellt die alte Auswahl her.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn invert_face_gives_other_faces() { /* Quader, 1 Fläche: 5 andere, keine Kanten */ }
#[test] fn invert_edge_gives_other_edges() { /* 11 */ }
#[test] fn invert_body_skips_hidden_and_locked() {}
#[test] fn invert_empty_selects_all_visible() {}
#[test] fn invert_mixed_keeps_last_kind() {}
#[test] fn size_defaults_and_inclusive_bounds() { /* Würfel 10, 20, 40: max = d(40)/2; Würfel mit d genau = max gewählt */ }
#[test] fn size_cancel_restores_selection() {}
#[test] fn select_tools_no_undo_step() {}
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: Auswahl invertieren und nach Größe“.

### Task 11: Nach Name wählen

**Files:**
- Modify: `select_tools.rs` (Fenster), `detach::DIALOG_KEYS` (`"select-by-name"`), `history_bar/model.rs::find_in_browser` (aufklappen)
- Test: `crates/planora-app/tests/select_tools.rs`

**Interfaces:**
- Produces: `pub fn by_name(state: &AppState, text: &str) -> Vec<Pick>` (Körper, Teilwort, ohne
  Groß-/Kleinschreibung, nur sichtbare und nicht gesperrte). Fenster: Feld „Name“, Haken „Körper“
  (an, Abweichung in `offene-punkte.md`), „Suchen“ erst mit Text, „Ausgewählte Elemente“ mit Anzahl,
  Enter sucht und bestätigt, OK gesperrt bei 0.

- [ ] **Step 1: Tests** `by_name_substring_case_insensitive` („plat“ findet „Platte groß“ und „Platte klein“), `by_name_skips_hidden_and_locked`, `enter_searches_and_confirms`, `zero_hits_ok_disabled`, `hits_expand_browser`.
- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: Nach Name wählen“.

### Task 12: Nach Begrenzung auswählen

**Files:**
- Create: `crates/planora-app/src/select_boundary.rs` (Fenster, Vorschau, Griffe), `crates/planora-mesh/src/inside.rs` (Form gegen Dreiecke)
- Modify: `detach::DIALOG_KEYS` (`"select-by-boundary"`), Zeichnung der Vorschau über `ViewportCallback::strokes`
- Test: `crates/planora-mesh/tests/inside.rs`, `crates/planora-app/tests/select_boundary.rs`

**Interfaces:**
- Produces:
  - `pub enum BoundShape { Box { half: DVec3 }, Cylinder { radius: f64, half_len: f64 }, Sphere { radius: f64 } }` (Zylinderachse X)
  - `pub fn classify(mesh: &planora_mesh::Mesh, center: DVec3, shape: &BoundShape) -> Inside` mit
    `pub enum Inside { Fully, Partly, Outside }` (Dreiecke gegen Form: alle Ecken innen = Fully;
    Schnitt einer Kante oder Fläche mit dem Rand = Partly).
  - Treffer: Innere = Fully (mit „Geschnitten“ auch Partly); Äußere = Outside (mit „Geschnitten“
    auch Partly). Schwerpunktkörper zählt immer mit. Vorgabemaße = Hüllquader des Schwerpunktkörpers.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn box_inside_partly_outside() { /* Würfel 1 an 0, 5, 20 gegen Quader half 6 */ }
#[test] fn cylinder_axis_x() {}
#[test] fn sphere_partial_counts_only_with_cut() {}
#[test] fn defaults_from_center_body_bbox() {}
#[test] fn outer_mode_selects_outside() {}
#[test] fn center_body_always_selected() {}
#[test] fn handle_drag_changes_size_and_hits_live() {}
```

- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: Nach Begrenzung auswählen“.

### Task 13: Anfangsknoten und Umgrenzung

**Files:**
- Create: `crates/planora-app/src/select_seed.rs`
- Modify: `detach::DIALOG_KEYS` (`"select-seed-boundary"`), `selection_sets.rs` (Satz aus Ergebnis)
- Test: `crates/planora-app/tests/select_seed.rs`

**Interfaces:**
- Produces: `pub fn flood(body: &Body, seed: FaceRef, boundary_edges: &[EdgeRef], boundary_faces:
  &[FaceRef]) -> Vec<FaceRef>` (Flächen über gemeinsame Kanten erreichbar, ohne Umgrenzungskante zu
  überschreiten oder Umgrenzungsfläche zu betreten; Ausgangsfläche immer dabei). Fenster: Felder
  „Umgrenzung“, „Ausgangsfläche“, Knopf „Aktualisieren“, OK legt einen Auswahlsatz an (ein
  Rückgängig-Schritt), Abbrechen nichts.

- [ ] **Step 1: Tests** `flood_stops_at_boundary_faces` (Quader mit Nut: Boden als Umgrenzung, Ausgangsfläche Seitenwand der Nut → nur Nutwände), `flood_stops_at_boundary_edges`, `flood_without_boundary_is_whole_body`, `ok_creates_one_selection_set_one_undo_step`, `cancel_leaves_nothing`.
- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: Anfangsknoten und Umgrenzung“.

### Task 14: In Fenster suchen, Menüeinträge

**Files:**
- Modify: `commands.rs` (`FindInWindow`, `FindInBrowser`, `FindInTimeline` für Auswahl, Browserzeile, Zeitleistenschritt), `browser.rs`, `history_bar/view.rs` (Einträge fehlen bisher an Körpern, Ebenen, Skizzen), `app.rs::select_menu`
- Test: `crates/planora-app/tests/find_in.rs`

**Interfaces:**
- Produces: `AppState::find_in_window(&mut self, picks: &[Pick])` – passt das aktive Ansichtsfenster
  auf die Hülle der Ziele ein (wie „Einpassen“, nur für die Ziele) und wählt sie; ausgeblendete
  Ziele bleiben ausgeblendet und werden trotzdem eingepasst.

- [ ] **Step 1: Tests** `find_in_window_fits_and_selects`, `find_in_window_from_browser_row`, `find_in_timeline_from_body`, `menus_offer_find_entries` (Texte der Kontextmenüs von Körper, Skizze, Ebene im Browser und Schritt in der Zeitleiste).
- [ ] **Step 2–4:** fehlschlagen, umsetzen, grün.
- [ ] **Step 5: Commit** „TP 8 E3: In Fenster suchen und Menüeinträge“.

### Task 15: Messtests

**Files:**
- Create: `crates/planora-app/tests/bedienung_timing.rs` (`#[ignore]`, Release), `crates/planora-mesh/tests/inside_timing.rs`

- [ ] **Step 1:** `wheel_and_box_open_under_16ms` (Dokument mit 1000 Features: `list_for` + Box-Aufbau < 16 ms), `search_all_commands_under_1ms`, `boundary_200_bodies_1m_tris_under_100ms`.
- [ ] **Step 2:** `cargo nextest run --release -p planora-app -E 'test(/^bedienung_timing::/)' --run-ignored only` grün; ebenso `planora-mesh`.
- [ ] **Step 3: Commit** „TP 8 E3: Messtests“.

### Task 16: Doku und Abschluss

**Files:**
- Modify: `docs/funktionen.md`, `docs/superpowers/offene-punkte.md` (Abweichungen: Haken „Komponenten“ fehlt, graue Plätze Drücken/Ziehen, Bohrung, Verschieben/Kopieren; einzelne Profile; [Abgleich]-Stellen), `CLAUDE.md` (Architekturzeile: Katalog, Markierungsmenü, Befehlsbox)

- [ ] **Step 1:** Texte schreiben.
- [ ] **Step 2:** `powershell -File tools\pruefung.ps1` im Hintergrund, dann `-Linux`; beide GRUEN; WSL aufräumen.
- [ ] **Step 3: Commit** „TP 8 E3: Doku“.
