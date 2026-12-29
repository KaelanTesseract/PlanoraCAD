//! Zweiter Versuch für sehr flach gedrückte Körper (T-C13, Restpunkte 5.10).
//!
//! Nach einer Streckung wie (100; 0,02; 1) sind die Enden feiner gekrümmt, als Suche und
//! Einordnung auflösen. Gestreckt, bis er in jeder Richtung gleich groß ist, ist derselbe Körper
//! harmlos. Beide Körper gehen darum gemeinsam in diesen Raum und das Ergebnis zurück. Der Raum ist
//! nur gedehnt, nie gestaucht: Abweichungen schrumpfen auf dem Rückweg.

use super::error::BooleanError;
use crate::geometry::Surface;
use crate::topology::Solid;
use crate::validate::validate_with;
use planora_math::{DMat3, DMat4, DVec3, Tolerance};

/// Ab diesem Verhältnis zwischen größter und kleinster Ausdehnung gilt ein Körper als flach.
const FLAT: f64 = 50.0;
/// Stärker wird nicht gestreckt: Bei 1000 mm bleibt der Rundungsfehler so weit unter 1e-6.
const MOST: f64 = 1e5;
/// Proben je Kante für die Ausdehnung.
const PROBES: usize = 16;

/// Ist dieser Fehler einer, den eine andere Lage im Raum beheben kann?
pub(super) fn may_help(e: &BooleanError) -> bool {
    matches!(
        e,
        BooleanError::FreeformLimit(_)
            | BooleanError::IntersectionGap { .. }
            | BooleanError::AmbiguousContact
            | BooleanError::AmbiguousClassification
            | BooleanError::NotClosed
            | BooleanError::ResultInvalid(_)
    )
}

/// Rechnet `again` im gestreckten Raum. `None`: Kein Körper ist flach, oder auch dort geht es nicht.
pub(super) fn rounder(
    a: &Solid,
    b: &Solid,
    tol: &Tolerance,
    again: &dyn Fn(&Solid, &Solid) -> Result<Solid, BooleanError>,
) -> Option<Result<Solid, BooleanError>> {
    let (axes, size) = [a, b]
        .into_iter()
        .filter(|s| is_stretched(s))
        .map(extent)
        .filter(|(_, size)| size.max_element() > FLAT * size.min_element())
        .max_by(|x, y| {
            let flat = |s: &DVec3| s.max_element() / s.min_element();
            flat(&x.1).total_cmp(&flat(&y.1))
        })?;
    let to = DMat4::from_mat3(axes.transpose());
    let from = DMat4::from_mat3(axes);
    let middle = size.to_array().iter().sum::<f64>() - size.max_element() - size.min_element();
    for goal in [size.max_element(), middle] {
        let factor = (DVec3::splat(goal) / size).clamp(DVec3::ONE, DVec3::splat(MOST));
        let into = |s: &Solid| {
            s.transformed(&to)?
                .stretched(&DMat4::from_scale(factor), tol)
        };
        let (Ok(a), Ok(b)) = (into(a), into(b)) else {
            continue;
        };
        let found = match again(&a, &b) {
            Ok(s) => s,
            Err(e @ (BooleanError::Cancelled | BooleanError::EmptyResult)) => return Some(Err(e)),
            Err(_) => continue,
        };
        let back = found
            .stretched(&DMat4::from_scale(factor.recip()), tol)
            .and_then(|s| s.transformed(&from));
        if let Ok(s) = back
            && validate_with(&s, tol).is_ok()
        {
            return Some(Ok(s));
        }
    }
    None
}

/// Nur Streckungen machen ovale und freie Flächen flach; alles andere bleibt bei seinem Fehler.
fn is_stretched(s: &Solid) -> bool {
    s.faces
        .iter()
        .any(|(_, f)| f.surface.is_elliptic() || matches!(f.surface, Surface::Nurbs(_)))
}

/// Hauptrichtungen (Spalten, rechtshändig) und Ausdehnung entlang jeder.
fn extent(s: &Solid) -> (DMat3, DVec3) {
    let mut points: Vec<DVec3> = s.vertices.iter().map(|(_, v)| v.point).collect();
    for (_, e) in s.edges.iter() {
        let at = |i: usize| e.t0 + (e.t1 - e.t0) * i as f64 / PROBES as f64;
        points.extend((0..PROBES).map(|i| e.curve.point(at(i))));
    }
    for (_, f) in s.faces.iter() {
        if let Surface::Nurbs(d) = &f.surface {
            let ((u0, u1), (v0, v1)) = d.surface().domain();
            let at = |a: f64, b: f64, i: usize| a + (b - a) * i as f64 / PROBES as f64;
            points.extend(
                (0..PROBES * PROBES)
                    .map(|i| d.point(at(u0, u1, i % PROBES), at(v0, v1, i / PROBES))),
            );
        }
    }
    let n = points.len().max(1) as f64;
    let mid = points.iter().sum::<DVec3>() / n;
    let mut m = [[0.0; 3]; 3];
    for p in &points {
        let d = (*p - mid).to_array();
        for (i, row) in m.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += d[i] * d[j];
            }
        }
    }
    let axes = principal(m);
    let local = |p: &DVec3| axes.transpose() * *p;
    let lo = points.iter().map(local).fold(DVec3::MAX, DVec3::min);
    let hi = points.iter().map(local).fold(DVec3::MIN, DVec3::max);
    (axes, (hi - lo).max(DVec3::splat(f64::MIN_POSITIVE)))
}

/// Eigenvektoren einer symmetrischen Matrix (Jacobi-Drehungen).
fn principal(mut m: [[f64; 3]; 3]) -> DMat3 {
    let mut v = DMat3::IDENTITY.to_cols_array_2d();
    let size: f64 = m.iter().flatten().map(|x| x.abs()).sum();
    for _ in 0..50 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q].abs() <= 1e-17 * size {
                continue;
            }
            let theta = 0.5 * (2.0 * m[p][q]).atan2(m[p][p] - m[q][q]);
            let (s, c) = theta.sin_cos();
            for row in &mut m {
                let (x, y) = (row[p], row[q]);
                (row[p], row[q]) = (c * x + s * y, c * y - s * x);
            }
            let (x, y) = (m[p], m[q]);
            for k in 0..3 {
                (m[p][k], m[q][k]) = (c * x[k] + s * y[k], c * y[k] - s * x[k]);
            }
            let (x, y) = (v[p], v[q]);
            for k in 0..3 {
                (v[p][k], v[q][k]) = (c * x[k] + s * y[k], c * y[k] - s * x[k]);
            }
        }
    }
    let m = DMat3::from_cols_array_2d(&v);
    let z = m.x_axis.cross(m.y_axis).normalize();
    DMat3::from_cols(m.x_axis.normalize(), z.cross(m.x_axis).normalize(), z)
}
