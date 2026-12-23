//! Benutzerkoordinatensystem (BKS, TP 7 E3): ein Koordinatensystem an einem Fangpunkt, optional
//! mit Z- und X-Achse aus Kanten, Flächen, Achsen oder Ebenen, dazu Winkel und Versatz. Wie bei
//! Autodesk Fusion; die Regeln sind im Abgleich E3 gemessen (U1–U34, Regel `h`).
//!
//! Die Rechnung ist rein: Sie liest die sichtbaren Körper und berechneten Skizzen, Ebenen und
//! Achsen früherer Features und ändert nichts. Ergebnis ist ein [`Frame`]; seine Kinder (O, X,
//! Y, Z, XY, XZ, YZ, siehe [`UcsPart`]) leiten sich daraus ab.

use crate::axes::{AxisEdgeRef, AxisLine};
use crate::error::FeatureError;
use crate::model::{Document, FeatureId, FeatureStatus, ProfileSel, StandardPlane};
use crate::plane_rect::{outline_anchor, solid_face_points};
use crate::planes::{
    AxisRef, PathExtent, PathRef, PlaneBase, PointRef, StdAxis, axis_dependencies, computed_sketch,
    edge_dependencies, path_point, resolve_axis, resolve_plane_base, resolve_point,
};
use crate::refs::{
    EdgeRef, FaceRef, RefCache, resolve_edge, resolve_edge_cached, resolve_face,
    resolve_face_cached,
};
use planora_i18n::tr;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DQuat, DVec3, Frame, Tolerance};
use planora_sketch::{CurveKind, plane_of_face};

/// Stelle auf einer Kurve: Anfang, Mitte (halbe Bogenlänge), Ende oder Mittelpunkt (nur
/// geschlossene Kreise und Ellipsen; für einen offenen Bogen lehnt Fusion ihn ab).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurveAt {
    Start,
    Middle,
    End,
    Center,
}

/// Stelle auf einer Fläche: ihre Mitte, eine Stelle an einer Kante der Fläche (die Kantenrichtung
/// wird X) oder bei Zylinder und Kegel Anfang, Mitte, Ende der Achse.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceAt {
    Center,
    OnEdge { edge: EdgeRef, at: CurveAt },
    AxisStart,
    AxisMiddle,
    AxisEnd,
}

/// Fangpunkt des BKS.
#[derive(Clone, Debug, PartialEq)]
pub enum SnapRef {
    /// Ecke, Skizzenpunkt, Konstruktionspunkt, Ursprung: Achsen der Welt.
    Point(PointRef),
    /// Stelle auf einer Körperkante oder Skizzenkurve; Z ist die Kurvenrichtung bzw. die
    /// Normale eines Bogens.
    Curve { curve: AxisEdgeRef, at: CurveAt },
    /// Stelle auf einer Körperfläche; Z ist die Außennormale (bei Achsstellen die Achse).
    Face { face: FaceRef, at: FaceAt },
    /// Mitte der Fläche eines Skizzenprofils; Z ist die Normale der Skizze.
    Profile {
        sketch: FeatureId,
        profile: ProfileSel,
    },
}

/// Richtungsvorgabe für die Z- oder X-Achse: Kante bzw. Achse, ebene Fläche oder Ebene (Normale)
/// oder Zylinder-/Kegelfläche (Achse).
#[derive(Clone, Debug, PartialEq)]
pub enum DirRef {
    Axis(AxisRef),
    Plane(PlaneBase),
    Revolved(FaceRef),
}

/// Feature „Benutzerkoordinatensystem“.
#[derive(Clone, Debug, PartialEq)]
pub struct UcsFeature {
    pub snap: SnapRef,
    pub z_axis: Option<DirRef>,
    pub x_axis: Option<DirRef>,
    /// Drehwinkel um X, Y, Z in Grad (um die mitgedrehten Achsen, in dieser Reihenfolge).
    pub angles: [f64; 3],
    /// Versatz entlang X, Y, Z des Grundsystems in mm (vor den Winkeln).
    pub offsets: [f64; 3],
}

/// Die sieben Kinder eines BKS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UcsPart {
    Origin,
    Axis(StdAxis),
    Plane(StandardPlane),
}

impl UcsPart {
    /// Alle Kinder in der Reihenfolge O, X, Y, Z, XY, XZ, YZ.
    pub const ALL: [UcsPart; 7] = [
        UcsPart::Origin,
        UcsPart::Axis(StdAxis::X),
        UcsPart::Axis(StdAxis::Y),
        UcsPart::Axis(StdAxis::Z),
        UcsPart::Plane(StandardPlane::XY),
        UcsPart::Plane(StandardPlane::XZ),
        UcsPart::Plane(StandardPlane::YZ),
    ];
}

impl DirRef {
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            DirRef::Axis(a) => axis_dependencies(a, out),
            DirRef::Plane(p) => p.dependencies(out),
            DirRef::Revolved(f) => out.push(FeatureId(f.origin)),
        }
    }

    fn reads_bodies(&self) -> bool {
        match self {
            DirRef::Axis(a) => matches!(a, AxisRef::Edge(_)),
            DirRef::Plane(p) => p.reads_bodies(),
            DirRef::Revolved(_) => true,
        }
    }
}

impl SnapRef {
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            SnapRef::Point(p) => p.dependencies(out),
            SnapRef::Curve { curve, .. } => curve_dependencies(curve, out),
            SnapRef::Face { face, at } => {
                out.push(FeatureId(face.origin));
                if let FaceAt::OnEdge { edge, .. } = at {
                    edge_dependencies(edge, out);
                }
            }
            SnapRef::Profile { sketch, .. } => out.push(*sketch),
        }
    }

    fn reads_bodies(&self) -> bool {
        match self {
            SnapRef::Point(p) => matches!(p, PointRef::EdgeEnd { .. }),
            SnapRef::Curve { curve, .. } => matches!(curve, AxisEdgeRef::Body(_)),
            SnapRef::Face { .. } => true,
            SnapRef::Profile { .. } => false,
        }
    }
}

fn curve_dependencies(curve: &AxisEdgeRef, out: &mut Vec<FeatureId>) {
    match curve {
        AxisEdgeRef::Body(e) => edge_dependencies(e, out),
        AxisEdgeRef::Sketch { sketch, .. } => out.push(*sketch),
    }
}

impl UcsFeature {
    /// Ein BKS an einem Fangpunkt ohne Achsvorgaben, Winkel und Versatz.
    pub fn new(snap: SnapRef) -> UcsFeature {
        UcsFeature {
            snap,
            z_axis: None,
            x_axis: None,
            angles: [0.0; 3],
            offsets: [0.0; 3],
        }
    }

    /// Features, auf die das BKS verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut d = Vec::new();
        self.snap.dependencies(&mut d);
        for dir in [&self.z_axis, &self.x_axis].into_iter().flatten() {
            dir.dependencies(&mut d);
        }
        d
    }

    /// Liest das BKS Flächen oder Kanten der sichtbaren Körper? Dann hängt sein Ergebnis von
    /// allen sichtbaren Körpern ab (wie bei Achsen, Ebenen und Punkten).
    pub(crate) fn reads_bodies(&self) -> bool {
        self.snap.reads_bodies()
            || [&self.z_axis, &self.x_axis]
                .into_iter()
                .flatten()
                .any(DirRef::reads_bodies)
    }

    /// Alle Zahlen (für die Bereichsprüfung): drei Winkel, drei Versätze.
    pub(crate) fn numbers(&self) -> Vec<f64> {
        self.angles.iter().chain(&self.offsets).copied().collect()
    }
}

impl Document {
    /// Berechnetes Koordinatensystem des BKS `id`; nur bei Status `Ok`, sonst (und für andere
    /// Features) `None`.
    pub fn ucs_frame(&self, id: FeatureId) -> Option<Frame> {
        self.feature(id)?.ucs_frame()
    }

    /// Kinderebene `plane` des BKS `id` (Regel wie [`Document::ucs_frame`]).
    pub fn ucs_plane(&self, id: FeatureId, plane: StandardPlane) -> Option<Frame> {
        Some(child_plane(&self.ucs_frame(id)?, plane))
    }

    /// Kinderachse `axis` des BKS `id`: die Gerade durch seinen Ursprung (Regel wie
    /// [`Document::ucs_frame`]).
    pub fn ucs_axis(&self, id: FeatureId, axis: StdAxis) -> Option<AxisLine> {
        let f = self.ucs_frame(id)?;
        Some(AxisLine {
            point: f.origin,
            dir: child_axis(&f, axis),
            span: None,
        })
    }
}

impl crate::model::Feature {
    /// Berechnetes Koordinatensystem, wenn das Feature ein BKS mit Status `Ok` ist (sonst `None`).
    pub fn ucs_frame(&self) -> Option<Frame> {
        if self.status != FeatureStatus::Ok {
            return None;
        }
        self.result.as_ref()?.ucs
    }
}

/// Die Kinderebene `plane` des Systems `ucs`: `ucs · StandardPlane::frame()`; XZ hat also wie die
/// Grundebene die Normale −Y (des BKS).
pub fn child_plane(ucs: &Frame, plane: StandardPlane) -> Frame {
    let local = plane.frame();
    let turn = |v: DVec3| ucs.x * v.x + ucs.y * v.y + ucs.z * v.z;
    Frame {
        origin: ucs.origin,
        x: turn(local.x),
        y: turn(local.y),
        z: turn(local.z),
    }
}

/// Richtung der Kinderachse `axis` des Systems `ucs`.
pub(crate) fn child_axis(ucs: &Frame, axis: StdAxis) -> DVec3 {
    match axis {
        StdAxis::X => ucs.x,
        StdAxis::Y => ucs.y,
        StdAxis::Z => ucs.z,
    }
}

/// Das System des BKS `id` als harter Bezug: fehlt es, ein Fehler mit dem Namen des Features.
pub(crate) fn require_ucs_frame(doc: &Document, id: FeatureId) -> Result<Frame, FeatureError> {
    doc.ucs_frame(id).ok_or_else(|| {
        let name = doc.feature(id).map_or_else(String::new, |f| f.name.clone());
        invalid(tr!("feature-ucs-not-ucs", name = name))
    })
}

/// Das System des BKS `id` als schwacher Bezug einer Skizze an der Stelle `at` (Einbeziehen, Auf
/// Fläche projizieren, Schnittkurve): nur ein berechnetes BKS vor `at` gilt; sonst ist der Bezug
/// verloren (Warnung).
pub(crate) fn ucs_frame_before(doc: &Document, id: FeatureId, at: usize) -> Option<Frame> {
    if doc.index_of(id)? >= at {
        return None;
    }
    doc.ucs_frame(id)
}

fn invalid(key: String) -> FeatureError {
    FeatureError::InvalidInput(key)
}

/// Ab diesem Betrag der Länge zählt ein Vektor als Null.
const MIN_LEN: f64 = 1e-12;

/// X-Richtung zu gegebener Z-Richtung `z` (Regel `h`, Abgleich E3.2) für das Bezugssystem mit
/// der Hinweisrichtung `x` und der Ausweichrichtung `fallback`:
/// - `z` parallel zu `x`: `fallback` (senkrecht zu `z` gestellt),
/// - `z` senkrecht zu `x`: `x`,
/// - sonst: **minus** die normierte Projektion von `x` in die Ebene senkrecht zu `z`.
///
/// Das Ergebnis ist immer endlich, hat die Länge 1 und steht senkrecht zu `z`; die Grenzen
/// (parallel, senkrecht) liegen bei einem Sinus bzw. Kosinus von `tol.angular`.
pub fn hint_dir(z: DVec3, x: DVec3, fallback: DVec3, tol: Tolerance) -> DVec3 {
    let z = z.normalize_or_zero();
    let perp = |v: DVec3| v - z * v.dot(z);
    let xn = x.normalize_or_zero();
    let proj = perp(xn);
    let sin = proj.length();
    if sin > tol.angular && xn.dot(z).abs() <= tol.angular {
        return proj / sin;
    }
    if sin > tol.angular {
        return -proj / sin;
    }
    // Parallel: die Ausweichrichtung; ist auch sie parallel (oder Null), irgendeine senkrechte.
    let fb = perp(fallback.normalize_or_zero());
    if fb.length() > tol.angular {
        fb / fb.length()
    } else {
        z.any_orthonormal_vector()
    }
}

/// Rechtshändiges Koordinatensystem aus `z` und der Richtung `x` senkrecht dazu.
fn frame_of(origin: DVec3, x: DVec3, z: DVec3) -> Frame {
    Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    }
}

/// Fangpunkt: Lage, Z-Richtung und, wo der Fangpunkt sie vorgibt, die X-Richtung.
struct Spot {
    origin: DVec3,
    z: DVec3,
    x: Option<DVec3>,
}

/// Stelle auf der Kurve `curve`: Lage, Z (Kantenrichtung, bei Bögen und Ellipsen die Normale)
/// und die Tangente (Laufrichtung Anfang → Ende; `None` beim Mittelpunkt).
fn curve_spot<'a>(
    doc: &Document,
    curve: &AxisEdgeRef,
    at: CurveAt,
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<(DVec3, DVec3, Option<DVec3>), FeatureError> {
    // Welche Kurvenart: Mittelpunkt (nur geschlossene Kreise/Ellipsen), Normale (Bögen,
    // Ellipsen) – sonst gilt die Tangente als Z.
    enum Shape {
        Straight,
        Round {
            center: DVec3,
            normal: DVec3,
            closed: bool,
        },
        Other,
    }
    let shape = match curve {
        AxisEdgeRef::Body(e) => {
            let found = resolve_edge_cached(solids, e, cache)?;
            let edge = &solids[found.body].edges[found.edge];
            let closed = edge.start == edge.end
                || ((edge.t1 - edge.t0).abs() - std::f64::consts::TAU).abs() < 1e-9;
            match &edge.curve {
                Curve::Line { .. } => Shape::Straight,
                Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => Shape::Round {
                    center: frame.origin,
                    normal: frame.z,
                    closed,
                },
                Curve::Nurbs(_) => Shape::Other,
            }
        }
        AxisEdgeRef::Sketch { sketch, curve } => {
            let sk = computed_sketch(doc, *sketch)?;
            let kind = sk
                .curve(*curve)
                .map(|c| c.kind.clone())
                .ok_or_else(|| invalid(tr!("ucs-error-curve-missing")))?;
            let round = |center, closed| -> Result<Shape, FeatureError> {
                let xy = sk
                    .point_xy(center)
                    .map_err(|_| invalid(tr!("ucs-error-curve-missing")))?;
                Ok(Shape::Round {
                    center: sk.frame().point(xy.x, xy.y, 0.0),
                    normal: sk.frame().z,
                    closed,
                })
            };
            match kind {
                CurveKind::Line { .. } => Shape::Straight,
                CurveKind::Circle { center, .. } | CurveKind::Ellipse { center, .. } => {
                    round(center, true)?
                }
                CurveKind::Arc { center, .. } | CurveKind::EllipticArc { center, .. } => {
                    round(center, false)?
                }
                _ => Shape::Other,
            }
        }
    };
    if at == CurveAt::Center {
        return match shape {
            Shape::Round {
                center,
                normal,
                closed: true,
            } => Ok((center, normal, None)),
            _ => Err(invalid(tr!("ucs-error-no-center"))),
        };
    }
    let share = match at {
        CurveAt::Start => 0.0,
        CurveAt::Middle => 0.5,
        _ => 1.0,
    };
    let path = PathRef::Edges(vec![curve.clone()]);
    let (p, tangent) = path_point(
        doc,
        &path,
        &PathExtent::Proportional,
        share,
        solids,
        tol,
        cache,
    )?;
    let tangent = tangent.normalize_or_zero();
    let z = match shape {
        Shape::Round { normal, .. } => normal,
        _ => tangent,
    };
    if z.length() < MIN_LEN {
        return Err(invalid(tr!("ucs-error-zero-length")));
    }
    Ok((p, z, Some(tangent)))
}

/// Außennormale der Fläche `face` des Körpers `solid` am Punkt `p`.
fn face_normal(solid: &Solid, face: planora_kernel::Id<planora_kernel::Face>, p: DVec3) -> DVec3 {
    if let Some(f) = plane_of_face(solid, face) {
        return f.z;
    }
    let f = &solid.faces[face];
    let (u, v) = f.surface.project(p);
    let n = f.surface.normal(u, v);
    if f.same_sense { n } else { -n }
}

/// Koordinatensystem an der Stelle `p` der Fläche `face`: Z ist die Flächennormale nach außen, X
/// nach derselben Regel wie bei einem Fangpunkt. Auf einer Ebene liegt der Ursprung genau in ihr.
pub fn face_point_frame(
    solid: &Solid,
    face: planora_kernel::Id<planora_kernel::Face>,
    p: DVec3,
    tol: &Tolerance,
) -> Frame {
    let p = match plane_of_face(solid, face) {
        Some(f) => p - f.z * f.z.dot(p - f.origin),
        None => p,
    };
    let z = face_normal(solid, face, p).normalize_or(DVec3::Z);
    frame_of(p, hint_dir(z, DVec3::X, DVec3::Z, *tol), z)
}

/// Stelle auf einer Körperfläche.
fn face_spot<'a>(
    doc: &Document,
    face: &FaceRef,
    at: &FaceAt,
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<Spot, FeatureError> {
    let found = resolve_face_cached(solids, face, tol, cache)?;
    let solid = solids[found.body];
    let f = &solid.faces[found.face];
    let points = || solid_face_points(solid, found.face).unwrap_or_default();
    match at {
        FaceAt::Center => {
            if let Some(frame) = plane_of_face(solid, found.face) {
                let origin = plane_face_center(&frame, &points()).unwrap_or(frame.origin);
                return Ok(Spot {
                    origin,
                    z: frame.z,
                    x: None,
                });
            }
            match &f.surface {
                Surface::Sphere { frame, .. } | Surface::Torus { frame, .. } => Ok(Spot {
                    origin: frame.origin,
                    z: frame.z,
                    x: None,
                }),
                surface => {
                    // Zylinder, Kegel, Freiform: der Flächenpunkt unter der Mitte des Umrisses.
                    let anchor = outline_anchor(&points())
                        .ok_or_else(|| invalid(tr!("ucs-error-face-no-center")))?;
                    let (u, v) = surface.project(anchor);
                    let p = surface.point(u, v);
                    Ok(Spot {
                        origin: p,
                        z: face_normal(solid, found.face, p),
                        x: None,
                    })
                }
            }
        }
        FaceAt::OnEdge { edge, at } => {
            let (p, _, tangent) = curve_spot(
                doc,
                &AxisEdgeRef::Body(edge.clone()),
                *at,
                solids,
                tol,
                cache,
            )?;
            let z = face_normal(solid, found.face, p);
            // X ist die Kantenrichtung (nicht der Umlaufsinn der Fläche), in die Fläche gedreht.
            let x = tangent.and_then(|t| {
                let q = t - z * t.dot(z);
                (q.length() > tol.angular).then(|| q.normalize())
            });
            Ok(Spot { origin: p, z, x })
        }
        FaceAt::AxisStart | FaceAt::AxisMiddle | FaceAt::AxisEnd => {
            let (Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. }) = &f.surface else {
                return Err(invalid(tr!("ucs-error-face-no-axis")));
            };
            let heights: Vec<f64> = points()
                .iter()
                .map(|p| (*p - frame.origin).dot(frame.z))
                .collect();
            let lo = heights.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if !lo.is_finite() || !hi.is_finite() {
                return Err(invalid(tr!("ucs-error-face-no-axis")));
            }
            let v = match at {
                FaceAt::AxisStart => lo,
                FaceAt::AxisMiddle => 0.5 * (lo + hi),
                _ => hi,
            };
            Ok(Spot {
                origin: frame.origin + frame.z * v,
                z: frame.z,
                x: None,
            })
        }
    }
}

/// Mitte des Begrenzungsrechtecks der Profile in den Achsen der Skizze (Löcher zählen nicht,
/// Abgleich E3.2; nicht der Schwerpunkt). Bögen und Freiformsegmente der äußeren Kontur gehen
/// über eine feine Abtastung ein (Fehler unter 1e-4 · Radius).
fn profile_spot(
    doc: &Document,
    sketch: FeatureId,
    profile: &ProfileSel,
) -> Result<Spot, FeatureError> {
    let sk = computed_sketch(doc, sketch)?;
    let profiles = crate::compute::selected_profiles(sk, profile)?;
    let mut lo = planora_math::DVec2::splat(f64::INFINITY);
    let mut hi = planora_math::DVec2::splat(f64::NEG_INFINITY);
    for p in &profiles {
        for q in p.outer.sample(2048) {
            lo = lo.min(q);
            hi = hi.max(q);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return Err(invalid(tr!("ucs-error-no-profile")));
    }
    let c = (lo + hi) * 0.5;
    Ok(Spot {
        origin: sk.frame().point(c.x, c.y, 0.0),
        z: sk.frame().z,
        x: None,
    })
}

/// Mitte einer ebenen Fläche: Mitte des Rechtecks in der Fläche mit den Achsen u = Welt-Y in die
/// Fläche projiziert und normiert (bei Normale parallel zu Welt-Y: Welt-X) und v = n × u, aus den
/// Kleinst- und Größtwerten der Umrisspunkte (Abgleich E3.2, U16).
fn plane_face_center(frame: &Frame, points: &[DVec3]) -> Option<DVec3> {
    let n = frame.z;
    let project = |a: DVec3| a - n * a.dot(n);
    let mut u = project(DVec3::Y);
    if u.length() < 1e-9 {
        u = project(DVec3::X);
    }
    let u = u.normalize_or_zero();
    if u == DVec3::ZERO || points.is_empty() {
        return None;
    }
    let v = n.cross(u);
    let range = |d: DVec3| {
        points
            .iter()
            .map(|p| p.dot(d))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| {
                (lo.min(t), hi.max(t))
            })
    };
    let ((u0, u1), (v0, v1)) = (range(u), range(v));
    Some(u * (0.5 * (u0 + u1)) + v * (0.5 * (v0 + v1)) + n * frame.origin.dot(n))
}

/// Grundsystem des Fangpunkts (rein; die App nutzt es auch für die Vorschau ihres Fensters).
/// Z ist die Richtung des Fangpunkts, X nach der Regel `h` aus den Achsen der Welt, bei
/// „Fläche + Kante“ die Kantenrichtung.
pub fn snap_frame(
    doc: &Document,
    snap: &SnapRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    snap_frame_cached(doc, snap, solids, tol, &RefCache::new())
}

/// Wie [`snap_frame`], mit gemerkten Bezügen aus `cache`: für viele Fangpunkte derselben Körper
/// (alle Punkte einer Fläche unter dem Zeiger).
pub fn snap_frame_cached<'a>(
    doc: &Document,
    snap: &SnapRef,
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<Frame, FeatureError> {
    let spot = snap_spot(doc, snap, solids, tol, cache)?;
    let z = spot.z.normalize_or_zero();
    if z.length() < MIN_LEN || !spot.origin.is_finite() {
        return Err(invalid(tr!("ucs-error-no-result")));
    }
    let x = match spot.x {
        Some(x) => x,
        None => hint_dir(z, DVec3::X, DVec3::Z, *tol),
    };
    Ok(frame_of(spot.origin, x, z))
}

/// Nur die Lage des Fangpunkts, ohne Achsen.
pub(crate) fn snap_origin(
    doc: &Document,
    snap: &SnapRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    Ok(snap_spot(doc, snap, solids, tol, &RefCache::new())?.origin)
}

fn snap_spot<'a>(
    doc: &Document,
    snap: &SnapRef,
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<Spot, FeatureError> {
    match snap {
        SnapRef::Point(p) => Ok(Spot {
            origin: resolve_point(doc, p, solids, tol)?,
            z: DVec3::Z,
            x: Some(DVec3::X),
        }),
        SnapRef::Curve { curve, at } => {
            let (origin, z, _) = curve_spot(doc, curve, *at, solids, tol, cache)?;
            Ok(Spot { origin, z, x: None })
        }
        SnapRef::Face { face, at } => face_spot(doc, face, at, solids, tol, cache),
        SnapRef::Profile { sketch, profile } => profile_spot(doc, *sketch, profile),
    }
}

/// Richtung einer Achsvorgabe (Einheitsvektor).
pub(crate) fn resolve_dir(
    doc: &Document,
    dir: &DirRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    let d = match dir {
        DirRef::Axis(AxisRef::Edge(e)) => {
            let found = resolve_edge(solids, e, tol)?;
            let solid = solids[found.body];
            let edge = &solid.edges[found.edge];
            if !matches!(edge.curve, Curve::Line { .. }) {
                return Err(invalid(tr!("ucs-error-axis-not-line")));
            }
            solid.vertices[edge.end].point - solid.vertices[edge.start].point
        }
        DirRef::Axis(AxisRef::SketchLine { sketch, curve }) => {
            // Mit der Höhe 3D-Punkte (wie `resolve_point`), nicht nur die Lage in der Skizzenebene.
            let sk = computed_sketch(doc, *sketch)?;
            let Some(CurveKind::Line { a, b }) = sk.curve(*curve).map(|c| c.kind.clone()) else {
                return Err(invalid(tr!("ucs-error-axis-not-line")));
            };
            let at = |p| {
                sk.point_xyz(p)
                    .map(|l| sk.frame().point(l.x, l.y, l.z))
                    .map_err(|_| invalid(tr!("ucs-error-curve-missing")))
            };
            at(b)? - at(a)?
        }
        DirRef::Axis(a) => resolve_axis(doc, a, solids, tol)?.1,
        DirRef::Plane(base) => resolve_plane_base(doc, base, solids, tol)?.z,
        DirRef::Revolved(f) => {
            let found = resolve_face(solids, f, tol)?;
            match &solids[found.body].faces[found.face].surface {
                // Ein Torus gibt keine Richtung (Entscheidung zur Gesamtprüfung E3).
                Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => frame.z,
                _ => return Err(invalid(tr!("ucs-error-face-no-axis"))),
            }
        }
    };
    let d = d.normalize_or_zero();
    if d.length() < MIN_LEN {
        return Err(invalid(tr!("ucs-error-zero-length")));
    }
    Ok(d)
}

/// Berechnet das Koordinatensystem des BKS aus den sichtbaren Körpern `solids` (rein).
///
/// Grundsystem des Fangpunkts ([`snap_frame`]); dann die Achsvorgaben (E3.3): nur Z: X nach
/// Regel `h`; nur X: Z nach derselben Regel mit getauschten Rollen; beide: Z gilt genau, X ist
/// der Hinweis (ein X parallel zu Z zählt nicht). Dann der Versatz entlang der Achsen dieses
/// Systems und die Drehung `Rx · Ry · Rz` um die mitgedrehten Achsen (E3.4).
pub fn compute_ucs(
    doc: &Document,
    uf: &UcsFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    let [.., frame] = ucs_stages(doc, uf, solids, tol)?;
    Ok(frame)
}

/// Die Stufen der Lage eines BKS (für die Griffe der Ansicht): das Grundsystem mit Versatz, dann
/// nach `Rx`, nach `Rx · Ry` und nach `Rx · Ry · Rz` (= [`compute_ucs`]). Alle haben denselben
/// Ursprung. Der Versatz läuft entlang der Achsen der ersten Stufe; der Winkel der Achse `k` dreht
/// um deren Richtung in Stufe `k` (gleich der in Stufe `k + 1`).
pub fn ucs_stages(
    doc: &Document,
    uf: &UcsFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<[Frame; 4], FeatureError> {
    let base = snap_frame(doc, &uf.snap, solids, tol)?;
    let z_dir = uf
        .z_axis
        .as_ref()
        .map(|d| resolve_dir(doc, d, solids, tol))
        .transpose()?;
    let x_dir = uf
        .x_axis
        .as_ref()
        .map(|d| resolve_dir(doc, d, solids, tol))
        .transpose()?;
    let (x, z) = match (x_dir, z_dir) {
        (None, None) => (base.x, base.z),
        (None, Some(z)) => (hint_dir(z, base.x, base.z, *tol), z),
        (Some(x), None) => {
            let z = hint_dir(x, base.z, base.x, *tol);
            (x, z)
        }
        (Some(hint), Some(z)) => {
            // Ein X parallel zu Z wird nicht beachtet (wie nur Z).
            let own = hint_dir(z, base.x, base.z, *tol);
            let x = hint_dir(z, hint, own, *tol);
            (x, z)
        }
    };
    let b = frame_of(base.origin, x, z);
    let [ox, oy, oz] = uf.offsets;
    let origin = b.origin + b.x * ox + b.y * oy + b.z * oz;
    // Lage = B · Rx · Ry · Rz: die Winkel drehen um die jeweils mitgedrehten Achsen.
    let mut ax = [b.x, b.y, b.z];
    let at = |ax: [DVec3; 3]| Frame {
        origin,
        x: ax[0].normalize(),
        y: ax[1].normalize(),
        z: ax[2].normalize(),
    };
    let mut stages = [at(ax); 4];
    for (k, angle) in uf.angles.iter().enumerate() {
        if *angle != 0.0 {
            let q = DQuat::from_axis_angle(ax[k], angle.to_radians());
            for (i, a) in ax.iter_mut().enumerate() {
                if i != k {
                    *a = q * *a;
                }
            }
        }
        stages[k + 1] = at(ax);
    }
    if !stages[3].is_orthonormal(1e-9) {
        return Err(invalid(tr!("ucs-error-no-result")));
    }
    Ok(stages)
}
