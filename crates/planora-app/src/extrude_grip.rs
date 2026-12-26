//! Ziehgriffe am Fenster „Extrudieren“ (TP 5a, Task 9, Spec §7), wie in Fusion: ein Pfeil je
//! Seite am Ende der Extrusion für den Abstand und ein Drehpfeil für den Konuswinkel der Seite 1.
//! Das Fenster meldet die Lage über [`ExtrudeForm::grip`](crate::extrude_dialog::ExtrudeForm::grip)
//! als [`ExtrudeGripSpec`] in [`AppState::extrude_grip`]; die Ansicht liest Zeiger und Tasten
//! ([`input`]), zeichnet ([`paint`]) und legt den gezogenen Wert als [`GripMove`] ab, den das
//! Fenster in sein Feld übernimmt. Zugmathematik, Fangen und Zeichnen sind die des
//! Ebenen-Griffs ([`crate::plane_grip`]).

use crate::plane_grip::{
    ARROW_PX, GripDrag, GripShape, Map, PlaneGrip, dragged, grab, nearest, paint_one,
};
use crate::state::AppState;
use egui::{PointerButton, Pos2, Rect};
use planora_math::DVec3;

/// Raster gezogener Längen (mm).
pub const LENGTH_STEP: f64 = 0.1;
/// Raster gezogener Winkel (Grad).
pub const ANGLE_STEP: f64 = 0.5;
/// Abstand des Drehgriffs vom Ende der Extrusion zur Seite in Pixeln.
const TAPER_SIDE_PX: f32 = 60.0;
/// Größter Betrag des Konuswinkels (Grad, ausschließlich): Fenster und Griff lassen nur Winkel
/// in (−89°, 89°) zu; der Griff hält auf dem Raster bei ±88,5° an (Handtest F5).
pub const TAPER_LIMIT: f64 = 89.0;

/// Lage der Griffe: Ursprung und Richtung der (ggf. verschobenen) Profilebene, die Abstände der
/// Seiten und der Konuswinkel der Seite 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrudeGripSpec {
    /// Ursprung der Extrusion (Profilebene, bei Start „Versatz“ bzw. „Objekt“ verschoben).
    pub origin: DVec3,
    /// Einheitsvektor der Extrusionsrichtung (Normale der Profilebene).
    pub dir: DVec3,
    /// Abstand der Seite 1 entlang `dir` (bei „Symmetrisch“ wie eingegeben; negativ geht gegen
    /// `dir`).
    pub side1: f64,
    /// Abstand der Seite 2 bei „Zwei Seiten“ (entgegen `dir`).
    pub side2: Option<f64>,
    /// Der Drehgriff für den Konuswinkel der Seite 1 wird gezeigt.
    pub taper_handle: bool,
    /// Konuswinkel der Seite 1 in Grad (Wert des Drehgriffs).
    pub taper: f64,
}

/// Ein gezogener Wert, schon auf 0,1 mm bzw. 0,5° gerastert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripMove {
    Side1(f64),
    Side2(f64),
    Taper(f64),
}

/// Auf das Raster `step` runden (ohne Rundungsrauschen und ohne „−0“).
pub fn snap(v: f64, step: f64) -> f64 {
    let r = ((v / step).round() * step * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// Zeiger und Tasten eines Bildes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub down: bool,
    pub pressed: bool,
    pub pos: Option<Pos2>,
    /// Rechte Maustaste in diesem Bild gedrückt.
    pub secondary: bool,
    /// Esc in diesem Bild (nicht beim Tippen in ein Feld).
    pub esc: bool,
}

/// Die Griffe (Seite 1, Seite 2, Konuswinkel) und ihr Zustand zwischen den Bildern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtrudeGrips {
    pub spec: ExtrudeGripSpec,
    grips: [Option<PlaneGrip>; 3],
    /// Neuester gezogener Wert, den das Fenster noch nicht abgeholt hat.
    pending: Option<GripMove>,
    /// Ein Zug wurde mit Esc oder Rechtsklick abgebrochen (das Fenster stellt das Feld zurück).
    cancelled: bool,
}

impl ExtrudeGrips {
    /// Griffe zur Lage `spec`; Zug und Zeigerzustand der Griffe bleiben, die schon da waren.
    pub fn follow(old: Option<ExtrudeGrips>, spec: ExtrudeGripSpec) -> ExtrudeGrips {
        let prev = old.map(|o| o.grips).unwrap_or([None; 3]);
        let mut grips = [None; 3];
        for (i, slot) in grips.iter_mut().enumerate() {
            if let Some(shape) = placeholder(&spec, i) {
                *slot = Some(PlaneGrip::follow(prev[i], shape));
            }
        }
        ExtrudeGrips {
            spec,
            grips,
            pending: old.and_then(|o| o.pending),
            cancelled: old.is_some_and(|o| o.cancelled),
        }
    }

    /// Nimmt ein Griff den Zeiger (unter dem Zeiger oder im Zug)?
    pub fn busy(&self) -> bool {
        self.grips.iter().flatten().any(PlaneGrip::busy)
    }

    /// Zieht gerade ein Griff?
    pub fn dragging(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.drag.is_some())
    }

    /// Der Griff, der gerade gezogen wird (0: Seite 1, 1: Seite 2, 2: Konuswinkel).
    pub fn drag_index(&self) -> Option<usize> {
        self.grips
            .iter()
            .position(|g| g.is_some_and(|g| g.drag.is_some()))
    }

    /// Hat Esc in diesem Bild nur einen Zug abgebrochen (das Fenster schließt darauf nicht)?
    pub fn esc_taken(&self) -> bool {
        self.grips.iter().flatten().any(|g| g.esc_taken)
    }

    /// Holt den neuesten gezogenen Wert ab.
    pub fn take_move(&mut self) -> Option<GripMove> {
        self.pending.take()
    }

    /// Holt ab, ob ein Zug abgebrochen wurde.
    pub fn take_cancel(&mut self) -> bool {
        std::mem::take(&mut self.cancelled)
    }

    /// Der Griff `i` (0: Seite 1, 1: Seite 2, 2: Konuswinkel), soweit es ihn gibt.
    pub fn grip(&self, i: usize) -> Option<PlaneGrip> {
        self.grips.get(i).copied().flatten()
    }
}

/// Text der Zahl am Zeiger beim Ziehen des Griffs `i`: der Wert wie im Feld, mit Einheit (mm
/// bzw. die Anzeigeeinheit, Grad beim Konuswinkel).
pub fn value_label(spec: &ExtrudeGripSpec, i: usize) -> Option<String> {
    use crate::formula_field::value_field_text;
    use planora_feature::ParamUnit;
    let length = |v: f64| {
        format!(
            "{} {}",
            value_field_text(v, ParamUnit::Length),
            planora_i18n::current_unit().symbol()
        )
    };
    match i {
        0 => Some(length(spec.side1)),
        1 => spec.side2.map(length),
        _ => spec
            .taper_handle
            .then(|| format!("{}°", value_field_text(spec.taper, ParamUnit::Angle))),
    }
}

/// Vorläufige Form eines Griffs ohne Kamera (der Drehgriff bekommt seine Lage erst in der
/// Ansicht, [`shape_of`]).
fn placeholder(spec: &ExtrudeGripSpec, i: usize) -> Option<GripShape> {
    match i {
        // Bei negativem Abstand zeigt die Pfeilspitze in die Extrusionsrichtung (wie Fusion,
        // Handtest A4): Richtung und Wert des Pfeils kehren sich um ([`flip_sign`]).
        0 => {
            let s = if spec.side1 < 0.0 { -1.0 } else { 1.0 };
            Some(GripShape::Distance {
                at: spec.origin + spec.dir * spec.side1,
                dir: spec.dir * s,
                value: spec.side1 * s,
            })
        }
        1 => spec.side2.map(|d| {
            let s = if d < 0.0 { -1.0 } else { 1.0 };
            GripShape::Distance {
                at: spec.origin - spec.dir * d,
                dir: -spec.dir * s,
                value: d * s,
            }
        }),
        _ => spec.taper_handle.then_some(GripShape::Angle {
            center: spec.origin,
            axis: spec.dir,
            handle: spec.origin,
            value: spec.taper,
        }),
    }
}

/// ±1: Faktor zwischen dem Wert eines Abstandspfeils und dem Abstand im Feld (−1, wenn der Pfeil
/// bei negativem Abstand umgedreht ist, [`placeholder`]).
fn flip_sign(spec: &ExtrudeGripSpec, i: usize, shape: GripShape) -> f64 {
    match shape {
        GripShape::Distance { dir, .. } => {
            let base = if i == 0 { spec.dir } else { -spec.dir };
            if dir.dot(base) < 0.0 { -1.0 } else { 1.0 }
        }
        GripShape::Angle { .. } => 1.0,
    }
}

/// Ein Einheitsvektor senkrecht zu `dir` (fest, ohne Bezug zur Skizze).
fn perpendicular(dir: DVec3) -> DVec3 {
    let helper = if dir.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    dir.cross(helper).normalize_or_zero()
}

/// Form des Griffs `i` in der Ansicht `map`. Der Drehgriff sitzt am Ende der Seite 1 seitlich
/// versetzt; sein Arm folgt der Wand zurück zur Profilebene und kippt mit dem Konuswinkel
/// (positiv: die Wand läuft zum Ende hin nach innen, wie in Fusion).
fn shape_of(map: &Map, spec: &ExtrudeGripSpec, i: usize) -> Option<GripShape> {
    if i != 2 {
        return placeholder(spec, i);
    }
    if !spec.taper_handle {
        return None;
    }
    let end = spec.origin + spec.dir * spec.side1;
    let u = perpendicular(spec.dir);
    let side = map.world_len(end, u, TAPER_SIDE_PX)?;
    let center = end + u * side;
    let len = map.world_len(center, spec.dir, ARROW_PX)?;
    let axis = u.cross(spec.dir);
    let q = glam::DQuat::from_axis_angle(axis, spec.taper.to_radians());
    Some(GripShape::Angle {
        center,
        axis,
        handle: center + q * (-spec.dir * len),
        value: spec.taper,
    })
}

/// Der gezogene Wert `v` des Griffs `i`, gerastert.
fn move_of(i: usize, v: f64) -> GripMove {
    match i {
        0 => GripMove::Side1(snap(v, LENGTH_STEP)),
        1 => GripMove::Side2(snap(v, LENGTH_STEP)),
        _ => GripMove::Taper(
            snap(v, ANGLE_STEP).clamp(-(TAPER_LIMIT - ANGLE_STEP), TAPER_LIMIT - ANGLE_STEP),
        ),
    }
}

/// Winkel (Grad) des Bildschirmpunkts `q` um den Drehpunkt des Konusgriffs, gemessen gegen den
/// Arm bei 0° und mit dem Vorzeichen des Konuswinkels (wie in Fusion: der Winkel folgt der
/// Zeigerlage relativ zum Arm, nicht der Pixelstrecke). `None`, wenn der Griff auf dem Bildschirm
/// keine Fläche hat (Drehebene steht quer zur Blickrichtung).
fn taper_screen_deg(map: &Map, shape: GripShape, q: Pos2) -> Option<f64> {
    let (pivot, r, sign) = taper_screen_frame(map, shape)?;
    let v = q - pivot;
    let deg = (r.x * v.y - r.y * v.x)
        .atan2(r.x * v.x + r.y * v.y)
        .to_degrees() as f64;
    Some(deg * f64::from(sign))
}

/// Stelle des Drehgriffs in [`grip_start`] und [`drag_value`].
pub(crate) const TURN: usize = 2;

/// Drehpunkt und 0°-Arm des Konusgriffs auf dem Bildschirm und das Vorzeichen, mit dem eine
/// Drehung auf dem Bildschirm in den Konuswinkel eingeht. `None`, wenn die Drehung von vorn
/// nicht zu sehen ist (Achse zeigt auf den Betrachter).
pub(crate) fn taper_screen_frame(map: &Map, shape: GripShape) -> Option<(Pos2, egui::Vec2, f32)> {
    let GripShape::Angle {
        center,
        axis,
        handle,
        value,
    } = shape
    else {
        return None;
    };
    let zero = glam::DQuat::from_axis_angle(axis, -value.to_radians()) * (handle - center);
    let plus = glam::DQuat::from_axis_angle(axis, 10f64.to_radians()) * zero;
    let pivot = map.to_screen(center)?;
    let r = map.to_screen(center + zero)? - pivot;
    let t = map.to_screen(center + plus)? - pivot;
    let turn = r.x * t.y - r.y * t.x;
    if r.length() < 1.0 || turn.abs() < 1e-3 * r.length() * t.length() {
        return None;
    }
    Some((pivot, r, turn.signum()))
}

/// Weltpunkt, an dem der Zug am Griff `i` beginnt: beim Konusgriff ein Punkt auf dem Sehstrahl
/// durch den Zeiger (in Tiefe des Drehpunkts, sein Bildpunkt ist der Zeiger), sonst wie beim
/// Ebenen-Griff.
pub(crate) fn grip_start(map: &Map, i: usize, shape: GripShape, q: Pos2) -> Option<DVec3> {
    match shape {
        GripShape::Angle { center, .. } if i == 2 => {
            let (o, dir) = map.ray(q);
            Some(o + dir * (center - o).dot(dir))
        }
        _ => grab(map, shape, q),
    }
}

/// Gezogener Wert des Griffs `i`: beim Konusgriff der Startwert plus die Drehung des Zeigers um
/// den Drehpunkt auf dem Bildschirm (Zeiger beim Greifen: Bildpunkt von `d.start`), sonst wie
/// beim Ebenen-Griff.
pub(crate) fn drag_value(map: &Map, i: usize, d: GripDrag, q: Pos2) -> Option<f64> {
    if i != 2 {
        return dragged(map, d, q);
    }
    let from = map.to_screen(d.start)?;
    let a = taper_screen_deg(map, d.shape, from)?;
    let b = taper_screen_deg(map, d.shape, q)?;
    // Über ±180° hinaus nicht springen.
    let delta = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    Some(d.start_value + delta)
}

/// Ein Bild der Griffe: Zeiger und Tasten rein, neuer Wert raus. Zieht einer, gilt nur er; sonst
/// ist nur der Griff unter dem Zeiger `hover` „heiß“. Der Wert geht zugleich an
/// [`ExtrudeGrips::take_move`]; ein Abbruch (Esc, Rechtsklick) an [`ExtrudeGrips::take_cancel`].
pub fn grip_input(
    state: &mut AppState,
    rect: Rect,
    hover: Option<Pos2>,
    p: Pointer,
) -> Option<GripMove> {
    let mut eg = state.extrude_grip.take()?;
    let found = {
        let map = Map {
            state: &*state,
            rect,
        };
        step(&map, &mut eg, hover, p)
    };
    state.extrude_grip = Some(eg);
    found
}

fn step(map: &Map, eg: &mut ExtrudeGrips, hover: Option<Pos2>, p: Pointer) -> Option<GripMove> {
    let spec = eg.spec;
    for (i, g) in eg.grips.iter_mut().enumerate() {
        if let Some(g) = g
            && let Some(shape) = shape_of(map, &spec, i)
        {
            g.shape = shape;
        }
    }
    let mut found = None;
    let dragging = eg
        .grips
        .iter()
        .position(|g| g.is_some_and(|g| g.drag.is_some()));
    if let Some(i) = dragging {
        let mut cancelled = false;
        if let Some(g) = eg.grips[i].as_mut()
            && let Some(d) = g.drag
        {
            if p.secondary || p.esc {
                // Wie beim Ebenen-Griff: Esc oder Rechtsklick nimmt nur den Zug zurück.
                g.drag = None;
                g.moved = None;
                g.esc_taken = p.esc;
                cancelled = true;
            } else if p.down {
                if let Some(v) = p.pos.and_then(|q| drag_value(map, i, d, q))
                    && v.is_finite()
                    // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
                    && (v - d.start_value).abs() > 1e-9
                {
                    found = Some(move_of(i, v * flip_sign(&spec, i, d.shape)));
                }
            } else {
                g.drag = None;
            }
        }
        if cancelled {
            eg.cancelled = true;
            eg.pending = None;
        }
        // Die anderen Griffe warten, solange einer zieht.
        for (j, g) in eg.grips.iter_mut().enumerate() {
            if let Some(g) = g
                && j != i
            {
                g.hot = false;
            }
        }
    } else {
        let near = hover.and_then(|q| nearest(map, &eg.grips, q));
        for (j, g) in eg.grips.iter_mut().enumerate() {
            if let Some(g) = g {
                g.hot = near == Some(j);
            }
        }
        if p.pressed
            && let Some(j) = near
            && let Some(q) = hover
            && let Some(g) = eg.grips[j].as_mut()
            && let Some(start) = grip_start(map, j, g.shape, q)
        {
            g.drag = Some(GripDrag {
                start_value: g.shape.value(),
                start,
                shape: g.shape,
            });
        }
    }
    if found.is_some() {
        eg.pending = found;
    }
    found
}

/// Zeiger und Tasten für die Griffe des Fensters „Extrudieren“ (nach `hover` wie
/// [`crate::plane_grip::input`]). Liefert `true`, solange ein Griff den Zeiger nimmt (dann wählt
/// ein Klick nichts und die Ansicht dreht nicht).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.extrude_grip.is_none() {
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
    state.extrude_grip.as_ref().is_some_and(ExtrudeGrips::busy)
}

/// Zeichnet die Griffe (über der Szene).
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(eg) = state.extrude_grip.as_ref() else {
        return;
    };
    let map = Map { state, rect };
    for i in 0..3 {
        if let Some(mut g) = eg.grip(i) {
            if let Some(shape) = shape_of(&map, &eg.spec, i) {
                g.shape = shape;
            }
            paint_one(painter, rect, state, g);
        }
    }
    // Beim Ziehen die Zahl am Zeiger.
    if let Some(i) = eg.drag_index()
        && let Some(text) = value_label(&eg.spec, i)
        && let Some(p) = painter.ctx().input(|i| i.pointer.latest_pos())
    {
        // Farben wie beim Maßtext (Theme), damit die Zahl in hell und dunkel lesbar bleibt.
        let col = crate::theme::sketch_colors(state.dark);
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(14.0), col.text);
        let at = p + egui::vec2(16.0, -26.0);
        let bg = Rect::from_min_size(at, galley.size()).expand(4.0);
        painter.rect_filled(bg, 4.0, col.label_bg);
        painter.galley(at, galley, col.text);
    }
}

/// Hilfe für Tests: Bildschirmlage des Griffs `i` (60 % auf dem Pfeil bzw. Mitte des Drehpfeils).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, i: usize) -> Option<Pos2> {
    let eg = state.extrude_grip.as_ref()?;
    let map = Map { state, rect };
    match shape_of(&map, &eg.spec, i)? {
        GripShape::Distance { at, dir, .. } => {
            let (a, b) = crate::plane_grip::arrow(&map, at, dir)?;
            Some(a + (b - a) * 0.6)
        }
        GripShape::Angle { handle, .. } => map.to_screen(handle),
    }
}

/// Hilfe für Tests: Weltpunkt, den der Zeiger für den Wert `v` des Griffs `i` anpeilen muss,
/// wenn der Zug am Bildschirmpunkt `from` (auf dem Pfeil bzw. am Drehgriff) begann.
#[doc(hidden)]
pub fn world_for(state: &AppState, rect: Rect, i: usize, from: Pos2, v: f64) -> Option<Pos2> {
    let eg = state.extrude_grip.as_ref()?;
    let map = Map { state, rect };
    let shape = shape_of(&map, &eg.spec, i)?;
    if i == 2
        && let GripShape::Angle { value, .. } = shape
    {
        // Wie beim Ziehen: Drehung des Zeigers um den Drehpunkt auf dem Bildschirm.
        let (pivot, _, sign) = taper_screen_frame(&map, shape)?;
        let a = ((v - value) as f32).to_radians() * sign;
        let w = from - pivot;
        let (sin, cos) = a.sin_cos();
        return Some(pivot + egui::vec2(w.x * cos - w.y * sin, w.x * sin + w.y * cos));
    }
    let start = grab(&map, shape, from)?;
    let v = v * flip_sign(&eg.spec, i, shape);
    let now = match shape {
        GripShape::Distance { dir, value, .. } => start + dir * (v - value),
        GripShape::Angle {
            center,
            axis,
            value,
            ..
        } => {
            let q = glam::DQuat::from_axis_angle(axis, (v - value).to_radians());
            center + q * start
        }
    };
    map.to_screen(now)
}
