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

/// Der Versatz einer ovalen Fläche ist eine Freiformfläche mit derselben Marke; die Volumen prüft
/// `face_offset_free`. Die Spitze eines Kegels hat keine Richtung: Meldung.
#[test]
fn an_oval_side_becomes_freeform() {
    for (s, kind) in oval_cylinder_and_cone() {
        let side = side(&s, kind);
        for d in [1.0, -1.0] {
            let got = offset(&s, &[side], d);
            if kind == SurfaceKind::EllipticCone {
                assert!(matches!(
                    got,
                    Err(FaceOpError::Unsupported(_) | FaceOpError::Topology)
                ));
                continue;
            }
            let got = got.unwrap();
            let new =
                |f: &Face| matches!(f.surface, Surface::Nurbs(_)) && f.tag == s.faces[side].tag;
            assert_eq!(got[0].faces.iter().filter(|(_, f)| new(f)).count(), 1);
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
