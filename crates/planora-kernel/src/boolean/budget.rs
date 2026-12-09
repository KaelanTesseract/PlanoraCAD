//! Arbeitsgrenze der Booleschen Operationen mit Freiformflächen.
//!
//! Gemessen wird nicht die Zeit, sondern die Zahl der NURBS-Auswertungen
//! ([`planora_math::nurbs::evaluations`]): Das Ergebnis (Körper oder Meldung) hängt dann nur von
//! den Eingaben ab und ist bei jedem Lauf gleich. Geprüft wird an festen Stellen der Pipeline
//! (je Flächenpaar beim Schnitt, je Fläche beim Teilen, je Flächenstück beim Einordnen); eine
//! einzelne Stufe kann die Grenze daher um ihren eigenen Aufwand überschreiten.

use super::BooleanError;
use planora_i18n::tr;
use planora_math::nurbs::evaluations;
use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};

/// Höchstzahl der NURBS-Auswertungen einer Booleschen Operation mit Freiformflächen.
/// Festgelegt nach Messung (Release): Die aufwendigste Operation der eigenen Tests (auch der nur
/// mit `--ignored` laufenden Reihen) brauchte gut 6 Millionen (gemessen, bevor der Aufbau der
/// Zwischenspeicher aus der Zählung genommen wurde); im Review brauchten gültige Ergebnisse
/// zufälliger Drehkörper aus Splines mit 39 Punkten gegen einen Zylinder bis 11,8 Millionen
/// (etwa 13 s). Der Spielraum ist also nur etwa das 1,25-Fache; manche lösbare Lage kann an der
/// Grenze enden. Eine Operation dauert damit bis etwa 16 s (geprüft wird an festen Stellen, die
/// letzte Stufe läuft über die Grenze hinaus). Nicht gezählt werden Auswertungen von
/// Bézier-Flicken (Strahlschnitt, Unterteilung im Schnittrechner); der Schnittrechner hat dafür
/// eigene Grenzen (`MAX_PROBES` u. a.).
pub const MAX_FREEFORM_EVALUATIONS: u64 = 15_000_000;

/// Meldung bei überschrittener Arbeitsgrenze.
pub fn too_expensive() -> String {
    tr!("kernel-too-expensive")
}

/// Meldung bei Abbruch durch den Aufrufer.
pub fn cancelled() -> String {
    tr!("kernel-boolean-cancelled")
}

thread_local! {
    /// Stand des Zählers, ab dem die laufende Operation abbricht (`None`: keine Grenze).
    static STOP_AT: Cell<Option<u64>> = const { Cell::new(None) };
    /// Abbruchflag der laufenden Operation (`None`: nicht abbrechbar). Der Zeiger gilt nur,
    /// solange das [`Scope`], das ihn gesetzt hat, lebt (siehe dort).
    static CANCEL: Cell<Option<*const AtomicBool>> = const { Cell::new(None) };
    /// Zahl der Prüfstellen, die dieser Thread durchlaufen hat (nur für Prüfungen).
    static CHECKS: Cell<u64> = const { Cell::new(0) };
    /// Bei dieser Prüfstelle (Stand von [`CHECKS`]) setzt die Prüfung das Abbruchflag.
    static CANCEL_AT_CHECK: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Wie viele Prüfstellen dieser Thread bisher durchlaufen hat (nur für Prüfungen: so lässt sich
/// ein Abbruch mitten in einer Operation unabhängig von der Laufzeit auslösen).
#[doc(hidden)]
pub fn checks_for_tests() -> u64 {
    CHECKS.with(Cell::get)
}

/// Setzt im aufrufenden Thread das Abbruchflag der laufenden Operation, sobald die Zahl der
/// Prüfstellen ([`checks_for_tests`]) `at` erreicht (nur für Prüfungen; wirkt nur bei einer
/// abbrechbaren Operation). Gilt, bis der Wächter fällt.
#[doc(hidden)]
#[must_use]
pub fn cancel_at_check_for_tests(at: u64) -> CancelAtCheckGuard {
    CANCEL_AT_CHECK.with(|c| c.set(Some(at)));
    CancelAtCheckGuard(())
}

/// Hebt [`cancel_at_check_for_tests`] beim Fallen auf.
#[doc(hidden)]
pub struct CancelAtCheckGuard(());

impl Drop for CancelAtCheckGuard {
    fn drop(&mut self) {
        CANCEL_AT_CHECK.with(|c| c.set(None));
    }
}

/// Setzt Grenze und Abbruchflag für die Dauer des Werts; danach gelten wieder die vorigen.
///
/// Invariante (trägt das `unsafe` in [`check`]): nur als Stack-Lokale verwenden, in LIFO-Reihenfolge
/// fallen lassen (inneres `Scope` vor äußerem) und nie `mem::forget`; sonst bliebe in `CANCEL` ein
/// Zeiger auf ein Flag, das nicht mehr lebt.
pub(crate) struct Scope<'a> {
    previous: Option<u64>,
    previous_cancel: Option<*const AtomicBool>,
    /// Der Zeiger, den dieses `Scope` in `CANCEL` gesetzt hat (Prüfung der LIFO-Reihenfolge).
    own_cancel: Option<*const AtomicBool>,
    /// Bindet den Zeiger in `CANCEL` an die Lebensdauer des Flags.
    _flag: PhantomData<&'a AtomicBool>,
}

impl<'a> Scope<'a> {
    /// Grenze von `limit` weiteren Auswertungen ab jetzt (`None`: unbegrenzt) und ein Flag, das
    /// die Operation an den Prüfstellen beendet, sobald es `true` ist.
    pub(crate) fn start(limit: Option<u64>, cancel: Option<&'a AtomicBool>) -> Scope<'a> {
        let stop = limit.map(|l| evaluations().saturating_add(l));
        let previous = STOP_AT.with(|c| c.replace(stop));
        let own_cancel = cancel.map(|f| f as *const AtomicBool);
        let previous_cancel = CANCEL.with(|c| c.replace(own_cancel));
        Scope {
            previous,
            previous_cancel,
            own_cancel,
            _flag: PhantomData,
        }
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        STOP_AT.with(|c| c.set(self.previous));
        CANCEL.with(|c| {
            debug_assert!(
                c.get() == self.own_cancel,
                "budget scopes dropped out of LIFO order"
            );
            c.set(self.previous_cancel);
        });
    }
}

/// Fehler, wenn die laufende Operation abgebrochen wurde oder ihre Grenze überschritten hat.
pub(crate) fn check() -> Result<(), BooleanError> {
    let n = CHECKS.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    if let Some(flag) = CANCEL.with(Cell::get) {
        // SAFETY: Der Zeiger stammt aus einem `&'a AtomicBool`, das das lebende `Scope<'a>` dieses
        // Threads borgt; `Drop` setzt `CANCEL` zurück, bevor das Flag ungültig werden kann.
        let flag = unsafe { &*flag };
        if CANCEL_AT_CHECK.with(Cell::get) == Some(n) {
            flag.store(true, Ordering::Relaxed);
        }
        if flag.load(Ordering::Relaxed) {
            return Err(BooleanError::Cancelled);
        }
    }
    match STOP_AT.with(Cell::get) {
        Some(stop) if evaluations() > stop => Err(BooleanError::TooExpensive),
        _ => Ok(()),
    }
}
