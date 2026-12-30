//! „Drücken/Ziehen“ (Q, TP 13 Etappe 2) wie in Fusion: Die Auswahl entscheidet, welches Fenster
//! sich öffnet. Einen eigenen Schritt gibt es nicht. Ohne eindeutige Auswahl fragt ein kleines
//! Fenster; die erste Wahl entscheidet.

use crate::app;
use crate::dialog::{Dialog, DialogSize};
use crate::extrude_dialog::ExtrudeForm;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::state::{AppState, PickFilter};
use crate::workspace::Workspace;
use planora_i18n::tr;
use planora_render::Pick;

pub const KEY: &str = "press_pull";

/// Was das Fenster in der Ansicht wählt.
pub(crate) const FILTER: PickFilter = PickFilter {
    edges: true,
    sketch_curves: true,
    ..PickFilter::FACES
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressPullTarget {
    Extrude,
    Fillet,
    OffsetFace,
    /// Nichts oder Verschiedenes gewählt: fragen.
    Ask,
}

/// Welches Fenster zur Auswahl gehört.
pub fn target(state: &AppState) -> PressPullTarget {
    let picks = state.selection.items();
    if picks.is_empty() {
        return if crate::commands::selected_sketch_extrudable(state) {
            PressPullTarget::Extrude
        } else {
            PressPullTarget::Ask
        };
    }
    let all = |f: fn(&Pick) -> bool| picks.iter().all(f);
    if all(|p| matches!(p, Pick::Face(_))) {
        PressPullTarget::OffsetFace
    } else if all(|p| matches!(p, Pick::Edge(_))) {
        PressPullTarget::Fillet
    } else if all(|p| matches!(p, Pick::SketchCurve { .. })) && app::extrude_pick(state).is_some() {
        PressPullTarget::Extrude
    } else {
        PressPullTarget::Ask
    }
}

/// Warum es gerade nichts zu drücken oder zu ziehen gibt (`None`: es geht).
pub fn blocked(state: &AppState) -> Option<String> {
    (state.solid_body_count() == 0 && state.sketch_features().is_empty())
        .then(|| tr!("press-pull-need-something"))
}

/// Öffnet das Fenster zur Auswahl.
pub fn open(ws: &mut Workspace) {
    if let Some(p) = ws.active_tab_mut().state.press_pull_profile.take() {
        return app::open_press_pull_profile(ws, p);
    }
    match target(&ws.active_tab().state) {
        PressPullTarget::Extrude => app::do_create(ws, app::CreateKind::Extrusion),
        PressPullTarget::Fillet => app::open_blend(ws, false),
        PressPullTarget::OffsetFace => app::open_press_pull_faces(ws),
        PressPullTarget::Ask => app::open_press_pull_ask(ws),
    }
}

/// Zeigt das Fenster ohne eindeutige Auswahl; `true`, solange es offen bleiben soll. Nach der
/// ersten Wahl öffnet das nächste Bild das passende Fenster ([`AppState::press_pull_picked`]).
pub fn show(ctx: &egui::Context, state: &mut AppState) -> bool {
    let clicked = profile_pick_ui::take_view_click(state);
    if state.press_pull_profile.is_some() {
        state.press_pull_picked = true;
        ctx.request_repaint();
        return true;
    }
    if let Some(PlaneClick::View(pick)) = clicked {
        state.set_selection(Some(pick));
        if target(state) != PressPullTarget::Ask {
            state.press_pull_picked = true;
            ctx.request_repaint();
            return true;
        }
    } else if state.selection.is_empty() && target(state) != PressPullTarget::Ask {
        // Eine Skizze im Browser gewählt.
        state.press_pull_picked = true;
        ctx.request_repaint();
        return true;
    }
    let mut open = true;
    let mut cancel = false;
    Dialog::new(tr!("action-press-pull"), DialogSize::Normal)
        .dock_key(KEY)
        .id(egui::Id::unique(KEY))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new((KEY, "grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(tr!("press-pull-selection"))
                        .on_hover_text(tr!("press-pull-tip"));
                    ui.label(tr!("extrude-slot-empty"));
                    ui.end_row();
                });
            ui.add_space(6.0);
            crate::dialog::button_row(ui, |ui| {
                ui.add_enabled(false, egui::Button::new(tr!("create-create")));
                cancel |= ui.button(tr!("common-cancel")).clicked();
            });
            cancel |= crate::surface_project_dialog::keys(ui, false).1;
        });
    profile_pick_ui::publish_filter(state, FILTER);
    let stays = open && !cancel;
    if !stays {
        state.press_pull_hover = None;
        ExtrudeForm::finish(state);
    }
    stays
}
