//! Das Rechteck einer Konstruktionsebene (Skizzen 6) als gemeinsame Regel für die Anzeige der
//! App und für „3D-Geometrie einbeziehen“ (Skizzen 10, Spec 5, Fix-Runde Task 16): Mitte und
//! halbe Kantenlänge.
//!
//! - **Mitte:** Bei einer Ebene auf einer Fläche (Versatz von einer Fläche, Tangentialebene) die
//!   Mitte des Hüllquaders der Fläche, senkrecht in die Ebene gelegt; sonst der Fußpunkt des
//!   Ursprungs ([`plane_rect_center`], [`outline_anchor`]).
//! - **Größe:** das Größere aus 25 mm und 0,6 × Diagonale der Hüllquader der Körper
//!   ([`plane_half_for_bounds`]). Die App misst an den Netzen aller eingeblendeten Körper;
//!   Einbeziehen und Neuberechnung messen reproduzierbar an den Netzen der Körper **vor** der
//!   Skizze ([`solid_bounds`], feste Sehnentoleranz). Spätere Körper zählen dort nicht mit
//!   (bekannte Abweichung zur Anzeige).

use crate::model::{Document, FeatureId};
use crate::pattern::construct::ConstructionRef;
use crate::planes::{PerpBase, PlaneBase, PlaneDef, resolve_plane_base};
use crate::refs::FaceRef;
use planora_kernel::{Face, Id, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_mesh::{Discretizer, Mesh, TessellationOptions, tessellate, tessellate_face};
use std::cell::OnceCell;

/// Kleinste halbe Kantenlänge in mm.
pub const PLANE_MIN_HALF_MM: f64 = 25.0;
/// Halbe Kantenlänge je mm Diagonale der Körper.
pub const PLANE_HALF_PER_DIAGONAL: f64 = 0.6;

/// Halbe Kantenlänge aus den Hüllquadern `bounds` (unteres, oberes Eck); leere oder ungültige
/// Quader zählen nicht.
pub fn plane_half_for_bounds(bounds: impl IntoIterator<Item = (DVec3, DVec3)>) -> f64 {
    let diagonal = bounds
        .into_iter()
        .filter(|(lo, hi)| lo.is_finite() && hi.is_finite() && lo.cmple(*hi).all())
        .reduce(|(lo, hi), (a, b)| (lo.min(a), hi.max(b)))
        .map_or(0.0, |(lo, hi)| (hi - lo).length());
    let half = (PLANE_HALF_PER_DIAGONAL * diagonal).max(PLANE_MIN_HALF_MM);
    if half.is_finite() {
        half
    } else {
        PLANE_MIN_HALF_MM
    }
}

/// Mitte des Rechtecks der Ebene `frame`: der Anker `anchor` (ohne Anker der Ursprung)
/// senkrecht in die Ebene gelegt.
pub fn plane_rect_center(frame: &Frame, anchor: Option<DVec3>) -> DVec3 {
    let a = anchor.unwrap_or(DVec3::ZERO);
    a - frame.z * (a - frame.origin).dot(frame.z)
}

/// Anker der Ebenenkopie `id`: die mitbewegte Mitte ihrer Quelle. `plane` liefert den Anker einer
/// Konstruktionsebene; `None`, wenn `id` keine berechnete Kopie ist.
pub fn copy_anchor(
    doc: &Document,
    id: FeatureId,
    tol: &Tolerance,
    plane: impl FnOnce(FeatureId) -> Option<DVec3>,
) -> Option<DVec3> {
    let (ConstructionRef::Plane(base), motion) = doc.copy_origin(id)? else {
        return None;
    };
    let frame = resolve_plane_base(doc, base, &[], tol).ok()?;
    let anchor = match base {
        PlaneBase::Plane(id) => plane(*id),
        PlaneBase::Ucs(..) => Some(frame.origin),
        PlaneBase::Standard(_) | PlaneBase::Face(_) => None,
    };
    Some(motion.transform_point3(plane_rect_center(&frame, anchor)))
}

/// Anker aus den Punkten des Umrisses einer Fläche: die Mitte ihres Hüllquaders.
pub fn outline_anchor(points: &[DVec3]) -> Option<DVec3> {
    let first = *points.first()?;
    let (lo, hi) = points
        .iter()
        .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    Some((lo + hi) * 0.5)
}

/// Die Fläche, auf der eine Ebene mit der Definition `def` sitzt (Versatz von einer Fläche,
/// Tangentialebene, lotrechte Ebene auf einer Fläche); sonst `None`.
pub fn plane_base_face(def: &PlaneDef) -> Option<&FaceRef> {
    match def {
        PlaneDef::Offset {
            base: PlaneBase::Face(r),
            ..
        }
        | PlaneDef::Tangent { face: r, .. }
        | PlaneDef::Perpendicular {
            base: PerpBase::Flat(PlaneBase::Face(r)) | PerpBase::Curved(r),
            ..
        } => Some(r),
        _ => None,
    }
}

/// Netz eines Körpers mit der festen Sehnentoleranz der Dokumentrechnung (unabhängig von der
/// Einstellung der Anzeige, damit die Neuberechnung reproduzierbar ist).
fn fixed_mesh(solid: &Solid) -> Option<Mesh> {
    tessellate(solid, &TessellationOptions::default()).ok()
}

/// Hüllquader des Netzes eines Körpers (feste Sehnentoleranz); `None` ohne Netz.
pub fn solid_bounds(solid: &Solid) -> Option<(DVec3, DVec3)> {
    mesh_bounds(&fixed_mesh(solid)?)
}

/// Genaue Hülle eines Körpers ([`planora_kernel::bounds::exact_bounds`]) mit dem festen Netz.
pub(crate) fn exact_box(solid: &Solid, tol: &Tolerance) -> Option<(DVec3, DVec3)> {
    let mesh = fixed_mesh(solid)?;
    planora_kernel::bounds::exact_bounds(solid, &mesh.positions, tol).map(|b| (b.min, b.max))
}

fn mesh_bounds(mesh: &Mesh) -> Option<(DVec3, DVec3)> {
    let first = *mesh.positions.first()?;
    Some(
        mesh.positions
            .iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
    )
}

/// Die Punkte der Dreiecke der Fläche `face` im Netz `mesh` (Umriss für [`outline_anchor`]).
pub fn mesh_face_points(mesh: &Mesh, face: Id<Face>) -> Option<Vec<DVec3>> {
    let range = mesh.face_ranges.iter().find(|fr| fr.face == face)?;
    let first = range.first_index as usize;
    let indices = mesh
        .indices
        .get(first..first + range.index_count as usize)?;
    let pts: Vec<DVec3> = indices
        .iter()
        .filter_map(|&i| mesh.positions.get(i as usize).copied())
        .collect();
    (!pts.is_empty()).then_some(pts)
}

/// Die Punkte der Fläche `face` des Körpers `solid` im Netz mit fester Sehnentoleranz.
pub(crate) fn solid_face_points(solid: &Solid, face: Id<Face>) -> Option<Vec<DVec3>> {
    mesh_face_points(&fixed_mesh(solid)?, face)
}

/// So weit (mm) darf die Hülle einer Fläche über die Randpunkte ragen, ohne dass sie vernetzt wird
/// (nur Rundung; weit unter der Genauigkeit der Achsenstrecken).
const HULL_SLACK_MM: f64 = 1e-9;

/// Ausdehnung der Körper `solids` für eine einzelne Rechnung ([`crate::axes::compute_axis`]), mit
/// denselben Werten wie an ihren Netzen (feste Sehnentoleranz, [`solid_bounds`]), aber ohne sie
/// ganz zu triangulieren: Das Netz ebener Flächen hat nur Punkte der Kantenzüge, und eine
/// gekrümmte Fläche wird nur vernetzt, wenn ihre Hülle ([`CurvedFace::hull`]) über die übrigen
/// Punkte hinausragt. Bei einer Platte mit 484 Freiformlöchern spart das über eine Sekunde je
/// Klick. Alles wird erst bei Bedarf und höchstens einmal gerechnet.
pub(crate) struct SolidExtents<'a> {
    solids: &'a [&'a Solid],
    bodies: Vec<OnceCell<BodyPoints>>,
    half: OnceCell<f64>,
}

/// Punkte eines Körpers: Kantenzüge sofort, gekrümmte Flächen bei Bedarf.
struct BodyPoints {
    disc: Discretizer,
    edges: Vec<DVec3>,
    curved: Vec<CurvedFace>,
}

struct CurvedFace {
    id: Id<Face>,
    /// Bereich entlang der Flächenachse (Zylinder und Kegel).
    v: (f64, f64),
    /// Netzpunkte; `None` darin, wenn die Fläche sich nicht vernetzen lässt.
    mesh: OnceCell<Option<Vec<DVec3>>>,
}

/// Kleinster und größter Wert von `(q − point) · dir`; ohne endlichen Wert `(∞, −∞)`.
fn span_of(pts: impl IntoIterator<Item = DVec3>, point: DVec3, dir: DVec3) -> (f64, f64) {
    pts.into_iter()
        .map(|q| (q - point).dot(dir))
        .filter(|t| t.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
            (lo.min(t), hi.max(t))
        })
}

/// Der gültige Bereich aus [`span_of`]; `None` ohne Punkte.
pub(crate) fn interval(
    pts: impl IntoIterator<Item = DVec3>,
    point: DVec3,
    dir: DVec3,
) -> Option<(f64, f64)> {
    let (lo, hi) = span_of(pts, point, dir);
    (lo <= hi).then_some((lo, hi))
}

impl BodyPoints {
    fn new(solid: &Solid) -> Self {
        let disc = Discretizer::new(solid, TessellationOptions::default().chord_tolerance);
        let edges = (0..solid.edges.len())
            .flat_map(|i| disc.edge_polyline(solid, Id::from_index(i)))
            .collect();
        let curved = solid
            .faces
            .iter()
            .filter(|(_, f)| !matches!(f.surface, Surface::Plane { .. }))
            .map(|(id, f)| CurvedFace {
                id,
                v: axial_range(solid, f, &disc),
                mesh: OnceCell::new(),
            })
            .collect();
        Self {
            disc,
            edges,
            curved,
        }
    }

    /// Ragt der Bereich `hull` über `(lo, hi)` hinaus, und wie weit? Ein ungültiger Wert ragt
    /// immer hinaus (dann entscheidet das Netz).
    fn overhang((lo, hi): (f64, f64), hull: (f64, f64)) -> Option<f64> {
        let over = (lo - hull.0).max(hull.1 - hi);
        let inside = hull.0 >= lo - HULL_SLACK_MM && hull.1 <= hi + HULL_SLACK_MM;
        (!inside).then_some(over)
    }

    fn interval(&self, solid: &Solid, point: DVec3, dir: DVec3) -> Option<(f64, f64)> {
        let mut span = span_of(self.edges.iter().copied(), point, dir);
        // Die am weitesten ragenden Flächen zuerst: Ihr Netz deckt die übrigen oft schon ab.
        let mut over: Vec<(f64, (f64, f64), &CurvedFace)> = self
            .curved
            .iter()
            .filter_map(|f| {
                let hull = f.hull(&solid.faces[f.id].surface, point, dir);
                Self::overhang(span, hull).map(|o| (o, hull, f))
            })
            .collect();
        over.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, hull, f) in over {
            if Self::overhang(span, hull).is_none() {
                continue;
            }
            let pts = f
                .mesh
                .get_or_init(|| {
                    // Alle Punkte des Netzes, auch wenn die Fläche kein Dreieck ergibt.
                    let mesh = tessellate_face(solid, f.id, &self.disc).ok()?;
                    Some(mesh.positions)
                })
                .as_ref()?;
            let (lo, hi) = span_of(pts.iter().copied(), point, dir);
            span = (span.0.min(lo), span.1.max(hi));
        }
        (span.0 <= span.1).then_some(span)
    }
}

impl CurvedFace {
    /// Bereich von `(q − point) · dir`, den die Fläche nicht verlässt: Kugel und Torus ganz,
    /// Zylinder und Kegel (auch elliptisch) zwischen den Kreisen oder Ellipsen an den
    /// Enden von `v`, Freiformflächen über ihre Kontrollpunkte (die Gewichte sind positiv).
    fn hull(&self, surface: &Surface, point: DVec3, dir: DVec3) -> (f64, f64) {
        let around = |frame: &Frame, v: f64, r: f64| {
            let c = (frame.origin + frame.z * v - point).dot(dir);
            (c - r, c + r)
        };
        let join = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.max(b.1));
        // Anteil von `dir` quer zur Flächenachse: So weit reicht ein Kreis vom Radius 1.
        let across = |frame: &Frame| frame.x.dot(dir).hypot(frame.y.dot(dir));
        // Dasselbe für eine Ellipse mit den Halbachsen 1 und `ratio`.
        let squeezed = |frame: &Frame, ratio: f64| frame.x.dot(dir).hypot(ratio * frame.y.dot(dir));
        match surface {
            // Ebene Flächen stehen nicht in `BodyPoints::curved`; ihre Punkte sind Kantenpunkte.
            Surface::Plane { .. } => (f64::INFINITY, f64::NEG_INFINITY),
            Surface::Cylinder { frame, radius } => {
                let r = radius.abs() * across(frame);
                join(around(frame, self.v.0, r), around(frame, self.v.1, r))
            }
            Surface::Cone {
                frame,
                radius,
                slope,
            } => {
                let r = |v: f64| (radius + slope * v).abs() * across(frame);
                join(
                    around(frame, self.v.0, r(self.v.0)),
                    around(frame, self.v.1, r(self.v.1)),
                )
            }
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => {
                let r = major * squeezed(frame, minor / major);
                join(around(frame, self.v.0, r), around(frame, self.v.1, r))
            }
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => {
                let r = |v: f64| (radius + slope * v).abs() * squeezed(frame, *ratio);
                join(
                    around(frame, self.v.0, r(self.v.0)),
                    around(frame, self.v.1, r(self.v.1)),
                )
            }
            Surface::Sphere { frame, radius } => around(frame, 0.0, radius.abs()),
            Surface::Torus {
                frame,
                major,
                minor,
            } => around(frame, 0.0, major.abs() * across(frame) + minor.abs()),
            Surface::Nurbs(d) => {
                let s = d.surface();
                let (nu, nv) = s.counts();
                span_of(
                    (0..nu).flat_map(|i| (0..nv).map(move |j| s.control_at(i, j))),
                    point,
                    dir,
                )
            }
        }
    }
}

/// Bereich der Fläche `f` entlang ihrer Achse (nur für Zylinder und Kegel von Bedeutung), aus
/// ihrem Rand; `Face::patch` taugt dafür nicht, es bleibt nach einem Schnitt auf dem alten Stand.
/// Bei einem Kegel ohne Innenschleife und ohne Naht kann die Spitze im Inneren liegen, sie zählt
/// dann mit.
fn axial_range(solid: &Solid, f: &Face, disc: &Discretizer) -> (f64, f64) {
    let (Surface::Cylinder { frame, .. }
    | Surface::Cone { frame, .. }
    | Surface::EllipticCylinder { frame, .. }
    | Surface::EllipticCone { frame, .. }) = &f.surface
    else {
        return (0.0, 0.0);
    };
    let height = |p: DVec3| (p - frame.origin).dot(frame.z);
    let mut v: Vec<f64> = Vec::new();
    for he in std::iter::once(&f.outer)
        .chain(&f.inner)
        .flat_map(|l| &l.half_edges)
    {
        let e = &solid.edges[he.edge];
        // Die Ecken auch für Kanten ohne Linienzug (Kegelspitze).
        v.extend([e.start, e.end].map(|i| height(solid.vertices[i].point)));
        v.extend(disc.edge_polyline(solid, he.edge).into_iter().map(height));
    }
    if let Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. } =
        &f.surface
        && *slope != 0.0
        && f.inner.is_empty()
    {
        let outer = &f.outer.half_edges;
        let seam = outer
            .iter()
            .enumerate()
            .any(|(i, a)| outer[..i].iter().any(|b| b.edge == a.edge));
        if !seam {
            v.push(-radius / slope);
        }
    }
    v.into_iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
            (lo.min(t), hi.max(t))
        })
}

/// Netzpunkte nur der Fläche `face`; `None` ohne Netz.
fn face_points(solid: &Solid, face: Id<Face>, disc: &Discretizer) -> Option<Vec<DVec3>> {
    mesh_face_points(&tessellate_face(solid, face, disc).ok()?, face)
}

impl<'a> SolidExtents<'a> {
    pub(crate) fn new(solids: &'a [&'a Solid]) -> Self {
        Self {
            solids,
            bodies: solids.iter().map(|_| OnceCell::new()).collect(),
            half: OnceCell::new(),
        }
    }

    /// Die Körper.
    pub(crate) fn solids(&self) -> &'a [&'a Solid] {
        self.solids
    }

    fn body(&self, body: usize) -> Option<(&'a Solid, &BodyPoints)> {
        let solid = *self.solids.get(body)?;
        Some((
            solid,
            self.bodies[body].get_or_init(|| BodyPoints::new(solid)),
        ))
    }

    /// Bereich von `(q − point) · dir` über die Netzpunkte `q` des Körpers `body`; `None` ohne
    /// Punkte oder wenn eine nötige Fläche sich nicht vernetzen lässt.
    pub(crate) fn interval(&self, body: usize, point: DVec3, dir: DVec3) -> Option<(f64, f64)> {
        let (solid, pts) = self.body(body)?;
        pts.interval(solid, point, dir)
    }

    /// Die Punkte der Fläche `face` des Körpers `body`; wie [`solid_face_points`].
    pub(crate) fn face_points(&self, body: usize, face: Id<Face>) -> Option<Vec<DVec3>> {
        let (solid, pts) = self.body(body)?;
        face_points(solid, face, &pts.disc)
    }

    /// Hüllquader des Körpers `body`; wie [`solid_bounds`].
    pub(crate) fn bounds(&self, body: usize) -> Option<(DVec3, DVec3)> {
        let axis = |dir| self.interval(body, DVec3::ZERO, dir);
        let (x, y, z) = (axis(DVec3::X)?, axis(DVec3::Y)?, axis(DVec3::Z)?);
        Some((DVec3::new(x.0, y.0, z.0), DVec3::new(x.1, y.1, z.1)))
    }

    /// Halbe Kante des gezeichneten Ebenenrechtecks über alle Körper (wie
    /// [`crate::include_plane_half`]), einmal gerechnet.
    pub(crate) fn include_half(&self) -> f64 {
        *self.half.get_or_init(|| {
            plane_half_for_bounds((0..self.solids.len()).filter_map(|i| self.bounds(i)))
        })
    }

    /// Zahl der bisher vernetzten gekrümmten Flächen.
    #[cfg(test)]
    fn meshed_faces(&self) -> usize {
        self.bodies
            .iter()
            .filter_map(OnceCell::get)
            .flat_map(|b| &b.curved)
            .filter(|f| f.mesh.get().is_some())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_kernel::boolean::{BoolOp, boolean};
    use planora_kernel::{AnalyticKernel, Curve, Kernel, Profile, ProfileLoop, Segment};
    use planora_math::nurbs::NurbsCurve;
    use planora_math::{DMat4, DVec2, PI, TAU, Tolerance};
    use std::sync::Arc;

    fn k() -> AnalyticKernel {
        AnalyticKernel::default()
    }

    fn moved(s: &Solid, m: DMat4) -> Solid {
        k().transform(s, &m).unwrap()
    }

    fn cut(a: &Solid, b: &Solid) -> Solid {
        boolean(a, b, BoolOp::Difference, &Tolerance::default()).unwrap()
    }

    fn elliptic_prism() -> Solid {
        let c = NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 20.0, DVec3::Y * 9.0, 0.0, TAU);
        let outer = ProfileLoop::nurbs_loop(c.unwrap()).unwrap();
        let holes = vec![];
        k().extrude(&Profile { outer, holes }, &Frame::WORLD, 7.0)
            .unwrap()
    }

    fn revolved(start: DVec2, segments: Vec<Segment>) -> Solid {
        k().revolve(&ProfileLoop { start, segments }, &Frame::WORLD)
            .unwrap()
    }

    /// Scheibe mit halbem Torus außen.
    fn torus_disc() -> Solid {
        let line = |x, y| Segment::Line {
            to: DVec2::new(x, y),
        };
        let arc = Segment::Arc {
            center: DVec2::new(30.0, 0.0),
            sweep: PI,
        };
        revolved(
            DVec2::new(0.0, -5.0),
            vec![line(30.0, -5.0), arc, line(0.0, 5.0)],
        )
    }

    /// Drehkörper mit bauchiger Freiformwand: Das Äußerste liegt im Inneren der Fläche.
    fn barrel() -> Solid {
        let pts = [(10.0, 0.0), (16.0, 12.0), (10.0, 20.0)].map(|(x, y)| DVec3::new(x, y, 0.0));
        let curve = NurbsCurve::natural_cubic(&pts, &[0.0, 1.0, 2.0]).unwrap();
        revolved(
            DVec2::ZERO,
            vec![
                Segment::Line {
                    to: DVec2::new(10.0, 0.0),
                },
                Segment::Nurbs {
                    curve: Arc::new(curve),
                },
                Segment::Line {
                    to: DVec2::new(0.0, 20.0),
                },
            ],
        )
    }

    /// Quader 40 × 30 × 20 mit einer runden Bohrung in der Mitte.
    fn bored_box() -> Solid {
        let tool = moved(
            &k().make_cylinder(6.0, 40.0).unwrap(),
            DMat4::from_translation(DVec3::new(20.0, 15.0, -10.0)),
        );
        cut(&k().make_box(DVec3::new(40.0, 30.0, 20.0)).unwrap(), &tool)
    }

    /// `solid` (Zylinder oder Kegel um die Weltachse z) entlang y auf `k` gestaucht: Kreise werden
    /// Ellipsen, die Mantelfläche elliptisch. Naht und Ecken liegen bei y = 0 und bleiben.
    fn squashed(solid: &Solid, k: f64) -> Solid {
        let mut out = solid.clone();
        for (id, e) in solid.edges.iter() {
            if let Curve::Circle { frame, radius } = &e.curve {
                assert!(frame.x.cross(DVec3::X).length() < 1e-12, "{frame:?}");
                out.edges[id].curve = Curve::Ellipse {
                    frame: *frame,
                    major: *radius,
                    minor: k * radius,
                };
            }
        }
        for (id, f) in solid.faces.iter() {
            out.faces[id].surface = match &f.surface {
                Surface::Cylinder { frame, radius } => Surface::EllipticCylinder {
                    frame: *frame,
                    major: *radius,
                    minor: k * radius,
                },
                Surface::Cone {
                    frame,
                    radius,
                    slope,
                } => Surface::EllipticCone {
                    frame: *frame,
                    radius: *radius,
                    slope: *slope,
                    ratio: k,
                },
                s => s.clone(),
            };
        }
        out
    }

    fn bodies() -> Vec<(&'static str, Solid)> {
        let cone = k().make_cone(12.0, 30.0).unwrap();
        let half_space = moved(
            &k().make_box(DVec3::splat(200.0)).unwrap(),
            DMat4::from_translation(DVec3::new(3.0, -100.0, -100.0)),
        );
        let ball = k().make_sphere(15.0).unwrap();
        let cylinder = k().make_cylinder(10.0, 30.0).unwrap();
        vec![
            (
                "Quader",
                k().make_box(DVec3::new(40.0, 30.0, 20.0)).unwrap(),
            ),
            ("Quader mit Bohrung", bored_box()),
            ("Zylinder, elliptisch", squashed(&cylinder, 0.4)),
            ("Kegel, elliptisch", squashed(&cone, 0.4)),
            ("Zylinder, beschnitten", cut(&cylinder, &half_space)),
            ("Zylinder", cylinder),
            ("Kegel, beschnitten", cut(&cone, &half_space)),
            ("Kegel", cone),
            ("Kugel, beschnitten", cut(&ball, &half_space)),
            ("Kugel", ball),
            ("Torusscheibe, beschnitten", cut(&torus_disc(), &half_space)),
            ("Torusscheibe", torus_disc()),
            ("Ellipsenprisma", elliptic_prism()),
            ("Fass", barrel()),
        ]
    }

    /// Dieselben Bereiche wie am ganzen Netz, gerade und schräg, auch an gedrehten Körpern.
    #[test]
    fn extents_match_the_full_mesh() {
        let turn = DMat4::from_axis_angle(DVec3::new(1.0, 2.0, 0.5).normalize(), 0.7)
            * DMat4::from_translation(DVec3::new(50.0, -20.0, 8.0));
        let dirs = [
            DVec3::X,
            DVec3::Y,
            DVec3::Z,
            DVec3::NEG_X,
            DVec3::new(1.0, 1.0, 0.0).normalize(),
            DVec3::new(-0.3, 0.8, 0.52).normalize(),
            DVec3::new(0.1, -0.05, 1.0).normalize(),
        ];
        let point = DVec3::new(3.0, -7.0, 11.0);
        for (name, solid) in bodies() {
            for s in [&moved(&solid, turn), &solid] {
                let solids = [s];
                let mesh = fixed_mesh(s).unwrap();
                for dir in dirs {
                    let want = interval(mesh.positions.iter().copied(), point, dir).unwrap();
                    let got = SolidExtents::new(&solids).interval(0, point, dir).unwrap();
                    assert!(
                        (want.0 - got.0).abs() < 1e-8 && (want.1 - got.1).abs() < 1e-8,
                        "{name}, {dir}: {got:?} statt {want:?}"
                    );
                }
                let (want, got) = (
                    solid_bounds(s).unwrap(),
                    SolidExtents::new(&solids).bounds(0).unwrap(),
                );
                assert!(
                    want.0.abs_diff_eq(got.0, 1e-8) && want.1.abs_diff_eq(got.1, 1e-8),
                    "{name}: {got:?} statt {want:?}"
                );
            }
        }
    }

    /// Flächen, die nicht über den Umriss ragen, werden nicht vernetzt; ein Bauch schon.
    #[test]
    fn only_protruding_faces_are_meshed() {
        let s = bored_box();
        let solids = [&s];
        let e = SolidExtents::new(&solids);
        e.bounds(0).unwrap();
        e.include_half();
        assert_eq!(e.meshed_faces(), 0);
        let s = barrel();
        let solids = [&s];
        let e = SolidExtents::new(&solids);
        assert_eq!(e.interval(0, DVec3::ZERO, DVec3::Z), Some((0.0, 20.0)));
        assert_eq!(e.meshed_faces(), 0);
        let (_, hi) = e.interval(0, DVec3::ZERO, DVec3::X).unwrap();
        assert!(hi > 15.0, "{hi}");
        assert!(e.meshed_faces() > 0);
    }
}
