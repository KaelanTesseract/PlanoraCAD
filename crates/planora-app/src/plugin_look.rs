//! Anzeige der Plug-in-Körper (Vertrag 0.6, Etappe 6 Task 12): Farbe in der Ansicht, Unterordner
//! und Hinweis im Baum, Symbol im Verlauf und die Angaben, die der Nutzer in den Eigenschaften
//! ändert (Farbe, Ordner, Bemerkung; Festlegung 4: jede Änderung ist ein Rückgängig-Schritt und
//! setzt das Nutzer-Merkmal des Werts).
//!
//! Das Symbol eines Plug-ins ist die Datei `icons/plugin.png` seines Pakets (mit den üblichen
//! Varianten `-dark`, `@2x`, siehe [`crate::plugin_icons`]); fehlt sie, zeichnet das Programm ein
//! allgemeines Plug-in-Symbol ([`crate::icons::paint_plugin_icon`]).

use crate::plugin_icons::Icon;
use crate::state::AppState;
use crate::state::BodyKind;
use crate::workspace::Workspace;
use egui::Color32;
use planora_feature::{FeatureId, PluginBody, PluginRecipe};
use planora_i18n::tr;
use planora_plugin_host::EntryState;
use std::collections::{BTreeMap, BTreeSet};

/// Schlüssel des Plug-in-Symbols im Ordner `icons/` des Pakets.
pub const PLUGIN_ICON_KEY: &str = "plugin";

/// Die Art des Körpers zu einer Bauanleitung (für Symbol und Art in der Ansicht).
pub fn recipe_kind(recipe: &PluginRecipe) -> BodyKind {
    match recipe {
        PluginRecipe::Extrude { .. } => BodyKind::Extrusion,
        PluginRecipe::Revolve { .. } => BodyKind::Revolution,
        PluginRecipe::Step { .. } => BodyKind::Step,
        PluginRecipe::Mesh { .. } => BodyKind::Mesh,
        // Verbund: Ergebnis mehrerer Boolescher Schritte.
        PluginRecipe::Compound(_) => BodyKind::Combined,
    }
}

/// Farbe `0xRRGGBBAA` als sRGB-Werte (0..1) für die Szene.
pub fn rgba(c: u32) -> [f32; 4] {
    let [r, g, b, a] = c.to_be_bytes();
    [r, g, b, a].map(|v| f32::from(v) / 255.0)
}

/// Farbe `0xRRGGBBAA` als egui-Farbe.
pub fn color32(c: u32) -> Color32 {
    let [r, g, b, a] = c.to_be_bytes();
    crate::theme::color_from_rgba(r, g, b, a)
}

/// sRGB-Werte (0..1) als `0xRRGGBBAA`.
pub fn rgba_u32(c: [f32; 4]) -> u32 {
    u32::from_be_bytes(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// Die egui-Farbe als `0xRRGGBBAA`.
pub fn color_u32(c: Color32) -> u32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    u32::from_be_bytes([r, g, b, a])
}

/// Was die Oberfläche über den Besitzer von Plug-in-Körpern weiß.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnerState {
    /// Das Plug-in läuft (nicht installiert, aus, ausgefallen oder noch lädt: `false`).
    pub running: bool,
    /// Der Name des installierten Plug-ins; `None`, wenn es nicht installiert ist.
    pub name: Option<String>,
    /// Das Symbol des Plug-ins (nur eines laufenden).
    pub icon: Option<Icon>,
}

/// Frischt [`AppState::plugin_owners`] des aktiven Tabs auf: für jeden Besitzer von Plug-in-Körpern
/// im Dokument, ob sein Plug-in läuft, wie es heißt und welches Symbol es hat. Je Bild
/// aufgerufen; geändert wird nur bei einem anderen Stand.
pub fn refresh_owners(ws: &mut Workspace) {
    let owners: BTreeSet<String> = ws
        .active_tab()
        .state
        .document
        .plugin_bodies()
        .into_iter()
        .map(|(_, b)| b.owner.clone())
        .collect();
    let mut now = BTreeMap::new();
    for id in owners {
        let running = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == id && e.state == EntryState::Running);
        let name = ws
            .plugins
            .entry(&id)
            .is_some()
            .then(|| ws.plugins.plugin_name(&id));
        let icon = if running {
            ws.plugins.icons.get(&ws.plugins.host, &id, PLUGIN_ICON_KEY)
        } else {
            None
        };
        now.insert(
            id,
            OwnerState {
                running,
                name,
                icon,
            },
        );
    }
    let state = &mut ws.active_tab_mut().state;
    if state.plugin_owners != now {
        state.plugin_owners = now;
    }
}

/// Der Name des Plug-ins für Hinweise: der des installierten, sonst der beim letzten Schreiben
/// gespeicherte, zuletzt die Kennung.
pub fn owner_name(state: &AppState, body: &PluginBody) -> String {
    state
        .plugin_owners
        .get(&body.owner)
        .and_then(|o| o.name.clone())
        .or_else(|| (!body.owner_name.trim().is_empty()).then(|| body.owner_name.clone()))
        .unwrap_or_else(|| body.owner.clone())
}

/// Läuft das Plug-in, dem der Körper gehört?
pub fn owner_runs(state: &AppState, body: &PluginBody) -> bool {
    state
        .plugin_owners
        .get(&body.owner)
        .is_some_and(|o| o.running)
}

/// Der Hinweis an einem Körper, dessen Plug-in nicht läuft (Tooltip der Zeile im Baum); `None`,
/// solange das Plug-in läuft.
pub fn missing_hint(state: &AppState, body: &PluginBody) -> Option<String> {
    (!owner_runs(state, body)).then(|| {
        tr!(
            "plugin-body-owner-missing-tooltip",
            name = owner_name(state, body)
        )
    })
}

/// Der Ordner des Körpers im Baum (ohne Leerraum an den Enden); `None` ohne Ordner.
pub fn folder_of(body: &PluginBody) -> Option<&str> {
    body.folder
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
}

/// Was der Nutzer an einem Plug-in-Körper ändert.
#[derive(Clone, Debug, PartialEq)]
pub enum LookEdit {
    /// Neue Farbe (`0xRRGGBBAA`); `None` heißt „Vorgabe“.
    Color(Option<u32>),
    /// Neuer Ordner; leer heißt kein Ordner.
    Folder(String),
    /// Neue Bemerkung; leer heißt keine.
    Note(String),
}

/// Name des Rückgängig-Schritts einer Änderung des Aussehens.
pub fn look_label() -> String {
    tr!("undo-plugin-body-look")
}

/// Wendet eine Änderung des Nutzers auf den Plug-in-Körper `id` an: ein Rückgängig-Schritt, über
/// [`planora_feature::Document::set_plugin_body_look`] (das Nutzer-Merkmal von Farbe und Ordner
/// setzt es selbst). Ohne Änderung geschieht nichts. Bei einer Ablehnung (Grenze, falsche Art)
/// bleibt das Dokument unverändert und die Meldung steht in der Statuszeile.
pub fn apply_look(state: &mut AppState, id: FeatureId, edit: LookEdit) -> Result<(), String> {
    let Some(b) = state.document.plugin_body(id) else {
        return state.fail(tr!("plugin-look-no-plugin-body"));
    };
    let (mut color, mut folder, mut note) = (b.color, b.folder.clone(), b.note.clone());
    let text = |t: String| (!t.trim().is_empty()).then_some(t);
    match edit {
        LookEdit::Color(c) => color = c,
        LookEdit::Folder(f) => folder = text(f.trim().to_string()),
        LookEdit::Note(n) => note = text(n),
    }
    let before = state.document.edit_count();
    match state.document.set_plugin_body_look(id, color, folder, note) {
        Ok(()) => {
            if state.document.edit_count() != before {
                state.undo_label_hint = Some(look_label);
                state.rebuild_scene();
            }
            Ok(())
        }
        Err(e) => state.fail(e.to_string()),
    }
}
