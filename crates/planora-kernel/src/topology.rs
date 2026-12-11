use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::{Arena, Id};
use planora_math::DVec3;

#[derive(Clone, Debug)]
pub struct Vertex {
    pub point: DVec3,
}

/// Kante: `curve` über den Parameterbereich `t0 → t1`, von `start` nach `end`.
#[derive(Clone, Debug)]
pub struct Edge {
    pub curve: Curve,
    pub t0: f64,
    pub t1: f64,
    pub start: Id<Vertex>,
    pub end: Id<Vertex>,
}

/// Durchlaufrichtung einer Kante innerhalb einer Schleife.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HalfEdge {
    pub edge: Id<Edge>,
    pub forward: bool,
}

/// Geschlossene Folge von Halbkanten. Eine äußere Schleife läuft gegen den Uhrzeigersinn,
/// gesehen von außen auf die Fläche (Rechte-Hand-Regel um die nach außen zeigende Normale).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loop {
    pub half_edges: Vec<HalfEdge>,
}

impl Loop {
    pub fn reversed(&self) -> Loop {
        Loop {
            half_edges: self
                .half_edges
                .iter()
                .rev()
                .map(|he| HalfEdge {
                    edge: he.edge,
                    forward: !he.forward,
                })
                .collect(),
        }
    }
}

/// Fläche. Die nach außen zeigende Normale ist die natürliche Flächennormale,
/// wenn `same_sense` wahr ist, sonst deren Gegenteil.
///
/// Ebene Flächen haben `patch == None` und werden über ihre Schleifen begrenzt.
/// Gekrümmte Flächen müssen einen `patch` (Parameterbereich) haben.
#[derive(Clone, Debug)]
pub struct Face {
    pub surface: Surface,
    pub same_sense: bool,
    pub outer: Loop,
    pub inner: Vec<Loop>,
    pub patch: Option<UvRect>,
    /// Beschreibende Marke (Herkunft und Rolle). Fließt weder in die Geometrie noch in den
    /// Validator ein.
    pub tag: Option<FaceTag>,
}

/// Beschreibende Marke einer Fläche (siehe Spec Feature-Baum §4). `origin == 0`: noch keinem
/// Feature zugewiesen.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FaceTag {
    pub origin: u64,
    pub role: String,
}

#[derive(Clone, Debug, Default)]
pub struct Shell {
    pub faces: Vec<Id<Face>>,
}

#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub vertices: Arena<Vertex>,
    pub edges: Arena<Edge>,
    pub faces: Arena<Face>,
    pub shells: Vec<Shell>,
}

impl Solid {
    /// Derselbe Körper mit umgekehrter Orientierung: Jede Fläche kehrt `same_sense` um, jede
    /// Schleife läuft andersherum ([`Loop::reversed`]). Für Schalen, die nach innen gekehrt
    /// gelesen wurden (negatives Volumen); zweimal gedreht ergibt das Original.
    pub fn turned_inside_out(&self) -> Solid {
        let mut s = self.clone();
        let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            let f = &mut s.faces[id];
            f.same_sense = !f.same_sense;
            f.outer = f.outer.reversed();
            for lp in &mut f.inner {
                *lp = lp.reversed();
            }
        }
        s
    }

    /// Weist allen noch nicht zugewiesenen Marken (`origin == 0`) die Herkunft `origin` zu.
    /// Flächen ohne Marke und bereits zugewiesene Marken bleiben unverändert.
    pub fn assign_origin(&mut self, origin: u64) {
        let ids: Vec<Id<Face>> = self.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            if let Some(tag) = self.faces[id].tag.as_mut()
                && tag.origin == 0
            {
                tag.origin = origin;
            }
        }
    }

    /// Stellt allen noch nicht zugewiesenen Marken (`origin == 0`) `prefix/` voran, etwa
    /// `korpus/Deckel`. Bereits zugewiesene Marken und Flächen ohne Marke bleiben unverändert.
    pub fn prefix_roles(&mut self, prefix: &str) {
        let ids: Vec<Id<Face>> = self.faces.iter().map(|(id, _)| id).collect();
        for id in ids {
            if let Some(tag) = self.faces[id].tag.as_mut()
                && tag.origin == 0
            {
                tag.role = format!("{prefix}/{}", tag.role);
            }
        }
    }

    /// Anzahl der Schalen mit Flächen. Innere Hohlraum-Schalen zählen mit (ein Körper mit
    /// Hohlraum ergibt 2). Hat der Körper Flächen, aber keine nicht leere Schale, gilt er als eine
    /// Schale (wie bei `validate` und dem STEP-Einlesen); ohne Flächen sind es 0.
    pub fn shell_count(&self) -> usize {
        let n = self.shells.iter().filter(|s| !s.faces.is_empty()).count();
        if n == 0 && !self.faces.is_empty() {
            1
        } else {
            n
        }
    }

    /// Alle Kanten, deren eine Nachbarfläche `a` und deren andere `b` erfüllt (in beliebiger
    /// Reihenfolge), aufsteigend nach Id, ohne Doppelte. Eine Naht (dieselbe Fläche auf beiden
    /// Seiten) zählt, wenn diese Fläche `a` und `b` erfüllt. Flächen ohne Marke erfüllen nichts.
    pub fn edges_between(
        &self,
        a: impl Fn(&FaceTag) -> bool,
        b: impl Fn(&FaceTag) -> bool,
    ) -> Vec<Id<Edge>> {
        let mut uses: Vec<Vec<Id<Face>>> = vec![Vec::new(); self.edges.len()];
        for (fid, f) in self.faces.iter() {
            for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
                for he in &lp.half_edges {
                    if let Some(u) = uses.get_mut(he.edge.index()) {
                        u.push(fid);
                    }
                }
            }
        }
        let tag = |f: Id<Face>| self.faces[f].tag.as_ref();
        self.edges
            .iter()
            .filter(|(eid, _)| {
                let u = &uses[eid.index()];
                let [f1, f2] = u[..] else {
                    return false;
                };
                let (Some(t1), Some(t2)) = (tag(f1), tag(f2)) else {
                    return false;
                };
                (a(t1) && b(t2)) || (b(t1) && a(t2))
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// Alle Flächen mit genau dieser Marke, aufsteigend nach Id.
    pub fn faces_with_tag(&self, tag: &FaceTag) -> Vec<Id<Face>> {
        self.faces
            .iter()
            .filter(|(_, f)| f.tag.as_ref() == Some(tag))
            .map(|(id, _)| id)
            .collect()
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_vertex(&mut self, point: DVec3) -> Id<Vertex> {
        self.vertices.push(Vertex { point })
    }

    pub fn add_edge(
        &mut self,
        curve: Curve,
        t0: f64,
        t1: f64,
        start: Id<Vertex>,
        end: Id<Vertex>,
    ) -> Id<Edge> {
        self.edges.push(Edge {
            curve,
            t0,
            t1,
            start,
            end,
        })
    }

    pub fn add_face(&mut self, face: Face) -> Id<Face> {
        self.faces.push(face)
    }

    /// Fasst alle Flächen in einer einzigen Schale zusammen.
    pub fn seal(&mut self) {
        self.shells = vec![Shell {
            faces: self.faces.iter().map(|(id, _)| id).collect(),
        }];
    }

    pub fn half_edge_start(&self, he: HalfEdge) -> Id<Vertex> {
        let e = &self.edges[he.edge];
        if he.forward { e.start } else { e.end }
    }

    pub fn half_edge_end(&self, he: HalfEdge) -> Id<Vertex> {
        let e = &self.edges[he.edge];
        if he.forward { e.end } else { e.start }
    }
}
