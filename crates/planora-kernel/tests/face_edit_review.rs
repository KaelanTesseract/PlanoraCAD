//! Fälle aus der unabhängigen Prüfung der Flächenbefehle (Teilprojekt 13, Etappe 2). Sollwerte: Formeln,
//! wo angegeben in Fusion gemessen (2026-12-24).

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, PI, Tolerance};
use shell_common::*;

const X: DVec3 = DVec3::X;
const Y: DVec3 = DVec3::Y;
const Z: DVec3 = DVec3::Z;

fn shift(s: &Solid, faces: &[Id<Face>], m: DMat4) -> Result<Vec<Solid>, FaceOpError> {
    let edit = FaceEdit {
        faces: faces.to_vec(),
        change: FaceChange::Move(m),
    };
    edit_faces(s, &edit, &Tolerance::default(), None)
}

fn by(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(v3(x, y, z))
}

fn about(p: DVec3, axis: DVec3, degrees: f64) -> DMat4 {
    DMat4::from_translation(p)
        * DMat4::from_axis_angle(axis, degrees.to_radians())
        * DMat4::from_translation(-p)
}

fn round_edges(s: &Solid, r: f64, pick: impl Fn(DVec3) -> bool) -> Solid {
    let edges = s
        .edges
        .iter()
        .filter(|(_, e)| pick(e.curve.point(0.5 * (e.t0 + e.t1))))
        .map(|(edge, _)| BlendEdge {
            edge,
            first_face: None,
        })
        .collect();
    k().blend(
        s,
        &BlendRequest {
            edges,
            kind: BlendKind::Fillet { radius: r },
            tangent_chain: false,
        },
    )
    .unwrap()
    .solid
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Welle r10 h30 längs z mit Querbohrung r3 längs x auf halber Höhe.
fn shaft() -> Solid {
    let bore = moved(
        &circle_at(0.0, 0.0, 3.0, -30.0, 60.0),
        &(by(0.0, 0.0, 15.0) * DMat4::from_rotation_y(0.5 * PI)),
    );
    minus(&circle_at(0.0, 0.0, 10.0, 0.0, 30.0), &bore)
}

/// Gemeinsames Volumen zweier Zylinder, deren Achsen sich senkrecht schneiden (r ≤ R).
fn crossing(big: f64, r: f64) -> f64 {
    let n = 100_000;
    let h = 0.5 * PI / f64::from(n);
    let sum: f64 = (0..n)
        .map(|i| (f64::from(i) + 0.5) * h)
        .map(|t| (big * big - (r * t.sin()).powi(2)).sqrt() * (r * t.cos()).powi(2))
        .sum();
    8.0 * sum * h
}

/// K3 (Fusion): Reißt der Rand auf und zerfiele die Welle, ist das ein Fehler. Volumen gerechnet;
/// Fusion zeigt 5753,65 und 2086,37.
#[test]
fn cross_hole_through_the_shaft() {
    let s = shaft();
    let (hole, skin) = (cylinder_r(&s, 3.0), cylinder_r(&s, 10.0));
    expect(
        "Querbohrung -5",
        offset(&s, &hole, -5.0),
        3000.0 * PI - crossing(10.0, 8.0),
        4,
    );
    expect(
        "Mantel -5",
        offset(&s, &skin, -5.0),
        750.0 * PI - crossing(5.0, 3.0),
        4,
    );
    assert!(offset(&s, &hole, -8.9).is_err());
    assert!(offset(&s, &skin, -8.0).is_err());
}

/// K4: Innen gewandert darf kein Material außerhalb des alten Körpers entstehen (Fusion: Fehler).
#[test]
fn moving_inward_adds_nothing() {
    let p = DVec2::new;
    let wedge = ProfileLoop::polygon(&[p(0.0, 0.0), p(30.0, 0.0), p(0.0, 20.0)]).unwrap();
    let s = extrude_at(wedge, 0.0, 10.0);
    let slope = faces_where(&s, |_, n| n.x > 0.1 && n.y > 0.1);
    expect("Prisma -10", offset(&s, &slope, -10.0), 477.7821, 5);
    expect_vanished("Prisma -17", offset(&s, &slope, -17.0));
    expect_vanished("Prisma -25", offset(&s, &slope, -25.0));
    let s = minus(&quader(), &circle_at(20.0, 15.0, 24.0, 10.0, 20.0));
    expect(
        "Sackloch -0,5",
        offset(&s, &cylinder_r(&s, 24.0), -0.5),
        12010.514,
        14,
    );
}

/// Dieselbe Bewegung an einer Tasche lässt eine gespiegelte Tasche stehen (Fusion).
#[test]
fn triangular_pocket_turns_over() {
    let p = DVec2::new;
    let hole = ProfileLoop::polygon(&[p(10.0, 5.0), p(25.0, 5.0), p(10.0, 15.0)]).unwrap();
    let s = minus(&quader(), &extrude_at(hole, 10.0, 20.0));
    let slope = faces_where(&s, |_, n| n.x < -0.1 && n.y < -0.1);
    assert_eq!(slope.len(), 1);
    let list = [
        (5.0, 23880.5545, 10),
        (8.5, 23999.6510, 10),
        (12.0, 23853.3308, 10),
    ];
    cases("Dreieckstasche", &s, &slope, &list);
}

/// K5: Dreht sich die ganze Umgebung mit, zählt die Drehung und nicht die Lage unterwegs.
#[test]
fn turning_a_slot_by_a_large_angle() {
    let half = |x: f64, y: f64| DVec2::new(x, y);
    let slot = ProfileLoop {
        start: half(34.0, 31.0),
        segments: vec![
            Segment::Line {
                to: half(46.0, 31.0),
            },
            Segment::Arc {
                center: half(46.0, 35.0),
                sweep: PI,
            },
            Segment::Line {
                to: half(34.0, 39.0),
            },
            Segment::Arc {
                center: half(34.0, 35.0),
                sweep: PI,
            },
        ],
    };
    let s = minus(
        &extrude_at(rect(0.0, 0.0, 80.0, 70.0), 0.0, 20.0),
        &extrude_at(slot, -5.0, 30.0),
    );
    let wall = faces_where(&s, |q, n| {
        n.z.abs() < 0.1 && q.x > 1.0 && q.x < 79.0 && q.y > 1.0 && q.y < 69.0
    });
    assert_eq!(wall.len(), 4);
    let v = volume(&s);
    for a in [30.0, 90.0, 120.0, 180.0, -150.0] {
        expect(
            &format!("Langloch {a}°"),
            shift(&s, &wall, about(v3(40.0, 35.0, 0.0), Z, a)),
            v,
            10,
        );
    }
}

#[test]
fn turning_every_face_turns_the_body() {
    let s = quader_r(5.0, false);
    let all: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for a in [60.0, 90.0, 135.0, 180.0] {
        for axis in [Z, X, v3(1.0, 2.0, 3.0).normalize()] {
            let m = about(v3(7.0, -4.0, 3.0), axis, a);
            expect(&format!("alles {a}°"), shift(&s, &all, m), volume(&s), 10);
        }
    }
}

fn cases(name: &str, s: &Solid, faces: &[Id<Face>], list: &[(f64, f64, usize)]) {
    for &(d, v, f) in list {
        expect(&format!("{name} {d:+}"), offset(s, faces, d), v, f);
    }
}

/// W1 (Fusion): Zwei gleiche Rundungen treffen sich an der Ecke in einer Gehrung.
#[test]
fn mitred_rounds() {
    let s = round_edges(&quader(), 4.0, |m| {
        near(m.z, 20.0) && (near(m.x, 40.0) || near(m.y, 0.0))
    });
    let top = [plane_at(&s, Z, 20.0)];
    cases(
        "Gehrung oben",
        &s,
        &top,
        &[(1.0, 24965.782, 8), (-3.0, 20165.782, 8)],
    );
    cases(
        "Gehrung Seite",
        &s,
        &[plane_at(&s, X, 40.0)],
        &[(2.0, 24958.914, 8)],
    );
}

/// W2 (Fusion): Eine kleine Rundung läuft über eine größere.
#[test]
fn small_round_over_a_large_one() {
    let s = round_edges(&quader(), 5.0, |m| near(m.x, 40.0) && near(m.y, 0.0));
    let s = round_edges(&s, 2.0, |m| near(m.z, 20.0));
    let top = [plane_at(&s, Z, 20.0)];
    cases(
        "Rundung auf Rundung",
        &s,
        &top,
        &[(1.0, 24971.902, 12), (-2.0, 21387.998, 12)],
    );
}

/// W9 (Fusion).
#[test]
fn every_edge_rounded() {
    let s = round_edges(&quader(), 3.0, |_| true);
    let top = [plane_at(&s, Z, 20.0)];
    let list = [
        (2.0, 25725.398, 26),
        (-5.0, 17379.478, 26),
        (-13.0, 7841.283, 26),
    ];
    cases("alle Kanten r3", &s, &top, &list);
}

/// W8 (Fusion): Eine Kerbe schließt sich zur Bohrung oder verschwindet.
#[test]
fn notch_becomes_a_hole() {
    let s = minus(&quader(), &circle_at(39.0, 15.0, 4.0, -5.0, 30.0));
    let side = faces_where(&s, |q, n| n.x > 0.9 && near(q.x, 40.0));
    assert_eq!(side.len(), 2);
    let list = [
        (4.5, 25694.690, 7),
        (-4.5, 21273.839, 8),
        (-5.5, 20700.0, 6),
    ];
    cases("Kerbe, Seite", &s, &side, &list);
    // Bei +3 läge die Seite genau an der Bohrung an (Fusion: 24794,69); das ist hier eine Meldung.
    let e = offset(&s, &side, 3.0).unwrap_err();
    assert_eq!(e.to_string(), planora_i18n::t("kernel-face-op-touching"));
    let notch = cylinder_r(&s, 4.0);
    cases(
        "Kerbe",
        &s,
        &notch,
        &[(2.5, 23874.116, 8), (3.3, 23969.212, 7)],
    );
}

/// W3 (Fusion): Bohrungen, die sich im Körper kreuzen.
#[test]
fn crossing_holes() {
    let along = |axis: DMat4, r: f64| {
        moved(
            &circle_at(0.0, 0.0, r, -40.0, 80.0),
            &(by(20.0, 15.0, 10.0) * axis),
        )
    };
    let (x, y) = (
        DMat4::from_rotation_y(0.5 * PI),
        DMat4::from_rotation_x(0.5 * PI),
    );
    let s = minus(&minus(&quader(), &along(y, 4.0)), &along(x, 4.0));
    let list = [(-1.0, 19168.880, 10), (1.0, 22164.797, 10)];
    cases("gekreuzt r4/r4", &s, &cylinder_r(&s, 4.0), &list);
    let s = minus(&minus(&quader(), &along(y, 4.0)), &along(x, 3.0));
    let v = 24000.0 - 750.0 * PI - 360.0 * PI + crossing(5.0, 3.0);
    cases("gekreuzt r4/r3", &s, &cylinder_r(&s, 4.0), &[(-1.0, v, 9)]);
}

/// W4: Ein Teil der verschobenen Flächen darf den Körper verlassen (Fusion).
#[test]
fn pocket_across_the_edge() {
    let s = pocket();
    let wall = faces_where(&s, |q, _| {
        q.x > 14.0 && q.x < 26.0 && q.y > 9.0 && q.y < 21.0 && q.z > 14.0 && q.z < 19.99
    });
    assert_eq!(wall.len(), 5);
    let go = |x, y, z| shift(&s, &wall, by(x, y, z));
    expect("Tasche x+3", go(3.0, 0.0, 0.0), 23500.0, 11);
    expect("Tasche x+18", go(18.0, 0.0, 0.0), 23650.0, 10);
    expect("Tasche y-12", go(0.0, -12.0, 0.0), 23600.0, 10);
    expect("Tasche z-16", go(0.0, 0.0, -16.0), 22000.0, 10);
    expect_vanished("Tasche x+35", go(35.0, 0.0, 0.0));
}

#[test]
fn hole_across_the_edge() {
    let s = minus(&quader(), &circle_at(10.0, 15.0, 4.0, -5.0, 30.0));
    let s = minus(&s, &circle_at(30.0, 15.0, 5.0, -5.0, 30.0));
    let hole = cylinder_r(&s, 4.0);
    let v = volume(&s);
    let go = |x| shift(&s, &hole, by(x, 0.0, 0.0));
    expect("Bohrung auf die Kante", go(-10.0), v + 160.0 * PI, 9);
    expect_vanished("Bohrung hinaus", go(-20.0));
    expect_vanished("Bohrung in die andere", go(20.0));
}

/// W5 (Fusion): Eine Bohrung kippen; bei 90° liegt sie quer im Körper.
#[test]
fn hole_turned_on_its_side() {
    let s = bored(20.0);
    let hole = cylinder_r(&s, 4.0);
    for (a, v) in [
        (30.0, 22839.168),
        (60.0, 22063.776),
        (85.0, 21981.700),
        (90.0, 21989.381),
    ] {
        let m = about(v3(20.0, 15.0, 10.0), Y, a);
        expect(&format!("Bohrung {a}°"), shift(&s, &hole, m), v, 7);
    }
}
