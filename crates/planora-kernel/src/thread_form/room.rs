//! Prüft, ob neben einer Wand Platz für ein Gewinde ist. Zwischen Spitze und Grund muss über die
//! ganze Länge volles Material stehen: Reicht dort eine andere Fläche hinein, durchdränge sich der
//! Körper selbst, und `validate` sähe es nicht.
//!
//! Der Raum des Gewindes ist ein Rohr um die Achse, also ein Rechteck in Radius und Höhe. Kein
//! Punkt einer anderen Fläche darf darin liegen: Geprüft werden alle Kanten und dann das Innere der
//! Flächen.

use super::ThreadFormError;
use crate::boolean::uv::{Containment, FaceAccel, point_in_face_with};
use crate::boolean::{FaceGeom, face_geom};
use crate::bounds::curve_extremes;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, Face, Solid, Vertex};
use planora_math::nurbs::{KnotVector, NurbsCurve, NurbsSurface};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use std::cell::{Cell, OnceCell};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

/// So viel Material (mm) muss hinter dem Grund mindestens stehen bleiben.
const MIN_WALL: f64 = 1e-3;
/// Feinste Zelle der Suche im Inneren gekrümmter und schräger Flächen, Anteil der Gewindetiefe.
const FINEST_CELL: f64 = 1.0 / 32.0;
/// So weit (Anteil der Gewindetiefe) bleibt die Suche dort vom Rand der Wand weg, an dem die
/// Nachbarflächen ansetzen dürfen.
const RIM_GAP: f64 = 1.0 / 8.0;
/// So oft wird auf Abbruch geprüft (Zahl der Schritte).
const CANCEL_EVERY: u32 = 1024;

/// Abschnitt eines Rohrs um die Achse: Radius von `r.x` bis `r.y`, Höhe von `z.x` bis `z.y`.
#[derive(Clone, Copy)]
struct Tube {
    r: DVec2,
    z: DVec2,
}

impl Tube {
    fn grown(&self, by: f64) -> Tube {
        Tube {
            r: DVec2::new((self.r.x - by).max(0.0), self.r.y + by),
            z: DVec2::new(self.z.x - by, self.z.y + by),
        }
    }

    /// Abstand zum Punkt mit Radius und Höhe `p`, innen 0.
    fn distance(&self, p: DVec2) -> f64 {
        let off = |x: f64, range: DVec2| (range.x - x).max(x - range.y).max(0.0);
        off(p.x, self.r).hypot(off(p.y, self.z))
    }

    fn contains(&self, p: DVec2) -> bool {
        self.distance(p) == 0.0
    }

    /// Ein Punkt der Geraden durch `p` in Richtung `d`, wenn sie das Rechteck trifft.
    fn on_line(&self, p: DVec2, d: DVec2) -> Option<DVec2> {
        let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
        for (p, d, range) in [(p.x, d.x, self.r), (p.y, d.y, self.z)] {
            if d == 0.0 {
                if p < range.x || p > range.y {
                    return None;
                }
            } else {
                let (a, b) = ((range.x - p) / d, (range.y - p) / d);
                (t0, t1) = (t0.max(a.min(b)), t1.min(a.max(b)));
            }
        }
        (t0 <= t1).then(|| p + d * (0.5 * (t0 + t1)))
    }

    /// Mindestens ein Punkt jedes Kreisbogens, den das Rechteck aus dem Kreis schneidet.
    fn on_circle(&self, center: DVec2, radius: f64) -> Vec<DVec2> {
        let mut points = vec![center + DVec2::new(radius, 0.0)];
        for r in [self.r.x, self.r.y] {
            let h = (radius.powi(2) - (r - center.x).powi(2)).sqrt();
            points.extend([-h, h].map(|h| DVec2::new(r, center.y + h)));
        }
        for z in [self.z.x, self.z.y] {
            let w = (radius.powi(2) - (z - center.y).powi(2)).sqrt();
            points.extend([-w, w].map(|w| DVec2::new(center.x + w, z)));
        }
        // Ohne Schnittpunkt ist die Wurzel NaN, der Punkt fällt weg.
        let within = |x: f64, range: DVec2| x >= range.x && x <= range.y;
        points.retain(|p| within(p.x, self.r) && within(p.y, self.z));
        points
    }
}

/// Wand und Raum eines Gewindes.
pub(super) struct Room<'a> {
    pub(super) solid: &'a Solid,
    pub(super) wall: Id<Face>,
    pub(super) frame: &'a Frame,
    pub(super) crest: f64,
    pub(super) root: f64,
    /// Anfang und Ende des Gewindes in `frame`.
    pub(super) span: [f64; 2],
    /// Stirnflächen, die den Umriss bekommen. Ihre Fläche darf am Raum liegen, ihre übrigen Ränder
    /// nicht.
    pub(super) end_planes: Vec<Id<Face>>,
    pub(super) tol: &'a Tolerance,
    pub(super) cancel: Option<&'a AtomicBool>,
}

impl Room<'_> {
    /// [`ThreadFormError::Neighbour`], wenn eine andere Fläche in den Raum des Gewindes reicht.
    pub(super) fn check(&self) -> Result<(), ThreadFormError> {
        let steps = Steps {
            cancel: self.cancel,
            count: Cell::new(0),
        };
        let wall_edges: HashSet<Id<Edge>> = face_edges(&self.solid.faces[self.wall]).collect();
        let rim: HashSet<Id<Vertex>> = wall_edges
            .iter()
            .map(|e| &self.solid.edges[*e])
            .flat_map(|e| [e.start, e.end])
            .collect();
        let at_rim = |e: &Edge| rim.contains(&e.start) || rim.contains(&e.end);
        for (id, edge) in self.solid.edges.iter() {
            if !wall_edges.contains(&id) && self.edge_enters(edge, at_rim(edge), &steps)? {
                return Err(ThreadFormError::Neighbour);
            }
        }
        for (id, face) in self.solid.faces.iter() {
            if id == self.wall || self.end_planes.contains(&id) {
                continue;
            }
            let at_rim = face_edges(face).any(|e| at_rim(&self.solid.edges[e]));
            if self.face_enters(id, at_rim, &steps)? {
                return Err(ThreadFormError::Neighbour);
            }
        }
        Ok(())
    }

    /// Ist die Fläche eine Drehfläche um die Achse, je Ring im Raum mindestens ein Punkt (Radius,
    /// Höhe). Ob die Fläche ihn auch bedeckt, hängt vom Winkel ab.
    pub(super) fn coaxial_points(&self, id: Id<Face>) -> Vec<DVec2> {
        let tube = self.exact_tube(true);
        let hits = self.coaxial_hits(&self.solid.faces[id].surface, &tube);
        hits.unwrap_or_default()
    }

    /// Raum ohne einen Streifen `rim_gap` an der Spitze.
    fn tube(&self, rim_gap: f64) -> Tube {
        let crest = self.crest + (self.root - self.crest).signum() * rim_gap;
        Tube {
            r: DVec2::new(crest.min(self.root), crest.max(self.root)),
            z: DVec2::from(self.span),
        }
    }

    /// Raum für die genaue Prüfung. Was am Rand der Wand ansetzt (`at_rim`), darf ihn dort berühren.
    fn exact_tube(&self, at_rim: bool) -> Tube {
        if at_rim {
            let gap = MIN_WALL.min(0.1 * (self.crest - self.root).abs());
            self.tube(gap).grown(self.tol.linear)
        } else {
            self.tube(0.0).grown(MIN_WALL)
        }
    }

    /// Radius und Höhe eines Punkts.
    fn meridian(&self, p: DVec3) -> DVec2 {
        let p = self.frame.to_local(p);
        DVec2::new(p.truncate().length(), p.z)
    }

    fn edge_enters(&self, e: &Edge, at_rim: bool, steps: &Steps) -> Result<bool, ThreadFormError> {
        let tube = self.exact_tube(at_rim);
        let speed = match &e.curve {
            Curve::Line { .. } => 1.0,
            Curve::Circle { frame, .. } if self.is_axis(frame) => 0.0,
            Curve::Circle { radius, .. } => *radius,
            Curve::Ellipse { major, minor, .. } => major.max(*minor),
            Curve::Nurbs(c) => curve_speed(c),
        };
        let mut open = vec![(e.t0.min(e.t1), e.t0.max(e.t1))];
        while let Some((a, b)) = open.pop() {
            steps.next()?;
            let mid = 0.5 * (a + b);
            let distance = tube.distance(self.meridian(e.curve.point(mid)));
            if distance == 0.0 {
                return Ok(true);
            }
            let reach = 0.5 * (b - a) * speed;
            if distance <= reach && reach > 0.25 * MIN_WALL {
                open.extend([(a, mid), (mid, b)]);
            }
        }
        Ok(false)
    }

    /// Reicht das Innere der Fläche in den Raum? Ihre Ränder tun es nicht.
    fn face_enters(
        &self,
        id: Id<Face>,
        at_rim: bool,
        steps: &Steps,
    ) -> Result<bool, ThreadFormError> {
        let surface = &self.solid.faces[id].surface;
        if let Some(points) = self.coaxial_hits(surface, &self.exact_tube(at_rim)) {
            // Um die Achse gedreht bleibt alles im Raum. Ein Ring ohne Rand liegt deshalb ganz in
            // der Fläche oder ganz außerhalb, ein Punkt genügt.
            let g = LazyFace::new(self.solid, id);
            let covers = |p: &DVec2| g.covers(self.frame.point(p.x, 0.0, p.y), self.tol);
            return Ok(points.iter().any(covers));
        }
        let depth = (self.crest - self.root).abs();
        let tube = self.tube(if at_rim { RIM_GAP * depth } else { 0.0 });
        match surface {
            Surface::Nurbs(data) => {
                self.freeform_enters(id, data.surface(), &tube, FINEST_CELL * depth, steps)
            }
            _ => self.analytic_enters(id, &tube, FINEST_CELL * depth, steps),
        }
    }

    /// Liegt die z-Achse von `frame` auf der Achse der Wand?
    fn is_axis(&self, frame: &Frame) -> bool {
        self.is_across(frame) && self.meridian(frame.origin).x <= self.tol.linear
    }

    fn is_across(&self, frame: &Frame) -> bool {
        frame.z.cross(self.frame.z).length() <= self.tol.angular
    }

    /// Punkte (Radius, Höhe) der Fläche in `tube`, mindestens einer je Ring; `None`, wenn die Fläche
    /// keine Drehfläche um die Achse der Wand ist.
    fn coaxial_hits(&self, surface: &Surface, tube: &Tube) -> Option<Vec<DVec2>> {
        let at = |frame: &Frame| self.meridian(frame.origin).y;
        let up = |frame: &Frame| frame.z.dot(self.frame.z).signum();
        match surface {
            Surface::Plane { frame } if self.is_across(frame) => {
                let hit = tube.on_line(DVec2::new(0.0, at(frame)), DVec2::X);
                Some(hit.into_iter().collect())
            }
            Surface::Cylinder { frame, radius } if self.is_axis(frame) => {
                let hit = tube.on_line(DVec2::new(*radius, 0.0), DVec2::Y);
                Some(hit.into_iter().collect())
            }
            Surface::Cone {
                frame,
                radius,
                slope,
            } if self.is_axis(frame) => {
                let hit = tube.on_line(
                    DVec2::new(*radius, at(frame)),
                    DVec2::new(*slope, up(frame)),
                );
                Some(hit.into_iter().collect())
            }
            Surface::Sphere { frame, radius }
                if self.meridian(frame.origin).x <= self.tol.linear =>
            {
                Some(tube.on_circle(DVec2::new(0.0, at(frame)), *radius))
            }
            Surface::Torus {
                frame,
                major,
                minor,
            } if self.is_axis(frame) => {
                // Bei einem Spindeltorus reicht der gespiegelte Kreis über die Achse.
                let circle = |x: f64| tube.on_circle(DVec2::new(x, at(frame)), *minor);
                Some([*major, -major].into_iter().flat_map(circle).collect())
            }
            _ => None,
        }
    }

    /// Teilt den Raum in Zellen, bis die Fläche keine mehr trifft oder ein Punkt gefunden ist.
    fn analytic_enters(
        &self,
        id: Id<Face>,
        tube: &Tube,
        finest: f64,
        steps: &Steps,
    ) -> Result<bool, ThreadFormError> {
        let surface = &self.solid.faces[id].surface;
        let bounds = self.edge_box(id);
        let coarse = Tolerance {
            linear: finest,
            ..*self.tol
        };
        let (g, hit_zone) = (LazyFace::new(self.solid, id), tube.grown(finest));
        let size = DVec3::new(tube.r.y - tube.r.x, TAU, tube.z.y - tube.z.x);
        let center = DVec3::new(0.5 * tube.r.element_sum(), 0.0, 0.5 * tube.z.element_sum());
        let mut open = vec![(center, 0.5 * size)];
        while let Some((c, half)) = open.pop() {
            steps.next()?;
            let extent = half * DVec3::new(1.0, tube.r.y, 1.0);
            let reach = extent.length();
            let p = self.frame.point(c.x * c.y.cos(), c.x * c.y.sin(), c.z);
            let far = |(lo, hi): (DVec3, DVec3)| p.distance(p.clamp(lo, hi)) > reach;
            if surface_distance(surface, p) > reach || bounds.is_some_and(far) {
                continue;
            }
            if reach > finest {
                let axis = if extent.x >= extent.y.max(extent.z) {
                    DVec3::X
                } else if extent.y >= extent.z {
                    DVec3::Y
                } else {
                    DVec3::Z
                };
                let part = half * (DVec3::ONE - 0.5 * axis);
                open.extend([-1.0, 1.0].map(|s| (c + part * axis * s, part)));
                continue;
            }
            let (u, v) = surface.project(p);
            let q = surface.point(u, v);
            if hit_zone.contains(self.meridian(q)) && g.covers(q, &coarse) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Teilt die Freiformfläche in Felder, bis keines mehr in den Raum reicht oder ein Punkt
    /// gefunden ist.
    fn freeform_enters(
        &self,
        id: Id<Face>,
        surface: &NurbsSurface,
        tube: &Tube,
        finest: f64,
        steps: &Steps,
    ) -> Result<bool, ThreadFormError> {
        let hit_zone = tube.grown(finest);
        let (nu, nv) = surface.counts();
        let control = (0..nu).flat_map(|i| (0..nv).map(move |j| (i, j)));
        let (lo, hi) = control
            .map(|(i, j)| self.frame.to_local(surface.control_at(i, j)))
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            });
        let nearest = DVec2::ZERO.clamp(lo.truncate(), hi.truncate()).length();
        if nearest > hit_zone.r.y || lo.z > hit_zone.z.y || hi.z < hit_zone.z.x {
            return Ok(false);
        }
        let coarse = Tolerance {
            linear: finest,
            ..*self.tol
        };
        let g = LazyFace::new(self.solid, id);
        let speed = surface_speed(surface);
        let ((u0, u1), (v0, v1)) = surface.domain();
        let center = 0.5 * DVec2::new(u0 + u1, v0 + v1);
        let mut open = vec![(center, 0.5 * DVec2::new(u1 - u0, v1 - v0))];
        while let Some((c, half)) = open.pop() {
            steps.next()?;
            let p = surface.point(c.x, c.y);
            let m = self.meridian(p);
            let extent = half * speed;
            let reach = extent.element_sum();
            if tube.distance(m) > reach {
                continue;
            }
            if reach > finest {
                let axis = if extent.x >= extent.y {
                    DVec2::X
                } else {
                    DVec2::Y
                };
                let part = half * (DVec2::ONE - 0.5 * axis);
                open.extend([-1.0, 1.0].map(|s| (c + part * axis * s, part)));
            } else if hit_zone.contains(m) && g.covers(p, &coarse) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Quader um die Ränder der Fläche, wenn er auch die Fläche selbst enthält.
    fn edge_box(&self, id: Id<Face>) -> Option<(DVec3, DVec3)> {
        let face = &self.solid.faces[id];
        if matches!(
            face.surface,
            Surface::Sphere { .. } | Surface::Torus { .. } | Surface::Nurbs(_)
        ) {
            return None;
        }
        let points = face_edges(face).flat_map(|e| {
            let e = &self.solid.edges[e];
            match &e.curve {
                Curve::Nurbs(c) => c.control_points().to_vec(),
                curve => curve_extremes(curve, e.t0, e.t1),
            }
        });
        Some(
            points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            }),
        )
    }
}

/// Zählt Schritte und bricht auf Wunsch ab.
struct Steps<'a> {
    cancel: Option<&'a AtomicBool>,
    count: Cell<u32>,
}

impl Steps<'_> {
    fn next(&self) -> Result<(), ThreadFormError> {
        let n = self.count.get();
        self.count.set(n.wrapping_add(1));
        if n.is_multiple_of(CANCEL_EVERY) && self.cancel.is_some_and(|c| c.load(Ordering::Relaxed))
        {
            return Err(ThreadFormError::Cancelled);
        }
        Ok(())
    }
}

/// Begrenzte Fläche, erst beim ersten Gebrauch aufbereitet.
pub(super) struct LazyFace<'a> {
    solid: &'a Solid,
    id: Id<Face>,
    geom: OnceCell<(FaceGeom, FaceAccel)>,
}

impl<'a> LazyFace<'a> {
    pub(super) fn new(solid: &'a Solid, id: Id<Face>) -> Self {
        LazyFace {
            solid,
            id,
            geom: OnceCell::new(),
        }
    }

    /// Liegt der Punkt der Trägerfläche in der Fläche oder auf ihrem Rand?
    pub(super) fn covers(&self, p: DVec3, tol: &Tolerance) -> bool {
        let (g, accel) = self
            .geom
            .get_or_init(|| (face_geom(self.solid, self.id), FaceAccel::new()));
        point_in_face_with(g, accel, p, tol) != Containment::Outside
    }
}

fn face_edges(face: &Face) -> impl Iterator<Item = Id<Edge>> + '_ {
    std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|lp| lp.half_edges.iter().map(|he| he.edge))
}

/// Abstand zur unbegrenzten analytischen Fläche, höchstens der wahre. Bei Kegeln zählt nur der
/// Mantel mit positivem Radius; Flächen auf dem zweiten hinter der Spitze kennt der Kernel nicht
/// (siehe [`Surface::project`]).
fn surface_distance(surface: &Surface, p: DVec3) -> f64 {
    let outer = surface.implicit(p).abs();
    match surface {
        // `implicit` kennt den inneren Teil des Spindeltorus nicht.
        Surface::Torus {
            frame,
            major,
            minor,
        } if major < minor => {
            let q = frame.to_local(p);
            let inner = (q.truncate().length() + major).hypot(q.z) - minor;
            outer.min(inner.abs())
        }
        _ => outer,
    }
}

/// Obergrenze der Geschwindigkeit eines Kontrollpolygons: Schritt je Knotenabstand.
fn polygon_speed(knots: &KnotVector, steps: impl Fn(usize) -> f64) -> f64 {
    let (p, values) = (knots.degree(), knots.knots());
    (1..knots.basis_count())
        .map(|i| {
            let step = steps(i);
            let width = values[i + p] - values[i];
            if step == 0.0 {
                0.0
            } else {
                p as f64 * step / width
            }
        })
        .fold(0.0, f64::max)
}

/// Aufschlag für ungleiche Gewichte (für rationale Bézierkurven gilt die Schranke genau so).
fn weight_factor(weights: impl Iterator<Item = f64>) -> f64 {
    let (lo, hi) = weights.fold((f64::INFINITY, 0.0f64), |(lo, hi), w| {
        (lo.min(w), hi.max(w))
    });
    (hi / lo).powi(2)
}

fn curve_speed(c: &NurbsCurve) -> f64 {
    let points = c.control_points();
    let step = |i: usize| points[i].distance(points[i - 1]);
    polygon_speed(c.knots(), step) * weight_factor(c.weights().iter().copied())
}

/// Obergrenzen der Geschwindigkeit in beiden Richtungen.
fn surface_speed(s: &NurbsSurface) -> DVec2 {
    let (nu, nv) = s.counts();
    let along_u = |i: usize| {
        (0..nv)
            .map(|j| s.control_at(i, j).distance(s.control_at(i - 1, j)))
            .fold(0.0, f64::max)
    };
    let along_v = |j: usize| {
        (0..nu)
            .map(|i| s.control_at(i, j).distance(s.control_at(i, j - 1)))
            .fold(0.0, f64::max)
    };
    let weights = (0..nu).flat_map(|i| (0..nv).map(move |j| s.weight_at(i, j)));
    let factor = weight_factor(weights);
    factor
        * DVec2::new(
            polygon_speed(s.knots_u(), along_u),
            polygon_speed(s.knots_v(), along_v),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::{BoolOp, boolean};
    use crate::primitives::{make_box, make_cylinder};

    /// Der Abbruch wirkt auch, wenn er erst während der Prüfung kommt.
    #[test]
    fn a_later_cancel_stops_the_search() {
        let stop = AtomicBool::new(false);
        let steps = Steps {
            cancel: Some(&stop),
            count: Cell::new(0),
        };
        assert_eq!(steps.next(), Ok(()));
        stop.store(true, Ordering::Relaxed);
        let more = (0..CANCEL_EVERY).position(|_| steps.next().is_err());
        assert_eq!(more, Some(CANCEL_EVERY as usize - 1));
    }

    #[test]
    fn a_cancelled_check_says_so() {
        let tol = Tolerance::default();
        // Viertelloch an der Ecke eines Quaders: Seine geraden Kanten müssen abgesucht werden.
        let block = make_box(DVec3::splat(20.0), &tol).unwrap();
        let tool = make_cylinder(5.0, 20.0, &tol).unwrap();
        let solid = boolean(&block, &tool, BoolOp::Difference, &tol).unwrap();
        let is_wall = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
        let wall = solid.faces.iter().find(|(_, f)| is_wall(f)).unwrap().0;
        let stop = AtomicBool::new(true);
        let check = |cancel| {
            Room {
                solid: &solid,
                wall,
                frame: &Frame::WORLD,
                crest: 5.0,
                root: 6.0,
                span: [2.0, 18.0],
                end_planes: Vec::new(),
                tol: &tol,
                cancel,
            }
            .check()
        };
        assert_eq!(check(None), Err(ThreadFormError::Neighbour));
        assert_eq!(check(Some(&stop)), Err(ThreadFormError::Cancelled));
    }
}
