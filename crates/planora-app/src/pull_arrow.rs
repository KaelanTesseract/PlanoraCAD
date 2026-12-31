//! Pfeil der Zugrichtung in der Ansicht (Entformung 10g, Task 8): Solange ein Fenster mit
//! Richtung offen ist und die Richtung sich auflöst, zeigt ein Pfeil an der Mitte der gewählten
//! Körper die Zugrichtung, auf dem Bildschirm immer gleich lang.

use crate::mass_cache::body_index;
use crate::plane_grip::{RIM_PX, paint_rim, screen_of};
use crate::state::AppState;
use crate::theme::rim_color;
use crate::theme::sketch_colors;
use egui::{Pos2, Rect, Shape, Stroke};
use planora_drawing::BodyKey;
use planora_math::DVec3;

/// Länge des Pfeils in Pixeln.
const ARROW_PX: f32 = 70.0;

/// Mitte der gemeinsamen Hülle der vorhandenen Körper unter `bodies`; `None` ohne Körper (oder
/// nur mit leeren Hüllen).
pub fn bodies_center(state: &AppState, bodies: &[BodyKey]) -> Option<DVec3> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut any = false;
    for &k in bodies {
        let Some(i) = body_index(state, k) else {
            continue;
        };
        let (bmin, bmax) = state.bodies[i].bounds;
        // Leeres Netz: Hülle (MAX, MIN) zählt nicht.
        if !(bmin.is_finite() && bmax.is_finite()) || bmin.cmpgt(bmax).any() {
            continue;
        }
        lo = lo.min(bmin);
        hi = hi.max(bmax);
        any = true;
    }
    any.then(|| (lo + hi) * 0.5)
}

/// Fuß und Richtungen der Pfeile des offenen Fensters mit Richtung ([`AppState::pull_pick`]);
/// `None` ohne Fenster, ohne Körper oder wenn die Richtung sich nicht auflöst.
pub fn arrow_of(state: &AppState) -> Option<(DVec3, Vec<DVec3>)> {
    let pick = state.pull_pick.as_ref()?;
    let (bodies, direction) = pick.arrow.as_ref()?;
    let d = crate::direction_cache::resolved_direction(state, &direction.reference)?;
    let origin = bodies_center(state, bodies)?;
    let d = if direction.flip { -d } else { d };
    // „Beide“ (Zugänglichkeit): auch der umgekehrte Pfeil.
    Some((
        origin,
        if pick.arrow_both {
            vec![d, -d]
        } else {
            vec![d]
        },
    ))
}

/// Fuß und Spitze des Pfeils von `origin` in Richtung `dir` auf dem Bildschirm (`ARROW_PX`
/// lang); `None`, wenn er nicht zu sehen ist (hinter der Kamera, genau zum Betrachter hin).
pub fn arrow_ends(state: &AppState, rect: Rect, origin: DVec3, dir: DVec3) -> Option<(Pos2, Pos2)> {
    let dir = dir.normalize_or_zero();
    if dir == DVec3::ZERO {
        return None;
    }
    let a = screen_of(state, rect, origin)?;
    let b = screen_of(state, rect, origin + dir)?;
    // Das Bild einer Geraden ist eine Gerade: Die Spitze liegt in Richtung des Bilds von `dir`,
    // genau `ARROW_PX` vom Fuß (auch in der Perspektive).
    let v = b - a;
    if v.length() <= 1e-6 {
        return None;
    }
    Some((a, a + v.normalized() * ARROW_PX))
}

/// Zeichnet je Richtung unter `dirs` einen Pfeil ab `origin` (über der Szene).
pub fn paint(painter: &egui::Painter, rect: Rect, state: &AppState, origin: DVec3, dirs: &[DVec3]) {
    let color = sketch_colors(state.dark).selected;
    let stroke = Stroke::new(2.0, color);
    for &dir in dirs {
        let Some((a, b)) = arrow_ends(state, rect, origin, dir) else {
            continue;
        };
        paint_rim(painter, a, b, (2.0, 12.0, 6.0), color);
        painter.circle_filled(a, 3.5 + RIM_PX, rim_color(color));
        painter.line_segment([a, b], stroke);
        let v = (b - a).normalized();
        let n = egui::vec2(-v.y, v.x);
        let back = b - v * 12.0;
        painter.add(Shape::convex_polygon(
            vec![b, back + n * 6.0, back - n * 6.0],
            color,
            Stroke::NONE,
        ));
        painter.circle_filled(a, 3.5, color);
    }
}
