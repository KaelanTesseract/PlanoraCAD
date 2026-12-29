//! Wo die Wand einer Bohrung oder eines Schritts „Gewinde“ heute steckt (TP 9 mit TP 11): Welche
//! Körper tragen sie, und welchen Weg sind sie seit diesem Schritt gegangen? Verschieben,
//! Ausrichten und Maßstab bewegen die Wand mit ihrem Körper, eine Kopie hat ihre eigene.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use planora_kernel::{BoolOp, Face, FaceTag, Id, Solid, Surface, copied_from, copy_slot};
use planora_math::{DMat4, DVec3, Frame, Tolerance};

use crate::combine::{Owner, piece_owners};
use crate::combine_step::{CombineSpec, kept_tool};
use crate::model::{BodyRef, Document, Feature, FeatureId, FeatureKind};
use crate::pattern::places::{CopyPlace, CopySource, copy_places};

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

/// Der Weg einer Wand von einem früheren Körper bis zum untersuchten.
#[derive(Clone, Copy)]
struct Way {
    placed: DMat4,
    /// Gespiegelt, aber neu geschnitten: Das Gewinde behält seine Gangrichtung.
    keeps_hand: bool,
    copied: Option<Copied>,
}

/// Wie eine Anordnung oder Spiegelung von Arbeitsschritten oder Flächen die Wand kopiert hat.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Copied {
    /// Der Schritt ist an der Kopie neu gerechnet.
    Again,
    /// Die Flächen sind kopiert und wachsen mit dem Körper.
    AsFaces,
}

impl Way {
    const NONE: Way = Way {
        placed: DMat4::IDENTITY,
        keeps_hand: false,
        copied: None,
    };

    /// Der Weg, der davor noch die Bewegung `step` enthält.
    fn after(self, step: DMat4) -> Way {
        Way {
            placed: self.placed * step,
            ..self
        }
    }
}

/// Eine Wand in einem früheren Körper und der Weg von dort bis zum untersuchten.
struct Path {
    home: BodyRef,
    /// Marke der Wand dort.
    tag: FaceTag,
    way: Way,
    /// Flächen im untersuchten Körper, die diesen Weg gegangen sein können.
    faces: HashSet<Id<Face>>,
}

/// Alle Wege einer Wand zurück durch den Verlauf, nach dem Schritt des früheren Körpers geordnet.
type Lineage = HashMap<FeatureId, Vec<Path>>;

/// Flächen einer Wand in einem späteren Körper, die denselben Weg gegangen sind.
pub(crate) struct WallGroup<'a> {
    /// Abbildung vom Stand des Schritts in den Körper.
    pub(crate) placed: DMat4,
    /// `placed` spiegelt, das Gewinde behält aber seine Gangrichtung.
    pub(crate) keeps_hand: bool,
    pub(crate) copied: Option<Copied>,
    /// Die Körper des Schritts, aus denen die Flächen stammen (mehrere, wenn getrennte Stücke
    /// wieder vereinigt sind).
    pub(crate) homes: Vec<BodyRef>,
    pub(crate) faces: Vec<(Id<Face>, &'a Face)>,
    /// Zu jeder Fläche die Achse am Stand des Schritts, auf die sie zurückgeht (Platz in `axes`).
    /// Fehlt am Stand des Schritts jede Wand, ist es leer.
    at: Vec<usize>,
    axes: Vec<Axis>,
}

impl<'a> WallGroup<'a> {
    /// Die Flächen, die auf die Wand mit der Achse von `frame` zurückgehen: Nach „Kombinieren“ mit
    /// behaltenem Werkzeug können mehrere Wände dieselbe Marke tragen. Gezählt wird die Achse am
    /// Stand des Schritts; danach darf sie wandern (eine Rundung folgt ihren Seiten).
    pub(crate) fn on_axis(&self, frame: &Frame, tol: &Tolerance) -> Vec<(Id<Face>, &'a Face)> {
        let own = Axis::of(frame);
        let on = |(_, i): &(_, &usize)| self.axes[**i].same(&own, tol);
        let faces = self.faces.iter().zip(&self.at);
        faces.filter(on).map(|(f, _)| *f).collect()
    }
}

/// Besuchter Körper mit Marke und Abbildung danach (deren Bits).
type Visit = (BodyRef, FaceTag, [u64; 16], bool, Option<Copied>);

/// Wand eines behaltenen Werkzeugs: sein Körper und die Marke dort.
type ToolWall = (BodyRef, FaceTag);

/// Sucht solche Wände in späteren Körpern; merkt sich die Abbildung je Schritt.
pub(crate) struct Walls<'a> {
    doc: &'a Document,
    /// Abbildung der Schritte, die Körper bewegen oder strecken; `None`, wenn sie sich nicht
    /// berechnen lässt.
    steps: HashMap<FeatureId, Option<DMat4>>,
    /// Lagen der Anordnungen und Spiegelungen.
    places: HashMap<FeatureId, Rc<HashMap<usize, CopyPlace>>>,
    /// Je Schritt der Körper, von dem jedes abgetrennte Stück stammt (`None`: steht nicht fest).
    pieces: HashMap<FeatureId, Vec<Option<BodyRef>>>,
    /// Die Wege je Körper und Marke; alle Gewinde dort lesen daraus.
    lineages: HashMap<(BodyRef, FaceTag), Rc<Lineage>>,
    /// Ergebnisse von [`Walls::of`]: Gleichnamige Wände fragen mehrfach dasselbe.
    found: HashMap<(BodyRef, FeatureId, FaceTag), Rc<Vec<WallGroup<'a>>>>,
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
            found: HashMap::new(),
            steps: HashMap::new(),
            places: HashMap::new(),
            pieces: HashMap::new(),
        }
    }

    /// Die Flächen im Körper `r`, die auf die Wand `mark` am Stand des Schritts `step` zurückgehen,
    /// je Lage eine Gruppe.
    pub(crate) fn of(
        &mut self,
        r: BodyRef,
        step: FeatureId,
        mark: &FaceTag,
    ) -> Rc<Vec<WallGroup<'a>>> {
        let key = (r, step, mark.clone());
        if let Some(known) = self.found.get(&key) {
            return known.clone();
        }
        let new = Rc::new(self.search(r, step, mark));
        self.found.insert(key, new.clone());
        new
    }

    fn search(&mut self, r: BodyRef, step: FeatureId, mark: &FaceTag) -> Vec<WallGroup<'a>> {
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
                let shapes = self.shapes(p.home, mark);
                let same = |g: &WallGroup| {
                    g.placed.abs_diff_eq(p.way.placed, SAME_PLACE)
                        && (g.keeps_hand, g.copied) == (p.way.keeps_hand, p.way.copied)
                };
                match groups.iter().position(same) {
                    Some(i) => {
                        groups[i].homes.push(p.home);
                        walls[i].0.extend(&p.faces);
                        for shape in shapes {
                            self.add_shape(&mut walls[i].1, shape);
                        }
                    }
                    None => {
                        groups.push(WallGroup {
                            placed: p.way.placed,
                            keeps_hand: p.way.keeps_hand,
                            copied: p.way.copied,
                            homes: vec![p.home],
                            faces: Vec::new(),
                            at: Vec::new(),
                            axes: Vec::new(),
                        });
                        walls.push((p.faces.clone(), shapes));
                    }
                }
            }
            for (id, face) in tagged(solid, &tag) {
                // Erst die Kopie hat hier gebohrt: Am Stand des Schritts gibt es keine Wand.
                for (g, _) in walls
                    .iter()
                    .enumerate()
                    .filter(|(_, (own, at_step))| at_step.is_empty() && own.contains(&id))
                {
                    groups[g].faces.push((id, face));
                }
                // Zwei Hälften derselben Wand können getrennt bewegt und dann vereinigt sein, und
                // am Stand des Schritts können mehrere Wände die Marke tragen: Jede Fläche gehört zu
                // dem Weg und der Wand, auf der sie dort liegt.
                let open: Vec<(usize, usize)> = (0..groups.len())
                    .filter(|g| walls[*g].0.contains(&id))
                    .flat_map(|g| (0..walls[g].1.len()).map(move |w| (g, w)))
                    .collect();
                let nearest = nearest(&open, |(g, w)| {
                    walls[*g].1[*w].miss(solid, face, groups[*g].placed.inverse())
                });
                if let Some((g, w)) = nearest {
                    groups[*g].faces.push((id, face));
                    groups[*g].at.push(*w);
                }
            }
            for (g, (_, shapes)) in groups.iter_mut().zip(walls) {
                g.axes = shapes.into_iter().map(|s| s.axis).collect();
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
        self.trace(r, tag, Way::NONE, faces, &mut walk);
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
        after: Way,
        mut faces: HashSet<Id<Face>>,
        walk: &mut Walk<'a>,
    ) {
        let at = after.placed.to_cols_array().map(f64::to_bits);
        let visit = (r, tag.clone(), at, after.keeps_hand, after.copied);
        let seen = walk.seen.entry(visit).or_default();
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
            way: after,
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
        if matches!(f.kind, FeatureKind::Pattern(_) | FeatureKind::Mirror(_))
            && tag.origin == f.id.0
        {
            self.trace_copy(f.id, tag, after, faces, walk);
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
                self.trace(before, tag, after.after(step), faces, walk);
            }
            return;
        }
        // Alle anderen Schritte lassen die Wand, wo sie ist.
        if let FeatureKind::Combine(c) = &f.kind
            && let Some((number, role)) = kept_tool(&tag.role).filter(|_| tag.origin == f.id.0)
        {
            let walls = self.kept_walls(c, number, role);
            for ((tool, before), faces) in self.share(walls, after.placed, &faces, walk.solid) {
                self.trace(tool, &before, after, faces, walk);
            }
            return;
        }
        for before in self.sources(r) {
            self.trace(before, tag, after, faces.clone(), walk);
        }
    }

    /// Geht von der Kopie `tag` des Schritts `id` („Anordnung“, „Spiegeln“) zum Original.
    fn trace_copy(
        &mut self,
        id: FeatureId,
        tag: &FaceTag,
        after: Way,
        faces: HashSet<Id<Face>>,
        walk: &mut Walk<'a>,
    ) {
        let Some((slot, role, origin)) = copy_slot(&tag.role) else {
            return;
        };
        let before = FaceTag {
            origin,
            role: role.to_string(),
        };
        let doc = self.doc;
        let places = self.places.entry(id);
        let places = places.or_insert_with(|| Rc::new(copy_places(doc, id)));
        let places = places.clone();
        let Some(place) = places.get(&slot) else {
            return;
        };
        let mut way = after.after(place.matrix);
        match &place.source {
            CopySource::Bodies { bodies, whole } => {
                if !whole {
                    way.copied = Some(Copied::AsFaces);
                }
                for r in bodies {
                    self.trace(*r, &before, way, faces.clone(), walk);
                }
            }
            CopySource::Steps(steps) => {
                way.keeps_hand ^= place.matrix.determinant() < 0.0;
                way.copied = way.copied.or(Some(Copied::Again));
                for step in steps {
                    self.trace_step(*step, &before, way, &faces, walk);
                }
            }
        }
    }

    /// Hält die Körper des kopierten Schritts `step` mit der Wand `tag` fest. Was davor war, zählt
    /// nicht: Nur gewählte Schritte haben eine Kopie.
    fn trace_step(
        &mut self,
        step: FeatureId,
        tag: &FaceTag,
        way: Way,
        faces: &HashSet<Id<Face>>,
        walk: &mut Walk<'a>,
    ) {
        let Some(f) = self.doc.feature(step) else {
            return;
        };
        if matches!(f.kind, FeatureKind::Pattern(_) | FeatureKind::Mirror(_)) {
            if tag.origin == step.0 {
                self.trace_copy(step, tag, way, faces.clone(), walk);
            }
            return;
        }
        let bodies = f.result.iter().flat_map(|r| r.bodies.iter().enumerate());
        let mut homes: Vec<usize> = bodies
            .filter(|(_, s)| tagged(s, tag).next().is_some())
            .map(|(i, _)| i)
            .collect();
        // Eine Bohrung neben dem Körper hat am Original keine Wand, die Kopie kann trotzdem treffen.
        if homes.is_empty() && tag.origin == step.0 && matches!(f.kind, FeatureKind::Hole(_)) {
            homes.push(0);
        }
        for index in homes {
            WALL_VISITS.with(|c| c.set(c.get() + 1));
            walk.out.entry(step).or_default().push(Path {
                home: BodyRef {
                    feature: step,
                    index,
                },
                tag: tag.clone(),
                way,
                faces: faces.clone(),
            });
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
        if let Some(res) = &f.result
            && let Some(place) = res.participants.iter().position(|p| *p == own)
        {
            let into = |a: &&BodyRef| res.heir_of(**a) == Some(place);
            out.extend(res.absorbed.iter().filter(into));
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
        let shapes: Vec<_> = out.iter().map(|((b, t), _)| self.shapes(*b, t)).collect();
        let places: Vec<usize> = (0..out.len()).collect();
        let back = after.inverse();
        for id in faces {
            let face = &solid.faces[*id];
            let miss = |i: &usize| {
                let misses = shapes[*i].iter().map(|w| w.miss(solid, face, back));
                misses.fold(f64::INFINITY, f64::min)
            };
            if let Some(i) = nearest(&places, miss) {
                out[*i].1.insert(*id);
            }
        }
        out
    }

    /// Die Wände mit der Marke `tag` im Körper `r`, je Achse eine.
    fn shapes(&self, r: BodyRef, tag: &FaceTag) -> Vec<Shape<'a>> {
        let doc = self.doc;
        let mut out = Vec::new();
        let Some(solid) = doc.body(r) else {
            return out;
        };
        for (_, face) in tagged(solid, tag) {
            let mut points = rim(solid, face);
            let Some(first) = points.next() else { continue };
            let grow = |(lo, hi): (DVec3, DVec3), p: DVec3| (lo.min(p), hi.max(p));
            let (lo, hi) = points.fold((first, first), grow);
            let axis = Axis::of(face.surface.frame());
            let surface = &face.surface;
            let shape = Shape {
                surface,
                axis,
                lo,
                hi,
            };
            self.add_shape(&mut out, shape);
        }
        out
    }

    /// Nimmt `new` in `shapes` auf; Stücke um dieselbe Achse sind eine Wand.
    fn add_shape(&self, shapes: &mut Vec<Shape<'a>>, new: Shape<'a>) {
        let tol = &self.doc.kernel.tolerance;
        match shapes.iter_mut().find(|s| s.axis.same(&new.axis, tol)) {
            Some(s) => (s.lo, s.hi) = (s.lo.min(new.lo), s.hi.max(new.hi)),
            None => shapes.push(new),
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
}

/// Eine Suche zurück ab dem Körper `solid`.
struct Walk<'a> {
    solid: &'a Solid,
    seen: HashMap<Visit, HashSet<Id<Face>>>,
    out: Lineage,
}

/// Achse einer Wand: ein Punkt darauf und ihre Richtung.
struct Axis {
    origin: DVec3,
    dir: DVec3,
}

impl Axis {
    fn of(frame: &Frame) -> Axis {
        Axis {
            origin: frame.origin,
            dir: frame.z,
        }
    }

    fn same(&self, other: &Axis, tol: &Tolerance) -> bool {
        self.dir.cross(other.dir).length() <= tol.angular
            && (other.origin - self.origin).cross(self.dir).length() <= tol.linear
    }
}

/// Trägerfläche, Achse und Hülle einer Wand.
struct Shape<'a> {
    surface: &'a Surface,
    axis: Axis,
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
