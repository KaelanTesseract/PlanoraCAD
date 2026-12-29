//! Zweiter Versuch, wenn eine Mantelnaht genau auf der Linie liegt, an der sich zwei runde Wände von
//! innen berühren (T-C11).
//!
//! Dort fallen Naht und Berührlinie zusammen, und das Vernähen hält beide für dieselbe Kante. Die Lage
//! der Naht gehört nicht zur Form: Um die Achse gedreht bleibt der Körper Punkt für Punkt derselbe.

use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, EdgeUse, Face, Solid, edge_uses};
use crate::transform::transform_curve;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use std::collections::HashSet;

/// Um diesen Winkel wandert die Naht; kein üblicher Teil des Kreises.
const TURN: f64 = 1.137;

/// `solid` mit gedrehten Nähten, wo sie auf einer Zylinderwand von `other` liegen und die Wände sich dort
/// nur berühren. `None`: Es gibt keine solche Naht, oder sie lässt sich nicht drehen.
pub(super) fn turned(solid: &Solid, other: &Solid, tol: &Tolerance) -> Option<Solid> {
    let uses = edge_uses(solid);
    let mut out = solid.clone();
    let mut done: HashSet<Id<Face>> = HashSet::new();
    for (id, f) in solid.faces.iter() {
        if done.contains(&id) || !matches!(f.surface, Surface::Cylinder { .. }) {
            continue;
        }
        let Some(seam) = seam_of(f, &uses) else {
            continue;
        };
        if !touches(f, &solid.edges[seam], other, tol) {
            continue;
        }
        let chain = coaxial_chain(solid, id, &uses, tol)?;
        turn(&mut out, &chain)?;
        done.extend(chain);
    }
    (!done.is_empty()).then_some(out)
}

/// Die eine Kante, die der Mantel zweimal benutzt.
fn seam_of(f: &Face, uses: &[Vec<EdgeUse>]) -> Option<Id<Edge>> {
    let twice = |e: Id<Edge>| {
        let on_face = f.outer.half_edges.iter().filter(|h| h.edge == e).count();
        on_face == 2 && uses[e.index()].len() == 2
    };
    let mut edges = f.outer.half_edges.iter().map(|h| h.edge);
    edges.find(|e| twice(*e))
}

/// Berührt eine Zylinderwand von `other` den Mantel `f` genau entlang der Naht?
fn touches(f: &Face, seam: &Edge, other: &Solid, tol: &Tolerance) -> bool {
    let (Surface::Cylinder { frame, .. }, Curve::Line { dir, .. }) = (&f.surface, &seam.curve)
    else {
        return false;
    };
    let p = seam.curve.point(0.5 * (seam.t0 + seam.t1));
    let out = across(frame, p);
    other.faces.iter().any(|(_, g)| match &g.surface {
        Surface::Cylinder { frame: axis, .. } => {
            axis.z.cross(*dir).length() <= tol.angular
                && g.surface.implicit(p).abs() <= 4.0 * tol.linear
                && across(axis, p).cross(out).length() <= 1e-4
                && (frame.origin - axis.origin).cross(axis.z).length() > tol.linear
        }
        _ => false,
    })
}

/// Richtung von der Achse zu `p`.
fn across(axis: &Frame, p: DVec3) -> DVec3 {
    let d = p - axis.origin;
    (d - axis.z * d.dot(axis.z)).normalize_or_zero()
}

/// Der Mantel und alle Drehflächen derselben Achse, die über volle Kreise an ihm hängen. Den Schluss
/// bilden Ebenen, deren Rand der ganze Kreis ist. `None`: Etwas anderes hängt an einem der Kreise.
fn coaxial_chain(
    solid: &Solid,
    first: Id<Face>,
    uses: &[Vec<EdgeUse>],
    tol: &Tolerance,
) -> Option<Vec<Id<Face>>> {
    let axis = *solid.faces[first].surface.frame();
    let same_axis = |f: &Frame| {
        f.z.cross(axis.z).length() <= tol.angular
            && (f.origin - axis.origin).cross(axis.z).length() <= tol.linear
    };
    let mut chain = vec![first];
    let mut next = 0;
    while next < chain.len() {
        let f = &solid.faces[chain[next]];
        next += 1;
        let seam = seam_of(f, uses)?;
        for h in f.outer.half_edges.iter().filter(|h| h.edge != seam) {
            let e = &solid.edges[h.edge];
            let ring = matches!(&e.curve, Curve::Circle { frame, .. } if same_axis(frame));
            if !ring || e.start != e.end {
                return None;
            }
            for (g, ..) in &uses[h.edge.index()] {
                if chain.contains(g) {
                    continue;
                }
                let face = &solid.faces[*g];
                let alone = std::iter::once(&face.outer)
                    .chain(&face.inner)
                    .any(|l| l.half_edges.len() == 1 && l.half_edges[0].edge == h.edge);
                match &face.surface {
                    Surface::Plane { .. } if alone => {}
                    Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. }
                        if same_axis(frame) && face.inner.is_empty() =>
                    {
                        chain.push(*g);
                    }
                    _ => return None,
                }
            }
        }
        if !f.inner.is_empty() {
            return None;
        }
    }
    Some(chain)
}

/// Dreht Träger, Kreise, Nähte und deren Ecken der Kette gemeinsam um ihre Achse.
fn turn(out: &mut Solid, chain: &[Id<Face>]) -> Option<()> {
    let axis = *out.faces[chain[0]].surface.frame();
    let m = DMat4::from_translation(axis.origin)
        * DMat4::from_axis_angle(axis.z, TURN)
        * DMat4::from_translation(-axis.origin);
    let half_edges = |f: &Face| f.outer.half_edges.clone();
    let edges: HashSet<Id<Edge>> = chain
        .iter()
        .flat_map(|f| half_edges(&out.faces[*f]))
        .map(|h| h.edge)
        .collect();
    let mut corners = HashSet::new();
    for e in edges {
        let edge = &mut out.edges[e];
        (edge.curve, edge.t0, edge.t1) =
            transform_curve(&edge.curve, edge.t0, edge.t1, &m, 1.0).ok()?;
        corners.extend([edge.start, edge.end]);
    }
    for v in corners {
        let p = &mut out.vertices[v].point;
        *p = m.transform_point3(*p);
    }
    for f in chain {
        match &mut out.faces[*f].surface {
            Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => {
                *frame = frame.transformed(&m);
            }
            _ => return None,
        }
    }
    Some(())
}
