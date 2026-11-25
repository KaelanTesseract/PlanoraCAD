use planora_kernel::primitives::{make_box, make_cone, make_cylinder, make_sphere};
use planora_kernel::{
    Curve, Face, Id, Profile, ProfileLoop, Segment, Solid, Surface, extrude, revolve,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, PI, TAU, Tolerance};
use planora_measure::testing::{point_to_curve, point_to_face, point_to_triangle};

const EPS: f64 = 1e-9;

fn find_face(solid: &Solid, pred: impl Fn(&Surface) -> bool) -> Id<Face> {
    solid
        .faces
        .iter()
        .find(|(_, f)| pred(&f.surface))
        .map(|(id, _)| id)
        .expect("Fläche nicht gefunden")
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < EPS, "{a:?} != {b:?}");
}

#[test]
fn point_to_sphere_face() {
    let s = make_sphere(5.0, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| matches!(s, Surface::Sphere { .. }));
    let c = point_to_face(&s, f, DVec3::new(0.0, 0.0, 12.0));
    assert!((c.distance - 7.0).abs() < EPS);
    near(c.b, DVec3::new(0.0, 0.0, 5.0));
}

#[test]
fn point_to_cylinder_side() {
    let s = make_cylinder(5.0, 10.0, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| matches!(s, Surface::Cylinder { .. }));
    let c = point_to_face(&s, f, DVec3::new(20.0, 0.0, 5.0));
    assert!((c.distance - 15.0).abs() < EPS);
    near(c.b, DVec3::new(5.0, 0.0, 5.0));
}

#[test]
fn point_beside_trimmed_face_goes_to_edge() {
    let s = make_box(DVec3::splat(10.0), &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| match s {
        Surface::Plane { frame } => frame.z.z.abs() > 0.5 && (frame.origin.z - 10.0).abs() < 1e-9,
        _ => false,
    });
    let c = point_to_face(&s, f, DVec3::new(15.0, 5.0, 10.0));
    assert!((c.distance - 5.0).abs() < EPS);
    near(c.b, DVec3::new(10.0, 5.0, 10.0));
}

#[test]
fn point_to_circle_edge() {
    let curve = Curve::Circle {
        frame: Frame::WORLD,
        radius: 5.0,
    };
    let c = point_to_curve(
        &curve,
        0.0,
        std::f64::consts::TAU,
        DVec3::new(0.0, 0.0, 12.0),
    );
    assert!((c.distance - 13.0).abs() < EPS);
}

#[test]
fn point_to_line_segment_end() {
    let curve = Curve::Line {
        origin: DVec3::ZERO,
        dir: DVec3::X,
    };
    let c = point_to_curve(&curve, 0.0, 10.0, DVec3::new(13.0, 4.0, 0.0));
    assert!((c.distance - 5.0).abs() < EPS);
    near(c.b, DVec3::new(10.0, 0.0, 0.0));
}

#[test]
fn point_to_triangle_regions() {
    let tri = [
        DVec3::ZERO,
        DVec3::new(4.0, 0.0, 0.0),
        DVec3::new(0.0, 4.0, 0.0),
    ];
    // über der Fläche, an der Kante, an der Ecke
    assert!((point_to_triangle(DVec3::new(1.0, 1.0, 3.0), tri).distance - 3.0).abs() < EPS);
    let edge = point_to_triangle(DVec3::new(3.0, 3.0, 0.0), tri).distance;
    assert!((edge - 2f64.sqrt()).abs() < EPS);
    assert!((point_to_triangle(DVec3::new(-3.0, -4.0, 0.0), tri).distance - 5.0).abs() < EPS);
}

#[test]
fn point_to_ellipse_is_exact() {
    // Punkt auf der Hauptachse außerhalb: nächster Scheitel
    let curve = Curve::Ellipse {
        frame: Frame::WORLD,
        major: 6.0,
        minor: 2.0,
    };
    let c = point_to_curve(
        &curve,
        0.0,
        std::f64::consts::TAU,
        DVec3::new(10.0, 0.0, 0.0),
    );
    assert!((c.distance - 4.0).abs() < EPS);
}

#[test]
fn point_to_circle_arc_uses_end_when_foot_outside() {
    let curve = Curve::Circle {
        frame: Frame::WORLD,
        radius: 5.0,
    };
    // Bogen 0..90 Grad, Punkt gegenüber (-x): nächster Punkt ist ein Ende
    let p = DVec3::new(-10.0, 1.0, 0.0);
    let c = point_to_curve(&curve, 0.0, std::f64::consts::FRAC_PI_2, p);
    let e = DVec3::new(0.0, 5.0, 0.0);
    assert!((c.distance - e.distance(p)).abs() < EPS);
}

/// Vergleichswert: dichte Abtastung, dann Dreiteilungssuche um das beste Stück.
fn brute_force(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> f64 {
    let n = 200_000;
    let step = (t1 - t0) / n as f64;
    let d = |t: f64| curve.point(t).distance(p);
    let (mut bi, mut bd) = (0, f64::INFINITY);
    for i in 0..=n {
        let v = d(t0 + step * i as f64);
        if v < bd {
            (bi, bd) = (i, v);
        }
    }
    let mut lo = (t0 + step * (bi as f64 - 1.0)).max(t0);
    let mut hi = (t0 + step * (bi as f64 + 1.0)).min(t1);
    for _ in 0..200 {
        let a = lo + (hi - lo) / 3.0;
        let b = hi - (hi - lo) / 3.0;
        if d(a) < d(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    d(0.5 * (lo + hi)).min(bd)
}

/// Pinnt `local_minima` und die Halbierung: der Fuß liegt im Inneren des Stücks, Ellipse.
#[test]
fn point_to_ellipse_interior_foot_matches_brute_force() {
    let curve = Curve::Ellipse {
        frame: Frame::WORLD,
        major: 6.0,
        minor: 2.0,
    };
    for p in [
        DVec3::new(3.0, 5.0, 0.0),
        DVec3::new(-2.0, 1.0, 4.0),
        DVec3::new(1.0, -0.5, 0.0),
    ] {
        let c = point_to_curve(&curve, 0.0, TAU, p);
        let r = brute_force(&curve, 0.0, TAU, p);
        assert!((c.distance - r).abs() < EPS, "{p:?}: {} vs {r}", c.distance);
        assert!(curve.point(0.0).distance(p) - c.distance > 1e-3);
        assert!((c.a.distance(c.b) - c.distance).abs() < EPS);
    }
}

/// Pinnt die Nahtverschiebung `t0 + (t - t0).rem_euclid(TAU)`: Bogen 5..7 rad kreuzt die Naht.
#[test]
fn point_to_circle_arc_across_seam_interior_foot() {
    let curve = Curve::Circle {
        frame: Frame::WORLD,
        radius: 5.0,
    };
    let ang: f64 = 6.5; // im Bogen, aber über 2 pi
    let p = DVec3::new(9.0 * ang.cos(), 9.0 * ang.sin(), 0.0);
    let c = point_to_curve(&curve, 5.0, 7.0, p);
    assert!((c.distance - 4.0).abs() < EPS);
    near(c.b, DVec3::new(5.0 * ang.cos(), 5.0 * ang.sin(), 0.0));
    // Lot vor der Naht (t = 5.5) und mit Höhe über der Ebene
    let ang: f64 = 5.5;
    let p = DVec3::new(2.0 * ang.cos(), 2.0 * ang.sin(), 4.0);
    let c = point_to_curve(&curve, 5.0, 7.0, p);
    assert!((c.distance - 5.0).abs() < EPS); // sqrt(3^2 + 4^2)
    // Lot außerhalb des Bogens (Winkel 3.0): nur die Enden zählen, nicht der Lotpunkt
    let p = DVec3::new(9.0 * 3f64.cos(), 9.0 * 3f64.sin(), 0.0);
    let c = point_to_curve(&curve, 5.0, 7.0, p);
    let end = |t: f64| curve.point(t).distance(p);
    assert!((c.distance - end(5.0).min(end(7.0))).abs() < EPS);
    assert!(c.distance > 4.0 + 1e-3);
}

/// Bestätigt die Annahme der Nahtverschiebung: `Curve::project` eines Kreises liegt in (-pi, pi].
#[test]
fn circle_project_range_is_minus_pi_to_pi() {
    let curve = Curve::Circle {
        frame: Frame::WORLD,
        radius: 5.0,
    };
    for a in [0.3f64, 2.0, 3.5, 5.0, 6.5] {
        let t = curve.project(DVec3::new(a.cos(), a.sin(), 0.0));
        assert!(t > -PI - 1e-12 && t <= PI + 1e-12);
        let d = (t - a).rem_euclid(TAU);
        assert!(d < 1e-9 || (TAU - d) < 1e-9);
    }
}

/// NURBS-Kreisbogen (genau): Fuß im Inneren, Punkt außerhalb der Ebene.
#[test]
fn point_to_nurbs_arc_interior_foot() {
    let nurbs = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(0.0, 5.0, 0.0),
        0.2,
        2.0,
    )
    .unwrap();
    let curve = Curve::nurbs(nurbs);
    let ang: f64 = 1.2;
    let p = DVec3::new(9.0 * ang.cos(), 9.0 * ang.sin(), 3.0);
    let c = point_to_curve(&curve, 0.0, 1.0, p);
    assert!((c.distance - 5.0).abs() < 1e-9); // sqrt(4^2 + 3^2)
    near(c.b, DVec3::new(5.0 * ang.cos(), 5.0 * ang.sin(), 0.0));
}

/// Kugel, Punkt neben dem Pol: Formel `|p| - r`.
#[test]
fn point_off_pole_on_sphere_face() {
    let s = make_sphere(5.0, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| matches!(s, Surface::Sphere { .. }));
    let p = DVec3::new(3.0, 4.0, 12.0);
    let c = point_to_face(&s, f, p);
    assert!((c.distance - 8.0).abs() < EPS);
    near(c.b, p * (5.0 / 13.0));
}

/// Pinnt die Kegel-Lotformel (Lot auf die Mantellinie): Mantellinie von (5,0) nach (0,10).
#[test]
fn point_to_cone_face_matches_generator_line_formula() {
    let s = make_cone(5.0, 10.0, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| matches!(s, Surface::Cone { .. }));
    let n = 125f64.sqrt();
    // außen, abseits der Achse
    let c = point_to_face(&s, f, DVec3::new(8.0, 0.0, 6.0));
    assert!((c.distance - 60.0 / n).abs() < EPS);
    near(c.b, DVec3::new(3.2, 0.0, 3.6));
    // innen nahe der Achse
    let c = point_to_face(&s, f, DVec3::new(0.5, 0.0, 6.0));
    assert!((c.distance - 15.0 / n).abs() < EPS);
    near(c.b, DVec3::new(1.7, 0.0, 6.6));
    // genau auf der Achse
    let c = point_to_face(&s, f, DVec3::new(0.0, 0.0, 6.0));
    assert!((c.distance - 20.0 / n).abs() < EPS);
    assert!((c.b.x.hypot(c.b.y) - 1.6).abs() < EPS && (c.b.z - 6.8).abs() < EPS);
    // andere Richtung (-y)
    let c = point_to_face(&s, f, DVec3::new(0.0, -8.0, 6.0));
    assert!((c.distance - 60.0 / n).abs() < EPS);
    near(c.b, DVec3::new(0.0, -3.2, 3.6));
}

/// Pinnt die Behandlung der inneren Schleife: über der Bohrung geht der nächste Punkt zum Rand.
#[test]
fn point_over_hole_goes_to_hole_rim() {
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0)),
        holes: vec![ProfileLoop::circle(DVec2::new(10.0, 10.0), 3.0)],
    };
    let s = extrude(&profile, &Frame::WORLD, 5.0, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| match s {
        Surface::Plane { frame } => frame.z.z.abs() > 0.5 && (frame.origin.z - 5.0).abs() < 1e-9,
        _ => false,
    });
    let c = point_to_face(&s, f, DVec3::new(10.0, 10.0, 9.0));
    assert!((c.distance - 5.0).abs() < EPS); // sqrt(3^2 + 4^2), nicht 4
    assert!((c.b.z - 5.0).abs() < EPS);
    assert!(((c.b.x - 10.0).hypot(c.b.y - 10.0) - 3.0).abs() < EPS);
}

/// Fußpunkt genau auf dem Rand der Fläche (Boundary): gilt als Treffer der Fläche.
#[test]
fn foot_on_boundary_is_accepted() {
    let s = make_box(DVec3::splat(10.0), &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| match s {
        Surface::Plane { frame } => frame.z.z.abs() > 0.5 && (frame.origin.z - 10.0).abs() < 1e-9,
        _ => false,
    });
    let c = point_to_face(&s, f, DVec3::new(10.0, 5.0, 14.0));
    assert!((c.distance - 4.0).abs() < EPS);
    near(c.b, DVec3::new(10.0, 5.0, 10.0));
    // Ecke: Fuß ebenfalls auf dem Rand
    let c = point_to_face(&s, f, DVec3::new(10.0, 10.0, 13.0));
    assert!((c.distance - 3.0).abs() < EPS);
}

/// Torus (R = 10, r = 2): Abstand zur Mittelkreislinie minus r.
#[test]
fn point_to_torus_face() {
    // Kette Achse -> Bogen um (10, 0) (Außenhälfte des Rohrs) -> Achse
    let chain = ProfileLoop {
        start: DVec2::new(0.0, -2.0),
        segments: vec![
            Segment::Line {
                to: DVec2::new(10.0, -2.0),
            },
            Segment::Arc {
                center: DVec2::new(10.0, 0.0),
                sweep: PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, 2.0),
            },
        ],
    };
    let s = revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| matches!(s, Surface::Torus { .. }));
    let c = point_to_face(&s, f, DVec3::new(0.0, -14.0, 2.0));
    assert!((c.distance - (20f64.sqrt() - 2.0)).abs() < EPS);
    assert!((c.b.distance(DVec3::new(0.0, -10.0, 0.0)) - 2.0).abs() < EPS);
}

/// Freiformfläche (NURBS-Mantel eines Zylinders über eine NURBS-Schleife).
#[test]
fn point_to_nurbs_face() {
    let circle = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(0.0, 5.0, 0.0),
        0.0,
        TAU,
    )
    .unwrap();
    let profile = Profile {
        outer: ProfileLoop::nurbs_loop(circle).unwrap(),
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, 10.0, &Tolerance::default()).unwrap();
    let f = find_face(&s, |s| matches!(s, Surface::Nurbs(_)));
    let c = point_to_face(&s, f, DVec3::new(20.0, 0.0, 5.0));
    assert!((c.distance - 15.0).abs() < 1e-7);
    let c = point_to_face(&s, f, DVec3::new(0.0, -12.0, 4.0));
    assert!((c.distance - 7.0).abs() < 1e-7);
    near(c.b, DVec3::new(0.0, -5.0, 4.0));
}
