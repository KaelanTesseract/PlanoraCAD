//! Zeitleiste: Körperspitzen, Ketten und die Frage, ob ein Schritt vor dem Marker steht.
//! Es gibt nur den einen Marker; aktiv ist ein Schritt vor ihm.

use crate::model::{Document, FeatureId, FeatureKind};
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

    /// Ist das Feature aktiv: vor dem Marker? Für ein unbekanntes Feature `false`.
    pub fn is_active(&self, id: FeatureId) -> bool {
        self.index_of(id).is_some_and(|idx| idx < self.marker)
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
