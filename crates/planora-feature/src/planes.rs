//! Konstruktionsebenen (Skizzen 6): Versatzebene, Ebene unter Winkel, Mittelebene, Ebene durch
//! drei Punkte und Tangentialebene als eigene Features wie in Autodesk Fusion. Eine Ebene erzeugt
//! keinen Körper, nur ein Koordinatensystem ([`Frame`]); Skizzen können später darauf liegen.
//!
//! Die Rechnung ist rein: Sie liest die sichtbaren Körper und berechneten Skizzen und Ebenen
//! früherer Features, ändert nichts.

use crate::axes::AxisEdgeRef;
use crate::error::FeatureError;
use crate::model::{Document, FeatureId, FeatureKind, SketchPlane, StandardPlane};
use crate::refs::{
    EdgeRef, FaceRef, RefCache, first_face, resolve_edge, resolve_edge_cached, resolve_face,
};
use crate::ucs::{child_axis, child_plane, require_ucs_frame};
use planora_i18n::tr;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DQuat, DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, CurveKind, PointId, plane_of_face};

/// Bezug einer Ebene: Grundebene, ebene Körperfläche oder eine frühere Konstruktionsebene.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaneBase {
    Standard(StandardPlane),
    Face(FaceRef),
    Plane(FeatureId),
    /// Kinderebene (XY, XZ, YZ) eines Benutzerkoordinatensystems ([`Document::ucs_plane`]).
    Ucs(FeatureId, StandardPlane),
}

/// Achse des Ursprungs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StdAxis {
    X,
    Y,
    Z,
}

/// Drehachse einer Ebene unter Winkel: Ursprungsachse, gerade Körperkante, Skizzenlinie,
/// Konstruktionsachse (TP 5c) oder Achse eines Benutzerkoordinatensystems (TP 7 E3).
#[derive(Clone, Debug, PartialEq)]
pub enum AxisRef {
    Standard(StdAxis),
    Edge(EdgeRef),
    SketchLine {
        sketch: FeatureId,
        curve: CurveId,
    },
    /// Die berechnete Achse eines früheren Features „Achse“.
    Construction(FeatureId),
    /// Kinderachse (X, Y, Z) eines Benutzerkoordinatensystems.
    Ucs(FeatureId, StdAxis),
}

/// Punkt einer Ebene durch drei Punkte: Ursprung, Anfang (`end == false`) oder Ende einer
/// Körperkante, Skizzenpunkt, Konstruktionspunkt, Ursprung eines Benutzerkoordinatensystems.
#[derive(Clone, Debug, PartialEq)]
pub enum PointRef {
    Origin,
    EdgeEnd {
        edge: EdgeRef,
        end: bool,
    },
    SketchPoint {
        sketch: FeatureId,
        point: PointId,
    },
    /// Die berechnete Lage eines früheren Features „Punkt“ (harter Bezug wie
    /// [`AxisRef::Construction`]; liest keine Körper).
    Construction(FeatureId),
    /// Ursprung eines Benutzerkoordinatensystems.
    Ucs(FeatureId),
}

/// Art und Eingaben einer Konstruktionsebene. Längen in mm, Winkel in Grad (wie die anderen
/// Winkelfelder, etwa der Fasenwinkel).
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "few planes per document; the fixed array of three points keeps the interface simple"
)]
pub enum PlaneDef {
    /// Parallel zur Basis im Abstand `distance` entlang ihrer Normalen. Mit `to` („Bis Objekt“)
    /// liegt die Ebene stattdessen durch diesen Punkt; `distance` wird dann nicht verwendet
    /// (bleibt aber gespeichert).
    Offset {
        base: PlaneBase,
        distance: f64,
        to: Option<PointRef>,
    },
    /// Durch die Achse, um `angle` gegen die Bezugsebene der Achse gedreht.
    Angle { axis: AxisRef, angle: f64 },
    /// Mittig zwischen zwei Ebenen (parallel: in der Mitte, sonst Winkelhalbierende).
    Mid { a: PlaneBase, b: PlaneBase },
    /// Durch drei Punkte; die x-Achse zeigt vom ersten zum zweiten.
    ThreePoints([PointRef; 3]),
    /// Tangential an einen Zylinder, Kegel oder eine Kugel; der Berührpunkt liegt dort, wo die
    /// Normale der Basis, um `angle` um die Achse der Fläche gedreht, die Fläche trifft.
    Tangent {
        face: FaceRef,
        base: PlaneBase,
        angle: f64,
    },
    /// Lotrechte Ebene (Fusion „Lotrechte Ebene“, gemessen im Fusion-Abgleich 6.1): steht
    /// senkrecht auf der Richtung `direction` der Basis und liegt `distance` mm entlang dieser
    /// Richtung (bei gekrümmter Basis und U als Bogenlänge um die Achse). Mit `reference`
    /// („Auf Objekt“) liegt sie stattdessen durch diesen Punkt; `distance` bleibt gespeichert.
    Perpendicular {
        base: PerpBase,
        direction: UvDirection,
        distance: f64,
        reference: Option<PointRef>,
    },
    /// Durch zwei gerade Kanten oder Achsen, die sich schneiden oder parallel sind.
    TwoEdges { a: AxisRef, b: AxisRef },
    /// Senkrecht auf einem Pfad an der Stelle `value` (nach `extent`), Normale = Tangente in
    /// Laufrichtung. `tangent_chain` steuert nur die Auswahl im Fenster, nicht die Rechnung.
    AlongPath {
        path: PathRef,
        extent: PathExtent,
        value: f64,
        tangent_chain: bool,
    },
}

/// Ebenenrichtung der lotrechten Ebene: Fusions U bzw. V der Basis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UvDirection {
    U,
    V,
}

/// Basis der lotrechten Ebene: eine ebene Basis (Grundebene, ebene Fläche, Konstruktionsebene)
/// oder eine gekrümmte Fläche (Zylinder, Kegel). Die Stelle auf der gekrümmten Fläche ist ohne
/// Bezugsobjekt die Mitte des Parameterbereichs (wie Fusion), sonst der Flächenpunkt, der dem
/// Bezugspunkt am nächsten liegt.
#[derive(Clone, Debug, PartialEq)]
pub enum PerpBase {
    Flat(PlaneBase),
    Curved(FaceRef),
}

/// Pfad einer Ebene entlang Pfad: eine zusammenhängende Kette aus Körperkanten und
/// Skizzenkurven (Laufrichtung = Richtung der ersten Kante) oder eine Achse (ohne Länge).
#[derive(Clone, Debug, PartialEq)]
pub enum PathRef {
    Edges(Vec<AxisEdgeRef>),
    Axis(AxisRef),
}

/// Lage auf dem Pfad: Anteil der Länge (`value` 0…1), Abstand vom Anfang in mm oder der
/// Pfadpunkt, der dem Objekt am nächsten liegt (`value` = vorzeichenbehafteter Versatz entlang
/// der Laufrichtung, mm).
#[derive(Clone, Debug, PartialEq)]
pub enum PathExtent {
    Proportional,
    Absolute,
    ToObject(PointRef),
}

/// Feature „Ebene“ (Konstruktionsebene).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneFeature {
    pub def: PlaneDef,
    /// Zusätzlicher Versatz entlang der Normalen der fertigen Ebene (für alle Methoden), mm.
    pub offset: f64,
    /// Größe der Ebenenanzeige.
    pub size: PlaneSize,
}

/// Größe der angezeigten Konstruktionsebene.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlaneSize {
    /// Wie vorgegeben (passend zum Modell).
    #[default]
    Standard,
    /// Vergrößert.
    Extended,
}

/// Methode einer Konstruktionsebene, ohne ihre Bezüge und Werte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneMethod {
    Offset,
    Angle,
    Mid,
    ThreePoints,
    Tangent,
    Perpendicular,
    TwoEdges,
    AlongPath,
}

impl PlaneMethod {
    /// Gibt es das Feld „Versatz“? Alle Methoden außer Mittelfläche und Lotrechter Ebene;
    /// entlang Pfad nur bei „Auf Objekt“ (`to_object`, Spec 5.3). Eine Regel für das Fenster
    /// und die Formelfelder.
    pub fn offset_offered(self, to_object: bool) -> bool {
        match self {
            PlaneMethod::Mid | PlaneMethod::Perpendicular => false,
            PlaneMethod::AlongPath => to_object,
            _ => true,
        }
    }
}

impl PlaneDef {
    /// Die Methode der Ebene.
    pub fn method(&self) -> PlaneMethod {
        match self {
            PlaneDef::Offset { .. } => PlaneMethod::Offset,
            PlaneDef::Angle { .. } => PlaneMethod::Angle,
            PlaneDef::Mid { .. } => PlaneMethod::Mid,
            PlaneDef::ThreePoints(_) => PlaneMethod::ThreePoints,
            PlaneDef::Tangent { .. } => PlaneMethod::Tangent,
            PlaneDef::Perpendicular { .. } => PlaneMethod::Perpendicular,
            PlaneDef::TwoEdges { .. } => PlaneMethod::TwoEdges,
            PlaneDef::AlongPath { .. } => PlaneMethod::AlongPath,
        }
    }

    /// Hat diese Ebene das Feld „Versatz“ ([`PlaneMethod::offset_offered`])?
    pub fn offset_offered(&self) -> bool {
        let to_object = matches!(
            self,
            PlaneDef::AlongPath {
                extent: PathExtent::ToObject(_),
                ..
            }
        );
        self.method().offset_offered(to_object)
    }
}

impl PlaneFeature {
    /// Ebene mit Versatz 0 und Standardgröße.
    pub fn new(def: PlaneDef) -> PlaneFeature {
        PlaneFeature {
            def,
            offset: 0.0,
            size: PlaneSize::Standard,
        }
    }
}

impl PlaneBase {
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            PlaneBase::Standard(_) => {}
            PlaneBase::Face(r) => out.push(FeatureId(r.origin)),
            PlaneBase::Plane(id) | PlaneBase::Ucs(id, _) => out.push(*id),
        }
    }

    pub(crate) fn reads_bodies(&self) -> bool {
        matches!(self, PlaneBase::Face(_))
    }
}

pub(crate) fn edge_dependencies(e: &EdgeRef, out: &mut Vec<FeatureId>) {
    out.push(FeatureId(e.a.origin));
    out.push(FeatureId(e.b.origin));
}

pub(crate) fn axis_dependencies(axis: &AxisRef, out: &mut Vec<FeatureId>) {
    match axis {
        AxisRef::Standard(_) => {}
        AxisRef::Edge(e) => edge_dependencies(e, out),
        AxisRef::SketchLine { sketch, .. } => out.push(*sketch),
        AxisRef::Construction(id) | AxisRef::Ucs(id, _) => out.push(*id),
    }
}

impl PointRef {
    pub(crate) fn dependencies(&self, out: &mut Vec<FeatureId>) {
        match self {
            PointRef::Origin => {}
            PointRef::EdgeEnd { edge, .. } => edge_dependencies(edge, out),
            PointRef::SketchPoint { sketch, .. } => out.push(*sketch),
            PointRef::Construction(id) | PointRef::Ucs(id) => out.push(*id),
        }
    }
}

/// Features, auf die ein Pfad samt „Auf Objekt“-Punkt verweist (Ebene und Punkt entlang Pfad).
pub(crate) fn path_dependencies(path: &PathRef, extent: &PathExtent, out: &mut Vec<FeatureId>) {
    match path {
        PathRef::Edges(edges) => {
            for e in edges {
                match e {
                    AxisEdgeRef::Body(e) => edge_dependencies(e, out),
                    AxisEdgeRef::Sketch { sketch, .. } => out.push(*sketch),
                }
            }
        }
        PathRef::Axis(a) => axis_dependencies(a, out),
    }
    if let PathExtent::ToObject(p) = extent {
        p.dependencies(out);
    }
}

/// Liest ein Pfad samt „Auf Objekt“-Punkt Kanten der sichtbaren Körper?
pub(crate) fn path_reads_bodies(path: &PathRef, extent: &PathExtent) -> bool {
    let path = match path {
        PathRef::Edges(edges) => edges.iter().any(|e| matches!(e, AxisEdgeRef::Body(_))),
        PathRef::Axis(a) => matches!(a, AxisRef::Edge(_)),
    };
    path || matches!(extent, PathExtent::ToObject(PointRef::EdgeEnd { .. }))
}

impl PlaneFeature {
    /// Features, auf die die Ebene verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut d = Vec::new();
        match &self.def {
            PlaneDef::Offset { base, to, .. } => {
                base.dependencies(&mut d);
                if let Some(p) = to {
                    p.dependencies(&mut d);
                }
            }
            PlaneDef::Angle { axis, .. } => axis_dependencies(axis, &mut d),
            PlaneDef::Mid { a, b } => {
                a.dependencies(&mut d);
                b.dependencies(&mut d);
            }
            PlaneDef::ThreePoints(points) => {
                for p in points {
                    p.dependencies(&mut d);
                }
            }
            PlaneDef::Tangent { face, base, .. } => {
                d.push(FeatureId(face.origin));
                base.dependencies(&mut d);
            }
            PlaneDef::Perpendicular {
                base, reference, ..
            } => {
                match base {
                    PerpBase::Flat(b) => b.dependencies(&mut d),
                    PerpBase::Curved(face) => d.push(FeatureId(face.origin)),
                }
                if let Some(p) = reference {
                    p.dependencies(&mut d);
                }
            }
            PlaneDef::TwoEdges { a, b } => {
                axis_dependencies(a, &mut d);
                axis_dependencies(b, &mut d);
            }
            PlaneDef::AlongPath { path, extent, .. } => path_dependencies(path, extent, &mut d),
        }
        d
    }

    /// Liest die Ebene Flächen oder Kanten der sichtbaren Körper? Dann hängt ihr Ergebnis von
    /// allen sichtbaren Körpern ab (eine Fläche kann nach einer Booleschen Operation in einem
    /// anderen Körper liegen).
    pub(crate) fn reads_bodies(&self) -> bool {
        match &self.def {
            PlaneDef::Offset { base, to, .. } => {
                base.reads_bodies()
                    || to
                        .as_ref()
                        .is_some_and(|p| matches!(p, PointRef::EdgeEnd { .. }))
            }
            PlaneDef::Angle { axis, .. } => matches!(axis, AxisRef::Edge(_)),
            PlaneDef::Mid { a, b } => a.reads_bodies() || b.reads_bodies(),
            PlaneDef::ThreePoints(points) => {
                points.iter().any(|p| matches!(p, PointRef::EdgeEnd { .. }))
            }
            PlaneDef::Tangent { .. } => true,
            PlaneDef::Perpendicular {
                base, reference, ..
            } => {
                let base = match base {
                    PerpBase::Flat(b) => b.reads_bodies(),
                    PerpBase::Curved(_) => true,
                };
                base || reference
                    .as_ref()
                    .is_some_and(|p| matches!(p, PointRef::EdgeEnd { .. }))
            }
            PlaneDef::TwoEdges { a, b } => {
                matches!(a, AxisRef::Edge(_)) || matches!(b, AxisRef::Edge(_))
            }
            PlaneDef::AlongPath { path, extent, .. } => path_reads_bodies(path, extent),
        }
    }

    /// Alle Zahlen (für die Bereichsprüfung).
    pub(crate) fn numbers(&self) -> Vec<f64> {
        let mut v = match &self.def {
            PlaneDef::Offset { distance, .. } => vec![*distance],
            PlaneDef::Angle { angle, .. } | PlaneDef::Tangent { angle, .. } => vec![*angle],
            PlaneDef::Perpendicular { distance, .. } => vec![*distance],
            PlaneDef::AlongPath { value, .. } => vec![*value],
            PlaneDef::Mid { .. } | PlaneDef::ThreePoints(_) | PlaneDef::TwoEdges { .. } => {
                Vec::new()
            }
        };
        v.push(self.offset);
        v
    }
}

impl Document {
    /// Koordinatensystem der Konstruktionsebene `id`; nur bei Status `Ok`, sonst (und für
    /// andere Features) `None`.
    pub fn plane_frame(&self, id: FeatureId) -> Option<Frame> {
        let f = self.feature(id)?;
        if f.status != crate::model::FeatureStatus::Ok {
            return None;
        }
        f.result.as_ref()?.plane
    }
}

/// Löst den Bezug einer Ebene auf: Grundebene, ebene Fläche eines der `solids` (Normale nach
/// außen), die berechnete Ebene eines früheren Features oder eine Kinderebene eines
/// Benutzerkoordinatensystems.
pub fn resolve_plane_base(
    doc: &Document,
    base: &PlaneBase,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    match base {
        PlaneBase::Standard(p) => Ok(p.frame()),
        PlaneBase::Face(r) => {
            let found = resolve_face(solids, r, tol)?;
            plane_of_face(solids[found.body], found.face)
                .ok_or_else(|| FeatureError::InvalidInput(tr!("feature-plane-face-not-flat")))
        }
        PlaneBase::Plane(id) => doc.plane_frame(*id).ok_or_else(|| {
            let name = doc
                .feature(*id)
                .map_or_else(String::new, |f| f.name.clone());
            FeatureError::InvalidInput(tr!("feature-plane-not-plane", name = name))
        }),
        PlaneBase::Ucs(id, p) => Ok(child_plane(&require_ucs_frame(doc, *id)?, *p)),
    }
}

/// Berechnet das Koordinatensystem der Ebene aus den sichtbaren Körpern `solids` (rein; die App
/// nutzt es auch für die Vorschau ihres Fensters, ohne das Dokument zu ändern).
pub fn compute_plane(
    doc: &Document,
    pf: &PlaneFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    let f = compute_plane_def(doc, pf, solids, tol)?;
    Ok(Frame {
        origin: f.origin + f.z * pf.offset,
        ..f
    })
}

/// Ebene nach der Methode, vor dem zusätzlichen Versatz `offset`.
fn compute_plane_def(
    doc: &Document,
    pf: &PlaneFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    match &pf.def {
        PlaneDef::Offset { base, distance, to } => {
            let f = resolve_plane_base(doc, base, solids, tol)?;
            let along = match to {
                Some(p) => (resolve_point(doc, p, solids, tol)? - f.origin).dot(f.z),
                None => *distance,
            };
            Ok(Frame {
                origin: f.origin + f.z * along,
                ..f
            })
        }
        PlaneDef::Angle { axis, angle } => {
            let (origin, dir, reference) = resolve_axis(doc, axis, solids, tol)?;
            Ok(angle_frame(origin, dir, reference, *angle))
        }
        PlaneDef::Mid { a, b } => {
            let fa = resolve_plane_base(doc, a, solids, tol)?;
            let fb = resolve_plane_base(doc, b, solids, tol)?;
            mid_frame(&fa, &fb, tol)
        }
        PlaneDef::ThreePoints(points) => {
            let mut p = [DVec3::ZERO; 3];
            for (slot, r) in p.iter_mut().zip(points) {
                *slot = resolve_point(doc, r, solids, tol)?;
            }
            three_point_frame(p, tol)
        }
        PlaneDef::Tangent { face, base, angle } => {
            let reference = resolve_plane_base(doc, base, solids, tol)?;
            let found = resolve_face(solids, face, tol)?;
            let surface = &solids[found.body].faces[found.face].surface;
            tangent_frame(surface, reference.z, *angle, tol)
        }
        PlaneDef::Perpendicular {
            base,
            direction,
            distance,
            reference,
        } => {
            let at = match reference {
                Some(p) => Some(resolve_point(doc, p, solids, tol)?),
                None => None,
            };
            match base {
                PerpBase::Flat(b) => {
                    let (start, u, v, n) = perp_flat_base(doc, b, solids, tol)?;
                    let dir = match direction {
                        UvDirection::U => u,
                        UvDirection::V => v,
                    };
                    let along = at.map_or(*distance, |p| (p - start).dot(dir));
                    Ok(Frame {
                        origin: start + dir * along,
                        x: n,
                        y: dir.cross(n),
                        z: dir,
                    })
                }
                PerpBase::Curved(face) => {
                    let found = resolve_face(solids, face, tol)?;
                    perp_curved_frame(solids[found.body], found.face, *direction, *distance, at)
                }
            }
        }
        PlaneDef::TwoEdges { a, b } => two_edges_frame(doc, a, b, solids, tol),
        PlaneDef::AlongPath {
            path,
            extent,
            value,
            ..
        } => along_path_frame(doc, path, extent, *value, solids, tol),
    }
}

/// Drehachse einer Tangentialebene als Punkt und Einheitsrichtung: die Achse der berührten
/// Fläche (Zylinder, Kegel, Kugel), um die [`tangent_frame`] den Winkel dreht. Für andere
/// Ebenen oder eine nicht auflösbare Fläche `None`. Die App setzt daran den Drehgriff (wie
/// Fusion).
pub fn tangent_axis(def: &PlaneDef, solids: &[&Solid], tol: &Tolerance) -> Option<(DVec3, DVec3)> {
    let PlaneDef::Tangent { face, .. } = def else {
        return None;
    };
    let found = resolve_face(solids, face, tol).ok()?;
    match &solids[found.body].faces[found.face].surface {
        Surface::Sphere { frame, .. } => Some((frame.origin, frame.z)),
        s => s.axis_frame().map(|frame| (frame.origin, frame.z)),
    }
}

/// Achse als Punkt, Einheitsrichtung und Normale der Bezugsebene durch die Achse (Kante: erste
/// angrenzende ebene Fläche, X/Y: XY, Z: XZ, Skizzenlinie: Skizzenebene).
pub(crate) fn resolve_axis(
    doc: &Document,
    axis: &AxisRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(DVec3, DVec3, DVec3), FeatureError> {
    match axis {
        AxisRef::Standard(a) => Ok(match a {
            StdAxis::X => (DVec3::ZERO, DVec3::X, StandardPlane::XY.frame().z),
            StdAxis::Y => (DVec3::ZERO, DVec3::Y, StandardPlane::XY.frame().z),
            StdAxis::Z => (DVec3::ZERO, DVec3::Z, StandardPlane::XZ.frame().z),
        }),
        AxisRef::Edge(e) => {
            let found = resolve_edge(solids, e, tol)?;
            let solid = solids[found.body];
            let edge = &solid.edges[found.edge];
            if !matches!(edge.curve, Curve::Line { .. }) {
                return Err(FeatureError::InvalidInput(tr!("feature-plane-not-line")));
            }
            let (p0, p1) = (
                solid.vertices[edge.start].point,
                solid.vertices[edge.end].point,
            );
            let dir = (p1 - p0).normalize_or_zero();
            if dir == DVec3::ZERO {
                return Err(FeatureError::InvalidInput(tr!("feature-plane-not-line")));
            }
            let reference = [&e.a, &e.b]
                .into_iter()
                .filter_map(|r| first_face(solid, found.edge, r))
                .find_map(|f| plane_of_face(solid, f))
                .ok_or_else(|| FeatureError::InvalidInput(tr!("feature-plane-no-reference")))?;
            Ok((p0, dir, reference.z))
        }
        AxisRef::SketchLine { sketch, curve } => {
            let sk = computed_sketch(doc, *sketch)?;
            let Some(CurveKind::Line { a, b }) = sk.curve(*curve).map(|c| c.kind.clone()) else {
                return Err(FeatureError::InvalidInput(tr!("feature-plane-not-line")));
            };
            let frame = *sk.frame();
            let at = |p: PointId| -> Result<DVec3, FeatureError> {
                let xy = sk
                    .point_xy(p)
                    .map_err(|_| FeatureError::InvalidInput(tr!("feature-plane-not-line")))?;
                Ok(frame.point(xy.x, xy.y, 0.0))
            };
            let (p0, p1) = (at(a)?, at(b)?);
            let dir = (p1 - p0).normalize_or_zero();
            if dir == DVec3::ZERO {
                return Err(FeatureError::InvalidInput(tr!("feature-plane-not-line")));
            }
            Ok((p0, dir, frame.z))
        }
        AxisRef::Construction(id) => {
            let line = doc.axis_line(*id).ok_or_else(|| {
                let name = doc
                    .feature(*id)
                    .map_or_else(String::new, |f| f.name.clone());
                FeatureError::InvalidInput(tr!("feature-axis-not-axis", name = name))
            })?;
            // Bezugsnormale: die z-Achse ohne den Anteil längs der Achse; liegt die Achse (fast)
            // auf z, stattdessen die Normale von XZ.
            let seed = if line.dir.dot(DVec3::Z).abs() > 1.0 - 1e-6 {
                StandardPlane::XZ.frame().z
            } else {
                DVec3::Z
            };
            let reference = (seed - line.dir * seed.dot(line.dir)).normalize();
            Ok((line.point, line.dir, reference))
        }
        // Wie die Ursprungsachsen (X, Y: XY; Z: XZ), im System des BKS.
        AxisRef::Ucs(id, a) => {
            let f = require_ucs_frame(doc, *id)?;
            let base = match a {
                StdAxis::X | StdAxis::Y => StandardPlane::XY,
                StdAxis::Z => StandardPlane::XZ,
            };
            Ok((f.origin, child_axis(&f, *a), child_plane(&f, base).z))
        }
    }
}

/// Skizzennormale, die Autodesk Fusion für die Grundebene hat (an der API gemessen,
/// n = xDirection × yDirection). Unser Rahmen der XZ-Ebene hat z = −Y, Fusions Normale ist +Y; die
/// Rahmen selbst bleiben (alte Dateien), nur der Drehsinn der Drehung nutzt diese Normale.
fn fusion_standard_normal(p: StandardPlane) -> DVec3 {
    fusion_child_normal(&Frame::WORLD, p)
}

/// Dieselbe Regel für die Kinderebene `p` des Systems `ucs`: XZ hat +Y des Systems.
fn fusion_child_normal(ucs: &Frame, p: StandardPlane) -> DVec3 {
    match p {
        StandardPlane::XY => ucs.z,
        StandardPlane::XZ => ucs.y,
        StandardPlane::YZ => ucs.x,
    }
}

/// Die Skizzennormale wie in Fusion für die Ebene `base` (siehe [`fusion_standard_normal`]):
/// Grundebene nach Messung, ebene Körperfläche und Konstruktionsebene nach ihrer Definition.
pub fn fusion_normal(
    doc: &Document,
    base: &PlaneBase,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    match base {
        PlaneBase::Standard(p) => Ok(fusion_standard_normal(*p)),
        PlaneBase::Face(_) => Ok(resolve_plane_base(doc, base, solids, tol)?.z),
        PlaneBase::Plane(id) => {
            // Fehler (Ebene nicht berechnet) wie überall über die Rahmenauflösung melden.
            resolve_plane_base(doc, base, solids, tol)?;
            match doc.feature(*id).map(|f| &f.kind) {
                Some(FeatureKind::Plane(pf)) => fusion_def_normal(doc, pf, solids, tol),
                _ => Ok(resolve_plane_base(doc, base, solids, tol)?.z),
            }
        }
        PlaneBase::Ucs(id, p) => Ok(fusion_child_normal(&require_ucs_frame(doc, *id)?, *p)),
    }
}

/// Die Fusion-Normale der Ebene, die `pf` definiert.
fn fusion_def_normal(
    doc: &Document,
    pf: &PlaneFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    match &pf.def {
        PlaneDef::Offset { base, .. } => fusion_normal(doc, base, solids, tol),
        PlaneDef::Angle { axis, angle } => {
            let (origin, dir, frame_reference) = resolve_axis(doc, axis, solids, tol)?;
            let reference = match axis {
                AxisRef::Standard(StdAxis::X | StdAxis::Y) => {
                    fusion_standard_normal(StandardPlane::XY)
                }
                AxisRef::Standard(StdAxis::Z) => fusion_standard_normal(StandardPlane::XZ),
                AxisRef::Ucs(id, StdAxis::Z) => {
                    fusion_child_normal(&require_ucs_frame(doc, *id)?, StandardPlane::XZ)
                }
                // Kante: Bezug ist die Außennormale der angrenzenden ebenen Fläche, in Fusion wie bei uns.
                // X und Y eines BKS: seine XY-Ebene, deren Normale in Fusion wie bei uns ist.
                AxisRef::Edge(_)
                | AxisRef::Construction(_)
                | AxisRef::Ucs(_, StdAxis::X | StdAxis::Y) => frame_reference,
                AxisRef::SketchLine { sketch, .. } => {
                    sketch_fusion_normal(doc, *sketch, solids, tol)?
                }
            };
            Ok(angle_frame(origin, dir, reference, *angle).z)
        }
        PlaneDef::Mid { a, b } => {
            let fa = resolve_plane_base(doc, a, solids, tol)?;
            let fb = resolve_plane_base(doc, b, solids, tol)?;
            let mid = mid_frame(&fa, &fb, tol)?;
            let na = fusion_normal(doc, a, solids, tol)?;
            // Parallel liefert `mid_frame` den Rahmen von `a` unverändert (gleiches z).
            if mid.z == fa.z {
                Ok(na)
            } else {
                let nb = fusion_normal(doc, b, solids, tol)?;
                Ok((na - nb).normalize())
            }
        }
        // Die neuen Methoden (TP 7) bauen ihren Rahmen schon wie Fusion.
        PlaneDef::ThreePoints(_)
        | PlaneDef::Tangent { .. }
        | PlaneDef::Perpendicular { .. }
        | PlaneDef::TwoEdges { .. }
        | PlaneDef::AlongPath { .. } => Ok(compute_plane(doc, pf, solids, tol)?.z),
    }
}

/// Die Fusion-Normale der Ebene der Skizze `sketch`: Grundebene und Konstruktionsebene nach ihrer
/// Messung, bei einer Skizze auf einer Körperfläche die Außennormale der Fläche.
pub(crate) fn sketch_fusion_normal(
    doc: &Document,
    sketch: FeatureId,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    let sk = computed_sketch(doc, sketch)?;
    match doc.feature(sketch).map(|f| &f.kind) {
        Some(FeatureKind::Sketch(sf)) => match &sf.plane {
            SketchPlane::Standard(p) => Ok(fusion_standard_normal(*p)),
            SketchPlane::OnFace(_) => Ok(sk.frame().z),
            SketchPlane::OnPlane(id) => fusion_normal(doc, &PlaneBase::Plane(*id), solids, tol),
            SketchPlane::OnUcs(id, p) => fusion_normal(doc, &PlaneBase::Ucs(*id, *p), solids, tol),
        },
        _ => Ok(sk.frame().z),
    }
}

/// Drehnormale der Skizze `sketch` für die Drehung: immer ±z des Skizzenrahmens `frame`, nie ein
/// Vektor, der nicht senkrecht auf der Skizzenebene steht. Das Vorzeichen folgt der
/// Fusion-Normalen ([`sketch_fusion_normal`]). Liegt diese (fast) in der Skizzenebene, weil
/// `mid_frame` bei sich schneidenden Mittelebenen mit XZ die andere Winkelhalbierende als Fusion
/// wählt, gibt `normalize(n_a + n_b)` der Fusion-Normalen beider Basisebenen das Vorzeichen; ist
/// auch das (fast) senkrecht zu `frame.z`, gilt `frame.z`.
pub fn sketch_turn_normal(
    doc: &Document,
    sketch: FeatureId,
    frame: &Frame,
    solids: &[&Solid],
    tol: &Tolerance,
) -> DVec3 {
    // Ein Fehler hier ist harmlos: Dann ist die Skizze selbst fehlerhaft, es gilt der Rahmen.
    let fusion = sketch_fusion_normal(doc, sketch, solids, tol).ok();
    let plane = match doc.feature(sketch).map(|f| &f.kind) {
        Some(FeatureKind::Sketch(sf)) => match &sf.plane {
            SketchPlane::OnPlane(id) => Some(*id),
            _ => None,
        },
        _ => None,
    };
    turn_normal(doc, frame, fusion, plane, solids, tol)
}

/// Wie [`sketch_turn_normal`], für die Ebene `base` mit dem Rahmen `frame`.
pub(crate) fn base_turn_normal(
    doc: &Document,
    base: &PlaneBase,
    frame: &Frame,
    solids: &[&Solid],
    tol: &Tolerance,
) -> DVec3 {
    let fusion = fusion_normal(doc, base, solids, tol).ok();
    let plane = match base {
        PlaneBase::Plane(id) => Some(*id),
        _ => None,
    };
    turn_normal(doc, frame, fusion, plane, solids, tol)
}

/// ±z von `frame`: Vorzeichen nach `fusion`, sonst nach der Mittelebene `plane`, sonst +z.
fn turn_normal(
    doc: &Document,
    frame: &Frame,
    fusion: Option<DVec3>,
    plane: Option<FeatureId>,
    solids: &[&Solid],
    tol: &Tolerance,
) -> DVec3 {
    const EPS: f64 = 1e-6;
    let sign_of = |n: DVec3| {
        let d = frame.z.dot(n.normalize_or_zero());
        (d.abs() > EPS).then(|| frame.z * d.signum())
    };
    fusion
        .and_then(sign_of)
        .or_else(|| {
            plane
                .and_then(|id| mid_sum_normal(doc, id, solids, tol))
                .and_then(sign_of)
        })
        .unwrap_or(frame.z)
}

/// `normalize(n_a + n_b)` der Fusion-Normalen der Basisebenen, wenn die Ebene `id` (auch über
/// Versatzebenen) eine Mittelebene ist.
fn mid_sum_normal(
    doc: &Document,
    id: FeatureId,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Option<DVec3> {
    let Some(FeatureKind::Plane(pf)) = doc.feature(id).map(|f| &f.kind) else {
        return None;
    };
    match &pf.def {
        PlaneDef::Mid { a, b } => {
            let na = fusion_normal(doc, a, solids, tol).ok()?;
            let nb = fusion_normal(doc, b, solids, tol).ok()?;
            Some((na + nb).normalize_or_zero())
        }
        PlaneDef::Offset {
            base: PlaneBase::Plane(inner),
            ..
        } => mid_sum_normal(doc, *inner, solids, tol),
        _ => None,
    }
}

/// Berechnete Skizze des Features `id` (Fehler, wenn es keine Skizze ist).
pub(crate) fn computed_sketch(
    doc: &Document,
    id: FeatureId,
) -> Result<&planora_sketch::Sketch, FeatureError> {
    doc.sketch_of(id).ok_or_else(|| {
        let name = doc.feature(id).map_or_else(String::new, |f| f.name.clone());
        FeatureError::InvalidInput(tr!("feature-not-sketch", name = name))
    })
}

/// Lage eines Punktes in Weltkoordinaten.
pub(crate) fn resolve_point(
    doc: &Document,
    r: &PointRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    match r {
        PointRef::Origin => Ok(DVec3::ZERO),
        PointRef::EdgeEnd { edge, end } => {
            let found = resolve_edge(solids, edge, tol)?;
            let solid = solids[found.body];
            let e = &solid.edges[found.edge];
            Ok(solid.vertices[if *end { e.end } else { e.start }].point)
        }
        PointRef::SketchPoint { sketch, point } => {
            let sk = computed_sketch(doc, *sketch)?;
            // Voller Raumpunkt der Skizze: bei einem 3D-Punkt mit seiner Höhe, sonst z = 0.
            let p = sk
                .point_xyz(*point)
                .map_err(|_| FeatureError::InvalidInput(tr!("feature-plane-point-missing")))?;
            Ok(sk.frame().point(p.x, p.y, p.z))
        }
        PointRef::Construction(id) => doc.point_pos(*id).ok_or_else(|| {
            let name = doc
                .feature(*id)
                .map_or_else(String::new, |f| f.name.clone());
            FeatureError::InvalidInput(tr!("feature-point-not-point", name = name))
        }),
        PointRef::Ucs(id) => Ok(require_ucs_frame(doc, *id)?.origin),
    }
}

/// Ebene durch die Achse (`origin`, Einheitsrichtung `dir`): Normale `reference` um `dir` um
/// `angle_deg` gedreht; x-Achse entlang der Achse.
fn angle_frame(origin: DVec3, dir: DVec3, reference: DVec3, angle_deg: f64) -> Frame {
    // Die Bezugsnormale steht senkrecht zur Achse (die Achse liegt in der Bezugsebene); gegen
    // Rundung trotzdem senkrecht gestellt.
    let n0 = (reference - dir * reference.dot(dir)).normalize();
    let z = DQuat::from_axis_angle(dir, angle_deg.to_radians()) * n0;
    Frame {
        origin,
        x: dir,
        y: z.cross(dir),
        z,
    }
}

/// Weiter als so weit (mm, 1 km) von beiden Ebenen weg zählt die Schnittgerade fast paralleler
/// Ebenen (Winkel unter [`MID_FAR_SIN`]) nicht: Das Paar gilt als parallel, sonst landete der
/// Ursprung der Mittelebene fern jedes Modells.
const MID_FAR_MM: f64 = 1e6;

/// Sinus des Winkels, unter dem zwei Ebenen mit ferner Schnittgerade als parallel gelten.
const MID_FAR_SIN: f64 = 1e-6;

/// Mittelebene zweier Ebenen: parallel (auch fast parallel, deren Schnittgerade weiter als
/// [`MID_FAR_MM`] von beiden Ursprüngen läge) ⇒ in der Mitte mit der Lage von `a`; sonst die
/// Winkelhalbierende durch die Schnittgerade (gleicher vorzeichenbehafteter Abstand zu beiden,
/// Normale zur Seite von `a`); deckungsgleich ⇒ Fehler.
fn mid_frame(a: &Frame, b: &Frame, tol: &Tolerance) -> Result<Frame, FeatureError> {
    let parallel = || {
        let dist = (b.origin - a.origin).dot(a.z);
        if dist.abs() <= tol.linear {
            return Err(FeatureError::InvalidInput(tr!("feature-plane-same")));
        }
        Ok(Frame {
            origin: a.origin + a.z * (dist / 2.0),
            ..*a
        })
    };
    let d = a.z.cross(b.z);
    if d.length() < tol.angular.max(1e-9) {
        return parallel();
    }
    // Punkt der Schnittgeraden (nächster zum Weltursprung).
    let (c1, c2) = (a.z.dot(a.origin), b.z.dot(b.origin));
    let p = (b.z.cross(d) * c1 + d.cross(a.z) * c2) / d.dot(d);
    let x = d.normalize();
    // Abstand der Schnittgeraden (nicht nur des Punkts) zu den Ursprüngen.
    let off = |o: DVec3| {
        let r = o - p;
        (r - x * r.dot(x)).length()
    };
    if d.length() < MID_FAR_SIN && off(a.origin) > MID_FAR_MM && off(b.origin) > MID_FAR_MM {
        return parallel();
    }
    let z = (a.z - b.z).normalize();
    Ok(Frame {
        origin: p,
        x,
        y: z.cross(x),
        z,
    })
}

/// Ebene durch drei Punkte; kollinear ⇒ Fehler: Der Abstand des dritten Punkts zur Geraden
/// durch die beiden am weitesten entfernten ist höchstens `tol.linear` (unabhängig von der Länge
/// der Strecke). Ursprung `p[0]`, x-Achse zu `p[1]`.
fn three_point_frame(p: [DVec3; 3], tol: &Tolerance) -> Result<Frame, FeatureError> {
    let collinear = || FeatureError::InvalidInput(tr!("feature-plane-collinear"));
    let (i, j, k) = [(0, 1, 2), (1, 2, 0), (0, 2, 1)]
        .into_iter()
        .max_by(|x, y| {
            let len = |(i, j, _): (usize, usize, usize)| (p[j] - p[i]).length_squared();
            len(*x).total_cmp(&len(*y))
        })
        .unwrap_or((0, 1, 2));
    let base = p[j] - p[i];
    if base.length() <= tol.linear
        || (p[k] - p[i]).cross(base).length() / base.length() <= tol.linear
    {
        return Err(collinear());
    }
    let (u, v) = (p[1] - p[0], p[2] - p[0]);
    let n = u.cross(v);
    if u.length() <= tol.linear || n.length() == 0.0 {
        return Err(collinear());
    }
    let x = u.normalize();
    let z = n.normalize();
    Ok(Frame {
        origin: p[0],
        x,
        y: z.cross(x),
        z,
    })
}

/// Winkel `u`, der von `u0` aus um die Bogenlänge `length` auf der Ellipse mit den Halbachsen
/// `rho` und `ratio·rho` weiter liegt; ganze Umläufe zählen nicht.
fn arc_angle(u0: f64, length: f64, rho: f64, ratio: f64) -> f64 {
    const PANELS: usize = 4000;
    let speed = |u: f64| u.sin().hypot(ratio * u.cos());
    // Bogenlänge (große Halbachse 1) von `u` bis `u + h` nach Simpson.
    let arc = |u: f64, h: f64| h * (speed(u) + 4.0 * speed(u + 0.5 * h) + speed(u + h)) / 6.0;
    let step = std::f64::consts::TAU / PANELS as f64;
    let whole: f64 = (0..PANELS).map(|i| arc(i as f64 * step, step)).sum();
    let mut rest = (length / rho).rem_euclid(whole);
    let mut u = u0;
    for _ in 0..PANELS {
        let part = arc(u, step);
        if part > rest {
            break;
        }
        rest -= part;
        u += step;
    }
    let (mut lo, mut hi) = (0.0, step);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if arc(u, mid) < rest {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    u + 0.5 * (lo + hi)
}

/// Tangentialebene an Zylinder, Kegel oder Kugel: Die Richtung `base_normal` (bei Zylinder und
/// Kegel senkrecht zur Achse gestellt) wird um `angle_deg` um die Achse der Fläche gedreht; wo
/// sie die Fläche trifft, berührt die Ebene. Normale = Flächennormale dort; x-Achse entlang der
/// Achse (Kugel: beliebig senkrecht).
fn tangent_frame(
    surface: &Surface,
    base_normal: DVec3,
    angle_deg: f64,
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    let rotate =
        |frame: &Frame, v: DVec3| DQuat::from_axis_angle(frame.z, angle_deg.to_radians()) * v;
    let radial_of = |frame: &Frame| -> Result<DVec3, FeatureError> {
        let flat = base_normal - frame.z * base_normal.dot(frame.z);
        if flat.length() <= tol.angular.max(1e-9) {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-plane-tangent-base"
            )));
        }
        Ok(rotate(frame, flat.normalize()))
    };
    let along = |z: DVec3, axis: DVec3| {
        let x = (axis - z * axis.dot(z)).normalize_or_zero();
        if x == DVec3::ZERO {
            z.any_orthonormal_vector()
        } else {
            x
        }
    };
    let (origin, z, x) = match surface {
        Surface::Cylinder { frame, radius } => {
            let r = radial_of(frame)?;
            (frame.origin + r * *radius, r, frame.z)
        }
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            let r = radial_of(frame)?;
            let n = (r - frame.z * *slope).normalize();
            (frame.origin + r * *radius, n, along(n, frame.z))
        }
        // Elliptisch: `r` ist wie bei den runden Flächen die Richtung der Normalen quer zur Achse;
        // der Berührpunkt liegt dort, wo die Ellipse diese Normale hat.
        s if s.is_elliptic() => {
            let frame = s.frame();
            let r = radial_of(frame)?;
            let ratio = s.axis_ratio();
            let u = (ratio * r.dot(frame.y)).atan2(r.dot(frame.x));
            let n = s.normal(u, 0.0);
            (s.point(u, 0.0), n, along(n, frame.z))
        }
        Surface::Sphere { frame, radius } => {
            let n = rotate(frame, base_normal.normalize());
            (frame.origin + n * *radius, n, along(n, frame.z))
        }
        _ => {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-plane-tangent-kind"
            )));
        }
    };
    Ok(Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    })
}

/// Fusions Vorgaberahmen einer Ebene durch `origin` mit der Normalen `n` (`Plane.create`,
/// gemessen an fünf Normalen im Fusion-Abgleich 6.1): U = Y × n, wenn n fast auf Z liegt
/// (|n.x| und |n.y| unter 1/64), sonst Z × n; V = n × U.
fn fusion_default_frame(origin: DVec3, n: DVec3) -> Frame {
    const NEAR_Z: f64 = 1.0 / 64.0;
    let seed = if n.x.abs() < NEAR_Z && n.y.abs() < NEAR_Z {
        DVec3::Y
    } else {
        DVec3::Z
    };
    let x = seed.cross(n).normalize();
    Frame {
        origin,
        x,
        y: n.cross(x),
        z: n,
    }
}

/// Ebene Basis der lotrechten Ebene: Ausgangspunkt (Flächenmitte, bei Grund- und
/// Konstruktionsebenen der Ursprung), Fusions U und V und die Fusion-Normale.
fn perp_flat_base(
    doc: &Document,
    base: &PlaneBase,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(DVec3, DVec3, DVec3, DVec3), FeatureError> {
    let f = resolve_plane_base(doc, base, solids, tol)?;
    match base {
        // Fusion: XY U = X, V = Y; YZ U = Y, V = Z; XZ U = Z, V = X (unser Rahmen vertauscht).
        // Kinderebenen eines BKS ebenso, in dessen System.
        PlaneBase::Standard(p) | PlaneBase::Ucs(_, p) => {
            let (u, v) = match p {
                StandardPlane::XZ => (f.y, f.x),
                _ => (f.x, f.y),
            };
            Ok((f.origin, u, v, fusion_normal(doc, base, solids, tol)?))
        }
        PlaneBase::Face(r) => {
            // Flächenmitte: Mitte des Hüllquaders des Flächennetzes, in die Ebene gelegt (wie das
            // Rechteck der Ebene, `plane_rect`).
            let found = resolve_face(solids, r, tol)?;
            let center = crate::plane_rect::solid_face_points(solids[found.body], found.face)
                .and_then(|pts| crate::plane_rect::outline_anchor(&pts))
                .map_or(f.origin, |c| c - f.z * (c - f.origin).dot(f.z));
            Ok((center, f.x, f.y, f.z))
        }
        PlaneBase::Plane(_) => Ok((f.origin, f.x, f.y, fusion_normal(doc, base, solids, tol)?)),
    }
}

/// Lotrechte Ebene auf einer Zylinder- oder Kegelfläche (gemessen am Zylinder, Fusion-Abgleich
/// 6.1). Die Stelle ist der Flächenpunkt nächst `at`, ohne Bezug die Mitte des
/// Parameterbereichs. U: Axialschnitt durch die Stelle, `distance` als Bogenlänge um die Achse;
/// V: Querschnitt, `distance` entlang der Achse. Mit Bezugspunkt zählt `distance` nicht.
/// Elliptische Flächen genauso, U steht dort auf der Fläche senkrecht (die Ebene durch die Stelle,
/// die Achsrichtung und die Normale); sie geht nur an den Enden der Halbachsen durch die Achse.
fn perp_curved_frame(
    solid: &Solid,
    face: planora_kernel::Id<planora_kernel::Face>,
    direction: UvDirection,
    distance: f64,
    at: Option<DVec3>,
) -> Result<Frame, FeatureError> {
    let f = &solid.faces[face];
    let surface = &f.surface;
    let (frame, radius, slope) = match surface {
        Surface::Cylinder { frame, radius } => (frame, *radius, 0.0),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => (frame, *radius, *slope),
        Surface::EllipticCylinder { frame, major, .. } => (frame, *major, 0.0),
        Surface::EllipticCone {
            frame,
            radius,
            slope,
            ..
        } => (frame, *radius, *slope),
        _ => {
            return Err(FeatureError::InvalidInput(tr!(
                "feature-plane-perp-face-unsupported"
            )));
        }
    };
    let (u, v, distance) = match at {
        Some(p) => {
            let (u, v) = surface.project(p);
            (u, v, 0.0)
        }
        None => {
            let (u, v) = curved_default_spot(solid, face);
            (u, v, distance)
        }
    };
    let ratio = surface.axis_ratio();
    // Richtung der Flächennormalen quer zur Achse.
    let radial = |u: f64| {
        let r = frame.x * u.cos() + frame.y * (u.sin() / ratio);
        if ratio == 1.0 { r } else { r.normalize() }
    };
    // Außen: die natürliche Normale zeigt nach außen, wenn die Fläche gleichsinnig ist.
    let side = if f.same_sense { 1.0 } else { -1.0 };
    let axis = frame.z;
    Ok(match direction {
        UvDirection::U => {
            let rho = radius + slope * v;
            let u = if rho.abs() <= 1e-12 {
                u
            } else if ratio == 1.0 {
                u + distance / rho
            } else {
                arc_angle(u, distance, rho, ratio)
            };
            let x = surface.normal(u, v) * side;
            let z = axis.cross(radial(u) * side);
            Frame {
                origin: surface.point(u, v),
                x,
                y: z.cross(x),
                z,
            }
        }
        UvDirection::V => {
            let x = radial(u) * side;
            Frame {
                origin: surface.point(u, v + distance),
                x,
                y: axis.cross(x),
                z: axis,
            }
        }
    })
}

/// Mitte des Parameterbereichs einer Drehfläche wie in Fusion: Höhe in der Mitte; Winkel in der
/// Mitte des Bogens, beim vollen Umlauf 90° (Fusions Naht liegt bei −90°, gemessen am
/// Zylinder: (80, 10, 15)).
fn curved_default_spot(
    solid: &Solid,
    face: planora_kernel::Id<planora_kernel::Face>,
) -> (f64, f64) {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let f = &solid.faces[face];
    if let Some(p) = &f.patch {
        let u = if p.u1 - p.u0 >= TAU - 1e-9 {
            FRAC_PI_2
        } else {
            0.5 * (p.u0 + p.u1)
        };
        return (u, 0.5 * (p.v0 + p.v1));
    }
    // Ohne Parameterfeld: Höhe aus den Punkten des Flächennetzes.
    let vs: Vec<f64> = crate::plane_rect::solid_face_points(solid, face)
        .unwrap_or_default()
        .into_iter()
        .map(|q| f.surface.project(q).1)
        .collect();
    let lo = vs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let v = if lo.is_finite() && hi.is_finite() {
        0.5 * (lo + hi)
    } else {
        0.0
    };
    (FRAC_PI_2, v)
}

/// Kleinster Sinus des Winkels zweier Kanten, ab dem sie als schneidend gelten (wie
/// [`MID_FAR_SIN`]); darunter gelten sie als parallel.
pub(crate) const PARALLEL_SIN: f64 = 1e-6;

/// Lage zweier Geraden für die Ebene durch zwei Kanten: Ursprung und Normale wie in Fusion
/// (Fusion-Abgleich 6.1), oder `None` bei windschiefen oder deckungsgleichen Geraden.
fn two_edges_plane(
    doc: &Document,
    a: &AxisRef,
    b: &AxisRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Option<(DVec3, DVec3)>, FeatureError> {
    let (pa, da, _) = resolve_axis(doc, a, solids, tol)?;
    let (pb, db, _) = resolve_axis(doc, b, solids, tol)?;
    let c = da.cross(db);
    // Parallel nach der Winkeltoleranz (Sinus des Winkels), nicht nach einem festen Wert: Sonst
    // lägen fast parallele, ebene Kanten im Schnittzweig mit einem Ursprung fern jedes Modells.
    if c.length() <= tol.angular.max(PARALLEL_SIN) {
        // Parallel: w = Einheitsvektor vom Anfang der ersten Kante senkrecht zur zweiten;
        // Normale = w × Richtung der ersten Kante (beide Reihenfolgen gleich, wie gemessen).
        let foot = pb + db * (pa - pb).dot(db);
        let w = foot - pa;
        if w.length() <= tol.linear {
            return Ok(None);
        }
        return Ok(Some((pa, w.normalize().cross(da).normalize())));
    }
    let n = c.normalize();
    if (pb - pa).dot(n).abs() > tol.linear {
        return Ok(None);
    }
    // Schneidend: Ursprung im Schnittpunkt, Normale = Richtung 1 × Richtung 2.
    let s = (pb - pa).cross(db).dot(c) / c.length_squared();
    Ok(Some((pa + da * s, n)))
}

/// Lassen sich durch die Kanten bzw. Achsen `a` und `b` eine Ebene legen (schneidend oder
/// parallel, nicht deckungsgleich)? Für die Auswahl im Fenster.
pub fn two_edges_coplanar(
    doc: &Document,
    a: &AxisRef,
    b: &AxisRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<bool, FeatureError> {
    Ok(two_edges_plane(doc, a, b, solids, tol)?.is_some())
}

fn two_edges_frame(
    doc: &Document,
    a: &AxisRef,
    b: &AxisRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    let (origin, n) = two_edges_plane(doc, a, b, solids, tol)?
        .ok_or_else(|| FeatureError::InvalidInput(tr!("feature-plane-edges-skew")))?;
    Ok(fusion_default_frame(origin, n))
}

/// Ein Stück eines Pfades in Laufrichtung.
#[derive(Clone, Debug)]
enum PathPiece {
    Line {
        a: DVec3,
        b: DVec3,
    },
    /// `center + radius (cos t ex + sin t ey)`, t von `t0` bis `t0 + sweep`.
    Arc {
        center: DVec3,
        ex: DVec3,
        ey: DVec3,
        radius: f64,
        t0: f64,
        sweep: f64,
    },
    /// Linienzug (Ellipse, Spline, Freiform: angenähert).
    Poly(Vec<DVec3>),
}

/// Punkte je Freiformkante (Annäherung als Linienzug).
const PATH_POLY_STEPS: usize = 512;

impl PathPiece {
    fn arc_point(center: DVec3, ex: DVec3, ey: DVec3, r: f64, t: f64) -> DVec3 {
        center + (ex * t.cos() + ey * t.sin()) * r
    }

    fn start(&self) -> DVec3 {
        match self {
            PathPiece::Line { a, .. } => *a,
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                ..
            } => Self::arc_point(*center, *ex, *ey, *radius, *t0),
            PathPiece::Poly(p) => p[0],
        }
    }

    fn end(&self) -> DVec3 {
        match self {
            PathPiece::Line { b, .. } => *b,
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => Self::arc_point(*center, *ex, *ey, *radius, t0 + sweep),
            PathPiece::Poly(p) => p[p.len() - 1],
        }
    }

    fn length(&self) -> f64 {
        match self {
            PathPiece::Line { a, b } => a.distance(*b),
            PathPiece::Arc { radius, sweep, .. } => radius * sweep.abs(),
            PathPiece::Poly(p) => p.windows(2).map(|w| w[0].distance(w[1])).sum(),
        }
    }

    fn reversed(self) -> PathPiece {
        match self {
            PathPiece::Line { a, b } => PathPiece::Line { a: b, b: a },
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0: t0 + sweep,
                sweep: -sweep,
            },
            PathPiece::Poly(mut p) => {
                p.reverse();
                PathPiece::Poly(p)
            }
        }
    }

    /// Punkt und Einheitstangente bei der Bogenlänge `s` (0 ≤ s ≤ Länge).
    fn at(&self, s: f64) -> (DVec3, DVec3) {
        match self {
            PathPiece::Line { a, b } => {
                let d = (*b - *a).normalize_or_zero();
                (*a + d * s, d)
            }
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => {
                let t = t0 + sweep.signum() * s / radius;
                let tangent = (*ey * t.cos() - *ex * t.sin()) * sweep.signum();
                (Self::arc_point(*center, *ex, *ey, *radius, t), tangent)
            }
            PathPiece::Poly(p) => {
                let mut rest = s;
                for w in p.windows(2) {
                    let l = w[0].distance(w[1]);
                    if l <= 0.0 {
                        continue;
                    }
                    let d = (w[1] - w[0]) / l;
                    if rest <= l {
                        return (w[0] + d * rest, d);
                    }
                    rest -= l;
                }
                let n = p.len();
                let d = (p[n - 1] - p[n - 2]).normalize_or_zero();
                (p[n - 1], d)
            }
        }
    }

    /// Bogenlänge und Abstand des Punktes des Stücks, der `q` am nächsten liegt.
    fn closest(&self, q: DVec3) -> (f64, f64) {
        let on_segment = |a: DVec3, b: DVec3| {
            let l = a.distance(b);
            let s = if l > 0.0 {
                ((q - a).dot(b - a) / l).clamp(0.0, l)
            } else {
                0.0
            };
            let p = if l > 0.0 { a + (b - a) * (s / l) } else { a };
            (s, p.distance(q))
        };
        match self {
            PathPiece::Line { a, b } => on_segment(*a, *b),
            PathPiece::Arc {
                center,
                ex,
                ey,
                radius,
                t0,
                sweep,
            } => {
                let l = q - *center;
                let t = l.dot(*ey).atan2(l.dot(*ex));
                // Winkel ab dem Anfang in Laufrichtung, in [0, 2π).
                let rel = ((t - t0) * sweep.signum()).rem_euclid(std::f64::consts::TAU);
                let mut best = (0.0, self.start().distance(q));
                let len = self.length();
                let e = (len, self.end().distance(q));
                if e.1 < best.1 {
                    best = e;
                }
                if rel <= sweep.abs() {
                    let s = rel * radius;
                    let d = self.at(s).0.distance(q);
                    if d < best.1 {
                        best = (s, d);
                    }
                }
                best
            }
            PathPiece::Poly(p) => {
                let mut acc = 0.0;
                let mut best = (0.0, f64::INFINITY);
                for w in p.windows(2) {
                    let (s, d) = on_segment(w[0], w[1]);
                    if d < best.1 {
                        best = (acc + s, d);
                    }
                    acc += w[0].distance(w[1]);
                }
                best
            }
        }
    }
}

fn path_empty() -> FeatureError {
    FeatureError::InvalidInput(tr!("feature-plane-path-empty"))
}

/// Ein Stück des Pfades aus einer Körperkante oder Skizzenkurve, in Richtung der Kante bzw.
/// Kurve.
fn path_geom<'a>(
    doc: &Document,
    r: &AxisEdgeRef,
    solids: &[&'a Solid],
    cache: &RefCache<'a>,
) -> Result<PathPiece, FeatureError> {
    match r {
        AxisEdgeRef::Body(e) => {
            let found = resolve_edge_cached(solids, e, cache)?;
            let solid = solids[found.body];
            let edge = &solid.edges[found.edge];
            let (a, b) = (
                solid.vertices[edge.start].point,
                solid.vertices[edge.end].point,
            );
            Ok(match &edge.curve {
                Curve::Line { .. } => PathPiece::Line { a, b },
                Curve::Circle { frame, radius } => PathPiece::Arc {
                    center: frame.origin,
                    ex: frame.x,
                    ey: frame.y,
                    radius: *radius,
                    t0: edge.t0,
                    sweep: edge.t1 - edge.t0,
                },
                curve => {
                    let n = PATH_POLY_STEPS;
                    let mut pts: Vec<DVec3> = (0..=n)
                        .map(|k| curve.point(edge.t0 + (edge.t1 - edge.t0) * k as f64 / n as f64))
                        .collect();
                    pts[0] = a;
                    pts[n] = b;
                    PathPiece::Poly(pts)
                }
            })
        }
        AxisEdgeRef::Sketch { sketch, curve } => {
            let sk = computed_sketch(doc, *sketch)?;
            let frame = *sk.frame();
            let world = |p: PointId| -> Result<DVec3, FeatureError> {
                let l = sk.point_xyz(p).map_err(|_| path_empty())?;
                Ok(frame.point(l.x, l.y, l.z))
            };
            match sk.curve(*curve).map(|c| c.kind.clone()) {
                Some(CurveKind::Line { a, b }) => Ok(PathPiece::Line {
                    a: world(a)?,
                    b: world(b)?,
                }),
                Some(CurveKind::Arc { center, start, end }) => {
                    let xy = |p: PointId| sk.point_xy(p).map_err(|_| path_empty());
                    let (c, s, e) = (xy(center)?, xy(start)?, xy(end)?);
                    let (ds, de) = (s - c, e - c);
                    let t0 = ds.y.atan2(ds.x);
                    let mut sweep = (de.y.atan2(de.x) - t0).rem_euclid(std::f64::consts::TAU);
                    if sweep <= 0.0 {
                        sweep = std::f64::consts::TAU;
                    }
                    Ok(PathPiece::Arc {
                        center: frame.point(c.x, c.y, 0.0),
                        ex: frame.x,
                        ey: frame.y,
                        radius: ds.length(),
                        t0,
                        sweep,
                    })
                }
                Some(_) => {
                    let pl = sk
                        .curve_polyline(*curve, PATH_POLY_STEPS)
                        .ok_or_else(path_empty)?;
                    Ok(PathPiece::Poly(
                        pl.into_iter().map(|p| frame.point(p.x, p.y, 0.0)).collect(),
                    ))
                }
                None => Err(path_empty()),
            }
        }
    }
}

/// Die beiden Flächen an einer Körperkante als Pfadstück: `along` ist die Fläche, deren Umlauf
/// die Kante in Laufrichtung des Stücks durchläuft, `against` die andere.
#[derive(Clone, Copy, Debug)]
struct EdgeFaces {
    body: usize,
    along: Option<planora_kernel::Id<planora_kernel::Face>>,
    against: Option<planora_kernel::Id<planora_kernel::Face>>,
}

/// Ein Stück der Kette: Geometrie und, bei einer Körperkante, ihre Flächen.
#[derive(Clone, Debug)]
struct Piece {
    geom: PathPiece,
    faces: Option<EdgeFaces>,
}

impl Piece {
    fn start(&self) -> DVec3 {
        self.geom.start()
    }

    fn end(&self) -> DVec3 {
        self.geom.end()
    }

    fn length(&self) -> f64 {
        self.geom.length()
    }

    fn at(&self, s: f64) -> (DVec3, DVec3) {
        self.geom.at(s)
    }

    fn closest(&self, q: DVec3) -> (f64, f64) {
        self.geom.closest(q)
    }

    fn reversed(self) -> Piece {
        Piece {
            geom: self.geom.reversed(),
            faces: self.faces.map(|f| EdgeFaces {
                along: f.against,
                against: f.along,
                ..f
            }),
        }
    }
}

/// Pfadstück aus einer Körperkante oder Skizzenkurve, in Richtung der Kante bzw. Kurve.
fn path_piece<'a>(
    doc: &Document,
    r: &AxisEdgeRef,
    solids: &[&'a Solid],
    cache: &RefCache<'a>,
) -> Result<Piece, FeatureError> {
    let geom = path_geom(doc, r, solids, cache)?;
    let faces = match r {
        AxisEdgeRef::Body(e) => {
            let found = resolve_edge_cached(solids, e, cache)?;
            let solid = solids[found.body];
            let (mut along, mut against) = (None, None);
            for (fid, face) in solid.faces.iter() {
                for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
                    for he in lp.half_edges.iter().filter(|h| h.edge == found.edge) {
                        let slot = if he.forward { &mut along } else { &mut against };
                        slot.get_or_insert(fid);
                    }
                }
            }
            Some(EdgeFaces {
                body: found.body,
                along,
                against,
            })
        }
        AxisEdgeRef::Sketch { .. } => None,
    };
    Ok(Piece { geom, faces })
}

/// Die Stücke der Kette in Laufrichtung der ersten Kante; jede weitere Kante wird an das Ende
/// oder den Anfang der bisherigen Kette gehängt (wenn nötig umgedreht).
fn path_chain<'a>(
    doc: &Document,
    edges: &[AxisEdgeRef],
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<Vec<Piece>, FeatureError> {
    let mut pieces = edges
        .iter()
        .map(|e| path_piece(doc, e, solids, cache))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let first = pieces.next().ok_or_else(path_empty)?;
    let mut chain = std::collections::VecDeque::from([first]);
    let near = |a: DVec3, b: DVec3| a.distance(b) <= tol.linear.max(1e-9);
    let mut rest: Vec<Piece> = pieces.collect();
    while !rest.is_empty() {
        let (head, tail) = (chain[0].start(), chain[chain.len() - 1].end());
        let Some(i) = rest.iter().position(|p| {
            near(p.start(), tail)
                || near(p.end(), tail)
                || near(p.end(), head)
                || near(p.start(), head)
        }) else {
            return Err(path_empty());
        };
        let p = rest.remove(i);
        if near(p.start(), tail) {
            chain.push_back(p);
        } else if near(p.end(), tail) {
            chain.push_back(p.reversed());
        } else if near(p.end(), head) {
            chain.push_front(p);
        } else {
            chain.push_front(p.reversed());
        }
    }
    Ok(chain.into())
}

/// Länge des Pfades in mm; `None` bei einer Achse (unbegrenzt). Fehler bei leerem oder nicht
/// zusammenhängendem Pfad.
pub fn path_length(
    doc: &Document,
    path: &PathRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Option<f64>, FeatureError> {
    match path {
        PathRef::Edges(edges) => Ok(Some(
            path_chain(doc, edges, solids, tol, &RefCache::new())?
                .iter()
                .map(Piece::length)
                .sum(),
        )),
        PathRef::Axis(_) => Ok(None),
    }
}

/// Punkt, Tangente und Stück der Kette bei der Bogenlänge `s`; über die Enden hinaus gerade
/// verlängert (gemessen: Absolut 100 auf Länge 80).
fn chain_at(chain: &[Piece], s: f64) -> (DVec3, DVec3, &Piece) {
    if s < 0.0 {
        let (p, t) = chain[0].at(0.0);
        return (p + t * s, t, &chain[0]);
    }
    let mut rest = s;
    for piece in chain {
        let l = piece.length();
        if rest <= l {
            let (p, t) = piece.at(rest);
            return (p, t, piece);
        }
        rest -= l;
    }
    let last = &chain[chain.len() - 1];
    let (p, t) = last.at(last.length());
    (p + t * rest, t, last)
}

/// Außennormale der Fläche `face` am Punkt `p` (eben: ihre Normale; gekrümmt: am Fußpunkt).
fn outward_normal(
    solid: &Solid,
    face: planora_kernel::Id<planora_kernel::Face>,
    p: DVec3,
) -> DVec3 {
    if let Some(f) = plane_of_face(solid, face) {
        return f.z;
    }
    let f = &solid.faces[face];
    let (u, v) = f.surface.project(p);
    let n = f.surface.normal(u, v);
    if f.same_sense { n } else { -n }
}

/// Stelle auf dem Pfad: Punkt, Einheitstangente in Laufrichtung und, bei einer Körperkante an
/// der Stelle, ihre Flächen. Anteil 0…1 über die Kettenlänge, Abstand in mm, „Auf Objekt“ am
/// nächsten Pfadpunkt plus `value`; über die Enden hinaus gerade verlängert. Bei einer Achse
/// (unbegrenzt) gelten Anteil und Abstand beide als mm ab dem Punkt der Achse.
fn path_spot<'a>(
    doc: &Document,
    path: &PathRef,
    extent: &PathExtent,
    value: f64,
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<(DVec3, DVec3, Option<EdgeFaces>), FeatureError> {
    let target = match extent {
        PathExtent::ToObject(p) => Some(resolve_point(doc, p, solids, tol)?),
        _ => None,
    };
    let (origin, n, faces) = match path {
        PathRef::Axis(axis) => {
            let (p, d, _) = resolve_axis(doc, axis, solids, tol)?;
            let s = target.map_or(value, |q| (q - p).dot(d) + value);
            (p + d * s, d, None)
        }
        PathRef::Edges(edges) => {
            let chain = path_chain(doc, edges, solids, tol, cache)?;
            let total: f64 = chain.iter().map(Piece::length).sum();
            if total <= tol.linear {
                return Err(path_empty());
            }
            let s = match (extent, target) {
                (PathExtent::Proportional, _) => value * total,
                (PathExtent::ToObject(_), Some(q)) => {
                    let mut acc = 0.0;
                    let mut best = (0.0, f64::INFINITY);
                    for piece in &chain {
                        let (s, d) = piece.closest(q);
                        if d < best.1 {
                            best = (acc + s, d);
                        }
                        acc += piece.length();
                    }
                    best.0 + value
                }
                _ => value,
            };
            let (p, t, piece) = chain_at(&chain, s);
            (p, t, piece.faces)
        }
    };
    if n.length() < 0.5 {
        return Err(path_empty());
    }
    Ok((origin, n, faces))
}

/// Punkt und Einheitstangente (Laufrichtung) auf dem Pfad an der Stelle `value` nach `extent`;
/// gemeinsame Rechnung der Ebene und des Punkts entlang Pfad.
pub(crate) fn path_point<'a>(
    doc: &Document,
    path: &PathRef,
    extent: &PathExtent,
    value: f64,
    solids: &[&'a Solid],
    tol: &Tolerance,
    cache: &RefCache<'a>,
) -> Result<(DVec3, DVec3), FeatureError> {
    let (p, t, _) = path_spot(doc, path, extent, value, solids, tol, cache)?;
    Ok((p, t))
}

/// Ebene entlang Pfad: Normale = Tangente in Laufrichtung. Rahmen bei Skizzenpfaden U =
/// Skizzennormale (Fusion), V = Normale × U. Bei einer Körperkante (Laufrichtung = Richtung der
/// Kante im Körper) U = Außennormale der Fläche, deren Umlauf die Kante in Laufrichtung
/// durchläuft (gemessen: Kante (40,0,0)→(40,0,20) des Quaders, U = (0,−1,0) der Fläche y = 0,
/// V = (1,0,0)). Sonst Fusions Vorgaberahmen.
fn along_path_frame(
    doc: &Document,
    path: &PathRef,
    extent: &PathExtent,
    value: f64,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<Frame, FeatureError> {
    let (origin, n, faces) = path_spot(doc, path, extent, value, solids, tol, &RefCache::new())?;
    // Das Stück an der Stelle entscheidet: Körperkante nach ihrer Fläche, sonst nach der Skizze
    // der ersten Kante.
    let seed = match (faces, path) {
        (
            Some(EdgeFaces {
                body,
                along: Some(f),
                ..
            }),
            _,
        ) => Some(outward_normal(solids[body], f, origin)),
        (None, PathRef::Edges(edges)) => match edges.first() {
            Some(AxisEdgeRef::Sketch { sketch, .. }) => {
                Some(sketch_fusion_normal(doc, *sketch, solids, tol)?)
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(un) = seed {
        let u = un - n * un.dot(n);
        if u.length() > 1e-9 {
            let x = u.normalize();
            return Ok(Frame {
                origin,
                x,
                y: n.cross(x),
                z: n,
            });
        }
    }
    Ok(fusion_default_frame(origin, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mid_of_parallel_planes_keeps_the_side_of_a() {
        let tol = Tolerance::default();
        let a = StandardPlane::XY.frame();
        let b = Frame {
            origin: DVec3::new(0.0, 0.0, 10.0),
            z: -DVec3::Z,
            y: -DVec3::Y,
            ..a
        };
        let m = mid_frame(&a, &b, &tol).unwrap();
        assert!((m.origin.z - 5.0).abs() < 1e-12);
        assert_eq!(m.z, DVec3::Z);
        assert!(mid_frame(&a, &a, &tol).is_err());
    }

    #[test]
    fn nearly_parallel_planes_meet_in_the_middle() {
        // Um 1e-8 rad gekippt: die Schnittgerade läge rund 1e9 mm weit draußen.
        let tol = Tolerance::default();
        let a = StandardPlane::XY.frame();
        let e: f64 = 1e-8;
        let z = DVec3::new(0.0, e.sin(), -e.cos());
        let b = Frame {
            origin: DVec3::new(0.0, 0.0, 10.0),
            x: DVec3::X,
            y: z.cross(DVec3::X),
            z,
        };
        let m = mid_frame(&a, &b, &tol).unwrap();
        assert!(m.origin.length() < 100.0, "{}", m.origin);
        assert!((m.origin.z - 5.0).abs() < 1e-6, "{}", m.origin);
        assert!((m.z - DVec3::Z).length() < 1e-6, "{}", m.z);
        assert!(m.is_orthonormal(1e-12));
        // Deutlich gekippt bleibt es die Winkelhalbierende durch die Schnittgerade.
        let e: f64 = 1e-3;
        let z = DVec3::new(0.0, e.sin(), -e.cos());
        let b = Frame {
            z,
            y: z.cross(DVec3::X),
            ..b
        };
        let m = mid_frame(&a, &b, &tol).unwrap();
        assert!(m.origin.length() > 1000.0, "{}", m.origin);
        // Schräge Ebenen mit fernen Ursprüngen bleiben die Winkelhalbierende.
        let far = Frame {
            origin: DVec3::new(0.0, 5e6, 0.0),
            ..StandardPlane::XY.frame()
        };
        let side = Frame {
            origin: DVec3::new(0.0, 0.0, 5e6),
            ..StandardPlane::XZ.frame()
        };
        let m = mid_frame(&far, &side, &tol).unwrap();
        assert!(
            (m.z.dot(far.z).abs() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9,
            "{}",
            m.z
        );
    }

    #[test]
    fn nearly_collinear_points_are_refused() {
        let tol = Tolerance::default();
        // Dritter Punkt 1e-9 mm neben einer 1000-mm-Strecke.
        let far = [
            DVec3::ZERO,
            DVec3::new(1000.0, 0.0, 0.0),
            DVec3::new(500.0, 1e-9, 0.0),
        ];
        assert!(three_point_frame(far, &tol).is_err());
        // Der mittlere Punkt liegt nicht immer in der Mitte der Liste.
        let outside = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1000.0, 1e-8, 0.0),
        ];
        assert!(three_point_frame(outside, &tol).is_err());
        // Knapp darüber geht es, mit Ursprung und x-Achse wie bisher.
        let ok = [
            DVec3::ZERO,
            DVec3::new(1000.0, 0.0, 0.0),
            DVec3::new(500.0, 1e-5, 0.0),
        ];
        let f = three_point_frame(ok, &tol).unwrap();
        assert_eq!(f.origin, DVec3::ZERO);
        assert!((f.x - DVec3::X).length() < 1e-12);
        assert!((f.z - DVec3::Z).length() < 1e-9, "{}", f.z);
    }

    #[test]
    fn frames_are_orthonormal() {
        let tol = Tolerance::default();
        let f = angle_frame(DVec3::ONE, DVec3::Y, DVec3::Z, 30.0);
        assert!(f.is_orthonormal(1e-12));
        let f = three_point_frame(
            [
                DVec3::ZERO,
                DVec3::new(2.0, 0.0, 1.0),
                DVec3::new(0.0, 3.0, 0.0),
            ],
            &tol,
        )
        .unwrap();
        assert!(f.is_orthonormal(1e-12));
        let cone = Surface::Cone {
            frame: Frame::WORLD,
            radius: 5.0,
            slope: -0.5,
        };
        let f = tangent_frame(&cone, DVec3::X, 0.0, &tol).unwrap();
        assert!(f.is_orthonormal(1e-12));
        assert!((f.origin - DVec3::new(5.0, 0.0, 0.0)).length() < 1e-12);
    }
}
