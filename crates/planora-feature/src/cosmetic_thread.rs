//! Kosmetische Gewinde (TP 11): die Angaben für die Schraubenlinie der Ansicht. Der Körper behält
//! die glatte Wand.

use planora_drawing::BodyKey;
use planora_kernel::boolean::{Containment, FaceGeom, face_geom, face_polys, point_in_face_at};
use planora_kernel::{Curve, Edge, Face, Id, Solid, Surface};
use planora_math::{DMat4, DVec2, DVec3, Tolerance};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::rc::Rc;

use crate::hole::{HoleFeature, HoleTap};
use crate::hole_build::{drills, face_mark};
use crate::hole_thread::{reach, span, thread_shape, thread_zone};
use crate::hole_wall::{Copied, WallGroup, Walls};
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

/// Ein kosmetisches Gewinde mit den Flächen seiner Wand im fertigen Körper.
#[derive(Clone, Debug, PartialEq)]
pub struct LineWall {
    pub thread: CosmeticThread,
    pub faces: Vec<Id<Face>>,
}

impl LineWall {
    /// Prüft Wandpunkte gegen die Flächen, wie sie jetzt sind: Wie die Riefen in Fusion endet die
    /// Linie genau am Rand der gewählten Wand (Messung A6 bis A8). `None`: Die Wand geht zwischen
    /// Anfang und Ende ganz herum, dort gibt es nichts zu prüfen.
    pub fn trim(&self, doc: &Document) -> Option<WallTrim> {
        let solid = doc.body(self.thread.body)?;
        let axis = self.thread.placed.transform_vector3(self.thread.dir);
        let whole = is_whole_round(solid, &self.faces, axis.normalize_or_zero());
        (!whole).then(|| WallTrim {
            faces: self
                .faces
                .iter()
                .map(|f| {
                    let geom = face_geom(solid, *f);
                    let polys = face_polys(&geom);
                    (geom, polys)
                })
                .collect(),
            tol: doc.kernel.tolerance,
        })
    }
}

/// Siehe [`LineWall::trim`].
pub struct WallTrim {
    faces: Vec<(FaceGeom, Vec<Vec<DVec2>>)>,
    tol: Tolerance,
}

impl WallTrim {
    /// Liegt der Wandpunkt `p` (am fertigen Körper) auf einer der Flächen, auch am Rand?
    pub fn contains(&self, p: DVec3) -> bool {
        self.faces.iter().any(|(geom, polys)| {
            let uv = geom.surface.project(p);
            point_in_face_at(geom, polys, p, uv, &self.tol) != Containment::Outside
        })
    }
}

/// Begrenzen nur Kreise quer zu `axis` und Mantellinien, die zu zwei der Flächen (oder zweimal zur
/// selben) gehören, die Wand?
fn is_whole_round(solid: &Solid, faces: &[Id<Face>], axis: DVec3) -> bool {
    let mut lines: HashMap<Id<Edge>, usize> = HashMap::new();
    for f in faces.iter().map(|f| &solid.faces[*f]) {
        for he in std::iter::once(&f.outer)
            .chain(&f.inner)
            .flat_map(|l| &l.half_edges)
        {
            match &solid.edges[he.edge].curve {
                Curve::Line { .. } => *lines.entry(he.edge).or_default() += 1,
                Curve::Circle { frame, .. } if frame.z.cross(axis).length() < 1e-9 => {}
                _ => return false,
            }
        }
    }
    lines.values().all(|n| *n == 2)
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

/// Flächen einer Wand mit ihrer Kennung.
type WallFaces<'a> = Vec<(Id<Face>, &'a Face)>;

/// Ein Stück Wand unter einem Gewinde: eine seiner Flächen und die Enden auf der Achse, im fertigen
/// Körper gemessen (jeder Schritt zählt seine Tiefen anders).
struct Cover<'a> {
    id: Id<Face>,
    face: &'a Face,
    ends: [DVec3; 2],
}

impl Cover<'_> {
    /// Liegt `face` auf derselben Wand? Es zählen Achse, Radius und Seite: Eine Wand kann aus
    /// mehreren Flächen bestehen, die Linie läuft trotzdem ganz herum.
    fn same_wall(&self, id: Id<Face>, face: &Face, tol: &Tolerance) -> bool {
        if self.id == id {
            return true;
        }
        let (
            Surface::Cylinder {
                frame: a,
                radius: r,
            },
            Surface::Cylinder {
                frame: b,
                radius: s,
            },
        ) = (&self.face.surface, &face.surface)
        else {
            return false;
        };
        self.face.same_sense == face.same_sense
            && (r - s).abs() <= tol.linear
            && a.z.cross(b.z).length() * r <= tol.linear
            && (b.origin - a.origin).cross(a.z).length() <= tol.linear
    }
}

/// Was spätere Schritte für die früheren bedeuten.
#[derive(Default)]
struct Covered<'a> {
    /// Welche Stücke der Wände spätere Gewinde schon tragen, je Körper.
    later: HashMap<BodyRef, Vec<Cover<'a>>>,
    /// Stücke des Schritts, der gerade an der Reihe ist. Er verdeckt sich nicht selbst.
    own: Vec<(BodyRef, Cover<'a>)>,
    /// Spätere Schritte „Gewinde“ mit ihren Marken, der letzte zuerst.
    steps: Vec<(FeatureId, &'a ThreadFeature, &'a [ThreadMark])>,
}

impl Covered<'_> {
    /// Der Schritt ist fertig: Seine Stücke gelten für die früheren.
    fn finish_step(&mut self) {
        for (body, cover) in self.own.drain(..) {
            self.later.entry(body).or_default().push(cover);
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

impl<'a> Wall<'a> {
    /// Zusammenhängende Tiefenbereiche der Wand zwischen `start` und `end`, aufsteigend. Dazwischen
    /// fehlt sie, hat ein anderes Maß oder trägt ein späteres Gewinde; dort liegt keine Linie.
    fn ranges(
        &self,
        start: f64,
        end: f64,
        tol: &Tolerance,
        covered: &mut Covered<'a>,
    ) -> Vec<(f64, f64)> {
        let eps = tol.linear;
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
            let mut open = vec![(lo, hi)];
            let later = covered.later.get(&self.body).into_iter().flatten();
            for cover in later.filter(|c| c.same_wall(*id, face, tol)) {
                let [a, b] = cover
                    .ends
                    .map(|p| (self.back.transform_point3(p) - self.origin).dot(self.dir));
                open = without(&open, (a.min(b), a.max(b)), eps);
            }
            all.extend(open);
            let ends = [lo, hi].map(|x| self.placed.transform_point3(self.origin + self.dir * x));
            let cover = Cover {
                id: *id,
                face,
                ends,
            };
            covered.own.push((self.body, cover));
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
    let walls = cosmetic_thread_walls(doc);
    walls.into_iter().map(|w| w.thread).collect()
}

/// Wie [`cosmetic_threads`], dazu die Flächen, auf denen jede Linie liegt.
pub fn cosmetic_thread_walls(doc: &Document) -> Vec<LineWall> {
    // Rückwärts, damit jeder Schritt weiß, was spätere überdecken; ausgegeben wird im Verlauf.
    let mut steps: Vec<Vec<LineWall>> = Vec::new();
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
        if let FeatureKind::Thread(t) = &f.kind {
            covered.steps.push((f.id, t, &result.threads));
        }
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
    covered: &mut Covered<'d>,
    out: &mut Vec<LineWall>,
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
        // `None`: Neben dem Körper gebohrt, höchstens eine Kopie trifft. Dann zählt deren Wand.
        let home = reach(id, d, bodies);
        let (origin, dir) = (d.frame.origin, d.frame.z);
        let mark = face_mark(id, d.key, zone);
        for r in visible {
            let Some(solid) = doc.body(*r) else { continue };
            for group in walls.of(*r, id, &mark).iter() {
                let (placed, back) = (group.placed, group.placed.inverse());
                let depth = home.or_else(|| {
                    let (o, z) = placed_axis(placed, back, origin, dir);
                    let exit = depth_range(solid, group.faces.iter().map(|(_, w)| *w), o, z);
                    exit.map(|(_, hi)| d.shoulder.unwrap_or(hi))
                });
                let Some(Ok(Some((start, end)))) = depth.map(|x| span(doc, h, d, x)) else {
                    continue;
                };
                let Some((expected, ..)) = thread_shape(&h.tap, d, start) else {
                    continue;
                };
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
                for (start, end) in wall.ranges(start, end, &doc.kernel.tolerance, covered) {
                    let Some((radius, pitch, half_angle, right_handed)) =
                        thread_shape(&h.tap, d, start)
                    else {
                        continue;
                    };
                    let thread = CosmeticThread {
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
                    };
                    out.push(LineWall {
                        thread,
                        faces: wall.faces.iter().map(|(id, _)| *id).collect(),
                    });
                }
            }
        }
    }
}

/// Wandgruppen eines Körpers, die gemeinte darin und ihre Flächen auf der Achse der Marke.
type WallSource<'d> = (Rc<Vec<WallGroup<'d>>>, usize, WallFaces<'d>);

/// Die Flächen von `r`, die auf die Marke `m` des Körpers `home` zurückgehen.
fn wall_faces<'d>(
    walls: &mut Walls<'d>,
    r: BodyRef,
    home: BodyRef,
    m: &ThreadMark,
    tol: &Tolerance,
) -> Vec<WallSource<'d>> {
    let groups = walls.of(r, home.feature, &m.tag);
    let of_home = |g: &WallGroup| g.homes.contains(&home);
    (0..groups.len())
        .filter(|i| of_home(&groups[*i]))
        .map(|i| (Rc::clone(&groups), i, groups[i].on_axis(&m.frame, tol)))
        .filter(|(_, _, faces)| !faces.is_empty())
        .collect()
}

/// Die Wand der Marke `m`, wenn erst ein späterer Schritt „Gewinde“ sie mit ihrer Nachbarstufe
/// verschmolzen hat: Die gemeinsame Fläche trägt dann nur dessen Marke. Hat sich der Körper
/// dazwischen bewegt, steht nicht fest, wo die Stufe lag.
fn merged_later<'d>(
    doc: &'d Document,
    id: FeatureId,
    t: &ThreadFeature,
    m: &ThreadMark,
    r: BodyRef,
    walls: &mut Walls<'d>,
    covered: &Covered<'d>,
) -> Vec<WallSource<'d>> {
    let tol = &doc.kernel.tolerance;
    let place = |id: FeatureId| doc.features().iter().position(|f| f.id == id);
    let Some(own) = place(id) else {
        return Vec::new();
    };
    // Der nächste Schritt zuerst.
    for (later, spec, marks) in covered.steps.iter().rev() {
        if spec.internal != t.internal || (spec.radius() - t.radius()).abs() > tol.linear {
            continue;
        }
        let between = &doc.features()[own + 1..place(*later).unwrap_or(own + 1)];
        if between.iter().any(|f| moves_bodies(&f.kind)) {
            break;
        }
        for mark in marks.iter() {
            let home = BodyRef {
                feature: *later,
                index: mark.body,
            };
            let sources: Vec<WallSource> = wall_faces(walls, r, home, mark, tol)
                .into_iter()
                .filter(|(groups, i, faces)| {
                    let back = groups[*i].placed.inverse();
                    let own_axis = |f: &(Id<Face>, &Face)| {
                        same_wall(f.1, &back, m, t, tol.linear)
                            .is_some_and(|o| o.distance(m.frame.origin) <= tol.linear)
                    };
                    groups[*i].copied.is_none() && faces.iter().any(own_axis)
                })
                .collect();
            if !sources.is_empty() {
                return sources;
            }
        }
    }
    Vec::new()
}

/// Verschiebt, dreht oder streckt der Schritt Körper?
fn moves_bodies(kind: &FeatureKind) -> bool {
    matches!(
        kind,
        FeatureKind::Move { .. } | FeatureKind::MoveBodies(_) | FeatureKind::ScaleBodies(_)
    )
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
    covered: &mut Covered<'d>,
    out: &mut Vec<LineWall>,
) {
    let tol = &doc.kernel.tolerance;
    let eps = tol.linear;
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
            let mut sources = wall_faces(walls, *r, home(m), m, tol);
            if sources.is_empty() && theirs == *key {
                sources = merged_later(doc, id, t, m, *r, walls, covered);
            }
            for (groups, number, faces) in sources {
                let group = &groups[number];
                let (placed, back) = (group.placed, group.placed.inverse());
                // Je Achse eine Wand: Eine Rundung kann ihren Seiten gefolgt sein.
                let mut axes: Vec<(DVec3, WallFaces)> = Vec::new();
                for face in faces {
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
                    for (start, end) in wall.ranges(start, end, tol, covered) {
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
                        let ids = wall.faces.iter().map(|(id, _)| *id);
                        let known = |o: &&mut LineWall| {
                            o.thread.body == *r && same_line(&o.thread, &new, eps)
                        };
                        match out.iter_mut().find(known) {
                            Some(old) => {
                                let more: Vec<_> = ids.filter(|i| !old.faces.contains(i)).collect();
                                old.faces.extend(more);
                            }
                            None => out.push(LineWall {
                                thread: new,
                                faces: ids.collect(),
                            }),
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
