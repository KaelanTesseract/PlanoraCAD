//! Grenzen und Kennungen der Schale: was sie ablehnt, Lage im Raum, Abbruch, Namen der Flächen.

mod common;
mod shell_common;

use planora_kernel::face_ops::{FaceOpError, ShellWall};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame};
use shell_common::*;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

fn cylinder() -> Solid {
    extrude_at(ProfileLoop::circle(DVec2::ZERO, 10.0), 0.0, 20.0)
}

#[test]
fn freeform_face_is_refused() {
    let mut s = cylinder();
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    s.faces[id].surface = common::nurbs_cylinder_surface(DVec3::ZERO, 10.0, 20.0);
    assert_eq!(
        shell(&s, &inside(&[], 2.0)).unwrap_err(),
        FaceOpError::Freeform(id)
    );
}

/// Schräg abgeschnittener Zylinder: Die obere Kante ist eine Ellipse.
fn oblique_cylinder() -> Solid {
    let frame = Frame {
        origin: v3(0.0, 0.0, 14.0),
        x: v3(1.0, 0.0, 0.3).normalize(),
        y: DVec3::Y,
        z: v3(-0.3, 0.0, 1.0).normalize(),
    };
    let half = k()
        .extrude(
            &Profile {
                outer: rect(-40.0, -40.0, 40.0, 40.0),
                holes: vec![],
            },
            &frame,
            40.0,
        )
        .unwrap();
    minus(&cylinder(), &half)
}

#[test]
fn round_corner_needs_straight_or_circular_edges() {
    let s = oblique_cylinder();
    let r = request(&[], ShellWall::Outside(2.0));
    assert_eq!(shell(&s, &round(r)).unwrap_err(), FaceOpError::RoundEdge);
}

/// Gedreht und weit vom Ursprung kommt dasselbe heraus.
#[test]
fn position_in_space_does_not_matter() {
    let far = DMat4::from_translation(v3(5000.0, -3000.0, 800.0))
        * DMat4::from_axis_angle(v3(1.0, 2.0, 3.0).normalize(), 0.7);
    for (name, s) in [
        ("S1", quader()),
        ("S5b", quader_r(1.0, false)),
        ("S8b", bored(20.0)),
    ] {
        let here = shell(&s, &inside(&[top(&s)], 2.0)).unwrap();
        let m = moved(&s, &far);
        let q = far.transform_point3(if name == "S8b" {
            v3(3.0, 3.0, 20.0)
        } else {
            v3(20.0, 15.0, 20.0)
        });
        let f = face_at(&m, q, far.transform_vector3(DVec3::Z));
        let there = shell(&m, &inside(&[f], 2.0)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(here.len(), there.len(), "{name}");
        for (a, b) in here.iter().zip(&there) {
            let (va, vb) = (volume(a), volume(b));
            assert!((va - vb).abs() <= 1e-6 * va, "{name}: {va} {vb}");
            assert_eq!(k().counts(a), k().counts(b), "{name}");
        }
    }
}

#[test]
fn cancel_flag_stops_the_shell() {
    let s = quader();
    let r = k().shell(&s, &inside(&[top(&s)], 2.0), Some(&AtomicBool::new(true)));
    assert_eq!(r.unwrap_err(), FaceOpError::Cancelled);
}

#[test]
fn new_faces_are_named_after_their_source() {
    let s = quader();
    let b = &shell(&s, &inside(&[top(&s)], 2.0)).unwrap()[0];
    let roles = |s: &Solid| -> Vec<String> {
        let tags = s.faces.iter().map(|(_, f)| f.tag.clone().unwrap().role);
        tags.collect()
    };
    let (new, old): (Vec<_>, Vec<_>) = roles(b).into_iter().partition(|r| r.starts_with("innen/"));
    let distinct: BTreeSet<_> = new.iter().collect();
    assert_eq!((new.len(), distinct.len()), (5, 5), "{new:?}");
    // Die alten Flächen behalten Namen und Herkunft, auch die geöffnete mit ihrem Rest.
    let before: BTreeSet<_> = roles(&s).into_iter().collect();
    assert_eq!(old.into_iter().collect::<BTreeSet<_>>(), before);
}
