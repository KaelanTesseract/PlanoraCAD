//! Modellierte Gewinde (TP 11 Etappe 3, Entwurf §9.1): Die Schritte „Gewinde“ und „Bohrung“ setzen
//! an ihren glatten Wänden die Gänge des Kernels ein ([`planora_kernel::thread_form`]).

use planora_i18n::tr;
use planora_kernel::thread_form::{
    ThreadCut, ThreadForm, ThreadFormError, insert_thread, whole_wall,
};
use planora_kernel::{Face, FaceTag, Id, Solid};
use planora_math::{Frame, Tolerance};
use std::cell::RefCell;
use std::sync::atomic::AtomicBool;

use crate::compute::Computed;
use crate::error::FeatureError;
use crate::face_edit;
use crate::hole::{HoleFeature, HoleTap, ThreadSpec};
use crate::hole_build::{Drills, face_mark};
use crate::hole_profile::HoleZone;
use crate::hole_thread::{reach, span};
use crate::model::{Document, FeatureId};
use crate::thread::{Cylinder, Picked, ThreadFeature, ThreadMark, own_range, resize};
use crate::thread_library::ThreadStandard;

/// Umriss des Gewindes für den Kernel. Außen liegt die Spitze am Außen-, innen am Kerndurchmesser.
pub(crate) fn form_of(spec: &ThreadSpec, internal: bool) -> ThreadForm {
    let d = &spec.dims;
    let (crest, root) = if internal {
        (d.minor, d.major)
    } else {
        (d.major, d.minor)
    };
    let flank_angle: f64 = match spec.standard {
        ThreadStandard::PipeParallel => 55.0,
        _ => 60.0,
    };
    ThreadForm {
        crest: crest / 2.0,
        root: root / 2.0,
        flank: d.pitch_diameter / 2.0,
        pitch: d.pitch,
        half_angle: (flank_angle / 2.0).to_radians(),
        right_handed: spec.right_handed,
    }
}

/// Der Grund des Kernels, dazu die Abhilfe.
fn reason(e: &ThreadFormError) -> String {
    let cause = e.to_string();
    match e {
        ThreadFormError::Dimensions => tr!("thread-error-modeled-dimensions", cause = cause),
        ThreadFormError::TooManyTurns => tr!("thread-error-modeled-turns", cause = cause),
        ThreadFormError::TooShort => tr!("thread-error-modeled-short", cause = cause),
        ThreadFormError::Wall => tr!("thread-error-modeled-wall", cause = cause),
        ThreadFormError::Neighbour => tr!("thread-error-modeled-neighbour", cause = cause),
        ThreadFormError::Protrusion => tr!("thread-error-modeled-protrusion", cause = cause),
        ThreadFormError::Smooth => tr!("thread-error-modeled-smooth", cause = cause),
        // Der Kernel nennt die Abhilfe selbst, wo es eine gibt.
        ThreadFormError::Trim(_) | ThreadFormError::Cancelled => cause,
    }
}

fn refused(e: ThreadFormError) -> FeatureError {
    match e {
        ThreadFormError::Cancelled => FeatureError::Cancelled,
        e => FeatureError::InvalidInput(reason(&e)),
    }
}

/// Bereich `(a, b)` entlang der z-Achse von `from`, gemessen in `to` (parallele Achsen).
fn moved((a, b): (f64, f64), from: &Frame, to: &Frame) -> (f64, f64) {
    let depth = |x: f64| (from.origin + from.z * x - to.origin).dot(to.z);
    let (a, b) = (depth(a), depth(b));
    (a.min(b), a.max(b))
}

/// Eine glatte Wand mit allen Stücken, die der Kernel zusammen schneidet: gleicher Zylinder, gleiche
/// Seite, Höhen, die sich überschneiden (Arme beiderseits eines Schlitzes).
struct Wall {
    pieces: Vec<Picked>,
    /// Tiefen ihrer Enden im Rahmen des ersten Stücks.
    lo: f64,
    hi: f64,
}

impl Wall {
    fn of(s: &Solid, face: Id<Face>, tol: &Tolerance) -> Option<Wall> {
        let whole = whole_wall(s, face, tol)?;
        let pieces = whole.pieces.into_iter();
        Some(Wall {
            pieces: pieces.filter_map(|f| Picked::of(s, f)).collect(),
            lo: whole.low,
            hi: whole.high,
        })
    }

    fn cylinder(&self) -> &Cylinder {
        &self.pieces[0].wall
    }

    fn frame(&self) -> &Frame {
        &self.cylinder().frame
    }

    fn overlaps(&self, p: &Picked, tol: &Tolerance) -> bool {
        let (lo, hi) = moved((p.lo, p.hi), &p.wall.frame, self.frame());
        hi.min(self.hi) - lo.max(self.lo) > tol.linear
    }

    fn has(&self, face: Id<Face>) -> bool {
        self.pieces.iter().any(|p| p.face == face)
    }

    /// Dieselbe Wand im geänderten Körper `after`, wo sie den Radius `radius` hat. Achse, Seite und
    /// Höhe legen sie fest; ihre Marke können auch andere Wände tragen.
    fn again(&self, after: &Solid, radius: f64, tol: &Tolerance) -> Option<Wall> {
        let (face, _) = after.faces.iter().find(|(id, _)| {
            Picked::of(after, *id).is_some_and(|p| {
                self.cylinder().same_wall(&p.wall, radius, tol) && self.overlaps(&p, tol)
            })
        })?;
        Wall::of(after, face, tol)
    }

    /// Setzt das Gewinde `form` ein; `range` zählt im Rahmen dieser Wand und liegt auf ihr.
    fn cut(
        &self,
        s: &Solid,
        form: ThreadForm,
        range: (f64, f64),
        tol: &Tolerance,
        cancel: Option<&AtomicBool>,
    ) -> Result<Solid, ThreadFormError> {
        let cut = ThreadCut {
            form,
            start: range.0 - self.lo,
            end: range.1 - self.lo,
        };
        insert_thread(s, self.pieces[0].face, &cut, tol, cancel)
    }

    /// Marken ihrer Flächen, jede einmal.
    fn tags(&self, s: &Solid) -> Vec<FaceTag> {
        let mut out: Vec<FaceTag> = Vec::new();
        for tag in self
            .pieces
            .iter()
            .filter_map(|p| s.faces[p.face].tag.as_ref())
        {
            if !out.contains(tag) {
                out.push(tag.clone());
            }
        }
        out
    }
}

/// Ein Gewinde des Schritts am Körper vor dem Schritt: gewählte Flächen einer Wand oder
/// aneinanderstoßender Wände. Tiefen im Rahmen der ersten gewählten Fläche.
struct Job {
    frame: Frame,
    walls: Vec<Wall>,
    lo: f64,
    hi: f64,
    /// Bereich der gewählten Flächen.
    picked: (f64, f64),
}

impl Job {
    fn new(s: &Solid, p: &Picked, tol: &Tolerance) -> Option<Job> {
        let wall = Wall::of(s, p.face, tol)?;
        Some(Job {
            frame: *wall.frame(),
            lo: wall.lo,
            hi: wall.hi,
            walls: vec![wall],
            picked: (p.lo, p.hi),
        })
    }

    /// Dieselbe Wand, oder eine auf derselben Achse, die an diese stößt?
    fn touches(&self, other: &Job, tol: &Tolerance) -> bool {
        let (a, b) = (self.walls[0].cylinder(), other.walls[0].cylinder());
        let (lo, hi) = moved((other.lo, other.hi), &other.frame, &self.frame);
        a.internal == b.internal
            && a.same_axis(b, tol)
            && lo.max(self.lo) <= hi.min(self.hi) + tol.linear
    }

    fn join(mut self, other: Job) -> Job {
        let here = |range| moved(range, &other.frame, &self.frame);
        let (lo, hi) = here((other.lo, other.hi));
        let (a, b) = here(other.picked);
        (self.lo, self.hi) = (self.lo.min(lo), self.hi.max(hi));
        self.picked = (self.picked.0.min(a), self.picked.1.max(b));
        for w in other.walls {
            if !self.walls.iter().any(|own| own.has(w.pieces[0].face)) {
                self.walls.push(w);
            }
        }
        self
    }

    /// Nimmt der Kernel die Wand, wie sie ist? Bis zur Gewindetiefe darf sie überstehen: Nur so gehen
    /// gerundete Kanten einer Nut. Sonst kommt sie vorher auf Maß.
    fn fits(&self, form: &ThreadForm, tol: &Tolerance) -> bool {
        let [wall] = &self.walls[..] else {
            return false;
        };
        let c = wall.cylinder();
        form.takes_wall(c.radius, c.internal, tol)
    }

    /// Bereich des Gewindes auf der Wand `now` von `after` in ihrem Rahmen. Ein Ende am Ende der
    /// alten Wand wandert mit ihr, jedes andere bleibt auf seiner Höhe.
    fn range_on(
        &self,
        spec: &ThreadFeature,
        before: &Solid,
        after: &Solid,
        now: &Wall,
        tol: &Tolerance,
    ) -> Option<(f64, f64)> {
        let faces: Vec<Id<Face>> = now.pieces.iter().map(|p| p.face).collect();
        let (lo, hi) = self
            .walls
            .iter()
            .flat_map(|w| &w.pieces)
            .filter_map(|p| {
                let own = own_range(before, p, after, &faces, tol)?;
                Some(moved(own, &p.wall.frame, &self.frame))
            })
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let (start, end) = spec.range(self.picked.0, self.picked.1, true);
        let start = if start <= self.lo + tol.linear {
            lo
        } else {
            start.max(lo)
        };
        let end = if end >= self.hi - tol.linear {
            hi
        } else {
            end.min(hi)
        };
        Some(moved((start, end), &self.frame, now.frame()))
    }
}

fn jobs(s: &Solid, picks: &[Picked], tol: &Tolerance) -> Vec<Job> {
    let mut out: Vec<Job> = Vec::new();
    for p in picks {
        let Some(mut job) = Job::new(s, p, tol) else {
            continue;
        };
        while let Some(i) = out.iter().position(|j| j.touches(&job, tol)) {
            job = out.remove(i).join(job);
        }
        out.push(job);
    }
    out
}

/// Ein eingesetztes Gewinde: Nummer der Auswahl, Wand davor und Bereich in ihrem Rahmen.
struct Made {
    source: usize,
    wall: Wall,
    range: (f64, f64),
}

/// Was für jedes Einsetzen eines Schritts gleich ist.
struct Setting<'a> {
    spec: &'a ThreadFeature,
    form: ThreadForm,
    /// Körper vor dem Schritt.
    before: &'a Solid,
    tol: &'a Tolerance,
    cancel: Option<&'a AtomicBool>,
}

/// Wand vor dem Gewinde und sein Bereich in ihrem Rahmen.
type Threaded = (Wall, (f64, f64));

impl Setting<'_> {
    /// Setzt `job` in `piece` ein. Kommt eine Wand mit kleinem Überstand dabei nicht zurecht, etwa
    /// weil sie auf Maß mit ihrem Nachbarn verschmilzt, kommt sie erst auf Maß und dann noch einmal
    /// dran. In dieser Reihenfolge, denn gerundete Kanten einer Nut brauchen den Überstand.
    fn insert(
        &self,
        job: &Job,
        piece: Solid,
    ) -> Result<Vec<(Solid, Option<Threaded>)>, FeatureError> {
        let size = self.spec.radius();
        let fits = job.fits(&self.form, self.tol);
        let radius = if fits {
            job.walls[0].cylinder().radius
        } else {
            size
        };
        // Hat das Gewinde davor den ganzen Umriss auf Maß gebracht, etwa am Langbolzen, steht auch diese
        // Wand schon dort.
        let found = match self.insert_at(job, &piece, radius) {
            Ok(None) if fits => self.insert_at(job, &piece, size),
            found => found,
        };
        let first = match found {
            Ok(Some((solid, thread))) => return Ok(vec![(solid, Some(thread))]),
            Ok(None) => return Ok(vec![(piece, None)]),
            Err(e @ ThreadFormError::Trim(_)) if fits => e,
            Err(e) => return Err(refused(e)),
        };
        let Some(wall) = job.walls[0].again(&piece, radius, self.tol) else {
            return Err(refused(first));
        };
        let sized = match resize(&piece, &wall.pieces, size, self.tol, self.cancel) {
            Ok(sized) => sized,
            Err(FeatureError::Cancelled) => return Err(FeatureError::Cancelled),
            Err(_) => return Err(refused(first)),
        };
        let mut out = Vec::with_capacity(sized.len());
        for solid in sized {
            match self.insert_at(job, &solid, size) {
                Ok(Some((solid, thread))) => out.push((solid, Some(thread))),
                Ok(None) => out.push((solid, None)),
                Err(ThreadFormError::Cancelled) => return Err(FeatureError::Cancelled),
                Err(_) => return Err(refused(first)),
            }
        }
        Ok(out)
    }

    /// `None`, wenn `piece` keine Wand von `job` mit dem Radius `radius` hat.
    fn insert_at(
        &self,
        job: &Job,
        piece: &Solid,
        radius: f64,
    ) -> Result<Option<(Solid, Threaded)>, ThreadFormError> {
        let tol = self.tol;
        let mut walls = job.walls.iter().filter_map(|w| w.again(piece, radius, tol));
        let Some(now) = walls.next() else {
            return Ok(None);
        };
        // Zwei Gewinde Stirn an Stirn ließen nur eine Haut ohne Dicke zwischen sich.
        if walls.any(|w| !now.has(w.pieces[0].face)) {
            return Err(ThreadFormError::Neighbour);
        }
        let Some(range) = job.range_on(self.spec, self.before, piece, &now, tol) else {
            return Ok(None);
        };
        let solid = now.cut(piece, self.form, range, tol, self.cancel)?;
        Ok(Some((solid, (now, range))))
    }
}

/// Setzt die Gewinde des Schritts `spec` an den Flächen `picks` von `s` ein: die Stücke des Körpers
/// und jede Gewindewand mit ihrem Bereich.
#[allow(clippy::type_complexity)]
fn threaded(
    spec: &ThreadFeature,
    s: &Solid,
    picks: &[Picked],
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<(Vec<Solid>, Vec<(Wall, (f64, f64))>), FeatureError> {
    let form = form_of(&spec.thread, spec.internal);
    let jobs = jobs(s, picks, tol);
    let unfit = jobs.iter().filter(|j| !j.fits(&form, tol));
    let faces: Vec<Id<Face>> = unfit
        .flat_map(|j| j.walls.iter().flat_map(|w| &w.pieces))
        .map(|p| p.face)
        .collect();
    let unfit: Vec<Picked> = faces.iter().filter_map(|f| Picked::of(s, *f)).collect();
    let mut pieces = resize(s, &unfit, spec.radius(), tol, cancel)?;
    let set = Setting {
        spec,
        form,
        before: s,
        tol,
        cancel,
    };
    let mut made = Vec::new();
    for job in &jobs {
        let mut found = false;
        let mut next = Vec::with_capacity(pieces.len());
        for piece in pieces {
            for (solid, thread) in set.insert(job, piece)? {
                next.push(solid);
                found |= thread.is_some();
                made.extend(thread);
            }
        }
        pieces = next;
        if !found {
            return Err(FeatureError::InvalidInput(tr!("thread-error-face")));
        }
    }
    Ok((pieces, made))
}

/// Die Stücke von `s`, nachdem die Flächen `picks` das Gewinde `spec` bekommen haben, modelliert
/// oder nur auf Maß gebracht (für die Kopien einer Anordnung).
pub(crate) fn thread_faces(
    spec: &ThreadFeature,
    s: &Solid,
    picks: &[Picked],
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FeatureError> {
    if spec.modeled {
        return Ok(threaded(spec, s, picks, tol, cancel)?.0);
    }
    resize(s, picks, spec.radius(), tol, cancel)
}

/// Schritt „Gewinde“ mit modellierten Gängen. `before` sind Körper und Flächen je Auswahl.
pub(crate) fn compute(
    doc: &Document,
    id: FeatureId,
    spec: &ThreadFeature,
    before: &[(&Solid, Vec<Picked>)],
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let made: RefCell<Vec<Made>> = RefCell::default();
    let (mut computed, sources) = face_edit::rebuild(doc, id, &spec.picks, |i| {
        let (s, picks) = &before[i];
        let (pieces, new) = threaded(spec, s, picks, tol, cancel)?;
        let new = new.into_iter().map(|(wall, range)| Made {
            source: i,
            wall,
            range,
        });
        made.borrow_mut().extend(new);
        Ok(pieces)
    })?;
    // Sie tragen keine Linie, verdecken aber die eines früheren kosmetischen Gewindes.
    for m in made.into_inner() {
        for (body, piece) in computed.bodies.iter().enumerate() {
            if sources[body] != m.source {
                continue;
            }
            let Some(now) = m.wall.again(piece, spec.radius(), tol) else {
                continue;
            };
            for tag in now.tags(piece) {
                computed.threads.push(ThreadMark {
                    body,
                    tag,
                    frame: *m.wall.frame(),
                    start: m.range.0,
                    end: m.range.1,
                });
            }
        }
    }
    Ok(computed)
}

/// Nummer des Körpers, Wand darin und ein Bereich auf ihr.
type WallAt = (usize, Wall, (f64, f64));

/// Die Wände mit der Marke `mark` in den Körpern `bodies`, ihre Tiefen im Rahmen `frame`.
fn walls_at<'s>(
    bodies: impl Iterator<Item = &'s Solid>,
    mark: &FaceTag,
    frame: &Frame,
    tol: &Tolerance,
) -> Vec<WallAt> {
    let mut walls: Vec<WallAt> = Vec::new();
    for (body, s) in bodies.enumerate() {
        for face in s.faces_with_tag(mark) {
            if walls.iter().any(|(b, w, _)| *b == body && w.has(face)) {
                continue;
            }
            if let Some(w) = Wall::of(s, face, tol) {
                let along = moved((w.lo, w.hi), w.frame(), frame);
                walls.push((body, w, along));
            }
        }
    }
    walls
}

/// Der Teil des Bereichs `(start, end)` aus `frame` auf jeder Wand, in ihrem Rahmen.
fn on_walls(
    walls: Vec<WallAt>,
    frame: &Frame,
    (start, end): (f64, f64),
    tol: &Tolerance,
) -> Vec<WallAt> {
    let on = |(body, wall, (lo, hi)): WallAt| {
        let (a, b) = (lo.max(start), hi.min(end));
        let range = moved((a, b), frame, wall.frame());
        (b - a > tol.linear).then_some((body, wall, range))
    };
    walls.into_iter().filter_map(on).collect()
}

/// Schneidet das Gewinde an der Wand in `s`; der innere Fehler lässt `s`, wie es ist.
fn cut_wall(
    s: &mut Solid,
    (_, wall, range): &WallAt,
    form: ThreadForm,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Result<(), ThreadFormError>, FeatureError> {
    let Some(now) = wall.again(s, form.crest, tol) else {
        return Ok(Err(ThreadFormError::Wall));
    };
    let range = moved(*range, wall.frame(), now.frame());
    match now.cut(s, form, range, tol, cancel) {
        Ok(threaded) => {
            *s = threaded;
            Ok(Ok(()))
        }
        Err(ThreadFormError::Cancelled) => Err(FeatureError::Cancelled),
        Err(e) => Ok(Err(e)),
    }
}

/// Schneidet das Gewinde der Kopie einer Bohrung: an den Wänden mit der Marke `mark` im Bereich
/// `range` ab `frame`. Liefert die Körper mit Gewinde und, wo es nicht ging, den ersten Grund.
pub(crate) fn thread_copy(
    bodies: &mut [&mut Solid],
    mark: &FaceTag,
    frame: &Frame,
    range: (f64, f64),
    form: ThreadForm,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<(Vec<usize>, Option<String>), FeatureError> {
    let walls = walls_at(bodies.iter().map(|s| &**s), mark, frame, tol);
    let walls = on_walls(walls, frame, range, tol);
    let mut fault = walls.is_empty().then_some(ThreadFormError::TooShort);
    let mut done = Vec::new();
    for w in walls {
        match cut_wall(bodies[w.0], &w, form, tol, cancel)? {
            Ok(()) => done.push(w.0),
            Err(e) => fault = fault.or(Some(e)),
        }
    }
    Ok((done, fault.as_ref().map(reason)))
}

/// Setzt die Gewinde der Bohrung `h` in die gebohrten Körper `bodies` ein. Scheitern nur einige, ganz
/// oder an einem Teil ihrer Wand, sind das Warnungen mit ihrer Zahl; dort bleibt die Wand glatt.
pub(crate) fn thread_holes(
    doc: &Document,
    id: FeatureId,
    h: &HoleFeature,
    drills: &Drills,
    bodies: &mut [Solid],
    cancel: Option<&AtomicBool>,
) -> Result<Vec<String>, FeatureError> {
    let HoleTap::Tapped {
        thread,
        range,
        modeled: true,
    } = &h.tap
    else {
        return Ok(vec![]);
    };
    let tol = &doc.kernel.tolerance;
    let form = form_of(thread, true);
    // Erst alle Wände suchen: Danach zählen auch die Gänge zu den Flächen der Bohrung.
    let mut plan: Vec<Vec<WallAt>> = Vec::new();
    for d in &drills.all {
        let Some(depth) = reach(id, d, bodies) else {
            continue;
        };
        let mark = face_mark(id, d.key, HoleZone::Wall);
        let walls = walls_at(bodies.iter(), &mark, &d.frame, tol);
        let (start, end) = span(doc, h, d, depth)?.unwrap_or_default();
        let past = |(.., (_, hi)): &WallAt| end > hi + tol.linear;
        if range.is_some() && !walls.is_empty() && walls.iter().all(past) {
            let text = tr!("thread-error-modeled-hole-length");
            return Err(FeatureError::InvalidInput(text));
        }
        plan.push(on_walls(walls, &d.frame, (start, end), tol));
    }
    let mut any = false;
    let (mut whole, mut partial) = (Vec::new(), Vec::new());
    for walls in plan {
        let mut made = false;
        // Eine Senkung kann die ganze Wand genommen haben.
        let mut fault = walls.is_empty().then_some(ThreadFormError::TooShort);
        for w in walls {
            let s = &mut bodies[w.0];
            match cut_wall(s, &w, form, tol, cancel)? {
                Ok(()) => {
                    s.assign_origin(id.0);
                    made = true;
                }
                Err(e) => fault = fault.or(Some(e)),
            }
        }
        any |= made;
        if made { &mut partial } else { &mut whole }.extend(fault);
    }
    if let (Some(first), false) = (whole.first(), any) {
        return Err(FeatureError::InvalidInput(reason(first)));
    }
    let whole = whole.first().map(|first| {
        let cause = reason(first);
        tr!("hole-warning-modeled", n = whole.len(), cause = cause)
    });
    let partial = partial.first().map(|first| {
        let cause = reason(first);
        tr!(
            "hole-warning-modeled-partial",
            n = partial.len(),
            cause = cause
        )
    });
    Ok(whole.into_iter().chain(partial).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extrude_options::Participants;
    use crate::hole::{HoleExtent, HolePlacement, HolePoint};
    use crate::hole_profile::HoleShape;
    use crate::model::{BodyRef, FeatureKind, FeatureStatus};
    use crate::planes::PlaneBase;
    use crate::refs::FaceRef;
    use crate::thread_library::ThreadLibrary;
    use crate::{FacePick, StandardPlane};
    use planora_math::{DVec2, DVec3};

    fn m10(internal: bool) -> ThreadSpec {
        let class = if internal { "6H" } else { "6g" };
        let (library, standard) = (ThreadLibrary::default(), ThreadStandard::IsoMetric);
        ThreadSpec::from_library(&library, standard, "M10x1.5", class, internal, true).unwrap()
    }

    fn threaded_bolt() -> (Document, FeatureId) {
        let mut d = Document::new();
        let bolt = FeatureKind::Cylinder {
            radius: 5.0,
            height: 10.0,
            origin: DVec3::ZERO,
        };
        let feature = d.add_feature("Bolzen", bolt).unwrap();
        let body = BodyRef { feature, index: 0 };
        let s = d.body(body).unwrap();
        let (wall, _) = s
            .faces
            .iter()
            .find(|(_, f)| Cylinder::of(f).is_some())
            .unwrap();
        let faces = vec![FaceRef::from_face(s, wall, &Tolerance::default()).unwrap()];
        let thread = ThreadFeature {
            picks: vec![FacePick { body, faces }],
            thread: m10(false),
            internal: false,
            part: None,
            modeled: true,
        };
        let kind = FeatureKind::Thread(Box::new(thread));
        let id = d.add_feature("Gewinde", kind).unwrap();
        (d, id)
    }

    fn tapped_block() -> (Document, FeatureId) {
        let mut d = Document::new();
        let block = FeatureKind::Box {
            size: DVec3::splat(20.0),
            origin: DVec3::new(-10.0, -10.0, -20.0),
        };
        d.add_feature("Quader", block).unwrap();
        let hole = HoleFeature {
            placement: HolePlacement::AtPoint {
                plane: PlaneBase::Standard(StandardPlane::XY),
                point: HolePoint::Free(DVec2::ZERO),
                edges: vec![],
            },
            shape: HoleShape::Simple,
            tap: HoleTap::Tapped {
                thread: m10(true),
                range: None,
                modeled: true,
            },
            diameter: 8.0,
            tip_angle: None,
            extent: HoleExtent::Distance(12.0),
            flip: false,
            participants: Participants::Auto,
            kept: Vec::new(),
        };
        let id = d
            .add_feature("Bohrung", FeatureKind::Hole(Box::new(hole)))
            .unwrap();
        (d, id)
    }

    /// Ein Abbruch beim Einsetzen ist kein Fehler des Gewindes und wird nicht gemerkt.
    #[test]
    fn cancelling_is_no_failure() {
        for (mut d, id) in [threaded_bolt(), tapped_block()] {
            let idx = d.features.iter().position(|f| f.id == id).unwrap();
            assert_eq!(d.features[idx].status, FeatureStatus::Ok);
            d.features[idx].result = None;
            let report = d.recompute_cancellable(Some(&AtomicBool::new(true)));
            assert_eq!(report.cancelled, vec![id]);
            assert!(d.features[idx].failed.is_none());
            assert!(d.recompute().cancelled.is_empty());
            assert_eq!(d.features[idx].status, FeatureStatus::Ok);
        }
    }

    #[test]
    fn pipe_threads_are_steeper_than_metric_ones() {
        let degrees = |f: ThreadForm| f.half_angle.to_degrees();
        let mut spec = m10(false);
        assert!((degrees(form_of(&spec, false)) - 30.0).abs() < 1e-12);
        spec.standard = ThreadStandard::Custom;
        assert!((degrees(form_of(&spec, false)) - 30.0).abs() < 1e-12);
        spec.standard = ThreadStandard::PipeParallel;
        assert!((degrees(form_of(&spec, false)) - 27.5).abs() < 1e-12);
        let (outer, inner) = (form_of(&spec, false), form_of(&spec, true));
        assert_eq!((outer.crest, outer.root), (inner.root, inner.crest));
    }
}
