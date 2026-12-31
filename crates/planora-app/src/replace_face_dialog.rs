//! Fenster „Fläche ersetzen“ (TP 13 Etappe 2), wie in Fusion: Quellflächen, Tangentenkette und
//! Zielfläche. Ein Klick auf ein Auswahlfeld entscheidet, wohin die Wahl in der Ansicht geht.

use crate::face_edit_step::{Editing, FaceStep, FaceWindow};
use crate::face_picks::FaceList;
use crate::msg::Msg;
use crate::offset_face_dialog::faces_text;
use crate::plane_dialog::{PlaneClick, SlotValue, base_of_click, describe};
use crate::profile_pick_ui;
use crate::state::{AppState, IncludePick, PickFilter, mesh_locked_hint};
use crate::tool_picks::{base_mark, face_mark};
use planora_feature::planes::PlaneBase;
use planora_feature::{
    BodyRef, FacePick, FaceRef, FeatureId, FeatureKind, Formulas, ReplaceFacesSpec, ReplaceWith,
    resolve_face,
};
use planora_i18n::tr;
use planora_render::Pick;

/// Das Auswahlfeld, das Klicks der Ansicht bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplaceSlot {
    Source,
    Target,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplaceFaceForm {
    faces: FaceList,
    pub tangent_chain: bool,
    target: Option<ReplaceWith>,
    active: ReplaceSlot,
    editing: Option<Editing>,
    error: Option<Msg>,
}

impl ReplaceFaceForm {
    /// Neues Fenster; gewählte Flächen werden Quellflächen, dann wartet das Zielfeld.
    pub fn new_create(state: &mut AppState) -> ReplaceFaceForm {
        let faces = FaceList::from_selection(state, false);
        let active = if faces.is_empty() {
            ReplaceSlot::Source
        } else {
            ReplaceSlot::Target
        };
        ReplaceFaceForm {
            faces,
            tangent_chain: false,
            target: None,
            active,
            editing: None,
            error: None,
        }
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<ReplaceFaceForm> {
        let FeatureKind::ReplaceFaces(s) = &state.document.feature(id)?.kind else {
            return None;
        };
        Some(ReplaceFaceForm {
            faces: FaceList::of(&s.picks),
            tangent_chain: s.tangent_chain,
            target: Some(s.target.clone()),
            active: ReplaceSlot::Source,
            editing: Editing::of(state, id),
            error: None,
        })
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn pick_count(&self) -> usize {
        self.faces.len()
    }

    pub fn picks(&self) -> Vec<FacePick> {
        self.faces.picks()
    }

    pub fn target(&self) -> Option<&ReplaceWith> {
        self.target.as_ref()
    }

    pub fn active(&self) -> ReplaceSlot {
        self.active
    }

    /// Das Ziel zu einem Klick: eine Ebene oder die Fläche eines anderen Körpers.
    fn target_of(&self, state: &AppState, click: PlaneClick) -> Result<ReplaceWith, Msg> {
        let PlaneClick::View(Pick::Face(at)) = click else {
            return base_of_click(state, click).map(ReplaceWith::Plane);
        };
        if state.is_mesh(at.body) {
            return Err(Msg::Raw(mesh_locked_hint()));
        }
        let body = state.bodies.get(at.body);
        let b = body.ok_or_else(|| crate::msg!("state-body-not-found"))?;
        if self.faces.has_body(b.source) {
            return Err(crate::msg!("replace-face-same-body"));
        }
        FaceRef::from_face(&b.solid, at.face, &state.kernel.tolerance)
            .map(ReplaceWith::Face)
            .map_err(|e| Msg::Raw(e.to_string()))
    }

    /// Der Körper der Zielfläche, falls das Ziel eine Fläche ist und sie noch gefunden wird.
    fn target_body(&self, state: &AppState) -> Option<BodyRef> {
        let ReplaceWith::Face(r) = self.target.as_ref()? else {
            return None;
        };
        let solids: Vec<&planora_kernel::Solid> = state.bodies.iter().map(|b| &*b.solid).collect();
        let found = resolve_face(&solids, r, &state.kernel.tolerance).ok()?;
        state.bodies.get(found.body).map(|b| b.source)
    }

    fn click(&mut self, state: &AppState, click: PlaneClick) {
        let done = match (self.active, click) {
            (ReplaceSlot::Source, PlaneClick::View(Pick::Face(at))) => {
                // Auch in dieser Reihenfolge darf das Ziel nicht zum Körper der Quelle gehören.
                let target = self.target_body(state);
                let same =
                    target.is_some() && state.bodies.get(at.body).map(|b| b.source) == target;
                if same {
                    Err(crate::msg!("replace-face-same-body"))
                } else {
                    self.faces.click(state, at, self.tangent_chain)
                }
            }
            (ReplaceSlot::Source, _) => Ok(()),
            (ReplaceSlot::Target, _) => self.target_of(state, click).map(|t| {
                // Dasselbe Ziel nochmals gewählt fällt heraus.
                self.target = (self.target.as_ref() != Some(&t)).then_some(t);
            }),
        };
        self.error = done.err();
    }

    fn target_mark(&self, state: &AppState) -> Option<IncludePick> {
        match self.target.as_ref()? {
            ReplaceWith::Plane(b) => base_mark(state, b),
            ReplaceWith::Face(r) => face_mark(state, r),
        }
    }

    fn target_text(&self, state: &AppState) -> String {
        let base = match &self.target {
            None => return tr!("extrude-slot-empty"),
            Some(ReplaceWith::Plane(b)) => b.clone(),
            Some(ReplaceWith::Face(f)) => PlaneBase::Face(f.clone()),
        };
        describe(state, &SlotValue::Base(base))
    }
}

impl FaceWindow for ReplaceFaceForm {
    const KEY: &'static str = "replace_face";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("replace-face-title")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step(&self, _state: &AppState) -> Result<FaceStep, Msg> {
        if self.faces.is_empty() {
            return Err(crate::msg!("replace-face-pick-first"));
        }
        let Some(target) = self.target.clone() else {
            return Err(crate::msg!("replace-face-pick-target"));
        };
        let kind = FeatureKind::ReplaceFaces(ReplaceFacesSpec {
            picks: self.faces.picks(),
            tangent_chain: self.tangent_chain,
            target,
        });
        let formulas = Formulas::new();
        Ok(FaceStep {
            repicked: Vec::new(),
            kind,
            formulas,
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
    }

    fn publish(&mut self, state: &mut AppState) {
        self.faces.refresh(state, self.tangent_chain);
        let filter = match self.active {
            ReplaceSlot::Source => PickFilter::FACES,
            ReplaceSlot::Target => PickFilter::BASES,
        };
        profile_pick_ui::publish_filter(state, filter);
        let mut marks = self.faces.marks_beside_preview(state);
        marks.extend(self.target_mark(state));
        state.set_dialog_marks(marks);
        state.extrude_grip = None;
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        _errors: &mut Vec<String>,
        _field_enter: &mut bool,
    ) {
        ui.label(tr!("replace-face-sources"))
            .on_hover_text(tr!("replace-face-tip-sources"));
        ui.horizontal(|ui| {
            let on = self.active == ReplaceSlot::Source;
            if ui
                .selectable_label(on, faces_text(self.faces.len()))
                .clicked()
            {
                self.active = ReplaceSlot::Source;
            }
            if !self.faces.is_empty() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.faces.clear();
                self.active = ReplaceSlot::Source;
                self.error = None;
            }
        });
        ui.end_row();

        ui.label(tr!("shell-field-chain"))
            .on_hover_text(tr!("shell-tip-chain"));
        ui.checkbox(&mut self.tangent_chain, "");
        ui.end_row();

        ui.label(tr!("replace-face-targets"))
            .on_hover_text(tr!("replace-face-tip-targets"));
        ui.horizontal(|ui| {
            let on = self.active == ReplaceSlot::Target;
            if ui.selectable_label(on, self.target_text(state)).clicked() {
                self.active = ReplaceSlot::Target;
            }
            if self.target.is_some() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.target = None;
                self.active = ReplaceSlot::Target;
                self.error = None;
            }
        });
        ui.end_row();
    }
}
