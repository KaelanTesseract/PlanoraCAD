//! Die Zahl eines vorhandenen Schritts, die eine Fläche bewegt (TP 13 Etappe 2): der Abstand einer
//! Extrusion an ihrer Endfläche, der Radius einer Rundung. „Drücken/Ziehen“ ändert sie, statt die
//! Fläche neu zu versetzen (wie Fusion mit „Automatisch“).

use crate::msg::Msg;
use crate::state::AppState;
use planora_feature::{
    BlendArt, BodyRef, Extent, ExtrudeDirection2, FaceRef, Feature, FeatureId, FeatureKind,
    FieldKey, Formulas, resolve_face,
};
use planora_kernel::face_ops::tangent_faces;
use planora_kernel::{Face, FaceTag, Solid};
use planora_math::Tolerance;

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

/// Der gemeinsame Ursprung der Flächen `faces` (mit Lücken für fehlende); `None`, wenn eine keinen
/// hat oder sie verschiedene haben.
pub fn common_source(state: &AppState, faces: &[Option<&Face>]) -> Option<FaceSource> {
    let mut all = faces.iter().map(|f| source_of(state, (*f)?));
    let first = all.next()??;
    all.all(|s| s.as_ref() == Some(&first)).then_some(first)
}

/// Warum es zu den Flächen `faces` kein Element gibt, das sich ändern lässt. Gibt es eines, das
/// nur ein späterer Schritt unbrauchbar macht, nennt der Grund es.
pub fn no_source_reason(state: &AppState, faces: &[Option<&Face>]) -> Msg {
    let changed = faces.iter().flatten().find_map(|face| {
        let step = state.document.feature(origin_of(state, face)?.feature)?;
        Some((step, changed_later(state, step, face.tag.as_ref()?)?))
    });
    match changed {
        Some((step, later)) if matches!(later.kind, FeatureKind::ScaleBodies(_)) => {
            crate::msg!("press-pull-scaled-later", step = &step.name)
        }
        Some((step, later)) => crate::msg!(
            "press-pull-changed-later",
            later = &later.name,
            step = &step.name
        ),
        None => crate::msg!("press-pull-no-existing"),
    }
}

fn source_of(state: &AppState, face: &Face) -> Option<FaceSource> {
    let source = origin_of(state, face)?;
    let step = state.document.feature(source.feature)?;
    let changed = changed_later(state, step, face.tag.as_ref()?);
    changed.is_none().then_some(source)
}

/// Der Schritt, dessen Zahl die Fläche angelegt hat, ohne Blick auf spätere Schritte.
fn origin_of(state: &AppState, face: &Face) -> Option<FaceSource> {
    let tag = face.tag.as_ref()?;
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
            // Als Werkzeug abgezogen, zeigt die Fläche später nach der anderen Seite.
            let turned = own_face(state, tag).is_some_and(|f| f.same_sense != face.same_sense);
            (FieldKey::Hoehe, *height, ((*height < 0.0) != cut) != turned)
        }
        FeatureKind::Verrunden {
            art: BlendArt::Rundung { radius },
            ..
        } => (FieldKey::Radius, *radius, false),
        _ => return None,
    };
    Some(FaceSource {
        feature: feature.id,
        key,
        value,
        formula: feature.formulas().get(&key).cloned(),
        against,
    })
}

/// Die Fläche mit der Marke `tag` am Ergebnis des Schritts, der sie angelegt hat.
fn own_face<'a>(state: &'a AppState, tag: &FaceTag) -> Option<&'a Face> {
    let feature = FeatureId(tag.origin);
    (0..)
        .map_while(|index| state.document.body(BodyRef { feature, index }))
        .flat_map(|solid| solid.faces.iter())
        .find_map(|(_, f)| (f.tag.as_ref() == Some(tag)).then_some(f))
}

/// Der erste spätere Schritt mit Ergebnis, nach dem die Zahl von `source` die Fläche nicht mehr
/// führt (ein unterdrückter oder gescheiterter hat nichts geändert):
/// - Er hat genau diese Fläche versetzt, ersetzt, verschoben oder auf ein Gewindemaß gebracht.
/// - „Maßstab“ (TP 9): Pfeil und Zahl liefen verschieden weit.
/// - Verschieben oder Ausrichten mit einem Bezug auf dieser Fläche: Sie bliebe stehen, und die
///   Gegenseite wanderte. Andere Bewegungen nehmen die Fläche nur mit.
fn changed_later<'a>(state: &'a AppState, source: &Feature, tag: &FaceTag) -> Option<&'a Feature> {
    let doc = &state.document;
    let at = doc.index_of(source.id)?;
    let has_face = |b: &&Solid| b.faces.iter().any(|(_, f)| f.tag.as_ref() == Some(tag));
    let later = doc.features()[..doc.marker()].iter().skip(at + 1);
    let done = |f: &&Feature| f.status == planora_feature::FeatureStatus::Ok;
    later.filter(done).find(|f| {
        let picks = match &f.kind {
            FeatureKind::OffsetFaces(s) => &s.picks,
            FeatureKind::ReplaceFaces(s) => &s.picks,
            FeatureKind::Thread(t) => &t.picks,
            FeatureKind::MoveFaces(s) => &s.picks,
            FeatureKind::Taper(s) if s.tangent_chain => {
                return s.picks.iter().any(|p| {
                    doc.body(p.body)
                        .is_some_and(|b| chain_has(b, &p.faces, tag, &Tolerance::default()))
                });
            }
            FeatureKind::Taper(s) => &s.picks,
            FeatureKind::ScaleBodies(s) => {
                let mut scaled = s.bodies.iter().filter_map(|b| doc.body(*b));
                return scaled.any(|b| has_face(&b));
            }
            FeatureKind::MoveBodies(m) => {
                let moved = m.bodies.iter().filter_map(|b| doc.body(*b));
                let mut moved = moved.filter(has_face);
                return moved.any(|b| m.motion.is_held_by(doc, b, tag));
            }
            _ => return false,
        };
        picks.iter().flat_map(|p| &p.faces).any(|r| r.tag() == *tag)
    })
}

/// Liegt die Fläche mit der Marke `tag` in der Tangentenkette der gewählten?
fn chain_has(solid: &Solid, faces: &[FaceRef], tag: &FaceTag, tol: &Tolerance) -> bool {
    let found = faces
        .iter()
        .filter_map(|r| resolve_face(&[solid], r, tol).ok());
    let mut all = found.flat_map(|f| tangent_faces(solid, f.face, tol));
    all.any(|f| solid.faces[f].tag.as_ref() == Some(tag))
}
