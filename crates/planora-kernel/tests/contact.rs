//! Berührprüfung (`coincident_contacts`): Flächen an Flächen auf derselben Trägerfläche.

use planora_kernel::boolean::{BooleanError, coincident_contacts, coincident_contacts_cancellable};
use planora_kernel::*;
use planora_math::*;
use std::sync::atomic::AtomicBool;

const CHORD: f64 = 0.01;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64, at: DVec3) -> Solid {
    moved(&k().make_box(DVec3::splat(size)).unwrap(), at)
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

fn cuboid(min: DVec3, size: DVec3) -> Solid {
    moved(&k().make_box(size).unwrap(), min)
}

/// Fläche des geschlossenen Linienzugs (Anfangspunkt am Ende wiederholt) in der Ebene
/// `x = const` (Projektion auf y und z).
fn area_yz(poly: &[DVec3]) -> f64 {
    assert_eq!(poly.first(), poly.last(), "outline is not closed");
    poly.windows(2)
        .map(|w| {
            let (p, q) = (w[0], w[1]);
            p.y * q.z - q.y * p.z
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

#[test]
fn boxes_face_to_face_touch() {
    let a = cube(10.0, DVec3::ZERO);
    let b = cuboid(DVec3::new(10.0, 0.0, 0.0), DVec3::splat(10.0));
    let r = coincident_contacts(&a, &b, &tol(), CHORD).unwrap();
    assert!(!r.unsupported_surfaces);
    assert!(!r.outlines.is_empty());
    for p in r.outlines.iter().flatten() {
        assert!(
            (p.x - 10.0).abs() < 1e-9,
            "Punkt neben der Berührebene: {p}"
        );
    }
    let total: f64 = r.outlines.iter().map(|o| area_yz(o)).sum();
    assert!((total - 100.0).abs() < 1e-6, "Fläche {total}");
}

#[test]
fn boxes_apart_do_not_touch() {
    let a = cube(10.0, DVec3::ZERO);
    let b = cube(10.0, DVec3::new(11.0, 0.0, 0.0));
    let r = coincident_contacts(&a, &b, &tol(), CHORD).unwrap();
    assert!(r.outlines.is_empty());
}

#[test]
fn boxes_touch_only_at_an_edge() {
    let a = cube(10.0, DVec3::ZERO);
    let b = cube(10.0, DVec3::new(10.0, 10.0, 0.0));
    let r = coincident_contacts(&a, &b, &tol(), CHORD).unwrap();
    assert!(r.outlines.is_empty());
}

#[test]
fn boxes_touching_partly_report_only_the_shared_part() {
    let a = cube(10.0, DVec3::ZERO);
    let b = cuboid(DVec3::new(10.0, 5.0, 2.0), DVec3::new(10.0, 10.0, 10.0));
    let r = coincident_contacts(&a, &b, &tol(), CHORD).unwrap();
    let total: f64 = r.outlines.iter().map(|o| area_yz(o)).sum();
    assert!((total - 5.0 * 8.0).abs() < 1e-6, "Fläche {total}");
}

#[test]
fn overlapping_boxes_sharing_a_face_with_same_normal() {
    let big = cube(20.0, DVec3::ZERO);
    let small = cuboid(DVec3::new(5.0, 5.0, 0.0), DVec3::splat(5.0));
    let r = coincident_contacts(&big, &small, &tol(), CHORD).unwrap();
    assert!(r.outlines.is_empty());
}

fn cylinder(radius: f64, height: f64, at: DVec3) -> Solid {
    moved(&k().make_cylinder(radius, height).unwrap(), at)
}

#[test]
fn shaft_in_hole_same_radius() {
    let plate = cuboid(DVec3::new(-10.0, -10.0, 0.0), DVec3::new(20.0, 20.0, 10.0));
    let hole = cylinder(5.0, 14.0, DVec3::new(0.0, 0.0, -2.0));
    let plate = k().boolean(&plate, &hole, BoolOp::Difference).unwrap();
    let shaft = cylinder(5.0, 14.0, DVec3::new(0.0, 0.0, -2.0));
    let r = coincident_contacts(&plate, &shaft, &tol(), CHORD).unwrap();
    assert!(!r.outlines.is_empty());
    assert!(!r.unsupported_surfaces);
}

#[test]
fn shaft_in_hole_with_clearance_does_not_touch() {
    let plate = cuboid(DVec3::new(-10.0, -10.0, 0.0), DVec3::new(20.0, 20.0, 10.0));
    let hole = cylinder(5.0, 14.0, DVec3::new(0.0, 0.0, -2.0));
    let plate = k().boolean(&plate, &hole, BoolOp::Difference).unwrap();
    let shaft = cylinder(4.9, 14.0, DVec3::new(0.0, 0.0, -2.0));
    let r = coincident_contacts(&plate, &shaft, &tol(), CHORD).unwrap();
    assert!(r.outlines.is_empty());
}

#[test]
fn ball_in_socket() {
    let block = cuboid(DVec3::ZERO, DVec3::splat(20.0));
    let ball = moved(&k().make_sphere(5.0).unwrap(), DVec3::new(10.0, 10.0, 20.0));
    let block = k().boolean(&block, &ball, BoolOp::Difference).unwrap();
    let r = coincident_contacts(&block, &ball, &tol(), CHORD).unwrap();
    assert!(!r.outlines.is_empty());
    assert!(!r.unsupported_surfaces);
}

#[test]
fn cone_in_cone_seat() {
    // Kegel mit Spitze unten: Grundkreis bei z = 12, Spitze bei z = 2.
    let cone = || {
        let c = k().make_cone(7.0, 10.0).unwrap();
        let c = k().transform(&c, &DMat4::from_rotation_x(PI)).unwrap();
        moved(&c, DVec3::new(10.0, 10.0, 12.0))
    };
    let block = cuboid(DVec3::ZERO, DVec3::new(20.0, 20.0, 10.0));
    let block = k().boolean(&block, &cone(), BoolOp::Difference).unwrap();
    let r = coincident_contacts(&block, &cone(), &tol(), CHORD).unwrap();
    assert!(!r.outlines.is_empty());
    assert!(!r.unsupported_surfaces);
}

#[test]
fn torus_pair_is_reported_unsupported() {
    // Scheibe mit gerundeter Kante: ein Torusstück als Mantelrand (Profile müssen die Achse
    // berühren, ein ganzer Torus lässt sich nicht drehen).
    let ring = || {
        let chain = ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(3.0, 0.0),
                },
                Segment::Arc {
                    center: DVec2::new(3.0, 1.0),
                    sweep: PI / 2.0,
                },
                Segment::Line {
                    to: DVec2::new(0.0, 1.0),
                },
            ],
        };
        k().revolve(&chain, &Frame::WORLD).unwrap()
    };
    let (a, b) = (ring(), ring());
    let r = coincident_contacts(&a, &b, &tol(), CHORD).unwrap();
    assert!(r.unsupported_surfaces);
}

#[test]
fn cancel_flag_stops_the_check() {
    let a = cube(10.0, DVec3::ZERO);
    let b = cuboid(DVec3::new(10.0, 0.0, 0.0), DVec3::splat(10.0));
    let flag = AtomicBool::new(true);
    let r = coincident_contacts_cancellable(&a, &b, &tol(), CHORD, &flag);
    assert!(matches!(r, Err(BooleanError::Cancelled)));
}

#[test]
fn rounded_cylinder_on_a_box_touches_with_the_plane_only() {
    // Zylinder mit gerundeter Unterkante (Torusfläche) steht auf einem Quader: Berührung nur in
    // der kleineren Grundfläche, und der Torus gegen die Ebene löst keinen Hinweis aus.
    let cyl = k().make_cylinder(5.0, 10.0).unwrap();
    let edge = cyl
        .edges
        .iter()
        .find(|(_, e)| {
            matches!(e.curve, Curve::Circle { .. }) && cyl.vertices[e.start].point.z.abs() < 1e-9
        })
        .unwrap()
        .0;
    let request = BlendRequest {
        edges: vec![BlendEdge {
            edge,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 2.0 },
        tangent_chain: false,
    };
    let cyl = k().blend(&cyl, &request).unwrap().solid;
    assert!(
        cyl.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Torus { .. }))
    );
    let base = cuboid(
        DVec3::new(-10.0, -10.0, -10.0),
        DVec3::new(20.0, 20.0, 10.0),
    );
    let r = coincident_contacts(&cyl, &base, &tol(), CHORD).unwrap();
    assert!(!r.unsupported_surfaces);
    assert!(!r.outlines.is_empty());
    for p in r.outlines.iter().flatten() {
        assert!(
            p.z.abs() < 1e-9 && p.x.hypot(p.y) <= 3.0 + 1e-6,
            "Punkt {p}"
        );
    }
}
