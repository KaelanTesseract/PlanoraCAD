//! Zwischenspeicher für aufgelöste Richtungsbezüge (Entformung 10g, Task 5): Flächen- und
//! Kantenbezüge sind teuer aufzulösen (Flächensuche, Prüfpunkte) und werden je Bild mehrfach
//! gebraucht (Zuordnung, Browserzeilen, Eigenschaften).

use crate::state::AppState;
use planora_feature::{DirectionRef, resolve_direction};
use planora_math::DVec3;
use std::cell::RefCell;

/// Stand, an dem die Einträge gelten: Körperstand und Zahl der Dokumentänderungen (beide ändern
/// sich bei Bearbeiten, Rückgängig und Zurückrollen).
type Key = (u64, u64);

/// Aufgelöste Richtungen (ohne Umkehr) je Bezug am Stand `key`.
#[derive(Default)]
pub struct DirectionCache {
    inner: RefCell<Inner>,
}

#[derive(Default)]
struct Inner {
    key: Option<Key>,
    entries: Vec<(DirectionRef, Option<DVec3>)>,
    /// Zahl der echten Auflösungen (für Tests).
    misses: usize,
}

impl DirectionCache {
    /// Zahl der echten Auflösungen seit dem Anlegen.
    pub fn misses(&self) -> usize {
        self.inner.borrow().misses
    }
}

/// Die Richtung des Bezugs `r` am aktuellen Stand (ohne Umkehr; die Umkehr wendet der Aufrufer
/// an); `None`, wenn er sich nicht auflöst. Je Stand nur einmal gerechnet.
pub fn resolved_direction(state: &AppState, r: &DirectionRef) -> Option<DVec3> {
    let key = (state.bodies_revision, state.document.edit_count());
    let mut c = state.direction_cache.inner.borrow_mut();
    if c.key != Some(key) {
        c.key = Some(key);
        c.entries.clear();
    }
    if let Some((_, v)) = c.entries.iter().find(|(e, _)| e == r) {
        return *v;
    }
    let solids = crate::plane_dialog::solids(state);
    let v = resolve_direction(&state.document, r, &solids, &state.kernel.tolerance).ok();
    c.misses += 1;
    c.entries.push((r.clone(), v));
    v
}
