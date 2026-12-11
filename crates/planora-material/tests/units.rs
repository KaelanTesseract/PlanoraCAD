//! Einheiten der Masseangaben und Eingabe der Dichte.

use planora_material::{LengthUnit, mass_units, parse_density};

#[test]
fn mass_units_per_document_unit() {
    let mm = mass_units(LengthUnit::Mm);
    assert_eq!(mm.mass, "g");
    assert_eq!(mm.length, "mm");
    assert_eq!(mm.volume, "mm³");
    assert_eq!(mm.density, "g/mm³");
    assert_eq!(mm.area, "mm²");
    assert_eq!(mm.inertia, "g·mm²");
    let cm = mass_units(LengthUnit::Cm);
    assert_eq!((cm.mass, cm.density, cm.inertia), ("g", "g/cm³", "g·cm²"));
    let m = mass_units(LengthUnit::M);
    assert_eq!((m.mass, m.density, m.inertia), ("kg", "kg/m³", "kg·m²"));
    let inch = mass_units(LengthUnit::In);
    assert_eq!(
        (inch.mass, inch.density, inch.inertia),
        ("lb", "lb/in³", "lb·in²")
    );
    assert!((inch.mass_kg - 0.45359237).abs() < 1e-12);
    assert!((inch.length_m - 0.0254).abs() < 1e-12);
}

fn close(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() <= 1e-9 * b.abs())
}

#[test]
fn parse_density_accepts_units() {
    assert!(close(parse_density("1,25"), 1250.0));
    assert!(close(parse_density("1.25"), 1250.0));
    assert!(close(parse_density("1250 kg/m^3"), 1250.0));
    assert!(close(parse_density("1250kg/m³"), 1250.0));
    assert!(close(parse_density("0,00125 g/mm^3"), 1250.0));
    assert!(close(parse_density("1,25 g/cm^3"), 1250.0));
    assert!(close(
        parse_density(" 0.0361 LB/IN^3 "),
        0.0361 * 27679.904710203125
    ));
    for bad in [
        "0",
        "-1",
        "abc",
        "",
        "1,25 furlong",
        "1,2,5",
        "nan",
        "inf",
        "1 kg",
    ] {
        assert_eq!(parse_density(bad), None, "{bad:?}");
    }
}

/// P1-35: Exponenten (auch mit Dezimalkomma); ohne Einheit gilt weiter g/cm³.
#[test]
fn parse_density_accepts_exponents() {
    assert_eq!(parse_density("7.85e3 kg/m^3"), Some(7850.0));
    assert_eq!(parse_density("7.85e0"), Some(7850.0));
    assert_eq!(parse_density("1e-3 g/mm^3"), Some(1000.0));
    assert_eq!(parse_density("7,85e3 kg/m^3"), Some(7850.0));
    assert!(close(parse_density("7.85E+3kg/m³"), 7850.0));
    for bad in ["1e", "1e kg/m^3", "e3", "1e-", "1e3e3"] {
        assert_eq!(parse_density(bad), None, "{bad:?}");
    }
}
