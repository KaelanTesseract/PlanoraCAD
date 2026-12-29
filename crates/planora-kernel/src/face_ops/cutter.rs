//! Trennwerkzeuge (Teilprojekt 13, Etappe 3): Aus Ebene, Fläche, Kurvenzug oder Körper wird ein
//! Hilfskörper, der die Innenseite des Werkzeugs über das ganze Ziel hinaus füllt. Die Stücke sind
//! dann Schnittmenge und Differenz mit ihm. Welche Seite innen liegt: Entwurf §7.2.

use super::error::FaceOpError;
use crate::boolean::face_box as bbox;
use crate::boolean::{Containment, FaceGeom, Seg, face_geom, face_probe_point, point_in_face};
use crate::elliptic::unsupported;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::primitives::make_torus;
use crate::profile::{Profile, ProfileLoop, SampledLoop, Segment, segment_end};
use crate::topology::{Face, FaceTag, Solid};
use crate::{extrude, revolve};
use planora_i18n::tr;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};

/// Zuschlag des Hilfskörpers um das Ziel, als Anteil der Diagonale.
const REACH: f64 = 0.1;
/// Unter diesem Winkel gilt ein Kurvenzug als gerade.
const STRAIGHT: f64 = 1e-9;
/// Herkunft, die die Flächen des Hilfskörpers während der Rechnung tragen. Kein Feature hat sie.
const MARK: u64 = u64::MAX;
/// Rolle der Flächen, die nur durch das Verlängern entstehen.
const EXTENSION: &str = "extension";
/// Rolle der neuen Schnittflächen im Ergebnis.
pub(super) const CUT_ROLE: &str = "Teilung";

/// Womit geteilt wird.
#[derive(Clone, Debug)]
pub enum Cutter<'a> {
    /// Unbegrenzte Ebene. Innen ist die Gegenseite von `z`.
    Plane(Frame),
    /// Körperfläche. Innen ist bei Ebenen die Gegenseite der Außennormale, sonst das Innere von
    /// Zylinder, Kegel, Kugel und Ring.
    Face { solid: &'a Solid, face: Id<Face> },
    /// Verbundener Kurvenzug in der xy-Ebene von `frame`, beidseitig entlang `z` gezogen. Innen
    /// ist das Innere eines geschlossenen Zugs, bei einem geraden oder einer einzelnen Kurve die
    /// linke Seite, bei einem Zug mit Knick die Seite, zu der er sich dreht.
    Sweep { frame: Frame, chain: ProfileLoop },
    /// Ganzer Körper.
    Body(&'a Solid),
}

/// Hilfskörper samt der Auskunft, ob ein Ergebnis ohne Verlängern zulässig ist.
pub(super) struct Filled<'a> {
    pub(super) solid: Solid,
    /// Fläche, in der alle Schnittflächen liegen müssen, wenn nicht verlängert wird.
    within: Option<(&'a Solid, Id<Face>)>,
}

/// Mitte und halbe Diagonale (mit Zuschlag) des Hüllquaders.
struct Room {
    center: DVec3,
    reach: f64,
}

impl Room {
    fn around(solid: &Solid, tol: &Tolerance) -> Room {
        let (lo, hi) = solid
            .faces
            .iter()
            .map(|(id, _)| bbox(&face_geom(solid, id), tol))
            .fold(
                (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
                |(lo, hi), (a, b)| (lo.min(a), hi.max(b)),
            );
        Room {
            center: (lo + hi) / 2.0,
            reach: (hi - lo).length() / 2.0 * (1.0 + REACH) + tol.linear * 100.0,
        }
    }

    /// Bereich des Ziels entlang `axis` von `origin` aus.
    fn span(&self, origin: DVec3, axis: DVec3) -> (f64, f64) {
        let m = (self.center - origin).dot(axis);
        (m - self.reach, m + self.reach)
    }
}

fn failed(e: crate::KernelError) -> FaceOpError {
    FaceOpError::Unsupported(e.to_string())
}

fn shifted(f: &Frame, by: DVec3) -> Frame {
    Frame {
        origin: f.origin + by,
        ..*f
    }
}

fn extruded(
    outer: ProfileLoop,
    frame: &Frame,
    span: (f64, f64),
    tol: &Tolerance,
) -> Result<Solid, crate::KernelError> {
    let profile = Profile {
        outer,
        holes: vec![],
    };
    extrude(
        &profile,
        &shifted(frame, frame.z * span.0),
        span.1 - span.0,
        tol,
    )
}

/// Quader auf der Gegenseite von `frame.z`, der dort das ganze Ziel enthält.
fn half_space(frame: &Frame, room: &Room, tol: &Tolerance) -> Result<Solid, FaceOpError> {
    let c = frame.to_local(room.center);
    let r = DVec2::splat(room.reach);
    let mid = DVec2::new(c.x, c.y);
    // Nur berührt oder ganz daneben: Der Quader hat trotzdem eine Höhe, die Teilung findet nichts.
    let depth = (room.reach - c.z).max(room.reach);
    extruded(
        ProfileLoop::rectangle(mid - r, mid + r),
        frame,
        (-depth, 0.0),
        tol,
    )
    .map_err(failed)
}

fn lathe(points: &[DVec2], frame: &Frame, tol: &Tolerance) -> Result<Solid, FaceOpError> {
    let chain = ProfileLoop {
        start: points[0],
        segments: points[1..]
            .iter()
            .map(|p| Segment::Line { to: *p })
            .collect(),
    };
    revolve(&chain, frame, tol).map_err(failed)
}

/// Kegel zwischen Spitze und dem Ende des Ziels, auf der Seite der Spitze, auf der `side` liegt.
fn cone(
    frame: &Frame,
    (radius, slope): (f64, f64),
    side: DVec3,
    room: &Room,
    tol: &Tolerance,
) -> Result<Solid, FaceOpError> {
    let apex = -radius / slope;
    let up = frame.to_local(side).z > apex;
    let (lo, hi) = room.span(frame.origin, frame.z);
    let end = if up {
        hi.max(apex + room.reach)
    } else {
        lo.min(apex - room.reach)
    };
    let rim = (radius + slope * end).abs();
    let (tip, base) = (DVec2::new(0.0, apex), DVec2::new(0.0, end));
    lathe(&[tip, DVec2::new(rim, end), base], frame, tol)
}

/// Bringt die Koordinaten eines Rahmens in den Raum.
fn placement(frame: &Frame) -> DMat4 {
    DMat4::from_cols(
        frame.x.extend(0.0),
        frame.y.extend(0.0),
        frame.z.extend(0.0),
        frame.origin.extend(1.0),
    )
}

/// Ovaler Zylinder oder Kegel: der runde Körper in den Koordinaten der Fläche, entlang der kleinen
/// Halbachse gestaucht. Seine Wand ist wieder genau oval.
fn oval(s: &Surface, side: DVec3, room: &Room, tol: &Tolerance) -> Result<Solid, FaceOpError> {
    let (frame, ratio) = (s.frame(), s.axis_ratio());
    let squeeze = DVec3::new(1.0, ratio, 1.0);
    let room = Room {
        center: frame.to_local(room.center) / squeeze,
        reach: room.reach / ratio,
    };
    let axis = Frame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    };
    let round = match s.round_counterpart() {
        Some(Surface::Cylinder { radius, .. }) => extruded(
            ProfileLoop::circle(DVec2::ZERO, radius),
            &axis,
            room.span(DVec3::ZERO, DVec3::Z),
            tol,
        )
        .map_err(failed)?,
        Some(Surface::Cone { radius, slope, .. }) => {
            let side = frame.to_local(side) / squeeze;
            cone(&axis, (radius, slope), side, &room, tol)?
        }
        _ => return Err(FaceOpError::Unsupported(unsupported(s))),
    };
    round
        .stretched(&DMat4::from_scale(squeeze), tol)
        .and_then(|flat| flat.transformed(&placement(frame)))
        .map_err(failed)
}

/// Voller Grundkörper zu einer Fläche.
fn from_face(
    solid: &Solid,
    face: Id<Face>,
    room: &Room,
    tol: &Tolerance,
) -> Result<Solid, FaceOpError> {
    let f = solid
        .faces
        .get(face)
        .ok_or_else(|| FaceOpError::Unsupported(tr!("kernel-face-op-unknown-face")))?;
    let freeform = || FaceOpError::Unsupported(tr!("kernel-face-op-cutter-freeform"));
    match &f.surface {
        Surface::Plane { frame } => {
            let out = if f.same_sense { frame.z } else { -frame.z };
            half_space(&Frame::from_origin_normal(frame.origin, out), room, tol)
        }
        Surface::Cylinder { frame, radius } => extruded(
            ProfileLoop::circle(DVec2::ZERO, *radius),
            frame,
            room.span(frame.origin, frame.z),
            tol,
        )
        .map_err(failed),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let side = face_probe_point(solid, face, tol).ok_or_else(freeform)?;
            cone(frame, (*radius, *slope), side, room, tol)
        }
        Surface::Sphere { frame, radius } => {
            let chain = ProfileLoop {
                start: DVec2::new(0.0, -radius),
                segments: vec![Segment::Arc {
                    center: DVec2::ZERO,
                    sweep: PI,
                }],
            };
            revolve(&chain, frame, tol).map_err(failed)
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } if major > minor => {
            let at = placement(frame);
            make_torus(*major, *minor).transformed(&at).map_err(failed)
        }
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => {
            let side = face_probe_point(solid, face, tol).ok_or_else(freeform)?;
            oval(&f.surface, side, room, tol)
        }
        Surface::Torus { .. } | Surface::Nurbs(_) => Err(freeform()),
    }
}

/// Laufrichtung am Anfang und am Ende eines Segments, das bei `from` beginnt.
fn tangents(from: DVec2, s: &Segment) -> (DVec2, DVec2) {
    match s {
        Segment::Line { to } => {
            let d = (*to - from).normalize_or_zero();
            (d, d)
        }
        Segment::Arc { center, sweep } => {
            let turn = |p: DVec2| ((p - *center).perp() * sweep.signum()).normalize_or_zero();
            (turn(from), turn(segment_end(from, s)))
        }
        Segment::Nurbs { curve } => {
            let (a, b) = curve.domain();
            let flat = |t: DVec3| DVec2::new(t.x, t.y).normalize_or_zero();
            (flat(curve.tangent(a)), flat(curve.tangent(b)))
        }
    }
}

/// Drehung des Zugs von Anfang bis Ende (links positiv). Eine einzelne Kurve zählt als gerade: Bei
/// ihr bleibt in Fusion immer die linke Seite, auch wenn sie sich nach rechts biegt.
fn turning(chain: &ProfileLoop) -> f64 {
    if chain.segments.len() < 2 {
        return 0.0;
    }
    let (mut at, mut last, mut sum) = (chain.start, None::<DVec2>, 0.0);
    for s in &chain.segments {
        let (first, end) = tangents(at, s);
        if let Some(l) = last {
            sum += l.angle_to(first);
        }
        sum += match s {
            Segment::Arc { sweep, .. } => *sweep,
            _ => first.angle_to(end),
        };
        last = Some(end);
        at = segment_end(at, s);
    }
    sum
}

/// Schnitt des Strahls `p + s·d` (s > 0) mit dem Kreis um `c`, in dem `p` liegt.
fn exit(p: DVec2, d: DVec2, c: DVec2, r: f64) -> DVec2 {
    let w = p - c;
    let b = w.dot(d);
    p + d * (-b + (b * b - w.length_squared() + r * r).max(0.0).sqrt())
}

/// Gezogener Kurvenzug. Offene Züge laufen tangential bis zu einem Kreis weiter, der das Ziel und
/// den Zug umschließt, und schließen sich dort auf der Innenseite.
fn swept(
    frame: &Frame,
    chain: &ProfileLoop,
    room: &Room,
    tol: &Tolerance,
) -> Result<Solid, FaceOpError> {
    let span = room.span(frame.origin, frame.z);
    let bad = || FaceOpError::Unsupported(tr!("kernel-face-op-cutter-chain"));
    if chain.segments.is_empty() {
        return Err(bad());
    }
    let column = |outer: ProfileLoop| {
        if SampledLoop::new(&outer, 64, tol).touches_itself(tol.linear) {
            return Err(bad());
        }
        extruded(outer, frame, span, tol).map_err(|_| bad())
    };
    if chain.is_closed(tol) {
        let mut body = column(chain.clone())?;
        relabel(&mut body, |wall| match wall {
            Some(n) => format!("{CUT_ROLE} {n}"),
            None => CUT_ROLE.to_owned(),
        });
        return Ok(body);
    }
    let mid = frame.to_local(room.center);
    let c = DVec2::new(mid.x, mid.y);
    let far = chain
        .sample(64)
        .iter()
        .map(|p| p.distance(c))
        .fold(room.reach, f64::max);
    let r = far * (1.0 + REACH);
    let last = chain.segments.len() - 1;
    let mut from = chain.start;
    for s in &chain.segments[..last] {
        from = segment_end(from, s);
    }
    let end = segment_end(from, &chain.segments[last]);
    let first = tangents(chain.start, &chain.segments[0]).0;
    let leave = tangents(from, &chain.segments[last]).1;
    if first == DVec2::ZERO || leave == DVec2::ZERO {
        return Err(bad());
    }
    let (a, b) = (exit(chain.start, -first, c, r), exit(end, leave, c, r));
    let left = turning(chain) > -STRAIGHT;
    let ccw = (b - c).angle_to(a - c).rem_euclid(TAU);
    let sweep = if left { ccw } else { ccw - TAU };
    let mut segments = vec![Segment::Line { to: chain.start }];
    segments.extend(chain.segments.iter().cloned());
    segments.push(Segment::Line { to: b });
    segments.push(Segment::Arc { center: c, sweep });
    let last = chain.segments.len() + 1;
    let mut body = column(ProfileLoop { start: a, segments })?;
    // Wand 1 und die vorletzte sind die Verlängerungen, die letzte liegt außerhalb des Ziels.
    relabel(&mut body, |wall| match wall {
        Some(n) if n == 1 || n > last => EXTENSION.to_owned(),
        Some(n) => format!("{CUT_ROLE} {}", n - 1),
        None => CUT_ROLE.to_owned(),
    });
    Ok(body)
}

/// Gibt allen Flächen die Herkunft [`MARK`] und die Rolle aus `role`; übergeben wird die Nummer der
/// Seitenwand (ab 1, Reihenfolge der Segmente), falls es eine ist.
fn relabel(s: &mut Solid, role: impl Fn(Option<usize>) -> String) {
    let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        let f = &mut s.faces[id];
        let wall = f
            .tag
            .as_ref()
            .and_then(|t| t.role.strip_prefix("Wand ")?.parse().ok());
        f.tag = Some(FaceTag {
            origin: MARK,
            role: role(wall),
        });
    }
}

impl<'a> Cutter<'a> {
    /// Hilfskörper, der die Innenseite rund um `target` füllt.
    pub(super) fn fill(&self, target: &Solid, tol: &Tolerance) -> Result<Filled<'a>, FaceOpError> {
        let room = Room::around(target, tol);
        let mut within = None;
        let solid = match self {
            Cutter::Sweep { frame, chain } => {
                return Ok(Filled {
                    solid: swept(frame, chain, &room, tol)?,
                    within,
                });
            }
            Cutter::Plane(frame) => half_space(frame, &room, tol)?,
            Cutter::Face { solid, face } => {
                within = Some((*solid, *face));
                from_face(solid, *face, &room, tol)?
            }
            Cutter::Body(b) => (*b).clone(),
        };
        let mut filled = Filled { solid, within };
        relabel(&mut filled.solid, |_| CUT_ROLE.to_owned());
        Ok(filled)
    }
}

impl Cutter<'_> {
    /// Die gewählte Freiformfläche. Aus ihr lässt sich kein Hilfskörper bilden.
    pub(super) fn free_face(&self) -> Option<FaceGeom> {
        let Cutter::Face { solid, face } = self else {
            return None;
        };
        let f = solid.faces.get(*face)?;
        matches!(f.surface, Surface::Nurbs(_)).then(|| face_geom(solid, *face))
    }
}

/// Um diese Länge verlängert reicht eine Fläche nahe `solid` in gerader Richtung durch ihn.
pub(super) fn reach_past(solid: &Solid, sheet: &FaceGeom, tol: &Tolerance) -> f64 {
    let room = Room::around(solid, tol);
    let (lo, hi) = bbox(sheet, tol);
    2.0 * room.reach + room.center.distance((lo + hi) / 2.0) + (hi - lo).length()
}

/// Marke der Schnittflächen eines Freiformwerkzeugs, wie sie [`clear_marks`] hinterlässt.
pub(super) fn cut_tag() -> FaceTag {
    FaceTag {
        origin: 0,
        role: CUT_ROLE.to_owned(),
    }
}

impl Filled<'_> {
    /// Liegt das Stück ganz in der gewählten Werkzeugfläche (ohne Verlängerung)?
    pub(super) fn covers(&self, s: &Seg, tol: &Tolerance) -> bool {
        let Some((solid, face)) = self.within else {
            return true;
        };
        let tool = face_geom(solid, face);
        (0..=8).all(|i| point_in_face(&tool, s.at(f64::from(i) / 8.0), tol) != Containment::Outside)
    }

    /// Die trennenden Flächen; `extended` nimmt die Verlängerungen dazu.
    pub(super) fn cutting_faces(&self, extended: bool) -> Vec<FaceGeom> {
        let wanted = |f: &Face| {
            f.tag
                .as_ref()
                .is_some_and(|t| extended || t.role != EXTENSION)
        };
        self.solid
            .faces
            .iter()
            .filter(|(_, f)| wanted(f))
            .map(|(id, _)| face_geom(&self.solid, id))
            .collect()
    }

    /// Liegen alle Schnittflächen des Stücks im Werkzeug, wie es gezeichnet ist?
    pub(super) fn reaches(&self, piece: &Solid, tol: &Tolerance) -> bool {
        piece.faces.iter().all(|(id, f)| {
            let Some(tag) = f.tag.as_ref().filter(|t| t.origin == MARK) else {
                return true;
            };
            if tag.role == EXTENSION {
                return false;
            }
            let Some((solid, face)) = self.within else {
                return true;
            };
            let tool = face_geom(solid, face);
            let inside = |p: DVec3| point_in_face(&tool, p, tol) != Containment::Outside;
            let cut = face_geom(piece, id);
            // Ein Rand des Werkzeugs mitten im Schnitt heißt: Dort hat es ein Loch.
            // Eine Naht zählt nicht; sie liegt nicht immer dort, wo der Hilfskörper seine hat.
            let gap = tool.loops.iter().any(|ring| {
                ring.iter().filter(|s| !is_seam(s, ring, tol)).any(|s| {
                    (0..=8).any(|i| {
                        point_in_face(&cut, s.at(f64::from(i) / 8.0), tol) == Containment::Inside
                    })
                })
            });
            !gap && cut
                .loops
                .iter()
                .flatten()
                .all(|s| (0..=8).all(|i| inside(s.at(f64::from(i) / 8.0))))
                && face_probe_point(piece, id, tol).is_some_and(inside)
        })
    }
}

/// Läuft der Rand dieselbe Strecke auch zurück?
fn is_seam(s: &Seg, ring: &[Seg], tol: &Tolerance) -> bool {
    let ends = [0.0, 0.25, 0.75, 1.0];
    ring.iter().any(|o| {
        ends.iter()
            .all(|&f| s.at(f).distance(o.at(1.0 - f)) <= tol.linear)
    })
}

/// Ersetzt die Rechenmarken im Ergebnis durch gewöhnliche Marken ohne Herkunft.
pub(super) fn clear_marks(s: &mut Solid) {
    let ids: Vec<Id<Face>> = s.faces.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(t) = s.faces[id].tag.as_mut().filter(|t| t.origin == MARK) {
            t.origin = 0;
        }
    }
}
