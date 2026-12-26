//! Feld „Achsen“ des Fensters „Anordnung“ (TP 12): Klick, Bezeichnung und Hervorhebung.

use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, SlotKind, SlotValue, convert_raw, describe, solids};
use crate::state::{AppState, IncludePick, PickFilter};
use crate::tool_picks::face_mark;
use planora_feature::planes::AxisRef;
use planora_feature::{LineRef, resolve_edge};
use planora_kernel::Curve;
use planora_math::{DVec3, Frame};
use planora_render::{EdgeRef as ViewEdge, FaceRef as ViewFace, Pick};

/// Was das Feld in der Ansicht trifft; die runde Anordnung nimmt auch Flächen mit Drehachse.
pub(crate) fn filter(round: bool) -> PickFilter {
    PickFilter {
        faces: round,
        ..SlotKind::Line.filter()
    }
}

/// Die Achse zu einem Klick; `round` nimmt auch runde Flächen und Kreiskanten.
pub(crate) fn line_of_click(
    state: &AppState,
    click: PlaneClick,
    round: bool,
) -> Result<LineRef, Msg> {
    let (kind, click) = match click {
        PlaneClick::View(Pick::Face(_)) if round => (SlotKind::Revolved, click),
        PlaneClick::View(Pick::Edge(e)) if round => match round_face_at(state, e) {
            Some(face) => (SlotKind::Revolved, PlaneClick::View(Pick::Face(face))),
            None => (SlotKind::Line, click),
        },
        _ => (SlotKind::Line, click),
    };
    let wrong = || crate::msg!("plane-wrong-pick", what = kind.prompt());
    let line = match convert_raw(state, kind, click, &|_| Ok(()))? {
        SlotValue::Axis(a) => LineRef::Axis(a),
        SlotValue::Face(f) => LineRef::Revolved(f),
        _ => return Err(wrong()),
    };
    let found = line.resolve(&state.document, &solids(state), &state.kernel.tolerance);
    found.map(|_| line).map_err(|e| Msg::Raw(e.to_string()))
}

/// Zu einer Kreiskante die anliegende Fläche mit derselben Achse.
fn round_face_at(state: &AppState, at: ViewEdge) -> Option<ViewFace> {
    let solid = &state.bodies.get(at.body)?.solid;
    let Curve::Circle { frame, .. } = &solid.edges.get(at.edge)?.curve else {
        return None;
    };
    let (center, dir): (DVec3, DVec3) = (frame.origin, frame.z.normalize());
    let same = |f: &Frame| {
        let z = f.z.normalize();
        let off = center - f.origin;
        z.cross(dir).length() < 1e-9 && (off - z * off.dot(z)).length() < 1e-6
    };
    let round = solid.faces.iter().find(|(_, face)| {
        face.surface.axis_frame().is_some_and(same)
            && std::iter::once(&face.outer)
                .chain(&face.inner)
                .flat_map(|l| &l.half_edges)
                .any(|h| h.edge == at.edge)
    });
    round.map(|(face, _)| ViewFace {
        body: at.body,
        face,
    })
}

pub(crate) fn text(state: &AppState, line: &LineRef) -> String {
    match line {
        LineRef::Axis(a) => describe(state, &SlotValue::Axis(a.clone())),
        LineRef::Revolved(f) => describe(state, &SlotValue::Face(f.clone())),
    }
}

pub(crate) fn mark(state: &AppState, line: &LineRef) -> Option<IncludePick> {
    Some(match line {
        LineRef::Revolved(f) => return face_mark(state, f),
        LineRef::Axis(AxisRef::Standard(a)) => IncludePick::Axis(*a),
        LineRef::Axis(AxisRef::Construction(id)) => IncludePick::ConstructionAxis(*id),
        LineRef::Axis(AxisRef::Ucs(id, a)) => IncludePick::UcsAxis(*id, *a),
        LineRef::Axis(AxisRef::SketchLine { sketch, curve }) => IncludePick::SketchCurve {
            sketch: *sketch,
            curve: *curve,
        },
        LineRef::Axis(AxisRef::Edge(e)) => {
            let hit = resolve_edge(&solids(state), e, &state.kernel.tolerance).ok()?;
            IncludePick::Edge(hit.body, hit.edge)
        }
    })
}
