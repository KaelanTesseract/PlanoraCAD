//! Schritt „Gewinde“ an zylindrischen Flächen (TP 11 Etappe 2, Entwurf §3 und §8): Er bringt jede
//! gewählte Fläche ganz auf das Maß des Gewindes und merkt sich, wo die Linie der Ansicht liegt
//! ([`crate::cosmetic_threads`]). Fasen und Rundungen am Rand wandern mit, ebenso Flächen, die glatt
//! anschließen (Langloch, Rundung zwischen zwei Seiten).

use planora_i18n::tr;
use planora_kernel::thread_form::offset_wall_parts;
use planora_kernel::{AnalyticKernel, Face, FaceTag, Id, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use std::sync::atomic::AtomicBool;

use crate::compute::{Computed, MAX_COORD_MM, visible_body};
use crate::cosmetic_thread::{depth_range, joined_ranges};
use crate::error::FeatureError;
use crate::face_edit::{self, FacePick, check_picks, kernel_error};
use crate::formulas::{FieldKey, Formulas, field_keys, field_value};
use crate::hole::ThreadSpec;
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use crate::modeled_thread;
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
    /// Echte Gänge am Körper ([`crate::modeled_thread`]); `false` = nur die Linie der Ansicht.
    pub modeled: bool,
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

/// Ende der Zylinderfläche, dem der Punkt `at` näher liegt; `None`, wenn es kein Zylinder ist.
pub fn thread_end_near(solid: &Solid, face: Id<Face>, at: DVec3) -> Option<ThreadEnd> {
    let f = solid.faces.get(face)?;
    let Frame { origin, z, .. } = Cylinder::of(f)?.frame;
    let (lo, hi) = depth_range(solid, std::iter::once(f), origin, z)?;
    let depth = (at - origin).dot(z);
    Some(if depth - lo <= hi - depth {
        ThreadEnd::Low
    } else {
        ThreadEnd::High
    })
}

/// Eine Gewindefläche im Ergebnis des Schritts und der Bereich ihrer Linie.
#[derive(Clone, Debug)]
pub(crate) struct ThreadMark {
    /// Platz des Körpers im Ergebnis.
    pub(crate) body: usize,
    pub(crate) tag: FaceTag,
    /// Rahmen der Fläche am Stand des Schritts, z auf der Achse.
    pub(crate) frame: Frame,
    /// Tiefen ab dem Ursprung von `frame` entlang seiner z-Achse.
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

    fn parallel(&self, other: &Cylinder, tol: &Tolerance) -> bool {
        self.frame.z.cross(other.frame.z).length() <= tol.angular
    }

    pub(crate) fn same_axis(&self, other: &Cylinder, tol: &Tolerance) -> bool {
        let (a, b) = (&self.frame, &other.frame);
        self.parallel(other, tol) && (b.origin - a.origin).cross(a.z).length() <= tol.linear
    }

    /// Liegt `other` auf diesem Zylinder, wenn er den Radius `radius` hätte? Dasselbe Maß wie
    /// `CutWall::new` im Kernel: Die Neigung zählt am Umfang.
    pub(crate) fn same_wall(&self, other: &Cylinder, radius: f64, tol: &Tolerance) -> bool {
        let (a, b) = (&self.frame, &other.frame);
        other.internal == self.internal
            && (other.radius - radius).abs() <= tol.linear
            && a.z.cross(b.z).length() * radius <= tol.linear
            && (b.origin - a.origin).cross(a.z).length() <= tol.linear
    }
}

/// Warum der Wert `v` in Länge oder Versatz nicht geht.
pub(crate) fn field_fault(key: FieldKey, v: f64) -> Option<String> {
    if (0.0..=MAX_COORD_MM).contains(&v) {
        return None;
    }
    match key {
        FieldKey::GewindeLaenge => Some(tr!("thread-error-length-value")),
        FieldKey::GewindeVersatz => Some(tr!("thread-error-offset-value")),
        _ => None,
    }
}

/// Unzulässige Länge oder unzulässiger Versatz darf nur an einer Formel stehen: Die Datei nimmt
/// eine negative Zahl ohne Formel nicht an, das Projekt ließe sich nicht mehr speichern.
pub(crate) fn check_plain_values(
    kind: &FeatureKind,
    formulas: &Formulas,
) -> Result<(), FeatureError> {
    if !matches!(kind, FeatureKind::Thread(_)) {
        return Ok(());
    }
    let mut plain = field_keys(kind)
        .into_iter()
        .filter(|k| !formulas.contains_key(k));
    let fault = plain.find_map(|k| field_fault(k, field_value(kind, k)?));
    fault.map_or(Ok(()), |m| Err(FeatureError::InvalidInput(m)))
}

impl ThreadFeature {
    pub(crate) fn check(&self) -> Result<(), FeatureError> {
        check_picks(&self.picks)?;
        // Die Maße stehen im Dokument und können aus einer fremden Datei kommen.
        let d = &self.thread.dims;
        if ![d.major, d.pitch_diameter, d.minor, d.pitch]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
        {
            return Err(FeatureError::InvalidInput(tr!("thread-error-dims")));
        }
        let Some(p) = &self.part else {
            return Ok(());
        };
        let fault = field_fault(FieldKey::GewindeLaenge, p.length)
            .or_else(|| field_fault(FieldKey::GewindeVersatz, p.offset));
        fault.map_or(Ok(()), |m| Err(FeatureError::InvalidInput(m)))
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

    /// Bereich der Linie auf einer Wand von `lo` bis `hi`. `up`: Die Tiefen zählen in dieselbe
    /// Richtung wie die z-Achse der Fläche vor dem Schritt.
    pub(crate) fn range(&self, lo: f64, hi: f64, up: bool) -> (f64, f64) {
        let Some(p) = &self.part else {
            return (lo, hi);
        };
        if (p.end == ThreadEnd::Low) == up {
            (lo + p.offset, lo + p.offset + p.length)
        } else {
            (hi - p.offset - p.length, hi - p.offset)
        }
    }
}

/// Eine gewählte Fläche im Körper vor dem Schritt.
pub(crate) struct Picked {
    pub(crate) face: Id<Face>,
    pub(crate) wall: Cylinder,
    /// Tiefen ihrer Enden im eigenen Rahmen.
    pub(crate) lo: f64,
    pub(crate) hi: f64,
}

impl Picked {
    /// `None`, wenn `face` kein Zylinder ist.
    pub(crate) fn of(s: &Solid, face: Id<Face>) -> Option<Picked> {
        let f = &s.faces[face];
        let wall = Cylinder::of(f)?;
        let (lo, hi) = depth_range(s, std::iter::once(f), wall.frame.origin, wall.frame.z)?;
        Some(Picked { face, wall, lo, hi })
    }

    /// Tiefenbereich von Flächen aus `s` im Rahmen dieser Fläche.
    fn depths<'a>(&self, s: &Solid, faces: impl Iterator<Item = &'a Face>) -> Option<(f64, f64)> {
        depth_range(s, faces, self.wall.frame.origin, self.wall.frame.z)
    }
}

/// Die gewählten Flächen von `s`; Länge und Versatz müssen auf jede von ihnen passen.
pub(crate) fn picked(
    s: &Solid,
    pick: &FacePick,
    spec: &ThreadFeature,
    tol: &Tolerance,
) -> Result<Vec<Picked>, FeatureError> {
    let mut out: Vec<Picked> = Vec::with_capacity(pick.faces.len());
    for r in &pick.faces {
        let face = find_face(&[s], r, tol)?.face;
        if out.iter().any(|p| p.face == face) {
            continue;
        }
        let not_cylinder = || FeatureError::InvalidInput(tr!("thread-error-not-cylinder"));
        let picked = Picked::of(s, face).ok_or_else(not_cylinder)?;
        if picked.wall.internal != spec.internal {
            return Err(FeatureError::InvalidInput(tr!("thread-error-mixed")));
        }
        let too_long = |p: &ThreadPart| p.offset + p.length > picked.hi - picked.lo + tol.linear;
        if spec.part.as_ref().is_some_and(too_long) {
            return Err(FeatureError::InvalidInput(tr!("thread-error-length")));
        }
        out.push(picked);
    }
    Ok(out)
}

/// Die Flächen von `after`, die aus `p` von `before` geworden sind und jetzt den Radius `radius`
/// haben: gleiche Marke, gleiche Seite, parallele Achse. Die Achse selbst darf gewandert sein: Eine
/// Rundung folgt ihren Seiten. Tragen in `before` mehrere Flächen die Marke (eine Wand in Stücken),
/// entscheidet der nächste Prüfpunkt.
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
    let alike = |s: &Solid| -> Vec<(Id<Face>, f64)> {
        s.faces_with_tag(tag)
            .into_iter()
            .filter_map(|id| Cylinder::of(&s.faces[id]).map(|c| (id, c)))
            .filter(|(_, c)| c.internal == p.wall.internal && c.parallel(&p.wall, tol))
            .map(|(id, c)| (id, c.radius))
            .collect()
    };
    let twins = alike(before);
    let mut found: Vec<Id<Face>> = alike(after)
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

/// Wird der Zylinder `p` gleich dick wie sein Nachbar auf derselben Achse, verschmelzen beide zu
/// einer Fläche mit nur einer Marke. Liefert sie, wo sie den alten Bereich von `p` überdeckt.
fn merged(p: &Picked, after: &Solid, radius: f64, tol: &Tolerance) -> Vec<Id<Face>> {
    after
        .faces
        .iter()
        .filter(|(_, f)| {
            Cylinder::of(f).is_some_and(|c| {
                c.internal == p.wall.internal
                    && (c.radius - radius).abs() <= tol.linear
                    && c.same_axis(&p.wall, tol)
            }) && p
                .depths(after, std::iter::once(*f))
                .is_some_and(|(a, b)| b.min(p.hi) - a.max(p.lo) > tol.linear)
        })
        .map(|(id, _)| id)
        .collect()
}

/// Bringt die Flächen `picks` von `s` auf den Radius `radius`, Flächen mit gleichem Versatz
/// zusammen. Von einer quer geteilten Wand bleibt ein nicht gewähltes Stück stehen. Freiformflächen abseits davon, etwa frühere Gänge, bleiben unberührt.
pub(crate) fn resize(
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
            let moved = offset_wall_parts(&piece, &faces, distance, tol, cancel);
            next.extend(moved.map_err(kernel_error)?);
        }
        pieces = next;
    }
    Ok(pieces)
}

/// Bereich der gewählten Fläche `p` auf den Flächen `faces` von `after`, im Rahmen von `p`. Ihre
/// Enden folgen dem Ergebnis (an einem schrägen Ende oder Kegel rückt der Rand mit dem Radius); wo
/// sie mit einem Nachbarn auf derselben Achse verschmolzen ist, bleibt ihr altes Ende.
pub(crate) fn own_range(
    before: &Solid,
    p: &Picked,
    after: &Solid,
    faces: &[Id<Face>],
    tol: &Tolerance,
) -> Option<(f64, f64)> {
    let eps = tol.linear;
    let (mut lo, mut hi) = p.depths(after, faces.iter().map(|f| &after.faces[*f]))?;
    let (all_lo, all_hi) = (lo, hi);
    for (id, f) in before.faces.iter() {
        let neighbour = Cylinder::of(f)
            .is_some_and(|c| c.internal == p.wall.internal && c.same_axis(&p.wall, tol));
        if id == p.face || !neighbour {
            continue;
        }
        let Some((a, b)) = p.depths(before, std::iter::once(f)) else {
            continue;
        };
        if a >= p.hi - eps && all_hi > a + eps {
            hi = p.hi;
        }
        if b <= p.lo + eps && all_lo < b - eps {
            lo = p.lo;
        }
    }
    Some((lo, hi))
}

/// Gewählte Flächen, die im Ergebnis zusammen eine Wand sind.
struct Wall {
    faces: Vec<Id<Face>>,
    tag: FaceTag,
    frame: Frame,
    /// Zeigt `frame.z` wie die z-Achse der ersten gewählten Fläche?
    up: bool,
    /// Ihre Bereiche im Rahmen `frame`.
    ranges: Vec<(f64, f64)>,
}

/// Die Gewindestücke der Flächen `picks` von `before` am Ergebniskörper `after`. `found[i]` wird
/// gesetzt, wenn `picks[i]` dort liegt.
fn marks(
    spec: &ThreadFeature,
    before: &Solid,
    picks: &[Picked],
    (body, after): (usize, &Solid),
    tol: &Tolerance,
    found: &mut [bool],
) -> Vec<ThreadMark> {
    let radius = spec.radius();
    let mut walls: Vec<Wall> = Vec::new();
    for (p, found) in picks.iter().zip(found) {
        let mut faces = follow(before, p, after, radius, tol);
        if faces.is_empty() {
            faces = merged(p, after, radius, tol);
        }
        let Some((a, b)) = own_range(before, p, after, &faces, tol) else {
            continue;
        };
        *found = true;
        let at = walls
            .iter()
            .position(|w| w.faces.iter().any(|f| faces.contains(f)));
        let i = match at {
            Some(i) => i,
            None => {
                let first = &after.faces[faces[0]];
                let Some(tag) = first.tag.clone() else {
                    continue;
                };
                let frame = *first.surface.frame();
                walls.push(Wall {
                    faces: Vec::new(),
                    tag,
                    frame,
                    up: frame.z.dot(p.wall.frame.z) > 0.0,
                    ranges: Vec::new(),
                });
                walls.len() - 1
            }
        };
        let w = &mut walls[i];
        w.faces.extend(faces);
        let own = &p.wall.frame;
        let depth = |x: f64| (own.origin + own.z * x - w.frame.origin).dot(w.frame.z);
        let (a, b) = (depth(a), depth(b));
        w.ranges.push((a.min(b), a.max(b)));
    }
    walls
        .into_iter()
        .flat_map(|w| {
            // Aneinanderstoßende gewählte Stufen tragen ein gemeinsames Gewinde.
            joined_ranges(w.ranges, tol.linear)
                .into_iter()
                .map(move |(lo, hi)| {
                    let (start, end) = spec.range(lo, hi, w.up);
                    ThreadMark {
                        body,
                        tag: w.tag.clone(),
                        frame: w.frame,
                        start,
                        end,
                    }
                })
        })
        .collect()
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
    // Erst alle Flächen prüfen, dann rechnen.
    let mut before: Vec<(&Solid, Vec<Picked>)> = Vec::with_capacity(spec.picks.len());
    for pick in &spec.picks {
        let s = visible_body(doc, visible, pick.body)?;
        before.push((s, picked(s, pick, spec, tol)?));
    }
    if spec.modeled {
        return modeled_thread::compute(doc, id, spec, &before, tol, cancel);
    }
    let (mut computed, sources) = face_edit::rebuild(doc, id, &spec.picks, |i| {
        let (s, picks) = &before[i];
        resize(s, picks, spec.radius(), tol, cancel)
    })?;
    for (i, (s, picks)) in before.iter().enumerate() {
        let mut found = vec![false; picks.len()];
        for (body, piece) in computed.bodies.iter().enumerate() {
            if sources[body] == i {
                let new = marks(spec, s, picks, (body, piece), tol, &mut found);
                computed.threads.extend(new);
            }
        }
        if found.contains(&false) {
            return Err(FeatureError::InvalidInput(tr!("thread-error-face")));
        }
    }
    Ok(computed)
}
