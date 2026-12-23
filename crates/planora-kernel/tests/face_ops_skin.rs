//! Träger und Abstandsregel der Schale (Teilprojekt 13, Entwurf §5.1).

use planora_kernel::face_ops::{Corner, Side, SkinRule, offset_surface, tangent_faces};
use planora_kernel::*;
use planora_math::{DVec2, DVec3, Frame, PI, Tolerance};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn tol() -> Tolerance {
    Tolerance::default()
}

fn v3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Quader 40×30×20 mit Ecke im Ursprung.
fn quader() -> Solid {
    prisma(ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(40.0, 30.0)))
}

fn prisma(outer: ProfileLoop) -> Solid {
    let p = Profile {
        outer,
        holes: vec![],
    };
    k().extrude(&p, &Frame::WORLD, 20.0).unwrap()
}

/// Quader mit senkrechten Kanten vom Radius `r`.
fn quader_r(r: f64) -> Solid {
    let (w, h) = (40.0, 30.0);
    let p = DVec2::new;
    let line = |x, y| Segment::Line { to: p(x, y) };
    let arc = |x, y| Segment::Arc {
        center: p(x, y),
        sweep: PI / 2.0,
    };
    prisma(ProfileLoop {
        start: p(r, 0.0),
        segments: vec![
            line(w - r, 0.0),
            arc(w - r, r),
            line(w, h - r),
            arc(w - r, h - r),
            line(r, h),
            arc(r, h - r),
            line(0.0, r),
            arc(r, r),
        ],
    })
}

/// Fläche, deren Außennormale `n` ist und die `p` enthält.
fn face_at(s: &Solid, p: DVec3, n: DVec3) -> Id<Face> {
    s.faces
        .iter()
        .find(|(_, f)| {
            let (u, v) = f.surface.project(p);
            let m = f.surface.normal(u, v) * if f.same_sense { 1.0 } else { -1.0 };
            f.surface.implicit(p).abs() < 1e-6 && m.dot(n) > 0.999
        })
        .map(|(id, _)| id)
        .expect("Fläche nicht gefunden")
}

#[test]
fn offset_keeps_kind() {
    let frame = Frame::WORLD;
    let cyl = |radius| Surface::Cylinder { frame, radius };
    let radius = |s: Option<Surface>| match s {
        Some(Surface::Cylinder { radius, .. }) => radius,
        o => panic!("kein Zylinder: {o:?}"),
    };
    assert!((radius(offset_surface(&cyl(5.0), true, -2.0)) - 3.0).abs() < 1e-12);
    assert!((radius(offset_surface(&cyl(4.0), false, -2.0)) - 6.0).abs() < 1e-12);
    assert!(offset_surface(&cyl(1.0), true, -2.0).is_none());

    let cone = Surface::Cone {
        frame,
        radius: 10.0,
        slope: -0.25,
    };
    let moved = offset_surface(&cone, true, -2.0).unwrap();
    let Surface::Cone { slope, .. } = moved else {
        panic!("kein Kegel: {moved:?}");
    };
    assert!((slope + 0.25).abs() < 1e-12);
    let p = cone.point(0.7, 3.0) - cone.normal(0.7, 3.0) * 2.0;
    assert!(moved.implicit(p).abs() < 1e-9);

    // Kegel, dessen Radius bei v = 0 negativ würde: Die Spitze wandert mit.
    let tip = Surface::Cone {
        frame,
        radius: 1.0,
        slope: 0.5,
    };
    let moved = offset_surface(&tip, true, -2.0).unwrap();
    let p = tip.point(0.7, 30.0) - tip.normal(0.7, 30.0) * 2.0;
    assert!(moved.implicit(p).abs() < 1e-9);
    assert!(matches!(moved, Surface::Cone { radius, .. } if radius > 0.0));

    let torus = Surface::Torus {
        frame,
        major: 20.0,
        minor: 6.0,
    };
    match offset_surface(&torus, true, -2.0) {
        Some(Surface::Torus { major, minor, .. }) => assert_eq!((major, minor), (20.0, 4.0)),
        o => panic!("kein Torus: {o:?}"),
    }

    let plane = offset_surface(&Surface::Plane { frame }, false, -2.0).unwrap();
    assert!(plane.implicit(v3(3.0, 4.0, 2.0)).abs() < 1e-12);
}

#[test]
fn box_rule() {
    let s = quader();
    let top = face_at(&s, v3(20.0, 15.0, 20.0), DVec3::Z);
    let r = SkinRule::new(&s, &[top], 2.0, Side::Inside, Corner::Sharp, &tol());
    assert!(r.contains(v3(2.1, 15.0, 19.9)));
    assert!(!r.contains(v3(1.9, 15.0, 10.0)));
    assert!(!r.contains(v3(20.0, 15.0, 1.9)));
    assert!(!r.contains(v3(20.0, 15.0, 20.1)));
}

#[test]
fn pin_rule() {
    let pin = k()
        .extrude(
            &Profile {
                outer: ProfileLoop::circle(DVec2::new(20.0, 15.0), 1.5),
                holes: vec![],
            },
            &Frame {
                origin: v3(0.0, 0.0, 20.0),
                ..Frame::WORLD
            },
            10.0,
        )
        .unwrap();
    let s = k().boolean(&quader(), &pin, BoolOp::Union).unwrap();
    let bottom = face_at(&s, v3(20.0, 15.0, 0.0), -DVec3::Z);
    let r = SkinRule::new(&s, &[bottom], 2.0, Side::Inside, Corner::Sharp, &tol());
    assert!(r.contains(v3(20.0, 15.0, 17.9)));
    assert!(!r.contains(v3(20.0, 15.0, 18.1)));
    assert!(!r.contains(v3(20.0, 15.0, 25.0)));
    // Neben der Achse gilt dasselbe.
    assert!(r.contains(v3(20.4, 15.3, 17.9)));
    assert!(!r.contains(v3(20.4, 15.3, 18.1)));
}

#[test]
fn reflex_corner() {
    let p = DVec2::new;
    let s = prisma(
        ProfileLoop::polygon(&[
            p(0.0, 0.0),
            p(40.0, 0.0),
            p(40.0, 15.0),
            p(20.0, 15.0),
            p(20.0, 30.0),
            p(0.0, 30.0),
        ])
        .unwrap(),
    );
    let top = face_at(&s, v3(10.0, 10.0, 20.0), DVec3::Z);
    let rule = |c| SkinRule::new(&s, &[top], 2.0, Side::Inside, c, &tol());
    let (sharp, round) = (rule(Corner::Sharp), rule(Corner::Round));
    assert!(!sharp.contains(v3(18.3, 13.3, 10.0)));
    assert!(round.contains(v3(18.3, 13.3, 10.0)));
    assert!(!sharp.contains(v3(18.9, 13.9, 10.0)));
    assert!(!round.contains(v3(18.9, 13.9, 10.0)));
}

#[test]
fn smooth_edge_to_removed() {
    let s = quader_r(5.0);
    let side = face_at(&s, v3(40.0, 15.0, 10.0), DVec3::X);
    let r = SkinRule::new(&s, &[side], 2.0, Side::Inside, Corner::Sharp, &tol());
    assert!(r.contains(v3(39.9, 5.1, 10.0)));
    assert!(!r.contains(v3(39.9, 4.9, 10.0)));
}

#[test]
fn outside_box() {
    let s = quader();
    let top = face_at(&s, v3(20.0, 15.0, 20.0), DVec3::Z);
    let rule = |c| SkinRule::new(&s, &[top], 2.0, Side::Outside, c, &tol());
    let (sharp, round) = (rule(Corner::Sharp), rule(Corner::Round));
    assert!(sharp.contains(v3(-1.0, -1.0, 19.0)));
    assert!(round.contains(v3(-1.0, -1.0, 19.0)));
    assert!(sharp.contains(v3(-1.9, -1.9, 10.0)));
    assert!(!round.contains(v3(-1.9, -1.9, 10.0)));
    assert!(!sharp.contains(v3(-1.0, 15.0, 20.5)));
    assert!(!sharp.contains(v3(20.0, 15.0, 10.0)));
}

#[test]
fn tangent_faces_follow_smooth_edges() {
    let s = quader_r(5.0);
    let side = face_at(&s, v3(40.0, 15.0, 10.0), DVec3::X);
    assert_eq!(tangent_faces(&s, side, &tol()).len(), 8);
    let s = quader();
    let side = face_at(&s, v3(40.0, 15.0, 10.0), DVec3::X);
    assert_eq!(tangent_faces(&s, side, &tol()), vec![side]);
}

/// Eine Ecke am Bohrungsrand sperrt nichts, was hinter der Bohrungswand liegt.
#[test]
fn corner_does_not_reach_behind_a_face() {
    let bore = k()
        .extrude(
            &Profile {
                outer: ProfileLoop::circle(DVec2::new(20.0, 15.0), 4.0),
                holes: vec![],
            },
            &Frame {
                origin: v3(0.0, 0.0, -5.0),
                ..Frame::WORLD
            },
            30.0,
        )
        .unwrap();
    let s = k().boolean(&quader(), &bore, BoolOp::Difference).unwrap();
    let r = SkinRule::new(&s, &[], 5.0, Side::Outside, Corner::Sharp, &tol());
    // Auf der Höhe der Naht (y = 15), knapp außerhalb der Wand vor x = 40.
    assert!(!r.contains(v3(45.001, 15.0, -4.9999)));
    assert!(r.contains(v3(44.999, 15.0, -4.9)));
}

/// Flacher Bogen als Rand (R = 1000, 15°): Nahe der Bogenmitte liegt der Punkt noch im Deckel,
/// obwohl das Randpolygon dort fast 1 mm zu kurz ist.
#[test]
fn face_reaches_up_to_a_flat_arc() {
    let (r, half) = (1000.0_f64, 7.5_f64.to_radians());
    let (x, sag) = (r * half.sin(), r * (1.0 - half.cos()));
    let p = DVec2::new;
    let outer = ProfileLoop {
        start: p(-x, 0.0),
        segments: vec![
            Segment::Line { to: p(x, 0.0) },
            Segment::Line { to: p(x, 40.0) },
            Segment::Arc {
                center: p(0.0, 40.0 + sag - r),
                sweep: 2.0 * half,
            },
            Segment::Line { to: p(-x, 0.0) },
        ],
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    let s = k().extrude(&profile, &Frame::WORLD, 10.0).unwrap();
    let rule = SkinRule::new(&s, &[], 0.5, Side::Inside, Corner::Sharp, &tol());
    // 0,7 vom Bogen, 0,2 unter dem Deckel: in der Wand; 0,7 darunter: im Hohlraum.
    let y = 40.0 + sag - 0.7;
    assert!(!rule.contains(v3(1.0, y, 9.8)));
    assert!(rule.contains(v3(1.0, y, 9.3)));
}

/// Punkte genau auf einer Körperfläche gehören zum gewachsenen Körper, auch wenn sie durch
/// Rundung um Bruchteile der Toleranz vor oder hinter ihr liegen.
#[test]
fn points_on_a_face_belong_to_the_grown_body() {
    let s = quader();
    let r = SkinRule::new(&s, &[], 2.0, Side::Outside, Corner::Round, &tol());
    for z in [-1e-15, 0.0, 1e-15, -1e-9, 1e-9] {
        assert!(r.body(v3(18.0, 15.0, z)), "z = {z}");
    }
}
