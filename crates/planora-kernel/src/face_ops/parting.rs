//! Silhouette geteilt (Teilprojekt 13, Etappe 3): Trennebene aus dem Umriss eines Körpers.
//!
//! Der Umriss ist der Rand des Schattens in Ansichtsrichtung. Er besteht aus festen Linien, an denen
//! der Körper von vorn nach hinten umschlägt, und aus Wänden längs der Richtung. Feste Linien
//! bestimmen die Ebene; gibt es keine, liegt sie quer zur Richtung in der Mitte der Höhe, die alle
//! Außenwände gemeinsam haben.

use super::cutter::Cutter;
use super::error::FaceOpError;
use super::free_outline::{free_outline, is_free_wall, ruling};
use super::split_body::{BodySplit, split_body};
use super::split_faces::{FaceCutter, split_faces};
use crate::boolean::face_box;
use crate::boolean::{
    Containment, CurveSurface, FaceGeom, Seg, curve_in_face, curve_surface_roots, face_geom,
    pipeline_tol, point_in_face, seg_intersections,
};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Edge, EdgeUse, Face, Solid, edge_uses};
use planora_i18n::tr;
use planora_math::{DVec3, Frame, PI, TAU, Tolerance};
use std::sync::atomic::AtomicBool;

/// Unter diesem Betrag steht eine Fläche längs der Ansichtsrichtung (Sinus des Winkels).
const ALONG: f64 = 1e-9;
/// Proben je Kante oder Umrisslinie.
const LINE_PROBES: usize = 16;
/// Proben je Wandabschnitt.
const WALL_PROBES: usize = 8;
/// So weit neben dem Ende eines Abschnitts wird geprobt; der Wert am Ende folgt daraus.
const NEAR_END: f64 = 1e-3;

/// Lage der Trennlinie.
#[derive(Clone, Copy, Debug)]
pub enum Parting {
    /// `z` zeigt zur Seite der Ansichtsrichtung.
    Plane(Frame),
    NotPlanar,
}

/// Vorgang von „Silhouette geteilt“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SilhouetteKind {
    /// Nur Flächen teilen.
    Faces,
    /// Körper mit Wandung teilen.
    Shell,
    /// Volumenkörper teilen.
    Solid,
}

/// Teilt den Körper an seinem Umriss. `outside` liegt in Ansichtsrichtung, `inside` dahinter. Bei
/// „Nur Flächen“ kommt ein Körper in `outside` zurück, unverändert, wenn es nichts zu teilen gibt.
pub fn silhouette_split(
    solid: &Solid,
    view: DVec3,
    kind: SilhouetteKind,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<BodySplit, FaceOpError> {
    if kind == SilhouetteKind::Shell && solid.shells.len() < 2 {
        return Err(FaceOpError::NoShell);
    }
    let found = parting(solid, view, tol)?;
    if kind == SilhouetteKind::Faces {
        return outlined(solid, view.normalize(), found, tol, cancel).map(|s| BodySplit {
            inside: Vec::new(),
            outside: vec![s],
        });
    }
    let Parting::Plane(frame) = found else {
        return Err(FaceOpError::PartingNotPlanar);
    };
    split_body(solid, &Cutter::Plane(frame), true, tol, cancel)
}

/// Teilt gewölbte Flächen an ihren Umrisslinien und Wände an der Trennebene.
fn outlined(
    solid: &Solid,
    view: DVec3,
    parting: Parting,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, FaceOpError> {
    let cut = |s: Solid, faces: &[Id<Face>], c: FaceCutter<'_>| {
        if faces.is_empty() {
            return Ok(s);
        }
        match split_faces(&s, faces, &[c], tol, cancel) {
            Ok(r) => Ok(r.solid),
            Err(FaceOpError::NoIntersection) => Ok(s),
            Err(e) => Err(e),
        }
    };
    let body = Body::new(solid, view, tol)?;
    let mut lines = Vec::new();
    let mut round = Vec::new();
    for (id, g) in &body.faces {
        let own = body.outline(g)?;
        if !own.is_empty() {
            round.push(*id);
            lines.extend(own);
        }
    }
    let solid = cut(solid.clone(), &round, FaceCutter::Curves(lines))?;
    let Parting::Plane(frame) = parting else {
        return Ok(solid);
    };
    let walls: Vec<_> = Body::new(&solid, view, tol)?
        .faces
        .iter()
        .filter(|(_, g)| is_wall(&g.surface, view))
        .map(|(id, _)| *id)
        .collect();
    let cutter = Cutter::Plane(frame);
    let extend = true;
    cut(solid, &walls, FaceCutter::Surface { cutter, extend })
}

/// Bestimmt die Trennebene des Körpers in Ansichtsrichtung `view`.
pub fn parting(solid: &Solid, view: DVec3, tol: &Tolerance) -> Result<Parting, FaceOpError> {
    let view = view.normalize();
    let body = Body::new(solid, view, tol)?;
    let fixed = body.fixed_points()?;
    let walls = body.wall_spans();
    let plane = match plane_through(&fixed, view, body.gap()) {
        Fit::None => {
            let low = walls.iter().map(|w| w.low).fold(f64::MIN, f64::max);
            let high = walls.iter().map(|w| w.high).fold(f64::MAX, f64::min);
            if walls.is_empty() || low >= high - body.gap() {
                return Ok(Parting::NotPlanar);
            }
            Frame::from_origin_normal(body.center_at(0.5 * (low + high)), view)
        }
        Fit::Bent => return Ok(Parting::NotPlanar),
        Fit::Plane(f) => f,
    };
    let steep = plane.z.dot(view);
    let crossed = walls.iter().all(|w| {
        let t = (plane.origin - w.foot).dot(plane.z) / steep;
        t >= w.low - body.gap() && t <= w.high + body.gap()
    });
    Ok(if crossed {
        Parting::Plane(plane)
    } else {
        Parting::NotPlanar
    })
}

/// Steht die ganze Fläche längs der Ansichtsrichtung?
fn is_wall(s: &Surface, view: DVec3) -> bool {
    match s {
        Surface::Plane { frame } => frame.z.dot(view).abs() < ALONG,
        Surface::Cylinder { frame, .. } | Surface::EllipticCylinder { frame, .. } => {
            frame.z.cross(view).length() < ALONG
        }
        Surface::Nurbs(_) => is_free_wall(s, view),
        _ => false,
    }
}

/// Eine Stelle einer Außenwand: `foot` liegt auf Höhe 0, die Wand reicht von `low` bis `high`.
struct WallSpan {
    foot: DVec3,
    low: f64,
    high: f64,
}

enum Fit {
    /// Es gibt keine festen Linien.
    None,
    Plane(Frame),
    Bent,
}

/// Ebene durch alle Punkte, `z` zur Seite von `view`. Liegen sie auf einer Geraden, steht die Ebene
/// quer dazu möglichst quer zur Ansichtsrichtung.
fn plane_through(points: &[DVec3], view: DVec3, gap: f64) -> Fit {
    let Some(&a) = points.first() else {
        return Fit::None;
    };
    let far = |f: &dyn Fn(DVec3) -> f64| {
        let best = points.iter().max_by(|p, q| f(**p).total_cmp(&f(**q)));
        *best.unwrap_or(&a)
    };
    let along = far(&|p| p.distance(a)) - a;
    if along.length() <= gap {
        return Fit::Bent;
    }
    let along = along.normalize();
    let aside = far(&|p| (p - a).cross(along).length()) - a;
    let mut n = along.cross(aside);
    if n.length() <= gap {
        n = along.cross(view.cross(along));
    }
    let n = n.normalize_or_zero();
    let up = n.dot(view);
    if up.abs() < 1e-6 || points.iter().any(|p| (*p - a).dot(n).abs() > gap) {
        return Fit::Bent;
    }
    Fit::Plane(Frame::from_origin_normal(a, n * up.signum()))
}

struct Body<'a> {
    solid: &'a Solid,
    view: DVec3,
    tol: &'a Tolerance,
    faces: Vec<(Id<Face>, FaceGeom)>,
    /// Mitte und halbe Diagonale des Hüllquaders je Fläche.
    balls: Vec<(DVec3, f64)>,
    center: DVec3,
    reach: f64,
    /// Bis zu diesem Abstand gelten Punkte als gleich.
    gap: f64,
}

impl<'a> Body<'a> {
    fn new(solid: &'a Solid, view: DVec3, tol: &'a Tolerance) -> Result<Body<'a>, FaceOpError> {
        let faces: Vec<_> = solid
            .faces
            .iter()
            .map(|(id, _)| (id, face_geom(solid, id)))
            .collect();
        let free = |(_, g): &(Id<Face>, FaceGeom)| matches!(g.surface, Surface::Nurbs(_));
        let wide = pipeline_tol(tol, faces.iter().any(free));
        let boxes: Vec<_> = faces.iter().map(|(_, g)| face_box(g, tol)).collect();
        let low = boxes.iter().fold(DVec3::MAX, |m, b| m.min(b.0));
        let high = boxes.iter().fold(DVec3::MIN, |m, b| m.max(b.1));
        Ok(Body {
            solid,
            view,
            tol,
            faces,
            balls: boxes
                .iter()
                .map(|b| (0.5 * (b.0 + b.1), 0.5 * b.0.distance(b.1)))
                .collect(),
            center: 0.5 * (low + high),
            gap: wide.linear.max(tol.linear * 10.0),
            reach: low.distance(high),
        })
    }

    fn gap(&self) -> f64 {
        self.gap
    }

    fn center_at(&self, height: f64) -> DVec3 {
        self.center + self.view * (height - self.center.dot(self.view))
    }

    fn foot(&self, p: DVec3) -> DVec3 {
        p - self.view * p.dot(self.view)
    }

    /// Gerade in Ansichtsrichtung durch `p`, über den ganzen Körper hinaus.
    fn sight(&self, p: DVec3) -> Seg {
        let origin = self.center_at(0.0) + self.foot(p) - self.foot(self.center);
        let mid = self.center.dot(self.view);
        let dir = self.view;
        Seg::new(
            Curve::Line { origin, dir },
            mid - self.reach,
            mid + self.reach,
        )
    }

    /// Geht die Gerade durch `p` in Ansichtsrichtung am Körper vorbei?
    fn misses(&self, p: DVec3) -> bool {
        let line = self.sight(p);
        let near = |(mid, r): &(DVec3, f64)| {
            self.foot(*mid).distance(self.foot(p)) <= r + self.tol.linear * 1000.0
        };
        !self
            .faces
            .iter()
            .zip(&self.balls)
            .filter(|((_, g), ball)| near(ball) && !is_wall(&g.surface, self.view))
            .any(|((_, g), _)| {
                match curve_surface_roots(&line.curve, line.t0, line.t1, &g.surface, self.tol) {
                    CurveSurface::Lies => true,
                    CurveSurface::Roots(r) => r.iter().any(|r| {
                        let hit = line.curve.point(r.t);
                        point_in_face(g, hit, self.tol) != Containment::Outside
                    }),
                }
            })
    }

    /// Liegt `p` am Rand des Schattens, wenn es in Richtung `out` hinausgeht?
    fn at_rim(&self, p: DVec3, out: DVec3) -> bool {
        self.misses(p + out * (self.tol.linear * 100.0).max(5.0 * self.gap))
    }

    /// Umrisslinien im Inneren einer gewölbten Fläche.
    fn outline(&self, g: &FaceGeom) -> Result<Vec<Seg>, FaceOpError> {
        let mut out = Vec::new();
        for c in outline_curves(&g.surface, self.view, self.tol)? {
            out.extend(curve_in_face(&c, g, self.tol)?);
        }
        Ok(out)
    }

    /// Punkte aller festen Linien, die zum Umriss gehören.
    fn fixed_points(&self) -> Result<Vec<DVec3>, FaceOpError> {
        let mut out = Vec::new();
        let mut add = |at: &dyn Fn(f64) -> DVec3, turns: &dyn Fn(f64) -> bool| {
            for i in 0..LINE_PROBES {
                let f = (i as f64 + 0.5) / LINE_PROBES as f64;
                let p = at(f);
                let along = at(f + 1e-4) - at(f - 1e-4);
                let aside = self.view.cross(along.normalize_or_zero());
                if aside.length() < 1e-6 || !turns(f) {
                    continue;
                }
                let aside = aside.normalize();
                if self.at_rim(p, aside) || self.at_rim(p, -aside) {
                    out.push(p);
                }
            }
        };
        for (_, g) in &self.faces {
            for s in self.outline(g)? {
                add(&|f| s.at(f), &|_| true);
            }
        }
        let uses = edge_uses(self.solid);
        for (id, e) in self.solid.edges.iter() {
            let [a, b] = uses[id.index()][..] else {
                continue;
            };
            if e.is_point() || a.0 == b.0 {
                continue;
            }
            let at = |f: f64| e.curve.point(e.t0 + (e.t1 - e.t0) * f);
            add(&at, &|f| self.facing(a, e, f) * self.facing(b, e, f) < 0.0);
        }
        Ok(out)
    }

    /// Zeigt die Fläche an dieser Stelle ihrer Kante zur Ansichtsrichtung (1), weg (-1) oder steht
    /// sie längs (0)? Steht eine gewölbte Fläche nur an der Kante längs, zählt ihre Seite daneben.
    fn facing(&self, u: EdgeUse, e: &Edge, f: f64) -> f64 {
        let face = &self.solid.faces[u.0];
        if is_wall(&face.surface, self.view) {
            return 0.0;
        }
        let normal = |p: DVec3| {
            let (u, v) = face.surface.project(p);
            face.surface.normal(u, v) * if face.same_sense { 1.0 } else { -1.0 }
        };
        let t = e.t0 + (e.t1 - e.t0) * f;
        let p = e.curve.point(t);
        let up = normal(p).dot(self.view);
        // Der Fußpunkt auf einer Freiformfläche ist weniger genau.
        let free = matches!(face.surface, Surface::Nurbs(_));
        if up.abs() > if free { 1e-4 } else { 1e-7 } {
            return up.signum();
        }
        // Eine Kante kann ihre Kurve rückwärts durchlaufen. An den übrigen Flächen bleibt die
        // Rechnung, wie sie war, damit alte Modelle ihren Schnitt behalten (offene-punkte.md).
        let back = free && e.t1 < e.t0;
        let forward = if self.solid.half_edge_at(u).forward != back {
            1.0
        } else {
            -1.0
        };
        let into = normal(p).cross(e.curve.tangent(t).normalize_or_zero() * forward);
        let size = e
            .curve
            .point(e.t0)
            .distance(e.curve.point(0.5 * (e.t0 + e.t1)));
        let beside = normal(p + into * (1e-3 * size)).dot(self.view);
        if beside.abs() > ALONG {
            beside.signum()
        } else {
            0.0
        }
    }

    /// Höhenbereiche aller Außenwände, an den Enden und an Proben dazwischen.
    fn wall_spans(&self) -> Vec<WallSpan> {
        let mut out = Vec::new();
        for (_, g) in self
            .faces
            .iter()
            .filter(|(_, g)| is_wall(&g.surface, self.view))
        {
            let wall = Wall::new(g, self.view);
            let stops = wall.stops(self);
            for w in stops.windows(2) {
                let width = w[1] - w[0];
                let span = |f: f64| {
                    let (p, out) = wall.at(w[0] + width * f);
                    (self.covers(g, p) && self.at_rim(p, out)).then(|| self.span(p))?
                };
                let probes = (1..WALL_PROBES).map(|i| i as f64 / WALL_PROBES as f64);
                out.extend(probes.filter_map(span));
                // Am Ende selbst wechselt die Wand; der Wert folgt aus zwei Stellen daneben, an
                // Ovalen aus dreien.
                for (end, sign) in [(0.0, 1.0), (1.0, -1.0)] {
                    let near = span(end + sign * NEAR_END);
                    let next = span(end + sign * 2.0 * NEAR_END);
                    if let (Some(a), Some(b)) = (near, next) {
                        // Zieht die Krümmung ab; ohne dritte Stelle ist sie 0.
                        let third = g
                            .surface
                            .is_elliptic()
                            .then(|| span(end + sign * 3.0 * NEAR_END));
                        let bend = third.flatten().map_or((DVec3::ZERO, 0.0, 0.0), |c| {
                            (
                                a.foot - 2.0 * b.foot + c.foot,
                                a.low - 2.0 * b.low + c.low,
                                a.high - 2.0 * b.high + c.high,
                            )
                        });
                        out.push(WallSpan {
                            foot: 2.0 * a.foot - b.foot + bend.0,
                            low: 2.0 * a.low - b.low + bend.1,
                            high: 2.0 * a.high - b.high + bend.2,
                        });
                    }
                }
            }
        }
        out
    }

    /// Trifft die Gerade in Ansichtsrichtung durch `p` das Innere der Wand?
    fn covers(&self, g: &FaceGeom, p: DVec3) -> bool {
        !self.pieces(g, p).is_empty()
    }

    /// Abschnitte der Geraden durch `p`, die in der Wand liegen.
    fn pieces(&self, g: &FaceGeom, p: DVec3) -> Vec<(f64, f64)> {
        let line = self.sight(p);
        let mut ts: Vec<f64> = g
            .loops
            .iter()
            .flatten()
            .flat_map(|e| seg_intersections(&line, e, self.tol))
            .map(|x| line.t0 + (line.t1 - line.t0) * x.0)
            .collect();
        ts.sort_by(f64::total_cmp);
        ts.windows(2)
            .filter(|w| w[1] - w[0] > self.tol.linear * 4.0)
            .filter(|w| {
                let mid = line.curve.point(0.5 * (w[0] + w[1]));
                point_in_face(g, mid, self.tol) == Containment::Inside
            })
            .map(|w| (w[0], w[1]))
            .collect()
    }

    /// Höhenbereich aller Wände, in denen die Gerade durch `p` liegt. Öffnungen dazwischen zählen mit.
    fn span(&self, p: DVec3) -> Option<WallSpan> {
        let on = |g: &FaceGeom| {
            let (u, v) = g.surface.project(p);
            g.surface.point(u, v).distance(p) <= self.tol.linear
        };
        let walls = self
            .faces
            .iter()
            .filter(|(_, g)| is_wall(&g.surface, self.view) && on(g));
        let all: Vec<_> = walls.flat_map(|(_, g)| self.pieces(g, p)).collect();
        let low = all.iter().map(|x| x.0).reduce(f64::min)?;
        let high = all.iter().map(|x| x.1).reduce(f64::max)?;
        let foot = self.foot(p);
        Some(WallSpan { foot, low, high })
    }
}

/// Eine Wand längs der Ansichtsrichtung, von oben gesehen eine Strecke oder ein Bogen.
struct Wall<'g> {
    g: &'g FaceGeom,
    view: DVec3,
    /// Richtung der Strecke; bei Zylindern ohne Bedeutung.
    dir: DVec3,
    /// Nur bei Freiform: Ihre Richtung v (sonst u) läuft längs der Ansicht.
    free: bool,
}

impl<'g> Wall<'g> {
    fn new(g: &'g FaceGeom, view: DVec3) -> Wall<'g> {
        let dir = view.cross(g.surface.frame().z).normalize_or_zero();
        let free = match &g.surface {
            Surface::Nurbs(d) => ruling(d, view).unwrap_or(true),
            _ => false,
        };
        Wall { g, view, dir, free }
    }

    fn position(&self, p: DVec3) -> f64 {
        match &self.g.surface {
            Surface::Cylinder { .. } | Surface::EllipticCylinder { .. } => {
                self.g.surface.project(p).0.rem_euclid(TAU)
            }
            Surface::Nurbs(d) => {
                let (u, v) = d.project(p);
                if self.free { u } else { v }
            }
            s => (p - s.frame().origin).dot(self.dir),
        }
    }

    /// Punkt der Wand und Richtung aus dem Körper hinaus.
    fn at(&self, x: f64) -> (DVec3, DVec3) {
        let s = &self.g.surface;
        let sign = if self.g.same_sense { 1.0 } else { -1.0 };
        match s {
            Surface::Cylinder { .. } | Surface::EllipticCylinder { .. } => {
                (s.point(x, 0.0), s.normal(x, 0.0) * sign)
            }
            Surface::Nurbs(d) => {
                let ((u0, u1), (v0, v1)) = d.surface().domain();
                let (u, v) = match self.free {
                    true => (x, 0.5 * (v0 + v1)),
                    false => (0.5 * (u0 + u1), x),
                };
                let (u, v) = d.wrap(u, v);
                (s.point(u, v), s.normal(u, v) * sign)
            }
            s => (s.frame().origin + self.dir * x, s.frame().z * sign),
        }
    }

    /// Stellen, an denen sich die Höhe der Wand ändern kann, aufsteigend.
    fn stops(&self, body: &Body<'_>) -> Vec<f64> {
        let mut out = Vec::new();
        for (_, g) in &body.faces {
            for s in g.loops.iter().flatten() {
                let mut points = vec![s.start()];
                if let Curve::Circle { frame, radius } = &s.curve {
                    let top = self.view - frame.z * self.view.dot(frame.z);
                    let top = top.normalize_or_zero() * *radius;
                    points.extend([frame.origin + top, frame.origin - top]);
                }
                // An runden Wänden bleiben Ellipsen wie bisher bei den Proben, damit alte Modelle
                // ihren Schnitt behalten.
                if let (
                    true,
                    Curve::Ellipse {
                        frame,
                        major,
                        minor,
                    },
                ) = (self.g.surface.is_elliptic(), &s.curve)
                {
                    let (x, y) = (self.view.dot(frame.x), self.view.dot(frame.y));
                    let t = (y * minor).atan2(x * major);
                    points.extend([s.curve.point(t), s.curve.point(t + PI)]);
                }
                for p in points {
                    let x = self.position(p);
                    if body.foot(self.at(x).0).distance(body.foot(p)) <= body.gap() {
                        out.push(x);
                    }
                }
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        let period = match &self.g.surface {
            Surface::Plane { .. } => None,
            s @ Surface::Nurbs(_) if self.free => s.u_period(),
            s @ Surface::Nurbs(_) => s.v_period(),
            _ => Some(TAU),
        };
        if let Some(period) = period {
            // Rundum: Der letzte Abschnitt reicht über die Naht zum ersten.
            let first = out.first().copied().unwrap_or(0.0);
            out.push(first + period);
        }
        out
    }
}

/// Kurven, an denen die Fläche von vorn nach hinten umschlägt. Wände haben keine.
fn outline_curves(s: &Surface, view: DVec3, tol: &Tolerance) -> Result<Vec<Curve>, FaceOpError> {
    let line = |a: DVec3, b: DVec3| Curve::Line {
        origin: a,
        dir: (b - a).normalize(),
    };
    let f = s.frame();
    // Bei Ovalen zeigt die Normale entlang cos(u) · x + sin(u) / Verhältnis · y - Neigung · z.
    let (x, y, z) = (view.dot(f.x), view.dot(f.y) / s.axis_ratio(), view.dot(f.z));
    let across = x.hypot(y);
    Ok(match s {
        Surface::Plane { .. } => Vec::new(),
        Surface::Cylinder { .. } | Surface::EllipticCylinder { .. } if is_wall(s, view) => {
            Vec::new()
        }
        Surface::Cylinder { .. }
        | Surface::Cone { .. }
        | Surface::EllipticCylinder { .. }
        | Surface::EllipticCone { .. } => {
            // Normale = e(u) - slope · z; sie steht quer zu `view`, wo cos(u - m) = slope · z / across.
            let slope = match s {
                Surface::Cone { slope, .. } | Surface::EllipticCone { slope, .. } => *slope,
                _ => 0.0,
            };
            let c = slope * z / across.max(f64::MIN_POSITIVE);
            if c.abs() >= 1.0 {
                return Ok(Vec::new());
            }
            let m = y.atan2(x);
            [m + c.acos(), m - c.acos()]
                .map(|u| line(s.point(u, 0.0), s.point(u, 1.0)))
                .to_vec()
        }
        Surface::Sphere { frame, radius } => vec![Curve::Circle {
            frame: Frame::from_origin_normal(frame.origin, view),
            radius: *radius,
        }],
        Surface::Torus {
            frame,
            major,
            minor,
        } if across < ALONG => [major + minor, major - minor]
            .into_iter()
            .filter(|r| *r > tol.linear)
            .map(|radius| Curve::Circle {
                frame: *frame,
                radius,
            })
            .collect(),
        Surface::Nurbs(_) if is_wall(s, view) => Vec::new(),
        Surface::Nurbs(d) => free_outline(d, view)?,
        Surface::Torus { .. } => {
            return Err(FaceOpError::Unsupported(tr!(
                "kernel-face-op-silhouette-surface"
            )));
        }
    })
}
