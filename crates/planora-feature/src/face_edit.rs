//! Schritte „Fläche versetzen“ und „Fläche ersetzen“ (Teilprojekt 13 Etappe 2, Entwurf §7).
//! Ergebnis i gehört zu Auswahl i. Zerfällt ein Körper, behält das größte Stück seinen Platz; die
//! übrigen stehen hinten und bekommen eine feste Kennung.

use crate::combine::piece_key;
use crate::compute::{Computed, visible_body};
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId};
use crate::planes::{PlaneBase, resolve_plane_base};
use crate::refs::{FaceRef, find_face};
use crate::shell::ordered;
use planora_i18n::tr;
use planora_kernel::face_ops::{
    FaceChange, FaceEdit, FaceOpError, ReplaceTarget, edit_faces, replace_faces, tangent_faces,
};
use planora_kernel::{AnalyticKernel, Face, Id, Solid};
use std::sync::atomic::AtomicBool;

/// So viele Körper und so viele Flächen je Körper nimmt ein Schritt höchstens auf.
pub const MAX_FACE_PICKS: usize = 1024;

/// Gewählte Flächen eines Körpers.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePick {
    pub body: BodyRef,
    pub faces: Vec<FaceRef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OffsetFacesSpec {
    pub picks: Vec<FacePick>,
    /// mm, positiv aus dem Körper heraus.
    pub distance: f64,
}

/// Womit die Flächen ersetzt werden.
#[derive(Clone, Debug, PartialEq)]
pub enum ReplaceWith {
    /// Unbegrenzte Ebene.
    Plane(PlaneBase),
    /// Fläche eines sichtbaren Körpers; das Ergebnis muss ganz auf ihr liegen.
    Face(FaceRef),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplaceFacesSpec {
    pub picks: Vec<FacePick>,
    pub tangent_chain: bool,
    pub target: ReplaceWith,
}

pub(crate) fn pick_bodies(picks: &[FacePick]) -> Vec<BodyRef> {
    picks.iter().map(|p| p.body).collect()
}

pub(crate) fn pick_dependencies(picks: &[FacePick]) -> Vec<FeatureId> {
    let mut out = Vec::new();
    for p in picks {
        out.push(p.body.feature);
        out.extend(p.faces.iter().map(|f| FeatureId(f.origin)));
    }
    out
}

pub(crate) fn check_picks(picks: &[FacePick]) -> Result<(), FeatureError> {
    let invalid = |m: String| Err(FeatureError::InvalidInput(m));
    if picks.is_empty() || picks.iter().any(|p| p.faces.is_empty()) {
        return invalid(tr!("feature-face-edit-no-face"));
    }
    if picks.len() > MAX_FACE_PICKS || picks.iter().any(|p| p.faces.len() > MAX_FACE_PICKS) {
        let max = MAX_FACE_PICKS.to_string();
        return invalid(tr!("feature-shell-too-many", max = max));
    }
    if (1..picks.len()).any(|i| picks[..i].iter().any(|p| p.body == picks[i].body)) {
        return invalid(tr!("feature-shell-body-twice"));
    }
    Ok(())
}

impl OffsetFacesSpec {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.picks)?;
        if self.distance == 0.0 {
            return Err(FeatureError::InvalidInput(tr!("kernel-face-op-distance")));
        }
        Ok(())
    }
}

impl ReplaceFacesSpec {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.picks)
    }

    pub(crate) fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = pick_dependencies(&self.picks);
        out.extend(self.target_dependencies());
        out
    }

    /// Schritte, von denen das Ziel abhängt.
    pub(crate) fn target_dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        match &self.target {
            ReplaceWith::Plane(b) => b.dependencies(&mut out),
            ReplaceWith::Face(f) => out.push(FeatureId(f.origin)),
        }
        out
    }
}

pub(crate) fn compute_offset(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    spec: &OffsetFacesSpec,
    kernel: &AnalyticKernel,
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    compute(doc, visible, id, &spec.picks, kernel, &|s, faces| {
        let edit = FaceEdit {
            faces,
            change: FaceChange::Offset(spec.distance),
        };
        edit_faces(s, &edit, &kernel.tolerance, cancel).map_err(kernel_error)
    })
}

pub(crate) fn compute_replace(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    spec: &ReplaceFacesSpec,
    kernel: &AnalyticKernel,
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let tol = &kernel.tolerance;
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let target = match &spec.target {
        ReplaceWith::Plane(b) => ReplaceTarget::Plane(resolve_plane_base(doc, b, &solids, tol)?),
        ReplaceWith::Face(r) => {
            let found = find_face(&solids, r, tol)?;
            ReplaceTarget::Face(solids[found.body], found.face)
        }
    };
    compute(doc, visible, id, &spec.picks, kernel, &|s, faces| {
        let mut all: Vec<Id<Face>> = Vec::new();
        for f in faces {
            let chain = if spec.tangent_chain {
                tangent_faces(s, f, tol)
            } else {
                vec![f]
            };
            all.extend(
                chain
                    .into_iter()
                    .filter(|g| !all.contains(g))
                    .collect::<Vec<_>>(),
            );
        }
        replace_faces(s, &all, target, tol, cancel).map_err(kernel_error)
    })
}

pub(crate) fn kernel_error(e: FaceOpError) -> FeatureError {
    match e {
        FaceOpError::Cancelled => FeatureError::Cancelled,
        e => FeatureError::Kernel(e.to_string()),
    }
}

/// Die Änderung der Flächen an einem Körper.
pub(crate) type Change<'a> = &'a dyn Fn(&Solid, Vec<Id<Face>>) -> Result<Vec<Solid>, FeatureError>;

pub(crate) fn compute(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    picks: &[FacePick],
    kernel: &AnalyticKernel,
    change: Change<'_>,
) -> Result<Computed, FeatureError> {
    let (computed, _) = rebuild(doc, id, picks, |i| {
        let pick = &picks[i];
        let s = visible_body(doc, visible, pick.body)?;
        let mut faces = Vec::with_capacity(pick.faces.len());
        for r in &pick.faces {
            let face = find_face(&[s], r, &kernel.tolerance)?.face;
            if !faces.contains(&face) {
                faces.push(face);
            }
        }
        change(s, faces)
    })?;
    Ok(computed)
}

/// Ordnet die neuen Körper (`change` liefert sie je Nummer der Auswahl) auf ihre Plätze; dazu je
/// Ergebniskörper die Nummer seiner Auswahl.
pub(crate) fn rebuild(
    doc: &Document,
    id: FeatureId,
    picks: &[FacePick],
    change: impl Fn(usize) -> Result<Vec<Solid>, FeatureError>,
) -> Result<(Computed, Vec<usize>), FeatureError> {
    let mut bodies = Vec::with_capacity(picks.len());
    let mut sources: Vec<usize> = (0..picks.len()).collect();
    let (mut extra, mut piece_keys) = (Vec::new(), Vec::new());
    for (i, pick) in picks.iter().enumerate() {
        let pieces = change(i)?;
        let owner = doc.body_key(pick.body);
        for (n, mut piece) in ordered(doc, pieces)?.into_iter().enumerate() {
            piece.assign_origin(id.0);
            if n == 0 {
                bodies.push(piece);
            } else {
                piece_keys.push(piece_key(id, owner, n, &piece_keys));
                extra.push(piece);
                sources.push(i);
            }
        }
    }
    bodies.extend(extra);
    let computed = Computed {
        bodies,
        participants: pick_bodies(picks),
        piece_keys,
        ..Computed::default()
    };
    Ok((computed, sources))
}
