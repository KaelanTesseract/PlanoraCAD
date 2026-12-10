//! Vergleichsschalter (Kern-Tempo): Jede Abkürzung der Booleschen Operationen fragt
//! [`shortcuts`] ab und nimmt sonst den alten Weg. So lässt sich in Prüfungen dasselbe Modell
//! einmal mit und einmal ohne Abkürzungen bauen und vergleichen.

use std::cell::Cell;

thread_local! {
    /// Wie viele [`LegacyPathsGuard`] im laufenden Thread leben.
    static LEGACY: Cell<u32> = const { Cell::new(0) };
}

/// Schaltet im aufrufenden Thread alle Abkürzungen ab, bis der Wächter fällt (nur für
/// Prüfungen: Vergleich mit dem alten Weg).
#[doc(hidden)]
#[must_use]
pub fn legacy_paths_for_tests() -> LegacyPathsGuard {
    LEGACY.with(|c| c.set(c.get() + 1));
    LegacyPathsGuard(())
}

/// Hebt [`legacy_paths_for_tests`] beim Fallen auf.
#[doc(hidden)]
pub struct LegacyPathsGuard(());

impl Drop for LegacyPathsGuard {
    fn drop(&mut self) {
        LEGACY.with(|c| c.set(c.get() - 1));
    }
}

/// `true`, solange im laufenden Thread kein [`LegacyPathsGuard`] lebt: Abkürzungen sind erlaubt.
pub(crate) fn shortcuts() -> bool {
    LEGACY.with(Cell::get) == 0
}

/// Wie viele [`LegacyPathsGuard`] im laufenden Thread leben (für Arbeits-Threads, siehe
/// `budget::ScopeHandle`).
pub(crate) fn legacy_depth() -> u32 {
    LEGACY.with(Cell::get)
}

/// Führt `f` mit dem Stand `depth` der Abkürzungen aus (wie im aufrufenden Thread) und stellt
/// den vorigen Stand danach wieder her, auch bei Panik.
pub(crate) fn with_legacy_depth<R>(depth: u32, f: impl FnOnce() -> R) -> R {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            LEGACY.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(LEGACY.with(|c| c.replace(depth)));
    f()
}
