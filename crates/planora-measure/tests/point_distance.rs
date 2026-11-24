use planora_kernel::primitives::{make_box, make_cylinder, make_sphere};
use planora_kernel::{Curve, Face, Id, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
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
