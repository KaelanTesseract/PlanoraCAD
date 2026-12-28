//! Maße eines Gewindes und sein Umriss quer zur Achse.

use super::ThreadFormError;
use planora_math::nurbs::{KnotVector, NurbsError, solve_dense};
use planora_math::{DVec2, PI, TAU};
use std::f64::consts::FRAC_PI_2;

/// Grad der Flanken und Schraubenkanten in beiden Richtungen.
pub(super) const DEGREE: usize = 5;
/// Stützabschnitte einer Flanke von der Spitze zum Grund.
const ACROSS_SPANS: usize = 3;
/// Kleinstes Maß (mm) für Tiefe, halbe Breite von Spitze und Nutgrund und für die Länge. Weit unter
/// jedem echten Gewinde (das kleinste ist M1) und weit über [`NURBS_EDGE_TOL`](crate::validate::NURBS_EDGE_TOL).
pub(super) const MIN_SIZE: f64 = 0.01;
/// Kleinste Steigung (mm), das ist M1x0,2: Darunter verfehlt die Punktsuche ([`Surface::project`])
/// auf den langen, sehr schmalen Flanken großer Radien den nächsten Punkt, und der Validator lehnt
/// den richtigen Körper ab (Stichprobe: Steigung 0,05 161 von 2160, 0,1 73 von 2448, 0,15 8 von
/// 864, 0,2 0 von 864).
///
/// [`Surface::project`]: crate::geometry::Surface::project
const MIN_PITCH: f64 = 0.2;
/// Größter Radius (mm). Die Abweichung der Schraubenkanten wächst mit dem Radius und erreicht
/// [`NURBS_EDGE_TOL`](crate::validate::NURBS_EDGE_TOL) bei etwa 450 mm.
const MAX_RADIUS: f64 = 400.0;

/// Maße eines Gewindes. Radien; außen ist `crest > root`, innen `crest < root`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadForm {
    /// Radius der Spitze.
    pub crest: f64,
    /// Radius am Grund der Nut.
    pub root: f64,
    /// Flankenradius: Dort sind Zahn und Lücke gleich breit.
    pub flank: f64,
    pub pitch: f64,
    /// Halber Flankenwinkel im Bogenmaß.
    pub half_angle: f64,
    pub right_handed: bool,
}

impl ThreadForm {
    /// Innengewinde: Das Material liegt außerhalb der Wand.
    pub(super) fn is_internal(&self) -> bool {
        self.crest < self.root
    }

    /// Fehler, wenn ein Maß nicht endlich, zu klein oder zu groß ist oder wenn sich die Flanken vor
    /// der Spitze oder vor dem Grund treffen.
    pub fn check(&self) -> Result<(), ThreadFormError> {
        let lengths = [self.crest, self.root, self.flank, self.pitch];
        let positive = lengths.iter().all(|l| l.is_finite() && *l > 0.0);
        // Auch hier zählt NaN als Fehler.
        let angle = self.half_angle > 0.0 && self.half_angle < FRAC_PI_2;
        if !positive || !angle {
            return Err(ThreadFormError::Dimensions);
        }
        let depth = (self.crest - self.root).abs();
        let tip = self.half_width(self.crest) * self.crest;
        let bottom = (PI - self.half_width(self.root)) * self.root;
        let large_enough = [depth, tip, bottom].iter().all(|l| *l > MIN_SIZE);
        let large_enough = large_enough && self.pitch >= MIN_PITCH;
        if large_enough && self.crest.max(self.root) <= MAX_RADIUS {
            Ok(())
        } else {
            Err(ThreadFormError::Dimensions)
        }
    }

    /// Halber Winkel, den das Material beim Radius `r` quer zur Achse einnimmt.
    pub fn half_width(&self, r: f64) -> f64 {
        let narrowing = 2.0 * self.half_angle.tan() * (r - self.flank);
        let narrowing = if self.is_internal() {
            -narrowing
        } else {
            narrowing
        };
        PI * (0.5 * self.pitch - narrowing) / self.pitch
    }
}

/// Umriss des Gewindekörpers quer zur Achse, gegen den Uhrzeigersinn; die Mitte des großen Bogens
/// liegt beim Winkel 0. Beim Innengewinde ist der Körper der Kern, der im Loch steckt.
pub(super) struct Outline {
    /// Großer Bogen von `-ridge` bis `ridge`.
    pub(super) outer: f64,
    pub(super) ridge: f64,
    /// Kleiner Bogen von `foot` bis `2π - foot`.
    pub(super) inner: f64,
    pub(super) foot: f64,
    pub(super) across: KnotVector,
    /// Kontrollpunkte der Flanken: erst vom großen zum kleinen Bogen, dann zurück.
    pub(super) flanks: [Vec<DVec2>; 2],
}

impl Outline {
    /// `form` muss geprüft sein ([`ThreadForm::check`]).
    pub(super) fn new(form: &ThreadForm) -> Result<Self, NurbsError> {
        let (crest, root) = (form.half_width(form.crest), form.half_width(form.root));
        let (outer, ridge, inner, foot) = if form.is_internal() {
            (form.root, PI - root, form.crest, PI - crest)
        } else {
            (form.crest, crest, form.root, root)
        };
        let across = even_knots(ACROSS_SPANS)?;
        // Auf der Flanke wächst der Radius gleichmäßig mit dem Winkel.
        let flank = |from: (f64, f64), to: (f64, f64)| {
            interpolate(&across, |x| {
                let radius = from.0 + (to.0 - from.0) * x;
                DVec2::from_angle(from.1 + (to.1 - from.1) * x) * radius
            })
        };
        let flanks = [
            flank((outer, ridge), (inner, foot))?,
            flank((inner, TAU - foot), (outer, TAU - ridge))?,
        ];
        Ok(Outline {
            outer,
            ridge,
            inner,
            foot,
            across,
            flanks,
        })
    }

    /// Die vier Ecken; Ecke `i` ist das Ende des Umrissstücks `i` (großer Bogen, Flanke, kleiner
    /// Bogen, Flanke).
    pub(super) fn corners(&self) -> [DVec2; 4] {
        let [down, up] = &self.flanks;
        [down[0], down[down.len() - 1], up[0], up[up.len() - 1]]
    }
}

/// Geklemmter Knotenvektor vom Grad [`DEGREE`] über `[0, 1]` mit `spans` gleichen Abschnitten.
pub(super) fn even_knots(spans: usize) -> Result<KnotVector, NurbsError> {
    let mut knots = vec![0.0; DEGREE + 1];
    knots.extend((1..spans).map(|i| i as f64 / spans as f64));
    knots.extend([1.0; DEGREE + 1]);
    KnotVector::new(DEGREE, knots)
}

/// Greville-Stellen. Sie sind zugleich die Kontrollwerte der Funktion `x ↦ x`.
pub(super) fn greville(knots: &KnotVector) -> Vec<f64> {
    let p = knots.degree();
    (0..knots.basis_count())
        .map(|i| knots.knots()[i + 1..=i + p].iter().sum::<f64>() / p as f64)
        .collect()
}

/// Kontrollpunkte der B-Spline-Kurve, die `f` an den Greville-Stellen trifft.
pub(super) fn interpolate(
    knots: &KnotVector,
    f: impl Fn(f64) -> DVec2,
) -> Result<Vec<DVec2>, NurbsError> {
    let n = knots.basis_count();
    let mut matrix = vec![0.0; n * n];
    let mut values = Vec::with_capacity(n);
    for (x, row) in greville(knots).into_iter().zip(matrix.chunks_exact_mut(n)) {
        let span = knots.find_span(x);
        row[span - knots.degree()..=span].copy_from_slice(&knots.basis(span, x));
        values.push(f(x));
    }
    let solve = |part: fn(&DVec2) -> f64| {
        let mut b: Vec<f64> = values.iter().map(part).collect();
        solve_dense(&mut matrix.clone(), &mut b, n).map(|()| b)
    };
    let (x, y) = (solve(|p| p.x)?, solve(|p| p.y)?);
    Ok(x.into_iter().zip(y).map(DVec2::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die frühere eigene Elimination ohne Pivotsuche, zum Vergleich mit [`solve_dense`].
    fn without_pivot(knots: &KnotVector, f: impl Fn(f64) -> DVec2) -> Vec<DVec2> {
        let n = knots.basis_count();
        let mut rows: Vec<(Vec<f64>, DVec2)> = greville(knots)
            .into_iter()
            .map(|x| {
                let span = knots.find_span(x);
                let mut row = vec![0.0; n];
                row[span - knots.degree()..=span].copy_from_slice(&knots.basis(span, x));
                (row, f(x))
            })
            .collect();
        // Die Matrix ist total positiv; die Elimination braucht deshalb keine Pivotsuche.
        for c in 0..n {
            let (done, rest) = rows.split_at_mut(c + 1);
            let (pivot, value) = &done[c];
            for (row, target) in rest {
                let factor = row[c] / pivot[c];
                for (a, b) in row.iter_mut().zip(pivot).skip(c) {
                    *a -= factor * b;
                }
                *target -= *value * factor;
            }
        }
        let mut control = vec![DVec2::ZERO; n];
        for (c, (row, value)) in rows.iter().enumerate().rev() {
            let known: DVec2 = (c + 1..n).map(|j| control[j] * row[j]).sum();
            control[c] = (*value - known) / row[c];
        }
        control
    }

    /// Beide Lösungen stimmen bis auf die letzte Rundung überein: Die Matrix ist total positiv, die
    /// Pivotsuche tauscht nichts.
    #[test]
    fn control_points_equal_the_former_solver() {
        let mut worst = 0.0f64;
        for spans in [1, ACROSS_SPANS, 12] {
            let knots = even_knots(spans).unwrap();
            for turns in [0.01, 0.3, 1.0, 2.0] {
                let f = |x: f64| DVec2::from_angle(turns * TAU * x) * (3.0 + x);
                let new = interpolate(&knots, f).unwrap();
                let old = without_pivot(&knots, f);
                assert_eq!(new.len(), old.len());
                for (a, b) in new.iter().zip(&old) {
                    worst = worst.max(a.distance(*b));
                }
            }
        }
        assert!(worst <= 1e-14, "{worst:e}");
    }
}
