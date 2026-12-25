//! Was das Fenster „Bohrung“ zu Bohrungstyp, Grenzen, Gewinde und Schraube eingestellt hat
//! ([`HoleValues`]), und wie sich die Wahl beim Wechsel von Gewindetyp und Norm verhält (TP 11):
//!
//! - Von „Einfach“ aus schlägt ein Gewinde immer die Größe vor, deren Kernmaß dem Durchmesser am
//!   nächsten liegt; zurück wird das Kernmaß der Durchmesser.
//! - Von den übrigen Gewindetypen aus zählt das Nennmaß, solange das Gewinde im Fenster noch keine
//!   eigene Wahl hat. Danach behält es sie, bis sich das Nennmaß ändert, von dem der Wechsel ausgeht.
//! - Der Durchgang beginnt mit der kleinsten Größe der Norm und behält danach seine Wahl. Seine Maße
//!   kommen aus der Norm, die Felder sind grau. Hat die Norm kein Senkmaß, ist die Senkung frei.
//! - Der Senkdurchmesser folgt der Bohrung, solange ihn niemand anfasst. Ebenso folgen Senktiefe
//!   und Gewindelänge der Bohrungstiefe, und die Tiefe macht Platz für eine Senkung aus der Norm:
//!   Unberührte Maße ergeben immer eine gültige Bohrung.
//! - Jede Norm behält ihre letzte Wahl.
//! - Was aus einer Datei stammt, bleibt mit seinen Maßen in den Listen, auch wenn es die Bibliothek
//!   nicht kennt.

use crate::extrude_dialog::Num;
use crate::formula_field::value_field_text;
use crate::hole_state::{
    clearance_nominal, default_class, propose, propose_for_hole, size_of, thread_classes,
    thread_designations, thread_sizes, thread_standards,
};
use crate::msg::Msg;
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit, clearance, clearance_sizes};
use planora_feature::thread_library::{TaperDims, ThreadLibrary, ThreadStandard};
use planora_feature::{FieldKey, HoleTap, MAX_COORD_MM, ParamScope, ParamUnit, ThreadSpec};
use planora_i18n::{DisplayUnit, current_unit};
use std::sync::{Arc, Mutex};

/// Vorgaben beim ersten Öffnen der Sitzung (Spec §6): Maße in mm, Winkel in Grad. Tiefe und
/// Durchmesser kommen aus dem Ausschnitt ([`start_size`]).
pub const DEFAULT_DIAMETER: f64 = 10.0;
pub const DEFAULT_TIP_ANGLE: f64 = 118.0;
pub const DEFAULT_THREAD_LENGTH: f64 = 10.0;
/// Startmaße der Senkung (gemessen in Fusion): Durchmesser als Vielfaches der Bohrung, Tiefe der
/// zylindrischen und Winkel der konischen Senkung.
const SINK_FACTOR: f64 = 1.1;
const SINK_DEPTH: f64 = 1.0;
const SINK_ANGLE: f64 = 90.0;
/// Anteil der sichtbaren Kante für Tiefe und Durchmesser und der kleinste sinnvolle Wert.
const START_FRACTION: f64 = 0.15;
const START_MIN: f64 = 1e-3;

/// Startwert für Tiefe und Durchmesser bei der kleineren sichtbaren Kantenlänge `visible` (mm).
/// Genähert aus zwei Messungen in Fusion (121,7 → 18 und 243,4 → 40): 0,15 der Kante, gerundet
/// auf die Zehnerstelle ihrer Hälfte. Ohne brauchbare Ansicht gilt [`DEFAULT_DIAMETER`].
pub fn start_size(visible: f64) -> f64 {
    let w = START_FRACTION * visible;
    if !w.is_finite() || w < START_MIN {
        return DEFAULT_DIAMETER;
    }
    let w = w.min(MAX_COORD_MM);
    let k = (w * 0.5).log10().floor() as i32;
    let size = if k >= 0 {
        let step = 10f64.powi(k);
        (w / step).round() * step
    } else {
        // Durch eine ganze Zahl geteilt, damit 1,8 genau 1,8 ist.
        let scale = 10f64.powi(-k);
        (w * scale).round() / scale
    };
    size.min(MAX_COORD_MM)
}

/// Startwert der Senktiefe: [`SINK_DEPTH`], in einer flacheren Bohrung ihre halbe Tiefe.
fn sink_depth_start(depth: f64) -> f64 {
    if depth > SINK_DEPTH {
        SINK_DEPTH
    } else {
        as_shown(depth / 2.0)
    }
}

/// Steht im Feld `n` noch der selbst eingetragene Wert `start`? Der Text zählt mit: Ein halb
/// getippter gehört schon dem Nutzer.
fn untouched(n: &Num, start: f64) -> bool {
    let text = value_field_text(start, ParamUnit::Length);
    n.formula.is_none() && n.value == start && n.text.trim() == text
}

/// Tiefe eines Senkkegels vom Durchmesser `d` bis zur Bohrung `bore`.
fn cone_depth(d: f64, bore: f64, angle: f64) -> f64 {
    (d - bore) / 2.0 / (angle / 2.0).to_radians().tan()
}

/// Startdurchmesser der Senkung zur Bohrung `bore`.
fn sink_start(bore: f64) -> f64 {
    as_shown(bore * SINK_FACTOR)
}

/// Ist `v` der Startdurchmesser zur Bohrung `bore`? In welcher Einheit er gerundet wurde, sieht man
/// ihm nicht an: Er kann vor einem Einheitenwechsel oder in einer Datei entstanden sein.
fn is_sink_start(v: f64, bore: f64) -> bool {
    let start = bore * SINK_FACTOR;
    DisplayUnit::ALL.iter().any(|u| v == shown_in(start, *u))
}

/// Ein gemessenes, gezogenes oder abgeleitetes Maß, wie es das Feld zeigt: in der Anzeigeeinheit
/// gerundet, mit so vielen Stellen, dass es auf 0,001 mm stimmt. Gespeichert wird dieser Wert.
pub(crate) fn as_shown(mm: f64) -> f64 {
    shown_in(mm, current_unit())
}

fn shown_in(mm: f64, unit: DisplayUnit) -> f64 {
    let step = match unit {
        DisplayUnit::Millimeter => 1e3,
        DisplayUnit::Zentimeter => 1e4,
        DisplayUnit::Zoll => 1e5,
        DisplayUnit::Meter => 1e6,
    };
    unit.from_display((unit.to_display(mm) * step).round() / step)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleExtentKind {
    Distance,
    To,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleShapeKind {
    Simple,
    Counterbore,
    Countersink,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleTapKind {
    Simple,
    Clearance,
    Tapped,
    Tapered,
}

/// Schraube eines Durchgangslochs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClearanceChoice {
    pub(crate) standard: ClearanceStandard,
    pub(crate) fastener: Fastener,
    pub(crate) size: String,
    pub(crate) fit: Fit,
}

/// Die Schrauben, die zum Bohrungstyp passen; die erste ist die Vorgabe.
pub(crate) fn fasteners(shape: HoleShapeKind) -> &'static [Fastener] {
    match shape {
        HoleShapeKind::Simple => &[
            Fastener::SocketHead,
            Fastener::Countersunk,
            Fastener::HexHead,
        ],
        HoleShapeKind::Counterbore => &[Fastener::SocketHead, Fastener::HexHead],
        HoleShapeKind::Countersink => &[Fastener::Countersunk],
    }
}

/// Normmaß der Senkung `i` (0 zylindrisch: Durchmesser und Tiefe, 1 konisch: Durchmesser und
/// Winkel) zur Schraube; `None`, wenn es keines gibt oder es für das Loch `bore` zu klein ist.
fn norm_sink(c: &ClearanceChoice, i: usize, bore: f64) -> Option<(f64, f64)> {
    let dims = clearance(c.standard, c.fastener, &c.size, c.fit)?;
    let sink = [dims.counterbore, dims.countersink][i];
    sink.filter(|s| s.0 > bore)
}

/// Die kleinste Größe der Norm.
fn smallest(s: ClearanceStandard, f: Fastener) -> String {
    let first = clearance_sizes(s, f).into_iter().next();
    first.unwrap_or_default().to_string()
}

/// Wert und Formel eines Felds, gemerkt ohne seinen Text (der hängt an der Anzeigeeinheit).
type Kept = (f64, Option<String>);

/// Eine gemerkte Schraube mit den Maßen, die dazu im Fenster standen.
#[derive(Clone, Debug, PartialEq)]
struct ClearanceKept {
    choice: ClearanceChoice,
    /// Durchmesser, dann die Maße der zylindrischen und der konischen Senkung.
    sizes: [Kept; 5],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ThreadChoice {
    /// Die Bibliothek beim Öffnen des Fensters ([`crate::state::AppState::thread_library`]).
    library: Arc<ThreadLibrary>,
    pub(crate) standard: ThreadStandard,
    pub(crate) designation: String,
    pub(crate) class: String,
    pub(crate) right_handed: bool,
    /// Volle Länge statt Länge und Versatz.
    pub(crate) full: bool,
    /// Das gespeicherte Gewinde: Seine Maße gelten, solange die Wahl dieselbe ist.
    pub(crate) stored: Option<ThreadSpec>,
    /// Letzte Bezeichnung und Klasse der anderen Normen.
    kept: Vec<(ThreadStandard, String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TaperChoice {
    /// Wie [`ThreadChoice::library`].
    library: Arc<ThreadLibrary>,
    pub(crate) standard: ThreadStandard,
    pub(crate) designation: String,
    /// Wie [`ThreadChoice::stored`].
    pub(crate) stored: Option<(ThreadStandard, String, TaperDims)>,
    /// Letzte Bezeichnung der anderen Normen.
    kept: Vec<(ThreadStandard, String)>,
}

/// Größe zur Bezeichnung; eine unbekannte Bezeichnung steht selbst da.
fn size_text(lib: &ThreadLibrary, s: ThreadStandard, designation: &str) -> String {
    size_of(lib, s, designation).map_or_else(|| designation.to_string(), |(label, _)| label)
}

/// Die Einträge der Bibliothek; ein gespeicherter, den sie nicht hat, steht davor.
fn with_stored(stored: Option<String>, known: Vec<String>) -> Vec<String> {
    let stored = stored.filter(|s| !known.contains(s));
    stored.into_iter().chain(known).collect()
}

fn strings(list: Vec<&'static str>) -> Vec<String> {
    list.into_iter().map(str::to_string).collect()
}

/// Normen des Gewindetyps, dazu eine gespeicherte, die er sonst nicht hat.
fn standard_list(
    lib: &ThreadLibrary,
    tapered: bool,
    stored: Option<ThreadStandard>,
) -> Vec<ThreadStandard> {
    let mut list = thread_standards(lib, tapered);
    if let Some(s) = stored.filter(|s| !list.contains(s)) {
        list.push(s);
    }
    list
}

/// Größen einer Norm, dazu die der gespeicherten Bezeichnung `stored`.
fn size_list(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    tapered: bool,
    stored: Option<&str>,
) -> Vec<String> {
    let known = if thread_standards(lib, tapered).contains(&s) {
        thread_sizes(lib, s)
    } else {
        Vec::new()
    };
    with_stored(stored.map(|d| size_text(lib, s, d)), known)
}

/// Bezeichnungen der Größe `size`, dazu die gespeicherte, wenn sie zu ihr gehört.
fn designation_list(
    lib: &ThreadLibrary,
    s: ThreadStandard,
    tapered: bool,
    size: &str,
    stored: Option<&str>,
) -> Vec<String> {
    let known = if thread_standards(lib, tapered).contains(&s) {
        thread_designations(lib, s, size)
    } else {
        Vec::new()
    };
    let stored = stored.filter(|d| size_text(lib, s, d) == size);
    with_stored(stored.map(str::to_string), known)
}

impl ThreadChoice {
    /// Neue Wahl: die Größe, deren Nennmaß `diameter` am nächsten liegt. Eine Norm, die es zum
    /// Gewindetyp nicht gibt, weicht der ersten. Ohne Vorschlag bleibt die Wahl.
    fn propose(&mut self, diameter: f64) {
        self.kept.clear();
        if !thread_standards(&self.library, false).contains(&self.standard) {
            self.standard = ThreadStandard::IsoMetric;
        }
        self.propose_here(diameter);
    }

    /// Wie [`ThreadChoice::propose`], aber nach dem Kerndurchmesser.
    fn propose_core(&mut self, diameter: f64) {
        self.kept.clear();
        if !thread_standards(&self.library, false).contains(&self.standard) {
            self.standard = ThreadStandard::IsoMetric;
        }
        // Nur ein Schritt: Eine Größe dazwischen könnte die gewählte Klasse nicht kennen.
        match propose_for_hole(&self.library, self.standard, diameter) {
            Some((_, d)) => self.set_designation(d),
            None => self.propose_here(diameter),
        }
    }

    fn propose_here(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(&self.library, self.standard, diameter) {
            self.set_designation(d);
        }
    }

    /// Das gespeicherte Gewinde, wenn es zur gewählten Norm gehört.
    fn stored_here(&self) -> Option<&ThreadSpec> {
        self.stored.as_ref().filter(|t| t.standard == self.standard)
    }

    /// Wählt die Bezeichnung; die Klasse bleibt, wenn es sie dort gibt. Sonst gilt die
    /// gespeicherte bzw. die übliche.
    pub(crate) fn set_designation(&mut self, d: String) {
        if !thread_classes(&self.library, self.standard, &d).contains(&self.class) {
            let stored = self.stored_here().filter(|t| t.designation == d);
            let stored = stored.map(|t| t.class.clone());
            if let Some(c) = stored.or_else(|| default_class(&self.library, self.standard, &d)) {
                self.class = c;
            }
        }
        self.designation = d;
    }

    /// Wählt die Größe mit ihrem Regelgewinde.
    pub(crate) fn set_size(&mut self, size: &str) {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        let list = match thread_designations(&self.library, self.standard, size) {
            known if known.is_empty() => {
                designation_list(&self.library, self.standard, false, size, stored)
            }
            known => known,
        };
        if let Some(d) = list.into_iter().next() {
            self.set_designation(d);
        }
    }

    /// Wechselt die Norm: Dort gilt die letzte Wahl, sonst die Größe mit dem nächsten Nennmaß.
    pub(crate) fn set_standard(&mut self, s: ThreadStandard) {
        if s == self.standard {
            return;
        }
        let nominal = self.nominal();
        let left = (self.standard, self.designation.clone(), self.class.clone());
        self.kept.push(left);
        self.standard = s;
        if let Some(i) = self.kept.iter().position(|k| k.0 == s) {
            (_, self.designation, self.class) = self.kept.remove(i);
        } else if thread_standards(&self.library, false).contains(&s) {
            self.propose_here(nominal);
        } else if let Some(t) = self.stored_here().cloned() {
            (self.designation, self.class) = (t.designation, t.class);
        }
    }

    pub(crate) fn standard_list(&self) -> Vec<ThreadStandard> {
        standard_list(
            &self.library,
            false,
            self.stored.as_ref().map(|t| t.standard),
        )
    }

    pub(crate) fn size(&self) -> String {
        size_text(&self.library, self.standard, &self.designation)
    }

    pub(crate) fn size_list(&self) -> Vec<String> {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        size_list(&self.library, self.standard, false, stored)
    }

    pub(crate) fn designation_list(&self) -> Vec<String> {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        designation_list(&self.library, self.standard, false, &self.size(), stored)
    }

    pub(crate) fn class_list(&self) -> Vec<String> {
        let stored = self.stored_here();
        let stored = stored.filter(|t| t.designation == self.designation);
        with_stored(
            stored.map(|t| t.class.clone()),
            thread_classes(&self.library, self.standard, &self.designation),
        )
    }

    /// Nenndurchmesser der Wahl.
    fn nominal(&self) -> f64 {
        match (
            size_of(&self.library, self.standard, &self.designation),
            &self.stored,
        ) {
            (Some((_, nominal)), _) => nominal,
            (None, Some(t)) => t.dims.major,
            (None, None) => DEFAULT_DIAMETER,
        }
    }

    pub(crate) fn spec(&self) -> Result<ThreadSpec, Msg> {
        if let Some(t) = self.stored_here()
            && (&t.designation, &t.class) == (&self.designation, &self.class)
        {
            return Ok(ThreadSpec {
                right_handed: self.right_handed,
                ..t.clone()
            });
        }
        ThreadSpec::from_library(
            &self.library,
            self.standard,
            &self.designation,
            &self.class,
            true,
            self.right_handed,
        )
        .map_err(|e| Msg::Raw(e.to_string()))
    }
}

impl TaperChoice {
    /// Wie [`ThreadChoice::propose`].
    fn propose(&mut self, diameter: f64) {
        self.kept.clear();
        if !thread_standards(&self.library, true).contains(&self.standard) {
            self.standard = ThreadStandard::Npt;
        }
        self.propose_here(diameter);
    }

    /// Wie [`ThreadChoice::propose_core`], hier zählt der Kernlochdurchmesser.
    fn propose_core(&mut self, diameter: f64) {
        self.propose(diameter);
        if let Some((_, d)) = propose_for_hole(&self.library, self.standard, diameter) {
            self.designation = d;
        }
    }

    fn propose_here(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(&self.library, self.standard, diameter) {
            self.designation = d;
        }
    }

    /// Bezeichnung und Maße aus der Datei, wenn sie zur gewählten Norm gehören.
    fn stored_here(&self) -> Option<(&str, TaperDims)> {
        let (s, d, dims) = self.stored.as_ref()?;
        (*s == self.standard).then_some((d.as_str(), *dims))
    }

    pub(crate) fn set_size(&mut self, size: &str) {
        let stored = self.stored_here().map(|(d, _)| d);
        let list = designation_list(&self.library, self.standard, true, size, stored);
        if let Some(d) = list.into_iter().next() {
            self.designation = d;
        }
    }

    /// Wie [`ThreadChoice::set_standard`].
    pub(crate) fn set_standard(&mut self, s: ThreadStandard) {
        if s == self.standard {
            return;
        }
        let nominal = self.nominal();
        self.kept.push((self.standard, self.designation.clone()));
        self.standard = s;
        if let Some(i) = self.kept.iter().position(|k| k.0 == s) {
            self.designation = self.kept.remove(i).1;
        } else if thread_standards(&self.library, true).contains(&s) {
            self.propose_here(nominal);
        } else if let Some((d, _)) = self.stored_here() {
            self.designation = d.to_string();
        }
    }

    pub(crate) fn standard_list(&self) -> Vec<ThreadStandard> {
        standard_list(&self.library, true, self.stored.as_ref().map(|t| t.0))
    }

    pub(crate) fn size(&self) -> String {
        size_text(&self.library, self.standard, &self.designation)
    }

    pub(crate) fn size_list(&self) -> Vec<String> {
        size_list(
            &self.library,
            self.standard,
            true,
            self.stored_here().map(|(d, _)| d),
        )
    }

    fn nominal(&self) -> f64 {
        match (
            size_of(&self.library, self.standard, &self.designation),
            &self.stored,
        ) {
            (Some((_, nominal)), _) => nominal,
            (None, Some((_, _, dims))) => dims.drill,
            (None, None) => DEFAULT_DIAMETER,
        }
    }

    pub(crate) fn tap(&self) -> Result<HoleTap, Msg> {
        if let Some((d, dims)) = self.stored_here()
            && d == self.designation
        {
            return Ok(HoleTap::Tapered {
                standard: self.standard,
                designation: self.designation.clone(),
                dims,
            });
        }
        HoleTap::tapered(self.standard, &self.designation).map_err(|e| Msg::Raw(e.to_string()))
    }

    /// Kernlochdurchmesser; `None`, wenn es die Wahl nicht gibt.
    pub(crate) fn drill(&self) -> Option<f64> {
        match self.tap() {
            Ok(HoleTap::Tapered { dims, .. }) => Some(dims.drill),
            _ => None,
        }
    }
}

/// Speicher der zuletzt benutzten Werte: einer je Arbeitsbereich, also bis zum Programmende; alle Tabs
/// teilen ihn ([`crate::state::AppState::hole_last`]). Er steht weder im Dokument noch in den
/// Einstellungen.
#[derive(Clone, Debug, Default)]
pub struct HoleMemory(Arc<Mutex<Option<HoleValues>>>);

impl HoleMemory {
    /// Die gemerkten Werte; `None` vor dem ersten gelungenen OK.
    pub fn get(&self) -> Option<HoleValues> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn set(&self, values: HoleValues) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(values);
    }
}

/// Die Eingaben ohne die Lage. Was das Fenster zuletzt anlegte, bleibt für das nächste Öffnen in
/// [`HoleMemory`].
#[derive(Clone, Debug, PartialEq)]
pub struct HoleValues {
    pub(crate) shape: HoleShapeKind,
    pub(crate) tap: HoleTapKind,
    pub(crate) extent: HoleExtentKind,
    /// Durchmesser bei „Einfach“; Gewinde merken ihn, bis ihn der Rückweg durch ihr Kernmaß ersetzt.
    pub(crate) diameter: Num,
    /// Durchmesser beim Durchgang (grau).
    pub(crate) clear_diameter: Num,
    pub(crate) depth: Num,
    /// Zylindrische Senkung.
    pub(crate) bore_diameter: Num,
    pub(crate) bore_depth: Num,
    /// Konische Senkung.
    pub(crate) sink_diameter: Num,
    pub(crate) sink_angle: Num,
    pub(crate) flat: bool,
    pub(crate) tip: Num,
    pub(crate) thread_length: Num,
    pub(crate) thread_offset: Num,
    pub(crate) clearance: ClearanceChoice,
    pub(crate) thread: ThreadChoice,
    pub(crate) taper: TaperChoice,
    /// Die Schraube aus der Datei mit ihren Maßen und die letzte der anderen Norm.
    stored_screw: Option<ClearanceKept>,
    kept_screw: Option<ClearanceKept>,
    /// Bohrungstyp, zu dem die Schraube zuletzt gepasst hat.
    screw_shape: HoleShapeKind,
    /// Bohrung, größter Durchmesser zur Bohrungstiefe und selbst eingetragener Startdurchmesser der
    /// zylindrischen und der konischen Senkung (ohne Durchgang). Der Senkdurchmesser folgt der Bohrung; `None`, sobald ihn jemand
    /// angefasst hat, auch bei Maßen aus einer Datei und zuletzt benutzten.
    sink_starts: [Option<(f64, f64, f64)>; 2],
    /// Startwert der Tiefe und der daraus selbst eingetragene; `None`, sobald sie jemand angefasst
    /// hat, wie bei `sink_starts`.
    depth_start: Option<(f64, f64)>,
    /// Selbst eingetragene Senktiefe ohne und mit Durchgang (dort nur, wenn die Norm keine hat) und
    /// selbst eingetragene Gewindelänge; `None` wie bei `depth_start`.
    bore_depth_start: Option<f64>,
    clear_depth_start: Option<f64>,
    thread_length_start: Option<f64>,
    /// Durchmesser und Senkmaße, die „Einfach“ von der Schraube einer Bohrung aus der Datei
    /// übernommen hat: Unberührt folgen sie der zuletzt gezeigten Schraube.
    from_screw: Option<(Kept, [Kept; 4])>,
    /// Senkmaße der anderen Seite: beim Durchgang die der übrigen Gewindetypen und umgekehrt, wie
    /// `diameter` und `clear_diameter`. `None`, solange die andere Seite noch nicht dran war.
    other_sinks: Option<[Kept; 4]>,
    /// Gewindetypen mit eigener Wahl in diesem Fenster.
    chosen: Vec<HoleTapKind>,
    /// Nennmaß beim Wechsel zum jetzigen Gewindetyp.
    origin: f64,
    /// Wechsel (von, zu), deren Ausgang sich geändert hat, seit „zu“ zuletzt gewählt war.
    stale: Vec<(HoleTapKind, HoleTapKind)>,
}

impl HoleValues {
    /// Startwerte; Tiefe und Durchmesser beginnen beide mit `size`.
    pub(crate) fn new(scope: &ParamScope, size: f64, library: &Arc<ThreadLibrary>) -> HoleValues {
        let num = |key, v| Num::new(key, v, None, scope);
        let sink = sink_start(size);
        let sink_depth = sink_depth_start(size);
        let thread_length = DEFAULT_THREAD_LENGTH.min(size);
        let mut thread = ThreadChoice {
            library: library.clone(),
            standard: ThreadStandard::IsoMetric,
            designation: String::new(),
            class: String::new(),
            right_handed: true,
            full: true,
            stored: None,
            kept: Vec::new(),
        };
        thread.propose_core(size);
        let mut taper = TaperChoice {
            library: library.clone(),
            standard: ThreadStandard::Npt,
            designation: String::new(),
            stored: None,
            kept: Vec::new(),
        };
        taper.propose_core(size);
        HoleValues {
            shape: HoleShapeKind::Simple,
            tap: HoleTapKind::Simple,
            extent: HoleExtentKind::Distance,
            diameter: num(FieldKey::Durchmesser, size),
            clear_diameter: num(FieldKey::Durchmesser, size),
            depth: num(FieldKey::Tiefe, size),
            bore_diameter: num(FieldKey::SenkDurchmesser, sink),
            bore_depth: num(FieldKey::SenkTiefe, sink_depth),
            sink_diameter: num(FieldKey::SenkDurchmesser, sink),
            sink_angle: num(FieldKey::SenkWinkel, SINK_ANGLE),
            flat: false,
            tip: num(FieldKey::SpitzenWinkel, DEFAULT_TIP_ANGLE),
            thread_length: num(FieldKey::GewindeLaenge, thread_length),
            thread_offset: num(FieldKey::GewindeVersatz, 0.0),
            clearance: ClearanceChoice {
                standard: ClearanceStandard::Iso,
                fastener: Fastener::SocketHead,
                size: smallest(ClearanceStandard::Iso, Fastener::SocketHead),
                fit: Fit::Normal,
            },
            thread,
            taper,
            stored_screw: None,
            kept_screw: None,
            screw_shape: HoleShapeKind::Simple,
            sink_starts: [Some((size, f64::INFINITY, sink)); 2],
            depth_start: Some((size, size)),
            bore_depth_start: Some(sink_depth),
            clear_depth_start: None,
            thread_length_start: Some(thread_length),
            from_screw: None,
            other_sinks: None,
            chosen: vec![HoleTapKind::Simple],
            origin: size,
            stale: Vec::new(),
        }
    }

    pub(crate) fn numbers_mut(&mut self) -> [&mut Num; 10] {
        [
            &mut self.diameter,
            &mut self.clear_diameter,
            &mut self.depth,
            &mut self.bore_diameter,
            &mut self.bore_depth,
            &mut self.sink_diameter,
            &mut self.sink_angle,
            &mut self.tip,
            &mut self.thread_length,
            &mut self.thread_offset,
        ]
    }

    /// Dieselben Werte für ein neues Fenster: Zahlen statt Formeln, kein Ziel.
    pub(crate) fn reused(mut self, scope: &ParamScope, library: &Arc<ThreadLibrary>) -> HoleValues {
        self.thread.library = library.clone();
        self.taper.library = library.clone();
        for n in self.numbers_mut() {
            n.set_value(n.value, scope);
        }
        self.keep_depths();
        if self.extent == HoleExtentKind::To {
            self.extent = HoleExtentKind::Distance;
        }
        self.thread.kept.clear();
        self.taper.kept.clear();
        self.kept_screw = None;
        self.stored_screw = None;
        self.start(scope);
        if self.tap == HoleTapKind::Clearance {
            // Die Maße gehören zur Schraube; die übrigen Gewindetypen beginnen neu.
            let screw = self.sink_numbers().map(|n| quiet(n, scope));
            for i in 0..2 {
                self.set_sink_start(i, self.diameter.value, scope);
            }
            let own = self.sink_numbers().map(|n| quiet(n, scope));
            self.other_sinks = Some(own);
            self.set_sinks(screw, scope);
        } else {
            let c = &mut self.clearance;
            c.size = smallest(c.standard, c.fastener);
            self.keep_sink();
        }
        self
    }

    /// Die Werte stehen: Nur der jetzige Gewindetyp hat schon eine eigene Wahl.
    pub(crate) fn start(&mut self, scope: &ParamScope) {
        self.chosen = vec![self.tap];
        self.stale.clear();
        self.other_sinks = None;
        self.from_screw = None;
        self.origin = self.nominal(scope);
    }

    /// Das Durchgangsloch aus der Datei; seine Maße stehen schon in den Feldern. Die Senkung der
    /// anderen Bohrungstypen richtet sich nach der Schraube.
    pub(crate) fn set_stored_clearance(&mut self, c: ClearanceChoice, scope: &ParamScope) {
        self.clearance = c;
        self.screw_shape = self.shape;
        let own = self.sink_index();
        for i in (0..2).filter(|i| own != Some(*i)) {
            self.fill_sink(i, scope);
        }
        self.stored_screw = Some(self.screw(scope));
    }

    /// Der jetzige Senkdurchmesser gilt als angefasst und folgt der Bohrung nicht mehr.
    pub(crate) fn keep_sink(&mut self) {
        if let Some(i) = self.sink_index() {
            self.sink_starts[i] = None;
        }
    }

    /// Die Tiefen, die die Bohrung jetzt benutzt, gelten als angefasst.
    pub(crate) fn keep_depths(&mut self) {
        if self.extent == HoleExtentKind::Distance {
            self.depth_start = None;
        }
        if self.shape == HoleShapeKind::Counterbore {
            if self.tap == HoleTapKind::Clearance {
                self.clear_depth_start = None;
            } else {
                self.bore_depth_start = None;
            }
        }
        if self.tap == HoleTapKind::Tapped && !self.thread.full {
            self.thread_length_start = None;
        }
    }

    /// Ist das Feld grau? Beim Durchgang kommt der Durchmesser aus der Norm, die Senkung, soweit
    /// die Norm sie hat.
    pub(crate) fn is_fixed(&self, key: FieldKey) -> bool {
        use FieldKey::{Durchmesser, SenkDurchmesser, SenkTiefe, SenkWinkel};
        self.tap == HoleTapKind::Clearance
            && match key {
                Durchmesser => true,
                SenkDurchmesser | SenkTiefe | SenkWinkel => self.sink_index().is_some_and(|i| {
                    norm_sink(&self.clearance, i, self.clear_diameter.value).is_some()
                }),
                _ => false,
            }
    }

    /// Feld „Durchmesser“ zum Gewindetyp.
    pub(crate) fn bore(&self) -> &Num {
        if self.tap == HoleTapKind::Clearance {
            &self.clear_diameter
        } else {
            &self.diameter
        }
    }

    /// Nennmaß der Wahl: Gewinde und Schraube nach ihrer Größe, sonst der Durchmesser.
    fn nominal(&self, scope: &ParamScope) -> f64 {
        let named = match self.tap {
            HoleTapKind::Simple => None,
            HoleTapKind::Clearance => {
                clearance_nominal(self.clearance.standard, &self.clearance.size)
            }
            HoleTapKind::Tapped => Some(self.thread.nominal()),
            HoleTapKind::Tapered => Some(self.taper.nominal()),
        };
        named.unwrap_or_else(|| quiet(self.bore(), scope).0)
    }

    /// Kernmaß des Gewindes; `None` ohne Gewinde oder wenn es die Wahl nicht gibt.
    fn core(&self) -> Option<f64> {
        match self.tap {
            HoleTapKind::Simple | HoleTapKind::Clearance => None,
            HoleTapKind::Tapped => self.thread.spec().ok().map(|t| t.dims.minor),
            HoleTapKind::Tapered => self.taper.drill(),
        }
    }

    /// Durchmesser, den die Eingaben bohren.
    fn drill_diameter(&self, scope: &ParamScope) -> f64 {
        self.core().unwrap_or_else(|| quiet(self.bore(), scope).0)
    }

    /// Wechselt den Bohrungstyp. Beim Durchgang folgt ihm die Schraube; sonst beginnt ein noch
    /// unberührter oder zu kleiner Senkdurchmesser mit dem Startmaß.
    pub(crate) fn set_shape(&mut self, s: HoleShapeKind, scope: &ParamScope) {
        self.shape = s;
        if self.tap == HoleTapKind::Clearance {
            self.match_screw(scope);
        } else if let Some(i) = self.sink_index() {
            let bore = self.drill_diameter(scope);
            let small = quiet(self.sink_numbers()[2 * i], scope).0 <= bore;
            if small || self.sink_untouched(i) {
                self.set_sink_diameter(i, bore, scope);
            }
        }
        self.follow_hole(scope);
    }

    /// Wechselt den Gewindetyp (Regeln siehe Modulkopf).
    pub(crate) fn set_tap(&mut self, to: HoleTapKind, scope: &ParamScope) {
        use HoleTapKind::*;
        let from = self.tap;
        let nominal = self.nominal(scope);
        if nominal != self.origin {
            for k in [Tapped, Tapered] {
                self.mark_stale(from, k);
            }
        }
        let core = self.core();
        let first = !self.chosen.contains(&to);
        let fresh = from == Simple || first || self.stale.contains(&(from, to));
        self.tap = to;
        if (from == Clearance) != (to == Clearance) {
            self.swap_sinks(scope);
        }
        match to {
            Simple => {
                if let Some(d) = core {
                    self.diameter.set_value(as_shown(d), scope);
                }
            }
            Clearance => {
                self.match_screw(scope);
                if first {
                    self.fill_screw(scope);
                }
            }
            Tapped if from == Simple => self.thread.propose_core(nominal),
            Tapered if from == Simple => self.taper.propose_core(nominal),
            Tapped if fresh => self.thread.propose(nominal),
            Tapered if fresh => self.taper.propose(nominal),
            Tapped | Tapered => {}
        }
        if fresh && matches!(to, Tapped | Tapered) {
            // Der Vorschlag trägt eine Änderung weiter: Auch von hier aus gilt sie als neu.
            let on: Vec<_> = self.stale.iter().filter(|s| s.0 == from).copied().collect();
            for (_, k) in on {
                self.mark_stale(to, k);
            }
        }
        self.stale.retain(|(_, k)| *k != to && *k != from);
        if first {
            self.chosen.push(to);
        }
        self.follow_hole(scope);
        self.origin = self.nominal(scope);
    }

    /// Merkt den Wechsel `from` → `to` als neu zu rechnen, jeden nur einmal.
    fn mark_stale(&mut self, from: HoleTapKind, to: HoleTapKind) {
        if !self.stale.contains(&(from, to)) {
            self.stale.push((from, to));
        }
    }

    fn sink_numbers(&mut self) -> [&mut Num; 4] {
        [
            &mut self.bore_diameter,
            &mut self.bore_depth,
            &mut self.sink_diameter,
            &mut self.sink_angle,
        ]
    }

    fn set_sinks(&mut self, sinks: [Kept; 4], scope: &ParamScope) {
        for (n, (value, formula)) in self.sink_numbers().into_iter().zip(sinks) {
            *n = Num::new(n.key, value, formula, scope);
        }
    }

    /// Stelle der jetzigen Senkung in [`HoleValues::sink_starts`].
    fn sink_index(&self) -> Option<usize> {
        match self.shape {
            HoleShapeKind::Simple => None,
            HoleShapeKind::Counterbore => Some(0),
            HoleShapeKind::Countersink => Some(1),
        }
    }

    /// Trägt die Startmaße der Senkung `i` zur Bohrung `bore` ein.
    fn set_sink_start(&mut self, i: usize, bore: f64, scope: &ParamScope) {
        let second = self.sink_second_start(i, scope);
        self.sink_numbers()[2 * i + 1].set_value(second, scope);
        if i == 0 {
            self.bore_depth_start = Some(second);
        }
        self.set_sink_diameter(i, bore, scope);
    }

    /// Startwert der Tiefe (`i` = 0) bzw. des Winkels der Senkung `i`.
    fn sink_second_start(&self, i: usize, scope: &ParamScope) -> f64 {
        [sink_depth_start(quiet(&self.depth, scope).0), SINK_ANGLE][i]
    }

    /// Größter Startdurchmesser der Senkung `i` zur Bohrung `bore`: Der Senkkegel reicht höchstens
    /// bis zur halben Bohrungstiefe. Unendlich, wenn das Startmaß ohnehin nicht tiefer reicht.
    fn sink_limit(&self, i: usize, bore: f64, scope: &ParamScope) -> f64 {
        let depth = quiet(&self.depth, scope).0;
        let angle = quiet(&self.sink_angle, scope).0;
        if i == 0 || depth <= 0.0 || angle <= 0.0 || angle >= 180.0 {
            return f64::INFINITY;
        }
        let limit = bore + depth * (angle / 2.0).to_radians().tan();
        if limit < sink_start(bore) {
            limit
        } else {
            f64::INFINITY
        }
    }

    /// Trägt nur den Startdurchmesser der Senkung `i` ein.
    fn set_sink_diameter(&mut self, i: usize, bore: f64, scope: &ParamScope) {
        let limit = self.sink_limit(i, bore, scope);
        let start = if limit.is_finite() {
            as_shown(limit)
        } else {
            sink_start(bore)
        };
        self.sink_numbers()[2 * i].set_value(start, scope);
        self.sink_starts[i] = Some((bore, limit, start));
    }

    /// Steht im Senkdurchmesser `i` noch der selbst eingetragene Startwert?
    fn sink_untouched(&mut self, i: usize) -> bool {
        self.sink_starts[i]
            .is_some_and(|(_, _, start)| untouched(self.sink_numbers()[2 * i], start))
    }

    /// Tiefe der Senkung, die die Schraube vorgibt; 0, wenn die Senkung frei ist.
    fn screw_sink_depth(&self, scope: &ParamScope) -> f64 {
        let Some(i) = self
            .sink_index()
            .filter(|_| self.tap == HoleTapKind::Clearance)
        else {
            return 0.0;
        };
        let bore = self.clear_diameter.value;
        let norm = norm_sink(&self.clearance, i, bore);
        if i == 0 {
            return norm.map_or(0.0, |(_, depth)| depth);
        }
        let (d, angle) = norm.unwrap_or_else(|| {
            let d = quiet(&self.sink_diameter, scope).0;
            let start = is_sink_start(d, bore);
            (if start { d } else { bore }, SINK_ANGLE)
        });
        cone_depth(d, bore, angle)
    }

    /// Zieht die unberührten Tiefen nach: Die Bohrung macht Platz für die Senkung der Schraube, die
    /// Senktiefe und die Gewindelänge richten sich nach der Bohrungstiefe.
    fn follow_depth(&mut self, scope: &ParamScope) {
        if let Some((start, now)) = self.depth_start {
            if untouched(&self.depth, now) {
                let sink = self.screw_sink_depth(scope);
                let want = if sink < start {
                    start
                } else {
                    as_shown(2.0 * sink)
                };
                if want != now {
                    self.depth.set_value(want, scope);
                    self.depth_start = Some((start, want));
                }
            } else {
                self.depth_start = None;
            }
        }
        let depth = quiet(&self.depth, scope).0;
        if depth <= 0.0 {
            return;
        }
        let follow = |n: &mut Num, start: &mut Option<f64>, want: f64| {
            *start = start.filter(|s| untouched(n, *s));
            if start.is_some_and(|s| s != want) {
                n.set_value(want, scope);
                *start = Some(want);
            }
        };
        if self.shape == HoleShapeKind::Counterbore {
            let start = if self.tap == HoleTapKind::Clearance {
                &mut self.clear_depth_start
            } else {
                &mut self.bore_depth_start
            };
            follow(&mut self.bore_depth, start, sink_depth_start(depth));
        }
        let length = DEFAULT_THREAD_LENGTH.min(depth);
        follow(
            &mut self.thread_length,
            &mut self.thread_length_start,
            length,
        );
    }

    /// Zieht die unberührten Maße zur jetzigen Bohrung nach; ein angefasstes bleibt ab jetzt stehen.
    pub(crate) fn follow_hole(&mut self, scope: &ParamScope) {
        self.follow_depth(scope);
        if self.tap == HoleTapKind::Clearance {
            return;
        }
        for i in 0..2 {
            if !self.sink_untouched(i) {
                self.sink_starts[i] = None;
            }
        }
        let bore = self.drill_diameter(scope);
        if let Some(i) = self.sink_index()
            && let Some((old, limit, _)) = self.sink_starts[i]
            && bore > 0.0
            && (bore, self.sink_limit(i, bore, scope)) != (old, limit)
        {
            self.set_sink_diameter(i, bore, scope);
        }
    }

    /// Wechselt zwischen den Maßen des Durchgangs und denen der übrigen Gewindetypen. War die
    /// Bohrung in der Datei ein Durchgang, gehen Durchmesser und Senkung mit der Schraube mit, bis
    /// der Nutzer dort eigene eingibt.
    fn swap_sinks(&mut self, scope: &ParamScope) {
        let left = self.sink_numbers().map(|n| quiet(n, scope));
        let kept = self.other_sinks.replace(left);
        if self.tap != HoleTapKind::Clearance {
            let own = (quiet(&self.diameter, scope), kept.clone());
            let derived = match (&self.from_screw, own) {
                (_, (_, None)) => true,
                (Some(from), (d, Some(sinks))) => *from == (d, sinks),
                (None, _) => false,
            };
            if derived {
                self.take_screw_sizes(scope);
                return;
            }
        }
        if let Some(kept) = kept {
            self.set_sinks(kept, scope);
        }
    }

    /// Durchmesser und jetzige Senkung der Schraube gelten auch ohne Durchgang.
    fn take_screw_sizes(&mut self, scope: &ParamScope) {
        let (d, formula) = quiet(&self.clear_diameter, scope);
        self.diameter = Num::new(FieldKey::Durchmesser, d, formula, scope);
        self.keep_sink();
        let own = self.sink_index();
        if own == Some(0) {
            self.bore_depth_start = None;
        }
        for i in (0..2).filter(|i| own != Some(*i)) {
            self.set_sink_start(i, d, scope);
        }
        let sinks = self.sink_numbers().map(|n| quiet(n, scope));
        self.from_screw = Some((quiet(&self.diameter, scope), sinks));
    }

    /// Nach einem neuen Bohrungstyp: Passt die Schraube nicht dazu, gilt dessen Vorgabe.
    fn match_screw(&mut self, scope: &ParamScope) {
        if self.shape == self.screw_shape {
            return;
        }
        self.screw_shape = self.shape;
        let list = fasteners(self.shape);
        if !list.contains(&self.clearance.fastener) {
            let c = ClearanceChoice {
                fastener: list[0],
                ..self.clearance.clone()
            };
            self.set_clearance(c, scope);
        }
    }

    /// Wählt die Schraube und trägt ihre Maße ein. Ohne Normmaß beginnt die Senkung mit den
    /// Startmaßen; bei derselben Größe bleibt, was der Nutzer dort eingegeben hat. Eine unbekannte
    /// Schraube aus der Datei bringt ihre gespeicherten Maße mit; ändern sich an ihr nur
    /// Schraubenart oder Passung, bleiben die Maße, wie sie sind.
    pub(crate) fn set_clearance(&mut self, c: ClearanceChoice, scope: &ParamScope) {
        if c == self.clearance {
            return;
        }
        let known = clearance(c.standard, c.fastener, &c.size, c.fit);
        let before = self.clear_diameter.value;
        let old = std::mem::replace(&mut self.clearance, c);
        let c = &self.clearance;
        let same_size = (old.standard, &old.size) == (c.standard, &c.size);
        let Some(dims) = known else {
            let stored = self.stored_screw.as_ref().map(|k| &k.choice);
            if !same_size && stored.is_some_and(|s| (s.standard, &s.size) == (c.standard, &c.size))
            {
                let sizes = self.stored_screw.as_ref().map(|k| k.sizes.clone());
                self.set_screw_sizes(sizes.unwrap_or_default(), scope);
            }
            return;
        };
        self.clear_diameter.set_value(dims.diameter, scope);
        for i in 0..2 {
            let free = |c, bore| norm_sink(c, i, bore).is_none();
            if same_size && free(&old, before) && free(&self.clearance, dims.diameter) {
                let n = &mut *self.sink_numbers()[2 * i];
                let now = quiet(n, scope);
                let untouched = now.1.is_none() && is_sink_start(now.0, before);
                if untouched || now.0 <= dims.diameter {
                    n.set_value(sink_start(dims.diameter), scope);
                }
            } else {
                self.fill_sink(i, scope);
            }
        }
    }

    /// Trägt alle Maße der jetzigen Schraube ein (nur bei bekannter Größe).
    fn fill_screw(&mut self, scope: &ParamScope) {
        let c = &self.clearance;
        if let Some(dims) = clearance(c.standard, c.fastener, &c.size, c.fit) {
            self.clear_diameter.set_value(dims.diameter, scope);
            for i in 0..2 {
                self.fill_sink(i, scope);
            }
        }
    }

    /// Senkung `i` der jetzigen Schraube: das Normmaß, sonst die Startmaße.
    fn fill_sink(&mut self, i: usize, scope: &ParamScope) {
        let bore = self.clear_diameter.value;
        let start = (sink_start(bore), self.sink_second_start(i, scope));
        let norm = norm_sink(&self.clearance, i, bore);
        if i == 0 {
            self.clear_depth_start = norm.is_none().then_some(start.1);
        }
        let (d, second) = norm.unwrap_or(start);
        let [bore_d, bore_t, sink_d, sink_a] = self.sink_numbers();
        let [n, m] = [[bore_d, bore_t], [sink_d, sink_a]]
            .into_iter()
            .nth(i)
            .expect("two sinks");
        n.set_value(d, scope);
        m.set_value(second, scope);
    }

    /// Wechselt die Norm der Schraube: Dort gilt die letzte Größe (samt ihren Maßen, wenn auch
    /// Schraubenart und Passung dieselben sind), sonst die kleinste.
    pub(crate) fn set_clearance_standard(&mut self, s: ClearanceStandard, scope: &ParamScope) {
        if s == self.clearance.standard {
            return;
        }
        let left = self.screw(scope);
        let mut c = ClearanceChoice {
            standard: s,
            ..self.clearance.clone()
        };
        match self.kept_screw.replace(left) {
            Some(k) => {
                c.size = k.choice.size.clone();
                if c.fastener == k.choice.fastener {
                    self.clearance = k.choice;
                    self.set_screw_sizes(k.sizes, scope);
                }
                if c != self.clearance {
                    self.set_clearance(c, scope);
                }
            }
            None => {
                c.size = smallest(s, c.fastener);
                self.set_clearance(c, scope);
            }
        }
    }

    /// Größen der Norm, dazu die aus der Datei.
    pub(crate) fn clearance_size_list(&self) -> Vec<String> {
        let c = &self.clearance;
        let stored = self.stored_screw.as_ref().map(|k| &k.choice);
        let stored = stored.filter(|s| s.standard == c.standard);
        with_stored(
            stored.map(|s| s.size.clone()),
            strings(clearance_sizes(c.standard, c.fastener)),
        )
    }

    fn screw_numbers(&mut self) -> [&mut Num; 5] {
        [
            &mut self.clear_diameter,
            &mut self.bore_diameter,
            &mut self.bore_depth,
            &mut self.sink_diameter,
            &mut self.sink_angle,
        ]
    }

    /// Die jetzige Schraube mit ihren Maßen.
    fn screw(&mut self, scope: &ParamScope) -> ClearanceKept {
        ClearanceKept {
            choice: self.clearance.clone(),
            sizes: self.screw_numbers().map(|n| quiet(n, scope)),
        }
    }

    fn set_screw_sizes(&mut self, sizes: [Kept; 5], scope: &ParamScope) {
        for (n, (value, formula)) in self.screw_numbers().into_iter().zip(sizes) {
            *n = Num::new(n.key, value, formula, scope);
        }
    }

    pub(crate) fn number(&self, key: FieldKey) -> Option<&Num> {
        Some(match key {
            FieldKey::Durchmesser => self.bore(),
            FieldKey::Tiefe => &self.depth,
            FieldKey::SenkDurchmesser if self.shape == HoleShapeKind::Countersink => {
                &self.sink_diameter
            }
            FieldKey::SenkDurchmesser => &self.bore_diameter,
            FieldKey::SenkTiefe => &self.bore_depth,
            FieldKey::SenkWinkel => &self.sink_angle,
            FieldKey::SpitzenWinkel => &self.tip,
            FieldKey::GewindeLaenge => &self.thread_length,
            FieldKey::GewindeVersatz => &self.thread_offset,
            _ => return None,
        })
    }

    pub(crate) fn number_mut(&mut self, key: FieldKey) -> Option<&mut Num> {
        // Dieselbe Zuordnung wie `number`: das Feld an seiner Adresse wiederfinden.
        let at: *const Num = self.number(key)?;
        self.numbers_mut()
            .into_iter()
            .find(|n| std::ptr::eq::<Num>(&**n, at))
    }
}

/// Wert und Formel eines Felds, das gerade nicht zählt: ein unlesbarer Text sperrt nichts, der
/// letzte gültige Stand bleibt.
pub(crate) fn quiet(n: &Num, scope: &ParamScope) -> (f64, Option<String>) {
    n.read(scope).unwrap_or((n.value, n.formula.clone()))
}

/// Wie [`quiet`] für ein graues Feld, das trotzdem zählt: Eine Formel, die nicht mehr aufgeht,
/// weicht ihrem letzten Wert.
pub(crate) fn quiet_fixed(n: &Num, scope: &ParamScope) -> (f64, Option<String>) {
    n.read(scope).unwrap_or((n.value, None))
}

/// Wie [`quiet`] für den Winkel der Spitze bei „Alle“: auch ein Wert außerhalb des Bereichs.
pub(crate) fn quiet_tip(n: &Num, scope: &ParamScope) -> (f64, Option<String>) {
    match n.read(scope) {
        Ok(read) if tip_valid(read.0) => read,
        _ => (n.value, n.formula.clone()),
    }
}

/// Wie [`quiet`] für den Durchmesser bei Gewinden: Er steht verborgen in der Datei, darum muss er im
/// Zahlenbereich liegen; sonst gilt die Vorgabe.
pub(crate) fn quiet_diameter(n: &Num, scope: &ParamScope) -> f64 {
    let v = quiet(n, scope).0;
    if v.is_finite() && v.abs() <= MAX_COORD_MM {
        v
    } else {
        DEFAULT_DIAMETER
    }
}

pub(crate) fn tip_valid(v: f64) -> bool {
    v > 0.0 && v < 180.0
}

/// Merkt den gültig gelesenen Stand des Felds. Der Text bleibt; er ergibt danach dasselbe.
pub(crate) fn commit(n: &mut Num, scope: &ParamScope) {
    if let Ok((v, f)) = n.read(scope)
        && (n.key != FieldKey::SpitzenWinkel || tip_valid(v))
    {
        n.value = v;
        n.formula = f;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screw(fastener: Fastener, size: &str, fit: Fit) -> ClearanceChoice {
        ClearanceChoice {
            standard: ClearanceStandard::Iso,
            fastener,
            size: size.into(),
            fit,
        }
    }

    /// Der Normwechsel hin und zurück behält die Größe; die Passung gilt für beide Normen.
    #[test]
    fn each_screw_standard_keeps_its_size() {
        let scope = ParamScope::default();
        let mut v = HoleValues::new(&scope, DEFAULT_DIAMETER, &Default::default());
        v.set_tap(HoleTapKind::Clearance, &scope);
        v.set_clearance(screw(Fastener::SocketHead, "M8", Fit::Close), &scope);
        assert_eq!((v.clear_diameter.value, v.bore_diameter.value), (8.4, 15.0));
        v.set_clearance_standard(ClearanceStandard::Asme, &scope);
        assert_eq!(v.clearance.size, "#0");
        let inch = ClearanceChoice {
            fit: Fit::Normal,
            ..v.clearance.clone()
        };
        v.set_clearance(inch, &scope);
        v.set_clearance_standard(ClearanceStandard::Iso, &scope);
        assert_eq!(v.clearance, screw(Fastener::SocketHead, "M8", Fit::Normal));
        assert_eq!((v.clear_diameter.value, v.bore_diameter.value), (9.0, 15.0));
    }

    /// Eine Schraube aus der Datei, die die Norm nicht kennt: Andere Schraubenart und Passung
    /// lassen die Maße stehen, erst eine andere Größe oder Norm bringt die gespeicherten zurück.
    #[test]
    fn head_and_fit_of_an_unknown_screw_keep_the_sizes() {
        let scope = ParamScope::default();
        let mut v = HoleValues::new(&scope, DEFAULT_DIAMETER, &Default::default());
        v.tap = HoleTapKind::Clearance;
        v.shape = HoleShapeKind::Counterbore;
        v.clear_diameter.set_value(8.2, &scope);
        v.bore_diameter.set_value(14.0, &scope);
        let stored = screw(Fastener::SocketHead, "M8 Werk", Fit::Normal);
        v.set_stored_clearance(stored.clone(), &scope);
        v.start(&scope);
        v.clear_diameter = Num::new(FieldKey::Durchmesser, 8.6, Some("8+0.6".into()), &scope);
        v.bore_diameter.set_value(15.0, &scope);
        for c in [
            screw(Fastener::SocketHead, "M8 Werk", Fit::Close),
            screw(Fastener::Countersunk, "M8 Werk", Fit::Close),
        ] {
            v.set_clearance(c, &scope);
            assert_eq!(v.clear_diameter.value, 8.6);
            assert_eq!(v.clear_diameter.formula.as_deref(), Some("8+0.6"));
            assert_eq!(v.bore_diameter.value, 15.0);
        }
        v.set_clearance(screw(Fastener::SocketHead, "M8", Fit::Normal), &scope);
        assert_eq!(v.clear_diameter.value, 9.0);
        v.set_clearance(stored, &scope);
        assert_eq!(v.clear_diameter.value, 8.2);
        assert_eq!(v.bore_diameter.value, 14.0);
    }

    /// Hin und her mit immer neuem Durchmesser: Jeder Wechsel steht höchstens einmal da.
    #[test]
    fn stale_changes_are_kept_once() {
        use HoleTapKind::*;
        let scope = ParamScope::default();
        let mut v = HoleValues::new(&scope, DEFAULT_DIAMETER, &Default::default());
        for i in 0..20 {
            let d = 6.0 + f64::from(i);
            v.diameter.set_value(d, &scope);
            v.set_tap(Tapped, &scope);
            v.thread.propose(d + 3.0);
            v.set_tap(Clearance, &scope);
            v.clear_diameter.set_value(d, &scope);
            v.set_tap(Simple, &scope);
            for (k, s) in v.stale.iter().enumerate() {
                assert!(!v.stale[..k].contains(s), "doppelt: {:?}", v.stale);
            }
        }
    }

    /// Der Durchgang hat eigene Senkmaße wie seinen eigenen Durchmesser.
    #[test]
    fn sink_sizes_survive_a_clearance_hole() {
        use HoleTapKind::*;
        let scope = ParamScope::default();
        let mut v = HoleValues::new(&scope, DEFAULT_DIAMETER, &Default::default());
        v.shape = HoleShapeKind::Counterbore;
        let own = Num::new(FieldKey::SenkDurchmesser, 25.0, Some("20+5".into()), &scope);
        v.bore_diameter = own.clone();
        v.sink_angle.set_value(82.0, &scope);
        v.set_tap(Clearance, &scope);
        v.set_clearance(screw(Fastener::SocketHead, "M10", Fit::Normal), &scope);
        assert_eq!(v.bore_diameter.value, 18.0);
        v.set_tap(Simple, &scope);
        assert_eq!(v.bore_diameter, own);
        assert_eq!(v.sink_angle.value, 82.0);
        v.set_tap(Clearance, &scope);
        assert_eq!(v.bore_diameter.value, 18.0);
        // Vom Durchgang zum Gewinde zählen ebenfalls die eigenen Maße.
        v.set_tap(Tapped, &scope);
        assert_eq!(v.bore_diameter, own);
    }
}
