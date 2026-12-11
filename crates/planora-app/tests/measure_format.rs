//! Zahlenformat des Messen-Fensters: Genauigkeit, zweite Einheit, Text zum Kopieren.
//! Sprache und Einheit gelten nur für den Thread des Tests.

use planora_app::measure_format::{SecondaryUnit, ValueKind, copy_text, value_text};
use planora_i18n::{DisplayUnit, english, german, with_lang, with_unit};

fn de<R>(f: impl FnOnce() -> R) -> R {
    with_lang(&german(), || with_unit(DisplayUnit::Millimeter, f))
}

#[test]
fn length_with_second_unit_german() {
    de(|| {
        let t = value_text(12.5, ValueKind::Length, 3, Some(SecondaryUnit::Cm));
        assert_eq!(t, "12,500 mm (1,250 cm)");
    });
}

#[test]
fn length_with_second_unit_english() {
    with_lang(&english(), || {
        with_unit(DisplayUnit::Millimeter, || {
            let t = value_text(12.5, ValueKind::Length, 3, Some(SecondaryUnit::Cm));
            assert_eq!(t, "12.500 mm (1.250 cm)");
        })
    });
}

#[test]
fn inch_as_main_unit() {
    with_lang(&german(), || {
        with_unit(DisplayUnit::Zoll, || {
            assert_eq!(value_text(25.4, ValueKind::Length, 3, None), "1,000 in");
            assert_eq!(copy_text(25.4, ValueKind::Length, 3), "1,000 in");
        })
    });
}

#[test]
fn all_second_units() {
    de(|| {
        let l = |u| value_text(1000.0, ValueKind::Length, 2, Some(u));
        assert_eq!(l(SecondaryUnit::Mm), "1000,00 mm");
        assert_eq!(l(SecondaryUnit::M), "1000,00 mm (1,00 m)");
        assert_eq!(l(SecondaryUnit::In), "1000,00 mm (39,37 in)");
        assert_eq!(l(SecondaryUnit::Ft), "1000,00 mm (3,28 ft)");
    });
}

#[test]
fn area_uses_squared_units() {
    de(|| {
        let t = value_text(100.0, ValueKind::Area, 3, Some(SecondaryUnit::Cm));
        assert_eq!(t, "100,000 mm² (1,000 cm²)");
        let t = value_text(1.0e6, ValueKind::Area, 1, Some(SecondaryUnit::M));
        assert_eq!(t, "1000000,0 mm² (1,0 m²)");
    });
    with_lang(&german(), || {
        with_unit(DisplayUnit::Zoll, || {
            assert_eq!(value_text(645.16, ValueKind::Area, 2, None), "1,00 in²");
        })
    });
}

#[test]
fn angle_has_degrees_and_no_bracket() {
    de(|| {
        let t = value_text(
            std::f64::consts::FRAC_PI_6,
            ValueKind::Angle,
            1,
            Some(SecondaryUnit::Cm),
        );
        assert_eq!(t, "30,0°");
        assert_eq!(
            copy_text(std::f64::consts::FRAC_PI_6, ValueKind::Angle, 1),
            "30,0°"
        );
    });
}

#[test]
fn precision_zero_and_eight() {
    de(|| {
        assert_eq!(value_text(12.6, ValueKind::Length, 0, None), "13 mm");
        assert_eq!(
            value_text(12.5, ValueKind::Length, 8, None),
            "12,50000000 mm"
        );
    });
}

#[test]
fn copy_text_has_no_bracket_part() {
    de(|| {
        assert_eq!(copy_text(12.5, ValueKind::Length, 3), "12,500 mm");
        assert_eq!(copy_text(100.0, ValueKind::Area, 3), "100,000 mm²");
        assert_eq!(copy_text(-0.0001, ValueKind::Coord, 2), "0,00 mm");
    });
}

#[test]
fn secondary_units_match_the_config_ids() {
    use planora_project::config::MEASURE_UNIT_IDS;
    assert_eq!(SecondaryUnit::ALL.map(SecondaryUnit::id), MEASURE_UNIT_IDS);
    for id in MEASURE_UNIT_IDS {
        let u = SecondaryUnit::from_id(id).expect("config id must map to a unit");
        assert_eq!(u.id(), id);
        assert_eq!(SecondaryUnit::from_id(&id.to_uppercase()), Some(u));
    }
    assert_eq!(SecondaryUnit::from_id("yd"), None);
}

/// Hauptwert in Zoll, zweite Einheit in Klammern dahinter; ist die zweite Einheit selbst Zoll,
/// entfällt die Klammer; kopiert wird nur der Hauptwert.
#[test]
fn secondary_unit_shows_bracket_values() {
    with_lang(&german(), || {
        with_unit(DisplayUnit::Zoll, || {
            let l = |u| value_text(15.0, ValueKind::Length, 3, Some(u));
            assert_eq!(l(SecondaryUnit::Mm), "0,591 in (15,000 mm)");
            assert_eq!(l(SecondaryUnit::Cm), "0,591 in (1,500 cm)");
            assert_eq!(l(SecondaryUnit::In), "0,591 in");
            assert_eq!(
                value_text(-2.54, ValueKind::Coord, 2, Some(SecondaryUnit::Mm)),
                "-0,10 in (-2,54 mm)"
            );
            assert_eq!(copy_text(15.0, ValueKind::Length, 3), "0,591 in");
        })
    });
}
