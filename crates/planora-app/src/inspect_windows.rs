//! Die Befehlsfenster unter „Prüfen“ (Schwerpunkt, Querschnitt, Interferenz, Zebra,
//! Krümmungskarte, Minimalradius, Isokurven, Krümmungskamm, Entformschräge, Zugänglichkeit) schließen sich gegenseitig: nur eines wählt in der Ansicht.
//! Die Liste dieser Fenster steht nur hier ([`InspectWindow::ALL`]); ein neues Prüffenster
//! ergänzt sie an dieser einen Stelle.
//!
//! Dazu die Teile, die die Fenster der Flächenanalysen (Krümmungskarte, Minimalradius) gleich
//! haben: Sperre beim Öffnen, Vorauswahl, Ende durch andere Fenster und das Feld „Körper“ mit
//! Klicks aus Ansicht und Browser ([`ComPick`]).

use crate::center_of_mass::ComPick;
use crate::mass_cache::body_index;
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::DocTab;
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_i18n::tr;

/// Ein Befehlsfenster unter „Prüfen“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectWindow {
    CenterOfMass,
    Section,
    Interference,
    Zebra,
    Curvature,
    MinRadius,
    Isocurve,
    CurvatureComb,
    Draft,
    Accessibility,
}

impl InspectWindow {
    /// Alle Prüffenster.
    pub const ALL: [InspectWindow; 10] = [
        InspectWindow::CenterOfMass,
        InspectWindow::Section,
        InspectWindow::Interference,
        InspectWindow::Zebra,
        InspectWindow::Curvature,
        InspectWindow::MinRadius,
        InspectWindow::Isocurve,
        InspectWindow::CurvatureComb,
        InspectWindow::Draft,
        InspectWindow::Accessibility,
    ];

    /// Schließt dieses Fenster des Tabs samt Wahlmodus und Vorschau (ohne Wirkung auf das
    /// Dokument).
    fn close(self, tab: &mut DocTab) {
        match self {
            InspectWindow::CenterOfMass => crate::center_of_mass::close(tab),
            // Wie in `DocTab::close_dialogs`.
            InspectWindow::Section => {
                tab.section_dialog = None;
                tab.state.section_live = None;
            }
            InspectWindow::Interference => crate::interference::close(tab),
            InspectWindow::Zebra => crate::zebra_dialog::close(tab),
            InspectWindow::Curvature => crate::curvature_map_dialog::close(tab),
            InspectWindow::MinRadius => crate::min_radius_dialog::close(tab),
            InspectWindow::Isocurve => crate::iso_dialog::close(tab),
            InspectWindow::CurvatureComb => crate::comb_dialog::close(tab),
            InspectWindow::Draft => crate::draft_dialog::close(tab),
            InspectWindow::Accessibility => crate::access_dialog::close(tab),
        }
    }

    /// Wählt dieses Fenster gerade Körper in der Ansicht? Der Querschnitt hat keinen eigenen
    /// Wahlmodus (seine Ebenenwahl prüfen die Fenster selbst über `plane_pick`).
    fn picking(self, state: &AppState) -> bool {
        match self {
            InspectWindow::CenterOfMass => state.com_pick.is_some(),
            InspectWindow::Section => false,
            InspectWindow::Interference => state.interference_pick.is_some(),
            InspectWindow::Zebra => state.zebra_pick.is_some(),
            InspectWindow::Curvature => state.curvature_pick.is_some(),
            InspectWindow::MinRadius => state.min_radius_pick.is_some(),
            InspectWindow::Isocurve => state.iso_pick.is_some(),
            InspectWindow::CurvatureComb => state.comb_pick.is_some(),
            InspectWindow::Draft => state.draft_pick.is_some(),
            InspectWindow::Accessibility => state.access_pick.is_some(),
        }
    }
}

/// Vor dem Öffnen des Prüffensters `opening`: die übrigen Fenster und Wahlmodi des Tabs
/// schließen (nur eines wählt in der Ansicht), darunter alle anderen Prüffenster.
pub fn close_others(tab: &mut DocTab, opening: InspectWindow) {
    tab.close_blend_dialog();
    tab.close_dialogs();
    tab.measure_dialog = None;
    tab.state.measure_pick = None;
    tab.state.profile_pick = None;
    for w in InspectWindow::ALL {
        if w != opening {
            w.close(tab);
        }
    }
}

/// Wählt ein anderes Prüffenster als `own` gerade in der Ansicht? Dann endet `own`.
pub fn other_picking(state: &AppState, own: InspectWindow) -> bool {
    InspectWindow::ALL
        .into_iter()
        .any(|w| w != own && w.picking(state))
}

// ---- Gemeinsames der Flächenanalyse-Fenster ---------------------------------------------------

/// In alten Versionen, in der Zeichnung und in einem Plug-in-Bereich öffnet kein
/// Analysefenster.
pub fn open_blocked(tab: &DocTab) -> bool {
    tab.read_only
        || matches!(
            tab.state.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
        )
}

/// Körper der Auswahl als Schlüssel (Vorauswahl des Felds „Körper“).
pub fn selection_keys(tab: &DocTab) -> Vec<BodyKey> {
    tab.state
        .body_selection()
        .into_iter()
        .filter_map(|i| tab.state.bodies.get(i))
        .map(|b| tab.state.document.body_key(b.source))
        .collect()
}

/// Ein anderes Fenster oder ein anderer Wahlmodus beendet das offene Fenster `own`.
pub fn interrupted(tab: &DocTab, own: InspectWindow) -> bool {
    let s = &tab.state;
    tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking
        || s.measure_pick.is_some()
        || other_picking(s, own)
}

/// Stimmt das Fenster mit der bearbeiteten Analyse ab (jedes Bild): verschwindet sie (Rückgängig
/// ihres Anlegens, gelöscht), merkt `gone` ihre Kennung, `editing` wird `None` und `message` hält
/// den Hinweis (das Fenster bleibt mit seinen Eingaben offen, OK legt neu an); kommt sie durch
/// Wiederholen oder Rückgängig zurück, wird wieder sie bearbeitet und der Hinweis verschwindet.
/// Die Eingaben und die Vorschau des Fensters bleiben dabei unberührt.
pub fn track_edited(
    editing: &mut Option<u32>,
    gone: &mut Option<u32>,
    message: &mut Option<String>,
    exists: impl Fn(u32) -> bool,
) {
    if let Some(id) = *editing {
        if !exists(id) {
            *gone = Some(id);
            *editing = None;
            *message = Some(tr!("analysis-gone-recreate"));
        }
    } else if let Some(id) = gone.filter(|&id| exists(id)) {
        *editing = Some(id);
        *gone = None;
        *message = None;
    }
}

/// Zeigt die Hinweiszeile aus [`track_edited`] (schwach, umbrechend), falls es eine gibt.
pub fn show_gone_hint(ui: &mut egui::Ui, message: Option<&str>) {
    if let Some(text) = message {
        ui.add_space(theme::SPACE_1);
        ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
    }
}

/// Hinweis in den Analysefenstern, wenn das aktive Fenster ein Drahtkörper zeigt: Ohne sichtbare
/// Flächen bleibt die Färbung der Analyse unsichtbar (Spec §5.6).
pub fn show_wireframe_hint(ui: &mut egui::Ui, wireframe: bool) {
    if wireframe {
        ui.add(egui::Label::new(egui::RichText::new(tr!("analysis-wireframe-hint")).weak()).wrap());
        ui.add_space(theme::SPACE_1);
    }
}

/// Nimmt den Körper `key` in `bodies` auf oder heraus.
pub fn toggle_body(bodies: &mut Vec<BodyKey>, key: BodyKey) {
    match bodies.iter().position(|&b| b == key) {
        Some(i) => {
            bodies.remove(i);
        }
        None => bodies.push(key),
    }
}

/// Je Bild: Klicks auf Körper aus Ansicht und Browser (im Wahlmodus `pick`) schalten sie in
/// `bodies` um; danach zeigt der Wahlmodus die Körper des Felds als gewählt.
pub fn sync_body_pick(
    state: &mut AppState,
    pick: fn(&mut AppState) -> &mut Option<ComPick>,
    bodies: &mut Vec<BodyKey>,
) {
    let clicked = pick(state)
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for i in clicked {
        if let Some(b) = state.bodies.get(i) {
            let key = state.document.body_key(b.source);
            toggle_body(bodies, key);
        }
    }
    // Ein Fenster in der Ansicht füllt das Feld (Ersetzen, Umschalt, Strg).
    let window = pick(state).as_mut().and_then(|p| p.window.take());
    crate::window_target::take_body_window(state, window, bodies);
    let chosen: Vec<usize> = bodies
        .iter()
        .filter_map(|&k| body_index(state, k))
        .collect();
    pick(state).get_or_insert_with(ComPick::default).chosen = chosen;
}

/// Eingabe der Ansicht, solange ein Analysefenster mit dem Wahlmodus `pick` offen ist: Der
/// Körper unter dem Zeiger wird Hover, ein Klick darauf nimmt ihn in das Feld auf oder heraus.
pub fn pick_input(
    response: &egui::Response,
    rect: Rect,
    state: &mut AppState,
    pick: fn(&mut AppState) -> &mut Option<ComPick>,
) {
    let mut hover = None;
    let mut clicked = None;
    if let Some(p) = response.hover_pos() {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        hover = state
            .pick_with(cursor, viewport, crate::state::PickFilter::GEOMETRY)
            .and_then(crate::state::pick_body_of);
        if response.clicked() {
            clicked = hover;
        }
    }
    if let Some(p) = pick(state).as_mut() {
        p.hover = hover;
        if let Some(b) = clicked {
            p.clicked.push(b);
        }
    }
}

/// Umrisse der Körper im Feld eines Analysefensters (Wahlmodus `pick`) und unter dem Zeiger.
pub fn pick_outlines(state: &AppState, pv: &PaneView, pick: Option<&ComPick>) -> Vec<Shape> {
    let Some(pick) = pick else {
        return Vec::new();
    };
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    pick.chosen
        .iter()
        .copied()
        .chain(pick.hover)
        .filter(|&b| b < state.bodies.len() && !state.is_body_hidden(b))
        .flat_map(|b| crate::material_dialog::body_outline(state, pv, b, stroke))
        .collect()
}
