//! Gewinde an den Kopien eines Arbeitsschritts (TP 12 E5): Bohrung mit Gewinde und Schritt
//! „Gewinde“. Wie in Fusion wird das Gewinde an der Kopie neu geschnitten und behält seine
//! Gangrichtung, auch gespiegelt.

use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::thread_form::ThreadForm;
use planora_kernel::{AnalyticKernel, FaceTag, Solid, Surface};
use planora_math::{DMat4, DVec3, Frame, Tolerance};

use super::features::{Bench, Move, Stock, is_own, mark_new, moved_face};
use super::home::Home;
use super::smooth::turns_hand;
use crate::combine::piece_key;
use crate::cosmetic_thread::{depth_range, radius_at};
use crate::error::FeatureError;
use crate::hole::{HoleExtent, HoleFeature, HoleTap};
use crate::hole_build::{Drill, drill_marks, drills, drills_for, face_mark};
use crate::hole_profile::HoleZone;
use crate::hole_thread::{reach, span, thread_zone};
use crate::model::{Document, FeatureId};
use crate::modeled_thread::{form_of, thread_copy, thread_faces};

use crate::pattern::features::Compute;
use crate::refs::{FaceRef, find_face};
use crate::shell::ordered;
use crate::thread::{Picked, ThreadEnd, ThreadFeature};

/// So viel darf eine Wand an der Kopie kürzer sein als das Gewinde (mm): Gekrümmte Ränder sind nur
/// genähert.
const SLACK: f64 = 1e-3;

/// Eine Bohrung und die Tiefe, bis zu der sie am Original reicht.
type DrillAt = (Drill, Option<f64>);

/// Das Gewinde eines gewählten Schritts, wie es am Original sitzt.
pub(super) enum ThreadSource {
    Hole {
        hole: Box<HoleFeature>,
        /// Jede Bohrung mit der Tiefe, bis zu der sie am Original reicht.
        drills: Vec<DrillAt>,
    },
    Step {
        spec: Box<ThreadFeature>,
        faces: Vec<Threaded>,
    },
}

/// Eine Fläche des Schritts „Gewinde“.
pub(super) struct Threaded {
    face: FaceRef,
    /// z-Achse der Wand: Von ihr aus zählen Länge und Versatz.
    axis: DVec3,
    /// Trägt am Original nur diese Fläche ihre Marke?
    alone: bool,
    /// Rahmen und Radius der Wand am Original und die Mitten ihrer beiden Enden.
    frame: Frame,
    radius: f64,
    ends: [DVec3; 2],
}

impl Threaded {
    /// Die Wand an der Lage `moves`.
    fn wall(&self, spec: &ThreadFeature, moves: &[Move]) -> ThreadedWall {
        let there = |p: DVec3| moves.iter().fold(p, |p, m| m.matrix.transform_point3(p));
        ThreadedWall {
            frame: moved_frame(moves, &self.frame),
            radius: self.radius,
            internal: spec.internal,
            ends: self.ends.map(there),
        }
    }
}

/// Eine Wand mit dem Gewinde eines Schritts, an der Lage einer Kopie.
pub(super) struct ThreadedWall {
    frame: Frame,
    radius: f64,
    pub(super) internal: bool,
    ends: [DVec3; 2],
}

impl ThreadedWall {
    /// Genau dieselbe Wand, auch andersherum?
    pub(super) fn is_same(&self, other: &ThreadedWall, tol: &Tolerance) -> bool {
        let near = |a: DVec3, b: DVec3| a.distance(b) <= tol.linear;
        let ([a, b], [c, d]) = (self.ends, other.ends);
        (self.radius - other.radius).abs() <= tol.linear
            && (near(a, c) && near(b, d) || near(a, d) && near(b, c))
    }

    /// Hat `s` eine Fläche auf dieser Wand?
    pub(super) fn is_made_by(&self, s: &Solid, tol: &Tolerance) -> bool {
        let mut faces = s.faces.iter().map(|(_, f)| f);
        faces.any(|f| is_around(f, &self.frame, self.radius, tol))
    }
}

/// Modelliertes Gewinde einer Bohrung: ihr Rahmen und der Bereich der Gänge darin.
#[derive(Clone)]
pub(super) struct Tap {
    frame: Frame,
    form: ThreadForm,
    range: (f64, f64),
}

impl Tap {
    pub(super) fn at(&self, moves: &[Move]) -> Tap {
        Tap {
            frame: moved_frame(moves, &self.frame),
            ..self.clone()
        }
    }
}

/// Liegt die Zylinderfläche mit dem Radius `radius` um die z-Achse von `frame`?
fn is_around(f: &planora_kernel::Face, frame: &Frame, radius: f64, tol: &Tolerance) -> bool {
    let Surface::Cylinder {
        frame: own,
        radius: r,
        ..
    } = &f.surface
    else {
        return false;
    };
    let away = own.origin - frame.origin;
    (r - radius).abs() <= tol.linear
        && own.z.cross(frame.z).length() <= 1e-9
        && away.cross(frame.z).length() <= tol.linear
}

/// Tiefen von `f` ab `frame`, wenn die Fläche rund um dessen z-Achse liegt und in der Mitte
/// mindestens den Radius `least` hat.
fn open_range(
    s: &Solid,
    f: &planora_kernel::Face,
    frame: &Frame,
    least: f64,
    tol: &Tolerance,
) -> Option<(f64, f64)> {
    let (o, z) = (frame.origin, frame.z);
    let (lo, hi) = depth_range(s, std::iter::once(f), o, z)?;
    let middle = (lo + hi) / 2.0;
    let r = radius_at(&f.surface, &DMat4::IDENTITY, o, z, middle, tol.linear)?;
    (r >= least).then_some((lo, hi))
}

impl ThreadSource {
    /// Beim Schritt „Gewinde“ seine Wände an der Lage `moves`, wenn der Schritt, der sie macht,
    /// dabei ist (`own`: samt der neuen Lage).
    pub(super) fn walls(&self, moves: &[Move], own: &[Move]) -> Vec<ThreadedWall> {
        let ThreadSource::Step { spec, faces } = self else {
            return Vec::new();
        };
        let faces = faces.iter().filter(|t| is_own(own, &t.face));
        faces.map(|t| t.wall(spec, moves)).collect()
    }

    /// Die modellierten Gewinde einer Bohrung am Original, in der Reihenfolge ihrer Werkzeuge.
    pub(super) fn taps(&self, doc: &Document) -> Vec<Option<Tap>> {
        let ThreadSource::Hole { hole, drills } = self else {
            return Vec::new();
        };
        let HoleTap::Tapped {
            thread,
            modeled: true,
            ..
        } = &hole.tap
        else {
            return Vec::new();
        };
        let one = |(d, depth): &DrillAt| {
            Some(Tap {
                frame: d.frame,
                form: form_of(thread, true),
                range: span(doc, hole, d, (*depth)?).ok()??,
            })
        };
        drills.iter().map(one).collect()
    }

    /// `None`, wenn die Bohrung kein Gewinde hat.
    pub(super) fn of_hole(
        doc: &Document,
        kernel: &AnalyticKernel,
        step: FeatureId,
        h: &HoleFeature,
    ) -> Result<Option<ThreadSource>, FeatureError> {
        if thread_zone(&h.tap).is_none() {
            return Ok(None);
        }
        let at = doc.index_of(step).ok_or(FeatureError::UnknownFeature)?;
        let result = doc.features[at].result.as_ref();
        let bodies: &[Solid] = result.map_or(&[], |r| &r.bodies);
        let all = drills(doc, kernel, h, &doc.visible_at(at))?.all;
        let deep = |d: Drill| {
            let depth = reach(step, &d, bodies);
            (d, depth)
        };
        Ok(Some(ThreadSource::Hole {
            hole: Box::new(h.clone()),
            drills: all.into_iter().map(deep).collect(),
        }))
    }

    pub(super) fn of_step(
        doc: &Document,
        kernel: &AnalyticKernel,
        spec: &ThreadFeature,
    ) -> Result<ThreadSource, FeatureError> {
        let mut faces = Vec::new();
        for pick in &spec.picks {
            let Some(s) = doc.body(pick.body) else {
                continue;
            };
            for r in &pick.faces {
                let face = find_face(&[s], r, &kernel.tolerance)?.face;
                if let Some(p) = Picked::of(s, face) {
                    let frame = p.wall.frame;
                    faces.push(Threaded {
                        face: r.clone(),
                        axis: frame.z,
                        alone: s.faces_with_tag(&r.tag()).len() == 1,
                        frame,
                        radius: p.wall.radius,
                        ends: [p.lo, p.hi].map(|t| frame.origin + frame.z * t),
                    });
                }
            }
        }
        Ok(ThreadSource::Step {
            spec: Box::new(spec.clone()),
            faces,
        })
    }
}

fn moved_tag(moves: &[Move], tag: FaceTag) -> FaceTag {
    let r = FaceRef {
        origin: tag.origin,
        role: tag.role,
        hint: DVec3::ZERO,
    };
    moved_face(moves, &r).tag()
}

fn moved_dir(moves: &[Move], v: DVec3) -> DVec3 {
    moves
        .iter()
        .fold(v, |v, m| m.matrix.transform_vector3(v))
        .normalize_or_zero()
}

/// `frame` an der Kopie. z bleibt auch gespiegelt die Bohrrichtung.
pub(super) fn moved_frame(moves: &[Move], frame: &Frame) -> Frame {
    let origin = moves
        .iter()
        .fold(frame.origin, |p, m| m.matrix.transform_point3(p));
    let (x, z) = (moved_dir(moves, frame.x), moved_dir(moves, frame.z));
    Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    }
}

impl Bench<'_> {
    /// Sitzt an dieser Stelle schon dasselbe Gewinde, vom Original, einer anderen Kopie oder einem
    /// anderen Schritt? Es bleibt dann wie es ist. In Fusion gilt das für „Angepasst“; „Identisch“
    /// schneidet ein zweites hinein und zerstört es.
    pub(super) fn is_tapped(&self, tap: &Tap, changed: &[BodyKey]) -> bool {
        let tol = &self.kernel.tolerance;
        let mut grooved = false;
        let mut there: Vec<(f64, f64)> = Vec::new();
        for b in &self.bodies {
            if !Self::takes_part(b, changed) {
                continue;
            }
            for (_, f) in b.solid.faces.iter() {
                // In einer Senkung ist vom Gewinde nichts mehr da. Eine Bohrspitze ist enger.
                let least = tap.form.crest + tol.linear;
                if let Some(range) = open_range(&b.solid, f, &tap.frame, least, tol) {
                    grooved |= is_around(f, &tap.frame, tap.form.root, tol);
                    there.push(range);
                }
            }
        }
        there.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Der Grund der Nut beginnt und endet bis zu einem Gang neben dem Gewinde.
        let (mut end, goal) = tap.range;
        for (lo, hi) in there {
            if lo < end + tap.form.pitch {
                end = end.max(hi);
            }
        }
        grooved && end > goal - tap.form.pitch
    }

    /// Geht dort schon eine Bohrung mit diesem Radius durch die Ebene?
    pub(super) fn is_bored(&self, (frame, radius): &(Frame, f64), changed: &[BodyKey]) -> bool {
        let tol = &self.kernel.tolerance;
        let mut with = self.bodies.iter().filter(|b| Self::takes_part(b, changed));
        with.any(|b| {
            let faces = b.solid.faces.iter().map(|(_, f)| f);
            let walls = faces.filter(|f| is_around(f, frame, *radius, tol));
            let range = depth_range(&b.solid, walls, frame.origin, frame.z);
            range.is_some_and(|(_, hi)| hi > tol.linear)
        })
    }

    /// Setzt das Gewinde `source` des Schritts `step` an der Lage `moves` ein.
    pub(super) fn thread(
        &mut self,
        step: FeatureId,
        source: &ThreadSource,
        moves: &[Move],
        changed: &[BodyKey],
    ) -> Result<(), FeatureError> {
        match source {
            ThreadSource::Hole { hole, drills } => {
                self.thread_hole(step, hole, (drills, &source.taps(self.doc)), moves, changed)
            }
            ThreadSource::Step { spec, faces } => {
                // Der gespiegelte Rahmen einer Wand kann andersherum stehen.
                for turned in [false, true] {
                    self.thread_step(step, spec, faces, moves, changed, turned)?;
                }
                Ok(())
            }
        }
    }

    fn thread_hole(
        &mut self,
        step: FeatureId,
        h: &HoleFeature,
        (drills, taps): (&[DrillAt], &[Option<Tap>]),
        moves: &[Move],
        changed: &[BodyKey],
    ) -> Result<(), FeatureError> {
        let tol = &self.kernel.tolerance;
        // Die Schulter von „Bis“ liegt an einer angepassten Kopie woanders.
        let adjusted = moves.iter().all(|m| m.compute == Compute::Adjusted);
        let there = match &h.extent {
            HoleExtent::To { .. } if adjusted => {
                let at = self.doc.index_of(step);
                let at = at.ok_or(FeatureError::UnknownFeature)?;
                let visible = self.doc.visible_at(at);
                let home = Home::new(moves.iter().map(Move::level).collect());
                Some(drills_for(self.doc, self.kernel, h, &visible, &home)?.all)
            }
            _ => None,
        };
        for (n, (d, depth)) in drills.iter().enumerate() {
            let frame = moved_frame(moves, &d.frame);
            let tap = taps.get(n).cloned().flatten();
            if tap.is_some_and(|tap| self.is_tapped(&tap.at(moves), changed)) {
                continue;
            }
            let marks: Vec<FaceTag> = drill_marks(step, d)
                .into_iter()
                .map(|t| moved_tag(moves, t))
                .collect();
            let core = match &h.tap {
                HoleTap::Tapped { thread, .. } => Some(form_of(thread, true).crest),
                _ => None,
            };
            let exit_of = |s: &Solid| {
                let own =
                    |f: &&planora_kernel::Face| f.tag.as_ref().is_some_and(|t| marks.contains(t));
                let faces = || s.faces.iter().map(|(_, f)| f);
                let (_, mut end) = depth_range(s, faces().filter(own), frame.origin, frame.z)?;
                // Ein Stück Loch kann schon vorher da gewesen sein: Dort schneidet die Kopie nichts.
                let open = |f| open_range(s, f, &frame, core? - tol.linear, tol);
                let mut wall: Vec<_> = faces().filter_map(open).collect();
                wall.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (lo, hi) in wall {
                    if lo <= end + tol.linear {
                        end = end.max(hi);
                    }
                }
                Some(end)
            };
            let hit: Vec<(usize, f64)> = self
                .bodies
                .iter()
                .enumerate()
                .filter(|(_, b)| Self::takes_part(b, changed))
                .filter_map(|(n, b)| Some((n, exit_of(&b.solid)?)))
                .collect();
            let Some(exit) = hit.iter().map(|(_, e)| *e).max_by(f64::total_cmp) else {
                continue;
            };
            let shoulder = match &there {
                Some(all) => all
                    .iter()
                    .find(|o| o.key == d.key)
                    .and_then(|o| o.shoulder)
                    .or(d.shoulder),
                None => d.shoulder,
            };
            let reach = shoulder.unwrap_or(exit);
            let too_long = |key| Err(FeatureError::InvalidInput(key));
            // Als Flächen wächst das volle Gewinde mit der Wand der Kopie.
            let depth = depth.filter(|_| moves.iter().all(|m| m.compute != Compute::Optimized));
            let own = span(self.doc, h, d, depth.unwrap_or(reach))?;
            match &h.tap {
                // Auch an einer kürzeren Bohrung bleibt das Gewinde so lang wie am Original.
                HoleTap::Tapped { range: None, .. } => {
                    if own.is_some_and(|(_, end)| end > reach + SLACK) {
                        return too_long(tr!("pattern-error-thread-depth"));
                    }
                }
                _ => {
                    span(self.doc, h, d, reach)?;
                }
            }
            let (
                HoleTap::Tapped {
                    thread,
                    range,
                    modeled: true,
                },
                Some((start, end)),
            ) = (&h.tap, own)
            else {
                continue;
            };
            if range.is_some() && end > exit + SLACK {
                return too_long(tr!("thread-error-modeled-hole-length"));
            }
            let mut solids: Vec<&mut Solid> = self
                .bodies
                .iter_mut()
                .enumerate()
                .filter(|(n, _)| hit.iter().any(|(m, _)| m == n))
                .map(|(_, b)| &mut b.solid)
                .collect();
            let wall = moved_tag(moves, face_mark(step, d.key, HoleZone::Wall));
            let mut form = form_of(thread, true);
            form.right_handed ^= turns_hand(moves);
            let (done, fault) = thread_copy(
                &mut solids,
                &wall,
                &frame,
                (start, end),
                form,
                tol,
                self.cancel,
            )?;
            for n in &done {
                mark_new(solids[*n], step, moves);
            }
            let list = if done.is_empty() {
                &mut self.smooth.whole
            } else {
                &mut self.smooth.partial
            };
            list.extend(fault);
        }
        Ok(())
    }

    fn thread_step(
        &mut self,
        step: FeatureId,
        spec: &ThreadFeature,
        faces: &[Threaded],
        moves: &[Move],
        changed: &[BodyKey],
        turned: bool,
    ) -> Result<(), FeatureError> {
        let tol = &self.kernel.tolerance;
        // „Identisch“ lässt eine frei gebliebene Kopie wie Fusion glatt.
        let free = self.compute != Compute::Identical;
        let part = |b: &super::features::BenchBody| {
            Self::takes_part(b, changed) && (free || b.stock != Stock::Loose)
        };
        let part: Vec<usize> = (0..self.bodies.len())
            .filter(|n| part(&self.bodies[*n]))
            .collect();
        let solids: Vec<&Solid> = part.iter().map(|n| &self.bodies[*n].solid).collect();
        let mut picks: Vec<Vec<Picked>> = part.iter().map(|_| Vec::new()).collect();
        // Ohne den Schritt, der die Wand macht, hat das Gewinde an der Kopie keine: Dann geschieht
        // wie in Fusion nichts.
        for t in faces.iter().filter(|t| is_own(moves, &t.face)) {
            if self.is_kept(moves, &t.wall(spec, &[])) {
                continue;
            }
            let there = moved_face(moves, &t.face);
            let found: Vec<_> = if t.alone {
                let tag = there.tag();
                let on = |(n, s): (usize, &&Solid)| {
                    s.faces_with_tag(&tag).into_iter().map(move |f| (n, f))
                };
                solids.iter().enumerate().flat_map(on).collect()
            } else {
                let near = find_face(&solids, &there, tol);
                near.map(|f| (f.body, f.face)).into_iter().collect()
            };
            let axis = moved_dir(moves, t.axis);
            for (n, face) in found {
                let Some(p) = Picked::of(solids[n], face) else {
                    continue;
                };
                let fits = p.wall.internal == spec.internal
                    && (p.wall.frame.z.dot(axis) < 0.0) == turned
                    && !picks[n].iter().any(|o| o.face == face);
                if !fits {
                    continue;
                }
                let long = |part: &crate::thread::ThreadPart| part.offset + part.length;
                if spec
                    .part
                    .as_ref()
                    .is_some_and(|part| long(part) > p.hi - p.lo + SLACK)
                {
                    return Err(FeatureError::InvalidInput(tr!("thread-error-length")));
                }
                picks[n].push(p);
            }
        }
        let mut spec = spec.clone();
        spec.thread.right_handed ^= turns_hand(moves);
        if let Some(part) = spec.part.as_mut().filter(|_| turned) {
            part.end = match part.end {
                ThreadEnd::Low => ThreadEnd::High,
                ThreadEnd::High => ThreadEnd::Low,
            };
        }
        for (n, picks) in part.into_iter().zip(picks) {
            if picks.is_empty() {
                continue;
            }
            let pieces = thread_faces(&spec, &self.bodies[n].solid, &picks, tol, self.cancel)?;
            for (k, mut piece) in ordered(self.doc, pieces)?.into_iter().enumerate() {
                mark_new(&mut piece, step, moves);
                if k == 0 {
                    self.bodies[n].solid = piece;
                    self.bodies[n].touched = true;
                } else {
                    let key = piece_key(self.id, self.bodies[n].key, k, &self.keys());
                    let of = self.bodies[n].of;
                    self.add(piece, key, Stock::Loose, of);
                }
            }
        }
        Ok(())
    }
}
