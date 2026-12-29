//! Gewindebibliothek: ISO metrisch, Unified, Rohrgewinde G, NPT und Rc.
//!
//! Zweite, von der Bibliothek unabhängige Quellen (Zugriff 2026-12-23, nur Zahlen):
//! - Grenzmaße außen (6g, bis M1,4 6h): https://en.wikipedia.org/wiki/ISO_965
//! - Grenzmaße innen (6H, bis M1,4 5H): ISO 965-2:2024, Tabelle 1, öffentliche Vorschau
//!   https://cdn.standards.iteh.ai/samples/87890/690c4af45f494dbea186bd921fa9132e/ISO-965-2-2024.pdf
//! - Grenzmaße außen 4g6g und innen 6H ab M20 (Zugriff 2026-12-24):
//!   https://amesweb.info/Screws/metric-external-thread-dimensions-chart.aspx und
//!   https://amesweb.info/Screws/metric-internal-thread-dimensions-chart.aspx
//! - Unified, Grenzmaße aller Klassen (Tabellenwerte nach ASME B1.1):
//!   https://www.efunda.com/designstandards/screws/unified.cfm?start=1&finish=63, `start=64&finish=147`
//!   und `start=302&finish=396`; große UNC-Größen 2A/2B:
//!   https://amesweb.info/screws/unc-thread-chart.aspx
//! - Unified-Mittelwerte zum Fusion-Abgleich: Vorgabe des Plans (1/4-20 UNC, 1/4-28 UNF).
//! - G und Rc, Grunddurchmesser, Gangzahl und Prüflänge: https://en.wikipedia.org/wiki/British_Standard_Pipe
//! - NPT, E3 (Durchmesser am Ende der Einschraublänge innen) und L1:
//!   https://www.jehall.com/files/ww/engineering-standards/jeh-es-07-008-iso-npt-pipe-threads-01-12.pdf,
//!   Tabelle 5; https://turn2engineering.com/charts-and-tables/npt-thread-chart

use planora_feature::thread_library::{
    ThreadStandard,
    ThreadStandard::{IsoMetric, Npt, PipeParallel, RcTaper, Unified},
    classes, designations, dims, sizes, standards, suggest, suggest_for_hole, taper_dims,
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

/// Mittlere Maße aus Fusion (25.12.2026): innen Kern und Flanke, außen Außenmaß und Flanke.
#[test]
fn iso_basic_sizes_are_rounded_like_the_norm() {
    for (d, minor, pitch) in [
        ("M3x0.5", 2.529, 2.725),
        ("M8x1.25", 6.7795, 7.268),
        ("M10x1.5", 8.526, 9.116),
        ("M12x1.75", 10.2735, 10.963),
        ("M16x2", 14.0225, 14.807),
        ("M20x2.5", 17.519, 18.488),
    ] {
        let got = dims(IsoMetric, d, "6H", true).expect(d);
        near(got.minor, minor, 5e-5, d);
        near(got.pitch_diameter, pitch, 5e-5, d);
    }
    for (d, major, pitch) in [
        ("M8x1.25", 7.866, 7.101),
        ("M10x1.5", 9.850, 8.928),
        ("M12x1.75", 11.8335, 10.754),
        ("M20x2.5", 19.7905, 18.249),
    ] {
        let got = dims(IsoMetric, d, "6g", false).expect(d);
        near(got.major, major, 5e-5, d);
        near(got.pitch_diameter, pitch, 5e-5, d);
    }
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
    ("M20x1", 19.510, 19.350, 19.153, 18.917), ("M20x1.5", 19.216, 19.026, 18.676, 18.376),
    ("M20x2.5", 18.600, 18.376, 17.744, 17.294), ("M24x2", 22.925, 22.701, 22.210, 21.835),
    ("M24x3", 22.316, 22.051, 21.252, 20.752), ("M30x1.5", 29.226, 29.026, 28.676, 28.376),
    ("M30x2", 28.925, 28.701, 28.210, 27.835), ("M30x3.5", 28.007, 27.727, 26.771, 26.211),
    ("M36x2", 34.925, 34.701, 34.210, 33.835), ("M36x4", 33.702, 33.402, 32.270, 31.670),
    ("M42x2", 40.925, 40.701, 40.210, 39.835), ("M42x4.5", 39.392, 39.077, 37.799, 37.129),
    ("M48x2", 46.937, 46.701, 46.210, 45.835), ("M48x5", 45.087, 44.752, 43.297, 42.587),
    ("M56x2", 54.937, 54.701, 54.210, 53.835), ("M56x5.5", 52.783, 52.428, 50.796, 50.046),
    ("M64x2", 62.937, 62.701, 62.210, 61.835), ("M64x6", 60.478, 60.103, 58.305, 57.505),
];

/// Wie [`EXTERNAL_LIMITS`], Klasse 4g6g.
#[rustfmt::skip]
const EXTERNAL_LIMITS_4G6G: &[(&str, f64, f64, f64, f64)] = &[
    ("M1.6x0.35", 1.581, 1.496, 1.354, 1.314), ("M2x0.4", 1.981, 1.886, 1.721, 1.679),
    ("M2.5x0.45", 2.480, 2.380, 2.188, 2.143), ("M3x0.5", 2.980, 2.874, 2.655, 2.607),
    ("M3.5x0.6", 3.479, 3.354, 3.089, 3.036), ("M4x0.7", 3.978, 3.838, 3.523, 3.467),
    ("M5x0.8", 4.976, 4.826, 4.456, 4.396), ("M6x1", 5.974, 5.794, 5.324, 5.253),
    ("M8x1", 7.974, 7.794, 7.324, 7.253), ("M8x1.25", 7.972, 7.760, 7.160, 7.085),
    ("M10x1.25", 9.972, 9.760, 9.160, 9.085), ("M10x1.5", 9.968, 9.732, 8.994, 8.909),
];

#[test]
fn matches_second_source() {
    for (class, list) in [("6g", EXTERNAL_LIMITS), ("4g6g", EXTERNAL_LIMITS_4G6G)] {
        for &(d, max, min, max2, min2) in list {
            let got = dims(IsoMetric, d, class, false).expect(d);
            near(got.major, (max + min) / 2.0, 0.0011, d);
            near(got.pitch_diameter, (max2 + min2) / 2.0, 0.0011, d);
        }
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

/// Größen der 3. Wahl: nur, was zwei öffentliche Tabellen gleich nennen (Adressen im Kopf von
/// `thread_library/iso.rs`). Jede hat Grenzmaße in allen Klassen.
#[test]
fn third_choice_sizes_have_dims() {
    let want: &[(&str, &[&str])] = &[
        ("M5.5", &["0.5"]),
        ("M15", &["1.5", "1"]),
        ("M25", &["2", "1.5", "1"]),
        ("M28", &["2", "1.5", "1"]),
        ("M32", &["2", "1.5"]),
        ("M35", &["1.5"]),
        ("M40", &["3", "2", "1.5"]),
        ("M50", &["3", "2", "1.5"]),
        ("M55", &["4", "3", "2", "1.5"]),
        ("M58", &["4", "3", "2", "1.5"]),
        ("M62", &["4", "3", "2", "1.5"]),
    ];
    for (size, pitches) in want {
        let names: Vec<String> = pitches.iter().map(|p| format!("{size}x{p}")).collect();
        assert_eq!(designations(IsoMetric, size), names);
        for name in &names {
            for internal in [false, true] {
                for class in classes(IsoMetric, internal) {
                    assert!(
                        dims(IsoMetric, name, class, internal).is_some(),
                        "{name} {class}"
                    );
                }
            }
        }
    }
    // Der Reihe nach, damit die Liste im Fenster sortiert ist.
    assert!(
        sizes(IsoMetric)
            .windows(2)
            .all(|w| w[0].nominal < w[1].nominal)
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

/// Zoll in mm.
const IN: f64 = 25.4;

#[test]
fn unified_mean_dims() {
    // Mittelwerte zum Abgleich mit Fusion (Plan, Task 2), in mm.
    let unc = dims(Unified, "1/4-20 UNC", "2A", false).unwrap();
    near(unc.major, 6.2205, 0.003, "1/4-20 2A außen");
    near(unc.pitch_diameter, 5.4508, 0.003, "1/4-20 2A Flanke");
    near(unc.pitch, IN / 20.0, 1e-12, "1/4-20 Steigung");
    let unc = dims(Unified, "1/4-20 UNC", "2B", true).unwrap();
    near(unc.pitch_diameter, 5.588, 0.003, "1/4-20 2B Flanke");
    near(unc.minor, 5.1181, 0.003, "1/4-20 2B Kern");
    near(unc.major, 0.25 * IN, 1e-9, "1/4-20 2B außen = Nennmaß");
    let unf = dims(Unified, "1/4-28 UNF", "2A", false).unwrap();
    near(unf.pitch_diameter, 5.6947, 0.003, "1/4-28 2A Flanke");
    let unf = dims(Unified, "1/4-28 UNF", "2B", true).unwrap();
    near(unf.pitch_diameter, 5.8166, 0.003, "1/4-28 2B Flanke");
}

/// (Bezeichnung, Klasse, Grenzmaße in Zoll). Außen: d max, d min, d2 max, d2 min;
/// innen: D1 min, D1 max, D2 max, D2 min. Nicht aufgenommen: #12-32 UNEF 2A und
/// 1 1/2-18 UNEF 2B, deren Tabellenwerte um 0,0002 bzw. 0,001 Zoll von der Formel abweichen
/// (offene-punkte.md, TP 11 Bohrung).
const UNIFIED_LIMITS: &[(&str, &str, [f64; 4])] = &[
    ("#0-80 UNF", "2A", [0.0595, 0.0563, 0.0514, 0.0496]),
    ("#0-80 UNF", "2B", [0.0465, 0.0514, 0.0542, 0.0519]),
    ("#0-80 UNF", "3A", [0.0600, 0.0568, 0.0519, 0.0506]),
    ("#0-80 UNF", "3B", [0.0465, 0.0514, 0.0536, 0.0519]),
    ("#4-40 UNC", "2A", [0.1112, 0.1061, 0.0950, 0.0925]),
    ("#4-40 UNC", "2B", [0.0849, 0.0939, 0.0991, 0.0958]),
    ("#4-40 UNC", "3A", [0.1120, 0.1069, 0.0958, 0.0939]),
    ("#4-40 UNC", "3B", [0.0849, 0.0939, 0.0982, 0.0958]),
    ("#6-40 UNF", "2A", [0.1372, 0.1321, 0.1210, 0.1184]),
    ("#6-40 UNF", "2B", [0.1110, 0.1190, 0.1252, 0.1218]),
    ("#6-40 UNF", "3A", [0.1380, 0.1329, 0.1218, 0.1198]),
    ("#6-40 UNF", "3B", [0.1110, 0.1186, 0.1243, 0.1218]),
    ("#10-24 UNC", "2A", [0.1890, 0.1818, 0.1619, 0.1586]),
    ("#10-24 UNC", "2B", [0.1450, 0.1560, 0.1672, 0.1629]),
    ("#10-24 UNC", "3A", [0.1900, 0.1828, 0.1629, 0.1604]),
    ("#10-24 UNC", "3B", [0.1450, 0.1555, 0.1661, 0.1629]),
    ("#10-32 UNF", "2A", [0.1891, 0.1831, 0.1688, 0.1658]),
    ("#10-32 UNF", "2B", [0.1560, 0.1640, 0.1736, 0.1697]),
    ("#10-32 UNF", "3A", [0.1900, 0.1840, 0.1697, 0.1674]),
    ("#10-32 UNF", "3B", [0.1560, 0.1641, 0.1726, 0.1697]),
    ("#12-28 UNF", "2A", [0.2150, 0.2085, 0.1918, 0.1886]),
    ("#12-28 UNF", "2B", [0.1770, 0.1860, 0.1970, 0.1928]),
    ("#12-28 UNF", "3A", [0.2160, 0.2095, 0.1928, 0.1904]),
    ("#12-28 UNF", "3B", [0.1770, 0.1857, 0.1959, 0.1928]),
    ("1/4-20 UNC", "1A", [0.2489, 0.2367, 0.2164, 0.2108]),
    ("1/4-20 UNC", "1B", [0.1960, 0.2070, 0.2248, 0.2175]),
    ("1/4-20 UNC", "2A", [0.2489, 0.2408, 0.2164, 0.2127]),
    ("1/4-20 UNC", "2B", [0.1960, 0.2070, 0.2224, 0.2175]),
    ("1/4-20 UNC", "3A", [0.2500, 0.2419, 0.2175, 0.2147]),
    ("1/4-20 UNC", "3B", [0.1960, 0.2067, 0.2211, 0.2175]),
    ("1/4-28 UNF", "1A", [0.2490, 0.2392, 0.2258, 0.2208]),
    ("1/4-28 UNF", "1B", [0.2110, 0.2200, 0.2333, 0.2268]),
    ("1/4-28 UNF", "2A", [0.2490, 0.2425, 0.2258, 0.2225]),
    ("1/4-28 UNF", "2B", [0.2110, 0.2200, 0.2311, 0.2268]),
    ("1/4-28 UNF", "3A", [0.2500, 0.2435, 0.2268, 0.2243]),
    ("1/4-28 UNF", "3B", [0.2110, 0.2190, 0.2300, 0.2268]),
    ("1/4-32 UNEF", "2A", [0.2490, 0.2430, 0.2287, 0.2255]),
    ("1/4-32 UNEF", "2B", [0.2160, 0.2240, 0.2339, 0.2297]),
    ("1/4-32 UNEF", "3A", [0.2500, 0.2440, 0.2297, 0.2273]),
    ("1/4-32 UNEF", "3B", [0.2160, 0.2229, 0.2328, 0.2297]),
    ("3/8-16 UNC", "1A", [0.3737, 0.3595, 0.3331, 0.3266]),
    ("3/8-16 UNC", "1B", [0.3070, 0.3210, 0.3429, 0.3344]),
    ("3/8-16 UNC", "2A", [0.3737, 0.3643, 0.3331, 0.3287]),
    ("3/8-16 UNC", "2B", [0.3070, 0.3210, 0.3401, 0.3344]),
    ("3/8-16 UNC", "3A", [0.3750, 0.3656, 0.3344, 0.3311]),
    ("3/8-16 UNC", "3B", [0.3070, 0.3182, 0.3387, 0.3344]),
    ("7/16-28 UNEF", "2A", [0.4364, 0.4299, 0.4132, 0.4096]),
    ("7/16-28 UNEF", "2B", [0.3990, 0.4070, 0.4189, 0.4143]),
    ("7/16-28 UNEF", "3A", [0.4375, 0.4310, 0.4143, 0.4116]),
    ("7/16-28 UNEF", "3B", [0.3990, 0.4051, 0.4178, 0.4143]),
    ("1/2-13 UNC", "1A", [0.4985, 0.4822, 0.4485, 0.4411]),
    ("1/2-13 UNC", "1B", [0.4170, 0.4340, 0.4597, 0.4500]),
    ("1/2-13 UNC", "2A", [0.4985, 0.4876, 0.4485, 0.4435]),
    ("1/2-13 UNC", "2B", [0.4170, 0.4340, 0.4565, 0.4500]),
    ("1/2-13 UNC", "3A", [0.5000, 0.4891, 0.4500, 0.4463]),
    ("1/2-13 UNC", "3B", [0.4170, 0.4284, 0.4548, 0.4500]),
    ("1/2-20 UNF", "1A", [0.4987, 0.4865, 0.4662, 0.4598]),
    ("1/2-20 UNF", "1B", [0.4460, 0.4570, 0.4759, 0.4675]),
    ("1/2-20 UNF", "2A", [0.4987, 0.4906, 0.4662, 0.4619]),
    ("1/2-20 UNF", "2B", [0.4460, 0.4570, 0.4731, 0.4675]),
    ("1/2-20 UNF", "3A", [0.5000, 0.4919, 0.4675, 0.4643]),
    ("1/2-20 UNF", "3B", [0.4460, 0.4537, 0.4717, 0.4675]),
    ("9/16-24 UNEF", "2A", [0.5613, 0.5541, 0.5342, 0.5303]),
    ("9/16-24 UNEF", "2B", [0.5170, 0.5270, 0.5405, 0.5354]),
    ("9/16-24 UNEF", "3A", [0.5625, 0.5553, 0.5354, 0.5325]),
    ("9/16-24 UNEF", "3B", [0.5170, 0.5244, 0.5392, 0.5354]),
    ("1 1/4-7 UNC", "1A", [1.2478, 1.2232, 1.1550, 1.1439]),
    ("1 1/4-7 UNC", "1B", [1.0950, 1.1230, 1.1716, 1.1572]),
    ("1 1/4-7 UNC", "2A", [1.2478, 1.2314, 1.1550, 1.1476]),
    ("1 1/4-7 UNC", "2B", [1.0950, 1.1230, 1.1668, 1.1572]),
    ("1 1/4-7 UNC", "3A", [1.2500, 1.2336, 1.1572, 1.1517]),
    ("1 1/4-7 UNC", "3B", [1.0950, 1.1125, 1.1644, 1.1572]),
    ("1 3/8-12 UNF", "1A", [1.3731, 1.3559, 1.3190, 1.3096]),
    ("1 3/8-12 UNF", "1B", [1.2850, 1.3030, 1.3332, 1.3209]),
    ("1 3/8-12 UNF", "2A", [1.3731, 1.3617, 1.3190, 1.3127]),
    ("1 3/8-12 UNF", "2B", [1.2850, 1.3030, 1.3291, 1.3209]),
    ("1 3/8-12 UNF", "3A", [1.3750, 1.3636, 1.3209, 1.3162]),
    ("1 3/8-12 UNF", "3B", [1.2850, 1.2948, 1.3270, 1.3209]),
    ("1 3/8-18 UNEF", "2A", [1.3735, 1.3648, 1.3374, 1.3325]),
    ("1 3/8-18 UNEF", "2B", [1.3150, 1.3280, 1.3452, 1.3389]),
    ("1 3/8-18 UNEF", "3A", [1.3750, 1.3663, 1.3389, 1.3353]),
    ("1 3/8-18 UNEF", "3B", [1.3150, 1.3230, 1.3436, 1.3389]),
    ("1 1/2-6 UNC", "1A", [1.4976, 1.4703, 1.3893, 1.3772]),
    ("1 1/2-6 UNC", "1B", [1.3200, 1.3500, 1.4075, 1.3917]),
    ("1 1/2-6 UNC", "2A", [1.4976, 1.4794, 1.3893, 1.3812]),
    ("1 1/2-6 UNC", "2B", [1.3200, 1.3500, 1.4022, 1.3917]),
    ("1 1/2-6 UNC", "3A", [1.5000, 1.4818, 1.3917, 1.3856]),
    ("1 1/2-6 UNC", "3B", [1.3200, 1.3396, 1.3996, 1.3917]),
    ("1-8 UNC", "2A", [0.9980, 0.9830, 0.9168, 0.9100]),
    ("1-8 UNC", "2B", [0.8650, 0.8900, 0.9276, 0.9188]),
    ("2-4.5 UNC", "2A", [1.9971, 1.9751, 1.8528, 1.8433]),
    ("2-4.5 UNC", "2B", [1.7590, 1.7950, 1.8681, 1.8557]),
    ("4-4 UNC", "2A", [3.9966, 3.9728, 3.8342, 3.8229]),
    ("4-4 UNC", "2B", [3.7290, 3.7670, 3.8523, 3.8376]),
];

#[test]
fn unified_matches_second_source() {
    // Toleranz: die Tabelle rundet Grenzmaße auf 0,0001 Zoll (eine Stelle Abweichung möglich),
    // die Bibliothek rundet die Mitte auf 0,0001 Zoll; zusammen höchstens 0,00015 Zoll.
    let tol = 0.00016 * IN;
    for &(d, class, [a, b, p_max, p_min]) in UNIFIED_LIMITS {
        let internal = class.ends_with('B');
        let t = dims(Unified, d, class, internal).unwrap_or_else(|| panic!("{d} {class}"));
        let what = format!("{d} {class}");
        near(
            t.pitch_diameter,
            (p_max + p_min) / 2.0 * IN,
            tol,
            &format!("{what} Flanke"),
        );
        if internal {
            near(t.minor, (a + b) / 2.0 * IN, tol, &format!("{what} Kern"));
        } else {
            near(t.major, (a + b) / 2.0 * IN, tol, &format!("{what} außen"));
        }
    }
}

#[test]
fn unified_classes_and_designations() {
    assert_eq!(classes(Unified, false), ["1A", "2A", "3A"]);
    assert_eq!(classes(Unified, true), ["1B", "2B", "3B"]);
    assert_eq!(
        designations(Unified, "1/4"),
        ["1/4-20 UNC", "1/4-28 UNF", "1/4-32 UNEF"]
    );
    assert_eq!(designations(Unified, "#10"), ["#10-24 UNC", "#10-32 UNF"]);
    assert_eq!(designations(Unified, "11/16"), ["11/16-24 UNEF"]);
    assert_eq!(designations(Unified, "2"), ["2-4.5 UNC"]);
    assert_eq!(sizes(Unified).first().unwrap().label, "#0");
    assert_eq!(sizes(Unified).last().unwrap().label, "4");
    // Klasse 1 nennt ASME B1.1 nur für UNC und UNF ab 1/4 Zoll.
    assert!(dims(Unified, "#10-24 UNC", "1A", false).is_none());
    assert!(dims(Unified, "1/4-32 UNEF", "1B", true).is_none());
    assert!(dims(Unified, "1/4-20 UNC", "2A", true).is_none());
    assert_eq!(suggest(Unified, 6.3, true).as_deref(), Some("1/4-20 UNC"));
}

#[test]
fn npt_and_rc_taper_dims() {
    let npt = taper_dims(Npt, "1/4 - 18 NPT").unwrap();
    near(npt.pitch, 1.4111, 0.0005, "NPT Steigung");
    near(npt.half_angle, 1.7899, 0.0005, "NPT halber Winkel");
    near(npt.drill, 10.7188, 0.05, "NPT Kernloch");
    near(npt.useful_length, 10.0203, 0.05, "NPT nutzbare Länge");
    let rc = taper_dims(RcTaper, "Rc 1/2").unwrap();
    near(rc.pitch, 1.8143, 0.0005, "Rc Steigung");
    near(rc.half_angle, 1.7899, 0.0005, "Rc halber Winkel");
    near(rc.useful_length, 15.0, 0.05, "Rc nutzbare Länge");
    assert!(taper_dims(Unified, "1/4-20 UNC").is_none());
    assert!(taper_dims(Npt, "Rc 1/2").is_none());
    assert!(dims(Npt, "1/4 - 18 NPT", "", true).is_none());
}

/// NPT: (Bezeichnung, E3 in Zoll, L1 in Zoll). Das Kernloch ist der Kerndurchmesser am Ende
/// der Einschraublänge L1 + L3: E3 - 0,8 P (Gewindehöhe h = 0,8 P).
const NPT_E3: &[(&str, f64, f64)] = &[
    ("1/16 - 27 NPT", 0.26424, 0.1600),
    ("1/8 - 27 NPT", 0.35656, 0.1615),
    ("1/4 - 18 NPT", 0.46697, 0.2278),
    ("3/8 - 18 NPT", 0.60160, 0.2400),
    ("1/2 - 14 NPT", 0.74504, 0.3200),
    ("3/4 - 14 NPT", 0.95429, 0.3390),
    ("1 - 11.5 NPT", 1.19733, 0.4000),
    ("1 1/4 - 11.5 NPT", 1.54083, 0.4200),
    ("1 1/2 - 11.5 NPT", 1.77978, 0.4200),
    ("2 - 11.5 NPT", 2.25272, 0.4360),
    ("2 1/2 - 8 NPT", 2.70391, 0.6820),
    ("3 - 8 NPT", 3.32500, 0.7660),
    ("3 1/2 - 8 NPT", 3.82188, 0.8210),
    ("4 - 8 NPT", 4.31875, 0.8440),
    ("5 - 8 NPT", 5.37511, 0.9370),
    ("6 - 8 NPT", 6.43047, 0.9580),
    ("8 - 8 NPT", 8.41797, 1.0630),
    ("10 - 8 NPT", 10.52969, 1.2100),
];

#[test]
fn npt_matches_second_source() {
    for &(d, e3, l1) in NPT_E3 {
        let t = taper_dims(Npt, d).unwrap_or_else(|| panic!("{d}"));
        let p = t.pitch / IN;
        near(
            t.drill,
            (e3 - 0.8 * p) * IN,
            0.00002 * IN,
            &format!("{d} Kernloch"),
        );
        // Nutzbare Länge L1 + L3; L3 sind drei Gänge bis 2 Zoll, sonst 0,25 Zoll.
        let l3 = if p > 0.1 { 0.25 } else { 3.0 * p };
        near(
            t.useful_length,
            (l1 + l3) * IN,
            0.0001 * IN,
            &format!("{d} Länge"),
        );
    }
}

/// G und Rc: (Größe, Gänge auf 25,4 mm, d, d1 in mm, Prüflänge in mm) aus Wikipedia.
const BSP: &[(&str, f64, f64, f64, f64)] = &[
    ("1/16", 28.0, 7.723, 6.561, 4.0),
    ("1/8", 28.0, 9.728, 8.566, 4.0),
    ("1/4", 19.0, 13.157, 11.445, 6.0),
    ("3/8", 19.0, 16.662, 14.950, 6.4),
    ("1/2", 14.0, 20.955, 18.631, 8.2),
    ("3/4", 14.0, 26.441, 24.117, 9.5),
    ("1", 11.0, 33.249, 30.291, 10.4),
    ("1 1/4", 11.0, 41.910, 38.952, 12.7),
    ("1 1/2", 11.0, 47.803, 44.845, 12.7),
    ("2", 11.0, 59.614, 56.656, 15.9),
    ("2 1/2", 11.0, 75.184, 72.226, 17.5),
    ("3", 11.0, 87.884, 84.926, 20.6),
    ("4", 11.0, 113.030, 110.072, 25.4),
    ("5", 11.0, 138.430, 135.472, 28.6),
    ("6", 11.0, 163.830, 160.872, 28.6),
];

#[test]
fn pipe_threads_match_second_source() {
    for &(size, n, d, d1, gauge) in BSP {
        let g = format!("G {size}");
        let p = IN / n;
        let inner = dims(PipeParallel, &g, classes(PipeParallel, true)[0], true).unwrap();
        near(inner.major, d, 1e-9, &g);
        near(inner.pitch, p, 1e-12, &g);
        // Innen liegen Flanke und Kern im Plus, außen im Minus (ISO 228-1).
        assert!(inner.minor > d1 && inner.minor < d1 + 0.65, "{g}");
        let a = dims(PipeParallel, &g, "A", false).unwrap();
        let b = dims(PipeParallel, &g, "B", false).unwrap();
        assert!(a.major < d && a.major > d - 0.22, "{g}");
        assert!(b.pitch_diameter < a.pitch_diameter, "{g}");
        let rc = taper_dims(RcTaper, &format!("Rc {size}")).unwrap();
        near(rc.pitch, p, 1e-12, &g);
        // Nutzbare Länge innen: Prüflänge + Toleranz + Einschraubzugabe, also mehr als die
        // Prüflänge; das Kernloch ist der Kern an ihrem Ende (Kegel 1:16).
        assert!(rc.useful_length > gauge + 3.0, "{g}");
        near(rc.drill, d1 - rc.useful_length / 16.0, 1e-9, &g);
    }
    let g = dims(PipeParallel, "G 1/2", "A", false).unwrap();
    // ISO 228-1, Tabelle 1: Td = 0,284, Td2(A) = 0,142.
    near(g.major, 20.955 - 0.142, 1e-9, "G 1/2 A außen");
    near(g.pitch_diameter, 19.793 - 0.071, 1e-9, "G 1/2 A Flanke");
    assert_eq!(classes(PipeParallel, false), ["A", "B"]);
}

#[test]
fn every_inch_and_pipe_designation_has_dims() {
    let expect_first = [
        (Unified, "#0-80 UNF"),
        (PipeParallel, "G 1/16"),
        (Npt, "1/16 - 27 NPT"),
        (RcTaper, "Rc 1/16"),
    ];
    for (s, first) in expect_first {
        let mut last = 0.0;
        let mut all = Vec::new();
        for size in sizes(s) {
            assert!(size.nominal > last, "{s:?} {}", size.label);
            last = size.nominal;
            let list = designations(s, size.label);
            assert!(!list.is_empty(), "{s:?} {}", size.label);
            all.extend(list);
        }
        assert_eq!(all[0], first);
        for d in &all {
            if matches!(s, Npt | RcTaper) {
                let t = taper_dims(s, d).expect(d);
                assert!(t.drill > 0.0 && t.useful_length > 0.0, "{d}");
                continue;
            }
            let mut found = 0;
            for internal in [true, false] {
                for class in classes(s, internal) {
                    let Some(t) = dims(s, d, class, internal) else {
                        continue;
                    };
                    found += 1;
                    assert!(t.major > t.pitch_diameter, "{d} {class}");
                    assert!(t.pitch_diameter > t.minor && t.minor > 0.0, "{d} {class}");
                }
            }
            // Unified: mindestens Klasse 2 und 3 innen und außen; G: innen eine, außen A und B.
            let min = if s == PipeParallel { 3 } else { 4 };
            assert!(found >= min, "{d}");
        }
    }
    assert_eq!(designations(PipeParallel, "1/4"), ["G 1/4"]);
    assert_eq!(designations(Npt, "1/4"), ["1/4 - 18 NPT"]);
    assert_eq!(designations(RcTaper, "1/2"), ["Rc 1/2"]);
    assert!(classes(Npt, true).is_empty() && classes(RcTaper, false).is_empty());
}

#[test]
fn unified_external_minor_is_unr_max() {
    // Fusion-Abgleich (Korrekturrunde 1), mm.
    for (d, class, want) in [
        ("1/4-20 UNC", "1A", 4.8108),
        ("1/4-20 UNC", "2A", 4.8108),
        ("1/4-20 UNC", "3A", 4.8387),
        ("1/4-28 UNF", "1A", 5.2426),
        ("1/4-28 UNF", "2A", 5.2426),
        ("1/4-28 UNF", "3A", 5.268),
    ] {
        let t = dims(Unified, d, class, false).unwrap();
        near(t.minor, want, 0.003, &format!("{d} {class} Kern"));
    }
    // „UNR Minor Dia“ (Größtmaß, Referenz) aus efunda, Zoll.
    for (d, class, unr) in [
        ("#0-80 UNF", "2A", 0.0446),
        ("#4-40 UNC", "3A", 0.0822),
        ("#10-24 UNC", "2A", 0.1394),
        ("#10-32 UNF", "3A", 0.1528),
        ("1/4-32 UNEF", "2A", 0.2118),
        ("3/8-16 UNC", "1A", 0.2992),
        ("1/2-20 UNF", "3A", 0.4405),
        ("9/16-24 UNEF", "2A", 0.5117),
        ("1 1/4-7 UNC", "2A", 1.0777),
        ("1 3/8-12 UNF", "1A", 1.2739),
        ("1 1/2-18 UNEF", "3A", 1.4339),
    ] {
        let t = dims(Unified, d, class, false).unwrap();
        near(t.minor, unr * IN, 1e-9, &format!("{d} {class} UNR-Kern"));
    }
}

/// Rc: nutzbare Länge bei größter Prüflänge (ISO 7-1:1994, Tabelle 1, Spalte 16), mm.
const RC_USEFUL: &[(&str, f64)] = &[
    ("Rc 1/16", 7.4),
    ("Rc 1/8", 7.4),
    ("Rc 1/4", 11.0),
    ("Rc 3/8", 11.4),
    ("Rc 1/2", 15.0),
    ("Rc 3/4", 16.3),
    ("Rc 1", 19.1),
    ("Rc 1 1/4", 21.4),
    ("Rc 1 1/2", 21.4),
    ("Rc 2", 25.7),
    ("Rc 2 1/2", 30.2),
    ("Rc 3", 33.3),
    ("Rc 4", 39.3),
    ("Rc 5", 43.6),
    ("Rc 6", 43.6),
];

#[test]
fn rc_useful_length_from_table() {
    let all: Vec<String> = sizes(RcTaper)
        .iter()
        .flat_map(|s| designations(RcTaper, s.label))
        .collect();
    assert_eq!(all.len(), RC_USEFUL.len());
    for &(d, useful) in RC_USEFUL {
        let t = taper_dims(RcTaper, d).unwrap_or_else(|| panic!("{d}"));
        near(t.useful_length, useful, 1e-9, d);
    }
}

/// G: d, d2, d1, TD2 (= Td2 Klasse A), TD1, Td in mm (ISO 228-1:2000, Tabelle 1).
const G_TABLE: &[(&str, [f64; 6])] = &[
    ("G 1/16", [7.723, 7.142, 6.561, 0.107, 0.282, 0.214]),
    ("G 1/4", [13.157, 12.301, 11.445, 0.125, 0.445, 0.250]),
    ("G 7/8", [30.201, 29.039, 27.877, 0.142, 0.541, 0.284]),
    ("G 1", [33.249, 31.770, 30.291, 0.180, 0.640, 0.360]),
    ("G 2 1/4", [65.710, 64.231, 62.752, 0.217, 0.640, 0.434]),
];

#[test]
fn g_tolerances_from_table() {
    for &(g, [d, d2, d1, td2, td1, td]) in G_TABLE {
        let inner = dims(PipeParallel, g, "", true).unwrap();
        near(inner.major, d, 1e-9, g);
        near(inner.pitch_diameter, d2 + td2 / 2.0, 1e-9, g);
        near(inner.minor, d1 + td1 / 2.0, 1e-9, g);
        let a = dims(PipeParallel, g, "A", false).unwrap();
        near(a.major, d - td / 2.0, 1e-9, g);
        near(a.pitch_diameter, d2 - td2 / 2.0, 1e-9, g);
        let b = dims(PipeParallel, g, "B", false).unwrap();
        near(b.pitch_diameter, d2 - td2, 1e-9, g);
    }
}

/// Für die Bohrung zählt der Kerndurchmesser (in Fusion gemessen).
#[test]
fn a_hole_suggests_the_size_by_its_minor_diameter() {
    for (drill, expected) in [
        (10.0, "M12x1.75"),
        (20.0, "M22x2.5"),
        (8.5, "M10x1.5"),
        // M2,3 fehlt in der Bibliothek: die nächste vorhandene Größe.
        (1.875, "M2.2x0.45"),
        (5.0, "M6x1"),
        (0.01, "M1x0.25"),
    ] {
        assert_eq!(
            suggest_for_hole(IsoMetric, drill).as_deref(),
            Some(expected),
            "Ø {drill}"
        );
    }
    assert_eq!(
        suggest_for_hole(Unified, 5.2).as_deref(),
        Some("1/4-20 UNC")
    );
    for bad in [f64::NAN, 0.0, -1.0] {
        assert_eq!(suggest_for_hole(IsoMetric, bad), None);
    }
}

/// Genau zwischen zwei Größen gewinnt die kleinere.
#[test]
fn a_tie_between_two_minor_diameters_takes_the_smaller_size() {
    let coarse = |size: &str| designations(IsoMetric, size).remove(0);
    let minor = |d: &str| dims(IsoMetric, d, "6H", true).unwrap().minor;
    // Vorgeschlagen werden nur Größen mit Regelgewinde.
    let known: Vec<_> = sizes(IsoMetric)
        .iter()
        .filter(|z| {
            suggest(IsoMetric, z.nominal, true)
                .unwrap()
                .starts_with(&format!("{}x", z.label))
        })
        .collect();
    assert_eq!(known.len(), sizes(IsoMetric).len() - 11);
    for w in known.windows(2) {
        let (small, large) = (coarse(w[0].label), coarse(w[1].label));
        let middle = (minor(&small) + minor(&large)) / 2.0;
        assert_eq!(
            suggest_for_hole(IsoMetric, middle),
            Some(small),
            "Ø {middle}"
        );
    }
}
