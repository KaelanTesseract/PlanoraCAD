//! Griffe am Fenster „Verjüngung“ (TP 13 Etappe 4), gebaut wie die der Bohrung
//! ([`crate::hole_grip`]): ein Pfeil in Zugrichtung, den ein Klick umkehrt, und ein Drehpfeil je
//! Winkel an der ersten Fläche. Das Fenster meldet die Lage als [`TaperGripSpec`] in
//! [`AppState::taper_grip`]; die Ansicht liest Zeiger und Tasten ([`input`]), zeichnet ([`paint`])
//! und legt Klick oder gezogenen Wert als [`TaperGripMove`] ab.

use crate::extrude_grip::{
    ANGLE_STEP, Pointer, TAPER_LIMIT, TURN, drag_value, grip_start, snap, taper_screen_frame,
};
use crate::plane_grip::{ARROW_PX, GripDrag, GripShape, Map, PlaneGrip, arrow, nearest, paint_one};
use crate::state::AppState;
use egui::{PointerButton, Pos2, Rect};
use planora_feature::ParamUnit;
use planora_math::DVec3;

/// Stelle des Pfeils der Zugrichtung in [`TaperGrips::grip`].
pub const PULL: usize = 0;
/// Stellen der Drehpfeile für Winkel (1) und Winkel 2.
pub const ANGLE: usize = 1;
pub const ANGLE_2: usize = 2;

/// Drehpfeile an der ersten Fläche.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaning {
    /// Punkt auf der Fläche.
    pub at: DVec3,
    /// Nulllage des Arms für Winkel (1), Länge 1: in der Fläche mit dem Zug, bei „Absolut“ der Zug
    /// selbst, bei „Winkel unterhalb“ gegen den Zug.
    pub up: DVec3,
    /// Außennormale der Fläche, quer zu `up` (Länge 1).
    pub normal: DVec3,
    /// Grad.
    pub angle: f64,
    pub angle2: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaperGripSpec {
    /// Ursprung der Ebene, die die Zugrichtung vorgibt.
    pub origin: DVec3,
    /// Zugrichtung (Länge 1), ohne „Umkehren“.
    pub pull: DVec3,
    pub flip: bool,
    pub lean: Option<Leaning>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaperGripMove {
    Flip,
    /// Grad, auf 0,5° gerastert.
    Angle(f64),
    Angle2(f64),
}

/// Die Griffe und ihr Zustand zwischen den Bildern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaperGrips {
    pub spec: TaperGripSpec,
    grips: [Option<PlaneGrip>; 3],
    pending: Option<TaperGripMove>,
    /// Ein Zug wurde mit Esc oder Rechtsklick abgebrochen (das Fenster stellt das Feld zurück).
    cancelled: bool,
}

impl TaperGrips {
    /// Griffe zur Lage `spec`; Zug und Zeigerzustand der Griffe bleiben, die schon da waren.
    pub fn follow(old: Option<TaperGrips>, spec: TaperGripSpec) -> TaperGrips {
        let prev = old.map_or([None; 3], |o| o.grips);
        let grip = |i: usize| shape_of(&spec, i, 1.0).map(|s| PlaneGrip::follow(prev[i], s));
        TaperGrips {
            spec,
            grips: [grip(PULL), grip(ANGLE), grip(ANGLE_2)],
            pending: old.and_then(|o| o.pending),
            cancelled: old.is_some_and(|o| o.cancelled),
        }
    }

    /// Nimmt ein Griff den Zeiger (unter dem Zeiger oder im Zug)?
    pub fn busy(&self) -> bool {
        self.grips.iter().flatten().any(PlaneGrip::busy)
    }

    fn held(&self) -> Option<usize> {
        let held = |g: &Option<PlaneGrip>| g.is_some_and(|g| g.drag.is_some());
        self.grips.iter().position(held)
    }

    /// Wird gerade ein Winkel gezogen?
    pub fn dragging(&self) -> bool {
        self.held().is_some_and(|i| i != PULL)
    }

    /// Hat Esc in diesem Bild nur einen Zug abgebrochen (das Fenster schließt darauf nicht)?
    pub fn esc_taken(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.esc_taken)
    }

    pub fn take_move(&mut self) -> Option<TaperGripMove> {
        self.pending.take()
    }

    pub fn take_cancel(&mut self) -> bool {
        std::mem::take(&mut self.cancelled)
    }

    pub fn grip(&self, i: usize) -> Option<PlaneGrip> {
        self.grips.get(i).copied().flatten()
    }
}

/// Form des Griffs `i`; `len` ist die Armlänge der Drehpfeile. Der Arm kippt wie die Fläche: bei
/// positivem Winkel nach innen, umgekehrt nach außen.
fn shape_of(spec: &TaperGripSpec, i: usize, len: f64) -> Option<GripShape> {
    if i == PULL {
        return Some(GripShape::Distance {
            at: spec.origin,
            dir: if spec.flip { -spec.pull } else { spec.pull },
            value: 0.0,
        });
    }
    let lean = spec.lean?;
    let (arm, value) = if i == ANGLE {
        (lean.up, lean.angle)
    } else {
        (-lean.up, lean.angle2?)
    };
    let turn = if spec.flip { -1.0 } else { 1.0 };
    let axis = arm.cross(-lean.normal) * turn;
    let q = glam::DQuat::from_axis_angle(axis, value.to_radians());
    Some(GripShape::Angle {
        center: lean.at,
        axis,
        handle: lean.at + q * (arm * len),
        value,
    })
}

/// Wie [`shape_of`], mit fester Armlänge auf dem Bildschirm.
fn shape_in(map: &Map, spec: &TaperGripSpec, i: usize) -> Option<GripShape> {
    let len = match spec.lean {
        Some(l) if i != PULL => map.world_len(l.at, l.up, ARROW_PX)?,
        _ => 1.0,
    };
    shape_of(spec, i, len)
}

fn move_of(i: usize, v: f64) -> TaperGripMove {
    let most = TAPER_LIMIT - ANGLE_STEP;
    let v = snap(v, ANGLE_STEP).clamp(-most, most);
    if i == ANGLE {
        TaperGripMove::Angle(v)
    } else {
        TaperGripMove::Angle2(v)
    }
}

/// Ein Bild der Griffe: Zeiger und Tasten rein, Klick auf den Pfeil oder neuer Winkel raus.
pub fn grip_input(
    state: &mut AppState,
    rect: Rect,
    hover: Option<Pos2>,
    p: Pointer,
) -> Option<TaperGripMove> {
    let mut tg = state.taper_grip.take()?;
    let map = Map {
        state: &*state,
        rect,
    };
    let found = step(&map, &mut tg, hover, p);
    if found.is_some() {
        tg.pending = found;
    }
    state.taper_grip = Some(tg);
    found
}

fn step(map: &Map, tg: &mut TaperGrips, hover: Option<Pos2>, p: Pointer) -> Option<TaperGripMove> {
    let spec = tg.spec;
    for (i, g) in tg.grips.iter_mut().enumerate() {
        if let (Some(g), Some(shape)) = (g, shape_in(map, &spec, i)) {
            g.shape = shape;
        }
    }
    let near = hover.and_then(|q| nearest(map, &tg.grips, q));
    let Some(i) = tg.held() else {
        for (j, g) in tg.grips.iter_mut().enumerate() {
            let Some(g) = g else { continue };
            g.hot = near == Some(j);
            if !g.hot || !p.pressed {
                continue;
            }
            let start = match g.shape {
                // Der Pfeil wird nur geklickt, nicht gezogen.
                GripShape::Distance { at, .. } => Some(at),
                GripShape::Angle { .. } => hover.and_then(|q| grip_start(map, TURN, g.shape, q)),
            };
            g.drag = start.map(|start| GripDrag {
                start_value: g.shape.value(),
                start,
                shape: g.shape,
            });
        }
        return None;
    };
    // Die anderen Griffe warten, solange einer zieht.
    for (j, g) in tg.grips.iter_mut().enumerate() {
        if let Some(g) = g
            && j != i
        {
            g.hot = false;
        }
    }
    let g = tg.grips[i].as_mut()?;
    let d = g.drag?;
    if p.secondary || p.esc {
        // Esc oder Rechtsklick nimmt nur den Zug zurück.
        g.drag = None;
        g.esc_taken = p.esc;
        tg.cancelled = true;
        tg.pending = None;
        return None;
    }
    if !p.down {
        g.drag = None;
        return (i == PULL && near == Some(PULL)).then_some(TaperGripMove::Flip);
    }
    if i == PULL {
        return None;
    }
    // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
    let v = p
        .pos
        .and_then(|q| drag_value(map, TURN, d, q))
        .filter(|v| v.is_finite() && (v - d.start_value).abs() > 1e-9)?;
    Some(move_of(i, v))
}

/// Zeiger und Tasten für die Griffe. Liefert `true`, solange ein Griff den Zeiger nimmt (dann
/// wählt ein Klick nichts und die Ansicht dreht nicht).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.taper_grip.is_none() {
        return false;
    }
    let typing = crate::viewport::typing(ui.ctx());
    let p = ui.input(|i| Pointer {
        down: i.pointer.primary_down(),
        pressed: i.pointer.primary_pressed(),
        pos: i.pointer.latest_pos(),
        secondary: i.pointer.button_pressed(PointerButton::Secondary),
        esc: i.key_pressed(egui::Key::Escape) && !typing,
    });
    grip_input(state, rect, hover, p);
    state.taper_grip.as_ref().is_some_and(TaperGrips::busy)
}

/// Zeichnet die Griffe (über der Szene), beim Ziehen dazu die Zahl am Zeiger.
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(tg) = state.taper_grip.as_ref() else {
        return;
    };
    let map = Map { state, rect };
    for (i, g) in tg.grips.into_iter().enumerate() {
        if let (Some(mut g), Some(shape)) = (g, shape_in(&map, &tg.spec, i)) {
            g.shape = shape;
            paint_one(painter, rect, state, g);
        }
    }
    let shown = tg.held().filter(|i| *i != PULL);
    if let Some(shape) = shown.and_then(|i| shape_of(&tg.spec, i, 1.0))
        && let Some(p) = painter.ctx().input(|i| i.pointer.latest_pos())
    {
        let v = crate::formula_field::value_field_text(shape.value(), ParamUnit::Angle);
        let col = crate::theme::sketch_colors(state.dark);
        let font = egui::FontId::proportional(14.0);
        let galley = painter.layout_no_wrap(format!("{v}°"), font, col.text);
        let at = p + egui::vec2(16.0, -26.0);
        let bg = Rect::from_min_size(at, galley.size()).expand(4.0);
        painter.rect_filled(bg, 4.0, col.label_bg);
        painter.galley(at, galley, col.text);
    }
}

/// Hilfe für Tests: Bildschirmlage des Griffs `i` (60 % auf dem Pfeil bzw. Mitte des Drehpfeils).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, i: usize) -> Option<Pos2> {
    let map = Map { state, rect };
    match shape_in(&map, &state.taper_grip.as_ref()?.spec, i)? {
        GripShape::Distance { at, dir, .. } => {
            let (a, b) = arrow(&map, at, dir)?;
            Some(a + (b - a) * 0.6)
        }
        GripShape::Angle { handle, .. } => map.to_screen(handle),
    }
}

/// Hilfe für Tests: Bildpunkt für den Winkel `v` des Drehpfeils `i`, wenn der Zug bei `from`
/// begann.
#[doc(hidden)]
pub fn screen_for(state: &AppState, rect: Rect, i: usize, from: Pos2, v: f64) -> Option<Pos2> {
    let map = Map { state, rect };
    let shape = shape_in(&map, &state.taper_grip.as_ref()?.spec, i)?;
    let (pivot, _, sign) = taper_screen_frame(&map, shape)?;
    let (sin, cos) = (((v - shape.value()) as f32).to_radians() * sign).sin_cos();
    let w = from - pivot;
    Some(pivot + egui::vec2(w.x * cos - w.y * sin, w.x * sin + w.y * cos))
}
