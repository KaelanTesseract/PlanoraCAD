//! Konstruktionsachsen (TP 5c): Achse durch eine Drehfläche, senkrecht auf einer Fläche an einem
//! Punkt, Schnitt zweier Ebenen, Gerade durch zwei Punkte, Achse einer Kante und senkrecht zu
//! einer Ebene durch einen Punkt, als eigene Features wie in Autodesk Fusion. Eine Achse erzeugt
//! keinen Körper, nur eine Gerade ([`AxisLine`]); Ebenen unter Winkel, Drehungen und Zugrichtungen
//! können sich darauf beziehen.
//!
//! Die Rechnung ist rein: Sie liest die sichtbaren Körper und berechneten Skizzen und Ebenen
//! früherer Features, ändert nichts.

use crate::error::FeatureError;
use crate::model::{
    DEFAULT_CHORD_TOLERANCE, Document, FeatureId, FeatureKind, FeatureStatus, include_plane_half,
};
use crate::pattern::construct::ConstructionGeom;
use crate::plane_rect::{SolidExtents, copy_anchor, interval};
use crate::planes::{
    PlaneBase, PointRef, StdAxis, computed_sketch, edge_dependencies, fusion_normal,
    resolve_plane_base, resolve_point, sketch_fusion_normal,
};
use crate::refs::{EdgeRef, FaceRef, find_face, resolve_edge};
use planora_i18n::tr;
use planora_kernel::boolean::{Containment, FaceGeom, face_geom, face_polys, point_in_face_at};
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, CurveKind};

/// Überstand je Ende als Anteil der Länge (Fusion-Messung): Kante oder Skizzenlinie.
pub const EDGE_AXIS_OVERHANG: f64 = 0.1;
/// Überstand je Ende: Gerade durch zwei Punkte.
pub const TWO_POINTS_AXIS_OVERHANG: f64 = 0.2;
/// Überstand je Ende: Achse durch eine Drehfläche (Anteil der Flächenhöhe).
pub const REVOLVED_AXIS_OVERHANG: f64 = 0.5;
/// Überstand je Ende: senkrecht auf einer Fläche an einem Punkt (Anteil der Körperausdehnung).
pub const PERP_AT_POINT_AXIS_OVERHANG: f64 = 0.2;
/// Überstand je Ende: senkrecht zu einer Körperfläche durch einen Punkt.
pub const PERP_TO_FACE_AXIS_OVERHANG: f64 = 0.5;
/// Überstand je Ende: Schnittgerade zweier Ebenen.
pub const TWO_PLANES_AXIS_OVERHANG: f64 = 0.2;
/// Mindestlänge der Schnittgeraden zweier Körperflächen als Anteil der größten Hüllquaderkante.
pub const TWO_FACES_MIN_PER_BOX_EDGE: f64 = 0.423;
/// Feste Strecke der Schnittgeraden zweier Grundebenen entlang der positiven Weltachse (mm).
pub const ORIGIN_PLANES_AXIS_SPAN_MM: (f64, f64) = (-1.0, 23.5);
/// Feste Strecke einer eingezogenen Ursprungsachse entlang der positiven Weltachse (mm,
/// Fusion-Messung); hängt weder von den Körpern noch vom Zoom ab.
pub const ORIGIN_AXIS_SPAN_MM: (f64, f64) = (1.75, 22.5);
/// Feste Strecke einer eingezogenen BKS-Achse ab dem Ursprung des BKS in Plusrichtung der Achse
/// (mm, Fusion-Messung).
pub const UCS_AXIS_SPAN_MM: (f64, f64) = (11.75, 22.5);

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
    /// Fertige Strecke samt Überstand entlang `dir` ab `point` (mm). `None` nur, wenn sich keine
    /// Strecke bestimmen lässt (etwa ein Körper ohne Netz); dann gilt die halbe Länge der Anzeige,
    /// siehe [`display_segment`].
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
        if id.copy_number().is_some() {
            return match self.construction_copy(id)? {
                ConstructionGeom::Axis(a) => Some(a),
                _ => None,
            };
        }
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
/// auch für die Vorschau ihres Fensters, ohne das Dokument zu ändern). Körper werden
/// dabei nicht ganz trianguliert ([`SolidExtents`]).
pub fn compute_axis(
    doc: &Document,
    af: &AxisFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    let extents = SolidExtents::new(solids);
    match &af.def {
        AxisDef::Revolved(face) => revolved_axis(face, solids, tol),
        AxisDef::PerpAtPoint { face, at } => perp_at_point(face, *at, solids, &extents, tol),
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
            let span = two_planes_span(doc, (a, &fa), (b, &fb), (point, dir), &extents, tol);
            Ok(AxisLine { point, dir, span })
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
                span: Some(with_overhang(0.0, dist, TWO_POINTS_AXIS_OVERHANG)),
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
            let dir = fusion_normal(doc, plane, solids, tol)?;
            // Eine Körperfläche: Körper und Punkt, mit halbem Überstand. Sonst (Konstruktions-,
            // Ursprungs- oder BKS-Ebene, Spec-Festlegung 4) der Fußpunkt ± halbe Kante des
            // gezeichneten Ebenenrechtecks der Körper an dieser Stelle.
            let span = match plane {
                PlaneBase::Face(r) => find_face(solids, r, tol).ok().and_then(|found| {
                    let (lo, hi) = extents.interval(found.body, foot, dir)?;
                    let t = (p - foot).dot(dir);
                    body_span((lo.min(t), hi.max(t)), PERP_TO_FACE_AXIS_OVERHANG)
                }),
                _ => {
                    let h = extents.include_half();
                    Some((-h, h))
                }
            };
            Ok(AxisLine {
                point: foot,
                dir,
                span,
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
    let found = find_face(solids, face, tol)?;
    let solid = solids[found.body];
    let f = &solid.faces[found.face];
    let frame = match &f.surface {
        Surface::Torus { frame, .. } => frame,
        s => s
            .axis_frame()
            .ok_or_else(|| invalid(tr!("feature-axis-face-kind")))?,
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
    let span = (lo.is_finite() && hi.is_finite() && hi > lo)
        .then(|| with_overhang(lo, hi, REVOLVED_AXIS_OVERHANG));
    Ok(AxisLine { point, dir, span })
}

/// Der nächste Punkt auf dem Rand der Fläche, höchstens die Sehnentoleranz des Netzes von `p`
/// entfernt. Die Ansicht zeichnet Kreise als Sehnen: Ein Klick knapp am Lochrand liegt im Netz auf
/// der Fläche, am genauen Körper aber schon im Loch.
fn snap_to_rim(geom: &FaceGeom, p: DVec3, tol: &Tolerance) -> Option<DVec3> {
    let reach = DEFAULT_CHORD_TOLERANCE + tol.linear;
    geom.loops
        .iter()
        .flatten()
        .map(|s| (s, s.closest(p)))
        .filter(|(_, (_, d))| *d <= reach)
        .min_by(|(_, (_, a)), (_, (_, b))| a.total_cmp(b))
        .map(|(s, (f, _))| s.at(f))
}

/// Senkrechte auf der Fläche an dem Punkt, der `at` am nächsten liegt. Ein Punkt knapp neben dem
/// Rand ([`snap_to_rim`]) gilt als Randpunkt.
fn perp_at_point(
    face: &FaceRef,
    at: DVec3,
    solids: &[&Solid],
    extents: &SolidExtents,
    tol: &Tolerance,
) -> Result<AxisLine, FeatureError> {
    let off = || invalid(tr!("feature-axis-point-off-face"));
    let found = find_face(solids, face, tol)?;
    let solid = solids[found.body];
    let f = &solid.faces[found.face];
    let project = |at: DVec3| match &f.surface {
        // Eine Freiformfläche ohne nächsten Punkt (Suche ohne Ergebnis) gilt als „daneben“.
        Surface::Nurbs(d) => d.closest(at, None).map(|(u, v, _)| (u, v)),
        s => Some(s.project(at)),
    };
    let (mut u, mut v) = project(at).ok_or_else(off)?;
    let mut point = f.surface.point(u, v);
    if !point.is_finite() {
        return Err(off());
    }
    let geom = face_geom(solid, found.face);
    let polys = face_polys(&geom);
    if point_in_face_at(&geom, &polys, point, (u, v), tol) == Containment::Outside {
        let rim = snap_to_rim(&geom, point, tol).ok_or_else(off)?;
        (u, v) = project(rim).ok_or_else(off)?;
        point = f.surface.point(u, v);
    }
    let mut dir = f.surface.normal(u, v).normalize_or_zero();
    if !(point.is_finite() && dir.is_finite()) || dir == DVec3::ZERO {
        return Err(off());
    }
    // Nach außen, wie die Flächennormale von `plane_of_face`.
    if !f.same_sense {
        dir = -dir;
    }
    // Strecke: der Körper, zu dem die Fläche gehört, um 0 erweitert.
    let span = extents
        .interval(found.body, point, dir)
        .and_then(|span| body_span(span, PERP_AT_POINT_AXIS_OVERHANG));
    Ok(AxisLine { point, dir, span })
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
        Curve::Circle { frame, radius } => Ok(AxisLine {
            point: frame.origin,
            dir: frame.z,
            span: Some((-*radius, *radius)),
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
        span: Some(with_overhang(0.0, p0.distance(p1), EDGE_AXIS_OVERHANG)),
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
    // Richtung von Kreis und Bogen: Fusion-Skizzennormale (Annahme, nicht messbar); ein gekippter
    // Kreis einer 3D-Skizze hat seine eigene Normale, auf der Seite der Skizzennormale.
    let normal = || -> Result<DVec3, FeatureError> {
        let fusion = sketch_fusion_normal(doc, sketch, solids, tol)?;
        let own = sk.curve_normal_world(curve);
        Ok(if own == sk.frame().z {
            fusion
        } else if own.dot(fusion) < 0.0 {
            -own
        } else {
            own
        })
    };
    let at = |p| -> Result<DVec3, FeatureError> {
        sk.point_world(p)
            .map_err(|_| invalid(tr!("feature-plane-point-missing")))
    };
    match sk.curve(curve).map(|c| c.kind.clone()) {
        Some(CurveKind::Line { a, b }) => line_axis(at(a)?, at(b)?),
        Some(CurveKind::Circle { center, .. } | CurveKind::Arc { center, .. }) => {
            let r = sk.radius(curve).filter(|r| r.is_finite());
            Ok(AxisLine {
                point: at(center)?,
                dir: normal()?,
                span: r.map(|r| (-r, r)),
            })
        }
        None => Err(invalid(tr!("feature-axis-curve-missing"))),
        _ => Err(invalid(tr!("feature-axis-edge-kind"))),
    }
}

/// Die Strecke, die die App zeichnet: mit `span` die fertige Strecke `point + dir · lo` bis
/// `point + dir · hi` (der Überstand steckt schon darin); ohne (oder mit nicht endlichem) `span`
/// `point ± dir · half` (`half` liefert die App aus `plane_rect::plane_half_for_bounds`).
pub fn display_segment(line: &AxisLine, half: f64) -> (DVec3, DVec3) {
    display_segment_with(line, || half)
}

/// Wie [`display_segment`]; `half` wird nur gerechnet, wenn `span` fehlt.
fn display_segment_with(line: &AxisLine, half: impl FnOnce() -> f64) -> (DVec3, DVec3) {
    match line.span {
        Some((lo, hi)) if lo.is_finite() && hi.is_finite() => {
            (line.point + line.dir * lo, line.point + line.dir * hi)
        }
        _ => {
            let half = half();
            (line.point - line.dir * half, line.point + line.dir * half)
        }
    }
}

/// Die Strecke einer eingezogenen Ursprungsachse in Weltkoordinaten ([`ORIGIN_AXIS_SPAN_MM`]).
pub fn origin_axis_segment(axis: StdAxis) -> (DVec3, DVec3) {
    let dir = crate::ucs::child_axis(&Frame::WORLD, axis);
    let (lo, hi) = ORIGIN_AXIS_SPAN_MM;
    (dir * lo, dir * hi)
}

/// Die Strecke einer eingezogenen Achse `axis` des BKS mit dem System `ucs` in Weltkoordinaten
/// ([`UCS_AXIS_SPAN_MM`]).
pub fn ucs_axis_segment(ucs: &Frame, axis: StdAxis) -> (DVec3, DVec3) {
    let dir = crate::ucs::child_axis(ucs, axis);
    let (lo, hi) = UCS_AXIS_SPAN_MM;
    (ucs.origin + dir * lo, ucs.origin + dir * hi)
}

/// Eine Achse als Quelle von Einbeziehen oder „Auf Fläche projizieren“.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AxisSource {
    /// Achse des Ursprungs.
    Origin(StdAxis),
    /// Achse `1` des BKS `0` (fester Verweis).
    Ucs(FeatureId, StdAxis),
    /// Konstruktionsachse (loser Verweis).
    Construction(FeatureId),
}

/// Die Strecke einer Achse als Quelle an der Stelle `at` des Verlaufs in Weltkoordinaten, wie in
/// Fusion endlich: Ursprungs- und BKS-Achsen fest in Plusrichtung ([`origin_axis_segment`],
/// [`ucs_axis_segment`]), Konstruktionsachsen ihre angezeigte Strecke ([`display_segment`]; die
/// halbe Ebenenkante der Körper `solids` nur, wenn die Achse keine Strecke hat). `None`: Der
/// Bezug ist verloren (BKS oder Achse nicht vor `at`, unterdrückt, fehlerhaft, gelöscht).
pub(crate) fn axis_source_segment(
    doc: &Document,
    src: AxisSource,
    at: usize,
    solids: &[&Solid],
) -> Option<(DVec3, DVec3)> {
    match src {
        AxisSource::Origin(a) => Some(origin_axis_segment(a)),
        AxisSource::Ucs(id, a) => {
            let ucs = crate::ucs::ucs_frame_before(doc, id, at)?;
            Some(ucs_axis_segment(&ucs, a))
        }
        AxisSource::Construction(id) => {
            let line = construction_axis_before(doc, id, at)?;
            Some(display_segment_with(&line, || include_plane_half(solids)))
        }
    }
}

/// Gerade der Konstruktionsachse `id` als loser Verweis einer Skizze an der Stelle `at`
/// (Einbeziehen): nur eine berechnete Achse vor `at` gilt. Gelöscht, dahinter geschoben,
/// unterdrückt oder fehlerhaft gibt es keine Gerade (verlorener Bezug, Warnung).
pub fn construction_axis_before(doc: &Document, id: FeatureId, at: usize) -> Option<AxisLine> {
    if doc.index_of(id.owner())? >= at {
        return None;
    }
    doc.axis_line(id)
}

/// Das Intervall `(lo, hi)` um `p` mal seine Länge an beiden Enden verlängert.
fn with_overhang(lo: f64, hi: f64, p: f64) -> (f64, f64) {
    let over = p * (hi - lo);
    (lo - over, hi + over)
}

/// Strecke aus dem Bereich `(lo, hi)` eines Körpers entlang der Achse: um 0 erweitert, mit
/// Überstand `p`.
fn body_span((lo, hi): (f64, f64), p: f64) -> Option<(f64, f64)> {
    let (lo, hi) = (lo.min(0.0), hi.max(0.0));
    (hi > lo).then(|| with_overhang(lo, hi, p))
}

/// Anker des Rechtecks der Konstruktionsebene `id` oder einer Kopie.
fn plane_anchor(
    doc: &Document,
    id: FeatureId,
    extents: &SolidExtents,
    tol: &Tolerance,
) -> Option<DVec3> {
    if id.copy_number().is_some() {
        return copy_anchor(doc, id, tol, |of| plane_anchor(doc, of, extents, tol));
    }
    let FeatureKind::Plane(pf) = &doc.feature(id)?.kind else {
        return None;
    };
    let r = crate::plane_rect::plane_base_face(&pf.def)?;
    let f = find_face(extents.solids(), r, tol).ok()?;
    let pts = extents.face_points(f.body, f.face)?;
    crate::plane_rect::outline_anchor(&pts)
}

/// Das Intervall einer Ebene entlang der Geraden: bei einer Körperfläche ihre Netzpunkte, sonst
/// die vier Ecken des gezeichneten Rechtecks (Mitte und Größe wie [`crate::plane_rect`]).
fn plane_interval(
    doc: &Document,
    base: &PlaneBase,
    frame: &Frame,
    line: (DVec3, DVec3),
    extents: &SolidExtents,
    tol: &Tolerance,
) -> Option<(f64, f64)> {
    let (point, dir) = line;
    let solids = extents.solids();
    let anchor = match base {
        PlaneBase::Face(r) => {
            let found = find_face(solids, r, tol).ok()?;
            let pts = extents.face_points(found.body, found.face)?;
            return interval(pts, point, dir);
        }
        PlaneBase::Standard(_) => None,
        PlaneBase::Ucs(..) => Some(frame.origin),
        PlaneBase::Plane(id) => plane_anchor(doc, *id, extents, tol),
    };
    let h = extents.include_half();
    let c = crate::plane_rect::plane_rect_center(frame, anchor);
    interval(
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(sx, sy)| c + frame.x * (sx * h) + frame.y * (sy * h)),
        point,
        dir,
    )
}

/// Strecke der Schnittgeraden zweier Ebenen: zwei Grundebenen fest entlang der positiven
/// Weltachse; sonst der Schnitt der Intervalle beider Ebenen (leer: ihre Hülle) mit Überstand;
/// bei zwei Körperflächen mindestens `TWO_FACES_MIN_PER_BOX_EDGE` mal der größten Hüllquaderkante.
fn two_planes_span(
    doc: &Document,
    a: (&PlaneBase, &Frame),
    b: (&PlaneBase, &Frame),
    (point, dir): (DVec3, DVec3),
    extents: &SolidExtents,
    tol: &Tolerance,
) -> Option<(f64, f64)> {
    if matches!((a.0, b.0), (PlaneBase::Standard(_), PlaneBase::Standard(_))) {
        // Die Strecke liegt auf der positiven Weltachse; zeigt `dir` entgegen, kehrt sie sich um.
        let axis = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .max_by(|p, q| dir.dot(*p).abs().total_cmp(&dir.dot(*q).abs()))?;
        let (lo, hi) = ORIGIN_PLANES_AXIS_SPAN_MM;
        return Some(if dir.dot(axis) >= 0.0 {
            (lo, hi)
        } else {
            (-hi, -lo)
        });
    }
    let ia = plane_interval(doc, a.0, a.1, (point, dir), extents, tol)?;
    let ib = plane_interval(doc, b.0, b.1, (point, dir), extents, tol)?;
    let (lo, hi) = (ia.0.max(ib.0), ia.1.min(ib.1));
    let (lo, hi) = if lo < hi {
        (lo, hi)
    } else {
        (ia.0.min(ib.0), ia.1.max(ib.1))
    };
    let (mut lo, mut hi) = with_overhang(lo, hi, TWO_PLANES_AXIS_OVERHANG);
    if let (PlaneBase::Face(ra), PlaneBase::Face(rb)) = (a.0, b.0) {
        let bounds = [ra, rb].into_iter().filter_map(|r| {
            let found = find_face(extents.solids(), r, tol).ok()?;
            extents.bounds(found.body)
        });
        let (blo, bhi) = bounds.reduce(|(l, h), (l2, h2)| (l.min(l2), h.max(h2)))?;
        let min_len = TWO_FACES_MIN_PER_BOX_EDGE * (bhi - blo).max_element();
        if hi - lo < min_len {
            let mid = 0.5 * (lo + hi);
            (lo, hi) = (mid - 0.5 * min_len, mid + 0.5 * min_len);
        }
    }
    Some((lo, hi))
}
