//! Gewindebibliothek: genormte Größen, Bezeichnungen, Klassen und mittlere Maße.
//! Reine Zahlen und Formeln; die Quellen stehen im Kopf der Datei je Gewindefamilie. Die freien
//! Funktionen kennen nur die Normen, [`ThreadLibrary`] auch die eigenen Gewinde.

mod custom;
mod inch;
mod iso;
mod pipe;

use custom::CustomTable;
pub use custom::{CustomClass, CustomFault, CustomThread, MAX_CUSTOM_THREADS};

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
    /// Eigene Gewinde des Nutzers, zylindrisch ([`ThreadLibrary`]).
    Custom,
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
        ThreadStandard::Custom => &[],
    }
}

/// Bezeichnungen einer Größe, Regelgewinde zuerst.
pub fn designations(s: ThreadStandard, size: &str) -> Vec<String> {
    match s {
        ThreadStandard::IsoMetric => iso::designations(size),
        ThreadStandard::Unified => inch::designations(size),
        ThreadStandard::PipeParallel | ThreadStandard::Npt | ThreadStandard::RcTaper => {
            pipe::designations(s, size)
        }
        ThreadStandard::Custom => Vec::new(),
    }
}

/// Toleranzklassen für Innen- oder Außengewinde.
pub fn classes(s: ThreadStandard, internal: bool) -> &'static [&'static str] {
    match s {
        ThreadStandard::IsoMetric => iso::classes(internal),
        ThreadStandard::Unified => inch::classes(internal),
        ThreadStandard::PipeParallel => pipe::g_classes(internal),
        // Kegelige Gewinde haben keine Toleranzklasse zur Wahl.
        ThreadStandard::Npt | ThreadStandard::RcTaper | ThreadStandard::Custom => &[],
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
        ThreadStandard::Npt | ThreadStandard::RcTaper | ThreadStandard::Custom => None,
    }
}

/// Maße eines kegeligen Innengewindes; `None` bei zylindrischer Familie oder unbekannter
/// Bezeichnung.
pub fn taper_dims(s: ThreadStandard, designation: &str) -> Option<TaperDims> {
    match s {
        ThreadStandard::Npt => pipe::npt_dims(designation),
        ThreadStandard::RcTaper => pipe::rc_dims(designation),
        ThreadStandard::IsoMetric
        | ThreadStandard::Unified
        | ThreadStandard::PipeParallel
        | ThreadStandard::Custom => None,
    }
}

/// Regelgewinde der Größe, deren Nenndurchmesser `diameter` am nächsten liegt. Bei gleichem
/// Abstand gewinnt innen die kleinere, außen die größere Größe.
pub fn suggest(s: ThreadStandard, diameter: f64, internal: bool) -> Option<String> {
    let list = sizes(s).iter().map(|z| (z.label, z.nominal));
    let size = nearest_size(list, diameter, internal)?;
    designations(s, size).into_iter().next()
}

/// Regelgewinde, dessen mittlerer Kerndurchmesser `drill` am nächsten liegt, für eine Bohrung mit
/// diesem Durchmesser; bei Gleichstand die kleinere Größe. Der Kerndurchmesser ist die Mitte des
/// Toleranzfelds wie in [`dims`]: Zu Ø 10 gehört M12, zu Ø 8,5 M10.
pub fn suggest_for_hole(s: ThreadStandard, drill: f64) -> Option<String> {
    let firsts = sizes(s)
        .iter()
        .filter_map(|size| designations(s, size.label).into_iter().next());
    // Kegelige Gewinde haben nur das Kernloch.
    let core = |designation: &str| {
        classes(s, true)
            .iter()
            .find_map(|c| dims(s, designation, c, true))
            .map(|d| d.minor)
            .or_else(|| taper_dims(s, designation).map(|d| d.drill))
    };
    nearest_core(firsts, core, drill)
}

/// Die Größe aus der aufsteigenden Reihe `list`, die `diameter` am nächsten liegt (Regel bei
/// [`suggest`]).
fn nearest_size<'a>(
    list: impl Iterator<Item = (&'a str, f64)>,
    diameter: f64,
    internal: bool,
) -> Option<&'a str> {
    if !(diameter.is_finite() && diameter > 0.0) {
        return None;
    }
    let mut best: Option<(&str, f64)> = None;
    for (label, nominal) in list {
        let distance = (nominal - diameter).abs();
        let better = match best {
            None => true,
            // Die Reihe ist aufsteigend: außen ersetzt die größere Größe bei Gleichstand.
            Some((_, d)) if internal => distance < d - 1e-9,
            Some((_, d)) => distance < d + 1e-9,
        };
        if better {
            best = Some((label, distance));
        }
    }
    best.map(|(label, _)| label)
}

/// Die Bezeichnung, deren Kernmaß `core` am nächsten an `drill` liegt; bei Gleichstand die erste.
fn nearest_core(
    list: impl Iterator<Item = String>,
    core: impl Fn(&str) -> Option<f64>,
    drill: f64,
) -> Option<String> {
    if !(drill.is_finite() && drill > 0.0) {
        return None;
    }
    let mut best: Option<(String, f64)> = None;
    for designation in list {
        let Some(distance) = core(&designation).map(|m| (m - drill).abs()) else {
            continue;
        };
        if best.as_ref().is_none_or(|(_, d)| distance < d - 1e-9) {
            best = Some((designation, distance));
        }
    }
    best.map(|(designation, _)| designation)
}

/// Normgewinde und eigene zusammen. Die Funktionen entsprechen den freien dieses Moduls.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThreadLibrary {
    custom: CustomTable,
}

impl ThreadLibrary {
    /// Übernimmt gültige Einträge; je abgelehntem Eintrag Platz und Grund.
    pub fn new(custom: Vec<CustomThread>) -> (ThreadLibrary, Vec<(usize, CustomFault)>) {
        let (custom, faults) = CustomTable::new(custom);
        (ThreadLibrary { custom }, faults)
    }

    /// Wie [`standards`]; [`ThreadStandard::Custom`] steht am Ende, wenn es eigene Einträge gibt.
    pub fn standards(&self, tapered: bool) -> Vec<ThreadStandard> {
        let mut list = standards(tapered).to_vec();
        if !tapered && !self.custom.is_empty() {
            list.push(ThreadStandard::Custom);
        }
        list
    }

    /// Größen mit Nenndurchmesser in mm, aufsteigend.
    pub fn sizes(&self, s: ThreadStandard) -> Vec<(String, f64)> {
        match s {
            ThreadStandard::Custom => self.custom.sizes().to_vec(),
            _ => sizes(s)
                .iter()
                .map(|z| (z.label.to_string(), z.nominal))
                .collect(),
        }
    }

    /// Bezeichnungen einer Größe: Regelgewinde zuerst, eigene in ihrer Reihenfolge.
    pub fn designations(&self, s: ThreadStandard, size: &str) -> Vec<String> {
        match s {
            ThreadStandard::Custom => self.custom.designations(size),
            _ => designations(s, size),
        }
    }

    /// Klassen der Familie, bei eigenen die aller Einträge zusammen: Ob es eine zu einer
    /// Bezeichnung gibt, sagt [`ThreadLibrary::dims`].
    pub fn classes(&self, s: ThreadStandard, internal: bool) -> Vec<String> {
        match s {
            ThreadStandard::Custom => self.custom.classes(internal).to_vec(),
            _ => classes(s, internal).iter().map(|c| c.to_string()).collect(),
        }
    }

    pub fn dims(
        &self,
        s: ThreadStandard,
        designation: &str,
        class: &str,
        internal: bool,
    ) -> Option<ThreadDims> {
        match s {
            ThreadStandard::Custom => self.custom.dims(designation, class, internal),
            _ => dims(s, designation, class, internal),
        }
    }

    /// Wie [`suggest`]; bei eigenen gilt die erste Bezeichnung der Größe als Regelgewinde.
    pub fn suggest(&self, s: ThreadStandard, diameter: f64, internal: bool) -> Option<String> {
        if s != ThreadStandard::Custom {
            return suggest(s, diameter, internal);
        }
        let list = self.custom.sizes().iter().map(|(z, n)| (z.as_str(), *n));
        let size = nearest_size(list, diameter, internal)?;
        self.custom.designations(size).into_iter().next()
    }

    /// Wie [`suggest_for_hole`].
    pub fn suggest_for_hole(&self, s: ThreadStandard, drill: f64) -> Option<String> {
        if s != ThreadStandard::Custom {
            return suggest_for_hole(s, drill);
        }
        let sizes = self.custom.sizes().iter();
        let firsts = sizes.filter_map(|(z, _)| self.custom.designations(z).into_iter().next());
        let core = |designation: &str| {
            let mut classes = self.custom.classes(true).iter();
            let dims = classes.find_map(|c| self.custom.dims(designation, c, true));
            dims.map(|d| d.minor)
        };
        nearest_core(firsts, core, drill)
    }
}
