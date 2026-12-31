//! Fenster „Körper teilen“ (TP 13 Etappe 3), wie in Fusion: zu teilende Körper,
//! Teilungswerkzeug(e) und „Teilungswerkzeug(e) erweitern“.

use crate::body_picks::{self, BrowserBody, bodies_text};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow, slot_row};
use crate::msg::Msg;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::state::{AppState, PickFilter, ToolMarks};
use crate::tool_picks::{TOOL_FILTER, ToolPicks};
use planora_feature::{BodyRef, FeatureId, FeatureKind, Formulas, SplitBodySpec};
use planora_i18n::tr;
use planora_render::Pick;

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitBodySlot {
    Bodies,
    Tools,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SplitBodyForm {
    bodies: Vec<BodyRef>,
    tools: ToolPicks,
    /// „Teilungswerkzeug(e) erweitern“.
    pub extend: bool,
    active: SplitBodySlot,
    editing: Option<Editing>,
    repicked: Vec<BodyRef>,
    browser: BrowserBody,
    error: Option<Msg>,
}

impl SplitBodyForm {
    /// Neues Fenster; gewählte Körper werden geteilt. Das Feld springt nicht weiter, außer die
    /// Vorauswahl hat es schon gefüllt.
    pub fn new_create(state: &mut AppState) -> SplitBodyForm {
        let bodies = body_picks::from_selection(state);
        SplitBodyForm {
            active: if bodies.is_empty() {
                SplitBodySlot::Bodies
            } else {
                SplitBodySlot::Tools
            },
            bodies,
            tools: ToolPicks::default(),
            extend: true,
            editing: None,
            repicked: Vec::new(),
            browser: BrowserBody::default(),
            error: None,
        }
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<SplitBodyForm> {
        let FeatureKind::SplitBody(s) = &state.document.feature(id)?.kind else {
            return None;
        };
        Some(SplitBodyForm {
            bodies: s.bodies.clone(),
            tools: ToolPicks::of(&s.tools),
            extend: s.extend,
            active: SplitBodySlot::Bodies,
            editing: Editing::of(state, id),
            repicked: Vec::new(),
            browser: BrowserBody::default(),
            error: None,
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn bodies(&self) -> &[BodyRef] {
        &self.bodies
    }

    pub fn tools(&self) -> &ToolPicks {
        &self.tools
    }

    pub fn active(&self) -> SplitBodySlot {
        self.active
    }

    fn click_body(&mut self, state: &AppState, index: usize) -> Result<(), Msg> {
        let body = body_picks::source_of(state, index)?;
        if self.active == SplitBodySlot::Tools {
            self.repicked.push(body);
            return self.tools.click_body(state, index);
        }
        if self.bodies.contains(&body) {
            self.bodies.retain(|b| *b != body);
        } else {
            self.bodies.push(body);
            self.repicked.push(body);
        }
        Ok(())
    }

    fn click(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        let PlaneClick::View(pick) = click else {
            return match self.active {
                SplitBodySlot::Bodies => Ok(()),
                SplitBodySlot::Tools => self.tools.click(state, click, true),
            };
        };
        // Mit dem Auswahlfilter „nur Körper“ trifft der Klick auch als Werkzeug den ganzen Körper.
        let whole = match state.tools.filter.resolve(pick) {
            Some(Pick::Body(b)) => Some(b),
            _ if self.active == SplitBodySlot::Bodies => body_picks::body_of(pick),
            _ => None,
        };
        match whole {
            Some(b) => self.click_body(state, b),
            None if self.active == SplitBodySlot::Tools => self.tools.click(state, click, true),
            None => Ok(()),
        }
    }
}

impl FaceWindow for SplitBodyForm {
    const KEY: &'static str = "split_body";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("feature-label-split-body")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn repicked(&self) -> Vec<BodyRef> {
        self.repicked.clone()
    }

    fn step(&self, _state: &AppState) -> Result<FaceStep, Msg> {
        if self.bodies.is_empty() {
            return Err(crate::msg!("split-pick-body"));
        }
        if self.tools.is_empty() {
            return Err(crate::msg!("split-pick-tool"));
        }
        Ok(FaceStep {
            repicked: Vec::new(),
            kind: FeatureKind::SplitBody(SplitBodySpec {
                bodies: self.bodies.clone(),
                tools: self.tools.tools().to_vec(),
                extend: self.extend,
            }),
            formulas: Formulas::new(),
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(click) = profile_pick_ui::take_view_click(state) {
            self.error = self.click(state, click).err();
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if let Some(body) = self.browser.take(state) {
            self.error = self.click_body(state, body).err();
        }
    }

    fn publish(&mut self, state: &mut AppState) {
        let filter = match self.active {
            SplitBodySlot::Bodies => PickFilter::FACES,
            SplitBodySlot::Tools => TOOL_FILTER,
        };
        profile_pick_ui::publish_filter(state, filter);
        // Zeigt die Vorschau die Stücke, stünden die Kanten des alten Körpers im Weg.
        let shown = state.extrude_preview.as_ref();
        let mut marks = Vec::new();
        if shown.is_none_or(|p| p.result_count() == 0) {
            let all = self.bodies.iter();
            marks.extend(all.flat_map(|b| body_picks::marks_of(state, *b)));
        }
        let cut = self.tools.marks(state);
        marks.extend(cut.iter().cloned());
        // Das Werkzeug (Ebene, Fläche, Körper, Skizzenkurve) ist wie in Fusion rot (T-A20).
        let tools = ToolMarks {
            planes: true,
            cut,
            ..ToolMarks::default()
        };
        state.set_dialog_marks_with(marks, tools);
        state.extrude_grip = None;
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        _errors: &mut Vec<String>,
        _field_enter: &mut bool,
    ) {
        let on = |s| self.active == s;
        let bodies = slot_row(
            ui,
            (tr!("split-field-bodies"), tr!("split-tip-bodies")),
            on(SplitBodySlot::Bodies),
            bodies_text(state, &self.bodies),
            !self.bodies.is_empty(),
        );
        let tools = slot_row(
            ui,
            (tr!("split-field-tools"), tr!("split-tip-tools")),
            on(SplitBodySlot::Tools),
            self.tools.text(state),
            !self.tools.is_empty(),
        );
        if bodies.chosen {
            self.active = SplitBodySlot::Bodies;
        }
        if tools.chosen {
            self.active = SplitBodySlot::Tools;
        }
        if bodies.cleared {
            self.bodies.clear();
        }
        if tools.cleared {
            self.tools.clear();
        }
        if bodies.cleared || tools.cleared {
            self.error = None;
        }

        ui.label(tr!("split-extend-tools"))
            .on_hover_text(tr!("split-tip-extend"));
        ui.checkbox(&mut self.extend, "");
        ui.end_row();
    }
}
