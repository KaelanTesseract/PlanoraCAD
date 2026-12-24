//! Kamera mit sichtbarem Bereich: Die Bildmitte liegt in der Mitte des freien Rechtecks
//! zwischen den Feldern (Verschiebung in normierten Gerätekoordinaten nach der Perspektive).

use glam::{Vec2, Vec3};
use planora_render::{OrbitCamera, Projection};

const FULL: Vec2 = Vec2::new(1000.0, 600.0);
const VIS_MIN: Vec2 = Vec2::new(250.0, 80.0);
const VIS_SIZE: Vec2 = Vec2::new(500.0, 400.0);

fn cam() -> OrbitCamera {
    OrbitCamera::from_yaw_pitch(Vec3::new(10.0, 20.0, 5.0), 100.0, 0.6, 0.4)
}

fn visible_cam() -> OrbitCamera {
    let mut c = cam();
    c.set_visible(FULL, (VIS_MIN, VIS_SIZE));
    c
}

/// Einfacher Zufallsgenerator (deterministisch, ohne Abhängigkeit).
fn lcg(seed: &mut u64) -> f32 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*seed >> 33) as f32) / ((1u64 << 31) as f32)
}

#[test]
fn set_visible_sets_the_fields() {
    let c = visible_cam();
    assert!((c.aspect - FULL.x / FULL.y).abs() < 1e-6);
    assert!((c.visible_aspect - VIS_SIZE.x / VIS_SIZE.y).abs() < 1e-6);
    assert!((c.visible_height_fraction - VIS_SIZE.y / FULL.y).abs() < 1e-6);
    // Mitte (500, 280): waagerecht mittig, 20 px über der Fenstermitte (y nach oben).
    assert!((c.ndc_offset - Vec2::new(0.0, 20.0 / 300.0)).length() < 1e-6);
    // Nach rechts versetztes Rechteck: Mitte (550, 280).
    let mut r = cam();
    r.set_visible(FULL, (Vec2::new(300.0, 80.0), VIS_SIZE));
    assert!(
        (r.ndc_offset - Vec2::new(0.1, 20.0 / 300.0)).length() < 1e-6,
        "{:?}",
        r.ndc_offset
    );
    let mut d = c;
    d.clear_visible();
    assert_eq!(d.ndc_offset, Vec2::ZERO);
    assert_eq!(d.visible_aspect, d.aspect);
    assert_eq!(d.visible_height_fraction, 1.0);
}

#[test]
fn target_projects_to_the_centre_of_the_visible_rect() {
    let c = visible_cam();
    let px = c.project(c.target, FULL).unwrap();
    assert!(
        (px - Vec2::new(500.0, 280.0)).length() < 1e-3,
        "{px:?} statt (500, 280)"
    );
    // Waagerecht unsymmetrisch: prüft das Vorzeichen in x.
    let mut r = cam();
    r.set_visible(FULL, (Vec2::new(300.0, 80.0), VIS_SIZE));
    let px = r.project(r.target, FULL).unwrap();
    assert!(
        (px - Vec2::new(550.0, 280.0)).length() < 1e-3,
        "{px:?} statt (550, 280)"
    );
}

#[test]
fn ray_and_project_agree_with_offset() {
    let c = visible_cam();
    let mut seed = 7;
    for _ in 0..20 {
        let p = c.target
            + Vec3::new(
                lcg(&mut seed) * 60.0 - 30.0,
                lcg(&mut seed) * 60.0 - 30.0,
                lcg(&mut seed) * 60.0 - 30.0,
            );
        let px = c.project(p, FULL).unwrap();
        let ndc = Vec2::new(px.x / FULL.x * 2.0 - 1.0, 1.0 - px.y / FULL.y * 2.0);
        let (origin, dir) = c.ray(ndc);
        let to_p = p - origin;
        let off_axis = to_p - dir * to_p.dot(dir);
        assert!(off_axis.length() < 1e-4, "{p:?}: Abstand {off_axis:?}");
    }
}

#[test]
fn zero_offset_changes_nothing() {
    let before = cam();
    // Bisherige Rechnung ohne Versatz, bitgleich.
    let (near, far) = (
        (before.distance * 0.01).max(0.001),
        before.distance * 100.0 + 10_000.0,
    );
    let old = glam::camera::rh::proj::directx::perspective(before.fov_y, before.aspect, near, far)
        * before.view();
    assert_eq!(before.view_proj().to_cols_array(), old.to_cols_array());
    let mut c = before;
    c.set_visible(FULL, (VIS_MIN, VIS_SIZE));
    c.aspect = before.aspect;
    c.clear_visible();
    assert_eq!(
        c.view_proj().to_cols_array(),
        before.view_proj().to_cols_array()
    );
    let ndc = before.view_proj().project_point3(before.target);
    assert!(ndc.x.abs() < 1e-4 && ndc.y.abs() < 1e-4);
    // Ohne Versatz folgt das sichtbare Seitenverhältnis dem Fenster.
    let mut d = OrbitCamera::default();
    d.set_viewport(300.0, 100.0);
    assert!((d.visible_aspect - 3.0).abs() < 1e-6);
    // Mit Versatz bleibt das freie Rechteck stehen.
    let mut e = visible_cam();
    e.set_viewport(800.0, 600.0);
    assert!((e.visible_aspect - VIS_SIZE.x / VIS_SIZE.y).abs() < 1e-6);
}

#[test]
fn frame_bounds_fits_the_box_inside_the_visible_rect() {
    let mut c = visible_cam();
    let (min, max) = (Vec3::splat(-50.0), Vec3::splat(50.0));
    c.frame_bounds(min, max);
    let vis_max = VIS_MIN + VIS_SIZE;
    let mut closest = f32::MAX;
    for i in 0..8 {
        let corner = Vec3::new(
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        );
        let px = c.project(corner, FULL).unwrap();
        let margin = (px - VIS_MIN).min(vis_max - px).min_element();
        assert!(margin >= 0.0, "Ecke {corner:?} bei {px:?} außerhalb");
        let rel = ((px - VIS_MIN) / VIS_SIZE)
            .min((vis_max - px) / VIS_SIZE)
            .min_element();
        closest = closest.min(rel);
    }
    assert!(closest <= 0.15, "Würfel zu klein im Bild: Rand {closest}");
}

#[test]
fn pan_scale_is_unchanged_by_the_offset() {
    let mut plain = cam();
    plain.aspect = FULL.x / FULL.y;
    let mut offset = visible_cam();
    plain.pan(30.0, -12.0, FULL.y);
    offset.pan(30.0, -12.0, FULL.y);
    assert!((plain.target - offset.target).length() < 1e-5);
}

#[test]
fn frame_points_fills_the_visible_rect_and_keeps_the_view_direction() {
    // Ein ebenes Rechteck 80 × 30, senkrecht von vorne (Blick entlang +y) und schräg gesehen.
    let rect = [
        Vec3::new(40.0, 7.0, -3.0),
        Vec3::new(120.0, 7.0, -3.0),
        Vec3::new(120.0, 7.0, 27.0),
        Vec3::new(40.0, 7.0, 27.0),
    ];
    for (yaw, pitch, plain) in [
        (-std::f32::consts::FRAC_PI_2, 0.0_f32, true),
        (-1.2, 0.3, false),
    ] {
        for visible in [true, false] {
            let mut c = cam();
            c.set_yaw(yaw);
            c.set_pitch(pitch);
            if visible {
                c.set_visible(FULL, (VIS_MIN, VIS_SIZE));
            } else {
                c.set_viewport(FULL.x, FULL.y);
            }
            c.frame_points(&rect);
            // Die Ausrichtung ist ein Quaternion: Winkel stimmen nur auf Rundung genau.
            assert!(
                (c.yaw() - yaw).abs() < 1e-5 && (c.pitch() - pitch).abs() < 1e-5,
                "Blickrichtung bleibt"
            );
            let (min, size) = if visible {
                (VIS_MIN, VIS_SIZE)
            } else {
                (Vec2::ZERO, FULL)
            };
            let pts: Vec<Vec2> = rect.iter().map(|p| c.project(*p, FULL).unwrap()).collect();
            let lo = pts.iter().fold(pts[0], |a, p| a.min(*p));
            let hi = pts.iter().fold(pts[0], |a, p| a.max(*p));
            assert!(lo.x >= min.x - 0.5 && lo.y >= min.y - 0.5, "{lo:?}");
            assert!(
                hi.x <= min.x + size.x + 0.5 && hi.y <= min.y + size.y + 0.5,
                "{hi:?}"
            );
            let centre = (lo + hi) * 0.5;
            if plain {
                assert!((centre - (min + size * 0.5)).length() < 0.5, "{centre:?}");
                // Rand 15 %: Die begrenzende Richtung ist zu 1/1,15 gefüllt.
                let fill = ((hi.x - lo.x) / size.x).max((hi.y - lo.y) / size.y);
                assert!((fill - 1.0 / 1.15).abs() < 1e-3, "{fill}");
            }
        }
    }
    // Ohne Punkte (oder nur ungültige) bleibt die Kamera, wie sie ist.
    let mut c = cam();
    c.frame_points(&[]);
    c.frame_points(&[Vec3::NAN]);
    assert_eq!(c, cam());
}

/// Die kleinere sichtbare Kante am Blickziel, mit und ohne freies Rechteck, in beiden Projektionen.
#[test]
fn visible_extent_is_the_shorter_edge_at_the_target() {
    for projection in [Projection::Perspective, Projection::Orthographic] {
        let mut c = cam();
        c.projection = projection;
        c.set_viewport(FULL.x, FULL.y);
        let full = c.view_height();
        assert!((c.visible_extent() - full).abs() < 1e-3, "{projection:?}");
        c.set_viewport(300.0, 600.0);
        assert!((c.visible_extent() - full * 0.5).abs() < 1e-3);
        c.set_visible(FULL, (VIS_MIN, VIS_SIZE));
        assert!((c.visible_extent() - full * 400.0 / 600.0).abs() < 1e-3);
        c.set_visible(FULL, (VIS_MIN, Vec2::new(300.0, 400.0)));
        assert!((c.visible_extent() - full * 0.5).abs() < 1e-3);
        // Gemessen am Bild: zwei Punkte am Ziel, so weit auseinander wie die Kante.
        let half = c.right() * c.visible_extent() * 0.5;
        let a = c.project(c.target - half, FULL).unwrap();
        let b = c.project(c.target + half, FULL).unwrap();
        assert!(((b - a).length() - 300.0).abs() < 0.1, "{projection:?}");
    }
}
