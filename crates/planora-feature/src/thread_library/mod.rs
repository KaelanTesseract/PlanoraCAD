//! Gewindebibliothek: genormte Größen, Bezeichnungen, Klassen und mittlere Maße.
//! Reine Zahlen und Formeln; die Quellen stehen im Kopf der Datei je Gewindefamilie.

mod iso;

/// Gewindefamilie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreadStandard {
    /// ISO metrisch (ISO 261, ISO 965).
    IsoMetric,
    /// Unified (UNC/UNF).
    Unified,
    /// Zylindrisches Rohrgewinde.
    PipeParallel,
    /// Kegeliges Rohrgewinde NPT.
    Npt,
    /// Kegeliges Rohrgewinde Rc.
    RcTaper,
}

/// Nenngröße einer Familie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadSize {
    pub label: &'static str,
    /// Nenndurchmesser in mm.
    pub nominal: f64,
}

/// Mittlere Maße des Toleranzfelds in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadDims {
    pub major: f64,
    pub pitch_diameter: f64,
    pub minor: f64,
    pub pitch: f64,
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
        _ => &[],
    }
}

/// Bezeichnungen einer Größe, Regelgewinde zuerst.
pub fn designations(s: ThreadStandard, size: &str) -> Vec<String> {
    match s {
        ThreadStandard::IsoMetric => iso::designations(size),
        _ => Vec::new(),
    }
}

/// Toleranzklassen für Innen- oder Außengewinde.
pub fn classes(s: ThreadStandard, internal: bool) -> &'static [&'static str] {
    match s {
        ThreadStandard::IsoMetric => iso::classes(internal),
        _ => &[],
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
