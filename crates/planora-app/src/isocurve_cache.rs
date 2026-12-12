//! Isokurven der Isokurven-Analysen (10h), im Hintergrund gerechnet.
//!
//! Je Körper und Stand der Körperliste (`(BodyKey, bodies_revision)`) gibt es einen Eintrag mit
//! den Ergebnissen je `(Fläche, IsoParams)` und den Fensterumrissen je Fläche
//! ([`FaceOutline`], für alle Einstellungen gleich). Fehlen gebrauchte Ergebnisse, rechnet ein
//! [`Job`] auf dem geteilten `Arc<Solid>` des Körpers genau diese Anfragen; er liefert je Fläche
//! ab, sodass ein Abbruch die fertigen Flächen behält. Der Maßstab des Kamms gehört nicht zum
//! Schlüssel (er ändert nur die Zähne). Ergebnisse des aktuellen Stands bleiben liegen, solange
//! eine sichtbare Analyse ihre Einstellungen braucht (ein wieder eingeblendeter Körper braucht
//! keinen neuen Auftrag); Ergebnisse anderer Einstellungen fallen weg, ein neuer Stand verwirft
//! alles. Aufträge, von denen nichts mehr gebraucht wird, werden abgebrochen (Fallenlassen).
//! Jede Analyse hat ihren eigenen Ergebnisstand ([`IsoCache::generation_of`]): Ein fertiger
//! Auftrag baut nur die Darstellungen neu, die seine Flächen zeigen. Das Ergebnis liegt im
//! App-Zustand, nie im Dokument.

use crate::jobs::{Job, Poll};
use crate::shape_targets::{Resolved, resolve_iso, visible_iso};
use crate::state::AppState;
use crate::zebra::Owner;
use planora_drawing::BodyKey;
use planora_feature::{FaceIso, FaceOutline, IsoError, IsoParams, IsocurveDef, face_outline};
use planora_kernel::{Face, Id};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Eine gebrauchte Rechnung: Fläche und Einstellungen.
type Request = (Id<Face>, IsoParams);

/// Was ein Auftrag bisher abgeliefert hat: je fertiger Anfrage die Linien (`None` = die Fläche
/// ist gescheitert) und die neu gebauten Fensterumrisse. Die Ansicht holt beides je Bild ab.
#[derive(Default)]
struct Sink {
    done: Vec<(Request, Option<FaceIso>)>,
    outlines: Vec<(Id<Face>, Arc<FaceOutline>)>,
}

enum Slot {
    Done(Arc<FaceIso>),
    /// Gescheitert (Fehler oder Panik); erst ein neuer Stand der Körper rechnet erneut.
    Failed,
}

struct Running {
    requests: Vec<Request>,
    /// `true`: alle Anfragen abgeliefert; `false`: abgebrochen.
    job: Job<bool>,
    sink: Arc<Mutex<Sink>>,
}

#[derive(Default)]
struct BodyEntry {
    results: HashMap<Request, Slot>,
    /// Fensterumrisse je Fläche (gelten für diesen Stand der Körper).
    outlines: HashMap<Id<Face>, Arc<FaceOutline>>,
    jobs: Vec<Running>,
}

impl BodyEntry {
    /// Übernimmt, was `run` bisher abgeliefert hat; gibt die neuen Anfragen zurück.
    fn drain(&mut self, run: &Running, key: BodyKey, rev: u64) -> Vec<Request> {
        let mut sink = run.sink.lock().unwrap_or_else(PoisonError::into_inner);
        for (face, outline) in sink.outlines.drain(..) {
            self.outlines.insert(face, outline);
        }
        let mut got = Vec::with_capacity(sink.done.len());
        for (req, iso) in sink.done.drain(..) {
            let slot = match iso {
                Some(iso) => Slot::Done(Arc::new(iso)),
                None => {
                    warn_failed(key, rev, req);
                    Slot::Failed
                }
            };
            self.results.insert(req, slot);
            got.push(req);
        }
        got
    }
}

fn warn_failed(key: BodyKey, rev: u64, req: Request) {
    crate::diag::warn(&format!(
        "Isocurve job failed for face {:?} of body {key:?} at body revision {rev}; skipped \
         until the next geometry change",
        req.0
    ));
}

/// Aufgelöste Ziele einer Analyse, gemerkt für `(bodies_revision, def, Ausblendungen)`.
struct Memo {
    revision: u64,
    hidden: Vec<bool>,
    def: IsocurveDef,
    resolved: Resolved<(usize, Id<Face>)>,
    /// Die Anfragen, deren Ergebnisse diese Analyse zeigt.
    requests: HashSet<(BodyKey, Request)>,
}

#[derive(Default)]
pub struct IsoCache {
    entries: HashMap<(BodyKey, u64), BodyEntry>,
    memo: HashMap<Owner, Memo>,
    /// Ergebnisstand je Analyse (siehe [`IsoCache::generation_of`]).
    owner_generation: HashMap<Owner, u64>,
    /// Zahl der gestarteten Aufträge (für Tests).
    pub started: u32,
    /// Zählt hoch, sobald Ergebnisse dazukommen oder verworfen werden.
    pub generation: u64,
    /// Nur für Tests: so lange wartet jeder Auftrag (abbrechbar), bevor er rechnet.
    pub delay: Duration,
    /// Nur für Tests: in jedem neuen Auftrag scheitert die erste Fläche (Panik).
    pub fail_faces: bool,
    /// Zahl der Aufträge, die ihren Abbruch bemerkt haben (für Tests).
    pub cancelled: Arc<AtomicU32>,
    /// Nur für Tests: so lange wartet jeder Auftrag vor jeder Fläche (abbrechbar).
    pub face_delay: Duration,
    /// Zahl der gebauten Fensterumrisse (für Tests).
    pub outline_builds: Arc<AtomicU32>,
}

impl std::fmt::Debug for IsoCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IsoCache")
            .field("entries", &self.entries.len())
            .field("started", &self.started)
            .field("generation", &self.generation)
            .finish()
    }
}

impl IsoCache {
    /// Stand der Ergebnisse der Analyse `owner`: ändert sich nur, wenn Ergebnisse ihrer Flächen
    /// dazukommen oder verworfen werden (die Ansicht baut dann ihre Linien neu).
    pub fn generation_of(&self, owner: Owner) -> u64 {
        self.owner_generation.get(&owner).copied().unwrap_or(0)
    }

    /// Zahl der laufenden Aufträge.
    pub fn running_jobs(&self) -> usize {
        self.entries.values().map(|e| e.jobs.len()).sum()
    }

    /// Liegt irgendein Ergebnis für die Einstellungen `p` im Cache?
    pub fn has_params(&self, p: IsoParams) -> bool {
        self.entries
            .values()
            .any(|e| e.results.keys().any(|(_, q)| *q == p))
    }

    /// Die aufgelösten Ziele der Analyse `owner` (Stand des letzten [`update`]).
    pub fn resolved(&self, owner: Owner) -> Option<&Resolved<(usize, Id<Face>)>> {
        self.memo.get(&owner).map(|m| &m.resolved)
    }

    /// Wie [`IsoCache::resolved`], aber nur, wenn das gemerkte Ergebnis zu Stand, Ausblendungen
    /// und Eingaben `def` passt (sonst hat [`update`] diese Analyse noch nicht gesehen).
    pub fn resolved_for(
        &self,
        state: &AppState,
        owner: Owner,
        def: &IsocurveDef,
    ) -> Option<&Resolved<(usize, Id<Face>)>> {
        let m = self.memo.get(&owner)?;
        let fresh = m.revision == state.bodies_revision
            && m.def == *def
            && m.hidden.len() == state.bodies.len()
            && m.hidden
                .iter()
                .enumerate()
                .all(|(i, &h)| h == state.is_body_hidden(i));
        fresh.then_some(&m.resolved)
    }

    /// Zählt den Stand jeder Analyse hoch, die eine der Anfragen `got` zeigt.
    fn bump(&mut self, got: &[(BodyKey, Request)]) {
        if got.is_empty() {
            return;
        }
        self.generation += 1;
        for (owner, m) in &self.memo {
            if got.iter().any(|r| m.requests.contains(r)) {
                *self.owner_generation.entry(*owner).or_default() += 1;
            }
        }
    }

    /// Zählt den Stand aller Analysen hoch (ein ganzer Stand der Körper fiel weg).
    fn bump_all(&mut self) {
        self.generation += 1;
        for owner in self.memo.keys() {
            *self.owner_generation.entry(*owner).or_default() += 1;
        }
    }

    /// Holt Abgeliefertes ab (mit `block` bis zum Ende jedes Auftrags wartend); `true` = es läuft
    /// noch einer.
    fn poll(&mut self, block: bool) -> bool {
        let mut busy = false;
        let mut got: Vec<(BodyKey, Request)> = Vec::new();
        for (&(key, rev), entry) in self.entries.iter_mut() {
            let mut pending = Vec::new();
            for run in std::mem::take(&mut entry.jobs) {
                // Erst der Zustand, dann abholen: Was vor dem Ende abgeliefert wurde, ist dann
                // sicher in der Senke.
                let status = run.job.fetch(block);
                got.extend(entry.drain(&run, key, rev).into_iter().map(|r| (key, r)));
                match status {
                    Poll::Pending => {
                        busy = true;
                        pending.push(run);
                    }
                    // Fertig, oder abgebrochen (dann fehlen die übrigen Flächen nur).
                    Poll::Ready(_) => {}
                    // Ein verlorener Thread: Seine nicht abgelieferten Flächen gelten als
                    // gescheitert, bis sich der Stand der Körper ändert.
                    Poll::Lost => {
                        for &req in &run.requests {
                            if let std::collections::hash_map::Entry::Vacant(slot) =
                                entry.results.entry(req)
                            {
                                warn_failed(key, rev, req);
                                slot.insert(Slot::Failed);
                                got.push((key, req));
                            }
                        }
                    }
                }
            }
            entry.jobs = pending;
        }
        self.bump(&got);
        busy
    }

    /// Startet einen Auftrag für die Anfragen `requests` des Körpers `i`; `known` sind die schon
    /// gebauten Fensterumrisse dieses Stands.
    fn start(
        &mut self,
        state: &AppState,
        i: usize,
        requests: Vec<Request>,
        known: HashMap<Id<Face>, Arc<FaceOutline>>,
    ) -> Running {
        let solid = Arc::clone(&state.bodies[i].solid);
        let tol = state.kernel.tolerance;
        let (delay, face_delay) = (self.delay, self.face_delay);
        let fail = self.fail_faces;
        let cancelled = Arc::clone(&self.cancelled);
        let builds = Arc::clone(&self.outline_builds);
        let sink = Arc::new(Mutex::new(Sink::default()));
        self.started += 1;
        let todo = requests.clone();
        let out = Arc::clone(&sink);
        let job = Job::spawn(move |p| {
            let cancel = || p.is_cancelled();
            let wait = |d: Duration| {
                let until = Instant::now() + d;
                while Instant::now() < until && !cancel() {
                    std::thread::sleep(Duration::from_millis(2));
                }
            };
            let stop = || {
                cancelled.fetch_add(1, Ordering::SeqCst);
                false
            };
            let push = |item: (Request, Option<FaceIso>)| {
                out.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .done
                    .push(item);
            };
            wait(delay);
            let mut outlines = known;
            for (n, &req) in todo.iter().enumerate() {
                // Abbruch vor jeder Fläche: Fertige Flächen sind schon abgeliefert.
                if cancel() {
                    return stop();
                }
                wait(face_delay);
                if cancel() {
                    return stop();
                }
                let (face, params) = req;
                let run = catch_unwind(AssertUnwindSafe(|| {
                    if fail && n == 0 {
                        panic!("injected isocurve face failure");
                    }
                    let outline = match outlines.get(&face) {
                        Some(o) => Arc::clone(o),
                        None => {
                            let o = Arc::new(face_outline(&solid, face)?);
                            builds.fetch_add(1, Ordering::SeqCst);
                            outlines.insert(face, Arc::clone(&o));
                            out.lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .outlines
                                .push((face, Arc::clone(&o)));
                            o
                        }
                    };
                    outline.isocurves(params, &tol, &cancel)
                }));
                match run {
                    Ok(Ok(iso)) => push((req, Some(iso))),
                    Ok(Err(IsoError::Cancelled)) if cancel() => return stop(),
                    Ok(Err(_)) | Err(_) => push((req, None)),
                }
            }
            true
        });
        Running {
            requests,
            job,
            sink,
        }
    }
}

/// Die aufgelösten Ziele von `def` aus dem Gedächtnis oder neu.
fn resolve_memo(
    memo: &mut HashMap<Owner, Memo>,
    state: &AppState,
    owner: Owner,
    def: &IsocurveDef,
) {
    let hidden: Vec<bool> = (0..state.bodies.len())
        .map(|i| state.is_body_hidden(i))
        .collect();
    let fresh = memo.get(&owner).is_some_and(|m| {
        m.revision == state.bodies_revision && m.hidden == hidden && m.def == *def
    });
    if !fresh {
        let resolved = resolve_iso(state, def);
        let params = def.params();
        let requests = resolved
            .items
            .iter()
            .map(|&(i, face)| {
                let key = state.document.body_key(state.bodies[i].source);
                (key, (face, params))
            })
            .collect();
        memo.insert(
            owner,
            Memo {
                revision: state.bodies_revision,
                hidden,
                def: def.clone(),
                resolved,
                requests,
            },
        );
    }
}

/// Je Bild aus der Ansicht: Aufträge für fehlende Ergebnisse der sichtbaren Analysen am
/// aktuellen Stand starten, Aufträge ohne Bedarf abbrechen (ihre fertigen Flächen bleiben),
/// veraltete Ergebnisse verwerfen, Abgeliefertes abholen. `true` = es läuft noch ein Auftrag, die
/// Ansicht soll bald neu zeichnen.
pub fn update(state: &mut AppState) -> bool {
    let rev = state.bodies_revision;
    let mut cache = std::mem::take(&mut state.iso_cache);
    // Gebrauchte Anfragen je Körper, in der Reihenfolge der Analysen, und die Einstellungen aller
    // sichtbaren Analysen (auch ohne aufgelöste Fläche: ein ausgeblendeter Körper behält so
    // seine Ergebnisse).
    let mut owners: HashSet<Owner> = HashSet::new();
    let mut params_in_use: HashSet<IsoParams> = HashSet::new();
    let mut wanted: BTreeMap<BodyKey, (usize, Vec<Request>)> = BTreeMap::new();
    for (owner, def) in visible_iso(state) {
        owners.insert(owner);
        resolve_memo(&mut cache.memo, state, owner, def);
        let params = def.params();
        params_in_use.insert(params);
        for &(i, face) in &cache.memo[&owner].resolved.items {
            let key = state.document.body_key(state.bodies[i].source);
            let (_, list) = wanted.entry(key).or_insert_with(|| (i, Vec::new()));
            if !list.contains(&(face, params)) {
                list.push((face, params));
            }
        }
    }
    cache.memo.retain(|o, _| owners.contains(o));
    cache.owner_generation.retain(|o, _| owners.contains(o));
    // Veraltete Stände verwerfen (Fallenlassen bricht ihre Aufträge ab).
    let before = cache.entries.len();
    cache.entries.retain(|&(_, r), _| r == rev);
    if cache.entries.len() != before {
        cache.bump_all();
    }
    // Aufträge abbrechen, von denen nichts mehr gebraucht wird; was sie schon abgeliefert haben,
    // bleibt.
    let mut got: Vec<(BodyKey, Request)> = Vec::new();
    let mut dropped = false;
    for (&(key, r), entry) in cache.entries.iter_mut() {
        let want: HashSet<Request> = wanted
            .get(&key)
            .map(|(_, l)| l.iter().copied().collect())
            .unwrap_or_default();
        let (keep, stop): (Vec<Running>, Vec<Running>) = std::mem::take(&mut entry.jobs)
            .into_iter()
            .partition(|run| run.requests.iter().any(|r| want.contains(r)));
        for run in stop {
            got.extend(entry.drain(&run, key, r).into_iter().map(|q| (key, q)));
        }
        entry.jobs = keep;
        // Ergebnisse, deren Einstellungen keine sichtbare Analyse mehr braucht, fallen weg.
        let n = entry.results.len();
        entry.results.retain(|(_, p), _| params_in_use.contains(p));
        dropped |= entry.results.len() != n;
    }
    cache.bump(&got);
    if dropped {
        cache.generation += 1;
    }
    // Fehlendes starten.
    for (key, (i, requests)) in wanted {
        let entry = cache.entries.entry((key, rev)).or_default();
        let running: HashSet<Request> = entry
            .jobs
            .iter()
            .flat_map(|run| run.requests.iter().copied())
            .collect();
        let missing: Vec<Request> = requests
            .into_iter()
            .filter(|r| !entry.results.contains_key(r) && !running.contains(r))
            .collect();
        if !missing.is_empty() {
            let known = missing
                .iter()
                .filter_map(|(f, _)| entry.outlines.get(f).map(|o| (*f, Arc::clone(o))))
                .collect();
            let run = cache.start(state, i, missing, known);
            cache
                .entries
                .get_mut(&(key, rev))
                .expect("entry just created")
                .jobs
                .push(run);
        }
    }
    let busy = cache.poll(false);
    state.iso_cache = cache;
    busy
}

/// Wie [`update`], wartet danach auf alle laufenden Aufträge (für Tests).
pub fn settle(state: &mut AppState) {
    update(state);
    state.iso_cache.poll(true);
}

/// Die Linien der Fläche `face` des Körpers `key` für `p` am aktuellen Stand; `None`, solange
/// sie fehlen, noch gerechnet werden oder die Fläche gescheitert ist.
pub fn face_result(
    state: &AppState,
    key: BodyKey,
    face: Id<Face>,
    p: IsoParams,
) -> Option<Arc<FaceIso>> {
    let entry = state.iso_cache.entries.get(&(key, state.bodies_revision))?;
    match entry.results.get(&(face, p))? {
        Slot::Done(iso) => Some(Arc::clone(iso)),
        Slot::Failed => None,
    }
}
