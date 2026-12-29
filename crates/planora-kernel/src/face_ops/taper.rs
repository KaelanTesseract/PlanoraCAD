//! Verjüngung (Teilprojekt 13, Etappe 4): Flächen um eine feste Linie neigen. Die Geometrie steht
//! im Plan `2026-12-26-tp13-etappe4-verjuengung.md`, die Sollwerte in der Messung dazu.

use super::cutter::Cutter;
use super::detail::{Detail, Details};
use super::edit::{check_input, check_round, fill};
use super::error::FaceOpError;
use super::hull::Hull;
use super::motion::{EditPath, Motion, inner_point, same_place};
use super::reblend::{Reach, Sharp, change_skins};
use super::split_faces::{FaceCutter, split_faces};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::lumps::{copy_shells, split_lumps};
use crate::topology::{Edge, Face, Solid, edge_uses, shell_skins};
use planora_i18n::tr;
use planora_math::{DQuat, DVec3, Frame, Tolerance};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;

/// Darunter (Sinus) gilt eine Fläche als quer zur Zugrichtung oder eine Achse als längs.
const ALONG: f64 = 1e-9;
/// So weit (Kosinus) muss die Fuge mindestens quer zur Zugrichtung laufen.
const STEEP: f64 = 1e-6;
/// Ab dieser Neigung (rad, knapp 90°) läge die Fläche quer zur Zugrichtung.
const STEEPEST: f64 = 1.57;
/// Kleinere Winkel (rad) sind keine Neigung: Der Kegel ist dann ein Zylinder.
const UPRIGHT: f64 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaperMode {
    /// Der Winkel kommt zur vorhandenen Neigung dazu.
    Relative,
    /// Der Winkel ist die neue Neigung gegen die Zugrichtung.
    Absolute,
}

/// Winkel in rad; positiv wird der Körper in Zugrichtung schmaler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaperSides {
    /// Die ganze Fläche.
    One(f64),
    /// Geteilt: auf der Seite der Zugrichtung, auf der Gegenseite.
    Two(f64, f64),
}

#[derive(Clone, Debug)]
pub struct TaperRequest<'a> {
    pub faces: Vec<Id<Face>>,
    /// Zugrichtung.
    pub pull: DVec3,
    pub kind: TaperKind<'a>,
}

#[derive(Clone, Debug)]
pub enum TaperKind<'a> {
    /// Feste Ebene; ihre Normale ist die Zugrichtung.
    Plane {
        frame: Frame,
        mode: TaperMode,
        sides: TaperSides,
    },
    /// Trennfuge fixieren: Die Fuge bleibt liegen. Die Fläche ist immer geteilt; bei
    /// [`TaperSides::One`] neigt sich nur das Stück in Zugrichtung. `edges` sind vorhandene Kanten
    /// als Fuge.
    Fixed {
        cutters: Vec<FaceCutter<'a>>,
        edges: Vec<Id<Edge>>,
        sides: TaperSides,
    },
    /// Trennfuge verschieben: Die Außenkante bleibt liegen, die Fuge wandert.
    Moving {
        cutters: Vec<FaceCutter<'a>>,
        edges: Vec<Id<Edge>>,
        angle: f64,
        side: MovingSide,
        /// Außenkanten, deren Seite der Fuge nur folgt.
        fixed: Vec<Id<Edge>>,
    },
}

/// Welche Seite der wandernden Fuge den Winkel bekommt; oberhalb liegt in Zugrichtung.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovingSide {
    Above,
    Below,
    Both,
}

/// Die Drehlinie einer Fläche.
#[derive(Clone, Copy, Debug)]
enum Hinge {
    /// Schnitt mit der Ebene quer zur Zugrichtung durch diesen Punkt.
    Height(DVec3),
    Line {
        at: DVec3,
        along: DVec3,
    },
}

/// Wie sich ein Träger um die Drehlinie neigt und mit ihr wandert.
///
/// Die Fläche ist im Schnitt aus Zugrichtung `d` und waagrechter Außennormale `h` die Gerade
/// durch die Drehlinie in Richtung `d·cos a − h·sin a`; `a` ist ihre Neigung.
#[derive(Clone, Debug)]
pub(super) struct Tilt {
    shape: Shape,
    from: f64,
    to: f64,
    /// Weg der Drehlinie nach außen.
    shift: f64,
}

#[derive(Clone, Debug)]
enum Shape {
    Plane {
        frame: Frame,
        /// Punkt und Richtung der Drehlinie.
        pivot: DVec3,
        along: DVec3,
        pull: DVec3,
        outward: DVec3,
    },
    /// Zylinder oder Kegel längs der Zugrichtung.
    Round {
        /// Alter Träger mit dem Bezugspunkt auf der Höhe der Drehlinie: So bleibt der Radius dort
        /// ablesbar und positiv.
        old: Surface,
        /// 1 außen, −1 in einer Bohrung.
        out: f64,
        /// 1, wenn die eigene Achse in Zugrichtung zeigt, sonst −1.
        up: f64,
    },
}

impl Tilt {
    /// Eine Fläche, die sich noch nicht neigt.
    fn new(solid: &Solid, face: Id<Face>, pull: DVec3, hinge: Hinge) -> Result<Tilt, FaceOpError> {
        let f = &solid.faces[face];
        let out = if f.same_sense { 1.0 } else { -1.0 };
        let still = |shape: Shape, from: f64| Tilt {
            shape,
            from,
            to: from,
            shift: 0.0,
        };
        match &f.surface {
            Surface::Plane { frame } => {
                let n = frame.z * out;
                let flat = |v: DVec3| (v.length() > ALONG).then(|| v.normalize());
                let up = flat(pull - n * pull.dot(n)).ok_or(FaceOpError::AcrossPull)?;
                let outward = flat(n - pull * n.dot(pull)).ok_or(FaceOpError::AcrossPull)?;
                let level = n.cross(up);
                let (pivot, along) = match hinge {
                    Hinge::Height(at) => {
                        let h = (at - frame.origin).dot(pull) / up.dot(pull);
                        (frame.origin + up * h, level)
                    }
                    Hinge::Line { at, along } => (at, along * along.dot(level).signum()),
                };
                // Eine Fuge in Zugrichtung trennt kein Oben von einem Unten.
                if along.dot(level) <= STEEP {
                    return Err(FaceOpError::TaperCut);
                }
                let shape = Shape::Plane {
                    frame: *frame,
                    pivot,
                    along,
                    pull,
                    outward,
                };
                Ok(still(shape, (-up.dot(outward)).atan2(up.dot(pull))))
            }
            Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => {
                if frame.z.cross(pull).length() > ALONG {
                    return Err(FaceOpError::TaperSurface);
                }
                let Hinge::Height(at) = hinge else {
                    return Err(FaceOpError::TaperCut);
                };
                let up = frame.z.dot(pull).signum();
                let v = (at - frame.origin).dot(frame.z);
                let frame = Frame {
                    origin: frame.origin + frame.z * v,
                    ..*frame
                };
                let (old, slope) = match f.surface {
                    Surface::Cone { radius, slope, .. } => {
                        let radius = radius + slope * v;
                        if radius <= 0.0 {
                            return Err(FaceOpError::TaperSurface);
                        }
                        let old = Surface::Cone {
                            frame,
                            radius,
                            slope,
                        };
                        (old, slope)
                    }
                    Surface::Cylinder { radius, .. } => (Surface::Cylinder { frame, radius }, 0.0),
                    _ => return Err(FaceOpError::TaperSurface),
                };
                // Außen wird der Radius in Zugrichtung kleiner, in einer Bohrung größer.
                Ok(still(
                    Shape::Round { old, out, up },
                    (-slope * up * out).atan(),
                ))
            }
            _ => Err(FaceOpError::TaperSurface),
        }
    }

    fn turned(mut self, angle: f64, mode: TaperMode) -> Tilt {
        self.to = match mode {
            TaperMode::Relative => self.from + angle,
            TaperMode::Absolute => angle,
        };
        self
    }

    fn still(&self) -> bool {
        (self.to - self.from).abs() <= UPRIGHT && self.shift.abs() <= UPRIGHT
    }

    /// Lage von `p` zur Drehlinie, gemessen in Zugrichtung.
    fn height(&self, p: DVec3) -> f64 {
        match &self.shape {
            Shape::Plane {
                pivot, along, pull, ..
            } => {
                // Auf der Drehlinie dorthin, wo `p` im selben Schnitt liegt.
                let level = along.cross(*pull).cross(*pull).normalize();
                let on = *pivot + *along * ((p - *pivot).dot(level) / along.dot(level));
                (p - on).dot(*pull)
            }
            Shape::Round { old, up, .. } => {
                let f = old.frame();
                (p - f.origin).dot(f.z) * up
            }
        }
    }

    /// Der Träger bei `s`: Neigung und Weg wachsen gleichmäßig.
    pub(super) fn at(&self, s: f64) -> Option<Surface> {
        let a = self.from + (self.to - self.from) * s;
        let shift = self.shift * s;
        match &self.shape {
            Shape::Plane {
                frame,
                pivot,
                along,
                pull,
                outward,
            } => {
                let normal = |a: f64| {
                    along
                        .cross(*pull * a.cos() - *outward * a.sin())
                        .try_normalize()
                };
                let (n, m) = (normal(self.from)?, normal(a)?);
                let turn = DQuat::from_axis_angle(*along, n.cross(m).dot(*along).atan2(n.dot(m)));
                Some(Surface::Plane {
                    frame: Frame {
                        origin: *pivot + *outward * shift + turn * (frame.origin - *pivot),
                        x: turn * frame.x,
                        y: turn * frame.y,
                        z: turn * frame.z,
                    },
                })
            }
            Shape::Round { old, out, up } => {
                if s <= 0.0 {
                    return Some(old.clone());
                }
                let (Surface::Cylinder { frame, radius } | Surface::Cone { frame, radius, .. }) =
                    old
                else {
                    return None;
                };
                let (frame, radius) = (*frame, radius + shift * out);
                if radius <= 0.0 {
                    return None;
                }
                Some(if a.abs() <= UPRIGHT {
                    Surface::Cylinder { frame, radius }
                } else {
                    Surface::Cone {
                        frame,
                        radius,
                        slope: -a.tan() * up * out,
                    }
                })
            }
        }
    }

    /// Die Ebene, in der die Fuge zwischen zwei Stücken derselben alten Fläche wandert.
    pub(super) fn parting(&self, a: &Id<Face>, b: &Id<Face>) -> Option<Surface> {
        if a != b {
            return None;
        }
        let (origin, normal) = match &self.shape {
            Shape::Plane {
                pivot,
                along,
                outward,
                ..
            } => (*pivot, along.cross(*outward)),
            Shape::Round { old, .. } => (old.frame().origin, old.frame().z),
        };
        Some(Surface::Plane {
            frame: Frame::from_origin_normal(origin, normal.try_normalize()?),
        })
    }
}

/// Flächen neigen. Alles oder nichts: Lässt sich eine nicht neigen, bleibt der Körper, wie er ist.
///
/// Rundungen zwischen den geneigten Flächen folgen ihnen mit ihrem Radius. Wo das nicht reicht,
/// entstehen sie an den neuen Kanten neu ([`Sharp`]): wenn sie sonst nicht passten, an einer
/// Trennfuge (dort würden sie zu Kegeln) und bei Fasen (sie blieben liegen).
pub fn taper_faces(
    solid: &Solid,
    req: &TaperRequest<'_>,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let sharp = |s: &Sharp, faces: &[Id<Face>]| match moved_to(s, solid, req, faces, tol) {
        Some(req) => taper_faces(&s.solid, &req, tol, cancel),
        None => Err(FaceOpError::RoundTooBig),
    };
    if let Some(got) = change_skins(solid, &req.faces, tol, &sharp) {
        return got;
    }
    check_input(solid, &req.faces)?;
    check_round(solid)?;
    let details = Details::find(solid, tol);
    let faces = leaning(solid, &details, &req.faces);
    if faces.is_empty() {
        return Err(FaceOpError::TaperSurface);
    }
    let mut cones = false;
    let direct = taper_directly(solid, &details, &faces, req, &mut cones, tol, cancel);
    let flat = |f: &Id<Face>| faces.contains(f);
    let cut = details.without_drawn_chamfers(solid);
    let strips = solid.faces.iter().any(|(id, _)| {
        matches!(cut.get(id), Some(Detail::Chamfer { supports, .. }) if supports.iter().any(flat))
    });
    if direct.is_ok() && !cones && !strips {
        return direct;
    }
    [Reach::Edges, Reach::All]
        .into_iter()
        .find_map(|reach| taper_sharp(solid, &details, &faces, req, reach, tol, cancel))
        .map_or(direct, Ok)
}

/// Die Anfrage für den scharfen Körper; `None`: Eine ihrer Kanten ist mit einer Rundung
/// verschwunden.
fn moved_to<'a>(
    sharp: &Sharp,
    solid: &Solid,
    req: &TaperRequest<'a>,
    faces: &[Id<Face>],
    tol: &Tolerance,
) -> Option<TaperRequest<'a>> {
    let mut req = req.clone();
    req.faces = faces.to_vec();
    if let TaperKind::Fixed { edges, .. } | TaperKind::Moving { edges, .. } = &mut req.kind {
        for e in edges {
            *e = sharp.edge(solid, *e, tol)?;
        }
    }
    if let TaperKind::Moving { fixed, .. } = &mut req.kind {
        for e in fixed {
            *e = sharp.edge(solid, *e, tol)?;
        }
    }
    Some(req)
}

/// Neigt die Flächen des Körpers ohne seine Rundungen und rundet die neuen Kanten. `None`: So geht
/// es nicht.
fn taper_sharp(
    solid: &Solid,
    details: &Details,
    faces: &[Id<Face>],
    req: &TaperRequest<'_>,
    reach: Reach,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Option<Vec<Solid>> {
    let sharp = Sharp::new(solid, details, faces, reach, tol, cancel)?;
    let own: Vec<Id<Face>> = faces
        .iter()
        .map(|f| sharp.face(*f))
        .collect::<Option<_>>()?;
    let req = moved_to(&sharp, solid, req, &own, tol)?;
    let details = Details::find(&sharp.solid, tol);
    let leant = taper_directly(&sharp.solid, &details, &own, &req, &mut false, tol, cancel);
    match &leant.ok()?[..] {
        [body] => Some(vec![sharp.round_again(body, tol)?]),
        _ => None,
    }
}

/// Neigt die Flächen; Rundungen folgen ihnen. `cones`: An der Trennfuge wurden Eckrundungen zu
/// Kegeln.
fn taper_directly(
    solid: &Solid,
    details: &Details,
    faces: &[Id<Face>],
    req: &TaperRequest<'_>,
    cones: &mut bool,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    let pull = req.pull.normalize();
    let (cutters, edges): (_, &[Id<Edge>]) = match &req.kind {
        TaperKind::Plane {
            frame,
            mode,
            sides: TaperSides::One(angle),
        } => {
            let mut tilts = HashMap::new();
            for f in faces.iter().copied() {
                let tilt = Tilt::new(solid, f, pull, Hinge::Height(frame.origin))?;
                tilts.insert(f, tilt.turned(*angle, *mode));
            }
            return lean(solid, tilts, Vec::new(), tol, cancel);
        }
        TaperKind::Plane { frame, .. } => (
            vec![FaceCutter::Surface {
                cutter: Cutter::Plane(*frame),
                extend: true,
            }],
            &[],
        ),
        TaperKind::Fixed { cutters, edges, .. } | TaperKind::Moving { cutters, edges, .. } => {
            (cutters.clone(), edges)
        }
    };
    let beside = matches!(req.kind, TaperKind::Plane { .. });
    let mut parts = Parts::cut(solid, details, faces, &cutters, beside, tol, cancel)?;
    parts.join_across(solid, edges, tol);
    let mut tilts: HashMap<Id<Face>, Tilt> = HashMap::new();
    for (old, pieces) in &parts.groups {
        // Rundungen, denen eine Stützfläche stehen bleibt, folgen ihren Nachbarn.
        let round = details.is_round(*old);
        if round && !leans_whole(solid, details, *old, faces, pull) {
            continue;
        }
        *cones |= round;
        let hinge = match &req.kind {
            TaperKind::Plane { frame, .. } => Hinge::Height(frame.origin),
            _ => match parts.hinge(solid, *old, pieces, edges, tol) {
                Ok(h) => h,
                Err(_) if round => continue,
                Err(e) => return Err(e),
            },
        };
        let mut above = Vec::new();
        let mut below = Vec::new();
        for f in pieces {
            let t = Tilt::new(&parts.solid, *f, pull, hinge)?;
            if t.height(inner_point(&parts.solid, *f, tol)?) > 0.0 {
                above.push((*f, t));
            } else {
                below.push((*f, t));
            }
        }
        match &req.kind {
            TaperKind::Plane { mode, sides, .. } => {
                turn_sides(&mut above, &mut below, *sides, *mode);
            }
            TaperKind::Fixed { sides, .. } => {
                turn_sides(&mut above, &mut below, *sides, TaperMode::Relative);
            }
            TaperKind::Moving {
                angle, side, fixed, ..
            } => {
                let fixed: Vec<&Curve> = fixed
                    .iter()
                    .filter_map(|e| solid.edges.get(*e))
                    .map(|e| &e.curve)
                    .collect();
                let ends = Ends {
                    solid: &parts.solid,
                    fixed: &fixed,
                    tol,
                };
                move_parting(&mut above, &mut below, *angle, *side, &ends)?;
            }
        }
        tilts.extend(above);
        tilts.extend(below);
    }
    if tilts.values().all(Tilt::still) {
        return Ok(vec![parts.solid]);
    }
    lean(&parts.solid, tilts, parts.from, tol, cancel)
}

type Side = [(Id<Face>, Tilt)];

/// Fuge fest: Oben kommt der Winkel dazu, unten in Gegenrichtung.
fn turn_sides(above: &mut Side, below: &mut Side, sides: TaperSides, mode: TaperMode) {
    let (up, down) = match sides {
        TaperSides::One(a) => (a, None),
        TaperSides::Two(a, b) => (a, Some(b)),
    };
    for (_, t) in above {
        *t = t.clone().turned(up, mode);
    }
    for (_, t) in below {
        if let Some(a) = down {
            *t = t.clone().turned(-a, mode);
        }
    }
}

/// Außenkanten der Stücke.
struct Ends<'a> {
    solid: &'a Solid,
    fixed: &'a [&'a Curve],
    tol: &'a Tolerance,
}

impl Ends<'_> {
    /// Abstand der Kante, die am weitesten von der Fuge weg liegt, und ob sie fest sein soll. Sie
    /// muss parallel zur Fuge laufen.
    fn of(&self, pieces: &Side) -> Result<Option<(f64, bool)>, FaceOpError> {
        let gap = self.tol.linear * 10.0;
        let mut best: Option<(f64, bool)> = None;
        for (f, t) in pieces {
            let face = &self.solid.faces[*f];
            let edges = face
                .outer
                .half_edges
                .iter()
                .chain(face.inner.iter().flat_map(|l| &l.half_edges));
            let mut own: Option<(f64, bool, bool)> = None;
            for h in edges {
                let e = &self.solid.edges[h.edge];
                let at = |x: f64| e.curve.point(e.t0 + (e.t1 - e.t0) * x);
                let heights = [0.0, 0.25, 0.5, 0.75, 1.0].map(|x| t.height(at(x)));
                let far = heights.iter().copied().fold(
                    0.0,
                    |a: f64, b| {
                        if b.abs() > a.abs() { b } else { a }
                    },
                );
                let level = heights.iter().all(|x| (x - far).abs() <= gap);
                let fixed = level
                    && self
                        .fixed
                        .iter()
                        .any(|c| c.point(c.project(at(0.5))).distance(at(0.5)) <= gap);
                let better = own.is_none_or(|(h, l, _)| {
                    far.abs() > h.abs() + gap || level && !l && far.abs() > h.abs() - gap
                });
                if better {
                    own = Some((far, level, fixed));
                } else if let Some(o) = &mut own
                    && level
                    && (far - o.0).abs() <= gap
                {
                    o.2 |= fixed;
                }
            }
            let Some((far, true, fixed)) = own else {
                return Err(FaceOpError::TaperNotParallel);
            };
            match &mut best {
                None => best = Some((far, fixed)),
                Some(b) if (b.0 - far).abs() <= gap => b.1 |= fixed,
                Some(_) => return Err(FaceOpError::TaperNotParallel),
            }
        }
        Ok(best)
    }
}

/// Fuge verschieben. Um die Außenkante in Höhe `h` geneigt, wandert die Fuge um
/// `h·(tan a − tan a₀)` nach außen; eine folgende Seite läuft von dort zur alten Außenkante.
fn move_parting(
    above: &mut Side,
    below: &mut Side,
    angle: f64,
    side: MovingSide,
    ends: &Ends<'_>,
) -> Result<(), FaceOpError> {
    let (up, down) = (ends.of(above)?, ends.of(below)?);
    let drives = |end: Option<(f64, bool)>, wanted: MovingSide| {
        // Bei einer einzelnen Seite bleibt deren Außenkante ohnehin liegen.
        end.filter(|(_, fixed)| side == wanted || side == MovingSide::Both && !fixed)
    };
    let (lead_up, lead_down) = (
        drives(up, MovingSide::Above),
        drives(down, MovingSide::Below),
    );
    let way = |pieces: &Side, end: Option<(f64, bool)>, angle: f64| {
        let (h, _) = end?;
        let from = pieces.first()?.1.from;
        Some(h * ((from + angle).tan() - from.tan()))
    };
    let ways = [way(above, lead_up, angle), way(below, lead_down, -angle)];
    let shift = ways
        .into_iter()
        .flatten()
        .reduce(|a, b| if b.abs() > a.abs() { b } else { a });
    let Some(shift) = shift else {
        return Err(
            if side == MovingSide::Both && (up.is_some() || down.is_some()) {
                FaceOpError::Unsupported(tr!("kernel-face-op-taper-both-fixed"))
            } else {
                FaceOpError::TaperCut
            },
        );
    };
    let sides: [(&mut Side, _, _, f64); 2] = [
        (above, up, lead_up, angle),
        (below, down, lead_down, -angle),
    ];
    for (pieces, end, lead, angle) in sides {
        for (_, t) in pieces {
            t.shift = shift;
            t.to = match (lead, end) {
                (Some(_), _) => t.from + angle,
                (None, Some((h, _))) => (t.from.tan() + shift / h).atan(),
                (None, None) => t.from,
            };
        }
    }
    Ok(())
}

/// Der an der Fuge geteilte Körper.
struct Parts {
    solid: Solid,
    /// Je Fläche von `solid` die alte Fläche.
    from: Vec<Id<Face>>,
    /// Alte Flächen und ihre Stücke.
    groups: Vec<(Id<Face>, Vec<Id<Face>>)>,
    /// Gemeinsame Kanten zweier Stücke derselben Fläche.
    seams: Vec<(Id<Face>, Curve)>,
}

impl Parts {
    /// `beside`: Das Werkzeug darf an allen Flächen vorbeigehen; dann bleiben sie ganz.
    fn cut(
        solid: &Solid,
        details: &Details,
        faces: &[Id<Face>],
        cutters: &[FaceCutter<'_>],
        beside: bool,
        tol: &Tolerance,
        cancel: Option<&AtomicBool>,
    ) -> Result<Parts, FaceOpError> {
        let follows = |id: &Id<Face>| {
            details.is_round(*id)
                && details
                    .get(*id)
                    .is_some_and(|d| d.supports().iter().any(|f| faces.contains(f)))
        };
        let rounds = solid.faces.iter().map(|(id, _)| id).filter(follows);
        let all: Vec<Id<Face>> = faces.iter().copied().chain(rounds).collect();
        let whole = || {
            let from = solid.faces.iter().map(|(id, _)| id).collect();
            (solid.clone(), from)
        };
        let (solid, from): (Solid, Vec<Id<Face>>) = if cutters.is_empty() {
            whole()
        } else {
            match split_faces(solid, &all, cutters, tol, cancel) {
                Ok(cut) => (cut.solid, cut.from),
                Err(FaceOpError::NoIntersection) if beside => whole(),
                Err(e) => return Err(e),
            }
        };
        let groups = all
            .iter()
            .map(|old| {
                let own = solid.faces.iter().map(|(id, _)| id);
                (*old, own.filter(|f| from[f.index()] == *old).collect())
            })
            .collect();
        let seams = edge_uses(&solid)
            .iter()
            .enumerate()
            .filter_map(|(i, u)| {
                let [(a, ..), (b, ..)] = u[..] else {
                    return None;
                };
                let old = from[a.index()];
                (a != b && old == from[b.index()])
                    .then(|| (old, solid.edges[solid.edges.nth(i)].curve.clone()))
            })
            .collect();
        Ok(Parts {
            solid,
            from,
            groups,
            seams,
        })
    }

    /// Liegen an einer gewählten Kante zwei Stücke desselben Trägers, gelten sie als Geschwister,
    /// auch wenn nur eins davon gewählt ist.
    fn join_across(&mut self, old: &Solid, edges: &[Id<Edge>], tol: &Tolerance) {
        for e in edges.iter().filter_map(|e| old.edges.get(*e)) {
            let mid = e.curve.point(0.5 * (e.t0 + e.t1));
            for (i, u) in edge_uses(&self.solid).iter().enumerate() {
                let [(a, ..), (b, ..)] = u[..] else { continue };
                let c = &self.solid.edges[self.solid.edges.nth(i)];
                let q = c.curve.point(c.curve.project(mid));
                let on = q.distance(mid) <= tol.linear * 10.0;
                let surface = |f: Id<Face>| &self.solid.faces[f].surface;
                if on && a != b && same_place(surface(a), surface(b)) {
                    self.from[b.index()] = self.from[a.index()];
                }
            }
        }
    }

    /// Die Drehlinie der alten Fläche `old`: ihre Fugen und die gewählten Kanten an ihr. Alle
    /// müssen auf einer Geraden oder auf einem Kreis um die Achse liegen.
    fn hinge(
        &self,
        solid: &Solid,
        old: Id<Face>,
        pieces: &[Id<Face>],
        edges: &[Id<Edge>],
        tol: &Tolerance,
    ) -> Result<Hinge, FaceOpError> {
        let gap = tol.linear * 10.0;
        let uses = edge_uses(solid);
        let chosen = edges
            .iter()
            .filter(|e| {
                uses.get(e.index())
                    .is_some_and(|u| u.iter().any(|x| x.0 == old))
            })
            .map(|e| &solid.edges[*e].curve);
        let own = self.seams.iter().filter(|(f, _)| *f == old).map(|(_, c)| c);
        let surface = &self.solid.faces[*pieces.first().ok_or(FaceOpError::TaperCut)?].surface;
        let mut found: Option<Hinge> = None;
        for c in own.chain(chosen) {
            let next = match (surface, c) {
                (Surface::Plane { .. }, Curve::Line { origin, dir }) => Hinge::Line {
                    at: *origin,
                    along: *dir,
                },
                (
                    Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. },
                    Curve::Circle { frame: c, .. },
                ) if frame.z.cross(c.z).length() <= tol.angular => Hinge::Height(c.origin),
                _ => return Err(FaceOpError::TaperCut),
            };
            let same = match (&found, &next) {
                (None, _) => true,
                (Some(Hinge::Line { at: p, along: d }), Hinge::Line { at: q, along: e }) => {
                    d.cross(*e).length() <= tol.angular && (*q - *p).cross(*d).length() <= gap
                }
                (Some(Hinge::Height(p)), Hinge::Height(q)) => p.distance(*q) <= gap,
                _ => false,
            };
            if !same {
                return Err(FaceOpError::TaperCut);
            }
            found = found.or(Some(next));
        }
        found.ok_or(FaceOpError::TaperCut)
    }
}

/// Steht die Rundung in Zugrichtung und neigen sich alle ihre Stützflächen? Dann wird sie zum
/// Kegel: Nur so passen ihre Stücke an der Fuge genau aneinander.
fn leans_whole(
    solid: &Solid,
    details: &Details,
    round: Id<Face>,
    faces: &[Id<Face>],
    pull: DVec3,
) -> bool {
    let along = matches!(&solid.faces[round].surface,
        Surface::Cylinder { frame, .. } if frame.z.cross(pull).length() <= ALONG);
    along
        && details
            .get(round)
            .is_some_and(|d| d.supports().iter().all(|f| faces.contains(f)))
}

/// Die Flächen, die sich wirklich neigen. Rundungen folgen ihren Stützflächen; ist nur eine
/// Rundung gewählt, sind das ihre Stützflächen. Glatt anschließende gewölbte Flächen (Langloch)
/// neigen sich mit; Stücke derselben Ebene hängen dagegen nicht zusammen.
fn leaning(solid: &Solid, details: &Details, chosen: &[Id<Face>]) -> Vec<Id<Face>> {
    let (rounds, mut todo): (Vec<_>, Vec<_>) =
        chosen.iter().copied().partition(|f| details.is_round(*f));
    for r in rounds {
        let supports = details.get(r).map_or(&[][..], Detail::supports);
        if !supports.iter().any(|f| todo.contains(f)) {
            todo.extend(supports);
        }
    }
    let flat = |f: Id<Face>| matches!(solid.faces[f].surface, Surface::Plane { .. });
    let mut out: Vec<Id<Face>> = Vec::new();
    while let Some(f) = todo.pop() {
        if details.is_round(f) || out.contains(&f) {
            continue;
        }
        todo.extend(
            details
                .smooth_neighbours(f)
                .filter(|g| !(flat(f) && flat(*g))),
        );
        out.push(f);
    }
    out
}

/// Baut den Körper mit den geneigten Trägern. `siblings`: je Fläche die Fläche, aus der sie
/// geteilt wurde.
fn lean(
    solid: &Solid,
    tilts: HashMap<Id<Face>, Tilt>,
    siblings: Vec<Id<Face>>,
    tol: &Tolerance,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Solid>, FaceOpError> {
    if tilts.values().any(|t| t.to.abs() >= STEEPEST) {
        return Err(FaceOpError::Unsupported(tr!("kernel-face-op-taper-steep")));
    }
    if tilts.values().all(Tilt::still) {
        return Ok(vec![solid.clone()]);
    }
    let details = Details::find(solid, tol);
    let mut moved: Vec<_> = tilts.keys().copied().collect();
    moved.sort_by_key(|f| f.index());
    let mut path = EditPath::new(solid, &details, moved, Motion::Tilt(tilts));
    path.siblings = siblings;
    path.check_details()?;
    let hull = Hull::new(solid, &path, tol)?;
    let body = fill(&hull, tol, cancel)?.ok_or(FaceOpError::Vanished)?;
    // Laufen gegenüberliegende Seiten vor dem Ende zusammen, liegt hinter der Spitze noch ein
    // umgestülptes Stück: neben einem Körper Material, unter einer Tasche ein Hohlraum.
    let straight = |faces: &&Vec<Id<Face>>| !hull.turned(&copy_shells(&body, &[*faces]), tol);
    // Beides berührt den Rest höchstens in der Spitze und ist darum eine eigene Haut.
    let skins: Vec<_> = body
        .shells
        .iter()
        .flat_map(|s| shell_skins(&body, &s.faces))
        .collect();
    let kept: Vec<_> = skins.iter().filter(straight).collect();
    if kept.is_empty() {
        return Err(FaceOpError::Vanished);
    }
    if kept.len() == skins.len() {
        return Ok(split_lumps(&body, tol));
    }
    Ok(split_lumps(&copy_shells(&body, &kept), tol))
}
