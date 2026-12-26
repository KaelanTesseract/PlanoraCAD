//! Schritt „Flächen verschieben“ (TP 13): dieselbe Bewegung wie beim Verschieben von Körpern, nur
//! für gewählte Flächen. Die Nachbarn werden angepasst (Messung in Fusion, Fälle W, Z, S, B, C).

use crate::compute::Computed;
use crate::error::FeatureError;
use crate::face_edit::{FacePick, check_picks, compute, kernel_error, pick_dependencies};
use crate::model::{BodyRef, Document, FeatureId};
use crate::placement::{Motion, solids_at};
use planora_i18n::tr;
use planora_kernel::AnalyticKernel;
use planora_kernel::face_ops::{FaceChange, FaceEdit, edit_faces};
use planora_math::DMat4;
use std::sync::atomic::AtomicBool;

/// Kleiner ist eine Bewegung keine (mm bzw. Anteil der Drehmatrix).
const NO_MOTION: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq)]
pub struct MoveFacesSpec {
    pub picks: Vec<FacePick>,
    /// Alles außer [`Motion::Align`]; „Ausrichten“ bewegt nur ganze Körper.
    pub motion: Motion,
}

impl MoveFacesSpec {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.picks)?;
        if matches!(self.motion, Motion::Align { .. }) {
            return Err(FeatureError::InvalidInput(tr!("feature-move-faces-align")));
        }
        self.motion.check_range()
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = pick_dependencies(&self.picks);
        out.extend(self.motion.dependencies());
        out
    }
}

/// Die Bewegung gilt für alle Körper und wird einmal bestimmt, aus dem Stand direkt vor dem
/// Schritt: Ihr Bezug darf auf einer der bewegten Flächen liegen.
pub(crate) fn compute_move(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    spec: &MoveFacesSpec,
    kernel: &AnalyticKernel,
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let (_, solids) = solids_at(doc, visible);
    let matrix = spec.motion.matrix(doc, &solids, &kernel.tolerance)?;
    if matrix.abs_diff_eq(DMat4::IDENTITY, NO_MOTION) {
        return Err(FeatureError::InvalidInput(tr!("feature-move-faces-still")));
    }
    compute(doc, visible, id, &spec.picks, kernel, &|s, faces| {
        let edit = FaceEdit {
            faces,
            change: FaceChange::Move(matrix),
        };
        edit_faces(s, &edit, &kernel.tolerance, cancel).map_err(kernel_error)
    })
}
