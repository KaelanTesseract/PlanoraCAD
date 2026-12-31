//! Kennungen ([`Id`]) und ihr Speicher ([`Arena`]).
//!
//! Jede Kennung aus einem Körper trägt neben ihrer Nummer einen **Stempel**: Er sagt, welcher
//! Speicher sie vergeben hat. Ein Speicher nimmt nur Kennungen an, die er selbst vergeben hat; eine
//! Kennung aus einem anderen Körper trifft nie still ein anderes Element ([`Arena::get`] gibt
//! `None`, `arena[id]` bricht ab, siehe [`crate::foreign`]).
//!
//! - **Kopie** (`clone`): Alle Elemente, die es beim Kopieren gab, sind unter ihren Kennungen in
//!   beiden erreichbar. Was danach angehängt wird, bekommt in der Kopie einen neuen Stempel: Hängen
//!   beide etwas an, sind das verschiedene Elemente mit gleicher Nummer.
//! - **Umgebauter Körper gleicher Nummerierung:** Er hat eigene Kennungen. Wer die alte Nummer
//!   meint, sagt das mit [`Arena::counterpart`].
//! - **Kennung nur aus einer Nummer** ([`Id::from_index`]): trägt keinen Stempel und wird wie
//!   bisher nur auf ihren Bereich geprüft. Für Nummern aus Dateien und für Skizzen, deren Speicher
//!   nicht stempelt ([`Arena::unstamped`]). Wer den Körper zur Hand hat, nimmt [`Arena::id_at`].
//!
//! Der Stempel zählt nicht bei Vergleich, Hash, Ordnung und Ausgabe: Reihenfolgen und Dateien
//! hängen nicht an ihm. Er entsteht aus einem Zähler je Programmlauf und wird nie gespeichert.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::ops::{Index, IndexMut};
use std::sync::atomic::{AtomicU32, Ordering as Atomic};

/// Stempel einer Kennung ohne Körper ([`Id::from_index`]).
const NO_STAMP: u32 = 0;

/// Ein neuer Stempel. Nach 2³² Speicherabschnitten beginnt der Zähler von vorn; dann könnte eine
/// Kennung aus einem vier Milliarden Abschnitte älteren Körper unerkannt bleiben.
fn new_stamp() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    loop {
        let stamp = NEXT.fetch_add(1, Atomic::Relaxed);
        if stamp != NO_STAMP {
            return stamp;
        }
    }
}

/// Typisierter Index in eine [`Arena`].
pub struct Id<T> {
    index: u32,
    stamp: u32,
    marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Id zu `index`, ohne Stempel: Kein Speicher erkennt sie als fremd. Ein Index über 32 Bit wird
    /// nicht abgeschnitten (aus 2³² + 3 würde sonst die 3 und träfe ein anderes Objekt), sondern
    /// wird zu `u32::MAX`, einer Id, die in keiner Arena liegt. Indizes aus Dateien prüft der
    /// Aufrufer mit [`Id::try_from_index`] und meldet den Fehler.
    pub fn from_index(index: usize) -> Self {
        Self {
            index: u32::try_from(index).unwrap_or(u32::MAX),
            stamp: NO_STAMP,
            marker: PhantomData,
        }
    }

    /// Id zu `index`, oder `None`, wenn der Index nicht in 32 Bit passt. Für Indizes aus Dateien
    /// und anderen fremden Quellen: Der Aufrufer meldet den Fehler, statt abzuschneiden.
    pub fn try_from_index(index: usize) -> Option<Self> {
        u32::try_from(index).ok().map(|index| Self {
            index,
            stamp: NO_STAMP,
            marker: PhantomData,
        })
    }

    pub fn index(self) -> usize {
        self.index as usize
    }

    /// Meinen beide dasselbe Element, nicht nur dieselbe Nummer? Für Listen, die ihre Kennungen
    /// selbst mitführen (Netz). Ohne Stempel zählt nur die Nummer.
    pub fn is_same(self, other: Self) -> bool {
        self == other
            && (self.stamp == other.stamp || self.stamp == NO_STAMP || other.stamp == NO_STAMP)
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Id<T> {}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}
impl<T> Eq for Id<T> {}
impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
    }
}
impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.index.cmp(&other.index)
    }
}
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.index)
    }
}

/// Ab der Nummer `from` tragen die Elemente eines Speichers diesen Stempel.
#[derive(Clone, Copy, PartialEq)]
struct Span {
    from: u32,
    stamp: u32,
}

/// Einfacher Speicher, der Elemente per [`Id`] adressiert.
pub struct Arena<T> {
    items: Vec<T>,
    /// Aufsteigend nach `from`, der erste beginnt bei 0. Leer: Der Speicher ist leer oder stempelt
    /// nicht.
    spans: Vec<Span>,
    /// Das nächste angehängte Element beginnt einen neuen Abschnitt: am Anfang, in einer Kopie und
    /// nach dem Kürzen.
    fresh: bool,
    stamped: bool,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            spans: Vec::new(),
            fresh: true,
            stamped: true,
        }
    }
}

impl<T: Clone> Clone for Arena<T> {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            spans: self.spans.clone(),
            fresh: true,
            stamped: self.stamped,
        }
    }
}

/// Ohne die Stempel: Zwei gleich gebaute Körper geben denselben Text.
impl<T: fmt::Debug> fmt::Debug for Arena<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arena").field("items", &self.items).finish()
    }
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Speicher, dessen Kennungen keinen Stempel tragen. Für Skizzen: Ihre Kennungen stehen in
    /// Dateien und gelten in jedem Stand derselben Skizze.
    pub fn unstamped() -> Self {
        Self {
            stamped: false,
            ..Self::default()
        }
    }

    pub fn push(&mut self, item: T) -> Id<T> {
        let index = self.items.len();
        if self.stamped && self.fresh {
            self.fresh = false;
            self.spans.push(Span {
                from: u32::try_from(index).unwrap_or(u32::MAX),
                stamp: new_stamp(),
            });
        }
        self.items.push(item);
        self.id(index)
    }

    /// Stempel des Elements `index`, das es geben muss.
    fn stamp_at(&self, index: usize) -> u32 {
        match self.spans.last() {
            None => NO_STAMP,
            Some(last) if last.from as usize <= index => last.stamp,
            Some(_) => {
                let after = self.spans.partition_point(|s| s.from as usize <= index);
                self.spans[after - 1].stamp
            }
        }
    }

    fn id(&self, index: usize) -> Id<T> {
        Id {
            stamp: self.stamp_at(index),
            ..Id::from_index(index)
        }
    }

    /// Kennung des Elements mit der Nummer `index`, oder `None`, wenn es keines gibt.
    pub fn id_at(&self, index: usize) -> Option<Id<T>> {
        (index < self.items.len()).then(|| self.id(index))
    }

    /// Wie [`Arena::id_at`] für eine Nummer, die hier gezählt wurde. Gibt es sie nicht, kommt eine
    /// Kennung, zu der auch hier nichts gehört.
    pub fn nth(&self, index: usize) -> Id<T> {
        self.id_at(index).unwrap_or(Id::from_index(index))
    }

    /// Kennung des Elements, das hier dieselbe Nummer hat wie `id` in einem anderen Körper. Nur
    /// für Körper, die nachweislich gleich nummeriert sind (umgebaut, ohne etwas auszulassen oder
    /// umzuordnen). Gibt es die Nummer hier nicht, kommt `id` unverändert zurück und gilt weiter
    /// als fremd.
    pub fn counterpart(&self, id: Id<T>) -> Id<T> {
        self.id_at(id.index()).unwrap_or(id)
    }

    /// Gehört `id` zu diesem Speicher? Eine Kennung ohne Stempel gehört dazu, wenn es ihre Nummer
    /// gibt.
    pub fn contains(&self, id: Id<T>) -> bool {
        let index = id.index();
        index < self.items.len() && {
            let stamp = self.stamp_at(index);
            id.stamp == stamp || id.stamp == NO_STAMP || stamp == NO_STAMP
        }
    }

    /// Gelten alle Kennungen des einen Speichers auch im anderen? Gleich gebaute Körper aus zwei
    /// Rechnungen haben gleiche Nummern, aber verschiedene Kennungen.
    pub fn same_ids(&self, other: &Self) -> bool {
        self.items.len() == other.items.len() && self.spans == other.spans
    }

    /// Element zu `id`, oder `None`, wenn die Id nicht zu dieser Arena gehört.
    pub fn get(&self, id: Id<T>) -> Option<&T> {
        self.items.get(id.index()).filter(|_| self.contains(id))
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Kürzt auf die ersten `len` Elemente (Zurücknehmen frisch angehängter Elemente; Ids ab
    /// `len` gelten danach nicht mehr, auch nicht für später angehängte Elemente).
    pub fn truncate(&mut self, len: usize) {
        if len < self.items.len() {
            self.items.truncate(len);
            self.spans.retain(|s| (s.from as usize) < len);
            self.fresh = true;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        self.items
            .iter()
            .enumerate()
            .map(|(i, item)| (self.id(i), item))
    }
}

impl<T> Index<Id<T>> for Arena<T> {
    type Output = T;
    #[track_caller]
    fn index(&self, id: Id<T>) -> &T {
        if !self.contains(id) {
            let caller = std::panic::Location::caller();
            crate::foreign::raise::<T>(id.index(), self.items.len(), caller);
        }
        &self.items[id.index()]
    }
}

impl<T> IndexMut<Id<T>> for Arena<T> {
    #[track_caller]
    fn index_mut(&mut self, id: Id<T>) -> &mut T {
        if !self.contains(id) {
            let caller = std::panic::Location::caller();
            crate::foreign::raise::<T>(id.index(), self.items.len(), caller);
        }
        &mut self.items[id.index()]
    }
}
