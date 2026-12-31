//! Nähte zwischen den Abschnitten eines modellierten Gewindes. Der Kernel baut jede Gewindefläche
//! aus zwei Abschnitten je Gang; für die Ansicht ist das eine Fläche ohne Kante.
//!
//! Die Marke allein genügt nicht: Auch die Stücke einer von Hand geteilten Fläche tragen dieselbe,
//! und ihre Trennlinie bleibt sichtbar. Eine Naht liegt deshalb immer am Rand eines Abschnitts.

use super::build::FLANK_ROLES;
use super::rejoin::same_carrier;
use crate::blend::topo::base_role;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, Solid, edge_uses};
use planora_math::{DVec3, Tolerance};
use std::collections::HashSet;

/// So wenig (Kosinus) dürfen die Normalen zweier Flankenstücke an ihrer Naht abweichen.
const SMOOTH: f64 = 0.999;

/// Die Kanten von `solid`, die nur Abschnitte derselben Gewindefläche trennen. Leer bei Körpern ohne
/// modelliertes Gewinde.
///
/// Beide Flächen haben dieselbe Marke und denselben Träger: Flanken treffen sich am gemeinsamen
/// Umriss quer zur Achse, Spitze und Grund liegen auf demselben Zylinder, und die Kante läuft auf der
/// Höhe eines Abschnittsendes. Dazu gehört der Übergang der Spitze in den glatten Rest der Wand.
pub fn thread_seams(solid: &Solid) -> HashSet<Id<Edge>> {
    let mut seams = HashSet::new();
    let sections: Vec<DVec3> = solid
        .faces
        .iter()
        .filter(|(_, f)| is_flank(f))
        .flat_map(|(_, f)| {
            [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(u, v)| f.surface.point(u, v))
        })
        .collect();
    if sections.is_empty() {
        return seams;
    }
    let tol = Tolerance::default();
    for ((id, edge), used) in solid.edges.iter().zip(edge_uses(solid)) {
        let [a, b] = used[..] else { continue };
        if a.0 == b.0 {
            continue;
        }
        let (a, b) = (&solid.faces[a.0], &solid.faces[b.0]);
        if a.tag != b.tag || a.same_sense != b.same_sense {
            continue;
        }
        let seam = if is_flank(a) && is_flank(b) {
            follows(a, b, &tol) || follows(b, a, &tol)
        } else {
            same_wall(a, b, &tol) && at_section(solid, edge, &a.surface, &sections, &tol)
        };
        if seam {
            seams.insert(id);
        }
    }
    seams
}

/// Eine Gewindeflanke, auch am kopierten Körper oder von einem Werkzeug, das stehen blieb: Dann hat
/// die Rolle einen Zusatz dahinter ([`base_role`]) oder ein „tool#…/“ davor.
pub fn is_thread_flank(surface: &Surface, tag: Option<&FaceTag>) -> bool {
    let of_flank = |role: &str| {
        let role = base_role(role);
        let own = role.rsplit_once('/').map_or(role, |(_, own)| own);
        FLANK_ROLES.contains(&own)
    };
    matches!(surface, Surface::Nurbs(_)) && tag.is_some_and(|t| of_flank(&t.role))
}

pub(super) fn is_flank(f: &Face) -> bool {
    is_thread_flank(&f.surface, f.tag.as_ref())
}

/// Hat der Körper Gänge?
pub(super) fn has_flanks(solid: &Solid) -> bool {
    solid.faces.iter().any(|(_, f)| is_flank(f))
}

/// Beginnt das Flankenstück `b` glatt an dem Umriss, an dem `a` endet? Zwei Stücke desselben
/// Abschnitts (eine geteilte Flanke) tun das nicht.
fn follows(a: &Face, b: &Face, tol: &Tolerance) -> bool {
    let near = |u: f64| {
        let (p, q) = (a.surface.point(u, 1.0), b.surface.point(u, 0.0));
        p.distance(q) <= tol.linear
    };
    [0.0, 0.5, 1.0].into_iter().all(near)
        && a.surface.normal(0.5, 1.0).dot(b.surface.normal(0.5, 0.0)) >= SMOOTH
}

/// Derselbe Zylinder; nach einem Skalieren quer zur Achse ist er elliptisch.
fn same_wall(a: &Face, b: &Face, tol: &Tolerance) -> bool {
    match (&a.surface, &b.surface) {
        (Surface::Cylinder { .. }, Surface::Cylinder { .. }) => same_carrier(a, b, tol),
        (
            Surface::EllipticCylinder {
                frame: p,
                major: r,
                minor: m,
            },
            Surface::EllipticCylinder {
                frame: q,
                major: s,
                minor: n,
            },
        ) => {
            (r - s).abs() <= tol.linear
                && (m - n).abs() <= tol.linear
                && p.origin.distance(q.origin) <= tol.linear
                && p.x.distance(q.x) <= tol.angular
                && p.z.distance(q.z) <= tol.angular
        }
        _ => false,
    }
}

/// Läuft `edge` quer zur Achse des Zylinders `wall`, und beginnt oder endet auf dieser Höhe ein
/// Abschnitt eines Gewindes an ihm?
fn at_section(
    solid: &Solid,
    edge: &Edge,
    wall: &Surface,
    sections: &[DVec3],
    tol: &Tolerance,
) -> bool {
    let frame = wall.frame();
    let height = |p: DVec3| frame.to_local(p).z;
    let middle = edge.curve.point(0.5 * (edge.t0 + edge.t1));
    let z = height(middle);
    let level = |p: DVec3| (height(p) - z).abs() <= tol.linear;
    level(solid.vertices[edge.start].point)
        && level(solid.vertices[edge.end].point)
        && sections.iter().any(|p| {
            let (u, v) = wall.project(*p);
            level(*p) && wall.point(u, v).distance(*p) <= tol.linear
        })
}
