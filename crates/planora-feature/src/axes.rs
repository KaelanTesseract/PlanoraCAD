//! Konstruktionsachsen (TP 5c): Achse durch eine Drehfläche, senkrecht auf einer Fläche an einem
//! Punkt, Schnitt zweier Ebenen, Gerade durch zwei Punkte, Achse einer Kante und senkrecht zu
//! einer Ebene durch einen Punkt, als eigene Features wie in Autodesk Fusion. Eine Achse erzeugt
//! keinen Körper, nur eine Gerade ([`AxisLine`]); Ebenen unter Winkel, Drehungen und Zugrichtungen
//! können sich darauf beziehen.
//!
//! Die Rechnung ist rein: Sie liest die sichtbaren Körper und berechneten Skizzen und Ebenen
//! früherer Features, ändert nichts.

use crate::error::FeatureError;
use crate::model::{Document, FeatureId, FeatureStatus};
use crate::planes::{
    PlaneBase, PointRef, computed_sketch, edge_dependencies, fusion_normal, resolve_plane_base,
    resolve_point, sketch_fusion_normal,
};
use crate::refs::{EdgeRef, FaceRef, resolve_edge, resolve_face};
use planora_i18n::tr;
use planora_kernel::boolean::{Containment, face_geom, face_polys, point_in_face_at};
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Tolerance};
use planora_sketch::{CurveId, CurveKind};

/// Mindestüberstand der angezeigten Achse über ihre Quelle (mm).
pub const AXIS_MIN_OVERHANG_MM: f64 = 2.0;

/// Proben je Kante der Fläche für die Ausdehnung einer Achse durch eine Drehfläche.
const SPAN_SAMPLES: usize = 16;

/// Kante als Quelle einer Achse: Körperkante oder Kurve einer Skizze.
#[derive(Clone, Debug, PartialEq)]
pub enum AxisEdgeRef {
    Body(EdgeRef),
    Sketch { sketch: FeatureId, curve: CurveId },
}

/// Art und Eingaben einer Konstruktionsachse (Reihenfolge wie in der Spec).
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "few axes per document; the plain tuple of two references keeps the interface simple"
)]
pub enum AxisDef {
    /// Durch eine Zylinder-, Kegel- oder Torusfläche (ihre Drehachse).
    Revolved(FaceRef),
    /// Senkrecht auf einer Fläche an dem Punkt der Fläche, der `at` (Weltkoordinaten, mm) am
    /// nächsten liegt.
    PerpAtPoint { face: FaceRef, at: DVec3 },
    /// Schnittgerade zweier Ebenen.
    TwoPlanes(PlaneBase, PlaneBase),
    /// Gerade durch zwei Punkte, vom ersten zum zweiten.
    TwoPoints(PointRef, PointRef),
    /// Gerade Kante oder Skizzenlinie als Gerade; Kreis oder Kreisbogen als seine Mittelachse.
    Edge(AxisEdgeRef),
    /// Senkrecht zur Ebene durch den Punkt (Lot auf die Ebene).
    PerpToFace { plane: PlaneBase, point: PointRef },
}

/// Feature „Achse“ (Konstruktionsachse).
#[derive(Clone, Debug, PartialEq)]
pub struct AxisFeature {
    pub def: AxisDef,
}

/// Berechnete Konstruktionsachse: Punkt, Einheitsrichtung und der Bereich der Quelle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisLine {
    pub point: DVec3,
    /// Einheitsvektor.
    pub dir: DVec3,
    /// Bereich der Quelle entlang `dir` ab `point` (mm); `None` bei unbegrenzter Quelle.
    pub span: Option<(f64, f64)>,
}

impl AxisFeature {
    /// Features, auf die die Achse verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut d = Vec::new();
        match &self.def {
            AxisDef::Revolved(face) | AxisDef::PerpAtPoint { face, .. } => {
                d.push(FeatureId(face.origin));
            }
            AxisDef::TwoPlanes(a, b) => {
                a.dependencies(&mut d);
                b.dependencies(&mut d);
            }
            AxisDef::TwoPoints(a, b) => {
                a.dependencies(&mut d);
                b.dependencies(&mut d);
            }
            AxisDef::Edge(AxisEdgeRef::Body(e)) => edge_dependencies(e, &mut d),
            AxisDef::Edge(AxisEdgeRef::Sketch { sketch, .. }) => d.push(*sketch),
            AxisDef::PerpToFace { plane, point } => {
                plane.dependencies(&mut d);
                point.dependencies(&mut d);
            }
        }
        d
    }

    /// Liest die Achse Flächen oder Kanten der sichtbaren Körper? Dann hängt ihr Ergebnis von
    /// allen sichtbaren Körpern ab (eine Fläche kann nach einer Booleschen Operation in einem
    /// anderen Körper liegen).
    pub(crate) fn reads_bodies(&self) -> bool {
        let point = |p: &PointRef| matches!(p, PointRef::EdgeEnd { .. });
        match &self.def {
            AxisDef::Revolved(_) | AxisDef::PerpAtPoint { .. } => true,
            AxisDef::TwoPlanes(a, b) => a.reads_bodies() || b.reads_bodies(),
            AxisDef::TwoPoints(a, b) => point(a) || point(b),
            AxisDef::Edge(AxisEdgeRef::Body(_)) => true,
            AxisDef::Edge(AxisEdgeRef::Sketch { .. }) => false,
            AxisDef::PerpToFace { plane, point: p } => plane.reads_bodies() || point(p),
        }
    }

    /// Alle Zahlen (für die Bereichsprüfung).
    pub(crate) fn numbers(&self) -> Vec<f64> {
        match &self.def {
            AxisDef::PerpAtPoint { at, .. } => at.to_array().to_vec(),
            _ => Vec::new(),
        }
    }
}

impl Document {
    /// Berechnete Gerade der Konstruktionsachse `id`; nur bei Status `Ok`, sonst (und für andere
    /// Features) `None`.
    pub fn axis_line(&self, id: FeatureId) -> Option<AxisLine> {
        let f = self.feature(id)?;
        if f.status != FeatureStatus::Ok {
            return None;
        }
        f.result.as_ref()?.axis
    }
}

fn invalid(key: String) -> FeatureError {
    FeatureError::InvalidInput(key)
}

/// Berechnet die Gerade der Achse aus den sichtbaren Körpern `solids` (rein; die App nutzt es
/// auch für die Vorschau ihres Fensters, ohne das Dokument zu ändern).
pub fn compute_axis(
    doc: &Document,
    af: &AxisFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    match &af.def {
        AxisDef::Revolved(face) => revolved_axis(face, solids, tol),
        AxisDef::PerpAtPoint { face, at } => perp_at_point(face, *at, solids, tol),
        AxisDef::TwoPlanes(a, b) => {
            let fa = resolve_plane_base(doc, a, solids, tol)?;
            let fb = resolve_plane_base(doc, b, solids, tol)?;
            let d = fa.z.cross(fb.z);
            if d.length() < tol.angular {
                return Err(invalid(tr!("feature-axis-parallel-planes")));
            }
            // Punkt der Schnittgeraden, der dem Ursprung am nächsten liegt.
            let (ca, cb) = (fa.z.dot(fa.origin), fb.z.dot(fb.origin));
            let point = (fb.z.cross(d) * ca + d.cross(fa.z) * cb) / d.length_squared();
            // Richtung wie in Fusion: Fusion-Normale der ersten × der zweiten Ebene (bei uns hat XZ
            // den Rahmen-z −Y, Fusion +Y).
            let dir = fusion_normal(doc, a, solids, tol)?
                .cross(fusion_normal(doc, b, solids, tol)?)
                .normalize_or_zero();
            if dir == DVec3::ZERO {
                return Err(invalid(tr!("feature-axis-parallel-planes")));
            }
            Ok(AxisLine {
                point,
                dir,
                span: None,
            })
        }
        AxisDef::TwoPoints(a, b) => {
            let pa = resolve_point(doc, a, solids, tol)?;
            let pb = resolve_point(doc, b, solids, tol)?;
            let dist = pa.distance(pb);
            if dist <= tol.linear {
                return Err(invalid(tr!("feature-axis-same-point")));
            }
            Ok(AxisLine {
                point: pa,
                dir: (pb - pa) / dist,
                span: Some((0.0, dist)),
            })
        }
        AxisDef::Edge(AxisEdgeRef::Body(e)) => body_edge_axis(e, solids, tol),
        AxisDef::Edge(AxisEdgeRef::Sketch { sketch, curve }) => {
            sketch_curve_axis(doc, *sketch, *curve, solids, tol)
        }
        AxisDef::PerpToFace { plane, point } => {
            let frame = resolve_plane_base(doc, plane, solids, tol)?;
            let p = resolve_point(doc, point, solids, tol)?;
            let foot = p - frame.z * (p - frame.origin).dot(frame.z);
            Ok(AxisLine {
                point: foot,
                dir: fusion_normal(doc, plane, solids, tol)?,
                span: None,
            })
        }
    }
}

/// Drehachse einer Zylinder-, Kegel- oder Torusfläche; der Bereich folgt den Rändern der Fläche.
fn revolved_axis(
    face: &FaceRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    let found = resolve_face(solids, face, tol)?;
    let solid = solids[found.body];
    let f = &solid.faces[found.face];
    let (Surface::Cylinder { frame, .. }
    | Surface::Cone { frame, .. }
    | Surface::Torus { frame, .. }) = &f.surface
    else {
        return Err(invalid(tr!("feature-axis-face-kind")));
    };
    let (point, dir) = (frame.origin, frame.z);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut take = |p: DVec3| {
        let t = (p - point).dot(dir);
        if t.is_finite() {
            lo = lo.min(t);
            hi = hi.max(t);
        }
    };
    for l in std::iter::once(&f.outer).chain(&f.inner) {
        for he in &l.half_edges {
            let e = &solid.edges[he.edge];
            take(solid.vertices[e.start].point);
            take(solid.vertices[e.end].point);
            for i in 0..=SPAN_SAMPLES {
                let t = e.t0 + (e.t1 - e.t0) * (i as f64 / SPAN_SAMPLES as f64);
                take(e.curve.point(t));
            }
        }
    }
    let span = (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi));
    Ok(AxisLine { point, dir, span })
}

/// Senkrechte auf der Fläche an dem Punkt, der `at` am nächsten liegt.
fn perp_at_point(
    face: &FaceRef,
    at: DVec3,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    let off = || invalid(tr!("feature-axis-point-off-face"));
    let found = resolve_face(solids, face, tol)?;
    let solid = solids[found.body];
    let f = &solid.faces[found.face];
    let (u, v) = match &f.surface {
        // Eine Freiformfläche ohne nächsten Punkt (Suche ohne Ergebnis) gilt als „daneben“.
        Surface::Nurbs(d) => {
            let (u, v, _) = d.closest(at, None).ok_or_else(off)?;
            (u, v)
        }
        s => s.project(at),
    };
    let point = f.surface.point(u, v);
    let mut dir = f.surface.normal(u, v).normalize_or_zero();
    if !(point.is_finite() && dir.is_finite()) || dir == DVec3::ZERO {
        return Err(off());
    }
    // Nach außen, wie die Flächennormale von `plane_of_face`.
    if !f.same_sense {
        dir = -dir;
    }
    let geom = face_geom(solid, found.face);
    let polys = face_polys(&geom);
    if point_in_face_at(&geom, &polys, point, (u, v), tol) == Containment::Outside {
        return Err(off());
    }
    Ok(AxisLine {
        point,
        dir,
        span: None,
    })
}

/// Achse einer Körperkante: Gerade (Anfang → Ende) oder Mittelachse eines Kreises.
fn body_edge_axis(
    e: &EdgeRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    let found = resolve_edge(solids, e, tol)?;
    let solid = solids[found.body];
    let edge = &solid.edges[found.edge];
    match &edge.curve {
        Curve::Line { .. } => {
            let (p0, p1) = (
                solid.vertices[edge.start].point,
                solid.vertices[edge.end].point,
            );
            line_axis(p0, p1)
        }
        Curve::Circle { frame, .. } => Ok(AxisLine {
            point: frame.origin,
            dir: frame.z,
            span: None,
        }),
        _ => Err(invalid(tr!("feature-axis-edge-kind"))),
    }
}

/// Gerade von `p0` nach `p1` mit dem Bereich `(0, Länge)`; eine Strecke der Länge 0 ist keine
/// Achse.
fn line_axis(p0: DVec3, p1: DVec3) -> Result<AxisLine, FeatureError> {
    let dir = (p1 - p0).normalize_or_zero();
    if dir == DVec3::ZERO {
        return Err(invalid(tr!("feature-axis-edge-kind")));
    }
    Ok(AxisLine {
        point: p0,
        dir,
        span: Some((0.0, p0.distance(p1))),
    })
}

/// Achse einer Skizzenkurve: Linie als Gerade, Kreis und Kreisbogen als Mittelachse.
fn sketch_curve_axis(
    doc: &Document,
    sketch: FeatureId,
    curve: CurveId,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    let sk = computed_sketch(doc, sketch)?;
    let frame = *sk.frame();
    // Richtung von Kreis und Bogen: Fusion-Skizzennormale (Annahme, nicht messbar).
    let normal = || sketch_fusion_normal(doc, sketch, solids, tol);
    let at = |p| -> Result<DVec3, FeatureError> {
        let xy = sk
            .point_xy(p)
            .map_err(|_| invalid(tr!("feature-plane-point-missing")))?;
        Ok(frame.point(xy.x, xy.y, 0.0))
    };
    match sk.curve(curve).map(|c| c.kind.clone()) {
        Some(CurveKind::Line { a, b }) => line_axis(at(a)?, at(b)?),
        Some(CurveKind::Circle { center, .. } | CurveKind::Arc { center, .. }) => Ok(AxisLine {
            point: at(center)?,
            dir: normal()?,
            span: None,
        }),
        None => Err(invalid(tr!("feature-axis-curve-missing"))),
        _ => Err(invalid(tr!("feature-axis-edge-kind"))),
    }
}

/// Die Strecke, die die App zeichnet: mit Bereich je Ende um ein Zehntel der Länge, mindestens
/// [`AXIS_MIN_OVERHANG_MM`], über die Quelle hinaus verlängert; ohne Bereich `point ± dir · half`
/// (`half` liefert die App aus `plane_rect::plane_half_for_bounds`).
pub fn display_segment(line: &AxisLine, half: f64) -> (DVec3, DVec3) {
    match line.span {
        Some((lo, hi)) => {
            let over = (0.1 * (hi - lo)).max(AXIS_MIN_OVERHANG_MM);
            (
                line.point + line.dir * (lo - over),
                line.point + line.dir * (hi + over),
            )
        }
        None => (line.point - line.dir * half, line.point + line.dir * half),
    }
}
