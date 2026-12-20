//! Felder der Konstruktionsebenen (Skizzen 6, Menü „Konstruieren“): Versatzebene, Ebene unter
//! Winkel, Mittelebene, Ebene durch drei Punkte und Tangentialebene wie in Autodesk Fusion. Seit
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
use crate::formula_field::{FormulaField, names_hint, resolve_kept, stored_text};
use crate::keymap::Action;
use crate::msg::{Msg, MsgArg};
use crate::plane_grip::{GripShape, PlaneGrip};
use crate::state::{AppState, MAX_COORD_MM, PickFilter};
use planora_feature::planes::{
    AxisRef, PlaneBase, PlaneDef, PlaneFeature, PlaneSize, PointRef, StdAxis, compute_plane,
};
use planora_feature::{
    AxisEdgeRef, EdgeRef, FaceRef, FeatureId, FeatureKind, FieldKey, Formulas, ParamUnit,
    StandardPlane, field_label,
};
use planora_i18n::tr;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame};
use planora_render::{Pick, PlaneRect};
use planora_sketch::plane_of_face;

/// Die fünf Befehle des Menüs „Konstruieren“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneCommand {
    Offset,
    Angle,
    Mid,
    ThreePoints,
    Tangent,
}

impl PlaneCommand {
    /// Reihenfolge im Menü (wie Fusion).
    pub const ALL: [PlaneCommand; 5] = [
        PlaneCommand::Offset,
        PlaneCommand::Angle,
        PlaneCommand::Tangent,
        PlaneCommand::Mid,
        PlaneCommand::ThreePoints,
    ];

    /// Name des Befehls (Menü, Fenstertitel).
    pub fn label(self) -> String {
        match self {
            PlaneCommand::Offset => tr!("plane-cmd-offset"),
            PlaneCommand::Angle => tr!("plane-cmd-angle"),
            PlaneCommand::Mid => tr!("plane-cmd-mid"),
            PlaneCommand::ThreePoints => tr!("plane-cmd-three-points"),
            PlaneCommand::Tangent => tr!("plane-cmd-tangent"),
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
            // TODO(TP7 Task 6): eigene Befehle. Die Oberfläche legt diese Ebenen noch nicht an.
            PlaneDef::Perpendicular { .. }
            | PlaneDef::TwoEdges { .. }
            | PlaneDef::AlongPath { .. } => PlaneCommand::Offset,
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
        }
    }

    /// Das Zahlenfeld (Abstand in mm oder Winkel in Grad), falls es eines gibt.
    fn number(self) -> Option<(FieldKey, ParamUnit)> {
        match self {
            PlaneCommand::Offset => Some((FieldKey::Abstand, ParamUnit::Length)),
            PlaneCommand::Angle | PlaneCommand::Tangent => {
                Some((FieldKey::Winkel, ParamUnit::Angle))
            }
            PlaneCommand::Mid | PlaneCommand::ThreePoints => None,
        }
    }

    /// Bezeichnung eines Auswahlfelds (`i` ab 0).
    fn slot_label(self, i: usize) -> String {
        match (self, i) {
            (PlaneCommand::Offset, _) => tr!("plane-slot-plane"),
            (PlaneCommand::Angle, _) => tr!("plane-slot-line"),
            (PlaneCommand::Mid, 0) => tr!("plane-slot-first-plane"),
            (PlaneCommand::Mid, _) => tr!("plane-slot-second-plane"),
            (PlaneCommand::ThreePoints, n) => tr!("plane-slot-point-n", n = n + 1),
            (PlaneCommand::Tangent, 0) => tr!("plane-slot-face"),
            (PlaneCommand::Tangent, _) => tr!("plane-slot-reference"),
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
}

impl SlotKind {
    /// Was ein Klick in der 3D-Ansicht für dieses Feld treffen kann.
    pub fn filter(self) -> PickFilter {
        match self {
            SlotKind::Base => PickFilter::BASES,
            // Achse: nur Skizzenkurven, Punkt: nur Skizzenpunkte fertiger Skizzen (Skizzen 12); so trifft
            // ein Klick nahe dem Linienende die Linie.
            SlotKind::Axis => PickFilter {
                sketch_curves: true,
                axes: true,
                ..PickFilter::EDGES
            },
            SlotKind::Face | SlotKind::Revolved | SlotKind::FacePoint => PickFilter::FACES,
            // Kante der Achse: Körperkanten und Skizzenkurven, keine Konstruktionsachsen.
            SlotKind::Edge => PickFilter {
                sketch_curves: true,
                axes: false,
                ..PickFilter::EDGES
            },
            SlotKind::Point => PickFilter {
                sketch_points: true,
                ..PickFilter::VERTICES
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
    slots: Vec<Option<SlotValue>>,
    /// Feld, das den nächsten Klick bekommt.
    active: usize,
    /// Text des Zahlenfelds (Zahl oder Formel, in der Anzeigeeinheit).
    text: String,
    /// Gespeicherter Wert und Formel, aus denen der Text vorbelegt wurde: Bleibt der Text
    /// unverändert, bleiben sie es auch.
    value: f64,
    formula: Option<String>,
    error: Option<Msg>,
    /// Zusätzlicher Versatz und Größe der Ebene (TP 7): beim Bearbeiten aus dem Feature
    /// übernommen, damit „OK“ sie nicht verliert. Die Felder dafür kommen mit Task 6/7.
    offset: f64,
    size: PlaneSize,
    /// „Bis Objekt“ der Versatzebene (beim Bearbeiten übernommen, solange die Methode bleibt).
    to: Option<PointRef>,
    /// Ergebnis der letzten Vorschau ([`PlaneDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<(), Msg>>,
}

/// Name eines Features für die Anzeige im Feld.
fn feature_name(state: &AppState, id: FeatureId) -> String {
    state
        .document
        .feature(id)
        .map_or_else(|| tr!("state-feature-n", n = id.0), |f| f.name.clone())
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
    }
}

/// Inhalte der Auswahlfelder und Abstand bzw. Winkel (sonst 0) einer Definition.
fn slots_of(def: &PlaneDef) -> (Vec<SlotValue>, f64) {
    match def {
        PlaneDef::Offset { base, distance, .. } => (vec![SlotValue::Base(base.clone())], *distance),
        PlaneDef::Angle { axis, angle } => (vec![SlotValue::Axis(axis.clone())], *angle),
        PlaneDef::Mid { a, b } => (
            vec![SlotValue::Base(a.clone()), SlotValue::Base(b.clone())],
            0.0,
        ),
        PlaneDef::ThreePoints(p) => (p.iter().cloned().map(SlotValue::Point).collect(), 0.0),
        PlaneDef::Tangent { face, base, angle } => (
            vec![SlotValue::Face(face.clone()), SlotValue::Base(base.clone())],
            *angle,
        ),
        // TODO(TP7 Task 6): Auswahlfelder der neuen Methoden (noch nicht in der Oberfläche).
        PlaneDef::Perpendicular { .. } | PlaneDef::TwoEdges { .. } | PlaneDef::AlongPath { .. } => {
            (Vec::new(), 0.0)
        }
    }
}

/// Zeilen des Eigenschaftenfensters einer Konstruktionsebene: Befehl, die Bezüge mit den
/// Bezeichnungen des Fensters und Abstand bzw. Winkel.
pub fn property_rows(state: &AppState, def: &PlaneDef) -> Vec<(String, String)> {
    let command = PlaneCommand::of(def);
    let (slots, value) = slots_of(def);
    let mut rows = vec![(tr!("props-plane-command"), command.label())];
    for (i, v) in slots.iter().enumerate() {
        rows.push((command.slot_label(i), describe(state, v)));
    }
    if let (Some(label), Some((_, unit))) =
        (PlaneDialog::new(command).number_label(), command.number())
    {
        rows.push((label, crate::formula_field::unit_value(value, unit)));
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
/// Normale (Versatzebene), Drehpfeil um die Achse am Rand der Vorschau (Ebene unter Winkel) oder
/// Drehpfeil um die Achse der berührten Fläche `turn` am Berührpunkt (Tangentialebene, wie
/// Fusion); die übrigen Befehle haben keinen.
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
        PlaneDef::Offset { distance, .. } => Some(GripShape::Distance {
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

impl PlaneDialog {
    /// Neues, leeres Fenster für `command`; Abstand und Winkel beginnen bei 0 (wie Fusion).
    pub fn new(command: PlaneCommand) -> PlaneDialog {
        let unit = command.number().map_or(ParamUnit::Length, |(_, u)| u);
        PlaneDialog {
            command,
            editing: None,
            slots: vec![None; command.slots().len()],
            active: 0,
            text: stored_text(0.0, None, unit, &Default::default()),
            value: 0.0,
            formula: None,
            error: None,
            offset: 0.0,
            size: PlaneSize::Standard,
            to: None,
            previewed: None,
        }
    }

    /// Fenster „Bearbeiten“ für die Konstruktionsebene `id`, gefüllt mit ihren Werten; `None`
    /// für andere Features.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<PlaneDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::Plane(pf) = &f.kind else {
            return None;
        };
        let command = PlaneCommand::of(&pf.def);
        let (slots, value) = slots_of(&pf.def);
        let (formula, unit) = match command.number() {
            Some((key, unit)) => (f.formulas().get(&key).cloned(), unit),
            None => (None, ParamUnit::Length),
        };
        let scope = state.document.param_scope();
        Some(PlaneDialog {
            command,
            editing: Some(Editing {
                id,
                name: f.name.clone(),
                version: f.version(),
            }),
            slots: slots.into_iter().map(Some).collect(),
            active: 0,
            text: stored_text(value, formula.as_deref(), unit, &scope),
            value,
            formula,
            error: None,
            offset: pf.offset,
            size: pf.size,
            to: match &pf.def {
                PlaneDef::Offset { to, .. } => to.clone(),
                _ => None,
            },
            previewed: None,
        })
    }

    /// Wechselt die Methode (Fenster „Konstruktionsgeometrie“): Auswahlfelder gleicher Art am
    /// gleichen Platz bleiben, die Zahl bleibt bei gleicher Einheit; das Übrige wird geleert.
    /// Beim Bearbeiten bleibt die bearbeitete Ebene samt Versatz und Größe.
    pub fn set_command(&mut self, command: PlaneCommand) {
        if command == self.command {
            return;
        }
        let slots =
            crate::construct_dialog::keep_slots(self.command.slots(), &self.slots, command.slots());
        let old_unit = self.command.number().map(|(_, u)| u);
        let new_unit = command.number().map(|(_, u)| u);
        if new_unit.is_none() || old_unit != new_unit {
            let unit = new_unit.unwrap_or(ParamUnit::Length);
            self.text = stored_text(0.0, None, unit, &Default::default());
            self.value = 0.0;
            self.formula = None;
        }
        if command != PlaneCommand::Offset {
            self.to = None;
        }
        self.command = command;
        self.active = crate::construct_dialog::first_empty(&slots);
        self.slots = slots;
        self.error = None;
        self.previewed = None;
    }

    /// Inhalte aller Auswahlfelder (leer: `None`).
    pub fn slot_values(&self) -> &[Option<SlotValue>] {
        &self.slots
    }

    /// Setzt die Inhalte der Auswahlfelder (Typwechsel); das erste leere wird aktiv.
    pub(crate) fn put_slots(&mut self, slots: Vec<Option<SlotValue>>) {
        debug_assert_eq!(slots.len(), self.command.slots().len());
        self.active = crate::construct_dialog::first_empty(&slots);
        self.slots = slots;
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
        self.active
    }

    /// Macht das Feld `i` aktiv (Klick auf das Feld).
    pub fn set_active(&mut self, i: usize) {
        if i < self.slots.len() {
            self.active = i;
        }
    }

    /// Inhalt des Felds `i`.
    pub fn slot(&self, i: usize) -> Option<&SlotValue> {
        self.slots.get(i)?.as_ref()
    }

    /// Füllt das aktive Feld mit `v` und macht das nächste leere Feld aktiv.
    pub fn fill(&mut self, v: SlotValue) {
        self.slots[self.active] = Some(v);
        self.error = None;
        let n = self.slots.len();
        if let Some(next) = (1..n)
            .map(|k| (self.active + k) % n)
            .find(|k| self.slots[*k].is_none())
        {
            self.active = next;
        }
    }

    /// Text des Zahlenfelds.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Setzt den Text des Zahlenfelds (Zahl oder Formel).
    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
    }

    /// Bezeichnung des Zahlenfelds („Abstand“, „Winkel“), falls es eines gibt.
    pub fn number_label(&self) -> Option<String> {
        let (key, _) = self.command.number()?;
        let placeholder = FeatureKind::Plane(PlaneFeature::new(match self.command {
            PlaneCommand::Offset => PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 0.0,
                to: None,
            },
            _ => PlaneDef::Angle {
                axis: AxisRef::Standard(StdAxis::X),
                angle: 0.0,
            },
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
            Ok(v) => {
                self.fill(v);
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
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
        let kind = self.command.slots()[self.active];
        let editing = self.editing();
        convert_raw(state, kind, click, &|id| {
            if is_later(state, editing, id) {
                Err(crate::msg!("plane-later-plane"))
            } else {
                Ok(())
            }
        })
    }

    /// Definition und Formeln aus den Feldern; ein leeres Feld oder eine ungültige Zahl ergibt
    /// eine Meldung.
    pub fn definition(&self, state: &AppState) -> Result<(PlaneDef, Formulas), Msg> {
        let scope = state.document.param_scope();
        let mut formulas = Formulas::new();
        let number = match self.command.number() {
            Some((key, unit)) => {
                let label = self.number_label().unwrap_or_default();
                let (v, formula) = resolve_kept(
                    &self.text,
                    unit,
                    &scope,
                    self.value,
                    self.formula.as_deref(),
                )
                .map_err(|e| crate::msg!("field-error", label = label.as_str(), error = e))?;
                if v.abs() > MAX_COORD_MM {
                    // Längenfeld: Längeneinheit der Anzeige; Winkelfeld: Grad.
                    return Err(if unit == ParamUnit::Angle {
                        crate::msg!(
                            "edit-too-big-angle",
                            label = label.as_str(),
                            max = MsgArg::Plain(MAX_COORD_MM)
                        )
                    } else {
                        crate::msg!(
                            "edit-too-big",
                            label = label.as_str(),
                            max = MsgArg::LenAs(MAX_COORD_MM, format!("{MAX_COORD_MM:e}")),
                            unit = MsgArg::Unit
                        )
                    });
                }
                if let Some(f) = formula {
                    formulas.insert(key, f);
                }
                v
            }
            None => 0.0,
        };
        if let Some(i) = self.slots.iter().position(Option::is_none) {
            return Err(crate::msg!(
                "plane-slot-empty",
                slot = self.command.slot_label(i)
            ));
        }
        let s: Vec<SlotValue> = self.slots.iter().flatten().cloned().collect();
        let base = |v: &SlotValue| match v {
            SlotValue::Base(b) => Some(b.clone()),
            _ => None,
        };
        let point = |v: &SlotValue| match v {
            SlotValue::Point(p) => Some(p.clone()),
            _ => None,
        };
        let def = match (self.command, s.as_slice()) {
            (PlaneCommand::Offset, [a]) => base(a).map(|base| PlaneDef::Offset {
                base,
                distance: number,
                to: self.to.clone(),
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
            _ => None,
        };
        def.map(|d| (d, formulas))
            .ok_or_else(|| crate::msg!("plane-slot-empty", slot = self.command.slot_label(0)))
    }

    /// Das ganze Feature aus den Feldern: Definition samt Versatz und Größe.
    pub fn feature(&self, state: &AppState) -> Result<(PlaneFeature, Formulas), Msg> {
        let (def, formulas) = self.definition(state)?;
        let pf = PlaneFeature {
            def,
            offset: self.offset,
            size: self.size,
        };
        Ok((pf, formulas))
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
            None => state.add_plane_with(pf.def, formulas).map_err(Msg::Raw),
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
        let result = self.preview(state);
        let preview = result
            .as_ref()
            .ok()
            .and_then(|(def, frame)| state.plane_rect_for(def, *frame));
        let old = state.plane_pick.and_then(|p| p.grip);
        let grip = match (&result, preview) {
            (Ok((def, frame)), Some(rect)) => {
                let turn = planora_feature::planes::tangent_axis(
                    def,
                    &solids(state),
                    &state.kernel.tolerance,
                );
                grip_shape(def, frame, &rect, turn).map(|shape| PlaneGrip::follow(old, shape))
            }
            _ => None,
        };
        state.plane_pick = Some(PlanePick {
            filter: self.command.slots()[self.active].filter(),
            clicked: None,
            hit: None,
            missed: false,
            preview,
            axis_preview: None,
            grip,
            second: None,
        });
        self.previewed = Some(result.as_ref().map(|_| ()).map_err(Clone::clone));
        result
    }

    /// Übernimmt den Wert `v` (Millimeter oder Grad) aus dem Ziehgriff als Zahl ins Feld.
    fn set_dragged(&mut self, state: &AppState, v: f64) {
        let Some((_, unit)) = self.command.number() else {
            return;
        };
        let scope = state.document.param_scope();
        // Wie Fusion: Ein gezogener Wert springt auf die Anzeigegenauigkeit (Längen 0,01 mm,
        // Winkel 0,1°), statt mit allen Nachkommastellen im Feld zu stehen.
        let step = if matches!(unit, ParamUnit::Angle) {
            10.0
        } else {
            100.0
        };
        let v = (v * step).round() / step;
        self.value = v;
        self.formula = None;
        self.text = stored_text(v, None, unit, &scope);
        self.error = None;
    }

    /// Felder der Methode im Fenster „Konstruktionsgeometrie“ (Auswahlfelder, Zahl, Meldungen);
    /// Rahmen, OK und Abbrechen zeichnet [`crate::construct_dialog::ConstructDialog::show`].
    /// Die Vorschau kommt aus dem letzten [`PlaneDialog::sync`].
    pub fn body_ui(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
    ) -> crate::construct_dialog::BodyOut {
        let scope = state.document.param_scope();
        let mut field_error = None;
        let mut field_enter = false;
        egui::Grid::new(("plane_slots", self.editing()))
            .num_columns(2)
            .show(ui, |ui| {
                for (i, kind) in self.command.slots().iter().enumerate() {
                    ui.label(self.command.slot_label(i));
                    ui.horizontal(|ui| {
                        let text = self.slots[i]
                            .as_ref()
                            .map_or_else(|| kind.prompt(), |v| describe(state, v));
                        if ui.selectable_label(self.active == i, text).clicked() {
                            self.active = i;
                        }
                        self.extra_choices(ui, i, *kind);
                    });
                    ui.end_row();
                }
                if let (Some(label), Some((_, unit))) = (self.number_label(), self.command.number())
                {
                    ui.label(label.as_str());
                    let out =
                        FormulaField::new(("plane-field", self.editing()), &mut self.text, unit)
                            .error_below(false)
                            .label(label.as_str())
                            .show(ui, &scope);
                    field_enter |= crate::dialog::left_with_enter(ui, &out.response);
                    if let Some(e) = out.error {
                        field_error = Some(tr!("field-error", label = label.as_str(), error = e));
                    }
                    ui.end_row();
                }
            });
        if self.command.number().is_some()
            && let Some(hint) = names_hint(&scope)
        {
            ui.weak(hint);
        }
        let dark = ui.visuals().dark_mode;
        // Warum die Vorschau fehlt (nur wenn alle Felder gefüllt sind).
        let reason = match (&self.previewed, self.slots.iter().all(Option::is_some)) {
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

    /// Wahl ohne Klick in die Ansicht: Grundebenen, Ursprungsachsen, Ursprung.
    fn extra_choices(&mut self, ui: &mut egui::Ui, i: usize, kind: SlotKind) {
        if let Some(v) = extra_choice(ui, kind) {
            self.active = i;
            self.fill(v);
        }
    }
}

/// Wahl eines Felds der Art `kind` ohne Klick in die Ansicht (Grundebene, Ursprungsachse,
/// Ursprung); gemeinsam für die Fenster der Ebenen und der Achsen.
pub(crate) fn extra_choice(ui: &mut egui::Ui, kind: SlotKind) -> Option<SlotValue> {
    let mut chosen = None;
    match kind {
        SlotKind::Base => {
            ui.menu_button(tr!("plane-origin-planes"), |ui| {
                for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
                    if ui.button(standard_label(p)).clicked() {
                        chosen = Some(SlotValue::Base(PlaneBase::Standard(p)));
                        ui.close();
                    }
                }
            });
        }
        SlotKind::Axis => {
            ui.menu_button(tr!("plane-origin-axes"), |ui| {
                for a in [StdAxis::X, StdAxis::Y, StdAxis::Z] {
                    if ui.button(axis_label(a)).clicked() {
                        chosen = Some(SlotValue::Axis(AxisRef::Standard(a)));
                        ui.close();
                    }
                }
            });
        }
        SlotKind::Point => {
            if ui.small_button(tr!("plane-value-origin")).clicked() {
                chosen = Some(SlotValue::Point(PointRef::Origin));
            }
        }
        SlotKind::Face | SlotKind::Revolved | SlotKind::FacePoint | SlotKind::Edge => {}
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
                matches!(
                    face.surface,
                    Surface::Cylinder { .. } | Surface::Cone { .. } | Surface::Torus { .. }
                )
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
        // Eine Konstruktionsachse ist ein eigenes Feature im Verlauf.
        SlotValue::Axis(AxisRef::Construction(id)) => vec![id.0],
        SlotValue::Axis(AxisRef::Edge(r))
        | SlotValue::Edge(AxisEdgeRef::Body(r))
        | SlotValue::Point(PointRef::EdgeEnd { edge: r, .. }) => {
            vec![r.a.origin, r.b.origin]
        }
        _ => Vec::new(),
    };
    origins
        .into_iter()
        .any(|o| doc.index_of(FeatureId(o)).is_none_or(|i| i >= own))
}

/// Liegt das Feature `id` beim Bearbeiten von `editing` nicht davor (es selbst oder ein
/// späteres)? Eine Ebene kann nur auf früheren aufbauen. Ohne Bearbeitung nie.
pub(crate) fn is_later(state: &AppState, editing: Option<FeatureId>, id: FeatureId) -> bool {
    let Some(editing) = editing else {
        return false;
    };
    let doc = &state.document;
    match (doc.index_of(id), doc.index_of(editing)) {
        (Some(a), Some(b)) => a >= b,
        _ => true,
    }
}
