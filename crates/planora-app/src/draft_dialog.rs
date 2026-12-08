//! Befehl „Entformschräge“ (Prüfen, Entformung 10g, Task 8): das Befehlsfenster mit Körpern,
//! Richtung samt „Richtung umkehren“, Entformschräge (Start, Stopp), Toleranzzone, Deckkraft und
//! „Hohe Qualität“ wie Fusion „Draft Analysis“, seine Vorschau
//! ([`crate::curvature_map::DraftPreview`]) und der Pfeil der Zugrichtung in der Ansicht.
//!
//! Die Körper kommen wie bei der Krümmungskarte über den Wahlmodus [`AppState::draft_pick`];
//! [`PickField`] schaltet nur, welches Feld die Klicks bekommt. Die Richtung kommt aus der
//! Ansicht (Kante, Fläche, Ebene) oder dem Ordner „Ursprung“ (Grundebene, Ursprungsachse) über
//! [`AppState::pull_pick`].
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen
//! (OK, Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert
//! sie in einem Rückgängig-Schritt. Winkel immer in Grad.

use crate::center_of_mass::ComPick;
use crate::curvature_map::DraftPreview;
use crate::curvature_map_dialog::format_limit;
use crate::dialog::{Dialog, DialogSize};
use crate::inspect_windows::{self, InspectWindow};
use crate::mass_cache::body_index;
use crate::plane_dialog::SlotValue;
use crate::pull_pick::{PickField, PullPick};
use crate::state::AppState;
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::{DRAFT_ANGLE_MAX, DirectionRef, DraftDef, PullDirection, ZEBRA_OPACITY_MAX};
use planora_i18n::{parse_num, tr};
use std::ops::RangeInclusive;

/// Eingaben des Fensters: wie [`DraftDef`], die Richtung aber noch offen (leeres Feld).
#[derive(Clone, Debug, PartialEq)]
pub struct DraftForm {
    pub bodies: Vec<BodyKey>,
    /// `None`: Feld leer (noch nicht gewählt oder der Bezug löst sich nicht mehr auf).
    pub direction: Option<DirectionRef>,
    pub flip: bool,
    /// Start der Entformschräge in Grad (≤ 0).
    pub angle_neg: f64,
    /// Stopp der Entformschräge in Grad (≥ 0).
    pub angle_pos: f64,
    /// Toleranzzone ein; ihre Winkel bleiben auch ausgeschaltet erhalten.
    pub tolerance: bool,
    pub tolerance_neg: f64,
    pub tolerance_pos: f64,
    pub opacity_pct: u32,
    pub high_quality: bool,
}

impl DraftForm {
    /// Neue Eingaben mit der Vorauswahl `bodies`, ohne Richtung, sonst mit den Vorgaben von
    /// [`DraftDef::new`].
    pub fn new(bodies: Vec<BodyKey>) -> DraftForm {
        let defaults = DraftDef::new(
            bodies,
            PullDirection {
                reference: DirectionRef::Axis(StdAxis::Z),
                flip: false,
            },
        );
        let mut form = DraftForm::from_def(&defaults);
        form.direction = None;
        form
    }

    /// Die gespeicherten Eingaben `def` (mit ihrer Richtung).
    pub fn from_def(def: &DraftDef) -> DraftForm {
        DraftForm {
            bodies: def.bodies.clone(),
            direction: Some(def.direction.reference.clone()),
            flip: def.direction.flip,
            angle_neg: def.angle_neg,
            angle_pos: def.angle_pos,
            tolerance: def.tolerance,
            tolerance_neg: def.tolerance_neg,
            tolerance_pos: def.tolerance_pos,
            opacity_pct: def.opacity_pct,
            high_quality: def.high_quality,
        }
    }

    /// Die Analyse dieser Eingaben; `None` ohne Körper, ohne Richtung oder mit ungültigen
    /// Winkeln (dann ist OK gesperrt).
    pub fn to_def(&self) -> Option<DraftDef> {
        if self.bodies.is_empty() {
            return None;
        }
        let reference = self.direction.clone()?;
        let mut def = DraftDef::new(
            self.bodies.clone(),
            PullDirection {
                reference,
                flip: self.flip,
            },
        );
        def.angle_neg = self.angle_neg;
        def.angle_pos = self.angle_pos;
        def.tolerance = self.tolerance;
        def.tolerance_neg = self.tolerance_neg;
        def.tolerance_pos = self.tolerance_pos;
        def.opacity_pct = self.opacity_pct;
        def.high_quality = self.high_quality;
        def.is_valid().then_some(def)
    }

    /// Start der Schräge, geklemmt auf −90° bis 0°; ein Toleranz-Start darüber geht mit (sonst
    /// sperrte ein ausgeblendeter Wert OK).
    pub fn set_angle_neg(&mut self, deg: f64) {
        if deg.is_finite() {
            self.angle_neg = deg.clamp(-DRAFT_ANGLE_MAX, 0.0);
            self.tolerance_neg = self.tolerance_neg.min(self.angle_neg);
        }
    }

    /// Stopp der Schräge, geklemmt auf 0° bis 90°; ein Toleranz-Stopp darunter geht mit.
    pub fn set_angle_pos(&mut self, deg: f64) {
        if deg.is_finite() {
            self.angle_pos = deg.clamp(0.0, DRAFT_ANGLE_MAX);
            self.tolerance_pos = self.tolerance_pos.max(self.angle_pos);
        }
    }

    /// Start der Toleranzzone, geklemmt auf −90° bis Start der Schräge.
    pub fn set_tolerance_neg(&mut self, deg: f64) {
        if deg.is_finite() {
            self.tolerance_neg = deg.clamp(-DRAFT_ANGLE_MAX, self.angle_neg.min(0.0));
        }
    }

    /// Stopp der Toleranzzone, geklemmt auf Stopp der Schräge bis 90°.
    pub fn set_tolerance_pos(&mut self, deg: f64) {
        if deg.is_finite() {
            self.tolerance_pos = deg.clamp(self.angle_pos.max(0.0), DRAFT_ANGLE_MAX);
        }
    }

    /// Deckkraft in Prozent, geklemmt auf 0 bis 100.
    pub fn set_opacity(&mut self, pct: i64) {
        self.opacity_pct = pct.clamp(0, i64::from(ZEBRA_OPACITY_MAX)) as u32;
    }
}

/// Befehlsfenster „Entformschräge“: die Eingaben, die bearbeitete Analyse (`None`: neu) und
/// das Feld, das die Klicks bekommt.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftDialog {
    pub form: DraftForm,
    pub editing: Option<u32>,
    pub pick: PickField,
}

/// Das erste Feld beim Öffnen: ohne Körper „Körper“, sonst „Richtung“, wenn sie fehlt.
fn first_field(form: &DraftForm) -> PickField {
    if !form.bodies.is_empty() && form.direction.is_none() {
        PickField::Direction
    } else {
        PickField::Bodies
    }
}

impl DraftDialog {
    /// Neues Fenster mit der Vorauswahl `bodies` und den Vorgaben.
    pub fn new(bodies: Vec<BodyKey>) -> DraftDialog {
        let form = DraftForm::new(bodies);
        DraftDialog {
            pick: first_field(&form),
            form,
            editing: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id`. Löst sich ihr Richtungsbezug nicht mehr auf
    /// (Fläche gelöscht, zurückgerollt, nicht mehr eben), bleibt das Feld „Richtung“ leer.
    pub fn edit(state: &AppState, id: u32, def: &DraftDef) -> DraftDialog {
        let mut form = DraftForm::from_def(def);
        if crate::direction_cache::resolved_direction(state, &def.direction.reference).is_none() {
            form.direction = None;
        }
        DraftDialog {
            pick: first_field(&form),
            form,
            editing: Some(id),
        }
    }

    /// Gibt es etwas zu bestätigen? Ohne Körper, ohne Richtung oder mit ungültigen Winkeln ist
    /// OK gesperrt.
    pub fn can_apply(&self) -> bool {
        self.form.to_def().is_some()
    }

    /// Übernimmt die Eingaben ins Dokument: legt die Analyse an oder ändert sie. Liefert die
    /// Kennung (0, wenn nichts angelegt wurde).
    pub fn apply(&self, state: &mut AppState) -> u32 {
        let Some(def) = self.form.to_def() else {
            return 0;
        };
        match self.editing {
            Some(id) => {
                state.document.edit_draft(id, def);
                id
            }
            None => state.document.add_draft(def),
        }
    }

    /// Die Vorschau dieser Eingaben (`None`, solange sie keine gültige Analyse ergeben).
    fn preview(&self) -> Option<DraftPreview> {
        Some(DraftPreview {
            editing: self.editing,
            def: self.form.to_def()?,
        })
    }

    /// Zeigt das Fenster; liefert `Some(true)` bei OK, `Some(false)` bei Abbrechen und `None`,
    /// solange es offen bleibt.
    fn show(&mut self, ctx: &egui::Context, state: &AppState) -> Option<bool> {
        let names: Vec<(BodyKey, String)> = self
            .form
            .bodies
            .iter()
            .map(|&k| {
                let name = body_index(state, k)
                    .map(|i| state.bodies[i].name.clone())
                    .unwrap_or_else(|| tr!("analysis-body-gone"));
                (k, name)
            })
            .collect();
        let direction_text = self
            .form
            .direction
            .as_ref()
            .map(|d| describe_direction(state, d));
        let mut remove = None;
        let mut clear_direction = false;
        let (mut ok, mut cancel, mut esc) = (false, false, false);
        let mut open = true;
        let popup_open = egui::Popup::is_any_open(ctx);
        let can_apply = self.can_apply();
        let mut pick = self.pick;
        let mut flip = self.form.flip;
        let shown = (
            self.form.angle_neg,
            self.form.angle_pos,
            self.form.tolerance_neg,
            self.form.tolerance_pos,
        );
        let (mut a_neg, mut a_pos, mut t_neg, mut t_pos) = shown;
        let mut tolerance = self.form.tolerance;
        let mut opacity = i64::from(self.form.opacity_pct);
        let mut high_quality = self.form.high_quality;
        Dialog::new(tr!("draft-title"), DialogSize::Normal)
            .dock_key("draft")
            .id(egui::Id::unique("planora_draft_dialog"))
            .open(&mut open)
            .show_with_footer(
                ctx,
                |ui| {
                    // 1. Körper (Feld wählen: Klick auf die Überschrift).
                    let head = egui::RichText::new(tr!("analysis-bodies")).strong();
                    if ui
                        .selectable_label(pick == PickField::Bodies, head)
                        .clicked()
                    {
                        pick = PickField::Bodies;
                    }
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
                    // 2. Richtung und „Richtung umkehren“.
                    ui.add_space(theme::SPACE_1);
                    let head = egui::RichText::new(tr!("draft-direction")).strong();
                    if ui
                        .selectable_label(pick == PickField::Direction, head)
                        .clicked()
                    {
                        pick = PickField::Direction;
                    }
                    match &direction_text {
                        None => {
                            ui.weak(tr!("draft-pick-direction"));
                        }
                        Some(text) => {
                            ui.horizontal(|ui| {
                                ui.label(text);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button(tr!("analysis-remove")).clicked() {
                                            clear_direction = true;
                                        }
                                    },
                                );
                            });
                        }
                    }
                    ui.checkbox(&mut flip, tr!("draft-flip"));
                    // 3. Entformschräge.
                    ui.add_space(theme::SPACE_1);
                    ui.label(egui::RichText::new(tr!("draft-angle")).strong());
                    angle_row(ui, tr!("draft-start"), &mut a_neg, -DRAFT_ANGLE_MAX..=0.0);
                    angle_row(ui, tr!("draft-stop"), &mut a_pos, 0.0..=DRAFT_ANGLE_MAX);
                    // 4. Toleranzzone (Winkel nur bei eingeschaltetem Schalter sichtbar).
                    ui.add_space(theme::SPACE_1);
                    ui.checkbox(&mut tolerance, tr!("draft-tolerance"));
                    if tolerance {
                        angle_row(
                            ui,
                            tr!("draft-start"),
                            &mut t_neg,
                            -DRAFT_ANGLE_MAX..=shown.0,
                        );
                        angle_row(ui, tr!("draft-stop"), &mut t_pos, shown.1..=DRAFT_ANGLE_MAX);
                    }
                    // 5. Deckkraft, 6. Hohe Qualität.
                    ui.add_space(theme::SPACE_1);
                    ui.label(tr!("analysis-opacity"));
                    ui.add(
                        egui::Slider::new(&mut opacity, 0..=i64::from(ZEBRA_OPACITY_MAX))
                            .suffix(" %"),
                    );
                    ui.add_space(theme::SPACE_1);
                    ui.checkbox(&mut high_quality, tr!("analysis-high-quality"));
                    if !popup_open && crate::dialog::escape_pressed(ui, true) {
                        esc = true;
                    }
                },
                |ui| {
                    // Eigene Zeile wie bei der Krümmungskarte: sonst belegt die Rechts-nach-
                    // links-Anordnung die ganze freie Höhe.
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
            inspect_windows::toggle_body(&mut self.form.bodies, k);
        }
        if clear_direction {
            self.form.direction = None;
            pick = PickField::Direction;
        }
        self.pick = pick;
        self.form.flip = flip;
        // Nur geänderte Winkel übernehmen (Schräge vor Toleranz, die ihr folgt).
        if a_neg != shown.0 {
            self.form.set_angle_neg(a_neg);
        }
        if a_pos != shown.1 {
            self.form.set_angle_pos(a_pos);
        }
        if t_neg != shown.2 {
            self.form.set_tolerance_neg(t_neg);
        }
        if t_pos != shown.3 {
            self.form.set_tolerance_pos(t_pos);
        }
        self.form.tolerance = tolerance;
        self.form.set_opacity(opacity);
        self.form.high_quality = high_quality;
        if ok {
            Some(true)
        } else if cancel || esc || !open {
            Some(false)
        } else {
            None
        }
    }
}

/// Zeile „Start“ bzw. „Stopp“ (`label`) mit einem Winkel in Grad; Ziehen und Eingabe sind auf
/// `range` geklemmt.
fn angle_row(ui: &mut egui::Ui, label: String, value: &mut f64, range: RangeInclusive<f64>) {
    ui.horizontal(|ui| {
        ui.label(label);
        theme::field(
            ui,
            egui::DragValue::new(value)
                .speed(0.1)
                .range(range)
                // Ein ungültiger Wert bleibt sichtbar stehen (OK gesperrt) statt still geklemmt.
                .clamp_existing_to_range(false)
                .suffix("°")
                .custom_formatter(|v, _| format_limit(v))
                .custom_parser(parse_num),
        );
    });
}

/// Text des Felds „Richtung“ („X-Achse“, „XY-Ebene“, „Fläche von Quader 1“ …), wie im Fenster
/// der Ebene.
pub fn describe_direction(state: &AppState, d: &DirectionRef) -> String {
    let v = match d {
        DirectionRef::Axis(a) => SlotValue::Axis(AxisRef::Standard(*a)),
        DirectionRef::Plane(b) => SlotValue::Base(b.clone()),
        DirectionRef::Edge(e) => SlotValue::Axis(AxisRef::Edge(e.clone())),
        DirectionRef::Face(f) => SlotValue::Face(f.clone()),
    };
    crate::plane_dialog::describe(state, &v)
}

// ---- Symbol -----------------------------------------------------------------------------------

/// Zeilensymbol im Browser: ein nach oben schmaler werdender Block (Entformschräge) in Grün mit
/// dem Pfeil der Zugrichtung darüber.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let r = rect.width().min(rect.height()) * 0.42;
    let (ink, _) = theme::center_of_mass_colors(dark);
    let [green, _, _] = theme::analysis_glyph_colors();
    let c = rect.center();
    let bottom = c.y + r;
    let top = c.y - r * 0.1;
    let block = vec![
        egui::pos2(c.x - r, bottom),
        egui::pos2(c.x + r, bottom),
        egui::pos2(c.x + r * 0.6, top),
        egui::pos2(c.x - r * 0.6, top),
    ];
    p.add(Shape::convex_polygon(block, green, Stroke::new(1.2, ink)));
    let tip = egui::pos2(c.x, c.y - r);
    let foot = egui::pos2(c.x, top - r * 0.1);
    p.line_segment([foot, tip], Stroke::new(1.2, ink));
    p.line_segment(
        [tip, tip + egui::vec2(-r * 0.3, r * 0.3)],
        Stroke::new(1.2, ink),
    );
    p.line_segment(
        [tip, tip + egui::vec2(r * 0.3, r * 0.3)],
        Stroke::new(1.2, ink),
    );
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist. Feld „Körper“: wie bei der
/// Krümmungskarte nimmt ein Klick den Körper auf oder heraus. Feld „Richtung“: Kante, Fläche
/// oder Ebene unter dem Zeiger wird hervorgehoben, ein Klick setzt die Richtung (oder meldet,
/// dass der Treffer nicht taugt).
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    if !crate::pull_pick::picking_direction(state) {
        state.set_hover(None);
        inspect_windows::pick_input(response, rect, state, pick_mode);
        return;
    }
    if let Some(p) = state.draft_pick.as_mut() {
        p.hover = None;
    }
    // Wie im Ebenen-Fenster: auch die Grundebenen (hinter Flächen) sind wählbar.
    let hit = response.hover_pos().and_then(|p| {
        let cursor = glam::Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = glam::Vec2::new(rect.width(), rect.height());
        let filter = crate::pull_pick::filter_for(PickField::Direction);
        state.plane_click_at(cursor, viewport, filter)
    });
    crate::viewport::hover_plane_click(state, hit);
    if response.clicked()
        && let Some(h) = hit
    {
        let found = crate::pull_pick::direction_from_click(state, h);
        if let Some(p) = state.pull_pick.as_mut() {
            p.rejected = found.is_none();
            if found.is_some() {
                p.clicked = found;
            }
        }
    }
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, rect: Rect) -> Vec<Shape> {
    inspect_windows::pick_outlines(state, rect, state.draft_pick.as_ref())
}

/// Pfeil der Zugrichtung, solange ein Fenster mit Richtung offen ist und die Richtung sich
/// auflöst (auch bei ungültigen Winkeln): an der Mitte der gewählten Körper.
pub fn paint_arrow(painter: &egui::Painter, rect: Rect, state: &AppState) {
    if let Some((origin, dirs)) = crate::pull_arrow::arrow_of(state) {
        crate::pull_arrow::paint(painter, rect, state, origin, &dirs);
    }
}

/// Der Wahlmodus dieses Fensters.
fn pick_mode(state: &mut AppState) -> &mut Option<ComPick> {
    &mut state.draft_pick
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in der
/// Ansicht); in alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<DraftDialog>) {
    let tab = ws.active_tab_mut();
    if inspect_windows::open_blocked(tab) {
        return;
    }
    let Some(d) = dialog(tab) else {
        return;
    };
    inspect_windows::close_others(tab, InspectWindow::Draft);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.draft_pick = Some(ComPick::default());
    tab.state.pull_pick = Some(PullPick::new(d.pick));
    tab.state.draft_preview = d.preview();
    tab.draft_dialog = Some(d);
}

/// Befehl „Entformschräge“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().draft_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| {
        Some(DraftDialog::new(inspect_windows::selection_keys(tab)))
    });
}

/// Bearbeiten der Entformschräge `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.draft()?;
        Some(DraftDialog::edit(&tab.state, id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus, Richtungswahl
/// samt Hervorhebung und Vorschau gehen mit.
pub fn close(tab: &mut DocTab) {
    if crate::pull_pick::picking_direction(&tab.state) {
        tab.state.set_hover(None);
    }
    tab.draft_dialog = None;
    tab.state.draft_pick = None;
    tab.state.pull_pick = None;
    tab.state.draft_preview = None;
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.draft_edit_request.take() {
        open_edit(ws, id);
    }
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.draft_dialog.take() else {
        // Nur einen verwaisten eigenen Wahlmodus wegräumen: Die Richtungswahl kann einem anderen
        // Fenster gehören, und Schließen nimmt die Vorschau ohnehin mit.
        if tab.state.draft_pick.is_some() {
            close(tab);
        }
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Zebra).
    if inspect_windows::interrupted(tab, InspectWindow::Draft) {
        close(tab);
        return;
    }
    // Die bearbeitete Analyse gibt es nicht mehr (Rückgängig, gelöscht): Fenster zu, Eingaben
    // verworfen, mit Meldung in der Statuszeile statt still.
    let gone = dialog.editing.is_some_and(|id| {
        tab.state
            .document
            .analysis(id)
            .and_then(|a| a.draft())
            .is_none()
    });
    if gone {
        close(tab);
        tab.state.message = Some(tr!("draft-gone"));
        return;
    }
    // Klicks auf Körper aus Ansicht und Browser zählen nur im Feld „Körper“.
    if dialog.pick == PickField::Direction
        && let Some(p) = tab.state.draft_pick.as_mut()
    {
        p.clicked.clear();
    }
    inspect_windows::sync_body_pick(&mut tab.state, pick_mode, &mut dialog.form.bodies);
    // Eine angeklickte Richtung (Ansicht oder Ordner „Ursprung“).
    if let Some(d) = tab.state.pull_pick.as_mut().and_then(|p| p.clicked.take()) {
        dialog.form.direction = Some(d);
    }
    match dialog.show(ctx, &tab.state) {
        None => {
            let preview = dialog.preview();
            if tab.state.draft_preview != preview {
                tab.state.draft_preview = preview;
            }
            let pull = tab
                .state
                .pull_pick
                .get_or_insert_with(|| PullPick::new(dialog.pick));
            if pull.field != dialog.pick {
                pull.field = dialog.pick;
                pull.rejected = false;
            }
            // Pfeil aus den Eingaben, nicht aus der Vorschau (die fehlt bei ungültigen Winkeln).
            let arrow = dialog.form.direction.clone().map(|reference| {
                (
                    dialog.form.bodies.clone(),
                    PullDirection {
                        reference,
                        flip: dialog.form.flip,
                    },
                )
            });
            if pull.arrow != arrow {
                pull.arrow = arrow;
            }
            tab.draft_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok && dialog.can_apply() {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
