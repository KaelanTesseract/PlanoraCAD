//! Parallelprojektion der Umlaufkamera: parallele Strahlen, gleicher Maßstab am Ziel,
//! `world_per_pixel`, Einpassen und Tiefenbereich.

use glam::{Vec2, Vec3};
use planora_render::{OrbitCamera, Projection};

const VP: Vec2 = Vec2::new(800.0, 600.0);

fn cam(projection: Projection) -> OrbitCamera {
    let mut c = OrbitCamera::from_yaw_pitch(Vec3::new(10.0, 20.0, 5.0), 100.0, 0.6, 0.4);
    c.aspect = VP.x / VP.y;
    c.visible_aspect = c.aspect;
    c.projection = projection;
    c
}

#[test]
fn ortho_rays_are_parallel() {
    let c = cam(Projection::Orthographic);
    let (o1, d1) = c.ray(Vec2::new(-0.7, 0.3));
    let (o2, d2) = c.ray(Vec2::new(0.5, -0.4));
    assert!((d1 - d2).length() < 1e-6, "{d1:?} {d2:?}");
    assert!((d1 - c.view_dir()).length() < 1e-5);
    assert!((o1 - o2).length() > 1.0);
}

#[test]
fn ortho_project_ray_roundtrip() {
    let c = cam(Projection::Orthographic);
    let p = c.target + c.right() * 17.0 - c.up() * 9.0 + c.view_dir() * 25.0;
    let px = c.project(p, VP).expect("sichtbar");
    let ndc = Vec2::new(px.x / VP.x * 2.0 - 1.0, 1.0 - px.y / VP.y * 2.0);
    let (o, d) = c.ray(ndc);
    let t = (p - o).dot(d);
    // f32 rechnet am Ursprung auf der Nahebene (|near| ~ 1e4) mit ~1e-7 relativ: Toleranz
    // 2e-7 · |near| (etwa 2e-3 bei distance 100).
    let tol = 2e-7 * c.depth_range().0.abs();
    let err = (o + d * t - p).length();
    assert!(err < tol, "{err}");
    assert!(t >= 0.0);
}

fn pixel_len(c: &OrbitCamera) -> f32 {
    let a = c.target - c.right() * 5.0;
    let b = c.target + c.right() * 5.0;
    (c.project(a, VP).unwrap() - c.project(b, VP).unwrap()).length()
}

#[test]
fn switching_projection_keeps_scale_at_target() {
    let p = pixel_len(&cam(Projection::Perspective));
    let o = pixel_len(&cam(Projection::Orthographic));
    assert!((p - o).abs() / p < 0.005, "{p} gegen {o}");
}

#[test]
fn world_per_pixel_matches_projection() {
    for kind in [Projection::Perspective, Projection::Orthographic] {
        let c = cam(kind);
        for depth in [30.0_f32, 100.0, 400.0] {
            let wpp = c.world_per_pixel(depth, VP.y);
            let p = c.eye() + c.view_dir() * depth;
            let q = p + c.right() * wpp;
            let d = c.project(p, VP).unwrap() - c.project(q, VP).unwrap();
            assert!(
                (d.length() - 1.0).abs() < 0.01,
                "{kind:?} {depth}: {}",
                d.length()
            );
        }
    }
}

#[test]
fn ortho_frame_bounds_fits() {
    let mut c = cam(Projection::Orthographic);
    let (lo, hi) = (Vec3::new(-40.0, 5.0, 0.0), Vec3::new(60.0, 35.0, 20.0));
    c.frame_bounds(lo, hi);
    let mut min = Vec2::splat(f32::MAX);
    let mut max = Vec2::splat(f32::MIN);
    for i in 0..8 {
        let p = Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let s = c.project(p, VP).expect("sichtbar");
        assert!(
            s.x >= 0.0 && s.x <= VP.x && s.y >= 0.0 && s.y <= VP.y,
            "{s:?}"
        );
        min = min.min(s);
        max = max.max(s);
    }
    let ext = max - min;
    assert!(ext.x >= 0.7 * VP.x || ext.y >= 0.7 * VP.y, "{ext:?}");
}

#[test]
fn ortho_frame_points_fits() {
    let mut c = cam(Projection::Orthographic);
    let pts = [Vec3::new(-30.0, 0.0, 0.0), Vec3::new(30.0, 20.0, 0.0)];
    c.frame_points(&pts);
    for p in pts {
        let s = c.project(p, VP).expect("sichtbar");
        assert!(
            s.x >= 0.0 && s.x <= VP.x && s.y >= 0.0 && s.y <= VP.y,
            "{s:?}"
        );
    }
}

#[test]
fn ortho_sees_behind_virtual_eye() {
    let c = cam(Projection::Orthographic);
    let p = c.target + c.back() * (2.0 * c.distance);
    let s = c.project(p, VP);
    assert!(s.is_some());
    let clip = c.view_proj() * p.extend(1.0);
    let z = clip.z / clip.w;
    assert!((0.0..=1.0).contains(&z), "Tiefe {z}");
    let (near, far) = c.depth_range();
    assert!(near < 0.0 && far > c.distance);
}

#[test]
fn ortho_free_rectangle_centres_target() {
    let mut c = cam(Projection::Orthographic);
    c.set_visible(
        Vec2::new(1000.0, 600.0),
        (Vec2::new(250.0, 80.0), Vec2::new(500.0, 400.0)),
    );
    let s = c.project(c.target, Vec2::new(1000.0, 600.0)).unwrap();
    assert!((s - Vec2::new(500.0, 280.0)).length() < 0.01, "{s:?}");
}

#[test]
fn shading_eye_far_for_ortho() {
    let p = cam(Projection::Perspective);
    assert_eq!(p.shading_eye(), p.eye());
    let o = cam(Projection::Orthographic);
    let e = o.shading_eye();
    assert!(((e - o.target).length() - 1000.0 * o.distance).abs() < 1.0);
    assert!((e - o.target).normalize().dot(o.back()) > 0.9999);
}

#[test]
fn ortho_ray_hits_points_in_front_of_target_and_behind_virtual_eye() {
    let c = cam(Projection::Orthographic);
    for k in [-1.5_f32, -0.5, 0.0, 0.7, 1.9] {
        // k < 0: zwischen virtuellem Auge und Ziel; k > 1: hinter dem virtuellen Auge.
        let p = c.target + c.back() * (k * c.distance) + c.right() * 3.0 + c.up() * 2.0;
        let px = c.project(p, VP).expect("sichtbar");
        let ndc = Vec2::new(px.x / VP.x * 2.0 - 1.0, 1.0 - px.y / VP.y * 2.0);
        let (o, d) = c.ray(ndc);
        let t = (p - o).dot(d);
        assert!(t >= 0.0, "k {k}: t {t}");
        assert!(
            (o + d * t - p).length() < 2e-7 * c.depth_range().0.abs(),
            "k {k}"
        );
    }
}

#[test]
fn ortho_ray_roundtrip_with_free_rectangle() {
    let mut c = cam(Projection::Orthographic);
    let full = Vec2::new(1000.0, 600.0);
    c.set_visible(full, (Vec2::new(250.0, 80.0), Vec2::new(500.0, 400.0)));
    assert!(c.ndc_offset != Vec2::ZERO);
    let p = c.target + c.right() * 11.0 - c.up() * 6.0 + c.view_dir() * 15.0;
    let px = c.project(p, full).expect("sichtbar");
    let ndc = Vec2::new(px.x / full.x * 2.0 - 1.0, 1.0 - px.y / full.y * 2.0);
    let (o, d) = c.ray(ndc);
    let t = (p - o).dot(d);
    assert!(t >= 0.0);
    assert!((o + d * t - p).length() < 2e-7 * c.depth_range().0.abs());
}
