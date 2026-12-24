//! Hängt eine Bewegung an einer bestimmten Fläche des bewegten Körpers? Zieht man an ihr, folgt
//! die Bewegung, und statt der Fläche wandert die Gegenseite (für „Drücken/Ziehen“).

use planora_kernel::{FaceTag, Solid, Surface};
use planora_math::Tolerance;

use crate::align::AlignRef;
use crate::axes::AxisEdgeRef;
use crate::model::Document;
use crate::placement::{LineRef, Motion, snap_point};
use crate::planes::{AxisRef, PointRef};
use crate::refs::{EdgeRef, FaceRef};
use crate::ucs::{FaceAt, SnapRef};

impl Motion {
    /// Liegt ein Bezug der Bewegung auf der Fläche `tag` von `solid` (Stand vor der Bewegung)?
    /// Richtungen zählen nicht: Sie ändern sich beim Ziehen nicht.
    pub fn is_held_by(&self, doc: &Document, solid: &Solid, tag: &FaceTag) -> bool {
        let held = Held { doc, solid, tag };
        match self {
            Motion::Free { .. } | Motion::Translate { .. } | Motion::Along { .. } => false,
            Motion::Rotate { axis, .. } => match axis {
                LineRef::Axis(AxisRef::Edge(e)) => held.edge(e),
                LineRef::Axis(_) => false,
                LineRef::Revolved(f) => held.face(f),
            },
            Motion::PointToPoint { from, to } => held.snap(from) || held.snap(to),
            Motion::PointToPosition { point, .. } => held.snap(point),
            Motion::Align { from, to, .. } => [from, to].into_iter().any(|r| match r {
                AlignRef::Point(p) => held.snap(&SnapRef::Point(p.clone())),
                AlignRef::Edge(e) => held.edge(e),
                AlignRef::Face(f) => held.face(f),
                AlignRef::Snap(s) => held.snap(s),
            }),
        }
    }
}

struct Held<'a> {
    doc: &'a Document,
    solid: &'a Solid,
    tag: &'a FaceTag,
}

impl Held<'_> {
    fn face(&self, f: &FaceRef) -> bool {
        f.tag() == *self.tag
    }

    fn edge(&self, e: &EdgeRef) -> bool {
        self.face(&e.a) || self.face(&e.b)
    }

    fn snap(&self, snap: &SnapRef) -> bool {
        let edge = |e: &EdgeRef| (self.edge(e), [e.a.origin, e.b.origin]);
        let (own, origins) = match snap {
            SnapRef::Point(PointRef::EdgeEnd { edge: e, .. })
            | SnapRef::Curve {
                curve: AxisEdgeRef::Body(e),
                ..
            } => edge(e),
            SnapRef::Face {
                face,
                at: FaceAt::OnEdge { edge: e, .. },
            } => {
                let (own, origins) = edge(e);
                (own || self.face(face), origins)
            }
            SnapRef::Face { face, .. } => (self.face(face), [face.origin; 2]),
            SnapRef::Point(_) | SnapRef::Curve { .. } | SnapRef::Profile { .. } => return false,
        };
        // Auch das obere Ende einer senkrechten Kante oder Achse derselben Extrusion liegt darauf.
        own || (origins.contains(&self.tag.origin) && self.touches(snap))
    }

    fn touches(&self, snap: &SnapRef) -> bool {
        let tol = Tolerance::default();
        let Ok(p) = snap_point(self.doc, snap, &[self.solid], &tol) else {
            return false;
        };
        let mine = |f: &&planora_kernel::Face| f.tag.as_ref() == Some(self.tag);
        let mut faces = self.solid.faces.iter().map(|(_, f)| f).filter(mine);
        faces.any(|f| match &f.surface {
            Surface::Plane { frame } => (p - frame.origin).dot(frame.z).abs() <= tol.linear,
            _ => false,
        })
    }
}
