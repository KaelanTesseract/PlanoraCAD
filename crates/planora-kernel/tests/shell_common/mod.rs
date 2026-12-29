//! Körper und Vergleich für die Tests der Schale. Maße und Sollwerte: Entwurf TP 13 §9.
#![allow(dead_code)]

use planora_kernel::face_ops::{Corner, FaceOpError, ShellRequest, ShellWall};
use planora_kernel::*;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};

pub fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

pub fn v3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

pub fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

pub fn extrude_at(outer: ProfileLoop, z: f64, h: f64) -> Solid {
    let frame = Frame {
        origin: v3(0.0, 0.0, z),
        ..Frame::WORLD
    };
    k().extrude(
        &Profile {
            outer,
            holes: vec![],
        },
        &frame,
        h,
    )
    .unwrap()
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> ProfileLoop {
    ProfileLoop::rectangle(DVec2::new(x0, y0), DVec2::new(x1, y1))
}

/// Quader 40×30×20 mit Ecke im Ursprung.
pub fn quader() -> Solid {
    extrude_at(rect(0.0, 0.0, 40.0, 30.0), 0.0, 20.0)
}

pub fn union(a: &Solid, b: &Solid) -> Solid {
    let s = k().boolean(a, b, BoolOp::Union).unwrap();
    merge_same_faces(&s, &Tolerance::default()).unwrap_or(s)
}

pub fn minus(a: &Solid, b: &Solid) -> Solid {
    k().boolean(a, b, BoolOp::Difference).unwrap()
}

/// Quader mit senkrechten Kanten: Radius `r` oder (mit `chamfer`) Fase `r`.
pub fn quader_r(r: f64, chamfer: bool) -> Solid {
    let (w, h) = (40.0, 30.0);
    let p = DVec2::new;
    let line = |x, y| Segment::Line { to: p(x, y) };
    let corner = |cx, cy, x, y| {
        if chamfer {
            line(x, y)
        } else {
            Segment::Arc {
                center: p(cx, cy),
                sweep: PI / 2.0,
            }
        }
    };
    extrude_at(
        ProfileLoop {
            start: p(r, 0.0),
            segments: vec![
                line(w - r, 0.0),
                corner(w - r, r, w, r),
                line(w, h - r),
                corner(w - r, h - r, w - r, h),
                line(r, h),
                corner(r, h - r, 0.0, h - r),
                line(0.0, r),
                corner(r, r, r, 0.0),
            ],
        },
        0.0,
        20.0,
    )
}

/// Quader mit durchgehender Bohrung r4 bei `(x, 15)`.
pub fn bored(x: f64) -> Solid {
    minus(
        &quader(),
        &extrude_at(ProfileLoop::circle(DVec2::new(x, 15.0), 4.0), -5.0, 30.0),
    )
}

/// L-Form: vom Quader fehlt die Ecke 20×15.
pub fn l_form() -> Solid {
    minus(
        &quader(),
        &extrude_at(rect(20.0, 15.0, 50.0, 40.0), -5.0, 30.0),
    )
}

/// Alle Kanten (`all`) oder nur die der Oberseite mit Radius `r` verrundet.
pub fn rounded(s: &Solid, r: f64, all: bool) -> Solid {
    let edges = s
        .edges
        .iter()
        .filter(|(_, e)| {
            let mid = e.curve.point(0.5 * (e.t0 + e.t1));
            all || (mid.z - 20.0).abs() < 1e-9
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
            tangent_chain: true,
        },
    )
    .unwrap()
    .solid
}

pub fn face_at(s: &Solid, p: DVec3, n: DVec3) -> Id<Face> {
    let tol = Tolerance::default();
    s.faces
        .iter()
        .find(|(id, f)| {
            let (u, v) = f.surface.project(p);
            let m = f.surface.normal(u, v) * if f.same_sense { 1.0 } else { -1.0 };
            f.surface.implicit(p).abs() < 1e-6
                && m.dot(n) > 0.999
                && planora_kernel::boolean::point_in_face(
                    &planora_kernel::boolean::face_geom(s, *id),
                    p,
                    &tol,
                ) != planora_kernel::boolean::Containment::Outside
        })
        .map(|(id, _)| id)
        .expect("Fläche nicht gefunden")
}

pub fn top(s: &Solid) -> Id<Face> {
    face_at(s, v3(10.0, 10.0, 20.0), DVec3::Z)
}

pub fn bottom(s: &Solid) -> Id<Face> {
    face_at(s, v3(30.0, 5.0, 0.0), -DVec3::Z)
}

pub fn request(removed: &[Id<Face>], wall: ShellWall) -> ShellRequest {
    ShellRequest {
        removed: removed.to_vec(),
        tangent_chain: true,
        corner: Corner::Sharp,
        wall,
    }
}

pub fn inside(removed: &[Id<Face>], t: f64) -> ShellRequest {
    request(removed, ShellWall::Inside(t))
}

pub fn round(mut r: ShellRequest) -> ShellRequest {
    r.corner = Corner::Round;
    r
}

pub fn shell(s: &Solid, r: &ShellRequest) -> Result<Vec<Solid>, FaceOpError> {
    k().shell(s, r, None)
}

/// Volumen (auf 1e-6 relativ) und Flächenzahl jedes Ergebniskörpers.
pub fn check(s: &Solid, r: &ShellRequest, want: &[(f64, usize)]) {
    let got = shell(s, r).unwrap_or_else(|e| panic!("Schale scheitert: {e} ({e:?})"));
    let list: Vec<(f64, usize)> = got.iter().map(|b| (volume(b), k().counts(b).0)).collect();
    assert_eq!(
        list.len(),
        want.len(),
        "Körper: {list:?}, erwartet {want:?}"
    );
    for (g, w) in list.iter().zip(want) {
        assert!(
            (g.0 - w.0).abs() <= 1e-6 * w.0 && g.1 == w.1,
            "{list:?}, erwartet {want:?}"
        );
    }
    for b in &got {
        validate(b).unwrap();
    }
}

/// Dieselben Flächen im Körper `s`, der aus ihrem Körper durch Bewegen entstanden ist: Die Nummern
/// bleiben dabei gleich, die Kennungen gehören aber nur zu ihrem eigenen Körper.
pub fn same_faces(s: &Solid, faces: &[Id<Face>]) -> Vec<Id<Face>> {
    faces.iter().map(|&f| s.faces.counterpart(f)).collect()
}

pub fn moved(s: &Solid, m: &DMat4) -> Solid {
    k().transform(s, m).unwrap()
}
