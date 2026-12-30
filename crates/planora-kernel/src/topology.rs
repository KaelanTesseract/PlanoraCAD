use crate::boolean::around::{Spoke, Turn, places};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::{Arena, Id};
use planora_math::{DVec2, DVec3};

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

impl Edge {
    /// Kante der Länge 0 an einer Ecke (`start == end`, `t0 == t1`): die einzige Kante einer
    /// Eckenschleife ([`Solid::is_vertex_loop`]).
    pub fn is_point(&self) -> bool {
        self.start == self.end && self.t0 == self.t1
    }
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
    /// Die Schleife ohne Schlitze: Folgen zwei Halbkanten derselben Kante gegenläufig
    /// aufeinander (Abstecher hin und zurück, auch über das Schleifenende hinweg), fallen beide
    /// weg, bis keine solche Folge mehr bleibt. Eine reine Schlitzschleife wird leer.
    pub fn without_slits(&self) -> Loop {
        let mut out: Vec<HalfEdge> = Vec::with_capacity(self.half_edges.len());
        let back = |a: &HalfEdge, b: &HalfEdge| a.edge == b.edge && a.forward != b.forward;
        for &h in &self.half_edges {
            match out.last() {
                Some(l) if back(l, &h) => {
                    out.pop();
                }
                _ => out.push(h),
            }
        }
        // Über das Ende hinweg: Anfang und Ende heben sich auf.
        let mut lo = 0;
        while out.len() - lo >= 2 && back(&out[out.len() - 1], &out[lo]) {
            out.pop();
            lo += 1;
        }
        Loop {
            half_edges: out.split_off(lo),
        }
    }

    /// Schlitzschleife: Jede Kante läuft in der Schleife gleich oft vorwärts wie rückwärts (eine
    /// Kante eines anderen Bereichs liegt im Inneren einer Ebene, wie in Fusion). Sie umschließt
    /// nichts (Fläche 0); Netz und Inhalt der Fläche bleiben wie ohne sie.
    pub fn is_slit(&self) -> bool {
        !self.half_edges.is_empty()
            && self.half_edges.iter().all(|h| {
                let n = |fw: bool| {
                    self.half_edges
                        .iter()
                        .filter(|o| o.edge == h.edge && o.forward == fw)
                        .count()
                };
                n(true) == n(false)
            })
    }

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
    /// Gelten die Kennungen von Flächen, Kanten und Ecken des einen Körpers auch im anderen
    /// ([`Arena::same_ids`])?
    pub fn same_ids(&self, other: &Solid) -> bool {
        self.faces.same_ids(&other.faces)
            && self.edges.same_ids(&other.edges)
            && self.vertices.same_ids(&other.vertices)
    }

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
    ///
    /// An einer Klemmkante (mehr als zwei Benutzungen) zählt jedes Paar zweier verschiedener
    /// Benutzungen, also auch die beiden Flächen jedes einzelnen Materialkeils.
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
                let tags: Vec<Option<&FaceTag>> =
                    uses[eid.index()].iter().map(|&f| tag(f)).collect();
                tags.iter().enumerate().any(|(i, t1)| {
                    tags[i + 1..].iter().any(|t2| match (t1, t2) {
                        (Some(t1), Some(t2)) => (a(t1) && b(t2)) || (b(t1) && a(t2)),
                        _ => false,
                    })
                })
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

    /// Anfang und Ende der Kante `e` eines gleich nummerierten Körpers, als Ecken dieses Körpers
    /// ([`Arena::counterpart`]).
    pub(crate) fn counterpart_ends(&self, e: &Edge) -> (Id<Vertex>, Id<Vertex>) {
        let here = |v| self.vertices.counterpart(v);
        (here(e.start), here(e.end))
    }

    /// Schleife `lp` eines gleich nummerierten Körpers mit den Kanten dieses Körpers.
    pub(crate) fn counterpart_loop(&self, lp: &Loop) -> Loop {
        let half_edges = lp.half_edges.iter().map(|he| HalfEdge {
            edge: self.edges.counterpart(he.edge),
            forward: he.forward,
        });
        Loop {
            half_edges: half_edges.collect(),
        }
    }

    /// Fläche `f` eines gleich nummerierten Körpers mit den Kanten dieses Körpers.
    pub(crate) fn counterpart_face(&self, f: &Face) -> Face {
        Face {
            outer: self.counterpart_loop(&f.outer),
            inner: f.inner.iter().map(|l| self.counterpart_loop(l)).collect(),
            ..f.clone()
        }
    }

    /// Schalen eines gleich nummerierten Körpers mit den Flächen dieses Körpers.
    pub(crate) fn counterpart_shells(&self, shells: &[Shell]) -> Vec<Shell> {
        let here = |s: &Shell| Shell {
            faces: s.faces.iter().map(|&f| self.faces.counterpart(f)).collect(),
        };
        shells.iter().map(here).collect()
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

    /// Eckenschleife: eine innere Schleife aus genau einer Kante der Länge 0 ([`Edge::is_point`]).
    /// So berührt eine Ecke eines anderen Bereichs das Innere einer Fläche (wie in Fusion: die
    /// Fläche bleibt ganz). Sie trägt nichts zu Inhalt, Netz oder Rand der Fläche bei.
    pub fn is_vertex_loop(&self, lp: &Loop) -> bool {
        matches!(lp.half_edges.as_slice(), [he] if self.edges.get(he.edge).is_some_and(Edge::is_point))
    }

    /// Die Halbkante einer Benutzung.
    pub fn half_edge_at(&self, (fid, li, hi): EdgeUse) -> HalfEdge {
        let face = &self.faces[fid];
        let lp = if li == 0 {
            &face.outer
        } else {
            &face.inner[li - 1]
        };
        lp.half_edges[hi]
    }
}

/// Eine Benutzung einer Kante: Fläche, Schleife (0 = außen, i + 1 = Loch i), Stelle darin.
pub type EdgeUse = (Id<Face>, usize, usize);

/// Alle Benutzungen je Kante (Index = Kanten-Index), in Flächen-, Schleifen- und
/// Stellenreihenfolge. Halbkanten mit unbekannter Kante werden übergangen.
pub fn edge_uses(s: &Solid) -> Vec<Vec<EdgeUse>> {
    let mut uses: Vec<Vec<EdgeUse>> = vec![Vec::new(); s.edges.len()];
    for (fid, face) in s.faces.iter() {
        for (li, lp) in std::iter::once(&face.outer)
            .chain(face.inner.iter())
            .enumerate()
        {
            for (hi, he) in lp.half_edges.iter().enumerate() {
                if let Some(u) = uses.get_mut(he.edge.index()) {
                    u.push((fid, li, hi));
                }
            }
        }
    }
    uses
}

/// Nicht-mannigfaltige Kanten („Klemmkanten“): Kanten mit mehr als zwei Benutzungen, etwa die
/// gemeinsame Kante zweier Würfel, die sich nur an ihr berühren. Aufsteigend nach Id.
pub fn nonmanifold_edges(s: &Solid) -> Vec<Id<Edge>> {
    edge_uses(s)
        .iter()
        .enumerate()
        .filter(|(_, u)| u.len() > 2)
        .map(|(i, _)| s.edges.nth(i))
        .collect()
}

/// Nicht-mannigfaltige Ecken („Klemmecken“): Ecken, an denen sich Bereiche nur punktförmig
/// berühren. Die Flächenwinkel an einer Ecke zerfallen dort in mehrere Gruppen, die über keine
/// an der Ecke endende Kante zusammenhängen (zwei Würfel Ecke an Ecke). Die Enden einer
/// Klemmkante zählen nicht, solange ihre Bereiche über diese Kante zusammenhängen.
/// Aufsteigend nach Id.
pub fn nonmanifold_vertices(s: &Solid) -> Vec<Id<Vertex>> {
    let corners = Corners::new(s);
    let mut uf = UnionFind::new(corners.len());
    for us in edge_uses(s) {
        // Alle Benutzungen einer Kante verbinden ihre Winkel an beiden Enden.
        for w in us.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ha, hb) = (s.half_edge_at(a), s.half_edge_at(b));
            let (a_end, a_start) = (corners.at_end(a), corners.at_start(a));
            let (b_end, b_start) = (corners.at_end(b), corners.at_start(b));
            if ha.forward == hb.forward {
                uf.union(a_end, b_end);
                uf.union(a_start, b_start);
            } else {
                uf.union(a_end, b_start);
                uf.union(a_start, b_end);
            }
        }
    }
    // Gruppen je Ecke zählen.
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); s.vertices.len()];
    for c in 0..corners.len() {
        let v = corners.vertex(s, c);
        if let Some(g) = groups.get_mut(v.index()) {
            let root = uf.find(c);
            if !g.contains(&root) {
                g.push(root);
            }
        }
    }
    groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.len() > 1)
        .map(|(i, _)| s.vertices.nth(i))
        .collect()
}

/// Schalen aus dem Zusammenhang: Flächen, die eine Kante **oder eine Ecke** gemeinsam haben,
/// liegen in derselben Schale (zwei Würfel Kante an Kante oder Ecke an Ecke sind eine Schale;
/// ein frei schwebender Hohlraum bleibt eine eigene). Flächen je Schale aufsteigend nach Id,
/// Schalen nach ihrer ersten Fläche.
pub fn connected_shells(s: &Solid) -> Vec<Shell> {
    let face_ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    let mut uf = UnionFind::new(face_ids.len());
    // Erste Fläche (Position in `face_ids`) je Ecke.
    let mut first_at: Vec<Option<usize>> = vec![None; s.vertices.len()];
    let mut first_on: Vec<Option<usize>> = vec![None; s.edges.len()];
    for (i, id) in face_ids.iter().enumerate() {
        let face = &s.faces[*id];
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            for he in &lp.half_edges {
                if let Some(slot) = first_on.get_mut(he.edge.index()) {
                    match *slot {
                        Some(j) => uf.union(i, j),
                        None => *slot = Some(i),
                    }
                }
                let Some(e) = s.edges.get(he.edge) else {
                    continue;
                };
                for v in [e.start, e.end] {
                    if let Some(slot) = first_at.get_mut(v.index()) {
                        match *slot {
                            Some(j) => uf.union(i, j),
                            None => *slot = Some(i),
                        }
                    }
                }
            }
        }
    }
    let mut shells: Vec<Shell> = Vec::new();
    let mut shell_of_root: Vec<Option<usize>> = vec![None; face_ids.len()];
    for (i, id) in face_ids.iter().enumerate() {
        let root = uf.find(i);
        match shell_of_root[root] {
            Some(k) => shells[k].faces.push(*id),
            None => {
                shell_of_root[root] = Some(shells.len());
                shells.push(Shell { faces: vec![*id] });
            }
        }
    }
    shells
}

/// Fläche an einer Kante, quer zur Kante gesehen.
struct Leaf<'a> {
    surface: &'a Surface,
    /// Mitte der Kante.
    edge: DVec3,
    /// In die Fläche hinein, senkrecht zur Kante.
    dir: DVec3,
    /// Bezugsrichtungen senkrecht zur Kante.
    axes: [DVec3; 2],
    width: f64,
}

/// Flächen, die sich an der Kante in der Richtung weniger unterscheiden, gelten als gleich, wenn
/// auch die Lage daneben sie nicht trennt.
const LEAF_DIR_ERROR: f64 = 1e-6;
/// Bis zur Probe soll sich eine Fläche nur wenig wölben.
const LEAF_STEPS: usize = 12;

impl Spoke for Leaf<'_> {
    fn dir(&self) -> DVec2 {
        DVec2::new(self.dir.dot(self.axes[0]), self.dir.dot(self.axes[1]))
    }

    fn straight(&self) -> bool {
        matches!(self.surface, Surface::Plane { .. })
    }

    /// Unbekannt: Dann entscheidet nur die Lage.
    fn turn(&self) -> Turn {
        Turn { k: 0.0, full: 0.0 }
    }

    fn dir_error(&self) -> f64 {
        LEAF_DIR_ERROR
    }

    fn reach(&self) -> f64 {
        self.width
    }

    fn blur(&self) -> f64 {
        let (u, v) = self.surface.project(self.edge);
        self.surface.point(u, v).distance(self.edge)
    }

    fn at(&self, far: f64) -> Option<DVec2> {
        let mut step = far;
        for _ in 0..LEAF_STEPS {
            let (u, v) = self.surface.project(self.edge + self.dir * step);
            let way = self.surface.point(u, v) - self.edge;
            let flat = DVec2::new(way.dot(self.axes[0]), way.dot(self.axes[1]));
            let off = far - flat.length();
            if off.abs() <= 1e-9 * far {
                // Weiter herum als eine Viertelwendung sagt die Lage nichts über den Anfang.
                return (flat.dot(self.dir()) > 0.5 * far).then_some(flat);
            }
            step += off;
        }
        None
    }
}

/// So breit ist die Fläche neben der Kante mindestens ungefähr: die kürzere der beiden
/// Nachbarkanten. 0, wenn die Kante allein eine Schleife bildet.
fn leaf_width(s: &Solid, (fid, li, hi): EdgeUse) -> f64 {
    let face = &s.faces[fid];
    let lp = if li == 0 {
        &face.outer
    } else {
        &face.inner[li - 1]
    };
    let n = lp.half_edges.len();
    if n < 3 {
        return 0.0;
    }
    let long = |k: usize| {
        let e = &s.edges[lp.half_edges[k % n].edge];
        let [a, b, c] = [0.0, 0.5, 1.0].map(|f| e.curve.point(e.t0 + (e.t1 - e.t0) * f));
        a.distance(b) + b.distance(c)
    };
    long(hi + 1).min(long(hi + n - 1))
}

/// Materialkeile um eine Kante: Paare von Benutzungen (Indizes in `uses`), die zusammen einen
/// Keil begrenzen, also beim gedanklichen Aufschneiden der Kante zusammenbleiben. Die
/// Benutzungen werden nach ihrem Winkel um die Kante geordnet; zwischen zwei Nachbarn liegt
/// abwechselnd Material und Leere.
///
/// `None`, wenn das nicht eindeutig geht: Kante ohne Richtung, weniger als zwei oder eine
/// ungerade Zahl von Benutzungen, zwei Flächen, die neben der Kante nicht zu unterscheiden sind,
/// oder Material und Leere wechseln sich nicht ab. Flächen, die sich an der Kante nur berühren,
/// trennt ihre Lage ein Stück daneben ([`places`]).
///
/// Bekannte Grenze: Geprüft wird nur im Mittelpunkt der Kante. Für gerade Kanten zwischen Ebenen
/// ist das genau; bei gekrümmten Flächen oder Kanten könnten sich Keile, die in der Mitte
/// getrennt sind, zu den Enden hin überschneiden.
pub fn edge_wedges(s: &Solid, eid: Id<Edge>, uses: &[EdgeUse]) -> Option<Vec<[usize; 2]>> {
    if uses.len() < 2 || !uses.len().is_multiple_of(2) {
        return None;
    }
    let e = s.edges.get(eid)?;
    let tm = 0.5 * (e.t0 + e.t1);
    let m = e.curve.point(tm);
    // Richtung der Kante von `start` nach `end` (der Parameter darf fallen).
    let t = (e.curve.tangent(tm) * (e.t1 - e.t0).signum()).try_normalize()?;
    // Je Benutzung: Richtung in die Fläche hinein (senkrecht zur Kante) und Normale nach außen.
    let mut dirs: Vec<(DVec3, DVec3)> = Vec::with_capacity(uses.len());
    for &u in uses {
        let face = &s.faces[u.0];
        let he = s.half_edge_at(u);
        let (pu, pv) = face.surface.project(m);
        let mut n = face.surface.normal(pu, pv);
        if !face.same_sense {
            n = -n;
        }
        let h = if he.forward { t } else { -t };
        // Schleifen laufen links herum um die Außennormale: Die Fläche liegt links der Halbkante.
        let d = n.cross(h);
        let d = (d - t * d.dot(t)).try_normalize()?;
        dirs.push((d, n));
    }
    let e1 = dirs[0].0;
    let e2 = t.cross(e1);
    let leaves: Vec<Leaf> = uses
        .iter()
        .zip(&dirs)
        .map(|(&u, (d, _))| {
            let surface = &s.faces[u.0].surface;
            Leaf {
                surface,
                edge: m,
                dir: *d,
                axes: [e1, e2],
                width: leaf_width(s, u),
            }
        })
        .collect();
    let place = places(&leaves);
    let mut order: Vec<usize> = (0..place.len()).collect();
    order.sort_by_key(|&i| place[i]);
    if order.windows(2).any(|w| place[w[0]] == place[w[1]]) {
        return None;
    }
    // Material liegt bei −n. Zeigt es in Drehrichtung (wachsender Winkel), begrenzt die Fläche
    // den Keil zur nächsten Fläche in Drehrichtung; die hat ihr Material entgegen der Drehrichtung.
    let forward_material = |k: usize| {
        let (d, n) = dirs[k];
        (-n).dot(t.cross(d)) > 0.0
    };
    let start = usize::from(!forward_material(order[0]));
    let n = order.len();
    let mut pairs = Vec::with_capacity(n / 2);
    for w in 0..n / 2 {
        let a = order[(start + 2 * w) % n];
        let b = order[(start + 2 * w + 1) % n];
        if !forward_material(a) || forward_material(b) {
            return None;
        }
        pairs.push([a, b]);
    }
    Some(pairs)
}

/// Paarung der Benutzungen einer Kante beim gedanklichen Aufschneiden: bei zwei Benutzungen
/// diese beiden, bei mehr die Materialkeile aus [`edge_wedges`]. Jedes Paar läuft die Kante
/// einmal vorwärts und einmal rückwärts. `None`, wenn es keine solche Paarung gibt.
pub fn edge_pairs(s: &Solid, eid: Id<Edge>, uses: &[EdgeUse]) -> Option<Vec<[usize; 2]>> {
    let pairs = if uses.len() == 2 {
        vec![[0, 1]]
    } else {
        edge_wedges(s, eid, uses)?
    };
    let opposite =
        |[a, b]: &[usize; 2]| s.half_edge_at(uses[*a]).forward != s.half_edge_at(uses[*b]).forward;
    pairs.iter().all(opposite).then_some(pairs)
}

/// Die Häute einer Schale: Flächen, die über gewöhnliche Kanten (genau zwei Benutzungen)
/// zusammenhängen. Klemmkanten und -ecken trennen also jede Haut ab, ohne Keile zu paaren: Ein
/// Hohlraum, der die Außenhaut nur an einer Kante oder Ecke berührt, ist eine eigene Haut (an
/// der Klemmkante liegt jeder Materialkeil zwischen Außenhaut und Hohlraum, eine Keilpaarung
/// würde beide verbinden). Flächen je Haut in der Reihenfolge von `faces`, Häute nach ihrer
/// ersten Fläche.
pub fn shell_skins(s: &Solid, faces: &[Id<Face>]) -> Vec<Vec<Id<Face>>> {
    let pos: std::collections::HashMap<Id<Face>, usize> =
        faces.iter().enumerate().map(|(i, f)| (*f, i)).collect();
    let mut uses: std::collections::BTreeMap<Id<Edge>, Vec<Id<Face>>> = Default::default();
    for &fid in faces {
        let face = &s.faces[fid];
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            for he in &lp.half_edges {
                uses.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let mut uf = UnionFind::new(faces.len());
    for us in uses.values() {
        if let [a, b] = us[..] {
            uf.union(pos[&a], pos[&b]);
        }
    }
    let mut skins: Vec<Vec<Id<Face>>> = Vec::new();
    let mut skin_of_root: Vec<Option<usize>> = vec![None; faces.len()];
    for (i, &fid) in faces.iter().enumerate() {
        let root = uf.find(i);
        match skin_of_root[root] {
            Some(k) => skins[k].push(fid),
            None => {
                skin_of_root[root] = Some(skins.len());
                skins.push(vec![fid]);
            }
        }
    }
    skins
}

/// Die Flächenwinkel eines Körpers: je Schleife und Stelle `i` der Winkel an der Ecke zwischen
/// Halbkante `i` und `i + 1`. Fortlaufend nummeriert.
pub(crate) struct Corners {
    /// Erste Nummer je Fläche (Position in `faces.iter()`) und Schleife.
    base: std::collections::HashMap<(Id<Face>, usize), usize>,
    lens: std::collections::HashMap<(Id<Face>, usize), usize>,
    /// Halbkante vor dem Winkel, je Nummer.
    before: Vec<HalfEdge>,
    total: usize,
}

impl Corners {
    pub(crate) fn new(s: &Solid) -> Self {
        Self::of_faces(s, s.faces.iter().map(|(id, _)| id))
    }

    pub(crate) fn of_faces(s: &Solid, faces: impl IntoIterator<Item = Id<Face>>) -> Self {
        let mut base = std::collections::HashMap::new();
        let mut lens = std::collections::HashMap::new();
        let mut before = Vec::new();
        for fid in faces {
            let face = &s.faces[fid];
            for (li, lp) in std::iter::once(&face.outer)
                .chain(face.inner.iter())
                .enumerate()
            {
                base.insert((fid, li), before.len());
                lens.insert((fid, li), lp.half_edges.len());
                before.extend(lp.half_edges.iter().copied());
            }
        }
        let total = before.len();
        Corners {
            base,
            lens,
            before,
            total,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.total
    }

    /// Der Winkel am Ende der Halbkante der Benutzung `u`.
    pub(crate) fn at_end(&self, (fid, li, hi): EdgeUse) -> usize {
        self.base[&(fid, li)] + hi
    }

    /// Der Winkel am Anfang der Halbkante der Benutzung `u` (Ende der vorigen Halbkante).
    pub(crate) fn at_start(&self, (fid, li, hi): EdgeUse) -> usize {
        let n = self.lens[&(fid, li)];
        self.base[&(fid, li)] + (hi + n - 1) % n
    }

    /// Die Ecke des Winkels `c`.
    pub(crate) fn vertex(&self, s: &Solid, c: usize) -> Id<Vertex> {
        s.half_edge_end(self.before[c])
    }
}

/// Einfache Vereinigungs-Suche über `0..n`.
pub(crate) struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    pub(crate) fn new(n: usize) -> Self {
        UnionFind {
            parent: (0..n).collect(),
        }
    }

    pub(crate) fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    pub(crate) fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra] = rb;
        }
    }

    /// Zahl der Gruppen unter den Elementen `items`.
    pub(crate) fn groups(&mut self, items: impl IntoIterator<Item = usize>) -> usize {
        let mut roots: Vec<usize> = items.into_iter().map(|x| self.find(x)).collect();
        roots.sort_unstable();
        roots.dedup();
        roots.len()
    }
}
