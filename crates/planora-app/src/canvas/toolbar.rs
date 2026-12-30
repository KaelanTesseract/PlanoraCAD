//! Werkzeugleiste eines Plug-in-Arbeitsbereichs im Stil von Fusion (Plug-ins Etappe 3, Task 12):
//! je Gruppe des Plug-ins eine Reihe von Knöpfen mit Symbol und dem Namen darunter, darunter der
//! Name der Gruppe; ein Klick auf ihn öffnet alle Befehle der Gruppe (die sichtbaren und die
//! unter „mehr“). Die Leiste zeichnet nur; ausgeführt wird der gemeldete Befehl vom Aufrufer
//! ([`crate::plugin_document::run_command`]).

use crate::icons::{self, Icon};
use crate::theme;
use crate::workspace::Workspace;
use egui::{Align2, Rect, Sense, TextStyle, Vec2, vec2};
use planora_i18n::tr;
use planora_plugin_host::{PluginCommand, PluginWorkspace};
use std::collections::BTreeMap;

/// Die Symbole der Befehle der Leiste aus ihren Paketen, nach der Kennung des Befehls. Ein Befehl
/// ohne Symbol (oder mit unlesbarem) fehlt; sein Knopf zeigt das Vorgabesymbol.
pub type CommandIcons = BTreeMap<String, crate::plugin_icons::Icon>;

/// Die Symbole aller Befehle in den Gruppen der Leiste von `w`: aus derselben Quelle wie im
/// Kontextmenü ([`crate::plugin_places::icon_of`], gemerkt je Plug-in und Stand, nie je Bild von
/// der Platte).
pub fn command_icons(ws: &Workspace, w: &PluginWorkspace, cmds: &[PluginCommand]) -> CommandIcons {
    let mut out = CommandIcons::new();
    for g in &w.toolbar {
        for id in g.buttons.iter().chain(&g.more) {
            if let Some(c) = find(cmds, w, id)
                && let Some(icon) = crate::plugin_places::icon_of(ws, c)
            {
                out.insert(c.command.clone(), icon);
            }
        }
    }
    out
}

/// Seitenlänge des Symbols eines Knopfs.
const ICON_PX: f32 = 18.0;
/// Größe des Symbols „Abdocken“ am Ende der Leiste.
const DETACH_ICON_PX: f32 = 16.0;
/// Mindestbreite eines Knopfs.
const MIN_W: f32 = 40.0;
/// Höhe eines Knopfs: Symbol, Abstand und eine Zeile Schrift.
const BUTTON_H: f32 = 36.0;

/// Der Befehl `id` des Plug-ins von `w`.
fn find<'a>(cmds: &'a [PluginCommand], w: &PluginWorkspace, id: &str) -> Option<&'a PluginCommand> {
    cmds.iter()
        .find(|c| c.plugin == w.plugin && c.command == id)
}

/// Ein Knopf: Symbol oben, Name darunter. `texture`: das Symbol des Befehls aus dem Paket, sonst
/// das Vorgabesymbol.
fn tool_button(
    ui: &mut egui::Ui,
    label: &str,
    texture: Option<&egui::TextureHandle>,
    enabled: bool,
) -> egui::Response {
    let font = TextStyle::Small.resolve(ui.style());
    let text_w = ui.fonts_mut(|f| {
        f.layout_no_wrap(label.to_string(), font.clone(), egui::Color32::PLACEHOLDER)
            .size()
            .x
    });
    let size = vec2(text_w.max(MIN_W - 8.0) + 8.0, BUTTON_H);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if enabled && (response.hovered() || response.has_focus()) {
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let ink = if enabled {
            visuals.fg_stroke.color
        } else {
            ui.visuals().weak_text_color()
        };
        let icon = Rect::from_center_size(
            rect.center_top() + vec2(0.0, 4.0 + ICON_PX / 2.0),
            Vec2::splat(ICON_PX),
        );
        match texture {
            Some(t) => {
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                // Unverfärbt: das Symbol des Plug-ins behält seine Farben (gesperrt blass).
                let white: egui::Color32 = egui::Rgba::WHITE.into();
                let tint = if enabled {
                    white
                } else {
                    white.gamma_multiply(0.45)
                };
                ui.painter().image(t.id(), icon, uv, tint);
            }
            None => {
                icons::paint_source(ui.painter(), icon, icons::IconSource::Font(Icon::File), ink)
            }
        }
        ui.painter().text(
            rect.center_bottom() - vec2(0.0, 2.0),
            Align2::CENTER_BOTTOM,
            label,
            font,
            ink,
        );
    }
    theme::focus_ring(ui, &response);
    response
}

/// Höhe der Leiste: Knöpfe und darunter die Namen der Gruppen.
pub fn height(ui: &egui::Ui) -> f32 {
    BUTTON_H + ui.spacing().interact_size.y
}

/// Zeichnet die Leiste in `ui` (eine waagerechte Reihe von Gruppen). Liefert die Kennung des
/// Befehls (im Plug-in), den der Nutzer gewählt hat. `icons`: die Symbole der Befehle
/// ([`command_icons`]). `enabled = false` (alte Version) sperrt alle Knöpfe.
pub fn show(
    ui: &mut egui::Ui,
    w: &PluginWorkspace,
    cmds: &[PluginCommand],
    icons: &CommandIcons,
    enabled: bool,
) -> Option<String> {
    let mut chosen = None;
    ui.horizontal_top(|ui| {
        for (n, g) in w.toolbar.iter().enumerate() {
            let shown: Vec<&PluginCommand> = g
                .buttons
                .iter()
                .filter_map(|id| find(cmds, w, id))
                .collect();
            let all: Vec<&PluginCommand> = g
                .buttons
                .iter()
                .chain(&g.more)
                .filter_map(|id| find(cmds, w, id))
                .collect();
            if all.is_empty() {
                continue;
            }
            if n > 0 {
                ui.separator();
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    for c in &shown {
                        let texture = icons.get(&c.command).and_then(|i| {
                            crate::plugin_icons::texture(ui.ctx(), i, ui.visuals().dark_mode)
                        });
                        if tool_button(ui, &c.label, texture.as_ref(), enabled)
                            .on_hover_text(&c.label)
                            .clicked()
                        {
                            chosen = Some(c.command.clone());
                        }
                    }
                });
                // Name der Gruppe; öffnet alle Befehle der Gruppe.
                let saved = ui.style().clone();
                theme::frameless(ui.style_mut());
                ui.add_enabled_ui(enabled, |ui| {
                    ui.menu_button(
                        (
                            egui::RichText::new(&g.label).small(),
                            icons::text(Icon::PathSeparator, 10.0, egui::Color32::PLACEHOLDER),
                        ),
                        |ui| {
                            for c in &all {
                                if ui.button(&c.label).clicked() {
                                    chosen = Some(c.command.clone());
                                    ui.close();
                                }
                            }
                        },
                    )
                    .response
                    .on_hover_text(tr!("canvas-toolbar-more"));
                });
                ui.set_style(saved);
            });
        }
    });
    chosen
}

/// Was im Werkzeugfeld gewählt wurde.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Ein Befehl (Kennung im Plug-in).
    Command(String),
    /// „Abdocken“: die Fläche ins eigene Fenster.
    Detach,
}

/// Das Werkzeugfeld des Arbeitsbereichs `w` an `rect` (unter dem oberen Feld, wie in der
/// Zeichnung): die Leiste in einer waagerechten Rollfläche, rechts (bei `detachable`) das Symbol
/// „Abdocken“ wie bei den Feldern; die Shell passt die Breite des Felds an den Inhalt an. Liefert
/// die Wahl. `(enabled, detachable)`: Befehle möglich, eigene Fenster möglich.
pub fn field(
    ctx: &egui::Context,
    rect: Rect,
    dark: bool,
    w: &PluginWorkspace,
    (cmds, icons): (&[PluginCommand], &CommandIcons),
    (enabled, detachable): (bool, bool),
) -> Option<Pick> {
    use crate::shell_panels;
    let frame = crate::drawing_view::tool_frame(dark);
    let inner = shell_panels::inner_size(&frame, rect.size());
    let margin_x = frame.total_margin().sum().x;
    let mut action = None;
    shell_panels::field(
        ctx,
        shell_panels::drawing_tool_id(),
        rect.min,
        frame,
        |ui| {
            ui.set_width(inner.x);
            ui.set_height(inner.y);
            let area_rect = Rect::from_min_size(ui.cursor().min, inner);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.spacing_mut().scroll.dormant_handle_opacity =
                child.spacing().scroll.active_handle_opacity;
            let area = egui::ScrollArea::horizontal()
                .id_salt("planora-field-canvas-tool-scroll")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
            let scroll = theme::scroll_area(&mut child, area, |ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACE_1;
                ui.horizontal_top(|ui| {
                    action = show(ui, w, cmds, icons, enabled).map(Pick::Command);
                    if detachable {
                        ui.separator();
                        let saved = ui.style().clone();
                        theme::frameless(ui.style_mut());
                        let undock = ui
                            .add(egui::Button::new(icons::text(
                                Icon::Undock,
                                DETACH_ICON_PX,
                                egui::Color32::PLACEHOLDER,
                            )))
                            .on_hover_text(tr!("canvas-detach"));
                        theme::focus_ring(ui, &undock);
                        if undock.clicked() {
                            action = Some(Pick::Detach);
                        }
                        ui.set_style(saved);
                    }
                });
            });
            let key = shell_panels::drawing_tool_width_key();
            let first = shell_panels::stored(ui.ctx(), key).is_none();
            // Auf gerade Breite aufgerundet: so liegt das mittige Feld auf ganzen Pixeln.
            let wanted = ((scroll.content_size.x + margin_x) / 2.0).ceil() * 2.0;
            shell_panels::remember_width(ui, key, wanted);
            if first {
                shell_panels::discard(ui.ctx(), "canvas tool field: first width");
            }
            ui.advance_cursor_after_rect(Rect::from_min_size(area_rect.min, inner));
        },
    );
    action
}
