//! Befehl „Gewinde“ (TP 11 Etappe 2, Task 8): Menü „Erzeugen“ und Befehlsfeld unter „Bohrung“,
//! grau mit Grund, ohne Vorgabetaste, aber belegbar, Befehlsbox, „Wiederholen“ und Symbol.

mod common;

use common::window_rig::*;
use egui::{Key, Modifiers, Pos2, Rect, vec2};
use planora_app::app::{self, CreateKind, PlanoraApp};
use planora_app::command_box::{HitAction, search};
use planora_app::command_catalog::{availability, entry};
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::icons::{FeatureIcon, IconSource};
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, shortcut_hint};
use planora_app::marking_menu::{Slot, view, wheel::slot_action};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_drawing::{Paper, Projection, Sheet};
use planora_feature::{FeatureKind, SketchPlane, StandardPlane};
use planora_i18n::{english, t, with_lang};
use planora_kernel::Surface;
use planora_math::DVec3;

/// Ein Bolzen Ø 10 × 30, nichts gewählt.
fn bolt_ws() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let kind = FeatureKind::Cylinder {
        radius: 5.0,
        height: 30.0,
        origin: DVec3::ZERO,
    };
    s.document.add_feature("Bolzen", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    w.observe_history(false);
    w
}

fn open_sketch(s: &mut AppState) {
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sk = s.add_sketch(plane).unwrap();
    s.open_sketch(sk).unwrap();
}

fn open_drawing(s: &mut AppState) {
    let sheet = Sheet {
        paper: Paper::A4,
        landscape: true,
    };
    let d = s.document.add_drawing("Blatt 1", sheet, Projection::First);
    s.drawing_ui.open(d.unwrap());
}

fn thread_open(rig: &mut Rig) -> bool {
    matches!(rig.tab().dialog, Some(CreateDialog::Thread(_)))
}

/// Wählt die Mantelfläche und legt das Gewinde an.
fn finish(rig: &mut Rig) {
    let faces = &rig.st().bodies[0].solid.faces;
    let round = |s: &Surface| matches!(s, Surface::Cylinder { .. });
    let side = faces.iter().find(|(_, f)| round(&f.surface)).unwrap().0;
    rig.pick(0, side);
    wait_ready(rig);
    rig.press(Key::Enter);
}

/// `prepare` macht den Befehl grau: Er nennt den Grund `why` und tut auch über die Taste nichts.
fn assert_grey(mut w: Workspace, prepare: impl FnOnce(&mut Workspace), why: &str) {
    prepare(&mut w);
    w.observe_history(false);
    w.keymap = keys("Strg+Alt+G");
    assert_eq!(availability(&w, Action::Thread), Err(t(why)));
    let mut rig = Rig::new(w);
    let sketch = rig.st().sketch_session.is_some();
    let before = rig.st().document.snapshot();
    rig.frame(vec![key(Key::G, Modifiers::CTRL | Modifiers::ALT)]);
    rig.settle();
    run_action(&mut rig, Action::Thread);
    assert!(rig.tab().dialog.is_none(), "{why}");
    assert_eq!(rig.st().message, None, "{why}");
    // Alte Version: Die Sperre der Modellbefehle in `run_action_inner` kehrt ohne Hinweis zurück
    // (bei „Bohrung“ genauso); sonst steht der Grund in der Statuszeile.
    let shown = (why != "shell-old-version-readonly").then(|| t(why));
    assert_eq!(rig.st().info, shown, "{why}");
    assert_eq!(rig.st().sketch_session.is_some(), sketch, "{why}");
    assert!(rig.st().document.snapshot().same_content(&before), "{why}");
}

fn keys(chord: &str) -> Keymap {
    let own = [("modell.gewinde".to_string(), vec![chord.to_string()])];
    let (km, faults) = Keymap::from_overrides(&own.into_iter().collect());
    assert!(faults.is_empty(), "{faults:?}");
    km
}

// ---- Menü und Befehlsfeld -------------------------------------------------------------------

#[test]
fn thread_sits_below_hole_in_the_create_menu() {
    let at = |k| CreateKind::ALL.iter().position(|x| *x == k).unwrap();
    assert_eq!(at(CreateKind::Thread), at(CreateKind::Hole) + 1);
    assert_eq!(CreateKind::Thread.action(), Some(Action::Thread));
    let mut w = bolt_ws();
    let ctx = egui::Context::default();
    PlanoraApp::setup_context(&ctx);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| app::create_menu(ui, &mut w));
    let mut seen = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut seen);
    }
    out.drop_without_applying_deltas();
    let (hole, thread) = (label_of(&seen, "Bohrung …"), label_of(&seen, "Gewinde …"));
    let gap = thread.top() - hole.top();
    assert!(gap > 0.0 && gap < 2.0 * hole.height(), "{}", all(&seen));
    with_lang(&english(), || {
        assert_eq!(CreateKind::Thread.label(), "Thread …");
    });
}

#[test]
fn it_opens_the_window_with_the_chosen_face() {
    let mut rig = Rig::new(bolt_ws());
    run_action(&mut rig, Action::Thread);
    assert!(thread_open(&mut rig));
    finish(&mut rig);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    let kind = rig.st().document.features().last().unwrap().kind.clone();
    assert!(matches!(kind, FeatureKind::Thread(_)));
    assert_eq!(FeatureIcon::of(&kind), FeatureIcon::Thread, "Verlauf");
}

/// Menü, Katalog und Verlauf zeigen dasselbe Symbol, nicht das der Bohrung.
#[test]
fn it_has_its_own_icon() {
    let own = IconSource::Feature(FeatureIcon::Thread);
    assert_eq!(entry(Action::Thread).unwrap().icon, own);
    assert_eq!(CreateKind::Thread.icon(), own);
    assert_ne!(CreateKind::Hole.icon(), own);
}

// ---- Grau mit Grund -------------------------------------------------------------------------

#[test]
fn it_is_grey_without_a_body() {
    assert_grey(ws(), |_| {}, "state-need-one-body");
}

#[test]
fn it_is_grey_in_sketch_and_drawing() {
    assert_eq!(availability(&bolt_ws(), Action::Thread), Ok(()));
    let sketch = |w: &mut Workspace| open_sketch(&mut w.active_tab_mut().state);
    assert_grey(bolt_ws(), sketch, "state-sketch-open-lock");
    let drawing = |w: &mut Workspace| open_drawing(&mut w.active_tab_mut().state);
    assert_grey(bolt_ws(), drawing, "catalog-not-in-drawing");
    let old = |w: &mut Workspace| w.active_tab_mut().read_only = true;
    assert_grey(bolt_ws(), old, "shell-old-version-readonly");
}

// ---- Taste ----------------------------------------------------------------------------------

/// Fusion gibt dem Befehl keine Taste; in den Einstellungen heißt er „Gewinde“.
#[test]
fn it_has_a_name_in_the_settings_and_no_default_key() {
    assert!(Keymap::defaults().bindings(Action::Thread).is_empty());
    assert_eq!(Action::Thread.area(), Area::Model);
    assert_eq!(Action::Thread.label(), "Gewinde");
    with_lang(&english(), || assert_eq!(Action::Thread.label(), "Thread"));
}

#[test]
fn a_custom_key_starts_it() {
    let mut w = bolt_ws();
    w.keymap = keys("Strg+Alt+G");
    let chord = KeyChord {
        key: Key::G,
        ctrl: true,
        shift: false,
        alt: true,
    };
    assert_eq!(w.keymap.bindings(Action::Thread), [Binding::Key(chord)]);
    assert_eq!(shortcut_hint(&w.keymap, Action::Thread), "Strg+Alt+G");
    let mut rig = Rig::new(w);
    rig.frame(vec![key(Key::G, Modifiers::CTRL | Modifiers::ALT)]);
    rig.settle();
    assert!(thread_open(&mut rig));
}

// ---- Wiederholen, Rad, Befehlsbox -----------------------------------------------------------

#[test]
fn it_can_be_repeated() {
    let mut rig = Rig::new(bolt_ws());
    // Abgebrochen: nichts gemerkt.
    run_action(&mut rig, Action::Thread);
    rig.press(Key::Escape);
    assert_eq!(rig.app.ws_mut().last_command.last(), None);
    run_action(&mut rig, Action::Thread);
    finish(&mut rig);
    assert_eq!(rig.app.ws_mut().last_command.last(), Some(Action::Thread));
    let pane = rig.st().panes().active().rect;
    view::open(rig.st(), pane.center(), pane);
    rig.settle();
    let m = rig.st().marking.take().expect("Rad offen");
    assert_eq!(view::slot_text(&m, Slot::Repeat), "Wiederholen Gewinde");
    commands::run_action_from(rig.app.ws_mut(), Action::RepeatLast, commands::Origin::Menu);
    rig.settle();
    assert!(thread_open(&mut rig));
}

/// Das Rad bleibt wie in Fusion bei „Bohrung“.
#[test]
fn the_wheel_keeps_hole() {
    assert_eq!(slot_action(Slot::Hole, false), Some(Action::Hole));
}

#[test]
fn the_command_box_finds_it() {
    let w = bolt_ws();
    let found = |query: &str| {
        let hits = search(query, Area::Model, &w);
        hits.iter()
            .any(|h| h.action == HitAction::App(Action::Thread))
    };
    for query in ["Gewinde", "Thread", "Bolzen", "Schraube"] {
        assert!(found(query), "{query}");
    }
    let first = search("Gewinde", Area::Model, &w).remove(0);
    assert_eq!(first.action, HitAction::App(Action::Thread));
    with_lang(&english(), || {
        for query in ["thread", "bolt", "screw"] {
            assert!(found(query), "{query}");
        }
    });
}
