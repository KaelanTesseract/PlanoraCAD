//! Gewinde der Bohrung (TP 11): Länge und Prüfung gegen die gebohrte Tiefe, dazu Radius und
//! Steigung für die Linie der Ansicht ([`crate::cosmetic_thread`]).

use planora_i18n::tr;
use planora_kernel::Solid;

use crate::cosmetic_thread::depth_range;
use crate::error::{FeatureError, HoleFault};
use crate::hole::{HoleFeature, HoleTap};
use crate::hole_build::{Drill, Drills, hole_faces};
use crate::hole_profile::HoleZone;
use crate::model::{Document, FeatureId};

/// Teil der Bohrung, der das Gewinde trägt; `None` ohne Gewinde.
pub(crate) fn thread_zone(tap: &HoleTap) -> Option<HoleZone> {
    match tap {
        HoleTap::None | HoleTap::Clearance { .. } => None,
        HoleTap::Tapped { .. } => Some(HoleZone::Wall),
        HoleTap::Tapered { .. } => Some(HoleZone::Taper),
    }
}

/// Tiefe, bis zu der die Bohrung `d` reicht: die Schulter, bei „Alle“ ihr letzter Austritt aus den
/// Ergebniskörpern `bodies`. `None`, wenn sie keinen geschnitten hat.
pub(crate) fn reach(id: FeatureId, d: &Drill, bodies: &[Solid]) -> Option<f64> {
    let exit = bodies
        .iter()
        .filter_map(|s| {
            let faces = hole_faces(s, id, d.key, None);
            depth_range(s, faces, d.frame.origin, d.frame.z)
        })
        .map(|(_, hi)| hi)
        .max_by(f64::total_cmp)?;
    Some(d.shoulder.unwrap_or(exit))
}

/// Gewindebereich (Beginn, Ende) unter der Platzierungsebene bei der Bohrtiefe `depth`. Die Länge
/// zählt ab der Ebene, der Versatz ab dem Senkboden. `None`, wenn für das Gewinde keine Wand bleibt.
pub(crate) fn span(
    doc: &Document,
    h: &HoleFeature,
    d: &Drill,
    depth: f64,
) -> Result<Option<(f64, f64)>, FeatureError> {
    let eps = doc.kernel.tolerance.linear;
    let wall = d.profile.wall_start;
    let fault = |kind, text: String| Err(FeatureError::Hole(kind, text));
    let (start, end) = match &h.tap {
        HoleTap::None | HoleTap::Clearance { .. } => return Ok(None),
        HoleTap::Tapped { range: None, .. } => (wall, depth),
        HoleTap::Tapped { range: Some(r), .. } => {
            let start = wall + r.offset;
            if r.offset < 0.0 || start >= r.length - eps {
                return fault(HoleFault::ThreadOffset, tr!("hole-error-thread-offset"));
            }
            if r.length > depth + eps {
                return fault(HoleFault::ThreadLength, tr!("hole-error-thread-length"));
            }
            (start, r.length)
        }
        // Das Profil endet mit dem Gewindekegel am Ende der nutzbaren Länge oder an der Schulter.
        HoleTap::Tapered { .. } => {
            let zones = &d.profile.zones;
            let Some(i) = zones.iter().position(|z| *z == Some(HoleZone::Taper)) else {
                return Ok(None);
            };
            (wall, d.profile.points[i + 1].y.min(depth))
        }
    };
    Ok((end > start + eps).then_some((start, end)))
}

/// Prüft die Gewindelänge jeder Bohrung, die einen der Ergebniskörper `bodies` geschnitten hat.
pub(crate) fn check(
    doc: &Document,
    id: FeatureId,
    h: &HoleFeature,
    drills: &Drills,
    bodies: &[Solid],
) -> Result<(), FeatureError> {
    // Nur eine eingegebene Länge kann falsch sein.
    if !matches!(h.tap, HoleTap::Tapped { range: Some(_), .. }) {
        return Ok(());
    }
    for d in &drills.all {
        if let Some(depth) = reach(id, d, bodies) {
            span(doc, h, d, depth)?;
        }
    }
    Ok(())
}

/// Wandradius, Steigung, halber Kegelwinkel und Gangrichtung des Gewindes bei `start`.
pub(crate) fn thread_shape(tap: &HoleTap, d: &Drill, start: f64) -> Option<(f64, f64, f64, bool)> {
    match tap {
        HoleTap::None | HoleTap::Clearance { .. } => None,
        HoleTap::Tapped { thread, .. } => Some((
            thread.dims.minor / 2.0,
            thread.dims.pitch,
            0.0,
            thread.right_handed,
        )),
        HoleTap::Tapered { dims, .. } => {
            let zones = &d.profile.zones;
            let i = zones.iter().position(|z| *z == Some(HoleZone::Taper))?;
            let top = d.profile.points[i];
            let radius = top.x - (start - top.y) * dims.half_angle.to_radians().tan();
            Some((radius, dims.pitch, dims.half_angle, true))
        }
    }
}
