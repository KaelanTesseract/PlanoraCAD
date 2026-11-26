//! Zeichnen der Fläche (Task 7): Gitter, Fadenkreuz, Lineal und Koordinatenanzeige.

use super::xform::CanvasXform;
use egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, vec2};
use planora_i18n::{DisplayUnit, fmt_num, tr};

/// Kleinster Abstand zweier Gitterpunkte in Pixeln.
const GRID_MIN_PX: f64 = 8.0;
/// Seitenlänge eines Gitterpunkts.
const GRID_DOT_PX: f32 = 1.5;
/// Mehr Gitterpunkte werden nicht gezeichnet.
const GRID_MAX_DOTS: i64 = 200_000;
/// Abstand der beschrifteten Striche im Lineal mindestens.
const RULER_MAJOR_PX: f64 = 60.0;
/// Abstand der kleinen Striche mindestens.
const RULER_MINOR_PX: f64 = 4.0;
/// Mehr Striche liefert das Lineal nicht.
const RULER_MAX_TICKS: i64 = 10_000;

/// Kleinstes Vielfaches 1/2/5·10ᵏ von `base_mm`, das auf dem Bildschirm mindestens 8 px
/// Abstand hat.
pub fn grid_step(px_per_mm: f32, base_mm: f64) -> f64 {
    step_at_least(px_per_mm as f64 * base_mm, GRID_MIN_PX) * base_mm
}

/// Kleinstes 1/2/5·10ᵏ mit `v * Schritt >= min_px`; `v` sind Pixel je Einheit.
fn step_at_least(v: f64, min_px: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return 1.0;
    }
    let k0 = (min_px / v).log10().floor() as i32 - 1;
    for k in k0..k0 + 6 {
        for m in [1.0, 2.0, 5.0] {
            let step = m * 10f64.powi(k);
            if step * v >= min_px * (1.0 - 1e-9) {
                return step;
            }
        }
    }
    10f64.powi(k0 + 6)
}

/// Gitterpunkte im Abstand `grid_step(.., base_mm)` im sichtbaren Teil von `rect`.
pub fn paint_grid(p: &Painter, rect: Rect, x: &CanvasXform, base_mm: f64, col: Color32) {
    let vis = rect.intersect(p.clip_rect());
    if !vis.is_positive() {
        return;
    }
    let step = grid_step(x.px_per_mm, base_mm);
    // Weltfenster des Ausschnitts mit der Umrechnung von `rect` (nicht von `vis`: dessen Mitte
    // liegt woanders), damit Indexbereich und gemalte Lage zusammenpassen.
    let a = x.to_world(rect, vis.left_bottom());
    let b = x.to_world(rect, vis.right_top());
    let v = [
        [a[0].min(b[0]), a[1].min(b[1])],
        [a[0].max(b[0]), a[1].max(b[1])],
    ];
    let (i0, i1) = (
        (v[0][0] / step).ceil() as i64,
        (v[1][0] / step).floor() as i64,
    );
    let (j0, j1) = (
        (v[0][1] / step).ceil() as i64,
        (v[1][1] / step).floor() as i64,
    );
    if i1 < i0 || j1 < j0 || (i1 - i0 + 1).saturating_mul(j1 - j0 + 1) > GRID_MAX_DOTS {
        return;
    }
    let half = vec2(GRID_DOT_PX, GRID_DOT_PX) / 2.0;
    let mut mesh = Mesh::default();
    for i in i0..=i1 {
        for j in j0..=j1 {
            let c = x.to_screen(rect, [i as f64 * step, j as f64 * step]);
            mesh.add_colored_rect(egui::Rect::from_min_max(c - half, c + half), col);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Fadenkreuz durch `at` über die ganze Fläche.
pub fn paint_crosshair(p: &Painter, rect: Rect, at: Pos2, col: Color32) {
    let s = Stroke::new(1.0, col);
    p.line_segment(
        [Pos2::new(rect.left(), at.y), Pos2::new(rect.right(), at.y)],
        s,
    );
    p.line_segment(
        [Pos2::new(at.x, rect.top()), Pos2::new(at.x, rect.bottom())],
        s,
    );
}

/// Striche des waagerechten Lineals: Lage in Pixeln und bei großen Strichen die Beschriftung
/// (Wert mit Einheit). Die Schritte sind 1/2/5·10ᵏ der Anzeigeeinheit.
pub fn ruler_ticks(x: &CanvasXform, rect: Rect, unit: DisplayUnit) -> Vec<(f32, Option<String>)> {
    ticks(x, rect, unit, false)
}

/// Striche des senkrechten Lineals (gleiche Schritte wie [`ruler_ticks`]): Lage in Pixeln (y) und
/// bei großen Strichen die Beschriftung.
pub fn ruler_ticks_vertical(
    x: &CanvasXform,
    rect: Rect,
    unit: DisplayUnit,
) -> Vec<(f32, Option<String>)> {
    ticks(x, rect, unit, true)
}

fn ticks(
    x: &CanvasXform,
    rect: Rect,
    unit: DisplayUnit,
    vertical: bool,
) -> Vec<(f32, Option<String>)> {
    let u = unit.mm_per_unit();
    let px_per_unit = x.px_per_mm as f64 * u;
    let major = step_at_least(px_per_unit, RULER_MAJOR_PX);
    let mantissa = major / 10f64.powi(major.log10().floor() as i32);
    let mut ratio: i64 = if (mantissa - 2.0).abs() < 0.5 { 4 } else { 5 };
    let mut minor = major / ratio as f64;
    if minor * px_per_unit < RULER_MINOR_PX {
        minor = major;
        ratio = 1;
    }
    let decimals = if major >= 1.0 {
        0
    } else {
        (-major.log10()).ceil().max(0.0) as usize
    };
    // Waagerecht läuft die Welt von links nach rechts, senkrecht von unten nach oben.
    let (a, b) = if vertical {
        (
            x.to_world(rect, rect.left_bottom())[1] / u,
            x.to_world(rect, rect.left_top())[1] / u,
        )
    } else {
        (
            x.to_world(rect, rect.left_top())[0] / u,
            x.to_world(rect, rect.right_top())[0] / u,
        )
    };
    let (i0, i1) = ((a / minor).ceil() as i64, (b / minor).floor() as i64);
    let mut out = Vec::new();
    if i1 < i0 || i1 - i0 > RULER_MAX_TICKS {
        return out;
    }
    for i in i0..=i1 {
        let value = i as f64 * minor;
        let px = if vertical {
            x.to_screen(rect, [0.0, value * u]).y
        } else {
            x.to_screen(rect, [value * u, 0.0]).x
        };
        let label =
            (i % ratio == 0).then(|| format!("{} {}", fmt_num(value, decimals), unit.symbol()));
        out.push((px, label));
    }
    out
}

/// Koordinaten für die Anzeige am Zeiger, in der Anzeigeeinheit.
pub fn coords_text(p: [f64; 2], unit: DisplayUnit) -> String {
    let d = unit.decimals();
    let u = unit.mm_per_unit();
    tr!(
        "canvas-coords",
        x = fmt_num(p[0] / u, d),
        y = fmt_num(p[1] / u, d),
        unit = unit.symbol().to_string()
    )
}
