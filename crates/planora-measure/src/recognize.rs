//! Erkennung analytischer Formen in Freiformgeometrie (P1-5): NURBS-Kurven, die innerhalb der
//! Kerntoleranz ein Kreis(bogen) sind, und NURBS-Flächen, die ein Zylinder sind (etwa aus STEP,
//! wo Kreise und Zylinder oft als B-Spline ankommen). Geprüft wird an festen Abtastpunkten.

use crate::values::Circle;
use planora_kernel::Surface;
use planora_kernel::boolean::FaceGeom;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec3, TAU};

/// Zahl der gleichmäßigen Abtastpunkte, an denen eine Kurve auf dem Kreis liegen muss.
const SAMPLES: usize = 64;
/// Zahl der u-Isolinien, die bei einem Zylinder gerade sein müssen.
const RULINGS: usize = 8;

/// Kreis durch drei Punkte: `(Mitte, Einheitsnormale, Radius)`. Die Normale zeigt so, dass
/// `a → b → c` gegen den Uhrzeigersinn um sie läuft. `None`, wenn die Punkte (fast) auf einer
/// Geraden liegen oder nicht endlich sind.
fn circle_through(a: DVec3, b: DVec3, c: DVec3) -> Option<(DVec3, DVec3, f64)> {
    let (ab, ac) = (b - a, c - a);
    let n = ab.cross(ac);
    let nn = n.length_squared();
    if !nn.is_finite() || nn <= (1e-12 * ab.length() * ac.length()).powi(2) {
        return None;
    }
    let center =
        a + (n.cross(ab) * ac.length_squared() + ac.cross(n) * ab.length_squared()) / (2.0 * nn);
    let radius = center.distance(a);
    radius.is_finite().then(|| (center, n / nn.sqrt(), radius))
}

/// Kreis(bogen) der Punktfolge `f(t)` auf `[t0, t1]` samt überstrichenem Winkel (rad, ohne
/// Vorzeichen): Kreis durch die Punkte bei 0, 1/3 und 2/3 des Bereichs, erkannt, wenn alle
/// [`SAMPLES`] gleichmäßigen Abtastpunkte (Enden eingeschlossen) höchstens `tol` vom Kreis
/// entfernt liegen.
fn fit_circle(f: impl Fn(f64) -> DVec3, t0: f64, t1: f64, tol: f64) -> Option<(Circle, f64)> {
    if !(t0.is_finite() && t1.is_finite()) || t0 == t1 {
        return None;
    }
    let at = |s: f64| f(t0 + (t1 - t0) * s);
    let (center, axis, radius) = circle_through(at(0.0), at(1.0 / 3.0), at(2.0 / 3.0))?;
    let mut sweep = 0.0;
    let mut prev: Option<DVec3> = None;
    for k in 0..SAMPLES {
        let d = at(k as f64 / (SAMPLES - 1) as f64) - center;
        let h = d.dot(axis);
        let radial = d - axis * h;
        let off = h.hypot(radial.length() - radius);
        if off.is_nan() || off > tol {
            return None;
        }
        if let Some(p) = prev {
            // Winkel zwischen den Abtastpunkten, über atan2 auch bei kleinen Winkeln genau.
            sweep += p.cross(radial).length().atan2(p.dot(radial));
        }
        prev = Some(radial);
    }
    Some((
        Circle {
            center,
            axis,
            radius,
            full: sweep >= TAU - 1e-9,
        },
        sweep,
    ))
}

/// Kreis(bogen) einer NURBS-Kurve auf `[t0, t1]` (siehe [`fit_circle`]).
pub(crate) fn nurbs_circle(curve: &NurbsCurve, t0: f64, t1: f64, tol: f64) -> Option<Circle> {
    nurbs_arc(curve, t0, t1, tol).map(|(c, _)| c)
}

/// Wie [`nurbs_circle`], dazu der überstrichene Winkel (rad).
pub(crate) fn nurbs_arc(curve: &NurbsCurve, t0: f64, t1: f64, tol: f64) -> Option<(Circle, f64)> {
    fit_circle(|t| curve.point(t), t0, t1, tol)
}

/// NURBS-Fläche als Zylinder: Die Isolinien an beiden Enden der einen Parameterrichtung sind
/// gleich große, koaxiale Kreise in verschiedener Höhe, und die Isolinien der anderen Richtung
/// sind an [`RULINGS`] Stellen Geraden parallel zur Achse, je auf `tol`. Beide Zuordnungen von
/// u und v werden versucht (Drehfläche: u = Winkel; Extrusion: v = Höhe). Rückgabe
/// `(Radius, Punkt auf der Achse, Achsrichtung)` wie bei [`crate::face_radius`]; die Achse
/// zeigt vom ersten zum zweiten Endkreis.
pub(crate) fn nurbs_cylinder(face: &FaceGeom, tol: f64) -> Option<(f64, DVec3, DVec3)> {
    let Surface::Nurbs(data) = &face.surface else {
        return None;
    };
    let s = data.surface();
    let ((u0, u1), (v0, v1)) = s.domain();
    // `p(a, b)`: a läuft entlang der Kreise, b entlang der Geraden.
    let along_u = |a: f64, b: f64| s.point(a, b);
    let along_v = |a: f64, b: f64| s.point(b, a);
    cylinder_of(along_u, (u0, u1), (v0, v1), tol)
        .or_else(|| cylinder_of(along_v, (v0, v1), (u0, u1), tol))
}

/// Zylinderprüfung für `p(a, b)` mit Kreisen über `a` und Geraden über `b`.
fn cylinder_of(
    p: impl Fn(f64, f64) -> DVec3,
    (a0, a1): (f64, f64),
    (b0, b1): (f64, f64),
    tol: f64,
) -> Option<(f64, DVec3, DVec3)> {
    let (c0, _) = fit_circle(|a| p(a, b0), a0, a1, tol)?;
    let (c1, _) = fit_circle(|a| p(a, b1), a0, a1, tol)?;
    let axis = c1.center - c0.center;
    let height = axis.length();
    if height.is_nan() || height <= tol || (c0.radius - c1.radius).abs() > tol {
        return None;
    }
    let dir = axis / height;
    // koaxial: beide Kreisnormalen liegen auf der Verbindung der Mitten (Abweichung am Rand
    // höchstens `tol`)
    let r = c0.radius.max(c1.radius);
    if c0.axis.cross(dir).length() * r > tol || c1.axis.cross(dir).length() * r > tol {
        return None;
    }
    for k in 0..RULINGS {
        let a = a0 + (a1 - a0) * (k as f64 + 0.5) / RULINGS as f64;
        let (start, end) = (p(a, b0), p(a, b1));
        // parallel zur Achse (sonst wäre es ein einschaliges Hyperboloid mit geraden Erzeugenden)
        if (end - start).cross(dir).length() > tol {
            return None;
        }
        for j in 1..SAMPLES - 1 {
            let q = p(a, b0 + (b1 - b0) * j as f64 / (SAMPLES - 1) as f64);
            let off = (q - start).cross(dir).length();
            if off.is_nan() || off > tol {
                return None;
            }
        }
    }
    Some((0.5 * (c0.radius + c1.radius), c0.center, dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_points_on_a_line_are_no_circle() {
        let p = |x: f64| DVec3::new(x, 2.0 * x, 0.0);
        assert_eq!(circle_through(p(0.0), p(1.0), p(3.0)), None);
        let (c, n, r) = circle_through(DVec3::X * 2.0, DVec3::Y * 2.0, -DVec3::X * 2.0).unwrap();
        assert!(c.length() < 1e-15 && (r - 2.0).abs() < 1e-15, "{c} {r}");
        assert!((n - DVec3::Z).length() < 1e-15, "{n}");
    }

    #[test]
    fn half_circle_has_half_a_turn() {
        let f = |t: f64| DVec3::new(t.cos(), t.sin(), 0.0) * 5.0;
        let (c, sweep) = fit_circle(f, 0.0, std::f64::consts::PI, 1e-6).unwrap();
        assert!(!c.full);
        assert!((sweep - std::f64::consts::PI).abs() < 1e-12, "{sweep}");
        let (c, _) = fit_circle(f, 0.0, TAU, 1e-6).unwrap();
        assert!(c.full);
    }
}
