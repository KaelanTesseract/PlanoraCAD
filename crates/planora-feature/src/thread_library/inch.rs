//! Unified-Zollgewinde UNC, UNF und UNEF, Nr. 0 bis 4 Zoll (nur Zahlen, Zugriff 2026-12-23).
//!
//! Norm: ASME B1.1-2003 „Unified Inch Screw Threads (UN and UNR Thread Form)“; Größen und
//! Gangzahlen aus Tabelle 1, Formeln aus den Abschnitten 5.8.1 (außen), 5.8.2 (innen) und 8.3
//! (Grenzmaße), Profilmaße aus Tabelle 5.
//!
//! Frei lesbare Quellen:
//! - Größen und Gangzahlen: https://en.wikipedia.org/wiki/Unified_Thread_Standard (UNC, UNF),
//!   https://www.efunda.com/designstandards/screws/screwunc.cfm, `screwunf.cfm`, `screwunef.cfm`
//!   und https://amesweb.info/Screws/Tables/Thread-Pitch-Chart-UNC-UNF-UNEF-UN.aspx (UNEF mit
//!   den Zwischengrößen 11/16 bis 1 11/16).
//! - Formeln und Klassenfaktoren: https://cw-mfg.com/resources/unified-thread-calculator
//!   (nach ASME B1.1-2003) und https://kaspercalc.com/InternalThreadTool.html (nach ASME
//!   B1.1-2024, Abschnitte 5.8.2(c) und 8.3.2).
//!
//! Formeln (Zoll, D Nenndurchmesser, P = 1/Gangzahl, LE Einschraublänge):
//! - Grundprofil: d2 = D - 0,649519 P, d1 = D - 1,082532 P.
//! - Flankentoleranz 2A: Td2 = 0,0015 D^(1/3) + 0,0015 LE^(1/2) + 0,015 P^(2/3); LE = D für
//!   UNC und UNF, LE = 9 P für UNEF. Faktoren: 1A 1,5; 2A 1; 3A 0,75; 1B 1,95; 2B 1,3; 3B 0,975.
//! - Spiel (nur 1A und 2A): 0,3 · Td2(2A). Größtmaß außen = Nennmaß - Spiel.
//! - Außendurchmesser-Toleranz: 1A 0,090 P^(2/3), 2A und 3A 0,060 P^(2/3).
//! - Innen: Kleinstmaße = Grundprofil, Kerntoleranz 1B/2B unter 1/4 Zoll
//!   0,05 P^(2/3) + 0,03 P/D - 0,002, begrenzt auf 0,25 P - 0,4 P² bis 0,394 P; ab 1/4 Zoll
//!   0,25 P - 0,4 P² (bis 4 Gänge), sonst 0,15 P. 3B: 0,05 P^(2/3) + 0,03 P/D - 0,002, höchstens
//!   0,394 P, mindestens 0,23 P - 1,5 P² (ab 13 Gängen) bzw. 0,12 P.
//!
//! Rundung (cw-mfg: Td2 auf sechs Stellen, Grenzmaße auf vier, Kern 1B/2B ab 0,138 Zoll auf drei;
//! 3B-Kleinstmaß ebenso auf drei): Td2 wird auf 0,000001 Zoll gerundet, Spiel und Toleranzen auf
//! 0,0001 Zoll, das Grundprofil auf 0,0001 Zoll; die Grenzmaße entstehen aus diesen gerundeten
//! Werten. Gegen die Tabellenwerte (efunda, amesweb; Nachrechnung 2026-12-23) stimmen 215 von
//! 230 Zeilen genau, 13 weichen in einem Grenzmaß um 0,0001 Zoll ab (meist UNEF), zwei mehr
//! (offene-punkte.md). Der Test prüft eine Auswahl.
//!
//! Mittlere Maße: Mitte der Grenzmaße, auf 0,0001 Zoll aufgerundet (Tabellengenauigkeit; so
//! treffen die Abgleichwerte aus Fusion für 1/4-20 UNC und 1/4-28 UNF genau). Innen gibt die Norm
//! kein Größtmaß für den Außendurchmesser: es gilt das Nennmaß. Außen gilt für den Kern wie in
//! Fusion das UNR-Größtmaß „Minor Diameter max. (Reference)“ (Tabelle 2, Abschnitt 8.3.1(e)):
//! d - Spiel - 1,190786 P = d1 - H/8 - Spiel mit H/8 = 0,108253 P, gerundet wie die übrigen
//! Grenzmaße (d1 und H/8 je auf 0,0001 Zoll). Frei lesbare Tabellen mit dieser Spalte:
//! https://www.efunda.com/designstandards/screws/unified.cfm (Spalte „UNR Minor Dia“, alle
//! Klassen) und https://amesweb.info/screws/unc-thread-chart.aspx („Minor max“, 2A); Formel bei
//! cw-mfg (oben). Gegen 145 Tabellenzeilen stimmen alle bis auf #12-32 UNEF (Spiel, siehe unten),
//! einen Druckfehler und zwei amesweb-Zeilen (je 0,0001 Zoll).
//!
//! Klasse 1A/1B nennt die Norm nur für UNC und UNF ab 1/4 Zoll; sonst gibt es keine Maße.

use super::{ThreadDims, ThreadSize};

/// Zoll in mm.
const INCH: f64 = 25.4;
/// Reihen in der Reihenfolge der Bezeichnungen.
const SERIES: [&str; 3] = ["UNC", "UNF", "UNEF"];
const UNEF: usize = 2;

/// Ein Eintrag je Durchmesser: Nennmaß in 0,0001 Zoll, Gangzahl je Reihe UNC, UNF, UNEF (0 =
/// nicht genormt).
macro_rules! series {
    ($($label:literal $d:literal: $unc:literal $unf:literal $unef:literal;)+) => {
        pub(super) const SIZES: &[ThreadSize] = &[
            $(ThreadSize { label: $label, nominal: $d as f64 * INCH / 1e4 }),+
        ];
        const ROWS: &[(u32, [f64; 3])] = &[$(($d, [$unc, $unf, $unef])),+];
    };
}

series! {
    "#0" 600: 0.0 80.0 0.0;
    "#1" 730: 64.0 72.0 0.0;
    "#2" 860: 56.0 64.0 0.0;
    "#3" 990: 48.0 56.0 0.0;
    "#4" 1120: 40.0 48.0 0.0;
    "#5" 1250: 40.0 44.0 0.0;
    "#6" 1380: 32.0 40.0 0.0;
    "#8" 1640: 32.0 36.0 0.0;
    "#10" 1900: 24.0 32.0 0.0;
    "#12" 2160: 24.0 28.0 32.0;
    "1/4" 2500: 20.0 28.0 32.0;
    "5/16" 3125: 18.0 24.0 32.0;
    "3/8" 3750: 16.0 24.0 32.0;
    "7/16" 4375: 14.0 20.0 28.0;
    "1/2" 5000: 13.0 20.0 28.0;
    "9/16" 5625: 12.0 18.0 24.0;
    "5/8" 6250: 11.0 18.0 24.0;
    "11/16" 6875: 0.0 0.0 24.0;
    "3/4" 7500: 10.0 16.0 20.0;
    "13/16" 8125: 0.0 0.0 20.0;
    "7/8" 8750: 9.0 14.0 20.0;
    "15/16" 9375: 0.0 0.0 20.0;
    "1" 10000: 8.0 12.0 20.0;
    "1 1/16" 10625: 0.0 0.0 18.0;
    "1 1/8" 11250: 7.0 12.0 18.0;
    "1 3/16" 11875: 0.0 0.0 18.0;
    "1 1/4" 12500: 7.0 12.0 18.0;
    "1 5/16" 13125: 0.0 0.0 18.0;
    "1 3/8" 13750: 6.0 12.0 18.0;
    "1 7/16" 14375: 0.0 0.0 18.0;
    "1 1/2" 15000: 6.0 12.0 18.0;
    "1 9/16" 15625: 0.0 0.0 18.0;
    "1 5/8" 16250: 0.0 0.0 18.0;
    "1 11/16" 16875: 0.0 0.0 18.0;
    "1 3/4" 17500: 5.0 0.0 0.0;
    "2" 20000: 4.5 0.0 0.0;
    "2 1/4" 22500: 4.5 0.0 0.0;
    "2 1/2" 25000: 4.0 0.0 0.0;
    "2 3/4" 27500: 4.0 0.0 0.0;
    "3" 30000: 4.0 0.0 0.0;
    "3 1/4" 32500: 4.0 0.0 0.0;
    "3 1/2" 35000: 4.0 0.0 0.0;
    "3 3/4" 37500: 4.0 0.0 0.0;
    "4" 40000: 4.0 0.0 0.0;
}

fn label_of(size: &ThreadSize, tpi: f64, series: usize) -> String {
    format!("{}-{tpi} {}", size.label, SERIES[series])
}

pub(super) fn designations(size: &str) -> Vec<String> {
    SIZES
        .iter()
        .zip(ROWS)
        .find(|(s, _)| s.label == size)
        .map(|(s, (_, tpi))| {
            (0..SERIES.len())
                .filter(|&i| tpi[i] > 0.0)
                .map(|i| label_of(s, tpi[i], i))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn classes(internal: bool) -> &'static [&'static str] {
    if internal {
        &["1B", "2B", "3B"]
    } else {
        &["1A", "2A", "3A"]
    }
}

/// Auf `scale` Einheiten je Zoll gerundet, Hälften aufwärts (kleiner Zuschlag gegen
/// Darstellungsfehler wie 0,00165 · 10⁴ = 16,4999…).
fn units(x: f64, scale: f64) -> i64 {
    (x * scale + 0.5 + 1e-7).floor() as i64
}

/// Auf 0,0001 Zoll gerundet.
fn u4(x: f64) -> i64 {
    units(x, 1e4)
}

/// Auf 0,001 Zoll gerundeter Wert in 0,0001 Zoll.
fn to_thousandths(u: i64) -> i64 {
    (u + 5).div_euclid(10) * 10
}

/// Mitte zweier Grenzmaße (0,0001 Zoll) in mm, auf 0,0001 Zoll aufgerundet.
fn mean_mm(a: i64, b: i64) -> f64 {
    (a + b + 1).div_euclid(2) as f64 * INCH / 1e4
}

/// Kerntoleranz innen in Zoll (Abschnitt 5.8.2(c)).
fn minor_tolerance(d: f64, p: f64, class3: bool) -> f64 {
    let formula = 0.05 * p.powf(2.0 / 3.0) + 0.03 * p / d - 0.002;
    if class3 {
        let lower = if 1.0 / p >= 13.0 {
            0.23 * p - 1.5 * p * p
        } else {
            0.12 * p
        };
        formula.min(0.394 * p).max(lower)
    } else if d < 0.25 {
        formula.max(0.25 * p - 0.4 * p * p).min(0.394 * p)
    } else if 1.0 / p >= 4.0 {
        0.25 * p - 0.4 * p * p
    } else {
        0.15 * p
    }
}

pub(super) fn dims(designation: &str, class: &str, internal: bool) -> Option<ThreadDims> {
    if !classes(internal).contains(&class) {
        return None;
    }
    let (&(d_u, tpi), series) = SIZES.iter().zip(ROWS).find_map(|(s, row)| {
        (0..SERIES.len())
            .find(|&i| row.1[i] > 0.0 && label_of(s, row.1[i], i) == designation)
            .map(|i| (row, i))
    })?;
    let tpi = tpi[series];
    let d = f64::from(d_u) / 1e4;
    let p = 1.0 / tpi;
    let d_u = i64::from(d_u);
    // Klasse 1 nur für UNC und UNF ab 1/4 Zoll (ASME B1.1, Tabelle 2).
    if class.starts_with('1') && (series == UNEF || d < 0.25) {
        return None;
    }
    let le = if series == UNEF { 9.0 * p } else { d };
    // Td2(2A) in 0,000001 Zoll.
    let td2 = units(
        0.0015 * d.cbrt() + 0.0015 * le.sqrt() + 0.015 * p.powf(2.0 / 3.0),
        1e6,
    );
    // Klassenfaktor in Tausendsteln; Toleranz auf 0,0001 Zoll.
    let factor = match class {
        "1A" => 1500,
        "2A" => 1000,
        "3A" => 750,
        "1B" => 1950,
        "2B" => 1300,
        _ => 975,
    };
    let tol = (factor * td2 + 50_000).div_euclid(100_000);
    let d2 = u4(d - 0.649519 * p);
    let d1 = u4(d - 1.082532 * p);
    let mm = |u: i64| u as f64 * INCH / 1e4;

    if internal {
        let class3 = class == "3B";
        let td1 = u4(minor_tolerance(d, p, class3));
        // Ab 0,138 Zoll gibt die Norm den Kern in drei Stellen (3B: nur das Kleinstmaß).
        let three = d >= 0.138;
        let minor_min = if three { to_thousandths(d1) } else { d1 };
        let minor_max = if three && !class3 {
            to_thousandths(d1 + td1)
        } else {
            d1 + td1
        };
        Some(ThreadDims {
            major: mm(d_u),
            pitch_diameter: mean_mm(d2, d2 + tol),
            minor: mean_mm(minor_min, minor_max),
            pitch: INCH * p,
        })
    } else {
        let allowance = if class == "3A" {
            0
        } else {
            (3 * td2 + 500).div_euclid(1000)
        };
        let major_tol = u4(if class == "1A" { 0.090 } else { 0.060 } * p.powf(2.0 / 3.0));
        let major_max = d_u - allowance;
        let pitch_max = d2 - allowance;
        let pitch_min = pitch_max - tol;
        Some(ThreadDims {
            major: mean_mm(major_max, major_max - major_tol),
            pitch_diameter: mean_mm(pitch_max, pitch_min),
            minor: mm(d1 - u4(0.108253 * p) - allowance),
            pitch: INCH * p,
        })
    }
}
