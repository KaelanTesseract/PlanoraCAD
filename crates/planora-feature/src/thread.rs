//! Schritt „Gewinde“ an zylindrischen Flächen (TP 11 Etappe 2, Entwurf §3 und §8): Er bringt jede
//! gewählte Fläche ganz auf das Maß des Gewindes und merkt sich, wo die Linie der Ansicht liegt
//! ([`crate::cosmetic_threads`]). Fasen und Rundungen am Rand wandern mit.

use planora_i18n::tr;
use planora_kernel::blend::chain::CHAIN_ANGLE;
use planora_kernel::blend::topo::outward_normal;
use planora_kernel::face_ops::{FaceChange, FaceEdit, edit_faces};
use planora_kernel::{AnalyticKernel, Curve, Edge, Face, FaceTag, Id, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use std::sync::atomic::AtomicBool;

use crate::compute::{Computed, visible_body};
use crate::cosmetic_thread::depth_range;
use crate::error::FeatureError;
use crate::face_edit::{self, FacePick, check_picks, kernel_error};
use crate::hole::ThreadSpec;
use crate::model::{BodyRef, Document, FeatureId};
use crate::refs::{RefCache, find_face};

/// Ende einer Zylinderfläche entlang `frame().z` der Fläche im Körper vor dem Schritt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadEnd {
    Low,
    High,
}

/// Teilgewinde: Länge und Versatz (mm) zählen beide ab `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadPart {
    pub end: ThreadEnd,
    /// 0 ist erlaubt: Der Zylinder bekommt sein Maß, aber keine Linie.
    pub length: f64,
    pub offset: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThreadFeature {
    pub picks: Vec<FacePick>,
    pub thread: ThreadSpec,
    /// Innengewinde (Lochwand) oder Außengewinde (Bolzen); alle Flächen müssen dazu passen.
    pub internal: bool,
    /// `None` = volle Länge.
    pub part: Option<ThreadPart>,
}

/// Durchmesser, Seite und Länge einer Zylinderfläche (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadWall {
    pub diameter: f64,
    /// Lochwand: Das Material liegt außen um die Fläche.
    pub internal: bool,
    pub length: f64,
}

/// Maße der Fläche für das Gewinde; `None`, wenn es kein Zylinder ist.
pub fn thread_wall(solid: &Solid, face: Id<Face>, tol: &Tolerance) -> Option<ThreadWall> {
    let f = solid.faces.get(face)?;
    let c = Cylinder::of(f)?;
    let (lo, hi) = depth_range(solid, std::iter::once(f), c.frame.origin, c.frame.z)?;
    (hi - lo > tol.linear).then_some(ThreadWall {
        diameter: 2.0 * c.radius,
        internal: c.internal,
        length: hi - lo,
    })
}

/// Eine Gewindefläche im Ergebnis des Schritts und der Bereich ihrer Linie.
#[derive(Clone, Debug)]
pub(crate) struct ThreadMark {
    /// Platz des Körpers im Ergebnis.
    pub(crate) body: usize,
    pub(crate) tag: FaceTag,
    /// Tiefen ab dem Ursprung des Rahmens der Fläche entlang seiner z-Achse: So nehmen spätere
    /// Verschiebungen die Linie mit.
    pub(crate) start: f64,
    pub(crate) end: f64,
}

/// Träger einer Zylinderfläche.
#[derive(Clone, Copy)]
pub(crate) struct Cylinder {
    pub(crate) frame: Frame,
    pub(crate) radius: f64,
    pub(crate) internal: bool,
}

impl Cylinder {
    pub(crate) fn of(f: &Face) -> Option<Cylinder> {
        match &f.surface {
            // Die natürliche Normale zeigt von der Achse weg.
            Surface::Cylinder { frame, radius } => Some(Cylinder {
                frame: *frame,
                radius: *radius,
                internal: !f.same_sense,
            }),
            _ => None,
        }
    }

    fn same_axis(&self, other: &Cylinder, tol: &Tolerance) -> bool {
        let (a, b) = (&self.frame, &other.frame);
        a.z.cross(b.z).length() <= tol.angular.max(1e-9)
            && (b.origin - a.origin).cross(a.z).length() <= tol.linear
    }
}

impl ThreadFeature {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.picks)?;
        let Some(p) = &self.part else {
            return Ok(());
        };
        let max = crate::compute::MAX_COORD_MM;
        if !(0.0..=max).contains(&p.length) {
            return Err(FeatureError::InvalidInput(tr!("thread-error-length-value")));
        }
        if !(0.0..=max).contains(&p.offset) {
            return Err(FeatureError::InvalidInput(tr!("thread-error-offset-value")));
        }
        Ok(())
    }

    /// Radius, auf den die Flächen kommen.
    pub(crate) fn radius(&self) -> f64 {
        let dims = &self.thread.dims;
        (if self.internal {
            dims.minor
        } else {
            dims.major
        }) / 2.0
    }

    /// Bereich der Linie auf einer Fläche von `lo` bis `hi`.
    fn range(&self, lo: f64, hi: f64, eps: f64) -> Result<(f64, f64), FeatureError> {
        let Some(p) = &self.part else {
            return Ok((lo, hi));
        };
        if p.offset + p.length > hi - lo + eps {
            return Err(FeatureError::InvalidInput(tr!("thread-error-length")));
        }
        Ok(match p.end {
            ThreadEnd::Low => (lo + p.offset, lo + p.offset + p.length),
            ThreadEnd::High => (hi - p.offset - p.length, hi - p.offset),
        })
    }
}

/// Eine gewählte Fläche im Körper vor dem Schritt.
struct Picked {
    face: Id<Face>,
    wall: Cylinder,
    /// Zylinder um andere Achsen, die längs einer Mantellinie glatt anschließen.
    beside: Vec<Id<Face>>,
}

/// Flächen, die längs einer Mantellinie glatt an den Zylinder `face` anschließen. Runde Kanten
/// (Verrundung am Rand, nächstes Stück derselben Wand) zählen nicht.
fn beside(s: &Solid, face: Id<Face>) -> Vec<Id<Face>> {
    let edges = |f: &Face| -> Vec<Id<Edge>> {
        let loops = std::iter::once(&f.outer).chain(&f.inner);
        loops
            .flat_map(|l| &l.half_edges)
            .map(|he| he.edge)
            .collect()
    };
    let lines: Vec<Id<Edge>> = edges(&s.faces[face])
        .into_iter()
        .filter(|e| matches!(s.edges[*e].curve, Curve::Line { .. }))
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let smooth = |e: &Id<Edge>, g: &Face| {
        let edge = &s.edges[*e];
        let p = edge.curve.point((edge.t0 + edge.t1) / 2.0);
        let dot = outward_normal(&s.faces[face], p).dot(outward_normal(g, p));
        dot >= CHAIN_ANGLE.cos()
    };
    s.faces
        .iter()
        .filter(|(id, g)| *id != face && edges(g).iter().any(|e| lines.contains(e) && smooth(e, g)))
        .map(|(id, _)| id)
        .collect()
}

fn picked(s: &Solid, pick: &FacePick, tol: &Tolerance) -> Result<Vec<Picked>, FeatureError> {
    let mut out: Vec<Picked> = Vec::with_capacity(pick.faces.len());
    for r in &pick.faces {
        let face = find_face(&[s], r, tol)?.face;
        if out.iter().any(|p| p.face == face) {
            continue;
        }
        let wall = Cylinder::of(&s.faces[face])
            .ok_or_else(|| FeatureError::InvalidInput(tr!("thread-error-not-cylinder")))?;
        let mut beside = beside(s, face);
        // Eine Ebene daneben ginge beim Versetzen mit: eine Rundung oder das Ende eines Langlochs.
        if beside
            .iter()
            .any(|g| matches!(s.faces[*g].surface, Surface::Plane { .. }))
        {
            return Err(FeatureError::InvalidInput(tr!("thread-error-smooth")));
        }
        beside.retain(|g| Cylinder::of(&s.faces[*g]).is_some_and(|c| !c.same_axis(&wall, tol)));
        out.push(Picked { face, wall, beside });
    }
    Ok(out)
}

/// Die Flächen von `after`, die aus `p` von `before` geworden sind und jetzt den Radius `radius`
/// haben: gleiche Marke, gleiche Achse, gleiche Seite. Tragen in `before` mehrere Flächen Marke und
/// Achse (eine Wand in Stücken), entscheidet der nächste Prüfpunkt.
fn follow(
    before: &Solid,
    p: &Picked,
    after: &Solid,
    radius: f64,
    tol: &Tolerance,
) -> Vec<Id<Face>> {
    let Some(tag) = &before.faces[p.face].tag else {
        return Vec::new();
    };
    let on_axis = |s: &Solid| -> Vec<(Id<Face>, f64)> {
        s.faces_with_tag(tag)
            .into_iter()
            .filter_map(|id| Cylinder::of(&s.faces[id]).map(|c| (id, c)))
            .filter(|(_, c)| c.internal == p.wall.internal && c.same_axis(&p.wall, tol))
            .map(|(id, c)| (id, c.radius))
            .collect()
    };
    let twins = on_axis(before);
    let mut found: Vec<Id<Face>> = on_axis(after)
        .into_iter()
        .filter(|(_, r)| (r - radius).abs() <= tol.linear)
        .map(|(id, _)| id)
        .collect();
    if twins.len() > 1 {
        let cache = RefCache::new();
        let far = |id: Id<Face>, q: DVec3| {
            let probe = cache.face_probe(before, id, tol);
            probe.map_or(f64::INFINITY, |b| b.distance(q))
        };
        found.retain(|id| {
            let Some(q) = cache.face_probe(after, *id, tol) else {
                return false;
            };
            let near = twins
                .iter()
                .min_by(|a, b| far(a.0, q).total_cmp(&far(b.0, q)));
            near.is_some_and(|(id, _)| *id == p.face)
        });
    }
    found
}

/// Hat eine glatt anschließende Rundung neben `p` in `pieces` ihren Radius geändert? Dann ist sie
/// mitgewandert, weil `p` selbst die Rundung ist oder beide eine Kette bilden.
fn drags(before: &Solid, p: &Picked, pieces: &[Solid], tol: &Tolerance) -> bool {
    p.beside.iter().any(|g| {
        let face = &before.faces[*g];
        let (Some(old), Some(tag)) = (Cylinder::of(face), &face.tag) else {
            return false;
        };
        let mut now = pieces
            .iter()
            .flat_map(|s| s.faces_with_tag(tag).into_iter().map(|f| &s.faces[f]))
            .filter_map(Cylinder::of)
            .peekable();
        now.peek().is_some() && now.all(|c| (c.radius - old.radius).abs() > tol.linear)
    })
}

/// Wird der Zylinder `p` gleich dick wie sein Nachbar auf derselben Achse, verschmelzen beide zu
/// einer Fläche mit nur einer Marke. Liefert sie, wo sie den alten Bereich von `p` überdeckt.
fn merged(
    before: &Solid,
    p: &Picked,
    after: &Solid,
    radius: f64,
    tol: &Tolerance,
) -> Vec<Id<Face>> {
    let (o, z) = (p.wall.frame.origin, p.wall.frame.z);
    let range = |s: &Solid, f: &Face| depth_range(s, std::iter::once(f), o, z);
    let Some((lo, hi)) = range(before, &before.faces[p.face]) else {
        return Vec::new();
    };
    after
        .faces
        .iter()
        .filter(|(_, f)| {
            Cylinder::of(f).is_some_and(|c| {
                c.internal == p.wall.internal
                    && (c.radius - radius).abs() <= tol.linear
                    && c.same_axis(&p.wall, tol)
            }) && range(after, f).is_some_and(|(a, b)| b.min(hi) - a.max(lo) > tol.linear)
        })
        .map(|(id, _)| id)
        .collect()
}

/// Bringt die Flächen `picks` von `s` auf den Radius `radius`, Flächen mit gleichem Versatz
/// zusammen.
fn resize(
    s: &Solid,
    picks: &[Picked],
    radius: f64,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FeatureError> {
    let mut groups: Vec<(f64, Vec<&Picked>)> = Vec::new();
    for p in picks {
        // Positiv aus dem Körper heraus.
        let distance = if p.wall.internal {
            p.wall.radius - radius
        } else {
            radius - p.wall.radius
        };
        if distance.abs() <= tol.linear {
            continue;
        }
        match groups
            .iter_mut()
            .find(|(d, _)| (d - distance).abs() <= tol.linear)
        {
            Some((_, list)) => list.push(p),
            None => groups.push((distance, vec![p])),
        }
    }
    let mut pieces = vec![s.clone()];
    for (distance, group) in groups {
        let mut next = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let mut faces: Vec<Id<Face>> = Vec::new();
            for p in &group {
                for f in follow(s, p, &piece, p.wall.radius, tol) {
                    if !faces.contains(&f) {
                        faces.push(f);
                    }
                }
            }
            if faces.is_empty() {
                next.push(piece);
                continue;
            }
            let edit = FaceEdit {
                faces,
                change: FaceChange::Offset(distance),
            };
            next.extend(edit_faces(&piece, &edit, tol, cancel).map_err(kernel_error)?);
        }
        pieces = next;
    }
    Ok(pieces)
}

pub(crate) fn compute(
    doc: &Document,
    visible: &[BodyRef],
    id: FeatureId,
    spec: &ThreadFeature,
    kernel: &AnalyticKernel,
    cancel: Option<&AtomicBool>,
) -> Result<Computed, FeatureError> {
    let tol = &kernel.tolerance;
    let radius = spec.radius();
    let mut before: Vec<(&Solid, Vec<Picked>)> = Vec::with_capacity(spec.picks.len());
    for pick in &spec.picks {
        let s = visible_body(doc, visible, pick.body)?;
        before.push((s, picked(s, pick, tol)?));
    }
    // Erst alle Flächen prüfen: Gemischte Seiten sollen nicht als Kernelfehler enden.
    let mut walls = before.iter().flat_map(|(_, picks)| picks);
    if walls.any(|p| p.wall.internal != spec.internal) {
        return Err(FeatureError::InvalidInput(tr!("thread-error-mixed")));
    }
    let (mut computed, sources) =
        face_edit::compute(doc, visible, id, &spec.picks, kernel, &|i, s, _| {
            let picks = &before[i].1;
            let pieces = resize(s, picks, radius, tol, cancel)?;
            if picks.iter().any(|p| drags(s, p, &pieces, tol)) {
                return Err(FeatureError::InvalidInput(tr!("thread-error-smooth")));
            }
            Ok(pieces)
        })?;
    for (i, (s, picks)) in before.iter().enumerate() {
        for p in picks {
            let marks = computed.threads.len();
            for (body, piece) in computed.bodies.iter().enumerate() {
                if sources[body] != i {
                    continue;
                }
                let mut faces = follow(s, p, piece, radius, tol);
                if faces.is_empty() {
                    faces = merged(s, p, piece, radius, tol);
                }
                let Some(first) = faces.first().map(|f| &piece.faces[*f]) else {
                    continue;
                };
                let (Some(wall), Some(tag)) = (Cylinder::of(first), first.tag.clone()) else {
                    continue;
                };
                let (o, z) = (wall.frame.origin, wall.frame.z);
                let on = faces.iter().map(|f| &piece.faces[*f]);
                let Some((lo, hi)) = depth_range(piece, on, o, z) else {
                    continue;
                };
                let (start, end) = spec.range(lo, hi, tol.linear)?;
                computed.threads.push(ThreadMark {
                    body,
                    tag,
                    start,
                    end,
                });
            }
            if computed.threads.len() == marks {
                return Err(FeatureError::InvalidInput(tr!("thread-error-face")));
            }
        }
    }
    Ok(computed)
}
