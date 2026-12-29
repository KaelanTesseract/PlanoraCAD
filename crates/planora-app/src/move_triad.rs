//! Triade der „Freien Verschiebung“ (TP 9 E1, Messung O5 bis O10): drei Pfeile, drei Ebenen und
//! drei Drehgriffe in der Ansicht. Bild und Treffer sind die der Skizzentriade
//! ([`crate::sketch_triad`]), der Zug rechnet wie bei den BKS-Griffen ([`crate::ucs_grip`]).
//!
//! [`MoveTriad`] hält Drehpunkt, Achsen und die Bewegung des Fensters; die Zahlen dazu stehen in
//! dessen Feldern ([`crate::move_dialog::MoveDialog`]). Ein Zug schreibt in diese Felder, ein
//! abgebrochener stellt sie wieder her. Beim Wählen des Drehpunkts treffen Klicks die bewegten
//! Körper dort, wo die Vorschau sie zeigt ([`PlacedPick`]).

use crate::move_dialog::MoveSlot;
use crate::plane_grip::{GripDrag, GripShape, Map, dragged, signed_deg};
use crate::sketch_triad::{
    TRIAD_SIZE_PX, Triad, TriadAxis, TriadLayout, TriadPart, TriadPlane, triad_hit, triad_layout,
    triad_paint, units_per_px_at,
};
use crate::state::{AppState, MAX_COORD_MM};
use crate::theme::sketch_colors;
use crate::ucs_grip::{grab_at, mapper, nearest_grip, on_arc_plane, paint_heads};
use egui::{PointerButton, Pos2, Rect};
use planora_feature::FieldKey;
use planora_math::{DMat3, DMat4, DQuat, DVec3, Frame};

/// Raster der Drehgriffe in Grad (O7).
pub const ANGLE_STEP_DEG: f64 = 5.0;
/// So breit ist eine Stufe des Abstands auf dem Bildschirm mindestens (Pixel).
const MIN_STEP_PX: f64 = 6.0;

/// Felder „Abstand X/Y/Z“ und „X-/Y-/Z-Winkel“ in der Reihenfolge der Achsen.
const DISTANCES: [FieldKey; 3] = [FieldKey::X, FieldKey::Y, FieldKey::Z];
const ANGLES: [FieldKey; 3] = [FieldKey::WinkelX, FieldKey::WinkelY, FieldKey::WinkelZ];

/// Raster des Abstands beim Ziehen: die kleinste Zahl aus 1-2-5·10ⁿ mm, die bei `units_per_px`
/// mm je Bildpunkt mindestens 6 Pixel breit ist.
pub fn drag_step_mm(units_per_px: f64) -> f64 {
    let min = units_per_px * MIN_STEP_PX;
    if !min.is_finite() || min <= 0.0 {
        return 1.0;
    }
    let exp = min.log10().floor() as i32;
    // Als Bruch, damit aus 0,1 mm genau diese Zahl wird.
    let power = |n: i32| {
        if n < 0 {
            1.0 / 10f64.powi(-n)
        } else {
            10f64.powi(n)
        }
    };
    [1.0, 2.0, 5.0]
        .into_iter()
        .map(|m| m * power(exp))
        .find(|s| *s >= min * (1.0 - 1e-9))
        .unwrap_or_else(|| power(exp + 1))
}

/// `value` auf das nächste Vielfache von `step`.
fn snapped(value: f64, step: f64) -> f64 {
    let n = (value / step).round();
    let out = if step < 1.0 {
        n / (1.0 / step).round()
    } else {
        n * step
    };
    // Aus −0 wird 0: Das Feld zeigt kein „-0“.
    out + 0.0
}

/// Triade und Bewegung der freien Verschiebung. Die Körper stehen bei `live · done`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveTriad {
    /// Drehpunkt und Achsen, von denen aus die Felder zählen (Lage vor `live`).
    pub triad: Triad,
    /// Übernommene Bewegung der früheren Griffe.
    pub done: DMat4,
    /// Bewegung aus den Feldern; Ruhe, solange eines ungültig ist.
    pub live: DMat4,
}

impl Default for MoveTriad {
    fn default() -> Self {
        MoveTriad {
            triad: Triad::default(),
            done: DMat4::IDENTITY,
            live: DMat4::IDENTITY,
        }
    }
}

impl MoveTriad {
    /// Gesamte Bewegung der Körper.
    pub fn total(&self) -> DMat4 {
        self.live * self.done
    }

    /// Die Triade, wie die Ansicht sie zeigt: Sie wandert mit den Körpern.
    pub fn shown(&self) -> Triad {
        let (_, turn, _) = self.live.to_scale_rotation_translation();
        Triad {
            origin: self.live.transform_point3(self.triad.origin),
            rot: (turn * self.triad.rot).normalize(),
            ..self.triad
        }
    }

    /// Die Bewegung aus Abstand (mm) und Winkeln (Grad, `Rx · Ry · Rz`) entlang der Triade (O6).
    pub fn motion(&self, distance: DVec3, angles: [f64; 3]) -> DMat4 {
        let [x, y, z] = angles.map(f64::to_radians);
        let local =
            DQuat::from_rotation_x(x) * DQuat::from_rotation_y(y) * DQuat::from_rotation_z(z);
        let Triad { origin, rot, .. } = self.triad;
        let turn = (rot * local * rot.inverse()).normalize();
        DMat4::from_rotation_translation(turn, origin + rot * distance - turn * origin)
    }

    /// Der nächste Griff beginnt: Die bisherige Bewegung ist übernommen, die Triade steht an ihrer
    /// neuen Stelle (O8). Die Felder leert der Aufrufer.
    pub fn commit_handle(&mut self) {
        // Aus Drehung und Verschiebung neu gebaut, damit die Matrix über viele Griffe starr bleibt.
        let (_, turn, shift) = self.total().to_scale_rotation_translation();
        self.triad = self.shown();
        self.done = DMat4::from_rotation_translation(turn.normalize(), shift);
        self.live = DMat4::IDENTITY;
    }

    /// Stellt die Triade auf `frame`; die Körper bleiben stehen.
    pub fn place(&mut self, frame: &Frame) {
        self.commit_handle();
        self.triad = Triad {
            origin: frame.origin,
            rot: DQuat::from_mat3(&DMat3::from_cols(frame.x, frame.y, frame.z)).normalize(),
            ..Triad::default()
        };
    }
}

/// Laufender Zug an einem Griff.
#[derive(Clone, Copy, Debug)]
struct MoveDrag {
    part: TriadPart,
    /// Die gezeigte Triade beim Greifen: Der Zug rechnet gegen sie, nicht gegen die mitwandernde.
    base: Triad,
    /// Pfeil oder Drehgriff in der Form der Ebenen-Griffe; bei einer Ebene `None`.
    grip: Option<GripDrag>,
    /// Gefasster Punkt (Ebene).
    start: DVec3,
    /// Bisheriger Drehwinkel (Bogenmaß) ohne Raster, über ±180° hinweg durchgezählt.
    raw: f64,
    /// Hat der Zug schon etwas bewegt? Ein bloßer Klick lässt Felder und Triade, wie sie sind.
    moved: bool,
    /// Hatte das Hauptfenster beim Greifen die Tastatur?
    focused: bool,
}

/// Zustand der Griffe zwischen den Bildern.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TriadGrip {
    hot: Option<TriadPart>,
    drag: Option<MoveDrag>,
    /// Der Zug ist abgebrochen oder war nicht möglich: Der Zeiger gehört den Griffen noch, bis die
    /// Tasten los sind.
    swallow: bool,
    /// Esc hat in diesem Bild nur den Zug abgebrochen: Das Fenster schließt darauf nicht.
    pub(crate) esc_taken: bool,
}

impl TriadGrip {
    /// Nehmen die Griffe den Zeiger?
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

/// Bild der Triade `t`; Drehgriffe und Ebenen auf der Kante zum Blick fehlen, denn sie lassen
/// sich dort nicht ziehen.
fn layout(rect: Rect, state: &AppState, t: &Triad) -> Option<TriadLayout> {
    let map = mapper(rect, state);
    let mut l = triad_layout(t, &map, TRIAD_SIZE_PX)?;
    let usable = |a: TriadAxis| on_arc_plane(&map, t.origin, t.axis(a), l.center).is_some();
    let turns = TriadAxis::ALL.map(usable);
    for (k, plane) in TriadPlane::ALL.into_iter().enumerate() {
        if !turns[plane.normal_axis().index()] {
            l.squares[k] = None;
        }
    }
    for (arc, turns) in l.arcs.iter_mut().zip(turns) {
        if !turns {
            arc.clear();
        }
    }
    Some(l)
}

/// Der Griff unter `p`: Ebenen zuerst, sonst der nächste Pfeil oder Bogen.
fn hit(l: &TriadLayout, p: Pos2) -> Option<TriadPart> {
    match triad_hit(l, p) {
        Some(TriadPart::Plane(plane)) => Some(TriadPart::Plane(plane)),
        _ => nearest_grip(l, p),
    }
}

/// Beginnt den Zug am Griff `part` der Triade `t`; `None`, wenn der Blick zu flach darauf fällt.
fn grab(rect: Rect, state: &AppState, t: Triad, part: TriadPart, p: Pos2) -> Option<MoveDrag> {
    let shape = match part {
        TriadPart::Axis(a) => Some(GripShape::Distance {
            at: t.origin,
            dir: t.axis(a),
            value: 0.0,
        }),
        TriadPart::Handle(a) => Some(GripShape::Angle {
            center: t.origin,
            axis: t.axis(a),
            // Nur für das Bild des Ebenen-Griffs; der Zug braucht ihn nicht.
            handle: t.origin,
            value: 0.0,
        }),
        TriadPart::Plane(_) => None,
    };
    let start = match (shape, part) {
        (Some(shape), _) => grab_at(rect, state, shape, p)?,
        (None, TriadPart::Plane(plane)) => on_arc_plane(
            &mapper(rect, state),
            t.origin,
            t.axis(plane.normal_axis()),
            p,
        )?,
        _ => return None,
    };
    Some(MoveDrag {
        part,
        base: t,
        grip: shape.map(|shape| GripDrag {
            start_value: 0.0,
            start,
            shape,
        }),
        start,
        raw: 0.0,
        moved: false,
        focused: false,
    })
}

/// Führt den Zug bis zum Zeiger `p`; liefert die gerasterten Werte der betroffenen Felder.
fn drag_to(
    rect: Rect,
    state: &AppState,
    d: &mut MoveDrag,
    p: Pos2,
) -> Option<Vec<(FieldKey, f64)>> {
    let map = mapper(rect, state);
    let step = || units_per_px_at(&map, d.base.origin).map(drag_step_mm);
    let values = match d.part {
        TriadPart::Axis(a) => {
            let v = dragged(&Map { state, rect }, d.grip?, p)?;
            vec![(DISTANCES[a.index()], snapped(v, step()?))]
        }
        TriadPart::Plane(plane) => {
            let normal = d.base.axis(plane.normal_axis());
            let by = on_arc_plane(&map, d.base.origin, normal, p)? - d.start;
            let step = step()?;
            let (u, v) = plane.axes();
            [u, v]
                .map(|a| (DISTANCES[a.index()], snapped(by.dot(d.base.axis(a)), step)))
                .to_vec()
        }
        TriadPart::Handle(a) => {
            let grip = d.grip?;
            let now = grab_at(rect, state, grip.shape, p)?;
            let raw = signed_deg(grip.start, now, d.base.axis(a)).to_radians();
            d.raw = crate::sketch_grips::unwrapped_angle(d.raw, raw);
            vec![(
                ANGLES[a.index()],
                snapped(d.raw.to_degrees(), ANGLE_STEP_DEG),
            )]
        }
    };
    if values
        .iter()
        .any(|(_, v)| !v.is_finite() || v.abs() > MAX_COORD_MM)
    {
        return None;
    }
    d.moved |= values.iter().any(|(_, v)| *v != 0.0);
    d.moved.then_some(values)
}

/// Zeiger und Tasten für die Griffe (nach `hover` wie [`crate::plane_grip::input`]). Liefert
/// `true`, solange ein Griff den Zeiger nimmt: Dann wählt ein Klick nichts und die Ansicht dreht
/// nicht.
pub(crate) fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    // Rechnet „OK“ gerade ([`crate::background`]), nimmt das Fenster nichts an.
    if crate::background::running(state) {
        return false;
    }
    let Some(mut dialog) = state.move_dialog.take() else {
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
    // Auch das Bild des Loslassens gehört noch den Griffen (kein Klick in die Ansicht).
    let mut taken = grip.busy();
    if let Some(mut d) = grip.drag {
        let blurred = left || (d.focused && !focused);
        if sec_pressed || esc || blurred || !dialog.triad_shown() {
            grip.cancel();
            grip.esc_taken = esc;
            dialog.restore_drag(state);
        } else {
            // Wurde die Taste außerhalb dieser Ansicht losgelassen (anderer Tab), endet der Zug mit
            // dem letzten Stand.
            if (down || released)
                && let Some(values) = latest.and_then(|p| drag_to(rect, state, &mut d, p))
            {
                dialog.set_drag(state, &values);
            }
            grip.drag = down.then_some(d);
            if !down {
                dialog.end_drag();
            }
        }
    } else if grip.swallow {
        grip.swallow = down || sec_down;
    } else {
        // Beim Wählen des Drehpunkts sind die Griffe nur zu sehen: Der Körper bleibt stehen, und
        // die Punkte unter ihnen sind wählbar.
        let active = dialog.triad_shown() && dialog.active() != MoveSlot::Pivot;
        let t = dialog.triad().shown();
        grip.hot = hover
            .filter(|_| active)
            .and_then(|p| layout(rect, state, &t).and_then(|l| hit(&l, p)));
        if pressed
            && !sec_down
            && let Some(part) = grip.hot
        {
            match hover.and_then(|p| grab(rect, state, t, part, p)) {
                Some(d) => {
                    grip.drag = Some(MoveDrag { focused, ..d });
                    dialog.begin_drag();
                }
                // Pfeil längs zum Blick: kein Zug, der Klick gehört trotzdem dem Griff.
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
    state.move_dialog = Some(dialog);
    taken
}

/// Zeichnet die Triade über der Szene.
pub(crate) fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(d) = state.move_dialog.as_ref().filter(|d| d.triad_shown()) else {
        return;
    };
    let t = d.triad().shown();
    let Some(l) = layout(rect, state, &t) else {
        return;
    };
    let col = sketch_colors(state.dark);
    let hot = d.grip.drag.map(|d| d.part).or(d.grip.hot);
    triad_paint(painter, &l, &t, hot, None, &col);
    paint_heads(painter, &l, hot, &col);
}

/// Hilfe für Tests: Bildschirmlage eines Griffs (Pfeilspitze, Mitte des Bogens oder der Ebene).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, part: TriadPart) -> Option<Pos2> {
    let d = state.move_dialog.as_ref().filter(|d| d.triad_shown())?;
    let l = layout(rect, state, &d.triad().shown())?;
    match part {
        TriadPart::Axis(a) => l.tips[a.index()],
        TriadPart::Handle(a) => {
            let arc = &l.arcs[a.index()];
            arc.get(arc.len() / 2).copied()
        }
        TriadPart::Plane(plane) => {
            let k = TriadPlane::ALL.into_iter().position(|q| q == plane)?;
            let [a, _, c, _] = l.squares[k]?;
            Some(a + (c - a) * 0.5)
        }
    }
}

/// Körper, die Klicks dort treffen, wo die Vorschau sie zeigt (nur beim Wählen des Drehpunkts).
#[derive(Clone, Debug)]
pub(crate) struct PlacedPick {
    bodies: Vec<usize>,
    /// Von der gezeigten Lage zurück in die des Dokuments.
    pub(crate) back: DMat4,
    /// Von der Lage des Dokuments in die gezeigte.
    pub(crate) matrix: DMat4,
    keep_original: bool,
}

/// Lagen, an denen der Körper `body` zu treffen ist: `false` die des Dokuments, `true` die der
/// Vorschau (mit „Kopie erstellen“ beide).
pub(crate) fn places(placed: Option<&PlacedPick>, body: usize) -> &'static [bool] {
    match placed {
        Some(p) if p.bodies.contains(&body) => {
            if p.keep_original {
                &[false, true]
            } else {
                &[true]
            }
        }
        _ => &[false],
    }
}

impl AppState {
    /// Die Vorschau für Klicks, solange das Fenster auf den Drehpunkt wartet; sonst `None` (die
    /// Bezüge der übrigen Felder gelten der Lage im Dokument).
    pub(crate) fn placed_pick(&self) -> Option<PlacedPick> {
        let dialog = self.move_dialog.as_ref()?;
        if dialog.active() != MoveSlot::Pivot {
            return None;
        }
        let p = self.move_preview.as_ref()?;
        Some(PlacedPick {
            bodies: p
                .bodies
                .iter()
                .filter_map(|b| self.body_index(*b))
                .collect(),
            back: p.matrix.inverse(),
            matrix: p.matrix,
            keep_original: p.keep_original,
        })
    }
}
