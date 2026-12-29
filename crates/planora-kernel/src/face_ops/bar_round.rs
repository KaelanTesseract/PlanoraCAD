//! Runden an Ecken, an denen zwei Fugen knapp nebeneinander liegen (T-D2, Rest von Etappe 5).
//!
//! Zwei geteilt geneigte Wände treffen sich dort in zwei langen Kanten und einem Stück dazwischen, das
//! kürzer ist als der Radius. Die Trennkurven der drei Zylinder kreuzen sich innerhalb der Rundung;
//! Kante für Kante lässt sie sich deshalb nicht bilden. Ist die Ecke nach außen gewölbt, ist das
//! Ergebnis trotzdem einfach: Jede Kante nimmt für sich weg, was außerhalb ihrer Rundung liegt.

use crate::blend::topo::outward_normal;
use crate::boolean::{BoolOp, boolean};
use crate::extrude::extrude;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::profile::{Profile, ProfileLoop, Segment};
use crate::topology::{Edge, Face, FaceTag, Solid, Vertex, edge_uses};
use planora_math::{DVec2, DVec3, Frame, PI, Tolerance};

/// So weit (Vielfache des Radius) reicht ein Balken über das Ende seiner Kante hinaus.
const BEYOND: f64 = 1.5;

/// Eine Kante zwischen zwei Ebenen, an der der Körper nach außen gewölbt ist.
struct Ridge {
    from: DVec3,
    to: DVec3,
    ends: [Id<Vertex>; 2],
    normals: [DVec3; 2],
}

impl Ridge {
    fn new(solid: &Solid, e: &Edge, faces: [Id<Face>; 2]) -> Option<Ridge> {
        if !matches!(e.curve, Curve::Line { .. }) {
            return None;
        }
        let (from, to) = (e.curve.point(e.t0), e.curve.point(e.t1));
        let middle = 0.5 * (from + to);
        let mut normals = [DVec3::ZERO; 2];
        for (n, f) in normals.iter_mut().zip(faces) {
            let face = &solid.faces[f];
            if !matches!(face.surface, Surface::Plane { .. }) {
                return None;
            }
            *n = outward_normal(face, middle);
        }
        Some(Ridge {
            from,
            to,
            ends: [e.start, e.end],
            normals,
        })
    }

    fn length(&self) -> f64 {
        self.from.distance(self.to)
    }

    /// Der Balken zwischen Kante und Rundung, an beiden Enden verlängert.
    fn bar(&self, r: f64, tag: FaceTag, tol: &Tolerance) -> Option<Solid> {
        let [a, b] = self.normals;
        let along = (self.to - self.from).try_normalize()?;
        let turn = a.angle_between(b);
        if !(1e-3..PI - 1e-3).contains(&turn) {
            return None;
        }
        // Mitte der Rundung im Querschnitt; dort liegt der Ursprung.
        let inward = (a + b) * (r / (1.0 + a.dot(b)));
        let z = along * a.cross(b).dot(along).signum();
        let frame = Frame {
            origin: self.from.min_along(self.to, z) - inward - z * (BEYOND * r),
            x: a,
            y: z.cross(a),
            z,
        };
        let flat = |v: DVec3| DVec2::new(v.dot(frame.x), v.dot(frame.y));
        let outline = ProfileLoop {
            start: flat(b * r),
            segments: vec![
                Segment::Arc {
                    center: DVec2::ZERO,
                    sweep: -turn,
                },
                Segment::Line { to: flat(inward) },
                Segment::Line { to: flat(b * r) },
            ],
        };
        let profile = Profile {
            outer: outline,
            holes: vec![],
        };
        let height = self.length() + 2.0 * BEYOND * r;
        let mut bar = extrude(&profile, &frame, height, tol).ok()?;
        let ids: Vec<Id<Face>> = bar.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            let round = matches!(bar.faces[id].surface, Surface::Cylinder { .. });
            bar.faces[id].tag = round.then(|| tag.clone());
        }
        Some(bar)
    }
}

trait MinAlong {
    fn min_along(self, other: Self, dir: DVec3) -> Self;
}

impl MinAlong for DVec3 {
    fn min_along(self, other: DVec3, dir: DVec3) -> DVec3 {
        if self.dot(dir) <= other.dot(dir) {
            self
        } else {
            other
        }
    }
}

/// Rundet die Kanten `chosen` samt der kurzen Stücke zwischen ihnen mit dem Radius `r`. `tag`: Marke der
/// Rundung an der wievielten Kante. `None`: Es gibt kein kurzes Stück, die Ecke ist nicht ringsum nach
/// außen gewölbt, oder der Schnitt gelingt nicht.
pub(super) fn round_with_bars(
    solid: &Solid,
    chosen: &[Id<Edge>],
    r: f64,
    tag: &dyn Fn(usize) -> FaceTag,
    tol: &Tolerance,
) -> Option<Solid> {
    let uses = edge_uses(solid);
    let ridge = |id: Id<Edge>| match uses[id.index()][..] {
        [(a, ..), (b, ..)] if a != b => Ridge::new(solid, &solid.edges[id], [a, b]),
        _ => None,
    };
    // Die gewählten langen Kanten und dazwischen die kurzen, gewählt oder nicht.
    let mut all: Vec<(Ridge, usize)> = Vec::new();
    for (i, e) in chosen.iter().enumerate() {
        let l = ridge(*e)?;
        if l.length() >= r {
            all.push((l, i));
        }
    }
    let long = all.len();
    for (id, e) in solid.edges.iter() {
        let at = |v: Id<Vertex>| all[..long].iter().find(|(l, _)| l.ends.contains(&v));
        let (Some((_, i)), Some(_)) = (at(e.start), at(e.end)) else {
            continue;
        };
        if e.start != e.end && e.curve.point(e.t0).distance(e.curve.point(e.t1)) < r {
            let own = chosen.iter().position(|c| *c == id);
            let link = (ridge(id)?, own.unwrap_or(*i));
            all.push(link);
        }
    }
    if all.len() == long {
        return None;
    }
    // Der Körper muss an jedem Ende hinter allen Ebenen der Ecke liegen, sonst schnitte ein Balken in ihn.
    for (l, _) in &all {
        for (v, p) in l.ends.iter().zip([l.from, l.to]) {
            let meets = |e: &Edge| e.start == *v || e.end == *v;
            let around: Vec<_> = solid.edges.iter().filter(|(_, e)| meets(e)).collect();
            let faces: Vec<Id<Face>> = around
                .iter()
                .flat_map(|(id, _)| uses[id.index()].iter().map(|u| u.0))
                .collect();
            for (_, e) in around {
                let far = e.curve.point(if e.start == *v { e.t1 } else { e.t0 });
                let hidden = |f: &Id<Face>| {
                    let face = &solid.faces[*f];
                    matches!(face.surface, Surface::Plane { .. })
                        && outward_normal(face, p).dot(far - p) <= tol.linear
                };
                if !faces.iter().all(hidden) {
                    return None;
                }
            }
        }
    }
    let mut body = solid.clone();
    for (l, i) in &all {
        let bar = l.bar(r, tag(*i), tol)?;
        body = boolean(&body, &bar, BoolOp::Difference, tol).ok()?;
    }
    // Träfe ein Balken hinter der Ecke anderes Material, teilte er dort eine Fläche.
    (body.faces.len() == solid.faces.len() + all.len()).then_some(body)
}
