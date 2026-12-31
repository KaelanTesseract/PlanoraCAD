//! Griffe des Fensters „Benutzerkoordinatensystem (BKS)“ in der Ansicht (TP 7 E3): drei Pfeile
//! für den Versatz entlang der Achsen des Grundsystems (vor den Winkeln) und drei Bögen für die
//! Winkel um die jeweils mitgedrehten Achsen (`Rx · Ry · Rz`). Bild und Winkelfang sind
//! die der Skizzentriade ([`crate::sketch_triad`]), der Zug rechnet wie beim Ebenen-Griff
//! ([`crate::plane_grip`]).
//!
//! Das Fenster gibt Lage und Werte über [`UcsGrip::follow`] an [`AppState::ucs_grip`]; die Ansicht
//! liest Zeiger und Tasten ([`input`]), zeichnet ([`paint`]) und meldet Werte über
//! [`UcsGrip::moved`], die das Fenster als Zahl in sein Feld übernimmt. Solange die Griffe stehen,
//! sind sie die Vorschau des BKS; ein eigenes Dreibein gibt es daneben nicht.

use crate::plane_grip::{GripDrag, GripShape, Map, dragged, grab, grip_look, signed_deg};
use crate::sketch_triad::{
    ARC_FRAC, TRIAD_HIT_PX, TRIAD_SIZE_PX, Triad, TriadAxis, TriadLayout, TriadPart, axis_color,
    polyline_distance, segment_distance, snap_angle, triad_layout, triad_paint,
};
use crate::sketch_view::{Mapper, screen_to_plane};
use crate::state::{AppState, MAX_COORD_MM};
use crate::theme::{SketchColors, lighten, sketch_colors};
use egui::{PointerButton, Pos2, Rect, Shape, Stroke};
use glam::Vec2;
use planora_math::{DMat3, DQuat, DVec3, Frame};

/// So weit um die Mitte (Pixel) nimmt kein Griff den Zeiger: Der Fangpunkt darunter bleibt
/// wählbar. Größer als die Fangweite einer Ecke ([`crate::state::PICK_VERTEX_PX`]).
const CENTRE_FREE_PX: f32 = 12.0;
/// Strichbreite der gedrehten Achsen (Ergebnis der Winkel) in Pixeln.
const RESULT_PX: f32 = 1.0;

/// Laufender Zug an einem Griff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UcsDrag {
    pub part: TriadPart,
    /// Wert und Form beim Greifen: Der Zug rechnet gegen sie, nicht gegen die mitwandernden
    /// Griffe.
    grip: GripDrag,
    /// Bisheriger Drehwinkel (Bogenmaß) ohne Fang, über ±180° hinweg durchgezählt.
    raw: f64,
    /// Hat sich der Wert schon geändert? Ein bloßer Klick lässt das Feld, wie es ist.
    moved: bool,
}

/// Die sechs Griffe und ihr Zustand zwischen den Bildern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UcsGrip {
    /// Stufen der Lage ([`planora_feature::ucs_stages`]).
    pub stages: [Frame; 4],
    /// Werte der Felder: Winkel (Grad) und Versatz (mm).
    pub angles: [f64; 3],
    pub offsets: [f64; 3],
    /// Der Griff unter dem Zeiger.
    pub hot: Option<TriadPart>,
    pub drag: Option<UcsDrag>,
    /// Ein leeres Feld der Achsausrichtung wartet auf eine Auswahl: Die Griffe sind nur zu sehen,
    /// damit die Kanten unter den Pfeilen wählbar sind.
    passive: bool,
    /// Der Zug ist abgebrochen oder war nicht möglich: Der Zeiger gehört den Griffen noch, bis die
    /// Tasten los sind.
    swallow: bool,
    /// Neuer Wert aus der Ansicht, den das Fenster noch nicht abgeholt hat.
    pub moved: Option<(TriadPart, f64)>,
    /// Abgebrochener Zug: Das Fenster stellt das Feld wieder her.
    pub cancelled: bool,
    /// Esc hat in diesem Bild nur den Zug abgebrochen: Das Fenster schließt darauf nicht.
    pub esc_taken: bool,
}

impl UcsGrip {
    /// Neue Lage und Werte aus dem Fenster; Zug und Zeigerzustand bleiben.
    pub fn follow(
        old: Option<UcsGrip>,
        stages: [Frame; 4],
        angles: [f64; 3],
        offsets: [f64; 3],
        passive: bool,
    ) -> UcsGrip {
        UcsGrip {
            stages,
            angles,
            offsets,
            hot: old.and_then(|g| g.hot),
            drag: old.and_then(|g| g.drag),
            passive,
            swallow: old.is_some_and(|g| g.swallow),
            moved: None,
            cancelled: false,
            esc_taken: false,
        }
    }

    /// Nehmen die Griffe den Zeiger?
    fn busy(&self) -> bool {
        self.hot.is_some() || self.drag.is_some() || self.swallow
    }

    /// Wert und Form des Griffs `part` für den Zug.
    fn shape(&self, part: TriadPart) -> Option<GripShape> {
        match part {
            TriadPart::Axis(a) => Some(GripShape::Distance {
                at: self.stages[0].origin,
                dir: axis_of(&self.stages[0], a),
                value: self.offsets[a.index()],
            }),
            TriadPart::Handle(a) => {
                let center = self.stages[0].origin;
                Some(GripShape::Angle {
                    center,
                    axis: axis_of(&self.stages[a.index()], a),
                    // Nur für das Bild des Ebenen-Griffs; der Zug braucht ihn nicht.
                    handle: center,
                    value: self.angles[a.index()],
                })
            }
            TriadPart::Plane(_) => None,
        }
    }
}

fn axis_of(f: &Frame, a: TriadAxis) -> DVec3 {
    [f.x, f.y, f.z][a.index()]
}

pub(crate) fn mapper(rect: Rect, state: &AppState) -> Mapper {
    Mapper {
        camera: *state.camera(),
        frame: Frame::WORLD,
        rect,
    }
}

/// Punkt unter `p` in der Drehebene eines Bogens (durch `center`, senkrecht zu `axis`); `None`,
/// wenn der Blick zu flach auf sie fällt oder sie dort hinter der Kamera liegt (Sperre der
/// Skizzentriade, [`screen_to_plane`]).
pub(crate) fn on_arc_plane(map: &Mapper, center: DVec3, axis: DVec3, p: Pos2) -> Option<DVec3> {
    let viewport = Vec2::new(map.rect.width(), map.rect.height());
    let pixel = Vec2::new(p.x - map.rect.left(), p.y - map.rect.top());
    screen_to_plane(&map.camera, &map.frame, viewport, pixel, center, axis)
}

/// Lage des Zeigers für den Zug: Punkt auf dem Pfeil oder Richtung in der Drehebene.
pub(crate) fn grab_at(rect: Rect, state: &AppState, shape: GripShape, p: Pos2) -> Option<DVec3> {
    match shape {
        GripShape::Distance { .. } => grab(&Map { state, rect }, shape, p),
        GripShape::Angle { center, axis, .. } => {
            let v = on_arc_plane(&mapper(rect, state), center, axis, p)? - center;
            (v.length() > 1e-9).then_some(v)
        }
    }
}

/// Bild der Griffe und die Spitzen der gedrehten Achsen (Ergebnis).
struct Layout {
    /// Pfeile der Stufe 0; der Bogen der Achse `k` in Stufe `k + 1`, er läuft mit seinem Winkel mit.
    grips: TriadLayout,
    result: [Option<Pos2>; 3],
}

fn layout(rect: Rect, state: &AppState, g: &UcsGrip) -> Option<Layout> {
    let map = mapper(rect, state);
    let of = |f: &Frame| {
        let t = Triad {
            origin: f.origin,
            rot: DQuat::from_mat3(&DMat3::from_cols(f.x, f.y, f.z)).normalize(),
            ..Triad::default()
        };
        triad_layout(&t, &map, TRIAD_SIZE_PX)
    };
    let mut grips = of(&g.stages[0])?;
    let mut result = [None; 3];
    for k in 0..3 {
        let mut l = of(&g.stages[k + 1])?;
        // Ein Bogen auf der Kante zum Blick lässt sich nicht drehen: nicht zeichnen, nicht treffen.
        let axis = axis_of(&g.stages[k], TriadAxis::ALL[k]);
        let turns = on_arc_plane(&map, g.stages[0].origin, axis, grips.center).is_some();
        grips.arcs[k] = if turns {
            std::mem::take(&mut l.arcs[k])
        } else {
            Vec::new()
        };
        result = l.tips;
    }
    grips.show_planes = false;
    Some(Layout { grips, result })
}

/// Der Griff unter `p`, um die Mitte herum keiner. Anders als an der Skizzentriade, deren Achsen
/// nicht ziehen, gehen Bögen nicht vor: Es gilt der nächste (wie beim Ebenen-Griff), sonst nähme
/// das Bogenende den Pfeil. Bei Gleichstand gilt der Pfeil.
pub(crate) fn nearest_grip(l: &TriadLayout, p: Pos2) -> Option<TriadPart> {
    if l.center.distance(p) <= CENTRE_FREE_PX {
        return None;
    }
    let arrows = TriadAxis::ALL.into_iter().filter_map(|a| {
        let d = segment_distance(p, l.center, l.tips[a.index()]?);
        Some((d, TriadPart::Axis(a)))
    });
    let arcs = TriadAxis::ALL.into_iter().filter_map(|a| {
        let d = polyline_distance(p, &l.arcs[a.index()])?;
        Some((d, TriadPart::Handle(a)))
    });
    arrows
        .chain(arcs)
        .filter(|(d, _)| *d <= TRIAD_HIT_PX)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, part)| part)
}

/// Führt den Zug bis zum Zeiger `p`; liefert den neuen Wert (mm bzw. Grad).
fn drag_to(rect: Rect, state: &AppState, d: &mut UcsDrag, p: Pos2, free: bool) -> Option<f64> {
    let v = match d.grip.shape {
        GripShape::Distance { .. } => {
            let map = Map { state, rect };
            let v = dragged(&map, d.grip, p)?;
            // Ein bloßer Klick springt nicht auf den nächsten Schritt.
            if !d.moved && (v - d.grip.start_value).abs() <= 1e-9 {
                return None;
            }
            map.stepped(d.grip.shape, v)
        }
        GripShape::Angle { axis, .. } => {
            let now = grab_at(rect, state, d.grip.shape, p)?;
            let raw = signed_deg(d.grip.start, now, axis).to_radians();
            d.raw = crate::sketch_grips::unwrapped_angle(d.raw, raw);
            // Fang wie am Drehbogen der Skizzentriade: auf die Drehung seit dem Greifen.
            d.grip.start_value + snap_angle(d.raw, free).to_degrees()
        }
    };
    if !v.is_finite() || v.abs() > MAX_COORD_MM {
        return None;
    }
    d.moved |= (v - d.grip.start_value).abs() > 1e-9;
    d.moved.then_some(v)
}

/// Zeiger und Tasten für die Griffe (nach `hover` wie [`crate::plane_grip::input`]). Liefert
/// `true`, solange ein Griff den Zeiger nimmt: Dann wählt ein Klick nichts, die Ansicht dreht nicht
/// und es gibt keine Fangpunkte.
pub fn input(ui: &egui::Ui, rect: Rect, state: &mut AppState, hover: Option<Pos2>) -> bool {
    let Some(mut g) = state.ucs_grip else {
        return false;
    };
    let (down, pressed, released, sec_down, sec_pressed, latest, esc, free) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
            i.pointer.primary_released(),
            i.pointer.secondary_down(),
            i.pointer.button_pressed(PointerButton::Secondary),
            i.pointer.latest_pos(),
            i.key_pressed(egui::Key::Escape),
            i.modifiers.ctrl,
        )
    });
    // Auch das Bild des Loslassens gehört noch den Griffen (kein Klick in die Ansicht).
    let mut taken = g.busy();
    if let Some(mut d) = g.drag {
        if sec_pressed || esc {
            // Wie bei den übrigen Griffen: Esc oder Rechtsklick nimmt nur den Zug zurück.
            g.drag = None;
            g.hot = None;
            g.moved = None;
            g.cancelled = true;
            g.esc_taken = esc;
            g.swallow = true;
        } else {
            // Wurde die Taste außerhalb dieser Ansicht losgelassen (anderer Tab), endet der Zug ohne
            // neuen Wert.
            if (down || released)
                && let Some(v) = latest.and_then(|p| drag_to(rect, state, &mut d, p, free))
            {
                g.moved = Some((d.part, v));
            }
            g.drag = down.then_some(d);
        }
    } else if g.swallow {
        g.swallow = down || sec_down;
    } else {
        g.hot = hover
            .filter(|_| !g.passive)
            .and_then(|p| layout(rect, state, &g).and_then(|l| nearest_grip(&l.grips, p)));
        if pressed
            && let Some(part) = g.hot
            && let Some(shape) = g.shape(part)
        {
            match hover.and_then(|p| grab_at(rect, state, shape, p)) {
                Some(start) => {
                    g.drag = Some(UcsDrag {
                        part,
                        grip: GripDrag {
                            start_value: shape.value(),
                            start,
                            shape,
                        },
                        raw: 0.0,
                        moved: false,
                    });
                }
                // Pfeil längs zum Blick oder Bogen am Rand der Sperre: kein Zug, der Klick gehört
                // trotzdem dem Griff.
                None => g.swallow = true,
            }
            // Der Zug nimmt einem Feld die Tastatur: Esc bricht ihn ab.
            ui.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        taken = g.busy();
    }
    if taken && let Some(s) = state.snap_pick.as_mut() {
        s.release(ui.input(|i| i.modifiers.command));
    }
    state.ucs_grip = Some(g);
    taken
}

/// Zeichnet die Griffe über der Szene in den Achsfarben des Themas; stehen Achsen durch die Winkel
/// anders als die Pfeile, dazu als dünne Linien bis zu den Bögen das gedrehte System.
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState) {
    let Some(g) = state.ucs_grip.as_ref() else {
        return;
    };
    let Some(l) = layout(rect, state, g) else {
        return;
    };
    let col = sketch_colors(state.dark);
    let hot = g.drag.map(|d| d.part).or(g.hot);
    let center = l.grips.center;
    for a in TriadAxis::ALL {
        let turned = axis_of(&g.stages[3], a).distance(axis_of(&g.stages[0], a)) > 1e-9;
        if turned && let Some(tip) = l.result[a.index()] {
            let end = center + (tip - center) * ARC_FRAC;
            painter.line_segment([center, end], Stroke::new(RESULT_PX, axis_color(&col, a)));
        }
    }
    triad_paint(painter, &l.grips, &Triad::default(), hot, None, &col);
    paint_heads(painter, &l.grips, hot, &col);
}

/// Pfeilspitzen an den Achsen von `l`, die unter dem Zeiger (`hot`) größer und heller.
pub(crate) fn paint_heads(
    painter: &egui::Painter,
    l: &TriadLayout,
    hot: Option<TriadPart>,
    col: &SketchColors,
) {
    let center = l.center;
    for a in TriadAxis::ALL {
        let Some(tip) = l.tips[a.index()] else {
            continue;
        };
        let busy = hot == Some(TriadPart::Axis(a));
        let look = grip_look(busy);
        let v = (tip - center).normalized();
        // Zeigt der Pfeil zum Betrachter, entfällt die Spitze.
        if center.distance(tip) <= look.head_len {
            continue;
        }
        let n = egui::vec2(-v.y, v.x) * look.head_half;
        let back = tip - v * look.head_len;
        let color = axis_color(col, a);
        let color = if busy { lighten(color) } else { color };
        painter.add(Shape::convex_polygon(
            vec![tip, back + n, back - n],
            color,
            Stroke::NONE,
        ));
    }
}

/// Hilfe für Tests: Bildschirmlage eines Griffs (Pfeilspitze bzw. Mitte des Bogens).
#[doc(hidden)]
pub fn grip_point(state: &AppState, rect: Rect, part: TriadPart) -> Option<Pos2> {
    let l = layout(rect, state, state.ucs_grip.as_ref()?)?.grips;
    match part {
        TriadPart::Axis(a) => l.tips[a.index()],
        TriadPart::Handle(a) => {
            let arc = &l.arcs[a.index()];
            arc.get(arc.len() / 2).copied()
        }
        TriadPart::Plane(_) => None,
    }
}
