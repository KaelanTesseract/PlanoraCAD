//! Bewegung von Körpern (TP 9 E1): [`Motion`] beschreibt, wie verschoben oder gedreht wird, und
//! wird gegen den Stand direkt vor dem Schritt zu einer starren Matrix ausgewertet.

use planora_i18n::tr;
use planora_kernel::{Solid, Surface};
use planora_math::{DMat4, DQuat, DVec3, Tolerance};

use crate::error::FeatureError;
use crate::model::{BodyRef, Document, FeatureId};
use crate::planes::{AxisRef, computed_sketch, resolve_axis};
use crate::refs::{FaceRef, resolve_edge, resolve_face};
use crate::ucs::{DirRef, SnapRef, resolve_dir, snap_frame};
use planora_sketch::CurveKind;

/// Schritt „Verschieben“: dieselbe Bewegung für alle Körper.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyMove {
    pub bodies: Vec<BodyRef>,
    pub motion: Motion,
}

/// Gerade mit Lage im Raum: Achse oder Kante, sonst die Achse einer Drehfläche.
#[derive(Clone, Debug, PartialEq)]
pub enum LineRef {
    Axis(AxisRef),
    /// Zylinder- oder Kegelfläche.
    Revolved(FaceRef),
}

/// Achsen, in denen Zahlen gelten. Bis TP 17 (Baugruppen) sind beide gleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    Component,
    Design,
}

/// Art und Eingaben einer Bewegung. Längen in mm, Winkel in Grad.
#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    /// Drehung um den Ursprung, danach Verschiebung.
    Free {
        rotation: DQuat,
        translation: DVec3,
    },
    Translate {
        space: Space,
        delta: DVec3,
    },
    /// Abstand entlang einer Richtung.
    Along {
        dir: DirRef,
        distance: f64,
    },
    /// Drehung um eine Gerade (Rechte-Hand-Regel).
    Rotate {
        axis: LineRef,
        angle_deg: f64,
    },
    /// Verschiebung von einem Punkt auf einen anderen, ohne Drehung.
    PointToPoint {
        from: SnapRef,
        to: SnapRef,
    },
    /// Verschiebung, die `point` auf `position` bringt.
    PointToPosition {
        point: SnapRef,
        space: Space,
        position: DVec3,
    },
}

impl LineRef {
    /// Punkt auf der Geraden und ihre Einheitsrichtung.
    pub fn resolve(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<(DVec3, DVec3), FeatureError> {
        match self {
            LineRef::Axis(axis) => {
                // Richtung und Prüfungen (gerade, Länge) wie bei den Achsen des BKS; so zählt auch
                // die Höhe von 3D-Skizzenlinien.
                let dir = resolve_dir(doc, &DirRef::Axis(axis.clone()), solids, tol)?;
                let point = match axis {
                    AxisRef::Edge(e) => {
                        let found = resolve_edge(solids, e, tol)?;
                        let solid = solids[found.body];
                        solid.vertices[solid.edges[found.edge].start].point
                    }
                    AxisRef::SketchLine { sketch, curve } => {
                        let sk = computed_sketch(doc, *sketch)?;
                        let missing = || FeatureError::InvalidInput(tr!("ucs-error-curve-missing"));
                        let Some(CurveKind::Line { a, .. }) =
                            sk.curve(*curve).map(|c| c.kind.clone())
                        else {
                            return Err(missing());
                        };
                        let l = sk.point_xyz(a).map_err(|_| missing())?;
                        sk.frame().point(l.x, l.y, l.z)
                    }
                    _ => resolve_axis(doc, axis, solids, tol)?.0,
                };
                Ok((point, dir))
            }
            LineRef::Revolved(face) => {
                let found = resolve_face(solids, face, tol)?;
                match &solids[found.body].faces[found.face].surface {
                    Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => {
                        Ok((frame.origin, frame.z.normalize()))
                    }
                    _ => Err(FeatureError::InvalidInput(tr!("ucs-error-face-no-axis"))),
                }
            }
        }
    }

    fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            LineRef::Axis(a) => DirRef::Axis(a.clone()).dependencies(out),
            LineRef::Revolved(f) => out.push(FeatureId(f.origin)),
        }
    }
}

/// Zahlen der Bewegung müssen endlich sein.
fn finite(ok: bool) -> Result<(), FeatureError> {
    if ok {
        Ok(())
    } else {
        Err(FeatureError::InvalidInput(tr!("sketch-err-value-finite")))
    }
}

/// Normierte Drehung; Null und nicht endliche Werte sind ein Fehler. Vor dem Normieren wird durch
/// den größten Anteil geteilt, damit auch sehr kleine oder große Werte starr bleiben.
fn unit_rotation(q: DQuat) -> Result<DQuat, FeatureError> {
    let largest = q.x.abs().max(q.y.abs()).max(q.z.abs()).max(q.w.abs());
    if !q.is_finite() || largest == 0.0 {
        return Err(FeatureError::InvalidInput(tr!("move-error-rotation")));
    }
    Ok(DQuat::from_xyzw(q.x / largest, q.y / largest, q.z / largest, q.w / largest).normalize())
}

impl Motion {
    /// Die starre Bewegung. `solids` sind die sichtbaren Körper direkt vor dem Schritt.
    pub fn matrix(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<DMat4, FeatureError> {
        let m = match self {
            Motion::Free {
                rotation,
                translation,
            } => DMat4::from_rotation_translation(unit_rotation(*rotation)?, *translation),
            Motion::Translate { space: _, delta } => DMat4::from_translation(*delta),
            Motion::Along { dir, distance } => {
                finite(distance.is_finite())?;
                DMat4::from_translation(resolve_dir(doc, dir, solids, tol)? * *distance)
            }
            Motion::Rotate { axis, angle_deg } => {
                finite(angle_deg.is_finite())?;
                let (point, dir) = axis.resolve(doc, solids, tol)?;
                let q = DQuat::from_axis_angle(dir, angle_deg.to_radians());
                // T(p)·R(d, w)·T(−p)
                DMat4::from_rotation_translation(q, point - q * point)
            }
            Motion::PointToPoint { from, to } => {
                let a = snap_frame(doc, from, solids, tol)?.origin;
                let b = snap_frame(doc, to, solids, tol)?.origin;
                DMat4::from_translation(b - a)
            }
            Motion::PointToPosition {
                point,
                space: _,
                position,
            } => {
                let a = snap_frame(doc, point, solids, tol)?.origin;
                DMat4::from_translation(*position - a)
            }
        };
        finite(m.is_finite())?;
        Ok(m)
    }

    /// Features, auf die die Bewegung verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut out = Vec::new();
        match self {
            Motion::Free { .. } | Motion::Translate { .. } => {}
            Motion::Along { dir, .. } => dir.dependencies(&mut out),
            Motion::Rotate { axis, .. } => axis.dependencies(&mut out),
            Motion::PointToPoint { from, to } => {
                from.dependencies(&mut out);
                to.dependencies(&mut out);
            }
            Motion::PointToPosition { point, .. } => point.dependencies(&mut out),
        }
        out
    }
}
