//! Kameraarten je Fenster (TP 8 E2 Task 9): „Perspektivisch mit orthogonalen Flächen“ und
//! Ansichtszustand ohne Änderungsmarke und Rückgängig-Schritt.

use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_feature::CameraMode;
use planora_project::config::Config;
use planora_render::{CubeRegion, Projection, ViewFace};

fn sync(s: &mut AppState) {
    let frame = s.cube_frame();
    for p in s.panes_mut().panes_mut() {
        p.sync_projection(frame);
    }
}

fn projection(s: &AppState) -> Projection {
    s.camera().projection
}

#[test]
fn ortho_faces_switches_exactly_at_faces() {
    let mut s = AppState::new();
    s.panes_mut().active_mut().mode = CameraMode::PerspectiveOrthoFaces;
    s.camera_mut().set_view(ViewFace::Front);
    sync(&mut s);
    assert_eq!(projection(&s), Projection::Orthographic, "Fläche: parallel");
    // Grenze: `orbit` dreht 0,01 rad je Pixel, die Toleranz ist `REGION_TOLERANCE_DEG` (2°,
    // `pub(crate)`, hier gespiegelt). Das sind rund 3,49 px.
    const TOLERANCE_DEG: f32 = 2.0;
    const RAD_PER_PX: f32 = 0.01;
    let tol_px = TOLERANCE_DEG.to_radians() / RAD_PER_PX;
    s.camera_mut().set_view(ViewFace::Front);
    s.camera_mut().orbit(tol_px - 0.5, 0.0);
    sync(&mut s);
    assert_eq!(
        projection(&s),
        Projection::Orthographic,
        "innerhalb der Toleranz"
    );
    s.camera_mut().set_view(ViewFace::Front);
    s.camera_mut().orbit(tol_px + 0.5, 0.0);
    sync(&mut s);
    assert_eq!(
        projection(&s),
        Projection::Perspective,
        "knapp außerhalb der Toleranz"
    );
    s.camera_mut().set_view(ViewFace::Front);
    s.camera_mut().orbit(40.0, 0.0);
    sync(&mut s);
    assert_eq!(
        projection(&s),
        Projection::Perspective,
        "gedreht: perspektivisch"
    );
    s.camera_mut().set_view_region(CubeRegion::Edge {
        a: ViewFace::Front,
        b: ViewFace::Top,
    });
    sync(&mut s);
    assert_eq!(
        projection(&s),
        Projection::Perspective,
        "Kante: perspektivisch"
    );
    s.camera_mut().set_view(ViewFace::Top);
    sync(&mut s);
    assert_eq!(projection(&s), Projection::Orthographic);
}

#[test]
fn fixed_modes_ignore_the_view() {
    let mut s = AppState::new();
    s.set_camera_mode(CameraMode::Orthographic);
    s.camera_mut().orbit(40.0, 10.0);
    sync(&mut s);
    assert_eq!(projection(&s), Projection::Orthographic);
    s.set_camera_mode(CameraMode::Perspective);
    s.camera_mut().set_view(ViewFace::Front);
    sync(&mut s);
    assert_eq!(projection(&s), Projection::Perspective);
}

#[test]
fn mode_change_is_not_dirty_and_no_undo() {
    let mut ws = Workspace::new(None, Config::default());
    let tab = ws.active_tab_mut();
    let steps = tab.history().undo_len();
    tab.state.set_camera_mode(CameraMode::Orthographic);
    tab.observe_history(false);
    assert!(!tab.is_dirty(), "Kameraart allein: nicht geändert");
    assert_eq!(
        tab.history().undo_len(),
        steps,
        "Kameraart allein: kein Schritt"
    );
    tab.state.camera_mut().orbit(30.0, 10.0);
    tab.state.camera_mut().zoom(1.0);
    tab.observe_history(false);
    assert!(!tab.is_dirty());
    assert_eq!(tab.history().undo_len(), steps);
    assert_eq!(tab.state.panes().active().mode, CameraMode::Orthographic);
}
