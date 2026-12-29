//! Setzt ein Gewinde anstelle einer glatten Zylinderwand in einen Körper ein, ohne Schnitt.
//!
//! Die Wand steht schon auf dem Radius der Spitze. Reicht das Gewinde bis an eine Ebene quer zur
//! Achse, bekommt deren Schleife den Umriss des Gewindes. An jedem anderen Ende schließt eine ebene
//! Fläche die Nut; der Kreis der Wand zerfällt dort in den Bogen der Spitze und den Bogen über der
//! Nut. Bleibt ein Stück Wand übrig, ist es eine eigene glatte Fläche.
//!
//! Wände mit Aussparungen bearbeitet [`insert_trimmed`].

use super::build::{END_ROLE, Skin, add_thread_faces, check_length, raised, tag};
use super::open_side::insert_open;
use super::profile::MIN_SIZE;
use super::room::Room;
use super::trimmed::{insert_trimmed, resized};
use super::under::insert_under;
use super::{ThreadForm, ThreadFormError};
use crate::geometry::{Curve, Surface, UvRect};
use crate::ids::Id;
use crate::topology::{
    Edge, EdgeUse, Face, FaceTag, HalfEdge, Loop, Shell, Solid, Vertex, edge_uses,
};
use crate::validate::validate_with;
use planora_math::{Frame, TAU, Tolerance};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// Gewinde auf einem Teil einer Wand. `start` und `end` zählen ab dem unteren Ende der Wand, das ist
/// das Ende mit dem kleineren `v`. Dort ist auch der Gang verankert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadCut {
    pub form: ThreadForm,
    pub start: f64,
    pub end: f64,
}

/// Ersetzt die Zylinderfläche `wall` durch ein Gewinde. Spitze und glatter Rest tragen die Marke
/// der Wand, alle übrigen Flächen behalten ihre.
///
/// Der Radius der Wand ist `cut.form.crest` oder steht höchstens um die Gewindetiefe darüber (außen
/// größer, innen kleiner); dann kommt sie dabei auf dieses Maß. An einem Kegel oder einer schrägen
/// Fläche verschiebt das ihr Ende. `start` und `end` zählen ab der alten Wand: Ein Ende des Gewindes,
/// das bis an das Ende der Wand reicht, wandert mit, jedes andere bleibt an seiner Stelle. Der Gang
/// ist am unteren Ende der neuen Wand verankert. An Kanten, die zur Wand hin
/// gerundet sind, geht das Gewinde nur mit einem solchen Überstand.
///
/// Querlöcher, Längsnuten und Abflachungen schneiden die Gänge durch. Zerlegen sie die Wand in
/// mehrere Flächen, gehören alle Stücke dazu, die auf demselben Zylinder mit derselben Seite zum
/// Material liegen und deren Höhen sich mit denen von `wall` überschneiden, auch über weitere Stücke
/// hinweg. Stücke, die nur übereinander liegen (etwa beiderseits eines Freistichs), sind eigene
/// Wände. Das untere Ende ist das tiefste aller Stücke.
///
/// Fehler: [`Wall`](ThreadFormError::Wall), wenn `wall` kein Zylinder ist, nicht zu den Maßen passt
/// oder kürzer ist als das Gewinde; [`Protrusion`](ThreadFormError::Protrusion), wenn im Bereich des
/// Gewindes Material von der Wand vorsteht; [`Smooth`](ThreadFormError::Smooth), wenn sie dort glatt in
/// eine Fläche übergeht, die mit ihr wandern müsste; [`Neighbour`](ThreadFormError::Neighbour), wenn die Nut abseits
/// der Aussparungen eine andere Fläche träfe; [`Trim`](ThreadFormError::Trim), wenn sich das Gewinde
/// nicht auf die Aussparungen zuschneiden lässt. Bei Abbruch über `cancel` ist es
/// [`Cancelled`](ThreadFormError::Cancelled).
///
/// Ein glatter Rest unter [`MIN_SIZE`] entsteht nicht: Das Gewinde reicht dann bis an das Ende der
/// Wand.
pub fn insert_thread(
    solid: &Solid,
    wall: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(ThreadFormError::Cancelled);
    }
    cut.form.check()?;
    match insert_in_front(solid, wall, cut, tol, cancel) {
        Err(
            blocked @ (ThreadFormError::Protrusion
            | ThreadFormError::Neighbour
            | ThreadFormError::Smooth),
        ) => match insert_under(solid, wall, cut, tol, cancel) {
            Err(ThreadFormError::Cancelled) => Err(ThreadFormError::Cancelled),
            Err(_) if blocked == ThreadFormError::Smooth => {
                match insert_open(solid, wall, cut, tol, cancel) {
                    Err(ThreadFormError::Cancelled) => Err(ThreadFormError::Cancelled),
                    open => open.map_err(|_| blocked),
                }
            }
            under => under.map_err(|_| blocked),
        },
        done => done,
    }
}

/// [`insert_thread`], ohne unter vorstehendem Material durchzuschneiden.
pub(super) fn insert_in_front(
    solid: &Solid,
    wall: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let Some(smooth) = SmoothWall::new(solid, wall, tol) else {
        return insert_trimmed(solid, wall, cut, tol, cancel);
    };
    let [low, high] = smooth.rims.each_ref().map(|rim| rim.z);
    if cut.form.surplus(smooth.radius, smooth.inward, tol)? > tol.linear {
        return insert_oversized(solid, wall, cut, tol, cancel);
    }
    let (span, reaches) = cut.on_wall([low, high], tol)?;
    let form = ThreadForm {
        crest: smooth.radius,
        ..cut.form
    };
    check_length(&form, span)?;

    let end_planes = smooth.end_planes(reaches);
    let room = Room {
        solid,
        wall,
        frame: &smooth.frame,
        crest: form.crest,
        root: form.root,
        span,
        end_planes: end_planes.iter().flatten().map(|(face, _)| *face).collect(),
        tol,
        cancel,
    };
    match room.check() {
        // Die Teilung einer Stirn liefe durch die Nut.
        Err(ThreadFormError::Neighbour) if smooth.has_split_end(solid, reaches, tol) => {
            return insert_trimmed(solid, wall, cut, tol, cancel);
        }
        checked => checked?,
    }
    let result = smooth.insert(solid, wall, &form, (span, reaches), low, tol)?;
    match validate_with(&result, tol) {
        Ok(_) => Ok(result),
        Err(e) => Err(ThreadFormError::Trim(e.to_string())),
    }
}

/// Bringt erst die glatte Wand auf Maß. Geht das nicht, weil eine Stirn geteilt ist, schneidet
/// [`insert_trimmed`] sie gleich mit.
fn insert_oversized(
    solid: &Solid,
    wall: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    match resized(solid, wall, cut, tol, cancel) {
        Ok((sized, wall, cut)) => insert_thread(&sized, wall, &cut, tol, cancel),
        Err(ThreadFormError::Trim(_)) => insert_trimmed(solid, wall, cut, tol, cancel),
        Err(e) => Err(e),
    }
}

impl ThreadForm {
    /// Nimmt [`insert_thread`] eine Wand mit diesem Radius, ohne dass sie vorher auf Maß kommt?
    /// `inward`: Lochwand.
    pub fn takes_wall(&self, radius: f64, inward: bool, tol: &Tolerance) -> bool {
        self.surplus(radius, inward, tol).is_ok()
    }

    /// So weit steht eine Wand mit diesem Radius über der Spitze; ein Fehler, wenn sie nicht passt.
    pub(super) fn surplus(
        &self,
        radius: f64,
        inward: bool,
        tol: &Tolerance,
    ) -> Result<f64, ThreadFormError> {
        let surplus = if inward {
            self.crest - radius
        } else {
            radius - self.crest
        };
        let depth = (self.crest - self.root).abs();
        let fits = surplus >= -tol.linear && surplus <= depth && inward == self.is_internal();
        fits.then_some(surplus).ok_or(ThreadFormError::Wall)
    }
}

impl ThreadCut {
    /// Höhen des Gewindes an einer Wand von `low` bis `high`, und ob es ihre Enden erreicht.
    pub(super) fn on_wall(
        &self,
        [low, high]: [f64; 2],
        tol: &Tolerance,
    ) -> Result<([f64; 2], [bool; 2]), ThreadFormError> {
        // So zählt auch NaN als Fehler.
        let inside = self.start >= -tol.linear && self.end <= high - low + tol.linear;
        if !inside {
            return Err(ThreadFormError::Wall);
        }
        // Eine so schmale Fläche könnte kein späterer Schnitt und kein Import mehr auflösen.
        let reaches = [self.start < MIN_SIZE, self.end > high - low - MIN_SIZE];
        let span = [
            if reaches[0] { low } else { low + self.start },
            if reaches[1] { high } else { low + self.end },
        ];
        Ok((span, reaches))
    }
}

/// Ein Bogen am Rand der Wand, gegen den Uhrzeigersinn um die Achse.
struct RimArc {
    edge: HalfEdge,
    start: Id<Vertex>,
    end: Id<Vertex>,
    /// Winkel des Anfangs, im Rahmen der Wand.
    angle: f64,
    sweep: f64,
}

/// Voller Kreis am Ende der Wand, die Bögen der Reihe nach.
struct Rim {
    z: f64,
    arcs: Vec<RimArc>,
    /// Ebene, deren Schleife (Nummer wie in [`EdgeUse`]) genau dieser Kreis ist.
    plane: Option<(Id<Face>, usize)>,
    /// Die andere Fläche je Bogen.
    neighbours: Vec<Id<Face>>,
}

impl Rim {
    /// Ordnet die Bögen; `None`, wenn sie keinen vollen Kreis bilden.
    fn new(
        solid: &Solid,
        uses: &[Vec<EdgeUse>],
        wall: Id<Face>,
        arcs: Vec<(f64, RimArc)>,
    ) -> Option<Rim> {
        let z = arcs.first()?.0;
        let mut arcs: Vec<RimArc> = arcs.into_iter().map(|(_, arc)| arc).collect();
        arcs.sort_by(|a, b| a.angle.total_cmp(&b.angle));
        let sweep: f64 = arcs.iter().map(|a| a.sweep).sum();
        let closed = (0..arcs.len()).all(|i| arcs[i].end == arcs[(i + 1) % arcs.len()].start);
        if !closed || (sweep - TAU).abs() > FULL_TURN_SLACK {
            return None;
        }
        // Jeder Bogen hat genau eine weitere Fläche.
        let neighbours: Vec<EdgeUse> = arcs
            .iter()
            .map(|arc| match uses[arc.edge.edge.index()][..] {
                [a, b] if (a.0 == wall) != (b.0 == wall) => Some(if a.0 == wall { b } else { a }),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let (face, at, _) = neighbours[0];
        let whole = neighbours.iter().all(|n| (n.0, n.1) == (face, at))
            && loop_of(&solid.faces[face], at).half_edges.len() == arcs.len()
            && matches!(solid.faces[face].surface, Surface::Plane { .. });
        Some(Rim {
            z,
            arcs,
            plane: whole.then_some((face, at)),
            neighbours: neighbours.iter().map(|n| n.0).collect(),
        })
    }
}

/// Spielraum beim Zusammenzählen der Bögen zum vollen Kreis (Bogenmaß).
const FULL_TURN_SLACK: f64 = 1e-6;

fn loop_of(face: &Face, at: usize) -> &Loop {
    if at == 0 {
        &face.outer
    } else {
        &face.inner[at - 1]
    }
}

/// Zylinderfläche zwischen zwei vollen Kreisen quer zur Achse.
pub(super) struct SmoothWall {
    pub(super) frame: Frame,
    radius: f64,
    /// Lochwand: Die Normale zeigt zur Achse.
    inward: bool,
    tag: Option<FaceTag>,
    /// Unteres und oberes Ende.
    rims: [Rim; 2],
}

impl SmoothWall {
    pub(super) fn new(solid: &Solid, id: Id<Face>, tol: &Tolerance) -> Option<SmoothWall> {
        let face = solid.faces.get(id)?;
        let Surface::Cylinder { frame, radius } = face.surface else {
            return None;
        };
        let inward = !face.same_sense;
        let uses = edge_uses(solid);
        let mut ends: [Vec<(f64, RimArc)>; 2] = [Vec::new(), Vec::new()];
        for he in std::iter::once(&face.outer)
            .chain(&face.inner)
            .flat_map(|lp| &lp.half_edges)
        {
            let edge = &solid.edges[he.edge];
            let used = &uses[he.edge.index()];
            // Die Naht läuft hin und zurück und fällt mit der Wand weg.
            if used.len() == 2 && used.iter().all(|u| u.0 == id) && !edge.is_point() {
                continue;
            }
            let (z, arc) = rim_arc(edge, *he, &frame, radius, tol)?;
            // Links vom Rand liegt die Fläche: außen läuft er unten gegen den Uhrzeigersinn, oben
            // mit ihm.
            let lower = (arc.edge.forward == he.forward) != inward;
            ends[usize::from(!lower)].push((z, arc));
        }
        let level = ends
            .iter()
            .all(|end| end.iter().all(|(z, _)| (z - end[0].0).abs() <= tol.linear));
        let [low, high] = ends.map(|arcs| Rim::new(solid, &uses, id, arcs));
        let rims = [low?, high?];
        (level && rims[0].z + tol.linear < rims[1].z).then(|| SmoothWall {
            frame,
            radius,
            inward,
            tag: face.tag.clone(),
            rims,
        })
    }
}

impl SmoothWall {
    /// Besteht ein erreichtes Ende nur aus Ebenen quer zur Achse, aber aus mehreren?
    fn has_split_end(&self, solid: &Solid, reaches: [bool; 2], tol: &Tolerance) -> bool {
        self.rims.iter().zip(reaches).any(|(rim, reached)| {
            let planes = rim.neighbours.iter().collect::<HashSet<_>>();
            let across = |id: &&Id<Face>| {
                matches!(&solid.faces[**id].surface, Surface::Plane { frame }
                    if frame.z.cross(self.frame.z).length() * self.radius <= tol.linear)
            };
            reached && planes.len() > 1 && planes.iter().all(across)
        })
    }

    /// Ebenen, die an den erreichten Enden den Umriss des Gewindes bekommen.
    fn end_planes(&self, reaches: [bool; 2]) -> [Option<(Id<Face>, usize)>; 2] {
        [0, 1].map(|i| self.rims[i].plane.filter(|_| reaches[i]))
    }

    /// Setzt das Gewinde an die Stelle der Wand `id`. Ob es Platz hat, prüft der Aufrufer, ebenso
    /// das Ergebnis.
    pub(super) fn insert(
        &self,
        solid: &Solid,
        id: Id<Face>,
        form: &ThreadForm,
        (span, reaches): ([f64; 2], [bool; 2]),
        anchor: f64,
        tol: &Tolerance,
    ) -> Result<Solid, ThreadFormError> {
        let mut work = solid.clone();
        let skin = Skin {
            crest_tag: self.tag.clone(),
            inward: self.inward,
        };
        let thread = add_thread_faces(&mut work, form, &self.frame, span, anchor, &skin)?;
        let mut swap = Swap {
            work,
            wall: self,
            tol,
            added: thread.faces,
            pieces: HashMap::new(),
            merged: HashMap::new(),
        };
        let planes = self.end_planes(reaches);
        for (i, outline) in [thread.start, thread.end].into_iter().enumerate() {
            match planes[i] {
                Some((face, at)) => swap.outline_plane(face, at, &self.rims[i], outline),
                None => swap.close_groove(i, span[i], reaches[i], outline),
            }
        }
        Ok(swap.finish(id))
    }
}

/// Höhe und Bogen einer Randkante; `None`, wenn sie nicht auf einem Kreis quer zur Achse liegt.
fn rim_arc(
    edge: &Edge,
    he: HalfEdge,
    frame: &Frame,
    radius: f64,
    tol: &Tolerance,
) -> Option<(f64, RimArc)> {
    let Curve::Circle {
        frame: circle,
        radius: r,
    } = &edge.curve
    else {
        return None;
    };
    let center = frame.to_local(circle.origin);
    let across = circle.z.cross(frame.z).length() * radius <= tol.linear
        && center.truncate().length() <= tol.linear
        && (r - radius).abs() <= tol.linear;
    let sweep = (edge.t1 - edge.t0) * circle.z.dot(frame.z).signum();
    if !across || sweep == 0.0 {
        return None;
    }
    let forward = sweep > 0.0;
    let (t, start, end) = if forward {
        (edge.t0, edge.start, edge.end)
    } else {
        (edge.t1, edge.end, edge.start)
    };
    let p = frame.to_local(edge.curve.point(t));
    let arc = RimArc {
        edge: HalfEdge {
            edge: he.edge,
            forward,
        },
        start,
        end,
        angle: p.y.atan2(p.x),
        sweep: sweep.abs(),
    };
    Some((center.z, arc))
}

/// Stück des Kreises in der Höhe eines Gewindeendes.
struct Piece {
    start: Id<Vertex>,
    end: Id<Vertex>,
    edge: HalfEdge,
}

/// Der Umbau: Gewindeflächen sind schon in `work`, die alten Kanten werden am Schluss ersetzt.
struct Swap<'a> {
    work: Solid,
    wall: &'a SmoothWall,
    tol: &'a Tolerance,
    /// Neue Flächen; sie gehören zur Schale der Wand.
    added: Vec<Id<Face>>,
    /// Stücke, in die eine Kante zerfällt, in ihrer Laufrichtung.
    pieces: HashMap<Id<Edge>, Vec<HalfEdge>>,
    /// Ecken, die auf einer Ecke des Gewindes liegen, und diese Ecke.
    merged: HashMap<Id<Vertex>, Id<Vertex>>,
}

impl Swap<'_> {
    /// Der Umriss des Gewindes tritt an die Stelle des Kreises in der Stirnfläche.
    fn outline_plane(&mut self, face: Id<Face>, at: usize, rim: &Rim, outline: [HalfEdge; 4]) {
        let face = &mut self.work.faces[face];
        let lp = if at == 0 {
            &mut face.outer
        } else {
            &mut face.inner[at - 1]
        };
        let arc = rim.arcs[0].edge;
        let counterclockwise = lp.half_edges.contains(&arc);
        let outline = Loop {
            half_edges: outline.to_vec(),
        };
        *lp = if counterclockwise {
            outline
        } else {
            outline.reversed()
        };
    }

    /// Schließt die Nut am unteren (`0`) oder oberen Ende (`1`) in der Höhe `z` mit einer ebenen
    /// Fläche. Am Rand der Wand (`at_rim`) zerfällt deren Kreis, sonst bleibt bis dorthin ein
    /// glatter Rest.
    fn close_groove(&mut self, end: usize, z: f64, at_rim: bool, outline: [HalfEdge; 4]) {
        let wall = self.wall;
        let rim = &wall.rims[end];
        // Die Spitze ist außen der große, innen der kleine Bogen.
        let crest = outline[if wall.inward { 2 } else { 0 }].edge;
        let marks: Vec<(f64, Id<Vertex>)> = if at_rim {
            rim.arcs.iter().map(|a| (a.angle, a.start)).collect()
        } else {
            // Die Naht des Rests steht über der ersten Ecke der Wand.
            let angle = rim.arcs[0].angle;
            let (x, y) = (wall.radius * angle.cos(), wall.radius * angle.sin());
            let vertex = self.work.add_vertex(wall.frame.point(x, y, z));
            vec![(angle, vertex)]
        };
        let (on_crest, over_groove) = self.split_circle(z, crest, &marks);
        let ring: Vec<&Piece> = on_crest.iter().chain(&over_groove).collect();
        let edges = |pieces: &[Piece]| -> Vec<HalfEdge> { pieces.iter().map(|p| p.edge).collect() };
        self.pieces.insert(crest, edges(&on_crest));
        if at_rim {
            for arc in &rim.arcs {
                let along = self.between(&ring, arc.start, arc.end);
                let along = Loop { half_edges: along };
                let along = if arc.edge.forward {
                    along
                } else {
                    along.reversed()
                };
                self.pieces.insert(arc.edge.edge, along.half_edges);
            }
        } else {
            let from = marks[0].1;
            let circle = self.between(&ring, from, from);
            self.add_rest(end, z, circle, from);
        }

        let groove = Loop {
            half_edges: edges(&over_groove),
        };
        let [big, down, small, up] = outline;
        // Gegen den Uhrzeigersinn um die Nut.
        let around = if wall.inward {
            let mut around = vec![big, down];
            around.extend(groove.reversed().half_edges);
            around.push(up);
            Loop { half_edges: around }
        } else {
            let mut around = groove.half_edges;
            around.extend(
                Loop {
                    half_edges: vec![down, small, up],
                }
                .reversed()
                .half_edges,
            );
            Loop { half_edges: around }
        };
        let faces_up = end == 0;
        let cap = self.work.add_face(Face {
            surface: Surface::Plane {
                frame: raised(&wall.frame, z),
            },
            same_sense: faces_up,
            outer: if faces_up { around } else { around.reversed() },
            inner: Vec::new(),
            patch: None,
            tag: tag(END_ROLE),
        });
        self.added.push(cap);
    }

    /// Teilt den Kreis der Wand in der Höhe `z` an den Ecken des Spitzenbogens `crest` und an den
    /// Marken (Winkel, Ecke). Ergebnis: Stücke am Spitzenbogen und über der Nut, je gegen den
    /// Uhrzeigersinn.
    fn split_circle(
        &mut self,
        z: f64,
        crest: Id<Edge>,
        marks: &[(f64, Id<Vertex>)],
    ) -> (Vec<Piece>, Vec<Piece>) {
        let arc = self.work.edges[crest].clone();
        let (from, width) = (arc.t0, arc.t1 - arc.t0);
        let slack = self.tol.linear / self.wall.radius;
        let mut points = vec![(0.0, arc.start), (width, arc.end)];
        for &(angle, vertex) in marks {
            let offset = (angle - from).rem_euclid(TAU);
            let near = |x: f64| (offset - x).abs() <= slack;
            if near(0.0) || near(TAU) {
                self.merged.insert(vertex, arc.start);
            } else if near(width) {
                self.merged.insert(vertex, arc.end);
            } else {
                points.push((offset, vertex));
            }
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.push((TAU, arc.start));
        let circle = Curve::Circle {
            frame: raised(&self.wall.frame, z),
            radius: self.wall.radius,
        };
        let mut parts = (Vec::new(), Vec::new());
        for pair in points.windows(2) {
            let [(a, start), (b, end)] = [pair[0], pair[1]];
            let edge = self
                .work
                .add_edge(circle.clone(), from + a, from + b, start, end);
            let part = if a < width {
                &mut parts.0
            } else {
                &mut parts.1
            };
            part.push(Piece {
                start,
                end,
                edge: HalfEdge {
                    edge,
                    forward: true,
                },
            });
        }
        parts
    }

    /// Stücke des Rings von Ecke `from` bis Ecke `to`, bei gleichen Ecken ringsum.
    fn between(&self, ring: &[&Piece], from: Id<Vertex>, to: Id<Vertex>) -> Vec<HalfEdge> {
        let kept = |v: Id<Vertex>| self.merged.get(&v).copied().unwrap_or(v);
        let (from, to) = (kept(from), kept(to));
        let first = ring.iter().position(|p| p.start == from).unwrap_or(0);
        let mut edges = Vec::new();
        for i in 0..ring.len() {
            let piece = ring[(first + i) % ring.len()];
            edges.push(piece.edge);
            if piece.end == to {
                break;
            }
        }
        edges
    }

    /// Glatter Rest der Wand zwischen ihrem Ende und dem Kreis in der Höhe `z`, der in `from`
    /// beginnt.
    fn add_rest(&mut self, end: usize, z: f64, circle: Vec<HalfEdge>, from: Id<Vertex>) {
        let wall = self.wall;
        let rim = &wall.rims[end];
        let old: Vec<HalfEdge> = rim.arcs.iter().map(|a| a.edge).collect();
        let corner = rim.arcs[0].start;
        let from = self.merged.get(&from).copied().unwrap_or(from);
        let ((lower, z0, bottom), (upper, z1, top)) = if end == 0 {
            ((corner, rim.z, old), (from, z, circle))
        } else {
            ((from, z, circle), (corner, rim.z, old))
        };
        let seam = Curve::Line {
            origin: self.work.vertices[lower].point,
            dir: wall.frame.z,
        };
        let seam = self.work.add_edge(seam, 0.0, z1 - z0, lower, upper);
        let mut half_edges = bottom;
        half_edges.push(HalfEdge {
            edge: seam,
            forward: true,
        });
        half_edges.extend(Loop { half_edges: top }.reversed().half_edges);
        half_edges.push(HalfEdge {
            edge: seam,
            forward: false,
        });
        let outer = Loop { half_edges };
        let angle = rim.arcs[0].angle;
        let rest = self.work.add_face(Face {
            surface: Surface::Cylinder {
                frame: wall.frame,
                radius: wall.radius,
            },
            same_sense: !wall.inward,
            outer: if wall.inward { outer.reversed() } else { outer },
            inner: Vec::new(),
            patch: Some(UvRect {
                u0: angle,
                u1: angle + TAU,
                v0: z0,
                v1: z1,
            }),
            tag: wall.tag.clone(),
        });
        self.added.push(rest);
    }

    /// Der fertige Körper ohne die Wand und ohne unbenutzte Kanten und Ecken.
    fn finish(self, wall: Id<Face>) -> Solid {
        let Swap {
            work,
            added,
            pieces,
            merged,
            ..
        } = self;
        let mut out = Transfer {
            from: &work,
            merged: &merged,
            to: Solid::new(),
            edges: HashMap::new(),
            vertices: HashMap::new(),
        };
        let mut faces = HashMap::new();
        for (id, face) in work.faces.iter().filter(|(id, _)| *id != wall) {
            let mut copy = |lp: &Loop| Loop {
                half_edges: lp
                    .half_edges
                    .iter()
                    .flat_map(|he| replaced(*he, &pieces))
                    .map(|he| HalfEdge {
                        edge: out.edge(he.edge),
                        ..he
                    })
                    .collect(),
            };
            let face = Face {
                outer: copy(&face.outer),
                inner: face.inner.iter().map(copy).collect(),
                ..face.clone()
            };
            faces.insert(id, out.to.add_face(face));
        }
        let shells = work.shells.iter().map(|shell| {
            let mut ids = shell.faces.clone();
            if ids.contains(&wall) {
                ids.retain(|id| *id != wall);
                ids.extend(&added);
            }
            Shell {
                faces: ids.iter().map(|id| faces[id]).collect(),
            }
        });
        out.to.shells = shells.collect();
        out.to
    }
}

/// Die Halbkante oder die Stücke, in die ihre Kante zerfällt.
fn replaced(he: HalfEdge, pieces: &HashMap<Id<Edge>, Vec<HalfEdge>>) -> Vec<HalfEdge> {
    let Some(parts) = pieces.get(&he.edge) else {
        return vec![he];
    };
    let parts = Loop {
        half_edges: parts.clone(),
    };
    if he.forward {
        parts.half_edges
    } else {
        parts.reversed().half_edges
    }
}

/// Überträgt benutzte Kanten und Ecken in einen neuen Körper.
struct Transfer<'a> {
    from: &'a Solid,
    merged: &'a HashMap<Id<Vertex>, Id<Vertex>>,
    to: Solid,
    edges: HashMap<Id<Edge>, Id<Edge>>,
    vertices: HashMap<Id<Vertex>, Id<Vertex>>,
}

impl Transfer<'_> {
    fn edge(&mut self, id: Id<Edge>) -> Id<Edge> {
        if let Some(new) = self.edges.get(&id) {
            return *new;
        }
        let e = self.from.edges[id].clone();
        let (start, end) = (self.vertex(e.start), self.vertex(e.end));
        let new = self.to.add_edge(e.curve, e.t0, e.t1, start, end);
        self.edges.insert(id, new);
        new
    }

    fn vertex(&mut self, id: Id<Vertex>) -> Id<Vertex> {
        let id = self.merged.get(&id).copied().unwrap_or(id);
        let point = self.from.vertices[id].point;
        *self
            .vertices
            .entry(id)
            .or_insert_with(|| self.to.vertices.push(Vertex { point }))
    }
}
