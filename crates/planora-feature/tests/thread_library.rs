//! Gewindebibliothek: ISO metrisch.
//!
//! Zweite, von der Bibliothek unabhängige Quellen (Zugriff 2026-12-23, nur Zahlen):
//! - Grenzmaße außen (6g, bis M1,4 6h): https://en.wikipedia.org/wiki/ISO_965
//! - Grenzmaße innen (6H, bis M1,4 5H): ISO 965-2:2024, Tabelle 1, öffentliche Vorschau
//!   https://cdn.standards.iteh.ai/samples/87890/690c4af45f494dbea186bd921fa9132e/ISO-965-2-2024.pdf

use planora_feature::thread_library::{
    ThreadStandard, ThreadStandard::IsoMetric, classes, designations, dims, sizes, standards,
    suggest,
};

fn near(got: f64, want: f64, tol: f64, what: &str) {
    assert!((got - want).abs() <= tol, "{what}: {got} statt {want}");
}

#[test]
fn iso_mean_dims() {
    for (d, c, int, want) in [
        ("M10x1.5", "6H", true, [10.198, 9.116, 8.526]),
        ("M10x1.5", "6g", false, [9.850, 8.928, 8.141]),
        ("M3x0.5", "6H", true, [3.086, 2.725, 2.529]),
        ("M6x1", "4g6g", false, [5.884, 5.2885, 4.764]),
        ("M20x2.5", "6g", false, [19.7905, 18.249, 16.938]),
    ] {
        let got = dims(IsoMetric, d, c, int).expect(d);
        near(got.major, want[0], 0.007, d);
        near(got.pitch_diameter, want[1], 0.007, d);
        near(
            got.minor,
            want[2],
            if d == "M20x2.5" { 0.015 } else { 0.007 },
            d,
        );
    }
    assert_eq!(dims(IsoMetric, "M10x1.5", "6H", true).unwrap().pitch, 1.5);
}

/// (Bezeichnung, d max, d min, d2 max, d2 min) der Bolzengewinde. M2,5 fehlt: die Quelle
/// hat dort beim Flankendurchmesser einen Druckfehler.
#[rustfmt::skip]
const EXTERNAL_LIMITS: &[(&str, f64, f64, f64, f64)] = &[
    ("M1x0.25", 1.000, 0.933, 0.838, 0.785), ("M1.1x0.25", 1.100, 1.033, 0.938, 0.885),
    ("M1.2x0.25", 1.200, 1.133, 1.038, 0.985), ("M1.4x0.3", 1.400, 1.325, 1.205, 1.149),
    ("M1.6x0.35", 1.581, 1.496, 1.354, 1.291), ("M1.8x0.35", 1.781, 1.696, 1.554, 1.491),
    ("M2x0.4", 1.981, 1.886, 1.721, 1.654), ("M2.2x0.45", 2.180, 2.080, 1.888, 1.817),
    ("M3x0.5", 2.980, 2.874, 2.655, 2.580), ("M3.5x0.6", 3.479, 3.354, 3.089, 3.004),
    ("M4x0.7", 3.978, 3.838, 3.523, 3.433), ("M5x0.8", 4.976, 4.826, 4.456, 4.361),
    ("M6x1", 5.974, 5.794, 5.324, 5.212), ("M7x1", 6.974, 6.794, 6.324, 6.212),
    ("M8x1.25", 7.972, 7.760, 7.160, 7.042), ("M10x1.5", 9.968, 9.732, 8.994, 8.862),
    ("M12x1.75", 11.966, 11.701, 10.829, 10.679), ("M14x2", 13.962, 13.682, 12.663, 12.503),
    ("M16x2", 15.962, 15.682, 14.663, 14.503), ("M18x2.5", 17.958, 17.623, 16.334, 16.164),
    ("M20x2.5", 19.958, 19.623, 18.334, 18.164), ("M22x2.5", 21.958, 21.623, 20.334, 20.164),
    ("M24x3", 23.952, 23.577, 22.003, 21.803), ("M27x3", 26.952, 26.577, 25.003, 24.803),
    ("M30x3.5", 29.947, 29.522, 27.674, 27.462), ("M33x3.5", 32.947, 32.522, 30.674, 30.462),
    ("M36x4", 35.940, 35.465, 33.342, 33.118), ("M39x4", 38.940, 38.465, 36.342, 36.118),
    ("M8x1", 7.974, 7.794, 7.324, 7.212), ("M10x1.25", 9.972, 9.760, 9.160, 9.042),
    ("M12x1.25", 11.972, 11.760, 11.160, 11.028), ("M14x1.5", 13.968, 13.732, 12.994, 12.854),
    ("M16x1.5", 15.968, 15.732, 14.994, 14.854), ("M20x1.5", 19.968, 19.732, 18.994, 18.854),
    ("M24x2", 23.962, 23.682, 22.663, 22.493), ("M30x2", 29.962, 29.682, 28.663, 28.493),
    ("M36x3", 35.952, 35.577, 34.003, 33.803), ("M39x3", 38.952, 38.577, 37.003, 36.803),
];

/// (Bezeichnung, D2 max, D2 min, D1 max, D1 min) der Muttergewinde.
#[rustfmt::skip]
const INTERNAL_LIMITS: &[(&str, f64, f64, f64, f64)] = &[
    ("M3x0.5", 2.775, 2.675, 2.599, 2.459), ("M3.5x0.6", 3.222, 3.110, 3.010, 2.850),
    ("M4x0.7", 3.663, 3.545, 3.422, 3.242), ("M5x0.8", 4.605, 4.480, 4.334, 4.134),
    ("M6x1", 5.500, 5.350, 5.153, 4.917), ("M7x1", 6.500, 6.350, 6.153, 5.917),
    ("M8x1", 7.500, 7.350, 7.153, 6.917), ("M8x1.25", 7.348, 7.188, 6.912, 6.647),
    ("M10x1", 9.500, 9.350, 9.153, 8.917), ("M10x1.25", 9.348, 9.188, 8.912, 8.647),
    ("M10x1.5", 9.206, 9.026, 8.676, 8.376), ("M12x1.25", 11.368, 11.188, 10.912, 10.647),
    ("M12x1.5", 11.216, 11.026, 10.676, 10.376), ("M12x1.75", 11.063, 10.863, 10.441, 10.106),
    ("M14x1.5", 13.216, 13.026, 12.676, 12.376), ("M14x2", 12.913, 12.701, 12.210, 11.835),
    ("M16x1.5", 15.216, 15.026, 14.676, 14.376), ("M16x2", 14.913, 14.701, 14.210, 13.835),
];

#[test]
fn matches_second_source() {
    for &(d, max, min, max2, min2) in EXTERNAL_LIMITS {
        let got = dims(IsoMetric, d, "6g", false).expect(d);
        near(got.major, (max + min) / 2.0, 0.0011, d);
        near(got.pitch_diameter, (max2 + min2) / 2.0, 0.0011, d);
    }
    for &(d, max2, min2, max1, min1) in INTERNAL_LIMITS {
        let got = dims(IsoMetric, d, "6H", true).expect(d);
        near(got.pitch_diameter, (max2 + min2) / 2.0, 0.0011, d);
        near(got.minor, (max1 + min1) / 2.0, 0.0011, d);
    }
}

#[test]
fn small_sizes_use_norm_classes() {
    // Bis 1,4 mm gilt 5H statt 6H (M1: D2 max 0,894, D1 max 0,785 laut ISO 965-2).
    let m1 = dims(IsoMetric, "M1x0.25", "6H", true).unwrap();
    near(m1.pitch_diameter, (0.894 + 0.838) / 2.0, 0.0011, "M1 D2");
    near(m1.minor, (0.785 + 0.729) / 2.0, 0.0011, "M1 D1");
    // M2x0.25: Grad 6 ist innen nicht genormt, Grad 5 gilt (TD2 = 60, TD1 = 56).
    let m2 = dims(IsoMetric, "M2x0.25", "6H", true).unwrap();
    near(
        m2.pitch_diameter,
        2.0 - 0.162380 + 0.030,
        0.0005,
        "M2x0.25 D2",
    );
    near(m2.minor, 2.0 - 0.270633 + 0.028, 0.0005, "M2x0.25 D1");
}

#[test]
fn external_pitch_diameter_from_formula() {
    // P = 0,25: Td2(6) = 90 P^0,4 dm^0,1 auf R40, das sind 53 µm (M1) und 56 µm (M2).
    let m1 = dims(IsoMetric, "M1x0.25", "6g", false).unwrap();
    near(
        m1.pitch_diameter,
        1.0 - 0.162380 - 0.0265,
        0.0005,
        "M1x0.25 d2",
    );
    let m2 = dims(IsoMetric, "M2x0.25", "6g", false).unwrap();
    near(
        m2.pitch_diameter,
        2.0 - 0.162380 - 0.018 - 0.028,
        0.0005,
        "M2x0.25 d2",
    );
}

#[test]
fn every_designation_has_dims() {
    let mut last = 0.0;
    for size in sizes(IsoMetric) {
        assert!(
            size.nominal > last,
            "Reihe nicht aufsteigend: {}",
            size.label
        );
        last = size.nominal;
        let list = designations(IsoMetric, size.label);
        assert!(!list.is_empty(), "{}", size.label);
        for d in &list {
            assert!(d.starts_with(&format!("{}x", size.label)), "{d}");
            for internal in [true, false] {
                for class in classes(IsoMetric, internal) {
                    let t = dims(IsoMetric, d, class, internal).expect(d);
                    assert!(
                        t.major > t.pitch_diameter && t.pitch_diameter > t.minor,
                        "{d}"
                    );
                    assert!(t.minor > 0.0, "{d}");
                }
            }
        }
    }
    assert_eq!(sizes(IsoMetric).first().unwrap().label, "M1");
    assert_eq!(sizes(IsoMetric).last().unwrap().label, "M64");
    assert_eq!(
        designations(IsoMetric, "M10"),
        ["M10x1.5", "M10x1.25", "M10x1", "M10x0.75"]
    );
}

#[test]
fn suggest_uses_nominal() {
    assert_eq!(suggest(IsoMetric, 8.5, true).as_deref(), Some("M8x1.25"));
    assert_eq!(suggest(IsoMetric, 8.5, false).as_deref(), Some("M9x1.25"));
    assert_eq!(suggest(IsoMetric, 10.3, true).as_deref(), Some("M10x1.5"));
    assert_eq!(suggest(IsoMetric, f64::NAN, true), None);
}

#[test]
fn unknown_is_none() {
    assert!(dims(IsoMetric, "M10x9", "6H", true).is_none());
    assert!(dims(IsoMetric, "M10x1.5", "6g", true).is_none());
    assert!(designations(IsoMetric, "M13").is_empty());
}

#[test]
fn standards_and_classes() {
    use ThreadStandard::*;
    assert_eq!(standards(false), [IsoMetric, Unified, PipeParallel]);
    assert_eq!(standards(true), [Npt, RcTaper]);
    assert_eq!(classes(IsoMetric, true), ["6H"]);
    assert_eq!(classes(IsoMetric, false), ["6g", "4g6g"]);
}
