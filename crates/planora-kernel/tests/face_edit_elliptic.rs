//! Flächenbefehle an ovalen Zylindern und Kegeln (TP 9): Sie werden mit dem Namen der Fläche
//! abgelehnt, nie falsch gerechnet.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{
    FaceChange, FaceEdit, FaceOpError, ReplaceTarget, edit_faces, replace_faces, tangent_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use shell_common::*;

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

/// Auch wenn nur der ebene Boden gewählt ist: Die ovale Seite müsste mitwachsen.
#[test]
fn an_oval_body_is_refused_by_name() {
    let tol = Tolerance::default();
    for (s, kind) in oval_cylinder_and_cone() {
        let side = side(&s, kind);
        let base = face_at(&s, DVec3::ZERO, -DVec3::Z);
        let name = boolean::surface_label(boolean::surface_name(&s.faces[side].surface));
        for face in [side, base] {
            for d in [1.0, -1.0] {
                refused(offset(&s, &[face], d), &name);
            }
            let edit = FaceEdit {
                faces: vec![face],
                change: FaceChange::Move(DMat4::from_translation(DVec3::Z)),
            };
            refused(edit_faces(&s, &edit, &tol, None), &name);
            let plane = Frame::from_origin_normal(DVec3::Z * -5.0, DVec3::Z);
            let to = ReplaceTarget::Plane(plane);
            refused(replace_faces(&s, &[face], to, &tol, None), &name);
            assert!(tangent_faces(&s, face, &tol).contains(&face));
        }
    }
}

/// Eine ovale Fläche als Ziel, am sonst einfachen Körper.
#[test]
fn an_oval_target_is_refused_by_name() {
    let block = pocket();
    let top = plane_at(&block, DVec3::Z, 20.0);
    for (s, kind) in oval_cylinder_and_cone() {
        let side = side(&s, kind);
        let name = boolean::surface_label(boolean::surface_name(&s.faces[side].surface));
        let to = ReplaceTarget::Face(&s, side);
        let got = replace_faces(&block, &[top], to, &Tolerance::default(), None);
        refused(got, &name);
    }
}
