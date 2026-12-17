use planora_kernel::boolean::{SurfaceIntersection, cylinder_cylinder_for_tests};
use planora_kernel::{
    Curve, Face, HalfEdge, Loop, Solid, Surface, curve_is_freeform, edge_surface_tol,
    exact_on_quadrics,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec3, Frame, TAU, Tolerance};

fn ring(exact: bool) -> NurbsCurve {
    let c =
        NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 3.0, 0.0, TAU).unwrap();
    if exact { c.with_exact_quadric() } else { c }
}

fn solid_with(curve: Curve) -> Solid {
    let mut s = Solid::new();
    let v = s.add_vertex(curve.point(0.0));
    let e = s.add_edge(curve, 0.0, 1.0, v, v);
    s.add_face(Face {
        surface: Surface::Plane {
            frame: Frame::WORLD,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![HalfEdge {
                edge: e,
                forward: true,
            }],
        },
        inner: vec![],
        patch: None,
        tag: None,
    });
    s
}

#[test]
fn transformed_keeps_exact_quadric() {
    let s = solid_with(Curve::nurbs(ring(true)));
    let m = DMat4::from_rotation_x(0.7) * DMat4::from_translation(DVec3::new(1.0, 2.0, 3.0));
    let t = s.transformed(&m).unwrap();
    let (_, e) = t.edges.iter().next().unwrap();
    let Curve::Nurbs(n) = &e.curve else {
        panic!("expected a NURBS edge");
    };
    assert!(n.is_exact_quadric());
    assert!(!curve_is_freeform(&e.curve));
}

#[test]
fn unflagged_nurbs_stays_freeform() {
    assert!(curve_is_freeform(&Curve::nurbs(ring(false))));
    assert!(!curve_is_freeform(&Curve::Line {
        origin: DVec3::ZERO,
        dir: DVec3::X
    }));
}

#[test]
fn edge_tolerance_of_an_exact_curve_is_linear() {
    let tol = Tolerance::default();
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let exact = Curve::nurbs(ring(true));
    let plain = Curve::nurbs(ring(false));
    assert_eq!(edge_surface_tol(&exact, &cyl, &tol), tol.linear);
    assert_eq!(edge_surface_tol(&plain, &cyl, &tol), 1e-5);
}

/// Bohrung r = 4 mit Achse X quer durch die Welle r = 10 mit Achse Z (Fall 1 der Querbohrung).
fn cross_hole_curves() -> (Surface, Surface, Vec<NurbsCurve>) {
    let hole = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let (res, _) =
        cylinder_cylinder_for_tests(&Frame::WORLD, 10.0, &hole, 4.0, &Tolerance::default());
    let SurfaceIntersection::Curves(cs) = res else {
        panic!("expected curves, got {res:?}");
    };
    let curves = cs
        .iter()
        .map(|c| match c {
            Curve::Nurbs(n) => (**n).clone(),
            other => panic!("expected a NURBS curve, got {other:?}"),
        })
        .collect();
    (
        Surface::Cylinder {
            frame: Frame::WORLD,
            radius: 10.0,
        },
        Surface::Cylinder {
            frame: hole,
            radius: 4.0,
        },
        curves,
    )
}

#[test]
fn exact_on_quadrics_accepts_the_cross_hole_curves() {
    let tol = Tolerance::default();
    let (a, b, curves) = cross_hole_curves();
    assert_eq!(curves.len(), 2);
    for c in &curves {
        assert!(exact_on_quadrics(c, &a, &b, &tol));
        assert!(exact_on_quadrics(c, &b, &a, &tol));
    }
    // Ein Kreis auf Zylinder und Kugel desselben Radius (beide Quadriken).
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let sphere = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    assert!(exact_on_quadrics(&ring(false), &cyl, &sphere, &tol));
}

#[test]
fn exact_on_quadrics_refuses_curves_off_a_surface() {
    let tol = Tolerance::default();
    let (a, b, curves) = cross_hole_curves();
    // Entlang der Wellenachse verschoben: bleibt auf der Welle, liegt 2 · tol.linear neben der
    // Bohrung.
    let shift = DVec3::Z * 2.0 * tol.linear;
    for c in &curves {
        let moved = c.transformed(|p| p + shift).unwrap();
        assert!(!exact_on_quadrics(&moved, &a, &b, &tol));
    }
    // Ein Kontrollpunkt des Kreises um 1e-4 nach außen verschoben: Die Kurve weicht nur
    // zwischen den Enden ab, die Prüfpunkte finden es.
    let c = ring(false);
    let mut points = c.control_points().to_vec();
    let p = points[2];
    points[2] = p + p.normalize() * 1e-4;
    let bent = NurbsCurve::new(
        c.degree(),
        c.knots().knots().to_vec(),
        points,
        c.weights().to_vec(),
    )
    .unwrap();
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let sphere = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    assert!(!exact_on_quadrics(&bent, &cyl, &sphere, &tol));
}

#[test]
fn exact_on_quadrics_needs_cylinder_cone_or_sphere() {
    let tol = Tolerance::default();
    let c = ring(false);
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let cone = Surface::Cone {
        frame: Frame::WORLD,
        radius: 3.0,
        slope: 0.5,
    };
    assert!(exact_on_quadrics(&c, &cyl, &cone, &tol));
    // Ebene und Torus zählen nicht, auch wenn der Kreis genau auf ihnen liegt.
    let plane = Surface::Plane {
        frame: Frame::WORLD,
    };
    let torus = Surface::Torus {
        frame: Frame::WORLD,
        major: 2.0,
        minor: 1.0,
    };
    assert!(!exact_on_quadrics(&c, &cyl, &plane, &tol));
    assert!(!exact_on_quadrics(&c, &torus, &cyl, &tol));
}
