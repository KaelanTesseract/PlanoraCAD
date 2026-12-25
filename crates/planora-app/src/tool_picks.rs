//! Auswahlfeld „Teilungswerkzeug“ der Fenster „Körper teilen“ und „Fläche teilen“ (TP 13 Etappe 3):
//! Ebenen, Körperflächen, Skizzenkurven und ganze Körper, mehrere zugleich. Ein zweiter Klick nimmt
//! ein Werkzeug heraus.

use crate::body_picks::{marks_of, source_of};
use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, base_of_click};
use crate::split_info::tool_name;
use crate::state::{AppState, IncludePick, PickFilter, mesh_locked_hint};
use planora_feature::planes::PlaneBase;
use planora_feature::{FaceRef, FeatureId, FeatureKind, PlaneId, SplitTool, resolve_face};
use planora_i18n::tr;
use planora_render::Pick;
use planora_sketch::model::{CurveId, Sketch};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolPicks {
    list: Vec<SplitTool>,
}

/// Was ein Klick in der Ansicht für das Feld treffen kann.
pub const TOOL_FILTER: PickFilter = PickFilter {
    sketch_curves: true,
    ..PickFilter::BASES
};

impl ToolPicks {
    pub fn of(tools: &[SplitTool]) -> ToolPicks {
        ToolPicks {
            list: tools.to_vec(),
        }
    }

    pub fn tools(&self) -> &[SplitTool] {
        &self.list
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Klick in der Ansicht oder auf eine Ebene im Browser. `chain`: Eine Skizzenkurve bringt
    /// ihren ganzen Linienzug mit.
    pub fn click(&mut self, state: &AppState, click: PlaneClick, chain: bool) -> Result<(), Msg> {
        let tool = match click {
            PlaneClick::View(Pick::SketchCurve { sketch, curve }) => SplitTool::Curve {
                sketch,
                curve,
                chain,
            },
            PlaneClick::View(Pick::Body(b)) => return self.click_body(state, b),
            PlaneClick::View(Pick::Face(at)) => {
                if state.is_mesh(at.body) {
                    return Err(Msg::Raw(mesh_locked_hint()));
                }
                let body = state.bodies.get(at.body);
                let b = body.ok_or_else(|| crate::msg!("state-body-not-found"))?;
                let face = FaceRef::from_face(&b.solid, at.face, &state.kernel.tolerance);
                SplitTool::Face(face.map_err(|e| Msg::Raw(e.to_string()))?)
            }
            other => SplitTool::Plane(base_of_click(state, other)?),
        };
        self.toggle(state, tool);
        Ok(())
    }

    /// Wahl eines ganzen Körpers (Browser oder Auswahlfilter „nur Körper“).
    pub fn click_body(&mut self, state: &AppState, index: usize) -> Result<(), Msg> {
        self.toggle(state, SplitTool::Body(source_of(state, index)?));
        Ok(())
    }

    fn toggle(&mut self, state: &AppState, tool: SplitTool) {
        let before = self.list.len();
        self.list.retain(|t| !same(state, t, &tool));
        if self.list.len() == before {
            self.list.push(tool);
        }
    }

    pub fn marks(&self, state: &AppState) -> Vec<IncludePick> {
        let one = |t: &SplitTool| match t {
            SplitTool::Plane(b) => base_mark(state, b).into_iter().collect(),
            SplitTool::Face(f) => face_mark(state, f).into_iter().collect(),
            SplitTool::Curve {
                sketch,
                curve,
                chain,
            } => curves_of(state, *sketch, *curve, *chain)
                .into_iter()
                .map(|curve| IncludePick::SketchCurve {
                    sketch: *sketch,
                    curve,
                })
                .collect(),
            SplitTool::Body(b) => marks_of(state, *b),
        };
        self.list.iter().flat_map(one).collect()
    }

    /// Text des Felds: Name des einen Werkzeugs, sonst die Anzahl.
    pub fn text(&self, state: &AppState) -> String {
        match self.list.as_slice() {
            [] => tr!("extrude-slot-empty"),
            [one] => tool_name(state, one),
            more => tr!("split-picked-tools", n = more.len()),
        }
    }
}

/// Meinen beide dasselbe Werkzeug? Bei einem Linienzug zählt jede seiner Kurven.
fn same(state: &AppState, old: &SplitTool, new: &SplitTool) -> bool {
    match (old, new) {
        (
            SplitTool::Curve {
                sketch,
                curve,
                chain,
            },
            SplitTool::Curve {
                sketch: s,
                curve: c,
                ..
            },
        ) => sketch == s && curves_of(state, *sketch, *curve, *chain).contains(c),
        (SplitTool::Face(a), SplitTool::Face(b)) => {
            a == b || face_mark(state, a).is_some_and(|m| Some(m) == face_mark(state, b))
        }
        _ => old == new,
    }
}

fn sketch_of(state: &AppState, id: FeatureId) -> Option<&Sketch> {
    match &state.document.feature(id)?.kind {
        FeatureKind::Sketch(s) => Some(&s.sketch),
        _ => None,
    }
}

fn curves_of(state: &AppState, sketch: FeatureId, curve: CurveId, chain: bool) -> Vec<CurveId> {
    let whole = || Some(sketch_of(state, sketch)?.connected_chain(curve));
    let found = chain.then(whole).flatten();
    found
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| vec![curve])
}

/// Hervorhebung einer Körperfläche (`None`: Es gibt sie nicht mehr).
pub fn face_mark(state: &AppState, r: &FaceRef) -> Option<IncludePick> {
    let solids: Vec<_> = state.bodies.iter().map(|b| b.solid.as_ref()).collect();
    let hit = resolve_face(&solids, r, &state.kernel.tolerance).ok()?;
    Some(IncludePick::Face(hit.body, hit.face))
}

/// Hervorhebung eines Ebenenbezugs.
pub fn base_mark(state: &AppState, base: &PlaneBase) -> Option<IncludePick> {
    Some(match base {
        PlaneBase::Standard(p) => IncludePick::Plane(PlaneId::Standard(*p)),
        PlaneBase::Plane(id) => IncludePick::Plane(PlaneId::Feature(*id)),
        PlaneBase::Ucs(id, p) => IncludePick::Plane(PlaneId::Ucs(*id, *p)),
        PlaneBase::Face(r) => return face_mark(state, r),
    })
}
