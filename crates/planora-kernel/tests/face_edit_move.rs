//! Flächen verschieben und drehen (Teilprojekt 13, Etappe 2). Sollwerte aus Fusion: Entwurf §9,
//! Fälle M.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI, Tolerance};
use shell_common::*;

const X: DVec3 = DVec3::X;
const Z: DVec3 = DVec3::Z;

fn moved(s: &Solid, faces: &[Id<Face>], m: DMat4) -> Result<Vec<Solid>, FaceOpError> {
    let edit = FaceEdit {
        faces: faces.to_vec(),
        change: FaceChange::Move(m),
    };
    edit_faces(s, &edit, &Tolerance::default(), None)
}

fn by(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v3(x, y, z))
}

fn about_y(p: DVec3, degrees: f64) -> DMat4 {
    DMat4::from_translation(p)
        * DMat4::from_rotation_y(degrees.to_radians())
        * DMat4::from_translation(-p)
}

fn box_of(s: &Solid) -> (DVec3, DVec3) {
    s.vertices
        .iter()
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), (_, v)| {
            (a.min(v.point), b.max(v.point))
        })
}

#[test]
fn top_of_a_box() {
    let s = quader();
    let top = [plane_at(&s, Z, 20.0)];
    expect("M1 z+5", moved(&s, &top, by(0.0, 0.0, 5.0)), 30000.0, 6);
    expect("M1 x+5", moved(&s, &top, by(5.0, 0.0, 0.0)), 24000.0, 6);
    let b = expect(
        "M1 10°",
        moved(&s, &top, about_y(v3(20.0, 15.0, 20.0), 10.0)),
        24000.0,
        6,
    );
    assert!((box_of(&b).1.z - (20.0 + 20.0 * 10f64.to_radians().tan())).abs() < 1e-9);
}

#[test]
fn boss_and_pocket() {
    let s = square_boss(10.0);
    let faces = faces_where(&s, |p, _| p.z > 20.0 + 1e-6);
    assert_eq!(faces.len(), 5);
    let b = expect("M2", moved(&s, &faces, by(7.0, -4.0, 0.0)), 25000.0, 11);
    let _ = b;
    let tilted = moved(&s, &faces, about_y(v3(20.0, 15.0, 20.0), 20.0)).unwrap();
    assert_eq!(k().counts(&tilted[0]).0, 11);
    let s = pocket();
    let faces = faces_where(&s, |p, _| {
        p.z < 20.0 - 1e-6 && p.z > 1.0 && p.x > 1.0 && p.x < 39.0 && p.y > 1.0 && p.y < 29.0
    });
    assert_eq!(faces.len(), 5);
    expect("M3", moved(&s, &faces, by(5.0, 5.0, 0.0)), 23500.0, 11);
    expect(
        "M3b",
        moved(&s, &[plane_at(&s, Z, 15.0)], by(0.0, 0.0, -5.0)),
        23000.0,
        11,
    );
}

#[test]
fn bore() {
    let s = bored(20.0);
    let bore = cylinder_r(&s, 4.0);
    let v = 24000.0 - 320.0 * PI;
    expect("M4 x+10", moved(&s, &bore, by(10.0, 3.0, 0.0)), v, 7);
    expect(
        "M4 x+18",
        moved(&s, &bore, by(18.0, 0.0, 0.0)),
        23191.2295,
        8,
    );
    expect_vanished("M4b", moved(&s, &bore, by(40.0, 0.0, 0.0)));
    // Gekippt: schräger Schnitt, die Achse geht weiter durch die Mitte.
    let got = moved(&s, &bore, about_y(v3(20.0, 15.0, 10.0), 15.0));
    expect(
        "gekippt",
        got,
        24000.0 - 320.0 * PI / 15f64.to_radians().cos(),
        7,
    );
}

#[test]
fn same_as_an_offset_next_to_rounds() {
    let s = quader_r(5.0, false);
    let side = [plane_at(&s, X, 40.0)];
    expect("O4", moved(&s, &side, by(3.0, 0.0, 0.0)), 25370.7963, 10);
    // Mit Randrundung wandert die Bohrung samt Rundung.
    let s = bored(20.0);
    let rim = s
        .edges
        .iter()
        .find(|(_, e)| {
            let m = e.curve.point(0.5 * (e.t0 + e.t1));
            (m.z - 20.0).abs() < 1e-6 && (m.distance(v3(20.0, 15.0, 20.0)) - 4.0).abs() < 1e-6
        })
        .unwrap()
        .0;
    for kind in [
        BlendKind::Fillet { radius: 1.0 },
        BlendKind::ChamferEqual { distance: 1.0 },
    ] {
        let bevel = !matches!(kind, BlendKind::Fillet { .. });
        let edges = vec![BlendEdge {
            edge: rim,
            first_face: None,
        }];
        let r = k()
            .blend(
                &s,
                &BlendRequest {
                    edges,
                    kind,
                    tangent_chain: false,
                },
            )
            .unwrap()
            .solid;
        let got = moved(&r, &cylinder_r(&r, 4.0), by(6.0, 5.0, 0.0));
        expect("Rand", got, volume(&r), 8);
        // Gekippt wäre die Rundung kein Torus mehr; eine Fase bleibt als Kegel liegen (Fusion).
        for (a, v) in [(2.0, 22979.8595), (5.0, 22973.4844)] {
            let got = moved(&r, &cylinder_r(&r, 4.0), about_y(v3(20.0, 15.0, 10.0), a));
            if bevel {
                expect("Fase bleibt liegen", got, v, 8);
            } else {
                assert!(matches!(got, Err(FaceOpError::Unsupported(_))), "{got:?}");
            }
        }
    }
}

#[test]
fn what_cannot_move() {
    let s = quader();
    let top = [plane_at(&s, Z, 20.0)];
    let e = moved(&s, &top, DMat4::from_scale(v3(1.0, 1.0, 2.0))).unwrap_err();
    assert_eq!(e.to_string(), planora_i18n::t("kernel-face-op-not-rigid"));
    let s = quader_r(5.0, false);
    let e = moved(&s, &cylinder_r(&s, 5.0)[..1], by(1.0, 0.0, 0.0)).unwrap_err();
    assert_eq!(e, FaceOpError::SmoothNeighbour);
    // Alle Flächen zusammen bewegen den ganzen Körper.
    let all: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    let b = expect("alle", moved(&s, &all, by(1.0, 2.0, 3.0)), volume(&s), 10);
    assert!(box_of(&b).0.distance(v3(1.0, 2.0, 3.0)) < 1e-9);
}
