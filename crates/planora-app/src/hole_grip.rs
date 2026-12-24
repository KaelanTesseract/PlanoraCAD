//! Ziehgriffe am Fenster „Bohrung“ (TP 11, Spec §6), gebaut wie die der Extrusion
//! ([`crate::extrude_grip`]): ein Pfeil an der Schulter für die Tiefe entlang der Bohrrichtung und
//! einer quer dazu an der Wand für den Durchmesser, beide an der ersten Bohrung. Das Fenster meldet
//! die Lage als [`HoleGripSpec`] in [`AppState::hole_grip`]; die Ansicht liest Zeiger und Tasten
//! ([`input`]), zeichnet ([`paint`]) und legt den gezogenen Wert als [`HoleGripMove`] ab, den das
//! Fenster in sein Feld übernimmt.

use crate::extrude_grip::{LENGTH_STEP, Pointer, snap};
use crate::plane_grip::{
    GripDrag, GripShape, Map, PlaneGrip, arrow, dragged, grab, nearest, paint_one,
};
use crate::state::AppState;
use egui::{PointerButton, Pos2, Rect};
use planora_math::DVec3;

/// Stelle des Tiefengriffs in [`HoleGrips::grip`].
pub const DEPTH: usize = 0;
/// Stelle des Durchmessergriffs.
pub const DIAMETER: usize = 1;

/// Kleinster Sinus des Winkels zwischen Blick und Bohrung, ab dem der Blick die Richtung des
/// Durchmesserpfeils bestimmt.
const ALONG: f64 = 0.02;

/// Lage der Griffe an der ersten Bohrung.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleGripSpec {
    /// Punkt der Bohrachse in der Platzierungsebene.
    pub origin: DVec3,
    /// Bohrrichtung (Länge 1).
    pub dir: DVec3,
    /// Tiefe bis zur Schulter; `None` bei „Bis“ und „Alle“.
    pub depth: Option<f64>,
    /// Durchmesser; `None` bei Gewinden und beim Durchgang, dort kommt er aus der Bibliothek.
    pub diameter: Option<f64>,
}

/// Ein gezogener Wert, auf 0,1 mm gerastert und nie kleiner als ein Rasterschritt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HoleGripMove {
    Depth(f64),
    Diameter(f64),
}

/// Beide Griffe und ihr Zustand zwischen den Bildern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleGrips {
    pub spec: HoleGripSpec,
    /// Richtung des Pfeils am Durchmesser, quer zur Bohrung.
    side: DVec3,
    grips: [Option<PlaneGrip>; 2],
    /// Neuester gezogener Wert, den das Fenster noch nicht abgeholt hat.
    pending: Option<HoleGripMove>,
    /// Ein Zug wurde mit Esc oder Rechtsklick abgebrochen (das Fenster stellt das Feld zurück).
    cancelled: bool,
}

impl HoleGrips {
    /// Griffe zur Lage `spec` für den Blick in Richtung `view`; Zug und Zeigerzustand der Griffe
    /// bleiben, die schon da waren. Im Zug bleibt auch die Richtung des Durchmesserpfeils.
    pub fn follow(old: Option<HoleGrips>, spec: HoleGripSpec, view: DVec3) -> HoleGrips {
        let prev = old.map_or([None; 2], |o| o.grips);
        let held = old.filter(|o| o.dragging() && o.spec.dir == spec.dir);
        let side = held.map_or_else(|| side_of(spec.dir, view), |o| o.side);
        let grip = |i: usize| shape_of(&spec, side, i).map(|s| PlaneGrip::follow(prev[i], s));
        HoleGrips {
            spec,
            side,
            grips: [grip(DEPTH), grip(DIAMETER)],
            pending: old.and_then(|o| o.pending),
            cancelled: old.is_some_and(|o| o.cancelled),
        }
    }

    /// Nimmt ein Griff den Zeiger (unter dem Zeiger oder im Zug)?
    pub fn busy(&self) -> bool {
        self.grips.iter().flatten().any(PlaneGrip::busy)
    }

    /// Der Griff, der gerade gezogen wird.
    pub fn drag_index(&self) -> Option<usize> {
        self.grips
            .iter()
            .position(|g| g.is_some_and(|g| g.drag.is_some()))
    }

    pub fn dragging(&self) -> bool {
        self.drag_index().is_some()
    }

    /// Hat Esc in diesem Bild nur einen Zug abgebrochen (das Fenster schließt darauf nicht)?
    pub fn esc_taken(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.esc_taken)
    }

    /// Holt den neuesten gezogenen Wert ab.
    pub fn take_move(&mut self) -> Option<HoleGripMove> {
        self.pending.take()
    }

    /// Holt ab, ob ein Zug abgebrochen wurde.
    pub fn take_cancel(&mut self) -> bool {
        std::mem::take(&mut self.cancelled)
    }

    pub fn grip(&self, i: usize) -> Option<PlaneGrip> {
        self.grips.get(i).copied().flatten()
    }
}

/// Querrichtung zur Bohrrichtung `dir`, die beim Blick in Richtung `view` ganz zu sehen ist. Beim
/// Blick (fast) entlang der Bohrung ist es jede; dann gilt eine feste.
fn side_of(dir: DVec3, view: DVec3) -> DVec3 {
    let side = dir.cross(view.normalize_or_zero());
    if side.length() > ALONG {
        side.normalize()
    } else {
        dir.any_orthonormal_vector()
    }
}

/// Pfeil des Griffs `i`; `side` ist die Richtung des Durchmesserpfeils. Dieser steht an der Wand,
/// sein Wert ist der Radius: So bleibt er beim Ziehen unter dem Zeiger.
fn shape_of(spec: &HoleGripSpec, side: DVec3, i: usize) -> Option<GripShape> {
    if i == DEPTH {
        return spec.depth.map(|d| GripShape::Distance {
            at: spec.origin + spec.dir * d,
            dir: spec.dir,
            value: d,
        });
    }
    spec.diameter.map(|d| GripShape::Distance {
        at: spec.origin + side * (d / 2.0),
        dir: side,
        value: d / 2.0,
    })
}

fn move_of(i: usize, v: f64) -> HoleGripMove {
    let size = |v: f64| snap(v, LENGTH_STEP).max(LENGTH_STEP);
    if i == DEPTH {
        HoleGripMove::Depth(size(v))
    } else {
        HoleGripMove::Diameter(size(2.0 * v))
    }
}

/// Text am Zeiger beim Ziehen des Griffs `i`: der Wert wie im Feld, mit Einheit.
pub fn value_label(spec: &HoleGripSpec, i: usize) -> Option<String> {
    let v = if i == DEPTH {
        spec.depth
    } else {
        spec.diameter
    }?;
    let text = crate::formula_field::value_field_text(v, planora_feature::ParamUnit::Length);
    let sign = if i == DEPTH { "" } else { "Ø " };
    let unit = planora_i18n::current_unit().symbol();
    Some(format!("{sign}{text} {unit}"))
}

/// Ein Bild der Griffe: Zeiger und Tasten rein, neuer Wert raus. Zieht einer, gilt nur er; sonst
/// ist nur der Griff unter dem Zeiger `hover` „heiß“. Der Wert geht zugleich an
/// [`HoleGrips::take_move`]; ein Abbruch (Esc, Rechtsklick) an [`HoleGrips::take_cancel`].
pub fn grip_input(
    state: &mut AppState,
    rect: Rect,
    hover: Option<Pos2>,
    p: Pointer,
) -> Option<HoleGripMove> {
    let mut hg = state.hole_grip.take()?;
    let map = Map {
        state: &*state,
        rect,
    };
    let found = step(&map, &mut hg, hover, p);
    state.hole_grip = Some(hg);
    found
}

fn step(map: &Map, hg: &mut HoleGrips, hover: Option<Pos2>, p: Pointer) -> Option<HoleGripMove> {
    let Some(i) = hg.drag_index() else {
        let near = hover.and_then(|q| nearest(map, &hg.grips, q));
        for (j, g) in hg.grips.iter_mut().enumerate() {
            let Some(g) = g else { continue };
            g.hot = near == Some(j);
            if g.hot
                && p.pressed
                && let Some(start) = hover.and_then(|q| grab(map, g.shape, q))
            {
                g.drag = Some(GripDrag {
                    start_value: g.shape.value(),
                    start,
                    shape: g.shape,
                });
            }
        }
        return None;
    };
    // Der andere Griff wartet, solange einer zieht.
    if let Some(other) = hg.grips[1 - i].as_mut() {
        other.hot = false;
    }
    let g = hg.grips[i].as_mut()?;
    let d = g.drag?;
    if p.secondary || p.esc {
        // Esc oder Rechtsklick nimmt nur den Zug zurück.
        g.drag = None;
        g.moved = None;
        g.esc_taken = p.esc;
        hg.cancelled = true;
        hg.pending = None;
        return None;
    }
    if !p.down {
        g.drag = None;
        return None;
    }
    // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
    let v = p
        .pos
        .and_then(|q| dragged(map, d, q))
        .filter(|v| v.is_finite() && (v - d.start_value).abs() > 1e-9)?;
    let found = move_of(i, v);
    hg.pending = Some(found);
    Some(found)
}

/// Zeiger und Tasten für die Griffe des Fensters „Bohrung“. Liefert `true`, solange ein Griff den
/// Zeiger nimmt (dann wählt ein Klick nichts und die Ansicht dreht nicht).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.hole_grip.is_none() {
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
    state.hole_grip.as_ref().is_some_and(HoleGrips::busy)
}

/// Zeichnet die Griffe (über der Szene), beim Ziehen dazu die Zahl am Zeiger.
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(hg) = state.hole_grip.as_ref() else {
        return;
    };
    for g in hg.grips.into_iter().flatten() {
        paint_one(painter, rect, state, g);
    }
    if let Some(text) = hg.drag_index().and_then(|i| value_label(&hg.spec, i))
        && let Some(p) = painter.ctx().input(|i| i.pointer.latest_pos())
    {
        let col = crate::theme::sketch_colors(state.dark);
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.0), col.text);
        let at = p + egui::vec2(16.0, -26.0);
        let bg = Rect::from_min_size(at, galley.size()).expand(4.0);
        painter.rect_filled(bg, 4.0, col.label_bg);
        painter.galley(at, galley, col.text);
    }
}

/// Hilfe für Tests: Bildschirmlage des Griffs `i` (60 % auf dem Pfeil).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, i: usize) -> Option<Pos2> {
    let GripShape::Distance { at, dir, .. } = state.hole_grip?.grip(i)?.shape else {
        return None;
    };
    let (a, b) = arrow(&Map { state, rect }, at, dir)?;
    Some(a + (b - a) * 0.6)
}

/// Hilfe für Tests: Bildpunkt, auf den der Zeiger für den Wert `v` des Griffs `i` muss, wenn der
/// Zug bei `from` begann.
#[doc(hidden)]
pub fn screen_for(state: &AppState, rect: Rect, i: usize, from: Pos2, v: f64) -> Option<Pos2> {
    let shape = state.hole_grip?.grip(i)?.shape;
    let map = Map { state, rect };
    let start = grab(&map, shape, from)?;
    let GripShape::Distance { dir, value, .. } = shape else {
        return None;
    };
    let v = if i == DIAMETER { v / 2.0 } else { v };
    map.to_screen(start + dir * (v - value))
}
