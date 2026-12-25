//! Kosmetische Gewinde (TP 11): die Angaben für die Schraubenlinie der Ansicht. Der Körper behält
//! die glatte Wand.

use planora_kernel::{Curve, Face, Solid, Surface};
use planora_math::DVec3;
use std::f64::consts::{PI, TAU};

use crate::hole_build::{drills, hole_face, hole_faces};
use crate::hole_thread::{reach, span, thread_shape, thread_zone};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};

/// Kosmetisches Gewinde an einer zylindrischen oder kegeligen Wand. Längen in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CosmeticThread {
    pub feature: FeatureId,
    /// Der Körper, der die Wand jetzt trägt (auch nach Verrunden oder Verschieben).
    pub body: BodyRef,
    /// Wand eines Lochs: Die Linie liegt zur Achse hin vor ihr, sonst außen um sie.
    pub internal: bool,
    /// Punkt der Bohrachse in der Platzierungsebene.
    pub origin: DVec3,
    /// Bohrrichtung (Länge 1).
    pub dir: DVec3,
    /// Beginn und Ende als Tiefe ab `origin` entlang `dir`, begrenzt auf die Wand in `body`.
    pub start: f64,
    pub end: f64,
    /// Radius der Wand bei `start` (bei der Bohrung der Kernradius, nicht das Nennmaß): Die Linie
    /// liegt auf ihr.
    pub radius: f64,
    pub pitch: f64,
    /// Halber Kegelwinkel in Grad, der Radius nimmt entlang `dir` ab; 0 beim zylindrischen Gewinde.
    pub half_angle: f64,
    pub right_handed: bool,
}

/// Kurvenpunkte je Freiformkante für [`depth_range`].
const NURBS_SAMPLES: usize = 65;

/// Kleinste und größte Tiefe der Flächen `faces` von `s` ab `origin` entlang `dir`. Wand, Kegel und
/// ebene Böden erreichen beide am Rand: Geraden an den Enden, Kreis und Ellipse auch im Scheitel,
/// Freiformkanten an Kurvenpunkten (von innen genähert).
pub(crate) fn depth_range<'a>(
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

/// Radius des Zylinders oder Kegels `s` in der Höhe des Achspunkts `at`.
fn radius_at(s: &Surface, at: DVec3) -> Option<f64> {
    match s {
        Surface::Cylinder { radius, .. } => Some(*radius),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => Some(radius + slope * (at - frame.origin).dot(frame.z)),
        _ => None,
    }
}

/// Alle kosmetischen Gewinde des Dokuments: je Bohrung und Körper, der ihre Gewindewand jetzt trägt,
/// ein Eintrag, soweit das Gewinde in seiner Wand liegt. Wandstücke mit geändertem Radius zählen nicht.
/// Unterdrückte und fehlerhafte Bohrungen liefern keinen.
pub fn cosmetic_threads(doc: &Document) -> Vec<CosmeticThread> {
    let eps = doc.kernel.tolerance.linear;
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
            let Some(depth) = reach(f.id, d, &result.bodies) else {
                continue;
            };
            let Ok(Some((start, end))) = span(doc, h, d, depth) else {
                continue;
            };
            // Lage der Wand in einem Körper; Verschieben nimmt sie mit.
            let wall_origin =
                |s: &Solid| hole_face(s, f.id, d.key, Some(zone)).map(|w| w.surface.frame().origin);
            let Some(home) = result.bodies.iter().find_map(wall_origin) else {
                continue;
            };
            for r in visible.iter() {
                let Some(s) = doc.body(*r) else { continue };
                let Some(at) = wall_origin(s) else { continue };
                let origin = d.frame.origin + (at - home);
                let Some((expected, ..)) = thread_shape(&h.tap, d, start) else {
                    continue;
                };
                let on_axis = origin + d.frame.z * start;
                let wall = hole_faces(s, f.id, d.key, Some(zone)).filter(|w| {
                    radius_at(&w.surface, on_axis).is_some_and(|r| (r - expected).abs() <= eps)
                });
                let Some((lo, hi)) = depth_range(s, wall, origin, d.frame.z) else {
                    continue;
                };
                let (start, end) = (start.max(lo), end.min(hi));
                if end <= start + eps {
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
                    internal: true,
                    origin,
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
