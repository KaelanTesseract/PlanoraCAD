//! Das Kontextmenü eines Plug-ins auf der Zeichenfläche (Plug-ins Etappe 4, Task 6).
//!
//! Ein Rechtsklick ohne Werkzeug fragt das Plug-in (`context-menu`); eine nicht leere, geprüfte
//! Antwort wird ein [`CanvasMenu`] der Ansicht. [`show`] zeichnet es an der Stelle des Klicks
//! (Stil wie die Menüs der Oberfläche, Untermenüs über [`crate::icons::submenu`]); Esc, ein Klick
//! daneben oder der Start eines Werkzeugs schließen es. Die Wahl eines Befehls führt
//! [`crate::plugin_canvas::deliver`] mit Arbeitsbereich und Ziel aus.

use crate::icons;
use crate::plugin_icons::Icon;
use crate::theme;
use egui::{Id, Popup, PopupCloseBehavior, PopupKind, Pos2};
use planora_plugin_host::runtime::{MenuItem, MenuKind};
use std::collections::BTreeMap;

/// Ein offenes Kontextmenü: geprüfte Einträge, schon übersetzte Beschriftungen und die Symbole
/// der Befehle (nie von der Platte je Bild).
#[derive(Debug, Clone)]
pub struct CanvasMenu {
    /// Der Ort des Klicks im Bild.
    pub screen: Pos2,
    pub items: Vec<MenuItem>,
    /// Das Ziel der Befehle: das erste Element unter dem Zeiger.
    pub target: Option<u64>,
    /// Beschriftung eines Befehls nach seiner Kennung.
    pub labels: BTreeMap<String, String>,
    /// Beschriftung eines Untermenüs nach seinem Schlüssel.
    pub titles: BTreeMap<String, String>,
    /// Warum die Befehle gerade gesperrt sind (wie die Plätze der Menüs, `plugin_places::lock`);
    /// je Bild von der Ansicht aufgefrischt.
    pub locked: Option<String>,
    /// Das Symbol eines Befehls nach seiner Kennung.
    pub icons: BTreeMap<String, Icon>,
}

impl CanvasMenu {
    /// Die Beschriftung eines Eintrags (ohne Eintrag in der Tabelle der Schlüssel selbst).
    pub fn label(&self, kind: &MenuKind) -> String {
        match kind {
            MenuKind::Command(id) => self.labels.get(id).unwrap_or(id).clone(),
            MenuKind::Submenu(key) => self.titles.get(key).unwrap_or(key).clone(),
            MenuKind::Separator => String::new(),
        }
    }
}

/// Was ein Bild mit dem Menü ergab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuOutcome {
    /// Das Menü bleibt offen.
    Open,
    /// Das Menü ist zu (Esc, Klick daneben).
    Closed,
    /// Der Befehl mit dieser Kennung wurde gewählt; das Menü ist zu.
    Chosen(String),
}

/// Die Stelle, an der das Menü steht (je Ansicht eine).
fn menu_id(ui: &egui::Ui) -> Id {
    ui.scope_id().with("planora-plugin-canvas-context-menu")
}

/// Zeichnet die Einträge der Ebene `base` aus `items` (flach, Kinder folgen mit `level + 1`);
/// liefert den gewählten Befehl.
fn entries(
    ui: &mut egui::Ui,
    items: &[MenuItem],
    base: u8,
    menu: &CanvasMenu,
    labels: &dyn Fn(&MenuKind) -> String,
) -> Option<String> {
    let mut chosen = None;
    let mut i = 0;
    while i < items.len() {
        let item = &items[i];
        i += 1;
        if item.level != base {
            continue;
        }
        match &item.kind {
            MenuKind::Command(id) => {
                let icon = menu.icons.get(id);
                let r = crate::plugin_places::menu_entry(
                    ui,
                    id,
                    icon,
                    &labels(&item.kind),
                    "",
                    menu.locked.is_none(),
                );
                let r = match &menu.locked {
                    Some(why) => r.on_disabled_hover_text(why),
                    None => r,
                };
                if r.clicked() {
                    chosen = Some(id.clone());
                    ui.close();
                }
            }
            MenuKind::Separator => {
                ui.separator();
            }
            MenuKind::Submenu(_) => {
                let end = items[i..]
                    .iter()
                    .position(|n| n.level <= base)
                    .map_or(items.len(), |n| i + n);
                let inner = icons::submenu(ui, labels(&item.kind), |ui| {
                    entries(ui, &items[i..end], base + 1, menu, labels)
                });
                if let Some(Some(c)) = inner.inner {
                    chosen = Some(c);
                }
                i = end;
            }
        }
    }
    chosen
}

/// Zeichnet das Menü an `menu.screen`. `labels` liefert die Beschriftung eines Eintrags (Befehl
/// oder Untermenü); [`CanvasMenu::label`] ist die übliche.
pub fn show(
    ui: &mut egui::Ui,
    menu: &CanvasMenu,
    labels: &dyn Fn(&MenuKind) -> String,
) -> MenuOutcome {
    let mut open = true;
    let mut chosen = None;
    let layer = ui.layer_id();
    let shown = Popup::new(menu_id(ui), ui.ctx().clone(), menu.screen, layer)
        .kind(PopupKind::Menu)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .style(theme::menu_style)
        .open_bool(&mut open)
        .show(|ui| {
            chosen = entries(ui, &menu.items, 0, menu, labels);
        });
    match chosen {
        Some(c) => MenuOutcome::Chosen(c),
        None if shown.is_none() || !open => MenuOutcome::Closed,
        None => MenuOutcome::Open,
    }
}
