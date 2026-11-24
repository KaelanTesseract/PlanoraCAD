//! Genaue Abstände eines Punkts zu Dreieck, Kurve und (beschnittener) Fläche.

use crate::Closest;
use planora_kernel::boolean::{Containment, face_geom, point_in_face};
use planora_kernel::{Curve, Face, Id, Solid, Surface};
use planora_math::{DVec3, Tolerance};

/// Abtastpunkte je Kurvenstück für die Suche nach örtlichen Minima (Ellipse, Freiform).
const CURVE_SAMPLES: usize = 256;

fn closest_to(p: DVec3, q: DVec3) -> Closest {
    Closest {
        distance: p.distance(q),
        a: p,
        b: q,
    }
}

/// Nächster Punkt des Dreiecks (Ericson, Real-Time Collision Detection, 5.1.5).
pub(crate) fn point_to_triangle(p: DVec3, tri: [DVec3; 3]) -> Closest {
    let [a, b, c] = tri;
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return closest_to(p, a);
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return closest_to(p, b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return closest_to(p, a + ab * (d1 / (d1 - d3)));
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return closest_to(p, c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return closest_to(p, a + ac * (d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return closest_to(p, b + (c - b) * w);
    }
    let denom = 1.0 / (va + vb + vc);
    closest_to(p, a + ab * (vb * denom) + ac * (vc * denom))
}

/// Nächster Punkt der Kurve auf `[t0, t1]` (Endpunkte immer mitgeprüft).
pub(crate) fn point_to_curve(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> Closest {
    let (t0, t1) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
    let mut best = closest_to(p, curve.point(t0));
    let mut take = |t: f64| {
        let c = closest_to(p, curve.point(t));
        if c.distance < best.distance {
            best = c;
        }
    };
    take(t1);
    match curve {
        Curve::Line { .. } => take(curve.project(p).clamp(t0, t1)),
        Curve::Circle { .. } => {
            // Lotparameter in (-pi, pi]; auf das Stück [t0, t0 + 2 pi) verschieben (Naht beachten).
            let t = t0 + (curve.project(p) - t0).rem_euclid(std::f64::consts::TAU);
            if t <= t1 {
                take(t);
            }
        }
        Curve::Ellipse { .. } | Curve::Nurbs(_) => {
            for t in local_minima(curve, t0, t1, p) {
                take(t);
            }
            // Das Lot von `Curve::project` zusätzlich, falls es im Stück liegt.
            let t = curve.project(p);
            if t >= t0 && t <= t1 {
                take(t);
            }
        }
    }
    best
}

/// Parameter der örtlichen Minima des Abstands zu `p` auf `[t0, t1]`: Abtastung, dann Halbieren
/// auf der Nullstelle von `(C(t) - p) . C'(t)` in jeder Klammer um ein Abtastminimum.
fn local_minima(curve: &Curve, t0: f64, t1: f64, p: DVec3) -> Vec<f64> {
    if t1 - t0 <= 0.0 {
        return Vec::new();
    }
    let n = CURVE_SAMPLES;
    let ts: Vec<f64> = (0..=n)
        .map(|i| t0 + (t1 - t0) * i as f64 / n as f64)
        .collect();
    let d: Vec<f64> = ts
        .iter()
        .map(|&t| curve.point(t).distance_squared(p))
        .collect();
    let slope = |t: f64| (curve.point(t) - p).dot(curve.tangent(t));
    let mut out = Vec::new();
    for i in 1..n {
        if d[i] > d[i - 1] || d[i] > d[i + 1] {
            continue;
        }
        let (mut lo, mut hi) = (ts[i - 1], ts[i + 1]);
        if slope(lo) > 0.0 || slope(hi) < 0.0 {
            out.push(ts[i]);
            continue;
        }
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if slope(mid) < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        out.push(0.5 * (lo + hi));
    }
    out
}

/// Fußpunkt des Lots von `p` auf die unbeschnittene Fläche.
fn surface_foot(surface: &Surface, p: DVec3) -> DVec3 {
    match surface {
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            // Im Achsschnitt ist die Mantellinie eine Gerade (rho = r0 + slope * v): Lot darauf.
            let l = frame.to_local(p);
            let rho = (l.x * l.x + l.y * l.y).sqrt();
            let v = ((rho - radius) * slope + l.z) / (1.0 + slope * slope);
            surface.point(l.y.atan2(l.x), v)
        }
        Surface::Nurbs(d) => match d.closest(p, None) {
            Some((u, v, _)) => surface.point(u, v),
            None => {
                let (u, v) = surface.project(p);
                surface.point(u, v)
            }
        },
        _ => {
            let (u, v) = surface.project(p);
            surface.point(u, v)
        }
    }
}

/// Nächster Punkt der beschnittenen Fläche: das Lot, wenn sein Fußpunkt auf der Fläche liegt,
/// sonst das Minimum über alle Randkanten.
pub(crate) fn point_to_face(solid: &Solid, face: Id<Face>, p: DVec3) -> Closest {
    let geom = face_geom(solid, face);
    let foot = surface_foot(&geom.surface, p);
    if point_in_face(&geom, foot, &Tolerance::default()) != Containment::Outside {
        return closest_to(p, foot);
    }
    let f = &solid.faces[face];
    let mut best: Option<Closest> = None;
    for l in std::iter::once(&f.outer).chain(f.inner.iter()) {
        for he in &l.half_edges {
            let e = &solid.edges[he.edge];
            let c = point_to_curve(&e.curve, e.t0, e.t1, p);
            if best.is_none_or(|b| c.distance < b.distance) {
                best = Some(c);
            }
        }
    }
    best.unwrap_or_else(|| closest_to(p, foot))
}
