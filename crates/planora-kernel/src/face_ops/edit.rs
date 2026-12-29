//! Einzelne Flächen ändern: versetzen, ersetzen und verschieben (Teilprojekt 13,
//! Entwurf §7.1).

use super::arrange::{Carrier, arrange_in};
use super::detail::Details;
use super::error::FaceOpError;
use super::hull::{Hull, HullFace, Path, no_contact};
use super::motion::{Approach, EditPath, Motion, Rigid, inner_point};
use super::reblend::{Sharp, change_sharp, change_skins};
use super::rebuild::rebuild;
use super::shell::patch_around;
use crate::boolean::{BooleanError, budget, face_probe_point};
use crate::elliptic::unsupported;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::lumps::split_lumps;
use crate::topology::{Face, Solid};
use planora_i18n::tr;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Was mit den gewählten Flächen geschieht.
#[derive(Clone, Debug)]
pub enum FaceChange {
    /// Versatz in mm, positiv aus dem Körper heraus.
    Offset(f64),
    /// Verschieben und Drehen.
    Move(DMat4),
}

#[derive(Clone, Debug)]
pub struct FaceEdit {
    pub faces: Vec<Id<Face>>,
    pub change: FaceChange,
}

/// Rand (Anteil der Körpergröße), um den ein Träger über seine neue Fläche hinausragt; beim zweiten
/// Versuch mehr, falls sich Schnittkurven ungünstig mit den Rändern treffen.
const MARGINS: [f64; 2] = [0.0837, 0.2713];

/// Wodurch eine Fläche ersetzt wird.
#[derive(Clone, Copy, Debug)]
pub enum ReplaceTarget<'a> {
    /// Unbegrenzte Ebene (Rahmen mit `z` als Normale).
    Plane(Frame),
    /// Eine Fläche eines anderen (oder desselben) Körpers; die neue Fläche muss ganz auf ihr liegen.
    Face(&'a Solid, Id<Face>),
}

/// Ändert die Flächen. Zerfällt der Körper dabei, kommen mehrere zurück.
pub fn edit_faces(
    solid: &Solid,
    edit: &FaceEdit,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let with = |faces: &[Id<Face>]| FaceEdit {
        faces: faces.to_vec(),
        ..edit.clone()
    };
    let sharp = |s: &Sharp, faces: &[Id<Face>]| edit_faces(&s.solid, &with(faces), tol, cancel);
    if let Some(got) = change_skins(solid, &edit.faces, tol, &sharp) {
        return got;
    }
    if matches!(edit.change, FaceChange::Offset(_)) {
        check_known(solid, &edit.faces)?;
    } else {
        check_input(solid, &edit.faces)?;
    }
    let details = Details::find(solid, tol);
    let direct = edit_directly(solid, &details, edit, tol, cancel);
    let free = is_free(solid, edit.faces.iter().copied());
    let torn = matches!(
        direct,
        Err(FaceOpError::SmoothNeighbour | FaceOpError::Topology)
    );
    // Eine Hohlkehle zu einem Teil, das schmaler ist als die Wand, reicht nach dem Versetzen nicht mehr
    // an ihre Nachbarn.
    let missed = matches!(&direct, Err(e) if *e == no_contact());
    if !(matches!(direct, Err(FaceOpError::Boolean(_))) || missed || free && torn) {
        return direct;
    }
    let change = |sharp: &Solid, faces: &[Id<Face>]| {
        edit_directly(sharp, &Details::find(sharp, tol), &with(faces), tol, cancel)
    };
    if let Some(done) = change_sharp(solid, &details, &edit.faces, tol, cancel, &change) {
        return Ok(done);
    }
    // Die Schnittrechnung nennt nur Berührungen. Der Grund ist die Rundung neben der Fläche: Ihre
    // Kanten laufen an der neuen Lage knapp aneinander vorbei.
    let uses = crate::topology::edge_uses(solid);
    let beside_round = uses.iter().any(|u| {
        u.iter().any(|(f, ..)| edit.faces.contains(f))
            && u.iter().any(|(f, ..)| details.is_round(*f))
    });
    match direct {
        Err(FaceOpError::Boolean(e)) if beside_round && e != BooleanError::Cancelled => {
            Err(FaceOpError::RoundsMiss)
        }
        _ => direct,
    }
}

/// [`edit_faces`] am Körper mit seinen Rundungen.
fn edit_directly(
    solid: &Solid,
    details: &Details,
    edit: &FaceEdit,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let (moved, motion) = match &edit.change {
        FaceChange::Offset(d) => {
            if !d.is_finite() || d.abs() <= tol.linear {
                return Err(FaceOpError::Unsupported(tr!("kernel-face-op-distance")));
            }
            let moved = details.moved_with(&edit.faces);
            // Der Versatz einer ovalen oder freien Fläche ist nur genähert: strenger Umbau. Die
            // Nachbarn einer ovalen Fläche wandern wie bei runden.
            if is_free(solid, moved.iter().copied()) {
                // Eine unbekannte Freiformfläche, die glatt anschließt, kann eine Rundung sein, die
                // sich anpassen müsste statt mitzuwandern.
                let nurbs = |f: &Id<Face>| matches!(solid.faces[*f].surface, Surface::Nurbs(_));
                if moved.iter().any(|f| nurbs(f) && !edit.faces.contains(f)) {
                    return Err(FaceOpError::Unsupported(tr!(
                        "kernel-face-op-edit-freeform"
                    )));
                }
                let scope = budget::Scope::start(None, cancel);
                let shift = |f| if moved.contains(&f) { *d } else { 0.0 };
                let tag = |f: Id<Face>| solid.faces[f].tag.clone();
                let body = rebuild(solid, &shift, &tag, tol)?;
                drop(scope);
                return Ok(split_lumps(&body, tol));
            }
            (moved, Motion::Offset(*d))
        }
        FaceChange::Move(m) => {
            let pivot = inner_point(solid, edit.faces[0], tol)?;
            let rigid = Rigid::new(m, pivot)
                .ok_or_else(|| FaceOpError::Unsupported(tr!("kernel-face-op-not-rigid")))?;
            // Wie beim Versetzen wandern die Stützflächen einer Rundung und glatte Ketten mit (W2,
            // S1, B1). Eine Kugelecke allein bewegt nichts.
            let moved = details.moved_with(&edit.faces);
            if moved.is_empty() {
                return Err(FaceOpError::SmoothNeighbour);
            }
            (moved, Motion::Rigid(rigid))
        }
    };
    if moved.is_empty() {
        return Ok(vec![solid.clone()]);
    }
    let path = EditPath::new(solid, details, moved, motion);
    path.check_details()?;
    let hull = Hull::new(solid, &path, tol)?;
    let body = fill(&hull, tol, cancel)?.ok_or(FaceOpError::Vanished)?;
    match &edit.change {
        // Wandern alle Flächen und stülpt sich der Körper um, bleibt nichts übrig, auch wenn sich
        // zwei Richtungen zugleich umkehren (Fusion, U4). Ein umgestülpter Zapfen an einem stehenden
        // Körper dagegen zählt (U1).
        FaceChange::Offset(d) => {
            let inward = *d < 0.0 && !edit.faces.iter().any(|f| details.is_round(*f));
            if solid.faces.iter().all(|(id, _)| path.moves(id)) && hull.turned(&body, tol) {
                return Err(FaceOpError::Vanished);
            }
            // Nach innen versetzt, und nichts liegt mehr im alten Körper: Die Flächen sind an allem
            // Material vorbei (Fusion, Prisma −17).
            if inward && !overlaps(solid, &body, tol) {
                return Err(FaceOpError::Vanished);
            }
        }
        // Wer eine Bohrung ganz aus dem Körper schiebt, bekommt wie in Fusion einen Fehler (M4b).
        FaceChange::Move(_) => {
            let points: Vec<DVec3> = body
                .faces
                .iter()
                .filter_map(|(id, _)| face_probe_point(&body, id, tol))
                .collect();
            let left = |id: &Id<Face>| {
                let own = |f: &&HullFace| f.id == *id;
                hull.faces
                    .iter()
                    .find(own)
                    .is_some_and(|f| points.iter().any(|q| f.covers(*q, tol)))
            };
            if !edit.faces.iter().any(left) {
                return Err(FaceOpError::Vanished);
            }
        }
    }
    Ok(split_lumps(&body, tol))
}

/// Legt die Flächen auf einen anderen Träger. Ihre Nachbarn werden bis dorthin verlängert.
pub fn replace_faces(
    solid: &Solid,
    faces: &[Id<Face>],
    target: ReplaceTarget<'_>,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let sharp = |s: &Sharp, faces: &[Id<Face>]| replace_faces(&s.solid, faces, target, tol, cancel);
    if let Some(got) = change_skins(solid, faces, tol, &sharp) {
        return got;
    }
    check_input(solid, faces)?;
    let details = Details::find(solid, tol);
    let direct = replace_with(solid, faces, target, &details, tol, cancel);
    if !matches!(direct, Err(FaceOpError::Boolean(_))) {
        return direct;
    }
    let change = |sharp: &Solid, faces: &[Id<Face>]| {
        let details = Details::find(sharp, tol);
        replace_with(sharp, faces, target, &details, tol, cancel)
    };
    change_sharp(solid, &details, faces, tol, cancel, &change).map_or(direct, Ok)
}

/// [`replace_faces`] mit den Rundungen und Fasen, die der neuen Lage folgen sollen.
pub(super) fn replace_with(
    solid: &Solid,
    faces: &[Id<Face>],
    target: ReplaceTarget<'_>,
    details: &Details,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    check_borders(details, faces)?;
    if faces.iter().any(|f| details.is_round(*f)) {
        return Err(FaceOpError::SmoothNeighbour);
    }
    let surface = match target {
        ReplaceTarget::Plane(frame) => Surface::Plane { frame },
        ReplaceTarget::Face(s, f) => match s.faces.get(f) {
            Some(f) => f.surface.clone(),
            None => return Err(FaceOpError::Unsupported(tr!("kernel-face-op-unknown-face"))),
        },
    };
    if matches!(surface, Surface::Nurbs(_)) {
        return Err(FaceOpError::Unsupported(tr!(
            "kernel-face-op-edit-freeform"
        )));
    }
    let mut ways = HashMap::new();
    for f in faces {
        let from = inner_point(solid, *f, tol)?;
        let way = Approach::new(&solid.faces[*f].surface, &surface, from)
            .ok_or(FaceOpError::SmoothNeighbour)?;
        ways.insert(*f, way);
    }
    let path = EditPath::new(solid, details, faces.to_vec(), Motion::Replace(ways));
    path.check_details()?;
    let hull = Hull::new(solid, &path, tol).map_err(|e| {
        if e == no_contact() {
            FaceOpError::SmoothNeighbour
        } else {
            e
        }
    })?;
    if let ReplaceTarget::Face(s, f) = target {
        let whole = HullFace::of(s, f, tol);
        let fits = |new: &HullFace| {
            new.rim()
                .iter()
                .all(|q| whole.covers(*q, tol) || whole.at_border(*q, tol))
                && !whole
                    .rim()
                    .iter()
                    .any(|q| new.covers(*q, tol) && !new.at_border(*q, tol))
        };
        if !hull
            .faces
            .iter()
            .filter(|h| faces.contains(&h.id))
            .all(fits)
        {
            return Err(FaceOpError::TargetTooSmall);
        }
    }
    let body = fill(&hull, tol, cancel)?.ok_or(FaceOpError::Vanished)?;
    Ok(split_lumps(&body, tol))
}

pub(super) fn check_input(solid: &Solid, faces: &[Id<Face>]) -> Result<(), FaceOpError> {
    if solid
        .faces
        .iter()
        .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
    {
        return Err(FaceOpError::Unsupported(tr!(
            "kernel-face-op-edit-freeform"
        )));
    }
    check_known(solid, faces)
}

/// Hat der Körper eine Freiformfläche, oder ist eine der Flächen oval?
fn is_free(solid: &Solid, mut faces: impl Iterator<Item = Id<Face>>) -> bool {
    let nurbs = |f: &Face| matches!(f.surface, Surface::Nurbs(_));
    solid.faces.iter().any(|(_, f)| nurbs(f)) || faces.any(|f| solid.faces[f].surface.is_elliptic())
}

fn check_known(solid: &Solid, faces: &[Id<Face>]) -> Result<(), FaceOpError> {
    if faces.is_empty() || faces.iter().any(|f| solid.faces.get(*f).is_none()) {
        return Err(FaceOpError::Unsupported(tr!("kernel-face-op-unknown-face")));
    }
    Ok(())
}

/// Lehnt Körper mit ovalen Flächen ab, mit ihrem Namen.
pub(super) fn check_round(solid: &Solid) -> Result<(), FaceOpError> {
    match solid.faces.iter().find(|(_, f)| f.surface.is_elliptic()) {
        Some((_, f)) => Err(FaceOpError::Unsupported(unsupported(&f.surface))),
        None => Ok(()),
    }
}

/// Beim Ersetzen reißt eine glatte Kante auf, wenn nur eine ihrer Flächen mitkommt; nur Rundungen
/// neben der Fläche passen sich an.
fn check_borders(details: &Details, faces: &[Id<Face>]) -> Result<(), FaceOpError> {
    let torn = |f: &Id<Face>| {
        details
            .smooth_neighbours(*f)
            .any(|g| !faces.contains(&g) && (details.is_round(*f) || !details.is_round(g)))
    };
    if faces.iter().any(torn) {
        return Err(FaceOpError::SmoothNeighbour);
    }
    Ok(())
}

/// Liegt irgendwo knapp unter einer Fläche von `new` Material von `old`?
fn overlaps(old: &Solid, new: &Solid, tol: &Tolerance) -> bool {
    let hull = Hull::of(old, tol);
    new.faces.iter().any(|(id, f)| {
        face_probe_point(new, id, tol).is_some_and(|q| {
            let n = crate::blend::topo::outward_normal(f, q);
            hull.winding(q - n * (100.0 * tol.linear)) > 0
        })
    })
}

/// Der Körper überall dort, wo die Hülle eine positive Umlaufzahl hat; `None`: nirgends.
pub(super) fn fill(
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
    // Die Ausdehnung jeder Fläche, mit etwas Luft.
    let boxes: Vec<(DVec3, DVec3)> = hull.faces.iter().map(HullFace::extent).collect();
    let apart = |i: usize, j: usize| {
        let ((a, b), (c, d)) = (boxes[i], boxes[j]);
        let air = DVec3::splat(0.05);
        (a - air).cmpgt(d).any() || (c - air).cmpgt(b).any()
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
        match arrange_in(&carriers, &apart, &|p| hull.winding(p) > 0, tol, &handle) {
            Ok(Some(body)) if !hull.confirms(&body, tol) || hull.lacks(&body, tol) => {
                last = FaceOpError::Boolean(BooleanError::AmbiguousClassification);
            }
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

/// Geraden, an denen sich zwei Träger nur berühren (Ebene an Zylinder oder Kegel, Zylinder an Zylinder). Der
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
        (Surface::Cone { .. }, Surface::Plane { .. }) => touching_line(b, a, tol),
        // Die Ebene berührt den Kegel, wenn sie durch die Spitze geht und so steil steht wie er.
        (
            Surface::Plane { frame: p },
            Surface::Cone {
                frame: c,
                radius,
                slope,
            },
        ) => {
            let tip = c.origin - c.z * (radius / slope);
            let steep = slope.abs() / (1.0 + slope * slope).sqrt();
            let dir = (c.z - p.z * c.z.dot(p.z)).try_normalize()?;
            let touch = (c.z.dot(p.z).abs() - steep).abs() <= tol.angular
                && (tip - p.origin).dot(p.z).abs() <= tol.linear;
            touch.then(|| line(tip, dir)).flatten()
        }
        _ => None,
    }
}
