//! Rohrgewinde: G zylindrisch, Rc und NPT kegelig (nur Zahlen, Zugriff 2026-12-23).
//!
//! G (ISO 228-1:2000, Tabelle 1, Größen 1/16 bis 6):
//! - Norm, öffentliche Vorschau mit Tabelle 1 (französische Fassung):
//!   https://cdn.standards.iteh.ai/samples/33777/0dad6b625c3c4d0297606c6bae9ead4f/ISO-228-1-2000.pdf
//! - Gleiche Norm als IS 2643:2005 (identisch mit ISO 228-1:2000), Tabelle 1:
//!   https://law.resource.org/pub/in/bis/S01/is.2643.2005.pdf
//! - Grundmaße d und d1 und Gangzahl zur Gegenprobe: https://en.wikipedia.org/wiki/British_Standard_Pipe
//!
//! ISO 228-1 kennt innen eine Toleranz ohne Klassennamen (Bezeichnung „G 1/2“), außen die
//! Klassen A und B („G 1/2 A“). Die Innenklasse heißt hier deshalb leer (""). Toleranzen: innen
//! Flanke +TD2 und Kern +TD1, außen Flanke -Td2 (A = TD2, B = 2 TD2) und Außendurchmesser -Td.
//! Für den Außendurchmesser innen und den Kern außen nennt die Norm keine Grenze: Innen gilt das
//! Nennmaß, außen der Grundkern, um die halbe Flankentoleranz verschoben (gleiche Gewindehöhe).
//!
//! Rc (ISO 7-1:1994, Tabelle 1, Größen 1/16 bis 6):
//! - Norm, öffentliche Vorschau mit Tabelle 1:
//!   https://cdn.standards.iteh.ai/samples/20819/7860e4c71b9647f68baf76cd62d6e320/ISO-7-1-1994.pdf
//! - Gleiche Norm als IS 554:1999 (identisch mit ISO 7-1:1994), Tabelle 1:
//!   https://law.resource.org/pub/in/bis/S01/is.554.1999.pdf
//! - d, d1, Gangzahl und Prüflänge zur Gegenprobe: Wikipedia wie oben.
//! - Nutzbare Länge innen: Spalte 16 (Länge des nutzbaren Außengewindes bei größter Prüflänge);
//!   ISO 7-1, Abschnitt 7.2.2, verlangt innen Platz für diese Länge. Kegel 1:16 auf den
//!   Durchmesser, halber Winkel atan(1/32). Lehrebene an der Stirnfläche, dort hat der Kern d1;
//!   Kernloch = Kern am Ende der nutzbaren Länge = d1 - Länge/16.
//! - Gewindehöhe h = 0,6403 P: Wikipedia wie oben, Abschnitt „Thread form“.
//!
//! NPT (ASME B1.20.1-2013, Tabelle 2, Größen 1/16 bis 10; Zoll):
//! - E1 (Flankendurchmesser in der Ebene der Handfestverschraubung, innen an der Stirnfläche) und
//!   L1: https://en.wikipedia.org/wiki/National_pipe_thread und
//!   https://turn2engineering.com/charts-and-tables/npt-thread-chart
//! - L3 (Einschraubzugabe mit Schlüssel) und h = 0,8 P:
//!   https://ultimatewasher.com/dimensionschart.htm und
//!   https://www.cnccookbook.com/npt-thread-calculator-pipe-thread-calculator-free/ (h)
//! - Kegel 1:16, halber Winkel atan(1/32) = 1,7899°: Wikipedia wie oben.
//! - Nutzbare Länge innen: L1 + L3 (Mindestlänge des Innengewindes). Kernloch = Kern am Ende
//!   dieser Länge: E1 - (L1 + L3)/16 - h (= E3 - h, E3 aus der Tabelle).
//!
//! Nicht enthalten: NPT 4 1/2 und 12 bis 24 (L3 nur in einer Quelle), die BSP-Größen ohne
//! ISO-Eintrag (1 3/8, 1 5/8, 1 7/8, 3 1/4, 3 3/4) sowie Rp (zylindrisch innen nach ISO 7-1).

use super::{TaperDims, ThreadDims, ThreadSize, ThreadStandard};

/// Zoll in mm.
const INCH: f64 = 25.4;

/// Gewindehöhe h / P bei NPT und beim Whitworth-Profil (G, Rc).
const NPT_HEIGHT: f64 = 0.8;
const WHITWORTH_HEIGHT: f64 = 0.6403;

/// Halber Kegelwinkel in Grad (Kegel 1:16 auf den Durchmesser).
fn half_angle() -> f64 {
    (1.0_f64 / 32.0).atan().to_degrees()
}

/// G: Gänge auf 25,4 mm; d, d2, d1 in 0,001 mm; TD2 (= Td2 Klasse A), TD1, Td in 0,001 mm.
macro_rules! g_series {
    ($($label:literal $n:literal: $d:literal $d2:literal $d1:literal $td2:literal $td1:literal $td:literal;)+) => {
        pub(super) const G_SIZES: &[ThreadSize] = &[
            $(ThreadSize { label: $label, nominal: $d as f64 / 1000.0 }),+
        ];
        const G_ROWS: &[(f64, [u32; 6])] = &[$(($n, [$d, $d2, $d1, $td2, $td1, $td])),+];
    };
}

g_series! {
    "1/16" 28.0: 7723 7142 6561 107 282 214;
    "1/8" 28.0: 9728 9147 8566 107 282 214;
    "1/4" 19.0: 13157 12301 11445 125 445 250;
    "3/8" 19.0: 16662 15806 14950 125 445 250;
    "1/2" 14.0: 20955 19793 18631 142 541 284;
    "5/8" 14.0: 22911 21749 20587 142 541 284;
    "3/4" 14.0: 26441 25279 24117 142 541 284;
    "7/8" 14.0: 30201 29039 27877 142 541 284;
    "1" 11.0: 33249 31770 30291 180 640 360;
    "1 1/8" 11.0: 37897 36418 34939 180 640 360;
    "1 1/4" 11.0: 41910 40431 38952 180 640 360;
    "1 1/2" 11.0: 47803 46324 44845 180 640 360;
    "1 3/4" 11.0: 53746 52267 50788 180 640 360;
    "2" 11.0: 59614 58135 56656 180 640 360;
    "2 1/4" 11.0: 65710 64231 62752 217 640 434;
    "2 1/2" 11.0: 75184 73705 72226 217 640 434;
    "2 3/4" 11.0: 81534 80055 78576 217 640 434;
    "3" 11.0: 87884 86405 84926 217 640 434;
    "3 1/2" 11.0: 100330 98851 97372 217 640 434;
    "4" 11.0: 113030 111551 110072 217 640 434;
    "4 1/2" 11.0: 125730 124251 122772 217 640 434;
    "5" 11.0: 138430 136951 135472 217 640 434;
    "5 1/2" 11.0: 151130 149651 148172 217 640 434;
    "6" 11.0: 163830 162351 160872 217 640 434;
}

/// Rc: Gänge auf 25,4 mm; d und d1 an der Lehrebene in 0,001 mm; nutzbare Länge in 0,1 mm.
macro_rules! rc_series {
    ($($label:literal $n:literal: $d:literal $d1:literal $useful:literal;)+) => {
        pub(super) const RC_SIZES: &[ThreadSize] = &[
            $(ThreadSize { label: $label, nominal: $d as f64 / 1000.0 }),+
        ];
        const RC_ROWS: &[(f64, u32, u32)] = &[$(($n, $d1, $useful)),+];
    };
}

rc_series! {
    "1/16" 28.0: 7723 6561 74;
    "1/8" 28.0: 9728 8566 74;
    "1/4" 19.0: 13157 11445 110;
    "3/8" 19.0: 16662 14950 114;
    "1/2" 14.0: 20955 18631 150;
    "3/4" 14.0: 26441 24117 163;
    "1" 11.0: 33249 30291 191;
    "1 1/4" 11.0: 41910 38952 214;
    "1 1/2" 11.0: 47803 44845 214;
    "2" 11.0: 59614 56656 257;
    "2 1/2" 11.0: 75184 72226 302;
    "3" 11.0: 87884 84926 333;
    "4" 11.0: 113030 110072 393;
    "5" 11.0: 138430 135472 436;
    "6" 11.0: 163830 160872 436;
}

/// NPT: Gänge je Zoll; Rohraußendurchmesser in 0,0001 Zoll; E1 in 0,00001 Zoll; L1 und L3 in
/// 0,0001 Zoll.
macro_rules! npt_series {
    ($($label:literal $n:literal: $od:literal $e1:literal $l1:literal $l3:literal;)+) => {
        pub(super) const NPT_SIZES: &[ThreadSize] = &[
            $(ThreadSize { label: $label, nominal: $od as f64 * INCH / 1e4 }),+
        ];
        const NPT_ROWS: &[(f64, u32, u32, u32)] = &[$(($n, $e1, $l1, $l3)),+];
    };
}

npt_series! {
    "1/16" 27.0: 3125 28118 1600 1111;
    "1/8" 27.0: 4050 37360 1615 1111;
    "1/4" 18.0: 5400 49163 2278 1667;
    "3/8" 18.0: 6750 62701 2400 1667;
    "1/2" 14.0: 8400 77843 3200 2143;
    "3/4" 14.0: 10500 98887 3390 2143;
    "1" 11.5: 13150 123863 4000 2609;
    "1 1/4" 11.5: 16600 158338 4200 2609;
    "1 1/2" 11.5: 19000 182234 4200 2609;
    "2" 11.5: 23750 229627 4360 2609;
    "2 1/2" 8.0: 28750 276216 6820 2500;
    "3" 8.0: 35000 338850 7660 2500;
    "3 1/2" 8.0: 40000 388881 8210 2500;
    "4" 8.0: 45000 438712 8440 2500;
    "5" 8.0: 55630 544929 9370 2500;
    "6" 8.0: 66250 650597 9580 2500;
    "8" 8.0: 86250 850003 10630 2500;
    "10" 8.0: 107500 1062094 12100 2500;
}

fn g_name(size: &str) -> String {
    format!("G {size}")
}

fn rc_name(size: &str) -> String {
    format!("Rc {size}")
}

fn npt_name(size: &str, n: f64) -> String {
    format!("{size} - {n} NPT")
}

pub(super) fn designations(s: ThreadStandard, size: &str) -> Vec<String> {
    let name = match s {
        ThreadStandard::PipeParallel => G_SIZES
            .iter()
            .find(|z| z.label == size)
            .map(|z| g_name(z.label)),
        ThreadStandard::RcTaper => RC_SIZES
            .iter()
            .find(|z| z.label == size)
            .map(|z| rc_name(z.label)),
        ThreadStandard::Npt => NPT_SIZES
            .iter()
            .zip(NPT_ROWS)
            .find(|(z, _)| z.label == size)
            .map(|(z, row)| npt_name(z.label, row.0)),
        _ => None,
    };
    name.into_iter().collect()
}

pub(super) fn g_classes(internal: bool) -> &'static [&'static str] {
    if internal { &[""] } else { &["A", "B"] }
}

pub(super) fn g_dims(designation: &str, class: &str, internal: bool) -> Option<ThreadDims> {
    if !g_classes(internal).contains(&class) {
        return None;
    }
    let (_, &(n, [d, d2, d1, td2, td1, td])) = G_SIZES
        .iter()
        .zip(G_ROWS)
        .find(|(z, _)| g_name(z.label) == designation)?;
    let mm = |um: u32| f64::from(um) / 1000.0;
    let pitch = INCH / n;
    if internal {
        return Some(ThreadDims {
            major: mm(d),
            pitch_diameter: mm(d2) + mm(td2) / 2.0,
            minor: mm(d1) + mm(td1) / 2.0,
            pitch,
        });
    }
    // Klasse B hat die doppelte Flankentoleranz von A.
    let shift = if class == "B" { mm(td2) } else { mm(td2) / 2.0 };
    Some(ThreadDims {
        major: mm(d) - mm(td) / 2.0,
        pitch_diameter: mm(d2) - shift,
        minor: mm(d1) - shift,
        pitch,
    })
}

/// Gewindehöhe je Seite.
pub(super) fn taper_height(s: ThreadStandard, pitch: f64) -> f64 {
    match s {
        ThreadStandard::Npt => NPT_HEIGHT * pitch,
        _ => WHITWORTH_HEIGHT * pitch,
    }
}

pub(super) fn rc_dims(designation: &str) -> Option<TaperDims> {
    let (_, &(n, d1, useful)) = RC_SIZES
        .iter()
        .zip(RC_ROWS)
        .find(|(z, _)| rc_name(z.label) == designation)?;
    let useful_length = f64::from(useful) / 10.0;
    Some(TaperDims {
        drill: f64::from(d1) / 1000.0 - useful_length / 16.0,
        useful_length,
        pitch: INCH / n,
        half_angle: half_angle(),
    })
}

pub(super) fn npt_dims(designation: &str) -> Option<TaperDims> {
    let (_, &(n, e1, l1, l3)) = NPT_SIZES
        .iter()
        .zip(NPT_ROWS)
        .find(|(z, row)| npt_name(z.label, row.0) == designation)?;
    let p = 1.0 / n;
    // Mindestlänge des Innengewindes in Zoll.
    let length = f64::from(l1 + l3) / 1e4;
    let e3 = f64::from(e1) / 1e5 - length / 16.0;
    Some(TaperDims {
        drill: (e3 - NPT_HEIGHT * p) * INCH,
        useful_length: length * INCH,
        pitch: INCH * p,
        half_angle: half_angle(),
    })
}
