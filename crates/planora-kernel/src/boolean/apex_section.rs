//! Kegel, dessen Spitze auf dem Mantel eines Zylinders liegt, rund oder oval (T-C13, Restpunkte
//! 5.10).
//!
//! Jede Mantellinie des Kegels schneidet den Zylinder in der Spitze und noch einmal. Die zweite
//! Stelle folgt ohne Wurzel aus einer linearen Gleichung; darum ist die Kurve genau, auch an der Spitze, wo
//! andere Wege scheitern.

use super::elliptic_pair::mantle;
use super::surfsurf::SurfaceIntersection;
use crate::elliptic::EllipticShape;
use crate::geometry::{Curve, Surface};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec3, PI, TAU, Tolerance};

/// Näher an der Berührung (die Mantellinien liegen fast alle auf einer Seite) wird nicht gerechnet.
const CLEAR: f64 = 0.02;
/// So lang (Winkel) ist ein Bézier-Stück der Kurve höchstens. Genau ist sie mit jeder Länge; kurze
/// Stücke halten Netz und Volumen genau.
const PIECE: f64 = PI / 32.0;
/// So nah (Winkel) an der Naht des Kegels gilt eine Kurve als längs zu ihr.
const SEAM: f64 = 1e-3;
/// So weit über die Randpunkte hinaus reicht die Kurve.
const MARGIN: f64 = 1.05;

pub(super) struct ApexSection {
    pub(super) found: SurfaceIntersection,
    /// Haltepunkte der Kurven: die Spitze, wenn sie dort beginnen.
    pub(super) stops: Vec<DVec3>,
    /// Beginnt oder endet eine Kurve in der Spitze längs der Naht des Kegels?
    pub(super) along_seam: bool,
}

/// Die Schnittkurven. `None`: andere Lage oder zu nah an einer Berührung.
pub(super) fn apex_section(
    a: &Surface,
    pts_a: &[DVec3],
    b: &Surface,
    pts_b: &[DVec3],
    tol: &Tolerance,
) -> Option<ApexSection> {
    let (sa, sb) = (mantle(a)?, mantle(b)?);
    let (cone, pts, round) = match (sa.slope == 0.0, sb.slope == 0.0) {
        (false, true) => (sa, pts_a, sb),
        (true, false) => (sb, pts_b, sa),
        _ => return None,
    };
    let apex = cone.frame.point(0.0, 0.0, -cone.radius / cone.slope);
    // Normale des Zylinders in der Spitze und die quadratische Form quer zu seiner Achse.
    let form = |p: DVec3, q: DVec3| {
        let f = &round.frame;
        let minor = round.radius * round.ratio;
        p.dot(f.x) * q.dot(f.x) / round.radius.powi(2) + p.dot(f.y) * q.dot(f.y) / minor.powi(2)
    };
    let from = apex - round.frame.origin;
    let off = form(from, from).sqrt() - 1.0;
    if (off * round.radius).abs() > tol.linear {
        return None;
    }
    // Mantellinie je Einheit Höhe über der Spitze, auf dem eigenen Ast.
    let up = cone.frame.z * cone.slope.signum();
    let axes = [
        up,
        cone.frame.x * cone.slope.abs(),
        cone.frame.y * (cone.ratio * cone.slope.abs()),
    ];
    let line = |u: f64| axes[0] + axes[1] * u.cos() + axes[2] * u.sin();
    let far = pts.iter().map(|p| (*p - apex).dot(up)).fold(0.0, f64::max) * MARGIN;
    let height = |u: f64| {
        let d = line(u);
        -2.0 * form(from, d) / form(d, d)
    };
    // `form(from, line(u))` ist `mid + size · cos(u − at)`.
    let mid = form(from, up);
    let (x, y) = (form(from, axes[1]), form(from, axes[2]));
    let (size, at) = (x.hypot(y), y.atan2(x));
    let c = -mid / size.max(f64::MIN_POSITIVE);
    if far <= tol.linear || (c.abs() - 1.0).abs() < CLEAR {
        return None;
    }
    let (runs, stops) = if c >= 1.0 {
        // Alle Mantellinien laufen in den Zylinder: eine Kurve um die Spitze herum.
        (vec![(0.0, PI), (PI, TAU)], Vec::new())
    } else if c <= -1.0 {
        return None;
    } else {
        let open = c.acos();
        (vec![(at + open, at + TAU - open)], vec![apex])
    };
    let from_seam = |u: f64| (u - (u / TAU).round() * TAU).abs();
    let ends = |r: &(f64, f64)| from_seam(r.0).min(from_seam(r.1)) < SEAM;
    let along_seam = !stops.is_empty() && runs.iter().any(ends);
    // Was über den Rand des Kegels hinausreicht, fällt weg.
    let mut curves = Vec::new();
    for (u0, u1) in runs {
        for (a, b) in below(&height, u0, u1, far) {
            curves.push(exact((apex, from), axes, &form, a, b)?);
        }
    }
    let on = |c: &Curve| {
        let Curve::Nurbs(n) = c else { return false };
        let (t0, t1) = n.domain();
        let near = |s: &EllipticShape, p: DVec3| {
            let q = p - s.frame.origin;
            let (x, y, z) = (q.dot(s.frame.x), q.dot(s.frame.y), q.dot(s.frame.z));
            (x.hypot(y / s.ratio) - (s.radius + s.slope * z).abs()).abs() * s.ratio
        };
        (0..=200).all(|i| {
            let p = c.point(t0 + (t1 - t0) * f64::from(i) / 200.0);
            near(&cone, p) <= tol.linear && near(&round, p) <= tol.linear
        })
    };
    if !curves.iter().all(on) {
        return None;
    }
    let found = if curves.is_empty() {
        SurfaceIntersection::None
    } else {
        SurfaceIntersection::Curves(curves)
    };
    Some(ApexSection {
        found,
        stops,
        along_seam,
    })
}

/// Die Abschnitte von `[u0, u1]`, auf denen `height` höchstens `far` ist.
fn below(height: &dyn Fn(f64) -> f64, u0: f64, u1: f64, far: f64) -> Vec<(f64, f64)> {
    let n = 720;
    let at = |i: usize| u0 + (u1 - u0) * i as f64 / n as f64;
    let inside = |u: f64| height(u) <= far;
    let edge = |mut a: f64, mut b: f64| {
        let side = inside(a);
        for _ in 0..60 {
            let m = 0.5 * (a + b);
            if inside(m) == side { a = m } else { b = m }
        }
        0.5 * (a + b)
    };
    let mut out = Vec::new();
    let mut start = inside(u0).then_some(u0);
    for i in 0..n {
        let (a, b) = (at(i), at(i + 1));
        match (inside(a), inside(b)) {
            (false, true) => start = Some(edge(a, b)),
            (true, false) => out.extend(start.take().map(|s| (s, edge(a, b)))),
            _ => {}
        }
    }
    out.extend(start.map(|s| (s, u1)));
    out
}

/// Produkt zweier quadratischer Bézier-Polynome, als Polynom vierten Grades.
fn times<A: Copy>(a: [A; 3], b: [A; 3], mul: &dyn Fn(A, A) -> DVec3) -> [DVec3; 5] {
    let mut out = [DVec3::ZERO; 5];
    let binom = [1.0, 2.0, 1.0];
    let whole = [1.0, 4.0, 6.0, 4.0, 1.0];
    for i in 0..3 {
        for j in 0..3 {
            out[i + j] += mul(a[i], b[j]) * (binom[i] * binom[j] / whole[i + j]);
        }
    }
    out
}

/// Die Kurve `apex - 2 · L(u) / Q(u) · d(u)` mit `L = form(from, d)`, `Q = form(d, d)` zwischen `a`
/// und `b`, genau: Mit den Bogenstücken von cos und sin sind Zähler und Nenner Polynome vierten
/// Grades.
fn exact(
    (apex, from): (DVec3, DVec3),
    line: [DVec3; 3],
    form: &dyn Fn(DVec3, DVec3) -> f64,
    a: f64,
    b: f64,
) -> Option<Curve> {
    let [up, x, y] = line;
    let n = ((b - a) / PIECE).ceil().max(1.0) as usize;
    let (mut points, mut weights) = (Vec::new(), Vec::new());
    for i in 0..n {
        let at = |f: f64| a + (b - a) * (i as f64 + f) / n as f64;
        let bend = (0.5 * (b - a) / n as f64).cos();
        let d = [(at(0.0), 1.0), (at(0.5), bend), (at(1.0), 1.0)]
            .map(|(u, w)| up * w + x * u.cos() + y * u.sin());
        let q = times(d, d, &|p, q| DVec3::X * form(p, q)).map(|v| v.x);
        let top = times(d, d, &|p, q| q * (-2.0 * form(from, p)));
        let skip = usize::from(i > 0);
        for (t, w) in top.iter().zip(q).skip(skip) {
            points.push(apex + *t / w);
            weights.push(w);
        }
    }
    let mut knots = vec![0.0; 5];
    for i in 1..n {
        knots.extend([i as f64; 4]);
    }
    knots.extend([n as f64; 5]);
    NurbsCurve::new(4, knots, points, weights)
        .ok()
        .map(Curve::nurbs)
}
