//! Befehl „Zebra-Analyse“ (Prüfen, Spec Zebra, Task 9): das Befehlsfenster mit Körperliste,
//! Richtung, Wiederholungen, Deckkraft, „Streifen fixieren“ und „Hohe Qualität“, seine Vorschau
//! ([`crate::zebra::ZebraPreview`]) und die Wahl der Körper in Ansicht und Browser
//! ([`AppState::zebra_pick`], wie beim Schwerpunkt).
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen
//! (OK, Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert
//! sie in einem Rückgängig-Schritt.

use crate::center_of_mass::ComPick;
use crate::dialog::{Dialog, DialogSize};
use crate::mass_cache::body_index;
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use crate::zebra::ZebraPreview;
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::{
    ZEBRA_OPACITY_MAX, ZEBRA_REPETITIONS_MAX, ZEBRA_REPETITIONS_MIN, ZebraDef, ZebraDirection,
    ZebraView,
};
use planora_i18n::tr;
use planora_render::OrbitCamera;
use planora_render::analysis::StripeFrame;

/// Befehlsfenster „Zebra-Analyse“: die Eingaben und die bearbeitete Analyse (`None`: neu).
#[derive(Clone, Debug, PartialEq)]
pub struct ZebraDialog {
    pub def: ZebraDef,
    pub editing: Option<u32>,
    /// Hinweiszeile, nachdem die bearbeitete Analyse verschwunden ist
    /// ([`crate::inspect_windows::track_edited`]).
    pub gone_message: Option<String>,
    /// Kennung der verschwundenen bearbeiteten Analyse (zum Wiederverbinden nach Wiederholen).
    pub gone_id: Option<u32>,
}

impl ZebraDialog {
    /// Neues Fenster mit der Vorauswahl `bodies` und den Vorgaben.
    pub fn new(bodies: Vec<BodyKey>) -> ZebraDialog {
        ZebraDialog {
            def: ZebraDef::new(bodies),
            editing: None,
            gone_message: None,
            gone_id: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id` mit ihren gespeicherten Eingaben.
    pub fn edit(id: u32, def: ZebraDef) -> ZebraDialog {
        ZebraDialog {
            def,
            editing: Some(id),
            gone_message: None,
            gone_id: None,
        }
    }

    /// Nimmt den Körper `key` in die Auswahl auf oder heraus.
    pub fn toggle(&mut self, key: BodyKey) {
        match self.def.bodies.iter().position(|&b| b == key) {
            Some(i) => {
                self.def.bodies.remove(i);
            }
            None => self.def.bodies.push(key),
        }
    }

    /// Gibt es etwas zu bestätigen? Ohne Körper im Feld ist OK gesperrt.
    pub fn can_apply(&self) -> bool {
        !self.def.bodies.is_empty()
    }

    /// Wiederholungen, geklemmt auf 1 bis 100.
    pub fn set_repetitions(&mut self, n: i64) {
        let n = n.clamp(
            i64::from(ZEBRA_REPETITIONS_MIN),
            i64::from(ZEBRA_REPETITIONS_MAX),
        );
        self.def.repetitions = n as u32;
    }

    /// Deckkraft in Prozent, geklemmt auf 0 bis 100.
    pub fn set_opacity(&mut self, pct: i64) {
        self.def.opacity_pct = pct.clamp(0, i64::from(ZEBRA_OPACITY_MAX)) as u32;
    }

    /// „Streifen fixieren“: an friert Augpunkt und Blickbasis der Kamera `camera` ein (in f64
    /// orthonormalisiert, rechtshändig, Ruling F7); aus folgt wieder der Ansicht.
    pub fn set_fixed(&mut self, on: bool, camera: &OrbitCamera) {
        self.def.fixed = on.then(|| {
            let f = StripeFrame::from_camera(camera);
            ZebraView::orthonormal(f.eye.as_dvec3(), f.right.as_dvec3(), f.up.as_dvec3())
        });
    }

    /// Übernimmt die Eingaben ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung (0, wenn nichts angelegt wurde).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        match self.editing {
            Some(id) => {
                state.document.edit_zebra(id, self.def.clone());
                id
            }
            None => state.document.add_zebra(self.def.clone()),
        }
    }

    /// Die Vorschau dieser Eingaben.
    fn preview(&self) -> ZebraPreview {
        ZebraPreview {
            editing: self.editing,
            def: self.def.clone(),
        }
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt. `exact`: die Grafikkarte zeigt die Streifen genau.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState, exact: bool) -> Option<bool> {
        let gone_message = self.gone_message.clone();
        let names: Vec<(BodyKey, String)> = self
            .def
            .bodies
            .iter()
            .map(|&k| {
                let name = body_index(state, k)
                    .map(|i| state.bodies[i].name.clone())
                    .unwrap_or_else(|| tr!("analysis-body-gone"));
                (k, name)
            })
            .collect();
        let mut remove = None;
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let mut direction = self.def.direction;
        let mut repetitions = i64::from(self.def.repetitions);
        let mut opacity = i64::from(self.def.opacity_pct);
        let mut fixed = self.def.fixed.is_some();
        let mut high_quality = self.def.high_quality;
        let wireframe = state.active_wireframe();
        Dialog::new(tr!("zebra-title"), DialogSize::Normal)
            .dock_key("zebra")
            .id(egui::Id::unique("planora_zebra_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    crate::inspect_windows::show_wireframe_hint(ui, wireframe);
                    ui.label(egui::RichText::new(tr!("analysis-bodies")).strong());
                    if names.is_empty() {
                        ui.weak(tr!("analysis-pick-bodies"));
                    }
                    for (k, name) in &names {
                        ui.horizontal(|ui| {
                            ui.label(name);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button(tr!("analysis-remove")).clicked() {
                                        remove = Some(*k);
                                    }
                                },
                            );
                        });
                    }
                    ui.add_space(theme::SPACE_1);
                    ui.label(egui::RichText::new(tr!("zebra-direction")).strong());
                    ui.horizontal(|ui| {
                        ui.radio_value(
                            &mut direction,
                            ZebraDirection::Vertical,
                            tr!("zebra-vertical"),
                        );
                        ui.radio_value(
                            &mut direction,
                            ZebraDirection::Horizontal,
                            tr!("zebra-horizontal"),
                        );
                    });
                    ui.add_space(theme::SPACE_1);
                    ui.label(tr!("zebra-repetitions"));
                    ui.add(egui::Slider::new(
                        &mut repetitions,
                        i64::from(ZEBRA_REPETITIONS_MIN)..=i64::from(ZEBRA_REPETITIONS_MAX),
                    ));
                    ui.label(tr!("zebra-opacity"));
                    ui.add(
                        egui::Slider::new(&mut opacity, 0..=i64::from(ZEBRA_OPACITY_MAX))
                            .suffix(" %"),
                    );
                    ui.add_space(theme::SPACE_1);
                    ui.checkbox(&mut fixed, tr!("zebra-fix"));
                    ui.checkbox(&mut high_quality, tr!("zebra-high-quality"));
                    if !exact {
                        ui.add_space(theme::SPACE_1);
                        ui.add(
                            egui::Label::new(egui::RichText::new(tr!("zebra-approx")).weak())
                                .wrap(),
                        );
                    }
                    crate::inspect_windows::show_gone_hint(ui, gone_message.as_deref());
                    crate::zebra::show_upload_hints(ui, state);
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile wie beim Schwerpunkt: sonst belegt die Rechts-nach-links-
                    // Anordnung die ganze freie Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::dialog::ok_pressed(ui, can_apply)
                                | ui.add_enabled(can_apply, egui::Button::new(tr!("analysis-ok")))
                                    .clicked()
                            {
                                ok = true;
                            }
                            if ui.button(tr!("common-cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                },
            );
        if let Some(k) = remove {
            self.toggle(k);
        }
        self.def.direction = direction;
        self.set_repetitions(repetitions);
        self.set_opacity(opacity);
        if fixed != self.def.fixed.is_some() {
            self.set_fixed(fixed, state.camera());
        }
        self.def.high_quality = high_quality;
        if ok {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

// ---- Symbol -----------------------------------------------------------------------------------

/// Zeilensymbol im Browser: ein runder Ausschnitt mit drei schrägen dunklen Streifen auf hellem
/// Grund.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let r = rect.width().min(rect.height()) * 0.42;
    let (ink, light) = theme::center_of_mass_colors(dark);
    let c = rect.center();
    p.circle_filled(c, r, light);
    // Streifen schräg (45°), je mit ihrer Breite ganz im Kreis.
    let along = egui::vec2(1.0, -1.0).normalized();
    let across = egui::vec2(1.0, 1.0).normalized();
    let width = r * 0.3;
    for k in [-1.0_f32, 0.0, 1.0] {
        let offset = k * r * 0.6;
        let half = (r * r - (offset.abs() + width * 0.5).powi(2))
            .max(0.0)
            .sqrt();
        if half <= 0.0 {
            continue;
        }
        let m = c + across * offset;
        p.line_segment(
            [m - along * half, m + along * half],
            Stroke::new(width, ink),
        );
    }
    p.circle_stroke(c, r, Stroke::new(1.2, ink));
}

/// Symbol des Menüeintrags in „Prüfen“: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“.
pub fn menu_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::Zebra)
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist: Der Körper unter dem Zeiger wird
/// Hover, ein Klick darauf nimmt ihn in das Feld auf oder heraus.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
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
    if let Some(pick) = state.zebra_pick.as_mut() {
        pick.hover = hover;
        if let Some(b) = clicked {
            pick.clicked.push(b);
        }
    }
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    let Some(pick) = &state.zebra_pick else {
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

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Körper der Auswahl als Schlüssel.
fn selection_keys(tab: &DocTab) -> Vec<BodyKey> {
    tab.state
        .body_selection()
        .into_iter()
        .filter_map(|i| tab.state.bodies.get(i))
        .map(|b| tab.state.document.body_key(b.source))
        .collect()
}

/// Öffnet das Fenster `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in der
/// Ansicht); in alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<ZebraDialog>) {
    let tab = ws.active_tab_mut();
    if tab.read_only
        || matches!(
            tab.state.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
        )
    {
        return;
    }
    let Some(d) = dialog(tab) else {
        return;
    };
    crate::inspect_windows::close_others(tab, crate::inspect_windows::InspectWindow::Zebra);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.zebra_pick = Some(ComPick::default());
    tab.state.zebra_preview = Some(d.preview());
    tab.zebra_dialog = Some(d);
}

/// Befehl „Zebra-Analyse“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().zebra_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| Some(ZebraDialog::new(selection_keys(tab))));
}

/// Bearbeiten der Zebra-Analyse `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.zebra()?.clone();
        Some(ZebraDialog::edit(id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus und Vorschau gehen
/// mit.
pub fn close(tab: &mut DocTab) {
    tab.zebra_dialog = None;
    tab.state.zebra_pick = None;
    tab.state.zebra_preview = None;
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.zebra_edit_request.take() {
        open_edit(ws, id);
    }
    let exact = ws.analysis_exact;
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.zebra_dialog.take() else {
        close(tab);
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Schwerpunkt).
    let s = &tab.state;
    let other = tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking
        || s.measure_pick.is_some()
        || crate::inspect_windows::other_picking(s, crate::inspect_windows::InspectWindow::Zebra);
    if other {
        close(tab);
        return;
    }
    // Die bearbeitete Analyse gibt es nicht mehr (Rückgängig, gelöscht): Das Fenster bleibt mit
    // seinen Eingaben offen und legt bei OK neu an; die Vorschau folgt dem neuen Stand.
    crate::inspect_windows::track_edited(
        &mut dialog.editing,
        &mut dialog.gone_id,
        &mut dialog.gone_message,
        |id| {
            tab.state
                .document
                .analysis(id)
                .and_then(|a| a.zebra())
                .is_some()
        },
    );
    // Klicks auf Körper aus Ansicht und Browser.
    let clicked = tab
        .state
        .zebra_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for i in clicked {
        if let Some(b) = tab.state.bodies.get(i) {
            dialog.toggle(tab.state.document.body_key(b.source));
        }
    }
    // Ein Fenster in der Ansicht füllt das Feld (Ersetzen, Umschalt, Strg).
    let window = tab.state.zebra_pick.as_mut().and_then(|p| p.window.take());
    crate::window_target::take_body_window(&tab.state, window, &mut dialog.def.bodies);
    let chosen: Vec<usize> = dialog
        .def
        .bodies
        .iter()
        .filter_map(|&k| body_index(&tab.state, k))
        .collect();
    tab.state
        .zebra_pick
        .get_or_insert_with(ComPick::default)
        .chosen = chosen;
    match dialog.show(ctx, &mut tab.state, exact) {
        None => {
            let preview = dialog.preview();
            if tab.state.zebra_preview.as_ref() != Some(&preview) {
                tab.state.zebra_preview = Some(preview);
            }
            tab.zebra_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
