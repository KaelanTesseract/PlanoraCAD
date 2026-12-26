//! Die Arten der Zeichenwerkzeuge als Daten (Skizzen 3): je Art Werkzeug, Stufen samt Feldern,
//! Aktion, Name und Hinweis. Das Werkzeug bleibt [`Tool`]; die zuletzt gewählte Art je Form steht
//! in [`SketchSession::kinds`]. Die alten Vorgabearten laufen über ihre `click_*`-Funktionen, alle
//! anderen über eine einzige Stufenmaschine ([`SketchSession::click_kind`]): Sie sammelt Lagen und
//! legt die Form erst beim letzten Klick an, also ändert sie die Skizze bis dahin nicht.

use crate::keymap::Action;
use crate::msg::Msg;
use crate::sketch_cursor::{DrawCursor, leaving_direction, tangent_start_curve};
use crate::sketch_input::{Created, FieldKind, locked_ray, toward_pointer};
use crate::sketch_state::{LineArcDrag, SketchSession, Snap, Tool, check_change, err};
use planora_i18n::tr;
use planora_math::DVec2;
use planora_math::nurbs::NurbsCurve;
use planora_sketch::constraint::ConstraintKind;
use planora_sketch::fillet::{ChamferKind, ChamferPlan, CurvePick, FilletPlan};
use planora_sketch::model::{CurveId, CurveKind, PointId, Sketch};
use planora_sketch::shapes::{self, ArcPlan, ShapePlan, SlotIds, SlotStyle};
use planora_sketch::{conic_apex_ok, conic_nurbs, control_spline_nurbs, tangent_circles};

/// Schritte je Vollkreis für die Vorschau einer Form.
pub const PREVIEW_STEPS_PER_TURN: usize = 96;
/// Anteil der Länge der kürzeren gewählten Kurve, den eine neue Rundung als Startradius zeigt.
pub const FILLET_DEFAULT_SHARE: f64 = 0.2;

/// Ein Feldwert, der statt des getippten gilt (Prüfen eines gezogenen Werts).
type Over = Option<(FieldKind, f64)>;
/// Winkel der Fase „Abstand und Winkel“, solange keiner getippt ist (Annahme: Vorgabe von Fusion).
const CHAMFER_ANGLE_DEFAULT: f64 = std::f64::consts::FRAC_PI_4;
/// Faktor für die Probe, ob eine vom Löser abgelehnte Rundung oder Fase kleiner ginge.
const SMALLER: f64 = 0.01;
/// Schritte der Vorschau eines Kegelschnitts; gerade, damit die Schulter genau darauf liegt.
const CONIC_PREVIEW_STEPS: usize = 64;
/// Schritte der Vorschau eines Splines mit Kontrollpunkten je Knotenabschnitt.
const CONTROL_PREVIEW_STEPS: usize = 16;

/// Ziehgriff an der Vorschau von Rundung oder Fase (wie Fusion): `at` liegt auf der Vorschau,
/// gezogen wird entlang der Richtung von der Ecke `corner` zu `at`; `value` ist der heutige Wert
/// des Felds `field` (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KindGrip {
    pub field: FieldKind,
    pub at: DVec2,
    pub corner: DVec2,
    pub value: f64,
}

/// Druck oder laufender Zug an einem [`KindGrip`]: der Griff beim Greifen und das Feld davor
/// (Esc oder Rechtsklick stellt es wieder her).
#[derive(Clone, Debug)]
pub struct KindGripDrag {
    pub grip: KindGrip,
    pub before: Option<crate::sketch_input::DrawField>,
    /// Bildschirmlage des Drucks; erst eine Bewegung davon weg macht den Druck zum Zug.
    pub press: (f32, f32),
    pub started: bool,
}

/// Griffe von Rundung und Fase: der Griff unter dem Zeiger und ein laufender Zug.
#[derive(Clone, Debug, Default)]
pub struct KindGripState {
    pub hot: Option<FieldKind>,
    pub drag: Option<KindGripDrag>,
    /// Feld, dessen getippter Wert nicht passt (Rundung oder Fase ohne Vorschau), mit dem Grund
    /// für die Meldung am Feld.
    pub over: Option<(FieldKind, GripMisfit)>,
}

/// Warum ein getippter Wert von Rundung oder Fase nicht passt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GripMisfit {
    /// Ein kleinerer Wert (ein Rundungsschritt) passt: „Wert zu groß“.
    TooLarge,
    /// Der Wert liegt unter einem Rundungsschritt: „Wert zu klein“.
    TooSmall,
    /// Auch der kleinste Wert passt nicht (etwa ein unpassender Fasenwinkel): „Passt hier nicht“.
    NoFit,
}

impl GripMisfit {
    /// Die Meldung am Feld.
    pub fn message(self) -> String {
        match self {
            Self::TooLarge => tr!("sketch-grip-too-large"),
            Self::TooSmall => tr!("sketch-grip-too-small"),
            Self::NoFit => tr!("sketch-grip-no-fit"),
        }
    }
}

impl KindGrip {
    /// Wert des Felds, wenn der Zeiger bei `p` (Skizzenkoordinaten) steht: der Abstand von der
    /// Ecke entlang des Griffs, im Verhältnis zum Wert beim Greifen (bei Linien genau; bei
    /// Bögen eine gute Näherung). Ungerundet ([`round_grip_value`] rundet), nie kleiner als ein
    /// Rundungsschritt.
    pub fn value_at(&self, p: DVec2) -> f64 {
        let arm = self.at - self.corner;
        let d0 = arm.length();
        if d0 <= 1e-12 {
            return self.value;
        }
        let d = (p - self.corner).dot(arm / d0);
        (self.value * d / d0).max(grip_step())
    }
}

/// Rundungsschritt gezogener Werte in mm: 0,01 mm, in Zoll 0,001 in.
fn grip_step() -> f64 {
    match planora_i18n::current_unit() {
        planora_i18n::DisplayUnit::Zoll => 0.001 * 25.4,
        _ => 0.01,
    }
}

/// Rundet einen gezogenen Wert (mm) in der Anzeigeeinheit: mm auf 0,01, Zoll auf 0,001; nie
/// kleiner als ein Schritt. `down` rundet ab (Obergrenze, damit der Wert weiter passt).
pub fn round_grip_value(v: f64, down: bool) -> f64 {
    let step = grip_step();
    let n = v / step;
    let n = if down { (n + 1e-9).floor() } else { n.round() }.max(1.0);
    grip_steps_value(n)
}

/// Wert (mm) von `n` Rundungsschritten der Anzeigeeinheit.
fn grip_steps_value(n: f64) -> f64 {
    match planora_i18n::current_unit() {
        // Zoll zeigt das Feld ohnehin mit höchstens sechs Stellen.
        planora_i18n::DisplayUnit::Zoll => n * grip_step(),
        // Geteilt statt mal 0,01: trifft die nächste darstellbare Zahl, sonst zeigt das
        // Feld „0,35000000000000003“.
        _ => n / 100.0,
    }
}

/// Eine Art, eine Form zu zeichnen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Rect2P,
    Rect3P,
    RectCenter,
    CircleCenter,
    Circle2P,
    Circle3P,
    Circle2T,
    Circle3T,
    ArcCenter,
    Arc3P,
    ArcTangent,
    PolygonCircumscribed,
    PolygonInscribed,
    PolygonEdge,
    SlotCenterToCenter,
    SlotOverall,
    SlotCenterPoint,
    SlotThreePointArc,
    SlotCenterPointArc,
    /// Skizzenrundung.
    Fillet,
    /// Skizzenfase mit gleichem Abstand.
    ChamferEqual,
    /// Skizzenfase mit Abstand und Winkel.
    ChamferDistanceAngle,
    /// Skizzenfase mit zwei Abständen.
    ChamferTwoDistances,
    /// Fusion „Rechteckige Anordnung“ (Skizzen 5, [`crate::sketch_pattern`]).
    PatternRect,
    /// Fusion „Runde Anordnung“ (Skizzen 5).
    PatternCircular,
    /// „Anordnung auf Pfad“ in der Skizze (TP 12); Fusion hat sie nur im Modell.
    PatternPath,
    /// Fusion „Projizieren“ im Klappmenü „Projizieren/Einschließen“ (Skizzen 6); läuft über
    /// [`crate::state::AppState::project_into_sketch`], nicht über die Stufen der Formen.
    Project,
    /// Fusion „Schneiden“ (Intersect, Skizzen 6): Schnitt der Skizzenebene mit Körper oder
    /// Fläche, über [`crate::state::AppState::intersect_into_sketch`].
    Intersect,
    /// Fusion „Silhouette“ (Skizzen 6): Umriss einer Fläche in Blickrichtung der Skizzenebene,
    /// über [`crate::state::AppState::silhouette_into_sketch`].
    Silhouette,
    /// Fusion „3D-Geometrie einbeziehen“ (Skizzen 10, Spec 5): Kanten, Flächen, Ecken,
    /// Konstruktionsgeometrie und Kurven früherer Skizzen als verknüpfte 3D-Geometrie, über
    /// [`crate::state::AppState::include_into_sketch`].
    Include3d,
    /// Fusion „Auf Fläche projizieren“ (Skizzen 10, Spec 6): Dialog
    /// [`crate::surface_project_dialog::SurfaceProjectDialog`]; Klicks füllen seine Felder.
    ProjectToSurface,
    /// Fusion „Schnittkurve“ (Skizzen 10, Spec 7): Dialog
    /// [`crate::surface_project_dialog::IntersectionCurveDialog`].
    IntersectionCurve,
    /// Fusion „Drehprofil“ (Skizzen 11b, Spec 5): Dialog
    /// [`crate::spun_profile_dialog::SpunProfileDialog`]; Klicks füllen seine Felder.
    SpunProfile,
    /// Fusion „Isoparametrische Kurve“ (Skizzen 11b, Spec 6): öffnet den Dialog
    /// [`crate::isoparametric_dialog::IsoDialog`]; Klicks wählen Fläche und Punkt.
    Isoparametric,
    /// Fusion „Spline durch Stützpunkte“ (Skizzen 7): der bisherige Spline, über `click_spline`.
    SplineFit,
    /// Fusion „Spline mit Kontrollpunkten“ (Skizzen 7): dieselben Klicks, Grad aus
    /// [`SketchSession::spline_degree`].
    SplineControl,
    /// Fusion „Kegelschnitt“ (Skizzen 7): Start, Ende, Scheitel, dann das Rho-Feld am Zeiger.
    Conic,
    /// Fusion „Linie“ als Art des Linienwerkzeugs (Skizzen 11a): der bisherige Linienzug über
    /// `click_line`.
    Line,
    /// Fusion „Mittelpunktlinie“ (Skizzen 11a): erst die Mitte, dann ein Ende; die Linie liegt
    /// symmetrisch zur Mitte. Eigener Klick `click_midpoint_line`, keine Kette.
    MidpointLine,
}

impl ToolKind {
    /// Alle Arten, je Form in der Reihenfolge ihrer Liste.
    pub const ALL: &'static [ToolKind] = &[
        ToolKind::Rect2P,
        ToolKind::Rect3P,
        ToolKind::RectCenter,
        ToolKind::CircleCenter,
        ToolKind::Circle2P,
        ToolKind::Circle3P,
        ToolKind::Circle2T,
        ToolKind::Circle3T,
        ToolKind::ArcCenter,
        ToolKind::Arc3P,
        ToolKind::ArcTangent,
        ToolKind::PolygonCircumscribed,
        ToolKind::PolygonInscribed,
        ToolKind::PolygonEdge,
        ToolKind::SlotCenterToCenter,
        ToolKind::SlotOverall,
        ToolKind::SlotCenterPoint,
        ToolKind::SlotThreePointArc,
        ToolKind::SlotCenterPointArc,
        ToolKind::Fillet,
        ToolKind::ChamferEqual,
        ToolKind::ChamferDistanceAngle,
        ToolKind::ChamferTwoDistances,
        ToolKind::PatternRect,
        ToolKind::PatternCircular,
        ToolKind::PatternPath,
        ToolKind::Project,
        ToolKind::Intersect,
        ToolKind::Silhouette,
        ToolKind::Include3d,
        ToolKind::ProjectToSurface,
        ToolKind::IntersectionCurve,
        ToolKind::SpunProfile,
        ToolKind::Isoparametric,
        ToolKind::SplineFit,
        ToolKind::SplineControl,
        ToolKind::Conic,
        ToolKind::Line,
        ToolKind::MidpointLine,
    ];

    /// Das Werkzeug, zu dem die Art gehört.
    pub fn tool(self) -> Tool {
        use ToolKind::*;
        match self {
            Rect2P | Rect3P | RectCenter => Tool::Rectangle,
            CircleCenter | Circle2P | Circle3P | Circle2T | Circle3T => Tool::Circle,
            ArcCenter | Arc3P | ArcTangent => Tool::Arc,
            PolygonCircumscribed | PolygonInscribed | PolygonEdge => Tool::Polygon,
            SlotCenterToCenter | SlotOverall | SlotCenterPoint | SlotThreePointArc
            | SlotCenterPointArc => Tool::Slot,
            Fillet | ChamferEqual | ChamferDistanceAngle | ChamferTwoDistances => Tool::Fillet,
            PatternRect | PatternCircular | PatternPath => Tool::Pattern,
            Project | Intersect | Silhouette | Include3d | ProjectToSurface | IntersectionCurve
            | SpunProfile | Isoparametric => Tool::ProjectEdge,
            SplineFit | SplineControl | Conic => Tool::Spline,
            Line | MidpointLine => Tool::Line,
        }
    }

    /// Die Arten eines Werkzeugs (leer, wenn es nur einen Weg gibt).
    pub fn of(tool: Tool) -> &'static [ToolKind] {
        let all = ToolKind::ALL;
        match tool {
            Tool::Rectangle => &all[0..3],
            Tool::Circle => &all[3..8],
            Tool::Arc => &all[8..11],
            Tool::Polygon => &all[11..14],
            Tool::Slot => &all[14..19],
            Tool::Fillet => &all[19..23],
            Tool::Pattern => &all[23..26],
            Tool::ProjectEdge => &all[26..34],
            Tool::Spline => &all[34..37],
            Tool::Line => &all[37..39],
            _ => &[],
        }
    }

    /// Die alte Vorgabeart mit eigener `click_*`-Funktion?
    pub fn is_classic(self) -> bool {
        matches!(
            self,
            ToolKind::Rect2P
                | ToolKind::CircleCenter
                | ToolKind::ArcCenter
                | ToolKind::SplineFit
                | ToolKind::SplineControl
                // Skizzen 11a: Linie und Mittelpunktlinie klicken über `click_line` und
                // `click_midpoint_line` mit den echten Punkten des Linienzugs.
                | ToolKind::Line
                | ToolKind::MidpointLine
        )
    }

    /// Eine Art der Muster? Sie hat ihren eigenen Ablauf ([`crate::sketch_pattern`]), nicht die
    /// Stufen der Formen.
    pub fn is_pattern(self) -> bool {
        self.tool() == Tool::Pattern
    }

    /// Eine Art von „Projizieren/Einschließen“? Sie wählt Kanten, Flächen oder Körper in der
    /// 3D-Szene ([`crate::sketch_view`]), nicht Lagen in der Skizze.
    pub fn is_projection(self) -> bool {
        self.tool() == Tool::ProjectEdge
    }

    /// Eine Art mit eigenem Dialog („Auf Fläche projizieren“, „Schnittkurve“, Skizzen 10)? Ihre
    /// Klicks füllen die Felder des Dialogs ([`crate::surface_project_dialog`]), erst OK legt an.
    pub fn has_dialog(self) -> bool {
        matches!(
            self,
            ToolKind::ProjectToSurface
                | ToolKind::IntersectionCurve
                | ToolKind::SpunProfile
                | ToolKind::Isoparametric
        )
    }

    /// Wählt die Art in der 3D-Szene wie „3D-Geometrie einbeziehen“ (Ecken, Kanten, Flächen,
    /// Ebenen, Achsen und Kurven früherer Skizzen)?
    pub fn picks_like_include(self) -> bool {
        self == ToolKind::Include3d || self.has_dialog()
    }

    /// Felder je Stufe (Index = Stufe, die letzte Stufe schließt ab, Stufe 0 hat nie welche).
    pub fn stages(self) -> &'static [&'static [FieldKind]] {
        use FieldKind as F;
        use ToolKind::*;
        match self {
            Rect2P | RectCenter => &[&[], &[F::Width, F::Height]],
            Rect3P => &[&[], &[F::Width, F::Angle], &[F::Depth]],
            CircleCenter | Circle2P => &[&[], &[F::Diameter]],
            Circle3P | Circle3T => &[&[], &[], &[]],
            // Fusion: „2 Tangenten“ tippt den Radius (Skizzen 11a, A8).
            Circle2T => &[&[], &[], &[F::Radius]],
            ArcCenter => &[&[], &[F::Radius], &[F::Sweep]],
            Arc3P => &[&[], &[], &[F::Radius]],
            ArcTangent => &[&[], &[F::Radius, F::Sweep]],
            PolygonCircumscribed | PolygonInscribed => &[&[], &[F::Radius, F::Sides]],
            // Fusion: Kante mit Länge und Winkel, danach die Seitenzahl (Skizzen 11a, A8).
            PolygonEdge => &[&[], &[F::Length, F::Angle], &[F::Sides]],
            SlotCenterToCenter | SlotOverall | SlotCenterPoint => &[&[], &[F::Length], &[F::Width]],
            SlotThreePointArc => &[&[], &[], &[F::Radius, F::Sweep], &[F::Width]],
            SlotCenterPointArc => &[&[], &[F::Radius], &[F::Sweep], &[F::Width]],
            Fillet => &[&[], &[], &[F::Radius]],
            ChamferEqual => &[&[], &[], &[F::Distance]],
            ChamferDistanceAngle => &[&[], &[], &[F::Distance, F::Angle]],
            ChamferTwoDistances => &[&[], &[], &[F::Distance, F::Distance2]],
            // Die Muster haben ihren eigenen Ablauf (`sketch_pattern::pattern_fields`).
            PatternRect | PatternCircular | PatternPath => &[&[]],
            Project | Intersect | Silhouette | Include3d | ProjectToSurface | IntersectionCurve
            | SpunProfile | Isoparametric => &[&[]],
            // Die Klicks sammelt `click_spline`, Eingabe oder Doppelklick schließt ab.
            SplineFit | SplineControl => &[&[]],
            Conic => &[&[], &[], &[], &[F::Rho]],
            // Skizzen 11a: Beide Linienarten haben ihre Felder erst nach dem ersten Punkt
            // (`stage_fields`); die Länge der Mittelpunktlinie ist die ganze Linie.
            Line => &[&[], &[F::Length, F::Angle]],
            MidpointLine => &[&[], &[F::Length, F::Angle]],
        }
    }

    /// Name in der aktuellen Sprache (der Name der Aktion).
    pub fn label(self) -> String {
        self.action().label()
    }

    /// Ein Satz zur Klickfolge in der aktuellen Sprache.
    pub fn hint(self) -> String {
        use ToolKind::*;
        match self {
            Rect2P => tr!("sketch-kind-rect-2p-hint"),
            Rect3P => tr!("sketch-kind-rect-3p-hint"),
            RectCenter => tr!("sketch-kind-rect-center-hint"),
            CircleCenter => tr!("sketch-kind-circle-center-hint"),
            Circle2P => tr!("sketch-kind-circle-2p-hint"),
            Circle3P => tr!("sketch-kind-circle-3p-hint"),
            Circle2T => tr!("sketch-kind-circle-2t-hint"),
            Circle3T => tr!("sketch-kind-circle-3t-hint"),
            ArcCenter => tr!("sketch-kind-arc-center-hint"),
            Arc3P => tr!("sketch-kind-arc-3p-hint"),
            ArcTangent => tr!("sketch-kind-arc-tangent-hint"),
            PolygonCircumscribed => tr!("sketch-kind-polygon-circumscribed-hint"),
            PolygonInscribed => tr!("sketch-kind-polygon-inscribed-hint"),
            PolygonEdge => tr!("sketch-kind-polygon-edge-hint"),
            SlotCenterToCenter => tr!("sketch-kind-slot-center-center-hint"),
            SlotOverall => tr!("sketch-kind-slot-overall-hint"),
            SlotCenterPoint => tr!("sketch-kind-slot-center-point-hint"),
            SlotThreePointArc => tr!("sketch-kind-slot-arc-3p-hint"),
            SlotCenterPointArc => tr!("sketch-kind-slot-arc-center-hint"),
            Fillet => tr!("sketch-kind-fillet-hint"),
            ChamferEqual => tr!("sketch-kind-chamfer-equal-hint"),
            ChamferDistanceAngle => tr!("sketch-kind-chamfer-distance-angle-hint"),
            ChamferTwoDistances => tr!("sketch-kind-chamfer-two-distances-hint"),
            PatternRect => tr!("sketch-kind-pattern-rect-hint"),
            PatternCircular => tr!("sketch-kind-pattern-circular-hint"),
            PatternPath => tr!("sketch-kind-pattern-path-hint"),
            Project => tr!("sketch-tool-project-edge-hint"),
            Intersect => tr!("sketch-kind-intersect-hint"),
            Silhouette => tr!("sketch-kind-silhouette-hint"),
            Include3d => tr!("sketch-kind-include-3d-hint"),
            ProjectToSurface => tr!("sketch-kind-project-to-surface-hint"),
            IntersectionCurve => tr!("sketch-kind-intersection-curve-hint"),
            SpunProfile => tr!("sketch-kind-spun-profile-hint"),
            Isoparametric => tr!("sketch-kind-isoparametric-hint"),
            SplineFit => tr!("sketch-kind-spline-fit-hint"),
            SplineControl => tr!("sketch-kind-spline-control-hint"),
            Conic => tr!("sketch-kind-conic-hint"),
            Line => tr!("sketch-tool-line-hint"),
            MidpointLine => tr!("sketch-kind-midpoint-line-hint"),
        }
    }

    /// Die Aktion, die genau diese Art wählt.
    pub fn action(self) -> Action {
        use ToolKind::*;
        match self {
            Rect2P => Action::SketchRectangle,
            Rect3P => Action::SketchRect3P,
            RectCenter => Action::SketchRectCenter,
            CircleCenter => Action::SketchCircle,
            Circle2P => Action::SketchCircle2P,
            Circle3P => Action::SketchCircle3P,
            Circle2T => Action::SketchCircle2T,
            Circle3T => Action::SketchCircle3T,
            ArcCenter => Action::SketchArcCenter,
            Arc3P => Action::SketchArc3P,
            ArcTangent => Action::SketchArcTangent,
            PolygonCircumscribed => Action::SketchPolygonCircumscribed,
            PolygonInscribed => Action::SketchPolygonInscribed,
            PolygonEdge => Action::SketchPolygonEdge,
            SlotCenterToCenter => Action::SketchSlotCenterToCenter,
            SlotOverall => Action::SketchSlotOverall,
            SlotCenterPoint => Action::SketchSlotCenterPoint,
            SlotThreePointArc => Action::SketchSlotThreePointArc,
            SlotCenterPointArc => Action::SketchSlotCenterPointArc,
            Fillet => Action::SketchFillet,
            ChamferEqual => Action::SketchChamferEqual,
            ChamferDistanceAngle => Action::SketchChamferDistanceAngle,
            ChamferTwoDistances => Action::SketchChamferTwoDistances,
            PatternRect => Action::SketchPatternRect,
            PatternCircular => Action::SketchPatternCircular,
            PatternPath => Action::SketchPatternPath,
            Project => Action::SketchProjectEdge,
            Intersect => Action::SketchIntersect,
            Silhouette => Action::SketchSilhouette,
            Include3d => Action::SketchInclude3d,
            ProjectToSurface => Action::SketchProjectToSurface,
            IntersectionCurve => Action::SketchIntersectionCurve,
            SpunProfile => Action::SketchSpunProfile,
            Isoparametric => Action::SketchIsoparametric,
            SplineFit => Action::SketchSplineFit,
            SplineControl => Action::SketchSplineControl,
            Conic => Action::SketchConic,
            Line => Action::SketchLine,
            MidpointLine => Action::SketchMidpointLine,
        }
    }

    /// Nimmt die Art beim Wählen von Kurven nur Linien?
    pub fn picks_lines_only(self) -> bool {
        self == ToolKind::Circle2T
    }

    /// Die Meldung, wenn aus den Lagen keine Form wird.
    pub(crate) fn refusal(self) -> Msg {
        use ToolKind::*;
        match self {
            Rect2P | Rect3P | RectCenter => crate::msg!("sketch-err-rect-size"),
            CircleCenter | Circle2P => crate::msg!("sketch-radius-positive"),
            Circle3P => crate::msg!("sketch-circle-collinear"),
            Circle2T | Circle3T => crate::msg!("sketch-tangent-no-solution"),
            ArcCenter | Arc3P | SlotThreePointArc | SlotCenterPointArc => {
                crate::msg!("sketch-arc-end-on-start")
            }
            ArcTangent => crate::msg!("sketch-arc-tangent-start"),
            PolygonCircumscribed | PolygonInscribed => crate::msg!("sketch-radius-positive"),
            Line | MidpointLine | PolygonEdge | SlotCenterToCenter | SlotOverall
            | SlotCenterPoint => {
                crate::msg!("sketch-err-line-zero")
            }
            Fillet => crate::msg!("sketch-fillet-too-big"),
            ChamferEqual | ChamferDistanceAngle | ChamferTwoDistances => {
                crate::msg!("sketch-chamfer-too-big")
            }
            PatternRect | PatternCircular | PatternPath => crate::msg!("sketch-pattern-empty"),
            Project => crate::msg!("sketch-pick-project"),
            Intersect => crate::msg!("sketch-pick-intersect"),
            Silhouette => crate::msg!("sketch-pick-silhouette"),
            Include3d => crate::msg!("sketch-pick-include-3d"),
            ProjectToSurface => crate::msg!("sketch-pick-project-to-surface"),
            IntersectionCurve => crate::msg!("sketch-pick-intersection-curve"),
            SpunProfile => crate::msg!("sketch-pick-spun-profile"),
            Isoparametric => crate::msg!("sketch-pick-isoparametric"),
            SplineFit | SplineControl => crate::msg!("sketch-spline-min"),
            Conic => crate::msg!("sketch-err-conic-apex"),
        }
    }

    /// Rundung oder eine der Fasen?
    pub(crate) fn is_fillet_or_chamfer(self) -> bool {
        self.tool() == Tool::Fillet
    }

    /// Ein gerades Langloch?
    pub(crate) fn is_straight_slot(self) -> bool {
        matches!(
            self,
            ToolKind::SlotCenterToCenter | ToolKind::SlotOverall | ToolKind::SlotCenterPoint
        )
    }

    /// Ein Bogenlangloch?
    pub(crate) fn is_arc_slot(self) -> bool {
        matches!(
            self,
            ToolKind::SlotThreePointArc | ToolKind::SlotCenterPointArc
        )
    }
}

/// Je Form die zuletzt gewählte Art (gilt für die Sitzung).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolKinds {
    pub rectangle: ToolKind,
    pub circle: ToolKind,
    pub arc: ToolKind,
    pub polygon: ToolKind,
    pub slot: ToolKind,
    pub fillet: ToolKind,
    /// Rechteckige oder Runde Anordnung (Skizzen 5).
    pub pattern: ToolKind,
    /// Projizieren, Schneiden, Silhouette (Skizzen 6) oder 3D-Geometrie einbeziehen (Skizzen 10).
    pub project: ToolKind,
    /// Art am Spline-Knopf: durch Stützpunkte, mit Kontrollpunkten oder Kegelschnitt (Skizzen 7).
    pub spline: ToolKind,
    /// Linie oder Mittelpunktlinie am Linienknopf (Skizzen 11a).
    pub line: ToolKind,
}

impl Default for ToolKinds {
    fn default() -> ToolKinds {
        ToolKinds {
            rectangle: ToolKind::Rect2P,
            circle: ToolKind::CircleCenter,
            arc: ToolKind::ArcCenter,
            // Annahme: Vorgabe von Fusion.
            polygon: ToolKind::PolygonCircumscribed,
            slot: ToolKind::SlotCenterToCenter,
            fillet: ToolKind::Fillet,
            pattern: ToolKind::PatternRect,
            project: ToolKind::Project,
            spline: ToolKind::SplineFit,
            line: ToolKind::Line,
        }
    }
}

impl ToolKinds {
    fn remember(&mut self, kind: ToolKind) {
        match kind.tool() {
            Tool::Rectangle => self.rectangle = kind,
            Tool::Circle => self.circle = kind,
            Tool::Arc => self.arc = kind,
            Tool::Polygon => self.polygon = kind,
            Tool::Slot => self.slot = kind,
            Tool::Fillet => self.fillet = kind,
            Tool::Pattern => self.pattern = kind,
            Tool::ProjectEdge => self.project = kind,
            Tool::Spline => self.spline = kind,
            Tool::Line => self.line = kind,
            _ => {}
        }
    }
}

/// Taugt die Kurve für diese Art? Sonst die Meldung dazu.
pub(crate) fn check_pick(sk: &Sketch, kind: ToolKind, c: CurveId) -> Result<(), Msg> {
    // Tangential an Buchstaben bände an sie (Spec E).
    if sk.text_of_curve(c).is_some() {
        return Err(crate::msg!("sketch-text-no-dimension"));
    }
    let is_line = sk
        .curve(c)
        .is_some_and(|d| matches!(d.kind, CurveKind::Line { .. }));
    if kind.picks_lines_only() && !is_line {
        return Err(crate::msg!("sketch-tangent-lines-only"));
    }
    if !tangent_circles::is_tangent_candidate(sk, c) {
        return Err(crate::msg!("sketch-tangent-kinds"));
    }
    Ok(())
}

/// Taugt die Kurve für Rundung oder Fase? Die Fase nimmt nur Linien; die Rundung jede Kurve.
fn check_fillet_pick(sk: &Sketch, kind: ToolKind, c: CurveId) -> Result<(), Msg> {
    // Buchstaben und Rahmen eines Textes werden weder gerundet noch gefast (Spec E).
    if sk.has_text_part(&[c]) {
        return Err(if kind == ToolKind::Fillet {
            crate::msg!("sketch-text-no-fillet")
        } else {
            crate::msg!("sketch-text-no-chamfer")
        });
    }
    let is_line = sk
        .curve(c)
        .is_some_and(|d| matches!(d.kind, CurveKind::Line { .. }));
    if kind != ToolKind::Fillet && !is_line {
        return Err(crate::msg!("sketch-chamfer-lines"));
    }
    Ok(())
}

/// Löst sich die Skizze `trial` ohne neuen Widerspruch gegenüber `prior`? Dient der Frage, ob eine
/// abgelehnte Rundung oder Fase mit kleinerem Maß ginge, also die Größe schuld ist.
fn solves_like_before(mut trial: Sketch, prior: &Sketch) -> bool {
    check_change(&trial.solve(), None, prior, None).is_none()
}

/// Lässt sich an den beiden Linien überhaupt eine Fase legen? Ein winziger Abstand scheitert nur
/// noch daran, dass das Ende an der Ecke festgehalten ist.
fn chamfer_possible(sk: &Sketch, a: CurvePick, b: CurvePick) -> bool {
    let probe = 2.0 * sk.tolerance().linear;
    sk.chamfer_plan(a, b, ChamferKind::Equal(probe)).is_some()
}

/// Passen die beiden Kurven zusammen? Dieselbe Kurve zweimal, parallele und tangentiale Kurven
/// haben keine Ecke; die Fase braucht außerdem ein freies Ende an der Ecke.
fn check_fillet_pair(sk: &Sketch, kind: ToolKind, a: CurvePick, b: CurvePick) -> Result<(), Msg> {
    if sk.fillet_corner(a, b).is_none() {
        return Err(crate::msg!("sketch-fillet-no-corner"));
    }
    if kind != ToolKind::Fillet && !chamfer_possible(sk, a, b) {
        return Err(crate::msg!("sketch-chamfer-fixed"));
    }
    Ok(())
}

/// `steps + 1` Punkte der Kurve in Skizzenkoordinaten, gleichmäßig im Parameter.
fn sample_nurbs(curve: &NurbsCurve, steps: usize) -> Vec<DVec2> {
    let (lo, hi) = curve.domain();
    (0..=steps)
        .map(|k| {
            let p = curve.point(lo + (hi - lo) * k as f64 / steps as f64);
            DVec2::new(p.x, p.y)
        })
        .collect()
}

/// Linie, Bogen oder Kreis (exakt gerechnet)?
fn is_exact_curve(sk: &Sketch, c: CurveId) -> bool {
    sk.curve(c).is_some_and(|d| {
        matches!(
            d.kind,
            CurveKind::Line { .. } | CurveKind::Arc { .. } | CurveKind::Circle { .. }
        )
    })
}

/// Die normalen Kurven, die in `p` enden: Hilfslinien einer Fase oder eines Versatzes zählen nicht.
fn normal_curves_at(sk: &Sketch, p: PointId) -> Vec<CurveId> {
    sk.curves_at_point(p)
        .into_iter()
        .filter(|&c| sk.curve(c).is_some_and(|d| !d.construction))
        .collect()
}

/// Die Kurve `curve`, gewählt über ihren Punkt `p`.
fn pick_from_point(sk: &Sketch, curve: CurveId, p: PointId) -> Result<CurvePick, Msg> {
    let corner = sk.point_xy(p).map_err(err)?;
    spot_from_corner(sk, curve, corner)
        .map(|at| CurvePick { curve, at })
        .ok_or_else(|| crate::msg!("sketch-fillet-no-corner"))
}

/// Ein Punkt auf `c` ein Viertel des Wegs von der Ecke zum anderen Ende: Beim Klick auf den
/// gemeinsamen Punkt steht er für die Klickstelle, und von zwei gemeinsamen Enden gilt das nähere.
fn spot_from_corner(sk: &Sketch, c: CurveId, corner: DVec2) -> Option<DVec2> {
    let line = sk.curve_polyline(c, PREVIEW_STEPS_PER_TURN)?;
    let last = line.len().checked_sub(1).filter(|n| *n > 0)?;
    let share = if line[0].distance(corner) <= line[last].distance(corner) {
        0.25
    } else {
        0.75
    };
    let along = share * last as f64;
    let i = (along as usize).min(last - 1);
    let spot = line[i].lerp(line[i + 1], along - i as f64);
    sk.nearest_on_curve(c, spot)
}

/// Reicht der Radius `r` über die Sehne `start`–`end`? (Sie darf höchstens ein Durchmesser sein.)
fn radius_spans(start: DVec2, end: DVec2, r: f64, tol: f64) -> bool {
    r >= start.distance(end) / 2.0 - tol
}

/// Durchgangspunkt eines Bogens mit dem Radius `r` über der Sehne: auf der Mittelsenkrechten, die
/// Seite vom Zeiger. Liegt der Zeiger weiter als `r` von der Sehnenmitte, gilt der große Bogen.
fn through_at_radius(start: DVec2, end: DVec2, r: f64, pointer: DVec2, tol: f64) -> Option<DVec2> {
    if !radius_spans(start, end, r, tol) {
        return None;
    }
    let mid = (start + end) / 2.0;
    let half = start.distance(end) / 2.0;
    let normal = (end - start).try_normalize()?.perp();
    let side = if normal.dot(pointer - mid) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let long = r + (r * r - half * half).max(0.0).sqrt();
    let rise = if pointer.distance(mid) > r {
        long
    } else {
        half * half / long
    };
    Some(mid + normal * (side * rise))
}

/// Durchgangspunkt eines Bogens mit dem Öffnungswinkel `sweep` über der Sehne, die Seite vom Zeiger.
fn through_at_sweep(start: DVec2, end: DVec2, sweep: f64, pointer: DVec2) -> Option<DVec2> {
    let mid = (start + end) / 2.0;
    let normal = (end - start).try_normalize()?.perp();
    let side = if normal.dot(pointer - mid) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let half = sweep / 2.0;
    let r = start.distance(end) / 2.0 / half.sin();
    Some(mid + normal * (side * r * (1.0 - half.cos())))
}

/// Mittelbogen eines Bogenlanglochs aus den ersten beiden Lagen und der dritten: `SlotThreePointArc`
/// Start, Ende, Durchgang; `SlotCenterPointArc` Mitte, Start, Richtung des Endes (gegen den
/// Uhrzeigersinn).
pub(crate) fn slot_axis(kind: ToolKind, a: DVec2, b: DVec2, c: DVec2, tol: f64) -> Option<ArcPlan> {
    if kind == ToolKind::SlotThreePointArc {
        return shapes::arc_through(a, b, c, tol);
    }
    let end = a + (c - a).try_normalize()? * a.distance(b);
    (end.distance(b) > tol).then_some(ArcPlan {
        center: a,
        start: b,
        end,
    })
}

impl SketchSession {
    /// Die zuletzt gewählte Art von `tool`; `None`, wenn es nur einen Weg gibt.
    pub fn kind_of(&self, tool: Tool) -> Option<ToolKind> {
        match tool {
            Tool::Rectangle => Some(self.kinds.rectangle),
            Tool::Circle => Some(self.kinds.circle),
            Tool::Arc => Some(self.kinds.arc),
            Tool::Polygon => Some(self.kinds.polygon),
            Tool::Slot => Some(self.kinds.slot),
            Tool::Fillet => Some(self.kinds.fillet),
            Tool::Pattern => Some(self.kinds.pattern),
            Tool::ProjectEdge => Some(self.kinds.project),
            Tool::Spline => Some(self.kinds.spline),
            Tool::Line => Some(self.kinds.line),
            _ => None,
        }
    }

    /// Zeichnet das Linienwerkzeug gerade in der Art Mittelpunktlinie (Skizzen 11a)?
    pub fn is_midpoint_line(&self) -> bool {
        self.tool == Tool::Line && self.kinds.line == ToolKind::MidpointLine
    }

    /// Faktor von der Länge zwischen Mitte und Zeiger zur Länge im Feld: 2 bei der
    /// Mittelpunktlinie (das Feld nennt die ganze Linie), sonst 1.
    pub(crate) fn line_length_factor(&self) -> f64 {
        if self.is_midpoint_line() { 2.0 } else { 1.0 }
    }

    /// Die aktive Art, wenn sie über die Stufenmaschine läuft (nicht klassisch).
    pub fn planned_kind(&self) -> Option<ToolKind> {
        self.kind_of(self.tool)
            .filter(|k| !k.is_classic() && !k.is_pattern() && !k.is_projection())
    }

    /// Wählt `kind` wie ihre Aktion: Ist sie schon gewählt, bleibt alles; sonst bricht das wie
    /// [`set_tool`](Self::set_tool) ab, auch innerhalb derselben Form.
    pub fn choose_kind(&mut self, sk: &mut Sketch, kind: ToolKind) {
        if self.tool == kind.tool() && self.kind_of(self.tool) == Some(kind) {
            return;
        }
        // Erst merken: Das Muster beginnt beim Wechsel schon in seiner Art.
        self.kinds.remember(kind);
        self.set_tool(sk, kind.tool());
    }

    /// Stufe der laufenden Form: gesetzte Lagen und gewählte Kurven.
    pub fn kind_stage(&self) -> usize {
        self.pending_pos.len() + self.pending_curves.len()
    }

    /// Wählt der nächste Klick eine Kurve statt einer Lage?
    pub fn picks_curves(&self) -> bool {
        if self.tool == Tool::Offset {
            return self.pending_curves.is_empty();
        }
        match self.planned_kind() {
            Some(ToolKind::Circle3T) => true,
            Some(ToolKind::Circle2T) => self.kind_stage() < 2,
            Some(k) if k.is_fillet_or_chamfer() => self.kind_stage() < 2,
            _ => false,
        }
    }

    /// Seitenzahl des laufenden Polygons: die getippte, sonst die zuletzt abgeschlossene.
    pub fn current_sides(&self) -> usize {
        self.input.sides.unwrap_or(self.polygon_sides)
    }

    /// Hinweis zum aktiven Werkzeug in seiner aktiven Art.
    pub fn active_hint(&self) -> String {
        if let Some(hint) = self.pattern_hint() {
            return hint;
        }
        self.kind_of(self.tool)
            .map_or_else(|| crate::sketch_panel::tool_hint(self.tool), ToolKind::hint)
    }

    /// Klick in einer geplanten Art: Vor der letzten Stufe merkt er sich Lage und Fang (oder die
    /// gewählte Kurve), die letzte legt die Form an.
    pub(crate) fn click_kind(
        &mut self,
        sk: &mut Sketch,
        cur: &DrawCursor,
        prior: &Sketch,
    ) -> Result<(), Msg> {
        let Some(kind) = self.planned_kind() else {
            return Ok(());
        };
        if kind.is_fillet_or_chamfer() {
            return self.click_fillet(sk, kind, cur, prior);
        }
        if self.kind_stage() + 1 >= kind.stages().len() {
            return self.finish_kind(sk, kind, cur, prior);
        }
        if kind == ToolKind::ArcTangent {
            return self.begin_tangent_arc(sk, cur);
        }
        if self.picks_curves() {
            return self.pick_curve(sk, kind, cur);
        }
        let tol = sk.tolerance().linear;
        if self.pending_pos.iter().any(|p| p.distance(cur.at) <= tol) {
            return Err(kind.refusal());
        }
        // Die Stufe des Mittelbogens: Ohne Bogen wird es nie eine Form.
        if kind.is_arc_slot()
            && self.pending_pos.len() == 2
            && self.plan_with(sk, kind, cur.at, None).is_none()
        {
            return Err(self.finish_refusal(sk, kind));
        }
        // Der Scheitel: Auf der Sehne wird es nie ein Kegelschnitt.
        if let (ToolKind::Conic, &[start, end]) = (kind, self.pending_pos.as_slice())
            && !conic_apex_ok(start, cur.at, end, tol)
        {
            return Err(kind.refusal());
        }
        self.pending_pos.push(cur.at);
        self.pending_snaps.push(cur.remember(tol));
        Ok(())
    }

    /// Klick von Rundung und Fase: Stufe 0 und 1 wählen Kurven samt Klickstelle (ein Punkt, an dem
    /// genau zwei Kurven enden, wählt in Stufe 0 beide), Stufe 2 schließt ab. Eine weitere Rundung
    /// derselben Sitzung schließt schon mit der zweiten Kurve ab. Klick ins Leere: nichts.
    fn click_fillet(
        &mut self,
        sk: &mut Sketch,
        kind: ToolKind,
        cur: &DrawCursor,
        prior: &Sketch,
    ) -> Result<(), Msg> {
        if self.kind_stage() >= 2 {
            return self.finish_kind(sk, kind, cur, prior);
        }
        let corner_hit = (self.kind_stage() == 0)
            .then(|| self.shown_point(sk, cur.raw, self.pick_radius))
            .flatten();
        let picked: Vec<CurvePick> = if let Some(p) = corner_hit {
            let curves = normal_curves_at(sk, p);
            let &[a, b] = curves.as_slice() else {
                return Err(crate::msg!("sketch-fillet-point-curves"));
            };
            vec![pick_from_point(sk, a, p)?, pick_from_point(sk, b, p)?]
        } else if let Some(pick) = self.other_curve_at_point(sk, cur)? {
            vec![pick]
        } else {
            let Snap::Curve(curve) = cur.snap else {
                return Ok(());
            };
            vec![CurvePick { curve, at: cur.at }]
        };
        for pick in &picked {
            check_fillet_pick(sk, kind, pick.curve)?;
        }
        for pick in picked {
            if let (Some(&curve), Some(&at)) =
                (self.pending_curves.first(), self.pick_points.first())
            {
                check_fillet_pair(sk, kind, CurvePick { curve, at }, pick)?;
            }
            self.pending_curves.push(pick.curve);
            self.pick_points.push(pick.at);
        }
        if self.kind_stage() >= 2 && kind == ToolKind::Fillet && self.fillet_run.is_some() {
            return self.finish_kind(sk, kind, cur, prior);
        }
        Ok(())
    }

    /// Stufe 1, Klick auf einen Punkt der schon gewählten Kurve: gemeint ist die andere Kurve, die
    /// dort endet. Enden dort mehrere, ist das nicht eindeutig; endet dort keine, gilt der Klick
    /// wie auf die Kurve.
    fn other_curve_at_point(
        &self,
        sk: &Sketch,
        cur: &DrawCursor,
    ) -> Result<Option<CurvePick>, Msg> {
        let &[first] = self.pending_curves.as_slice() else {
            return Ok(None);
        };
        let Some(p) = self.shown_point(sk, cur.raw, self.pick_radius) else {
            return Ok(None);
        };
        let curves = normal_curves_at(sk, p);
        if !curves.contains(&first) {
            return Ok(None);
        }
        let others: Vec<CurveId> = curves.into_iter().filter(|&c| c != first).collect();
        match others.as_slice() {
            [] => Ok(None),
            &[other] => pick_from_point(sk, other, p).map(Some),
            _ => Err(crate::msg!("sketch-fillet-point-curves")),
        }
    }

    /// Die beiden gewählten Kurven samt Klickstellen.
    fn curve_picks(&self) -> Option<[CurvePick; 2]> {
        match (self.pending_curves.as_slice(), self.pick_points.as_slice()) {
            (&[a, b], &[p, q]) => {
                Some([CurvePick { curve: a, at: p }, CurvePick { curve: b, at: q }])
            }
            _ => None,
        }
    }

    /// Länge aus dem Feld `field`, sonst die Startlänge der Fase (wie Fusion: nicht vom Zeiger;
    /// gezogen wird am Griff).
    fn length_at(&self, sk: &Sketch, field: FieldKind, over: Over) -> Option<f64> {
        over.filter(|(f, _)| *f == field)
            .map(|(_, v)| v)
            .or_else(|| self.input.locked(field))
            .or_else(|| self.chamfer_default_length(sk))
    }

    /// Startlänge der Fase nach der Wahl beider Linien: wie der Startradius der Rundung
    /// [`FILLET_DEFAULT_SHARE`] der kürzeren Linie; passt sie nicht, je die Hälfte.
    fn chamfer_default_length(&self, sk: &Sketch) -> Option<f64> {
        let [a, b] = self.curve_picks()?;
        let len = sk.curve_length(a.curve)?.min(sk.curve_length(b.curve)?);
        let mut d = len * FILLET_DEFAULT_SHARE;
        for _ in 0..12 {
            if d.is_finite() && d > 0.0 && sk.chamfer_plan(a, b, ChamferKind::Equal(d)).is_some() {
                return Some(d);
            }
            d *= 0.5;
        }
        None
    }

    /// Ziehgriffe an der Vorschau von Rundung und Fase, sobald beide Kurven gewählt sind (wie
    /// Fusion): Rundung ein Griff in der Mitte des Bogens (Radius); Fase je Abstand ein Griff am
    /// Fasenpunkt auf seiner Linie. Im Lauf mehrerer Rundungen (fester Radius) keiner.
    pub fn kind_grips(&self, sk: &Sketch) -> Vec<KindGrip> {
        use FieldKind as F;
        let Some(kind) = self.planned_kind().filter(|k| k.is_fillet_or_chamfer()) else {
            return Vec::new();
        };
        if self.curve_picks().is_none() {
            return Vec::new();
        }
        if kind == ToolKind::Fillet {
            if self.fillet_run.is_some() {
                return Vec::new();
            }
            let Some(p) = self.fillet_plan_at(sk, DVec2::ZERO) else {
                return Vec::new();
            };
            let half = (p.arc.start - p.arc.center).to_angle() + p.arc.sweep() / 2.0;
            let mid = p.arc.center + DVec2::from_angle(half) * p.radius;
            return vec![KindGrip {
                field: F::Radius,
                at: mid,
                corner: p.corner_at,
                value: p.radius,
            }];
        }
        let Some(p) = self.chamfer_plan_at(sk, kind, DVec2::ZERO) else {
            return Vec::new();
        };
        let grip = |field, i: usize| KindGrip {
            field,
            at: p.touch[i],
            corner: p.corner_at,
            value: p.touch[i].distance(p.corner_at),
        };
        match kind {
            ToolKind::ChamferTwoDistances => vec![grip(F::Distance, 0), grip(F::Distance2, 1)],
            _ => vec![grip(F::Distance, 0)],
        }
    }

    /// Schreibt den gezogenen Wert `v` ins Feld `field`, als wäre er getippt.
    pub fn set_grip_value(
        &mut self,
        field: FieldKind,
        v: f64,
        scope: &planora_feature::ParamScope,
    ) {
        let Some(i) = self.input.fields.iter().position(|f| f.kind == field) else {
            return;
        };
        let text = crate::formula_field::value_field_text(v, field.unit());
        self.type_field(i, &text, scope);
    }

    /// Das Feld `field` (für den Beginn eines Zugs).
    pub(crate) fn field_state(&self, field: FieldKind) -> Option<crate::sketch_input::DrawField> {
        self.input.fields.iter().find(|f| f.kind == field).cloned()
    }

    /// Passt Rundung oder Fase, wenn das Feld `field` den Wert `v` hat?
    fn grip_value_fits(&self, sk: &Sketch, field: FieldKind, v: f64) -> bool {
        let Some(kind) = self.planned_kind() else {
            return false;
        };
        let over = Some((field, v));
        if kind == ToolKind::Fillet {
            self.fillet_plan_with(sk, over).is_some()
        } else {
            self.chamfer_plan_with(sk, kind, over).is_some()
        }
    }

    /// Wert für einen Zug am Griff von `from` (passt) nach `to`: `to` gerundet, wenn er passt,
    /// sonst der größte passende Wert dazwischen (abgerundet), damit die Vorschau bleibt.
    pub fn fit_grip_value(&self, sk: &Sketch, field: FieldKind, from: f64, to: f64) -> f64 {
        let want = round_grip_value(to, false);
        if self.grip_value_fits(sk, field, want) || !self.grip_value_fits(sk, field, from) {
            return want;
        }
        // Zwischen dem passenden `from` und dem unpassenden `to` liegt die Grenze.
        let (mut ok, mut bad) = (from, to);
        for _ in 0..40 {
            let mid = 0.5 * (ok + bad);
            if self.grip_value_fits(sk, field, mid) {
                ok = mid;
            } else {
                bad = mid;
            }
        }
        let step = grip_step();
        let n = ok / step;
        // Zur passenden Seite runden: nach unten, wenn zu groß nicht passt, sonst nach oben.
        let rounded = grip_steps_value(if bad > ok {
            (n + 1e-9).floor()
        } else {
            (n - 1e-9).ceil()
        });
        if rounded >= step && self.grip_value_fits(sk, field, rounded) {
            rounded
        } else {
            from
        }
    }

    /// Das Feld, dessen Wert Rundung oder Fase nicht passen lässt, mit dem Grund: sind beide
    /// Kurven gewählt und gibt es keinen Plan, das aktive Längenfeld mit Wert, sonst das erste
    /// mit Wert. Zu klein unter einem Rundungsschritt; zu groß, wenn ein Schritt passt; sonst
    /// passt es hier nicht.
    pub fn too_large_field(&self, sk: &Sketch) -> Option<(FieldKind, GripMisfit)> {
        use FieldKind as F;
        let kind = self.planned_kind().filter(|k| k.is_fillet_or_chamfer())?;
        if self.curve_picks().is_none() || self.fillet_run.is_some() {
            return None;
        }
        let fits = if kind == ToolKind::Fillet {
            self.fillet_plan_with(sk, None).is_some()
        } else {
            self.chamfer_plan_with(sk, kind, None).is_some()
        };
        if fits {
            return None;
        }
        let lengths = [F::Radius, F::Distance, F::Distance2];
        let typed =
            |f: &&crate::sketch_input::DrawField| lengths.contains(&f.kind) && f.locked.is_some();
        let field = self
            .input
            .fields
            .get(self.input.active)
            .filter(typed)
            .or_else(|| self.input.fields.iter().find(typed))?;
        let (kind, value) = (field.kind, field.locked?);
        let step = grip_step();
        let why = if value < step * (1.0 - 1e-9) {
            GripMisfit::TooSmall
        } else if self.grip_value_fits(sk, kind, step) {
            GripMisfit::TooLarge
        } else {
            GripMisfit::NoFit
        };
        Some((kind, why))
    }

    /// Stellt das Feld wieder her, wie es vor dem Zug war.
    pub(crate) fn restore_field(&mut self, before: crate::sketch_input::DrawField) {
        if let Some(f) = self.input.fields.iter_mut().find(|f| f.kind == before.kind) {
            *f = before;
        }
    }

    /// Plan der Rundung, für Vorschau und Klick: Im Lauf gilt der heutige Radius der ersten
    /// Rundung (`Equal` nimmt keinen anderen), sonst das Feld, sonst der Startradius
    /// ([`fillet_default_radius`](Self::fillet_default_radius)). Der Zeiger ändert den Radius
    /// nicht (wie Fusion).
    fn fillet_plan_at(&self, sk: &Sketch, _at: DVec2) -> Option<FilletPlan> {
        self.fillet_plan_with(sk, None)
    }

    /// Wie [`fillet_plan_at`](Self::fillet_plan_at), mit dem Wert `over` statt des Felds.
    fn fillet_plan_with(&self, sk: &Sketch, over: Over) -> Option<FilletPlan> {
        let [a, b] = self.curve_picks()?;
        let radius = match self.fillet_run {
            Some((arc, r)) => sk.radius(arc).unwrap_or(r),
            None => over
                .filter(|(f, _)| *f == FieldKind::Radius)
                .map(|(_, v)| v)
                .or_else(|| self.input.locked(FieldKind::Radius))
                .or_else(|| self.fillet_default_radius(sk))?,
        };
        sk.fillet_plan(a, b, radius)
    }

    /// Startradius der Rundung nach der Wahl beider Kurven: Fusion zeigt „einen Radius im
    /// Verhältnis zur kleineren der gewählten Kurven“. Hier [`FILLET_DEFAULT_SHARE`] ihrer Länge;
    /// passt der nicht, je die Hälfte, bis er passt.
    fn fillet_default_radius(&self, sk: &Sketch) -> Option<f64> {
        let [a, b] = self.curve_picks()?;
        let len = sk.curve_length(a.curve)?.min(sk.curve_length(b.curve)?);
        let mut r = len * FILLET_DEFAULT_SHARE;
        for _ in 0..12 {
            if r.is_finite() && r > 0.0 && sk.fillet_plan(a, b, r).is_some() {
                return Some(r);
            }
            r *= 0.5;
        }
        None
    }

    /// Plan der Fase, für Vorschau und Klick: Längen aus den Feldern, sonst vom Zeiger; der Winkel
    /// aus dem Feld, sonst die Vorgabe.
    fn chamfer_plan_at(&self, sk: &Sketch, kind: ToolKind, _at: DVec2) -> Option<ChamferPlan> {
        self.chamfer_plan_with(sk, kind, None)
    }

    /// Wie [`chamfer_plan_at`](Self::chamfer_plan_at), mit dem Wert `over` statt des Felds.
    fn chamfer_plan_with(&self, sk: &Sketch, kind: ToolKind, over: Over) -> Option<ChamferPlan> {
        use FieldKind as F;
        let [a, b] = self.curve_picks()?;
        let first = self.length_at(sk, F::Distance, over)?;
        let shape = match kind {
            ToolKind::ChamferEqual => ChamferKind::Equal(first),
            ToolKind::ChamferDistanceAngle => ChamferKind::DistanceAngle(
                first,
                self.input.locked(F::Angle).unwrap_or(CHAMFER_ANGLE_DEFAULT),
            ),
            ToolKind::ChamferTwoDistances => {
                ChamferKind::TwoDistances(first, self.length_at(sk, F::Distance2, over)?)
            }
            _ => return None,
        };
        sk.chamfer_plan(a, b, shape)
    }

    /// Legt Rundung oder Fase mit dem Plan der Vorschau an und löst. Fehler ändern nichts
    /// ([`atomic`](Self::atomic)), die Stufe bleibt.
    fn create_fillet(
        &mut self,
        sk: &mut Sketch,
        kind: ToolKind,
        at: DVec2,
        prior: &Sketch,
    ) -> Result<Created, Msg> {
        if kind == ToolKind::Fillet {
            let plan = self
                .fillet_plan_at(sk, at)
                .ok_or_else(|| self.fillet_refusal(sk))?;
            let ids = sk
                .add_fillet(&plan, self.fillet_run.map(|(arc, _)| arc))
                .map_err(err)?;
            self.solve_checked(sk, prior).map_err(|e| {
                let small = prior.clone();
                let fits = |mut t: Sketch| {
                    let tiny = plan.radius * SMALLER;
                    let added = t
                        .fillet_plan(plan.picks[0], plan.picks[1], tiny)
                        .is_some_and(|p| t.add_fillet(&p, None).is_ok());
                    added && solves_like_before(t, prior)
                };
                if fits(small) { kind.refusal() } else { e }
            })?;
            self.fillet_run.get_or_insert((ids.arc, plan.radius));
            return Ok(Created::Fillet(ids));
        }
        let plan = self
            .chamfer_plan_at(sk, kind, at)
            .ok_or_else(|| self.chamfer_refusal(sk, kind))?;
        let ids = sk.add_chamfer(&plan).map_err(err)?;
        self.solve_checked(sk, prior).map_err(|e| {
            let small = prior.clone();
            let fits = |mut t: Sketch| {
                let shape = match plan.kind {
                    ChamferKind::Equal(d) => ChamferKind::Equal(d * SMALLER),
                    ChamferKind::TwoDistances(d, e) => {
                        ChamferKind::TwoDistances(d * SMALLER, e * SMALLER)
                    }
                    ChamferKind::DistanceAngle(d, a) => ChamferKind::DistanceAngle(d * SMALLER, a),
                };
                let added = t
                    .chamfer_plan(plan.picks[0], plan.picks[1], shape)
                    .is_some_and(|p| t.add_chamfer(&p).is_ok());
                added && solves_like_before(t, prior)
            };
            if fits(small) { kind.refusal() } else { e }
        })?;
        Ok(Created::Chamfer(ids))
    }

    /// Die Meldung, wenn zur letzten Stufe keine Rundung passt: Ellipse und Spline haben ihre eigene.
    fn fillet_refusal(&self, sk: &Sketch) -> Msg {
        if self.pending_curves.iter().all(|&c| is_exact_curve(sk, c)) {
            ToolKind::Fillet.refusal()
        } else {
            crate::msg!("sketch-fillet-kinds")
        }
    }

    /// Die Meldung, wenn zur letzten Stufe keine Fase passt.
    fn chamfer_refusal(&self, sk: &Sketch, kind: ToolKind) -> Msg {
        match self.curve_picks() {
            Some([a, b]) if !chamfer_possible(sk, a, b) => crate::msg!("sketch-chamfer-fixed"),
            _ => kind.refusal(),
        }
    }

    /// Nimmt die Kurve unter dem Zeiger: ohne Kurve oder bei einer schon gewählten passiert nichts,
    /// eine unpassende Art ergibt eine Meldung.
    fn pick_curve(&mut self, sk: &Sketch, kind: ToolKind, cur: &DrawCursor) -> Result<(), Msg> {
        let Snap::Curve(c) = cur.snap else {
            return Ok(());
        };
        check_pick(sk, kind, c)?;
        if !self.pending_curves.contains(&c) {
            self.pending_curves.push(c);
        }
        Ok(())
    }

    /// Erster Klick des tangentialen Bogens: Er braucht einen gefangenen Punkt, an dem eine Linie
    /// oder ein Bogen endet.
    fn begin_tangent_arc(&mut self, sk: &Sketch, cur: &DrawCursor) -> Result<(), Msg> {
        let tol = sk.tolerance().linear;
        let prev = cur
            .point(tol)
            .and_then(|p| tangent_start_curve(sk, p, None))
            .ok_or_else(|| ToolKind::ArcTangent.refusal())?;
        self.pending_pos.push(cur.at);
        self.pending_snaps.push(cur.remember(tol));
        self.auto_tangent = Some(prev);
        Ok(())
    }

    /// Anfang des laufenden tangentialen Bogens: Punkt und Vorgänger, Lage und Abgangsrichtung.
    fn tangent_start(&self, sk: &Sketch) -> Option<(PointId, CurveId, DVec2, DVec2)> {
        let prev = self.auto_tangent?;
        let hit = *self.pending_snaps.first()?;
        let start = DrawCursor::remembered(hit, sk).point(sk.tolerance().linear)?;
        let leaving = leaving_direction(sk, prev, start)?;
        Some((start, prev, sk.point_xy(start).ok()?, leaving))
    }

    /// Die Meldung, wenn der letzte Klick keinen Plan ergibt.
    fn finish_refusal(&self, sk: &Sketch, kind: ToolKind) -> Msg {
        match kind {
            ToolKind::Arc3P if self.input.locked(FieldKind::Radius).is_some() => {
                crate::msg!("sketch-arc-radius-chord")
            }
            ToolKind::Arc3P => crate::msg!("sketch-circle-collinear"),
            ToolKind::PolygonEdge => crate::msg!("sketch-polygon-edge-side"),
            ToolKind::ArcTangent if self.tangent_start(sk).is_some() => {
                crate::msg!("sketch-arc-tangent-straight")
            }
            // Die Stufe des Mittelbogens, siehe `click_kind`.
            ToolKind::SlotThreePointArc | ToolKind::SlotCenterPointArc
                if self.pending_pos.len() == 2 =>
            {
                match kind {
                    ToolKind::SlotCenterPointArc => kind.refusal(),
                    _ if self.input.locked(FieldKind::Radius).is_some() => {
                        crate::msg!("sketch-arc-radius-chord")
                    }
                    _ => crate::msg!("sketch-circle-collinear"),
                }
            }
            _ if kind.is_straight_slot() || kind.is_arc_slot() => {
                crate::msg!("sketch-slot-too-wide")
            }
            _ => kind.refusal(),
        }
    }

    /// Tangentialer Bogen ab `start`, das Ende an der Lage von `cur`: Mitte und Ende anlegen, bei
    /// getauschter Lage (der Bogen läuft gegen den Uhrzeigersinn) `start` als Ende, dann die Tangente
    /// an `prev`, der Fang am Ende, lösen. Setzt `created` und `edit_label`.
    pub(crate) fn create_tangent_arc(
        &mut self,
        sk: &mut Sketch,
        start: PointId,
        prev: CurveId,
        cur: &DrawCursor,
        prior: &Sketch,
    ) -> Result<CurveId, Msg> {
        let straight = || crate::msg!("sketch-arc-tangent-straight");
        let from = sk.point_xy(start).map_err(err)?;
        let leaving = leaving_direction(sk, prev, start).ok_or_else(straight)?;
        let plan = shapes::tangent_arc(from, leaving, cur.at, sk.tolerance().linear)
            .ok_or_else(straight)?;
        let center = sk.add_point(plan.center.x, plan.center.y).map_err(err)?;
        let end = self.attach(sk, None, cur)?;
        let arc = if plan.start == from {
            sk.add_arc(center, start, end)
        } else {
            sk.add_arc(center, end, start)
        }
        .map_err(err)?;
        sk.add_constraint(ConstraintKind::Tangent(arc, prev))
            .map_err(err)?;
        self.solve_checked(sk, prior)?;
        let created = Created::Arc(arc);
        self.edit_label = Some(created.undo_label());
        self.created = Some(created);
        Ok(arc)
    }

    /// Drücken auf dem letzten Punkt des Linienzugs wird beim Ziehen ein tangentialer Bogen: Greift
    /// nur im Linienwerkzeug, wenn `at` im Fangradius des Punkts liegt und dort eine Kurve endet.
    pub fn begin_line_arc(&mut self, sk: &Sketch, at: DVec2, radius: f64) -> bool {
        // Die Mittelpunktlinie hat keinen Linienzug, an dem ein Bogen anschließen könnte.
        if self.tool != Tool::Line || self.is_midpoint_line() || !at.is_finite() {
            return false;
        }
        let Some(&start) = self.pending.first() else {
            return false;
        };
        if sk.point_xy(start).map_or(true, |p| p.distance(at) > radius) {
            return false;
        }
        let Some(prev) = tangent_start_curve(sk, start, self.line_chain) else {
            return false;
        };
        self.line_arc = Some(LineArcDrag { start, prev });
        true
    }

    /// Loslassen: legt den Bogen wie der tangentiale Bogen an, der Linienzug läuft von dessen Ende
    /// weiter. Der Zug endet in jedem Fall; wird kein Bogen daraus, bleibt der Linienzug, wie er
    /// war, und `message` erklärt es.
    pub fn finish_line_arc(
        &mut self,
        sk: &mut Sketch,
        raw: DVec2,
        radius: f64,
    ) -> Result<(), String> {
        if self.line_arc.is_none() || !raw.is_finite() {
            self.line_arc = None;
            return Ok(());
        }
        self.cursor = Some(raw);
        self.created = None;
        // Noch während des Zugs auflösen: ohne Felder und ohne Richtung.
        let cur = self.resolve_cursor(sk, raw, radius);
        let Some(drag) = self.line_arc.take() else {
            return Ok(());
        };
        self.atomic(sk, |se, sk, prior| {
            let arc = se.create_tangent_arc(sk, drag.start, drag.prev, &cur, prior)?;
            let far_end = match sk.curve(arc).map(|d| &d.kind) {
                Some(&CurveKind::Arc { start, end, .. }) if start == drag.start => end,
                Some(&CurveKind::Arc { start, .. }) => start,
                _ => return Err(ToolKind::ArcTangent.refusal()),
            };
            se.pending = vec![far_end];
            se.line_chain = Some(arc);
            se.line_after_arc = Some(arc);
            Ok(())
        })
    }

    /// Vorschau des laufenden Zugs auf dem letzten Punkt: der tangentiale Bogen bis `at`.
    pub fn line_arc_preview(&self, sk: &Sketch, at: DVec2) -> Option<Vec<Vec<DVec2>>> {
        let drag = self.line_arc?;
        let from = sk.point_xy(drag.start).ok()?;
        let leaving = leaving_direction(sk, drag.prev, drag.start)?;
        let arc = shapes::tangent_arc(from, leaving, at, sk.tolerance().linear)?;
        Some(ShapePlan::Arc(arc).outline(PREVIEW_STEPS_PER_TURN))
    }

    /// Legt die Form in einem Zug an, bindet und löst, setzt `created` und `edit_label` und ruft
    /// `clear_pending`. Wird aus den Lagen keine Form, bleibt alles bis auf die Meldung, wie es war.
    fn finish_kind(
        &mut self,
        sk: &mut Sketch,
        kind: ToolKind,
        cur: &DrawCursor,
        prior: &Sketch,
    ) -> Result<(), Msg> {
        if kind.is_fillet_or_chamfer() {
            let created = self.create_fillet(sk, kind, cur.at, prior)?;
            self.modify_edits = (self.modify_edits.0 + 1, Some(self.tool));
            self.edit_label = Some(created.undo_label());
            self.created = Some(created);
            self.clear_pending();
            return Ok(());
        }
        if kind == ToolKind::Conic {
            return self.finish_conic(sk, prior);
        }
        // Beim letzten Klick von `3 tangential` zählt die Kurve unter dem Zeiger.
        let third = match (kind, cur.snap) {
            (ToolKind::Circle3T, Snap::Curve(c)) if !self.pending_curves.contains(&c) => {
                check_pick(sk, kind, c)?;
                Some(c)
            }
            (ToolKind::Circle3T, _) => return Ok(()),
            _ => None,
        };
        let at = if third.is_some() { cur.raw } else { cur.at };
        let plan = self
            .plan_with(sk, kind, at, third)
            .ok_or_else(|| self.finish_refusal(sk, kind))?;
        let mut hits: Vec<DrawCursor> = self
            .pending_snaps
            .iter()
            .map(|&hit| DrawCursor::remembered(hit, sk))
            .collect();
        hits.push(cur.clone());
        let created = match (kind, plan) {
            (ToolKind::Rect3P, ShapePlan::Quad(corners)) => {
                let rect = sk.add_rect_three_point(corners).map_err(err)?;
                self.bind_own(sk, &rect.points, &hits)?;
                self.solve_checked(sk, prior)?;
                Created::Rectangle(rect)
            }
            (ToolKind::RectCenter, ShapePlan::Quad(_)) => {
                let ids = sk.add_rect_center(self.pending_pos[0], at).map_err(err)?;
                let mut own = vec![ids.center];
                own.extend(ids.rect.points);
                self.bind_own(sk, &own, &hits)?;
                self.solve_checked(sk, prior)?;
                Created::Rectangle(ids.rect)
            }
            (ToolKind::Circle2T | ToolKind::Circle3T, ShapePlan::Circle(m, r)) => {
                let mut curves = self.pending_curves.clone();
                curves.extend(third);
                Created::Circle(self.add_tangent_circle(sk, m, r, &curves, prior)?)
            }
            (_, ShapePlan::Circle(m, r)) => {
                let center = sk.add_point(m.x, m.y).map_err(err)?;
                let circle = sk.add_circle(center, r).map_err(err)?;
                for hit in &hits {
                    self.bind_rim(sk, circle, hit)?;
                }
                self.solve_checked(sk, prior)?;
                Created::Circle(circle)
            }
            (ToolKind::Arc3P, ShapePlan::Arc(arc)) => {
                let center = sk.add_point(arc.center.x, arc.center.y).map_err(err)?;
                let first = self.attach(sk, None, &hits[0])?;
                let second = self.attach(sk, None, &hits[1])?;
                let curve = if arc.start == self.pending_pos[0] {
                    sk.add_arc(center, first, second)
                } else {
                    sk.add_arc(center, second, first)
                }
                .map_err(err)?;
                self.bind_rim(sk, curve, &hits[2])?;
                self.solve_checked(sk, prior)?;
                Created::Arc(curve)
            }
            (ToolKind::ArcTangent, ShapePlan::Arc(_)) => {
                let (start, prev, ..) = self.tangent_start(sk).ok_or_else(|| kind.refusal())?;
                Created::Arc(self.create_tangent_arc(sk, start, prev, cur, prior)?)
            }
            (
                ToolKind::PolygonInscribed | ToolKind::PolygonCircumscribed | ToolKind::PolygonEdge,
                ShapePlan::Polygon(poly),
            ) => {
                let ids = sk.add_polygon(&poly).map_err(err)?;
                let tol = sk.tolerance().linear;
                let circumscribed = kind == ToolKind::PolygonCircumscribed;
                let own = [ids.center, ids.points[0], ids.points[1]];
                // Umbeschrieben liegt der letzte Klick an der Seitenmitte, nicht an einem eigenen Punkt.
                let bound = if circumscribed {
                    &hits[..hits.len() - 1]
                } else {
                    &hits[..]
                };
                self.bind_own(sk, &own, bound)?;
                if let Some(q) = cur
                    .point(tol)
                    .filter(|q| circumscribed && *q != ids.center && !ids.points.contains(q))
                {
                    sk.add_constraint(ConstraintKind::Midpoint(q, ids.lines[0]))
                        .map_err(err)?;
                }
                self.solve_checked(sk, prior)?;
                self.polygon_sides = self.current_sides();
                Created::Polygon {
                    ids,
                    inscribed: kind == ToolKind::PolygonInscribed,
                }
            }
            (_, ShapePlan::Slot(plan)) => {
                let style = if kind == ToolKind::SlotCenterPoint {
                    SlotStyle::CenterPoint
                } else {
                    SlotStyle::CenterToCenter
                };
                let ids = sk.add_slot(&plan, style).map_err(err)?;
                self.bind_slot(sk, kind, &ids, &hits[..hits.len() - 1])?;
                self.solve_checked(sk, prior)?;
                Created::Slot(ids)
            }
            (_, ShapePlan::ArcSlot(plan)) => {
                let ids = sk.add_arc_slot(&plan).map_err(err)?;
                let own = [ids.center, ids.ends[0], ids.ends[1]];
                self.bind_own(sk, &own, &hits[..hits.len() - 1])?;
                self.solve_checked(sk, prior)?;
                Created::ArcSlot(ids)
            }
            _ => return Err(kind.refusal()),
        };
        self.edit_label = Some(created.undo_label());
        self.created = Some(created);
        self.clear_pending();
        Ok(())
    }

    /// Der Kegelschnitt aus den drei gemerkten Lagen samt ihrem Fang, mit dem Rho aus dem Feld. Die
    /// Lage des letzten Klicks zählt nicht, er bestätigt nur.
    fn finish_conic(&mut self, sk: &mut Sketch, prior: &Sketch) -> Result<(), Msg> {
        let rho = self.current_rho();
        let hits: Vec<DrawCursor> = self
            .pending_snaps
            .iter()
            .map(|&hit| DrawCursor::remembered(hit, sk))
            .collect();
        let [first, second, third] = hits.as_slice() else {
            return Err(ToolKind::Conic.refusal());
        };
        let start = self.attach(sk, None, first)?;
        let end = self.attach(sk, None, second)?;
        let apex = self.attach(sk, None, third)?;
        let curve = sk.add_conic(start, end, apex, rho).map_err(err)?;
        self.solve_checked(sk, prior)?;
        self.conic_rho = rho;
        let created = Created::Conic(curve);
        self.edit_label = Some(created.undo_label());
        self.created = Some(created);
        self.clear_pending();
        Ok(())
    }

    /// Rho des laufenden Kegelschnitts: das getippte, sonst das vorgeschlagene.
    pub(crate) fn current_rho(&self) -> f64 {
        self.input.locked(FieldKind::Rho).unwrap_or(self.conic_rho)
    }

    /// Bindet die ersten Klicks eines geraden Langlochs (die Breite bindet nie). „Gesamt“ hat an den
    /// äußeren Enden keine eigenen Punkte (Ruling Task 2): Der gefangene Punkt liegt auf dem Ende.
    fn bind_slot(
        &mut self,
        sk: &mut Sketch,
        kind: ToolKind,
        ids: &SlotIds,
        hits: &[DrawCursor],
    ) -> Result<(), Msg> {
        if kind != ToolKind::SlotOverall {
            let mut own = ids.centers.to_vec();
            own.extend(ids.mid);
            return self.bind_own(sk, &own, hits);
        }
        let tol = sk.tolerance().linear;
        for (hit, cap) in hits.iter().zip(ids.caps) {
            if !matches!(hit.remember(tol).snap, Snap::None | Snap::Grid) {
                let q = self.attach(sk, None, hit)?;
                sk.add_constraint(ConstraintKind::PointOnCurve(q, cap))
                    .map_err(err)?;
            }
        }
        Ok(())
    }

    /// Kreis exakt an der gerechneten Lage, dann die Tangenten. Wandert seine Mitte beim Lösen, wäre
    /// es eine andere Lösung als die Vorschau: abgelehnt.
    fn add_tangent_circle(
        &mut self,
        sk: &mut Sketch,
        m: DVec2,
        r: f64,
        curves: &[CurveId],
        prior: &Sketch,
    ) -> Result<CurveId, Msg> {
        let center = sk.add_point(m.x, m.y).map_err(err)?;
        let circle = sk.add_circle(center, r).map_err(err)?;
        for &c in curves {
            sk.add_constraint(ConstraintKind::Tangent(c, circle))
                .map_err(err)?;
        }
        let refused = || ToolKind::Circle3T.refusal();
        self.solve_checked(sk, prior).map_err(|_| refused())?;
        let moved = sk.point_xy(center).map_err(err)?.distance(m);
        if moved > 10.0 * sk.tolerance().linear {
            return Err(refused());
        }
        Ok(circle)
    }

    /// Der Plan der laufenden Form mit dem Zeiger an `at`; `None`, solange (oder wenn) daraus keine
    /// Form wird. Beim letzten Klick von `3 tangential` ist `at` die Rohlage, die dritte Kurve steht
    /// im Zeiger dieses Bilds ([`update_cursor`](Self::update_cursor)). Ein Bogenlangloch zeigt in der
    /// Stufe seines Mittelbogens diesen Bogen.
    pub fn kind_plan(&self, sk: &Sketch, at: DVec2) -> Option<ShapePlan> {
        let third = self.draw_cursor.as_ref().and_then(|c| match c.snap {
            // Ein Buchstabe ist keine dritte Kurve (der Klick meldet das).
            Snap::Curve(curve) if sk.text_of_curve(curve).is_none() => Some(curve),
            _ => None,
        });
        self.plan_with(sk, self.planned_kind()?, at, third)
    }

    /// Dieselbe Rechnung für Vorschau und Klick.
    fn plan_with(
        &self,
        sk: &Sketch,
        kind: ToolKind,
        at: DVec2,
        third: Option<CurveId>,
    ) -> Option<ShapePlan> {
        let tol = sk.tolerance().linear;
        let circle = |(m, r)| ShapePlan::Circle(m, r);
        match (
            kind,
            self.pending_pos.as_slice(),
            self.pending_curves.as_slice(),
        ) {
            (ToolKind::Fillet, _, _) => self.fillet_plan_at(sk, at).map(|p| ShapePlan::Arc(p.arc)),
            (ToolKind::Rect3P, &[a, b], _) => {
                shapes::rect_three_point(a, b, at, tol).map(ShapePlan::Quad)
            }
            (ToolKind::RectCenter, &[center], _) => {
                shapes::rect_center(center, at, tol).map(ShapePlan::Quad)
            }
            (ToolKind::Circle2P, &[a], _) => {
                let r = a.distance(at) / 2.0;
                (r > tol && r.is_finite()).then(|| ShapePlan::Circle((a + at) / 2.0, r))
            }
            (ToolKind::Circle3P, &[a, b], _) => shapes::circle_through(a, b, at, tol).map(circle),
            (ToolKind::Circle2T, _, &[l0, l1]) => {
                let diameter = self.input.locked(FieldKind::Radius).map(|r| 2.0 * r);
                tangent_circles::tangent_circle_two_lines(sk, l0, l1, at, diameter).map(circle)
            }
            (ToolKind::Circle3T, _, &[c0, c1]) => {
                tangent_circles::tangent_circle_three(sk, [c0, c1, third?], at).map(circle)
            }
            (ToolKind::PolygonInscribed, &[center], _) => {
                shapes::polygon_inscribed(center, at, self.current_sides(), tol)
                    .map(ShapePlan::Polygon)
            }
            (ToolKind::PolygonCircumscribed, &[center], _) => {
                shapes::polygon_circumscribed(center, at, self.current_sides(), tol)
                    .map(ShapePlan::Polygon)
            }
            (ToolKind::PolygonEdge, &[a, b], _) => {
                shapes::polygon_edge(a, b, at, self.current_sides(), tol).map(ShapePlan::Polygon)
            }
            (ToolKind::Arc3P, &[start, end], _) => {
                let radius = self.input.locked(FieldKind::Radius);
                if radius.is_some_and(|r| !radius_spans(start, end, r, tol)) {
                    return None;
                }
                shapes::arc_through(start, end, at, tol).map(ShapePlan::Arc)
            }
            (ToolKind::ArcTangent, &[_], _) => {
                let (.., from, leaving) = self.tangent_start(sk)?;
                shapes::tangent_arc(from, leaving, at, tol).map(ShapePlan::Arc)
            }
            (ToolKind::SlotCenterToCenter, &[a, b], _) => {
                shapes::slot_center_to_center(a, b, at, tol).map(ShapePlan::Slot)
            }
            (ToolKind::SlotOverall, &[a, b], _) => {
                shapes::slot_overall(a, b, at, tol).map(ShapePlan::Slot)
            }
            (ToolKind::SlotCenterPoint, &[c, end], _) => {
                shapes::slot_center_point(c, end, at, tol).map(ShapePlan::Slot)
            }
            (ToolKind::SlotThreePointArc | ToolKind::SlotCenterPointArc, &[a, b], _) => {
                let radius = self.input.locked(FieldKind::Radius);
                if radius.is_some_and(|r| !radius_spans(a, b, r, tol)) {
                    return None;
                }
                slot_axis(kind, a, b, at, tol).map(ShapePlan::Arc)
            }
            (ToolKind::SlotThreePointArc | ToolKind::SlotCenterPointArc, &[a, b, c], _) => {
                let axis = slot_axis(kind, a, b, c, tol)?;
                shapes::arc_slot(axis, at, tol).map(ShapePlan::ArcSlot)
            }
            _ => None,
        }
    }

    /// Vorschau der laufenden Form, aus demselben Plan wie das Ergebnis. Vor dem Plan zeigen
    /// `Rect3P`, `Circle3P`, `PolygonEdge` und alle Langlöcher die Linie zum Zeiger.
    pub fn kind_preview(&self, sk: &Sketch, at: DVec2) -> Option<Vec<Vec<DVec2>>> {
        if self.planned_kind() == Some(ToolKind::Conic) {
            return self.conic_preview(sk, at);
        }
        if let Some(kind) = self
            .planned_kind()
            .filter(|&k| k.is_fillet_or_chamfer() && k != ToolKind::Fillet)
        {
            let plan = self.chamfer_plan_at(sk, kind, at)?;
            return Some(vec![plan.touch.to_vec()]);
        }
        let shows_line = self.planned_kind().is_some_and(|k| {
            k.is_straight_slot()
                || k.is_arc_slot()
                || matches!(
                    k,
                    ToolKind::Rect3P | ToolKind::Circle3P | ToolKind::PolygonEdge
                )
        });
        if let (true, &[from]) = (shows_line, self.pending_pos.as_slice()) {
            return (from.distance(at) > sk.tolerance().linear).then(|| vec![vec![from, at]]);
        }
        Some(self.kind_plan(sk, at)?.outline(PREVIEW_STEPS_PER_TURN))
    }

    /// Vorschau des Kegelschnitts: erst die Linie zum Zeiger, dann mit dem Zeiger als Scheitel,
    /// zuletzt mit dem gesetzten Scheitel und dem Rho aus dem Feld, jeweils mit den Hilfslinien.
    fn conic_preview(&self, sk: &Sketch, at: DVec2) -> Option<Vec<Vec<DVec2>>> {
        let tol = sk.tolerance().linear;
        let (start, end, apex) = match *self.pending_pos.as_slice() {
            [from] => {
                return (from.distance(at) > tol).then(|| vec![vec![from, at]]);
            }
            [start, end] if !conic_apex_ok(start, at, end, tol) => {
                return Some(vec![vec![start, end]]);
            }
            [start, end] => (start, end, at),
            [start, end, apex] => (start, end, apex),
            _ => return None,
        };
        let curve = conic_nurbs(start, apex, end, self.current_rho()).ok()?;
        Some(vec![
            vec![start, apex, end],
            sample_nurbs(&curve, CONIC_PREVIEW_STEPS),
        ])
    }

    /// Linienzug des laufenden Splines mit Kontrollpunkten, der Zeiger als letzter Kontrollpunkt;
    /// dieselbe Kurve wie [`Sketch::add_control_spline`]. `None` in jedem anderen Werkzeug und vor
    /// dem ersten Punkt.
    pub fn control_spline_preview(&self, sk: &Sketch, at: DVec2) -> Option<Vec<DVec2>> {
        if self.tool != Tool::Spline
            || self.kinds.spline != ToolKind::SplineControl
            || self.pending.is_empty()
        {
            return None;
        }
        let mut points: Vec<DVec2> = self
            .pending
            .iter()
            .filter_map(|&p| sk.point_xy(p).ok())
            .collect();
        points.push(at);
        let curve = control_spline_nurbs(&points, self.spline_degree).ok()?;
        let (lo, hi) = curve.domain();
        let steps = (hi - lo).ceil().max(1.0) as usize * CONTROL_PREVIEW_STEPS;
        Some(sample_nurbs(&curve, steps))
    }

    /// Lage mit den gesperrten Größen der laufenden Form; `None` ohne Sperre.
    pub(crate) fn kind_locked_position(&self, sk: &Sketch, cur: &DrawCursor) -> Option<DVec2> {
        use FieldKind as F;
        let locked = |kind| self.input.locked(kind);
        match (self.planned_kind()?, self.pending_pos.as_slice()) {
            (ToolKind::Rect3P, &[from]) => {
                let len = locked(F::Width);
                match locked(F::Angle) {
                    Some(angle) => Some(locked_ray(from, DVec2::X, cur, len, angle)),
                    None => Some(from + toward_pointer(cur, from) * len?),
                }
            }
            (ToolKind::Rect3P, &[a, b]) => {
                let depth = locked(F::Depth)?;
                let normal = (b - a).try_normalize()?.perp();
                let side = normal.dot(cur.raw - a).signum();
                Some(cur.at + normal * (side * depth - normal.dot(cur.at - a)))
            }
            (ToolKind::RectCenter, &[center]) => {
                let (w, h) = (locked(F::Width), locked(F::Height));
                if w.is_none() && h.is_none() {
                    return None;
                }
                let size = cur.at - center;
                Some(DVec2::new(
                    w.map_or(cur.at.x, |w| center.x + size.x.signum() * w / 2.0),
                    h.map_or(cur.at.y, |h| center.y + size.y.signum() * h / 2.0),
                ))
            }
            (ToolKind::Circle2P, &[from]) => {
                Some(from + toward_pointer(cur, from) * locked(F::Diameter)?)
            }
            (ToolKind::Circle2T, _) => {
                let d = 2.0 * locked(F::Radius)?;
                let &[l0, l1] = self.pending_curves.as_slice() else {
                    return None;
                };
                let (m, _) =
                    tangent_circles::tangent_circle_two_lines(sk, l0, l1, cur.raw, Some(d))?;
                Some(m)
            }
            (ToolKind::PolygonInscribed | ToolKind::PolygonCircumscribed, &[center]) => {
                Some(center + toward_pointer(cur, center) * locked(F::Radius)?)
            }
            // Wie bei der Linie: Ein getippter Winkel gilt gegen die Waagerechte, der Zeiger wählt
            // die Seite (und ohne Länge diese).
            (ToolKind::PolygonEdge, &[from]) => match locked(F::Angle) {
                Some(angle) => Some(locked_ray(from, DVec2::X, cur, locked(F::Length), angle)),
                None => Some(from + toward_pointer(cur, from) * locked(F::Length)?),
            },
            (ToolKind::Arc3P, &[start, end]) => {
                let tol = sk.tolerance().linear;
                through_at_radius(start, end, locked(F::Radius)?, cur.raw, tol)
            }
            (ToolKind::ArcTangent, &[_]) => {
                let (radius, sweep) = (locked(F::Radius), locked(F::Sweep));
                if radius.is_none() && sweep.is_none() {
                    return None;
                }
                let (.., from, leaving) = self.tangent_start(sk)?;
                let tol = sk.tolerance().linear;
                // Ohne Lage (Zeiger auf der Tangente) bleibt nur der Anfang: kein Bogen, kein Plan.
                Some(
                    shapes::tangent_arc_locked(from, leaving, radius, sweep, cur.raw, tol)
                        .unwrap_or(from),
                )
            }
            (ToolKind::SlotCenterToCenter | ToolKind::SlotOverall, &[from]) => {
                Some(from + toward_pointer(cur, from) * locked(F::Length)?)
            }
            // Die Länge ist immer Mitte zu Mitte, der Zeiger gibt nur die Hälfte.
            (ToolKind::SlotCenterPoint, &[mid]) => {
                Some(mid + toward_pointer(cur, mid) * (locked(F::Length)? / 2.0))
            }
            (kind, &[a, b]) if kind.is_straight_slot() => {
                let half = locked(F::Width)? / 2.0;
                let normal = (b - a).try_normalize()?.perp();
                let side = normal.dot(cur.raw - a).signum();
                Some(cur.at + normal * (side * half - normal.dot(cur.at - a)))
            }
            (ToolKind::SlotThreePointArc, &[start, end]) => match locked(F::Radius) {
                Some(r) => through_at_radius(start, end, r, cur.raw, sk.tolerance().linear),
                None => through_at_sweep(start, end, locked(F::Sweep)?, cur.raw),
            },
            (ToolKind::SlotCenterPointArc, &[center]) => {
                Some(center + toward_pointer(cur, center) * locked(F::Radius)?)
            }
            (ToolKind::SlotCenterPointArc, &[center, start]) => {
                Some(center + DVec2::from_angle(locked(F::Sweep)?).rotate(start - center))
            }
            (kind, &[a, b, c]) if kind.is_arc_slot() => {
                let half = locked(F::Width)? / 2.0;
                let axis = slot_axis(kind, a, b, c, sk.tolerance().linear)?;
                let (m, r) = (axis.center, axis.radius());
                let along = (cur.raw - m).try_normalize()?;
                // Innen geht es nur, solange der Radius für die halbe Breite reicht; sonst käme die
                // Lage auf die andere Seite der Mitte und ergäbe still eine andere Breite.
                let inside = cur.raw.distance(m) < r && half < r;
                Some(m + along * if inside { r - half } else { r + half })
            }
            _ => None,
        }
    }

    /// Wert, den das Feld `kind` der laufenden Form vor dem ersten Zeichen zeigt.
    pub(crate) fn kind_field_value(&self, sk: &Sketch, kind: FieldKind) -> Option<f64> {
        use FieldKind as F;
        if kind == F::Sides {
            return Some(self.current_sides() as f64);
        }
        if kind == F::Rho {
            return Some(self.conic_rho);
        }
        let at = self.draw_cursor.as_ref()?.at;
        match (self.planned_kind()?, self.pending_pos.as_slice(), kind) {
            (ToolKind::Fillet, _, F::Radius) => self.fillet_default_radius(sk),
            (k, _, F::Radius | F::Distance | F::Distance2) if k.is_fillet_or_chamfer() => {
                self.chamfer_default_length(sk)
            }
            (ToolKind::ChamferDistanceAngle, _, F::Angle) => Some(CHAMFER_ANGLE_DEFAULT),
            (ToolKind::Rect3P, &[from], F::Width) => Some(from.distance(at)),
            (ToolKind::Rect3P, &[from], F::Angle) => {
                let along = at - from;
                Some(along.y.abs().atan2(along.x))
            }
            (ToolKind::Rect3P, &[a, b], F::Depth) => {
                Some((b - a).try_normalize()?.perp().dot(at - a).abs())
            }
            (ToolKind::RectCenter, &[center], F::Width) => Some(2.0 * (at.x - center.x).abs()),
            (ToolKind::RectCenter, &[center], F::Height) => Some(2.0 * (at.y - center.y).abs()),
            (ToolKind::Circle2P, &[from], F::Diameter) => Some(from.distance(at)),
            (ToolKind::PolygonInscribed | ToolKind::PolygonCircumscribed, &[c], F::Radius) => {
                Some(c.distance(at))
            }
            (ToolKind::PolygonEdge, &[from], F::Length) => Some(from.distance(at)),
            (ToolKind::PolygonEdge, &[from], F::Angle) => {
                let along = at - from;
                Some(along.y.abs().atan2(along.x))
            }
            (ToolKind::Circle2T, _, F::Radius) => match self.kind_plan(sk, at)? {
                ShapePlan::Circle(_, r) => Some(r),
                _ => None,
            },
            (ToolKind::SlotCenterToCenter | ToolKind::SlotOverall, &[from], F::Length) => {
                Some(from.distance(at))
            }
            (ToolKind::SlotCenterPoint, &[mid], F::Length) => Some(2.0 * mid.distance(at)),
            (_, &[a, b], F::Width) => Some(2.0 * (b - a).try_normalize()?.perp().dot(at - a).abs()),
            (ToolKind::SlotCenterPointArc, &[center], F::Radius) => Some(center.distance(at)),
            (slot, &[a, b, c], F::Width) => {
                let axis = slot_axis(slot, a, b, c, sk.tolerance().linear)?;
                Some(2.0 * (axis.center.distance(at) - axis.radius()).abs())
            }
            (
                ToolKind::Arc3P
                | ToolKind::ArcTangent
                | ToolKind::SlotThreePointArc
                | ToolKind::SlotCenterPointArc,
                _,
                F::Radius | F::Sweep,
            ) => match self.kind_plan(sk, at)? {
                ShapePlan::Arc(arc) if kind == F::Radius => Some(arc.radius()),
                ShapePlan::Arc(arc) => Some(arc.sweep()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Bindet die eigenen Punkte `own` an die Fangziele `hits`: gebunden wird der Punkt an der Lage
    /// des Treffers ([`attach`](Self::attach)), ohne solchen Punkt nichts.
    pub(crate) fn bind_own(
        &mut self,
        sk: &mut Sketch,
        own: &[PointId],
        hits: &[DrawCursor],
    ) -> Result<(), Msg> {
        let tol = sk.tolerance().linear;
        for hit in hits {
            let found = own
                .iter()
                .copied()
                .find(|&p| sk.point_xy(p).is_ok_and(|q| q.distance(hit.at) <= tol));
            if found.is_some() {
                self.attach(sk, found, hit)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Ablehnung von „Schneiden“ nennt die Fläche, nicht das Projizieren.
    #[test]
    fn intersect_refusal_has_own_text() {
        let text = ToolKind::Intersect.refusal().text();
        assert_eq!(text, crate::msg!("sketch-pick-intersect").text());
        assert_ne!(text, ToolKind::Project.refusal().text());
    }
}
