//! Befehl „Bohrung“ (TP 11, Task 13): Taste H, Menü „Erzeugen“, Befehlsfeld, Markierungsmenü und
//! „Wiederholen Bohrung“; grau mit Grund bei offener Skizze, in der Zeichnung und in alten
//! Versionen; umbelegbar, und eine eigene Belegung von H bleibt.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::{self, CreateKind, PlanoraApp};
use planora_app::command_catalog::{availability, entry};
use planora_app::commands::{self, Origin};
use planora_app::create_dialog::CreateDialog;
use planora_app::icons::{FeatureIcon, IconSource};
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, SetResult, shortcut_hint};
use planora_app::marking_menu::{Slot, view, wheel::slot_action};
use planora_app::properties::position_label;
use planora_app::state::*;
use planora_app::viewport;
use planora_app::workspace::*;
use planora_drawing::{Paper, Projection, Sheet};
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_i18n::{english, t, tr, with_lang};
use planora_math::{DVec2, DVec3, Tolerance};
use planora_project::config::Config;
use planora_project::library::Library;
use std::collections::BTreeMap;

const SIZE: Vec2 = vec2(1920.0, 1080.0);

// ---- Hilfen ---------------------------------------------------------------------------------

fn chord(key: Key) -> KeyChord {
    KeyChord {
        key,
        ctrl: false,
        shift: false,
        alt: false,
    }
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
        };
        rig.settle();
        rig
    }

    fn ws(&mut self) -> &mut Workspace {
        self.app.ws_mut()
    }

    fn tab(&mut self) -> &mut DocTab {
        self.ws().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<common::Seen> {
        self.time += 0.2;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
        seen
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn press(&mut self, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
        self.settle();
    }

    fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            }]);
        }
        self.settle();
    }

    fn hole_open(&mut self) -> bool {
        matches!(self.tab().dialog, Some(CreateDialog::Hole(_)))
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    /// Setzt die Bohrung auf die Oberseite des Quaders `q` und legt sie mit Eingabe an.
    fn finish(&mut self, q: FeatureId) {
        let at = top_center(self.st(), q);
        let Some(CreateDialog::Hole(form)) = self.tab().dialog.as_mut() else {
            panic!("Fenster „Bohrung“ ist nicht offen");
        };
        form.set_placement(at);
        self.settle();
        self.press(Key::Enter);
        assert!(!self.hole_open(), "Eingabe legt an und schließt");
    }
}

fn ws() -> Workspace {
    let root = common::temp_root("planora-hole-command");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Ein Quader 60×60×40.
fn box_ws() -> (Workspace, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::new(60.0, 60.0, 40.0)).unwrap();
    let q = s.document.features()[0].id;
    s.set_selection(None);
    s.selected_feature = None;
    s.selected_body = None;
    w.observe_history(false);
    (w, q)
}

fn open_sketch(w: &mut Workspace) {
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
}

fn open_drawing(w: &mut Workspace) {
    let s = &mut w.active_tab_mut().state;
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let d = s
        .document
        .add_drawing("Blatt 1", sheet, Projection::First)
        .unwrap();
    s.drawing_ui.open(d);
}

fn top_center(s: &AppState, feature: FeatureId) -> HolePlacement {
    let solid = s.document.body(BodyRef { feature, index: 0 }).unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|p| p.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    HolePlacement::AtPoint {
        plane: PlaneBase::Face(FaceRef::from_face(solid, top, &Tolerance::default()).unwrap()),
        point: HolePoint::Free(DVec2::ZERO),
        edges: Vec::new(),
    }
}

fn keys(id: &str, key: &str) -> (Keymap, Vec<String>) {
    Keymap::from_overrides(&BTreeMap::from([(id.to_string(), vec![key.to_string()])]))
}

// ---- Taste ----------------------------------------------------------------------------------

#[test]
fn h_opens_the_window_and_esc_leaves_nothing() {
    assert_eq!(
        Keymap::defaults().bindings(Action::Hole),
        [Binding::Key(chord(Key::H))]
    );
    assert_eq!(Action::Hole.area(), Area::Model);
    let (w, _) = box_ws();
    let mut rig = Rig::new(w);
    let steps = rig.steps();
    // Nichts gewählt: Das Fenster öffnet trotzdem.
    rig.press(Key::H);
    assert!(rig.hole_open());
    rig.press(Key::Escape);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.steps(), steps);
}

/// Die Felder der Eigenschaften gehören zu keinem Fenster: Nur der Schutz beim Tippen
/// (`viewport::typing`) hält H dort zurück.
fn h_goes_to_the_field(number: bool) {
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    rig.st().selected_feature = Some(q);
    rig.st().selected_body = Some(0);
    rig.settle();
    let seen = rig.frame(vec![]);
    let head = seen
        .iter()
        .find(|s| s.text == position_label())
        .unwrap_or_else(|| panic!("Eigenschaften fehlen: {}", common::join(&seen)))
        .rect;
    let name = rig.st().document.feature(q).unwrap().name.clone();
    let at = seen
        .iter()
        .filter(|s| (s.rect.left() - head.left()).abs() < 120.0)
        .find(|s| {
            if number {
                s.rect.top() >= head.bottom() && s.text.starts_with(|c: char| c.is_numeric())
            } else {
                s.text == name
            }
        })
        .unwrap_or_else(|| panic!("Feld fehlt: {}", common::join(&seen)))
        .rect
        .center();
    rig.click(at);
    assert!(
        viewport::typing(&rig.ctx),
        "Zahl {number}: Feld hat den Fokus"
    );
    rig.press(Key::H);
    assert!(!rig.hole_open(), "Zahl {number}: H gehört dem Feld");
}

#[test]
fn h_types_into_a_focused_text_field() {
    // Name des Quaders.
    h_goes_to_the_field(false);
}

#[test]
fn h_does_nothing_in_a_focused_number_field() {
    // Lage des Quaders.
    h_goes_to_the_field(true);
}

#[test]
fn h_can_be_moved_to_another_key() {
    let (w, _) = box_ws();
    let mut rig = Rig::new(w);
    let mut km = Keymap::defaults();
    assert_eq!(
        km.set(Action::Hole, 0, Binding::Key(chord(Key::J))),
        SetResult::Ok
    );
    rig.ws().keymap = km;
    rig.press(Key::H);
    assert!(!rig.hole_open(), "H ist frei");
    rig.press(Key::J);
    assert!(rig.hole_open());
}

#[test]
fn a_users_own_h_binding_stays_and_the_settings_report_it() {
    let (km, notes) = keys("modell.verrunden", "H");
    assert_eq!(km.bindings(Action::Fillet), [Binding::Key(chord(Key::H))]);
    assert!(km.bindings(Action::Hole).is_empty(), "„Bohrung“ ohne Taste");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains('H') && notes[0].contains("Bohrung"),
        "{notes:?}"
    );
    // Zurückholen meldet den Konflikt mit dem anderen Befehl.
    let mut km = km;
    assert_eq!(
        km.set(Action::Hole, 0, Binding::Key(chord(Key::H))),
        SetResult::Conflict(Action::Fillet)
    );
}

/// Ein H, das der Nutzer vor TP 11 einem Plug-in-Befehl gegeben hat, bleibt dort (wie F6 beim
/// Einpassen): geladen vor dem Anmelden des Plug-ins, mit Hinweis, die Datei bleibt gleich.
#[test]
fn a_saved_plugin_binding_of_h_stays_with_the_plugin() {
    const CMD: &str = "firma.werkzeug.eins";
    let h = Binding::Key(chord(Key::H));
    let (mut km, notes) = keys(CMD, "H");
    let stored = km.to_overrides();
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(km.bindings(Action::Hole), [h], "ohne das Plug-in gilt H");
    km.set_plugin_commands(&[(CMD.into(), None)]);
    assert_eq!(km.plugin_bindings(CMD), [h]);
    assert!(km.bindings(Action::Hole).is_empty());
    let notes = km.parked_notes_with(|_| "Rechteck".into());
    assert_eq!(notes.len(), 1, "{notes:?}");
    for part in ["„H“", "„Bohrung“", "„Rechteck“"] {
        assert!(notes[0].contains(part), "{part}: {notes:?}");
    }
    assert_eq!(km.to_overrides(), stored, "die Datei bleibt gleich");
    // Ohne das Plug-in gehört H wieder der Bohrung.
    km.set_plugin_commands(&[]);
    assert_eq!(km.bindings(Action::Hole), [h]);
    assert!(km.parked_notes().is_empty());
}

/// Die Vorgabe H geht dem bloßen Vorschlag eines Plug-ins vor. Der entfallene Vorschlag steht als Hinweis in den Einstellungen, bis der
/// Nutzer über den Befehl entschieden hat.
#[test]
fn a_plugin_that_only_suggests_h_loses_it_with_a_note() {
    const CMD: &str = "firma.werkzeug.eins";
    let h = Binding::Key(chord(Key::H));
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&[(CMD.into(), Some(h))]);
    assert_eq!(km.bindings(Action::Hole), [h]);
    assert!(km.plugin_bindings(CMD).is_empty());
    let notes = km.parked_notes_with(|_| "Rechteck".into());
    assert_eq!(notes.len(), 1, "{notes:?}");
    for part in ["„H“", "„Bohrung“", "„Rechteck“"] {
        assert!(notes[0].contains(part), "{part}: {notes:?}");
    }
    assert!(km.to_overrides().is_empty());
    km.set_plugin(CMD, 0, Binding::Key(chord(Key::J))).unwrap();
    assert!(km.parked_notes().is_empty(), "selbst belegt: kein Hinweis");
}

#[test]
fn h_in_the_sketch_keeps_its_own_command() {
    // Skizze und Modell sind getrennte Bereiche: beide behalten H, ohne Hinweis.
    let (km, notes) = keys("skizze.blick_auf", "H");
    assert!(notes.is_empty(), "{notes:?}");
    let h = chord(Key::H);
    assert_eq!(
        km.action_for_key(Area::Sketch, &h),
        Some(Action::SketchLookAt)
    );
    assert_eq!(km.action_for_key(Area::Model, &h), Some(Action::Hole));
}

// ---- Grau mit Grund -------------------------------------------------------------------------

#[test]
fn hole_is_grey_with_a_reason_and_h_does_nothing() {
    type Prepare = fn(&mut Workspace);
    let cases: [(&str, Prepare, &str); 3] = [
        ("Skizze offen", open_sketch, "state-sketch-open-lock"),
        ("Zeichnung", open_drawing, "catalog-not-in-drawing"),
        (
            "alte Version",
            |w| w.active_tab_mut().read_only = true,
            "shell-old-version-readonly",
        ),
    ];
    for (name, prepare, why) in cases {
        let (mut w, _) = box_ws();
        assert_eq!(availability(&w, Action::Hole), Ok(()), "{name}");
        prepare(&mut w);
        w.observe_history(false);
        assert_eq!(availability(&w, Action::Hole), Err(t(why)), "{name}");
        let mut rig = Rig::new(w);
        let (steps, n) = (rig.steps(), rig.st().document.features().len());
        let sketch = rig.st().sketch_session.is_some();
        rig.press(Key::H);
        commands::run_action_from(rig.ws(), Action::Hole, Origin::Menu);
        rig.settle();
        assert!(rig.tab().dialog.is_none(), "{name}");
        assert_eq!(rig.st().sketch_request, None, "{name}");
        assert_eq!(rig.st().sketch_session.is_some(), sketch, "{name}");
        assert_eq!(rig.steps(), steps, "{name}");
        assert_eq!(rig.st().document.features().len(), n, "{name}");
    }
}

// ---- Menü, Befehlsfeld, Markierungsmenü -----------------------------------------------------

#[test]
fn the_create_menu_has_hole_right_after_revolve() {
    let at = |k| CreateKind::ALL.iter().position(|x| *x == k).unwrap();
    assert_eq!(at(CreateKind::Hole), at(CreateKind::Revolution) + 1);
    assert_eq!(CreateKind::Hole.label(), "Bohrung …");
    with_lang(&english(), || {
        assert_eq!(CreateKind::Hole.label(), "Hole …");
    });
    assert_eq!(CreateKind::Hole.action(), Some(Action::Hole));
    assert_eq!(shortcut_hint(&Keymap::defaults(), Action::Hole), "H");
    assert_eq!(
        entry(Action::Hole).unwrap().icon,
        IconSource::Feature(FeatureIcon::Hole)
    );
    let (mut w, _) = box_ws();
    assert_eq!(app::create_blocked(&w, CreateKind::Hole), None);
    // Die gezeichneten Einträge: „Bohrung …“ unter „Drehen …“.
    let ctx = egui::Context::default();
    PlanoraApp::setup_context(&ctx);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| app::create_menu(ui, &mut w));
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    let texts = common::join(&seen);
    let (turn, hole) = (texts.find("Drehen …"), texts.find("Bohrung …"));
    assert!(turn.is_some() && turn < hole, "{texts}");
}

#[test]
fn the_wheel_slot_is_active() {
    assert_eq!(slot_action(Slot::Hole, false), Some(Action::Hole));
    let (w, _) = box_ws();
    let mut rig = Rig::new(w);
    let pane = rig.st().panes().active().rect;
    view::open(rig.st(), pane.center(), pane);
    rig.settle();
    let m = rig.st().marking.clone().expect("Rad offen");
    assert_eq!(m.grey_reason(Slot::Hole), None);
    assert_eq!(m.grey_reason(Slot::PressPull), None);
    assert_eq!(m.grey_reason(Slot::MoveCopy), None);
    // Ohne Körper bleibt die Bohrung frei (wie im Menü); „Verschieben“ ist grau mit seinem Grund.
    let mut rig = Rig::new(ws());
    let pane = rig.st().panes().active().rect;
    view::open(rig.st(), pane.center(), pane);
    rig.settle();
    let m = rig.st().marking.clone().expect("Rad offen");
    assert_eq!(m.grey_reason(Slot::Hole), None);
    let no_body = tr!("move-no-body");
    assert_eq!(m.grey_reason(Slot::MoveCopy), Some(no_body.as_str()));
}

// ---- Wiederholen ----------------------------------------------------------------------------

#[test]
fn hole_is_remembered_and_can_be_repeated() {
    assert!(Action::Hole.repeatable());
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    // Abgebrochen: nichts gemerkt.
    rig.press(Key::H);
    rig.press(Key::Escape);
    assert_eq!(rig.ws().last_command.last(), None);
    // Angelegt: ein Rückgängig-Schritt, gemerkt.
    let steps = rig.steps();
    rig.press(Key::H);
    rig.finish(q);
    assert_eq!(rig.steps(), steps + 1);
    assert_eq!(rig.ws().last_command.last(), Some(Action::Hole));
    let pane = rig.st().panes().active().rect;
    view::open(rig.st(), pane.center(), pane);
    rig.settle();
    let m = rig.st().marking.take().expect("Rad offen");
    assert_eq!(view::slot_text(&m, Slot::Repeat), "Wiederholen Bohrung");
    commands::run_action_from(rig.ws(), Action::RepeatLast, Origin::Menu);
    rig.settle();
    assert!(rig.hole_open(), "Wiederholen öffnet das Fenster");
}

/// „Drehen …“ und „Extrudieren …“ aus dem Kontextmenü des Baums zählen wie der Menüeintrag.
#[test]
fn revolve_and_extrude_from_the_tree_are_remembered() {
    for (revolve, want) in [
        (true, Action::RevolveSketch),
        (false, Action::ExtrudeSketch),
    ] {
        let mut w = ws();
        let s = &mut w.active_tab_mut().state;
        let sk = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.open_sketch(sk).unwrap();
        let sketch = s.session_sketch_mut().unwrap().1;
        sketch
            .add_rectangle(DVec2::new(5.0, 0.0), DVec2::new(15.0, 10.0))
            .unwrap();
        // Hilfslinie: die Drehachse.
        let a = sketch.add_point(0.0, 0.0).unwrap();
        let b = sketch.add_point(0.0, 20.0).unwrap();
        let axis = sketch.add_line(a, b).unwrap();
        sketch.set_construction(axis, true).unwrap();
        s.close_sketch();
        w.observe_history(false);
        let mut rig = Rig::new(w);
        rig.st().request_sketch_dialog(if revolve {
            SketchRequest::Revolve(sk)
        } else {
            SketchRequest::Extrude(sk)
        });
        rig.settle();
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_none(), "{want:?}: angelegt");
        assert_eq!(rig.ws().last_command.last(), Some(want));
    }
}

// ---- Wechsel zu einem anderen Fenster, das in der Ansicht wählt ---------------------------------

/// Quader mit einer Skizze daneben (Rechteck und Achse), Fenster „Bohrung“ offen und gesetzt.
fn placed_beside_a_sketch() -> (Rig, FeatureId, FeatureId) {
    let (mut w, q) = box_ws();
    let s = &mut w.active_tab_mut().state;
    let xy = SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(xy).unwrap();
    s.open_sketch(sk).unwrap();
    let session = s.session_sketch_mut().unwrap().1;
    session
        .add_rectangle(DVec2::new(100.0, 0.0), DVec2::new(110.0, 10.0))
        .unwrap();
    let a = session.add_point(95.0, 0.0).unwrap();
    let b = session.add_point(95.0, 20.0).unwrap();
    let axis = session.add_line(a, b).unwrap();
    session.set_construction(axis, true).unwrap();
    s.close_sketch();
    s.set_selection(None);
    s.selected_feature = None;
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.press(Key::H);
    let at = top_center(rig.st(), q);
    let Some(CreateDialog::Hole(form)) = rig.tab().dialog.as_mut() else {
        panic!("Fenster „Bohrung“ ist nicht offen");
    };
    form.set_placement(at);
    rig.settle();
    assert!(rig.st().hole_grip.is_some() && rig.st().hole_pick.is_some());
    (rig, q, sk)
}

/// Bildpunkt auf der Oberseite des Quaders, den kein Fenster verdeckt.
fn on_top(rig: &mut Rig) -> Pos2 {
    let rect = rig.st().panes().active().rect;
    let (lo, hi) = rig.st().bodies[0].bounds;
    let size = glam::Vec2::new(rect.width(), rect.height());
    // Von der Mitte aus: An der Ecke sitzt die Bohrung.
    for i in 10..20 {
        for j in 10..20 {
            let part = |k: i32| f64::from(k) / 20.0;
            let p = DVec3::new(
                lo.x + (hi.x - lo.x) * part(i),
                lo.y + (hi.y - lo.y) * part(j),
                hi.z,
            );
            let Some(v) = rig.st().camera().project(p.as_vec3(), size) else {
                continue;
            };
            let at = rect.min + vec2(v.x, v.y);
            let free = rig
                .ctx
                .layer_id_at(at)
                .is_none_or(|l| l.order == egui::Order::Background);
            if free && rect.contains(at) {
                return at;
            }
        }
    }
    panic!("Oberseite verdeckt")
}

/// Befund 1: Der Wechsel über das Kontextmenü des Baums räumt die Bohrung aus der Ansicht; ein
/// Klick füllt danach das Feld des neuen Fensters.
#[test]
fn the_tree_commands_take_the_view_over_from_the_hole() {
    use planora_app::extrude_dialog::StartKind;
    use planora_app::revolve_dialog::{RevolveField, RevolveKind};
    for (revolve, editing) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut rig, q, sk) = placed_beside_a_sketch();
        if editing {
            rig.finish(q);
            let id = rig.st().document.features().last().unwrap().id;
            planora_app::history_bar::open_step(rig.ws(), id);
            rig.settle();
            assert!(rig.tab().feature_dialog.is_some());
            assert!(rig.st().hole_grip.is_some());
        }
        rig.st().request_sketch_dialog(if revolve {
            SketchRequest::Revolve(sk)
        } else {
            SketchRequest::Extrude(sk)
        });
        rig.settle();
        let case = format!("Drehen {revolve}, Bearbeiten {editing}");
        assert!(rig.tab().feature_dialog.is_none(), "{case}");
        assert!(rig.st().edit_marker.is_none(), "{case}");
        assert!(rig.st().hole_grip.is_none(), "{case}: Griffe");
        assert!(rig.st().hole_pick.is_none(), "{case}: Punktwahl");
        match rig.tab().dialog.as_mut() {
            Some(CreateDialog::Extrude(f)) => f.set_start(StartKind::Object),
            Some(CreateDialog::Revolve(f)) => {
                f.set_kind(RevolveKind::ToObject);
                f.set_active(RevolveField::Target(0));
            }
            d => panic!("{case}: {d:?}"),
        }
        rig.settle();
        let at = on_top(&mut rig);
        rig.click(at);
        let filled = match rig.tab().dialog.as_ref() {
            Some(CreateDialog::Extrude(f)) => f.start_object().is_some(),
            Some(CreateDialog::Revolve(f)) => f.target(0).is_some(),
            d => panic!("{case}: {d:?}"),
        };
        assert!(filled, "{case}: Klick kommt im neuen Fenster an");
    }
}

/// Die Gegenrichtung: „Bohrung“ räumt „Extrudieren“ und „Drehen“ weg.
#[test]
fn the_hole_takes_the_view_over_from_extrude_and_revolve() {
    for revolve in [false, true] {
        let (mut rig, _, sk) = placed_beside_a_sketch();
        rig.press(Key::Escape);
        rig.st().request_sketch_dialog(if revolve {
            SketchRequest::Revolve(sk)
        } else {
            SketchRequest::Extrude(sk)
        });
        rig.settle();
        rig.st().request_hole_dialog();
        rig.settle();
        assert!(rig.hole_open());
        assert!(rig.st().extrude_grip.is_none() && rig.st().revolve_grip.is_none());
        let at = on_top(&mut rig);
        rig.click(at);
        let Some(CreateDialog::Hole(f)) = rig.tab().dialog.as_ref() else {
            panic!()
        };
        assert!(f.point().is_some(), "Drehen {revolve}");
    }
}

/// Befund 5: Neben der Bohrung nimmt kein Fenster „Konstruktionsgeometrie“ oder „BKS“ Klicks an;
/// wer zuletzt öffnet, hat die Ansicht.
#[test]
fn construction_and_hole_never_share_the_view() {
    use planora_app::construct_dialog::ConstructMethod;
    use planora_app::plane_dialog::PlaneCommand;
    let method = ConstructMethod::Plane(PlaneCommand::Offset);
    let (mut rig, ..) = placed_beside_a_sketch();
    app::open_construct(rig.ws(), method);
    rig.settle();
    assert!(!rig.hole_open());
    assert!(rig.st().hole_pick.is_none() && rig.st().hole_grip.is_none());
    let at = on_top(&mut rig);
    rig.click(at);
    let d = format!("{:?}", rig.tab().construct_dialog);
    assert!(d.contains("Base(Face("), "{d}");
    // Umgekehrt.
    rig.st().request_hole_dialog();
    rig.settle();
    assert!(rig.hole_open() && rig.tab().construct_dialog.is_none());
    let at = on_top(&mut rig);
    rig.click(at);
    let Some(CreateDialog::Hole(f)) = rig.tab().dialog.as_ref() else {
        panic!()
    };
    assert!(f.point().is_some());
    // Das Fenster „BKS“ ebenso.
    app::open_ucs(rig.ws());
    rig.settle();
    assert!(!rig.hole_open() && rig.st().hole_pick.is_none());
    rig.st().request_hole_dialog();
    rig.settle();
    assert!(rig.hole_open() && rig.tab().ucs_dialog.is_none());
}

/// „Verrunden“ und „Fase“ wählen Kanten in derselben Ansicht: „Bohrung“ schließt sie samt
/// Kantenwahl, und umgekehrt.
#[test]
fn blend_and_hole_never_share_the_view() {
    for chamfer in [false, true] {
        let (mut rig, ..) = placed_beside_a_sketch();
        app::open_blend(rig.ws(), chamfer);
        rig.settle();
        assert!(!rig.hole_open() && rig.tab().blend_dialog.is_some());
        assert!(rig.st().edge_picking);
        rig.st().request_hole_dialog();
        rig.settle();
        assert!(rig.hole_open() && rig.tab().blend_dialog.is_none());
        assert!(!rig.st().edge_picking);
    }
}

/// Bearbeiten einer Konstruktionsebene aus der Zeitleiste schließt die Bohrung ebenso.
#[test]
fn editing_a_plane_closes_the_hole() {
    let (mut rig, ..) = placed_beside_a_sketch();
    let plane = rig
        .st()
        .add_plane(planora_feature::planes::PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 10.0,
            to: None,
        })
        .unwrap();
    planora_app::history_bar::open_step(rig.ws(), plane);
    rig.settle();
    assert!(rig.tab().construct_dialog.is_some());
    assert!(!rig.hole_open());
    assert!(rig.st().hole_pick.is_none() && rig.st().hole_grip.is_none());
}

/// Wie eine Bohrung zum Bearbeiten geöffnet wird.
#[derive(Clone, Copy, Debug)]
enum Way {
    /// Doppelklick in der Zeitachse.
    Timeline,
    /// Doppelklick im Baum: nur der Wunsch, das Fenster öffnet im nächsten Bild.
    Tree,
}

impl Way {
    fn open(self, rig: &mut Rig, id: FeatureId) {
        match self {
            Way::Timeline => planora_app::history_bar::open_step(rig.ws(), id),
            Way::Tree => planora_app::browser::open_editor(rig.st(), id),
        }
        rig.settle();
    }
}

/// BKS im Ursprung.
fn add_ucs(s: &mut AppState) -> FeatureId {
    let ucs = planora_feature::UcsFeature {
        snap: planora_feature::SnapRef::Point(planora_feature::planes::PointRef::Origin),
        z_axis: None,
        x_axis: None,
        angles: [0.0; 3],
        offsets: [0.0; 3],
    };
    s.add_ucs(ucs, Default::default()).unwrap()
}

fn assert_only_the_hole_edit(rig: &mut Rig, hole: FeatureId, case: &str) {
    assert!(rig.tab().construct_dialog.is_none(), "{case}");
    assert!(rig.tab().ucs_dialog.is_none(), "{case}");
    assert_eq!(rig.st().construct_editing, None, "{case}");
    assert!(
        rig.st().snap_pick.is_none() && rig.st().ucs_grip.is_none(),
        "{case}"
    );
    assert_eq!(rig.st().edit_marker.map(|e| e.step), Some(hole), "{case}");
    let at = on_top(rig);
    let edited = |rig: &mut Rig| {
        let d = rig.tab().feature_dialog.as_ref();
        format!("{:?}", d.unwrap().hole_form().unwrap().point())
    };
    let before = edited(rig);
    rig.click(at);
    assert_ne!(edited(rig), before, "{case}: Klick setzt den Punkt");
}

/// Korrekturrunde 2: Auch das Bearbeiten einer vorhandenen Bohrung schließt „Konstruktionsgeometrie“
/// und „BKS“, beim Anlegen wie beim Bearbeiten; es bleibt kein Schritt und kein Marker zurück.
#[test]
fn editing_a_hole_closes_construction_and_ucs() {
    use planora_app::construct_dialog::ConstructMethod;
    use planora_app::plane_dialog::PlaneCommand;
    for way in [Way::Timeline, Way::Tree] {
        for ucs in [false, true] {
            for editing in [false, true] {
                let case = format!("{way:?}, BKS {ucs}, Bearbeiten {editing}");
                let (mut rig, q, _) = placed_beside_a_sketch();
                rig.finish(q);
                let hole = rig.st().document.features().last().unwrap().id;
                let made = if ucs {
                    add_ucs(rig.st())
                } else {
                    let def = planora_feature::planes::PlaneDef::Offset {
                        base: PlaneBase::Standard(StandardPlane::XY),
                        distance: 10.0,
                        to: None,
                    };
                    rig.st().add_plane(def).unwrap()
                };
                rig.settle();
                let (steps, marker) = (rig.steps(), rig.st().document.marker());
                if editing {
                    Way::Timeline.open(&mut rig, made);
                } else if ucs {
                    app::open_ucs(rig.ws());
                } else {
                    app::open_construct(rig.ws(), ConstructMethod::Plane(PlaneCommand::Offset));
                }
                rig.settle();
                assert_eq!(rig.tab().ucs_dialog.is_some(), ucs, "{case}");
                assert_eq!(rig.tab().construct_dialog.is_some(), !ucs, "{case}");
                way.open(&mut rig, hole);
                assert_only_the_hole_edit(&mut rig, hole, &case);
                rig.press(Key::Escape);
                assert!(rig.tab().feature_dialog.is_none(), "{case}");
                assert!(rig.st().edit_marker.is_none(), "{case}");
                assert_eq!(rig.st().document.marker(), marker, "{case}");
                assert_eq!(rig.steps(), steps, "{case}: kein Schritt");
            }
        }
    }
}

/// Die Gegenrichtung: Ein Fenster „Konstruktionsgeometrie“ oder „BKS“ schließt das Bearbeiten
/// einer Bohrung samt Griffen, Punktwahl, Vorschau und Marker.
#[test]
fn construction_and_ucs_close_the_hole_being_edited() {
    use planora_app::construct_dialog::ConstructMethod;
    use planora_app::plane_dialog::PlaneCommand;
    for ucs in [false, true] {
        for editing in [false, true] {
            let case = format!("BKS {ucs}, Bearbeiten {editing}");
            let (mut rig, q, _) = placed_beside_a_sketch();
            rig.finish(q);
            let hole = rig.st().document.features().last().unwrap().id;
            let made = if ucs {
                add_ucs(rig.st())
            } else {
                let def = planora_feature::planes::PlaneDef::Offset {
                    base: PlaneBase::Standard(StandardPlane::XY),
                    distance: 10.0,
                    to: None,
                };
                rig.st().add_plane(def).unwrap()
            };
            rig.settle();
            let (steps, marker) = (rig.steps(), rig.st().document.marker());
            Way::Timeline.open(&mut rig, hole);
            assert!(rig.st().hole_grip.is_some(), "{case}");
            if editing {
                Way::Timeline.open(&mut rig, made);
            } else if ucs {
                app::open_ucs(rig.ws());
            } else {
                app::open_construct(rig.ws(), ConstructMethod::Plane(PlaneCommand::Offset));
            }
            rig.settle();
            assert!(rig.tab().feature_dialog.is_none(), "{case}");
            assert_eq!(rig.tab().ucs_dialog.is_some(), ucs, "{case}");
            assert_eq!(rig.tab().construct_dialog.is_some(), !ucs, "{case}");
            assert!(rig.st().hole_pick.is_none(), "{case}: Punktwahl");
            assert!(rig.st().hole_grip.is_none(), "{case}: Griffe");
            assert!(rig.st().extrude_preview.is_none(), "{case}: Vorschau");
            let step = rig.st().edit_marker.map(|e| e.step);
            assert_eq!(step, editing.then_some(made), "{case}");
            rig.press(Key::Escape);
            assert!(rig.st().edit_marker.is_none(), "{case}");
            assert_eq!(rig.st().document.marker(), marker, "{case}");
            assert_eq!(rig.steps(), steps, "{case}: kein Schritt");
        }
    }
}
