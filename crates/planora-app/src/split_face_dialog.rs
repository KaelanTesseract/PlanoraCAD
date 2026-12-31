//! Fenster „Fläche teilen“ (TP 13 Etappe 3), wie in Fusion: zu teilende Flächen,
//! Teilungswerkzeug, Kettenwahl der Skizzenkurven, Teilungstyp und je nach Typ „dehnen“ oder die
//! Projektionsrichtung. Ein Wechsel des Typs lässt jede Auswahl stehen.

use crate::body_picks::BrowserBody;
use crate::face_edit_step::{Editing, FaceStep, FaceWindow, slot_row};
use crate::face_picks::FaceList;
use crate::msg::Msg;
use crate::offset_face_dialog::faces_text;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::pull_dialog::describe_direction;
use crate::pull_pick::{self, PickField};
use crate::split_info::face_split_name;
use crate::state::{AppState, PickFilter, ToolMarks};
use crate::tool_picks::{TOOL_FILTER, ToolPicks};
use planora_feature::{
    BodyRef, DirectionRef, FacePick, FaceSplitKind, FeatureId, FeatureKind, Formulas,
    SplitFaceSpec, SplitTool,
};
use planora_i18n::tr;
use planora_render::Pick;

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitFaceSlot {
    Faces,
    Tools,
    Direction,
}

/// „Teilungstyp“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitType {
    Surface,
    Vector,
    Closest,
}

impl SplitType {
    pub const ALL: [SplitType; 3] = [SplitType::Surface, SplitType::Vector, SplitType::Closest];
}

#[derive(Clone, Debug, PartialEq)]
pub struct SplitFaceForm {
    faces: FaceList,
    tools: ToolPicks,
    /// „Kette auswählen“: gilt für die nächsten Klicks auf Skizzenkurven.
    pub chain: bool,
    kind: SplitType,
    /// „Teilungswerkzeug dehnen“; gilt nur beim Flächenschnitt.
    pub extend: bool,
    direction: Option<DirectionRef>,
    active: SplitFaceSlot,
    editing: Option<Editing>,
    repicked: Vec<BodyRef>,
    browser: BrowserBody,
    error: Option<Msg>,
}

impl SplitFaceForm {
    fn blank(faces: FaceList) -> SplitFaceForm {
        SplitFaceForm {
            faces,
            tools: ToolPicks::default(),
            chain: true,
            kind: SplitType::Surface,
            extend: true,
            direction: None,
            active: SplitFaceSlot::Faces,
            editing: None,
            repicked: Vec::new(),
            browser: BrowserBody::default(),
            error: None,
        }
    }

    /// Neues Fenster; gewählte Flächen werden geteilt, dann wartet das Werkzeug.
    pub fn new_create(state: &mut AppState) -> SplitFaceForm {
        let mut f = SplitFaceForm::blank(FaceList::from_selection(state, false));
        if !f.faces.is_empty() {
            f.active = SplitFaceSlot::Tools;
        }
        f
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<SplitFaceForm> {
        let FeatureKind::SplitFace(s) = &state.document.feature(id)?.kind else {
            return None;
        };
        let mut f = SplitFaceForm::blank(FaceList::of(&s.faces));
        let mut chains = s.tools.iter().filter_map(|t| match t {
            SplitTool::Curve { chain, .. } => Some(*chain),
            _ => None,
        });
        f.chain = chains.next().unwrap_or(true);
        f.tools = ToolPicks::of(&s.tools);
        match &s.kind {
            FaceSplitKind::Surface { extend } => f.extend = *extend,
            FaceSplitKind::Vector(d) => {
                f.kind = SplitType::Vector;
                f.direction = Some(d.clone());
            }
            FaceSplitKind::Closest => f.kind = SplitType::Closest,
        }
        f.editing = Editing::of(state, id);
        Some(f)
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn picks(&self) -> Vec<FacePick> {
        self.faces.picks()
    }

    pub fn tools(&self) -> &ToolPicks {
        &self.tools
    }

    pub fn direction(&self) -> Option<&DirectionRef> {
        self.direction.as_ref()
    }

    pub fn active(&self) -> SplitFaceSlot {
        self.active
    }

    pub fn split_type(&self) -> SplitType {
        self.kind
    }

    /// Wählt den Teilungstyp; die Auswahl aller Felder bleibt.
    pub fn set_type(&mut self, kind: SplitType) {
        self.kind = kind;
        if kind == SplitType::Vector && self.direction.is_none() {
            self.active = SplitFaceSlot::Direction;
        } else if self.active == SplitFaceSlot::Direction {
            self.active = SplitFaceSlot::Tools;
        }
        self.error = None;
    }

    /// Der Typ mit seinen Angaben; `None`, solange die Richtung fehlt.
    fn full_kind(&self) -> Option<FaceSplitKind> {
        Some(match self.kind {
            SplitType::Surface => FaceSplitKind::Surface {
                extend: self.extend,
            },
            SplitType::Vector => FaceSplitKind::Vector(self.direction.clone()?),
            SplitType::Closest => FaceSplitKind::Closest,
        })
    }

    /// Ein ganzer Körper als Werkzeug.
    fn click_body(&mut self, state: &AppState, index: usize) -> Result<(), Msg> {
        self.tools.click_body(state, index)?;
        self.repicked
            .extend(state.bodies.get(index).map(|b| b.source));
        Ok(())
    }

    fn click(&mut self, state: &mut AppState, click: PlaneClick) {
        let done = match (self.active, click) {
            (SplitFaceSlot::Faces, PlaneClick::View(Pick::Face(at))) => {
                self.faces.click(state, at, false)
            }
            (SplitFaceSlot::Faces, _) => Ok(()),
            (SplitFaceSlot::Tools, PlaneClick::View(pick)) => {
                match state.tools.filter.resolve(pick) {
                    Some(Pick::Body(b)) => self.click_body(state, b),
                    _ => self.tools.click(state, click, self.chain),
                }
            }
            (SplitFaceSlot::Tools, _) => self.tools.click(state, click, self.chain),
            (SplitFaceSlot::Direction, _) => match pull_pick::direction_from_click(state, click) {
                Some(d) => {
                    self.direction = Some(d);
                    Ok(())
                }
                None => Err(crate::msg!("pull-direction-bad")),
            },
        };
        self.error = done.err();
    }
}

fn type_name(kind: SplitType) -> String {
    match kind {
        SplitType::Surface => face_split_name(&FaceSplitKind::Surface { extend: true }),
        SplitType::Vector => tr!("split-type-vector"),
        SplitType::Closest => face_split_name(&FaceSplitKind::Closest),
    }
}

impl FaceWindow for SplitFaceForm {
    const KEY: &'static str = "split_face";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("feature-label-split-face")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn repicked(&self) -> Vec<BodyRef> {
        self.repicked.clone()
    }

    fn step(&self, _state: &AppState) -> Result<FaceStep, Msg> {
        if self.faces.is_empty() {
            return Err(crate::msg!("split-pick-face"));
        }
        if self.tools.is_empty() {
            return Err(crate::msg!("split-pick-tool"));
        }
        let kind = self
            .full_kind()
            .ok_or_else(|| crate::msg!("split-pick-direction"))?;
        Ok(FaceStep {
            repicked: Vec::new(),
            kind: FeatureKind::SplitFace(SplitFaceSpec {
                faces: self.faces.picks(),
                tools: self.tools.tools().to_vec(),
                kind,
            }),
            formulas: Formulas::new(),
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(click) = profile_pick_ui::take_view_click(state) {
            self.click(state, click);
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if let Some(d) = pull_pick::take_step_direction(state) {
            self.direction = Some(d);
            self.error = None;
        }
        if let Some(body) = self.browser.take(state)
            && self.active == SplitFaceSlot::Tools
        {
            self.error = self.click_body(state, body).err();
        }
    }

    fn publish(&mut self, state: &mut AppState) {
        self.faces.refresh(state, false);
        let picking = self.active == SplitFaceSlot::Direction;
        let filter = match self.active {
            SplitFaceSlot::Faces => PickFilter::FACES,
            SplitFaceSlot::Tools => TOOL_FILTER,
            SplitFaceSlot::Direction => pull_pick::filter_for(PickField::Direction),
        };
        profile_pick_ui::publish_filter(state, filter);
        pull_pick::publish_step(state, picking);
        let mut marks = self.faces.marks_beside_preview(state);
        // Wie in Fusion: die zu teilenden Flächen blau, das Werkzeug hell violett (T-A20).
        let tools = ToolMarks {
            planes: true,
            split_faces: Some(self.faces.marks()),
            ..ToolMarks::default()
        };
        marks.extend(self.tools.marks(state));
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
        let faces = slot_row(
            ui,
            (tr!("split-field-faces"), tr!("split-tip-faces")),
            self.active == SplitFaceSlot::Faces,
            faces_text(self.faces.len()),
            !self.faces.is_empty(),
        );
        if faces.chosen {
            self.active = SplitFaceSlot::Faces;
        }
        if faces.cleared {
            self.faces.clear();
            self.error = None;
        }
        let tools = slot_row(
            ui,
            (tr!("split-field-tool"), tr!("split-tip-tools")),
            self.active == SplitFaceSlot::Tools,
            self.tools.text(state),
            !self.tools.is_empty(),
        );
        if tools.chosen {
            self.active = SplitFaceSlot::Tools;
        }
        if tools.cleared {
            self.tools.clear();
            self.error = None;
        }

        ui.label(tr!("split-chain"))
            .on_hover_text(tr!("split-tip-chain"));
        ui.checkbox(&mut self.chain, "");
        ui.end_row();

        ui.label(tr!("split-field-type"))
            .on_hover_text(tr!("split-tip-type"));
        let mut kind = self.kind;
        egui::ComboBox::from_id_salt("split-type")
            .selected_text(type_name(kind))
            .show_ui(ui, |ui| {
                for k in SplitType::ALL {
                    ui.selectable_value(&mut kind, k, type_name(k));
                }
            });
        if kind != self.kind {
            self.set_type(kind);
        }
        ui.end_row();

        match self.kind {
            SplitType::Surface => {
                ui.label(tr!("split-extend-tool"))
                    .on_hover_text(tr!("split-tip-extend"));
                ui.checkbox(&mut self.extend, "");
                ui.end_row();
            }
            SplitType::Vector => {
                let text = self.direction.as_ref();
                let text = text.map_or_else(
                    || tr!("extrude-slot-empty"),
                    |d| describe_direction(state, d),
                );
                let direction = slot_row(
                    ui,
                    (tr!("split-field-direction"), tr!("split-tip-direction")),
                    self.active == SplitFaceSlot::Direction,
                    text,
                    self.direction.is_some(),
                );
                if direction.chosen {
                    self.active = SplitFaceSlot::Direction;
                }
                if direction.cleared {
                    self.direction = None;
                    self.error = None;
                }
            }
            SplitType::Closest => {}
        }
    }
}
