//! Einheiten der Masseangaben je Dokumenteinheit und Eingabe der Dichte.

/// Längeneinheit des Dokuments (nur, was für Masseangaben nötig ist; die App bildet ihre
/// Einheit darauf ab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LengthUnit {
    #[default]
    Mm,
    Cm,
    M,
    In,
}

/// Kurzzeichen und Umrechnungsfaktoren der Masseangaben in einer Dokumenteinheit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassUnits {
    pub mass: &'static str,
    pub length: &'static str,
    pub area: &'static str,
    pub volume: &'static str,
    pub density: &'static str,
    /// Massenträgheitsmoment (Masse mal Länge zum Quadrat).
    pub inertia: &'static str,
    /// Meter je Längeneinheit.
    pub length_m: f64,
    /// Kilogramm je Masseeinheit.
    pub mass_kg: f64,
}

/// Masseeinheiten zur Dokumenteinheit: mm und cm rechnen in Gramm, m in Kilogramm, Zoll in Pfund.
pub fn mass_units(doc_unit: LengthUnit) -> MassUnits {
    match doc_unit {
        LengthUnit::Mm => MassUnits {
            mass: "g",
            length: "mm",
            area: "mm²",
            volume: "mm³",
            density: "g/mm³",
            inertia: "g·mm²",
            length_m: 1e-3,
            mass_kg: 1e-3,
        },
        LengthUnit::Cm => MassUnits {
            mass: "g",
            length: "cm",
            area: "cm²",
            volume: "cm³",
            density: "g/cm³",
            inertia: "g·cm²",
            length_m: 1e-2,
            mass_kg: 1e-3,
        },
        LengthUnit::M => MassUnits {
            mass: "kg",
            length: "m",
            area: "m²",
            volume: "m³",
            density: "kg/m³",
            inertia: "kg·m²",
            length_m: 1.0,
            mass_kg: 1.0,
        },
        LengthUnit::In => MassUnits {
            mass: "lb",
            length: "in",
            area: "in²",
            volume: "in³",
            density: "lb/in³",
            inertia: "lb·in²",
            length_m: 0.0254,
            mass_kg: 0.453_592_37,
        },
    }
}

/// Dichte aus einer Eingabe in kg/m³. Ohne Einheit gilt g/cm³ („1,25“). Einheiten: `kg/m^3`,
/// `g/cm^3`, `g/mm^3`, `lb/in^3` (auch mit hochgestellter 3). Dezimalkomma oder -punkt, auch
/// mit Exponent (`7,85e3 kg/m^3`, `1e-3 g/mm^3`). Alles außer einer endlichen Zahl größer null
/// ergibt `None`.
pub fn parse_density(text: &str) -> Option<f64> {
    let text = text.trim();
    let split = unit_start(text);
    let (number, unit) = text.split_at(split);
    let number = number.trim().replace(',', ".");
    if number.is_empty()
        || !number
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
    {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let unit = unit
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .replace('³', "^3");
    let factor = match unit.as_str() {
        "" | "g/cm^3" => 1000.0,
        "kg/m^3" => 1.0,
        "g/mm^3" => 1e6,
        // 0,45359237 kg je lb, 0,0254 m je Zoll
        "lb/in^3" => 0.453_592_37 / (0.0254_f64 * 0.0254 * 0.0254),
        _ => return None,
    };
    let density = value * factor;
    (density.is_finite() && density > 0.0).then_some(density)
}

/// Wo in `text` die Einheit beginnt: beim ersten Buchstaben, der kein Exponent ist. Ein
/// Exponent ist `e`/`E` nach einer Ziffer oder einem Dezimalzeichen, gefolgt von einer Ziffer
/// oder einem Vorzeichen mit Ziffer.
fn unit_start(text: &str) -> usize {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        if !c.is_alphabetic() {
            continue;
        }
        let digit = |j: usize| chars.get(j).is_some_and(|&(_, d)| d.is_ascii_digit());
        let after_number = k > 0 && {
            let p = chars[k - 1].1;
            p.is_ascii_digit() || p == '.' || p == ','
        };
        let exponent = matches!(c, 'e' | 'E')
            && after_number
            && (digit(k + 1)
                || (chars.get(k + 1).is_some_and(|&(_, s)| s == '+' || s == '-') && digit(k + 2)));
        if !exponent {
            return i;
        }
    }
    text.len()
}
