//! Wie die Träger einer Flächenänderung von der alten in die neue Lage kommen (Teilprojekt 13,
//! Entwurf §7.1): jede gewählte Fläche für sich, Rundungen und Fasen folgen ihren Stützflächen.

use super::carrier::{feet, offset_surface};
use super::detail::{Detail, Details, radius_of};
use super::error::FaceOpError;
use super::hull::Path;
use super::taper::Tilt;
use crate::boolean::face_probe_point;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Face, Solid};
use planora_i18n::tr;
use planora_math::{DMat4, DQuat, DVec3, Frame, Tolerance};
use std::cell::RefCell;
use std::collections::HashMap;

/// So genau müssen Achsen und Ebenen zueinander passen, damit eine Rundung ihre Form behält.
const SAME_DIRECTION: f64 = 1e-9;
/// So genau (mm) muss ein Träger nach der Bewegung wieder auf sich selbst liegen.
const SAME_PLACE: f64 = 1e-7;

pub(super) enum Motion {
    /// Versatz in mm, positiv aus dem Körper heraus.
    Offset(f64),
    Rigid(Rigid),
    Replace(HashMap<Id<Face>, Approach>),
    /// Verjüngung: jede Fläche um ihre Drehlinie.
    Tilt(HashMap<Id<Face>, Tilt>),
    /// Diese Rundungen und Fasen schrumpfen auf null, alles andere bleibt liegen.
    Sharpen(Vec<Id<Face>>),
}

/// Starre Bewegung als gleichmäßige Drehung um `pivot` und Verschiebung.
pub(super) struct Rigid {
    whole: DMat4,
    axis: DVec3,
    angle: f64,
    pivot: DVec3,
    shift: DVec3,
}

impl Rigid {
    pub(super) fn new(m: &DMat4, pivot: DVec3) -> Option<Rigid> {
        let [x, y, z] = [DVec3::X, DVec3::Y, DVec3::Z].map(|v| m.transform_vector3(v));
        let unit = |v: DVec3| (v.length() - 1.0).abs() <= 1e-9;
        let stiff = m.is_finite()
            && unit(x)
            && unit(y)
            && unit(z)
            && x.cross(y).distance(z) <= 1e-9
            && m.row(3).to_array() == [0.0, 0.0, 0.0, 1.0];
        if !stiff {
            return None;
        }
        let (axis, angle) = DQuat::from_mat4(m).normalize().to_axis_angle();
        Some(Rigid {
            whole: *m,
            axis,
            angle,
            pivot,
            shift: m.transform_point3(pivot) - pivot,
        })
    }

    fn at(&self, s: f64) -> DMat4 {
        if s >= 1.0 {
            return self.whole;
        }
        DMat4::from_translation(self.pivot + self.shift * s)
            * DMat4::from_axis_angle(self.axis, self.angle * s)
            * DMat4::from_translation(-self.pivot)
    }
}

/// Der Weg von einem alten Träger zu einem anderen.
pub(super) struct Approach {
    old: Surface,
    new: Surface,
    /// Punkt der alten Fläche und der nächste auf dem Ziel.
    from: DVec3,
    to: DVec3,
    /// Die natürliche Normale des Ziels zeigt andersherum als die der alten Fläche.
    flipped: bool,
}

impl Approach {
    /// `None`: Zwischen diesen beiden Flächenarten gibt es keinen stetigen Weg.
    pub(super) fn new(old: &Surface, new: &Surface, from: DVec3) -> Option<Approach> {
        let to = feet(new, from)
            .into_iter()
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))?;
        let normal = |s: &Surface, p: DVec3| {
            let (u, v) = s.project(p);
            s.normal(u, v)
        };
        let against = normal(old, from).dot(normal(new, to)) < 0.0;
        let (new, flipped) = match (old, new) {
            (Surface::Plane { .. }, Surface::Nurbs(_)) => return None,
            (Surface::Plane { .. }, Surface::Plane { frame }) if against => (
                Surface::Plane {
                    frame: Frame {
                        y: -frame.y,
                        z: -frame.z,
                        ..*frame
                    },
                },
                false,
            ),
            (Surface::Plane { .. }, Surface::Plane { .. }) => (new.clone(), false),
            (Surface::Plane { .. }, _) => (new.clone(), against),
            (Surface::Cylinder { frame: f, .. }, Surface::Cylinder { frame: g, .. }) => {
                if f.z.dot(g.z).abs() < 0.1 {
                    return None;
                }
                (new.clone(), false)
            }
            _ => return None,
        };
        Some(Approach {
            old: old.clone(),
            new,
            from,
            to,
            flipped,
        })
    }

    fn at(&self, s: f64) -> Option<Surface> {
        if s >= 1.0 {
            return Some(self.new.clone());
        }
        match (&self.old, &self.new) {
            (Surface::Plane { frame: f }, Surface::Plane { frame: g }) => self.plane(f.z, g.z, s),
            // Erst zur Tangentialebene, dann krümmt sie sich um den Berührpunkt bis zum Ziel.
            (Surface::Plane { frame }, new) => {
                let (u, v) = new.project(self.to);
                let n = new.normal(u, v) * if self.flipped { -1.0 } else { 1.0 };
                if s <= 0.5 {
                    self.plane(frame.z, n, 2.0 * s)
                } else {
                    scaled(new, self.to, 1.0 / (2.0 * s - 1.0))
                }
            }
            (
                Surface::Cylinder {
                    frame: f,
                    radius: r,
                },
                Surface::Cylinder {
                    frame: g,
                    radius: q,
                },
            ) => {
                let z = g.z * f.z.dot(g.z).signum();
                let o = g.origin + g.z * (f.origin - g.origin).dot(g.z);
                Some(Surface::Cylinder {
                    frame: Frame::from_origin_normal(
                        f.origin.lerp(o, s),
                        f.z.lerp(z, s).try_normalize()?,
                    ),
                    radius: r + (q - r) * s,
                })
            }
            _ => None,
        }
    }

    fn plane(&self, n0: DVec3, n1: DVec3, s: f64) -> Option<Surface> {
        Some(Surface::Plane {
            frame: Frame::from_origin_normal(
                self.from.lerp(self.to, s),
                n0.lerp(n1, s).try_normalize()?,
            ),
        })
    }
}

/// Die Fläche, von `center` aus um `k` gestreckt.
fn scaled(s: &Surface, center: DVec3, k: f64) -> Option<Surface> {
    let place = |f: &Frame| Frame {
        origin: center + (f.origin - center) * k,
        ..*f
    };
    Some(match s {
        Surface::Plane { frame } => Surface::Plane {
            frame: place(frame),
        },
        Surface::Cylinder { frame, radius } => Surface::Cylinder {
            frame: place(frame),
            radius: radius * k,
        },
        Surface::Cone {
            frame,
            radius,
            slope,
        } => Surface::Cone {
            frame: place(frame),
            radius: radius * k,
            slope: *slope,
        },
        Surface::Sphere { frame, radius } => Surface::Sphere {
            frame: place(frame),
            radius: radius * k,
        },
        Surface::Torus {
            frame,
            major,
            minor,
        } => Surface::Torus {
            frame: place(frame),
            major: major * k,
            minor: minor * k,
        },
        Surface::EllipticCylinder {
            frame,
            major,
            minor,
        } => Surface::EllipticCylinder {
            frame: place(frame),
            major: major * k,
            minor: minor * k,
        },
        Surface::EllipticCone {
            frame,
            radius,
            slope,
            ratio,
        } => Surface::EllipticCone {
            frame: place(frame),
            radius: radius * k,
            slope: *slope,
            ratio: *ratio,
        },
        Surface::Nurbs(_) => return None,
    })
}

fn carried(s: &Surface, m: &DMat4) -> Option<Surface> {
    let mut s = s.clone();
    match &mut s {
        Surface::Plane { frame }
        | Surface::Cylinder { frame, .. }
        | Surface::Cone { frame, .. }
        | Surface::Sphere { frame, .. }
        | Surface::Torus { frame, .. }
        | Surface::EllipticCylinder { frame, .. }
        | Surface::EllipticCone { frame, .. } => *frame = frame.transformed(m),
        Surface::Nurbs(_) => return None,
    }
    Some(s)
}

/// Liegt derselbe Träger, nur anders ausgerichtet, an derselben Stelle?
pub(super) fn same_place(a: &Surface, b: &Surface) -> bool {
    let (f, g) = (a.frame(), b.frame());
    let d = g.origin - f.origin;
    let parallel = f.z.cross(g.z).length() <= SAME_DIRECTION;
    match a {
        Surface::Plane { .. } => {
            f.z.distance(g.z) <= SAME_DIRECTION && d.dot(f.z).abs() <= SAME_PLACE
        }
        Surface::Cylinder { .. } => parallel && d.cross(f.z).length() <= SAME_PLACE,
        Surface::Cone { .. } => f.z.distance(g.z) <= SAME_DIRECTION && d.length() <= SAME_PLACE,
        Surface::Torus { .. } => parallel && d.length() <= SAME_PLACE,
        Surface::Sphere { .. } => d.length() <= SAME_PLACE,
        // Die lange Halbachse liegt fest: Um seine Achse gedreht ist ein Oval ein anderes.
        Surface::EllipticCylinder { .. } => {
            let turned = f.x.cross(g.x).length() > SAME_DIRECTION;
            parallel && !turned && d.cross(f.z).length() <= SAME_PLACE
        }
        Surface::EllipticCone { .. } => {
            let turned = f.x.cross(g.x).length() > SAME_DIRECTION;
            f.z.distance(g.z) <= SAME_DIRECTION && !turned && d.length() <= SAME_PLACE
        }
        Surface::Nurbs(_) => false,
    }
}

/// Eine Rundung, deren Radius bis `s` = 1 auf null sinkt; `None`: Sie ist weg.
fn shrunk(surface: &Surface, s: f64) -> Option<Surface> {
    let mut now = surface.clone();
    if let Surface::Cylinder { radius, .. }
    | Surface::Sphere { radius, .. }
    | Surface::Torus { minor: radius, .. } = &mut now
    {
        *radius *= 1.0 - s;
    }
    (s < 1.0).then_some(now)
}

/// Träger nach Fläche und `s` (als Bitmuster).
type Known = HashMap<(Id<Face>, u64), Option<Surface>>;

pub(super) struct EditPath<'a> {
    solid: &'a Solid,
    details: &'a Details,
    pub(super) moved: Vec<Id<Face>>,
    motion: Motion,
    /// Schon berechnete Lagen von Rundungen und Fasen.
    known: RefCell<Known>,
    /// Fasen, deren Stützflächen sich gegeneinander neigen: Sie bleiben liegen und werden nur
    /// verlängert (Fusion, Z3).
    loose: Vec<Id<Face>>,
    /// Verjüngung: je Fläche die Fläche, aus der sie geteilt wurde.
    pub(super) siblings: Vec<Id<Face>>,
}

impl<'a> EditPath<'a> {
    pub(super) fn new(
        solid: &'a Solid,
        details: &'a Details,
        moved: Vec<Id<Face>>,
        motion: Motion,
    ) -> EditPath<'a> {
        let mut path = EditPath {
            solid,
            details,
            moved,
            motion,
            known: RefCell::default(),
            loose: Vec::new(),
            siblings: Vec::new(),
        };
        let tilt = |s: f64, [a, b]: [Id<Face>; 2]| {
            let z = |f: Id<Face>| Some(path.plain(f, s)?.frame().z);
            Some(z(a)?.dot(z(b)?).abs())
        };
        let tilts = |id: &Id<Face>| match details.get(*id) {
            Some(Detail::Chamfer { supports, .. }) => tilt(0.0, *supports)
                .zip(tilt(1.0, *supports))
                .is_some_and(|(x, y)| (x - y).abs() > SAME_DIRECTION),
            _ => false,
        };
        let loose = solid.faces.iter().map(|(id, _)| id).filter(tilts).collect();
        path.loose = loose;
        path
    }

    /// Haben alle Rundungen und Fasen an der neuen Lage Platz und noch dieselbe Form?
    pub(super) fn check_details(&self) -> Result<(), FaceOpError> {
        for (id, _) in self.solid.faces.iter() {
            let Some(detail) = self.follower(id).filter(|_| self.moves(id)) else {
                continue;
            };
            if self.sharpened(id, 1.0).is_some() {
                continue;
            }
            if !self.keeps_shape(id, detail) {
                return Err(FaceOpError::Unsupported(tr!(
                    "kernel-face-op-tilted-detail"
                )));
            }
            if self.surface(id, 1.0).is_none() {
                return Err(FaceOpError::RoundTooBig);
            }
        }
        Ok(())
    }

    fn keeps_shape(&self, id: Id<Face>, detail: &Detail) -> bool {
        let old = &self.solid.faces[id].surface;
        let across_axis = |n: DVec3, z: DVec3| n.cross(z).length() <= SAME_DIRECTION;
        detail.supports().iter().all(|f| {
            // Eine verschwundene Stützfläche meldet die Hülle.
            let Some(on) = self.surface(*f, 1.0) else {
                return true;
            };
            match (old, &on) {
                (Surface::Plane { .. }, Surface::Plane { .. }) => true,
                (Surface::Plane { .. }, _) => false,
                (Surface::Torus { frame, .. } | Surface::Cone { frame, .. }, _) => {
                    !matches!(on, Surface::Sphere { .. } | Surface::Torus { .. })
                        && across_axis(on.frame().z, frame.z)
                }
                (Surface::Cylinder { .. }, Surface::Plane { frame }) => self
                    .surface(id, 1.0)
                    .is_none_or(|now| frame.z.dot(now.frame().z).abs() <= SAME_DIRECTION),
                (Surface::Cylinder { frame, .. }, Surface::Cylinder { frame: g, .. }) => {
                    across_axis(g.z, frame.z)
                }
                (Surface::Cylinder { .. }, _) => !self.moves(*f),
                _ => true,
            }
        })
    }

    /// Macht die Fläche die ganze Bewegung mit, oder bleibt sie dabei auf sich selbst liegen?
    fn goes_along(&self, face: Id<Face>, r: &Rigid) -> bool {
        if self.chosen(face) {
            return true;
        }
        if let Some(d) = self.follower(face).filter(|_| self.moves(face)) {
            return d.supports().iter().all(|f| self.goes_along(*f, r));
        }
        let s = &self.solid.faces[face].surface;
        [0.37, 0.71, 1.0]
            .iter()
            .all(|t| carried(s, &r.at(*t)).is_some_and(|c| same_place(s, &c)))
    }

    fn chosen(&self, face: Id<Face>) -> bool {
        self.moved.contains(&face)
    }

    /// Der Träger der Fläche für sich allein, ohne Rücksicht auf Nachbarn.
    fn plain(&self, face: Id<Face>, s: f64) -> Option<Surface> {
        let f = &self.solid.faces[face];
        if let Motion::Tilt(tilts) = &self.motion {
            // Auch bei 0: Der Bezugspunkt liegt dann schon auf der Höhe der Drehlinie.
            return match tilts.get(&face) {
                Some(t) => t.at(s),
                None => Some(f.surface.clone()),
            };
        }
        if !self.chosen(face) || s <= 0.0 {
            return Some(f.surface.clone());
        }
        match &self.motion {
            Motion::Offset(d) => offset_surface(&f.surface, f.same_sense, d * s),
            Motion::Rigid(r) => carried(&f.surface, &r.at(s)),
            Motion::Replace(to) => to.get(&face)?.at(s),
            Motion::Sharpen(gone) if gone.contains(&face) => shrunk(&f.surface, s),
            Motion::Tilt(_) | Motion::Sharpen(_) => Some(f.surface.clone()),
        }
    }

    /// Rundung oder Fase, die ihren Nachbarn folgt. Beim Versetzen ändert eine gewählte Rundung
    /// nur ihren Radius; sonst ist eine gewählte Fläche eine gewöhnliche.
    fn follower(&self, face: Id<Face>) -> Option<&Detail> {
        if let Motion::Sharpen(gone) = &self.motion {
            return self.details.get(face).filter(|_| gone.contains(&face));
        }
        let offset = matches!(self.motion, Motion::Offset(_));
        self.details.get(face).filter(|d| {
            let strip = matches!(d, Detail::Chamfer { .. });
            !self.loose.contains(&face) && (!self.chosen(face) || offset && !strip)
        })
    }
}

impl Path for EditPath<'_> {
    fn surface(&self, face: Id<Face>, s: f64) -> Option<Surface> {
        let Some(detail) = self.follower(face).filter(|_| self.moves(face)) else {
            return self.plain(face, s);
        };
        if s >= 1.0 && matches!(self.motion, Motion::Sharpen(_)) {
            return None;
        }
        let key = (face, s.to_bits());
        if let Some(found) = self.known.borrow().get(&key) {
            return found.clone();
        }
        let radius = |s: f64| radius_of(&self.plain(face, s)?);
        let old = &self.solid.faces[face].surface;
        let got = detail.surface(old, s, self, &radius);
        self.known.borrow_mut().insert(key, got.clone());
        got
    }

    fn moves(&self, face: Id<Face>) -> bool {
        self.chosen(face)
            || self
                .follower(face)
                .is_some_and(|d| d.supports().iter().any(|f| self.moves(*f)))
    }

    fn is_round(&self, face: Id<Face>) -> bool {
        self.details.is_round(face)
    }

    fn sharpened(&self, face: Id<Face>, s: f64) -> Option<[Id<Face>; 2]> {
        match self.follower(face)? {
            Detail::Round { supports, .. } if self.plain(face, s).is_none() => Some(*supports),
            Detail::Chamfer { supports, .. }
                if s >= 1.0 && matches!(self.motion, Motion::Sharpen(_)) =>
            {
                Some(*supports)
            }
            _ => None,
        }
    }

    fn turn(&self, face: Id<Face>, s: f64) -> f64 {
        match &self.motion {
            Motion::Replace(to) if s > 0.5 && to.get(&face).is_some_and(|a| a.flipped) => -1.0,
            _ => 1.0,
        }
    }

    fn carry(&self, face: Id<Face>, p: DVec3, along: DVec3, s: f64) -> Option<(DVec3, DVec3)> {
        let old = &self.solid.faces[face].surface;
        if matches!(old, Surface::Plane { .. }) {
            return None;
        }
        match &self.motion {
            Motion::Rigid(r) if self.chosen(face) => {
                let m = r.at(s);
                Some((m.transform_point3(p), m.transform_vector3(along)))
            }
            _ if self.follower(face).is_some() => {
                let now = self.surface(face, s)?;
                let (a, b) = (old.frame(), now.frame());
                let Surface::Cylinder { .. } = &now else {
                    return Some((p + b.origin - a.origin, along));
                };
                // Wo der Bezugspunkt auf der Achse eines Zylinders sitzt, ist Zufall. Kippt die
                // Achse, wandert sie in jeder Höhe anders weit: Es zählt der Fußpunkt von `p`.
                let axis = if a.z.dot(b.z) < 0.0 { -b.z } else { b.z };
                let turn = DQuat::from_rotation_arc(a.z, axis);
                let foot = a.origin + a.z * (p - a.origin).dot(a.z);
                let moved = b.origin + axis * (foot - b.origin).dot(axis);
                Some((moved + turn * (p - foot), turn * along))
            }
            _ => None,
        }
    }

    fn keeps_lines(&self) -> bool {
        matches!(self.motion, Motion::Offset(_))
    }

    fn hinge(&self, a: Id<Face>, b: Id<Face>) -> Option<Surface> {
        let Motion::Tilt(tilts) = &self.motion else {
            return None;
        };
        tilts
            .get(&a)
            .or_else(|| tilts.get(&b))?
            .parting(self.siblings.get(a.index())?, self.siblings.get(b.index())?)
    }

    fn rigid(&self, faces: &[Id<Face>], s: f64) -> Option<DMat4> {
        let Motion::Rigid(r) = &self.motion else {
            return None;
        };
        faces
            .iter()
            .all(|f| self.goes_along(*f, r))
            .then(|| r.at(s))
    }
}

/// Ein Punkt im Inneren der Fläche.
pub(super) fn inner_point(
    solid: &Solid,
    face: Id<Face>,
    tol: &Tolerance,
) -> Result<DVec3, FaceOpError> {
    face_probe_point(solid, face, tol).ok_or(FaceOpError::Boolean(
        crate::BooleanError::AmbiguousClassification,
    ))
}
