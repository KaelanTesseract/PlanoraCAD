//! Flächenbefehle an ovalen Zylindern und Kegeln (TP 9): Was nicht geht, wird abgelehnt, nie falsch
//! gerechnet.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceOpError, ReplaceTarget, replace_faces, tangent_faces};
use planora_kernel::*;
use planora_math::{DVec3, Tolerance};

fn oval_cylinder_and_cone() -> [(Solid, SurfaceKind); 2] {
    let tol = Tolerance::default();
    let cone = primitives::make_cone(10.0, 20.0, &tol).unwrap();
    let cylinder = primitives::make_cylinder(10.0, 20.0, &tol).unwrap();
    [
        (cylinder, SurfaceKind::EllipticCylinder),
        (cone, SurfaceKind::EllipticCone),
    ]
    .map(|(s, kind)| {
        let s = s.scaled(DVec3::ZERO, DVec3::new(2.0, 1.0, 1.0)).unwrap();
        (s, kind)
    })
}

fn side(s: &Solid, kind: SurfaceKind) -> Id<Face> {
    let found = s.faces.iter().find(|(_, f)| f.surface.kind() == kind);
    found.unwrap().0
}

#[track_caller]
fn refused(got: Result<Vec<Solid>, FaceOpError>, name: &str) {
    match got {
        Err(FaceOpError::Unsupported(msg)) => assert!(msg.contains(name), "{msg}"),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("gerechnet"),
    }
}

/// Der Versatz einer ovalen Fläche ist keine ovale mehr. Ihre Nachbarn dürfen wandern; das prüft
/// `face_oval`.
#[test]
fn an_oval_side_is_not_offset() {
    for (s, kind) in oval_cylinder_and_cone() {
        let side = side(&s, kind);
        let name = boolean::surface_label(boolean::surface_name(&s.faces[side].surface));
        for d in [1.0, -1.0] {
            refused(offset(&s, &[side], d), &name);
        }
        assert!(tangent_faces(&s, side, &Tolerance::default()).contains(&side));
    }
}

/// Eine ovale Fläche als Ziel, die den Deckel nicht abdeckt.
#[test]
fn a_small_oval_target_is_refused() {
    let block = pocket();
    let top = plane_at(&block, DVec3::Z, 20.0);
    for (s, kind) in oval_cylinder_and_cone() {
        let to = ReplaceTarget::Face(&s, side(&s, kind));
        let got = replace_faces(&block, &[top], to, &Tolerance::default(), None);
        assert_eq!(got.err(), Some(FaceOpError::SmoothNeighbour));
    }
}
