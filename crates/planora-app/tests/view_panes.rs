//! Kamera je Ansichtsfenster (TP 8 Etappe 2).

use planora_app::state::AppState;

#[test]
fn camera_mut_changes_camera() {
    let mut s = AppState::new();
    s.camera_mut().distance = 42.0;
    assert_eq!(s.camera().distance, 42.0);
}

#[test]
fn new_state_has_one_pane_with_default_camera() {
    let s = AppState::new();
    assert_eq!(s.panes().panes().len(), 1);
    assert_eq!(s.panes().active_index(), 0);
    assert_eq!(*s.camera(), planora_render::OrbitCamera::default());
}
