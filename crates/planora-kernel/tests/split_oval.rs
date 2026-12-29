//! Teilen und „Silhouette geteilt“ mit ovalen Zylindern und Kegeln (T-C16). Sollwerte aus Fusion:
//! `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`.

mod shell_common;

use planora_kernel::face_ops::{
    Cutter, FaceCutter, FaceOpError, SilhouetteKind, silhouette_split, split_body, split_faces,
};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use shell_common::*;

/// Fusions Anzeige rundet auf 0,001 mm³.
const SHOWN: f64 = 1.5e-3;

/// Zylinder r 10 oder Kegelstumpf 10 auf 5, Höhe 30, in x um 1,6 gestreckt.
fn oval(cone: bool) -> Solid {
    let tol = Tolerance::default();
    let r = if cone { 5.0 } else { 10.0 };
    let chain = profile::ProfileLoop {
        start: planora_math::DVec2::ZERO,
        segments: [(10.0, 0.0), (r, 30.0), (0.0, 30.0)]
            .map(|(x, y)| profile::Segment::Line {
                to: planora_math::DVec2::new(x, y),
            })
            .to_vec(),
    };
    let axis = Frame::from_origin_normal(DVec3::ZERO, DVec3::Z);
    let round = revolve(&chain, &axis, &tol).unwrap();
    round.scaled(DVec3::ZERO, v3(1.6, 1.0, 1.0)).unwrap()
}

fn side(s: &Solid) -> Id<Face> {
    let mut faces = s.faces.iter();
    faces.find(|(_, f)| f.surface.is_elliptic()).unwrap().0
}

fn block(lo: DVec3, hi: DVec3) -> Solid {
    moved(
        &k().make_box(hi - lo).unwrap(),
        &DMat4::from_translation(lo),
    )
}

/// Alle Lagen im Raum: gerade, und schräg gedreht und verschoben.
fn places() -> [DMat4; 2] {
    let turn = DMat4::from_rotation_z(0.7) * DMat4::from_rotation_x(1.1);
    [
        DMat4::IDENTITY,
        DMat4::from_translation(v3(13.0, -7.0, 4.0)) * turn,
    ]
}

/// Gültig, ohne Freiformflächen, und die Volumen stimmen auf Fusions Anzeige.
fn are(what: &str, got: &[Solid], want: &[f64]) {
    let volumes: Vec<f64> = got.iter().map(volume).collect();
    println!("{what}: {volumes:.4?} erwartet {want:.4?}");
    assert_eq!(got.len(), want.len(), "{what}");
    for (s, (v, w)) in got.iter().zip(volumes.iter().zip(want)) {
        validate(s).unwrap();
        assert!((v - w).abs() < SHOWN, "{what}: {v} statt {w}");
        let free = |f: &Face| matches!(f.surface, Surface::Nurbs(_));
        assert!(!s.faces.iter().any(|(_, f)| free(f)), "{what}: Freiform");
    }
}

#[test]
fn an_oval_wall_cuts_a_body() {
    let tol = Tolerance::default();
    let block = block(v3(-30.0, -5.0, 5.0), v3(30.0, 25.0, 20.0));
    for m in places() {
        for (cone, want) in [
            (false, [6065.779, 20934.221]),
            (true, [4145.460, 22854.540]),
        ] {
            let tool = moved(&oval(cone), &m);
            let cutter = Cutter::Face {
                solid: &tool,
                face: side(&tool),
            };
            for extend in [false, true] {
                let r = split_body(&moved(&block, &m), &cutter, extend, &tol, None).unwrap();
                are("innen", &r.inside, &want[..1]);
                are("außen", &r.outside, &want[1..]);
            }
        }
    }
}

/// Höher als das Werkzeug: Nur verlängert geht der Mantel ganz durch.
#[test]
fn an_oval_wall_extends_through_a_taller_body() {
    let tol = Tolerance::default();
    let tall = block(v3(-30.0, -5.0, 5.0), v3(30.0, 25.0, 45.0));
    let tool = oval(false);
    let cutter = Cutter::Face {
        solid: &tool,
        face: side(&tool),
    };
    let short = split_body(&tall, &cutter, false, &tol, None);
    assert_eq!(short.err(), Some(FaceOpError::ToolTooShort));
    let r = split_body(&tall, &cutter, true, &tol, None).unwrap();
    are("innen", &r.inside, &[16175.410]);
    are("außen", &r.outside, &[55824.590]);
}

#[test]
fn oval_walls_cut_faces_and_are_cut() {
    let tol = Tolerance::default();
    let block = block(v3(-30.0, -5.0, 5.0), v3(30.0, 25.0, 20.0));
    for m in places() {
        for cone in [false, true] {
            let tool = moved(&oval(cone), &m);
            let target = moved(&block, &m);
            let up = m.transform_vector3(DVec3::Z);
            let top = target.faces.iter().find(|(_, f)| {
                let Surface::Plane { frame } = &f.surface else {
                    return false;
                };
                frame.origin.dot(up) > m.w_axis.truncate().dot(up) + 19.0
                    && frame.z.cross(up).length() < 1e-9
            });
            let cutter = Cutter::Face {
                solid: &tool,
                face: side(&tool),
            };
            let by = FaceCutter::Surface {
                cutter,
                extend: false,
            };
            let r = split_faces(&target, &[top.unwrap().0], &[by], &tol, None).unwrap();
            are("Oberseite", std::slice::from_ref(&r.solid), &[27000.0]);
            assert_eq!(r.solid.faces.iter().count(), 7);

            let at = m.transform_point3(DVec3::Z * 12.0);
            let by = FaceCutter::Surface {
                cutter: Cutter::Plane(Frame::from_origin_normal(at, up)),
                extend: true,
            };
            let r = split_faces(&tool, &[side(&tool)], &[by], &tol, None).unwrap();
            are("Mantel", std::slice::from_ref(&r.solid), &[volume(&tool)]);
            assert_eq!(r.solid.faces.iter().count(), 4);
        }
    }
}

#[test]
fn ovals_split_at_their_silhouette() {
    let tol = Tolerance::default();
    for m in places() {
        for (cone, half) in [(false, 7539.822), (true, 4398.230)] {
            let s = moved(&oval(cone), &m);
            let run = |view: DVec3, kind| {
                silhouette_split(&s, m.transform_vector3(view), kind, &tol, None)
            };
            // Auch schräg zu den Halbachsen halbiert der Umriss den Körper.
            for view in [DVec3::X, DVec3::Y, v3(1.0, 2.0, 0.0)] {
                let r = run(view, SilhouetteKind::Solid).unwrap();
                are("vorn", &r.outside, &[half]);
                are("hinten", &r.inside, &[half]);
                let r = run(view, SilhouetteKind::Faces).unwrap();
                are("Flächen", &r.outside, &[2.0 * half]);
                assert_eq!(r.outside[0].faces.iter().count(), 6);
            }
            let whole = run(DVec3::Z, SilhouetteKind::Solid);
            let faces = run(DVec3::Z, SilhouetteKind::Faces).unwrap();
            are("Flächen Z", &faces.outside, &[2.0 * half]);
            let count = faces.outside[0].faces.iter().count();
            if cone {
                assert!(whole.is_err());
                assert_eq!(count, 3);
            } else {
                let r = whole.unwrap();
                are("oben", &r.outside, &[half]);
                are("unten", &r.inside, &[half]);
                assert_eq!(count, 4);
            }
        }
    }
}

/// Schräg abgeschnittener ovaler Zylinder, Ansicht längs der Achse: Die Wand reicht rundum von 0 bis
/// mindestens zur tiefsten Stelle des schrägen Deckels; deren halbe Höhe ist der Schnitt. Schräge
/// Ansicht am Kegel: Umriss und Randlinien liegen nicht in einer Ebene.
#[test]
fn oblique_ovals_follow_the_exact_outline() {
    let tol = Tolerance::default();
    // Deckel z = 20 + 0,3 x + 0,4 y; tiefste Stelle 20 − |(0,3 · 16; 0,4 · 10)|.
    let normal = v3(-0.3, -0.4, 1.0);
    let half = Cutter::Plane(Frame::from_origin_normal(DVec3::Z * 20.0, normal));
    let r = split_body(&oval(false), &half, true, &tol, None).unwrap();
    let low = 20.0 - (4.8_f64 * 4.8 + 16.0).sqrt();
    let area = std::f64::consts::PI * 160.0;
    for m in places() {
        let s = moved(&r.inside[0], &m);
        let view = m.transform_vector3(DVec3::Z);
        let r = silhouette_split(&s, view, SilhouetteKind::Solid, &tol, None).unwrap();
        are("unten", &r.inside, &[area * low / 2.0]);
        are("oben", &r.outside, &[area * (20.0 - low / 2.0)]);
    }
    let s = oval(true);
    let view = v3(0.5, 0.3, 0.2);
    let got = silhouette_split(&s, view, SilhouetteKind::Solid, &tol, None);
    assert_eq!(got.err(), Some(FaceOpError::PartingNotPlanar));
    let r = silhouette_split(&s, view, SilhouetteKind::Faces, &tol, None).unwrap();
    are("schräg", &r.outside, &[volume(&s)]);
    // Jede Umrisskante im Mantel: Dort steht die Normale quer zur Ansicht.
    let s = &r.outside[0];
    let walls: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| f.surface.is_elliptic())
        .collect();
    assert_eq!(walls.len(), 2);
    let mut found = 0;
    for (_, e) in s.edges.iter() {
        let Curve::Line { .. } = &e.curve else {
            continue;
        };
        for t in [e.t0, 0.5 * (e.t0 + e.t1), e.t1] {
            let p = e.curve.point(t);
            let (u, v) = walls[0].1.surface.project(p);
            let n = walls[0].1.surface.normal(u, v);
            assert!(n.dot(view.normalize()).abs() < 1e-9);
        }
        found += 1;
    }
    assert_eq!(found, 2);
}
