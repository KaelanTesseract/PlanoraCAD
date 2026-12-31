//! Konstruktionspunkte (TP 7 E2): Punkt an Scheitelpunkt, durch drei Ebenen, an Kante und Ebene,
//! durch zwei Kanten, entlang Pfad und in der Mitte des Kreises/der Kugel/des Torus, als eigene
//! Features wie in Autodesk Fusion. Ein Punkt erzeugt keinen Körper, nur eine Lage (`DVec3`).
//!
//! Die Rechnung ist rein: Sie liest die sichtbaren Körper und berechneten Skizzen, Ebenen und
//! Achsen früherer Features, ändert nichts. Alle Werte im Fusion-Abgleich E2.3 sind gerechnet,
//! nicht gemessen (Fusion war nicht erreichbar).

use crate::error::FeatureError;
use crate::model::{Document, FeatureId, FeatureStatus};
use crate::pattern::construct::ConstructionGeom;
use crate::planes::{
    AxisRef, PARALLEL_SIN, PathExtent, PathRef, PlaneBase, PointRef, axis_dependencies,
    computed_sketch, edge_dependencies, path_dependencies, path_point, path_reads_bodies,
    resolve_axis, resolve_plane_base, resolve_point,
};
use crate::refs::{EdgeRef, FaceRef, RefCache, resolve_edge, resolve_face};
use planora_i18n::tr;
use planora_kernel::{Curve, Edge, Id, Solid, Surface};
use planora_math::{DVec3, Tolerance};
use planora_sketch::{CurveId, CurveKind};

/// Kleinster Betrag des Nenners `n1·(n2×n3)`, ab dem sich drei Ebenen in einem Punkt schneiden.
const THREE_PLANES_MIN_DET: f64 = 1e-9;

/// Kreisförmige Quelle eines Punkts in der Mitte: Kreis-, Bogen- oder Ellipsenkante,
/// Skizzenkreis/-bogen/-ellipse, Kugel- oder Torusfläche.
#[derive(Clone, Debug, PartialEq)]
pub enum CenterRef {
    Edge(EdgeRef),
    SketchCurve { sketch: FeatureId, curve: CurveId },
    Face(FaceRef),
}

/// Art und Eingaben eines Konstruktionspunkts (Reihenfolge wie im Fusion-Menü).
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "few points per document; the fixed array of three planes keeps the interface simple"
)]
pub enum PointDef {
    /// An einem Scheitelpunkt, Skizzenpunkt (oder später Konstruktionspunkt).
    AtPoint(PointRef),
    /// Schnittpunkt zweier gerader Kanten bzw. Achsen. Parallele oder windschiefe Kanten sind ein
    /// Fehler (vorläufig, bis Fusion gemessen ist; Abgleich E2.4 Nr. 2).
    TwoEdges(AxisRef, AxisRef),
    /// Gemeinsamer Punkt dreier Ebenen.
    ThreePlanes([PlaneBase; 3]),
    /// Mitte eines Kreises, Bogens, einer Ellipse, Kugel oder eines Torus.
    Center(CenterRef),
    /// Schnitt der (unbegrenzten) Geraden einer Kante mit einer Ebene; auch in Verlängerung der
    /// Kante (vorläufig; Abgleich E2.4 Nr. 3).
    EdgePlane(AxisRef, PlaneBase),
    /// Auf einem Pfad an der Stelle `value` nach `mode`; dieselbe Rechnung wie die Ebene entlang
    /// Pfad (über das Ende hinaus gerade verlängert).
    AlongPath {
        path: PathRef,
        mode: PathExtent,
        value: f64,
    },
}

/// Feature „Punkt“ (Konstruktionspunkt).
#[derive(Clone, Debug, PartialEq)]
pub struct PointFeature {
    pub def: PointDef,
}

impl PointFeature {
    /// Features, auf die der Punkt verweist (unsortiert, mit Doppelten).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut d = Vec::new();
        match &self.def {
            PointDef::AtPoint(p) => p.dependencies(&mut d),
            PointDef::TwoEdges(a, b) => {
                axis_dependencies(a, &mut d);
                axis_dependencies(b, &mut d);
            }
            PointDef::ThreePlanes(planes) => {
                for p in planes {
                    p.dependencies(&mut d);
                }
            }
            PointDef::Center(CenterRef::Edge(e)) => edge_dependencies(e, &mut d),
            PointDef::Center(CenterRef::SketchCurve { sketch, .. }) => d.push(*sketch),
            PointDef::Center(CenterRef::Face(f)) => d.push(FeatureId(f.origin)),
            PointDef::EdgePlane(a, p) => {
                axis_dependencies(a, &mut d);
                p.dependencies(&mut d);
            }
            PointDef::AlongPath { path, mode, .. } => path_dependencies(path, mode, &mut d),
        }
        d
    }

    /// Liest der Punkt Flächen oder Kanten der sichtbaren Körper? Dann hängt sein Ergebnis von
    /// allen sichtbaren Körpern ab (wie bei Achsen und Ebenen).
    pub(crate) fn reads_bodies(&self) -> bool {
        let axis = |a: &AxisRef| matches!(a, AxisRef::Edge(_));
        match &self.def {
            PointDef::AtPoint(p) => matches!(p, PointRef::EdgeEnd { .. }),
            PointDef::TwoEdges(a, b) => axis(a) || axis(b),
            PointDef::ThreePlanes(planes) => planes.iter().any(PlaneBase::reads_bodies),
            PointDef::Center(CenterRef::Edge(_) | CenterRef::Face(_)) => true,
            PointDef::Center(CenterRef::SketchCurve { .. }) => false,
            PointDef::EdgePlane(a, p) => axis(a) || p.reads_bodies(),
            PointDef::AlongPath { path, mode, .. } => path_reads_bodies(path, mode),
        }
    }

    /// Alle Zahlen (für die Bereichsprüfung).
    pub(crate) fn numbers(&self) -> Vec<f64> {
        match &self.def {
            PointDef::AlongPath { value, .. } => vec![*value],
            _ => Vec::new(),
        }
    }
}

impl Document {
    /// Berechnete Lage des Konstruktionspunkts `id`; nur bei Status `Ok`, sonst (und für andere
    /// Features) `None`.
    pub fn point_pos(&self, id: FeatureId) -> Option<DVec3> {
        if id.copy_number().is_some() {
            return match self.construction_copy(id)? {
                ConstructionGeom::Point(p) => Some(p),
                _ => None,
            };
        }
        self.feature(id)?.point_pos()
    }
}

impl crate::model::Feature {
    /// Berechnete Lage, wenn das Feature ein Punkt mit Status `Ok` ist (sonst `None`).
    pub fn point_pos(&self) -> Option<DVec3> {
        if self.status != FeatureStatus::Ok {
            return None;
        }
        self.result.as_ref()?.point
    }
}

/// Lage des Konstruktionspunkts `id` als loser Verweis einer Skizze an der Stelle `at`
/// (Einbeziehen, Auf Fläche projizieren): nur ein berechneter Punkt vor `at` gilt. Gelöscht,
/// dahinter geschoben oder fehlerhaft gibt es keine Lage (verlorener Bezug, Warnung).
pub fn construction_point_before(doc: &Document, id: FeatureId, at: usize) -> Option<DVec3> {
    if doc.index_of(id.owner())? >= at {
        return None;
    }
    doc.point_pos(id)
}

fn invalid(key: String) -> FeatureError {
    FeatureError::InvalidInput(key)
}

/// Berechnet die Lage des Punkts aus den sichtbaren Körpern `solids` (rein; die App nutzt es
/// auch für die Vorschau ihres Fensters, ohne das Dokument zu ändern).
pub fn compute_point(
    doc: &Document,
    pf: &PointFeature,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    let p = match &pf.def {
        PointDef::AtPoint(p) => resolve_point(doc, p, solids, tol)?,
        PointDef::TwoEdges(a, b) => {
            let (pa, da) = straight(doc, a, solids, tol)?;
            let (pb, db) = straight(doc, b, solids, tol)?;
            two_lines_point(pa, da, pb, db, tol)?
        }
        PointDef::ThreePlanes(planes) => {
            let mut n = [DVec3::ZERO; 3];
            let mut d = [0.0; 3];
            for (i, base) in planes.iter().enumerate() {
                let f = resolve_plane_base(doc, base, solids, tol)?;
                n[i] = f.z;
                d[i] = f.z.dot(f.origin);
            }
            three_planes_point(n, d)?
        }
        PointDef::Center(c) => center(doc, c, solids, tol)?,
        PointDef::EdgePlane(a, base) => {
            let (p, dir) = straight(doc, a, solids, tol)?;
            let f = resolve_plane_base(doc, base, solids, tol)?;
            line_plane_point(p, dir, f.origin, f.z, tol)?
        }
        PointDef::AlongPath { path, mode, value } => {
            path_point(doc, path, mode, *value, solids, tol, &RefCache::new())?.0
        }
    };
    // Kein NaN in der Ansicht: Eine nicht endliche Lage ist ein Fehler am Feature.
    if !p.is_finite() {
        return Err(invalid(tr!("point-error-no-result")));
    }
    Ok(p)
}

/// Gerade einer Kante bzw. Achse als Punkt und Einheitsrichtung. Eine Körperkante muss gerade
/// sein; eine Bezugsfläche (wie bei der Ebene unter Winkel) braucht der Punkt nicht.
fn straight(
    doc: &Document,
    axis: &AxisRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<(DVec3, DVec3), FeatureError> {
    match axis {
        AxisRef::Edge(e) => {
            let found = resolve_edge(solids, e, tol)?;
            straight_edge(solids[found.body], found.edge)
        }
        _ => {
            let (p, d, _) = resolve_axis(doc, axis, solids, tol)?;
            Ok((p, d))
        }
    }
}

/// Anfang und Einheitsrichtung (Anfang → Ende) der Körperkante `edge`, die gerade sein muss.
pub(crate) fn straight_edge(solid: &Solid, edge: Id<Edge>) -> Result<(DVec3, DVec3), FeatureError> {
    let edge = &solid.edges[edge];
    if !matches!(edge.curve, Curve::Line { .. }) {
        return Err(invalid(tr!("point-error-not-line")));
    }
    let p0 = solid.vertices[edge.start].point;
    let dir = (solid.vertices[edge.end].point - p0).normalize_or_zero();
    if dir == DVec3::ZERO {
        return Err(invalid(tr!("point-error-zero-length")));
    }
    Ok((p0, dir))
}

/// Schnittpunkt zweier Geraden (Einheitsrichtungen). Parallele und windschiefe Geraden sind
/// Fehler.
fn two_lines_point(
    pa: DVec3,
    da: DVec3,
    pb: DVec3,
    db: DVec3,
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    let c = da.cross(db);
    // Parallel nach der Winkeltoleranz wie bei der Ebene durch zwei Kanten.
    if c.length() <= tol.angular.max(PARALLEL_SIN) {
        return Err(invalid(tr!("point-error-parallel-edges")));
    }
    if (pb - pa).dot(c.normalize()).abs() > tol.linear {
        return Err(invalid(tr!("point-error-skew-edges")));
    }
    let s = (pb - pa).cross(db).dot(c) / c.length_squared();
    Ok(pa + da * s)
}

/// Gemeinsamer Punkt dreier Ebenen `n_i · x = d_i`:
/// `p = (d1 (n2×n3) + d2 (n3×n1) + d3 (n1×n2)) / (n1·(n2×n3))`.
fn three_planes_point(n: [DVec3; 3], d: [f64; 3]) -> Result<DVec3, FeatureError> {
    let det = n[0].dot(n[1].cross(n[2]));
    if det.abs() < THREE_PLANES_MIN_DET {
        return Err(invalid(tr!("point-error-planes-no-point")));
    }
    Ok((n[1].cross(n[2]) * d[0] + n[2].cross(n[0]) * d[1] + n[0].cross(n[1]) * d[2]) / det)
}

/// Schnitt der unbegrenzten Geraden `p + t·dir` mit der Ebene durch `o` mit Einheitsnormale `n`.
/// Liegt die Gerade parallel zur Ebene (Sinus des Winkels unter der Winkeltoleranz), ist das ein
/// Fehler.
fn line_plane_point(
    p: DVec3,
    dir: DVec3,
    o: DVec3,
    n: DVec3,
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    let den = dir.dot(n);
    if den.abs() <= tol.angular.max(PARALLEL_SIN) {
        return Err(invalid(tr!("point-error-edge-parallel-plane")));
    }
    Ok(p + dir * ((o - p).dot(n) / den))
}

/// Mittelpunkt eines Kreises oder einer Ellipse; andere Kurven haben keinen.
pub fn curve_center(c: &Curve) -> Option<DVec3> {
    match c {
        Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => Some(frame.origin),
        Curve::Line { .. } | Curve::Nurbs(_) => None,
    }
}

/// Mitte einer kreisförmigen Quelle.
pub(crate) fn center(
    doc: &Document,
    c: &CenterRef,
    solids: &[&Solid],
    tol: &Tolerance,
) -> Result<DVec3, FeatureError> {
    match c {
        CenterRef::Edge(e) => {
            let found = resolve_edge(solids, e, tol)?;
            curve_center(&solids[found.body].edges[found.edge].curve)
                .ok_or_else(|| invalid(tr!("point-error-not-circular")))
        }
        CenterRef::SketchCurve { sketch, curve } => {
            let sk = computed_sketch(doc, *sketch)?;
            let center = match sk.curve(*curve).map(|c| c.kind.clone()) {
                Some(
                    CurveKind::Circle { center, .. }
                    | CurveKind::Arc { center, .. }
                    | CurveKind::Ellipse { center, .. }
                    | CurveKind::EllipticArc { center, .. },
                ) => center,
                None => return Err(invalid(tr!("point-error-curve-missing"))),
                _ => return Err(invalid(tr!("point-error-not-circular"))),
            };
            sk.point_world(center)
                .map_err(|_| invalid(tr!("point-error-center-missing")))
        }
        CenterRef::Face(f) => {
            let found = resolve_face(solids, f, tol)?;
            match &solids[found.body].faces[found.face].surface {
                Surface::Sphere { frame, .. } | Surface::Torus { frame, .. } => Ok(frame.origin),
                _ => Err(invalid(tr!("point-error-face-kind"))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::StandardPlane;

    fn reads(def: PointDef) -> bool {
        PointFeature { def }.reads_bodies()
    }

    /// Wie bei Achsen: Nur Körperkanten und -flächen lesen die sichtbaren Körper, Skizzen,
    /// Grundebenen, Ursprungsachsen und Konstruktionsebenen nicht.
    #[test]
    fn reads_bodies_like_axes() {
        let sketch = FeatureId(1);
        let mut sk =
            planora_sketch::Sketch::new(planora_math::Frame::WORLD, "S", Tolerance::default());
        let (a, b) = (
            sk.add_point(0.0, 0.0).unwrap(),
            sk.add_point(1.0, 0.0).unwrap(),
        );
        let curve = sk.add_line(a, b).unwrap();
        assert!(!reads(PointDef::AtPoint(PointRef::Origin)));
        assert!(!reads(PointDef::TwoEdges(
            AxisRef::SketchLine { sketch, curve },
            AxisRef::Construction(FeatureId(2)),
        )));
        assert!(!reads(PointDef::ThreePlanes([
            PlaneBase::Standard(StandardPlane::XY),
            PlaneBase::Plane(FeatureId(3)),
            PlaneBase::Standard(StandardPlane::YZ),
        ])));
        assert!(!reads(PointDef::Center(CenterRef::SketchCurve {
            sketch,
            curve
        })));
        assert!(!reads(PointDef::EdgePlane(
            AxisRef::Standard(crate::planes::StdAxis::X),
            PlaneBase::Plane(FeatureId(3)),
        )));
        assert!(!reads(PointDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(crate::planes::StdAxis::X)),
            mode: PathExtent::Absolute,
            value: 1.0,
        }));
        // Ein Konstruktionspunkt ist ein harter Bezug, liest aber selbst keine Körper.
        assert!(!reads(PointDef::AtPoint(PointRef::Construction(
            FeatureId(4)
        ))));
        // Körperkanten und -flächen lesen die Körper.
        let face = |origin: u64| FaceRef {
            origin,
            role: "Seite".into(),
            hint: DVec3::ZERO,
        };
        let edge = EdgeRef {
            a: face(5),
            b: face(5),
            hint: DVec3::ZERO,
        };
        assert!(reads(PointDef::AtPoint(PointRef::EdgeEnd {
            edge: edge.clone(),
            end: true,
        })));
        assert!(reads(PointDef::TwoEdges(
            AxisRef::Edge(edge.clone()),
            AxisRef::Construction(FeatureId(2)),
        )));
        assert!(reads(PointDef::EdgePlane(
            AxisRef::Edge(edge.clone()),
            PlaneBase::Standard(StandardPlane::XY),
        )));
        assert!(reads(PointDef::Center(CenterRef::Edge(edge))));
        assert!(reads(PointDef::Center(CenterRef::Face(face(5)))));
    }

    /// Ebenen und Achsen aus Konstruktionspunkten lesen keine Körper (wie bei Konstruktionsachsen).
    #[test]
    fn construction_points_do_not_read_bodies_in_planes_and_axes() {
        let c = |i: u64| PointRef::Construction(FeatureId(i));
        let plane = crate::planes::PlaneFeature::new(crate::planes::PlaneDef::ThreePoints([
            c(1),
            c(2),
            c(3),
        ]));
        assert!(!plane.reads_bodies());
        let offset = crate::planes::PlaneFeature::new(crate::planes::PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 0.0,
            to: Some(c(1)),
        });
        assert!(!offset.reads_bodies());
        let axis = |def| crate::axes::AxisFeature { def }.reads_bodies();
        assert!(!axis(crate::axes::AxisDef::TwoPoints(c(1), c(2))));
        assert!(!axis(crate::axes::AxisDef::PerpToFace {
            plane: PlaneBase::Standard(StandardPlane::XY),
            point: c(1),
        }));
    }

    #[test]
    fn three_planes_formula() {
        let p = three_planes_point([DVec3::X, DVec3::Y, DVec3::Z], [1.0, 2.0, 3.0]).unwrap();
        assert!(p.distance(DVec3::new(1.0, 2.0, 3.0)) < 1e-12);
        assert!(three_planes_point([DVec3::X, DVec3::X, DVec3::Z], [1.0, 2.0, 3.0]).is_err());
    }
}
