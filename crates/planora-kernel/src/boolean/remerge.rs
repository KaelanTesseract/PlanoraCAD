//! Zusammenführen ebener Flächen, die nur eine frühere Berührkante trennt (TP 5a).
//!
//! Berührt ein Körper eine Ebene längs einer Kante über die ganze Fläche, zerfällt die Fläche in
//! zwei Hälften (wie Fusion). Fällt der berührende Körper in einem späteren Boolean weg, trennt
//! die Kante nur noch die beiden Hälften; wie in Fusion werden sie dann wieder eine Fläche.

use super::select::Side;
use crate::geometry::{Curve, Surface};
use crate::ids::{Arena, Id};
use crate::topology::{
    Edge, Face, HalfEdge, Loop, Solid, UnionFind, Vertex, connected_shells, edge_uses,
    nonmanifold_edges,
};
use planora_math::DVec3;
use std::collections::{HashMap, HashSet};

/// Abstand, bis zu dem zwei Ebenen als dieselbe gelten (mm), und Winkelgrenze der Normalen.
const PLANE_TOL: f64 = 1e-9;
const NORMAL_TOL: f64 = 1e-12;
/// Stützpunkte je gekrümmter Kante für die Flächenberechnung einer Schleife.
const CURVE_SAMPLES: usize = 16;

/// Führt im Ergebnis `solid` eines Booleans Flächen zusammen, deren Quellflächen in einem der
/// Eingänge `inputs` (A, B) an einer Klemmkante eben aneinanderstoßen (eine Fläche, die eine
/// Berührkante geteilt hatte), wenn die trennende gerade Kante im Ergebnis nur noch diese beiden
/// Flächen begrenzt. `sources` ist je Ergebnisfläche (in Reihenfolge) ihre Quellfläche.
///
/// `None`, wenn nichts zusammenzuführen ist. Gewöhnliche Eingänge ohne Klemmkante bleiben so
/// unberührt.
pub(super) fn merge_contact_splits(
    solid: &Solid,
    sources: &[Option<(Side, usize)>],
    inputs: [&Solid; 2],
) -> Option<Solid> {
    if solid.faces.len() != sources.len() {
        return None;
    }
    let groups = [contact_groups(inputs[0]), contact_groups(inputs[1])];
    if groups.iter().all(Option::is_none) {
        return None;
    }
    let same_origin = |fa: Id<Face>, fb: Id<Face>| {
        let (Some((sa, ia)), Some((sb, ib))) = (sources[fa.index()], sources[fb.index()]) else {
            return false;
        };
        let side = match sa {
            Side::A => 0,
            Side::B => 1,
        };
        // Stücke derselben Quellfläche trennt eine Kante dieses Booleans (bleibt wie bisher).
        sa == sb
            && ia != ib
            && groups[side]
                .as_ref()
                .is_some_and(|g| g.get(ia).is_some() && g.get(ia) == g.get(ib))
    };
    merge_flat_faces(solid, same_origin)
}

/// Gruppen ebener Flächen von `s`, die an einer Klemmkante eben aneinanderstoßen (gleiche
/// Ebene, gleiche Seite, die Kante gegenläufig benutzt): je Fläche (Stelle in `s.faces`) die
/// Gruppe. `None` ohne solche Flächen.
fn contact_groups(s: &Solid) -> Option<Vec<usize>> {
    let nm = nonmanifold_edges(s);
    if nm.is_empty() {
        return None;
    }
    let pos: HashMap<Id<Face>, usize> = s
        .faces
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (id, i))
        .collect();
    let uses = edge_uses(s);
    let mut uf = UnionFind::new(s.faces.len());
    let mut any = false;
    for e in nm {
        let us = &uses[e.index()];
        for (i, &ua) in us.iter().enumerate() {
            for &ub in &us[i + 1..] {
                if ua.0 != ub.0
                    && s.half_edge_at(ua).forward != s.half_edge_at(ub).forward
                    && coplanar(&s.faces[ua.0], &s.faces[ub.0])
                {
                    uf.union(pos[&ua.0], pos[&ub.0]);
                    any = true;
                }
            }
        }
    }
    any.then(|| (0..s.faces.len()).map(|i| uf.find(i)).collect())
}

/// Ebene einer Fläche: Punkt und Normale nach außen.
fn plane_of(f: &Face) -> Option<(DVec3, DVec3)> {
    match &f.surface {
        Surface::Plane { frame } => {
            Some((frame.origin, if f.same_sense { frame.z } else { -frame.z }))
        }
        _ => None,
    }
}

/// Beide Flächen eben, in derselben Ebene und zur selben Seite gerichtet.
fn coplanar(a: &Face, b: &Face) -> bool {
    let (Some((pa, na)), Some((pb, nb))) = (plane_of(a), plane_of(b)) else {
        return false;
    };
    na.dot(nb) > 1.0 - NORMAL_TOL && (pb - pa).dot(na).abs() < PLANE_TOL * (1.0 + pa.length())
}

/// Führt Flächen zusammen, die eine gerade Kante trennt, welche nur diese beiden (ebenen,
/// gleich liegenden) Flächen je einmal benutzen und für die `may_merge` zustimmt. Danach werden
/// gerade Kanten an den Enden der entfernten Kanten wieder eine Kante. `None`, wenn nichts
/// zusammengeführt wurde.
pub(crate) fn merge_flat_faces(
    solid: &Solid,
    may_merge: impl Fn(Id<Face>, Id<Face>) -> bool,
) -> Option<Solid> {
    let face_ids: Vec<Id<Face>> = solid.faces.iter().map(|(id, _)| id).collect();
    let pos: HashMap<Id<Face>, usize> = face_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    let uses = edge_uses(solid);
    let mut uf = UnionFind::new(face_ids.len());
    let mut removed: HashSet<Id<Edge>> = HashSet::new();
    for (eid, e) in solid.edges.iter() {
        let [ua, ub] = uses[eid.index()][..] else {
            continue;
        };
        let (fa, fb) = (ua.0, ub.0);
        if fa == fb
            || e.is_point()
            || !matches!(e.curve, Curve::Line { .. })
            || solid.half_edge_at(ua).forward == solid.half_edge_at(ub).forward
            || !coplanar(&solid.faces[fa], &solid.faces[fb])
            || !may_merge(fa, fb)
        {
            continue;
        }
        removed.insert(eid);
        uf.union(pos[&fa], pos[&fb]);
    }
    if removed.is_empty() {
        return None;
    }
    // Gruppen in Flächenreihenfolge.
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..face_ids.len() {
        members.entry(uf.find(i)).or_default().push(i);
    }
    let mut out = solid.clone();
    out.faces = Arena::new();
    let mut ends: Vec<Id<Vertex>> = Vec::new();
    let mut merged_any = false;
    let mut done: HashSet<usize> = HashSet::new();
    for (i, &fid) in face_ids.iter().enumerate() {
        let root = uf.find(i);
        let group = &members[&root];
        if group.len() == 1 {
            out.add_face(solid.faces[fid].clone());
            continue;
        }
        if !done.insert(root) {
            continue;
        }
        let faces: Vec<Id<Face>> = group.iter().map(|&g| face_ids[g]).collect();
        match merge_group(solid, &faces, &removed) {
            Some(face) => {
                merged_any = true;
                for f in &faces {
                    for lp in std::iter::once(&solid.faces[*f].outer).chain(&solid.faces[*f].inner)
                    {
                        for he in lp.half_edges.iter().filter(|h| removed.contains(&h.edge)) {
                            let e = &solid.edges[he.edge];
                            ends.extend([e.start, e.end]);
                        }
                    }
                }
                out.add_face(face);
            }
            None => {
                for f in faces {
                    out.add_face(solid.faces[f].clone());
                }
            }
        }
    }
    if !merged_any {
        return None;
    }
    ends.sort_by_key(|v| v.index());
    ends.dedup();
    // Die entfernten Kanten benutzt keine Schleife mehr; an ihren Enden können zwei gerade
    // Kanten auf einer Geraden zusammenkommen (Ecken-Kennungen sind noch die von `solid`).
    for v in ends {
        super::sew::merge_collinear_at(&mut out, v);
    }
    let mut out = super::sew::without_unused(&out);
    out.shells = connected_shells(&out);
    Some(out)
}

/// Eine Fläche aus den Flächen `faces` ohne die Kanten `removed`. `None`, wenn sich die
/// Schleifen nicht eindeutig neu schließen oder keine eindeutige äußere Schleife entsteht.
fn merge_group(solid: &Solid, faces: &[Id<Face>], removed: &HashSet<Id<Edge>>) -> Option<Face> {
    let first = &solid.faces[faces[0]];
    let (_, normal) = plane_of(first)?;
    let outer_sign = loop_area(solid, &first.outer, normal).signum();
    let mut whole: Vec<Loop> = Vec::new();
    let mut chains: Vec<Vec<HalfEdge>> = Vec::new();
    for &f in faces {
        let face = &solid.faces[f];
        for lp in std::iter::once(&face.outer).chain(&face.inner) {
            let hs = &lp.half_edges;
            let Some(cut) = hs.iter().position(|h| removed.contains(&h.edge)) else {
                whole.push(lp.clone());
                continue;
            };
            // Ab der ersten entfernten Halbkante umlaufen und in Ketten zerlegen.
            let mut chain: Vec<HalfEdge> = Vec::new();
            for k in 1..=hs.len() {
                let h = hs[(cut + k) % hs.len()];
                if removed.contains(&h.edge) {
                    if !chain.is_empty() {
                        chains.push(std::mem::take(&mut chain));
                    }
                } else {
                    chain.push(h);
                }
            }
        }
    }
    // Ketten über ihre Ecken zu Schleifen verbinden; jede Ecke muss eindeutig sein.
    let start = |c: &[HalfEdge]| solid.half_edge_start(c[0]);
    let end = |c: &[HalfEdge]| solid.half_edge_end(c[c.len() - 1]);
    let mut used = vec![false; chains.len()];
    let mut loops = whole;
    for i in 0..chains.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut lp: Vec<HalfEdge> = chains[i].clone();
        let mut at = i;
        loop {
            let v = end(&chains[at]);
            let next: Vec<usize> = (0..chains.len())
                .filter(|&j| start(&chains[j]) == v && (!used[j] || j == i))
                .collect();
            let [j] = next[..] else {
                return None;
            };
            if j == i {
                break;
            }
            used[j] = true;
            lp.extend_from_slice(&chains[j]);
            at = j;
        }
        loops.push(Loop { half_edges: lp });
    }
    let areas: Vec<f64> = loops
        .iter()
        .map(|l| loop_area(solid, l, normal) * outer_sign)
        .collect();
    let largest = areas.iter().fold(0.0f64, |m, a| m.max(a.abs()));
    let outer: Vec<usize> = (0..loops.len())
        .filter(|&i| areas[i] > 1e-9 * largest.max(1e-300))
        .collect();
    let [o] = outer[..] else {
        return None;
    };
    let outer_loop = loops[o].clone();
    let inner: Vec<Loop> = loops
        .into_iter()
        .enumerate()
        .filter(|(i, _)| *i != o)
        .map(|(_, l)| l)
        .collect();
    Some(Face {
        outer: outer_loop,
        inner,
        ..first.clone()
    })
}

/// Fläche der Schleife `lp` um die Normale `n` (mit Vorzeichen nach dem Umlaufsinn).
fn loop_area(solid: &Solid, lp: &Loop, n: DVec3) -> f64 {
    let mut pts: Vec<DVec3> = Vec::new();
    for &h in &lp.half_edges {
        let e = &solid.edges[h.edge];
        if matches!(e.curve, Curve::Line { .. }) || e.is_point() {
            pts.push(solid.vertices[solid.half_edge_start(h)].point);
            continue;
        }
        let (a, b) = if h.forward {
            (e.t0, e.t1)
        } else {
            (e.t1, e.t0)
        };
        for k in 0..CURVE_SAMPLES {
            let t = a + (b - a) * k as f64 / CURVE_SAMPLES as f64;
            pts.push(e.curve.point(t));
        }
    }
    let Some(&o) = pts.first() else {
        return 0.0;
    };
    let mut sum = DVec3::ZERO;
    for w in 1..pts.len().saturating_sub(1) {
        sum += (pts[w] - o).cross(pts[w + 1] - o);
    }
    0.5 * sum.dot(n)
}
