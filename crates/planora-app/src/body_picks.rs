//! Wahl ganzer Körper für ein Fenster (TP 13 Etappe 3): Klicks in der Ansicht und Zeilen des
//! Browsers, dazu die Hervorhebung.

use crate::msg::Msg;
use crate::state::{AppState, IncludePick, mesh_locked_hint};
use planora_feature::BodyRef;
use planora_render::Pick;

/// Holt die im Browser gewählten Körper für ein Fenster ab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrowserBody {
    /// Was beim Öffnen schon gewählt war, ist keine Wahl für das Fenster.
    started: bool,
}

impl BrowserBody {
    /// Der Körper, den der Nutzer seit dem letzten Bild im Browser gewählt hat.
    pub fn take(&mut self, state: &mut AppState) -> Option<usize> {
        let picked = state.selected_body;
        if picked.is_some() {
            // Gleich wieder frei: Ein zweiter Klick auf denselben Körper zählt auch.
            state.set_selection(None);
            state.selected_body = None;
        }
        let first = !std::mem::replace(&mut self.started, true);
        picked.filter(|_| !first)
    }
}

/// Der Körper zu einem Treffer der Ansicht.
pub fn body_of(pick: Pick) -> Option<usize> {
    match pick {
        Pick::Face(at) => Some(at.body),
        Pick::Body(b) => Some(b),
        _ => None,
    }
}

/// Bezug auf den Körper `index` der Ansicht; Netzkörper lassen sich nicht wählen.
pub fn source_of(state: &AppState, index: usize) -> Result<BodyRef, Msg> {
    if state.is_mesh(index) {
        return Err(Msg::Raw(mesh_locked_hint()));
    }
    let body = state.bodies.get(index);
    body.map(|b| b.source)
        .ok_or_else(|| crate::msg!("state-body-not-found"))
}

/// Nimmt die gewählten Körper der Ansicht als Vorauswahl, in der Reihenfolge der Wahl; eine
/// gewählte Fläche steht für ihren Körper. Die Auswahl der Ansicht ist danach leer.
pub fn from_selection(state: &mut AppState) -> Vec<BodyRef> {
    let items = state.selection.items().iter().filter_map(|p| body_of(*p));
    let all: Vec<usize> = items.chain(state.selected_body).collect();
    let mut out: Vec<BodyRef> = Vec::new();
    for index in all {
        if let Ok(b) = source_of(state, index)
            && !out.contains(&b)
        {
            out.push(b);
        }
    }
    state.set_selection(None);
    state.selected_body = None;
    out
}

/// Hervorhebung: alle Flächen des Körpers.
pub fn marks_of(state: &AppState, body: BodyRef) -> Vec<IncludePick> {
    let Some(index) = state.body_index(body) else {
        return Vec::new();
    };
    let faces = state.bodies[index].solid.faces.iter();
    faces.map(|(f, _)| IncludePick::Face(index, f)).collect()
}

/// Text eines Felds: Name des einen Körpers, sonst die Anzahl.
pub fn bodies_text(state: &AppState, bodies: &[BodyRef]) -> String {
    match bodies {
        [] => planora_i18n::tr!("extrude-slot-empty"),
        [one] => state.body_ref_name(*one),
        more => planora_i18n::tr!("shell-picked-bodies", n = more.len()),
    }
}
