//! Durchgangslöcher und Senkmaße zu Schrauben (nur Zahlen, Zugriff 2026-12-23).
//!
//! ISO, Durchgangsloch (fein = `Close`, mittel = `Normal`, grob = `Loose`):
//! - ISO 273:1979, Tabelle in Abschnitt 2, als IS 1821:1987,
//!   https://law.resource.org/pub/in/bis/S01/is.1821.1987.pdf
//!
//! ISO, zylindrische Senkung (Schraube mit Innensechskant, ISO 4762, ohne Unterlegteil):
//! - DIN 974-1:2008-02, Reihe 1 (nur mit Namen genannt; keine frei lesbare Ausgabe verlinkt).
//!   Jeder Durchmesser steht in mindestens zwei der folgenden Seiten:
//!   https://dswerk.de/zylinderschrauben-din-912-iso-4762/
//!   https://neue-physik.de/353.9_Senkungen.php
//!   https://calibr.pro/tables/counterbore-size-chart/
//!   https://premsaindustries.com/en/resources/counterbore-countersink-chart
//!   https://schraube-mutter.de/bohrtabelle-fuer-zylinderschrauben/
//! - Tiefe: wie in den ersten drei Seiten. Nur M3, M4, M5, M6, M8, M10, M12, M16, M20 und M24
//!   sind so belegt; größere und die 2. Wahl siehe unten („In Fusion abgelesen“).
//! - Abweichung: schraube-mutter.de nennt für M2, M2,5 und M3 andere Durchmesser (4,3, 5,0 und
//!   6,0 statt 4,4, 5,5 und 6,5).
//!
//! ISO, konische Senkung 90°:
//! - ISO 15065:2005, Tabelle 1 (Senkschrauben mit Kopf nach ISO 7721, etwa ISO 2009),
//!   öffentliche Vorschau
//!   https://cdn.standards.iteh.ai/samples/37365/57c8c6dac6864ac5a6f7bfa6fdd06111/ISO-15065-2005.pdf
//! - zweite Quelle: https://engineersbible.com/countersunk-machine-ansi-metric/
//!
//! Zoll, Durchgangsloch:
//! - ASME B18.2.8-1999 (R2017), Tabelle „Clearance Holes for Inch Fasteners“ (nur mit Namen
//!   genannt). Jeder Wert steht in mindestens zwei der folgenden Seiten:
//!   https://tabelic.com/drills-holes/clearance-hole-chart/
//!   https://www.omnicalculator.com/construction/clearance-hole
//!   https://saolamfg.com/guides/clearance-hole-chart
//!   https://askmachinist.com/guides/bolt-clearance-hole-sizes
//!   https://stupidsimple.tools/pages/clearance-hole-size-calculator
//!   https://concretecalculate.com/clearance-hole-size-chart/
//!
//! Zoll, zylindrische Senkung (ASME B18.3, Anhang; Tiefe = größte Kopfhöhe = Nenndurchmesser):
//! - https://calibr.pro/tables/counterbore-size-chart/
//! - https://www.autodrill.com/wp-content/uploads/2012/04/CounterboredHolesChart.pdf
//! - https://mechcodex.com/reference/counterbore-countersink-dimensions
//!
//! Zoll, konische Senkung 82° (ASME B18.3, größter scharfkantiger Kopfdurchmesser):
//! - https://coldheaders.com/flat-head-socket-cap-screw-dimensions/
//! - https://fullerfasteners.com/tech/ansi-asme-b18-3-specifications-flat-socket-head-cap-screws/
//!
//! ISO, zylindrische Senkung für Sechskantschrauben (ISO 4017), Zugriff 2026-12-24:
//! - Durchmesser M4 bis M42: DIN 974-2 laut https://neue-physik.de/353.9_Senkungen.php, gleich den
//!   in Fusion angezeigten Werten.
//! - Tiefen, dazu M3, M48 und M56 ganz: in Fusion abgelesen (Entscheidung Dennis: wie Fusion). Die
//!   Tiefen der Internetseite sind 0,2 bis 1,3 mm kleiner; die Norm legt keine fest.
//!
//! In Fusion abgelesen am 2026-12-29 (nur Zahlen, Millimeter auf drei Stellen in Zoll umgerechnet):
//! - ISO 4762: M14, M18, M22, M27, M30, M33, M36, M42, M48, M56, M64.
//! - ISO 4017: M14, M18, M22, M27, M33, M64.
//! - Zoll, Zylinderkopf 1-1/8 bis 1-1/2, Senkkopf #12 und 9/16, Sechskant 1/4 bis 1-1/2. Bei #12,
//!   9/16 und über 1 Zoll stammt auch das Loch von dort, nur für die Passung `Normal`.
//!
//! Sonst gilt: Was weder zweifach belegt noch abgelesen ist, ist `None` (siehe
//! `docs/superpowers/offene-punkte.md`).

/// Normenfamilie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearanceStandard {
    Iso,
    Asme,
}

/// Passung: eng, mittel, weit (ISO 273: fein, mittel, grob).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Close,
    Normal,
    Loose,
}

/// Schraubenart; sie bestimmt die Senkung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fastener {
    SocketHead,
    Countersunk,
    HexHead,
}

/// Maße in mm, Winkel in Grad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClearanceDims {
    pub diameter: f64,
    /// (Durchmesser, Tiefe)
    pub counterbore: Option<(f64, f64)>,
    /// (Durchmesser, Winkel)
    pub countersink: Option<(f64, f64)>,
}

/// Eine Zeile: Größe, Löcher (eng, mittel, weit), zylindrische Senkung der Zylinderschraube
/// (Durchmesser, Tiefe), Durchmesser der konischen Senkung. 0 heißt nicht belegt, auch beim Loch.
type Row = (&'static str, [f64; 3], (f64, f64), f64);

const NONE: (f64, f64) = (0.0, 0.0);

#[rustfmt::skip]
const ISO: &[Row] = &[
    ("M1",   [1.1, 1.2, 1.3],    NONE,         0.0),
    ("M1.2", [1.3, 1.4, 1.5],    NONE,         0.0),
    ("M1.4", [1.5, 1.6, 1.8],    NONE,         0.0),
    ("M1.6", [1.7, 1.8, 2.0],    NONE,         0.0),
    ("M1.8", [2.0, 2.1, 2.2],    NONE,         0.0),
    ("M2",   [2.2, 2.4, 2.6],    NONE,         4.4),
    ("M2.5", [2.7, 2.9, 3.1],    NONE,         5.5),
    ("M3",   [3.2, 3.4, 3.6],    (6.5, 3.4),   6.3),
    ("M3.5", [3.7, 3.9, 4.2],    NONE,         8.2),
    ("M4",   [4.3, 4.5, 4.8],    (8.0, 4.4),   9.4),
    ("M4.5", [4.8, 5.0, 5.3],    NONE,         0.0),
    ("M5",   [5.3, 5.5, 5.8],    (10.0, 5.4),  10.4),
    ("M6",   [6.4, 6.6, 7.0],    (11.0, 6.4),  12.6),
    ("M7",   [7.4, 7.6, 8.0],    NONE,         0.0),
    ("M8",   [8.4, 9.0, 10.0],   (15.0, 8.6),  17.3),
    ("M10",  [10.5, 11.0, 12.0], (18.0, 10.6), 20.0),
    ("M12",  [13.0, 13.5, 14.5], (20.0, 12.6), 0.0),
    ("M14",  [15.0, 15.5, 16.5], (24.0, 15.0), 0.0),
    ("M16",  [17.0, 17.5, 18.5], (26.0, 16.6), 0.0),
    ("M18",  [19.0, 20.0, 21.0], (30.0, 19.5), 0.0),
    ("M20",  [21.0, 22.0, 24.0], (33.0, 20.6), 0.0),
    ("M22",  [23.0, 24.0, 26.0], (36.0, 23.5), 0.0),
    ("M24",  [25.0, 26.0, 28.0], (40.0, 24.8), 0.0),
    ("M27",  [28.0, 30.0, 32.0], (43.0, 28.5), 0.0),
    ("M30",  [31.0, 33.0, 35.0], (50.0, 32.0), 0.0),
    ("M33",  [34.0, 36.0, 38.0], (53.0, 35.0), 0.0),
    ("M36",  [37.0, 39.0, 42.0], (58.0, 38.0), 0.0),
    ("M39",  [40.0, 42.0, 45.0], NONE,         0.0),
    ("M42",  [43.0, 45.0, 48.0], (68.0, 44.0), 0.0),
    ("M45",  [46.0, 48.0, 52.0], NONE,         0.0),
    ("M48",  [50.0, 52.0, 56.0], (77.0, 50.0), 0.0),
    ("M52",  [54.0, 56.0, 62.0], NONE,         0.0),
    ("M56",  [58.0, 62.0, 66.0], (89.0, 60.0), 0.0),
    ("M60",  [62.0, 66.0, 70.0], NONE,         0.0),
    ("M64",  [66.0, 70.0, 74.0], (101.0, 68.0), 0.0),
];

/// Zoll, wie in den Tabellen.
#[rustfmt::skip]
const ASME: &[Row] = &[
    ("#0",   [0.067, 0.076, 0.094], (0.125, 0.060),  0.138),
    ("#1",   [0.081, 0.089, 0.104], NONE,            0.168),
    ("#2",   [0.094, 0.102, 0.116], (0.1875, 0.086), 0.197),
    ("#3",   [0.106, 0.116, 0.128], NONE,            0.226),
    ("#4",   [0.120, 0.128, 0.144], (0.21875, 0.112), 0.255),
    ("#5",   [0.141, 0.156, 0.172], (0.250, 0.125),  0.281),
    ("#6",   [0.154, 0.170, 0.185], (0.28125, 0.138), 0.307),
    ("#8",   [0.180, 0.196, 0.213], (0.3125, 0.164), 0.359),
    ("#10",  [0.206, 0.221, 0.238], (0.375, 0.190),  0.411),
    ("#12",  [0.0, 0.228, 0.0],     NONE,            0.438),
    ("1/4",  [0.266, 0.281, 0.297], (0.4375, 0.250), 0.531),
    ("5/16", [0.328, 0.344, 0.359], (0.53125, 0.3125), 0.656),
    ("3/8",  [0.391, 0.406, 0.422], (0.625, 0.375),  0.781),
    ("7/16", [0.453, 0.469, 0.484], (0.71875, 0.4375), 0.844),
    ("1/2",  [0.531, 0.562, 0.609], (0.8125, 0.500), 0.938),
    ("9/16", [0.0, 0.5937, 0.0],    NONE,            1.000),
    ("5/8",  [0.656, 0.688, 0.734], (1.000, 0.625),  1.188),
    ("3/4",  [0.781, 0.812, 0.906], (1.1875, 0.750), 1.438),
    ("7/8",  [0.906, 0.938, 1.031], (1.375, 0.875),  1.688),
    ("1",    [1.031, 1.094, 1.156], (1.625, 1.000),  1.938),
    ("1-1/8", [0.0, 1.1562, 0.0],   (1.8125, 1.125), 0.0),
    ("1-1/4", [0.0, 1.2812, 0.0],   (2.000, 1.250),  0.0),
    ("1-3/8", [0.0, 1.4062, 0.0],   (2.1875, 1.375), 0.0),
    ("1-1/2", [0.0, 1.5312, 0.0],   (2.375, 1.500),  0.0),
];

/// Zylindrische Senkung (Durchmesser, Tiefe) der Sechskantschraube ISO 4017.
const ISO_HEX: &[(&str, (f64, f64))] = &[
    ("M3", (11.0, 2.6)),
    ("M4", (13.0, 3.4)),
    ("M5", (15.0, 4.3)),
    ("M6", (18.0, 4.8)),
    ("M8", (24.0, 6.3)),
    ("M10", (28.0, 7.5)),
    ("M12", (33.0, 8.6)),
    ("M14", (36.0, 10.0)),
    ("M16", (40.0, 11.5)),
    ("M18", (43.0, 13.5)),
    ("M20", (46.0, 14.0)),
    ("M22", (50.0, 15.5)),
    ("M24", (58.0, 17.0)),
    ("M27", (61.0, 18.5)),
    ("M30", (73.0, 21.0)),
    ("M33", (76.0, 23.0)),
    ("M36", (82.0, 25.0)),
    ("M42", (98.0, 28.0)),
    ("M48", (112.0, 32.0)),
    ("M56", (125.0, 38.0)),
    ("M64", (140.0, 43.0)),
];

/// Zylindrische Senkung (Durchmesser, Tiefe) der Sechskantschraube in Zoll.
const ASME_HEX: &[(&str, (f64, f64))] = &[
    ("1/4", (0.75, 0.188)),
    ("5/16", (0.8125, 0.235)),
    ("3/8", (0.875, 0.268)),
    ("7/16", (1.0, 0.316)),
    ("1/2", (1.125, 0.364)),
    ("5/8", (1.375, 0.444)),
    ("3/4", (1.625, 0.524)),
    ("7/8", (2.0, 0.604)),
    ("1", (2.25, 0.7)),
    ("1-1/8", (2.531, 0.78)),
    ("1-1/4", (2.8125, 0.876)),
    ("1-3/8", (3.094, 0.94)),
    ("1-1/2", (3.375, 1.036)),
];

/// Gibt es die Größe für diese Schraubenart? #12 und 9/16 führt Fusion nur als Senkkopf, über
/// 1 Zoll sind nur Zylinder- und Sechskantkopf abgelesen.
fn offered(r: &Row, s: ClearanceStandard, f: Fastener) -> bool {
    if s == ClearanceStandard::Iso {
        return true;
    }
    match r.0 {
        "#12" | "9/16" => f == Fastener::Countersunk,
        "1-1/8" | "1-1/4" | "1-3/8" | "1-1/2" => f != Fastener::Countersunk,
        _ => true,
    }
}

fn table(s: ClearanceStandard) -> &'static [Row] {
    match s {
        ClearanceStandard::Iso => ISO,
        ClearanceStandard::Asme => ASME,
    }
}

/// Größen mit Durchgangsloch, aufsteigend. Ohne belegte Senkung gibt es trotzdem das Loch.
pub fn clearance_sizes(s: ClearanceStandard, f: Fastener) -> Vec<&'static str> {
    let rows = table(s).iter().filter(|r| offered(r, s, f));
    rows.map(|r| r.0).collect()
}

/// Maße in mm zu Größe und Passung; `None` bei unbekannter Größe und bei einer Passung ohne
/// belegtes Loch (#12, 9/16 und über 1 Zoll gibt es nur `Normal`).
pub fn clearance(s: ClearanceStandard, f: Fastener, size: &str, fit: Fit) -> Option<ClearanceDims> {
    let row = table(s).iter().find(|r| r.0 == size && offered(r, s, f))?;
    let &(_, holes, bore, sink) = row;
    let (unit, angle) = match s {
        ClearanceStandard::Iso => (1.0, 90.0),
        ClearanceStandard::Asme => (25.4, 82.0),
    };
    let hole = match fit {
        Fit::Close => holes[0],
        Fit::Normal => holes[1],
        Fit::Loose => holes[2],
    };
    if hole == 0.0 {
        return None;
    }
    let hex = |rows: &[(&str, (f64, f64))]| rows.iter().find(|r| r.0 == size).map_or(NONE, |r| r.1);
    let bore = match (s, f) {
        (_, Fastener::SocketHead) => bore,
        (ClearanceStandard::Iso, Fastener::HexHead) => hex(ISO_HEX),
        (ClearanceStandard::Asme, Fastener::HexHead) => hex(ASME_HEX),
        (_, Fastener::Countersunk) => NONE,
    };
    Some(ClearanceDims {
        diameter: hole * unit,
        counterbore: (bore.0 > 0.0).then_some((bore.0 * unit, bore.1 * unit)),
        countersink: (f == Fastener::Countersunk && sink > 0.0).then_some((sink * unit, angle)),
    })
}
