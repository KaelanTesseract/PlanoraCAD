//! Kurvengeometrie der Skizzenkurven in Gleitkommazahlen: Auswertung, Parameterbereich,
//! Krümmung, Länge, nächster Punkt und Linienzug. Grundlage für Schnittpunkte
//! (`intersect.rs`), Profile, Stutzen, Dehnen und Brechen.
//!
//! Parameter je Art: Linie `t ∈ [0, 1]` von `a` nach `b`; Kreis Winkel `t ∈ [0, 2π)` ab der
//! x-Achse; Bogen Winkel `t ∈ [a0, a0 + sweep]` (gegen den Uhrzeigersinn); Ellipse
//! `t ∈ [0, 2π)` auf `c + a·cos t + b·sin t`; Ellipsenbogen `t ∈ [t0, t0 + sweep]` auf
//! derselben Form; Spline `t ∈ [0, n − 1]` (Stützpunkt `i` bei `t = i`); Freiformkurve der
//! NURBS-Parameter.

use crate::curves::{CONIC_KNOTS, Sampled, conic_weight, nurbs_breaks, nurbs_samples};
use crate::error::SketchError;
use crate::model::{CurveId, CurveKind, PointId, Sketch, plane_basis};
use planora_kernel::nurbs_divisions;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, TAU};
use std::sync::Arc;

/// Abtastschritte je Vollkreis bei der Suche nach dem nächsten Punkt (Ellipsen).
const NEAREST_STEPS_PER_TURN: usize = 256;
/// Abtastschritte je Spline-Segment bei der Suche nach dem nächsten Punkt.
const NEAREST_STEPS_PER_SEGMENT: usize = 64;
/// Abtastschritte je Bézier-Stück einer Freiformkurve bei der Suche nach dem nächsten Punkt. Der
/// Hover fragt das je Bild: So kostet eine Kurve aus 64 Punkten etwa 1000 Auswertungen wie der
/// Spline durch Stützpunkte (16 je Segment), nicht 62000 (Linienzug mit 4096 Schritten je Umlauf).
const NEAREST_SAMPLES_PER_PIECE: usize = 16;
/// So viele der tiefsten lokalen Minima der Abtastung werden nachgeschärft.
const NEAREST_CANDIDATES: usize = 3;
/// Höchstzahl der Schritte (Newton mit Halbieren als Rückfall) beim Nachschärfen eines Minimums.
const NEAREST_REFINE_STEPS: usize = 40;
/// Schritte des Goldenen Schnitts beim Nachschärfen des nächsten Punkts (Intervall schrumpft
/// auf 0,618⁸⁰ ≈ 2e-17 seiner Breite).
const GOLDEN_STEPS: usize = 80;
/// Newton-Schritte nach dem Goldenen Schnitt.
const NEWTON_STEPS: usize = 4;
/// Simpson-Abschnitte je Vollkreis bzw. je Spline-Segment für Längen.
const LENGTH_STEPS_PER_TURN: f64 = 128.0;
const LENGTH_STEPS_PER_SEGMENT: f64 = 32.0;

/// Eine Skizzenkurve als reine Geometrie (siehe Modulbeschreibung für die Parameter).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Geom {
    Line {
        a: DVec2,
        b: DVec2,
    },
    Circle {
        c: DVec2,
        r: f64,
    },
    Arc {
        c: DVec2,
        r: f64,
        a0: f64,
        sweep: f64,
    },
    /// `a` große Halbachse (Vektor), `b = b̂·minor`.
    Ellipse {
        c: DVec2,
        a: DVec2,
        b: DVec2,
    },
    EllipticArc {
        c: DVec2,
        a: DVec2,
        b: DVec2,
        t0: f64,
        sweep: f64,
    },
    /// `n` Stützpunkte (mindestens 2).
    Spline {
        s: Sampled,
        n: usize,
    },
    /// Freiformkurve in Skizzenkoordinaten (`z = 0`).
    Nurbs {
        curve: Arc<NurbsCurve>,
    },
}

impl Geom {
    /// Punkt und Ableitung nach `t`. Außerhalb des Bereichs wird die Kurve fortgesetzt
    /// (Gerade, ganzer Kreis bzw. ganze Ellipse, Spline über sein erstes bzw. letztes Segment,
    /// Freiformkurve über ihr erstes bzw. letztes Polynomstück).
    pub(crate) fn eval(&self, t: f64) -> (DVec2, DVec2) {
        match self {
            Geom::Line { a, b } => (*a + (*b - *a) * t, *b - *a),
            Geom::Circle { c, r } | Geom::Arc { c, r, .. } => {
                let (s, co) = t.sin_cos();
                (*c + DVec2::new(co, s) * *r, DVec2::new(-s, co) * *r)
            }
            Geom::Ellipse { c, a, b } | Geom::EllipticArc { c, a, b, .. } => {
                let (s, co) = t.sin_cos();
                (*c + *a * co + *b * s, *b * co - *a * s)
            }
            Geom::Spline { s, n } => {
                // wie `Sampled::eval`, aber ohne Dual-Zahlen (hier zählt die Geschwindigkeit)
                let Some((u, [y0, y1, m0, m1])) = spline_segment(s, *n, t) else {
                    return s.eval(t);
                };
                let w = 1.0 - u;
                let p =
                    y0 * w + y1 * u + m0 * ((w * w * w - w) / 6.0) + m1 * ((u * u * u - u) / 6.0);
                let d =
                    y1 - y0 - m0 * ((3.0 * w * w - 1.0) / 6.0) + m1 * ((3.0 * u * u - 1.0) / 6.0);
                (p, d)
            }
            Geom::Nurbs { curve } => {
                let d = curve.derivs_unclamped(t, 1);
                (d[0].truncate(), d[1].truncate())
            }
        }
    }

    /// Zweite Ableitung nach `t`.
    pub(crate) fn second(&self, t: f64) -> DVec2 {
        match self {
            Geom::Line { .. } => DVec2::ZERO,
            Geom::Circle { r, .. } | Geom::Arc { r, .. } => {
                let (s, co) = t.sin_cos();
                -DVec2::new(co, s) * *r
            }
            Geom::Ellipse { a, b, .. } | Geom::EllipticArc { a, b, .. } => {
                let (s, co) = t.sin_cos();
                -(*a * co + *b * s)
            }
            Geom::Spline {
                s: Sampled::Hermite { nodes },
                ..
            } => nodes.second_at(t),
            Geom::Spline { s, n } => {
                // linear zwischen den zweiten Ableitungen der Segmentenden
                spline_segment(s, *n, t)
                    .map_or(DVec2::ZERO, |(u, [_, _, m0, m1])| m0 * (1.0 - u) + m1 * u)
            }
            Geom::Nurbs { curve } => curve.derivs_unclamped(t, 2)[2].truncate(),
        }
    }

    /// Parameterbereich `(lo, hi)`; bei periodischen Kurven ist `hi` gleich `lo` + Periode.
    pub(crate) fn domain(&self) -> (f64, f64) {
        match self {
            Geom::Line { .. } => (0.0, 1.0),
            Geom::Circle { .. } | Geom::Ellipse { .. } => (0.0, TAU),
            Geom::Arc { a0, sweep, .. } => (*a0, a0 + sweep),
            Geom::EllipticArc { t0, sweep, .. } => (*t0, t0 + sweep),
            Geom::Spline { n, .. } => (0.0, (n - 1) as f64),
            Geom::Nurbs { curve } => curve.domain(),
        }
    }

    /// Geschlossene Kurve (Kreis, Ellipse) mit Periode 2π.
    pub(crate) fn periodic(&self) -> bool {
        matches!(self, Geom::Circle { .. } | Geom::Ellipse { .. })
    }

    /// Parameter in den Bereich gebracht: periodisch nach `[0, 2π)`, sonst geklemmt.
    pub(crate) fn normalize(&self, t: f64) -> f64 {
        let (lo, hi) = self.domain();
        if self.periodic() {
            let w = t.rem_euclid(TAU);
            // `rem_euclid` kann für winzige negative Werte genau 2π liefern.
            if w >= TAU { 0.0 } else { w }
        } else {
            t.clamp(lo, hi)
        }
    }

    /// Vorzeichenbehaftete Krümmung (positiv bei Linksdrehung); 0, wo die Ableitung verschwindet.
    pub(crate) fn curvature(&self, t: f64) -> f64 {
        let (_, d) = self.eval(t);
        let len = d.length();
        if len.is_nan() || len <= 0.0 {
            return 0.0;
        }
        let k = d.perp_dot(self.second(t)) / (len * len * len);
        if k.is_finite() { k } else { 0.0 }
    }

    /// Länge der ganzen Kurve.
    pub(crate) fn length(&self) -> f64 {
        let (lo, hi) = self.domain();
        self.arc_length(lo, hi)
    }

    /// Bogenlänge zwischen den Parametern `t0` und `t1` (Reihenfolge beliebig, ohne Umlauf).
    pub(crate) fn arc_length(&self, t0: f64, t1: f64) -> f64 {
        let (lo, hi) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
        let span = hi - lo;
        if span.is_nan() || span <= 0.0 {
            return 0.0;
        }
        match self {
            Geom::Line { a, b } => a.distance(*b) * span,
            Geom::Circle { r, .. } | Geom::Arc { r, .. } => r * span,
            Geom::Nurbs { curve } => nurbs_breaks(curve, lo, hi)
                .windows(2)
                .map(|w| self.simpson(w[0], w[1], LENGTH_STEPS_PER_SEGMENT as usize))
                .sum(),
            Geom::Ellipse { .. } | Geom::EllipticArc { .. } | Geom::Spline { .. } => {
                let per_unit = if matches!(self, Geom::Spline { .. }) {
                    LENGTH_STEPS_PER_SEGMENT
                } else {
                    LENGTH_STEPS_PER_TURN / TAU
                };
                // gerade Abschnittszahl
                let k = ((span * per_unit / 2.0).ceil() as usize).clamp(1, 1 << 16) * 2;
                self.simpson(lo, hi, k)
            }
        }
    }

    /// Bogenlänge von `lo` bis `hi` nach Simpson mit `k` Abschnitten (`k` gerade).
    fn simpson(&self, lo: f64, hi: f64, k: usize) -> f64 {
        let h = (hi - lo) / k as f64;
        let speed = |t: f64| self.eval(t).1.length();
        let mut sum = speed(lo) + speed(hi);
        for i in 1..k {
            let w = if i % 2 == 1 { 4.0 } else { 2.0 };
            sum += w * speed(lo + h * i as f64);
        }
        sum * h / 3.0
    }

    /// Parameter des Kurvenpunkts, der `p` am nächsten liegt (im Bereich; bei periodischen
    /// Kurven in `[0, 2π)`).
    pub(crate) fn nearest(&self, p: DVec2) -> f64 {
        let (lo, hi) = self.domain();
        if !p.is_finite() {
            return lo;
        }
        match self {
            Geom::Line { a, b } => {
                let d = *b - *a;
                let len2 = d.length_squared();
                if len2 > 0.0 {
                    ((p - *a).dot(d) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
            Geom::Circle { c, .. } => {
                let v = p - *c;
                if v == DVec2::ZERO {
                    0.0
                } else {
                    self.normalize(v.y.atan2(v.x))
                }
            }
            Geom::Arc { c, a0, sweep, .. } => {
                let v = p - *c;
                if v == DVec2::ZERO {
                    return *a0;
                }
                let rel = (v.y.atan2(v.x) - a0).rem_euclid(TAU);
                if rel <= *sweep {
                    a0 + rel
                } else if self.eval(lo).0.distance_squared(p) <= self.eval(hi).0.distance_squared(p)
                {
                    lo
                } else {
                    hi
                }
            }
            Geom::Nurbs { curve } => {
                let ts = nurbs_samples(curve, lo, hi, NEAREST_SAMPLES_PER_PIECE);
                self.normalize(nearest_by_samples(&ts, p, |t| {
                    let d = curve.derivs_unclamped(t, 2);
                    (d[0].truncate(), d[1].truncate(), d[2].truncate())
                }))
            }
            Geom::Ellipse { .. } | Geom::EllipticArc { .. } | Geom::Spline { .. } => {
                let steps = match self {
                    Geom::Spline { n, .. } => (n - 1) * NEAREST_STEPS_PER_SEGMENT,
                    _ => steps_for(hi - lo, NEAREST_STEPS_PER_TURN),
                };
                let ts: Vec<f64> = (0..=steps)
                    .map(|k| lo + (hi - lo) * k as f64 / steps as f64)
                    .collect();
                let dist = |t: f64| self.eval(t).0.distance_squared(p);
                let k = ts
                    .iter()
                    .enumerate()
                    .min_by(|x, y| dist(*x.1).total_cmp(&dist(*y.1)))
                    .map_or(0, |(k, _)| k);
                let a = ts[k.saturating_sub(1)];
                let b = ts[(k + 1).min(steps)];
                let mut t = golden_min(a, b, dist);
                // Newton auf (C − p)·C' schärft nach (der Goldene Schnitt allein trifft die
                // flache Abstandsfunktion nur auf etwa √ε genau)
                let slope = |t: f64| {
                    let (q, d) = self.eval(t);
                    (q - p).dot(d)
                };
                for _ in 0..NEWTON_STEPS {
                    let (q, d) = self.eval(t);
                    let curv = d.length_squared() + (q - p).dot(self.second(t));
                    let next = t - slope(t) / curv;
                    let better = slope(next).abs() < slope(t).abs();
                    if !(curv > 0.0 && (a..=b).contains(&next) && better) {
                        break;
                    }
                    t = next;
                }
                let best = if dist(t) <= dist(ts[k]) { t } else { ts[k] };
                self.normalize(best)
            }
        }
    }

    /// Parameter des Linienzugs von `t0` nach `t1`: Linie ein Abschnitt; Kreise, Bögen und
    /// Ellipsen `steps_per_turn` Abschnitte je Vollkreis; Splines `steps_per_turn / 4` je
    /// Segment (wie [`Sketch::curve_polyline`] mit 16 je Segment bei 64 je Vollkreis);
    /// Freiformkurven siehe [`nurbs_polyline_params`], immer mit allen Knoten dazwischen.
    pub(crate) fn polyline_params(&self, t0: f64, t1: f64, steps_per_turn: usize) -> Vec<f64> {
        let span = t1 - t0;
        if let Geom::Nurbs { curve } = self
            && span.is_finite()
            && span != 0.0
        {
            return nurbs_polyline_params(curve, t0, t1, steps_per_turn);
        }
        let steps = if !span.is_finite() {
            1
        } else {
            match self {
                Geom::Line { .. } => 1,
                Geom::Spline { .. } => {
                    let per_seg = (steps_per_turn / 4).max(1) as f64;
                    ((span.abs() * per_seg).ceil() as usize).clamp(1, 1 << 16)
                }
                _ => steps_for(span, steps_per_turn),
            }
        };
        (0..=steps)
            .map(|k| {
                if k == steps {
                    t1
                } else {
                    t0 + span * k as f64 / steps as f64
                }
            })
            .collect()
    }

    /// Linienzug von `t0` nach `t1` (Teilung siehe [`Geom::polyline_params`]).
    pub(crate) fn polyline(&self, t0: f64, t1: f64, steps_per_turn: usize) -> Vec<DVec2> {
        self.polyline_params(t0, t1, steps_per_turn)
            .into_iter()
            .map(|t| self.eval(t).0)
            .collect()
    }

    /// Achsenparallele Hülle `(min, max)`, die die ganze Kurve sicher enthält (Bögen exakt,
    /// Ellipsenbögen über ihre ganze Ellipse, Splines über die Bézier-Kontrollpunkte).
    pub(crate) fn bbox(&self) -> (DVec2, DVec2) {
        let fold = |pts: &mut dyn Iterator<Item = DVec2>| {
            pts.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p), hi.max(p))
            })
        };
        match self {
            Geom::Line { a, b } => (a.min(*b), a.max(*b)),
            Geom::Circle { c, r } => (*c - DVec2::splat(*r), *c + DVec2::splat(*r)),
            Geom::Arc { a0, sweep, .. } => {
                // Enden und alle Achsrichtungen im Winkelbereich
                let first = (a0 / (TAU / 4.0)).ceil() as i64;
                let quarters = (0..5)
                    .map(|k| (first + k) as f64 * TAU / 4.0)
                    .filter(|q| *q <= a0 + sweep);
                let ends = [*a0, a0 + sweep];
                fold(&mut ends.into_iter().chain(quarters).map(|t| self.eval(t).0))
            }
            Geom::Ellipse { c, a, b } | Geom::EllipticArc { c, a, b, .. } => {
                let half = DVec2::new(a.x.hypot(b.x), a.y.hypot(b.y));
                (*c - half, *c + half)
            }
            Geom::Nurbs { curve } => {
                let mut pts = curve.control_points().iter().map(|p| p.truncate());
                fold(&mut pts)
            }
            Geom::Spline {
                s: Sampled::Hermite { nodes },
                n,
            } => {
                let mut pts = (0..n - 1).flat_map(|i| nodes.bezier(i));
                fold(&mut pts)
            }
            Geom::Spline { n, .. } => {
                let mut pts = (0..n - 1).flat_map(|i| {
                    let (p0, d0) = self.eval(i as f64);
                    // Ableitung am Segmentende aus demselben Segment (der Spline ist C¹)
                    let (p3, d1) = self.eval((i + 1) as f64);
                    [p0, p0 + d0 / 3.0, p3 - d1 / 3.0, p3]
                });
                fold(&mut pts)
            }
        }
    }
}

/// Segment des Splines bei `t` wie in `curves::spline_eval` (außerhalb erstes bzw. letztes
/// Segment): lokaler Parameter `u` und `[y_i, y_i+1, M_i, M_i+1]`.
fn spline_segment(s: &Sampled, n: usize, t: f64) -> Option<(f64, [DVec2; 4])> {
    let Sampled::Spline { y, m } = s else {
        return None;
    };
    // `NaN.max(0.0)` ist 0; zu große Werte sättigen beim Umwandeln und werden begrenzt.
    let i = (t.floor().max(0.0) as usize).min(n - 2);
    let at = |v: &[Vec<crate::dual::Dual>; 2], k: usize| DVec2::new(v[0][k].v, v[1][k].v);
    Some((
        t - i as f64,
        [at(y, i), at(y, i + 1), at(m, i), at(m, i + 1)],
    ))
}

/// Parameter des Linienzugs einer Freiformkurve von `t0` nach `t1` (`t0 != t1`, Reihenfolge
/// beliebig). Die Zahl der Abschnitte richtet sich nach der Struktur der Kurve:
/// [`nurbs_divisions`], mindestens `steps_per_turn / 4` je Bézier-Stück wie beim Spline. Sie
/// verteilen sich nach Parameterbreite auf die Bézier-Stücke, damit die Knoten, an denen die Kurve
/// abknicken kann, im Linienzug liegen.
fn nurbs_polyline_params(curve: &NurbsCurve, t0: f64, t1: f64, steps_per_turn: usize) -> Vec<f64> {
    let (lo, hi) = (t0.min(t1), t0.max(t1));
    let breaks = nurbs_breaks(curve, lo, hi);
    let pieces = breaks.len() - 1;
    let total = nurbs_divisions(curve, lo, hi, TAU / steps_per_turn.max(1) as f64)
        .max(pieces * (steps_per_turn / 4).max(1))
        .clamp(1, 1 << 16);
    let mut out = vec![lo];
    for w in breaks.windows(2) {
        let share = (w[1] - w[0]) / (hi - lo);
        let steps = ((share * total as f64).ceil() as usize).max(1);
        for k in 1..steps {
            out.push(w[0] + (w[1] - w[0]) * k as f64 / steps as f64);
        }
        out.push(w[1]);
    }
    if t0 > t1 {
        out.reverse();
    }
    out
}

/// Abschnitte für den Parameterbereich `span` bei `per_turn` Abschnitten je 2π (mindestens 1).
fn steps_for(span: f64, per_turn: usize) -> usize {
    ((span.abs() / TAU * per_turn as f64).ceil() as usize).clamp(1, 1 << 16)
}

/// Parameter des nächsten Punkts einer Kurve, die `jet` als Punkt, erste und zweite Ableitung
/// liefert: Die Abtastung `ts` findet die lokalen Minima des Abstands, die [`NEAREST_CANDIDATES`]
/// tiefsten werden auf `(C − p)·C' = 0` nachgeschärft (Newton, mit Halbieren als Rückfall).
fn nearest_by_samples(ts: &[f64], p: DVec2, jet: impl Fn(f64) -> (DVec2, DVec2, DVec2)) -> f64 {
    let dist: Vec<f64> = ts.iter().map(|&t| jet(t).0.distance_squared(p)).collect();
    let last = ts.len() - 1;
    let mut minima: Vec<usize> = (0..=last)
        .filter(|&k| (k == 0 || dist[k] <= dist[k - 1]) && (k == last || dist[k] <= dist[k + 1]))
        .collect();
    minima.sort_by(|&x, &y| dist[x].total_cmp(&dist[y]));
    minima.truncate(NEAREST_CANDIDATES);
    let (mut best, mut best_d) = (ts[0], dist[0]);
    let mut consider = |t: f64, d: f64| {
        if d < best_d {
            (best, best_d) = (t, d);
        }
    };
    for &k in &minima {
        consider(ts[k], dist[k]);
        let sides = [
            (k.checked_sub(1), Some(k)),
            (Some(k), (k < last).then_some(k + 1)),
        ];
        for (a, b) in sides {
            let (Some(a), Some(b)) = (a, b) else { continue };
            if let Some(t) = slope_root(ts[a], ts[b], p, &jet) {
                consider(t, jet(t).0.distance_squared(p));
            }
        }
    }
    best
}

/// Nullstelle von `(C(t) − p)·C'(t)` in `[a, b]`, wenn sie dort von − nach + wechselt.
fn slope_root(
    mut a: f64,
    mut b: f64,
    p: DVec2,
    jet: &impl Fn(f64) -> (DVec2, DVec2, DVec2),
) -> Option<f64> {
    let slope = |t: f64| {
        let (q, d, _) = jet(t);
        (q - p).dot(d)
    };
    if !(slope(a) <= 0.0 && slope(b) >= 0.0) {
        return None;
    }
    let mut t = 0.5 * (a + b);
    for _ in 0..NEAREST_REFINE_STEPS {
        let (q, d, s) = jet(t);
        let f = (q - p).dot(d);
        if f == 0.0 {
            break;
        }
        if f < 0.0 {
            a = t;
        } else {
            b = t;
        }
        let next = t - f / (d.length_squared() + (q - p).dot(s));
        let next = if next > a && next < b {
            next
        } else {
            0.5 * (a + b)
        };
        let done = (next - t).abs() <= 1e-15 * (1.0 + t.abs());
        t = next;
        if done {
            break;
        }
    }
    t.is_finite().then_some(t)
}

/// Kleinste Stelle von `f` in `[a, b]` per Goldenem Schnitt (lokales Minimum).
fn golden_min(mut a: f64, mut b: f64, f: impl Fn(f64) -> f64) -> f64 {
    const R: f64 = 0.618_033_988_749_894_8;
    let mut x1 = b - R * (b - a);
    let mut x2 = a + R * (b - a);
    let (mut f1, mut f2) = (f(x1), f(x2));
    for _ in 0..GOLDEN_STEPS {
        if f1 <= f2 {
            b = x2;
            x2 = x1;
            f2 = f1;
            x1 = b - R * (b - a);
            f1 = f(x1);
        } else {
            a = x1;
            x1 = x2;
            f1 = f2;
            x2 = a + R * (b - a);
            f2 = f(x2);
        }
    }
    0.5 * (a + b)
}

/// Kreis oder Bogen im Raum: Mitte, Radius, Ebenenbasis `(u, v)` und die Winkel von Start und
/// Ende in dieser Basis (beim Kreis `(0, 0)`).
type Round3 = (DVec3, f64, (DVec3, DVec3), (f64, f64));

impl Sketch {
    /// Geometrie einer lebenden Kurve; `None` für unbekannte Kurven sowie Kreise und Bögen
    /// ohne Radius und Ellipsen ohne Halbachsen. Bögen und Ellipsenbögen, deren Ende in
    /// Richtung des Starts liegt, laufen einmal ganz herum (wie [`Sketch::curve_polyline`]).
    pub(crate) fn geom(&self, c: CurveId) -> Option<Geom> {
        let angular = self.tolerance().angular;
        let sweep_of = |t0: f64, t1: f64| {
            let s = (t1 - t0).rem_euclid(TAU);
            if s <= angular || s >= TAU { TAU } else { s }
        };
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let g = match &self.curve(c)?.kind {
            CurveKind::Line { a, b } => Geom::Line {
                a: self.pos(*a),
                b: self.pos(*b),
            },
            CurveKind::Circle { center, radius } => {
                let r = self.vars[*radius];
                if !positive(r) {
                    return None;
                }
                Geom::Circle {
                    c: self.pos(*center),
                    r,
                }
            }
            CurveKind::Arc { center, start, end } => {
                let (m, s, e) = (self.pos(*center), self.pos(*start), self.pos(*end));
                let r = s.distance(m);
                if !positive(r) {
                    return None;
                }
                let a0 = (s - m).y.atan2((s - m).x);
                let a1 = (e - m).y.atan2((e - m).x);
                Geom::Arc {
                    c: m,
                    r,
                    a0,
                    sweep: sweep_of(a0, a1),
                }
            }
            CurveKind::Ellipse { .. } | CurveKind::EllipticArc { .. } => {
                let (m, a, minor) = self.ellipse_axes(c)?;
                let len = a.length();
                if !(positive(len) && positive(minor)) {
                    return None;
                }
                let b = a.perp() / len * minor;
                if let CurveKind::EllipticArc { start, end, .. } = self.curves[c].kind {
                    let t0 = self.ellipse_param_of(c, self.pos(start))?;
                    let t1 = self.ellipse_param_of(c, self.pos(end))?;
                    Geom::EllipticArc {
                        c: m,
                        a,
                        b,
                        t0,
                        sweep: sweep_of(t0, t1),
                    }
                } else {
                    Geom::Ellipse { c: m, a, b }
                }
            }
            CurveKind::Spline { points, handles } => Geom::Spline {
                s: self.spline_sampled(points, handles),
                n: points.len(),
            },
            CurveKind::ControlSpline { .. }
            | CurveKind::Conic { .. }
            | CurveKind::FixedSpline { .. } => Geom::Nurbs {
                curve: self.nurbs_of(c)?,
            },
        };
        Some(g)
    }

    /// Punkt der lebenden Kurve `c` beim Parameter `t` (Parameter je Art: Linie `[0, 1]`,
    /// Kreis und Bogen Winkel ab der x-Achse, Ellipse und Ellipsenbogen der Parameter von
    /// [`Sketch::ellipse_point`], Spline `[0, n − 1]`, Freiformkurve der NURBS-Parameter).
    /// Außerhalb von [`Sketch::curve_domain`] wird die Kurve fortgesetzt. `None` für unbekannte oder entartete Kurven und nicht
    /// endliches `t`.
    pub fn curve_eval(&self, c: CurveId, t: f64) -> Option<DVec2> {
        if !t.is_finite() {
            return None;
        }
        let p = self.geom(c)?.eval(t).0;
        p.is_finite().then_some(p)
    }

    /// Parameterbereich `(lo, hi)` der lebenden Kurve `c` (siehe [`Sketch::curve_eval`]); bei
    /// Kreis und Ellipse `(0, 2π)`.
    pub fn curve_domain(&self, c: CurveId) -> Option<(f64, f64)> {
        Some(self.geom(c)?.domain())
    }

    /// Punkt der lebenden Kurve `c` im Raum der Skizze beim Parameter `t`, zum Abtasten aller
    /// Arten (Skizzen 10). Eine Kurve, die keine 3D-Kurve ist ([`Sketch::is_3d_curve`]), liefert
    /// genau [`Sketch::curve_eval`] mit z = 0. Bei 3D-Kurven gilt der Bereich von
    /// [`Sketch::curve_domain3`]: Kreis und Bogen sowie Ellipse und Ellipsenbogen laufen gegen
    /// den Uhrzeigersinn um ihre Normale, Kreis und Bogen ab der ersten Achse von
    /// [`plane_basis`](crate::model::plane_basis), Ellipsen ab der großen Halbachse; Linie,
    /// Splines und Freiformkurven haben dieselben Parameter wie in 2D. `None` für unbekannte oder
    /// entartete Kurven und nicht endliches `t`.
    ///
    /// Grenze: Bei einem Spline mit Griffen folgt z dem natürlichen Spline durch die z-Werte der
    /// Stützpunkte; Griffe sind an 3D-Geometrie nicht vorgesehen.
    pub fn curve_point3(&self, c: CurveId, t: f64) -> Option<DVec3> {
        if !t.is_finite() {
            return None;
        }
        if !self.is_3d_curve(c) {
            return self.curve_eval(c, t).map(|p| p.extend(0.0));
        }
        let p = match &self.curves[c].kind {
            CurveKind::Line { a, b } => {
                let (a, b) = (self.pos3(*a), self.pos3(*b));
                a + (b - a) * t
            }
            CurveKind::Circle { .. } | CurveKind::Arc { .. } => {
                let (m, r, (u, v), _) = self.round3(c)?;
                let (s, co) = t.sin_cos();
                m + (u * co + v * s) * r
            }
            CurveKind::Ellipse { .. } | CurveKind::EllipticArc { .. } => {
                let (m, a, b) = self.ellipse3(c)?;
                let (s, co) = t.sin_cos();
                m + a * co + b * s
            }
            CurveKind::Spline { points, handles } => {
                let xy = self.spline_sampled(points, handles).eval(t).0;
                // z als eigener natürlicher Spline (je Koordinate unabhängig), außerhalb
                // fortgesetzt wie in 2D.
                let z: Vec<DVec2> = points
                    .iter()
                    .map(|&p| DVec2::new(self.pos3(p).z, 0.0))
                    .collect();
                xy.extend(Sampled::spline(&z).eval(t).0.x)
            }
            CurveKind::ControlSpline { .. }
            | CurveKind::Conic { .. }
            | CurveKind::FixedSpline { .. } => self.nurbs3_of(c)?.derivs_unclamped(t, 1)[0],
        };
        p.is_finite().then_some(p)
    }

    /// Ort, erste und zweite Ableitung nach dem Parameter einer 3D-Kurve (Parameter und Bereich
    /// wie [`Sketch::curve_point3`]), für den Krümmungskamm. Kreis, Bogen, Ellipse und Freiform
    /// rechnen genau; ein Spline durch Stützpunkte mit zentralen Differenzen. Eine Kurve, die
    /// keine 3D-Kurve ist, rechnet wie in 2D mit z = 0.
    pub(crate) fn curve_jet3(&self, c: CurveId, t: f64) -> Option<(DVec3, DVec3, DVec3)> {
        if !t.is_finite() {
            return None;
        }
        if !self.is_3d_curve(c) {
            let g = self.geom(c)?;
            let (p, d) = g.eval(t);
            return Some((p.extend(0.0), d.extend(0.0), g.second(t).extend(0.0)));
        }
        let (s, co) = t.sin_cos();
        let jet = match &self.curves[c].kind {
            CurveKind::Line { a, b } => {
                let (a, b) = (self.pos3(*a), self.pos3(*b));
                (a + (b - a) * t, b - a, DVec3::ZERO)
            }
            CurveKind::Circle { .. } | CurveKind::Arc { .. } => {
                let (m, r, (u, v), _) = self.round3(c)?;
                let (e, f) = (u * co + v * s, v * co - u * s);
                (m + e * r, f * r, -e * r)
            }
            CurveKind::Ellipse { .. } | CurveKind::EllipticArc { .. } => {
                let (m, a, b) = self.ellipse3(c)?;
                let (e, f) = (a * co + b * s, b * co - a * s);
                (m + e, f, -e)
            }
            CurveKind::ControlSpline { .. }
            | CurveKind::Conic { .. }
            | CurveKind::FixedSpline { .. } => {
                let d = self.nurbs3_of(c)?.derivs_unclamped(t, 2);
                (d[0], d[1], d[2])
            }
            CurveKind::Spline { .. } => {
                let (lo, hi) = self.curve_domain3(c)?;
                let h = ((hi - lo).abs() * 1e-3).max(1e-9);
                let (p, a, b) = (
                    self.curve_point3(c, t)?,
                    self.curve_point3(c, t - h)?,
                    self.curve_point3(c, t + h)?,
                );
                (p, (b - a) / (2.0 * h), (a - 2.0 * p + b) / (h * h))
            }
        };
        (jet.0.is_finite() && jet.1.is_finite() && jet.2.is_finite()).then_some(jet)
    }

    /// Parameterbereich `(lo, hi)` der lebenden Kurve `c` für [`Sketch::curve_point3`]; bei einer
    /// Kurve, die keine 3D-Kurve ist, genau [`Sketch::curve_domain`].
    pub fn curve_domain3(&self, c: CurveId) -> Option<(f64, f64)> {
        if !self.is_3d_curve(c) {
            return self.curve_domain(c);
        }
        let angular = self.tolerance().angular;
        let sweep_of = |t0: f64, t1: f64| {
            let s = (t1 - t0).rem_euclid(TAU);
            if s <= angular || s >= TAU { TAU } else { s }
        };
        Some(match &self.curves[c].kind {
            CurveKind::Line { .. } => (0.0, 1.0),
            CurveKind::Circle { .. } | CurveKind::Ellipse { .. } => {
                // Entartete Kurven haben keinen Bereich, wie in 2D.
                if matches!(self.curves[c].kind, CurveKind::Circle { .. }) {
                    self.round3(c)?;
                } else {
                    self.ellipse3(c)?;
                }
                (0.0, TAU)
            }
            CurveKind::Arc { .. } => {
                let (_, _, _, (a0, a1)) = self.round3(c)?;
                (a0, a0 + sweep_of(a0, a1))
            }
            CurveKind::EllipticArc { start, end, .. } => {
                let t0 = self.ellipse_param3(c, self.pos3(*start))?;
                let t1 = self.ellipse_param3(c, self.pos3(*end))?;
                (t0, t0 + sweep_of(t0, t1))
            }
            CurveKind::Spline { points, .. } => (0.0, (points.len() - 1) as f64),
            CurveKind::ControlSpline { .. }
            | CurveKind::Conic { .. }
            | CurveKind::FixedSpline { .. } => self.nurbs3_of(c)?.domain(),
        })
    }

    /// Mitte, Radius, Ebenenbasis `(u, v)` und bei einem Bogen die Winkel von Start und Ende in
    /// dieser Basis (beim Kreis `(0, 0)`) eines (lebenden) Kreises oder Bogens im Raum. Der
    /// Radius des Bogens ist `|start − center|` im Raum. `None` bei Radius ≤ 0 oder NaN.
    fn round3(&self, c: CurveId) -> Option<Round3> {
        let basis = plane_basis(self.curve_normal(c));
        let (u, v) = basis;
        let angle = |d: DVec3| d.dot(v).atan2(d.dot(u));
        let (m, r, ends) = match self.curves[c].kind {
            CurveKind::Circle { center, radius } => {
                (self.pos3(center), self.vars[radius], (0.0, 0.0))
            }
            CurveKind::Arc { center, start, end } => {
                let m = self.pos3(center);
                let (s, e) = (self.pos3(start) - m, self.pos3(end) - m);
                (m, s.length(), (angle(s), angle(e)))
            }
            _ => return None,
        };
        (r.is_finite() && r > 0.0).then_some((m, r, basis, ends))
    }

    /// Mitte, große Halbachse `a` und `b = (n × â)·minor` einer (lebenden) Ellipse oder eines
    /// Ellipsenbogens im Raum; `None` bei entarteten Halbachsen.
    fn ellipse3(&self, c: CurveId) -> Option<(DVec3, DVec3, DVec3)> {
        let (CurveKind::Ellipse {
            center,
            ax,
            ay,
            az,
            minor,
        }
        | CurveKind::EllipticArc {
            center,
            ax,
            ay,
            az,
            minor,
            ..
        }) = self.curves[c].kind
        else {
            return None;
        };
        let a = DVec3::new(
            self.vars[ax],
            self.vars[ay],
            az.map_or(0.0, |i| self.vars[i]),
        );
        let (len, minor) = (a.length(), self.vars[minor]);
        if !(len.is_finite() && len > 0.0 && minor.is_finite() && minor > 0.0) {
            return None;
        }
        let b = self.curve_normal(c).cross(a) / len * minor;
        Some((self.pos3(center), a, b))
    }

    /// Parameter des Punktes `p` auf der (lebenden) Ellipse oder dem Ellipsenbogen `c` im Raum,
    /// wie [`Sketch::ellipse_param_of`] in der Ebene der Kurve.
    fn ellipse_param3(&self, c: CurveId, p: DVec3) -> Option<f64> {
        let (m, a, b) = self.ellipse3(c)?;
        let d = p - m;
        let (x, y) = (d.dot(a) / a.length_squared(), d.dot(b) / b.length_squared());
        (x != 0.0 || y != 0.0).then(|| y.atan2(x))
    }

    /// Die lebende Kurve `c` als Kernel-Kurve in Weltkoordinaten mit ihrem Bereich `(t0, t1)`,
    /// als Quelle für Projizieren, Schneiden und Einbeziehen in andere Skizzen (Skizzen 10,
    /// Spec 3 und 5). Linie: `t` ist die Länge ab `a`; Kreis und Bogen, Ellipse und
    /// Ellipsenbogen gegen den Uhrzeigersinn um ihre Normale (Kreis ab der ersten Achse von
    /// [`plane_basis`], Ellipse ab der großen Halbachse); Spline durch Stützpunkte als
    /// natürlicher kubischer NURBS mit `t = 0 … n − 1` (mit Griffen nur in der Ebene, sonst
    /// `None`); Freiformkurven mit ihrem NURBS-Bereich. `None` für unbekannte oder entartete
    /// Kurven.
    pub fn curve_world(&self, c: CurveId) -> Option<(planora_kernel::Curve, f64, f64)> {
        self.curve_in(c, self.frame())
    }

    /// Lage des Punkts `p` in Weltkoordinaten, bei einem 3D-Punkt mit seiner Höhe.
    pub fn point_world(&self, p: PointId) -> Result<DVec3, SketchError> {
        let l = self.point_xyz(p)?;
        Ok(self.frame().point(l.x, l.y, l.z))
    }

    /// Normale der Ebene, in der die Kurve `c` liegt ([`Self::curve_normal`]), in Weltkoordinaten.
    pub fn curve_normal_world(&self, c: CurveId) -> DVec3 {
        let (f, n) = (self.frame(), self.curve_normal(c));
        if n == DVec3::Z {
            return f.z;
        }
        f.x * n.x + f.y * n.y + f.z * n.z
    }

    /// Wie [`Self::curve_world`], mit `f` als Lage der Skizze.
    pub(crate) fn curve_in(
        &self,
        c: CurveId,
        f: &planora_math::Frame,
    ) -> Option<(planora_kernel::Curve, f64, f64)> {
        use planora_kernel::Curve;
        use planora_math::Frame;
        let tol = *self.tolerance();
        let sweep_of = |t0: f64, t1: f64| {
            let s = (t1 - t0).rem_euclid(TAU);
            if s <= tol.angular || s >= TAU { TAU } else { s }
        };
        let (local, t0, t1) = match &self.curve(c)?.kind {
            CurveKind::Line { a, b } => {
                let (p0, p1) = (self.pos3(*a), self.pos3(*b));
                let len = p0.distance(p1);
                if !(len.is_finite() && len > tol.linear) {
                    return None;
                }
                (
                    Curve::Line {
                        origin: p0,
                        dir: (p1 - p0) / len,
                    },
                    0.0,
                    len,
                )
            }
            CurveKind::Circle { .. } | CurveKind::Arc { .. } => {
                let (m, r, (u, v), (a0, a1)) = self.round3(c)?;
                let frame = Frame {
                    origin: m,
                    x: u,
                    y: v,
                    z: u.cross(v),
                };
                let (t0, t1) = if matches!(self.curves[c].kind, CurveKind::Circle { .. }) {
                    (0.0, TAU)
                } else {
                    (a0, a0 + sweep_of(a0, a1))
                };
                (Curve::Circle { frame, radius: r }, t0, t1)
            }
            CurveKind::Ellipse { .. } | CurveKind::EllipticArc { .. } => {
                let (m, a, b) = self.ellipse3(c)?;
                let (major, minor) = (a.length(), b.length());
                let (x, y) = (a / major, b / minor);
                let frame = Frame {
                    origin: m,
                    x,
                    y,
                    z: x.cross(y),
                };
                let (t0, t1) = match self.curves[c].kind {
                    CurveKind::EllipticArc { start, end, .. } => {
                        let t0 = self.ellipse_param3(c, self.pos3(start))?;
                        let t1 = self.ellipse_param3(c, self.pos3(end))?;
                        (t0, t0 + sweep_of(t0, t1))
                    }
                    _ => (0.0, TAU),
                };
                (
                    Curve::Ellipse {
                        frame,
                        major,
                        minor,
                    },
                    t0,
                    t1,
                )
            }
            CurveKind::Spline { points, handles } => {
                let curve = if handles.is_empty() {
                    let pts: Vec<DVec3> = points.iter().map(|&p| self.pos3(p)).collect();
                    let params: Vec<f64> = (0..pts.len()).map(|i| i as f64).collect();
                    NurbsCurve::natural_cubic(&pts, &params).ok()?
                } else if points.iter().all(|&p| self.points[p].z.is_none()) {
                    self.handled_spline_nurbs(c).ok()?
                } else {
                    return None;
                };
                let (lo, hi) = curve.domain();
                (Curve::Nurbs(Arc::new(curve)), lo, hi)
            }
            CurveKind::ControlSpline { .. }
            | CurveKind::Conic { .. }
            | CurveKind::FixedSpline { .. } => {
                let curve = self.nurbs3_of(c)?;
                let (lo, hi) = curve.domain();
                (Curve::Nurbs(curve), lo, hi)
            }
        };
        let dir = |v: DVec3| f.x * v.x + f.y * v.y + f.z * v.z;
        let at = |p: DVec3| f.point(p.x, p.y, p.z);
        let world = match local {
            Curve::Line { origin, dir: d } => Curve::Line {
                origin: at(origin),
                dir: dir(d),
            },
            Curve::Circle { frame, radius } => Curve::Circle {
                frame: Frame {
                    origin: at(frame.origin),
                    x: dir(frame.x),
                    y: dir(frame.y),
                    z: dir(frame.z),
                },
                radius,
            },
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => Curve::Ellipse {
                frame: Frame {
                    origin: at(frame.origin),
                    x: dir(frame.x),
                    y: dir(frame.y),
                    z: dir(frame.z),
                },
                major,
                minor,
            },
            Curve::Nurbs(n) => Curve::Nurbs(Arc::new(n.transformed(at).ok()?)),
        };
        (t0.is_finite() && t1.is_finite()).then_some((world, t0, t1))
    }

    /// Die Freiformkurve `c` (Spline mit Kontrollpunkten, Kegelschnitt, projizierte Kurve) im
    /// Raum der Skizze, mit den z-Werten ihrer Punkte.
    fn nurbs3_of(&self, c: CurveId) -> Option<Arc<NurbsCurve>> {
        match &self.curves[c].kind {
            CurveKind::ControlSpline {
                points,
                degree,
                knots,
            } => {
                let control: Vec<DVec3> = points.iter().map(|&p| self.pos3(p)).collect();
                let weights = vec![1.0; control.len()];
                NurbsCurve::new(usize::from(*degree), knots.clone(), control, weights)
                    .ok()
                    .map(Arc::new)
            }
            CurveKind::Conic {
                start,
                end,
                apex,
                rho,
            } => NurbsCurve::new(
                2,
                CONIC_KNOTS.to_vec(),
                vec![self.pos3(*start), self.pos3(*apex), self.pos3(*end)],
                vec![1.0, conic_weight(*rho), 1.0],
            )
            .ok()
            .map(Arc::new),
            CurveKind::FixedSpline { curve, .. } => Some(curve.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::PI;

    fn ellipse() -> Geom {
        let a = DVec2::new(10.0, 0.0);
        Geom::Ellipse {
            c: DVec2::ZERO,
            a,
            b: DVec2::new(0.0, 5.0),
        }
    }

    #[test]
    fn nearest_on_a_long_control_spline_costs_about_as_much_as_a_fit_spline() {
        // 64 Punkte, Grad 3: 61 Bézier-Stücke. Der Spline durch Stützpunkte braucht für den
        // nächsten Punkt 63 · 16 + 1 = 1009 Auswertungen (Skizzen 7, Task 3).
        let control: Vec<_> = (0..64)
            .map(|i| planora_math::DVec3::new(i as f64, 6.0 * (i as f64 * 0.7).sin(), 0.0))
            .collect();
        let curve = NurbsCurve::new(
            3,
            planora_math::nurbs::uniform_clamped_knots(3, 64),
            control,
            vec![1.0; 64],
        )
        .unwrap();
        let (lo, hi) = curve.domain();
        let ts = nurbs_samples(&curve, lo, hi, NEAREST_SAMPLES_PER_PIECE);
        assert_eq!(ts.len(), 977);
        let count = std::cell::Cell::new(0_usize);
        let mut most = 0;
        for k in 0..200 {
            let at = DVec2::new(k as f64 * 0.32, 8.0 * (k as f64 * 1.3).sin());
            count.set(0);
            let t = nearest_by_samples(&ts, at, |t| {
                count.set(count.get() + 1);
                let d = curve.derivs_unclamped(t, 2);
                (d[0].truncate(), d[1].truncate(), d[2].truncate())
            });
            assert!((lo..=hi).contains(&t));
            most = most.max(count.get());
        }
        assert!(most <= 1200, "{most} Auswertungen");
    }

    #[test]
    fn nearest_finds_the_foot_on_every_kind() {
        let line = Geom::Line {
            a: DVec2::ZERO,
            b: DVec2::new(10.0, 0.0),
        };
        assert_eq!(line.nearest(DVec2::new(3.0, 7.0)), 0.3);
        assert_eq!(line.nearest(DVec2::new(-3.0, 7.0)), 0.0);
        let arc = Geom::Arc {
            c: DVec2::ZERO,
            r: 5.0,
            a0: 0.0,
            sweep: PI / 2.0,
        };
        assert!((arc.nearest(DVec2::new(1.0, 1.0)) - PI / 4.0).abs() < 1e-12);
        assert_eq!(arc.nearest(DVec2::new(1.0, -0.1)), 0.0);
        let e = ellipse();
        let t = e.nearest(DVec2::new(6.0, 4.5));
        let q = e.eval(t).0;
        // Abstandsvektor steht senkrecht auf der Tangente
        assert!(
            (q - DVec2::new(6.0, 4.5)).dot(e.eval(t).1).abs() < 1e-9,
            "{q}"
        );
        let s = Geom::Spline {
            s: Sampled::spline(&[DVec2::ZERO, DVec2::new(5.0, 5.0), DVec2::new(10.0, 0.0)]),
            n: 3,
        };
        assert!((s.nearest(DVec2::new(5.0, 8.0)) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn spline_evaluation_matches_the_sampled_spline() {
        let pts = [
            DVec2::ZERO,
            DVec2::new(3.0, 4.0),
            DVec2::new(7.0, -1.0),
            DVec2::new(9.0, 2.0),
        ];
        let g = Geom::Spline {
            s: Sampled::spline(&pts),
            n: 4,
        };
        let s = Sampled::spline(&pts);
        for t in [-0.5, 0.0, 0.3, 1.0, 1.7, 2.5, 3.0, 3.4] {
            let ((p, d), (q, e)) = (g.eval(t), s.eval(t));
            assert!(p.distance(q) < 1e-12 && d.distance(e) < 1e-12, "{t}");
            // zweite Ableitung gegen Differenzenquotient
            let h = 1e-6;
            let fd = (g.eval(t + h).1 - g.eval(t - h).1) / (2.0 * h);
            if (t - t.round()).abs() > 1e-3 {
                assert!(g.second(t).distance(fd) < 1e-5, "{t}");
            }
        }
    }

    #[test]
    fn length_and_curvature_match_closed_forms() {
        let circle = Geom::Circle {
            c: DVec2::ZERO,
            r: 2.0,
        };
        assert!((circle.length() - 4.0 * PI).abs() < 1e-12);
        assert!((circle.curvature(1.0) - 0.5).abs() < 1e-12);
        let e = ellipse();
        // Ramanujan: π·(3(a+b) − √((3a+b)(a+3b)))
        let ram = PI * (45.0 - (35.0f64 * 25.0).sqrt());
        assert!((e.length() - ram).abs() < 1e-3, "{}", e.length());
        assert!((e.curvature(0.0) - 10.0 / 25.0).abs() < 1e-12);
        let s = Geom::Spline {
            s: Sampled::spline(&[DVec2::ZERO, DVec2::new(5.0, 0.0), DVec2::new(10.0, 0.0)]),
            n: 3,
        };
        assert!((s.length() - 10.0).abs() < 1e-9);
        assert_eq!(s.curvature(0.7), 0.0);
    }

    #[test]
    fn polylines_and_boxes_cover_the_curve() {
        let arc = Geom::Arc {
            c: DVec2::ZERO,
            r: 1.0,
            a0: -0.1,
            sweep: PI,
        };
        let pl = arc.polyline(-0.1, PI - 0.1, 64);
        assert_eq!(pl.len(), 33);
        let (lo, hi) = arc.bbox();
        assert!(
            (hi.y - 1.0).abs() < 1e-12 && (hi.x - 1.0).abs() < 1e-12,
            "{hi}"
        );
        assert!(lo.x < -0.99 && lo.y < -0.09 && lo.y > -0.11, "{lo}");
        let s = Geom::Spline {
            s: Sampled::spline(&[DVec2::ZERO, DVec2::new(5.0, 5.0), DVec2::new(10.0, 0.0)]),
            n: 3,
        };
        let (lo, hi) = s.bbox();
        for p in s.polyline(0.0, 2.0, 256) {
            assert!(
                p.cmpge(lo - 1e-12).all() && p.cmple(hi + 1e-12).all(),
                "{p}"
            );
        }
    }
}
