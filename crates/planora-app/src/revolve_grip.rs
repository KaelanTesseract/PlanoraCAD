//! Winkelgriffe am Fenster „Drehen“ (TP 5b, Task 9, Spec §7), wie bei der Extrusion
//! ([`crate::extrude_grip`]): ein Pfeil am Bogenende je Seite für den Drehwinkel. Das Fenster meldet
//! die Lage über [`RevolveForm::grip`](crate::revolve_dialog::RevolveForm::grip) als
//! [`RevolveGripSpec`] in [`AppState::revolve_grip`]; die Ansicht liest Zeiger und Tasten
//! ([`input`]), zeichnet ([`paint`]) und legt den gezogenen Winkel als [`RevolveGripMove`] samt Wert
//! ab, den das Fenster in sein Feld übernimmt. Fangen, Zeichnen und Abbruch sind die des
//! Ebenen-Griffs ([`crate::plane_grip`]); der Winkel folgt dem Zeiger auf der Ebene senkrecht zur
//! Achse und zählt über 360° hinaus weiter.

use crate::extrude_grip::{ANGLE_STEP, Pointer, snap};
use crate::grip_set::{GripSet, paint_value};
use crate::plane_grip::{GripDrag, GripShape, Map, paint_one};
use crate::state::AppState;
use egui::{Pos2, Rect};
use planora_feature::ROTATION_SIGN;
use planora_math::DVec3;

/// Lage der Winkelgriffe: Achse, Nullrichtung des Winkels, Radius des Bogens und die Winkel der
/// Seiten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RevolveGripSpec {
    /// Ein Punkt der Drehachse im Raum.
    pub axis_origin: DVec3,
    /// Einheitsvektor der Drehachse.
    pub axis_dir: DVec3,
    /// Einheitsvektor senkrecht zur Achse in der Profilebene: die Richtung des Winkels 0.
    pub zero_dir: DVec3,
    /// Radius, in dem der Griff am Bogen sitzt.
    pub radius: f64,
    /// Winkel der Seite 1 in Grad (mit Vorzeichen).
    pub angle1: f64,
    /// Winkel der Seite 2 bei „Zwei Seiten“ in Grad.
    pub angle2: Option<f64>,
    /// „Symmetrisch“: der Winkel gilt je Seite und wird mit seinem Betrag gebaut; der Zug bleibt
    /// darum bei 0° und geht nicht ins Negative (sonst zeigte Griff und Zahl einen Wert, der gar
    /// nicht gebaut wird).
    pub symmetric: bool,
}

/// Welcher Winkel gezogen wird.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevolveGripMove {
    Angle1,
    Angle2,
}

impl RevolveGripMove {
    fn of_index(i: usize) -> RevolveGripMove {
        if i == 0 {
            RevolveGripMove::Angle1
        } else {
            RevolveGripMove::Angle2
        }
    }

    /// Drehsinn des Winkels gegenüber der Rechtsdrehung um die Achse: Seite 2 dreht gegen
    /// Seite 1.
    fn sign(self) -> f64 {
        match self {
            RevolveGripMove::Angle1 => ROTATION_SIGN,
            RevolveGripMove::Angle2 => -ROTATION_SIGN,
        }
    }
}

/// Aktueller Winkel der Seite `which` (Grad); `None`, wenn es die Seite nicht gibt.
fn value_of(spec: &RevolveGripSpec, which: RevolveGripMove) -> Option<f64> {
    match which {
        RevolveGripMove::Angle1 => Some(spec.angle1),
        RevolveGripMove::Angle2 => spec.angle2,
    }
}

/// Der Zeigerpunkt auf der Ebene durch die Achse senkrecht zu ihr, als Vektor von der Achse weg;
/// `None`, wenn der Strahl fast parallel zur Ebene läuft oder die Achse trifft.
fn plane_vector(spec: &RevolveGripSpec, ray: (DVec3, DVec3)) -> Option<DVec3> {
    let (o, r) = ray;
    let den = r.dot(spec.axis_dir);
    if den.abs() < 1e-6 {
        return None;
    }
    let s = (spec.axis_origin - o).dot(spec.axis_dir) / den;
    let v = o + r * s - spec.axis_origin;
    let v = v - spec.axis_dir * v.dot(spec.axis_dir);
    (v.length() > 1e-9).then_some(v)
}

/// Winkel (Grad, ohne Zählen über eine Umdrehung) des Vektors `v` für die Seite `which`.
fn raw_deg(spec: &RevolveGripSpec, which: RevolveGripMove, v: DVec3) -> f64 {
    let x = v.dot(spec.zero_dir);
    let y = v.dot(spec.axis_dir.cross(spec.zero_dir));
    which.sign() * y.atan2(x).to_degrees()
}

/// Bei „Symmetrisch“ auf mindestens 0° begrenzt, sonst unverändert.
fn limited(spec: &RevolveGripSpec, v: f64) -> f64 {
    if spec.symmetric { v.max(0.0) } else { v }
}

/// Auf (−180°, 180°] gebracht.
fn wrap(d: f64) -> f64 {
    (d + 540.0).rem_euclid(360.0) - 180.0
}

/// Der Winkel `raw` um ganze Umdrehungen verschoben, bis er am nächsten an `near` liegt (so zählt
/// der Winkel beim Ziehen über 360° hinaus weiter).
fn near_to(raw: f64, near: f64) -> f64 {
    near + wrap(raw - near)
}

/// Winkel (Grad, mit Vorzeichen, auf 0,5° gerastert) der Seite `which`, auf den der Strahl `ray`
/// (Ursprung, Richtung) durch den Zeiger zeigt: der Schnitt mit der Ebene senkrecht zur Achse,
/// gemessen von der Nullrichtung in Drehrichtung. Der Wert liegt unter den gleichwertigen
/// (um ganze Umdrehungen verschobenen) dem aktuellen Winkel der Seite am nächsten. `None`, wenn
/// die Seite fehlt, der Strahl die Achse trifft oder parallel zur Ebene läuft.
pub fn angle_from_pointer(
    spec: &RevolveGripSpec,
    which: RevolveGripMove,
    ray: (DVec3, DVec3),
) -> Option<f64> {
    let near = value_of(spec, which)?;
    let v = plane_vector(spec, ray)?;
    Some(limited(
        spec,
        snap(near_to(raw_deg(spec, which, v), near), ANGLE_STEP),
    ))
}

/// Text der Zahl am Zeiger beim Ziehen des Griffs `i`: der Winkel wie im Feld, in Grad.
pub fn value_label(spec: &RevolveGripSpec, i: usize) -> Option<String> {
    use crate::formula_field::value_field_text;
    use planora_feature::ParamUnit;
    let v = value_of(spec, RevolveGripMove::of_index(i))?;
    Some(format!("{}°", value_field_text(v, ParamUnit::Angle)))
}

/// Form des Griffs `i` (0: Seite 1, 1: Seite 2): ein Drehpfeil um die Achse, dessen Griff bei
/// dem Winkel der Seite am Rand des Profils sitzt.
fn shape_of(spec: &RevolveGripSpec, i: usize) -> Option<GripShape> {
    let which = RevolveGripMove::of_index(i);
    let value = value_of(spec, which)?;
    let axis = spec.axis_dir * which.sign();
    let q = glam::DQuat::from_axis_angle(axis, value.to_radians());
    Some(GripShape::Angle {
        center: spec.axis_origin,
        axis,
        handle: spec.axis_origin + q * (spec.zero_dir * spec.radius),
        value,
    })
}

/// Die Griffe (0: Seite 1, 1: Seite 2) und ihr Zustand zwischen den Bildern; ein gezogener Winkel
/// (Grad, gerastert) steht mit seiner Seite da.
pub type RevolveGrips = GripSet<RevolveGripSpec, (RevolveGripMove, f64), 2>;

impl RevolveGrips {
    /// Griffe zur Lage `spec`; Zug und Zeigerzustand der Griffe bleiben, die schon da waren.
    pub fn follow(old: Option<RevolveGrips>, spec: RevolveGripSpec) -> RevolveGrips {
        let shapes = std::array::from_fn(|i| shape_of(&spec, i));
        GripSet::with_shapes(old.as_ref(), spec, shapes)
    }
}

/// Zugstart: Zeigerpunkt auf der Ebene senkrecht zur Achse (als Vektor von der Achse).
fn grip_start(map: &Map, spec: &RevolveGripSpec, q: Pos2) -> Option<DVec3> {
    plane_vector(spec, map.ray(q))
}

/// Gezogener Winkel des Griffs `i`: der Winkel unter dem Zeiger, um den Versatz zwischen Greifpunkt
/// und Griffwert verschoben (der Wert springt beim Greifen nicht) und beim Weiterzählen am
/// aktuellen Winkel der Seite ausgerichtet.
fn drag_value(map: &Map, spec: &RevolveGripSpec, i: usize, d: GripDrag, q: Pos2) -> Option<f64> {
    let which = RevolveGripMove::of_index(i);
    let offset = wrap(raw_deg(spec, which, d.start) - d.start_value);
    let now = plane_vector(spec, map.ray(q))?;
    let near = value_of(spec, which)? + offset;
    Some(limited(
        spec,
        near_to(raw_deg(spec, which, now), near) - offset,
    ))
}

/// Ein Bild der Griffe: Zeiger und Tasten rein, neuer Winkel raus. Zieht einer, gilt nur er; sonst
/// ist nur der Griff unter dem Zeiger `hover` „heiß“. Der Wert geht zugleich an
/// [`RevolveGrips::take_move`]; ein Abbruch (Esc, Rechtsklick) an [`RevolveGrips::take_cancel`].
pub fn grip_input(
    state: &mut AppState,
    rect: Rect,
    hover: Option<Pos2>,
    p: Pointer,
) -> Option<(RevolveGripMove, f64)> {
    let mut rg = state.revolve_grip.take()?;
    let found = {
        let map = Map {
            state: &*state,
            rect,
        };
        rg.reshape(shape_of);
        rg.step(
            &map,
            hover,
            p,
            |spec, _, _, q| grip_start(&map, spec, q),
            |spec, i, d, q| drag_value(&map, spec, i, d, q),
            |_, i, _, v| (RevolveGripMove::of_index(i), snap(v, ANGLE_STEP)),
        )
    };
    state.revolve_grip = Some(rg);
    found
}

/// Zeiger und Tasten für die Griffe des Fensters „Drehen“ (nach `hover` wie
/// [`crate::plane_grip::input`]). Liefert `true`, solange ein Griff den Zeiger nimmt (dann wählt
/// ein Klick nichts und die Ansicht dreht nicht).
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    if state.revolve_grip.is_none() {
        return false;
    }
    grip_input(state, rect, hover, Pointer::read(ui));
    state.revolve_grip.as_ref().is_some_and(|g| g.busy())
}

/// Zeichnet die Griffe (über der Szene) und beim Ziehen die Zahl am Zeiger.
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(rg) = state.revolve_grip.as_ref() else {
        return;
    };
    for i in 0..2 {
        if let Some(mut g) = rg.grip(i) {
            if let Some(shape) = shape_of(&rg.spec, i) {
                g.shape = shape;
            }
            paint_one(painter, rect, state, g);
        }
    }
    if let Some(text) = rg.drag_index().and_then(|i| value_label(&rg.spec, i)) {
        paint_value(painter, state, text);
    }
}

/// Hilfe für Tests: Bildschirmlage des Griffs `i` (Mitte des Drehpfeils).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, i: usize) -> Option<Pos2> {
    let rg = state.revolve_grip.as_ref()?;
    let map = Map { state, rect };
    match shape_of(&rg.spec, i)? {
        GripShape::Angle { handle, .. } => map.to_screen(handle),
        GripShape::Distance { .. } => None,
    }
}

/// Hilfe für Tests: Bildschirmpunkt, auf den der Zeiger für den Winkel `v` des Griffs `i` zeigen
/// muss (der Punkt am Bogen bei diesem Winkel).
#[doc(hidden)]
pub fn world_for(state: &AppState, rect: Rect, i: usize, v: f64) -> Option<Pos2> {
    let rg = state.revolve_grip.as_ref()?;
    let map = Map { state, rect };
    let which = RevolveGripMove::of_index(i);
    value_of(&rg.spec, which)?;
    let q = glam::DQuat::from_axis_angle(rg.spec.axis_dir * which.sign(), v.to_radians());
    map.to_screen(rg.spec.axis_origin + q * (rg.spec.zero_dir * rg.spec.radius))
}
