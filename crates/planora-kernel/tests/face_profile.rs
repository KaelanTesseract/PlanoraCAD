use planora_kernel::*;
use planora_math::nurbs::NurbsCurve;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

/// Fläche, deren ebene Normale (nach außen) am besten zu `dir` passt und deren Ebene am weitesten
/// in diese Richtung liegt.
fn face_towards(s: &Solid, dir: DVec3) -> Id<Face> {
    s.faces
        .iter()
        .filter_map(|(id, f)| {
            let Surface::Plane { frame } = &f.surface else {
                return None;
            };
            let n = if f.same_sense { frame.z } else { -frame.z };
            (n.dot(dir) > 0.99).then(|| (id, frame.origin.dot(dir)))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
        .0
}

#[test]
fn top_face_of_box_becomes_rectangle_profile() {
    let s = k().make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    let top = face_towards(&s, DVec3::Z);
    let (p, f) = planar_face_profile(&s, top, &Tolerance::default()).unwrap();
    assert_eq!(p.outer.segments.len(), 4);
    assert!(p.holes.is_empty());
    assert!((f.z - DVec3::Z).length() < 1e-12);
    assert!((p.outer.signed_area().abs() - 200.0).abs() < 1e-9);
    // Der Rahmen liegt auf der Fläche.
    assert!((f.origin.z - 30.0).abs() < 1e-9);
}

#[test]
fn bottom_face_frame_points_out_of_the_body() {
    let s = k().make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    let bottom = face_towards(&s, -DVec3::Z);
    let (_, f) = planar_face_profile(&s, bottom, &Tolerance::default()).unwrap();
    assert!((f.z + DVec3::Z).length() < 1e-12);
    assert!(f.is_orthonormal(1e-9));
}

#[test]
fn face_with_hole_gives_profile_with_hole() {
    let b = k().make_box(DVec3::new(20.0, 20.0, 10.0)).unwrap();
    let cyl = k().make_cylinder(3.0, 30.0).unwrap();
    let cyl = k()
        .transform(&cyl, &DMat4::from_translation(DVec3::new(10.0, 10.0, -5.0)))
        .unwrap();
    let plate = k().boolean(&b, &cyl, BoolOp::Difference).unwrap();
    let top = face_towards(&plate, DVec3::Z);
    let (p, f) = planar_face_profile(&plate, top, &Tolerance::default()).unwrap();
    assert!((f.z - DVec3::Z).length() < 1e-12);
    assert_eq!(p.holes.len(), 1);
    assert!(
        p.holes[0]
            .segments
            .iter()
            .all(|s| matches!(s, Segment::Arc { .. }))
    );
    assert!(p.outer.signed_area() > 0.0);
    assert!(p.holes[0].signed_area() < 0.0);
    let total = p.outer.signed_area() + p.holes[0].signed_area();
    assert!((total - (400.0 - PI * 9.0)).abs() < 0.1, "Fläche {total}");
}

#[test]
fn cylinder_mantle_is_rejected() {
    let cyl = k().make_cylinder(5.0, 10.0).unwrap();
    let mantle = cyl
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap()
        .0;
    assert!(matches!(
        planar_face_profile(&cyl, mantle, &Tolerance::default()),
        Err(KernelError::FaceNotPlanar)
    ));
}

#[test]
fn freeform_loop_becomes_nurbs_segment() {
    let ell = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(8.0, 0.0, 0.0),
        DVec3::new(0.0, 4.0, 0.0),
        0.0,
        TAU,
    )
    .unwrap();
    let p = Profile {
        outer: ProfileLoop::nurbs_loop(ell).unwrap(),
        holes: vec![],
    };
    let s = k().extrude(&p, &Frame::WORLD, 5.0).unwrap();
    let top = face_towards(&s, DVec3::Z);
    let (q, _) = planar_face_profile(&s, top, &Tolerance::default()).unwrap();
    assert_eq!(q.outer.segments.len(), 1);
    assert!(matches!(q.outer.segments[0], Segment::Nurbs { .. }));
    assert!((q.outer.signed_area() - PI * 32.0).abs() < 0.05);
}

#[test]
fn ellipse_edge_becomes_nurbs_segment() {
    // Von Hand gebaute Fläche: eine Vollellipse auf der Ebene z = 2.
    let mut s = Solid::new();
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, 2.0),
        ..Frame::WORLD
    };
    let v = s.add_vertex(DVec3::new(6.0, 0.0, 2.0));
    let e = s.add_edge(
        Curve::Ellipse {
            frame,
            major: 6.0,
            minor: 3.0,
        },
        0.0,
        TAU,
        v,
        v,
    );
    let f = s.add_face(Face {
        surface: Surface::Plane { frame },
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
    let (p, fr) = planar_face_profile(&s, f, &Tolerance::default()).unwrap();
    assert_eq!(p.outer.segments.len(), 1);
    assert!(matches!(p.outer.segments[0], Segment::Nurbs { .. }));
    assert!((p.outer.signed_area() - PI * 18.0).abs() < 0.05);
    assert!((fr.origin.z - 2.0).abs() < 1e-12);
}
