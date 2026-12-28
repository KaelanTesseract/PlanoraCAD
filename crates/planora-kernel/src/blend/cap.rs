//! K3: Abschluss einer Rundung oder Fase an einer Ecke mit mehr als drei Flächen.
//!
//! Die Flächen um die Ecke werden der Reihe nach geordnet, von Fläche A zu Fläche B
//! ([`ring`]). Dann gibt es zwei Lagen:
//!
//! - **Konkav** (die Rundung füllt auf): Das Ende der Füllung liegt im Freien und setzt **eine**
//!   der Flächen fort ([`fill_end`]). Endet eine Berührkurve dort nicht auf einer vorhandenen
//!   Kante, entsteht von der Ecke bis zu ihr eine neue ([`CapLink`]). Beispiel: Zapfen über der
//!   Plattenkante; die Plattenseite wächst neben dem Zapfen ein Stück nach oben.
//! - **Konvex** (die Rundung trägt ab): Der Abschluss läuft über **alle** Flächen zwischen A und
//!   B, je Fläche ein Stück ([`cut_end`]).
//!
//! Dazu kommt hier der Schnitt der Rundungsfläche mit einer beliebigen Fläche, wo es keine
//! geschlossene Formel gibt ([`trace`], etwa Torus und schräge Ebene).

use super::analytic::EdgeGeom;
use super::build::{
    CapLink, CapOn, CapPiece, END_SEARCH_FACTOR, EndCut, ON_CURVE_FACTOR, cut_with, end_param,
    param_near, pick_arc,
};
use super::chain::leaving_direction;
use super::error::BlendError;
use super::topo::{NEAR_TANGENT_ANGLE, outward_normal, vertex_faces};
use crate::boolean::{
    Containment, CurveSurface, Seg, SurfaceIntersection, curve_surface_roots, face_geom,
    intersect_surfaces, point_in_face,
};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, HalfEdge, Solid, Vertex};
use planora_i18n::tr;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec3, Frame, Tolerance};
use std::sync::Arc;

/// Stützpunkte des gerechneten Schnitts ([`trace`]). Zwischen A und B läuft er höchstens über
/// einen halben Kreisbogen.
const TRACE_POINTS: usize = 96;
/// Fehlerschranke der Ausgleichskurve, als Anteil der Längentoleranz.
const TRACE_FIT: f64 = 0.1;
/// Schritte je Querlinie in [`cut_skin`].
const SKIN_STEPS: usize = 30;

/// Fläche in der Reihe um die Ecke.
struct RingFace {
    face: Id<Face>,
    /// Kanten an der Ecke zum Nachbarn auf der Seite von A bzw. B.
    toward: [Id<Edge>; 2],
    /// Läuft die Schleife der Fläche von der Kante auf der Seite von A in die Ecke hinein?
    a_incoming: bool,
}

/// Stelle, an der eine Schleife durch die Ecke geht: Fläche, Halbkante hinein und hinaus mit
/// ihrer Lage (Schleife, Stelle).
struct Pass {
    face: Id<Face>,
    into: (usize, usize, HalfEdge),
    out: (usize, usize, HalfEdge),
}

fn passes(solid: &Solid, v: Id<Vertex>) -> Vec<Pass> {
    let mut found = Vec::new();
    for face in vertex_faces(solid, v) {
        let f = &solid.faces[face];
        for (li, l) in std::iter::once(&f.outer).chain(&f.inner).enumerate() {
            let n = l.half_edges.len();
            for (j, &he) in l.half_edges.iter().enumerate() {
                if solid.half_edge_start(he) == v {
                    let i = (j + n - 1) % n;
                    found.push(Pass {
                        face,
                        into: (li, i, l.half_edges[i]),
                        out: (li, j, he),
                    });
                }
            }
        }
    }
    found
}

/// Flächen zwischen A und B der Reihe nach, dazu die Kanten von A und B an der Ecke neben dem
/// Zug. `None`, wenn die Ecke kein einfacher Fächer ist (Klemmecke, Eckenschleife).
fn ring(
    solid: &Solid,
    v: Id<Vertex>,
    rail: Id<Edge>,
    [a, b]: [Id<Face>; 2],
) -> Option<(Vec<RingFace>, [Id<Edge>; 2])> {
    let all = passes(solid, v);
    let mut at = all
        .iter()
        .position(|p| p.face == a && (p.into.2.edge == rail || p.out.2.edge == rail))?;
    let mut came = rail;
    let mut faces = Vec::new();
    let mut first = None;
    for _ in 0..all.len() {
        let p = &all[at];
        let (side, incoming) = if p.into.2.edge == came {
            (p.out, true)
        } else {
            (p.into, false)
        };
        let next = side.2.edge;
        if next == rail {
            // Wieder am Zug: Das ist B, `came` seine andere Kante. Alle Stellen müssen dran sein.
            let whole = p.face == b && faces.len() + 2 == all.len();
            return whole.then_some((faces, [first?, came]));
        }
        if first.is_none() {
            first = Some(next);
        } else {
            faces.push(RingFace {
                face: p.face,
                toward: [came, next],
                a_incoming: incoming,
            });
        }
        // Die andere Verwendung derselben Kante an dieser Ecke.
        let here = (p.face, side.0, side.1);
        at = all.iter().position(|q| {
            [q.into, q.out]
                .iter()
                .any(|s| s.2.edge == next && (q.face, s.0, s.1) != here)
        })?;
        came = next;
    }
    None
}

fn edge_seg(solid: &Solid, e: Id<Edge>) -> Seg {
    let e = &solid.edges[e];
    Seg::new(e.curve.clone(), e.t0, e.t1)
}

/// Bahn eines Punkts der Rundungsfläche längs des Zugs: Gerade bei geraden Kanten, sonst Kreis
/// um dieselbe Achse. `None` für andere Berührkurven.
fn rail_curve(g: &EdgeGeom, p: DVec3) -> Option<Curve> {
    match &g.contact_a {
        Curve::Line { dir, .. } => Some(Curve::Line {
            origin: p,
            dir: *dir,
        }),
        Curve::Circle { frame, .. } => {
            let axis = frame.origin + frame.z * (p - frame.origin).dot(frame.z);
            let radius = p.distance(axis);
            let x = (p - axis).normalize_or_zero();
            (radius > 0.0).then(|| Curve::Circle {
                frame: Frame {
                    origin: axis,
                    x,
                    y: frame.z.cross(x),
                    z: frame.z,
                },
                radius,
            })
        }
        _ => None,
    }
}

/// Liegt `p` auf der Rundung zwischen ihren beiden Berührkurven (längs des Zugs beliebig weit)?
pub(super) fn within_section(g: &EdgeGeom, at_end: bool, p: DVec3, weld: f64) -> bool {
    let section = if at_end {
        &g.section_end
    } else {
        &g.section_start
    };
    section_back(g, section, p).is_some_and(|q| section.closest(q).1 <= weld)
}

/// Anteil auf dem Endquerschnitt, von dem aus der Punkt `p` der Rundungsfläche längs des Zugs
/// erreicht wird.
fn section_share(g: &EdgeGeom, section: &Seg, p: DVec3) -> Option<f64> {
    Some(section.closest(section_back(g, section, p)?).0)
}

/// Der Punkt `p` längs des Zugs in die Ebene des Endquerschnitts zurückgeschoben.
fn section_back(g: &EdgeGeom, section: &Seg, p: DVec3) -> Option<DVec3> {
    Some(match &g.contact_a {
        Curve::Line { dir, .. } => p - *dir * (p - section.start()).dot(*dir),
        Curve::Circle { frame, .. } => {
            let radial = |q: DVec3| {
                let d = q - frame.origin;
                d - frame.z * d.dot(frame.z)
            };
            let level = frame.origin + frame.z * (p - frame.origin).dot(frame.z);
            level + radial(section.start()).normalize_or_zero() * radial(p).length()
        }
        _ => return None,
    })
}

/// Schnitt der analytischen Rundungsfläche mit `surface` nahe ihrem Ende, von `from` bis `to`
/// (beide liegen schon darauf): Jeder Punkt des Endquerschnitts läuft längs des Zugs bis zur
/// Fläche. Die Punkte sind genau, dazwischen gilt [`TRACE_FIT`].
fn trace(
    g: &EdgeGeom,
    at_end: bool,
    surface: &Surface,
    (from, to): (DVec3, DVec3),
    tol: &Tolerance,
) -> Option<Seg> {
    let section = if at_end {
        &g.section_end
    } else {
        &g.section_start
    };
    let (f0, f1) = (
        section_share(g, section, from)?,
        section_share(g, section, to)?,
    );
    let len = END_SEARCH_FACTOR * (g.reach + tol.linear);
    let mut points = vec![from];
    let mut last = from;
    for i in 1..TRACE_POINTS {
        let f = f0 + (f1 - f0) * i as f64 / TRACE_POINTS as f64;
        let c = rail_curve(g, section.at(f))?;
        let w = match &c {
            Curve::Circle { radius, .. } => (len / radius).min(planora_math::PI),
            _ => len,
        };
        let CurveSurface::Roots(roots) = curve_surface_roots(&c, -w, w, surface, tol) else {
            return None;
        };
        // Der Lauf ist stetig: der Treffer, der am nächsten am vorigen Punkt liegt.
        last = roots
            .iter()
            .map(|r| c.point(r.t))
            .min_by(|p, q| p.distance(last).total_cmp(&q.distance(last)))?;
        points.push(last);
    }
    points.push(to);
    let c = NurbsCurve::fit(&points, TRACE_FIT * tol.linear).ok()?;
    let (t0, t1) = c.domain();
    Some(Seg::new(Curve::Nurbs(Arc::new(c)), t0, t1))
}

/// Schnitt der Rundung mit `surface` zwischen zwei Punkten: geschlossene Formel, sonst [`trace`].
pub(super) fn cap_between(
    g: &EdgeGeom,
    at_end: bool,
    surface: &Surface,
    ends: (DVec3, DVec3),
    near: DVec3,
    tol: &Tolerance,
) -> Option<Seg> {
    let exact = match intersect_surfaces(&g.surface, surface, tol) {
        SurfaceIntersection::Curves(cs) => pick_arc(&cs, ends.0, ends.1, near, tol),
        _ => None,
    };
    exact
        .or_else(|| trace(g, at_end, surface, ends, tol))
        .filter(|s| s.length() > ON_CURVE_FACTOR * tol.linear)
}

/// Schnitt einer überstehenden Hautfläche ([`EdgeGeom::free_ends`]) mit `surface`: Jede Querlinie
/// läuft längs der Rundung bis zur Fläche.
pub(super) fn cut_skin(
    g: &EdgeGeom,
    at_end: bool,
    surface: &Surface,
    tol: &Tolerance,
) -> Option<(f64, f64, Seg)> {
    let s_ref = if at_end { g.range.1 } else { g.range.0 };
    let len = END_SEARCH_FACTOR * (g.reach + tol.linear);
    let sa = end_param(&g.contact_a, s_ref, len, surface, tol)?;
    let sb = end_param(&g.contact_b, s_ref, len, surface, tol)?;
    let (lo, hi) = (g.range.0.min(g.range.1), g.range.0.max(g.range.1));
    let eps = 1e-3 * tol.linear;
    let mut points = vec![g.contact_a.point(sa)];
    let mut x = sa;
    for i in 1..TRACE_POINTS {
        let v = i as f64 / TRACE_POINTS as f64;
        let f = |x: f64| surface.implicit(g.surface.point(x, v));
        // Sekantenverfahren ab der vorigen Querlinie.
        let (mut x0, mut x1) = (x, x + 1e-3 * g.reach);
        let (mut f0, mut f1) = (f(x0), f(x1));
        for _ in 0..SKIN_STEPS {
            if f1.abs() <= eps || f1 == f0 {
                break;
            }
            let next = (x1 - f1 * (x1 - x0) / (f1 - f0)).clamp(lo, hi);
            (x0, f0) = (x1, f1);
            x1 = next;
            f1 = f(x1);
        }
        // NaN gilt als verfehlt.
        if f1.is_nan() || f1.abs() > eps {
            return None;
        }
        x = x1;
        points.push(g.surface.point(x, v));
    }
    points.push(g.contact_b.point(sb));
    let c = NurbsCurve::fit(&points, TRACE_FIT * tol.linear).ok()?;
    let (t0, t1) = c.domain();
    Some((sa, sb, Seg::new(Curve::Nurbs(Arc::new(c)), t0, t1)))
}

/// Wie [`cut_with`], aber auch ohne geschlossene Formel für den Schnitt.
pub(super) fn cut_any(
    g: &EdgeGeom,
    at_end: bool,
    surface: &Surface,
    near: DVec3,
    tol: &Tolerance,
) -> Option<(f64, f64, Seg)> {
    if let Some(cut) = cut_with(g, at_end, surface, near, tol) {
        return Some(cut);
    }
    let s_ref = if at_end { g.range.1 } else { g.range.0 };
    let len = END_SEARCH_FACTOR * (g.reach + tol.linear);
    let sa = end_param(&g.contact_a, s_ref, len, surface, tol)?;
    let sb = end_param(&g.contact_b, s_ref, len, surface, tol)?;
    let ends = (g.contact_a.point(sa), g.contact_b.point(sb));
    Some((sa, sb, trace(g, at_end, surface, ends, tol)?))
}

/// Abschluss an einer Ecke mit mehr als drei Flächen. `None`, wenn hier kein eindeutiger
/// Abschluss gefunden wird; dann gilt die bisherige Meldung.
pub(super) fn cap_chain(
    solid: &Solid,
    g: &EdgeGeom,
    at_end: bool,
    v: Id<Vertex>,
    tol: &Tolerance,
) -> Result<Option<EndCut>, BlendError> {
    let sides = [g.sides.a.face, g.sides.b.face];
    let rail = g.rail.tip_edge(at_end);
    let Some((faces, outer)) = ring(solid, v, rail, sides) else {
        return Ok(None);
    };
    if !g.analytic || faces.is_empty() {
        return Ok(None);
    }
    if g.convex {
        return Ok(cut_end(solid, g, at_end, v, &faces, outer, tol));
    }
    fill_end(solid, g, at_end, v, &faces, outer, tol)
}

/// Konvexe Kante: je Fläche zwischen A und B ein Stück, geteilt an den Kanten dazwischen.
fn cut_end(
    solid: &Solid,
    g: &EdgeGeom,
    at_end: bool,
    v: Id<Vertex>,
    faces: &[RingFace],
    outer: [Id<Edge>; 2],
    tol: &Tolerance,
) -> Option<EndCut> {
    let vp = solid.vertices[v].point;
    let s_ref = if at_end { g.range.1 } else { g.range.0 };
    let len = END_SEARCH_FACTOR * (g.reach + tol.linear);
    let (first, last) = (faces.first()?, faces.last()?);
    let surface = |f: &RingFace| &solid.faces[f.face].surface;
    let sa = end_param(&g.contact_a, s_ref, len, surface(first), tol)?;
    let sb = end_param(&g.contact_b, s_ref, len, surface(last), tol)?;
    let weld = ON_CURVE_FACTOR * tol.linear;
    // Beide Berührkurven enden auf den Kanten, die A und B dort haben.
    let on = |e: Id<Edge>, p: DVec3| edge_seg(solid, e).closest(p).1 <= weld;
    let (qa, qb) = (g.contact_a.point(sa), g.contact_b.point(sb));
    if !(on(outer[0], qa) && on(outer[1], qb)) {
        return None;
    }
    let mut stops = vec![qa];
    for f in &faces[..faces.len() - 1] {
        let e = edge_seg(solid, f.toward[1]);
        let CurveSurface::Roots(roots) = curve_surface_roots(&e.curve, e.t0, e.t1, &g.surface, tol)
        else {
            return None;
        };
        // Der Schnitt nächst der Ecke, aber nicht sie selbst.
        let hit = roots
            .iter()
            .map(|r| e.curve.point(r.t))
            .filter(|p| p.distance(vp) > weld)
            .min_by(|p, q| p.distance(vp).total_cmp(&q.distance(vp)))?;
        stops.push(hit);
    }
    stops.push(qb);
    let pieces = faces
        .iter()
        .zip(stops.windows(2))
        .map(|(f, w)| {
            let curve = cap_between(g, at_end, surface(f), (w[0], w[1]), vp, tol)?;
            Some(CapPiece {
                on: CapOn::Face(f.face),
                curve,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(EndCut {
        sa,
        sb,
        pieces,
        at: Some(v),
        links: [None, None],
        a_incoming: None,
    })
}

/// Konkave Kante: Das Ende der Füllung setzt eine der Flächen fort.
fn fill_end(
    solid: &Solid,
    g: &EdgeGeom,
    at_end: bool,
    v: Id<Vertex>,
    faces: &[RingFace],
    outer: [Id<Edge>; 2],
    tol: &Tolerance,
) -> Result<Option<EndCut>, BlendError> {
    let vp = solid.vertices[v].point;
    let sides = [g.sides.a.face, g.sides.b.face];
    let weld = ON_CURVE_FACTOR * tol.linear;
    let into = leaving_direction(solid, g.rail.tip_edge(at_end), v);
    let mut found: Vec<EndCut> = Vec::new();
    for (m, f) in faces.iter().enumerate() {
        if sides.contains(&f.face) {
            continue;
        }
        // Die Füllung liegt hinter der Fläche, also gegen ihre Außenrichtung.
        let n = outward_normal(&solid.faces[f.face], vp);
        let faces_out = n.dot(into) < -NEAR_TANGENT_ANGLE.sin();
        let smooth = sides.iter().any(|&s| {
            n.cross(outward_normal(&solid.faces[s], vp)).length() < NEAR_TANGENT_ANGLE.sin()
        });
        if !faces_out || smooth {
            continue;
        }
        let surface = &solid.faces[f.face].surface;
        let Some((sa, sb, curve)) = cut_any(g, at_end, surface, vp, tol) else {
            continue;
        };
        let touches = [m == 0, m + 1 == faces.len()];
        let ends = [g.contact_a.point(sa), g.contact_b.point(sb)];
        let mut links = [None, None];
        let mut fits = true;
        for i in 0..2 {
            let q = ends[i];
            let own = edge_seg(solid, outer[i]);
            let on_own = own.closest(q).1 <= weld;
            if on_own && touches[i] {
                continue;
            }
            let link = if on_own {
                // Die Kante der Nachbarfläche reicht schon bis dorthin; sie wird geteilt.
                let t = param_near(&own.curve, q, own.t0);
                let near = param_near(&own.curve, vp, t);
                Some(Seg::new(own.curve, near, t))
            } else if touches[i] {
                None
            } else {
                new_edge(solid, sides[i], surface, vp, q, tol)
            };
            match link {
                Some(seg) => {
                    links[i] = Some(CapLink {
                        seg,
                        on_side: !on_own,
                    })
                }
                None => fits = false,
            }
        }
        if !fits {
            continue;
        }
        let cut = EndCut {
            sa,
            sb,
            pieces: vec![CapPiece {
                on: CapOn::Face(f.face),
                curve,
            }],
            at: Some(v),
            links,
            a_incoming: Some(f.a_incoming),
        };
        // Zwei Stücke derselben Fläche nebeneinander geben denselben Abschluss.
        let same = found.iter().any(|c| {
            c.pieces[0]
                .curve
                .at(0.5)
                .distance(cut.pieces[0].curve.at(0.5))
                <= weld
                && (c.sa - sa).abs() + (c.sb - sb).abs() <= weld
        });
        if !same {
            found.push(cut);
        }
    }
    if found.len() > 1 {
        return Err(BlendError::Corner(tr!("kernel-blend-end-ambiguous")));
    }
    Ok(found.pop())
}

/// Neue Kante auf der Nachbarfläche `side` von der Ecke `from` bis `to`, dort wo die Fläche
/// `surface` sie schneidet. Sie muss in der Nachbarfläche liegen.
fn new_edge(
    solid: &Solid,
    side: Id<Face>,
    surface: &Surface,
    from: DVec3,
    to: DVec3,
    tol: &Tolerance,
) -> Option<Seg> {
    let SurfaceIntersection::Curves(cs) =
        intersect_surfaces(&solid.faces[side].surface, surface, tol)
    else {
        return None;
    };
    let seg = pick_arc(&cs, from, to, 0.5 * (from + to), tol)?;
    let inside = point_in_face(&face_geom(solid, side), seg.at(0.5), tol) != Containment::Outside;
    (inside && seg.length() > ON_CURVE_FACTOR * tol.linear).then_some(seg)
}
