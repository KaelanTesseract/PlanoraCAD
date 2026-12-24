//! Was das Fenster „Bohrung“ zu Bohrungstyp, Grenzen, Gewinde und Schraube eingestellt hat
//! ([`HoleValues`]), und wie sich die Wahl beim Wechsel von Gewindetyp und Norm verhält (TP 11):
//!
//! - Ein Gewindetyp schlägt die Größe zum bisherigen Nennmaß vor, solange er im Fenster noch keine
//!   eigene Wahl hat. Danach behält er sie, bis sich das Nennmaß ändert, von dem der Wechsel ausgeht.
//! - Jede Norm behält ihre letzte Wahl.
//! - Was aus einer Datei stammt, bleibt mit seinen Maßen in den Listen, auch wenn es die Bibliothek
//!   nicht kennt.

use crate::extrude_dialog::Num;
use crate::hole_state::{
    clearance_nominal, default_class, propose, propose_clearance, size_of, thread_classes,
    thread_designations, thread_sizes,
};
use crate::msg::Msg;
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit, clearance, clearance_sizes};
use planora_feature::thread_library::{TaperDims, ThreadStandard, standards};
use planora_feature::{FieldKey, HoleTap, MAX_COORD_MM, ParamScope, ThreadSpec};

/// Vorgaben beim ersten Öffnen der Sitzung (Spec §6): Maße in mm, Winkel in Grad.
pub const DEFAULT_DIAMETER: f64 = 10.0;
pub const DEFAULT_DEPTH: f64 = 20.0;
pub const DEFAULT_TIP_ANGLE: f64 = 118.0;
pub const DEFAULT_THREAD_LENGTH: f64 = 10.0;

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
    pub(crate) standard: ThreadStandard,
    pub(crate) designation: String,
    /// Wie [`ThreadChoice::stored`].
    pub(crate) stored: Option<(ThreadStandard, String, TaperDims)>,
    /// Letzte Bezeichnung der anderen Normen.
    kept: Vec<(ThreadStandard, String)>,
}

/// Größe zur Bezeichnung; eine unbekannte Bezeichnung steht selbst da.
fn size_text(s: ThreadStandard, designation: &str) -> String {
    size_of(s, designation).map_or_else(|| designation.to_string(), |z| z.label.to_string())
}

/// Die Einträge der Bibliothek; ein gespeicherter, den sie nicht hat, steht davor.
fn with_stored(stored: Option<String>, known: Vec<String>) -> Vec<String> {
    let stored = stored.filter(|s| !known.contains(s));
    stored.into_iter().chain(known).collect()
}

fn strings(list: Vec<&'static str>) -> Vec<String> {
    list.into_iter().map(str::to_string).collect()
}

/// Normen des Gewindetyps, dazu eine gespeicherte der anderen Art.
fn standard_list(tapered: bool, stored: Option<ThreadStandard>) -> Vec<ThreadStandard> {
    let mut list = standards(tapered).to_vec();
    list.extend(stored.filter(|s| !standards(tapered).contains(s)));
    list
}

/// Größen einer Norm, dazu die der gespeicherten Bezeichnung `stored`.
fn size_list(s: ThreadStandard, tapered: bool, stored: Option<&str>) -> Vec<String> {
    let known = if standards(tapered).contains(&s) {
        strings(thread_sizes(s))
    } else {
        Vec::new()
    };
    with_stored(stored.map(|d| size_text(s, d)), known)
}

/// Bezeichnungen der Größe `size`, dazu die gespeicherte, wenn sie zu ihr gehört.
fn designation_list(
    s: ThreadStandard,
    tapered: bool,
    size: &str,
    stored: Option<&str>,
) -> Vec<String> {
    let known = if standards(tapered).contains(&s) {
        thread_designations(s, size)
    } else {
        Vec::new()
    };
    let stored = stored.filter(|d| size_text(s, d) == size);
    with_stored(stored.map(str::to_string), known)
}

impl ThreadChoice {
    /// Neue Wahl: die Größe, deren Nennmaß `diameter` am nächsten liegt. Eine Norm, die es zum
    /// Gewindetyp nicht gibt, weicht der ersten. Ohne Vorschlag bleibt die Wahl.
    fn propose(&mut self, diameter: f64) {
        self.kept.clear();
        if !standards(false).contains(&self.standard) {
            self.standard = ThreadStandard::IsoMetric;
        }
        self.propose_here(diameter);
    }

    fn propose_here(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(self.standard, diameter) {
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
        if !thread_classes(self.standard, &d).contains(&self.class.as_str()) {
            let stored = self.stored_here().filter(|t| t.designation == d);
            let stored = stored.map(|t| t.class.clone());
            if let Some(c) = stored.or_else(|| default_class(self.standard, &d)) {
                self.class = c;
            }
        }
        self.designation = d;
    }

    /// Wählt die Größe mit ihrem Regelgewinde.
    pub(crate) fn set_size(&mut self, size: &str) {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        let list = match thread_designations(self.standard, size) {
            known if known.is_empty() => designation_list(self.standard, false, size, stored),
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
        } else if standards(false).contains(&s) {
            self.propose_here(nominal);
        } else if let Some(t) = self.stored_here().cloned() {
            (self.designation, self.class) = (t.designation, t.class);
        }
    }

    pub(crate) fn standard_list(&self) -> Vec<ThreadStandard> {
        standard_list(false, self.stored.as_ref().map(|t| t.standard))
    }

    pub(crate) fn size(&self) -> String {
        size_text(self.standard, &self.designation)
    }

    pub(crate) fn size_list(&self) -> Vec<String> {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        size_list(self.standard, false, stored)
    }

    pub(crate) fn designation_list(&self) -> Vec<String> {
        let stored = self.stored_here().map(|t| t.designation.as_str());
        designation_list(self.standard, false, &self.size(), stored)
    }

    pub(crate) fn class_list(&self) -> Vec<String> {
        let stored = self.stored_here();
        let stored = stored.filter(|t| t.designation == self.designation);
        with_stored(
            stored.map(|t| t.class.clone()),
            strings(thread_classes(self.standard, &self.designation)),
        )
    }

    /// Nenndurchmesser der Wahl.
    fn nominal(&self) -> f64 {
        match (size_of(self.standard, &self.designation), &self.stored) {
            (Some(z), _) => z.nominal,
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
            self.standard,
            &self.designation,
            &self.class,
            self.right_handed,
        )
        .map_err(|e| Msg::Raw(e.to_string()))
    }
}

impl TaperChoice {
    /// Wie [`ThreadChoice::propose`].
    fn propose(&mut self, diameter: f64) {
        self.kept.clear();
        if !standards(true).contains(&self.standard) {
            self.standard = ThreadStandard::Npt;
        }
        self.propose_here(diameter);
    }

    fn propose_here(&mut self, diameter: f64) {
        if let Some((_, d)) = propose(self.standard, diameter) {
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
        let list = designation_list(self.standard, true, size, stored);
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
        } else if standards(true).contains(&s) {
            self.propose_here(nominal);
        } else if let Some((d, _)) = self.stored_here() {
            self.designation = d.to_string();
        }
    }

    pub(crate) fn standard_list(&self) -> Vec<ThreadStandard> {
        standard_list(true, self.stored.as_ref().map(|t| t.0))
    }

    pub(crate) fn size(&self) -> String {
        size_text(self.standard, &self.designation)
    }

    pub(crate) fn size_list(&self) -> Vec<String> {
        size_list(self.standard, true, self.stored_here().map(|(d, _)| d))
    }

    fn nominal(&self) -> f64 {
        match (size_of(self.standard, &self.designation), &self.stored) {
            (Some(z), _) => z.nominal,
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

/// Die Eingaben ohne die Lage. Was das Fenster zuletzt anlegte, bleibt für das nächste Öffnen in
/// [`crate::state::AppState::hole_last`].
#[derive(Clone, Debug, PartialEq)]
pub struct HoleValues {
    pub(crate) shape: HoleShapeKind,
    pub(crate) tap: HoleTapKind,
    pub(crate) extent: HoleExtentKind,
    /// Durchmesser bei „Einfach“; Gewinde merken ihn nur.
    pub(crate) diameter: Num,
    /// Durchmesser beim Durchgang.
    pub(crate) clear_diameter: Num,
    pub(crate) depth: Num,
    /// Versatz am Ziel von „Bis“.
    pub(crate) target_offset: Num,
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
    pub(crate) fn new(scope: &ParamScope) -> HoleValues {
        let num = |key, v| Num::new(key, v, None, scope);
        let sinks = |f| clearance(ClearanceStandard::Iso, f, "M10", Fit::Normal);
        // Senkmaße einer M10-Schraube, passend zu Ø 10; Fusions Vorgabe ist nicht gemessen.
        let bore = sinks(Fastener::SocketHead).and_then(|c| c.counterbore);
        let sink = sinks(Fastener::Countersunk).and_then(|c| c.countersink);
        let (bore_d, bore_t) = bore.unwrap_or((2.0 * DEFAULT_DIAMETER, 0.5 * DEFAULT_DEPTH));
        let (sink_d, sink_a) = sink.unwrap_or((2.0 * DEFAULT_DIAMETER, 90.0));
        let mut thread = ThreadChoice {
            standard: ThreadStandard::IsoMetric,
            designation: String::new(),
            class: String::new(),
            right_handed: true,
            full: false,
            stored: None,
            kept: Vec::new(),
        };
        thread.propose(DEFAULT_DIAMETER);
        let mut taper = TaperChoice {
            standard: ThreadStandard::Npt,
            designation: String::new(),
            stored: None,
            kept: Vec::new(),
        };
        taper.propose(DEFAULT_DIAMETER);
        HoleValues {
            shape: HoleShapeKind::Simple,
            tap: HoleTapKind::Simple,
            extent: HoleExtentKind::Distance,
            diameter: num(FieldKey::Durchmesser, DEFAULT_DIAMETER),
            clear_diameter: num(FieldKey::Durchmesser, DEFAULT_DIAMETER),
            depth: num(FieldKey::Tiefe, DEFAULT_DEPTH),
            target_offset: num(FieldKey::ZielVersatz, 0.0),
            bore_diameter: num(FieldKey::SenkDurchmesser, bore_d),
            bore_depth: num(FieldKey::SenkTiefe, bore_t),
            sink_diameter: num(FieldKey::SenkDurchmesser, sink_d),
            sink_angle: num(FieldKey::SenkWinkel, sink_a),
            flat: false,
            tip: num(FieldKey::SpitzenWinkel, DEFAULT_TIP_ANGLE),
            thread_length: num(FieldKey::GewindeLaenge, DEFAULT_THREAD_LENGTH),
            thread_offset: num(FieldKey::GewindeVersatz, 0.0),
            clearance: ClearanceChoice {
                standard: ClearanceStandard::Iso,
                fastener: Fastener::SocketHead,
                size: "M10".into(),
                fit: Fit::Normal,
            },
            thread,
            taper,
            stored_screw: None,
            kept_screw: None,
            other_sinks: None,
            chosen: vec![HoleTapKind::Simple],
            origin: DEFAULT_DIAMETER,
            stale: Vec::new(),
        }
    }

    pub(crate) fn numbers_mut(&mut self) -> [&mut Num; 11] {
        [
            &mut self.diameter,
            &mut self.clear_diameter,
            &mut self.depth,
            &mut self.target_offset,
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
    pub(crate) fn reused(mut self, scope: &ParamScope) -> HoleValues {
        for n in self.numbers_mut() {
            n.set_value(n.value, scope);
        }
        self.target_offset.set_value(0.0, scope);
        if self.extent == HoleExtentKind::To {
            self.extent = HoleExtentKind::Distance;
        }
        self.thread.kept.clear();
        self.taper.kept.clear();
        self.kept_screw = None;
        self.start(scope);
        self
    }

    /// Die Werte stehen: Nur der jetzige Gewindetyp hat schon eine eigene Wahl.
    pub(crate) fn start(&mut self, scope: &ParamScope) {
        self.chosen = vec![self.tap];
        self.stale.clear();
        self.other_sinks = None;
        self.origin = self.nominal(scope);
    }

    /// Das Durchgangsloch aus der Datei; seine Maße stehen schon in den Feldern.
    pub(crate) fn set_stored_clearance(&mut self, c: ClearanceChoice, scope: &ParamScope) {
        self.clearance = c;
        self.stored_screw = Some(self.screw(scope));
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

    /// Durchmesser, den die Eingaben bohren.
    pub(crate) fn drill_diameter(&self, scope: &ParamScope) -> f64 {
        let threaded = match self.tap {
            HoleTapKind::Simple | HoleTapKind::Clearance => None,
            HoleTapKind::Tapped => self.thread.spec().ok().map(|t| t.dims.minor),
            HoleTapKind::Tapered => self.taper.drill(),
        };
        threaded.unwrap_or_else(|| quiet(self.bore(), scope).0)
    }

    /// Wechselt den Gewindetyp. Er behält seine Wahl; ohne eigene Wahl oder nach einer Änderung am
    /// Ausgang schlägt er die Größe vor, deren Nennmaß dem jetzigen am nächsten liegt.
    pub(crate) fn set_tap(&mut self, to: HoleTapKind, scope: &ParamScope) {
        use HoleTapKind::*;
        let from = self.tap;
        let nominal = self.nominal(scope);
        if nominal != self.origin {
            for k in [Simple, Clearance, Tapped, Tapered] {
                self.mark_stale(from, k);
            }
        }
        let fresh = !self.chosen.contains(&to) || self.stale.contains(&(from, to));
        self.tap = to;
        if (from == Clearance) != (to == Clearance) {
            self.swap_sinks(scope);
        }
        if fresh {
            match to {
                Simple => {}
                Tapped => self.thread.propose(nominal),
                Tapered => self.taper.propose(nominal),
                Clearance => self.propose_clearance(nominal, scope),
            }
            if to != Simple {
                // Der Vorschlag trägt eine Änderung weiter: Auch von hier aus gilt sie als neu.
                let on: Vec<_> = self.stale.iter().filter(|s| s.0 == from).copied().collect();
                for (_, k) in on {
                    self.mark_stale(to, k);
                }
            }
        }
        self.stale.retain(|(_, k)| *k != to && *k != from);
        if !self.chosen.contains(&to) {
            self.chosen.push(to);
        }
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

    /// Wechselt zwischen den Senkmaßen des Durchgangs und denen der übrigen Gewindetypen; beim
    /// ersten Mal gelten die jetzigen weiter.
    fn swap_sinks(&mut self, scope: &ParamScope) {
        let left = self.sink_numbers().map(|n| quiet(n, scope));
        if let Some(kept) = self.other_sinks.replace(left) {
            for (n, (value, formula)) in self.sink_numbers().into_iter().zip(kept) {
                *n = Num::new(n.key, value, formula, scope);
            }
        }
    }

    fn propose_clearance(&mut self, nominal: f64, scope: &ParamScope) {
        self.kept_screw = None;
        let mut c = self.clearance.clone();
        if let Some(size) = propose_clearance(c.standard, c.fastener, nominal) {
            c.size = size.to_string();
        }
        self.fill_clearance(c, true, scope);
    }

    /// Wählt die Schraube und füllt Durchmesser und, soweit belegt, die Senkung vor. Die Senkung
    /// hängt nicht an der Passung: Ändert sich nur sie, bleiben die eingetragenen Senkmaße. Eine
    /// unbekannte Schraube aus der Datei bringt ihre gespeicherten Maße mit; ändern sich an ihr
    /// nur Schraubenart oder Passung, bleiben die Maße, wie sie sind.
    pub(crate) fn set_clearance(&mut self, c: ClearanceChoice, scope: &ParamScope) {
        let old = &self.clearance;
        let head = |c: &ClearanceChoice| (c.standard, c.fastener, c.size.clone());
        let sinks = head(old) != head(&c);
        self.fill_clearance(c, sinks, scope);
    }

    fn fill_clearance(&mut self, c: ClearanceChoice, sinks: bool, scope: &ParamScope) {
        let old = std::mem::replace(&mut self.clearance, c);
        let c = &self.clearance;
        let Some(dims) = clearance(c.standard, c.fastener, &c.size, c.fit) else {
            let stored = self.stored_screw.as_ref().map(|k| &k.choice);
            let resized = (old.standard, &old.size) != (c.standard, &c.size);
            if resized && stored.is_some_and(|s| (s.standard, &s.size) == (c.standard, &c.size)) {
                let sizes = self.stored_screw.as_ref().map(|k| k.sizes.clone());
                self.set_screw_sizes(sizes.unwrap_or_default(), scope);
            }
            return;
        };
        self.clear_diameter.set_value(dims.diameter, scope);
        if !sinks {
            return;
        }
        if let Some((diameter, depth)) = dims.counterbore {
            self.bore_diameter.set_value(diameter, scope);
            self.bore_depth.set_value(depth, scope);
        }
        if let Some((diameter, angle)) = dims.countersink {
            self.sink_diameter.set_value(diameter, scope);
            self.sink_angle.set_value(angle, scope);
        }
    }

    /// Wechselt die Norm der Schraube: Dort gilt die letzte Wahl mit ihren Maßen (nach einer
    /// anderen Schraubenart deren Vorgabe, nach einer anderen Passung deren Durchmesser), sonst die
    /// Größe mit dem nächsten Nennmaß.
    pub(crate) fn set_clearance_standard(&mut self, s: ClearanceStandard, scope: &ParamScope) {
        if s == self.clearance.standard {
            return;
        }
        let nominal = self.nominal(scope);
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
                if let Some(size) = propose_clearance(s, c.fastener, nominal) {
                    c.size = size.to_string();
                }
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
            FieldKey::ZielVersatz => &self.target_offset,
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

    /// Die Passung ändert nur den Durchmesser, auch wenn sie bei der anderen Norm gewechselt hat.
    #[test]
    fn the_fit_changes_only_the_diameter() {
        let scope = ParamScope::default();
        let mut v = HoleValues::new(&scope);
        v.tap = HoleTapKind::Clearance;
        v.set_clearance(screw(Fastener::SocketHead, "M8", Fit::Normal), &scope);
        v.bore_diameter = Num::new(FieldKey::SenkDurchmesser, 21.0, Some("20+1".into()), &scope);
        v.set_clearance(screw(Fastener::SocketHead, "M8", Fit::Close), &scope);
        assert_eq!(v.clear_diameter.value, 8.4);
        assert_eq!(v.bore_diameter.formula.as_deref(), Some("20+1"));
        v.set_clearance_standard(ClearanceStandard::Asme, &scope);
        let inch = ClearanceChoice {
            fit: Fit::Normal,
            ..v.clearance.clone()
        };
        v.set_clearance(inch, &scope);
        v.set_clearance_standard(ClearanceStandard::Iso, &scope);
        assert_eq!(v.clearance.size, "M8");
        assert_eq!(v.clear_diameter.value, 9.0);
        assert_eq!(v.bore_diameter.formula.as_deref(), Some("20+1"));
    }

    /// Eine Schraube aus der Datei, die die Norm nicht kennt: Andere Schraubenart und Passung
    /// lassen die Maße stehen, erst eine andere Größe oder Norm bringt die gespeicherten zurück.
    #[test]
    fn head_and_fit_of_an_unknown_screw_keep_the_sizes() {
        let scope = ParamScope::default();
        let mut v = HoleValues::new(&scope);
        v.tap = HoleTapKind::Clearance;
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
        let mut v = HoleValues::new(&scope);
        for i in 0..20 {
            let d = 6.0 + f64::from(i);
            v.diameter.set_value(d, &scope);
            v.set_tap(Tapped, &scope);
            v.thread.propose(d + 3.0);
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
        let mut v = HoleValues::new(&scope);
        v.shape = HoleShapeKind::Counterbore;
        let own = Num::new(FieldKey::SenkDurchmesser, 25.0, Some("20+5".into()), &scope);
        v.bore_diameter = own.clone();
        v.sink_angle.set_value(82.0, &scope);
        v.set_tap(Clearance, &scope);
        assert_eq!(v.bore_diameter.value, 18.0);
        v.bore_diameter.set_value(19.0, &scope);
        v.set_tap(Simple, &scope);
        assert_eq!(v.bore_diameter, own);
        assert_eq!(v.sink_angle.value, 82.0);
        v.set_tap(Clearance, &scope);
        assert_eq!(v.bore_diameter.value, 19.0);
        // Vom Durchgang zum Gewinde zählen ebenfalls die eigenen Maße.
        v.set_tap(Tapped, &scope);
        assert_eq!(v.bore_diameter, own);
    }
}
