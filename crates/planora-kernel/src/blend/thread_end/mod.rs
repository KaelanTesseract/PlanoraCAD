//! Fase und Rundung an der Stirn eines fertigen modellierten Gewindes (T-C5).
//!
//! Die allgemeine Rundung verliert dort die Bahn: Die Flanken treffen die Stirn unter etwa 30°
//! und 150°, und die Flächen des Gewindes sind an der Stirn oft niedriger als das Maß. Weil die
//! Gestalt genau bekannt ist, wird die Stirn hier neu gebaut: Die Abschnitte des Gewindes bis
//! unter die Streifen fallen weg, an ihre Stelle kommt das Netz aus [`plan`]. Der Rest des
//! Körpers bleibt unberührt.

mod end;
mod fit;
mod plan;
mod shape;

use super::topo::edge_sides;
use super::{BlendEdge, BlendError, BlendKind, BlendRequest, Blended, show_num};
use crate::boolean::sew::without_unused;
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::nurbs_surface::NurbsSurfaceData;
use crate::topology::{
    Edge, Face, FaceTag, HalfEdge, Loop, Solid, Vertex, connected_shells, edge_uses,
};
use crate::validate::validate_with;
use end::{Section, ThreadEnd};
use plan::{Border, Plan, Point};
use planora_i18n::tr;
use planora_math::{DVec3, Frame, TAU, Tolerance};
use shape::{Law, Part, Shape};
use std::sync::Arc;

/// So viel unter den Streifen muss vom Gewinde bleiben, als Anteil der Steigung.
const SPARE: f64 = 0.02;
/// Überstand der neuen Freiformflächen über ihren Rand, als Anteil ihrer Breite.
const OVERHANG: f64 = 0.03;
/// Runde Flächen reichen höchstens so weit herum; sonst werden sie geteilt.
const WIDEST: f64 = 0.9 * TAU;
/// Proben je Grenze für die Ausdehnung der Flächen.
const EDGE_PROBES: usize = 16;
/// Raster der Volumenschätzung (Winkel, Tiefe).
const VOLUME_GRID: [usize; 2] = [240, 120];

/// Baut die Stirnen, deren Kanten die Anfrage nennt. `None`: Keine Kante liegt an der Stirn
/// eines modellierten Gewindes. Kanten anderswo übernimmt `others`, vor den Stirnen.
pub(super) fn blend_thread_ends(
    solid: &Solid,
    request: &BlendRequest,
    tol: &Tolerance,
    others: impl Fn(&BlendRequest) -> Result<Blended, BlendError>,
) -> Option<Result<Blended, BlendError>> {
    let asked = |e: &Id<Edge>| request.edges.iter().any(|b| b.edge == *e);
    let ends: Vec<ThreadEnd> = all_ends(solid, tol)
        .into_iter()
        .filter(|end| end.rim().iter().any(asked))
        .collect();
    if ends.is_empty() {
        return None;
    }
    Some(at_ends(solid, request, tol, &ends, others))
}

fn all_ends(solid: &Solid, tol: &Tolerance) -> Vec<ThreadEnd> {
    let uses = edge_uses(solid);
    let mut out = Vec::new();
    for (id, face) in solid.faces.iter() {
        if matches!(face.surface, Surface::Plane { .. }) {
            let rings = 0..=face.inner.len();
            out.extend(rings.filter_map(|r| ThreadEnd::find(solid, &uses, id, r, tol)));
        }
    }
    out
}

fn at_ends(
    solid: &Solid,
    request: &BlendRequest,
    tol: &Tolerance,
    ends: &[ThreadEnd],
    others: impl Fn(&BlendRequest) -> Result<Blended, BlendError>,
) -> Result<Blended, BlendError> {
    let mut wanted: Vec<BlendEdge> = Vec::new();
    for edge in &request.edges {
        if !wanted.iter().any(|w| w.edge == edge.edge) {
            wanted.push(*edge);
        }
    }
    // Namen und Maße, bevor sich die Kennungen ändern.
    let mut jobs = Vec::new();
    for end in ends {
        let places = end.rim().map(|e| wanted.iter().position(|w| w.edge == e));
        let [Some(a), Some(b), Some(c), Some(d)] = places else {
            return Err(BlendError::NotBlendable(tr!(
                "kernel-blend-thread-all-edges"
            )));
        };
        let law = law(solid, end, &request.kind, &wanted)?;
        jobs.push((end.frame, law, [a, b, c, d]));
    }
    let at_end = |e: Id<Edge>| ends.iter().any(|end| end.rim().contains(&e));
    let rest: Vec<BlendEdge> = wanted.iter().filter(|w| !at_end(w.edge)).copied().collect();
    let mut out = if rest.is_empty() {
        Blended {
            solid: solid.clone(),
            volume_change: 0.0,
            volume_scale: 0.0,
            edges: Vec::new(),
        }
    } else {
        others(&BlendRequest {
            edges: rest,
            ..request.clone()
        })?
    };
    let word = if request.kind.is_chamfer() {
        "Fase"
    } else {
        "Rundung"
    };
    // Nach den Namen der übrigen Kanten weiterzählen, in der Reihenfolge der Anfrage.
    let taken = out.edges.len();
    let mut order: Vec<usize> = jobs.iter().flat_map(|j| j.2).collect();
    order.sort_unstable();
    for (frame, law, places) in &jobs {
        let names = places.map(|p| {
            let n = order.iter().position(|o| *o == p).unwrap_or(0);
            format!("{word} {}", taken + n + 1)
        });
        let end = all_ends(&out.solid, tol)
            .into_iter()
            .find(|e| {
                e.frame.origin.distance(frame.origin) <= tol.linear && e.frame.z.dot(frame.z) > 0.0
            })
            .ok_or_else(unsuited)?;
        let (built, change) = rebuilt(&out.solid, &end, *law, &names, tol)?;
        out.solid = built;
        out.volume_change += change;
        out.volume_scale += change.abs();
    }
    out.edges.extend(order.iter().map(|i| wanted[*i].edge));
    Ok(out)
}

fn unsuited() -> BlendError {
    BlendError::Unsupported(tr!("kernel-blend-thread-shape"))
}

/// Das Maß als Streifengesetz; Fläche 1 der Fase muss rundum dieselbe Seite sein.
fn law(
    solid: &Solid,
    end: &ThreadEnd,
    kind: &BlendKind,
    wanted: &[BlendEdge],
) -> Result<Law, BlendError> {
    let law = match *kind {
        BlendKind::Fillet { radius } => Law::Fillet(radius),
        BlendKind::ChamferEqual { distance } => Law::Chamfer {
            flat: distance,
            side: distance,
        },
        BlendKind::ChamferTwo {
            distance1,
            distance2,
        } => {
            let mut sides = Vec::new();
            for w in wanted.iter().filter(|w| end.rim().contains(&w.edge)) {
                sides.push(edge_sides(solid, w.edge, w.first_face)?.a.face == end.plane);
            }
            // Ohne Vorgabe zählt die erste Kante.
            let given = wanted.iter().any(|w| w.first_face.is_some());
            if given && sides.iter().any(|s| *s != sides[0]) {
                return Err(BlendError::NotBlendable(tr!(
                    "kernel-blend-thread-same-side"
                )));
            }
            let (flat, side) = if sides[0] {
                (distance1, distance2)
            } else {
                (distance2, distance1)
            };
            Law::Chamfer { flat, side }
        }
        BlendKind::ChamferAngle { .. } | BlendKind::VariableFillet { .. } => {
            return Err(BlendError::NotBlendable(tr!("kernel-blend-thread-kind")));
        }
    };
    let size = match law {
        Law::Chamfer { flat, side } => flat.max(side),
        Law::Fillet(r) => r,
    };
    let height = end.crest - end.root;
    if size >= height {
        let floor = (height * 1e3).floor() / 1e3;
        return Err(BlendError::NotBlendable(tr!(
            "kernel-blend-thread-too-large",
            limit = planora_i18n::len_arg(floor, show_num(floor)),
            unit = planora_i18n::unit_symbol()
        )));
    }
    Ok(law)
}

fn rebuilt(
    solid: &Solid,
    end: &ThreadEnd,
    law: Law,
    names: &[String; 4],
    tol: &Tolerance,
) -> Result<(Solid, f64), BlendError> {
    let mut shape = end.shape(law);
    let deepest = shape.measure().ok_or_else(unsuited)?;
    let spare = SPARE * TAU / shape.turn;
    let need = shape.depth(deepest) + spare;
    let last = (1..end.sections.len())
        .find(|k| end.sections[*k].depth >= need)
        .ok_or_else(|| BlendError::NotBlendable(tr!("kernel-blend-thread-too-short")))?;
    let floor = &end.sections[last];
    shape.floor = shape.run(floor.depth);
    check_room(solid, end, &shape, last)?;
    // Runde Flächen sollen nicht ganz um die Achse reichen; dann bleiben die Abschnitte des
    // Gewindes dazwischen erhalten.
    let wall = shape.depth(shape.wall_end());
    let width = [
        end.flanks[0].at - end.flanks[1].at,
        TAU - (end.flanks[0].at - end.flanks[1].at),
    ];
    let long = shape.turn * (floor.depth - wall) + width[0].max(width[1]) > WIDEST;
    if long {
        shape.bands = end.sections[1..last]
            .iter()
            .map(|s| s.depth)
            .filter(|d| (d - wall).abs() > spare && *d > 0.5 * wall)
            .map(|d| shape.run(d))
            .collect();
    }
    let fine_to = shape.run(need).min(shape.floor);
    let plan = plan::plan(&shape, fine_to).ok_or_else(unsuited)?;
    let change = volume_change(&shape, deepest);
    let builder = Builder {
        end,
        shape: &shape,
        plan: &plan,
        last,
        names,
        out: solid.clone(),
        corners: Vec::new(),
    };
    let built = builder.build()?;
    validate_with(&built, tol).map_err(|e| BlendError::ResultInvalid(e.to_string()))?;
    Ok((built, change))
}

/// Liegt außer dem Gewinde selbst nichts im Bereich der Streifen?
fn check_room(
    solid: &Solid,
    end: &ThreadEnd,
    shape: &Shape,
    last: usize,
) -> Result<(), BlendError> {
    let own: Vec<Id<Face>> = end.faces[..last].iter().flatten().copied().collect();
    let lowest = shape.root - shape.flat();
    let depth = end.sections[last].depth;
    let margin = 0.01 * (shape.crest - shape.root);
    let inside = |p: DVec3| {
        let q = end.frame.to_local(p);
        let s = shape.side * q.x.hypot(q.y);
        s > lowest - margin && q.z > -depth + margin && q.z < margin
    };
    let blocked = || BlendError::NotBlendable(tr!("kernel-blend-thread-neighbour"));
    for (id, face) in solid.faces.iter() {
        if own.contains(&id) {
            continue;
        }
        let rings = std::iter::once(&face.outer).chain(&face.inner).enumerate();
        for (_, ring) in rings.filter(|(k, _)| id != end.plane || *k != end.ring) {
            for h in &ring.half_edges {
                let e = &solid.edges[h.edge];
                let n = 4 * EDGE_PROBES;
                let at = |k: usize| e.t0 + (e.t1 - e.t0) * k as f64 / n as f64;
                // Außen endet das Gewinde am Umriss; ein Rand weiter außen gehört zu einem
                // anderen Teil des Körpers und stört nur, wenn er in die Tiefe reicht.
                if (0..=n).any(|k| inside(e.curve.point(at(k)))) && !beyond(end, shape, e) {
                    return Err(blocked());
                }
            }
        }
        // Wölbungen, die kein Rand zeigt.
        if let Some(r) = &face.patch
            && !matches!(face.surface, Surface::Plane { .. })
        {
            let n = EDGE_PROBES;
            let part = |a: f64, b: f64, k: usize| a + (b - a) * k as f64 / n as f64;
            let hit = (0..=n * n + 2 * n).any(|k| {
                let (i, j) = (k % (n + 1), k / (n + 1));
                let p = face.surface.point(part(r.u0, r.u1, i), part(r.v0, r.v1, j));
                inside(p) && shape.side * radius(end, p) < shape.crest + margin
            });
            if hit {
                return Err(blocked());
            }
        }
    }
    Ok(())
}

fn radius(end: &ThreadEnd, p: DVec3) -> f64 {
    let q = end.frame.to_local(p);
    q.x.hypot(q.y)
}

/// Liegt die Kante ganz jenseits der Spitze, also in der Luft vor dem Gewinde?
fn beyond(end: &ThreadEnd, shape: &Shape, e: &Edge) -> bool {
    (0..=EDGE_PROBES).all(|k| {
        let t = e.t0 + (e.t1 - e.t0) * k as f64 / EDGE_PROBES as f64;
        shape.side * radius(end, e.curve.point(t)) > shape.crest
    })
}

/// Abgetragenes Volumen (negativ), aus dem Umriss ausgezählt.
fn volume_change(shape: &Shape, end: f64) -> f64 {
    let raw = |phi: f64, w: f64| {
        let flank = |i| {
            shape
                .value(Part::Flank(i, 0, 0), phi, w)
                .unwrap_or(shape.root)
        };
        flank(0).min(flank(1)).clamp(shape.root, shape.crest)
    };
    let [n, m] = VOLUME_GRID;
    let mut sum = 0.0;
    for j in 0..m {
        let (w0, w1) = (end * j as f64 / m as f64, end * (j + 1) as f64 / m as f64);
        let w = 0.5 * (w0 + w1);
        let high = shape.depth(w1) - shape.depth(w0);
        let middle = 0.5 * (shape.flanks[0].at + shape.flanks[1].at) + shape.turn * shape.depth(w);
        for i in 0..n {
            let phi = middle + TAU * ((i as f64 + 0.5) / n as f64 - 0.5);
            let (_, s) = shape.top(phi, w);
            let before = raw(phi, w);
            sum += 0.5 * (before * before - s * s) * shape.side * high * TAU / n as f64;
        }
    }
    -sum.abs()
}

struct Builder<'a> {
    end: &'a ThreadEnd,
    shape: &'a Shape,
    plan: &'a Plan,
    last: usize,
    names: &'a [String; 4],
    out: Solid,
    corners: Vec<Id<Vertex>>,
}

/// Neue Kante mit ihrer Richtung von links nach rechts.
#[derive(Clone, Copy)]
struct Laid {
    half: HalfEdge,
    border: usize,
}

impl Builder<'_> {
    fn build(mut self) -> Result<Solid, BlendError> {
        for corner in &self.plan.corners {
            let p = self.place(corner.at, corner.s);
            let floor = &self.end.sections[self.last];
            // Am unteren Rand gelten die Ecken des Gewindes.
            let at_floor = (corner.at.w - self.shape.floor).abs() < 1e-9;
            let near = |v: &Id<Vertex>| self.out.vertices[*v].point.distance(p) < 1e-5;
            let id = if at_floor {
                *floor
                    .corners
                    .iter()
                    .find(|v| near(v))
                    .ok_or_else(unsuited)?
            } else {
                self.out.add_vertex(p)
            };
            self.corners.push(id);
        }
        let borders = &self.plan.borders;
        let mut laid = Vec::with_capacity(borders.len());
        for (i, border) in borders.iter().enumerate() {
            laid.push(Laid {
                half: self.edge(border)?,
                border: i,
            });
        }
        let mut faces = Vec::new();
        let mut outline = Vec::new();
        for region in 0..self.plan.regions.len() {
            let mut chain = Vec::new();
            for l in &laid {
                let [upper, lower] = borders[l.border].regions;
                if upper == region {
                    chain.push(l.half);
                }
                if lower == region {
                    chain.push(turned(l.half));
                }
            }
            if chain.is_empty() {
                continue;
            }
            // Von außen gesehen gegen den Uhrzeiger: unten in Richtung `phi`, sofern `phi`
            // rechtsherum zählt und die Fläche nach außen zeigt.
            if self.end.hand * self.shape.side < 0.0 {
                chain = chain.into_iter().map(turned).collect();
            }
            let parts = borders
                .iter()
                .find_map(|b| (0..2).find(|k| b.regions[*k] == region).map(|k| b.parts[k]));
            match parts {
                Some(Part::Plane) => outline = self.closed(chain)?,
                Some(Part::Floor) | None => {}
                Some(_) => {
                    let ring = self.closed(chain)?;
                    faces.push(self.face(region, ring)?);
                }
            }
        }
        if outline.is_empty() {
            return Err(unsuited());
        }
        self.finish(faces, outline)
    }

    fn place(&self, at: Point, s: f64) -> DVec3 {
        let q = self.shape.flat_point(at.phi, s);
        self.end
            .frame
            .point(q.x, self.end.hand * q.y, -self.shape.depth(at.w))
    }

    /// Punkt einer Grenze, auf dem Teil mit der einfacheren Fläche.
    fn on(&self, border: &Border, at: Point) -> Option<DVec3> {
        let [a, b] = border.parts;
        let plain = |p: &Part| matches!(p, Part::Strip(..));
        let s = [a, b]
            .iter()
            .filter(|p| !plain(p))
            .chain([a, b].iter().filter(|p| plain(p)))
            .find_map(|p| self.shape.value(*p, at.phi, at.w))?;
        Some(self.place(at, s))
    }

    fn edge(&mut self, border: &Border) -> Result<HalfEdge, BlendError> {
        let [from, to] = border.corners.map(|c| self.corners[c]);
        if border.parts[1] == Part::Floor {
            let floor: &Section = &self.end.sections[self.last];
            let kind = match border.parts[0] {
                Part::Crest(..) => 0,
                Part::Flank(0, ..) => 1,
                Part::Root(_) => 2,
                Part::Flank(..) => 3,
                _ => return Err(unsuited()),
            };
            let edge = floor.edges[kind];
            let e = &self.out.edges[edge];
            let forward = (e.start, e.end) == (from, to);
            if !forward && (e.end, e.start) != (from, to) {
                return Err(unsuited());
            }
            return Ok(HalfEdge { edge, forward });
        }
        let level = border.ends[0].w == border.ends[1].w
            || (border.ends[0].w - border.ends[1].w).abs() < 1e-12;
        let round = !border
            .parts
            .iter()
            .any(|p| matches!(p, Part::Strip(..) | Part::Flank(..)));
        if level && round {
            let w = border.ends[0].w;
            let part = border
                .parts
                .iter()
                .copied()
                .find(|p| *p != Part::Plane)
                .ok_or_else(unsuited)?;
            let s = self
                .shape
                .value(part, border.ends[0].phi, w)
                .ok_or_else(unsuited)?;
            let circle = Curve::Circle {
                frame: self.level(self.shape.depth(w)),
                radius: self.shape.side * s,
            };
            let [a, b] = border.ends.map(|e| self.end.hand * e.phi);
            // Kreise laufen immer mit wachsendem Winkel.
            let edge = if a < b {
                self.out.add_edge(circle, a, b, from, to)
            } else {
                self.out.add_edge(circle, b, a, to, from)
            };
            return Ok(HalfEdge {
                edge,
                forward: a < b,
            });
        }
        let ends = [from, to].map(|v| self.out.vertices[v].point);
        let point = |x: f64| self.on(border, self.shape.on_border(border, x)?);
        let curve = fit::curve(point, ends)
            .map_err(|e| BlendError::ResultInvalid(e.to_string()))?
            .ok_or_else(unsuited)?;
        let edge = self.out.add_edge(Curve::nurbs(curve), 0.0, 1.0, from, to);
        Ok(HalfEdge {
            edge,
            forward: true,
        })
    }

    /// Rahmen der Achse in der Tiefe `depth`.
    fn level(&self, depth: f64) -> Frame {
        let f = &self.end.frame;
        Frame {
            origin: f.origin - f.z * depth,
            ..*f
        }
    }

    /// Ordnet die Halbkanten zu einer geschlossenen Schleife.
    fn closed(&self, mut chain: Vec<HalfEdge>) -> Result<Vec<HalfEdge>, BlendError> {
        let mut out = vec![chain.remove(0)];
        while !chain.is_empty() {
            let at = self.out.half_edge_end(out[out.len() - 1]);
            let mut next = (0..chain.len()).filter(|i| self.out.half_edge_start(chain[*i]) == at);
            let (Some(i), None) = (next.next(), next.next()) else {
                return Err(unsuited());
            };
            out.push(chain.remove(i));
        }
        let first = self.out.half_edge_start(out[0]);
        if self.out.half_edge_end(out[out.len() - 1]) != first {
            return Err(unsuited());
        }
        Ok(out)
    }

    /// Punkte auf dem Rand eines Bereichs, die Winkel fortlaufend ab dem Zahn 0 gezählt.
    fn rim(&self, region: usize) -> Result<(Part, Vec<Point>), BlendError> {
        let turns = |p: Part| match p {
            Part::CrestBlend(n) | Part::Crest(n, _) | Part::Strip(_, n) | Part::Flank(_, n, _) => {
                Some(n)
            }
            _ => None,
        };
        let mut open: Vec<(&Border, Part)> = self
            .plan
            .borders
            .iter()
            .flat_map(|b| (0..2).map(move |k| (b, k)))
            .filter(|(b, k)| b.regions[*k] == region)
            .map(|(b, k)| (b, b.parts[k]))
            .collect();
        let (first, part) = *open.first().ok_or_else(unsuited)?;
        // Der Grund hat keine Zahnnummer: Dort schließt jede Grenze an die vorige an.
        let mut known: Vec<(usize, f64)> = vec![(first.corners[0], first.ends[0].phi)];
        let mut out = Vec::new();
        while !open.is_empty() {
            let next = open.iter().enumerate().find_map(|(i, (b, p))| {
                if let Some(n) = turns(*p) {
                    return Some((i, -TAU * f64::from(n)));
                }
                (0..2).find_map(|k| {
                    let (_, phi) = known.iter().find(|(c, _)| *c == b.corners[k])?;
                    Some((i, TAU * ((phi - b.ends[k].phi) / TAU).round()))
                })
            });
            let (i, shift) = next.ok_or_else(unsuited)?;
            let (border, _) = open.remove(i);
            for k in 0..2 {
                known.push((border.corners[k], border.ends[k].phi + shift));
            }
            for k in 0..=EDGE_PROBES {
                let x = k as f64 / EDGE_PROBES as f64;
                let at = self.shape.on_border(border, x).ok_or_else(unsuited)?;
                out.push(Point {
                    phi: at.phi + shift,
                    w: at.w,
                });
            }
        }
        Ok((part, out))
    }

    fn face(&self, region: usize, ring: Vec<HalfEdge>) -> Result<Face, BlendError> {
        let (part, points) = self.rim(region)?;
        let old = &self.end.faces;
        let blend = |i: usize| {
            Some(FaceTag {
                origin: 0,
                role: self.names[i].clone(),
            })
        };
        let (surface, patch, tag) = match part {
            Part::CrestBlend(_) => (self.ring_blend(self.shape.crest)?, None, blend(0)),
            Part::RootBlend => (self.ring_blend(self.shape.root)?, None, blend(2)),
            Part::Crest(..) => {
                let tag = self.out.faces[old[self.last - 1][0]].tag.clone();
                (self.wall(self.shape.crest), None, tag)
            }
            Part::Root(_) => {
                let tag = self.out.faces[old[self.last - 1][2]].tag.clone();
                (self.wall(self.shape.root), None, tag)
            }
            Part::Strip(i, _) => {
                let (surface, patch) = self.strip(i, &points)?;
                (surface, Some(patch), blend(2 * i + 1))
            }
            Part::Flank(i, _, band) => {
                let (surface, patch) = self.flank(i, band, &points)?;
                let tag = self.out.faces[old[self.last - 1][2 * i + 1]].tag.clone();
                (surface, Some(patch), tag)
            }
            Part::Plane | Part::Floor => return Err(unsuited()),
        };
        let patch = match patch {
            Some(patch) => patch,
            None => self.round_patch(&surface, &points)?,
        };
        // Zu jedem Winkel und jeder Tiefe gehört genau ein Radius: Die Seite zur Luft zeigt also
        // immer vom Kern weg, auch wo die Neigung längs der Achse wechselt.
        let (u, v) = (0.5 * (patch.u0 + patch.u1), 0.5 * (patch.v0 + patch.v1));
        let normal = surface.normal(u, v);
        let p = self.end.frame.to_local(surface.point(u, v));
        let out = (self.end.frame.x * p.x + self.end.frame.y * p.y) * self.shape.side;
        Ok(Face {
            surface,
            same_sense: normal.dot(out) > 0.0,
            outer: Loop { half_edges: ring },
            inner: Vec::new(),
            patch: Some(patch),
            tag,
        })
    }

    fn wall(&self, s: f64) -> Surface {
        Surface::Cylinder {
            frame: self.end.frame,
            radius: self.shape.side * s,
        }
    }

    /// Kegel oder Ring an Spitze und Grund.
    fn ring_blend(&self, s: f64) -> Result<Surface, BlendError> {
        let side = self.shape.side;
        Ok(match self.shape.law {
            Law::Chamfer { flat, side: deep } => Surface::Cone {
                frame: self.end.frame,
                radius: side * (s - flat),
                slope: -side * flat / deep,
            },
            Law::Fillet(r) => {
                let major = side * (s - r);
                if major <= r {
                    return Err(unsuited());
                }
                Surface::Torus {
                    frame: self.level(r),
                    major,
                    minor: r,
                }
            }
        })
    }

    fn round_patch(&self, surface: &Surface, points: &[Point]) -> Result<UvRect, BlendError> {
        let hand = self.end.hand;
        let [u0, u1] = range(points.iter().map(|p| hand * p.phi));
        let [w0, w1] = range(points.iter().map(|p| p.w));
        if u1 - u0 >= TAU {
            return Err(unsuited());
        }
        let [v0, v1] = match surface {
            // Winkel am Rohr: oben an der Stirn 90°, an der Wand 0° (außen) oder 180° (innen).
            Surface::Torus { .. } => {
                let quarter = 0.25 * TAU;
                if self.shape.side > 0.0 {
                    [quarter - w1, quarter - w0]
                } else {
                    [quarter + w0, quarter + w1]
                }
            }
            _ => [-self.shape.depth(w1), -self.shape.depth(w0)],
        };
        Ok(UvRect { u0, u1, v0, v1 })
    }

    fn strip(&self, i: usize, points: &[Point]) -> Result<(Surface, UvRect), BlendError> {
        let places: Option<Vec<(f64, f64)>> = points
            .iter()
            .map(|p| self.shape.strip_place(i, p.phi, p.w))
            .collect();
        let places = places.ok_or_else(unsuited)?;
        let [u0, u1] = range(places.iter().map(|p| p.0));
        let [v0, v1] = range(places.iter().map(|p| p.1.clamp(0.0, 1.0)));
        let wide = |a: f64, b: f64| [a - OVERHANG * (b - a), b + OVERHANG * (b - a)];
        let straight = matches!(self.shape.law, Law::Chamfer { .. });
        let point = |u: f64, x: f64| {
            let (q, w) = self.shape.strip_point(i, u, x)?;
            Some(
                self.end
                    .frame
                    .point(q.x, self.end.hand * q.y, -self.shape.depth(w)),
            )
        };
        let surface = freeform(fit::surface(point, wide(u0, u1), wide(v0, v1), straight))?;
        Ok((surface, UvRect { u0, u1, v0, v1 }))
    }

    /// Flanke, falls nötig über den Grund hinaus verlängert. Richtung und Maßstab der Parameter
    /// folgen dem Stück darunter, damit die Teilung zwischen beiden unsichtbar bleibt.
    fn flank(
        &self,
        i: usize,
        band: usize,
        points: &[Point],
    ) -> Result<(Surface, UvRect), BlendError> {
        let shape = self.shape;
        let height = shape.crest - shape.root;
        // Abschnitt der Höhe: von `high` (näher an der Stirn) bis `low`.
        let edge = |k: usize| shape.bands.get(k).map(|w| shape.depth(*w));
        let low = edge(band).unwrap_or(self.end.sections[self.last].depth);
        let high = if band == 0 {
            0.0
        } else {
            edge(band - 1).unwrap_or(0.0)
        };
        // Lage der Parameter am alten Stück.
        let old = &self.out.faces[self.end.faces[self.last - 1][2 * i + 1]].surface;
        let local = |u: f64, v: f64| self.end.frame.to_local(old.point(u, v));
        let at = local(0.0, 0.5);
        let from_crest = (shape.side * at.x.hypot(at.y) - shape.crest).abs() < 0.5 * height;
        let toward_end = local(0.5, 1.0).z > local(0.5, 0.0).z;
        let to_u = |down: f64| if from_crest { down } else { 1.0 - down };
        let to_v = |up: f64| if toward_end { up } else { 1.0 - up };
        // `down`: 0 an der Spitze, 1 am Grund. `up`: 0 unten, 1 oben.
        let place = |p: &Point| {
            let depth = shape.depth(p.w);
            let s = shape.value(Part::Flank(i, 0, 0), p.phi, p.w).unwrap_or(0.0);
            (
                to_u((shape.crest - s) / height),
                to_v((low - depth) / (low - high)),
            )
        };
        let [u0, u1] = range(points.iter().map(|p| place(p).0));
        let [v0, v1] = range(points.iter().map(|p| place(p).1));
        let snap = |x: f64| {
            if (x - x.round()).abs() < 1e-9 {
                x.round()
            } else {
                x
            }
        };
        let [u0, u1, v0, v1] = [u0, u1, v0, v1].map(snap);
        // Über die Stirn steht die Fläche etwas hinaus.
        let above = if high == 0.0 { OVERHANG } else { 0.0 };
        let heights = if toward_end {
            [0.0, 1.0 + above]
        } else {
            [-above, 1.0]
        };
        let spread = |x: f64| if x > 1.0 { x - 1.0 + OVERHANG } else { 0.0 };
        let past = spread(if from_crest { u1 } else { 1.0 - u0 });
        // Der Umriss wird von seiner Tiefe `bottom` aus geschraubt.
        let bottom = self.end.patterns[i].1;
        let place = |x: f64| {
            let (phi, s) = shape.flank_point(i, x, bottom);
            let q = shape.flat_point(phi, s);
            self.end.frame.point(q.x, self.end.hand * q.y, -bottom)
        };
        let floor = &self.out.edges[self.end.patterns[i].0];
        let Curve::Nurbs(outline) = &floor.curve else {
            return Err(unsuited());
        };
        let fitted = fit::profile(outline, from_crest, past, place);
        let broken = |e: planora_math::nurbs::NurbsError| BlendError::ResultInvalid(e.to_string());
        let outline = fitted.map_err(broken)?.ok_or_else(unsuited)?;
        let rise = |v: f64| if toward_end { v } else { 1.0 - v } * (low - high);
        let axis = self.end.frame;
        let surface = fit::screw(&outline, heights, &axis, |v| {
            let up = bottom - low + rise(v);
            (-self.end.hand * shape.turn * up, up)
        });
        let surface = freeform(surface.map(Some))?;
        Ok((surface, UvRect { u0, u1, v0, v1 }))
    }

    /// Setzt die neuen Flächen ein und nimmt die alten Abschnitte heraus.
    fn finish(mut self, faces: Vec<Face>, outline: Vec<HalfEdge>) -> Result<Solid, BlendError> {
        let gone: Vec<Id<Face>> = self.end.faces[..self.last]
            .iter()
            .flatten()
            .copied()
            .collect();
        let mut result = Solid {
            vertices: std::mem::take(&mut self.out.vertices),
            edges: std::mem::take(&mut self.out.edges),
            ..Solid::new()
        };
        for (id, face) in self.out.faces.iter() {
            if gone.contains(&id) {
                continue;
            }
            let mut face = face.clone();
            if id == self.end.plane {
                let ring = Loop {
                    half_edges: outline.clone(),
                };
                match self.end.ring {
                    0 => face.outer = ring,
                    k => face.inner[k - 1] = ring,
                }
            }
            result.add_face(face);
        }
        for face in faces {
            result.add_face(face);
        }
        let mut result = without_unused(&result);
        result.shells = connected_shells(&result);
        Ok(result)
    }
}

fn turned(h: HalfEdge) -> HalfEdge {
    HalfEdge {
        forward: !h.forward,
        ..h
    }
}

fn range(values: impl Iterator<Item = f64>) -> [f64; 2] {
    values.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| {
        [a.min(x), b.max(x)]
    })
}

fn freeform(
    made: Result<Option<planora_math::nurbs::NurbsSurface>, planora_math::nurbs::NurbsError>,
) -> Result<Surface, BlendError> {
    let broken = |e: String| BlendError::ResultInvalid(e);
    let surface = made
        .map_err(|e| broken(e.to_string()))?
        .ok_or_else(unsuited)?;
    let data = NurbsSurfaceData::new(surface, false, false).map_err(|e| broken(e.to_string()))?;
    Ok(Surface::Nurbs(Arc::new(data)))
}
