//! Strenger Umbau: ein Körper, dessen Flächen um eigene Beträge versetzt sind, mit genau
//! denselben Ecken, Kanten und Flächen (Restpunkte 5.4). Der Weg für ovale und Freiformflächen, deren
//! Versatz nur genähert ist ([`super::offset_fit`]).
//!
//! 1. Jede Ecke und Stützpunkte jeder Kante wandern stetig von der alten zur neuen Lage, auf
//!    gedachten Trägern `Abstand zur alten Fläche − s·d`, `s` von 0 bis 1. Das ist genau und braucht
//!    keine Annäherung unterwegs.
//! 2. Aus ihnen folgt der gebrauchte Bereich jeder Fläche; erst dort entsteht die Freiformfläche,
//!    immer aus der **ursprünglichen** Fläche.
//! 3. Jede Kante wird auf den fertigen Trägern nachgerechnet, mit den Parametern der alten.
//!
//! Kehrt sich eine Kante um, verschwindet sie, oder laufen zwei Flächen ineinander, kommt
//! [`FaceOpError::Topology`]; Fusion lehnt solche Änderungen ebenso ab.

use super::carrier::{offset_surface, smooth_between};
use super::error::FaceOpError;
use super::hull::seg_through;
use super::offset_fit::{extended, offset_fitted};
use super::shell::patch_around;
use crate::blend::overlap::{Crossing, crossing};
use crate::boolean::{
    BooleanError, Containment, Piece, Seg, SurfaceIntersection, budget, check_freeform_result,
    face_geom, face_polys, intersect_bounded, pipeline_tol, reverse_loop, sew, winding_containment,
};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::nurbs_surface::NurbsSurfaceData;
use crate::topology::{Edge, Face, FaceTag, Loop, Solid, Vertex, edge_uses};
use crate::validate::validate_with;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec3, Frame, TAU, Tolerance};
use std::cell::Cell;
use std::collections::HashMap;

/// So weit (mm) darf der gemessene Abstand einer neuen Fläche vom verlangten abweichen: Annäherung
/// der Fläche und Fußpunktsuche.
const OFF: f64 = 2e-5;

/// Schritte, in denen eine Stelle wandert; stimmen zwei aufeinanderfolgende Feinheiten überein, gilt
/// die Lage.
const STEPS: [usize; 4] = [4, 8, 32, 128];
/// So genau (mm) müssen sie übereinstimmen.
const AGREES: f64 = 1e-6;
/// Stützpunkte je Kante beim Wandern.
const SITES: usize = 12;
/// Größter Fehler (mm) einer angenäherten Kante in der Mitte zwischen zwei Stützpunkten.
const EDGE_TOL: f64 = 1e-6;
/// Höchstzahl der Stücke einer Kante.
const MAX_SPANS: usize = 2048;
/// So nah (mm) liegt eine Kurve an den verfolgten Punkten, wenn sie die gesuchte ist.
const ON_CURVE: f64 = 1e-6;
/// Verlängerung einer Freiformfläche, als Anteil ihres letzten Stücks, der Reihe nach versucht.
const LENGTHEN: [f64; 3] = [0.49, 0.2, 0.05];
/// Zugabe zum gebrauchten Bereich einer Fläche.
const MARGIN: f64 = 0.02;

/// Ein Träger unterwegs.
#[derive(Clone)]
enum Track {
    Exact(Surface),
    /// Abstand `by` entlang der natürlichen Normale von `base`.
    Offset {
        base: Surface,
        by: f64,
    },
}

/// Fläche samt der Stelle, an der zuletzt gesucht wurde: So bleibt die Suche auf demselben Blatt.
struct Sheet {
    track: Track,
    hint: Cell<Option<(f64, f64)>>,
}

impl Sheet {
    fn new(track: Track) -> Sheet {
        Sheet {
            track,
            hint: Cell::new(None),
        }
    }

    fn foot(&self, s: &Surface, p: DVec3) -> (f64, f64) {
        let uv = match self.hint.get() {
            Some(hint) => s.project_near(p, hint),
            None => s.project(p),
        };
        self.hint.set(Some(uv));
        uv
    }

    /// Abweichung und ihre Richtung bei `p`.
    fn at(&self, p: DVec3) -> (f64, DVec3) {
        match &self.track {
            Track::Exact(s) if !matches!(s, Surface::Nurbs(_)) => {
                let (u, v) = s.project(p);
                (s.implicit(p), s.normal(u, v))
            }
            Track::Exact(s) => {
                let (u, v) = self.foot(s, p);
                let n = s.normal(u, v);
                ((p - s.point(u, v)).dot(n), n)
            }
            Track::Offset { base, by } => {
                let (u, v) = self.foot(base, p);
                let n = base.normal(u, v);
                ((p - base.point(u, v)).dot(n) - by, n)
            }
        }
    }
}

type Condition<'c> = &'c dyn Fn(DVec3) -> (f64, DVec3);

/// Lösung dreier Bedingungen nahe `p` (Newton, gedämpft).
fn meet(mut p: DVec3, conditions: [Condition<'_>; 3]) -> Option<DVec3> {
    let size = |v: &[(f64, DVec3); 3]| v.iter().fold(0.0f64, |m, x| m.max(x.0.abs()));
    let mut now = conditions.map(|f| f(p));
    for _ in 0..40 {
        let [(ra, a), (rb, b), (rc, c)] = now;
        let det = a.dot(b.cross(c));
        if !det.is_finite() || det.abs() < 1e-7 {
            return None;
        }
        let step = (b.cross(c) * ra + c.cross(a) * rb + a.cross(b) * rc) / det;
        let mut k = 1.0;
        let mut q = p - step;
        let mut next = conditions.map(|f| f(q));
        while size(&next) > size(&now) && size(&now) > 1e-9 && k > 1e-3 {
            k *= 0.5;
            q = p - step * k;
            next = conditions.map(|f| f(q));
        }
        let done = (q - p).length() <= 1e-12 * (1.0 + p.length());
        (p, now) = (q, next);
        if done {
            break;
        }
    }
    (size(&now) <= 1e-9 * (1.0 + p.length())).then_some(p)
}

fn plane_at(origin: DVec3, normal: DVec3) -> impl Fn(DVec3) -> (f64, DVec3) {
    move |p| ((p - origin).dot(normal), normal)
}

/// Ort und Ableitung auf einer Kurve.
type Jet = (DVec3, DVec3);

/// Neue Lage einer Kante.
struct Course {
    /// Beginn und Ende (Kantenparameter) bleiben die der alten Kante.
    samples: Vec<DVec3>,
}

pub(super) struct Rebuild<'a> {
    solid: &'a Solid,
    /// Versatz jeder Fläche nach außen (mm).
    shift: &'a dyn Fn(Id<Face>) -> f64,
    /// Marke jeder neuen Fläche.
    tag: &'a dyn Fn(Id<Face>) -> Option<FaceTag>,
    tol: &'a Tolerance,
    /// Alte Träger; Freiform so weit verlängert, wie sie sich gutmütig fortsetzt.
    bases: HashMap<Id<Face>, Surface>,
    uses: Vec<Vec<(Id<Face>, usize, usize)>>,
}

/// Der Körper mit den um `shift` versetzten Flächen. Prüft den Abbruch des laufenden
/// [`budget::Scope`].
pub(super) fn rebuild(
    solid: &Solid,
    shift: &dyn Fn(Id<Face>) -> f64,
    tag: &dyn Fn(Id<Face>) -> Option<FaceTag>,
    tol: &Tolerance,
) -> Result<Solid, FaceOpError> {
    Rebuild::new(solid, shift, tag, tol).run()
}

/// Freiform an jedem freien Ende so weit verlängert, wie es geht; die Parameter bleiben.
fn lengthened(s: &Surface) -> Surface {
    let Surface::Nurbs(d) = s else {
        return s.clone();
    };
    let ends = |k: &[f64]| {
        let (a, b) = (k[0], k[k.len() - 1]);
        let first = k.iter().find(|x| **x > a).map_or(0.0, |x| x - a);
        let last = k.iter().rev().find(|x| **x < b).map_or(0.0, |x| b - x);
        (first, last)
    };
    let n = d.surface();
    let (u, v) = (ends(n.knots_u().knots()), ends(n.knots_v().knots()));
    let mut now = d.clone();
    for side in 0..4 {
        for part in LENGTHEN {
            let ((u0, u1), (v0, v1)) = now.surface().domain();
            let mut r = UvRect { u0, u1, v0, v1 };
            match side {
                0 if !d.is_periodic_u() => r.u0 -= part * u.0,
                1 if !d.is_periodic_u() => r.u1 += part * u.1,
                2 if !d.is_periodic_v() => r.v0 -= part * v.0,
                3 if !d.is_periodic_v() => r.v1 += part * v.1,
                _ => break,
            }
            let longer = extended(&now, r)
                .and_then(|s| NurbsSurfaceData::new(s, d.is_periodic_u(), d.is_periodic_v()));
            if let Ok(longer) = longer {
                now = longer.into();
                break;
            }
        }
    }
    Surface::Nurbs(now)
}

fn outward(f: &Face, p: DVec3) -> DVec3 {
    crate::blend::topo::outward_normal(f, p)
}

impl<'a> Rebuild<'a> {
    pub(super) fn new(
        solid: &'a Solid,
        shift: &'a dyn Fn(Id<Face>) -> f64,
        tag: &'a dyn Fn(Id<Face>) -> Option<FaceTag>,
        tol: &'a Tolerance,
    ) -> Rebuild<'a> {
        let bases = solid.faces.iter();
        Rebuild {
            solid,
            shift,
            tag,
            tol,
            bases: bases.map(|(id, f)| (id, lengthened(&f.surface))).collect(),
            uses: edge_uses(solid),
        }
    }

    fn run(&self) -> Result<Solid, FaceOpError> {
        let (solid, tol) = (self.solid, self.tol);
        let loose: Vec<Id<Edge>> = solid
            .edges
            .iter()
            .filter(|(id, e)| !e.is_point() && !self.uses[id.index()].is_empty())
            .map(|(id, _)| id)
            .collect();
        for e in &loose {
            let [a, b] = self.sides(*e)?;
            if self.is_smooth(*e)? && (self.shift)(a) != (self.shift)(b) {
                return Err(FaceOpError::SmoothNeighbour);
            }
        }
        // 1. Ecken und Stützpunkte wandern.
        let mut corners = HashMap::new();
        for (id, _) in solid.vertices.iter() {
            let near: Vec<Id<Edge>> = loose
                .iter()
                .copied()
                .filter(|e| solid.edges[*e].start == id || solid.edges[*e].end == id)
                .collect();
            if !near.is_empty() {
                budget::check()?;
                corners.insert(id, self.corner(id, &near)?);
            }
        }
        let mut courses = HashMap::new();
        for e in &loose {
            budget::check()?;
            courses.insert(*e, self.course(*e, &corners)?);
        }
        // 2. Die fertigen Träger.
        let mut carriers = HashMap::new();
        for (id, f) in solid.faces.iter() {
            budget::check()?;
            let rim: Vec<DVec3> = loops(f)
                .flat_map(|l| &l.half_edges)
                .filter_map(|he| courses.get(&he.edge))
                .flat_map(|c: &Course| c.samples.iter().copied())
                .collect();
            carriers.insert(id, self.carrier(id, &rim)?);
        }
        // 3. Ecken und Kanten auf ihnen.
        let mut points = HashMap::new();
        for (id, p) in &corners {
            let near: Vec<Id<Face>> = self.faces_at(*id, &loose)?;
            points.insert(*id, self.settled(*p, *id, &near, &carriers));
        }
        let mut segs: HashMap<Id<Edge>, Vec<Seg>> = HashMap::new();
        for e in &loose {
            budget::check()?;
            segs.insert(*e, self.edge(*e, &courses[e], &points, &carriers)?);
        }
        let pieces: Vec<Piece> = solid
            .faces
            .iter()
            .map(|(id, f)| {
                let run = |l: &Loop| -> Vec<Seg> {
                    l.half_edges
                        .iter()
                        .filter_map(|he| Some((he, segs.get(&he.edge)?)))
                        .flat_map(|(he, s)| {
                            if he.forward {
                                s.clone()
                            } else {
                                reverse_loop(s)
                            }
                        })
                        .collect()
                };
                let (surface, domain) = carriers[&id].clone();
                Piece {
                    surface,
                    same_sense: f.same_sense,
                    domain,
                    outer: run(&f.outer),
                    holes: f.inner.iter().map(run).filter(|l| !l.is_empty()).collect(),
                    tag: (self.tag)(id),
                    source: None,
                }
            })
            .collect();
        self.check_apart(&pieces)?;
        budget::check()?;
        let out = sew(pieces, tol).map_err(broken)?;
        validate_with(&out, tol).map_err(|_| FaceOpError::Topology)?;
        if out
            .faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        {
            check_freeform_result(&out, tol)?;
        }
        self.check_distance(&out)?;
        Ok(out)
    }

    fn sides(&self, e: Id<Edge>) -> Result<[Id<Face>; 2], FaceOpError> {
        match self.uses[e.index()][..] {
            [a, b] => Ok([a.0, b.0]),
            _ => Err(FaceOpError::Topology),
        }
    }

    /// Glatte Kante oder Naht einer Fläche.
    fn is_smooth(&self, e: Id<Edge>) -> Result<bool, FaceOpError> {
        let [a, b] = self.sides(e)?;
        Ok(a == b || smooth_between(self.solid, e, a, b, self.tol))
    }

    fn natural(&self, f: Id<Face>, s: f64) -> f64 {
        let sign = if self.solid.faces[f].same_sense {
            1.0
        } else {
            -1.0
        };
        (self.shift)(f) * sign * s
    }

    /// Der Träger bei `s`.
    fn track(&self, f: Id<Face>, s: f64) -> Result<Sheet, FaceOpError> {
        let base = &self.bases[&f];
        let by = self.natural(f, s);
        Ok(Sheet::new(if by == 0.0 {
            Track::Exact(base.clone())
        } else if base.is_elliptic() || matches!(base, Surface::Nurbs(_)) {
            Track::Offset {
                base: base.clone(),
                by,
            }
        } else {
            Track::Exact(offset_surface(base, true, by).ok_or(FaceOpError::Topology)?)
        }))
    }

    /// Stetige Wanderung von `p`, das die drei Bedingungen bei 0 erfüllt.
    fn follow(
        &self,
        p: DVec3,
        solve: &dyn Fn(DVec3, f64) -> Result<Option<DVec3>, FaceOpError>,
    ) -> Result<DVec3, FaceOpError> {
        let mut last: Option<DVec3> = None;
        for n in STEPS {
            let mut q = Some(p);
            for i in 1..=n {
                let Some(from) = q else { break };
                q = solve(from, i as f64 / n as f64)?;
            }
            match (last, q) {
                (Some(a), Some(b)) if a.distance(b) <= AGREES => return Ok(b),
                _ => last = q,
            }
        }
        Err(FaceOpError::Topology)
    }

    /// Ort der glatten Kante oder Naht `e` bei `t`, mit den Flächen gewandert.
    fn locus(&self, e: Id<Edge>, t: f64) -> Result<DVec3, FaceOpError> {
        let [a, _] = self.sides(e)?;
        let p = self.solid.edges[e].curve.point(t);
        Ok(p + outward(&self.solid.faces[a], p) * (self.shift)(a))
    }

    fn faces_at(&self, v: Id<Vertex>, loose: &[Id<Edge>]) -> Result<Vec<Id<Face>>, FaceOpError> {
        let mut out = Vec::new();
        for e in loose {
            let edge = &self.solid.edges[*e];
            if edge.start == v || edge.end == v {
                for f in self.sides(*e)? {
                    if !out.contains(&f) {
                        out.push(f);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Neue Lage der Ecke `v` an den Kanten `near`.
    fn corner(&self, v: Id<Vertex>, near: &[Id<Edge>]) -> Result<DVec3, FaceOpError> {
        let p = self.solid.vertices[v].point;
        let faces = self.faces_at(v, near)?;
        if faces.iter().all(|f| (self.shift)(*f) == 0.0) {
            return Ok(p);
        }
        // Je Richtung eine Fläche.
        let mut kinds: Vec<(Id<Face>, DVec3)> = Vec::new();
        for f in &faces {
            let n = outward(&self.solid.faces[*f], p);
            if n.is_nan() || n.length() < 0.5 {
                return Err(FaceOpError::Topology);
            }
            if !kinds.iter().any(|(_, m)| m.dot(n) > 1.0 - 1e-9) {
                kinds.push((*f, n));
            }
        }
        let mut best: Option<(f64, [Id<Face>; 3])> = None;
        for i in 0..kinds.len() {
            for j in 0..i {
                for k in 0..j {
                    let (a, b, c) = (kinds[i], kinds[j], kinds[k]);
                    let det = a.1.dot(b.1.cross(c.1)).abs();
                    if best.is_none_or(|b| det > b.0) {
                        best = Some((det, [a.0, b.0, c.0]));
                    }
                }
            }
        }
        let new = if let Some((det, three)) = best
            && det > 1e-4
        {
            self.follow(p, &|q, s| {
                let [a, b, c] = three.map(|f| self.track(f, s));
                let (a, b, c) = (a?, b?, c?);
                Ok(meet(q, [&|x| a.at(x), &|x| b.at(x), &|x| c.at(x)]))
            })?
        } else if kinds.len() == 1 {
            p + kinds[0].1 * (self.shift)(kinds[0].0)
        } else if let Some(e) = near
            .iter()
            .copied()
            .find(|e| self.is_smooth(*e).unwrap_or(false))
        {
            // Die glatte Kante wandert als Ganzes; die Ecke liegt, wo sie die andere Fläche trifft.
            let [a, _] = self.sides(e)?;
            let own = outward(&self.solid.faces[a], p);
            let other = kinds.iter().find(|k| k.1.dot(own) <= 1.0 - 1e-9);
            let other = self.track(other.ok_or(FaceOpError::Topology)?.0, 1.0)?;
            self.on_locus(e, v, &other)?
        } else {
            let e = &self.solid.edges[near[0]];
            let across = e.curve.tangent(if e.start == v { e.t0 } else { e.t1 });
            let across = across.normalize_or_zero();
            let [a, b] = self.sides(near[0])?;
            self.follow(p, &|q, s| {
                let (a, b) = (self.track(a, s)?, self.track(b, s)?);
                Ok(meet(q, [&|x| a.at(x), &|x| b.at(x), &plane_at(p, across)]))
            })?
        };
        // Alle übrigen Flächen der Ecke treffen sich noch dort.
        for f in faces {
            let s = self.track(f, 1.0)?;
            if s.at(new).0.abs() > 10.0 * AGREES {
                return Err(FaceOpError::Topology);
            }
        }
        Ok(new)
    }

    /// Punkt der glatten Kante `e` (über ihr Ende hinaus), an dem sie `other` trifft.
    fn on_locus(&self, e: Id<Edge>, v: Id<Vertex>, other: &Sheet) -> Result<DVec3, FaceOpError> {
        let edge = &self.solid.edges[e];
        let mut t = if edge.start == v { edge.t0 } else { edge.t1 };
        let h = (edge.t1 - edge.t0).abs() * 1e-5;
        let bounds = edge
            .curve
            .domain()
            .filter(|_| edge.curve.period().is_none());
        for _ in 0..40 {
            let p = self.locus(e, t)?;
            let (r, n) = other.at(p);
            if r.abs() <= 1e-10 * (1.0 + p.length()) {
                return Ok(p);
            }
            // Am Ende einer begrenzten Kurve einseitig.
            let side = if bounds.is_some_and(|(_, hi)| t + h > hi) {
                -h
            } else {
                h
            };
            let slope = (self.locus(e, t + side)? - p).dot(n) / side;
            if slope.is_nan() || slope.abs() < 1e-9 {
                break;
            }
            t -= r / slope;
            if bounds.is_some_and(|(lo, hi)| t < lo || t > hi) {
                break;
            }
        }
        Err(FaceOpError::Topology)
    }

    /// Alte Kante bei `t`: Ort, Richtung und deren Ableitung.
    fn frame_at(e: &Edge, t: f64) -> (DVec3, DVec3, DVec3, f64) {
        let c1 = match &e.curve {
            Curve::Nurbs(c) => c.derivs(t, 1)[1],
            c => {
                // `tangent` ist je nach Art normiert; die Länge folgt aus der Kurvenart.
                let h = (e.t1 - e.t0).abs() * 1e-5;
                let speed = (c.point(t + h) - c.point(t - h)).length() / (2.0 * h);
                c.tangent(t).normalize_or_zero() * speed
            }
        };
        let speed = c1.length();
        let dir = c1.normalize_or_zero();
        let h = (e.t1 - e.t0).abs() * 1e-5;
        let bounds = e.curve.domain().filter(|_| e.curve.period().is_none());
        let clip = |t: f64| bounds.map_or(t, |(lo, hi)| t.clamp(lo, hi));
        let (a, b) = (clip(t - h), clip(t + h));
        let bend = (e.curve.tangent(b).normalize_or_zero()
            - e.curve.tangent(a).normalize_or_zero())
            / (b - a);
        (e.curve.point(t), dir, bend, speed)
    }

    /// So weit rückt die Stelle `t` entlang der Kante vor: an den Enden wie ihre Ecken, dazwischen
    /// linear. Dazu die Ableitung.
    fn goal(&self, e: &Edge, t: f64, points: &HashMap<Id<Vertex>, DVec3>) -> (f64, f64) {
        let ahead = |t: f64, v: Id<Vertex>| {
            let dir = e.curve.tangent(t).normalize_or_zero();
            (points[&v] - e.curve.point(t)).dot(dir)
        };
        let (first, last) = (ahead(e.t0, e.start), ahead(e.t1, e.end));
        let slope = (last - first) / (e.t1 - e.t0);
        (first + slope * (t - e.t0), slope)
    }

    /// Die alte Kante, bei einer glatten zwischen den Stellen, an denen ihre Ecken jetzt sitzen.
    fn span(&self, id: Id<Edge>, points: &HashMap<Id<Vertex>, DVec3>) -> Result<Edge, FaceOpError> {
        let mut e = self.solid.edges[id].clone();
        if !self.is_smooth(id)? || e.start == e.end {
            return Ok(e);
        }
        let h = (e.t1 - e.t0).abs() * 1e-5;
        let bounds = e.curve.domain().filter(|_| e.curve.period().is_none());
        let find = |v: Id<Vertex>, mut t: f64| {
            for _ in 0..40 {
                let gap = points[&v] - self.locus(id, t)?;
                if gap.length() <= 1e-10 * (1.0 + points[&v].length()) {
                    return Ok(t);
                }
                let side = if bounds.is_some_and(|(_, hi)| t + h > hi) {
                    -h
                } else {
                    h
                };
                let along = (self.locus(id, t + side)? - self.locus(id, t)?) / side;
                let next = t + gap.dot(along) / along.length_squared();
                let next = bounds.map_or(next, |(lo, hi)| next.clamp(lo, hi));
                if !next.is_finite() || (next - t).abs() <= 1e-14 * (1.0 + t.abs()) {
                    break;
                }
                t = next;
            }
            // Die Ecke sitzt schon auf der angenäherten Fläche.
            if points[&v].distance(self.locus(id, t)?) <= 20.0 * AGREES {
                return Ok(t);
            }
            Err(FaceOpError::Topology)
        };
        let (a, b) = (find(e.start, e.t0)?, find(e.end, e.t1)?);
        if (b - a) * (e.t1 - e.t0) <= 0.0 {
            return Err(FaceOpError::Topology);
        }
        (e.t0, e.t1) = (a, b);
        Ok(e)
    }

    fn course(
        &self,
        id: Id<Edge>,
        corners: &HashMap<Id<Vertex>, DVec3>,
    ) -> Result<Course, FaceOpError> {
        let e = &self.span(id, corners)?;
        let [a, b] = self.sides(id)?;
        let at = |i: usize| site(e, i);
        let smooth = self.is_smooth(id)?;
        let mut samples = Vec::new();
        for i in 0..=SITES {
            let t = at(i);
            samples.push(if i == 0 {
                corners[&e.start]
            } else if i == SITES {
                corners[&e.end]
            } else if smooth {
                self.locus(id, t)?
            } else {
                let (c, dir, ..) = Self::frame_at(e, t);
                let by = self.goal(e, t, corners).0;
                self.follow(c, &|q, s| {
                    let (a, b) = (self.track(a, s)?, self.track(b, s)?);
                    let plane = plane_at(c + dir * (by * s), dir);
                    Ok(meet(q, [&|x| a.at(x), &|x| b.at(x), &plane]))
                })?
            });
        }
        // Umgekehrt oder verschwunden?
        let sign = (e.t1 - e.t0).signum();
        for (i, w) in samples.windows(2).enumerate() {
            let dir = Self::frame_at(e, 0.5 * (at(i) + at(i + 1))).1 * sign;
            if (w[1] - w[0]).dot(dir) <= 10.0 * self.tol.linear {
                return Err(FaceOpError::Topology);
            }
        }
        Ok(Course { samples })
    }

    /// Fertiger Träger der Fläche mit ihrem Parameterbereich.
    pub(super) fn carrier(
        &self,
        id: Id<Face>,
        rim: &[DVec3],
    ) -> Result<(Surface, Option<UvRect>), FaceOpError> {
        let f = &self.solid.faces[id];
        let base = &self.bases[&id];
        let by = self.natural(id, 1.0);
        let free = matches!(base, Surface::Nurbs(_));
        if !free && (by == 0.0 || !base.is_elliptic()) {
            let s = match by {
                0.0 => base.clone(),
                _ => offset_surface(base, true, by).ok_or(FaceOpError::Topology)?,
            };
            let domain = match (&s, rim) {
                (Surface::Plane { .. }, _) => None,
                (_, []) => f.patch,
                _ => {
                    let size = extent(rim);
                    Some(patch_around(&s, rim, MARGIN * size))
                }
            };
            return Ok((s, domain));
        }
        let range = self.range(id, rim)?;
        if by == 0.0 {
            // Nur so weit verlängert, wie gebraucht.
            let (Surface::Nurbs(old), Surface::Nurbs(long)) = (&f.surface, base) else {
                return Err(FaceOpError::Topology);
            };
            let ((u0, u1), (v0, v1)) = old.surface().domain();
            let inside = range.u0 >= u0 && range.u1 <= u1 && range.v0 >= v0 && range.v1 <= v1;
            let s = if inside { old } else { long };
            let ((u0, u1), (v0, v1)) = s.surface().domain();
            return Ok((Surface::Nurbs(s.clone()), Some(UvRect { u0, u1, v0, v1 })));
        }
        let fit = offset_fitted(base, true, by, range)?;
        let Surface::Nurbs(d) = &fit.surface else {
            return Err(FaceOpError::Topology);
        };
        let ((u0, u1), (v0, v1)) = d.surface().domain();
        Ok((fit.surface.clone(), Some(UvRect { u0, u1, v0, v1 })))
    }

    /// Gebrauchter Parameterbereich der alten Fläche: Rand der neuen Lage und Inneres der alten.
    fn range(&self, id: Id<Face>, rim: &[DVec3]) -> Result<UvRect, FaceOpError> {
        const GRID: usize = 24;
        let f = &self.solid.faces[id];
        let base = &self.bases[&id];
        let old = f.patch.ok_or(FaceOpError::Topology)?;
        let whole = match base {
            Surface::Nurbs(d) => {
                let ((u0, u1), (v0, v1)) = d.surface().domain();
                UvRect { u0, u1, v0, v1 }
            }
            _ => UvRect {
                v0: f64::MIN,
                v1: f64::MAX,
                ..old
            },
        };
        let (pu, pv) = (base.u_period(), base.v_period());
        let middle = (0.5 * (old.u0 + old.u1), 0.5 * (old.v0 + old.v1));
        let near = |x: f64, m: f64, p: Option<f64>| p.map_or(x, |p| x - ((x - m) / p).round() * p);
        let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        let mut add = |u: f64, v: f64, by: (f64, f64)| {
            lo = (lo.0.min(u - by.0), lo.1.min(v - by.1));
            hi = (hi.0.max(u + by.0), hi.1.max(v + by.1));
        };
        for p in rim {
            let (u, v) = base.project(*p);
            let (u, v) = (near(u, middle.0, pu), near(v, middle.1, pv));
            // Am Ende der verlängerten Fläche ist der Fußpunkt nicht mehr sicher.
            let end = |x: f64, a: f64, b: f64, p: Option<f64>, pole: bool| {
                let small = 1e-7 * (b - a);
                p.is_none() && !pole && (x <= a + small || x >= b - small)
            };
            if let Surface::Nurbs(d) = base {
                let ((a, b), (c, e)) = d.surface().domain();
                let pole = d.poles_v().iter().any(|q| (q - v).abs() < 1e-6 * (e - c));
                let q = base.point(u, v);
                let off = (*p - q).reject_from_normalized(base.normal(u, v)).length();
                if (end(u, a, b, pu, false) || end(v, c, e, pv, pole)) && off > AGREES {
                    return Err(FaceOpError::Unsupported(planora_i18n::tr!(
                        "kernel-face-op-extend-freeform"
                    )));
                }
            }
            add(u, v, (0.0, 0.0));
        }
        // Das Innere zählt nur, wo eine neue Fläche entsteht: Ein Pol im Inneren berührt den Rand nicht.
        let g = face_geom(self.solid, id);
        let polys = face_polys(&g);
        let inner = if self.natural(id, 1.0) == 0.0 {
            0
        } else {
            GRID
        };
        let cell = (
            (old.u1 - old.u0) / GRID as f64,
            (old.v1 - old.v0) / GRID as f64,
        );
        for i in 0..inner {
            for j in 0..GRID {
                let u = old.u0 + (i as f64 + 0.5) * cell.0;
                let v = old.v0 + (j as f64 + 0.5) * cell.1;
                if rim.is_empty() || winding_containment(&g, &polys, (u, v)) != Containment::Outside
                {
                    add(u, v, (0.5 * cell.0, 0.5 * cell.1));
                }
            }
        }
        // Bei ovalen Mänteln sagt der Rand alles über die Höhe.
        if base.is_elliptic() {
            let vs = rim.iter().map(|p| base.project(*p).1);
            let (a, b) = vs.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
            (lo.1, hi.1) = (a, b);
        }
        let more = |a: f64, b: f64| MARGIN * (b - a);
        let (mu, mut mv) = (more(lo.0, hi.0), more(lo.1, hi.1));
        if let Some(e) = base.elliptic_shape() {
            let thin = [lo.1, hi.1].map(|v| e.radius + e.slope * v);
            let thin = thin[0].min(thin[1]);
            if e.slope != 0.0 {
                mv = mv.min(0.5 * thin.max(0.0) / e.slope.abs());
            }
        }
        let mut r = UvRect {
            u0: lo.0 - mu,
            u1: hi.0 + mu,
            v0: (lo.1 - mv).max(whole.v0),
            v1: (hi.1 + mv).min(whole.v1),
        };
        match pu {
            Some(p) if r.u1 - r.u0 >= 0.9 * p => {
                (r.u0, r.u1) = if base.is_elliptic() {
                    (old.u0, old.u0 + TAU)
                } else {
                    (whole.u0, whole.u1)
                }
            }
            Some(_) if !base.is_elliptic() => (r.u0, r.u1) = (whole.u0, whole.u1),
            Some(_) => {}
            None => (r.u0, r.u1) = (r.u0.max(whole.u0), r.u1.min(whole.u1)),
        }
        Ok(r)
    }

    /// Die Ecke auf den fertigen Trägern; an glatten Übergängen bleibt sie, wo sie ist.
    fn settled(
        &self,
        p: DVec3,
        v: Id<Vertex>,
        faces: &[Id<Face>],
        carriers: &HashMap<Id<Face>, (Surface, Option<UvRect>)>,
    ) -> DVec3 {
        let old = self.solid.vertices[v].point;
        let sheets: Vec<(Sheet, DVec3)> = faces
            .iter()
            .map(|f| {
                let n = outward(&self.solid.faces[*f], old);
                (Sheet::new(Track::Exact(carriers[f].0.clone())), n)
            })
            .collect();
        let mut best: Option<(f64, [usize; 3])> = None;
        for i in 0..sheets.len() {
            for j in 0..i {
                for k in 0..j {
                    let det = sheets[i].1.dot(sheets[j].1.cross(sheets[k].1)).abs();
                    if det > 1e-4 && best.is_none_or(|b| det > b.0) {
                        best = Some((det, [i, j, k]));
                    }
                }
            }
        }
        if let Some((_, [i, j, k])) = best {
            return meet(
                p,
                [&|x| sheets[i].0.at(x), &|x| sheets[j].0.at(x), &|x| {
                    sheets[k].0.at(x)
                }],
            )
            .unwrap_or(p);
        }
        // Zwei Flächen: auf beiden, quer zur Kante unverändert.
        for i in 0..sheets.len() {
            for j in 0..i {
                let across = sheets[i].1.cross(sheets[j].1);
                if across.length() > 1e-3 {
                    let plane = plane_at(p, across.normalize());
                    return meet(p, [&|x| sheets[i].0.at(x), &|x| sheets[j].0.at(x), &plane])
                        .unwrap_or(p);
                }
            }
        }
        p
    }

    /// Die Kante auf den fertigen Trägern.
    fn edge(
        &self,
        id: Id<Edge>,
        course: &Course,
        points: &HashMap<Id<Vertex>, DVec3>,
        carriers: &HashMap<Id<Face>, (Surface, Option<UvRect>)>,
    ) -> Result<Vec<Seg>, FaceOpError> {
        let e = &self.span(id, points)?;
        let [a, b] = self.sides(id)?;
        let ring = e.start == e.end;
        let mut probes = course.samples.clone();
        probes[0] = points[&e.start];
        probes[SITES] = points[&e.end];
        let (sa, sb) = (&carriers[&a].0, &carriers[&b].0);
        let smooth = self.is_smooth(id)?;
        let on = |c: &Curve| {
            probes
                .iter()
                .all(|p| c.point(c.project(*p)).distance(*p) <= ON_CURVE)
        };
        let still = [a, b].iter().all(|f| (self.shift)(*f) == 0.0);
        if (still || !smooth) && on(&e.curve) {
            return Ok(seg_through(e.curve.clone(), &probes, ring));
        }
        let free = |s: &Surface| matches!(s, Surface::Nurbs(_));
        if !smooth && !free(sa) && !free(sb) {
            let found = match intersect_bounded(sa, &probes, sb, &probes, self.tol) {
                SurfaceIntersection::Curves(c) => c,
                _ => vec![],
            };
            if let Some(c) = found.into_iter().find(|c| on(c)) {
                return Ok(seg_through(c, &probes, ring));
            }
        }
        if let Some(c) = plain(e, &probes) {
            return Ok(seg_through(c, &probes, ring));
        }
        if smooth {
            let h = (e.t1 - e.t0).abs() * 1e-4;
            let bounds = e.curve.domain().filter(|_| e.curve.period().is_none());
            let clip = |t: f64| bounds.map_or(t, |(lo, hi)| t.clamp(lo, hi));
            let jet = |t: f64, _: DVec3| -> Result<Jet, FaceOpError> {
                let (x, y) = (clip(t - h), clip(t + h));
                let p = self.locus(id, t)?;
                let slope = if x == t || y == t {
                    // Einseitig, zweiter Ordnung.
                    let k = if x == t { h } else { -h };
                    let (q, r) = (self.locus(id, t + k)?, self.locus(id, t + 2.0 * k)?);
                    (q * 4.0 - p * 3.0 - r) / (2.0 * k)
                } else {
                    (self.locus(id, y)? - self.locus(id, x)?) / (y - x)
                };
                Ok((p, slope))
            };
            return self.fitted(e, course, &jet);
        }
        let (sa, sb) = (
            Sheet::new(Track::Exact(sa.clone())),
            Sheet::new(Track::Exact(sb.clone())),
        );
        let jet = |t: f64, near: DVec3| -> Result<Jet, FaceOpError> {
            let (c, dir, bend, speed) = Self::frame_at(e, t);
            let (by, change) = self.goal(e, t, points);
            let goal = c + dir * by;
            let p = meet(near, [&|x| sa.at(x), &|x| sb.at(x), &plane_at(goal, dir)])
                .ok_or(FaceOpError::Topology)?;
            let along = sa.at(p).1.cross(sb.at(p).1);
            let want = speed + change - (p - c).dot(bend);
            Ok((p, along * (want / along.dot(dir))))
        };
        self.fitted(e, course, &jet)
    }

    /// Kubische Kurve durch genaue Punkte und Ableitungen, verfeinert, bis sie dazwischen stimmt.
    fn fitted(
        &self,
        e: &Edge,
        course: &Course,
        jet: &dyn Fn(f64, DVec3) -> Result<Jet, FaceOpError>,
    ) -> Result<Vec<Seg>, FaceOpError> {
        let at = |i: usize| site(e, i);
        let mut nodes: Vec<(f64, Jet)> = Vec::new();
        for (i, p) in course.samples.iter().enumerate() {
            nodes.push((at(i), jet(at(i), *p)?));
        }
        // An den Knoten der alten Kurve kann die Krümmung springen.
        if let Curve::Nurbs(c) = &e.curve {
            let (lo, hi) = (e.t0.min(e.t1), e.t0.max(e.t1));
            for k in c.knots().knots() {
                let small = 1e-6 * (hi - lo);
                if *k > lo && *k < hi && !nodes.iter().any(|n| (n.0 - k).abs() < small) {
                    let i = nodes.partition_point(|n| (n.0 < *k) == (e.t1 > e.t0));
                    let near = hermite(&nodes[i - 1], &nodes[i], *k);
                    nodes.insert(i, (*k, jet(*k, near)?));
                }
            }
        }
        if e.start == e.end {
            let last = nodes.len() - 1;
            nodes[last].1 = (nodes[0].1.0, nodes[last].1.1);
        }
        let mut done: Vec<(f64, Jet)> = vec![nodes[0]];
        let mut open: Vec<(f64, Jet)> = nodes[1..].iter().rev().copied().collect();
        while let Some(next) = open.last().copied() {
            budget::check()?;
            let last = done[done.len() - 1];
            let mut good = true;
            let mut middle = None;
            for s in [0.5, 0.25, 0.75] {
                let t = last.0 + (next.0 - last.0) * s;
                let near = hermite(&last, &next, t);
                let j = jet(t, near)?;
                good &= j.0.distance(near) <= EDGE_TOL;
                if s == 0.5 {
                    middle = Some((t, j));
                }
                if !good {
                    break;
                }
            }
            match middle {
                Some(m) if !good => open.push(m),
                _ => {
                    done.push(next);
                    open.pop();
                }
            }
            if done.len() + open.len() > MAX_SPANS {
                return Err(FaceOpError::Topology);
            }
        }
        // Durchgehend steigende Parameter.
        let turned = e.t1 < e.t0;
        if turned {
            done.reverse();
        }
        let last = done.len() - 1;
        let (mut knots, mut control) = (vec![done[0].0; 4], vec![]);
        for (i, (t, (p, d))) in done.iter().enumerate() {
            if i > 0 {
                control.push(*p - *d * ((t - done[i - 1].0) / 3.0));
            } else {
                control.push(*p);
            }
            if i < last {
                control.push(*p + *d * ((done[i + 1].0 - t) / 3.0));
            } else {
                control.push(*p);
            }
            if i > 0 && i < last {
                knots.extend([*t, *t]);
            }
        }
        knots.extend([done[last].0; 4]);
        let weights = vec![1.0; control.len()];
        let curve =
            NurbsCurve::new(3, knots, control, weights).map_err(|_| FaceOpError::Topology)?;
        Ok(vec![Seg::new(Curve::nurbs(curve), e.t0, e.t1)])
    }

    /// Jede neue Fläche liegt überall genau um ihren Versatz neben ihrer alten, auch neben deren
    /// übrigen Stücken: Sonst läuft sie in sich selbst.
    fn check_distance(&self, out: &Solid) -> Result<(), FaceOpError> {
        const GRID: usize = 8;
        // `sew` behält die Reihenfolge der Flächen.
        for ((old, _), (new, f)) in self.solid.faces.iter().zip(out.faces.iter()) {
            let (want, base) = (self.natural(old, 1.0), &self.bases[&old]);
            let (Some(r), false) = (&f.patch, want == 0.0) else {
                continue;
            };
            let g = face_geom(out, new);
            let polys = face_polys(&g);
            for i in 0..GRID {
                budget::check()?;
                for j in 0..GRID {
                    let at =
                        |a: f64, b: f64, k: usize| a + (b - a) * (k as f64 + 0.5) / GRID as f64;
                    let (u, v) = (at(r.u0, r.u1, i), at(r.v0, r.v1, j));
                    if winding_containment(&g, &polys, (u, v)) == Containment::Inside
                        && (base.implicit(f.surface.point(u, v)) - want).abs() > OFF
                    {
                        return Err(FaceOpError::Topology);
                    }
                }
            }
        }
        Ok(())
    }

    /// Flächen, die nicht aneinander grenzen, treffen sich nicht. Unveränderte Paare zählen nicht.
    fn check_apart(&self, pieces: &[Piece]) -> Result<(), FaceOpError> {
        let ids: Vec<Id<Face>> = self.solid.faces.iter().map(|(id, _)| id).collect();
        let free = pieces
            .iter()
            .any(|p| matches!(p.surface, Surface::Nurbs(_)));
        let wide = pipeline_tol(self.tol, free);
        let beside = |a: Id<Face>, b: Id<Face>| {
            self.uses
                .iter()
                .any(|u| u.iter().any(|x| x.0 == a) && u.iter().any(|x| x.0 == b))
        };
        for i in 0..ids.len() {
            for j in 0..i {
                let still = (self.shift)(ids[i]) == 0.0 && (self.shift)(ids[j]) == 0.0;
                if still || beside(ids[i], ids[j]) {
                    continue;
                }
                budget::check()?;
                if crossing(&pieces[i], &pieces[j], self.tol, &wide) != Crossing::Clear {
                    return Err(FaceOpError::Topology);
                }
            }
        }
        Ok(())
    }
}

fn loops(f: &Face) -> impl Iterator<Item = &Loop> {
    std::iter::once(&f.outer).chain(&f.inner)
}

/// Parameter des Stützpunkts `i`; die Enden genau.
fn site(e: &Edge, i: usize) -> f64 {
    match i {
        SITES => e.t1,
        _ => e.t0 + (e.t1 - e.t0) * i as f64 / SITES as f64,
    }
}

fn extent(points: &[DVec3]) -> f64 {
    let (lo, hi) = points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    (hi - lo).length()
}

fn hermite(a: &(f64, Jet), b: &(f64, Jet), t: f64) -> DVec3 {
    let h = b.0 - a.0;
    let s = (t - a.0) / h;
    let (p, m) = a.1;
    let (q, n) = b.1;
    p * (1.0 + 2.0 * s) * (1.0 - s) * (1.0 - s)
        + m * h * s * (1.0 - s) * (1.0 - s)
        + q * s * s * (3.0 - 2.0 * s)
        + n * h * s * s * (s - 1.0)
}

/// Gerade oder Kreis durch die Stützpunkte einer versetzten Geraden oder eines Kreises.
fn plain(e: &Edge, p: &[DVec3]) -> Option<Curve> {
    let c = match &e.curve {
        Curve::Line { .. } => Curve::Line {
            origin: p[0],
            dir: (p[p.len() - 1] - p[0]).try_normalize()?,
        },
        Curve::Circle { frame, .. } => {
            let l = frame.to_local(p[p.len() / 2]);
            Curve::Circle {
                frame: Frame {
                    origin: frame.origin + frame.z * l.z,
                    ..*frame
                },
                radius: l.x.hypot(l.y),
            }
        }
        _ => return None,
    };
    let on = |q: &DVec3| c.point(c.project(*q)).distance(*q) <= ON_CURVE;
    p.iter().all(on).then_some(c)
}

/// Schließt sich der Körper nicht, hat sich seine Form zu sehr geändert.
fn broken(e: BooleanError) -> FaceOpError {
    match e {
        BooleanError::Cancelled => FaceOpError::Cancelled,
        _ => FaceOpError::Topology,
    }
}
