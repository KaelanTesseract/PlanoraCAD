//! Werkzeuge des Zeichnungsblatts nach Fusion (O-A9, Entwurf
//! `docs/superpowers/specs/2026-12-29-zeichnungswerkzeuge-design.md`): Mittelpunktmarke (C),
//! Projizierte Ansicht (P), Text (T) und Verschieben (M).
//! Höchstens eines ist an; „Maß“, „Position“ und „Schnitt“ schließen sie aus.

use crate::dialog::{Dialog, DialogSize};
use crate::dimension_state::{no_drawing, views_pending};
use crate::dimension_tool::{Hit, round_reference};
use crate::msg::Msg;
use crate::state::AppState;
use planora_drawing::annotate::{Mark, ResolvedDims};
use planora_drawing::center_mark::{
    ARMS, CenterMarkId, MAX_CENTER_MARKS, MIN_ARM_MM, MarkSpot, layout_center_mark,
};
use planora_drawing::dimension::DimId;
use planora_drawing::sheet::{SheetTransform, view_center, view_transform};
use planora_drawing::sheet_text::{
    DEFAULT_TEXT_HEIGHT, MAX_SHEET_TEXT_CHARS, MAX_TEXTS, MIN_TEXT_BOX_MM, SheetText, TEXT_HEIGHTS,
    TextAlign, TextId,
};
use planora_drawing::{
    BalloonId, Drawing, DrawingId, DrawingKind, Placement, ViewId, ViewKind, ViewLines,
};
use planora_i18n::tr;
use planora_math::DVec2;
use std::collections::BTreeMap;

/// Ein Werkzeug des Blatts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetToolKind {
    ProjectedView,
    CenterMark,
    Text,
    Move,
}

impl SheetToolKind {
    pub const ALL: [SheetToolKind; 4] = [
        SheetToolKind::ProjectedView,
        SheetToolKind::CenterMark,
        SheetToolKind::Text,
        SheetToolKind::Move,
    ];

    /// Werkzeug zu einer Tastenaktion.
    pub fn of_action(a: crate::keymap::Action) -> Option<SheetToolKind> {
        SheetToolKind::ALL.into_iter().find(|k| k.action() == a)
    }

    /// Name am Schalter.
    pub fn label(self) -> String {
        match self {
            SheetToolKind::ProjectedView => tr!("projected-view-tool"),
            SheetToolKind::CenterMark => tr!("center-mark-tool"),
            SheetToolKind::Text => tr!("sheet-text-tool"),
            SheetToolKind::Move => tr!("sheet-move-tool"),
        }
    }

    /// Erklärung unter dem Namen.
    pub fn tip(self) -> String {
        match self {
            SheetToolKind::ProjectedView => tr!("projected-view-tool-tip"),
            SheetToolKind::CenterMark => tr!("center-mark-tool-tip"),
            SheetToolKind::Text => tr!("sheet-text-tool-tip"),
            SheetToolKind::Move => tr!("sheet-move-tool-tip"),
        }
    }

    pub fn action(self) -> crate::keymap::Action {
        match self {
            SheetToolKind::ProjectedView => crate::keymap::Action::DrawingProjectedView,
            SheetToolKind::CenterMark => crate::keymap::Action::DrawingCenterMark,
            SheetToolKind::Text => crate::keymap::Action::DrawingText,
            SheetToolKind::Move => crate::keymap::Action::DrawingMove,
        }
    }

    pub fn icon(self) -> crate::icons::Icon {
        match self {
            SheetToolKind::ProjectedView => crate::icons::Icon::ProjectedViewTool,
            SheetToolKind::CenterMark => crate::icons::Icon::CenterMarkTool,
            SheetToolKind::Text => crate::icons::Icon::SheetTextTool,
            SheetToolKind::Move => crate::icons::Icon::Move,
        }
    }
}

/// Gewähltes auf dem Blatt, das weder Ansicht noch Maß noch Positionsnummer ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Mark(CenterMarkId),
    Text(TextId),
}

impl Picked {
    /// Gibt es das Gewählte in der Zeichnung (noch)?
    pub fn exists(self, d: &Drawing) -> bool {
        match self {
            Picked::Mark(m) => d.center_mark(m).is_some(),
            Picked::Text(t) => d.sheet_text(t).is_some(),
        }
    }
}

/// Zustand der Blattwerkzeuge.
#[derive(Debug, Default)]
pub struct SheetTool {
    active: Option<SheetToolKind>,
    /// Zeichnung, in der das Werkzeug eingeschaltet wurde; Begonnenes gehört zu ihr.
    drawing: Option<DrawingId>,
    message: Option<Msg>,
    /// Projizierte Ansicht: Ausgangsansicht und die bisher gesetzten, noch nicht im Dokument.
    parent: Option<ViewId>,
    placed: Vec<NewView>,
    /// Text: erste Ecke des Felds, danach der Entwurf im Fenster.
    corner: Option<DVec2>,
    draft: Option<TextDraft>,
    /// Verschieben: Auswahl und Schritt.
    chosen: Vec<Movable>,
    step: MoveStep,
}

/// Was „Verschieben“ bewegt. Mittelpunktmarken gehören fest zu ihrer Ansicht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movable {
    View(ViewId),
    Dim(DimId),
    Balloon(BalloonId),
    Text(TextId),
}

/// Schritt von „Verschieben“.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MoveStep {
    /// Objekte wählen.
    #[default]
    Select,
    /// Basispunkt anklicken.
    Base,
    /// Zielpunkt anklicken; der Basispunkt steht fest.
    Target(DVec2),
}

/// Text im Fenster „Text“, noch nicht im Dokument.
#[derive(Clone, Debug)]
pub struct TextDraft {
    /// Bearbeiteter Text; `None`: ein neuer.
    pub id: Option<TextId>,
    pub text: SheetText,
    /// Eingabefeld der Schrifthöhe.
    height: String,
    /// Das Textfeld bekommt im nächsten Bild die Tastatur.
    focus: bool,
}

/// Eine projizierte Ansicht vor dem Übernehmen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewView {
    pub kind: ViewKind,
    pub placement: Placement,
    /// Mitte auf dem Blatt.
    pub center: DVec2,
}

impl SheetTool {
    pub fn active(&self) -> Option<SheetToolKind> {
        self.active
    }

    pub fn is(&self, kind: SheetToolKind) -> bool {
        self.active == Some(kind)
    }

    /// Gehört das Werkzeug zu einer anderen Zeichnung als `id` (sie wurde inzwischen gewechselt)?
    pub fn is_foreign(&self, id: DrawingId) -> bool {
        self.drawing.is_some_and(|d| d != id)
    }

    /// Schaltet ein Werkzeug ein (`None`: aus); Begonnenes und die Meldung verfallen.
    pub fn set(&mut self, kind: Option<SheetToolKind>) {
        *self = SheetTool {
            active: kind,
            ..SheetTool::default()
        };
    }

    pub fn message(&self) -> Option<String> {
        self.message.as_ref().map(Msg::text)
    }

    pub fn set_message(&mut self, m: Option<Msg>) {
        self.message = m;
    }

    /// Auswahl von „Verschieben“.
    pub fn chosen(&self) -> &[Movable] {
        &self.chosen
    }

    /// Schritt von „Verschieben“.
    pub fn step(&self) -> MoveStep {
        self.step
    }

    /// Klick beim Wählen: nimmt das Objekt dazu oder wieder heraus.
    pub fn toggle_chosen(&mut self, o: Movable) {
        match self.chosen.iter().position(|x| *x == o) {
            Some(i) => {
                self.chosen.remove(i);
            }
            None => self.chosen.push(o),
        }
    }

    /// Nimmt alles aus einem Auswahlfenster dazu.
    pub fn choose_all(&mut self, all: impl IntoIterator<Item = Movable>) {
        for o in all {
            if !self.chosen.contains(&o) {
                self.chosen.push(o);
            }
        }
    }

    /// „Punkt zu Punkt“: weiter zum Basispunkt, sobald etwas gewählt ist.
    pub fn start_transform(&mut self) {
        if !self.chosen.is_empty() && self.step == MoveStep::Select {
            self.step = MoveStep::Base;
        }
    }

    /// Basispunkt setzen.
    pub fn set_base(&mut self, at: DVec2) {
        self.step = MoveStep::Target(at);
    }

    /// Text im Fenster „Text“.
    pub fn draft(&self) -> Option<&TextDraft> {
        self.draft.as_ref()
    }

    /// Erste Ecke eines neuen Textfelds.
    pub fn corner(&self) -> Option<DVec2> {
        self.corner
    }

    /// Ausgangsansicht der projizierten Ansichten.
    pub fn parent(&self) -> Option<ViewId> {
        self.parent
    }

    /// Bisher gesetzte projizierte Ansichten.
    pub fn placed(&self) -> &[NewView] {
        &self.placed
    }

    /// Nächster Schritt für die Hinweiszeile.
    pub fn hint(&self) -> Option<String> {
        Some(match self.active? {
            SheetToolKind::ProjectedView if self.parent.is_none() => {
                tr!("projected-view-hint-parent")
            }
            SheetToolKind::ProjectedView => tr!("projected-view-hint-place"),
            SheetToolKind::CenterMark => tr!("center-mark-hint"),
            SheetToolKind::Text if self.draft.is_some() => tr!("sheet-text-hint-type"),
            SheetToolKind::Text if self.corner.is_some() => tr!("sheet-text-hint-corner"),
            SheetToolKind::Text => tr!("sheet-text-hint"),
            SheetToolKind::Move => match self.step {
                MoveStep::Select => tr!("sheet-move-hint-select"),
                MoveStep::Base => tr!("sheet-move-hint-base"),
                MoveStep::Target(_) => tr!("sheet-move-hint-target"),
            },
        })
    }
}

/// Warum das Werkzeug `kind` hier nicht geht; `None`: es geht.
pub fn blocked(kind: SheetToolKind, d: &Drawing, editable: bool) -> Option<String> {
    if !editable {
        return Some(tr!("sheet-tool-read-only"));
    }
    if matches!(d.kind, DrawingKind::PartsList { .. }) {
        return Some(tr!("sheet-tool-parts-sheet"));
    }
    match kind {
        SheetToolKind::ProjectedView if d.views.is_empty() => Some(tr!("projected-view-no-views")),
        SheetToolKind::ProjectedView if !d.views.iter().any(|v| v.kind.is_normal()) => {
            Some(tr!("projected-view-isometric"))
        }
        SheetToolKind::ProjectedView => None,
        SheetToolKind::CenterMark if d.views.is_empty() => {
            Some(crate::dimension_tool::no_views_tip())
        }
        SheetToolKind::CenterMark if !d.views.iter().any(|v| v.kind.is_normal()) => {
            Some(tr!("center-mark-isometric"))
        }
        SheetToolKind::Move if d.views.is_empty() && d.texts.is_empty() => {
            Some(tr!("sheet-move-nothing"))
        }
        SheetToolKind::CenterMark | SheetToolKind::Text | SheetToolKind::Move => None,
    }
}

/// Schalter (Klick oder Taste): ein oder aus; eingeschaltet sind alle übrigen Werkzeuge aus.
pub fn toggle(state: &mut AppState, kind: SheetToolKind) {
    if state.sheet_tool.is(kind) {
        finish(state);
        return;
    }
    finish(state);
    state
        .dimension_tool
        .set_mode(crate::dimension_tool::ToolMode::Off);
    state.balloon_tool.set_active(false);
    state.section_tool.set_active(false);
    state.sheet_tool.set(Some(kind));
    if let crate::drawing_state::WorkArea::Drawing(id) = state.drawing_ui.area {
        state.sheet_tool.drawing = Some(id);
    }
    // Was gewählt ist, steht gleich in der Auswahl von „Verschieben“.
    if kind == SheetToolKind::Move {
        let ui = &state.drawing_ui;
        let text = match ui.picked {
            Some(Picked::Text(t)) => Some(Movable::Text(t)),
            _ => None,
        };
        state.sheet_tool.chosen = [
            ui.selected_view.map(Movable::View),
            ui.selected_dim.map(Movable::Dim),
            ui.selected_balloon.map(Movable::Balloon),
            text,
        ]
        .into_iter()
        .flatten()
        .collect();
    }
    // Eine passende gewählte Ansicht ist gleich die Ausgangsansicht.
    if kind == SheetToolKind::ProjectedView
        && let crate::drawing_state::WorkArea::Drawing(id) = state.drawing_ui.area
        && let Some(v) = state.drawing_ui.selected_view
    {
        choose_parent(state, id, v).ok();
    }
}

/// Beendet das Werkzeug und übernimmt, was es bis dahin gesetzt hat (ein Schritt).
pub fn finish(state: &mut AppState) {
    let tool = std::mem::take(&mut state.sheet_tool);
    let Some(id) = tool.drawing else {
        return;
    };
    if let Some(draft) = tool.draft {
        store_text(state, id, draft);
        return;
    }
    let Some(parent) = tool.parent.filter(|_| !tool.placed.is_empty()) else {
        return;
    };
    let r = state.document.update_drawing(id, |d| {
        let Some(p) = d.view(parent).cloned() else {
            return;
        };
        for n in &tool.placed {
            let new = d.add_view(n.kind, p.scale, n.placement, Some(parent));
            // Sichtbare verdeckte Kanten und Mittellinien wie die Ausgangsansicht.
            if n.kind.is_normal()
                && p.section.is_none()
                && let Some(v) = d.views.iter_mut().find(|v| v.id == new)
            {
                v.show_hidden = p.show_hidden;
                v.centerlines = p.centerlines;
            }
        }
    });
    if let Err(e) = r {
        state.message = Some(e.to_string());
    }
}

/// Schreibt den Entwurf ins Dokument (ein Schritt). Ein leerer neuer Text entsteht nicht, ein leer
/// gemachter verschwindet.
fn store_text(state: &mut AppState, drawing: DrawingId, draft: TextDraft) {
    let mut t = draft.text;
    // Eingefügtes: Tabulator als Leerzeichen, andere Steuerzeichen weg.
    let clean = t.text.trim_end().replace('\t', " ");
    t.text = clean
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    let empty = t.text.trim().is_empty();
    let mut new = None;
    let r = state.document.update_drawing(drawing, |d| match draft.id {
        None if empty => {}
        None => new = Some(d.add_text(t)),
        Some(id) if empty => {
            d.remove_text(id);
        }
        Some(id) => {
            if let Some(x) = d.texts.iter_mut().find(|x| x.id == id) {
                *x = t;
            }
        }
    });
    match r {
        Ok(()) => {
            if let Some(id) = new
                && state.drawing_ui.area == crate::drawing_state::WorkArea::Drawing(drawing)
            {
                state.drawing_ui.clear_selection();
                state.drawing_ui.picked = Some(Picked::Text(id));
            }
        }
        Err(e) => state.message = Some(e.to_string()),
    }
}

/// Eine Ecke des neuen Textfelds; nach der zweiten öffnet das Fenster „Text“.
pub fn text_corner(state: &mut AppState, drawing: DrawingId, at: DVec2) {
    match state.sheet_tool.corner.take() {
        None => state.sheet_tool.corner = Some(at),
        Some(a) => new_text(state, drawing, a, at),
    }
}

/// Neuer Text im Feld zwischen zwei Ecken. Seine Höhe folgt später dem Text.
pub fn new_text(state: &mut AppState, drawing: DrawingId, a: DVec2, b: DVec2) {
    let full = |d: &Drawing| d.texts.len() >= MAX_TEXTS;
    if state.document.drawing(drawing).is_some_and(full) {
        let m = crate::msg!("feature-texts-max", max = MAX_TEXTS);
        state.sheet_tool.message = Some(m);
        return;
    }
    let text = SheetText {
        id: TextId(0),
        pos: DVec2::new(a.x.min(b.x), a.y.max(b.y)),
        width: (a.x - b.x).abs().max(MIN_TEXT_BOX_MM),
        text: String::new(),
        height: DEFAULT_TEXT_HEIGHT,
        align: TextAlign::Left,
    };
    open_draft(state, None, text);
}

fn open_draft(state: &mut AppState, id: Option<TextId>, text: SheetText) {
    state.sheet_tool.corner = None;
    state.sheet_tool.message = None;
    state.sheet_tool.draft = Some(TextDraft {
        id,
        height: field_number(text.height),
        text,
        focus: true,
    });
}

/// Öffnet einen vorhandenen Text im Fenster „Text“.
pub fn edit_text(state: &mut AppState, drawing: DrawingId, id: TextId) {
    let Some(t) = state
        .document
        .drawing(drawing)
        .and_then(|d| d.sheet_text(id))
        .cloned()
    else {
        return;
    };
    state.sheet_tool.set(Some(SheetToolKind::Text));
    state.sheet_tool.drawing = Some(drawing);
    open_draft(state, Some(id), t);
}

/// Zahl für ein Eingabefeld, mit dem Dezimalzeichen der Sprache.
fn field_number(v: f64) -> String {
    planora_i18n::localize_decimal(&format!("{}", (v * 1000.0).round() / 1000.0))
}

/// Schrifthöhe aus dem Eingabefeld; `None`, wenn sie keine erlaubte Zahl ist.
fn height_of(field: &str) -> Option<f64> {
    let v: f64 = field.trim().replace(',', ".").parse().ok()?;
    (TEXT_HEIGHTS.0..=TEXT_HEIGHTS.1).contains(&v).then_some(v)
}

/// Fenster „Verschieben“: Zahl der gewählten Objekte und „Punkt zu Punkt“.
fn move_window(ctx: &egui::Context, state: &mut AppState) {
    let tool = &mut state.sheet_tool;
    let n = tool.chosen.len();
    let (mut open, mut start, mut cancel) = (true, false, false);
    Dialog::new(tr!("sheet-move-tool"), DialogSize::Prompt)
        .dock_key("drawing_move")
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(tr!("sheet-move-chosen", n = n as i64));
            ui.horizontal(|ui| {
                ui.label(tr!("sheet-move-transform"));
                let on = tool.step != MoveStep::Select;
                let b = egui::Button::new(tr!("sheet-move-point-to-point")).selected(on);
                start |= ui.add_enabled(n > 0, b).clicked();
            });
            ui.separator();
            let button = |ui: &mut egui::Ui| ui.button(tr!("common-cancel"));
            cancel |= crate::dialog::button_row(ui, button).clicked();
            cancel |= crate::dialog::escape_pressed(ui, true);
        });
    if start {
        tool.start_transform();
    }
    if cancel || !open {
        tool.set(None);
    }
}

/// Fenster der Blattwerkzeuge. Vor dem Blatt aufrufen: Ein Esc gilt dann nur dem Fenster.
pub fn windows(ctx: &egui::Context, state: &mut AppState) {
    if state.sheet_tool.is(SheetToolKind::Move) {
        move_window(ctx, state);
        return;
    }
    let Some(mut draft) = state.sheet_tool.draft.take() else {
        return;
    };
    let (mut open, mut done, mut cancel) = (true, false, false);
    let shown = Dialog::new(tr!("sheet-text-tool"), DialogSize::Wide)
        .dock_key("drawing_text")
        .open(&mut open)
        .show(ctx, |ui| {
            let r = crate::theme::field(
                ui,
                egui::TextEdit::multiline(&mut draft.text.text)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .char_limit(MAX_SHEET_TEXT_CHARS),
            );
            if std::mem::take(&mut draft.focus) {
                r.request_focus();
            }
            ui.horizontal(|ui| {
                let label = ui.label(tr!("sheet-text-height"));
                crate::theme::text_field(
                    ui,
                    egui::TextEdit::singleline(&mut draft.height).desired_width(60.0),
                )
                .labelled_by(label.id);
                ui.label("mm");
                for (align, text) in [
                    (TextAlign::Left, tr!("sheet-text-left")),
                    (TextAlign::Center, tr!("sheet-text-center")),
                    (TextAlign::Right, tr!("sheet-text-right")),
                ] {
                    ui.selectable_value(&mut draft.text.align, align, text);
                }
            });
            let height = height_of(&draft.height);
            match height {
                Some(h) => draft.text.height = h,
                None => {
                    let red = crate::browser::error_color(ui.visuals().dark_mode);
                    ui.colored_label(red, tr!("sheet-text-height-range"));
                }
            }
            ui.separator();
            crate::dialog::button_row(ui, |ui| {
                done |= ui
                    .add_enabled(height.is_some(), egui::Button::new(tr!("common-ok")))
                    .clicked();
                cancel |= ui.button(tr!("common-cancel")).clicked();
            });
            cancel |= crate::dialog::escape_pressed(ui, true);
        });
    if cancel {
        state.sheet_tool.set(None);
        return;
    }
    state.sheet_tool.draft = Some(draft);
    // Das Kreuz des Fensters übernimmt wie „OK“.
    if done || !open || shown.is_none() {
        finish(state);
    }
}

/// Wählt die Ausgangsansicht der projizierten Ansichten.
pub fn choose_parent(state: &mut AppState, drawing: DrawingId, view: ViewId) -> Result<(), Msg> {
    let d = state.document.drawing(drawing).ok_or_else(no_drawing)?;
    if !d.view(view).is_some_and(|v| v.kind.is_normal()) {
        return Err(crate::msg!("projected-view-isometric"));
    }
    state.sheet_tool.parent = Some(view);
    state.sheet_tool.message = None;
    Ok(())
}

/// Projizierte Ansicht für den Zeiger bei `at` (Blatt-mm): Die Richtung ist die nächste der acht.
/// Gerade liegt sie auf der Achse der Ausgangsansicht, diagonal frei am Zeiger. `None` über der
/// Mitte der Ausgangsansicht.
pub fn projected_at(state: &AppState, drawing: DrawingId, at: DVec2) -> Option<NewView> {
    let d = state.document.drawing(drawing)?;
    let parent = d.view(state.sheet_tool.parent?)?;
    let owned = state
        .drawing_ui
        .results_for(d, state.document.model_edit_count());
    let refs: BTreeMap<ViewId, &ViewLines> = owned.iter().map(|(k, l)| (*k, l.as_ref())).collect();
    let c = view_center(d, parent.id, &refs)?;
    let by = at - c;
    if by.length() < 1e-6 {
        return None;
    }
    let sector = (by.y.atan2(by.x) / std::f64::consts::FRAC_PI_4).round() as i32;
    let (dx, dy) = match sector.rem_euclid(8) {
        0 => (1, 0),
        1 => (1, 1),
        2 => (0, 1),
        3 => (-1, 1),
        4 => (-1, 0),
        5 => (-1, -1),
        6 => (0, -1),
        _ => (1, -1),
    };
    let kind = parent.kind.projected(d.projection, dx, dy)?;
    Some(if kind.is_normal() {
        let dir = DVec2::new(f64::from(dx), f64::from(dy));
        let distance = by.dot(dir);
        NewView {
            kind,
            placement: Placement::Aligned { distance },
            center: c + dir * distance,
        }
    } else {
        NewView {
            kind,
            placement: Placement::Free { x: at.x, y: at.y },
            center: at,
        }
    })
}

/// Setzt die Ansicht am Zeiger; ins Dokument kommt sie erst mit [`finish`].
pub fn place_view(state: &mut AppState, drawing: DrawingId, at: DVec2) -> Result<(), Msg> {
    let Some(n) = projected_at(state, drawing, at) else {
        return Ok(());
    };
    let d = state.document.drawing(drawing).ok_or_else(no_drawing)?;
    if d.views.len() + state.sheet_tool.placed.len() >= planora_feature::MAX_VIEWS {
        return Err(crate::msg!(
            "feature-drawing-views-max",
            max = planora_feature::MAX_VIEWS
        ));
    }
    state.sheet_tool.placed.push(n);
    state.sheet_tool.message = None;
    Ok(())
}

/// Taste eines Werkzeugs: wie der Klick auf den Schalter, gesperrt also nichts.
pub(crate) fn key(state: &mut AppState, kind: SheetToolKind, editable: bool) {
    let crate::drawing_state::WorkArea::Drawing(id) = state.drawing_ui.area else {
        return;
    };
    let Some(d) = state.document.drawing(id) else {
        return;
    };
    if blocked(kind, d, editable).is_none() && state.sketch_session.is_none() {
        toggle(state, kind);
    }
}

/// Eine gezeichnete Mittelpunktmarke mit ihrer Lage auf dem Blatt.
#[derive(Clone, Copy, Debug)]
pub struct PlacedMark {
    pub id: CenterMarkId,
    pub view: ViewId,
    pub spot: MarkSpot,
    pub over: [f64; 4],
    pub xf: SheetTransform,
}

impl PlacedMark {
    pub fn marks(&self) -> Vec<Mark> {
        layout_center_mark(&self.spot, &self.over, &self.xf)
    }

    pub fn ends(&self) -> [DVec2; 4] {
        self.spot.ends(&self.over, &self.xf)
    }

    /// Überstände, wenn der Griff am Arm `arm` um `by` (Blatt-mm) gezogen wird. Ein Arm wird nie
    /// kürzer als [`MIN_ARM_MM`].
    pub fn dragged(&self, arm: usize, by: DVec2) -> [f64; 4] {
        let mut over = self.over;
        let base = self.spot.base(&self.xf);
        over[arm] = (base + over[arm]).max(MIN_ARM_MM) + by.dot(ARMS[arm]) - base;
        over[arm] = over[arm].max(MIN_ARM_MM - base);
        over
    }
}

/// Alle gezeichneten Marken der Zeichnung.
pub fn placed_marks(state: &AppState, d: &Drawing, dims: &ResolvedDims) -> Vec<PlacedMark> {
    if d.center_marks.is_empty() {
        return Vec::new();
    }
    let owned = state
        .drawing_ui
        .results_for(d, state.document.model_edit_count());
    let refs: BTreeMap<ViewId, &ViewLines> = owned.iter().map(|(k, l)| (*k, l.as_ref())).collect();
    let mut out = Vec::new();
    for (view, list) in &dims.centers {
        let Some(xf) = view_transform(d, *view, &refs) else {
            continue;
        };
        for (m, spot) in list {
            if let Some(spot) = spot {
                out.push(PlacedMark {
                    id: m.id,
                    view: *view,
                    spot: *spot,
                    over: m.over,
                    xf,
                });
            }
        }
    }
    out
}

/// Setzt eine Marke am getroffenen runden Rand (ein Schritt).
pub fn place_mark(
    state: &mut AppState,
    drawing: DrawingId,
    view: ViewId,
    hit: &Hit,
) -> Result<CenterMarkId, Msg> {
    let d = state.document.drawing(drawing).ok_or_else(no_drawing)?;
    if d.center_marks.len() >= MAX_CENTER_MARKS {
        return Err(crate::msg!(
            "feature-center-marks-max",
            max = MAX_CENTER_MARKS
        ));
    }
    let (geo, spot) = round_reference(state, drawing, view, hit)?;
    let dims = crate::dimension_state::resolve_in(state, drawing);
    let taken = dims.centers.get(&view).is_some_and(|l| {
        l.iter()
            .any(|(_, s)| s.is_some_and(|s| s.center.distance(spot.center) < 1e-6))
    });
    if taken {
        return Err(crate::msg!("center-mark-twice"));
    }
    let mut id = None;
    state
        .document
        .update_drawing(drawing, |d| id = Some(d.add_center_mark(view, geo)))
        .map_err(|e| Msg::Raw(e.to_string()))?;
    id.ok_or_else(views_pending)
}

/// Löscht das Gewählte (ein Schritt).
pub fn delete_picked(state: &mut AppState, drawing: DrawingId) {
    let Some(p) = state.drawing_ui.picked.take() else {
        return;
    };
    let r = state.document.update_drawing(drawing, |d| match p {
        Picked::Mark(m) => {
            d.remove_center_mark(m);
        }
        Picked::Text(t) => {
            d.remove_text(t);
        }
    });
    if let Err(e) = r {
        state.message = Some(e.to_string());
    }
}

/// Zahl der Marken, deren Kreis es nicht mehr gibt.
pub fn lost_marks(dims: &ResolvedDims) -> usize {
    dims.centers
        .values()
        .flatten()
        .filter(|(_, s)| s.is_none())
        .count()
}
