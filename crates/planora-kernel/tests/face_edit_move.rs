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
    // Alle Flächen zusammen bewegen den ganzen Körper.
    let all: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    let b = expect("alle", moved(&s, &all, by(1.0, 2.0, 3.0)), volume(&s), 10);
    assert!(box_of(&b).0.distance(v3(1.0, 2.0, 3.0)) < 1e-9);
}

/// Quader mit der Oberkante bei x = 40 als Rundung oder Fase 3.
fn top_edge(chamfer: bool) -> Solid {
    blend(&quader(), 3.0, chamfer, |m| {
        (m.x - 40.0).abs() < 1e-6 && (m.z - 20.0).abs() < 1e-6
    })
}

#[test]
fn round_takes_its_neighbours_along() {
    let s = top_edge(false);
    let round = cylinder_r(&s, 3.0);
    assert_eq!(round.len(), 1);
    for (name, m, v) in [
        ("W2 z+5", by(0.0, 0.0, 5.0), 29942.058),
        ("W2 x+5", by(5.0, 0.0, 0.0), 26942.058),
        ("W2 x-5", by(-5.0, 0.0, 0.0), 20942.058),
    ] {
        expect(name, moved(&s, &round, m), v, 7);
    }
    let both = [round[0], plane_at(&s, Z, 20.0)];
    let got = moved(&s, &both, by(0.0, 0.0, 5.0));
    expect("W2c", got, 29942.058, 7);
    // Senkrechte Eckrundung: Beide Seiten daneben wandern mit.
    let s = quader_r(5.0, false);
    let corner = faces_where(&s, |p, n| {
        p.x > 35.0 && p.y > 25.0 && n.x > 0.1 && n.y > 0.1
    });
    assert_eq!(corner.len(), 1);
    let v = (45.0 * 33.0 - (4.0 - PI) * 25.0) * 20.0;
    expect("Ecke", moved(&s, &corner, by(5.0, 3.0, 0.0)), v, 10);
}

#[test]
fn top_next_to_a_round() {
    let s = top_edge(false);
    let top = [plane_at(&s, Z, 20.0)];
    for (name, m, v) in [
        ("W1 z+5", by(0.0, 0.0, 5.0), 29942.058),
        ("W1 x+5", by(5.0, 0.0, 0.0), 23942.058),
        ("W1 10°", about_y(v3(20.0, 15.0, 20.0), 10.0), 23961.939),
    ] {
        expect(name, moved(&s, &top, m), v, 7);
    }
}

#[test]
fn turning_the_top_far() {
    let s = quader();
    let top = [plane_at(&s, Z, 20.0)];
    let turn = |a: f64| moved(&s, &top, about_y(v3(20.0, 15.0, 20.0), a));
    expect("Z7 60°", turn(60.0), 25856.406, 5);
    expect("Z7 85°", turn(85.0), 81105.246, 5);
    assert!(turn(90.0).is_err());
    expect("180°", turn(180.0), 24000.0, 6);
    let flat = DMat4::from_rotation_z(30f64.to_radians());
    expect("30° um Z", moved(&s, &top, flat), 24000.0, 6);
}

#[test]
fn turning_a_side() {
    let s = quader();
    let p = v3(40.0, 15.0, 10.0);
    let m = DMat4::from_translation(p)
        * DMat4::from_rotation_z(30f64.to_radians())
        * DMat4::from_translation(-p);
    let b = expect("Z11", moved(&s, &[plane_at(&s, X, 40.0)], m), 24000.0, 6);
    let x = 40.0 + 15.0 * 30f64.to_radians().tan();
    assert!((box_of(&b).1.x - x).abs() < 1e-9);
}

#[test]
fn slot_moves_as_a_whole() {
    let slot = union(
        &union(
            &extrude_at(rect(10.0, 10.0, 30.0, 20.0), 0.0, 20.0),
            &circle_at(10.0, 15.0, 5.0, 0.0, 20.0),
        ),
        &circle_at(30.0, 15.0, 5.0, 0.0, 20.0),
    );
    let s = minus(&quader(), &slot);
    let v = 24000.0 - (200.0 + 25.0 * PI) * 20.0;
    let wall = |s: &Solid| {
        faces_where(s, |p, _| {
            p.x > 1.0 && p.x < 39.0 && p.y > 1.0 && p.y < 29.0 && p.z > 1.0 && p.z < 19.0
        })
    };
    let all = wall(&s);
    assert_eq!(all.len(), 4);
    let straight = faces_where(&s, |p, n| n.y > 0.999 && (p.y - 10.0).abs() < 1e-6);
    assert_eq!(straight.len(), 1);
    let round = cylinder_r(&s, 5.0);
    for (name, faces, d) in [
        ("S1", &straight[..], v3(0.0, -2.0, 0.0)),
        ("S2", &round[..1], v3(3.0, 0.0, 0.0)),
        ("S3", &all[..], v3(3.0, 0.0, 0.0)),
    ] {
        let b = expect(name, moved(&s, faces, DMat4::from_translation(d)), v, 10);
        let axes = |s: &Solid| {
            let mut o: Vec<DVec3> = cylinder_r(s, 5.0)
                .iter()
                .map(|f| s.faces[*f].surface.frame().origin.with_z(0.0))
                .collect();
            o.sort_by(|a, b| a.x.total_cmp(&b.x));
            o
        };
        assert_eq!(axes(&b).len(), 2);
        for (new, old) in axes(&b).iter().zip(axes(&s)) {
            assert!(
                new.distance(old + d) < 1e-9,
                "{name}: {new} statt {}",
                old + d
            );
        }
    }
}

#[test]
fn chamfer_moves_alone() {
    let s = top_edge(true);
    let bevel = faces_where(&s, |_, n| n.x > 0.1 && n.z > 0.1);
    assert_eq!(bevel.len(), 1);
    let b = expect("C1", moved(&s, &bevel, by(1.0, 0.0, 0.0)), 23940.0, 7);
    plane_at(&b, Z, 20.0);
    plane_at(&b, X, 40.0);
}

#[test]
fn foot_round_takes_the_shaft() {
    let s = union(&quader(), &circle_at(15.0, 15.0, 5.0, 20.0, 10.0));
    let s = blend(&s, 2.0, false, |m| {
        (m.z - 20.0).abs() < 1e-6 && (m.distance(v3(15.0, 15.0, 20.0)) - 5.0).abs() < 1e-6
    });
    let foot: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Torus { .. }))
        .map(|(id, _)| id)
        .collect();
    let b = expect("B1", moved(&s, &foot, by(5.0, 0.0, 0.0)), 24814.775, 9);
    let axis = b.faces[cylinder_r(&b, 5.0)[0]].surface.frame().origin;
    assert!((axis.x - 20.0).abs() < 1e-9 && (axis.y - 15.0).abs() < 1e-9);
    let (lo, hi) = box_of(&b);
    assert!(lo.distance(DVec3::ZERO) < 1e-9 && hi.distance(v3(40.0, 30.0, 30.0)) < 1e-9);
}

#[test]
fn ball_corner_follows_its_faces() {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let s = blend(&quader(), 3.0, false, |m| {
        [near(m.x, 40.0), near(m.y, 30.0), near(m.z, 20.0)]
            .iter()
            .filter(|on| **on)
            .count()
            == 2
    });
    let ball: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Sphere { .. }))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(ball.len(), 1);
    // Allein bewegt die Kugelecke nichts, mit allen Flächen zusammen wandert und dreht sie mit.
    let e = moved(&s, &ball, by(1.0, 0.0, 0.0)).unwrap_err();
    assert_eq!(e, FaceOpError::SmoothNeighbour);
    let all: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    let count = all.len();
    let turn = about_y(v3(20.0, 15.0, 10.0), 30.0);
    expect("alle gedreht", moved(&s, &all, turn), volume(&s), count);
    let round = cylinder_r(&s, 3.0);
    let corner: Vec<_> = round.iter().chain(&ball).copied().collect();
    let v = volume(&s) + (43.0 * 33.0 * 23.0 - 24000.0) - (4.0 - PI) * 9.0 / 4.0 * 9.0;
    expect("Ecke", moved(&s, &corner, by(3.0, 3.0, 3.0)), v, count);
}
