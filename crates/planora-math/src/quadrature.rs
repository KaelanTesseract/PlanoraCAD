//! Die eine Gauß-Legendre-Regel des Projekts: Knoten und Gewichte auf `[-1, 1]` für 1 bis
//! [`MAX_POINTS`] Punkte, je Punktzahl einmal berechnet und danach geteilt.
//!
//! Die Knoten sind aufsteigend sortiert, und [`GaussLegendre::integrate`] summiert in dieser
//! Reihenfolge. Vier und fünf Punkte sind die festen Zahlentabellen, die der Kern seit jeher
//! benutzt (so bleiben Kernergebnisse bitgleich); alle anderen Punktzahlen rechnet das
//! Newton-Verfahren auf dem Legendre-Polynom.

use std::sync::OnceLock;

/// Größte erlaubte Punktzahl.
pub const MAX_POINTS: usize = 64;

/// Fehler beim Anfordern einer Regel. Entwicklerfehler: nie als Nutzertext anzeigen (der Text ist
/// fest englisch und nicht über `tr!` übersetzt).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QuadratureError {
    #[error("invalid Gauss-Legendre point count {0} (allowed 1..=64)")]
    InvalidPoints(usize),
}

/// Knoten und Gewichte auf `[-1, 1]`, Knoten aufsteigend.
#[derive(Clone, Debug, PartialEq)]
pub struct GaussLegendre {
    nodes: Vec<f64>,
    weights: Vec<f64>,
}

/// Vier Punkte (exakt bis Grad 7), aufsteigend.
const NODES_4: [f64; 4] = [
    -0.861_136_311_594_052_6,
    -0.339_981_043_584_856_26,
    0.339_981_043_584_856_26,
    0.861_136_311_594_052_6,
];
const WEIGHTS_4: [f64; 4] = [
    0.347_854_845_137_453_86,
    0.652_145_154_862_546_1,
    0.652_145_154_862_546_1,
    0.347_854_845_137_453_86,
];

/// Fünf Punkte (exakt bis Grad 9), aufsteigend.
const NODES_5: [f64; 5] = [
    -0.906_179_845_938_664,
    -0.538_469_310_105_683_1,
    0.0,
    0.538_469_310_105_683_1,
    0.906_179_845_938_664,
];
const WEIGHTS_5: [f64; 5] = [
    0.236_926_885_056_189_08,
    0.478_628_670_499_366_47,
    0.568_888_888_888_888_9,
    0.478_628_670_499_366_47,
    0.236_926_885_056_189_08,
];

impl GaussLegendre {
    /// Newton-Verfahren auf dem Legendre-Polynom `Pₙ`.
    fn newton(n: usize) -> Self {
        let nf = n as f64;
        let mut nodes = Vec::with_capacity(n);
        let mut weights = Vec::with_capacity(n);
        for i in 0..n {
            let mut t = (std::f64::consts::PI * (i as f64 + 0.75) / (nf + 0.5)).cos();
            let mut dp = 1.0;
            for _ in 0..100 {
                let (mut p0, mut p1) = (1.0, t);
                for k in 2..=n {
                    let kf = k as f64;
                    let p2 = ((2.0 * kf - 1.0) * t * p1 - (kf - 1.0) * p0) / kf;
                    p0 = p1;
                    p1 = p2;
                }
                dp = nf * (t * p1 - p0) / (t * t - 1.0);
                let step = p1 / dp;
                t -= step;
                if step.abs() < 1e-16 {
                    break;
                }
            }
            nodes.push(t);
            weights.push(2.0 / ((1.0 - t * t) * dp * dp));
        }
        // Die Startwerte laufen von +1 nach -1: aufsteigend ordnen.
        nodes.reverse();
        weights.reverse();
        GaussLegendre { nodes, weights }
    }

    fn build(n: usize) -> Self {
        match n {
            4 => GaussLegendre {
                nodes: NODES_4.to_vec(),
                weights: WEIGHTS_4.to_vec(),
            },
            5 => GaussLegendre {
                nodes: NODES_5.to_vec(),
                weights: WEIGHTS_5.to_vec(),
            },
            _ => Self::newton(n),
        }
    }

    /// Zahl der Punkte.
    pub fn points(&self) -> usize {
        self.nodes.len()
    }

    /// Knoten auf `[-1, 1]`, aufsteigend.
    pub fn nodes(&self) -> &[f64] {
        &self.nodes
    }

    /// Gewichte (Summe 2) in der Reihenfolge der Knoten.
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }

    /// `∫ₐᵇ f(x) dx`; summiert wird in aufsteigender Knotenreihenfolge, `b < a` gibt das
    /// Vorzeichen der Richtung.
    pub fn integrate(&self, a: f64, b: f64, mut f: impl FnMut(f64) -> f64) -> f64 {
        let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
        let mut sum = 0.0;
        for (x, w) in self.nodes.iter().zip(&self.weights) {
            sum += w * f(mid + half * x);
        }
        half * sum
    }
}

/// Die Regel mit `n` Punkten (`1..=`[`MAX_POINTS`]), je `n` einmal berechnet.
pub fn gauss_legendre(n: usize) -> Result<&'static GaussLegendre, QuadratureError> {
    static RULES: [OnceLock<GaussLegendre>; MAX_POINTS] = [const { OnceLock::new() }; MAX_POINTS];
    if !(1..=MAX_POINTS).contains(&n) {
        return Err(QuadratureError::InvalidPoints(n));
    }
    Ok(RULES[n - 1].get_or_init(|| GaussLegendre::build(n)))
}
