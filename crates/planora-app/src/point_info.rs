//! Konstruktionspunkte (TP 7 E2): Befehlsnamen und Eigenschaftszeilen. Wie bei den Achsen
//! (`axis_info`) hängt alles an der Art der Definition.

use crate::keymap::Action;
use crate::plane_dialog::{ExtentChoice, SlotKind, SlotValue, describe};
use crate::state::AppState;
use planora_feature::planes::PathExtent;
use planora_feature::points::{CenterRef, PointDef};
use planora_feature::{AxisEdgeRef, ParamUnit};
use planora_i18n::tr;

/// Die sechs Arten eines Konstruktionspunkts (Reihenfolge wie im Fusion-Menü).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointCommand {
    AtPoint,
    TwoEdges,
    ThreePlanes,
    Center,
    EdgePlane,
    AlongPath,
}

impl PointCommand {
    /// Alle Arten in der Reihenfolge des Menüs.
    pub const ALL: [PointCommand; 6] = [
        PointCommand::AtPoint,
        PointCommand::ThreePlanes,
        PointCommand::EdgePlane,
        PointCommand::TwoEdges,
        PointCommand::AlongPath,
        PointCommand::Center,
    ];

    /// Die Art einer Definition.
    pub fn of(def: &PointDef) -> PointCommand {
        match def {
            PointDef::AtPoint(_) => PointCommand::AtPoint,
            PointDef::TwoEdges(..) => PointCommand::TwoEdges,
            PointDef::ThreePlanes(_) => PointCommand::ThreePlanes,
            PointDef::Center(_) => PointCommand::Center,
            PointDef::EdgePlane(..) => PointCommand::EdgePlane,
            PointDef::AlongPath { .. } => PointCommand::AlongPath,
        }
    }

    /// Name des Befehls (Menü, Fenstertitel, Eigenschaften).
    pub fn label(self) -> String {
        match self {
            PointCommand::AtPoint => tr!("point-cmd-at-point"),
            PointCommand::TwoEdges => tr!("point-cmd-two-edges"),
            PointCommand::ThreePlanes => tr!("point-cmd-three-planes"),
            PointCommand::Center => tr!("point-cmd-center"),
            PointCommand::EdgePlane => tr!("point-cmd-edge-plane"),
            PointCommand::AlongPath => tr!("point-cmd-along-path"),
        }
    }

    /// Text des Rückgängig-Schritts beim Anlegen.
    pub fn undo_label(self) -> String {
        match self {
            PointCommand::AtPoint => tr!("undo-point-at-point"),
            PointCommand::TwoEdges => tr!("undo-point-two-edges"),
            PointCommand::ThreePlanes => tr!("undo-point-three-planes"),
            PointCommand::Center => tr!("undo-point-center"),
            PointCommand::EdgePlane => tr!("undo-point-edge-plane"),
            PointCommand::AlongPath => tr!("undo-point-along-path"),
        }
    }

    /// Aktion der Tastenbelegung (ohne Vorgabetaste, belegbar).
    pub fn action(self) -> Action {
        match self {
            PointCommand::AtPoint => Action::PointAtPoint,
            PointCommand::TwoEdges => Action::PointTwoEdges,
            PointCommand::ThreePlanes => Action::PointThreePlanes,
            PointCommand::Center => Action::PointCenter,
            PointCommand::EdgePlane => Action::PointEdgePlane,
            PointCommand::AlongPath => Action::PointAlongPath,
        }
    }

    /// Der Befehl zu einer Aktion.
    pub fn for_action(a: Action) -> Option<PointCommand> {
        PointCommand::ALL.into_iter().find(|c| c.action() == a)
    }

    /// Fester englischer Name für das Protokoll.
    pub fn command_name(self) -> &'static str {
        match self {
            PointCommand::AtPoint => "Point at vertex",
            PointCommand::TwoEdges => "Point through two edges",
            PointCommand::ThreePlanes => "Point through three planes",
            PointCommand::Center => "Point at center",
            PointCommand::EdgePlane => "Point at edge and plane",
            PointCommand::AlongPath => "Point along path",
        }
    }

    /// Die Auswahlfelder in der Reihenfolge des Fensters (wie Fusion). „Entlang Pfad“ hat bei
    /// „Auf Objekt“ dahinter ein Feld für das Objekt (wie die Ebene entlang Pfad).
    pub fn slots(self) -> &'static [SlotKind] {
        match self {
            PointCommand::AtPoint => &[SlotKind::Point],
            PointCommand::TwoEdges => &[SlotKind::Line, SlotKind::Line],
            PointCommand::ThreePlanes => &[SlotKind::Base, SlotKind::Base, SlotKind::Base],
            PointCommand::Center => &[SlotKind::CenterObject],
            PointCommand::EdgePlane => &[SlotKind::Line, SlotKind::Base],
            PointCommand::AlongPath => &[SlotKind::Path],
        }
    }

    /// Die Einträge der Auswahlliste „Größe“ (nur entlang Pfad, wie die Ebene entlang Pfad).
    pub fn extents(self) -> &'static [ExtentChoice] {
        match self {
            PointCommand::AlongPath => &[
                ExtentChoice::Proportional,
                ExtentChoice::Absolute,
                ExtentChoice::ToObject,
            ],
            _ => &[],
        }
    }

    /// Bezeichnung des Auswahlfelds `i` (ab 0); hinter den Feldern der Methode das Objekt von
    /// „Auf Objekt“.
    pub fn slot_label(self, i: usize) -> String {
        if i >= self.slots().len() {
            return tr!("plane-slot-object");
        }
        match (self, i) {
            (PointCommand::AtPoint, _) => tr!("axis-slot-point"),
            (PointCommand::TwoEdges, 0) => tr!("plane-slot-first-edge"),
            (PointCommand::TwoEdges, _) => tr!("plane-slot-second-edge"),
            (PointCommand::ThreePlanes, 0) => tr!("plane-slot-first-plane"),
            (PointCommand::ThreePlanes, 1) => tr!("plane-slot-second-plane"),
            (PointCommand::ThreePlanes, _) => tr!("point-slot-third-plane"),
            (PointCommand::Center, _) => tr!("plane-slot-object"),
            (PointCommand::EdgePlane, 0) => tr!("axis-slot-edge"),
            (PointCommand::EdgePlane, _) => tr!("plane-slot-plane"),
            (PointCommand::AlongPath, _) => tr!("plane-slot-path"),
        }
    }
}

/// Zeilen des Eigenschaftenfensters eines Konstruktionspunkts: Befehl und die Eingaben.
pub fn property_rows(state: &AppState, def: &PointDef) -> Vec<(String, String)> {
    let mut rows = vec![(tr!("props-point-command"), PointCommand::of(def).label())];
    match def {
        PointDef::AtPoint(p) => rows.push((
            tr!("axis-slot-point"),
            describe(state, &SlotValue::Point(p.clone())),
        )),
        PointDef::TwoEdges(a, b) => {
            rows.push((
                tr!("plane-slot-first-edge"),
                describe(state, &SlotValue::Axis(a.clone())),
            ));
            rows.push((
                tr!("plane-slot-second-edge"),
                describe(state, &SlotValue::Axis(b.clone())),
            ));
        }
        PointDef::ThreePlanes([a, b, c]) => {
            for (label, base) in [
                (tr!("plane-slot-first-plane"), a),
                (tr!("plane-slot-second-plane"), b),
                (tr!("point-slot-third-plane"), c),
            ] {
                rows.push((label, describe(state, &SlotValue::Base(base.clone()))));
            }
        }
        PointDef::Center(c) => {
            let value = match c {
                CenterRef::Edge(e) => {
                    SlotValue::Axis(planora_feature::planes::AxisRef::Edge(e.clone()))
                }
                CenterRef::SketchCurve { sketch, curve } => SlotValue::Edge(AxisEdgeRef::Sketch {
                    sketch: *sketch,
                    curve: *curve,
                }),
                CenterRef::Face(f) => SlotValue::Face(f.clone()),
            };
            rows.push((tr!("plane-slot-object"), describe(state, &value)));
        }
        PointDef::EdgePlane(edge, plane) => {
            rows.push((
                tr!("axis-slot-edge"),
                describe(state, &SlotValue::Axis(edge.clone())),
            ));
            rows.push((
                tr!("plane-slot-plane"),
                describe(state, &SlotValue::Base(plane.clone())),
            ));
        }
        PointDef::AlongPath { path, mode, value } => {
            rows.push((
                tr!("plane-slot-path"),
                describe(state, &SlotValue::Path(path.clone())),
            ));
            let (extent, unit) = match mode {
                PathExtent::Proportional => (
                    crate::plane_dialog::ExtentChoice::Proportional,
                    ParamUnit::Number,
                ),
                PathExtent::Absolute => (
                    crate::plane_dialog::ExtentChoice::Absolute,
                    ParamUnit::Length,
                ),
                PathExtent::ToObject(_) => (
                    crate::plane_dialog::ExtentChoice::ToObject,
                    ParamUnit::Length,
                ),
            };
            rows.push((tr!("construct-extent"), extent.label()));
            // „Auf Objekt“: Die Lage gibt das Objekt, ein Zahlenfeld gibt es nicht. Sonst heißt
            // der Wert wie bei der Ebene entlang Pfad „Abstand“, auch als Anteil.
            if let PathExtent::ToObject(p) = mode {
                rows.push((
                    tr!("plane-slot-object"),
                    describe(state, &SlotValue::Point(p.clone())),
                ));
            } else {
                rows.push((
                    tr!("construct-extent-distance"),
                    crate::formula_field::unit_value(*value, unit),
                ));
            }
        }
    }
    rows
}
