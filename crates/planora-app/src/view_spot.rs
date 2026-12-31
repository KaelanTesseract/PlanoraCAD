//! Freier Platz für eine neue Ansicht auf dem Blatt: nie auf einer vorhandenen, abgeleitete
//! Ansichten bleiben auf ihrer Ausrichtungsachse.

use crate::drawing_state::{FreeArea, default_distance, estimate_view_size};
use crate::drawing_view::center_of;
use crate::state::AppState;
use planora_drawing::{Basis, Drawing, GAP_MM, Projection, Scale, ViewKind, ViewSpec, align_dir};
use planora_math::DVec2;

/// Kleinster Abstand (mm) zu einer vorhandenen Ansicht, unter dem ein Platz als belegt gilt.
const CLEAR_MM: f64 = 5.0;
/// Kleinste halbe Ausdehnung (mm) einer Ansicht: Ohne exakte Körper ist nichts zu messen.
const MIN_HALF_MM: f64 = 1.0;

/// Rechteck auf dem Blatt: links unten, rechts oben.
type Area = (DVec2, DVec2);

fn half_size(state: &AppState, kind: ViewKind, scale: Scale) -> DVec2 {
    let (w, h) = estimate_view_size(&state.bodies, kind);
    (DVec2::new(w, h) * scale.factor() / 2.0).max(DVec2::splat(MIN_HALF_MM))
}

/// Geschätzte Blattflächen der vorhandenen Ansichten.
fn taken(state: &AppState, d: &Drawing) -> Vec<Area> {
    let area = |v: &ViewSpec| {
        let c = center_of(d, v.id, d.views.len())?;
        let h = half_size(state, v.kind, v.scale);
        Some((c - h, c + h))
    };
    d.views.iter().filter_map(area).collect()
}

/// Liegen `a` und `b` näher als `gap` beieinander?
fn near(a: Area, b: &Area, gap: f64) -> bool {
    let gap = gap - 1e-6;
    a.0.x - gap < b.1.x && b.0.x < a.1.x + gap && a.0.y - gap < b.1.y && b.0.y < a.1.y + gap
}

/// Abstand der neuen Ansicht `kind` von `parent` auf ihrer Ausrichtungsachse: der Vorgabeabstand,
/// hinter Ansichten, die dort schon liegen. Die Rückansicht (jede Ansicht mit derselben Achse wie
/// `parent`) lässt den Platz der Seitenansicht frei und steht daneben, auch wenn die Seitenansicht
/// noch fehlt; sie darf auf beide Seiten. Ragt die Lage aus dem freien Bereich, wird die Lücke halb
/// so breit; passt auch das nicht, gilt die Lage, die am wenigsten hinausragt.
pub(crate) fn aligned_distance(
    state: &AppState,
    d: &Drawing,
    free: FreeArea,
    parent: &ViewSpec,
    kind: ViewKind,
) -> f64 {
    let scale = parent.scale;
    let base = default_distance(&state.bodies, parent.kind, kind, scale, scale);
    let (Some((dx, dy)), Some(centre)) = (
        align_dir(d.projection, parent.kind, kind),
        center_of(d, parent.id, d.views.len()),
    ) else {
        return base;
    };
    let dir = DVec2::new(dx, dy);
    let half = half_size(state, kind, scale);
    let others = taken(state, d);
    let at = |dist: f64| (centre + dir * dist - half, centre + dir * dist + half);
    let past = |sign: f64, start: f64, gap: f64| {
        let mut dist = start;
        // Jede Runde lässt mindestens eine Ansicht hinter sich.
        for _ in 0..=others.len() {
            let far = others
                .iter()
                .filter(|o| near(at(sign * dist), o, CLEAR_MM))
                .map(|o| {
                    let along = |p: DVec2| (p - centre).dot(dir) * sign;
                    along(o.0).max(along(o.1))
                })
                .reduce(f64::max);
            let Some(far) = far else { break };
            dist = far + gap + half.dot(dir.abs());
        }
        sign * dist
    };
    let same_axis = Basis::of(parent.kind).d.dot(Basis::of(kind).d).abs() > 1.0 - 1e-9;
    if !same_axis {
        let first = past(1.0, base, GAP_MM);
        if first == base {
            return base;
        }
    }
    // Breite der Seitenansicht: Tiefe der Ausgangsansicht.
    let side = [ViewKind::Left, ViewKind::Top, ViewKind::Front]
        .into_iter()
        .find(|k| {
            let axis = align_dir(Projection::First, parent.kind, *k);
            Basis::of(*k).d.dot(Basis::of(parent.kind).d).abs() < 1e-9
                && axis.is_some_and(|(x, _)| x != 0.0)
        })
        .map_or(0.0, |k| 2.0 * half_size(state, k, scale).x);
    let mut spots = Vec::new();
    for gap in [GAP_MM, GAP_MM / 2.0] {
        let next = base - GAP_MM + gap;
        if same_axis {
            let beside = next + side + gap;
            spots.extend([past(1.0, beside, gap), past(-1.0, beside, gap)]);
        }
        spots.push(past(1.0, next, gap));
        if same_axis {
            spots.push(past(-1.0, next, gap));
        }
    }
    let (lo, hi) = bounds(free);
    let outside = |dist: f64| {
        let r = at(dist);
        let over = (lo - r.0).max(DVec2::ZERO) + (r.1 - hi).max(DVec2::ZERO);
        over.dot(dir.abs())
    };
    let mut best = (f64::INFINITY, base);
    for dist in spots {
        let over = outside(dist);
        if over < best.0 - 1e-6 {
            best = (over, dist);
        }
    }
    best.1
}

fn bounds(free: FreeArea) -> Area {
    (
        DVec2::new(free.0.0, free.0.1),
        DVec2::new(free.1.0, free.1.1),
    )
}

/// Mitte und Maßstab einer frei liegenden neuen Ansicht: `want`, wenn dort keine andere liegt,
/// sonst die nächste freie Stelle im freien Bereich. Passt eine Isometrie nirgends hin, wird sie
/// kleiner; eine Normansicht behält den Maßstab. Bleibt kein Platz, liegt die Ansicht rechts neben
/// allen anderen.
pub(crate) fn free_spot(
    state: &AppState,
    d: &Drawing,
    free: FreeArea,
    kind: ViewKind,
    want: (f64, f64),
    scale: Scale,
) -> ((f64, f64), Scale) {
    let others = taken(state, d);
    let want = DVec2::new(want.0, want.1);
    let half = half_size(state, kind, scale);
    if !others
        .iter()
        .any(|o| near((want - half, want + half), o, 0.0))
    {
        return ((want.x, want.y), scale);
    }
    let mut scales = vec![scale];
    if !kind.is_normal() {
        let smaller = Scale::SERIES
            .into_iter()
            .filter(|s| s.factor() < scale.factor());
        scales.extend(smaller);
        scales.sort_by(|a, b| b.factor().total_cmp(&a.factor()));
    }
    let (lo, hi) = bounds(free);
    for scale in scales {
        let half = half_size(state, kind, scale);
        let (first, last) = (lo + half, hi - half);
        if first.x > last.x || first.y > last.y {
            continue;
        }
        // Lieber nah am Wunsch als mit der vollen Lücke: Weiter weg liegt der Platz anderer
        // Ansichten.
        for gap in [GAP_MM / 2.0, CLEAR_MM] {
            // Die nächste freie Stelle berührt je Achse den Wunsch, den Rand oder eine Ansicht.
            let room = half + DVec2::splat(gap);
            let near_x = others.iter().flat_map(|o| [o.0.x - room.x, o.1.x + room.x]);
            let near_y = others.iter().flat_map(|o| [o.0.y - room.y, o.1.y + room.y]);
            let xs: Vec<f64> = [want.x, first.x, last.x]
                .into_iter()
                .chain(near_x)
                .map(|x| x.clamp(first.x, last.x))
                .collect();
            let ys = [want.y, first.y, last.y]
                .into_iter()
                .chain(near_y)
                .map(|y| y.clamp(first.y, last.y));
            let best = ys
                .flat_map(|y| xs.iter().map(move |x| DVec2::new(*x, y)))
                .filter(|c| !others.iter().any(|o| near((*c - half, *c + half), o, gap)))
                .min_by(|a, b| (*a - want).length().total_cmp(&(*b - want).length()));
            if let Some(c) = best {
                return ((c.x, c.y), scale);
            }
        }
    }
    let right = others
        .iter()
        .map(|o| o.1.x)
        .fold(f64::NEG_INFINITY, f64::max);
    ((right + GAP_MM + half.x, want.y), scale)
}
