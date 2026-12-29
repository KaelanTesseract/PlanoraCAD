//! Findet das ebene Ende eines modellierten Gewindes am fertigen Körper und liest seine Maße aus
//! den Flächen. Es zählt nur, was wirklich da ist: vier Umrissstücke und darunter Abschnitte aus
//! je vier Flächen, wie sie der Gewindebau anlegt.

use super::fit::is_outline;
use super::shape::{Flank, Law, Ripple, Shape};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::thread_form::is_thread_flank;
use crate::topology::{Edge, EdgeUse, Face, HalfEdge, Loop, Solid, Vertex};
use planora_math::{Frame, PI, TAU, Tolerance};

/// Abweichung der Flanken von der Schraubenfläche (mm).
const HELIX_TOL: f64 = 5e-6;
/// Proben je Kante, um Winkel fortlaufend zu zählen.
const TURN_STEPS: usize = 32;

/// Umriss des Gewindes in einer Höhe. Reihenfolge überall: Spitze, Flanke dahinter, Grund,
/// Flanke davor; Ecke `i` liegt am Anfang von Stück `i`.
#[derive(Clone, Debug)]
pub(super) struct Section {
    pub depth: f64,
    pub edges: [Id<Edge>; 4],
    pub corners: [Id<Vertex>; 4],
}

#[derive(Clone, Debug)]
pub(super) struct ThreadEnd {
    /// Ebene Fläche und Schleife (0 = außen).
    pub plane: Id<Face>,
    pub ring: usize,
    /// Ursprung auf der Achse in der Stirn, `z` aus dem Material heraus.
    pub frame: Frame,
    /// 1, wenn die Winkel in Richtung der Gänge rechtsherum um `frame.z` laufen, sonst −1.
    pub hand: f64,
    pub side: f64,
    pub crest: f64,
    pub root: f64,
    pub turn: f64,
    pub flanks: [Flank; 2],
    /// Je Flanke die Kante, aus der sie geschraubt ist, und deren Tiefe.
    pub patterns: [(Id<Edge>, f64); 2],
    /// Von der Stirn nach innen; der erste ist die Stirn selbst.
    pub sections: Vec<Section>,
    /// Flächen zwischen Abschnitt `k` und `k + 1`.
    pub faces: Vec<[Id<Face>; 4]>,
}

/// Flächen und Umriss eines Abschnitts in Schleifenreihenfolge.
struct Ring {
    faces: [Id<Face>; 4],
    edges: [Id<Edge>; 4],
    /// Ecke `i` am Ende von Stück `i`.
    corners: [Id<Vertex>; 4],
}

fn ring_of(face: &Face, ring: usize) -> Option<&Loop> {
    if ring == 0 {
        Some(&face.outer)
    } else {
        face.inner.get(ring - 1)
    }
}

fn other_face(uses: &[Vec<EdgeUse>], edge: Id<Edge>, face: Id<Face>) -> Option<Id<Face>> {
    match uses.get(edge.index())?.as_slice() {
        [a, b] if a.0 == face && b.0 != face => Some(b.0),
        [a, b] if b.0 == face && a.0 != face => Some(a.0),
        _ => None,
    }
}

impl ThreadEnd {
    /// Der Umriss `ring` der ebenen Fläche `plane`, falls er das Ende eines Gewindes ist.
    pub fn find(
        solid: &Solid,
        uses: &[Vec<EdgeUse>],
        plane: Id<Face>,
        ring: usize,
        tol: &Tolerance,
    ) -> Option<ThreadEnd> {
        let face = &solid.faces[plane];
        let Surface::Plane { frame: flat } = &face.surface else {
            return None;
        };
        let up = if face.same_sense { flat.z } else { -flat.z };
        let mut outline: [HalfEdge; 4] =
            ring_of(face, ring)?.half_edges.as_slice().try_into().ok()?;
        let arc = |h: &HalfEdge| match &solid.edges[h.edge].curve {
            Curve::Circle { radius, .. } => Some(*radius),
            _ => None,
        };
        if arc(&outline[0]).is_none() {
            outline.rotate_left(1);
        }
        let side = if ring == 0 { 1.0 } else { -1.0 };
        let (r0, r1) = (arc(&outline[0])?, arc(&outline[2])?);
        if side * r0 < side * r1 {
            outline.rotate_left(2);
        }
        let (crest, root) = if side * r0 < side * r1 {
            (side * r1, side * r0)
        } else {
            (side * r0, side * r1)
        };
        let mut first = Ring {
            faces: [plane; 4],
            edges: outline.map(|h| h.edge),
            corners: outline.map(|h| solid.half_edge_end(h)),
        };
        for i in 0..4 {
            first.faces[i] = other_face(uses, first.edges[i], plane)?;
        }
        let Surface::Cylinder { frame: axis, .. } = &solid.faces[first.faces[0]].surface else {
            return None;
        };
        if axis.z.cross(up).length() > tol.angular.max(1e-9) {
            return None;
        }
        let origin = axis.origin + axis.z * axis.z.dot(flat.origin - axis.origin);
        let frame = Frame {
            origin,
            x: axis.x,
            y: up.cross(axis.x),
            z: up,
        };
        for (i, radius) in [(0, side * crest), (2, side * root)] {
            let Surface::Cylinder {
                frame: own,
                radius: r,
            } = &solid.faces[first.faces[i]].surface
            else {
                return None;
            };
            let off = frame.to_local(own.origin);
            if (r - radius).abs() > tol.linear
                || off.x.hypot(off.y) > tol.linear
                || own.z.cross(up).length() > tol.angular.max(1e-9)
            {
                return None;
            }
        }

        let mut rings = vec![first];
        let mut depths = vec![0.0];
        let mut turns = vec![0.0];
        while let Some((next, depth, turn)) = step(solid, uses, &frame, rings.last()?) {
            depths.push(depth);
            turns.push(turns.last()? + turn);
            rings.push(next);
        }
        if rings.len() < 2 {
            return None;
        }
        let rate = turns[1] / depths[1];
        let hand = rate.signum();
        let turn = rate.abs();
        // Eine Stufe mit anderer Steigung gehört nicht mehr dazu.
        let same = depths
            .iter()
            .zip(&turns)
            .take_while(|(d, t)| (**t - rate * **d).abs() * crest.abs() < HELIX_TOL)
            .count();
        rings.truncate(same);
        depths.truncate(same);
        if !(turn.is_finite() && turn > 0.0) || rings.len() < 2 {
            return None;
        }

        // In Richtung `phi` läuft die äußere Schleife bei `hand = 1` vorwärts.
        let forward = side * hand > 0.0;
        let order = if forward { [0, 1, 2, 3] } else { [0, 3, 2, 1] };
        let starts = if forward { [3, 0, 1, 2] } else { [0, 3, 2, 1] };
        let sweep = |i: usize| {
            let e = &solid.edges[rings[0].edges[order[i]]];
            Some(sweep(&frame, &e.curve, e.t0, e.t1).abs())
        };
        let begin = {
            let p = frame.to_local(solid.vertices[rings[0].corners[starts[0]]].point);
            hand * p.y.atan2(p.x)
        };
        let (width, behind, ground, before) = (sweep(0)?, sweep(1)?, sweep(2)?, sweep(3)?);
        if (width + behind + ground + before - TAU).abs() > 1e-6 {
            return None;
        }
        // Nach einem Schnitt ist der Umriss der Stirn nur genähert. Die Form der Flanke steht in
        // der Kante eines Abschnitts, aus der sie beim Anlegen des Gewindes geschraubt wurde.
        let pattern = |piece: usize| {
            let mut all = rings.iter().zip(&depths);
            all.find_map(|(r, depth)| {
                let edge = r.edges[order[piece]];
                is_outline(&solid.edges[edge]).then_some((edge, *depth))
            })
        };
        let patterns = [pattern(1)?, pattern(3)?];
        let flank = |i: usize, at: f64, width: f64| {
            let e = &solid.edges[patterns[i].0];
            let ripple = ripple(&frame, e, [side * crest, side * root], width.abs())?;
            Some(Flank {
                at,
                slope: (root - crest) / width,
                width,
                ripple,
            })
        };
        let end = ThreadEnd {
            plane,
            ring,
            frame,
            hand,
            side,
            crest,
            root,
            turn,
            flanks: [flank(0, begin + width, behind)?, flank(1, begin, -before)?],
            patterns,
            sections: rings
                .iter()
                .zip(&depths)
                .map(|(r, depth)| Section {
                    depth: *depth,
                    edges: order.map(|i| r.edges[i]),
                    corners: starts.map(|i| r.corners[i]),
                })
                .collect(),
            faces: rings[..rings.len() - 1]
                .iter()
                .map(|r| order.map(|i| r.faces[i]))
                .collect(),
        };
        end.is_helical(solid).then_some(end)
    }

    /// Umriss mit den Streifen des Gesetzes `law`.
    pub fn shape(&self, law: Law) -> Shape {
        Shape {
            side: self.side,
            turn: self.turn,
            crest: self.crest,
            root: self.root,
            flanks: self.flanks.clone(),
            law,
            bands: Vec::new(),
            floor: 0.0,
            springs: [[0.0; 2]; 2],
        }
    }

    /// Liegen die Flanken auf der Schraubenfläche, die aus dem Umriss folgt?
    fn is_helical(&self, solid: &Solid) -> bool {
        let shape = self.shape(Law::Fillet(1.0));
        self.faces.iter().all(|faces| {
            [(0, faces[1]), (1, faces[3])].into_iter().all(|(i, id)| {
                (0..25).all(|k| {
                    let (u, v) = (f64::from(k % 5) / 4.0, f64::from(k / 5) / 4.0);
                    let p = self.frame.to_local(solid.faces[id].surface.point(u, v));
                    let s = self.side * p.x.hypot(p.y);
                    let x = (self.crest - s) / (self.crest - self.root);
                    let (phi, near) = shape.flank_point(i, x, -p.z);
                    // Auf die Flanke: Der Winkel entscheidet, nicht der grobe Anteil.
                    let off = (self.hand * p.y.atan2(p.x) - phi) / TAU;
                    let off = (off - off.round()) * TAU;
                    (near + off * self.flanks[i].slope - s).abs() < HELIX_TOL
                })
            })
        })
    }

    /// Alle vier Kanten der Stirn.
    pub fn rim(&self) -> &[Id<Edge>; 4] {
        &self.sections[0].edges
    }
}

/// Der nächste Abschnitt unter `ring`, seine Tiefe und die Drehung bis dorthin.
fn step(
    solid: &Solid,
    uses: &[Vec<EdgeUse>],
    frame: &Frame,
    ring: &Ring,
) -> Option<(Ring, f64, f64)> {
    let mut far = ring.edges;
    let mut rails = [[ring.edges[0]; 2]; 4];
    for i in 0..4 {
        let face = &solid.faces[ring.faces[i]];
        let fits = match &face.surface {
            Surface::Cylinder { .. } => i % 2 == 0,
            surface => i % 2 == 1 && is_thread_flank(surface, face.tag.as_ref()),
        };
        let own: &[HalfEdge; 4] = face.outer.half_edges.as_slice().try_into().ok()?;
        if !fits || !face.inner.is_empty() {
            return None;
        }
        let at = own.iter().position(|h| h.edge == ring.edges[i])?;
        far[i] = own[(at + 2) % 4].edge;
        let touches = |e: Id<Edge>, v: Id<Vertex>| {
            let e = &solid.edges[e];
            e.start == v || e.end == v
        };
        let (a, b) = (own[(at + 1) % 4].edge, own[(at + 3) % 4].edge);
        let (before, behind) = (ring.corners[(i + 3) % 4], ring.corners[i]);
        rails[i] = if touches(a, before) && touches(b, behind) {
            [a, b]
        } else if touches(b, before) && touches(a, behind) {
            [b, a]
        } else {
            return None;
        };
    }
    let mut corners = ring.corners;
    let (mut depth, mut turn) = (0.0, 0.0);
    for i in 0..4 {
        let rail = rails[i][1];
        if rail != rails[(i + 1) % 4][0] {
            return None;
        }
        let e = &solid.edges[rail];
        let (way, end) = if e.start == ring.corners[i] {
            (sweep(frame, &e.curve, e.t0, e.t1), e.end)
        } else {
            (sweep(frame, &e.curve, e.t1, e.t0), e.start)
        };
        corners[i] = end;
        let down = -frame.to_local(solid.vertices[end].point).z;
        if i == 0 {
            (depth, turn) = (down, way);
        } else if (down - depth).abs() > 1e-7 || (way - turn).abs() > 1e-6 {
            return None;
        }
    }
    let above = -frame.to_local(solid.vertices[ring.corners[0]].point).z;
    if depth <= above {
        return None;
    }
    let mut faces = ring.faces;
    for i in 0..4 {
        // Am letzten Abschnitt steht hier schon die andere Stirn; dann endet der Gang.
        faces[i] = other_face(uses, far[i], ring.faces[i])?;
    }
    Some((
        Ring {
            faces,
            edges: far,
            corners,
        },
        depth,
        turn,
    ))
}

/// Abweichung der Umrisskante `e` von der gleichmäßigen Steigung zwischen den Radien `radii`
/// (Spitze, Grund) über den Winkel `width`.
fn ripple(frame: &Frame, e: &Edge, radii: [f64; 2], width: f64) -> Option<Ripple> {
    let Curve::Nurbs(curve) = &e.curve else {
        return None;
    };
    let polar = |t: f64| {
        let p = frame.to_local(curve.point(t));
        (p.y.atan2(p.x), p.x.hypot(p.y))
    };
    let from_crest = (polar(e.t0).1 - radii[0]).abs() < (polar(e.t0).1 - radii[1]).abs();
    let (begin, end) = if from_crest {
        (e.t0, e.t1)
    } else {
        (e.t1, e.t0)
    };
    let start = polar(begin).0;
    // Unter einer halben Umdrehung ist der Winkel eindeutig, darüber hilft der Radius nicht mehr.
    if width >= PI {
        return None;
    }
    let share = |t: f64| {
        let a = polar(t).0 - start;
        (a - TAU * (a / TAU).round()).abs() / width
    };
    let mut knots: Vec<f64> = curve.knots().knots().to_vec();
    knots.retain(|k| *k > e.t0.min(e.t1) && *k < e.t0.max(e.t1));
    knots.dedup();
    // Kanten können auch gegen ihre Kurve laufen.
    if begin > end {
        knots.reverse();
    }
    let knots: Vec<f64> = std::iter::once(begin)
        .chain(knots)
        .chain(std::iter::once(end))
        .collect();
    let breaks: Vec<f64> = knots.iter().map(|t| share(*t)).collect();
    if breaks.windows(2).any(|w| w[1] <= w[0]) {
        return None;
    }
    let side = (radii[0] - radii[1]).signum();
    Ripple::new(&breaks, |i, x| {
        let (mut t0, mut t1) = (knots[i], knots[i + 1]);
        let (mut f0, mut f1) = (breaks[i] - x, breaks[i + 1] - x);
        if f0.abs() < 1e-14 {
            (t1, f1) = (t0, f0);
        }
        for _ in 0..TURN_STEPS {
            if f1.abs() < 1e-14 || f1 == f0 {
                break;
            }
            let t = t1 - f1 * (t1 - t0) / (f1 - f0);
            (t0, f0) = (t1, f1);
            (t1, f1) = (t, share(t) - x);
        }
        let even = radii[0] + (radii[1] - radii[0]) * x;
        (f1.abs() < 1e-10).then(|| side * (polar(t1).1 - even))
    })
}

/// Fortlaufend gezählter Winkel um die Achse von `t0` nach `t1`.
fn sweep(frame: &Frame, curve: &Curve, t0: f64, t1: f64) -> f64 {
    let angle = |k: usize| {
        let p = frame.to_local(curve.point(t0 + (t1 - t0) * k as f64 / TURN_STEPS as f64));
        p.y.atan2(p.x)
    };
    let mut last = angle(0);
    let mut sum = 0.0;
    for k in 1..=TURN_STEPS {
        let next = angle(k);
        let step = next - last;
        sum += step - TAU * (step / TAU).round();
        last = next;
    }
    debug_assert!(sum.abs() < 4.0 * PI);
    sum
}
