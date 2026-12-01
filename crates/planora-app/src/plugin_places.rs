//! Plätze für Plug-in-Befehle (Vertrag 0.4, `command.places`): am Ende der Menüs „Erzeugen“,
//! „Einfügen“ und „Prüfen“, in den Gruppen der Modell-Leiste und im Kontextmenü eines Körpers
//! im Baum. Ohne Plug-in-Befehle an einem Platz ändert sich dort nichts (keine Trennlinie, kein
//! Eintrag). Jeder Aufruf läuft über [`crate::plugin_document::run_command_in`] (ein Befehl,
//! ein Rückgängig-Schritt) und reicht den angemeldeten Arbeitsbereich des Befehls durch; der
//! Arbeitsbereich wird nicht gewechselt. Ein Befehl mit Arbeitsbereich steht nur da, solange sein
//! Arbeitsbereich gezeigt wird (wie in Fusion).

use crate::icons::{self, Icon as FontIcon, IconSource};
use crate::keymap::{Binding, text};
use crate::plugin_icons::{self, Icon};
use crate::state::AppState;
use crate::theme;
use crate::workspace::Workspace;
use egui::{Atom, Button, RichText, vec2};
use planora_feature::FeatureId;
use planora_i18n::tr;
use planora_plugin_host::PluginCommand;
use planora_plugin_host::command_places::CommandPlace;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::runtime::CommandContext;

/// Die Befehle eines Plug-ins an einem Platz.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedGroup {
    /// Kennung des Plug-ins.
    pub plugin: String,
    /// Anzeigename des Plug-ins.
    pub name: String,
    pub commands: Vec<PluginCommand>,
}

/// Ein Befehl am Platz `tree.body` für das Kontextmenü eines Körpers, je Bild aufgefrischt
/// ([`refresh`]); der Baum sieht nur den Zustand ([`AppState::plugin_body_commands`]).
#[derive(Clone, Debug, PartialEq)]
pub struct BodyEntry {
    pub plugin: String,
    /// Anzeigename des Plug-ins (Name des Untermenüs bei mehreren Befehlen).
    pub name: String,
    pub command: String,
    pub label: String,
    pub icon: Option<Icon>,
    /// Warum der Eintrag gesperrt ist (`None`: wählbar).
    pub locked: Option<String>,
}

/// Wunsch aus dem Kontextmenü eines Körpers: Plug-in, Befehl und Körper (sein Ersteller).
pub type BodyRequest = (String, String, FeatureId);

/// Die Plätze der Leiste, die es gibt: `ToolbarInspect` hat keine Gruppe „Prüfen“ und fällt auf
/// das Menü „Prüfen“ zurück.
pub fn effective(place: CommandPlace) -> CommandPlace {
    match place {
        CommandPlace::ToolbarInspect => CommandPlace::MenuInspect,
        p => p,
    }
}

/// Steht der Befehl an `place` (für „Prüfen“ auch mit dem Rückfall der Leiste)? Ein Befehl mit
/// beiden Plätzen steht dort nur einmal, denn die Prüfung ist eine einzige.
fn at(c: &PluginCommand, place: CommandPlace) -> bool {
    match effective(place) {
        CommandPlace::MenuInspect => c
            .places
            .iter()
            .any(|p| matches!(p, CommandPlace::MenuInspect | CommandPlace::ToolbarInspect)),
        p => c.places.contains(&p),
    }
}

/// Gehört der Befehl zum gezeigten Arbeitsbereich? Ein Befehl ohne Arbeitsbereich gilt überall;
/// einer mit Arbeitsbereich nur, solange dieser die Arbeitsfläche des aktiven Tabs ist (wie in
/// Fusion gehören Menüs und Leisten zum aktiven Arbeitsbereich, Handtest F1/F2).
fn in_shown_workspace(c: &PluginCommand, shown: Option<&(String, String)>) -> bool {
    match &c.workspace {
        None => true,
        Some(w) => shown.is_some_and(|(p, s)| *p == c.plugin && s == w),
    }
}

/// Der Plug-in-Arbeitsbereich, den der aktive Tab zeigt: (Plug-in, Arbeitsbereich).
fn shown_workspace(ws: &Workspace) -> Option<(String, String)> {
    match ws.active_tab().state.drawing_ui.area {
        crate::drawing_state::WorkArea::Plugin(w) => crate::canvas::registry::name(w),
        _ => None,
    }
}

/// Die Plug-in-Befehle an `place`, gruppiert nach Plug-in, in Anmeldereihenfolge; Befehle eines
/// anderen als des gezeigten Arbeitsbereichs fehlen ([`in_shown_workspace`]); das Menü
/// „Zusatzmodule“ bleibt, wie es ist (dort stehen alle).
pub fn commands_at(ws: &Workspace, place: CommandPlace) -> Vec<PlacedGroup> {
    let mut groups: Vec<PlacedGroup> = Vec::new();
    let shown = shown_workspace(ws);
    for c in ws.plugins.host.commands().into_iter().filter(|c| {
        at(c, place) && (place == CommandPlace::MenuAddins || in_shown_workspace(c, shown.as_ref()))
    }) {
        match groups.iter_mut().find(|g| g.plugin == c.plugin) {
            Some(g) => g.commands.push(c),
            None => groups.push(PlacedGroup {
                name: ws.plugins.plugin_name(&c.plugin),
                plugin: c.plugin.clone(),
                commands: vec![c],
            }),
        }
    }
    groups
}

/// Das Symbol des Befehls aus dem Zwischenspeicher (nie von der Platte je Bild).
pub(crate) fn icon_of(ws: &Workspace, c: &PluginCommand) -> Option<Icon> {
    let key = c.icon.as_deref()?;
    ws.plugins.icons.get(&ws.plugins.host, &c.plugin, key)
}

/// Die Taste des Befehls aus der Belegung (leer ohne Taste).
fn key_hint(ws: &Workspace, c: &PluginCommand) -> String {
    ws.keymap
        .plugin_bindings(&c.full_id)
        .iter()
        .find_map(|b| match b {
            Binding::Key(k) => Some(text::chord_text(k)),
            Binding::Modifier(m) => Some(text::modifier_tap_text(*m)),
            Binding::Mouse(_) => None,
        })
        .unwrap_or_default()
}

/// Warum Plug-ins das Dokument gerade nicht ändern dürfen (alte Version, offene Skizze, laufender
/// Wahlmodus, Export): Menüs und Leiste sind dann wie die eingebauten Einträge gesperrt.
pub fn lock(ws: &Workspace) -> Option<String> {
    ws.active_tab().plugin_block()
}

/// Führt die Wahl aus einem Menü oder der Leiste aus, mit dem angemeldeten Arbeitsbereich des
/// Befehls als Kontext.
pub fn run(ws: &mut Workspace, plugin: &str, command: &str) {
    let workspace = ws
        .plugins
        .host
        .commands()
        .into_iter()
        .find(|c| c.plugin == plugin && c.command == command)
        .and_then(|c| c.workspace);
    let ctx = CommandContext {
        workspace,
        target: None,
    };
    crate::plugin_document::run_command_in(ws, plugin, command, ctx);
}

/// Das Symbol zeichnen: die Textur des Plug-ins (unverfärbt) oder das Vorgabesymbol.
fn paint_icon(
    ui: &egui::Ui,
    rect: egui::Rect,
    texture: Option<&egui::TextureHandle>,
    active: bool,
    enabled: bool,
) {
    match texture {
        Some(t) => {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            // Unverfärbt: das Symbol des Plug-ins behält seine Farben (gesperrt blass).
            let white: egui::Color32 = egui::Rgba::WHITE.into();
            let tint = if enabled {
                white
            } else {
                white.gamma_multiply(0.45)
            };
            ui.painter().image(t.id(), rect, uv, tint);
        }
        None => icons::paint_source(
            ui.painter(),
            rect,
            IconSource::Font(FontIcon::File),
            icons::stroke_color(ui.visuals().dark_mode, active),
        ),
    }
}

/// Menüeintrag mit Symbol, Beschriftung und rechtsbündig der Taste.
///
/// `ident` unterscheidet den Eintrag von anderen mit gleicher Beschriftung (Plug-in und Befehl):
/// die Bedienkennung hängt nicht von der Beschriftung ab (E4-007).
pub(crate) fn menu_entry(
    ui: &mut egui::Ui,
    ident: &str,
    icon: Option<&Icon>,
    label: &str,
    keys: &str,
    enabled: bool,
) -> egui::Response {
    let id = egui::IdSalt::new(("planora-plugin-place", ident));
    let texture = icon.and_then(|i| plugin_icons::texture(ui.ctx(), i, ui.visuals().dark_mode));
    ui.add_enabled(enabled, |ui: &mut egui::Ui| {
        let mut button = Button::new((
            Atom::custom(id, vec2(icons::LABEL_ICON_SIZE, icons::LABEL_ICON_SIZE)),
            label.to_owned(),
        ));
        if !keys.is_empty() {
            button = button.shortcut_text(RichText::new(keys).font(theme::kbd_font()));
        }
        let result = button.atom_ui(ui);
        if let Some(rect) = result.rect(id) {
            paint_icon(
                ui,
                rect,
                texture.as_ref(),
                result.response.hovered(),
                enabled,
            );
        }
        theme::focus_ring(ui, &result.response);
        result.response
    })
}

/// Hängt die Befehle an `place` ans Ende eines Menüs: nichts ohne Befehle; sonst eine
/// Trennlinie, je Plug-in mit einem Befehl ein Eintrag (Symbol, Beschriftung, Taste), mit
/// mehreren ein Untermenü mit dem Plug-in-Namen. `enabled` sperrt wie die eingebauten Einträge
/// des Menüs. Liefert die Wahl (Plug-in, Befehl); der Aufrufer führt sie mit [`run`] aus.
pub fn menu_entries(
    ui: &mut egui::Ui,
    ws: &Workspace,
    place: CommandPlace,
    locked: Option<&str>,
) -> Option<(String, String)> {
    let groups = commands_at(ws, place);
    if groups.is_empty() {
        return None;
    }
    ui.separator();
    let enabled = locked.is_none();
    let mut chosen = None;
    for g in &groups {
        let mut entry = |ui: &mut egui::Ui, c: &PluginCommand| {
            let icon = icon_of(ws, c);
            let ident = format!("{}/{}", g.plugin, c.command);
            let r = menu_entry(
                ui,
                &ident,
                icon.as_ref(),
                &c.label,
                &key_hint(ws, c),
                enabled,
            );
            let r = match locked {
                Some(why) => r.on_disabled_hover_text(why),
                None => r,
            };
            if r.clicked() {
                chosen = Some((g.plugin.clone(), c.command.clone()));
                ui.close();
            }
        };
        if let [only] = g.commands.as_slice() {
            entry(ui, only);
        } else {
            let r = ui.add_enabled_ui(enabled, |ui| {
                icons::submenu(ui, g.name.clone(), |ui| {
                    for c in &g.commands {
                        entry(ui, c);
                    }
                });
            });
            if let Some(why) = locked {
                r.response.on_disabled_hover_text(why);
            }
        }
    }
    chosen
}

/// Knopf der Leiste: das Symbol allein, wie die eingebauten Symbolknöpfe.
fn toolbar_button(
    ui: &mut egui::Ui,
    icon: Option<&Icon>,
    label: &str,
    dark: bool,
) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let size = vec2(
        pad.x * 2.0 + icons::LABEL_ICON_SIZE,
        (icons::LABEL_ICON_SIZE + pad.y * 2.0).max(ui.spacing().interact_size.y),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() && enabled;
        if hovered {
            let visuals = ui.style().interact(&response);
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let texture = icon.and_then(|i| plugin_icons::texture(ui.ctx(), i, dark));
        let icon_rect = egui::Rect::from_center_size(
            rect.center(),
            vec2(icons::LABEL_ICON_SIZE, icons::LABEL_ICON_SIZE),
        );
        paint_icon(ui, icon_rect, texture.as_ref(), hovered, enabled);
    }
    theme::focus_ring(ui, &response);
    response
}

/// Dasselbe für eine Gruppe der Modell-Leiste (`ToolbarCreate` nach den Erstellen-Knöpfen,
/// `ToolbarModify` nach Verrunden/Fase): vorn eine Trennlinie, je Befehl ein Knopf mit Symbol und
/// Tooltip; `seen` sammelt Beschriftung und Lage wie bei den eingebauten Knöpfen.
pub fn toolbar_entries(
    ui: &mut egui::Ui,
    ws: &Workspace,
    place: CommandPlace,
    locked: Option<&str>,
    dark: bool,
    seen: &mut Vec<(String, egui::Rect)>,
) -> Option<(String, String)> {
    let groups = commands_at(ws, place);
    if groups.is_empty() {
        return None;
    }
    ui.separator();
    let enabled = locked.is_none();
    let mut chosen = None;
    for g in &groups {
        for c in &g.commands {
            let icon = icon_of(ws, c);
            let r = ui
                .add_enabled_ui(enabled, |ui| {
                    toolbar_button(ui, icon.as_ref(), &c.label, dark)
                })
                .inner;
            let keys = key_hint(ws, c);
            let tip = if keys.is_empty() {
                c.label.clone()
            } else {
                format!("{} ({keys})", c.label)
            };
            let r = match locked {
                None => r.on_hover_text(tip),
                Some(why) => r.on_disabled_hover_text(format!(
                    "{tip}
{why}"
                )),
            };
            if r.clicked() {
                chosen = Some((g.plugin.clone(), c.command.clone()));
            }
            seen.push((c.label.clone(), r.rect));
        }
    }
    chosen
}

/// Frischt die Einträge für das Kontextmenü eines Körpers auf ([`AppState::plugin_body_commands`]):
/// ohne `model-read` des Plug-ins gesperrt mit Hinweis, sonst wie die anderen Plug-in-Befehle bei
/// einer Sperre des Dokuments. Dazu die Symbole aus dem Zwischenspeicher.
pub fn refresh(ws: &mut Workspace) {
    let block = lock(ws);
    let mut rows = Vec::new();
    for g in commands_at(ws, CommandPlace::TreeBody) {
        let read = ws.plugins.host.allowed_now(&g.plugin, Right::ModelRead);
        for c in &g.commands {
            let locked = if read {
                block.clone()
            } else {
                Some(tr!("plugin-place-needs-model-read"))
            };
            rows.push(BodyEntry {
                plugin: g.plugin.clone(),
                name: g.name.clone(),
                command: c.command.clone(),
                label: c.label.clone(),
                icon: icon_of(ws, c),
                locked,
            });
        }
    }
    let state = &mut ws.active_tab_mut().state;
    if state.plugin_body_commands != rows {
        state.plugin_body_commands = rows;
    }
}

/// Die Einträge im Kontextmenü eines Körpers, nach dem Eintrag „Eigenschaften“: nichts ohne
/// Befehle; sonst Trennlinie und je Plug-in ein Eintrag oder Untermenü wie in den Menüs. Liefert
/// die Wahl (Plug-in, Befehl).
pub fn body_menu(ui: &mut egui::Ui, state: &AppState) -> Option<(String, String)> {
    let all = &state.plugin_body_commands;
    if all.is_empty() {
        return None;
    }
    ui.separator();
    let mut chosen = None;
    let mut plugins: Vec<&str> = Vec::new();
    for e in all {
        if !plugins.contains(&e.plugin.as_str()) {
            plugins.push(&e.plugin);
        }
    }
    for plugin in plugins {
        let own: Vec<&BodyEntry> = all.iter().filter(|e| e.plugin == plugin).collect();
        let mut entry = |ui: &mut egui::Ui, e: &BodyEntry| {
            let ident = format!("{}/{}", e.plugin, e.command);
            let r = menu_entry(
                ui,
                &ident,
                e.icon.as_ref(),
                &e.label,
                "",
                e.locked.is_none(),
            );
            let r = match &e.locked {
                Some(why) => r.on_disabled_hover_text(why),
                None => r,
            };
            if r.clicked() {
                chosen = Some((e.plugin.clone(), e.command.clone()));
                ui.close();
            }
        };
        if let [only] = own.as_slice() {
            entry(ui, only);
        } else {
            icons::submenu(ui, own[0].name.clone(), |ui| {
                for e in &own {
                    entry(ui, e);
                }
            });
        }
    }
    chosen
}

/// Gibt die Wünsche aus dem Kontextmenü eines Körpers an die Plug-ins. Ein Befehl, der nicht mehr
/// angemeldet oder inzwischen gesperrt ist, entfällt. Das Ziel ist die Kennung des Erstellers des
/// Körpers (des Features, das ihn angelegt hat; dieselbe Zahlenart wie `sketch-info.id`).
pub fn deliver(ws: &mut Workspace) {
    let requests = std::mem::take(&mut ws.active_tab_mut().state.plugin_body_requests);
    for (plugin, command, creator) in requests {
        refresh(ws);
        let ok = ws
            .active_tab()
            .state
            .plugin_body_commands
            .iter()
            .any(|e| e.plugin == plugin && e.command == command && e.locked.is_none());
        if !ok {
            continue;
        }
        let ctx = CommandContext {
            workspace: None,
            target: Some(creator.0),
        };
        crate::plugin_document::run_command_in(ws, &plugin, &command, ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(places: &[CommandPlace]) -> PluginCommand {
        PluginCommand {
            full_id: "p.c".into(),
            command: "c".into(),
            label: "C".into(),
            plugin: "p".into(),
            shortcut: None,
            workspace: None,
            places: places.to_vec(),
            icon: None,
        }
    }

    #[test]
    fn inspect_toolbar_falls_back_to_the_inspect_menu() {
        assert_eq!(
            effective(CommandPlace::ToolbarInspect),
            CommandPlace::MenuInspect
        );
        assert_eq!(
            effective(CommandPlace::ToolbarCreate),
            CommandPlace::ToolbarCreate
        );
        let only_toolbar = command(&[CommandPlace::ToolbarInspect]);
        let both = command(&[CommandPlace::MenuInspect, CommandPlace::ToolbarInspect]);
        let other = command(&[CommandPlace::MenuCreate]);
        assert!(at(&only_toolbar, CommandPlace::MenuInspect));
        assert!(at(&both, CommandPlace::MenuInspect));
        assert!(!at(&other, CommandPlace::MenuInspect));
        // Ein Befehl zählt je Platz einmal (die Liste filtert, sie hängt nichts doppelt an).
        assert!(at(&both, CommandPlace::ToolbarInspect));
        assert!(!at(&other, CommandPlace::MenuAddins));
    }
}
