//! Werkzeuge des Zeichnungsblatts nach Fusion (O-A9, Entwurf
//! `docs/superpowers/specs/2026-12-29-zeichnungswerkzeuge-design.md`): Mittelpunktmarke (C) und
//! Projizierte Ansicht (P).
//! Höchstens eines ist an; „Maß“, „Position“ und „Schnitt“ schließen sie aus.

use crate::dimension_state::{no_drawing, views_pending};
use crate::dimension_tool::{Hit, round_reference};
use crate::msg::Msg;
use crate::state::AppState;
use planora_drawing::annotate::{Mark, ResolvedDims};
use planora_drawing::center_mark::{
    ARMS, CenterMarkId, MAX_CENTER_MARKS, MIN_ARM_MM, MarkSpot, layout_center_mark,
};
use planora_drawing::sheet::{SheetTransform, view_center, view_transform};
use planora_drawing::{Drawing, DrawingId, DrawingKind, Placement, ViewId, ViewKind, ViewLines};
use planora_i18n::tr;
use planora_math::DVec2;
use std::collections::BTreeMap;

/// Ein Werkzeug des Blatts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetToolKind {
    ProjectedView,
    CenterMark,
}

impl SheetToolKind {
    pub const ALL: [SheetToolKind; 2] = [SheetToolKind::ProjectedView, SheetToolKind::CenterMark];

    /// Werkzeug zu einer Tastenaktion.
    pub fn of_action(a: crate::keymap::Action) -> Option<SheetToolKind> {
        SheetToolKind::ALL.into_iter().find(|k| k.action() == a)
    }

    /// Name am Schalter.
    pub fn label(self) -> String {
        match self {
            SheetToolKind::ProjectedView => tr!("projected-view-tool"),
            SheetToolKind::CenterMark => tr!("center-mark-tool"),
        }
    }

    /// Erklärung unter dem Namen.
    pub fn tip(self) -> String {
        match self {
            SheetToolKind::ProjectedView => tr!("projected-view-tool-tip"),
            SheetToolKind::CenterMark => tr!("center-mark-tool-tip"),
        }
    }

    pub fn action(self) -> crate::keymap::Action {
        match self {
            SheetToolKind::ProjectedView => crate::keymap::Action::DrawingProjectedView,
            SheetToolKind::CenterMark => crate::keymap::Action::DrawingCenterMark,
        }
    }

    pub fn icon(self) -> crate::icons::Icon {
        match self {
            SheetToolKind::ProjectedView => crate::icons::Icon::ProjectedViewTool,
            SheetToolKind::CenterMark => crate::icons::Icon::CenterMarkTool,
        }
    }
}

/// Gewähltes auf dem Blatt, das weder Ansicht noch Maß noch Positionsnummer ist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Mark(CenterMarkId),
}

impl Picked {
    /// Gibt es das Gewählte in der Zeichnung (noch)?
    pub fn exists(self, d: &Drawing) -> bool {
        match self {
            Picked::Mark(m) => d.center_mark(m).is_some(),
        }
    }
}

/// Zustand der Blattwerkzeuge.
#[derive(Debug, Default)]
pub struct SheetTool {
    active: Option<SheetToolKind>,
    message: Option<Msg>,
    /// Projizierte Ansicht: Ausgangsansicht und die bisher gesetzten, noch nicht im Dokument.
    parent: Option<ViewId>,
    placed: Vec<NewView>,
}

/// Eine projizierte Ansicht vor dem Übernehmen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewView {
    pub kind: ViewKind,
    pub placement: Placement,
    /// Mitte auf dem Blatt.
    pub center: DVec2,
}

impl SheetTool {
    pub fn active(&self) -> Option<SheetToolKind> {
        self.active
    }

    pub fn is(&self, kind: SheetToolKind) -> bool {
        self.active == Some(kind)
    }

    /// Schaltet ein Werkzeug ein (`None`: aus); Begonnenes und die Meldung verfallen.
    pub fn set(&mut self, kind: Option<SheetToolKind>) {
        *self = SheetTool {
            active: kind,
            ..SheetTool::default()
        };
    }

    pub fn message(&self) -> Option<String> {
        self.message.as_ref().map(Msg::text)
    }

    pub fn set_message(&mut self, m: Option<Msg>) {
        self.message = m;
    }

    /// Ausgangsansicht der projizierten Ansichten.
    pub fn parent(&self) -> Option<ViewId> {
        self.parent
    }

    /// Bisher gesetzte projizierte Ansichten.
    pub fn placed(&self) -> &[NewView] {
        &self.placed
    }

    /// Nächster Schritt für die Hinweiszeile.
    pub fn hint(&self) -> Option<String> {
        Some(match self.active? {
            SheetToolKind::ProjectedView if self.parent.is_none() => {
                tr!("projected-view-hint-parent")
            }
            SheetToolKind::ProjectedView => tr!("projected-view-hint-place"),
            SheetToolKind::CenterMark => tr!("center-mark-hint"),
        })
    }
}

/// Warum das Werkzeug `kind` hier nicht geht; `None`: es geht.
pub fn blocked(kind: SheetToolKind, d: &Drawing, editable: bool) -> Option<String> {
    if !editable {
        return Some(tr!("sheet-tool-read-only"));
    }
    if matches!(d.kind, DrawingKind::PartsList { .. }) {
        return Some(tr!("sheet-tool-parts-sheet"));
    }
    match kind {
        SheetToolKind::ProjectedView if d.views.is_empty() => Some(tr!("projected-view-no-views")),
        SheetToolKind::ProjectedView if !d.views.iter().any(|v| v.kind.is_normal()) => {
            Some(tr!("projected-view-isometric"))
        }
        SheetToolKind::ProjectedView => None,
        SheetToolKind::CenterMark if d.views.is_empty() => {
            Some(crate::dimension_tool::no_views_tip())
        }
        SheetToolKind::CenterMark if !d.views.iter().any(|v| v.kind.is_normal()) => {
            Some(tr!("center-mark-isometric"))
        }
        SheetToolKind::CenterMark => None,
    }
}

/// Schalter (Klick oder Taste): ein oder aus; eingeschaltet sind alle übrigen Werkzeuge aus.
pub fn toggle(state: &mut AppState, kind: SheetToolKind) {
    if state.sheet_tool.is(kind) {
        finish(state);
        return;
    }
    finish(state);
    state
        .dimension_tool
        .set_mode(crate::dimension_tool::ToolMode::Off);
    state.balloon_tool.set_active(false);
    state.section_tool.set_active(false);
    state.sheet_tool.set(Some(kind));
    // Eine passende gewählte Ansicht ist gleich die Ausgangsansicht.
    if kind == SheetToolKind::ProjectedView
        && let crate::drawing_state::WorkArea::Drawing(id) = state.drawing_ui.area
        && let Some(v) = state.drawing_ui.selected_view
    {
        choose_parent(state, id, v).ok();
    }
}

/// Beendet das Werkzeug und übernimmt, was es bis dahin gesetzt hat (ein Schritt).
pub fn finish(state: &mut AppState) {
    let tool = std::mem::take(&mut state.sheet_tool);
    let crate::drawing_state::WorkArea::Drawing(id) = state.drawing_ui.area else {
        return;
    };
    let Some(parent) = tool.parent.filter(|_| !tool.placed.is_empty()) else {
        return;
    };
    let r = state.document.update_drawing(id, |d| {
        let Some(p) = d.view(parent).cloned() else {
            return;
        };
        for n in &tool.placed {
            let new = d.add_view(n.kind, p.scale, n.placement, Some(parent));
            // Sichtbare verdeckte Kanten und Mittellinien wie die Ausgangsansicht.
            if n.kind.is_normal()
                && p.section.is_none()
                && let Some(v) = d.views.iter_mut().find(|v| v.id == new)
            {
                v.show_hidden = p.show_hidden;
                v.centerlines = p.centerlines;
            }
        }
    });
    if let Err(e) = r {
        state.message = Some(e.to_string());
    }
}

/// Wählt die Ausgangsansicht der projizierten Ansichten.
pub fn choose_parent(state: &mut AppState, drawing: DrawingId, view: ViewId) -> Result<(), Msg> {
    let d = state.document.drawing(drawing).ok_or_else(no_drawing)?;
    if !d.view(view).is_some_and(|v| v.kind.is_normal()) {
        return Err(crate::msg!("projected-view-isometric"));
    }
    state.sheet_tool.parent = Some(view);
    state.sheet_tool.message = None;
    Ok(())
}

/// Projizierte Ansicht für den Zeiger bei `at` (Blatt-mm): Die Richtung ist die nächste der acht.
/// Gerade liegt sie auf der Achse der Ausgangsansicht, diagonal frei am Zeiger. `None` über der
/// Mitte der Ausgangsansicht.
pub fn projected_at(state: &AppState, drawing: DrawingId, at: DVec2) -> Option<NewView> {
    let d = state.document.drawing(drawing)?;
    let parent = d.view(state.sheet_tool.parent?)?;
    let owned = state
        .drawing_ui
        .results_for(d, state.document.model_edit_count());
    let refs: BTreeMap<ViewId, &ViewLines> = owned.iter().map(|(k, l)| (*k, l.as_ref())).collect();
    let c = view_center(d, parent.id, &refs)?;
    let by = at - c;
    if by.length() < 1e-6 {
        return None;
    }
    let sector = (by.y.atan2(by.x) / std::f64::consts::FRAC_PI_4).round() as i32;
    let (dx, dy) = match sector.rem_euclid(8) {
        0 => (1, 0),
        1 => (1, 1),
        2 => (0, 1),
        3 => (-1, 1),
        4 => (-1, 0),
        5 => (-1, -1),
        6 => (0, -1),
        _ => (1, -1),
    };
    let kind = parent.kind.projected(d.projection, dx, dy)?;
    Some(if kind.is_normal() {
        let dir = DVec2::new(f64::from(dx), f64::from(dy));
        let distance = by.dot(dir);
        NewView {
            kind,
            placement: Placement::Aligned { distance },
            center: c + dir * distance,
        }
    } else {
        NewView {
            kind,
            placement: Placement::Free { x: at.x, y: at.y },
            center: at,
        }
    })
}

/// Setzt die Ansicht am Zeiger; ins Dokument kommt sie erst mit [`finish`].
pub fn place_view(state: &mut AppState, drawing: DrawingId, at: DVec2) -> Result<(), Msg> {
    let Some(n) = projected_at(state, drawing, at) else {
        return Ok(());
    };
    let d = state.document.drawing(drawing).ok_or_else(no_drawing)?;
    if d.views.len() + state.sheet_tool.placed.len() >= planora_feature::MAX_VIEWS {
        return Err(crate::msg!(
            "feature-drawing-views-max",
            max = planora_feature::MAX_VIEWS
        ));
    }
    state.sheet_tool.placed.push(n);
    state.sheet_tool.message = None;
    Ok(())
}

/// Taste eines Werkzeugs: wie der Klick auf den Schalter, gesperrt also nichts.
pub(crate) fn key(state: &mut AppState, kind: SheetToolKind, editable: bool) {
    let crate::drawing_state::WorkArea::Drawing(id) = state.drawing_ui.area else {
        return;
    };
    let Some(d) = state.document.drawing(id) else {
        return;
    };
    if blocked(kind, d, editable).is_none() && state.sketch_session.is_none() {
        toggle(state, kind);
    }
}

/// Eine gezeichnete Mittelpunktmarke mit ihrer Lage auf dem Blatt.
#[derive(Clone, Copy, Debug)]
pub struct PlacedMark {
    pub id: CenterMarkId,
    pub view: ViewId,
    pub spot: MarkSpot,
    pub over: [f64; 4],
    pub xf: SheetTransform,
}

impl PlacedMark {
    pub fn marks(&self) -> Vec<Mark> {
        layout_center_mark(&self.spot, &self.over, &self.xf)
    }

    pub fn ends(&self) -> [DVec2; 4] {
        self.spot.ends(&self.over, &self.xf)
    }

    /// Überstände, wenn der Griff am Arm `arm` um `by` (Blatt-mm) gezogen wird. Ein Arm wird nie
    /// kürzer als [`MIN_ARM_MM`].
    pub fn dragged(&self, arm: usize, by: DVec2) -> [f64; 4] {
        let mut over = self.over;
        let base = self.spot.base(&self.xf);
        over[arm] = (base + over[arm]).max(MIN_ARM_MM) + by.dot(ARMS[arm]) - base;
        over[arm] = over[arm].max(MIN_ARM_MM - base);
        over
    }
}

/// Alle gezeichneten Marken der Zeichnung.
pub fn placed_marks(state: &AppState, d: &Drawing, dims: &ResolvedDims) -> Vec<PlacedMark> {
    if d.center_marks.is_empty() {
        return Vec::new();
    }
    let owned = state
        .drawing_ui
        .results_for(d, state.document.model_edit_count());
    let refs: BTreeMap<ViewId, &ViewLines> = owned.iter().map(|(k, l)| (*k, l.as_ref())).collect();
    let mut out = Vec::new();
    for (view, list) in &dims.centers {
        let Some(xf) = view_transform(d, *view, &refs) else {
            continue;
        };
        for (m, spot) in list {
            if let Some(spot) = spot {
                out.push(PlacedMark {
                    id: m.id,
                    view: *view,
                    spot: *spot,
                    over: m.over,
                    xf,
                });
            }
        }
    }
    out
}

/// Setzt eine Marke am getroffenen runden Rand (ein Schritt).
pub fn place_mark(
    state: &mut AppState,
    drawing: DrawingId,
    view: ViewId,
    hit: &Hit,
) -> Result<CenterMarkId, Msg> {
    let d = state.document.drawing(drawing).ok_or_else(no_drawing)?;
    if d.center_marks.len() >= MAX_CENTER_MARKS {
        return Err(crate::msg!(
            "feature-center-marks-max",
            max = MAX_CENTER_MARKS
        ));
    }
    let (geo, spot) = round_reference(state, drawing, view, hit)?;
    let dims = crate::dimension_state::resolve_in(state, drawing);
    let taken = dims.centers.get(&view).is_some_and(|l| {
        l.iter()
            .any(|(_, s)| s.is_some_and(|s| s.center.distance(spot.center) < 1e-6))
    });
    if taken {
        return Err(crate::msg!("center-mark-twice"));
    }
    let mut id = None;
    state
        .document
        .update_drawing(drawing, |d| id = Some(d.add_center_mark(view, geo)))
        .map_err(|e| Msg::Raw(e.to_string()))?;
    id.ok_or_else(views_pending)
}

/// Löscht das Gewählte (ein Schritt).
pub fn delete_picked(state: &mut AppState, drawing: DrawingId) {
    let Some(p) = state.drawing_ui.picked.take() else {
        return;
    };
    let r = state.document.update_drawing(drawing, |d| match p {
        Picked::Mark(m) => {
            d.remove_center_mark(m);
        }
    });
    if let Err(e) = r {
        state.message = Some(e.to_string());
    }
}

/// Zahl der Marken, deren Kreis es nicht mehr gibt.
pub fn lost_marks(dims: &ResolvedDims) -> usize {
    dims.centers
        .values()
        .flatten()
        .filter(|(_, s)| s.is_none())
        .count()
}
