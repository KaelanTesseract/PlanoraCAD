//! Wo die Wand einer Bohrung oder eines Schritts „Gewinde“ heute steckt (TP 9 mit TP 11): Welche
//! Körper tragen sie, und welchen Weg sind sie seit diesem Schritt gegangen? Verschieben,
//! Ausrichten und Maßstab bewegen die Wand mit ihrem Körper, eine Kopie hat ihre eigene.

use std::collections::{HashMap, HashSet};

use planora_kernel::{BoolOp, Face, FaceTag, Id, Solid, copied_from};
use planora_math::{DMat4, DVec3};

use crate::combine::{Owner, piece_owners};
use crate::combine_step::{CombineSpec, kept_tool};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind, FeatureResult};

thread_local! {
    static WALL_VISITS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Wie viele Körper die Suche nach Gewindewänden in diesem Thread schon besucht hat (für Prüfungen:
/// Der Aufwand wächst mit der Länge des Verlaufs, nicht mit der Zahl seiner Wege).
#[doc(hidden)]
pub fn wall_visits() -> u64 {
    WALL_VISITS.with(std::cell::Cell::get)
}

/// Bis hierhin gelten zwei Abbildungen als gleich (Zahlen in mm bzw. ohne Einheit).
const SAME_PLACE: f64 = 1e-9;

/// Eine Wand am Stand ihres Schritts (Körper dort) und der Weg ihres Körpers seitdem.
struct Path {
    home: BodyRef,
    /// Marke der Wand dort.
    tag: FaceTag,
    placed: DMat4,
}

/// Flächen einer Wand in einem späteren Körper, die denselben Weg gegangen sind.
pub(crate) struct WallGroup<'a> {
    /// Abbildung vom Stand des Schritts in den Körper.
    pub(crate) placed: DMat4,
    /// Die Körper des Schritts, aus denen die Flächen stammen (mehrere, wenn getrennte Stücke
    /// wieder vereinigt sind).
    pub(crate) homes: Vec<BodyRef>,
    pub(crate) faces: Vec<(Id<Face>, &'a Face)>,
}

/// Besuchter Körper mit Marke und Abbildung danach (deren Bits).
type Visit = (BodyRef, FaceTag, [u64; 16]);

/// Sucht solche Wände in späteren Körpern; merkt sich die Abbildung je Schritt.
pub(crate) struct Walls<'a> {
    doc: &'a Document,
    /// Abbildung der Schritte, die Körper bewegen oder strecken; `None`, wenn sie sich nicht
    /// berechnen lässt.
    steps: HashMap<FeatureId, Option<DMat4>>,
    /// Je Schritt der Körper, von dem jedes abgetrennte Stück stammt (`None`: steht nicht fest).
    pieces: HashMap<FeatureId, Vec<Option<BodyRef>>>,
}

impl<'a> Walls<'a> {
    pub(crate) fn new(doc: &'a Document) -> Walls<'a> {
        Walls {
            doc,
            steps: HashMap::new(),
            pieces: HashMap::new(),
        }
    }

    /// Die Flächen im Körper `r`, die auf die Wand `mark` am Stand des Schritts `step` zurückgehen,
    /// je Lage eine Gruppe.
    pub(crate) fn of(&mut self, r: BodyRef, step: FeatureId, mark: &FaceTag) -> Vec<WallGroup<'a>> {
        let Some(solid) = self.doc.body(r) else {
            return Vec::new();
        };
        // Eine Kopie hängt ihre Marke an die des Originals: je Marke eine Wand.
        let mut tags: Vec<FaceTag> = Vec::new();
        for tag in solid.faces.iter().filter_map(|(_, f)| f.tag.as_ref()) {
            if may_descend(tag, mark) && !tags.contains(tag) {
                tags.push(tag.clone());
            }
        }
        let mut out = Vec::new();
        for tag in tags {
            let mut paths = Vec::new();
            let mut seen = HashSet::new();
            self.trace(r, &tag, step, DMat4::IDENTITY, &mut seen, &mut paths);
            paths.retain(|p| p.tag == *mark);
            let mut groups: Vec<WallGroup<'a>> = Vec::new();
            for p in paths {
                match groups
                    .iter_mut()
                    .find(|g| g.placed.abs_diff_eq(p.placed, SAME_PLACE))
                {
                    Some(g) => g.homes.push(p.home),
                    None => groups.push(WallGroup {
                        placed: p.placed,
                        homes: vec![p.home],
                        faces: Vec::new(),
                    }),
                }
            }
            for (id, face) in tagged(solid, &tag) {
                // Zwei Hälften derselben Wand können getrennt bewegt und dann vereinigt sein:
                // Jede Fläche gehört zu dem Weg, der sie auf ihre Wand am Stand des Schritts führt.
                let nearest = if groups.len() > 1 {
                    let miss = |g: &WallGroup| {
                        g.homes
                            .iter()
                            .map(|home| self.miss(solid, face, g.placed, *home, mark))
                            .fold(f64::INFINITY, f64::min)
                    };
                    let misses: Vec<f64> = groups.iter().map(miss).collect();
                    (0..groups.len()).min_by(|a, b| misses[*a].total_cmp(&misses[*b]))
                } else {
                    Some(0)
                };
                if let Some(g) = nearest.and_then(|i| groups.get_mut(i)) {
                    g.faces.push((id, face));
                }
            }
            out.extend(groups.into_iter().filter(|g| !g.faces.is_empty()));
        }
        out
    }

    /// Geht vom Körper `r` mit der Wand `tag` zurück bis zum Schritt `origin`; `after` ist, was nach
    /// `r` noch kam. `seen` merkt sich, was schon besucht ist: Wege, die sich an einem Schritt
    /// trennen und davor wieder treffen, zählen einmal.
    fn trace(
        &mut self,
        r: BodyRef,
        tag: &FaceTag,
        origin: FeatureId,
        after: DMat4,
        seen: &mut HashSet<Visit>,
        out: &mut Vec<Path>,
    ) {
        let at = after.to_cols_array().map(f64::to_bits);
        if !seen.insert((r, tag.clone(), at)) {
            return;
        }
        WALL_VISITS.with(|c| c.set(c.get() + 1));
        if self
            .doc
            .body(r)
            .is_none_or(|s| tagged(s, tag).next().is_none())
        {
            return;
        }
        if r.feature == origin {
            out.push(Path {
                home: r,
                tag: tag.clone(),
                placed: after,
            });
            return;
        }
        let Some(f) = self.doc.feature(r.feature) else {
            return;
        };
        if let FeatureKind::CopyBodies(c) = &f.kind {
            if let (Some(source), Some((role, from))) =
                (c.bodies().nth(r.index), copied_from(&tag.role))
            {
                let before = FaceTag {
                    origin: from,
                    role: role.to_string(),
                };
                self.trace(source, &before, origin, after, seen, out);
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
                self.trace(before, tag, origin, after * step, seen, out);
            }
            return;
        }
        // Alle anderen Schritte lassen die Wand, wo sie ist.
        if let FeatureKind::Combine(c) = &f.kind
            && let Some((number, role)) = kept_tool(&tag.role).filter(|_| tag.origin == f.id.0)
        {
            for (tool, before) in self.kept_walls(c, number, role) {
                self.trace(tool, &before, origin, after, seen, out);
            }
            return;
        }
        for before in self.sources(r) {
            self.trace(before, tag, origin, after, seen, out);
        }
    }

    /// Die Körper, aus denen `r` in seinem Schritt entstanden sein kann: der eigene Platz, bei der
    /// Vereinigung auch die darin aufgegangenen. Beim Abziehen zählt nur das Ziel: Was vom Werkzeug
    /// bleibt, ist die Gegenseite seiner Wand. Eine Schnittmenge hat Wände von allen.
    fn sources(&mut self, r: BodyRef) -> Vec<BodyRef> {
        let doc = self.doc;
        let Some(f) = doc.feature(r.feature) else {
            return Vec::new();
        };
        match &f.kind {
            FeatureKind::Boolean {
                target,
                op: BoolOp::Difference,
                ..
            } => return vec![*target],
            FeatureKind::Combine(c) if c.op == BoolOp::Intersection => return c.consumed(),
            _ => {}
        }
        let own = match doc.owner_of(r) {
            Some(Owner::Participant(own)) => Some(own),
            Some(Owner::Piece(_)) => self.piece_source(r),
            None => None,
        };
        let Some(own) = own else {
            return doc.consumed_by(r.feature);
        };
        let mut out = vec![own];
        let joined = |res: &&FeatureResult| {
            let place = res.joined.and_then(|i| res.participants.get(i));
            place == Some(&own)
        };
        if let Some(res) = f.result.as_ref().filter(joined) {
            out.extend(&res.absorbed);
        }
        out
    }

    /// Der Körper, von dem das abgetrennte Stück `r` stammt (aus seiner Kennung).
    fn piece_source(&mut self, r: BodyRef) -> Option<BodyRef> {
        let doc = self.doc;
        let res = doc.feature(r.feature)?.result.as_ref()?;
        let from = self.pieces.entry(r.feature).or_insert_with(|| {
            let owners: Vec<_> = res.participants.iter().map(|p| doc.body_key(*p)).collect();
            let places = piece_owners(r.feature, &owners, &res.piece_keys);
            let body = |i: Option<usize>| i.map(|i| res.participants[i]);
            places.into_iter().map(body).collect()
        });
        *from.get(r.index.checked_sub(res.participants.len())?)?
    }

    /// Die Wände des behaltenen Werkzeugs `number`, von denen die Schnittfläche `role` stammen kann:
    /// Ihre Marke nennt nur die Rolle, nicht die Herkunft. Beim Abziehen keine ([`Self::sources`]).
    fn kept_walls(&self, c: &CombineSpec, number: usize, role: &str) -> Vec<(BodyRef, FaceTag)> {
        let tool = number.checked_sub(1).and_then(|i| c.tools.get(i));
        let Some((tool, solid)) = tool.and_then(|t| Some((*t, self.doc.body(*t)?))) else {
            return Vec::new();
        };
        let mut out: Vec<(BodyRef, FaceTag)> = Vec::new();
        if c.op == BoolOp::Difference {
            return out;
        }
        for tag in solid.faces.iter().filter_map(|(_, f)| f.tag.as_ref()) {
            if tag.role == role && !out.iter().any(|(_, t)| t == tag) {
                out.push((tool, tag.clone()));
            }
        }
        out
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
        for p in tagged(wall, mark).flat_map(|(_, f)| rim(wall, f)) {
            let (lo, hi) = bounds.unwrap_or((p, p));
            bounds = Some((lo.min(p), hi.max(p)));
        }
        let (Some((lo, hi)), Some(surface)) =
            (bounds, tagged(wall, mark).next().map(|(_, f)| &f.surface))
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
) -> impl Iterator<Item = (Id<Face>, &'s Face)> + use<'s, 't> {
    solid
        .faces
        .iter()
        .filter(move |(_, f)| f.tag.as_ref() == Some(tag))
}

/// Kann `tag` auf die Marke `mark` zurückgehen: sie selbst, eine Kopie davon (auch einer Kopie) oder
/// die Schnittfläche eines behaltenen Werkzeugs („Kombinieren“)? Dort fehlt die Herkunft; ob es
/// stimmt, zeigt erst der Weg zurück. `mark` kann schon selbst so eine Marke sein.
fn may_descend(tag: &FaceTag, mark: &FaceTag) -> bool {
    let mut start = Some((tag.role.as_str(), Some(tag.origin)));
    while let Some((role, origin)) = start {
        let mut at = Some((role, origin));
        while let Some((role, origin)) = at {
            if role == mark.role && origin.is_none_or(|o| o == mark.origin) {
                return true;
            }
            at = copied_from(role).map(|(before, from)| (before, origin.map(|_| from)));
        }
        start = kept_tool(role).map(|(_, rest)| (rest, None));
    }
    false
}
