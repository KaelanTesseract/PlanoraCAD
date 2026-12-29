//! Flächen versetzen und ersetzen an Kugeln und Tori (Teilprojekt 13, Etappe 2). Diese Träger sind
//! in sich geschlossen; das Ergebnis darf nicht davon abhängen, wo ihre Pole und Nähte liegen.
//! Sollwerte: Formeln für Kugelabschnitt und Drehkörper.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{ReplaceTarget, replace_faces};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use shell_common::*;

const X: DVec3 = DVec3::X;
const Z: DVec3 = DVec3::Z;

fn ball(r: f64, c: DVec3) -> Solid {
    let half = ProfileLoop {
        start: DVec2::new(0.0, -r),
        segments: vec![Segment::Arc {
            center: DVec2::ZERO,
            sweep: PI,
        }],
    };
    let s = revolve(&half, &Frame::WORLD, &Tolerance::default()).unwrap();
    moved(&s, &DMat4::from_translation(c))
}

/// Ring um z (Mittenradius 12, Rohr r4), davon der Teil unter der Höhe `h`.
fn cut_ring(h: f64) -> Solid {
    let half = (16.0 - h * h).sqrt();
    let p = DVec2::new;
    let line = |x, y| Segment::Line { to: p(x, y) };
    let chain = ProfileLoop {
        start: p(0.0, h),
        segments: vec![
            line(12.0 - half, h),
            Segment::Arc {
                center: p(12.0, 0.0),
                sweep: 2.0 * (-h / 4.0).acos(),
            },
            line(20.0, h),
            line(20.0, h + 5.0),
            line(0.0, h + 5.0),
        ],
    };
    let s = revolve(&chain, &Frame::WORLD, &Tolerance::default()).unwrap();
    below_z(&s, h)
}

/// Was von `s` bei x < `x` bleibt.
fn below_x(s: &Solid, x: f64) -> Solid {
    minus(
        s,
        &extrude_at(rect(x, -90.0, x + 180.0, 90.0), -90.0, 180.0),
    )
}

fn below_z(s: &Solid, z: f64) -> Solid {
    minus(s, &extrude_at(rect(-90.0, -90.0, 90.0, 90.0), z, 180.0))
}

/// Verschiedene Lagen im Raum; die erste ist die gegebene.
fn poses(n: usize) -> impl Iterator<Item = DMat4> {
    (0..n).map(|i| {
        let t = i as f64;
        if i == 0 {
            return DMat4::IDENTITY;
        }
        DMat4::from_translation(v3(
            (37.0 * t) % 211.0 - 90.0,
            (59.0 * t) % 173.0 - 80.0,
            (83.0 * t) % 199.0 - 95.0,
        )) * DMat4::from_rotation_z(0.5 * t)
            * DMat4::from_rotation_x(1.3 * t)
            * DMat4::from_rotation_y(3.3 * t)
    })
}

/// Derselbe Versatz in vielen Lagen; die Nummern der Flächen bleiben beim Bewegen gleich.
fn everywhere(name: &str, s: &Solid, faces: &[Id<Face>], d: f64, v: f64, count: usize) {
    for (i, m) in poses(24).enumerate() {
        let s = moved(s, &m);
        expect(
            &format!("{name} {d:+} Lage {i}"),
            offset(&s, &same_faces(&s, faces), d),
            v,
            count,
        );
    }
}

/// Kugel r10, davon x < `x`; versetzt wird die Schnittfläche.
#[test]
fn flat_of_a_cut_ball_passes_the_middle() {
    let s = ball(10.0, DVec3::ZERO);
    for (x, d, v) in [
        (4.0, -5.6, 1596.030),
        (4.0, -4.1, 2062.980),
        (-4.0, 5.0, 2407.507),
    ] {
        let s = below_x(&s, x);
        let v = {
            let to: f64 = x + d;
            let exact = PI * (2000.0 / 3.0 + 100.0 * to - to.powi(3) / 3.0);
            assert!((exact - v).abs() < 1e-3);
            exact
        };
        everywhere(&format!("Kugel x<{x}"), &s, &[plane_at(&s, X, x)], d, v, 2);
    }
}

#[test]
fn flat_on_a_ball_knob() {
    let knob = |s: &Solid| union(&quader(), s);
    let s = ball(8.0, v3(20.0, 15.0, 24.0));
    let side = knob(&below_x(&s, 24.0));
    let f = plane_at(&side, X, 24.0);
    let v = expect_volume(&knob(&below_x(&s, 19.0)), 24743.723);
    everywhere("Knauf x<24", &side, &[f], -5.0, v, 8);
    let side = knob(&below_x(&s, 16.0));
    let f = plane_at(&side, X, 16.0);
    let v = expect_volume(&knob(&below_x(&s, 21.0)), 25065.834);
    everywhere("Knauf x<16", &side, &[f], 5.0, v, 8);
    let flat = knob(&below_z(&s, 29.0));
    let f = plane_at(&flat, Z, 29.0);
    let v = expect_volume(&knob(&s), 25809.557);
    everywhere("Knauf oben flach", &flat, &[f], 3.5, v, 7);
}

fn expect_volume(s: &Solid, about: f64) -> f64 {
    let v = volume(s);
    assert!((v - about).abs() < 1e-3, "{v} statt {about}");
    v
}

#[test]
fn hole_through_a_ball_closes() {
    let s = ball(10.0, DVec3::ZERO);
    let s = minus(&s, &circle_at(0.0, 0.0, 3.0, -20.0, 40.0));
    everywhere(
        "Kugel mit Bohrung",
        &s,
        &cylinder_r(&s, 3.0),
        3.3,
        4000.0 * PI / 3.0,
        1,
    );
}

#[test]
fn hole_through_a_knob_closes() {
    let knob = union(&quader(), &ball(8.0, v3(20.0, 15.0, 24.0)));
    let v = expect_volume(&knob, 25809.557);
    let s = minus(&knob, &circle_at(20.0, 15.0, 3.0, -5.0, 50.0));
    everywhere("Knauf mit Bohrung", &s, &cylinder_r(&s, 3.0), 3.5, v, 7);
}

#[test]
fn flat_of_a_cut_ring() {
    // Kreisabschnitt des Rohrs unter der Höhe h, einmal herumgeführt.
    let v = |h: f64| {
        let a = (-h / 4.0).acos();
        24.0 * PI * (16.0 * a + h * (16.0 - h * h).sqrt())
    };
    for (z, d) in [(1.0, -3.0), (-1.0, 2.0)] {
        let s = cut_ring(z);
        everywhere(
            &format!("Ring z<{z}"),
            &s,
            &[plane_at(&s, Z, z)],
            d,
            v(z + d),
            2,
        );
    }
}

#[test]
fn lens_vanishes() {
    let s = k()
        .boolean(
            &ball(10.0, v3(0.0, 0.0, -6.0)),
            &ball(10.0, v3(0.0, 0.0, 6.0)),
            BoolOp::Intersection,
        )
        .unwrap();
    let cap = faces_where(&s, |p, _| p.z > 1e-3);
    for m in poses(24) {
        let s = moved(&s, &m);
        expect_vanished("Linse", offset(&s, &same_faces(&s, &cap), -8.9));
    }
}

/// Der Berührkreis der Rundung liegt genau auf dem Scheitel des Rohrs.
#[test]
fn round_rim_does_not_depend_on_the_pose() {
    let s = rounded_rim(&bored(20.0), 1.0, 4.5);
    let f = plane_at(&s, -Z, 0.0);
    let v = volume(&s);
    everywhere(
        "Bohrungsrand r1, unten",
        &s,
        &[f],
        1.0,
        v + 1200.0 - 16.0 * PI,
        8,
    );
    let s = rounded_rim(&round_boss(), 2.0, 4.5);
    let v = volume(&s);
    assert!((v - 24526.638).abs() < 1e-3, "{v}");
    let f = plane_at(&s, -Z, 0.0);
    everywhere("Zapfenfuß r2, unten", &s, &[f], 1.0, v + 1200.0, 9);
}

/// Kreiskante um (20, 15) auf der Höhe z = 20 gerundet.
fn rounded_rim(s: &Solid, r: f64, reach: f64) -> Solid {
    let edges = s
        .edges
        .iter()
        .filter(|(_, e)| {
            let m = e.curve.point(0.5 * (e.t0 + e.t1)) - v3(20.0, 15.0, 20.0);
            m.z.abs() < 1e-6 && m.length() < reach
        })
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

#[test]
fn top_by_a_whole_ball() {
    let s = quader();
    let target = ball(40.0, v3(20.0, 15.0, -12.0));
    let face = target.faces.iter().next().unwrap().0;
    let got = replace_faces(
        &s,
        &[plane_at(&s, Z, 20.0)],
        ReplaceTarget::Face(&target, face),
        &Tolerance::default(),
        None,
    );
    let got = got.unwrap_or_else(|e| panic!("{e} ({e:?})"));
    let v = volume(&got[0]);
    assert!((v - 30310.194).abs() < 1e-2, "{v}");
}
