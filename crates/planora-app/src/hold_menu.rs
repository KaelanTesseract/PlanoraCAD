//! Klicken und Halten in der Ansicht (4831): Bleibt die linke Taste etwa eine Sekunde ohne Bewegung
//! gedrückt, zeigt ein kleines Fenster wie in Fusion, was unter dem Zeiger liegt: im Reiter „Tiefe“
//! die Flächen von vorn nach hinten, im Reiter „Übergeordnete Objekte“ ihren Körper. Es gilt für die
//! normale Auswahl und für das Auswahlfeld eines offenen Fensters. Esc oder ein Klick daneben
//! schließt es.

use egui::{Pos2, Rect};
use glam::Vec2;
use planora_i18n::tr;
use planora_math::DVec3;
use planora_render::{FaceRef, Pick};

use crate::plane_dialog::PlaneClick;
use crate::selection::SelectMode;
use crate::state::AppState;

/// So lange muss die Taste ruhig gedrückt bleiben, in Sekunden.
pub const HOLD_SECONDS: f64 = 1.0;

/// Der offene Reiter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoldTab {
    #[default]
    Depth,
    Parents,
}

/// Eine Fläche unter dem Zeiger und die Stelle, an der sie getroffen ist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub face: FaceRef,
    pub at: DVec3,
}

/// Das offene Fenster.
#[derive(Clone, Debug, PartialEq)]
pub struct HoldMenu {
    at: Pos2,
    pub depth: Vec<Layer>,
    pub tab: HoldTab,
    target: Target,
    mode: SelectMode,
    /// Körperstand, für den `depth` gilt.
    bodies: u64,
    /// Ein Druck daneben hat es geschlossen; der Klick selbst soll nichts wählen.
    closing: bool,
}

/// Wohin eine Wahl geht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Selection,
    /// Das aktive Feld eines Fensters.
    Field,
}

impl HoldMenu {
    /// Was im Reiter `tab` steht. Ein Feld nimmt nur Flächen, keine ganzen Körper.
    pub fn picks(&self, tab: HoldTab) -> Vec<Pick> {
        match (tab, self.target) {
            (HoldTab::Depth, _) => self.depth.iter().map(|l| Pick::Face(l.face)).collect(),
            (HoldTab::Parents, Target::Field) => Vec::new(),
            (HoldTab::Parents, Target::Selection) => {
                let front = self.depth.first();
                front.map(|l| Pick::Body(l.face.body)).into_iter().collect()
            }
        }
    }
}

/// Wem das Halten jetzt gilt; `None`, wo die linke Taste etwas anderes tut oder Flächen nicht
/// zählen.
fn target(state: &AppState) -> Option<Target> {
    if !state.pick_mode_active() {
        return state.tools.filter.body_faces.then_some(Target::Selection);
    }
    let own_input = state.snap_pick.as_ref().is_some_and(|p| p.active)
        || state.hole_pick.as_ref().is_some_and(|p| p.active)
        || state.align_dialog.is_some()
        || state.pull_pick.is_some()
        || state.pending_pick.is_some()
        || state.measure_pick.is_some()
        || state.model_pick.is_some()
        || state.sketch_session.is_some();
    let profiles_only = state.profile_pick.is_some() && !state.extrude_view_pick;
    let faces = state.plane_pick.is_some_and(|p| p.filter.faces);
    (faces && !own_input && !profiles_only).then_some(Target::Field)
}

/// Eingabe der Ansicht `rect` vor dem Wählen: öffnet das Fenster nach dem Halten und bedient es.
/// `true`, solange es offen ist: Klick und Hover der Ansicht gelten dann nicht.
pub fn input(ui: &egui::Ui, response: &egui::Response, rect: Rect, state: &mut AppState) -> bool {
    if state.hold_menu.is_some() {
        show(ui, state);
        return true;
    }
    if rests(ui, state) {
        return true;
    }
    let (Some(target), None) = (target(state), &state.drag_select) else {
        return false;
    };
    if !response.is_pointer_button_down_on() {
        return false;
    }
    let (down, origin, latest, since, now, mods) = ui.input(|i| {
        let p = &i.pointer;
        let since = p.press_start_time();
        let down = p.primary_down() && !p.secondary_down() && !p.middle_down();
        let (origin, latest) = (p.press_origin(), p.latest_pos());
        (down, origin, latest, since, i.time, i.modifiers)
    });
    let (true, Some(origin), Some(latest), Some(since)) = (down, origin, latest, since) else {
        return false;
    };
    let still = origin.distance(latest) <= crate::select_drag::drag_threshold(ui.ctx());
    if !still || !rect.contains(origin) {
        return false;
    }
    let left = HOLD_SECONDS - (now - since);
    if left > 0.0 {
        let wait = std::time::Duration::from_secs_f64(left);
        ui.ctx().request_repaint_after(wait);
        return false;
    }
    let cursor = Vec2::new(origin.x - rect.left(), origin.y - rect.top());
    let depth = state.faces_under(cursor, Vec2::new(rect.width(), rect.height()));
    if depth.is_empty() {
        return false;
    }
    state.hold_menu = Some(HoldMenu {
        at: origin,
        depth,
        tab: HoldTab::default(),
        target,
        mode: SelectMode::from_modifiers(mods.ctrl || mods.command, mods.shift),
        bodies: state.bodies_revision,
        closing: false,
    });
    ui.ctx().request_repaint();
    true
}

/// Ruht der Zeiger noch dort, wo er in der Liste gewählt hat? Unter ihm liegt dann meist die
/// vordere Fläche: Leuchtete sie sofort auf, sähe es aus, als wäre sie gewählt.
fn rests(ui: &egui::Ui, state: &mut AppState) -> bool {
    let Some(at) = state.hold_menu_rest else {
        return false;
    };
    let still = ui.input(|i| {
        let p = &i.pointer;
        let pressed = p.any_down() || p.any_pressed() || p.any_released();
        // Das Bild der Wahl selbst zeigt noch die Liste; ab dem nächsten zählt jede Taste.
        !pressed && p.latest_pos() == Some(at)
    });
    let still = still && !state.pick_mode_active();
    if !still {
        state.hold_menu_rest = None;
    }
    still
}

/// Esc schließt nur dieses Fenster; vor allen Dialogen aufrufen.
pub fn take_escape(ctx: &egui::Context, state: &mut AppState) -> bool {
    if state.hold_menu.is_none() || !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return false;
    }
    ctx.input_mut(|i| {
        let m = i.modifiers;
        i.consume_key(m, egui::Key::Escape)
    });
    close(state);
    ctx.request_repaint();
    true
}

fn close(state: &mut AppState) {
    state.hold_menu = None;
    state.set_hover(None);
}

/// Umriss der Fläche unter der Zeile des Zeigers, über dem Modell: Die hinteren Flächen verdeckt
/// der Körper sonst, und beide Zeilen heißen wie in Fusion „Fläche“.
pub fn outlines(state: &AppState, pv: &crate::view_panes::PaneView) -> Vec<egui::Shape> {
    let (Some(_), Some(Pick::Face(face))) = (&state.hold_menu, state.hover) else {
        return Vec::new();
    };
    let stroke = egui::Stroke::new(2.0, crate::theme::accent(state.dark));
    let target = crate::measure_target::MeasureTarget::Face(face);
    crate::material_dialog::target_outline(state, pv, &target, stroke)
}

fn show(ui: &egui::Ui, state: &mut AppState) {
    let Some(mut menu) = state.hold_menu.take() else {
        return;
    };
    // Ein anderer Befehl oder ein neuer Körperstand: Die Liste gilt nicht mehr.
    if target(state) != Some(menu.target) || state.bodies_revision != menu.bodies {
        return close(state);
    }
    if menu.closing {
        if ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            state.hold_menu = Some(menu);
        }
        return ui.ctx().request_repaint();
    }
    let mut chosen = None;
    let mut hover = None;
    let area = egui::Area::new(egui::Id::unique("hold-menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu.at)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (HoldTab::Depth, tr!("hold-tab-depth")),
                        (HoldTab::Parents, tr!("hold-tab-parents")),
                    ] {
                        ui.selectable_value(&mut menu.tab, tab, label);
                    }
                });
                ui.separator();
                let picks = menu.picks(menu.tab);
                if picks.is_empty() {
                    ui.weak(tr!("hold-empty"));
                }
                for (i, pick) in picks.into_iter().enumerate() {
                    let text = match pick {
                        Pick::Body(j) => state.bodies.get(j).map(|b| b.name.clone()),
                        _ => None,
                    };
                    let text = text.unwrap_or_else(|| tr!("hold-face"));
                    let row = ui.push_id(i, |ui| ui.selectable_label(false, text)).inner;
                    if row.hovered() {
                        hover = Some(pick);
                    }
                    if row.clicked() {
                        chosen = Some((i, pick));
                    }
                }
            });
        });
    if let Some((i, pick)) = chosen {
        let at = menu.depth.get(i).map(|l| l.at);
        close(state);
        match menu.target {
            Target::Selection => {
                state.apply_selection(&[pick], menu.mode);
                state.hold_menu_rest = ui.input(|i| i.pointer.latest_pos());
            }
            Target::Field => {
                if let Some(p) = state.plane_pick.as_mut() {
                    p.clicked = Some(PlaneClick::View(pick));
                    p.hit = at;
                }
            }
        }
        ui.ctx().request_repaint();
        return;
    }
    let outside = ui.input(|i| {
        let pressed = i.pointer.any_pressed();
        let at = i.pointer.latest_pos();
        pressed && at.is_some_and(|p| !area.response.rect.contains(p))
    });
    menu.closing = outside;
    state.set_hover(hover.filter(|_| !outside));
    state.hold_menu = Some(menu);
}
