//! Umschalter der Arbeitsbereiche (Plug-ins Etappe 3, Task 12): „Konstruktion“, „Zeichnung“ und
//! die Arbeitsbereiche der laufenden Plug-ins, als Klappliste im oberen Feld links, wie der
//! Arbeitsbereich-Wähler in Fusion. Sie erscheint nur, wenn ein Plug-in Arbeitsbereiche anbietet;
//! ohne bleiben Modell und Zeichnung wie bisher über Baum und Befehlsfeld erreichbar.
//!
//! Der Umschalter ändert den Bereich nicht selbst: [`show`] meldet die Wahl, der Aufrufer
//! wechselt mit [`crate::plugin_canvas::switch_area`] (Ereignisse an die Plug-ins). Rechtsklick
//! auf einen Arbeitsbereich bietet „Abdocken“ ([`crate::canvas::window::detach`]); die Wahl eines
//! abgedockten Arbeitsbereichs holt sein Fenster nach vorn.

use crate::canvas::registry::WsRef;
use crate::drawing_state::WorkArea;
use crate::plugin_icons::Icon;
use crate::state::AppState;
use crate::theme;
use egui::IntoAtoms as _;
use planora_i18n::tr;

/// Seitenlänge der Symbole.
const ICON_PX: f32 = 16.0;

/// Ein Arbeitsbereich eines laufenden Plug-ins für die Liste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Space {
    pub ws: WsRef,
    /// Die Beschriftung in der eingestellten Sprache.
    pub label: String,
    /// Das Symbol aus dem Paket des Plug-ins; die Datei wählt [`show`] nach Design und Maßstab.
    pub icon: Option<Icon>,
}

/// Ein Eintrag der Liste.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    /// Symbol des Eintrags (nur Plug-in-Arbeitsbereiche); die Textur lädt [`show`].
    pub icon: Option<Icon>,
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
pub fn items(state: &AppState, list: &[Space]) -> Vec<Item> {
    let area = state.drawing_ui.area;
    let drawing = drawing_target(state);
    let mut out = vec![
        Item {
            label: tr!("workarea-design"),
            icon: None,
            target: Some(WorkArea::Model),
            current: area == WorkArea::Model,
            why: None,
        },
        Item {
            label: tr!("workarea-drawing"),
            icon: None,
            target: drawing,
            current: matches!(area, WorkArea::Drawing(_)),
            why: drawing.is_none().then(|| tr!("workarea-drawing-none")),
        },
    ];
    out.extend(list.iter().map(|s| Item {
        label: s.label.clone(),
        icon: s.icon.clone(),
        target: Some(WorkArea::Plugin(s.ws)),
        current: area == WorkArea::Plugin(s.ws),
        why: None,
    }));
    out
}

/// Was im Umschalter gewählt wurde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Ein anderer Bereich (bei einem abgedockten Arbeitsbereich: sein Fenster nach vorn).
    Area(WorkArea),
    /// „Abdocken“ im Kontextmenü eines Arbeitsbereichs.
    Detach(WsRef),
}

/// Die Klappliste. Liefert den gewählten Bereich, wenn er sich vom jetzigen unterscheidet, oder
/// „Abdocken“ eines Arbeitsbereichs (nur mit eigenen Fenstern, [`crate::detach::can_detach`]).
pub fn show(ui: &mut egui::Ui, state: &mut AppState, list: &[Space]) -> Option<Choice> {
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
    let width = widest + 2.0 * ui.spacing().button_padding.x + ui.spacing().icon_width + ICON_PX;
    let ctx = ui.ctx().clone();
    let dark = state.dark;
    let texture = |i: &Item| {
        i.icon
            .as_ref()
            .and_then(|r| crate::plugin_icons::texture(&ctx, r, dark))
    };
    let image =
        |t: &egui::TextureHandle| egui::Image::new(t).fit_to_exact_size(egui::Vec2::splat(ICON_PX));
    let shown = items.iter().find(|i| i.current).and_then(texture);
    let mut chosen = None;
    // Das Symbol steht im gewählten Text des Felds (wie in der Liste), nicht daneben.
    let selected = match &shown {
        Some(t) => (image(t), current).into_atoms(),
        None => current.into_atoms(),
    };
    // egui kennt nur ein offenes Popup je Fenster: Ein Kontextmenü (`Response::context_menu`)
    // würde die Liste schließen, ehe es erscheint. Das Menü „Abdocken“ zeichnet darum ein eigener
    // Bereich am Zeiger, solange die Liste offen ist.
    let menu_id = egui::Id::unique("planora-workarea-switcher-detach");
    let list = egui::ComboBox::from_id_salt("planora-workarea-switcher")
        .width(width)
        // Ein Rechtsklick auf einen Eintrag schließt die Liste nicht: Es schließt ein Klick
        // daneben oder die Wahl eines Eintrags (unten).
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for i in &items {
                let button = match texture(i) {
                    Some(t) => egui::Button::selectable(i.current, (image(&t), i.label.clone())),
                    None => egui::Button::selectable(i.current, i.label.clone()),
                };
                let row = ui.add_enabled(i.target.is_some(), button);
                let row = match &i.why {
                    Some(why) => row.on_disabled_hover_text(why),
                    None => row,
                };
                theme::focus_ring(ui, &row);
                if row.clicked() {
                    if !i.current {
                        chosen = i.target.map(Choice::Area);
                    }
                    ctx.data_mut(|d| d.remove::<(WsRef, egui::Pos2)>(menu_id));
                    ui.close();
                }
                if let Some(WorkArea::Plugin(w)) = i.target
                    && crate::detach::can_detach(&ctx)
                    && row.secondary_clicked()
                {
                    let at = ctx
                        .input(|i| i.pointer.interact_pos())
                        .unwrap_or_else(|| row.rect.left_bottom());
                    ctx.data_mut(|d| d.insert_temp(menu_id, (w, at)));
                }
            }
            if let Some((w, at)) = ctx.data(|d| d.get_temp::<(WsRef, egui::Pos2)>(menu_id)) {
                let menu = egui::Area::new(menu_id.with("area"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(at)
                    .show(&ctx, |ui| {
                        egui::Frame::popup(ui.style())
                            .show(ui, |ui| ui.button(tr!("canvas-detach")))
                            .inner
                    });
                // Die Liste hebt sich bei jedem Druck nach oben; das Menü bleibt davor.
                ctx.move_to_top(menu.response.layer_id);
                if menu.inner.clicked() {
                    chosen = Some(Choice::Detach(w));
                    ctx.data_mut(|d| d.remove::<(WsRef, egui::Pos2)>(menu_id));
                    ui.close();
                }
            }
        });
    // Ist die Liste zu, gilt das Menü nicht weiter.
    if list.inner.is_none() {
        ctx.data_mut(|d| d.remove::<(WsRef, egui::Pos2)>(menu_id));
    }
    list.response.on_hover_text(tr!("workarea-switcher-tip"));
    chosen
}
