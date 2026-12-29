//! Pfeile des Fensters „Maßstab“ (TP 9 E3, Messung O21): einer bei „Einheitlich“, drei entlang der
//! Weltachsen bei „Nicht einheitlich“. Sie stehen am Punkt, der liegen bleibt.
//!
//! Ein Zug um eine Pfeillänge ändert den Faktor um 1; er rastet nicht und bleibt über 0. Er
//! schreibt in das Feld des Fensters ([`crate::scale_dialog::ScaleDialog`]), ein abgebrochener
//! stellt es wieder her.

use egui::{PointerButton, Pos2, Rect, Shape, Stroke, vec2};
use planora_feature::FieldKey;
use planora_math::DVec3;

use crate::plane_grip::{GripDrag, GripShape, Map, dragged, grip_look};
use crate::sketch_triad::{
    TRIAD_HIT_PX, TRIAD_SIZE_PX, TriadAxis, axis_color, segment_distance, units_per_px_at,
};
use crate::state::AppState;
use crate::theme::{lighten, sketch_colors};
use crate::ucs_grip::{grab_at, mapper};

/// Kleinster und größter Faktor, den ein Zug erreicht. Der größte ist der größte gemessene (S3);
/// tippen lässt sich jeder über 0.
const DRAG_RANGE: (f64, f64) = (0.001, 100_000.0);

/// Die Raumdiagonalen für den Pfeil bei „Einheitlich“, in der Reihenfolge der Wahl.
const DIAGONALS: [DVec3; 4] = [
    DVec3::new(1.0, 1.0, 1.0),
    DVec3::new(-1.0, 1.0, 1.0),
    DVec3::new(1.0, -1.0, 1.0),
    DVec3::new(1.0, 1.0, -1.0),
];

/// Anteil der Pfeillänge, der auf dem Bildschirm zu sehen ist (Sinus des Winkels zum Blick): Unter
/// dem ersten Wert (etwa 20°) wechselt die Diagonale, ab dem zweiten (30°) ist eine wieder
/// wählbar. Der Abstand hält den Pfeil an der Grenze ruhig.
const ACROSS: (f64, f64) = (0.35, 0.5);

/// Ein Pfeil in der Ansicht.
#[derive(Clone, Copy, Debug)]
struct Arrow {
    key: FieldKey,
    at: DVec3,
    dir: DVec3,
    /// Länge im Raum; auf dem Bildschirm ist er immer etwa gleich lang.
    length: f64,
    foot: Pos2,
    tip: Pos2,
}

/// Laufender Zug an einem Pfeil.
#[derive(Clone, Copy, Debug)]
struct ScaleDrag {
    key: FieldKey,
    grip: GripDrag,
    /// Faktor beim Greifen.
    start: f64,
    /// Länge des Pfeils beim Greifen: So viel Weg zählt 1.
    length: f64,
    /// Hat der Zug den Faktor schon geändert? Ein bloßer Klick lässt das Feld, wie es ist.
    moved: bool,
    /// Hatte das Hauptfenster beim Greifen die Tastatur?
    focused: bool,
}

/// Zustand der Pfeile zwischen den Bildern.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScaleGrip {
    hot: Option<FieldKey>,
    drag: Option<ScaleDrag>,
    /// Stelle der Diagonale des einen Pfeils in [`DIAGONALS`]; sie wechselt nie im Zug.
    diagonal: usize,
    /// Der Zug ist abgebrochen oder war nicht möglich: Der Zeiger gehört den Pfeilen noch, bis die
    /// Tasten los sind.
    swallow: bool,
    /// Esc hat in diesem Bild nur den Zug abgebrochen: Das Fenster schließt darauf nicht.
    pub(crate) esc_taken: bool,
}

impl ScaleGrip {
    /// Nehmen die Pfeile den Zeiger?
    fn busy(&self) -> bool {
        self.hot.is_some() || self.drag.is_some() || self.swallow
    }

    /// Bricht einen laufenden Zug ab; `false`, wenn keiner lief.
    pub(crate) fn cancel(&mut self) -> bool {
        self.hot = None;
        let running = self.drag.take().is_some();
        self.swallow |= running;
        running
    }
}

/// Richtung des Pfeils zu `key`. Die des einen Pfeils bei „Einheitlich“ ist nicht gemessen: Eine
/// Raumdiagonale ist in allen sechs Grundansichten zu sehen und zu ziehen.
fn direction(key: FieldKey, diagonal: usize) -> DVec3 {
    axis_of(key).map_or_else(|| DIAGONALS[diagonal].normalize(), TriadAxis::unit)
}

/// Die Diagonale für diese Ansicht: die erste, solange sie deutlich quer zum Blick steht, sonst die
/// nächste, die es tut. `now` ist die bisherige.
fn diagonal(rect: Rect, state: &AppState, now: usize) -> usize {
    let of = || {
        let (at, _) = state.scale_dialog.as_ref()?.grips(state)?;
        let map = mapper(rect, state);
        let length = units_per_px_at(&map, at)? * f64::from(TRIAD_SIZE_PX);
        let foot = map.to_screen3(at)?;
        let across = |k: usize| {
            let tip = map.to_screen3(at + DIAGONALS[k].normalize() * length);
            tip.map_or(0.0, |t| f64::from(foot.distance(t) / TRIAD_SIZE_PX))
        };
        let (leave, enter) = ACROSS;
        let first = across(0);
        if first >= enter || (now == 0 && first >= leave) {
            return Some(0);
        }
        if now != 0 && across(now) >= leave {
            return Some(now);
        }
        (1..DIAGONALS.len()).find(|k| across(*k) >= enter)
    };
    of().unwrap_or(now)
}

fn axis_of(key: FieldKey) -> Option<TriadAxis> {
    match key {
        FieldKey::MassstabX => Some(TriadAxis::X),
        FieldKey::MassstabY => Some(TriadAxis::Y),
        FieldKey::MassstabZ => Some(TriadAxis::Z),
        _ => None,
    }
}

/// Die Pfeile des offenen Fensters; leer ohne Körper oder Punkt.
fn arrows(rect: Rect, state: &AppState) -> Vec<Arrow> {
    let of = || {
        let dialog = state.scale_dialog.as_ref()?;
        let (at, keys) = dialog.grips(state)?;
        let map = mapper(rect, state);
        let length = units_per_px_at(&map, at)? * f64::from(TRIAD_SIZE_PX);
        let foot = map.to_screen3(at)?;
        let arrow = |&key: &FieldKey| {
            let dir = direction(key, dialog.grip.diagonal);
            Some(Arrow {
                key,
                at,
                dir,
                length,
                foot,
                tip: map.to_screen3(at + dir * length)?,
            })
        };
        Some(keys.iter().filter_map(arrow).collect())
    };
    of().unwrap_or_default()
}

/// Der Pfeil unter `p`. Er nimmt den Zeiger bis an den Punkt heran, sonst träfe der Klick dort den
/// Körper dahinter; solange das Feld „Punkt“ wartet, nimmt keiner etwas (siehe [`input`]).
fn hit(arrows: &[Arrow], p: Pos2) -> Option<Arrow> {
    let near = arrows
        .iter()
        .map(|a| (segment_distance(p, a.foot, a.tip), a))
        .filter(|(d, _)| *d <= TRIAD_HIT_PX);
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, a)| *a)
}

/// Beginnt den Zug am Pfeil `a`; `None`, wenn er längs zum Blick steht.
fn grab(rect: Rect, state: &AppState, a: Arrow, p: Pos2, start: f64) -> Option<ScaleDrag> {
    let shape = GripShape::Distance {
        at: a.at,
        dir: a.dir,
        value: 0.0,
    };
    let from = grab_at(rect, state, shape, p)?;
    Some(ScaleDrag {
        key: a.key,
        grip: GripDrag {
            start_value: 0.0,
            start: from,
            shape,
        },
        start,
        length: a.length,
        moved: false,
        focused: false,
    })
}

/// Führt den Zug bis zum Zeiger `p`; liefert den Faktor auf drei Nachkommastellen.
fn drag_to(rect: Rect, state: &AppState, d: &mut ScaleDrag, p: Pos2) -> Option<f64> {
    let by = dragged(&Map { state, rect }, d.grip, p)? / d.length;
    if !by.is_finite() {
        return None;
    }
    let (low, high) = DRAG_RANGE;
    d.moved |= (by * 1000.0).round() != 0.0;
    let factor = ((d.start + by) * 1000.0).round() / 1000.0;
    d.moved.then_some(factor.clamp(low, high))
}

/// Zeiger und Tasten für die Pfeile (nach `hover` wie [`crate::plane_grip::input`]). Liefert
/// `true`, solange ein Pfeil den Zeiger nimmt: Dann wählt ein Klick nichts und die Ansicht dreht
/// nicht.
pub(crate) fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    // Rechnet „OK“ gerade ([`crate::background`]), nimmt das Fenster nichts an.
    if crate::background::running(state) {
        return false;
    }
    let Some(before) = state.scale_dialog.as_ref().map(|d| d.grip) else {
        return false;
    };
    if before.drag.is_none() {
        let next = diagonal(rect, state, before.diagonal);
        if let Some(d) = &mut state.scale_dialog {
            d.grip.diagonal = next;
        }
    }
    let arrows = arrows(rect, state);
    let Some(mut dialog) = state.scale_dialog.take() else {
        return false;
    };
    let mut grip = dialog.grip;
    grip.esc_taken = false;
    let (down, pressed, released, sec_down, sec_pressed, latest, esc, focused, left) =
        ui.input(|i| {
            let left = |e: &egui::Event| matches!(e, egui::Event::WindowFocused(false));
            (
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.secondary_down(),
                i.pointer.button_pressed(PointerButton::Secondary),
                i.pointer.latest_pos(),
                i.key_pressed(egui::Key::Escape),
                i.focused,
                i.events.iter().any(left),
            )
        });
    // Auch das Bild des Loslassens gehört noch den Pfeilen (kein Klick in die Ansicht).
    let mut taken = grip.busy();
    if let Some(mut d) = grip.drag {
        let blurred = left || (d.focused && !focused);
        if sec_pressed || esc || blurred || !arrows.iter().any(|a| a.key == d.key) {
            grip.cancel();
            grip.esc_taken = esc;
            dialog.restore_drag(state);
        } else {
            // Wurde die Taste außerhalb dieser Ansicht losgelassen (anderer Tab), endet der Zug mit
            // dem letzten Stand.
            if (down || released)
                && let Some(factor) = latest.and_then(|p| drag_to(rect, state, &mut d, p))
            {
                dialog.set_drag(state, d.key, factor);
            }
            grip.drag = down.then_some(d);
            if !down {
                dialog.end_drag();
            }
        }
    } else if grip.swallow {
        grip.swallow = down || sec_down;
    } else {
        // Beim Wählen des Punkts sind die Pfeile nur zu sehen: Die Ecken unter ihnen sind wählbar.
        let hot = hover
            .filter(|_| !dialog.picks_point())
            .and_then(|p| hit(&arrows, p));
        grip.hot = hot.map(|a| a.key);
        if pressed
            && !sec_down
            && let Some(a) = hot
        {
            let start = dialog.factor_or_one(state, a.key);
            match hover.and_then(|p| grab(rect, state, a, p, start)) {
                Some(d) => {
                    grip.drag = Some(ScaleDrag { focused, ..d });
                    dialog.begin_drag();
                }
                // Pfeil längs zum Blick: kein Zug, der Klick gehört trotzdem dem Pfeil.
                None => grip.swallow = true,
            }
            // Der Zug nimmt einem Feld die Tastatur: Esc bricht ihn ab.
            ui.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        taken = grip.busy();
    }
    dialog.grip = grip;
    state.scale_dialog = Some(dialog);
    taken
}

/// Zeichnet die Pfeile über der Szene.
pub(crate) fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(dialog) = state.scale_dialog.as_ref() else {
        return;
    };
    let hot = dialog.grip.drag.map(|d| d.key).or(dialog.grip.hot);
    let col = sketch_colors(state.dark);
    for a in arrows(rect, state) {
        let busy = hot == Some(a.key);
        let look = grip_look(busy);
        let base = axis_of(a.key).map_or(col.selected, |axis| axis_color(&col, axis));
        let color = if busy { lighten(base) } else { base };
        painter.line_segment([a.foot, a.tip], Stroke::new(look.width, color));
        // Ein Pfeil, der fast auf den Betrachter zeigt, hat keine Spitze.
        if a.foot.distance(a.tip) > look.head_len {
            let v = (a.tip - a.foot).normalized();
            let n = vec2(-v.y, v.x) * look.head_half;
            let back = a.tip - v * look.head_len;
            painter.add(Shape::convex_polygon(
                vec![a.tip, back + n, back - n],
                color,
                Stroke::NONE,
            ));
        }
    }
}

/// Hilfe für Tests: Bildschirmlage der Spitze des Pfeils `key`.
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, key: FieldKey) -> Option<Pos2> {
    let arrows = arrows(rect, state);
    arrows.into_iter().find(|a| a.key == key).map(|a| a.tip)
}
