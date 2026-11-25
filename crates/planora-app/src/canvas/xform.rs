//! Ansicht einer Zeichenfläche (Plug-ins Etappe 3, Task 7): Umrechnung zwischen Welt (f64 mm,
//! y nach oben) und Bildschirm, Zoom um den Zeiger, Schwenken und Einpassen. Plug-ins rechnen nie
//! in Bildschirmkoordinaten; das macht nur der Host mit dieser Umrechnung.

use crate::keymap::{Keymap, mouse};
use egui::emath::TSTransform;
use egui::{Pos2, Rect, Vec2, pos2};

/// Vorgabe: so viele Pixel je Millimeter.
pub const DEFAULT_PX_PER_MM: f32 = 4.0;
/// Kleinster und größter Maßstab in Pixeln je Millimeter.
pub const MIN_PX_PER_MM: f32 = 1e-3;
pub const MAX_PX_PER_MM: f32 = 1e4;
/// Radrate je Punkt (wie in der Zeichnungsansicht).
const WHEEL_RATE: f32 = 0.0015;
/// Rand beim Einpassen (Anteil je Seite).
const FIT_MARGIN: f64 = 0.05;

/// Lage der Ansicht: Maßstab und Weltpunkt in der Mitte der Fläche.
#[derive(Clone, Debug, PartialEq)]
pub struct CanvasXform {
    pub px_per_mm: f32,
    pub center_mm: [f64; 2],
    /// Beim ersten Bild einpassen (der Aufrufer ruft dann [`CanvasXform::fit`]).
    pub fit_pending: bool,
}

impl Default for CanvasXform {
    fn default() -> Self {
        CanvasXform {
            px_per_mm: DEFAULT_PX_PER_MM,
            center_mm: [0.0, 0.0],
            fit_pending: true,
        }
    }
}

impl CanvasXform {
    /// Weltpunkt (mm, y oben) auf den Bildschirm.
    pub fn to_screen(&self, rect: Rect, p: [f64; 2]) -> Pos2 {
        let s = self.px_per_mm as f64;
        let c = rect.center();
        pos2(
            (c.x as f64 + (p[0] - self.center_mm[0]) * s) as f32,
            (c.y as f64 - (p[1] - self.center_mm[1]) * s) as f32,
        )
    }

    /// Bildschirmpunkt auf die Welt.
    pub fn to_world(&self, rect: Rect, p: Pos2) -> [f64; 2] {
        let s = self.px_per_mm as f64;
        let c = rect.center();
        [
            self.center_mm[0] + (p.x as f64 - c.x as f64) / s,
            self.center_mm[1] - (p.y as f64 - c.y as f64) / s,
        ]
    }

    /// Zoomt um `f`; der Weltpunkt unter `at` bleibt unter `at`.
    pub fn zoom_about(&mut self, rect: Rect, at: Pos2, f: f32) {
        if !f.is_finite() || f <= 0.0 {
            return;
        }
        let w = self.to_world(rect, at);
        self.px_per_mm = (self.px_per_mm * f).clamp(MIN_PX_PER_MM, MAX_PX_PER_MM);
        let s = self.px_per_mm as f64;
        let c = rect.center();
        self.center_mm = [
            w[0] - (at.x as f64 - c.x as f64) / s,
            w[1] + (at.y as f64 - c.y as f64) / s,
        ];
        self.fit_pending = false;
    }

    /// Schwenkt um `delta` Bildschirmpunkte (die Welt folgt der Hand).
    pub fn pan(&mut self, delta: Vec2) {
        let s = self.px_per_mm as f64;
        self.center_mm[0] -= delta.x as f64 / s;
        self.center_mm[1] += delta.y as f64 / s;
        self.fit_pending = false;
    }

    /// Passt `bounds` (min, max in mm) mit 5 % Rand in `rect` ein.
    pub fn fit(&mut self, rect: Rect, bounds: [[f64; 2]; 2]) {
        self.fit_pending = false;
        let w = (bounds[1][0] - bounds[0][0]).abs();
        let h = (bounds[1][1] - bounds[0][1]).abs();
        self.center_mm = [
            (bounds[0][0] + bounds[1][0]) / 2.0,
            (bounds[0][1] + bounds[1][1]) / 2.0,
        ];
        let k = 1.0 + 2.0 * FIT_MARGIN;
        let sx = rect.width() as f64 / (w * k).max(1e-9);
        let sy = rect.height() as f64 / (h * k).max(1e-9);
        let s = sx.min(sy);
        self.px_per_mm = if s.is_finite() {
            (s as f32).clamp(MIN_PX_PER_MM, MAX_PX_PER_MM)
        } else {
            DEFAULT_PX_PER_MM
        };
    }

    /// Sichtbarer Ausschnitt der Welt: (min, max).
    pub fn visible(&self, rect: Rect) -> [[f64; 2]; 2] {
        let a = self.to_world(rect, rect.left_bottom());
        let b = self.to_world(rect, rect.right_top());
        [
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        ]
    }

    /// Umrechnung für gebaute Netze (Task 8): Ein Netz, das mit `built_px_per_mm` um `origin`
    /// gebaut ist (Punkt `p` liegt bei `((p.x - o.x) * b, -(p.y - o.y) * b)`, y nach unten),
    /// landet damit auf dem Bildschirm, ohne neu gebaut zu werden.
    pub fn to_tst(&self, rect: Rect, origin: [f64; 2], built_px_per_mm: f32) -> TSTransform {
        let b = built_px_per_mm.max(f32::MIN_POSITIVE);
        TSTransform::new(self.to_screen(rect, origin).to_vec2(), self.px_per_mm / b)
    }
}

/// Mausrad, Zwei-Finger-Geste und Schwenken nach der Tastenbelegung. `true`, wenn sich die
/// Ansicht geändert hat.
pub fn input(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: Rect,
    km: &Keymap,
    x: &mut CanvasXform,
) -> bool {
    let before = x.clone();
    if response.hovered()
        && let Some(p) = response.hover_pos()
    {
        let f = mouse::pinch(ui) * mouse::wheel_factor(km, ui, WHEEL_RATE);
        if f != 1.0 && f.is_finite() {
            x.zoom_about(rect, p, f);
        }
    }
    if mouse::pan_2d(km, ui, response) {
        x.pan(response.drag_delta());
    }
    *x != before
}
