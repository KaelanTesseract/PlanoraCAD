//! ISO metrisches Gewinde M1 bis M64 (nur Zahlen, Zugriff 2026-12-23).
//!
//! Quellen:
//! - Durchmesser und Steigungen: ISO 261:1998, Tabelle 2, als IS 4218 (Part 2):2001,
//!   https://law.resource.org/pub/in/bis/S01/is.4218.2.2001.pdf
//! - Dritte Wahl (M5.5, M15, M25, M28, M32, M35, M40, M50, M55, M58, M62; Zugriff 2026-12-29): nur
//!   Steigungen, die beide Tabellen nennen,
//!   https://www.engineeringtoolbox.com/metric-threads-d_777.html und
//!   https://de.wikipedia.org/wiki/Metrisches_ISO-Gewinde. M17, M26, M38 und M35x2 stehen nur in
//!   einer davon und fehlen. Die Maße folgen aus denselben Formeln und Toleranzen wie bei den anderen.
//! - es (Lage g), TD1, Td: ISO 965-1:2013, Tabellen 1 bis 3, öffentliche Vorschau
//!   https://standards.iteh.ai/catalog/standards/sist/7569b74a-66b1-4c25-b2d4-70cac97b2741/iso-965-1-2013
//!   (Katalogseite, Inhalt per Skript geladen; die frühere Adresse unter cdn.standards.iteh.ai
//!   liefert 404). Der erste Durchmesserbereich der Tabellen beginnt „über 0,99 bis 1,4“, frei
//!   lesbar in ISO 965-1:1998, Tabelle 2:
//!   https://cdn.standards.iteh.ai/samples/5393/ad1e2a0a01c44650a1f949cf71b076e1/ISO-965-1-1998.pdf
//! - TD2 (und zur Gegenprobe TD1): ISO/R 965-1:1969, Tabellen 3 und 5,
//!   https://cdn.standards.iteh.ai/samples/1467/0260bea191744da9aa047a8cba64ae00/ISO-R-965-1-1969.pdf
//! - Klassen der kleinen Größen: ISO 965-2:2024, Abschnitt 5 (bis 1,4 mm 5H und 6h),
//!   https://cdn.standards.iteh.ai/samples/87890/690c4af45f494dbea186bd921fa9132e/ISO-965-2-2024.pdf
//!
//! - Formeln Td2, TD2 und Profilmaße: ASME B1.13M-2005 (R2015), Tabelle 2 und Rechenbeispiele
//!   (nur mit Namen genannt; keine frei lesbare Ausgabe der Norm verlinkt).
//! - dm (geometrisches Mittel des Durchmesserbereichs) und Grundprofil: RoyMech,
//!   https://www.roymech.co.uk/Useful_Tables/Screws/iso-metric-thread-tolerances/
//!
//! Td2 steht in keiner der frei lesbaren Seiten als Tabelle. Belegt sind (ASME B1.13M)
//! Td2(6) = 90 P^0,4 d^0,1 µm, TD2(6) = 1,32 Td2(6) und Td2(4) = 0,63 Td2(6). Die Norm rundet
//! auf die Vorzahlreihe R40 (Stufenverhältnis 10^(1/40)) und auf ganze µm (ISO/R 965-1:1969,
//! Abschnitt 12, Adresse oben). Daraus folgt: 1/1,32 sind 5 Stufen, also Td2(6) = 5 Stufen
//! unter dem Tabellenwert TD2(6); 0,63 sind 8 Stufen, also Td2(4) = 8 Stufen unter Td2(6).
//! Wo TD2(6) nicht genormt ist (P = 0,25), wird die Formel gerechnet und auf R40 gerundet.
//! Die Tests vergleichen mit Grenzmaßen aus einer zweiten Quelle.
//!
//! Profilmaße (H = 0,866025 P):
//! - d2 = D2 = d - 0,649519 P (= 3/4 H), D1 = d - 1,082532 P (= 5/4 H): Grundprofil,
//!   wie in der Norm auf 0,001 mm gerundet, bevor Abmaß und Toleranz dazukommen.
//! - Größtes Außenmaß innen: D_max = D2_max + 11/12 H = D2_max + 0,793857 P (ASME B1.13M).
//! - Mittlerer Kern außen: d2_mittel - 0,524519 P. ASME B1.13M gibt den flachen Kern als
//!   oberes Grenzmaß d1_max = d2_max - 0,433013 P (= H/2) und den gerundeten Kern als
//!   unteres d3_min = d2_min - 0,616025 P (= H - 2 · 0,125 P). Die Mitte beider ist
//!   d2_mittel - (0,433013 + 0,616025)/2 · P = d2_mittel - 0,524519 P.
//!
//! Nicht enthalten: Steigung 0,2 (M1 bis M1,8). Für sie ist innen nur Grad 4 genormt, und
//! Td2(6) ist nicht belegt. Von den Durchmessern der 3. Wahl stehen nur die mit
//! Regelgewinde in der Reihe (M9, M11).

use super::{ThreadDims, ThreadSize};

/// Ein Eintrag je Durchmesser: Regelsteigung zuerst, dann die Feinsteigungen.
macro_rules! series {
    ($($label:literal $nominal:literal: [$($pitch:literal),+];)+) => {
        pub(super) const SIZES: &[ThreadSize] = &[
            $(ThreadSize { label: $label, nominal: $nominal }),+
        ];
        const PITCHES: &[&[f64]] = &[$(&[$($pitch),+]),+];
    };
}

series! {
    "M1" 1.0: [0.25];
    "M1.1" 1.1: [0.25];
    "M1.2" 1.2: [0.25];
    "M1.4" 1.4: [0.3];
    "M1.6" 1.6: [0.35];
    "M1.8" 1.8: [0.35];
    "M2" 2.0: [0.4, 0.25];
    "M2.2" 2.2: [0.45, 0.25];
    "M2.5" 2.5: [0.45, 0.35];
    "M3" 3.0: [0.5, 0.35];
    "M3.5" 3.5: [0.6, 0.35];
    "M4" 4.0: [0.7, 0.5];
    "M4.5" 4.5: [0.75, 0.5];
    "M5" 5.0: [0.8, 0.5];
    "M5.5" 5.5: [0.5];
    "M6" 6.0: [1.0, 0.75];
    "M7" 7.0: [1.0, 0.75];
    "M8" 8.0: [1.25, 1.0, 0.75];
    "M9" 9.0: [1.25, 1.0, 0.75];
    "M10" 10.0: [1.5, 1.25, 1.0, 0.75];
    "M11" 11.0: [1.5, 1.0, 0.75];
    "M12" 12.0: [1.75, 1.5, 1.25, 1.0];
    "M14" 14.0: [2.0, 1.5, 1.25, 1.0];
    "M15" 15.0: [1.5, 1.0];
    "M16" 16.0: [2.0, 1.5, 1.0];
    "M18" 18.0: [2.5, 2.0, 1.5, 1.0];
    "M20" 20.0: [2.5, 2.0, 1.5, 1.0];
    "M22" 22.0: [2.5, 2.0, 1.5, 1.0];
    "M24" 24.0: [3.0, 2.0, 1.5, 1.0];
    "M25" 25.0: [2.0, 1.5, 1.0];
    "M27" 27.0: [3.0, 2.0, 1.5, 1.0];
    "M28" 28.0: [2.0, 1.5, 1.0];
    "M30" 30.0: [3.5, 3.0, 2.0, 1.5, 1.0];
    "M32" 32.0: [2.0, 1.5];
    "M33" 33.0: [3.5, 3.0, 2.0, 1.5];
    "M35" 35.0: [1.5];
    "M36" 36.0: [4.0, 3.0, 2.0, 1.5];
    "M39" 39.0: [4.0, 3.0, 2.0, 1.5];
    "M40" 40.0: [3.0, 2.0, 1.5];
    "M42" 42.0: [4.5, 4.0, 3.0, 2.0, 1.5];
    "M45" 45.0: [4.5, 4.0, 3.0, 2.0, 1.5];
    "M48" 48.0: [5.0, 4.0, 3.0, 2.0, 1.5];
    "M50" 50.0: [3.0, 2.0, 1.5];
    "M52" 52.0: [5.0, 4.0, 3.0, 2.0, 1.5];
    "M55" 55.0: [4.0, 3.0, 2.0, 1.5];
    "M56" 56.0: [5.5, 4.0, 3.0, 2.0, 1.5];
    "M58" 58.0: [4.0, 3.0, 2.0, 1.5];
    "M60" 60.0: [5.5, 4.0, 3.0, 2.0, 1.5];
    "M62" 62.0: [4.0, 3.0, 2.0, 1.5];
    "M64" 64.0: [6.0, 4.0, 3.0, 2.0, 1.5];
}

/// Toleranzen je Steigung in µm.
struct PitchRow {
    pitch: f64,
    /// Grundabmaß der Lage g (Betrag).
    es_g: u16,
    /// Haupttoleranz außen, Grad 6.
    td: u16,
    /// Kerntoleranz innen, Grad 5 und Grad 6 (0 = nicht genormt).
    td1_5: u16,
    td1_6: u16,
}

const fn row(pitch: f64, es_g: u16, td: u16, td1_5: u16, td1_6: u16) -> PitchRow {
    PitchRow {
        pitch,
        es_g,
        td,
        td1_5,
        td1_6,
    }
}

#[rustfmt::skip]
const BY_PITCH: &[PitchRow] = &[
    row(0.25, 18, 67, 56, 0),     row(0.3, 18, 75, 67, 85),     row(0.35, 19, 85, 80, 100),
    row(0.4, 19, 95, 90, 112),    row(0.45, 20, 100, 100, 125), row(0.5, 20, 106, 112, 140),
    row(0.6, 21, 125, 125, 160),  row(0.7, 22, 140, 140, 180),  row(0.75, 22, 140, 150, 190),
    row(0.8, 24, 150, 160, 200),  row(1.0, 26, 180, 190, 236),  row(1.25, 28, 212, 212, 265),
    row(1.5, 32, 236, 236, 300),  row(1.75, 34, 265, 265, 335), row(2.0, 38, 280, 300, 375),
    row(2.5, 42, 335, 355, 450),  row(3.0, 48, 375, 400, 500),  row(3.5, 53, 425, 450, 560),
    row(4.0, 60, 475, 475, 600),  row(4.5, 63, 500, 530, 670),  row(5.0, 71, 530, 560, 710),
    row(5.5, 75, 560, 600, 750),  row(6.0, 80, 600, 630, 800),
];

/// TD2 in µm je Durchmesserbereich (bis einschließlich) und Steigung: (P, Grad 5, Grad 6),
/// 0 = nicht genormt.
type Td2Range = (f64, &'static [(f64, u16, u16)]);

#[rustfmt::skip]
const TD2: &[Td2Range] = &[
    (1.4, &[(0.25, 56, 0), (0.3, 60, 75)]),
    (2.8, &[(0.25, 60, 0), (0.35, 67, 85), (0.4, 71, 90), (0.45, 75, 95)]),
    (5.6, &[(0.35, 71, 90), (0.5, 80, 100), (0.6, 90, 112), (0.7, 95, 118), (0.75, 95, 118),
            (0.8, 100, 125)]),
    (11.2, &[(0.75, 106, 132), (1.0, 118, 150), (1.25, 125, 160), (1.5, 140, 180)]),
    (22.4, &[(1.0, 125, 160), (1.25, 140, 180), (1.5, 150, 190), (1.75, 160, 200),
             (2.0, 170, 212), (2.5, 180, 224)]),
    (45.0, &[(1.0, 132, 170), (1.5, 160, 200), (2.0, 180, 224), (3.0, 212, 265),
             (3.5, 224, 280), (4.0, 236, 300), (4.5, 250, 315)]),
    (90.0, &[(1.5, 170, 212), (2.0, 190, 236), (3.0, 224, 280), (4.0, 250, 315),
             (5.0, 265, 335), (5.5, 280, 355), (6.0, 300, 375)]),
];

/// Vorzahlreihe R40 in den gerundeten µm-Werten der Norm.
#[rustfmt::skip]
const R40: &[u16] = &[
    30, 32, 34, 36, 38, 40, 42, 45, 48, 50, 53, 56, 60, 63, 67, 71, 75, 80, 85, 90, 95, 100,
    106, 112, 118, 125, 132, 140, 150, 160, 170, 180, 190, 200, 212, 224, 236, 250, 265, 280,
    300, 315, 335, 355, 375,
];

/// Wert `steps` Stufen der Reihe R40 unter `value`.
fn r40_down(value: u16, steps: usize) -> Option<u16> {
    let index = R40.iter().position(|&v| v == value)?;
    R40.get(index.checked_sub(steps)?).copied()
}

/// Td2(6) in µm, `td2_6` = TD2(6) oder 0.
fn external_pitch_tolerance(nominal: f64, pitch: f64, td2_6: u16) -> Option<u16> {
    if td2_6 != 0 {
        return r40_down(td2_6, 5);
    }
    // Nur für P = 0,25 belegt: Formel mit dem Durchmesserbereich der Größe, auf R40 gerundet.
    // Untergrenze 0,99: erster Bereich „über 0,99 bis 1,4“ in ISO 965-1 (Adresse im Kopf).
    if pitch != 0.25 {
        return None;
    }
    let (over, up_to) = if nominal <= 1.4 {
        (0.99_f64, 1.4_f64)
    } else {
        (1.4, 2.8)
    };
    let dm = (over * up_to).sqrt();
    let formula = 90.0 * pitch.powf(0.4) * dm.powf(0.1);
    R40.iter().copied().min_by(|&a, &b| {
        (f64::from(a) - formula)
            .abs()
            .total_cmp(&(f64::from(b) - formula).abs())
    })
}

fn label_of(size: &ThreadSize, pitch: f64) -> String {
    format!("{}x{pitch}", size.label)
}

/// Größen ohne Regelgewinde (3. Wahl): Man wählt sie von Hand, vorgeschlagen werden sie nicht.
const FINE_ONLY: &[&str] = &[
    "M5.5", "M15", "M25", "M28", "M32", "M35", "M40", "M50", "M55", "M58", "M62",
];

pub(super) fn has_coarse(size: &str) -> bool {
    !FINE_ONLY.contains(&size)
}

pub(super) fn designations(size: &str) -> Vec<String> {
    SIZES
        .iter()
        .zip(PITCHES)
        .find(|(s, _)| s.label == size)
        .map(|(s, pitches)| pitches.iter().map(|&p| label_of(s, p)).collect())
        .unwrap_or_default()
}

pub(super) fn classes(internal: bool) -> &'static [&'static str] {
    if internal { &["6H"] } else { &["6g", "4g6g"] }
}

pub(super) fn dims(designation: &str, class: &str, internal: bool) -> Option<ThreadDims> {
    if !classes(internal).contains(&class) {
        return None;
    }
    let (label, _) = designation.split_once('x')?;
    let (size, pitches) = SIZES.iter().zip(PITCHES).find(|(s, _)| s.label == label)?;
    let pitch = pitches
        .iter()
        .copied()
        .find(|&p| label_of(size, p) == designation)?;
    let row = BY_PITCH.iter().find(|r| r.pitch == pitch)?;
    let d = size.nominal;
    let &(_, td2_5, td2_6) = TD2
        .iter()
        .find(|(up_to, _)| d <= *up_to)?
        .1
        .iter()
        .find(|(p, _, _)| *p == pitch)?;
    // Bis 1,4 mm gelten 5H und die Lage h (ISO 965-2).
    let small = d <= 1.4;
    let mm = |um: u16| f64::from(um) / 1000.0;
    // Grundprofil (Profilmaße im Kopf), auf 0,001 mm gerundet: Flanken- und Kerndurchmesser.
    let rounded = |v: f64| (v * 1000.0).round() / 1000.0;
    let d2 = rounded(d - 0.649519 * pitch);
    let d1 = rounded(d - 1.082532 * pitch);

    if internal {
        // Ohne genormten Grad 6 (M2x0,25) gilt ebenfalls Grad 5.
        let (td1, td2) = if small || td2_6 == 0 || row.td1_6 == 0 {
            (row.td1_5, td2_5)
        } else {
            (row.td1_6, td2_6)
        };
        let major_max = d2 + mm(td2) + 0.793857 * pitch;
        Some(ThreadDims {
            major: (d + major_max) / 2.0,
            pitch_diameter: d2 + mm(td2) / 2.0,
            minor: d1 + mm(td1) / 2.0,
            pitch,
        })
    } else {
        let es = if small { 0.0 } else { mm(row.es_g) };
        let grade_6 = external_pitch_tolerance(d, pitch, td2_6)?;
        let td2 = if class == "4g6g" {
            r40_down(grade_6, 8)?
        } else {
            grade_6
        };
        let pitch_diameter = d2 - es - mm(td2) / 2.0;
        Some(ThreadDims {
            major: d - es - mm(row.td) / 2.0,
            pitch_diameter,
            minor: pitch_diameter - 0.524519 * pitch,
            pitch,
        })
    }
}
