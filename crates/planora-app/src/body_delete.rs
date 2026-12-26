//! „Löschen“ für Körper (TP 9): Gelöscht wird der Schritt, der den Körper erzeugt hat. Eine von
//! mehreren Kopien eines Schritts nähme dabei die anderen mit; für sie entsteht stattdessen ein
//! Schritt „Körper entfernen“.

use planora_feature::{BodyRef, FeatureId, FeatureKind};

use crate::state::AppState;

/// Was „Löschen“ für gewählte Körper tut.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BodyDelete {
    /// Schritte, die gelöscht werden.
    pub steps: Vec<FeatureId>,
    /// Kopien, die nur entfernt werden.
    pub remove: Vec<BodyRef>,
}

/// Teilt die sichtbaren Körper `bodies` auf. Sind alle Kopien eines Schritts dabei, geht der
/// ganze Schritt.
pub(crate) fn split(state: &AppState, bodies: &[BodyRef]) -> BodyDelete {
    let doc = &state.document;
    let origins: Vec<BodyRef> = bodies.iter().map(|r| doc.naming_origin(*r)).collect();
    let mut out = BodyDelete::default();
    for (body, origin) in bodies.iter().zip(&origins) {
        let copies = match doc.feature(origin.feature).map(|f| &f.kind) {
            Some(FeatureKind::CopyBodies(c)) => c.items.len(),
            // Alle Körper des Schritts, soweit er sie gerade ergibt.
            Some(FeatureKind::Pattern(_) | FeatureKind::Mirror(_)) => (0..)
                .take_while(|index| {
                    let feature = origin.feature;
                    let index = *index;
                    doc.body(BodyRef { feature, index }).is_some()
                })
                .count()
                .max(1),
            _ => 1,
        };
        let all = copies == 1
            || (0..copies).all(|index| {
                origins.contains(&BodyRef {
                    feature: origin.feature,
                    index,
                })
            });
        if !all {
            out.remove.push(*body);
        } else if !out.steps.contains(&origin.feature) {
            out.steps.push(origin.feature);
        }
    }
    out
}
