//! Kollision (Interferenz), Paarrechnung ohne Oberfläche: Für ein Körperpaar wird bestimmt, ob es
//! sich durchdringt (mit Überlappungsvolumen und Netz), nur berührt oder frei ist. Der Aufrufer
//! läuft in einem Hintergrund-Job und reicht ein Abbruch-Flag herein.

use crate::state::CHORD_TOLERANCE;
use planora_i18n::tr;
use planora_kernel::Solid;
use planora_kernel::boolean::{
    BoolOp, BooleanError, ContactReport, boolean_cancellable, coincident_contacts_cancellable,
};
use planora_math::{DVec3, Tolerance};
use planora_measure::MassError;
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use std::sync::atomic::{AtomicBool, Ordering};

/// Kleinstes Überlappungsvolumen, das als Durchdringung zählt. Der Wert entspricht
/// `Tolerance::default().linear` (1e-6; nicht `const`-auswertbar, daher ein Test, der die
/// Gleichheit prüft): Ein Schnitt, der höchstens eine Schicht dieser Dicke über 1 mm² füllt, ist
/// Rechenrauschen einer Berührung und zählt als Berührung, nicht als Überlappung.
pub const MIN_OVERLAP_VOLUME: f64 = 1e-6;

/// Ergebnis der Prüfung eines Körperpaars.
#[derive(Debug, Clone)]
pub enum PairOutcome {
    /// Weder Durchdringung noch (gesuchte) Berührung.
    Clear,
    /// Die Körper durchdringen sich; `mesh` ist das Netz des gemeinsamen Volumens (leer, wenn
    /// es sich nicht vernetzen ließ; das Volumen gilt trotzdem).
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

/// Ergebnis der Berührprüfung: `Err(None)` heißt abgebrochen, `Err(Some(text))` Fehler.
type ContactResult = Result<ContactReport, Option<String>>;

/// Ergebnis einer Berührprüfung als Ausgang des Paars. Treffer: mit Option `Contact`, sonst
/// `Clear`; kein Treffer: `miss`. `None` heißt abgebrochen.
fn contact_outcome(
    res: ContactResult,
    include_contacts: bool,
    miss: PairOutcome,
) -> Option<PairCheck> {
    let report = match res {
        Ok(r) => r,
        Err(None) => return None,
        Err(Some(text)) => {
            return Some(PairCheck {
                outcome: PairOutcome::Failed(text),
                contact_unsupported: false,
            });
        }
    };
    let outcome = if report.outlines.is_empty() {
        miss
    } else if include_contacts {
        PairOutcome::Contact {
            outlines: report.outlines,
        }
    } else {
        PairOutcome::Clear
    };
    Some(PairCheck {
        outcome,
        // Ohne Option werden keine Berührungen gesucht: dann auch kein Hinweis auf Lücken.
        contact_unsupported: include_contacts && report.unsupported_surfaces,
    })
}

/// Ausgang des Paars, wenn die Verschneidung mit `err` endete. Die Berührprüfung `contacts` läuft
/// nur, wenn der Fehler sie braucht: `EmptyResult` nur mit Option, `AmbiguousContact` und
/// `ResultInvalid` immer (Spec); alles andere ist `Failed`. `None` heißt abgebrochen.
fn outcome_for_error(
    err: BooleanError,
    include_contacts: bool,
    contacts: impl FnOnce() -> ContactResult,
) -> Option<PairCheck> {
    match err {
        BooleanError::Cancelled => None,
        BooleanError::EmptyResult if !include_contacts => Some(PairCheck {
            outcome: PairOutcome::Clear,
            contact_unsupported: false,
        }),
        BooleanError::EmptyResult => contact_outcome(contacts(), true, PairOutcome::Clear),
        BooleanError::AmbiguousContact | BooleanError::ResultInvalid(_) => contact_outcome(
            contacts(),
            include_contacts,
            PairOutcome::Failed(err.to_string()),
        ),
        err => Some(PairCheck {
            outcome: PairOutcome::Failed(err.to_string()),
            contact_unsupported: false,
        }),
    }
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
    let contacts = || -> ContactResult {
        match coincident_contacts_cancellable(a, b, &tol, CHORD_TOLERANCE, cancel) {
            Ok(r) => Ok(r),
            Err(BooleanError::Cancelled) => Err(None),
            Err(e) => Err(Some(e.to_string())),
        }
    };
    let failed = |text: String| {
        Some(PairCheck {
            outcome: PairOutcome::Failed(text),
            contact_unsupported: false,
        })
    };
    let common = match boolean_cancellable(a, b, BoolOp::Intersection, &tol, cancel) {
        Ok(common) => common,
        Err(err) => return outcome_for_error(err, include_contacts, contacts),
    };
    let volume = match planora_measure::mass_properties(&common, mass_tol, &|| {
        cancel.load(Ordering::Relaxed)
    }) {
        Ok(m) => m.volume.abs(),
        Err(MassError::Cancelled) => return None,
        Err(_) => return failed(tr!("plugin-model-not-measurable")),
    };
    if volume < MIN_OVERLAP_VOLUME {
        // Rechenrauschen einer Berührung: wie `EmptyResult` behandeln.
        return outcome_for_error(BooleanError::EmptyResult, include_contacts, contacts);
    }
    match tessellate(
        &common,
        &TessellationOptions {
            // Wie die Körpernetze (`AppState::mesh_of` in state.rs).
            chord_tolerance: CHORD_TOLERANCE,
        },
    ) {
        Ok(mesh) => overlap(volume, mesh),
        // Das Volumen ist bekannt: die Zeile zeigt es, die Anzeige hat nur nichts zu zeichnen.
        Err(_) => overlap(volume, Mesh::default()),
    }
}

/// Durchdringung mit Volumen und Netz.
fn overlap(volume: f64, mesh: Mesh) -> Option<PairCheck> {
    Some(PairCheck {
        outcome: PairOutcome::Overlap { volume, mesh },
        contact_unsupported: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(n: usize, unsupported: bool) -> ContactResult {
        Ok(ContactReport {
            outlines: vec![vec![DVec3::ZERO]; n],
            unsupported_surfaces: unsupported,
        })
    }

    #[test]
    fn min_overlap_volume_equals_default_tolerance() {
        assert_eq!(MIN_OVERLAP_VOLUME, Tolerance::default().linear);
    }

    #[test]
    fn ambiguous_contact_with_hit_is_clear_without_option() {
        let r =
            outcome_for_error(BooleanError::AmbiguousContact, false, || report(1, false)).unwrap();
        assert!(matches!(r.outcome, PairOutcome::Clear));
    }

    #[test]
    fn ambiguous_contact_with_hit_is_contact_with_option() {
        let r =
            outcome_for_error(BooleanError::AmbiguousContact, true, || report(1, false)).unwrap();
        assert!(matches!(r.outcome, PairOutcome::Contact { .. }));
    }

    #[test]
    fn result_invalid_without_hit_is_failed() {
        for include in [false, true] {
            let r = outcome_for_error(BooleanError::ResultInvalid("x".into()), include, || {
                report(0, false)
            })
            .unwrap();
            assert!(
                matches!(r.outcome, PairOutcome::Failed(_)),
                "include {include}"
            );
        }
    }

    #[test]
    fn unsupported_surfaces_are_passed_on() {
        let r =
            outcome_for_error(BooleanError::AmbiguousContact, true, || report(1, true)).unwrap();
        assert!(r.contact_unsupported);
        let r = outcome_for_error(BooleanError::EmptyResult, true, || report(0, true)).unwrap();
        assert!(r.contact_unsupported);
        assert!(matches!(r.outcome, PairOutcome::Clear));
    }

    #[test]
    fn unsupported_surfaces_without_option_give_no_hint() {
        // Ohne Option läuft die Berührprüfung bei `AmbiguousContact` trotzdem, der Hinweis
        // „Berührungen … werden nicht erkannt“ wäre aber irreführend.
        for n in [0, 1] {
            let r = outcome_for_error(BooleanError::AmbiguousContact, false, || report(n, true))
                .unwrap();
            assert!(!r.contact_unsupported, "hits {n}");
        }
    }

    #[test]
    fn empty_result_without_option_does_not_check_contacts() {
        let r = outcome_for_error(BooleanError::EmptyResult, false, || {
            panic!("contact check must not run")
        })
        .unwrap();
        assert!(matches!(r.outcome, PairOutcome::Clear));
    }

    #[test]
    fn cancelled_and_other_errors() {
        assert!(outcome_for_error(BooleanError::Cancelled, true, || report(0, false)).is_none());
        assert!(outcome_for_error(BooleanError::AmbiguousContact, true, || Err(None)).is_none());
        let r = outcome_for_error(BooleanError::TooExpensive, true, || {
            panic!("contact check must not run")
        })
        .unwrap();
        assert!(matches!(r.outcome, PairOutcome::Failed(_)));
    }
}
