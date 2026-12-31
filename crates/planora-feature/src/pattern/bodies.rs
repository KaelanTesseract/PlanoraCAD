//! Kopien von Körpern: Rechnung, Kennungen, Namen und Darstellung.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

use planora_drawing::parts::BodyKey;
use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, Solid, copy_role};
use planora_math::DMat4;

use super::faces::repeat_faces;
use super::features::repeat;
use super::layout::{MAX_COPIED_FACES, MIN_COPY_FACES};
use super::step::{CopyNames, PatternStep, PlacedObjects, middle_of};
use crate::combine::{PIECE_KEY_BIT, piece_key};
use crate::compute::{Computed, visible_body};
use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureStatus};

/// Nummer eines Exemplars für [`piece_key`]: fest je Lage, unabhängig von Anzahl und Abwahl.
pub(super) fn place_number(at: [i32; 2]) -> usize {
    let [i, j] = at.map(|n| n.rem_euclid(1 << 16) as usize);
    i << 16 | j
}

/// `solid`, bewegt. Kopie und Original sind gleichzeitig sichtbar, darum bekommt jede Fläche eine
/// eigene Marke: Herkunft ist der Schritt, die Rolle trägt die Kennung der Kopie und die alte
/// Herkunft ([`copy_role`]).
pub(super) fn placed_copy(
    solid: &Solid,
    matrix: &DMat4,
    id: FeatureId,
    key: BodyKey,
) -> Result<Solid, FeatureError> {
    let mut copy = solid
        .transformed(matrix)
        .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    let faces: Vec<_> = copy.faces.iter().map(|(f, _)| f).collect();
    for f in faces {
        if let Some(tag) = copy.faces[f].tag.as_mut() {
            tag.role = copy_role(&tag.role, key.index as usize, tag.origin);
            tag.origin = id.0;
        }
    }
    Ok(copy)
}

impl PatternStep {
    pub(crate) fn compute(
        &self,
        doc: &Document,
        kernel: &AnalyticKernel,
        id: FeatureId,
        visible: &[BodyRef],
        cancel: Option<&AtomicBool>,
    ) -> Result<Computed, FeatureError> {
        let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
        let tol = &kernel.tolerance;
        if let PlacedObjects::Features(set) = &self.objects {
            let places = self.feature_places(doc, kernel, &solids, set)?;
            return repeat(doc, kernel, id, set, &places, visible, cancel);
        }
        if let PlacedObjects::Faces(picks) = &self.objects {
            let places = self.face_places(doc, kernel, &solids, picks)?;
            return repeat_faces(doc, kernel, id, picks, &places, visible, cancel);
        }
        if let Some(source) = self.objects.construction() {
            return self.compute_construction(source, doc, &solids, tol);
        }
        let middle = || {
            let sources: Vec<&Solid> = self
                .objects
                .bodies()
                .iter()
                .filter_map(|r| doc.body(*r))
                .collect();
            middle_of(&sources, tol)
        };
        let mut motions = self.layout.motions(doc, &solids, tol, middle)?;
        motions.retain(|(at, _)| self.is_copy(at));
        let mut faces = 0;
        for r in self.objects.bodies() {
            faces += visible_body(doc, visible, *r)?
                .faces
                .len()
                .max(MIN_COPY_FACES);
        }
        if faces.saturating_mul(motions.len()) > MAX_COPIED_FACES {
            let count = motions.len() * self.objects.bodies().len();
            return Err(FeatureError::InvalidInput(tr!(
                "pattern-error-too-big",
                count = count.to_string()
            )));
        }
        let mut out = Computed::default();
        for r in self.objects.bodies() {
            let solid = visible_body(doc, visible, *r)?;
            let owner = doc.body_key(*r);
            for (at, matrix) in &motions {
                let key = piece_key(id, owner, place_number(*at), &out.piece_keys);
                out.bodies.push(placed_copy(solid, matrix, id, key)?);
                out.piece_keys.push(key);
            }
        }
        Ok(out)
    }
}

/// Die Namen der Kopien eines Schritts „Anordnung“ oder „Spiegeln“.
pub(crate) fn copy_names(kind: &FeatureKind) -> Option<&CopyNames> {
    match kind {
        FeatureKind::Pattern(p) => Some(&p.names),
        FeatureKind::Mirror(m) => Some(&m.names),
        _ => None,
    }
}

/// Körper des Schritts und die Schritte, die nur die Lage bestimmen (Achsen, Spiegelebene).
pub(crate) fn placed_parts(kind: &FeatureKind) -> Option<(&[BodyRef], Vec<FeatureId>)> {
    let mut place = Vec::new();
    match kind {
        FeatureKind::Pattern(p) => {
            place.extend(p.axis_dependencies());
            Some((p.objects.bodies(), place))
        }
        FeatureKind::Mirror(m) => {
            place.extend(m.plane_dependencies());
            Some((m.objects.bodies(), place))
        }
        _ => None,
    }
}

pub(crate) fn copy_names_mut(kind: &mut FeatureKind) -> Option<&mut CopyNames> {
    match kind {
        FeatureKind::Pattern(p) => Some(&mut p.names),
        FeatureKind::Mirror(m) => Some(&mut m.names),
        _ => None,
    }
}

impl Document {
    /// Name der Kopie `r` eines Schritts „Anordnung“ oder „Spiegeln“. `r.index` darf auch die
    /// Nummer der Kennung sein (Meldung über ein fehlendes Exemplar).
    pub(crate) fn placed_copy_name(&self, r: BodyRef) -> Option<&String> {
        let names = copy_names(&self.feature(r.feature)?.kind)?;
        names.get(&self.placed_copy_number(r)?)
    }

    pub(crate) fn placed_copy_number(&self, r: BodyRef) -> Option<u32> {
        let index = u32::try_from(r.index).ok()?;
        Some(if index & PIECE_KEY_BIT != 0 {
            index
        } else {
            self.body_key(r).index
        })
    }

    /// Das Original der Kopie `r` eines Schritts „Anordnung“ oder „Spiegeln“.
    pub(crate) fn placed_copy_source(&self, r: BodyRef) -> Option<BodyRef> {
        let f = self.feature(r.feature)?;
        let res = f.result.as_ref()?;
        if !res.piece_sources.is_empty() {
            let n = r.index.checked_sub(res.participants.len())?;
            return *res.piece_sources.get(n)?;
        }
        match &f.kind {
            FeatureKind::Pattern(p) => {
                let per_body = res.bodies.len() / p.objects.bodies().len().max(1);
                p.objects
                    .bodies()
                    .get(r.index.checked_div(per_body)?)
                    .copied()
            }
            FeatureKind::Mirror(m) => {
                let key = self.body_key(r);
                let pieces = res.piece_keys.len();
                m.objects.bodies().iter().copied().find(|o| {
                    let owner = self.body_key(*o);
                    (1..=pieces).any(|n| piece_key(f.id, owner, n, &[]) == key)
                })
            }
            _ => None,
        }
    }

    /// Woraus der Körper `r` eines Schritts „Anordnung“ oder „Spiegeln“ entstanden ist: das
    /// Original der Kopie, beim Verbinden der ersetzte Körper. Ohne Ergebnis nicht bekannt.
    pub(crate) fn placed_from(&self, r: BodyRef) -> Option<BodyRef> {
        let kept = self.feature(r.feature)?.result.as_ref()?.participants.len();
        if r.index < kept {
            self.consumed_by(r.feature).get(r.index).copied()
        } else {
            self.placed_copy_source(r)
        }
    }

    /// Gibt neuen Kopien nach dem Rechnen Namen, Material und Darstellungen ihrer Originale. Ein
    /// vorhandener Name bleibt; so ändert sich an alten Exemplaren nichts.
    pub(crate) fn name_placed_copies(&mut self) {
        self.name_construction_copies();
        let mut new: Vec<(BodyRef, BodyKey)> = Vec::new();
        for f in &self.features {
            let (Some(names), Some(res)) = (copy_names(&f.kind), &f.result) else {
                continue;
            };
            if f.status != FeatureStatus::Ok {
                continue;
            }
            let first = res.participants.len();
            for (n, key) in res.piece_keys.iter().enumerate() {
                if !names.contains_key(&key.index) {
                    let r = BodyRef {
                        feature: f.id,
                        index: first + n,
                    };
                    new.push((r, *key));
                }
            }
        }
        if new.is_empty() {
            return;
        }
        let mut taken = self.taken_body_names();
        let mut next: HashMap<String, u32> = HashMap::new();
        let mut looks = Vec::with_capacity(new.len());
        for (r, key) in new {
            let Some(source) = self.placed_copy_source(r) else {
                continue;
            };
            let base = self.body_display_name(source).unwrap_or_default();
            let n = next.entry(base.clone()).or_insert(1);
            let name = loop {
                let name = format!("{base} ({n})");
                *n += 1;
                if taken.insert(name.clone()) {
                    break name;
                }
            };
            looks.push((self.body_key(source), key, key.index as usize));
            if let Some(idx) = self.index_of(r.feature)
                && let Some(names) = copy_names_mut(&mut self.features[idx].kind)
            {
                names.insert(key.index, name);
            }
        }
        // Ohne Platz im Dokument bleiben die Kopien ohne eigenes Material.
        if self.check_copied_looks(looks.iter().map(|l| l.0)).is_ok() {
            self.take_looks(&looks);
        }
    }
}
