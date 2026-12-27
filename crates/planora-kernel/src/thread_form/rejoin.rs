//! Fügt Flächen wieder zusammen, die erst das Trennen und Vereinigen eines Körpers geteilt hat.
//!
//! [`merge_same_faces`](crate::face_merge::merge_same_faces) kennt zwischen runden Flächen nur
//! Mantellinien. Hier stammen beide Stücke aus derselben Fläche; deshalb darf die Trennkante
//! beliebig verlaufen, und Träger und Parameterbereich bleiben die der ganzen Fläche.

use super::extent::is_kept;
use crate::boolean::sew::{merge_collinear_at, without_unused};
use crate::face_merge::merge_cocircular_at;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::topology::{
    Edge, EdgeUse, Face, HalfEdge, Loop, Solid, UnionFind, Vertex, connected_shells, edge_uses,
};
use planora_math::{DVec3, Frame, PI, TAU, Tolerance};
use std::collections::{HashMap, HashSet, VecDeque};

/// Schritte je Kante beim Flächeninhalt einer Schleife im Parameterraum.
const AREA_STEPS: u32 = 16;

/// Schritte je Kante bei der Suche nach Rändern, die eine verlängerte Naht kreuzt.
const CROSS_STEPS: u32 = 64;
/// So nah (mm) liegt ein Punkt auf der Achse oder der Naht.
const NEAR: f64 = 1e-6;

/// Kante auf einem Weg mit der Ecke, von der er kommt.
type Step = (Id<Edge>, Id<Vertex>);
/// Kante zwischen zwei Flächen, die eine werden, mit ihren beiden Benutzungen.
type Seam = (Id<Edge>, [EdgeUse; 2]);

/// Vereinigt alle Flächen, für die `same_origin` zustimmt und die auf demselben Träger an einer
/// Kante aneinanderstoßen. Was sich nicht eindeutig zusammenfügen lässt, bleibt geteilt.
pub(super) fn rejoin(
    solid: Solid,
    tol: &Tolerance,
    same_origin: &dyn Fn(&Face, &Face) -> bool,
) -> Solid {
    let uses = edge_uses(&solid);
    let mut groups = UnionFind::new(solid.faces.len());
    let mut between: Vec<Seam> = Vec::new();
    for ((id, edge), used) in solid.edges.iter().zip(&uses) {
        let [a, b] = used[..] else { continue };
        let (fa, fb) = (&solid.faces[a.0], &solid.faces[b.0]);
        if a.0 != b.0 && !edge.is_point() && same_origin(fa, fb) && same_carrier(fa, fb, tol) {
            groups.union(a.0.index(), b.0.index());
            between.push((id, [a, b]));
        }
    }
    if between.is_empty() {
        return solid;
    }
    let mut shared: HashMap<usize, Vec<Seam>> = HashMap::new();
    for entry in between {
        let group = groups.find(entry.1[0].0.index());
        shared.entry(group).or_default().push(entry);
    }
    let mut out = solid.clone();
    let mut dropped: HashSet<Id<Face>> = HashSet::new();
    let mut ends: Vec<Id<Vertex>> = Vec::new();
    for (group, shared) in shared {
        let members: Vec<Id<Face>> = solid
            .faces
            .iter()
            .map(|(id, _)| id)
            .filter(|id| groups.find(id.index()) == group)
            .collect();
        let Some(Joined { face, seam }) = joined(&solid, &members, &shared) else {
            continue;
        };
        // Das Zusammenfügen darf das Volumen nicht ändern.
        if !is_kept(&solid, &members, &face, seam.as_ref()) {
            continue;
        }
        if let Some((id, edge)) = seam {
            out.edges[id] = edge;
        }
        out.faces[members[0]] = face;
        dropped.extend(&members[1..]);
        let edges = shared.iter().map(|(id, _)| &solid.edges[*id]);
        ends.extend(edges.flat_map(|e| [e.start, e.end]));
    }
    let faces = std::mem::take(&mut out.faces);
    for (_, face) in faces.iter().filter(|(id, _)| !dropped.contains(id)) {
        out.add_face(face.clone());
    }
    ends.sort_by_key(|v| v.index());
    ends.dedup();
    for v in ends {
        merge_collinear_at(&mut out, v);
        merge_cocircular_at(&mut out, v, tol);
    }
    let mut out = without_unused(&out);
    out.shells = connected_shells(&out);
    out
}

/// Derselbe Träger mit demselben Rahmen, damit auch der Parameterbereich passt.
pub(super) fn same_carrier(a: &Face, b: &Face, tol: &Tolerance) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= tol.linear;
    let same_frame = |a: &Frame, b: &Frame| {
        a.origin.distance(b.origin) <= tol.linear
            && [(a.x, b.x), (a.y, b.y), (a.z, b.z)]
                .iter()
                .all(|(p, q)| p.distance(*q) <= tol.angular)
    };
    let same_surface = match (&a.surface, &b.surface) {
        (Surface::Plane { frame: p }, Surface::Plane { frame: q }) => {
            let apart = p.to_local(q.origin).z.abs();
            // Schleifen ebener Flächen hängen nicht am Rahmen.
            return a.same_sense == b.same_sense
                && p.z.distance(q.z) <= tol.angular
                && apart <= tol.linear;
        }
        (
            Surface::Cylinder {
                frame: p,
                radius: r,
            },
            Surface::Cylinder {
                frame: q,
                radius: s,
            },
        ) => near(*r, *s) && same_frame(p, q),
        (
            Surface::Cone {
                frame: p,
                radius: r,
                slope: m,
            },
            Surface::Cone {
                frame: q,
                radius: s,
                slope: n,
            },
        ) => near(*r, *s) && near(*m, *n) && same_frame(p, q),
        (
            Surface::Torus {
                frame: p,
                major: r,
                minor: m,
            },
            Surface::Torus {
                frame: q,
                major: s,
                minor: n,
            },
        ) => near(*r, *s) && near(*m, *n) && same_frame(p, q),
        (
            Surface::Sphere {
                frame: p,
                radius: r,
            },
            Surface::Sphere {
                frame: q,
                radius: s,
            },
        ) => near(*r, *s) && same_frame(p, q),
        _ => false,
    };
    same_surface && a.same_sense == b.same_sense
}

/// Zusammengefügte Fläche; dazu die Naht, wenn sie dafür länger wird.
struct Joined {
    face: Face,
    seam: Option<(Id<Edge>, Edge)>,
}

/// Eine Fläche aus `members` ohne die gemeinsamen Kanten. Läuft sie um den ganzen Träger, bleiben
/// einige davon als Naht. `None`, wenn keine eindeutige äußere Schleife entsteht.
fn joined(solid: &Solid, members: &[Id<Face>], shared: &[Seam]) -> Option<Joined> {
    let surface = &solid.faces[members[0]].surface;
    let mut loops = loops_without(solid, members, shared)?;
    let mut seam = None;
    if let Some(i) = loops.iter().position(is_loose_seam) {
        // Das Stück ohne Spitze oder Pol hatte keine Naht. Sie läuft bis zum Rand weiter.
        let loose = loops.swap_remove(i);
        seam = Some(extend_seam(solid, surface, &loose, &mut loops)?);
    }
    if loops.iter().any(is_loose_seam) {
        return None;
    }
    let whole = |face: Face| Joined { face, seam };
    if matches!(surface, Surface::Sphere { .. })
        && let Some(outer) = sphere_outer(&loops)
    {
        return Some(whole(Face {
            outer: loops.remove(outer),
            inner: loops,
            patch: whole_patch(solid, members),
            ..solid.faces[members[0]].clone()
        }));
    }
    let around: Vec<&Loop> = loops
        .iter()
        .filter(|lp| area(solid, surface, lp).is_none())
        .collect();
    match around[..] {
        [] => face_of(solid, members, loops).map(whole),
        // Kegel bis zur Spitze: Sein Rand läuft rundum, die Naht zur Spitze gehört dazu.
        [only] => {
            let tip = |id: &&Id<Face>| {
                let face = &solid.faces[**id];
                matches!(face.surface, Surface::Cone { .. })
                    && area(solid, surface, &face.outer).is_none()
            };
            let tip = *members.iter().find(tip)?;
            let inner = loops.iter().filter(|lp| !std::ptr::eq(*lp, only));
            Some(whole(Face {
                inner: inner.cloned().collect(),
                outer: only.clone(),
                patch: whole_patch(solid, members),
                ..solid.faces[tip].clone()
            }))
        }
        [a, b] => {
            let seam = path(solid, a, b, shared)?;
            let rest: Vec<Seam> = shared
                .iter()
                .filter(|(edge, _)| !seam.contains(edge))
                .copied()
                .collect();
            face_of(solid, members, loops_without(solid, members, &rest)?).map(whole)
        }
        _ => None,
    }
}

/// Besteht der Rand nur aus einer Naht, die nirgends an einen anderen Rand stößt?
fn is_loose_seam(lp: &Loop) -> bool {
    let twice = |he: &HalfEdge| lp.half_edges.iter().filter(|o| o.edge == he.edge).count() == 2;
    lp.half_edges.iter().all(twice)
}

/// Verlängert die lose Naht `loose` der Fläche `surface` auf ihrer Kurve bis zur nächsten Ecke eines
/// der Ränder `loops` und fügt sie dort ein. Gibt die längere Kante zurück; `None`, wenn das nicht
/// eindeutig geht.
fn extend_seam(
    solid: &Solid,
    surface: &Surface,
    loose: &Loop,
    loops: &mut [Loop],
) -> Option<(Id<Edge>, Edge)> {
    let [first, second] = loose.half_edges[..] else {
        return None;
    };
    let edge = &solid.edges[first.edge];
    let axis = surface.frame();
    let off_axis = |p: DVec3| axis.to_local(p).truncate().length();
    // Am anderen Ende liegt die Spitze oder der Pol.
    let at_end = off_axis(edge.curve.point(edge.t1)) > off_axis(edge.curve.point(edge.t0));
    let (tip, from) = if at_end {
        (edge.t0, edge.t1)
    } else {
        (edge.t1, edge.t0)
    };
    if off_axis(edge.curve.point(tip)) > NEAR {
        return None;
    }
    let sign = if at_end { 1.0 } else { -1.0 };
    // Wie weit liegt `p` auf der Kurve hinter dem freien Ende?
    let ahead = |p: DVec3| match &edge.curve {
        Curve::Circle { frame, .. } => {
            let q = frame.to_local(p);
            Some((sign * (q.y.atan2(q.x) - from)).rem_euclid(TAU))
        }
        Curve::Line { origin, dir } => {
            Some(sign * ((p - *origin).dot(*dir) / dir.length_squared() - from))
        }
        _ => None,
    };
    // Hinter dem anderen Pol liefe sie auf der Rückseite weiter.
    let limit = match &edge.curve {
        Curve::Circle { .. } => PI - (edge.t1 - edge.t0).abs() + 1e-9,
        _ => f64::INFINITY,
    };
    let mut found: Option<(f64, usize, usize)> = None;
    for (l, lp) in loops.iter().enumerate() {
        for (h, he) in lp.half_edges.iter().enumerate() {
            let p = solid.vertices[solid.half_edge_start(*he)].point;
            let far = ahead(p)?;
            let on_curve = edge.curve.point(from + sign * far).distance(p) <= NEAR;
            if on_curve && far > 1e-9 && far <= limit && found.is_none_or(|f| far < f.0) {
                found = Some((far, l, h));
            }
        }
    }
    let (far, l, h) = found?;
    // Unterwegs darf sie keinen Rand kreuzen. Sie liegt in der Ebene durch die Achse.
    let start = axis
        .to_local(edge.curve.point(from))
        .truncate()
        .normalize_or_zero();
    let crosses = |e: &Edge| {
        let at = |i: u32| {
            let t = e.t0 + (e.t1 - e.t0) * f64::from(i) / f64::from(CROSS_STEPS);
            let p = e.curve.point(t);
            (p, start.perp_dot(axis.to_local(p).truncate()))
        };
        (0..CROSS_STEPS).any(|i| {
            let ((p, a), (q, b)) = (at(i), at(i + 1));
            // Beginnt die Kante auf der Ebene, zählt die Ecke oben.
            if a * b >= 0.0 || a.abs() <= NEAR || b.abs() <= NEAR {
                return false;
            }
            let p = p.lerp(q, a / (a - b));
            start.dot(axis.to_local(p).truncate()) > 0.0
                && ahead(p).is_none_or(|x| x > 0.0 && x < far)
        })
    };
    let mut rims = loops.iter().flat_map(|lp| &lp.half_edges);
    if rims.any(|he| crosses(&solid.edges[he.edge])) {
        return None;
    }
    let corner = solid.half_edge_start(loops[l].half_edges[h]);
    let mut longer = edge.clone();
    if at_end {
        (longer.t1, longer.end) = (from + far, corner);
    } else {
        (longer.t0, longer.start) = (from - far, corner);
    }
    // Vom Rand zur Spitze und zurück.
    let (there, back) = if first.forward != at_end {
        (first, second)
    } else {
        (second, first)
    };
    loops[l].half_edges.splice(h..h, [there, back]);
    Some((first.edge, longer))
}

/// Der äußere Rand eines Kugelstücks: der einzige, oder der mit der Naht zum Pol. Am Pol springt der
/// Winkel, der Inhalt im Parameterraum taugt dort nicht.
fn sphere_outer(loops: &[Loop]) -> Option<usize> {
    let has_seam = |lp: &Loop| {
        let edges: HashSet<Id<Edge>> = lp.half_edges.iter().map(|he| he.edge).collect();
        edges.len() < lp.half_edges.len()
    };
    if loops.len() == 1 {
        return Some(0);
    }
    let mut seamed = (0..loops.len()).filter(|i| has_seam(&loops[*i]));
    seamed.next().filter(|_| seamed.next().is_none())
}

/// Kürzester Weg über die Kanten `shared` von der Schleife `a` zur Schleife `b`.
fn path(solid: &Solid, a: &Loop, b: &Loop, shared: &[Seam]) -> Option<Vec<Id<Edge>>> {
    let corners = |lp: &Loop| -> HashSet<Id<Vertex>> {
        let starts = lp.half_edges.iter().map(|he| solid.half_edge_start(*he));
        starts.collect()
    };
    let goal = corners(b);
    let mut starts: Vec<Id<Vertex>> = corners(a).into_iter().collect();
    starts.sort();
    let mut came: HashMap<Id<Vertex>, Option<Step>> = starts.iter().map(|v| (*v, None)).collect();
    let mut queue: VecDeque<Id<Vertex>> = starts.into();
    while let Some(v) = queue.pop_front() {
        if goal.contains(&v) {
            let mut found = Vec::new();
            let mut at = v;
            while let Some((edge, from)) = came[&at] {
                found.push(edge);
                at = from;
            }
            return Some(found);
        }
        for (id, _) in shared {
            let e = &solid.edges[*id];
            let next = match v {
                v if v == e.start => e.end,
                v if v == e.end => e.start,
                _ => continue,
            };
            came.entry(next).or_insert_with(|| {
                queue.push_back(next);
                Some((*id, v))
            });
        }
    }
    None
}

/// Die Ränder von `members`, wenn sie entlang der Kanten `shared` eine Fläche sind.
fn loops_without(solid: &Solid, members: &[Id<Face>], shared: &[Seam]) -> Option<Vec<Loop>> {
    let twin: HashMap<EdgeUse, EdgeUse> = shared
        .iter()
        .flat_map(|(_, [a, b])| [(*a, *b), (*b, *a)])
        .collect();
    let loop_of = |(face, at, _): EdgeUse| {
        let face = &solid.faces[face];
        if at == 0 {
            &face.outer
        } else {
            &face.inner[at - 1]
        }
    };
    // An einer gemeinsamen Kante geht es hinter ihrem Gegenstück weiter.
    let next = |mut at: EdgeUse| {
        loop {
            at.2 = (at.2 + 1) % loop_of(at).half_edges.len();
            match twin.get(&at) {
                Some(other) => at = *other,
                None => return at,
            }
        }
    };
    let mut loops: Vec<Loop> = Vec::new();
    let mut done: HashSet<EdgeUse> = HashSet::new();
    for &id in members {
        for l in 0..=solid.faces[id].inner.len() {
            for h in 0..loop_of((id, l, 0)).half_edges.len() {
                let start = (id, l, h);
                if twin.contains_key(&start) || done.contains(&start) {
                    continue;
                }
                let mut half_edges = Vec::new();
                let mut at = start;
                while done.insert(at) {
                    half_edges.push(loop_of(at).half_edges[at.2]);
                    at = next(at);
                }
                if at != start {
                    return None;
                }
                loops.push(Loop { half_edges });
            }
        }
    }
    Some(loops)
}

/// Parameterbereich, der die aller Flächen `members` umfasst. Nach dem Versetzen eines Stücks sind
/// sie verschieden groß.
fn whole_patch(solid: &Solid, members: &[Id<Face>]) -> Option<UvRect> {
    let surface = &solid.faces[members[0]].surface;
    let united = |[a0, a1]: [f64; 2], [b0, b1]: [f64; 2], period: Option<f64>| {
        let shift = period.map_or(0.0, |p| p * (0.5 * (a0 + a1 - b0 - b1) / p).round());
        let (lo, hi) = (a0.min(b0 + shift), a1.max(b1 + shift));
        match period {
            Some(p) if hi - lo >= p && a1 - a0 >= p - 1e-9 => (a0, a1),
            Some(p) if hi - lo >= p => (lo, lo + p),
            _ => (lo, hi),
        }
    };
    let patches = members.iter().map(|id| solid.faces[*id].patch);
    patches.reduce(|a, b| {
        let (a, b) = (a?, b?);
        let (u0, u1) = united([a.u0, a.u1], [b.u0, b.u1], surface.u_period());
        let (v0, v1) = united([a.v0, a.v1], [b.v0, b.v1], surface.v_period());
        Some(UvRect { u0, u1, v0, v1 })
    })?
}

/// Fläche wie `members[0]` mit diesen Schleifen; die mit dem Umlaufsinn seiner äußeren ist außen.
fn face_of(solid: &Solid, members: &[Id<Face>], mut loops: Vec<Loop>) -> Option<Face> {
    let like = &solid.faces[members[0]];
    let sign = area(solid, &like.surface, &like.outer)?.signum();
    let areas: Vec<f64> = loops
        .iter()
        .map(|lp| Some(sign * area(solid, &like.surface, lp)?))
        .collect::<Option<_>>()?;
    let largest = areas.iter().fold(0.0_f64, |m, a| m.max(a.abs()));
    if areas.iter().any(|a| a.abs() <= 1e-9 * largest) {
        return None;
    }
    let outer: Vec<usize> = (0..loops.len()).filter(|i| areas[*i] > 0.0).collect();
    let [outer] = outer[..] else { return None };
    let outer = loops.remove(outer);
    Some(Face {
        outer,
        inner: loops,
        patch: whole_patch(solid, members),
        ..like.clone()
    })
}

/// Inhalt der Schleife im Parameterraum, mit Vorzeichen; `None`, wenn sie um die Fläche läuft.
fn area(solid: &Solid, surface: &Surface, lp: &Loop) -> Option<f64> {
    let periods = [surface.u_period(), surface.v_period()];
    let unwrap = |x: f64, last: f64, period: Option<f64>| {
        period.map_or(x, |p| x + p * ((last - x) / p).round())
    };
    let mut points: Vec<(f64, f64)> = Vec::new();
    let steps = |he: &HalfEdge| {
        let e = &solid.edges[he.edge];
        let forward = he.forward;
        (0..=AREA_STEPS).map(move |i| {
            let k = f64::from(i) / f64::from(AREA_STEPS);
            let k = if forward { k } else { 1.0 - k };
            e.curve.point(e.t0 + (e.t1 - e.t0) * k)
        })
    };
    for p in lp.half_edges.iter().flat_map(steps) {
        let (u, v) = surface.project(p);
        let (last_u, last_v) = points.last().copied().unwrap_or((u, v));
        points.push((unwrap(u, last_u, periods[0]), unwrap(v, last_v, periods[1])));
    }
    let (first, last) = (points.first()?, points.last()?);
    let gap = (last.0 - first.0, last.1 - first.1);
    let around = [(gap.0, periods[0]), (gap.1, periods[1])]
        .iter()
        .any(|(gap, period)| period.is_some_and(|p| gap.abs() > 0.5 * p));
    if around {
        return None;
    }
    let turned = points.iter().zip(points.iter().cycle().skip(1));
    Some(turned.map(|(a, b)| 0.5 * (a.0 * b.1 - b.0 * a.1)).sum())
}
