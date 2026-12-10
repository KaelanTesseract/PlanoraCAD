//! Masseneigenschaften der Körper im Hintergrund (Material 10b, Task 5, Spec §8/§10): je Körper
//! (`BodyKey`), Genauigkeit und Körperstand ([`crate::state::Body::stamp`]) ein Ergebnis. Fehlt
//! eines, rechnet ein [`Job`] es auf dem geteilten Körper (`Arc`, keine Kopie); die Oberfläche
//! fragt jedes Bild nach und zeigt bis dahin „rechnet …“, friert also nie ein. Ändert sich ein
//! Körper (anderer Stempel) oder verschwindet er, wird nur sein Ergebnis verworfen und seine
//! Rechnung abgebrochen; die Ergebnisse der übrigen Körper bleiben. Fragt ein Bild einen
//! laufenden Auftrag nicht mehr an (Körper abgewählt), bricht [`MassCache::end_frame`] ihn ab.
//!
//! Gründe ohne Wert stehen als [`MassFailure`] im Ergebnis und werden erst beim Zeichnen
//! übersetzt: Ein Sprachwechsel wirkt sofort, auch für Ergebnisse aus dem Rechen-Thread.
//!
//! Die Werte gelten für Dichte 1 und Millimeter; Material und Einheiten setzt erst die Anzeige
//! ein. Ein Materialwechsel rechnet deshalb nichts neu.
//!
//! B-rep-Körper rechnen genau (`planora_measure::mass_properties`), Netz-Körper aus dem vollen
//! Netz des Dokuments (`planora_mesh::mass_properties`, „≈“). Ein geschlossenes Netz, dessen
//! Dreiecke alle nach innen zeigen (negatives Volumen), gilt als derselbe Körper: Volumen und
//! Trägheit werden umgedreht (der Schwerpunkt bleibt richtig, er ist Moment durch Volumen).
//! Anders die B-rep-Rechnung: dort meldet eine Schale mit Volumen ≤ 0 „kein geschlossener
//! Körper“ (`MassError::NotSolid`). Ein offenes Netz liefert nur Fläche und Rahmen
//! ([`MassState::Open`]).

use crate::jobs::{Job, Poll};
use crate::state::{AppState, BodyKind};
use planora_drawing::BodyKey;
use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_material::Accuracy;
use planora_math::DVec3;
use planora_measure::{BodyMass, MassError};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Stand der Rechnung eines Körpers.
#[derive(Clone, Debug, PartialEq)]
pub enum MassState {
    /// Läuft noch („rechnet …“).
    Pending,
    /// Genau aus der B-rep-Geometrie (Dichte 1, mm). `reached == false`: Zielgenauigkeit auf
    /// einer Fläche nicht erreicht („nicht erreicht“).
    Exact(BodyMass),
    /// Aus dem Netz gerechnet („≈“), Netz geschlossen.
    Approx(BodyMass),
    /// Netz ist nicht geschlossen: Fläche und Rahmen (aus dem Netz) sind bekannt, Volumen,
    /// Masse, Schwerpunkt und Trägheit nicht („–“).
    Open { area: f64, bbox: (DVec3, DVec3) },
    /// Keine Werte („–“) mit Grund ([`MassFailure::text`] beim Zeichnen).
    Failed(MassFailure),
}

/// Grund, aus dem ein Körper keine Masseneigenschaften hat. Nur der Schlüssel; der Text entsteht
/// beim Zeichnen ([`MassFailure::text`]) in der Sprache der Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MassFailure {
    /// Den Körper gibt es nicht mehr.
    BodyGone,
    /// Die Rechnung wurde abgebrochen oder ihr Thread ging verloren.
    Failed,
    /// Kein geschlossener Körper (`MassError::NotSolid`).
    NotSolid,
    /// Eine Fläche lässt sich nicht integrieren (`MassError::NotMeasurable`), oder die Netzwerte
    /// sind nicht brauchbar.
    NotMeasurable,
}

impl MassFailure {
    /// Text in der aktuellen Sprache.
    pub fn text(self) -> String {
        match self {
            MassFailure::BodyGone => tr!("properties-body-gone"),
            MassFailure::Failed => tr!("properties-failed"),
            MassFailure::NotSolid => tr!("properties-not-solid"),
            MassFailure::NotMeasurable => tr!("properties-not-measurable"),
        }
    }

    /// Abbildung der Fehler des Messkerns: `NotSolid` → [`MassFailure::NotSolid`],
    /// `NotMeasurable` → [`MassFailure::NotMeasurable`]; ein Abbruch hat kein Ergebnis (`None`).
    pub fn from_error(e: MassError) -> Option<MassFailure> {
        match e {
            MassError::Cancelled => None,
            MassError::NotSolid => Some(MassFailure::NotSolid),
            MassError::NotMeasurable => Some(MassFailure::NotMeasurable),
        }
    }
}

impl MassState {
    pub fn is_pending(&self) -> bool {
        matches!(self, MassState::Pending)
    }
}

/// Was ein Auftrag rechnet: der geteilte Körper (ändert der Benutzer den Körper, entsteht ein
/// neuer `Arc`; der alte bleibt für den Auftrag unverändert).
enum Input {
    Solid(Arc<Solid>),
    Mesh(Arc<ExchangeMesh>, MeshTransform),
}

struct Entry {
    /// Stempel des Körpers, für den das Ergebnis gilt.
    stamp: u64,
    job: Option<Job<Option<MassState>>>,
    result: MassState,
}

/// Wie ein Auftrag geendet hat (Testprotokoll, [`MassCache::job_log`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MassJobEnd {
    pub body: BodyKey,
    pub accuracy: Accuracy,
    pub cancelled: bool,
}

/// So viele Auftragsenden hält das Testprotokoll, die ältesten fallen heraus.
const JOB_LOG_MAX: usize = 64;

/// Ergebnisse und laufende Aufträge je `(Körper, Genauigkeit)`, jeweils für den Stempel des
/// Körpers.
#[derive(Default)]
pub struct MassCache {
    entries: HashMap<(BodyKey, Accuracy), Entry>,
    /// Stand der Körperliste ([`AppState::bodies_revision`]), zu dem die Einträge zuletzt gegen
    /// die Stempel der Körper geprüft wurden.
    checked: Option<u64>,
    /// Seit dem letzten [`MassCache::end_frame`] angefragte Einträge.
    asked: HashSet<(BodyKey, Accuracy)>,
    log: Arc<Mutex<Vec<MassJobEnd>>>,
    /// Genauigkeit aus der Einstellung (`config.json`, `materials.accuracy`); das
    /// Eigenschaftenfeld rechnet mit ihr. Der Arbeitsbereich setzt sie je Bild.
    pub accuracy: Accuracy,
    /// Wartezeit vor jeder Rechnung (nur für Tests: „rechnet …“ sicher sehen).
    pub delay: Duration,
}

impl std::fmt::Debug for MassCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MassCache")
            .field("entries", &self.entries.len())
            .field("accuracy", &self.accuracy)
            .finish()
    }
}

/// Index des Körpers `key` in `state.bodies`.
pub fn body_index(state: &AppState, key: BodyKey) -> Option<usize> {
    state
        .bodies
        .iter()
        .position(|b| state.document.body_key(b.source) == key)
}

impl MassCache {
    /// Ergebnis für den Körper `key` bei Genauigkeit `acc`; fehlt es, startet die Rechnung und
    /// das Ergebnis ist [`MassState::Pending`]. Ein Körper, den es nicht mehr gibt, liefert
    /// [`MassState::Failed`].
    pub fn get(&mut self, state: &AppState, key: BodyKey, acc: Accuracy) -> MassState {
        self.forget_changed(state);
        // Laufende Aufträge desselben Körpers mit anderer Genauigkeit sind verwaist (die
        // Genauigkeit wurde gewechselt): verwerfen, damit sie nicht weiterrechnen.
        self.entries
            .retain(|&(k, a), e| !(k == key && a != acc && e.job.is_some()));
        self.asked.insert((key, acc));
        if let Some(e) = self.entries.get_mut(&(key, acc)) {
            poll_entry(e, false);
            return e.result.clone();
        }
        let Some((stamp, input)) = body_index(state, key).and_then(|i| input_of(state, i)) else {
            return MassState::Failed(MassFailure::BodyGone);
        };
        let delay = self.delay;
        let log = Arc::clone(&self.log);
        let job = Job::spawn(move |p| {
            let cancel = || p.is_cancelled();
            let end = std::time::Instant::now() + delay;
            while std::time::Instant::now() < end && !cancel() {
                std::thread::sleep(Duration::from_millis(2));
            }
            let r = compute(input, acc, &cancel);
            if let Ok(mut l) = log.lock() {
                if l.len() >= JOB_LOG_MAX {
                    l.remove(0);
                }
                l.push(MassJobEnd {
                    body: key,
                    accuracy: acc,
                    cancelled: r.is_none(),
                });
            }
            r
        });
        let mut e = Entry {
            stamp,
            job: Some(job),
            result: MassState::Pending,
        };
        poll_entry(&mut e, false);
        let result = e.result.clone();
        self.entries.insert((key, acc), e);
        result
    }

    /// Einmal je Bild (vor den Anfragen des nächsten Bilds): Laufende Aufträge, die seit dem
    /// letzten Aufruf niemand angefragt hat (Körper abgewählt, Fenster zu), werden abgebrochen
    /// und verworfen. Fertige Ergebnisse bleiben.
    pub fn end_frame(&mut self) {
        let asked = std::mem::take(&mut self.asked);
        self.entries
            .retain(|k, e| e.job.is_none() || asked.contains(k));
    }

    /// Nur für die Tests: wie die letzten Aufträge geendet haben (höchstens 64).
    #[doc(hidden)]
    pub fn job_log(&self) -> Vec<MassJobEnd> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }

    /// Nach einer Neuberechnung (neuer Stand der Körperliste): Einträge verwerfen, deren Körper
    /// fehlt oder einen anderen Stempel hat (Fallenlassen bricht ihre Aufträge ab). Die übrigen
    /// bleiben, auch ihre laufenden Aufträge.
    fn forget_changed(&mut self, state: &AppState) {
        if self.checked == Some(state.bodies_revision) {
            return;
        }
        self.checked = Some(state.bodies_revision);
        let stamps: HashMap<BodyKey, u64> = state
            .bodies
            .iter()
            .map(|b| (state.document.body_key(b.source), b.stamp))
            .collect();
        self.entries
            .retain(|(k, _), e| stamps.get(k) == Some(&e.stamp));
    }

    /// Läuft noch eine Rechnung? (Die Oberfläche zeichnet dann bald neu.) Fragt jeden Auftrag
    /// nicht wartend ab, damit auch ein fertiger Auftrag, den kein Bild mehr anfragt, nicht
    /// für immer als laufend gilt.
    pub fn busy(&mut self) -> bool {
        let mut busy = false;
        for e in self.entries.values_mut() {
            poll_entry(e, false);
            busy |= e.job.is_some();
        }
        busy
    }

    /// Wartet, bis alle laufenden Rechnungen fertig sind (Tests und Abläufe ohne Fenster).
    pub fn settle(&mut self) {
        for e in self.entries.values_mut() {
            poll_entry(e, true);
        }
    }

    /// Anzahl der gemerkten Einträge (Ergebnisse und laufende Aufträge).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Holt das Ergebnis eines laufenden Auftrags ab (mit `block` wartend).
fn poll_entry(e: &mut Entry, block: bool) {
    let Some(job) = &e.job else {
        return;
    };
    match job.fetch(block) {
        Poll::Pending => {}
        Poll::Ready(Some(r)) => {
            e.result = r;
            e.job = None;
        }
        // Abgebrochen (kommt nur beim Verwerfen vor) oder Thread verloren.
        Poll::Ready(None) | Poll::Lost => {
            e.result = MassState::Failed(MassFailure::Failed);
            e.job = None;
        }
    }
}

/// Stempel und geteilter Körper `i` für den Auftrag: B-rep oder das volle Netz des Dokuments
/// (nicht die Vorschau der Ansicht).
fn input_of(state: &AppState, i: usize) -> Option<(u64, Input)> {
    let b = state.bodies.get(i)?;
    let input = if b.kind == BodyKind::Mesh {
        let (mesh, place) = state.document.mesh_body(b.source.feature)?;
        Input::Mesh(Arc::clone(mesh), place)
    } else {
        Input::Solid(Arc::clone(&b.solid))
    };
    Some((b.stamp, input))
}

/// Rechnet einen Körper; `None`, wenn abgebrochen.
fn compute(input: Input, acc: Accuracy, cancel: &dyn Fn() -> bool) -> Option<MassState> {
    match input {
        Input::Solid(solid) => {
            match planora_measure::mass_properties(&solid, acc.tolerance(), cancel) {
                Ok(m) => Some(MassState::Exact(m)),
                Err(e) => MassFailure::from_error(e).map(MassState::Failed),
            }
        }
        Input::Mesh(mesh, place) => {
            if cancel() {
                return None;
            }
            Some(mesh_state(&planora_mesh::mass_properties(
                &mesh.placed(&place),
            )))
        }
    }
}

/// Ergebnis aus den Netzwerten: offen → nur Fläche und Rahmen; nach innen gekehrt → umgedreht.
pub fn mesh_state(p: &planora_mesh::MassProperties) -> MassState {
    if !p.closed {
        return MassState::Open {
            area: p.surface_area,
            bbox: p.bbox,
        };
    }
    let finite = p.volume.is_finite()
        && p.surface_area.is_finite()
        && p.centroid.is_finite()
        && p.inertia_cm.to_cols_array().iter().all(|x| x.is_finite());
    // Gleiche Schwelle wie `planora_mesh::mass_properties`: darunter setzt es den Schwerpunkt
    // in den Ursprung, ein „≈“-Wert wäre dann falsch.
    if !finite || p.volume.abs() <= 1e-12 {
        return MassState::Failed(MassFailure::NotMeasurable);
    }
    let sign = p.volume.signum();
    MassState::Approx(BodyMass {
        volume: p.volume * sign,
        area: p.surface_area,
        centroid: p.centroid,
        inertia_cm: p.inertia_cm * sign,
        bbox: p.bbox,
        reached: true,
    })
}
