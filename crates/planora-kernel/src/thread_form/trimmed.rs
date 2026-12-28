//! Gewinde an einer Wand mit Querlöchern, Nuten oder Abflachungen: Die Gänge werden an den
//! Aussparungen durchgeschnitten.
//!
//! Läge die Spitze des Gewindekörpers beim Schnitt auf der Wand, berührten sich beide Flächen nur.
//! Die Wand rückt deshalb vorher ein Stück vom Material weg, die Aussparungen wachsen mit. Danach
//! schneidet der Gewindekörper Spitze, Flanken und Grund in einem Zug. Steht die Wand schon weit
//! genug über der Spitze, entfällt das Wegrücken ([`insert_direct`]); nur so gehen gerundete Kanten
//! an der Wand.
//!
//! 1. Das Stück mit der Wand vom übrigen Körper trennen, sodass die Wand an beiden Enden an einer
//!    freien Ebene aufhört. Fasen, Köpfe und Bohrgründe liegen dann im übrigen Körper und bleiben,
//!    wie sie sind; ebenso der glatte Rest, wenn dort Material vorsteht.
//! 2. Die Wand wegrücken und mit dem Gewindekörper schneiden. Er umfasst auch die glatten Reste und
//!    steht an beiden Enden über, damit keine Ebene am Rand seiner Freiformflächen liegt. Im Loch
//!    ist er ein Ring: Ein Zapfen oder Stift darin bleibt stehen.
//! 3. Beide Stücke wieder vereinigen. Sie berühren sich nur in Ebenen, innen dazu auf einem
//!    Zylinder neben dem Ende.
//!
//! Material, das vor der Wand im Weg des Rings steht, ginge verloren. [`Trimmer::obstacles`] sucht
//! es vor dem Schnitt; im Bereich des Gewindes ist es ein Fehler.
//!
//! Alle Flächen tragen dabei vorläufige Marken; am Ende bekommt jede ihre eigene zurück.

use super::build::{CREST_ROLE, END_ROLE, check_length, raised, tag};
use super::direct::insert_direct;
use super::insert::SmoothWall;
use super::profile::MIN_SIZE;
use super::rejoin::rejoin;
use super::resize::offset_walls;
use super::room::{LazyFace, Room};
use super::{ThreadCut, ThreadForm, ThreadFormError};
use crate::boolean::sew::{merge_collinear_at, without_unused};
use crate::boolean::{
    BoolOp, BooleanError, Location, boolean_cancellable, solid_contains, solid_faces,
};
use crate::bounds::exact_bounds;
use crate::extrude::extrude;
use crate::face_merge::merge_same_faces;
use crate::face_ops::FaceOpError;
use crate::face_ops::detail::Details;
use crate::geometry::{Curve, Surface};
use crate::ids::{Arena, Id};
use crate::lumps::{gather_lumps, split_lumps};
use crate::profile::{Profile, ProfileLoop};
use crate::topology::{Edge, EdgeUse, Face, FaceTag, Solid, Vertex, edge_uses};
use crate::validate::validate_with;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// So weit (Anteil des Radius) rückt die Wand vom Material weg. Scheitert der Schnitt, etwa weil sich
/// zwei Aussparungen dort ungünstig treffen, folgen die weiteren Werte.
const RAISES: [f64; 3] = [0.05, 0.02, 0.08];
/// So weit (Anteil des Radius) reicht der Schnitt über die weggerückte Wand hinaus.
pub(super) const MARGIN: f64 = 0.01;
/// Ab diesem Abstand (Anteil des Radius) zwischen Wand und Spitze ist kein Wegrücken nötig.
const CLEAR_SURPLUS: f64 = 0.001;
/// Abstand zur Wand, ab dem Material davor gesucht wird. Was an der Wand selbst ansetzt, findet
/// [`CutWall::ledges`].
pub(super) const CLEARANCE: f64 = 2e-3;
/// Näher am Ende des Gewindes (mm) misslingt der Schnitt durch die Wand neben einem Vorsprung oft.
const TIGHT: f64 = 0.05;
/// So weit (in Steigungen) steht der Gewindekörper über die Enden des Gewindes hinaus.
const OVERRUN: f64 = 0.3;
/// So weit (Anteil der Gewindetiefe) neben Spitze und Grund sucht [`Trimmer::exit`] das Material der Nut.
const EXIT_GAP: f64 = 0.05;
/// Außenrand des abgetrennten Stücks neben einer Lochwand, ab dem Grund in Gewindetiefen.
const SLEEVE: f64 = 0.3;
/// Drehung der Naht des Trennzylinders. Krumm, damit sie nicht auf einer Aussparung liegt.
pub(super) const SEAM_ANGLE: f64 = 0.7137;

/// Bis zu diesem Überstand (in Steigungen) schneidet [`insert_direct`] eine Wand mit gerundeten Kanten.
/// Die Rundungen bleiben dabei auf dem alten Maß; bei großem Überstand verschwänden sie still.
/// Auf Nennmaß stehen die Gewinde der Bibliothek bis zu 0,103 Steigungen ab.
const MAX_ROUNDED_SURPLUS: f64 = 0.105;
/// Vorläufige Marken: Fläche des Körpers mit ihrer Nummer, Schnittfläche beim Trennen.
pub(super) const OWN: u64 = u64::MAX;
pub(super) const CUT: u64 = u64::MAX - 1;
/// Neue Spitze und glatter Rest, mit der Nummer des Wandstücks.
const CREST: u64 = u64::MAX - 2;

/// Gewinde an der Wand, zu der `face` gehört; sonst wie [`insert_thread`](super::insert_thread).
pub(super) fn insert_trimmed(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Solid, ThreadFormError> {
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let surplus = cut.form.surplus(wall.radius, wall.inward, tol)?;
    let on_size = surplus <= tol.linear;
    let (span, reaches) = cut.on_wall([wall.low, wall.high], tol)?;
    let form = ThreadForm {
        crest: if on_size { wall.radius } else { cut.form.crest },
        ..cut.form
    };
    check_length(&form, span)?;
    let never = AtomicBool::new(false);
    let trimmer = Trimmer {
        wall: &wall,
        form,
        span,
        reaches,
        range: [wall.low, wall.high],
        exits: [None; 2],
        anchor: wall.low,
        tol,
        cancel: cancel.unwrap_or(&never),
    };
    // Beim Wegrücken wie beim Aufmaß müssten solche Nachbarn mitwandern.
    let details = Details::find(solid, tol);
    let smooth = wall.smooth_sides(&details, tol);
    let in_thread = |[a, b]: &[f64; 2]| *a < span[1] - tol.linear && *b > span[0] + tol.linear;
    if smooth.iter().any(in_thread) {
        return Err(ThreadFormError::Smooth);
    }
    if on_size {
        return trimmer.run(&RAISES);
    }
    // Wie Fusion erst die Wand auf Maß bringen; was an ihr ansetzt, wandert mit.
    let sized = resized(solid, face, cut, tol, cancel)
        .and_then(|(sized, face, cut)| insert_trimmed(&sized, face, &cut, tol, cancel));
    // [`insert_direct`] ließe die glatten Nachbarn auf dem alten Maß stehen.
    let clear = surplus >= CLEAR_SURPLUS * wall.radius && smooth.is_empty();
    match sized {
        // Der Schnitt nimmt auch den Überstand weg.
        Err(ThreadFormError::Trim(reason)) if clear => {
            let is_far = surplus > MAX_ROUNDED_SURPLUS * cut.form.pitch;
            if is_far && wall.has_rounded_edge(&details, tol) {
                return Err(trim(tr!("kernel-thread-edge-too-far")));
            }
            match insert_direct(solid, face, cut, tol, trimmer.cancel) {
                // Ohne Text kommt der Weg für diesen Körper nicht in Frage; sonst ist es der Schnitt
                // selbst, an dem das Gewinde scheitert, und nicht das Versetzen davor.
                Err(ThreadFormError::Trim(why)) if why.is_empty() => {
                    Err(ThreadFormError::Trim(reason))
                }
                direct => direct,
            }
        }
        sized => sized,
    }
}

/// Bringt die Wand, zu der `face` gehört, auf den Radius der Spitze; Fasen wandern mit. Gibt auch das
/// Stück zurück, das aus `face` wurde, und das Gewinde, gezählt ab dem neuen unteren Ende.
///
/// An einem Kegel oder einer schrägen Fläche verschiebt sich dabei das Ende der Wand. Ein erreichtes
/// Ende bleibt erreicht, jedes andere behält seine Höhe im Körper.
pub(super) fn resized(
    solid: &Solid,
    face: Id<Face>,
    cut: &ThreadCut,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<(Solid, Id<Face>, ThreadCut), ThreadFormError> {
    let crest = cut.form.crest;
    let wall = CutWall::new(solid, face, tol).ok_or(ThreadFormError::Wall)?;
    let mut marked = solid.clone();
    mark(&mut marked, |i, _| Some(provisional(OWN, i)));
    let mut sized = wall.moved(&marked, -(wall.radius - crest).abs(), false, tol, cancel)?;
    let new = sized
        .faces
        .iter()
        .find(|(_, f)| own_index(f) == Some(face.index()))
        .map(|(id, _)| id)
        .ok_or_else(|| trim(tr!("kernel-thread-cutout-lost")))?;
    for id in sized.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let face = &mut sized.faces[id];
        face.tag = own_index(face).and_then(|i| solid.faces[Id::from_index(i)].tag.clone());
    }
    let (span, reaches) = cut.on_wall([wall.low, wall.high], tol)?;
    let after = CutWall::new(&sized, new, tol).ok_or(ThreadFormError::Wall)?;
    let length = after.high - after.low;
    let above_low = |z: f64| {
        let z = after.frame.to_local(wall.frame.point(0.0, 0.0, z)).z - after.low;
        z.clamp(0.0, length)
    };
    let cut = ThreadCut {
        start: if reaches[0] { 0.0 } else { above_low(span[0]) },
        end: if reaches[1] {
            length
        } else {
            above_low(span[1])
        },
        ..*cut
    };
    Ok((sized, new, cut))
}

pub(super) fn trim(reason: impl ToString) -> ThreadFormError {
    ThreadFormError::Trim(reason.to_string())
}

/// Ein Abbruch bleibt ein Abbruch.
pub(super) fn from_boolean(e: BooleanError) -> ThreadFormError {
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
pub(super) struct CutWall<'a> {
    solid: &'a Solid,
    pub(super) frame: Frame,
    pub(super) radius: f64,
    /// Lochwand: Die Normale zeigt zur Achse.
    pub(super) inward: bool,
    pieces: Vec<Id<Face>>,
    pub(super) low: f64,
    pub(super) high: f64,
}

/// Eine glatte Wand, wie [`insert_thread`](super::insert_thread) sie schneidet.
#[derive(Clone, Debug, PartialEq)]
pub struct WholeWall {
    /// Alle Stücke, das gefragte zuerst.
    pub pieces: Vec<Id<Face>>,
    /// Enden aller Stücke entlang der z-Achse des gefragten, ab seinem Ursprung. Bei `low` beginnt
    /// der Gang.
    pub low: f64,
    pub high: f64,
}

/// Die Wand, zu der `face` gehört: gleicher Zylinder, gleiche Seite, Höhen, die sich überschneiden.
/// `None`, wenn `face` kein Zylinder ist.
pub fn whole_wall(solid: &Solid, face: Id<Face>, tol: &Tolerance) -> Option<WholeWall> {
    let wall = CutWall::new(solid, face, tol)?;
    Some(WholeWall {
        pieces: wall.pieces,
        low: wall.low,
        high: wall.high,
    })
}

impl<'a> CutWall<'a> {
    pub(super) fn new(solid: &'a Solid, id: Id<Face>, tol: &Tolerance) -> Option<CutWall<'a>> {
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

    /// Radius im Abstand `d` von der Wand, vom Material weg.
    pub(super) fn beyond(&self, d: f64) -> f64 {
        if self.inward {
            self.radius - d
        } else {
            self.radius + d
        }
    }

    /// Der Punkt der Wand über oder unter `p`.
    fn on_wall(&self, p: DVec3) -> DVec3 {
        let local = self.frame.to_local(p);
        let scale = self.radius / local.truncate().length();
        self.frame.point(local.x * scale, local.y * scale, local.z)
    }

    /// Stück der Wand im markierten Körper, auch weggerückt?
    fn is_wall(&self, f: &Face) -> bool {
        own_index(f).is_some_and(|i| self.pieces.iter().any(|p| p.index() == i))
    }

    /// Kanten zwischen der Wand und anderen Flächen, mit deren Halbkante.
    pub(super) fn rim(&self) -> Vec<(&'a Edge, EdgeUse)> {
        let mut rim = Vec::new();
        for ((_, edge), uses) in self.solid.edges.iter().zip(edge_uses(self.solid)) {
            let (own, foreign): (Vec<_>, Vec<_>) = uses
                .iter()
                .copied()
                .partition(|u: &EdgeUse| self.pieces.contains(&u.0));
            if !edge.is_point() && !own.is_empty() {
                rim.extend(foreign.into_iter().map(|u| (edge, u)));
            }
        }
        rim
    }

    /// Höhen der Kanten, an denen die Wand glatt in eine Fläche übergeht, die mit ihr wandern müsste
    /// (Langloch, Oval, gerundete Kante eines Quaders). Gerundete Kanten einer Aussparung und Übergänge
    /// an den Enden der Wand zählen nicht.
    fn smooth_sides(&self, details: &Details, tol: &Tolerance) -> Vec<[f64; 2]> {
        // Eine solche Fläche schließt entlang der Achse an.
        let along = |e: Id<Edge>| {
            let edge = &self.solid.edges[e];
            matches!(edge.curve, Curve::Line { .. }) && !self.is_at_end(edge, tol)
        };
        // Eine gerundete Kante ist nach außen gewölbt und läuft in eine ebene oder hohle Fläche aus. Der
        // kleine Bogen eines Ovals läuft in den nächsten gewölbten; im Loch ist er selbst hohl.
        let is_rounding = |id: Id<Face>| {
            let face = &self.solid.faces[id];
            let beyond: Vec<&Face> = details
                .smooth_edges(id)
                .iter()
                .filter(|(e, f)| along(*e) && !self.pieces.contains(f))
                .map(|(_, f)| &self.solid.faces[*f])
                .collect();
            let ends_it = |f: &&Face| match f.surface {
                Surface::Plane { .. } => true,
                Surface::Cylinder { .. } => !f.same_sense,
                _ => false,
            };
            matches!(face.surface, Surface::Cylinder { .. })
                && face.same_sense
                && !beyond.is_empty()
                && beyond.iter().all(ends_it)
        };
        let edges = self.pieces.iter().flat_map(|p| details.smooth_edges(*p));
        edges
            .filter(|(e, f)| along(*e) && !self.pieces.contains(f) && !is_rounding(*f))
            .map(|(e, _)| edge_heights(&self.solid.edges[*e], &self.frame))
            .collect()
    }

    /// Hat die Wand abseits ihrer Enden eine gerundete Kante?
    fn has_rounded_edge(&self, details: &Details, tol: &Tolerance) -> bool {
        let mut edges = self.pieces.iter().flat_map(|p| details.smooth_edges(*p));
        edges.any(|(e, f)| !self.pieces.contains(f) && !self.is_at_end(&self.solid.edges[*e], tol))
    }

    /// Liegt die Kante ganz am unteren oder oberen Ende der Wand?
    fn is_at_end(&self, edge: &Edge, tol: &Tolerance) -> bool {
        [self.low, self.high]
            .iter()
            .any(|z| self.is_at(edge, *z, tol))
    }

    /// Liegt die Kante ganz in der Höhe `z`?
    pub(super) fn is_at(&self, edge: &Edge, z: f64, tol: &Tolerance) -> bool {
        edge_heights(edge, &self.frame)
            .iter()
            .all(|h| (h - z).abs() <= tol.linear)
    }

    pub(super) fn is_across(&self, f: &Face, tol: &Tolerance) -> bool {
        matches!(&f.surface, Surface::Plane { frame }
            if frame.z.cross(self.frame.z).length() * self.radius <= tol.linear)
    }

    /// Höhen der Kanten, an denen eine andere Fläche von der Wand aus vom Material weg läuft: Dort
    /// steht Material vor. Köpfe und Böden an den Enden der Wand zählen nicht.
    fn ledges(&self, tol: &Tolerance) -> Vec<[f64; 2]> {
        let rises = |edge: &Edge, at: EdgeUse| {
            let face = &self.solid.faces[at.0];
            let forward = self.solid.half_edge_at(at).forward;
            [0.25, 0.5, 0.75].iter().any(|k| {
                let t = edge.t0 + (edge.t1 - edge.t0) * k;
                let p = edge.curve.point(t);
                // Die Kante darf gegen den Parameter laufen.
                let along = (edge.curve.tangent(t) * (edge.t1 - edge.t0)).normalize_or_zero();
                let (u, v) = face.surface.project(p);
                let normal = face.surface.normal(u, v);
                // Links vom Rand liegt die Fläche.
                let into = normal.cross(along)
                    * if forward == face.same_sense {
                        1.0
                    } else {
                        -1.0
                    };
                let local = self.frame.to_local(p);
                let radial = self.frame.point(local.x, local.y, 0.0) - self.frame.origin;
                let rise = into.dot(radial.normalize_or_zero());
                (if self.inward { -rise } else { rise }) > LEDGE_SLOPE
            })
        };
        self.rim()
            .into_iter()
            .filter(|(edge, at)| !self.is_at_end(edge, tol) && rises(edge, *at))
            .map(|(edge, _)| edge_heights(edge, &self.frame))
            .collect()
    }

    /// Rückt die Wand im markierten Körper `work` um `distance` vom Material weg. Mit `strict`
    /// darf außer ihr keine Fläche ihre Lage ändern.
    fn moved(
        &self,
        work: &Solid,
        distance: f64,
        strict: bool,
        tol: &Tolerance,
        cancel: Option<&AtomicBool>,
    ) -> Result<Solid, ThreadFormError> {
        let wall = self.pieces.iter().map(|p| p.index()).collect();
        let beside = self.rim().iter().map(|(_, at)| at.0.index()).collect();
        let followers = if strict { HashSet::new() } else { beside };
        self.moved_faces(work, (&wall, distance), &followers, tol, cancel)
    }

    /// Versetzt die Flächen mit den Nummern `chosen` im markierten Körper `work` um den Abstand
    /// dahinter. Außer ihnen dürfen nur die Flächen `followers` ihre Lage ändern.
    pub(super) fn moved_faces(
        &self,
        work: &Solid,
        (chosen, distance): (&HashSet<usize>, f64),
        followers: &HashSet<usize>,
        tol: &Tolerance,
        cancel: Option<&AtomicBool>,
    ) -> Result<Solid, ThreadFormError> {
        let is_chosen = |f: &Face| own_index(f).is_some_and(|i| chosen.contains(&i));
        // Lose Stücke im Loch gehen den Vorgang nichts an.
        let (with_wall, mut lumps): (Vec<Solid>, Vec<Solid>) = split_lumps(work, tol)
            .into_iter()
            .partition(|lump| lump.faces.iter().any(|(_, f)| is_chosen(f)));
        if with_wall.is_empty() {
            return Err(ThreadFormError::Wall);
        }
        for lump in &with_wall {
            let moving = lump.faces.iter().filter(|(_, f)| is_chosen(f));
            let moving: Vec<Id<Face>> = moving.map(|(id, _)| id).collect();
            let moved = offset_walls(lump, &moving, distance, tol, cancel).map_err(from_face_op)?;
            check_moved(lump, &moved, (chosen, followers), tol)?;
            lumps.extend(moved);
        }
        Ok(gather_lumps(&lumps))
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
        for (edge, (face, ..)) in self.rim() {
            // Alles außer den Kreisbögen an den beiden Enden ist der Rand einer Aussparung.
            if !self.is_at_end(edge, tol) {
                allowed.insert(face);
                rim.extend(points(edge, SAMPLES));
            }
        }
        // Ebenen quer zur Achse an den Enden des Gewindes.
        let is_end = |f: &Face| {
            let z = self.frame.to_local(f.surface.frame().origin).z;
            self.is_across(f, tol) && span.iter().any(|s| (s - z).abs() <= tol.linear)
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
            crest: form.crest,
            reach: 2.0 * (form.crest - form.root).abs(),
            tol,
        }
    }
}

/// Außer den versetzten Flächen `chosen` muss jede noch da sein und auf ihrem Träger liegen; nur
/// `followers` dürfen gewandert sein.
fn check_moved(
    before: &Solid,
    after: &[Solid],
    (chosen, followers): (&HashSet<usize>, &HashSet<usize>),
    tol: &Tolerance,
) -> Result<(), ThreadFormError> {
    let old: HashMap<usize, &Face> = before
        .faces
        .iter()
        .filter_map(|(_, f)| Some((own_index(f)?, f)))
        .filter(|(i, _)| !chosen.contains(i))
        .collect();
    let mut missing: HashSet<usize> = old.keys().copied().collect();
    let mut carriers: Vec<&Face> = Vec::new();
    for (solid, face) in after
        .iter()
        .flat_map(|s| s.faces.iter().map(move |(_, f)| (s, f)))
    {
        let Some((i, was)) = own_index(face).and_then(|i| Some((i, old.get(&i)?))) else {
            continue;
        };
        // Eine Rundung zur Wand hin wandert mit und nimmt die Wände der Aussparung mit.
        let stays = followers.contains(&i)
            || std::iter::once(&face.outer)
                .chain(&face.inner)
                .flat_map(|lp| &lp.half_edges)
                .flat_map(|he| points(&solid.edges[he.edge], 4))
                .all(|p| on_carrier(&was.surface, p, tol));
        if !stays {
            return Err(trim(tr!("kernel-thread-cutout-rounded")));
        }
        missing.remove(&i);
        carriers.push(was);
    }
    let Some(lost) = missing.iter().min() else {
        return Ok(());
    };
    // Geteilte ebene Flächen führt `edit_faces` zusammen; ihre Marken gingen verloren.
    let split = carriers.iter().any(|f| same_plane(f, old[lost], tol));
    Err(trim(if split {
        tr!("kernel-thread-cutout-split")
    } else {
        tr!("kernel-thread-cutout-lost")
    }))
}

/// Umgebung der Wand: wo die Nut auf andere Flächen treffen darf.
struct Surroundings<'a> {
    wall: &'a CutWall<'a>,
    /// Die Wand, die Flächen der Aussparungen an ihrem Rand und die Ebenen an den Enden.
    allowed: HashSet<Id<Face>>,
    /// Punkte auf den Rändern der Aussparungen.
    rim: Vec<DVec3>,
    pieces: Vec<LazyFace<'a>>,
    crest: f64,
    /// So weit kann eine schräge Aussparung unter die Wand reichen.
    reach: f64,
    tol: &'a Tolerance,
}

impl Surroundings<'_> {
    fn may_touch(&self, face: Id<Face>) -> bool {
        self.allowed.contains(&face)
    }

    /// Liegt über dem Punkt die Wand, und zwar abseits der Aussparungen? Dann dürfte die Nut ihn
    /// nicht erreichen. Punkte auf der Wand oder der Spitze selbst zählen nicht.
    fn behind_wall(&self, p: DVec3) -> bool {
        let above = self.wall.on_wall(p);
        let r = self.wall.frame.to_local(p).truncate().length();
        let apart = |other: f64| (r - other).abs() > 10.0 * self.tol.linear;
        apart(self.wall.radius)
            && apart(self.crest)
            && self.pieces.iter().any(|f| f.covers(above, self.tol))
            && !self.rim.iter().any(|q| q.distance(p) <= self.reach)
    }
}

/// Ab dieser Steigung gegen die Wand steht eine Fläche vor. Tangentiale Rundungen findet
/// [`Trimmer::obstacles`].
const LEDGE_SLOPE: f64 = 1e-3;

/// Liegt der Punkt auf dem unbegrenzten Träger?
fn on_carrier(surface: &Surface, p: DVec3, tol: &Tolerance) -> bool {
    let (u, v) = surface.project(p);
    surface.point(u, v).distance(p) <= 10.0 * tol.linear
}

/// Stützpunkte einer Kante bei der Suche nach Höhen und Abständen.
const SAMPLES: u32 = 64;

/// `n + 1` Punkte der Kante, beide Enden eingeschlossen.
pub(super) fn points(e: &Edge, n: u32) -> Vec<DVec3> {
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

pub(super) fn face_heights(solid: &Solid, face: &Face, frame: &Frame) -> [f64; 2] {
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

#[derive(Clone)]
pub(super) struct Trimmer<'a> {
    pub(super) wall: &'a CutWall<'a>,
    pub(super) form: ThreadForm,
    /// Anfang und Ende des Gewindes im Rahmen der Wand.
    pub(super) span: [f64; 2],
    /// Reicht das Gewinde bis an dieses Ende der Wand?
    pub(super) reaches: [bool; 2],
    /// Bereich längs der Achse, den der Schnitt bearbeitet: die ganze Wand, oder weniger, wenn neben
    /// dem Gewinde Material vorsteht, oder mehr, wenn sie in einen Kegel hinein länger wird.
    pub(super) range: [f64; 2],
    /// So weit läuft die Nut an diesem Ende noch im Material, wenn sie dahinter ins Freie kommt
    /// ([`Trimmer::exit`]), etwa an einer Bohrung quer zur Wand; samt Überstand des Schnitts.
    pub(super) exits: [Option<f64>; 2],
    /// Höhe, in der der Gang beginnt: das untere Ende der fertigen Wand.
    pub(super) anchor: f64,
    pub(super) tol: &'a Tolerance,
    pub(super) cancel: &'a AtomicBool,
}

/// Material vor der Wand.
struct Obstacle {
    heights: [f64; 2],
    /// Setzt es an der Wand an?
    on_wall: bool,
}

impl Trimmer<'_> {
    /// Schneidet mit dem ersten Wert aus `raises`, bei dem es gelingt.
    pub(super) fn run(&self, raises: &[f64]) -> Result<Solid, ThreadFormError> {
        self.check_cancel()?;
        let ledges: Vec<Obstacle> = self
            .wall
            .ledges(self.tol)
            .into_iter()
            .map(|heights| Obstacle {
                heights,
                on_wall: true,
            })
            .collect();
        self.beside(&ledges, self.tol.linear)?;
        self.check_rest()?;
        let around = self.wall.surroundings(&self.form, self.span, self.tol);
        self.check_room(&around)?;
        let mut first = None;
        for raise in raises {
            match self.cut(*raise, &ledges, &around) {
                // Der Grund des ersten Versuchs sagt am meisten.
                Err(ThreadFormError::Trim(reason)) => first = first.or(Some(reason)),
                done => return done,
            }
        }
        Err(ThreadFormError::Trim(first.unwrap_or_default()))
    }

    fn cut(
        &self,
        raise: f64,
        ledges: &[Obstacle],
        around: &Surroundings<'_>,
    ) -> Result<Solid, ThreadFormError> {
        // Die Suche spart an den Enden der Wand etwas aus.
        let slack = CLEARANCE + self.tol.linear;
        let mut this = self
            .beside(ledges, self.tol.linear)?
            .beside(&self.obstacles(raise)?, slack)?;
        if raise == 0.0 && this.range != self.range {
            // Neben dem Vorsprung bliebe die Wand sonst auf ihrem alten Maß.
            return Err(trim(""));
        }
        let mut at_bore = [false; 2];
        if raise > 0.0 {
            for (end, at_bore) in at_bore.iter_mut().enumerate() {
                *at_bore = this.ends_in_points(end) && !this.is_free(end, raise)?;
                if *at_bore {
                    this.exits[end] = this.exit(end)?;
                }
            }
        }
        if this.exits != [None; 2] {
            match this.cut_through(raise, self.range, around) {
                // Sonst der Weg mit Säule: Die Nut hört dann in der Höhe auf, in der die Wand endet.
                Err(ThreadFormError::Trim(_)) => this.exits = [None; 2],
                done => return done,
            }
        }
        let with_column = this.cut_through(raise, self.range, around);
        if !matches!(with_column, Err(ThreadFormError::Trim(_))) || at_bore == [false; 2] {
            return with_column;
        }
        // Ist die Bohrung quer zur Wand enger als der Grund des Gewindes, kommt die Nut nie ins
        // Freie. Sie endet dann im Material, knapp hinter der Wand.
        this.exits = at_bore.map(|at_bore| at_bore.then_some(OVERRUN * self.form.pitch));
        match this.cut_through(raise, self.range, around) {
            Err(ThreadFormError::Trim(_)) => Err(trim(tr!("kernel-thread-into-bore"))),
            done => done,
        }
    }

    /// Schneidet im Bereich `self.range`, dessen Enden feststehen; `whole` ist der Bereich ohne
    /// Rücksicht auf vorstehendes Material.
    fn cut_through(
        &self,
        raise: f64,
        whole: [f64; 2],
        around: &Surroundings<'_>,
    ) -> Result<Solid, ThreadFormError> {
        let tool = self.tool(raise)?;
        let Parts { work, rest } = self.separate(raise)?;
        let work = self.raise(work, raise)?;
        let op = if self.wall.inward {
            BoolOp::Difference
        } else {
            BoolOp::Intersection
        };
        let mut result = self.boolean(&work, &tool, op)?;
        self.mark_crest(&mut result)?;
        if let Some(rest) = rest {
            result = match self.boolean(&result, &rest, BoolOp::Union) {
                Err(ThreadFormError::Trim(_)) if self.is_tight(whole) => {
                    return Err(trim(tr!("kernel-thread-cutout-next")));
                }
                united => united?,
            };
        }
        result = without_split_edges(rejoined(result, self.tol), self.wall.solid, self.tol);
        self.check_edges(&result, around)?;
        self.restore_tags(&mut result)?;
        self.check_cancel()?;
        validate_with(&result, self.tol).map_err(trim)?;
        Ok(result)
    }

    /// Beginnt vorstehendes Material so dicht neben dem Gewinde, dass der Schnitt durch die Wand am
    /// Gang selbst liegt?
    fn is_tight(&self, whole: [f64; 2]) -> bool {
        (0..2).any(|i| {
            (self.range[i] - whole[i]).abs() > self.tol.linear
                && (self.range[i] - self.span[i]).abs() < TIGHT
        })
    }

    /// So weit reicht der Schnitt über die Wand hinaus.
    fn limit(&self, raise: f64) -> f64 {
        self.wall.beyond((raise + MARGIN) * self.wall.radius)
    }

    /// Material vor der Wand, das der Schnitt beim Wegrücken um `raise` mitnähme.
    fn obstacles(&self, raise: f64) -> Result<Vec<Obstacle>, ThreadFormError> {
        let wall = self.wall;
        let near = wall.beyond(CLEARANCE);
        let z = [wall.low + CLEARANCE, wall.high - CLEARANCE];
        let zone = self.tube([near, self.limit(raise)], z)?;
        let found = match boolean_cancellable(
            wall.solid,
            &zone,
            BoolOp::Intersection,
            self.tol,
            self.cancel,
        ) {
            Err(BooleanError::EmptyResult) => return Ok(Vec::new()),
            found => found.map_err(from_boolean)?,
        };
        let on_wall = |f: &Face| {
            matches!(f.surface, Surface::Cylinder { radius, .. } if (radius - near).abs() <= self.tol.linear)
                && f.tag.as_ref().is_some_and(|t| t.origin == CUT)
        };
        let lumps = split_lumps(&found, self.tol);
        let obstacle = |lump: &Solid| Obstacle {
            heights: lump
                .faces
                .iter()
                .map(|(_, f)| face_heights(lump, f, &wall.frame))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| {
                    [a.min(c), b.max(d)]
                }),
            on_wall: lump.faces.iter().any(|(_, f)| on_wall(f)),
        };
        Ok(lumps.iter().map(obstacle).collect())
    }

    /// Beschränkt den Schnitt auf den Bereich zwischen den Hindernissen. Ein Fehler, wenn eines mehr
    /// als `slack` in den Bereich des Gewindes reicht.
    fn beside(&self, obstacles: &[Obstacle], slack: f64) -> Result<Self, ThreadFormError> {
        let mut this = self.clone();
        let [start, end] = self.span;
        for Obstacle {
            heights: [a, b],
            on_wall,
        } in obstacles
        {
            if *b <= start + slack {
                this.range[0] = this.range[0].max(0.5 * (b.min(start) + start));
            } else if *a >= end - slack {
                this.range[1] = this.range[1].min(0.5 * (a.max(end) + end));
            } else if *on_wall {
                return Err(ThreadFormError::Protrusion);
            } else {
                return Err(trim(tr!("kernel-thread-cutout-close")));
            }
        }
        for (i, sign) in [(0, -1.0), (1, 1.0)] {
            // Für einen so schmalen glatten Rest ist kein Platz.
            if sign * (this.range[i] - this.span[i]) < MIN_SIZE {
                this.range[i] = this.span[i];
                this.reaches[i] = true;
            }
        }
        Ok(this)
    }

    /// Ein Steg am Ende der Wand muss breit genug bleiben, um ihn später noch auflösen zu können.
    fn check_rest(&self) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        for (edge, _) in wall.rim() {
            let [a, b] = edge_heights(edge, &wall.frame);
            let thin = [a - wall.low, wall.high - b]
                .iter()
                .zip(self.reaches)
                .any(|(gap, reached)| reached && *gap > self.tol.linear && *gap < MIN_SIZE);
            if thin {
                return Err(trim(tr!("kernel-thread-cutout-thin")));
            }
        }
        Ok(())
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

    /// Gewindekörper für den ganzen Bereich, innen sein Kern: neben dem Gewinde glatt, an beiden Enden
    /// des Bereichs übersteht er. Innen fehlt ihm die Mitte.
    fn tool(&self, raise: f64) -> Result<Solid, ThreadFormError> {
        let wall = self.wall;
        let over = OVERRUN * self.form.pitch;
        let [below, above] = self.exits.map(|exit| exit.unwrap_or(over));
        let (low, high) = (self.range[0] - below, self.range[1] + above);
        let outer = 2.0 * self.form.root;
        let crest = self.form.crest;
        let mut host = self.cylinder(crest, low, high, 0.0)?;
        if wall.inward {
            // Hülse, weit genug für die Nut.
            let block = self.cylinder(outer, low, high, 0.0)?;
            let bore = self.cylinder(crest, low - over, high + over, 0.0)?;
            host = self.boolean(&block, &bore, BoolOp::Difference)?;
        }
        let is_wall = |f: &Face| {
            matches!(f.surface, Surface::Cylinder { radius, .. }
                if (radius - crest).abs() <= self.tol.linear)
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
            self.anchor + shift,
            self.tol,
        )?;
        if !wall.inward {
            return Ok(threaded);
        }
        let middle = self.cylinder(self.limit(raise), low - over, high + over, SEAM_ANGLE)?;
        let core = core(&threaded, outer, self.tol);
        self.boolean(&core, &middle, BoolOp::Difference)
    }

    fn separate(&self, raise: f64) -> Result<Parts, ThreadFormError> {
        let mut marked = self.wall.solid.clone();
        mark(&mut marked, |i, _| Some(provisional(OWN, i)));
        raise_cones(&mut marked);
        // Kommt die Nut hinter dem Ende ins Freie, gehört auch ihr Auslauf zum bearbeiteten Stück.
        let [below, above] = self.exits.map(Option::unwrap_or_default);
        let [z0, z1] = [self.range[0] - below, self.range[1] + above];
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
                self.limit(raise)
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
            if self.exits[end].is_none() && !self.is_free(end, raise)? {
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
        prism(vec![radius], &turned, z1 - z0, self.tol)
    }

    /// Rohr um die Achse der Wand zwischen zwei Radien und zwei Höhen.
    fn tube(&self, [a, b]: [f64; 2], [z0, z1]: [f64; 2]) -> Result<Solid, ThreadFormError> {
        let frame = raised(&self.wall.frame, z0);
        prism(vec![a.max(b), a.min(b)], &frame, z1 - z0, self.tol)
    }

    /// Endet die Wand eines Lochs hier nur in einzelnen Punkten, wie an einer Bohrung quer dazu? Läuft
    /// der Rand in dieser Höhe um die Achse, liegt dahinter ein Bohrgrund oder ein Absatz.
    fn ends_in_points(&self, end: usize) -> bool {
        let from = [self.wall.low, self.wall.high][end];
        let near = |z: f64| (z - from).abs() <= CLEARANCE;
        self.wall.inward
            && self.range[end] == from
            && self.reaches[end]
            && !self
                .wall
                .rim()
                .iter()
                .any(|(edge, _)| edge_heights(edge, &self.wall.frame).into_iter().all(near))
    }

    /// Wie weit muss der Schnitt über dieses Ende der Wand hinaus, damit die Nut dort ganz ins Freie
    /// läuft? An einer Bohrung quer zur Wand endet die Wand auf einer Sattellinie: Neben ihrem tiefsten
    /// Punkt steht in der Nut noch Material. `None`, wenn dort nichts steht oder wenn das Material nicht
    /// aufhört. Nur für Enden nach [`Self::ends_in_points`].
    fn exit(&self, end: usize) -> Result<Option<f64>, ThreadFormError> {
        let (wall, form) = (self.wall, &self.form);
        let from = [wall.low, wall.high][end];
        let sign = [-1.0, 1.0][end];
        let gap = EXIT_GAP * (form.root - form.crest);
        let reach = form.root;
        let far = from + sign * reach;
        let zone = self.tube(
            [form.crest + gap, form.root + gap],
            [from.min(far), from.max(far)],
        )?;
        let found = match boolean_cancellable(
            wall.solid,
            &zone,
            BoolOp::Intersection,
            self.tol,
            self.cancel,
        ) {
            Err(BooleanError::EmptyResult) => return Ok(None),
            found => found.map_err(from_boolean)?,
        };
        // Abstand jedes Stücks vom Ende der Wand: Anfang und Ende.
        let lumps = split_lumps(&found, self.tol).into_iter().map(|lump| {
            lump.faces
                .iter()
                .map(|(_, f)| face_heights(&lump, f, &wall.frame))
                .map(|[a, b]| [sign * (a - from), sign * (b - from)])
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], [a, b]| {
                    [lo.min(a.min(b)), hi.max(a.max(b))]
                })
        });
        let (at_wall, beyond): (Vec<_>, Vec<_>) = lumps.partition(|[a, _]| *a <= CLEARANCE);
        let depth = at_wall.iter().map(|[_, b]| *b).fold(0.0, f64::max);
        if depth == 0.0 || depth >= reach - CLEARANCE {
            return Ok(None);
        }
        // Zur nächsten Wand gegenüber bleibt der halbe Abstand.
        let next = beyond.iter().map(|[a, _]| *a).fold(f64::INFINITY, f64::min);
        let free = 0.5 * (next - depth);
        Ok((free > MIN_SIZE).then(|| depth + free.min(OVERRUN * form.pitch)))
    }

    /// Endet die Wand hier, und liegt neben ihr weit genug nichts, wo der Gewindekörper übersteht?
    fn is_free(&self, end: usize, raise: f64) -> Result<bool, ThreadFormError> {
        if self.range[end] != [self.wall.low, self.wall.high][end] {
            return Ok(false);
        }
        let pitch = self.form.pitch;
        let (near, far) = (0.02 * pitch, 1.2 * OVERRUN * pitch);
        let span = if end == 0 {
            [self.wall.low - far, self.wall.low - near]
        } else {
            [self.wall.high + near, self.wall.high + far]
        };
        match self.room(self.limit(raise), span).check() {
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
    fn raise(&self, work: Solid, raise: f64) -> Result<Solid, ThreadFormError> {
        if raise == 0.0 {
            return Ok(work);
        }
        let wall = self.wall;
        let distance = raise * wall.radius;
        if SmoothWall::new(wall.solid, wall.pieces[0], self.tol).is_none() {
            return wall.moved(&work, distance, true, self.tol, Some(self.cancel));
        }
        // Eine glatte Wand kommt nur mit einer geteilten Stirn hierher, und die verlöre beim
        // Versetzen ihre Teilung. Ein Rohr darum bringt die Wand genauso weg.
        let inside = 0.5 * (self.form.root + wall.radius);
        let sleeve = self.tube([inside, wall.beyond(distance)], self.range)?;
        self.boolean(&work, &sleeve, BoolOp::Union)
    }

    /// Trifft die Nut eine andere Fläche, die ganz um die Achse läuft? Das fiele nach dem Schnitt
    /// auch auf, aber solche Schnitte scheitern oft vorher.
    fn check_room(&self, around: &Surroundings<'_>) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        let room = self.room(self.form.crest, self.span);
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

    fn room(&self, crest: f64, span: [f64; 2]) -> Room<'_> {
        Room {
            solid: self.wall.solid,
            wall: self.wall.pieces[0],
            frame: &self.wall.frame,
            crest,
            root: self.form.root,
            span,
            end_planes: Vec::new(),
            tol: self.tol,
            cancel: Some(self.cancel),
        }
    }

    /// Merkt sich an Spitze und glattem Rest, zu welchem Stück der Wand sie gehören.
    fn mark_crest(&self, cut: &mut Solid) -> Result<(), ThreadFormError> {
        let wall = self.wall;
        let pieces: Vec<LazyFace> = wall
            .pieces
            .iter()
            .map(|p| LazyFace::new(wall.solid, *p))
            .collect();
        for id in cut.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &cut.faces[id];
            // Von der weggerückten Wand darf nichts übrig sein.
            if wall.is_wall(face) {
                return Err(trim(tr!("kernel-thread-cutout-leftover")));
            }
            if !face.tag.as_ref().is_some_and(|t| t.role == CREST_ROLE) {
                continue;
            }
            let rim: Vec<DVec3> = face
                .outer
                .half_edges
                .iter()
                .flat_map(|he| points(&cut.edges[he.edge], 4))
                .map(|p| wall.on_wall(p))
                .collect();
            let hits = |i: &usize| {
                rim.iter()
                    .filter(|p| pieces[*i].covers(**p, self.tol))
                    .count()
            };
            // Bei Gleichstand das erste Stück.
            let best = (0..pieces.len()).rev().max_by_key(hits).unwrap_or(0);
            cut.faces[id].tag = Some(provisional(CREST, wall.pieces[best].index()));
        }
        Ok(())
    }

    fn restore_tags(&self, result: &mut Solid) -> Result<(), ThreadFormError> {
        for id in result.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
            let face = &mut result.faces[id];
            let plane = matches!(face.surface, Surface::Plane { .. });
            match (source(face), face.tag.as_ref()) {
                (Some(i), _) => face.tag = self.wall.solid.faces[i].tag.clone(),
                (None, Some(t)) if t.origin == CUT && plane => face.tag = tag(END_ROLE),
                (None, Some(t)) if t.origin != CUT => {}
                _ => return Err(trim(tr!("kernel-thread-cutout-leftover"))),
            }
        }
        Ok(())
    }
}

/// Fügt gerade Kanten wieder zusammen, die erst das Trennen von `whole` geteilt hat.
pub(super) fn without_split_edges(mut solid: Solid, whole: &Solid, tol: &Tolerance) -> Solid {
    let before: Vec<DVec3> = whole.vertices.iter().map(|(_, v)| v.point).collect();
    let new: Vec<Id<Vertex>> = solid
        .vertices
        .iter()
        .filter(|(_, v)| before.iter().all(|p| p.distance(v.point) > tol.linear))
        .map(|(id, _)| id)
        .collect();
    for v in new {
        merge_collinear_at(&mut solid, v);
    }
    without_unused(&solid)
}

/// Prisma über Kreisen um den Ursprung: der erste außen, die übrigen Löcher.
pub(super) fn prism(
    radii: Vec<f64>,
    frame: &Frame,
    height: f64,
    tol: &Tolerance,
) -> Result<Solid, ThreadFormError> {
    let mut circles = radii
        .into_iter()
        .map(|r| ProfileLoop::circle(DVec2::ZERO, r));
    let profile = Profile {
        outer: circles.next().ok_or(ThreadFormError::Wall)?,
        holes: circles.collect(),
    };
    let mut solid = extrude(&profile, frame, height, tol).map_err(trim)?;
    mark(&mut solid, |_, _| Some(provisional(CUT, 0)));
    Ok(solid)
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

pub(super) fn provisional(origin: u64, index: usize) -> FaceTag {
    FaceTag {
        origin,
        role: index.to_string(),
    }
}

/// Gibt jeder Fläche die Marke `new(Nummer, bisherige Marke)`.
pub(super) fn mark(solid: &mut Solid, new: impl Fn(usize, &Option<FaceTag>) -> Option<FaceTag>) {
    for id in solid.faces.iter().map(|(id, _)| id).collect::<Vec<_>>() {
        let face = &mut solid.faces[id];
        face.tag = new(id.index(), &face.tag);
    }
}

/// Legt den Ursprung von Kegeln, der jenseits ihrer Spitze liegt, auf die Fläche. Der
/// Schnittrechner für Freiformflächen lehnt sie sonst ab.
pub(super) fn raise_cones(solid: &mut Solid) {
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
pub(super) fn rejoined(solid: Solid, tol: &Tolerance) -> Solid {
    rejoin(solid, tol, &|a, b| {
        // Die Abschnitte der Spitze bleiben eigene Flächen, wie am glatten Gewinde.
        let own = own_index(a).is_some() || own_index(b).is_some();
        own && source(a).is_some() && source(a) == source(b)
    })
}

/// Fläche des Körpers, zu der diese am Ende gehört.
fn source(face: &Face) -> Option<Id<Face>> {
    let tag = face.tag.as_ref();
    let tag = tag.filter(|t| t.origin == OWN || t.origin == CREST)?;
    tag.role.parse().ok().map(Id::from_index)
}

pub(super) fn origin(solid: &Solid, face: Id<Face>) -> Option<u64> {
    solid.faces[face].tag.as_ref().map(|t| t.origin)
}

/// Nummer der Fläche des Körpers, von der diese stammt.
pub(super) fn own_index(face: &Face) -> Option<usize> {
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
