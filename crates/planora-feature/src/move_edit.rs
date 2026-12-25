//! „Verschieben“ (TP 9 E1, Messung O11) und „Maßstab“ (O22) nachträglich ändern: neue Körper und
//! neue Werte an derselben Stelle der Zeitleiste. Spätere Bezüge folgen dem Körper, nicht seinem
//! Platz im Schritt.

use std::collections::HashMap;

use planora_i18n::tr;
use planora_math::DVec3;

use crate::body_scale::BodyScale;
use crate::error::FeatureError;
use crate::formulas::{Formulas, check_keys};
use crate::model::{BodyRef, CopySource, Document, FeatureId, FeatureKind};
use crate::placement::{BodyMove, Motion};
use crate::recompute::RecomputeReport;
use crate::selection_sets::SetItem;
use crate::spun_profile::SpunSelection;
use crate::timeline::body_refs_mut;

/// Neuer Inhalt eines Schritts, der Körper an ihrer Stelle ändert.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyStep {
    /// „Verschieben“, auch „Ausrichten“.
    Move(Box<BodyMove>),
    /// „Maßstab“.
    Scale(BodyScale),
}

impl From<BodyMove> for BodyStep {
    fn from(new: BodyMove) -> BodyStep {
        BodyStep::Move(Box::new(new))
    }
}

impl From<BodyScale> for BodyStep {
    fn from(new: BodyScale) -> BodyStep {
        BodyStep::Scale(new)
    }
}

impl BodyStep {
    /// Die Körper des Schritts in ihrer Reihenfolge.
    pub fn bodies(&self) -> &[BodyRef] {
        match self {
            BodyStep::Move(m) => &m.bodies,
            BodyStep::Scale(s) => &s.bodies,
        }
    }
}

/// Eine Drehung zählt als keine, wenn ihr Vektoranteil höchstens so lang ist (Rundung).
const NO_TURN: f64 = 1e-12;

/// Strecke entlang X, Y, Z, wenn sich `motion` ganz so schreiben lässt (kein Bezug, keine Drehung).
fn plain_delta(motion: &Motion) -> Option<DVec3> {
    match motion {
        Motion::Translate { delta, .. } => Some(*delta),
        Motion::Free {
            rotation,
            translation,
        } if rotation.is_finite() && rotation.normalize().xyz().length() <= NO_TURN => {
            Some(*translation)
        }
        _ => None,
    }
}

/// Art des Schritts nach der Änderung: Ein alter Schritt `Move` bleibt einer, solange er das
/// Ergebnis schreiben kann (ein Körper, nur X, Y, Z); so ändert sich seine Datei nicht.
fn edited_kind(old: &FeatureKind, new: BodyMove) -> FeatureKind {
    if let (FeatureKind::Move { .. }, [body], Some(delta)) =
        (old, new.bodies.as_slice(), plain_delta(&new.motion))
    {
        return FeatureKind::Move { body: *body, delta };
    }
    FeatureKind::MoveBodies(new)
}

/// Wohin spätere Bezüge gehen, wenn der Schritt `id` statt `old` die Körper `new` ändert: Ein
/// Ergebnis geht mit seinem Körper auf dessen neuen Platz oder, bei einem abgewählten Körper, auf
/// dessen Stand vor dem Schritt; ein neu gewählter Körper geht auf sein Ergebnis.
fn moved_refs(id: FeatureId, old: &[BodyRef], new: &[BodyRef]) -> HashMap<BodyRef, BodyRef> {
    let result = |index| BodyRef { feature: id, index };
    let mut map = HashMap::new();
    for (index, body) in old.iter().enumerate() {
        let to = new.iter().position(|b| b == body).map_or(*body, result);
        map.insert(result(index), to);
    }
    for (index, body) in new.iter().enumerate() {
        if !old.contains(body) {
            map.insert(*body, result(index));
        }
    }
    map.retain(|from, to| from != to);
    map
}

impl Document {
    /// Die Art, die der Schritt `id` („Verschieben“, alt oder neu, bzw. „Maßstab“) nach
    /// [`Document::edit_body_step`] mit `new` hätte.
    pub fn edited_body_kind(
        &self,
        id: FeatureId,
        new: BodyStep,
    ) -> Result<FeatureKind, FeatureError> {
        let f = self.feature(id).ok_or(FeatureError::UnknownFeature)?;
        match (&f.kind, new) {
            (old @ (FeatureKind::Move { .. } | FeatureKind::MoveBodies(_)), BodyStep::Move(m)) => {
                Ok(edited_kind(old, *m))
            }
            (FeatureKind::ScaleBodies(_), BodyStep::Scale(s)) => Ok(FeatureKind::ScaleBodies(s)),
            _ => Err(FeatureError::InvalidInput(tr!("feature-kind-fixed"))),
        }
    }

    /// [`Document::edit_body_step`] für „Verschieben“.
    pub fn edit_move(
        &mut self,
        id: FeatureId,
        new: BodyMove,
        formulas: Formulas,
        repicked: &[BodyRef],
    ) -> Result<RecomputeReport, FeatureError> {
        self.edit_body_step(id, new.into(), formulas, repicked)
    }

    /// Ändert den Schritt „Verschieben“ (alt oder neu) bzw. „Maßstab“ `id` auf `new` und rechnet
    /// neu; Kennung, Name und Stelle bleiben. `formulas` ersetzt die Formeln des Schritts.
    /// `repicked` sind die ausdrücklich neu gewählten Körper (wie bei
    /// [`Document::update_with_formulas_repicked`]).
    ///
    /// Spätere Bezüge folgen dem Körper: Körperbezüge der Schritte samt gemerkter Kennung,
    /// Drehprofile ganzer Körper und Auswahlsätze. Namen, Darstellungen und Sichtbarkeit hängen an
    /// der Kennung des Körpers und Flächenbezüge an ihrer Marke; beide ändert ein solcher Schritt
    /// nicht. Bei einem Fehler bleibt das Dokument unverändert.
    pub fn edit_body_step(
        &mut self,
        id: FeatureId,
        new: BodyStep,
        formulas: Formulas,
        repicked: &[BodyRef],
    ) -> Result<RecomputeReport, FeatureError> {
        let idx = self.index_of(id).ok_or(FeatureError::UnknownFeature)?;
        let bodies = new.bodies().to_vec();
        let kind = self.edited_body_kind(id, new)?;
        self.check_references(&kind, idx)?;
        check_keys(&kind, &formulas)?;
        // Wie in `commit_update`, aber bevor sich ein späterer Bezug ändert.
        Document::check_new_broken(
            Some(id),
            &self.features[idx].name,
            &kind,
            &formulas,
            &self.param_scope(),
            &self.broken_set(None),
        )?;
        let old = self.features[idx].kind.consumed_bodies();
        self.follow_moved_refs(idx, &moved_refs(id, &old, &bodies));
        self.commit_update(idx, kind, formulas, repicked)
    }

    /// Schreibt hinter `idx` und in den Auswahlsätzen jeden Körperbezug nach `map` um.
    fn follow_moved_refs(&mut self, idx: usize, map: &HashMap<BodyRef, BodyRef>) {
        let follow = |r: &mut BodyRef| match map.get(r) {
            Some(to) => {
                *r = *to;
                true
            }
            None => false,
        };
        for at in idx + 1..self.features.len() {
            let f = &mut self.features[at];
            let mut hit = false;
            for r in body_refs_mut(&mut f.kind) {
                hit |= follow(r);
            }
            // Die gemerkte Kennung gehört zum Bezug und geht mit.
            for (r, _) in &mut f.body_keys {
                follow(r);
            }
            if let FeatureKind::Sketch(s) = &mut f.kind {
                for copy in &mut s.copies {
                    if let CopySource::SpunProfile(spec) = &mut copy.source
                        && let SpunSelection::Bodies(bodies) = &mut spec.selection
                    {
                        for r in bodies {
                            hit |= follow(r);
                        }
                    }
                }
            }
            if hit {
                let version = self.bump();
                self.features[at].version = version;
            }
        }
        for set in &mut self.selection_sets.sets {
            for item in &mut set.items {
                if let SetItem::Body(r) = item {
                    follow(r);
                }
            }
        }
    }
}
