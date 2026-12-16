//! Konstruktionsachsen (TP 5c): Befehlsnamen, Rückgängig-Texte und Eigenschaftszeilen. Wie bei
//! den Ebenen (`plane_dialog`) hängt alles an der Art der Definition.

use crate::plane_dialog::{SlotValue, describe};
use crate::state::AppState;
use planora_feature::planes::AxisRef;
use planora_feature::{AxisDef, AxisEdgeRef, ParamUnit};
use planora_i18n::tr;
use planora_math::DVec3;

/// Die sechs Arten einer Konstruktionsachse (Menü „Konstruieren“, Reihenfolge wie Fusion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisCommand {
    Revolved,
    PerpAtPoint,
    TwoPlanes,
    TwoPoints,
    Edge,
    PerpToFace,
}

impl AxisCommand {
    /// Alle Arten in der Reihenfolge des Menüs.
    pub const ALL: [AxisCommand; 6] = [
        AxisCommand::Revolved,
        AxisCommand::PerpAtPoint,
        AxisCommand::TwoPlanes,
        AxisCommand::TwoPoints,
        AxisCommand::Edge,
        AxisCommand::PerpToFace,
    ];

    /// Die Art einer Definition.
    pub fn of(def: &AxisDef) -> AxisCommand {
        match def {
            AxisDef::Revolved(_) => AxisCommand::Revolved,
            AxisDef::PerpAtPoint { .. } => AxisCommand::PerpAtPoint,
            AxisDef::TwoPlanes(..) => AxisCommand::TwoPlanes,
            AxisDef::TwoPoints(..) => AxisCommand::TwoPoints,
            AxisDef::Edge(_) => AxisCommand::Edge,
            AxisDef::PerpToFace { .. } => AxisCommand::PerpToFace,
        }
    }

    /// Name des Befehls (Menü, Fenstertitel, Eigenschaften).
    pub fn label(self) -> String {
        match self {
            AxisCommand::Revolved => tr!("axis-cmd-revolved"),
            AxisCommand::PerpAtPoint => tr!("axis-cmd-perp-at-point"),
            AxisCommand::TwoPlanes => tr!("axis-cmd-two-planes"),
            AxisCommand::TwoPoints => tr!("axis-cmd-two-points"),
            AxisCommand::Edge => tr!("axis-cmd-edge"),
            AxisCommand::PerpToFace => tr!("axis-cmd-perp-to-face"),
        }
    }

    /// Text des Rückgängig-Schritts, der die Achse anlegt.
    pub fn undo_label(self) -> String {
        match self {
            AxisCommand::Revolved => tr!("undo-axis-revolved"),
            AxisCommand::PerpAtPoint => tr!("undo-axis-perp-at-point"),
            AxisCommand::TwoPlanes => tr!("undo-axis-two-planes"),
            AxisCommand::TwoPoints => tr!("undo-axis-two-points"),
            AxisCommand::Edge => tr!("undo-axis-edge"),
            AxisCommand::PerpToFace => tr!("undo-axis-perp-to-face"),
        }
    }
}

/// Zeilen des Eigenschaftenfensters einer Konstruktionsachse: Befehl und die Bezüge.
pub fn property_rows(state: &AppState, def: &AxisDef) -> Vec<(String, String)> {
    let edge_value = |e: &AxisEdgeRef| match e {
        AxisEdgeRef::Body(r) => SlotValue::Axis(AxisRef::Edge(r.clone())),
        AxisEdgeRef::Sketch { sketch, curve } => SlotValue::Axis(AxisRef::SketchLine {
            sketch: *sketch,
            curve: *curve,
        }),
    };
    let point_text = |p: DVec3| {
        let len = |v| crate::formula_field::unit_value(v, ParamUnit::Length);
        format!("{}; {}; {}", len(p.x), len(p.y), len(p.z))
    };
    let mut rows = vec![(tr!("props-axis-command"), AxisCommand::of(def).label())];
    let face = tr!("plane-slot-face");
    match def {
        AxisDef::Revolved(f) => rows.push((face, describe(state, &SlotValue::Face(f.clone())))),
        AxisDef::PerpAtPoint { face: f, at } => {
            rows.push((face, describe(state, &SlotValue::Face(f.clone()))));
            rows.push((tr!("axis-slot-point"), point_text(*at)));
        }
        AxisDef::TwoPlanes(a, b) => {
            rows.push((
                tr!("plane-slot-first-plane"),
                describe(state, &SlotValue::Base(a.clone())),
            ));
            rows.push((
                tr!("plane-slot-second-plane"),
                describe(state, &SlotValue::Base(b.clone())),
            ));
        }
        AxisDef::TwoPoints(a, b) => {
            rows.push((
                tr!("plane-slot-point-n", n = 1),
                describe(state, &SlotValue::Point(a.clone())),
            ));
            rows.push((
                tr!("plane-slot-point-n", n = 2),
                describe(state, &SlotValue::Point(b.clone())),
            ));
        }
        AxisDef::Edge(e) => rows.push((tr!("axis-slot-edge"), describe(state, &edge_value(e)))),
        AxisDef::PerpToFace { plane, point } => {
            rows.push((
                tr!("plane-slot-plane"),
                describe(state, &SlotValue::Base(plane.clone())),
            ));
            rows.push((
                tr!("axis-slot-point"),
                describe(state, &SlotValue::Point(point.clone())),
            ));
        }
    }
    rows
}
