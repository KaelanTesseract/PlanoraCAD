// Der Test setzt das Kameraziel bewusst nach `default()`, wie in der Vorgabe.
#![allow(clippy::field_reassign_with_default)]

use glam::{Vec2, Vec3, Vec4Swizzles};
use planora_render::{OrbitCamera, Palette, Projection};

#[test]
fn looking_along_a_normal_puts_the_camera_there() {
    let mut cam = OrbitCamera::default();
    cam.target = Vec3::new(1.0, 2.0, 3.0);
    for dir in [Vec3::X, -Vec3::Y, Vec3::new(1.0, 1.0, 1.0).normalize()] {
        cam.look_along(dir, Vec3::Z);
        let to_cam = (cam.eye() - cam.target).normalize();
        assert!(to_cam.dot(dir) > 0.999, "{dir:?} → {to_cam:?}");
    }
}

#[test]
fn top_view_keeps_x_right_and_y_up() {
    let mut cam = OrbitCamera::default();
    cam.look_along(Vec3::Z, Vec3::Y);
    let view = cam.view();
    let x = (view * Vec3::X.extend(0.0)).xyz();
    let y = (view * Vec3::Y.extend(0.0)).xyz();
    assert!(x.x > 0.99 && x.y.abs() < 0.05, "x zeigt nach rechts: {x:?}");
    assert!(y.y > 0.99 && y.x.abs() < 0.05, "y zeigt nach oben: {y:?}");
}

#[test]
fn dimmed_palette_stays_in_range_and_differs() {
    let p = Palette::dark();
    let d = p.dimmed();
    assert_ne!(p.face_base, d.face_base);
    assert_eq!(p.grid, d.grid);
    for c in [
        d.face_base,
        d.face_hover,
        d.face_selected,
        d.edge_base,
        d.edge_hover,
        d.edge_selected,
    ] {
        assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
    }
}

#[test]
fn bottom_view_keeps_the_up_hint_on_screen() {
    let mut cam = OrbitCamera::default();
    cam.look_along(-Vec3::Z, Vec3::Y);
    let to_cam = (cam.eye() - cam.target).normalize();
    assert!(to_cam.z < -0.99);
    let y = (cam.view() * Vec3::Y.extend(0.0)).xyz();
    assert!(y.y > 0.99, "y zeigt nach oben: {y:?}");
    let before = cam;
    cam.look_along(Vec3::ZERO, Vec3::Y);
    assert_eq!(cam, before, "Nullrichtung ändert nichts");
}

fn window_cam(projection: Projection) -> OrbitCamera {
    let mut cam = OrbitCamera::default();
    cam.projection = projection;
    cam.aspect = 800.0 / 600.0;
    cam.target = Vec3::new(3.0, -2.0, 5.0);
    cam
}

#[test]
fn window_zoom_fills_pane() {
    let vp = Vec2::new(800.0, 600.0);
    for projection in [Projection::Perspective, Projection::Orthographic] {
        let mut cam = window_cam(projection);
        // Rechteck 200 x 100, Mitte (300, 200): Ziel (Mitte der Ansicht) liegt links oben davon.
        let (a, b) = (Vec2::new(200.0, 150.0), Vec2::new(400.0, 250.0));
        // Weltpunkte unter den Ecken, auf der Zielebene.
        let corner = |cam: &OrbitCamera, p: Vec2| {
            let ndc = Vec2::new(2.0 * p.x / vp.x - 1.0, 1.0 - 2.0 * p.y / vp.y);
            let (o, d) = cam.ray(ndc);
            let vd = cam.view_dir();
            o + d * ((cam.target - o).dot(vd) / d.dot(vd))
        };
        let (wa, wb) = (corner(&cam, a), corner(&cam, b));
        cam.window_zoom(a, b, vp);
        let (sa, sb) = (
            cam.project(wa, vp).expect("vor der Kamera"),
            cam.project(wb, vp).expect("vor der Kamera"),
        );
        let width = (sb.x - sa.x).abs();
        assert!(
            (width - 800.0).abs() <= 1.0,
            "{projection:?}: Breite {width}"
        );
        let mid = (sa + sb) * 0.5;
        assert!(
            (mid - vp * 0.5).abs().max_element() <= 1.0,
            "{projection:?}: Mitte {mid:?}"
        );
    }
}

#[test]
fn tiny_window_zoom_does_nothing() {
    let vp = Vec2::new(800.0, 600.0);
    let mut cam = window_cam(Projection::Perspective);
    let before = cam;
    cam.window_zoom(Vec2::new(100.0, 100.0), Vec2::new(102.0, 300.0), vp);
    cam.window_zoom(Vec2::new(100.0, 100.0), Vec2::new(300.0, 103.0), vp);
    assert_eq!(cam, before);
}

#[test]
fn look_at_normal_minimal_rotation() {
    // Fast senkrecht auf XY, „oben“ leicht gegen +Y gedreht.
    let mut cam = OrbitCamera::default();
    cam.look_along(Vec3::Z, Vec3::Y);
    let tilt = glam::Quat::from_axis_angle(Vec3::Z, 0.3);
    cam.set_rotation(tilt * cam.rotation());
    assert!(cam.up().dot(Vec3::Y) < 0.96 && cam.up().dot(Vec3::Y) > 0.9);
    cam.look_at_normal(Vec3::Z, Some((Vec3::X, Vec3::Y)));
    assert!(cam.up().dot(Vec3::Y) > 0.9999, "up = {:?}", cam.up());
    assert!(cam.back().dot(Vec3::Z) > 0.9999);
    // Gedreht gegen -X: die nächste Achse ist -X.
    let mut cam = OrbitCamera::default();
    cam.look_along(Vec3::Z, Vec3::Y);
    cam.set_rotation(glam::Quat::from_axis_angle(Vec3::Z, 1.2) * cam.rotation());
    cam.look_at_normal(Vec3::Z, Some((Vec3::X, Vec3::Y)));
    assert!(cam.up().dot(-Vec3::X) > 0.9999, "up = {:?}", cam.up());
}

#[test]
fn look_at_keeps_up_when_aligned() {
    let mut cam = OrbitCamera::default();
    cam.look_along(Vec3::X, Vec3::Z);
    let up = cam.up();
    cam.look_at_normal(-Vec3::X, None);
    assert!(cam.up().dot(up) > 0.9999, "up = {:?}", cam.up());
    assert!(cam.back().dot(-Vec3::X) > 0.9999);
    // Ebene mit Achsen: schon ausgerichtet bleibt „oben“.
    cam.look_along(Vec3::Y, Vec3::Z);
    let up = cam.up();
    cam.look_at_normal(Vec3::Y, Some((Vec3::X, Vec3::Z)));
    assert!(cam.up().dot(up) > 0.9999);
}

#[test]
fn look_at_tie_prefers_plus_v_then_plus_u_then_minus_v() {
    let axes = Some((Vec3::X, Vec3::Y));
    // Genaue Diagonale als bisheriges „oben“: Gleichstand, Reihenfolge +v, +u, −v, −u.
    for (diag, want) in [
        (Vec3::new(-1.0, 1.0, 0.0), Vec3::Y),   // −u und +v
        (Vec3::new(1.0, 1.0, 0.0), Vec3::Y),    // +u und +v
        (Vec3::new(1.0, -1.0, 0.0), Vec3::X),   // +u und −v
        (Vec3::new(-1.0, -1.0, 0.0), -Vec3::Y), // −u und −v
    ] {
        let mut cam = OrbitCamera::default();
        cam.look_along(Vec3::Z, diag);
        assert!(cam.up().dot(diag.normalize()) > 0.9999);
        cam.look_at_normal(Vec3::Z, axes);
        assert!(cam.up().dot(want) > 0.9999, "{diag:?}: up {:?}", cam.up());
    }
    // Kein Gleichstand: die nähere Achse gewinnt, auch wenn sie später in der Reihenfolge steht.
    let mut cam = OrbitCamera::default();
    cam.look_along(Vec3::Z, Vec3::new(1.0, 0.2, 0.0));
    cam.look_at_normal(Vec3::Z, axes);
    assert!(cam.up().dot(Vec3::X) > 0.9999, "up {:?}", cam.up());
}

#[test]
fn window_zoom_fills_the_free_rect() {
    let full = Vec2::new(800.0, 600.0);
    for projection in [Projection::Perspective, Projection::Orthographic] {
        let mut cam = window_cam(projection);
        // Freies Rechteck 500 x 400 ab (100, 50): Mitte (350, 250).
        cam.set_visible(full, (Vec2::new(100.0, 50.0), Vec2::new(500.0, 400.0)));
        let (a, b) = (Vec2::new(200.0, 100.0), Vec2::new(300.0, 150.0));
        let corner = |cam: &OrbitCamera, p: Vec2| {
            let ndc = Vec2::new(2.0 * p.x / full.x - 1.0, 1.0 - 2.0 * p.y / full.y);
            let (o, d) = cam.ray(ndc);
            let vd = cam.view_dir();
            o + d * ((cam.target - o).dot(vd) / d.dot(vd))
        };
        let (wa, wb) = (corner(&cam, a), corner(&cam, b));
        cam.window_zoom(a, b, full);
        let (sa, sb) = (
            cam.project(wa, full).unwrap(),
            cam.project(wb, full).unwrap(),
        );
        let width = (sb.x - sa.x).abs();
        assert!(
            (width - 500.0).abs() <= 1.5,
            "{projection:?}: Breite {width}"
        );
        let mid = (sa + sb) * 0.5;
        assert!(
            (mid - Vec2::new(350.0, 250.0)).abs().max_element() <= 1.5,
            "{projection:?}: Mitte {mid:?}"
        );
    }
}

/// Zoom auf den Zeiger: Der Punkt der Zielebene unter dem Zeiger bleibt dort, in beiden
/// Projektionen und auch, wenn der Abstand an seine Grenze stößt.
#[test]
fn zoom_at_keeps_the_point_under_the_cursor() {
    let viewport = Vec2::new(800.0, 500.0);
    let cursor = Vec2::new(620.0, 130.0);
    for projection in [Projection::Orthographic, Projection::Perspective] {
        for scroll in [120.0, -300.0, 1.0e5] {
            let mut cam = OrbitCamera::from_yaw_pitch(Vec3::new(3.0, -4.0, 5.0), 90.0, 0.6, 0.4);
            cam.projection = projection;
            cam.set_viewport(viewport.x, viewport.y);
            let ndc = Vec2::new(
                2.0 * cursor.x / viewport.x - 1.0,
                1.0 - 2.0 * cursor.y / viewport.y,
            );
            let (o, d) = cam.ray(ndc);
            let view = cam.view_dir();
            let p = o + d * ((cam.target - o).dot(view) / d.dot(view));
            cam.zoom_at(scroll, cursor, viewport);
            assert_ne!(cam.distance, 90.0);
            if scroll < 1.0e4 {
                let q = cam.project(p, viewport).unwrap();
                assert!((q - cursor).length() < 0.05, "{projection:?} {scroll}: {q}");
            } else {
                assert!((cam.target - p).length() < 0.05, "{projection:?}");
            }
        }
    }
}
