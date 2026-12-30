//! „Auf Fläche projizieren“ (Skizzen 10, Spec 6): Kurven fertiger Skizzen, Körperkanten, Ecken
//! und Konstruktionspunkte werden auf Körperflächen oder Konstruktionsebenen geworfen, nach dem
//! nächsten Punkt oder entlang eines Vektors.
//!
//! Rechnung (Spec 6, Schritte 1–6):
//! 1. Jede Quellkurve wird adaptiv abgetastet (Sehnenfehler ≤ Toleranz, an der Quelle und an
//!    den Treffern), höchstens [`MAX_SURFACE_SAMPLES`] Punkte je Kurve.
//! 2. „Nächster Punkt“: Fußpunkt über `Surface::project`, gültig nur im getrimmten Bereich
//!    (`point_in_face`); es zählt der nächste gültige Treffer über alle Ziele.
//! 3. „Entlang Vektor“: Gerade durch den Abtastpunkt in beide Richtungen, Schnitt über
//!    `curve_surface_roots`; es zählt der nächste gültige Treffer.
//! 4. Wo die Treffer abreißen oder um mehr als 10 × Abtastabstand springen, wird die Kurve
//!    geteilt; die Stelle wird durch Halbieren eingegrenzt.
//! 5. Jedes Stück wird als Spline (Grad 3) durch die Treffer angenähert; die Abweichung wird an
//!    den Mittelpunkten geprüft und bis zu viermal verfeinert.
//! 6. Sonderfälle exakt: Ist das einzige Ziel eine Ebene, wird eine Linie zur Linie, und ein zur
//!    Ebene paralleler Kreis oder Bogen wird senkrecht projiziert zum Kreis bzw. Bogen. Achsen auf
//!    ebenen, zylindrischen und kegeligen Flächen mit [`SurfaceProjection::exact`] ebenfalls
//!    (`surface_exact`).
//!
//! „Schnittkurve“ (Spec 7, [`intersection_curve`]): Die Quellkurve wird entlang der Normale ihrer
//! Skizze ausgezogen. Gegen Flächen und Ebenen ist das „Entlang Vektor“ mit dieser Normale (derselbe
//! Weg); gegen die Kurve einer anderen Skizze wird auch diese entlang ihrer Normale ausgezogen, und
//! je Abtastpunkt sucht ein Newton-Verfahren den Punkt auf dem zweiten Auszug (Start aus einem
//! groben Raster von 64 Werten). Abtasten, Teilen und Annähern wie oben. Trifft der Auszug
//! mehrfach (Kreis gegen Kreis: oben und unten), entstehen wie in Fusion alle Äste: Jeder
//! Durchgang verfolgt einen Treffer je Punkt stetig weiter, die schon verfolgten zählen nicht mehr
//! ([`Projector::all_branches`]).
//!
//! Die Rechnung ist rein und hält eine Zeitgrenze ein; wird sie überschritten, gibt es
//! [`ProjectError::TooSlow`] und kein Ergebnis.

use crate::axes::AxisSource;
use crate::model::{Document, FeatureId, FeatureKind, PlaneId, PointRefId, VertexRef};
use crate::planes::StdAxis;
use crate::refs::{EdgeRef, FaceRef, resolve_edge, resolve_face};
use planora_i18n::tr;
use planora_kernel::boolean::{
    Containment, CurveSurface, FaceGeom, curve_surface_roots, face_geom, face_polys,
    point_in_face_at,
};
use planora_kernel::{Curve, NurbsSurfaceData, Solid, Surface};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat3, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::helpers::{Included, include_curve};
use planora_sketch::model::CurveId;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};

/// Höchstzahl Abtastpunkte je Quellkurve (Spec 6).
pub const MAX_SURFACE_SAMPLES: usize = 2000;
/// Rechenzeit höchstens 2 s (Spec 6, auch beim Neuberechnen, Spec 10).
pub const SURFACE_PROJECT_BUDGET: Duration = Duration::from_secs(2);

/// Gleichmäßige Abschnitte vor dem adaptiven Abtasten.
const START_INTERVALS: usize = 16;
/// Ein Treffer springt, wenn er weiter als dieses Vielfache des Abtastabstands vom vorigen
/// liegt (Spec 6, Schritt 4).
const JUMP_FACTOR: f64 = 10.0;
/// Anteil der Zeitgrenze für alle Schnittäste; der Rest bleibt für den nächsten allein.
const ALL_BRANCHES_SHARE: f64 = 0.7;
/// Winkel (Bogenmaß) zwischen zwei Sehnen, ab dem beim Verfolgen aller Äste weiter geteilt wird.
const KINK_ANGLE: f64 = 0.1;
/// Höchstzahl Verfeinerungen der Annäherung beim Verfolgen aller Äste, deren Netz gröber beginnt.
const MAX_REFINE_BRANCH: usize = 12;
/// Höchstzahl Halbierungen, um die Mitte eines Abschnitts auf dem Schnittast zu treffen.
const MID_STEPS: usize = 4;
/// Höchstzahl Verfeinerungen der Annäherung (Spec 6, Schritt 5).
const MAX_REFINE: usize = 4;
/// Höchstzahl Halbierungen beim Eingrenzen einer Abriss- oder Sprungstelle.
const EDGE_BISECTIONS: usize = 60;
/// Höchstzahl Newton-Schritte für einen Strahltreffer auf einer Freiformfläche oder einem Auszug.
const NEWTON_STEPS: usize = 30;
/// Grobes Raster der Startwerte auf dem Auszug einer Zielkurve (Schnittkurve, Spec 7).
const EXTRUSION_GRID: usize = 64;
/// Richtungen gelten als parallel bzw. eine Gerade als parallel zur Ebene unter diesem Wert.
const PARALLEL_EPS: f64 = 1e-9;

/// Projektionsart: nächster Punkt oder entlang eines Vektors (Weltrichtung, beide Richtungen).
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectType {
    ClosestPoint,
    AlongVector(DVec3),
}

/// Quelle der Projektion: Kurve einer früheren Skizze, Körperkante, Körperecke,
/// Konstruktionspunkt (loser Verweis, siehe [`PointRefId`]) oder Ursprung eines BKS; seit dem
/// TP 7 Nachtrag auch eine Achse als gerade Strecke wie beim Einbeziehen: Konstruktionsachse
/// (loser Verweis), Ursprungsachse (ohne Verweis) oder Achse eines BKS (fester Verweis).
#[derive(Clone, Debug, PartialEq)]
pub enum CurveSource {
    SketchCurve { sketch: FeatureId, curve: CurveId },
    Edge(EdgeRef),
    Vertex(VertexRef),
    ConstructionPoint(PointRefId),
    UcsOrigin(FeatureId),
    ConstructionAxis(FeatureId),
    OriginAxis(StdAxis),
    UcsAxis(FeatureId, StdAxis),
}

/// Ziel der Projektion: eine Körperfläche (getrimmt) oder eine Grund- bzw. Konstruktionsebene
/// (unbegrenzt).
#[derive(Clone, Debug, PartialEq)]
pub enum FaceTarget {
    Face(FaceRef),
    Plane(PlaneId),
}

/// „Auf Fläche projizieren“: Quellen, Zielflächen und Projektionsart (Spec 6).
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceProjection {
    pub sources: Vec<CurveSource>,
    pub faces: Vec<FaceTarget>,
    pub kind: ProjectType,
    /// Achsen exakt projizieren (M-B7): Linie, Kreis oder Ellipse statt Spline, bei „Entlang
    /// Vektor“ auch auf der Rückseite. Aus bei Projektionen aus älteren Dateien, damit ihre Kurven
    /// bleiben, wie sie sind.
    pub exact: bool,
}

impl CurveSource {
    /// Eine Achse (Ursprung, Konstruktion, BKS)?
    pub fn is_axis(&self) -> bool {
        matches!(
            self,
            CurveSource::OriginAxis(_)
                | CurveSource::ConstructionAxis(_)
                | CurveSource::UcsAxis(..)
        )
    }
}

impl SurfaceProjection {
    /// Feste Verweise (Kanten, Flächen, Konstruktionsebenen), siehe
    /// [`crate::CopySource::origins`].
    pub(crate) fn origins(&self, out: &mut Vec<FeatureId>) {
        for s in &self.sources {
            match s {
                CurveSource::Edge(e) | CurveSource::Vertex(VertexRef { edge: e, .. }) => {
                    out.push(FeatureId(e.a.origin));
                    out.push(FeatureId(e.b.origin));
                }
                CurveSource::UcsOrigin(id) | CurveSource::UcsAxis(id, _) => out.push(*id),
                CurveSource::SketchCurve { .. }
                | CurveSource::ConstructionPoint(_)
                | CurveSource::ConstructionAxis(_)
                | CurveSource::OriginAxis(_) => {}
            }
        }
        for f in &self.faces {
            match f {
                FaceTarget::Face(f) => out.push(FeatureId(f.origin)),
                FaceTarget::Plane(PlaneId::Feature(id) | PlaneId::Ucs(id, _)) => out.push(*id),
                FaceTarget::Plane(PlaneId::Standard(_)) => {}
            }
        }
    }

    /// Lose Verweise: Quellskizzen und Konstruktionspunkte (siehe
    /// [`crate::CopySource::loose_origins`]).
    pub(crate) fn loose_origins(&self) -> Vec<FeatureId> {
        self.sources
            .iter()
            .filter_map(|s| match s {
                CurveSource::SketchCurve { sketch, .. } => Some(*sketch),
                CurveSource::ConstructionPoint(id) | CurveSource::ConstructionAxis(id) => Some(*id),
                CurveSource::Edge(_)
                | CurveSource::Vertex(_)
                | CurveSource::UcsOrigin(_)
                | CurveSource::OriginAxis(_)
                | CurveSource::UcsAxis(..) => None,
            })
            .collect()
    }
}

impl SurfaceProjection {
    /// Dieselbe Projektion mit nachgeführten Hinweispunkten der Flächen und Kanten (für die
    /// Neuberechnung; was sich nicht auflösen lässt, bleibt wie gespeichert).
    pub(crate) fn with_hints(&self, solids: &[&Solid], tol: &Tolerance) -> Self {
        Self {
            sources: self
                .sources
                .iter()
                .map(|s| s.with_hints(solids, tol))
                .collect(),
            faces: self
                .faces
                .iter()
                .map(|f| match f {
                    FaceTarget::Face(r) => FaceTarget::Face(face_hinted(solids, r, tol)),
                    FaceTarget::Plane(_) => f.clone(),
                })
                .collect(),
            kind: self.kind.clone(),
            exact: self.exact,
        }
    }
}

impl CurveSource {
    fn with_hints(&self, solids: &[&Solid], tol: &Tolerance) -> Self {
        match self {
            CurveSource::Edge(e) => CurveSource::Edge(edge_hinted(solids, e, tol)),
            CurveSource::Vertex(v) => CurveSource::Vertex(VertexRef {
                edge: edge_hinted(solids, &v.edge, tol),
                end: v.end,
            }),
            CurveSource::SketchCurve { .. }
            | CurveSource::ConstructionPoint(_)
            | CurveSource::UcsOrigin(_)
            | CurveSource::ConstructionAxis(_)
            | CurveSource::OriginAxis(_)
            | CurveSource::UcsAxis(..) => self.clone(),
        }
    }
}

/// Der Verweis mit dem Hinweispunkt der gefundenen Fläche (unverändert, wenn sie fehlt).
pub(crate) fn face_hinted(solids: &[&Solid], r: &FaceRef, tol: &Tolerance) -> FaceRef {
    resolve_face(solids, r, tol).map_or_else(
        |_| r.clone(),
        |f| FaceRef {
            hint: f.hint,
            ..r.clone()
        },
    )
}

/// Der Verweis mit dem Hinweispunkt der gefundenen Kante (unverändert, wenn sie fehlt).
fn edge_hinted(solids: &[&Solid], e: &EdgeRef, tol: &Tolerance) -> EdgeRef {
    resolve_edge(solids, e, tol).map_or_else(
        |_| e.clone(),
        |f| EdgeRef {
            hint: f.hint,
            ..e.clone()
        },
    )
}

/// Ziel der Schnittkurve: eine Körperfläche (getrimmt), eine Grund- bzw. Konstruktionsebene oder
/// die Kurve einer anderen fertigen Skizze (entlang der Normale ihrer Skizze ausgezogen).
#[derive(Clone, Debug, PartialEq)]
pub enum IntersectTarget {
    Face(FaceRef),
    Plane(PlaneId),
    SketchCurve { sketch: FeatureId, curve: CurveId },
}

/// „Schnittkurve“ (Spec 7): Kurven fertiger Skizzen (nur [`CurveSource::SketchCurve`]; andere
/// Quellen gelten als verloren) und ihre Ziele.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct IntersectionSpec {
    pub curves: Vec<CurveSource>,
    pub targets: Vec<IntersectTarget>,
}

impl IntersectionSpec {
    /// Feste Verweise (Flächen, Konstruktionsebenen), siehe [`crate::CopySource::origins`].
    pub(crate) fn origins(&self, out: &mut Vec<FeatureId>) {
        for s in &self.curves {
            match s {
                CurveSource::Edge(e) | CurveSource::Vertex(VertexRef { edge: e, .. }) => {
                    out.push(FeatureId(e.a.origin));
                    out.push(FeatureId(e.b.origin));
                }
                CurveSource::UcsOrigin(id) | CurveSource::UcsAxis(id, _) => out.push(*id),
                CurveSource::SketchCurve { .. }
                | CurveSource::ConstructionPoint(_)
                | CurveSource::ConstructionAxis(_)
                | CurveSource::OriginAxis(_) => {}
            }
        }
        for t in &self.targets {
            match t {
                IntersectTarget::Face(f) => out.push(FeatureId(f.origin)),
                IntersectTarget::Plane(PlaneId::Feature(id) | PlaneId::Ucs(id, _)) => out.push(*id),
                IntersectTarget::Plane(PlaneId::Standard(_))
                | IntersectTarget::SketchCurve { .. } => {}
            }
        }
    }

    /// Lose Verweise: die Skizzen der Quell- und Zielkurven (siehe
    /// [`crate::CopySource::loose_origins`]).
    pub(crate) fn loose_origins(&self) -> Vec<FeatureId> {
        let curves = self.curves.iter().filter_map(|s| match s {
            CurveSource::SketchCurve { sketch, .. } => Some(*sketch),
            CurveSource::ConstructionPoint(id) | CurveSource::ConstructionAxis(id) => Some(*id),
            CurveSource::Edge(_)
            | CurveSource::Vertex(_)
            | CurveSource::UcsOrigin(_)
            | CurveSource::OriginAxis(_)
            | CurveSource::UcsAxis(..) => None,
        });
        let targets = self.targets.iter().filter_map(|t| match t {
            IntersectTarget::SketchCurve { sketch, .. } => Some(*sketch),
            IntersectTarget::Face(_) | IntersectTarget::Plane(_) => None,
        });
        curves.chain(targets).collect()
    }

    /// Dieselbe Schnittkurve mit nachgeführten Hinweispunkten der Zielflächen.
    pub(crate) fn with_hints(&self, solids: &[&Solid], tol: &Tolerance) -> Self {
        Self {
            curves: self
                .curves
                .iter()
                .map(|s| s.with_hints(solids, tol))
                .collect(),
            targets: self
                .targets
                .iter()
                .map(|t| match t {
                    IntersectTarget::Face(r) => IntersectTarget::Face(face_hinted(solids, r, tol)),
                    IntersectTarget::Plane(_) | IntersectTarget::SketchCurve { .. } => t.clone(),
                })
                .collect(),
        }
    }
}

/// Warum die Projektion kein Ergebnis hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectError {
    /// Keine Quelle trifft eine Fläche.
    NoHit,
    /// Die Zeitgrenze wurde überschritten; es gibt kein Ergebnis.
    TooSlow,
    /// Eine Quelle oder ein Ziel lässt sich nicht auflösen.
    Lost,
}

impl ProjectError {
    /// Meldung für die Oberfläche.
    pub fn message(&self) -> String {
        match self {
            ProjectError::NoHit => tr!("feature-surface-no-hit"),
            ProjectError::TooSlow => tr!(
                "feature-surface-too-slow",
                seconds = SURFACE_PROJECT_BUDGET.as_secs()
            ),
            ProjectError::Lost => tr!("feature-surface-lost"),
        }
    }
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ProjectError {}

/// Was die Rechnung liest: das Dokument, die Stelle der Skizze im Verlauf (sichtbare Körper,
/// Ebenen und Skizzen davor) und die Ebene der Skizze, in deren Koordinaten das Ergebnis steht.
#[derive(Clone, Copy, Debug)]
pub struct DocView<'a> {
    pub doc: &'a Document,
    pub at: usize,
    pub frame: Frame,
}

impl<'a> DocView<'a> {
    pub fn new(doc: &'a Document, at: usize, frame: Frame) -> Self {
        Self {
            doc,
            at: at.min(doc.features.len()),
            frame,
        }
    }
}

/// Projiziert die Quellen von `spec` auf seine Flächen. Ergebnis in Skizzenkoordinaten von
/// `view.frame`: je Quelle die Stücke in Laufrichtung (Linien, Bögen, Kreise in den Sonderfällen,
/// sonst Splines; Ecken und Punkte als Punkte), Quelle für Quelle. Fehler: eine Quelle oder ein
/// Ziel ist verloren ([`ProjectError::Lost`]), nichts trifft ([`ProjectError::NoHit`]) oder die
/// Zeit `budget` reicht nicht ([`ProjectError::TooSlow`]).
pub fn project_to_surface(
    view: &DocView<'_>,
    spec: &SurfaceProjection,
    tol: &Tolerance,
    budget: Duration,
) -> Result<Vec<Included>, ProjectError> {
    let start = Instant::now();
    let doc = view.doc;
    let visible = doc.visible_at(view.at);
    let solids: Vec<&Solid> = visible.iter().filter_map(|b| doc.body(*b)).collect();
    let dir = match &spec.kind {
        ProjectType::ClosestPoint => None,
        ProjectType::AlongVector(d) => {
            let d = d.normalize_or_zero();
            if !d.is_finite() || d == DVec3::ZERO {
                return Err(ProjectError::NoHit);
            }
            Some(d)
        }
    };
    let targets = spec
        .faces
        .iter()
        .map(|f| resolve_target(view, &solids, f, tol, dir.is_some()))
        .collect::<Option<Vec<_>>>()
        .ok_or(ProjectError::Lost)?;
    let sources = spec
        .sources
        .iter()
        .map(|s| resolve_source(view, &solids, s, tol))
        .collect::<Option<Vec<_>>>()
        .ok_or(ProjectError::Lost)?;
    if targets.is_empty() || sources.is_empty() {
        return Err(ProjectError::NoHit);
    }
    let pr = Projector {
        targets,
        dir,
        tol: *tol,
        start,
        budget: Cell::new(budget),
        frame: view.frame,
        cache: RefCell::new(HashMap::new()),
        used: Cell::new(0),
        branch: RefCell::new(None),
    };
    pr.check()?;
    let mut out = Vec::new();
    for (s, from) in sources.iter().zip(&spec.sources) {
        match s {
            Source::Curve(c, t0, t1) if spec.exact && from.is_axis() => {
                match pr.exact_axis(c, *t0, *t1) {
                    Some(g) => out.extend(g),
                    None => pr.run(s, &mut out)?,
                }
            }
            _ => pr.run(s, &mut out)?,
        }
    }
    // Auch die letzte Annäherung zählt zur Zeitgrenze: Wer darüber liegt, bekommt nichts.
    pr.check()?;
    if out.is_empty() {
        Err(ProjectError::NoHit)
    } else {
        Ok(out)
    }
}

/// Schnittkurve (Spec 7): Jede Quellkurve wird entlang der Normale ihrer Skizze ausgezogen und mit
/// den Zielen geschnitten; Flächen und Ebenen wie „Entlang Vektor“ mit dieser Normale, Kurven
/// anderer Skizzen über ihren eigenen Auszug. Ergebnis, Fehler und Zeitgrenze wie
/// [`project_to_surface`], aber mit allen Schnittästen ([`Projector::all_branches`]). Quell- und
/// Zielkurven müssen aus Skizzen vor `view.at` stammen (nie aus der aktiven Skizze), sonst
/// [`ProjectError::Lost`].
pub fn intersection_curve(
    view: &DocView<'_>,
    spec: &IntersectionSpec,
    tol: &Tolerance,
    budget: Duration,
) -> Result<Vec<Included>, ProjectError> {
    intersect(view, spec, tol, budget, true)
}

/// Wie [`intersection_curve`], aber nur mit dem nächsten Treffer je Punkt der Quelle: So sind
/// Schnittkurven aus Dateien vor dem 30.12.2026 entstanden, sie folgen beim Neuberechnen weiter.
pub(crate) fn nearest_intersection(
    view: &DocView<'_>,
    spec: &IntersectionSpec,
    tol: &Tolerance,
    budget: Duration,
) -> Result<Vec<Included>, ProjectError> {
    intersect(view, spec, tol, budget, false)
}

fn intersect(
    view: &DocView<'_>,
    spec: &IntersectionSpec,
    tol: &Tolerance,
    budget: Duration,
    all: bool,
) -> Result<Vec<Included>, ProjectError> {
    let start = Instant::now();
    let doc = view.doc;
    let visible = doc.visible_at(view.at);
    let solids: Vec<&Solid> = visible.iter().filter_map(|b| doc.body(*b)).collect();
    let sources = spec
        .curves
        .iter()
        .map(|s| match s {
            CurveSource::SketchCurve { sketch, curve } => sketch_curve(view, *sketch, *curve),
            CurveSource::Edge(_)
            | CurveSource::Vertex(_)
            | CurveSource::ConstructionPoint(_)
            | CurveSource::UcsOrigin(_)
            | CurveSource::ConstructionAxis(_)
            | CurveSource::OriginAxis(_)
            | CurveSource::UcsAxis(..) => None,
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(ProjectError::Lost)?;
    let mut targets = spec
        .targets
        .iter()
        .map(|t| match t {
            IntersectTarget::Face(r) => {
                resolve_target(view, &solids, &FaceTarget::Face(r.clone()), tol, true)
            }
            IntersectTarget::Plane(p) => {
                resolve_target(view, &solids, &FaceTarget::Plane(p.clone()), tol, true)
            }
            IntersectTarget::SketchCurve { sketch, curve } => sketch_curve(view, *sketch, *curve)
                .map(|(c, t0, t1, n)| Target::Extrusion(Box::new(Extrusion::new(c, t0, t1, n)))),
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(ProjectError::Lost)?;
    if targets.is_empty() || sources.is_empty() {
        return Err(ProjectError::NoHit);
    }
    let mut out = Vec::new();
    for (c, t0, t1, normal) in sources {
        let dir = normal.normalize_or_zero();
        if !dir.is_finite() || dir == DVec3::ZERO {
            return Err(ProjectError::NoHit);
        }
        let pr = Projector {
            targets,
            dir: Some(dir),
            tol: *tol,
            start,
            budget: Cell::new(budget),
            frame: view.frame,
            cache: RefCell::new(HashMap::new()),
            used: Cell::new(0),
            branch: RefCell::new(None),
        };
        pr.check()?;
        match pr.exact(&c, t0, t1) {
            Some(g) => out.extend(g),
            None if all => out.extend(pr.all_branches(&c, t0, t1)?),
            None => out.extend(pr.project_curve(&c, t0, t1)?),
        }
        // Reichte die Zeit nur für den nächsten Ast, bleibt es bei ihm.
        if !all {
            pr.check()?;
        }
        targets = pr.targets;
    }
    if out.is_empty() {
        Err(ProjectError::NoHit)
    } else {
        Ok(out)
    }
}

/// Kurve `curve` der Skizze `sketch` im Raum mit der Normale der Skizze; nur eine Skizze vor der
/// Stelle `view.at` im Verlauf gilt (Spec 10), sonst `None`.
fn sketch_curve(
    view: &DocView<'_>,
    sketch: FeatureId,
    curve: CurveId,
) -> Option<(Curve, f64, f64, DVec3)> {
    let i = view.doc.index_of(sketch)?;
    if i >= view.at || !matches!(view.doc.features[i].kind, FeatureKind::Sketch(_)) {
        return None;
    }
    let sk = view.doc.sketch_of(sketch)?;
    let (c, t0, t1) = sk.curve_world(curve)?;
    Some((c, t0, t1, sk.frame().z))
}

/// Aufgelöstes Ziel.
enum Target {
    /// Getrimmte Fläche mit ihren Randpolygonen (für den Inhaltstest) und, nur für „Entlang
    /// Vektor“, dem Quader des Körpers (begrenzt den Strahl).
    Face {
        geom: Box<FaceGeom>,
        polys: Vec<Vec<DVec2>>,
        bounds: Option<(DVec3, DVec3)>,
    },
    /// Unbegrenzte Ebene.
    Plane(Frame),
    /// Auszug einer Skizzenkurve entlang der Normale ihrer Skizze (Schnittkurve, Spec 7).
    Extrusion(Box<Extrusion>),
}

/// Auszug `c(s) + w·n` einer Kurve `c(t0 … t1)` (unbegrenzt in `w`) mit dem groben Raster der
/// Startwerte.
struct Extrusion {
    curve: Curve,
    lo: f64,
    hi: f64,
    normal: DVec3,
    /// Periode, wenn die Kurve über eine volle Periode läuft (Parameter werden umgebrochen).
    period: Option<f64>,
    grid: Vec<(f64, DVec3)>,
    /// Tangenten zu `grid`: finden zwei Schnitte zwischen denselben Rasterwerten.
    tangents: Vec<DVec3>,
}

impl Extrusion {
    fn new(curve: Curve, t0: f64, t1: f64, normal: DVec3) -> Self {
        let (lo, hi) = (t0.min(t1), t0.max(t1));
        let period = curve
            .period()
            .filter(|p| ((hi - lo) - p).abs() < 1e-9 * p.max(1.0));
        let grid: Vec<(f64, DVec3)> = (0..EXTRUSION_GRID)
            .map(|i| {
                let s = lo + (hi - lo) * i as f64 / (EXTRUSION_GRID - 1) as f64;
                (s, curve.point(s))
            })
            .collect();
        let tangents = grid.iter().map(|(s, _)| curve.tangent(*s)).collect();
        Self {
            tangents,
            curve,
            lo,
            hi,
            normal: normal.normalize_or_zero(),
            period,
            grid,
        }
    }

    /// Bringt `s` in den Bereich der Kurve (umgebrochen bei voller Periode); `None` außerhalb
    /// einer offenen Kurve.
    fn fold(&self, s: f64) -> Option<f64> {
        if !s.is_finite() {
            return None;
        }
        if let Some(p) = self.period {
            return Some(self.lo + (s - self.lo).rem_euclid(p));
        }
        let slack = 1e-12 * (1.0 + (self.hi - self.lo).abs());
        (s >= self.lo - slack && s <= self.hi + slack).then(|| s.clamp(self.lo, self.hi))
    }

    /// Abstand (mit Vorzeichen) des Kurvenpunkts bei `s` von der Ebene durch `q` mit der
    /// Normale `m`.
    fn gap(&self, s: f64, q: DVec3, m: DVec3) -> f64 {
        (self.curve.point(s) - q).dot(m)
    }

    /// Newton auf `gap(s) = 0` von `s` aus: der Parameter, wenn auf ein Hundertstel der
    /// Toleranz genau, sonst `None`.
    fn newton(&self, s: f64, q: DVec3, m: DVec3, lin: f64) -> Option<f64> {
        let mut s = self.fold(s)?;
        for _ in 0..NEWTON_STEPS {
            let g = self.gap(s, q, m);
            if !g.is_finite() {
                return None;
            }
            if g.abs() <= 0.01 * lin {
                return Some(s);
            }
            let dg = self.curve.tangent(s).dot(m);
            if !dg.is_finite() || dg.abs() < 1e-300 {
                return None;
            }
            s = self.fold(s - g / dg)?;
        }
        None
    }

    /// Gesicherter Newton im Intervall `a … b` mit Vorzeichenwechsel (`ga` ist der Wert bei
    /// `a`): Schritte aus dem Intervall heraus werden durch Halbieren ersetzt.
    fn bracketed(&self, ab: (f64, f64), ga: f64, q: DVec3, m: DVec3, lin: f64) -> Option<f64> {
        let ((mut a, mut b), mut ga) = (ab, ga);
        let mut s = 0.5 * (a + b);
        for _ in 0..NEWTON_STEPS + EDGE_BISECTIONS {
            let g = self.gap(s, q, m);
            if !g.is_finite() {
                return None;
            }
            if g.abs() <= 0.01 * lin {
                return Some(s);
            }
            if (g < 0.0) == (ga < 0.0) {
                a = s;
                ga = g;
            } else {
                b = s;
            }
            if (b - a).abs() <= f64::EPSILON * (1.0 + a.abs().max(b.abs())) {
                return None;
            }
            let dg = self.curve.tangent(s).dot(m);
            let n = s - g / dg;
            s = if n.is_finite() && n > a.min(b) && n < a.max(b) {
                n
            } else {
                0.5 * (a + b)
            };
        }
        None
    }

    /// Verbessert die Nullstelle `s` von `gap` mit Newton-Schritten, solange der Rest kleiner wird.
    fn polish(&self, mut s: f64, q: DVec3, m: DVec3) -> f64 {
        let mut g = self.gap(s, q, m).abs();
        for _ in 0..NEWTON_STEPS {
            let step = self.gap(s, q, m) / self.curve.tangent(s).dot(m);
            let Some(next) = self.fold(s - step).filter(|n| n.is_finite()) else {
                break;
            };
            let gn = self.gap(next, q, m).abs();
            if gn.is_nan() || gn >= g {
                break;
            }
            (s, g) = (next, gn);
        }
        s
    }

    /// Liegt `s` dicht neben dem zuletzt gefundenen Schnitt (weniger als eine Rasterweite), also
    /// nicht am anderen Ende einer geschlossenen Kurve?
    fn beside(&self, out: &[(f64, DVec3, f64)], s: f64) -> bool {
        let cell = (self.hi - self.lo).abs() / (EXTRUSION_GRID - 1) as f64;
        out.last().is_some_and(|o| (o.0 - s).abs() <= cell)
    }

    /// Das Raster mit den Werten `gap`, ergänzt um die Stelle, an der `gap` zwischen zwei
    /// Rasterwerten umkehrt: Dort lägen sonst zwei Schnitte ohne Vorzeichenwechsel.
    fn turning_grid(&self, q: DVec3, m: DVec3) -> Vec<(f64, f64)> {
        let mut out = Vec::with_capacity(self.grid.len() + 4);
        for (i, (s, p)) in self.grid.iter().enumerate() {
            out.push((*s, (*p - q).dot(m)));
            let Some((next, _)) = self.grid.get(i + 1) else {
                break;
            };
            let (da, db) = (self.tangents[i].dot(m), self.tangents[i + 1].dot(m));
            if da * db >= 0.0 {
                continue;
            }
            let (mut a, mut b) = (*s, *next);
            for _ in 0..EDGE_BISECTIONS {
                let mid = 0.5 * (a + b);
                if (self.curve.tangent(mid).dot(m) < 0.0) == (da < 0.0) {
                    a = mid;
                } else {
                    b = mid;
                }
            }
            let turn = 0.5 * (a + b);
            out.push((turn, self.gap(turn, q, m)));
        }
        out
    }

    /// Schnittpunkte der Geraden `q + v·d` mit dem Auszug: Parameter `s`, Punkt und `v`. Mit
    /// `hint` (Parameter eines Nachbarpunkts) zuerst Newton von dort, sonst aus dem Raster.
    /// Laufen Gerade und Auszug parallel, gibt es keinen eindeutigen Schnitt. Mit `all` ohne
    /// Newton vorab und mit den Umkehrstellen ([`Extrusion::turning_grid`]): alle Schnitte.
    fn roots(
        &self,
        q: DVec3,
        d: DVec3,
        hint: Option<f64>,
        lin: f64,
        all: bool,
    ) -> Vec<(f64, DVec3, f64)> {
        let m = d.cross(self.normal);
        let ml = m.length();
        if !ml.is_finite() || ml < PARALLEL_EPS {
            return Vec::new();
        }
        let m = m / ml;
        // Der Kurvenpunkt liegt in der Ebene von `d` und `n` durch `q`: `c(s) − q = v·d − w·n`.
        let k = d.dot(self.normal);
        let den = 1.0 - k * k;
        let solve = |s: f64| {
            let r = self.curve.point(s) - q;
            let v = (r.dot(d) - k * r.dot(self.normal)) / den;
            let p = q + d * v;
            p.is_finite().then_some((s, p, v))
        };
        if let Some(s) = hint
            .filter(|_| !all)
            .and_then(|h| self.newton(h, q, m, lin))
        {
            return solve(s).into_iter().collect();
        }
        // Für alle Äste so genau, wie die Zahlen es hergeben: Wo sich zwei Äste kreuzen oder
        // treffen, wird aus einem kleinen Rest von `gap` ein großer Weg entlang der Richtung.
        let eps = if all {
            1e-12 * (1.0 + q.length())
        } else {
            0.01 * lin
        };
        let grid: Vec<(f64, f64)> = if all {
            self.turning_grid(q, m)
        } else {
            self.grid
                .iter()
                .map(|(s, p)| (*s, (*p - q).dot(m)))
                .collect()
        };
        let mut out: Vec<(f64, DVec3, f64)> = Vec::new();
        for (i, &(sa, ga)) in grid.iter().enumerate() {
            let found = if ga.abs() <= eps {
                Some(sa)
            } else if let Some(&(sb, gb)) = grid.get(i + 1)
                && gb.abs() > eps
                && (ga < 0.0) != (gb < 0.0)
            {
                self.bracketed((sa, sb), ga, q, m, lin)
            } else {
                None
            };
            let found = if all {
                found.map(|s| self.polish(s, q, m))
            } else {
                found
            };
            let Some(r) = found.and_then(solve) else {
                continue;
            };
            let known = out.iter().any(|o| o.1.distance(r.1) <= lin);
            if !all {
                if !known {
                    out.push(r);
                }
                continue;
            }
            // Berührt die Gerade die Kurve nur, zählt der Schnitt doppelt: Dort laufen zwei Äste
            // durch denselben Punkt. Anfang und Ende einer geschlossenen Kurve sind einer.
            let slope = self.curve.tangent(r.0).dot(m).abs();
            let double = slope <= (4.0 * eps).sqrt() * self.curve.tangent(r.0).length();
            if double && !known {
                out.push(r);
                out.push(r);
            } else if !known || (!double && self.beside(&out, r.0)) {
                out.push(r);
            }
        }
        out
    }
}

/// Aufgelöste Quelle: ein Punkt oder ein Kurvenstück im Raum.
pub(crate) enum Source {
    Point(DVec3),
    Curve(Curve, f64, f64),
}

fn resolve_target(
    view: &DocView<'_>,
    solids: &[&Solid],
    f: &FaceTarget,
    tol: &Tolerance,
    along: bool,
) -> Option<Target> {
    match f {
        FaceTarget::Face(r) => {
            let found = resolve_face(solids, r, tol).ok()?;
            let solid = solids[found.body];
            solid.faces.get(found.face)?;
            let geom = face_geom(solid, found.face);
            let polys = face_polys(&geom);
            // Nur für „Entlang Vektor“: Freiformflächen der Quader ihrer Kontrollpunkte (enthält
            // die Fläche), sonst der Quader des Körpernetzes.
            let bounds = match (&geom.surface, along) {
                (_, false) => None,
                (Surface::Nurbs(d), true) => Some(d.control_bounds()),
                (_, true) => {
                    Some(crate::plane_rect::solid_bounds(solid).or_else(|| vertex_bounds(solid))?)
                }
            };
            Some(Target::Face {
                geom: Box::new(geom),
                polys,
                bounds,
            })
        }
        FaceTarget::Plane(PlaneId::Standard(p)) => Some(Target::Plane(p.frame())),
        FaceTarget::Plane(PlaneId::Feature(id)) => {
            let i = view.doc.index_of(id.owner())?;
            if i >= view.at {
                return None;
            }
            view.doc.plane_frame(*id).map(Target::Plane)
        }
        FaceTarget::Plane(PlaneId::Ucs(id, p)) => {
            let ucs = crate::ucs::ucs_frame_before(view.doc, *id, view.at)?;
            Some(Target::Plane(crate::ucs::child_plane(&ucs, *p)))
        }
    }
}

/// Quader der Ecken (Ersatz, wenn sich kein Netz bilden lässt).
fn vertex_bounds(solid: &Solid) -> Option<(DVec3, DVec3)> {
    let mut it = solid.vertices.iter().map(|(_, v)| v.point);
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

pub(crate) fn resolve_source(
    view: &DocView<'_>,
    solids: &[&Solid],
    s: &CurveSource,
    tol: &Tolerance,
) -> Option<Source> {
    match s {
        CurveSource::SketchCurve { sketch, curve } => {
            // Nur Skizzen vor der Skizze im Verlauf (Spec 10).
            let (c, t0, t1, _) = sketch_curve(view, *sketch, *curve)?;
            Some(Source::Curve(c, t0, t1))
        }
        CurveSource::Edge(e) => {
            let found = resolve_edge(solids, e, tol).ok()?;
            let edge = solids[found.body].edges.get(found.edge)?;
            Some(Source::Curve(edge.curve.clone(), edge.t0, edge.t1))
        }
        CurveSource::Vertex(v) => {
            let found = resolve_edge(solids, &v.edge, tol).ok()?;
            let solid = solids[found.body];
            let e = solid.edges.get(found.edge)?;
            let p = solid
                .vertices
                .get(if v.end { e.end } else { e.start })?
                .point;
            Some(Source::Point(p))
        }
        // Konstruktionspunkt: nur ein Punkt vor der Skizze im Verlauf gilt (loser Verweis wie
        // bei Quellskizzen); sonst ist der Bezug verloren.
        CurveSource::ConstructionPoint(id) => Some(Source::Point(
            crate::points::construction_point_before(view.doc, *id, view.at)?,
        )),
        // Ursprung eines BKS: dieselbe Regel.
        CurveSource::UcsOrigin(id) => Some(Source::Point(
            crate::ucs::ucs_frame_before(view.doc, *id, view.at)?.origin,
        )),
        // Achsen sind gerade Strecken wie beim Einbeziehen: Ursprungs- und BKS-Achsen die feste
        // Fusion-Strecke in Plusrichtung, Konstruktionsachsen ihre angezeigte Strecke (loser
        // Verweis wie der Konstruktionspunkt).
        CurveSource::OriginAxis(a) => axis_segment(view, AxisSource::Origin(*a), solids),
        CurveSource::UcsAxis(id, a) => axis_segment(view, AxisSource::Ucs(*id, *a), solids),
        CurveSource::ConstructionAxis(id) => {
            axis_segment(view, AxisSource::Construction(*id), solids)
        }
    }
}

/// Die Achse `src` als gerade Quelle ([`crate::axes::axis_source_segment`]).
fn axis_segment(view: &DocView, src: AxisSource, solids: &[&Solid]) -> Option<Source> {
    crate::axes::axis_source_segment(view.doc, src, view.at, solids).map(segment)
}

/// Die Strecke `p0`–`p1` als gerade Quelle (Parameter = Weg ab `p0`, wie eine gerade Kante).
fn segment((p0, p1): (DVec3, DVec3)) -> Source {
    let len = p0.distance(p1);
    let dir = if len > 0.0 { (p1 - p0) / len } else { DVec3::X };
    Source::Curve(Curve::Line { origin: p0, dir }, 0.0, len)
}

/// Ein Treffer: Punkt, Ziel (Index) und Flächenparameter (Startwert für Nachbarpunkte).
#[derive(Clone, Copy, Debug)]
struct Hit {
    p: DVec3,
    target: usize,
    uv: (f64, f64),
}

/// Ein Abtastpunkt: Parameter, Punkt der Quelle und (falls getroffen) Treffer.
#[derive(Clone, Copy, Debug)]
struct Sample {
    t: f64,
    q: DVec3,
    h: Option<Hit>,
}

impl Sample {
    fn hp(&self) -> Option<DVec3> {
        self.h.map(|h| h.p)
    }
}

/// Die eigentliche Rechnung mit Zielen, Richtung, Toleranz und Zeitgrenze.
struct Projector {
    targets: Vec<Target>,
    dir: Option<DVec3>,
    tol: Tolerance,
    start: Instant,
    budget: Cell<Duration>,
    frame: Frame,
    /// Schon gerechnete Abtastpunkte der laufenden Quellkurve, nach den Bits des Parameters
    /// (Mittelpunkte aus dem Abtasten werden bei der Prüfung der Annäherung wieder gebraucht).
    cache: RefCell<HashMap<u64, Sample>>,
    /// Abtastpunkte der laufenden Quellkurve in den Stücken (höchstens [`MAX_SURFACE_SAMPLES`]).
    used: Cell<usize>,
    /// `Some`: Es wird ein weiterer Schnittast verfolgt, nicht der nächste Treffer.
    branch: RefCell<Option<Branches>>,
}

/// Verfolgen aller Schnittäste ([`Projector::all_branches`]).
struct Branches {
    /// Anfang und Ende der Quellkurve.
    t0: f64,
    t1: f64,
    /// Größe von Quelle und Treffern zusammen (Diagonale des Kastens).
    size: f64,
    /// Schon verfolgte Äste als Paare aus Parameter (0 bis 1) und Weg entlang der Richtung,
    /// nach dem Parameter geordnet.
    done: Vec<Vec<(f64, f64)>>,
}

impl Branches {
    /// Wege der verfolgten Äste bei `t`.
    fn taken(&self, t: f64) -> Vec<f64> {
        let f = (t - self.t0) / (self.t1 - self.t0);
        self.done
            .iter()
            .filter_map(|run| {
                let k = run.partition_point(|r| r.0 < f);
                let b = *run.get(k)?;
                if b.0 == f {
                    return Some(b.1);
                }
                let a = *run.get(k.checked_sub(1)?)?;
                Some(a.1 + (b.1 - a.1) * (f - a.0) / (b.0 - a.0))
            })
            .collect()
    }

    /// Merkt sich das Stück `p`. Über die Naht verbundene Stücke beginnen dort neu: Das Ende der
    /// Quelle ist ihr Anfang.
    fn add(&mut self, p: &[Sample], dir: DVec3) {
        let mut run: Vec<(f64, f64)> = Vec::with_capacity(p.len());
        for s in p {
            let Some(h) = s.hp() else { continue };
            let at = ((s.t - self.t0) / (self.t1 - self.t0), (h - s.q).dot(dir));
            if let Some(&last) = run.last()
                && at.0 < last.0
            {
                self.done.push(std::mem::take(&mut run));
                run.push((0.0, last.1));
            }
            if run.last().is_none_or(|l| at.0 > l.0) {
                run.push(at);
            }
        }
        if run.len() > 1 {
            self.done.push(run);
        }
    }
}

/// Winkel, um den der Weg `a`, `m`, `b` in `m` abbiegt.
fn turn(a: DVec3, m: DVec3, b: DVec3) -> f64 {
    let (u, v) = (m - a, b - m);
    if u.length_squared() > 0.0 && v.length_squared() > 0.0 {
        u.angle_between(v)
    } else {
        0.0
    }
}

/// Die Stücke eines Durchgangs mit dem Stand, in dem sie entstanden: Zwischenspeicher und Zahl
/// der damals schon verfolgten Äste. Das Annähern fragt weitere Punkte nach.
struct Pass {
    pieces: Vec<Vec<Sample>>,
    cache: HashMap<u64, Sample>,
    done: usize,
    used: usize,
}

/// Liegt der Punkt im Rechenbereich (endlich, Beträge höchstens [`crate::MAX_COORD_MM`])?
/// Treffer weit draußen (Richtung fast parallel zur Ebene) zählen wie kein Treffer.
fn in_range(p: DVec3) -> bool {
    p.is_finite() && p.abs().max_element() <= crate::MAX_COORD_MM
}

/// Ergebnis der Annäherung eines Stücks.
enum Fitted {
    /// Fertig (oder `None`: das Stück fällt zu einem Punkt zusammen).
    Done(Option<Included>),
    /// Die Toleranz ist mit diesem Stück nicht zu halten: dichter teilen.
    Split(Vec<Sample>),
}

/// Abstand von `p` zur Strecke `a`–`b`.
fn seg_distance(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let l2 = ab.length_squared();
    if l2 <= 0.0 {
        return p.distance(a);
    }
    let s = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    p.distance(a + ab * s)
}

/// Parameterbereich, in dem die Gerade `q + s·d` den (etwas vergrößerten) Quader schneidet.
fn ray_box(q: DVec3, d: DVec3, lo: DVec3, hi: DVec3, margin: f64) -> Option<(f64, f64)> {
    let lo = lo - DVec3::splat(margin);
    let hi = hi + DVec3::splat(margin);
    let (mut s0, mut s1) = (f64::NEG_INFINITY, f64::INFINITY);
    for k in 0..3 {
        if d[k].abs() < PARALLEL_EPS {
            if q[k] < lo[k] || q[k] > hi[k] {
                return None;
            }
            continue;
        }
        let a = (lo[k] - q[k]) / d[k];
        let b = (hi[k] - q[k]) / d[k];
        s0 = s0.max(a.min(b));
        s1 = s1.min(a.max(b));
    }
    (s0.is_finite() && s1.is_finite() && s0 < s1).then_some((s0, s1))
}

/// Newton auf `S(u, v) = q + s·d` von `uv` aus (Freiformfläche, Startwert eines Nachbarpunkts):
/// Parameter und Strahlparameter `s`, wenn das Verfahren auf ein Hundertstel der Toleranz
/// genau konvergiert; sonst `None` (dann rechnet der Aufrufer den vollen Schnitt).
fn ray_newton(
    d: &NurbsSurfaceData,
    q: DVec3,
    dir: DVec3,
    uv: (f64, f64),
    lin: f64,
) -> Option<((f64, f64), f64)> {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (mut u, mut v) = uv;
    let mut s = (d.point(u, v) - q).dot(dir);
    for _ in 0..NEWTON_STEPS {
        let (wu, wv) = d.wrap(u, v);
        let (cu, cv) = (wu.clamp(u0, u1), wv.clamp(v0, v1));
        let der = d.surface().derivs(cu, cv, 1);
        let f = der[0][0] - q - dir * s;
        if !f.is_finite() {
            return None;
        }
        if f.length() <= 0.01 * lin {
            return Some(((cu, cv), s));
        }
        let m = DMat3::from_cols(der[1][0], der[0][1], -dir);
        let det = m.determinant();
        if !det.is_finite() || det.abs() < 1e-300 {
            return None;
        }
        let x = m.inverse() * (-f);
        if !x.is_finite() {
            return None;
        }
        (u, v, s) = (cu + x.x, cv + x.y, s + x.z);
    }
    None
}

impl Projector {
    /// Rechnet eine Quelle und hängt ihre Stücke an `out` an.
    fn run(&self, s: &Source, out: &mut Vec<Included>) -> Result<(), ProjectError> {
        match s {
            Source::Point(q) => {
                if let Some(h) = self.hit(*q, None)? {
                    out.push(Included::Point(self.frame.to_local(h.p)));
                }
            }
            Source::Curve(c, t0, t1) => {
                if let Some(g) = self.exact(c, *t0, *t1) {
                    out.extend(g);
                } else {
                    out.extend(self.project_curve(c, *t0, *t1)?);
                }
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), ProjectError> {
        if self.start.elapsed() > self.budget.get() {
            Err(ProjectError::TooSlow)
        } else {
            Ok(())
        }
    }

    /// Der nächste gültige Treffer des Punkts `q` über alle Ziele (Spec 6, Schritte 2 und 3).
    /// `hint` ist der Treffer eines Nachbarpunkts (Startwert auf Freiformflächen).
    fn hit(&self, q: DVec3, hint: Option<Hit>) -> Result<Option<Hit>, ProjectError> {
        let mut best: Option<(f64, Hit)> = None;
        self.each_hit(q, hint, false, &mut |dist, h| {
            if best.is_none_or(|(b, _)| dist < b) {
                best = Some((dist, h));
            }
        })?;
        Ok(best.map(|(_, h)| h))
    }

    /// Der Treffer des Punkts `q` (Parameter `t`), der zu keinem schon verfolgten Ast gehört:
    /// der nächste zu `hint`, ohne ihn der nächste zu `q`.
    fn branch_hit(
        &self,
        b: &Branches,
        t: f64,
        q: DVec3,
        hint: Option<Hit>,
    ) -> Result<Option<Hit>, ProjectError> {
        let dir = self.dir.unwrap_or_default();
        let mut found: Vec<(f64, Hit)> = Vec::new();
        self.each_hit(q, None, true, &mut |_, h| {
            found.push(((h.p - q).dot(dir), h))
        })?;
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Zwei Nachbarflächen treffen ihre gemeinsame Kante beide.
        found.dedup_by(|a, b| a.1.target != b.1.target && (a.0 - b.0).abs() <= self.tol.linear);
        for v in b.taken(t) {
            let near = (0..found.len())
                .min_by(|&i, &j| (found[i].0 - v).abs().total_cmp(&(found[j].0 - v).abs()));
            if let Some(i) = near {
                found.remove(i);
            }
        }
        let far = |x: &(f64, Hit)| hint.map_or(x.0.abs(), |h| h.p.distance(x.1.p));
        Ok(found
            .into_iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .map(|(_, h)| h))
    }

    /// Ruft `found` für jeden gültigen Treffer des Punkts `q` mit seinem Abstand auf. Mit `all`
    /// wirklich für alle: Sonst genügt je Ziel der, zu dem `hint` führt.
    fn each_hit(
        &self,
        q: DVec3,
        hint: Option<Hit>,
        all: bool,
        found: &mut dyn FnMut(f64, Hit),
    ) -> Result<(), ProjectError> {
        self.check()?;
        if !q.is_finite() {
            return Ok(());
        }
        let mut take = |dist: f64, h: Hit| {
            if in_range(h.p) {
                found(dist, h);
            }
        };
        for (k, t) in self.targets.iter().enumerate() {
            let near = hint.filter(|h| h.target == k).map(|h| h.uv);
            match (t, self.dir) {
                // Ein Auszug ist nur Ziel der Schnittkurve (immer mit Richtung).
                (Target::Extrusion(_), None) => {}
                (Target::Extrusion(e), Some(d)) => {
                    for (s, p, v) in e.roots(q, d, near.map(|n| n.0), self.tol.linear, all) {
                        take(
                            v.abs(),
                            Hit {
                                p,
                                target: k,
                                uv: (s, 0.0),
                            },
                        );
                    }
                }
                (Target::Plane(f), None) => {
                    let p = q - f.z * (q - f.origin).dot(f.z);
                    take(
                        q.distance(p),
                        Hit {
                            p,
                            target: k,
                            uv: (0.0, 0.0),
                        },
                    );
                }
                (Target::Plane(f), Some(d)) => {
                    let dn = d.dot(f.z);
                    if dn.abs() < PARALLEL_EPS {
                        continue;
                    }
                    let s = (f.origin - q).dot(f.z) / dn;
                    take(
                        s.abs(),
                        Hit {
                            p: q + d * s,
                            target: k,
                            uv: (0.0, 0.0),
                        },
                    );
                }
                (Target::Face { geom, polys, .. }, None) => {
                    let uv = match near {
                        Some(n) => geom.surface.project_near(q, n),
                        None => geom.surface.project(q),
                    };
                    let p = geom.surface.point(uv.0, uv.1);
                    if p.is_finite()
                        && point_in_face_at(geom, polys, p, uv, &self.tol) != Containment::Outside
                    {
                        take(q.distance(p), Hit { p, target: k, uv });
                    }
                }
                (
                    Target::Face {
                        geom,
                        polys,
                        bounds,
                    },
                    Some(d),
                ) => {
                    let inside = |p: DVec3, uv: (f64, f64)| {
                        point_in_face_at(geom, polys, p, uv, &self.tol) != Containment::Outside
                    };
                    // Freiformfläche mit Startwert: zuerst Newton.
                    if let (Surface::Nurbs(nd), Some(n)) = (&geom.surface, near)
                        && let Some((uv, s)) = ray_newton(nd, q, d, n, self.tol.linear)
                    {
                        let p = q + d * s;
                        if inside(p, uv) {
                            take(s.abs(), Hit { p, target: k, uv });
                            continue;
                        }
                    }
                    let Some((lo, hi)) = *bounds else {
                        continue;
                    };
                    let margin = 1e-3 * lo.distance(hi) + 10.0 * self.tol.linear;
                    let Some((s0, s1)) = ray_box(q, d, lo, hi, margin) else {
                        continue;
                    };
                    let line = Curve::Line { origin: q, dir: d };
                    let CurveSurface::Roots(roots) =
                        curve_surface_roots(&line, s0, s1, &geom.surface, &self.tol)
                    else {
                        // Die Gerade liegt in der Fläche: kein eindeutiger Treffer.
                        continue;
                    };
                    for r in roots {
                        let p = q + d * r.t;
                        let uv = geom.surface.project(p);
                        if inside(p, uv) {
                            take(r.t.abs(), Hit { p, target: k, uv });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Hängen die Treffer `h0`, `h1` der Quellpunkte `q0`, `q1` zusammen (kein Sprung über
    /// 10 × Abtastabstand)?
    fn continuous(&self, h0: DVec3, h1: DVec3, q0: DVec3, q1: DVec3) -> bool {
        let step = q0.distance(q1);
        // Wo zwei Äste ineinander übergehen, läuft jeder senkrecht aus: Der Weg wächst dort wie
        // die Wurzel des Abstands, begrenzt durch die größte Krümmung des Schnitts.
        let fold = self
            .branch
            .borrow()
            .as_ref()
            .map_or(0.0, |b| (2.0 * b.size * step).sqrt());
        h0.distance(h1) <= JUMP_FACTOR * step + 10.0 * self.tol.linear + fold
    }

    /// Hängen die Abtastpunkte `a` und `b` zusammen (beide getroffen, kein Sprung)?
    fn linked(&self, a: &Sample, b: &Sample) -> bool {
        match (a.hp(), b.hp()) {
            (Some(ha), Some(hb)) => self.continuous(ha, hb, a.q, b.q),
            _ => false,
        }
    }

    /// Abtastpunkt bei `t` (aus dem Zwischenspeicher, wenn schon gerechnet).
    fn sample(&self, c: &Curve, t: f64, hint: Option<Hit>) -> Result<Sample, ProjectError> {
        if let Some(s) = self.cache.borrow().get(&t.to_bits()) {
            return Ok(*s);
        }
        let q = c.point(t);
        let h = match &*self.branch.borrow() {
            Some(b) => self.branch_hit(b, t, q, hint)?,
            None => self.hit(q, hint)?,
        };
        let s = Sample { t, q, h };
        self.cache.borrow_mut().insert(t.to_bits(), s);
        Ok(s)
    }

    /// Mittelpunkt zwischen `a` und `b`, mit dem Treffer eines Endes als Startwert. Beim
    /// Verfolgen aller Äste liegt er auch auf dem Ast etwa in der Mitte: An einer Umkehrstelle
    /// läuft der Ast viel schneller als die Quelle.
    fn mid(&self, c: &Curve, a: &Sample, b: &Sample) -> Result<Sample, ProjectError> {
        if self.branch.borrow().is_none() {
            return self.sample(c, 0.5 * (a.t + b.t), a.h.or(b.h));
        }
        // Zwischen beiden Enden: Wo sich Äste kreuzen, wäre ein Ende allein nicht eindeutig.
        let hint = match (a.h, b.h) {
            (Some(ha), Some(hb)) => Some(Hit {
                p: 0.5 * (ha.p + hb.p),
                ..ha
            }),
            (one, other) => one.or(other),
        };
        let mut m = self.sample(c, 0.5 * (a.t + b.t), hint)?;
        let (Some(ha), Some(hb)) = (a.hp(), b.hp()) else {
            return Ok(m);
        };
        let (mut lo, mut hi) = (a.t, b.t);
        for _ in 0..MID_STEPS {
            let Some(hm) = m.hp() else { break };
            let (da, db) = (ha.distance(hm), hm.distance(hb));
            if da > 2.0 * db {
                hi = m.t;
            } else if db > 2.0 * da {
                lo = m.t;
            } else {
                break;
            }
            m = self.sample(c, 0.5 * (lo + hi), m.h)?;
        }
        Ok(m)
    }

    /// Sonderfälle exakt (Spec 6, Schritt 6): einziges Ziel eine Ebene; eine Linie wird zur Linie,
    /// ein zur Ebene paralleler Kreis oder Bogen bei senkrechter Projektion zum Kreis bzw. Bogen.
    /// `None`, wenn kein Sonderfall vorliegt.
    fn exact(&self, c: &Curve, t0: f64, t1: f64) -> Option<Vec<Included>> {
        let [Target::Plane(f)] = self.targets.as_slice() else {
            return None;
        };
        let d = self.dir.unwrap_or(f.z);
        let dn = d.dot(f.z);
        if dn.abs() < PARALLEL_EPS {
            // Parallel zur Ebene trifft nichts.
            return Some(Vec::new());
        }
        let proj = |p: DVec3| p + d * ((f.origin - p).dot(f.z) / dn);
        let local = |p: DVec3| self.frame.to_local(p);
        match c {
            Curve::Line { .. } => {
                let (a, b) = (proj(c.point(t0)), proj(c.point(t1)));
                if !(in_range(a) && in_range(b)) {
                    return Some(Vec::new());
                }
                if a.distance(b) <= self.tol.linear {
                    // Entlang der eigenen Richtung projiziert: ein Punkt.
                    return Some(vec![Included::Point(local(a))]);
                }
                Some(vec![Included::Line(local(a), local(b))])
            }
            Curve::Circle { frame, radius } => {
                let perpendicular = d.cross(f.z).length() < PARALLEL_EPS;
                let parallel = frame.z.cross(f.z).length() < PARALLEL_EPS;
                if !(perpendicular && parallel) {
                    return None;
                }
                if !in_range(proj(frame.origin)) {
                    return Some(Vec::new());
                }
                let moved = Curve::Circle {
                    frame: Frame {
                        origin: proj(frame.origin),
                        ..*frame
                    },
                    radius: *radius,
                };
                include_curve(&self.frame, &moved, t0, t1)
                    .ok()
                    .map(|g| vec![g])
            }
            _ => None,
        }
    }

    /// Eine Achse `c(t0 … t1)` auf Körperflächen (`surface_exact`); `None`, wenn es für eine der
    /// Flächen kein exaktes Bild gibt. „Nächster Punkt“ geht nur mit einer einzigen Fläche, sonst
    /// wechselt die nächste unterwegs.
    fn exact_axis(&self, c: &Curve, t0: f64, t1: f64) -> Option<Vec<Included>> {
        use crate::surface_exact::{FaceTrim, segment_on_face};
        if self.dir.is_none() && self.targets.len() != 1 {
            return None;
        }
        let ends = (c.point(t0), c.point(t1));
        let mut out = Vec::new();
        for t in &self.targets {
            let Target::Face {
                geom,
                polys,
                bounds,
            } = t
            else {
                return None;
            };
            let face = FaceTrim {
                geom,
                polys,
                bounds: *bounds,
            };
            for (c, t0, t1) in segment_on_face(&face, ends, self.dir, &self.tol)? {
                out.push(include_curve(&self.frame, &c, t0, t1).ok()?);
            }
        }
        Some(out)
    }

    /// Allgemeiner Weg (Spec 6, Schritte 1, 4 und 5) für das Kurvenstück `c(t0 … t1)`.
    fn project_curve(&self, c: &Curve, t0: f64, t1: f64) -> Result<Vec<Included>, ProjectError> {
        let pieces = self.trace(c, t0, t1)?;
        self.fit_pieces(c, pieces)
    }

    fn fit_pieces(
        &self,
        c: &Curve,
        pieces: Vec<Vec<Sample>>,
    ) -> Result<Vec<Included>, ProjectError> {
        let mut out = Vec::new();
        for p in pieces {
            out.extend(self.fit_piece(c, p)?);
        }
        Ok(out)
    }

    /// Alle Schnittäste des Kurvenstücks `c(t0 … t1)` („Schnittkurve“, gemessen 2026-12-30). Gibt
    /// es nur einen Treffer je Punkt, ist das genau [`Projector::project_curve`]. Sonst verfolgt
    /// jeder Durchgang ([`Projector::trace`]) einen der noch übrigen Treffer stetig weiter, bis
    /// keiner mehr da ist.
    fn all_branches(&self, c: &Curve, t0: f64, t1: f64) -> Result<Vec<Included>, ProjectError> {
        let nearest = self.trace(c, t0, t1)?;
        let used = self.used.get();
        // Ein Teil der Zeit bleibt für den Rückfall.
        let budget = self
            .budget
            .replace(self.budget.get().mul_f64(ALL_BRANCHES_SHARE));
        let all = self.more_branches(c, t0, t1, &nearest);
        self.budget.set(budget);
        *self.branch.borrow_mut() = None;
        if let Ok(Some(all)) = all {
            return Ok(all);
        }
        // Kein weiterer Ast, oder es lassen sich nicht alle annähern: der nächste allein.
        self.cache.borrow_mut().clear();
        self.used.set(used);
        self.fit_pieces(c, nearest)
    }

    /// Alle Äste, wenn es außer den nächsten Treffern `nearest` weitere gibt.
    fn more_branches(
        &self,
        c: &Curve,
        t0: f64,
        t1: f64,
        nearest: &[Vec<Sample>],
    ) -> Result<Option<Vec<Included>>, ProjectError> {
        let Some(dir) = self.dir else {
            return Ok(None);
        };
        let all = nearest.iter().flatten();
        let (lo, hi) = all
            .flat_map(|s| [Some(s.q), s.hp()])
            .flatten()
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            });
        let size = if lo.is_finite() { lo.distance(hi) } else { 0.0 };
        let mut b = Branches {
            t0,
            t1,
            size,
            done: Vec::new(),
        };
        for p in nearest {
            b.add(p, dir);
        }
        *self.branch.borrow_mut() = Some(b);
        let long = |p: &Vec<Sample>| {
            let hits: Vec<DVec3> = p.iter().filter_map(Sample::hp).collect();
            let length: f64 = hits.windows(2).map(|w| w[0].distance(w[1])).sum();
            length > self.tol.linear
        };
        if !self.trace(c, t0, t1)?.iter().any(long) {
            return Ok(None);
        }
        let set_done = |done: Vec<Vec<(f64, f64)>>| {
            *self.branch.borrow_mut() = Some(Branches { t0, t1, size, done });
        };
        set_done(Vec::new());
        let mut passes: Vec<Pass> = Vec::new();
        loop {
            let pieces = self.split_kinks(self.trace(c, t0, t1)?);
            let mut branch = self.branch.borrow_mut();
            let Some(b) = branch.as_mut() else { break };
            let before = b.done.len();
            for p in &pieces {
                b.add(p, dir);
            }
            // Ohne neuen Ast (höchstens einzelne Punkte) ist alles verfolgt.
            if b.done.len() == before {
                break;
            }
            passes.push(Pass {
                pieces,
                cache: self.cache.take(),
                done: before,
                used: self.used.get(),
            });
        }
        self.close_folds(&mut passes);
        let done = self
            .branch
            .borrow_mut()
            .take()
            .map_or_else(Vec::new, |b| b.done);
        let mut out = Vec::new();
        for pass in passes {
            set_done(done[..pass.done].to_vec());
            self.cache.replace(pass.cache);
            self.used.set(pass.used);
            out.extend(self.fit_pieces(c, pass.pieces)?);
        }
        Ok(Some(out))
    }

    /// Wo zwei Äste ineinander übergehen (die Richtung berührt das Ziel nur noch), enden beide
    /// dicht daneben: Sie bekommen denselben Endpunkt dazwischen, damit die Schlaufe schließt.
    fn close_folds(&self, passes: &mut [Pass]) {
        // Ende: Durchgang, Stück, am Schluss des Stücks, Abtastpunkt, Länge des Stücks.
        let mut ends: Vec<(usize, usize, bool, Sample, f64)> = Vec::new();
        for (i, pass) in passes.iter().enumerate() {
            for (k, p) in pass.pieces.iter().enumerate() {
                let hits: Vec<DVec3> = p.iter().filter_map(Sample::hp).collect();
                let length = hits.windows(2).map(|w| w[0].distance(w[1])).sum();
                if let ([first, .., last], true) = (p.as_slice(), length > 0.0) {
                    ends.push((i, k, false, *first, length));
                    ends.push((i, k, true, *last, length));
                }
            }
        }
        let lin = self.tol.linear;
        let mut used = vec![false; ends.len()];
        for i in 0..ends.len() {
            for j in i + 1..ends.len() {
                let (a, b) = (ends[i], ends[j]);
                let (Some(ha), Some(hb)) = (a.3.h, b.3.h) else {
                    continue;
                };
                // Eingegrenzt ist die Quelle auf `lin`; quer zur Umkehr sind das `√(lin · Länge)`.
                let reach = 4.0 * (lin * a.4.min(b.4)).sqrt();
                if used[i]
                    || used[j]
                    || (a.0, a.1) == (b.0, b.1)
                    || a.3.q.distance(b.3.q) > 2.0 * lin
                    || ha.p.distance(hb.p) > reach
                {
                    continue;
                }
                (used[i], used[j]) = (true, true);
                let p = (ha.p + hb.p) * 0.5;
                for (pass, k, tail, s, _) in [a, b] {
                    let joint = Sample {
                        h: s.h.map(|h| Hit { p, ..h }),
                        ..s
                    };
                    let piece = &mut passes[pass].pieces[k];
                    let at = if tail { piece.len() } else { 0 };
                    if s.hp().is_some_and(|h| h.distance(p) <= 0.01 * lin) {
                        piece[at.saturating_sub(1)] = joint;
                    } else {
                        piece.insert(at, joint);
                    }
                }
            }
        }
    }

    /// Ein Durchgang: abtasten und in Stücke teilen (Spec 6, Schritte 1 und 4).
    fn trace(&self, c: &Curve, t0: f64, t1: f64) -> Result<Vec<Vec<Sample>>, ProjectError> {
        self.cache.borrow_mut().clear();
        let samples = self.adaptive(c, t0, t1)?;
        self.used.set(samples.len());
        let closed = c
            .period()
            .is_some_and(|p| ((t1 - t0).abs() - p).abs() < 1e-9)
            || c.point(t0).distance(c.point(t1)) <= self.tol.linear;
        self.pieces(c, &samples, closed)
    }

    /// Knickt der Ast beim Verfolgen aller Äste zwischen `a` und `b` noch merklich? Glatte Stellen
    /// werden beim Halbieren flach, an einer Körperkante bleibt der Winkel.
    fn kinked(&self, a: DVec3, m: DVec3, b: DVec3) -> bool {
        self.branch.borrow().is_some()
            && turn(a, m, b) > KINK_ANGLE
            && seg_distance(m, a, b) > 0.25 * self.tol.linear
    }

    /// Teilt die Stücke an Knicken (Körperkanten, sich kreuzende Äste): Ein Spline läuft dort
    /// nicht hindurch. Dort liegen die Punkte nach dem Halbieren dicht beieinander
    /// ([`Projector::kinked`]), an glatten Stellen nicht.
    fn split_kinks(&self, pieces: Vec<Vec<Sample>>) -> Vec<Vec<Sample>> {
        let near = 10.0 * self.tol.linear;
        let mut out = Vec::new();
        for p in pieces {
            let angle = |i: usize| match (p[i - 1].hp(), p[i].hp(), p[i + 1].hp()) {
                (Some(a), Some(m), Some(b)) if a.distance(m).min(m.distance(b)) <= 2.0 * near => {
                    turn(a, m, b)
                }
                _ => 0.0,
            };
            let mut start = 0;
            let mut last: Option<usize> = None;
            for i in 1..p.len().saturating_sub(1) {
                let close = last.is_some_and(|l| match (p[l].hp(), p[i].hp()) {
                    (Some(a), Some(b)) => a.distance(b) <= near,
                    _ => false,
                });
                if angle(i) > 2.0 * KINK_ANGLE && !close {
                    out.push(p[start..=i].to_vec());
                    start = i;
                    last = Some(i);
                }
            }
            out.push(p[start..].to_vec());
        }
        out
    }

    /// Zulässige Abweichung der Sehnen beim Abtasten. Beim Verfolgen aller Äste reicht ein
    /// gröberes Netz: Der Spline (Grad 3) ist zwischen den Punkten viel genauer als die Sehne, und
    /// [`Projector::fit_refined`] verfeinert, wo es nicht reicht. Mit der Toleranz selbst wäre der
    /// Deckel der Abtastpunkte schon vor den Umkehrstellen verbraucht.
    fn chord(&self) -> f64 {
        let lin = self.tol.linear;
        match &*self.branch.borrow() {
            Some(b) => lin.max(0.1 * (lin * b.size).sqrt()),
            None => lin,
        }
    }

    /// Adaptives Abtasten: Abschnitte werden halbiert, solange die Sehne an der Quelle oder an
    /// den Treffern mehr als die Toleranz abweicht oder in der Mitte ein Treffer auftaucht oder
    /// fehlt. Abschnitte mit nur einem getroffenen Ende bleiben (die Stelle grenzt
    /// [`Projector::pieces`] ein). Höchstens [`MAX_SURFACE_SAMPLES`] Punkte.
    fn adaptive(&self, c: &Curve, t0: f64, t1: f64) -> Result<Vec<Sample>, ProjectError> {
        let mut s: Vec<Sample> = Vec::with_capacity(START_INTERVALS + 1);
        for i in 0..=START_INTERVALS {
            let mut hint = s.last().and_then(|p: &Sample| p.h);
            // Beim Verfolgen aller Äste in der bisherigen Richtung weiter: Wo sich zwei kreuzen,
            // sind beide gleich nah.
            if self.branch.borrow().is_some()
                && let (Some(h), Some(before)) =
                    (hint.as_mut(), i.checked_sub(2).and_then(|k| s[k].hp()))
            {
                h.p = 2.0 * h.p - before;
            }
            s.push(self.sample(c, t0 + (t1 - t0) * i as f64 / START_INTERVALS as f64, hint)?);
        }
        // `open[i]`: Abschnitt `s[i]`–`s[i + 1]` ist noch zu prüfen.
        let mut open = vec![true; s.len() - 1];
        let lin = self.chord();
        while open.iter().any(|o| *o) && s.len() < MAX_SURFACE_SAMPLES {
            let mut ns = vec![s[0]];
            let mut no = Vec::new();
            for i in 0..s.len() - 1 {
                let (a, b) = (s[i], s[i + 1]);
                if !open[i] || ns.len() + (s.len() - i) >= MAX_SURFACE_SAMPLES {
                    ns.push(b);
                    no.push(false);
                    continue;
                }
                let m = self.mid(c, &a, &b)?;
                let split = seg_distance(m.q, a.q, b.q) > lin
                    || match (a.hp(), m.hp(), b.hp()) {
                        (Some(ha), Some(hm), Some(hb)) => {
                            self.continuous(ha, hm, a.q, m.q)
                                && self.continuous(hm, hb, m.q, b.q)
                                && (seg_distance(hm, ha, hb) > lin || self.kinked(ha, hm, hb))
                        }
                        (Some(_), None, Some(_)) | (None, Some(_), None) => true,
                        _ => false,
                    };
                if split {
                    ns.push(m);
                    ns.push(b);
                    no.push(true);
                    no.push(true);
                } else {
                    ns.push(b);
                    no.push(false);
                }
            }
            s = ns;
            open = no;
        }
        Ok(s)
    }

    /// Grenzt die Stelle zwischen dem guten Abtastpunkt `good` und dem schlechten `bad` (kein
    /// Treffer oder Sprung) ein und liefert den letzten guten Punkt nahe an `bad`.
    /// Der Deckel der Abtastpunkte gilt hier nicht: Es kommt nur ein Punkt hinzu, und ohne das
    /// Eingrenzen endete das Stück bis zu einen Abtastabstand vor dem Flächenrand.
    fn edge(&self, c: &Curve, good: Sample, bad: Sample) -> Result<Sample, ProjectError> {
        let (mut g, mut b) = (good, bad);
        for _ in 0..EDGE_BISECTIONS {
            if g.q.distance(b.q) <= 0.5 * self.tol.linear {
                break;
            }
            let m = self.sample(c, 0.5 * (g.t + b.t), g.h)?;
            if self.linked(&g, &m) {
                g = m;
            } else {
                b = m;
            }
        }
        Ok(g)
    }

    /// Teilt die Abtastpunkte an Abrissen und Sprüngen in Stücke (Spec 6, Schritt 4); die Enden
    /// werden eingegrenzt. Bei einer geschlossenen Quelle werden das erste und das letzte Stück
    /// über die Naht verbunden.
    fn pieces(
        &self,
        c: &Curve,
        s: &[Sample],
        closed: bool,
    ) -> Result<Vec<Vec<Sample>>, ProjectError> {
        let mut pieces: Vec<Vec<Sample>> = Vec::new();
        let mut cur: Vec<Sample> = Vec::new();
        for i in 0..s.len() {
            if s[i].h.is_none() {
                continue;
            }
            if cur.is_empty() && i > 0 {
                // Anfang eines Stücks: zur vorigen Stelle hin eingrenzen.
                let e = self.edge(c, s[i], s[i - 1])?;
                if e.t != s[i].t {
                    cur.push(e);
                    self.used.set(self.used.get() + 1);
                }
            }
            cur.push(s[i]);
            if i + 1 == s.len() || !self.linked(&s[i], &s[i + 1]) {
                if i + 1 < s.len() {
                    let e = self.edge(c, s[i], s[i + 1])?;
                    if e.t != s[i].t {
                        cur.push(e);
                        self.used.set(self.used.get() + 1);
                    }
                }
                pieces.push(std::mem::take(&mut cur));
            }
        }
        // Über die Naht: Das letzte Stück endet am Ende, das erste beginnt am Anfang.
        if closed && pieces.len() > 1 {
            let first_at_start = pieces[0][0].t == s[0].t;
            let last_at_end = pieces
                .last()
                .and_then(|p| p.last())
                .is_some_and(|l| l.t == s[s.len() - 1].t);
            // Verbunden wird nur, was an der Naht zusammenhängt: Liegen die Treffer von Anfang
            // und Ende auf verschiedenen Blättern, bleiben es zwei Stücke (Gesamtprüfung).
            let seam_linked = match (pieces[0].first(), pieces.last().and_then(|p| p.last())) {
                (Some(head), Some(tail)) => self.linked(tail, head),
                _ => false,
            };
            if first_at_start && last_at_end && seam_linked {
                let mut joined = pieces.pop().unwrap_or_default();
                let head = std::mem::take(&mut pieces[0]);
                // Der erste Punkt des Kopfstücks ist derselbe wie der letzte des Schwanzes.
                joined.extend(head.into_iter().skip(1));
                pieces[0] = joined;
            }
        }
        Ok(pieces)
    }

    /// Nähert ein Stück als Spline (Grad 3) an (siehe [`Projector::fit_refined`]). Lässt sich die
    /// Toleranz nicht halten, wird das Stück in der Mitte geteilt und jede Hälfte für sich
    /// angenähert; die Schranke wird nie gelockert. Ist auch das nicht mehr möglich (Stück aus
    /// zwei Punkten, Deckel der Abtastpunkte erreicht), gibt es [`ProjectError::TooSlow`].
    fn fit_piece(&self, c: &Curve, p: Vec<Sample>) -> Result<Vec<Included>, ProjectError> {
        match self.fit_refined(c, p)? {
            Fitted::Done(g) => Ok(g.into_iter().collect()),
            Fitted::Split(p) => {
                if p.len() < 3 {
                    return Err(ProjectError::TooSlow);
                }
                let k = p.len() / 2;
                let mut out = self.fit_piece(c, p[..=k].to_vec())?;
                out.extend(self.fit_piece(c, p[k..].to_vec())?);
                Ok(out)
            }
        }
    }

    /// Annäherung mit der Schranke `tol.linear` und Prüfung an den Mittelpunkten; wo die
    /// Abweichung darüber liegt, wird verfeinert (höchstens [`MAX_REFINE`]-mal, solange der
    /// Deckel [`MAX_SURFACE_SAMPLES`] es zulässt). Bleibt eine Abweichung über der Toleranz oder
    /// scheitert die Annäherung, ist das Stück zu teilen.
    fn fit_refined(&self, c: &Curve, mut p: Vec<Sample>) -> Result<Fitted, ProjectError> {
        let lin = self.tol.linear;
        let rounds = if self.branch.borrow().is_some() {
            MAX_REFINE_BRANCH
        } else {
            MAX_REFINE
        };
        for round in 0..=rounds {
            self.check()?;
            let pts: Vec<DVec3> = p
                .iter()
                .filter_map(|s| s.hp().map(|h| self.frame.to_local(h)))
                .collect();
            let length: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            if pts.len() < 2 || length <= lin {
                return Ok(Fitted::Done(None));
            }
            let fitted = fit(&pts, lin);
            // Die Annäherung selbst kann teuer sein: Zeitgrenze gleich danach prüfen.
            self.check()?;
            let Some(curve) = fitted else {
                return Ok(Fitted::Split(p));
            };
            let mut near = Near::new(&curve, pts.len());
            let mut np = vec![p[0]];
            let (mut bad, mut added) = (false, false);
            for w in p.windows(2) {
                let (a, b) = (w[0], w[1]);
                if self.linked(&a, &b) {
                    let m = self.mid(c, &a, &b)?;
                    if self.linked(&a, &m)
                        && self.linked(&m, &b)
                        && m.hp()
                            .is_some_and(|h| near.exceeds(self.frame.to_local(h), lin))
                    {
                        bad = true;
                        if round < rounds && self.used.get() < MAX_SURFACE_SAMPLES {
                            np.push(m);
                            self.used.set(self.used.get() + 1);
                            added = true;
                        }
                    }
                }
                np.push(b);
            }
            self.check()?;
            if !bad {
                return Ok(Fitted::Done(Some(Included::Spline { curve })));
            }
            if !added {
                return Ok(Fitted::Split(np));
            }
            p = np;
        }
        Ok(Fitted::Split(p))
    }
}

thread_local! {
    /// Künstliche Verzögerung jeder Annäherung (nur für Tests, siehe [`slow_fit_for_tests`]).
    static FIT_DELAY: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// Zeitgrenze der Neuberechnung, wenn ein Test sie ändert (siehe
    /// [`recompute_budget_for_tests`]).
    static RECOMPUTE_BUDGET: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// Zeitgrenze für die Anlage im Dialog (Spec 6) und die Neuberechnung (Spec 10):
/// [`SURFACE_PROJECT_BUDGET`], außer ein Test hat sie im laufenden Thread geändert.
pub fn surface_budget() -> Duration {
    RECOMPUTE_BUDGET
        .with(Cell::get)
        .unwrap_or(SURFACE_PROJECT_BUDGET)
}

/// Zeitgrenze für die Neuberechnung (Spec 10), siehe [`surface_budget`].
pub(crate) fn recompute_budget() -> Duration {
    surface_budget()
}

/// Setzt im aufrufenden Thread die Zeitgrenze von Anlage und Neuberechnung auf `budget`, bis der
/// Wächter fällt (nur für Tests: belegt, dass eine zu lange Rechnung nichts anlegt bzw. die Lage
/// stehen lässt).
#[doc(hidden)]
#[must_use]
pub fn recompute_budget_for_tests(budget: Duration) -> RecomputeBudgetGuard {
    let previous = RECOMPUTE_BUDGET.with(|c| c.replace(Some(budget)));
    RecomputeBudgetGuard { previous }
}

/// Stellt beim Fallen die vorige Zeitgrenze wieder her.
#[doc(hidden)]
pub struct RecomputeBudgetGuard {
    previous: Option<Duration>,
}

impl Drop for RecomputeBudgetGuard {
    fn drop(&mut self) {
        RECOMPUTE_BUDGET.with(|c| c.set(self.previous));
    }
}

/// Verlangsamt im aufrufenden Thread jede Annäherung um `delay`, bis der Wächter fällt (nur für
/// Tests: belegt, dass die Zeitgrenze auch die Annäherung erfasst).
#[doc(hidden)]
#[must_use]
pub fn slow_fit_for_tests(delay: Duration) -> SlowFitGuard {
    let previous = FIT_DELAY.with(|c| c.replace(delay));
    SlowFitGuard { previous }
}

/// Stellt beim Fallen die vorige Verzögerung wieder her.
#[doc(hidden)]
pub struct SlowFitGuard {
    previous: Duration,
}

impl Drop for SlowFitGuard {
    fn drop(&mut self) {
        FIT_DELAY.with(|c| c.set(self.previous));
    }
}

/// Dichte des Rasters von [`Near`]: Rasterpunkte je angenähertem Punkt.
const NEAR_GRID_PER_POINT: usize = 8;
/// [`Near`] sucht so viele Rasterpunkte ohne Besserung weiter, bevor es aufhört.
const NEAR_LOOKAHEAD: usize = 32;
/// [`Near`] beginnt so viele Rasterpunkte vor dem letzten Treffer.
const NEAR_LOOKBACK: usize = 2;

/// Abstand zu einer angenäherten Kurve für Punkte, die in ihrer Laufrichtung nacheinander geprüft
/// werden (die Mittelpunkte der Abtastung). Ein Raster der Kurve wird einmal gerechnet; je Punkt
/// läuft die Suche vom letzten Treffer aus vorwärts, solange sie näher kommt, dann folgt Newton
/// (eine obere Schranke des wahren Abstands). Nur wenn das die Schranke überschreitet, sucht
/// [`NurbsCurve::distance_to`] über die ganze Kurve. Die Schranke wird dadurch nie lockerer: Als
/// nah genug gilt ein Punkt nur, wenn ein echter Kurvenpunkt so nah liegt; der Aufwand ist aber
/// etwa linear statt quadratisch in der Punktzahl.
struct Near<'a> {
    curve: &'a NurbsCurve,
    us: Vec<f64>,
    pts: Vec<DVec3>,
    cursor: usize,
}

impl<'a> Near<'a> {
    fn new(curve: &'a NurbsCurve, points: usize) -> Self {
        let (a, b) = curve.domain();
        let m = (NEAR_GRID_PER_POINT * points).max(16);
        let us: Vec<f64> = (0..=m).map(|i| a + (b - a) * i as f64 / m as f64).collect();
        let pts = us.iter().map(|&u| curve.point(u)).collect();
        Self {
            curve,
            us,
            pts,
            cursor: 0,
        }
    }

    /// Liegt `p` weiter als `lin` von der Kurve entfernt?
    fn exceeds(&mut self, p: DVec3, lin: f64) -> bool {
        let n = self.pts.len();
        let start = self.cursor.saturating_sub(NEAR_LOOKBACK);
        let (mut best, mut bd) = (start, self.pts[start].distance_squared(p));
        let (mut i, mut since) = (start, 0);
        while i + 1 < n && since < NEAR_LOOKAHEAD {
            i += 1;
            let d = self.pts[i].distance_squared(p);
            if d < bd {
                (best, bd, since) = (i, d, 0);
            } else {
                since += 1;
            }
        }
        self.cursor = best;
        let local = [best.saturating_sub(1), best, (best + 1).min(n - 1)]
            .into_iter()
            .map(|k| self.curve.distance_near(p, self.us[k]))
            .fold(f64::INFINITY, f64::min);
        // Liegt die obere Schranke innerhalb, ist der Punkt sicher nah genug; sonst entscheidet
        // die globale Suche wie bisher (auch bei NaN).
        local > lin && self.curve.distance_to(p) > lin
    }
}

/// Annäherung mit der Schranke `lin` (nie gelockert).
pub(crate) fn fit(pts: &[DVec3], lin: f64) -> Option<NurbsCurve> {
    let delay = FIT_DELAY.with(Cell::get);
    if !delay.is_zero() {
        std::thread::sleep(delay);
    }
    NurbsCurve::fit(pts, lin).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projector() -> Projector {
        Projector {
            targets: vec![Target::Plane(Frame::WORLD)],
            dir: None,
            tol: Tolerance::default(),
            start: Instant::now(),
            budget: Cell::new(Duration::from_secs(60)),
            frame: Frame::WORLD,
            cache: RefCell::new(HashMap::new()),
            used: Cell::new(0),
            branch: RefCell::new(None),
        }
    }

    /// Gesamtprüfung (Naht): Erstes und letztes Stück einer geschlossenen Quelle werden nur
    /// verbunden, wenn ihre Treffer an der Naht zusammenhängen. Liegen sie auf verschiedenen
    /// Blättern, bleiben es zwei Stücke (sonst spränge der Spline quer von Blatt zu Blatt).
    #[test]
    fn seam_joins_only_linked_pieces() {
        let pts = vec![DVec3::ZERO, DVec3::X, DVec3::Y];
        let c = Curve::nurbs(
            NurbsCurve::new(1, vec![0.0, 0.0, 0.5, 1.0, 1.0], pts, vec![1.0; 3]).unwrap(),
        );
        // Alle Quellpunkte an derselben Stelle: Das Eingrenzen der Enden rechnet dann nichts.
        let at = |t: f64, p: Option<DVec3>| Sample {
            t,
            q: DVec3::ZERO,
            h: p.map(|p| Hit {
                p,
                target: 0,
                uv: (0.0, 0.0),
            }),
        };
        let (a, b) = (DVec3::new(0.0, 0.0, 1.0), DVec3::new(0.0, 0.0, -1.0));
        let pr = projector();
        let apart = [
            at(0.0, Some(a)),
            at(0.25, None),
            at(0.5, Some(b)),
            at(1.0, Some(b)),
        ];
        assert_eq!(pr.pieces(&c, &apart, true).unwrap().len(), 2);
        let together = [
            at(0.0, Some(a)),
            at(0.25, None),
            at(0.5, Some(a)),
            at(1.0, Some(a)),
        ];
        assert_eq!(pr.pieces(&c, &together, true).unwrap().len(), 1);
    }

    /// Fix-Runde 1: Eine Quelle mit Knick (Polygonzug Grad 1) wird nicht mit gelockerter
    /// Schranke angenähert, sondern dichter geteilt; jede Abweichung bleibt ≤ Toleranz.
    #[test]
    fn kink_is_split_not_loosened() {
        let tol = Tolerance {
            linear: 1e-6,
            ..Tolerance::default()
        };
        let pts = [
            DVec3::new(0.0, 0.0, 1.0),
            DVec3::new(5.0, 5.0, 1.0),
            DVec3::new(10.0, 0.0, 1.0),
        ];
        let v =
            NurbsCurve::new(1, vec![0.0, 0.0, 0.5, 1.0, 1.0], pts.to_vec(), vec![1.0; 3]).unwrap();
        let c = Curve::nurbs(v);
        let pr = Projector {
            targets: vec![Target::Plane(Frame::WORLD)],
            dir: None,
            tol,
            start: Instant::now(),
            budget: Cell::new(Duration::from_secs(60)),
            frame: Frame::WORLD,
            cache: RefCell::new(HashMap::new()),
            used: Cell::new(0),
            branch: RefCell::new(None),
        };
        let got = pr.project_curve(&c, 0.0, 1.0).unwrap();
        assert!(!got.is_empty());
        let flat = |p: DVec3| DVec3::new(p.x, p.y, 0.0);
        let (a, m, b) = (flat(pts[0]), flat(pts[1]), flat(pts[2]));
        for g in &got {
            let Included::Spline { curve } = g else {
                panic!("{g:?}");
            };
            let (t0, t1) = curve.domain();
            for i in 0..=400 {
                let p = curve.point(t0 + (t1 - t0) * i as f64 / 400.0);
                let gap = seg_distance(p, a, m).min(seg_distance(p, m, b));
                assert!(gap <= tol.linear, "Abweichung {gap} bei {p:?}");
            }
        }
    }
}
