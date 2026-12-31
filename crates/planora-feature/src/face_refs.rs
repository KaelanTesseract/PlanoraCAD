//! Flächenbezüge nach einem Profilwechsel der Extrusion (TP 5a, Handtest F3).
//!
//! Ein Flächenbezug trägt nur Herkunft, Rolle und Prüfpunkt; bei mehreren Profilen haben alle
//! Werkzeugkörper dieselben Rollen. Wechselt das Profil, fände die Auflösung über den nächsten
//! Prüfpunkt still die gleichnamige Fläche eines anderen Profils. Darum prüft das Bearbeiten
//! vor dem Übernehmen jeden späteren Bezug auf die Extrusion: Stammt die Fläche vorher und nachher
//! aus demselben Werkzeugkörper (gleiche Geometrie), folgt der Bezug; sonst wird er als
//! verloren markiert (Rolle mit [`DROPPED_PREFIX`]) und das spätere Feature meldet einen Fehler
//! (Spec: nie still eine andere Fläche). Rückgängig stellt den alten Bezug über das Bild her.

use crate::align::AlignRef;
use crate::axes::{AxisDef, AxisEdgeRef};
use crate::hole::{HoleExtent, HolePlacement, HolePoint, HoleTarget};
use crate::model::{CopySource, Document, FeatureId, FeatureKind, IncludeRef, VertexRef};
use crate::pattern::step::PatternLayout;
use crate::placement::{LineRef, Motion};
use crate::planes::{AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PointRef};
use crate::points::{CenterRef, PointDef};
use crate::pull_direction::DirectionRef;
use crate::refs::{EdgeRef, FaceRef, resolve_face};
use crate::ucs::{DirRef, FaceAt, SnapRef};
use planora_kernel::Solid;

/// Vorsatz der Rolle eines verlorenen Flächenbezugs. Keine Fläche trägt ihn, der Bezug löst
/// darum nie mehr auf; die Meldung nennt die Rolle ohne Vorsatz.
pub const DROPPED_PREFIX: &str = "\u{2205}";

/// Rolle ohne den Vorsatz eines verlorenen Bezugs; `true`, wenn er da war.
pub fn strip_dropped(role: &str) -> (&str, bool) {
    match role.strip_prefix(DROPPED_PREFIX) {
        Some(r) => (r, true),
        None => (role, false),
    }
}

fn edge(e: &mut EdgeRef, out: &mut dyn FnMut(&mut FaceRef)) {
    out(&mut e.a);
    out(&mut e.b);
}

fn extent(e: &mut crate::extrude_options::Extent, out: &mut dyn FnMut(&mut FaceRef)) {
    if let crate::extrude_options::Extent::ToObject { target, .. } = e {
        match target {
            crate::extrude_options::ExtentTarget::Base(b) => base(b, out),
            crate::extrude_options::ExtentTarget::Vertex(v) => edge(&mut v.edge, out),
        }
    }
}

fn revolve_extent(
    e: &mut crate::revolve_options::RevolveExtent,
    out: &mut dyn FnMut(&mut FaceRef),
) {
    if let crate::revolve_options::RevolveExtent::ToObject(target) = e {
        match target {
            crate::extrude_options::ExtentTarget::Base(b) => base(b, out),
            crate::extrude_options::ExtentTarget::Vertex(v) => edge(&mut v.edge, out),
        }
    }
}

fn point(p: &mut PointRef, out: &mut dyn FnMut(&mut FaceRef)) {
    if let PointRef::EdgeEnd { edge: e, .. } = p {
        edge(e, out);
    }
}

fn base(b: &mut PlaneBase, out: &mut dyn FnMut(&mut FaceRef)) {
    if let PlaneBase::Face(r) = b {
        out(r);
    }
}

fn split_tools(tools: &mut [crate::split::SplitTool], out: &mut dyn FnMut(&mut FaceRef)) {
    tools.iter_mut().for_each(|t| split_tool(t, out));
}

fn split_tool(t: &mut crate::split::SplitTool, out: &mut dyn FnMut(&mut FaceRef)) {
    match t {
        crate::split::SplitTool::Plane(b) => base(b, out),
        crate::split::SplitTool::Face(f) => out(f),
        crate::split::SplitTool::Curve { .. } | crate::split::SplitTool::Body(_) => {}
    }
}

fn snap(s: &mut SnapRef, out: &mut dyn FnMut(&mut FaceRef)) {
    match s {
        SnapRef::Point(p) => point(p, out),
        SnapRef::Curve {
            curve: AxisEdgeRef::Body(e),
            ..
        } => edge(e, out),
        SnapRef::Curve { .. } | SnapRef::Profile { .. } => {}
        SnapRef::Face { face, at } => {
            out(face);
            if let FaceAt::OnEdge { edge: e, .. } = at {
                edge(e, out);
            }
        }
    }
}

fn direction(d: &mut DirectionRef, out: &mut dyn FnMut(&mut FaceRef)) {
    match d {
        DirectionRef::Plane(b) => base(b, out),
        DirectionRef::Edge(e) => edge(e, out),
        DirectionRef::Face(f) => out(f),
        DirectionRef::Axis(_) | DirectionRef::ConstructionAxis(_) | DirectionRef::UcsAxis(..) => {}
    }
}

fn line(l: &mut LineRef, out: &mut dyn FnMut(&mut FaceRef)) {
    match l {
        LineRef::Axis(AxisRef::Edge(e)) => edge(e, out),
        LineRef::Axis(_) => {}
        LineRef::Revolved(f) => out(f),
    }
}

/// Die Flächenbezüge einer Bewegung.
fn motion(m: &mut Motion, out: &mut dyn FnMut(&mut FaceRef)) {
    match m {
        Motion::Free { .. } | Motion::Translate { .. } => {}
        Motion::Along { dir, .. } => move_direction(dir, out),
        Motion::Rotate { axis, .. } => line(axis, out),
        Motion::PointToPoint { from, to } => {
            snap(from, out);
            snap(to, out);
        }
        Motion::PointToPosition { point, .. } => snap(point, out),
        Motion::Align { from, to, .. } => {
            for r in [from, to] {
                match r {
                    AlignRef::Point(p) => point(p, out),
                    AlignRef::Edge(e) => edge(e, out),
                    AlignRef::Face(f) => out(f),
                    AlignRef::Snap(s) => snap(s, out),
                }
            }
        }
    }
}

fn move_direction(d: &mut DirRef, out: &mut dyn FnMut(&mut FaceRef)) {
    match d {
        DirRef::Axis(AxisRef::Edge(e)) => edge(e, out),
        DirRef::Axis(_) => {}
        DirRef::Plane(b) => base(b, out),
        DirRef::Revolved(f) => out(f),
    }
}

/// Alle harten Flächenbezüge der Art (auch die beiden Flächen jedes Kantenbezugs) und die
/// einfachen Kopien einer Skizze (Kante, Schnitt, Umriss, Einbeziehen, isoparametrische Kurve).
fn collect(kind: &mut FeatureKind, out: &mut dyn FnMut(&mut FaceRef)) {
    match kind {
        FeatureKind::Pattern(p) => match &mut p.layout {
            PatternLayout::Rect { first, second } => {
                for a in [&mut first.axis, &mut second.axis].into_iter().flatten() {
                    if let AxisRef::Edge(e) = a {
                        edge(e, out);
                    }
                }
            }
            PatternLayout::Circle { axis, .. } => line(axis, out),
            PatternLayout::Path(p) => {
                for e in &mut p.edges {
                    if let AxisEdgeRef::Body(e) = e {
                        edge(e, out);
                    }
                }
            }
        },
        FeatureKind::Mirror(m) => base(&mut m.plane, out),
        FeatureKind::Sketch(s) => {
            if let crate::model::SketchPlane::OnFace(r) = &mut s.plane {
                out(r);
            }
            for c in &mut s.copies {
                match &mut c.source {
                    CopySource::Edge(e) => edge(e, out),
                    CopySource::Section { face, .. }
                    | CopySource::Silhouette { face, .. }
                    | CopySource::Isoparametric { face, .. } => out(face),
                    CopySource::Include(i) => match i {
                        IncludeRef::Edge(e) | IncludeRef::Vertex(VertexRef { edge: e, .. }) => {
                            edge(e, out)
                        }
                        IncludeRef::FaceBoundary(f) => out(f),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        FeatureKind::Extrude {
            profiles, options, ..
        } => {
            if let crate::model::ProfileSel::Faces(faces) = profiles {
                faces.iter_mut().for_each(&mut *out);
            }
            if let Some(o) = options {
                if let crate::extrude_options::ExtrudeStart::Object(b) = &mut o.start {
                    base(b, out);
                }
                extent(&mut o.extent, out);
                if let crate::extrude_options::ExtrudeDirection2::TwoSides(s2) = &mut o.direction {
                    extent(&mut s2.extent, out);
                }
            }
        }
        FeatureKind::Revolve {
            profiles, options, ..
        } => {
            if let crate::model::ProfileSel::Faces(faces) = profiles {
                faces.iter_mut().for_each(&mut *out);
            }
            if let Some(o) = options {
                if let Some(crate::revolve_options::RevolveAxisRef::CylinderFace(f)) = &mut o.axis {
                    out(f);
                } else if let Some(crate::revolve_options::RevolveAxisRef::Axis(AxisRef::Edge(e))) =
                    &mut o.axis
                {
                    edge(e, out);
                }
                revolve_extent(&mut o.extent, out);
                if let crate::revolve_options::RevolveDirection::TwoSides(s2) = &mut o.direction {
                    revolve_extent(&mut s2.extent, out);
                }
            }
        }
        FeatureKind::Verrunden { edges, .. } => {
            for e in edges {
                edge(e, out);
            }
        }
        FeatureKind::OffsetFaces(s) => {
            for p in &mut s.picks {
                p.faces.iter_mut().for_each(&mut *out);
            }
        }
        FeatureKind::Thread(t) => {
            for p in &mut t.picks {
                p.faces.iter_mut().for_each(&mut *out);
            }
        }
        FeatureKind::MoveFaces(s) => {
            for p in &mut s.picks {
                p.faces.iter_mut().for_each(&mut *out);
            }
            motion(&mut s.motion, out);
        }
        FeatureKind::ReplaceFaces(s) => {
            for p in &mut s.picks {
                p.faces.iter_mut().for_each(&mut *out);
            }
            match &mut s.target {
                crate::face_edit::ReplaceWith::Plane(b) => base(b, out),
                crate::face_edit::ReplaceWith::Face(f) => out(f),
            }
        }
        FeatureKind::SplitBody(s) => split_tools(&mut s.tools, out),
        FeatureKind::SplitFace(s) => {
            for p in &mut s.faces {
                p.faces.iter_mut().for_each(&mut *out);
            }
            split_tools(&mut s.tools, out);
            if let crate::split::FaceSplitKind::Vector(d) = &mut s.kind {
                direction(d, out);
            }
        }
        FeatureKind::SilhouetteSplit(s) => direction(&mut s.view, out),
        FeatureKind::Taper(s) => {
            for p in &mut s.picks {
                p.faces.iter_mut().for_each(&mut *out);
            }
            base(&mut s.pull, out);
            for t in s.kind.tools_mut() {
                match t {
                    crate::taper::PartingTool::Tool(t) => split_tool(t, out),
                    crate::taper::PartingTool::Edge(e) => edge(e, out),
                }
            }
            if let crate::taper::TaperType::Moving { fixed, .. } = &mut s.kind {
                fixed.iter_mut().for_each(|e| edge(e, out));
            }
        }
        FeatureKind::Shell(s) => {
            for t in &mut s.targets {
                t.faces.iter_mut().for_each(&mut *out);
            }
        }
        FeatureKind::Plane(p) => match &mut p.def {
            PlaneDef::Offset { base: b, to, .. } => {
                base(b, out);
                if let Some(p) = to {
                    point(p, out);
                }
            }
            PlaneDef::Angle { axis, .. } => {
                if let AxisRef::Edge(e) = axis {
                    edge(e, out);
                }
            }
            PlaneDef::Mid { a, b } => {
                base(a, out);
                base(b, out);
            }
            PlaneDef::ThreePoints(points) => {
                for p in points {
                    if let PointRef::EdgeEnd { edge: e, .. } = p {
                        edge(e, out);
                    }
                }
            }
            PlaneDef::Tangent { face, base: b, .. } => {
                out(face);
                base(b, out);
            }
            PlaneDef::Perpendicular {
                base: pb,
                reference,
                ..
            } => {
                match pb {
                    PerpBase::Flat(b) => base(b, out),
                    PerpBase::Curved(face) => out(face),
                }
                if let Some(p) = reference {
                    point(p, out);
                }
            }
            PlaneDef::TwoEdges { a, b } => {
                for axis in [a, b] {
                    if let AxisRef::Edge(e) = axis {
                        edge(e, out);
                    }
                }
            }
            PlaneDef::AlongPath { path, extent, .. } => {
                match path {
                    PathRef::Edges(edges) => {
                        for e in edges {
                            if let AxisEdgeRef::Body(e) = e {
                                edge(e, out);
                            }
                        }
                    }
                    PathRef::Axis(AxisRef::Edge(e)) => edge(e, out),
                    PathRef::Axis(_) => {}
                }
                if let PathExtent::ToObject(p) = extent {
                    point(p, out);
                }
            }
        },
        FeatureKind::Axis(a) => match &mut a.def {
            AxisDef::Revolved(face) | AxisDef::PerpAtPoint { face, .. } => out(face),
            AxisDef::TwoPlanes(a, b) => {
                base(a, out);
                base(b, out);
            }
            AxisDef::TwoPoints(a, b) => {
                point(a, out);
                point(b, out);
            }
            AxisDef::Edge(AxisEdgeRef::Body(e)) => edge(e, out),
            AxisDef::Edge(AxisEdgeRef::Sketch { .. }) => {}
            AxisDef::PerpToFace { plane, point: p } => {
                base(plane, out);
                point(p, out);
            }
        },
        FeatureKind::Point(p) => match &mut p.def {
            PointDef::AtPoint(p) => point(p, out),
            PointDef::TwoEdges(a, b) => {
                for axis in [a, b] {
                    if let AxisRef::Edge(e) = axis {
                        edge(e, out);
                    }
                }
            }
            PointDef::ThreePlanes(planes) => {
                for b in planes {
                    base(b, out);
                }
            }
            PointDef::Center(CenterRef::Edge(e)) => edge(e, out),
            PointDef::Center(CenterRef::Face(f)) => out(f),
            PointDef::Center(CenterRef::SketchCurve { .. }) => {}
            PointDef::EdgePlane(a, b) => {
                if let AxisRef::Edge(e) = a {
                    edge(e, out);
                }
                base(b, out);
            }
            PointDef::AlongPath { path, mode, .. } => {
                match path {
                    PathRef::Edges(edges) => {
                        for e in edges {
                            if let AxisEdgeRef::Body(e) = e {
                                edge(e, out);
                            }
                        }
                    }
                    PathRef::Axis(AxisRef::Edge(e)) => edge(e, out),
                    PathRef::Axis(_) => {}
                }
                if let PathExtent::ToObject(p) = mode {
                    point(p, out);
                }
            }
        },
        FeatureKind::Ucs(u) => {
            snap(&mut u.snap, out);
            for dir in [&mut u.z_axis, &mut u.x_axis].into_iter().flatten() {
                move_direction(dir, out);
            }
        }
        FeatureKind::MoveBodies(m) => motion(&mut m.motion, out),
        FeatureKind::ScaleBodies(s) => point(&mut s.point, out),
        FeatureKind::Canvas(c) => {
            if let crate::canvas::CanvasBase::Face(r) = &mut c.base {
                out(r);
            }
        }
        FeatureKind::Hole(h) => {
            if let HolePlacement::AtPoint {
                plane,
                point: at,
                edges,
            } = &mut h.placement
            {
                base(plane, out);
                match at {
                    HolePoint::Free(_) | HolePoint::Center(CenterRef::SketchCurve { .. }) => {}
                    HolePoint::At(p) => point(p, out),
                    HolePoint::Center(CenterRef::Edge(e)) | HolePoint::EdgeMid(e) => edge(e, out),
                    HolePoint::Center(CenterRef::Face(f)) => out(f),
                }
                for e in edges {
                    edge(&mut e.edge, out);
                }
            }
            match &mut h.extent {
                HoleExtent::To {
                    target: HoleTarget::Base(b),
                } => base(b, out),
                HoleExtent::To {
                    target: HoleTarget::Point(p),
                } => point(p, out),
                HoleExtent::Distance(_) | HoleExtent::All => {}
            }
        }
        _ => {}
    }
}

/// Ruft `f` für jeden Flächenbezug der Art auf (siehe [`collect`]), stets in derselben
/// Reihenfolge.
pub(crate) fn for_each_face_ref(kind: &mut FeatureKind, f: &mut dyn FnMut(&mut FaceRef)) {
    collect(kind, f);
}

/// Gleiche Geometrie zweier Werkzeugkörper (gleiche Eckpunkte in gleicher Reihenfolge). Die
/// Rechnung ist deterministisch: ein unverändertes Profil ergibt dieselben Punkte.
fn same_tool(a: &Solid, b: &Solid, linear: f64) -> bool {
    let pa: Vec<_> = a.vertices.iter().map(|(_, v)| v.point).collect();
    let pb: Vec<_> = b.vertices.iter().map(|(_, v)| v.point).collect();
    pa.len() == pb.len() && pa.iter().zip(&pb).all(|(p, q)| p.distance(*q) <= linear)
}

impl Document {
    /// Vor dem Übernehmen einer Extrusion `idx` mit der neuen Art `new`: Hat sich die Profilwahl
    /// geändert, werden spätere Flächenbezüge auf diese Extrusion, deren Fläche nachher aus einem
    /// anderen Werkzeugkörper käme, als verloren markiert ([`DROPPED_PREFIX`]). Lässt sich vorher
    /// oder nachher kein Werkzeug rechnen, bleibt alles, wie es ist (der Fehler zeigt sich dann
    /// an der Extrusion selbst).
    pub(crate) fn drop_face_refs_of_changed_profiles(&mut self, idx: usize, new: &FeatureKind) {
        let f = &self.features[idx];
        let id: FeatureId = f.id;
        let (
            FeatureKind::Extrude {
                sketch: s_old,
                profiles: p_old,
                ..
            },
            FeatureKind::Extrude {
                sketch: s_new,
                profiles: p_new,
                ..
            },
        ) = (&f.kind, new)
        else {
            return;
        };
        if s_old == s_new && p_old == p_new {
            return;
        }
        let refers = |k: &FeatureKind| {
            let mut k = k.clone();
            let mut hit = false;
            for_each_face_ref(&mut k, &mut |r| hit |= self.original_on(r, id).is_some());
            hit
        };
        if !self.features.iter().skip(idx + 1).any(|g| refers(&g.kind)) {
            return;
        }
        let visible = self.visible_at(idx);
        let tools = |kind: &FeatureKind| {
            crate::extrude_build::tools(self, &self.kernel, id, kind, &visible).ok()
        };
        let (Some(old), Some(now)) = (tools(&f.kind), tools(new)) else {
            return;
        };
        let tol = self.kernel.tolerance;
        let old_refs: Vec<&Solid> = old.iter().collect();
        let new_refs: Vec<&Solid> = now.iter().collect();
        let mut drop: Vec<(usize, usize)> = Vec::new();
        for (k, g) in self.features.iter().enumerate().skip(idx + 1) {
            let mut kind = g.kind.clone();
            let mut n = 0;
            for_each_face_ref(&mut kind, &mut |r| {
                let this = n;
                n += 1;
                if strip_dropped(&r.role).1 {
                    return;
                }
                // Auch die Fläche einer Kopie kommt aus dem Werkzeugkörper ihres Originals.
                let Some(r) = self.original_on(r, id) else {
                    return;
                };
                let Ok(before) = resolve_face(&old_refs, &r, &tol) else {
                    return;
                };
                let kept = resolve_face(&new_refs, &r, &tol).is_ok_and(|after| {
                    same_tool(old_refs[before.body], new_refs[after.body], tol.linear)
                });
                if !kept {
                    drop.push((k, this));
                }
            });
        }
        for (k, at) in drop {
            let mut n = 0;
            for_each_face_ref(&mut self.features[k].kind, &mut |r| {
                if n == at {
                    r.role = format!("{DROPPED_PREFIX}{}", r.role);
                }
                n += 1;
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extrude_options::Participants;
    use crate::hole::{HoleEdge, HoleFeature, HoleTap};
    use crate::hole_profile::HoleShape;
    use crate::model::BodyRef;
    use crate::placement::BodyMove;
    use planora_math::DVec3;

    fn face(role: &str) -> FaceRef {
        FaceRef {
            origin: 1,
            role: role.into(),
            hint: DVec3::ZERO,
        }
    }

    fn face_of(origin: u64) -> FaceRef {
        FaceRef {
            origin,
            ..face("seite")
        }
    }

    /// „Drehen“ nennt Flächen über die Kante (beide Nachbarn) und über die Achse eines Mantels;
    /// beide Bezüge werden gefunden und lassen sich umschreiben.
    #[test]
    fn a_rotation_names_the_faces_of_its_axis() {
        let edge = EdgeRef {
            a: face_of(1),
            b: face_of(2),
            hint: DVec3::ZERO,
        };
        let cases = [
            (LineRef::Axis(AxisRef::Edge(edge)), vec![1, 2]),
            (LineRef::Revolved(face_of(3)), vec![3]),
            (
                LineRef::Axis(AxisRef::Standard(crate::planes::StdAxis::X)),
                vec![],
            ),
        ];
        for (axis, want) in cases {
            let body = BodyRef {
                feature: FeatureId(9),
                index: 0,
            };
            let mut kind = FeatureKind::MoveBodies(BodyMove {
                bodies: vec![body],
                motion: Motion::Rotate {
                    axis,
                    angle_deg: 30.0,
                },
            });
            for_each_face_ref(&mut kind, &mut |r| r.origin += 10);
            let mut seen = Vec::new();
            for_each_face_ref(&mut kind, &mut |r| seen.push(r.origin - 10));
            assert_eq!(seen, want);
        }
    }

    fn edge_of(a: &str, b: &str) -> EdgeRef {
        EdgeRef {
            a: face(a),
            b: face(b),
            hint: DVec3::ZERO,
        }
    }

    fn roles(point: HolePoint, target: HoleTarget) -> String {
        let mut kind = FeatureKind::Hole(Box::new(HoleFeature {
            placement: HolePlacement::AtPoint {
                plane: PlaneBase::Face(face("P")),
                point,
                edges: [("a", "b"), ("c", "d")]
                    .map(|(a, b)| HoleEdge {
                        edge: edge_of(a, b),
                        distance: 1.0,
                        opposite: false,
                    })
                    .to_vec(),
            },
            shape: HoleShape::Simple,
            tap: HoleTap::None,
            diameter: 10.0,
            tip_angle: None,
            extent: HoleExtent::To { target },
            flip: false,
            participants: Participants::Auto,
            kept: Vec::new(),
        }));
        let mut out = String::new();
        for_each_face_ref(&mut kind, &mut |r| out += &r.role);
        out
    }

    #[test]
    fn every_reference_of_a_hole_is_visited() {
        let end = |a, b| PointRef::EdgeEnd {
            edge: edge_of(a, b),
            end: false,
        };
        let to_face = || HoleTarget::Base(PlaneBase::Face(face("Z")));
        assert_eq!(
            roles(HolePoint::EdgeMid(edge_of("x", "y")), to_face()),
            "PxyabcdZ"
        );
        assert_eq!(
            roles(
                HolePoint::Center(CenterRef::Edge(edge_of("x", "y"))),
                to_face()
            ),
            "PxyabcdZ"
        );
        assert_eq!(
            roles(HolePoint::Center(CenterRef::Face(face("K"))), to_face()),
            "PKabcdZ"
        );
        assert_eq!(
            roles(
                HolePoint::At(end("x", "y")),
                HoleTarget::Point(end("u", "v"))
            ),
            "Pxyabcduv"
        );
    }
}
