//! „Silhouette geteilt“ und Teilen an Freiformflächen (T-C16, Restpunkte 5.9).
//!
//! In Fusion gemessen sind nur das Halbellipsoid in X (dort 5 Flächen, weil Fusion eine seiner Flächen
//! von sich aus teilt; bei uns 4) und das Volumen des Ellipsoids in Z. Alles andere ist nachgerechnet.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::face_ops::{
    BodySplit, Cutter, FaceCutter, FaceOpError, SilhouetteKind, silhouette_split, split_body,
    split_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI, Tolerance};
use shell_common::*;

/// Die Hälfte des Ellipsoids mit den Halbachsen 30, 20 und 16.
const HALF: f64 = 2.0 / 3.0 * PI * 30.0 * 20.0 * 16.0;

fn outlined(s: &Solid, view: DVec3, kind: SilhouetteKind) -> Result<BodySplit, FaceOpError> {
    silhouette_split(s, view, kind, &Tolerance::default(), None)
}

fn places() -> [DMat4; 2] {
    let turn = DMat4::from_axis_angle(v3(1.0, 2.0, -0.5).normalize(), 0.8);
    [
        DMat4::IDENTITY,
        DMat4::from_translation(v3(7.0, -3.0, 11.0)) * turn,
    ]
}

#[track_caller]
fn one(what: &str, got: &[Solid], want: f64, faces: usize) {
    assert_eq!(got.len(), 1, "{what}");
    validate(&got[0]).unwrap();
    let v = volume(&got[0]);
    assert!((v - want).abs() < 1e-3, "{what}: {v} statt {want}");
    assert_eq!(got[0].faces.len(), faces, "{what}");
}

#[test]
fn free_bodies_split_at_their_silhouette() {
    let (ell, half) = (ellipsoid(), half_ellipsoid());
    for (what, s, view, whole, faces, side) in [
        (
            "Ellipsoid Z",
            &ell,
            DVec3::Z,
            2.0 * HALF,
            2,
            Some((HALF, 2)),
        ),
        (
            "Ellipsoid X",
            &ell,
            DVec3::X,
            2.0 * HALF,
            2,
            Some((HALF, 2)),
        ),
        (
            "schief",
            &ell,
            v3(0.3, -0.5, 0.7),
            2.0 * HALF,
            2,
            Some((HALF, 2)),
        ),
        ("halb X", &half, DVec3::X, HALF, 4, Some((HALF / 2.0, 3))),
        ("halb Y", &half, DVec3::Y, HALF, 4, Some((HALF / 2.0, 3))),
        // Der Umriss ist der Rand selbst: nichts zu teilen.
        ("halb Z", &half, DVec3::Z, HALF, 2, None),
        ("halb von unten", &half, -DVec3::Z, HALF, 2, None),
    ] {
        for (i, place) in places().into_iter().enumerate() {
            let s = moved(s, &place);
            let view = place.transform_vector3(view);
            let name = format!("{what}, Lage {i}");
            let got = outlined(&s, view, SilhouetteKind::Faces).unwrap();
            one(&name, &got.outside, whole, faces);
            let got = outlined(&s, view, SilhouetteKind::Solid);
            match side {
                Some((volume, faces)) => {
                    let got = got.unwrap();
                    one(&name, &got.inside, volume, faces);
                    one(&name, &got.outside, volume, faces);
                }
                None => assert_eq!(got.unwrap_err(), FaceOpError::NoIntersection, "{name}"),
            }
        }
    }
}

/// Eine gezogene Splinefläche längs der Ansicht ist eine Wand, quer dazu hat sie gerade Umrisse.
#[test]
fn a_drawn_spline_has_walls_and_lines() {
    let s = spline_block();
    let whole = volume(&s);
    for (view, faces) in [(DVec3::Z, 10), (DVec3::Y, 10), (DVec3::X, 12)] {
        let got = outlined(&s, view, SilhouetteKind::Faces).unwrap();
        one(&format!("{view}"), &got.outside, whole, faces);
        let got = outlined(&s, view, SilhouetteKind::Solid).unwrap();
        let sum = volume(&got.inside[0]) + volume(&got.outside[0]);
        assert!((sum - whole).abs() < 1e-3, "{view}: {sum}");
    }
}

fn block(a: DVec3, b: DVec3) -> Solid {
    let s = k().make_box(b - a).unwrap();
    moved(&s, &DMat4::from_translation(a))
}

fn common(a: &Solid, b: &Solid) -> Solid {
    k().boolean(a, b, BoolOp::Intersection).unwrap()
}

fn by(body: &Solid, tool: &Solid, extend: bool) -> Result<BodySplit, FaceOpError> {
    let cutter = Cutter::Face {
        solid: tool,
        face: curved(tool)[0],
    };
    split_body(body, &cutter, extend, &Tolerance::default(), None)
}

/// Inneres eines Ellipsoids zwischen zwei Höhen, nur x > 0.
fn slice(a: f64, b: f64) -> f64 {
    let up = |z: f64| z - z * z * z / 3.0 / 256.0;
    PI * 300.0 * (up(b) - up(a))
}

#[test]
fn a_free_face_cuts_a_body() {
    let (ell, half, spline) = (ellipsoid(), half_ellipsoid(), spline_block());
    let low = block(v3(5.0, -10.0, 2.0), v3(35.0, 20.0, 9.0));
    let under = volume(&common(&low, &spline));
    // Der Reihe nach: ganz im Körper, quer hindurch, und einmal nur mit Verlängern.
    for (what, body, tool, core, faces, needs) in [
        (
            "ganz innen",
            block(DVec3::splat(-40.0), DVec3::splat(40.0)),
            &ell,
            2.0 * HALF,
            (1, 7),
            false,
        ),
        (
            "quer",
            block(v3(0.0, -40.0, -5.0), v3(40.0, 40.0, 5.0)),
            &ell,
            slice(-5.0, 5.0),
            (4, 8),
            false,
        ),
        (
            "halb",
            block(v3(0.0, -40.0, 2.0), v3(40.0, 40.0, 8.0)),
            &half,
            slice(2.0, 8.0),
            (4, 8),
            false,
        ),
        (
            "halb, länger",
            block(v3(0.0, -40.0, -5.0), v3(40.0, 40.0, 5.0)),
            &half,
            slice(-5.0, 5.0),
            (4, 8),
            true,
        ),
        ("Spline", low.clone(), &spline, under, (6, 6), false),
        (
            "Spline, höher",
            block(v3(5.0, -10.0, -20.0), v3(35.0, 20.0, 90.0)),
            &spline,
            under * 110.0 / 7.0,
            (6, 6),
            true,
        ),
    ] {
        for (i, place) in places().into_iter().enumerate() {
            let (body, tool) = (moved(&body, &place), moved(tool, &place));
            let name = format!("{what}, Lage {i}");
            let got = by(&body, &tool, true).unwrap();
            let whole = volume(&body);
            one(&name, &got.inside, core, faces.0);
            one(&name, &got.outside, whole - core, faces.1);
            let drawn = by(&body, &tool, false);
            if needs {
                assert_eq!(drawn.unwrap_err(), FaceOpError::ToolTooShort, "{name}");
            } else {
                one(&name, &drawn.unwrap().inside, core, faces.0);
            }
        }
    }
}

/// Über das Ende des Splines hinaus geht es ein Stück natürlich weiter, dann kommt eine Meldung.
#[test]
fn a_free_face_extends_only_a_little() {
    let spline = spline_block();
    let near = block(v3(-0.5, -10.0, 2.0), v3(40.5, 20.0, 9.0));
    let got = by(&near, &spline, true).unwrap();
    let sum = volume(&got.inside[0]) + volume(&got.outside[0]);
    assert!((sum - volume(&near)).abs() < 1e-4, "{sum}");
    let far = block(v3(-30.0, -10.0, 2.0), v3(70.0, 20.0, 9.0));
    assert!(matches!(
        by(&far, &spline, true),
        Err(FaceOpError::Unsupported(_))
    ));
    let beside = block(v3(-30.0, 40.0, 2.0), v3(70.0, 50.0, 9.0));
    assert_eq!(
        by(&beside, &spline, true).unwrap_err(),
        FaceOpError::NoIntersection
    );
}

/// Ein Hohlraum neben dem Schnitt bleibt auf seiner Seite.
#[test]
fn a_cavity_stays_on_its_side() {
    let spline = spline_block();
    let body = block(v3(5.0, -10.0, 2.0), v3(35.0, 20.0, 9.0));
    let under = volume(&common(&body, &spline));
    for (y, low) in [(-8.0, true), (14.0, false)] {
        let hole = block(v3(15.0, y, 4.0), v3(20.0, y + 3.0, 6.0));
        let got = by(&minus(&body, &hole), &spline, true).unwrap();
        let (a, b) = if low { (30.0, 0.0) } else { (0.0, 30.0) };
        one("innen", &got.inside, under - a, if low { 12 } else { 6 });
        let above = volume(&body) - under - b;
        one("außen", &got.outside, above, if low { 6 } else { 12 });
    }
}

#[test]
fn a_free_face_cuts_faces() {
    let tol = Tolerance::default();
    let ell = ellipsoid();
    let body = block(v3(0.0, -40.0, -5.0), v3(40.0, 40.0, 5.0));
    let all: Vec<_> = body.faces.iter().map(|(id, _)| id).collect();
    let cutter = Cutter::Face {
        solid: &ell,
        face: curved(&ell)[0],
    };
    let by = FaceCutter::Surface {
        cutter,
        extend: true,
    };
    let got = split_faces(&body, &all, &[by], &tol, None).unwrap();
    validate(&got.solid).unwrap();
    // Oben und unten kommt je ein Stück dazu, an der Seite bei x = 0 zwei.
    assert_eq!(got.solid.faces.len(), 10);
    assert!((volume(&got.solid) - volume(&body)).abs() < 1e-4);
}
