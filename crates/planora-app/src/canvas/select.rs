//! Treffer, Hervorhebung und Auswahl auf der Zeichenfläche (Plug-ins Etappe 3, Task 8). Alles
//! rechnet in Weltmaß (mm) über das Raster [`SpatialIndex`]; Bildschirmmaß kennt nur der Aufrufer
//! (Toleranz in mm = Pixel / Maßstab).

use super::index::{SpatialIndex, half_width, overlaps, select_bounds_at};
use super::store::CanvasStore;
use egui::Pos2;
use planora_plugin_api::draw::{Element, Geometry};
use std::collections::BTreeSet;

type P = [f64; 2];
type Rect = [P; 2];

/// Rahmen von links nach rechts: ganz drin (`Window`); von rechts nach links: berührt
/// (`Crossing`), wie in der Skizze (`BoxSelect::is_window`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxMode {
    Window,
    Crossing,
}

pub fn box_mode(start: Pos2, now: Pos2) -> BoxMode {
    if start.x <= now.x {
        BoxMode::Window
    } else {
        BoxMode::Crossing
    }
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn seg_dist(p: P, a: P, b: P) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, [a[0] + t * d[0], a[1] + t * d[1]])
}

/// Kleinster Abstand zu den Kanten eines Linienzugs.
fn ring_dist(p: P, pts: &[P], closed: bool) -> f64 {
    if pts.len() == 1 {
        return dist(p, pts[0]);
    }
    let mut d = f64::MAX;
    for w in pts.windows(2) {
        d = d.min(seg_dist(p, w[0], w[1]));
    }
    if closed && pts.len() > 2 {
        d = d.min(seg_dist(p, pts[pts.len() - 1], pts[0]));
    }
    d
}

/// Gerade-ungerade-Regel.
fn in_ring(p: P, pts: &[P]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn in_area(p: P, outer: &[P], holes: &[Vec<P>]) -> bool {
    in_ring(p, outer) && !holes.iter().any(|h| in_ring(p, h))
}

/// Bogenlänge in Grad: `end == start` ein Punkt, ab 360 der volle Kreis.
fn sweep_of(start: f64, end: f64) -> f64 {
    if (end - start).abs() >= 360.0 {
        360.0
    } else {
        (end - start).rem_euclid(360.0)
    }
}

fn arc_pt(c: P, r: f64, deg: f64) -> P {
    let a = deg.to_radians();
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

/// Der Bogen als Linienzug (für die Rahmenprüfung).
fn arc_points(c: P, r: f64, start: f64, end: f64) -> Vec<P> {
    let sweep = sweep_of(start, end);
    let n = ((sweep / 3.0).ceil() as usize).clamp(2, 120);
    (0..=n)
        .map(|i| arc_pt(c, r, start + sweep * i as f64 / n as f64))
        .collect()
}

fn rect_dist(p: P, r: Rect) -> f64 {
    let dx = (r[0][0] - p[0]).max(0.0).max(p[0] - r[1][0]);
    let dy = (r[0][1] - p[1]).max(0.0).max(p[1] - r[1][1]);
    dx.hypot(dy)
}

/// Abstand von `p` zur Form des Elements ohne Strichbreite; 0 innerhalb gefüllter Formen. `k` ist
/// der Maßstab in Pixeln je mm (für Text mit Bildschirmhöhe).
fn raw_distance(e: &Element, p: P, k: f64) -> f64 {
    let filled = e.style.fill.is_some();
    match &e.geometry {
        Geometry::Line { a, b } => seg_dist(p, *a, *b),
        Geometry::Polyline { points, closed } => {
            if *closed && filled && in_ring(p, points) {
                0.0
            } else {
                ring_dist(p, points, *closed)
            }
        }
        Geometry::Circle { center, radius } => {
            let d = dist(p, *center);
            if filled && d <= *radius {
                0.0
            } else {
                (d - radius).abs()
            }
        }
        Geometry::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            let sweep = sweep_of(*start_deg, *end_deg);
            let a = (p[1] - center[1])
                .atan2(p[0] - center[0])
                .to_degrees()
                .rem_euclid(360.0);
            if sweep > 0.0 && (a - start_deg).rem_euclid(360.0) <= sweep {
                (dist(p, *center) - radius).abs()
            } else {
                dist(p, arc_pt(*center, *radius, *start_deg))
                    .min(dist(p, arc_pt(*center, *radius, *end_deg)))
            }
        }
        Geometry::Area { outer, holes } => {
            if in_area(p, outer, holes) {
                0.0
            } else {
                holes.iter().fold(ring_dist(p, outer, true), |d, h| {
                    d.min(ring_dist(p, h, true))
                })
            }
        }
        Geometry::Text { .. } | Geometry::Image { .. } => {
            rect_dist(p, select_bounds_at(e, Some(k)))
        }
    }
}

fn in_rect(p: P, r: Rect) -> bool {
    p[0] >= r[0][0] && p[0] <= r[1][0] && p[1] >= r[0][1] && p[1] <= r[1][1]
}

/// Schneidet die Strecke das Rechteck (Abschneiden nach Liang–Barsky)?
fn seg_hits_rect(a: P, b: P, r: Rect) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let d = [b[0] - a[0], b[1] - a[1]];
    for (p, q) in [
        (-d[0], a[0] - r[0][0]),
        (d[0], r[1][0] - a[0]),
        (-d[1], a[1] - r[0][1]),
        (d[1], r[1][1] - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

fn ring_hits_rect(pts: &[P], closed: bool, r: Rect) -> bool {
    if pts.len() == 1 {
        return in_rect(pts[0], r);
    }
    pts.windows(2).any(|w| seg_hits_rect(w[0], w[1], r))
        || (closed && pts.len() > 2 && seg_hits_rect(pts[pts.len() - 1], pts[0], r))
}

/// Berührt die Form des Elements das Rechteck (den Rand, bei gefüllten Formen auch die Fläche)?
fn touches(e: &Element, r: Rect, k: f64) -> bool {
    let mid = [(r[0][0] + r[1][0]) / 2.0, (r[0][1] + r[1][1]) / 2.0];
    let filled = e.style.fill.is_some();
    match &e.geometry {
        Geometry::Line { a, b } => seg_hits_rect(*a, *b, r),
        Geometry::Polyline { points, closed } => {
            ring_hits_rect(points, *closed, r) || (*closed && filled && in_ring(mid, points))
        }
        Geometry::Circle { center, radius } => {
            let near = rect_dist(*center, r);
            let far = [r[0][0], r[1][0]]
                .iter()
                .flat_map(|x| [r[0][1], r[1][1]].map(|y| dist(*center, [*x, y])))
                .fold(0.0_f64, f64::max);
            near <= *radius && (filled || far >= *radius)
        }
        Geometry::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => ring_hits_rect(
            &arc_points(*center, *radius, *start_deg, *end_deg),
            false,
            r,
        ),
        Geometry::Area { outer, holes } => {
            ring_hits_rect(outer, true, r)
                || holes.iter().any(|h| ring_hits_rect(h, true, r))
                || in_area(mid, outer, holes)
        }
        Geometry::Text { .. } | Geometry::Image { .. } => overlaps(select_bounds_at(e, Some(k)), r),
    }
}

/// Index der Ebene (Zeichenreihenfolge) und das Element zu einer Kennung.
fn lookup(store: &CanvasStore, id: u64) -> Option<(usize, &Element)> {
    let (l, e) = store.element(id)?;
    let at = store.layers().iter().position(|x| x.info.id == l.info.id)?;
    Some((at, e))
}

/// Abstand von `p` zum sichtbaren Element: Abstand zur Form minus halbe Weltstrichbreite.
fn distance(e: &Element, p: P, k: f64) -> f64 {
    (raw_distance(e, p, k) - half_width(e)).max(0.0)
}

/// Kandidaten einer Abfrage: das Raster plus die Texte mit Bildschirmhöhe.
fn candidates(idx: &SpatialIndex, r: Rect) -> Vec<u64> {
    let mut ids = idx.query(r);
    ids.extend_from_slice(idx.screen_texts());
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Das Element, dessen Form `p` am nächsten liegt, höchstens `tol_mm` entfernt. Gleich weit: das
/// der oberen Ebene (später gezeichnet); gefüllte Flächen treffen innen (Abstand 0). Weltstriche
/// zählen mit ihrer halben Breite, Bildschirmbreiten deckt `tol_mm` ab; `px_per_mm` ist der
/// Maßstab der Ansicht (für Text mit Höhe in Bildschirmpunkten).
pub fn hit(
    store: &CanvasStore,
    idx: &SpatialIndex,
    p: [f64; 2],
    tol_mm: f64,
    px_per_mm: f64,
) -> Option<u64> {
    hits(store, idx, p, tol_mm, px_per_mm).into_iter().next()
}

/// Alle Elemente unter `p` (wie [`hit`]), das nächste zuerst: nach Abstand, bei gleichem Abstand
/// das der oberen Ebene, dann das mit der größeren Kennung.
pub fn hits(
    store: &CanvasStore,
    idx: &SpatialIndex,
    p: [f64; 2],
    tol_mm: f64,
    px_per_mm: f64,
) -> Vec<u64> {
    let tol = tol_mm.max(0.0);
    let reach = tol + idx.pad_mm();
    let q = [[p[0] - reach, p[1] - reach], [p[0] + reach, p[1] + reach]];
    let mut found: Vec<(f64, usize, u64)> = Vec::new();
    for id in candidates(idx, q) {
        let Some((layer, e)) = lookup(store, id) else {
            continue;
        };
        let d = distance(e, p, px_per_mm);
        if d <= tol {
            found.push((d, layer, id));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    found.into_iter().map(|(_, _, id)| id).collect()
}

/// Die Treffer mit den ausgewählten zuerst (jede Gruppe in ihrer Reihenfolge).
pub fn selected_first(hits: Vec<u64>, selection: &BTreeSet<u64>) -> Vec<u64> {
    let (mut chosen, rest): (Vec<u64>, Vec<u64>) =
        hits.into_iter().partition(|id| selection.contains(id));
    chosen.extend(rest);
    chosen
}

/// Die Elemente im Rahmen `r` (min, max): `Window` ganz drin (die Form, ohne Strichbreite),
/// `Crossing` berührt (mit halber Weltstrichbreite); aufsteigend.
pub fn in_box(
    store: &CanvasStore,
    idx: &SpatialIndex,
    r: [[f64; 2]; 2],
    mode: BoxMode,
    px_per_mm: f64,
) -> Vec<u64> {
    let r = [
        [r[0][0].min(r[1][0]), r[0][1].min(r[1][1])],
        [r[0][0].max(r[1][0]), r[0][1].max(r[1][1])],
    ];
    let pad = idx.pad_mm();
    let q = [
        [r[0][0] - pad, r[0][1] - pad],
        [r[1][0] + pad, r[1][1] + pad],
    ];
    candidates(idx, q)
        .into_iter()
        .filter(|id| {
            let Some((_, e)) = lookup(store, *id) else {
                return false;
            };
            match mode {
                BoxMode::Window => {
                    let b = select_bounds_at(e, Some(px_per_mm));
                    b[0][0] >= r[0][0]
                        && b[1][0] <= r[1][0]
                        && b[0][1] >= r[0][1]
                        && b[1][1] <= r[1][1]
                }
                BoxMode::Crossing => {
                    let h = half_width(e);
                    touches(
                        e,
                        [[r[0][0] - h, r[0][1] - h], [r[1][0] + h, r[1][1] + h]],
                        px_per_mm,
                    )
                }
            }
        })
        .collect()
}

/// Klick wie in der Skizze (`SketchSession::select_item`): mit Umschalt/Strg schaltet das Element
/// um, ohne ersetzt es die Auswahl, ein Klick ins Leere ohne leert sie.
pub fn click(sel: &mut BTreeSet<u64>, hit: Option<u64>, extend: bool) {
    match (hit, extend) {
        (Some(id), true) => {
            if !sel.remove(&id) {
                sel.insert(id);
            }
        }
        (Some(id), false) => {
            sel.clear();
            sel.insert(id);
        }
        (None, true) => {}
        (None, false) => sel.clear(),
    }
}

/// Rahmenauswahl: mit Umschalt/Strg kommen die Elemente zur Auswahl hinzu, sonst ersetzen sie sie.
pub fn boxed(sel: &mut BTreeSet<u64>, ids: Vec<u64>, extend: bool) {
    if !extend {
        sel.clear();
    }
    sel.extend(ids);
}
