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
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};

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
    let count = touched.len();
    let shown: Vec<BodyRef> = touched.into_iter().filter(|r| on_view(doc, *r)).collect();
    if shown.len() == count {
        Participants::Auto
    } else {
        Participants::Fixed(shown)
    }
}

/// Ist der Körper in der Ansicht zu sehen? Die Isolierung geht den Augen vor, wie in der
/// Oberfläche ([`Document::body_shown`] kennt nur die Augen).
fn on_view(doc: &Document, r: BodyRef) -> bool {
    if let Some(iso) = &doc.visibility().isolation {
        let key = doc.body_key(r);
        if iso.isolated.contains(&key) {
            return true;
        }
        if iso.hidden_bodies.contains(&key) {
            return false;
        }
    }
    doc.body_shown(r)
}

/// Zieht die Bohrungen von den Beteiligten ab; `visible` sind die Körper vor dem Feature `id`.
/// Eine Bohrung, die wegen eines gelöschten Punkts oder eines gescheiterten Schnitts ganz oder an
/// einem Körper fehlt, ist eine Warnung, solange überhaupt etwas geschnitten wird.
pub(crate) fn compute(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Computed, FeatureError> {
    let drills = drills(doc, kernel, h, visible)?;
    let combined = combine_with(
        doc,
        kernel,
        id,
        BodyOp::Cut,
        tools_of_drills(doc, kernel, id, &drills)?,
        &h.participants,
        visible,
        false,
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
    let (partial, missing) = (partial.len(), drills.missing + whole.len());
    let warnings: Vec<String> = [
        (missing > 0).then(|| tr!("hole-warning-missing", n = missing)),
        (partial > 0).then(|| tr!("hole-warning-partial", n = partial)),
        combined.warning,
    ]
    .into_iter()
    .flatten()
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
