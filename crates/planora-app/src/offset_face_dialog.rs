//! Fenster „Fläche versetzen“ (TP 13 Etappe 2), wie in Fusion: Flächen und Abstand mit einem Pfeil
//! längs der Außennormalen. Es legt an und bearbeitet ([`crate::face_edit_step::show`]).

use crate::extrude_dialog::{Num, named_number_row};
use crate::extrude_grip::{ExtrudeGripSpec, ExtrudeGrips, GripMove};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow};
use crate::face_picks::FaceList;
use crate::msg::Msg;
use crate::plane_dialog::PlaneClick;
use crate::profile_pick_ui;
use crate::state::{AppState, PickFilter};
use planora_feature::{FacePick, FeatureId, FeatureKind, FieldKey, Formulas, OffsetFacesSpec};
use planora_i18n::tr;
use planora_render::Pick;

#[derive(Clone, Debug, PartialEq)]
pub struct OffsetFaceForm {
    faces: FaceList,
    distance: Num,
    editing: Option<Editing>,
    error: Option<Msg>,
    /// Stand des Felds vor einem laufenden Zug am Griff.
    grip_backup: Option<Num>,
}

impl OffsetFaceForm {
    /// Neues Fenster; gewählte Flächen gehen als Vorauswahl hinein.
    pub fn new_create(state: &mut AppState) -> OffsetFaceForm {
        let scope = state.document.param_scope();
        OffsetFaceForm {
            faces: FaceList::from_selection(state, false),
            distance: Num::new(FieldKey::Abstand, 0.0, None, &scope),
            editing: None,
            error: None,
            grip_backup: None,
        }
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<OffsetFaceForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::OffsetFaces(s) = &feature.kind else {
            return None;
        };
        let formula = feature.formulas().get(&FieldKey::Abstand).cloned();
        let scope = state.document.param_scope();
        Some(OffsetFaceForm {
            faces: FaceList::of(&s.picks),
            distance: Num::new(FieldKey::Abstand, s.distance, formula, &scope),
            editing: Editing::of(state, id),
            error: None,
            grip_backup: None,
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

    /// Setzt den Text des Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        let known = key == FieldKey::Abstand;
        if known {
            self.distance.text = text.to_string();
        }
        known
    }

    /// Der zuletzt gesetzte Wert (mm), ohne den Text auszuwerten.
    pub fn value(&self, key: FieldKey) -> f64 {
        if key == FieldKey::Abstand {
            self.distance.value
        } else {
            0.0
        }
    }

    /// Übernimmt einen Zug am Griff ins Feld (die Zahl ersetzt eine Formel); Esc stellt das Feld
    /// samt Formel zurück.
    fn take_grip(&mut self, state: &mut AppState) {
        let Some(g) = state.extrude_grip.as_mut() else {
            return;
        };
        let (cancelled, moved, dragging) = (g.take_cancel(), g.take_move(), g.dragging());
        if cancelled && let Some(old) = self.grip_backup.take() {
            self.distance = old;
        } else if let Some(GripMove::Side1(v)) = moved {
            let old = self.distance.clone();
            self.distance.set_value(v, &state.document.param_scope());
            self.grip_backup.get_or_insert(old);
            self.error = None;
        }
        if !dragging {
            self.grip_backup = None;
        }
    }
}

impl FaceWindow for OffsetFaceForm {
    const KEY: &'static str = "offset_face";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("offset-face-title")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step(&self, state: &AppState) -> Result<FaceStep, Msg> {
        if self.faces.is_empty() {
            return Err(crate::msg!("offset-face-pick-first"));
        }
        let (distance, formula) = self.distance.read(&state.document.param_scope())?;
        if distance == 0.0 {
            return Err(crate::msg!("kernel-face-op-distance"));
        }
        let formulas: Formulas = formula
            .map(|text| (FieldKey::Abstand, text))
            .into_iter()
            .collect();
        let picks = self.faces.picks();
        let kind = FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance });
        Ok(FaceStep { kind, formulas })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(PlaneClick::View(Pick::Face(at))) = profile_pick_ui::take_view_click(state) {
            self.error = self.faces.click(state, at, false).err();
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        self.take_grip(state);
    }

    fn publish(&mut self, state: &mut AppState) {
        self.faces.refresh(state, false);
        profile_pick_ui::publish_filter(state, PickFilter::FACES);
        state.set_dialog_marks(self.faces.marks());
        let value = self.distance.read(&state.document.param_scope());
        let spec = self.faces.anchor().zip(value.ok());
        let spec = spec.map(|((origin, dir), (side1, _))| ExtrudeGripSpec {
            origin,
            dir,
            side1,
            side2: None,
            taper_handle: false,
            taper: 0.0,
        });
        state.extrude_grip = spec.map(|s| ExtrudeGrips::follow(state.extrude_grip, s));
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("props-faces"))
            .on_hover_text(tr!("offset-face-tip-picks"));
        ui.horizontal(|ui| {
            ui.label(faces_text(self.faces.len()));
            if !self.faces.is_empty() && ui.small_button(tr!("analysis-remove")).clicked() {
                self.faces.clear();
                self.error = None;
            }
        });
        ui.end_row();
        let scope = state.document.param_scope();
        named_number_row(ui, &mut self.distance, &scope, errors, field_enter)
            .on_hover_text(tr!("offset-face-tip-distance"));
    }
}

/// „2 Flächen“ bzw. die Aufforderung bei leerer Wahl.
pub(crate) fn faces_text(n: usize) -> String {
    if n == 0 {
        tr!("extrude-slot-empty")
    } else {
        tr!("shell-picked-faces", n = n)
    }
}
