//! Zeitleiste: Körperspitzen, Ketten und die Frage, ob ein Schritt vor dem Marker steht.
//! Es gibt nur den einen Marker; aktiv ist ein Schritt vor ihm.

use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use planora_kernel::BoolOp;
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

    /// Schreibt hinter `new_idx` jeden `BodyRef`, der einen von N verbrauchten Stand meint, auf
    /// den neuen Stand von N um; liefert die umgeschriebenen Features (je neue Version).
    ///
    /// N ist das Feature an `new_idx` (eben am Marker eingefügt, Spec §4.3). Neuer Stand ist
    /// `BodyRef { feature: N, index: 0 }`: bei Verschieben und Verrunden für den Körper, bei
    /// Vereinigen für das Ziel und – nur bei [`BoolOp::Union`] – für das Werkzeug; sonst ist das
    /// Werkzeug weg und Verbraucher dahinter werden rot wie in Fusion. Umgeschrieben werden nur
    /// Verbraucher (Vereinigen, Verschieben, Verrunden); Leser (Skizze auf Fläche, Ebene an
    /// Körper, Leinwand auf Fläche, Kopierquellen) tragen `FaceRef`/`EdgeRef` mit `origin` und
    /// finden ihre Fläche über die sichtbaren Körper an ihrer Stelle, folgen also von selbst.
    pub(crate) fn rewire_consumers(&mut self, new_idx: usize) -> Vec<FeatureId> {
        let Some(new) = self.features.get(new_idx) else {
            return Vec::new();
        };
        let result = BodyRef {
            feature: new.id,
            index: 0,
        };
        // Alter Stand → neuer Stand.
        let map: Vec<BodyRef> = match &new.kind {
            FeatureKind::Move { body, .. } | FeatureKind::Verrunden { body, .. } => vec![*body],
            FeatureKind::Boolean { target, tool, op } => {
                if *op == BoolOp::Union {
                    vec![*target, *tool]
                } else {
                    vec![*target]
                }
            }
            _ => Vec::new(),
        };
        if map.is_empty() {
            return Vec::new();
        }
        let mut changed = Vec::new();
        for idx in new_idx + 1..self.features.len() {
            let mut hit = false;
            for r in body_refs_mut(&mut self.features[idx].kind) {
                if map.contains(r) {
                    *r = result;
                    hit = true;
                }
            }
            if hit {
                let v = self.bump();
                let f = &mut self.features[idx];
                f.version = v;
                changed.push(f.id);
            }
        }
        changed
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

/// Die Körperbezüge (`BodyRef`) einer Art zum Umschreiben; dieselben wie in
/// [`FeatureKind::consumed_bodies`]. Vollständig ausgeschrieben, damit eine neue Art mit
/// Körperbezug hier auffällt.
fn body_refs_mut(kind: &mut FeatureKind) -> Vec<&mut BodyRef> {
    match kind {
        FeatureKind::Boolean { target, tool, .. } => vec![target, tool],
        FeatureKind::Move { body, .. } | FeatureKind::Verrunden { body, .. } => vec![body],
        FeatureKind::Sketch(_)
        | FeatureKind::Box { .. }
        | FeatureKind::Cylinder { .. }
        | FeatureKind::Sphere { .. }
        | FeatureKind::Cone { .. }
        | FeatureKind::Extrude { .. }
        | FeatureKind::Revolve { .. }
        | FeatureKind::MeshBody { .. }
        | FeatureKind::StepBody { .. }
        | FeatureKind::PluginBody(_)
        | FeatureKind::Plane(_)
        | FeatureKind::Canvas(_) => Vec::new(),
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
