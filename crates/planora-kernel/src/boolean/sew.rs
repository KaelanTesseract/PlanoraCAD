//! Zusammennähen ausgewählter Flächenstücke zu einem `Solid`.

use super::compare::shortcuts;
use super::error::BooleanError;
use super::index::{Aabb, BoxIndex};
use super::seg::{SOUND_BOX_SLACK, Seg};
use super::select::Piece;
use super::split::{Region, ray_hit, reach_beyond, split_face};
use super::uv::{Containment, FaceGeom, point_in_face};
use super::{pipeline_tol, seg_is_freeform};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{
    Edge, EdgeUse, Face, HalfEdge, Loop, Shell, Solid, Vertex, connected_shells, edge_wedges,
};
use planora_math::{DVec3, Tolerance};
use std::collections::HashMap;

/// Bereits angelegte Kante mit Stützpunkten zum Wiedererkennen und zur Richtungsbestimmung.
struct EdgeRec {
    id: Id<Edge>,
    a: Id<Vertex>,
    b: Id<Vertex>,
    mid: DVec3,
    q1: DVec3,
    q3: DVec3,
    /// Das Stück selbst (Kurvenprobe bei Freiformbeteiligung).
    seg: Seg,
}

/// Rasterzelle einer Ecke (siehe [`Sewer::weld_cell`]).
type Cell = (i64, i64, i64);

struct Sewer<'t> {
    solid: Solid,
    verts: Vec<(DVec3, Id<Vertex>)>,
    /// Raster über `verts`: Zelle → Indizes in Anlegereihenfolge.
    vert_grid: HashMap<Cell, Vec<usize>>,
    /// Ecken ohne Rasterzelle (nicht endlich oder sehr weit draußen): immer Kandidaten.
    vert_always: Vec<usize>,
    edges: Vec<EdgeRec>,
    /// Kanten je (sortiertem) Eckenpaar, Indizes in `edges` in Anlegereihenfolge.
    edge_pairs: HashMap<(Id<Vertex>, Id<Vertex>), Vec<usize>>,
    /// Flächen (Index in der Stückliste), die eine Kante benutzen, je Benutzung ein Eintrag.
    uses: HashMap<Id<Edge>, Vec<usize>>,
    tol: &'t Tolerance,
    /// Freiformbeteiligung (strengere Kantenprobe, siehe `half_edge`).
    freeform: bool,
}

/// Abstand (in Vielfachen der Knotentoleranz), bis zu dem zwei Stücke mit Freiformbeteiligung an
/// Mitte und Viertelpunkten als dieselbe Kante gelten: Zwei Darstellungen derselben Schnittkurve
/// liegen je höchstens `0,8 · NURBS_FIT_TOL` neben der exakten Kurve, also weniger als eine
/// Knotentoleranz (2e-5) auseinander; das Doppelte lässt Spielraum.
const FREEFORM_EDGE_MATCH: f64 = 2.0;

/// Zuschlag auf die Rasterzelle beim Verschweißen: Die Zelle ist um diesen Bruchteil größer als
/// der Schweißabstand, damit Rundung beim Teilen und beim Abstand nie eine Nachbarzelle überspringt.
const WELD_CELL_MARGIN: f64 = 1e-6;

/// Größter Betrag einer Koordinate in Zellen, bis zu dem eine Ecke ins Raster kommt (darüber
/// wird die Rundung beim Teilen zu grob; solche Ecken sind immer Kandidaten).
const WELD_CELL_LIMIT: f64 = 1e9;

impl Sewer<'_> {
    /// Rasterzelle von `p` (Zellgröße knapp über dem Schweißabstand `4 · tol.linear`); `None`
    /// für nicht endliche oder sehr weit entfernte Punkte und bei unbrauchbarer Toleranz.
    fn weld_cell(&self, p: DVec3) -> Option<Cell> {
        let cell = self.tol.linear * 4.0 * (1.0 + WELD_CELL_MARGIN);
        if !(cell > 0.0 && cell.is_finite()) {
            return None;
        }
        let q = p / cell;
        (q.is_finite() && q.abs().max_element() <= WELD_CELL_LIMIT)
            .then(|| (q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64))
    }

    /// Ecke an `p`; Ecken innerhalb der Toleranz werden verschweißt. Gewählt wird stets die
    /// zuerst angelegte passende Ecke (über das Raster gleich wie mit der linearen Suche).
    fn vertex(&mut self, p: DVec3) -> Id<Vertex> {
        let weld = self.tol.linear * 4.0;
        let cell = self.weld_cell(p);
        let found = match cell.filter(|_| shortcuts()) {
            // Passende Ecken liegen höchstens eine Zelle daneben (Zelle ≥ Schweißabstand); unter
            // allen Treffern zählt der kleinste Index, nicht der erste in Zellenreihenfolge.
            Some((x, y, z)) => {
                let mut best: Option<usize> = None;
                let mut take = |i: usize| {
                    if best.is_none_or(|b| i < b) && self.verts[i].0.distance(p) <= weld {
                        best = Some(i);
                    }
                };
                self.vert_always.iter().for_each(|&i| take(i));
                for dx in -1..=1i64 {
                    for dy in -1..=1i64 {
                        for dz in -1..=1i64 {
                            let c = (
                                x.saturating_add(dx),
                                y.saturating_add(dy),
                                z.saturating_add(dz),
                            );
                            if let Some(v) = self.vert_grid.get(&c) {
                                v.iter().for_each(|&i| take(i));
                            }
                        }
                    }
                }
                best.map(|i| self.verts[i].1)
            }
            None => self
                .verts
                .iter()
                .find(|(q, _)| q.distance(p) <= weld)
                .map(|(_, id)| *id),
        };
        if let Some(id) = found {
            return id;
        }
        let id = self.solid.add_vertex(p);
        let i = self.verts.len();
        self.verts.push((p, id));
        match cell {
            Some(c) => self.vert_grid.entry(c).or_default().push(i),
            None => self.vert_always.push(i),
        }
        id
    }

    /// Findet die gemeinsame Kante zu `seg` oder legt sie an; liefert die Halbkante in Richtung von `seg`.
    fn half_edge(&mut self, seg: &Seg, face: usize) -> HalfEdge {
        let a = self.vertex(seg.start());
        let b = self.vertex(seg.end());
        let (m, q1, q3) = (seg.at(0.5), seg.at(0.25), seg.at(0.75));
        let tol = self.tol.linear * 8.0;
        let freeform = self.freeform;
        let same = |r: &EdgeRec| {
            let ends = (r.a == a && r.b == b) || (r.a == b && r.b == a);
            if !freeform {
                return ends && r.mid.distance(m) <= tol;
            }
            // Freiformbeteiligung: `tol.linear` ist hier schon die weitere Knotentoleranz; zwei
            // Stücke sind dieselbe Kante nur, wenn Mitte und Viertelpunkte höchstens
            // `FREEFORM_EDGE_MATCH · tol.linear` neben dem schon angelegten Stück liegen
            // (Abstand zur Kurve, nicht zum Punkt gleichen Bruchteils: die Enden dürfen sich
            // beim Verschweißen längs der Kurve verschieben). Die Mittenprobe allein mit
            // `8 · tol.linear` legte einen flachen Bogen (Pfeilhöhe 1e-4) mit seiner Sehne zusammen.
            let close = self.tol.linear * FREEFORM_EDGE_MATCH;
            ends && [m, q1, q3].iter().all(|q| r.seg.closest(*q).1 <= close)
        };
        // Das Prädikat verlangt gleiche Ecken: Es genügen die Kanten dieses Eckenpaars, in
        // Anlegereihenfolge (erster Treffer wie bei der Suche über alle Kanten).
        let pair = if a <= b { (a, b) } else { (b, a) };
        let found = if shortcuts() {
            self.edge_pairs
                .get(&pair)
                .and_then(|v| v.iter().map(|&i| &self.edges[i]).find(|r| same(r)))
        } else {
            self.edges.iter().find(|r| same(r))
        };
        if let Some(r) = found {
            let forward =
                r.q1.distance(q1) + r.q3.distance(q3) <= r.q1.distance(q3) + r.q3.distance(q1);
            let id = r.id;
            self.uses.entry(id).or_default().push(face);
            return HalfEdge { edge: id, forward };
        }
        let edge = self.solid.add_edge(seg.curve.clone(), seg.t0, seg.t1, a, b);
        self.edge_pairs
            .entry(pair)
            .or_default()
            .push(self.edges.len());
        self.edges.push(EdgeRec {
            id: edge,
            a,
            b,
            mid: m,
            q1,
            q3,
            seg: seg.clone(),
        });
        self.uses.entry(edge).or_default().push(face);
        HalfEdge {
            edge,
            forward: true,
        }
    }

    fn loop_of(&mut self, segs: &[Seg], face: usize) -> Loop {
        Loop {
            half_edges: segs.iter().map(|s| self.half_edge(s, face)).collect(),
        }
    }
}

/// Teilt die Stücke einer Schleife an fremden Ecken, die in ihrem Inneren liegen (T-Stöße: die
/// Nachbarfläche wurde dort geteilt, diese nicht). Punkte im Schweißabstand der Enden zählen nicht.
///
/// Mit `idx` (Punktquader `(p, p)` über `pts`) werden nur die Punkte nahe am [`Seg::sound_box`]
/// des Stücks geprüft, aufsteigend wie in der Schleife über alle: Jeder Punkt, den
/// `surely_beyond` nicht verwirft, ist darunter; das Ergebnis ist bitgleich.
fn split_at_vertices(
    lp: &[Seg],
    pts: &[DVec3],
    idx: Option<&BoxIndex>,
    tol: &Tolerance,
) -> Vec<Seg> {
    let weld = tol.linear * 4.0;
    let mut out = Vec::with_capacity(lp.len());
    let mut near = Vec::new();
    for s in lp {
        let (a, b) = (s.start(), s.end());
        let mut cuts: Vec<(f64, DVec3)> = Vec::new();
        let mut take = |p: DVec3| {
            // Weit neben dem Stück: `closest` fände nie einen Abstand ≤ `tol.linear` (Ergebnis
            // gleich, spart die teure Suche bei Bögen).
            if s.surely_beyond(p, tol.linear) || p.distance(a) <= weld || p.distance(b) <= weld {
                return;
            }
            let (f, d) = s.closest(p);
            if d <= tol.linear && !cuts.iter().any(|(_, q)| q.distance(p) <= weld) {
                cuts.push((f, p));
            }
        };
        match idx {
            Some(ix) => {
                ix.near_box(&s.sound_box(), tol.linear + SOUND_BOX_SLACK, &mut near);
                near.iter().for_each(|&i| take(pts[i]));
            }
            None => pts.iter().for_each(|&p| take(p)),
        }
        cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut prev = 0.0;
        for f in cuts.into_iter().map(|(f, _)| f).chain(std::iter::once(1.0)) {
            out.push(s.sub(prev, f));
            prev = f;
        }
    }
    out
}

fn find(parent: &mut [usize], x: usize) -> usize {
    let mut r = x;
    while parent[r] != r {
        r = parent[r];
    }
    let mut c = x;
    while parent[c] != r {
        let n = parent[c];
        parent[c] = r;
        c = n;
    }
    r
}

/// Teilt ebene Flächenstücke, in deren Innerem die Ecke eines anderen ebenen Stücks liegt (Ecke
/// des anderen Körpers berührt die Fläche, TP 5a): Eine gerade Sehne durch die Ecke, ausgerichtet
/// auf die nächste Randecke des Stücks, trennt das Stück; die Ecke wird so Ecke beider Teile, und
/// die Körper hängen dort zusammen (eine Schale). Gekrümmte Stücke und Freiformbeteiligung bleiben
/// unverändert, ebenso ein Stück, das sich so nicht teilen lässt. Erst hier (nach der Auswahl)
/// geteilt, bleibt eine Fläche ohne den berührenden Körper (etwa beim Abziehen) ganz.
fn cut_at_inner_corners(pieces: Vec<Piece>, tol: &Tolerance) -> Vec<Piece> {
    // Nur Ecken zwischen geraden Kanten ebener Stücke: Eine gekrümmte Fläche, die eine Ebene in
    // einem Punkt berührt (etwa die Spitze eines Horntorus auf seinem Boden), ist eine
    // tangentiale Berührung und bleibt wie bisher.
    let corners: Vec<DVec3> = pieces
        .iter()
        .filter(|p| matches!(p.surface, Surface::Plane { .. }))
        .flat_map(|p| std::iter::once(&p.outer).chain(p.holes.iter()))
        .flatten()
        .filter(|s| matches!(s.curve, Curve::Line { .. }))
        .map(Seg::start)
        .collect();
    let boxes: Vec<Aabb> = corners.iter().map(|&p| (p, p)).collect();
    let idx = BoxIndex::new(&boxes);
    let mut near = Vec::new();
    let mut out = Vec::with_capacity(pieces.len());
    let mut todo: Vec<Piece> = pieces.into_iter().rev().collect();
    while let Some(piece) = todo.pop() {
        let Surface::Plane { frame } = &piece.surface else {
            out.push(piece);
            continue;
        };
        let geom = FaceGeom {
            surface: piece.surface.clone(),
            same_sense: piece.same_sense,
            domain: piece.domain,
            loops: std::iter::once(piece.outer.clone())
                .chain(piece.holes.iter().cloned())
                .collect(),
            tag: piece.tag.clone(),
        };
        let segs: Vec<&Seg> = geom.loops.iter().flatten().collect();
        let Some(bounds) = segs
            .iter()
            .map(|s| s.sound_box())
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        else {
            out.push(piece);
            continue;
        };
        idx.near_box(&bounds, tol.linear, &mut near);
        let weld = tol.linear * 4.0;
        // Randstücke nahe einer Ecke über einen Index (die meisten Ecken liegen auf dem Rand).
        let seg_boxes: Vec<Aabb> = segs.iter().map(|s| s.sound_box()).collect();
        let seg_idx = BoxIndex::new(&seg_boxes);
        let mut close = Vec::new();
        let inner = near.iter().map(|&i| corners[i]).find(|&c| {
            if (c - frame.origin).dot(frame.z).abs() > tol.linear {
                return false;
            }
            seg_idx.near_box(&(c, c), weld + SOUND_BOX_SLACK, &mut close);
            close.iter().all(|&k| segs[k].closest(c).1 > weld)
                && point_in_face(&geom, c, tol) == Containment::Inside
        });
        let Some(c) = inner else {
            out.push(piece);
            continue;
        };
        match chord_regions(&geom, &segs, c, tol) {
            Some(regions) => todo.extend(regions.into_iter().rev().map(|r| Piece {
                outer: r.outer,
                holes: r.holes,
                ..piece.clone()
            })),
            None => out.push(piece),
        }
    }
    out
}

/// Teilt die ebene Fläche `geom` (Randstücke `segs`) mit einer Sehne durch den inneren Punkt `c`,
/// gerichtet auf die nächste Randecke. `None`, wenn das nicht mindestens zwei Stücke ergibt.
fn chord_regions(geom: &FaceGeom, segs: &[&Seg], c: DVec3, tol: &Tolerance) -> Option<Vec<Region>> {
    let w = segs
        .iter()
        .map(|s| s.start())
        .min_by(|a, b| a.distance(c).total_cmp(&b.distance(c)))?;
    let dir = (w - c).normalize_or_zero();
    if dir == DVec3::ZERO {
        return None;
    }
    let reach = reach_beyond(c, segs.iter().copied());
    let ahead = ray_hit(c, dir, reach, segs, tol)?;
    let behind = ray_hit(c, -dir, reach, segs, tol)?;
    let line = Curve::Line { origin: c, dir };
    let chord = [
        Seg::new(line.clone(), -behind, 0.0),
        Seg::new(line, 0.0, ahead),
    ];
    let regions = split_face(geom, &chord, tol).ok()?;
    (regions.len() >= 2).then_some(regions)
}

/// Näht Flächenstücke zu einem `Solid` zusammen: Ecken und Kanten werden verschweißt, die Schalen
/// ergeben sich aus dem Zusammenhang über gemeinsame Kanten oder Ecken
/// ([`connected_shells`]).
///
/// Mit Freiformflächen oder -kurven gilt für das Verschweißen die Toleranz
/// [`pipeline_tol`](super::pipeline_tol): Schnittkurven liegen nur auf `NURBS_FIT_TOL` genau.
pub fn sew(pieces: Vec<Piece>, tol: &Tolerance) -> Result<Solid, BooleanError> {
    let freeform = pieces.iter().any(|p| {
        matches!(p.surface, Surface::Nurbs(_))
            || std::iter::once(&p.outer)
                .chain(p.holes.iter())
                .flatten()
                .any(seg_is_freeform)
    });
    let ptol = pipeline_tol(tol, freeform);
    let tol = &ptol;
    let pieces = if freeform {
        pieces
    } else {
        cut_at_inner_corners(pieces, tol)
    };
    let mut s = Sewer {
        solid: Solid::new(),
        verts: Vec::new(),
        vert_grid: HashMap::new(),
        vert_always: Vec::new(),
        edges: Vec::new(),
        edge_pairs: HashMap::new(),
        uses: HashMap::new(),
        tol,
        freeform,
    };
    let corners: Vec<DVec3> = pieces
        .iter()
        .flat_map(|p| std::iter::once(&p.outer).chain(p.holes.iter()))
        .flatten()
        .map(Seg::start)
        .collect();
    // Index über die Ecken für `split_at_vertices` (einmal je Nähen).
    let idx = shortcuts().then(|| {
        let boxes: Vec<Aabb> = corners.iter().map(|&p| (p, p)).collect();
        BoxIndex::new(&boxes)
    });
    for (i, p) in pieces.iter().enumerate() {
        if p.outer.is_empty() || p.holes.iter().any(|h| h.is_empty()) {
            return Err(BooleanError::NotClosed);
        }
        let outer = split_at_vertices(&p.outer, &corners, idx.as_ref(), tol);
        let outer = s.loop_of(&outer, i);
        let inner: Vec<Loop> = p
            .holes
            .iter()
            .map(|h| {
                let h = split_at_vertices(h, &corners, idx.as_ref(), tol);
                s.loop_of(&h, i)
            })
            .collect();
        let patch = if matches!(p.surface, Surface::Plane { .. }) {
            None
        } else {
            p.domain
        };
        s.solid.add_face(Face {
            surface: p.surface.clone(),
            same_sense: p.same_sense,
            outer,
            inner,
            patch,
            tag: p.tag.clone(),
        });
    }

    // Jede Kante muss von mindestens zwei Halbkanten benutzt werden (gerade Zahl und die
    // Richtungen prüft der Validator).
    if s.uses.values().any(|faces| faces.len() < 2) {
        return Err(BooleanError::NotClosed);
    }
    // Schalen: Zusammenhang über gemeinsame Kanten oder Ecken, nach der ersten Fläche geordnet.
    s.solid.shells = connected_shells(&s.solid);
    Ok(s.solid)
}

/// Trennt Stücke eines Ergebnisses, die sich nur an Kanten berühren (Handtest 2, H2).
///
/// Berühren sich zwei Stücke des Ergebnisses nur längs einer Kante (etwa ein Zapfen, unter dem
/// mit seiner Grundfläche ausgeschnitten wurde), benutzen vier Flächen dieselbe Kante. Um die
/// Kante herum liegen dann zwei Materialkeile; jeder wird von zwei der vier Flächen begrenzt.
/// Je Keil entsteht eine eigene Kante (gleiche Geometrie und Ecken), danach werden die Schalen
/// neu bestimmt.
///
/// Liefert `None`, wenn das nicht eindeutig geht: eine Kante mit anderer Benutzung als 2 oder
/// 4, zwei Flächen in gleicher Richtung um die Kante, oder ein Keil-Paar, das danach nicht in
/// verschiedenen Schalen liegt (ein Stück, das sich selbst an einer Kante berührt, bliebe eine
/// nicht mannigfaltige Ecke; das bleibt ein Fehler).
pub(super) fn split_edge_touching_lumps(solid: &Solid) -> Option<Solid> {
    let mut uses: HashMap<Id<Edge>, Vec<EdgeUse>> = HashMap::new();
    for (fid, face) in solid.faces.iter() {
        for (li, lp) in std::iter::once(&face.outer)
            .chain(face.inner.iter())
            .enumerate()
        {
            for (hi, he) in lp.half_edges.iter().enumerate() {
                uses.entry(he.edge).or_default().push((fid, li, hi));
            }
        }
    }
    let mut multi: Vec<(Id<Edge>, Vec<EdgeUse>)> =
        uses.into_iter().filter(|(_, u)| u.len() != 2).collect();
    if multi.is_empty() || multi.iter().any(|(_, u)| u.len() != 4) {
        return None;
    }
    multi.sort_by_key(|(e, _)| e.index());
    let mut out = solid.clone();
    // Je geteilter Kante die beiden Flächen des abgetrennten Keils.
    let mut moved: Vec<[Id<Face>; 2]> = Vec::new();
    for (eid, us) in &multi {
        let pairs = wedge_pairs(solid, *eid, us)?;
        let e = &solid.edges[*eid];
        let copy = out.add_edge(e.curve.clone(), e.t0, e.t1, e.start, e.end);
        let [p, q] = pairs[1];
        for &(fid, li, hi) in [us[p], us[q]].iter() {
            let face = &mut out.faces[fid];
            let lp = if li == 0 {
                &mut face.outer
            } else {
                &mut face.inner[li - 1]
            };
            lp.half_edges[hi].edge = copy;
        }
        moved.push([us[p].0, us[q].0]);
        // Der erste Keil behält die Kante; seine Flächen müssen in einer anderen Schale liegen.
        let [a, b] = pairs[0];
        moved.push([us[a].0, us[b].0]);
    }
    // Schalen neu: Zusammenhang über Kanten mit genau zwei Benutzungen.
    let face_ids: Vec<Id<Face>> = out.faces.iter().map(|(id, _)| id).collect();
    let index: HashMap<Id<Face>, usize> = face_ids
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    let mut by_edge: HashMap<Id<Edge>, Vec<usize>> = HashMap::new();
    for (i, id) in face_ids.iter().enumerate() {
        let face = &out.faces[*id];
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            for he in &lp.half_edges {
                by_edge.entry(he.edge).or_default().push(i);
            }
        }
    }
    let mut parent: Vec<usize> = (0..face_ids.len()).collect();
    for faces in by_edge.values() {
        if faces.len() != 2 {
            return None;
        }
        let (ra, rb) = (find(&mut parent, faces[0]), find(&mut parent, faces[1]));
        parent[ra] = rb;
    }
    // Die beiden Keile jeder geteilten Kante liegen in verschiedenen Schalen.
    for pair in moved.chunks(2) {
        let root = |parent: &mut Vec<usize>, f: Id<Face>| find(parent, index[&f]);
        let (w0, w1) = (pair[0], pair[1]);
        if root(&mut parent, w0[0]) != root(&mut parent, w0[1])
            || root(&mut parent, w1[0]) != root(&mut parent, w1[1])
            || root(&mut parent, w0[0]) == root(&mut parent, w1[0])
        {
            return None;
        }
    }
    let mut groups: HashMap<usize, Vec<Id<Face>>> = HashMap::new();
    for (i, id) in face_ids.iter().enumerate() {
        groups.entry(find(&mut parent, i)).or_default().push(*id);
    }
    let mut shells: Vec<Vec<Id<Face>>> = groups.into_values().collect();
    shells.sort_by_key(|faces| faces[0].index());
    out.shells = shells.into_iter().map(|faces| Shell { faces }).collect();
    Some(out)
}

/// Die zwei Materialkeile um die Kante `eid` mit ihren vier Benutzungen `us`: je Keil die
/// Indizes (in `us`) der beiden begrenzenden Flächen. `None`, wenn das nicht eindeutig ist.
fn wedge_pairs(solid: &Solid, eid: Id<Edge>, us: &[EdgeUse]) -> Option<[[usize; 2]; 2]> {
    if us.len() != 4 {
        return None;
    }
    match edge_wedges(solid, eid, us)?[..] {
        [p, q] => Some([p, q]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::compare::legacy_paths_for_tests;
    use super::super::index::BoxIndex;
    use super::super::seg::testgen::{Lcg, random_points, random_segs, same_segs};
    use super::*;

    /// Zufallsstücke gegen 2000 Punkte (ein Teil auf den Stücken): Mit Index entstehen
    /// bitgleich dieselben Stücke wie mit der Schleife über alle Punkte.
    #[test]
    fn split_at_vertices_gleich() {
        let base = Tolerance::default();
        for (seed, tol) in [(0x5e, base), (0x5f, pipeline_tol(&base, true))] {
            let mut rng = Lcg(seed);
            let segs = random_segs(&mut rng, 60);
            let pts = random_points(&mut rng, &segs, 2000, &tol);
            let boxes: Vec<_> = pts.iter().map(|&p| (p, p)).collect();
            let idx = BoxIndex::new(&boxes);
            let alt = split_at_vertices(&segs, &pts, None, &tol);
            let neu = split_at_vertices(&segs, &pts, Some(&idx), &tol);
            assert!(
                alt.len() > segs.len() + 200,
                "zu wenig Schnitte: {}",
                alt.len()
            );
            assert!(same_segs(&alt, &neu));
        }
    }

    fn sewer(tol: &Tolerance) -> Sewer<'_> {
        Sewer {
            solid: Solid::new(),
            verts: Vec::new(),
            vert_grid: HashMap::new(),
            vert_always: Vec::new(),
            edges: Vec::new(),
            edge_pairs: HashMap::new(),
            uses: HashMap::new(),
            tol,
            freeform: false,
        }
    }

    /// Ecken (mit Häufungen im Schweißabstand) und Kanten über Raster und Eckenpaar-Tabelle
    /// ergeben dieselben Ids wie die lineare Suche.
    #[test]
    fn sewer_gleich() {
        let tol = Tolerance::default();
        let mut rng = Lcg(0x60);
        let segs = random_segs(&mut rng, 40);
        let mut pts = random_points(&mut rng, &segs, 1500, &tol);
        // Häufungen: Nachbarn in 0 … 6 · tol.linear um schon vorhandene Punkte.
        for k in 0..1500 {
            let q = pts[k % 700];
            let d = DVec3::new(rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5);
            pts.push(q + d * tol.linear * 12.0);
        }
        let run = |legacy: bool| {
            let _g = legacy.then(legacy_paths_for_tests);
            let mut s = sewer(&tol);
            let ids: Vec<usize> = pts.iter().map(|&p| s.vertex(p).index()).collect();
            let mut hes = Vec::new();
            for (i, seg) in segs
                .iter()
                .chain(segs.iter().map(Seg::reversed).collect::<Vec<_>>().iter())
                .enumerate()
            {
                let h = s.half_edge(seg, i);
                hes.push((h.edge.index(), h.forward));
            }
            (ids, hes)
        };
        let (alt, neu) = (run(true), run(false));
        assert_eq!(alt, neu);
        // Es wurde tatsächlich verschweißt.
        assert!(alt.0.iter().max().unwrap() + 1 < pts.len());
    }
}
