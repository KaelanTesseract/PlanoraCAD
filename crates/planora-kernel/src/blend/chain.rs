//! Kantenketten (Spec §4.2, R8): glatt anschließende Kanten, Tangentenkette und Gruppierung der
//! gewählten Kanten in Ketten mit Längen (für den variablen Radius, Task 14).

use super::error::BlendError;
use super::topo::{EdgeSides, edge_angle, edge_sides, edge_uses, vertex_edges};
use super::{BlendEdge, BlendRequest, MAX_BLEND_EDGES};
use crate::boolean::Seg;
use crate::geometry::Curve;
use crate::ids::Id;
use crate::topology::{Edge, Face, Solid, Vertex};
use planora_i18n::tr;
use planora_math::{DVec3, PI, TAU, Tolerance};
use std::collections::VecDeque;

/// Größter Winkel zwischen den Richtungen zweier Kanten an ihrer gemeinsamen Ecke (0,5°), bei
/// dem sie als glatt anschließend gelten. Tangentiale Übergänge aus Skizzen sind auf 1e-9 genau.
pub const CHAIN_ANGLE: f64 = 0.5 * PI / 180.0;

/// Gewählte Kante mit ihrer Lage in einer Kette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainedEdge {
    pub edge: BlendEdge,
    /// Nummer der Kette (aufeinanderfolgende, glatt verbundene gewählte Kanten).
    pub chain: usize,
    /// Abstand des Kantenanfangs in Kettenrichtung vom Kettenanfang (mm).
    pub offset: f64,
    /// Länge der Kante (mm).
    pub length: f64,
    /// Läuft die Kante gegen die Kettenrichtung?
    pub reversed: bool,
    /// Länge der ganzen Kette (mm).
    pub chain_length: f64,
}

impl ChainedEdge {
    /// Anteil der Kettenlänge am Kantenpunkt im Abstand `s` vom Kantenanfang (Kantenrichtung).
    pub fn fraction(&self, s: f64) -> f64 {
        let along = if self.reversed { self.length - s } else { s };
        if self.chain_length > 0.0 {
            ((self.offset + along) / self.chain_length).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// Richtung, in der `edge` die Ecke `v` verlässt (Einheitsvektor; null bei unbekannter Kante
/// oder entarteter Tangente).
pub fn leaving_direction(solid: &Solid, edge: Id<Edge>, v: Id<Vertex>) -> DVec3 {
    let Some(e) = solid.edges.get(edge) else {
        return DVec3::ZERO;
    };
    let sign = (e.t1 - e.t0).signum();
    if e.start == v {
        (e.curve.tangent(e.t0) * sign).normalize_or_zero()
    } else {
        (-e.curve.tangent(e.t1) * sign).normalize_or_zero()
    }
}

fn is_seam(solid: &Solid, edge: Id<Edge>) -> bool {
    let u = edge_uses(solid, edge);
    u.len() == 2 && u[0].face == u[1].face
}

/// Kante zwischen zwei Flächen, die tangential ineinander übergehen (Kantenwinkel nahe 180°,
/// etwa zwei nicht zusammengefasste Stücke derselben Ebene nach einer Vereinigung)? Sie ist
/// keine echte Kante: Eine Kette läuft nicht über sie weiter (Review Stufe 2, M1).
pub fn is_flat(solid: &Solid, edge: Id<Edge>) -> bool {
    /// Halbe Breite des Bereichs um 180°, in dem ein fast tangentialer Kantenwinkel als glatter
    /// Übergang gilt; außerhalb liegen die Schneiden (konvex nahe 0°, konkav nahe 360°).
    const FLAT_HALF_WIDTH_DEG: f64 = 90.0;
    /// Kantenwinkel eines glatten Übergangs.
    const STRAIGHT_DEG: f64 = 180.0;
    edge_sides(solid, edge, None).is_ok_and(|sides| {
        matches!(
            edge_angle(solid, edge, &sides),
            Err(BlendError::NearlyTangent { angle_deg })
                if (angle_deg - STRAIGHT_DEG).abs() < FLAT_HALF_WIDTH_DEG
        )
    })
}

/// Geschlossene Kante (Anfang = Ende)? Sie läuft nur in sich selbst weiter.
fn is_loop(solid: &Solid, edge: Id<Edge>) -> bool {
    solid.edges.get(edge).is_none_or(|e| e.start == e.end)
}

/// Die Kante, die an `v` glatt an `edge` anschließt, wenn es genau eine gibt (Nähte und Kanten
/// zwischen tangential ineinander übergehenden Flächen zählen nicht).
pub fn smooth_neighbour(solid: &Solid, edge: Id<Edge>, v: Id<Vertex>) -> Option<Id<Edge>> {
    if is_loop(solid, edge) {
        return None;
    }
    let d = leaving_direction(solid, edge, v);
    let found: Vec<Id<Edge>> = vertex_edges(solid, v)
        .into_iter()
        .filter(|&o| o != edge && !is_seam(solid, o) && !is_loop(solid, o))
        .filter(|&o| leaving_direction(solid, o, v).dot(d) <= -CHAIN_ANGLE.cos())
        .filter(|&o| !is_flat(solid, o))
        .collect();
    (found.len() == 1).then(|| found[0])
}

/// Die andere Ecke der Kante.
fn other_end(solid: &Solid, edge: Id<Edge>, v: Id<Vertex>) -> Id<Vertex> {
    let e = &solid.edges[edge];
    if e.start == v { e.end } else { e.start }
}

/// Teilt an `v` nur eine Naht die Kante zwischen denselben beiden Flächen in `a` und `b`? Dann
/// sind beide für die Rundung eine einzige Kante (Fusion kennt die Teilung nicht).
fn split_by_seams(solid: &Solid, a: Id<Edge>, b: Id<Edge>, v: Id<Vertex>) -> bool {
    let sorted = |e: Id<Edge>| {
        let mut f = faces_of(solid, e);
        f.sort();
        f
    };
    let fa = sorted(a);
    fa.len() == 2
        && fa == sorted(b)
        && vertex_edges(solid, v)
            .into_iter()
            .all(|e| e == a || e == b || is_seam(solid, e))
}

/// Tangentenkette ab `edge`, höchstens `limit` Kanten (danach abgebrochen); mit `seams_only` nur
/// über Ecken, an denen eine Naht dieselbe Kante teilt ([`split_by_seams`]).
fn walk_chain(solid: &Solid, edge: Id<Edge>, limit: usize, seams_only: bool) -> Vec<Id<Edge>> {
    let next_of = |cur: Id<Edge>, v: Id<Vertex>| {
        smooth_neighbour(solid, cur, v).filter(|&n| !seams_only || split_by_seams(solid, cur, n, v))
    };
    let Some(e) = solid.edges.get(edge) else {
        return Vec::new();
    };
    let mut forward = vec![edge];
    let (mut cur, mut v) = (edge, e.end);
    while forward.len() < limit {
        let Some(next) = next_of(cur, v) else {
            break;
        };
        if forward.contains(&next) {
            break;
        }
        forward.push(next);
        v = other_end(solid, next, v);
        cur = next;
    }
    let mut back: Vec<Id<Edge>> = Vec::new();
    let (mut cur, mut v) = (edge, e.start);
    while forward.len() + back.len() < limit {
        let Some(prev) = next_of(cur, v) else {
            break;
        };
        if forward.contains(&prev) || back.contains(&prev) {
            break;
        }
        back.push(prev);
        v = other_end(solid, prev, v);
        cur = prev;
    }
    back.reverse();
    back.extend(forward);
    back
}

/// Tangentenkette ab `edge`: die Kante und alle über glatte Ecken anschließenden, in Laufrichtung
/// geordnet (bei geschlossenen Ketten beginnend bei `edge`). Leer bei unbekannter Kante.
pub fn tangent_chain(solid: &Solid, edge: Id<Edge>) -> Vec<Id<Edge>> {
    walk_chain(solid, edge, usize::MAX, false)
}

/// Länge einer Kante für die Kettenanteile eines variablen Radius. Ketten nur aus Geraden und
/// Kreisen: wie bisher `Seg::length` (48 Sehnen je Kreis, Task 14; die Bahn staucht ihre
/// Bogenlänge darauf). Ketten mit anderen Kurven (Freiform, Ellipsen): die Bogenlänge der Bahn
/// (Gauß-Legendre, `march::arc_length`), sonst stünde der Radius an der falschen Stelle (die
/// Streckenzüge angepasster Kurven sind bis ~1e-3 relativ zu kurz; Review Runde 3).
fn edge_length(solid: &Solid, edge: Id<Edge>, exact: bool) -> f64 {
    let e = &solid.edges[edge];
    if exact {
        super::march::arc_length(e)
    } else {
        Seg::new(e.curve.clone(), e.t0, e.t1).length()
    }
}

fn faces_of(solid: &Solid, edge: Id<Edge>) -> Vec<Id<Face>> {
    edge_uses(solid, edge).iter().map(|u| u.face).collect()
}

/// Fläche 1 eines Kettenmitglieds aus der seines Vorgängers in der Kette: dieselbe Fläche, wenn
/// sie an das Mitglied grenzt, sonst die Fläche des Mitglieds, die nicht an den Vorgänger grenzt
/// (die glatte Fortsetzung, etwa gerade Wand → Halbzylinder). `None`, wenn das nicht eindeutig ist.
fn continued_face(
    solid: &Solid,
    prev: Id<Edge>,
    prev_face: Option<Id<Face>>,
    member: Id<Edge>,
) -> Option<Id<Face>> {
    let f = prev_face?;
    let own = faces_of(solid, member);
    if own.contains(&f) {
        return Some(f);
    }
    let shared = faces_of(solid, prev);
    let fresh: Vec<Id<Face>> = own.into_iter().filter(|g| !shared.contains(g)).collect();
    (fresh.len() == 1).then(|| fresh[0])
}

/// Fläche 1 für alle Glieder der Kette `members`, ausgehend von der gewählten Kante an Stelle
/// `p`. Deren Angabe gilt unverändert (auch eine falsche – sie wird später benannt abgelehnt);
/// ohne Angabe setzen die Glieder die Fläche fort, die `edge_sides` für sie wählt (erste
/// Verwendung). So liegen Fasenmaße längs der ganzen Kette auf derselben Seite.
fn first_faces(
    solid: &Solid,
    members: &[Id<Edge>],
    p: usize,
    first: Option<Id<Face>>,
) -> Vec<Option<Id<Face>>> {
    let mut faces = vec![None; members.len()];
    faces[p] = first.or_else(|| faces_of(solid, members[p]).first().copied());
    for k in p + 1..members.len() {
        faces[k] = continued_face(solid, members[k - 1], faces[k - 1], members[k]);
    }
    for k in (0..p).rev() {
        faces[k] = continued_face(solid, members[k + 1], faces[k + 1], members[k]);
    }
    faces[p] = first;
    faces
}

/// Gewählte Kanten ohne Doppelte, bei eingeschalteter Tangentenkette mit ihren glatt
/// anschließenden Kanten (P9: je gewählte Kante ihre Kette in Laufrichtung, schon enthaltene
/// Kanten entfallen), gruppiert in Ketten. Die gewählte Kante behält ihre Fläche 1; ihre
/// Kettenmitglieder bekommen die Fläche, die diese glatt fortsetzt. Stücke einer Kante, die nur
/// eine Naht teilt, kommen auch ohne Tangentenkette mit. Die Höchstzahl
/// [`MAX_BLEND_EDGES`] gilt nach Ausdehnung und ohne Doppelte.
pub fn select_edges(solid: &Solid, r: &BlendRequest) -> Result<Vec<ChainedEdge>, BlendError> {
    let too_many =
        || BlendError::InvalidParameter(tr!("kernel-blend-too-many-edges", max = MAX_BLEND_EDGES));
    let mut picked: Vec<BlendEdge> = Vec::new();
    for be in &r.edges {
        if solid.edges.get(be.edge).is_none() {
            return Err(BlendError::EdgeNotFound);
        }
        if picked.iter().any(|p| p.edge == be.edge) {
            continue;
        }
        // Eine Kante mehr als erlaubt genügt, um „zu viele“ zu erkennen.
        let members = walk_chain(solid, be.edge, MAX_BLEND_EDGES + 1, !r.tangent_chain);
        let p = members.iter().position(|&e| e == be.edge).unwrap_or(0);
        let faces = first_faces(solid, &members, p, be.first_face);
        for (e, first_face) in members.into_iter().zip(faces) {
            if !picked.iter().any(|q| q.edge == e) {
                picked.push(BlendEdge {
                    edge: e,
                    first_face,
                });
            }
        }
        if picked.len() > MAX_BLEND_EDGES {
            return Err(too_many());
        }
    }
    group(solid, &picked)
}

/// Gruppiert die gewählten Kanten in Läufe glatt aufeinanderfolgender gewählter Kanten (auch über
/// den Anfang einer geschlossenen Kette hinweg) und misst sie. Reihenfolge der Ausgabe wie
/// `picked`; Ketten nach ihrer ersten Kante in `picked` nummeriert.
fn group(solid: &Solid, picked: &[BlendEdge]) -> Result<Vec<ChainedEdge>, BlendError> {
    let index = |e: Id<Edge>| picked.iter().position(|p| p.edge == e);
    let mut out: Vec<Option<ChainedEdge>> = vec![None; picked.len()];
    let mut chain = 0;
    for i in 0..picked.len() {
        if out[i].is_some() {
            continue;
        }
        let start = picked[i].edge;
        // (Kante, gegen die Laufrichtung?) in Laufrichtung der Kante `start`.
        let mut run: VecDeque<(Id<Edge>, bool)> = VecDeque::from([(start, false)]);
        let free = |e: Id<Edge>, run: &VecDeque<(Id<Edge>, bool)>| {
            index(e).is_some_and(|j| out[j].is_none()) && !run.iter().any(|(x, _)| *x == e)
        };
        let (mut cur, mut v) = (start, solid.edges[start].end);
        while let Some(next) = smooth_neighbour(solid, cur, v).filter(|&n| free(n, &run)) {
            run.push_back((next, solid.edges[next].start != v));
            v = other_end(solid, next, v);
            cur = next;
        }
        let (mut cur, mut v) = (start, solid.edges[start].start);
        while let Some(prev) = smooth_neighbour(solid, cur, v).filter(|&n| free(n, &run)) {
            run.push_front((prev, solid.edges[prev].end != v));
            v = other_end(solid, prev, v);
            cur = prev;
        }
        let exact = run.iter().any(|(e, _)| {
            !matches!(
                solid.edges[*e].curve,
                crate::geometry::Curve::Line { .. } | crate::geometry::Curve::Circle { .. }
            )
        });
        let lengths: Vec<f64> = run
            .iter()
            .map(|(e, _)| edge_length(solid, *e, exact))
            .collect();
        let total: f64 = lengths.iter().sum();
        let mut offset = 0.0;
        for (&(e, reversed), &length) in run.iter().zip(&lengths) {
            let j = index(e)
                .ok_or_else(|| BlendError::ResultInvalid(tr!("kernel-blend-chain-edge-missing")))?;
            out[j] = Some(ChainedEdge {
                edge: picked[j],
                chain,
                offset,
                length,
                reversed,
                chain_length: total,
            });
            offset += length;
        }
        chain += 1;
    }
    Ok(out.into_iter().flatten().collect())
}

/// Kantenzug (K1): Kanten zwischen denselben zwei Flächen, die nur Nähte voneinander trennen. Er
/// bekommt eine einzige Rundungsfläche.
#[derive(Clone, Debug, PartialEq)]
pub struct Rail {
    /// Kanten in Richtung des Zugs; `true`: Die Kante läuft in dieser Richtung.
    pub parts: Vec<(Id<Edge>, bool)>,
    /// Anteil der Länge an jeder Ecke des Zugs, von 0 (Anfang) bis 1 (Ende).
    pub joints: Vec<f64>,
    /// Schließt sich der Zug?
    pub closed: bool,
    /// Stoßen Kanten mit einem Knick aneinander ([`join_kinks`])?
    pub kinked: bool,
}

impl Rail {
    /// Zug aus einer einzigen Kante (in Kantenrichtung).
    pub fn single(edge: Id<Edge>, closed: bool) -> Rail {
        Rail {
            parts: vec![(edge, true)],
            joints: vec![0.0, 1.0],
            closed,
            kinked: false,
        }
    }

    /// Letzte (`at_end`) bzw. erste Kante des Zugs.
    pub fn tip_edge(&self, at_end: bool) -> Id<Edge> {
        self.parts[if at_end { self.parts.len() - 1 } else { 0 }].0
    }

    /// Ecke am Ende bzw. Anfang des Zugs.
    pub fn tip_vertex(&self, solid: &Solid, at_end: bool) -> Option<Id<Vertex>> {
        let (edge, forward) = self.parts[if at_end { self.parts.len() - 1 } else { 0 }];
        let e = solid.edges.get(edge)?;
        Some(if forward == at_end { e.end } else { e.start })
    }

    /// Die Seiten des Stücks `k`, Fläche `a` zuerst.
    pub fn sides(&self, solid: &Solid, k: usize, a: Id<Face>) -> Result<EdgeSides, BlendError> {
        edge_sides(solid, self.parts[k].0, Some(a))
    }

    /// Der ganze Zug als eine Kante, wenn alle Stücke auf derselben Geraden oder demselben Kreis
    /// liegen; sonst `None`.
    pub fn as_edge(&self, solid: &Solid, tol: &Tolerance) -> Option<Edge> {
        let first = solid.edges.get(self.parts[0].0)?;
        if self.parts.len() == 1 {
            return Some(first.clone());
        }
        let mut sweep = 0.0;
        for &(id, _) in &self.parts {
            let e = solid.edges.get(id)?;
            let same = match (&first.curve, &e.curve) {
                (Curve::Line { .. }, Curve::Line { .. }) => true,
                (
                    Curve::Circle {
                        frame: f,
                        radius: r,
                    },
                    Curve::Circle {
                        frame: g,
                        radius: s,
                    },
                ) => {
                    f.origin.distance(g.origin) <= tol.linear
                        && f.z.cross(g.z).length() <= super::analytic::COAXIAL_ANGLE
                        && (r - s).abs() <= tol.linear
                }
                _ => false,
            };
            // Bei einer Geraden müssen auch die Enden auf ihr liegen; Kreise prüft `same`.
            let on = [e.t0, e.t1].iter().all(|&t| {
                let p = e.curve.point(t);
                first.curve.point(first.curve.project(p)).distance(p) <= tol.linear
            });
            if !(same && on) {
                return None;
            }
            sweep += (e.t1 - e.t0).abs();
        }
        if self.closed {
            sweep = TAU;
        }
        // Läuft das erste Stück gegen den Zug, beginnt dieser an seinem Ende.
        let (from, sign) = {
            let s = (first.t1 - first.t0).signum();
            if self.parts[0].1 {
                (first.t0, s)
            } else {
                (first.t1, -s)
            }
        };
        Some(Edge {
            curve: first.curve.clone(),
            t0: from,
            t1: from + sign * sweep,
            start: self.tip_vertex(solid, false)?,
            end: self.tip_vertex(solid, true)?,
        })
    }
}

/// Verbindet offene Züge, die sich an einer Ecke mit Knick treffen, an der es außer ihren beiden
/// Flächen keine weitere gibt (K6, Spitze eines Kegels auf dem Mantel): Die Kugel rollt an der
/// Ecke vorbei und bildet eine einzige Fläche.
pub(super) fn join_kinks(solid: &Solid, trains: &mut Vec<(Rail, ChainedEdge)>) {
    let mut i = 0;
    while i < trains.len() {
        let meets = |(rail, _): &(Rail, ChainedEdge), at_end: bool, w: Id<Vertex>| {
            !rail.closed && rail.tip_vertex(solid, at_end) == Some(w)
        };
        let found = [true, false].into_iter().find_map(|end| {
            let v = trains[i].0.tip_vertex(solid, end)?;
            let mut own = faces_of(solid, trains[i].0.tip_edge(end));
            own.sort();
            let mut around = super::topo::vertex_faces(solid, v);
            around.sort();
            if trains[i].0.closed || own.len() != 2 || own != around {
                return None;
            }
            (i + 1..trains.len())
                .flat_map(|j| [(j, false), (j, true)])
                .find(|&(j, e)| meets(&trains[j], e, v))
                .map(|(j, e)| (end, j, e))
        });
        let Some((end, j, other)) = found else {
            i += 1;
            continue;
        };
        let turned = |parts: Vec<(Id<Edge>, bool)>| -> Vec<(Id<Edge>, bool)> {
            parts.into_iter().rev().map(|(e, f)| (e, !f)).collect()
        };
        let (rail, at) = trains.remove(j);
        let mut parts = std::mem::take(&mut trains[i].0.parts);
        if !end {
            parts = turned(parts);
        }
        parts.extend(if other {
            turned(rail.parts)
        } else {
            rail.parts
        });
        let lengths: Vec<f64> = parts
            .iter()
            .map(|(e, _)| super::march::arc_length(&solid.edges[*e]))
            .collect();
        let total: f64 = lengths.iter().sum();
        let mut joints = vec![0.0];
        let mut along = 0.0;
        for l in &lengths[..lengths.len() - 1] {
            along += l;
            joints.push(along / total);
        }
        joints.push(1.0);
        let first = BlendEdge {
            edge: parts[0].0,
            first_face: None,
        };
        let ce = trains[i].1;
        trains[i] = (
            Rail {
                parts,
                joints,
                closed: false,
                kinked: true,
            },
            ChainedEdge {
                edge: first,
                length: ce.length + at.length,
                reversed: false,
                ..ce
            },
        );
    }
}

/// Fasst die gewählten Kanten zu Kantenzügen zusammen, je Zug mit seiner Lage in der Kette
/// (Reihenfolge wie `chained`, nach der ersten Kante des Zugs; einzelne Kanten unverändert).
///
/// `join_ends`: Beginnt eine geschlossene Kette mitten in einem Zug, werden ihr Ende und ihr
/// Anfang verbunden. Der Zug reicht dann über den Kettenanfang; mit einem Radiengesetz längs der
/// Kette geht das nicht.
pub fn rails(
    solid: &Solid,
    chained: &[ChainedEdge],
    join_ends: bool,
) -> Result<Vec<(Rail, ChainedEdge)>, BlendError> {
    let chains = chained.iter().map(|c| c.chain + 1).max().unwrap_or(0);
    // (Platz der ersten Kante in `chained`, Zug, Lage).
    let mut out: Vec<(usize, Rail, ChainedEdge)> = Vec::new();
    for chain in 0..chains {
        let mut run: Vec<(usize, ChainedEdge)> = chained
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, c)| c.chain == chain)
            .collect();
        run.sort_by(|x, y| x.1.offset.total_cmp(&y.1.offset));
        let m = run.len();
        // Verbindet eine Naht das Ende von `x` mit dem Anfang von `y`?
        let joined = |x: &ChainedEdge, y: &ChainedEdge| {
            let (ex, ey) = (&solid.edges[x.edge.edge], &solid.edges[y.edge.edge]);
            let v = if x.reversed { ex.start } else { ex.end };
            let w = if y.reversed { ey.end } else { ey.start };
            v == w
                && x.edge.edge != y.edge.edge
                && smooth_neighbour(solid, x.edge.edge, v) == Some(y.edge.edge)
                && split_by_seams(solid, x.edge.edge, y.edge.edge, v)
        };
        let mut groups: Vec<Vec<(usize, ChainedEdge)>> = Vec::new();
        for item in run {
            match groups.last_mut() {
                Some(g) if joined(&g[g.len() - 1].1, &item.1) => g.push(item),
                _ => groups.push(vec![item]),
            }
        }
        let wraps = m > 1 && {
            let (f, l) = (&groups[0][0].1, &groups[groups.len() - 1]);
            joined(&l[l.len() - 1].1, f)
        };
        let closed = wraps && groups.len() == 1;
        if wraps && !closed && join_ends {
            let head = groups.remove(0);
            if let Some(tail) = groups.last_mut() {
                tail.extend(head);
            }
        }
        for g in groups {
            let first = g.iter().map(|(i, _)| *i).min().unwrap_or(0);
            let (_, c) = g[0];
            if g.len() == 1 {
                let e = &solid.edges[c.edge.edge];
                out.push((first, Rail::single(c.edge.edge, e.start == e.end), c));
                continue;
            }
            let lengths: Vec<f64> = g
                .iter()
                .map(|(_, c)| super::march::arc_length(&solid.edges[c.edge.edge]))
                .collect();
            let total: f64 = lengths.iter().sum();
            let mut joints = vec![0.0];
            let mut acc = 0.0;
            for l in &lengths[..lengths.len() - 1] {
                acc += l;
                joints.push(acc / total);
            }
            joints.push(1.0);
            let rail = Rail {
                parts: g.iter().map(|(_, c)| (c.edge.edge, !c.reversed)).collect(),
                joints,
                closed,
                kinked: false,
            };
            let at = ChainedEdge {
                length: g.iter().map(|(_, c)| c.length).sum(),
                reversed: false,
                ..c
            };
            out.push((first, rail, at));
        }
    }
    out.sort_by_key(|(i, _, _)| *i);
    Ok(out.into_iter().map(|(_, r, c)| (r, c)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnalyticKernel, Kernel, Profile, ProfileLoop};
    use planora_math::{DVec2, Frame};

    fn prism(points: &[(f64, f64)]) -> Solid {
        let pts: Vec<DVec2> = points.iter().map(|&(x, y)| DVec2::new(x, y)).collect();
        let profile = Profile {
            outer: ProfileLoop::polygon(&pts).unwrap(),
            holes: vec![],
        };
        AnalyticKernel::default()
            .extrude(&profile, &Frame::WORLD, 3.0)
            .unwrap()
    }

    /// Senkrechte Kante über dem Profilpunkt `(x, y)`.
    fn vertical(s: &Solid, x: f64, y: f64) -> Id<Edge> {
        s.edges
            .iter()
            .find(|(_, e)| {
                let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
                let at = |p: DVec3| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9;
                at(a) && at(b)
            })
            .map(|(id, _)| id)
            .unwrap()
    }

    #[test]
    fn knife_edges_are_not_flat() {
        // Konvexe Schneide (Kantenwinkel etwa 0,06°) an der Spitze eines schmalen Keils.
        let wedge = prism(&[(0.0, 0.0), (10.0, 0.0), (10.0, 0.01)]);
        let e = vertical(&wedge, 0.0, 0.0);
        let sides = edge_sides(&wedge, e, None).unwrap();
        assert!(matches!(
            edge_angle(&wedge, e, &sides),
            Err(BlendError::NearlyTangent { angle_deg }) if angle_deg < 1.0
        ));
        assert!(!is_flat(&wedge, e));
        // Konkave Schneide (Kantenwinkel etwa 359,9°) am Grund eines schmalen Schlitzes.
        let slit = prism(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (5.01, 10.0),
            (5.0, 2.0),
            (4.99, 10.0),
            (0.0, 10.0),
        ]);
        let e = vertical(&slit, 5.0, 2.0);
        let sides = edge_sides(&slit, e, None).unwrap();
        assert!(matches!(
            edge_angle(&slit, e, &sides),
            Err(BlendError::NearlyTangent { angle_deg }) if angle_deg > 359.0
        ));
        assert!(!is_flat(&slit, e));
        // Glatter Übergang: Trennkante zweier Stücke derselben Ebene (Wand mit Zwischenpunkt).
        let split = prism(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
        ]);
        assert!(is_flat(&split, vertical(&split, 5.0, 0.0)));
        // Echte Kante.
        assert!(!is_flat(&split, vertical(&split, 10.0, 0.0)));
    }
}
