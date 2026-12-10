//! Flächen und Kanten der laufenden Messung nach einer Neuberechnung wiederfinden (TP 10,
//! Paket 1, Task 8). Die Auswahl hält den Körperstand ihres Messzeitpunkts; hier wird die Fläche
//! (Kante) des alten Körpers im neuen gesucht: erst über dieselbe Id mit gleichem Ort, dann über
//! die Flächenmarke ([`FaceTag`]), zuletzt über Art und Lage. Nicht eindeutig heißt nicht
//! gefunden: nie eine falsche Zuordnung. Nichts davon wird gespeichert.

use planora_kernel::{Edge, Face, Id, Solid};
use planora_math::DVec3;

/// Spielraum für „gleicher Ort“: relativ zur Diagonale des neuen Körpers (eigene Festlegung).
pub const REFIND_TOL_REL: f64 = 1e-2;

/// Spielraum für „derselbe Ort“ bei gleicher Id: dieselbe Rechnung ergibt dieselben Zahlen, hier
/// zählt nur Rundungsrauschen (relativ zur Diagonale des neuen Körpers).
const SAME_TOL_REL: f64 = 1e-9;

/// Stützstellen je Kante für den Schwerpunkt einer Fläche.
const BOUNDARY_SAMPLES: usize = 16;

/// Fläche `face` des alten Körpers im neuen: gleiche Id mit gleicher Flächenart und gleichem
/// Schwerpunkt → dieselbe; sonst genau eine Fläche mit gleichem `FaceTag` (und die Marke war
/// auch im alten Körper einmalig); sonst genau eine Fläche gleicher Art mit Schwerpunkt
/// innerhalb `REFIND_TOL_REL · Diagonale`; sonst `None`.
pub fn refind_face(old: &Solid, face: Id<Face>, new: &Solid) -> Option<Id<Face>> {
    let of = old.faces.get(face)?;
    let kind = of.surface.kind();
    let diag = diagonal(new);
    let at_old = face_centroid(old, face);
    // 1. Dieselbe Id, dieselbe Art, derselbe Ort.
    if let (Some(nf), Some(a)) = (new.faces.get(face), at_old)
        && nf.surface.kind() == kind
        && face_centroid(new, face).is_some_and(|b| a.distance(b) <= SAME_TOL_REL * diag)
    {
        return Some(face);
    }
    // 2. Dieselbe Marke, wenn sie hier und dort genau eine Fläche trägt.
    if let Some(tag) = &of.tag
        && let [only] = new.faces_with_tag(tag)[..]
        && old.faces_with_tag(tag).len() == 1
    {
        return Some(only);
    }
    // 3. Gleiche Art, gleicher Ort (innerhalb des Spielraums), genau eine.
    let at = at_old?;
    unique(new.faces.iter().filter_map(|(id, f)| {
        (f.surface.kind() == kind
            && face_centroid(new, id).is_some_and(|c| at.distance(c) <= REFIND_TOL_REL * diag))
        .then_some(id)
    }))
}

/// Wie [`refind_face`] für Kanten, ohne Marken-Stufe: Kurvenart, Mittelpunkt (`t = (t0 + t1) / 2`)
/// und Endpunkte (in beliebiger Richtung).
pub fn refind_edge(old: &Solid, edge: Id<Edge>, new: &Solid) -> Option<Id<Edge>> {
    let oe = old.edges.get(edge)?;
    let kind = oe.curve.kind();
    let key = edge_key(old, edge)?;
    let diag = diagonal(new);
    let near = |nid: Id<Edge>, tol: f64| {
        let ne = &new.edges[nid];
        ne.curve.kind() == kind
            && edge_key(new, nid).is_some_and(|k| {
                k.mid.distance(key.mid) <= tol
                    && ((k.ends[0].distance(key.ends[0]) <= tol
                        && k.ends[1].distance(key.ends[1]) <= tol)
                        || (k.ends[0].distance(key.ends[1]) <= tol
                            && k.ends[1].distance(key.ends[0]) <= tol))
            })
    };
    if new.edges.get(edge).is_some() && near(edge, SAME_TOL_REL * diag) {
        return Some(edge);
    }
    unique(
        new.edges
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| near(id, REFIND_TOL_REL * diag)),
    )
}

/// Schwerpunkt einer Fläche: Mittelwert der Randpunkte, je Kante [`BOUNDARY_SAMPLES`]
/// gleichmäßig verteilte Parameterwerte (Mitten der Teilstücke), ohne Netz. `None` ohne Rand.
pub fn face_centroid(solid: &Solid, face: Id<Face>) -> Option<DVec3> {
    let f = solid.faces.get(face)?;
    let mut sum = DVec3::ZERO;
    let mut n = 0usize;
    for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
        for he in &lp.half_edges {
            let e = solid.edges.get(he.edge)?;
            for i in 0..BOUNDARY_SAMPLES {
                let s = (i as f64 + 0.5) / BOUNDARY_SAMPLES as f64;
                sum += e.curve.point(e.t0 + (e.t1 - e.t0) * s);
                n += 1;
            }
        }
    }
    (n > 0).then(|| sum / n as f64)
}

struct EdgeKey {
    mid: DVec3,
    ends: [DVec3; 2],
}

fn edge_key(solid: &Solid, edge: Id<Edge>) -> Option<EdgeKey> {
    let e = solid.edges.get(edge)?;
    Some(EdgeKey {
        mid: e.curve.point(0.5 * (e.t0 + e.t1)),
        ends: [
            solid.vertices.get(e.start)?.point,
            solid.vertices.get(e.end)?.point,
        ],
    })
}

/// Diagonale des Hüllquaders aus Eckpunkten und Kantenpunkten; nie 0 (Rückfall 1).
fn diagonal(solid: &Solid) -> f64 {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut add = |p: DVec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for (_, v) in solid.vertices.iter() {
        add(v.point);
    }
    for (_, e) in solid.edges.iter() {
        for i in 0..BOUNDARY_SAMPLES {
            let s = (i as f64 + 0.5) / BOUNDARY_SAMPLES as f64;
            add(e.curve.point(e.t0 + (e.t1 - e.t0) * s));
        }
    }
    let d = (hi - lo).length();
    if d.is_finite() && d > 0.0 { d } else { 1.0 }
}

/// Das einzige Element, sonst `None` (keines oder mehrere).
fn unique<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::{AnalyticKernel, Arena, Kernel};

    fn cube() -> Solid {
        AnalyticKernel::default()
            .make_box(DVec3::splat(10.0))
            .unwrap()
    }

    /// Dieselbe Geometrie mit umgekehrter Reihenfolge der Flächen (Ids verschoben).
    fn shuffled(s: &Solid, strip_tags: bool) -> Solid {
        let mut out = s.clone();
        let mut faces: Arena<Face> = Arena::new();
        let n = s.faces.len();
        let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
        for id in ids.iter().rev() {
            let mut f = s.faces[*id].clone();
            if strip_tags {
                f.tag = None;
            }
            faces.push(f);
        }
        out.faces = faces;
        for sh in &mut out.shells {
            for f in &mut sh.faces {
                *f = Id::from_index(n - 1 - f.index());
            }
        }
        out
    }

    fn top(s: &Solid) -> Id<Face> {
        s.faces
            .iter()
            .max_by(|a, b| {
                let z = |i| face_centroid(s, i).unwrap().z;
                z(a.0).total_cmp(&z(b.0))
            })
            .map(|(id, _)| id)
            .unwrap()
    }

    #[test]
    fn same_solid_gives_the_same_face_and_edge() {
        let s = cube();
        for (id, _) in s.faces.iter() {
            assert_eq!(refind_face(&s, id, &s), Some(id));
        }
        for (id, _) in s.edges.iter() {
            assert_eq!(refind_edge(&s, id, &s), Some(id));
        }
    }

    #[test]
    fn tagged_face_is_refound_by_tag_after_shuffle() {
        let s = cube();
        let n = shuffled(&s, false);
        let f = top(&s);
        let g = refind_face(&s, f, &n).unwrap();
        assert_ne!(g, f, "Id verschoben");
        assert_eq!(top(&n), g);
    }

    #[test]
    fn untagged_face_is_refound_by_geometry_after_shuffle() {
        let s = shuffled(&cube(), true);
        let n = shuffled(&s, true);
        for (f, _) in s.faces.iter() {
            let g = refind_face(&s, f, &n).expect("eindeutig");
            let (a, b) = (face_centroid(&s, f).unwrap(), face_centroid(&n, g).unwrap());
            assert!(a.distance(b) < 1e-9);
        }
    }

    #[test]
    fn two_faces_in_range_are_not_unique() {
        let s = shuffled(&cube(), true);
        let mut n = shuffled(&s, true);
        let f = top(&s);
        let g = refind_face(&s, f, &n).unwrap();
        // Eine zweite gleichartige Fläche am selben Ort; die Id der alten verliert den Ort.
        let twin = n.faces[g].clone();
        let id = n.faces.push(twin);
        n.shells[0].faces.push(id);
        assert_ne!(f, g);
        assert_eq!(refind_face(&s, f, &n), None);
    }

    #[test]
    fn edge_is_refound_by_geometry_in_a_shuffled_solid() {
        let s = cube();
        let mut n = s.clone();
        // Kantenreihenfolge umdrehen: Ids verschoben, Schleifen zeigen auf die neuen Ids.
        let m = s.edges.len();
        let mut edges: Arena<Edge> = Arena::new();
        let ids: Vec<Id<Edge>> = s.edges.iter().map(|(id, _)| id).collect();
        for id in ids.iter().rev() {
            edges.push(s.edges[*id].clone());
        }
        n.edges = edges;
        let fids: Vec<Id<Face>> = n.faces.iter().map(|(i, _)| i).collect();
        for fid in fids {
            let f = &mut n.faces[fid];
            for lp in std::iter::once(&mut f.outer).chain(f.inner.iter_mut()) {
                for he in &mut lp.half_edges {
                    he.edge = Id::from_index(m - 1 - he.edge.index());
                }
            }
        }
        for (id, _) in s.edges.iter() {
            let g = refind_edge(&s, id, &n).expect("eindeutig");
            assert_eq!(g.index(), m - 1 - id.index());
        }
    }

    #[test]
    fn missing_ids_give_none() {
        let s = cube();
        assert_eq!(refind_face(&s, Id::from_index(1000), &s), None);
        assert_eq!(refind_edge(&s, Id::from_index(1000), &s), None);
    }
}
