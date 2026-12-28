//! Pfad des Fensters „Anordnung“ (TP 12): Klick auf Kanten und Skizzenkurven, Laufrichtung,
//! Bezeichnung und Hervorhebung.

use crate::msg::Msg;
use crate::plane_dialog::{PlaneClick, SlotValue, build_path, describe, solids};
use crate::state::{AppState, IncludePick, PickFilter};
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::PathRow;
use planora_feature::planes::PathRef;
use planora_feature::{AxisEdgeRef, resolve_edge};
use planora_math::DVec3;
use planora_render::Pick;
use planora_sketch::path::Path;

/// Kanten und Skizzenkurven; Achsen sind wie in Fusion kein Pfad.
pub(crate) const FILTER: PickFilter = PickFilter {
    sketch_curves: true,
    axes: false,
    points: false,
    ..PickFilter::EDGES
};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PathPicks {
    edges: Vec<AxisEdgeRef>,
    pub(crate) flip: bool,
    /// Stand aus dem Schritt: Der Pfad war beim Wählen geschlossen.
    closed: bool,
    /// Die Laufrichtung steht fest (umgekehrt oder gespeichert) und folgt den Objekten nicht mehr.
    fixed: bool,
}

impl PathPicks {
    pub(crate) fn of(row: &PathRow) -> PathPicks {
        PathPicks {
            edges: row.edges.clone(),
            flip: row.flip,
            closed: row.closed,
            fixed: true,
        }
    }

    pub(crate) fn edges(&self) -> &[AxisEdgeRef] {
        &self.edges
    }

    pub(crate) fn clear(&mut self) {
        *self = PathPicks::default();
    }

    pub(crate) fn reverse(&mut self) {
        self.flip = !self.flip;
        self.fixed = true;
    }

    /// Der Pfad in Laufrichtung; `None`, solange er keiner ist.
    pub(crate) fn resolve(&self, state: &AppState) -> Option<Path> {
        resolve(state, &self.edges, self.flip).ok()
    }

    /// Klick: Eine gewählte Kurve fällt weg, eine neue kommt mit ihrem Pfad dazu ([`whole`]).
    /// Hängt sie mit den bisherigen nicht zusammen, ist sie der neue Pfad.
    pub(crate) fn click(&mut self, state: &AppState, click: PlaneClick) -> Result<(), Msg> {
        let wrong = || {
            crate::msg!(
                "plane-wrong-pick",
                what = planora_i18n::tr!("pattern-pick-path")
            )
        };
        let PlaneClick::View(Pick::Edge(_) | Pick::SketchCurve { .. }) = click else {
            return Err(wrong());
        };
        let picked = crate::plane_dialog::path_of_click(state, click, false)?;
        let SlotValue::Path(PathRef::Edges(one)) = picked else {
            return Err(wrong());
        };
        let Some(first) = one.into_iter().next() else {
            return Err(wrong());
        };
        let mut edges = self.edges.clone();
        if let Some(at) = edges.iter().position(|e| *e == first) {
            edges.remove(at);
        } else {
            let chain = whole(state, first)?;
            let new = chain.iter().filter(|e| !self.edges.contains(e)).cloned();
            edges.extend(new);
            if resolve(state, &edges, false).is_err() {
                resolve(state, &chain, false)?;
                edges = chain;
            }
        }
        // Eine von Hand gesetzte Laufrichtung bleibt; sonst folgt sie weiter den Objekten.
        self.edges = edges;
        self.closed = false;
        Ok(())
    }

    /// Lässt den Pfad am Ende neben den Objekten (Mitte `near`) beginnen, solange die Richtung
    /// nicht feststeht.
    pub(crate) fn aim(&mut self, state: &AppState, near: DVec3) {
        if self.fixed {
            return;
        }
        if let Ok(path) = resolve(state, &self.edges, false) {
            self.flip = path.starts_far_from(near);
        }
    }

    /// War der Pfad beim Wählen geschlossen oder ist er es jetzt?
    pub(crate) fn closed(&self, state: &AppState) -> bool {
        self.closed || resolve(state, &self.edges, false).is_ok_and(|p| p.is_closed())
    }

    pub(crate) fn text(&self, state: &AppState) -> String {
        if self.edges.is_empty() {
            return planora_i18n::tr!("extrude-slot-empty");
        }
        text(state, &self.edges)
    }

    pub(crate) fn marks(&self, state: &AppState) -> Vec<IncludePick> {
        let mark = |e: &AxisEdgeRef| match e {
            AxisEdgeRef::Sketch { sketch, curve } => Some(IncludePick::SketchCurve {
                sketch: *sketch,
                curve: *curve,
            }),
            AxisEdgeRef::Body(e) => {
                let hit = resolve_edge(&solids(state), e, &state.kernel.tolerance).ok()?;
                Some(IncludePick::Edge(hit.body, hit.edge))
            }
        };
        self.edges.iter().filter_map(mark).collect()
    }
}

/// Was ein Klick auf `first` in Fusion nimmt: bei einer Skizzenkurve den ganzen Pfad, auch über
/// Ecken, bei einer Körperkante nur die Tangentenkette.
fn whole(state: &AppState, first: AxisEdgeRef) -> Result<Vec<AxisEdgeRef>, Msg> {
    if let AxisEdgeRef::Sketch { sketch, curve } = first
        && let Some(sk) = state.document.sketch_of(sketch)
    {
        let chain = planora_feature::sketch_path_chain(sk, curve, |_| true);
        let edge = |curve| AxisEdgeRef::Sketch { sketch, curve };
        return Ok(chain.into_iter().map(edge).collect());
    }
    match build_path(state, first, true)? {
        SlotValue::Path(PathRef::Edges(chain)) => Ok(chain),
        _ => Err(crate::msg!(
            "plane-wrong-pick",
            what = planora_i18n::tr!("pattern-pick-path")
        )),
    }
}

fn resolve(state: &AppState, edges: &[AxisEdgeRef], flip: bool) -> Result<Path, Msg> {
    let row = PathRow {
        edges: edges.to_vec(),
        flip,
        closed: false,
        count: 1.0,
        spread: Spread::Spacing,
        value: 0.0,
        start: 0.0,
        way: Way::One,
        along: false,
    };
    let path = row.resolve(&state.document, &solids(state), &state.kernel.tolerance);
    path.map_err(|e| Msg::Raw(e.to_string()))
}

pub(crate) fn text(state: &AppState, edges: &[AxisEdgeRef]) -> String {
    describe(state, &SlotValue::Path(PathRef::Edges(edges.to_vec())))
}
