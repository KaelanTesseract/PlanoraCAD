//! Elliptische Zylinder und Kegel in den Flächenintegralen: `|Sᵤ × Sᵥ| = (r + s·v)·w(u)` mit
//! `w(u) = √(sin²u + k²·(cos²u + s²))`. An den Enden der großen Halbachse (`u = nπ`) hat `w` bei
//! flachen Ellipsen fast einen Knick; dort werden die Abschnitte feiner.

use planora_kernel::Surface;
use std::f64::consts::{FRAC_PI_2, PI};

/// Neigung des Mantels und Verhältnis der Halbachsen einer elliptischen Fläche.
fn slope_ratio(s: &Surface) -> Option<(f64, f64)> {
    match s {
        Surface::EllipticCylinder { major, minor, .. } => Some((0.0, minor / major)),
        Surface::EllipticCone { slope, ratio, .. } => Some((*slope, *ratio)),
        _ => None,
    }
}

/// Der Anteil `w(u)` von `|Sᵤ × Sᵥ|`; 1 für Flächen, die nicht elliptisch sind.
pub(crate) fn around(s: &Surface, u: f64) -> f64 {
    slope_ratio(s).map_or(1.0, |(slope, k)| {
        let (sin, cos) = u.sin_cos();
        (sin * sin + k * k * (cos * cos + slope * slope)).sqrt()
    })
}

/// Teilt die Strecke von `a` nach `b` (Winkel `u`) für die Gauß-Regel: Grenzen als Anteile von 0
/// bis 1. Abschnitte höchstens π/2; bei elliptischen Flächen verdreifacht sich ihre Länge von den
/// Enden der großen Halbachse aus, beginnend mit der Breite des Fast-Knicks.
pub(crate) fn cuts(s: &Surface, a: f64, b: f64) -> Vec<f64> {
    let span = (b - a).abs();
    let Some((slope, k)) = slope_ratio(s) else {
        let n = (span / FRAC_PI_2).ceil().max(1.0) as usize;
        return (0..=n).map(|i| i as f64 / n as f64).collect();
    };
    let width = (k * (1.0 + slope * slope).sqrt()).max(1e-6);
    let mut out = vec![0.0, 1.0];
    let (lo, hi) = (a.min(b), a.max(b));
    for m in ((lo - FRAC_PI_2) / PI).floor() as i64..=((hi + FRAC_PI_2) / PI).ceil() as i64 {
        let tip = m as f64 * PI;
        let mut at = vec![tip, tip + FRAC_PI_2];
        let mut d = width;
        while d < FRAC_PI_2 {
            at.extend([tip - d, tip + d]);
            d *= 3.0;
        }
        out.extend(
            at.into_iter()
                .filter(|u| *u > lo && *u < hi)
                .map(|u| (u - a) / (b - a)),
        );
    }
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}
