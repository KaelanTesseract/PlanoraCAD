//! Konstruktionsachsen (TP 5c): Befehlsnamen, Rückgängig-Texte und Eigenschaftszeilen. Wie bei
//! den Ebenen (`plane_dialog`) hängt alles an der Art der Definition.

use crate::keymap::Action;
use crate::plane_dialog::{SlotKind, SlotValue, describe};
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

    /// Platz zum Abdocken des Fensters (je Befehl, auch beim Bearbeiten).
    pub fn dock_key(self) -> &'static str {
        match self {
            AxisCommand::Revolved => "axis_revolved",
            AxisCommand::PerpAtPoint => "axis_perp_at_point",
            AxisCommand::TwoPlanes => "axis_two_planes",
            AxisCommand::TwoPoints => "axis_two_points",
            AxisCommand::Edge => "axis_edge",
            AxisCommand::PerpToFace => "axis_perp_to_face",
        }
    }

    /// Aktion der Tastenbelegung (ohne Vorgabetaste, belegbar).
    pub fn action(self) -> Action {
        match self {
            AxisCommand::Revolved => Action::AxisRevolved,
            AxisCommand::PerpAtPoint => Action::AxisPerpAtPoint,
            AxisCommand::TwoPlanes => Action::AxisTwoPlanes,
            AxisCommand::TwoPoints => Action::AxisTwoPoints,
            AxisCommand::Edge => Action::AxisEdge,
            AxisCommand::PerpToFace => Action::AxisPerpToFace,
        }
    }

    /// Der Befehl zu einer Aktion.
    pub fn for_action(a: Action) -> Option<AxisCommand> {
        AxisCommand::ALL.into_iter().find(|c| c.action() == a)
    }

    /// Fester englischer Name für das Protokoll.
    pub fn command_name(self) -> &'static str {
        match self {
            AxisCommand::Revolved => "Axis through cylinder, cone or torus",
            AxisCommand::PerpAtPoint => "Axis perpendicular at point",
            AxisCommand::TwoPlanes => "Axis through two planes",
            AxisCommand::TwoPoints => "Axis through two points",
            AxisCommand::Edge => "Axis through edge",
            AxisCommand::PerpToFace => "Axis perpendicular to face",
        }
    }

    /// Die Auswahlfelder in der Reihenfolge des Fensters.
    pub fn slots(self) -> &'static [SlotKind] {
        match self {
            AxisCommand::Revolved => &[SlotKind::Revolved],
            AxisCommand::PerpAtPoint => &[SlotKind::FacePoint],
            AxisCommand::TwoPlanes => &[SlotKind::Base, SlotKind::Base],
            AxisCommand::TwoPoints => &[SlotKind::Point, SlotKind::Point],
            AxisCommand::Edge => &[SlotKind::Edge],
            AxisCommand::PerpToFace => &[SlotKind::Base, SlotKind::Point],
        }
    }

    /// Bezeichnung eines Auswahlfelds (`i` ab 0).
    pub fn slot_label(self, i: usize) -> String {
        match (self, i) {
            (AxisCommand::Revolved, _) => tr!("plane-slot-face"),
            (AxisCommand::PerpAtPoint, _) => tr!("axis-slot-face-point"),
            (AxisCommand::TwoPlanes, 0) => tr!("plane-slot-first-plane"),
            (AxisCommand::TwoPlanes, _) => tr!("plane-slot-second-plane"),
            (AxisCommand::TwoPoints, n) => tr!("plane-slot-point-n", n = n + 1),
            (AxisCommand::Edge, _) => tr!("axis-slot-edge"),
            (AxisCommand::PerpToFace, 0) => tr!("plane-slot-plane"),
            (AxisCommand::PerpToFace, _) => tr!("axis-slot-point"),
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
