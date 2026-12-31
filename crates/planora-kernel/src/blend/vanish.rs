//! K5: Eine Nachbarfläche, die genau so hoch ist wie die Rundung oder Fase, entfällt. Ihre
//! Berührkurve fällt dann auf den Rand gegenüber der gerundeten Kante, und die Fläche hinter
//! diesem Rand grenzt direkt an die neue. Fusion macht es ebenso.
//!
//! Es gilt nur für ganze Flächen: Jede Kante der Fläche muss zum Kantenzug, zum Rand gegenüber
//! oder zu den Kanten dazwischen (Nähte, Seitenkanten) gehören. Alles andere geht den alten Weg.

use super::analytic::EdgeGeom;
use super::build::{EndPlan, ON_CURVE_FACTOR};
use super::seam::SEW_WELD;
use super::topo::edge_uses;
use crate::boolean::Seg;
use crate::ids::Id;
use crate::topology::{Edge, Face, Solid, Vertex};
use planora_math::{DVec3, Tolerance};
use std::collections::HashMap;

/// Stichproben je Kante und je Berührkurve beim Vergleich mit dem Rand gegenüber.
const RIM_PROBES: usize = 16;

/// Berührkurve einer Rundung: ihre Nummer und ob es die auf Fläche A ist.
type Contact = (usize, bool);

/// Alle Flächen, die entfallen, und was aus ihren Kanten wird.
#[derive(Default)]
pub(super) struct Vanishing {
    pub faces: Vec<Id<Face>>,
    /// Kanten des Rands gegenüber: An ihre Stelle tritt diese Berührkurve.
    pub rims: HashMap<Id<Edge>, Contact>,
    /// Enden der Kanten zwischen Zug und Rand; sie entfallen mit der Fläche.
    pub gone: Vec<[DVec3; 2]>,
}

/// Berührkurve im Bereich, den die Abschlüsse übrig lassen.
fn contact_seg(geoms: &[EdgeGeom], plan: &EndPlan, (i, on_a): Contact) -> Seg {
    let (g, s, e) = (&geoms[i], &plan.starts[i], &plan.ends[i]);
    if on_a {
        Seg::new(g.contact_a.clone(), s.sa, e.sa)
    } else {
        Seg::new(g.contact_b.clone(), s.sb, e.sb)
    }
}

/// Sucht die Flächen, von denen nach dem Runden nichts übrig bleibt.
pub(super) fn vanishing_faces(
    solid: &Solid,
    geoms: &[EdgeGeom],
    plan: &EndPlan,
    btol: &Tolerance,
    tol: &Tolerance,
) -> Vanishing {
    let mut out = Vanishing::default();
    let railed: Vec<Id<Edge>> = geoms
        .iter()
        .flat_map(|g| g.rail.parts.iter().map(|p| p.0))
        .collect();
    for (i, g) in geoms.iter().enumerate() {
        for (face, on_a) in [(g.sides.a.face, true), (g.sides.b.face, false)] {
            let contact = contact_seg(geoms, plan, (i, on_a));
            let rail: Vec<Id<Edge>> = g.rail.parts.iter().map(|p| p.0).collect();
            let near = ON_CURVE_FACTOR * btol.linear;
            let Some([rim, between]) =
                split_edges(solid, face, &rail, &railed, &contact, near, tol)
            else {
                continue;
            };
            out.faces.push(face);
            out.rims.extend(rim.into_iter().map(|e| (e, (i, on_a))));
            out.gone.extend(between.into_iter().map(|e| {
                let e = &solid.edges[e];
                [e.start, e.end].map(|v| solid.vertices[v].point)
            }));
        }
    }
    out
}

/// Teilt die Kanten von `face` in den Rand auf der Berührkurve und die Kanten zwischen ihm und
/// dem Zug. `None`, wenn von der Fläche etwas übrig bleibt.
fn split_edges(
    solid: &Solid,
    face: Id<Face>,
    rail: &[Id<Edge>],
    railed: &[Id<Edge>],
    contact: &Seg,
    near: f64,
    tol: &Tolerance,
) -> Option<[Vec<Id<Edge>>; 2]> {
    let f = &solid.faces[face];
    let on = |s: &Seg, p: DVec3| s.closest(p).1 <= near;
    let (mut rim, mut between) = (Vec::new(), Vec::new());
    for he in std::iter::once(&f.outer)
        .chain(&f.inner)
        .flat_map(|l| &l.half_edges)
    {
        let id = he.edge;
        if rail.contains(&id) || rim.contains(&id) || between.contains(&id) {
            continue;
        }
        // Eine zweite Rundung an der Fläche: nicht dieser Fall.
        if railed.contains(&id) {
            return None;
        }
        let e = &solid.edges[id];
        let probe = |k: usize| {
            e.curve
                .point(e.t0 + (e.t1 - e.t0) * k as f64 / RIM_PROBES as f64)
        };
        if (0..=RIM_PROBES).all(|k| on(contact, probe(k))) {
            rim.push(id);
        } else {
            between.push(id);
        }
    }
    let ends = |ids: &[Id<Edge>]| -> Vec<Id<Vertex>> {
        ids.iter()
            .flat_map(|&e| [solid.edges[e].start, solid.edges[e].end])
            .collect()
    };
    let (low, high) = (ends(rail), ends(&rim));
    // Die Ecken des Rands gegenüber darf keine andere Rundung verschieben, und sie müssen so nah
    // an der Berührkurve liegen, dass das Nähen sie dort findet.
    if rim.is_empty() || ends(railed).iter().any(|v| high.contains(v)) {
        return None;
    }
    let weld = SEW_WELD * tol.linear;
    let sits = |v: &Id<Vertex>| contact.closest(solid.vertices[*v].point).1 <= weld;
    if !high.iter().all(sits) {
        return None;
    }
    // Jede übrige Kante führt vom Zug zum Rand.
    let across = |&id: &Id<Edge>| {
        let e = &solid.edges[id];
        (low.contains(&e.start) && high.contains(&e.end))
            || (low.contains(&e.end) && high.contains(&e.start))
    };
    if !between.iter().all(across) {
        return None;
    }
    // Hinter dem Rand liegt überall genau eine andere Fläche.
    let bordered = |&id: &Id<Edge>| {
        let u = edge_uses(solid, id);
        u.len() == 2 && u.iter().any(|u| u.face != face)
    };
    if !rim.iter().all(bordered) {
        return None;
    }
    // Und umgekehrt: Die ganze Berührkurve liegt auf dem Rand.
    let rims: Vec<Seg> = rim
        .iter()
        .map(|&id| {
            let e = &solid.edges[id];
            Seg::new(e.curve.clone(), e.t0, e.t1)
        })
        .collect();
    let steps = RIM_PROBES * rims.len();
    (0..=steps)
        .all(|k| {
            let p = contact.at(k as f64 / steps as f64);
            rims.iter().any(|r| on(r, p))
        })
        .then_some([rim, between])
}

/// Setzt in einer Schleife der Fläche dahinter die Berührkurven an die Stelle des Rands. `rims`
/// nennt je Stück die Berührkurve, falls es zum Rand gehört. Teilungen kommen nach `cuts`.
/// Ergebnis: je neuem Stück die Kurve und, falls unverändert, die alte Nummer.
pub(super) fn replace_rims(
    old: &[Seg],
    rims: &[Option<Contact>],
    geoms: &[EdgeGeom],
    plan: &EndPlan,
    cuts: &mut Vec<(usize, bool, f64)>,
    tol: &Tolerance,
) -> Vec<(Seg, Option<usize>)> {
    let n = old.len();
    let starts = |k: usize| rims[k].is_none() || rims[k] != rims[(k + n - 1) % n];
    let whole = !(0..n).any(starts);
    let first = (0..n).find(|&k| starts(k)).unwrap_or(0);
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let k = (first + i) % n;
        let Some(c) = rims[k] else {
            out.push((old[k].clone(), Some(k)));
            i += 1;
            continue;
        };
        let mut len = 1;
        while i + len < n && !starts((k + len) % n) {
            len += 1;
        }
        let last = &old[(k + len - 1) % n];
        let contact = contact_seg(geoms, plan, c);
        let weld = SEW_WELD * tol.linear;
        // Läuft die Schleife in Richtung der Berührkurve? Zwei Punkte nah beieinander genügen.
        let f = |t: f64| contact.closest(old[k].at(t)).0;
        let step = f(0.51) - f(0.49);
        let along = (step > 0.0) == (step.abs() < 0.5);
        let (from, to) = if along {
            (old[k].start(), last.end())
        } else {
            (last.end(), old[k].start())
        };
        let closed = geoms[c.0].closed;
        // Anteil auf der Berührkurve; an ihren Enden genau 0 bzw. 1.
        let share = |p: DVec3, upper: bool| {
            if p.distance(contact.start()) <= weld || p.distance(contact.end()) <= weld {
                let at_end = if closed {
                    upper
                } else {
                    p.distance(contact.end()) <= weld
                };
                return (f64::from(at_end), true);
            }
            (contact.closest(p).0, false)
        };
        let (lo, hi) = if whole {
            ((0.0, true), (1.0, true))
        } else {
            (share(from, false), share(to, true))
        };
        let param = |f: f64| contact.t0 + f * (contact.t1 - contact.t0);
        for (f, tip) in [lo, hi] {
            if !tip {
                cuts.push((c.0, c.1, param(f)));
            }
        }
        let piece = |a: f64, b: f64| Seg::new(contact.curve.clone(), param(a), param(b));
        let mut pieces = if lo.0 < hi.0 {
            vec![piece(lo.0, hi.0)]
        } else {
            // Über die Naht der neuen Fläche hinweg.
            vec![piece(lo.0, 1.0), piece(0.0, hi.0)]
        };
        if !along {
            pieces = pieces.iter().rev().map(Seg::reversed).collect();
        }
        out.extend(pieces.into_iter().map(|p| (p, None)));
        i += len;
    }
    out
}
