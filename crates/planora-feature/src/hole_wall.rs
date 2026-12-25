//! Wo die Wand einer Bohrung oder eines Schritts „Gewinde“ heute steckt (TP 9 mit TP 11): Welche
//! Körper tragen sie, und welchen Weg sind sie seit diesem Schritt gegangen? Verschieben,
//! Ausrichten und Maßstab bewegen die Wand mit ihrem Körper, eine Kopie hat ihre eigene.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use planora_kernel::{BoolOp, Face, FaceTag, Id, Solid, Surface, copied_from};
use planora_math::{DMat4, DVec3};

use crate::combine::{Owner, piece_owners};
use crate::combine_step::{CombineSpec, kept_tool};
use crate::model::{BodyRef, Document, Feature, FeatureId, FeatureKind, FeatureResult};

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

/// Eine Wand in einem früheren Körper und der Weg von dort bis zum untersuchten.
struct Path {
    home: BodyRef,
    /// Marke der Wand dort.
    tag: FaceTag,
    placed: DMat4,
    /// Flächen im untersuchten Körper, die diesen Weg gegangen sein können.
    faces: HashSet<Id<Face>>,
}

/// Alle Wege einer Wand zurück durch den Verlauf, nach dem Schritt des früheren Körpers geordnet.
type Lineage = HashMap<FeatureId, Vec<Path>>;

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

/// Wand eines behaltenen Werkzeugs: sein Körper und die Marke dort.
type ToolWall = (BodyRef, FaceTag);

/// Sucht solche Wände in späteren Körpern; merkt sich die Abbildung je Schritt.
pub(crate) struct Walls<'a> {
    doc: &'a Document,
    /// Abbildung der Schritte, die Körper bewegen oder strecken; `None`, wenn sie sich nicht
    /// berechnen lässt.
    steps: HashMap<FeatureId, Option<DMat4>>,
    /// Je Schritt der Körper, von dem jedes abgetrennte Stück stammt (`None`: steht nicht fest).
    pieces: HashMap<FeatureId, Vec<Option<BodyRef>>>,
    /// Die Wege je Körper und Marke; alle Gewinde dort lesen daraus.
    lineages: HashMap<(BodyRef, FaceTag), Rc<Lineage>>,
    /// Die Schritte bis zum ersten, der ein Gewinde anlegen kann: Weiter zurück fragt niemand.
    up_to_first: HashSet<FeatureId>,
}

impl<'a> Walls<'a> {
    pub(crate) fn new(doc: &'a Document) -> Walls<'a> {
        let makes = |f: &Feature| matches!(f.kind, FeatureKind::Hole(_) | FeatureKind::Thread(_));
        let all = doc.features();
        let first = all.iter().position(makes).map_or(all.len(), |i| i + 1);
        Walls {
            doc,
            up_to_first: all[..first].iter().map(|f| f.id).collect(),
            lineages: HashMap::new(),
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
            let lineage = self.lineage(r, solid, &tag);
            let own = lineage.get(&step).into_iter().flatten();
            let paths: Vec<&Path> = own.filter(|p| p.tag == *mark).collect();
            let mut groups: Vec<WallGroup<'a>> = Vec::new();
            // Je Gruppe die Flächen, die zu ihr gehören können, und die Wände am Stand des Schritts.
            let mut walls: Vec<(HashSet<Id<Face>>, Vec<Shape<'a>>)> = Vec::new();
            for p in paths {
                let shape = self.shape(p.home, mark);
                match groups
                    .iter()
                    .position(|g| g.placed.abs_diff_eq(p.placed, SAME_PLACE))
                {
                    Some(i) => {
                        groups[i].homes.push(p.home);
                        walls[i].0.extend(&p.faces);
                        walls[i].1.extend(shape);
                    }
                    None => {
                        groups.push(WallGroup {
                            placed: p.placed,
                            homes: vec![p.home],
                            faces: Vec::new(),
                        });
                        walls.push((p.faces.clone(), shape.into_iter().collect()));
                    }
                }
            }
            for (id, face) in tagged(solid, &tag) {
                // Zwei Hälften derselben Wand können getrennt bewegt und dann vereinigt sein:
                // Jede Fläche gehört zu dem Weg, der sie auf ihre Wand am Stand des Schritts führt.
                let open: Vec<usize> = (0..groups.len())
                    .filter(|i| walls[*i].0.contains(&id))
                    .collect();
                let nearest = nearest(&open, |i| {
                    let back = groups[*i].placed.inverse();
                    let misses = walls[*i].1.iter().map(|w| w.miss(solid, face, back));
                    misses.fold(f64::INFINITY, f64::min)
                });
                if let Some(i) = nearest {
                    groups[*i].faces.push((id, face));
                }
            }
            out.extend(groups.into_iter().filter(|g| !g.faces.is_empty()));
        }
        out
    }

    /// Die Wege der Wand `tag` im Körper `r` zurück; je Körper und Marke einmal berechnet.
    fn lineage(&mut self, r: BodyRef, solid: &'a Solid, tag: &FaceTag) -> Rc<Lineage> {
        let key = (r, tag.clone());
        if let Some(known) = self.lineages.get(&key) {
            return known.clone();
        }
        let mut walk = Walk {
            solid,
            seen: HashMap::new(),
            out: HashMap::new(),
        };
        let faces = tagged(solid, tag).map(|(id, _)| id).collect();
        self.trace(r, tag, DMat4::IDENTITY, faces, &mut walk);
        let done = Rc::new(walk.out);
        self.lineages.insert(key, done.clone());
        done
    }

    /// Geht vom Körper `r` mit der Wand `tag` zurück durch den Verlauf und hält jeden Körper fest,
    /// der sie trägt; `after` ist, was nach `r` noch kam, `faces` sind die Flächen, die den Weg bis
    /// hierher gegangen sein können. `walk.seen` merkt sich, was schon besucht ist: Wege, die sich
    /// an einem Schritt trennen und davor wieder treffen, zählen einmal.
    fn trace(
        &mut self,
        r: BodyRef,
        tag: &FaceTag,
        after: DMat4,
        mut faces: HashSet<Id<Face>>,
        walk: &mut Walk<'a>,
    ) {
        let at = after.to_cols_array().map(f64::to_bits);
        let seen = walk.seen.entry((r, tag.clone(), at)).or_default();
        faces.retain(|f| seen.insert(*f));
        if faces.is_empty() {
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
        walk.out.entry(r.feature).or_default().push(Path {
            home: r,
            tag: tag.clone(),
            placed: after,
            faces: faces.clone(),
        });
        if self.up_to_first.contains(&r.feature) {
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
                self.trace(source, &before, after, faces, walk);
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
                self.trace(before, tag, after * step, faces, walk);
            }
            return;
        }
        // Alle anderen Schritte lassen die Wand, wo sie ist.
        if let FeatureKind::Combine(c) = &f.kind
            && let Some((number, role)) = kept_tool(&tag.role).filter(|_| tag.origin == f.id.0)
        {
            let walls = self.kept_walls(c, number, role);
            for ((tool, before), faces) in self.share(walls, after, &faces, walk.solid) {
                self.trace(tool, &before, after, faces, walk);
            }
            return;
        }
        for before in self.sources(r) {
            self.trace(before, tag, after, faces.clone(), walk);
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
    fn kept_walls(&self, c: &CombineSpec, number: usize, role: &str) -> Vec<ToolWall> {
        let tool = number.checked_sub(1).and_then(|i| c.tools.get(i));
        let Some((tool, solid)) = tool.and_then(|t| Some((*t, self.doc.body(*t)?))) else {
            return Vec::new();
        };
        let mut out: Vec<ToolWall> = Vec::new();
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

    /// Verteilt `faces` auf die gleichnamigen Wände `walls` eines Werkzeugs: jede zu der, auf der
    /// sie nach dem Weg `after` zurück liegt.
    fn share(
        &self,
        walls: Vec<ToolWall>,
        after: DMat4,
        faces: &HashSet<Id<Face>>,
        solid: &Solid,
    ) -> Vec<(ToolWall, HashSet<Id<Face>>)> {
        let mut out: Vec<_> = walls.into_iter().map(|w| (w, HashSet::new())).collect();
        if let [(_, all)] = &mut out[..] {
            all.extend(faces);
            return out;
        }
        let shapes: Vec<_> = out.iter().map(|((b, t), _)| self.shape(*b, t)).collect();
        let places: Vec<usize> = (0..out.len()).collect();
        let back = after.inverse();
        for id in faces {
            let face = &solid.faces[*id];
            let miss = |i: &usize| {
                let shape = shapes[*i].as_ref();
                shape.map_or(f64::INFINITY, |w| w.miss(solid, face, back))
            };
            if let Some(i) = nearest(&places, miss) {
                out[*i].1.insert(*id);
            }
        }
        out
    }

    /// Form der Wand `tag` im Körper `r`.
    fn shape(&self, r: BodyRef, tag: &FaceTag) -> Option<Shape<'a>> {
        let doc = self.doc;
        let solid = doc.body(r)?;
        let surface = &tagged(solid, tag).next()?.1.surface;
        let mut points = tagged(solid, tag).flat_map(|(_, f)| rim(solid, f));
        let first = points.next()?;
        let grow = |(lo, hi): (DVec3, DVec3), p: DVec3| (lo.min(p), hi.max(p));
        let (lo, hi) = points.fold((first, first), grow);
        Some(Shape { surface, lo, hi })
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
}

/// Eine Suche zurück ab dem Körper `solid`.
struct Walk<'a> {
    solid: &'a Solid,
    seen: HashMap<Visit, HashSet<Id<Face>>>,
    out: Lineage,
}

/// Trägerfläche und Hülle einer Wand.
struct Shape<'a> {
    surface: &'a Surface,
    lo: DVec3,
    hi: DVec3,
}

impl Shape<'_> {
    /// Wie weit liegt der Rand von `face` nach dem Weg `back` zurück neben der Wand? Größter Abstand
    /// der Ecken zur Trägerfläche und zur Hülle.
    fn miss(&self, solid: &Solid, face: &Face, back: DMat4) -> f64 {
        rim(solid, face)
            .map(|p| {
                let p = back.transform_point3(p);
                self.surface.implicit(p).abs() + p.distance(p.clamp(self.lo, self.hi))
            })
            .fold(0.0, f64::max)
    }
}

/// Der Eintrag mit dem kleinsten Abstand; bei nur einem ohne Rechnung.
fn nearest<T>(items: &[T], miss: impl Fn(&T) -> f64) -> Option<&T> {
    if items.len() <= 1 {
        return items.first();
    }
    let misses = items.iter().map(|i| (i, miss(i)));
    misses.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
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
