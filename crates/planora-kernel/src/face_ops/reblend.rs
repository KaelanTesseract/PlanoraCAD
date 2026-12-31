//! Rundungen entfernen und neu bilden (T-B29, T-D2, T-C15): Die Rundungen und Fasen verschwinden,
//! die scharfen Flächen werden geändert, und die neuen Kanten bekommen das alte Maß. So rechnet
//! Fusion laut Messung `2026-12-28-restpunkte-messung.md`.
//!
//! Der Körper wird nur so umgebaut, wenn sich seine Rundungen am unveränderten scharfen Körper
//! genau wiederherstellen lassen. Alles andere bleibt beim alten Weg.

use super::bar_round::round_with_bars;
use super::detail::{Detail, Details, radius_of};
use super::edit::fill;
use super::error::FaceOpError;
use super::hull::Hull;
use super::motion::{EditPath, Motion, inner_point, same_place};
use super::unround::{Skin, skins, unround};
use crate::blend::{BlendEdge, BlendKind, BlendRequest, blend};
use crate::boolean::sew::{merge_collinear_at, without_unused};
use crate::ids::Id;
use crate::topology::{Edge, Face, FaceTag, Solid, Vertex, edge_uses};
use planora_math::{DVec3, Tolerance};
use std::sync::atomic::AtomicBool;

/// Herkunft der vorläufigen Marken; ihre Rolle ist die Nummer der alten Fläche. Auch neue
/// Rundungen bekommen die Nummer der alten, die sie ersetzen.
const MARK: u64 = u64::MAX;
/// So genau (mm) müssen die Ecken des wieder gerundeten Körpers auf den alten liegen.
const SAME_CORNER: f64 = 1e-5;
/// Gleiche Maße (mm) kommen in einem Zug an die Reihe.
const SAME_SIZE: f64 = 1e-6;

/// Eine entfernte Rundung oder Fase.
struct Round {
    supports: [Id<Face>; 2],
    kind: BlendKind,
    size: f64,
    face: Id<Face>,
    /// Ihre scharfe Kante am unveränderten Körper.
    edge: Edge,
}

/// Eine entfernte Eckkugel.
#[derive(Clone)]
struct Ball {
    center: DVec3,
    face: Id<Face>,
}

/// Der Körper mit scharfen Kanten. Seine Flächen tragen vorläufige Marken.
pub(super) struct Sharp {
    pub solid: Solid,
    rounds: Vec<Round>,
    balls: Vec<Ball>,
    /// Marken des alten Körpers.
    tags: Vec<Option<FaceTag>>,
}

/// Vorläufige Marke zur alten Fläche.
fn mark(old: Id<Face>) -> FaceTag {
    FaceTag {
        origin: MARK,
        role: old.index().to_string(),
    }
}

/// Der Körper mit vorläufigen Marken.
fn marked(solid: &Solid) -> Solid {
    let mut out = solid.clone();
    for (id, _) in solid.faces.iter() {
        out.faces[id].tag = Some(mark(id));
    }
    out
}

/// Die alte Fläche zu einer vorläufigen Marke in der Schreibweise „Herkunft/Rolle“.
pub(super) fn marked_source(text: &str) -> Option<Id<Face>> {
    let (from, role) = text.split_once('/')?;
    (from.parse() == Ok(MARK))
        .then(|| role.parse().ok())
        .flatten()
        .map(Id::from_index)
}

/// Die alte Fläche, zu der diese gehört.
fn origin(solid: &Solid, face: Id<Face>) -> Option<Id<Face>> {
    let tag = solid.faces[face].tag.as_ref()?;
    (tag.origin == MARK)
        .then(|| tag.role.parse().ok())
        .flatten()
        .map(Id::from_index)
}

/// Die alten Flächen beiderseits jeder Kante.
fn origins(solid: &Solid) -> Vec<Option<[Id<Face>; 2]>> {
    edge_uses(solid)
        .iter()
        .map(|u| match u[..] {
            [(a, ..), (b, ..)] => Some([origin(solid, a)?, origin(solid, b)?]),
            _ => None,
        })
        .collect()
}

fn same_pair(a: [Id<Face>; 2], b: [Id<Face>; 2]) -> bool {
    a == b || a == [b[1], b[0]]
}

fn middle(e: &Edge) -> DVec3 {
    e.curve.point(0.5 * (e.t0 + e.t1))
}

/// Führt gerade Kanten zusammen, die nur eine Ecke ohne weitere Kante trennt. Solche Ecken bleiben
/// zurück, wo die Verlängerung eines anderen Trägers die Kante streift; Rundungen fänden dort
/// keinen Platz.
fn tidy(solid: &Solid) -> Solid {
    let mut out = solid.clone();
    let corners: Vec<Id<Vertex>> = solid.vertices.iter().map(|(id, _)| id).collect();
    for v in corners {
        merge_collinear_at(&mut out, v);
    }
    without_unused(&out)
}

/// Abstand eines Punkts vom Kantenstück.
fn gap(e: &Edge, p: DVec3) -> f64 {
    let t = e.curve.project(p).clamp(e.t0.min(e.t1), e.t0.max(e.t1));
    let ends = [e.t0, e.t1, t].map(|t| e.curve.point(t).distance(p));
    ends.into_iter().fold(f64::MAX, f64::min)
}

/// Welche Rundungen und Fasen verschwinden, dazu alle, die an einer Ecke an ihnen hängen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reach {
    /// Die an den Kanten der geänderten Flächen.
    Edges,
    /// Auch die, die an ihnen nur enden.
    Corners,
    /// Alle. Bleiben an anderer Stelle gekippte Eckrundungen mit einem Knick stehen, ist der Körper
    /// dort nicht sicher auszuwerten.
    All,
}

fn cluster(solid: &Solid, details: &Details, faces: &[Id<Face>], reach: Reach) -> Vec<Id<Face>> {
    let mut at: Vec<Vec<Id<Face>>> = vec![Vec::new(); solid.vertices.len()];
    let mut ends = vec![false; solid.vertices.len()];
    for (u, (_, e)) in edge_uses(solid).iter().zip(solid.edges.iter()) {
        for (f, ..) in u {
            for v in [e.start, e.end] {
                ends[v.index()] |= reach == Reach::Corners && faces.contains(f);
                if details.get(*f).is_some() && !at[v.index()].contains(f) {
                    at[v.index()].push(*f);
                }
            }
        }
    }
    let touches = |d: &Detail| d.supports().iter().any(|f| faces.contains(f));
    let mut out: Vec<Id<Face>> = solid
        .faces
        .iter()
        .map(|(id, _)| id)
        .filter(|f| {
            let stops = || at.iter().zip(&ends).any(|(g, e)| *e && g.contains(f));
            let all = reach == Reach::All;
            details
                .get(*f)
                .is_some_and(|d| all || touches(d) || stops())
        })
        .collect();
    let mut i = 0;
    while let Some(next) = out.get(i).copied() {
        for group in at.iter().filter(|g| g.contains(&next)) {
            for f in group {
                if !out.contains(f) {
                    out.push(*f);
                }
            }
        }
        i += 1;
    }
    out.sort_by_key(|f| f.index());
    out
}

/// Die äußere Lage der Rundungen eines Körpers mit Freiformrundungen: sie selbst und die
/// Rundungen und Fasen, die mit ihnen in einer Kette liegen. Was ihnen als Stützfläche dient
/// (gekippte Eckrundungen), bleibt.
fn outer_layer(solid: &Solid, details: &Details, skins: &[Option<Skin>]) -> Vec<Id<Face>> {
    let supports = |f: Id<Face>| match &skins[f.index()] {
        Some(s) => &s.supports[..],
        None => details.get(f).map_or(&[][..], Detail::supports),
    };
    let mut at: Vec<Vec<Id<Face>>> = vec![Vec::new(); solid.vertices.len()];
    for (u, (_, e)) in edge_uses(solid).iter().zip(solid.edges.iter()) {
        for (f, ..) in u {
            for v in [e.start, e.end] {
                if !supports(*f).is_empty() && !at[v.index()].contains(f) {
                    at[v.index()].push(*f);
                }
            }
        }
    }
    let ids = solid.faces.iter().map(|(id, _)| id);
    let mut out: Vec<Id<Face>> = ids.filter(|f| skins[f.index()].is_some()).collect();
    let mut i = 0;
    while let Some(next) = out.get(i).copied() {
        for f in at.iter().filter(|g| g.contains(&next)).flatten() {
            let carries = out.iter().any(|g| supports(*g).contains(f));
            if !carries && !out.contains(f) {
                out.push(*f);
            }
        }
        i += 1;
    }
    out.sort_by_key(|f| f.index());
    out
}

impl Sharp {
    /// Entfernt alle Freiformrundungen des Körpers und die Rundungen und Fasen, die mit ihnen in
    /// einer Kette liegen. `None`: Es gibt keine, er hat andere Freiformflächen, oder er lässt sich
    /// so nicht zerlegen.
    pub(super) fn without_skins(solid: &Solid, tol: &Tolerance) -> Option<Sharp> {
        let skins = skins(solid)?;
        if skins.iter().all(Option::is_none) {
            return None;
        }
        let details = Details::find(solid, tol).without_drawn_chamfers(solid);
        let gone = outer_layer(solid, &details, &skins);
        let mut pairs: Vec<(Id<Face>, [Id<Face>; 2])> = Vec::new();
        for f in &gone {
            let two = match (&skins[f.index()], details.get(*f)) {
                (Some(s), _) => s.supports,
                (_, Some(Detail::Round { supports, .. } | Detail::Chamfer { supports, .. })) => {
                    *supports
                }
                _ => return None,
            };
            if two.iter().any(|s| gone.contains(s)) {
                return None;
            }
            pairs.push((*f, two));
        }
        let tags = solid.faces.iter().map(|(_, f)| f.tag.clone()).collect();
        let (body, edges) = unround(&marked(solid), &pairs, tol)?;
        let mut rounds = Vec::new();
        for ((face, supports), edge) in pairs.into_iter().zip(edges) {
            let (chamfer, size) = match (&skins[face.index()], details.get(face)) {
                (Some(s), _) => (s.chamfer, s.size(solid, &edge)?),
                (_, Some(Detail::Chamfer { leg, .. })) => (true, *leg),
                _ => (false, radius_of(&solid.faces[face].surface)?),
            };
            let kind = if chamfer {
                BlendKind::ChamferEqual { distance: size }
            } else {
                BlendKind::Fillet { radius: size }
            };
            rounds.push(Round {
                supports,
                kind,
                size,
                face,
                edge,
            });
        }
        let sharp = Sharp {
            solid: body,
            rounds,
            balls: Vec::new(),
            tags,
        };
        sharp.checked(solid, tol)
    }

    /// Entfernt alle Rundungen und Fasen, die an den Flächen `faces` hängen. `None`: Es gibt keine,
    /// oder der Körper lässt sich so nicht zerlegen.
    pub(super) fn new(
        solid: &Solid,
        details: &Details,
        faces: &[Id<Face>],
        reach: Reach,
        tol: &Tolerance,
        cancel: Option<&AtomicBool>,
    ) -> Option<Sharp> {
        let details = &details.without_drawn_chamfers(solid);
        let gone = cluster(solid, details, faces, reach);
        let supports: Vec<Id<Face>> = gone
            .iter()
            .filter_map(|f| details.get(*f))
            .flat_map(|d| d.supports().iter().copied())
            .collect();
        // Eine Rundung auf einer Rundung hat nach dem Entfernen keine Stützfläche mehr.
        if gone.is_empty() || supports.iter().any(|f| gone.contains(f)) {
            return None;
        }
        let marked = marked(solid);
        let tags = solid.faces.iter().map(|(_, f)| f.tag.clone()).collect();
        let moved = gone.iter().chain(&supports).copied().collect();
        let path = EditPath::new(&marked, details, moved, Motion::Sharpen(gone.clone()));
        let body = fill(&Hull::new(&marked, &path, tol).ok()?, tol, cancel).ok()??;
        let mut sharp = Sharp {
            solid: tidy(&body),
            rounds: Vec::new(),
            balls: Vec::new(),
            tags,
        };
        let pairs = origins(&sharp.solid);
        for f in &gone {
            let (supports, at, kind, size) = match details.get(*f)? {
                Detail::Ball { center, .. } => {
                    let center = *center;
                    sharp.balls.push(Ball { center, face: *f });
                    continue;
                }
                Detail::Round { supports, .. } => {
                    let radius = radius_of(&solid.faces[*f].surface)?;
                    let at = inner_point(solid, *f, tol).ok()?;
                    (*supports, at, BlendKind::Fillet { radius }, radius)
                }
                Detail::Chamfer {
                    supports,
                    corner,
                    leg,
                    ..
                } => {
                    let distance = *leg;
                    let kind = BlendKind::ChamferEqual { distance };
                    (*supports, *corner, kind, distance)
                }
            };
            let edge = sharp
                .solid
                .edges
                .iter()
                .filter(|(id, _)| pairs[id.index()].is_some_and(|p| same_pair(p, supports)))
                .map(|(_, e)| e)
                .min_by(|x, y| gap(x, at).total_cmp(&gap(y, at)))?
                .clone();
            sharp.rounds.push(Round {
                supports,
                kind,
                size,
                face: *f,
                edge,
            });
        }
        sharp.checked(solid, tol)
    }

    /// Rundet einen allseits versetzten Körper. `body`: aus [`Sharp::solid`] versetzt; `source`
    /// nennt je Fläche die Quelle, `name` gibt einer Fläche ihre Marke. `grow`: wie sich der Radius
    /// an einer Kante ändert; sinkt er auf null, bleibt sie scharf. `None`: So geht es nicht, etwa
    /// weil eine Fase an gekippten Wänden nach dem Versatz ungleiche Schenkel hätte.
    pub(super) fn round_shifted(
        &self,
        body: &Solid,
        removed: &[Id<Face>],
        source: &dyn Fn(&FaceTag) -> Option<Id<Face>>,
        name: &dyn Fn(Id<Face>) -> FaceTag,
        grow: &dyn Fn(Id<Edge>, [Id<Face>; 2]) -> f64,
        tol: &Tolerance,
    ) -> Option<Solid> {
        let mut body = body.clone();
        let ids: Vec<Id<Face>> = body.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            if let Some(old) = body.faces[id].tag.as_ref().and_then(source) {
                body.faces[id].tag = Some(mark(old));
            }
        }
        let pairs = origins(&self.solid);
        let mut rounds = Vec::new();
        for r in &self.rounds {
            // An einer entfernten Fläche gibt es keine Kante zu runden.
            if r.supports.iter().any(|f| removed.contains(f)) {
                continue;
            }
            let p = middle(&r.edge);
            let same = |(id, _): &(Id<Edge>, &Edge)| {
                pairs[id.index()].is_some_and(|two| same_pair(two, r.supports))
            };
            let (edge, _) = self
                .solid
                .edges
                .iter()
                .filter(same)
                .min_by(|(_, x), (_, y)| gap(x, p).total_cmp(&gap(y, p)))?;
            let two = [self.face(r.supports[0])?, self.face(r.supports[1])?];
            if r.kind.is_chamfer() {
                return None;
            }
            let size = r.size + grow(edge, two);
            if size <= SAME_SIZE {
                continue;
            }
            rounds.push(Round {
                supports: r.supports,
                kind: BlendKind::Fillet { radius: size },
                size,
                face: r.face,
                edge: r.edge.clone(),
            });
        }
        let next = Sharp {
            solid: Solid::default(),
            rounds,
            balls: self.balls.clone(),
            tags: (0..self.tags.len())
                .map(|i| Some(name(Id::from_index(i))))
                .collect(),
        };
        next.round_again(&body, tol)
    }

    /// Nur ein Körper, aus dem beim Runden wieder `solid` wird, taugt.
    fn checked(mut self, solid: &Solid, tol: &Tolerance) -> Option<Sharp> {
        // Große Maße zuerst: An einer Ecke läuft die kleinere Rundung über die größere.
        self.rounds.sort_by(|x, y| {
            let chamfer = |r: &Round| r.kind.is_chamfer();
            y.size.total_cmp(&x.size).then(chamfer(x).cmp(&chamfer(y)))
        });
        let again = self.round_again(&self.solid, tol)?;
        same_body(&tidy(solid), &again, tol).then_some(self)
    }

    /// Die Fläche des scharfen Körpers, die zur alten gehört; `None`, wenn es sie nicht genau
    /// einmal gibt.
    pub(super) fn face(&self, face: Id<Face>) -> Option<Id<Face>> {
        let own = self.solid.faces.iter().map(|(id, _)| id);
        let own = own.filter(|f| origin(&self.solid, *f) == Some(face));
        match own.collect::<Vec<_>>()[..] {
            [f] => Some(f),
            _ => None,
        }
    }

    /// Die Kante des scharfen Körpers, die zur alten gehört; `None`, wenn sie mit einer Rundung
    /// verschwunden ist.
    pub(super) fn edge(&self, old: &Solid, edge: Id<Edge>, tol: &Tolerance) -> Option<Id<Edge>> {
        let p = middle(old.edges.get(edge)?);
        self.solid
            .edges
            .iter()
            .find(|(_, e)| gap(e, p) <= 10.0 * tol.linear)
            .map(|(id, _)| id)
    }

    /// Rundet die Kanten von `body`, die aus den alten hervorgegangen sind, und gibt den Flächen
    /// ihre Marken zurück.
    pub(super) fn round_again(&self, body: &Solid, tol: &Tolerance) -> Option<Solid> {
        let mut body = tidy(body);
        let mut from = 0;
        while from < self.rounds.len() {
            let first = &self.rounds[from];
            let same = |r: &&Round| {
                (r.size - first.size).abs() <= SAME_SIZE
                    && r.kind.is_chamfer() == first.kind.is_chamfer()
            };
            let n = self.rounds[from..].iter().take_while(same).count();
            let group = from..from + n;
            from += n;
            let pairs = origins(&body);
            // Je Kante die Rundung, zu der sie gehört.
            let mut found: Vec<(Id<Edge>, usize)> = Vec::new();
            for (id, e) in body.edges.iter() {
                let Some(pair) = pairs[id.index()] else {
                    continue;
                };
                let p = middle(e);
                let near = (0..self.rounds.len())
                    .filter(|k| same_pair(pair, self.rounds[*k].supports))
                    .min_by(|x, y| {
                        let gap = |k: usize| gap(&self.rounds[k].edge, p);
                        gap(*x).total_cmp(&gap(*y))
                    });
                found.extend(near.filter(|k| group.contains(k)).map(|k| (id, k)));
            }
            // Eine verschwundene Kante kann keine Rundung mehr tragen. Das kurze Stück zwischen zwei
            // Fugen ([`round_with_bars`]) darf fehlen.
            let link = |k: usize| {
                let e = &self.rounds[k].edge;
                e.curve.point(e.t0).distance(e.curve.point(e.t1)) < 0.1 * self.rounds[k].size
            };
            if !group
                .clone()
                .all(|k| link(k) || found.iter().any(|(_, f)| *f == k))
            {
                return None;
            }
            let request = BlendRequest {
                edges: found
                    .iter()
                    .map(|(edge, _)| BlendEdge {
                        edge: *edge,
                        first_face: None,
                    })
                    .collect(),
                kind: first.kind.clone(),
                tangent_chain: false,
            };
            let mut next = match (blend(&body, &request, tol), &first.kind) {
                (Ok(done), _) => done.solid,
                (Err(_), BlendKind::Fillet { radius }) => {
                    let edges: Vec<Id<Edge>> = found.iter().map(|(e, _)| *e).collect();
                    let tag = |i: usize| mark(self.rounds[found[i].1].face);
                    round_with_bars(&body, &edges, *radius, &tag, tol)?
                }
                _ => return None,
            };
            self.name(&body, &found, &mut next, tol)?;
            body = next;
        }
        let ids: Vec<Id<Face>> = body.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            if let Some(old) = origin(&body, id) {
                body.faces[id].tag = self.tags[old.index()].clone();
            }
        }
        Some(body)
    }

    /// Gibt den neuen Flächen von `next` die Marken der Rundungen, die sie ersetzen. `found`: die
    /// gerundeten Kanten von `body`.
    fn name(
        &self,
        body: &Solid,
        found: &[(Id<Edge>, usize)],
        next: &mut Solid,
        tol: &Tolerance,
    ) -> Option<()> {
        // Je Fläche ihre Nachbarn mit der Länge der gemeinsamen Kante.
        let mut beside: Vec<Vec<(Id<Face>, f64)>> = vec![Vec::new(); next.faces.len()];
        for (u, (_, e)) in edge_uses(next).iter().zip(next.edges.iter()) {
            let at = |t: f64| e.curve.point(t);
            let len = at(e.t0).distance(middle(e)) + middle(e).distance(at(e.t1));
            for (f, ..) in u {
                let others = u.iter().filter_map(|(g, ..)| origin(next, *g));
                beside[f.index()].extend(others.map(|g| (g, len)));
            }
        }
        // So weit liegt die Fläche an beiden Stützflächen an. Eine Fase kann an einem schrägen
        // Übergang ein kurzes Stück weit auch die Nachbarwand berühren.
        let along = |f: Id<Face>, two: &[Id<Face>; 2]| {
            let on = |s: Id<Face>| {
                let own = beside[f.index()].iter().filter(|(g, _)| *g == s);
                own.map(|(_, len)| len).sum::<f64>()
            };
            on(two[0]).min(on(two[1]))
        };
        let fresh: Vec<Id<Face>> = next
            .faces
            .iter()
            .map(|(id, _)| id)
            .filter(|f| origin(next, *f).is_none())
            .collect();
        for id in fresh {
            let ball = match &next.faces[id].surface {
                crate::Surface::Sphere { frame, .. } => {
                    let gap = |b: &&Ball| b.center.distance(frame.origin);
                    self.balls.iter().min_by(|x, y| gap(x).total_cmp(&gap(y)))
                }
                _ => None,
            };
            let old = match ball {
                Some(b) => b.face,
                None => {
                    let p = inner_point(next, id, tol).ok()?;
                    let near = found
                        .iter()
                        .filter(|(_, k)| along(id, &self.rounds[*k].supports) > 0.0)
                        .min_by(|x, y| {
                            let gap = |e: Id<Edge>| gap(&body.edges[e], p);
                            let along = |k: usize| along(id, &self.rounds[k].supports);
                            let longer = along(y.1).total_cmp(&along(x.1));
                            longer.then(gap(x.0).total_cmp(&gap(y.0)))
                        })?;
                    self.rounds[near.1].face
                }
            };
            next.faces[id].tag = Some(mark(old));
        }
        Some(())
    }
}

/// Eine Änderung an Flächen eines Körpers.
type Change<'a> = dyn Fn(&Solid, &[Id<Face>]) -> Result<Vec<Solid>, FaceOpError> + 'a;

/// Dasselbe am scharfen Körper, der noch weiß, woher seine Flächen kommen.
type SharpChange<'a> = dyn Fn(&Sharp, &[Id<Face>]) -> Result<Vec<Solid>, FaceOpError> + 'a;

/// Ändert die Flächen mit `change` am Körper ohne seine Rundungen und rundet ihn wieder. Für
/// Körper, deren Rundungen zu knapp beieinander liegen, um sie mitzuführen. `None`: So geht es
/// auch nicht.
pub(super) fn change_sharp(
    solid: &Solid,
    details: &Details,
    faces: &[Id<Face>],
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
    change: &Change<'_>,
) -> Option<Vec<Solid>> {
    // Eine gewählte Rundung oder Fase ist selbst gemeint.
    if faces.iter().any(|f| details.get(*f).is_some()) {
        return None;
    }
    [Reach::Corners, Reach::All].into_iter().find_map(|reach| {
        let sharp = Sharp::new(solid, details, faces, reach, tol, cancel)?;
        let own: Vec<Id<Face>> = faces
            .iter()
            .map(|f| sharp.face(*f))
            .collect::<Option<_>>()?;
        match &change(&sharp.solid, &own).ok()?[..] {
            [body] => Some(vec![sharp.round_again(body, tol)?]),
            _ => None,
        }
    })
}

/// Wie [`change_sharp`] für Körper mit Freiformrundungen: Sie lassen sich nicht mitführen. `None`:
/// Der Körper hat keine, sie sind selbst gemeint, oder sie lassen sich nicht entfernen.
pub(super) fn change_skins(
    solid: &Solid,
    faces: &[Id<Face>],
    tol: &Tolerance,
    change: &SharpChange<'_>,
) -> Option<Result<Vec<Solid>, FaceOpError>> {
    let known = faces.iter().all(|f| solid.faces.get(*f).is_some());
    let freeform = |f: &Face| matches!(f.surface, crate::Surface::Nurbs(_));
    if !known || !solid.faces.iter().any(|(_, f)| freeform(f)) {
        return None;
    }
    let sharp = Sharp::without_skins(solid, tol)?;
    let own: Vec<Id<Face>> = faces
        .iter()
        .map(|f| sharp.face(*f))
        .collect::<Option<_>>()?;
    Some(change(&sharp, &own).and_then(|bodies| match &bodies[..] {
        [body] => Ok(vec![
            sharp
                .round_again(body, tol)
                .ok_or(FaceOpError::RoundTooBig)?,
        ]),
        _ => Err(FaceOpError::RoundTooBig),
    }))
}

/// Haben beide Körper dieselben Flächen und Ecken?
fn same_body(a: &Solid, b: &Solid, tol: &Tolerance) -> bool {
    let corners = |x: &Solid, y: &Solid| {
        x.vertices.iter().all(|(_, v)| {
            let mut all = y.vertices.iter();
            all.any(|(_, w)| v.point.distance(w.point) <= SAME_CORNER.max(tol.linear))
        })
    };
    let size = |x: &crate::Surface, y: &crate::Surface| match (radius_of(x), radius_of(y)) {
        (Some(r), Some(q)) => (r - q).abs() <= SAME_SIZE,
        (None, None) => true,
        _ => false,
    };
    a.faces.len() == b.faces.len()
        && a.vertices.len() == b.vertices.len()
        && corners(a, b)
        && corners(b, a)
        && a.faces.iter().all(|(_, f)| {
            b.faces.iter().any(|(_, g)| {
                f.tag == g.tag && size(&f.surface, &g.surface) && similar(&f.surface, &g.surface)
            })
        })
}

/// Derselbe Träger, gleich herum oder umgekehrt.
fn similar(a: &crate::Surface, b: &crate::Surface) -> bool {
    use crate::Surface::{Cone, Plane};
    match (a, b) {
        (Plane { frame: f }, Plane { frame: g }) => {
            f.z.cross(g.z).length() <= SAME_SIZE
                && (g.origin - f.origin).dot(f.z).abs() <= SAME_CORNER
        }
        (Cone { .. }, Cone { .. }) => a.frame().z.cross(b.frame().z).length() <= SAME_SIZE,
        // Ovale und Freiformflächen bleiben beim Runden, wie sie sind.
        _ => {
            std::mem::discriminant(a) == std::mem::discriminant(b)
                && (radius_of(a).is_none() || same_place(a, b))
        }
    }
}
