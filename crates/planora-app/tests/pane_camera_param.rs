//! TP 8 E2 Task 5: Rechnen für ein Fenster nimmt dessen Kamera als Parameter statt der aktiven.
//! Die aktive Kamera sieht nichts, die übergebene den Würfel.

use glam::{Vec2, Vec3};
use planora_app::select_filter::SelectFilter;
use planora_app::state::AppState;
use planora_app::viewport::stroke_view;
use planora_app::window_select::{self, Region};
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick};

const VIEW: Vec2 = Vec2::new(800.0, 600.0);

/// Würfel 20 mm; die aktive Kamera blickt weit daneben, `cam` ist auf den Würfel gerichtet.
fn scene() -> (AppState, OrbitCamera) {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let (lo, hi) = s.bodies[0].bounds;
    let mid = ((lo + hi) * 0.5).as_vec3();
    let look = |target: Vec3| {
        let mut c = OrbitCamera::from_yaw_pitch(target, 120.0, 0.6, 0.4);
        c.set_viewport(VIEW.x, VIEW.y);
        c
    };
    *s.camera_mut() = look(Vec3::new(1000.0, 0.0, 0.0));
    (s, look(mid))
}

#[test]
fn pick_in_uses_given_camera() {
    let (s, cam) = scene();
    assert!(
        s.pick(VIEW / 2.0, VIEW).is_none(),
        "aktive Kamera sieht nichts"
    );
    assert!(s.pick_in(&cam, VIEW / 2.0, VIEW).is_some());
}

#[test]
fn window_find_uses_given_camera() {
    let (s, cam) = scene();
    let region = Region::Rect {
        a: Vec2::ZERO,
        b: VIEW,
    };
    let filter = SelectFilter::default();
    let mine = window_select::find(&s, &cam, VIEW, &region, &filter);
    assert!(mine.contains(&Pick::Body(0)), "{mine:?}");
    let active = window_select::find(&s, s.camera(), VIEW, &region, &filter);
    assert!(active.is_empty(), "{active:?}");
}

#[test]
fn stroke_view_uses_given_camera() {
    let (s, cam) = scene();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(VIEW.x, VIEW.y));
    let v = stroke_view(&cam, rect, 1.0);
    assert_eq!(v.view_proj, cam.view_proj());
    assert_ne!(v.view_proj, s.camera().view_proj());
    assert_eq!(v.ortho_bias, None, "perspektivisch");
    // TP 8 Etappe 2 Task 8: parallel der lineare Tiefenversatz.
    let mut ortho = cam;
    ortho.projection = planora_render::Projection::Orthographic;
    let v = stroke_view(&ortho, rect, 1.0);
    let (near, far) = ortho.depth_range();
    let want = (planora_render::STROKE_DEPTH_BIAS * ortho.distance / (far - near))
        .max(planora_render::ORTHO_BIAS_MIN);
    assert_eq!(v.ortho_bias, Some(want));
}
