//! Die Hülle eines Körpers, nachdem einzelne Flächen neue Träger bekommen haben (Teilprojekt 13,
//! Entwurf §7.1). Jede Kante wird zur Schnittkurve der neuen Träger ihrer beiden Flächen. Die Ringe
//! dürfen sich dabei umstülpen: Material ist, wo die Umlaufzahl der Hülle positiv ist.

use super::carrier::{feet, smooth_between};
use super::error::FaceOpError;

use crate::boolean::{
    CurveSurface, Seg, SurfaceIntersection, curve_surface_roots, exact_curves, face_probe_point,
    intersect_bounded, reverse_loop,
};
use crate::bounds::{sphere_extremes, torus_extremes};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, HalfEdge, Solid, Vertex, edge_uses};
use crate::transform::transform_curve;
use planora_i18n::tr;
use planora_math::{DMat4, DVec2, DVec3, PI, Tolerance};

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

/// Richtungen, in denen die Umlaufzahl der Hülle gezählt wird.
const RAYS: [DVec3; 7] = [
    DVec3::new(0.3713, 0.5171, 0.7711),
    DVec3::new(-0.6137, 0.2719, 0.7412),
    DVec3::new(0.4391, -0.8117, 0.3853),
    DVec3::new(-0.2371, -0.3413, -0.9095),
    DVec3::new(0.8821, 0.1973, -0.4277),
    DVec3::new(-0.7919, 0.5923, -0.1487),
    DVec3::new(0.1291, 0.9437, -0.3047),
];

/// Die Lage eines Trägers unterwegs: `s` = 0 alt, 1 neu.
pub(crate) trait Path {
    /// Der Träger der Fläche bei `s`.
    fn surface(&self, face: Id<Face>, s: f64) -> Option<Surface>;
    fn moves(&self, face: Id<Face>) -> bool;
    fn is_round(&self, face: Id<Face>) -> bool;
    /// Eine Rundung, deren Radius bis `s` auf 0 gesunken ist: ihre Stützflächen treffen sich scharf.
    fn sharpened(&self, face: Id<Face>, s: f64) -> Option<[Id<Face>; 2]>;
    /// −1, wenn die natürliche Normale des Trägers bei `s` andersherum zeigt als am Anfang.
    fn turn(&self, face: Id<Face>, s: f64) -> f64;
    /// Wohin die Bewegung einer gekrümmten Fläche einen Punkt und eine Richtung auf ihr mitnimmt;
    /// `None`: Er bleibt, wo er ist.
    fn carry(&self, face: Id<Face>, p: DVec3, along: DVec3, s: f64) -> Option<(DVec3, DVec3)>;
    /// Bleiben gerade Kanten gerade?
    fn keeps_lines(&self) -> bool;
    /// Die Ebene, in der die Fuge zwischen zwei Stücken derselben Fläche liegt und wandert. Die
    /// Träger der Stücke fallen anfangs zusammen und bestimmen die Fuge darum nicht selbst.
    fn hinge(&self, _a: Id<Face>, _b: Id<Face>) -> Option<Surface> {
        None
    }
    /// Die starre Bewegung bei `s`, die alle diese Flächen mitmachen: Jede wandert mit oder liegt
    /// so, dass die Bewegung sie in sich verschiebt.
    fn rigid(&self, faces: &[Id<Face>], s: f64) -> Option<DMat4>;
}

/// Der Weg bis `t`: Sein Ende ist die Zwischenlage bei `t`.
struct Part<'a> {
    path: &'a dyn Path,
    t: f64,
}

impl Path for Part<'_> {
    fn surface(&self, face: Id<Face>, s: f64) -> Option<Surface> {
        self.path.surface(face, s * self.t)
    }
    fn moves(&self, face: Id<Face>) -> bool {
        self.path.moves(face)
    }
    fn is_round(&self, face: Id<Face>) -> bool {
        self.path.is_round(face)
    }
    fn sharpened(&self, face: Id<Face>, s: f64) -> Option<[Id<Face>; 2]> {
        self.path.sharpened(face, s * self.t)
    }
    fn turn(&self, face: Id<Face>, s: f64) -> f64 {
        self.path.turn(face, s * self.t)
    }
    fn carry(&self, face: Id<Face>, p: DVec3, along: DVec3, s: f64) -> Option<(DVec3, DVec3)> {
        self.path.carry(face, p, along, s * self.t)
    }
    fn keeps_lines(&self) -> bool {
        self.path.keeps_lines()
    }
    fn hinge(&self, a: Id<Face>, b: Id<Face>) -> Option<Surface> {
        self.path.hinge(a, b)
    }
    fn rigid(&self, faces: &[Id<Face>], s: f64) -> Option<DMat4> {
        self.path.rigid(faces, s * self.t)
    }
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
    /// Der Träger mit den Parametern, in denen gezählt wird. Bei Kugel und Torus liegen Pole und
    /// Naht fern vom Rand.
    chart: Surface,
    /// Torus: Höhe `v`, an der die Zählung in Richtung `v` endet.
    level: f64,
    /// Umlaufzahl am Bezugsort der Zählung (Pol der Kugel, Punkt (π, `level`) des Torus).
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
    track_from(p, at, &|q, _, _| q)
}

/// Wie [`track`]; `bring` nimmt einen Punkt von einer Zwischenlage in die nächste mit. Ohne das
/// kann ein großer Schritt auf der Gegenseite eines Zylinders landen.
fn track_from(
    p: DVec3,
    at: &dyn Fn(f64) -> Option<[Surface; 3]>,
    bring: &dyn Fn(DVec3, f64, f64) -> DVec3,
) -> Option<DVec3> {
    let step_from = |p: DVec3, s: f64, to: f64| {
        let [a, b, c] = at(to)?;
        meet(bring(p, s, to), [&a, &b, &c])
    };
    let mut p = step_from(p, 0.0, 0.0)?;
    let (mut s, mut ds) = (0.0, FIRST_STEP);
    while s < 1.0 {
        let to = (s + ds).min(1.0);
        let half = 0.5 * (s + to);
        let whole = step_from(p, s, to);
        let halves = step_from(p, s, half).and_then(|q| step_from(q, half, to));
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

/// Die neue Lage einer Kante: meist ein Stück, über den Anfang einer geschlossenen Freiformkurve
/// hinweg zwei.
#[derive(Clone)]
struct Course {
    segs: Vec<Seg>,
    /// Abweichende Lage auf einer der beiden Flächen, wenn sie sich dort getrennt haben.
    own: Option<(Id<Face>, Vec<Seg>)>,
}

impl Course {
    fn one(s: Seg) -> Option<Course> {
        Some(Course {
            segs: vec![s],
            own: None,
        })
    }

    fn on(&self, face: Id<Face>) -> &[Seg] {
        match &self.own {
            Some((f, segs)) if *f == face => segs,
            _ => &self.segs,
        }
    }
}

/// Neue Lage einer Ecke für die Kanten zwischen je zwei ihrer Flächen.
enum Corner {
    /// Eine Lage für alle Kanten.
    One(DVec3),
    /// Zwei Lagen; die Kante zwischen `a` und `b` nimmt die, deren Flächen beide enthalten.
    Split([(Vec<Id<Face>>, DVec3); 2]),
    /// Zwei ihrer Flächen haben sich getrennt: je Fläche der Punkt, der der anderen am nächsten
    /// liegt.
    Parted([(Id<Face>, DVec3); 2]),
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
            Corner::Parted([(x, p), (y, q)]) => {
                let on = |f: Id<Face>| f == a || f == b;
                match (on(*x), on(*y)) {
                    (true, false) => Some(*p),
                    (false, true) => Some(*q),
                    _ => None,
                }
            }
            Corner::Free => None,
        }
    }

    /// Der Punkt auf der Fläche `f`, wenn sie sich hier von der anderen getrennt hat.
    fn apart(&self, f: Id<Face>) -> Option<DVec3> {
        match self {
            Corner::Parted(two) => two.iter().find(|(x, _)| *x == f).map(|(_, p)| *p),
            _ => None,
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
    /// Paare und glatte Kanten des unveränderten Körpers.
    own_pairs: Vec<Option<(Id<Face>, Id<Face>)>>,
    own_smooth: Vec<bool>,
}

impl Hull {
    pub(crate) fn new(
        solid: &Solid,
        path: &dyn Path,
        tol: &Tolerance,
    ) -> Result<Hull, FaceOpError> {
        let pairs: Vec<Option<(Id<Face>, Id<Face>)>> = edge_uses(solid)
            .iter()
            .map(|u| match u[..] {
                [(a, ..), (b, ..)] => Some((a, b)),
                _ => None,
            })
            .collect();
        let smooth: Vec<bool> = pairs
            .iter()
            .enumerate()
            .map(|(i, pair)| {
                pair.is_some_and(|(a, b)| {
                    a != b && smooth_between(solid, solid.edges.nth(i), a, b, tol)
                })
            })
            .collect();
        Builder::new(solid, path, tol, pairs, smooth).build()
    }

    /// Die Hülle eines fertigen Körpers.
    pub(crate) fn of(solid: &Solid, tol: &Tolerance) -> Hull {
        let face = |(id, _)| HullFace::of(solid, id, tol);
        Hull {
            faces: solid.faces.iter().map(face).collect(),
        }
    }

    /// Umlaufzahl der Hülle um `p`. Ein Strahl kann eine Kante streifen; es zählt deshalb erst,
    /// worin zwei Richtungen übereinstimmen.
    pub(crate) fn winding(&self, p: DVec3) -> i32 {
        let mut seen: Vec<i32> = Vec::new();
        for d in RAYS {
            let w = self.along(p, d.normalize());
            if seen.contains(&w) {
                return w;
            }
            seen.push(w);
        }
        seen[0]
    }

    /// Passt der fertige Körper zur Hülle? Beiderseits jeder seiner Flächen müssen sich fast alle
    /// Richtungen über die Umlaufzahl einig sein: Eine Hülle mit falsch herum laufendem oder
    /// fehlendem Rand fällt hier auf, statt still einen falschen Körper zu liefern.
    pub(crate) fn confirms(&self, body: &Solid, tol: &Tolerance) -> bool {
        body.faces.iter().all(|(id, f)| {
            let Some(q) = face_probe_point(body, id, tol) else {
                return true;
            };
            let n = crate::blend::topo::outward_normal(f, q) * (100.0 * tol.linear);
            [(q - n, true), (q + n, false)].iter().all(|(p, filled)| {
                let agree = |d: &&DVec3| (self.along(*p, d.normalize()) > 0) == *filled;
                RAYS.iter().filter(agree).count() + 2 >= RAYS.len()
            })
        })
    }

    /// Fehlt dem fertigen Körper eine Fläche ganz? Geprüft werden Punkte dicht neben ihrem Rand: Trennt
    /// sie dort nach fast allen Richtungen innen von außen, muss der Körper sie an einem davon haben.
    /// [`Hull::confirms`] sieht nur Flächen, die da sind; ein ganz verlorenes Loch fiele nicht auf.
    pub(crate) fn lacks(&self, body: &Solid, tol: &Tolerance) -> bool {
        const BESIDE: f64 = 0.01;
        let made = Hull::of(body, tol);
        let filled = |p: DVec3| {
            let n = RAYS
                .iter()
                .filter(|d| self.along(p, d.normalize()) > 0)
                .count();
            (n + 2 >= RAYS.len())
                .then_some(true)
                .or((n <= 2).then_some(false))
        };
        self.faces.iter().any(|f| {
            let normal = |p: DVec3| {
                let (u, v) = f.surface.project(p);
                f.surface.normal(u, v)
            };
            let beside = f
                .borders
                .iter()
                .flat_map(|b| [(b, 0.5), (b, 0.23), (b, 0.71)]);
            let beside = beside.filter_map(|(b, at)| {
                let p = b.seg.at(at);
                let across = normal(p).cross(b.seg.tangent_at(at)).try_normalize()?;
                [BESIDE, -BESIDE].iter().find_map(|d| {
                    let near = p + across * *d;
                    let q = feet(&f.surface, near)
                        .into_iter()
                        .min_by(|a, b| a.distance(near).total_cmp(&b.distance(near)))?;
                    f.covers(q, tol).then_some(q)
                })
            });
            let mut missed = false;
            for q in beside {
                if made.faces.iter().any(|g| g.covers(q, tol)) {
                    return false;
                }
                let n = normal(q) * (100.0 * tol.linear);
                let sides = (filled(q + n), filled(q - n));
                missed |= matches!(sides, (Some(a), Some(b)) if a != b);
            }
            missed
        })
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
                let w = f.turns(q);
                if w != 0 {
                    let out = f.surface.normal(u, v).dot(dir) * f.sense;
                    sum += if out > 0.0 { w } else { -w };
                }
            }
        }
        sum
    }
}

impl<'a> Builder<'a> {
    fn new(
        solid: &'a Solid,
        path: &'a dyn Path,
        tol: &'a Tolerance,
        mut pairs: Vec<Option<(Id<Face>, Id<Face>)>>,
        mut smooth: Vec<bool>,
    ) -> Builder<'a> {
        let (own_pairs, own_smooth) = (pairs.clone(), smooth.clone());
        let mut shrunk = vec![false; pairs.len()];
        for (i, pair) in pairs.iter_mut().enumerate() {
            let Some((a, b)) = *pair else { continue };
            if a == b {
                continue;
            }
            let gone = [(a, b), (b, a)]
                .into_iter()
                .find_map(|(r, f)| Some((path.sharpened(r, 1.0)?, f)));
            match gone {
                Some((two, f)) if two.contains(&f) => {
                    *pair = Some((two[0], two[1]));
                    smooth[i] = false;
                }
                Some(_) => {
                    shrunk[i] = true;
                    smooth[i] = false;
                }
                None => {}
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
            .filter(|f| last[f.index()].is_none() && path.sharpened(*f, 1.0).is_none())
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
            own_pairs,
            own_smooth,
        }
    }

    fn build(&self) -> Result<Hull, FaceOpError> {
        let corners = self.corners(&|_| true)?;
        let mut segs: Vec<Option<Course>> = Vec::with_capacity(self.solid.edges.len());
        for (eid, e) in self.solid.edges.iter() {
            segs.push(self.edge(eid, e, &corners)?);
        }
        let mut faces = Vec::new();
        for (id, f) in self.solid.faces.iter() {
            let Some(mut face) = self.face(id, f, &segs)? else {
                continue;
            };
            if face.closed() {
                face.base = self.base(id, f, &face);
            } else if face.borders.is_empty() {
                continue;
            }
            face.touching = self.touching(id, f, &segs);
            faces.push(face);
        }
        Ok(Hull { faces })
    }

    /// Die Fläche mit ihrem neuen Rand, noch ohne Umlaufzahl am Bezugsort; `None`: verschwunden.
    fn face(
        &self,
        id: Id<Face>,
        f: &Face,
        segs: &[Option<Course>],
    ) -> Result<Option<HullFace>, FaceOpError> {
        let Some(surface) = self.last[id.index()].clone() else {
            return Ok(None);
        };
        let mut list: Vec<Seg> = Vec::new();
        for lp in std::iter::once(&f.outer).chain(&f.inner) {
            if !self.solid.is_vertex_loop(lp) {
                self.border(id, &lp.half_edges, segs, &mut list)?;
            }
        }
        let sense = natural_sense(f) * self.path.turn(id, 1.0);
        Ok(Some(HullFace::new(id, surface, f.tag.clone(), sense, list)))
    }

    /// Umlaufzahl am Bezugsort. Der Rand allein lässt offen, welche Seite zur Fläche gehört; das
    /// entscheidet der Anteil der Fläche an ihrem ganzen Träger, stetig vom alten Körper her
    /// verfolgt.
    fn base(&self, id: Id<Face>, f: &Face, new: &HullFace) -> i32 {
        let old = HullFace::of(self.solid, id, self.tol);
        let mut share = if old.closed() { old.share() } else { 0.0 };
        let near = |share: f64, g: f64| g + (share - g).round();
        let end = new.share();
        // Eine Rundung behält ihre Form; ihr Anteil ändert sich nur wenig.
        if self.path.is_round(id) {
            return (share - end).round() as i32;
        }
        let at = |t: f64| {
            if t >= 1.0 {
                Some(end)
            } else {
                self.share_at(id, f, t)
            }
        };
        let (mut s, mut ds) = (0.0, FIRST_STEP);
        while s < 1.0 {
            let to = (s + ds).min(1.0);
            let step = at(to).map(|g| {
                let whole = near(share, g);
                let Some(m) = at(0.5 * (s + to)).map(|g| near(share, g)) else {
                    return (whole, false);
                };
                let halves = near(m, g);
                let calm = (m - share).abs() < 0.2 && (halves - m).abs() < 0.2;
                (halves, calm && (whole - halves).abs() < 1e-6)
            });
            match step {
                Some((next, true)) => {
                    (share, s) = (next, to);
                    ds *= 2.0;
                }
                _ if ds > LAST_STEP => ds *= 0.5,
                Some((next, false)) => (share, s) = (next, to),
                None => s = to,
            }
        }
        (share - end).round() as i32
    }

    /// Der Anteil bei `t` bis auf eine ganze Zahl; `None`: Dort ist kein Rand zu bestimmen.
    fn share_at(&self, id: Id<Face>, f: &Face, t: f64) -> Option<f64> {
        let part = Part { path: self.path, t };
        let (pairs, smooth) = (self.own_pairs.clone(), self.own_smooth.clone());
        let b = Builder::new(self.solid, &part, self.tol, pairs, smooth);
        let edges: Vec<Id<Edge>> = std::iter::once(&f.outer)
            .chain(&f.inner)
            .flat_map(|lp| &lp.half_edges)
            .map(|h| h.edge)
            .collect();
        let ends = |v: Id<Vertex>| {
            edges
                .iter()
                .map(|e| &self.solid.edges[*e])
                .any(|e| e.start == v || e.end == v)
        };
        let corners = b.corners(&ends).ok()?;
        let mut segs: Vec<Option<Course>> = vec![None; self.solid.edges.len()];
        for e in edges {
            segs[e.index()] = b.edge(e, &self.solid.edges[e], &corners).ok()?;
        }
        match b.face(id, f, &segs).ok()? {
            Some(face) if face.closed() => Some(face.share()),
            _ => Some(0.0),
        }
    }

    fn touching(&self, id: Id<Face>, f: &Face, segs: &[Option<Course>]) -> Vec<Curve> {
        let loops = std::iter::once(&f.outer).chain(&f.inner);
        loops
            .filter(|lp| !self.solid.is_vertex_loop(lp))
            .flat_map(|lp| &lp.half_edges)
            .map(|h| h.edge.index())
            .filter(|e| self.smooth[*e] && self.pairs[*e] != Some((id, id)))
            .flat_map(|e| {
                segs[e]
                    .iter()
                    .flat_map(|c| c.on(id))
                    .map(|s| s.curve.clone())
            })
            .collect()
    }

    /// Hängt die neuen Randstücke einer Schleife an. Wo sich eine Ecke geteilt hat, schließt ein
    /// gerades Stück die Lücke.
    fn border(
        &self,
        id: Id<Face>,
        half: &[HalfEdge],
        segs: &[Option<Course>],
        out: &mut Vec<Seg>,
    ) -> Result<(), FaceOpError> {
        let mut lost = false;
        let mut kept: Vec<(Vec<Seg>, HalfEdge)> = Vec::new();
        for he in half {
            if self.pairs[he.edge.index()] == Some((id, id)) {
                continue;
            }
            match &segs[he.edge.index()] {
                Some(c) if c.on(id).is_empty() => {}
                Some(c) if he.forward => kept.push((c.on(id).to_vec(), *he)),
                Some(c) => kept.push((reverse_loop(c.on(id)), *he)),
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
            out.extend(s.iter().cloned());
            let joined = self.solid.half_edge_end(*he) == self.solid.half_edge_start(*to);
            let (a, b) = (s[s.len() - 1].end(), next[0].start());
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

    /// Neue Lage der gewünschten Ecken; die übrigen gelten als frei.
    fn corners(&self, wanted: &dyn Fn(Id<Vertex>) -> bool) -> Result<Vec<Corner>, FaceOpError> {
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
            .map(|(vid, v)| {
                if wanted(vid) {
                    self.corner(v.point, &around[vid.index()])
                } else {
                    Ok(Corner::Free)
                }
            })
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
        if let Some(m) = self.path.rigid(&faces, 1.0) {
            return Ok(Corner::One(m.transform_point3(p)));
        }
        if faces.len() < 3 {
            return Ok(Corner::Free);
        }
        if let Some(h) = pairs.iter().find_map(|(a, b)| self.path.hinge(*a, *b)) {
            return self.hinge_corner(p, &pairs, &edges, &h);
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
            return match solve([a, b, c]) {
                Some(q) => Ok(Corner::One(q)),
                None => self.parted(p, [a, b, c]).ok_or_else(no_contact),
            };
        }
        if let Some(q) = self.crossing_tubes(p, &faces) {
            return Ok(Corner::One(q));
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

    /// Ende einer Fuge: zwei Nachbarn auf derselben Seite der Fuge und deren Ebene.
    fn hinge_corner(
        &self,
        p: DVec3,
        pairs: &[(Id<Face>, Id<Face>)],
        edges: &[Id<Edge>],
        hinge: &Surface,
    ) -> Result<Corner, FaceOpError> {
        let smooth = |pair: &(Id<Face>, Id<Face>)| {
            edges
                .iter()
                .any(|e| self.smooth[e.index()] && self.pairs[e.index()] == Some(*pair))
        };
        let q = pairs
            .iter()
            .filter(|(a, b)| self.path.hinge(*a, *b).is_none())
            .find_map(|pair| {
                let smooth = smooth(pair);
                track(p, &|s| {
                    let (x, y) = (self.path.surface(pair.0, s)?, self.path.surface(pair.1, s)?);
                    if smooth {
                        let c = contact_surface(&x, &y, self.tol)
                            .or_else(|| contact_surface(&y, &x, self.tol))?;
                        Some([x, c, hinge.clone()])
                    } else {
                        Some([x, y, hinge.clone()])
                    }
                })
            })
            .ok_or_else(no_contact)?;
        let on = |f: &Id<Face>| {
            self.last[f.index()]
                .as_ref()
                .is_some_and(|s| s.implicit(q).abs() <= self.tol.linear)
        };
        if pairs.iter().all(|(a, b)| on(a) && on(b)) {
            Ok(Corner::One(q))
        } else {
            Err(crowded_corner())
        }
    }

    /// Ecke, an der sich zwei gleich dicke Zylinder mit sich schneidenden Achsen kreuzen (vier
    /// Flächen, zwei Träger): Sie berühren sich dort nur, und die Ecke wandert quer zu beiden Achsen.
    fn crossing_tubes(&self, p: DVec3, faces: &[Id<Face>]) -> Option<DVec3> {
        let mut two: Vec<(planora_math::Frame, f64)> = Vec::new();
        for f in faces {
            let Some(Surface::Cylinder { frame, radius }) = &self.last[f.index()] else {
                return None;
            };
            let same = |(g, r): &(planora_math::Frame, f64)| {
                (r - radius).abs() <= self.tol.linear
                    && g.z.cross(frame.z).length() <= 1e-9
                    && (frame.origin - g.origin).cross(g.z).length() <= self.tol.linear
            };
            if !two.iter().any(same) {
                two.push((*frame, *radius));
            }
        }
        let [(f, r), (g, q)] = two[..] else {
            return None;
        };
        let across = f.z.cross(g.z);
        let size = across.length_squared();
        let gap = g.origin - f.origin;
        if size < 1e-9
            || (r - q).abs() > self.tol.linear
            || gap.dot(across).abs() > self.tol.linear * size.sqrt()
        {
            return None;
        }
        let center = f.origin + f.z * (gap.cross(g.z).dot(across) / size);
        let n = across / size.sqrt();
        Some(center + n * r.copysign((p - center).dot(n)))
    }

    /// Die Ecke dreier Flächen, von denen sich zwei bis zum Ziel getrennt haben: ein Zylinder von
    /// einer Ebene oder einem Zylinder längs seiner Achse (eine Kerbe wird zur Bohrung).
    fn parted(&self, p: DVec3, faces: [Id<Face>; 3]) -> Option<Corner> {
        let slack = self.tol.linear;
        (0..3).find_map(|i| {
            let (x, y, z) = (faces[i], faces[(i + 1) % 3], faces[(i + 2) % 3]);
            let [sx, sy, sz] = [x, y, z].map(|f| self.last[f.index()].as_ref());
            let (sx, sy, sz) = (sx?, sy?, sz?);
            let (f, g) = (sx.frame(), sy.frame());
            let gone = match (sx, sy) {
                (Surface::Cylinder { radius, .. }, Surface::Plane { .. }) => {
                    f.z.dot(g.z).abs() <= 1e-9 && sy.implicit(f.origin).abs() >= radius - slack
                }
                (Surface::Plane { .. }, Surface::Cylinder { radius, .. }) => {
                    f.z.dot(g.z).abs() <= 1e-9 && sx.implicit(g.origin).abs() >= radius - slack
                }
                (Surface::Cylinder { radius: r, .. }, Surface::Cylinder { radius: q, .. }) => {
                    let d = (g.origin - f.origin).cross(f.z).length();
                    f.z.cross(g.z).length() <= 1e-9
                        && (d >= r + q - slack || d <= (r - q).abs() + slack)
                }
                _ => false,
            };
            if !gone {
                return None;
            }
            let across = contact_surface(sx, sy, self.tol)?;
            // Die Punkte der Fläche in der Querebene durch beide.
            let places = |s: &Surface| -> Vec<DVec3> {
                let starts = match s {
                    Surface::Cylinder { frame, radius } => {
                        let a = frame.origin + frame.z * (p - frame.origin).dot(frame.z);
                        let d = across.frame().z.cross(frame.z) * *radius;
                        vec![a + d, a - d]
                    }
                    _ => vec![p],
                };
                let found = |q| meet(q, [s, &across, sz]);
                starts.into_iter().filter_map(found).collect()
            };
            let (from, to) = (places(sx), places(sy));
            let (a, b) = from
                .iter()
                .flat_map(|a| to.iter().map(move |b| (*a, *b)))
                .min_by(|(a, b), (c, d)| a.distance(*b).total_cmp(&c.distance(*d)))?;
            Some(Corner::Parted([(x, a), (y, b)]))
        })
    }

    /// Ein Ring um einen Zylinder, der sich bis zum Ziel parallel zur Ebene gelegt hat: Auf dem
    /// Zylinder liegt er weit draußen, auf der Ebene gibt es ihn nicht mehr.
    fn far_ring(&self, (a, b): (Id<Face>, Id<Face>), old: &Seg) -> Option<Course> {
        const NEARLY: f64 = 0.99;
        let of = |f: Id<Face>| self.last[f.index()].as_ref();
        let (round, flat) = match (of(a)?, of(b)?) {
            (Surface::Cylinder { .. }, Surface::Plane { .. }) => (a, b),
            (Surface::Plane { .. }, Surface::Cylinder { .. }) => (b, a),
            _ => return None,
        };
        let (Surface::Cylinder { frame, radius }, plane) = (of(round)?, of(flat)?) else {
            return None;
        };
        if frame.z.dot(plane.frame().z).abs() > 1e-9
            || plane.implicit(frame.origin).abs() <= radius + self.tol.linear
        {
            return None;
        }
        let points: Vec<DVec3> = (0..TRACK_SAMPLES)
            .map(|i| i as f64 / TRACK_SAMPLES as f64)
            .map(|f| self.slide((a, b), false, old.at(f), old.tangent_at(f), NEARLY))
            .collect::<Option<_>>()?;
        // Kurz vor dem Ziel liegt der Ring schon weit draußen und dort weit neben der Achse des
        // Ziels; seine Winkel zählen deshalb in der Lage unterwegs.
        let near = *self.path.surface(round, NEARLY)?.frame();
        let height = |p: DVec3| (p - frame.origin).dot(frame.z);
        let (lo, hi) = self
            .solid
            .vertices
            .iter()
            .map(|(_, v)| v.point)
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            });
        let middle = height(0.5 * (lo + hi));
        let side = (height(points[0]) - middle).signum();
        let origin = frame.origin + frame.z * (middle + side * 4.0 * lo.distance(hi));
        let ring = Curve::Circle {
            frame: planora_math::Frame { origin, ..*frame },
            radius: *radius,
        };
        let points: Vec<DVec3> = points
            .iter()
            .map(|p| {
                let q = *p - near.origin;
                let (x, y) = (q.dot(near.x), q.dot(near.y));
                origin + (frame.x * x + frame.y * y).normalize() * *radius
            })
            .collect();
        Some(Course {
            segs: seg_through(ring, &points, true),
            own: Some((flat, Vec::new())),
        })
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
    ) -> Result<Option<Course>, FaceOpError> {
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
            return Ok(Course::one(old));
        }
        let ends = [e.start, e.end].map(|v| corners[v.index()].at(a, b));
        if still && ends[0] == Some(old.start()) && ends[1] == Some(old.end()) {
            return Ok(Course::one(old));
        }
        let apart = |f: Id<Face>| {
            let ends = [e.start, e.end].map(|v| corners[v.index()].apart(f));
            Some((ends[0]?, ends[1]?))
        };
        if let (Some(on_a), Some(on_b)) = (apart(a), apart(b)) {
            return Ok(Some(Course {
                segs: vec![straight_seg(on_a.0, on_a.1)],
                own: Some((b, vec![straight_seg(on_b.0, on_b.1)])),
            }));
        }
        if let Some(m) = self.path.rigid(&[a, b], 1.0) {
            let (curve, t0, t1) =
                transform_curve(&old.curve, old.t0, old.t1, &m, 1.0).map_err(|_| no_contact())?;
            let carried = Seg::new(curve, t0, t1);
            let fits =
                |end: Option<DVec3>, q: DVec3| end.is_none_or(|p| p.distance(q) <= self.tol.linear);
            if ring || fits(ends[0], carried.start()) && fits(ends[1], carried.end()) {
                return Ok(Course::one(carried));
            }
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
                None => self.slide((a, b), smooth, old.at(f), old.tangent_at(f), 1.0),
            };
            match q {
                Some(q) => points.push(q),
                // Ein ganzer Ring darf verschwinden (Kegel hinter der Spitze).
                None if ring => return Ok(self.far_ring((a, b), &old)),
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
            let contact = self
                .path
                .hinge(a, b)
                .or_else(|| smooth.then(|| contact_surface(sa, sb, self.tol)).flatten());
            let tries = match &contact {
                Some(c) => vec![(sa, c), (sb, c)],
                None => vec![(sa, sb)],
            };
            tries
                .into_iter()
                .find_map(|(x, y)| {
                    curves_near(x, y, &points, self.tol).into_iter().find(|c| {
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
        Ok(Some(Course {
            segs: seg_through(curve, &points, ring),
            own: None,
        }))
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
    /// auf einer bewegten gekrümmten Fläche wandert die Querebene mit. `end`: so weit wird verfolgt.
    fn slide(
        &self,
        (a, b): (Id<Face>, Id<Face>),
        smooth: bool,
        p: DVec3,
        along: DVec3,
        end: f64,
    ) -> Option<DVec3> {
        let along = along.try_normalize()?;
        let rank = |f: &Id<Face>| match self.last[f.index()] {
            Some(Surface::Sphere { .. }) => 0,
            Some(Surface::Cylinder { .. }) => 1,
            _ => 2,
        };
        let mut guides = [a, b];
        guides.sort_by_key(rank);
        let carried = |s: f64| {
            guides
                .iter()
                .find_map(|f| self.path.carry(*f, p, along, s))
                .unwrap_or((p, along))
        };
        let at = |s: f64| {
            let s = s * end;
            let (q, n) = carried(s);
            let across = Surface::Plane {
                frame: planora_math::Frame::from_origin_normal(q, n),
            };
            let (x, y) = (self.path.surface(a, s)?, self.path.surface(b, s)?);
            if let Some(h) = self.path.hinge(a, b) {
                Some([x, h, across])
            } else if smooth {
                let c = contact_surface(&x, &y, self.tol)?;
                let flat = matches!(x, Surface::Plane { .. } | Surface::Cylinder { .. });
                Some([if flat { x } else { y }, c, across])
            } else {
                Some([x, y, across])
            }
        };
        let turned = guides
            .iter()
            .find(|f| self.path.carry(**f, p, along, 0.0).is_some())
            .copied();
        track_from(p, &at, &|q, s, to| {
            let (s, to) = (s * end, to * end);
            let whole = |s: f64| self.path.rigid(&[turned?], s);
            match whole(s).zip(whole(to)) {
                Some((m, n)) => n.transform_point3(m.inverse().transform_point3(q)),
                None => q + carried(to).0 - carried(s).0,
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

/// Die Schnittkurven zweier Träger. Ovale mit gekrümmten Flächen schneiden sich in Freiformkurven;
/// die gibt es nur für ein begrenztes Stück, hier um die Punkte `near`.
fn curves_near(a: &Surface, b: &Surface, near: &[DVec3], tol: &Tolerance) -> Vec<Curve> {
    let flat = |s: &Surface| matches!(s, Surface::Plane { .. });
    if !(a.is_elliptic() || b.is_elliptic()) || flat(a) || flat(b) {
        return exact_curves(a, b, tol);
    }
    match intersect_bounded(a, near, b, near, tol) {
        SurfaceIntersection::Curves(found) => found,
        _ => Vec::new(),
    }
}

fn straight_seg(a: DVec3, b: DVec3) -> Seg {
    let dir = (b - a).normalize_or(DVec3::Z);
    Seg::new(Curve::Line { origin: a, dir }, 0.0, a.distance(b))
}

/// Das Stück von `curve` durch die Punkte in ihrer Reihenfolge; ein Ring läuft einmal herum. Über
/// den Anfang einer geschlossenen Freiformkurve hinweg sind es zwei Stücke.
pub(super) fn seg_through(curve: Curve, points: &[DVec3], ring: bool) -> Vec<Seg> {
    let domain = curve.domain();
    let closed = domain.filter(|(lo, hi)| curve.point(*lo).distance(curve.point(*hi)) <= ON_CURVE);
    let period = curve.period().or(closed.map(|(lo, hi)| hi - lo));
    let mut ts: Vec<f64> = Vec::with_capacity(points.len());
    for p in points {
        let mut t = curve.project(*p);
        if let (Some(w), Some(last)) = (period, ts.last()) {
            t += w * ((last - t) / w).round();
        }
        ts.push(t);
    }
    let (t0, t1) = (ts[0], ts[ts.len() - 1]);
    if !ring {
        let Some((lo, hi)) = closed else {
            return vec![Seg::new(curve, t0, t1)];
        };
        // Jede Runde für sich, zurück in den Bereich der Kurve geschoben.
        let w = hi - lo;
        let mut cuts: Vec<f64> = (-2..=2)
            .map(|k| lo + w * f64::from(k))
            .filter(|c| *c > t0.min(t1) + 1e-9 * w && *c < t0.max(t1) - 1e-9 * w)
            .collect();
        if t1 < t0 {
            cuts.reverse();
        }
        let stops: Vec<f64> = std::iter::once(t0)
            .chain(cuts)
            .chain(std::iter::once(t1))
            .collect();
        return stops
            .windows(2)
            .map(|s| {
                let lap = w * ((0.5 * (s[0] + s[1]) - lo) / w).floor();
                let inside = |t: f64| (t - lap).clamp(lo, hi);
                Seg::new(curve.clone(), inside(s[0]), inside(s[1]))
            })
            .collect();
    }
    let forward = curve.tangent(t0).dot(points[1] - points[0]) >= 0.0;
    let (lo, hi) = match (curve.period(), domain) {
        (Some(w), _) => (t0, t0 + w),
        (None, Some(d)) => d,
        (None, None) => (t0, t1),
    };
    let s = Seg::new(curve, lo, hi);
    vec![if forward { s } else { s.reversed() }]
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
    fn new(
        id: Id<Face>,
        surface: Surface,
        tag: Option<FaceTag>,
        sense: f64,
        border: Vec<Seg>,
    ) -> HullFace {
        let (chart, level) = chart(&surface, &border);
        let borders = border.into_iter().map(|s| Border::new(s, &chart)).collect();
        HullFace {
            id,
            surface,
            tag,
            sense,
            borders,
            chart,
            level,
            base: 0,
            touching: Vec::new(),
        }
    }

    /// Die Fläche eines fertigen Körpers. Nähte zählen nicht zum Rand.
    pub(crate) fn of(solid: &Solid, id: Id<Face>, tol: &Tolerance) -> HullFace {
        let f = &solid.faces[id];
        let all: Vec<HalfEdge> = std::iter::once(&f.outer)
            .chain(&f.inner)
            .filter(|lp| !solid.is_vertex_loop(lp))
            .flat_map(|lp| lp.half_edges.iter().copied())
            .collect();
        let seam = |h: &HalfEdge| all.iter().filter(|g| g.edge == h.edge).count() > 1;
        let border = all
            .iter()
            .filter(|h| !seam(h) && !solid.edges[h.edge].is_point())
            .map(|h| {
                let e = &solid.edges[h.edge];
                let s = Seg::new(e.curve.clone(), e.t0, e.t1);
                if h.forward { s } else { s.reversed() }
            })
            .collect();
        let mut face = HullFace::new(
            id,
            f.surface.clone(),
            f.tag.clone(),
            natural_sense(f),
            border,
        );
        if face.closed() {
            face.base = match face_probe_point(solid, id, tol) {
                Some(q) => 1 - face.turns(q),
                None => 1,
            };
        }
        face
    }

    /// Ist der Träger in sich geschlossen (Kugel, Torus)?
    fn closed(&self) -> bool {
        is_closed(&self.surface)
    }

    /// Anteil der Fläche an ihrem geschlossenen Träger, mit der Umlaufzahl gewichtet.
    fn share(&self) -> f64 {
        let turn = 2.0 * PI;
        let spans = || {
            self.borders
                .iter()
                .flat_map(|b| b.uv.windows(2).map(|w| (w[0], w[1])))
        };
        let sum: f64 = match &self.chart {
            // Unter einem Randstück nach −u liegt das Innere.
            Surface::Sphere { .. } => spans()
                .map(|(a, c)| -(c.x - a.x) / turn * 0.5 * (1.0 + (0.5 * (a.y + c.y)).sin()))
                .sum(),
            Surface::Torus { major, minor, .. } => {
                let low = self.level - turn;
                let part = |a: DVec2, c: DVec2| {
                    let v = 0.5 * (a.y + c.y);
                    let v = v - turn * ((v - self.level) / turn).ceil();
                    let area = (v - low) + minor / major * (v.sin() - low.sin());
                    -(c.x - a.x) / turn * area / turn
                };
                spans()
                    .map(|(a, c)| match self.at_level(a, c) {
                        Some((u, up)) => {
                            let m = DVec2::new(u, a.y + (c.y - a.y) * (u - a.x) / (c.x - a.x));
                            let m = if m.y.is_finite() { m } else { (a + c) * 0.5 };
                            let leg = u - turn * ((u - PI) / turn).ceil();
                            part(a, m) + part(m, c) + up * (leg + PI) / turn
                        }
                        None => part(a, c),
                    })
                    .sum()
            }
            _ => 0.0,
        };
        f64::from(self.base) + sum * self.sense.signum()
    }

    /// Wo ein Randstück des Torus die Höhe `level` kreuzt, und ob nach +v (1) oder −v (−1).
    fn at_level(&self, a: DVec2, c: DVec2) -> Option<(f64, f64)> {
        let turn = 2.0 * PI;
        let lap = |v: f64| ((v - self.level) / turn).ceil();
        if lap(a.y) == lap(c.y) {
            return None;
        }
        let v = self.level + turn * lap(a.y).min(lap(c.y));
        let u = a.x + (c.x - a.x) * (v - a.y) / (c.y - a.y);
        Some((u, (c.y - a.y).signum()))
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
            Surface::Cylinder { radius, .. }
            | Surface::Cone { radius, .. }
            | Surface::EllipticCone { radius, .. }
            | Surface::EllipticCylinder { major: radius, .. } => radius.abs().max(1.0),
            Surface::Sphere { .. } | Surface::Torus { .. } => 1.0,
        }
    }

    /// Umlaufzahl des Rands um den Punkt `p` des Trägers: Gezählt werden die Randstücke auf dem Weg
    /// in Richtung `v` zu einem Ort, an dem die Umlaufzahl bekannt ist (außerhalb 0, sonst
    /// [`HullFace::base`]).
    fn turns(&self, p: DVec3) -> i32 {
        let turn = 2.0 * PI;
        let (u, v) = self.chart.project(p);
        let mut q = DVec2::new(u, v);
        // Beim Kegel weg von der Spitze.
        let up = match &self.surface {
            Surface::Cone { slope, .. } | Surface::EllipticCone { slope, .. } if *slope < 0.0 => {
                -1.0
            }
            _ => 1.0,
        };
        let ring = matches!(self.surface, Surface::Torus { .. });
        if ring {
            q.x -= turn * ((q.x - PI) / turn).ceil();
            q.y -= turn * ((q.y - self.level) / turn).ceil();
        }
        let mut sum = 0;
        let u_period = self.chart.u_period();
        for b in &self.borders {
            for (i, w) in b.uv.windows(2).enumerate() {
                let n = (b.uv.len() - 1) as f64;
                let f = (i as f64 / n, (i + 1) as f64 / n);
                // Umläufe in v, in denen dieses Stück liegt.
                let laps = if ring {
                    let lap = |v: f64| ((v - self.level) / turn).ceil() as i64;
                    let (a, c) = (w[0].y.min(w[1].y), w[0].y.max(w[1].y));
                    let pad = 0.2 * (c - a) + 1e-9;
                    lap(a - pad)..=lap(c + pad)
                } else {
                    0..=0
                };
                for k in span_shifts(w[0].x, w[1].x, q.x, u_period) {
                    for j in laps.clone() {
                        let shift = turn * j as f64;
                        let at = DVec2::new(q.x + k, q.y + shift);
                        let top = if ring {
                            self.level + shift
                        } else {
                            f64::INFINITY
                        };
                        sum += self.crossing(b, f, (w[0], w[1]), at, (up, top), 0);
                    }
                }
                if ring && let Some((u, up)) = self.at_level(w[0], w[1]) {
                    // Danach führt der Weg entlang `level` nach +u bis π; er verlässt das Innere,
                    // wo der Rand nach +v läuft.
                    if u - turn * ((u - PI) / turn).ceil() > q.x {
                        sum += up as i32;
                    }
                }
            }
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
        (up, top): (f64, f64),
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
            let m = uv_near(&self.chart, b.seg.at(fm), Some((a + c) * 0.5));
            return self.crossing(b, (f0, fm), (a, m), q, (up, top), depth + 1)
                + self.crossing(b, (fm, f1), (m, c), q, (up, top), depth + 1);
        }
        if (a.x <= q.x) == (c.x <= q.x) {
            return 0;
        }
        let v = a.y + (c.y - a.y) * (q.x - a.x) / (c.x - a.x);
        if (v - q.y) * up <= 0.0 || v > top {
            return 0;
        }
        // Gegen den Uhrzeigersinn liegt das Innere links: Der Weg nach oben verlässt es dort, wo
        // der Rand nach −u läuft.
        let left = if c.x < a.x { 1 } else { -1 };
        if up > 0.0 { left } else { -left }
    }

    /// Treffer des Strahls auf dem unbegrenzten Träger.
    fn hits(&self, p: DVec3, dir: DVec3) -> Vec<DVec3> {
        let f = self.surface.frame();
        // Ovale werden entlang der kleinen Halbachse rund gestreckt; der Kurvenwert bleibt dabei.
        let ratio = self.surface.axis_ratio();
        let local = |v: DVec3| DVec3::new(v.dot(f.x), v.dot(f.y) / ratio, v.dot(f.z));
        let (o, d) = (local(p - f.origin), local(dir));
        let ts: Vec<f64> = match &self.surface {
            Surface::Plane { .. } => {
                if d.z.abs() < 1e-12 {
                    vec![]
                } else {
                    vec![-o.z / d.z]
                }
            }
            Surface::Cylinder { radius, .. } | Surface::EllipticCylinder { major: radius, .. } => {
                quadratic(
                    d.x * d.x + d.y * d.y,
                    2.0 * (o.x * d.x + o.y * d.y),
                    o.x * o.x + o.y * o.y - radius * radius,
                )
            }
            Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. } => {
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
        if let Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. } =
            &self.surface
        {
            let tip = -radius / slope;
            let beside = tip + 1e-3 * slope.signum();
            if self.turns(self.surface.point(0.1234, beside)) != 0 {
                pts.push(self.surface.point(0.0, tip));
            }
        }
        pts
    }

    /// Hüllquader der Fläche.
    pub(crate) fn extent(&self) -> (DVec3, DVec3) {
        // Ebene, Zylinder und Kegel liegen zwischen ihren Randpunkten; Kugel und Torus wölben sich
        // darüber hinaus, wo ihr äußerster Punkt zur Fläche gehört.
        let tops: Vec<DVec3> = match &self.surface {
            Surface::Sphere { frame, radius } => sphere_extremes(frame, *radius).concat(),
            Surface::Torus {
                frame,
                major,
                minor,
            } => torus_extremes(frame, *major, *minor).concat(),
            _ => Vec::new(),
        };
        let own = tops.into_iter().filter(|q| self.turns(*q) != 0);
        let rim = self
            .borders
            .iter()
            .flat_map(|b| (0..=64).map(|i| b.seg.at(f64::from(i) / 64.0)));
        rim.chain(self.rim())
            .chain(own)
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            })
    }

    /// Gehört der Punkt `q` des Trägers zu dieser Fläche?
    pub(crate) fn covers(&self, q: DVec3, tol: &Tolerance) -> bool {
        if self.surface.implicit(q).abs() > 10.0 * tol.linear {
            return false;
        }
        self.turns(q) != 0
    }
}

fn is_closed(s: &Surface) -> bool {
    matches!(s, Surface::Sphere { .. } | Surface::Torus { .. })
}

/// Der Träger mit günstigen Parametern für die Umlaufzählung und beim Torus die Höhe, an der sie
/// endet: Beides so, dass der Rand weit weg bleibt.
fn chart(surface: &Surface, border: &[Seg]) -> (Surface, f64) {
    const SAMPLES: usize = 32;
    let own = (surface.clone(), PI);
    if border.is_empty() {
        return own;
    }
    let points = || (0..=SAMPLES).map(|i| i as f64 / SAMPLES as f64);
    match surface {
        Surface::Sphere { frame, radius } => {
            let dirs: Vec<DVec3> = border
                .iter()
                .flat_map(|s| points().map(|f| (s.at(f) - frame.origin) / *radius))
                .collect();
            let mut best = (-1.0, frame.z);
            for (x, y, z) in [
                (0, 0, 1),
                (1, 0, 0),
                (0, 1, 0),
                (1, 1, 0),
                (1, -1, 0),
                (1, 0, 1),
                (1, 0, -1),
                (0, 1, 1),
                (0, 1, -1),
                (1, 1, 1),
                (1, 1, -1),
                (1, -1, 1),
                (-1, 1, 1),
            ] {
                let a = frame.x * f64::from(x) + frame.y * f64::from(y) + frame.z * f64::from(z);
                let a = a.normalize();
                let free = dirs
                    .iter()
                    .map(|d| 1.0 - d.dot(a).abs())
                    .fold(f64::INFINITY, f64::min);
                if free > best.0 + 1e-6 {
                    best = (free, a);
                }
            }
            let frame = planora_math::Frame::from_origin_normal(frame.origin, best.1);
            let radius = *radius;
            (Surface::Sphere { frame, radius }, PI)
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let turn = 2.0 * PI;
            let apart = |a: f64, b: f64| {
                let d = (a - b).rem_euclid(turn);
                d.min(turn - d)
            };
            let mut spans: Vec<(DVec2, DVec2)> = Vec::new();
            for s in border {
                let mut last: Option<DVec2> = None;
                for f in points() {
                    let q = uv_near(surface, s.at(f), last);
                    if let Some(p) = last {
                        spans.push((p, q));
                    }
                    last = Some(q);
                }
            }
            // Der beste von 16 Winkeln; bei Gleichstand der erste.
            let widest = |taken: &[f64]| {
                let mut best = (-1.0, PI);
                for i in 0..16 {
                    let x = PI - turn * f64::from(i) / 16.0;
                    let free = taken
                        .iter()
                        .map(|t| apart(*t, x))
                        .fold(f64::INFINITY, f64::min);
                    if free > best.0 + 1e-6 {
                        best = (free, x);
                    }
                }
                best.1
            };
            // Steile Stücke dürfen die Höhe kreuzen, flache sollen ihr fern bleiben.
            let flat: Vec<f64> = spans
                .iter()
                .filter(|(a, c)| (c.y - a.y).abs() < (c.x - a.x).abs())
                .map(|(a, _)| a.y)
                .collect();
            let level = widest(&flat);
            let crossed: Vec<f64> = spans
                .iter()
                .filter(|(a, c)| ((a.y - level) / turn).ceil() != ((c.y - level) / turn).ceil())
                .map(|(a, _)| a.x)
                .collect();
            let (sin, cos) = (widest(&crossed) - PI).sin_cos();
            let frame = planora_math::Frame {
                x: frame.x * cos + frame.y * sin,
                y: frame.y * cos - frame.x * sin,
                ..*frame
            };
            let (major, minor) = (*major, *minor);
            (
                Surface::Torus {
                    frame,
                    major,
                    minor,
                },
                level,
            )
        }
        _ => own,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::make_cylinder;

    /// Ein verkehrt herum laufender Rand gibt je nach Richtung eine andere Umlaufzahl.
    #[test]
    fn a_reversed_rim_is_noticed() {
        let tol = Tolerance::default();
        let body = make_cylinder(5.0, 20.0, &tol).unwrap();
        let mut hull = Hull::of(&body, &tol);
        assert!(hull.confirms(&body, &tol));
        let round = |f: &&mut HullFace| matches!(f.surface, Surface::Cylinder { .. });
        let side = hull.faces.iter_mut().find(round).unwrap();
        let b = &mut side.borders[0];
        *b = Border::new(b.seg.reversed(), &side.chart);
        assert!(!hull.confirms(&body, &tol));
    }

    /// Fehlt dem Ergebnis ein ganzes Loch, passt jede vorhandene Fläche; die Hülle merkt es trotzdem.
    #[test]
    fn a_lost_hole_is_noticed() {
        let tol = Tolerance::default();
        let block = make_cylinder(20.0, 20.0, &tol).unwrap();
        let bolt = make_cylinder(5.0, 20.0, &tol).unwrap();
        let ring = crate::boolean::boolean(&block, &bolt, crate::BoolOp::Difference, &tol).unwrap();
        let hull = Hull::of(&ring, &tol);
        assert!(hull.confirms(&ring, &tol) && !hull.lacks(&ring, &tol));
        assert!(hull.lacks(&block, &tol));
    }
}
