//! Bereich einer Strangfläche entlang ihrer Richtung, aus den Randkanten selbst statt aus einzelnen
//! Punkten: Der höchste und der tiefste Punkt einer Kante liegen meist zwischen zwei Abtastpunkten.

use planora_kernel::Curve;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec3, PI};

/// Ein Kantenstück von `t0` bis `t1` (auch `t1 < t0`).
#[derive(Clone, Copy)]
pub struct EdgePiece<'a> {
    pub curve: &'a Curve,
    pub t0: f64,
    pub t1: f64,
}

/// Mindestzahl der Abschnitte je Kante bei der Suche nach Extremstellen.
const STEPS: usize = 17;

/// Abschnitte je Knotenabschnitt und Grad einer Freiformkante.
const STEPS_PER_DEGREE: usize = 2;

/// Schritte der Verfeinerung einer Extremstelle; die Klammer schrumpft je Schritt um 0,618.
const REFINE_STEPS: usize = 50;

/// Höhenunterschied benachbarter Abtastpunkte, der noch Rundung ist, bezogen auf die Größe der Zahlen.
const ROUNDING: f64 = 1e-12;

/// Größte Abweichung einer ebenen Grundkurve von ihrer Ebene, bezogen auf ihre Ausdehnung.
const FLAT_EPS: f64 = 1e-9;

/// Kleinster Kosinus zwischen Strangrichtung und Normale der Grundkurve, bis zu dem die Höhe aus
/// der Ebene der Grundkurve folgt; flacher würde ein kleiner Fehler des Punkts zu groß.
const MIN_COS: f64 = 0.1;

type Range = (f64, f64);

fn widen((lo, hi): Range, x: f64) -> Range {
    (lo.min(x), hi.max(x))
}

const EMPTY: Range = (f64::INFINITY, f64::NEG_INFINITY);

impl EdgePiece<'_> {
    /// Parameter, an denen `p · g` auf Kreis oder Ellipse stationär ist; `None` bei
    /// Freiformkurven.
    fn stationary(&self, g: DVec3) -> Option<Vec<f64>> {
        let (a, b) = match self.curve {
            Curve::Line { .. } => return Some(Vec::new()),
            Curve::Circle { frame, radius } => (radius * frame.x.dot(g), radius * frame.y.dot(g)),
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => (major * frame.x.dot(g), minor * frame.y.dot(g)),
            Curve::Nurbs(_) => return None,
        };
        let (lo, hi) = (self.t0.min(self.t1), self.t0.max(self.t1));
        let first = b.atan2(a);
        let k = ((lo - first) / PI).ceil();
        // Höchstens ein Umlauf, also zwei Scheitel; der dritte fällt mit dem ersten zusammen.
        let all = (0..3).map(|i| first + (k + f64::from(i)) * PI);
        Some(all.filter(|t| *t <= hi).collect())
    }

    /// Bereich von `p · g`: bei Gerade, Kreis und Ellipse genau, bei Freiformkurven der des
    /// Kontrollpolygons (nie zu klein).
    fn hull(&self, g: DVec3) -> Range {
        let mut out = EMPTY;
        if let Curve::Nurbs(n) = self.curve {
            for p in n.control_points() {
                out = widen(out, p.dot(g));
            }
        }
        for t in self
            .stationary(g)
            .into_iter()
            .flatten()
            .chain([self.t0, self.t1])
        {
            out = widen(out, self.curve.point(t).dot(g));
        }
        out
    }

    /// Bereich einer beliebigen stetigen Höhe über der Kante: gleichmäßig und je Knotenabschnitt
    /// abtasten, dann jede Extremstelle zwischen ihren Nachbarn einschachteln. Eine geschlossene
    /// Kante läuft über das Ende der Kurve hinaus (`t1` bis eine Periode daneben); dort zählen die
    /// um eine Periode verschobenen Knoten. Ein Abschnitt zwischen zwei Knoten, dessen Höhen sich
    /// nur durch Rundung unterscheiden, ist eben und wird nicht verfeinert.
    fn searched(&self, height: &dyn Fn(DVec3) -> f64) -> Range {
        let mut ts: Vec<f64> = (0..=STEPS)
            .map(|k| self.t0 + (self.t1 - self.t0) * k as f64 / STEPS as f64)
            .collect();
        let (lo, hi) = (self.t0.min(self.t1), self.t0.max(self.t1));
        // Grenzen der Abschnitte und der Grad der Kurve darin.
        let (mut breaks, mut degree) = (Vec::new(), 1);
        if let Curve::Nurbs(n) = self.curve {
            degree = n.degree();
            let parts = STEPS_PER_DEGREE * degree;
            let shifts = match self.curve.period() {
                Some(period) => vec![0.0, -period, period],
                None => vec![0.0],
            };
            for w in n.knots().knots().windows(2).filter(|w| w[1] > w[0]) {
                let start = shifts.iter().map(|shift| w[0] + shift);
                breaks.extend(start.filter(|t| *t > lo && *t < hi));
                let inner = (0..parts).map(|k| w[0] + (w[1] - w[0]) * k as f64 / parts as f64);
                for t in inner {
                    let shifted = shifts.iter().map(|shift| t + shift);
                    ts.extend(shifted.filter(|t| *t > lo && *t < hi));
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup();
        let at = |t: f64| height(self.curve.point(t));
        let mut size = 0.0_f64;
        let mut h = Vec::with_capacity(ts.len());
        for t in &ts {
            let p = self.curve.point(*t);
            let w = height(p);
            size = size.max(p.length()).max(w.abs());
            h.push(w);
        }
        // Ganz eben ist ein Abschnitt erst mit mehr Punkten gleicher Höhe als dem Grad: Eine Welle
        // kann mehrere Nachbarn auf gleicher Höhe treffen.
        breaks.extend([ts[0], ts[ts.len() - 1]]);
        breaks.sort_by(f64::total_cmp);
        breaks.dedup();
        let mut level = vec![true; ts.len()];
        for w in breaks.windows(2) {
            let first = ts.partition_point(|t| *t < w[0]);
            let end = ts.partition_point(|t| *t <= w[1]);
            let (low, high) = h[first..end].iter().copied().fold(EMPTY, widen);
            if end - first <= degree || high - low > ROUNDING * size {
                level[first..end].fill(false);
            }
        }
        let mut out = h.iter().copied().fold(EMPTY, widen);
        let last = ts.len() - 1;
        for sign in [1.0, -1.0] {
            for k in 0..=last {
                if level[k] {
                    continue;
                }
                let (i, j) = (k.saturating_sub(1), (k + 1).min(last));
                if sign * h[k] >= sign * h[i] && sign * h[k] >= sign * h[j] {
                    out = widen(out, peak(&at, sign, ts[i], ts[j]));
                }
            }
        }
        out
    }
}

/// Größter Wert von `sign · f` in `[lo, hi]` (Goldener Schnitt), zurück als Wert von `f`.
fn peak(f: &dyn Fn(f64) -> f64, sign: f64, mut lo: f64, mut hi: f64) -> f64 {
    let ratio = 0.5 * (5f64.sqrt() - 1.0);
    let (mut a, mut b) = (hi - ratio * (hi - lo), lo + ratio * (hi - lo));
    let (mut fa, mut fb) = (sign * f(a), sign * f(b));
    for _ in 0..REFINE_STEPS {
        if fa > fb {
            (hi, b, fb) = (b, a, fa);
            a = hi - ratio * (hi - lo);
            fa = sign * f(a);
        } else {
            (lo, a, fa) = (a, b, fb);
            b = lo + ratio * (hi - lo);
            fb = sign * f(b);
        }
    }
    sign * fa.max(fb)
}

/// Bereich von `p · g` über alle Kanten; nie kleiner als der wahre.
pub(crate) fn hull(edges: &[EdgePiece], g: DVec3) -> Range {
    edges
        .iter()
        .map(|e| e.hull(g))
        .fold(EMPTY, |r, (lo, hi)| widen(widen(r, lo), hi))
}

/// Bereich von `height` über alle Kanten.
pub(crate) fn searched(edges: &[EdgePiece], height: &dyn Fn(DVec3) -> f64) -> Range {
    let parts = edges.iter().map(|e| e.searched(height));
    parts.fold(EMPTY, |r, (lo, hi)| widen(widen(r, lo), hi))
}

/// Ist die Grundkurve eben, ist die Höhe eines Punkts der Strangfläche über ihr linear:
/// `w = (p − o) · g`. Zurück `(o, g)`; `None`, wenn sie nicht eben ist oder `d` zu flach auf ihr
/// liegt.
fn linear_height(curve: &NurbsCurve, d: DVec3) -> Option<(DVec3, DVec3)> {
    let pts = curve.control_points();
    let o = *pts.first()?;
    let farthest = |f: &dyn Fn(DVec3) -> DVec3| {
        let all = pts.iter().map(|p| f(*p - o));
        all.max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
    };
    let along = farthest(&|p| p)?;
    let size = along.length();
    let n = farthest(&|p| along.cross(p))?;
    if n.length() <= FLAT_EPS * size * size {
        return None;
    }
    let n = n.normalize();
    let cos = n.dot(d);
    let flat = pts.iter().all(|p| (*p - o).dot(n).abs() <= FLAT_EPS * size);
    (flat && cos.abs() >= MIN_COS).then(|| (o, n / cos))
}

/// Genauer Bereich der Höhe über einer ebenen Grundkurve.
pub(crate) fn over_plane(curve: &NurbsCurve, d: DVec3, edges: &[EdgePiece]) -> Option<Range> {
    let (o, g) = linear_height(curve, d)?;
    let height = |p: DVec3| (p - o).dot(g);
    let range = edges.iter().fold(EMPTY, |r, e| {
        let (lo, hi) = match e.stationary(g) {
            Some(ts) => ts
                .into_iter()
                .chain([e.t0, e.t1])
                .fold(EMPTY, |r, t| widen(r, height(e.curve.point(t)))),
            None => e.searched(&height),
        };
        widen(widen(r, lo), hi)
    });
    Some(range)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::{Frame, TAU};

    /// Gegen eine dichte Abtastung: nie zu klein, höchstens um den Abtastfehler größer.
    #[test]
    fn the_range_covers_the_whole_edge() {
        let frame = Frame {
            origin: DVec3::new(1.0, 2.0, 3.0),
            x: DVec3::X,
            y: DVec3::new(0.0, 0.6, 0.8),
            z: DVec3::new(0.0, -0.8, 0.6),
        };
        let ellipse = Curve::Ellipse {
            frame,
            major: 5.0,
            minor: 2.0,
        };
        let wave = (0..9)
            .map(|i| DVec3::new(f64::from(i), 0.3, if i % 2 == 0 { -2.0 } else { 2.0 }))
            .collect();
        let knots = [0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 6, 6, 6]
            .map(f64::from)
            .to_vec();
        let spline = NurbsCurve::new(3, knots, wave, vec![1.0; 9]).unwrap();
        let spline = Curve::Nurbs(std::sync::Arc::new(spline));
        for (curve, whole) in [(&ellipse, TAU), (&spline, 6.0)] {
            for i in 0..40 {
                let t0 = whole * f64::from(i) / 40.0;
                let end = if matches!(curve, Curve::Nurbs(_)) {
                    whole - t0
                } else {
                    whole
                };
                for t1 in [t0 + end, t0 + 0.4 * end, t0 + 0.07 * end] {
                    for (t0, t1) in [(t0, t1), (t1, t0)] {
                        let e = EdgePiece { curve, t0, t1 };
                        let h = |p: DVec3| p.z;
                        let n = 4000;
                        let want = (0..=n)
                            .map(|k| h(curve.point(t0 + (t1 - t0) * f64::from(k) / f64::from(n))))
                            .fold(EMPTY, widen);
                        let got = searched(&[e], &h);
                        let safe = hull(&[e], DVec3::Z);
                        assert!((got.0 - want.0).abs() + (got.1 - want.1).abs() < 1e-4);
                        assert!(got.0 <= want.0 + 1e-12 && got.1 >= want.1 - 1e-12);
                        assert!(safe.0 <= got.0 + 1e-12 && safe.1 >= got.1 - 1e-12);
                    }
                }
            }
        }
    }
    /// Eine Kante, deren höchster Punkt zwischen zwei Abtastpunkten liegt, liegt ganz auf der
    /// Fläche; über einer ebenen wie über einer verwundenen Grundkurve.
    #[test]
    fn the_extruded_surface_reaches_every_edge_point() {
        let knots = [0, 0, 0, 0, 1, 2, 2, 2, 2].map(f64::from).to_vec();
        let dir = DVec3::new(0.2, 0.1, 1.0).normalize();
        for twist in [0.0, 0.7] {
            let base: Vec<DVec3> = [(0.0, 0.0), (2.0, 3.0), (5.0, -1.0), (7.0, 2.0), (9.0, 0.0)]
                .iter()
                .enumerate()
                .map(|(i, (x, y))| DVec3::new(*x, *y, twist * f64::from(i as u32 % 2)))
                .collect();
            let line = |points: Vec<DVec3>| {
                NurbsCurve::new(3, knots.clone(), points, vec![1.0; 5]).unwrap()
            };
            let rim = base
                .iter()
                .zip([0.0, 9.0, -4.0, 1.0, 2.0])
                .map(|(p, w)| *p + dir * w)
                .collect();
            let rim = Curve::Nurbs(std::sync::Arc::new(line(rim)));
            let curve = line(base);
            assert_eq!(linear_height(&curve, dir).is_some(), twist == 0.0);
            let edge = EdgePiece {
                curve: &rim,
                t0: 0.0,
                t1: 2.0,
            };
            let Ok(surface) = crate::read::spline::finish_extrusion(&curve, dir, &[edge], 0.0)
            else {
                panic!("keine Fläche");
            };
            for k in 0..=1000 {
                let p = rim.point(f64::from(k) / 500.0);
                let (u, v) = surface.project(p);
                let off = surface.point(u, v).distance(p);
                assert!(off < 1e-9, "{twist} {k}: {off:e}");
            }
        }
    }
    /// Ein Knotenvektor mit `spans` gleichen Abschnitten und fester Klemmung (Grad 3).
    fn clamped(spans: usize) -> Vec<f64> {
        let mut knots = vec![0.0; 3];
        knots.extend((0..=spans).map(|k| k as f64));
        knots.extend([spans as f64; 3]);
        knots
    }

    /// Eine geschlossene Kante, die mitten in der Kurve beginnt, läuft über deren Ende hinaus;
    /// auch dort wird je Knotenabschnitt gesucht.
    #[test]
    fn a_wrapped_edge_is_searched_in_every_span() {
        const SPANS: usize = 60;
        let mut control: Vec<DVec3> = (0..SPANS + 3)
            .map(|i| {
                let (sin, cos) = (TAU * i as f64 / (SPANS + 2) as f64).sin_cos();
                // Ungleiche Zacken: Der höchste Punkt sitzt je nach `i` anderswo.
                let z = 3.0 * (i as f64 * 2.4).sin() + if i % 2 == 0 { 2.0 } else { -2.0 };
                DVec3::new(20.0 * cos, 20.0 * sin, z)
            })
            .collect();
        *control.last_mut().unwrap() = control[0];
        let n = NurbsCurve::new(3, clamped(SPANS), control, vec![1.0; SPANS + 3]).unwrap();
        let curve = Curve::Nurbs(std::sync::Arc::new(n));
        let period = curve.period().unwrap();
        for i in 0..50 {
            let t0 = period * f64::from(i) / 50.0 + 0.013;
            for t1 in [
                t0 + period,
                t0 - period,
                t0 + 0.4 * period,
                t0 - 0.4 * period,
            ] {
                let n = 20_000;
                let want = (0..=n)
                    .map(|k| curve.point(t0 + (t1 - t0) * f64::from(k) / f64::from(n)).z)
                    .fold(EMPTY, widen);
                let edge = EdgePiece {
                    curve: &curve,
                    t0,
                    t1,
                };
                let got = searched(&[edge], &|p| p.z);
                assert!(
                    got.0 <= want.0 + 1e-9 && got.1 >= want.1 - 1e-9,
                    "{t0} {t1}: {got:?} statt {want:?}"
                );
            }
        }
    }

    /// Ränder gleicher Höhe: Rundungsrauschen ist keine Extremstelle und wird nicht verfeinert.
    #[test]
    fn a_level_rim_is_not_refined() {
        const SPANS: usize = 60;
        let dir = DVec3::new(0.2, 0.1, 1.0).normalize();
        for straight in [false, true] {
            let base: Vec<DVec3> = (0..SPANS + 3)
                .map(|i| {
                    let x = i as f64;
                    if straight {
                        DVec3::new(100.0 + x, 0.3 * x, 0.1 * x)
                    } else {
                        DVec3::new(100.0 + x, 5.0 * (0.3 * x).sin(), (0.7 * x).cos())
                    }
                })
                .collect();
            let line = |w: f64| {
                let points = base.iter().map(|p| *p + dir * w).collect();
                NurbsCurve::new(3, clamped(SPANS), points, vec![1.0; SPANS + 3]).unwrap()
            };
            let curve = line(0.0);
            assert!(linear_height(&curve, dir).is_none());
            let rims = [2.0, 9.0].map(|w| Curve::Nurbs(std::sync::Arc::new(line(w))));
            let edges = rims.each_ref().map(|curve| EdgePiece {
                curve,
                t0: 0.0,
                t1: SPANS as f64,
            });
            let Ok(surface) = crate::read::spline::finish_extrusion(&curve, dir, &edges, 0.0)
            else {
                panic!("keine Fläche");
            };
            let count = std::cell::Cell::new(0_usize);
            let height = |p: DVec3| {
                count.set(count.get() + 1);
                2.0 + 7.0 * surface.project(p).1
            };
            let got = searched(&edges, &height);
            assert!((got.0 - 2.0).abs() + (got.1 - 9.0).abs() < 1e-4, "{got:?}");
            // Nur die Abtastung selbst: je Rand 6 je Abschnitt und die gleichmäßigen.
            let samples = 2 * (SPANS * 6 + STEPS + 1);
            assert!(count.get() <= samples, "{straight}: {}", count.get());
        }
    }

    /// Eben vor einem Knoten, dahinter eine Welle, die drei Abtastpunkte in gleicher Höhe trifft:
    /// Nur ein ganz ebener Abschnitt wird nicht verfeinert. In beiden Richtungen.
    #[test]
    fn a_wave_through_level_samples_is_searched() {
        const SPAN: f64 = 8.0;
        // So lang, dass die gleichmäßigen Abtastpunkte die Welle verfehlen.
        const FLAT: f64 = 80.0;
        // s(s−1)(s−2)(s−2.5) mit s = 8u, als Polynom in u.
        let a = [0.0, -40.0, 608.0, -2816.0, 4096.0];
        let binomial =
            |n: usize, k: usize| (0..k).fold(1.0, |r, i| r * (n - i) as f64 / (i + 1) as f64);
        let wave = (1..=4).map(|i| {
            (0..=i)
                .map(|k| binomial(i, k) / binomial(4, k) * a[k])
                .sum::<f64>()
        });
        let heights: Vec<f64> = [0.0; 5].into_iter().chain(wave).collect();
        let points = heights
            .iter()
            .enumerate()
            .map(|(i, z)| DVec3::new(2.0 * i as f64, 0.0, *z))
            .collect();
        let mut knots = vec![-FLAT; 5];
        knots.extend([0.0; 4]);
        knots.extend([SPAN; 5]);
        let n = NurbsCurve::new(4, knots, points, vec![1.0; 9]).unwrap();
        let curve = Curve::Nurbs(std::sync::Arc::new(n));
        let n = 100_000;
        let want = (0..=n)
            .map(|k| curve.point(SPAN * f64::from(k) / f64::from(n)).z)
            .fold(EMPTY, widen);
        assert!((want.0 + 0.81).abs() < 0.01, "{want:?}");
        for (t0, t1) in [(-FLAT, SPAN), (SPAN, -FLAT)] {
            let edge = EdgePiece {
                curve: &curve,
                t0,
                t1,
            };
            let got = searched(&[edge], &|p| p.z);
            assert!(
                got.0 <= want.0 + 1e-9 && got.1 >= want.1 - 1e-9,
                "{t0} {t1}: {got:?} statt {want:?}"
            );
        }
    }
}
