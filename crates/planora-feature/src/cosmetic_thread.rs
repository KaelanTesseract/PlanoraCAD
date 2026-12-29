//! Kosmetische Gewinde (TP 11): die Angaben für die Schraubenlinie der Ansicht. Der Körper behält
//! die glatte Wand.

use planora_drawing::BodyKey;
use planora_kernel::{Curve, Face, Id, Solid, Surface};
use planora_math::{DMat4, DVec3};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use crate::hole::{HoleFeature, HoleTap};
use crate::hole_build::{drills, face_mark};
use crate::hole_thread::{reach, span, thread_shape, thread_zone};
use crate::hole_wall::{Copied, Walls};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::thread::{ThreadFeature, ThreadMark};

/// Kosmetisches Gewinde an einer zylindrischen oder kegeligen Wand. Längen in mm, alle Maße am Stand
/// seines Schritts: [`CosmeticThread::placed`] bringt die fertige Linie an ihren Platz im Körper.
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
    /// Was spätere Schritte mit dem Körper getan haben (Verschieben, Ausrichten, Maßstab). Die Linie
    /// geht denselben Weg wie die Wand, auch bei ungleicher Streckung.
    pub placed: DMat4,
}

/// Kurvenpunkte je Freiformkante für [`depth_range`].
const NURBS_SAMPLES: usize = 65;
/// So oft wird der Bereich um den äußersten davon auf zwei Drittel verkürzt.
const REFINEMENTS: usize = 60;
/// Mantellinien rund um eine Wand für [`radius_at`].
const RADIUS_SAMPLES: usize = 8;

/// Kleinste und größte Tiefe der Flächen `faces` von `s` ab `origin` entlang `dir` (bei gestreckten
/// Körpern nicht unbedingt der Länge 1). Wand, Kegel und ebene Böden erreichen beide am Rand:
/// Geraden an den Enden, Kreis und Ellipse auch im Scheitel, Freiformkanten neben dem äußersten von
/// [`NURBS_SAMPLES`] Kurvenpunkten genau eingegrenzt.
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
                let nth = |i: usize| t0 + (t1 - t0) * i as f64 / n as f64;
                at.extend((1..n).map(nth));
                for sign in [-1.0, 1.0] {
                    let height = |t: f64| sign * e.curve.point(t).dot(dir);
                    let best = (0..=n).max_by(|a, b| height(nth(*a)).total_cmp(&height(nth(*b))));
                    let best = best.unwrap_or(0);
                    let (mut a, mut b) = (nth(best.saturating_sub(1)), nth((best + 1).min(n)));
                    for _ in 0..REFINEMENTS {
                        let third = (b - a) / 3.0;
                        if height(a + third) >= height(b - third) {
                            b -= third;
                        } else {
                            a += third;
                        }
                    }
                    at.push(0.5 * (a + b));
                }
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

/// Eine Fläche in einem fertigen Körper.
type FaceAt = (BodyRef, Id<Face>);
/// Flächen einer Wand mit ihrer Kennung.
type WallFaces<'a> = Vec<(Id<Face>, &'a Face)>;

/// Welche Stücke der Flächen spätere Gewinde schon tragen: je Fläche die Enden auf der Achse, im
/// fertigen Körper gemessen (jeder Schritt zählt seine Tiefen anders).
#[derive(Default)]
struct Covered {
    later: HashMap<FaceAt, Vec<[DVec3; 2]>>,
    /// Stücke des Schritts, der gerade an der Reihe ist. Er verdeckt sich nicht selbst.
    own: Vec<(FaceAt, [DVec3; 2])>,
}

impl Covered {
    /// Der Schritt ist fertig: Seine Stücke gelten für die früheren.
    fn finish_step(&mut self) {
        for (face, ends) in self.own.drain(..) {
            self.later.entry(face).or_default().push(ends);
        }
    }
}

/// Eine Wand im fertigen Körper `body` und die Achse, ab der ein Gewinde seine Tiefen zählt.
struct Wall<'a> {
    body: BodyRef,
    solid: &'a Solid,
    faces: WallFaces<'a>,
    placed: DMat4,
    back: DMat4,
    origin: DVec3,
    dir: DVec3,
}

impl Wall<'_> {
    /// Zusammenhängende Tiefenbereiche der Wand zwischen `start` und `end`, aufsteigend. Dazwischen
    /// fehlt sie, hat ein anderes Maß oder trägt ein späteres Gewinde; dort liegt keine Linie.
    fn ranges(&self, start: f64, end: f64, eps: f64, covered: &mut Covered) -> Vec<(f64, f64)> {
        let (at, along) = placed_axis(self.placed, self.back, self.origin, self.dir);
        let mut all = Vec::new();
        for (id, face) in &self.faces {
            let Some((lo, hi)) = depth_range(self.solid, std::iter::once(*face), at, along) else {
                continue;
            };
            let (lo, hi) = (lo.max(start), hi.min(end));
            if hi <= lo + eps {
                continue;
            }
            let key = (self.body, *id);
            let mut open = vec![(lo, hi)];
            for ends in covered.later.get(&key).into_iter().flatten() {
                let [a, b] =
                    ends.map(|p| (self.back.transform_point3(p) - self.origin).dot(self.dir));
                open = without(&open, (a.min(b), a.max(b)), eps);
            }
            all.extend(open);
            let ends = [lo, hi].map(|x| self.placed.transform_point3(self.origin + self.dir * x));
            covered.own.push((key, ends));
        }
        joined_ranges(all, eps)
    }
}

/// Die Bereiche `open` ohne `(a, b)`. Eine bloße Berührung nimmt nichts weg.
fn without(open: &[(f64, f64)], (a, b): (f64, f64), eps: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(open.len() + 1);
    for &(lo, hi) in open {
        if b.min(hi) - a.max(lo) <= eps {
            out.push((lo, hi));
            continue;
        }
        let rest = [(lo, a), (b, hi)];
        out.extend(rest.into_iter().filter(|(x, y)| y - x > eps));
    }
    out
}

/// Radius von `s` in der Tiefe `depth` ab `origin` entlang `dir`, gemessen am Stand des Gewindes:
/// `back` führt dorthin zurück. `None`, wenn die Fläche dort nicht rund um diese Achse liegt oder
/// keine Zylinder- oder Kegelfläche ist. Maßstab macht aus einer runden Wand eine andere Größe oder
/// eine Ellipse; erst der Weg zurück zeigt, ob ein späterer Schritt sie geändert hat.
pub(crate) fn radius_at(
    s: &Surface,
    back: &DMat4,
    origin: DVec3,
    dir: DVec3,
    depth: f64,
    eps: f64,
) -> Option<f64> {
    if !matches!(
        s,
        Surface::Cylinder { .. }
            | Surface::Cone { .. }
            | Surface::EllipticCylinder { .. }
            | Surface::EllipticCone { .. }
    ) {
        return None;
    }
    let mut range: Option<(f64, f64)> = None;
    for i in 0..RADIUS_SAMPLES {
        // Die Mantellinie bleibt gerade: zwei Punkte legen sie fest.
        let u = TAU * i as f64 / RADIUS_SAMPLES as f64;
        let [a, b] = [0.0, 1.0].map(|v| back.transform_point3(s.point(u, v)) - origin);
        let (da, db) = (a.dot(dir), b.dot(dir));
        let at = a + (b - a) * ((depth - da) / (db - da));
        let r = (at - dir * at.dot(dir)).length();
        if !r.is_finite() {
            return None;
        }
        let (lo, hi) = range.unwrap_or((r, r));
        range = Some((lo.min(r), hi.max(r)));
    }
    let (lo, hi) = range?;
    (hi - lo <= eps).then_some((lo + hi) / 2.0)
}

/// Alle kosmetischen Gewinde des Dokuments: je Gewinde und Körper, der seine Wand jetzt trägt, ein
/// Eintrag für jedes zusammenhängende Stück Wand im Bereich des Gewindes (auch mehrfach, etwa nach
/// dem Vereinigen mit seiner Kopie). Wandstücke mit geändertem Radius zählen nicht. Tragen zwei
/// Schritte ein Gewinde auf derselben Fläche, gilt dort das im Verlauf spätere. Unterdrückte und
/// fehlerhafte Schritte liefern keinen, modellierte Gewinde auch nicht.
pub fn cosmetic_threads(doc: &Document) -> Vec<CosmeticThread> {
    // Rückwärts, damit jeder Schritt weiß, was spätere überdecken; ausgegeben wird im Verlauf.
    let mut steps: Vec<Vec<CosmeticThread>> = Vec::new();
    let mut covered = Covered::default();
    let cell: OnceCell<Vec<BodyRef>> = OnceCell::new();
    let visible = || &cell.get_or_init(|| doc.visible_at(doc.features().len()))[..];
    let mut walls = Walls::new(doc);
    for (idx, f) in doc.features().iter().enumerate().rev() {
        let (FeatureStatus::Ok, Some(result)) = (&f.status, &f.result) else {
            continue;
        };
        let mut out = Vec::new();
        match &f.kind {
            FeatureKind::Hole(h) => hole_threads(
                doc,
                idx,
                h,
                &result.bodies,
                visible,
                &mut walls,
                &mut covered,
                &mut out,
            ),
            FeatureKind::Thread(t) if !result.threads.is_empty() => face_threads(
                doc,
                f.id,
                t,
                &result.threads,
                visible(),
                &mut walls,
                &mut covered,
                &mut out,
            ),
            _ => {}
        }
        // Wo ein modelliertes Gewinde sitzt, liegt keine Linie, auch keine eines früheren Schritts.
        if is_modeled(&f.kind) {
            out.clear();
        }
        covered.finish_step();
        steps.push(out);
    }
    steps.into_iter().rev().flatten().collect()
}

fn is_modeled(kind: &FeatureKind) -> bool {
    match kind {
        FeatureKind::Hole(h) => matches!(h.tap, HoleTap::Tapped { modeled: true, .. }),
        FeatureKind::Thread(t) => t.modeled,
        _ => false,
    }
}

/// Achse und Tiefenrichtung im fertigen Körper: Die Tiefe eines Punkts `p` dort ist
/// (M⁻¹p − o)·z = (p − Mo)·(M⁻ᵀz) mit M = `placed`.
fn placed_axis(placed: DMat4, back: DMat4, origin: DVec3, dir: DVec3) -> (DVec3, DVec3) {
    (
        placed.transform_point3(origin),
        back.transpose().transform_vector3(dir),
    )
}

/// Gewinde der Bohrung `h` am Platz `idx`.
#[allow(clippy::too_many_arguments)]
fn hole_threads<'d>(
    doc: &'d Document,
    idx: usize,
    h: &HoleFeature,
    bodies: &[Solid],
    visible: impl FnOnce() -> &'d [BodyRef],
    walls: &mut Walls<'d>,
    covered: &mut Covered,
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
        let Some((expected, ..)) = thread_shape(&h.tap, d, start) else {
            continue;
        };
        let (origin, dir) = (d.frame.origin, d.frame.z);
        let mark = face_mark(id, d.key, zone);
        for r in visible {
            let Some(solid) = doc.body(*r) else { continue };
            for group in walls.of(*r, id, &mark).iter() {
                let (placed, back) = (group.placed, group.placed.inverse());
                let mut faces = group.faces.clone();
                faces.retain(|(_, w)| {
                    radius_at(&w.surface, &back, origin, dir, start, eps)
                        .is_some_and(|r| (r - expected).abs() <= eps)
                });
                let wall = Wall {
                    body: *r,
                    solid,
                    faces,
                    placed,
                    back,
                    origin,
                    dir,
                };
                // Als Flächen kopiert wächst das volle Gewinde mit der Wand.
                let full = matches!(h.tap, HoleTap::Tapped { range: None, .. });
                let grown = full && group.copied == Some(Copied::AsFaces);
                let end = if grown { f64::INFINITY } else { end };
                for (start, end) in wall.ranges(start, end, eps, covered) {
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
                        dir,
                        start,
                        end,
                        radius,
                        pitch,
                        half_angle,
                        right_handed: right_handed != group.keeps_hand,
                        placed,
                    });
                }
            }
        }
    }
}

/// Linien des Schritts „Gewinde“ `t` an den Flächen `marks` seines Ergebnisses.
#[allow(clippy::too_many_arguments)]
fn face_threads<'d>(
    doc: &'d Document,
    id: FeatureId,
    t: &ThreadFeature,
    marks: &[ThreadMark],
    visible: &[BodyRef],
    walls: &mut Walls<'d>,
    covered: &mut Covered,
    out: &mut Vec<CosmeticThread>,
) {
    let eps = doc.kernel.tolerance.linear;
    let home = |m: &ThreadMark| BodyRef {
        feature: id,
        index: m.body,
    };
    let keys: Vec<BodyKey> = visible.iter().map(|r| doc.body_key(*r)).collect();
    for (r, key) in visible.iter().zip(&keys) {
        let Some(solid) = doc.body(*r) else { continue };
        for m in marks {
            // Tragen mehrere noch getrennte Körper des Schritts dieselbe Marke, gilt nur der eigene
            // Bereich. Ist der andere hier aufgegangen, zählen beide.
            let theirs = doc.body_key(home(m));
            if theirs != *key
                && keys.contains(&theirs)
                && marks
                    .iter()
                    .any(|o| o.tag == m.tag && doc.body_key(home(o)) == *key)
            {
                continue;
            }
            for group in walls.of(*r, id, &m.tag).iter() {
                if !group.homes.contains(&home(m)) {
                    continue;
                }
                let (placed, back) = (group.placed, group.placed.inverse());
                // Je Achse eine Wand: Eine Rundung kann ihren Seiten gefolgt sein.
                let mut axes: Vec<(DVec3, WallFaces)> = Vec::new();
                for face in group.on_axis(&m.frame, &doc.kernel.tolerance) {
                    let Some(origin) = same_wall(face.1, &back, m, t, eps) else {
                        continue;
                    };
                    match axes.iter_mut().find(|(o, _)| o.distance(origin) <= eps) {
                        Some((_, list)) => list.push(face),
                        None => axes.push((origin, vec![face])),
                    }
                }
                let dir = m.frame.z;
                for (origin, faces) in axes {
                    let wall = Wall {
                        body: *r,
                        solid,
                        faces,
                        placed,
                        back,
                        origin,
                        dir,
                    };
                    // Über die ganze Länge folgt das Gewinde an der Kopie deren Wand.
                    let whole = t.part.is_none() && group.copied.is_some();
                    let (start, end) = if whole {
                        (f64::NEG_INFINITY, f64::INFINITY)
                    } else {
                        (m.start, m.end)
                    };
                    for (start, end) in wall.ranges(start, end, eps, covered) {
                        let new = CosmeticThread {
                            feature: id,
                            body: *r,
                            internal: t.internal,
                            origin,
                            dir,
                            start,
                            end,
                            radius: t.radius(),
                            pitch: t.thread.dims.pitch,
                            half_angle: 0.0,
                            right_handed: t.thread.right_handed != group.keeps_hand,
                            placed,
                        };
                        let known = |o: &CosmeticThread| o.body == *r && same_line(o, &new, eps);
                        if !out.iter().any(known) {
                            out.push(new);
                        }
                    }
                }
            }
        }
    }
}

/// Trägt `face` noch die Gewindewand `m`: gleiche Seite, gleicher Radius, parallele Achse? Liefert
/// den Punkt ihrer Achse am Stand des Gewindes, ab dem die Tiefen von `m` zählen.
fn same_wall(
    face: &Face,
    back: &DMat4,
    m: &ThreadMark,
    t: &ThreadFeature,
    eps: f64,
) -> Option<DVec3> {
    let (Surface::Cylinder { frame, .. } | Surface::EllipticCylinder { frame, .. }) = &face.surface
    else {
        return None;
    };
    let dir = m.frame.z;
    let axis = back.transform_vector3(frame.z).normalize();
    if face.same_sense == t.internal || axis.cross(dir).length() > 1e-9 {
        return None;
    }
    let at = back.transform_point3(frame.origin);
    let origin = at + dir * (m.frame.origin - at).dot(dir);
    radius_at(&face.surface, back, origin, dir, 0.0, eps)
        .is_some_and(|r| (r - t.radius()).abs() <= eps)
        .then_some(origin)
}

/// Zwei halbe Zylinder um dieselbe Achse geben eine Linie.
fn same_line(a: &CosmeticThread, b: &CosmeticThread, eps: f64) -> bool {
    let ends = |c: &CosmeticThread| {
        [c.start, c.end].map(|x| c.placed.transform_point3(c.origin + c.dir * x))
    };
    let ([a0, a1], [b0, b1]) = (ends(a), ends(b));
    let near = |p: DVec3, q: DVec3| p.distance(q) <= eps;
    near(a0, b0) && near(a1, b1) || near(a0, b1) && near(a1, b0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Surface};

    /// Senkrechtes Loch neben der Mitte einer gestreckten Kugel: Seine Wand endet auf Freiformkanten,
    /// deren höchste Stelle zwischen den Kurvenpunkten liegt. Sollwert aus der Formel der Fläche.
    #[test]
    fn a_wall_that_ends_on_a_free_face_is_measured_exactly() {
        let k = AnalyticKernel::default();
        let ball = k.make_sphere(20.0).unwrap();
        let ball = ball.scaled(DVec3::ZERO, DVec3::new(1.5, 1.0, 0.8)).unwrap();
        let (x, y, r) = (7.3, 1.1, 4.25);
        let to = DMat4::from_translation(DVec3::new(x, y, -30.0));
        let drill = k.make_cylinder(r, 60.0).unwrap().transformed(&to).unwrap();
        let s = k.boolean(&ball, &drill, BoolOp::Difference).unwrap();
        let is_wall = |f: &&Face| matches!(f.surface, Surface::Cylinder { .. });
        let walls = s.faces.iter().map(|(_, f)| f).filter(is_wall);
        let (low, high) = depth_range(&s, walls, DVec3::ZERO, DVec3::Z).unwrap();
        let height = |i: u32| {
            let (sin, cos) = (TAU * f64::from(i) / 1e6).sin_cos();
            let (a, b) = ((x + r * cos) / 30.0, (y + r * sin) / 20.0);
            16.0 * (1.0 - a * a - b * b).sqrt()
        };
        let want = (0..1_000_000).map(height).fold(0.0, f64::max);
        assert!((high - want).abs() < 1e-7, "{high} statt {want}");
        assert!((low + want).abs() < 1e-7, "{low} statt {}", -want);
    }
}
