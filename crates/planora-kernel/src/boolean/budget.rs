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
    /// Das Flag selbst (für [`Scope::fork`]).
    cancel: Option<&'a AtomicBool>,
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
            cancel,
            _flag: PhantomData,
        }
    }

    /// Griff für Arbeits-Threads: trägt das Abbruchflag dieses `Scope` und die Zustände des
    /// aufrufenden Threads dorthin (siehe [`ScopeHandle`]). Die Grenze trägt er nicht; die Arbeit
    /// zählt nach der parallelen Stufe beim Aufrufer ([`par_map`]).
    pub(crate) fn fork(&self) -> ScopeHandle<'a> {
        ScopeHandle::capture(self.cancel)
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

/// Was ein Arbeits-Thread vom Aufrufer braucht (Kern-Tempo Task 9): das Abbruchflag und die
/// thread-lokalen Einstellungen, die Ergebnisse oder Meldungstexte ändern können: Sprache und
/// Einheit (`planora_i18n::with_lang`/`with_unit`; Meldungen entstehen mit `tr!` schon beim
/// Erzeugen des Fehlers, also im Arbeits-Thread) und die Abkürzungen (`compare`). Ohne eigenes
/// `Scope` beim Aufrufer ([`ScopeHandle::detached`]) ist die Arbeit nicht abbrechbar.
#[derive(Clone)]
pub(crate) struct ScopeHandle<'a> {
    cancel: Option<&'a AtomicBool>,
    lang: planora_i18n::Lang,
    unit: planora_i18n::DisplayUnit,
    legacy: u32,
}

impl<'a> ScopeHandle<'a> {
    /// Hält Flag und Einstellungen des laufenden Threads fest.
    fn capture(cancel: Option<&'a AtomicBool>) -> ScopeHandle<'a> {
        ScopeHandle {
            cancel,
            lang: planora_i18n::current(),
            unit: planora_i18n::current_unit(),
            legacy: super::compare::legacy_depth(),
        }
    }

    /// Ohne Flag (der Aufrufer hat kein `Scope`), mit den Einstellungen des laufenden Threads.
    pub(crate) fn detached() -> ScopeHandle<'static> {
        ScopeHandle::capture(None)
    }

    /// Startet im laufenden (Arbeits-)Thread ein `Scope` nur mit dem Flag, ohne Grenze. Es
    /// verdeckt, was der Thread sonst gerade gesetzt hat (ein Arbeits-Thread kann mitten in einer
    /// fremden Aufgabe warten und dabei diese übernehmen), und stellt es beim Fallen wieder her.
    pub(crate) fn enter(&self) -> Scope<'a> {
        Scope::start(None, self.cancel)
    }
}

/// Darf die laufende Operation parallel rechnen? Nicht unter `wasm32` (keine Threads) und nicht,
/// solange im laufenden Thread [`cancel_at_check_for_tests`] wirkt: Die Wache zählt die
/// Prüfstellen eines Threads in serieller Reihenfolge. Die übrigen Bedingungen (keine
/// Freiformfläche, Abkürzungen an) prüft der Aufrufer.
pub(crate) fn parallel_allowed() -> bool {
    cfg!(not(target_arch = "wasm32")) && CANCEL_AT_CHECK.with(Cell::get).is_none()
}

/// Aufwand einer Aufgabe in einem Arbeits-Thread.
#[derive(Default)]
struct Effort {
    evaluations: u64,
    checks: u64,
    #[cfg(test)]
    general_calls: u64,
}

/// Führt `f` mit dem Flag aus `handle` aus und liefert Ergebnis und Aufwand; die Zähler des
/// ausführenden Threads (NURBS-Auswertungen, Prüfstellen) bleiben dabei unverändert, damit der
/// Aufwand genau einmal gezählt wird ([`par_map`] rechnet ihn dem Aufrufer zu, auch wenn die
/// Aufgabe in dessen eigenem Thread lief).
fn counted<T>(handle: &ScopeHandle<'_>, f: impl FnOnce() -> T) -> (T, Effort) {
    let _scope = handle.enter();
    let f = || {
        planora_i18n::with_unit(handle.unit, || {
            planora_i18n::with_lang(&handle.lang, || {
                super::compare::with_legacy_depth(handle.legacy, f)
            })
        })
    };
    let checks = CHECKS.with(Cell::get);
    #[cfg(test)]
    let calls = super::general::calls_for_tests();
    let (value, evaluations) = planora_math::nurbs::uncounted(|| {
        let start = evaluations();
        let value = f();
        (value, evaluations().wrapping_sub(start))
    });
    let effort = Effort {
        evaluations,
        checks: CHECKS.with(|c| c.replace(checks)) - checks,
        #[cfg(test)]
        general_calls: super::general::take_calls_for_tests(calls),
    };
    (value, effort)
}

/// Rechnet den Aufwand der Arbeits-Threads dem laufenden Thread zu (Summe ganzer Zahlen, also
/// unabhängig von der Reihenfolge).
fn absorb(efforts: impl Iterator<Item = Effort>) {
    for e in efforts {
        planora_math::nurbs::add_evaluations(e.evaluations);
        CHECKS.with(|c| c.set(c.get() + e.checks));
        #[cfg(test)]
        super::general::add_calls_for_tests(e.general_calls);
    }
}

/// Wendet `f` parallel (globaler rayon-Pool) auf alle `items` an und liefert die Ergebnisse in
/// der Reihenfolge von `items`. Jede Aufgabe läuft mit dem Abbruchflag, der Sprache, der Einheit
/// und dem Stand der Abkürzungen aus `handle` (wie im aufrufenden Thread); ihre
/// NURBS-Auswertungen und Prüfstellen zählen danach im aufrufenden Thread, als wäre seriell
/// gerechnet worden. Unterschied zum seriellen Weg: Eine Grenze ([`STOP_AT`]) sehen die
/// Arbeits-Threads nicht; ihr Überschreiten fällt erst an der nächsten Prüfstelle des Aufrufers
/// nach der parallelen Stufe auf. Parallel rechnet nur, was ohne Freiformfläche läuft, und dort
/// gilt keine Grenze (siehe `run`).
///
/// Unter `wasm32` seriell (dort ruft es niemand: [`parallel_allowed`] ist `false`).
pub(crate) fn par_map<I, T, F>(handle: &ScopeHandle<'_>, items: &[I], f: F) -> Vec<T>
where
    I: Sync,
    T: Send,
    F: Fn(&I) -> T + Sync,
{
    #[cfg(not(target_arch = "wasm32"))]
    let done: Vec<(T, Effort)> = {
        use rayon::prelude::*;
        items
            .par_iter()
            .map(|item| counted(handle, || f(item)))
            .collect()
    };
    #[cfg(target_arch = "wasm32")]
    let done: Vec<(T, Effort)> = items
        .iter()
        .map(|item| counted(handle, || f(item)))
        .collect();
    let (values, efforts): (Vec<T>, Vec<Effort>) = done.into_iter().unzip();
    absorb(efforts.into_iter());
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kern-Tempo Task 9: Das Abbruchflag des Aufrufers wirkt in den Arbeits-Threads.
    #[test]
    fn abbruchflag_in_arbeits_threads() {
        let flag = AtomicBool::new(true);
        let scope = Scope::start(None, Some(&flag));
        let items: Vec<usize> = (0..64).collect();
        let r = par_map(&scope.fork(), &items, |_| check());
        assert!(r.iter().all(|r| matches!(r, Err(BooleanError::Cancelled))));
        // Ohne Flag beim Aufrufer: kein Abbruch, auch nicht durch ein Flag, das der Arbeits-Thread
        // sonst gerade gesetzt hätte.
        drop(scope);
        let r = par_map(&ScopeHandle::detached(), &items, |_| check());
        assert!(r.iter().all(Result::is_ok));
    }

    /// Der Aufwand der Arbeits-Threads zählt danach genau einmal beim Aufrufer (Prüfstellen und
    /// NURBS-Auswertungen), auch für Aufgaben, die im Thread des Aufrufers liefen.
    #[test]
    fn aufwand_zaehlt_beim_aufrufer() {
        let items: Vec<u64> = (1..=40).collect();
        let (c0, e0) = (checks_for_tests(), evaluations());
        let r = par_map(&ScopeHandle::detached(), &items, |&n| {
            let _ = check();
            let _ = check();
            planora_math::nurbs::add_evaluations(n);
            n
        });
        assert_eq!(r, items);
        assert_eq!(checks_for_tests() - c0, 80);
        assert_eq!(evaluations() - e0, (1..=40).sum::<u64>());
    }

    /// Einheit und Stand der Abkürzungen des Aufrufers gelten in den Arbeits-Threads.
    #[test]
    fn einheit_und_abkuerzungen_in_arbeits_threads() {
        use planora_i18n::{DisplayUnit, current_unit, with_unit};
        let items: Vec<usize> = (0..32).collect();
        let r = with_unit(DisplayUnit::Zoll, || {
            let _alt = super::super::compare::legacy_paths_for_tests();
            let handle = ScopeHandle::detached();
            par_map(&handle, &items, |_| {
                (current_unit(), super::super::compare::shortcuts())
            })
        });
        assert!(r.iter().all(|&x| x == (DisplayUnit::Zoll, false)));
    }

    /// Eine Grenze des Aufrufers fällt nach der parallelen Stufe an seiner nächsten Prüfstelle auf.
    #[test]
    fn grenze_nach_der_parallelen_stufe() {
        let scope = Scope::start(Some(10), None);
        let items: Vec<u64> = (0..8).collect();
        let r = par_map(&scope.fork(), &items, |_| {
            planora_math::nurbs::add_evaluations(2);
            check()
        });
        assert!(
            r.iter().all(Result::is_ok),
            "in den Arbeits-Threads keine Grenze"
        );
        assert!(matches!(check(), Err(BooleanError::TooExpensive)));
    }
}
