//! Körper und Vergleich für die Tests der Flächenbefehle. Maße und Sollwerte: Entwurf TP 13 §9,
//! gemessen in Fusion.
#![allow(dead_code)]

use super::shell_common::*;
use planora_kernel::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use planora_kernel::*;
use planora_math::{DVec2, DVec3, Tolerance};

pub fn offset(s: &Solid, faces: &[Id<Face>], d: f64) -> Result<Vec<Solid>, FaceOpError> {
    let edit = FaceEdit {
        faces: faces.to_vec(),
        change: FaceChange::Offset(d),
    };
    edit_faces(s, &edit, &Tolerance::default(), None)
}

/// Genau ein Ergebniskörper mit diesem Volumen (1e-6 relativ) und dieser Flächenzahl.
pub fn expect(
    name: &str,
    got: Result<Vec<Solid>, FaceOpError>,
    volume_mm3: f64,
    faces: usize,
) -> Solid {
    let got = got.unwrap_or_else(|e| panic!("{name}: {e} ({e:?})"));
    let list: Vec<(f64, usize)> = got.iter().map(|b| (volume(b), k().counts(b).0)).collect();
    assert_eq!(list.len(), 1, "{name}: Körper {list:?}");
    let (v, f) = list[0];
    assert!(
        (v - volume_mm3).abs() <= 1e-6 * volume_mm3 && f == faces,
        "{name}: V {v}, F {f}; erwartet V {volume_mm3}, F {faces}"
    );
    got.into_iter().next().unwrap()
}

pub fn expect_vanished(name: &str, got: Result<Vec<Solid>, FaceOpError>) {
    match got {
        Err(FaceOpError::Vanished) => {}
        Err(e) => panic!("{name}: {e} ({e:?})"),
        Ok(b) => panic!("{name}: Körper mit V {}", b.iter().map(volume).sum::<f64>()),
    }
}

pub fn circle_at(x: f64, y: f64, r: f64, z: f64, h: f64) -> Solid {
    extrude_at(ProfileLoop::circle(DVec2::new(x, y), r), z, h)
}

/// Quader mit Tasche 10×10×5 oben mittig.
pub fn pocket() -> Solid {
    minus(
        &quader(),
        &extrude_at(rect(15.0, 10.0, 25.0, 20.0), 15.0, 10.0),
    )
}

/// L-Körper: Stufe bei z = 10 für x > 20.
pub fn step() -> Solid {
    minus(
        &quader(),
        &extrude_at(rect(20.0, -5.0, 50.0, 40.0), 10.0, 20.0),
    )
}

/// Quader mit rundem Zapfen r4 h10 oben mittig.
pub fn round_boss() -> Solid {
    union(&quader(), &circle_at(20.0, 15.0, 4.0, 20.0, 10.0))
}

/// Quader mit Zapfen 10 × `depth` × 10 oben mittig.
pub fn square_boss(depth: f64) -> Solid {
    let (y0, y1) = (15.0 - depth / 2.0, 15.0 + depth / 2.0);
    union(&quader(), &extrude_at(rect(15.0, y0, 25.0, y1), 20.0, 10.0))
}

/// Senkung r8 t5 über einer Bohrung r4, mittig.
pub fn counterbore() -> Solid {
    minus(&bored(20.0), &circle_at(20.0, 15.0, 8.0, 15.0, 10.0))
}

/// Kegelstumpf r10 → r5, h10.
pub fn frustum() -> Solid {
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(10.0, 0.0),
            },
            Segment::Line {
                to: DVec2::new(5.0, 10.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    };
    revolve(&chain, &planora_math::Frame::WORLD, &Tolerance::default()).unwrap()
}

/// Pyramide 20×20 mit 45°-Seiten; bei `h` = 10 mit Spitze, sonst Stumpf.
pub fn pyramid(h: f64) -> Solid {
    let mut s = extrude_at(rect(0.0, 0.0, 20.0, 20.0), 0.0, h);
    for (p, n) in [
        (v3(0.0, 0.0, 0.0), v3(-1.0, 0.0, 1.0)),
        (v3(20.0, 0.0, 0.0), v3(1.0, 0.0, 1.0)),
        (v3(0.0, 0.0, 0.0), v3(0.0, -1.0, 1.0)),
        (v3(0.0, 20.0, 0.0), v3(0.0, 1.0, 1.0)),
    ] {
        let frame = planora_math::Frame::from_origin_normal(p, n.normalize());
        let cut = Profile {
            outer: rect(-90.0, -90.0, 90.0, 90.0),
            holes: vec![],
        };
        s = minus(&s, &k().extrude(&cut, &frame, 90.0).unwrap());
    }
    s
}

/// Alle Flächen, deren Außennormale an der Probe `test(Punkt, Normale)` erfüllt.
pub fn faces_where(s: &Solid, test: impl Fn(DVec3, DVec3) -> bool) -> Vec<Id<Face>> {
    let tol = Tolerance::default();
    s.faces
        .iter()
        .filter(|(id, f)| {
            let p = planora_kernel::boolean::face_probe_point(s, *id, &tol).unwrap();
            let (u, v) = f.surface.project(p);
            test(
                p,
                f.surface.normal(u, v) * if f.same_sense { 1.0 } else { -1.0 },
            )
        })
        .map(|(id, _)| id)
        .collect()
}

pub fn cylinder_r(s: &Solid, r: f64) -> Vec<Id<Face>> {
    s.faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Cylinder { radius, .. } if (radius - r).abs() < 1e-9))
        .map(|(id, _)| id)
        .collect()
}

/// Ebene mit Außennormale `n` in Höhe `h` längs `n`.
pub fn plane_at(s: &Solid, n: DVec3, h: f64) -> Id<Face> {
    let f = faces_where(s, |p, m| m.dot(n) > 0.999 && (p.dot(n) - h).abs() < 1e-6);
    assert_eq!(f.len(), 1, "Ebene {n} bei {h}: {f:?}");
    f[0]
}

/// Kanten, deren Mitte `pick` erfüllt, runden oder (`chamfer`) fasen.
pub fn blend(s: &Solid, size: f64, chamfer: bool, pick: impl Fn(DVec3) -> bool) -> Solid {
    let edges: Vec<BlendEdge> = s
        .edges
        .iter()
        .filter(|(_, e)| pick(e.curve.point(0.5 * (e.t0 + e.t1))))
        .map(|(edge, _)| BlendEdge {
            edge,
            first_face: None,
        })
        .collect();
    assert!(!edges.is_empty());
    let kind = if chamfer {
        BlendKind::ChamferEqual { distance: size }
    } else {
        BlendKind::Fillet { radius: size }
    };
    k().blend(
        s,
        &BlendRequest {
            edges,
            kind,
            tangent_chain: false,
        },
    )
    .unwrap()
    .solid
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}
