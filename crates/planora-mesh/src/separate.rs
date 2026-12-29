//! Kantenzüge trennen, die sich nur wegen der groben Teilung schneiden.
//!
//! Zwei Kanten, die sich unter einem spitzen Winkel treffen (etwa Wandkreis und Flanke auf der
//! Stirnfläche eines Gewindes) oder dicht nebeneinander laufen, können sich als Sehnenzüge schneiden,
//! obwohl die Kurven es nicht tun: Die lange Sehne der einen liegt weiter innen als die der anderen.
//! Der Umriss der Fläche ist dann kein einfaches Polygon mehr und lässt sich nicht in Dreiecke
//! zerlegen. Hier bekommen genau die beteiligten Abschnitte zusätzliche Punkte auf der Kurve. Weil sie
//! in den gemeinsamen Kantenzug kommen, sehen beide Nachbarflächen dieselben Punkte.
//!
//! Berühren sich die Kurven wirklich in einer gemeinsamen Ecke (etwa eine Bohrung, die den Mantel von
//! innen trifft), gehen beide in derselben Richtung ab. Ihre Sehnen trennen sich, sobald die äußere,
//! flachere Kurve dort feiner geteilt ist als die innere. Gelingt auch das nicht, bleibt es ein Fehler.
//!
//! Das läuft nur, wenn eine Fläche sonst scheitert ([`crate::tessellate_with`]), dann aber bei jedem
//! Körper, nicht nur bei Gewinden. Netze, die ohne das gelingen, bleiben, wie sie sind.

use crate::tessellate::line_points;
use crate::trimmed::uv_map;
use planora_kernel::boolean::points_to_uv_indexed;
use planora_kernel::{Edge, Face, Id, Solid, Surface};
use planora_math::{DVec2, DVec3};

/// Höchstzahl der Runden. Je Runde halbiert sich ein beteiligter Abschnitt, seine Pfeilhöhe fällt auf
/// ein Viertel; danach bleibt es beim Fehler der Triangulierung.
const MAX_ROUNDS: usize = 16;
/// Höchstzahl zusätzlicher Punkte je Netz. Gewinde brauchen 1 bis 4 je Netz, meist in einer Runde.
const MAX_NEW_POINTS: usize = 1_000;
/// Kleinster Abstand (mm) zwischen Strecken ohne gemeinsame Ecke; was näher liegt, berührt sich.
const CONTACT: f64 = 1e-6;
/// Kleinere Pfeilhöhen (mm) werden nicht weiter geteilt. Deutlich unter [`CONTACT`]: Sind beide
/// Abschnitte so gerade und liegen immer noch aufeinander, berühren sich die Kurven.
const MIN_SAG: f64 = 1e-7;
/// Ist die eine Pfeilhöhe mehr als so viel Mal so groß wie die andere, wird nur der gröbere Abschnitt
/// geteilt. Beide zu teilen ließe das Verhältnis, und damit den Schnitt, bei Kanten bestehen, die sich
/// im gemeinsamen Eckpunkt berühren.
const SAG_RATIO: f64 = 2.0;
/// Kleinere Winkel zwischen zwei Kanten an einer Ecke gelten als Berührung.
const TANGENT: f64 = 1e-4;
/// Rundungsspielraum der Lageprüfung, bezogen auf die Größe des Umrisses.
const ROUNDING: f64 = 1e-14;

/// Abschnitt `index` des Kantenzugs `edge`.
type Piece = (usize, usize);

/// Punkt eines Kantenzugs.
#[derive(Clone, Copy, PartialEq)]
enum Node {
    /// Ecke des Körpers.
    Vertex(usize),
    /// Zwischenpunkt `.1` der Kante `.0`.
    Inner(usize, usize),
    /// An einem Pol eingefügt.
    Pole,
}

/// Strecke eines Umrisses in der Ebene bzw. im Parameterraum, gestreckt auf Millimeter.
#[derive(Clone, Copy)]
struct Side {
    a: DVec2,
    b: DVec2,
    ends: [Node; 2],
    /// `None`: an einem Pol eingefügt, nicht teilbar.
    piece: Option<Piece>,
}

/// Teilt Kantenzüge nach; merkt sich über mehrere Anläufe, wo auf der Kurve ihre Punkte liegen.
pub(crate) struct Separator<'a> {
    solid: &'a Solid,
    /// Parameter der Punkte je Kante, erst bei Bedarf gefüllt.
    params: Vec<Option<Vec<f64>>>,
    added: usize,
}

impl<'a> Separator<'a> {
    /// Für Kantenzüge aus `Discretizer::edge_polyline`.
    pub(crate) fn new(solid: &'a Solid) -> Self {
        Self {
            solid,
            params: vec![None; solid.edges.len()],
            added: 0,
        }
    }

    /// Teilt in `polylines` die Abschnitte, an denen sich die Kantenzüge der Flächen `faces` schneiden
    /// oder berühren. Eine Fläche, bei der das nicht hilft (ihre Kurven berühren sich wirklich, oder die
    /// Runden reichen nicht), bleibt, wie sie war. `false`, wenn nichts geteilt wurde oder es zu viele
    /// Punkte würden; dann lohnt kein weiterer Anlauf.
    pub(crate) fn separate(
        &mut self,
        faces: impl Iterator<Item = Id<Face>>,
        polylines: &mut [Vec<DVec3>],
    ) -> bool {
        let mut any = false;
        for face in faces {
            // Je Teilung Kante und Nummer des neuen Punkts, zum Zurücknehmen.
            let mut log: Vec<Piece> = Vec::new();
            if self.separate_face(&self.solid.faces[face], polylines, &mut log) {
                any |= !log.is_empty();
            } else {
                for &(edge, i) in log.iter().rev() {
                    self.params_of(polylines, edge).remove(i);
                    polylines[edge].remove(i);
                }
            }
            // Zurückgenommene Punkte zählen mit: Die Grenze gilt dem Aufwand.
            if self.added > MAX_NEW_POINTS {
                return false;
            }
        }
        any
    }

    /// Teilt für eine Fläche, bis sich nichts mehr schneidet; `false`, wenn das nicht gelingt.
    fn separate_face(
        &mut self,
        face: &Face,
        polylines: &mut [Vec<DVec3>],
        log: &mut Vec<Piece>,
    ) -> bool {
        let mut rounds = 0;
        // Bei Kreisen durch dieselbe Ecke ist die Pfeilhöhe des äußeren größer, oft nur wenig. Beide zu
        // teilen, ließe die Sehnen aufeinander.
        let ratio = if has_tangent_pinch(self.solid, face) {
            1.0
        } else {
            SAG_RATIO
        };
        loop {
            let (split, stuck) = self.pieces_to_split(face, polylines, ratio);
            if stuck && rounds > 0 {
                return false;
            }
            if split.is_empty() {
                return true;
            }
            rounds += 1;
            self.added += split.len();
            if rounds > MAX_ROUNDS || self.added > MAX_NEW_POINTS {
                return false;
            }
            // Von hinten einfügen, damit die Nummern der vorderen Abschnitte stimmen.
            for &piece in split.iter().rev() {
                let (t, point) = self.middle(polylines, piece);
                let (edge, i) = piece;
                self.params_of(polylines, edge).insert(i + 1, t);
                polylines[edge].insert(i + 1, point);
                log.push((edge, i + 1));
            }
        }
    }

    /// Je Schnitt der gröbere der beiden Abschnitte, bei ähnlicher Pfeilhöhe (bis zum Verhältnis
    /// `ratio`) beide; aufsteigend.
    /// Dazu, ob ein Schnitt bleibt, an dem es nichts mehr zu teilen gibt.
    fn pieces_to_split(
        &mut self,
        face: &Face,
        polylines: &[Vec<DVec3>],
        ratio: f64,
    ) -> (Vec<Piece>, bool) {
        let mut split: Vec<Piece> = Vec::new();
        let mut stuck = false;
        for (p, q) in conflicts(&sides(self.solid, face, polylines)) {
            let sag_p = p.map_or(0.0, |x| self.sag(polylines, x));
            let sag_q = q.map_or(0.0, |x| self.sag(polylines, x));
            stuck |= sag_p.max(sag_q) <= MIN_SAG;
            for (piece, own, other) in [(p, sag_p, sag_q), (q, sag_q, sag_p)] {
                if own > MIN_SAG && own * ratio >= other {
                    split.extend(piece);
                }
            }
        }
        split.sort_unstable();
        split.dedup();
        (split, stuck)
    }

    /// Parameter der Punkte einer Kante. Beim ersten Mal ist sie noch gleichmäßig geteilt.
    fn params_of(&mut self, polylines: &[Vec<DVec3>], edge: usize) -> &mut Vec<f64> {
        let e = &self.solid.edges[Id::<Edge>::from_index(edge)];
        self.params[edge].get_or_insert_with(|| {
            let n = polylines[edge].len() - 1;
            (0..=n)
                .map(|k| e.t0 + (e.t1 - e.t0) * k as f64 / n as f64)
                .collect()
        })
    }

    /// Parameter und Kurvenpunkt in der Mitte eines Abschnitts.
    fn middle(&mut self, polylines: &[Vec<DVec3>], (edge, i): Piece) -> (f64, DVec3) {
        let ts = self.params_of(polylines, edge);
        let t = 0.5 * (ts[i] + ts[i + 1]);
        let e = &self.solid.edges[Id::<Edge>::from_index(edge)];
        (t, e.curve.point(t))
    }

    /// Pfeilhöhe eines Abschnitts: Abstand der Kurve von der Sehnenmitte.
    fn sag(&mut self, polylines: &[Vec<DVec3>], piece: Piece) -> f64 {
        let (edge, i) = piece;
        let points = &polylines[edge];
        let chord = 0.5 * (points[i] + points[i + 1]);
        self.middle(polylines, piece).1.distance(chord)
    }
}

/// Berühren sich die Ringe der Fläche tangential in einer Ecke? Sie laufen dann mehrfach durch die Ecke,
/// und zwei Kanten gehen dort in dieselbe Richtung ab. Eine Sichelspitze (einmal durchlaufen) zählt
/// nicht.
fn has_tangent_pinch(solid: &Solid, face: &Face) -> bool {
    // Ecke, Kante und Richtung, in der die Kante die Ecke verlässt.
    let mut leaving: Vec<(usize, usize, DVec3)> = Vec::new();
    for he in std::iter::once(&face.outer)
        .chain(face.inner.iter().filter(|l| !solid.is_vertex_loop(l)))
        .flat_map(|l| l.without_slits().half_edges)
    {
        let e = &solid.edges[he.edge];
        let along = (e.t1 - e.t0).signum();
        for (vertex, t, sign) in [(e.start, e.t0, along), (e.end, e.t1, -along)] {
            let direction = (e.curve.tangent(t) * sign).normalize_or_zero();
            leaving.push((vertex.index(), he.edge.index(), direction));
        }
    }
    leaving.sort_by_key(|(vertex, ..)| *vertex);
    leaving.chunk_by(|a, b| a.0 == b.0).any(|at| {
        // Zwei Kantenenden je Durchlauf.
        at.len() > 2
            && at.iter().enumerate().any(|(i, (_, edge, u))| {
                at[i + 1..].iter().any(|(_, other, v)| {
                    edge != other && u.dot(*v) > 0.0 && u.cross(*v).length() < TANGENT
                })
            })
    })
}

/// Die Strecken aller Ringe einer Fläche, so wie sie trianguliert werden: nur ebene Flächen ohne ihre
/// Schlitze. Auf gekrümmten gehört eine Naht bis zu einem Pol dazu.
fn sides(solid: &Solid, face: &Face, polylines: &[Vec<DVec3>]) -> Vec<Side> {
    let flat = matches!(face.surface, Surface::Plane { .. });
    let mut out = Vec::new();
    let loops = std::iter::once(&face.outer)
        .chain(face.inner.iter().filter(|l| !solid.is_vertex_loop(l)))
        .map(|l| if flat { l.without_slits() } else { l.clone() });
    for lp in loops {
        let mut points = Vec::new();
        let mut nodes = Vec::new();
        let mut pieces = Vec::new();
        for he in &lp.half_edges {
            let edge = he.edge.index();
            let n = polylines[edge].len().saturating_sub(1);
            for point in line_points(he, polylines) {
                points.push(polylines[edge][point]);
                pieces.push((edge, if he.forward { point } else { point - 1 }));
                nodes.push(if point == 0 {
                    Node::Vertex(solid.edges[he.edge].start.index())
                } else if point == n {
                    Node::Vertex(solid.edges[he.edge].end.index())
                } else {
                    Node::Inner(edge, point)
                });
            }
        }
        let n = points.len();
        let uv: Vec<(DVec2, Option<usize>)> = if let Surface::Plane { frame } = &face.surface {
            let flat = points.iter().map(|p| frame.to_local(*p));
            flat.enumerate()
                .map(|(i, p)| (DVec2::new(p.x, p.y), Some(i)))
                .collect()
        } else {
            points_to_uv_indexed(&face.surface, face.same_sense, &points)
        };
        out.extend((0..uv.len()).map(|i| {
            let ((a, from), (b, to)) = (uv[i], uv[(i + 1) % uv.len()]);
            let node = |i: Option<usize>| i.map_or(Node::Pole, |i| nodes[i]);
            Side {
                a,
                b,
                ends: [node(from), node(to)],
                piece: from.filter(|i| to == Some((i + 1) % n)).map(|i| pieces[i]),
            }
        }));
    }
    if !flat {
        let outline: Vec<DVec2> = out.iter().map(|s| s.a).collect();
        let scale = uv_map(&face.surface, &[outline]).mean();
        for s in &mut out {
            s.a *= scale;
            s.b *= scale;
        }
    }
    out
}

/// Paare von Strecken, die sich schneiden oder berühren (gemeinsame Ecken zählen nicht).
fn conflicts(sides: &[Side]) -> Vec<(Option<Piece>, Option<Piece>)> {
    let ends = || sides.iter().flat_map(|s| [s.a, s.b]);
    let lo = ends().fold(DVec2::INFINITY, DVec2::min);
    let hi = ends().fold(DVec2::NEG_INFINITY, DVec2::max);
    // Geordnet längs der Richtung, in der die Strecken im Verhältnis zum Umriss am kürzesten sind; so
    // bleiben auch bei langen Bändern (Schraubenlinien) nur wenige Nachbarn zu prüfen.
    let covered: DVec2 = sides.iter().map(|s| (s.b - s.a).abs()).sum();
    let size = hi - lo;
    let along = if covered.x * size.y <= covered.y * size.x {
        DVec2::X
    } else {
        DVec2::Y
    };
    let range = |s: &Side| {
        let (a, b) = (s.a.dot(along), s.b.dot(along));
        (a.min(b), a.max(b))
    };
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by(|&i, &j| range(&sides[i]).0.total_cmp(&range(&sides[j]).0));
    let slack = ROUNDING * lo.abs().max(hi.abs()).max_element();
    let mut found = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    for i in order {
        let s = &sides[i];
        let start = range(s).0;
        active.retain(|&j| range(&sides[j]).1 + CONTACT >= start);
        for &j in &active {
            let o = &sides[j];
            // Eine Naht läuft denselben Abschnitt hin und zurück.
            let same = s.piece.is_some() && s.piece == o.piece;
            if !same && touch(s, o, slack) {
                found.push((s.piece, o.piece));
            }
        }
        active.push(i);
    }
    found
}

/// Schneiden oder berühren sich die Strecken? Von einer gemeinsamen Ecke aus zählt nur, wenn sie
/// aufeinander liegen.
fn touch(s: &Side, o: &Side, slack: f64) -> bool {
    let apart = |a: DVec2, b: DVec2, c: DVec2, d: DVec2| {
        (a.min(b) - c.max(d)).max_element() > CONTACT
            || (c.min(d) - a.max(b)).max_element() > CONTACT
    };
    if apart(s.a, s.b, o.a, o.b) {
        return false;
    }
    let ways = |s: &Side| {
        let [from, to] = s.ends;
        [(s.a, from, s.b), (s.b, to, s.a)]
    };
    for (p, at, q) in ways(s) {
        for (c, node, d) in ways(o) {
            // Über eine Naht hinweg liegt dieselbe Ecke an zwei Stellen.
            if at == node && (p - c).abs().max_element() <= CONTACT {
                let (u, v) = (q - p, d - c);
                return u.dot(v) > 0.0 && u.perp_dot(v).abs() <= slack * u.length().max(v.length());
            }
        }
    }
    let opposite = |x: &Side, y: &Side| {
        let u = x.b - x.a;
        u.perp_dot(y.a - x.a) * u.perp_dot(y.b - x.a) <= 0.0
    };
    let near = |p: DVec2, x: &Side| {
        let u = x.b - x.a;
        let along = (p - x.a).dot(u) / u.length_squared().max(f64::MIN_POSITIVE);
        p.distance(x.a + along.clamp(0.0, 1.0) * u) <= CONTACT
    };
    (opposite(s, o) && opposite(o, s))
        || near(s.a, o)
        || near(s.b, o)
        || near(o.a, s)
        || near(o.b, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Discretizer, TessellationOptions, tessellate};
    use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Profile, ProfileLoop, Segment};
    use planora_math::Frame;

    fn extruded(outer: ProfileLoop, z0: f64, height: f64) -> Solid {
        let profile = Profile {
            outer,
            holes: Vec::new(),
        };
        let frame = Frame {
            origin: DVec3::Z * z0,
            ..Frame::WORLD
        };
        AnalyticKernel::default()
            .extrude(&profile, &frame, height)
            .unwrap()
    }

    /// Schmale Sichel weit neben dem Zylinder. Der innere Bogen beginnt mit einem kurzen Stück und
    /// ist dort feiner geteilt; bei grober Sehne schneidet ihn deshalb der äußere.
    fn crescent() -> Solid {
        let (half, inner_half) = (1.4_f64, 1.38_f64);
        let r = 10.0 * half.sin() / inner_half.sin();
        let x = 100.0;
        let inner = DVec2::new(x + 10.0 * half.cos() - r * inner_half.cos(), 0.0);
        let outline = ProfileLoop {
            start: DVec2::new(x + 10.0 * half.cos(), -10.0 * half.sin()),
            segments: vec![
                Segment::Arc {
                    center: DVec2::new(x, 0.0),
                    sweep: 2.0 * half,
                },
                Segment::Arc {
                    center: inner,
                    sweep: -0.4,
                },
                Segment::Arc {
                    center: inner,
                    sweep: 0.4 - 2.0 * inner_half,
                },
            ],
        };
        extruded(outline, 0.0, 2.0)
    }

    /// Eine Fläche, deren Ringe sich wirklich berühren (eine Bohrung am Mantel), bekommt am äußeren Ring
    /// zusätzliche Punkte und hindert die Reparatur der anderen nicht, gleich in welcher Reihenfolge.
    #[test]
    fn a_touching_face_is_split_like_the_others() {
        let k = AnalyticKernel::default();
        let blank = k.make_cylinder(30.0, 2.0).unwrap();
        let bore = extruded(
            ProfileLoop::circle(DVec2::from_angle(0.7) * 25.0, 5.0),
            -1.0,
            4.0,
        );
        for (a, b) in [(&blank, &crescent()), (&crescent(), &blank)] {
            let both = k.boolean(a, b, BoolOp::Union).unwrap();
            let s = k.boolean(&both, &bore, BoolOp::Difference).unwrap();
            let disc = Discretizer::new(&s, 0.5);
            let before: Vec<Vec<DVec3>> = (0..s.edges.len())
                .map(|i| disc.edge_polyline(&s, Id::from_index(i)))
                .collect();
            let mut lines = before.clone();
            assert!(Separator::new(&s).separate(s.faces.iter().map(|(id, _)| id), &mut lines));
            for (_, face) in s.faces.iter() {
                let touching = has_tangent_pinch(&s, face);
                assert_eq!(conflicts(&sides(&s, face, &lines)).len(), 0);
                let own = |lines: &[Vec<DVec3>]| sides(&s, face, lines).len();
                assert!(!touching || own(&lines) > own(&before));
            }
            let coarse = TessellationOptions {
                chord_tolerance: 0.5,
            };
            assert!(tessellate(&s, &coarse).is_ok());
        }
    }

    /// Der Kegelmantel bis zur Spitze hat eine Naht, die im Ring hin und zurück läuft. Ohne sie schlösse
    /// sich der Umriss quer über den Mantel und schnitte sich überall selbst.
    #[test]
    fn a_cone_up_to_its_tip_has_no_conflicts() {
        let k = AnalyticKernel::default();
        let cone = k.make_cone(30.0, 20.0).unwrap();
        let s = k.boolean(&cone, &crescent(), BoolOp::Union).unwrap();
        let disc = Discretizer::new(&s, 0.5);
        let mut lines: Vec<Vec<DVec3>> = (0..s.edges.len())
            .map(|i| disc.edge_polyline(&s, Id::from_index(i)))
            .collect();
        for (_, face) in s.faces.iter() {
            if matches!(face.surface, Surface::Cone { .. }) {
                assert_eq!(conflicts(&sides(&s, face, &lines)).len(), 0);
            }
        }
        assert!(Separator::new(&s).separate(s.faces.iter().map(|(id, _)| id), &mut lines));
    }
}
