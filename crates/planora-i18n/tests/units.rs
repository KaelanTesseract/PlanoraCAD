//! Tests für die Anzeige-Maßeinheit. Diese Datei ruft nie `set_global_unit` (Millimeter bleibt Grundwert).

use planora_i18n::{
    DisplayUnit, current_unit, english, fmt_area, fmt_len, fmt_len_num, fmt_volume, with_lang,
    with_unit,
};

use DisplayUnit::{Meter, Millimeter, Zentimeter, Zoll};

#[test]
fn ids_and_factors() {
    assert_eq!(DisplayUnit::default(), Millimeter);
    assert_eq!(Millimeter.id(), "mm");
    assert_eq!(Zoll.id(), "in");
    assert_eq!(DisplayUnit::from_id("in"), Some(Zoll));
    assert_eq!(DisplayUnit::from_id("mm"), Some(Millimeter));
    assert_eq!(DisplayUnit::from_id("x"), None);
    assert_eq!(Millimeter.mm_per_unit(), 1.0);
    assert_eq!(Zoll.mm_per_unit(), 25.4);
    assert_eq!(Zoll.symbol(), "in");
    assert_eq!(Zoll.area_symbol(), "in²");
    assert_eq!(Millimeter.volume_symbol(), "mm³");
    assert_eq!(Millimeter.decimals(), 2);
    assert_eq!(Zoll.decimals(), 3);
    assert!((Zoll.to_display(25.4) - 1.0).abs() < 1e-12);
    assert!((Zoll.from_display(1.0) - 25.4).abs() < 1e-12);
}

#[test]
fn millimeter_is_default_and_formats_by_language() {
    assert_eq!(current_unit(), Millimeter);
    assert_eq!(fmt_len(12.5), "12,50 mm");
    with_lang(&english(), || assert_eq!(fmt_len(12.5), "12.50 mm"));
}

#[test]
fn inch_formatting() {
    with_unit(Zoll, || {
        assert_eq!(fmt_len(25.4), "1,000 in");
        assert_eq!(fmt_len(12.5), "0,492 in");
        assert_eq!(fmt_len_num(25.4), "1,000");
        assert_eq!(fmt_area(645.16), "1,000 in²");
        assert_eq!(fmt_volume(16387.064), "1,000 in³");
        assert_eq!(fmt_len(-0.0001), "0,000 in");
        with_lang(&english(), || assert_eq!(fmt_len(25.4), "1.000 in"));
    });
}

#[test]
fn with_unit_nests_and_restores_after_panic() {
    with_unit(Zoll, || {
        with_unit(Millimeter, || assert_eq!(current_unit(), Millimeter));
        assert_eq!(current_unit(), Zoll);
    });
    let r = std::panic::catch_unwind(|| with_unit(Zoll, || panic!("absichtlich")));
    assert!(r.is_err());
    assert_eq!(current_unit(), Millimeter);
}

#[test]
fn from_id_ignores_case_and_surrounding_space() {
    assert_eq!(DisplayUnit::from_id("IN"), Some(Zoll));
    assert_eq!(DisplayUnit::from_id(" mm "), Some(Millimeter));
    assert_eq!(DisplayUnit::from_id("Mm"), Some(Millimeter));
    assert_eq!(DisplayUnit::from_id("CM"), Some(Zentimeter));
    assert_eq!(DisplayUnit::from_id(" m "), Some(Meter));
    assert_eq!(DisplayUnit::from_id("km"), None);
    assert_eq!(DisplayUnit::from_id(""), None);
}

#[test]
fn lengths_parse_and_format_in_cm_and_m() {
    assert_eq!(Zentimeter.id(), "cm");
    assert_eq!(Meter.id(), "m");
    assert_eq!(Zentimeter.mm_per_unit(), 10.0);
    assert_eq!(Meter.mm_per_unit(), 1000.0);
    assert_eq!((Zentimeter.decimals(), Meter.decimals()), (3, 5));
    assert_eq!(Zentimeter.area_symbol(), "cm²");
    assert_eq!(Zentimeter.volume_symbol(), "cm³");
    assert_eq!(Meter.area_symbol(), "m²");
    assert_eq!(Meter.volume_symbol(), "m³");
    // Eingabe: „2,5 cm“ = 25 mm, „0,02 m“ = 20 mm.
    assert!((Zentimeter.from_display(2.5) - 25.0).abs() < 1e-12);
    assert!((Meter.from_display(0.02) - 20.0).abs() < 1e-12);
    // Anzeige.
    with_unit(Zentimeter, || {
        assert_eq!(fmt_len(25.0), "2,500 cm");
        assert_eq!(fmt_area(100.0), "1,000 cm²");
        assert_eq!(fmt_volume(1000.0), "1,000 cm³");
    });
    with_unit(Meter, || {
        assert_eq!(fmt_len(20.0), "0,02000 m");
        assert_eq!(fmt_volume(1.0e9), "1,00000 m³");
        // Kleine Flächen und Volumen behalten drei gültige Ziffern.
        assert_eq!(fmt_volume(1000.0), "0,00000100 m³");
        assert_eq!(fmt_area(100.0), "0,000100 m²");
        assert_eq!(fmt_volume(1.0), "0,000000001 m³");
    });
    // Die Liste kennt jede Einheit genau einmal, mm zuerst.
    assert_eq!(DisplayUnit::ALL, [Millimeter, Zentimeter, Meter, Zoll]);
    assert_eq!(Meter.for_drawing(), Millimeter);
    assert_eq!(Zoll.for_drawing(), Zoll);
}
