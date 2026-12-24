//! Fläche ersetzen (Teilprojekt 13, Etappe 2). Sollwerte aus Fusion: Entwurf §9, Fälle E, X und Z.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{FaceOpError, ReplaceTarget, replace_faces};
use planora_kernel::*;
use planora_math::{DVec3, Frame, Tolerance};
use shell_common::*;

const X: DVec3 = DVec3::X;
const Z: DVec3 = DVec3::Z;

fn by(s: &Solid, faces: &[Id<Face>], t: ReplaceTarget<'_>) -> Result<Vec<Solid>, FaceOpError> {
    replace_faces(s, faces, t, &Tolerance::default(), None)
}

/// Ersetzt durch die Ebene z = h + k·x.
fn plane(s: &Solid, faces: &[Id<Face>], h: f64, k: f64) -> Result<Vec<Solid>, FaceOpError> {
    let frame = Frame::from_origin_normal(v3(0.0, 0.0, h), v3(-k, 0.0, 1.0).normalize());
    let up = by(s, faces, ReplaceTarget::Plane(frame));
    // Die Richtung der Zielebene ist egal.
    let frame = Frame::from_origin_normal(v3(0.0, 0.0, h), v3(k, 0.0, -1.0).normalize());
    let down = by(s, faces, ReplaceTarget::Plane(frame));
    match (&up, &down) {
        (Ok(a), Ok(b)) => assert!((volume(&a[0]) - volume(&b[0])).abs() < 1e-6),
        (a, b) => assert_eq!(a.is_err(), b.is_err()),
    }
    up
}

fn top(s: &Solid) -> [Id<Face>; 1] {
    [plane_at(s, Z, 20.0)]
}

#[test]
fn top_by_a_plane() {
    let s = quader();
    expect("E1 28", plane(&s, &top(&s), 28.0, 0.0), 33600.0, 6);
    expect("E1 12", plane(&s, &top(&s), 12.0, 0.0), 14400.0, 6);
    let b = expect("Z1 hoch", plane(&s, &top(&s), 24.0, 0.2), 33600.0, 6);
    let high = b
        .vertices
        .iter()
        .map(|(_, v)| v.point.z)
        .fold(0.0, f64::max);
    assert!((high - 32.0).abs() < 1e-9);
    expect("Z1 tief", plane(&s, &top(&s), 12.0, 0.2), 19200.0, 6);
}

/// Liegende Walze r40 mit dem Scheitel bei z = 30, von y0 bis y1.
fn roll(y0: f64, y1: f64) -> (Solid, Id<Face>) {
    let frame = Frame {
        origin: v3(20.0, y1, -10.0),
        x: X,
        y: Z,
        z: -DVec3::Y,
    };
    let profile = Profile {
        outer: ProfileLoop::circle(planora_math::DVec2::ZERO, 40.0),
        holes: vec![],
    };
    let s = k().extrude(&profile, &frame, y1 - y0).unwrap();
    let f = cylinder_r(&s, 40.0)[0];
    (s, f)
}

#[test]
fn top_by_a_cylinder() {
    let s = quader();
    let (t, f) = roll(-5.0, 35.0);
    let arc = 0.5f64.asin() + 0.5 * 0.75f64.sqrt();
    let want = 30.0 * (1600.0 * arc - 400.0);
    expect("E2", by(&s, &top(&s), ReplaceTarget::Face(&t, f)), want, 6);
    // Genau so breit wie der Quader reicht.
    let (t, f) = roll(0.0, 30.0);
    expect(
        "E2 bündig",
        by(&s, &top(&s), ReplaceTarget::Face(&t, f)),
        want,
        6,
    );
    let (t, f) = roll(5.0, 35.0);
    let e = by(&s, &top(&s), ReplaceTarget::Face(&t, f)).unwrap_err();
    assert_eq!(e, FaceOpError::TargetTooSmall);
}

/// Eine Walze, die von oben in den Quader drückt: Die Zielfläche zeigt andersherum.
#[test]
fn top_by_a_hollow_cylinder() {
    let s = quader();
    let frame = Frame {
        origin: v3(20.0, 35.0, 55.0),
        x: X,
        y: Z,
        z: -DVec3::Y,
    };
    let profile = Profile {
        outer: ProfileLoop::circle(planora_math::DVec2::ZERO, 40.0),
        holes: vec![],
    };
    let t = k().extrude(&profile, &frame, 40.0).unwrap();
    let f = cylinder_r(&t, 40.0)[0];
    let arc = 0.5f64.asin() + 0.5 * 0.75f64.sqrt();
    let want = 30.0 * (55.0 * 40.0 - 1600.0 * arc);
    expect(
        "hohl",
        by(&s, &top(&s), ReplaceTarget::Face(&t, f)),
        want,
        6,
    );
}

#[test]
fn target_with_a_hole_is_too_small() {
    let s = quader();
    let plate = minus(
        &extrude_at(rect(-5.0, -5.0, 45.0, 35.0), 24.0, 4.0),
        &circle_at(20.0, 15.0, 3.0, 20.0, 10.0),
    );
    let f = plane_at(&plate, Z, 28.0);
    let e = by(&s, &top(&s), ReplaceTarget::Face(&plate, f)).unwrap_err();
    assert_eq!(e, FaceOpError::TargetTooSmall);
}

#[test]
fn target_that_misses_the_neighbours() {
    let s = quader();
    let sides = [plane_at(&s, X, 40.0), plane_at(&s, -X, 0.0)];
    let bore = bored(20.0);
    for (name, s, f) in [
        ("X2", &s, sides.to_vec()),
        ("X3", &bore, cylinder_r(&bore, 4.0)),
        ("X4", &s, sides[..1].to_vec()),
    ] {
        assert_eq!(
            plane(s, &f, 25.0, 0.0).unwrap_err(),
            FaceOpError::SmoothNeighbour,
            "{name}"
        );
    }
    // Eine Rundung oder ihr glatter Nachbar im Langloch hat keinen scharfen Rand.
    let s = quader_r(5.0, false);
    let e = plane(&s, &cylinder_r(&s, 5.0)[..1], 25.0, 0.0).unwrap_err();
    assert_eq!(e, FaceOpError::SmoothNeighbour);
}

#[test]
fn next_to_rounds_and_chamfers() {
    let s = quader_r(5.0, false);
    expect("Z2", plane(&s, &top(&s), 24.0, 0.2), 32999.1149, 10);
    let edge = |s: &Solid| {
        s.edges
            .iter()
            .find(|(_, e)| {
                let m = e.curve.point(0.5 * (e.t0 + e.t1));
                (m.x - 40.0).abs() < 1e-6 && (m.z - 20.0).abs() < 1e-6
            })
            .unwrap()
            .0
    };
    let with = |kind: BlendKind| {
        let s = quader();
        let edges = vec![BlendEdge {
            edge: edge(&s),
            first_face: None,
        }];
        k().blend(
            &s,
            &BlendRequest {
                edges,
                kind,
                tangent_chain: false,
            },
        )
        .unwrap()
        .solid
    };
    let s = with(BlendKind::Fillet { radius: 3.0 });
    expect("X10", plane(&s, &top(&s), 25.0, 0.0), 29942.0575, 7);
    let s = with(BlendKind::ChamferEqual { distance: 2.0 });
    expect("Z3", plane(&s, &top(&s), 24.0, 0.2), 31150.0, 7);
}

#[test]
fn several_faces_and_steps() {
    let s = step();
    let low = [plane_at(&s, Z, 10.0)];
    expect("X5", plane(&s, &low, 5.0, 0.0), 15000.0, 8);
    let both = [plane_at(&s, Z, 10.0), plane_at(&s, Z, 20.0)];
    expect("Z4", plane(&s, &both, 25.0, 0.0), 30000.0, 6);
    let s = round_boss();
    expect(
        "Z5",
        plane(&s, &[plane_at(&s, Z, 30.0)], 26.0, 0.0),
        24301.5929,
        8,
    );
}
