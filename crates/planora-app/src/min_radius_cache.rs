//! Kleinster Radius der Minimalradius-Analysen (10f), im Hintergrund gerechnet.
//!
//! Je Körper und Stand der Körperliste (`(BodyKey, bodies_revision)`) läuft ein [`Job`] auf
//! einer Kopie des `Solid`; die Netzpunkte `(u, v)` je Fläche (`Body::mesh.uvs` je `FaceRange`)
//! sind die Startwerte der Suche. Gerechnet wird für alle Minimalradius-Analysen des Dokuments,
//! auch ausgeblendete (für die Eigenschaften), und für die Vorschau des offenen Fensters. Nicht
//! mehr gebrauchte Aufträge werden abgebrochen (Fallenlassen), Ergebnisse eines älteren Stands
//! verworfen. Netzkörper haben keine Flächen und zählen nicht. Das Ergebnis liegt im
//! App-Zustand, nie im Dokument.

use crate::jobs::{Job, Poll};
use crate::mass_cache::body_index;
use crate::state::{AppState, BodyKind};
use planora_drawing::BodyKey;
use planora_i18n::{fmt_len, tr};
use planora_kernel::curvature::{MinRadiusHit, min_radius};
use planora_kernel::{Face, Id, Solid};
use planora_math::DVec2;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Kleinster Radius einer Auswahl von Körpern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadiusStatus {
    /// Keiner der Körper ist (noch) vorhanden.
    NoBodies,
    /// Für mindestens einen Körper läuft die Rechnung noch.
    Computing,
    /// Alle Flächen sind eben (auch: nur Netzkörper).
    Flat,
    /// Kleinster Radius in mm über alle Körper.
    Radius(f64),
    /// Kein echter Radius, aber eine Spitze (Kegelspitze): wie eine scharfe Kante.
    Sharp,
    /// Der Auftrag für mindestens einen Körper ist gescheitert (Panik im Thread); ein neuer
    /// Stand der Körper oder „Erneut versuchen“ ([`retry`]) versucht es erneut.
    Failed,
}

/// Ergebnis eines Auftrags: kleinster Radius in mm oder Spitze, `None` = eben.
type Found = Option<MinRadiusHit>;

/// Netz-Startwerte je Fläche.
type Seeds = Vec<(Id<Face>, Vec<DVec2>)>;

struct Entry {
    /// Laufender Auftrag; sein Ergebnis `None` heißt abgebrochen.
    job: Option<Job<Option<Found>>>,
    /// `None`, solange gerechnet wird.
    result: Option<Found>,
    /// Der Auftrag ist ohne Ergebnis zu Ende gegangen (Panik im Thread).
    failed: bool,
}

#[derive(Default)]
pub struct MinRadiusCache {
    entries: HashMap<(BodyKey, u64), Entry>,
    /// Zahl der gestarteten Aufträge (für Tests).
    pub started: u32,
    /// Nur für Tests: so lange wartet jeder Auftrag (abbrechbar), bevor er rechnet.
    pub delay: Duration,
    /// Zahl der zu Ende gerechneten Aufträge, auch nach dem Verwerfen (für Tests).
    pub computed: Arc<AtomicU32>,
    /// Zahl der Aufträge, die ihren Abbruch bemerkt haben (für Tests).
    pub cancelled: Arc<AtomicU32>,
    /// Nur für Tests: jeder neue Auftrag endet mit einer Panik (verlorener Thread).
    pub fail: bool,
}

impl std::fmt::Debug for MinRadiusCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MinRadiusCache")
            .field("entries", &self.entries.len())
            .field("started", &self.started)
            .finish()
    }
}

impl MinRadiusCache {
    /// Anzahl der gemerkten Einträge (Ergebnisse und laufende Aufträge).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Holt fertige Aufträge ab (mit `block` wartend); `true` = es läuft noch einer.
    fn poll(&mut self, block: bool) -> bool {
        let mut busy = false;
        for (&(key, rev), e) in self.entries.iter_mut() {
            if let Some(job) = &e.job {
                match job.fetch(block) {
                    Poll::Pending => busy = true,
                    Poll::Ready(Some(found)) => {
                        e.result = Some(found);
                        e.job = None;
                    }
                    // Abgebrochen wird nur beim Verwerfen, dann ist der Eintrag schon fort. Ein
                    // verlorener Thread (Panik) liefert keinen Wert; „eben“ wäre falsch, also
                    // zeigt das Feld einen Fehler bis zum nächsten Stand der Körper oder bis
                    // „Erneut versuchen“ ([`retry`]); kein Neustart und kein Neuzeichnen je Bild.
                    Poll::Ready(None) | Poll::Lost => {
                        e.job = None;
                        e.failed = true;
                        crate::diag::warn(&format!(
                            "Minimum radius job failed for body {key:?} at body revision {rev}; \
                             try again from the window or the properties, or change the geometry"
                        ));
                    }
                }
            }
        }
        busy
    }
}

/// Körper (Schlüssel), deren kleinster Radius gebraucht wird: alle Minimalradius-Analysen des
/// Dokuments (auch ausgeblendete) und die Vorschau.
fn wanted(state: &AppState) -> BTreeSet<BodyKey> {
    let mut keys: BTreeSet<BodyKey> = state
        .document
        .materials()
        .analyses
        .iter()
        .filter_map(|a| a.min_radius())
        .flat_map(|d| d.bodies.iter().copied())
        .collect();
    if let Some(p) = &state.min_radius_preview {
        keys.extend(p.def.bodies.iter().copied());
    }
    keys
}

/// Index des B-rep-Körpers `key` (Netzkörper und fehlende: `None`).
fn solid_index(state: &AppState, key: BodyKey) -> Option<usize> {
    body_index(state, key).filter(|&i| state.bodies[i].kind != BodyKind::Mesh)
}

/// Netz-Startwerte des Körpers `i`: je Fläche die `(u, v)` ihrer Netzpunkte.
fn seeds_of(state: &AppState, i: usize) -> Seeds {
    let mesh = &state.bodies[i].mesh;
    if mesh.uvs.len() != mesh.positions.len() {
        return Vec::new();
    }
    mesh.face_ranges
        .iter()
        .map(|r| {
            let first = r.first_index as usize;
            let end = first.saturating_add(r.index_count as usize);
            let mut idx: Vec<u32> = mesh.indices.get(first..end).unwrap_or(&[]).to_vec();
            idx.sort_unstable();
            idx.dedup();
            let uvs = idx
                .into_iter()
                .filter_map(|k| mesh.uvs.get(k as usize).copied())
                .collect();
            (r.face, uvs)
        })
        .collect()
}

impl MinRadiusCache {
    /// Startet einen Auftrag für den Körper `i` auf einer Kopie des Körpers.
    fn start(&mut self, state: &AppState, i: usize) -> Entry {
        let solid: Solid = Solid::clone(&state.bodies[i].solid);
        let seeds = seeds_of(state, i);
        let delay = self.delay;
        let computed = Arc::clone(&self.computed);
        let cancelled = Arc::clone(&self.cancelled);
        let fail = self.fail;
        self.started += 1;
        let job = Job::spawn(move |p| {
            if fail {
                panic!("injected minimum radius job failure");
            }
            let cancel = || p.is_cancelled();
            let until = Instant::now() + delay;
            while Instant::now() < until && !cancel() {
                std::thread::sleep(Duration::from_millis(2));
            }
            let out = if cancel() {
                None
            } else {
                min_radius(&solid, &seeds, &cancel)
                    .ok()
                    .map(|r| r.map(|r| r.hit))
            };
            match out {
                Some(_) => computed.fetch_add(1, Ordering::SeqCst),
                None => cancelled.fetch_add(1, Ordering::SeqCst),
            };
            out
        });
        Entry {
            job: Some(job),
            result: None,
            failed: false,
        }
    }
}

/// Je Bild aus der Ansicht: Aufträge für die gebrauchten Körper am aktuellen Stand starten,
/// nicht mehr gebrauchte abbrechen, veraltete Ergebnisse verwerfen, fertige abholen. `true` = es
/// läuft noch ein Auftrag, die Ansicht soll bald neu zeichnen.
pub fn update(state: &mut AppState) -> bool {
    let rev = state.bodies_revision;
    let want: Vec<(BodyKey, usize)> = wanted(state)
        .into_iter()
        .filter_map(|k| solid_index(state, k).map(|i| (k, i)))
        .collect();
    let mut cache = std::mem::take(&mut state.min_radius_cache);
    // Fallenlassen bricht den Auftrag ab.
    cache
        .entries
        .retain(|&(k, r), _| r == rev && want.iter().any(|&(w, _)| w == k));
    for &(k, i) in &want {
        if !cache.entries.contains_key(&(k, rev)) {
            let e = cache.start(state, i);
            cache.entries.insert((k, rev), e);
        }
    }
    let busy = cache.poll(false);
    state.min_radius_cache = cache;
    busy
}

/// „Erneut versuchen“ (Z-10f-1): verwirft die gescheiterten Aufträge der Körper `bodies` am
/// aktuellen Stand und startet sie sofort neu ([`update`]); Ergebnisse und laufende Aufträge
/// bleiben. Ohne gescheiterten Auftrag ändert sich nichts.
pub fn retry(state: &mut AppState, bodies: &[BodyKey]) {
    let rev = state.bodies_revision;
    state
        .min_radius_cache
        .entries
        .retain(|&(k, r), e| !(r == rev && e.failed && bodies.contains(&k)));
    update(state);
}

/// Wie [`update`], wartet danach auf alle laufenden Aufträge (für Tests).
pub fn settle(state: &mut AppState) {
    update(state);
    state.min_radius_cache.poll(true);
}

/// Kleinster Radius über die Körper `bodies` am aktuellen Stand. Fehlende Körper zählen nicht,
/// Netzkörper zählen als eben.
pub fn status(state: &AppState, bodies: &[BodyKey]) -> RadiusStatus {
    let rev = state.bodies_revision;
    let mut present = false;
    let mut computing = false;
    let mut failed = false;
    let mut best: Option<f64> = None;
    let mut sharp = false;
    for &k in bodies {
        let Some(i) = body_index(state, k) else {
            continue;
        };
        present = true;
        if state.bodies[i].kind == BodyKind::Mesh {
            continue;
        }
        match state.min_radius_cache.entries.get(&(k, rev)) {
            Some(e) if e.failed => failed = true,
            Some(Entry {
                result: Some(Some(MinRadiusHit::Radius(r))),
                ..
            }) => best = Some(best.map_or(*r, |b| b.min(*r))),
            Some(Entry {
                result: Some(Some(MinRadiusHit::Sharp)),
                ..
            }) => sharp = true,
            Some(Entry {
                result: Some(None), ..
            }) => {}
            _ => computing = true,
        }
    }
    if !present {
        RadiusStatus::NoBodies
    } else if computing {
        RadiusStatus::Computing
    } else if failed {
        RadiusStatus::Failed
    } else if let Some(r) = best {
        // Ein echter Radius gewinnt gegen eine Spitze.
        RadiusStatus::Radius(r)
    } else if sharp {
        RadiusStatus::Sharp
    } else {
        RadiusStatus::Flat
    }
}

/// Text des Felds „Kleinster Radius“: Länge, „scharf“ (nur eine Spitze), „–“ (eben, keine
/// Körper), „wird berechnet …“ oder der Hinweis auf eine gescheiterte Rechnung.
pub fn radius_text(status: RadiusStatus) -> String {
    match status {
        RadiusStatus::Radius(r) => fmt_len(r),
        RadiusStatus::Sharp => tr!("min-radius-value-sharp"),
        RadiusStatus::Flat | RadiusStatus::NoBodies => "–".to_string(),
        RadiusStatus::Computing => tr!("min-radius-computing"),
        RadiusStatus::Failed => tr!("min-radius-failed"),
    }
}
