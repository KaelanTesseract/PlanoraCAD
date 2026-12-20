//! Kamera je Ansichtsfenster (TP 8 Etappe 2).

use planora_app::state::AppState;

#[test]
fn camera_mut_changes_camera() {
    let mut s = AppState::new();
    s.camera_mut().distance = 42.0;
    assert_eq!(s.camera().distance, 42.0);
}
