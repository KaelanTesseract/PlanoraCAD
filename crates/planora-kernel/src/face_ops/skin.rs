//! Abstandsregel der Schale (Entwurf §5.1): Welche Punkte gehören zum Hohlraum bzw. zum Mantel?

use super::carrier::feet;
use crate::blend::chain::leaving_direction;
use crate::boolean::uv::{FaceAccel, point_in_face_at_with};
use crate::boolean::{Containment, FaceGeom, Location, Seg, face_box, solid_contains, solid_faces};
use crate::ids::Id;
use crate::topology::{Face, Solid, edge_uses};
use planora_math::{DVec3, Tolerance};

/// Seite, auf der die Wand entsteht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Wand im Material: Gesucht ist der Hohlraum.
    Inside,
    /// Wand außen auf der Haut: Gesucht ist der Mantel.
    Outside,
}

/// Form der Wand, wo sich Kanten öffnen („Wandungstyp“).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Corner {
    #[default]
    Sharp,
    Round,
}

/// Eine Kante mit den Nummern ihrer Nachbarflächen.
struct EdgeRule {
    seg: Seg,
    faces: Vec<usize>,
}

/// Eine Ecke mit den Richtungen ihrer Kanten und den Nummern ihrer Flächen.
struct VertexRule {
    point: DVec3,
    leaving: Vec<DVec3>,
    faces: Vec<usize>,
}

/// Abstandsregel für einen Körper. Behaltene Flächen haben den Versatz `t`, entfernte 0.
pub struct SkinRule {
    faces: Vec<FaceGeom>,
    accel: Vec<FaceAccel>,
    boxes: Vec<(DVec3, DVec3)>,
    kept: Vec<bool>,
    edges: Vec<EdgeRule>,
    vertices: Vec<VertexRule>,
    t: f64,
    side: Side,
    corner: Corner,
    tol: Tolerance,
}

/// Spielraum (Kosinus), in dem ein Fußpunkt noch als lotrecht zur Kante gilt.
const FOOT_SLACK: f64 = 1e-6;

impl SkinRule {
    pub fn new(
        solid: &Solid,
        removed: &[Id<Face>],
        t: f64,
        side: Side,
        corner: Corner,
        tol: &Tolerance,
    ) -> SkinRule {
        let faces = solid_faces(solid);
        let ids: Vec<Id<Face>> = solid.faces.iter().map(|(id, _)| id).collect();
        let place = |f: Id<Face>| ids.iter().position(|&g| g == f);
        let uses = edge_uses(solid);
        let edge_faces = |i: usize| -> Vec<usize> {
            let mut v: Vec<usize> = uses[i].iter().filter_map(|&(f, ..)| place(f)).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let edges = solid
            .edges
            .iter()
            .map(|(id, e)| EdgeRule {
                seg: Seg::new(e.curve.clone(), e.t0, e.t1),
                faces: edge_faces(id.index()),
            })
            .collect();
        let vertices = solid
            .vertices
            .iter()
            .map(|(vid, v)| {
                let mut rule = VertexRule {
                    point: v.point,
                    leaving: vec![],
                    faces: vec![],
                };
                for (eid, e) in solid.edges.iter() {
                    if e.start != vid && e.end != vid {
                        continue;
                    }
                    rule.leaving.push(leaving_direction(solid, eid, vid));
                    if e.start == e.end {
                        // Geschlossene Kante: Sie verlässt die Ecke auch rückwärts.
                        let back = -e.curve.tangent(e.t1) * (e.t1 - e.t0).signum();
                        rule.leaving.push(back.normalize_or_zero());
                    }
                    rule.faces.extend(edge_faces(eid.index()));
                }
                rule.faces.sort_unstable();
                rule.faces.dedup();
                rule
            })
            .filter(|v| !v.faces.is_empty())
            .collect();
        SkinRule {
            boxes: faces.iter().map(|g| face_box(g, tol)).collect(),
            accel: faces.iter().map(|_| FaceAccel::new()).collect(),
            kept: ids.iter().map(|f| !removed.contains(f)).collect(),
            faces,
            edges,
            vertices,
            t,
            side,
            corner,
            tol: *tol,
        }
    }

    /// Punkt gehört zum Hohlraum (`Inside`) bzw. zum Mantel (`Outside`).
    pub fn contains(&self, p: DVec3) -> bool {
        match self.side {
            Side::Inside => !self.blocked(p) && self.in_solid(p) == Some(true),
            Side::Outside => self.blocked(p) && self.in_solid(p) == Some(false),
        }
    }

    /// Liegt `p` im Körper? `None` auf der Haut.
    fn in_solid(&self, p: DVec3) -> Option<bool> {
        match solid_contains(&self.faces, p, &self.tol) {
            Ok(Location::Inside) => Some(true),
            Ok(Location::Outside) => Some(false),
            Ok(Location::OnBoundary) | Err(_) => None,
        }
    }

    /// Schließt eine Bedingung aus §5.1 den Punkt aus (liegt er „in der Wand“)?
    fn blocked(&self, p: DVec3) -> bool {
        self.near_face(p) || self.near_edge(p) || self.near_vertex(p)
    }

    /// Außennormale der Fläche `i` am Flächenpunkt `q`, zur betrachteten Seite gedreht.
    fn toward(&self, i: usize, q: DVec3) -> DVec3 {
        let f = &self.faces[i];
        let (u, v) = f.surface.project(q);
        let n = f.surface.normal(u, v);
        if f.same_sense == (self.side == Side::Outside) {
            n
        } else {
            -n
        }
    }

    /// Abstand von `p` zum Träger der Fläche `i`, auf der betrachteten Seite positiv.
    fn depth(&self, i: usize, p: DVec3) -> f64 {
        let f = &self.faces[i];
        let d = f.surface.implicit(p);
        if f.same_sense == (self.side == Side::Outside) {
            d
        } else {
            -d
        }
    }

    fn near_face(&self, p: DVec3) -> bool {
        self.faces.iter().enumerate().any(|(i, f)| {
            if !self.kept[i] {
                return false;
            }
            let (lo, hi) = self.boxes[i];
            if (p.clamp(lo, hi) - p).length() >= self.t {
                return false;
            }
            feet(&f.surface, p).into_iter().any(|q| {
                (p - q).length() < self.t
                    && (p - q).dot(self.toward(i, q)) >= 0.0
                    && point_in_face_at_with(f, &self.accel[i], q, f.surface.project(q), &self.tol)
                        == Containment::Inside
            })
        })
    }

    /// Scharfe Regel: näher an **allen** Trägern als deren Versatz (entfernte Fläche: 0).
    fn in_mitre(&self, faces: &[usize], p: DVec3) -> bool {
        faces
            .iter()
            .all(|&i| self.depth(i, p) < if self.kept[i] { self.t } else { 0.0 })
    }

    /// Gilt an dieser Kante oder Ecke der runde Abstand?
    fn is_round(&self, faces: &[usize]) -> bool {
        self.corner == Corner::Round && faces.iter().all(|&i| self.kept[i])
    }

    fn near_edge(&self, p: DVec3) -> bool {
        self.edges.iter().any(|e| {
            let round = self.is_round(&e.faces);
            if e.faces.is_empty() || (!round && !self.in_mitre(&e.faces, p)) {
                return false;
            }
            let (f, dist) = e.seg.closest(p);
            if (round && dist >= self.t) || dist <= self.tol.linear {
                return false;
            }
            let d = (p - e.seg.at(f)) / dist;
            d.dot(e.seg.tangent_at(f)).abs() <= FOOT_SLACK && self.beside_faces(e, f, d)
        })
    }

    /// Liegt die Richtung `d` am Kantenpunkt `f` über keiner der Nachbarflächen? Nur dann ist die
    /// Kante selbst der (örtlich) nächste Teil der Haut.
    fn beside_faces(&self, e: &EdgeRule, f: f64, d: DVec3) -> bool {
        let q = e.seg.at(f);
        let t = e.seg.tangent_at(f);
        e.faces.iter().all(|&i| {
            let n = self.toward(i, q);
            // Quer zur Kante in der Fläche; welche der beiden Richtungen in die Fläche zeigt,
            // sagt der Umlaufsinn der Randstücke.
            self.inward_directions(i, q, t, n)
                .into_iter()
                .all(|w| d.dot(w) <= FOOT_SLACK)
        })
    }

    /// Richtungen, die vom Randpunkt `q` quer zur Kante (Tangente `t`) in die Fläche `i` führen.
    fn inward_directions(&self, i: usize, q: DVec3, t: DVec3, n: DVec3) -> Vec<DVec3> {
        let f = &self.faces[i];
        let outward = if self.side == Side::Outside { n } else { -n };
        f.loops
            .iter()
            .flatten()
            .filter_map(|s| {
                let (at, dist) = s.closest(q);
                let along = s.tangent_at(at);
                (dist <= self.tol.linear && along.dot(t).abs() > 1.0 - FOOT_SLACK)
                    .then(|| outward.cross(along))
            })
            .collect()
    }

    fn near_vertex(&self, p: DVec3) -> bool {
        self.vertices.iter().any(|v| {
            let d = p - v.point;
            let dist = d.length();
            if dist <= self.tol.linear {
                return false;
            }
            let near = if self.is_round(&v.faces) {
                dist < self.t
            } else {
                self.in_mitre(&v.faces, p)
            };
            near && v.leaving.iter().all(|l| d.dot(*l) <= FOOT_SLACK * dist)
        })
    }
}
