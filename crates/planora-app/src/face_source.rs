//! Die Zahl eines vorhandenen Schritts, die eine Fläche bewegt (TP 13 Etappe 2): der Abstand einer
//! Extrusion an ihrer Endfläche, der Radius einer Rundung, der Abstand einer Fase oder eines
//! früheren Versatzes. An einer schrägen Wand ist es die Skizzenlinie, aus der sie entstand.
//! „Drücken/Ziehen“ ändert sie, statt die Fläche neu zu versetzen (wie Fusion mit „Automatisch“,
//! gemessen am 2026-12-29, B15 bis B20).

use crate::msg::Msg;
use crate::state::AppState;
use planora_feature::{
    BlendArt, BodyRef, Extent, ExtrudeDirection2, Feature, FeatureId, FeatureKind, FieldKey,
    Formulas,
};
use planora_kernel::{Face, FaceTag, Solid, Surface};
use planora_math::DVec2;
use planora_sketch::model::{CurveKind, PointId};

#[derive(Clone, Debug, PartialEq)]
pub struct FaceSource {
    pub feature: FeatureId,
    /// [`FieldKey::Hoehe`] (Extrusion), [`FieldKey::Radius`] (Rundung), [`FieldKey::Abstand`]
    /// (Fase, Versatz, Skizzenlinie).
    pub key: FieldKey,
    pub value: f64,
    pub formula: Option<String>,
    /// Zeigt die Außennormale der Fläche gegen die Richtung, in der der Wert wächst? (Nach unten
    /// extrudiert, beim Ausschneiden umgekehrt.) `None`: Das steht nicht an der Fläche allein
    /// (Fase, Rundung mit freier Form), sondern an ihren Nachbarn
    /// ([`FaceList::anchor_sinks`](crate::face_picks::FaceList::anchor_sinks)).
    pub against: Option<bool>,
    /// Bei einer schrägen Wand: ihre Linie in der Skizze `feature`. Der Wert beginnt bei 0.
    pub line: Option<WallLine>,
}

/// Skizzenlinie einer schrägen Wand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallLine {
    ends: [PointId; 2],
    /// So weit wandert sie je mm Versatz: die Wandnormale in der Skizzenebene, also Kosinus des
    /// Wandwinkels lang (gemessen in Fusion, B19).
    step: DVec2,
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
            FeatureKind::Verrunden { art, .. } => match art {
                BlendArt::Rundung { radius } => *radius = value,
                BlendArt::FaseGleich { abstand } => *abstand = value,
                _ => return None,
            },
            FeatureKind::OffsetFaces(s) => s.distance = value,
            FeatureKind::Sketch(s) => {
                let line = self.line?;
                for p in line.ends {
                    let at = s.sketch.point_xy(p).ok()? + line.step * value;
                    s.sketch.set_point_xy(p, at.x, at.y).ok()?;
                }
                if !s.sketch.solve_holding(&line.ends) {
                    return None;
                }
                return Some((kind, f.formulas().clone()));
            }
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
    let tag = face.tag.as_ref()?;
    let step = state.document.feature(FeatureId(tag.origin))?;
    match changing_steps(state, step, tag).last() {
        None => origin_of(state, face).or_else(|| wall_line(state, face)),
        // Der letzte Schritt an der Fläche war ein Versatz: Sein Abstand ist es (B17).
        Some(last) => match &last.kind {
            FeatureKind::OffsetFaces(s) => Some(FaceSource {
                feature: last.id,
                key: FieldKey::Abstand,
                value: s.distance,
                formula: last.formulas().get(&FieldKey::Abstand).cloned(),
                against: Some(false),
                line: None,
            }),
            _ => None,
        },
    }
}

/// Der Schritt, dessen Zahl die Fläche angelegt hat, ohne Blick auf spätere Schritte.
fn origin_of(state: &AppState, face: &Face) -> Option<FaceSource> {
    let tag = face.tag.as_ref()?;
    let feature = state.document.feature(FeatureId(tag.origin))?;
    let (key, value, against) = match &feature.kind {
        FeatureKind::Extrude {
            height, options, ..
        } => {
            let distance = options
                .as_ref()
                .is_none_or(|o| o.extent == Extent::Distance);
            let ours = match options.as_ref().map(|o| &o.direction) {
                None | Some(ExtrudeDirection2::OneSide) => {
                    tag.role == if *height > 0.0 { "Deckel" } else { "Boden" }
                }
                // Das Maß gilt für beide Enden (B16).
                Some(ExtrudeDirection2::Symmetric { .. }) => {
                    *height > 0.0 && matches!(tag.role.as_str(), "Deckel" | "Boden")
                }
                // Gemessen ist nur das Ende der Seite 1; das der Seite 2 bekommt einen Versatz.
                Some(ExtrudeDirection2::TwoSides(s)) => {
                    let apart = *height > 0.0 && s.extent == Extent::Distance && s.distance > 0.0;
                    apart && tag.role == "Deckel"
                }
            };
            if !distance || !ours {
                return None;
            }
            let cut = options
                .as_ref()
                .is_some_and(|o| o.op == planora_feature::BodyOp::Cut);
            // Als Werkzeug abgezogen, zeigt die Fläche später nach der anderen Seite.
            let turned = own_face(state, tag).is_some_and(|f| f.same_sense != face.same_sense);
            let against = ((*height < 0.0) != cut) != turned;
            (FieldKey::Hoehe, *height, Some(against))
        }
        FeatureKind::Verrunden { art, .. } => match art {
            BlendArt::Rundung { radius } => {
                // Mit dem Radius wandert die Fläche zur Achse ihrer Rundung hin.
                let round = matches!(
                    face.surface,
                    Surface::Cylinder { .. } | Surface::Torus { .. } | Surface::Sphere { .. }
                );
                (FieldKey::Radius, *radius, round.then_some(face.same_sense))
            }
            BlendArt::FaseGleich { abstand } => (FieldKey::Abstand, *abstand, None),
            _ => return None,
        },
        _ => return None,
    };
    Some(FaceSource {
        feature: feature.id,
        key,
        value,
        formula: feature.formulas().get(&key).cloned(),
        against,
        line: None,
    })
}

/// Die Skizzenlinie einer schrägen Extrusionswand (B19), wenn die Skizze kein Maß hat. Gerade
/// Wände und Skizzen mit Maß bekommen einen neuen Versatz.
fn wall_line(state: &AppState, face: &Face) -> Option<FaceSource> {
    let tag = face.tag.as_ref()?;
    let step = state.document.feature(FeatureId(tag.origin))?;
    let FeatureKind::Extrude { sketch, taper, .. } = &step.kind else {
        return None;
    };
    let Surface::Plane { frame: wall } = &face.surface else {
        return None;
    };
    let feature = state.document.feature(*sketch)?;
    let FeatureKind::Sketch(s) = &feature.kind else {
        return None;
    };
    let sk = &s.sketch;
    if *taper == 0.0 || sk.constraints().any(|(_, c)| c.kind.is_dimension()) {
        return None;
    }
    let normal = if face.same_sense { wall.z } else { -wall.z };
    let frame = sk.frame();
    let step = DVec2::new(normal.dot(frame.x), normal.dot(frame.y));
    // Eine Deckfläche liegt quer zur Skizze und hat dort keine Linie.
    if step.length() < 1e-6 {
        return None;
    }
    let on_wall = |p: PointId| {
        let q = sk.point_xy(p).ok()?;
        let off = (frame.point(q.x, q.y, 0.0) - wall.origin).dot(normal);
        (off.abs() <= state.kernel.tolerance.linear).then_some(p)
    };
    let mut lines = sk.curves().filter_map(|(_, c)| match c.kind {
        CurveKind::Line { a, b } if !c.construction => Some([on_wall(a)?, on_wall(b)?]),
        _ => None,
    });
    let ends = lines.next()?;
    // Mehrere Linien auf einer Geraden: welche zur Wand gehört, steht nicht fest.
    lines.next().is_none().then_some(FaceSource {
        feature: *sketch,
        key: FieldKey::Abstand,
        value: 0.0,
        formula: None,
        against: Some(false),
        line: Some(WallLine { ends, step }),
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
fn changed_later<'a>(
    state: &'a AppState,
    source: &Feature,
    tag: &'a FaceTag,
) -> Option<&'a Feature> {
    changing_steps(state, source, tag).next()
}

/// Alle solchen Schritte (siehe [`changed_later`]) in ihrer Reihenfolge.
fn changing_steps<'a>(
    state: &'a AppState,
    source: &Feature,
    tag: &'a FaceTag,
) -> impl Iterator<Item = &'a Feature> {
    let doc = &state.document;
    let at = doc.index_of(source.id).unwrap_or(usize::MAX - 1);
    let has_face = move |b: &&Solid| b.faces.iter().any(|(_, f)| f.tag.as_ref() == Some(tag));
    let later = doc.features()[..doc.marker()].iter().skip(at + 1);
    let done = |f: &&Feature| f.status == planora_feature::FeatureStatus::Ok;
    later.filter(done).filter(move |f| {
        let picks = match &f.kind {
            FeatureKind::OffsetFaces(s) => &s.picks,
            FeatureKind::ReplaceFaces(s) => &s.picks,
            FeatureKind::Thread(t) => &t.picks,
            FeatureKind::MoveFaces(s) => &s.picks,
            FeatureKind::Taper(s) => {
                let before = doc.visible_bodies_before(f.id);
                let solids: Vec<_> = before.iter().map(|b| b.solid).collect();
                return s.picks.iter().any(|p| {
                    let Some(b) = doc.body(p.body) else {
                        return false;
                    };
                    let faces = s.leaned(doc, &solids, b, p, &state.kernel.tolerance);
                    faces.iter().any(|f| b.faces[*f].tag.as_ref() == Some(tag))
                });
            }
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
