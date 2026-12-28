//! Rundungen entfernen und neu bilden: Verjüngen mit Rundungen und Fasen (T-B29, T-D2): Die Rundungen verschwinden, die scharfen
//! Flächen werden geändert, und die neuen Kanten bekommen das alte Maß. So rechnet Fusion laut
//! Messung `2026-12-28-restpunkte-messung.md`.
//!
//! Der Körper wird nur so umgebaut, wenn sich seine Rundungen am unveränderten scharfen Körper
//! genau wiederherstellen lassen. Alles andere bleibt beim alten Weg.

use super::detail::{Detail, Details, radius_of};
use super::edit::fill;
use super::error::FaceOpError;
use super::hull::Hull;
use super::motion::{EditPath, Motion, inner_point, same_place};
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
            details.get(*f).is_some_and(|d| touches(d) || stops())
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

impl Sharp {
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
        let mut marked = solid.clone();
        let tags = solid.faces.iter().map(|(_, f)| f.tag.clone()).collect();
        for (id, _) in solid.faces.iter() {
            marked.faces[id].tag = Some(mark(id));
        }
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
        // Große Maße zuerst: An einer Ecke läuft die kleinere Rundung über die größere.
        sharp.rounds.sort_by(|x, y| {
            let chamfer = |r: &Round| r.kind.is_chamfer();
            y.size.total_cmp(&x.size).then(chamfer(x).cmp(&chamfer(y)))
        });
        let again = sharp.round_again(&sharp.solid, tol)?;
        same_body(&tidy(solid), &again, tol).then_some(sharp)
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
            // Eine verschwundene Kante kann keine Rundung mehr tragen.
            if !group.clone().all(|k| found.iter().any(|(_, f)| *f == k)) {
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
            let mut next = blend(&body, &request, tol).ok()?.solid;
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
        let mut beside: Vec<Vec<Id<Face>>> = vec![Vec::new(); next.faces.len()];
        for u in edge_uses(next) {
            for (f, ..) in &u {
                beside[f.index()].extend(u.iter().filter_map(|(g, ..)| origin(next, *g)));
            }
        }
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
                        .filter(|(_, k)| {
                            let two = &self.rounds[*k].supports;
                            two.iter().all(|f| beside[id.index()].contains(f))
                        })
                        .min_by(|x, y| {
                            let gap = |e: Id<Edge>| gap(&body.edges[e], p);
                            gap(x.0).total_cmp(&gap(y.0))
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
    let sharp = Sharp::new(solid, details, faces, Reach::Corners, tol, cancel)?;
    let own: Vec<Id<Face>> = faces
        .iter()
        .map(|f| sharp.face(*f))
        .collect::<Option<_>>()?;
    match &change(&sharp.solid, &own).ok()?[..] {
        [body] => Some(vec![sharp.round_again(body, tol)?]),
        _ => None,
    }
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
