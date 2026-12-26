//! Schritt „Spiegeln“ für Körper.

use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, Solid};
use planora_math::{DMat4, DVec3, Frame};

use super::bodies::placed_copy;
use super::step::{CopyNames, check_objects};
use crate::combine::{combine, piece_key};
use crate::compute::{Computed, visible_body};
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Participants};
use crate::model::{BodyRef, Document, FeatureId};
use crate::planes::{PlaneBase, resolve_plane_base};

/// Nummer der ersten Kopie eines Körpers für [`piece_key`].
const FIRST_COPY: usize = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct MirrorStep {
    pub objects: Vec<BodyRef>,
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
        check_objects(&self.objects)
    }

    pub(crate) fn plane_dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        self.plane.dependencies(&mut out);
        out
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out: Vec<_> = self.objects.iter().map(|b| b.feature).collect();
        self.plane.dependencies(&mut out);
        out
    }

    pub(crate) fn compute(
        &self,
        doc: &Document,
        kernel: &AnalyticKernel,
        id: FeatureId,
        visible: &[BodyRef],
    ) -> Result<Computed, FeatureError> {
        let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
        let plane = resolve_plane_base(doc, &self.plane, &solids, &kernel.tolerance)?;
        let matrix = mirror_matrix(&plane);
        let mut out = Computed::default();
        let mut copies = Vec::new();
        for r in &self.objects {
            let solid = visible_body(doc, visible, *r)?;
            let owner = doc.body_key(*r);
            let key = piece_key(id, owner, FIRST_COPY, &out.piece_keys);
            let copy = placed_copy(solid, &matrix, id, key)?;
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
                true,
            )?;
            if c.joined.is_none() {
                out.warning = Some(tr!("mirror-warning-not-joined"));
            }
            let kept = c.participants.len();
            out.participants.extend(c.participants);
            let mut bodies = c.bodies;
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
