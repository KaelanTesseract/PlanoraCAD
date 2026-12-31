//! Werkzeugkörper der Bohrung (TP 11): Lage und Richtung je Punkt, Länge und der Drehkörper des
//! Profils aus `hole_profile`. Abgezogen wird über `combine`, wie beim Drehen.

use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, BoolOp, Curve, Face, FaceTag, Id, Kernel, ProfileLoop, Segment, Solid, revolve,
};
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};

use std::collections::HashSet;

use crate::combine::body_bounds;
use crate::compute::{checked, input_sketch};
use crate::error::{FeatureError, HoleFault};
use crate::extrude_options::Participants;
use crate::hole::{
    HoleEdge, HoleExtent, HoleFeature, HoleKey, HolePlacement, HolePoint, HoleTap, KeptPoint,
    MAX_HOLE_POINTS,
};
use crate::hole_profile::{HoleProfile, HoleShape, HoleZone, ProfileInput, hole_profile};
use crate::hole_target::{Floor, OVERLONG, Target, resolve_target};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use crate::pattern::home::Home;
use crate::planes::{
    PARALLEL_SIN, PlaneBase, base_turn_normal, resolve_plane_base, resolve_point,
    sketch_turn_normal,
};
use crate::points::{center, curve_center, straight_edge};
use crate::refs::{EdgeRef, FaceRef, first_face, resolve_edge, resolve_face};
use crate::ucs::face_normal;

/// So weit ragt eine Bohrung „Alle“ über die ferne Hülle der Körper hinaus (mm).
const ALL_OVERSHOOT: f64 = 1.0;

/// Bis hierhin gelten zwei Flächen als gleich flach zur Platzierungsebene bzw. eine als senkrecht.
pub(crate) const SAME_SLOPE: f64 = 1e-6;

/// Lage einer Bohrung.
struct Placed {
    key: HoleKey,
    /// Ursprung in der Platzierungsebene, z in Bohrrichtung.
    frame: Frame,
    /// Tiefe des Ziels auf der Bohrachse bei „Bis“, sonst `None`.
    to_depth: Option<f64>,
}

/// Eine Bohrung mit Lage und Profil, noch ohne Werkzeugkörper.
pub(crate) struct Drill {
    pub key: HoleKey,
    /// Ursprung in der Platzierungsebene, z in Bohrrichtung.
    pub frame: Frame,
    pub profile: HoleProfile,
    /// Bohrtiefe bis zur Schulter, bei einem Boden aus der Zielfläche bis zu dessen flachster
    /// Stelle; `None` bei „Alle“ (geht durch).
    pub shoulder: Option<f64>,
    /// Zielfläche von „Bis“, die der Boden ist; das Profil ist dann überlang.
    pub floor: Option<Floor>,
}

/// Alle Bohrungen eines Features.
pub(crate) struct Drills {
    /// In der Reihenfolge der Auswahl.
    pub all: Vec<Drill>,
    /// So viele gewählte Skizzenpunkte gibt es nicht mehr.
    pub lost: Lost,
}

pub(crate) fn fault(kind: HoleFault, text: String) -> FeatureError {
    FeatureError::Hole(kind, text)
}

pub(crate) fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

/// Lage und Bohrrichtung je Bohrung; `key` ist die Nummer aus der Flächenrolle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleAxis {
    pub key: HoleKey,
    /// Punkt in der Platzierungsebene; ab hier zählt die Tiefe.
    pub origin: DVec3,
    /// Bohrrichtung (Länge 1), „Richtung umkehren“ und die Umkehr zum Ziel von „Bis“ schon
    /// eingerechnet.
    pub dir: DVec3,
}

/// Die Bohrachsen von `h` in der Reihenfolge der Auswahl; `visible` sind die Körper vor dem
/// Feature. Dieselbe Rechnung wie für die Werkzeugkörper ([`placed`]). „Alle“ liefert auch
/// Punkte, vor denen kein Körper liegt; gelöschte Skizzenpunkte fehlen.
pub fn hole_axes(
    doc: &Document,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Vec<HoleAxis>, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let (all, ..) = placed(doc, h, &solids, &doc.kernel.tolerance, &Home::default())?;
    Ok(all
        .into_iter()
        .map(|p| HoleAxis {
            key: p.key,
            origin: p.frame.origin,
            dir: p.frame.z,
        })
        .collect())
}

/// Lage, Richtung und bei „Bis“ die Tiefe jeder Bohrung, in der Reihenfolge der Auswahl. Einzige
/// Stelle, die das rechnet. Gebohrt wird gegen die Normale der Platzierungsebene, wie Fusion sie
/// sieht, mit `flip` umgekehrt. Bei „Bis“ bestimmt allein das Ziel die Richtung: `flip` wirkt
/// nicht, und liegt das Ziel nur dahinter, dreht die Bohrung um. Dazu das aufgelöste Ziel und die
/// Zahl der gelöschten Skizzenpunkte.
fn placed(
    doc: &Document,
    h: &HoleFeature,
    solids: &[&Solid],
    tol: &Tolerance,
    home: &Home,
) -> Result<(Vec<Placed>, Option<Target>, Lost), FeatureError> {
    h.check()?;
    let target = match &h.extent {
        HoleExtent::To { target } => Some(resolve_target(doc, target, solids, tol, home)?),
        _ => None,
    };
    let (starts, lost) = starts(doc, h, solids, tol)?;
    let all = starts
        .into_iter()
        .map(|s| {
            let mut z = if h.flip && target.is_none() {
                s.normal
            } else {
                -s.normal
            };
            let mut to_depth = None;
            if let Some(target) = &target {
                let t = target.depth_on_axis(s.origin, z, tol)?;
                if t < 0.0 {
                    z = -z;
                }
                to_depth = Some(t.abs());
            }
            Ok(Placed {
                key: s.key,
                frame: Frame {
                    origin: s.origin,
                    x: s.x,
                    y: z.cross(s.x),
                    z,
                },
                to_depth,
            })
        })
        .collect::<Result<_, FeatureError>>()?;
    Ok((all, target, lost))
}

/// Ansatzpunkt einer Bohrung; `x` liegt in der Platzierungsebene, `normal` ist ihre Normale.
struct Start {
    key: HoleKey,
    origin: DVec3,
    x: DVec3,
    normal: DVec3,
}

/// Gewählte Skizzenpunkte, die es nicht mehr gibt.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lost {
    /// Ohne gemerkte Lage: Ihre Bohrung fehlt.
    pub missing: usize,
    /// Mit gemerkter Lage: Ihre Bohrung bleibt dort stehen ([`HoleFeature::kept`]).
    pub kept: usize,
}

/// Die Ansatzpunkte und die Zahl der gewählten Skizzenpunkte, die es nicht mehr gibt. Bleibt keine
/// Bohrung übrig, ist das ein Fehler.
fn starts(
    doc: &Document,
    h: &HoleFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(Vec<Start>, Lost), FeatureError> {
    let points = match &h.placement {
        HolePlacement::AtPoint {
            plane,
            point,
            edges,
        } => {
            let f = resolve_plane_base(doc, plane, solids, tol)?;
            let p = plane_point(doc, plane, &f, point, edges, solids, tol)?;
            let start = Start {
                key: HoleKey::Single,
                origin: f.point_2d(p),
                x: f.x,
                normal: base_turn_normal(doc, plane, &f, solids, tol),
            };
            return Ok((vec![start], Lost::default()));
        }
        HolePlacement::FromSketch(points) => points,
    };
    if points.is_empty() {
        return Err(invalid(tr!("hole-error-no-point")));
    }
    if points.len() > MAX_HOLE_POINTS {
        return Err(invalid(tr!(
            "hole-error-too-many-points",
            n = points.len().to_string(),
            max = MAX_HOLE_POINTS.to_string()
        )));
    }
    let mut out = Vec::with_capacity(points.len());
    let mut lost = Lost::default();
    let mut seen = HashSet::with_capacity(points.len());
    for (sketch, point) in points {
        // Derselbe Punkt zweimal gewählt gibt eine Bohrung.
        if !seen.insert((*sketch, *point)) {
            continue;
        }
        let sk = input_sketch(doc, *sketch)?;
        let p = match sk.point_xyz(*point) {
            Ok(p) => p,
            Err(_) => {
                let place = |k: &&KeptPoint| (k.sketch, k.point) == (*sketch, *point);
                let Some(k) = h.kept.iter().find(place) else {
                    lost.missing += 1;
                    continue;
                };
                lost.kept += 1;
                k.at
            }
        };
        let f = sk.frame();
        out.push(Start {
            key: HoleKey::Sketch {
                sketch: *sketch,
                point: *point,
            },
            origin: f.point(p.x, p.y, p.z),
            x: f.x,
            normal: sketch_turn_normal(doc, *sketch, f, solids, tol),
        });
    }
    if out.is_empty() {
        return Err(invalid(tr!("feature-plane-point-missing")));
    }
    Ok((out, lost))
}

/// Punkt „An Punkt“ in Koordinaten der Platzierungsebene `plane` mit dem Rahmen `f`. Jede
/// Bezugskante schiebt den gemerkten Punkt quer zu ihr auf ihren Abstand; auf welcher Seite,
/// steht in [`HoleEdge`] und hängt nicht am Punkt.
fn plane_point(
    doc: &Document,
    plane: &PlaneBase,
    f: &Frame,
    point: &HolePoint,
    edges: &[HoleEdge],
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec2, FeatureError> {
    let p = raw_point(doc, f, point, solids, tol)?;
    if edges.len() > 2 {
        return Err(invalid(tr!("hole-error-edges-count")));
    }
    // Je Bezugskante die Gerade n·q = c, auf der die Bohrung liegt.
    let mut lines = Vec::with_capacity(edges.len());
    for e in edges {
        let (n, at) = edge_line(plane, f, &e.edge, solids, tol)?;
        let d = if e.opposite { -e.distance } else { e.distance };
        lines.push((n, at + d));
    }
    match lines[..] {
        [] => Ok(p),
        [(n, c)] => Ok(p + n * (c - n.dot(p))),
        [(n1, c1), (n2, c2), ..] => {
            let det = n1.perp_dot(n2);
            if det.abs() <= tol.angular.max(PARALLEL_SIN) {
                return Err(invalid(tr!("hole-error-edges-parallel")));
            }
            Ok(DVec2::new(c1 * n2.y - c2 * n1.y, c2 * n1.x - c1 * n2.x) / det)
        }
    }
}

/// Anteile von `v` in der Ebene von `f`.
fn flat(f: &Frame, v: DVec3) -> DVec2 {
    DVec2::new(v.dot(f.x), v.dot(f.y))
}

/// Der gemerkte Punkt ohne Bezugskanten; ein Bezug neben der Ebene wird senkrecht auf sie gelegt.
fn raw_point(
    doc: &Document,
    f: &Frame,
    point: &HolePoint,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec2, FeatureError> {
    let p = match point {
        HolePoint::Free(p) => return Ok(*p),
        HolePoint::At(r) => resolve_point(doc, r, solids, tol)?,
        HolePoint::Center(c) => center(doc, c, solids, tol)?,
        HolePoint::EdgeMid(e) => edge_mid(e, solids, tol)?,
    };
    Ok(flat(f, p - f.origin))
}

/// Bezugskante mit dem Abstand und der Seite, die `point` auf der Platzierungsebene `plane` jetzt
/// hat (Startwert für das Fenster); `visible` sind die Körper vor dem Feature. Der Abstand ist nie
/// negativ; liegt der Punkt auf der Kante, gilt die Innenseite.
///
/// Innenseite einer Kante der Platzierungsfläche ist die Seite, auf der die Fläche liegt, am
/// Außenrand wie am Rand eines Lochs. Gehört die Kante nicht zu ihr oder ist die Platzierung keine
/// Körperfläche, zählt von den beiden Flächen der Kante die, die von der Kante aus flacher zur
/// Platzierungsebene verläuft (gleich flach: `EdgeRef::a`). Stehen beide senkrecht auf der Ebene,
/// ist innen gegen die Außennormale von `EdgeRef::a`, also ins Material.
pub fn hole_edge_at(
    doc: &Document,
    plane: &PlaneBase,
    point: &HolePoint,
    edge: EdgeRef,
    visible: &[BodyRef],
) -> Result<HoleEdge, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let tol = &doc.kernel.tolerance;
    let f = resolve_plane_base(doc, plane, &solids, tol)?;
    let p = raw_point(doc, &f, point, &solids, tol)?;
    let (n, at) = edge_line(plane, &f, &edge, &solids, tol)?;
    let side = n.dot(p) - at;
    Ok(HoleEdge {
        edge,
        distance: side.abs(),
        opposite: side < -tol.linear,
    })
}

/// Fußpunkte des Punkts `at` (Welt, in der Platzierungsebene) auf den Bezugskanten `edges`: dort
/// endet die Maßlinie jedes Abstands. `None` für eine Kante, die sich nicht auflösen lässt.
pub fn hole_edge_feet(
    doc: &Document,
    plane: &PlaneBase,
    at: DVec3,
    edges: &[HoleEdge],
    visible: &[BodyRef],
) -> Vec<Option<DVec3>> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let tol = &doc.kernel.tolerance;
    let Ok(f) = resolve_plane_base(doc, plane, &solids, tol) else {
        return vec![None; edges.len()];
    };
    let p = flat(&f, at - f.origin);
    let foot = |e: &HoleEdge| {
        let (n, c) = edge_line(plane, &f, &e.edge, &solids, tol).ok()?;
        let q = p - n * (n.dot(p) - c);
        Some(f.point(q.x, q.y, 0.0))
    };
    edges.iter().map(foot).collect()
}

/// Gerade n·q = c einer Bezugskante in der Platzierungsebene; `n` hat die Länge 1 und zeigt zur
/// Innenseite (Regel bei [`hole_edge_at`]).
fn edge_line(
    plane: &PlaneBase,
    f: &Frame,
    edge: &EdgeRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(DVec2, f64), FeatureError> {
    let found = resolve_edge(solids, edge, tol)?;
    let solid = solids[found.body];
    let (a, dir) = straight_edge(solid, found.edge)?;
    if dir.dot(f.z).abs() > tol.angular.max(PARALLEL_SIN) {
        return Err(invalid(tr!("hole-error-edge-tilted")));
    }
    let end = &solid.edges[found.edge].end;
    let mid = (a + solid.vertices[*end].point) / 2.0;
    // Von der Kante in die Fläche hinein: Schleifen haben die Fläche links, von außen gesehen.
    let into = |face: Id<Face>| {
        let x = &solid.faces[face];
        let forward = std::iter::once(&x.outer)
            .chain(&x.inner)
            .flat_map(|l| &l.half_edges)
            .find(|h| h.edge == found.edge)?
            .forward;
        let along = if forward { dir } else { -dir };
        Some(flat(f, face_normal(solid, face, mid).cross(along)))
    };
    let own = match plane {
        PlaneBase::Face(r) => {
            let p = resolve_face(solids, r, tol)?;
            (p.body == found.body).then_some(p.face).and_then(into)
        }
        _ => None,
    };
    let inside = match own {
        Some(v) => v,
        None => {
            let side = |r: &FaceRef| first_face(solid, found.edge, r).and_then(into);
            let va = side(&edge.a).unwrap_or(DVec2::ZERO);
            let vb = side(&edge.b).unwrap_or(DVec2::ZERO);
            let best = if vb.length() > va.length() + SAME_SLOPE {
                vb
            } else {
                va
            };
            if best.length() > SAME_SLOPE {
                best
            } else {
                first_face(solid, found.edge, &edge.a)
                    .map_or(best, |x| -flat(f, face_normal(solid, x, mid)))
            }
        }
    };
    let n = flat(f, dir).normalize().perp();
    let n = if n.dot(inside) < 0.0 { -n } else { n };
    Ok((n, n.dot(flat(f, a - f.origin))))
}

/// Mitte einer geraden Kante, bei einer runden die Mitte ihres Kreises.
fn edge_mid(e: &EdgeRef, solids: &[&Solid], tol: &Tolerance) -> Result<DVec3, FeatureError> {
    let found = resolve_edge(solids, e, tol)?;
    let solid = solids[found.body];
    let edge = &solid.edges[found.edge];
    if let Curve::Line { .. } = edge.curve {
        return Ok((solid.vertices[edge.start].point + solid.vertices[edge.end].point) / 2.0);
    }
    curve_center(&edge.curve).ok_or_else(|| invalid(tr!("hole-error-edge-mid")))
}

/// Hülle des bewegten Quaders `b`.
fn moved_box((lo, hi): (DVec3, DVec3), m: &DMat4) -> (DVec3, DVec3) {
    if *m == DMat4::IDENTITY {
        return (lo, hi);
    }
    let corner = |i: u32| {
        let pick = |k: u32, a: f64, b: f64| if i >> k & 1 == 0 { a } else { b };
        m.transform_point3(DVec3::new(
            pick(0, lo.x, hi.x),
            pick(1, lo.y, hi.y),
            pick(2, lo.z, hi.z),
        ))
    };
    (1..8).fold((corner(0), corner(0)), |(lo, hi), i| {
        (lo.min(corner(i)), hi.max(corner(i)))
    })
}

/// Größte Tiefe der Hüllen `bounds` ab der Ebene von `frame` in Bohrrichtung.
fn far_depth(bounds: &[(DVec3, DVec3)], frame: &Frame) -> f64 {
    bounds
        .iter()
        .map(|(lo, hi)| {
            // Fernste Ecke der Hülle in Richtung z.
            let corner = DVec3::select(frame.z.cmpge(DVec3::ZERO), *hi, *lo);
            (corner - frame.origin).dot(frame.z)
        })
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Marke der Fläche `zone` der Bohrung `key`. Gespeicherter Bezeichner, bleibt deutsch.
fn face_role(key: HoleKey, zone: &str) -> String {
    format!("Bohrung {key} {zone}")
}

/// Die Marke der Flächen, die der Teil `zone` der Bohrung `key` des Features `id` hinterlässt.
pub(crate) fn face_mark(id: FeatureId, key: HoleKey, zone: HoleZone) -> FaceTag {
    FaceTag {
        origin: id.0,
        role: face_role(key, zone_name(zone)),
    }
}

/// Erste Fläche aus [`hole_faces`].
pub(crate) fn hole_face(
    s: &Solid,
    id: FeatureId,
    key: HoleKey,
    zone: Option<HoleZone>,
) -> Option<&Face> {
    hole_faces(s, id, key, zone).next()
}

/// Flächen von `s`, die die Bohrung `key` des Features `id` dort hinterlassen hat; mit `zone` nur
/// die Flächen dieses Teils.
pub(crate) fn hole_faces(
    s: &Solid,
    id: FeatureId,
    key: HoleKey,
    zone: Option<HoleZone>,
) -> impl Iterator<Item = &Face> {
    let wanted = face_role(key, zone.map_or("", zone_name));
    s.faces.iter().map(|(_, f)| f).filter(move |f| {
        f.tag.as_ref().is_some_and(|t| {
            t.origin == id.0
                && match zone {
                    Some(_) => t.role == wanted,
                    None => t.role.starts_with(&wanted),
                }
        })
    })
}

/// Marken aller Flächen, die die Bohrung `d` des Features `id` hinterlässt.
pub(crate) fn drill_marks(id: FeatureId, d: &Drill) -> Vec<FaceTag> {
    let roles = (0..d.profile.zones.len()).map(|i| zone_role(&d.profile, i));
    roles
        .chain([FLOOR])
        .map(|zone| FaceTag {
            origin: id.0,
            role: face_role(d.key, zone),
        })
        .collect()
}

fn zone_name(zone: HoleZone) -> &'static str {
    match zone {
        HoleZone::Wall => "Wand",
        HoleZone::Counterbore | HoleZone::Countersink => "Senkung",
        HoleZone::CounterboreFloor => "Senkboden",
        HoleZone::Taper => "Verjüngung",
        HoleZone::Tip => "Spitze",
    }
}

/// Rolle des Bodens, flach oder aus der Zielfläche. Gespeicherter Bezeichner, bleibt deutsch.
const FLOOR: &str = "Boden";

/// Name der Fläche zur Strecke `i` des Profils. Gespeicherter Bezeichner, bleibt deutsch.
fn zone_role(profile: &HoleProfile, i: usize) -> &'static str {
    match profile.zones[i] {
        Some(zone) => zone_name(zone),
        None if i == 0 => "Deckel",
        None => FLOOR,
    }
}

/// Strecke der Kette aus `count` Strecken zur Fläche mit der Marke `role`; `revolve` nennt die
/// Fläche der Strecke i „Fläche {i + 1}“.
fn segment_of(role: &str, count: usize) -> Option<usize> {
    let n: usize = role.strip_prefix("Fläche ")?.parse().ok()?;
    n.checked_sub(1).filter(|i| *i < count)
}

/// Dreht die Kette `points` (Radius, Tiefe) um die z-Achse von `frame`; `role` nennt die Rolle der
/// Fläche je Strecke. Lässt sich eine Fläche keiner Strecke zuordnen, ist das ein Fehler: Ohne ihren
/// Namen hielte kein Bezug.
pub(crate) fn turned(
    kernel: &AnalyticKernel,
    frame: &Frame,
    points: &[DVec2],
    role: impl Fn(usize) -> String,
) -> Result<Solid, FeatureError> {
    let chain = ProfileLoop {
        start: points[0],
        segments: points[1..]
            .iter()
            .map(|p: &DVec2| Segment::Line { to: *p })
            .collect(),
    };
    let mut solid = revolve(&chain, frame, &kernel.tolerance)
        .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    let faces: Vec<_> = solid.faces.iter().map(|(id, _)| id).collect();
    for f in faces {
        let tag = solid.faces[f].tag.as_mut();
        let Some((tag, i)) =
            tag.and_then(|t| segment_of(&t.role, chain.segments.len()).map(|i| (t, i)))
        else {
            return Err(FeatureError::Kernel(tr!("hole-error-face-name")));
        };
        tag.role = role(i);
    }
    Ok(solid)
}

/// Werkzeugkörper der Bohrung; seine Flächen heißen `Bohrung {key} {Zone}`.
fn tool(kernel: &AnalyticKernel, drill: &Drill) -> Result<Solid, FeatureError> {
    let profile = &drill.profile;
    let role = |i: usize| face_role(drill.key, zone_role(profile, i));
    match &drill.floor {
        Some(floor) => tool_to(kernel, drill, floor),
        None => turned(kernel, &drill.frame, &profile.points, role),
    }
}

/// `frame` um den Winkel `angle` um seine z-Achse gedreht.
fn spun(frame: &Frame, angle: f64) -> Frame {
    let (s, c) = angle.sin_cos();
    Frame {
        x: frame.x * c + frame.y * s,
        y: frame.y * c - frame.x * s,
        ..*frame
    }
}

/// Werkzeugkörper, wenn der Scheitel der Zielfläche das Ende der Senkung gerade berührt. Senkung und
/// Bohrloch als zwei Körper hingen dann nur in einer Linie zusammen, das lässt sich nicht vereinigen.
/// Der ganze Körper der Zielfläche liegt hier hinter der Senkung, also wird das ganze Profil auf
/// einmal gekürzt. Ob der Kernel die Berührung auswerten kann, hängt auch von der Lage der Nähte ab;
/// deshalb mehrere Versuche. `None`, wenn keiner gelingt.
fn tool_touching(
    kernel: &AnalyticKernel,
    drill: &Drill,
    floor: &Floor,
) -> Result<Option<Solid>, FeatureError> {
    /// Drehungen der Naht um die Bohrachse (Grad), nach Messung gewählt.
    const SEAMS: [f64; 3] = [0.0, 15.0, 22.5];
    let profile = &drill.profile;
    let top = profile.wall_start;
    let segments = profile.points.len() - 1;
    let end = profile.points[segments].y;
    let name = |i: usize| {
        if i + 1 == segments {
            OVERLONG.to_string()
        } else {
            face_role(drill.key, zone_role(profile, i))
        }
    };
    let cap = name(0);
    let role = face_role(drill.key, FLOOR);
    let width = profile.radius_at(top);
    for seam in SEAMS {
        let frame = spun(&drill.frame, seam.to_radians());
        let long = turned(kernel, &frame, &profile.points, name)?;
        if let Ok(s) = floor.trim(kernel, &long, &frame, (top, end), width, &cap, &role) {
            return Ok(Some(s));
        }
    }
    Ok(None)
}

/// Schneidet die Zielfläche das Ende der Senkung und ist der Rest des Lochs darunter nicht breiter
/// (mm), bleibt die Senkung allein. Einen so schmalen Rest rechnet der Kernel nicht sicher. Wie tief
/// er ist, hängt von der Neigung ab: bis 45° höchstens 0,05 mm, bei 80° rund 0,3 mm.
const LEAST_BELOW_SINK: f64 = 0.05;

/// Werkzeugkörper, dessen Bohrloch an der Zielfläche `floor` endet. Die Senkung ist ein eigener
/// Körper und wird nie gekürzt; reicht das Ziel nicht unter sie, bleibt sie allein.
fn tool_to(kernel: &AnalyticKernel, drill: &Drill, floor: &Floor) -> Result<Solid, FeatureError> {
    let (profile, frame) = (&drill.profile, &drill.frame);
    let role = |i: usize| face_role(drill.key, zone_role(profile, i));
    let top = profile.wall_start;
    // Punkt, an dem die Senkung in das Bohrloch übergeht; ohne Senkung gibt es ihn nicht.
    let split = profile.sink_end;
    let last = profile.points[profile.points.len() - 1];
    if split.is_some()
        && floor.touches(frame, top, &kernel.tolerance)
        && let Some(whole) = tool_touching(kernel, drill, floor)?
    {
        return Ok(whole);
    }
    let below = floor.hi - top;
    // Breite des Rests quer zur Bohrachse, gemessen an der mittleren Neigung der Zielfläche.
    let width = below / (floor.hi - floor.lo) * 2.0 * profile.radius_at(top);
    let reaches = below > kernel.tolerance.linear
        && (split.is_none() || floor.lo >= top || width > LEAST_BELOW_SINK);

    let sink = match split {
        Some(k) => {
            let mut points = profile.points[..=k].to_vec();
            let flat = matches!(profile.zones[k - 1], Some(HoleZone::CounterboreFloor));
            if flat {
                // Der Senkboden läuft bis zur Achse durch.
                points[k].x = 0.0;
            } else {
                points.push(DVec2::new(0.0, top));
            }
            let role = |i: usize| match profile.zones.get(i) {
                // Nicht „Boden“: Darunter kann noch ein Rest des Lochs mit seinem Boden liegen.
                _ if i == k => face_role(drill.key, zone_name(HoleZone::CounterboreFloor)),
                _ => role(i),
            };
            Some(turned(kernel, frame, &points, role)?)
        }
        None => None,
    };
    let bore = if reaches {
        let from = split.unwrap_or(1);
        let mut points = vec![DVec2::new(0.0, top)];
        points.extend(&profile.points[from..]);
        let segments = points.len() - 1;
        let cap = face_role(drill.key, "Deckel");
        // Strecke 0 ist der Deckel, danach geht es im Profil bei der Strecke `from` weiter.
        let name = |i: usize| match i {
            0 => cap.clone(),
            i if i + 1 == segments => OVERLONG.to_string(),
            i => role(from + i - 1),
        };
        let long = turned(kernel, frame, &points, name)?;
        let floor_role = face_role(drill.key, FLOOR);
        let width = profile.points[from].x;
        Some(floor.trim(
            kernel,
            &long,
            frame,
            (top, last.y),
            width,
            &cap,
            &floor_role,
        )?)
    } else {
        None
    };
    match (sink, bore) {
        (Some(sink), Some(bore)) => kernel
            .boolean(&sink, &bore, BoolOp::Union)
            .map_err(|e| FeatureError::Kernel(e.to_string())),
        (Some(one), None) | (None, Some(one)) => Ok(one),
        // Das Ziel liegt vor der Platzierungsebene, `nearest` hat das schon abgewiesen.
        (None, None) => Err(fault(HoleFault::Target, tr!("hole-error-target-at-start"))),
    }
}

/// Die Werkzeugkörper der Bohrung `h`, einer je Bohrung aus [`drills`] und in deren Reihenfolge.
pub(crate) fn tools(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Vec<Solid>, FeatureError> {
    tools_of_drills(doc, kernel, id, &drills(doc, kernel, h, visible)?)
}

/// Wie [`tools`] für die Kopie einer Anordnung: „Bis“ und „Alle“ gelten, wie sie am Ort der Kopie
/// liegen. Reihenfolge und Zahl bleiben die des Originals.
pub(crate) fn tools_for(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    h: &HoleFeature,
    visible: &[BodyRef],
    home: &Home,
) -> Result<Vec<Solid>, FeatureError> {
    let mut there = drills_for(doc, kernel, h, visible, home)?;
    if !home.is_original() {
        let own: Vec<HoleKey> = drills(doc, kernel, h, visible)?
            .all
            .iter()
            .map(|d| d.key)
            .collect();
        there.all.retain(|d| own.contains(&d.key));
    }
    tools_of_drills(doc, kernel, id, &there)
}

/// Die Werkzeugkörper der berechneten Bohrung `id`, je Bohrung einer (für die Vorschau).
pub fn hole_tools(doc: &Document, id: FeatureId) -> Result<Vec<Solid>, FeatureError> {
    let Some(FeatureKind::Hole(h)) = doc.feature(id).map(|f| &f.kind) else {
        return Err(FeatureError::UnknownFeature);
    };
    let before: Vec<BodyRef> = doc
        .visible_bodies_before(id)
        .iter()
        .map(|v| v.body)
        .collect();
    tools(doc, &doc.kernel, id, h, &before)
}

pub(crate) fn tools_of_drills(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    drills: &Drills,
) -> Result<Vec<Solid>, FeatureError> {
    drills
        .all
        .iter()
        .map(|d| checked(doc, tool(kernel, d)?, id.0))
        .collect()
}

/// Profil von `input`, das flach und sicher unter der Tiefe `deepest` und unter der Senkung endet.
fn overlong(input: &ProfileInput, deepest: f64) -> Result<HoleProfile, FeatureError> {
    let sink = match input.shape {
        HoleShape::Counterbore { depth, .. } => depth,
        _ => 0.0,
    };
    hole_profile(&ProfileInput {
        depth: deepest.max(sink) + ALL_OVERSHOOT,
        tip_angle: None,
        ..*input
    })
}

/// Lage und Profil je Punkt; `visible` sind die Körper vor dem Feature. Bei „Alle“ entfällt ein
/// Punkt, vor dem in Bohrrichtung kein Körper liegt.
pub(crate) fn drills(
    doc: &Document,
    kernel: &AnalyticKernel,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Drills, FeatureError> {
    drills_for(doc, kernel, h, visible, &Home::default())
}

/// [`drills`] mit den Grenzen am Ort einer Kopie; dort entfällt kein Punkt.
pub(crate) fn drills_for(
    doc: &Document,
    kernel: &AnalyticKernel,
    h: &HoleFeature,
    visible: &[BodyRef],
    home: &Home,
) -> Result<Drills, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let (all, target, lost) = placed(doc, h, &solids, &kernel.tolerance, home)?;
    let bounds_of = |s: &Solid| {
        let bounds = body_bounds(doc, s);
        let at = if home.is_original() {
            vec![DMat4::IDENTITY]
        } else {
            home.body(s)
        };
        at.into_iter()
            .filter_map(move |m| Some(moved_box(bounds?, &m)))
    };
    let bounds: Vec<(DVec3, DVec3)> = match (&h.extent, &h.participants) {
        (HoleExtent::All, Participants::Auto) => solids.iter().flat_map(|s| bounds_of(s)).collect(),
        (HoleExtent::All, Participants::Fixed(list)) => list
            .iter()
            .filter_map(|r| doc.body(*r))
            .flat_map(bounds_of)
            .collect(),
        _ => Vec::new(),
    };
    let taper = match &h.tap {
        HoleTap::Tapered { dims, .. } => Some(*dims),
        _ => None,
    };
    let mut out = Vec::with_capacity(all.len());
    for p in all {
        let shoulder = match &h.extent {
            HoleExtent::Distance(d) => Some(*d),
            _ => p.to_depth,
        };
        let (depth, tip_angle) = match shoulder {
            Some(d) => (d, h.tip_angle),
            None => {
                let far = far_depth(&bounds, &p.frame);
                if far <= kernel.tolerance.linear && home.is_original() {
                    continue;
                }
                // In einer Platte, die dünner als die zylindrische Senkung ist, geht schon die
                // Senkung durch; die Bohrung muss trotzdem unter ihr enden.
                let sink = match h.shape {
                    HoleShape::Counterbore { depth, .. } => depth,
                    _ => 0.0,
                };
                (far.max(sink).max(0.0) + ALL_OVERSHOOT, None)
            }
        };
        let input = ProfileInput {
            shape: h.shape,
            diameter: h.drill_diameter(),
            depth,
            tip_angle,
            taper,
        };
        // Endet die Bohrung an einer schrägen oder runden Fläche, ist das Profil überlang.
        let floor = match (&target, p.to_depth) {
            (Some(t), Some(on_axis)) => {
                // Lang genug für den ganzen Gewindekegel, damit jeder Radius stimmt.
                let cone = taper.map_or(0.0, |t| t.useful_length);
                let long = overlong(&input, on_axis + cone)?;
                let radius = |t: f64| long.radius_at(t);
                t.floor(&p.frame, on_axis, radius, &kernel.tolerance)?
            }
            _ => None,
        };
        let (profile, shoulder) = match &floor {
            Some(f) => (overlong(&input, f.hi)?, Some(f.lo)),
            None => (hole_profile(&input)?, shoulder),
        };
        out.push(Drill {
            key: p.key,
            frame: p.frame,
            profile,
            shoulder,
            floor,
        });
    }
    Ok(Drills { all: out, lost })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbered_faces_of_the_profile_have_a_segment() {
        assert_eq!(segment_of("Fläche 1", 3), Some(0));
        assert_eq!(segment_of("Fläche 3", 3), Some(2));
        for role in ["Fläche 0", "Fläche 4", "Fläche x", "Wand 1", ""] {
            assert_eq!(segment_of(role, 3), None, "{role}");
        }
    }
}
