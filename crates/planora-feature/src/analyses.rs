//! Analysen im Dokument (Schwerpunkt 10b, Querschnitt 10c): eine gemeinsame Liste mit einem
//! gemeinsamen Zähler für die Kennungen. Analysen zählen wie das Material zu den Anmerkungen:
//! Die Setter erhöhen [`Document::edit_count`], nie [`Document::model_edit_count`]; die
//! Oberfläche macht daraus genau einen Rückgängig-Schritt.

use crate::error::FeatureError;
use crate::isocurves::{IsoParams, IsoUv};
use crate::materials::{DocMaterials, MAX_MATERIAL_TEXT_CHARS};
use crate::model::Document;
use crate::planes::PlaneBase;
use crate::pull_direction::{DirectionRef, PullDirection};
use crate::refs::{EdgeRef, FaceRef};
use planora_drawing::BodyKey;
use planora_i18n::tr;
use planora_math::{DQuat, DVec3, Frame};
use planora_sketch::comb::{COMB_DENSITY, COMB_SCALE_MAX, CombSettings};
use std::collections::HashSet;

/// Höchstzahl der Analysen (alle Arten zusammen).
pub const MAX_ANALYSES: usize = 10_000;
/// Höchstzahl der Körper einer Schwerpunkt-Analyse.
pub const MAX_ANALYSIS_BODIES: usize = 100_000;
/// Höchstzahl der einzeln gewählten Flächen einer Isokurven-Analyse.
pub const MAX_ANALYSIS_FACES: usize = 1000;
/// Höchstzahl der Kanten einer Krümmungskamm-Analyse.
pub const MAX_ANALYSIS_EDGES: usize = 1000;
/// Wenigste Isokurven je Richtung.
pub const ISO_COUNT_MIN: u8 = 1;
/// Meiste Isokurven je Richtung.
pub const ISO_COUNT_MAX: u8 = 20;
/// Vorgabe der Isokurven je Richtung.
pub const ISO_COUNT_DEFAULT: u8 = 5;
/// Hellgrau: Vorgabe der Schnittfarbe „Eigene“.
pub const SECTION_DEFAULT_GRAY: [u8; 3] = [200, 200, 200];

/// Abstand zur Normale (in Grad), unter dem die Drehachse von der Welt-X- auf die Welt-Y-Achse
/// wechselt.
const AXIS_SWITCH_DEG: f64 = 10.0;

/// Wenigste Streifenwiederholungen der Zebra-Analyse.
pub const ZEBRA_REPETITIONS_MIN: u32 = 1;
/// Meiste Streifenwiederholungen der Zebra-Analyse.
pub const ZEBRA_REPETITIONS_MAX: u32 = 100;
/// Vorgabe der Streifenwiederholungen (wie Fusion).
pub const ZEBRA_REPETITIONS_DEFAULT: u32 = 20;
/// Größte Skala der Krümmungskarte (Regler 0 bis 100).
pub const CURVATURE_SCALE_MAX: u32 = 100;
/// Vorgabe der Skala der Krümmungskarte.
pub const CURVATURE_SCALE_DEFAULT: u32 = 50;
/// Vorgabe der Höchst- und Mindestgrenze der Hauptkrümmung in 1/mm.
pub const CURVATURE_LIMIT_DEFAULT: f64 = 0.1;
/// Vorgabe des Minimalradius in mm.
pub const MIN_RADIUS_DEFAULT_MM: f64 = 1.0;
/// Vorgabe des größten Werkzeugradius in mm.
pub const TOOL_RADIUS_DEFAULT_MM: f64 = 25.0;
/// Kleinster zulässiger Zahlenwert der Krümmungs- und Radiuseingaben.
pub const ANALYSIS_VALUE_MIN: f64 = 1e-6;
/// Größter zulässiger Zahlenwert der Krümmungs- und Radiuseingaben.
pub const ANALYSIS_VALUE_MAX: f64 = 1e6;
/// Größte Deckkraft der Zebra-Streifen in Prozent.
pub const ZEBRA_OPACITY_MAX: u32 = 100;
/// Vorgabe der Deckkraft in Prozent.
pub const ZEBRA_OPACITY_DEFAULT: u32 = 100;
/// Toleranz der Längen-, Orthogonalitäts- und Händigkeitsprüfung einer fixierten Kamera.
const ZEBRA_VIEW_TOLERANCE: f64 = 1e-4;

/// Farbe der Schnittfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionColor {
    /// Farbe des geschnittenen Körpers.
    FromBody,
    /// Eigene Farbe (RGB).
    Custom([u8; 3]),
}

/// Eingaben einer Querschnittanalyse. Längen in mm, Winkel in Grad.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionDef {
    /// Bezugsebene: Grundebene, Konstruktionsebene oder ebene Fläche.
    pub base: PlaneBase,
    /// Verschiebung entlang der Normale der Bezugsebene.
    pub offset_mm: f64,
    /// Drehung um die Achse der Schnittebene (siehe [`section_plane`]), −180 bis 180.
    pub angle_deg: f64,
    /// Wechselt die ausgeblendete Seite.
    pub flipped: bool,
    pub color: SectionColor,
    /// Schraffur auf der Schnittfläche zeigen.
    pub hatch: bool,
}

impl SectionDef {
    /// Grundwerte: Abstand 0, Winkel 0, nicht umgekehrt, Farbe aus dem Körper, Schraffur an.
    pub fn new(base: PlaneBase) -> SectionDef {
        SectionDef {
            base,
            offset_mm: 0.0,
            angle_deg: 0.0,
            flipped: false,
            color: SectionColor::FromBody,
            hatch: true,
        }
    }

    /// Endliche Zahlen und Winkel im Bereich −180 bis 180.
    fn is_valid(&self) -> bool {
        self.offset_mm.is_finite() && self.angle_deg.is_finite() && self.angle_deg.abs() <= 180.0
    }
}

/// Richtung der Zebra-Streifen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ZebraDirection {
    /// Senkrechte Streifen (Vorgabe wie Fusion).
    #[default]
    Vertical,
    /// Waagrechte Streifen.
    Horizontal,
}

/// Eingefrorene Kamera der Zebra-Analyse („Streifen fixieren“): Augpunkt und Blickbasis in
/// Weltkoordinaten. `back` zeigt vom Ziel zum Auge; `right × up == back` (rechtshändig).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZebraView {
    pub eye: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    pub back: DVec3,
}

impl ZebraView {
    /// Baut aus verrauschten Achsen eine saubere Basis (f64-Gram-Schmidt): `right` normiert,
    /// `up` ohne `right`-Anteil normiert, `back = right × up`.
    pub fn orthonormal(eye: DVec3, right: DVec3, up: DVec3) -> ZebraView {
        let right = right.normalize();
        let up = (up - right * up.dot(right)).normalize();
        ZebraView {
            eye,
            right,
            up,
            back: right.cross(up),
        }
    }

    /// Alle Werte endlich, die Achsen Einheitsvektoren, paarweise senkrecht und rechtshändig
    /// (alles auf 1e-4).
    fn is_valid(&self) -> bool {
        let v = [self.eye, self.right, self.up, self.back];
        if !v.iter().all(|x| x.is_finite()) {
            return false;
        }
        let t = ZEBRA_VIEW_TOLERANCE;
        let unit = |a: DVec3| (a.length() - 1.0).abs() <= t;
        unit(self.right)
            && unit(self.up)
            && unit(self.back)
            && self.right.dot(self.up).abs() <= t
            && self.right.dot(self.back).abs() <= t
            && self.up.dot(self.back).abs() <= t
            && (self.right.cross(self.up) - self.back).length() <= t
    }
}

/// Eingaben einer Zebra-Analyse (Fusion: Prüfen > Zebra-Analyse).
#[derive(Clone, Debug, PartialEq)]
pub struct ZebraDef {
    /// Die analysierten Körper (ohne Doppelte).
    pub bodies: Vec<BodyKey>,
    pub direction: ZebraDirection,
    /// Streifenwiederholungen, 1 bis 100.
    pub repetitions: u32,
    /// Deckkraft der Streifen in Prozent, 0 bis 100.
    pub opacity_pct: u32,
    /// Eingefrorene Kamera („Streifen fixieren“); `None` folgt der Ansicht.
    pub fixed: Option<ZebraView>,
    /// „Hohe Qualität“.
    pub high_quality: bool,
}

impl ZebraDef {
    /// Vorgaben wie Fusion: senkrecht, 20 Wiederholungen, Deckkraft 100 %, nicht fixiert,
    /// normale Qualität.
    pub fn new(bodies: Vec<BodyKey>) -> ZebraDef {
        ZebraDef {
            bodies: unique_bodies(bodies),
            direction: ZebraDirection::default(),
            repetitions: ZEBRA_REPETITIONS_DEFAULT,
            opacity_pct: ZEBRA_OPACITY_DEFAULT,
            fixed: None,
            high_quality: false,
        }
    }

    /// Zahlen im Bereich, Körperzahl in der Grenze und eine fixierte Kamera sauber.
    pub fn is_valid(&self) -> bool {
        (ZEBRA_REPETITIONS_MIN..=ZEBRA_REPETITIONS_MAX).contains(&self.repetitions)
            && self.opacity_pct <= ZEBRA_OPACITY_MAX
            && self.bodies.len() <= MAX_ANALYSIS_BODIES
            && self.fixed.is_none_or(|v| v.is_valid())
    }
}

/// Art der Krümmungskarte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CurvatureKind {
    /// Gaußsche Krümmung.
    #[default]
    Gauss,
    /// Kleinere Hauptkrümmung (mit Höchstgrenze).
    PrincipalMin,
    /// Größere Hauptkrümmung (mit Mindestgrenze).
    PrincipalMax,
}

/// Darstellung der Krümmungskarte.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CurvatureStyle {
    /// Glatter Farbverlauf.
    #[default]
    Smooth,
    /// Farbbänder.
    Bands,
}

/// Vorgabe des Entformwinkels in Grad (Start −2°, Stopp +2°, wie Fusion).
pub const DRAFT_ANGLE_DEFAULT: f64 = 2.0;
/// Vorgabe der Toleranzzone in Grad als Versatz zum Winkel (Toleranz-Start = Start − 0,5°,
/// Toleranz-Stopp = Stopp + 0,5°, wie Fusion; TP 10 Paket 3, Task 11). Gespeichert werden
/// weiter die absoluten Winkel, ältere Dateien behalten ihre Werte (früher ±3° absolut).
pub const DRAFT_TOLERANCE_DEFAULT: f64 = 0.5;
/// Größter Versatz der Toleranz zum Winkel in Grad bei der Eingabe (wie Fusion).
pub const DRAFT_TOLERANCE_OFFSET_MAX: f64 = 5.0;
/// Größter Winkelbetrag bei der Eingabe im Fenster in Grad (wie Fusion). Gespeicherte Werte bis
/// [`DRAFT_ANGLE_MAX`] bleiben gültig.
pub const DRAFT_ANGLE_INPUT_MAX: f64 = 15.0;
/// Größter Winkelbetrag der Entformschräge in Grad.
pub const DRAFT_ANGLE_MAX: f64 = 90.0;

/// Ist `v` endlich und im zulässigen Bereich der Krümmungs- und Radiuseingaben?
fn analysis_value_ok(v: f64) -> bool {
    v.is_finite() && (ANALYSIS_VALUE_MIN..=ANALYSIS_VALUE_MAX).contains(&v)
}

/// Eingaben einer Krümmungskarte (Fusion: Prüfen > Krümmungskarte).
#[derive(Clone, Debug, PartialEq)]
pub struct CurvatureDef {
    /// Die analysierten Körper (ohne Doppelte).
    pub bodies: Vec<BodyKey>,
    pub kind: CurvatureKind,
    pub style: CurvatureStyle,
    /// Skala, 0 bis 100.
    pub scale: u32,
    /// Höchstgrenze der kleineren Hauptkrümmung in 1/mm (immer gespeichert).
    pub upper_limit: f64,
    /// Mindestgrenze der größeren Hauptkrümmung in 1/mm (immer gespeichert).
    pub lower_limit: f64,
    /// Deckkraft in Prozent, 0 bis 100.
    pub opacity_pct: u32,
    /// „Hohe Qualität“.
    pub high_quality: bool,
}

impl CurvatureDef {
    /// Vorgaben: Gauß, glatt, Skala 50, Grenzen 0,1 1/mm, Deckkraft 100 %, normale Qualität.
    pub fn new(bodies: Vec<BodyKey>) -> CurvatureDef {
        CurvatureDef {
            bodies: unique_bodies(bodies),
            kind: CurvatureKind::default(),
            style: CurvatureStyle::default(),
            scale: CURVATURE_SCALE_DEFAULT,
            upper_limit: CURVATURE_LIMIT_DEFAULT,
            lower_limit: CURVATURE_LIMIT_DEFAULT,
            opacity_pct: ZEBRA_OPACITY_DEFAULT,
            high_quality: false,
        }
    }

    /// Zahlen endlich und im Bereich, Körperzahl in der Grenze.
    pub fn is_valid(&self) -> bool {
        self.scale <= CURVATURE_SCALE_MAX
            && analysis_value_ok(self.upper_limit)
            && analysis_value_ok(self.lower_limit)
            && self.opacity_pct <= ZEBRA_OPACITY_MAX
            && self.bodies.len() <= MAX_ANALYSIS_BODIES
    }
}

/// Eingaben einer Minimalradius-Analyse (Fusion: Prüfen > Minimalradius).
#[derive(Clone, Debug, PartialEq)]
pub struct MinRadiusDef {
    /// Die analysierten Körper (ohne Doppelte).
    pub bodies: Vec<BodyKey>,
    /// Größter Werkzeugradius in mm.
    pub tool_radius_mm: f64,
    /// Minimalradius in mm (höchstens der Werkzeugradius).
    pub min_radius_mm: f64,
    /// Deckkraft in Prozent, 0 bis 100.
    pub opacity_pct: u32,
    /// „Scharfe Kanten“.
    pub sharp_edges: bool,
}

impl MinRadiusDef {
    /// Vorgaben: Werkzeugradius 25 mm, Minimalradius 1 mm, Deckkraft 100 %, ohne scharfe Kanten.
    pub fn new(bodies: Vec<BodyKey>) -> MinRadiusDef {
        MinRadiusDef {
            bodies: unique_bodies(bodies),
            tool_radius_mm: TOOL_RADIUS_DEFAULT_MM,
            min_radius_mm: MIN_RADIUS_DEFAULT_MM,
            opacity_pct: ZEBRA_OPACITY_DEFAULT,
            sharp_edges: false,
        }
    }

    /// Radien endlich und im Bereich, Minimalradius höchstens Werkzeugradius.
    pub fn is_valid(&self) -> bool {
        analysis_value_ok(self.tool_radius_mm)
            && analysis_value_ok(self.min_radius_mm)
            && self.min_radius_mm <= self.tool_radius_mm
            && self.opacity_pct <= ZEBRA_OPACITY_MAX
            && self.bodies.len() <= MAX_ANALYSIS_BODIES
    }
}

/// Einstellungen des Kamms einer Analyse: dieselben Felder wie in der Skizze, aber eigene
/// Vorgaben ([`ANALYSIS_COMB_DEFAULT`]) und ein Maßstab ab [`ANALYSIS_COMB_SCALE_MIN`]
/// ([`analysis_comb_valid`]).
pub type CombDef = CombSettings;

/// Vorgabe des Kamms einer neuen Isokurven- oder Krümmungskamm-Analyse: Dichte 50 (Fusion,
/// `IsoCurveAnalysisInput`), Maßstab 1. Fusions Maßstab-Vorgabe 10 ist belegt, aber ihre Einheit
/// ist mit unserer (längster Zahn = 0,15 · Länge · Maßstab) nicht vergleichbar: eigene Vorgabe.
/// Der Skizzenkamm behält [`CombSettings::default`].
pub const ANALYSIS_COMB_DEFAULT: CombDef = CombSettings {
    density: 50,
    scale: 1.0,
};

/// Kleinster Maßstab des Kamms einer Analyse (Fusion: ab 0). Die Obergrenze ist die der Skizze
/// ([`COMB_SCALE_MAX`]).
pub const ANALYSIS_COMB_SCALE_MIN: f64 = 0.0;

/// Liegt der Kamm einer Analyse in seinen Bereichen? Dichte wie in der Skizze
/// ([`COMB_DENSITY`]), Maßstab von [`ANALYSIS_COMB_SCALE_MIN`] bis [`COMB_SCALE_MAX`].
pub fn analysis_comb_valid(c: &CombDef) -> bool {
    COMB_DENSITY.contains(&c.density)
        && c.scale.is_finite()
        && (ANALYSIS_COMB_SCALE_MIN..=COMB_SCALE_MAX).contains(&c.scale)
}

/// Ein Ziel der Isokurven: ein ganzer Körper oder eine einzelne Fläche.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceTarget {
    Body(BodyKey),
    Face(FaceRef),
}

/// Eingaben einer Isokurven-Analyse (Fusion: Prüfen > Isokurven).
#[derive(Clone, Debug, PartialEq)]
pub struct IsocurveDef {
    /// Die Ziele (ohne Doppelte, in der Reihenfolge der Wahl).
    pub targets: Vec<SurfaceTarget>,
    /// Welche Richtungen gezeichnet werden.
    pub uv: IsoUv,
    /// Linien je Richtung, [`ISO_COUNT_MIN`] bis [`ISO_COUNT_MAX`].
    pub count: u8,
    /// Krümmungskamm der Linien; `None`: kein Kamm.
    pub comb: Option<CombDef>,
}

impl IsocurveDef {
    /// Vorgaben: beide Richtungen, 5 Linien, ohne Kamm.
    pub fn new(targets: Vec<SurfaceTarget>) -> IsocurveDef {
        IsocurveDef {
            targets: unique_targets(targets),
            uv: IsoUv::Both,
            count: ISO_COUNT_DEFAULT,
            comb: None,
        }
    }

    /// Einstellungen für die Rechnung der Linien einer Fläche.
    pub fn params(&self) -> IsoParams {
        IsoParams {
            uv: self.uv,
            count: self.count,
            density: self.comb.map(|c| c.density),
        }
    }

    /// Anzahl im Bereich, Kamm gültig, nicht zu viele Ziele.
    pub fn is_valid(&self) -> bool {
        let bodies = self
            .targets
            .iter()
            .filter(|t| matches!(t, SurfaceTarget::Body(_)))
            .count();
        let faces = self.targets.len() - bodies;
        (ISO_COUNT_MIN..=ISO_COUNT_MAX).contains(&self.count)
            && self.comb.is_none_or(|c| analysis_comb_valid(&c))
            && bodies <= MAX_ANALYSIS_BODIES
            && faces <= MAX_ANALYSIS_FACES
    }
}

/// Eingaben einer Krümmungskamm-Analyse (Fusion: Prüfen > Krümmungskamm).
#[derive(Clone, Debug, PartialEq)]
pub struct CombAnalysisDef {
    /// Die Kanten (ohne Doppelte, in der Reihenfolge der Wahl).
    pub edges: Vec<EdgeRef>,
    pub comb: CombDef,
}

impl CombAnalysisDef {
    /// Vorgaben des Kamms wie bei den Isokurven: [`ANALYSIS_COMB_DEFAULT`] (Dichte 50, Maßstab 1).
    pub fn new(edges: Vec<EdgeRef>) -> CombAnalysisDef {
        CombAnalysisDef {
            edges: unique_edges(edges),
            comb: ANALYSIS_COMB_DEFAULT,
        }
    }

    /// Kamm gültig ([`analysis_comb_valid`]), nicht zu viele Kanten.
    pub fn is_valid(&self) -> bool {
        analysis_comb_valid(&self.comb) && self.edges.len() <= MAX_ANALYSIS_EDGES
    }
}

/// Eingaben einer Entformschrägen-Analyse (Fusion: Prüfen > Entformschräge). Winkel in Grad.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftDef {
    /// Die analysierten Körper (ohne Doppelte).
    pub bodies: Vec<BodyKey>,
    /// Entformungsrichtung samt Umkehr.
    pub direction: PullDirection,
    /// Startwinkel, −90 bis 0.
    pub angle_neg: f64,
    /// Stoppwinkel, 0 bis 90.
    pub angle_pos: f64,
    /// Toleranzzone eingeschaltet.
    pub tolerance: bool,
    /// Toleranz-Start, −90 bis Startwinkel (immer gespeichert).
    pub tolerance_neg: f64,
    /// Toleranz-Stopp, Stoppwinkel bis 90 (immer gespeichert).
    pub tolerance_pos: f64,
    /// Deckkraft in Prozent, 0 bis 100.
    pub opacity_pct: u32,
    /// „Hohe Qualität“.
    pub high_quality: bool,
}

impl DraftDef {
    /// Vorgaben wie Fusion: −2° bis +2°, Toleranzzone an mit 0,5° Versatz (−2,5° bis +2,5°),
    /// Deckkraft 100 %, normale Qualität.
    pub fn new(bodies: Vec<BodyKey>, direction: PullDirection) -> DraftDef {
        DraftDef {
            bodies: unique_bodies(bodies),
            direction,
            angle_neg: -DRAFT_ANGLE_DEFAULT,
            angle_pos: DRAFT_ANGLE_DEFAULT,
            tolerance: true,
            tolerance_neg: -DRAFT_ANGLE_DEFAULT - DRAFT_TOLERANCE_DEFAULT,
            tolerance_pos: DRAFT_ANGLE_DEFAULT + DRAFT_TOLERANCE_DEFAULT,
            opacity_pct: ZEBRA_OPACITY_DEFAULT,
            high_quality: false,
        }
    }

    /// Winkel endlich und geordnet (−90 ≤ Toleranz-Start ≤ Start ≤ 0 ≤ Stopp ≤ Toleranz-Stopp
    /// ≤ 90), auch bei ausgeschalteter Toleranzzone; Deckkraft und Körperzahl in der Grenze.
    pub fn is_valid(&self) -> bool {
        (-DRAFT_ANGLE_MAX..=self.angle_neg).contains(&self.tolerance_neg)
            && (self.tolerance_neg..=0.0).contains(&self.angle_neg)
            && (0.0..=self.tolerance_pos).contains(&self.angle_pos)
            && (self.angle_pos..=DRAFT_ANGLE_MAX).contains(&self.tolerance_pos)
            && self.opacity_pct <= ZEBRA_OPACITY_MAX
            && self.bodies.len() <= MAX_ANALYSIS_BODIES
    }
}

/// Welche Seiten die Zugänglichkeitsanalyse prüft.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccessSides {
    /// Aus der gewählten Richtung.
    #[default]
    One,
    /// Aus der umgekehrten Richtung.
    Flipped,
    /// Aus beiden Richtungen.
    Both,
}

/// Eingaben einer Zugänglichkeitsanalyse (Fusion: Prüfen > Zugänglichkeit).
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibilityDef {
    /// Die analysierten Körper (ohne Doppelte).
    pub bodies: Vec<BodyKey>,
    /// Blickrichtung.
    pub direction: DirectionRef,
    /// Welche Seiten geprüft werden (Vorgabe: Richtung 1).
    pub sides: AccessSides,
    /// Deckkraft in Prozent, 0 bis 100.
    pub opacity_pct: u32,
}

impl AccessibilityDef {
    /// Vorgaben: eine Seite, Deckkraft 100 %.
    pub fn new(bodies: Vec<BodyKey>, direction: DirectionRef) -> AccessibilityDef {
        AccessibilityDef {
            bodies: unique_bodies(bodies),
            direction,
            sides: AccessSides::default(),
            opacity_pct: ZEBRA_OPACITY_DEFAULT,
        }
    }

    /// Deckkraft und Körperzahl in der Grenze.
    pub fn is_valid(&self) -> bool {
        self.opacity_pct <= ZEBRA_OPACITY_MAX && self.bodies.len() <= MAX_ANALYSIS_BODIES
    }
}

/// Art und Eingaben einer Analyse.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalysisKind {
    CenterOfMass { bodies: Vec<BodyKey> },
    Section(SectionDef),
    Zebra(ZebraDef),
    Curvature(CurvatureDef),
    MinRadius(MinRadiusDef),
    Draft(DraftDef),
    Accessibility(AccessibilityDef),
    Isocurve(IsocurveDef),
    CurvatureComb(CombAnalysisDef),
}

/// Die Eingaben einer flächenfärbenden Analyse (Zebra, Krümmungskarte, Minimalradius).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceRef<'a> {
    Zebra(&'a ZebraDef),
    Curvature(&'a CurvatureDef),
    MinRadius(&'a MinRadiusDef),
    Draft(&'a DraftDef),
    Accessibility(&'a AccessibilityDef),
}

impl<'a> SurfaceRef<'a> {
    /// Die analysierten Körper.
    pub fn bodies(self) -> &'a [BodyKey] {
        match self {
            SurfaceRef::Zebra(d) => &d.bodies,
            SurfaceRef::Curvature(d) => &d.bodies,
            SurfaceRef::MinRadius(d) => &d.bodies,
            SurfaceRef::Draft(d) => &d.bodies,
            SurfaceRef::Accessibility(d) => &d.bodies,
        }
    }
}

/// Eine Analyse (Fusion: Ordner „Analyse“): Kennung, Name, Sichtbarkeit und Art.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub kind: AnalysisKind,
}

impl Analysis {
    pub fn center_of_mass(id: u32, name: String, bodies: Vec<BodyKey>, visible: bool) -> Analysis {
        Analysis {
            id,
            name,
            visible,
            kind: AnalysisKind::CenterOfMass { bodies },
        }
    }

    /// Die Körper eines Schwerpunkts; bei allen anderen Arten leer (Flächenanalysen: [`Analysis::surface`]).
    pub fn bodies(&self) -> &[BodyKey] {
        match &self.kind {
            AnalysisKind::CenterOfMass { bodies } => bodies,
            _ => &[],
        }
    }

    /// Die Eingaben eines Querschnitts; sonst `None`.
    pub fn section(&self) -> Option<&SectionDef> {
        match &self.kind {
            AnalysisKind::Section(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Zebra-Analyse; sonst `None`.
    pub fn zebra(&self) -> Option<&ZebraDef> {
        match &self.kind {
            AnalysisKind::Zebra(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Krümmungskarte; sonst `None`.
    pub fn curvature(&self) -> Option<&CurvatureDef> {
        match &self.kind {
            AnalysisKind::Curvature(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Minimalradius-Analyse; sonst `None`.
    pub fn min_radius(&self) -> Option<&MinRadiusDef> {
        match &self.kind {
            AnalysisKind::MinRadius(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Entformschrägen-Analyse; sonst `None`.
    pub fn draft(&self) -> Option<&DraftDef> {
        match &self.kind {
            AnalysisKind::Draft(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Zugänglichkeitsanalyse; sonst `None`.
    pub fn accessibility(&self) -> Option<&AccessibilityDef> {
        match &self.kind {
            AnalysisKind::Accessibility(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Isokurven-Analyse; sonst `None`.
    pub fn isocurve(&self) -> Option<&IsocurveDef> {
        match &self.kind {
            AnalysisKind::Isocurve(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer Krümmungskamm-Analyse; sonst `None`.
    pub fn curvature_comb(&self) -> Option<&CombAnalysisDef> {
        match &self.kind {
            AnalysisKind::CurvatureComb(def) => Some(def),
            _ => None,
        }
    }

    /// Die Eingaben einer flächenfärbenden Analyse (Zebra, Krümmung, Minimalradius, Entformschräge,
    /// Zugänglichkeit); sonst `None`.
    pub fn surface(&self) -> Option<SurfaceRef<'_>> {
        match &self.kind {
            AnalysisKind::Zebra(d) => Some(SurfaceRef::Zebra(d)),
            AnalysisKind::Curvature(d) => Some(SurfaceRef::Curvature(d)),
            AnalysisKind::MinRadius(d) => Some(SurfaceRef::MinRadius(d)),
            AnalysisKind::Draft(d) => Some(SurfaceRef::Draft(d)),
            AnalysisKind::Accessibility(d) => Some(SurfaceRef::Accessibility(d)),
            AnalysisKind::CenterOfMass { .. }
            | AnalysisKind::Section(_)
            | AnalysisKind::Isocurve(_)
            | AnalysisKind::CurvatureComb(_) => None,
        }
    }

    /// Ist die Analyse ein Schwerpunkt?
    pub fn is_center_of_mass(&self) -> bool {
        matches!(self.kind, AnalysisKind::CenterOfMass { .. })
    }
}

/// Die gedrehte, verschobene Schnittebene und die Normale der ausgeblendeten Seite.
///
/// Der Abstand verschiebt den Ursprung entlang der Normale der Bezugsebene `base` (aus
/// [`section_base_frame`]: bei einer Fläche ihre Mitte). Danach wird um eine Achse in der Ebene
/// durch diesen Ursprung gedreht (Rechte-Hand-Regel). Die Achse ist
/// fest und hängt nicht vom Flächenrahmen des Kernels ab: die Welt-X-Achse, in die Ebene
/// projiziert; liegt sie weniger als 10° neben der Normale, die Welt-Y-Achse. Bei Grundebenen
/// ergibt das XY→X, XZ→X, YZ→Y. Die zweite Rückgabe ist die gedrehte Normale, bei `flipped`
/// negiert; der Rahmen bleibt davon unberührt.
pub fn section_plane(base: &Frame, def: &SectionDef) -> (Frame, DVec3) {
    let origin = base.origin + base.z * def.offset_mm;
    let axis = rotation_axis(base.z);
    let q = DQuat::from_axis_angle(axis, def.angle_deg.to_radians());
    let frame = Frame {
        origin,
        x: q * base.x,
        y: q * base.y,
        z: q * base.z,
    };
    let hidden = if def.flipped { -frame.z } else { frame.z };
    (frame, hidden)
}

/// Bezugsrahmen eines Querschnitts: die aufgelöste Bezugsebene ([`resolve_plane_base`]); bei
/// einer ebenen Fläche liegt der Ursprung in der Flächenmitte statt im Flächenrahmen des Kernels
/// (wie Fusion: Abstand und Drehung gehen von der Mitte der Fläche aus, dort stehen beide Griffe;
/// [`section_face_anchor`], [`section_pivot`]). Grund- und Konstruktionsebenen behalten ihren
/// Ursprung.
///
/// [`resolve_plane_base`]: crate::planes::resolve_plane_base
pub fn section_base_frame(
    doc: &Document,
    base: &PlaneBase,
    solids: &[&planora_kernel::Solid],
    tol: &planora_math::Tolerance,
) -> Result<Frame, FeatureError> {
    let frame = crate::planes::resolve_plane_base(doc, base, solids, tol)?;
    Ok(match base {
        PlaneBase::Face(r) => section_pivot(frame, section_face_anchor(solids, r, tol)),
        PlaneBase::Standard(_) | PlaneBase::Plane(_) | PlaneBase::Ucs(..) => frame,
    })
}

/// Mitte der Fläche `r` für den Drehpunkt eines Querschnitts: die Mitte des Hüllquaders ihrer
/// Punkte im Netz mit **fester** Sehnentoleranz ([`crate::plane_rect::solid_face_points`],
/// [`crate::plane_rect::outline_anchor`]). Sie hängt nur vom Körper und vom Verweis ab, nicht von
/// der Anzeige oder vom Anklicken, und ergibt beim Laden denselben Schnitt. (Das Rechteck einer
/// Konstruktionsebene in der App nimmt dieselbe Hüllquader-Regel, aber am Anzeigenetz; bei
/// geradem Rand sind beide gleich, bei rundem Rand können sie um die Sehnenabweichung
/// auseinanderliegen.) Teuer (zerlegt den ganzen Körper): Die App merkt sie sich je Körperstand.
/// `None`, wenn die Fläche fehlt oder kein Netz hat.
pub fn section_face_anchor(
    solids: &[&planora_kernel::Solid],
    r: &crate::refs::FaceRef,
    tol: &planora_math::Tolerance,
) -> Option<DVec3> {
    let found = crate::refs::resolve_face(solids, r, tol).ok()?;
    let pts = crate::plane_rect::solid_face_points(solids[found.body], found.face)?;
    crate::plane_rect::outline_anchor(&pts)
}

/// Rahmen `frame` mit dem Drehpunkt `anchor` (senkrecht in die Ebene gelegt) als Ursprung.
///
/// Rückfall auf den Ursprung des Kernel-Rahmens, wenn es keine Mitte gibt (Fläche ohne Netz, die
/// Zerlegung schlägt fehl) oder der Punkt nicht endlich ist: Der liegt in derselben Ebene, also
/// schneidet der Querschnitt bei Winkel 0 genau gleich; nur der Drehpunkt für einen Winkel
/// weicht ab. Das ist besser, als die Analyse ungültig zu machen, obwohl ihre Ebene auflösbar ist.
pub fn section_pivot(frame: Frame, anchor: Option<DVec3>) -> Frame {
    let Some(anchor) = anchor else {
        return frame;
    };
    debug_assert!(anchor.is_finite(), "face centre is not finite: {anchor}");
    let origin = crate::plane_rect::plane_rect_center(&frame, Some(anchor));
    if origin.is_finite() {
        Frame { origin, ..frame }
    } else {
        frame
    }
}

/// Drehachse (Einheitsvektor) in einer Ebene mit der Normale `n`, um die [`section_plane`] dreht.
pub fn section_axis(n: DVec3) -> DVec3 {
    rotation_axis(n)
}

/// Drehachse (Einheitsvektor) in einer Ebene mit der Normale `n`.
fn rotation_axis(n: DVec3) -> DVec3 {
    let project = |v: DVec3| {
        let p = v - n * v.dot(n);
        p.try_normalize()
    };
    let near_normal = DVec3::X.dot(n).abs() > AXIS_SWITCH_DEG.to_radians().cos();
    let first = if near_normal { DVec3::Y } else { DVec3::X };
    project(first)
        .or_else(|| project(DVec3::Y))
        .unwrap_or(DVec3::X)
}

/// Prüft die Analysen eines Snapshots: Gesamtzahl, eindeutige Kennungen, Namenslänge, Körperzahl
/// und bei Querschnitten endliche Zahlen und Winkel im Bereich.
pub(crate) fn check_analyses(m: &DocMaterials) -> Result<(), FeatureError> {
    if m.analyses.len() > MAX_ANALYSES {
        return Err(FeatureError::InvalidInput(tr!(
            "feature-snap-materials-too-many",
            what = "analyses".to_string(),
            max = MAX_ANALYSES.to_string()
        )));
    }
    let mut ids = HashSet::new();
    for a in &m.analyses {
        let kind_ok = match &a.kind {
            AnalysisKind::CenterOfMass { bodies } => bodies.len() <= MAX_ANALYSIS_BODIES,
            AnalysisKind::Section(def) => def.is_valid(),
            AnalysisKind::Zebra(def) => def.is_valid(),
            AnalysisKind::Curvature(def) => def.is_valid(),
            AnalysisKind::MinRadius(def) => def.is_valid(),
            AnalysisKind::Draft(def) => def.is_valid(),
            AnalysisKind::Accessibility(def) => def.is_valid(),
            AnalysisKind::Isocurve(def) => def.is_valid(),
            AnalysisKind::CurvatureComb(def) => def.is_valid(),
        };
        if !kind_ok || a.name.chars().count() > MAX_MATERIAL_TEXT_CHARS || !ids.insert(a.id) {
            return Err(FeatureError::InvalidInput(tr!("feature-snap-analysis")));
        }
    }
    Ok(())
}

impl Document {
    /// Die Analyse `id`, falls vorhanden.
    pub fn analysis(&self, id: u32) -> Option<&Analysis> {
        self.materials.analyses.iter().find(|a| a.id == id)
    }

    /// Legt die nächste Kennung fest und prüft die Grenzen: `(Kennung, neuer Zählerstand)`;
    /// `None`, wenn [`MAX_ANALYSES`] erreicht oder der Zähler voll ist.
    fn next_analysis_id(&self) -> Option<(u32, u32)> {
        let m = &self.materials;
        if m.analyses.len() >= MAX_ANALYSES {
            return None;
        }
        // Kennungen beginnen bei 1; 0 ist „keine“.
        let id = m.next_analysis.max(1);
        Some((id, id.checked_add(1)?))
    }

    /// Legt eine Schwerpunkt-Analyse für `bodies` an (ein Rückgängig-Schritt, kein Neuaufbau).
    /// Der Name ist „Schwerpunkt1“, „Schwerpunkt2“ … (englisch „Center of Mass1“ …) nach der
    /// laufenden Kennung, die Querschnitte mitzählen (Löschen gibt sie nicht frei; Rückgängig
    /// setzt den Zähler mit zurück). Doppelte Körper zählen einmal. Gibt die Kennung zurück, bei
    /// Überschreiten einer Grenze ([`MAX_ANALYSES`], [`MAX_ANALYSIS_BODIES`], Zähler voll) `0`,
    /// und das Dokument bleibt unverändert.
    pub fn add_center_of_mass(&mut self, bodies: Vec<BodyKey>) -> u32 {
        let bodies = unique_bodies(bodies);
        if bodies.len() > MAX_ANALYSIS_BODIES {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis::center_of_mass(
            id,
            tr!("analysis-center-of-mass-name", n = id),
            bodies,
            true,
        ));
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Legt eine Querschnittanalyse an (ein Rückgängig-Schritt, kein Neuaufbau). Name
    /// „Querschnitt1“ … nach der gemeinsamen Kennung. Sie ist sichtbar; alle anderen Querschnitte
    /// werden im selben Schritt ausgeblendet. Gibt die Kennung zurück, bei ungültigen Zahlen
    /// (nicht endlich, Winkel außerhalb −180 bis 180) oder erreichter Grenze `0`.
    pub fn add_section(&mut self, def: SectionDef) -> u32 {
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        hide_sections(&mut m.analyses);
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-section-name", n = id),
            visible: true,
            kind: AnalysisKind::Section(def),
        });
        m.next_analysis = next;
        self.last_section = Some(id);
        self.drawing_edits += 1;
        id
    }

    /// Legt eine Zebra-Analyse an (ein Rückgängig-Schritt, kein Neuaufbau). Name „Zebra1“ …
    /// nach der gemeinsamen Kennung. Sie ist sichtbar; andere Analysen bleiben unverändert,
    /// mehrere Zebras sind zugleich sichtbar. Doppelte Körper zählen einmal. Gibt die Kennung
    /// zurück, bei ungültigen Eingaben ([`ZebraDef::is_valid`]) oder erreichter Grenze `0`.
    pub fn add_zebra(&mut self, mut def: ZebraDef) -> u32 {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-zebra-name", n = id),
            visible: true,
            kind: AnalysisKind::Zebra(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Zebra-Analyse `id` (Bearbeiten, ein Rückgängig-Schritt). Eine
    /// unbekannte Kennung, eine andere Art, ungültige Eingaben oder dieselben Eingaben ändern
    /// nichts.
    pub fn edit_zebra(&mut self, id: u32, mut def: ZebraDef) {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::Zebra(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine Krümmungskarte an (ein Rückgängig-Schritt). Name „Krümmung1“ … nach der
    /// gemeinsamen Kennung; sichtbar. Gibt die Kennung zurück, bei ungültigen Eingaben oder
    /// erreichter Grenze `0`.
    pub fn add_curvature(&mut self, mut def: CurvatureDef) -> u32 {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-curvature-name", n = id),
            visible: true,
            kind: AnalysisKind::Curvature(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Krümmungskarte `id` (ein Rückgängig-Schritt). Unbekannte Kennung,
    /// andere Art, ungültige oder gleiche Eingaben ändern nichts.
    pub fn edit_curvature(&mut self, id: u32, mut def: CurvatureDef) {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::Curvature(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine Entformschrägen-Analyse an (ein Rückgängig-Schritt). Name nach der gemeinsamen Kennung; sichtbar.
    /// Gibt die Kennung zurück, bei ungültigen Eingaben oder erreichter Grenze `0`.
    pub fn add_draft(&mut self, mut def: DraftDef) -> u32 {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-draft-name", n = id),
            visible: true,
            kind: AnalysisKind::Draft(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Entformschrägen-Analyse `id` (ein Rückgängig-Schritt). Unbekannte Kennung, andere
    /// Art, ungültige oder gleiche Eingaben ändern nichts.
    pub fn edit_draft(&mut self, id: u32, mut def: DraftDef) {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::Draft(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine Zugänglichkeitsanalyse an (ein Rückgängig-Schritt). Name nach der gemeinsamen Kennung; sichtbar.
    /// Gibt die Kennung zurück, bei ungültigen Eingaben oder erreichter Grenze `0`.
    pub fn add_accessibility(&mut self, mut def: AccessibilityDef) -> u32 {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-access-name", n = id),
            visible: true,
            kind: AnalysisKind::Accessibility(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Zugänglichkeitsanalyse `id` (ein Rückgängig-Schritt). Unbekannte Kennung, andere
    /// Art, ungültige oder gleiche Eingaben ändern nichts.
    pub fn edit_accessibility(&mut self, id: u32, mut def: AccessibilityDef) {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::Accessibility(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine Minimalradius-Analyse an (ein Rückgängig-Schritt). Name „Minimalradius1“ …
    /// nach der gemeinsamen Kennung; sichtbar. Gibt die Kennung zurück, bei ungültigen Eingaben
    /// oder erreichter Grenze `0`.
    pub fn add_min_radius(&mut self, mut def: MinRadiusDef) -> u32 {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-min-radius-name", n = id),
            visible: true,
            kind: AnalysisKind::MinRadius(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Minimalradius-Analyse `id` (ein Rückgängig-Schritt). Unbekannte
    /// Kennung, andere Art, ungültige oder gleiche Eingaben ändern nichts.
    pub fn edit_min_radius(&mut self, id: u32, mut def: MinRadiusDef) {
        def.bodies = unique_bodies(def.bodies);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::MinRadius(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine Isokurven-Analyse an (ein Rückgängig-Schritt). Name „Isokurven1“ … nach der
    /// gemeinsamen Kennung; sichtbar. Gibt die Kennung zurück, bei ungültigen Eingaben oder
    /// erreichter Grenze `0`.
    pub fn add_isocurve(&mut self, mut def: IsocurveDef) -> u32 {
        def.targets = unique_targets(def.targets);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-isocurve-name", n = id),
            visible: true,
            kind: AnalysisKind::Isocurve(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Isokurven-Analyse `id` (ein Rückgängig-Schritt). Unbekannte
    /// Kennung, andere Art, ungültige oder gleiche Eingaben ändern nichts.
    pub fn edit_isocurve(&mut self, id: u32, mut def: IsocurveDef) {
        def.targets = unique_targets(def.targets);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::Isocurve(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Legt eine Krümmungskamm-Analyse an (ein Rückgängig-Schritt). Name „Krümmungskamm1“ …
    /// nach der gemeinsamen Kennung; sichtbar. Gibt die Kennung zurück, bei ungültigen Eingaben
    /// oder erreichter Grenze `0`.
    pub fn add_curvature_comb(&mut self, mut def: CombAnalysisDef) -> u32 {
        def.edges = unique_edges(def.edges);
        if !def.is_valid() {
            return 0;
        }
        let Some((id, next)) = self.next_analysis_id() else {
            return 0;
        };
        let m = &mut self.materials;
        m.analyses.push(Analysis {
            id,
            name: tr!("analysis-comb-name", n = id),
            visible: true,
            kind: AnalysisKind::CurvatureComb(def),
        });
        m.next_analysis = next;
        self.drawing_edits += 1;
        id
    }

    /// Ändert die Eingaben der Krümmungskamm-Analyse `id` (ein Rückgängig-Schritt). Unbekannte
    /// Kennung, andere Art, ungültige oder gleiche Eingaben ändern nichts.
    pub fn edit_curvature_comb(&mut self, id: u32, mut def: CombAnalysisDef) {
        def.edges = unique_edges(def.edges);
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::CurvatureComb(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Ändert die Körper der Analyse `id` (Bearbeiten, ein Rückgängig-Schritt). Eine unbekannte
    /// Kennung, ein Querschnitt, zu viele Körper oder dieselbe Auswahl ändern nichts.
    pub fn edit_center_of_mass(&mut self, id: u32, bodies: Vec<BodyKey>) {
        let bodies = unique_bodies(bodies);
        if bodies.len() > MAX_ANALYSIS_BODIES {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::CenterOfMass { bodies: old } = &mut a.kind
            && *old != bodies
        {
            *old = bodies;
            self.drawing_edits += 1;
        }
    }

    /// Ändert die Eingaben des Querschnitts `id` (Bearbeiten, ein Rückgängig-Schritt). Eine
    /// unbekannte Kennung, ein Schwerpunkt, ungültige Zahlen oder dieselben Eingaben ändern
    /// nichts.
    pub fn edit_section(&mut self, id: u32, def: SectionDef) {
        if !def.is_valid() {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && let AnalysisKind::Section(old) = &mut a.kind
            && *old != def
        {
            *old = def;
            self.drawing_edits += 1;
        }
    }

    /// Benennt die Analyse `id` um (ein Rückgängig-Schritt). Leere oder zu lange Namen und
    /// unbekannte Kennungen ändern nichts.
    pub fn rename_analysis(&mut self, id: u32, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() || name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
            return;
        }
        if let Some(a) = self.materials.analyses.iter_mut().find(|a| a.id == id)
            && a.name != name
        {
            a.name = name;
            self.drawing_edits += 1;
        }
    }

    /// Blendet die Analyse `id` ein oder aus (ein Rückgängig-Schritt). Wird ein Querschnitt
    /// eingeblendet, werden im selben Schritt alle anderen Querschnitte ausgeblendet; Schwerpunkte
    /// bleiben, wie sie sind.
    pub fn set_analysis_visible(&mut self, id: u32, on: bool) {
        let analyses = &mut self.materials.analyses;
        let Some(pos) = analyses.iter().position(|a| a.id == id) else {
            return;
        };
        if analyses[pos].visible == on {
            return;
        }
        if analyses[pos].section().is_some() {
            // Ein- oder ausgeblendet: Er war zuletzt sichtbar oder ist es jetzt.
            if on {
                hide_sections(analyses);
            }
            self.last_section = Some(id);
        }
        analyses[pos].visible = on;
        self.drawing_edits += 1;
    }

    /// Auge am Ordner „Analyse“ (ein einziger Rückgängig-Schritt, wenn sich etwas ändert):
    /// `true` blendet alle Schwerpunkte ein und lässt von den Querschnitten
    /// genau einen sichtbar (beim Laden bleiben die gespeicherten Sichtbarkeiten, hier werden die
    /// übrigen ausgeblendet): Ist schon einer sichtbar, bleibt er; sonst der zuletzt sichtbare,
    /// wenn es ihn noch gibt, sonst der neueste (letzte der Liste). `false` blendet alles aus.
    pub fn set_all_analyses_visible(&mut self, on: bool) {
        let analyses = &mut self.materials.analyses;
        let mut changed = false;
        if on {
            let shown = analyses
                .iter()
                .find(|a| a.visible && a.section().is_some())
                .map(|a| a.id);
            let remembered = self.last_section.filter(|id| {
                analyses
                    .iter()
                    .any(|a| a.id == *id && a.section().is_some())
            });
            let newest = analyses
                .iter()
                .rev()
                .find(|a| a.section().is_some())
                .map(|a| a.id);
            let section = shown.or(remembered).or(newest);
            for a in analyses.iter_mut() {
                let want = a.section().is_none() || Some(a.id) == section;
                if want != a.visible {
                    a.visible = want;
                    changed = true;
                }
            }
            if section.is_some() {
                self.last_section = section;
            }
        } else {
            if let Some(a) = analyses.iter().find(|a| a.visible && a.section().is_some()) {
                self.last_section = Some(a.id);
            }
            for a in analyses.iter_mut() {
                if a.visible {
                    a.visible = false;
                    changed = true;
                }
            }
        }
        if changed {
            self.drawing_edits += 1;
        }
    }

    /// Löscht die Analyse `id` (ein Rückgängig-Schritt). Der Zähler bleibt: Die Kennung wird nie
    /// wieder vergeben.
    pub fn delete_analysis(&mut self, id: u32) {
        let before = self.materials.analyses.len();
        self.materials.analyses.retain(|a| a.id != id);
        if self.materials.analyses.len() != before {
            self.drawing_edits += 1;
        }
    }
}

/// Blendet alle Querschnitte aus.
fn hide_sections(analyses: &mut [Analysis]) {
    for a in analyses {
        if a.section().is_some() {
            a.visible = false;
        }
    }
}

/// Entfernt doppelte Ziele und behält die Reihenfolge. Körper werden über einen Hash entdoppelt,
/// Flächen quadratisch; das ist nur bis zur Grenze [`MAX_ANALYSIS_FACES`] billig. Hat die Liste
/// mehr Körper oder Flächen als erlaubt, bleibt sie unverändert (sie ist dann ohnehin ungültig,
/// [`IsocurveDef::is_valid`]), damit eine riesige Liste nie quadratisch gerechnet wird.
fn unique_targets(targets: Vec<SurfaceTarget>) -> Vec<SurfaceTarget> {
    let bodies = targets
        .iter()
        .filter(|t| matches!(t, SurfaceTarget::Body(_)))
        .count();
    if bodies > MAX_ANALYSIS_BODIES || targets.len() - bodies > MAX_ANALYSIS_FACES {
        return targets;
    }
    let mut seen_bodies: HashSet<BodyKey> = HashSet::new();
    let mut out: Vec<SurfaceTarget> = Vec::with_capacity(targets.len());
    for t in targets {
        match &t {
            SurfaceTarget::Body(k) => {
                if !seen_bodies.insert(*k) {
                    continue;
                }
            }
            SurfaceTarget::Face(_) => {
                if out.contains(&t) {
                    continue;
                }
            }
        }
        out.push(t);
    }
    out
}

/// Entfernt doppelte Kanten und behält die Reihenfolge. Der Vergleich ist quadratisch und darum
/// nur bis [`MAX_ANALYSIS_EDGES`] erlaubt; eine längere Liste bleibt unverändert (ungültig).
fn unique_edges(edges: Vec<EdgeRef>) -> Vec<EdgeRef> {
    if edges.len() > MAX_ANALYSIS_EDGES {
        return edges;
    }
    let mut out: Vec<EdgeRef> = Vec::with_capacity(edges.len());
    for e in edges {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

/// Die Körper ohne Doppelte, in der Reihenfolge des ersten Auftretens.
fn unique_bodies(bodies: Vec<BodyKey>) -> Vec<BodyKey> {
    let mut seen = HashSet::new();
    bodies.into_iter().filter(|b| seen.insert(*b)).collect()
}
