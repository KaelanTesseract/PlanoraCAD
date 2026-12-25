//! Wo eine Bohrungswand heute steckt (TP 9 mit TP 11): Welche Körper tragen sie, und welchen Weg
//! sind sie seit der Bohrung gegangen? Verschieben, Ausrichten und Maßstab bewegen die Wand mit
//! ihrem Körper, eine Kopie hat ihre eigene.

use std::collections::HashMap;

use planora_kernel::{Face, FaceTag, Solid, copied_from};
use planora_math::{DMat4, DVec3};

use crate::hole::HoleKey;
use crate::hole_build::face_mark;
use crate::hole_profile::HoleZone;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};

/// Bis hierhin gelten zwei Abbildungen als gleich (Zahlen in mm bzw. ohne Einheit).
const SAME_PLACE: f64 = 1e-9;

/// Eine Wand am Stand der Bohrung (Körper dort) und der Weg ihres Körpers seitdem.
struct Path {
    home: BodyRef,
    placed: DMat4,
}

/// Sucht Bohrungswände in späteren Körpern; merkt sich die Abbildung je Schritt.
pub(crate) struct Walls<'a> {
    doc: &'a Document,
    /// Abbildung der Schritte, die Körper bewegen oder strecken; `None`, wenn sie sich nicht
    /// berechnen lässt.
    steps: HashMap<FeatureId, Option<DMat4>>,
}

impl<'a> Walls<'a> {
    pub(crate) fn new(doc: &'a Document) -> Walls<'a> {
        Walls {
            doc,
            steps: HashMap::new(),
        }
    }

    /// Die Wände der Bohrung `key` des Features `hole` im Körper `r`, je Lage eine Gruppe: die
    /// Abbildung vom Stand der Bohrung in den Körper und die Flächen dort.
    pub(crate) fn of(
        &mut self,
        r: BodyRef,
        hole: FeatureId,
        key: HoleKey,
        zone: HoleZone,
    ) -> Vec<(DMat4, Vec<&'a Face>)> {
        let Some(solid) = self.doc.body(r) else {
            return Vec::new();
        };
        let mark = face_mark(hole, key, zone);
        // Eine Kopie hängt ihre Marke an die des Originals: je Marke eine Wand.
        let mut tags: Vec<FaceTag> = Vec::new();
        for tag in solid.faces.iter().filter_map(|(_, f)| f.tag.as_ref()) {
            if original(tag) == mark && !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
        let mut out = Vec::new();
        for tag in tags {
            let mut paths = Vec::new();
            self.trace(r, &tag, hole, DMat4::IDENTITY, &mut paths);
            let mut groups: Vec<(DMat4, Vec<BodyRef>, Vec<&'a Face>)> = Vec::new();
            for p in paths {
                match groups
                    .iter_mut()
                    .find(|g| g.0.abs_diff_eq(p.placed, SAME_PLACE))
                {
                    Some(g) => g.1.push(p.home),
                    None => groups.push((p.placed, vec![p.home], Vec::new())),
                }
            }
            for face in tagged(solid, &tag) {
                // Zwei Hälften derselben Bohrung können getrennt bewegt und dann vereinigt sein:
                // Jede Fläche gehört zu dem Weg, der sie auf ihre Wand am Stand der Bohrung führt.
                let nearest = if groups.len() > 1 {
                    let miss = |g: &(DMat4, Vec<BodyRef>, _)| {
                        g.1.iter()
                            .map(|home| self.miss(solid, face, g.0, *home, &mark))
                            .fold(f64::INFINITY, f64::min)
                    };
                    let misses: Vec<f64> = groups.iter().map(miss).collect();
                    (0..groups.len()).min_by(|a, b| misses[*a].total_cmp(&misses[*b]))
                } else {
                    Some(0)
                };
                if let Some(g) = nearest.and_then(|i| groups.get_mut(i)) {
                    g.2.push(face);
                }
            }
            out.extend(
                groups
                    .into_iter()
                    .filter(|g| !g.2.is_empty())
                    .map(|(placed, _, faces)| (placed, faces)),
            );
        }
        out
    }

    /// Geht vom Körper `r` mit der Wand `tag` zurück bis zur Bohrung `hole`; `after` ist, was nach
    /// `r` noch kam.
    fn trace(
        &mut self,
        r: BodyRef,
        tag: &FaceTag,
        hole: FeatureId,
        after: DMat4,
        out: &mut Vec<Path>,
    ) {
        if self
            .doc
            .body(r)
            .is_none_or(|s| tagged(s, tag).next().is_none())
        {
            return;
        }
        if r.feature == hole {
            out.push(Path {
                home: r,
                placed: after,
            });
            return;
        }
        let Some(f) = self.doc.feature(r.feature) else {
            return;
        };
        if let FeatureKind::CopyBodies(c) = &f.kind {
            if let (Some(source), Some((role, origin))) =
                (c.bodies().nth(r.index), copied_from(&tag.role))
            {
                let before = FaceTag {
                    origin,
                    role: role.to_string(),
                };
                self.trace(source, &before, hole, after, out);
            }
            return;
        }
        let moved = match &f.kind {
            FeatureKind::Move { body, .. } => Some(*body),
            FeatureKind::MoveBodies(m) => m.bodies.get(r.index).copied(),
            FeatureKind::ScaleBodies(s) => s.bodies.get(r.index).copied(),
            _ => None,
        };
        if let Some(before) = moved {
            if let Some(step) = self.step(f.id) {
                self.trace(before, tag, hole, after * step, out);
            }
            return;
        }
        // Alle anderen Schritte lassen die Wand, wo sie ist. Der Körper kann aus mehreren entstanden
        // sein; weiter geht es nur in denen, die die Wand hatten.
        for before in self.doc.consumed_by(f.id) {
            self.trace(before, tag, hole, after, out);
        }
    }

    /// Abbildung eines Schritts, der Körper bewegt oder streckt.
    fn step(&mut self, id: FeatureId) -> Option<DMat4> {
        let doc = self.doc;
        *self.steps.entry(id).or_insert_with(|| {
            let idx = doc.features().iter().position(|f| f.id == id)?;
            match &doc.features()[idx].kind {
                FeatureKind::Move { delta, .. } => Some(DMat4::from_translation(*delta)),
                FeatureKind::MoveBodies(m) => m.matrix(doc, &doc.visible_at(idx)).ok(),
                FeatureKind::ScaleBodies(s) => s.matrix(doc, &doc.visible_at(idx)).ok(),
                _ => None,
            }
        })
    }

    /// Wie weit liegt der Rand von `face` nach dem Weg `placed` zurück neben der Wand `mark` im
    /// Körper `home`? Größter Abstand der Ecken zur Trägerfläche und zur Hülle der Wand.
    fn miss(
        &self,
        solid: &Solid,
        face: &Face,
        placed: DMat4,
        home: BodyRef,
        mark: &FaceTag,
    ) -> f64 {
        let Some(wall) = self.doc.body(home) else {
            return f64::INFINITY;
        };
        let back = placed.inverse();
        let mut bounds: Option<(DVec3, DVec3)> = None;
        for p in tagged(wall, mark).flat_map(|f| rim(wall, f)) {
            let (lo, hi) = bounds.unwrap_or((p, p));
            bounds = Some((lo.min(p), hi.max(p)));
        }
        let (Some((lo, hi)), Some(surface)) =
            (bounds, tagged(wall, mark).next().map(|f| &f.surface))
        else {
            return f64::INFINITY;
        };
        rim(solid, face)
            .map(|p| {
                let p = back.transform_point3(p);
                surface.implicit(p).abs() + p.distance(p.clamp(lo, hi))
            })
            .fold(0.0, f64::max)
    }
}

/// Punkte auf dem Rand einer Fläche: je Kante beide Enden und Stellen dazwischen (ein voller Kreis
/// hat nur einen Endpunkt).
fn rim<'s>(solid: &'s Solid, face: &'s Face) -> impl Iterator<Item = DVec3> + 's {
    std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|l| &l.half_edges)
        .flat_map(|h| {
            let e = &solid.edges[h.edge];
            (0..=8).map(|i| e.curve.point(e.t0 + (e.t1 - e.t0) * i as f64 / 8.0))
        })
}

fn tagged<'s, 't>(
    solid: &'s Solid,
    tag: &'t FaceTag,
) -> impl Iterator<Item = &'s Face> + use<'s, 't> {
    solid
        .faces
        .iter()
        .map(|(_, f)| f)
        .filter(move |f| f.tag.as_ref() == Some(tag))
}

/// Die Marke des Originals: ohne die Anhänge aller Kopien.
fn original(tag: &FaceTag) -> FaceTag {
    let (mut role, mut origin) = (tag.role.as_str(), tag.origin);
    while let Some((before, from)) = copied_from(role) {
        (role, origin) = (before, from);
    }
    FaceTag {
        origin,
        role: role.to_string(),
    }
}
