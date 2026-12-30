//! Fenster „Ausrichten“ (TP 9 E2, Messung O14 bis O18): „Von“ wählt den bewegten Körper und die
//! Stelle an ihm, „Nach“ das Ziel. „Umkehren“ dreht um 180°, „Winkel“ je Klick um −90° (nur Punkt
//! auf Punkt und Fangpunkt auf Fangpunkt).
//!
//! Was ein Klick in der Ansicht wählt, bestimmt die Rangfolge F9 ([`view_input`]): Ecke, Kante,
//! angezeigter Fangpunkt der Fläche, Fläche. Hervorgehoben ist immer genau das, was der Klick
//! nähme. Alle Klicks gelten der Lage im Dokument, auch solange die Vorschau den Körper woanders
//! zeigt.
//!
//! Die Vorschau ist eine Matrix beim Zeichnen ([`AppState::move_preview`], wie bei
//! „Verschieben/Kopieren“); erst „OK“ ändert das Dokument, als ein Rückgängig-Schritt.

use std::collections::HashSet;
use std::sync::Arc;

use glam::Vec2;
use planora_feature::planes::PointRef;
use planora_feature::{
    AlignRef, BodyMove, BodyRef, CurveAt, FaceAt, FeatureId, FeatureKind, Formulas, Motion,
    SnapRef, align_frame, angle_allowed, check_align_sides,
};
use planora_i18n::tr;
use planora_kernel::{Curve, Edge, Id, Solid, Surface, Vertex};
use planora_math::DMat4;
use planora_render::Pick;

use crate::browser::error_color;
use crate::dialog::{Dialog, DialogSize};
use crate::keymap::Action;
use crate::move_dialog::{MovePreview, moves};
use crate::msg::Msg;
use crate::plane_dialog::{
    PlaneClick, PlanePick, SlotKind, SlotValue, describe, extra_choice, solids,
};
use crate::snap_pick::{
    SnapHit, SnapPick, face_snap_at, on_ucs_center, only_too_late, snap_candidates,
};
use crate::state::{AppState, PickFilter};
use crate::step_edit::{StepEdit, StepWindow as _, any_later, body_lost};
use crate::ucs_dialog::describe_snap;

/// Fangweite für Ecken, Kanten und Fangpunkte in Bildpunkten (F9).
pub const ALIGN_CATCH_PX: f32 = 8.0;

/// Die Auswahlfelder des Fensters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlignSlot {
    /// „Von“: die Stelle am bewegten Körper.
    From,
    /// „Nach“: das Ziel.
    To,
}

impl AlignSlot {
    fn label(self) -> String {
        match self {
            AlignSlot::From => tr!("align-slot-from"),
            AlignSlot::To => tr!("align-slot-to"),
        }
    }
}

/// Was unter dem Zeiger liegt.
#[derive(Clone, Debug)]
struct Spot {
    pick: Pick,
    /// Der getroffene Fangpunkt der Fläche `pick`; er geht ihr vor.
    snap: Option<SnapHit>,
    /// Fangpunkte, die die Ansicht dazu zeigt.
    shown: Arc<[SnapHit]>,
    /// `snap` gilt für das ganze `pick`, nicht nur neben dem Punkt.
    whole: bool,
}

/// Eine Auswahl und der Körper, an dem sie liegt (`None`: Ursprung, Skizzen- und
/// Konstruktionspunkte).
type Choice = (Option<BodyRef>, AlignRef);

/// Wozu das gemerkte Ergebnis für die Stelle unter dem Zeiger gilt.
#[derive(Clone, Debug, PartialEq)]
struct HoverKey {
    slot: AlignSlot,
    pick: Pick,
    snap: Option<SnapRef>,
    moved: Vec<BodyRef>,
    edits: u64,
    bodies: u64,
}

/// Offenes Fenster „Ausrichten“.
#[derive(Clone, Debug)]
pub struct AlignDialog {
    /// `None` beim Anlegen.
    editing: Option<StepEdit>,
    /// Die bewegten Körper: der von „Von“.
    bodies: Vec<BodyRef>,
    from: Option<AlignRef>,
    to: Option<AlignRef>,
    flip: bool,
    quarter_turns: u8,
    /// Feld, das den nächsten Klick bekommt.
    active: AlignSlot,
    error: Option<Msg>,
    /// Ergebnis der letzten Vorschau ([`AlignDialog::sync`]); `None` vor dem ersten Bild.
    previewed: Option<Result<DMat4, Msg>>,
    /// Zuletzt geprüfte Stelle unter dem Zeiger.
    hovered: Option<(HoverKey, Result<Choice, Msg>)>,
}

/// Was ein Klick bei `pos` im Rechteck `rect` der Ansicht für „Von“ wählt: der Körper und die
/// Stelle an ihm, nach der Rangfolge F9.
pub fn align_pick(
    state: &AppState,
    rect: egui::Rect,
    pos: egui::Pos2,
) -> Option<(BodyRef, AlignRef)> {
    let (cursor, viewport) = in_view(rect, pos);
    let spot = spot_at(state, cursor, viewport, AlignSlot::From)?;
    let (body, at) = choice_of(state, spot.pick, spot.snap.as_ref()).ok()?;
    Some((body?, at))
}

/// Zeiger und Größe der Ansicht in logischen Punkten.
pub(crate) fn in_view(rect: egui::Rect, pos: egui::Pos2) -> (Vec2, Vec2) {
    (
        Vec2::new(pos.x - rect.left(), pos.y - rect.top()),
        Vec2::new(rect.width(), rect.height()),
    )
}

/// Die Stelle unter dem Zeiger (F9). „Nach“ nimmt vor den Kanten auch Punkte ohne Körper.
fn spot_at(state: &AppState, cursor: Vec2, viewport: Vec2, slot: AlignSlot) -> Option<Spot> {
    let find = |filter| {
        state
            .pick_within(state.camera(), cursor, viewport, filter, ALIGN_CATCH_PX)
            .map(|(pick, _)| pick)
    };
    let free = slot == AlignSlot::To;
    let mut points = PickFilter {
        edges: false,
        faces: false,
        points: free,
        ucs: free,
        sketch_points: free,
        ..PickFilter::POINTS
    };
    let point = loop {
        // Jede Runde schaltet eine Art ab: Die Schleife endet.
        match find(points) {
            Some(Pick::Vertex { body, edge, end }) if is_seam(state, body, edge, end) => {
                points.vertices = false;
            }
            Some(Pick::Ucs(id)) if !on_ucs_center(state, id, cursor, viewport) => {
                points.ucs = false;
            }
            found => break found,
        }
    };
    if let Some(pick) = point {
        let shown = snap_candidates(state, &pick).into();
        return Some(Spot {
            pick,
            snap: None,
            shown,
            whole: false,
        });
    }
    let pick = find(PickFilter::GEOMETRY)?;
    let mut spot = Spot {
        pick,
        snap: None,
        shown: Default::default(),
        whole: false,
    };
    match &pick {
        Pick::Face(f) if !is_free_form(state, *f) => {
            (spot.shown, spot.snap) = face_snap_at(state, *f, cursor, viewport, ALIGN_CATCH_PX);
        }
        Pick::Edge(e) if is_ellipse(state, e.body, e.edge) => {
            spot.shown = snap_candidates(state, &pick).into();
        }
        _ => {}
    }
    if spot.snap.is_none() {
        spot.snap = only_snap(state, &pick);
        spot.whole = spot.snap.is_some();
    }
    Some(spot)
}

/// Kugel, Ring und ovale Kante haben wie in Fusion einen einzigen Fangpunkt, ihre Mitte: Er gilt,
/// wo immer man sie anklickt (T-B21). Ein Ellipsenbogen hat keine Mitte.
fn only_snap(state: &AppState, pick: &Pick) -> Option<SnapHit> {
    let round = match pick {
        Pick::Face(f) => matches!(
            surface_of(state, *f),
            Some(Surface::Sphere { .. } | Surface::Torus { .. })
        ),
        Pick::Edge(e) => is_ellipse(state, e.body, e.edge),
        _ => false,
    };
    if !round {
        return None;
    }
    let hits = snap_candidates(state, pick);
    <[SnapHit; 1]>::try_from(hits).ok().map(|[hit]| hit)
}

fn surface_of(state: &AppState, f: planora_render::FaceRef) -> Option<&Surface> {
    let body = state.bodies.get(f.body)?;
    Some(&body.solid.faces.get(f.face)?.surface)
}

/// Eine Freiformfläche hat wie in Fusion keinen Fangpunkt (T-B21).
fn is_free_form(state: &AppState, f: planora_render::FaceRef) -> bool {
    matches!(surface_of(state, f), Some(Surface::Nurbs(_)))
}

fn is_ellipse(state: &AppState, body: usize, edge: Id<Edge>) -> bool {
    let edge = state.bodies.get(body).and_then(|b| b.solid.edges.get(edge));
    edge.is_some_and(|e| matches!(e.curve, Curve::Ellipse { .. }))
}

/// Die Nähte eines Körpers: Punkte, an denen eine geschlossene Kante (Kreis, Ellipse) beginnt und
/// endet.
pub(crate) fn seams(solid: &Solid) -> HashSet<Id<Vertex>> {
    let closed = solid.edges.iter().filter(|(_, e)| e.start == e.end);
    closed.map(|(_, e)| e.start).collect()
}

/// Ist das Ende der Kante nur die Naht einer geschlossenen Kante und keine Ecke?
fn is_seam(state: &AppState, body: usize, edge: Id<Edge>, end: bool) -> bool {
    let Some(solid) = state.bodies.get(body).map(|b| &b.solid) else {
        return false;
    };
    let Some(e) = solid.edges.get(edge) else {
        return false;
    };
    seams(solid).contains(if end { &e.end } else { &e.start })
}

/// Der Bezug zu `pick`; `snap` ist der getroffene Fangpunkt dieser Fläche. Sonst sagt die Meldung,
/// warum sich hier nicht ausrichten lässt.
fn choice_of(state: &AppState, pick: Pick, snap: Option<&SnapHit>) -> Result<Choice, Msg> {
    let raw = |e: planora_feature::FeatureError| Msg::Raw(e.to_string());
    let tol = &state.kernel.tolerance;
    let body = crate::state::pick_body_of(pick);
    if body.is_some_and(|j| state.is_mesh(j)) {
        return Err(crate::msg!("state-mesh-locked"));
    }
    let on = body.and_then(|j| state.bodies.get(j));
    let source = on.map(|b| b.source);
    let only = snap.is_none().then(|| only_snap(state, &pick)).flatten();
    let snap = snap.or(only.as_ref());
    let at = match (pick, on) {
        (Pick::Face(f), Some(b)) => match snap {
            Some(hit) => snap_choice(&hit.snap),
            None => {
                let face = planora_feature::FaceRef::from_face(&b.solid, f.face, tol);
                AlignRef::Face(face.map_err(raw)?)
            }
        },
        (Pick::Edge(e), Some(b)) => match snap {
            Some(hit) => snap_choice(&hit.snap),
            None => {
                let edge = planora_feature::EdgeRef::from_edge(&b.solid, e.edge, tol);
                AlignRef::Edge(edge.map_err(raw)?)
            }
        },
        _ => {
            // Ecke, Skizzenpunkt, Konstruktionspunkt, Ursprung eines BKS: der eine Fangpunkt.
            let hit = snap_candidates(state, &pick).into_iter().next();
            match hit.map(|h| h.snap) {
                Some(SnapRef::Point(p)) => AlignRef::Point(p),
                None if only_too_late(state, state.construct_editing, &pick) => {
                    return Err(crate::msg!("align-later-geometry"));
                }
                _ => return Err(crate::msg!("align-error-pick")),
            }
        }
    };
    Ok((source, at))
}

/// Ein Fangpunkt einer Fläche; an einer Ecke ist es die Ecke (F9).
pub(crate) fn snap_choice(snap: &SnapRef) -> AlignRef {
    if let SnapRef::Face {
        at: FaceAt::OnEdge { edge, at },
        ..
    } = snap
        && let CurveAt::Start | CurveAt::End = at
    {
        return AlignRef::Point(PointRef::EdgeEnd {
            edge: edge.clone(),
            end: matches!(at, CurveAt::End),
        });
    }
    AlignRef::Snap(snap.clone())
}

/// Text eines gefüllten Felds.
fn describe_choice(state: &AppState, r: &AlignRef) -> String {
    let value = match r {
        AlignRef::Point(p) => SlotValue::Point(p.clone()),
        AlignRef::Edge(e) => SlotValue::Edge(planora_feature::axes::AxisEdgeRef::Body(e.clone())),
        AlignRef::Face(f) => SlotValue::Face(f.clone()),
        AlignRef::Snap(s) => return describe_snap(state, s),
    };
    describe(state, &value)
}

impl AlignDialog {
    /// Neues Fenster. Ist genau eine Fläche, Kante oder Ecke gewählt, füllt sie „Von“; ein ganzer
    /// Körper sagt nicht, an welcher Stelle, und bleibt außen vor.
    pub fn new(state: &AppState) -> AlignDialog {
        let mut d = AlignDialog::empty();
        if let [pick] = state.selection.items()
            && let Ok(choice) = choice_of(state, *pick, None)
        {
            let _ = d.take(state, choice);
        }
        d
    }

    fn empty() -> AlignDialog {
        AlignDialog {
            editing: None,
            bodies: Vec::new(),
            from: None,
            to: None,
            flip: false,
            quarter_turns: 0,
            active: AlignSlot::From,
            error: None,
            previewed: None,
            hovered: None,
        }
    }

    /// Fenster „Bearbeiten“ für den Schritt „Ausrichten“ `id`; `None` für andere Schritte. Die
    /// Ansicht muss den Stand direkt vor dem Schritt zeigen ([`AppState::begin_edit_marker`]).
    pub fn edit(state: &AppState, id: FeatureId) -> Option<AlignDialog> {
        let f = state.document.feature(id)?;
        let FeatureKind::MoveBodies(m) = &f.kind else {
            return None;
        };
        let Motion::Align {
            from,
            to,
            flip,
            quarter_turns,
        } = m.motion.clone()
        else {
            return None;
        };
        let mut d = AlignDialog {
            editing: Some(StepEdit::new(f)),
            bodies: m.bodies.clone(),
            from: Some(from),
            to: Some(to),
            flip,
            quarter_turns,
            ..AlignDialog::empty()
        };
        // Ein verlorener Bezug wartet gleich auf die neue Wahl.
        let body_gone = d.lost_body(state).is_some();
        d.active = match d.lost_slot(state) {
            _ if body_gone => AlignSlot::From,
            Some((slot, _)) => slot,
            None => AlignSlot::To,
        };
        Some(d)
    }

    /// Titel des Fensters.
    pub fn title(&self) -> String {
        match &self.editing {
            Some(e) => tr!("edit-title", name = e.name.as_str()),
            None => Action::Align.label(),
        }
    }

    /// Der bearbeitete Schritt (`None` beim Anlegen).
    pub fn editing(&self) -> Option<FeatureId> {
        self.editing.as_ref().map(|e| e.id)
    }

    /// Die bewegten Körper; leer, solange „Von“ leer ist.
    pub fn bodies(&self) -> &[BodyRef] {
        &self.bodies
    }

    pub fn from(&self) -> Option<&AlignRef> {
        self.from.as_ref()
    }

    pub fn to(&self) -> Option<&AlignRef> {
        self.to.as_ref()
    }

    pub fn active(&self) -> AlignSlot {
        self.active
    }

    /// Macht das Feld `slot` aktiv: Der nächste Klick ersetzt seinen Inhalt.
    pub fn activate(&mut self, slot: AlignSlot) {
        self.active = slot;
        self.error = None;
    }

    /// Letzte Meldung zu einem Klick oder „OK“.
    pub fn error(&self) -> Option<String> {
        self.error.as_ref().map(Msg::text)
    }

    /// „Umkehren“.
    pub fn toggle_flip(&mut self) {
        self.flip = !self.flip;
        self.error = None;
    }

    /// „Winkel“: eine Vierteldrehung weiter.
    pub fn turn(&mut self) {
        self.quarter_turns = (self.quarter_turns + 1) % 4;
        self.error = None;
    }

    /// Gibt es „Winkel“ für das gewählte Paar (O14)?
    pub fn angle_shown(&self, state: &AppState) -> bool {
        self.angle_of_pair(state) == Some(true)
    }

    /// Wie [`AlignDialog::angle_shown`]; `None`, solange eine der beiden Stellen fehlt oder sich
    /// ihre Lage nicht bestimmen lässt.
    fn angle_of_pair(&self, state: &AppState) -> Option<bool> {
        let (solids, tol) = (solids(state), &state.kernel.tolerance);
        let kind = |r: &Option<AlignRef>| {
            let frame = align_frame(&state.document, r.as_ref()?, &solids, tol);
            frame.ok().map(|f| f.kind)
        };
        Some(angle_allowed(kind(&self.from)?, kind(&self.to)?))
    }

    /// Nimmt einen Klick für das aktive Feld. Ein unpassender lässt es, wie es ist, und
    /// hinterlässt eine Meldung. `true`, wenn sich das Feld geändert hat.
    pub fn take_click(&mut self, state: &AppState, click: PlaneClick) -> bool {
        let choice = match click {
            PlaneClick::View(pick) => choice_of(state, pick, None),
            PlaneClick::Standard(_) => Err(crate::msg!("align-error-pick")),
        };
        self.take_or_say(state, choice)
    }

    /// Wie [`AlignDialog::take_click`] mit dem fertigen Bezug `at` am Körper `body`.
    pub fn take_pick(&mut self, state: &AppState, body: Option<BodyRef>, at: AlignRef) -> bool {
        self.take_or_say(state, Ok((body, at)))
    }

    /// Nimmt den Ursprung in das aktive Feld.
    pub fn take_origin(&mut self, state: &AppState) -> bool {
        self.take_pick(state, None, AlignRef::Point(PointRef::Origin))
    }

    fn take_or_say(&mut self, state: &AppState, choice: Result<Choice, Msg>) -> bool {
        match choice.and_then(|c| self.take(state, c)) {
            Ok(()) => true,
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Passt `choice` in das aktive Feld?
    fn check(&self, state: &AppState, (body, at): &Choice) -> Result<(), Msg> {
        match (self.active, body) {
            (AlignSlot::From, None) => return Err(crate::msg!("align-error-from-no-body")),
            (AlignSlot::To, Some(b)) if self.bodies.contains(b) => {
                return Err(crate::msg!("align-error-to-same-body"));
            }
            _ => {}
        }
        let motion = Motion::Align {
            from: at.clone(),
            to: at.clone(),
            flip: false,
            quarter_turns: 0,
        };
        if any_later(state, self.editing.as_ref(), &motion.dependencies()) {
            return Err(crate::msg!("align-later-geometry"));
        }
        frame_error(state, at).map_or(Ok(()), Err)
    }

    fn take(&mut self, state: &AppState, choice: Choice) -> Result<(), Msg> {
        self.check(state, &choice)?;
        self.error = None;
        let (body, at) = choice;
        match (self.active, body) {
            (AlignSlot::From, Some(body)) => {
                if !self.bodies.contains(&body) {
                    self.bodies = vec![body];
                }
                if let Some(e) = &mut self.editing {
                    e.repick(body);
                }
                self.from = Some(at);
                // „Nach“ am selben Körper ginge mit: Es wartet auf eine neue Wahl.
                if self
                    .to
                    .as_ref()
                    .is_some_and(|to| self.moves_along(state, to))
                {
                    self.to = None;
                    self.error = Some(crate::msg!("align-to-cleared"));
                }
            }
            _ => self.to = Some(at),
        }
        // Weiter zum leeren Feld; sind beide voll, ersetzt der nächste Klick dasselbe Feld.
        if self.from.is_none() {
            self.active = AlignSlot::From;
        } else if self.to.is_none() {
            self.active = AlignSlot::To;
        } else if self.angle_of_pair(state) == Some(false) {
            // Ist eine Stelle verloren, bleibt „Winkel“ für die nächste Wahl stehen.
            self.quarter_turns = 0;
        }
        Ok(())
    }

    /// Plätze der bewegten Körper unter [`solids`].
    fn moved(&self, state: &AppState) -> Vec<usize> {
        let solid = (0..state.bodies.len()).filter(|j| !state.is_mesh(*j));
        let sources = solid.map(|j| state.bodies[j].source).enumerate();
        sources
            .filter(|(_, r)| self.bodies.contains(r))
            .map(|(i, _)| i)
            .collect()
    }

    /// Liegt `r` an einem bewegten Körper?
    fn moves_along(&self, state: &AppState, r: &AlignRef) -> bool {
        let origin = AlignRef::Point(PointRef::Origin);
        let tol = &state.kernel.tolerance;
        check_align_sides(r, &origin, &solids(state), &self.moved(state), tol).is_ok()
    }

    /// Die Bewegung des Schritts; `None`, solange ein Feld leer ist.
    pub fn motion(&self) -> Option<Motion> {
        Some(Motion::Align {
            from: self.from.clone()?,
            to: self.to.clone()?,
            flip: self.flip,
            quarter_turns: self.quarter_turns,
        })
    }

    /// Ein bewegter Körper, den es nicht mehr gibt.
    fn lost_body(&self, state: &AppState) -> Option<BodyRef> {
        let mut bodies = self.bodies.iter().copied();
        bodies.find(|b| body_lost(state, self.editing.as_ref(), *b))
    }

    /// Das erste gefüllte Feld, dessen Bezug sich nicht (mehr) bestimmen lässt, und der Grund.
    fn lost_slot(&self, state: &AppState) -> Option<(AlignSlot, Msg)> {
        let fields = [(AlignSlot::From, &self.from), (AlignSlot::To, &self.to)];
        fields
            .into_iter()
            .find_map(|(slot, r)| Some((slot, frame_error(state, r.as_ref()?)?)))
    }

    /// Die Bewegung als Matrix, rein berechnet (das Dokument bleibt unverändert).
    pub fn preview(&self, state: &AppState) -> Result<DMat4, Msg> {
        if let Some(b) = self.lost_body(state) {
            let name = state.body_ref_name(b);
            return Err(crate::msg!("move-error-body-missing", name = name));
        }
        if let Some((slot, error)) = self.lost_slot(state) {
            return Err(crate::msg!(
                "align-reference-lost",
                what = slot.label(),
                error = error.text()
            ));
        }
        let empty = |slot: AlignSlot| crate::msg!("move-slot-empty", what = slot.label());
        let from = self.from.as_ref().ok_or_else(|| empty(AlignSlot::From))?;
        let to = self.to.as_ref().ok_or_else(|| empty(AlignSlot::To))?;
        let motion = self.motion().ok_or_else(|| empty(AlignSlot::To))?;
        let (solids, tol) = (solids(state), &state.kernel.tolerance);
        check_align_sides(from, to, &solids, &self.moved(state), tol)
            .and_then(|()| motion.matrix(&state.document, &solids, tol))
            .map_err(|e| Msg::Raw(e.to_string()))
    }

    /// Geht „OK“? Auch ohne sichtbare Bewegung: Der Schritt hält den Körper am Ziel (O15).
    pub fn ready(&self, state: &AppState) -> bool {
        !self.bodies.is_empty() && self.preview(state).is_ok()
    }

    /// „OK“: ein Schritt „Ausrichten“, ein Rückgängig-Schritt. Beim Bearbeiten ändert es den
    /// Schritt an seiner Stelle; unverändert schreibt es nichts. Geht etwas schief, bleibt das
    /// Dokument unverändert und die Meldung steht im Fenster. Liefert die Körper danach.
    pub fn ok(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, String> {
        let result = self.ok_msg(state);
        if let Err(e) = &result {
            state.message = Some(e.text());
            self.error = Some(e.clone());
        }
        result.map_err(|m| m.text())
    }

    fn ok_msg(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, Msg> {
        if let Some(e) = &self.editing {
            e.check_version(state)?;
        }
        self.preview(state)?;
        let motion = self.motion();
        let motion = motion.ok_or_else(|| crate::msg!("move-error-no-body"))?;
        let bodies = self.bodies.clone();
        let Some(step) = &mut self.editing else {
            let motion = Some((motion, Formulas::new()));
            return state
                .copy_and_move(&bodies, false, motion)
                .map_err(Msg::Raw);
        };
        let count = bodies.len();
        let new = BodyMove { bodies, motion };
        if !step.unchanged(state, new.clone(), &Formulas::new()) {
            step.apply(state, new, Formulas::new())?;
        }
        Ok(step.finish(state, count))
    }

    /// Holt einen Klick des Browsers ab, gibt den Wahlmodus und die Vorschau weiter und liefert
    /// die Bewegung (oder warum es keine gibt). Klicks der Ansicht nimmt [`view_input`].
    pub fn sync(&mut self, state: &mut AppState) -> Result<DMat4, Msg> {
        state.construct_editing = self.editing();
        // Ohne seinen Körper gilt „Von“ nicht mehr. Beim Bearbeiten bleibt es stehen und sperrt
        // „OK“: Der Schritt soll den Körper nicht still verlieren.
        if self.editing.is_none() && self.lost_body(state).is_some() {
            self.bodies.clear();
            self.from = None;
            self.active = AlignSlot::From;
        }
        if let Some(click) = state.plane_pick.as_mut().and_then(|p| p.clicked.take()) {
            self.take_click(state, click);
        }
        state.plane_pick = Some(PlanePick {
            // Für den Browser: Punkte füllen ein Feld, Achsen und Ebenen nennen den Grund.
            filter: PickFilter {
                axes: true,
                planes: true,
                points: true,
                ..PickFilter::POINTS
            },
            clicked: None,
            hit: None,
            missed: false,
            preview: None,
            axis_preview: None,
            grip: None,
            second: None,
            point_preview: None,
        });
        state.show_chosen_bodies(&self.bodies);
        let result = self.preview(state);
        let matrix = result.as_ref().ok().filter(|m| moves(m));
        state.move_preview = matrix.map(|matrix| MovePreview {
            keep_original: false,
            bodies: self.bodies.clone(),
            matrix: *matrix,
        });
        self.previewed = Some(result.clone());
        result
    }

    /// Beendet Auswahl und Vorschau (Fenster geschlossen).
    pub fn finish(state: &mut AppState) {
        crate::move_dialog::MoveDialog::finish(state);
    }

    /// Prüft die Stelle unter dem Zeiger für das aktive Feld; gerechnet wird nur, wenn sie, das
    /// Feld oder das Dokument sich ändert.
    fn check_spot(&mut self, state: &AppState, spot: &Spot) -> Result<Choice, Msg> {
        let key = HoverKey {
            slot: self.active,
            pick: spot.pick,
            snap: spot.snap.as_ref().map(|h| h.snap.clone()),
            moved: self.bodies.clone(),
            edits: state.document.edit_count(),
            bodies: state.bodies_revision,
        };
        if let Some((known, result)) = &self.hovered
            && *known == key
        {
            return result.clone();
        }
        let result = choice_of(state, spot.pick, spot.snap.as_ref())
            .and_then(|c| self.check(state, &c).map(|()| c));
        self.hovered = Some((key, result.clone()));
        result
    }

    /// Zeigt das Fenster; `true`, solange es offen bleiben soll.
    pub fn show(&mut self, ctx: &egui::Context, state: &mut AppState) -> bool {
        if self.poll(state) {
            AlignDialog::finish(state);
            return false;
        }
        // Rechnet der Schritt noch, ist das Fenster gesperrt ([`crate::background`]).
        let busy = crate::background::running(state);
        let before = state.move_preview.clone();
        if !busy {
            let _ = self.sync(state);
        }
        crate::move_dialog::request_preview_frame(ctx, state, before.as_ref());
        let mut open = true;
        let (mut ok, mut cancel) = (false, false);
        Dialog::new(self.title(), DialogSize::Normal)
            .dock_key("align")
            // Eine Kennung für Anlegen und Bearbeiten: Das Fenster öffnet dort, wo es zuletzt stand.
            .id(egui::Id::unique("align_dialog"))
            .open(&mut open)
            .show(ctx, |ui| {
                if busy {
                    ui.disable();
                }
                // Abgedockt kann die Closure mehrmals je Bild laufen: Ergebnisse neu sammeln.
                ok = false;
                cancel = false;
                let mut keys = crate::dialog_enter::begin(ui);
                self.rows(ui, state);
                let ready = self.ready(state);
                ui.add_space(6.0);
                crate::dialog::button_row(ui, |ui| {
                    let button = egui::Button::new(tr!("common-ok"));
                    let button = ui.add_enabled(ready, button);
                    ok = button.clicked();
                    keys.footer(&button);
                    let button = ui.button(tr!("common-cancel"));
                    cancel = button.clicked();
                    keys.footer(&button);
                });
                // Esc bricht ab, Enter übernimmt (wie Fusion).
                let (enter, esc) = keys.finish(ui, ready);
                ok |= enter;
                cancel |= esc;
            });
        if busy && open {
            if cancel {
                crate::background::cancel(state);
            }
            return true;
        }
        let keep = if ok {
            !self.run(state)
        } else {
            let editing = self.editing();
            open && !cancel && editing.is_none_or(|id| state.document.feature(id).is_some())
        };
        if !keep {
            AlignDialog::finish(state);
        }
        keep
    }

    fn rows(&mut self, ui: &mut egui::Ui, state: &AppState) {
        egui::Grid::new("align_fields")
            .num_columns(2)
            .show(ui, |ui| {
                for slot in [AlignSlot::From, AlignSlot::To] {
                    self.slot_row(ui, state, slot);
                    ui.end_row();
                }
                let both = self.from.is_some() && self.to.is_some();
                ui.label(tr!("align-flip"));
                let button = egui::Button::new(tr!("align-flip-button")).selected(self.flip);
                if ui.add_enabled(both, button).clicked() {
                    self.toggle_flip();
                }
                ui.end_row();
                if self.angle_shown(state) {
                    ui.label(tr!("align-angle"));
                    if ui.button(tr!("align-angle-button")).clicked() {
                        self.turn();
                    }
                    ui.end_row();
                }
            });
        // Ein leeres Feld sagt selbst, was fehlt; andere Gründe stehen darunter.
        let complete = self.from.is_some() && self.to.is_some();
        let reason = match &self.previewed {
            Some(Err(e)) if complete => Some(e.text()),
            _ => None,
        };
        let dark = ui.visuals().dark_mode;
        for e in self.error().iter().chain(&reason) {
            ui.add_space(4.0);
            ui.colored_label(error_color(dark), e);
        }
    }

    fn slot_row(&mut self, ui: &mut egui::Ui, state: &AppState, slot: AlignSlot) {
        ui.label(slot.label());
        ui.push_id(slot, |ui| {
            ui.horizontal(|ui| {
                let filled = match slot {
                    AlignSlot::From => &self.from,
                    AlignSlot::To => &self.to,
                };
                let text = filled.as_ref().map(|r| describe_choice(state, r));
                let text = text.unwrap_or_else(|| tr!("align-pick"));
                if ui.selectable_label(self.active == slot, text).clicked() {
                    self.activate(slot);
                }
                // Der Ursprung ohne Klick, nur als Ziel.
                if slot == AlignSlot::To && extra_choice(ui, SlotKind::Point).is_some() {
                    self.activate(slot);
                    self.take_origin(state);
                }
            });
        });
    }
}

/// Warum sich die Lage von `r` nicht bestimmen lässt; `None`, wenn es geht.
fn frame_error(state: &AppState, r: &AlignRef) -> Option<Msg> {
    let tol = &state.kernel.tolerance;
    let error = align_frame(&state.document, r, &solids(state), tol).err()?;
    Some(Msg::Raw(error.to_string()))
}

/// Eingaben der Ansicht, solange das Fenster offen ist: hervorheben, was der Klick nähme, und ihn
/// nehmen.
pub(crate) fn view_input(response: &egui::Response, rect: egui::Rect, state: &mut AppState) {
    // Rechnet „OK“ gerade ([`crate::background`]), nimmt das Fenster nichts an.
    if crate::background::running(state) {
        return;
    }
    let Some(mut dialog) = state.align_dialog.take() else {
        return;
    };
    let pointer = response.hover_pos().map(|p| in_view(rect, p));
    let spot = pointer.and_then(|(cursor, viewport)| {
        let spot = spot_at(state, cursor, viewport, dialog.active)?;
        let choice = dialog.check_spot(state, &spot);
        Some((spot, choice))
    });
    // Auch eine Fläche, die selbst nicht geht (Kugel, Torus, Freiform), zeigt ihre Fangpunkte;
    // an einem bewegten Körper nimmt „Nach“ keinen.
    let points = spot.as_ref().is_some_and(|(spot, choice)| {
        let body = crate::state::pick_body_of(spot.pick).and_then(|j| state.bodies.get(j));
        let moved = body.is_some_and(|b| dialog.bodies.contains(&b.source));
        choice.is_ok()
            || matches!(spot.pick, Pick::Face(_)) && !(dialog.active == AlignSlot::To && moved)
    });
    show_spot(state, spot.as_ref(), points);
    if response.clicked() {
        match spot {
            Some((_, choice)) => {
                dialog.take_or_say(state, choice);
            }
            None => {
                // Ebene oder Achse: Der Klick sagt, warum sie nicht geht. Ins Leere nimmt er eine
                // stehende Meldung zurück.
                let bases = PickFilter {
                    axes: true,
                    faces: false,
                    ..PickFilter::BASES
                };
                let base = pointer.and_then(|(c, v)| state.plane_click_at(c, v, bases));
                dialog.error = base.map(|_| crate::msg!("align-error-pick"));
            }
        }
    }
    state.align_dialog = Some(dialog);
}

/// Hebt hervor, was der Klick nähme; was er ablehnt, bleibt dunkel. `points`: Fangpunkte zeigen.
fn show_spot(state: &mut AppState, spot: Option<&(Spot, Result<Choice, Msg>)>, points: bool) {
    let mut marks = SnapPick::default();
    let mut hover = None;
    if let Some((spot, _)) = spot.filter(|_| points) {
        marks.hits = Arc::clone(&spot.shown);
    }
    // Eine Freiformfläche leuchtet wie in Fusion auf, obwohl sie nichts zum Ausrichten hat.
    if let Some((Spot { pick, .. }, Err(_))) = spot
        && let Pick::Face(f) = pick
        && is_free_form(state, *f)
    {
        hover = Some(*pick);
    }
    if let Some((spot, Ok(_))) = spot {
        match (&spot.snap, &spot.pick) {
            (Some(hit), pick) => {
                marks.hover = Some(hit.clone());
                hover = spot.whole.then_some(*pick);
            }
            (None, pick) => {
                hover = Some(*pick);
                // Ein Punkt ist sein eigener Fangpunkt.
                if !matches!(pick, Pick::Face(_)) {
                    marks.hover = spot.shown.first().cloned();
                }
            }
        }
    }
    state.set_hover(hover);
    state.snap_pick = Some(marks);
}

impl AppState {
    /// Grund, warum „Ausrichten“ gerade nicht geht: nur Netz-Körper gewählt oder kein Körper da;
    /// sonst `None`.
    pub fn align_blocked(&self) -> Option<String> {
        self.moving_blocked(|| tr!("align-no-body"))
    }

    /// Reicht den Klick auf die Browserzeile des Körpers `body` an das offene Fenster weiter.
    pub(crate) fn pick_align_body(&mut self, body: usize) {
        if let Some(mut dialog) = self.align_dialog.take() {
            dialog.take_click(self, PlaneClick::View(Pick::Body(body)));
            self.align_dialog = Some(dialog);
        }
    }

    /// Der Schritt, den das offene Fenster „Verschieben/Kopieren“, „Ausrichten“ oder „Maßstab“
    /// bearbeitet.
    pub fn editing_body_step(&self) -> Option<FeatureId> {
        let moving = self.move_dialog.as_ref().and_then(|d| d.editing());
        let aligning = || self.align_dialog.as_ref().and_then(|d| d.editing());
        let scaling = || self.scale_dialog.as_ref().and_then(|d| d.editing());
        moving.or_else(aligning).or_else(scaling)
    }

    /// Ist das Fenster „Verschieben/Kopieren“, „Ausrichten“ oder „Maßstab“ offen?
    pub fn moving_window_open(&self) -> bool {
        self.move_dialog.is_some() || self.align_dialog.is_some() || self.scale_dialog.is_some()
    }

    /// Bittet im Kontextmenü des Körpers `body` um „Ausrichten“. Die Auswahl bleibt, wenn sie eine
    /// Stelle an diesem Körper ist (sie füllt dann „Von“); sonst wird der Körper gewählt.
    pub(crate) fn request_align(&mut self, body: usize) {
        let own = |p: &Pick| crate::state::pick_body_of(*p) == Some(body);
        if !matches!(self.selection.items(), [p] if own(p)) {
            self.set_body_selection(vec![body]);
        }
        self.align_request = true;
    }
}

impl crate::step_edit::StepWindow for AlignDialog {
    fn confirm(&mut self, state: &mut AppState) -> Result<Vec<BodyRef>, String> {
        self.ok(state)
    }

    fn error_slot(&mut self) -> &mut Option<Msg> {
        &mut self.error
    }

    fn step_edit(&mut self) -> Option<&mut StepEdit> {
        self.editing.as_mut()
    }
}
