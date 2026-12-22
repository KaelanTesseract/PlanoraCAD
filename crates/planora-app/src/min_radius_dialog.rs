//! Befehl „Minimalradius“ (Prüfen, TP 10f, Task 11): das Befehlsfenster mit Körperliste,
//! größtem Werkzeugradius, Minimalradius, Deckkraft, „Scharfe Kanten“ und dem nur lesbaren Feld
//! „Kleinster Radius“, seine Vorschau ([`crate::curvature_map::MinRadiusPreview`]) und die Wahl
//! der Körper in Ansicht und Browser ([`AppState::min_radius_pick`], wie bei der Zebra-Analyse).
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen
//! (OK, Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert
//! sie in einem Rückgängig-Schritt. Radien werden in der Dokumenteinheit gezeigt und eingegeben
//! (mm oder in), gespeichert in mm.

use crate::center_of_mass::ComPick;
use crate::curvature_map::MinRadiusPreview;
use crate::curvature_map_dialog::{format_limit, input_changed};
use crate::dialog::{Dialog, DialogSize};
use crate::inspect_windows::{self, InspectWindow};
use crate::mass_cache::body_index;
use crate::min_radius_cache::{self, RadiusStatus};
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::{ANALYSIS_VALUE_MAX, ANALYSIS_VALUE_MIN, MinRadiusDef, ZEBRA_OPACITY_MAX};
use planora_i18n::{DisplayUnit, current_unit, parse_num, tr};

/// Befehlsfenster „Minimalradius“: die Eingaben und die bearbeitete Analyse (`None`: neu).
#[derive(Clone, Debug, PartialEq)]
pub struct MinRadiusDialog {
    pub def: MinRadiusDef,
    pub editing: Option<u32>,
    /// Hinweiszeile, nachdem die bearbeitete Analyse verschwunden ist
    /// ([`crate::inspect_windows::track_edited`]).
    pub gone_message: Option<String>,
    /// Kennung der verschwundenen bearbeiteten Analyse (zum Wiederverbinden nach Wiederholen).
    pub gone_id: Option<u32>,
}

/// Länge von mm in die Anzeigeeinheit (mm oder in).
pub fn length_in_unit(mm: f64, unit: DisplayUnit) -> f64 {
    mm / unit.mm_per_unit()
}

/// Länge aus der Anzeigeeinheit (mm oder in) nach mm.
pub fn length_from_unit(value: f64, unit: DisplayUnit) -> f64 {
    value * unit.mm_per_unit()
}

/// Radius in mm aus der Eingabe `value` in `unit`: nicht endlich oder höchstens 0 gilt nicht
/// (`None`, das Feld bleibt), sonst geklemmt auf 1e-6 bis 1e6.
fn radius_from_input(value: f64, unit: DisplayUnit) -> Option<f64> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    Some(length_from_unit(value, unit).clamp(ANALYSIS_VALUE_MIN, ANALYSIS_VALUE_MAX))
}

impl MinRadiusDialog {
    /// Neues Fenster mit der Vorauswahl `bodies` und den Vorgaben.
    pub fn new(bodies: Vec<BodyKey>) -> MinRadiusDialog {
        MinRadiusDialog {
            def: MinRadiusDef::new(bodies),
            editing: None,
            gone_message: None,
            gone_id: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id` mit ihren gespeicherten Eingaben.
    pub fn edit(id: u32, def: MinRadiusDef) -> MinRadiusDialog {
        MinRadiusDialog {
            def,
            editing: Some(id),
            gone_message: None,
            gone_id: None,
        }
    }

    /// Nimmt den Körper `key` in die Auswahl auf oder heraus.
    pub fn toggle(&mut self, key: BodyKey) {
        inspect_windows::toggle_body(&mut self.def.bodies, key);
    }

    /// Gibt es etwas zu bestätigen? Ohne Körper im Feld ist OK gesperrt.
    pub fn can_apply(&self) -> bool {
        !self.def.bodies.is_empty()
    }

    /// Größter Werkzeugradius aus der Eingabe `value` in `unit`; liegt der Minimalradius
    /// darüber, sinkt er mit.
    pub fn set_tool_radius(&mut self, value: f64, unit: DisplayUnit) {
        if let Some(v) = radius_from_input(value, unit) {
            self.def.tool_radius_mm = v;
            self.def.min_radius_mm = self.def.min_radius_mm.min(v);
        }
    }

    /// Minimalradius aus der Eingabe `value` in `unit`, höchstens der Werkzeugradius.
    pub fn set_min_radius(&mut self, value: f64, unit: DisplayUnit) {
        if let Some(v) = radius_from_input(value, unit) {
            self.def.min_radius_mm = v.min(self.def.tool_radius_mm);
        }
    }

    /// Deckkraft in Prozent, geklemmt auf 0 bis 100.
    pub fn set_opacity(&mut self, pct: i64) {
        self.def.opacity_pct = pct.clamp(0, i64::from(ZEBRA_OPACITY_MAX)) as u32;
    }

    /// „Scharfe Kanten“ ein oder aus.
    pub fn set_sharp_edges(&mut self, on: bool) {
        self.def.sharp_edges = on;
    }

    /// Übernimmt die Eingaben ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung (0, wenn nichts angelegt wurde).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        match self.editing {
            Some(id) => {
                state.document.edit_min_radius(id, self.def.clone());
                id
            }
            None => state.document.add_min_radius(self.def.clone()),
        }
    }

    /// Die Vorschau dieser Eingaben.
    fn preview(&self) -> MinRadiusPreview {
        MinRadiusPreview {
            editing: self.editing,
            def: self.def.clone(),
        }
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt. `exact`: die Grafikkarte kann die Krümmung berechnen.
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
        let has_mesh = self
            .def
            .bodies
            .iter()
            .any(|&k| body_index(state, k).is_some_and(|i| state.is_mesh(i)));
        let status = min_radius_cache::status(state, &self.def.bodies);
        // Der Wert entsteht im Hintergrund: bis er da ist, weiter zeichnen.
        if status == RadiusStatus::Computing {
            ctx.request_repaint();
        }
        let smallest = min_radius_cache::radius_text(status);
        let failed = status == RadiusStatus::Failed;
        let mut retry = false;
        let mut remove = None;
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let unit = current_unit();
        let mut opacity = i64::from(self.def.opacity_pct);
        let mut sharp = self.def.sharp_edges;
        let tool_shown = length_in_unit(self.def.tool_radius_mm, unit);
        let min_shown = length_in_unit(self.def.min_radius_mm, unit);
        let (mut tool, mut min) = (tool_shown, min_shown);
        let wireframe = state.active_wireframe();
        Dialog::new(tr!("min-radius-title"), DialogSize::Normal)
            .dock_key("min_radius")
            .id(egui::Id::unique("planora_min_radius_dialog"))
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
                    ui.label(tr!("min-radius-tool"));
                    radius_field(ui, &mut tool, unit);
                    ui.label(tr!("min-radius-min"));
                    radius_field(ui, &mut min, unit);
                    ui.label(tr!("analysis-opacity"));
                    ui.add(
                        egui::Slider::new(&mut opacity, 0..=i64::from(ZEBRA_OPACITY_MAX))
                            .suffix(" %"),
                    );
                    ui.add_space(theme::SPACE_1);
                    ui.checkbox(&mut sharp, tr!("min-radius-sharp"));
                    ui.add_space(theme::SPACE_1);
                    ui.horizontal(|ui| {
                        ui.label(tr!("min-radius-smallest"));
                        ui.label(theme::value(smallest.clone()));
                        // Gescheiterter Auftrag (Z-10f-1): neu starten ohne neuen Stand.
                        if failed && ui.button(tr!("analysis-retry")).clicked() {
                            retry = true;
                        }
                    });
                    let hints = [
                        (!exact, tr!("curvature-vertex-fallback")),
                        (has_mesh, tr!("curvature-mesh-bodies")),
                    ];
                    for (shown, text) in hints {
                        if shown {
                            ui.add_space(theme::SPACE_1);
                            ui.add(egui::Label::new(egui::RichText::new(text).weak()).wrap());
                        }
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
        if retry {
            min_radius_cache::retry(state, &self.def.bodies);
            // Der neue Auftrag läuft: gleich neu zeichnen, damit das Ergebnis ohne Mausbewegung
            // erscheint.
            ctx.request_repaint();
        }
        self.set_opacity(opacity);
        self.set_sharp_edges(sharp);
        // Einen Radius nur übernehmen, wenn die Eingabe ihn geändert hat (kein Hin und Her über
        // die Einheit, kein Runden über die Anzeige). Erst der Werkzeugradius, dann der
        // Minimalradius gegen den neuen Wert.
        if input_changed(tool, tool_shown) {
            self.set_tool_radius(tool, unit);
        }
        if input_changed(min, min_shown) {
            self.set_min_radius(min, unit);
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

/// Zahlenfeld eines Radius in der Dokumenteinheit mit dem Zeichen der Einheit; Eingaben, die
/// keine Zahl sind, lassen den Wert, Werte bis 0 prüft der Aufrufer.
fn radius_field(ui: &mut egui::Ui, value: &mut f64, unit: DisplayUnit) {
    let speed = (value.abs() * 0.01).max(1e-6);
    theme::field(
        ui,
        egui::DragValue::new(value)
            .speed(speed)
            .suffix(format!(" {}", unit.symbol()))
            .custom_formatter(|v, _| format_limit(v))
            .custom_parser(parse_num),
    );
}

// ---- Symbol -----------------------------------------------------------------------------------

/// Zeilensymbol im Browser: ein Kreisbogen (Rundung) mit rotem Innenteil.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let r = rect.width().min(rect.height()) * 0.42;
    let (ink, _) = theme::center_of_mass_colors(dark);
    // Mittelpunkt unten links: der Bogen läuft von oben nach rechts.
    let c = rect.center() + egui::vec2(-r * 0.75, r * 0.75);
    let arc = |radius: f32| -> Vec<egui::Pos2> {
        (0..=12)
            .map(|i| {
                let t = std::f32::consts::FRAC_PI_2 * i as f32 / 12.0;
                c + egui::vec2(t.cos(), -t.sin()) * radius
            })
            .collect()
    };
    let [_, _, red] = theme::analysis_glyph_colors();
    p.add(Shape::line(arc(r * 0.9), Stroke::new(r * 0.45, red)));
    p.add(Shape::line(arc(r * 1.5), Stroke::new(1.2, ink)));
}

/// Symbol des Menüeintrags in „Prüfen“: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“.
pub fn menu_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::MinRadius)
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist: Der Körper unter dem Zeiger wird
/// Hover, ein Klick darauf nimmt ihn in das Feld auf oder heraus.
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    inspect_windows::pick_input(response, rect, state, pick_mode);
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    inspect_windows::pick_outlines(state, pv, state.min_radius_pick.as_ref())
}

/// Der Wahlmodus dieses Fensters.
fn pick_mode(state: &mut AppState) -> &mut Option<ComPick> {
    &mut state.min_radius_pick
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in der
/// Ansicht); in alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<MinRadiusDialog>) {
    let tab = ws.active_tab_mut();
    if inspect_windows::open_blocked(tab) {
        return;
    }
    let Some(d) = dialog(tab) else {
        return;
    };
    inspect_windows::close_others(tab, InspectWindow::MinRadius);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.min_radius_pick = Some(ComPick::default());
    tab.state.min_radius_preview = Some(d.preview());
    tab.min_radius_dialog = Some(d);
}

/// Befehl „Minimalradius“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().min_radius_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| {
        Some(MinRadiusDialog::new(inspect_windows::selection_keys(tab)))
    });
}

/// Bearbeiten der Minimalradius-Analyse `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.min_radius()?.clone();
        Some(MinRadiusDialog::edit(id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus und Vorschau gehen
/// mit.
pub fn close(tab: &mut DocTab) {
    tab.min_radius_dialog = None;
    tab.state.min_radius_pick = None;
    tab.state.min_radius_preview = None;
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.min_radius_edit_request.take() {
        open_edit(ws, id);
    }
    let exact = ws.analysis_exact;
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.min_radius_dialog.take() else {
        close(tab);
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Zebra).
    if inspect_windows::interrupted(tab, InspectWindow::MinRadius) {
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
                .and_then(|a| a.min_radius())
                .is_some()
        },
    );
    // Klicks auf Körper aus Ansicht und Browser.
    inspect_windows::sync_body_pick(&mut tab.state, pick_mode, &mut dialog.def.bodies);
    match dialog.show(ctx, &mut tab.state, exact) {
        None => {
            let preview = dialog.preview();
            if tab.state.min_radius_preview.as_ref() != Some(&preview) {
                tab.state.min_radius_preview = Some(preview);
            }
            tab.min_radius_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
