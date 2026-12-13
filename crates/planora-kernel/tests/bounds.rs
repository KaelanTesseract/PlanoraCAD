//! TP 10 Nacharbeit Task 8 (N1): genaue Hülle eines Körpers (`bounds::exact_bounds`).

mod common;

use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::bounds::{ExactBounds, exact_bounds};
use planora_kernel::primitives::{make_box, make_cylinder, make_sphere, make_torus};
use planora_kernel::*;
use planora_math::{DVec3, Tolerance};

fn tol() -> Tolerance {
    Tolerance::default()
}

fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .unwrap_or_else(|| panic!("keine Kante zwischen {a} und {b}"))
}

fn assert_size(b: &ExactBounds, want: DVec3) {
    let d = ((b.max - b.min) - want).abs().max_element();
    assert!(d < 1e-9, "size {:?}, want {want:?}", b.max - b.min);
}

#[test]
fn cylinder_r15_is_exactly_30_wide() {
    let tol = tol();
    let b = exact_bounds(&make_cylinder(15.0, 10.0, &tol).unwrap(), &[], &tol).unwrap();
    assert_size(&b, DVec3::new(30.0, 30.0, 10.0));
    assert!(b.exact);
}

#[test]
fn sphere_r20_is_40_cubed() {
    let tol = tol();
    let b = exact_bounds(&make_sphere(20.0, &tol).unwrap(), &[], &tol).unwrap();
    assert_size(&b, DVec3::splat(40.0));
    assert!(b.exact);
}

#[test]
fn torus_extremes_inside_the_face() {
    let tol = tol();
    let b = exact_bounds(&make_torus(10.0, 3.0), &[], &tol).unwrap();
    assert_size(&b, DVec3::new(26.0, 26.0, 6.0));
    assert!(b.exact);
}

#[test]
fn filleted_box_keeps_its_box() {
    let tol = tol();
    let k = AnalyticKernel::default();
    let s = k.make_box(DVec3::splat(10.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let blended = k
        .blend(
            &s,
            &BlendRequest {
                edges: vec![BlendEdge {
                    edge: e,
                    first_face: None,
                }],
                kind: BlendKind::Fillet { radius: 2.0 },
                tangent_chain: false,
            },
        )
        .unwrap();
    let b = exact_bounds(&blended.solid, &[], &tol).unwrap();
    assert!(b.min.abs().max_element() < 1e-9, "min {:?}", b.min);
    assert!(
        (b.max - DVec3::splat(10.0)).abs().max_element() < 1e-9,
        "max {:?}",
        b.max
    );
    assert!(b.exact);
}

#[test]
fn nurbs_face_is_not_exact() {
    let tol = tol();
    let mut s = make_box(DVec3::splat(10.0), &tol).unwrap();
    let id = s.faces.iter().next().map(|(id, _)| id).unwrap();
    s.faces[id].surface = common::nurbs_cylinder_surface(DVec3::ZERO, 5.0, 10.0);
    let b = exact_bounds(&s, &[], &tol).unwrap();
    assert!(!b.exact);
}

/// Schlussreview C: Ein Quader, dessen eine Kante eine NURBS-Kurve ist (die Flächen bleiben
/// eben), ist ebenfalls nicht genau.
#[test]
fn box_with_one_nurbs_edge_is_not_exact() {
    use planora_math::nurbs::NurbsCurve;
    let tol = tol();
    let mut s = make_box(DVec3::splat(10.0), &tol).unwrap();
    assert!(exact_bounds(&s, &[], &tol).unwrap().exact, "plain box");
    let id = s.edges.iter().next().map(|(id, _)| id).unwrap();
    let e = &s.edges[id];
    let (a, b) = (e.curve.point(e.t0), e.curve.point(e.t1));
    let line = NurbsCurve::new(1, vec![0.0, 0.0, 1.0, 1.0], vec![a, b], vec![1.0; 2]).unwrap();
    let e = &mut s.edges[id];
    e.curve = Curve::nurbs(line);
    (e.t0, e.t1) = (0.0, 1.0);
    assert!(
        s.faces
            .iter()
            .all(|(_, f)| !matches!(f.surface, Surface::Nurbs(_))),
        "no NURBS face"
    );
    let b = exact_bounds(&s, &[], &tol).unwrap();
    assert!(!b.exact);
    assert_size(&b, DVec3::splat(10.0));
}

#[test]
fn mesh_points_widen_the_hull_and_empty_solid_has_none() {
    let tol = tol();
    let s = make_box(DVec3::splat(10.0), &tol).unwrap();
    let b = exact_bounds(&s, &[DVec3::new(12.0, 0.0, 0.0)], &tol).unwrap();
    assert!((b.max.x - 12.0).abs() < 1e-12);
    assert!(exact_bounds(&Solid::new(), &[], &tol).is_none());
}

/// Task 7: Die Hülle springt über Flächen, deren Extrempunkte schon in der Hülle liegen, ohne
/// Auswertung. Eine Mulde (Kugel, deren Pole abgeschnitten sind) darf die Hülle der Platte nicht
/// ändern, und ein Torus, dessen Äußerstes im Körper liegt, muss es weiter erweitern.
#[test]
fn dish_in_a_plate_keeps_the_plate_and_a_ring_still_widens() {
    use planora_kernel::boolean::{BoolOp, boolean};
    let tol = tol();
    let plate = make_box(DVec3::new(40.0, 40.0, 10.0), &tol).unwrap();
    let at = |x: f64, y: f64, z: f64| planora_math::DMat4::from_translation(DVec3::new(x, y, z));
    let sphere = make_sphere(6.0, &tol)
        .unwrap()
        .transformed(&at(20.0, 20.0, 10.0))
        .unwrap();
    let dished = boolean(&plate, &sphere, BoolOp::Difference, &tol).unwrap();
    let b = exact_bounds(&dished, &[], &tol).unwrap();
    assert!(b.min.abs().max_element() < 1e-9, "min {:?}", b.min);
    assert!((b.max - DVec3::new(40.0, 40.0, 10.0)).abs().max_element() < 1e-9);
    assert!(b.exact);
    // Ein Ring um die Mulde, dessen Außenkreis über die Platte hinausragt: Union erweitert.
    let ring = make_torus(6.0, 2.0)
        .transformed(&at(20.0, 20.0, 9.0))
        .unwrap();
    let joined = boolean(&dished, &ring, BoolOp::Union, &tol).unwrap();
    let b = exact_bounds(&joined, &[], &tol).unwrap();
    // Oberkante des Rings: Mitte 9 + Rohrradius 2 = 11, genau (Torusachse längs der Weltachse).
    assert!(
        (b.max.z - 11.0).abs() < 1e-9,
        "ring top must widen to 11, max {:?}",
        b.max
    );
    assert!(b.exact, "a world-axis torus gives a tight box");
}
