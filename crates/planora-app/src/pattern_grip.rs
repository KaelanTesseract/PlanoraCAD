//! Griffe am Fenster „Anordnung“ (TP 12): je Richtung ein Pfeil bzw. Drehpfeil für Abstand oder
//! Winkel und ein Schild für die Anzahl, dazu über jedem Exemplar ein Kästchen zum Abwählen. Das
//! Fenster meldet die Lage als [`PatternGripSpec`] in [`AppState::pattern_grip`]; die Ansicht
//! liest Zeiger und Tasten ([`input`]), zeichnet ([`paint`]) und legt das Ergebnis als
//! [`PatternGripMove`] ab.

use crate::extrude_grip::{ANGLE_STEP, LENGTH_STEP, Pointer, snap};
use crate::formula_field::value_field_text;
use crate::plane_grip::{
    ARROW_PX, GripDrag, GripShape, Map, PlaneGrip, arrow, dragged, grab, nearest, paint_one, usable,
};
use crate::state::AppState;
use egui::{Align2, FontId, PointerButton, Pos2, Rect, Stroke, StrokeKind, Vec2, vec2};
use planora_feature::ParamUnit;
use planora_feature::pattern::layout::MAX_INSTANCES;
use planora_math::DVec3;

/// Weg des Zeigers für ein Exemplar mehr oder weniger.
const COUNT_PX: f32 = 24.0;
/// Halbe Größe des Schilds und des Kästchens.
const COUNT_HALF: Vec2 = vec2(17.0, 11.0);
const BOX_HALF: f32 = 7.0;

/// Abstand (Pfeil) oder Winkel (Drehpfeil) einer Richtung.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueGrip {
    pub shape: GripShape,
    /// Richtung, in der ein positiver Abstand läuft. Bei negativem zeigt der Pfeil andersherum.
    pub dir: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CountGrip {
    /// Mitte des letzten Exemplars; das Schild steht von dort in Richtung `dir`.
    pub at: DVec3,
    pub dir: DVec3,
    pub count: u32,
}

/// Kästchen über einem Exemplar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InstanceBox {
    pub id: [i32; 2],
    pub at: DVec3,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatternGripSpec {
    pub values: [Option<ValueGrip>; 2],
    pub counts: [Option<CountGrip>; 2],
    pub boxes: Vec<InstanceBox>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PatternGripMove {
    /// Abstand in mm oder Winkel in Grad der Richtung, gerastert.
    Value(usize, f64),
    Count(usize, u32),
    /// Ein Exemplar ab- oder wieder angewählt.
    Toggle([i32; 2]),
}

/// Laufender Zug an einem Schild.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CountDrag {
    row: usize,
    from: Pos2,
    count: u32,
}

/// Die Griffe und ihr Zustand zwischen den Bildern.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternGrips {
    pub spec: PatternGripSpec,
    grips: [Option<PlaneGrip>; 2],
    count_drag: Option<CountDrag>,
    /// Zeiger über einem Schild oder Kästchen.
    hot_count: Option<usize>,
    hot_box: Option<[i32; 2]>,
    pending: Option<PatternGripMove>,
    cancelled: bool,
    esc_taken: bool,
}

impl PatternGrips {
    /// Griffe zur Lage `spec`; Zug und Zeigerzustand bleiben.
    pub fn follow(old: Option<PatternGrips>, spec: PatternGripSpec) -> PatternGrips {
        let prev = old.as_ref().map_or([None; 2], |o| o.grips);
        let grip = |i: usize| spec.values[i].map(|v| PlaneGrip::follow(prev[i], v.shape));
        let grips = [grip(0), grip(1)];
        match old {
            Some(o) => PatternGrips {
                spec,
                grips,
                esc_taken: false,
                ..o
            },
            None => PatternGrips {
                spec,
                grips,
                count_drag: None,
                hot_count: None,
                hot_box: None,
                pending: None,
                cancelled: false,
                esc_taken: false,
            },
        }
    }

    pub fn busy(&self) -> bool {
        self.count_drag.is_some()
            || self.hot_count.is_some()
            || self.hot_box.is_some()
            || self.grips.iter().flatten().any(PlaneGrip::busy)
    }

    fn held(&self) -> Option<usize> {
        let held = |g: &Option<PlaneGrip>| g.is_some_and(|g| g.drag.is_some());
        self.grips.iter().position(held)
    }

    pub fn dragging(&self) -> bool {
        self.count_drag.is_some() || self.held().is_some()
    }

    /// Richtung, in der der gefasste Pfeil `row` beim Greifen zeigte.
    pub(crate) fn held_dir(&self, row: usize) -> Option<DVec3> {
        match self.grips[row]?.drag?.shape {
            GripShape::Distance { dir, .. } => Some(dir),
            GripShape::Angle { .. } => None,
        }
    }

    /// Hat Esc in diesem Bild nur einen Zug abgebrochen (das Fenster schließt darauf nicht)?
    pub fn esc_taken(&self) -> bool {
        self.esc_taken
    }

    pub fn take_move(&mut self) -> Option<PatternGripMove> {
        self.pending.take()
    }

    pub fn take_cancel(&mut self) -> bool {
        std::mem::take(&mut self.cancelled)
    }
}

fn count_at(map: &Map, c: &CountGrip) -> Option<Pos2> {
    let at = map.to_screen(c.at)?;
    let len = map.world_len(c.at, c.dir, ARROW_PX)?;
    let way = map.to_screen(c.at + c.dir * len)? - at;
    // Zeigt die Richtung zum Betrachter, steht das Schild darüber.
    let way = if way.length() < 10.0 {
        vec2(0.0, -1.0)
    } else {
        way.normalized()
    };
    Some(at + way * (ARROW_PX + 26.0))
}

fn moved_value(map: &Map, grip: &ValueGrip, d: GripDrag, q: Pos2) -> Option<f64> {
    let v = dragged(map, d, q)?;
    // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
    if !v.is_finite() || (v - d.start_value).abs() < 1e-9 {
        return None;
    }
    Some(match d.shape {
        GripShape::Distance { dir, .. } => snap(v * dir.dot(grip.dir).signum(), LENGTH_STEP),
        GripShape::Angle { .. } => match snap(v, ANGLE_STEP).clamp(-360.0, 360.0) {
            0.0 => ANGLE_STEP,
            v => v,
        },
    })
}

/// Ein Bild der Griffe: Zeiger und Tasten rein, neuer Wert oder Klick raus.
pub fn grip_input(
    state: &mut AppState,
    rect: Rect,
    hover: Option<Pos2>,
    p: Pointer,
) -> Option<PatternGripMove> {
    let mut g = state.pattern_grip.take()?;
    let map = Map {
        state: &*state,
        rect,
    };
    let found = step(&map, &mut g, hover, p);
    if found.is_some() {
        g.pending = found;
    }
    state.pattern_grip = Some(g);
    found
}

fn step(
    map: &Map,
    g: &mut PatternGrips,
    hover: Option<Pos2>,
    p: Pointer,
) -> Option<PatternGripMove> {
    if g.dragging() {
        (g.hot_count, g.hot_box) = (None, None);
        if p.secondary || p.esc {
            // Esc oder Rechtsklick nimmt nur den Zug zurück.
            g.count_drag = None;
            g.grips.iter_mut().flatten().for_each(|g| g.drag = None);
            (g.cancelled, g.esc_taken, g.pending) = (true, p.esc, None);
            return None;
        }
        if !p.down {
            g.count_drag = None;
            g.grips.iter_mut().flatten().for_each(|g| g.drag = None);
            return None;
        }
        let q = p.pos?;
        if let Some(d) = g.count_drag {
            let way = q - d.from;
            let more = ((way.x - way.y) / COUNT_PX).round() as i64;
            // Ein Zug über die Höchstzahl hinaus bleibt an ihr stehen, statt den Griff zu verlieren.
            let other = g.spec.counts[1 - d.row].map_or(1, |c| c.count.max(1));
            let most = (MAX_INSTANCES as i64 / i64::from(other)).max(1);
            let count = (i64::from(d.count) + more).clamp(1, most) as u32;
            let now = g.spec.counts[d.row]?.count;
            return (count != now).then_some(PatternGripMove::Count(d.row, count));
        }
        let i = g.held()?;
        let v = moved_value(map, &g.spec.values[i]?, g.grips[i]?.drag?, q)?;
        return Some(PatternGripMove::Value(i, v));
    }
    // Kästchen und Schilder liegen über den Pfeilen.
    let inside = |at: Option<Pos2>, half: Vec2| {
        let (Some(at), Some(q)) = (at, hover) else {
            return false;
        };
        Rect::from_center_size(at, half * 2.0).contains(q)
    };
    let hit = |b: &&InstanceBox| inside(map.to_screen(b.at), Vec2::splat(BOX_HALF + 1.0));
    g.hot_box = g.spec.boxes.iter().find(hit).map(|b| b.id);
    g.hot_count = (0..2)
        .filter(|_| g.hot_box.is_none())
        .find(|i| g.spec.counts[*i].is_some_and(|c| inside(count_at(map, &c), COUNT_HALF)));
    let free = g.hot_box.is_none() && g.hot_count.is_none();
    let shown = g.grips.map(|g| g.filter(|g| usable(map, g.shape)));
    let near = hover.filter(|_| free).and_then(|q| nearest(map, &shown, q));
    for (i, grip) in g.grips.iter_mut().enumerate() {
        let Some(grip) = grip else { continue };
        grip.hot = near == Some(i);
        if grip.hot && p.pressed {
            let start = hover.and_then(|q| grab(map, grip.shape, q));
            grip.drag = start.map(|start| GripDrag {
                start_value: grip.shape.value(),
                start,
                shape: grip.shape,
            });
        }
    }
    if !p.pressed {
        return None;
    }
    if let (Some(row), Some(from)) = (g.hot_count, hover) {
        let count = g.spec.counts[row]?.count;
        g.count_drag = Some(CountDrag { row, from, count });
    }
    g.hot_box.map(PatternGripMove::Toggle)
}

/// Zeiger und Tasten für die Griffe. Liefert `true`, solange ein Griff den Zeiger nimmt (dann
/// wählt ein Klick nichts und die Ansicht dreht nicht).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.pattern_grip.is_none() {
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
    state.pattern_grip.as_ref().is_some_and(PatternGrips::busy)
}

/// Zeichnet die Griffe über der Szene, beim Ziehen dazu die Zahl am Zeiger.
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(g) = state.pattern_grip.as_ref() else {
        return;
    };
    let map = Map { state, rect };
    let col = crate::theme::sketch_colors(state.dark);
    for (grip, value) in g.grips.iter().zip(&g.spec.values) {
        if let (Some(mut grip), Some(v)) = (*grip, value) {
            grip.shape = v.shape;
            if usable(&map, grip.shape) {
                paint_one(painter, rect, state, grip);
            }
        }
    }
    let frame = |at: Rect, hot: bool| {
        let width = if hot { 2.0 } else { 1.0 };
        painter.rect_filled(at, 3.0, col.label_bg);
        painter.rect_stroke(at, 3.0, Stroke::new(width, col.text), StrokeKind::Middle);
    };
    for b in &g.spec.boxes {
        let Some(at) = map.to_screen(b.at).filter(|p| rect.contains(*p)) else {
            continue;
        };
        frame(
            Rect::from_center_size(at, Vec2::splat(BOX_HALF * 2.0)),
            g.hot_box == Some(b.id),
        );
        if b.on {
            let tick = [vec2(-4.0, 0.0), vec2(-1.0, 3.5), vec2(4.0, -3.5)].map(|d| at + d);
            painter.add(egui::Shape::line(tick.to_vec(), Stroke::new(2.0, col.text)));
        }
    }
    for (i, c) in g.spec.counts.iter().enumerate() {
        let Some((c, at)) = c.as_ref().and_then(|c| Some((c, count_at(&map, c)?))) else {
            continue;
        };
        let hot = g.hot_count == Some(i) || g.count_drag.is_some_and(|d| d.row == i);
        frame(Rect::from_center_size(at, COUNT_HALF * 2.0), hot);
        let font = FontId::proportional(13.0);
        let text = format!("{}×", c.count);
        painter.text(at, Align2::CENTER_CENTER, text, font, col.text);
    }
    if let Some(v) = g.held().and_then(|i| g.spec.values[i])
        && let Some(p) = painter.ctx().input(|i| i.pointer.latest_pos())
    {
        let text = match v.shape {
            GripShape::Angle { value, .. } => {
                format!("{}°", value_field_text(value, ParamUnit::Angle))
            }
            GripShape::Distance { value, dir, .. } => format!(
                "{} {}",
                value_field_text(value * dir.dot(v.dir).signum(), ParamUnit::Length),
                planora_i18n::current_unit().symbol()
            ),
        };
        let galley = painter.layout_no_wrap(text, FontId::proportional(14.0), col.text);
        let at = p + vec2(16.0, -26.0);
        let bg = Rect::from_min_size(at, galley.size()).expand(4.0);
        painter.rect_filled(bg, 4.0, col.label_bg);
        painter.galley(at, galley, col.text);
    }
}

/// Hilfen für Tests: Bildschirmlage von Pfeil, Schild und Kästchen.
#[doc(hidden)]
pub fn value_point(state: &AppState, rect: Rect, row: usize) -> Option<Pos2> {
    let map = Map { state, rect };
    match state.pattern_grip.as_ref()?.spec.values[row]?.shape {
        GripShape::Distance { at, dir, .. } => {
            let (a, b) = arrow(&map, at, dir)?;
            Some(a + (b - a) * 0.6)
        }
        GripShape::Angle { handle, .. } => map.to_screen(handle),
    }
}

#[doc(hidden)]
pub fn count_point(state: &AppState, rect: Rect, row: usize) -> Option<Pos2> {
    let map = Map { state, rect };
    count_at(&map, &state.pattern_grip.as_ref()?.spec.counts[row]?)
}

#[doc(hidden)]
pub fn box_point(state: &AppState, rect: Rect, id: [i32; 2]) -> Option<Pos2> {
    let map = Map { state, rect };
    let boxes = &state.pattern_grip.as_ref()?.spec.boxes;
    map.to_screen(boxes.iter().find(|b| b.id == id)?.at)
}
