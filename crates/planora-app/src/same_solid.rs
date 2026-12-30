//! Ist ein Körper genau derselbe wie vorher? Dann gelten Netz, Masse und Auswahlhilfen weiter
//! (M-B10): Jede Modelländerung baute sonst die Netze aller Körper neu, bei einer Platte mit 490
//! Freiformflächen rund eine Sekunde, auch wenn nur eine Achse dazukam.
//!
//! Verglichen wird exakt, Feld für Feld. Freiformkurven und -flächen sind geteilt; gleich heißt dort:
//! dasselbe `Arc`. Im Zweifel ist die Antwort „nein“, dann wird neu gerechnet.
//!
//! Ein neu gerechneter Körper hat trotz gleicher Nummern eigene Kennungen ([`planora_kernel::Id`]).
//! Darum übernimmt die Ansicht den Körper des Dokuments und vom alten nur das Netz, mit dessen
//! Kennungen ([`adopt_ids`]).

use planora_kernel::{Curve, Edge, Face, Solid, Surface};
use planora_mesh::Mesh;
use std::sync::Arc;

/// Gibt dem Netz eines gleich gebauten Körpers die Kennungen von `solid`.
pub(crate) fn adopt_ids(mesh: &mut Mesh, solid: &Solid) {
    let Mesh {
        face_ranges,
        edge_lines,
        seam_lines,
        inexact_faces,
        positions: _,
        normals: _,
        uvs: _,
        indices: _,
    } = mesh;
    let ranges = face_ranges.iter_mut().map(|r| &mut r.face);
    for face in ranges.chain(inexact_faces) {
        *face = solid.faces.counterpart(*face);
    }
    for line in edge_lines.iter_mut().chain(seam_lines) {
        line.edge = solid.edges.counterpart(line.edge);
        for face in &mut line.faces {
            *face = solid.faces.counterpart(*face);
        }
    }
}

pub(crate) fn same_solid(a: &Solid, b: &Solid) -> bool {
    let Solid {
        vertices,
        edges,
        faces,
        shells,
    } = a;
    vertices.len() == b.vertices.len()
        && edges.len() == b.edges.len()
        && faces.len() == b.faces.len()
        && shells.len() == b.shells.len()
        && shells
            .iter()
            .zip(&b.shells)
            .all(|(x, y)| x.faces == y.faces)
        && vertices
            .iter()
            .zip(b.vertices.iter())
            .all(|((i, x), (j, y))| i == j && x.point == y.point)
        && edges
            .iter()
            .zip(b.edges.iter())
            .all(|((i, x), (j, y))| i == j && same_edge(x, y))
        && faces
            .iter()
            .zip(b.faces.iter())
            .all(|((i, x), (j, y))| i == j && same_face(x, y))
}

fn same_edge(a: &Edge, b: &Edge) -> bool {
    let Edge {
        curve,
        t0,
        t1,
        start,
        end,
    } = a;
    *t0 == b.t0 && *t1 == b.t1 && *start == b.start && *end == b.end && same_curve(curve, &b.curve)
}

fn same_face(a: &Face, b: &Face) -> bool {
    let Face {
        surface,
        same_sense,
        outer,
        inner,
        patch,
        tag,
    } = a;
    *same_sense == b.same_sense
        && *outer == b.outer
        && *inner == b.inner
        && *patch == b.patch
        && *tag == b.tag
        && same_surface(surface, &b.surface)
}

fn same_curve(a: &Curve, b: &Curve) -> bool {
    match (a, b) {
        (Curve::Nurbs(x), Curve::Nurbs(y)) => Arc::ptr_eq(x, y),
        (Curve::Nurbs(_), _) | (_, Curve::Nurbs(_)) => false,
        (Curve::Line { origin: o, dir: d }, Curve::Line { origin, dir }) => o == origin && d == dir,
        (
            Curve::Circle {
                frame: f,
                radius: r,
            },
            Curve::Circle { frame, radius },
        ) => f == frame && r == radius,
        (
            Curve::Ellipse {
                frame: f,
                major: m,
                minor: n,
            },
            Curve::Ellipse {
                frame,
                major,
                minor,
            },
        ) => f == frame && m == major && n == minor,
        _ => false,
    }
}

fn same_surface(a: &Surface, b: &Surface) -> bool {
    /// Lage und Maße der Grundformen; `None` bei Freiformflächen.
    fn data(s: &Surface) -> Option<(&planora_math::Frame, [f64; 3])> {
        Some(match s {
            Surface::Plane { frame } => (frame, [0.0; 3]),
            Surface::Cylinder { frame, radius } | Surface::Sphere { frame, radius } => {
                (frame, [*radius, 0.0, 0.0])
            }
            Surface::Cone {
                frame,
                radius,
                slope,
            } => (frame, [*radius, *slope, 0.0]),
            Surface::Torus {
                frame,
                major,
                minor,
            }
            | Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => (frame, [*major, *minor, 0.0]),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => (frame, [*radius, *slope, *ratio]),
            Surface::Nurbs(_) => return None,
        })
    }
    if let (Surface::Nurbs(x), Surface::Nurbs(y)) = (a, b) {
        return Arc::ptr_eq(x, y);
    }
    std::mem::discriminant(a) == std::mem::discriminant(b)
        && matches!((data(a), data(b)), (Some(x), Some(y)) if x == y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::{AnalyticKernel, Kernel};
    use planora_math::DVec3;

    #[test]
    fn only_an_unchanged_solid_is_the_same() {
        let k = AnalyticKernel::default();
        let a = k.make_cylinder(3.0, 10.0).unwrap();
        assert!(same_solid(&a, &a.clone()));
        assert!(a.same_ids(&a.clone()));
        // Dieselbe Rechnung noch einmal: gleiche Geometrie, andere Kennungen.
        let again = k.make_cylinder(3.0, 10.0).unwrap();
        assert!(same_solid(&a, &again) && !a.same_ids(&again));
        assert!(!same_solid(&a, &k.make_cylinder(3.0, 10.000001).unwrap()));
        assert!(!same_solid(&a, &k.make_box(DVec3::ONE).unwrap()));
        let first = a.faces.iter().next().unwrap().0;
        let mut b = a.clone();
        b.faces[first].tag = Some(planora_kernel::FaceTag {
            origin: 77,
            role: "x".into(),
        });
        assert!(!same_solid(&a, &b), "Marke");
        let mut b = a.clone();
        b.faces[first].same_sense = !b.faces[first].same_sense;
        assert!(!same_solid(&a, &b), "Seite");
        let mut b = a.clone();
        let edge = b.edges.iter().next().unwrap().0;
        b.edges[edge].t1 += 1e-9;
        assert!(!same_solid(&a, &b), "Kante");
    }
}
