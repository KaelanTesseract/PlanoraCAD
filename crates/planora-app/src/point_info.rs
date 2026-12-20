//! Konstruktionspunkte (TP 7 E2): Befehlsnamen und Eigenschaftszeilen. Wie bei den Achsen
//! (`axis_info`) hängt alles an der Art der Definition.

use crate::plane_dialog::{SlotValue, describe};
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
        PointCommand::TwoEdges,
        PointCommand::ThreePlanes,
        PointCommand::Center,
        PointCommand::EdgePlane,
        PointCommand::AlongPath,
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
            if let PathExtent::ToObject(p) = mode {
                rows.push((
                    tr!("plane-slot-object"),
                    describe(state, &SlotValue::Point(p.clone())),
                ));
            }
            rows.push((
                tr!("construct-extent-distance"),
                crate::formula_field::unit_value(*value, unit),
            ));
        }
    }
    rows
}
