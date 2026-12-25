//! Randringe periodischer Flächen im Parameterraum: Jede Schleife wird für sich aufgerollt und
//! kann eine Periode neben dem äußeren Rand liegen.

use planora_kernel::Surface;
use planora_kernel::boolean::winding;
use planora_math::DVec2;

/// Verschiebt die Löcher (`rings[1..]`) um ganze Perioden in den äußeren Rand `rings[0]`. Zwei
/// Schleifen kreuzen sich nie; einzelne Punkte können aber auf dem Sehnenzug des äußeren Rands
/// oder knapp daneben liegen, darum gewinnt die Lage mit den meisten Punkten darin. Liegt ein Loch
/// in keiner Lage innen, ist der Rand widersprüchlich: `false`.
pub(crate) fn align_holes(surface: &Surface, rings: &mut [Vec<DVec2>]) -> bool {
    let (pu, pv) = (surface.u_period(), surface.v_period());
    let Some((outer, holes)) = rings.split_first_mut() else {
        return true;
    };
    if (pu.is_none() && pv.is_none()) || outer.len() < 3 {
        return true;
    }
    let (lo, hi) = bounds(outer);
    for hole in holes.iter_mut().filter(|h| h.len() >= 3) {
        let (a, b) = bounds(hole);
        // Alle Verschiebungen, bei denen sich die Hüllrechtecke überlappen.
        let shifts = |period: Option<f64>, lo: f64, hi: f64, a: f64, b: f64| match period {
            Some(p) if (lo - b).is_finite() && (hi - a).is_finite() => {
                let (first, last) = (((lo - b) / p).ceil(), ((hi - a) / p).floor());
                (first as i64..=last as i64).map(|k| k as f64 * p).collect()
            }
            _ => vec![0.0],
        };
        let dus: Vec<f64> = shifts(pu, lo.x, hi.x, a.x, b.x);
        let dvs: Vec<f64> = shifts(pv, lo.y, hi.y, a.y, b.y);
        let mut best = (0, DVec2::ZERO);
        for d in dus
            .iter()
            .flat_map(|du| dvs.iter().map(move |dv| DVec2::new(*du, *dv)))
        {
            let inside = hole.iter().filter(|p| winding(outer, **p + d) != 0).count();
            if inside > best.0 {
                best = (inside, d);
            }
        }
        if best.0 == 0 {
            return false;
        }
        for p in hole.iter_mut() {
            *p += best.1;
        }
    }
    true
}

fn bounds(ring: &[DVec2]) -> (DVec2, DVec2) {
    ring.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    )
}
