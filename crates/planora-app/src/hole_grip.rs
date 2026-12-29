//! Ziehgriffe am Fenster „Bohrung“ (TP 11, Spec §6), gebaut wie die der Extrusion
//! ([`crate::extrude_grip`]): ein Pfeil an der Schulter für die Tiefe entlang der Bohrrichtung und
//! einer quer dazu an der Wand für den Durchmesser, beide an der ersten Bohrung. Das Fenster meldet
//! die Lage als [`HoleGripSpec`] in [`AppState::hole_grip`]; die Ansicht liest Zeiger und Tasten
//! ([`input`]), zeichnet ([`paint`]) und legt den gezogenen Wert als [`HoleGripMove`] ab, den das
//! Fenster in sein Feld übernimmt.

use crate::extrude_grip::{Pointer, snap};
use crate::grip_set::{GripSet, paint_value};
use crate::plane_grip::{GripShape, Map, arrow, dragged, grab, paint_one};
use crate::state::AppState;
use egui::{Pos2, Rect};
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
    set: GripSet<HoleGripSpec, HoleGripMove, 2>,
    /// Richtung des Pfeils am Durchmesser, quer zur Bohrung.
    side: DVec3,
}

impl std::ops::Deref for HoleGrips {
    type Target = GripSet<HoleGripSpec, HoleGripMove, 2>;

    fn deref(&self) -> &Self::Target {
        &self.set
    }
}

impl std::ops::DerefMut for HoleGrips {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.set
    }
}

impl HoleGrips {
    /// Griffe zur Lage `spec` für den Blick in Richtung `view`; Zug und Zeigerzustand der Griffe
    /// bleiben, die schon da waren. Im Zug bleibt auch die Richtung des Durchmesserpfeils.
    pub fn follow(old: Option<HoleGrips>, spec: HoleGripSpec, view: DVec3) -> HoleGrips {
        let held = old.filter(|o| o.dragging() && o.spec.dir == spec.dir);
        let side = held.map_or_else(|| side_of(spec.dir, view), |o| o.side);
        let shapes = std::array::from_fn(|i| shape_of(&spec, side, i));
        HoleGrips {
            set: GripSet::with_shapes(old.as_ref().map(|o| &o.set), spec, shapes),
            side,
        }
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

fn move_of(map: &Map, i: usize, shape: GripShape, v: f64) -> HoleGripMove {
    let size = |v: f64, step: f64| snap(v, step).max(step);
    if i == DEPTH {
        HoleGripMove::Depth(size(v, map.step_of(shape, 1.0)))
    } else {
        // Der Pfeil steht am Radius: Ein Schritt im Durchmesser ist am Zeiger halb so breit.
        HoleGripMove::Diameter(size(2.0 * v, map.step_of(shape, 2.0)))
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
    let found = hg.step(
        &map,
        hover,
        p,
        |_, _, shape, q| grab(&map, shape, q),
        |_, _, d, q| dragged(&map, d, q),
        |_, i, d, v| move_of(&map, i, d.shape, v),
    );
    state.hole_grip = Some(hg);
    found
}

/// Zeiger und Tasten für die Griffe des Fensters „Bohrung“. Liefert `true`, solange ein Griff den
/// Zeiger nimmt (dann wählt ein Klick nichts und die Ansicht dreht nicht).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.hole_grip.is_none() {
        return false;
    }
    grip_input(state, rect, hover, Pointer::read(ui));
    state.hole_grip.as_ref().is_some_and(|g| g.busy())
}

/// Zeichnet die Griffe (über der Szene), beim Ziehen dazu die Zahl am Zeiger.
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(hg) = state.hole_grip.as_ref() else {
        return;
    };
    for g in [DEPTH, DIAMETER].into_iter().filter_map(|i| hg.grip(i)) {
        paint_one(painter, rect, state, g);
    }
    if let Some(text) = hg.drag_index().and_then(|i| value_label(&hg.spec, i)) {
        paint_value(painter, state, text);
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
