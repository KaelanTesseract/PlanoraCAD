//! Richtungsbezug für Entformungs- und Zugänglichkeitsanalyse (Teilprojekt 10g): Die
//! Entformungsrichtung ist eine Ursprungsachse, eine Ebene, eine gerade Kante oder eine ebene,
//! zylindrische oder kegelige Fläche. Die Auflösung liefert immer einen Einheitsvektor.

use crate::error::FeatureError;
use crate::model::{Document, FeatureId};
use crate::planes::{PlaneBase, StdAxis, resolve_plane_base};
use crate::refs::{EdgeRef, FaceRef, resolve_edge, resolve_face};
use planora_i18n::tr;
use planora_kernel::{Curve, Face, Id, Solid, Surface};
use planora_math::{DVec3, Tolerance};
use planora_sketch::plane_of_face;

/// Woraus die Richtung abgeleitet wird.
#[derive(Clone, Debug, PartialEq)]
pub enum DirectionRef {
    /// Ursprungsachse, positive Richtung.
    Axis(StdAxis),
    /// Normale einer Ursprungs- oder Konstruktionsebene.
    Plane(PlaneBase),
    /// Gerade Körperkante, von Start nach Ende.
    Edge(EdgeRef),
    /// Ebene, zylindrische oder kegelige Körperfläche.
    Face(FaceRef),
    /// Richtung einer Konstruktionsachse (TP 5c).
    ConstructionAxis(FeatureId),
    /// Kinderachse eines Benutzerkoordinatensystems (TP 7 E3), positive Richtung.
    UcsAxis(FeatureId, StdAxis),
}

/// Richtungsbezug samt Umkehr.
#[derive(Clone, Debug, PartialEq)]
pub struct PullDirection {
    pub reference: DirectionRef,
    /// Kehrt die aufgelöste Richtung um.
    pub flip: bool,
}

fn bad() -> FeatureError {
    FeatureError::InvalidInput(tr!("pull-direction-bad"))
}

/// Löst den Bezug zu einem Einheitsvektor auf (ohne Umkehr).
pub fn resolve_direction(
    doc: &Document,
    r: &DirectionRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    match r {
        DirectionRef::Axis(a) => Ok(match a {
            StdAxis::X => DVec3::X,
            StdAxis::Y => DVec3::Y,
            StdAxis::Z => DVec3::Z,
        }),
        DirectionRef::Plane(base) => Ok(resolve_plane_base(doc, base, solids, tol)?.z),
        DirectionRef::ConstructionAxis(id) => doc.axis_line(*id).map(|l| l.dir).ok_or_else(bad),
        DirectionRef::UcsAxis(id, a) => doc.ucs_axis(*id, *a).map(|l| l.dir).ok_or_else(bad),
        DirectionRef::Face(f) => {
            let found = resolve_face(solids, f, tol)?;
            let solid = solids[found.body];
            let face = solid.faces.get(found.face).ok_or_else(bad)?;
            match &face.surface {
                Surface::Plane { .. } => plane_of_face(solid, found.face)
                    .map(|fr| fr.z)
                    .ok_or_else(bad),
                Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => Ok(frame.z),
                _ => Err(bad()),
            }
        }
        DirectionRef::Edge(e) => {
            let found = resolve_edge(solids, e, tol)?;
            let solid = solids[found.body];
            let edge = &solid.edges[found.edge];
            if !matches!(edge.curve, Curve::Line { .. }) {
                return Err(bad());
            }
            let dir = (solid.vertices[edge.end].point - solid.vertices[edge.start].point)
                .normalize_or_zero();
            if dir == DVec3::ZERO {
                return Err(bad());
            }
            Ok(dir)
        }
    }
}

impl PullDirection {
    /// Aufgelöste Einheitsrichtung mit angewandter Umkehr.
    pub fn resolve(
        &self,
        doc: &Document,
        solids: &[&Solid],
        tol: &Tolerance,
    ) -> Result<DVec3, FeatureError> {
        let d = resolve_direction(doc, &self.reference, solids, tol)?;
        Ok(if self.flip { -d } else { d })
    }
}

/// Taugt die Fläche als Richtungsbezug (eben, zylindrisch oder kegelig)? Für den Auswahlfilter.
pub fn direction_kind_ok(solid: &Solid, face: Id<Face>) -> bool {
    solid.faces.get(face).is_some_and(|f| {
        matches!(
            f.surface,
            Surface::Plane { .. } | Surface::Cylinder { .. } | Surface::Cone { .. }
        )
    })
}
