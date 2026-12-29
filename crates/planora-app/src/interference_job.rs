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

/// Dicke der Rauschschicht einer Berührung (mm): 10 × `Tolerance::default().linear`.
pub const OVERLAP_LAYER: f64 = 1e-5;

/// Kleinstes Überlappungsvolumen eines Paars: `MIN_OVERLAP_VOLUME`, mindestens aber
/// `OVERLAP_LAYER` × Fläche der zwei größten Kanten des Schnittquaders beider Hüllquader. Große
/// Körper, die mit einer Fläche aufeinanderliegen, erzeugen Rauschen entlang der ganzen Fläche; die
/// Schwelle wächst deshalb mit der gemeinsamen Fläche, ein kleiner Stift in einem großen Block
/// bleibt eine Durchdringung.
pub fn overlap_threshold(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> f64 {
    let size = (a.1.min(b.1) - a.0.max(b.0)).max(DVec3::ZERO);
    // Fläche der zwei größten Kanten = Produkt aller drei geteilt durch die kleinste.
    let mut edges = [size.x, size.y, size.z];
    edges.sort_by(f64::total_cmp);
    (OVERLAP_LAYER * edges[1] * edges[2]).max(MIN_OVERLAP_VOLUME)
}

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
    /// Mindestens ein Netzkörper durchdringt den anderen Körper; ein Volumen gibt es nicht.
    MeshOverlap,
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

/// Fehler der Verschneidung, die nicht Leerergebnis, Berührung oder Abbruch sind: Für sie gibt es
/// den Ersatzweg über Differenz oder Vereinigung.
fn needs_fallback(err: &BooleanError) -> bool {
    !matches!(
        err,
        BooleanError::Cancelled
            | BooleanError::EmptyResult
            | BooleanError::AmbiguousContact
            | BooleanError::ResultInvalid(_)
    )
}

/// Ersatzweg, wenn der Schnitt scheitert: V(A) − V(A∖B), sonst V(A) + V(B) − V(A∪B).
/// `None`: Kein Weg rechnet.
fn fallback_volume(
    vol_a: f64,
    vol_b: f64,
    difference: impl FnOnce() -> Option<f64>,
    union: impl FnOnce() -> Option<f64>,
) -> Option<f64> {
    if let Some(rest) = difference() {
        return Some((vol_a - rest).max(0.0));
    }
    union().map(|all| (vol_a + vol_b - all).max(0.0))
}

/// Genauigkeit und Schwelle des Ersatzwegs. `mass_tol` ist relativ: Der Fehler einer Differenz
/// oder Vereinigung liegt bei etwa `tol` × (Summe der Volumina) und darf die Schwelle nicht
/// erreichen. Die Genauigkeit wird so eng, dass er höchstens `min_volume / 10` beträgt (nicht
/// unter 1e-12); reicht das bei sehr großen Körpern nicht, hebt die Schwelle sich auf das
/// Zehnfache des Fehlers. Rückgabe: `(Genauigkeit, Schwelle)`.
fn fallback_limits(mass_tol: f64, total: f64, min_volume: f64) -> (f64, f64) {
    let tol = (min_volume / (10.0 * total.max(f64::MIN_POSITIVE)))
        .min(mass_tol)
        .max(1e-12);
    (tol, min_volume.max(10.0 * tol * total))
}

/// Prüft ein Paar. `include_contacts` schaltet die Suche nach reinen Berührungen ein;
/// `mass_tol` ist die Genauigkeit der Volumenrechnung; Überlappungen unter `min_volume` zählen als
/// Berührung (siehe [`overlap_threshold`]). `None` heißt abgebrochen.
pub fn check_pair(
    a: &Solid,
    b: &Solid,
    include_contacts: bool,
    mass_tol: f64,
    min_volume: f64,
    cancel: &AtomicBool,
) -> Option<PairCheck> {
    check(a, b, include_contacts, mass_tol, min_volume, cancel, true)
}

/// Das Volumen des gemeinsamen Raums von `a` und `b` nach denselben Regeln wie [`check_pair`], ohne
/// Netz: Eine Berührung zählt 0. `Err(None)`: abgebrochen; `Err(Some(Text))`: nicht zu rechnen.
pub fn overlap_volume(
    a: &Solid,
    b: &Solid,
    mass_tol: f64,
    min_volume: f64,
    cancel: &AtomicBool,
) -> Result<f64, Option<String>> {
    let found = check(a, b, false, mass_tol, min_volume, cancel, false).ok_or(None)?;
    match found.outcome {
        PairOutcome::Overlap { volume, .. } => Ok(volume),
        PairOutcome::Failed(text) => Err(Some(text)),
        PairOutcome::Clear | PairOutcome::Contact { .. } | PairOutcome::MeshOverlap => Ok(0.0),
    }
}

/// [`check_pair`]; ohne `with_mesh` bleibt das Netz einer Überlappung leer.
fn check(
    a: &Solid,
    b: &Solid,
    include_contacts: bool,
    mass_tol: f64,
    min_volume: f64,
    cancel: &AtomicBool,
    with_mesh: bool,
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
    let aborted = || cancel.load(Ordering::Relaxed);
    let volume_of = |solid: &Solid, tol: f64| -> Result<f64, Option<MassError>> {
        match planora_measure::mass_properties(solid, tol, &aborted) {
            Ok(m) => Ok(m.volume.abs()),
            Err(MassError::Cancelled) => Err(None),
            Err(e) => Err(Some(e)),
        }
    };
    let common = match boolean_cancellable(a, b, BoolOp::Intersection, &tol, cancel) {
        Ok(common) => common,
        Err(err) if needs_fallback(&err) => {
            // Ersatzvolumen: Der Schnitt ließ sich nicht bilden, die Volumina der Körper und
            // ihrer Differenz oder Vereinigung rechnen aber meist.
            let (Ok(va), Ok(vb)) = (volume_of(a, mass_tol), volume_of(b, mass_tol)) else {
                return if aborted() {
                    None
                } else {
                    failed(err.to_string())
                };
            };
            // Der kleinere Körper ist A: Der Fehler der Differenz hängt an den Volumina.
            let (small, big) = if va <= vb { (a, b) } else { (b, a) };
            let (tol_fb, threshold) = fallback_limits(mass_tol, va + vb, min_volume);
            let (Ok(vol_a), Ok(vol_b)) = (volume_of(small, tol_fb), volume_of(big, tol_fb)) else {
                return if aborted() {
                    None
                } else {
                    failed(err.to_string())
                };
            };
            let part = |op: BoolOp| {
                match boolean_cancellable(small, big, op, &tol, cancel) {
                    Ok(s) => volume_of(&s, tol_fb).ok(),
                    // `A∖B` ohne Rest zählt als Volumen 0.
                    Err(BooleanError::EmptyResult) if op == BoolOp::Difference => Some(0.0),
                    Err(_) => None,
                }
            };
            let volume = fallback_volume(
                vol_a,
                vol_b,
                || part(BoolOp::Difference),
                || part(BoolOp::Union),
            );
            if aborted() {
                return None;
            }
            return match volume {
                Some(v) if v >= threshold => overlap(v, Mesh::default()),
                Some(_) => outcome_for_error(BooleanError::EmptyResult, include_contacts, contacts),
                None => failed(err.to_string()),
            };
        }
        Err(err) => return outcome_for_error(err, include_contacts, contacts),
    };
    let volume = match volume_of(&common, mass_tol) {
        Ok(v) => v,
        Err(None) => return None,
        Err(Some(_)) => return failed(tr!("plugin-model-not-measurable")),
    };
    if volume < min_volume {
        // Rechenrauschen einer Berührung: wie `EmptyResult` behandeln.
        return outcome_for_error(BooleanError::EmptyResult, include_contacts, contacts);
    }
    if !with_mesh {
        return overlap(volume, Mesh::default());
    }
    match tessellate(
        &common,
        &TessellationOptions {
            // Wie die Körpernetze (`AppState::mesh_of` in state.rs).
            chord_tolerance: CHORD_TOLERANCE,
        },
    ) {
        Ok(mesh) => overlap(volume, mesh),
        // Das Volumen ist bekannt: die Zeile zeigt es, die Anzeige hat nichts zu zeichnen.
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

    fn cube(min: f64, max: f64) -> (DVec3, DVec3) {
        (DVec3::splat(min), DVec3::splat(max))
    }

    #[test]
    fn overlap_threshold_grows_with_the_shared_box() {
        let wide_a = (DVec3::ZERO, DVec3::new(1000.0, 1000.0, 1000.0));
        let wide_b = (
            DVec3::new(1000.0, 0.0, 0.0),
            DVec3::new(2000.0, 1000.0, 1000.0),
        );
        assert!((overlap_threshold(wide_a, wide_b) - 10.0).abs() < 1e-12);
        assert!((overlap_threshold(cube(0.0, 1.0), cube(0.0, 1.0)) - 1e-5).abs() < 1e-15);
        assert_eq!(
            overlap_threshold(cube(0.0, 1.0), cube(5.0, 6.0)),
            MIN_OVERLAP_VOLUME
        );
        let pin = cube(500.0, 501.0);
        assert!((overlap_threshold(cube(0.0, 1000.0), pin) - 1e-5).abs() < 1e-15);
    }

    #[test]
    fn overlap_layer_is_ten_default_tolerances() {
        assert!((OVERLAP_LAYER - 10.0 * Tolerance::default().linear).abs() < 1e-15);
    }

    #[test]
    fn fallback_limits_tighten_with_large_volumes() {
        // Kleine Körper: die Einstellung genügt, die Schwelle bleibt.
        assert_eq!(fallback_limits(1e-9, 1.0, 1e-6), (1e-9, 1e-6));
        // Großer Körper: engere Genauigkeit, Fehler (tol × V) höchstens ein Zehntel der Schwelle.
        let (tol, threshold) = fallback_limits(1e-6, 1e4, 1e-6);
        assert!(tol < 1e-6 && tol * 1e4 <= 1e-6 / 10.0 * 1.0001, "tol {tol}");
        assert_eq!(threshold, 1e-6);
        // Riesiger Körper: Untergrenze der Genauigkeit, die Schwelle steigt über den Fehler.
        let (tol, threshold) = fallback_limits(1e-6, 1e12, 1e-6);
        assert_eq!(tol, 1e-12);
        assert!(threshold >= 10.0 * tol * 1e12);
    }

    #[test]
    fn fallback_takes_difference_then_union() {
        assert_eq!(
            fallback_volume(10.0, 8.0, || Some(4.0), || unreachable!("union not needed")),
            Some(6.0)
        );
        assert_eq!(
            fallback_volume(10.0, 8.0, || None, || Some(15.0)),
            Some(3.0)
        );
        assert_eq!(fallback_volume(10.0, 8.0, || None, || None), None);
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
