//! Einzelne Flächen ändern: versetzen, später ersetzen und verschieben (Teilprojekt 13,
//! Entwurf §7.1).

use super::arrange::{Carrier, arrange_in};
use super::carrier::offset_surface;
use super::detail::{Detail, Details, radius_of};
use super::error::FaceOpError;
use super::hull::{Hull, Path};
use super::shell::patch_around;
use crate::boolean::{BooleanError, budget, face_probe_point};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::lumps::split_lumps;
use crate::topology::{Face, Solid};
use planora_i18n::tr;
use planora_math::{DVec3, Tolerance};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Was mit den gewählten Flächen geschieht.
#[derive(Clone, Debug)]
pub enum FaceChange {
    /// Versatz in mm, positiv aus dem Körper heraus.
    Offset(f64),
}

#[derive(Clone, Debug)]
pub struct FaceEdit {
    pub faces: Vec<Id<Face>>,
    pub change: FaceChange,
}

/// Rand (Anteil der Körpergröße), um den ein Träger über seine neue Fläche hinausragt; beim zweiten
/// Versuch mehr, falls sich Schnittkurven ungünstig mit den Rändern treffen.
const MARGINS: [f64; 2] = [0.0837, 0.2713];

/// Ändert die Flächen. Zerfällt der Körper dabei, kommen mehrere zurück.
pub fn edit_faces(
    solid: &Solid,
    edit: &FaceEdit,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    if solid
        .faces
        .iter()
        .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
    {
        return Err(FaceOpError::Unsupported(tr!(
            "kernel-face-op-edit-freeform"
        )));
    }
    if edit.faces.iter().any(|f| solid.faces.get(*f).is_none()) {
        return Err(FaceOpError::Unsupported(tr!("kernel-face-op-unknown-face")));
    }
    let FaceChange::Offset(d) = edit.change;
    if !d.is_finite() || d.abs() <= tol.linear || edit.faces.is_empty() {
        return Err(FaceOpError::Unsupported(tr!("kernel-face-op-distance")));
    }
    let details = Details::find(solid, tol);
    let moved = details.moved_with(&edit.faces);
    if moved.is_empty() {
        return Ok(vec![solid.clone()]);
    }
    let path = OffsetPath {
        solid,
        details: &details,
        moved,
        distance: d,
        known: RefCell::default(),
    };
    let stuck = |f: Id<Face>| path.surface(f, 1.0).is_none() && path.sharpened(f).is_none();
    if solid
        .faces
        .iter()
        .any(|(id, _)| details.get(id).is_some() && stuck(id))
    {
        return Err(FaceOpError::RoundTooBig);
    }
    let hull = Hull::new(solid, &path, tol)?;
    let body = fill(&hull, tol, cancel)?.ok_or(FaceOpError::Vanished)?;
    // Wandern alle Flächen und stülpt sich der Körper um, bleibt nichts übrig, auch wenn sich
    // zwei Richtungen zugleich umkehren (Fusion, U4). Ein umgestülpter Zapfen an einem stehenden
    // Körper dagegen zählt (U1).
    if solid.faces.iter().all(|(id, _)| path.moves(id)) && hull.turned(&body, tol) {
        return Err(FaceOpError::Vanished);
    }
    Ok(split_lumps(&body, tol))
}

/// Träger nach Fläche und `s` (als Bitmuster).
type Known = HashMap<(Id<Face>, u64), Option<Surface>>;

struct OffsetPath<'a> {
    solid: &'a Solid,
    details: &'a Details,
    moved: Vec<Id<Face>>,
    distance: f64,
    /// Schon berechnete Lagen von Rundungen und Fasen, nach Fläche und `s`.
    known: RefCell<Known>,
}

impl OffsetPath<'_> {
    fn chosen(&self, face: Id<Face>) -> bool {
        self.moved.contains(&face)
    }

    /// Der Träger der Fläche für sich allein, ohne Rücksicht auf Nachbarn.
    fn plain(&self, face: Id<Face>, s: f64) -> Option<Surface> {
        let f = &self.solid.faces[face];
        if self.chosen(face) {
            offset_surface(&f.surface, f.same_sense, self.distance * s)
        } else {
            Some(f.surface.clone())
        }
    }

    /// Rundung oder Fase, die ihren Nachbarn folgt. Eine gewählte Fase ist eine gewöhnliche Fläche.
    fn follower(&self, face: Id<Face>) -> Option<&Detail> {
        self.details
            .get(face)
            .filter(|d| !(self.chosen(face) && matches!(d, Detail::Chamfer { .. })))
    }
}

impl Path for OffsetPath<'_> {
    fn surface(&self, face: Id<Face>, s: f64) -> Option<Surface> {
        let Some(detail) = self.follower(face).filter(|_| self.moves(face)) else {
            return self.plain(face, s);
        };
        let key = (face, s.to_bits());
        if let Some(found) = self.known.borrow().get(&key) {
            return found.clone();
        }
        let radius = |s: f64| radius_of(&self.plain(face, s)?);
        let old = &self.solid.faces[face].surface;
        let got = detail.surface(old, s, &|f, s| self.surface(f, s), &radius);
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

    fn sharpened(&self, face: Id<Face>) -> Option<[Id<Face>; 2]> {
        match self.follower(face)? {
            Detail::Round { supports, .. } if self.plain(face, 1.0).is_none() => Some(*supports),
            _ => None,
        }
    }
}

/// Der Körper überall dort, wo die Hülle eine positive Umlaufzahl hat; `None`: nirgends.
fn fill(
    hull: &Hull,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Option<Solid>, FaceOpError> {
    let rims: Vec<Vec<DVec3>> = hull.faces.iter().map(|f| f.rim()).collect();
    let (lo, hi) = rims.iter().flatten().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let size = if lo.x <= hi.x {
        (hi - lo).length()
    } else {
        1.0
    };
    let scope = budget::Scope::start(None, cancel);
    let handle = scope.fork();
    let mut last = FaceOpError::Boolean(BooleanError::NotClosed);
    for margin in MARGINS {
        let mut carriers: Vec<Carrier> = hull
            .faces
            .iter()
            .zip(&rims)
            .map(|(f, rim)| Carrier {
                patch: patch_around(&f.surface, rim, margin * size),
                surface: f.surface.clone(),
                tag: f.tag.clone(),
                extra: f.touching.clone(),
            })
            .collect();
        let touching = add_touching_lines(&mut carriers, tol);
        match arrange_in(&carriers, &|p| hull.winding(p) > 0, tol, &handle) {
            Ok(body) => return Ok(body.map(|s| name_by_hull(s, hull, tol))),
            Err(FaceOpError::Boolean(BooleanError::Cancelled)) | Err(FaceOpError::Cancelled) => {
                return Err(FaceOpError::Cancelled);
            }
            // Keile mit Winkel null trennt die Gültigkeitsprüfung nicht (Grenze seit TP 5a).
            Err(FaceOpError::Boolean(BooleanError::ResultInvalid(_))) if touching => {
                last = FaceOpError::Unsupported(tr!("kernel-face-op-touching"));
            }
            Err(e @ FaceOpError::Boolean(_)) => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Liegen zwei Träger aufeinander, trägt das Ergebnis nur die Marke des ersten. Hier bekommt jede
/// Fläche die Marke der Fläche, aus der sie stammt.
fn name_by_hull(mut s: Solid, hull: &Hull, tol: &Tolerance) -> Solid {
    let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        let Some(q) = face_probe_point(&s, id, tol) else {
            continue;
        };
        if let Some(f) = hull.faces.iter().find(|f| f.covers(q, tol)) {
            s.faces[id].tag = f.tag.clone();
        }
    }
    s
}

/// Geraden, an denen sich zwei Träger nur berühren (Ebene an Zylinder, Zylinder an Zylinder). Der
/// Flächenschnitt meldet sie nicht, als Kante des Ergebnisses können sie trotzdem gebraucht werden.
/// Wahr, wenn es welche gibt.
fn add_touching_lines(carriers: &mut [Carrier], tol: &Tolerance) -> bool {
    let mut any = false;
    for i in 0..carriers.len() {
        for j in 0..i {
            if let Some(l) = touching_line(&carriers[i].surface, &carriers[j].surface, tol) {
                carriers[i].add_touching(l.clone(), tol);
                carriers[j].add_touching(l, tol);
                any = true;
            }
        }
    }
    any
}

fn touching_line(a: &Surface, b: &Surface, tol: &Tolerance) -> Option<Curve> {
    let line = |origin, dir| Some(Curve::Line { origin, dir });
    match (a, b) {
        (Surface::Cylinder { .. }, Surface::Plane { .. }) => touching_line(b, a, tol),
        (Surface::Plane { frame: p }, Surface::Cylinder { frame: c, radius }) => {
            let h = (c.origin - p.origin).dot(p.z);
            (p.z.dot(c.z).abs() <= tol.angular && (h.abs() - radius).abs() <= tol.linear)
                .then(|| line(c.origin - p.z * h, c.z))
                .flatten()
        }
        (
            Surface::Cylinder {
                frame: p,
                radius: r,
            },
            Surface::Cylinder {
                frame: c,
                radius: q,
            },
        ) => {
            let d = c.origin - p.origin;
            let d = d - p.z * d.dot(p.z);
            let apart = d.length();
            let touch = (apart - (r + q)).abs() <= tol.linear
                || (apart - (r - q).abs()).abs() <= tol.linear;
            if p.z.cross(c.z).length() > tol.angular || apart <= tol.linear || !touch {
                return None;
            }
            // Innen liegend berührt der kleinere auf der Seite seiner eigenen Achse.
            let side = if apart < r.max(*q) && r < q {
                -1.0
            } else {
                1.0
            };
            line(p.origin + d / apart * (side * r), p.z)
        }
        _ => None,
    }
}
