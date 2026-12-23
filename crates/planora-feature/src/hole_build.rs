//! Werkzeugkörper der Bohrung (TP 11): Lage und Richtung je Punkt, Länge und der Drehkörper des
//! Profils aus `hole_profile`. Abgezogen wird über `combine`, wie beim Drehen.

use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, Curve, ProfileLoop, Segment, Solid, Surface, revolve};
use planora_math::{DVec2, DVec3, Frame, Tolerance};

use crate::combine::body_bounds;
use crate::compute::{MAX_COORD_MM, checked, input_sketch};
use crate::error::FeatureError;
use crate::extrude_options::Participants;
use crate::hole::{
    HoleExtent, HoleFeature, HoleKey, HolePlacement, HolePoint, HoleTap, HoleTarget,
};
use crate::hole_profile::{HoleProfile, HoleShape, HoleZone, ProfileInput, hole_profile};
use crate::model::{BodyRef, Document, FeatureId};
use crate::planes::{
    AxisRef, PARALLEL_SIN, PlaneBase, base_turn_normal, resolve_plane_base, resolve_point,
    sketch_turn_normal,
};
use crate::points::{center, straight};
use crate::refs::{EdgeRef, resolve_edge, resolve_face};

/// So weit ragt eine Bohrung „Alle“ über die ferne Hülle der Körper hinaus (mm).
const ALL_OVERSHOOT: f64 = 1.0;

/// Lage einer Bohrung.
struct Placed {
    key: HoleKey,
    /// Ursprung in der Platzierungsebene, z in Bohrrichtung.
    frame: Frame,
    /// Tiefe bis zur Schulter bei „Bis“, sonst `None`.
    to_depth: Option<f64>,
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
/// Punkte, vor denen kein Körper liegt.
pub fn hole_axes(
    doc: &Document,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Vec<HoleAxis>, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let all = placed(doc, h, &solids, &doc.kernel.tolerance)?;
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
fn placed(
    doc: &Document,
    h: &HoleFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Vec<Placed>, FeatureError> {
    h.check()?;
    let target = match &h.extent {
        HoleExtent::To { target, offset } => {
            Some((resolve_target(doc, target, solids, tol)?, *offset))
        }
        _ => None,
    };
    starts(doc, &h.placement, solids, tol)?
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
        .collect()
}

/// Ansatzpunkt einer Bohrung; `x` liegt in der Platzierungsebene, `normal` ist ihre Normale.
struct Start {
    key: HoleKey,
    origin: DVec3,
    x: DVec3,
    normal: DVec3,
}

fn starts(
    doc: &Document,
    placement: &HolePlacement,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Vec<Start>, FeatureError> {
    let points = match placement {
        HolePlacement::AtPoint {
            plane,
            point,
            edges,
        } => {
            let f = resolve_plane_base(doc, plane, solids, tol)?;
            let p = plane_point(doc, &f, point, edges, solids, tol)?;
            return Ok(vec![Start {
                key: HoleKey::Single,
                origin: f.point_2d(p),
                x: f.x,
                normal: base_turn_normal(doc, plane, &f, solids, tol),
            }]);
        }
        HolePlacement::FromSketch(points) => points,
    };
    if points.is_empty() {
        return Err(invalid(tr!("hole-error-no-point")));
    }
    let mut out = Vec::with_capacity(points.len());
    for (i, (sketch, point)) in points.iter().enumerate() {
        // Derselbe Punkt zweimal gewählt gibt eine Bohrung.
        if points[..i].contains(&(*sketch, *point)) {
            continue;
        }
        let sk = input_sketch(doc, *sketch)?;
        let p = sk
            .point_xyz(*point)
            .map_err(|_| invalid(tr!("feature-plane-point-missing")))?;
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
    Ok(out)
}

/// Punkt „An Punkt“ in Koordinaten der Platzierungsebene `f`. Ein Bezug neben der Ebene wird
/// senkrecht auf sie gelegt. Jede Bezugskante schiebt den Punkt quer zu ihr auf ihren Abstand;
/// der Punkt selbst legt dann nur die Seite fest (ein negativer Abstand die andere).
fn plane_point(
    doc: &Document,
    f: &Frame,
    point: &HolePoint,
    edges: &[(EdgeRef, f64)],
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec2, FeatureError> {
    let flat = |v: DVec3| DVec2::new(v.dot(f.x), v.dot(f.y));
    let p = match point {
        HolePoint::Free(p) => *p,
        HolePoint::At(r) => flat(resolve_point(doc, r, solids, tol)? - f.origin),
        HolePoint::Center(c) => flat(center(doc, c, solids, tol)? - f.origin),
        HolePoint::EdgeMid(e) => flat(edge_mid(e, solids, tol)? - f.origin),
    };
    if edges.len() > 2 {
        return Err(invalid(tr!("hole-error-edges-count")));
    }
    // Je Bezugskante die Gerade n·q = c, auf der die Bohrung liegt.
    let mut lines = Vec::with_capacity(edges.len());
    for (edge, distance) in edges {
        let (a, dir) = straight(doc, &AxisRef::Edge(edge.clone()), solids, tol)?;
        if dir.dot(f.z).abs() > tol.angular.max(PARALLEL_SIN) {
            return Err(invalid(tr!("hole-error-edge-tilted")));
        }
        let n = flat(dir).normalize().perp();
        let at = n.dot(flat(a - f.origin));
        let side = n.dot(p) - at;
        if side.abs() <= tol.linear && *distance != 0.0 {
            return Err(invalid(tr!("hole-error-edge-side")));
        }
        lines.push((n, at + side.signum() * distance));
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

/// Name der Fläche zur Strecke `i` des Profils. Gespeicherter Bezeichner, bleibt deutsch.
fn zone_role(profile: &HoleProfile, i: usize) -> &'static str {
    match profile.zones[i] {
        Some(HoleZone::Wall) => "Wand",
        Some(HoleZone::Counterbore | HoleZone::Countersink) => "Senkung",
        Some(HoleZone::CounterboreFloor) => "Senkboden",
        Some(HoleZone::Taper) => "Verjüngung",
        Some(HoleZone::Tip) => "Spitze",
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
fn tool(
    kernel: &AnalyticKernel,
    profile: &HoleProfile,
    placed: &Placed,
) -> Result<Solid, FeatureError> {
    let chain = ProfileLoop {
        start: profile.points[0],
        segments: profile.points[1..]
            .iter()
            .map(|p: &DVec2| Segment::Line { to: *p })
            .collect(),
    };
    let mut solid = revolve(&chain, &placed.frame, &kernel.tolerance)
        .map_err(|e| FeatureError::Kernel(e.to_string()))?;
    let faces: Vec<_> = solid.faces.iter().map(|(id, _)| id).collect();
    for f in faces {
        let tag = solid.faces[f].tag.as_mut();
        let role = tag.and_then(|t| segment_of(&t.role, profile).map(|i| (t, i)));
        let Some((tag, i)) = role else {
            return Err(FeatureError::Kernel(tr!("hole-error-face-name")));
        };
        tag.role = format!("Bohrung {} {}", placed.key, zone_role(profile, i));
    }
    Ok(solid)
}

/// Die Werkzeugkörper der Bohrung `h`, einer je Punkt; `visible` sind die Körper vor dem Feature.
/// Bei „Alle“ entfällt ein Punkt, vor dem in Bohrrichtung kein Körper liegt.
pub(crate) fn tools(
    doc: &Document,
    kernel: &AnalyticKernel,
    id: FeatureId,
    h: &HoleFeature,
    visible: &[BodyRef],
) -> Result<Vec<Solid>, FeatureError> {
    let solids: Vec<&Solid> = visible.iter().filter_map(|r| doc.body(*r)).collect();
    let all = placed(doc, h, &solids, &kernel.tolerance)?;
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
    for p in &all {
        let (depth, tip_angle) = match (&h.extent, p.to_depth) {
            (HoleExtent::Distance(d), _) => (*d, h.tip_angle),
            (_, Some(d)) => (d, h.tip_angle),
            (_, None) => {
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
        out.push(checked(doc, tool(kernel, &profile, p)?, id.0)?);
    }
    Ok(out)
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
