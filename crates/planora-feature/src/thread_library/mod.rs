//! Gewindebibliothek: genormte Größen, Bezeichnungen, Klassen und mittlere Maße.
//! Reine Zahlen und Formeln; die Quellen stehen im Kopf der Datei je Gewindefamilie. Die freien
//! Funktionen kennen nur die Normen, [`ThreadLibrary`] auch die eigenen Gewinde.

mod custom;
mod inch;
mod iso;
mod pipe;

use custom::CustomTable;
pub use custom::{
    CustomClass, CustomFault, CustomThread, MAX_CUSTOM_THREADS, MAX_THREAD_NAME_CHARS,
};

/// Maße, die sich um weniger unterscheiden, gelten als gleich (mm).
const EPS: f64 = 1e-9;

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

/// Größen, die als Vorschlag taugen: metrisch nur die mit Regelgewinde.
fn suggested(s: ThreadStandard) -> impl Iterator<Item = &'static ThreadSize> {
    let fits = move |z: &&ThreadSize| s != ThreadStandard::IsoMetric || iso::has_coarse(z.label);
    sizes(s).iter().filter(fits)
}

/// Regelgewinde der Größe, deren Nenndurchmesser `diameter` am nächsten liegt. Bei gleichem
/// Abstand gewinnt innen die kleinere, außen die größere Größe.
pub fn suggest(s: ThreadStandard, diameter: f64, internal: bool) -> Option<String> {
    let list = suggested(s).map(|z| (z.label, z.nominal));
    let size = nearest(list, diameter, !internal)?;
    designations(s, size).into_iter().next()
}

/// Regelgewinde, dessen mittlerer Kerndurchmesser `drill` am nächsten liegt, für eine Bohrung mit
/// diesem Durchmesser; bei Gleichstand die kleinere Größe. Der Kerndurchmesser ist die Mitte des
/// Toleranzfelds wie in [`dims`]: Zu Ø 10 gehört M12, zu Ø 8,5 M10.
pub fn suggest_for_hole(s: ThreadStandard, drill: f64) -> Option<String> {
    let list = suggested(s).filter_map(|size| {
        let designation = designations(s, size.label).into_iter().next()?;
        // Kegelige Gewinde haben nur das Kernloch.
        let core = classes(s, true)
            .iter()
            .find_map(|c| dims(s, &designation, c, true))
            .map(|d| d.minor)
            .or_else(|| taper_dims(s, &designation).map(|d| d.drill))?;
        Some((designation, core))
    });
    nearest(list, drill, false)
}

/// Der Eintrag, dessen Maß `wanted` am nächsten liegt; bei gleichem Abstand der erste. Mit
/// `larger` ersetzt ihn dann ein späterer mit größerem Maß.
fn nearest<T>(list: impl Iterator<Item = (T, f64)>, wanted: f64, larger: bool) -> Option<T> {
    if !(wanted.is_finite() && wanted > 0.0) {
        return None;
    }
    let mut best: Option<(T, f64)> = None;
    for (entry, size) in list {
        let better = best.as_ref().is_none_or(|(_, b)| {
            let (new, old) = ((size - wanted).abs(), (b - wanted).abs());
            new < old - EPS || (larger && new < old + EPS && size > b + EPS)
        });
        if better {
            best = Some((entry, size));
        }
    }
    best.map(|(entry, _)| entry)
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

    /// Klassen der Familie, bei eigenen die aller Einträge zusammen; die einer Bezeichnung
    /// nennt [`ThreadLibrary::classes_of`].
    pub fn classes(&self, s: ThreadStandard, internal: bool) -> Vec<String> {
        match s {
            ThreadStandard::Custom => self.custom.classes(internal).to_vec(),
            _ => classes(s, internal).iter().map(|c| c.to_string()).collect(),
        }
    }

    /// Klassen, die es zu dieser Bezeichnung auf der Innen- oder Außenseite gibt; bei eigenen in
    /// der Reihenfolge des Eintrags.
    pub fn classes_of(&self, s: ThreadStandard, designation: &str, internal: bool) -> Vec<String> {
        if s == ThreadStandard::Custom {
            return self.custom.classes_of(designation, internal);
        }
        let mut list = self.classes(s, internal);
        list.retain(|c| dims(s, designation, c, internal).is_some());
        list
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

    /// Wie [`suggest`]; bei eigenen zählen nur Bezeichnungen mit einer Klasse auf der Seite
    /// `internal`, die erste davon gilt als Regelgewinde der Größe.
    pub fn suggest(&self, s: ThreadStandard, diameter: f64, internal: bool) -> Option<String> {
        if s != ThreadStandard::Custom {
            return suggest(s, diameter, internal);
        }
        let list = self.custom.regular(internal);
        let list = list.map(|(nominal, t, _)| (&t.designation, nominal));
        nearest(list, diameter, !internal).cloned()
    }

    /// Wie [`suggest_for_hole`]; bei eigenen zählt je Größe die erste Bezeichnung mit
    /// Innengewinde und deren erste Klasse.
    pub fn suggest_for_hole(&self, s: ThreadStandard, drill: f64) -> Option<String> {
        if s != ThreadStandard::Custom {
            return suggest_for_hole(s, drill);
        }
        let list = self.custom.regular(true);
        let list = list.map(|(_, t, class)| (&t.designation, class.minor));
        nearest(list, drill, false).cloned()
    }
}
