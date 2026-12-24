//! Die Hülle eines Körpers, nachdem einzelne Flächen neue Träger bekommen haben (Teilprojekt 13,
//! Entwurf §7.1). Jede Kante wird zur Schnittkurve der neuen Träger ihrer beiden Flächen. Die Ringe
//! dürfen sich dabei umstülpen: Material ist, wo die Umlaufzahl der Hülle positiv ist.

use super::carrier::smooth_between;
use super::error::FaceOpError;

use crate::boolean::{
    CurveSurface, Seg, SurfaceIntersection, curve_surface_roots, face_probe_point,
    intersect_surfaces,
};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, HalfEdge, Solid, Vertex, edge_uses};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, PI, Tolerance};

/// Proben je Kante, an denen die neue Schnittkurve verfolgt wird.
const TRACK_SAMPLES: usize = 8;
/// Erste und kleinste Schrittweite beim Verfolgen eines Punkts von der alten zur neuen Lage.
const FIRST_STEP: f64 = 1.0 / 16.0;
const LAST_STEP: f64 = 1.0 / 2048.0;
/// So genau (mm) müssen ein ganzer und zwei halbe Schritte übereinstimmen.
const STEP_AGREES: f64 = 1e-6;
/// Abstand (mm), bis zu dem ein verfolgter Punkt als Punkt der neuen Kurve gilt.
const ON_CURVE: f64 = 1e-5;
/// Abschnitte eines Bogens je Vollkreis im Parameterraum; in der Nähe wird weiter halbiert.
const ARC_SPANS: f64 = 96.0;
/// Halbierungen eines Abschnitts neben dem geprüften Punkt.
const MAX_HALVINGS: usize = 24;

/// Die Lage eines Trägers unterwegs: `s` = 0 alt, 1 neu.
pub(crate) trait Path {
    /// Der Träger der Fläche bei `s`.
    fn surface(&self, face: Id<Face>, s: f64) -> Option<Surface>;
    fn moves(&self, face: Id<Face>) -> bool;
    fn is_round(&self, face: Id<Face>) -> bool;
    /// Eine Rundung, deren Radius auf 0 gesunken ist: ihre Stützflächen treffen sich scharf.
    fn sharpened(&self, face: Id<Face>) -> Option<[Id<Face>; 2]>;
    /// −1, wenn die natürliche Normale des Trägers bei `s` andersherum zeigt als am Anfang.
    fn turn(&self, face: Id<Face>, s: f64) -> f64;
    /// Wohin die Bewegung einer gekrümmten Fläche einen Punkt und eine Richtung auf ihr mitnimmt;
    /// `None`: Er bleibt, wo er ist.
    fn carry(&self, face: Id<Face>, p: DVec3, along: DVec3, s: f64) -> Option<(DVec3, DVec3)>;
    /// Bleiben gerade Kanten gerade?
    fn keeps_lines(&self) -> bool;
}

/// Ein Stück Rand einer Fläche in Durchlaufrichtung, mit seinem Verlauf im Parameterraum.
struct Border {
    seg: Seg,
    uv: Vec<DVec2>,
}

pub(crate) struct HullFace {
    pub id: Id<Face>,
    pub surface: Surface,
    pub tag: Option<FaceTag>,
    sense: f64,
    borders: Vec<Border>,
    /// Umlaufzahl am Bezugsort der Zählung (Pol der Kugel, Nahtpunkt des Torus).
    base: i32,
    /// Kurven, an denen die Fläche glatt in einen Nachbarn übergeht.
    pub touching: Vec<Curve>,
}

pub(crate) struct Hull {
    pub faces: Vec<HullFace>,
}

pub(super) fn no_contact() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-no-contact"))
}

fn crowded_corner() -> FaceOpError {
    FaceOpError::Unsupported(tr!("kernel-face-op-corner"))
}

/// Lösung dreier Bedingungen `implicit = 0` nahe `p` (Newton).
pub(crate) fn meet(mut p: DVec3, surfaces: [&Surface; 3]) -> Option<DVec3> {
    let value = |p: DVec3| surfaces.map(|s| s.implicit(p));
    let size = |v: [f64; 3]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let mut r = value(p);
    for _ in 0..40 {
        let [a, b, c] = surfaces.map(|s| {
            let (u, v) = s.project(p);
            s.normal(u, v)
        });
        let det = a.dot(b.cross(c));
        if !det.is_finite() || det.abs() < 1e-7 {
            return None;
        }
        let step = (b.cross(c) * r[0] + c.cross(a) * r[1] + a.cross(b) * r[2]) / det;
        // Gedämpft, solange der volle Schritt nichts verbessert.
        let mut k = 1.0;
        let (mut q, mut next) = (p - step, value(p - step));
        while size(next) > size(r) && size(r) > 1e-9 && k > 1e-3 {
            k *= 0.5;
            q = p - step * k;
            next = value(q);
        }
        let done = (q - p).length() <= 1e-13 * (1.0 + p.length());
        (p, r) = (q, next);
        if done {
            break;
        }
    }
    (size(r) <= 1e-9 * (1.0 + p.length())).then_some(p)
}

/// Verfolgt `p` stetig von `s` = 0 bis 1. `None`: Die Träger treffen sich unterwegs nicht mehr.
fn track(p: DVec3, at: &dyn Fn(f64) -> Option<[Surface; 3]>) -> Option<DVec3> {
    let step_to = |p: DVec3, s: f64| {
        let [a, b, c] = at(s)?;
        meet(p, [&a, &b, &c])
    };
    let mut p = step_to(p, 0.0)?;
    let (mut s, mut ds) = (0.0, FIRST_STEP);
    while s < 1.0 {
        let to = (s + ds).min(1.0);
        let whole = step_to(p, to);
        let halves = step_to(p, 0.5 * (s + to)).and_then(|q| step_to(q, to));
        match (whole, halves) {
            (Some(a), Some(b)) if a.distance(b) <= STEP_AGREES => {
                (p, s) = (b, to);
                ds *= 2.0;
            }
            _ => {
                ds *= 0.5;
                if ds < LAST_STEP {
                    return None;
                }
            }
        }
    }
    Some(p)
}

/// Neue Lage einer Ecke für die Kanten zwischen je zwei ihrer Flächen.
enum Corner {
    /// Eine Lage für alle Kanten.
    One(DVec3),
    /// Zwei Lagen; die Kante zwischen `a` und `b` nimmt die, deren Flächen beide enthalten.
    Split([(Vec<Id<Face>>, DVec3); 2]),
    /// Naht einer Drehfläche: Die Ecke liegt nur auf einem Ring.
    Free,
}

impl Corner {
    fn at(&self, a: Id<Face>, b: Id<Face>) -> Option<DVec3> {
        match self {
            Corner::One(p) => Some(*p),
            Corner::Split(two) => two
                .iter()
                .find(|(f, _)| f.contains(&a) && f.contains(&b))
                .map(|(_, p)| *p),
            Corner::Free => None,
        }
    }
}

struct Builder<'a> {
    solid: &'a Solid,
    path: &'a dyn Path,
    tol: &'a Tolerance,
    /// Endgültiger Träger je Fläche; `None`: verschwunden (Radius ≤ 0).
    last: Vec<Option<Surface>>,
    /// Die beiden Flächen jeder Kante (gleich an einer Naht).
    pairs: Vec<Option<(Id<Face>, Id<Face>)>>,
    /// Glatte Kanten.
    smooth: Vec<bool>,
    /// Kanten am Ende einer scharf gewordenen Rundung; sie schrumpfen auf einen Punkt.
    shrunk: Vec<bool>,
}

impl Hull {
    pub(crate) fn new(
        solid: &Solid,
        path: &dyn Path,
        tol: &Tolerance,
    ) -> Result<Hull, FaceOpError> {
        let mut pairs: Vec<Option<(Id<Face>, Id<Face>)>> = edge_uses(solid)
            .iter()
            .map(|u| match u[..] {
                [(a, ..), (b, ..)] => Some((a, b)),
                _ => None,
            })
            .collect();
        let mut smooth = vec![false; pairs.len()];
        let mut shrunk = vec![false; pairs.len()];
        for (i, pair) in pairs.iter_mut().enumerate() {
            let Some((a, b)) = *pair else { continue };
            if a == b {
                continue;
            }
            let gone = [(a, b), (b, a)]
                .into_iter()
                .find_map(|(r, f)| Some((path.sharpened(r)?, f)));
            match gone {
                Some((two, f)) if two.contains(&f) => *pair = Some((two[0], two[1])),
                Some(_) => shrunk[i] = true,
                None => smooth[i] = smooth_between(solid, Id::from_index(i), a, b, tol),
            }
        }
        let mut last: Vec<Option<Surface>> = solid
            .faces
            .iter()
            .map(|(id, _)| path.surface(id, 1.0))
            .collect();
        // Schließt sich der Bogen eines Langlochs, verschwindet die ganze glatte Kette.
        let mut todo: Vec<Id<Face>> = solid
            .faces
            .iter()
            .map(|(id, _)| id)
            .filter(|f| last[f.index()].is_none() && path.sharpened(*f).is_none())
            .collect();
        while let Some(gone) = todo.pop() {
            for (i, pair) in pairs.iter().enumerate() {
                let next = match *pair {
                    Some((a, b)) if smooth[i] && a == gone => b,
                    Some((a, b)) if smooth[i] && b == gone => a,
                    _ => continue,
                };
                if !path.is_round(next) && last[next.index()].take().is_some() {
                    todo.push(next);
                }
            }
        }
        Builder {
            solid,
            path,
            tol,
            last,
            pairs,
            smooth,
            shrunk,
        }
        .build()
    }

    /// Umlaufzahl der Hülle um `p`. Ein Strahl kann eine Kante streifen; es zählt deshalb erst,
    /// worin zwei Richtungen übereinstimmen.
    pub(crate) fn winding(&self, p: DVec3) -> i32 {
        const DIRS: [DVec3; 7] = [
            DVec3::new(0.3713, 0.5171, 0.7711),
            DVec3::new(-0.6137, 0.2719, 0.7412),
            DVec3::new(0.4391, -0.8117, 0.3853),
            DVec3::new(-0.2371, -0.3413, -0.9095),
            DVec3::new(0.8821, 0.1973, -0.4277),
            DVec3::new(-0.7919, 0.5923, -0.1487),
            DVec3::new(0.1291, 0.9437, -0.3047),
        ];
        let mut seen: Vec<i32> = Vec::new();
        for d in DIRS {
            let w = self.along(p, d.normalize());
            if seen.contains(&w) {
                return w;
            }
            seen.push(w);
        }
        seen[0]
    }

    /// Zeigt eine Fläche des Ergebnisses andersherum als die Fläche, aus der sie stammt?
    pub(crate) fn turned(&self, body: &Solid, tol: &Tolerance) -> bool {
        body.faces.iter().any(|(id, f)| {
            face_probe_point(body, id, tol).is_some_and(|q| {
                let now = crate::blend::topo::outward_normal(f, q);
                let mut from = self.faces.iter().filter(|h| h.covers(q, tol)).peekable();
                from.peek().is_some()
                    && from.all(|h| {
                        let (u, v) = h.surface.project(q);
                        h.surface.normal(u, v).dot(now) * h.sense < 0.0
                    })
            })
        })
    }

    fn along(&self, p: DVec3, dir: DVec3) -> i32 {
        let mut sum = 0;
        for f in &self.faces {
            for q in f.hits(p, dir) {
                let (u, v) = f.surface.project(q);
                let w = f.turns(DVec2::new(u, v));
                if w != 0 {
                    let out = f.surface.normal(u, v).dot(dir) * f.sense;
                    sum += if out > 0.0 { w } else { -w };
                }
            }
        }
        sum
    }
}

impl Builder<'_> {
    fn build(&self) -> Result<Hull, FaceOpError> {
        let corners = self.corners()?;
        let mut segs: Vec<Option<Seg>> = Vec::with_capacity(self.solid.edges.len());
        for (eid, e) in self.solid.edges.iter() {
            segs.push(self.edge(eid, e, &corners)?);
        }
        let mut faces = Vec::new();
        for (id, f) in self.solid.faces.iter() {
            let Some(surface) = self.last[id.index()].clone() else {
                continue;
            };
            let sense = natural_sense(f) * self.path.turn(id, 1.0);
            let mut list: Vec<Seg> = Vec::new();
            for lp in std::iter::once(&f.outer).chain(&f.inner) {
                if !self.solid.is_vertex_loop(lp) {
                    self.border(id, &lp.half_edges, &segs, &mut list)?;
                }
            }
            let whole = matches!(surface, Surface::Sphere { .. } | Surface::Torus { .. });
            if list.is_empty() && !whole {
                continue;
            }
            let mut face = HullFace {
                id,
                surface,
                tag: f.tag.clone(),
                sense,
                borders: Vec::new(),
                base: 0,
                touching: self.touching(id, f, &segs),
            };
            face.borders = list
                .into_iter()
                .map(|s| Border::new(s, &face.surface))
                .collect();
            if whole {
                face.base = self.base(id, f, &face);
            }
            faces.push(face);
        }
        Ok(Hull { faces })
    }

    /// Umlaufzahl am Bezugsort. Sie bleibt beim Bewegen gleich; hat die Fläche eine andere Art
    /// bekommen, zählt der Punkt, der dem Inneren der alten am nächsten liegt.
    fn base(&self, id: Id<Face>, f: &Face, new: &HullFace) -> i32 {
        let Some(q) = face_probe_point(self.solid, id, self.tol) else {
            return 1;
        };
        let same = std::mem::discriminant(&f.surface) == std::mem::discriminant(&new.surface);
        if same {
            let (u, v) = f.surface.project(q);
            return 1 - HullFace::of(self.solid, id).turns(DVec2::new(u, v));
        }
        let (u, v) = new.surface.project(q);
        1 - new.turns(DVec2::new(u, v))
    }

    fn touching(&self, id: Id<Face>, f: &Face, segs: &[Option<Seg>]) -> Vec<Curve> {
        let loops = std::iter::once(&f.outer).chain(&f.inner);
        loops
            .filter(|lp| !self.solid.is_vertex_loop(lp))
            .flat_map(|lp| &lp.half_edges)
            .map(|h| h.edge.index())
            .filter(|e| self.smooth[*e] && self.pairs[*e] != Some((id, id)))
            .filter_map(|e| Some(segs[e].as_ref()?.curve.clone()))
            .collect()
    }

    /// Hängt die neuen Randstücke einer Schleife an. Wo sich eine Ecke geteilt hat, schließt ein
    /// gerades Stück die Lücke.
    fn border(
        &self,
        id: Id<Face>,
        half: &[HalfEdge],
        segs: &[Option<Seg>],
        out: &mut Vec<Seg>,
    ) -> Result<(), FaceOpError> {
        let mut lost = false;
        let mut kept: Vec<(Seg, HalfEdge)> = Vec::new();
        for he in half {
            if self.pairs[he.edge.index()] == Some((id, id)) {
                continue;
            }
            match &segs[he.edge.index()] {
                Some(s) if he.forward => kept.push((s.clone(), *he)),
                Some(s) => kept.push((s.reversed(), *he)),
                None if self.is_ring(&self.solid.edges[he.edge])
                    || self.shrunk[he.edge.index()] => {}
                None => lost = true,
            }
        }
        // Verschwindet eine Fläche, die nur ein Stück dieser Schleife berandet, bliebe sie offen.
        if lost {
            return if kept.is_empty() {
                Ok(())
            } else {
                Err(no_contact())
            };
        }
        for i in 0..kept.len() {
            let (s, he) = &kept[i];
            let (next, to) = &kept[(i + 1) % kept.len()];
            out.push(s.clone());
            let joined = self.solid.half_edge_end(*he) == self.solid.half_edge_start(*to);
            let (a, b) = (s.end(), next.start());
            if joined
                && !self.is_ring(&self.solid.edges[he.edge])
                && a.distance(b) > self.tol.linear
            {
                let plane = matches!(self.last[id.index()], Some(Surface::Plane { .. }));
                if !plane {
                    return Err(crowded_corner());
                }
                out.push(Seg::new(
                    Curve::Line {
                        origin: a,
                        dir: (b - a).normalize(),
                    },
                    0.0,
                    a.distance(b),
                ));
            }
        }
        Ok(())
    }

    fn is_ring(&self, e: &Edge) -> bool {
        e.start == e.end
    }

    /// Die Träger der Flächen bei `s`.
    fn surfaces(&self, faces: [Id<Face>; 3], s: f64) -> Option<[Surface; 3]> {
        let [a, b, c] = faces.map(|f| self.path.surface(f, s));
        Some([a?, b?, c?])
    }

    /// Neue Lage aller Ecken.
    fn corners(&self) -> Result<Vec<Corner>, FaceOpError> {
        let mut around: Vec<Vec<Id<Edge>>> = vec![Vec::new(); self.solid.vertices.len()];
        for (eid, e) in self.solid.edges.iter() {
            around[e.start.index()].push(eid);
            if e.end != e.start {
                around[e.end.index()].push(eid);
            }
        }
        self.solid
            .vertices
            .iter()
            .map(|(vid, v)| self.corner(v.point, &around[vid.index()]))
            .collect()
    }

    fn corner(&self, p: DVec3, edges: &[Id<Edge>]) -> Result<Corner, FaceOpError> {
        let edges: Vec<Id<Edge>> = edges
            .iter()
            .copied()
            .filter(|e| !self.shrunk[e.index()])
            .collect();
        let pairs: Vec<(Id<Face>, Id<Face>)> = edges
            .iter()
            .filter_map(|e| self.pairs[e.index()])
            .filter(|(a, b)| a != b)
            .collect();
        let mut faces: Vec<Id<Face>> = Vec::new();
        for (a, b) in &pairs {
            for f in [a, b] {
                if !faces.contains(f) {
                    faces.push(*f);
                }
            }
        }
        if !faces.iter().any(|f| self.path.moves(*f)) {
            return Ok(Corner::One(p));
        }
        if faces.len() < 3 {
            return Ok(Corner::Free);
        }
        let touching: Vec<(Id<Face>, Id<Face>)> = edges
            .iter()
            .filter(|e| self.smooth[e.index()])
            .filter_map(|e| self.pairs[e.index()])
            .collect();
        if !touching.is_empty() {
            return self.smooth_corner(p, &faces, &touching);
        }
        // Verschwindet eine der Flächen, verschwinden ihre Kanten; die Ecke wird nicht gebraucht.
        if faces.iter().any(|f| self.last[f.index()].is_none()) {
            return Ok(Corner::Free);
        }
        let solve = |f: [Id<Face>; 3]| track(p, &|s| self.surfaces(f, s));
        if let [a, b, c] = faces[..] {
            return Ok(Corner::One(solve([a, b, c]).ok_or_else(no_contact)?));
        }
        let ring = self.around_corner(&pairs).ok_or_else(crowded_corner)?;
        let n = ring.len();
        let found: Vec<Option<DVec3>> = (0..n)
            .map(|i| solve([ring[i], ring[(i + 1) % n], ring[(i + 2) % n]]))
            .collect();
        if let Some(q) = found.iter().flatten().next()
            && found.iter().flatten().count() == n
            && found
                .iter()
                .flatten()
                .all(|r| r.distance(*q) <= self.tol.linear)
        {
            return Ok(Corner::One(*q));
        }
        if n != 4 {
            return Err(crowded_corner());
        }
        // Zwei Möglichkeiten: Flächen 0 und 2 oder 1 und 3 bekommen eine gemeinsame Kante. An einer
        // erhabenen Ecke gilt die, deren Punkte hinter allen vier Flächen liegen, sonst umgekehrt.
        let side = self.corner_side(p, &ring).ok_or_else(crowded_corner)?;
        let out = |f: Id<Face>, q: DVec3| {
            let sense = natural_sense(&self.solid.faces[f]) * self.path.turn(f, 1.0);
            self.last[f.index()]
                .as_ref()
                .map_or(0.0, |s| s.implicit(q) * sense)
        };
        for k in 0..2 {
            let (Some(a), Some(b)) = (found[k], found[k + 2]) else {
                continue;
            };
            let slack = self.tol.linear;
            if out(ring[(k + 3) % 4], a) * side <= slack && out(ring[k + 1], b) * side <= slack {
                let of = |i: usize| (0..3).map(|j| ring[(i + j) % 4]).collect();
                return Ok(Corner::Split([(of(k), a), (of(k + 2), b)]));
            }
        }
        Err(crowded_corner())
    }

    /// Ecke an einer glatten Kante. Flächen, die sich berühren, bestimmen zusammen keine Lage; dazu
    /// kommt je glatter Kante die Fläche quer durch sie. Es zählen die drei, die am steilsten
    /// zueinander stehen; alle übrigen müssen am Ziel dazu passen.
    fn smooth_corner(
        &self,
        p: DVec3,
        faces: &[Id<Face>],
        touching: &[(Id<Face>, Id<Face>)],
    ) -> Result<Corner, FaceOpError> {
        if faces.iter().any(|f| self.last[f.index()].is_none()) {
            return Ok(Corner::Free);
        }
        let n = faces.len();
        let count = n + touching.len();
        let at = |i: usize, s: f64| {
            if i < n {
                self.path.surface(faces[i], s)
            } else {
                let (a, b) = touching[i - n];
                contact_surface(
                    &self.path.surface(a, s)?,
                    &self.path.surface(b, s)?,
                    self.tol,
                )
            }
        };
        let normals: Vec<Option<DVec3>> = (0..count)
            .map(|i| {
                let s = at(i, 0.0)?;
                let (u, v) = s.project(p);
                Some(s.normal(u, v))
            })
            .collect();
        let mut best = (1e-3, [0; 3]);
        for i in 0..count {
            for j in 0..i {
                for k in 0..j {
                    if let (Some(a), Some(b), Some(c)) = (normals[i], normals[j], normals[k]) {
                        let det = a.dot(b.cross(c)).abs();
                        if det > best.0 + 1e-6 {
                            best = (det, [i, j, k]);
                        }
                    }
                }
            }
        }
        let [i, j, k] = best.1;
        if i == j {
            return Ok(Corner::Free);
        }
        let q = track(p, &|s| Some([at(i, s)?, at(j, s)?, at(k, s)?]))
            .ok_or(FaceOpError::RoundTooBig)?;
        let fits = faces.iter().all(|f| {
            self.last[f.index()]
                .as_ref()
                .is_some_and(|s| s.implicit(q).abs() <= ON_CURVE)
        });
        if fits {
            Ok(Corner::One(q))
        } else {
            Err(FaceOpError::Unsupported(tr!("kernel-face-op-corner-radii")))
        }
    }

    /// Die Flächen um eine Ecke der Reihe nach; `None`, wenn sie keinen einfachen Kreis bilden.
    fn around_corner(&self, pairs: &[(Id<Face>, Id<Face>)]) -> Option<Vec<Id<Face>>> {
        let mut left = pairs.to_vec();
        let (first, mut at) = left.pop()?;
        let mut ring = vec![first];
        while at != first {
            if ring.contains(&at) {
                return None;
            }
            ring.push(at);
            let i = left.iter().position(|(a, b)| *a == at || *b == at)?;
            let (a, b) = left.swap_remove(i);
            at = if a == at { b } else { a };
        }
        left.is_empty().then_some(ring)
    }

    /// 1: erhabene Ecke (alle Kanten außen), −1: einspringende Ecke, `None`: gemischt.
    fn corner_side(&self, p: DVec3, ring: &[Id<Face>]) -> Option<f64> {
        let normal = |f: Id<Face>| crate::blend::topo::outward_normal(&self.solid.faces[f], p);
        let n: Vec<DVec3> = ring.iter().map(|f| normal(*f)).collect();
        let axis = n.iter().sum::<DVec3>().try_normalize()?;
        // Die Kante zwischen zwei Nachbarn, von der Ecke weg in den Körper hinein bzw. heraus.
        let mut side = None;
        for i in 0..n.len() {
            let (a, b) = (n[i], n[(i + 1) % n.len()]);
            let edge = a.cross(b);
            let edge = edge * -edge.dot(axis).signum();
            let real = self.solid.edges.iter().find_map(|(eid, e)| {
                let (x, y) = self.pairs[eid.index()]?;
                let both = (x == ring[i] && y == ring[(i + 1) % n.len()])
                    || (y == ring[i] && x == ring[(i + 1) % n.len()]);
                if !both {
                    return None;
                }
                let (s, t) = (e.curve.point(e.t0), e.curve.point(e.t1));
                if s.distance(p) <= self.tol.linear {
                    Some(t - s)
                } else if t.distance(p) <= self.tol.linear {
                    Some(s - t)
                } else {
                    None
                }
            })?;
            let here = real.dot(edge).signum();
            if *side.get_or_insert(here) != here {
                return None;
            }
        }
        side
    }

    /// Die neue Kante; `None`, wenn sie verschwindet.
    fn edge(
        &self,
        eid: Id<Edge>,
        e: &Edge,
        corners: &[Corner],
    ) -> Result<Option<Seg>, FaceOpError> {
        let old = Seg::new(e.curve.clone(), e.t0, e.t1);
        let Some((a, b)) = self.pairs[eid.index()] else {
            return if e.is_point() {
                Ok(None)
            } else {
                Err(crowded_corner())
            };
        };
        if a == b || self.shrunk[eid.index()] {
            return Ok(None);
        }
        let smooth = self.smooth[eid.index()];
        let (Some(sa), Some(sb)) = (&self.last[a.index()], &self.last[b.index()]) else {
            return Ok(None);
        };
        let still = !self.path.moves(a) && !self.path.moves(b);
        let ring = self.is_ring(e);
        if still && ring {
            return Ok(Some(old));
        }
        let ends = [e.start, e.end].map(|v| corners[v.index()].at(a, b));
        if still && ends[0] == Some(old.start()) && ends[1] == Some(old.end()) {
            return Ok(Some(old));
        }
        // Zwischenpunkte zeigen, auf welchem Weg der Bogen vom Anfang zum Ende läuft.
        let straight = matches!(e.curve, Curve::Line { .. }) && (still || self.path.keeps_lines());
        let inner = if straight && !ring { 0 } else { TRACK_SAMPLES };
        let mut points: Vec<DVec3> = Vec::new();
        for i in 0..=inner.max(1) {
            let f = i as f64 / inner.max(1) as f64;
            if ring && i == inner {
                break;
            }
            let known = match i {
                0 => ends[0],
                _ if i == inner.max(1) => ends[1],
                _ => None,
            };
            let q = match known {
                Some(q) => Some(q),
                None if still => Some(old.at(f)),
                None => self.slide((a, b), smooth, old.at(f), old.tangent_at(f)),
            };
            match q {
                Some(q) => points.push(q),
                // Ein ganzer Ring darf verschwinden (Kegel hinter der Spitze).
                None if ring => return Ok(None),
                None => return Err(no_contact()),
            }
        }
        if ring
            && points
                .iter()
                .all(|p| p.distance(points[0]) <= self.tol.linear)
        {
            return Ok(None);
        }
        let curve = if still {
            e.curve.clone()
        } else {
            let contact = smooth.then(|| contact_surface(sa, sb, self.tol)).flatten();
            let tries = match &contact {
                Some(c) => vec![(sa, c), (sb, c)],
                None => vec![(sa, sb)],
            };
            tries
                .into_iter()
                .find_map(|(x, y)| {
                    let SurfaceIntersection::Curves(cs) = intersect_surfaces(x, y, self.tol) else {
                        return None;
                    };
                    cs.into_iter().find(|c| {
                        points
                            .iter()
                            .all(|p| c.point(c.project(*p)).distance(*p) <= ON_CURVE)
                    })
                })
                .ok_or_else(no_contact)?
        };
        // Läuft eine Kante neben einer Rundung rückwärts, haben sich zwei Rundungen überholt.
        if !ring && !smooth && [e.start, e.end].iter().any(|v| self.at_round(*v)) {
            let chord = points[points.len() - 1] - points[0];
            if chord.dot(old.tangent_at(0.5).normalize_or_zero()) < -self.tol.linear {
                return Err(FaceOpError::RoundTooBig);
            }
        }
        Ok(Some(seg_through(curve, &points, ring)))
    }

    /// Liegt an der Ecke eine glatte Kante einer Rundung?
    fn at_round(&self, v: Id<Vertex>) -> bool {
        self.solid.edges.iter().any(|(eid, e)| {
            self.smooth[eid.index()]
                && (e.start == v || e.end == v)
                && self.pairs[eid.index()]
                    .is_some_and(|(a, b)| self.path.is_round(a) || self.path.is_round(b))
        })
    }

    /// Verfolgt einen Punkt einer Kante quer zu ihrer Richtung. Neben einer Rundung und
    /// auf einer bewegten gekrümmten Fläche wandert die Querebene mit.
    fn slide(
        &self,
        (a, b): (Id<Face>, Id<Face>),
        smooth: bool,
        p: DVec3,
        along: DVec3,
    ) -> Option<DVec3> {
        let along = along.try_normalize()?;
        let rank = |f: &Id<Face>| match self.last[f.index()] {
            Some(Surface::Sphere { .. }) => 0,
            Some(Surface::Cylinder { .. }) => 1,
            _ => 2,
        };
        let mut guides = [a, b];
        guides.sort_by_key(rank);
        track(p, &|s| {
            let (q, n) = guides
                .iter()
                .find_map(|f| self.path.carry(*f, p, along, s))
                .unwrap_or((p, along));
            let across = Surface::Plane {
                frame: planora_math::Frame::from_origin_normal(q, n),
            };
            let (x, y) = (self.path.surface(a, s)?, self.path.surface(b, s)?);
            if smooth {
                let c = contact_surface(&x, &y, self.tol)?;
                let flat = matches!(x, Surface::Plane { .. } | Surface::Cylinder { .. });
                Some([if flat { x } else { y }, c, across])
            } else {
                Some([x, y, across])
            }
        })
    }
}

/// Die Fläche quer durch die Kurve, an der sich `a` und `b` glatt berühren: beide schneiden sie dort
/// steil, sodass sich die Kurve damit bestimmen lässt. `None`: keine bekannte Lage.
pub(crate) fn contact_surface(a: &Surface, b: &Surface, tol: &Tolerance) -> Option<Surface> {
    use Surface::{Cone, Cylinder, Plane, Sphere, Torus};
    let plane = |origin: DVec3, normal: DVec3| {
        Some(Plane {
            frame: planora_math::Frame::from_origin_normal(origin, normal.try_normalize()?),
        })
    };
    let parallel = |x: DVec3, y: DVec3| x.cross(y).length() <= 1e-6;
    match (a, b) {
        (Cylinder { frame, .. } | Cone { frame, .. }, Plane { frame: p }) => {
            plane(frame.origin, frame.z.cross(p.z))
        }
        (Cylinder { frame: f, .. }, Cylinder { frame: g, .. }) if parallel(f.z, g.z) => {
            plane(f.origin, f.z.cross(g.origin - f.origin))
        }
        (Torus { frame, major, .. }, Plane { frame: p }) if parallel(frame.z, p.z) => {
            Some(Cylinder {
                frame: *frame,
                radius: *major,
            })
        }
        // Rohr an Zylinder: entweder um dieselbe Achse oder als Verlängerung des Rohrs.
        (Torus { frame, .. }, Cylinder { frame: g, .. }) => plane(
            frame.origin,
            if parallel(frame.z, g.z) { frame.z } else { g.z },
        ),
        (
            Torus {
                frame,
                major,
                minor,
            },
            Cone { slope, .. },
        ) => {
            // Der Berührkreis liegt vom Rohrkreis aus senkrecht auf dem Kegel.
            let n = (1.0 + slope * slope).sqrt();
            let rim = Surface::implicit(b, frame.origin + frame.x * *major).signum();
            let up = if let Cone { frame: g, .. } = b {
                g.z
            } else {
                frame.z
            };
            plane(frame.origin + up * (rim * minor * slope / n), frame.z)
        }
        (Torus { frame: f, .. }, Torus { frame: g, .. }) => {
            let d = g.origin - f.origin;
            if d.cross(f.z).length() <= tol.linear {
                None
            } else {
                plane(f.origin, f.z.cross(d))
            }
        }
        (Sphere { frame, .. }, Cylinder { frame: g, .. }) => plane(frame.origin, g.z),
        (Sphere { frame, .. }, Torus { frame: g, .. }) => {
            plane(g.origin, g.z.cross(frame.origin - g.origin))
        }
        (
            Sphere { frame, radius },
            Cone {
                frame: g, slope, ..
            },
        ) => {
            let n = (1.0 + slope * slope).sqrt();
            plane(frame.origin + g.z * (-radius * slope / n), g.z)
        }
        (Plane { .. }, Cylinder { .. } | Cone { .. } | Torus { .. })
        | (Cylinder { .. } | Cone { .. } | Torus { .. }, Sphere { .. })
        | (Cylinder { .. } | Cone { .. }, Torus { .. }) => contact_surface(b, a, tol),
        _ => None,
    }
}

/// Das Stück von `curve` durch die Punkte in ihrer Reihenfolge; ein Ring läuft einmal herum.
fn seg_through(curve: Curve, points: &[DVec3], ring: bool) -> Seg {
    let period = curve.period();
    let mut ts: Vec<f64> = Vec::with_capacity(points.len());
    for p in points {
        let mut t = curve.project(*p);
        if let (Some(w), Some(last)) = (period, ts.last()) {
            t += w * ((last - t) / w).round();
        }
        ts.push(t);
    }
    let t0 = ts[0];
    if !ring {
        return Seg::new(curve, t0, ts[ts.len() - 1]);
    }
    let forward = curve.tangent(t0).dot(points[1] - points[0]) >= 0.0;
    let (lo, hi) = match (period, curve.domain()) {
        (Some(w), _) => (t0, t0 + w),
        (None, Some(d)) => d,
        (None, None) => (t0, ts[ts.len() - 1]),
    };
    let s = Seg::new(curve, lo, hi);
    if forward { s } else { s.reversed() }
}

impl Border {
    fn new(seg: Seg, surface: &Surface) -> Border {
        let n = match &seg.curve {
            Curve::Line { .. } => 1,
            Curve::Circle { .. } | Curve::Ellipse { .. } => {
                (((seg.t1 - seg.t0).abs() / (2.0 * PI) * ARC_SPANS).ceil() as usize).max(4)
            }
            _ => 4 * ARC_SPANS as usize,
        };
        let mut uv: Vec<DVec2> = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let q = uv_near(surface, seg.at(i as f64 / n as f64), uv.last().copied());
            uv.push(q);
        }
        Border { seg, uv }
    }
}

/// Parameter von `p`, bei periodischen Flächen im Umlauf neben `near`.
fn uv_near(surface: &Surface, p: DVec3, near: Option<DVec2>) -> DVec2 {
    let (u, v) = surface.project(p);
    let shift = |x: f64, period: Option<f64>, near: f64| match period {
        Some(w) => x + w * ((near - x) / w).round(),
        None => x,
    };
    match near {
        Some(q) => DVec2::new(
            shift(u, surface.u_period(), q.x),
            shift(v, surface.v_period(), q.y),
        ),
        None => DVec2::new(u, v),
    }
}

fn natural_sense(f: &Face) -> f64 {
    if f.same_sense { 1.0 } else { -1.0 }
}

impl HullFace {
    /// Die Fläche eines fertigen Körpers. Nähte zählen nicht zum Rand.
    pub(crate) fn of(solid: &Solid, id: Id<Face>) -> HullFace {
        let f = &solid.faces[id];
        let all: Vec<HalfEdge> = std::iter::once(&f.outer)
            .chain(&f.inner)
            .filter(|lp| !solid.is_vertex_loop(lp))
            .flat_map(|lp| lp.half_edges.iter().copied())
            .collect();
        let seam = |h: &HalfEdge| all.iter().filter(|g| g.edge == h.edge).count() > 1;
        let borders = all
            .iter()
            .filter(|h| !seam(h) && !solid.edges[h.edge].is_point())
            .map(|h| {
                let e = &solid.edges[h.edge];
                let s = Seg::new(e.curve.clone(), e.t0, e.t1);
                Border::new(if h.forward { s } else { s.reversed() }, &f.surface)
            })
            .collect();
        HullFace {
            id,
            surface: f.surface.clone(),
            tag: f.tag.clone(),
            sense: natural_sense(f),
            borders,
            base: 0,
            touching: Vec::new(),
        }
    }

    /// Liegt `q` auf dem Rand der Fläche?
    pub(crate) fn at_border(&self, q: DVec3, tol: &Tolerance) -> bool {
        self.borders.iter().any(|b| {
            let c = &b.seg.curve;
            let (lo, hi) = (b.seg.t0.min(b.seg.t1), b.seg.t0.max(b.seg.t1));
            let mut t = c.project(q);
            if let Some(w) = c.period() {
                t += w * ((lo - t) / w).ceil();
                if t > hi && (t - w - lo).abs() < (t - hi) {
                    t -= w;
                }
            }
            c.point(t.clamp(lo, hi)).distance(q) <= 10.0 * tol.linear
        })
    }

    /// Länge (mm) je Einheit von `u`, für Umrechnungen zwischen Winkel und Strecke.
    fn scale(&self) -> f64 {
        match &self.surface {
            Surface::Plane { .. } | Surface::Nurbs(_) => 1.0,
            Surface::Cylinder { radius, .. } | Surface::Cone { radius, .. } => {
                radius.abs().max(1.0)
            }
            Surface::Sphere { .. } | Surface::Torus { .. } => 1.0,
        }
    }

    /// Umlaufzahl des Rands um `q`: Gezählt werden die Randstücke auf dem Weg von `q` in Richtung `v`
    /// zu einem Ort, an dem die Umlaufzahl bekannt ist (außerhalb 0, sonst [`HullFace::base`]).
    fn turns(&self, q: DVec2) -> i32 {
        // Beim Kegel weg von der Spitze.
        let up = match &self.surface {
            Surface::Cone { slope, .. } if *slope < 0.0 => -1.0,
            _ => 1.0,
        };
        let mut sum = 0;
        let u_period = self.surface.u_period();
        for b in &self.borders {
            for (i, w) in b.uv.windows(2).enumerate() {
                let n = (b.uv.len() - 1) as f64;
                let f = (i as f64 / n, (i + 1) as f64 / n);
                let shifts = span_shifts(w[0].x, w[1].x, q.x, u_period);
                for k in shifts {
                    let at = DVec2::new(q.x + k, q.y);
                    sum += self.crossing(b, f, (w[0], w[1]), at, up, 0);
                }
            }
        }
        if let (Surface::Torus { .. }, Some(period)) = (&self.surface, u_period) {
            sum += self.torus_leg(q, period);
        }
        let sense = if self.sense > 0.0 { 1 } else { -1 };
        self.base + sum * sense
    }

    /// Kreuzt der Weg von `q` in Richtung `up`·v dieses Stück? +1 bzw. −1 je nach Laufrichtung.
    fn crossing(
        &self,
        b: &Border,
        (f0, f1): (f64, f64),
        (a, c): (DVec2, DVec2),
        q: DVec2,
        up: f64,
        depth: usize,
    ) -> i32 {
        let k = self.scale();
        let (du, dv) = ((c.x - a.x).abs(), (c.y - a.y).abs());
        let straight = matches!(b.seg.curve, Curve::Line { .. });
        let (eu, ev) = (0.1 * (du + dv / k), 0.1 * (dv + du * k));
        let close = q.x >= a.x.min(c.x) - eu
            && q.x <= a.x.max(c.x) + eu
            && q.y >= a.y.min(c.y) - ev
            && q.y <= a.y.max(c.y) + ev;
        if close && !straight && depth < MAX_HALVINGS {
            let fm = 0.5 * (f0 + f1);
            let m = uv_near(&self.surface, b.seg.at(fm), Some((a + c) * 0.5));
            return self.crossing(b, (f0, fm), (a, m), q, up, depth + 1)
                + self.crossing(b, (fm, f1), (m, c), q, up, depth + 1);
        }
        if (a.x <= q.x) == (c.x <= q.x) {
            return 0;
        }
        let v = a.y + (c.y - a.y) * (q.x - a.x) / (c.x - a.x);
        if (v - q.y) * up <= 0.0 || self.surface.v_period().is_some() && v > PI {
            return 0;
        }
        // Gegen den Uhrzeigersinn liegt das Innere links: Der Weg nach oben verlässt es dort, wo
        // der Rand nach −u läuft.
        let left = if c.x < a.x { 1 } else { -1 };
        if up > 0.0 { left } else { -left }
    }

    /// Der Torus ist in beiden Richtungen geschlossen: Nach dem Weg bis v = π folgt einer entlang
    /// v = π bis u = π.
    fn torus_leg(&self, q: DVec2, period: f64) -> i32 {
        let mut sum = 0;
        for b in &self.borders {
            for w in b.uv.windows(2) {
                let turn = 2.0 * PI;
                for j in -2..=2 {
                    let level = PI + turn * j as f64;
                    if (w[0].y <= level) == (w[1].y <= level) {
                        continue;
                    }
                    let u = w[0].x + (w[1].x - w[0].x) * (level - w[0].y) / (w[1].y - w[0].y);
                    let u = u - period * ((u + PI) / period).floor();
                    if u > q.x && u < PI {
                        // Der Weg läuft nach +u; er verlässt das Innere, wo der Rand nach +v läuft.
                        sum += if w[1].y > w[0].y { 1 } else { -1 };
                    }
                }
            }
        }
        sum
    }

    /// Treffer des Strahls auf dem unbegrenzten Träger.
    fn hits(&self, p: DVec3, dir: DVec3) -> Vec<DVec3> {
        let f = self.surface.frame();
        let local = |v: DVec3| DVec3::new(v.dot(f.x), v.dot(f.y), v.dot(f.z));
        let (o, d) = (local(p - f.origin), local(dir));
        let ts: Vec<f64> = match &self.surface {
            Surface::Plane { .. } => {
                if d.z.abs() < 1e-12 {
                    vec![]
                } else {
                    vec![-o.z / d.z]
                }
            }
            Surface::Cylinder { radius, .. } => quadratic(
                d.x * d.x + d.y * d.y,
                2.0 * (o.x * d.x + o.y * d.y),
                o.x * o.x + o.y * o.y - radius * radius,
            ),
            Surface::Cone { radius, slope, .. } => {
                let (r, dr) = (radius + slope * o.z, slope * d.z);
                quadratic(
                    d.x * d.x + d.y * d.y - dr * dr,
                    2.0 * (o.x * d.x + o.y * d.y - r * dr),
                    o.x * o.x + o.y * o.y - r * r,
                )
                .into_iter()
                .filter(|t| r + dr * t >= 0.0)
                .collect()
            }
            Surface::Sphere { radius, .. } => quadratic(
                d.length_squared(),
                2.0 * o.dot(d),
                o.length_squared() - radius * radius,
            ),
            Surface::Torus { major, minor, .. } => {
                let reach = o.length() + major + minor + 1.0;
                let line = Curve::Line { origin: p, dir };
                match curve_surface_roots(&line, 0.0, reach, &self.surface, &Tolerance::default()) {
                    CurveSurface::Roots(r) => {
                        r.iter().filter(|r| !r.touching).map(|r| r.t).collect()
                    }
                    CurveSurface::Lies => vec![],
                }
            }
            Surface::Nurbs(_) => vec![],
        };
        ts.into_iter()
            .filter(|t| *t > 0.0)
            .map(|t| p + dir * t)
            .collect()
    }

    /// Punkte des Rands, für den Ausschnitt des Trägers; bei einem Kegel, der bis zur Spitze reicht,
    /// samt der Spitze.
    pub(crate) fn rim(&self) -> Vec<DVec3> {
        let mut pts: Vec<DVec3> = self
            .borders
            .iter()
            .flat_map(|b| (0..=16).map(|i| b.seg.at(i as f64 / 16.0)))
            .collect();
        if let Surface::Cone { radius, slope, .. } = &self.surface {
            let tip = -radius / slope;
            let beside = tip + 1e-3 * slope.signum();
            if self.turns(DVec2::new(0.1234, beside)) != 0 {
                pts.push(self.surface.point(0.0, tip));
            }
        }
        pts
    }

    /// Gehört der Punkt `q` des Trägers zu dieser Fläche?
    pub(crate) fn covers(&self, q: DVec3, tol: &Tolerance) -> bool {
        if self.surface.implicit(q).abs() > 10.0 * tol.linear {
            return false;
        }
        let (u, v) = self.surface.project(q);
        self.turns(DVec2::new(u, v)) != 0
    }
}

/// Verschiebungen um ganze Umläufe, mit denen `u` zwischen `a` und `b` (samt Rand) liegen kann.
fn span_shifts(a: f64, b: f64, u: f64, period: Option<f64>) -> Vec<f64> {
    let Some(w) = period else {
        return vec![0.0];
    };
    let pad = 0.2 * (b - a).abs() + 1e-9;
    let (lo, hi) = (a.min(b) - pad, a.max(b) + pad);
    let first = ((lo - u) / w).ceil() as i64;
    let last = ((hi - u) / w).floor() as i64;
    (first..=last).map(|k| k as f64 * w).collect()
}

fn quadratic(a: f64, b: f64, c: f64) -> Vec<f64> {
    if a.abs() < 1e-14 {
        return if b.abs() < 1e-14 {
            vec![]
        } else {
            vec![-c / b]
        };
    }
    let disc = b * b - 4.0 * a * c;
    if disc <= 0.0 {
        return vec![];
    }
    // Ohne Auslöschung (große gegen kleine Wurzel).
    let q = -0.5 * (b + disc.sqrt().copysign(b));
    if q == 0.0 {
        vec![0.0]
    } else {
        vec![q / a, c / q]
    }
}
