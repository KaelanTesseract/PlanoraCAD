//! Die Stücke einer Zylinderwand, ihre Umgebung und was beim Wegrücken der Wand stehen bleiben muss.

use super::parts::{own_index, same_plane};
use super::{from_face_op, trim};
use crate::face_ops::detail::Details;
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::lumps::{gather_lumps, split_lumps};
use crate::thread_form::resize::offset_marked;
use crate::thread_form::room::LazyFace;
use crate::thread_form::seams::has_flanks;
use crate::thread_form::{ThreadForm, ThreadFormError};
use crate::topology::{Edge, EdgeUse, Face, Solid, edge_uses};
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;

/// Alle Stücke einer Zylinderwand.
pub(in crate::thread_form) struct CutWall<'a> {
    pub(in crate::thread_form) solid: &'a Solid,
    pub(in crate::thread_form) frame: Frame,
    pub(in crate::thread_form) radius: f64,
    /// Lochwand: Die Normale zeigt zur Achse.
    pub(in crate::thread_form) inward: bool,
    pub(in crate::thread_form) pieces: Vec<Id<Face>>,
    pub(in crate::thread_form) low: f64,
    pub(in crate::thread_form) high: f64,
}

/// Eine glatte Wand, wie [`insert_thread`](crate::thread_form::insert_thread) sie schneidet.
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
    pub(in crate::thread_form) fn new(
        solid: &'a Solid,
        id: Id<Face>,
        tol: &Tolerance,
    ) -> Option<CutWall<'a>> {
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
    pub(in crate::thread_form) fn beyond(&self, d: f64) -> f64 {
        if self.inward {
            self.radius - d
        } else {
            self.radius + d
        }
    }

    /// Der Punkt der Wand über oder unter `p`.
    pub(super) fn on_wall(&self, p: DVec3) -> DVec3 {
        let local = self.frame.to_local(p);
        let scale = self.radius / local.truncate().length();
        self.frame.point(local.x * scale, local.y * scale, local.z)
    }

    /// Stück der Wand im markierten Körper, auch weggerückt?
    pub(super) fn is_wall(&self, f: &Face) -> bool {
        own_index(f).is_some_and(|i| self.pieces.iter().any(|p| p.index() == i))
    }

    /// Kanten zwischen der Wand und anderen Flächen, mit deren Halbkante.
    pub(in crate::thread_form) fn rim(&self) -> Vec<(&'a Edge, EdgeUse)> {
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
    pub(super) fn smooth_sides(&self, details: &Details, tol: &Tolerance) -> Vec<[f64; 2]> {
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
    pub(super) fn has_rounded_edge(&self, details: &Details, tol: &Tolerance) -> bool {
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
    pub(in crate::thread_form) fn is_at(&self, edge: &Edge, z: f64, tol: &Tolerance) -> bool {
        edge_heights(edge, &self.frame)
            .iter()
            .all(|h| (h - z).abs() <= tol.linear)
    }

    pub(in crate::thread_form) fn is_across(&self, f: &Face, tol: &Tolerance) -> bool {
        matches!(&f.surface, Surface::Plane { frame }
            if frame.z.cross(self.frame.z).length() * self.radius <= tol.linear)
    }

    /// Höhen der Kanten, an denen eine andere Fläche von der Wand aus vom Material weg läuft: Dort
    /// steht Material vor. Köpfe und Böden an den Enden der Wand zählen nicht.
    pub(super) fn ledges(&self, tol: &Tolerance) -> Vec<[f64; 2]> {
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
    pub(super) fn moved(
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
    pub(in crate::thread_form) fn moved_faces(
        &self,
        work: &Solid,
        (chosen, distance): (&HashSet<usize>, f64),
        followers: &HashSet<usize>,
        tol: &Tolerance,
        cancel: Option<&AtomicBool>,
    ) -> Result<Solid, ThreadFormError> {
        let is_chosen = |f: &Face| own_index(f).is_some_and(|i| chosen.contains(&i));
        // Den Marken von `work` sieht man es nicht mehr an.
        let has_flanks = has_flanks(self.solid);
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
            let moved = offset_marked(lump, &moving, distance, has_flanks, tol, cancel);
            let moved = moved.map_err(from_face_op)?;
            check_moved(lump, &moved, (chosen, followers), tol)?;
            lumps.extend(moved);
        }
        Ok(gather_lumps(&lumps))
    }

    /// Was das Gewinde von `span[0]` bis `span[1]` treffen darf.
    pub(super) fn surroundings(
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
pub(super) struct Surroundings<'a> {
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
    pub(super) fn may_touch(&self, face: Id<Face>) -> bool {
        self.allowed.contains(&face)
    }

    /// Liegt über dem Punkt die Wand, und zwar abseits der Aussparungen? Dann dürfte die Nut ihn
    /// nicht erreichen. Punkte auf der Wand oder der Spitze selbst zählen nicht.
    pub(super) fn behind_wall(&self, p: DVec3) -> bool {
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
pub(super) const SAMPLES: u32 = 64;

/// `n + 1` Punkte der Kante, beide Enden eingeschlossen.
pub(in crate::thread_form) fn points(e: &Edge, n: u32) -> Vec<DVec3> {
    (0..=n)
        .map(|i| e.t0 + (e.t1 - e.t0) * f64::from(i) / f64::from(n))
        .map(|t| e.curve.point(t))
        .collect()
}

/// Kleinste und größte Höhe der Kante in `frame`.
pub(super) fn edge_heights(e: &Edge, frame: &Frame) -> [f64; 2] {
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

pub(in crate::thread_form) fn face_heights(solid: &Solid, face: &Face, frame: &Frame) -> [f64; 2] {
    std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|lp| &lp.half_edges)
        .map(|he| edge_heights(&solid.edges[he.edge], frame))
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], [c, d]| {
            [a.min(c), b.max(d)]
        })
}
