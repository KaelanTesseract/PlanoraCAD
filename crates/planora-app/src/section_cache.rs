//! Genaue Schnittkonturen des aktiven Querschnitts (10c), im Hintergrund gerechnet.
//!
//! Die Ansicht schneidet und füllt beim Ziehen allein auf der Grafikkarte; der Kernel rechnet erst,
//! wenn der Schnitt ruht: sofort nach dem Loslassen eines Griffs, beim Einblenden und nach jeder
//! Änderung der Körper (Modell, Marker, Sichtbarkeit), nach einer Feldänderung erst nach
//! [`SECTION_DEBOUNCE`]. Während des Ziehens startet nie ein Auftrag; laufende werden verworfen.
//!
//! Je geschnittenem Körper (sichtbarer B-rep-Körper, dessen Hüllquader die Ebene trifft; Netzkörper
//! nie) läuft ein [`Job`] auf einer Kopie des Körpers. Das Ergebnis gilt nur für den Schlüssel, für
//! den es gerechnet wurde (Ebene, Stand der Körperliste, Marker, geschnittene Körper); ein
//! veraltetes wird verworfen. Es liegt im App-Zustand, nie im Dokument.

use crate::jobs::{Job, Poll};
use crate::section_analysis::ActiveSection;
use crate::state::{AppState, BodyKind};
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_math::{DVec3, Frame, Tolerance};
use planora_measure::{SectionContour, section_contour};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Wartezeit nach einer Feldänderung, bevor die Konturen gerechnet werden.
pub const SECTION_DEBOUNCE: Duration = Duration::from_millis(150);

/// Sehnenabstand der gezeichneten Konturen als Bruchteil der Diagonale des Körpers.
const PATH_CHORD: f64 = 5e-4;

/// Kontur eines Körpers.
#[derive(Clone, Debug)]
pub enum BodyContour {
    Exact(Arc<SectionContour>),
    /// Der Kernel kann diesen Körper nicht genau schneiden (Freiform, Rechenlücke); die Füllung
    /// der Grafikkarte bleibt, nur die Kontur fehlt.
    Failed,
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

/// Ergebnis eines Körperauftrags: Kontur und ihre Linienzüge; `None` = abgebrochen.
type BodyOutput = Option<(BodyContour, Vec<Vec<DVec3>>)>;

struct Running {
    key: Key,
    frame: Frame,
    jobs: BTreeMap<usize, Job<BodyOutput>>,
    done: BTreeMap<usize, (BodyContour, Vec<Vec<DVec3>>)>,
}

struct Done {
    key: Key,
    result: SectionResult,
    paths: Vec<Vec<DVec3>>,
}

#[derive(Default)]
pub struct SectionCache {
    /// Zahl der gestarteten Körperaufträge (für Tests).
    pub started: u32,
    /// Nur für Tests: so lange wartet jeder Auftrag (abbrechbar), bevor er rechnet.
    pub delay: Duration,
    /// Zahl der zu Ende gerechneten Körper, auch nach dem Verwerfen des Caches (für Tests).
    pub computed: Arc<AtomicU32>,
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
fn key_of(state: &AppState, want: &ActiveSection) -> Key {
    let tol = state.kernel.tolerance.linear;
    let bodies = state
        .bodies
        .iter()
        .enumerate()
        .filter(|(j, b)| {
            b.kind != BodyKind::Mesh
                && !state.is_body_hidden(*j)
                && bounds_meet(&want.frame, b.bounds, tol)
        })
        .map(|(j, _)| j)
        .collect();
    Key {
        origin: bits(want.frame.origin),
        normal: bits(want.frame.z),
        revision: state.bodies_revision,
        marker: state.document.marker(),
        bodies,
    }
}

/// Kontur eines Körpers und ihre Linienzüge zum Zeichnen.
fn compute(solid: &Solid, bounds: (DVec3, DVec3), frame: &Frame, tol: &Tolerance) -> BodyOutput {
    Some(match section_contour(solid, frame, tol) {
        Ok(c) => {
            let sehne = ((bounds.1 - bounds.0).length() * PATH_CHORD).max(tol.linear);
            let paths = c.edge_paths(sehne);
            (BodyContour::Exact(Arc::new(c)), paths)
        }
        Err(_) => (BodyContour::Failed, Vec::new()),
    })
}

impl SectionCache {
    /// Je Bild: gewünschter Schnitt (`None` = keiner), `dragging` = ein Griff wird gezogen.
    pub fn update(
        &mut self,
        state: &AppState,
        want: Option<&ActiveSection>,
        dragging: bool,
        now: Instant,
    ) {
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

    /// Startet je geschnittenem Körper einen Auftrag; ohne Körper gibt es sofort ein leeres
    /// Ergebnis.
    fn start(&mut self, state: &AppState, want: &ActiveSection, key: Key) {
        self.due = None;
        let frame = want.frame;
        let tol = state.kernel.tolerance;
        let mut jobs = BTreeMap::new();
        for &j in &key.bodies {
            let body = &state.bodies[j];
            let solid = body.solid.clone();
            let bounds = body.bounds;
            let delay = self.delay;
            let computed = Arc::clone(&self.computed);
            jobs.insert(
                j,
                Job::spawn(move |p| {
                    let cancel = || p.is_cancelled();
                    let until = Instant::now() + delay;
                    while Instant::now() < until {
                        if cancel() {
                            return None;
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    if cancel() {
                        return None;
                    }
                    let out = compute(&solid, bounds, &frame, &tol);
                    computed.fetch_add(1, Ordering::SeqCst);
                    out
                }),
            );
            self.started += 1;
        }
        self.running = Some(Running {
            key,
            frame,
            jobs,
            done: BTreeMap::new(),
        });
        self.poll(false);
    }

    /// Holt fertige Körperaufträge ab; sind alle fertig, wird das Ergebnis übernommen.
    fn poll(&mut self, block: bool) {
        let Some(run) = &mut self.running else {
            return;
        };
        let mut cancelled = false;
        run.jobs.retain(|&j, job| match job.fetch(block) {
            Poll::Pending => true,
            Poll::Ready(Some(out)) => {
                run.done.insert(j, out);
                false
            }
            Poll::Ready(None) => {
                cancelled = true;
                false
            }
            Poll::Lost => {
                run.done.insert(j, (BodyContour::Failed, Vec::new()));
                false
            }
        });
        if cancelled {
            self.running = None;
            return;
        }
        if run.jobs.is_empty() {
            let Some(run) = self.running.take() else {
                return;
            };
            let mut paths = Vec::new();
            let mut bodies = BTreeMap::new();
            for (j, (contour, p)) in run.done {
                bodies.insert(j, contour);
                paths.extend(p);
            }
            self.done = Some(Done {
                key: run.key,
                result: SectionResult {
                    frame: run.frame,
                    bodies,
                },
                paths,
            });
        }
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

    /// Linienzüge aller genauen Konturen von [`SectionCache::result`] (sonst leer).
    pub fn contour_paths(&self) -> &[Vec<DVec3>] {
        self.current().map_or(&[], |d| &d.paths)
    }

    /// Zahl der geschnittenen Körper ohne genaue Kontur.
    pub fn unavailable(&self) -> usize {
        self.result().map_or(0, |r| {
            r.bodies
                .values()
                .filter(|c| matches!(c, BodyContour::Failed))
                .count()
        })
    }

    /// Hinweis für Fenster und Browser: Kontur wird gerechnet oder fehlt für N Körper.
    pub fn hint(&self) -> Option<String> {
        if self.running.is_some() {
            return Some(tr!("section-contour-pending"));
        }
        match self.unavailable() {
            0 => None,
            n => Some(tr!("section-contour-unavailable", n = n)),
        }
    }

    /// Läuft ein Auftrag oder steht ein Start aus? Dann zeichnet die Ansicht weiter neu.
    pub fn busy(&self) -> bool {
        self.running.is_some() || (!self.dragging && self.due.is_some())
    }

    /// Wartet auf die laufenden Aufträge (für Tests).
    pub fn settle(&mut self) {
        self.poll(true);
    }
}

/// Je Bild aus der Ansicht: den Cache auf den aktiven Querschnitt nachführen. `true` = ein
/// Auftrag läuft oder ein Start steht aus, die Ansicht soll bald neu zeichnen.
///
/// Gezogen wird, solange ein Griff des Querschnitt-Fensters im Zug ist: dann startet kein
/// Auftrag, gleich nach dem Loslassen einer.
pub fn update_view(state: &mut AppState, now: Instant) -> bool {
    let want = state.active_section();
    let dragging = state.section_live.is_some()
        && state
            .plane_pick
            .and_then(|p| p.grip)
            .is_some_and(|g| g.drag.is_some());
    let mut cache = std::mem::take(&mut state.section_cache);
    cache.update(state, want.as_ref(), dragging, now);
    let busy = cache.busy();
    state.section_cache = cache;
    busy
}
