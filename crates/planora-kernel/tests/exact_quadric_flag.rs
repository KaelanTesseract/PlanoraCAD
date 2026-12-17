use planora_kernel::{
    Curve, Face, HalfEdge, Loop, Solid, Surface, curve_is_freeform, edge_surface_tol,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec3, Frame, TAU, Tolerance};

fn ring(exact: bool) -> NurbsCurve {
    let c = NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 3.0, 0.0, TAU)
        .unwrap();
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
