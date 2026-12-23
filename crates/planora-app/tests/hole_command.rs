//! Befehl „Bohrung“ (TP 11, Task 13): Taste H, Menü „Erzeugen“, Befehlsfeld, Markierungsmenü und
//! „Wiederholen Bohrung“; grau mit Grund bei offener Skizze, in der Zeichnung und in alten
//! Versionen; umbelegbar, und eine eigene Belegung von H bleibt.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use planora_app::app::{self, CreateKind, PlanoraApp};
use planora_app::command_catalog::{availability, entry};
use planora_app::commands::{self, Origin};
use planora_app::create_dialog::CreateDialog;
use planora_app::icons::{FeatureIcon, IconSource};
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, SetResult, shortcut_hint};
use planora_app::marking_menu::{Slot, view, wheel::slot_action};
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

    fn frame(&mut self, events: Vec<Event>) {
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
        out.drop_without_applying_deltas();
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

#[test]
fn h_types_into_a_focused_field() {
    let (w, q) = box_ws();
    let mut rig = Rig::new(w);
    rig.st().rename_draft = Some((q, "Neu".into()));
    rig.settle();
    assert!(viewport::typing(&rig.ctx), "das Namensfeld hat den Fokus");
    rig.press(Key::H);
    assert!(!rig.hole_open());
    assert!(rig.st().rename_draft.is_some(), "Umbenennen läuft weiter");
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
    // Die übrigen Platzhalter bleiben grau.
    let later = tr!("catalog-not-yet");
    for s in [Slot::PressPull, Slot::MoveCopy] {
        assert_eq!(m.grey_reason(s), Some(later.as_str()), "{s:?}");
    }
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
