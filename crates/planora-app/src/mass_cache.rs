//! Masseneigenschaften der Körper im Hintergrund (Material 10b, Task 5, Spec §8/§10): je Körper
//! (`BodyKey`), Genauigkeit und Stand der Körperliste ein Ergebnis. Fehlt eines, rechnet ein
//! [`Job`] es auf einer Kopie des Körpers; die Oberfläche fragt jedes Bild nach und zeigt bis
//! dahin „rechnet …“, friert also nie ein. Ändert sich die Geometrie (neuer Stand), werden alle
//! alten Ergebnisse verworfen und laufende Rechnungen abgebrochen.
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
use std::collections::HashMap;
use std::sync::Arc;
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
    /// Keine Werte („–“) mit Grund in der Sprache der Oberfläche.
    Failed(String),
}

impl MassState {
    pub fn is_pending(&self) -> bool {
        matches!(self, MassState::Pending)
    }
}

/// Was ein Auftrag rechnet (eine Kopie, damit der Körper weiter bearbeitet werden kann).
enum Input {
    Solid(Box<Solid>),
    Mesh(Arc<ExchangeMesh>, MeshTransform),
}

struct Entry {
    rev: u64,
    job: Option<Job<Option<MassState>>>,
    result: MassState,
}

/// Ergebnisse und laufende Aufträge je `(Körper, Genauigkeit)` für den aktuellen Stand
/// ([`AppState::bodies_revision`]).
#[derive(Default)]
pub struct MassCache {
    entries: HashMap<(BodyKey, Accuracy), Entry>,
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
        let rev = state.bodies_revision;
        // Ergebnisse eines älteren Stands verwerfen (Fallenlassen bricht ihre Aufträge ab).
        // Laufende Aufträge desselben Körpers mit anderer Genauigkeit sind verwaist (die
        // Genauigkeit wurde gewechselt): verwerfen, damit sie nicht weiterrechnen.
        self.entries
            .retain(|&(k, a), e| e.rev == rev && !(k == key && a != acc && e.job.is_some()));
        if let Some(e) = self.entries.get_mut(&(key, acc)) {
            poll_entry(e, false);
            return e.result.clone();
        }
        let Some(input) = body_index(state, key).and_then(|i| input_of(state, i)) else {
            return MassState::Failed(tr!("properties-body-gone"));
        };
        let delay = self.delay;
        let job = Job::spawn(move |p| {
            let cancel = || p.is_cancelled();
            let end = std::time::Instant::now() + delay;
            while std::time::Instant::now() < end && !cancel() {
                std::thread::sleep(Duration::from_millis(2));
            }
            compute(input, acc, &cancel)
        });
        let mut e = Entry {
            rev,
            job: Some(job),
            result: MassState::Pending,
        };
        poll_entry(&mut e, false);
        let result = e.result.clone();
        self.entries.insert((key, acc), e);
        result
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
            e.result = MassState::Failed(tr!("properties-failed"));
            e.job = None;
        }
    }
}

/// Kopie des Körpers `i` für den Auftrag: B-rep oder das volle Netz des Dokuments (nicht die
/// Vorschau der Ansicht).
fn input_of(state: &AppState, i: usize) -> Option<Input> {
    let b = state.bodies.get(i)?;
    if b.kind == BodyKind::Mesh {
        let (mesh, place) = state.document.mesh_body(b.source.feature)?;
        Some(Input::Mesh(Arc::clone(mesh), place))
    } else {
        Some(Input::Solid(Box::new(b.solid.clone())))
    }
}

/// Rechnet einen Körper; `None`, wenn abgebrochen.
fn compute(input: Input, acc: Accuracy, cancel: &dyn Fn() -> bool) -> Option<MassState> {
    match input {
        Input::Solid(solid) => {
            match planora_measure::mass_properties(&solid, acc.tolerance(), cancel) {
                Ok(m) => Some(MassState::Exact(m)),
                Err(MassError::Cancelled) => None,
                Err(MassError::NotSolid) => Some(MassState::Failed(tr!("properties-not-solid"))),
                Err(MassError::NotMeasurable) => {
                    Some(MassState::Failed(tr!("properties-not-measurable")))
                }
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
        return MassState::Failed(tr!("properties-not-measurable"));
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
