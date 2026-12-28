//! Größe und Mitte der Konstruktionsebenen wie in Fusion (M-B3, gemessen an
//! `ConstructionPlane.displayBounds`): das Rechteck des Bezugs in U und V der Ebene, je Seite um
//! 10 % verlängert. Die Grundebenen sind ein festes Quadrat im positiven Viertel. Die Größe der
//! Körper im Dokument spielt keine Rolle.
//!
//! Gemessen sind Versatz, Mittelebene, Tangentialebene, drei Punkte, zwei Kanten und Winkel; bei
//! „Entlang Pfad“ nur ein einziges Maß. Die lotrechte Ebene ist nicht gemessen und folgt derselben
//! Regel.

use crate::axes::{display_segment, origin_axis_segment, ucs_axis_segment};
use crate::model::{Document, FeatureId, StandardPlane, include_plane_half};
use crate::pattern::construct::ConstructionRef;
use crate::plane_rect::{PLANE_MIN_HALF_MM, interval, plane_rect_center, solid_face_points};
use crate::planes::{AxisRef, PerpBase, PlaneBase, PlaneDef, resolve_plane_base, resolve_point};
use crate::refs::{FaceRef, resolve_edge, resolve_face};
use planora_kernel::bounds::curve_extremes_along;
use planora_kernel::{Solid, Surface};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::CurveKind;

/// Bereich der Grundebenen in U und V (mm).
pub const ORIGIN_PLANE_SPAN_MM: (f64, f64) = (2.5, 20.0);
/// Überstand des Rechtecks über seinen Bezug, je Seite, als Anteil der Länge.
pub const PLANE_OVERHANG: f64 = 0.1;
/// Halbe Kante einer Ebene entlang eines Pfads. Gemessen an einer Kante von 100 mm; ob das Maß vom
/// Pfad abhängt, ist nicht belegt.
pub const PATH_PLANE_HALF_MM: f64 = 20.0;

/// Rechteck einer Ebene: `frame` hat seinen Ursprung in der Mitte, `half` sind die halben Kanten
/// entlang x und y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneExtent {
    pub frame: Frame,
    pub half: DVec2,
}

impl PlaneExtent {
    /// Eckpunkte, reihum.
    pub fn corners(&self) -> [DVec3; 4] {
        let (x, y) = (self.frame.x * self.half.x, self.frame.y * self.half.y);
        let c = self.frame.origin;
        [c - x - y, c + x - y, c + x + y, c - x + y]
    }

    /// Rechteck in der Ebene `frame` mit den Bereichen `u` und `v`. Ein Bereich ohne Breite
    /// bekommt die des anderen (Quadrat); `None`, wenn beide keine haben.
    fn from_spans(frame: &Frame, u: (f64, f64), v: (f64, f64)) -> Option<PlaneExtent> {
        const FLAT: f64 = 1e-9;
        let mid = |(lo, hi): (f64, f64)| 0.5 * (lo + hi);
        let mut half = DVec2::new(u.1 - u.0, v.1 - v.0) * 0.5;
        if half.x <= FLAT {
            half.x = half.y;
        } else if half.y <= FLAT {
            half.y = half.x;
        }
        let origin = frame.origin + frame.x * mid(u) + frame.y * mid(v);
        (origin.is_finite() && half.is_finite() && half.min_element() > FLAT).then_some(
            PlaneExtent {
                frame: Frame { origin, ..*frame },
                half,
            },
        )
    }

    /// Hüllrechteck der Punkte, senkrecht in die Ebene `frame` gelegt.
    fn around(frame: &Frame, pts: &[DVec3]) -> Option<PlaneExtent> {
        let (u, v) = spans(frame, pts)?;
        PlaneExtent::from_spans(frame, u, v)
    }

    fn grown(mut self) -> PlaneExtent {
        self.half *= 1.0 + 2.0 * PLANE_OVERHANG;
        self
    }

    fn square(frame: &Frame, center: DVec3, half: f64) -> PlaneExtent {
        PlaneExtent {
            frame: Frame {
                origin: plane_rect_center(frame, Some(center)),
                ..*frame
            },
            half: DVec2::splat(half),
        }
    }
}

type Spans = ((f64, f64), (f64, f64));

fn spans(frame: &Frame, pts: &[DVec3]) -> Option<Spans> {
    let along = |dir| interval(pts.iter().copied(), frame.origin, dir);
    Some((along(frame.x)?, along(frame.y)?))
}

/// Das feste Rechteck der Grundebene `p`.
pub fn origin_plane_extent(p: StandardPlane) -> PlaneExtent {
    let (lo, hi) = ORIGIN_PLANE_SPAN_MM;
    let frame = p.frame();
    PlaneExtent {
        frame: Frame {
            origin: (frame.x + frame.y) * (0.5 * (lo + hi)),
            ..frame
        },
        half: DVec2::splat(0.5 * (hi - lo)),
    }
}

/// Rechteck der Kinderebene eines BKS mit der Lage `frame`: mittig auf seinem Ursprung, `half`
/// aus [`include_plane_half`]. Seine Größe ist in Fusion nicht gemessen.
pub fn ucs_plane_extent(frame: &Frame, half: f64) -> PlaneExtent {
    PlaneExtent::square(frame, frame.origin, half)
}

/// Rechteck einer Ebene mit der Definition `def` und der berechneten Lage `frame`; `solids` sind
/// die Körper, aus denen auch `frame` stammt. Lässt sich ein Bezug nicht auflösen, steht ein
/// Quadrat um den Ursprung der Ebene da.
pub fn plane_extent(
    doc: &Document,
    def: &PlaneDef,
    frame: &Frame,
    solids: &[&Solid],
    tol: &Tolerance,
) -> PlaneExtent {
    def_extent(doc, def, frame, solids, tol)
        .unwrap_or_else(|| PlaneExtent::square(frame, frame.origin, PLANE_MIN_HALF_MM))
}

fn def_extent(
    doc: &Document,
    def: &PlaneDef,
    frame: &Frame,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Option<PlaneExtent> {
    let dirs = [frame.x, frame.y];
    let face = |r: &FaceRef| face_points(r, dirs, solids, tol);
    let base = |b: &PlaneBase| base_points(doc, b, dirs, solids, tol);
    let around = |pts: &[DVec3]| Some(PlaneExtent::around(frame, pts)?.grown());
    match def {
        PlaneDef::Offset { base: b, .. } => around(&base(b)?),
        PlaneDef::Mid { a, b } => {
            // Mittel der beiden Bereiche, wie bei der Achse durch zwei Ebenen; gemessen ist nur der
            // Fall gleich großer Bezüge.
            let (ua, va) = spans(frame, &base(a)?)?;
            let (ub, vb) = spans(frame, &base(b)?)?;
            Some(PlaneExtent::from_spans(frame, mean(ua, ub), mean(va, vb))?.grown())
        }
        PlaneDef::Angle { axis, .. } => {
            let (p, q) = axis_ends(doc, axis, solids, tol)?;
            let half = 0.5 * p.distance(q);
            (half > 0.0).then(|| PlaneExtent::square(frame, (p + q) * 0.5, half).grown())
        }
        PlaneDef::ThreePoints(points) => {
            let pts: Option<Vec<DVec3>> = points
                .iter()
                .map(|p| resolve_point(doc, p, solids, tol).ok())
                .collect();
            around(&pts?)
        }
        PlaneDef::Tangent { face: r, .. } => around(&face(r)?),
        PlaneDef::Perpendicular { base: b, .. } => around(&match b {
            PerpBase::Flat(b) => base(b)?,
            PerpBase::Curved(r) => face(r)?,
        }),
        PlaneDef::TwoEdges { a, b } => {
            let (a0, a1) = axis_ends(doc, a, solids, tol)?;
            let (b0, b1) = axis_ends(doc, b, solids, tol)?;
            around(&[a0, a1, b0, b1])
        }
        PlaneDef::AlongPath { .. } => {
            Some(PlaneExtent::square(frame, frame.origin, PATH_PLANE_HALF_MM))
        }
    }
}

/// Mittel der Anfänge und Mittel der Enden zweier Bereiche (M-B4).
pub(crate) fn mean(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1))
}

/// Punkte, deren Hülle entlang `dirs` die des Bezugs `base` ist: Fläche oder Ecken der Ebene.
fn base_points(
    doc: &Document,
    base: &PlaneBase,
    dirs: [DVec3; 2],
    solids: &[&Solid],
    tol: &Tolerance,
) -> Option<Vec<DVec3>> {
    if let PlaneBase::Face(r) = base {
        return face_points(r, dirs, solids, tol);
    }
    let rect = base_extent(doc, base, &|| include_plane_half(solids), tol)?;
    Some(rect.corners().to_vec())
}

/// Rechteck einer Ebene als Bezug; `None` für Flächen und unauflösbare Ebenen. `ucs_half` ist die
/// halbe Kante einer Kinderebene eines BKS.
pub(crate) fn base_extent(
    doc: &Document,
    base: &PlaneBase,
    ucs_half: &dyn Fn() -> f64,
    tol: &Tolerance,
) -> Option<PlaneExtent> {
    match base {
        PlaneBase::Standard(p) => Some(origin_plane_extent(*p)),
        PlaneBase::Plane(id) => doc.plane_extent(*id, ucs_half),
        PlaneBase::Ucs(..) => {
            let frame = resolve_plane_base(doc, base, &[], tol).ok()?;
            Some(ucs_plane_extent(&frame, ucs_half()))
        }
        PlaneBase::Face(_) => None,
    }
}

/// Randpunkte der Fläche samt Scheiteln entlang `dirs`; bei Kugel, Torus und Freiform dazu ihre
/// Netzpunkte.
fn face_points(
    r: &FaceRef,
    dirs: [DVec3; 2],
    solids: &[&Solid],
    tol: &Tolerance,
) -> Option<Vec<DVec3>> {
    let found = resolve_face(solids, r, tol).ok()?;
    let solid = solids[found.body];
    let face = &solid.faces[found.face];
    let mut pts: Vec<DVec3> = std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|l| &l.half_edges)
        .flat_map(|h| {
            let e = &solid.edges[h.edge];
            curve_extremes_along(&e.curve, e.t0, e.t1, &dirs)
        })
        .collect();
    if matches!(
        face.surface,
        Surface::Sphere { .. } | Surface::Torus { .. } | Surface::Nurbs(_)
    ) {
        pts.extend(solid_face_points(solid, found.face)?);
    }
    Some(pts)
}

/// Enden der Achse oder Kante `axis`, ohne den Überstand einer Kantenachse.
fn axis_ends(
    doc: &Document,
    axis: &AxisRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Option<(DVec3, DVec3)> {
    match axis {
        AxisRef::Standard(a) => Some(origin_axis_segment(*a)),
        AxisRef::Ucs(id, a) => Some(ucs_axis_segment(&doc.ucs_frame(*id)?, *a)),
        AxisRef::Construction(id) => {
            Some(display_segment(&doc.axis_line(*id)?, PLANE_MIN_HALF_MM))
        }
        AxisRef::Edge(e) => {
            let found = resolve_edge(solids, e, tol).ok()?;
            let solid = solids[found.body];
            let e = &solid.edges[found.edge];
            Some((
                solid.vertices[e.start].point,
                solid.vertices[e.end].point,
            ))
        }
        AxisRef::SketchLine { sketch, curve } => {
            let sk = doc.sketch_of(*sketch)?;
            let CurveKind::Line { a, b } = sk.curve(*curve)?.kind else {
                return None;
            };
            Some((sk.point_world(a).ok()?, sk.point_world(b).ok()?))
        }
    }
}

impl Document {
    /// Rechteck der Konstruktionsebene `id`, wie die Ansicht sie zeichnet und „3D-Geometrie
    /// einbeziehen“ sie einzieht; `None` wie bei [`Document::plane_frame`]. Eine Kopie hat das
    /// Rechteck ihres Vorbilds an der neuen Lage. `ucs_half` ist die halbe Kante der Kinderebene
    /// eines BKS, gebraucht nur für deren Kopien.
    pub fn plane_extent(&self, id: FeatureId, ucs_half: &dyn Fn() -> f64) -> Option<PlaneExtent> {
        let frame = self.plane_frame(id)?;
        if id.copy_number().is_none() {
            return self.feature(id)?.result.as_ref()?.extent;
        }
        let (ConstructionRef::Plane(base), motion) = self.copy_origin(id)? else {
            return None;
        };
        let source = base_extent(self, base, ucs_half, &Tolerance::default())?;
        let origin = motion.transform_point3(source.frame.origin);
        origin.is_finite().then_some(PlaneExtent {
            frame: Frame { origin, ..frame },
            half: source.half,
        })
    }
}
