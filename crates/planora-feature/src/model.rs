//! Datenmodell des Feature-Baums: Features, ihre Arten und das Dokument.

use crate::extrude_options::ExtrudeOptions;
use crate::isoparametric::IsoDirection;
use crate::plugin_bodies::PluginRecipe;
use crate::refs::{EdgeRef, FaceRef};
use crate::revolve_options::RevolveOptions;
use crate::spun_profile::SpunSpec;
use crate::step_bodies::{StepShape, StepShapeId};
use crate::surface_project::{IntersectionSpec, SurfaceProjection};
use planora_exchange::{ExchangeMesh, MeshTransform};
use planora_i18n::tr;
use planora_kernel::{AnalyticKernel, BlendKind, BoolOp, Solid};
use planora_math::{DQuat, DVec3, Frame};
use planora_sketch::{ConstraintId, CurveId, PointId, ProfileRef, Sketch, TextId};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Dauerhafte Kennung eines Features; wird nie wiederverwendet. `0` ist reserviert für
/// „keinem Feature zugewiesen“ (siehe [`planora_kernel::FaceTag`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FeatureId(pub u64);

/// Verweis auf den `index`-ten Ergebniskörper eines Features.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BodyRef {
    pub feature: FeatureId,
    pub index: usize,
}

impl BodyRef {
    /// Marke für einen Körper, der sich beim Umstellen von Operation oder Körperliste nicht
    /// eindeutig zuordnen ließ: kein Körper hat diesen Index, das spätere Feature meldet dann
    /// einen Fehler statt still einen anderen Körper zu nehmen (Spec §6.1).
    pub const LOST_INDEX: usize = usize::MAX;
}

/// Kennung eines Netzes in der Netztabelle des Dokuments (ab 1); wird nie wiederverwendet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(pub u64);

/// Kleinster und größter Maßstab eines Netz-Körpers (Spec §6).
pub const MIN_MESH_SCALE: f64 = 1e-6;
pub const MAX_MESH_SCALE: f64 = 1e6;
/// Kleinster und größter Fasenwinkel in Grad, beide eingeschlossen (wie im Fenster „Fase“ und
/// im Kernel, Teilprojekt 8 P4).
pub const MIN_CHAMFER_ANGLE_DEG: f64 = 1.0;
pub const MAX_CHAMFER_ANGLE_DEG: f64 = 179.0;
/// Größte Abweichung der Länge der Drehung von 1 (Spec §6 „normiert“, Plan P17); deckt das
/// Runden beim Speichern und beim Umrechnen aus Grad ab.
pub const ROTATION_NORM_TOL: f64 = 1e-6;
/// Meldung der Bearbeitungssperre (Spec §6), gleich dem Text von
/// [`crate::FeatureError::MeshBodyLocked`].
pub fn mesh_locked() -> String {
    tr!("feature-mesh-locked")
}

/// Grundebenen für Skizzen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StandardPlane {
    XY,
    XZ,
    YZ,
}

impl StandardPlane {
    /// Rechtshändiges Koordinatensystem der Ebene im Ursprung.
    pub fn frame(self) -> Frame {
        let (x, y, z) = match self {
            StandardPlane::XY => (DVec3::X, DVec3::Y, DVec3::Z),
            StandardPlane::XZ => (DVec3::X, DVec3::Z, -DVec3::Y),
            StandardPlane::YZ => (DVec3::Y, DVec3::Z, DVec3::X),
        };
        Frame {
            origin: DVec3::ZERO,
            x,
            y,
            z,
        }
    }
}

/// Ebene einer Skizze: eine Grundebene, eine ebene Fläche eines vorhergehenden Features, eine
/// vorhergehende Konstruktionsebene (Skizzen 6) oder die Kinderebene eines vorhergehenden
/// Benutzerkoordinatensystems (TP 7 E3).
#[derive(Clone, Debug, PartialEq)]
pub enum SketchPlane {
    Standard(StandardPlane),
    OnFace(FaceRef),
    OnPlane(FeatureId),
    OnUcs(FeatureId, StandardPlane),
}

/// Herkunft einer projizierten oder einbezogenen Skizzengeometrie: eine Körperkante, das
/// `index`-te Stück des Schnitts der Skizzenebene mit einer Fläche oder das `index`-te Stück des
/// Umrisses einer Fläche (je in der Reihenfolge des Kernels, siehe
/// [`planora_kernel::section_by_plane`] und [`planora_kernel::silhouette`]); dazu ab Skizzen 10
/// (Format 20) eingezogene 3D-Geometrie, eine Kurve einer früheren Skizze als Quelle von
/// Projizieren (Kurve als Ziel) oder Schneiden (Punkte als Ziel), die Projektion auf Flächen und
/// die Schnittkurve. Quellen mit mehreren Stücken (Flächenrand, Ebene, Schnittpunkte) werden als
/// Gruppe gespeichert: Alle Kopien der Gruppe tragen dieselbe Herkunft und je einen Stückindex
/// ([`EdgeCopy::piece`], Spec 10).
#[derive(Clone, Debug, PartialEq)]
pub enum CopySource {
    Edge(EdgeRef),
    Section {
        face: FaceRef,
        index: usize,
    },
    Silhouette {
        face: FaceRef,
        index: usize,
    },
    /// 3D-Geometrie einbeziehen (Skizzen 10, Spec 5).
    Include(IncludeRef),
    /// Kurve einer früheren Skizze: projiziert (Ziel ist eine Kurve, ein Stück) oder geschnitten
    /// mit der Skizzenebene (Ziele sind Punkte, ein Stück je Schnittpunkt).
    SketchCurve {
        sketch: FeatureId,
        curve: CurveId,
    },
    /// Achse oder Punkt, in die Skizzenebene projiziert (Restpunkte M-B1 und O-A7, Format 54): die
    /// Strecke, die auch „3D-Geometrie einbeziehen“ holt, als ebene Linie, oder der Punkt
    /// (Körperecke, Konstruktionspunkt, Ursprung) als ebener Punkt. Es gelten nur die Achsen und
    /// Punkte ([`IncludeRef::is_axis`], [`IncludeRef::is_point`]); ein Stück.
    Projected(IncludeRef),
    /// Auf Fläche projizieren (Skizzen 10, Spec 6; Rechnung in [`crate::project_to_surface`]).
    OnSurface(SurfaceProjection),
    /// Schnittkurve (Skizzen 10, Spec 7; Rechnung in [`crate::intersection_curve`]).
    Intersection(IntersectionSpec),
    /// Drehprofil (Skizzen 11b, Spec 5, Format 22).
    SpunProfile(SpunSpec),
    /// Isoparametrische Kurve (Skizzen 11b, Spec 6, Format 22): die Kurve `u = const` oder
    /// `v = const` auf `face`; `value` ist der Anteil 0–1 am Parameterbereich der Berandung
    /// (Spec-Entscheidung 4).
    Isoparametric {
        face: FaceRef,
        direction: IsoDirection,
        value: f64,
    },
}

/// Ecke eines Körpers: Anfang (`end == false`) oder Ende einer Kante (wie
/// [`crate::planes::PointRef::EdgeEnd`]).
#[derive(Clone, Debug, PartialEq)]
pub struct VertexRef {
    pub edge: EdgeRef,
    pub end: bool,
}

/// Ebene als Quelle: eine Grundebene, eine Konstruktionsebene (Feature) oder die Kinderebene
/// eines Benutzerkoordinatensystems.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaneId {
    Standard(StandardPlane),
    Feature(FeatureId),
    Ucs(FeatureId, StandardPlane),
}

/// Achse des Ursprungs (oder eines BKS) als Quelle; Konstruktionsachsen stehen als
/// [`IncludeRef::ConstructionAxis`] mit ihrem Feature.
pub type AxisId = crate::planes::StdAxis;

/// Konstruktionspunkt als Quelle: das Feature des Punkts (TP 7 E2). Ein loser Verweis: Nur ein
/// berechneter Punkt vor der Skizze gilt; gelöscht, dahinter oder fehlerhaft ist der Bezug
/// verloren (Warnung, die Kurve bleibt). Format 20 kennt die Art schon.
pub type PointRefId = FeatureId;

/// Was „3D-Geometrie einbeziehen“ einzieht (Skizzen 10, Spec 5).
#[derive(Clone, Debug, PartialEq)]
pub enum IncludeRef {
    /// Eine Körperkante (ein Stück).
    Edge(EdgeRef),
    /// Alle Randkanten einer Fläche, äußere Schleife zuerst, je Kante ein Stück.
    FaceBoundary(FaceRef),
    /// Eine Körperecke (ein Punkt).
    Vertex(VertexRef),
    /// Die vier Randlinien des Rechtecks der Ebene (siehe [`crate::plane_extent`]).
    Plane(PlaneId),
    /// Eine Achse des Ursprungs als Linie auf der festen Fusion-Strecke
    /// ([`crate::axes::ORIGIN_AXIS_SPAN_MM`]).
    Axis(AxisId),
    /// Eine Achse eines Benutzerkoordinatensystems als Linie auf der festen Fusion-Strecke ab
    /// seinem Ursprung ([`crate::axes::UCS_AXIS_SPAN_MM`]).
    UcsAxis(FeatureId, AxisId),
    /// Der Ursprung eines Benutzerkoordinatensystems (ein Punkt).
    UcsOrigin(FeatureId),
    /// Ein Konstruktionspunkt (ein Punkt, siehe [`PointRefId`]).
    ConstructionPoint(PointRefId),
    /// Eine Konstruktionsachse als Linie auf ihrer Strecke (TP 7 Nachtrag, Format 42). Ein loser
    /// Verweis wie beim Konstruktionspunkt: Nur eine berechnete Achse vor der Skizze gilt.
    ConstructionAxis(FeatureId),
    /// Der Ursprung (ein Punkt).
    Origin,
    /// Eine Kurve einer früheren Skizze, in Raumlage.
    SketchCurve { sketch: FeatureId, curve: CurveId },
}

/// Halbe Kantenlänge der Kinderebenen eines BKS und halbe Länge einer Konstruktionsachse ohne
/// eigene Strecke ([`crate::axes::display_segment`]; [`crate::plane_rect::plane_half_for_bounds`]),
/// gemessen an den Netzen der Körper `solids` (feste Sehnentoleranz, damit auch Zylinder und
/// Kugeln passen).
pub fn include_plane_half(solids: &[&Solid]) -> f64 {
    crate::plane_rect::plane_half_for_bounds(
        solids
            .iter()
            .filter_map(|s| crate::plane_rect::solid_bounds(s)),
    )
}

impl IncludeRef {
    /// Ein einzelner Punkt: Körperecke, Konstruktionspunkt oder ein Ursprung?
    pub fn is_point(&self) -> bool {
        matches!(
            self,
            IncludeRef::Vertex(_)
                | IncludeRef::ConstructionPoint(_)
                | IncludeRef::UcsOrigin(_)
                | IncludeRef::Origin
        )
    }

    /// Eine Achse des Ursprungs, eines BKS oder eine Konstruktionsachse?
    pub fn is_axis(&self) -> bool {
        matches!(
            self,
            IncludeRef::Axis(_) | IncludeRef::UcsAxis(..) | IncludeRef::ConstructionAxis(_)
        )
    }

    /// Features, aus denen der Verweis stammt und die vor der Skizze stehen müssen (feste
    /// Verweise wie bei Kanten). Quellskizzen, Konstruktionspunkte und -achsen sind lose Verweise
    /// ([`IncludeRef::loose_origin`]).
    fn origins(&self, out: &mut Vec<FeatureId>) {
        match self {
            IncludeRef::Edge(e) | IncludeRef::Vertex(VertexRef { edge: e, .. }) => {
                out.push(FeatureId(e.a.origin));
                out.push(FeatureId(e.b.origin));
            }
            IncludeRef::FaceBoundary(f) => out.push(FeatureId(f.origin)),
            IncludeRef::Plane(PlaneId::Feature(id) | PlaneId::Ucs(id, _))
            | IncludeRef::UcsAxis(id, _)
            | IncludeRef::UcsOrigin(id) => out.push(*id),
            IncludeRef::Plane(PlaneId::Standard(_))
            | IncludeRef::Axis(_)
            | IncludeRef::ConstructionPoint(_)
            | IncludeRef::ConstructionAxis(_)
            | IncludeRef::Origin
            | IncludeRef::SketchCurve { .. } => {}
        }
    }

    /// Lose Verweise: Quellskizze, Konstruktionspunkt oder -achse. Sie stehen nicht in
    /// [`FeatureKind::dependencies`]: Gelöscht oder hinter die Skizze geschoben ist der Bezug
    /// verloren (Warnung, Kurve bleibt, Spec 10), kein Fehler.
    fn loose_origin(&self) -> Option<FeatureId> {
        match self {
            IncludeRef::SketchCurve { sketch, .. } => Some(*sketch),
            IncludeRef::ConstructionPoint(id) | IncludeRef::ConstructionAxis(id) => Some(*id),
            _ => None,
        }
    }
}

impl CopySource {
    /// Features, aus denen die Herkunft stammt (Marken der Flächen, Konstruktionsebenen); ohne
    /// die losen Verweise ([`CopySource::loose_origins`]).
    pub fn origins(&self) -> Vec<FeatureId> {
        match self {
            CopySource::Edge(e) => vec![FeatureId(e.a.origin), FeatureId(e.b.origin)],
            CopySource::Section { face, .. } | CopySource::Silhouette { face, .. } => {
                vec![FeatureId(face.origin)]
            }
            CopySource::Include(r) | CopySource::Projected(r) => {
                let mut out = Vec::new();
                r.origins(&mut out);
                out
            }
            CopySource::SketchCurve { .. } => Vec::new(),
            CopySource::OnSurface(p) => {
                let mut out = Vec::new();
                p.origins(&mut out);
                out
            }
            CopySource::Intersection(p) => {
                let mut out = Vec::new();
                p.origins(&mut out);
                out
            }
            CopySource::SpunProfile(p) => {
                let mut out = Vec::new();
                p.origins(&mut out);
                out
            }
            CopySource::Isoparametric { face, .. } => vec![FeatureId(face.origin)],
        }
    }

    /// Lose Verweise der Herkunft: Quellskizzen (und Konstruktionspunkte und -achsen). Nur
    /// Skizzen vor der Skizze im Verlauf gelten ([`sketch_source_allowed`]); sonst ist der Bezug
    /// verloren.
    pub fn loose_origins(&self) -> Vec<FeatureId> {
        match self {
            CopySource::Edge(_)
            | CopySource::Section { .. }
            | CopySource::Silhouette { .. }
            | CopySource::Isoparametric { .. } => Vec::new(),
            CopySource::Include(r) | CopySource::Projected(r) => {
                r.loose_origin().into_iter().collect()
            }
            CopySource::SketchCurve { sketch, .. } => vec![*sketch],
            CopySource::OnSurface(p) => p.loose_origins(),
            CopySource::Intersection(p) => p.loose_origins(),
            CopySource::SpunProfile(p) => p.loose_origins(),
        }
    }

    /// Konstruktionspunkte und -achsen der Herkunft (Einbeziehen, „Auf Fläche projizieren“,
    /// Schnittkurve, Drehprofil). Sie sind schwache Bezüge ([`FeatureKind::weak_dependencies`]),
    /// stehen aber nicht in [`CopySource::origins`]: Das hielte alte Dateien mit dem früheren
    /// Platzhalter (Format 20) nicht mehr bytegleich (`has_lost_source`).
    pub fn weak_sources(&self) -> Vec<FeatureId> {
        use crate::surface_project::CurveSource;
        let points = |sources: &[CurveSource]| -> Vec<FeatureId> {
            sources
                .iter()
                .filter_map(|s| match s {
                    CurveSource::ConstructionPoint(id) | CurveSource::ConstructionAxis(id) => {
                        Some(*id)
                    }
                    _ => None,
                })
                .collect()
        };
        match self {
            CopySource::Include(
                IncludeRef::ConstructionPoint(id) | IncludeRef::ConstructionAxis(id),
            )
            | CopySource::Projected(
                IncludeRef::ConstructionPoint(id) | IncludeRef::ConstructionAxis(id),
            ) => vec![*id],
            CopySource::OnSurface(p) => points(&p.sources),
            CopySource::Intersection(p) => points(&p.curves),
            CopySource::SpunProfile(p) => match &p.selection {
                crate::spun_profile::SpunSelection::Elements(items) => points(items),
                crate::spun_profile::SpunSelection::Bodies(_) => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Gleiche Familie für „Neu verknüpfen“ (Skizzen 11a, Fusion „Relink“): Kante ↔ Kante,
    /// Schnitt ↔ Schnitt, Silhouette ↔ Silhouette, Einbeziehen mit gleicher [`IncludeRef`]-Art,
    /// Skizzenkurve ↔ Skizzenkurve, „Auf Fläche projizieren“ ↔ dasselbe, Schnittkurve ↔
    /// Schnittkurve, Drehprofil ↔ Drehprofil, Isokurve ↔ Isokurve (Skizzen 11b), projizierte
    /// Achse ↔ jede andere Achse.
    pub fn same_family(&self, other: &CopySource) -> bool {
        use std::mem::discriminant;
        match (self, other) {
            (CopySource::Include(a), CopySource::Include(b)) => discriminant(a) == discriminant(b),
            (CopySource::Projected(a), CopySource::Projected(b)) => a.is_axis() == b.is_axis(),
            _ => discriminant(self) == discriminant(other),
        }
    }

    /// Eine der Arten aus Skizzen 10 (Format 20) oder Skizzen 11b (Drehprofil, Isokurve, Format
    /// 22) oder eine projizierte Achse, ein projizierter Punkt (Format 54)? Sie werden als Gruppe mit Stückzahl gespeichert
    /// (wie „Auf Fläche projizieren“).
    pub fn is_3d_kind(&self) -> bool {
        !matches!(
            self,
            CopySource::Edge(_) | CopySource::Section { .. } | CopySource::Silhouette { .. }
        )
    }
}

/// Darf die Skizze `source` Quelle der aktiven Skizze `active` sein (Spec 10)? Nur eine Skizze,
/// die im Verlauf vor der aktiven steht; damit sind gegenseitige Bezüge ausgeschlossen.
pub fn sketch_source_allowed(doc: &Document, active: FeatureId, source: FeatureId) -> bool {
    let (Some(a), Some(s)) = (doc.index_of(active), doc.index_of(source)) else {
        return false;
    };
    s < a && matches!(doc.features[s].kind, FeatureKind::Sketch(_))
}

/// Ziel einer Kopie: eine Skizzenkurve oder (bei Ecken, Konstruktionspunkten, dem Ursprung und
/// Schnittpunkten) ein fester Skizzenpunkt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyTarget {
    Curve(CurveId),
    Point(PointId),
}

/// Projizierte oder einbezogene Skizzengeometrie mit ihrer Herkunft; sie folgt ihr bei jeder
/// Neuberechnung. Geht der Bezug verloren, bleibt sie wie gespeichert, und das Skizzen-Feature
/// bekommt eine Warnung (Skizzen 6, wie Fusion). `piece` ist der Stückindex in einer Gruppe mit
/// derselben Herkunft (0 bei allen alten Arten, in der Datei dann weggelassen), `of` die beim
/// Anlegen gespeicherte Stückzahl der Gruppe (1 bei Einzelstücken und allen alten Arten, in der
/// Datei dann weggelassen). Vom Benutzer gelöschte Stücke fehlen in der Gruppe, zählen aber zu
/// `of`: Nur eine andere neue Stückzahl ergibt „Bezug passt nicht mehr“.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeCopy {
    pub target: CopyTarget,
    pub source: CopySource,
    pub piece: u32,
    pub of: u32,
}

impl EdgeCopy {
    /// Kopie auf die Kurve `curve` (Stück 0).
    pub fn new(curve: CurveId, source: CopySource) -> EdgeCopy {
        EdgeCopy {
            target: CopyTarget::Curve(curve),
            source,
            piece: 0,
            of: 1,
        }
    }

    /// Die Zielkurve; `None` bei einem Punkt als Ziel.
    pub fn curve(&self) -> Option<CurveId> {
        match self.target {
            CopyTarget::Curve(c) => Some(c),
            CopyTarget::Point(_) => None,
        }
    }

    /// Der Zielpunkt; `None` bei einer Kurve als Ziel.
    pub fn point(&self) -> Option<PointId> {
        match self.target {
            CopyTarget::Point(p) => Some(p),
            CopyTarget::Curve(_) => None,
        }
    }

    /// Die Kante, wenn die Herkunft eine Kante ist.
    pub fn edge(&self) -> Option<&EdgeRef> {
        match &self.source {
            CopySource::Edge(e) => Some(e),
            _ => None,
        }
    }
}

/// Formeln der Skizzenmaße: Abhängigkeit → Formeltext (Nebentabelle, Spec §4a.1). Der Wert in
/// der Abhängigkeit ist der zuletzt berechnete; Winkelformeln ergeben Grad, gespeichert wird
/// Bogenmaß.
pub type SketchFormulas = BTreeMap<ConstraintId, String>;

/// Formeln der Texthöhen (Skizzen 11b, Spec-Entscheidung 2): Text → Formeltext. Der Text hält
/// weiter den zuletzt berechneten Zahlenwert `height`.
pub type TextFormulas = BTreeMap<TextId, String>;

#[derive(Clone, Debug)]
pub struct SketchFeature {
    pub sketch: Sketch,
    pub plane: SketchPlane,
    pub copies: Vec<EdgeCopy>,
    /// Formeln der bestimmenden Maße (nur lebende, nicht anzeigende Maß-Abhängigkeiten, siehe
    /// [`SketchFeature::prune_formulas`]).
    pub formulas: SketchFormulas,
    /// Formeln der Texthöhen (nur lebende Texte, siehe [`SketchFeature::prune_formulas`]).
    pub text_formulas: TextFormulas,
}

impl SketchFeature {
    /// Entfernt Formeln an fehlenden, nicht maßgebenden (`!is_dimension()`) oder anzeigenden
    /// (`driven`) Abhängigkeiten und Höhenformeln gelöschter Texte; `true`, wenn sich etwas
    /// änderte.
    pub fn prune_formulas(&mut self) -> bool {
        let before = (self.formulas.len(), self.text_formulas.len());
        let sketch = &self.sketch;
        self.formulas.retain(|id, _| {
            sketch
                .constraint(*id)
                .is_some_and(|c| c.kind.is_dimension() && !c.driven)
        });
        self.text_formulas
            .retain(|id, _| sketch.text(*id).is_some());
        (self.formulas.len(), self.text_formulas.len()) != before
    }

    /// Löst die Verknüpfung der projizierten Kurve `curve` mit ihrer Herkunft: Die Kurve folgt
    /// dem Körper nicht mehr, ihre `Fixed`-Werte bleiben. `true`, wenn es einen Eintrag gab.
    pub fn break_link(&mut self, curve: CurveId) -> bool {
        self.break_link_target(CopyTarget::Curve(curve))
    }

    /// Wie [`SketchFeature::break_link`] für ein beliebiges Ziel (Kurve oder Punkt).
    pub fn break_link_target(&mut self, target: CopyTarget) -> bool {
        let before = self.copies.len();
        self.copies.retain(|c| c.target != target);
        self.copies.len() != before
    }

    /// Wie `==`, aber zwei getrennt gebaute Skizzen mit gleichem Inhalt sind gleich
    /// ([`Sketch::same_content`]).
    pub(crate) fn same_content(&self, other: &Self) -> bool {
        self.sketch.same_content(&other.sketch)
            && self.plane == other.plane
            && self.copies == other.copies
            && self.formulas == other.formulas
            && self.text_formulas == other.text_formulas
    }

    /// Entfernt Projektionen, deren Kurve in der Skizze nicht mehr lebt; `true`, wenn sich
    /// etwas änderte.
    pub fn prune_copies(&mut self) -> bool {
        let before = self.copies.len();
        let sketch = &self.sketch;
        self.copies.retain(|c| match c.target {
            CopyTarget::Curve(id) => sketch.curve(id).is_some(),
            CopyTarget::Point(id) => sketch.point_xyz(id).is_ok(),
        });
        self.copies.len() != before
    }
}

/// Gleich heißt: gleicher Stand der Skizze ([`Sketch::revision`]), gleicher Skizzenname (ändert
/// den Stand nicht, wird aber gespeichert), gleiche Ebene, gleiche Kantenkopien, gleiche
/// Formeltexte samt Höhenformeln (eine Formel ändert den Stand der Skizze nicht). Zwei getrennt gebaute Skizzen
/// mit gleichem Inhalt sind ungleich (vorsichtig: höchstens ein überflüssiger Schritt im Verlauf
/// oder eine Neuberechnung mehr).
impl PartialEq for SketchFeature {
    fn eq(&self, other: &Self) -> bool {
        self.sketch.revision() == other.sketch.revision()
            && self.sketch.name == other.sketch.name
            && self.plane == other.plane
            && self.copies == other.copies
            && self.formulas == other.formulas
            && self.text_formulas == other.text_formulas
    }
}

/// Art einer Verrundung (Maße in mm, Winkel in Grad, Positionen in Prozent der Kettenlänge).
#[derive(Clone, Debug, PartialEq)]
pub enum BlendArt {
    Rundung {
        radius: f64,
    },
    /// Punkte (Position in % der Kettenlänge, Radius), Positionen streng steigend.
    RundungVariabel {
        punkte: Vec<(f64, f64)>,
    },
    FaseGleich {
        abstand: f64,
    },
    /// Abstand auf Fläche 1 (Marke `EdgeRef.a`) und auf Fläche 2.
    FaseZwei {
        abstand1: f64,
        abstand2: f64,
    },
    /// Abstand auf Fläche 1 und Winkel der Fase zu Fläche 1.
    FaseWinkel {
        abstand: f64,
        winkel: f64,
    },
}

impl BlendArt {
    pub fn is_chamfer(&self) -> bool {
        matches!(
            self,
            BlendArt::FaseGleich { .. } | BlendArt::FaseZwei { .. } | BlendArt::FaseWinkel { .. }
        )
    }

    /// Bezeichnung der Feature-Art: „Rundung“ oder „Fase“.
    pub fn label(&self) -> String {
        if self.is_chamfer() {
            tr!("feature-label-chamfer")
        } else {
            tr!("feature-label-fillet")
        }
    }

    /// Ausführliche Bezeichnung für Eigenschaften und Fenster.
    pub fn kind_label(&self) -> String {
        match self {
            BlendArt::Rundung { .. } => tr!("feature-label-fillet"),
            BlendArt::RundungVariabel { .. } => tr!("feature-label-fillet-variable"),
            BlendArt::FaseGleich { .. } => tr!("feature-label-chamfer-equal"),
            BlendArt::FaseZwei { .. } => tr!("feature-label-chamfer-two"),
            BlendArt::FaseWinkel { .. } => tr!("feature-label-chamfer-angle"),
        }
    }

    /// Alle Zahlen (für die Bereichsprüfung).
    pub fn numbers(&self) -> Vec<f64> {
        match self {
            BlendArt::Rundung { radius } => vec![*radius],
            BlendArt::RundungVariabel { punkte } => {
                punkte.iter().flat_map(|(p, r)| [*p, *r]).collect()
            }
            BlendArt::FaseGleich { abstand } => vec![*abstand],
            BlendArt::FaseZwei { abstand1, abstand2 } => vec![*abstand1, *abstand2],
            BlendArt::FaseWinkel { abstand, winkel } => vec![*abstand, *winkel],
        }
    }

    /// Anfrage-Art des Kernels (Grad → Bogenmaß, Prozent → Anteil).
    pub fn kernel_kind(&self) -> BlendKind {
        match self {
            BlendArt::Rundung { radius } => BlendKind::Fillet { radius: *radius },
            BlendArt::RundungVariabel { punkte } => BlendKind::VariableFillet {
                points: punkte.iter().map(|(p, r)| (p / 100.0, *r)).collect(),
            },
            BlendArt::FaseGleich { abstand } => BlendKind::ChamferEqual { distance: *abstand },
            BlendArt::FaseZwei { abstand1, abstand2 } => BlendKind::ChamferTwo {
                distance1: *abstand1,
                distance2: *abstand2,
            },
            BlendArt::FaseWinkel { abstand, winkel } => BlendKind::ChamferAngle {
                distance: *abstand,
                angle: winkel.to_radians(),
            },
        }
    }
}

/// Gewählte Profile einer Extrusion oder Rotation.
#[derive(Clone, Debug, PartialEq)]
pub enum ProfileSel {
    /// Altes Profil `n` (bisherige Extraktion, nur aus alten Dateien und in Tests); beim
    /// Berechnen über [`Sketch::migrate_profile_index`] auf die heutigen Flächen umgerechnet.
    Index(usize),
    /// Verweise auf Flächen der Skizze ([`planora_sketch::ExtractedProfiles::find`]);
    /// nebeneinanderliegende Flächen ergeben einen Körper, getrennte je einen (wie Fusion).
    Refs(Vec<ProfileRef>),
    /// Ebene Körperflächen als Profil (Extrusion ab Format 35); `sketch` des Features trägt dann
    /// das Feature der ersten Fläche und dient nur als Abhängigkeit.
    Faces(Vec<FaceRef>),
    /// Kurven der Skizze (für „Dünn“, Extrusion ab Format 35).
    Curves(Vec<CurveId>),
}

/// Art eines Features mit seinen Parametern (Maße in Millimetern).
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "few features per document; holding the sketch directly keeps the interface simple"
)]
pub enum FeatureKind {
    Sketch(SketchFeature),
    Box {
        size: DVec3,
        origin: DVec3,
    },
    Cylinder {
        radius: f64,
        height: f64,
        origin: DVec3,
    },
    Sphere {
        radius: f64,
        origin: DVec3,
    },
    Cone {
        radius: f64,
        height: f64,
        origin: DVec3,
    },
    Extrude {
        sketch: FeatureId,
        profiles: ProfileSel,
        height: f64,
        /// Verjüngungswinkel in Grad (wie Fusion: positiv = Querschnitt wächst), Vorgabe 0.
        taper: f64,
        /// Start, Grenztypen, Richtung, Dünn, Operation und Körper (TP 5a); `None` = alles
        /// auf der Vorgabe (eine Seite, Abstand, neuer Körper).
        options: Option<Box<ExtrudeOptions>>,
    },
    Revolve {
        sketch: FeatureId,
        profiles: ProfileSel,
        /// Drehachse als Skizzenlinie der Profilskizze; bei `options.axis` ein Platzhalter
        /// (`CurveId::from_index(0)`), der dann nicht als Abhängigkeit zählt.
        axis: CurveId,
        /// Achse, Grenztypen, Richtung, Operation und Körper (TP 5b); `None` = alles auf der
        /// Vorgabe (volle Drehung, neuer Körper).
        options: Option<Box<RevolveOptions>>,
    },
    Boolean {
        target: BodyRef,
        tool: BodyRef,
        op: BoolOp,
    },
    Move {
        body: BodyRef,
        delta: DVec3,
    },
    /// Körper bewegen (TP 9): ersetzt jeden Körper; Ergebnis `i` gehört zu `bodies[i]`.
    MoveBodies(crate::placement::BodyMove),
    /// Körper skalieren (TP 9): ersetzt jeden Körper; Ergebnis `i` gehört zu `bodies[i]`.
    ScaleBodies(crate::body_scale::BodyScale),
    /// Körper kopieren/einfügen (TP 9): Ergebnis `i` ist die Kopie von `items[i]`; die Originale
    /// bleiben stehen.
    CopyBodies(crate::body_copy::BodyCopy),
    /// Rechteckige oder runde Anordnung (TP 12): Ergebnisse sind die Kopien, die Originale bleiben.
    Pattern(Box<crate::pattern::step::PatternStep>),
    /// Spiegeln (TP 12): wie [`FeatureKind::Pattern`], mit „Verbinden“ ersetzt es die Originale.
    Mirror(Box<crate::pattern::mirror::MirrorStep>),
    /// Körper entfernen (TP 9): verbraucht den Körper und erzeugt keinen.
    RemoveBody {
        body: BodyRef,
    },
    /// Rundung oder Fase an Kanten eines Körpers; ersetzt den Körper (wie Verschieben).
    Verrunden {
        body: BodyRef,
        edges: Vec<EdgeRef>,
        art: BlendArt,
        tangentenkette: bool,
    },
    /// Schale (TP 13): höhlt Körper aus und ersetzt sie.
    Shell(crate::shell::ShellSpec),
    /// Fläche versetzen (TP 13 Etappe 2).
    OffsetFaces(crate::face_edit::OffsetFacesSpec),
    /// Flächen verschieben (TP 13).
    MoveFaces(crate::face_move::MoveFacesSpec),
    /// Fläche ersetzen (TP 13 Etappe 2).
    ReplaceFaces(crate::face_edit::ReplaceFacesSpec),
    /// Kombinieren (TP 13 Etappe 3).
    Combine(crate::combine_step::CombineSpec),
    /// Körper teilen (TP 13 Etappe 3).
    SplitBody(crate::split::SplitBodySpec),
    /// Fläche teilen (TP 13 Etappe 3).
    SplitFace(crate::split::SplitFaceSpec),
    /// Silhouette geteilt (TP 13 Etappe 3).
    SilhouetteSplit(crate::split::SilhouetteSpec),
    /// Verjüngung (TP 13 Etappe 4).
    Taper(crate::taper::TaperSpec),
    /// Eingelesenes Netz („Netz-Körper“, Spec §6, Plan P10): Verweis in die Netztabelle des
    /// Dokuments und Lage (erst skalieren, dann drehen, dann verschieben). Erzeugt keinen
    /// Kernel-Körper.
    MeshBody {
        mesh: MeshId,
        offset: DVec3,
        rotation: DQuat,
        scale: f64,
    },
    /// Eingelesener exakter Körper („STEP-Körper“, Plan P6): Verweis in die Formtabelle des
    /// Dokuments; keine Zahlenfelder, keine Lage (Verschieben über das Verschieben-Feature).
    StepBody {
        shape: StepShapeId,
    },
    /// Konstruktionsebene (Skizzen 6): erzeugt keinen Körper, nur ein Koordinatensystem.
    Plane(crate::planes::PlaneFeature),
    /// Konstruktionsachse (TP 5c): erzeugt keinen Körper, nur eine Gerade.
    Axis(crate::axes::AxisFeature),
    /// Konstruktionspunkt (TP 7 E2): erzeugt keinen Körper, nur einen Punkt.
    Point(crate::points::PointFeature),
    /// Benutzerkoordinatensystem (TP 7 E3): erzeugt keinen Körper, nur ein Koordinatensystem.
    Ucs(crate::ucs::UcsFeature),
    /// Leinwand (Skizzen 9): Bild als Zeichenhilfe auf einem Träger; erzeugt keinen Körper.
    Canvas(crate::canvas::CanvasFeature),
    /// Körper eines Plug-ins (Etappe 6): Bauanleitung, Besitzer und Nutzer-Überschreibungen;
    /// STEP-Form und Netz stehen in den Tabellen des Dokuments.
    PluginBody(Box<crate::plugin_bodies::PluginBody>),
    /// Bohrung (TP 11): zieht je Punkt einen Drehkörper von den beteiligten Körpern ab.
    Hole(Box<crate::hole::HoleFeature>),
    /// Gewinde an zylindrischen Flächen (TP 11).
    Thread(Box<crate::thread::ThreadFeature>),
}

impl FeatureKind {
    /// Bezeichnung (in der Sprache des Programms) der Feature-Art für die Oberfläche.
    pub fn label(&self) -> String {
        match self {
            FeatureKind::Sketch(_) => tr!("feature-label-sketch"),
            FeatureKind::Box { .. } => tr!("feature-label-box"),
            FeatureKind::Cylinder { .. } => tr!("feature-label-cylinder"),
            FeatureKind::Sphere { .. } => tr!("feature-label-sphere"),
            FeatureKind::Cone { .. } => tr!("feature-label-cone"),
            FeatureKind::Extrude { .. } => tr!("feature-label-extrude"),
            FeatureKind::Revolve { .. } => tr!("feature-label-revolve"),
            FeatureKind::Boolean { .. } => tr!("feature-label-boolean"),
            FeatureKind::Move { .. } => tr!("feature-label-move"),
            FeatureKind::MoveBodies(m) => m.motion.label(),
            FeatureKind::ScaleBodies(_) => tr!("feature-label-scale"),
            FeatureKind::CopyBodies(_) => tr!("feature-label-copy-bodies"),
            FeatureKind::Pattern(p) => p.label(),
            FeatureKind::Mirror(_) => tr!("feature-label-mirror"),
            FeatureKind::RemoveBody { .. } => tr!("feature-label-remove-body"),
            FeatureKind::Verrunden { art, .. } => art.label(),
            FeatureKind::Shell(_) => tr!("feature-label-shell"),
            FeatureKind::OffsetFaces(_) => tr!("feature-label-offset-faces"),
            FeatureKind::MoveFaces(s) => s.motion.label(),
            FeatureKind::ReplaceFaces(_) => tr!("feature-label-replace-faces"),
            FeatureKind::Combine(_) => tr!("feature-label-combine"),
            FeatureKind::SplitBody(_) => tr!("feature-label-split-body"),
            FeatureKind::SplitFace(_) => tr!("feature-label-split-face"),
            FeatureKind::Taper(_) => tr!("feature-label-taper"),
            FeatureKind::SilhouetteSplit(_) => tr!("feature-label-silhouette-split"),
            FeatureKind::MeshBody { .. } => tr!("feature-label-mesh"),
            FeatureKind::StepBody { .. } => tr!("feature-label-step"),
            FeatureKind::Plane(_) => tr!("feature-label-plane"),
            FeatureKind::Axis(_) => tr!("feature-label-axis"),
            FeatureKind::Point(_) => tr!("feature-label-point"),
            FeatureKind::Ucs(_) => tr!("feature-label-ucs"),
            FeatureKind::Canvas(_) => tr!("feature-label-canvas"),
            FeatureKind::PluginBody(_) => tr!("feature-label-plugin-body"),
            FeatureKind::Hole(_) => tr!("feature-label-hole"),
            FeatureKind::Thread(_) => tr!("feature-label-thread"),
        }
    }

    /// Die harten Bezüge: alle Features, auf die dieses verweist und ohne die es nicht
    /// bestehen kann; aufsteigend sortiert, ohne Doppelte. Bei Skizzen nur die Herkunft der
    /// Skizzenebene (Fläche, Konstruktionsebene); die Herkunft der Kopien ist ein schwacher
    /// Bezug ([`FeatureKind::weak_dependencies`], Skizzen 11a A5).
    pub fn dependencies(&self) -> Vec<FeatureId> {
        let mut deps = match self {
            FeatureKind::Sketch(s) => match &s.plane {
                SketchPlane::Standard(_) => Vec::new(),
                SketchPlane::OnFace(r) => vec![FeatureId(r.origin)],
                SketchPlane::OnPlane(id) | SketchPlane::OnUcs(id, _) => vec![*id],
            },
            FeatureKind::Box { .. }
            | FeatureKind::Cylinder { .. }
            | FeatureKind::Sphere { .. }
            | FeatureKind::Cone { .. }
            | FeatureKind::MeshBody { .. }
            | FeatureKind::StepBody { .. }
            | FeatureKind::PluginBody(_) => Vec::new(),
            FeatureKind::Extrude {
                sketch,
                profiles,
                options,
                ..
            } => {
                let mut d = vec![*sketch];
                if let ProfileSel::Faces(faces) = profiles {
                    d.extend(faces.iter().map(|f| FeatureId(f.origin)));
                }
                if let Some(o) = options {
                    o.dependencies(&mut d);
                }
                d
            }
            FeatureKind::Revolve {
                sketch,
                profiles,
                options,
                ..
            } => {
                let mut d = vec![*sketch];
                if let ProfileSel::Faces(faces) = profiles {
                    d.extend(faces.iter().map(|f| FeatureId(f.origin)));
                }
                if let Some(o) = options {
                    o.dependencies(&mut d);
                }
                d
            }
            FeatureKind::Boolean { target, tool, .. } => vec![target.feature, tool.feature],
            FeatureKind::Move { body, .. } | FeatureKind::RemoveBody { body } => {
                vec![body.feature]
            }
            FeatureKind::CopyBodies(c) => c.bodies().map(|b| b.feature).collect(),
            FeatureKind::Pattern(p) => p.dependencies(),
            FeatureKind::Mirror(m) => m.dependencies(),
            FeatureKind::MoveBodies(m) => {
                let mut d = m.motion.dependencies();
                d.extend(m.bodies.iter().map(|b| b.feature));
                d
            }
            FeatureKind::ScaleBodies(s) => s.dependencies(),
            FeatureKind::Verrunden { body, edges, .. } => {
                let mut d = vec![body.feature];
                for e in edges {
                    d.push(FeatureId(e.a.origin));
                    d.push(FeatureId(e.b.origin));
                }
                d
            }
            FeatureKind::Shell(s) => s.dependencies(),
            FeatureKind::OffsetFaces(s) => crate::face_edit::pick_dependencies(&s.picks),
            FeatureKind::Thread(t) => crate::face_edit::pick_dependencies(&t.picks),
            FeatureKind::MoveFaces(s) => s.dependencies(),
            FeatureKind::ReplaceFaces(s) => s.dependencies(),
            FeatureKind::Combine(s) => s.bodies().iter().map(|b| b.feature).collect(),
            FeatureKind::SplitBody(s) => s.dependencies(),
            FeatureKind::SplitFace(s) => s.dependencies(),
            FeatureKind::Taper(s) => s.dependencies(),
            FeatureKind::SilhouetteSplit(s) => s.dependencies(),
            FeatureKind::Plane(p) => p.dependencies(),
            FeatureKind::Axis(a) => a.dependencies(),
            FeatureKind::Point(p) => p.dependencies(),
            FeatureKind::Ucs(u) => u.dependencies(),
            FeatureKind::Canvas(c) => c.dependencies(),
            FeatureKind::Hole(h) => h.dependencies(),
        };
        // Eine Kopie von Konstruktionsgeometrie steht für ihren Schritt.
        deps.iter_mut().for_each(|d| *d = d.owner());
        deps.sort();
        deps.dedup();
        deps
    }

    /// Die schwachen Bezüge (Skizzen 11a A5): bei Skizzen die Herkunft aller Kopien
    /// (Projektion, Schnitt, Silhouette, einbezogene 3D-Geometrie, „Auf Fläche projizieren“,
    /// Schnittkurve), aufsteigend sortiert, ohne Doppelte; sonst leer. Fehlt die Quelle, steht sie
    /// hinter dem Feature, ist sie unterdrückt oder fehlerhaft, ist der Bezug verloren (Warnung,
    /// die Kurve bleibt stehen), kein Fehler. Dazu die Konstruktionspunkte und -achsen der
    /// Herkunft ([`CopySource::weak_sources`]); die Quellskizzen ([`CopySource::loose_origins`])
    /// gehören nicht dazu.
    pub fn weak_dependencies(&self) -> Vec<FeatureId> {
        let FeatureKind::Sketch(s) = self else {
            return Vec::new();
        };
        let mut deps: Vec<FeatureId> = s
            .copies
            .iter()
            .flat_map(|c| {
                let mut d = c.source.origins();
                d.extend(c.source.weak_sources());
                d
            })
            .map(FeatureId::owner)
            .collect();
        deps.sort();
        deps.dedup();
        deps
    }

    /// Harte und schwache Bezüge zusammen ([`FeatureKind::dependencies`] und
    /// [`FeatureKind::weak_dependencies`]); aufsteigend sortiert, ohne Doppelte. Für Hervorhebung
    /// und Sperren im Verlauf.
    pub fn all_dependencies(&self) -> Vec<FeatureId> {
        let mut deps = self.dependencies();
        deps.extend(self.weak_dependencies());
        deps.sort();
        deps.dedup();
        deps
    }

    /// Körper, die diese Art verbraucht (ersetzt): Ziel und Werkzeug einer Booleschen
    /// Operation, die Körper von Verschieben, Maßstab, Verrunden und Entfernen. Grundlage der
    /// Sichtbarkeit und der Körperspitzen ([`Document::body_tips`]). Eine Extrusion mit Operation
    /// verbraucht Körper erst nach ihrer Berechnung; das liefert [`Document::consumed_by`], hier
    /// ist sie leer.
    pub fn consumed_bodies(&self) -> Vec<BodyRef> {
        match self {
            FeatureKind::Boolean { target, tool, .. } => vec![*target, *tool],
            FeatureKind::Move { body, .. }
            | FeatureKind::Verrunden { body, .. }
            | FeatureKind::RemoveBody { body } => vec![*body],
            FeatureKind::MoveBodies(m) => m.bodies.clone(),
            FeatureKind::ScaleBodies(s) => s.bodies.clone(),
            FeatureKind::Shell(s) => s.bodies(),
            FeatureKind::OffsetFaces(s) => crate::face_edit::pick_bodies(&s.picks),
            FeatureKind::Thread(t) => crate::face_edit::pick_bodies(&t.picks),
            FeatureKind::MoveFaces(s) => crate::face_edit::pick_bodies(&s.picks),
            FeatureKind::ReplaceFaces(s) => crate::face_edit::pick_bodies(&s.picks),
            FeatureKind::Combine(s) => s.consumed(),
            FeatureKind::Mirror(m) if m.join => m.objects.bodies().to_vec(),
            FeatureKind::SplitBody(s) => s.bodies.clone(),
            FeatureKind::SplitFace(s) => crate::face_edit::pick_bodies(&s.faces),
            FeatureKind::Taper(s) => crate::face_edit::pick_bodies(&s.picks),
            FeatureKind::SilhouetteSplit(s) => vec![s.body],
            FeatureKind::Sketch(_)
            | FeatureKind::Box { .. }
            | FeatureKind::Cylinder { .. }
            | FeatureKind::Sphere { .. }
            | FeatureKind::Cone { .. }
            | FeatureKind::Extrude { .. }
            | FeatureKind::Revolve { .. }
            | FeatureKind::CopyBodies(_)
            | FeatureKind::Pattern(_)
            | FeatureKind::Mirror(_)
            | FeatureKind::MeshBody { .. }
            | FeatureKind::StepBody { .. }
            | FeatureKind::PluginBody(_)
            | FeatureKind::Plane(_)
            | FeatureKind::Axis(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
            | FeatureKind::Canvas(_)
            | FeatureKind::Hole(_) => Vec::new(),
        }
    }

    /// Der Körper, dessen Name und Kennung das Ergebnis `index` trägt (Verschieben,
    /// Maßstab, Verrunden).
    /// `None`, wenn die Art keinen Körper unverändert fortführt (auch eine Kopie ist ein neuer
    /// Körper); Boolesche Operationen,
    /// Operationen von Extrusion und Drehung, die Bohrung, die Schale und die Flächenschritte haben eigene Regeln
    /// ([`Document::body_key`]).
    /// Diese trennen auch Stücke ab und hängen spätere Bezüge erst nach ihrer Rechnung um.
    pub fn carried_body(&self, index: usize) -> Option<BodyRef> {
        match self {
            FeatureKind::Move { body, .. } | FeatureKind::Verrunden { body, .. } => Some(*body),
            FeatureKind::MoveBodies(m) => m.bodies.get(index).copied(),
            FeatureKind::ScaleBodies(s) => s.bodies.get(index).copied(),
            FeatureKind::Sketch(_)
            | FeatureKind::Box { .. }
            | FeatureKind::Cylinder { .. }
            | FeatureKind::Sphere { .. }
            | FeatureKind::Cone { .. }
            | FeatureKind::Extrude { .. }
            | FeatureKind::Revolve { .. }
            | FeatureKind::Boolean { .. }
            | FeatureKind::CopyBodies(_)
            | FeatureKind::Pattern(_)
            | FeatureKind::Mirror(_)
            | FeatureKind::RemoveBody { .. }
            | FeatureKind::Shell(_)
            | FeatureKind::OffsetFaces(_)
            | FeatureKind::MoveFaces(_)
            | FeatureKind::ReplaceFaces(_)
            | FeatureKind::Taper(_)
            | FeatureKind::Thread(_)
            | FeatureKind::Combine(_)
            | FeatureKind::SplitBody(_)
            | FeatureKind::SplitFace(_)
            | FeatureKind::SilhouetteSplit(_)
            | FeatureKind::MeshBody { .. }
            | FeatureKind::StepBody { .. }
            | FeatureKind::PluginBody(_)
            | FeatureKind::Plane(_)
            | FeatureKind::Axis(_)
            | FeatureKind::Point(_)
            | FeatureKind::Ucs(_)
            | FeatureKind::Canvas(_)
            | FeatureKind::Hole(_) => None,
        }
    }

    /// Eine Extrusion oder Drehung mit Verbinden, Ausschneiden oder Schnittmenge (Spec §6): Sie
    /// verrechnet ihre Werkzeuge mit vorhandenen Körpern und ersetzt diese. Ebenso die Schale:
    /// Auch sie hat einen Platz je beteiligtem Körper und feste Kennungen für weitere Stücke.
    pub fn combines_bodies(&self) -> bool {
        matches!(
            self,
            FeatureKind::Shell(_)
                | FeatureKind::Pattern(_)
                | FeatureKind::Mirror(_)
                | FeatureKind::OffsetFaces(_)
                | FeatureKind::MoveFaces(_)
                | FeatureKind::ReplaceFaces(_)
                | FeatureKind::Taper(_)
                | FeatureKind::Thread(_)
                | FeatureKind::Combine(_)
                | FeatureKind::SplitBody(_)
                | FeatureKind::SplitFace(_)
                | FeatureKind::SilhouetteSplit(_)
        ) || self.combine_data().is_some()
    }

    /// Operation und Beteiligte einer Extrusion oder eines Drehens mit Operation ≠ „Neuer
    /// Körper“ (TP 5b); sonst `None`.
    pub fn combine_data(
        &self,
    ) -> Option<(
        crate::extrude_options::BodyOp,
        &crate::extrude_options::Participants,
    )> {
        use crate::extrude_options::BodyOp;
        match self {
            FeatureKind::Extrude {
                options: Some(o), ..
            } if o.op != BodyOp::NewBody => Some((o.op, &o.participants)),
            FeatureKind::Revolve {
                options: Some(o), ..
            } if o.op != BodyOp::NewBody => Some((o.op, &o.participants)),
            FeatureKind::Hole(h) => Some((BodyOp::Cut, &h.participants)),
            _ => None,
        }
    }

    /// Form der Formtabelle, auf die das Feature verweist (STEP-Körper und Plug-in-Körper
    /// `step`).
    pub fn step_shape_ref(&self) -> Option<StepShapeId> {
        match self {
            FeatureKind::StepBody { shape } => Some(*shape),
            FeatureKind::PluginBody(b) => match &b.recipe {
                PluginRecipe::Step { shape, .. } => Some(*shape),
                _ => None,
            },
            _ => None,
        }
    }

    /// Netz der Netztabelle (Netz-Körper und Plug-in-Körper `mesh`).
    pub fn mesh_ref(&self) -> Option<MeshId> {
        match self {
            FeatureKind::MeshBody { mesh, .. } => Some(*mesh),
            FeatureKind::PluginBody(b) => match &b.recipe {
                PluginRecipe::Mesh { mesh, .. } => Some(*mesh),
                _ => None,
            },
            _ => None,
        }
    }

    /// Lage eines Netz-Körpers (auch eines Plug-in-Körpers `mesh`); `None` für alle anderen Arten.
    pub fn mesh_transform(&self) -> Option<MeshTransform> {
        match self {
            // Wirksame Lage: die des Nutzers, sonst die der Bauanleitung (Ruling 20).
            FeatureKind::PluginBody(b) => b.mesh_pose().map(|p| MeshTransform {
                offset: p.offset,
                rotation: p.rotation,
                scale: 1.0,
            }),
            FeatureKind::MeshBody {
                offset,
                rotation,
                scale,
                ..
            } => Some(MeshTransform {
                offset: *offset,
                rotation: *rotation,
                scale: *scale,
            }),
            _ => None,
        }
    }

    /// Schreibt die Lage `t` in einen Netz-Körper; bei einem Plug-in-Netzkörper wird sie die
    /// Lage des Nutzers (Ruling 20, ohne Maßstab: den lehnt der Aufrufer vorher ab). `false` für
    /// alle anderen Arten.
    pub fn set_mesh_transform(&mut self, t: MeshTransform) -> bool {
        match self {
            FeatureKind::MeshBody {
                offset,
                rotation,
                scale,
                ..
            } => {
                (*offset, *rotation, *scale) = (t.offset, t.rotation, t.scale);
                true
            }
            FeatureKind::PluginBody(b) if b.mesh_pose().is_some() => {
                b.user_pose = Some(crate::plugin_bodies::UserPose {
                    offset: t.offset,
                    rotation: t.rotation,
                });
                true
            }
            _ => false,
        }
    }
}

/// Zustand eines Features nach der letzten Neuberechnung.
#[derive(Clone, Debug, PartialEq)]
pub enum FeatureStatus {
    Ok,
    Error(String),
    Skipped(String),
    Suppressed,
    NotComputed,
}

/// Zwischengespeichertes Ergebnis eines Features.
#[derive(Clone, Debug)]
pub(crate) struct FeatureResult {
    pub(crate) bodies: Vec<Solid>,
    pub(crate) sketch: Option<Sketch>,
    /// Ergebnisstand; ändert sich, wenn sich die Körper ändern.
    pub(crate) result_version: u64,
    /// Schlüssel der Eingaben (eigene Version und Ergebnisstände der Abhängigkeiten).
    pub(crate) key: Vec<u64>,
    /// Warnung der Berechnung (siehe [`Feature::warning`]).
    pub(crate) warning: Option<String>,
    /// Ziele der Kopien mit verlorenem Bezug (siehe [`Feature::lost_projections`]).
    pub(crate) lost: Vec<CopyTarget>,
    /// Voll bestimmte, nicht leere Skizze (siehe [`Feature::sketch_locked`]).
    pub(crate) locked: bool,
    /// Koordinatensystem einer Konstruktionsebene (siehe [`Document::plane_frame`]).
    pub(crate) plane: Option<Frame>,
    /// Rechteck einer Konstruktionsebene (siehe [`Document::plane_extent`]).
    pub(crate) extent: Option<crate::plane_extent::PlaneExtent>,
    /// Gerade einer Konstruktionsachse (siehe [`Document::axis_line`]).
    pub(crate) axis: Option<crate::axes::AxisLine>,
    /// Lage eines Konstruktionspunkts (siehe [`Document::point_pos`]).
    pub(crate) point: Option<DVec3>,
    /// Kopien von Konstruktionsgeometrie ([`Document::construction_copies`]).
    pub(crate) placed: Vec<crate::pattern::construct::ConstructionCopy>,
    /// Koordinatensystem eines Benutzerkoordinatensystems (siehe [`Document::ucs_frame`]).
    pub(crate) ucs: Option<Frame>,
    /// Koordinatensystem des Trägers einer Leinwand (siehe [`Document::canvas_frame`]); bei
    /// verlorener Fläche die letzte Lage.
    pub(crate) canvas: Option<Frame>,
    /// Extrusion mit Verbinden, Ausschneiden oder Schnittmenge (TP 5a, Spec §6.1): Ergebnis `i`
    /// gehört zum beteiligten Körper `participants[i]` (Kennung und Namen folgen ihm); weitere
    /// Ergebnisse sind neue Körper. Sonst leer.
    pub(crate) participants: Vec<BodyRef>,
    /// Beim Verbinden in ein anderes Ergebnis aufgegangene oder beim Ausschneiden ganz
    /// entfernte Beteiligte (ohne eigenen Platz); verbraucht wie `participants`.
    pub(crate) absorbed: Vec<BodyRef>,
    /// Platz der Vereinigung beim Verbinden (dorthin folgen Bezüge auf `absorbed`).
    pub(crate) joined: Option<usize>,
    /// Verbinden mehrere Kopien je ihre eigenen Körper: zu jedem Eintrag von `absorbed` der Platz
    /// seiner Vereinigung (M-E3). Leer: Alle gehen in `joined` auf.
    pub(crate) heirs: Vec<Option<usize>>,
    /// Feste Kennungen der neuen Körper hinter den Plätzen (abgetrennte Stücke).
    pub(crate) piece_keys: Vec<planora_drawing::parts::BodyKey>,
    /// Anordnung oder Spiegeln von Arbeitsschritten: zu jeder Kennung der Körper, dessen Namen
    /// und Farbe der neue übernimmt. Sonst leer.
    pub(crate) piece_sources: Vec<Option<BodyRef>>,
    /// Gewindestücke des Schritts „Gewinde“ ([`crate::cosmetic_threads`]).
    pub(crate) threads: Vec<crate::thread::ThreadMark>,
}

impl FeatureResult {
    /// Platz der Vereinigung, in der der beteiligte Körper `r` aufging.
    pub(crate) fn heir_of(&self, r: BodyRef) -> Option<usize> {
        let n = self.absorbed.iter().position(|a| *a == r);
        let own = n.and_then(|n| self.heirs.get(n).copied().flatten());
        own.or(self.joined)
    }
}

/// Eine fehlgeschlagene Berechnung.
#[derive(Clone, Debug)]
pub(crate) struct Failed {
    /// Schlüssel der Eingaben.
    pub(crate) key: Vec<u64>,
    pub(crate) message: String,
    /// Bei einer Bohrung das Feld dahinter und die Meldung ohne Einleitung.
    pub(crate) hole: Option<(crate::HoleFault, String)>,
}

#[derive(Clone, Debug)]
pub struct Feature {
    pub id: FeatureId,
    pub name: String,
    pub suppressed: bool,
    pub kind: FeatureKind,
    pub status: FeatureStatus,
    /// Wird bei jeder Änderung der Parameter erhöht (auch wenn eine Formel einen neuen Wert
    /// ergibt).
    pub(crate) version: u64,
    pub(crate) result: Option<FeatureResult>,
    /// Die zuletzt fehlgeschlagene Berechnung. Bei gleichen Eingaben wird der Fehler übernommen
    /// statt erneut gerechnet.
    pub(crate) failed: Option<Failed>,
    /// Formeln der Zahlenfelder (Nebentabelle, Spec §4a.1); die Felder in `kind` tragen den
    /// zuletzt berechneten Wert.
    pub(crate) formulas: crate::formulas::Formulas,
    /// Erster Formelfehler nach dem letzten Auswertungsdurchgang; ergibt den Status `Error`.
    pub(crate) issue: Option<crate::formulas::FormulaIssue>,
    /// Warnung der letzten Berechnung bei Status `Ok` (etwa verlorene Bezüge projizierter
    /// Skizzenkurven); wird nur gerechnet, nicht gespeichert und zählt nicht zum Stand.
    pub(crate) warning: Option<String>,
    /// Je Körperbezug der Art die Kennung (`body_key`) bei der letzten gelungenen Berechnung
    /// (Spec §6.1, [`Document::follow_body_keys`]). Bei einem Fehler behalten, damit ein
    /// verlorener Bezug nicht später still weiterrechnet; die Einträge für Bezüge auf eine
    /// Extrusion mit Operation stehen im Bild und in der Datei (Rückgängig, Laden).
    pub(crate) body_keys: Vec<(BodyRef, planora_drawing::parts::BodyKey)>,
}

impl Feature {
    /// Die Formeln der Zahlenfelder (Feld → Formeltext).
    pub fn formulas(&self) -> &crate::formulas::Formulas {
        &self.formulas
    }

    /// Scheitert die Bohrung an einem ihrer Felder: woran, und die Meldung ohne Einleitung.
    pub fn hole_fault(&self) -> Option<(crate::HoleFault, &str)> {
        let failed = self.failed.as_ref()?;
        let (fault, detail) = failed.hole.as_ref()?;
        let current = matches!(&self.status, FeatureStatus::Error(m) if *m == failed.message);
        current.then_some((*fault, detail.as_str()))
    }

    /// Warnung der letzten Berechnung (nur bei Status `Ok`), etwa verlorene Bezüge projizierter
    /// Skizzenkurven.
    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// Ziele der Kopien einer Skizze, deren Bezug bei der letzten Berechnung verloren war (die
    /// Kurven der Warnung „verlorene Projektion“), in der Reihenfolge der Kopien; leer ohne
    /// Ergebnis und für andere Features.
    pub fn lost_projections(&self) -> &[CopyTarget] {
        self.result.as_ref().map_or(&[], |r| r.lost.as_slice())
    }

    /// Ist die Skizze nach der letzten Berechnung voll bestimmt (und nicht leer)? Das rote
    /// Schloss im Browser (Skizzen 11a, A4); `false` für andere Features und ohne Ergebnis.
    pub fn sketch_locked(&self) -> bool {
        matches!(self.kind, FeatureKind::Sketch(_))
            && self.result.as_ref().is_some_and(|r| r.locked)
    }

    /// Stand der Parameter (und der Unterdrückung); ändert sich bei jeder solchen Änderung.
    /// Dialoge erkennen daran, dass ihre Kopie veraltet ist.
    pub fn version(&self) -> u64 {
        self.version
    }
}

/// Geordnete Liste der Features mit Rückrollmarker.
#[derive(Clone, Debug)]
pub struct Document {
    pub(crate) features: Vec<Feature>,
    /// Anzahl der aktiven Features von vorn; Features ab diesem Index sind zurückgestellt.
    pub(crate) marker: usize,
    /// Nächste zu vergebende Feature-Id (beginnt bei 1, da 0 „nicht zugewiesen“ bedeutet).
    pub(crate) next_id: u64,
    /// Zähler für Feature-Versionen und Ergebnisstände (beginnt bei 1; 0 heißt „kein Ergebnis“).
    pub(crate) next_version: u64,
    pub(crate) kernel: AnalyticKernel,
    /// Solange wahr, rechnet [`Document::recompute`] nicht: ein Schritt mit vielen Änderungen
    /// ([`Document::apply_plugin_bodies`]) rechnet am Ende einmal. Gehört nicht zum Zustand.
    pub(crate) defer_recompute: bool,
    /// Der eben eingefügte oder bearbeitete Schritt: Gleich nach seiner Berechnung hängen die
    /// Körperbezüge dahinter um ([`Document::rewire_combined_consumers`]). Nur während dieser
    /// einen Rechnung gesetzt, gehört nicht zum Zustand.
    pub(crate) rewire_after: Option<FeatureId>,
    /// Zurückgestellte Verbund-Bauten und die Körper eines Vorbaus
    /// ([`Document::set_defer_compound_builds`]). Gehört nicht zum Zustand.
    pub(crate) compound_builds: crate::plugin_bodies::CompoundBuilds,
    /// Sehnentoleranz der Tessellierung für die Volumenprobe Boolescher Operationen.
    pub(crate) chord_tolerance: f64,
    /// Zähler der öffentlichen Änderungen (siehe [`Document::edit_count`]).
    pub(crate) edits: u64,
    /// Netze der Netz-Körper (Plan P11); mehrere Features können dasselbe Netz benutzen.
    pub(crate) meshes: BTreeMap<MeshId, Arc<ExchangeMesh>>,
    /// Nächste zu vergebende Netz-Kennung (beginnt bei 1).
    pub(crate) next_mesh: u64,
    /// Formen der STEP-Körper (normalisierter Text, einmal gebauter Körper).
    pub(crate) step_shapes: BTreeMap<StepShapeId, Arc<StepShape>>,
    /// Nächste zu vergebende Form-Kennung (beginnt bei 1).
    pub(crate) next_step_shape: u64,
    /// Bilder der Leinwände (Skizzen 9); mehrere Leinwände können dasselbe Bild benutzen.
    pub(crate) images: BTreeMap<crate::canvas::ImageId, Arc<crate::canvas::CanvasImage>>,
    /// Nächste zu vergebende Bildkennung (beginnt bei 1).
    pub(crate) next_image: u64,
    /// Zeichnungen des Dokuments (Teilprojekt 11).
    pub(crate) drawings: Vec<planora_drawing::Drawing>,
    /// Nächste zu vergebende Zeichnungskennung (beginnt bei 1).
    pub(crate) next_drawing: u64,
    /// Zähler der Änderungen an Zeichnungen (zählt zu [`Document::edit_count`], nicht zu
    /// [`Document::model_edit_count`]).
    pub(crate) drawing_edits: u64,
    /// Zähler der Änderungen an Plug-in-Abschnitten (zählt nur zu [`Document::edit_count`]: ein
    /// Abschnitt ändert weder Körper noch Zeichnungen, ihre Zwischenspeicher bleiben gültig).
    pub(crate) section_edits: u64,
    /// Projektangaben für das Schriftfeld (Teilprojekt 3c-1); `None`, bis eine Zeichnung mit
    /// Datum und Benutzer angelegt wurde.
    pub(crate) project_info: Option<planora_drawing::sheet_info::ProjectInfo>,
    /// Eigene Texte der Stücklistenzeilen, nach Körperkennung (Teilprojekt 3c-2); zählt wie die
    /// Zeichnungen zu [`Document::edit_count`], nicht zu [`Document::model_edit_count`].
    pub(crate) parts_overrides: BTreeMap<planora_drawing::BodyKey, planora_drawing::RowOverride>,
    /// Physikalisches Material (Zuweisung, Standard, Kopien, Analysen); zählt wie die
    /// Stücklistentexte zu [`Document::edit_count`], nicht zum Modell.
    pub(crate) materials: crate::materials::DocMaterials,
    /// Erscheinungsbild-Überschreibungen je Körper und Fläche (Erscheinungsbild §9); zählt wie
    /// das Material nicht zum Modell.
    pub(crate) appearances: crate::appearances::DocAppearances,
    /// Was im Browser ausgeblendet ist (zählt nicht zum Modell).
    pub(crate) visibility: crate::visibility::Visibility,
    /// Anzeigeschalter je Skizze (Skizzen 12); nur Abweichungen von der Vorgabe.
    pub(crate) sketch_display:
        std::collections::BTreeMap<FeatureId, crate::sketch_display::SketchDisplay>,
    /// Skizzengruppen im Browser (Skizzen 11b; zählt nicht zum Modell).
    pub(crate) sketch_groups: crate::sketch_groups::SketchGroups,
    /// Gruppen der Zeitleiste (Spec Zeitleiste wie Fusion §5.3; zählt nicht zum Modell).
    pub(crate) timeline_groups: crate::timeline_groups::TimelineGroups,
    /// Auswahlsätze (TP 8, Spec §5.6; zählen nicht zum Modell).
    pub(crate) selection_sets: crate::selection_sets::SelectionSets,
    /// Benannte Ansichten, Home und Rahmen „Vorne“ (TP 8 E2; zählen nicht zum Modell).
    pub(crate) views: crate::views::NamedViews,
    /// Abschnitte der Plug-ins (zählt zu [`Document::edit_count`], nicht zum Modell).
    pub(crate) plugin_sections: BTreeMap<String, Arc<crate::plugin_sections::PluginSection>>,
    /// Zwischenspeicher der durch Gruppen ausgeblendeten Skizzen (Skizzen 12, Task 12).
    pub(crate) hidden_by_group: crate::sketch_groups::HiddenByGroup,
    /// Parametertabelle (Tabellenreihenfolge); zählt zum Modell.
    pub(crate) parameters: Vec<crate::params::Parameter>,
    /// Berechnete Werte, je Zeile von `parameters` einer.
    pub(crate) param_values: Vec<f64>,
    /// Nächste zu vergebende Parameterkennung (beginnt bei 1).
    pub(crate) next_param: u64,
    /// Ergebnis-Skizzen des Dokuments vor einem vollen Neubau ([`Document::restore`]) je
    /// Feature: Rückfall für den letzten berechneten Stand, damit eine Kurve mit verlorenem
    /// Bezug an ihrer zuletzt nachgeführten Lage bleibt (Skizzen 11a, Ruling T17-1). Ein Eintrag
    /// gilt bis zur ersten Berechnung seiner Skizze (dann entfernt ihn `store`); übrig bleiben nur
    /// Skizzen ohne Ergebnis (hinter dem Marker, zurückgerollt), auch über weitere Neubauten.
    pub(crate) carried_sketches: std::collections::HashMap<FeatureId, Sketch>,
    /// Zuletzt sichtbarer Querschnitt (Kennung) für „alle einblenden“ am Ordner „Analyse“
    /// ([`Document::set_all_analyses_visible`]). Nur ein Hinweis: gehört nicht zum Zustand, wird
    /// nicht gespeichert und nicht rückgängig gemacht; eine veraltete Kennung zählt nicht.
    pub(crate) last_section: Option<u32>,
}

/// Standard-Sehnentoleranz in Millimetern (wie in der App).
pub const DEFAULT_CHORD_TOLERANCE: f64 = 0.05;

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// Leeres Dokument mit der Standard-Sehnentoleranz.
    pub fn new() -> Document {
        Document::with_options(DEFAULT_CHORD_TOLERANCE)
    }

    /// Leeres Dokument mit eigener Sehnentoleranz für die Volumenprobe. Ein nicht endlicher
    /// oder nicht positiver Wert wird durch [`DEFAULT_CHORD_TOLERANCE`] ersetzt.
    pub fn with_options(chord_tolerance: f64) -> Document {
        let chord_tolerance = if chord_tolerance.is_finite() && chord_tolerance > 0.0 {
            chord_tolerance
        } else {
            DEFAULT_CHORD_TOLERANCE
        };
        Document {
            features: Vec::new(),
            marker: 0,
            next_id: 1,
            next_version: 1,
            kernel: AnalyticKernel::default(),
            defer_recompute: false,
            rewire_after: None,
            compound_builds: Default::default(),
            chord_tolerance,
            edits: 0,
            meshes: BTreeMap::new(),
            next_mesh: 1,
            step_shapes: BTreeMap::new(),
            next_step_shape: 1,
            images: BTreeMap::new(),
            next_image: 1,
            drawings: Vec::new(),
            next_drawing: 1,
            drawing_edits: 0,
            section_edits: 0,
            project_info: None,
            parts_overrides: BTreeMap::new(),
            materials: Default::default(),
            appearances: Default::default(),
            visibility: crate::visibility::Visibility::default(),
            sketch_display: Default::default(),
            sketch_groups: crate::sketch_groups::SketchGroups::default(),
            timeline_groups: crate::timeline_groups::TimelineGroups::default(),
            selection_sets: Default::default(),
            views: Default::default(),
            plugin_sections: BTreeMap::new(),
            hidden_by_group: Default::default(),
            parameters: Vec::new(),
            param_values: Vec::new(),
            next_param: 1,
            carried_sketches: std::collections::HashMap::new(),
            last_section: None,
        }
    }

    /// Die Skizzengruppen des Browsers (Skizzen 11b).
    pub fn sketch_groups(&self) -> &crate::sketch_groups::SketchGroups {
        &self.sketch_groups
    }

    pub fn kernel(&self) -> &AnalyticKernel {
        &self.kernel
    }

    /// Vergibt die nächste Version (für Parameter und Ergebnisstände gemeinsam, nie 0).
    pub(crate) fn bump(&mut self) -> u64 {
        let v = self.next_version;
        self.next_version += 1;
        v
    }

    /// Zähler aller öffentlichen Änderungen am Dokument (Hinzufügen, Ändern, Umbenennen,
    /// Löschen, Unterdrücken, Marker). Die Oberfläche erkennt daran ungespeicherte Änderungen.
    /// Änderungen an Zeichnungen zählen ebenfalls mit.
    pub fn edit_count(&self) -> u64 {
        self.edits + self.drawing_edits + self.section_edits
    }

    /// Wie [`Document::edit_count`], doch ohne die Änderungen an Plug-in-Abschnitten: Körper,
    /// Skizzen und Zeichnungen. Schlüssel der Zwischenspeicher der Zeichnungen (Ansichten,
    /// Stückliste, Ballons, Maße): Ein Plug-in-Commit, der nur seinen Abschnitt ändert, lässt sie
    /// stehen.
    pub fn content_edit_count(&self) -> u64 {
        self.edits + self.drawing_edits
    }

    /// Die nächste freie Feature-Kennung (lesend; Plug-in-Schritte reservieren sie vorab).
    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Zähler der Änderungen **an Körpern** (Features); ändert sich bei Zeichnungsänderungen nicht
    /// (Schlüssel der Ansichtsberechnung). Auch `planora-app` (`plugin_model::ModelCache`)
    /// erkennt daran, ob sich Skizzen geändert haben: Eine Skizzenänderung muss diesen Zähler
    /// erhöhen, sonst sehen Plug-ins sie nicht.
    pub fn model_edit_count(&self) -> u64 {
        self.edits
    }

    pub fn features(&self) -> &[Feature] {
        &self.features
    }

    pub fn feature(&self, id: FeatureId) -> Option<&Feature> {
        self.features.iter().find(|f| f.id == id)
    }

    pub fn index_of(&self, id: FeatureId) -> Option<usize> {
        self.features.iter().position(|f| f.id == id)
    }

    pub fn marker(&self) -> usize {
        self.marker
    }
}
