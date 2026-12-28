//! Teil „Flächen“ von „Verschieben/Kopieren“ (TP 13): Statt ganzer Körper bewegt das Fenster
//! einzelne Flächen. Bewegung, Triade und Zahlenfelder sind dieselben. Die Körper verformen sich
//! dabei, deshalb rechnet die Vorschau den Schritt im Hintergrund wie „Fläche versetzen“, statt
//! die Körper nur mit einer Matrix zu zeichnen.

use planora_feature::{BodyRef, FeatureKind, MoveFacesSpec};
use planora_math::DMat4;
use planora_render::Pick;

use super::{MoveDialog, MoveObject, MoveSlot, PivotOrigin, moves};
use crate::face_edit_step::FaceStep;
use crate::msg::Msg;
use crate::plane_dialog::PlaneClick;
use crate::sketch_triad::Triad;
use crate::state::AppState;

impl AppState {
    /// Bewegt das offene Fenster „Verschieben/Kopieren“ einzelne Flächen? Dann gehören ihm
    /// Vorschau und Hervorhebung.
    pub(crate) fn moving_faces(&self) -> bool {
        self.move_dialog.as_ref().is_some_and(|d| d.moves_faces())
    }
}

impl MoveDialog {
    pub fn object(&self) -> MoveObject {
        self.object
    }

    /// Anzahl der gewählten Flächen.
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    /// Wechselt „Objekt verschieben“; Auswahl und Bewegung beginnen neu. Beim Bearbeiten steht es
    /// fest.
    pub fn set_object(&mut self, state: &AppState, object: MoveObject) {
        if self.object == object || self.object_locked() {
            return;
        }
        self.object = object;
        self.bodies.clear();
        self.faces.clear();
        self.copy = false;
        self.pasted = false;
        self.restart(state);
    }

    pub(super) fn moves_faces(&self) -> bool {
        self.object == MoveObject::Faces
    }

    /// Ist weder ein Körper noch eine Fläche gewählt?
    pub(super) fn nothing_chosen(&self) -> bool {
        match self.object {
            MoveObject::Bodies => self.bodies.is_empty(),
            MoveObject::Faces => self.faces.is_empty(),
        }
    }

    /// Klick auf eine Fläche: nimmt sie dazu oder heraus.
    pub(super) fn click_face(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        let PlaneClick::View(Pick::Face(at)) = click else {
            let what = self.prompt(MoveSlot::Bodies);
            return Err(crate::msg!("plane-wrong-pick", what = what));
        };
        self.faces.click(state, at, false)?;
        // Beim Bearbeiten ersetzt die neue Wahl, was es nicht mehr gibt.
        self.faces.drop_missing(state);
        self.place_pivot(state);
        self.error = None;
        Ok(())
    }

    /// Setzt den Drehpunkt auf die erste Fläche, Z ist ihre Normale; beim Bearbeiten dorthin, wo
    /// sie nach der gespeicherten Bewegung liegt.
    pub(super) fn place_pivot_on_face(&mut self, state: &AppState) {
        if self.faces.is_empty() {
            self.forget_pivot();
        } else if self.pivot_from == PivotOrigin::Unset
            && self.untouched()
            && let Some(frame) = self.faces.first_frame(state)
        {
            let base = self.base();
            self.triad.triad = Triad::default();
            self.triad.place(&frame.transformed(&base));
            self.pivot_from = PivotOrigin::Face;
        }
    }

    /// Die Eingaben als Schritt „Flächen verschieben“.
    pub(super) fn face_step(&self, state: &AppState) -> Result<FaceStep, Msg> {
        let (motion, formulas) = self.motion(state)?;
        let picks = self.faces.picks();
        Ok(FaceStep {
            repicked: Vec::new(),
            kind: FeatureKind::MoveFaces(MoveFacesSpec { picks, motion }),
            formulas,
            existing: None,
        })
    }

    /// Warum die Vorschau den Schritt nicht rechnen kann.
    pub(super) fn face_error(&self, state: &AppState) -> Option<String> {
        let shown = state
            .extrude_preview
            .as_ref()
            .filter(|_| self.moves_faces());
        shown.and_then(|p| p.error()).map(str::to_string)
    }

    /// Hält Vorschau und Hervorhebung der Flächen zu den Eingaben (`matrix`: die Bewegung).
    pub(super) fn show_faces(&mut self, state: &mut AppState, matrix: Option<&DMat4>) {
        if !self.moves_faces() {
            if state.extrude_preview.take().is_some() {
                state.set_dialog_marks(Vec::new());
            }
            return;
        }
        self.faces.refresh(state, false);
        let mut pv = state.extrude_preview.take().unwrap_or_default();
        let moved = matrix.is_some_and(moves) && !self.faces.is_empty();
        match self.face_step(state) {
            Ok(step) if moved => {
                pv.request(state, step, self.editing());
            }
            _ => pv.clear(),
        }
        pv.tick(state, self.before_drag.is_some());
        state.extrude_preview = Some(pv);
        state.set_dialog_marks(self.faces.marks_beside_preview(state));
    }

    /// Ergäbe „OK“ beim Bearbeiten genau den Schritt, den es schon gibt?
    pub(super) fn faces_unchanged(&self, state: &AppState) -> bool {
        let f = self.editing().and_then(|id| state.document.feature(id));
        let (Some(f), Ok(step)) = (f, self.face_step(state)) else {
            return false;
        };
        f.kind == step.kind && *f.formulas() == step.formulas
    }

    /// „OK“: legt den Schritt an oder ändert den bearbeiteten, je ein Rückgängig-Schritt.
    pub(super) fn ok_faces(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, Msg> {
        if self.faces.is_empty() {
            return Err(crate::msg!("move-error-no-face"));
        }
        if let Some(step) = self.step() {
            step.check_version(state)?;
        }
        let matrix = self.preview(state)?;
        let editing = self.editing();
        if editing.is_none() || !self.faces_unchanged(state) {
            if !moves(&matrix) {
                return Err(crate::msg!("move-no-motion-faces"));
            }
            let step = self.face_step(state)?;
            match editing {
                Some(id) => {
                    let done = state.apply_face_step_edit(id, step, &[]);
                    if let Some(f) = state.document.feature(id)
                        && done.is_err()
                        && let Some(e) = &mut self.editing
                    {
                        // Das Zurückholen gibt dem Schritt einen neuen Stand.
                        e.step = crate::step_edit::StepEdit::new(f);
                    }
                    done.map(|_| ()).map_err(Msg::Raw)?;
                }
                None => {
                    state.add_face_step(step).map_err(Msg::Raw)?;
                }
            }
        }
        if let Some(id) = editing {
            state.end_edit_of(id);
        }
        Ok(Vec::new())
    }
}
