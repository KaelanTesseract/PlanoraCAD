//! Fenster „Verjüngung“ (TP 13 Etappe 4), Felder und Vorgaben wie in Fusion. Es legt an und
//! bearbeitet ([`crate::face_edit_step::show`]); Felder, die zum Typ nicht passen, fehlen.

use crate::extrude_dialog::{Num, labelled_number_row};
use crate::face_edit_step::{Editing, FaceStep, FaceWindow, slot_row};
use crate::face_picks::FaceList;
use crate::msg::Msg;
use crate::offset_face_dialog::faces_text;
use crate::operation_ui::combo;
use crate::plane_dialog::{PlaneClick, SlotValue, base_of_click, describe};
use crate::profile_pick_ui;
use crate::state::{AppState, IncludePick, PickFilter, mesh_locked_hint};
use crate::taper_grip::{Leaning, TaperGripMove, TaperGripSpec, TaperGrips};
use crate::tool_picks::{TOOL_FILTER, ToolPicks, base_mark};
use planora_feature::planes::{PlaneBase, resolve_plane_base};
use planora_feature::{
    AxisEdgeRef, EdgeRef, FacePick, FeatureId, FeatureKind, FieldKey, PartingTool, SplitTool,
    TaperExtent, TaperSpec, TaperType, resolve_edge, taper_chain,
};
use planora_i18n::tr;
use planora_kernel::face_ops::MovingSide;
use planora_kernel::{Edge, Id, Solid};
use planora_math::{DVec3, Frame};
use planora_render::Pick;

/// Auswahlfeld, das die nächsten Klicks bekommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaperSlot {
    Pull,
    Tools,
    Faces,
    Fixed,
}

/// Gewählte Körperkanten; ein zweiter Klick nimmt eine heraus.
#[derive(Clone, Debug, Default, PartialEq)]
struct EdgeList(Vec<EdgeRef>);

impl EdgeList {
    fn find(state: &AppState, r: &EdgeRef) -> Option<(usize, Id<Edge>)> {
        let hit = resolve_edge(&solids(state), r, &state.kernel.tolerance).ok()?;
        Some((hit.body, hit.edge))
    }

    fn click(&mut self, state: &AppState, body: usize, edge: Id<Edge>) -> Result<(), Msg> {
        if state.is_mesh(body) {
            return Err(Msg::Raw(mesh_locked_hint()));
        }
        let before = self.0.len();
        self.0
            .retain(|r| EdgeList::find(state, r) != Some((body, edge)));
        if self.0.len() == before {
            let b = state.bodies.get(body);
            let b = b.ok_or_else(|| crate::msg!("state-body-not-found"))?;
            let r = EdgeRef::from_edge(&b.solid, edge, &state.kernel.tolerance);
            self.0.push(r.map_err(|e| Msg::Raw(e.to_string()))?);
        }
        Ok(())
    }

    fn marks(&self, state: &AppState) -> Vec<IncludePick> {
        let found = self.0.iter().filter_map(|r| EdgeList::find(state, r));
        found.map(|(b, e)| IncludePick::Edge(b, e)).collect()
    }

    fn text(&self, state: &AppState) -> String {
        match self.0.as_slice() {
            [] => tr!("extrude-slot-empty"),
            [one] => edge_name(state, one),
            more => tr!("taper-picked-edges", n = more.len()),
        }
    }
}

fn edge_name(state: &AppState, e: &EdgeRef) -> String {
    describe(state, &SlotValue::Edge(AxisEdgeRef::Body(e.clone())))
}

fn solids(state: &AppState) -> Vec<&Solid> {
    state.bodies.iter().map(|b| b.solid.as_ref()).collect()
}

/// Bezeichnung eines Trennwerkzeugs.
pub fn parting_name(state: &AppState, tool: &PartingTool) -> String {
    match tool {
        PartingTool::Tool(t) => crate::split_info::tool_name(state, t),
        PartingTool::Edge(e) => edge_name(state, e),
    }
}

pub fn extent_name(e: TaperExtent) -> String {
    match e {
        TaperExtent::One => tr!("extrude-direction-one"),
        TaperExtent::Two => tr!("extrude-direction-two"),
        TaperExtent::Symmetric => tr!("extrude-direction-symmetric"),
    }
}

pub fn side_name(s: MovingSide) -> String {
    match s {
        MovingSide::Above => tr!("taper-side-above"),
        MovingSide::Below => tr!("taper-side-below"),
        MovingSide::Both => tr!("taper-side-both"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaperForm {
    /// Typ: Trennfuge statt fester Ebene.
    parting: bool,
    pull: Option<PlaneBase>,
    pub flip: bool,
    pub absolute: bool,
    tools: ToolPicks,
    tool_edges: EdgeList,
    faces: FaceList,
    pub tangent_chain: bool,
    pub sides: TaperExtent,
    /// Trennfugentyp: verschieben statt fixieren.
    pub moving: bool,
    pub side: MovingSide,
    fixed: EdgeList,
    angle: Num,
    angle2: Num,
    active: TaperSlot,
    editing: Option<Editing>,
    error: Option<Msg>,
    /// Beide Winkel vor dem laufenden Zug.
    grip_backup: Option<(Num, Num)>,
}

impl TaperForm {
    fn blank(state: &AppState, faces: FaceList) -> TaperForm {
        let scope = state.document.param_scope();
        TaperForm {
            parting: false,
            pull: None,
            flip: false,
            absolute: false,
            tools: ToolPicks::default(),
            tool_edges: EdgeList::default(),
            faces,
            tangent_chain: true,
            sides: TaperExtent::One,
            moving: false,
            side: MovingSide::Above,
            fixed: EdgeList::default(),
            angle: Num::new(FieldKey::Winkel, 0.0, None, &scope),
            angle2: Num::new(FieldKey::Winkel2, 0.0, None, &scope),
            active: TaperSlot::Pull,
            editing: None,
            error: None,
            grip_backup: None,
        }
    }

    /// Neues Fenster; gewählte Flächen werden übernommen, die Zugrichtung wartet auf den Klick.
    pub fn new_create(state: &mut AppState) -> TaperForm {
        let faces = FaceList::from_selection(state, true);
        TaperForm::blank(state, faces)
    }

    /// Fenster zum Bearbeiten des Schritts `id`.
    pub fn edit(state: &AppState, id: FeatureId) -> Option<TaperForm> {
        let feature = state.document.feature(id)?;
        let FeatureKind::Taper(s) = &feature.kind else {
            return None;
        };
        let scope = state.document.param_scope();
        let mut f = TaperForm::blank(state, FaceList::of(&s.picks));
        let formula = |key| feature.formulas().get(&key).cloned();
        f.angle = Num::new(FieldKey::Winkel, s.angle, formula(FieldKey::Winkel), &scope);
        f.angle2 = Num::new(
            FieldKey::Winkel2,
            s.angle2,
            formula(FieldKey::Winkel2),
            &scope,
        );
        f.pull = Some(s.pull.clone());
        f.flip = s.flip;
        f.tangent_chain = s.tangent_chain;
        f.parting = !matches!(s.kind, TaperType::Plane { .. });
        match &s.kind {
            TaperType::Plane { absolute, sides } => {
                f.absolute = *absolute;
                f.sides = *sides;
            }
            TaperType::Fixed { sides, .. } => f.sides = *sides,
            TaperType::Moving { side, fixed, .. } => {
                f.moving = true;
                f.side = *side;
                f.fixed = EdgeList(fixed.clone());
            }
        }
        let mut tools = Vec::new();
        for t in s.kind.tools() {
            match t {
                PartingTool::Tool(t) => tools.push(t.clone()),
                PartingTool::Edge(e) => f.tool_edges.0.push(e.clone()),
            }
        }
        f.tools = ToolPicks::of(&tools);
        f.active = TaperSlot::Faces;
        f.editing = Editing::of(state, id);
        Some(f)
    }

    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    pub fn active(&self) -> TaperSlot {
        self.active
    }

    pub fn picks(&self) -> Vec<FacePick> {
        self.faces.picks()
    }

    pub fn pull(&self) -> Option<&PlaneBase> {
        self.pull.as_ref()
    }

    pub fn parting(&self) -> bool {
        self.parting
    }

    /// Wählt den Typ; alle Felder behalten ihren Inhalt.
    pub fn set_parting(&mut self, on: bool) {
        self.parting = on;
        self.leave_missing_slot();
        self.error = None;
    }

    pub fn set_moving(&mut self, on: bool) {
        self.moving = on;
        self.leave_missing_slot();
        self.error = None;
    }

    /// Ist das aktive Auswahlfeld verschwunden, gehen die Klicks an die Flächen.
    fn leave_missing_slot(&mut self) {
        let gone = match self.active {
            TaperSlot::Tools => !self.parting,
            TaperSlot::Fixed => !self.parting || !self.moving,
            TaperSlot::Pull | TaperSlot::Faces => false,
        };
        if gone {
            self.active = TaperSlot::Faces;
        }
    }

    /// Setzt den Text eines Winkels (Zahl oder Formel).
    pub fn set_text(&mut self, key: FieldKey, text: &str) -> bool {
        for n in [&mut self.angle, &mut self.angle2] {
            if n.key == key {
                n.text = text.to_string();
                return true;
            }
        }
        false
    }

    /// Der zuletzt gesetzte Winkel in Grad, ohne den Text auszuwerten.
    pub fn value(&self, key: FieldKey) -> f64 {
        let both = [&self.angle, &self.angle2];
        both.iter().find(|n| n.key == key).map_or(0.0, |n| n.value)
    }

    fn shifts(&self) -> bool {
        self.parting && self.moving
    }

    fn two_angles(&self) -> bool {
        !self.shifts() && self.sides == TaperExtent::Two
    }

    fn angle_label(&self) -> String {
        if self.two_angles() {
            tr!("taper-field-angle-1")
        } else {
            tr!("feature-unit-angle")
        }
    }

    fn frame(&self, state: &AppState) -> Option<Frame> {
        let base = self.pull.as_ref()?;
        resolve_plane_base(
            &state.document,
            base,
            &solids(state),
            &state.kernel.tolerance,
        )
        .ok()
    }

    fn click(&mut self, state: &AppState, click: PlaneClick) {
        let body = matches!(click, PlaneClick::View(Pick::Body(_)));
        let done = match (self.active, click) {
            (TaperSlot::Pull, click) => base_of_click(state, click).map(|b| {
                self.pull = Some(b);
                self.active = TaperSlot::Faces;
            }),
            (TaperSlot::Faces, PlaneClick::View(Pick::Face(at))) => {
                self.faces.click(state, at, self.tangent_chain)
            }
            (TaperSlot::Tools, _) if body => Err(crate::msg!("feature-taper-no-body-tool")),
            (TaperSlot::Tools, PlaneClick::View(Pick::Edge(e))) => {
                self.tool_edges.click(state, e.body, e.edge)
            }
            (TaperSlot::Tools, click) => self.tools.click(state, click, false),
            (TaperSlot::Fixed, PlaneClick::View(Pick::Edge(e))) => {
                self.fixed.click(state, e.body, e.edge)
            }
            (TaperSlot::Faces | TaperSlot::Fixed, _) => Ok(()),
        };
        self.error = done.err();
    }

    /// Übernimmt Klick und Zug an den Griffen (die Zahl ersetzt eine Formel); Esc stellt beide
    /// Felder samt Formel zurück.
    fn take_grip(&mut self, state: &mut AppState) {
        let Some(g) = state.taper_grip.as_mut() else {
            return;
        };
        let (cancelled, moved, dragging) = (g.take_cancel(), g.take_move(), g.dragging());
        if cancelled {
            if let Some((a, b)) = self.grip_backup.take() {
                (self.angle, self.angle2) = (a, b);
            }
        } else if let Some(m) = moved {
            let old = (self.angle.clone(), self.angle2.clone());
            let scope = state.document.param_scope();
            match m {
                TaperGripMove::Flip => self.flip = !self.flip,
                TaperGripMove::Angle(v) => self.angle.set_value(v, &scope),
                TaperGripMove::Angle2(v) => self.angle2.set_value(v, &scope),
            }
            if m != TaperGripMove::Flip {
                self.grip_backup.get_or_insert(old);
            }
            self.error = None;
        }
        if !dragging {
            self.grip_backup = None;
        }
    }

    fn grips(&self, state: &AppState) -> Option<TaperGripSpec> {
        let frame = self.frame(state)?;
        let scope = state.document.param_scope();
        let lean = || {
            let (at, normal) = self.faces.anchor()?;
            let across = |a: DVec3, b: DVec3| {
                let c = a - b * a.dot(b);
                // Quer zur Zugrichtung neigt sich nichts.
                (c.length() > 1e-6).then(|| c.normalize())
            };
            // Relativ zählt ab der Fläche, absolut ab der Zugrichtung.
            let (mut up, normal) = if self.absolute && !self.parting {
                (frame.z, across(normal, frame.z)?)
            } else {
                (across(frame.z, normal)?, normal)
            };
            // Nur der Teil gegen die Zugrichtung bekommt den Winkel.
            if self.shifts() && self.side == MovingSide::Below {
                up = -up;
            }
            let second = || Some(self.angle2.read(&scope).ok()?.0);
            Some(Leaning {
                at,
                up,
                normal,
                angle: self.angle.read(&scope).ok()?.0,
                angle2: self.two_angles().then(second).flatten(),
            })
        };
        Some(TaperGripSpec {
            origin: frame.origin,
            pull: frame.z,
            flip: self.flip,
            lean: lean(),
        })
    }

    /// Markierung der Flächen ohne die, die trotz Tangentenkette stehen bleiben.
    fn face_marks(&self, state: &AppState) -> Vec<IncludePick> {
        let marks = self.faces.marks_beside_preview(state);
        let pull = self.frame(state).map_or(DVec3::ZERO, |f| f.z);
        if !self.tangent_chain || pull == DVec3::ZERO {
            return marks;
        }
        let tol = &state.kernel.tolerance;
        let mut keep: Vec<IncludePick> = Vec::new();
        for p in self.faces.picks() {
            let Some((body, b)) = state
                .body_index(p.body)
                .and_then(|i| Some((i, state.bodies.get(i)?)))
            else {
                continue;
            };
            let found = p.faces.iter();
            let found = found.filter_map(|r| {
                Some(
                    planora_feature::resolve_face(&[&b.solid], r, tol)
                        .ok()?
                        .face,
                )
            });
            let faces: Vec<_> = found.collect();
            let all = taper_chain(&b.solid, &faces, true, pull, tol);
            keep.extend(all.into_iter().map(|f| IncludePick::Face(body, f)));
        }
        marks.into_iter().filter(|m| keep.contains(m)).collect()
    }

    fn full_kind(&self) -> Result<TaperType, Msg> {
        if !self.parting {
            return Ok(TaperType::Plane {
                absolute: self.absolute,
                sides: self.sides,
            });
        }
        let tools: Vec<SplitTool> = self.tools.tools().to_vec();
        let mut tools: Vec<_> = tools.into_iter().map(PartingTool::Tool).collect();
        tools.extend(self.tool_edges.0.iter().cloned().map(PartingTool::Edge));
        if tools.is_empty() {
            return Err(crate::msg!("feature-taper-no-tool"));
        }
        Ok(if self.moving {
            TaperType::Moving {
                tools,
                side: self.side,
                fixed: self.fixed.0.clone(),
            }
        } else {
            TaperType::Fixed {
                tools,
                sides: self.sides,
            }
        })
    }

    /// Text des Felds „Trennwerkzeug“.
    fn tools_text(&self, state: &AppState) -> String {
        match (self.tools.tools().len(), self.tool_edges.0.len()) {
            (_, 0) => self.tools.text(state),
            (0, 1) => self.tool_edges.text(state),
            (a, b) => tr!("split-picked-tools", n = a + b),
        }
    }

    /// Auswahlzeile; meldet, ob sie geleert wurde.
    fn slot(
        &mut self,
        ui: &mut egui::Ui,
        slot: TaperSlot,
        label: (String, String),
        text: String,
        filled: bool,
    ) -> bool {
        let clicks = slot_row(ui, label, self.active == slot, text, filled);
        if clicks.chosen {
            self.active = slot;
        }
        if clicks.cleared {
            self.error = None;
        }
        clicks.cleared
    }
}

impl FaceWindow for TaperForm {
    const KEY: &'static str = "taper";

    fn editing(&self) -> Option<&Editing> {
        self.editing.as_ref()
    }

    fn own_title(&self) -> String {
        tr!("feature-label-taper")
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step(&self, state: &AppState) -> Result<FaceStep, Msg> {
        let pull = self.pull.clone();
        let pull = pull.ok_or_else(|| crate::msg!("taper-pick-pull"))?;
        if self.faces.is_empty() {
            return Err(crate::msg!("taper-pick-faces"));
        }
        let kind = self.full_kind()?;
        let scope = state.document.param_scope();
        let (angle, first) = self.angle.read_as(&self.angle_label(), &scope)?;
        let (angle2, second) = if self.two_angles() {
            self.angle2.read(&scope)?
        } else {
            (self.angle2.value, None)
        };
        let formulas = [(FieldKey::Winkel, first), (FieldKey::Winkel2, second)];
        let formulas = formulas.into_iter().filter_map(|(k, f)| Some((k, f?)));
        Ok(FaceStep {
            repicked: Vec::new(),
            kind: FeatureKind::Taper(TaperSpec {
                picks: self.faces.picks(),
                tangent_chain: self.tangent_chain,
                pull,
                flip: self.flip,
                kind,
                angle,
                angle2,
            }),
            formulas: formulas.collect(),
            existing: None,
        })
    }

    fn take_input(&mut self, state: &mut AppState) {
        if let Some(click) = profile_pick_ui::take_view_click(state) {
            self.click(state, click);
        }
        if profile_pick_ui::take_missed_click(state) {
            self.error = None;
        }
        self.take_grip(state);
    }

    fn publish(&mut self, state: &mut AppState) {
        self.faces.refresh(state, self.tangent_chain);
        let filter = match self.active {
            TaperSlot::Pull => PickFilter::BASES,
            TaperSlot::Tools => PickFilter {
                edges: true,
                ..TOOL_FILTER
            },
            TaperSlot::Faces => PickFilter::FACES,
            TaperSlot::Fixed => PickFilter {
                edges: true,
                faces: false,
                ..PickFilter::FACES
            },
        };
        profile_pick_ui::publish_filter(state, filter);
        let mut marks = self.face_marks(state);
        marks.extend(self.pull.as_ref().and_then(|b| base_mark(state, b)));
        if self.parting {
            marks.extend(self.tools.marks(state));
            marks.extend(self.tool_edges.marks(state));
        }
        if self.shifts() {
            marks.extend(self.fixed.marks(state));
        }
        state.set_dialog_marks(marks);
        let spec = self.grips(state);
        state.extrude_grip = None;
        state.taper_grip = spec.map(|s| TaperGrips::follow(state.taper_grip, s));
    }

    fn rows(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppState,
        errors: &mut Vec<String>,
        field_enter: &mut bool,
    ) {
        ui.label(tr!("taper-field-type"))
            .on_hover_text(tr!("taper-tip-type"));
        let types = [
            (false, tr!("taper-type-plane")),
            (true, tr!("taper-type-parting")),
        ];
        let mut parting = self.parting;
        if combo(ui, "taper-type", &mut parting, &types) {
            self.set_parting(parting);
        }
        ui.end_row();

        let text = self.pull.as_ref().map_or_else(
            || tr!("extrude-slot-empty"),
            |b| describe(state, &SlotValue::Base(b.clone())),
        );
        let label = (tr!("taper-field-pull"), tr!("taper-tip-pull"));
        let filled = self.pull.is_some();
        if self.slot(ui, TaperSlot::Pull, label, text, filled) {
            self.pull = None;
        }
        ui.label(tr!("taper-flip"))
            .on_hover_text(tr!("taper-tip-flip"));
        ui.checkbox(&mut self.flip, "");
        ui.end_row();

        if self.parting {
            let label = (tr!("taper-field-tool"), tr!("taper-tip-tool"));
            let text = self.tools_text(state);
            let filled = !self.tools.is_empty() || !self.tool_edges.0.is_empty();
            if self.slot(ui, TaperSlot::Tools, label, text, filled) {
                self.tools.clear();
                self.tool_edges.0.clear();
            }
        } else {
            ui.label(tr!("taper-field-mode"))
                .on_hover_text(tr!("taper-tip-mode"));
            let modes = [
                (false, tr!("taper-mode-relative")),
                (true, tr!("taper-mode-absolute")),
            ];
            combo(ui, "taper-mode", &mut self.absolute, &modes);
            ui.end_row();
        }

        let label = (tr!("props-faces"), tr!("taper-tip-faces"));
        let (text, filled) = (faces_text(self.faces.len()), !self.faces.is_empty());
        if self.slot(ui, TaperSlot::Faces, label, text, filled) {
            self.faces.clear();
        }
        ui.label(tr!("props-tangent-chain"))
            .on_hover_text(tr!("shell-tip-chain"));
        ui.checkbox(&mut self.tangent_chain, "");
        ui.end_row();

        if self.parting {
            ui.label(tr!("taper-field-parting"))
                .on_hover_text(tr!("taper-tip-parting"));
            let kinds = [
                (false, tr!("taper-parting-fixed")),
                (true, tr!("taper-parting-moving")),
            ];
            let mut moving = self.moving;
            if combo(ui, "taper-parting", &mut moving, &kinds) {
                self.set_moving(moving);
            }
            ui.end_row();
        }
        if self.shifts() {
            ui.label(tr!("taper-field-side"))
                .on_hover_text(tr!("taper-tip-side"));
            let sides = [MovingSide::Above, MovingSide::Below, MovingSide::Both];
            combo(
                ui,
                "taper-side",
                &mut self.side,
                &sides.map(|s| (s, side_name(s))),
            );
            ui.end_row();
            let label = (tr!("taper-field-fixed"), tr!("taper-tip-fixed"));
            let (text, filled) = (self.fixed.text(state), !self.fixed.0.is_empty());
            if self.slot(ui, TaperSlot::Fixed, label, text, filled) {
                self.fixed.0.clear();
            }
        } else {
            ui.label(tr!("taper-field-sides"))
                .on_hover_text(tr!("taper-tip-sides"));
            let sides = [TaperExtent::One, TaperExtent::Two, TaperExtent::Symmetric];
            combo(
                ui,
                "taper-sides",
                &mut self.sides,
                &sides.map(|s| (s, extent_name(s))),
            );
            ui.end_row();
        }

        let scope = state.document.param_scope();
        let label = self.angle_label();
        labelled_number_row(ui, &label, &mut self.angle, &scope, errors, field_enter)
            .on_hover_text(tr!("taper-tip-angle"));
        if self.two_angles() {
            let label = tr!("revolve-field-angle-2");
            labelled_number_row(ui, &label, &mut self.angle2, &scope, errors, field_enter)
                .on_hover_text(tr!("taper-tip-angle-2"));
        }
    }
}
