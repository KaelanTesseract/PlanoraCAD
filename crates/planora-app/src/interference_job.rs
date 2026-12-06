//! Kollision (Interferenz), Paarrechnung ohne Oberfläche: Für ein Körperpaar wird bestimmt, ob es
//! sich durchdringt (mit Überlappungsvolumen und Netz), nur berührt oder frei ist. Der Aufrufer
//! läuft in einem Hintergrund-Job und reicht ein Abbruch-Flag herein.

use crate::state::CHORD_TOLERANCE;
use planora_kernel::Solid;
use planora_kernel::boolean::{
    BoolOp, BooleanError, boolean_cancellable, coincident_contacts_cancellable,
};
use planora_math::{DVec3, Tolerance};
use planora_measure::MassError;
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use std::sync::atomic::{AtomicBool, Ordering};

/// Kleinstes Überlappungsvolumen, das als Durchdringung zählt. Ein Schnitt, dessen Volumen höchstens
/// eine Schicht der Dicke `tol.linear` über einer Fläche von 1 mm² füllt (also `tol.linear` mm³),
/// ist Rechenrauschen einer Berührung und zählt als Berührung, nicht als Überlappung.
pub const MIN_OVERLAP_VOLUME: f64 = 1e-6;

/// Ergebnis der Prüfung eines Körperpaars.
#[derive(Debug, Clone)]
pub enum PairOutcome {
    /// Weder Durchdringung noch (gesuchte) Berührung.
    Clear,
    /// Die Körper durchdringen sich; `mesh` ist das Netz des gemeinsamen Volumens.
    Overlap { volume: f64, mesh: Mesh },
    /// Die Körper berühren sich nur; `outlines` sind die Umrisse der Berührflächen.
    Contact { outlines: Vec<Vec<DVec3>> },
    /// Das Paar ließ sich nicht rechnen (Meldungstext).
    Failed(String),
}

/// Ergebnis samt Hinweis der Berührprüfung.
#[derive(Debug, Clone)]
pub struct PairCheck {
    pub outcome: PairOutcome,
    /// Die Berührprüfung kennt für dieses Paar nicht alle Flächenarten (Ergebnis unvollständig).
    pub contact_unsupported: bool,
}

/// Paare `(i, j)` mit `i < j`, deren um `tol` vergrößerte Rahmen sich überlappen. Alle anderen
/// Paare können sich weder durchdringen noch berühren und werden nie gerechnet.
pub fn candidate_pairs(bounds: &[(DVec3, DVec3)], tol: f64) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for i in 0..bounds.len() {
        for j in (i + 1)..bounds.len() {
            let (amin, amax) = bounds[i];
            let (bmin, bmax) = bounds[j];
            let apart = amin.x - tol > bmax.x
                || bmin.x - tol > amax.x
                || amin.y - tol > bmax.y
                || bmin.y - tol > amax.y
                || amin.z - tol > bmax.z
                || bmin.z - tol > amax.z;
            if !apart {
                out.push((i, j));
            }
        }
    }
    out
}

/// Prüft ein Paar. `include_contacts` schaltet die Suche nach reinen Berührungen ein;
/// `mass_tol` ist die Genauigkeit der Volumenrechnung. `None` heißt abgebrochen.
pub fn check_pair(
    a: &Solid,
    b: &Solid,
    include_contacts: bool,
    mass_tol: f64,
    cancel: &AtomicBool,
) -> Option<PairCheck> {
    let tol = Tolerance::default();
    let mut unsupported = false;
    // Berührprüfung: `Err(None)` = abgebrochen, `Err(Some(text))` = Fehler.
    let contacts = |unsupported: &mut bool| -> Result<Vec<Vec<DVec3>>, Option<String>> {
        match coincident_contacts_cancellable(a, b, &tol, CHORD_TOLERANCE, cancel) {
            Ok(r) => {
                *unsupported = r.unsupported_surfaces;
                Ok(r.outlines)
            }
            Err(BooleanError::Cancelled) => Err(None),
            Err(e) => Err(Some(e.to_string())),
        }
    };
    let finish = |outcome, contact_unsupported| {
        Some(PairCheck {
            outcome,
            contact_unsupported,
        })
    };
    // Ergebnis einer Berührprüfung als Ausgang; ohne Treffer `miss`.
    let contact_outcome = |res: Result<Vec<Vec<DVec3>>, Option<String>>,
                           miss: PairOutcome,
                           unsupported: bool|
     -> Option<PairCheck> {
        match res {
            Ok(outlines) if !outlines.is_empty() && include_contacts => {
                finish(PairOutcome::Contact { outlines }, unsupported)
            }
            Ok(outlines) if !outlines.is_empty() => finish(PairOutcome::Clear, unsupported),
            Ok(_) => finish(miss, unsupported),
            Err(None) => None,
            Err(Some(text)) => finish(PairOutcome::Failed(text), unsupported),
        }
    };

    match boolean_cancellable(a, b, BoolOp::Intersection, &tol, cancel) {
        Ok(common) => {
            let volume = match planora_measure::mass_properties(&common, mass_tol, &|| {
                cancel.load(Ordering::Relaxed)
            }) {
                Ok(m) => m.volume.abs(),
                Err(MassError::Cancelled) => return None,
                Err(e) => return finish(PairOutcome::Failed(format!("{e:?}")), false),
            };
            if volume < MIN_OVERLAP_VOLUME {
                if !include_contacts {
                    return finish(PairOutcome::Clear, false);
                }
                let res = contacts(&mut unsupported);
                return contact_outcome(res, PairOutcome::Clear, unsupported);
            }
            match tessellate(
                &common,
                &TessellationOptions {
                    // Wie die Körpernetze (`AppState::mesh_of` in state.rs).
                    chord_tolerance: CHORD_TOLERANCE,
                },
            ) {
                Ok(mesh) => finish(PairOutcome::Overlap { volume, mesh }, false),
                Err(e) => finish(PairOutcome::Failed(e.to_string()), false),
            }
        }
        Err(BooleanError::Cancelled) => None,
        Err(BooleanError::EmptyResult) => {
            if !include_contacts {
                return finish(PairOutcome::Clear, false);
            }
            let res = contacts(&mut unsupported);
            contact_outcome(res, PairOutcome::Clear, unsupported)
        }
        Err(err @ (BooleanError::AmbiguousContact | BooleanError::ResultInvalid(_))) => {
            let res = contacts(&mut unsupported);
            contact_outcome(res, PairOutcome::Failed(err.to_string()), unsupported)
        }
        Err(err) => finish(PairOutcome::Failed(err.to_string()), false),
    }
}
