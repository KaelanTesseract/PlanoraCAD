//! Abgedockte Fenster: Plätze, Zustand je Platz, Monitorprüfung und Umrechnung zwischen
//! Punkten (egui) und physischen Pixeln (config.json).

use crate::theme;
use planora_project::config::{Config, DetachedWindow};
use std::collections::BTreeMap;
use std::path::Path;

mod contents;
mod decide;
mod front;
mod keys;
mod monitor;
mod place;
mod state;
mod strip;
mod window;

use contents::*;
pub use decide::*;
pub use front::*;
pub use keys::*;
pub use monitor::*;
pub use place::*;
pub use state::*;
use strip::*;
pub use window::*;

/// Id der Sperre des Dokuments in den Daten des Kontexts ([`set_document_locked`]).
fn document_lock_id() -> egui::Id {
    egui::Id::unique("planora_dokument_gesperrt")
}

/// Sperrt (oder entsperrt) den Inhalt aller abgedockten Fenster, etwa solange Verbund-Körper
/// im Hintergrund entstehen ([`crate::compound_build`]). Gilt ab dem nächsten gezeichneten Fenster.
pub fn set_document_locked(ctx: &egui::Context, locked: bool) {
    ctx.data_mut(|d| d.insert_temp(document_lock_id(), locked));
}

/// Ist der Inhalt der abgedockten Fenster gesperrt ([`set_document_locked`])?
pub fn document_locked(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(document_lock_id()).unwrap_or(false))
}

#[cfg(test)]
mod tests;
