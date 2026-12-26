//! Lage der Exemplare einer Anordnung, gemessen in Fusion (`2026-12-26-tp12-muster-messung.md`).
//!
//! Jede Funktion liefert Nummer und Weg jedes Exemplars, aufsteigend; das Original hat die
//! Nummer 0 und den Weg 0. Schritt, Vorschau und Griffe rechnen mit denselben Werten.

use crate::error::FeatureError;
use planora_i18n::tr;

/// So viele Exemplare (mit Original) sind höchstens erlaubt, wie in der Skizze.
pub const MAX_INSTANCES: usize = 900;

/// Winkel (Grad), ab dem ein Kreis als voll gilt: Dann fiele das letzte Exemplar auf das erste.
const FULL_TURN: f64 = 360.0;
const FULL_TURN_TOL: f64 = 1e-9;

/// „Abstand“ oder „Ausdehnung“.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spread {
    /// Der Wert ist der Abstand zweier Nachbarn.
    #[default]
    Spacing,
    /// Der Wert ist die ganze Strecke, bei „Symmetrisch“ die der längeren Seite.
    Extent,
}

/// „Eine Richtung“ oder „Symmetrisch“.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    One,
    Symmetric,
}

/// `count` Exemplare ab der Nummer `first` im Abstand `step`.
fn series(first: i32, count: u32, step: f64) -> Vec<(i32, f64)> {
    (0..count as i32)
        .map(|k| (first + k, f64::from(first + k) * step))
        .collect()
}

/// Exemplare entlang einer Achse. Bei gerader Anzahl und „Symmetrisch“ liegt das überzählige in
/// Plusrichtung. Anzahl 0 zählt wie 1.
pub fn line_steps(count: u32, value: f64, spread: Spread, way: Way) -> Vec<(i32, f64)> {
    let n = count.max(1);
    let ahead = match way {
        Way::One => n - 1,
        Way::Symmetric => n / 2,
    };
    let step = match spread {
        Spread::Spacing => value,
        Spread::Extent => value / f64::from(ahead.max(1)),
    };
    series(ahead as i32 - (n as i32 - 1), n, step)
}

/// Exemplare um eine Achse, Winkel in Grad. Bei gerader Anzahl und „Symmetrisch“ liegt das
/// überzählige in Minusrichtung.
pub fn circle_steps(count: u32, angle: f64, way: Way) -> Result<Vec<(i32, f64)>, FeatureError> {
    if !(angle.is_finite() && angle != 0.0 && angle.abs() <= FULL_TURN) {
        return Err(FeatureError::InvalidInput(tr!("pattern-error-angle")));
    }
    let n = count.max(1);
    let gaps = if FULL_TURN - angle.abs() <= FULL_TURN_TOL {
        n
    } else {
        (n - 1).max(1)
    };
    let first = match way {
        Way::One => 0,
        Way::Symmetric => -((n / 2) as i32),
    };
    Ok(series(first, n, angle / f64::from(gaps)))
}
