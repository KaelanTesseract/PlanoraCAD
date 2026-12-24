//! Abstandsregel der Schale (Entwurf §5.1): Welche Punkte gehören zum Hohlraum bzw. zum Mantel?

use super::carrier::feet;
use crate::blend::chain::leaving_direction;
use crate::boolean::uv::{FaceAccel, point_in_face_at_with};
use crate::boolean::{
    Containment, FaceGeom, Location, Prefilter, Seg, face_box, solid_contains_in, solid_faces,
};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Face, Solid, edge_uses};
use planora_math::{DVec3, TAU, Tolerance};

/// Seite, auf der die Wand entsteht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Wand im Material: Gesucht ist der Hohlraum.
    Inside,
    /// Wand außen auf der Haut: Gesucht ist der Mantel.
    Outside,
}

/// Form der Wand, wo sich Kanten öffnen („Wandungstyp“).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Corner {
    #[default]
    Sharp,
    Round,
}

/// Eine Kante mit den Nummern ihrer Nachbarflächen.
struct EdgeRule {
    seg: Seg,
    faces: Vec<usize>,
}

/// Eine Ecke mit den Richtungen ihrer Kanten und den Nummern ihrer Flächen.
struct VertexRule {
    point: DVec3,
    leaving: Vec<DVec3>,
    faces: Vec<usize>,
}

/// Abstandsregel für einen Körper. Behaltene Flächen haben den Versatz `t`, entfernte 0.
pub struct SkinRule {
    faces: Vec<FaceGeom>,
    pre: Prefilter,
    /// Breite des Streifens am Rand, in dem das Randpolygon ungenau ist (0: nur Geraden).
    bands: Vec<f64>,
    /// Rand je Fläche ohne ihre Nähte.
    rims: Vec<Vec<Seg>>,
    boxes: Vec<(DVec3, DVec3)>,
    kept: Vec<bool>,
    /// Hüllquader des Körpers.
    hull: (DVec3, DVec3),
    edges: Vec<EdgeRule>,
    vertices: Vec<VertexRule>,
    t: f64,
    side: Side,
    corner: Corner,
    tol: Tolerance,
}

/// Sinus des Kantenwinkels, unter dem ein Übergang als glatt gilt (0,5° wie `CHAIN_ANGLE`).
const SMOOTH_SIN: f64 = 0.008_727;

/// So weit (Vielfaches der größten Wandtiefe an der Kante) wirkt der schräge Rand. Über 1, damit
/// auch die Ecken zwischen zwei schrägen Rändern gefüllt sind.
const RIM_REACH: f64 = 1.5;

/// Spielraum (Kosinus), in dem ein Fußpunkt noch als lotrecht zur Kante gilt.
const FOOT_SLACK: f64 = 1e-6;

/// Größte Abweichung des Randpolygons (Schritte von 5°) von den Bögen des Randes, reichlich
/// bemessen: der Pfeil `r·(1 − cos 2,5°)`, bei Freiformkurven mit `r` = Diagonale des Hüllquaders.
pub(crate) fn rim_band(g: &FaceGeom, (lo, hi): &(DVec3, DVec3)) -> f64 {
    let radius = |s: &Seg| match &s.curve {
        Curve::Line { .. } => 0.0,
        Curve::Circle { radius, .. } => *radius,
        Curve::Ellipse { major, minor, .. } => major.max(*minor),
        Curve::Nurbs(_) => (*hi - *lo).length(),
    };
    1e-3 * g.loops.iter().flatten().map(radius).fold(0.0, f64::max)
}

/// Rand der Fläche ohne Nähte: Eine Naht wird zweimal durchlaufen und trennt nichts, beiderseits
/// liegt dieselbe Fläche.
pub(crate) fn true_rim(g: &FaceGeom, tol: &Tolerance) -> Vec<Seg> {
    let all: Vec<&Seg> = g.loops.iter().flatten().collect();
    let near = |p: DVec3, q: DVec3| p.distance(q) <= tol.linear;
    let back = |a: &Seg, b: &Seg| {
        near(a.start(), b.end()) && near(a.end(), b.start()) && near(a.at(0.5), b.at(0.5))
    };
    let seam = |i: usize| (0..all.len()).any(|j| j != i && back(all[i], all[j]));
    let rim = (0..all.len()).filter(|&i| !seam(i));
    rim.map(|i| all[i].clone()).collect()
}

/// Zuschlag zum Hüllquader des Körpers (Quader mit gekrümmten Rändern sind nicht ganz sicher).
fn bands_hull(faces: &[FaceGeom], boxes: &[(DVec3, DVec3)]) -> f64 {
    let bands = faces.iter().zip(boxes).map(|(g, b)| rim_band(g, b));
    bands.fold(0.0, f64::max)
}

/// Wie [`Seg::closest`], auf Kreisen aber gerechnet statt gesucht: Nahe der Kreisachse ist der
/// Abstand fast überall gleich, die Suche fände dort nur ungefähr den Lotfußpunkt.
pub(crate) fn closest(s: &Seg, p: DVec3) -> (f64, f64) {
    if let Curve::Circle { .. } = &s.curve {
        let (lo, hi) = (s.t0.min(s.t1), s.t0.max(s.t1));
        let t = lo + (s.curve.project(p) - lo).rem_euclid(TAU);
        if t <= hi {
            return ((t - s.t0) / (s.t1 - s.t0), s.curve.point(t).distance(p));
        }
        let (a, b) = (s.start().distance(p), s.end().distance(p));
        return if a <= b { (0.0, a) } else { (1.0, b) };
    }
    let (f, dist) = s.closest(p);
    if matches!(s.curve, Curve::Line { .. }) || f <= 0.0 || f >= 1.0 {
        return (f, dist);
    }
    // Die Suche kennt den Fußpunkt nur auf die Wurzel der Rechengenauigkeit; das Lot zur Kurve
    // (Sekantenverfahren) bestimmt ihn genau.
    let lean = |f: f64| (s.at(f) - p).dot(s.tangent_at(f));
    let (mut a, mut b) = (f, (f + 1e-4).min(1.0));
    let (mut la, mut lb) = (lean(a), lean(b));
    for _ in 0..8 {
        let step = lb * (b - a) / (lb - la);
        if !step.is_finite() {
            break; // Gleiche Werte: gefunden.
        }
        if step.abs() > 1e-2 {
            return (f, dist);
        }
        (a, la) = (b, lb);
        b = (b - step).clamp(0.0, 1.0);
        lb = lean(b);
        if (b - a).abs() <= f64::EPSILON {
            break;
        }
    }
    let exact = s.at(b).distance(p);
    if exact <= dist + 1e-9 * (1.0 + dist) {
        (b, exact)
    } else {
        (f, dist)
    }
}

impl SkinRule {
    pub fn new(
        solid: &Solid,
        removed: &[Id<Face>],
        t: f64,
        side: Side,
        corner: Corner,
        tol: &Tolerance,
    ) -> SkinRule {
        let faces = solid_faces(solid);
        let ids: Vec<Id<Face>> = solid.faces.iter().map(|(id, _)| id).collect();
        let place = |f: Id<Face>| ids.iter().position(|&g| g == f);
        let uses = edge_uses(solid);
        let edge_faces = |i: usize| -> Vec<usize> {
            let mut v: Vec<usize> = uses[i].iter().filter_map(|&(f, ..)| place(f)).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let edges = solid
            .edges
            .iter()
            .map(|(id, e)| EdgeRule {
                seg: Seg::new(e.curve.clone(), e.t0, e.t1),
                faces: edge_faces(id.index()),
            })
            .collect();
        let vertices = solid
            .vertices
            .iter()
            .map(|(vid, v)| {
                let mut rule = VertexRule {
                    point: v.point,
                    leaving: vec![],
                    faces: vec![],
                };
                for (eid, e) in solid.edges.iter() {
                    if e.start != vid && e.end != vid {
                        continue;
                    }
                    rule.leaving.push(leaving_direction(solid, eid, vid));
                    if e.start == e.end {
                        // Geschlossene Kante: Sie verlässt die Ecke auch rückwärts.
                        let back = -e.curve.tangent(e.t1) * (e.t1 - e.t0).signum();
                        rule.leaving.push(back.normalize_or_zero());
                    }
                    rule.faces.extend(edge_faces(eid.index()));
                }
                rule.faces.sort_unstable();
                rule.faces.dedup();
                rule
            })
            .filter(|v| !v.faces.is_empty())
            .collect();
        let boxes: Vec<_> = faces.iter().map(|g| face_box(g, tol)).collect();
        let slack = bands_hull(&faces, &boxes);
        let hull = boxes.iter().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(lo, hi), b| (lo.min(b.0 - slack), hi.max(b.1 + slack)),
        );
        SkinRule {
            pre: Prefilter::with_accel(
                &faces,
                boxes.clone(),
                faces.iter().map(|_| FaceAccel::new()).collect(),
            ),
            bands: faces
                .iter()
                .zip(&boxes)
                .map(|(g, b)| rim_band(g, b))
                .collect(),
            rims: faces.iter().map(|g| true_rim(g, tol)).collect(),
            hull,
            boxes,
            kept: ids.iter().map(|f| !removed.contains(f)).collect(),
            faces,
            edges,
            vertices,
            t,
            side,
            corner,
            tol: *tol,
        }
    }

    /// Punkt gehört zum Hohlraum (`Inside`) bzw. zum Mantel (`Outside`).
    pub fn contains(&self, p: DVec3) -> bool {
        match self.side {
            Side::Inside => {
                let (lo, hi) = self.hull;
                p.cmpge(lo).all()
                    && p.cmple(hi).all()
                    && !self.blocked(p)
                    && self.in_solid(p) == Some(true)
            }
            Side::Outside => self.blocked(p) && self.in_solid(p) == Some(false),
        }
    }

    /// Der gesuchte Körper: der Hohlraum (`Inside`) bzw. der Körper samt Mantel (`Outside`).
    pub fn body(&self, p: DVec3) -> bool {
        match self.side {
            Side::Inside => self.contains(p),
            Side::Outside => self.blocked(p) || self.is_in_solid(p),
        }
    }

    pub(crate) fn is_in_solid(&self, p: DVec3) -> bool {
        self.in_solid(p) == Some(true)
    }

    /// Liegt `p` im Körper? `None` auf der Haut.
    fn in_solid(&self, p: DVec3) -> Option<bool> {
        // Außerhalb des Hüllquaders braucht es keinen Strahl.
        let (lo, hi) = self.hull;
        if p.cmplt(lo).any() || p.cmpgt(hi).any() {
            return Some(false);
        }
        match solid_contains_in(&self.faces, Some(&self.pre), p, &self.tol) {
            Ok(Location::Inside) => Some(true),
            Ok(Location::Outside) => Some(false),
            Ok(Location::OnBoundary) | Err(_) => None,
        }
    }

    /// Schließt eine Bedingung aus §5.1 den Punkt aus (liegt er „in der Wand“)?
    fn blocked(&self, p: DVec3) -> bool {
        self.near_face(p) || self.near_edge(p) || self.near_vertex(p) || self.near_rim(p)
    }

    /// Außennormale der Fläche `i` am Flächenpunkt `q`, zur betrachteten Seite gedreht.
    fn toward(&self, i: usize, q: DVec3) -> DVec3 {
        let f = &self.faces[i];
        let (u, v) = f.surface.project(q);
        let n = f.surface.normal(u, v);
        if f.same_sense == (self.side == Side::Outside) {
            n
        } else {
            -n
        }
    }

    /// Abstand von `p` zum Träger der Fläche `i`, auf der betrachteten Seite positiv.
    fn depth(&self, i: usize, p: DVec3) -> f64 {
        let f = &self.faces[i];
        let d = f.surface.implicit(p);
        if f.same_sense == (self.side == Side::Outside) {
            d
        } else {
            -d
        }
    }

    fn near_face(&self, p: DVec3) -> bool {
        self.faces.iter().enumerate().any(|(i, f)| {
            if !self.kept[i] {
                return false;
            }
            let (lo, hi) = self.boxes[i];
            // Der Quader einer Fläche mit Freiformkante ist nicht sicher; der Streifen deckt sie.
            if (p.clamp(lo, hi) - p).length() >= self.t + self.bands[i] {
                return false;
            }
            feet(&f.surface, p).into_iter().any(|q| {
                (p - q).length() < self.t
                    && (p - q).dot(self.toward(i, q)) >= -self.tol.linear
                    && self.foot_in_face(i, q)
            })
        })
    }

    /// Liegt der Fußpunkt `q` im Inneren der Fläche `i` (nicht auf ihrem Rand)?
    ///
    /// Das Randpolygon des üblichen Tests folgt Bögen nur in Schritten von 5°. Dicht am Rand
    /// entscheidet deshalb die Seite des nächsten Randstücks.
    fn foot_in_face(&self, i: usize, q: DVec3) -> bool {
        let f = &self.faces[i];
        let band = self.bands[i];
        let mut near: Option<(f64, &Seg, f64)> = None;
        if band > 0.0 {
            for s in &self.rims[i] {
                if s.surely_beyond(q, band) {
                    continue;
                }
                let (at, dist) = closest(s, q);
                if dist <= band && near.is_none_or(|n| dist < n.0) {
                    near = Some((dist, s, at));
                }
            }
        }
        // An einem Eckpunkt ist die Seite nicht eindeutig; dort bleibt es beim Polygon.
        if let Some((dist, s, at)) = near
            && at > 0.0
            && at < 1.0
        {
            let (u, v) = f.surface.project(q);
            let n = f.surface.normal(u, v) * if f.same_sense { 1.0 } else { -1.0 };
            return dist > self.tol.linear && n.cross(s.tangent_at(at)).dot(q - s.at(at)) > 0.0;
        }
        let uv = f.surface.project(q);
        match point_in_face_at_with(f, self.pre.face_accel(i), q, uv, &self.tol) {
            Containment::Inside => true,
            Containment::Outside => false,
            // Auf einer Naht liegt der Punkt mitten in der Fläche.
            Containment::Boundary => self.rims[i]
                .iter()
                .all(|s| closest(s, q).1 > self.tol.linear),
        }
    }

    /// Scharfe Regel: näher an **allen** Trägern als deren Versatz (entfernte Fläche: 0), und vor
    /// jedem behaltenen Träger, nicht dahinter.
    fn in_mitre(&self, faces: &[usize], p: DVec3) -> bool {
        faces.iter().all(|&i| {
            let d = self.depth(i, p);
            if self.kept[i] {
                d >= -self.tol.linear && d < self.t
            } else {
                d < 0.0
            }
        })
    }

    /// Gilt an dieser Kante oder Ecke der runde Abstand?
    fn is_round(&self, faces: &[usize]) -> bool {
        self.corner == Corner::Round && faces.iter().all(|&i| self.kept[i])
    }

    fn near_edge(&self, p: DVec3) -> bool {
        self.edges.iter().any(|e| {
            let round = self.is_round(&e.faces);
            // Eine Naht (nur eine Fläche) ist keine Kante der Haut.
            if e.faces.len() < 2 || (!round && !self.in_mitre(&e.faces, p)) {
                return false;
            }
            if round && e.seg.surely_beyond(p, self.t) {
                return false;
            }
            let (f, dist) = closest(&e.seg, p);
            if (round && dist >= self.t) || dist <= self.tol.linear {
                return false;
            }
            let d = (p - e.seg.at(f)) / dist;
            d.dot(e.seg.tangent_at(f)).abs() <= FOOT_SLACK && self.beside_faces(e, f, d)
        })
    }

    /// Liegt die Richtung `d` am Kantenpunkt `f` über keiner der Nachbarflächen? Nur dann ist die
    /// Kante selbst der (örtlich) nächste Teil der Haut.
    fn beside_faces(&self, e: &EdgeRule, f: f64, d: DVec3) -> bool {
        let q = e.seg.at(f);
        let t = e.seg.tangent_at(f);
        e.faces.iter().all(|&i| {
            let n = self.toward(i, q);
            // Quer zur Kante in der Fläche; welche der beiden Richtungen in die Fläche zeigt,
            // sagt der Umlaufsinn der Randstücke.
            self.inward_directions(i, q, t, n)
                .into_iter()
                .all(|w| d.dot(w) <= FOOT_SLACK)
        })
    }

    /// Richtungen, die vom Randpunkt `q` quer zur Kante (Tangente `t`) in die Fläche `i` führen.
    fn inward_directions(&self, i: usize, q: DVec3, t: DVec3, n: DVec3) -> Vec<DVec3> {
        let f = &self.faces[i];
        let outward = if self.side == Side::Outside { n } else { -n };
        f.loops
            .iter()
            .flatten()
            .filter_map(|s| {
                let (at, dist) = s.closest(q);
                let along = s.tangent_at(at);
                (dist <= self.tol.linear && along.dot(t).abs() > 1.0 - FOOT_SLACK)
                    .then(|| outward.cross(along))
            })
            .collect()
    }

    /// Schräger Rand: Endet eine behaltene Fläche an einer entfernten in einem stumpfen Winkel,
    /// reicht ihre Wand über das Lot am Rand hinaus bis zur entfernten Fläche.
    fn near_rim(&self, p: DVec3) -> bool {
        self.edges.iter().any(|e| {
            let [i, j] = e.faces[..] else { return false };
            let (kept, gone) = match (self.kept[i], self.kept[j]) {
                (true, false) => (i, j),
                (false, true) => (j, i),
                _ => return false,
            };
            let depth = self.depth(kept, p);
            if depth <= 0.0 || depth >= self.t || self.depth(gone, p) <= 0.0 {
                return false;
            }
            let (f, dist) = closest(&e.seg, p);
            let (q, t) = (e.seg.at(f), e.seg.tangent_at(f));
            let (n, m) = (self.toward(kept, q), self.toward(gone, q));
            // Sinus des Kantenwinkels; glatte Übergänge haben einen lotrechten Rand.
            let sin = n.cross(m).length();
            if sin < SMOOTH_SIN || dist > RIM_REACH * self.t / sin {
                return false;
            }
            self.inward_directions(kept, q, t, n)
                .into_iter()
                .all(|w| w.dot(m) > 0.0 && (p - q).dot(w) <= FOOT_SLACK * dist)
        })
    }

    fn near_vertex(&self, p: DVec3) -> bool {
        self.vertices.iter().any(|v| {
            let d = p - v.point;
            let dist = d.length();
            if dist <= self.tol.linear {
                return false;
            }
            let near = if self.is_round(&v.faces) {
                dist < self.t
            } else {
                self.in_mitre(&v.faces, p)
            };
            near && v.leaving.iter().all(|l| d.dot(*l) <= FOOT_SLACK * dist)
                && self.beyond_tip(v, d, dist)
        })
    }

    /// Ist `v` die Spitze eines ganzen Kegels, muss `d` auch über dessen nächster Mantellinie
    /// hinausweisen: Die Naht allein steht nur für ihre Seite, und die scharfe Regel misst zum
    /// unbegrenzten Kegel.
    fn beyond_tip(&self, v: &VertexRule, d: DVec3, dist: f64) -> bool {
        let [i] = v.faces[..] else { return true };
        let Surface::Cone {
            frame,
            radius,
            slope,
        } = &self.faces[i].surface
        else {
            return true;
        };
        let tip = frame.origin - frame.z * (radius / slope);
        if v.point.distance(tip) > self.tol.linear {
            return true;
        }
        let along = d.dot(frame.z);
        let across = (d - frame.z * along).length();
        // Mantellinie von der Spitze aus: quer |slope|, längs in Richtung des wachsenden Radius.
        let up = along * slope.signum() + across * slope.abs();
        up <= FOOT_SLACK * dist * slope.hypot(1.0)
    }
}
