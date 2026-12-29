//! Fenster „Kombinieren“ (TP 13 Etappe 3), wie in Fusion: Zielkörper, Werkzeugkörper, Vorgang und
//! „Werkzeuge beibehalten“. Der erste Klick füllt das Ziel, die weiteren die Werkzeuge; ein
//! zweiter Klick nimmt einen Körper heraus.

use crate::body_picks::{self, BrowserBody, bodies_text};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow, slot_row};
use crate::msg::Msg;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::state::{AppState, PickFilter, ToolMarks};
use planora_feature::{BodyRef, CombineSpec, FeatureId, FeatureKind, Formulas};
use planora_i18n::tr;
use planora_kernel::BoolOp;

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombineSlot {
    Target,
    Tools,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CombineForm {
    target: Option<BodyRef>,
    tools: Vec<BodyRef>,
    pub op: BoolOp,
    pub keep_tools: bool,
    active: CombineSlot,
    editing: Option<Editing>,
    /// Bearbeitet einen Schritt der alten Art mit genau einem Werkzeug. Er bleibt so, solange er
    /// sich so schreiben lässt; die Datei ändert ihr Format dann nicht.
    old_kind: bool,
    /// Beim Bearbeiten ausdrücklich neu gewählte Körper (heilt einen verlorenen Bezug).
    repicked: Vec<BodyRef>,
    browser: BrowserBody,
    error: Option<Msg>,
}

impl CombineForm {
    fn blank(op: BoolOp) -> CombineForm {
        CombineForm {
            target: None,
            tools: Vec::new(),
            op,
            keep_tools: false,
            active: CombineSlot::Target,
            editing: None,
            old_kind: false,
            repicked: Vec::new(),
            browser: BrowserBody::default(),
            error: None,
        }
    }

    /// Neues Fenster; von den gewählten Körpern wird der erste das Ziel, die übrigen Werkzeuge.
    pub fn new_create(state: &mut AppState, op: BoolOp) -> CombineForm {
        let mut f = CombineForm::blank(op);
        let mut picked = body_picks::from_selection(state).into_iter();
        f.target = picked.next();
        f.tools = picked.collect();
        if f.target.is_some() {
            f.active = CombineSlot::Tools;
        }
        f
    }

    /// Fenster zum Bearbeiten des Schritts `id`, auch eines der alten Art mit einem Werkzeug.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<CombineForm> {
        let (spec, old_kind) = match &state.document.feature(id)?.kind {
            FeatureKind::Combine(s) => (s.clone(), false),
            FeatureKind::Boolean { target, tool, op } => {
                let spec = CombineSpec {
                    target: *target,
                    tools: vec![*tool],
                    op: *op,
                    keep_tools: false,
                };
                (spec, true)
            }
            _ => return None,
        };
        Some(CombineForm {
            target: Some(spec.target),
            tools: spec.tools,
            keep_tools: spec.keep_tools,
            active: CombineSlot::Tools,
            editing: Editing::of(state, id),
            old_kind,
            ..CombineForm::blank(spec.op)
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn target(&self) -> Option<BodyRef> {
        self.target
    }

    pub fn tools(&self) -> &[BodyRef] {
        &self.tools
    }

    pub fn active(&self) -> CombineSlot {
        self.active
    }

    /// Wahl des Felds, in das der nächste Klick geht.
    pub fn activate(&mut self, slot: CombineSlot) {
        self.active = slot;
    }

    /// Wahl des Körpers `index` der Ansicht für das aktive Feld.
    pub fn click_body(&mut self, state: &AppState, index: usize) {
        let body = match body_picks::source_of(state, index) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        self.error = None;
        if self.target == Some(body) {
            self.target = None;
            self.active = CombineSlot::Target;
            return;
        }
        let was_tool = self.tools.contains(&body);
        self.tools.retain(|t| *t != body);
        match self.active {
            CombineSlot::Target => {
                self.target = Some(body);
                self.active = CombineSlot::Tools;
            }
            CombineSlot::Tools if was_tool => return,
            CombineSlot::Tools => self.tools.push(body),
        }
        self.repicked.push(body);
    }
}

/// Bezeichnung des Vorgangs, wie in Fusion.
pub fn op_label(op: BoolOp) -> String {
    match op {
        BoolOp::Union => tr!("extrude-op-join"),
        BoolOp::Difference => tr!("extrude-op-cut"),
        BoolOp::Intersection => tr!("extrude-op-intersect"),
    }
}

impl FaceWindow for CombineForm {
    // Der Platz zum Abdocken heißt seit jeher so; er bleibt dem Nutzer erhalten.
    const KEY: &'static str = "boolean";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("boolean-title")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn repicked(&self) -> Vec<BodyRef> {
        self.repicked.clone()
    }

    fn step(&self, _state: &AppState) -> Result<FaceStep, Msg> {
        let target = self
            .target
            .ok_or_else(|| crate::msg!("combine-pick-target"))?;
        let kind = match self.tools.as_slice() {
            [] => return Err(crate::msg!("feature-combine-no-tool")),
            [tool] if self.old_kind && !self.keep_tools => FeatureKind::Boolean {
                target,
                tool: *tool,
                op: self.op,
            },
            tools => FeatureKind::Combine(CombineSpec {
                target,
                tools: tools.to_vec(),
                op: self.op,
                keep_tools: self.keep_tools,
            }),
        };
        Ok(FaceStep {
            repicked: Vec::new(),
            kind,
            formulas: Formulas::new(),
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(PlaneClick::View(p)) = profile_pick_ui::take_view_click(state)
            && let Some(body) = body_picks::body_of(p)
        {
            self.click_body(state, body);
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        if let Some(body) = self.browser.take(state) {
            self.click_body(state, body);
        }
    }

    fn publish(&mut self, state: &mut AppState) {
        profile_pick_ui::publish_filter(state, PickFilter::FACES);
        // Was abgezogen wird, ist wie in Fusion rot statt in der Auswahlfarbe (T-A20).
        let cut = self.op == BoolOp::Difference;
        let bodies = self
            .target
            .iter()
            .chain((!cut).then_some(&self.tools).into_iter().flatten());
        let marks = bodies.flat_map(|b| body_picks::marks_of(state, *b));
        let tools = ToolMarks {
            bodies: if cut { self.tools.clone() } else { Vec::new() },
            ..ToolMarks::default()
        };
        state.set_dialog_marks_with(marks.collect(), tools);
        state.extrude_grip = None;
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        _errors: &mut Vec<String>,
        _field_enter: &mut bool,
    ) {
        for slot in [CombineSlot::Target, CombineSlot::Tools] {
            let (label, tip, text) = match slot {
                CombineSlot::Target => (
                    tr!("combine-field-target"),
                    tr!("combine-tip-target"),
                    bodies_text(state, self.target.as_slice()),
                ),
                CombineSlot::Tools => (
                    tr!("combine-field-tools"),
                    tr!("combine-tip-tools"),
                    bodies_text(state, &self.tools),
                ),
            };
            let filled = match slot {
                CombineSlot::Target => self.target.is_some(),
                CombineSlot::Tools => !self.tools.is_empty(),
            };
            let clicks = slot_row(ui, (label, tip), self.active == slot, text, filled);
            if clicks.chosen {
                self.active = slot;
            }
            if clicks.cleared {
                match slot {
                    CombineSlot::Target => self.target = None,
                    CombineSlot::Tools => self.tools.clear(),
                }
                self.error = None;
            }
        }

        ui.label(tr!("combine-field-op"));
        egui::ComboBox::from_id_salt("combine-op")
            .selected_text(op_label(self.op))
            .show_ui(ui, |ui| {
                for op in [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection] {
                    ui.selectable_value(&mut self.op, op, op_label(op));
                }
            });
        ui.end_row();

        ui.label(tr!("combine-keep-tools"))
            .on_hover_text(tr!("combine-tip-keep"));
        ui.checkbox(&mut self.keep_tools, "");
        ui.end_row();
    }
}
