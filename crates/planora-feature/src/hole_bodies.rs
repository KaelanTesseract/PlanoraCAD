//! Körper der Bohrung (TP 11): Vorgabe der beteiligten Körper und das Abziehen der Werkzeuge mit
//! der Warnung bei fehlenden Bohrungen.

use planora_i18n::tr;
use planora_kernel::AnalyticKernel;

use crate::combine::{Refused, combine_with, extrude_touched_bodies};
use crate::compute::Computed;
use crate::error::FeatureError;
use crate::extrude_options::{BodyOp, Participants};
use crate::hole::HoleFeature;
use crate::hole_build::{drills, hole_face, tools_of_drills};
use crate::hole_thread;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};
use crate::modeled_thread::thread_holes;
use std::sync::atomic::AtomicBool;

/// Sichtbare getroffene Körper; `Auto`, wenn kein ausgeblendeter mitgetroffen wird, sonst feste
/// Liste. Gerechnet an der Stelle vor `before` (beim Bearbeiten die Bohrung selbst), ohne am
/// Marker; die Beteiligten in `h` zählen nicht. Lässt sich die Bohrung nicht rechnen, `Auto`.
pub fn default_participants(
    doc: &Document,
    h: &HoleFeature,
    before: Option<FeatureId>,
) -> Participants {
    let probe = HoleFeature {
        participants: Participants::Auto,
        ..h.clone()
    };
    let kind = FeatureKind::Hole(Box::new(probe));
    let touched = extrude_touched_bodies(doc, &kind, before).unwrap_or_default();
    let list: Vec<(BodyRef, bool)> = touched
        .into_iter()
        .map(|r| (r, doc.body_on_view(r)))
        .collect();
    checked_participants(doc, &list)
}

/// Die Beteiligten einer neuen Bohrung zur Liste der getroffenen Körper mit ihren Häkchen: `Auto`,
/// wenn alle angehakt und zu sehen sind, sonst die angehakten als feste Liste.
pub fn checked_participants(doc: &Document, list: &[(BodyRef, bool)]) -> Participants {
    if list.iter().all(|(r, on)| *on && doc.body_on_view(*r)) {
        return Participants::Auto;
    }
    let checked = list.iter().filter(|(_, on)| *on);
    Participants::Fixed(checked.map(|(r, _)| *r).collect())
}

/// Die Körper, die die berechnete Bohrung `id` mit `Participants::Auto` trifft, wie
/// [`extrude_touched_bodies`], aber aus dem Ergebnis gelesen statt noch einmal geschnitten. `None`,
/// wenn es das nicht hergibt: feste Liste, nicht berechnet, oder eine Warnung (dann kann ein Körper
/// getroffen, aber nicht geschnitten sein).
pub fn hole_touched(doc: &Document, id: FeatureId) -> Option<Vec<BodyRef>> {
    let f = doc.feature(id)?;
    let FeatureKind::Hole(h) = &f.kind else {
        return None;
    };
    if h.participants != Participants::Auto
        || f.status != FeatureStatus::Ok
        || f.result.is_none()
        || f.warning().is_some()
    {
        return None;
    }
    let consumed = doc.consumed_by(id);
    let mut touched = doc.visible_at(doc.index_of(id)?);
    touched.retain(|r| consumed.contains(r));
    Some(touched)
}

impl Document {
    /// Ist der Körper in der Ansicht zu sehen? Die Isolierung geht den Augen vor, wie in der
    /// Oberfläche ([`Document::body_shown`] kennt nur die Augen).
    pub fn body_on_view(&self, r: BodyRef) -> bool {
        if let Some(iso) = &self.visibility().isolation {
            let key = self.body_key(r);
            if iso.isolated.contains(&key) {
                return true;
            }
            if iso.hidden_bodies.contains(&key) {
                return false;
            }
        }
        self.body_shown(r)
    }
}

/// Zieht die Bohrungen von den Beteiligten ab; `visible` sind die Körper vor dem Feature `id`.
/// Eine Bohrung, die wegen eines gelöschten Punkts oder eines gescheiterten Schnitts ganz oder an
/// einem Körper fehlt, ist eine Warnung, solange überhaupt etwas geschnitten wird. Ebenso ein
/// modelliertes Gewinde, das sich nicht einsetzen lässt ([`thread_holes`]).
pub(crate) fn compute(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    h: &HoleFeature,
    visible: &[BodyRef],
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let drills = drills(doc, kernel, h, visible)?;
    let mut combined = combine_with(
        doc,
        kernel,
        id,
        BodyOp::Cut,
        tools_of_drills(doc, kernel, id, &drills)?,
        &h.participants,
        visible,
        crate::combine::Seams::Kept,
        Refused::Skip,
    )?;
    // Schneidet diese Bohrung einen Körper?
    let cuts = |key| {
        let mut bodies = combined.bodies.iter();
        bodies.any(|s| hole_face(s, id, key, None).is_some())
    };
    if let Some(first) = combined.tangent_tools.first()
        && combined.absorbed.is_empty()
        && !drills.all.iter().any(|d| cuts(d.key))
    {
        let cause = match &first.cause {
            FeatureError::Kernel(text) => text.clone(),
            other => other.to_string(),
        };
        return Err(FeatureError::InvalidInput(tr!(
            "hole-error-not-cut",
            cause = cause
        )));
    }
    hole_thread::check(doc, id, h, &drills, &combined.bodies)?;

    // Nicht geschnitten: an einem von mehreren Körpern oder ganz.
    let failed = drills
        .all
        .iter()
        .enumerate()
        .filter(|(i, _)| combined.tangent_tools.iter().any(|u| u.tool == *i));
    let (partial, whole): (Vec<_>, Vec<_>) = failed.partition(|(_, d)| cuts(d.key));
    let (partial, missing) = (partial.len(), drills.lost.missing + whole.len());
    let unthreaded = thread_holes(doc, id, h, &drills, &mut combined.bodies, cancel)?;
    let warnings: Vec<String> = [
        (missing > 0).then(|| tr!("hole-warning-missing", n = missing)),
        (drills.lost.kept > 0).then(|| tr!("hole-warning-kept", n = drills.lost.kept)),
        (partial > 0).then(|| tr!("hole-warning-partial", n = partial)),
        combined.warning,
    ]
    .into_iter()
    .flatten()
    .chain(unthreaded)
    .collect();
    Ok(Computed {
        bodies: combined.bodies,
        warning: (!warnings.is_empty()).then(|| warnings.join("; ")),
        participants: combined.participants,
        absorbed: combined.absorbed,
        joined: combined.joined,
        piece_keys: combined.piece_keys,
        ..Computed::default()
    })
}
