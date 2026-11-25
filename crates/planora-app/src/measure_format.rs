//! Zahlenformat des Messen-Fensters: Genauigkeit, zweite Einheit und Text zum Kopieren.
//!
//! Intern bleibt alles in Millimetern (Winkel im Bogenmaß). Haupteinheit und Dezimaltrenner
//! kommen wie überall aus der aktuellen Einheit und Sprache ([`planora_i18n`]).

use planora_i18n::{current_unit, fmt_num};

/// Zweite Einheit, die in Klammern hinter dem Hauptwert steht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecondaryUnit {
    Mm,
    Cm,
    M,
    In,
    Ft,
}

impl SecondaryUnit {
    /// Kennung wie in `config.json` (`measure.secondary`).
    pub fn id(self) -> &'static str {
        match self {
            SecondaryUnit::Mm => "mm",
            SecondaryUnit::Cm => "cm",
            SecondaryUnit::M => "m",
            SecondaryUnit::In => "in",
            SecondaryUnit::Ft => "ft",
        }
    }

    /// Einheit zur Kennung; Unbekanntes gibt `None`.
    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "mm" => Some(SecondaryUnit::Mm),
            "cm" => Some(SecondaryUnit::Cm),
            "m" => Some(SecondaryUnit::M),
            "in" => Some(SecondaryUnit::In),
            "ft" => Some(SecondaryUnit::Ft),
            _ => None,
        }
    }

    /// Wie viele Millimeter eine Einheit hat.
    pub fn mm_per_unit(self) -> f64 {
        match self {
            SecondaryUnit::Mm => 1.0,
            SecondaryUnit::Cm => 10.0,
            SecondaryUnit::M => 1000.0,
            SecondaryUnit::In => 25.4,
            SecondaryUnit::Ft => 304.8,
        }
    }

    fn area_symbol(self) -> &'static str {
        match self {
            SecondaryUnit::Mm => "mm²",
            SecondaryUnit::Cm => "cm²",
            SecondaryUnit::M => "m²",
            SecondaryUnit::In => "in²",
            SecondaryUnit::Ft => "ft²",
        }
    }
}

/// Art des Werts: bestimmt Einheitszeichen und Umrechnung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    /// Länge in mm.
    Length,
    /// Fläche in mm².
    Area,
    /// Winkel im Bogenmaß, angezeigt in Grad.
    Angle,
    /// Koordinate in mm (wie eine Länge).
    Coord,
}

/// Hauptteil: Zahl und Einheit in der Haupteinheit (bzw. Grad).
fn main_text(v: f64, kind: ValueKind, precision: u8) -> String {
    let p = precision as usize;
    match kind {
        ValueKind::Angle => format!("{}°", fmt_num(v.to_degrees(), p)),
        ValueKind::Length | ValueKind::Coord => {
            let u = current_unit();
            format!("{} {}", fmt_num(u.to_display(v), p), u.symbol())
        }
        ValueKind::Area => {
            let u = current_unit();
            let f = u.mm_per_unit();
            format!("{} {}", fmt_num(v / (f * f), p), u.area_symbol())
        }
    }
}

/// Text zum Anzeigen: Hauptwert, bei Längen, Flächen und Koordinaten mit zweiter Einheit dahinter
/// in Klammern, z. B. `12,500 mm (1,250 cm)`. Winkel haben nie einen Klammerteil. Ist die zweite
/// Einheit die Haupteinheit, entfällt die Klammer (sie wäre eine Wiederholung).
pub fn value_text(
    mm: f64,
    kind: ValueKind,
    precision: u8,
    secondary: Option<SecondaryUnit>,
) -> String {
    let main = main_text(mm, kind, precision);
    let Some(sec) = secondary else {
        return main;
    };
    let p = precision as usize;
    let f = sec.mm_per_unit();
    match kind {
        ValueKind::Angle => main,
        ValueKind::Length | ValueKind::Coord => {
            if sec.id() == current_unit().id() {
                return main;
            }
            format!("{main} ({} {})", fmt_num(mm / f, p), sec.id())
        }
        ValueKind::Area => {
            if sec.id() == current_unit().id() {
                return main;
            }
            format!(
                "{main} ({} {})",
                fmt_num(mm / (f * f), p),
                sec.area_symbol()
            )
        }
    }
}

/// Text für die Zwischenablage: wie [`value_text`], aber ohne Klammerteil.
pub fn copy_text(mm: f64, kind: ValueKind, precision: u8) -> String {
    main_text(mm, kind, precision)
}
