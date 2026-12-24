//! Richtungen, Winkel (Spec §12.6) und Kreispaare (Spec §12.7).

use crate::element::Element;
use crate::values::{edge_circle, face_circle, face_radius};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec3, TAU, Tolerance};
use std::f64::consts::{FRAC_PI_2, PI};

/// Richtung eines Elements: Linie (ungerichtet) oder Ebene über ihre Normale.
#[derive(Clone, Debug, PartialEq)]
pub enum Direction {
    Line(DVec3),
    /// `oriented`: die Normale zeigt nach außen (Fläche eines Körpers); eine Konstruktionsebene
    /// hat keine Außenseite.
    Plane {
        normal: DVec3,
        oriented: bool,
    },
}

/// Richtung eines Elements, falls es eine hat: gerade Kante oder Kurve, ebene Fläche
/// (Außennormale), Ebene, Zylinder- und Kegelfläche sowie NURBS-Zylinder (Achse als Linie).
/// Eine entartete Richtung (nicht endlich oder Länge ≤ 1e-12 · Lage, Lage = größter
/// Koordinatenbetrag des Bezugspunkts, mindestens 1) gibt `None` statt 0°/90°/NaN; ob das
/// Element eigentlich eine Richtung hätte, sagt [`has_direction`].
pub fn direction(e: &Element) -> Option<Direction> {
    let (d, at) = match e {
        Element::Edge { solid, edge } => line_of(&solid.edges[*edge].curve)?,
        Element::Curve { curve, .. } => line_of(curve)?,
        Element::Face { solid, face } => {
            let f = &solid.faces[*face];
            match &f.surface {
                Surface::Plane { frame } => (
                    Direction::Plane {
                        normal: if f.same_sense { frame.z } else { -frame.z },
                        oriented: true,
                    },
                    frame.origin,
                ),
                Surface::Cylinder { frame, .. }
                | Surface::Cone { frame, .. }
                | Surface::EllipticCylinder { frame, .. }
                | Surface::EllipticCone { frame, .. } => (Direction::Line(frame.z), frame.origin),
                Surface::Nurbs(_) => {
                    let (_, p, axis) = face_radius(solid, *face)?;
                    (Direction::Line(axis), p)
                }
                Surface::Sphere { .. } | Surface::Torus { .. } => return None,
            }
        }
        Element::Plane { frame } => (
            Direction::Plane {
                normal: frame.z,
                oriented: false,
            },
            frame.origin,
        ),
        _ => return None,
    };
    let v = match d {
        Direction::Line(v) | Direction::Plane { normal: v, .. } => v,
    };
    let scale = at.abs().max_element().max(1.0);
    (v.is_finite() && v.length() > MIN_DIRECTION * scale).then_some(d)
}

/// Kürzeste Richtung (relativ zur Lage), die noch als Richtung gilt.
const MIN_DIRECTION: f64 = 1e-12;

/// Hat das Element seiner Art nach eine Richtung (gerade Kante oder Kurve, ebene, Zylinder- oder
/// Kegelfläche, Ebene, NURBS-Zylinder), auch wenn sie entartet ist? Dann zeigt die Anzeige bei
/// `direction == None` einen Hinweis statt eines Winkels; sonst gibt es gar keinen Winkel.
pub fn has_direction(e: &Element) -> bool {
    match e {
        Element::Edge { solid, edge } => {
            matches!(solid.edges[*edge].curve, Curve::Line { .. })
        }
        Element::Curve { curve, .. } => matches!(curve, Curve::Line { .. }),
        Element::Face { solid, face } => match &solid.faces[*face].surface {
            Surface::Plane { .. }
            | Surface::Cylinder { .. }
            | Surface::Cone { .. }
            | Surface::EllipticCylinder { .. }
            | Surface::EllipticCone { .. } => true,
            Surface::Nurbs(_) => direction(e).is_some(),
            _ => false,
        },
        Element::Plane { .. } => true,
        _ => false,
    }
}

fn line_of(curve: &Curve) -> Option<(Direction, DVec3)> {
    match curve {
        Curve::Line { dir, origin } => Some((Direction::Line(*dir), *origin)),
        _ => None,
    }
}

/// Winkel zwischen zwei Richtungen im Bogenmaß (Regeln Spec §12.6):
/// Linie–Linie 0–90° (spitz), Linie–Ebene 0–90° (90° = senkrecht), Ebene–Ebene 0–180° über die
/// Außennormalen, bei einer Ebene ohne Außenseite 0–90°.
pub fn angle(a: Direction, b: Direction) -> f64 {
    use Direction::{Line, Plane};
    match (a, b) {
        (Line(d), Line(e)) => acute(between(d, e)),
        (Line(d), Plane { normal, .. }) | (Plane { normal, .. }, Line(d)) => {
            FRAC_PI_2 - acute(between(d, normal))
        }
        (
            Plane {
                normal: n,
                oriented: o1,
            },
            Plane {
                normal: m,
                oriented: o2,
            },
        ) => {
            let t = between(n, m);
            if o1 && o2 { t } else { acute(t) }
        }
    }
}

/// Winkel zwischen zwei Vektoren, 0 bis π (genau auch nahe 0 und π).
fn between(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

/// Auf 0 bis π/2 gefaltet.
fn acute(t: f64) -> f64 {
    t.min(PI - t)
}

/// Mitte eines Kreises oder einer Zylinderfläche: Punkt oder Achse (Punkt, Richtung).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Center {
    Point(DVec3),
    Axis(DVec3, DVec3),
}

/// Mitte eines Elements mit Radius für das Kreispaar (Spec §12.7): Kreiskante und kreisförmige
/// Fläche als Punkt, Zylinderfläche (auch NURBS-Zylinder) als Achse, Skizzenkreis und ein Profil
/// aus genau einem vollen Kreis als Punkt. Alles andere hat keine.
pub fn center(e: &Element) -> Option<(Center, f64)> {
    match e {
        Element::Edge { solid, edge } => {
            edge_circle(solid, *edge).map(|c| (Center::Point(c.center), c.radius))
        }
        Element::Face { solid, face } => match &solid.faces[*face].surface {
            // NURBS-Zylinder (etwa aus STEP) zählen wie Zylinder (P1-5).
            Surface::Cylinder { .. } | Surface::Nurbs(_) => {
                face_radius(solid, *face).map(|(r, p, d)| (Center::Axis(p, d), r))
            }
            _ => face_circle(solid, *face).map(|c| (Center::Point(c.center), c.radius)),
        },
        Element::Curve {
            curve: Curve::Circle { frame, radius },
            ..
        } => Some((Center::Point(frame.origin), *radius)),
        Element::Profile { loops, .. } => match loops.as_slice() {
            [only] => match only.as_slice() {
                [(Curve::Circle { frame, radius }, t0, t1)] if full_turn(*t0, *t1) => {
                    Some((Center::Point(frame.origin), *radius))
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// Voller Kreis (bis auf Rundung eine ganze Umdrehung)?
pub fn full_turn(t0: f64, t1: f64) -> bool {
    (t1 - t0).abs() >= TAU - 1e-9
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CirclePair {
    pub center_distance: f64,
    pub min: f64,
    pub max: f64,
    /// Zwei Zylinderachsen, nicht parallel (Winkel über 1e-9 rad): `min` ist dann nur
    /// genähert (Achsabstand − r₁ − r₂); den genauen Wert liefert [`crate::closest`].
    pub crossed: bool,
}

/// Ab diesem Winkel (rad) zwischen zwei Zylinderachsen gelten sie als gekreuzt.
const CROSSED_ANGLE: f64 = 1e-9;

/// Abstand der Mitten (Zylinder: der Achsen) und kleinster/größter Abstand der Kreise:
/// `min` ist der echte kürzeste Abstand (nie negativ, siehe `circle_gap`), `max = d + r1 + r2`;
/// bei gekreuzten Achsen ist `min` genähert (siehe [`CirclePair::crossed`]).
pub fn circle_pair(a: (Center, f64), b: (Center, f64)) -> CirclePair {
    let d = center_distance(a.0, b.0);
    let crossed = match (a.0, b.0) {
        (Center::Axis(_, p), Center::Axis(_, q)) => {
            let (p, q) = (p.normalize(), q.normalize());
            // Winkel der Geraden (Richtung egal), über atan2 auch bei kleinen Winkeln genau.
            let w = p.cross(q).length().atan2(p.dot(q).abs());
            w > CROSSED_ANGLE
        }
        _ => false,
    };
    CirclePair {
        center_distance: d,
        min: circle_gap(d, a.1, b.1),
        max: d + a.1 + b.1,
        crossed,
    }
}

/// Kürzester Abstand zweier Kreise, nie negativ: nebeneinander die Lücke außen, ineinander die
/// Lücke innen, schneidend oder berührend 0.
fn circle_gap(d: f64, r1: f64, r2: f64) -> f64 {
    let outside = d - r1 - r2;
    let inside = (r1 - r2).abs() - d;
    outside.max(inside).max(0.0)
}

fn center_distance(a: Center, b: Center) -> f64 {
    match (a, b) {
        (Center::Point(p), Center::Point(q)) => p.distance(q),
        (Center::Point(p), Center::Axis(o, d)) | (Center::Axis(o, d), Center::Point(p)) => {
            point_to_line(p, o, d)
        }
        (Center::Axis(p, d), Center::Axis(q, e)) => {
            let n = d.cross(e);
            if n.length() <= Tolerance::default().angular * d.length() * e.length() {
                // parallel (im Rahmen der Winkeltoleranz des Kernels, Rauschen aus Transformationen
                // liegt darunter): Abstand eines Punkts zur anderen Achse; die Formel für
                // windschiefe Achsen ist hier schlecht gestellt
                point_to_line(q, p, d)
            } else {
                (q - p).dot(n).abs() / n.length()
            }
        }
    }
}

fn point_to_line(p: DVec3, o: DVec3, d: DVec3) -> f64 {
    (p - o).cross(d).length() / d.length()
}
