//! Schritt „Spiegeln“ für Körper.

use std::sync::atomic::AtomicBool;

use planora_i18n::tr;
use planora_kernel::face_ops::upright;
use planora_kernel::{AnalyticKernel, Solid, merge_split_faces_at};
use planora_math::{DMat4, DVec3, Frame};

use super::bodies::placed_copy;
use super::construct::mirror_construction;
use super::faces::repeat_faces;
use super::features::repeat;
use super::step::{CopyNames, PlacedObjects};
use crate::combine::{combine, piece_key};
use crate::compute::{Computed, visible_body};
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Participants};
use crate::model::{BodyRef, Document, FeatureId};
use crate::planes::{PlaneBase, resolve_plane_base};

/// Nummer der ersten Kopie eines Körpers für [`piece_key`].
pub(super) const FIRST_COPY: usize = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct MirrorStep {
    pub objects: PlacedObjects,
    pub plane: PlaneBase,
    /// „Verbinden“: Jede Kopie wird mit ihrem Original vereinigt, das Ergebnis ist das Original.
    pub join: bool,
    pub names: CopyNames,
}

/// Spiegelung an der xy-Ebene von `plane`.
pub fn mirror_matrix(plane: &Frame) -> DMat4 {
    let n = plane.z.normalize();
    let column = |e: DVec3| (e - n * (2.0 * n.dot(e))).extend(0.0);
    let shift = n * (2.0 * n.dot(plane.origin));
    DMat4::from_cols(
        column(DVec3::X),
        column(DVec3::Y),
        column(DVec3::Z),
        shift.extend(1.0),
    )
}

impl MirrorStep {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        if self.join && !matches!(self.objects, PlacedObjects::Bodies(_)) {
            return Err(FeatureError::InvalidInput(tr!("mirror-error-join")));
        }
        self.objects.check()
    }

    pub(crate) fn plane_dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.objects.sources(&mut out);
        self.plane.dependencies(&mut out);
        out
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.objects.dependencies(&mut out);
        self.plane.dependencies(&mut out);
        out
    }

    pub(crate) fn compute(
        &self,
        doc: &Document,
        kernel: &AnalyticKernel,
        id: FeatureId,
        visible: &[BodyRef],
        cancel: Option<&AtomicBool>,
    ) -> Result<Computed, FeatureError> {
        let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
        let plane = resolve_plane_base(doc, &self.plane, &solids, &kernel.tolerance)?;
        let matrix = mirror_matrix(&plane);
        let places = [(FIRST_COPY, matrix)];
        match &self.objects {
            PlacedObjects::Features(set) => {
                return repeat(doc, kernel, id, set, &places, visible, cancel);
            }
            PlacedObjects::Faces(picks) => {
                return repeat_faces(doc, kernel, id, picks, &places, visible, cancel);
            }
            _ => {}
        }
        if let Some(source) = self.objects.construction() {
            return mirror_construction(source, &plane, matrix, doc, &kernel.tolerance);
        }
        let mut out = Computed::default();
        let mut copies = Vec::new();
        for r in self.objects.bodies() {
            let solid = visible_body(doc, visible, *r)?;
            let owner = doc.body_key(*r);
            let key = piece_key(id, owner, FIRST_COPY, &out.piece_keys);
            let mut copy = placed_copy(solid, &matrix, id, key)?;
            let faces: Vec<_> = copy.faces.iter().map(|(f, _)| f).collect();
            for f in faces {
                upright(&mut copy.faces[f]);
            }
            if !self.join {
                out.piece_keys.push(key);
                copies.push(copy);
                continue;
            }
            let own = Participants::Fixed(vec![*r]);
            let c = combine(
                doc,
                kernel,
                id,
                BodyOp::Join,
                vec![copy],
                &own,
                visible,
                crate::combine::Seams::Kept,
            )?;
            let kept = c.participants.len();
            out.participants.extend(c.participants);
            let mut bodies = c.bodies;
            match c.joined {
                Some(i) => {
                    let whole = merge_split_faces_at(&bodies[i], &kernel.tolerance, Some(id.0));
                    if let Some(whole) = whole {
                        bodies[i] = whole;
                    }
                }
                None => out.warning = Some(tr!("mirror-warning-not-joined")),
            }
            for (n, piece) in bodies.split_off(kept).into_iter().enumerate() {
                let key = piece_key(id, owner, FIRST_COPY + n, &out.piece_keys);
                out.piece_keys.push(key);
                copies.push(piece);
            }
            out.bodies.extend(bodies);
        }
        out.bodies.extend(copies);
        Ok(out)
    }
}
