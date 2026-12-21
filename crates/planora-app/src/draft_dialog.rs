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
use crate::inspect_windows::{self, InspectWindow};
use crate::pull_dialog::{self, Edits};
use crate::pull_pick::{PickField, PullPick};
use crate::state::AppState;
use crate::theme;
use crate::view_panes::PaneView;
use crate::workspace::{DocTab, Workspace};
use egui::{Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_feature::planes::StdAxis;
use planora_feature::{
    DRAFT_ANGLE_INPUT_MAX, DRAFT_ANGLE_MAX, DRAFT_TOLERANCE_OFFSET_MAX, DirectionRef, DraftDef,
    PullDirection, ZEBRA_OPACITY_MAX,
};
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

    /// Versatz des Toleranz-Starts zum Start (≤ 0), so zeigt ihn das Fenster (wie Fusion).
    pub fn tolerance_offset_neg(&self) -> f64 {
        self.tolerance_neg - self.angle_neg
    }

    /// Versatz des Toleranz-Stopps zum Stopp (≥ 0).
    pub fn tolerance_offset_pos(&self) -> f64 {
        self.tolerance_pos - self.angle_pos
    }

    /// Start der Schräge, geklemmt auf −15° bis 0° (Eingabegrenze wie Fusion); der Toleranz-Start
    /// wandert mit seinem Versatz mit (höchstens bis −90°).
    pub fn set_angle_neg(&mut self, deg: f64) {
        if deg.is_finite() {
            let offset = self.tolerance_offset_neg().min(0.0);
            self.angle_neg = deg.clamp(-DRAFT_ANGLE_INPUT_MAX, 0.0);
            self.tolerance_neg = (self.angle_neg + offset).max(-DRAFT_ANGLE_MAX);
        }
    }

    /// Stopp der Schräge, geklemmt auf 0° bis 15°; der Toleranz-Stopp wandert mit.
    pub fn set_angle_pos(&mut self, deg: f64) {
        if deg.is_finite() {
            let offset = self.tolerance_offset_pos().max(0.0);
            self.angle_pos = deg.clamp(0.0, DRAFT_ANGLE_INPUT_MAX);
            self.tolerance_pos = (self.angle_pos + offset).min(DRAFT_ANGLE_MAX);
        }
    }

    /// Versatz des Toleranz-Starts zum Start, geklemmt auf −5° bis 0°.
    pub fn set_tolerance_neg(&mut self, offset: f64) {
        if offset.is_finite() {
            let offset = offset.clamp(-DRAFT_TOLERANCE_OFFSET_MAX, 0.0);
            self.tolerance_neg = (self.angle_neg + offset).max(-DRAFT_ANGLE_MAX);
        }
    }

    /// Versatz des Toleranz-Stopps zum Stopp, geklemmt auf 0° bis 5°.
    pub fn set_tolerance_pos(&mut self, offset: f64) {
        if offset.is_finite() {
            let offset = offset.clamp(0.0, DRAFT_TOLERANCE_OFFSET_MAX);
            self.tolerance_pos = (self.angle_pos + offset).min(DRAFT_ANGLE_MAX);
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
    /// Hinweiszeile, nachdem die bearbeitete Analyse verschwunden ist
    /// ([`crate::inspect_windows::track_edited`]).
    pub gone_message: Option<String>,
    /// Kennung der verschwundenen bearbeiteten Analyse (zum Wiederverbinden nach Wiederholen).
    pub gone_id: Option<u32>,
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
            gone_message: None,
            gone_id: None,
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
            gone_message: None,
            gone_id: None,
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
        let gone_message = self.gone_message.clone();
        let names = pull_dialog::body_names(state, &self.form.bodies);
        let direction_text = self
            .form
            .direction
            .as_ref()
            .map(|d| describe_direction(state, d));
        let can_apply = self.can_apply();
        let mut edits = Edits::new(self.pick);
        let mut flip = self.form.flip;
        // Die Toleranz zeigt das Fenster als Versatz zum Winkel (wie Fusion).
        let shown = (
            self.form.angle_neg,
            self.form.angle_pos,
            self.form.tolerance_offset_neg(),
            self.form.tolerance_offset_pos(),
        );
        let (mut a_neg, mut a_pos, mut t_neg, mut t_pos) = shown;
        let mut tolerance = self.form.tolerance;
        let mut opacity = i64::from(self.form.opacity_pct);
        let mut high_quality = self.form.high_quality;
        let wireframe = state.active_wireframe();
        let open = pull_dialog::show_window(
            ctx,
            tr!("draft-title"),
            "draft",
            egui::Id::unique("planora_draft_dialog"),
            can_apply,
            &mut edits,
            |ui, edits| {
                // 1. Körper (Feld wählen: Klick auf die Überschrift).
                crate::inspect_windows::show_wireframe_hint(ui, wireframe);
                pull_dialog::bodies_field(ui, edits, &names);
                // 2. Richtung und „Richtung umkehren“.
                pull_dialog::direction_field(
                    ui,
                    edits,
                    tr!("draft-direction"),
                    direction_text.as_deref(),
                );
                ui.checkbox(&mut flip, tr!("draft-flip"));
                // 3. Entformschräge.
                ui.add_space(theme::SPACE_1);
                ui.label(egui::RichText::new(tr!("draft-angle")).strong());
                // Eingabe bis ±15° wie Fusion; ältere, größere Werte bleiben sichtbar stehen.
                angle_row(
                    ui,
                    tr!("draft-start"),
                    &mut a_neg,
                    -DRAFT_ANGLE_INPUT_MAX..=0.0,
                );
                angle_row(
                    ui,
                    tr!("draft-stop"),
                    &mut a_pos,
                    0.0..=DRAFT_ANGLE_INPUT_MAX,
                );
                // 4. Toleranzzone (Versatz nur bei eingeschaltetem Schalter sichtbar).
                ui.add_space(theme::SPACE_1);
                ui.checkbox(&mut tolerance, tr!("draft-tolerance"));
                if tolerance {
                    angle_row(
                        ui,
                        tr!("draft-start"),
                        &mut t_neg,
                        -DRAFT_TOLERANCE_OFFSET_MAX..=0.0,
                    );
                    angle_row(
                        ui,
                        tr!("draft-stop"),
                        &mut t_pos,
                        0.0..=DRAFT_TOLERANCE_OFFSET_MAX,
                    );
                }
                // 5. Deckkraft, 6. Hohe Qualität.
                pull_dialog::opacity_row(ui, &mut opacity);
                ui.add_space(theme::SPACE_1);
                ui.checkbox(&mut high_quality, tr!("analysis-high-quality"));
                crate::inspect_windows::show_gone_hint(ui, gone_message.as_deref());
                crate::zebra::show_upload_hints(ui, state);
            },
        );
        self.pick = edits.apply(&mut self.form.bodies, &mut self.form.direction);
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
        edits.outcome(open)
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

pub use crate::pull_dialog::describe_direction;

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

/// Symbol des Menüeintrags in „Prüfen“: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“.
pub fn menu_icon() -> crate::icons::IconSource {
    crate::icons::IconSource::Hand(crate::icons::HandIcon::Draft)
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
    crate::pull_pick::pick_input(response, rect, state, pick_mode);
}

/// Umrisse der Körper im Feld des Befehlsfensters.
pub fn pick_outlines(state: &AppState, pv: &PaneView) -> Vec<Shape> {
    inspect_windows::pick_outlines(state, pv, state.draft_pick.as_ref())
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
                .and_then(|a| a.draft())
                .is_some()
        },
    );
    // Klicks auf Körper aus Ansicht und Browser zählen nur im Feld „Körper“.
    pull_dialog::drop_body_clicks(dialog.pick, tab.state.draft_pick.as_mut());
    inspect_windows::sync_body_pick(&mut tab.state, pick_mode, &mut dialog.form.bodies);
    // Eine angeklickte Richtung (Ansicht oder Ordner „Ursprung“).
    pull_dialog::take_clicked_direction(&mut tab.state, &mut dialog.form.direction);
    match dialog.show(ctx, &tab.state) {
        None => {
            let preview = dialog.preview();
            if tab.state.draft_preview != preview {
                tab.state.draft_preview = preview;
            }
            // Pfeil aus den Eingaben, nicht aus der Vorschau (die fehlt bei ungültigen Winkeln).
            pull_dialog::sync_pull(
                &mut tab.state,
                dialog.pick,
                &dialog.form.bodies,
                dialog.form.direction.as_ref(),
                dialog.form.flip,
            );
            tab.draft_dialog = Some(dialog);
        }
        // OK ohne gültige Eingaben (Zustand wechselte im selben Bild): Fenster bleibt offen.
        Some(true) if !dialog.can_apply() => {
            tab.draft_dialog = Some(dialog);
        }
        Some(ok) => {
            close(tab);
            if ok {
                dialog.apply(&mut tab.state);
            }
        }
    }
}
