//! Gemeinsame Hilfen der Booleschen Quadrik-Tests (`boolean_cross_hole`, TP 6 Etappe 1, und
//! `boolean_cone_sphere`, Etappe 2): Freiform-Prüfung und Zählung wie Fusion.
#![allow(dead_code)]

use planora_kernel::*;
use planora_math::*;
use std::collections::HashMap;

/// Hat der Körper eine Freiformfläche oder -kante (wie `boolean::has_freeform`)?
pub fn has_freeform(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        || s.edges.iter().any(|(_, e)| curve_is_freeform(&e.curve))
}

/// Flächen, Kanten, Ecken gezählt wie Fusion: Nahtkanten fallen weg, Kanten, die an einer Ecke
/// glatt ineinander übergehen (dieselbe Kurve, nur an der Naht geteilt), zählen als eine, und
/// eine geschlossene Kante ohne echte Ecke hat eine Ecke. Ecken mit Knick bleiben.
pub fn fusion_counts(s: &Solid) -> (usize, usize, usize) {
    // Flächen je Kante; eine Nahtkante gehört zweimal derselben Fläche.
    let mut users: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    for (fid, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                users.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let real: Vec<Id<Edge>> = s
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|id| users.get(id).is_some_and(|u| u.len() == 2 && u[0] != u[1]))
        .collect();
    // Kantenenden je Ecke: (Kante, Richtung der Kurve dort, von der Ecke weg).
    let mut ends: HashMap<Id<Vertex>, Vec<(usize, DVec3)>> = HashMap::new();
    for (n, &id) in real.iter().enumerate() {
        let e = &s.edges[id];
        let d = (e.t1 - e.t0).signum();
        let t_start = e.curve.tangent(e.t0).normalize() * d;
        let t_end = -e.curve.tangent(e.t1).normalize() * d;
        ends.entry(e.start).or_default().push((n, t_start));
        ends.entry(e.end).or_default().push((n, t_end));
    }
    // Union-Find über Kanten, die an einer glatten Ecke (genau zwei Enden, entgegengesetzt
    // gerichtet) ineinander übergehen.
    let mut parent: Vec<usize> = (0..real.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut kept = 0;
    let mut has_corner = vec![false; real.len()];
    for list in ends.values() {
        let smooth = list.len() == 2 && list[0].1.dot(list[1].1) < -(1.0 - 1e-9);
        if smooth {
            let (a, b) = (root(&mut parent, list[0].0), root(&mut parent, list[1].0));
            parent[a] = b;
        } else {
            kept += 1;
            for &(n, _) in list {
                has_corner[n] = true;
            }
        }
    }
    let mut chains: HashMap<usize, bool> = HashMap::new();
    for (n, corner) in has_corner.iter().enumerate() {
        let r = root(&mut parent, n);
        *chains.entry(r).or_default() |= corner;
    }
    // Geschlossene Kette ohne echte Ecke: eine Ecke wie bei Fusion.
    let closed = chains.values().filter(|c| !**c).count();
    (s.faces.len(), chains.len(), kept + closed)
}
