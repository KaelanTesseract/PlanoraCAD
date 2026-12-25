//! Grenzen und Kennungen der Schale: was sie ablehnt, Lage im Raum, Abbruch, Namen der Flächen.

mod common;
mod shell_common;

use planora_kernel::face_ops::{FaceOpError, ShellWall};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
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

/// Ungleichmäßig gestreckte Zylinder und Kegel haben elliptische Flächen: Die Schale nennt die
/// Fläche, auch wenn sie geöffnet würde oder nur neben einer geöffneten liegt.
#[test]
fn elliptic_faces_are_refused_by_name() {
    let cone = primitives::make_cone(10.0, 20.0, &Tolerance::default()).unwrap();
    for (s, kind) in [
        (cylinder(), SurfaceKind::EllipticCylinder),
        (cone, SurfaceKind::EllipticCone),
    ] {
        let s = s.scaled(DVec3::ZERO, v3(2.0, 1.0, 1.0)).unwrap();
        let side = s
            .faces
            .iter()
            .find(|(_, f)| f.surface.kind() == kind)
            .unwrap()
            .0;
        let base = face_at(&s, DVec3::ZERO, -DVec3::Z);
        let name = boolean::surface_label(boolean::surface_name(&s.faces[side].surface));
        for removed in [vec![], vec![base], vec![side]] {
            for wall in [ShellWall::Inside(1.0), ShellWall::Outside(1.0)] {
                match shell(&s, &request(&removed, wall)).unwrap_err() {
                    FaceOpError::Unsupported(msg) => assert!(msg.contains(&name), "{msg}"),
                    e => panic!("{e:?}"),
                }
            }
        }
    }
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

/// Die Innenwände y = 2 und y = 28 schneiden die versetzten Bohrungen genau an ihrer Naht.
#[test]
fn wall_through_the_seam_of_a_bore() {
    let bore = |y| extrude_at(ProfileLoop::circle(DVec2::new(20.0, y), 1.0), -5.0, 30.0);
    let s = minus(&minus(&quader(), &bore(2.0)), &bore(28.0));
    // Hohlraum 36×26×18 minus zwei halbe Zylinder r3; Körper minus zwei Bohrungen r1.
    let solid = 24000.0 - 2.0 * PI * 20.0;
    let hollow = (36.0 * 26.0 - PI * 9.0) * 18.0;
    check(&s, &inside(&[top(&s)], 2.0), &[(solid - hollow, 17)]);
}

/// „Abgerundet“ rundet auch die Spitze eines Kegels (Steiner-Formel des Parallelkörpers).
#[test]
fn round_shell_rounds_the_tip_of_a_cone() {
    let s = k().make_cone(10.0, 20.0).unwrap();
    let (r, h, t) = (10.0_f64, 20.0_f64, 2.0_f64);
    let area = PI * r * r + PI * r * r.hypot(h);
    let bend = PI * h + PI * r * (PI - (h / r).atan());
    let want = area * t + bend * t * t + 4.0 / 3.0 * PI * t.powi(3);
    let q = round(request(&[], ShellWall::Outside(t)));
    check(&s, &q, &[(want, 6)]);
}

/// Ellipsenkante, dünne Wand, weit vom Ursprung: wie am Ursprung.
#[test]
fn ellipse_edge_far_away() {
    let s = oblique_cylinder();
    let r = request(&[], ShellWall::Outside(0.5));
    let here = volume(&shell(&s, &r).unwrap()[0]);
    for (i, at) in [v3(5000.0, -3000.0, 800.0), v3(-41234.5, 777.7, 9001.3)]
        .into_iter()
        .enumerate()
    {
        let far = DMat4::from_translation(at)
            * DMat4::from_axis_angle(v3(1.0, 2.0, 3.0).normalize(), 0.7 + i as f64);
        let there = shell(&moved(&s, &far), &r).unwrap_or_else(|e| panic!("{i}: {e:?}"));
        let v = volume(&there[0]);
        assert!((v - here).abs() <= 1e-6 * here, "{i}: {v} {here}");
    }
}

/// Dünne Wand an einem sehr flachen Bogen (R 1000), nach außen und innen gewölbt, oben offen.
#[test]
fn thin_wall_along_a_very_flat_arc() {
    let (w, h, z, radius) = (100.0_f64, 60.0_f64, 20.0_f64, 1000.0_f64);
    let half = 0.5 * w;
    for sign in [1.0, -1.0] {
        let cy = h - sign * (radius * radius - half * half).sqrt();
        // Fläche des Profils, Seiten, Boden und Bogen um `t` nach innen versetzt.
        let area = |t: f64| {
            let (r, x) = (radius - sign * t, half - t);
            let rise = (r * r - x * x).sqrt();
            2.0 * x * (cy + sign * rise - t) + sign * (r * r * (x / r).asin() - x * rise)
        };
        let p = DVec2::new;
        let profile = ProfileLoop {
            start: p(0.0, 0.0),
            segments: vec![
                Segment::Line { to: p(w, 0.0) },
                Segment::Line { to: p(w, h) },
                Segment::Arc {
                    center: p(half, cy),
                    sweep: sign * 2.0 * (half / radius).asin(),
                },
                Segment::Line { to: p(0.0, 0.0) },
            ],
        };
        let s = extrude_at(profile, 0.0, z);
        for t in [0.2, 0.5, 1.0, 1.2, 2.0] {
            let want = area(0.0) * z - area(t) * (z - t);
            check(&s, &inside(&[top(&s)], t), &[(want, 11)]);
        }
    }
}
