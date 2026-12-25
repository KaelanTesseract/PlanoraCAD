//! Kosmetische Gewinde (TP 11): die Angaben für die Schraubenlinie der Ansicht. Der Körper behält
//! die glatte Wand.

use planora_drawing::BodyKey;
use planora_kernel::{Curve, Face, Solid, Surface};
use planora_math::{DVec3, Frame};
use std::cell::OnceCell;
use std::f64::consts::{PI, TAU};

use crate::hole::HoleFeature;
use crate::hole_build::{drills, hole_face, hole_faces};
use crate::hole_thread::{reach, span, thread_shape, thread_zone};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::thread::{Cylinder, ThreadFeature, ThreadMark};

/// Kosmetisches Gewinde an einer zylindrischen oder kegeligen Wand. Längen in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CosmeticThread {
    pub feature: FeatureId,
    /// Der Körper, der die Wand jetzt trägt (auch nach Verrunden oder Verschieben).
    pub body: BodyRef,
    /// Wand eines Lochs: Die Linie liegt zur Achse hin vor ihr, sonst außen um sie.
    pub internal: bool,
    /// Punkt der Gewindeachse, bei der Bohrung in der Platzierungsebene.
    pub origin: DVec3,
    /// Gewinderichtung (Länge 1), bei der Bohrung die Bohrrichtung.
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

/// Zusammenhängende Tiefenbereiche der Flächen `walls` von `s`, aufsteigend. Zwischen zwei Stücken
/// fehlt die Wand, oder sie hat ein anderes Maß; dort liegt keine Linie.
fn wall_ranges<'a>(
    s: &Solid,
    walls: impl Iterator<Item = &'a Face>,
    origin: DVec3,
    dir: DVec3,
    eps: f64,
) -> Vec<(f64, f64)> {
    let all = walls.filter_map(|f| depth_range(s, std::iter::once(f), origin, dir));
    joined_ranges(all.collect(), eps)
}

/// Fasst Bereiche zusammen, die sich berühren oder überdecken; aufsteigend.
pub(crate) fn joined_ranges(mut all: Vec<(f64, f64)>, eps: f64) -> Vec<(f64, f64)> {
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(all.len());
    for (lo, hi) in all {
        match out.last_mut() {
            Some(last) if lo <= last.1 + eps => last.1 = last.1.max(hi),
            _ => out.push((lo, hi)),
        }
    }
    out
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

/// Alle kosmetischen Gewinde des Dokuments: je Gewinde und Körper, der seine Wand jetzt trägt, ein
/// Eintrag für jedes zusammenhängende Stück Wand im Bereich des Gewindes. Wandstücke mit geändertem
/// Radius zählen nicht. Unterdrückte und fehlerhafte Schritte liefern keinen.
pub fn cosmetic_threads(doc: &Document) -> Vec<CosmeticThread> {
    let mut out = Vec::new();
    let cell: OnceCell<Vec<BodyRef>> = OnceCell::new();
    let visible = || &cell.get_or_init(|| doc.visible_at(doc.features().len()))[..];
    for (idx, f) in doc.features().iter().enumerate() {
        let (FeatureStatus::Ok, Some(result)) = (&f.status, &f.result) else {
            continue;
        };
        match &f.kind {
            FeatureKind::Hole(h) => hole_threads(doc, idx, h, &result.bodies, visible, &mut out),
            FeatureKind::Thread(t) if !result.threads.is_empty() => {
                face_threads(doc, f.id, t, &result.threads, visible(), &mut out)
            }
            _ => {}
        }
    }
    out
}

/// Gewinde der Bohrung `h` am Platz `idx`.
fn hole_threads<'a>(
    doc: &Document,
    idx: usize,
    h: &HoleFeature,
    bodies: &[Solid],
    visible: impl FnOnce() -> &'a [BodyRef],
    out: &mut Vec<CosmeticThread>,
) {
    let eps = doc.kernel.tolerance.linear;
    let id = doc.features()[idx].id;
    let Some(zone) = thread_zone(&h.tap) else {
        return;
    };
    let Ok(drills) = drills(doc, &doc.kernel, h, &doc.visible_at(idx)) else {
        return;
    };
    let visible = visible();
    for d in &drills.all {
        let Some(depth) = reach(id, d, bodies) else {
            continue;
        };
        let Ok(Some((start, end))) = span(doc, h, d, depth) else {
            continue;
        };
        // Lage der Wand in einem Körper; Verschieben nimmt sie mit.
        let wall_origin =
            |s: &Solid| hole_face(s, id, d.key, Some(zone)).map(|w| w.surface.frame().origin);
        let Some(home) = bodies.iter().find_map(wall_origin) else {
            continue;
        };
        for r in visible {
            let Some(s) = doc.body(*r) else { continue };
            let Some(at) = wall_origin(s) else { continue };
            let origin = d.frame.origin + (at - home);
            let Some((expected, ..)) = thread_shape(&h.tap, d, start) else {
                continue;
            };
            let on_axis = origin + d.frame.z * start;
            let wall = hole_faces(s, id, d.key, Some(zone)).filter(|w| {
                radius_at(&w.surface, on_axis).is_some_and(|r| (r - expected).abs() <= eps)
            });
            for (lo, hi) in wall_ranges(s, wall, origin, d.frame.z, eps) {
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
                    feature: id,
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
}

/// Linien des Schritts „Gewinde“ `t` an den Flächen `marks` seines Ergebnisses.
fn face_threads(
    doc: &Document,
    id: FeatureId,
    t: &ThreadFeature,
    marks: &[ThreadMark],
    visible: &[BodyRef],
    out: &mut Vec<CosmeticThread>,
) {
    let eps = doc.kernel.tolerance.linear;
    let first = out.len();
    let home = |m: &ThreadMark| {
        doc.body_key(BodyRef {
            feature: id,
            index: m.body,
        })
    };
    let keys: Vec<BodyKey> = visible.iter().map(|r| doc.body_key(*r)).collect();
    for (r, key) in visible.iter().zip(&keys) {
        let Some(s) = doc.body(*r) else { continue };
        for m in marks {
            // Tragen mehrere noch getrennte Körper des Schritts dieselbe Marke, gilt nur der eigene
            // Bereich. Ist der andere hier aufgegangen, zählen beide.
            let theirs = home(m);
            if theirs != *key
                && keys.contains(&theirs)
                && marks.iter().any(|o| o.tag == m.tag && home(o) == *key)
            {
                continue;
            }
            // Je Rahmen eine Wand: Stücke derselben Fläche können inzwischen verschoben sein.
            let mut walls: Vec<(Frame, Vec<&Face>)> = Vec::new();
            for w in s.faces_with_tag(&m.tag) {
                let face = &s.faces[w];
                let Some(c) = Cylinder::of(face)
                    .filter(|c| c.internal == t.internal && (c.radius - t.radius()).abs() <= eps)
                else {
                    continue;
                };
                let same = |f: &Frame| {
                    f.origin.distance(c.frame.origin) <= eps && f.z.distance(c.frame.z) <= 1e-9
                };
                match walls.iter_mut().find(|(f, _)| same(f)) {
                    Some((_, list)) => list.push(face),
                    None => walls.push((c.frame, vec![face])),
                }
            }
            let ranges = walls.into_iter().flat_map(|(frame, faces)| {
                wall_ranges(s, faces.into_iter(), frame.origin, frame.z, eps)
                    .into_iter()
                    .map(move |range| (frame, range))
            });
            for (frame, (lo, hi)) in ranges {
                let (start, end) = (m.start.max(lo), m.end.min(hi));
                let new = CosmeticThread {
                    feature: id,
                    body: *r,
                    internal: t.internal,
                    origin: frame.origin,
                    dir: frame.z,
                    start,
                    end,
                    radius: t.radius(),
                    pitch: t.thread.dims.pitch,
                    half_angle: 0.0,
                    right_handed: t.thread.right_handed,
                };
                // Zwei halbe Zylinder um dieselbe Achse geben eine Linie.
                let known = |o: &CosmeticThread| {
                    let ends = |c: &CosmeticThread| [c.start, c.end].map(|x| c.origin + c.dir * x);
                    let ([a, b], [c, d]) = (ends(o), ends(&new));
                    let near = |p: DVec3, q: DVec3| p.distance(q) <= eps;
                    o.body == *r && (near(a, c) && near(b, d) || near(a, d) && near(b, c))
                };
                if end > start + eps && !out[first..].iter().any(known) {
                    out.push(new);
                }
            }
        }
    }
}
