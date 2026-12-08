//! Entformung Task 1: Richtungsbezug (Achse, Ebene, Kante, Fläche, Umkehr, Fehlerfälle).

use planora_feature::planes::{PlaneBase, StdAxis};
use planora_feature::*;
use planora_kernel::{Curve, Face, Id, Solid, Surface};
use planora_math::{DVec3, Tolerance};
use planora_sketch::plane_of_face;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn make(kind: FeatureKind) -> (Document, Solid) {
    let mut d = Document::new();
    let f = d.add_feature("Körper", kind).unwrap();
    let s = d
        .body(BodyRef {
            feature: f,
            index: 0,
        })
        .expect("Körper")
        .clone();
    (d, s)
}

fn make_box() -> (Document, Solid) {
    make(FeatureKind::Box {
        size: DVec3::new(10.0, 20.0, 30.0),
        origin: DVec3::ZERO,
    })
}

fn make_cylinder() -> (Document, Solid) {
    make(FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::ZERO,
    })
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, 1e-12)
}

fn dir_of(d: &Document, s: &Solid, r: DirectionRef) -> Result<DVec3, FeatureError> {
    resolve_direction(d, &r, &[s], &tol())
}

/// Ebene Fläche, deren äußere Normale `n` ist.
fn planar_face(s: &Solid, n: DVec3) -> Id<Face> {
    s.faces
        .iter()
        .map(|(id, _)| id)
        .find(|id| plane_of_face(s, *id).is_some_and(|f| same(f.z, n)))
        .expect("ebene Fläche")
}

fn face_ref(s: &Solid, id: Id<Face>) -> FaceRef {
    FaceRef::from_face(s, id, &tol()).unwrap()
}

#[test]
fn std_axes_point_positive() {
    let (d, s) = make_box();
    for (a, v) in [
        (StdAxis::X, DVec3::X),
        (StdAxis::Y, DVec3::Y),
        (StdAxis::Z, DVec3::Z),
    ] {
        assert!(same(dir_of(&d, &s, DirectionRef::Axis(a)).unwrap(), v));
    }
}

#[test]
fn origin_plane_gives_normal() {
    let (d, s) = make_box();
    let r = DirectionRef::Plane(PlaneBase::Standard(StandardPlane::XY));
    assert!(same(dir_of(&d, &s, r).unwrap(), DVec3::Z));
}

#[test]
fn top_face_of_box_points_up() {
    let (d, s) = make_box();
    let f = face_ref(&s, planar_face(&s, DVec3::Z));
    assert!(same(
        dir_of(&d, &s, DirectionRef::Face(f)).unwrap(),
        DVec3::Z
    ));
}

#[test]
fn reversed_planar_face_still_points_outward() {
    // Beim Zylinder hat der Boden `same_sense == false`: Die Rohnormale zeigt nach innen.
    let (d, s) = make_cylinder();
    let (id, face) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Plane { .. }) && !f.same_sense)
        .expect("umgekehrte Fläche");
    let Surface::Plane { frame } = &face.surface else {
        unreachable!()
    };
    let raw = frame.z;
    let out = dir_of(&d, &s, DirectionRef::Face(face_ref(&s, id))).unwrap();
    assert!(same(out, -raw));
}

#[test]
fn cylinder_and_cone_give_kernel_axis() {
    let (d, s) = make_cylinder();
    let (id, face) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    let Surface::Cylinder { frame, .. } = &face.surface else {
        unreachable!()
    };
    let want = frame.z;
    assert!(same(
        dir_of(&d, &s, DirectionRef::Face(face_ref(&s, id))).unwrap(),
        want
    ));

    let (d, s) = make(FeatureKind::Cone {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::ZERO,
    });
    let (id, face) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .unwrap();
    let Surface::Cone { frame, .. } = &face.surface else {
        unreachable!()
    };
    let want = frame.z;
    assert!(direction_kind_ok(&s, id));
    assert!(same(
        dir_of(&d, &s, DirectionRef::Face(face_ref(&s, id))).unwrap(),
        want
    ));
}

#[test]
fn straight_edge_runs_start_to_end() {
    let (d, s) = make_box();
    let tol = tol();
    let mut seen = 0;
    for (id, e) in s.edges.iter() {
        if !matches!(e.curve, Curve::Line { .. }) {
            continue;
        }
        let want = (s.vertices[e.end].point - s.vertices[e.start].point).normalize();
        let r = EdgeRef::from_edge(&s, id, &tol).unwrap();
        let got = dir_of(&d, &s, DirectionRef::Edge(r)).unwrap();
        assert!(same(got, want), "{got:?} != {want:?}");
        seen += 1;
    }
    assert_eq!(seen, 12);
}

#[test]
fn flip_negates() {
    let (d, s) = make_box();
    let f = face_ref(&s, planar_face(&s, DVec3::Z));
    let mut p = PullDirection {
        reference: DirectionRef::Face(f),
        flip: false,
    };
    assert!(same(p.resolve(&d, &[&s], &tol()).unwrap(), DVec3::Z));
    p.flip = true;
    assert!(same(p.resolve(&d, &[&s], &tol()).unwrap(), -DVec3::Z));
}

#[test]
fn curved_edge_is_invalid_input() {
    let (d, s) = make_cylinder();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .expect("Kreiskante");
    let r = EdgeRef::from_edge(&s, id, &tol()).unwrap();
    assert!(matches!(
        dir_of(&d, &s, DirectionRef::Edge(r)),
        Err(FeatureError::InvalidInput(_))
    ));
}

#[test]
fn sphere_face_is_invalid_input() {
    let (d, s) = make(FeatureKind::Sphere {
        radius: 5.0,
        origin: DVec3::ZERO,
    });
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Sphere { .. }))
        .unwrap();
    assert!(!direction_kind_ok(&s, id));
    assert!(matches!(
        dir_of(&d, &s, DirectionRef::Face(face_ref(&s, id))),
        Err(FeatureError::InvalidInput(_))
    ));
}

#[test]
fn deleted_face_is_face_not_found() {
    let (d, s) = make_box();
    let f = face_ref(&s, planar_face(&s, DVec3::Z));
    let r = resolve_direction(&d, &DirectionRef::Face(f), &[], &tol());
    assert!(matches!(r, Err(FeatureError::FaceNotFound { .. })));
}
