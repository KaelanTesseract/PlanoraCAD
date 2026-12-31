//! Ziehgriff an der Vorschau einer Konstruktionsebene (wie Fusion): ein Pfeil entlang der Normale
//! für den Abstand der Ebene versetzen (auch Abstand der Lotrechten Ebene und Länge entlang Pfad),
//! ein Drehpfeil um die Achse für den Winkel der Ebene an Winkel; der zweite Griff
//! ([`crate::plane_dialog::PlanePick::second`]) zieht den Versatz (TP 7). Das Fenster gibt die
//! Lage über [`crate::plane_dialog::PlanePick::grip`]; die Ansicht
//! liest Zeiger und Tasten ([`input`]), zeichnet den Griff ([`paint`]) und meldet einen neuen
//! Wert über [`PlaneGrip::moved`], den das Fenster als Zahl in sein Feld übernimmt.

use crate::sketch_view::MIN_PICK_ANGLE;
use crate::state::AppState;
use crate::theme::{lighten, rim_color, sketch_colors, with_alpha};
use egui::{Color32, PointerButton, Pos2, Rect, Shape, Stroke, pos2};
use glam::Vec2;
use planora_math::DVec3;

/// Länge des Abstandspfeils in Pixeln, wie in Fusion gemessen (E2-060).
pub const ARROW_PX: f32 = 30.0;
/// Fangweite um Pfeil und Drehgriff in Pixeln.
pub const HIT_PX: f32 = 9.0;
/// So breit ist ein Schritt gezogener Längen auf dem Bildschirm mindestens (Pixel). In Fusion am
/// Abstandspfeil gemessen (E2-066): 10 mm bei 1,9 Bildpunkten je mm, 5 mm bei 3,9, 1 mm bei 16;
/// das lässt 9,5 bis 16 zu. 12 trifft alle drei auch dann, wenn der Pfeil dabei schräg stand.
pub const MIN_STEP_PX: f64 = 12.0;
/// Rundung gezogener Längen gegen Rechenrauschen (mm).
const LENGTH_NOISE: f64 = 1e-6;
/// Halber Öffnungswinkel des Drehpfeils (Grad).
const ARC_HALF_DEG: f64 = 18.0;

/// Schritt gezogener Längen in mm: die kleinste Zahl aus 1-2-5·10ⁿ der Dokumenteinheit, die bei
/// `mm_per_px` mm je Bildpunkt mindestens [`MIN_STEP_PX`] breit ist.
pub fn drag_step_mm(mm_per_px: f64) -> f64 {
    let unit = planora_i18n::current_unit().mm_per_unit();
    let min = mm_per_px * MIN_STEP_PX / unit;
    if !min.is_finite() || min <= 0.0 {
        return unit;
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
    let step = [1.0, 2.0, 5.0]
        .into_iter()
        .map(|m| m * power(exp))
        .find(|s| *s >= min * (1.0 - 1e-9))
        .unwrap_or_else(|| power(exp + 1));
    step * unit
}

/// Gezogene Länge ohne Rechenrauschen (und ohne „−0“): So kommt sie ins Feld. Auf den Schritt des
/// Zooms hat sie schon der Griff gebracht.
pub(crate) fn clean_length(v: f64) -> f64 {
    crate::extrude_grip::snap(v, LENGTH_NOISE)
}

/// Form des Griffs, in Weltkoordinaten (Millimeter).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripShape {
    /// Abstand: Pfeil von `at` in Richtung `dir` (Einheitsvektor, Normale der Ebene); `value` in
    /// Millimetern.
    Distance { at: DVec3, dir: DVec3, value: f64 },
    /// Winkel um die Achse durch `center` mit der Richtung `axis` (Einheitsvektor); der Griff
    /// sitzt bei `handle` am Rand der Vorschau. `value` in Grad.
    Angle {
        center: DVec3,
        axis: DVec3,
        handle: DVec3,
        value: f64,
    },
}

impl GripShape {
    pub fn value(self) -> f64 {
        match self {
            GripShape::Distance { value, .. } | GripShape::Angle { value, .. } => value,
        }
    }
}

/// Laufender Zug: Wert und Lage des Zeigers (Parameter auf dem Pfeil oder Richtung um die
/// Achse) beim Greifen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GripDrag {
    pub start_value: f64,
    pub start: DVec3,
    /// Form beim Greifen: Während des Zugs rechnet der Griff gegen sie, nicht gegen die
    /// mitwandernde Vorschau.
    pub shape: GripShape,
}

/// Griff an der Vorschau und sein Zustand zwischen den Bildern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneGrip {
    pub shape: GripShape,
    /// Der Zeiger steht auf dem Griff.
    pub hot: bool,
    pub drag: Option<GripDrag>,
    /// Neuer Wert aus der Ansicht, den das Fenster noch nicht abgeholt hat.
    pub moved: Option<f64>,
    /// Esc hat in diesem Bild nur den Zug abgebrochen: Das Fenster schließt darauf nicht.
    pub esc_taken: bool,
}

impl PlaneGrip {
    pub fn new(shape: GripShape) -> PlaneGrip {
        PlaneGrip {
            shape,
            hot: false,
            drag: None,
            moved: None,
            esc_taken: false,
        }
    }

    /// Nimmt der Griff den Zeiger (unter dem Zeiger oder im Zug)?
    pub fn busy(&self) -> bool {
        self.hot || self.drag.is_some()
    }

    /// Neue Form aus dem Fenster; Zug, Zeigerzustand und ein noch nicht abgeholter Wert bleiben.
    pub fn follow(old: Option<PlaneGrip>, shape: GripShape) -> PlaneGrip {
        match old {
            Some(g) => PlaneGrip {
                shape,
                esc_taken: false,
                ..g
            },
            None => PlaneGrip::new(shape),
        }
    }
}

/// Abbildung zwischen Welt und Bildschirm der Ansicht `rect`.
pub(crate) struct Map<'a> {
    pub(crate) state: &'a AppState,
    pub(crate) rect: Rect,
}

impl Map<'_> {
    fn size(&self) -> Vec2 {
        Vec2::new(self.rect.width(), self.rect.height())
    }

    pub(crate) fn to_screen(&self, p: DVec3) -> Option<Pos2> {
        let v = self.state.camera().project(p.as_vec3(), self.size())?;
        Some(pos2(self.rect.left() + v.x, self.rect.top() + v.y))
    }

    /// Strahl (Ursprung, Richtung) durch den Bildschirmpunkt `p`.
    pub(crate) fn ray(&self, p: Pos2) -> (DVec3, DVec3) {
        let s = self.size();
        let ndc = Vec2::new(
            (p.x - self.rect.left()) / s.x * 2.0 - 1.0,
            1.0 - (p.y - self.rect.top()) / s.y * 2.0,
        );
        let (o, d) = self.state.camera().ray(ndc);
        (o.as_dvec3(), d.as_dvec3())
    }

    /// Schritt des Felds zu einem Abstandsgriff (mm, [`drag_step_mm`]), dessen Feld das `per`-fache
    /// des Zeigerwegs zählt (2: Durchmesser am Radius gezogen). Es zählt der Maßstab quer zum
    /// Blick: Beim Drehen der Ansicht bleibt der Schritt gleich.
    pub(crate) fn step_of(&self, shape: GripShape, per: f64) -> f64 {
        let (GripShape::Distance { at, .. } | GripShape::Angle { center: at, .. }) = shape;
        drag_step_mm(self.mm_per_px(at).unwrap_or(0.0) * per)
    }

    fn mm_per_px(&self, at: DVec3) -> Option<f64> {
        let camera = self.state.camera();
        let depth = (at.as_vec3() - camera.eye()).dot(camera.view_dir());
        let len = camera.world_per_pixel(depth, self.rect.height());
        (len.is_finite() && len > 0.0).then_some(f64::from(len))
    }

    /// Wert `v` eines Griffs der Form `shape`, auf den Schritt des Zooms gerastet; Winkel bleiben,
    /// wie sie sind.
    pub(crate) fn stepped(&self, shape: GripShape, v: f64) -> f64 {
        match shape {
            GripShape::Distance { .. } => crate::extrude_grip::snap(v, self.step_of(shape, 1.0)),
            GripShape::Angle { .. } => v,
        }
    }

    /// Weltlänge, die an `at` in Richtung `dir` `px` Pixel lang erscheint.
    pub(crate) fn world_len(&self, at: DVec3, dir: DVec3, px: f32) -> Option<f64> {
        let a = self.to_screen(at)?;
        let b = self.to_screen(at + dir)?;
        let per_mm = a.distance(b) as f64;
        (per_mm > 1e-6).then_some(px as f64 / per_mm)
    }
}

/// Parameter `t` des Punkts auf der Geraden `at + dir·t`, der dem Strahl am nächsten liegt;
/// `None`, wenn der Strahl fast entlang der Geraden blickt.
fn line_param(at: DVec3, dir: DVec3, ray: (DVec3, DVec3)) -> Option<f64> {
    let (o, r) = ray;
    let b = dir.dot(r);
    let denom = 1.0 - b * b;
    if denom < 1e-6 {
        return None;
    }
    let w = at - o;
    Some((b * r.dot(w) - dir.dot(w)) / denom)
}

/// Schnitt des Strahls mit der Ebene durch `center` senkrecht zu `axis`. `None`, wenn der Blick
/// flacher als [`MIN_PICK_ANGLE`] auf die Ebene fällt (der Punkt liefe sonst ins Unendliche) oder
/// der Schnitt hinter der Kamera liegt; dieselbe Sperre wie an den Bögen der Triade.
fn turn_plane_hit(center: DVec3, axis: DVec3, ray: (DVec3, DVec3)) -> Option<DVec3> {
    let (o, r) = ray;
    let den = r.dot(axis);
    if !den.is_finite() || den.abs() < MIN_PICK_ANGLE.sin() {
        return None;
    }
    let s = (center - o).dot(axis) / den;
    (s >= 0.0).then(|| o + r * s)
}

/// Lage des Strahls um die Achse: der Schnitt [`turn_plane_hit`] als Vektor von `center`.
fn on_disc(center: DVec3, axis: DVec3, ray: (DVec3, DVec3)) -> Option<DVec3> {
    let v = turn_plane_hit(center, axis, ray)? - center;
    let v = v - axis * v.dot(axis);
    (v.length() > 1e-9).then_some(v)
}

/// Lässt sich der Griff aus dieser Ansicht ziehen? Ein Drehpfeil, auf dessen Ebene der Blick zu
/// flach fällt, wird weder gezeichnet noch getroffen.
pub(crate) fn usable(map: &Map, shape: GripShape) -> bool {
    match shape {
        GripShape::Distance { .. } => true,
        GripShape::Angle { center, axis, .. } => map
            .to_screen(center)
            .is_some_and(|p| turn_plane_hit(center, axis, map.ray(p)).is_some()),
    }
}

/// Vorzeichenbehafteter Winkel (Grad) von `a` nach `b` um `axis`.
pub(crate) fn signed_deg(a: DVec3, b: DVec3, axis: DVec3) -> f64 {
    axis.dot(a.cross(b)).atan2(a.dot(b)).to_degrees()
}

/// Pfeil auf dem Bildschirm: Fuß und Spitze; `None`, wenn er nicht zu sehen ist.
pub(crate) fn arrow(map: &Map, at: DVec3, dir: DVec3) -> Option<(Pos2, Pos2)> {
    let len = map.world_len(at, dir, ARROW_PX)?;
    Some((map.to_screen(at)?, map.to_screen(at + dir * len)?))
}

/// Punkte des Drehpfeils auf dem Bildschirm.
fn arc(map: &Map, center: DVec3, axis: DVec3, handle: DVec3) -> Vec<Pos2> {
    let arm = handle - center;
    let n = 16;
    (0..=n)
        .filter_map(|i| {
            let deg = -ARC_HALF_DEG + 2.0 * ARC_HALF_DEG * i as f64 / n as f64;
            let q = glam::DQuat::from_axis_angle(axis, deg.to_radians());
            map.to_screen(center + q * arm)
        })
        .collect()
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// Abstand von `p` zum Griff in Pixeln (`None`, wenn er nicht im Bild steht).
fn dist_to_grip(map: &Map, shape: GripShape, p: Pos2) -> Option<f32> {
    match shape {
        GripShape::Distance { at, dir, .. } => {
            arrow(map, at, dir).map(|(a, b)| dist_to_segment(p, a, b))
        }
        GripShape::Angle {
            center,
            axis,
            handle,
            ..
        } => arc(map, center, axis, handle)
            .windows(2)
            .map(|w| dist_to_segment(p, w[0], w[1]))
            .min_by(f32::total_cmp),
    }
}

/// Welcher Griff liegt unter dem Zeiger `p`? Bei zweien gilt der näher am Zeiger, bei
/// Gleichstand der erste.
pub(crate) fn nearest(map: &Map, grips: &[Option<PlaneGrip>], p: Pos2) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, g) in grips.iter().enumerate() {
        if let Some(d) = g.and_then(|g| dist_to_grip(map, g.shape, p))
            && d <= HIT_PX
            && best.is_none_or(|(_, b)| d < b)
        {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

/// Lage des Zeigers für den Zug: Punkt auf dem Pfeil oder Richtung um die Achse.
pub(crate) fn grab(map: &Map, shape: GripShape, p: Pos2) -> Option<DVec3> {
    let ray = map.ray(p);
    match shape {
        GripShape::Distance { at, dir, .. } => line_param(at, dir, ray).map(|t| at + dir * t),
        GripShape::Angle { center, axis, .. } => on_disc(center, axis, ray),
    }
}

/// Wert aus dem Zug bis zum Zeiger `p`.
pub(crate) fn dragged(map: &Map, d: GripDrag, p: Pos2) -> Option<f64> {
    let now = grab(map, d.shape, p)?;
    Some(match d.shape {
        GripShape::Distance { dir, .. } => d.start_value + (now - d.start).dot(dir),
        GripShape::Angle { axis, .. } => d.start_value + signed_deg(d.start, now, axis),
    })
}

/// Zeiger und Tasten für die Griffe des Ebenen-Fensters. `hover`: Zeiger über der Ansicht (nicht
/// über Würfel und Home). Liefert `true`, solange ein Griff den Zeiger nimmt (dann wählt ein
/// Klick nichts und die Ansicht dreht nicht). Zieht einer, gilt nur er; sonst ist nur der
/// Griff unter dem Zeiger „heiß“, bei zweien der näher am Zeiger.
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    let Some(pick) = state.plane_pick else {
        return false;
    };
    let mut grips = [pick.grip, pick.second];
    if grips.iter().all(Option::is_none) {
        return false;
    }
    let map = Map { state, rect };
    let (down, pressed, latest, secondary, esc) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
            i.pointer.latest_pos(),
            i.pointer.button_pressed(PointerButton::Secondary),
            i.key_pressed(egui::Key::Escape),
        )
    });
    let dragging = grips
        .iter()
        .position(|g| g.is_some_and(|g| g.drag.is_some()));
    if let Some(i) = dragging {
        if let Some(g) = grips[i].as_mut()
            && let Some(d) = g.drag
        {
            if secondary || esc {
                // Wie bei den übrigen Griffen: Esc oder Rechtsklick nimmt nur den Zug zurück.
                g.moved = Some(d.start_value);
                g.drag = None;
                g.esc_taken = esc;
            } else if down {
                if let Some(v) = latest.and_then(|p| dragged(&map, d, p))
                    && v.is_finite()
                    // Ein bloßer Klick ändert nichts: erst eine Bewegung setzt den Wert.
                    && (v - d.start_value).abs() > 1e-9
                {
                    g.moved = Some(map.stepped(d.shape, v));
                }
            } else {
                g.drag = None;
            }
        }
        // Der andere Griff wartet, solange einer zieht.
        for (j, g) in grips.iter_mut().enumerate() {
            if let Some(g) = g
                && j != i
            {
                g.hot = false;
            }
        }
    } else {
        let shown = grips.map(|g| g.filter(|g| usable(&map, g.shape)));
        let near = hover.and_then(|p| nearest(&map, &shown, p));
        for (j, g) in grips.iter_mut().enumerate() {
            if let Some(g) = g {
                g.hot = near == Some(j);
            }
        }
        if pressed
            && let Some(j) = near
            && let Some(p) = hover
            && let Some(g) = grips[j].as_mut()
            && let Some(start) = grab(&map, g.shape, p)
        {
            g.drag = Some(GripDrag {
                start_value: g.shape.value(),
                start,
                shape: g.shape,
            });
        }
    }
    let busy = grips.iter().flatten().any(PlaneGrip::busy);
    if let Some(pick) = state.plane_pick.as_mut() {
        pick.grip = grips[0];
        pick.second = grips[1];
    }
    busy
}

/// Zeichnet die Griffe des Ebenen-Fensters (über der Szene).
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(pick) = state.plane_pick else {
        return;
    };
    for g in [pick.grip, pick.second].into_iter().flatten() {
        if usable(&Map { state, rect }, g.shape) {
            paint_one(painter, rect, state, g);
        }
    }
}

/// Deckkraft des Halos unter einem Griff unter der Maus.
const HALO_ALPHA: u8 = 90;

/// Maße eines Griffs in Bildschirmpunkten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GripLook {
    /// Strichbreite von Linie und Bogen.
    pub width: f32,
    /// Länge der Pfeilspitze.
    pub head_len: f32,
    /// Halbe Breite der Pfeilspitze.
    pub head_half: f32,
    /// Radius der Scheibe am Pfeilfuß.
    pub disc: f32,
    /// Breite des Halos unter Linie/Bogen (0 = kein Halo).
    pub halo_width: f32,
}

/// Maße eines Griffs; `busy` = unter dem Zeiger oder im Zug (`PlaneGrip::busy`).
pub fn grip_look(busy: bool) -> GripLook {
    if busy {
        GripLook {
            width: 4.0,
            head_len: 16.8,
            head_half: 8.4,
            disc: 4.9,
            halo_width: 10.0,
        }
    } else {
        GripLook {
            width: 2.0,
            head_len: 12.0,
            head_half: 6.0,
            disc: 3.5,
            halo_width: 0.0,
        }
    }
}

/// Breite des Rands um Pfeile in der Ansicht (Pixel).
pub(crate) const RIM_PX: f32 = 1.5;

/// Zeichnet den Rand unter einen Pfeil von `a` nach `b` mit `(Strichbreite, Länge, halbe Breite)` der
/// Spitze.
pub(crate) fn paint_rim(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    (width, head_len, head_half): (f32, f32, f32),
    color: Color32,
) {
    let rim = rim_color(color);
    let v = (b - a).normalized();
    let n = egui::vec2(-v.y, v.x);
    let back = b - v * head_len;
    painter.line_segment([a, back], Stroke::new(width + 2.0 * RIM_PX, rim));
    painter.add(Shape::convex_polygon(
        vec![b, back + n * head_half, back - n * head_half],
        rim,
        Stroke::new(2.0 * RIM_PX, rim),
    ));
}

pub(crate) fn paint_one(painter: &egui::Painter, rect: Rect, state: &AppState, g: PlaneGrip) {
    let map = Map { state, rect };
    let col = sketch_colors(state.dark);
    let busy = g.busy();
    let look = grip_look(busy);
    // Aufhellen senkt im Hellmodus den Kontrast, daher nur im Dunkelmodus.
    let color = if busy && state.dark {
        lighten(col.selected)
    } else {
        col.selected
    };
    let stroke = Stroke::new(look.width, color);
    let halo = Stroke::new(look.halo_width, with_alpha(col.selected, HALO_ALPHA));
    let head = |painter: &egui::Painter, tip: Pos2, from: Pos2| {
        let v = (tip - from).normalized();
        let n = egui::vec2(-v.y, v.x);
        let back = tip - v * look.head_len;
        painter.add(Shape::convex_polygon(
            vec![tip, back + n * look.head_half, back - n * look.head_half],
            color,
            Stroke::NONE,
        ));
    };
    match g.shape {
        GripShape::Distance { at, dir, .. } => {
            if let Some((a, b)) = arrow(&map, at, dir) {
                if busy {
                    painter.line_segment([a, b], halo);
                }
                paint_rim(
                    painter,
                    a,
                    b,
                    (look.width, look.head_len, look.head_half),
                    color,
                );
                painter.circle_filled(a, look.disc + RIM_PX, rim_color(color));
                painter.line_segment([a, b], stroke);
                head(painter, b, a);
                painter.circle_filled(a, look.disc, color);
            }
        }
        GripShape::Angle {
            center,
            axis,
            handle,
            ..
        } => {
            let pts = arc(&map, center, axis, handle);
            if pts.len() >= 2 {
                if busy {
                    painter.add(Shape::line(pts.clone(), halo));
                }
                painter.add(Shape::line(pts.clone(), stroke));
                head(painter, pts[pts.len() - 1], pts[pts.len() - 2]);
                head(painter, pts[0], pts[1]);
            }
        }
    }
}

/// Hilfen für Tests: Bildschirmlage des ersten Griffs (Pfeilspitze bzw. Mitte des Drehpfeils).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect) -> Option<Pos2> {
    point_of(state, rect, state.plane_pick?.grip?)
}

/// Wie [`grip_point`] für den zweiten Griff.
#[doc(hidden)]
pub fn second_grip_point(state: &AppState, rect: Rect) -> Option<Pos2> {
    point_of(state, rect, state.plane_pick?.second?)
}

fn point_of(state: &AppState, rect: Rect, g: PlaneGrip) -> Option<Pos2> {
    let map = Map { state, rect };
    match g.shape {
        GripShape::Distance { at, dir, .. } => {
            let (a, b) = arrow(&map, at, dir)?;
            Some(a + (b - a) * 0.6)
        }
        GripShape::Angle { handle, .. } if usable(&map, g.shape) => map.to_screen(handle),
        GripShape::Angle { .. } => None,
    }
}

/// Wo landet der Weltpunkt `p` auf dem Bildschirm der Ansicht `rect`? Für Tests und den Pfeil
/// der Zugrichtung ([`crate::pull_arrow`]).
pub fn screen_of(state: &AppState, rect: Rect, p: DVec3) -> Option<Pos2> {
    Map { state, rect }.to_screen(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Der Pfeil von „Fläche versetzen“ steht auf der gewählten Fläche in fast derselben Farbe.
    #[test]
    fn the_rim_of_an_arrow_stands_out_in_both_themes() {
        for dark in [false, true] {
            let c = sketch_colors(dark).selected;
            let r = crate::theme::contrast_ratio(rim_color(c), c);
            assert!(r >= 4.5, "{dark}: {r}");
        }
    }

    /// O-A4: Ein Schnitt hinter der Kamera und ein Strahl flacher als 5° geben keine Lage.
    #[test]
    fn the_turn_plane_is_only_hit_in_front_and_not_edge_on() {
        let eye = DVec3::new(0.0, 0.0, 10.0);
        let hit = |dir: DVec3| on_disc(DVec3::ZERO, DVec3::Z, (eye, dir.normalize()));
        let v = hit(DVec3::new(0.2, 0.0, -1.0)).expect("vor der Kamera");
        assert!((v - DVec3::X * 2.0).length() < 1e-9, "{v}");
        assert_eq!(hit(DVec3::new(0.2, 0.0, 1.0)), None, "hinter der Kamera");
        let flat = |deg: f64| hit(DVec3::new(1.0, 0.0, -deg.to_radians().tan()));
        assert_eq!(flat(4.9), None);
        assert!(flat(5.1).is_some());
    }
}
