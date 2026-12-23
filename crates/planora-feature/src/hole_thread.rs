//! Gewinde der Bohrung (TP 11): Länge und Prüfung gegen die gebohrte Tiefe, dazu die Angaben für
//! die Schraubenlinie der Ansicht (kosmetisches Gewinde). Der Körper behält die glatte Wand.

use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::DVec3;

use crate::combine::body_bounds;
use crate::error::FeatureError;
use crate::hole::{HoleFeature, HoleTap};
use crate::hole_build::{Drill, Drills, drills, far_depth, hole_face};
use crate::hole_profile::HoleZone;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::thread_library::taper_height;

/// Kosmetisches Gewinde an einer Bohrungswand. Längen in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CosmeticThread {
    pub feature: FeatureId,
    /// Der Körper, der die Wand jetzt trägt (auch nach Verrunden oder Verschieben).
    pub body: BodyRef,
    /// Punkt der Bohrachse in der Platzierungsebene.
    pub origin: DVec3,
    /// Bohrrichtung (Länge 1).
    pub dir: DVec3,
    /// Beginn und Ende als Tiefe ab `origin` entlang `dir`.
    pub start: f64,
    pub end: f64,
    /// Halber Außendurchmesser des Gewindes bei `start`.
    pub radius: f64,
    pub pitch: f64,
    /// Halber Kegelwinkel in Grad, der Radius nimmt entlang `dir` ab; 0 beim zylindrischen Gewinde.
    pub half_angle: f64,
    pub right_handed: bool,
}

/// Teil der Bohrung, der das Gewinde trägt; `None` ohne Gewinde.
fn thread_zone(tap: &HoleTap) -> Option<HoleZone> {
    match tap {
        HoleTap::None | HoleTap::Clearance { .. } => None,
        HoleTap::Tapped { .. } => Some(HoleZone::Wall),
        HoleTap::Tapered { .. } => Some(HoleZone::Taper),
    }
}

/// Tiefe, bis zu der die Bohrung `d` reicht: die Schulter, bei „Alle“ die ferne Hülle der Körper in
/// `bodies`, die sie geschnitten hat. `None`, wenn sie keinen geschnitten hat.
fn reach(doc: &Document, id: FeatureId, d: &Drill, bodies: &[Solid]) -> Option<f64> {
    let mut cut = bodies
        .iter()
        .filter(|s| hole_face(s, id, d.key, None).is_some())
        .peekable();
    cut.peek()?;
    Some(d.shoulder.unwrap_or_else(|| {
        let bounds: Vec<_> = cut.filter_map(|s| body_bounds(doc, s)).collect();
        far_depth(&bounds, &d.frame)
    }))
}

/// Gewindebereich (Beginn, Ende) unter der Platzierungsebene bei der Bohrtiefe `depth`. Die Länge
/// zählt ab der Ebene, der Versatz ab dem Senkboden. `None`, wenn für das Gewinde keine Wand bleibt.
fn span(
    doc: &Document,
    h: &HoleFeature,
    d: &Drill,
    depth: f64,
) -> Result<Option<(f64, f64)>, FeatureError> {
    let eps = doc.kernel.tolerance.linear;
    let wall = d.profile.wall_start;
    let invalid = |text: String| Err(FeatureError::InvalidInput(text));
    let (start, end) = match &h.tap {
        HoleTap::None | HoleTap::Clearance { .. } => return Ok(None),
        HoleTap::Tapped { range: None, .. } => (wall, depth),
        HoleTap::Tapped { range: Some(r), .. } => {
            let start = wall + r.offset;
            if r.offset < 0.0 || start >= r.length - eps {
                return invalid(tr!("hole-error-thread-offset"));
            }
            if r.length > depth + eps {
                return invalid(tr!("hole-error-thread-length"));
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
        if let Some(depth) = reach(doc, id, d, bodies) {
            span(doc, h, d, depth)?;
        }
    }
    Ok(())
}

/// Radius, Steigung, halber Kegelwinkel und Gangrichtung des Gewindes bei `start`.
fn thread_shape(tap: &HoleTap, d: &Drill) -> Option<(f64, f64, f64, bool)> {
    match tap {
        HoleTap::None | HoleTap::Clearance { .. } => None,
        HoleTap::Tapped { thread, .. } => Some((
            thread.dims.major / 2.0,
            thread.dims.pitch,
            0.0,
            thread.right_handed,
        )),
        HoleTap::Tapered { standard, dims, .. } => {
            let zones = &d.profile.zones;
            let i = zones.iter().position(|z| *z == Some(HoleZone::Taper))?;
            // Das Profil hat den Kernradius; außen kommt die Gewindehöhe dazu.
            let core = d.profile.points[i].x;
            let radius = core + taper_height(*standard, dims.pitch);
            Some((radius, dims.pitch, dims.half_angle, true))
        }
    }
}

/// Alle kosmetischen Gewinde des Dokuments: je Bohrung und Körper, der ihre Gewindewand jetzt trägt,
/// ein Eintrag. Unterdrückte und fehlerhafte Bohrungen liefern keinen.
pub fn cosmetic_threads(doc: &Document) -> Vec<CosmeticThread> {
    let mut out = Vec::new();
    let mut visible: Option<Vec<BodyRef>> = None;
    for (idx, f) in doc.features().iter().enumerate() {
        let FeatureKind::Hole(h) = &f.kind else {
            continue;
        };
        let (Some(zone), FeatureStatus::Ok, Some(result)) =
            (thread_zone(&h.tap), &f.status, &f.result)
        else {
            continue;
        };
        let Ok(drills) = drills(doc, &doc.kernel, h, &doc.visible_at(idx)) else {
            continue;
        };
        let visible = visible.get_or_insert_with(|| doc.visible_at(doc.features().len()));
        for d in &drills.all {
            let Some(depth) = reach(doc, f.id, d, &result.bodies) else {
                continue;
            };
            let (Ok(Some((start, end))), Some((radius, pitch, half_angle, right_handed))) =
                (span(doc, h, d, depth), thread_shape(&h.tap, d))
            else {
                continue;
            };
            // Lage der Wand in einem Körper; Verschieben nimmt sie mit.
            let wall_origin =
                |s: &Solid| hole_face(s, f.id, d.key, Some(zone)).map(|w| w.surface.frame().origin);
            let Some(home) = result.bodies.iter().find_map(wall_origin) else {
                continue;
            };
            for r in visible.iter() {
                let Some(at) = doc.body(*r).and_then(wall_origin) else {
                    continue;
                };
                out.push(CosmeticThread {
                    feature: f.id,
                    body: *r,
                    origin: d.frame.origin + (at - home),
                    dir: d.frame.z,
                    start,
                    end,
                    radius,
                    pitch,
                    half_angle,
                    right_handed,
                });
            }
        }
    }
    out
}
