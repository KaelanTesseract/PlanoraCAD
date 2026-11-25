//! Umschalter der Arbeitsbereiche (Plug-ins Etappe 3, Task 12): „Konstruktion“, „Zeichnung“ und
//! die Arbeitsbereiche der laufenden Plug-ins, als Klappliste im oberen Feld links, wie der
//! Arbeitsbereich-Wähler in Fusion. Sie erscheint nur, wenn ein Plug-in Arbeitsbereiche anbietet;
//! ohne bleiben Modell und Zeichnung wie bisher über Baum und Befehlsfeld erreichbar.
//!
//! Der Umschalter ändert den Bereich nicht selbst: [`show`] meldet die Wahl, der Aufrufer
//! wechselt mit [`crate::plugin_canvas::switch_area`] (Ereignisse an die Plug-ins).

use crate::canvas::registry::WsRef;
use crate::drawing_state::WorkArea;
use crate::state::AppState;
use crate::theme;
use planora_i18n::tr;

/// Ein Eintrag der Liste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    /// Wohin der Eintrag führt; `None`: gesperrt (keine Zeichnung im Dokument).
    pub target: Option<WorkArea>,
    /// Das ist der Arbeitsbereich des Tabs.
    pub current: bool,
    /// Zeichnung ohne Zeichnung im Dokument: Erklärung am gesperrten Eintrag.
    pub why: Option<String>,
}

/// Die Zeichnung, zu der „Zeichnung“ führt: die zuletzt offene, sonst die erste.
fn drawing_target(state: &AppState) -> Option<WorkArea> {
    let doc = &state.document;
    state
        .drawing_ui
        .last_drawing()
        .filter(|d| doc.drawing(*d).is_some())
        .or_else(|| doc.drawings().first().map(|d| d.id))
        .map(WorkArea::Drawing)
}

/// Die Einträge: „Konstruktion“, „Zeichnung“, danach die Arbeitsbereiche der Plug-ins (`list`:
/// Griff und Beschriftung in der Reihenfolge des Hosts).
pub fn items(state: &AppState, list: &[(WsRef, String)]) -> Vec<Item> {
    let area = state.drawing_ui.area;
    let drawing = drawing_target(state);
    let mut out = vec![
        Item {
            label: tr!("workarea-design"),
            target: Some(WorkArea::Model),
            current: area == WorkArea::Model,
            why: None,
        },
        Item {
            label: tr!("workarea-drawing"),
            target: drawing,
            current: matches!(area, WorkArea::Drawing(_)),
            why: drawing.is_none().then(|| tr!("workarea-drawing-none")),
        },
    ];
    out.extend(list.iter().map(|(w, label)| Item {
        label: label.clone(),
        target: Some(WorkArea::Plugin(*w)),
        current: area == WorkArea::Plugin(*w),
        why: None,
    }));
    out
}

/// Die Klappliste. Liefert den gewählten Bereich, wenn er sich vom jetzigen unterscheidet.
pub fn show(ui: &mut egui::Ui, state: &mut AppState, list: &[(WsRef, String)]) -> Option<WorkArea> {
    let items = items(state, list);
    let current = items
        .iter()
        .find(|i| i.current)
        .map_or_else(|| items[0].label.clone(), |i| i.label.clone());
    // So breit wie der längste Eintrag: die Breite hängt nicht von der Wahl ab.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widest = ui.fonts_mut(|f| {
        items
            .iter()
            .map(|i| {
                f.layout_no_wrap(i.label.clone(), font.clone(), egui::Color32::PLACEHOLDER)
                    .size()
                    .x
            })
            .fold(0.0, f32::max)
    });
    let width = widest + 2.0 * ui.spacing().button_padding.x + ui.spacing().icon_width;
    let mut chosen = None;
    egui::ComboBox::from_id_salt("planora-workarea-switcher")
        .width(width)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for i in &items {
                let row = ui.add_enabled(
                    i.target.is_some(),
                    egui::Button::selectable(i.current, &i.label),
                );
                let row = match &i.why {
                    Some(why) => row.on_disabled_hover_text(why),
                    None => row,
                };
                theme::focus_ring(ui, &row);
                if row.clicked() && !i.current {
                    chosen = i.target;
                }
            }
        })
        .response
        .on_hover_text(tr!("workarea-switcher-tip"));
    chosen
}
