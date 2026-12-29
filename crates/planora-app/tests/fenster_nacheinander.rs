//! M-A2: „Extrudieren“ und „Drehen“ bleiben nicht neben „Konstruktionsgeometrie“ offen und
//! nehmen den Klick: Ein Befehl zur Zeit, in beiden Richtungen.

mod common;

use planora_app::app::{self, CreateKind};
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::{FeatureId, SketchPlane, StandardPlane};
use planora_math::DVec2;
use planora_project::config::Config;
use planora_project::library::Library;

fn sketch_ws() -> (Workspace, FeatureId) {
    let root = common::temp_root("planora-fenster-nacheinander");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let s: &mut AppState = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    {
        let session = s.session_sketch_mut().unwrap().1;
        session
            .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(5.0, 10.0))
            .unwrap();
        let a = session.add_point(0.0, -2.0).unwrap();
        let b = session.add_point(0.0, 12.0).unwrap();
        let axis = session.add_line(a, b).unwrap();
        session.set_construction(axis, true).unwrap();
    }
    s.close_sketch();
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, sk)
}

fn construct_open(w: &Workspace) -> bool {
    let t = w.active_tab();
    t.construct_dialog.is_some()
}

#[test]
fn extrude_and_revolve_close_the_construction_window() {
    for kind in [CreateKind::Extrusion, CreateKind::Revolution] {
        let (mut w, _) = sketch_ws();
        commands::run_action(&mut w, Action::PlaneOffset);
        assert!(construct_open(&w), "Fenster der Konstruktion offen");
        app::do_create(&mut w, kind);
        assert!(!construct_open(&w), "{kind:?}: Konstruktion muss schließen");
        assert!(
            w.active_tab()
                .dialog
                .as_ref()
                .is_some_and(CreateDialog::picks_in_view),
            "{kind:?}: das neue Fenster ist offen"
        );
    }
}

#[test]
fn construction_window_closes_extrude_and_revolve() {
    for kind in [CreateKind::Extrusion, CreateKind::Revolution] {
        let (mut w, _) = sketch_ws();
        app::do_create(&mut w, kind);
        assert!(w.active_tab().dialog.is_some());
        commands::run_action(&mut w, Action::PlaneOffset);
        assert!(construct_open(&w), "{kind:?}: Konstruktion offen");
        let t = w.active_tab();
        assert!(
            t.dialog.is_none(),
            "{kind:?}: Anlege-Fenster muss schließen"
        );
        assert!(
            t.state.profile_pick.is_none(),
            "{kind:?}: Profilwahl darf nicht den Klick nehmen"
        );
    }
}
