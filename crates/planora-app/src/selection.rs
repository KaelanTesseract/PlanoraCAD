//! Auswahl der 3D-Ansicht (TP 8): geordnete Liste gewählter Elemente ohne Doppelte.
//! Das zuletzt neu hinzugefügte Element ist das Hauptelement (`primary`).

use planora_render::Pick;

/// Wie ein Klick oder Fensterergebnis die Auswahl verändert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    /// Ersetzt die Auswahl.
    Replace,
    /// Fügt hinzu (Umschalt), entfernt nie.
    Add,
    /// Schaltet jedes Element um (Strg).
    Toggle,
}

impl SelectMode {
    /// Strg gewinnt vor Umschalt; ohne beides ersetzt die Auswahl.
    pub fn from_modifiers(ctrl: bool, shift: bool) -> SelectMode {
        if ctrl {
            SelectMode::Toggle
        } else if shift {
            SelectMode::Add
        } else {
            SelectMode::Replace
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    items: Vec<Pick>,
}

impl Selection {
    pub fn new() -> Self {
        Self::default()
    }

    /// Zuletzt hinzugefügtes Element.
    pub fn primary(&self) -> Option<Pick> {
        self.items.last().copied()
    }

    pub fn items(&self) -> &[Pick] {
        &self.items
    }

    pub fn contains(&self, pick: &Pick) -> bool {
        self.items.contains(pick)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Ersetzt die Auswahl durch höchstens ein Element.
    pub fn set_single(&mut self, pick: Option<Pick>) {
        self.items.clear();
        self.items.extend(pick);
    }

    /// Hängt `pick` an, falls neu; ein vorhandenes behält seinen Platz.
    pub fn add(&mut self, pick: Pick) {
        if !self.contains(&pick) {
            self.items.push(pick);
        }
    }

    /// Entfernt `pick`, falls vorhanden, sonst fügt es an.
    pub fn toggle(&mut self, pick: Pick) {
        if self.contains(&pick) {
            self.remove(&pick);
        } else {
            self.items.push(pick);
        }
    }

    pub fn remove(&mut self, pick: &Pick) {
        self.items.retain(|p| p != pick);
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Pick) -> bool) {
        self.items.retain(|p| keep(p));
    }

    /// Wendet das Ergebnis eines Klicks oder Fensters nach `mode` an.
    pub fn apply(&mut self, picks: &[Pick], mode: SelectMode) {
        match mode {
            SelectMode::Replace => {
                self.items.clear();
                for p in picks {
                    self.add(*p);
                }
            }
            SelectMode::Add => picks.iter().for_each(|p| self.add(*p)),
            SelectMode::Toggle => {
                // Gegen den Stand vor dem Umschalten prüfen, damit Doppelte im Ergebnis
                // nicht doppelt umschalten.
                let before = self.items.clone();
                let mut seen: Vec<Pick> = Vec::new();
                for p in picks {
                    if seen.contains(p) {
                        continue;
                    }
                    seen.push(*p);
                    if before.contains(p) {
                        self.remove(p);
                    } else {
                        self.items.push(*p);
                    }
                }
            }
        }
    }
}
