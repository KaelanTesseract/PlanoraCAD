//! Wohin ein Schritt „Anordnung“ oder „Spiegeln“ kopiert, für die Suche nach Gewindewänden: Zu jeder
//! Marke einer Kopie die Abbildung und der Ort des Originals.

use std::collections::HashMap;

use planora_math::DMat4;

use super::bodies::place_number;
use super::features::Compute;
use super::mirror::mirror_matrix;
use super::step::{PlacedObjects, middle_of};
use crate::combine::piece_key;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use crate::planes::resolve_plane_base;

/// Woher die Flächen der Kopien stammen.
#[derive(Clone)]
pub(crate) enum CopySource {
    /// Die Schritte sind an der Kopie neu gerechnet („Identisch“, „Angepasst“).
    Steps(Vec<FeatureId>),
    /// Flächen der Körper vor dem Schritt („Optimiert“, Flächen, Körper).
    Bodies { bodies: Vec<BodyRef>, whole: bool },
}

pub(crate) struct CopyPlace {
    pub(crate) matrix: DMat4,
    pub(crate) source: CopySource,
}

/// Die Lagen des Schritts `id`, nach der Zahl in der Marke ihrer Flächen; leer, wenn er keine Körper
/// kopiert oder sich seine Lagen nicht bestimmen lassen.
pub(crate) fn copy_places(doc: &Document, id: FeatureId) -> HashMap<usize, CopyPlace> {
    find(doc, id).unwrap_or_default()
}

fn find(doc: &Document, id: FeatureId) -> Option<HashMap<usize, CopyPlace>> {
    let idx = doc.index_of(id)?;
    let (kernel, tol) = (&doc.kernel, &doc.kernel.tolerance);
    let solids = doc.solids_before(idx);
    let objects = match &doc.features[idx].kind {
        FeatureKind::Pattern(p) => &p.objects,
        FeatureKind::Mirror(m) => &m.objects,
        _ => return None,
    };
    let places: Vec<(usize, DMat4)> = match &doc.features[idx].kind {
        FeatureKind::Pattern(p) => match objects {
            PlacedObjects::Features(set) => p.feature_places(doc, kernel, &solids, set).ok()?,
            PlacedObjects::Faces(picks) => p.face_places(doc, kernel, &solids, picks).ok()?,
            _ => {
                let own: Vec<_> = objects
                    .bodies()
                    .iter()
                    .filter_map(|r| doc.body(*r))
                    .collect();
                let motions = p.layout.motions(doc, &solids, tol, || middle_of(&own, tol));
                let copies = motions.ok()?.into_iter().filter(|(at, _)| p.is_copy(at));
                copies.map(|(at, m)| (place_number(at), m)).collect()
            }
        },
        FeatureKind::Mirror(m) => {
            let plane = resolve_plane_base(doc, &m.plane, &solids, tol).ok()?;
            vec![(super::mirror::FIRST_COPY, mirror_matrix(&plane))]
        }
        _ => return None,
    };
    let all = || CopySource::Bodies {
        bodies: doc.visible_at(idx),
        whole: false,
    };
    let source = match objects {
        PlacedObjects::Features(set) if set.compute != Compute::Optimized => {
            CopySource::Steps(set.steps.clone())
        }
        PlacedObjects::Features(_) | PlacedObjects::Faces(_) => all(),
        _ => {
            let mut out = HashMap::new();
            let mut taken = Vec::new();
            for r in objects.bodies() {
                for (place, matrix) in &places {
                    let key = piece_key(id, doc.body_key(*r), *place, &taken);
                    taken.push(key);
                    let place = CopyPlace {
                        matrix: *matrix,
                        source: CopySource::Bodies {
                            bodies: vec![*r],
                            whole: true,
                        },
                    };
                    out.insert(key.index as usize, place);
                }
            }
            return Some(out);
        }
    };
    let one = |(slot, matrix)| {
        let source = source.clone();
        (slot, CopyPlace { matrix, source })
    };
    Some(places.into_iter().map(one).collect())
}
