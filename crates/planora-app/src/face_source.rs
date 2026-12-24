//! Die Zahl eines vorhandenen Schritts, die eine Fläche bewegt (TP 13 Etappe 2): der Abstand einer
//! Extrusion an ihrer Endfläche, der Radius einer Rundung. „Drücken/Ziehen“ ändert sie, statt die
//! Fläche neu zu versetzen (wie Fusion mit „Automatisch“).

use crate::state::AppState;
use planora_feature::{
    BlendArt, Extent, ExtrudeDirection2, Feature, FeatureId, FeatureKind, FieldKey, Formulas,
};
use planora_kernel::FaceTag;

#[derive(Clone, Debug, PartialEq)]
pub struct FaceSource {
    pub feature: FeatureId,
    /// [`FieldKey::Hoehe`] (Extrusion) oder [`FieldKey::Radius`] (Rundung).
    pub key: FieldKey,
    pub value: f64,
    pub formula: Option<String>,
    /// Zeigt die Außennormale der Fläche gegen die Richtung, in der der Wert wächst? (Nach unten
    /// extrudiert, beim Ausschneiden umgekehrt.)
    pub against: bool,
}

impl FaceSource {
    /// Die Eingaben des Schritts mit dem neuen Wert; andere Formeln bleiben.
    pub fn with_value(
        &self,
        state: &AppState,
        value: f64,
        formula: Option<String>,
    ) -> Option<(FeatureKind, Formulas)> {
        let f = state.document.feature(self.feature)?;
        let mut kind = f.kind.clone();
        match &mut kind {
            FeatureKind::Extrude { height, .. } => *height = value,
            FeatureKind::Verrunden {
                art: BlendArt::Rundung { radius },
                ..
            } => *radius = value,
            _ => return None,
        }
        let mut formulas = f.formulas().clone();
        match formula {
            Some(text) => formulas.insert(self.key, text),
            None => formulas.remove(&self.key),
        };
        Some((kind, formulas))
    }
}

/// Der gemeinsame Ursprung aller Flächen mit den Marken `tags`; `None`, wenn eine keinen hat oder
/// sie verschiedene haben.
pub fn common_source(state: &AppState, tags: &[Option<FaceTag>]) -> Option<FaceSource> {
    let mut all = tags.iter().map(|t| source_of(state, t.as_ref()?));
    let first = all.next()??;
    all.all(|s| s.as_ref() == Some(&first)).then_some(first)
}

fn source_of(state: &AppState, tag: &FaceTag) -> Option<FaceSource> {
    let feature = state.document.feature(FeatureId(tag.origin))?;
    let (key, value, against) = match &feature.kind {
        FeatureKind::Extrude {
            height, options, ..
        } => {
            // Bei „Symmetrisch“ und „Zwei Seiten“ gibt es keine einzelne Zahl für die Fläche.
            let plain = options.as_ref().is_none_or(|o| {
                o.extent == Extent::Distance && o.direction == ExtrudeDirection2::OneSide
            });
            let end = if *height > 0.0 { "Deckel" } else { "Boden" };
            if !plain || tag.role != end {
                return None;
            }
            let cut = options
                .as_ref()
                .is_some_and(|o| o.op == planora_feature::BodyOp::Cut);
            (FieldKey::Hoehe, *height, (*height < 0.0) != cut)
        }
        FeatureKind::Verrunden {
            art: BlendArt::Rundung { radius },
            ..
        } => (FieldKey::Radius, *radius, false),
        _ => return None,
    };
    if moved_later(state, feature, tag) {
        return None;
    }
    Some(FaceSource {
        feature: feature.id,
        key,
        value,
        formula: feature.formulas().get(&key).cloned(),
        against,
    })
}

/// Hat ein späterer Schritt genau diese Fläche versetzt oder ersetzt? Dann steht sie nicht mehr
/// dort, wohin die Zahl sie setzt.
fn moved_later(state: &AppState, source: &Feature, tag: &FaceTag) -> bool {
    let doc = &state.document;
    let Some(at) = doc.index_of(source.id) else {
        return true;
    };
    let later = doc.features()[..doc.marker()].iter().skip(at + 1);
    later.filter(|f| !f.suppressed).any(|f| {
        let picks = match &f.kind {
            FeatureKind::OffsetFaces(s) => &s.picks,
            FeatureKind::ReplaceFaces(s) => &s.picks,
            _ => return false,
        };
        picks.iter().flat_map(|p| &p.faces).any(|r| r.tag() == *tag)
    })
}
