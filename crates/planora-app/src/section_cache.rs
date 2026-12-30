//! Genaue Schnittkonturen des aktiven Querschnitts (10c), im Hintergrund gerechnet.
//!
//! Die Ansicht schneidet und füllt beim Ziehen allein auf der Grafikkarte; der Kernel rechnet erst,
//! wenn der Schnitt ruht: sofort nach dem Loslassen eines Griffs, beim Einblenden und nach jeder
//! Änderung der Körper (Modell, Marker, Sichtbarkeit), nach einer Feldänderung erst nach
//! [`SECTION_DEBOUNCE`]. Während des Ziehens startet nie ein Auftrag; laufende werden verworfen.
//!
//! Je Schlüssel läuft ein [`Job`]; darin nehmen höchstens [`section_workers`] Arbeiter die
//! geschnittenen Körper (sichtbare B-rep-Körper, deren Hüllquader die Ebene trifft; Netzkörper nie)
//! aus einer gemeinsamen Warteschlange und rechnen auf Kopien. Die Grenze gilt für alle Aufträge
//! eines Caches zusammen: Ein verworfener Auftrag endet an der nächsten Prüfstelle des Kernels
//! (zwischen den Flächen) und hält bis dahin seinen Platz. Das Ergebnis gilt nur für den
//! Schlüssel, für den es gerechnet wurde (Ebene, Stand der Körperliste, Marker, geschnittene
//! Körper); ein veraltetes wird verworfen. Es liegt mit seinen Linienzügen und Ringen im
//! App-Zustand, nie im Dokument.

use crate::jobs::{Job, Poll};
use crate::state::{AppState, BodyKind};
use planora_exchange::Progress;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_measure::{ContourError, SectionContour, section_contour_partial};
use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Wartezeit nach einer Feldänderung, bevor die Konturen gerechnet werden.
pub const SECTION_DEBOUNCE: Duration = Duration::from_millis(150);

/// Sehnenabstand der Linienzüge (Zeichnen und Kantenwahl) als Bruchteil der Diagonale des Körpers.
const PATH_CHORD: f64 = 5e-4;

/// Kontur eines Körpers.
#[derive(Clone, Debug)]
pub enum BodyContour {
    Exact(Arc<SectionContour>),
    /// Kontur ohne die Flächen, die der Kern nicht schneiden kann (Freiform): geschlossene
    /// Schleifen sind Regionen, der Rest nur Kanten. `missing` = Zahl dieser Flächen.
    Partial {
        contour: Arc<SectionContour>,
        missing: usize,
    },
    /// Der Kernel kann aus den Stücken keine Kontur bilden (Rechenlücke) oder der Arbeiter ging
    /// verloren; die Füllung der Grafikkarte bleibt, nur die Kontur fehlt.
    Failed,
}

impl BodyContour {
    /// Die genaue oder Teilkontur; `None` bei [`BodyContour::Failed`].
    pub fn contour(&self) -> Option<&Arc<SectionContour>> {
        match self {
            BodyContour::Exact(c) | BodyContour::Partial { contour: c, .. } => Some(c),
            BodyContour::Failed => None,
        }
    }
}

/// Arbeiter je Auftrag: verfügbare Kerne − 1, mindestens 1, höchstens 4. Zugleich die Zahl der
/// Körper, die ein Cache über alle Aufträge höchstens gleichzeitig rechnet.
pub fn section_workers() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get().saturating_sub(1))
        .clamp(1, 4)
}

/// Konturen aller geschnittenen Körper; Schlüssel ist der Index in `state.bodies`.
#[derive(Clone, Debug)]
pub struct SectionResult {
    pub frame: Frame,
    pub bodies: BTreeMap<usize, BodyContour>,
}

/// Wofür ein Ergebnis gilt.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    origin: [u64; 3],
    normal: [u64; 3],
    revision: u64,
    marker: usize,
    /// Geschnittene Körper (Index in `state.bodies`), aufsteigend.
    bodies: Vec<usize>,
}

impl Key {
    /// Gleiche Körper, nur die Ebene ist anders (eine Feldänderung): entprellt.
    fn same_bodies(&self, other: &Key) -> bool {
        self.revision == other.revision
            && self.marker == other.marker
            && self.bodies == other.bodies
    }
}

/// Linienzüge der Kontur eines Körpers, einmal im Arbeiter gerechnet.
#[derive(Default)]
struct Lines {
    /// Je Kante von `SectionContour::edges` ein Linienzug.
    paths: Vec<Vec<DVec3>>,
    /// Je Region von `SectionContour::regions` ihre Ringe in Ebenenkoordinaten.
    rings: Vec<Vec<Vec<DVec2>>>,
}

/// Ergebnis eines Auftrags je Körper; `None` = abgebrochen.
type JobOutput = Option<BTreeMap<usize, (BodyContour, Lines)>>;

struct Running {
    key: Key,
    frame: Frame,
    job: Job<JobOutput>,
}

struct Done {
    key: Key,
    result: SectionResult,
    /// Alle Linienzüge, zum Zeichnen.
    paths: Vec<Vec<DVec3>>,
    lines: BTreeMap<usize, Lines>,
}

/// Rechenplätze aller Aufträge eines Caches.
#[derive(Default)]
struct Slots {
    busy: Mutex<u32>,
    free: Condvar,
}

/// Ein belegter Rechenplatz; wird beim Fallenlassen frei.
struct Slot<'a>(&'a Slots);

impl Slots {
    /// Wartet auf einen Platz, solange weniger als `limit` belegt sind; `None`, sobald `cancelled`.
    /// `peak` hält die höchste Belegung fest.
    fn take(&self, limit: u32, peak: &AtomicU32, cancelled: impl Fn() -> bool) -> Option<Slot<'_>> {
        let mut busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if cancelled() {
                return None;
            }
            if *busy < limit {
                break;
            }
            busy = self
                .free
                .wait_timeout(busy, Duration::from_millis(2))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *busy += 1;
        peak.fetch_max(*busy, Ordering::SeqCst);
        Some(Slot(self))
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.free.notify_all();
    }
}

#[derive(Default)]
pub struct SectionCache {
    /// Zahl der gestarteten Körperrechnungen (für Tests).
    pub started: u32,
    /// Nur für Tests: so lange wartet jede Körperrechnung (abbrechbar) auf ihrem Platz, bevor sie
    /// rechnet.
    pub delay: Duration,
    /// Zahl der zu Ende gerechneten Körper, auch nach dem Verwerfen des Caches (für Tests).
    pub computed: Arc<AtomicU32>,
    /// Höchste Zahl gleichzeitig rechnender Körper über alle Aufträge (für Tests).
    pub peak: Arc<AtomicU32>,
    /// Nur für Tests: Die Rechnung dieses Körpers (Index in `state.bodies`) bricht mit einer Panik ab.
    #[doc(hidden)]
    pub panic_body: Option<usize>,
    /// Gemeinsame Rechenplätze aller Aufträge (höchstens [`section_workers`] belegt).
    slots: Arc<Slots>,
    /// Gewünschter Schlüssel des letzten Bilds.
    want: Option<Key>,
    /// Im letzten Bild wurde gezogen.
    dragging: bool,
    /// Ab wann der gewünschte Schlüssel gerechnet werden darf.
    due: Option<Instant>,
    running: Option<Running>,
    done: Option<Done>,
}

impl std::fmt::Debug for SectionCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SectionCache")
            .field("started", &self.started)
            .field("running", &self.running.is_some())
            .field("done", &self.done.is_some())
            .finish()
    }
}

/// Trifft der Hüllquader `(lo, hi)` die Ebene `frame` (mit Toleranz)?
fn bounds_meet(frame: &Frame, (lo, hi): (DVec3, DVec3), tol: f64) -> bool {
    let (mut below, mut above) = (f64::MAX, f64::MIN);
    for k in 0..8 {
        let c = DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let d = frame.z.dot(c - frame.origin);
        below = below.min(d);
        above = above.max(d);
    }
    below <= tol && above >= -tol
}

fn bits(v: DVec3) -> [u64; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

/// Schlüssel des gewünschten Schnitts am Stand von `state`.
fn key_of(state: &AppState, want: &Frame) -> Key {
    let tol = state.kernel.tolerance.linear;
    let bodies = state
        .bodies
        .iter()
        .enumerate()
        .filter(|(j, b)| {
            b.kind != BodyKind::Mesh
                && !state.is_body_hidden(*j)
                && bounds_meet(want, b.bounds, tol)
        })
        .map(|(j, _)| j)
        .collect();
    Key {
        origin: bits(want.origin),
        normal: bits(want.z),
        revision: state.bodies_revision,
        marker: state.document.marker(),
        bodies,
    }
}

/// Kontur eines Körpers und ihre Linienzüge; `None` = abgebrochen (`cancel`).
fn compute(
    solid: &Solid,
    bounds: (DVec3, DVec3),
    frame: &Frame,
    tol: &Tolerance,
    cancel: &AtomicBool,
) -> Option<(BodyContour, Lines)> {
    let (contour, missing) = match section_contour_partial(solid, frame, tol, Some(cancel)) {
        Ok(p) => (p.contour, p.missing.len()),
        Err(ContourError::Cancelled) => return None,
        Err(_) => return Some((BodyContour::Failed, Lines::default())),
    };
    let sehne = ((bounds.1 - bounds.0).length() * PATH_CHORD).max(tol.linear);
    let lines = Lines {
        paths: contour.edge_paths(sehne),
        rings: contour
            .regions
            .iter()
            .map(|r| r.rings(&contour.frame, tol))
            .collect(),
    };
    let contour = Arc::new(contour);
    Some((
        if missing == 0 {
            BodyContour::Exact(contour)
        } else {
            BodyContour::Partial { contour, missing }
        },
        lines,
    ))
}

/// Ein Auftrag: alle Körper eines Schlüssels.
struct Work {
    /// Index in `state.bodies`, Kopie des Körpers, Hüllquader.
    bodies: Vec<(usize, Arc<Solid>, (DVec3, DVec3))>,
    frame: Frame,
    tol: Tolerance,
    delay: Duration,
    computed: Arc<AtomicU32>,
    peak: Arc<AtomicU32>,
    slots: Arc<Slots>,
    /// Arbeiter dieses Auftrags und Plätze des Caches ([`section_workers`], einmal je Auftrag).
    limit: usize,
    /// Nur für Tests: dieser Körper gerät in Panik.
    panic_body: Option<usize>,
}

impl Work {
    /// Verteilt die Körper auf höchstens [`section_workers`] Arbeiter; `None` = abgebrochen.
    fn run(&self, p: &Progress) -> JobOutput {
        let next = AtomicUsize::new(0);
        let out = Mutex::new(BTreeMap::new());
        std::thread::scope(|scope| {
            for _ in 0..self.limit.min(self.bodies.len()) {
                scope.spawn(|| self.worker(p, &next, &out));
            }
        });
        if p.is_cancelled() {
            return None;
        }
        Some(out.into_inner().unwrap_or_else(PoisonError::into_inner))
    }

    /// Nimmt Körper aus der Warteschlange, bis sie leer ist oder der Auftrag abgebrochen wird.
    fn worker(
        &self,
        p: &Progress,
        next: &AtomicUsize,
        out: &Mutex<BTreeMap<usize, (BodyContour, Lines)>>,
    ) {
        let cancelled = || p.is_cancelled();
        let limit = self.limit as u32;
        loop {
            let Some((j, solid, bounds)) = self.bodies.get(next.fetch_add(1, Ordering::SeqCst))
            else {
                return;
            };
            let Some(_slot) = self.slots.take(limit, &self.peak, cancelled) else {
                return;
            };
            let until = Instant::now() + self.delay;
            while Instant::now() < until {
                if cancelled() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            // Eine Panik trifft nur diesen Körper: er bekommt keine Kontur, die übrigen rechnen
            // weiter.
            let done = std::panic::catch_unwind(AssertUnwindSafe(|| {
                if self.panic_body == Some(*j) {
                    panic!("section body {j}: panic requested for tests");
                }
                compute(solid, *bounds, &self.frame, &self.tol, p.flag())
            }))
            .unwrap_or_else(|_| Some((BodyContour::Failed, Lines::default())));
            let Some(done) = done else {
                return;
            };
            self.computed.fetch_add(1, Ordering::SeqCst);
            out.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(*j, done);
        }
    }
}

impl SectionCache {
    /// Je Bild: gewünschter Schnitt (`None` = keiner), `dragging` = ein Griff wird gezogen.
    pub fn update(&mut self, state: &AppState, want: Option<&Frame>, dragging: bool, now: Instant) {
        let Some(want) = want else {
            self.want = None;
            self.dragging = false;
            self.due = None;
            self.running = None;
            return;
        };
        let key = key_of(state, want);
        if self.running.as_ref().is_some_and(|r| r.key != key) {
            self.running = None;
        }
        let prev = self.want.replace(key.clone());
        let released = std::mem::replace(&mut self.dragging, dragging);
        if dragging {
            self.running = None;
            self.due = None;
            return;
        }
        if prev.as_ref() != Some(&key) {
            // Einblenden und Änderungen der Körper sofort, Feldänderungen entprellt.
            let field_only = prev.as_ref().is_some_and(|p| p.same_bodies(&key));
            self.due = Some(if field_only && !released {
                now + SECTION_DEBOUNCE
            } else {
                now
            });
        } else if released {
            self.due = Some(now);
        }
        self.poll(false);
        let current = self.done.as_ref().is_some_and(|d| d.key == key) || self.running.is_some();
        if current {
            self.due = None;
        } else if self.due.is_some_and(|due| now >= due) {
            self.start(state, want, key);
        }
    }

    /// Startet für die geschnittenen Körper einen Auftrag; ohne Körper gibt es sofort ein leeres
    /// Ergebnis.
    fn start(&mut self, state: &AppState, want: &Frame, key: Key) {
        self.due = None;
        let frame = *want;
        if key.bodies.is_empty() {
            self.finish(key, frame, BTreeMap::new());
            return;
        }
        let bodies: Vec<_> = key
            .bodies
            .iter()
            .map(|&j| {
                let body = &state.bodies[j];
                (j, Arc::clone(&body.solid), body.bounds)
            })
            .collect();
        self.started += bodies.len() as u32;
        let work = Work {
            bodies,
            frame,
            tol: state.kernel.tolerance,
            delay: self.delay,
            computed: Arc::clone(&self.computed),
            peak: Arc::clone(&self.peak),
            slots: Arc::clone(&self.slots),
            limit: section_workers(),
            panic_body: self.panic_body,
        };
        self.running = Some(Running {
            key,
            frame,
            job: Job::spawn(move |p| work.run(p)),
        });
        self.poll(false);
    }

    /// Holt das Ergebnis des laufenden Auftrags ab, wenn er fertig ist.
    fn poll(&mut self, block: bool) {
        let Some(run) = &self.running else {
            return;
        };
        let bodies = match run.job.fetch(block) {
            Poll::Pending => return,
            Poll::Ready(Some(bodies)) => bodies,
            Poll::Ready(None) => {
                self.running = None;
                return;
            }
            Poll::Lost => run
                .key
                .bodies
                .iter()
                .map(|&j| (j, (BodyContour::Failed, Lines::default())))
                .collect(),
        };
        if let Some(run) = self.running.take() {
            self.finish(run.key, run.frame, bodies);
        }
    }

    /// Übernimmt das Ergebnis eines Schlüssels.
    fn finish(&mut self, key: Key, frame: Frame, bodies: BTreeMap<usize, (BodyContour, Lines)>) {
        let mut contours = BTreeMap::new();
        let mut lines = BTreeMap::new();
        let mut paths = Vec::new();
        for (j, (contour, l)) in bodies {
            paths.extend(l.paths.iter().cloned());
            contours.insert(j, contour);
            lines.insert(j, l);
        }
        self.done = Some(Done {
            key,
            result: SectionResult {
                frame,
                bodies: contours,
            },
            paths,
            lines,
        });
    }

    fn current(&self) -> Option<&Done> {
        if self.dragging {
            return None;
        }
        self.done
            .as_ref()
            .filter(|d| self.want.as_ref() == Some(&d.key))
    }

    /// Die Konturen, wenn sie zum gewünschten Schnitt passen (nicht beim Ziehen).
    pub fn result(&self) -> Option<&SectionResult> {
        self.current().map(|d| &d.result)
    }

    /// Linienzüge aller Konturen von [`SectionCache::result`] (sonst leer), zum Zeichnen.
    pub fn contour_paths(&self) -> &[Vec<DVec3>] {
        self.current().map_or(&[], |d| &d.paths)
    }

    fn lines(&self, body: usize) -> Option<&Lines> {
        self.current().and_then(|d| d.lines.get(&body))
    }

    /// Je Kante der Kontur des Körpers `body` ein Linienzug (Index wie `SectionContour::edges`).
    pub fn edge_paths(&self, body: usize) -> &[Vec<DVec3>] {
        self.lines(body).map_or(&[], |l| &l.paths)
    }

    /// Je Region der Kontur des Körpers `body` ihre Ringe in Ebenenkoordinaten (Index wie
    /// `SectionContour::regions`), für [`planora_measure::rings_contain`].
    pub fn region_rings(&self, body: usize) -> &[Vec<Vec<DVec2>>] {
        self.lines(body).map_or(&[], |l| &l.rings)
    }

    /// Zahl der geschnittenen Körper ganz ohne Kontur.
    pub fn unavailable(&self) -> usize {
        self.result().map_or(0, |r| {
            r.bodies
                .values()
                .filter(|c| matches!(c, BodyContour::Failed))
                .count()
        })
    }

    /// Zahl der Flächen aller Teilkonturen, die der Kernel nicht schneiden kann.
    pub fn missing_faces(&self) -> usize {
        self.result().map_or(0, |r| {
            r.bodies
                .values()
                .map(|c| match c {
                    BodyContour::Partial { missing, .. } => *missing,
                    _ => 0,
                })
                .sum()
        })
    }

    /// Hinweis für Fenster und Browser: Kontur wird gerechnet, oder je eine Zeile für Körper ohne
    /// Kontur und für fehlende Flächen.
    pub fn hint(&self) -> Option<String> {
        if self.running.is_some() {
            return Some(tr!("section-contour-pending"));
        }
        let mut lines = Vec::new();
        match self.unavailable() {
            0 => {}
            n => lines.push(tr!("section-contour-unavailable", n = n)),
        }
        match self.missing_faces() {
            0 => {}
            n => lines.push(tr!("section-contour-partial", n = n)),
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Läuft ein Auftrag oder steht ein Start aus? Dann zeichnet die Ansicht weiter neu.
    pub fn busy(&self) -> bool {
        self.running.is_some() || (!self.dragging && self.due.is_some())
    }

    /// Wartet auf den laufenden Auftrag (für Tests).
    pub fn settle(&mut self) {
        self.poll(true);
    }
}

/// Je Bild aus der Ansicht: die Caches auf den aktiven Querschnitt und auf Slice
/// der offenen Skizze nachführen. `true` = ein
/// Auftrag läuft oder ein Start steht aus, die Ansicht soll bald neu zeichnen.
///
/// Gezogen wird, solange ein Griff des Querschnitt-Fensters im Zug ist: dann startet kein
/// Auftrag, gleich nach dem Loslassen einer.
pub fn update_view(state: &mut AppState, now: Instant) -> bool {
    let want = state.active_section();
    let dragging = state.section_live.is_some()
        && state.plane_pick.is_some_and(|p| {
            [p.grip, p.second]
                .into_iter()
                .flatten()
                .any(|g| g.drag.is_some())
        });
    let mut cache = std::mem::take(&mut state.section_cache);
    cache.update(state, want.as_ref().map(|w| &w.frame), dragging, now);
    let mut busy = cache.busy();
    state.section_cache = cache;
    let slice = state.active_slice();
    let mut cache = std::mem::take(&mut state.slice_cache);
    cache.update(state, slice.as_ref().map(|s| &s.frame), false, now);
    busy |= cache.busy();
    state.slice_cache = cache;
    busy
}
