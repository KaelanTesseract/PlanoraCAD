//! Parameterbereich einer beschnittenen Fläche aus ihrem Rand, einschließlich der Hochpunkte
//! zwischen den Abtastpunkten. Für Skalieren und Verschmelzen elliptischer Flächen.

use crate::boolean::uv::samples;
use crate::boolean::{FaceGeom, Seg, points_to_uv_indexed};
use crate::geometry::{Surface, UvRect};
use planora_math::{DVec2, DVec3, PI};

/// Reste eines Parameters, die als Rundung gelten (Anteil des Bereichs): Ein Rand so nah an der
/// Naht, am Pol oder am Ende des Bereichs liegt darauf.
pub(crate) const PARAM_SNAP: f64 = 1e-9;
/// Kleinster Unterschied zweier Nachbarpunkte (Anteil des Bereichs), ab dem zwischen ihnen ein
/// Hochpunkt gesucht wird; darunter ist der Rand eine Parameterlinie.
const FLAT_PARAM: f64 = 1e-11;
/// Schritte des Goldenen Schnitts; der Fehler des Werts ist quadratisch klein.
const GOLDEN_STEPS: usize = 40;

/// Eine Stelle auf dem Rand: Stück und Anteil.
#[derive(Clone, Copy)]
struct RimPoint {
    seg: usize,
    f: f64,
}

/// Parameterbereich einer gekrümmten Fläche aus ihrer äußeren Schleife, einschließlich der
/// Hochpunkte zwischen den Abtastpunkten. Geschlossene Richtungen: ganzer Umlauf genau eine
/// Periode, Beginn bei Freiformflächen in ihrem Bereich, sonst in (−π, π]. `None` ohne Rand oder
/// bei nicht endlichen Werten.
pub(crate) fn rim_range(g: &FaceGeom) -> Option<UvRect> {
    let segs = g.loops.first()?;
    let mut at: Vec<RimPoint> = Vec::new();
    let mut counts: Vec<usize> = Vec::with_capacity(segs.len());
    for (seg, s) in segs.iter().enumerate() {
        let n = samples(s);
        counts.push(n);
        at.extend((0..n).map(|k| RimPoint {
            seg,
            f: k as f64 / n as f64,
        }));
    }
    let pts: Vec<DVec3> = at.iter().map(|r| segs[r.seg].at(r.f)).collect();
    let poly = points_to_uv_indexed(&g.surface, g.same_sense, &pts);
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for (p, _) in &poly {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let search = PeakSearch {
        surface: &g.surface,
        segs,
        counts: &counts,
        poles: g.surface.pole_vs(),
        periods: DVec2::new(
            g.surface.u_period().unwrap_or(f64::INFINITY),
            g.surface.v_period().unwrap_or(f64::INFINITY),
        ),
        size: hi - lo,
    };
    let n = poly.len();
    for i in 0..n {
        let (p, Some(k)) = poly[i] else { continue };
        for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
            let height = |q: &(DVec2, Option<usize>)| sign * (q.0[axis] - p[axis]);
            let (before, after) = (height(&poly[(i + n - 1) % n]), height(&poly[(i + 1) % n]));
            let flat = FLAT_PARAM * search.size[axis];
            if before > 0.0 || after > 0.0 || before.min(after) > -flat {
                continue;
            }
            let peak = p[axis] + sign * search.above(at[k], p, axis, sign);
            if axis == 0 {
                (lo.x, hi.x) = (lo.x.min(peak), hi.x.max(peak));
            } else {
                (lo.y, hi.y) = (lo.y.min(peak), hi.y.max(peak));
            }
        }
    }
    let domain = match &g.surface {
        Surface::Nurbs(d) => Some(d.surface().domain()),
        _ => None,
    };
    let (u0, u1) = tidy(lo.x, hi.x, g.surface.u_period(), domain.map(|d| d.0));
    let (v0, v1) = tidy(lo.y, hi.y, g.surface.v_period(), domain.map(|d| d.1));
    Some(UvRect { u0, u1, v0, v1 })
}

/// Rundet einen Bereich auf die ganze Periode und die Enden des Definitionsbereichs und legt
/// seinen Anfang in die erste Periode.
fn tidy(lo: f64, hi: f64, period: Option<f64>, domain: Option<(f64, f64)>) -> (f64, f64) {
    let (mut lo, mut hi) = (lo, hi);
    if let Some(t) = period {
        let snap = PARAM_SNAP * t;
        let first = domain.map_or(-PI, |d| d.0);
        let turns = ((lo - first + snap) / t).floor() * t;
        (lo, hi) = (lo - turns, hi - turns);
        if hi - lo >= t - snap {
            hi = lo + t;
        }
    }
    if let Some((a, b)) = domain {
        let snap = PARAM_SNAP * (b - a);
        if (lo - a).abs() <= snap {
            hi = if period.is_some() && hi - lo == b - a {
                b
            } else {
                hi
            };
            lo = a;
        }
        if (hi - b).abs() <= snap {
            hi = b;
        }
    }
    (lo, hi)
}

/// Sucht Hochpunkte eines Parameters zwischen den Abtastpunkten des Rands.
struct PeakSearch<'a> {
    surface: &'a Surface,
    segs: &'a [Seg],
    counts: &'a [usize],
    poles: Vec<f64>,
    /// Perioden, unendlich in offenen Richtungen.
    periods: DVec2,
    size: DVec2,
}

impl PeakSearch<'_> {
    /// Wie weit der Rand neben `r` (Parameter `p`) in Richtung `sign` noch über `p` hinausragt.
    /// `r` und seine Nachbarn müssen einen Hochpunkt einschließen.
    fn above(&self, r: RimPoint, p: DVec2, axis: usize, sign: f64) -> f64 {
        let step = |seg: usize| 1.0 / self.counts[seg] as f64;
        let own = step(r.seg);
        if r.f > 0.0 {
            return self.peak(r.seg, (r.f - own, (r.f + own).min(1.0)), p, axis, sign);
        }
        // Am Anfang eines Stücks liegt der Hochpunkt in ihm oder am Ende des vorigen.
        let before = (r.seg + self.segs.len() - 1) % self.segs.len();
        self.peak(r.seg, (0.0, own), p, axis, sign).max(self.peak(
            before,
            (1.0 - step(before), 1.0),
            p,
            axis,
            sign,
        ))
    }

    fn peak(
        &self,
        seg: usize,
        (mut a, mut b): (f64, f64),
        p: DVec2,
        axis: usize,
        sign: f64,
    ) -> f64 {
        let height = |f: f64| {
            let q = DVec2::from(self.surface.project(self.segs[seg].at(f)));
            // Am Pol ist `u` beliebig.
            let near = |pole: &f64| (q.y - pole).abs() <= FLAT_PARAM.sqrt() * self.size.y;
            if axis == 0 && self.poles.iter().any(near) {
                return 0.0;
            }
            let d = q[axis] - p[axis];
            let t = self.periods[axis];
            let d = if t.is_finite() {
                d - t * (d / t).round()
            } else {
                d
            };
            sign * d
        };
        let golden = 0.5 * (5.0_f64.sqrt() - 1.0);
        let (mut c, mut d) = (b - golden * (b - a), a + golden * (b - a));
        let (mut hc, mut hd) = (height(c), height(d));
        let mut best = hc.max(hd).max(0.0);
        for _ in 0..GOLDEN_STEPS {
            if hc >= hd {
                (b, d, hd) = (d, c, hc);
                c = b - golden * (b - a);
                hc = height(c);
            } else {
                (a, c, hc) = (c, d, hd);
                d = a + golden * (b - a);
                hd = height(d);
            }
            best = best.max(hc).max(hd);
        }
        best
    }
}
