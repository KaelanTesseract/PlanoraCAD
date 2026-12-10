//! Isokurven der Isokurven-Analysen (10h), im Hintergrund gerechnet.
//!
//! Je Körper und Stand der Körperliste (`(BodyKey, bodies_revision)`) gibt es einen Eintrag mit
//! den Ergebnissen je `(Fläche, IsoParams)`. Fehlen gebrauchte Ergebnisse, rechnet ein [`Job`]
//! auf einer Kopie des `Solid` genau diese Anfragen. Der Maßstab des Kamms gehört nicht zum
//! Schlüssel (er ändert nur die Zähne). Ergebnisse des aktuellen Stands bleiben auch dann
//! liegen, wenn sie gerade nicht gebraucht werden (ein wieder eingeblendeter Körper braucht
//! keinen neuen Auftrag); ein neuer Stand verwirft alles. Aufträge, von denen nichts mehr
//! gebraucht wird, werden abgebrochen (Fallenlassen). Das Ergebnis liegt im App-Zustand, nie im
//! Dokument.

use crate::jobs::{Job, Poll};
use crate::shape_targets::{Resolved, resolve_iso, visible_iso};
use crate::state::AppState;
use crate::zebra::Owner;
use planora_drawing::BodyKey;
use planora_feature::{FaceIso, IsoError, IsoParams, IsocurveDef, face_isocurves};
use planora_kernel::{Face, Id, Solid};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Eine gebrauchte Rechnung: Fläche und Einstellungen.
type Request = (Id<Face>, IsoParams);

/// Ergebnis eines Auftrags: je Anfrage die Linien, `None` = die Fläche ist gescheitert. Der
/// ganze Wert `None` heißt abgebrochen.
type Batch = Option<Vec<(Request, Option<FaceIso>)>>;

enum Slot {
    Done(Arc<FaceIso>),
    /// Gescheitert (Fehler oder Panik); erst ein neuer Stand der Körper rechnet erneut.
    Failed,
}

struct Running {
    requests: Vec<Request>,
    job: Job<Batch>,
}

#[derive(Default)]
struct BodyEntry {
    results: HashMap<Request, Slot>,
    jobs: Vec<Running>,
}

/// Aufgelöste Ziele einer Analyse, gemerkt für `(bodies_revision, def, Ausblendungen)`.
struct Memo {
    revision: u64,
    hidden: Vec<bool>,
    def: IsocurveDef,
    resolved: Resolved<(usize, Id<Face>)>,
}

#[derive(Default)]
pub struct IsoCache {
    entries: HashMap<(BodyKey, u64), BodyEntry>,
    memo: HashMap<Owner, Memo>,
    /// Zahl der gestarteten Aufträge (für Tests).
    pub started: u32,
    /// Zählt hoch, sobald Ergebnisse dazukommen oder verworfen werden (die Ansicht baut dann
    /// ihre Linien neu).
    pub generation: u64,
    /// Nur für Tests: so lange wartet jeder Auftrag (abbrechbar), bevor er rechnet.
    pub delay: Duration,
    /// Nur für Tests: in jedem neuen Auftrag scheitert die erste Fläche (Panik).
    pub fail_faces: bool,
    /// Zahl der Aufträge, die ihren Abbruch bemerkt haben (für Tests).
    pub cancelled: Arc<AtomicU32>,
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

    /// Holt fertige Aufträge ab (mit `block` wartend); `true` = es läuft noch einer.
    fn poll(&mut self, block: bool) -> bool {
        let mut busy = false;
        let mut changed = false;
        for (&(key, rev), entry) in self.entries.iter_mut() {
            let mut pending = Vec::new();
            for run in std::mem::take(&mut entry.jobs) {
                let done: Vec<(Request, Option<FaceIso>)> = match run.job.fetch(block) {
                    Poll::Pending => {
                        busy = true;
                        pending.push(run);
                        continue;
                    }
                    Poll::Ready(Some(done)) => done,
                    // Abgebrochen wird nur beim Fallenlassen, dann ist der Auftrag schon fort;
                    // ein verlorener Thread liefert nichts: alle seine Flächen gelten als
                    // gescheitert, bis sich der Stand der Körper ändert.
                    Poll::Ready(None) | Poll::Lost => {
                        run.requests.iter().map(|&r| (r, None)).collect()
                    }
                };
                for (req, iso) in done {
                    let slot = match iso {
                        Some(iso) => Slot::Done(Arc::new(iso)),
                        None => {
                            crate::diag::warn(&format!(
                                "Isocurve job failed for face {:?} of body {key:?} at body \
                                 revision {rev}; skipped until the next geometry change",
                                req.0
                            ));
                            Slot::Failed
                        }
                    };
                    entry.results.insert(req, slot);
                }
                changed = true;
            }
            entry.jobs = pending;
        }
        if changed {
            self.generation += 1;
        }
        busy
    }

    /// Startet einen Auftrag für die Anfragen `requests` des Körpers `i`.
    fn start(&mut self, state: &AppState, i: usize, requests: Vec<Request>) -> Running {
        let solid: Solid = Solid::clone(&state.bodies[i].solid);
        let tol = state.kernel.tolerance;
        let delay = self.delay;
        let fail = self.fail_faces;
        let cancelled = Arc::clone(&self.cancelled);
        self.started += 1;
        let todo = requests.clone();
        let job = Job::spawn(move |p| {
            let cancel = || p.is_cancelled();
            let until = Instant::now() + delay;
            while Instant::now() < until && !cancel() {
                std::thread::sleep(Duration::from_millis(2));
            }
            let mut out = Vec::with_capacity(todo.len());
            for (n, &req) in todo.iter().enumerate() {
                if cancel() {
                    cancelled.fetch_add(1, Ordering::SeqCst);
                    return None;
                }
                let (face, params) = req;
                let run = catch_unwind(AssertUnwindSafe(|| {
                    if fail && n == 0 {
                        panic!("injected isocurve face failure");
                    }
                    face_isocurves(&solid, face, params, &tol, &cancel)
                }));
                match run {
                    Ok(Ok(iso)) => out.push((req, Some(iso))),
                    Ok(Err(IsoError::Cancelled)) if cancel() => {
                        cancelled.fetch_add(1, Ordering::SeqCst);
                        return None;
                    }
                    Ok(Err(_)) | Err(_) => out.push((req, None)),
                }
            }
            Some(out)
        });
        Running { requests, job }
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
        memo.insert(
            owner,
            Memo {
                revision: state.bodies_revision,
                hidden,
                def: def.clone(),
                resolved: resolve_iso(state, def),
            },
        );
    }
}

/// Je Bild aus der Ansicht: Aufträge für fehlende Ergebnisse der sichtbaren Analysen am
/// aktuellen Stand starten, Aufträge ohne Bedarf abbrechen, veraltete Ergebnisse verwerfen,
/// fertige abholen. `true` = es läuft noch ein Auftrag, die Ansicht soll bald neu zeichnen.
pub fn update(state: &mut AppState) -> bool {
    let rev = state.bodies_revision;
    let mut cache = std::mem::take(&mut state.iso_cache);
    // Gebrauchte Anfragen je Körper, in der Reihenfolge der Analysen.
    let mut owners: HashSet<Owner> = HashSet::new();
    let mut wanted: BTreeMap<BodyKey, (usize, Vec<Request>)> = BTreeMap::new();
    for (owner, def) in visible_iso(state) {
        owners.insert(owner);
        resolve_memo(&mut cache.memo, state, owner, def);
        let params = def.params();
        for &(i, face) in &cache.memo[&owner].resolved.items {
            let key = state.document.body_key(state.bodies[i].source);
            let (_, list) = wanted.entry(key).or_insert_with(|| (i, Vec::new()));
            if !list.contains(&(face, params)) {
                list.push((face, params));
            }
        }
    }
    cache.memo.retain(|o, _| owners.contains(o));
    // Veraltete Stände verwerfen (Fallenlassen bricht ihre Aufträge ab).
    let before = cache.entries.len();
    cache.entries.retain(|&(_, r), _| r == rev);
    if cache.entries.len() != before {
        cache.generation += 1;
    }
    // Aufträge abbrechen, von denen nichts mehr gebraucht wird.
    for (&(key, _), entry) in cache.entries.iter_mut() {
        let want = wanted.get(&key).map(|(_, l)| l.as_slice()).unwrap_or(&[]);
        entry
            .jobs
            .retain(|run| run.requests.iter().any(|r| want.contains(r)));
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
            let run = cache.start(state, i, missing);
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
