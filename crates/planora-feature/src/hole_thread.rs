//! Gewinde der Bohrung (TP 11): Länge und Prüfung gegen die gebohrte Tiefe, dazu die Angaben für
//! die Schraubenlinie der Ansicht (kosmetisches Gewinde). Der Körper behält die glatte Wand.

use planora_i18n::tr;
use planora_kernel::{Curve, Face, Solid};
use planora_math::{DMat4, DVec3};
use std::f64::consts::{PI, TAU};

use crate::error::FeatureError;
use crate::hole::{HoleFeature, HoleTap};
use crate::hole_build::{Drill, Drills, drills, hole_faces};
use crate::hole_profile::HoleZone;
use crate::hole_wall::Walls;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};

/// Kosmetisches Gewinde an einer Bohrungswand. Längen in mm, alle Maße am Stand der Bohrung:
/// [`CosmeticThread::placed`] bringt die fertige Linie an ihren Platz im Körper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CosmeticThread {
    pub feature: FeatureId,
    /// Der Körper, der die Wand jetzt trägt (auch nach Verrunden oder Verschieben).
    pub body: BodyRef,
    /// Punkt der Bohrachse in der Platzierungsebene.
    pub origin: DVec3,
    /// Bohrrichtung (Länge 1).
    pub dir: DVec3,
    /// Beginn und Ende als Tiefe ab `origin` entlang `dir`, begrenzt auf die Wand in `body`.
    pub start: f64,
    pub end: f64,
    /// Radius der Bohrungswand bei `start` (Kernradius, nicht das Nennmaß): Die Linie liegt auf ihr.
    pub radius: f64,
    pub pitch: f64,
    /// Halber Kegelwinkel in Grad, der Radius nimmt entlang `dir` ab; 0 beim zylindrischen Gewinde.
    pub half_angle: f64,
    pub right_handed: bool,
    /// Was spätere Schritte mit dem Körper getan haben (Verschieben, Ausrichten, Maßstab). Die Linie
    /// geht denselben Weg wie die Wand, auch bei ungleicher Streckung.
    pub placed: DMat4,
}

/// Teil der Bohrung, der das Gewinde trägt; `None` ohne Gewinde.
fn thread_zone(tap: &HoleTap) -> Option<HoleZone> {
    match tap {
        HoleTap::None | HoleTap::Clearance { .. } => None,
        HoleTap::Tapped { .. } => Some(HoleZone::Wall),
        HoleTap::Tapered { .. } => Some(HoleZone::Taper),
    }
}

/// Kurvenpunkte je Freiformkante für [`depth_range`].
const NURBS_SAMPLES: usize = 65;

/// Kleinste und größte Tiefe der Flächen `faces` von `s` ab `origin` entlang `dir` (bei gestreckten
/// Körpern nicht unbedingt der Länge 1). Wand, Kegel und
/// ebene Böden erreichen beide am Rand: Geraden an den Enden, Kreis und Ellipse auch im Scheitel,
/// Freiformkanten an Kurvenpunkten (von innen genähert).
fn depth_range<'a>(
    s: &Solid,
    faces: impl Iterator<Item = &'a Face>,
    origin: DVec3,
    dir: DVec3,
) -> Option<(f64, f64)> {
    let mut range: Option<(f64, f64)> = None;
    let loops = faces.flat_map(|f| std::iter::once(&f.outer).chain(&f.inner));
    for he in loops.flat_map(|l| &l.half_edges) {
        let e = &s.edges[he.edge];
        let (t0, t1) = (e.t0.min(e.t1), e.t0.max(e.t1));
        let mut at = vec![t0, t1];
        let mut vertices = |x: f64, y: f64| {
            // Tiefe = c + x·cos t + y·sin t, Scheitel bei atan2(y, x) + mπ.
            let first = y.atan2(x);
            let first = first + ((t0 - first) / PI).ceil() * PI;
            at.extend(
                [first, first + PI]
                    .into_iter()
                    .filter(|t| *t <= t1.min(t0 + TAU)),
            );
        };
        match &e.curve {
            Curve::Line { .. } => {}
            Curve::Circle { frame, radius } => {
                vertices(radius * frame.x.dot(dir), radius * frame.y.dot(dir))
            }
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => vertices(major * frame.x.dot(dir), minor * frame.y.dot(dir)),
            Curve::Nurbs(_) => {
                let n = NURBS_SAMPLES - 1;
                at.extend((1..n).map(|i| t0 + (t1 - t0) * i as f64 / n as f64));
            }
        }
        for t in at {
            let depth = (e.curve.point(t) - origin).dot(dir);
            let (lo, hi) = range.unwrap_or((depth, depth));
            range = Some((lo.min(depth), hi.max(depth)));
        }
    }
    range
}

/// Tiefe, bis zu der die Bohrung `d` reicht: die Schulter, bei „Alle“ ihr letzter Austritt aus den
/// Ergebniskörpern `bodies`. `None`, wenn sie keinen geschnitten hat.
fn reach(id: FeatureId, d: &Drill, bodies: &[Solid]) -> Option<f64> {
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
        if let Some(depth) = reach(id, d, bodies) {
            span(doc, h, d, depth)?;
        }
    }
    Ok(())
}

/// Wandradius, Steigung, halber Kegelwinkel und Gangrichtung des Gewindes bei `start`.
fn thread_shape(tap: &HoleTap, d: &Drill, start: f64) -> Option<(f64, f64, f64, bool)> {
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

/// Alle kosmetischen Gewinde des Dokuments: je Bohrung und Körper, der ihre Gewindewand jetzt trägt,
/// ein Eintrag (mehrere, wenn er die Wand mehrfach hat, etwa nach dem Vereinigen mit seiner Kopie), soweit das Gewinde in seiner Wand liegt. Unterdrückte und fehlerhafte Bohrungen liefern keinen.
pub fn cosmetic_threads(doc: &Document) -> Vec<CosmeticThread> {
    let mut out = Vec::new();
    let mut visible: Option<Vec<BodyRef>> = None;
    let mut walls = Walls::new(doc);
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
            let Some(depth) = reach(f.id, d, &result.bodies) else {
                continue;
            };
            let Ok(Some((start, end))) = span(doc, h, d, depth) else {
                continue;
            };
            for r in visible.iter() {
                for (placed, faces) in walls.of(*r, f.id, d.key, zone) {
                    // Tiefe am Stand der Bohrung: (M⁻¹p − o)·z = (p − Mo)·(M⁻ᵀz).
                    let origin = placed.transform_point3(d.frame.origin);
                    let dir = placed.inverse().transpose().transform_vector3(d.frame.z);
                    let Some((lo, hi)) = doc
                        .body(*r)
                        .and_then(|s| depth_range(s, faces.into_iter(), origin, dir))
                    else {
                        continue;
                    };
                    let (start, end) = (start.max(lo), end.min(hi));
                    if end <= start + doc.kernel.tolerance.linear {
                        continue;
                    }
                    let Some((radius, pitch, half_angle, right_handed)) =
                        thread_shape(&h.tap, d, start)
                    else {
                        continue;
                    };
                    out.push(CosmeticThread {
                        feature: f.id,
                        body: *r,
                        origin: d.frame.origin,
                        dir: d.frame.z,
                        start,
                        end,
                        radius,
                        pitch,
                        half_angle,
                        right_handed,
                        placed,
                    });
                }
            }
        }
    }
    out
}
