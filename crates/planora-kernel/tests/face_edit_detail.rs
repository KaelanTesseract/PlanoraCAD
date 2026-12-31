//! Flächen versetzen neben Rundungen, Fasen und glatten Übergängen (Teilprojekt 13, Etappe 2).
//! Sollwerte aus Fusion: Entwurf §9, Fälle O4, N, H, K, L und Y.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::FaceOpError;
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, PI};
use shell_common::*;

const X: DVec3 = DVec3::X;
const Z: DVec3 = DVec3::Z;

fn each(name: &str, s: &Solid, faces: &[Id<Face>], cases: &[(f64, f64, usize)]) {
    for &(d, v, f) in cases {
        expect(&format!("{name} {d:+}"), offset(s, faces, d), v, f);
    }
}

/// Quader mit gerundeter (`chamfer`: gefaster) Oberkante bei x = 40.
fn top_edge(size: f64, chamfer: bool) -> Solid {
    blend(&quader(), size, chamfer, |m| {
        near(m.x, 40.0) && near(m.z, 20.0)
    })
}

/// Langloch r4 mit den Mitten (14, 15) und (26, 15).
fn stadium() -> ProfileLoop {
    let p = DVec2::new;
    ProfileLoop {
        start: p(14.0, 11.0),
        segments: vec![
            Segment::Line { to: p(26.0, 11.0) },
            Segment::Arc {
                center: p(26.0, 15.0),
                sweep: PI,
            },
            Segment::Line { to: p(14.0, 19.0) },
            Segment::Arc {
                center: p(14.0, 15.0),
                sweep: PI,
            },
        ],
    }
}

fn prism(n: usize) -> Solid {
    let r = 10.0 / (PI / n as f64).cos();
    let pts: Vec<DVec2> = (0..n)
        .map(|i| (i as f64 + 0.5) * 2.0 * PI / n as f64)
        .map(|a| DVec2::new(r * a.cos(), r * a.sin()))
        .collect();
    extrude_at(ProfileLoop::polygon(&pts).unwrap(), 0.0, 10.0)
}

#[test]
fn side_between_rounds() {
    let s = quader_r(5.0, false);
    each(
        "O4/N1",
        &s,
        &[plane_at(&s, X, 40.0)],
        &[
            (3.0, 25370.7963, 10),
            (-3.0, 21770.7963, 10),
            (-7.0, 19370.7963, 10),
            (-24.0, 9170.7963, 10),
            (-29.0, 6170.7963, 10),
        ],
    );
}

#[test]
fn two_sides_between_rounds() {
    let s = quader_r(5.0, false);
    each(
        "K3",
        &s,
        &[plane_at(&s, X, 40.0), plane_at(&s, Z, 20.0)],
        &[(2.0, 27247.8760, 10)],
    );
}

/// Fusion baut hier Ecken aus Rundungen mit verschiedenen Radien (V 25111,9896); wir lehnen ab.
#[test]
fn ball_corner_with_two_radii_is_an_error() {
    let s = rounded(&quader(), 3.0, true);
    let e = offset(&s, &cylinder_r(&s, 3.0)[..1], 1.0).unwrap_err();
    assert_eq!(
        e.to_string(),
        planora_i18n::t("kernel-face-op-corner-radii")
    );
}

#[test]
fn rounds_meet() {
    let s = quader_r(5.0, false);
    let side = [plane_at(&s, X, 40.0)];
    each("N1", &s, &side, &[(-30.0, 5570.7963, 6)]);
    assert_eq!(
        offset(&s, &side, -32.0).unwrap_err(),
        FaceOpError::RoundTooBig
    );
}

#[test]
fn round_itself() {
    let s = quader_r(5.0, false);
    let one = &cylinder_r(&s, 5.0)[..1];
    each(
        "N2",
        &s,
        one,
        &[
            (2.0, 26347.7874, 10),
            (-2.0, 20919.4689, 10),
            (-5.0, 17178.0972, 9),
            (-6.0, 15998.0972, 9),
        ],
    );
    let s = blend(&quader(), 5.0, false, |m| near(m.x, 0.0) && near(m.y, 0.0));
    each(
        "N2b",
        &s,
        &cylinder_r(&s, 5.0),
        &[(2.0, 26669.6902, 7), (-5.0, 17500.0, 6), (-6.0, 16320.0, 6)],
    );
}

#[test]
fn round_on_top_edge() {
    let s = top_edge(3.0, false);
    each(
        "N7 oben",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(5.0, 29942.0575, 7), (-4.0, 19142.0575, 7)],
    );
    each(
        "N7 Seite",
        &s,
        &[plane_at(&s, X, 40.0)],
        &[(5.0, 26942.0575, 7)],
    );
    each("Y4", &s, &cylinder_r(&s, 3.0), &[(2.0, 27559.0486, 7)]);
}

#[test]
fn all_edges_rounded() {
    let s = rounded(&quader(), 3.0, true);
    each(
        "N8",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(5.0, 29302.2210, 26), (-5.0, 17379.4777, 26)],
    );
    // Eine Kugelecke allein ändert nichts (wie Fusion).
    let ball = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Sphere { .. }))
        .unwrap()
        .0;
    each("N8 Ecke", &s, &[ball], &[(1.0, 23340.8494, 26)]);
}

#[test]
fn rim_round_of_a_bore() {
    let s = blend(&bored(20.0), 1.0, false, |m| {
        near(m.z, 20.0) && m.x > 15.0 && m.x < 25.0 && m.y > 10.0 && m.y < 20.0
    });
    each(
        "N9 Bohrung",
        &s,
        &cylinder_r(&s, 4.0),
        &[(1.0, 23430.1670, 8), (-1.0, 22422.1606, 8)],
    );
    each(
        "N9 oben",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(5.0, 28737.6682, 8)],
    );
    let rim: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Torus { .. }))
        .map(|(id, _)| id)
        .collect();
    each("N9 Rand", &s, &rim, &[(0.5, 23799.4325, 8)]);
    let s = blend(&circle_at(0.0, 0.0, 10.0, 0.0, 20.0), 3.0, false, |m| {
        near(m.z, 20.0)
    });
    each("F2", &s, &cylinder_r(&s, 10.0), &[(2.0, 8910.2935, 4)]);
}

#[test]
fn pocket_with_round_corners() {
    let s = blend(&pocket(), 2.0, false, |m| near(m.z, 17.5));
    let wall = [plane_at(&s, X, 15.0)];
    each(
        "N19",
        &s,
        &wall,
        &[(3.0, 23667.1681, 15), (-3.0, 23367.1681, 15)],
    );
    assert_eq!(
        offset(&s, &wall, 8.0).unwrap_err(),
        FaceOpError::RoundTooBig
    );
}

#[test]
fn hollow_round_in_a_step() {
    let s = blend(&step(), 3.0, false, |m| near(m.x, 20.0) && near(m.z, 10.0));
    each(
        "K5 Stufe",
        &s,
        &[plane_at(&s, Z, 10.0)],
        &[(3.0, 19857.9425, 9), (-3.0, 16257.9425, 9)],
    );
    each(
        "K5 Kehle",
        &s,
        &cylinder_r(&s, 3.0),
        &[(1.0, 18895.7522, 9)],
    );
}

#[test]
fn chamfer_keeps_its_size() {
    let s = top_edge(2.0, true);
    each(
        "N6 oben",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(5.0, 29940.0, 7), (-3.0, 20340.0, 7)],
    );
    each(
        "Y7",
        &s,
        &[plane_at(&s, X, 40.0)],
        &[(5.0, 26940.0, 7), (-5.0, 20940.0, 7)],
    );
    each(
        "N6 Fase",
        &s,
        &faces_where(&s, |_, n| n.x > 0.1 && n.z > 0.1),
        &[(1.0, 23994.8528, 7)],
    );
    let s = top_edge(12.0, true);
    each(
        "Y2",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(5.0, 27840.0, 7), (-3.0, 18240.0, 7)],
    );
    let s = quader_r(5.0, true);
    each(
        "H4",
        &s,
        &[plane_at(&s, X, 40.0)],
        &[(3.0, 24800.0, 10), (-3.0, 21200.0, 10)],
    );
    let s = blend(&step(), 3.0, true, |m| near(m.x, 20.0) && near(m.z, 10.0));
    each("K6", &s, &[plane_at(&s, Z, 10.0)], &[(3.0, 19935.0, 9)]);
}

#[test]
fn round_chamfer_keeps_its_size() {
    let s = blend(&bored(20.0), 1.0, true, |m| {
        near(m.z, 20.0) && m.x > 15.0 && m.x < 25.0 && m.y > 10.0 && m.y < 20.0
    });
    each(
        "K1 Bohrung",
        &s,
        &cylinder_r(&s, 4.0),
        &[(1.0, 23424.0413, 8), (-1.0, 22412.4485, 8)],
    );
    each(
        "K1 oben",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(5.0, 28729.7494, 8)],
    );
    let s = blend(&circle_at(0.0, 0.0, 10.0, 0.0, 20.0), 3.0, true, |m| {
        near(m.z, 20.0)
    });
    each(
        "K2 Mantel",
        &s,
        &cylinder_r(&s, 10.0),
        &[(2.0, 8736.7692, 4)],
    );
    each(
        "K2 Deckel",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(2.0, 6657.0348, 4)],
    );
}

#[test]
fn slope_that_is_no_chamfer_stays() {
    // Ungleiche Fase 2 (oben) × 4 (Seite).
    let cut = ProfileLoop::polygon(&[
        DVec2::new(38.0, 20.0),
        DVec2::new(40.0, 16.0),
        DVec2::new(45.0, 16.0),
        DVec2::new(45.0, 25.0),
        DVec2::new(38.0, 25.0),
    ])
    .unwrap();
    let frame = planora_math::Frame {
        origin: v3(0.0, 35.0, 0.0),
        x: X,
        y: Z,
        z: -DVec3::Y,
    };
    let tool = k()
        .extrude(
            &Profile {
                outer: cut,
                holes: vec![],
            },
            &frame,
            40.0,
        )
        .unwrap();
    let s = minus(&quader(), &tool);
    // Die Schräge verlängert sich nach oben: oben fehlt jetzt kein Streifen mehr, sondern mehr.
    let got = offset(&s, &[plane_at(&s, Z, 20.0)], 5.0).unwrap();
    assert!((volume(&got[0]) - (30000.0 - 30.0 * 0.5 * 9.0 * 4.5)).abs() < 1e-3);
    for (n, plus, minus) in [(6, 3671.9477, 3210.0675), (8, 3439.3939, 3108.0231)] {
        let s = prism(n);
        each(
            &format!("H{n}"),
            &s,
            &[plane_at(&s, X, 10.0)],
            &[(2.0, plus, n + 2), (-2.0, minus, n + 2)],
        );
    }
    let s = pyramid(6.0);
    each(
        "F1",
        &s,
        &[plane_at(&s, Z, 6.0)],
        &[(2.0, 1322.6667, 6), (-2.0, 1045.3333, 6)],
    );
}

#[test]
fn slot_moves_as_a_whole() {
    let hole = minus(&quader(), &extrude_at(stadium(), -5.0, 30.0));
    let wall = [plane_at(&hole, DVec3::Y, 11.0)];
    let end = [cylinder_r(&hole, 4.0)[0]];
    for (name, f) in [("L1", &wall), ("L2", &end)] {
        each(
            name,
            &hole,
            f,
            &[
                (1.0, 21994.5133, 10),
                (-1.0, 20029.2037, 10),
                (4.0, 24000.0, 6),
                (5.0, 24000.0, 6),
            ],
        );
    }
    let body = extrude_at(stadium(), 0.0, 20.0);
    let wall = [plane_at(&body, DVec3::Y, 19.0)];
    let end = [cylinder_r(&body, 4.0)[0]];
    for (name, f) in [("L4", &wall), ("L5", &end)] {
        each(name, &body, f, &[(1.0, 3970.7963, 6), (-1.0, 2005.4867, 6)]);
    }
    expect_vanished("L7 -4", offset(&body, &wall, -4.0));
    expect_vanished("L7 -5", offset(&body, &wall, -5.0));
}

/// Am gebogenen Langloch wandern beide Enden und der äußere Bogen als glatte Kette; der innere rollt
/// wie eine Rundung mit. Früher rückte der äußere Bogen auf die falsche Seite und das Loch
/// verschwand ohne Meldung.
#[test]
fn a_curved_slot_moves_along() {
    let slotted = |r: f64| {
        let block = extrude_at(rect(-15.0, -15.0, 25.0, 25.0), 0.0, 30.0);
        minus(&block, &extrude_at(curved_slot(r, 1.8).0, -1.0, 32.0))
    };
    let s = slotted(4.2);
    let ends = cylinder_r(&s, 4.2);
    assert_eq!(ends.len(), 2);
    for wall in ends.into_iter().chain(cylinder_r(&s, 10.2)) {
        for d in [0.5, 0.063, -0.063, -0.3] {
            let what = format!("{wall:?} {d}");
            let got = offset(&s, &[wall], d).unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!((got.len(), got[0].faces.len()), (1, 10), "{what}");
            let (is, want) = (volume(&got[0]), volume(&slotted(4.2 - d)));
            assert!((is - want).abs() < 1e-6 * want, "{what}: {is} statt {want}");
        }
    }
}

/// Gedreht und weit weg vom Ursprung kommt dasselbe heraus.
#[test]
fn far_and_tilted() {
    let m = DMat4::from_translation(v3(900.0, -700.0, 400.0))
        * DMat4::from_rotation_z(53f64.to_radians())
        * DMat4::from_rotation_y(17f64.to_radians())
        * DMat4::from_rotation_x(31f64.to_radians());
    let far = |s: &Solid| s.transformed(&m).unwrap();
    // Die Nummern der Flächen bleiben beim Bewegen gleich.
    let s = quader_r(5.0, false);
    let there = far(&s);
    each(
        "O4",
        &there,
        &same_faces(&there, &[plane_at(&s, X, 40.0)]),
        &[(3.0, 25370.7963, 10)],
    );
    let s = blend(&bored(20.0), 1.0, false, |m| {
        near(m.z, 20.0) && m.x > 15.0 && m.x < 25.0 && m.y > 10.0 && m.y < 20.0
    });
    let there = far(&s);
    each(
        "N9",
        &there,
        &same_faces(&there, &cylinder_r(&s, 4.0)),
        &[(1.0, 23430.1670, 8)],
    );
    let s = pyramid(10.0);
    let there = far(&s);
    each(
        "N3",
        &there,
        &same_faces(&there, &faces_where(&s, |_, n| n.z > 0.1 && n.y > 0.1)),
        &[(1.0, 1474.7547, 5)],
    );
}
