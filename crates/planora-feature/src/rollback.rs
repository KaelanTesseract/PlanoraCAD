//! Rückrollstellen je Körper (Verlaufsleiste): Körperspitzen, Ketten und die Stellen, die einen
//! Schritt samt allem, was von ihm abhängt, zurücksetzen. Der globale Marker bleibt daneben
//! unverändert; aktiv ist ein Schritt nur vor dem Marker und außerhalb jeder Rückrollstelle.

use crate::error::FeatureError;
use crate::model::{Document, FeatureId, FeatureKind};
use crate::recompute::RecomputeReport;
use planora_i18n::tr;
use std::collections::HashSet;

/// Erzeugt die Art einen Körper (Skizzen und Konstruktionsebenen nicht)?
fn produces_body(kind: &FeatureKind) -> bool {
    // Leinwände (Skizzen 9) sind nur Zeichenhilfe und erzeugen keinen Körper; ein Plug-in-Körper
    // aus einem Netz ebenso wenig (kein Kernel-Körper).
    match kind {
        FeatureKind::PluginBody(b) => {
            !matches!(b.recipe, crate::plugin_bodies::PluginRecipe::Mesh { .. })
        }
        _ => !matches!(
            kind,
            FeatureKind::Sketch(_) | FeatureKind::Plane(_) | FeatureKind::Canvas(_)
        ),
    }
}

impl Document {
    /// Schritte, die einen Körper erzeugen und von keinem späteren Schritt verbraucht werden
    /// (Vereinigen, Verschieben, Verrunden), in Listenordnung. Hängt nur von den Arten ab, nicht
    /// vom Status: Ein zurückgesetzter Körper behält seine Spitze.
    pub fn body_tips(&self) -> Vec<FeatureId> {
        let consumed: HashSet<FeatureId> = self
            .features
            .iter()
            .flat_map(|f| f.kind.consumed_bodies())
            .map(|r| r.feature)
            .collect();
        self.features
            .iter()
            .filter(|f| produces_body(&f.kind) && !consumed.contains(&f.id))
            .map(|f| f.id)
            .collect()
    }

    /// `tip` und alles, wovon er (auch über Umwege) abhängt, in Listenordnung; Skizzen
    /// eingeschlossen. Schwache Bezüge zählen mit, soweit die Quelle existiert und vor dem
    /// Feature steht ([`Document::present_weak_dependencies`]). Für ein unbekanntes Feature eine
    /// leere Liste.
    pub fn chain(&self, tip: FeatureId) -> Vec<FeatureId> {
        let Some(end) = self.index_of(tip) else {
            return Vec::new();
        };
        let pos = self.position_map();
        // Verweise zeigen nur nach vorn: ein Durchlauf rückwärts reicht.
        let mut needed: HashSet<FeatureId> = HashSet::from([tip]);
        for (idx, f) in self.features[..=end].iter().enumerate().rev() {
            if needed.contains(&f.id) {
                needed.extend(f.kind.dependencies());
                needed.extend(weak_before(&f.kind, idx, &pos));
            }
        }
        self.features[..=end]
            .iter()
            .filter(|f| needed.contains(&f.id))
            .map(|f| f.id)
            .collect()
    }

    /// Die aktuellen Rückrollstellen in Listenordnung.
    pub fn rollbacks(&self) -> &[FeatureId] {
        &self.rollbacks
    }

    /// Die Rückrollstelle in der Kette von `tip` (höchstens eine, siehe
    /// [`Document::set_rollback`]); liegen mehrere darin (Kette eines Vereinigens mit Stellen in
    /// beiden Eingangsketten), die vorderste.
    pub fn rollback_in_chain(&self, tip: FeatureId) -> Option<FeatureId> {
        let chain = self.chain(tip);
        self.rollbacks.iter().copied().find(|r| chain.contains(r))
    }

    /// Setzt die Rückrollstelle der Kette von `tip` auf `step` und berechnet neu. `step` muss
    /// in [`Document::chain`] von `tip` liegen, sonst [`FeatureError::InvalidInput`]; ein
    /// unbekannter `tip` ergibt [`FeatureError::UnknownFeature`]. Bei einem Fehler bleibt das
    /// Dokument unverändert.
    ///
    /// Die Stelle ersetzt nur die mit `step` vergleichbaren Stellen: die in der Kette von `step`
    /// (sie würden `step` selbst zurücksetzen) und die hinter `step` (abhängige Schritte sind
    /// ohnehin zurückgesetzt und haben keine eigene Stelle). Stellen in anderen Eingangsketten
    /// bleiben: Nach einem Vereinigen U(A, B) lässt `set_rollback(U, schritt_von_A)` die Stelle
    /// in der Kette von B stehen.
    pub fn set_rollback(&mut self, tip: FeatureId, step: FeatureId) -> Result<(), FeatureError> {
        self.set_rollback_with_report(tip, step).map(|_| ())
    }

    /// Wie [`Document::set_rollback`], liefert den Bericht der Neuberechnung.
    pub fn set_rollback_with_report(
        &mut self,
        tip: FeatureId,
        step: FeatureId,
    ) -> Result<RecomputeReport, FeatureError> {
        self.index_of(tip).ok_or(FeatureError::UnknownFeature)?;
        let chain = self.chain(tip);
        if !chain.contains(&step) {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-step-not-in-history"
            )));
        }
        let before = self.chain(step);
        let behind = self.dependents(step);
        let mut next: Vec<FeatureId> = self
            .rollbacks
            .iter()
            .copied()
            .filter(|r| !before.contains(r) && !behind.contains(r))
            .collect();
        next.push(step);
        self.replace_rollbacks(next);
        Ok(self.recompute())
    }

    /// Entfernt die Rückrollstelle(n) in der Kette von `tip` und berechnet neu;
    /// [`FeatureError::UnknownFeature`] bei unbekanntem `tip`.
    pub fn clear_rollbacks(&mut self, tip: FeatureId) -> Result<(), FeatureError> {
        self.clear_rollbacks_with_report(tip).map(|_| ())
    }

    /// Wie [`Document::clear_rollbacks`], liefert den Bericht der Neuberechnung (unveränderte
    /// Schritte kommen aus dem Zwischenspeicher).
    pub fn clear_rollbacks_with_report(
        &mut self,
        tip: FeatureId,
    ) -> Result<RecomputeReport, FeatureError> {
        self.index_of(tip).ok_or(FeatureError::UnknownFeature)?;
        let chain = self.chain(tip);
        let next = self
            .rollbacks
            .iter()
            .copied()
            .filter(|r| !chain.contains(r))
            .collect();
        self.replace_rollbacks(next);
        Ok(self.recompute())
    }

    /// Entfernt alle Rückrollstellen und berechnet neu.
    pub fn clear_all_rollbacks(&mut self) {
        self.replace_rollbacks(Vec::new());
        self.recompute();
    }

    /// Ist das Feature aktiv: vor dem globalen Marker und weder selbst eine Rückrollstelle noch
    /// von einer abhängig? Für ein unbekanntes Feature `false`.
    pub fn is_active(&self, id: FeatureId) -> bool {
        self.index_of(id)
            .is_some_and(|idx| idx < self.marker && !self.rolled_back().contains(&id))
    }

    /// Alle von einer Rückrollstelle erfassten Features: die Stellen selbst und alles, was von
    /// ihnen abhängt (Verweise zeigen nur nach vorn, ein Durchlauf reicht). Schwache Bezüge
    /// zählen mit, soweit die Quelle vor dem Feature steht.
    pub(crate) fn rolled_back(&self) -> HashSet<FeatureId> {
        self.rolled_back_from(&self.rollbacks)
    }

    /// Wie [`rolled_back`](Self::rolled_back) für beliebige Stellen `stellen` (etwa eine einzelne
    /// Rückrollstelle in der Verlaufsleiste): die Stellen selbst und alles, was von ihnen abhängt,
    /// harte Bezüge und schwache, soweit die Quelle vor dem Feature steht (Skizzen 11a Task 17);
    /// eine vor ihre Quelle geschobene Skizze ist nicht erfasst. Eine gemeinsame Rechnung für
    /// Dokument und Verlaufsleiste (Folgepunkt M-9).
    pub fn rolled_back_from(&self, stellen: &[FeatureId]) -> HashSet<FeatureId> {
        let mut found: HashSet<FeatureId> = stellen.iter().copied().collect();
        if found.is_empty() {
            return found;
        }
        let pos = self.position_map();
        for (idx, f) in self.features.iter().enumerate() {
            if !found.contains(&f.id)
                && (f.kind.dependencies().iter().any(|d| found.contains(d))
                    || weak_before(&f.kind, idx, &pos).any(|d| found.contains(&d)))
            {
                found.insert(f.id);
            }
        }
        found
    }

    /// Die schwachen Bezüge ([`FeatureKind::weak_dependencies`]) des Features an `idx`, deren
    /// Quelle existiert und vor `idx` steht; aufsteigend sortiert. Für eine Stelle außerhalb der
    /// Liste leer.
    pub fn present_weak_dependencies(&self, idx: usize) -> Vec<FeatureId> {
        let Some(f) = self.features.get(idx) else {
            return Vec::new();
        };
        f.kind
            .weak_dependencies()
            .into_iter()
            .filter(|id| self.index_of(*id).is_some_and(|i| i < idx))
            .collect()
    }

    /// Stelle jedes Features in der Liste (einmal gebaut, statt `index_of` in Schleifen).
    fn position_map(&self) -> std::collections::HashMap<FeatureId, usize> {
        self.features
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, i))
            .collect()
    }

    /// Übernimmt die Stellen in Listenordnung; zählt eine Änderung, wenn sie sich ändern.
    fn replace_rollbacks(&mut self, mut next: Vec<FeatureId>) {
        next.sort_by_key(|r| self.index_of(*r));
        next.dedup();
        if next != self.rollbacks {
            self.rollbacks = next;
            self.edits += 1;
        }
    }

    /// Prüft die Stellen aus einem Bild (Laden, Rückgängig) streng, statt sie wie
    /// [`Document::prune_rollbacks`] still zu bereinigen: jede Stelle ein vorhandenes Feature,
    /// keine doppelt, keine in der Kette einer anderen (das schließt „hinter einer anderen“ ein).
    /// Liefert die Stellen in Listenordnung. Braucht die schon übernommenen Features.
    pub(crate) fn checked_rollbacks(
        &self,
        given: &[FeatureId],
    ) -> Result<Vec<FeatureId>, FeatureError> {
        let bad = |m: String| FeatureError::InvalidInput(m);
        let position = self.position_map();
        let mut seen: HashSet<FeatureId> = HashSet::with_capacity(given.len());
        let mut out = Vec::with_capacity(given.len());
        for r in given {
            if !position.contains_key(r) {
                return Err(bad(tr!("feature-rollback-unknown", id = r.0.to_string())));
            }
            if !seen.insert(*r) {
                return Err(bad(tr!("feature-rollback-twice", id = r.0.to_string())));
            }
            out.push(*r);
        }
        out.sort_by_key(|r| position[r]);
        for r in &out {
            // Die Kette steht in Listenordnung wie `out`: der erste Treffer ist derselbe wie
            // beim Suchen in `out`.
            let found = self
                .chain(*r)
                .into_iter()
                .find(|c| c != r && seen.contains(c));
            if let Some(o) = found {
                let name = |id: FeatureId| self.feature(id).map_or("?", |f| f.name.as_str());
                return Err(bad(tr!(
                    "feature-rollback-same-body",
                    a = (name(o)).to_string(),
                    b = (name(*r)).to_string()
                )));
            }
        }
        Ok(out)
    }

    /// Hält die Stellen gültig (vor jeder Neuberechnung): Stellen gelöschter Features entfallen,
    /// ebenso Stellen hinter einer anderen Stelle (nach einer Änderung der Verweise); der Rest
    /// steht in Listenordnung. Zählt keine Änderung (Folge einer schon gezählten).
    pub(crate) fn prune_rollbacks(&mut self) {
        if self.rollbacks.is_empty() {
            return;
        }
        let position = self.position_map();
        let mut kept: Vec<FeatureId> = self
            .rollbacks
            .iter()
            .copied()
            .filter(|r| position.contains_key(r))
            .collect();
        kept.sort_by_key(|r| position[r]);
        kept.dedup();
        let all: HashSet<FeatureId> = kept.iter().copied().collect();
        kept.retain(|r| !self.chain(*r).iter().any(|c| c != r && all.contains(c)));
        self.rollbacks = kept;
    }
}

/// Die schwachen Bezüge von `kind` an der Stelle `idx`, deren Quelle vor `idx` steht (`pos`:
/// Stelle jedes Features, siehe [`Document::position_map`]).
fn weak_before<'a>(
    kind: &FeatureKind,
    idx: usize,
    pos: &'a std::collections::HashMap<FeatureId, usize>,
) -> impl Iterator<Item = FeatureId> + 'a {
    kind.weak_dependencies()
        .into_iter()
        .filter(move |id| pos.get(id).is_some_and(|&i| i < idx))
}
