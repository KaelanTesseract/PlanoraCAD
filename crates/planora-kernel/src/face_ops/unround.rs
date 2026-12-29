//! Freiformrundungen erkennen und entfernen (T-C15): Rund um eine gekippte Bohrung oder über eine
//! gekippte Eckrundung hinweg ist eine Rundung oder Fase weder Torus noch Kegel. Die Hülle kann ihr
//! Maß nicht auf null laufen lassen; ihre scharfe Kante folgt hier unmittelbar aus den beiden
//! Stützflächen.
//!
//! Das Ergebnis ist ein Vorschlag: [`Sharp`](super::reblend::Sharp) nimmt ihn nur, wenn erneutes
//! Runden den alten Körper ergibt.

use super::hull::seg_through;
use super::motion::same_place;
use crate::boolean::exact_curves;
use crate::boolean::sew::without_unused;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, HalfEdge, Loop, Solid, Vertex, edge_uses};
use planora_math::{DVec3, Tolerance};

/// Quer liegen die Berührkurven einer Freiformrundung an den Rändern ihres Parameterbereichs.
const AT_RIM: f64 = 1e-3;
/// Querlinien, an denen das Maß geprüft wird (Anteil der Länge).
const PROBES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
/// So genau (mm) hält eine genäherte Rundung ihr Maß.
const SAME_MEASURE: f64 = 2e-5;
/// Eingegebene Maße liegen fast immer auf diesem Raster (mm); die Messung an der genäherten Fläche
/// trifft es nur ungefähr.
const GRID: f64 = 1e-4;

/// Eine Freiformfläche aus einem Rundungs- oder Fasenschritt.
#[derive(Clone, Debug)]
pub(super) struct Skin {
    pub supports: [Id<Face>; 2],
    pub chamfer: bool,
    /// Gegenüberliegende Randpunkte an den Querlinien [`PROBES`].
    contacts: Vec<[DVec3; 2]>,
}

/// Punkt auf einer Kante beim Anteil `f`.
fn at(e: &Edge, f: f64) -> DVec3 {
    e.curve.point(e.t0 + f * (e.t1 - e.t0))
}

/// Die Freiformrundungen des Körpers, je Fläche. `None`, wenn er andere Freiformflächen hat.
pub(super) fn skins(solid: &Solid) -> Option<Vec<Option<Skin>>> {
    let uses = edge_uses(solid);
    let one = |(id, f): (Id<Face>, &Face)| match &f.surface {
        Surface::Nurbs(_) => skin(solid, &uses, id, f).map(Some),
        _ => Some(None),
    };
    solid.faces.iter().map(one).collect()
}

/// Nachbar an einer Seite, Länge und Kennung der längsten gemeinsamen Kante.
type Beside = (Id<Face>, f64, Id<Edge>);

fn skin(
    solid: &Solid,
    uses: &[Vec<crate::topology::EdgeUse>],
    id: Id<Face>,
    f: &Face,
) -> Option<Skin> {
    let Surface::Nurbs(shape) = &f.surface else {
        return None;
    };
    let role = &f.tag.as_ref()?.role;
    let chamfer = role.starts_with("Fase ");
    if !chamfer && !role.starts_with("Rundung ") {
        return None;
    }
    let (_, (v0, v1)) = shape.surface().domain();
    let mut beside: [Vec<Beside>; 2] = [Vec::new(), Vec::new()];
    for (i, u) in uses.iter().enumerate() {
        let other = match u[..] {
            [(a, ..), (b, ..)] if a == id && b != id => b,
            [(a, ..), (b, ..)] if b == id && a != id => a,
            _ => continue,
        };
        let edge = solid.edges.nth(i);
        let e = &solid.edges[edge];
        let across = [0.25, 0.5, 0.75].map(|x| {
            let (_, v) = f.surface.project(at(e, x));
            (v - v0) / (v1 - v0)
        });
        let side = if across.iter().all(|v| v.abs() <= AT_RIM) {
            0
        } else if across.iter().all(|v| (v - 1.0).abs() <= AT_RIM) {
            1
        } else {
            continue;
        };
        let len = at(e, 0.0).distance(at(e, 0.5)) + at(e, 0.5).distance(at(e, 1.0));
        match beside[side].iter_mut().find(|(g, ..)| *g == other) {
            Some(b) if len > b.1 => (b.1, b.2) = (len, edge),
            Some(_) => {}
            None => beside[side].push((other, len, edge)),
        }
    }
    let long = |s: &[Beside]| s.iter().max_by(|x, y| x.1.total_cmp(&y.1)).copied();
    let (a, b) = (long(&beside[0])?, long(&beside[1])?);
    let contacts = PROBES
        .iter()
        .map(|x| {
            let (u, _) = f.surface.project(at(&solid.edges[a.2], *x));
            [f.surface.point(u, v0), f.surface.point(u, v1)]
        })
        .collect();
    (a.0 != b.0).then_some(Skin {
        supports: [a.0, b.0],
        chamfer,
        contacts,
    })
}

impl Skin {
    /// Radius oder Schenkellänge; `edge` ist die scharfe Kante. `None`: Das Maß ist nicht überall
    /// gleich (veränderliche Rundung, ungleiche Schenkel).
    pub(super) fn size(&self, solid: &Solid, edge: &Edge) -> Option<f64> {
        let sizes: Vec<f64> = if self.chamfer {
            let gap = |p: &DVec3| foot(&edge.curve, *p).distance(*p);
            // Nahe den Enden kann die nächste Kante eine andere sein.
            let inner = &self.contacts[1..PROBES.len() - 1];
            inner.iter().flatten().map(gap).collect()
        } else {
            // Von beiden Berührpunkten führt der Radius längs der Normale zur selben Kugelmitte.
            let normal = |f: Id<Face>, p: DVec3| {
                let f = &solid.faces[f];
                let (u, v) = f.surface.project(p);
                f.surface.normal(u, v) * if f.same_sense { 1.0 } else { -1.0 }
            };
            let [a, b] = self.supports;
            self.contacts
                .iter()
                .map(|[p, q]| p.distance(*q) / normal(a, *p).distance(normal(b, *q)))
                .collect()
        };
        let mean = sizes.iter().sum::<f64>() / sizes.len() as f64;
        if !mean.is_finite() || sizes.iter().any(|s| (s - mean).abs() > SAME_MEASURE) {
            return None;
        }
        let even = (mean / GRID).round() * GRID;
        Some(if (even - mean).abs() <= SAME_MEASURE {
            even
        } else {
            mean
        })
    }
}

/// Was aus einer Kante wird.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fate {
    Stays,
    /// Berührkurve der Rundung: fällt mit der gegenüberliegenden zur scharfen Kante zusammen.
    Contact(Id<Face>),
    /// Querkante: schrumpft auf eine Ecke.
    Shrinks,
}

/// Newton-Schritte bis zum Schnitt mehrerer Flächen.
const STEPS: usize = 30;

/// Der nächste Punkt der Kurve. Bei Ellipsen ist die Projektion nur ein Startwert.
fn foot(c: &Curve, p: DVec3) -> DVec3 {
    let mut t = c.project(p);
    for _ in 0..4 * STEPS {
        let d = c.tangent(t);
        t += (p - c.point(t)).dot(d) / d.length_squared();
    }
    c.point(t)
}

/// Punkt auf beiden Flächen nahe `p`.
fn onto(mut p: DVec3, a: &Surface, b: &Surface, tol: &Tolerance) -> Option<DVec3> {
    for _ in 0..STEPS {
        let normal = |s: &Surface| {
            let (u, v) = s.project(p);
            s.normal(u, v)
        };
        let (n, m) = (normal(a), normal(b));
        let (x, y, c) = (a.implicit(p), b.implicit(p), n.dot(m));
        let det = 1.0 - c * c;
        if det.is_nan() || det <= 1e-9 {
            return None;
        }
        p -= n * ((x - c * y) / det) + m * ((y - c * x) / det);
    }
    (a.implicit(p).abs().max(b.implicit(p).abs()) <= tol.linear).then_some(p)
}

/// Wo die Kurve bei `t` auf die Fläche trifft.
fn pierce(c: &Curve, mut t: f64, s: &Surface) -> Option<f64> {
    for _ in 0..STEPS {
        let p = c.point(t);
        let (u, v) = s.project(p);
        let slope = s.normal(u, v).dot(c.tangent(t));
        if slope.is_nan() || slope.abs() <= 1e-9 {
            return None;
        }
        t -= s.implicit(p) / slope;
    }
    Some(t)
}

/// Der Körper ohne die Flächen `gone` (mit ihren beiden Stützflächen): Die Stützflächen laufen
/// weiter, bis sie sich treffen. Dazu die neue Kante je entfernter Fläche. `None`: Das geht nicht.
#[allow(clippy::type_complexity)]
pub(super) fn unround(
    solid: &Solid,
    gone: &[(Id<Face>, [Id<Face>; 2])],
    tol: &Tolerance,
) -> Option<(Solid, Vec<Edge>)> {
    let supports = |f: Id<Face>| gone.iter().find(|(g, _)| *g == f).map(|(_, s)| *s);
    let uses = edge_uses(solid);
    let fates: Vec<Fate> = uses
        .iter()
        .map(|u| {
            let (mut own, mut other) = (Vec::new(), None);
            for (f, ..) in u {
                match supports(*f) {
                    Some(s) => own.push((*f, s)),
                    None => other = Some(*f),
                }
            }
            match (&own[..], other) {
                ([], _) => Fate::Stays,
                ([(f, s)], Some(g)) if s.contains(&g) => Fate::Contact(*f),
                _ => Fate::Shrinks,
            }
        })
        .collect();

    // Ecken, die zusammenfallen, tragen dieselbe Nummer.
    let mut group: Vec<usize> = (0..solid.vertices.len()).collect();
    let mut meets = vec![false; group.len()];
    for ((_, e), fate) in solid.edges.iter().zip(&fates) {
        if *fate == Fate::Shrinks {
            let (a, b) = (group[e.start.index()], group[e.end.index()]);
            group.iter_mut().filter(|g| **g == b).for_each(|g| *g = a);
            meets[e.start.index()] = true;
            meets[e.end.index()] = true;
        }
    }
    if !free_rings(solid, &uses, &fates, &group, &mut meets) {
        return None;
    }
    let ends = |v: Id<Vertex>| meets[v.index()];

    let mut out = Solid::default();
    let mut corner: Vec<Option<Id<Vertex>>> = vec![None; group.len()];
    for (v, old) in solid.vertices.iter() {
        let g = group[v.index()];
        if corner[g].is_none() {
            let moved = (0..group.len()).any(|i| group[i] == g && meets[i]);
            let p = if moved {
                sharp_corner(
                    solid,
                    &uses,
                    &fates,
                    &supports,
                    &|w| group[w.index()] == g,
                    tol,
                )?
            } else {
                old.point
            };
            corner[g] = Some(out.vertices.push(Vertex { point: p }));
        }
        corner[v.index()] = corner[g];
    }
    let corner: Vec<Id<Vertex>> = corner.into_iter().collect::<Option<_>>()?;

    // Die bleibenden Kanten reichen bis zu den neuen Ecken.
    let mut kept: Vec<Option<Id<Edge>>> = vec![None; solid.edges.len()];
    for (id, e) in solid.edges.iter() {
        if fates[id.index()] != Fate::Stays {
            continue;
        }
        let stop = |v: Id<Vertex>, t: f64| {
            if !ends(v) {
                return Some(t);
            }
            let p = out.vertices[corner[v.index()]].point;
            let mut s = e.curve.project(p);
            if let Some(w) = e.curve.period() {
                s += w * ((t - s) / w).round();
            }
            (e.curve.point(s).distance(p) <= 10.0 * tol.linear).then_some(s)
        };
        let (t0, t1) = (stop(e.start, e.t0)?, stop(e.end, e.t1)?);
        if (t1 - t0) * (e.t1 - e.t0) <= 0.0 && !e.is_point() {
            return None;
        }
        kept[id.index()] = Some(out.edges.push(Edge {
            curve: e.curve.clone(),
            t0,
            t1,
            start: corner[e.start.index()],
            end: corner[e.end.index()],
        }));
    }

    // Je entfernter Fläche eine neue Kante in der Richtung, in der die gemerkte Stützfläche läuft.
    let mut fresh: Vec<(Id<Edge>, Id<Face>)> = Vec::new();
    for (f, [a, b]) in gone {
        let tip = |h: &HalfEdge, first: bool| {
            let e = &solid.edges[h.edge];
            if h.forward == first { e.start } else { e.end }
        };
        let (along, run) = [a, b].into_iter().find_map(|side| {
            let mut all = runs(solid, *side, &fates, &ends).into_iter();
            let run = all.find(|r| r.contact == Some(*f))?.half_edges;
            ends(tip(run.first()?, true)).then_some((*side, run))
        })?;
        let (start, end) = (tip(run.first()?, true), tip(run.last()?, false));
        let (start, end) = (corner[start.index()], corner[end.index()]);
        let (s, t) = (&solid.faces[*a].surface, &solid.faces[*b].surface);
        let mut points = vec![out.vertices[start].point];
        for h in &run {
            let e = &solid.edges[h.edge];
            for x in [0.2, 0.4, 0.6, 0.8] {
                let p = at(e, if h.forward { x } else { 1.0 - x });
                points.push(onto(p, s, t, tol)?);
            }
        }
        points.push(out.vertices[end].point);
        let through = |c: &Curve| {
            let off = |p: &DVec3| c.point(c.project(*p)).distance(*p);
            points.iter().all(|p| off(p) <= 10.0 * tol.linear)
        };
        let curve = exact_curves(s, t, tol).into_iter().find(through)?;
        let segs = seg_through(curve, &points, start == end);
        let [seg] = &segs[..] else { return None };
        let edge = Edge {
            curve: seg.curve.clone(),
            t0: seg.t0,
            t1: seg.t1,
            start,
            end,
        };
        fresh.push((out.edges.push(edge), along));
    }

    for (id, f) in solid.faces.iter() {
        if supports(id).is_some() {
            continue;
        }
        let mut around = |lp: &Loop| -> Option<Loop> {
            let mut half_edges = Vec::new();
            for run in split(solid, lp, &fates, &ends) {
                match run.contact {
                    Some(g) => {
                        let i = gone.iter().position(|(h, _)| *h == g)?;
                        half_edges.push(HalfEdge {
                            edge: fresh[i].0,
                            forward: fresh[i].1 == id,
                        });
                    }
                    None => half_edges.extend(run.half_edges.iter().filter_map(|h| {
                        Some(HalfEdge {
                            edge: kept[h.edge.index()]?,
                            forward: h.forward,
                        })
                    })),
                }
            }
            (!half_edges.is_empty()).then_some(Loop { half_edges })
        };
        let face = Face {
            outer: around(&f.outer)?,
            inner: f.inner.iter().map(&mut around).collect::<Option<_>>()?,
            ..f.clone()
        };
        out.faces.push(face);
    }
    let faces = out.faces.iter().map(|(id, _)| id).collect();
    out.shells = match solid.shells.len() {
        1 => vec![crate::topology::Shell { faces }],
        _ => return None,
    };
    let edges = fresh.iter().map(|(e, _)| out.edges[*e].clone()).collect();
    Some((without_unused(&out), edges))
}

/// Eine Rundung ringsum darf ihre Naht an anderer Stelle haben als ihre Stützfläche. Der scharfe
/// Ring beginnt dann an der Naht der Stützfläche, und die eigene fällt ersatzlos weg. `false`: Eine
/// andere Kante endet mitten an einer Rundung.
fn free_rings(
    solid: &Solid,
    uses: &[Vec<crate::topology::EdgeUse>],
    fates: &[Fate],
    group: &[usize],
    meets: &mut [bool],
) -> bool {
    let mut stays = vec![false; meets.len()];
    // Je Ecke die entfernte Fläche, deren Rand sie trägt.
    let mut rim: Vec<Option<Id<Face>>> = vec![None; meets.len()];
    for ((_, e), fate) in solid.edges.iter().zip(fates) {
        for v in [e.start, e.end] {
            match fate {
                Fate::Stays => stays[v.index()] = true,
                Fate::Contact(f) => rim[v.index()] = Some(*f),
                Fate::Shrinks => {}
            }
        }
    }
    for v in 0..meets.len() {
        let Some(f) = rim[v].filter(|_| stays[v] && !meets[v]) else {
            continue;
        };
        // Alle Ecken dieser Fläche außer `v`: Sie müssen zur eigenen Naht gehören.
        let own: Vec<usize> = solid
            .edges
            .iter()
            .zip(uses)
            .filter(|(_, u)| u.iter().any(|(g, ..)| *g == f))
            .flat_map(|((_, e), _)| [e.start.index(), e.end.index()])
            .filter(|w| *w != v)
            .collect();
        let Some(seam) = own.iter().find(|w| meets[**w]).map(|w| group[*w]) else {
            return false;
        };
        let mut all = (0..meets.len()).filter(|w| group[*w] == seam);
        if own.iter().any(|w| group[*w] != seam) || all.any(|w| stays[w]) {
            return false;
        }
        (0..meets.len())
            .filter(|w| group[*w] == seam)
            .for_each(|w| meets[w] = false);
        meets[v] = true;
    }
    true
}

/// Aufeinanderfolgende Halbkanten einer Schleife: die Berührkurve einer entfernten Fläche oder
/// anderes.
struct Run {
    contact: Option<Id<Face>>,
    half_edges: Vec<HalfEdge>,
}

fn runs(solid: &Solid, f: Id<Face>, fates: &[Fate], ends: &dyn Fn(Id<Vertex>) -> bool) -> Vec<Run> {
    let f = &solid.faces[f];
    std::iter::once(&f.outer)
        .chain(&f.inner)
        .flat_map(|lp| split(solid, lp, fates, ends))
        .collect()
}

fn split(solid: &Solid, lp: &Loop, fates: &[Fate], ends: &dyn Fn(Id<Vertex>) -> bool) -> Vec<Run> {
    let contact = |h: &HalfEdge| match fates[h.edge.index()] {
        Fate::Contact(f) => Some(f),
        _ => None,
    };
    let start = |h: &HalfEdge| {
        let e = &solid.edges[h.edge];
        if h.forward { e.start } else { e.end }
    };
    let list = &lp.half_edges;
    let n = list.len();
    let begins =
        |i: usize| contact(&list[i]) != contact(&list[(i + n - 1) % n]) || ends(start(&list[i]));
    // Nicht mitten in einer Berührkurve anfangen.
    let first = (0..n).find(|i| begins(*i)).unwrap_or(0);
    let mut out: Vec<Run> = Vec::new();
    for k in 0..n {
        let i = (first + k) % n;
        if k == 0 || begins(i) {
            out.push(Run {
                contact: contact(&list[i]),
                half_edges: Vec::new(),
            });
        }
        out.last_mut()
            .expect("eben angefangen")
            .half_edges
            .push(list[i]);
    }
    out
}

/// Der Punkt, an dem sich die bleibenden Flächen um eine zusammenfallende Eckengruppe treffen.
fn sharp_corner(
    solid: &Solid,
    uses: &[Vec<crate::topology::EdgeUse>],
    fates: &[Fate],
    supports: &dyn Fn(Id<Face>) -> Option<[Id<Face>; 2]>,
    own: &dyn Fn(Id<Vertex>) -> bool,
    tol: &Tolerance,
) -> Option<DVec3> {
    let mut around: Vec<Id<Face>> = Vec::new();
    let mut going: Vec<(Id<Edge>, f64)> = Vec::new();
    let mut any = None;
    for (id, e) in solid.edges.iter() {
        let (a, b) = (own(e.start), own(e.end));
        if !a && !b {
            continue;
        }
        any = Some(solid.vertices[if a { e.start } else { e.end }].point);
        match fates[id.index()] {
            Fate::Stays => {
                around.extend(uses[id.index()].iter().map(|(f, ..)| *f));
                going.push((id, if a { e.t0 } else { e.t1 }));
            }
            Fate::Contact(gone) => around.extend(supports(gone).into_iter().flatten()),
            Fate::Shrinks => {}
        }
    }
    around.sort_by_key(|f| f.index());
    around.dedup();
    let surface = |f: &Id<Face>| &solid.faces[*f].surface;
    // Zwei Stücke derselben Fläche schneiden sich nicht.
    let mut kinds: Vec<&Surface> = Vec::new();
    for s in around.iter().map(surface) {
        if !kinds
            .iter()
            .any(|k| std::mem::discriminant(*k) == std::mem::discriminant(s) && same_place(k, s))
        {
            kinds.push(s);
        }
    }
    let fits = |p: &DVec3| {
        kinds
            .iter()
            .all(|s| s.implicit(*p).abs() <= 10.0 * tol.linear)
    };
    for (id, t) in &going {
        let e = &solid.edges[*id];
        for f in &around {
            if uses[id.index()].iter().any(|(g, ..)| g == f) {
                continue;
            }
            let p = pierce(&e.curve, *t, surface(f)).map(|t| e.curve.point(t));
            if let Some(p) = p.filter(|p| fits(p)) {
                return Some(p);
            }
        }
    }
    match kinds[..] {
        [a, b] if going.is_empty() => onto(any?, a, b, tol),
        _ => None,
    }
}
