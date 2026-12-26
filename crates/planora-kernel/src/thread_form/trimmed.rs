//! Gewinde an einer Wand mit Querlöchern, Nuten oder Abflachungen: Die Gänge werden an den
//! Aussparungen durchgeschnitten.
//!
//! Läge die Spitze des Gewindekörpers beim Schnitt auf der Wand, berührten sich beide Flächen nur.
//! Die Wand rückt deshalb vorher ein Stück vom Material weg, die Aussparungen wachsen mit. Danach
//! schneidet der Gewindekörper Spitze, Flanken und Grund in einem Zug.
//!
//! 1. Das Stück mit der Wand vom übrigen Körper trennen, sodass die Wand an beiden Enden an einer
//!    freien Ebene aufhört. Fasen, Köpfe und Bohrgründe liegen dann im übrigen Körper und bleiben,
//!    wie sie sind.
//! 2. Die Wand wegrücken und mit dem Gewindekörper schneiden. Er umfasst auch die glatten Reste und
//!    steht an beiden Enden über, damit keine Ebene am Rand seiner Freiformflächen liegt.
//! 3. Beide Stücke wieder vereinigen. Sie berühren sich nur in Ebenen, innen dazu auf einem
//!    Zylinder neben dem Ende.
//!
//! Alle Flächen tragen dabei vorläufige Marken; am Ende bekommt jede ihre eigene zurück.

use super::build::{CREST_ROLE, END_ROLE, check_length, raised, tag};
use super::insert::SmoothWall;
use super::room::{LazyFace, Room};
use super::{ThreadCut, ThreadForm, ThreadFormError};
use crate::boolean::sew::{merge_collinear_at, without_unused};
use crate::boolean::{
    BoolOp, BooleanError, Location, boolean_cancellable, solid_contains, solid_faces,
};
use crate::bounds::exact_bounds;
use crate::extrude::extrude;
use crate::face_merge::{merge_same_faces, merge_same_faces_where};
use crate::face_ops::{FaceChange, FaceEdit, FaceOpError, edit_faces};
use crate::geometry::{Curve, Surface};
use crate::ids::{Arena, Id};
use crate::lumps::gather_lumps;
use crate::profile::{Profile, ProfileLoop};
use crate::topology::{Edge, Face, FaceTag, Solid, Vertex, edge_uses};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// So weit (Anteil des Radius) rückt die Wand vom Material weg. Scheitert der Schnitt, etwa weil sich
/// zwei Aussparungen dort ungünstig treffen, folgen die weiteren Werte.
const RAISES: [f64; 3] = [0.05, 0.02, 0.08];
/// So weit (in Steigungen) steht der Gewindekörper über die Enden des Gewindes hinaus.
const OVERRUN: f64 = 0.3;
/// Außenrand des abgetrennten Stücks neben einer Lochwand, ab dem Grund in Gewindetiefen.
const SLEEVE: f64 = 0.3;
/// Drehung der Naht des Trennzylinders. Krumm, damit sie nicht auf einer Aussparung liegt.
const SEAM_ANGLE: f64 = 0.7137;

/// Vorläufige Marken: Fläche des Körpers mit ihrer Nummer, und Schnittfläche beim Trennen.
const OWN: u64 = u64::MAX;
const CUT: u64 = u64::MAX - 1;

/// Gewinde an der Wand, zu der `face` gehört; sonst wie [`insert_thread`](super::insert_thread).
pub(super) fn insert_trimmed(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let fits =
        (wall.radius - cut.form.crest).abs() <= tol.linear && wall.inward == cut.form.is_internal();
    if !fits {
        return Err(ThreadFormError::Wall);
    }
    let (span, reaches) = cut.on_wall([wall.low, wall.high], tol)?;
    let form = ThreadForm {
        crest: wall.radius,
        ..cut.form
    };
    check_length(&form, span)?;
    let never = AtomicBool::new(false);
    Trimmer {
        wall: &wall,
        form,
        span,
        reaches,
        tol,
        cancel: cancel.unwrap_or(&never),
    }
    .run()
}

fn trim(reason: impl ToString) -> ThreadFormError {
    ThreadFormError::Trim(reason.to_string())
}

/// Ein Abbruch bleibt ein Abbruch.
fn from_boolean(e: BooleanError) -> ThreadFormError {
    match e {
        BooleanError::Cancelled => ThreadFormError::Cancelled,
        e => trim(e),
    }
}

fn from_face_op(e: FaceOpError) -> ThreadFormError {
    match e {
        FaceOpError::Cancelled => ThreadFormError::Cancelled,
        e => trim(e),
    }
}

/// Alle Stücke einer Zylinderwand.
struct CutWall<'a> {
    solid: &'a Solid,
    frame: Frame,
    radius: f64,
    /// Lochwand: Die Normale zeigt zur Achse.
    inward: bool,
    pieces: Vec<Id<Face>>,
    low: f64,
    high: f64,
}

impl<'a> CutWall<'a> {
    fn new(solid: &'a Solid, id: Id<Face>, tol: &Tolerance) -> Option<CutWall<'a>> {
        let face = solid.faces.get(id)?;
        let Surface::Cylinder { frame, radius } = face.surface else {
            return None;
        };
        let on_wall = |f: &Face| {
            let Surface::Cylinder {
                frame: other,
                radius: r,
            } = &f.surface
            else {
                return false;
            };
            // Rechts- und linkshändige Rahmen gibt es nicht, `same_sense` sagt also die Seite.
            f.same_sense == face.same_sense
                && (r - radius).abs() <= tol.linear
                && other.z.cross(frame.z).length() * radius <= tol.linear
                && frame.to_local(other.origin).truncate().length() <= tol.linear
        };
        let mut others: Vec<(Id<Face>, [f64; 2])> = solid
            .faces
            .iter()
            .filter(|(other, f)| *other != id && on_wall(f))
            .map(|(other, f)| (other, face_heights(solid, f, &frame)))
            .collect();
        let mut pieces = vec![id];
        let [mut low, mut high] = face_heights(solid, face, &frame);
        while let Some(i) = others
            .iter()
            .position(|(_, [a, b])| a.max(low) + tol.linear < b.min(high))
        {
            let (piece, [a, b]) = others.swap_remove(i);
            pieces.push(piece);
            (low, high) = (low.min(a), high.max(b));
        }
        (low + tol.linear < high).then_some(CutWall {
            solid,
            frame,
            radius,
            inward: !face.same_sense,
            pieces,
            low,
            high,
        })
    }

    /// Was das Gewinde von `span[0]` bis `span[1]` treffen darf.
    fn surroundings(
        &'a self,
        form: &ThreadForm,
        span: [f64; 2],
        tol: &'a Tolerance,
    ) -> Surroundings<'a> {
        let mut allowed: HashSet<Id<Face>> = self.pieces.iter().copied().collect();
        let mut rim = Vec::new();
        for ((_, edge), uses) in self.solid.edges.iter().zip(edge_uses(self.solid)) {
            let (own, foreign): (Vec<_>, Vec<_>) = uses
                .iter()
                .map(|u| u.0)
                .partition(|f| self.pieces.contains(f));
            if edge.is_point() || own.is_empty() || foreign.is_empty() {
                continue;
            }
            // Alles außer den Kreisbögen an den beiden Enden ist der Rand einer Aussparung.
            let [a, b] = edge_heights(edge, &self.frame);
            let level = |z: f64| (a - z).abs() <= tol.linear && (b - z).abs() <= tol.linear;
            if !level(self.low) && !level(self.high) {
                allowed.extend(foreign);
                rim.extend(points(edge, SAMPLES));
            }
        }
        // Ebenen quer zur Achse an den Enden des Gewindes.
        let is_end = |f: &Face| {
            let Surface::Plane { frame } = &f.surface else {
                return false;
            };
            let z = self.frame.to_local(frame.origin).z;
            frame.z.cross(self.frame.z).length() * self.radius <= tol.linear
                && span.iter().any(|s| (s - z).abs() <= tol.linear)
        };
        let ends = self.solid.faces.iter().filter(|(_, f)| is_end(f));
        allowed.extend(ends.map(|(id, _)| id));
        Surroundings {
            wall: self,
            allowed,
            rim,
            pieces: self
                .pieces
                .iter()
                .map(|p| LazyFace::new(self.solid, *p))
                .collect(),
            reach: 2.0 * (form.crest - form.root).abs(),
            tol,
        }
    }
}

/// Umgebung der Wand: wo die Nut auf andere Flächen treffen darf.
struct Surroundings<'a> {
    wall: &'a CutWall<'a>,
    /// Die Wand, die Flächen der Aussparungen an ihrem Rand und die Ebenen an den Enden.
    allowed: HashSet<Id<Face>>,
    /// Punkte auf den Rändern der Aussparungen.
    rim: Vec<DVec3>,
    pieces: Vec<LazyFace<'a>>,
    /// So weit kann eine schräge Aussparung unter die Wand reichen.
    reach: f64,
    tol: &'a Tolerance,
}

impl Surroundings<'_> {
    fn may_touch(&self, face: Id<Face>) -> bool {
        self.allowed.contains(&face)
    }

    /// Liegt über dem Punkt die Wand, und zwar abseits der Aussparungen? Dann dürfte die Nut ihn
    /// nicht erreichen. Punkte auf der Wand selbst zählen nicht.
    fn behind_wall(&self, p: DVec3) -> bool {
        let wall = self.wall;
        let local = wall.frame.to_local(p);
        let r = local.truncate().length();
        let scale = wall.radius / r;
        let above = wall.frame.point(local.x * scale, local.y * scale, local.z);
        (r - wall.radius).abs() > 10.0 * self.tol.linear
            && self.pieces.iter().any(|f| f.covers(above, self.tol))
            && !self.rim.iter().any(|q| q.distance(p) <= self.reach)
    }
}

/// Stützpunkte einer Kante bei der Suche nach Höhen und Abständen.
const SAMPLES: u32 = 64;

/// `n + 1` Punkte der Kante, beide Enden eingeschlossen.
fn points(e: &Edge, n: u32) -> Vec<DVec3> {
    (0..=n)
        .map(|i| e.t0 + (e.t1 - e.t0) * f64::from(i) / f64::from(n))
        .map(|t| e.curve.point(t))
        .collect()
}

/// Kleinste und größte Höhe der Kante in `frame`.
fn edge_heights(e: &Edge, frame: &Frame) -> [f64; 2] {
    let height = |t: f64| frame.to_local(e.curve.point(t)).z;
    let at = |i: u32| e.t0 + (e.t1 - e.t0) * f64::from(i) / f64::from(SAMPLES);
    if matches!(e.curve, Curve::Line { .. }) {
        let (a, b) = (height(e.t0), height(e.t1));
        return [a.min(b), a.max(b)];
    }
    // `sign` 1: kleinster Wert, -1: größter. Neben dem besten Stützpunkt genau eingrenzen.
    let lowest = |sign: f64| {
        let value = |t: f64| sign * height(t);
        let best = (0..=SAMPLES)
            .min_by(|a, b| value(at(*a)).total_cmp(&value(at(*b))))
            .unwrap_or(0);
        let (mut a, mut b) = (at(best.saturating_sub(1)), at((best + 1).min(SAMPLES)));
        for _ in 0..60 {
            let (p, q) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if value(p) <= value(q) { b = q } else { a = p }
        }
        sign * value(at(best)).min(value(0.5 * (a + b)))
    };
    [lowest(1.0), lowest(-1.0)]
}

fn face_heights(solid: &Solid, face: &Face, frame: &Frame) -> [f64; 2] {
    std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|lp| &lp.half_edges)
        .map(|he| edge_heights(&solid.edges[he.edge], frame))
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| {
            [a.min(c), b.max(d)]
        })
}

/// Der Körper in zwei Stücken.
struct Parts {
    /// Das Stück mit der Wand. Sie endet hier an freien Ebenen.
    work: Solid,
    rest: Option<Solid>,
}

struct Trimmer<'a> {
    wall: &'a CutWall<'a>,
    form: ThreadForm,
    /// Anfang und Ende des Gewindes im Rahmen der Wand.
    span: [f64; 2],
    /// Reicht das Gewinde bis an dieses Ende der Wand?
    reaches: [bool; 2],
    tol: &'a Tolerance,
    cancel: &'a AtomicBool,
}

impl Trimmer<'_> {
    fn run(&self) -> Result<Solid, ThreadFormError> {
        self.check_cancel()?;
        let around = self.wall.surroundings(&self.form, self.span, self.tol);
        self.check_room(&around)?;
        let tool = self.tool()?;
        let mut first = None;
        for raise in RAISES {
            match self.cut(&tool, raise, &around) {
                Err(ThreadFormError::Trim(reason)) => first = first.or(Some(reason)),
                done => return done,
            }
        }
        Err(ThreadFormError::Trim(first.unwrap_or_default()))
    }

    fn cut(
        &self,
        tool: &Solid,
        raise: f64,
        around: &Surroundings<'_>,
    ) -> Result<Solid, ThreadFormError> {
        let Parts { work, rest } = self.separate(raise)?;
        let work = self.raise(&work, raise)?;
        let op = if self.wall.inward {
            BoolOp::Difference
        } else {
            BoolOp::Intersection
        };
        let mut result = self.boolean(&work, tool, op)?;
        if let Some(rest) = rest {
            result = rejoined(self.boolean(&result, &rest, BoolOp::Union)?, self.tol);
        }
        result = self.without_split_edges(result);
        self.check_edges(&result, around)?;
        self.restore_tags(&mut result)?;
        self.check_cancel()?;
        validate_with(&result, self.tol).map_err(trim)?;
        Ok(result)
    }

    /// Fügt gerade Kanten wieder zusammen, die erst das Trennen geteilt hat.
    fn without_split_edges(&self, mut solid: Solid) -> Solid {
        let before: Vec<DVec3> = self
            .wall
            .solid
            .vertices
            .iter()
            .map(|(_, v)| v.point)
            .collect();
        let new: Vec<Id<Vertex>> = solid
            .vertices
            .iter()
            .filter(|(_, v)| before.iter().all(|p| p.distance(v.point) > self.tol.linear))
            .map(|(id, _)| id)
            .collect();
        for v in new {
            merge_collinear_at(&mut solid, v);
        }
        without_unused(&solid)
    }

    fn check_cancel(&self) -> Result<(), ThreadFormError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(ThreadFormError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn boolean(&self, a: &Solid, b: &Solid, op: BoolOp) -> Result<Solid, ThreadFormError> {
        boolean_cancellable(a, b, op, self.tol, self.cancel).map_err(from_boolean)
    }

    /// Gewindekörper mit der ganzen Wand, innen sein Kern: neben dem Gewinde glatt, an beiden Enden
    /// der Wand übersteht er.
    fn tool(&self) -> Result<Solid, ThreadFormError> {
        let wall = self.wall;
        let over = OVERRUN * self.form.pitch;
        let (low, high) = (wall.low - over, wall.high + over);
        let outer = 2.0 * self.form.root;
        let mut host = self.cylinder(wall.radius, low, high, 0.0)?;
        if wall.inward {
            // Hülse, weit genug für die Nut.
            let block = self.cylinder(outer, low, high, 0.0)?;
            let bore = self.cylinder(wall.radius, low - over, high + over, 0.0)?;
            host = self.boolean(&block, &bore, BoolOp::Difference)?;
        }
        let is_wall = |f: &Face| {
            matches!(f.surface, Surface::Cylinder { radius, .. }
                if (radius - wall.radius).abs() <= self.tol.linear)
        };
        let id = host
            .faces
            .iter()
            .find(|(_, f)| is_wall(f))
            .map(|(id, _)| id);
        let id = id.ok_or(ThreadFormError::Wall)?;
        host.faces[id].tag = tag(CREST_ROLE);
        let smooth = SmoothWall::new(&host, id, self.tol).ok_or(ThreadFormError::Wall)?;
        // Der Rahmen der Hülle ist längs der Achse verschoben.
        let shift = smooth.frame.to_local(wall.frame.origin).z;
        let [z0, z1] = self.span;
        let ends = [
            if self.reaches[0] { low } else { z0 },
            if self.reaches[1] { high } else { z1 },
        ];
        let threaded = smooth.insert(
            &host,
            id,
            &self.form,
            (ends.map(|z| z + shift), self.reaches),
            wall.low + shift,
            self.tol,
        )?;
        Ok(if wall.inward {
            core(&threaded, outer, self.tol)
        } else {
            threaded
        })
    }

    fn separate(&self, raise: f64) -> Result<Parts, ThreadFormError> {
        let mut marked = self.wall.solid.clone();
        mark(&mut marked, |i, _| Some(provisional(OWN, i)));
        raise_cones(&mut marked);
        let [z0, z1] = [self.wall.low, self.wall.high];
        let depth = (self.form.crest - self.form.root).abs();
        let sleeve = self.form.root + SLEEVE * depth;
        // `edit_faces` nimmt nur Körper ohne solche Flächen, auch wenn sie weit weg liegen.
        let special = |f: &Face| matches!(f.surface, Surface::Nurbs(_)) || f.surface.is_elliptic();
        let special = marked.faces.iter().any(|(_, f)| special(f))
            // Geteilte Flächen führte es zusammen, auch weit weg.
            || merge_same_faces(&marked, self.tol).is_some();
        if !self.wall.inward || special {
            // Nur der Schaft oder die Hülse um das Loch.
            let radius = if self.wall.inward {
                sleeve
            } else {
                (1.0 + raise) * self.wall.radius
            };
            let region = self.cylinder(radius, z0, z1, SEAM_ANGLE)?;
            let work = self.part(&marked, &region, BoolOp::Intersection)?;
            return Ok(Parts {
                work: work.ok_or(ThreadFormError::Wall)?,
                rest: self.part(&marked, &region, BoolOp::Difference)?,
            });
        }
        // Lochwand: Nur was an einem nicht freien Ende neben dem Loch liegt, kommt weg.
        let bounds = exact_bounds(self.wall.solid, &[], self.tol).ok_or(ThreadFormError::Wall)?;
        let far = (bounds.max - bounds.min).length() + 1.0;
        let mut columns = Vec::new();
        for (end, a, b) in [(0, z0 - far, z0), (1, z1, z1 + far)] {
            if !self.is_free(end)? {
                columns.push(self.cylinder(sleeve, a, b, SEAM_ANGLE)?);
            }
        }
        if columns.is_empty() {
            return Ok(Parts {
                work: marked,
                rest: None,
            });
        }
        let region = gather_lumps(&columns);
        let work = self.part(&marked, &region, BoolOp::Difference)?;
        Ok(Parts {
            work: work.ok_or(ThreadFormError::Wall)?,
            rest: self.part(&marked, &region, BoolOp::Intersection)?,
        })
    }

    /// Ein Teil des Körpers; `None`, wenn nichts übrig bleibt.
    fn part(
        &self,
        solid: &Solid,
        region: &Solid,
        op: BoolOp,
    ) -> Result<Option<Solid>, ThreadFormError> {
        match boolean_cancellable(solid, region, op, self.tol, self.cancel) {
            Err(BooleanError::EmptyResult) => Ok(None),
            part => Ok(Some(self.adopt(part.map_err(from_boolean)?))),
        }
    }

    /// Setzt eine Schnittebene eine ebene Fläche des Körpers fort, wird sie ein Teil von ihr. Grenzt
    /// sie an mehrere solche Flächen, bleibt deren Teilung stehen und die Schnittebene eine eigene
    /// Fläche.
    fn adopt(&self, mut part: Solid) -> Solid {
        let mut partners: HashMap<Id<Face>, Vec<Id<Face>>> = HashMap::new();
        for uses in edge_uses(&part) {
            let [a, b] = uses[..] else { continue };
            for (cut, own) in [(a.0, b.0), (b.0, a.0)] {
                let coplanar = origin(&part, cut) == Some(CUT)
                    && origin(&part, own) == Some(OWN)
                    && same_plane(&part.faces[cut], &part.faces[own], self.tol);
                if coplanar {
                    partners.entry(cut).or_default().push(own);
                }
            }
        }
        for (cut, own) in partners {
            let like = &part.faces[own[0]];
            if own.iter().any(|f| part.faces[*f].tag != like.tag) {
                continue;
            }
            // Zusammengeführt wird nur bei gleichem Rahmen.
            let (surface, same_sense, tag) =
                (like.surface.clone(), like.same_sense, like.tag.clone());
            let face = &mut part.faces[cut];
            (face.surface, face.same_sense, face.tag) = (surface, same_sense, tag);
        }
        rejoined(part, self.tol)
    }

    /// Zylinder um die Achse der Wand, seine Naht beim Winkel `seam`.
    fn cylinder(&self, radius: f64, z0: f64, z1: f64, seam: f64) -> Result<Solid, ThreadFormError> {
        let frame = raised(&self.wall.frame, z0);
        let (sin, cos) = seam.sin_cos();
        let turned = Frame {
            x: frame.x * cos + frame.y * sin,
            y: frame.y * cos - frame.x * sin,
            ..frame
        };
        let profile = Profile {
            outer: ProfileLoop::circle(DVec2::ZERO, radius),
            holes: Vec::new(),
        };
        let mut cylinder = extrude(&profile, &turned, z1 - z0, self.tol).map_err(trim)?;
        mark(&mut cylinder, |_, _| Some(provisional(CUT, 0)));
        Ok(cylinder)
    }

    /// Endet die Wand hier, und liegt neben ihr weit genug nichts, wo der Gewindekörper übersteht?
    fn is_free(&self, end: usize) -> Result<bool, ThreadFormError> {
        let pitch = self.form.pitch;
        let (near, far) = (0.02 * pitch, 1.2 * OVERRUN * pitch);
        let span = if end == 0 {
            [self.wall.low - far, self.wall.low - near]
        } else {
            [self.wall.high + near, self.wall.high + far]
        };
        match self.room(span).check() {
            Err(ThreadFormError::Neighbour) => return Ok(false),
            checked => checked?,
        }
        // Keine Fläche reicht in den Ring: Er liegt ganz im Material oder ganz außerhalb.
        let r = 0.5 * (self.form.crest + self.form.root);
        let probe = self.wall.frame.point(r, 0.0, 0.5 * (span[0] + span[1]));
        let faces = solid_faces(self.wall.solid);
        let place = solid_contains(&faces, probe, self.tol).map_err(from_boolean)?;
        Ok(place == Location::Outside)
    }

    /// Rückt die Wand vom Material weg.
    fn raise(&self, work: &Solid, raise: f64) -> Result<Solid, ThreadFormError> {
        let faces: Vec<Id<Face>> = work
            .faces
            .iter()
            .filter(|(_, f)| self.is_wall(f))
            .map(|(id, _)| id)
            .collect();
        if faces.is_empty() {
            return Err(ThreadFormError::Wall);
        }
        let edit = FaceEdit {
            faces,
            change: FaceChange::Offset(raise * self.wall.radius),
        };
        let lumps = edit_faces(work, &edit, self.tol, Some(self.cancel)).map_err(from_face_op)?;
        let surfaces = |s: &Solid| -> HashMap<usize, HashSet<String>> {
            let mut all: HashMap<usize, HashSet<String>> = HashMap::new();
            for (_, f) in s.faces.iter().filter(|(_, f)| !self.is_wall(f)) {
                if let Some(i) = own_index(f) {
                    all.entry(i).or_default().insert(format!("{:?}", f.surface));
                }
            }
            all
        };
        let before = surfaces(work);
        let mut left: HashSet<usize> = HashSet::new();
        for (i, now) in lumps.iter().flat_map(surfaces) {
            // Eine Rundung zur Wand hin wandert mit; danach fehlte sie am Gewinde.
            if !before.get(&i).is_some_and(|b| now.is_subset(b)) {
                return Err(trim(tr!("kernel-thread-cutout-rounded")));
            }
            left.insert(i);
        }
        // Geteilte ebene Flächen führt `edit_faces` zusammen; ihre Marken gingen verloren.
        if left.len() < before.len() {
            return Err(trim(tr!("kernel-thread-cutout-split")));
        }
        Ok(gather_lumps(&lumps))
    }

    /// Stück der Wand, auch weggerückt?
    fn is_wall(&self, f: &Face) -> bool {
        own_index(f).is_some_and(|i| self.wall.pieces.iter().any(|p| p.index() == i))
    }

    /// Trifft die Nut eine andere Fläche, die ganz um die Achse läuft? Das fiele nach dem Schnitt
    /// auch auf, aber solche Schnitte scheitern oft vorher.
    fn check_room(&self, around: &Surroundings<'_>) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        let room = self.room(self.span);
        for (id, _) in wall
            .solid
            .faces
            .iter()
            .filter(|(id, _)| !around.may_touch(*id))
        {
            let points = room.coaxial_points(id);
            if points.is_empty() {
                continue;
            }
            let face = LazyFace::new(wall.solid, id);
            let hit = (0..SAMPLES).any(|i| {
                let angle = TAU * f64::from(i) / f64::from(SAMPLES);
                points.iter().any(|p| {
                    let p = wall.frame.point(p.x * angle.cos(), p.x * angle.sin(), p.y);
                    face.covers(p, self.tol) && around.behind_wall(p)
                })
            });
            if hit {
                return Err(ThreadFormError::Neighbour);
            }
        }
        Ok(())
    }

    /// Dieselbe Frage am fertigen Körper, für alle Flächen.
    fn check_edges(
        &self,
        result: &Solid,
        around: &Surroundings<'_>,
    ) -> Result<(), ThreadFormError> {
        for ((_, edge), uses) in result.edges.iter().zip(edge_uses(result)) {
            let [a, b] = uses[..] else { continue };
            let other = match (own_index(&result.faces[a.0]), own_index(&result.faces[b.0])) {
                (Some(i), None) | (None, Some(i)) => Id::from_index(i),
                _ => continue,
            };
            if !around.may_touch(other)
                && points(edge, 4)[1..4].iter().any(|p| around.behind_wall(*p))
            {
                return Err(ThreadFormError::Neighbour);
            }
        }
        Ok(())
    }

    fn room(&self, span: [f64; 2]) -> Room<'_> {
        Room {
            solid: self.wall.solid,
            wall: self.wall.pieces[0],
            frame: &self.wall.frame,
            crest: self.form.crest,
            root: self.form.root,
            span,
            end_planes: Vec::new(),
            tol: self.tol,
            cancel: Some(self.cancel),
        }
    }

    fn restore_tags(&self, result: &mut Solid) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        let crest = wall.solid.faces[wall.pieces[0]].tag.clone();
        for id in result.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &mut result.faces[id];
            if let Some(i) = own_index(face) {
                // Von der weggerückten Wand darf nichts übrig sein.
                if self.is_wall(face) {
                    return Err(trim(tr!("kernel-thread-cutout-leftover")));
                }
                face.tag = wall.solid.faces[Id::from_index(i)].tag.clone();
                continue;
            }
            let plane = matches!(face.surface, Surface::Plane { .. });
            match face.tag.as_ref() {
                Some(t) if t.origin == CUT && plane => face.tag = tag(END_ROLE),
                Some(t) if t.role == CREST_ROLE => face.tag = crest.clone(),
                Some(t) if t.origin != CUT => {}
                _ => return Err(trim(tr!("kernel-thread-cutout-leftover"))),
            }
        }
        Ok(())
    }
}

/// Der Kern im Loch einer Hülse, deren Außenwand den Radius `outer` hat.
fn core(sleeve: &Solid, outer: f64, tol: &Tolerance) -> Solid {
    let mut out = Solid {
        faces: Arena::new(),
        ..sleeve.clone()
    };
    let around = |f: &Face| {
        matches!(f.surface, Surface::Cylinder { radius, .. }
            if (radius - outer).abs() <= tol.linear)
    };
    for (_, face) in sleeve.faces.iter().filter(|(_, f)| !around(f)) {
        let mut face = face.clone();
        if let [hole] = &face.inner[..] {
            // Stirn: Aus ihrem Loch wird die Fläche.
            face.outer = hole.reversed();
            face.inner.clear();
        } else {
            face.outer = face.outer.reversed();
            face.same_sense = !face.same_sense;
        }
        out.add_face(face);
    }
    out.seal();
    without_unused(&out)
}

fn provisional(origin: u64, index: usize) -> FaceTag {
    FaceTag {
        origin,
        role: index.to_string(),
    }
}

/// Gibt jeder Fläche die Marke `new(Nummer, bisherige Marke)`.
fn mark(solid: &mut Solid, new: impl Fn(usize, &Option<FaceTag>) -> Option<FaceTag>) {
    for id in solid.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let face = &mut solid.faces[id];
        face.tag = new(id.index(), &face.tag);
    }
}

/// Legt den Ursprung von Kegeln, der jenseits ihrer Spitze liegt, auf die Fläche. Der
/// Schnittrechner für Freiformflächen lehnt sie sonst ab.
fn raise_cones(solid: &mut Solid) {
    for id in solid.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let Face { surface, patch, .. } = &mut solid.faces[id];
        let (
            Surface::Cone {
                frame,
                radius,
                slope,
            },
            Some(patch),
        ) = (surface, patch)
        else {
            continue;
        };
        if *radius < 0.0 {
            let v = 0.5 * (patch.v0 + patch.v1);
            frame.origin = frame.point(0.0, 0.0, v);
            *radius += *slope * v;
            patch.v0 -= v;
            patch.v1 -= v;
        }
    }
}

/// Fügt Flächen wieder zusammen, die erst das Trennen und Vereinigen geteilt hat.
fn rejoined(solid: Solid, tol: &Tolerance) -> Solid {
    let same = |a: Id<Face>, b: Id<Face>| {
        let (a, b) = (&solid.faces[a], &solid.faces[b]);
        own_index(a).is_some() && a.tag == b.tag
    };
    merge_same_faces_where(&solid, tol, None, &same).unwrap_or(solid)
}

fn origin(solid: &Solid, face: Id<Face>) -> Option<u64> {
    solid.faces[face].tag.as_ref().map(|t| t.origin)
}

/// Nummer der Fläche des Körpers, von der diese stammt.
fn own_index(face: &Face) -> Option<usize> {
    let tag = face.tag.as_ref().filter(|t| t.origin == OWN)?;
    tag.role.parse().ok()
}

/// Liegen beide Flächen in einer Ebene, das Material auf derselben Seite?
fn same_plane(a: &Face, b: &Face, tol: &Tolerance) -> bool {
    let (Surface::Plane { frame: fa }, Surface::Plane { frame: fb }) = (&a.surface, &b.surface)
    else {
        return false;
    };
    let side = |f: &Frame, same: bool| if same { f.z } else { -f.z };
    let (na, nb) = (side(fa, a.same_sense), side(fb, b.same_sense));
    na.dot(nb) > 1.0 - 1e-12 && (fb.origin - fa.origin).dot(na).abs() <= tol.linear
}
