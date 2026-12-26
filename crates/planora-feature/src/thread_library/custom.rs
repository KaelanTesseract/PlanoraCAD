//! Eigene Gewinde: Einträge des Nutzers mit fertigen Maßen in mm, geprüft und zum Nachschlagen
//! sortiert.

use super::{EPS, ThreadDims};
use crate::compute::MAX_COORD_MM;
use std::collections::{HashMap, HashSet};

/// So viele eigene Einträge nimmt die Bibliothek höchstens auf.
pub const MAX_CUSTOM_THREADS: usize = 2000;
/// Längste Bezeichnung und Klasse eines Gewindes (Zeichen), auch in der Datei.
pub const MAX_THREAD_NAME_CHARS: usize = 200;

/// Maße einer Klasse auf der Innen- oder Außenseite.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomClass {
    pub name: String,
    pub major: f64,
    pub pitch_diameter: f64,
    pub minor: f64,
}

/// Ein eigenes Gewinde. Leerraum am Rand der Namen zählt nicht.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomThread {
    pub size: String,
    pub designation: String,
    pub nominal: f64,
    pub pitch: f64,
    pub external: Vec<CustomClass>,
    pub internal: Vec<CustomClass>,
}

/// Warum ein eigener Eintrag nicht in die Bibliothek kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomFault {
    /// Ein Name fehlt, oder der Eintrag hat keine Klasse.
    Empty,
    /// Ein Name hat mehr als [`MAX_THREAD_NAME_CHARS`] Zeichen.
    TooLong,
    /// Ein Maß ist nicht endlich, nicht größer als 0 oder größer als der Arbeitsbereich.
    Number,
    /// Nicht Kern < Flanke < Außen oder nicht Steigung < Nenndurchmesser.
    Order,
    /// Die Bezeichnung oder eine Klasse derselben Seite gibt es schon.
    Duplicate,
    /// Die Bibliothek hat schon [`MAX_CUSTOM_THREADS`] eigene Einträge.
    TooMany,
}

impl CustomThread {
    /// Prüft den Eintrag für sich; ob es die Bezeichnung schon gibt, weiß erst die Bibliothek.
    pub fn check(&self) -> Result<(), CustomFault> {
        let sides = [&self.external, &self.internal];
        let classes = || sides.into_iter().flatten();
        let names = || {
            let own = [&self.size, &self.designation].into_iter();
            own.chain(classes().map(|c| &c.name))
        };
        if classes().next().is_none() || names().any(|n| n.trim().is_empty()) {
            return Err(CustomFault::Empty);
        }
        if names().any(|n| n.trim().chars().count() > MAX_THREAD_NAME_CHARS) {
            return Err(CustomFault::TooLong);
        }
        let good = |v: f64| v > 0.0 && v <= MAX_COORD_MM;
        let good_class = |c: &CustomClass| good(c.major) && good(c.pitch_diameter) && good(c.minor);
        if !(good(self.nominal) && good(self.pitch) && classes().all(good_class)) {
            return Err(CustomFault::Number);
        }
        let below = |a: f64, b: f64| b - a > EPS;
        let ordered =
            |c: &CustomClass| below(c.minor, c.pitch_diameter) && below(c.pitch_diameter, c.major);
        if !(below(self.pitch, self.nominal) && classes().all(ordered)) {
            return Err(CustomFault::Order);
        }
        for side in sides {
            let mut seen = HashSet::new();
            if !side.iter().all(|c| seen.insert(c.name.trim())) {
                return Err(CustomFault::Duplicate);
            }
        }
        Ok(())
    }

    fn side(&self, internal: bool) -> &[CustomClass] {
        if internal {
            &self.internal
        } else {
            &self.external
        }
    }

    fn trimmed(mut self) -> CustomThread {
        let classes = self.external.iter_mut().chain(&mut self.internal);
        let names = [&mut self.size, &mut self.designation]
            .into_iter()
            .chain(classes.map(|c| &mut c.name));
        for name in names {
            *name = name.trim().to_string();
        }
        self
    }
}

/// Die gültigen Einträge in ihrer Reihenfolge und was daraus zum Nachschlagen folgt.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct CustomTable {
    entries: Vec<CustomThread>,
    /// Bezeichnung → Platz in `entries`.
    by_designation: HashMap<String, usize>,
    /// Größe → Plätze in `entries`.
    by_size: HashMap<String, Vec<usize>>,
    /// Aufsteigend nach Nenndurchmesser; er stammt vom ersten Eintrag der Größe.
    sizes: Vec<(String, f64)>,
    external: Vec<String>,
    internal: Vec<String>,
}

impl CustomTable {
    pub(super) fn new(list: Vec<CustomThread>) -> (CustomTable, Vec<(usize, CustomFault)>) {
        let mut table = CustomTable::default();
        let mut faults = Vec::new();
        for (i, thread) in list.into_iter().enumerate() {
            if let Err(fault) = table.add(thread) {
                faults.push((i, fault));
            }
        }
        table.sizes.sort_by(|a, b| a.1.total_cmp(&b.1));
        table.external = table.class_union(false);
        table.internal = table.class_union(true);
        (table, faults)
    }

    fn add(&mut self, thread: CustomThread) -> Result<(), CustomFault> {
        thread.check()?;
        let thread = thread.trimmed();
        if self.by_designation.contains_key(&thread.designation) {
            return Err(CustomFault::Duplicate);
        }
        let place = self.entries.len();
        if place >= MAX_CUSTOM_THREADS {
            return Err(CustomFault::TooMany);
        }
        self.by_designation
            .insert(thread.designation.clone(), place);
        let same_size = self.by_size.entry(thread.size.clone()).or_default();
        if same_size.is_empty() {
            self.sizes.push((thread.size.clone(), thread.nominal));
        }
        same_size.push(place);
        self.entries.push(thread);
        Ok(())
    }

    /// Klassennamen aller Einträge, jeder einmal, in der Reihenfolge des ersten Auftretens.
    fn class_union(&self, internal: bool) -> Vec<String> {
        let mut seen = HashSet::new();
        let all = self.entries.iter().flat_map(|t| t.side(internal));
        all.map(|c| &c.name)
            .filter(|n| seen.insert(*n))
            .cloned()
            .collect()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn sizes(&self) -> &[(String, f64)] {
        &self.sizes
    }

    pub(super) fn designations(&self, size: &str) -> Vec<String> {
        let places = self.by_size.get(size).into_iter().flatten();
        places
            .map(|&i| self.entries[i].designation.clone())
            .collect()
    }

    pub(super) fn classes(&self, internal: bool) -> &[String] {
        if internal {
            &self.internal
        } else {
            &self.external
        }
    }

    /// Klassen einer Bezeichnung in der Reihenfolge ihres Eintrags.
    pub(super) fn classes_of(&self, designation: &str, internal: bool) -> Vec<String> {
        let place = self.by_designation.get(designation);
        let classes = place
            .into_iter()
            .flat_map(|&i| self.entries[i].side(internal));
        classes.map(|c| c.name.clone()).collect()
    }

    /// Je Größe, aufsteigend: ihr Nenndurchmesser und der erste Eintrag mit einer Klasse auf der
    /// Seite `internal`, dazu diese Klasse. Größen ohne solchen Eintrag fehlen.
    pub(super) fn regular(
        &self,
        internal: bool,
    ) -> impl Iterator<Item = (f64, &CustomThread, &CustomClass)> {
        self.sizes.iter().filter_map(move |(size, nominal)| {
            let mut threads = self.by_size[size].iter().map(|&i| &self.entries[i]);
            threads.find_map(|t| Some((*nominal, t, t.side(internal).first()?)))
        })
    }

    pub(super) fn dims(
        &self,
        designation: &str,
        class: &str,
        internal: bool,
    ) -> Option<ThreadDims> {
        let thread = &self.entries[*self.by_designation.get(designation)?];
        let c = thread.side(internal).iter().find(|c| c.name == class)?;
        Some(ThreadDims {
            major: c.major,
            pitch_diameter: c.pitch_diameter,
            minor: c.minor,
            pitch: thread.pitch,
        })
    }
}
