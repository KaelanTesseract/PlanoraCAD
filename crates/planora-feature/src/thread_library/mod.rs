//! Gewindebibliothek: genormte Größen, Bezeichnungen, Klassen und mittlere Maße.
//! Reine Zahlen und Formeln; die Quellen stehen im Kopf der Datei je Gewindefamilie.

mod inch;
mod iso;
mod pipe;

/// Gewindefamilie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreadStandard {
    /// ISO metrisch (ISO 261, ISO 965).
    IsoMetric,
    /// Unified (UNC, UNF, UNEF; ASME B1.1).
    Unified,
    /// Zylindrisches Rohrgewinde G (ISO 228-1).
    PipeParallel,
    /// Kegeliges Rohrgewinde NPT (ASME B1.20.1).
    Npt,
    /// Kegeliges Rohrgewinde Rc (ISO 7-1).
    RcTaper,
}

/// Nenngröße einer Familie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadSize {
    pub label: &'static str,
    /// Nenndurchmesser in mm.
    pub nominal: f64,
}

/// Mittlere Maße des Toleranzfelds in mm. Ausnahme: `minor` eines Unified-Außengewindes ist das
/// Größtmaß des gerundeten Kerns (UNR), wie in Fusion (siehe `inch.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadDims {
    pub major: f64,
    pub pitch_diameter: f64,
    pub minor: f64,
    pub pitch: f64,
}

/// Kegeliges Innengewinde: Kernloch, nutzbare Länge, Steigung in mm; halber Kegelwinkel in Grad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaperDims {
    pub drill: f64,
    pub useful_length: f64,
    pub pitch: f64,
    pub half_angle: f64,
}

/// Familien für zylindrische (`tapered = false`) oder kegelige Gewinde.
pub fn standards(tapered: bool) -> &'static [ThreadStandard] {
    use ThreadStandard::*;
    if tapered {
        &[Npt, RcTaper]
    } else {
        &[IsoMetric, Unified, PipeParallel]
    }
}

/// Größen der Familie, aufsteigend nach Nenndurchmesser.
pub fn sizes(s: ThreadStandard) -> &'static [ThreadSize] {
    match s {
        ThreadStandard::IsoMetric => iso::SIZES,
        ThreadStandard::Unified => inch::SIZES,
        ThreadStandard::PipeParallel => pipe::G_SIZES,
        ThreadStandard::Npt => pipe::NPT_SIZES,
        ThreadStandard::RcTaper => pipe::RC_SIZES,
    }
}

/// Bezeichnungen einer Größe, Regelgewinde zuerst.
pub fn designations(s: ThreadStandard, size: &str) -> Vec<String> {
    match s {
        ThreadStandard::IsoMetric => iso::designations(size),
        ThreadStandard::Unified => inch::designations(size),
        _ => pipe::designations(s, size),
    }
}

/// Toleranzklassen für Innen- oder Außengewinde.
pub fn classes(s: ThreadStandard, internal: bool) -> &'static [&'static str] {
    match s {
        ThreadStandard::IsoMetric => iso::classes(internal),
        ThreadStandard::Unified => inch::classes(internal),
        ThreadStandard::PipeParallel => pipe::g_classes(internal),
        // Kegelige Gewinde haben keine Toleranzklasse zur Wahl.
        ThreadStandard::Npt | ThreadStandard::RcTaper => &[],
    }
}

/// Mittlere Maße; `None` bei unbekannter Bezeichnung oder Klasse.
pub fn dims(
    s: ThreadStandard,
    designation: &str,
    class: &str,
    internal: bool,
) -> Option<ThreadDims> {
    match s {
        ThreadStandard::IsoMetric => iso::dims(designation, class, internal),
        ThreadStandard::Unified => inch::dims(designation, class, internal),
        ThreadStandard::PipeParallel => pipe::g_dims(designation, class, internal),
        ThreadStandard::Npt | ThreadStandard::RcTaper => None,
    }
}

/// Maße eines kegeligen Innengewindes; `None` bei zylindrischer Familie oder unbekannter
/// Bezeichnung.
pub fn taper_dims(s: ThreadStandard, designation: &str) -> Option<TaperDims> {
    match s {
        ThreadStandard::Npt => pipe::npt_dims(designation),
        ThreadStandard::RcTaper => pipe::rc_dims(designation),
        _ => None,
    }
}

/// Regelgewinde der Größe, deren Nenndurchmesser `diameter` am nächsten liegt. Bei gleichem
/// Abstand gewinnt innen die kleinere, außen die größere Größe.
pub fn suggest(s: ThreadStandard, diameter: f64, internal: bool) -> Option<String> {
    if !(diameter.is_finite() && diameter > 0.0) {
        return None;
    }
    let mut best: Option<(&ThreadSize, f64)> = None;
    for size in sizes(s) {
        let distance = (size.nominal - diameter).abs();
        let better = match best {
            None => true,
            // Die Reihe ist aufsteigend: außen ersetzt die größere Größe bei Gleichstand.
            Some((_, d)) if internal => distance < d - 1e-9,
            Some((_, d)) => distance < d + 1e-9,
        };
        if better {
            best = Some((size, distance));
        }
    }
    designations(s, best?.0.label).into_iter().next()
}

/// Regelgewinde, dessen mittlerer Kerndurchmesser `drill` am nächsten liegt, für eine Bohrung mit
/// diesem Durchmesser; bei Gleichstand die kleinere Größe. Der Kerndurchmesser ist die Mitte des
/// Toleranzfelds wie in [`dims`]: Zu Ø 10 gehört M12, zu Ø 8,5 M10.
pub fn suggest_for_hole(s: ThreadStandard, drill: f64) -> Option<String> {
    if !(drill.is_finite() && drill > 0.0) {
        return None;
    }
    let mut best: Option<(String, f64)> = None;
    for size in sizes(s) {
        let Some(designation) = designations(s, size.label).into_iter().next() else {
            continue;
        };
        // Kegelige Gewinde haben nur das Kernloch.
        let minor = classes(s, true)
            .iter()
            .find_map(|c| dims(s, &designation, c, true))
            .map(|d| d.minor)
            .or_else(|| taper_dims(s, &designation).map(|d| d.drill));
        let Some(distance) = minor.map(|m| (m - drill).abs()) else {
            continue;
        };
        if best.as_ref().is_none_or(|(_, d)| distance < d - 1e-9) {
            best = Some((designation, distance));
        }
    }
    best.map(|(designation, _)| designation)
}
