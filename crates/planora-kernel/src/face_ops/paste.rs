//! Flächen kopieren und einsetzen (TP 12, Etappe 4), wie Fusions Flächenmuster: Aus
//! zusammenhängenden Flächen wird ein geschlossener Körper, Tasche oder Zapfen. Über seine offenen
//! Ränder hinaus verlängert, passt er an jeder Lage auf einen anders geformten Untergrund.
//!
//! Regeln und Messwerte: Plan `2026-12-28-tp12-etappe4.md`.

use super::cutter::Cutter;
use super::detail::{Detail, Details, radius_of};
use super::edit::{FaceChange, FaceEdit, ReplaceTarget, edit_faces, replace_with};
use super::error::FaceOpError;
use super::split_body::split_body;
use crate::blend::topo::outward_normal;
use crate::blend::{BlendEdge, BlendKind, BlendRequest, blend};
use crate::boolean::{BoolOp, BooleanError, boolean, face_box, face_geom, face_probe_point};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::lumps::{copy_shells, split_lumps};
use crate::primitives::make_box;
use crate::topology::{Edge, Face, FaceTag, Loop, Solid, edge_uses};
use crate::validate::validate_with;
use planora_math::{DMat4, DVec3, Frame, Tolerance};
use std::collections::{HashMap, HashSet};

/// Vorläufige Herkunft der Flächen des Werkzeugs. Kein Feature hat sie.
const MARK: u64 = u64::MAX - 1;
/// Rolle der Deckel an offenen Rändern.
const LID: &str = "lid";
/// Rolle des Hilfsquaders um das Negativ des Körpers.
const ROOM: &str = "room";
/// Eine Kegelspitze bleibt um diesen Anteil vor dem Deckel stehen.
const BEFORE_APEX: f64 = 0.999;
/// Ab diesem Kosinus liegt eine Fläche quer zur Richtung eines Deckels.
const ACROSS: f64 = 0.7;
/// So weit hinter einer Rundung (als Vielfaches ihrer Tiefe) wird ihr Deckel abgeschnitten.
const PAST_ROUND: f64 = 1.05;
/// Proben je Kante.
const RIM_STEPS: usize = 16;
/// Ab diesem Kosinus zwischen Achse und Deckel wird längs der Achse verlängert.
const ALONG_AXIS: f64 = 0.2;

/// Flächen, die sich eine Kante teilen, je Gruppe zusammen. Alle Flächen des Körpers sind immer eine
/// Gruppe, auch wenn ein Hohlraum für sich steht.
pub fn face_groups(solid: &Solid, faces: &[Id<Face>]) -> Vec<Vec<Id<Face>>> {
    let mut near: HashMap<Id<Face>, Vec<Id<Face>>> = HashMap::new();
    for uses in edge_uses(solid) {
        for (a, ..) in &uses {
            for (b, ..) in &uses {
                near.entry(*a).or_default().push(*b);
            }
        }
    }
    let mut left: Vec<Id<Face>> = Vec::new();
    for f in faces {
        if !left.contains(f) {
            left.push(*f);
        }
    }
    if left.len() == solid.faces.len() {
        return vec![left];
    }
    let mut out = Vec::new();
    while !left.is_empty() {
        let mut group = vec![left.remove(0)];
        let mut next = 0;
        while let Some(f) = group.get(next) {
            let touching = near.get(f).cloned().unwrap_or_default();
            let (with, rest) = left.into_iter().partition(|g| touching.contains(g));
            left = rest;
            group.extend::<Vec<_>>(with);
            next += 1;
        }
        out.push(group);
    }
    out
}

/// Beschreibt eine gespiegelte Fläche wieder so wie das Original. Der Kern hält Rahmen
/// rechtshändig und dreht dafür beim Spiegeln z um. Fläche und Außenseite bleiben hier gleich, aber
/// z zeigt wie beim Original; nur dann erkennt „Verbinden“ bündige Flächen als eine.
pub fn upright(face: &mut Face) {
    let turned = |f: &Frame, angle: f64| {
        let (sin, cos) = angle.sin_cos();
        let x = f.x * cos + f.y * sin;
        Frame {
            origin: f.origin,
            x,
            y: x.cross(f.z),
            z: -f.z,
        }
    };
    // Der Winkel läuft danach andersherum; der Bereich beginnt wie üblich bei 0.
    let end = face.patch.map_or(0.0, |p| p.u1);
    match &mut face.surface {
        Surface::Plane { frame } => {
            *frame = turned(frame, 0.0);
            face.same_sense = !face.same_sense;
            return;
        }
        Surface::Cylinder { frame, .. } => *frame = turned(frame, end),
        Surface::Cone { frame, slope, .. } => {
            *frame = turned(frame, end);
            *slope = -*slope;
        }
        _ => return,
    }
    if let Some(p) = &mut face.patch {
        (p.u0, p.u1) = (0.0, p.u1 - p.u0);
        (p.v0, p.v1) = (-p.v1, -p.v0);
    }
}

/// Der Körper an der Lage `motion`; gespiegelt mit Flächen wie beim Original.
fn moved(s: &Solid, motion: &DMat4) -> Result<Solid, FaceOpError> {
    let mut out = s
        .transformed(motion)
        .map_err(|e| FaceOpError::Unsupported(e.to_string()))?;
    if motion.determinant() < 0.0 {
        for f in face_ids(&out) {
            upright(&mut out.faces[f]);
        }
    }
    Ok(out)
}

/// Wohin ein offener Rand verlängert wird.
#[derive(Clone, Copy, Debug)]
enum Way {
    /// Aus dem Werkzeug heraus, von diesem Punkt an.
    Straight { from: DVec3, dir: DVec3 },
    /// Ein Ring um eine Achse, nach außen oder innen.
    Ring,
}

/// Rundung am offenen Rand: Sie entsteht am neuen Rand noch einmal.
#[derive(Clone, Debug)]
struct RimRound {
    /// Stützfläche in der Gruppe.
    wall: FaceTag,
    /// Marke der Rundung selbst.
    own: FaceTag,
    radius: f64,
    /// Außennormale des Nachbarn: unterscheidet die beiden Enden einer Wand.
    side: DVec3,
}

#[derive(Clone, Debug)]
enum Shape {
    /// Alle Flächen des Körpers: Die Kopie ist ein neuer Körper.
    Whole(Solid),
    Tool {
        cut: bool,
        /// Bis zum alten Rand, samt Rundungen.
        short: Solid,
        /// Ohne die Randrundungen, falls es welche gibt: Ihre Flächen berühren den Untergrund nur
        /// tangential, das lässt sich nicht verrechnen.
        core: Option<Box<Solid>>,
        /// Verlängert; `None`: Das ging nicht.
        long: Option<Box<Solid>>,
        ways: Vec<Way>,
        rounds: Vec<RimRound>,
        /// Richtungen der offenen Ränder ohne Rundung.
        sharp: Vec<DVec3>,
    },
}

/// Kopierte Flächen als Werkzeug.
#[derive(Clone, Debug)]
pub struct PasteTool {
    shape: Shape,
    /// Marken der Quellflächen; das Werkzeug trägt solange ihre Nummern.
    tags: Vec<FaceTag>,
}

/// Was an einer Lage abzuziehen oder zu verbinden ist.
#[derive(Clone, Debug)]
pub struct Fitted {
    pub cut: bool,
    pub tools: Vec<Solid>,
}

/// Macht aus einer Gruppe ([`face_groups`]) ein Werkzeug, das an allen Lagen `places` reicht.
pub fn paste_tool(
    solid: &Solid,
    group: &[Id<Face>],
    places: &[DMat4],
    tol: &Tolerance,
) -> Result<PasteTool, FaceOpError> {
    if group.is_empty() || group.iter().any(|f| solid.faces.get(*f).is_none()) {
        return Err(FaceOpError::NotPatternable);
    }
    let mut source = Source::new(solid, group, tol);
    let tags = source.tags.clone();
    if group.len() == solid.faces.len() {
        let shape = Shape::Whole(source.solid);
        return Ok(PasteTool { shape, tags });
    }
    for cut in [true, false] {
        let Some(short) = source.closed(cut, tol) else {
            continue;
        };
        let reach = reach(solid, places, tol);
        let shape = source.lengthened(cut, short, reach, tol);
        return Ok(PasteTool { shape, tags });
    }
    Err(FaceOpError::NotPatternable)
}

/// So weit muss ein Rand höchstens wandern: über den Körper hinaus, auch von der fernsten Lage aus.
fn reach(solid: &Solid, places: &[DMat4], tol: &Tolerance) -> f64 {
    let (lo, hi) = extent(solid, tol);
    let middle = (lo + hi) * 0.5;
    let far = places
        .iter()
        .map(|m| m.transform_point3(middle).distance(middle))
        .fold(0.0, f64::max);
    2.0 * (hi - lo).length() + far
}

fn extent(s: &Solid, tol: &Tolerance) -> (DVec3, DVec3) {
    let boxes = s.faces.iter().map(|(f, _)| face_box(&face_geom(s, f), tol));
    boxes.fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), (a, b)| (lo.min(a), hi.max(b)),
    )
}

fn face_ids(s: &Solid) -> Vec<Id<Face>> {
    s.faces.iter().map(|(id, _)| id).collect()
}

fn own_tag(role: String) -> FaceTag {
    FaceTag { origin: MARK, role }
}

/// Nummer der Quellfläche einer Werkzeugfläche.
fn number(tag: Option<&FaceTag>) -> Option<usize> {
    tag.filter(|t| t.origin == MARK)?.role.parse().ok()
}

fn is_lid(f: &Face) -> bool {
    f.tag
        .as_ref()
        .is_some_and(|t| t.origin == MARK && t.role == LID)
}

#[derive(Clone, Copy, PartialEq)]
enum Bend {
    Convex,
    Concave,
    Smooth,
}

/// Kante, Fläche der Gruppe, Nachbar und wie das Material dort steht.
type Rim = (Id<Edge>, Id<Face>, Id<Face>, Bend);

type Faces = Vec<Id<Face>>;

/// Der Körper mit nummerierten Flächen und die Ränder der Gruppe.
struct Source {
    solid: Solid,
    tags: Vec<FaceTag>,
    group: HashSet<Id<Face>>,
    /// Kanten zwischen Gruppe und Nachbar.
    rims: Vec<Rim>,
    details: Details,
}

impl Source {
    fn new(solid: &Solid, group: &[Id<Face>], tol: &Tolerance) -> Source {
        let mut own = solid.clone();
        let mut tags = Vec::new();
        for id in face_ids(solid) {
            let old = own.faces[id].tag.replace(own_tag(id.index().to_string()));
            tags.push(old.unwrap_or(FaceTag {
                origin: 0,
                role: String::new(),
            }));
        }
        let group: HashSet<Id<Face>> = group.iter().copied().collect();
        let mut rims = Vec::new();
        for (i, uses) in edge_uses(solid).iter().enumerate() {
            let mut sides: Vec<Id<Face>> = uses.iter().map(|(f, ..)| *f).collect();
            sides.sort_by_key(|f| !group.contains(f));
            if let [a, b] = sides[..]
                && group.contains(&a)
                && !group.contains(&b)
            {
                let e = solid.edges.nth(i);
                rims.push((e, a, b, bend(solid, e, a)));
            }
        }
        Source {
            details: Details::find(solid, tol),
            solid: own,
            tags,
            group,
            rims,
        }
    }

    /// Die Nachbarn an offenen Rändern und die, die das Werkzeug abschließen. `None`: So herum hat
    /// die Gruppe keinen offenen Rand, oder eine Rundung endet mittendrin.
    fn neighbours(&self, cut: bool) -> Option<(Faces, Faces)> {
        let (mut open, mut closing) = (Vec::new(), Vec::new());
        for (_, own, other, bend) in &self.rims {
            let opens = match bend {
                Bend::Convex => cut,
                Bend::Concave => !cut,
                Bend::Smooth if self.details.is_round(*own) => true,
                Bend::Smooth => return None,
            };
            let list = if opens { &mut open } else { &mut closing };
            if !list.contains(other) {
                list.push(*other);
            }
        }
        // Eine Rundung liegt außen am Zapfen hohl und an der Tasche erhaben.
        let fits = self
            .rims
            .iter()
            .all(|(_, own, _, bend)| *bend != Bend::Smooth || self.is_hollow(*own) != Some(cut));
        (fits && (!open.is_empty() || !self.rims.is_empty() && cut)).then_some((open, closing))
    }

    /// Krümmt sich die Fläche zum Material hin?
    fn is_hollow(&self, f: Id<Face>) -> Option<bool> {
        let Some(Detail::Round { center, .. }) = self.details.get(f) else {
            return None;
        };
        let face = &self.solid.faces[f];
        let (u, v) = face.surface.project(*center);
        let p = face.surface.point(u, v);
        Some(outward_normal(face, p).dot(*center - p) > 0.0)
    }

    /// Das Werkzeug bis zum alten Rand; `None`: Die Flächen bilden so herum keines.
    fn closed(&mut self, cut: bool, tol: &Tolerance) -> Option<Solid> {
        let gaps = self.gaps(cut);
        if !gaps.is_empty() {
            let all = self.rims.clone();
            self.rims.retain(|r| !gaps.contains(&r.0));
            let whole = self.neighbours(cut).and_then(|(open, closing)| {
                if open.is_empty() {
                    return None;
                }
                self.capped(cut, &open, &closing, &gaps, tol)
                    .or_else(|| self.cut_free(cut, &open, &closing, &gaps, tol))
            });
            if whole.is_some() {
                return whole;
            }
            self.rims = all;
        }
        let (open, closing) = self.neighbours(cut)?;
        if open.is_empty() {
            return None;
        }
        let none = HashSet::new();
        self.capped(cut, &open, &closing, &none, tol)
            .or_else(|| self.cut_free(cut, &open, &closing, &none, tol))
    }

    /// Kanten von Löchern in ebenen Flächen der Gruppe, hinter denen es offen weitergeht: der
    /// Durchbruch im Boden einer Tasche, der Fuß eines Aufsatzes auf dem Zapfen. In der Kopie
    /// ist die Fläche dort zu.
    fn gaps(&self, cut: bool) -> HashSet<Id<Edge>> {
        let opens = if cut { Bend::Convex } else { Bend::Concave };
        let mut out = HashSet::new();
        for f in &self.group {
            let face = &self.solid.faces[*f];
            if !matches!(face.surface, Surface::Plane { .. }) {
                continue;
            }
            for lp in &face.inner {
                let open = |e: Id<Edge>| self.rims.iter().any(|r| r.0 == e && r.3 == opens);
                if lp.half_edges.iter().all(|h| open(h.edge)) {
                    out.extend(lp.half_edges.iter().map(|h| h.edge));
                }
            }
        }
        out
    }

    /// Gruppe und Nachbarn, die offenen Ringe mit den Trägern ihrer Nachbarn gedeckelt. Geht nur,
    /// wenn jeder offene Rand ein Loch im Nachbarn ist. Die Löcher `gaps` entfallen.
    fn capped(
        &self,
        cut: bool,
        open: &[Id<Face>],
        closing: &[Id<Face>],
        gaps: &HashSet<Id<Edge>>,
        tol: &Tolerance,
    ) -> Option<Solid> {
        let s = &self.solid;
        let set: HashSet<Id<Face>> = self.group.iter().chain(closing).copied().collect();
        if open.iter().any(|f| set.contains(f)) {
            return None;
        }
        let mut lids: Vec<(Id<Face>, Loop)> = Vec::new();
        let mut bare: HashSet<Id<Edge>> = HashSet::new();
        for (i, uses) in edge_uses(s).iter().enumerate() {
            if gaps.contains(&s.edges.nth(i)) {
                continue;
            }
            let inside = uses.iter().filter(|(f, ..)| set.contains(f)).count();
            match (inside, uses.len()) {
                (0, _) => {}
                (n, all) if n == all => {}
                (1, 2) => {
                    bare.insert(s.edges.nth(i));
                }
                _ => return None,
            }
        }
        for f in open {
            for lp in &s.faces[*f].inner {
                let hits = lp.half_edges.iter().filter(|h| bare.contains(&h.edge));
                match hits.count() {
                    0 => {}
                    n if n == lp.half_edges.len() => lids.push((*f, lp.clone())),
                    _ => return None,
                }
            }
        }
        let covered: usize = lids.iter().map(|(_, l)| l.half_edges.len()).sum();
        if covered != bare.len() {
            return None;
        }
        let mut out = Solid::new();
        let mut corners = HashMap::new();
        let mut edges = HashMap::new();
        let mut copied = |out: &mut Solid, lp: &Loop| Loop {
            half_edges: lp
                .half_edges
                .iter()
                .map(|h| {
                    let e = &s.edges[h.edge];
                    let edge = *edges.entry(h.edge).or_insert_with(|| {
                        let [a, b] = [e.start, e.end].map(|v| {
                            *corners
                                .entry(v)
                                .or_insert_with(|| out.add_vertex(s.vertices[v].point))
                        });
                        out.add_edge(e.curve.clone(), e.t0, e.t1, a, b)
                    });
                    crate::topology::HalfEdge {
                        edge,
                        forward: h.forward,
                    }
                })
                .collect(),
        };
        for (_, f) in s.faces.iter().filter(|(id, _)| set.contains(id)) {
            let outer = copied(&mut out, &f.outer);
            let gap = |l: &&Loop| l.half_edges.iter().any(|h| gaps.contains(&h.edge));
            let holes = f.inner.iter().filter(|l| !gap(l));
            let inner = holes.map(|l| copied(&mut out, l)).collect();
            out.add_face(Face {
                outer,
                inner,
                ..f.clone()
            });
        }
        for (id, lp) in &lids {
            let f = &s.faces[*id];
            let outer = copied(&mut out, lp);
            out.add_face(Face {
                outer,
                inner: Vec::new(),
                same_sense: !f.same_sense,
                tag: Some(own_tag(LID.into())),
                ..f.clone()
            });
        }
        out.seal();
        if cut {
            out = out.turned_inside_out();
        }
        validate_with(&out, tol).ok()?;
        Some(out)
    }

    /// Schneidet das Werkzeug mit den Trägern der offenen Nachbarn aus dem Körper oder, bei einer
    /// Tasche, aus seinem Negativ.
    fn cut_free(
        &self,
        cut: bool,
        open: &[Id<Face>],
        closing: &[Id<Face>],
        gaps: &HashSet<Id<Edge>>,
        tol: &Tolerance,
    ) -> Option<Solid> {
        let base = if cut {
            let (lo, hi) = extent(&self.solid, tol);
            let air = (hi - lo) * 0.1 + DVec3::splat(1.0);
            let mut room = make_box(hi - lo + air * 2.0, tol).ok()?;
            for f in face_ids(&room) {
                room.faces[f].tag = Some(own_tag(ROOM.into()));
            }
            let room = room.transformed(&DMat4::from_translation(lo - air)).ok()?;
            boolean(&room, &self.solid, BoolOp::Difference, tol).ok()?
        } else {
            self.solid.clone()
        };
        let in_group = |f: &Face| {
            number(f.tag.as_ref()).is_some_and(|n| self.group.contains(&self.solid.faces.nth(n)))
        };
        let holds_group = |s: &Solid| s.faces.iter().any(|(_, f)| in_group(f));
        let mut pieces = split_lumps(&base, tol);
        pieces.retain(holds_group);
        // Was hinter den Löchern `gaps` liegt, wird an deren eigener Fläche abgeschnitten.
        let shut: Vec<Id<Face>> = (self.group.iter().copied())
            .filter(|f| {
                let edges = self.solid.faces[*f]
                    .inner
                    .iter()
                    .flat_map(|l| &l.half_edges);
                edges.into_iter().any(|h| gaps.contains(&h.edge))
            })
            .collect();
        for face in open.iter().chain(&shut) {
            let cutter = Cutter::Face {
                solid: &self.solid,
                face: *face,
            };
            let mut next = Vec::new();
            for p in pieces {
                match split_body(&p, &cutter, true, tol, None) {
                    Ok(two) => next.extend(two.inside.into_iter().chain(two.outside)),
                    Err(FaceOpError::NoIntersection) => next.push(p),
                    Err(_) => return None,
                }
            }
            next.retain(holds_group);
            pieces = next;
        }
        let mut pieces = pieces.into_iter();
        let mut out = pieces.next()?;
        for p in pieces {
            out = boolean(&out, &p, BoolOp::Union, tol).ok()?;
        }
        for id in face_ids(&out) {
            let f = &out.faces[id];
            let known = match number(f.tag.as_ref()).map(Id::from_index) {
                Some(n) => self.group.contains(&n) || closing.contains(&n),
                None => false,
            };
            if known {
                continue;
            }
            let q = face_probe_point(&out, id, tol)?;
            let on = |n: &&Id<Face>| {
                let s = &self.solid.faces[**n].surface;
                let (u, v) = s.project(q);
                s.point(u, v).distance(q) <= tol.linear * 100.0
            };
            out.faces[id].tag = Some(match shut.iter().find(on) {
                Some(f) => own_tag(f.index().to_string()),
                None => {
                    open.iter().find(on)?;
                    own_tag(LID.into())
                }
            });
        }
        // Von der Gruppe darf nichts fehlen.
        let have: HashSet<usize> = out
            .faces
            .iter()
            .filter_map(|(_, f)| number(f.tag.as_ref()))
            .collect();
        self.group
            .iter()
            .all(|f| have.contains(&f.index()))
            .then_some(out)
    }

    /// Außennormale des Nachbarn `other` mitten auf der Randkante `e`.
    fn beyond(&self, e: Id<Edge>, other: Id<Face>) -> DVec3 {
        let e = &self.solid.edges[e];
        let p = e.curve.point(0.5 * (e.t0 + e.t1));
        outward_normal(&self.solid.faces[other], p)
    }

    /// Schiebt jeden Deckel um `reach` hinaus.
    fn lengthened(&self, cut: bool, short: Solid, reach: f64, tol: &Tolerance) -> Shape {
        let mut long = self.squared(&short, tol);
        let core = long.clone();
        let mut ways = Vec::new();
        if let Some(s) = long.clone() {
            let lids: Vec<Id<Face>> = face_ids(&s)
                .into_iter()
                .filter(|f| is_lid(&s.faces[*f]))
                .collect();
            for (n, id) in lids.iter().enumerate() {
                let Some(way) = lid_way(&s, *id, tol) else {
                    long = None;
                    break;
                };
                ways.push(way);
                long = long.and_then(|s| {
                    let tipped = cut.then(|| tipped(&s, way, reach, tol)).flatten();
                    tipped.or_else(|| pushed(s, n, way, reach, tol))
                });
            }
        }
        let mut rounds: Vec<RimRound> = Vec::new();
        let mut soft: HashSet<Id<Face>> = HashSet::new();
        for (edge, own, other, _) in self.rims.iter().filter(|r| r.3 == Bend::Smooth) {
            soft.insert(*other);
            let (Some(Detail::Round { supports, .. }), Some(radius)) = (
                self.details.get(*own),
                radius_of(&self.solid.faces[*own].surface),
            ) else {
                continue;
            };
            let tag = |f: &Id<Face>| own_tag(f.index().to_string());
            let side = self.beyond(*edge, *other);
            for wall in supports.iter().filter(|f| self.group.contains(f)) {
                let r = RimRound {
                    wall: tag(wall),
                    own: tag(own),
                    radius,
                    side,
                };
                if !rounds.iter().any(|o| o.own == r.own) {
                    rounds.push(r);
                }
            }
        }
        let sharp = self
            .rims
            .iter()
            .filter(|(_, _, other, _)| !soft.contains(other))
            .map(|(e, _, other, _)| self.beyond(*e, *other))
            .filter(|n| n.is_finite())
            .collect();
        Shape::Tool {
            cut,
            short,
            core: core.filter(|_| !rounds.is_empty()).map(Box::new),
            long: long.map(Box::new),
            ways,
            rounds,
            sharp,
        }
    }
}

impl Source {
    /// Das Werkzeug mit geraden Deckeln: Wo einer schräg oder krumm ist oder eine Rundung an ihm
    /// liegt, endet es knapp davor.
    fn squared(&self, short: &Solid, tol: &Tolerance) -> Option<Solid> {
        let mut out = short.clone();
        for id in face_ids(short) {
            if !is_lid(&short.faces[id]) {
                continue;
            }
            // Nur was glatt in den Nachbarn läuft; eine gerundete Ecke der Wand steht quer zum Rand.
            let round = |f: &Id<Face>| {
                number(short.faces[*f].tag.as_ref()).is_some_and(|n| {
                    let smooth = |r: &Rim| r.1.index() == n && r.3 == Bend::Smooth;
                    self.rims.iter().any(smooth)
                })
            };
            let mut near: Vec<DVec3> = Vec::new();
            for uses in edge_uses(short) {
                let faces: Vec<Id<Face>> = uses.iter().map(|(f, ..)| *f).collect();
                if !faces.contains(&id) {
                    continue;
                }
                for f in faces.iter().filter(|f| **f != id && round(f)) {
                    near.extend(rim_points(short, *f));
                }
            }
            let rounded = !near.is_empty();
            let Some(Way::Straight { from, dir }) = lid_way(short, id, tol) else {
                continue;
            };
            let f = &short.faces[id];
            let square = matches!(&f.surface, Surface::Plane { frame }
                if frame.z.cross(dir).length() <= tol.angular.max(1e-9));
            if square && !rounded {
                continue;
            }
            near.extend(rim_points(short, id));
            let deep = near
                .iter()
                .map(|p| (from - *p).dot(dir))
                .fold(0.0, f64::max);
            let plane = Frame::from_origin_normal(from - dir * (deep * PAST_ROUND), dir);
            let parts = split_body(&out, &Cutter::Plane(plane), true, tol, None);
            let rest = match parts.as_ref().map(|p| &p.inside[..]) {
                Ok([rest]) => rest,
                _ if rounded => return None,
                // Zu flach zum Abschneiden: Der Deckel wandert, wie er ist.
                _ => continue,
            };
            out = rest.clone();
            for f in face_ids(&out) {
                if out.faces[f].tag.as_ref().is_none_or(|t| t.origin == 0) {
                    out.faces[f].tag = Some(own_tag(LID.into()));
                }
            }
        }
        Some(out)
    }
}

/// Punkte auf dem Rand einer Fläche.
fn rim_points(s: &Solid, f: Id<Face>) -> impl Iterator<Item = DVec3> {
    let f = &s.faces[f];
    std::iter::once(&f.outer)
        .chain(&f.inner)
        .flat_map(|l| &l.half_edges)
        .flat_map(|h| {
            let e = &s.edges[h.edge];
            (0..=RIM_STEPS).map(move |n| {
                let t = n as f64 / RIM_STEPS as f64;
                e.curve.point(e.t0 + (e.t1 - e.t0) * t)
            })
        })
}

/// Wie das Material an der Kante von `a` steht.
fn bend(s: &Solid, edge: Id<Edge>, a: Id<Face>) -> Bend {
    let sides = crate::blend::topo::edge_sides(s, edge, Some(a));
    match sides.and_then(|sides| crate::blend::topo::edge_angle(s, edge, &sides)) {
        Ok(angle) if angle.convex => Bend::Convex,
        Ok(_) => Bend::Concave,
        Err(_) => Bend::Smooth,
    }
}

fn lid_way(s: &Solid, id: Id<Face>, tol: &Tolerance) -> Option<Way> {
    let f = &s.faces[id];
    let mut seen = HashSet::new();
    if !f.outer.half_edges.iter().all(|h| seen.insert(h.edge)) {
        return matches!(f.surface, Surface::Cylinder { .. }).then_some(Way::Ring);
    }
    let from = face_probe_point(s, id, tol)?;
    let normal = outward_normal(f, from).try_normalize()?;
    // Eine runde Wand läuft längs ihrer Achse weiter, auch wenn der Deckel schräg steht.
    let axis = edge_uses(s)
        .iter()
        .filter(|uses| uses.iter().any(|(g, ..)| *g == id))
        .flatten()
        .find_map(|(g, ..)| match &s.faces[*g].surface {
            Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } if *g != id => {
                let along = frame.z.dot(normal);
                (along.abs() > ALONG_AXIS).then_some(frame.z * along.signum())
            }
            _ => None,
        });
    let dir = axis.unwrap_or(normal);
    Some(Way::Straight { from, dir })
}

/// Das Werkzeug eines Kegellochs, das sich zum Deckel hin verjüngt, bis in seine Spitze verlängert:
/// Liegt sie an der neuen Lage im Material, läuft das Loch dort aus wie in Fusion (M-F3). `None`:
/// Die Spitze liegt weiter weg als `reach`, oder an den Deckel grenzt mehr als ein Kegel.
fn tipped(s: &Solid, way: Way, reach: f64, tol: &Tolerance) -> Option<Solid> {
    let Way::Straight { from, dir } = way else {
        return None;
    };
    let uses = edge_uses(s);
    let on = |f: &Face| f.surface.implicit(from).abs() <= tol.linear * 100.0;
    let mut lids = s.faces.iter().filter(|(_, f)| is_lid(f) && on(f));
    let (lid, face) = lids.next()?;
    if lids.next().is_some() || !face.inner.is_empty() {
        return None;
    }
    // Ein ganzer Kreis, an dem genau eine Wand endet.
    let [ring] = face.outer.half_edges[..] else {
        return None;
    };
    let wall = uses[ring.edge.index()]
        .iter()
        .map(|u| u.0)
        .find(|f| *f != lid)?;
    let Surface::Cone {
        frame,
        radius,
        slope,
    } = &s.faces[wall].surface
    else {
        return None;
    };
    let apex = frame.origin - frame.z * (radius / slope);
    let height = (apex - from).dot(dir);
    if height <= tol.linear || height > reach || frame.z.dot(dir).abs() < 1.0 - 1e-9 {
        return None;
    }
    // Der Kreis schrumpft auf die Spitze, die Nähte laufen bis zu ihr weiter.
    let mut out = s.clone();
    let on_ring = out.edges[ring.edge].start;
    out.vertices[on_ring].point = apex;
    let seams: Vec<Id<Edge>> = out
        .edges
        .iter()
        .filter(|(id, e)| *id != ring.edge && (e.start == on_ring || e.end == on_ring))
        .map(|(id, _)| id)
        .collect();
    for id in seams {
        let e = &mut out.edges[id];
        let Curve::Line { origin, dir } = &e.curve else {
            return None;
        };
        let t = (apex - *origin).dot(*dir) / dir.length_squared();
        if e.start == on_ring {
            e.t0 = t;
        } else {
            e.t1 = t;
        }
    }
    let loops = &mut out.faces[wall];
    for l in std::iter::once(&mut loops.outer).chain(&mut loops.inner) {
        l.half_edges.retain(|h| h.edge != ring.edge);
    }
    if out.faces[wall]
        .inner
        .iter()
        .any(|l| l.half_edges.is_empty())
    {
        return None;
    }
    let along = |p: DVec3| (p - frame.origin).dot(frame.z);
    if let Some(patch) = &mut out.faces[wall].patch {
        patch.v0 = patch.v0.min(along(apex));
        patch.v1 = patch.v1.max(along(apex));
    }
    let kept: Vec<Id<Face>> = face_ids(&out).into_iter().filter(|f| *f != lid).collect();
    let out = copy_shells(&out, &[&kept]);
    validate_with(&out, tol).is_ok().then_some(out)
}

/// Der Körper mit seinem `n`-ten Deckel weit draußen.
fn pushed(s: Solid, n: usize, way: Way, reach: f64, tol: &Tolerance) -> Option<Solid> {
    // Die schon verschobenen Deckel liegen woanders, ihre Reihenfolge kann sich ändern: Gesucht
    // wird der Deckel an seinem alten Ort.
    let lids = face_ids(&s).into_iter().filter(|f| is_lid(&s.faces[*f]));
    let done = match way {
        Way::Straight { from, dir } => {
            let on = |f: &Id<Face>| {
                let sf = &s.faces[*f].surface;
                let (u, v) = sf.project(from);
                sf.point(u, v).distance(from) <= tol.linear * 100.0
            };
            let lids: Vec<_> = lids.filter(on).collect();
            // Mehrere Deckel auf einem Träger wandern zusammen; dann ist einer später schon weg.
            if lids.is_empty() {
                return Some(s);
            }
            let to_apex = |f: &Face| match &f.surface {
                Surface::Cone {
                    frame,
                    radius,
                    slope,
                } if slope.abs() > 1e-12 => {
                    let apex = frame.origin - frame.z * (radius / slope);
                    Some((apex - from).dot(dir)).filter(|d| *d > tol.linear)
                }
                _ => None,
            };
            let apex = s.faces.iter().filter_map(|(_, f)| to_apex(f));
            let far = apex.fold(reach, |d, a| d.min(a * BEFORE_APEX));
            let plane = Frame::from_origin_normal(from + dir * far, dir);
            let details = Details::find(&s, tol).without_chamfers();
            super::edit::check_input(&s, &lids).ok()?;
            super::edit::check_round(&s).ok()?;
            replace_with(&s, &lids, ReplaceTarget::Plane(plane), &details, tol, None)
        }
        Way::Ring => {
            let id = lids.clone().nth(n).or_else(|| lids.clone().next())?;
            let f = &s.faces[id];
            let Surface::Cylinder { radius, frame } = &f.surface else {
                return None;
            };
            let p = face_probe_point(&s, id, tol)?;
            let out = (p - frame.origin).dot(outward_normal(f, p)) > 0.0;
            let far = if out { reach } else { -radius * BEFORE_APEX };
            let edit = FaceEdit {
                faces: vec![id],
                change: FaceChange::Offset(far.abs()),
            };
            edit_faces(&s, &edit, tol, None)
        }
    };
    match done.ok()?.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// Stücke von `a op b`; leer, wenn nichts bleibt.
fn lumps(a: &Solid, b: &Solid, op: BoolOp, tol: &Tolerance) -> Result<Vec<Solid>, FaceOpError> {
    match boolean(a, b, op, tol) {
        Ok(s) => Ok(split_lumps(&s, tol)),
        Err(BooleanError::EmptyResult) => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Marke der Kopie einer Quellfläche.
type Marker<'a> = dyn Fn(&FaceTag) -> FaceTag + 'a;

impl PasteTool {
    /// Der ganze Körper, wenn alle seine Flächen gewählt sind.
    pub fn whole(&self) -> Option<&Solid> {
        match &self.shape {
            Shape::Whole(s) => Some(s),
            Shape::Tool { .. } => None,
        }
    }

    /// Die Marke der Kopie zur Marke `t` einer Werkzeugfläche.
    fn copied(&self, t: &FaceTag, mark: &Marker<'_>) -> Option<FaceTag> {
        Some(mark(self.tags.get(number(Some(t))?)?))
    }

    fn dressed(&self, mut s: Solid, mark: &Marker<'_>) -> Solid {
        for f in face_ids(&s) {
            let tag = s.faces[f].tag.take();
            s.faces[f].tag = match &tag {
                Some(t) if t.origin == MARK => self.copied(t, mark).or(tag),
                _ => tag,
            };
        }
        s
    }

    /// Der ganze Körper an der Lage `motion`.
    pub fn whole_at(
        &self,
        motion: &DMat4,
        mark: &Marker<'_>,
    ) -> Option<Result<Solid, FaceOpError>> {
        let s = moved(self.whole()?, motion);
        Some(s.map(|s| self.dressed(s, mark)))
    }

    /// Was an der Lage `motion` mit `target` zu verrechnen ist; `None`: Das Exemplar fällt weg.
    /// `mark` gibt der Kopie einer Fläche ihre Marke.
    pub fn fit(
        &self,
        target: &Solid,
        motion: &DMat4,
        mark: &Marker<'_>,
        tol: &Tolerance,
    ) -> Result<Option<Fitted>, FaceOpError> {
        let Shape::Tool {
            cut,
            short,
            core,
            long,
            ways,
            ..
        } = &self.shape
        else {
            return Ok(None);
        };
        let short = moved(short, motion)?;
        let tool = match long {
            Some(l) => moved(l, motion)?,
            None => short.clone(),
        };
        let core = match core {
            Some(c) => moved(c, motion)?,
            None => short,
        };
        let op = if *cut {
            BoolOp::Intersection
        } else {
            BoolOp::Difference
        };
        let parts = lumps(&tool, target, op, tol)?;
        let mut near = Vec::new();
        for p in &parts {
            near.push(!lumps(p, &core, BoolOp::Intersection, tol)?.is_empty());
        }
        if *cut && !near.contains(&true) {
            near = nearest(&parts, ways, motion);
        }
        let all = near.iter().all(|n| *n);
        let kept: Vec<Solid> = parts
            .into_iter()
            .zip(near)
            .filter_map(|(p, n)| n.then_some(p))
            .collect();
        if kept.is_empty() {
            return Ok(None);
        }
        let hangs = kept.iter().any(|p| p.faces.iter().any(|(_, f)| is_lid(f)));
        if hangs && long.is_none() {
            // Unverlängert ist der Deckel selbst die Fuge: Er muss ganz auf dem Körper liegen.
            let rest = if *cut {
                BoolOp::Difference
            } else {
                BoolOp::Union
            };
            let mut body = target.clone();
            for p in &kept {
                body = boolean(&body, p, rest, tol)?;
            }
            if body.faces.iter().any(|(_, f)| is_lid(f)) {
                return Err(FaceOpError::PasteGap);
            }
        } else if hangs {
            return Ok(None);
        }
        let tools = if *cut && all { vec![tool] } else { kept };
        Ok(Some(Fitted {
            cut: *cut,
            tools: tools.into_iter().map(|s| self.dressed(s, mark)).collect(),
        }))
    }

    /// Muss nach dem Einsetzen noch gerundet werden ([`PasteTool::round`])?
    pub fn rounds_rims(&self) -> bool {
        matches!(&self.shape, Shape::Tool { rounds, long: Some(_), .. } if !rounds.is_empty())
    }

    /// Rundet den neuen Rand einer Kopie so, wie ihr Original an seinem gerundet ist.
    pub fn round(
        &self,
        body: &Solid,
        motion: &DMat4,
        mark: &Marker<'_>,
        tol: &Tolerance,
    ) -> Result<Solid, FaceOpError> {
        let Shape::Tool {
            rounds,
            sharp,
            long: Some(_),
            ..
        } = &self.shape
        else {
            return Ok(body.clone());
        };
        if rounds.is_empty() {
            return Ok(body.clone());
        }
        let copies: HashSet<FaceTag> = self.tags.iter().map(mark).collect();
        let walls: Vec<Option<FaceTag>> =
            rounds.iter().map(|r| self.copied(&r.wall, mark)).collect();
        // Ein glatt umlaufender Rand lässt sich nur in einem Zug runden: alle Kanten eines Radius
        // zusammen.
        let mut found: Vec<(f64, Vec<(BlendEdge, FaceTag)>)> = Vec::new();
        for (i, uses) in edge_uses(body).iter().enumerate() {
            let [(a, ..), (b, ..)] = uses[..] else {
                continue;
            };
            let tag = |f: Id<Face>| body.faces[f].tag.as_ref();
            let of_wall =
                |f: Id<Face>| tag(f).is_some_and(|t| walls.iter().flatten().any(|w| w == t));
            let fresh = |f: Id<Face>| tag(f).is_none_or(|t| !copies.contains(t));
            let (own, other) = match (of_wall(a) && fresh(b), of_wall(b) && fresh(a)) {
                (true, _) => (a, b),
                (_, true) => (b, a),
                _ => continue,
            };
            let edge = body.edges.nth(i);
            let e = &body.edges[edge];
            let p = e.curve.point(0.5 * (e.t0 + e.t1));
            let n = outward_normal(&body.faces[other], p);
            let along = |d: &DVec3| motion.transform_vector3(*d).dot(n);
            if sharp.iter().any(|d| along(d) > ACROSS) {
                continue;
            }
            let mine = rounds
                .iter()
                .zip(&walls)
                .filter(|(_, w)| w.as_ref() == tag(own))
                .max_by(|(a, _), (b, _)| along(&a.side).total_cmp(&along(&b.side)));
            let Some((round, _)) = mine else {
                continue;
            };
            let edge = BlendEdge {
                edge,
                first_face: Some(own),
            };
            let entry = (edge, round.own.clone());
            match found
                .iter_mut()
                .find(|(r, _)| (r - round.radius).abs() <= tol.linear)
            {
                Some((_, list)) => list.push(entry),
                None => found.push((round.radius, vec![entry])),
            }
        }
        // Nach einer Rundung zählen die Kanten neu: Der nächste Radius kommt in einem weiteren
        // Durchgang, die schon gerundeten Ränder grenzen dann an eine Kopie.
        let more = found.len() > 1;
        let Some((radius, list)) = found.into_iter().next() else {
            return Ok(body.clone());
        };
        // Zu welcher Rundung die neue Fläche an einer Wand gehört.
        let owners: Vec<(Option<FaceTag>, Option<FaceTag>)> = list
            .iter()
            .map(|(e, own)| {
                let wall = e.first_face.and_then(|f| body.faces[f].tag.clone());
                (wall, self.copied(own, mark))
            })
            .collect();
        let request = BlendRequest {
            edges: list.into_iter().map(|(e, _)| e).collect(),
            kind: BlendKind::Fillet { radius },
            tangent_chain: false,
        };
        let mut out = blend(body, &request, tol)
            .map_err(|e| FaceOpError::Unsupported(e.to_string()))?
            .solid;
        let uses = edge_uses(&out);
        for f in face_ids(&out) {
            if out.faces[f].tag.as_ref().is_some_and(|t| t.origin != 0) {
                continue;
            }
            let beside = uses
                .iter()
                .filter(|u| u.iter().any(|(g, ..)| *g == f))
                .flatten();
            let own = beside
                .filter_map(|(g, ..)| out.faces[*g].tag.as_ref())
                .find_map(|t| owners.iter().find(|(w, _)| w.as_ref() == Some(t)))
                .or(owners.first())
                .and_then(|(_, own)| own.clone());
            out.faces[f].tag = own;
        }
        if more {
            return self.round(&out, motion, mark, tol);
        }
        Ok(out)
    }
}

/// Je offener Seite das nächste Stück in ihrer Richtung.
fn nearest(parts: &[Solid], ways: &[Way], motion: &DMat4) -> Vec<bool> {
    let mut out = vec![false; parts.len()];
    for way in ways {
        let Way::Straight { from, dir } = way else {
            continue;
        };
        let from = motion.transform_point3(*from);
        let dir = motion.transform_vector3(*dir);
        let start = |s: &Solid| {
            let along = s.vertices.iter().map(|(_, v)| (v.point - from).dot(dir));
            along.fold(f64::MAX, f64::min)
        };
        let ahead = parts.iter().enumerate().map(|(n, s)| (n, start(s)));
        let first = ahead
            .filter(|(_, d)| *d >= -1e-6)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((n, _)) = first {
            out[n] = true;
        }
    }
    out
}
