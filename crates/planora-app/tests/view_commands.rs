//! Ansichtsbefehle der Tastenbelegung (TP 8 E2): Einpassen, Start, die drei Kameraarten und die
//! sechs Darstellungsstile wirken auf das aktive Fenster, sind Ansichtszustand (nicht „geändert“,
//! kein Rückgängig-Schritt) und laufen auch in alten Versionen.

use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::workspace::Workspace;
use planora_feature::CameraMode;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_render::VisualStyle;

fn ws_with_box() -> Workspace {
    let mut ws = Workspace::new(None, Config::default());
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(100.0)).unwrap();
    tab.observe_history(false);
    tab.history_mut().mark_saved();
    ws
}

#[test]
fn style_and_camera_actions_change_active_pane() {
    let mut ws = ws_with_box();
    let steps = ws.active_tab().history().undo_len();
    assert!(!ws.active_tab().is_dirty());
    let cameras = [
        (Action::CameraOrthographic, CameraMode::Orthographic),
        (
            Action::CameraPerspectiveOrthoFaces,
            CameraMode::PerspectiveOrthoFaces,
        ),
        (Action::CameraPerspective, CameraMode::Perspective),
    ];
    for (a, mode) in cameras {
        commands::run_action(&mut ws, a);
        let tab = ws.active_tab_mut();
        tab.observe_history(false);
        assert_eq!(tab.state.panes().active().mode, mode, "{a:?}");
        assert!(!tab.is_dirty(), "{a:?}");
        assert_eq!(tab.history().undo_len(), steps, "{a:?}");
    }
    let styles = [
        (Action::StyleShaded, VisualStyle::Shaded),
        (Action::StyleShadedHidden, VisualStyle::ShadedHiddenEdges),
        (Action::StyleWireframe, VisualStyle::Wireframe),
        (
            Action::StyleWireframeHidden,
            VisualStyle::WireframeHiddenEdges,
        ),
        (
            Action::StyleWireframeVisible,
            VisualStyle::WireframeVisibleEdges,
        ),
        (Action::StyleShadedVisible, VisualStyle::ShadedVisibleEdges),
    ];
    for (a, style) in styles {
        commands::run_action(&mut ws, a);
        let tab = ws.active_tab_mut();
        tab.observe_history(false);
        assert_eq!(tab.state.panes().active().style, style, "{a:?}");
        assert!(!tab.is_dirty(), "{a:?}");
        assert_eq!(tab.history().undo_len(), steps, "{a:?}");
    }
    // Einpassen und Start: wie `frame_all` bzw. `go_home` (ein weiterer Aufruf ändert nichts),
    // ebenfalls ohne Änderung.
    ws.active_tab_mut()
        .state
        .camera_mut()
        .pan(120.0, 40.0, 600.0);
    ws.active_tab_mut().state.camera_mut().zoom(3.0);
    let moved = *ws.active_tab().state.camera();
    commands::run_action(&mut ws, Action::ViewFit);
    let fitted = *ws.active_tab().state.camera();
    assert_ne!(fitted, moved, "eingepasst");
    ws.active_tab_mut().state.frame_all();
    assert_eq!(*ws.active_tab().state.camera(), fitted, "wie frame_all");
    ws.active_tab_mut().state.camera_mut().orbit(80.0, 20.0);
    let moved = *ws.active_tab().state.camera();
    commands::run_action(&mut ws, Action::ViewHome);
    let home = *ws.active_tab().state.camera();
    assert_ne!(home, moved, "Start");
    ws.active_tab_mut().state.go_home();
    assert_eq!(*ws.active_tab().state.camera(), home, "wie go_home");
    let tab = ws.active_tab_mut();
    tab.observe_history(false);
    assert!(!tab.is_dirty());
    assert_eq!(tab.history().undo_len(), steps);
    // Alte Version (schreibgeschützt): Ansehen geht weiter, auch Einpassen im Modell.
    tab.read_only = true;
    tab.state.camera_mut().zoom(3.0);
    let moved = *tab.state.camera();
    commands::run_action(&mut ws, Action::ViewFit);
    assert_ne!(
        *ws.active_tab().state.camera(),
        moved,
        "Einpassen in alter Version"
    );
    commands::run_action(&mut ws, Action::StyleWireframe);
    assert_eq!(
        ws.active_tab().state.panes().active().style,
        VisualStyle::Wireframe
    );
}

#[test]
fn sketch_fit_fits_in_open_sketch() {
    use planora_app::keymap::{Area, Keymap};
    use planora_app::state::StandardPlane;
    use planora_feature::SketchPlane;
    let mut ws = ws_with_box();
    let steps = ws.active_tab().history().undo_len();
    let tab = ws.active_tab_mut();
    let i = tab
        .state
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    tab.state.open_sketch(i).unwrap();
    tab.observe_history(false);
    let steps_open = tab.history().undo_len();
    assert!(steps_open >= steps);
    // F6 in der Skizze gehört „Einpassen (Skizze)“.
    let f6 = planora_app::keymap::KeyChord {
        key: egui::Key::F6,
        ctrl: false,
        shift: false,
        alt: false,
    };
    assert_eq!(
        Keymap::defaults().action_for_key(Area::Sketch, &f6),
        Some(Action::SketchFit)
    );
    tab.state.camera_mut().zoom(3.0);
    let moved = *tab.state.camera();
    commands::run_key_pressed(&mut ws, Action::SketchFit);
    let tab = ws.active_tab_mut();
    let fitted = *tab.state.camera();
    assert_ne!(fitted, moved, "eingepasst");
    tab.state.frame_all();
    assert_eq!(*tab.state.camera(), fitted, "wie frame_all");
    assert!(
        tab.state.sketch_session.is_some(),
        "die Skizze bleibt offen"
    );
    tab.observe_history(false);
    assert_eq!(tab.history().undo_len(), steps_open, "kein Schritt");
}
