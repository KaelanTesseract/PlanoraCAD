//! Befehl „Krümmungskarte“ (Prüfen, TP 10f, Task 10): das Befehlsfenster mit Körperliste, Art,
//! Darstellung, Skala bzw. Grenze, Deckkraft und „Hohe Qualität“, seine Vorschau
//! ([`crate::curvature_map::CurvaturePreview`]) und die Wahl der Körper in Ansicht und Browser
//! ([`AppState::curvature_pick`], wie bei der Zebra-Analyse).
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen
//! (OK, Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert
//! sie in einem Rückgängig-Schritt. Grenzen werden in der Dokumenteinheit gezeigt und
//! eingegeben (1/mm oder 1/in), gespeichert in 1/mm.

use crate::center_of_mass::ComPick;
use crate::curvature_map::CurvaturePreview;
use crate::dialog::{Dialog, DialogSize};
use crate::mass_cache::body_index;
use crate::state::AppState;
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use egui::{Color32, Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::{
    ANALYSIS_VALUE_MAX, ANALYSIS_VALUE_MIN, CURVATURE_SCALE_MAX, CurvatureDef, CurvatureKind,
    CurvatureStyle, ZEBRA_OPACITY_MAX,
};
use planora_i18n::{DisplayUnit, current_unit, localize_decimal, parse_num, tr};

/// Befehlsfenster „Krümmungskarte“: die Eingaben und die bearbeitete Analyse (`None`: neu).
#[derive(Clone, Debug, PartialEq)]
pub struct CurvatureMapDialog {
    pub def: CurvatureDef,
    pub editing: Option<u32>,
}

/// Krümmung von 1/mm in die Anzeigeeinheit (1/mm oder 1/in).
pub fn curvature_in_unit(k_per_mm: f64, unit: DisplayUnit) -> f64 {
    k_per_mm * unit.mm_per_unit()
}

/// Krümmung aus der Anzeigeeinheit (1/mm oder 1/in) nach 1/mm.
pub fn curvature_from_unit(value: f64, unit: DisplayUnit) -> f64 {
    value / unit.mm_per_unit()
}

/// Kurzzeichen der Krümmung in der Einheit: „1/mm“ oder „1/in“.
pub fn curvature_symbol(unit: DisplayUnit) -> String {
    format!("1/{}", unit.symbol())
}

/// Anzeigetext einer Grenze: bis zu sechs Nachkommastellen ohne überflüssige Nullen, mit dem
/// Dezimaltrenner der Sprache.
pub fn format_limit(v: f64) -> String {
    let mut s = format!("{v:.6}");
    if s.contains('.') {
        s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
    }
    localize_decimal(&s)
}

impl CurvatureMapDialog {
    /// Neues Fenster mit der Vorauswahl `bodies` und den Vorgaben.
    pub fn new(bodies: Vec<BodyKey>) -> CurvatureMapDialog {
        CurvatureMapDialog {
            def: CurvatureDef::new(bodies),
            editing: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id` mit ihren gespeicherten Eingaben.
    pub fn edit(id: u32, def: CurvatureDef) -> CurvatureMapDialog {
        CurvatureMapDialog {
            def,
            editing: Some(id),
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

    /// Art der Karte; die übrigen Eingaben bleiben beim Wechsel erhalten.
    pub fn set_kind(&mut self, k: CurvatureKind) {
        self.def.kind = k;
    }

    /// Darstellung (nur bei Gauß sichtbar).
    pub fn set_style(&mut self, s: CurvatureStyle) {
        self.def.style = s;
    }

    /// Skala, geklemmt auf 0 bis 100.
    pub fn set_scale(&mut self, n: i64) {
        self.def.scale = n.clamp(0, i64::from(CURVATURE_SCALE_MAX)) as u32;
    }

    /// Wert einer Grenze in 1/mm aus der Eingabe `value` in `unit`: nicht endlich oder höchstens
    /// 0 gilt nicht (`None`, das Feld bleibt), sonst geklemmt auf 1e-6 bis 1e6.
    fn limit_from_input(value: f64, unit: DisplayUnit) -> Option<f64> {
        if !value.is_finite() || value <= 0.0 {
            return None;
        }
        Some(curvature_from_unit(value, unit).clamp(ANALYSIS_VALUE_MIN, ANALYSIS_VALUE_MAX))
    }

    /// Höchstgrenze (Hauptkrümmung Minimum) aus der Eingabe `value` in `unit`.
    pub fn set_upper_limit(&mut self, value: f64, unit: DisplayUnit) {
        if let Some(v) = Self::limit_from_input(value, unit) {
            self.def.upper_limit = v;
        }
    }

    /// Mindestgrenze (Hauptkrümmung Maximum) aus der Eingabe `value` in `unit`.
    pub fn set_lower_limit(&mut self, value: f64, unit: DisplayUnit) {
        if let Some(v) = Self::limit_from_input(value, unit) {
            self.def.lower_limit = v;
        }
    }

    /// Deckkraft in Prozent, geklemmt auf 0 bis 100.
    pub fn set_opacity(&mut self, pct: i64) {
        self.def.opacity_pct = pct.clamp(0, i64::from(ZEBRA_OPACITY_MAX)) as u32;
    }

    /// „Hohe Qualität“ ein oder aus.
    pub fn set_high_quality(&mut self, on: bool) {
        self.def.high_quality = on;
    }

    /// Übernimmt die Eingaben ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung (0, wenn nichts angelegt wurde).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        match self.editing {
            Some(id) => {
                state.document.edit_curvature(id, self.def.clone());
                id
            }
            None => state.document.add_curvature(self.def.clone()),
        }
    }

    /// Die Vorschau dieser Eingaben.
    fn preview(&self) -> CurvaturePreview {
        CurvaturePreview {
            editing: self.editing,
            def: self.def.clone(),
        }
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt. `exact`: die Grafikkarte kann die Krümmung berechnen.
    fn show(&mut self, ctx: &egui::Context, state: &mut AppState, exact: bool) -> Option<bool> {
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
        let has_mesh = self
            .def
            .bodies
            .iter()
            .any(|&k| body_index(state, k).is_some_and(|i| state.is_mesh(i)));
        let mut remove = None;
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let unit = current_unit();
        let mut kind = self.def.kind;
        let mut style = self.def.style;
        let mut scale = i64::from(self.def.scale);
        let mut opacity = i64::from(self.def.opacity_pct);
        let mut high_quality = self.def.high_quality;
        let upper_shown = curvature_in_unit(self.def.upper_limit, unit);
        let lower_shown = curvature_in_unit(self.def.lower_limit, unit);
        let (mut upper, mut lower) = (upper_shown, lower_shown);
        Dialog::new(tr!("curvature-title"), DialogSize::Normal)
            .dock_key("curvature_map")
            .id(egui::Id::unique("planora_curvature_map_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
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
                    ui.label(egui::RichText::new(tr!("curvature-kind")).strong());
                    ui.radio_value(&mut kind, CurvatureKind::Gauss, tr!("curvature-gauss"));
                    ui.radio_value(
                        &mut kind,
                        CurvatureKind::PrincipalMin,
                        tr!("curvature-principal-min"),
                    );
                    ui.radio_value(
                        &mut kind,
                        CurvatureKind::PrincipalMax,
                        tr!("curvature-principal-max"),
                    );
                    ui.add_space(theme::SPACE_1);
                    match kind {
                        CurvatureKind::Gauss => {
                            ui.label(egui::RichText::new(tr!("curvature-style")).strong());
                            ui.horizontal(|ui| {
                                ui.radio_value(
                                    &mut style,
                                    CurvatureStyle::Smooth,
                                    tr!("curvature-smooth"),
                                );
                                ui.radio_value(
                                    &mut style,
                                    CurvatureStyle::Bands,
                                    tr!("curvature-bands"),
                                );
                            });
                            ui.label(tr!("curvature-scale"));
                            ui.add(egui::Slider::new(
                                &mut scale,
                                0..=i64::from(CURVATURE_SCALE_MAX),
                            ));
                        }
                        CurvatureKind::PrincipalMin => {
                            ui.label(tr!("curvature-upper-limit"));
                            limit_field(ui, &mut upper, unit);
                        }
                        CurvatureKind::PrincipalMax => {
                            ui.label(tr!("curvature-lower-limit"));
                            limit_field(ui, &mut lower, unit);
                        }
                    }
                    ui.label(tr!("analysis-opacity"));
                    ui.add(
                        egui::Slider::new(&mut opacity, 0..=i64::from(ZEBRA_OPACITY_MAX))
                            .suffix(" %"),
                    );
                    ui.add_space(theme::SPACE_1);
                    ui.checkbox(&mut high_quality, tr!("analysis-high-quality"));
                    let hints = [
                        (!exact, tr!("curvature-unsupported")),
                        (has_mesh, tr!("curvature-mesh-bodies")),
                    ];
                    for (shown, text) in hints {
                        if shown {
                            ui.add_space(theme::SPACE_1);
                            ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
                        }
                    }
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile wie beim Schwerpunkt: sonst belegt die Rechts-nach-links-
                    // Anordnung die ganze freie Höhe.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(can_apply, egui::Button::new(tr!("analysis-ok")))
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
        self.set_kind(kind);
        self.set_style(style);
        self.set_scale(scale);
        self.set_opacity(opacity);
        self.set_high_quality(high_quality);
        // Eine Grenze nur übernehmen, wenn die Eingabe sie geändert hat (kein Hin und Her über
        // die Einheit).
        if upper != upper_shown {
            self.set_upper_limit(upper, unit);
        }
        if lower != lower_shown {
            self.set_lower_limit(lower, unit);
        }
        if ok {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

/// Zahlenfeld einer Grenze in der Dokumenteinheit mit dem Zeichen der Einheit; Eingaben, die
/// keine Zahl sind, lassen den Wert, Werte unter 0 prüft der Aufrufer.
fn limit_field(ui: &mut egui::Ui, value: &mut f64, unit: DisplayUnit) {
    let speed = (value.abs() * 0.01).max(1e-6);
    theme::field(
        ui,
        egui::DragValue::new(value)
            .speed(speed)
            .suffix(format!(" {}", curvature_symbol(unit)))
            .custom_formatter(|v, _| format_limit(v))
            .custom_parser(parse_num),
    );
}

// ---- Symbol -----------------------------------------------------------------------------------

/// Zeilensymbol im Browser: ein runder Ausschnitt mit drei schrägen Streifen im Farbverlauf
/// Grün, Gelb, Rot.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let r = rect.width().min(rect.height()) * 0.42;
    let (ink, _) = theme::center_of_mass_colors(dark);
    let c = rect.center();
    let along = egui::vec2(1.0, -1.0).normalized();
    let across = egui::vec2(1.0, 1.0).normalized();
    let width = r * 0.62;
    let colors = [
        Color32::from_rgb(26, 179, 51),
        Color32::from_rgb(242, 217, 26),
        Color32::from_rgb(230, 26, 26),
    ];
    for (k, color) in [-1.0_f32, 0.0, 1.0].into_iter().zip(colors) {
        let offset = k * r * 0.62;
        let half = (r * r - (offset.abs() + width * 0.5).powi(2))
            .max(0.0)
            .sqrt()
            .max(r * 0.3);
        let m = c + across * offset;
        p.line_segment(
            [m - along * half, m + along * half],
            Stroke::new(width, color),
        );
    }
    p.circle_stroke(c, r, Stroke::new(1.2, ink));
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
    if let Some(pick) = state.curvature_pick.as_mut() {
        pick.hover = hover;
        if let Some(b) = clicked {
            pick.clicked.push(b);
        }
    }
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, rect: Rect) -> Vec<Shape> {
    let Some(pick) = &state.curvature_pick else {
        return Vec::new();
    };
    let stroke = Stroke::new(2.0, theme::accent(state.dark));
    pick.chosen
        .iter()
        .copied()
        .chain(pick.hover)
        .filter(|&b| b < state.bodies.len() && !state.is_body_hidden(b))
        .flat_map(|b| crate::material_dialog::body_outline(state, rect, b, stroke))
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
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<CurvatureMapDialog>) {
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
    tab.close_blend_dialog();
    tab.close_dialogs();
    tab.measure_dialog = None;
    tab.state.measure_pick = None;
    tab.state.profile_pick = None;
    crate::center_of_mass::close(tab);
    crate::interference::close(tab);
    crate::zebra_dialog::close(tab);
    crate::min_radius_dialog::close(tab);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.curvature_pick = Some(ComPick::default());
    tab.state.curvature_preview = Some(d.preview());
    tab.curvature_map_dialog = Some(d);
}

/// Befehl „Krümmungskarte“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().curvature_map_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| Some(CurvatureMapDialog::new(selection_keys(tab))));
}

/// Bearbeiten der Krümmungskarte `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.curvature()?.clone();
        Some(CurvatureMapDialog::edit(id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus und Vorschau gehen
/// mit.
pub fn close(tab: &mut DocTab) {
    tab.curvature_map_dialog = None;
    tab.state.curvature_pick = None;
    tab.state.curvature_preview = None;
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.curvature_edit_request.take() {
        open_edit(ws, id);
    }
    let exact = ws.analysis_exact;
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.curvature_map_dialog.take() else {
        close(tab);
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Zebra).
    let s = &tab.state;
    let other = tab.dialog_open()
        || s.pending_pick.is_some()
        || s.profile_pick.is_some()
        || s.calibrate.is_some()
        || s.plane_pick.is_some()
        || s.edge_picking
        || s.measure_pick.is_some()
        || s.com_pick.is_some()
        || s.interference_pick.is_some()
        || s.zebra_pick.is_some()
        || s.min_radius_pick.is_some();
    if other {
        close(tab);
        return;
    }
    // Die bearbeitete Analyse gibt es nicht mehr (Rückgängig, gelöscht): Fenster zu, Eingaben
    // verworfen, mit Meldung in der Statuszeile statt still.
    let gone = dialog.editing.is_some_and(|id| {
        tab.state
            .document
            .analysis(id)
            .and_then(|a| a.curvature())
            .is_none()
    });
    if gone {
        close(tab);
        tab.state.message = Some(tr!("curvature-gone"));
        return;
    }
    // Klicks auf Körper aus Ansicht und Browser.
    let clicked = tab
        .state
        .curvature_pick
        .as_mut()
        .map(|p| std::mem::take(&mut p.clicked))
        .unwrap_or_default();
    for i in clicked {
        if let Some(b) = tab.state.bodies.get(i) {
            dialog.toggle(tab.state.document.body_key(b.source));
        }
    }
    let chosen: Vec<usize> = dialog
        .def
        .bodies
        .iter()
        .filter_map(|&k| body_index(&tab.state, k))
        .collect();
    tab.state
        .curvature_pick
        .get_or_insert_with(ComPick::default)
        .chosen = chosen;
    match dialog.show(ctx, &mut tab.state, exact) {
        None => {
            let preview = dialog.preview();
            if tab.state.curvature_preview.as_ref() != Some(&preview) {
                tab.state.curvature_preview = Some(preview);
            }
            tab.curvature_map_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
