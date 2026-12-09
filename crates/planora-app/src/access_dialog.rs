//! Befehl „Zugänglichkeit“ (Prüfen, Entformung 10g, Task 9): das Befehlsfenster mit Körpern,
//! Richtung, „Richtung ändern“ (Richtung 1, Richtung 2 umgekehrt, Beide) und Deckkraft wie
//! Fusion „Accessibility Analysis“, seine Vorschau ([`crate::curvature_map::AccessPreview`]) und
//! der Pfeil der Blickrichtung in der Ansicht.
//!
//! Aufbau wie [`crate::draft_dialog`]: Die Körper kommen über den Wahlmodus
//! [`AppState::access_pick`]; [`PickField`] schaltet nur, welches Feld die Klicks bekommt. Die
//! Richtung kommt aus der Ansicht (Kante, Fläche, Ebene) oder dem Ordner „Ursprung“ (Grundebene,
//! Ursprungsachse) über [`AppState::pull_pick`].
//!
//! Solange das Fenster offen ist, schreibt [`show_in_ws`] je Bild die Vorschau; Schließen
//! (OK, Abbrechen, Esc, ein anderes Fenster) nimmt sie weg. OK legt die Analyse an oder ändert
//! sie in einem Rückgängig-Schritt.

use crate::center_of_mass::ComPick;
use crate::curvature_map::AccessPreview;
use crate::dialog::{Dialog, DialogSize};
use crate::draft_dialog::describe_direction;
use crate::inspect_windows::{self, InspectWindow};
use crate::mass_cache::body_index;
use crate::pull_pick::{PickField, PullPick};
use crate::state::AppState;
use crate::theme;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::{
    AccessSides, AccessibilityDef, DirectionRef, PullDirection, ZEBRA_OPACITY_MAX,
};
use planora_i18n::tr;

/// Eingaben des Fensters: wie [`AccessibilityDef`], die Richtung aber noch offen (leeres Feld).
#[derive(Clone, Debug, PartialEq)]
pub struct AccessForm {
    pub bodies: Vec<BodyKey>,
    /// `None`: Feld leer (noch nicht gewählt oder der Bezug löst sich nicht mehr auf).
    pub direction: Option<DirectionRef>,
    pub sides: AccessSides,
    pub opacity_pct: u32,
}

impl AccessForm {
    /// Neue Eingaben mit der Vorauswahl `bodies`, ohne Richtung, sonst mit den Vorgaben von
    /// [`AccessibilityDef::new`] („Richtung 1“, Deckkraft 100 %).
    pub fn new(bodies: Vec<BodyKey>) -> AccessForm {
        let defaults = AccessibilityDef::new(
            bodies,
            DirectionRef::Axis(planora_feature::planes::StdAxis::Z),
        );
        let mut form = AccessForm::from_def(&defaults);
        form.direction = None;
        form
    }

    /// Die gespeicherten Eingaben `def` (mit ihrer Richtung).
    pub fn from_def(def: &AccessibilityDef) -> AccessForm {
        AccessForm {
            bodies: def.bodies.clone(),
            direction: Some(def.direction.clone()),
            sides: def.sides,
            opacity_pct: def.opacity_pct,
        }
    }

    /// Die Analyse dieser Eingaben; `None` ohne Körper oder ohne Richtung (dann ist OK gesperrt).
    pub fn to_def(&self) -> Option<AccessibilityDef> {
        if self.bodies.is_empty() {
            return None;
        }
        let mut def = AccessibilityDef::new(self.bodies.clone(), self.direction.clone()?);
        def.sides = self.sides;
        def.opacity_pct = self.opacity_pct;
        def.is_valid().then_some(def)
    }

    /// Deckkraft in Prozent, geklemmt auf 0 bis 100.
    pub fn set_opacity(&mut self, pct: i64) {
        self.opacity_pct = pct.clamp(0, i64::from(ZEBRA_OPACITY_MAX)) as u32;
    }
}

/// Befehlsfenster „Zugänglichkeit“: die Eingaben, die bearbeitete Analyse (`None`: neu) und das
/// Feld, das die Klicks bekommt.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessDialog {
    pub form: AccessForm,
    pub editing: Option<u32>,
    pub pick: PickField,
}

/// Das erste Feld beim Öffnen: ohne Körper „Körper“, sonst „Richtung“, wenn sie fehlt.
fn first_field(form: &AccessForm) -> PickField {
    if !form.bodies.is_empty() && form.direction.is_none() {
        PickField::Direction
    } else {
        PickField::Bodies
    }
}

impl AccessDialog {
    /// Neues Fenster mit der Vorauswahl `bodies` und den Vorgaben.
    pub fn new(bodies: Vec<BodyKey>) -> AccessDialog {
        let form = AccessForm::new(bodies);
        AccessDialog {
            pick: first_field(&form),
            form,
            editing: None,
        }
    }

    /// Fenster zum Bearbeiten der Analyse `id`. Löst sich ihr Richtungsbezug nicht mehr auf
    /// (Fläche gelöscht, zurückgerollt, nicht mehr eben), bleibt das Feld „Richtung“ leer.
    pub fn edit(state: &AppState, id: u32, def: &AccessibilityDef) -> AccessDialog {
        let mut form = AccessForm::from_def(def);
        if crate::direction_cache::resolved_direction(state, &def.direction).is_none() {
            form.direction = None;
        }
        AccessDialog {
            pick: first_field(&form),
            form,
            editing: Some(id),
        }
    }

    /// Gibt es etwas zu bestätigen? Ohne Körper oder ohne Richtung ist OK gesperrt.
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
                state.document.edit_accessibility(id, def);
                id
            }
            None => state.document.add_accessibility(def),
        }
    }

    /// Die Vorschau dieser Eingaben (`None`, solange sie keine gültige Analyse ergeben).
    fn preview(&self) -> Option<AccessPreview> {
        Some(AccessPreview {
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
        let mut sides = self.form.sides;
        let mut opacity = i64::from(self.form.opacity_pct);
        Dialog::new(tr!("access-title"), DialogSize::Normal)
            .dock_key("accessibility")
            .id(egui::Id::unique("planora_access_dialog"))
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
                    // 2. Richtung.
                    ui.add_space(theme::SPACE_1);
                    let head = egui::RichText::new(tr!("access-direction")).strong();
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
                    // 3. „Richtung ändern“: Richtung 1, Richtung 2 (umgekehrt) oder Beide.
                    ui.add_space(theme::SPACE_1);
                    ui.label(egui::RichText::new(tr!("access-sides")).strong());
                    ui.radio_value(&mut sides, AccessSides::One, tr!("access-one"));
                    ui.radio_value(&mut sides, AccessSides::Flipped, tr!("access-flipped"));
                    ui.radio_value(&mut sides, AccessSides::Both, tr!("access-both"));
                    // 4. Deckkraft.
                    ui.add_space(theme::SPACE_1);
                    ui.label(tr!("analysis-opacity"));
                    ui.add(
                        egui::Slider::new(&mut opacity, 0..=i64::from(ZEBRA_OPACITY_MAX))
                            .suffix(" %"),
                    );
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
        self.form.sides = sides;
        self.form.set_opacity(opacity);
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

/// Zeilensymbol im Browser: ein Block, oben grün (erreichbar), unten rot (verdeckt), mit dem
/// Pfeil der Blickrichtung von oben darauf.
pub fn paint_row_glyph(p: &egui::Painter, rect: Rect, dark: bool) {
    let r = rect.width().min(rect.height()) * 0.42;
    let (ink, _) = theme::center_of_mass_colors(dark);
    let [green, _, red] = theme::analysis_glyph_colors();
    let c = rect.center();
    let top = c.y - r * 0.2;
    let mid = c.y + r * 0.3;
    let bottom = c.y + r;
    let upper = Rect::from_min_max(egui::pos2(c.x - r, top), egui::pos2(c.x + r, mid));
    let lower = Rect::from_min_max(egui::pos2(c.x - r, mid), egui::pos2(c.x + r, bottom));
    p.rect_filled(upper, 0.0, green);
    p.rect_filled(lower, 0.0, red);
    p.rect_stroke(
        upper.union(lower),
        0.0,
        Stroke::new(1.2, ink),
        egui::StrokeKind::Inside,
    );
    // Pfeil von oben nach unten auf den Block.
    let tip = egui::pos2(c.x, top - r * 0.1);
    let foot = egui::pos2(c.x, c.y - r);
    p.line_segment([foot, tip], Stroke::new(1.2, ink));
    p.line_segment(
        [tip, tip + egui::vec2(-r * 0.3, -r * 0.3)],
        Stroke::new(1.2, ink),
    );
    p.line_segment(
        [tip, tip + egui::vec2(r * 0.3, -r * 0.3)],
        Stroke::new(1.2, ink),
    );
}

// ---- Auswahl im Befehlsfenster ----------------------------------------------------------------

/// Eingabe der Ansicht, solange das Befehlsfenster offen ist: im Feld „Körper“ nimmt ein Klick
/// den Körper auf oder heraus, im Feld „Richtung“ die Richtung (Kante, Fläche oder Ebene).
pub fn pick_input(response: &egui::Response, rect: Rect, state: &mut AppState) {
    if !crate::pull_pick::picking_direction(state) {
        state.set_hover(None);
        inspect_windows::pick_input(response, rect, state, pick_mode);
        return;
    }
    crate::pull_pick::pick_input(response, rect, state, pick_mode);
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, rect: Rect) -> Vec<Shape> {
    inspect_windows::pick_outlines(state, rect, state.access_pick.as_ref())
}

/// Der Wahlmodus dieses Fensters.
fn pick_mode(state: &mut AppState) -> &mut Option<ComPick> {
    &mut state.access_pick
}

// ---- Arbeitsbereich ---------------------------------------------------------------------------

/// Öffnet das Fenster `dialog`. Andere Fenster und Wahlmodi schließen (nur eines wählt in der
/// Ansicht); in alten Versionen und in der Zeichnung ohne Wirkung.
fn open_with(ws: &mut Workspace, dialog: impl FnOnce(&DocTab) -> Option<AccessDialog>) {
    let tab = ws.active_tab_mut();
    if inspect_windows::open_blocked(tab) {
        return;
    }
    let Some(d) = dialog(tab) else {
        return;
    };
    inspect_windows::close_others(tab, InspectWindow::Accessibility);
    // Vorschau und Wahlmodus gleich beim Öffnen, nicht erst im nächsten Bild.
    tab.state.access_pick = Some(ComPick::default());
    tab.state.pull_pick = Some(PullPick::new(d.pick));
    tab.state.access_preview = d.preview();
    tab.access_dialog = Some(d);
}

/// Befehl „Zugänglichkeit“ (Menü Prüfen): das Fenster mit den gewählten Körpern vorbelegt; ein
/// schon offenes Fenster bleibt, wie es ist.
pub fn open(ws: &mut Workspace) {
    if ws.active_tab().access_dialog.is_some() {
        return;
    }
    open_with(ws, |tab| {
        Some(AccessDialog::new(inspect_windows::selection_keys(tab)))
    });
}

/// Bearbeiten der Zugänglichkeit `id`: das Fenster mit ihren gespeicherten Eingaben. Eine
/// unbekannte Kennung oder eine andere Art öffnet nichts.
pub fn open_edit(ws: &mut Workspace, id: u32) {
    open_with(ws, |tab| {
        let def = tab.state.document.analysis(id)?.accessibility()?;
        Some(AccessDialog::edit(&tab.state, id, def))
    });
}

/// Schließt das Fenster des Tabs (ohne Wirkung auf das Dokument); Wahlmodus, Richtungswahl
/// samt Hervorhebung und Vorschau gehen mit.
pub fn close(tab: &mut DocTab) {
    if crate::pull_pick::picking_direction(&tab.state) {
        tab.state.set_hover(None);
    }
    tab.access_dialog = None;
    tab.state.access_pick = None;
    tab.state.pull_pick = None;
    tab.state.access_preview = None;
}

/// Zeigt das Fenster des aktiven Tabs, setzt Wünsche aus dem Browser um und schreibt die
/// Vorschau des Bilds.
pub fn show_in_ws(ctx: &egui::Context, ws: &mut Workspace) {
    if let Some(id) = ws.active_tab_mut().state.access_edit_request.take() {
        open_edit(ws, id);
    }
    let tab = ws.active_tab_mut();
    let Some(mut dialog) = tab.access_dialog.take() else {
        // Nur einen verwaisten eigenen Wahlmodus wegräumen: Die Richtungswahl kann einem anderen
        // Fenster gehören, und Schließen nimmt die Vorschau ohnehin mit.
        if tab.state.access_pick.is_some() {
            close(tab);
        }
        return;
    };
    // Ein anderes Fenster oder ein anderer Wahlmodus beendet den Befehl (wie Zebra).
    if inspect_windows::interrupted(tab, InspectWindow::Accessibility) {
        close(tab);
        return;
    }
    // Die bearbeitete Analyse gibt es nicht mehr (Rückgängig, gelöscht): Fenster zu, Eingaben
    // verworfen, mit Meldung in der Statuszeile statt still.
    let gone = dialog.editing.is_some_and(|id| {
        tab.state
            .document
            .analysis(id)
            .and_then(|a| a.accessibility())
            .is_none()
    });
    if gone {
        close(tab);
        tab.state.message = Some(tr!("access-gone"));
        return;
    }
    // Klicks auf Körper aus Ansicht und Browser zählen nur im Feld „Körper“.
    if dialog.pick == PickField::Direction
        && let Some(p) = tab.state.access_pick.as_mut()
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
            if tab.state.access_preview != preview {
                tab.state.access_preview = preview;
            }
            let pull = tab
                .state
                .pull_pick
                .get_or_insert_with(|| PullPick::new(dialog.pick));
            if pull.field != dialog.pick {
                pull.field = dialog.pick;
                pull.rejected = false;
            }
            // Pfeil aus den Eingaben: „Richtung 1“ +d, „Richtung 2 (umgekehrt)“ −d, „Beide“ beide.
            let arrow = dialog.form.direction.clone().map(|reference| {
                (
                    dialog.form.bodies.clone(),
                    PullDirection {
                        reference,
                        flip: dialog.form.sides == AccessSides::Flipped,
                    },
                )
            });
            if pull.arrow != arrow {
                pull.arrow = arrow;
            }
            pull.arrow_both = dialog.form.sides == AccessSides::Both;
            tab.access_dialog = Some(dialog);
        }
        // OK ohne gültige Eingaben (Zustand wechselte im selben Bild): Fenster bleibt offen.
        Some(true) if !dialog.can_apply() => {
            tab.access_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
