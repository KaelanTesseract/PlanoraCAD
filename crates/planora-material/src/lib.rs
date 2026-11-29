//! Physikalische Materialien: Typen, eingebaute Bibliothek und Einheiten für Masseangaben.
//! Kein UI. Die Namen der Bibliotheksmaterialien stehen in den Sprachdateien
//! (`material-<kennung>`, `material-group-<gruppe>`).

mod appearance;
mod library;
mod units;

pub use appearance::{
    Appearance, AppearanceGroup, DEFAULT_COLOR, DEFAULT_GLOSS, Gloss, appearance_library,
    builtin_appearance, color_rgba, format_color, parse_color,
};
pub use library::{DEFAULT_MATERIAL, Material, MaterialGroup, builtin, library};
pub use units::{LengthUnit, MassUnits, mass_units, parse_density};

/// Genauigkeit der Eigenschaftsberechnung (relativer Fehler, siehe [`Accuracy::tolerance`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Accuracy {
    Low,
    Medium,
    #[default]
    High,
    VeryHigh,
}

impl Accuracy {
    /// Zulässiger relativer Fehler.
    pub fn tolerance(self) -> f64 {
        match self {
            Accuracy::Low => 1e-3,
            Accuracy::Medium => 1e-5,
            Accuracy::High => 1e-8,
            Accuracy::VeryHigh => 1e-10,
        }
    }
}
