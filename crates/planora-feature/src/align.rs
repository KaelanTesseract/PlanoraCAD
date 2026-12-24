//! „Ausrichten“ (TP 9 E2, Messung O14–O18): Jede Auswahl wird zu Ursprung und Achse
//! ([`AlignFrame`]); daraus folgt die starre Bewegung ([`align_matrix`]). Reine Rechnung.

use std::f64::consts::{FRAC_PI_2, PI};

use planora_i18n::tr;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DMat4, DQuat, DVec3, Tolerance};
use planora_sketch::plane_of_face;

use crate::axes::AxisEdgeRef;
use crate::error::FeatureError;
use crate::model::{Document, FeatureId};
use crate::placement::check_snap;
use crate::planes::{PointRef, edge_dependencies, resolve_point};
use crate::refs::{EdgeRef, FaceRef, resolve_edge, resolve_face};
use crate::ucs::{SnapRef, snap_frame};

/// Auswahl „Von“ oder „Nach“.
#[derive(Clone, Debug, PartialEq)]
pub enum AlignRef {
    Point(PointRef),
    Edge(EdgeRef),
    Face(FaceRef),
    Snap(SnapRef),
}

/// Art der Geometrie; sie bestimmt, wie weit verschoben wird (O18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignKind {
    Point,
    /// Gerade Kante.
    Line,
    Plane,
    /// Runde Kante: Kreis oder Kreisbogen.
    Circle,
    /// Achse einer Zylinder- oder Kegelfläche.
    Axis,
    Snap,
}

/// Lage einer Auswahl: Ursprung, Achse `z` und X-Richtung quer dazu (Einheitsvektoren).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignFrame {
    pub origin: DVec3,
    pub z: DVec3,
    pub x: DVec3,
    pub kind: AlignKind,
}

impl AlignRef {
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            AlignRef::Point(p) => p.dependencies(out),
            AlignRef::Edge(e) => edge_dependencies(e, out),
            AlignRef::Face(f) => out.push(FeatureId(f.origin)),
            AlignRef::Snap(s) => s.dependencies(out),
        }
    }

    /// Platz des Körpers in `solids`, an dem die Auswahl liegt; `None` bei Skizzen,
    /// Konstruktionsgeometrie und Ursprung.
    fn body(&self, solids: &[&Solid], tol: &Tolerance) -> Result<Option<usize>, FeatureError> {
        let edge = |e: &EdgeRef| Ok(Some(resolve_edge(solids, e, tol)?.body));
        let face = |f: &FaceRef| Ok(Some(resolve_face(solids, f, tol)?.body));
        match self {
            AlignRef::Point(p) | AlignRef::Snap(SnapRef::Point(p)) => match p {
                PointRef::EdgeEnd { edge: e, .. } => edge(e),
                PointRef::Origin
                | PointRef::SketchPoint { .. }
                | PointRef::Construction(_)
                | PointRef::Ucs(_) => Ok(None),
            },
            AlignRef::Edge(e) => edge(e),
            AlignRef::Face(f) => face(f),
            AlignRef::Snap(SnapRef::Curve { curve, .. }) => match curve {
                AxisEdgeRef::Body(e) => edge(e),
                AxisEdgeRef::Sketch { .. } => Ok(None),
            },
            AlignRef::Snap(SnapRef::Face { face: f, .. }) => face(f),
            AlignRef::Snap(SnapRef::Profile { .. }) => Ok(None),
        }
    }
}

impl AlignFrame {
    /// Ursprung und Achse; X ist Welt-X, quer zur Achse gelegt, und Welt-Z, wenn die Achse selbst X
    /// ist (F8).
    pub fn new(
        origin: DVec3,
        z: DVec3,
        kind: AlignKind,
        tol: &Tolerance,
    ) -> Result<AlignFrame, FeatureError> {
        let z = z.normalize_or_zero();
        if !origin.is_finite() || z == DVec3::ZERO {
            return Err(invalid(tr!("align-error-no-result")));
        }
        let across = DVec3::X - z * z.x;
        let hint = if across.length() > tol.angular {
            across.normalize()
        } else {
            DVec3::Z
        };
        // Bei fast parallelem X ist der Rest klein und ungenau, darum hier genau quer gestellt.
        let x = (hint - z * hint.dot(z)).normalize();
        Ok(AlignFrame { origin, z, x, kind })
    }
}

fn invalid(text: String) -> FeatureError {
    FeatureError::InvalidInput(text)
}

/// Gibt es „Winkel“ für dieses Paar? Nur Punkt auf Punkt und Fangpunkt auf Fangpunkt (O14).
pub fn angle_allowed(from: AlignKind, to: AlignKind) -> bool {
    matches!(
        (from, to),
        (AlignKind::Point, AlignKind::Point) | (AlignKind::Snap, AlignKind::Snap)
    )
}

/// Ursprung und Achse der Auswahl nach O16. `solids` sind die sichtbaren Körper direkt vor dem
/// Schritt.
pub fn align_frame(
    doc: &Document,
    r: &AlignRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<AlignFrame, FeatureError> {
    let (origin, z, kind) = match r {
        AlignRef::Point(p) => {
            let snap = SnapRef::Point(p.clone());
            check_snap(doc, &snap)?;
            let origin = resolve_point(doc, p, solids, tol)?;
            (origin, DVec3::Z, AlignKind::Point)
        }
        AlignRef::Edge(e) => {
            let found = resolve_edge(solids, e, tol)?;
            let solid = solids[found.body];
            let edge = &solid.edges[found.edge];
            match &edge.curve {
                Curve::Line { .. } => {
                    let a = solid.vertices[edge.start].point;
                    let b = solid.vertices[edge.end].point;
                    ((a + b) * 0.5, b - a, AlignKind::Line)
                }
                Curve::Circle { frame, .. } => (frame.origin, frame.z, AlignKind::Circle),
                Curve::Ellipse { .. } | Curve::Nurbs(_) => {
                    return Err(invalid(tr!("align-error-edge-kind")));
                }
            }
        }
        AlignRef::Face(f) => {
            let found = resolve_face(solids, f, tol)?;
            let solid = solids[found.body];
            if let Some(plane) = plane_of_face(solid, found.face) {
                (plane.origin, plane.z, AlignKind::Plane)
            } else {
                match &solid.faces[found.face].surface {
                    Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => {
                        (frame.origin, frame.z, AlignKind::Axis)
                    }
                    _ => return Err(invalid(tr!("align-error-face-kind"))),
                }
            }
        }
        AlignRef::Snap(s) => {
            check_snap(doc, s)?;
            let frame = snap_frame(doc, s, solids, tol)?;
            (frame.origin, frame.z, AlignKind::Snap)
        }
    };
    AlignFrame::new(origin, z, kind, tol)
}

/// „Von“ liegt an einem bewegten Körper, „Nach“ an keinem: Es würde sich sonst mitbewegen.
/// `moved` sind die Plätze der bewegten Körper in `solids`.
pub fn check_align_sides(
    from: &AlignRef,
    to: &AlignRef,
    solids: &[&Solid],
    moved: &[usize],
    tol: &Tolerance,
) -> Result<(), FeatureError> {
    let is_moved = |r: &AlignRef| -> Result<bool, FeatureError> {
        Ok(r.body(solids, tol)?.is_some_and(|i| moved.contains(&i)))
    };
    if !is_moved(from)? {
        return Err(invalid(tr!("align-error-from-other-body")));
    }
    if is_moved(to)? {
        return Err(invalid(tr!("align-error-to-same-body")));
    }
    Ok(())
}

/// Kleinste Drehung, die `a` auf `b` stellt (Einheitsvektoren). Genau entgegengesetzte Achsen
/// (bis [`OPPOSITE`]) drehen um `x`, das quer zu `a` steht.
fn smallest_turn(a: DVec3, b: DVec3, x: DVec3) -> DQuat {
    let arc = |a: DVec3, b: DVec3| {
        let axis = a.cross(b);
        let sin = axis.length();
        if sin == 0.0 {
            DQuat::IDENTITY
        } else {
            DQuat::from_axis_angle((axis / sin).normalize(), sin.atan2(a.dot(b)))
        }
    };
    if a.dot(b) < 0.0 && a.cross(b).length() <= OPPOSITE {
        let half = DQuat::from_axis_angle(x, PI);
        // Der Rest gleicht die Abweichung innerhalb der Schwelle aus.
        arc(half * a, b) * half
    } else {
        arc(a, b)
    }
}

/// Bis zu diesem Sinus des Winkels zählen Achsen als genau entgegengesetzt.
const OPPOSITE: f64 = 1e-9;

/// Starre Bewegung, die `from` auf `to` ausrichtet (O17, O18): kleinste Drehung um den Ursprung von
/// `from`, „Umkehren“ um dessen mitgedrehte X-Richtung, „Winkel“ um die Achse von `to`, dann die
/// kürzeste Verschiebung. Fangpunkt auf Fangpunkt stellt auch die X-Richtungen gleich.
/// `quarter_turns` zählt modulo 4 und nur, wo es „Winkel“ gibt ([`angle_allowed`]).
pub fn align_matrix(from: &AlignFrame, to: &AlignFrame, flip: bool, quarter_turns: u8) -> DMat4 {
    use AlignKind::{Axis, Circle, Line, Plane, Point, Snap};
    let mut q = smallest_turn(from.z, to.z, from.x);
    if (from.kind, to.kind) == (Snap, Snap) {
        let x = q * from.x;
        let angle = to.z.dot(x.cross(to.x)).atan2(x.dot(to.x));
        q = DQuat::from_axis_angle(to.z, angle) * q;
    }
    if flip {
        q *= DQuat::from_axis_angle(from.x, PI);
    }
    let turns = quarter_turns % 4;
    if turns > 0 && angle_allowed(from.kind, to.kind) {
        q = DQuat::from_axis_angle(to.z, -FRAC_PI_2 * f64::from(turns)) * q;
    }
    let gap = to.origin - from.origin;
    let along = to.z * gap.dot(to.z);
    let shift = match (to.kind, from.kind) {
        (Plane, _) => along,
        // Die Linie steht nach der Drehung quer zur Ebene und schneidet sie immer.
        (Line | Axis, Plane) => DVec3::ZERO,
        (Line | Axis, _) => gap - along,
        (Point | Circle | Snap, Line | Axis) => gap - along,
        (Point | Circle | Snap, Plane) => along,
        (Point | Circle | Snap, Point | Circle | Snap) => gap,
    };
    let q = q.normalize();
    // T(shift)·T(o)·R·T(−o)
    DMat4::from_rotation_translation(q, from.origin - q * from.origin + shift)
}
