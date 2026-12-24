//! „Verschieben“ nachträglich ändern (TP 9 E1, Messung O11): neue Körper und neue Bewegung an
//! derselben Stelle der Zeitleiste. Spätere Bezüge folgen dem Körper, nicht seinem Platz im Schritt.

use std::collections::HashMap;

use planora_i18n::tr;
use planora_math::DVec3;

use crate::error::FeatureError;
use crate::formulas::{Formulas, check_keys};
use crate::model::{BodyRef, CopySource, Document, FeatureId, FeatureKind};
use crate::placement::{BodyMove, Motion};
use crate::recompute::RecomputeReport;
use crate::selection_sets::SetItem;
use crate::spun_profile::SpunSelection;
use crate::timeline::body_refs_mut;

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

/// Wohin spätere Bezüge gehen, wenn der Schritt `id` statt `old` die Körper `new` bewegt: Ein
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
    /// Die Art, die der Schritt `id` („Verschieben“, alt oder neu) nach
    /// [`Document::edit_move`] mit `new` hätte.
    pub fn edited_move_kind(
        &self,
        id: FeatureId,
        new: BodyMove,
    ) -> Result<FeatureKind, FeatureError> {
        let f = self.feature(id).ok_or(FeatureError::UnknownFeature)?;
        match &f.kind {
            old @ (FeatureKind::Move { .. } | FeatureKind::MoveBodies(_)) => {
                Ok(edited_kind(old, new))
            }
            _ => Err(FeatureError::InvalidInput(tr!("feature-kind-fixed"))),
        }
    }

    /// Ändert den Schritt „Verschieben“ `id` (alt oder neu) auf `new` und rechnet neu; Kennung,
    /// Name und Stelle bleiben. `formulas` ersetzt die Formeln des Schritts. `repicked` sind die
    /// ausdrücklich neu gewählten Körper (wie bei [`Document::update_with_formulas_repicked`]).
    ///
    /// Spätere Bezüge folgen dem Körper: Körperbezüge der Schritte samt gemerkter Kennung,
    /// Drehprofile ganzer Körper und Auswahlsätze. Namen, Darstellungen und Sichtbarkeit hängen an
    /// der Kennung des Körpers und Flächenbezüge an ihrer Marke; beide ändert ein Verschieben nicht.
    /// Bei einem Fehler bleibt das Dokument unverändert.
    pub fn edit_move(
        &mut self,
        id: FeatureId,
        new: BodyMove,
        formulas: Formulas,
        repicked: &[BodyRef],
    ) -> Result<RecomputeReport, FeatureError> {
        let idx = self.index_of(id).ok_or(FeatureError::UnknownFeature)?;
        let bodies = new.bodies.clone();
        let kind = self.edited_move_kind(id, new)?;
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
