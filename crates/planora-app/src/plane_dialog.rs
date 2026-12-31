//! Felder der Konstruktionsebenen (Skizzen 6, Menü „Konstruieren“): Ebene versetzen, Ebene an
//! Winkel, Mittelfläche, Ebene durch drei Punkte und Tangentialebene wie in Autodesk Fusion, seit
//! TP 7 auch Lotrechte Ebene, Ebene durch zwei Kanten und Ebene entlang Pfad mit Ausdehnung
//! (Fusion „Größe“), Versatz und Anzeigegröße Standard/Erweitert (Spec 5.1, 5.3). Seit
//! TP 7 zeigt sie das gemeinsame Fenster „Konstruktionsgeometrie“
//! ([`crate::construct_dialog`]); dieses Modul liefert den Teil unter „Typ“ und „Methode“.
//!
//! Jede Methode hat Auswahlfelder (wie das Kantenfeld von „Verrunden“): Das aktive Feld nimmt
//! den nächsten Klick in der 3D-Ansicht ([`AppState::plane_pick`], mit dem passenden
//! [`PickFilter`]) oder im Ordner „Ursprung“ des Browsers. Abstand bzw. Winkel stehen in einem
//! Formelfeld. Die Vorschau zeigt die Ebene in der Hervorhebungsfarbe, berechnet mit
//! [`compute_plane`], ohne das Dokument zu ändern. „OK“ ist genau ein Rückgängig-Schritt,
//! „Abbrechen“, ✕ und Esc hinterlassen nichts. „Bearbeiten“ öffnet dasselbe Fenster mit den
//! Werten einer bestehenden Ebene.

use crate::browser::error_color;
use crate::formula_field::{FormulaField, names_hint, resolve_kept, stored_text, text_from_unit};
use crate::keymap::Action;
use crate::method_fields::MethodFields;
use crate::msg::{Msg, MsgArg};
use crate::plane_grip::{GripShape, PlaneGrip};
use crate::state::{AppState, MAX_COORD_MM, PickFilter};
use crate::ucs_part::{self, part_label};
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PlaneMethod,
    PlaneSize, PointRef, StdAxis, UvDirection, compute_plane, two_edges_coplanar,
};
use planora_feature::{
    AxisEdgeRef, EdgeRef, FaceRef, FeatureId, FeatureKind, FieldKey, Formulas, ParamUnit,
    StandardPlane, UcsPart, field_label,
};
use planora_i18n::tr;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame};
use planora_render::{Pick, PlaneRect};
use planora_sketch::plane_of_face;

/// Die Methoden der Konstruktionsebenen (Menü „Konstruieren“, Liste „Methode“).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneCommand {
    Offset,
    Angle,
    Mid,
    ThreePoints,
    Tangent,
    /// Fusion „Lotrechte Ebene“ (TP 7).
    Perpendicular,
    /// Fusion „Durch zwei Kanten“ (TP 7).
    TwoEdges,
    /// Fusion „Entlang Pfad“ (TP 7).
    AlongPath,
}

impl PlaneCommand {
    /// Reihenfolge im Menü und in der Liste „Methode“ (wie Fusion).
    pub const ALL: [PlaneCommand; 8] = [
        PlaneCommand::Offset,
        PlaneCommand::Angle,
        PlaneCommand::Tangent,
        PlaneCommand::Mid,
        PlaneCommand::Perpendicular,
        PlaneCommand::TwoEdges,
        PlaneCommand::ThreePoints,
        PlaneCommand::AlongPath,
    ];

    /// Name des Befehls (Menü, Fenstertitel).
    pub fn label(self) -> String {
        match self {
            PlaneCommand::Offset => tr!("plane-cmd-offset"),
            PlaneCommand::Angle => tr!("plane-cmd-angle"),
            PlaneCommand::Mid => tr!("plane-cmd-mid"),
            PlaneCommand::ThreePoints => tr!("plane-cmd-three-points"),
            PlaneCommand::Tangent => tr!("plane-cmd-tangent"),
            PlaneCommand::Perpendicular => tr!("plane-cmd-perpendicular"),
            PlaneCommand::TwoEdges => tr!("plane-cmd-two-edges"),
            PlaneCommand::AlongPath => tr!("plane-cmd-along-path"),
        }
    }

    /// Aktion der Tastenbelegung (ohne Vorgabetaste, belegbar).
    pub fn action(self) -> Action {
        match self {
            PlaneCommand::Offset => Action::PlaneOffset,
            PlaneCommand::Angle => Action::PlaneAngle,
            PlaneCommand::Mid => Action::PlaneMid,
            PlaneCommand::ThreePoints => Action::PlaneThreePoints,
            PlaneCommand::Tangent => Action::PlaneTangent,
            PlaneCommand::Perpendicular => Action::PlanePerpendicular,
            PlaneCommand::TwoEdges => Action::PlaneEdges,
            PlaneCommand::AlongPath => Action::PlaneAlongPath,
        }
    }

    /// Der Befehl zu einer Aktion.
    pub fn for_action(a: Action) -> Option<PlaneCommand> {
        PlaneCommand::ALL.into_iter().find(|c| c.action() == a)
    }

    /// Der Befehl, der eine Ebene mit dieser Definition anlegt.
    pub fn of(def: &PlaneDef) -> PlaneCommand {
        match def {
            PlaneDef::Offset { .. } => PlaneCommand::Offset,
            PlaneDef::Angle { .. } => PlaneCommand::Angle,
            PlaneDef::Mid { .. } => PlaneCommand::Mid,
            PlaneDef::ThreePoints(_) => PlaneCommand::ThreePoints,
            PlaneDef::Tangent { .. } => PlaneCommand::Tangent,
            PlaneDef::Perpendicular { .. } => PlaneCommand::Perpendicular,
            PlaneDef::TwoEdges { .. } => PlaneCommand::TwoEdges,
            PlaneDef::AlongPath { .. } => PlaneCommand::AlongPath,
        }
    }

    /// Die Methode im Modell.
    pub fn method(self) -> PlaneMethod {
        match self {
            PlaneCommand::Offset => PlaneMethod::Offset,
            PlaneCommand::Angle => PlaneMethod::Angle,
            PlaneCommand::Mid => PlaneMethod::Mid,
            PlaneCommand::ThreePoints => PlaneMethod::ThreePoints,
            PlaneCommand::Tangent => PlaneMethod::Tangent,
            PlaneCommand::Perpendicular => PlaneMethod::Perpendicular,
            PlaneCommand::TwoEdges => PlaneMethod::TwoEdges,
            PlaneCommand::AlongPath => PlaneMethod::AlongPath,
        }
    }

    /// Fester englischer Name für das Protokoll.
    pub fn command_name(self) -> &'static str {
        match self {
            PlaneCommand::Offset => "Offset plane",
            PlaneCommand::Angle => "Plane at angle",
            PlaneCommand::Mid => "Midplane",
            PlaneCommand::ThreePoints => "Plane through three points",
            PlaneCommand::Tangent => "Tangent plane",
            PlaneCommand::Perpendicular => "Perpendicular plane",
            PlaneCommand::TwoEdges => "Plane through two edges",
            PlaneCommand::AlongPath => "Plane along path",
        }
    }

    /// Die Auswahlfelder in der Reihenfolge des Fensters.
    pub fn slots(self) -> &'static [SlotKind] {
        match self {
            PlaneCommand::Offset => &[SlotKind::Base],
            PlaneCommand::Angle => &[SlotKind::Axis],
            PlaneCommand::Mid => &[SlotKind::Base, SlotKind::Base],
            PlaneCommand::ThreePoints => &[SlotKind::Point, SlotKind::Point, SlotKind::Point],
            PlaneCommand::Tangent => &[SlotKind::Face, SlotKind::Base],
            PlaneCommand::Perpendicular => &[SlotKind::PerpFace],
            PlaneCommand::TwoEdges => &[SlotKind::Line, SlotKind::Line],
            PlaneCommand::AlongPath => &[SlotKind::Path],
        }
    }

    /// Schlüssel der Formel des Zahlenfelds (Abstand oder Winkel), falls die Methode eine
    /// speichert. „Entlang Pfad“ hat ein Zahlenfeld ohne Formel (Anteil oder Länge, je nach
    /// Ausdehnung).
    fn number_key(self) -> Option<FieldKey> {
        match self {
            PlaneCommand::Offset | PlaneCommand::Perpendicular => Some(FieldKey::Abstand),
            PlaneCommand::Angle | PlaneCommand::Tangent => Some(FieldKey::Winkel),
            PlaneCommand::Mid
            | PlaneCommand::ThreePoints
            | PlaneCommand::TwoEdges
            | PlaneCommand::AlongPath => None,
        }
    }

    /// Die Einträge der Auswahlliste „Ausdehnung“ (in Fusion „Größe“), die erste ist die
    /// Vorgabe; leer, wenn die Methode keine Auswahl hat (Fusion-Abgleich 5: nur Versatz und
    /// Lotrechte Ebene gemessen, „Entlang Pfad“ nach Spec 5.3 und Fusion-API).
    pub fn extents(self) -> &'static [ExtentChoice] {
        match self {
            PlaneCommand::Offset | PlaneCommand::Perpendicular => {
                &[ExtentChoice::Distance, ExtentChoice::ToObject]
            }
            PlaneCommand::AlongPath => &[
                ExtentChoice::Proportional,
                ExtentChoice::Absolute,
                ExtentChoice::ToObject,
            ],
            PlaneCommand::Angle
            | PlaneCommand::Mid
            | PlaneCommand::ThreePoints
            | PlaneCommand::Tangent
            | PlaneCommand::TwoEdges => &[],
        }
    }

    /// Bezeichnung eines Auswahlfelds (`i` ab 0); hinter den Feldern der Methode das Objekt
    /// von „Auf Objekt“.
    fn slot_label(self, i: usize) -> String {
        if i >= self.slots().len() {
            return tr!("plane-slot-object");
        }
        match (self, i) {
            (PlaneCommand::Offset, _) => tr!("plane-slot-plane"),
            (PlaneCommand::Angle, _) => tr!("plane-slot-line"),
            (PlaneCommand::Mid, 0) => tr!("plane-slot-first-plane"),
            (PlaneCommand::Mid, _) => tr!("plane-slot-second-plane"),
            (PlaneCommand::ThreePoints, n) => tr!("plane-slot-point-n", n = n + 1),
            (PlaneCommand::Tangent, 0) => tr!("plane-slot-face"),
            (PlaneCommand::Tangent, _) => tr!("plane-slot-reference"),
            (PlaneCommand::Perpendicular, _) => tr!("plane-slot-face"),
            (PlaneCommand::TwoEdges, 0) => tr!("plane-slot-first-edge"),
            (PlaneCommand::TwoEdges, _) => tr!("plane-slot-second-edge"),
            (PlaneCommand::AlongPath, _) => tr!("plane-slot-path"),
        }
    }
}

/// Eintrag der Auswahlliste „Ausdehnung“ (Fusion „Größe“, Spec 5.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtentChoice {
    /// „Abstand“: Lage über das Zahlenfeld.
    Distance,
    /// „Proportional“ (Entlang Pfad): Anteil der Pfadlänge, 0 bis 1.
    Proportional,
    /// „Absolut“ (Entlang Pfad): Länge ab dem Pfadanfang.
    Absolute,
    /// „Auf Objekt“: durch einen Eckpunkt, Skizzenpunkt oder den Ursprung.
    ToObject,
}

impl ExtentChoice {
    /// Name in der Auswahlliste.
    pub fn label(self) -> String {
        match self {
            ExtentChoice::Distance => tr!("construct-extent-distance"),
            ExtentChoice::Proportional => tr!("construct-extent-proportional"),
            ExtentChoice::Absolute => tr!("construct-extent-absolute"),
            ExtentChoice::ToObject => tr!("construct-extent-to-object"),
        }
    }
}

/// Was ein Auswahlfeld nimmt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    /// Ebene, ebene Fläche oder Grundebene.
    Base,
    /// Gerade Kante oder Ursprungsachse.
    Axis,
    /// Eckpunkt eines Körpers oder der Ursprung.
    Point,
    /// Zylinder-, Kegel- oder Kugelfläche.
    Face,
    /// Zylinder-, Kegel- oder Torusfläche (Achse durch die Drehachse; keine Kugel).
    Revolved,
    /// Fläche und der angeklickte Punkt auf ihr (Achse lotrecht an Punkt).
    FacePoint,
    /// Gerade Körperkante, Kreiskante oder Skizzenlinie, -kreis und -bogen.
    Edge,
    /// Gerade Körperkante, Skizzenlinie oder Achse (Ebene durch zwei Kanten).
    Line,
    /// Pfad: Körperkante, Skizzenkurve oder Achse, mit Tangentenkette (Ebene entlang Pfad).
    Path,
    /// Objekt von „Auf Objekt“: Eckpunkt, Skizzenpunkt oder Ursprung.
    ReferencePoint,
    /// Ebene, ebene Fläche oder Zylinder- bzw. Kegelfläche (Lotrechte Ebene).
    PerpFace,
    /// Mittelpunkt-Objekt (Punkt in der Mitte, TP 7 E2): Kreis-, Bogen- oder Ellipsenkante,
    /// Skizzenkreis, -bogen oder -ellipse, Kugel- oder Torusfläche.
    CenterObject,
    /// Richtung (Achsausrichtung eines Benutzerkoordinatensystems, TP 7 E3): gerade Kante,
    /// Skizzenlinie, Achse, Ebene, ebene Fläche (Normale) oder Zylinder-, Kegel- bzw. Torusfläche
    /// (Achse). Achsen und Ebenen auch die eingeblendeten Kinder eines BKS.
    Direction,
}

impl SlotKind {
    /// Was ein Klick in der 3D-Ansicht für dieses Feld treffen kann.
    pub fn filter(self) -> PickFilter {
        match self {
            SlotKind::Base | SlotKind::PerpFace => PickFilter::BASES,
            // Achse: nur Skizzenkurven, Punkt: nur Skizzenpunkte fertiger Skizzen (Skizzen 12);
            // so trifft ein Klick nahe dem Linienende die Linie.
            SlotKind::Axis | SlotKind::Line | SlotKind::Path => PickFilter {
                sketch_curves: true,
                axes: true,
                points: false,
                ..PickFilter::EDGES
            },
            SlotKind::Face | SlotKind::Revolved | SlotKind::FacePoint => PickFilter::FACES,
            // Kante der Achse: Körperkanten und Skizzenkurven, keine Konstruktionsachsen.
            SlotKind::Edge => PickFilter {
                sketch_curves: true,
                axes: false,
                points: false,
                ..PickFilter::EDGES
            },
            // Punkt: Ecken, Skizzenpunkte und Konstruktionspunkte (TP 7 E2).
            SlotKind::Point | SlotKind::ReferencePoint => PickFilter {
                sketch_points: true,
                points: true,
                ..PickFilter::VERTICES
            },
            // Mittelpunkt-Objekt: Kanten und Skizzenkurven (Kreise) sowie Flächen (Kugel, Torus).
            SlotKind::CenterObject => PickFilter {
                sketch_curves: true,
                faces: true,
                axes: false,
                points: false,
                ..PickFilter::EDGES
            },
            SlotKind::Direction => PickFilter {
                edges: true,
                sketch_curves: true,
                axes: true,
                ..PickFilter::BASES
            },
        }
    }

    /// Hinweis im leeren Feld.
    pub(crate) fn prompt(self) -> String {
        match self {
            SlotKind::Revolved => tr!("axis-pick-revolved"),
            SlotKind::FacePoint => tr!("axis-pick-face-point"),
            SlotKind::Edge => tr!("axis-pick-edge"),
            SlotKind::Base => tr!("plane-pick-base"),
            SlotKind::Axis => tr!("plane-pick-axis"),
            SlotKind::Point => tr!("plane-pick-point"),
            SlotKind::Face => tr!("plane-pick-face"),
            SlotKind::Line => tr!("plane-pick-line"),
            SlotKind::Path => tr!("plane-pick-path"),
            SlotKind::ReferencePoint => tr!("plane-pick-reference-point"),
            SlotKind::PerpFace => tr!("plane-pick-perp-face"),
            SlotKind::CenterObject => tr!("point-pick-center"),
            SlotKind::Direction => tr!("ucs-pick-direction"),
        }
    }
}

/// Inhalt eines Auswahlfelds.
#[derive(Clone, Debug, PartialEq)]
pub enum SlotValue {
    Base(PlaneBase),
    Axis(AxisRef),
    Point(PointRef),
    Face(FaceRef),
    /// Fläche mit dem angeklickten Punkt (Weltkoordinaten, mm).
    FacePoint(FaceRef, DVec3),
    /// Kante einer Achse: Körperkante oder Kurve einer Skizze.
    Edge(AxisEdgeRef),
    /// Pfad der Ebene entlang Pfad (Kette aus Kanten oder eine Achse).
    Path(PathRef),
}

/// Ein Klick, den das aktive Auswahlfeld bekommt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaneClick {
    /// In der 3D-Ansicht (oder eine Ebene im Browser).
    View(Pick),
    /// Eine Grundebene im Ordner „Ursprung“.
    Standard(StandardPlane),
}

/// Zustand eines offenen Ebenen-Fensters, den Ansicht und Browser sehen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanePick {
    /// Was ein Klick in der Ansicht für das aktive Feld treffen kann.
    pub filter: PickFilter,
    /// Der letzte Klick, den das Fenster noch nicht abgeholt hat.
    pub clicked: Option<PlaneClick>,
    /// Weltpunkt des Klicks `clicked`, wenn er eine Fläche traf (Strahl und Abstand des
    /// Treffers); sonst `None`. „Achse lotrecht an Punkt“ speichert ihn.
    pub hit: Option<DVec3>,
    /// Ein Klick in der Ansicht hat nichts Wählbares getroffen (ins Leere), noch nicht abgeholt:
    /// Fenster nehmen damit eine stehende Meldung zur letzten Wahl zurück.
    pub missed: bool,
    /// Vorschau der Ebene (in der Hervorhebungsfarbe gezeichnet).
    pub preview: Option<PlaneRect>,
    /// Vorschau der Achse als Strecke (Anzeigestrecke, in der Hervorhebungsfarbe gezeichnet).
    pub axis_preview: Option<(DVec3, DVec3)>,
    /// Ziehgriff für Abstand oder Winkel an der Vorschau ([`crate::plane_grip`]).
    pub grip: Option<PlaneGrip>,
    /// Zweiter Griff, der gleichzeitig steht (Querschnittanalyse: Abstand und Winkel).
    pub second: Option<PlaneGrip>,
    /// Vorschau eines Konstruktionspunkts (in der Hervorhebungsfarbe gezeichnet, TP 7 E2).
    pub point_preview: Option<DVec3>,
}

/// Die bearbeitete Ebene.
#[derive(Clone, Debug)]
struct Editing {
    id: FeatureId,
    name: String,
    /// Stand des Features beim Öffnen ([`planora_feature::Feature::version`]).
    version: u64,
}

/// Offenes Fenster einer Konstruktionsebene.
#[derive(Clone, Debug)]
pub struct PlaneDialog {
    command: PlaneCommand,
    editing: Option<Editing>,
    /// Auswahlfelder, Ausdehnung (Fusion „Größe“, bei „Auf Objekt“ mit dem Objekt hinter den
    /// Feldern der Methode), Tangentenkette und Zahlenfeld; gemeinsam mit dem Punkt.
    f: MethodFields,
    error: Option<Msg>,
    /// Zusätzlicher Versatz der Ebene in mm (TP 7, Feld „Versatz“): gespeicherter Wert, aus dem
    /// `offset_text` vorbelegt wurde.
    offset: f64,
    /// Formel des Versatzes (`FieldKey::Versatz`), aus der `offset_text` vorbelegt wurde.
    offset_formula: Option<String>,
    /// Text des Felds „Versatz“ (Zahl oder Formel, in der Anzeigeeinheit).
    offset_text: String,
    /// Anzeigegröße Standard/Erweitert.
    size: PlaneSize,
    /// Ebenenrichtung U/V der lotrechten Ebene.
    direction: UvDirection,
    /// Ergebnis der letzten Vorschau ([`PlaneDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<(), Msg>>,
}

/// Name eines Features für die Anzeige im Feld.
pub(crate) fn feature_name(state: &AppState, id: FeatureId) -> String {
    // Auch Kopien von Ebenen, Achsen und Punkten (TP 12).
    match state.document.object_name(id) {
        "" => tr!("state-feature-n", n = id.owner().0),
        name => name.to_string(),
    }
}

pub(crate) fn standard_label(p: StandardPlane) -> String {
    match p {
        StandardPlane::XY => tr!("tree-plane-xy"),
        StandardPlane::XZ => tr!("tree-plane-xz"),
        StandardPlane::YZ => tr!("tree-plane-yz"),
    }
}

pub(crate) fn axis_label(a: StdAxis) -> String {
    match a {
        StdAxis::X => tr!("plane-axis-x"),
        StdAxis::Y => tr!("plane-axis-y"),
        StdAxis::Z => tr!("plane-axis-z"),
    }
}

/// Text eines gefüllten Felds („XY-Ebene“, „Fläche von Quader 1“, „Ebene 2“ …).
pub fn describe(state: &AppState, v: &SlotValue) -> String {
    match v {
        SlotValue::Base(PlaneBase::Standard(p)) => standard_label(*p),
        SlotValue::Base(PlaneBase::Plane(id)) => feature_name(state, *id),
        SlotValue::Base(PlaneBase::Face(r)) | SlotValue::Face(r) => tr!(
            "plane-value-face",
            name = feature_name(state, FeatureId(r.origin))
        ),
        SlotValue::Axis(AxisRef::Standard(a)) => axis_label(*a),
        SlotValue::Axis(AxisRef::Edge(e)) => tr!(
            "plane-value-edge",
            name = feature_name(state, FeatureId(e.a.origin))
        ),
        SlotValue::Axis(AxisRef::SketchLine { sketch, .. }) => tr!(
            "plane-value-sketch-line",
            name = feature_name(state, *sketch)
        ),
        // Konstruktionsachse: der Name des Features.
        SlotValue::Axis(AxisRef::Construction(id)) => feature_name(state, *id),
        SlotValue::FacePoint(r, _) => tr!(
            "axis-value-face-point",
            name = feature_name(state, FeatureId(r.origin))
        ),
        SlotValue::Edge(AxisEdgeRef::Body(e)) => tr!(
            "plane-value-edge",
            name = feature_name(state, FeatureId(e.a.origin))
        ),
        SlotValue::Edge(AxisEdgeRef::Sketch { sketch, .. }) => tr!(
            "axis-value-sketch-curve",
            name = feature_name(state, *sketch)
        ),
        SlotValue::Point(PointRef::Origin) => tr!("plane-value-origin"),
        SlotValue::Point(PointRef::EdgeEnd { edge, .. }) => tr!(
            "plane-value-vertex",
            name = feature_name(state, FeatureId(edge.a.origin))
        ),
        SlotValue::Point(PointRef::SketchPoint { sketch, .. }) => tr!(
            "plane-value-sketch-point",
            name = feature_name(state, *sketch)
        ),
        // Konstruktionspunkt: der Name des Features (wie bei der Konstruktionsachse).
        SlotValue::Point(PointRef::Construction(id)) => feature_name(state, *id),
        // Kind eines BKS: Name des BKS und des Kinds.
        SlotValue::Base(PlaneBase::Ucs(id, p)) => part_label(state, *id, UcsPart::Plane(*p)),
        SlotValue::Axis(AxisRef::Ucs(id, a)) => part_label(state, *id, UcsPart::Axis(*a)),
        SlotValue::Point(PointRef::Ucs(id)) => part_label(state, *id, UcsPart::Origin),
        SlotValue::Path(PathRef::Axis(a)) => describe(state, &SlotValue::Axis(a.clone())),
        SlotValue::Path(PathRef::Edges(edges)) => match edges.as_slice() {
            [one] => describe(state, &SlotValue::Edge(one.clone())),
            _ => tr!("plane-value-chain", n = edges.len()),
        },
    }
}

/// Was eine Definition in den Feldern des Fensters zeigt.
struct DefFields {
    /// Auswahlfelder, bei „Auf Objekt“ mit dem Objekt am Ende.
    slots: Vec<SlotValue>,
    /// Abstand, Winkel oder Wert entlang Pfad (sonst 0).
    value: f64,
    extent: Option<ExtentChoice>,
    direction: UvDirection,
    tangent_chain: bool,
}

/// Die Felder einer Definition (Fenster „Bearbeiten“, Eigenschaften).
fn fields_of(def: &PlaneDef) -> DefFields {
    // „Auf Objekt“: das Objekt als letztes Feld.
    let to_object = |main: Vec<SlotValue>, to: &Option<PointRef>| match to {
        Some(p) => {
            let mut v = main;
            v.push(SlotValue::Point(p.clone()));
            (v, Some(ExtentChoice::ToObject))
        }
        None => (main, Some(ExtentChoice::Distance)),
    };
    let plain = |slots: Vec<SlotValue>, value: f64| DefFields {
        slots,
        value,
        extent: None,
        direction: UvDirection::U,
        tangent_chain: true,
    };
    match def {
        PlaneDef::Offset { base, distance, to } => {
            let (slots, extent) = to_object(vec![SlotValue::Base(base.clone())], to);
            DefFields {
                extent,
                ..plain(slots, *distance)
            }
        }
        PlaneDef::Angle { axis, angle } => plain(vec![SlotValue::Axis(axis.clone())], *angle),
        PlaneDef::Mid { a, b } => plain(
            vec![SlotValue::Base(a.clone()), SlotValue::Base(b.clone())],
            0.0,
        ),
        PlaneDef::ThreePoints(p) => plain(p.iter().cloned().map(SlotValue::Point).collect(), 0.0),
        PlaneDef::Tangent { face, base, angle } => plain(
            vec![SlotValue::Face(face.clone()), SlotValue::Base(base.clone())],
            *angle,
        ),
        PlaneDef::Perpendicular {
            base,
            direction,
            distance,
            reference,
        } => {
            let main = match base {
                PerpBase::Flat(b) => SlotValue::Base(b.clone()),
                PerpBase::Curved(f) => SlotValue::Face(f.clone()),
            };
            let (slots, extent) = to_object(vec![main], reference);
            DefFields {
                extent,
                direction: *direction,
                ..plain(slots, *distance)
            }
        }
        PlaneDef::TwoEdges { a, b } => plain(
            vec![SlotValue::Axis(a.clone()), SlotValue::Axis(b.clone())],
            0.0,
        ),
        PlaneDef::AlongPath {
            path,
            extent,
            value,
            tangent_chain,
        } => {
            let mut slots = vec![SlotValue::Path(path.clone())];
            let extent = match extent {
                PathExtent::Proportional => ExtentChoice::Proportional,
                PathExtent::Absolute => ExtentChoice::Absolute,
                PathExtent::ToObject(p) => {
                    slots.push(SlotValue::Point(p.clone()));
                    ExtentChoice::ToObject
                }
            };
            DefFields {
                extent: Some(extent),
                tangent_chain: *tangent_chain,
                ..plain(slots, *value)
            }
        }
    }
}

/// Zeilen des Eigenschaftenfensters einer Konstruktionsebene: Befehl, die Bezüge mit den
/// Bezeichnungen des Fensters, Ausdehnung und Abstand, Winkel bzw. Wert entlang Pfad.
pub fn property_rows(state: &AppState, def: &PlaneDef) -> Vec<(String, String)> {
    let d = PlaneDialog::with_def(def, &Default::default());
    let mut rows = vec![(tr!("props-plane-command"), d.command.label())];
    for (i, v) in d.f.slots.iter().enumerate() {
        if let Some(v) = v {
            rows.push((d.command.slot_label(i), describe(state, v)));
        }
    }
    if let Some(e) = d.f.extent {
        rows.push((tr!("construct-extent"), e.label()));
    }
    if let (Some(label), Some((_, unit))) = (d.number_label(), d.number_field()) {
        rows.push((label, crate::formula_field::unit_value(d.f.value, unit)));
    }
    rows
}

/// Die festen Körper der Ansicht (ohne Netz-Körper), wie sie die Berechnung sieht.
pub(crate) fn solids(state: &AppState) -> Vec<&Solid> {
    (0..state.bodies.len())
        .filter(|j| !state.is_mesh(*j))
        .map(|j| &*state.bodies[j].solid)
        .collect()
}

/// Bezug (Grundebene, Konstruktionsebene oder ebene Fläche) aus einem Klick, für Befehle mit
/// einem einzigen Ebenenfeld (Querschnittanalyse, 10c); sonst die Meldung, warum er nicht passt.
pub(crate) fn base_of_click(state: &AppState, click: PlaneClick) -> Result<PlaneBase, Msg> {
    match click {
        PlaneClick::Standard(p) => Ok(PlaneBase::Standard(p)),
        PlaneClick::View(Pick::Plane(id)) => Ok(PlaneBase::Plane(id)),
        PlaneClick::View(Pick::UcsPart(id, UcsPart::Plane(p))) => {
            ucs_part::check(state, id).map(|()| PlaneBase::Ucs(id, p))
        }
        PlaneClick::View(Pick::Face(f)) => {
            if state.is_mesh(f.body) {
                return Err(crate::msg!("plane-mesh"));
            }
            let solid = &state
                .bodies
                .get(f.body)
                .ok_or_else(|| crate::msg!("state-body-not-found"))?
                .solid;
            if plane_of_face(solid, f.face).is_none() {
                return Err(crate::msg!("plane-face-not-flat"));
            }
            FaceRef::from_face(solid, f.face, &state.kernel.tolerance)
                .map(PlaneBase::Face)
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        PlaneClick::View(_) => Err(crate::msg!(
            "plane-wrong-pick",
            what = SlotKind::Base.prompt()
        )),
    }
}

/// Form des Ziehgriffs zur berechneten Ebene `frame` mit der Vorschau `rect`: Pfeil entlang der
/// Normale (Ebene versetzen und Lotrechte Ebene mit Abstand, Entlang Pfad mit „Absolut“),
/// Drehpfeil um die Achse am Rand der Vorschau (Ebene an Winkel) oder Drehpfeil um die Achse
/// der berührten Fläche `turn` am Berührpunkt (Tangentialebene, wie Fusion); die übrigen Befehle
/// haben keinen (dort zieht der zweite Griff den Versatz, siehe [`PlaneDialog::sync`]).
fn grip_shape(
    def: &PlaneDef,
    frame: &Frame,
    rect: &PlaneRect,
    turn: Option<(DVec3, DVec3)>,
) -> Option<GripShape> {
    let mid = rect.frame.origin;
    match def {
        PlaneDef::Tangent { angle, .. } => {
            let (at, axis) = turn?;
            Some(GripShape::Angle {
                center: at + axis * (mid - at).dot(axis),
                axis,
                handle: mid,
                value: *angle,
            })
        }
        PlaneDef::Offset {
            distance, to: None, ..
        }
        | PlaneDef::Perpendicular {
            distance,
            reference: None,
            ..
        }
        | PlaneDef::AlongPath {
            extent: PathExtent::Absolute,
            value: distance,
            ..
        } => Some(GripShape::Distance {
            at: mid,
            dir: frame.z,
            value: *distance,
        }),
        PlaneDef::Angle { angle, .. } => {
            // Die Achse ist die x-Richtung der Ebene durch ihren Ursprung (`angle_frame`).
            let axis = frame.x;
            let center = frame.origin + axis * (mid - frame.origin).dot(axis);
            let out = mid - center;
            let arm = if out.length() > 1e-9 {
                out.normalize()
            } else {
                frame.y
            };
            let extent = arm.dot(rect.frame.x).abs() * rect.half.x
                + arm.dot(rect.frame.y).abs() * rect.half.y;
            Some(GripShape::Angle {
                center,
                axis,
                handle: mid + arm * extent,
                value: *angle,
            })
        }
        _ => None,
    }
}

/// Schlüssel der Formel des Zahlenfelds der Methode `command` bei der Ausdehnung `extent`: wie
/// bei der Methode, entlang Pfad nach der Ausdehnung (Anteil ohne Einheit, Absolut als Abstand,
/// „Auf Objekt“ ohne).
fn number_key_of(command: PlaneCommand, extent: Option<ExtentChoice>) -> Option<FieldKey> {
    match (command, extent) {
        (PlaneCommand::AlongPath, Some(ExtentChoice::Proportional)) => Some(FieldKey::Anteil),
        (PlaneCommand::AlongPath, Some(ExtentChoice::Absolute)) => Some(FieldKey::Abstand),
        (c, _) => c.number_key(),
    }
}

/// Das sichtbare Zahlenfeld der Methode `command` bei der Ausdehnung `extent` (siehe
/// [`PlaneDialog::number_field`]).
fn number_field_of(
    command: PlaneCommand,
    extent: Option<ExtentChoice>,
) -> Option<(Option<FieldKey>, ParamUnit)> {
    let key = number_key_of(command, extent);
    match (command, extent) {
        (_, Some(ExtentChoice::ToObject)) => None,
        (PlaneCommand::Offset | PlaneCommand::Perpendicular, _) => Some((key, ParamUnit::Length)),
        (PlaneCommand::Angle | PlaneCommand::Tangent, _) => Some((key, ParamUnit::Angle)),
        (PlaneCommand::AlongPath, Some(ExtentChoice::Proportional)) => {
            Some((key, ParamUnit::Number))
        }
        (PlaneCommand::AlongPath, _) => Some((key, ParamUnit::Length)),
        (PlaneCommand::Mid | PlaneCommand::ThreePoints | PlaneCommand::TwoEdges, _) => None,
    }
}

impl PlaneDialog {
    /// Neues, leeres Fenster für `command`; Abstand und Winkel beginnen bei 0 (wie Fusion).
    pub fn new(command: PlaneCommand) -> PlaneDialog {
        let mut d = PlaneDialog {
            command,
            editing: None,
            f: MethodFields::new(command.slots().len(), command.extents(), ParamUnit::Length),
            error: None,
            offset: 0.0,
            offset_formula: None,
            offset_text: stored_text(0.0, None, ParamUnit::Length, &Default::default()),
            size: PlaneSize::Standard,
            direction: UvDirection::U,
            previewed: None,
        };
        d.f.text_unit = d.unit();
        d.f.text = stored_text(0.0, None, d.f.text_unit, &Default::default());
        d
    }

    /// Fenster mit den Feldern der Definition `def` (ohne Formel, Versatz und Größe).
    fn with_def(def: &PlaneDef, scope: &planora_feature::ParamScope) -> PlaneDialog {
        let command = PlaneCommand::of(def);
        let f = fields_of(def);
        let mut d = PlaneDialog::new(command);
        d.f.slots = f.slots.into_iter().map(Some).collect();
        d.f.extent = f.extent;
        d.direction = f.direction;
        d.f.tangent_chain = f.tangent_chain;
        d.f.value = f.value;
        d.f.text_unit = d.unit();
        d.f.text = stored_text(f.value, None, d.f.text_unit, scope);
        d
    }

    /// Fenster „Bearbeiten“ für die Konstruktionsebene `id`, gefüllt mit ihren Werten; `None`
    /// für andere Features.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<PlaneDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::Plane(pf) = &f.kind else {
            return None;
        };
        let scope = state.document.param_scope();
        let mut d = PlaneDialog::with_def(&pf.def, &scope);
        d.editing = Some(Editing {
            id,
            name: f.name.clone(),
            version: f.version(),
        });
        d.f.formula = d
            .number_key()
            .and_then(|key| f.formulas().get(&key).cloned());
        d.f.text = stored_text(d.f.value, d.f.formula.as_deref(), d.f.text_unit, &scope);
        d.offset = pf.offset;
        d.offset_formula = f.formulas().get(&FieldKey::Versatz).cloned();
        d.offset_text = stored_text(
            pf.offset,
            d.offset_formula.as_deref(),
            ParamUnit::Length,
            &scope,
        );
        d.size = pf.size;
        // Entlang Pfad „Auf Objekt“ mit gespeicherter Verschiebung (nur aus Ständen während der
        // Entwicklung): Sie geht in den Versatz über, den einzigen Wert dieser Ausdehnung.
        if let PlaneDef::AlongPath {
            extent: PathExtent::ToObject(_),
            value,
            ..
        } = &pf.def
            && *value != 0.0
        {
            d.offset = pf.offset + value;
            d.offset_formula = None;
            d.offset_text = stored_text(d.offset, None, ParamUnit::Length, &scope);
            d.f.value = 0.0;
            d.f.formula = None;
            d.f.text = stored_text(0.0, None, d.f.text_unit, &scope);
        }
        Some(d)
    }

    /// Wechselt die Methode (Fenster „Konstruktionsgeometrie“): Auswahlfelder gleicher Art am
    /// gleichen Platz bleiben, die Zahl bleibt bei gleicher Einheit; das Übrige wird geleert.
    /// Die Ausdehnung bleibt, wenn die neue Methode sie auch hat, samt Objekt von „Auf Objekt“.
    /// Beim Bearbeiten bleibt die bearbeitete Ebene samt Versatz und Größe.
    pub fn set_command(&mut self, command: PlaneCommand) {
        if command == self.command {
            return;
        }
        self.f
            .switch(self.command.slots(), command.slots(), command.extents());
        self.command = command;
        self.restart_number();
        self.error = None;
        self.previewed = None;
    }

    /// Zeigt das Zahlenfeld jetzt eine andere Einheit als sein Text, beginnt es neu bei 0.
    fn restart_number(&mut self) {
        self.f.restart_number(self.number_field().map(|(_, u)| u));
    }

    /// Die Arten der Auswahlfelder: die der Methode, bei „Auf Objekt“ dazu das Objekt.
    pub fn kinds(&self) -> Vec<SlotKind> {
        self.f.kinds(self.command.slots())
    }

    /// Einheit des Zahlenfelds (Länge, wenn es keines gibt).
    fn unit(&self) -> ParamUnit {
        self.number_field().map_or(ParamUnit::Length, |(_, u)| u)
    }

    /// Schlüssel der Formel des Zahlenfelds: wie bei der Methode, entlang Pfad nach der
    /// Ausdehnung (Anteil ohne Einheit, Absolut als Abstand, „Auf Objekt“ ohne).
    fn number_key(&self) -> Option<FieldKey> {
        number_key_of(self.command, self.f.extent)
    }

    /// Das sichtbare Zahlenfeld: Schlüssel der Formel (falls gespeichert) und Einheit; `None`
    /// ohne Zahlenfeld, auch bei „Auf Objekt“ (die Lage gibt dann das Objekt).
    pub(crate) fn number_field(&self) -> Option<(Option<FieldKey>, ParamUnit)> {
        number_field_of(self.command, self.f.extent)
    }

    /// Die Einträge der Auswahlliste „Ausdehnung“ der Methode (leer: keine Liste).
    pub fn extents(&self) -> &'static [ExtentChoice] {
        self.command.extents()
    }

    /// Gewählte Ausdehnung (`None` bei Methoden ohne Auswahl).
    pub fn extent(&self) -> Option<ExtentChoice> {
        self.f.extent
    }

    /// Wie [`Self::set_extent`], rechnet aber beim Wechsel zwischen „Proportional“ und „Absolut“
    /// die Zahl um (Anteil mal Pfadlänge und zurück), statt bei 0 zu beginnen.
    pub fn set_extent_in(&mut self, state: &AppState, e: ExtentChoice) {
        let command = self.command;
        let kept = self
            .f
            .converted_for(state, e, |x| number_field_of(command, x).map(|(_, u)| u));
        self.set_extent(e);
        if let Some(v) = kept
            && self.f.extent == Some(e)
            && let Some((_, unit)) = self.number_field()
        {
            self.f.set_number(v, unit, &state.document.param_scope());
        }
    }

    /// Wählt die Ausdehnung `e` (nur Einträge der Methode). „Auf Objekt“ bringt ein Feld für das
    /// Objekt, das aktiv wird; die anderen nehmen es wieder weg.
    pub fn set_extent(&mut self, e: ExtentChoice) {
        if self
            .f
            .set_extent(e, self.command.extents(), self.command.slots().len())
        {
            self.restart_number();
            self.error = None;
            self.previewed = None;
        }
    }

    /// Ebenenrichtung der lotrechten Ebene.
    pub fn direction(&self) -> UvDirection {
        self.direction
    }

    pub fn set_direction(&mut self, d: UvDirection) {
        self.direction = d;
    }

    /// Häkchen „Tangentenkette“ (Ebene entlang Pfad).
    pub fn tangent_chain(&self) -> bool {
        self.f.tangent_chain
    }

    /// Setzt das Häkchen „Tangentenkette“; ein schon gewählter Pfad aus Kanten wird ab seiner
    /// ersten (angeklickten) Kante neu gebildet.
    pub fn set_tangent_chain(&mut self, state: &AppState, on: bool) {
        self.f
            .set_tangent_chain(state, on, self.command == PlaneCommand::AlongPath);
    }

    /// Gibt es bei dieser Methode das Feld „Versatz“? Alle Ebenen außer Mittelfläche und
    /// Lotrechter Ebene; entlang Pfad nur bei „Auf Objekt“ (Spec 5.3).
    pub fn offset_offered(&self) -> bool {
        self.command
            .method()
            .offset_offered(self.f.extent == Some(ExtentChoice::ToObject))
    }

    /// Text des Felds „Versatz“.
    pub fn offset_text(&self) -> &str {
        &self.offset_text
    }

    /// Setzt den Text des Felds „Versatz“ (Zahl oder Formel).
    pub fn set_offset_text(&mut self, text: &str) {
        self.offset_text = text.to_string();
    }

    /// Anzeigegröße Standard/Erweitert.
    pub fn size(&self) -> PlaneSize {
        self.size
    }

    pub fn set_size(&mut self, size: PlaneSize) {
        self.size = size;
    }

    /// Inhalte aller Auswahlfelder (leer: `None`).
    pub fn slot_values(&self) -> &[Option<SlotValue>] {
        &self.f.slots
    }

    /// Setzt die Inhalte der Auswahlfelder (Typwechsel); das erste leere wird aktiv.
    pub(crate) fn put_slots(&mut self, slots: Vec<Option<SlotValue>>) {
        debug_assert_eq!(slots.len(), self.command.slots().len());
        self.f.put_slots(slots);
    }

    /// Was beim Wechsel zum Typ „Punkt“ mitgeht (Größe, Zahl, Objekt, Tangentenkette).
    pub(crate) fn carry(&self) -> crate::construct_dialog::Carry {
        self.f.carry(
            self.number_field().map(|(_, u)| u),
            self.command.slots().len(),
        )
    }

    /// Übernimmt, was vom Typ „Punkt“ mitkommt, soweit die Methode es hat: die Größe samt
    /// Objekt und die Zahl bei gleicher Einheit.
    pub(crate) fn take_carry(&mut self, c: crate::construct_dialog::Carry) {
        let command = self.command;
        self.f
            .take_carry(c, command.extents(), command.slots().len(), |e| {
                number_field_of(command, e).map(|(_, u)| u)
            });
    }

    /// Zusätzlicher Versatz der Ebene (mm) und ihre Größe.
    pub fn offset_and_size(&self) -> (f64, PlaneSize) {
        (self.offset, self.size)
    }

    /// Der Befehl des Fensters.
    pub fn command(&self) -> PlaneCommand {
        self.command
    }

    /// Die bearbeitete Ebene (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => self.command.label(),
        }
    }

    /// Das aktive Auswahlfeld.
    pub fn active_slot(&self) -> usize {
        self.f.active
    }

    /// Macht das Feld `i` aktiv (Klick auf das Feld).
    pub fn set_active(&mut self, i: usize) {
        if i < self.f.slots.len() {
            self.f.active = i;
        }
    }

    /// Inhalt des Felds `i`.
    pub fn slot(&self, i: usize) -> Option<&SlotValue> {
        self.f.slots.get(i)?.as_ref()
    }

    /// Füllt das aktive Feld mit `v` und macht das nächste leere Feld aktiv, ohne die Regeln
    /// der Methode (für vorbereitete Inhalte; eine Wahl im Fenster geht über
    /// [`PlaneDialog::choose`]).
    pub fn fill(&mut self, v: SlotValue) {
        self.f.fill(v);
        self.error = None;
    }

    /// Text des Zahlenfelds.
    pub fn text(&self) -> &str {
        &self.f.text
    }

    /// Setzt den Text des Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, text: &str) {
        self.f.text = text.to_string();
    }

    /// Bezeichnung des Zahlenfelds („Abstand“, „Winkel“), falls es eines gibt.
    pub fn number_label(&self) -> Option<String> {
        let (key, _) = self.number_field()?;
        // Entlang Pfad: wie Fusion „Abstand“, auch als Anteil.
        let key = match key {
            Some(FieldKey::Winkel) => FieldKey::Winkel,
            _ => FieldKey::Abstand,
        };
        let placeholder = FeatureKind::Plane(PlaneFeature::new(if key == FieldKey::Winkel {
            PlaneDef::Angle {
                axis: AxisRef::Standard(StdAxis::X),
                angle: 0.0,
            }
        } else {
            PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 0.0,
                to: None,
            }
        }));
        Some(field_label(&placeholder, key))
    }

    /// Aktuelle Meldung des Fensters in der aktuellen Sprache.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// Nimmt einen Klick für das aktive Feld; ein unpassender Klick lässt das Feld, wie es ist,
    /// und hinterlässt eine Meldung. `true`, wenn das Feld gefüllt wurde.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        match self.convert(state, click) {
            Ok(v) => self.choose(state, self.f.active, v),
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Füllt das Feld `i` mit `v` nach den Regeln der Methode: der Weg jeder Wahl im Fenster
    /// (Klick in Ansicht oder Browser, Menü „Ursprung“). Passt `v` nicht, bleibt das Feld, wie
    /// es ist, und eine Meldung steht da. `true`, wenn das Feld gefüllt wurde.
    pub fn choose(&mut self, state: &AppState, i: usize, v: SlotValue) -> bool {
        if i >= self.f.slots.len() {
            return false;
        }
        self.f.active = i;
        match self.check_choice(state, i, &v) {
            Ok(()) => {
                self.fill(v);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Regeln der Methode für den Inhalt `v` des Felds `i`: Durch zwei Kanten nimmt keine
    /// Kante, die mit der anderen in keiner Ebene liegt (windschief oder deckungsgleich; Spec
    /// 5.3, „lässt sich nicht wählen“).
    fn check_choice(&self, state: &AppState, i: usize, v: &SlotValue) -> Result<(), Msg> {
        if self.command == PlaneCommand::TwoEdges
            && let SlotValue::Axis(a) = v
            && let Some(Some(SlotValue::Axis(b))) = self.f.slots.get(1 - i.min(1))
            && let Ok(false) = two_edges_coplanar(
                &state.document,
                b,
                a,
                &solids(state),
                &state.kernel.tolerance,
            )
        {
            return Err(crate::msg!("plane-edges-not-coplanar"));
        }
        Ok(())
    }

    /// Wandelt einen Klick in den Inhalt des aktiven Felds.
    fn convert(&self, state: &AppState, click: PlaneClick) -> Result<SlotValue, Msg> {
        let value = self.convert_raw(state, click)?;
        // Beim Bearbeiten: Flächen, Kanten und Ecken aus späteren Features gibt es an der Stelle
        // der Ebene im Verlauf noch nicht.
        if uses_later_geometry(state, self.editing(), &value) {
            return Err(crate::msg!("plane-later-geometry"));
        }
        Ok(value)
    }

    /// Wie [`PlaneDialog::convert`], ohne die Prüfung auf spätere Geometrie.
    fn convert_raw(&self, state: &AppState, click: PlaneClick) -> Result<SlotValue, Msg> {
        let kind = self.kinds()[self.f.active];
        if kind == SlotKind::Path {
            return self.path_of_click(state, click);
        }
        let editing = self.editing();
        convert_raw(state, kind, click, &|id| {
            if is_later(state, editing, id) {
                Err(crate::msg!("plane-later-plane"))
            } else {
                Ok(())
            }
        })
    }

    /// Pfad aus einem Klick (siehe [`path_of_click`]).
    fn path_of_click(&self, state: &AppState, click: PlaneClick) -> Result<SlotValue, Msg> {
        path_of_click(state, click, self.f.tangent_chain)
    }

    /// Definition und Formeln aus den Feldern; ein leeres Feld oder eine ungültige Zahl ergibt
    /// eine Meldung.
    pub fn definition(&self, state: &AppState) -> Result<(PlaneDef, Formulas), Msg> {
        let mut formulas = Formulas::new();
        let number = match self.number_field() {
            Some((key, unit)) => {
                let label = self.number_label().unwrap_or_default();
                let (v, formula) = self.f.number(state, key, unit, &label)?;
                if let Some((key, f)) = formula {
                    formulas.insert(key, f);
                }
                v
            }
            // Entlang Pfad „Auf Objekt“: Die Lage gibt das Objekt, verschoben wird nur über das
            // Feld „Versatz“ (Spec 5.3); ein vom Zahlenfeld übrig gebliebener Wert zählt nicht.
            None if self.command == PlaneCommand::AlongPath => 0.0,
            // Sonst ohne sichtbares Zahlenfeld („Auf Objekt“) bleibt der gespeicherte Wert samt
            // Formel (das Modell verwendet ihn dann nicht).
            None => {
                if let (Some(key), Some(f)) = (self.number_key(), &self.f.formula) {
                    formulas.insert(key, f.clone());
                }
                self.f.value
            }
        };
        if let Some(i) = self.f.slots.iter().position(Option::is_none) {
            return Err(crate::msg!(
                "plane-slot-empty",
                slot = self.command.slot_label(i)
            ));
        }
        let s: Vec<SlotValue> = self.f.slots.iter().flatten().cloned().collect();
        let base = |v: &SlotValue| match v {
            SlotValue::Base(b) => Some(b.clone()),
            _ => None,
        };
        let point = |v: &SlotValue| match v {
            SlotValue::Point(p) => Some(p.clone()),
            _ => None,
        };
        let n = self.command.slots().len();
        // Objekt von „Auf Objekt“ (hinter den Feldern der Methode).
        let reference = s.get(n).and_then(point);
        let def = match (self.command, &s[..n.min(s.len())]) {
            (PlaneCommand::Offset, [a]) => base(a).map(|base| PlaneDef::Offset {
                base,
                distance: number,
                to: reference,
            }),
            (PlaneCommand::Angle, [SlotValue::Axis(axis)]) => Some(PlaneDef::Angle {
                axis: axis.clone(),
                angle: number,
            }),
            (PlaneCommand::Mid, [a, b]) => {
                base(a).zip(base(b)).map(|(a, b)| PlaneDef::Mid { a, b })
            }
            (PlaneCommand::ThreePoints, [a, b, c]) => match (point(a), point(b), point(c)) {
                (Some(a), Some(b), Some(c)) => Some(PlaneDef::ThreePoints([a, b, c])),
                _ => None,
            },
            (PlaneCommand::Tangent, [SlotValue::Face(face), b]) => {
                base(b).map(|base| PlaneDef::Tangent {
                    face: face.clone(),
                    base,
                    angle: number,
                })
            }
            (PlaneCommand::Perpendicular, [v]) => {
                let base = match v {
                    SlotValue::Base(b) => Some(PerpBase::Flat(b.clone())),
                    SlotValue::Face(f) => Some(PerpBase::Curved(f.clone())),
                    _ => None,
                };
                base.map(|base| PlaneDef::Perpendicular {
                    base,
                    direction: self.direction,
                    distance: number,
                    reference,
                })
            }
            (PlaneCommand::TwoEdges, [SlotValue::Axis(a), SlotValue::Axis(b)]) => {
                Some(PlaneDef::TwoEdges {
                    a: a.clone(),
                    b: b.clone(),
                })
            }
            (PlaneCommand::AlongPath, [SlotValue::Path(path)]) => {
                let extent = self.f.path_extent(reference);
                extent.map(|extent| PlaneDef::AlongPath {
                    path: path.clone(),
                    extent,
                    value: number,
                    tangent_chain: self.f.tangent_chain,
                })
            }
            _ => None,
        };
        def.map(|d| (d, formulas))
            .ok_or_else(|| crate::msg!("plane-slot-empty", slot = self.command.slot_label(0)))
    }

    /// Das ganze Feature aus den Feldern: Definition samt Versatz und Größe.
    pub fn feature(&self, state: &AppState) -> Result<(PlaneFeature, Formulas), Msg> {
        let (def, mut formulas) = self.definition(state)?;
        let (offset, formula) = self.offset_value(state)?;
        if let Some(f) = formula {
            formulas.insert(FieldKey::Versatz, f);
        }
        let pf = PlaneFeature {
            def,
            offset,
            size: self.size,
        };
        Ok((pf, formulas))
    }

    /// Wert des Felds „Versatz“ in mm und seine Formel; 0 ohne Formel, wo die Methode keinen
    /// Versatz hat.
    fn offset_value(&self, state: &AppState) -> Result<(f64, Option<String>), Msg> {
        if !self.offset_offered() {
            return Ok((0.0, None));
        }
        let label = tr!("construct-offset");
        let scope = state.document.param_scope();
        let (v, formula) = resolve_kept(
            &self.offset_text,
            ParamUnit::Length,
            &scope,
            self.offset,
            self.offset_formula.as_deref(),
        )
        .map_err(|e| crate::msg!("field-error", label = label.as_str(), error = e))?;
        if v.abs() > MAX_COORD_MM {
            return Err(crate::msg!(
                "edit-too-big",
                label = label.as_str(),
                max = MsgArg::LenAs(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                unit = MsgArg::Unit
            ));
        }
        Ok((v, formula))
    }

    /// Lage der Ebene aus den Feldern, rein berechnet (das Dokument bleibt unverändert).
    pub fn preview(&self, state: &AppState) -> Result<(PlaneDef, Frame), Msg> {
        let (pf, _) = self.feature(state)?;
        let frame = compute_plane(
            &state.document,
            &pf,
            &solids(state),
            &state.kernel.tolerance,
        )
        .map_err(|e| Msg::Raw(e.to_string()))?;
        Ok((pf.def, frame))
    }

    /// „OK“: legt die Ebene an bzw. ändert sie (ein Schritt). Lässt sie sich nicht berechnen,
    /// bleibt das Dokument unverändert und die Meldung steht im Fenster.
    pub fn ok(&mut self, state: &mut AppState) -> Result<FeatureId, String> {
        let result = self.ok_msg(state);
        match &result {
            Err(e) => {
                state.message = Some(e.text());
                self.error = Some(e.clone());
            }
            // Übernommen: Der Marker der Bearbeitung kehrt zurück (Spec §4.10).
            Ok(id) => state.end_edit_of(*id),
        }
        result.map_err(|m| m.text())
    }

    fn ok_msg(&self, state: &mut AppState) -> Result<FeatureId, Msg> {
        let (pf, formulas) = self.feature(state)?;
        self.preview(state)?;
        match &self.editing {
            None => state.add_plane_feature(pf, formulas).map_err(Msg::Raw),
            Some(e) => {
                let current = state.document.feature(e.id).map(|f| f.version());
                if current != Some(e.version) {
                    return Err(crate::feature_dialog::stale_message());
                }
                state
                    .update_plane(e.id, pf, formulas)
                    .map(|()| e.id)
                    .map_err(Msg::Raw)
            }
        }
    }

    /// Beendet die Auswahl (Fenster geschlossen): Ansicht und Browser wählen wieder normal.
    pub fn finish(state: &mut AppState) {
        state.plane_pick = None;
        state.set_hover(None);
    }

    /// Holt einen Klick ab und gibt Filter und Vorschau an Ansicht und Browser; liefert die
    /// Vorschau (oder warum es keine gibt).
    pub fn sync(&mut self, state: &mut AppState) -> Result<(PlaneDef, Frame), Msg> {
        let scope = state.document.param_scope();
        if let Some(from) = self.f.follow_unit(&scope) {
            let kept = Some((self.offset, self.offset_formula.as_deref()));
            self.offset_text =
                text_from_unit(&self.offset_text, ParamUnit::Length, &scope, from, kept);
        }
        if let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.take_click(state, click);
        }
        // Ein gezogener Wert kommt als Zahl ins Feld (eine Formel weicht ihm, wie in Fusion).
        if let Some(v) = state
            .plane_pick
            .as_mut()
            .and_then(|p| p.grip.as_mut())
            .and_then(|g| g.moved.take())
        {
            self.set_dragged(state, v);
        }
        // Der zweite Griff zieht den Versatz.
        if let Some(v) = state
            .plane_pick
            .as_mut()
            .and_then(|p| p.second.as_mut())
            .and_then(|g| g.moved.take())
        {
            let v = crate::plane_grip::clean_length(v);
            self.offset = v;
            self.offset_formula = None;
            self.offset_text =
                stored_text(v, None, ParamUnit::Length, &state.document.param_scope());
            self.error = None;
        }
        let result = self.preview(state);
        let preview = result
            .as_ref()
            .ok()
            .and_then(|(def, frame)| state.plane_rect_sized(def, *frame, self.size));
        let old = state.plane_pick.and_then(|p| p.grip);
        let old_second = state.plane_pick.and_then(|p| p.second);
        let (grip, second) = match (&result, preview) {
            (Ok((def, frame)), Some(rect)) => {
                let turn = planora_feature::planes::tangent_axis(
                    def,
                    &solids(state),
                    &state.kernel.tolerance,
                );
                let main = grip_shape(def, frame, &rect, turn);
                // Versatz: ein Pfeil entlang der Normale, wo kein anderer Griff steht (sonst
                // lägen beide an derselben Stelle). Er beginnt beim Wert des Felds (auch getippt).
                let typed = self.offset_value(state).map_or(self.offset, |(v, _)| v);
                let offset =
                    (main.is_none() && self.offset_offered()).then_some(GripShape::Distance {
                        at: rect.frame.origin,
                        dir: frame.z,
                        value: typed,
                    });
                (
                    main.map(|shape| PlaneGrip::follow(old, shape)),
                    offset.map(|shape| PlaneGrip::follow(old_second, shape)),
                )
            }
            _ => (None, None),
        };
        state.plane_pick = Some(PlanePick {
            filter: self.kinds()[self.f.active].filter(),
            clicked: None,
            hit: None,
            missed: false,
            preview,
            axis_preview: None,
            grip,
            second,
            point_preview: None,
        });
        self.previewed = Some(result.as_ref().map(|_| ()).map_err(Clone::clone));
        result
    }

    /// Übernimmt den Wert `v` (Millimeter oder Grad) aus dem Ziehgriff als Zahl ins Feld.
    fn set_dragged(&mut self, state: &AppState, v: f64) {
        let Some((_, unit)) = self.number_field() else {
            return;
        };
        let scope = state.document.param_scope();
        // Längen hat der Griff schon auf den Schritt des Zooms gerastet; Winkel springen auf 0,1°,
        // statt mit allen Nachkommastellen im Feld zu stehen.
        let v = if matches!(unit, ParamUnit::Angle) {
            (v * 10.0).round() / 10.0
        } else {
            crate::plane_grip::clean_length(v)
        };
        self.f.value = v;
        self.f.formula = None;
        self.f.text = stored_text(v, None, unit, &scope);
        self.error = None;
    }

    /// Felder der Methode im Fenster „Konstruktionsgeometrie“ in der Reihenfolge der
    /// Fusion-Hilfe (Ruling R8): Auswahlfelder (mit Ebenenrichtung bzw. Tangentenkette),
    /// Ausdehnung (Fusion „Größe“) samt Objekt, Zahl, Versatz, Anzeigegröße, darunter die
    /// Meldungen. Rahmen, OK und Abbrechen zeichnet
    /// [`crate::construct_dialog::ConstructDialog::show`]. Die Vorschau kommt
    /// aus dem letzten [`PlaneDialog::sync`].
    pub fn body_ui(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
    ) -> crate::construct_dialog::BodyOut {
        let scope = state.document.param_scope();
        let mut field_error = None;
        let mut field_enter = false;
        let editing = self.editing();
        egui::Grid::new(("plane_slots", editing))
            .num_columns(2)
            .show(ui, |ui| {
                let kinds = self.kinds();
                let main = self.command.slots().len();
                for (i, kind) in kinds.iter().enumerate().take(main) {
                    self.slot_row(ui, state, i, *kind);
                }
                if self.command == PlaneCommand::Perpendicular {
                    ui.label(tr!("construct-direction"));
                    let mut d = self.direction;
                    egui::ComboBox::from_id_salt(("plane-direction", editing))
                        .selected_text(uv_label(d))
                        .show_ui(ui, |ui| {
                            for o in [UvDirection::U, UvDirection::V] {
                                ui.selectable_value(&mut d, o, uv_label(o));
                            }
                        });
                    self.direction = d;
                    ui.end_row();
                }
                if self.command == PlaneCommand::AlongPath {
                    ui.label("");
                    let mut on = self.f.tangent_chain;
                    if ui
                        .checkbox(&mut on, tr!("construct-tangent-chain"))
                        .changed()
                    {
                        self.set_tangent_chain(state, on);
                    }
                    ui.end_row();
                }
                if let Some(current) = self.f.extent {
                    ui.label(tr!("construct-extent"));
                    let mut e = current;
                    egui::ComboBox::from_id_salt(("plane-extent", editing))
                        .selected_text(e.label())
                        .show_ui(ui, |ui| {
                            for o in self.command.extents() {
                                ui.selectable_value(&mut e, *o, o.label());
                            }
                        });
                    self.set_extent_in(state, e);
                    ui.end_row();
                }
                // Objekt von „Auf Objekt“.
                // (Die Liste darüber kann es eben erst ein- oder ausgeblendet haben.)
                if let Some(kind) = self.kinds().get(main).copied() {
                    self.slot_row(ui, state, main, kind);
                }
                if let (Some(label), Some((_, unit))) = (self.number_label(), self.number_field()) {
                    ui.label(label.as_str());
                    let out = FormulaField::new(("plane-field", editing), &mut self.f.text, unit)
                        .error_below(false)
                        .label(label.as_str())
                        .show(ui, &scope);
                    field_enter |= crate::dialog::left_with_enter(ui, &out.response);
                    if let Some(e) = out.error {
                        field_error = Some(tr!("field-error", label = label.as_str(), error = e));
                    }
                    ui.end_row();
                }
                if self.offset_offered() {
                    let label = tr!("construct-offset");
                    ui.label(label.as_str());
                    let out = FormulaField::new(
                        ("plane-offset", editing),
                        &mut self.offset_text,
                        ParamUnit::Length,
                    )
                    .error_below(false)
                    .label(label.as_str())
                    .show(ui, &scope);
                    field_enter |= crate::dialog::left_with_enter(ui, &out.response);
                    if let Some(e) = out.error {
                        field_error = Some(tr!("field-error", label = label.as_str(), error = e));
                    }
                    ui.end_row();
                }
                ui.label(tr!("construct-size"));
                let mut size = self.size;
                egui::ComboBox::from_id_salt(("plane-size", editing))
                    .selected_text(size_label(size))
                    .show_ui(ui, |ui| {
                        for o in [PlaneSize::Standard, PlaneSize::Extended] {
                            ui.selectable_value(&mut size, o, size_label(o));
                        }
                    });
                self.size = size;
                ui.end_row();
            });
        if (self.number_field().is_some() || self.offset_offered())
            && let Some(hint) = names_hint(&scope)
        {
            ui.weak(hint);
        }
        let dark = ui.visuals().dark_mode;
        // Warum die Vorschau fehlt (nur wenn alle Felder gefüllt sind).
        let reason = match (&self.previewed, self.f.slots.iter().all(Option::is_some)) {
            (Some(Err(e)), true) => Some(e.text()),
            _ => None,
        };
        for e in field_error.iter().chain(&self.error()).chain(&reason) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
        let ready = matches!(self.previewed, Some(Ok(()))) && field_error.is_none();
        crate::construct_dialog::BodyOut {
            ready,
            enter: field_enter && ready,
        }
    }

    /// Eine Zeile mit dem Auswahlfeld `i` der Art `kind` (Bezeichnung, Inhalt, Wahl ohne Klick).
    fn slot_row(&mut self, ui: &mut egui::Ui, state: &AppState, i: usize, kind: SlotKind) {
        ui.label(self.command.slot_label(i));
        ui.horizontal(|ui| {
            let text = self.f.slots[i]
                .as_ref()
                .map_or_else(|| kind.prompt(), |v| describe(state, v));
            if ui.selectable_label(self.f.active == i, text).clicked() {
                self.f.active = i;
            }
            self.extra_choices(ui, state, i, kind);
        });
        ui.end_row();
    }

    /// Wahl ohne Klick in die Ansicht: Grundebenen, Ursprungsachsen, Ursprung.
    fn extra_choices(&mut self, ui: &mut egui::Ui, state: &AppState, i: usize, kind: SlotKind) {
        if let Some(v) = extra_choice(ui, kind) {
            self.choose(state, i, v);
        }
    }
}

/// Name einer Ebenenrichtung (Fusion „U“, „V“).
fn uv_label(d: UvDirection) -> String {
    match d {
        UvDirection::U => tr!("construct-direction-u"),
        UvDirection::V => tr!("construct-direction-v"),
    }
}

/// Name einer Anzeigegröße.
fn size_label(size: PlaneSize) -> String {
    match size {
        PlaneSize::Standard => tr!("construct-size-standard"),
        PlaneSize::Extended => tr!("construct-size-extended"),
    }
}

/// Der Knopf `label` mit den drei Grundebenen.
pub(crate) fn base_choice(ui: &mut egui::Ui, label: String) -> Option<SlotValue> {
    let mut chosen = None;
    ui.menu_button(label, |ui| {
        for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
            if ui.button(standard_label(p)).clicked() {
                chosen = Some(SlotValue::Base(PlaneBase::Standard(p)));
                ui.close();
            }
        }
    });
    chosen
}

/// Wahl eines Felds der Art `kind` ohne Klick in die Ansicht (Grundebene, Ursprungsachse,
/// Ursprung); gemeinsam für die Fenster der Ebenen und der Achsen.
pub(crate) fn extra_choice(ui: &mut egui::Ui, kind: SlotKind) -> Option<SlotValue> {
    let mut chosen = None;
    match kind {
        SlotKind::Base | SlotKind::PerpFace => {
            chosen = base_choice(ui, tr!("plane-origin-planes"));
        }
        SlotKind::Axis | SlotKind::Line | SlotKind::Path => {
            ui.menu_button(tr!("plane-origin-axes"), |ui| {
                for a in [StdAxis::X, StdAxis::Y, StdAxis::Z] {
                    if ui.button(axis_label(a)).clicked() {
                        let axis = AxisRef::Standard(a);
                        chosen = Some(if kind == SlotKind::Path {
                            SlotValue::Path(PathRef::Axis(axis))
                        } else {
                            SlotValue::Axis(axis)
                        });
                        ui.close();
                    }
                }
            });
        }
        SlotKind::Point | SlotKind::ReferencePoint => {
            if ui.small_button(tr!("plane-value-origin")).clicked() {
                chosen = Some(SlotValue::Point(PointRef::Origin));
            }
        }
        SlotKind::Direction => {
            let axis = extra_choice(ui, SlotKind::Axis);
            chosen = axis.or(extra_choice(ui, SlotKind::Base));
        }
        SlotKind::Face
        | SlotKind::Revolved
        | SlotKind::FacePoint
        | SlotKind::Edge
        | SlotKind::CenterObject => {}
    }
    chosen
}

/// Wandelt einen Klick in den Inhalt eines Auswahlfelds der Art `kind` (gemeinsam für die Fenster
/// der Ebenen und der Achsen). `plane_ok` prüft eine angeklickte Konstruktionsebene (beim
/// Bearbeiten darf sie nicht später im Verlauf stehen). Ein unpassender Klick ergibt die Meldung,
/// was das Feld braucht. „Fläche und Punkt“ liest den Weltpunkt aus `state.plane_pick.hit`.
pub(crate) fn convert_raw(
    state: &AppState,
    kind: SlotKind,
    click: PlaneClick,
    plane_ok: &dyn Fn(FeatureId) -> Result<(), Msg>,
) -> Result<SlotValue, Msg> {
    let tol = state.kernel.tolerance;
    let solid_of = |body: usize| -> Result<&Solid, Msg> {
        if state.is_mesh(body) {
            return Err(crate::msg!("plane-mesh"));
        }
        state
            .bodies
            .get(body)
            .map(|b| &*b.solid)
            .ok_or_else(|| crate::msg!("state-body-not-found"))
    };
    let wrong = || crate::msg!("plane-wrong-pick", what = kind.prompt());
    // Die Kurve einer Skizze in Weltkoordinaten, falls es sie gibt.
    let sketch_curve = |sketch: FeatureId, curve| {
        state
            .document
            .sketch_of(sketch)
            .and_then(|sk| sk.curve_world(curve))
            .map(|(c, ..)| c)
    };
    match (kind, click) {
        // Gerade Kante (Ebene durch zwei Kanten): wie das Achsenfeld, Körperkanten nur gerade.
        (SlotKind::Line, PlaneClick::View(Pick::Edge(e))) => {
            let solid = solid_of(e.body)?;
            let straight = solid
                .edges
                .get(e.edge)
                .is_some_and(|edge| matches!(edge.curve, Curve::Line { .. }));
            if !straight {
                return Err(wrong());
            }
            convert_raw(state, SlotKind::Axis, click, plane_ok)
        }
        (SlotKind::Line, PlaneClick::View(Pick::SketchCurve { .. } | Pick::Axis(_))) => {
            convert_raw(state, SlotKind::Axis, click, plane_ok).map_err(|_| wrong())
        }
        // Die Kinder eines BKS füllen die Felder wie Konstruktionsebene, -achse und -punkt.
        (_, PlaneClick::View(Pick::UcsPart(id, part))) => {
            use SlotKind as K;
            let value = match (kind, part) {
                (K::Base | K::PerpFace | K::Direction, UcsPart::Plane(p)) => {
                    SlotValue::Base(PlaneBase::Ucs(id, p))
                }
                (K::Axis | K::Line | K::Direction, UcsPart::Axis(a)) => {
                    SlotValue::Axis(ucs_part::axis_ref(id, a))
                }
                (K::Point | K::ReferencePoint, UcsPart::Origin) => {
                    SlotValue::Point(ucs_part::point_ref(id))
                }
                _ => return Err(wrong()),
            };
            ucs_part::check(state, id).map(|()| value)
        }
        // Richtung: Kanten, Linien und Achsen wie das Kantenfeld, Ebenen und Flächen wie das
        // Bezugsfeld, gekrümmte Flächen nur mit Drehachse.
        (SlotKind::Direction, PlaneClick::View(Pick::Face(f))) => {
            let flat = plane_of_face(solid_of(f.body)?, f.face).is_some();
            let kind = if flat {
                SlotKind::Base
            } else {
                SlotKind::Revolved
            };
            convert_raw(state, kind, click, plane_ok).map_err(|_| wrong())
        }
        (SlotKind::Direction, PlaneClick::View(Pick::Plane(_)) | PlaneClick::Standard(_)) => {
            convert_raw(state, SlotKind::Base, click, plane_ok)
        }
        (SlotKind::Direction, _) => {
            convert_raw(state, SlotKind::Line, click, plane_ok).map_err(|_| wrong())
        }
        (SlotKind::ReferencePoint, _) => {
            convert_raw(state, SlotKind::Point, click, plane_ok).map_err(|_| wrong())
        }
        // Lotrechte Ebene: eben wie ein Bezug, gekrümmt nur Zylinder und Kegel.
        (SlotKind::PerpFace, PlaneClick::View(Pick::Face(f))) => {
            let solid = solid_of(f.body)?;
            if plane_of_face(solid, f.face).is_some() {
                return convert_raw(state, SlotKind::Base, click, plane_ok);
            }
            let curved = solid
                .faces
                .get(f.face)
                .is_some_and(|face| face.surface.axis_frame().is_some());
            if !curved {
                return Err(wrong());
            }
            FaceRef::from_face(solid, f.face, &tol)
                .map(SlotValue::Face)
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        (SlotKind::PerpFace, _) => convert_raw(state, SlotKind::Base, click, plane_ok),
        (SlotKind::Base, PlaneClick::Standard(p)) => Ok(SlotValue::Base(PlaneBase::Standard(p))),
        (SlotKind::Base, PlaneClick::View(Pick::Plane(id))) => {
            plane_ok(id)?;
            Ok(SlotValue::Base(PlaneBase::Plane(id)))
        }
        (SlotKind::Base, PlaneClick::View(Pick::Face(f))) => {
            let solid = solid_of(f.body)?;
            if plane_of_face(solid, f.face).is_none() {
                return Err(crate::msg!("plane-face-not-flat"));
            }
            FaceRef::from_face(solid, f.face, &tol)
                .map(|r| SlotValue::Base(PlaneBase::Face(r)))
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        (SlotKind::Face, PlaneClick::View(Pick::Face(f))) => {
            let solid = solid_of(f.body)?;
            FaceRef::from_face(solid, f.face, &tol)
                .map(SlotValue::Face)
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        // Zylinder, Kegel und Torus haben eine Drehachse, die Kugel (hier) nicht.
        (SlotKind::Revolved, PlaneClick::View(Pick::Face(f))) => {
            let solid = solid_of(f.body)?;
            let revolved = solid.faces.get(f.face).is_some_and(|face| {
                face.surface.axis_frame().is_some() || matches!(face.surface, Surface::Torus { .. })
            });
            if !revolved {
                return Err(wrong());
            }
            FaceRef::from_face(solid, f.face, &tol)
                .map(SlotValue::Face)
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        (SlotKind::FacePoint, PlaneClick::View(Pick::Face(f))) => {
            let solid = solid_of(f.body)?;
            let at = state
                .plane_pick
                .and_then(|p| p.hit)
                .ok_or_else(|| crate::msg!("axis-pick-no-point"))?;
            FaceRef::from_face(solid, f.face, &tol)
                .map(|r| SlotValue::FacePoint(r, at))
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        (SlotKind::Axis, PlaneClick::View(Pick::Edge(e))) => {
            let solid = solid_of(e.body)?;
            EdgeRef::from_edge(solid, e.edge, &tol)
                .map(|r| SlotValue::Axis(AxisRef::Edge(r)))
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        // Gerade oder Kreis (auch Bogen): nur sie haben eine Achse, Ellipsen und Freiformen nicht.
        (SlotKind::Edge, PlaneClick::View(Pick::Edge(e))) => {
            let solid = solid_of(e.body)?;
            let usable = solid.edges.get(e.edge).is_some_and(|edge| {
                matches!(edge.curve, Curve::Line { .. } | Curve::Circle { .. })
            });
            if !usable {
                return Err(wrong());
            }
            EdgeRef::from_edge(solid, e.edge, &tol)
                .map(|r| SlotValue::Edge(AxisEdgeRef::Body(r)))
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        (SlotKind::Edge, PlaneClick::View(Pick::SketchCurve { sketch, curve })) => {
            match sketch_curve(sketch, curve) {
                Some(Curve::Line { .. } | Curve::Circle { .. }) => {
                    Ok(SlotValue::Edge(AxisEdgeRef::Sketch { sketch, curve }))
                }
                _ => Err(wrong()),
            }
        }
        (SlotKind::Point, PlaneClick::View(Pick::Vertex { body, edge, end })) => {
            let solid = solid_of(body)?;
            EdgeRef::from_edge(solid, edge, &tol)
                .map(|r| SlotValue::Point(PointRef::EdgeEnd { edge: r, end }))
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        (SlotKind::Axis, PlaneClick::View(Pick::SketchCurve { sketch, curve })) => {
            // Nur gerade Linien geben eine Achse (Bögen, Kreise, Splines nicht).
            if matches!(sketch_curve(sketch, curve), Some(Curve::Line { .. })) {
                Ok(SlotValue::Axis(AxisRef::SketchLine { sketch, curve }))
            } else {
                Err(wrong())
            }
        }
        (SlotKind::Axis, PlaneClick::View(Pick::Axis(id))) => {
            // Nur eine fehlerfreie Achse hat eine Gerade, die sich als Bezug eignet.
            if state.document.axis_line(id).is_some() {
                Ok(SlotValue::Axis(AxisRef::Construction(id)))
            } else {
                Err(crate::msg!("axis-pick-failed"))
            }
        }
        (SlotKind::Point, PlaneClick::View(Pick::SketchPoint { sketch, point })) => {
            let exists = state
                .document
                .sketch_of(sketch)
                .is_some_and(|sk| sk.point_xy(point).is_ok());
            if exists {
                Ok(SlotValue::Point(PointRef::SketchPoint { sketch, point }))
            } else {
                Err(wrong())
            }
        }
        // Konstruktionspunkt (TP 7 E2): nur ein fehlerfreier hat eine Lage, die als Bezug taugt.
        (SlotKind::Point, PlaneClick::View(Pick::Point(id))) => {
            if state.document.point_pos(id).is_some() {
                Ok(SlotValue::Point(PointRef::Construction(id)))
            } else {
                Err(crate::msg!("point-pick-failed"))
            }
        }
        // Mittelpunkt-Objekt: Kreis-, Bogen- oder Ellipsenkante.
        (SlotKind::CenterObject, PlaneClick::View(Pick::Edge(e))) => {
            let solid = solid_of(e.body)?;
            let round = solid.edges.get(e.edge).is_some_and(|edge| {
                matches!(edge.curve, Curve::Circle { .. } | Curve::Ellipse { .. })
            });
            if !round {
                return Err(wrong());
            }
            EdgeRef::from_edge(solid, e.edge, &tol)
                .map(|r| SlotValue::Edge(AxisEdgeRef::Body(r)))
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        // … Skizzenkreis, -bogen oder -ellipse.
        (SlotKind::CenterObject, PlaneClick::View(Pick::SketchCurve { sketch, curve })) => {
            match sketch_curve(sketch, curve) {
                Some(Curve::Circle { .. } | Curve::Ellipse { .. }) => {
                    Ok(SlotValue::Edge(AxisEdgeRef::Sketch { sketch, curve }))
                }
                _ => Err(wrong()),
            }
        }
        // … Kugel- oder Torusfläche.
        (SlotKind::CenterObject, PlaneClick::View(Pick::Face(f))) => {
            let solid = solid_of(f.body)?;
            let round = solid.faces.get(f.face).is_some_and(|face| {
                matches!(face.surface, Surface::Sphere { .. } | Surface::Torus { .. })
            });
            if !round {
                return Err(wrong());
            }
            FaceRef::from_face(solid, f.face, &tol)
                .map(SlotValue::Face)
                .map_err(|e| Msg::Raw(e.to_string()))
        }
        _ => Err(wrong()),
    }
}

/// Verweist der Feldinhalt beim Bearbeiten des Features `editing` auf Geometrie eines Features,
/// das nicht davor liegt? Ohne Bearbeitung (`None`) nie.
pub(crate) fn uses_later_geometry(
    state: &AppState,
    editing: Option<FeatureId>,
    v: &SlotValue,
) -> bool {
    let Some(editing) = editing else {
        return false;
    };
    let doc = &state.document;
    let Some(own) = doc.index_of(editing) else {
        return false;
    };
    // Pfad: jede seiner Kanten bzw. die Achse.
    match v {
        SlotValue::Path(PathRef::Edges(edges)) => {
            return edges
                .iter()
                .any(|e| uses_later_geometry(state, Some(editing), &SlotValue::Edge(e.clone())));
        }
        SlotValue::Path(PathRef::Axis(a)) => {
            return uses_later_geometry(state, Some(editing), &SlotValue::Axis(a.clone()));
        }
        _ => {}
    }
    // Skizzen sind Features mit eigener Kennung; spätere gibt es an der Stelle noch nicht.
    let sketch = match v {
        SlotValue::Axis(AxisRef::SketchLine { sketch, .. })
        | SlotValue::Edge(AxisEdgeRef::Sketch { sketch, .. })
        | SlotValue::Point(PointRef::SketchPoint { sketch, .. }) => Some(*sketch),
        _ => None,
    };
    if let Some(sk) = sketch {
        return doc.index_of(sk).is_none_or(|i| i >= own);
    }
    let origins: Vec<u64> = match v {
        SlotValue::Base(PlaneBase::Face(r)) | SlotValue::Face(r) | SlotValue::FacePoint(r, _) => {
            vec![r.origin]
        }
        // Konstruktionsachse, -punkt und BKS sind eigene Features im Verlauf.
        SlotValue::Axis(AxisRef::Construction(id) | AxisRef::Ucs(id, _))
        | SlotValue::Point(PointRef::Construction(id) | PointRef::Ucs(id))
        | SlotValue::Base(PlaneBase::Ucs(id, _)) => vec![id.0],
        SlotValue::Axis(AxisRef::Edge(r))
        | SlotValue::Edge(AxisEdgeRef::Body(r))
        | SlotValue::Point(PointRef::EdgeEnd { edge: r, .. }) => {
            vec![r.a.origin, r.b.origin]
        }
        _ => Vec::new(),
    };
    origins
        .into_iter()
        .any(|o| doc.index_of(FeatureId(o).owner()).is_none_or(|i| i >= own))
}

/// Liegt das Feature `id` beim Bearbeiten von `editing` nicht davor (es selbst oder ein
/// späteres)? Eine Ebene kann nur auf früheren aufbauen. Ohne Bearbeitung nie.
pub(crate) fn is_later(state: &AppState, editing: Option<FeatureId>, id: FeatureId) -> bool {
    let Some(editing) = editing else {
        return false;
    };
    let doc = &state.document;
    // Eine Kopie steht an der Stelle ihres Musters.
    match (doc.index_of(id.owner()), doc.index_of(editing)) {
        (Some(a), Some(b)) => a >= b,
        _ => true,
    }
}

/// Pfad aus einem Klick: Körperkante oder Skizzenkurve (mit Tangentenkette, wenn
/// `tangent_chain`), eine Konstruktionsachse oder die Achse eines BKS. Gemeinsam für Ebene und Punkt entlang Pfad.
pub(crate) fn path_of_click(
    state: &AppState,
    click: PlaneClick,
    tangent_chain: bool,
) -> Result<SlotValue, Msg> {
    let wrong = || crate::msg!("plane-wrong-pick", what = SlotKind::Path.prompt());
    match click {
        PlaneClick::View(Pick::Edge(e)) => {
            if state.is_mesh(e.body) {
                return Err(crate::msg!("plane-mesh"));
            }
            let solid = &state
                .bodies
                .get(e.body)
                .ok_or_else(|| crate::msg!("state-body-not-found"))?
                .solid;
            let r = EdgeRef::from_edge(solid, e.edge, &state.kernel.tolerance)
                .map_err(|e| Msg::Raw(e.to_string()))?;
            build_path(state, AxisEdgeRef::Body(r), tangent_chain)
        }
        PlaneClick::View(Pick::SketchCurve { sketch, curve }) => {
            let exists = state
                .document
                .sketch_of(sketch)
                .is_some_and(|sk| sk.curve_world(curve).is_some());
            if !exists {
                return Err(wrong());
            }
            build_path(state, AxisEdgeRef::Sketch { sketch, curve }, tangent_chain)
        }
        PlaneClick::View(Pick::Axis(id)) => {
            if state.document.axis_line(id).is_some() {
                Ok(SlotValue::Path(PathRef::Axis(AxisRef::Construction(id))))
            } else {
                Err(crate::msg!("axis-pick-failed"))
            }
        }
        PlaneClick::View(Pick::UcsPart(id, UcsPart::Axis(a))) => ucs_part::check(state, id)
            .map(|()| SlotValue::Path(PathRef::Axis(ucs_part::axis_ref(id, a)))),
        _ => Err(wrong()),
    }
}

/// Pfad ab der angeklickten Kante `first` (sie bleibt vorn und gibt die Laufrichtung vor);
/// mit Häkchen „Tangentenkette“ samt allen tangential anschließenden Kanten. Gemeinsam für
/// Ebene und Punkt entlang Pfad.
pub(crate) fn build_path(
    state: &AppState,
    first: AxisEdgeRef,
    tangent_chain: bool,
) -> Result<SlotValue, Msg> {
    let raw = |e: planora_feature::FeatureError| Msg::Raw(e.to_string());
    if !tangent_chain {
        return Ok(SlotValue::Path(PathRef::Edges(vec![first])));
    }
    let tol = state.kernel.tolerance;
    let edges = match &first {
        AxisEdgeRef::Body(r) => {
            let all = solids(state);
            let found = planora_feature::refs::resolve_edge(&all, r, &tol).map_err(raw)?;
            let solid = all[found.body];
            let mut edges = vec![first.clone()];
            for id in planora_kernel::blend::chain::tangent_chain(solid, found.edge) {
                if id != found.edge {
                    let e =
                        EdgeRef::from_edge(solid, id, &tol).map_err(|e| Msg::Raw(e.to_string()))?;
                    edges.push(AxisEdgeRef::Body(e));
                }
            }
            edges
        }
        AxisEdgeRef::Sketch { sketch, curve } => {
            let sk = state
                .document
                .sketch_of(*sketch)
                .ok_or_else(|| crate::msg!("plane-wrong-pick", what = SlotKind::Path.prompt()))?;
            planora_feature::sketch_tangent_chain(sk, *curve)
                .into_iter()
                .map(|curve| AxisEdgeRef::Sketch {
                    sketch: *sketch,
                    curve,
                })
                .collect()
        }
    };
    Ok(SlotValue::Path(PathRef::Edges(edges)))
}
