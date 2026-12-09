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
