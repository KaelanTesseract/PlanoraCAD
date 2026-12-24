//! Werkzeugkörper der Bohrung (TP 11): Lage und Richtung je Punkt, Länge und der Drehkörper des
//! Profils aus `hole_profile`. Abgezogen wird über `combine`, wie beim Drehen.

use planora_i18n::tr;
use planora_kernel::{
    AnalyticKernel, Curve, Face, Id, ProfileLoop, Segment, Solid, Surface, revolve,
};
use planora_math::{DVec2, DVec3, Frame, Tolerance};

use std::collections::HashSet;

use crate::combine::body_bounds;
use crate::compute::{MAX_COORD_MM, checked, input_sketch};
use crate::error::FeatureError;
use crate::extrude_options::Participants;
use crate::hole::{
    HoleEdge, HoleExtent, HoleFeature, HoleKey, HolePlacement, HolePoint, HoleTap, HoleTarget,
};
use crate::hole_profile::{HoleProfile, HoleShape, HoleZone, ProfileInput, hole_profile};
use crate::model::{BodyRef, Document, FeatureId, FeatureKind};
use crate::planes::{
    PARALLEL_SIN, PlaneBase, base_turn_normal, resolve_plane_base, resolve_point,
    sketch_turn_normal,
};
use crate::points::{center, straight_edge};
use crate::refs::{EdgeRef, FaceRef, first_face, resolve_edge, resolve_face};
use crate::ucs::face_normal;

/// So weit ragt eine Bohrung „Alle“ über die ferne Hülle der Körper hinaus (mm).
const ALL_OVERSHOOT: f64 = 1.0;

/// Bis hierhin gelten zwei Flächen als gleich flach zur Platzierungsebene bzw. eine als senkrecht.
const SAME_SLOPE: f64 = 1e-6;

/// Lage einer Bohrung.
struct Placed {
    key: HoleKey,
    /// Ursprung in der Platzierungsebene, z in Bohrrichtung.
    frame: Frame,
    /// Tiefe bis zur Schulter bei „Bis“, sonst `None`.
    to_depth: Option<f64>,
}

/// Eine Bohrung mit Lage und Profil, noch ohne Werkzeugkörper.
pub(crate) struct Drill {
    pub key: HoleKey,
    /// Ursprung in der Platzierungsebene, z in Bohrrichtung.
    pub frame: Frame,
    pub profile: HoleProfile,
    /// Bohrtiefe bis zur Schulter; `None` bei „Alle“ (geht durch).
    pub shoulder: Option<f64>,
}

/// Alle Bohrungen eines Features.
pub(crate) struct Drills {
    /// In der Reihenfolge der Auswahl.
    pub all: Vec<Drill>,
    /// So viele gewählte Skizzenpunkte gibt es nicht mehr.
    pub missing: usize,
}

fn invalid(text: String) -> FeatureError {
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
    let (all, _) = placed(doc, h, &solids, &doc.kernel.tolerance)?;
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
/// sieht, mit `flip` umgekehrt; liegt das Ziel von „Bis“ nur dahinter, dreht die Bohrung um.
/// Dazu die Zahl der gelöschten Skizzenpunkte.
fn placed(
    doc: &Document,
    h: &HoleFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(Vec<Placed>, usize), FeatureError> {
    h.check()?;
    let target = match &h.extent {
        HoleExtent::To { target, offset } => {
            Some((resolve_target(doc, target, solids, tol)?, *offset))
        }
        _ => None,
    };
    let (starts, missing) = starts(doc, &h.placement, solids, tol)?;
    let all = starts
        .into_iter()
        .map(|s| {
            let mut z = if h.flip { s.normal } else { -s.normal };
            let mut to_depth = None;
            if let Some((target, offset)) = &target {
                let t = nearest(&target.hits(s.origin, z, tol)?, tol.linear)?;
                if t < 0.0 {
                    z = -z;
                }
                // Der Versatz zählt entlang der Bohrachse, positiv wird die Bohrung tiefer.
                to_depth = Some(t.abs() + offset);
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
    Ok((all, missing))
}

/// Ansatzpunkt einer Bohrung; `x` liegt in der Platzierungsebene, `normal` ist ihre Normale.
struct Start {
    key: HoleKey,
    origin: DVec3,
    x: DVec3,
    normal: DVec3,
}

/// Die Ansatzpunkte und die Zahl der gewählten Skizzenpunkte, die es nicht mehr gibt. Fehlen alle,
/// ist das ein Fehler.
fn starts(
    doc: &Document,
    placement: &HolePlacement,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(Vec<Start>, usize), FeatureError> {
    let points = match placement {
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
            return Ok((vec![start], 0));
        }
        HolePlacement::FromSketch(points) => points,
    };
    if points.is_empty() {
        return Err(invalid(tr!("hole-error-no-point")));
    }
    let mut out = Vec::with_capacity(points.len());
    let mut missing = 0;
    let mut seen = HashSet::with_capacity(points.len());
    for (sketch, point) in points {
        // Derselbe Punkt zweimal gewählt gibt eine Bohrung.
        if !seen.insert((*sketch, *point)) {
            continue;
        }
        let sk = input_sketch(doc, *sketch)?;
        let Ok(p) = sk.point_xyz(*point) else {
            missing += 1;
            continue;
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
    Ok((out, missing))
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
    match &edge.curve {
        Curve::Line { .. } => {
            Ok((solid.vertices[edge.start].point + solid.vertices[edge.end].point) / 2.0)
        }
        Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => Ok(frame.origin),
        Curve::Nurbs(_) => Err(invalid(tr!("hole-error-edge-mid"))),
    }
}

/// Aufgelöstes Ziel von „Bis“.
enum Target {
    /// Trägerfläche, unbegrenzt gedacht.
    Surface(Surface),
    /// Punkt; es zählt seine Höhe entlang der Bohrachse.
    Point(DVec3),
}

fn resolve_target(
    doc: &Document,
    target: &HoleTarget,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Target, FeatureError> {
    Ok(match target {
        HoleTarget::Point(p) => Target::Point(resolve_point(doc, p, solids, tol)?),
        HoleTarget::Base(PlaneBase::Face(r)) => {
            let found = resolve_face(solids, r, tol)?;
            Target::Surface(solids[found.body].faces[found.face].surface.clone())
        }
        HoleTarget::Base(base) => Target::Surface(Surface::Plane {
            frame: resolve_plane_base(doc, base, solids, tol)?,
        }),
    })
}

impl Target {
    /// Alle Treffer der Geraden `o + t·d` (`d` hat die Länge 1) mit dem Ziel, als Werte von `t`.
    fn hits(&self, o: DVec3, d: DVec3, tol: &Tolerance) -> Result<Vec<f64>, FeatureError> {
        let surface = match self {
            Target::Point(p) => return Ok(vec![(*p - o).dot(d)]),
            Target::Surface(s) => s,
        };
        let r = o - surface.frame().origin;
        let axis = surface.frame().z;
        // Anteile quer zur Achse der Fläche.
        let (rq, dq) = (r - axis * r.dot(axis), d - axis * d.dot(axis));
        let hits = match surface {
            Surface::Plane { .. } => {
                let den = d.dot(axis);
                if den.abs() <= tol.angular.max(PARALLEL_SIN) {
                    vec![]
                } else {
                    vec![-r.dot(axis) / den]
                }
            }
            Surface::Cylinder { radius, .. } => quadratic(
                dq.length_squared(),
                dq.dot(rq),
                (rq.length() - radius) * (rq.length() + radius),
            ),
            Surface::Cone { radius, slope, .. } => {
                // Radius der Fläche auf der Höhe des Geradenpunkts: r0 + r1·t. Negativ wäre der
                // Gegenkegel jenseits der Spitze, der gehört nicht zur Fläche.
                let (r0, r1) = (radius + slope * r.dot(axis), slope * d.dot(axis));
                let mut hits = quadratic(
                    dq.length_squared() - r1 * r1,
                    dq.dot(rq) - r0 * r1,
                    (rq.length() - r0) * (rq.length() + r0),
                );
                hits.retain(|t| r0 + r1 * t >= -tol.linear);
                hits
            }
            Surface::Sphere { radius, .. } => {
                quadratic(1.0, d.dot(r), (r.length() - radius) * (r.length() + radius))
            }
            Surface::Torus { .. } | Surface::Nurbs(_) => {
                return Err(invalid(tr!("hole-error-target-surface")));
            }
        };
        Ok(hits)
    }
}

/// Reelle Lösungen von a·t² + 2b·t + c = 0 im darstellbaren Bereich. Stabil auch für kleines `a`
/// (Achse fast parallel zu Mantellinie oder Zylinder); eine Berührung zählt als Treffer.
fn quadratic(a: f64, b: f64, c: f64) -> Vec<f64> {
    /// Rundungsfehler der Diskriminante bei Berührung, bezogen auf ihre Summanden.
    const TOUCH: f64 = 1e-12;
    let disc = b * b - a * c;
    if disc < -TOUCH * (b * b).max((a * c).abs()) {
        return vec![];
    }
    let q = -(b + disc.max(0.0).sqrt().copysign(b));
    [q / a, c / q]
        .into_iter()
        .filter(|t| t.is_finite() && t.abs() <= MAX_COORD_MM)
        .collect()
}

/// Der maßgebliche Treffer: der nächste vor dem Start, sonst der nächste dahinter (negativ, die
/// Bohrung dreht dann um). Ein Treffer im Start selbst zählt nicht.
fn nearest(hits: &[f64], linear: f64) -> Result<f64, FeatureError> {
    let ahead = hits.iter().copied().filter(|t| *t > linear);
    let behind = hits.iter().copied().filter(|t| *t < -linear);
    ahead
        .min_by(f64::total_cmp)
        .or_else(|| behind.max_by(f64::total_cmp))
        .ok_or_else(|| {
            invalid(if hits.is_empty() {
                tr!("hole-error-target-miss")
            } else {
                tr!("hole-error-target-at-start")
            })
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

fn zone_name(zone: HoleZone) -> &'static str {
    match zone {
        HoleZone::Wall => "Wand",
        HoleZone::Counterbore | HoleZone::Countersink => "Senkung",
        HoleZone::CounterboreFloor => "Senkboden",
        HoleZone::Taper => "Verjüngung",
        HoleZone::Tip => "Spitze",
    }
}

/// Name der Fläche zur Strecke `i` des Profils. Gespeicherter Bezeichner, bleibt deutsch.
fn zone_role(profile: &HoleProfile, i: usize) -> &'static str {
    match profile.zones[i] {
        Some(zone) => zone_name(zone),
        None if i == 0 => "Deckel",
        None => "Boden",
    }
}

/// Strecke des Profils zur Fläche mit der Marke `role`; `revolve` nennt die Fläche der Strecke i
/// „Fläche {i + 1}“.
fn segment_of(role: &str, profile: &HoleProfile) -> Option<usize> {
    let n: usize = role.strip_prefix("Fläche ")?.parse().ok()?;
    n.checked_sub(1).filter(|i| *i < profile.zones.len())
}

/// Dreht das Profil um die Bohrachse und benennt die Flächen `Bohrung {key} {Zone}`. Lässt sich eine
/// Fläche keiner Strecke zuordnen, ist das ein Fehler: Ohne ihren Namen hielte kein Bezug.
fn tool(kernel: &AnalyticKernel, drill: &Drill) -> Result<Solid, FeatureError> {
    let profile = &drill.profile;
    let chain = ProfileLoop {
        start: profile.points[0],
        segments: profile.points[1..]
            .iter()
            .map(|p: &DVec2| Segment::Line { to: *p })
            .collect(),
    };
    let mut solid = revolve(&chain, &drill.frame, &kernel.tolerance)
        .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    let faces: Vec<_> = solid.faces.iter().map(|(id, _)| id).collect();
    for f in faces {
        let tag = solid.faces[f].tag.as_mut();
        let role = tag.and_then(|t| segment_of(&t.role, profile).map(|i| (t, i)));
        let Some((tag, i)) = role else {
            return Err(FeatureError::Kernel(tr!("hole-error-face-name")));
        };
        tag.role = face_role(drill.key, zone_role(profile, i));
    }
    Ok(solid)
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

/// Lage und Profil je Punkt; `visible` sind die Körper vor dem Feature. Bei „Alle“ entfällt ein
/// Punkt, vor dem in Bohrrichtung kein Körper liegt.
pub(crate) fn drills(
    doc: &Document,
    kernel: &AnalyticKernel,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Drills, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let (all, missing) = placed(doc, h, &solids, &kernel.tolerance)?;
    let bounds: Vec<(DVec3, DVec3)> = match (&h.extent, &h.participants) {
        (HoleExtent::All, Participants::Auto) => {
            solids.iter().filter_map(|s| body_bounds(doc, s)).collect()
        }
        (HoleExtent::All, Participants::Fixed(list)) => list
            .iter()
            .filter_map(|r| doc.body(*r))
            .filter_map(|s| body_bounds(doc, s))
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
        // Ziele im Start sind schon abgewiesen: Hier hat der Versatz die Tiefe aufgebraucht.
        if p.to_depth.is_some_and(|d| d <= kernel.tolerance.linear) {
            return Err(invalid(tr!("hole-error-target-offset")));
        }
        let (depth, tip_angle) = match shoulder {
            Some(d) => (d, h.tip_angle),
            None => {
                let far = far_depth(&bounds, &p.frame);
                if far <= kernel.tolerance.linear {
                    continue;
                }
                // In einer Platte, die dünner als die zylindrische Senkung ist, geht schon die
                // Senkung durch; die Bohrung muss trotzdem unter ihr enden.
                let sink = match h.shape {
                    HoleShape::Counterbore { depth, .. } => depth,
                    _ => 0.0,
                };
                (far.max(sink) + ALL_OVERSHOOT, None)
            }
        };
        let profile = hole_profile(&ProfileInput {
            shape: h.shape,
            diameter: h.drill_diameter(),
            depth,
            tip_angle,
            taper,
        })?;
        out.push(Drill {
            key: p.key,
            frame: p.frame,
            profile,
            shoulder,
        });
    }
    Ok(Drills { all: out, missing })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbered_faces_of_the_profile_have_a_segment() {
        let profile = hole_profile(&ProfileInput {
            shape: HoleShape::Simple,
            diameter: 10.0,
            depth: 25.0,
            tip_angle: None,
            taper: None,
        })
        .unwrap();
        assert_eq!(profile.zones.len(), 3);
        assert_eq!(segment_of("Fläche 1", &profile), Some(0));
        assert_eq!(segment_of("Fläche 3", &profile), Some(2));
        for role in ["Fläche 0", "Fläche 4", "Fläche x", "Wand 1", ""] {
            assert_eq!(segment_of(role, &profile), None, "{role}");
        }
    }

    /// Treffer entlang z ab `o` auf der Fläche; negativ heißt umgekehrt.
    fn hit(surface: Surface, o: [f64; 3], d: DVec3) -> Result<f64, String> {
        let tol = Tolerance::default();
        Target::Surface(surface)
            .hits(DVec3::from_array(o), d.normalize(), &tol)
            .and_then(|hits| nearest(&hits, tol.linear))
            .map_err(|e| e.to_string())
    }

    #[track_caller]
    fn assert_hit(surface: Surface, o: [f64; 3], d: DVec3, expected: f64) {
        let t = hit(surface, o, d).unwrap();
        assert!((t - expected).abs() < 1e-6, "{t} statt {expected}");
    }

    #[track_caller]
    fn assert_miss(surface: Surface, o: [f64; 3], d: DVec3, expected: String) {
        let text = hit(surface, o, d).unwrap_err();
        assert!(text.contains(&expected), "{text}");
    }

    #[test]
    fn a_cylinder_is_hit_ahead_first_and_behind_otherwise() {
        let c = || Surface::Cylinder {
            frame: Frame::WORLD,
            radius: 10.0,
        };
        assert_hit(c(), [-30.0, 0.0, 5.0], DVec3::X, 20.0);
        // Start im Zylinder: der Treffer davor, nicht der nähere dahinter.
        assert_hit(c(), [-8.0, 0.0, 5.0], DVec3::X, 18.0);
        // Start auf der Fläche: dieser Treffer zählt nicht.
        assert_hit(c(), [-10.0, 0.0, 5.0], DVec3::X, 20.0);
        assert_hit(c(), [10.0, 0.0, 5.0], DVec3::X, -20.0);
        // Ganz dahinter: umkehren, bis zur nächsten Wand.
        assert_hit(c(), [30.0, 0.0, 5.0], DVec3::X, -20.0);
        // Berührung zählt, vorbei und längs nicht.
        assert_hit(c(), [-30.0, 10.0, 5.0], DVec3::X, 30.0);
        for (o, d) in [([-30.0, 10.1, 5.0], DVec3::X), ([3.0, 0.0, 0.0], DVec3::Z)] {
            assert_miss(c(), o, d, tr!("hole-error-target-miss"));
        }
        // Die Fläche ist unbegrenzt: schräg weit oberhalb des Körpers.
        let d = DVec3::new(1.0, 0.0, 1.0);
        assert_hit(c(), [-30.0, 0.0, 500.0], d, 20.0 * 2.0_f64.sqrt());
    }

    #[test]
    fn a_cone_is_hit_on_its_own_side_of_the_apex_only() {
        // Radius 10 bei z = 0, Spitze bei z = 20.
        let c = || Surface::Cone {
            frame: Frame::WORLD,
            radius: 10.0,
            slope: -0.5,
        };
        assert_hit(c(), [-30.0, 0.0, 10.0], DVec3::X, 25.0);
        // Von oben parallel zur Achse: der Gegenkegel bei z = 28 zählt nicht, sondern z = 12.
        assert_hit(c(), [4.0, 0.0, 40.0], -DVec3::Z, 28.0);
        // Parallel zu einer Mantellinie gibt es nur einen Treffer.
        let along = DVec3::new(-0.5, 0.0, 1.0);
        let t = hit(c(), [0.0, 0.0, 0.0], along).unwrap();
        let p = along.normalize() * t;
        assert!((p.x.abs() - (10.0 - 0.5 * p.z)).abs() < 1e-6, "{p}");
        // Waagerecht über der Spitze trifft die Achse nur den Gegenkegel.
        assert_miss(
            c(),
            [-30.0, 0.0, 30.0],
            DVec3::X,
            tr!("hole-error-target-miss"),
        );
    }

    #[test]
    fn a_sphere_is_hit_and_other_surfaces_are_refused() {
        let s = Surface::Sphere {
            frame: Frame::WORLD,
            radius: 10.0,
        };
        assert_hit(s.clone(), [6.0, 0.0, 30.0], -DVec3::Z, 22.0);
        assert_miss(
            s,
            [11.0, 0.0, 30.0],
            -DVec3::Z,
            tr!("hole-error-target-miss"),
        );
        let line = planora_math::nurbs::NurbsCurve::new(
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![DVec3::X, DVec3::new(1.0, 0.0, 1.0)],
            vec![1.0; 2],
        )
        .unwrap();
        let freeform =
            planora_math::nurbs::NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, 1.0)
                .unwrap();
        for surface in [
            Surface::nurbs(freeform, false, false).unwrap(),
            Surface::Torus {
                frame: Frame::WORLD,
                major: 10.0,
                minor: 2.0,
            },
        ] {
            let expected = tr!("hole-error-target-surface");
            assert_miss(surface, [10.0, 0.0, 30.0], -DVec3::Z, expected);
        }
    }
}
