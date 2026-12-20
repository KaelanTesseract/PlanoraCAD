use glam::{Vec2, Vec3};
use planora_render::{CubeRegion, OrbitCamera, ViewFace, current_region};

fn cam(yaw: f32, pitch: f32) -> OrbitCamera {
    OrbitCamera::from_yaw_pitch(Vec3::new(1.0, 2.0, 3.0), 50.0, yaw, pitch)
}

fn finite(c: &OrbitCamera) -> bool {
    c.back().is_finite() && c.up().is_finite() && c.right().is_finite() && c.eye().is_finite()
}

#[test]
fn yaw_pitch_roundtrip() {
    for y in [-3.0_f32, -0.8, 0.0, 2.0] {
        for p in [-1.2_f32, 0.0, 0.5, 1.5] {
            let c = cam(y, p);
            assert!((c.yaw() - y).abs() < 1e-5, "yaw {y} {p}: {}", c.yaw());
            assert!((c.pitch() - p).abs() < 1e-5, "pitch {y} {p}: {}", c.pitch());
        }
    }
}

#[test]
fn top_view_is_exact() {
    let mut c = OrbitCamera::default();
    c.set_view(ViewFace::Top);
    assert!((c.back() - Vec3::Z).length() < 1e-6);
    assert_eq!(
        current_region(&c, 0.01),
        Some(CubeRegion::Face(ViewFace::Top))
    );
}

#[test]
fn free_orbit_matches_constrained_near_equator() {
    // Bei p = 0 stimmen beide Orbits bis auf Rundung überein; bei p = 0.2 weichen sie
    // systembedingt um etwa 2e-3 ab (die Drehachsen unterscheiden sich).
    let mut a = cam(0.3, 0.0);
    let mut b = a;
    a.orbit(5.0, 3.0);
    b.orbit_free(5.0, 3.0);
    assert!(
        (a.back() - b.back()).length() < 1e-3,
        "{:?} {:?}",
        a.back(),
        b.back()
    );
}

#[test]
fn free_orbit_crosses_pole() {
    let mut c = cam(0.3, 1.4);
    c.orbit_free(0.0, 30.0);
    assert!(c.up().z < 0.0);
    assert!(finite(&c));
}

#[test]
fn constrained_orbit_restores_z_up() {
    let mut c = cam(0.3, 1.4);
    c.orbit_free(0.0, 30.0);
    c.orbit(1.0, 0.0);
    assert!(c.right().z.abs() < 1e-5);
    assert!(c.up().z >= 0.0);
    assert!(finite(&c));
}

#[test]
fn orbit_about_keeps_pivot_on_screen() {
    let pivot = Vec3::new(10.0, 5.0, 3.0);
    let size = Vec2::new(800.0, 600.0);
    for free in [true, false] {
        let mut c = cam(0.3, 0.5);
        c.set_viewport(800.0, 600.0);
        let before = c.project(pivot, size).unwrap();
        c.orbit_about(pivot, 40.0, -25.0, free);
        let after = c.project(pivot, size).unwrap();
        assert!(
            (before - after).length() < 0.01,
            "free={free}: {before:?} {after:?}"
        );
    }
}

#[test]
fn look_along_inclined_keeps_z_up() {
    let mut c = OrbitCamera::default();
    // Geneigte Richtung, Aufwärts-Hinweis weicht von +z ab: +z bleibt oben.
    c.look_along(Vec3::new(1.0, 2.0, 1.5), Vec3::X);
    assert!(c.up().z > 0.0);
    assert!(c.right().z.abs() < 1e-6);
    assert!((c.back() - Vec3::new(1.0, 2.0, 1.5).normalize()).length() < 1e-6);
    // Senkrecht: Hinweis gilt, exakt.
    c.look_along(Vec3::Z, Vec3::Y);
    assert!((c.back() - Vec3::Z).length() < 1e-6);
    assert!((c.up() - Vec3::Y).length() < 1e-6);
}
