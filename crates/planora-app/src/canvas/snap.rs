//! Fangen auf der Zeichenfläche (Plug-ins Etappe 3, Task 11): Fangpunkte der Plug-ins vor dem
//! Gitter, wie in der Skizze. Ein Fangpunkt fängt innerhalb der Toleranz (8 Bildpunkte in mm,
//! [`crate::sketch_view::PICK_RADIUS_PX`]); das Gitter fängt immer auf den nächsten
//! Gitterpunkt. Die Fangmarke ist die der Skizze (Farbe, Größe, Strich), hier selbst gezeichnet.

use super::store::CanvasStore;
use egui::{Color32, Painter, Pos2, Shape, Stroke, vec2};
use planora_plugin_host::runtime::SnapKind;
use std::collections::HashSet;

/// Ausgeschlossene Fangpunkte, genau so, wie sie im Speicher stehen (Bits von x und y).
pub type SnapExclude = HashSet<[u64; 2]>;

/// Der Schlüssel eines Punkts in [`SnapExclude`].
pub fn exclude_key(p: [f64; 2]) -> [u64; 2] {
    [p[0].to_bits(), p[1].to_bits()]
}

/// Was die Fläche fängt; je Tab und Arbeitsbereich ([`super::tool::CanvasViewState::snap`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapSettings {
    /// Auf das Gitter.
    pub grid: bool,
    /// Auf die Fangpunkte der Ebenen.
    pub points: bool,
}

impl Default for SnapSettings {
    /// Wie in der Skizze: beides an.
    fn default() -> Self {
        SnapSettings {
            grid: true,
            points: true,
        }
    }
}

/// Fängt den Weltpunkt `p`: der nächste Fangpunkt der sichtbaren Ebenen höchstens `tol_mm`
/// entfernt, sonst der nächste Gitterpunkt (Weite `grid_mm`), sonst `p` selbst.
pub fn snap(
    p: [f64; 2],
    store: &CanvasStore,
    grid_mm: f64,
    tol_mm: f64,
    s: SnapSettings,
) -> ([f64; 2], SnapKind) {
    snap_excluding(p, store, grid_mm, tol_mm, s, &SnapExclude::new())
}

/// Wie [`snap`], aber ohne die Fangpunkte in `exclude` (beim Ziehen die Fangpunkte auf den
/// gezogenen Elementen selbst: wie in Fusion fängt Gezogenes nie an seiner eigenen Ausgangslage).
pub fn snap_excluding(
    p: [f64; 2],
    store: &CanvasStore,
    grid_mm: f64,
    tol_mm: f64,
    s: SnapSettings,
    exclude: &SnapExclude,
) -> ([f64; 2], SnapKind) {
    if s.points {
        let tol2 = tol_mm.max(0.0).powi(2);
        let mut best: Option<(f64, [f64; 2])> = None;
        for q in store.snap_points() {
            if !exclude.is_empty() && exclude.contains(&exclude_key(q)) {
                continue;
            }
            let d2 = (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
            if d2 <= tol2 && best.is_none_or(|(b, _)| d2 < b) {
                best = Some((d2, q));
            }
        }
        if let Some((_, q)) = best {
            return (q, SnapKind::Point);
        }
    }
    if s.grid && grid_mm.is_finite() && grid_mm > 0.0 {
        let g = |v: f64| (v / grid_mm).round() * grid_mm;
        return ([g(p[0]), g(p[1])], SnapKind::Grid);
    }
    (p, SnapKind::None)
}

/// Die Fangmarke am Bildschirmpunkt `at` wie in der Skizze: Quadrat für einen Fangpunkt,
/// kleines Plus für das Gitter, nichts ohne Fang.
pub fn paint_mark(painter: &Painter, at: Pos2, kind: SnapKind, dark: bool) {
    let color: Color32 = crate::theme::sketch_colors(dark).snap;
    let stroke = Stroke::new(crate::sketch_view::SNAP_MARK_WIDTH, color);
    let s = crate::sketch_view::SNAP_MARK_PX;
    match kind {
        SnapKind::None => {}
        SnapKind::Point => {
            let points = [(-s, -s), (s, -s), (s, s), (-s, s)]
                .iter()
                .map(|&(x, y)| at + vec2(x, y))
                .collect();
            painter.add(Shape::closed_line(points, stroke));
        }
        SnapKind::Grid => {
            let d = s * 0.6;
            painter.line_segment([at - vec2(d, 0.0), at + vec2(d, 0.0)], stroke);
            painter.line_segment([at - vec2(0.0, d), at + vec2(0.0, d)], stroke);
        }
    }
}
