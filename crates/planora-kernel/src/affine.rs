//! Kurven unter beliebigen affinen Abbildungen (TP 9: Schnitte elliptischer Flächen, ungleicher
//! Maßstab). `transform.rs` kennt nur Bewegungen mit gleichem Maßstab in allen Richtungen.

use crate::error::KernelError;
use crate::geometry::Curve;
use planora_i18n::tr;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec3, Frame};

/// Halbachsen, die sich relativ um höchstens so viel unterscheiden, sind gleich (Kreis). Nur
/// Rundung, keine Längentoleranz: Das Bild soll exakt sein.
const EQUAL_AXES: f64 = 1e-12;
/// Eine kleine Halbachse unter diesem Anteil der großen geht in der Rundung unter: Die Kurve
/// fällt zu einer Strecke zusammen.
const FLAT_AXES: f64 = 1e-14;
/// Rundungsspielraum der Prüfung, ob eine Abbildung nichts vergrößert (wie in `transform.rs`).
const GROWTH: f64 = 1e-9;

/// Durchläufe des Jacobi-Verfahrens; es konvergiert quadratisch, meist reichen vier.
const JACOBI_SWEEPS: usize = 30;

fn not_exact() -> KernelError {
    KernelError::InvalidCurve(tr!("kernel-curve-affine"))
}

/// Größte Streckung einer Richtung durch `m` (größter Singulärwert des linearen Teils). Einseitiges
/// Jacobi-Verfahren: Die Spalten werden paarweise senkrecht zueinander gedreht. Anders als die
/// geschlossene Form über die Eigenwerte ist es auch bei zwei gleichen größten Werten auf
/// Rundung genau (dort fehlten 1e-8, mehr als [`GROWTH`]).
pub(crate) fn largest_stretch(m: &DMat4) -> f64 {
    let mut c = [DVec3::X, DVec3::Y, DVec3::Z].map(|e| m.transform_vector3(e));
    for _ in 0..JACOBI_SWEEPS {
        let mut done = true;
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            let (p, q) = (c[i], c[j]);
            let mixed = p.dot(q);
            if mixed.abs() <= f64::EPSILON * p.length() * q.length() {
                continue;
            }
            done = false;
            let (sin, cos) = (0.5 * (2.0 * mixed).atan2(p.dot(p) - q.dot(q))).sin_cos();
            c[i] = p * cos + q * sin;
            c[j] = q * cos - p * sin;
        }
        if done {
            break;
        }
    }
    c[0].length().max(c[1].length()).max(c[2].length())
}

/// Ellipse `center + p·cos t + q·sin t` aus zwei beliebigen (konjugierten) Halbmessern, auf ihre
/// Hauptachsen gebracht.
pub(crate) fn ellipse(center: DVec3, p: DVec3, q: DVec3) -> Result<Curve, KernelError> {
    let phase = 0.5 * (2.0 * p.dot(q)).atan2(p.dot(p) - q.dot(q));
    let (sin, cos) = phase.sin_cos();
    let along = p * cos + q * sin;
    let normal = p.cross(q);
    let (major, area) = (along.length(), normal.length());
    let minor = area / major;
    if !(major.is_finite() && minor.is_finite() && minor > FLAT_AXES * major) {
        return Err(not_exact());
    }
    let z = normal / area;
    let round = major - minor <= EQUAL_AXES * major;
    // Beim Kreis ist die Hauptachse unbestimmt: `p` behält den Winkel bei.
    let x = if round { p } else { along };
    let x = (x - z * x.dot(z)).normalize();
    let frame = Frame {
        origin: center,
        x,
        y: z.cross(x),
        z,
    };
    Ok(if round {
        Curve::Circle {
            frame,
            radius: 0.5 * (major + minor),
        }
    } else {
        Curve::Ellipse {
            frame,
            major,
            minor,
        }
    })
}

impl Curve {
    /// Exaktes Bild der Kurve unter der affinen Abbildung `m`: Gerade bleibt Gerade, Kreis und
    /// Ellipse werden Kreis oder Ellipse, Freiform bleibt Freiform (abgebildete Kontrollpunkte).
    ///
    /// **Durchlaufrichtung bleibt, der Parameter nicht immer:** Eine Gerade misst weiter die Länge,
    /// ihr `t` wächst um die Streckung ihrer Richtung; bei Kreis und Ellipse verschiebt sich `t` um
    /// einen festen Winkel (die Hauptachsen liegen im Bild woanders); Freiformkurven behalten `t`.
    /// Der Parameter zum Bild des Punkts `t` ist `bild.project(m · kurve.point(t))`.
    ///
    /// Das Kennzeichen des exakten Quadrikschnitts sagt einen Abstand zu und entfällt, sobald `m`
    /// irgendeine Richtung verlängert (wie in `transform.rs`).
    ///
    /// Fehler, wenn `m` nicht affin oder nicht endlich ist oder die Kurve zusammenfällt.
    pub fn affine_image(&self, m: &DMat4) -> Result<Curve, KernelError> {
        let affine = m.x_axis.w == 0.0 && m.y_axis.w == 0.0 && m.z_axis.w == 0.0;
        if !(affine && m.w_axis.w == 1.0 && m.is_finite()) {
            return Err(not_exact());
        }
        let conic = |f: &Frame, a: f64, b: f64| {
            ellipse(
                m.transform_point3(f.origin),
                m.transform_vector3(f.x * a),
                m.transform_vector3(f.y * b),
            )
        };
        match self {
            Curve::Line { origin, dir } => Ok(Curve::Line {
                origin: m.transform_point3(*origin),
                dir: m
                    .transform_vector3(*dir)
                    .try_normalize()
                    .ok_or_else(not_exact)?,
            }),
            Curve::Circle { frame, radius } => conic(frame, *radius, *radius),
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => conic(frame, *major, *minor),
            Curve::Nurbs(c) => {
                let map = |p: DVec3| m.transform_point3(p);
                let image = if largest_stretch(m) > 1.0 + GROWTH {
                    NurbsCurve::new(
                        c.degree(),
                        c.knots().knots().to_vec(),
                        c.control_points().iter().map(|&p| map(p)).collect(),
                        c.weights().to_vec(),
                    )
                } else {
                    c.transformed(map)
                };
                image
                    .map(Curve::nurbs)
                    .map_err(|e| KernelError::InvalidCurve(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::{DMat3, DQuat};

    /// Zwei gleiche größte Streckungen, schräg im Raum.
    #[test]
    fn the_largest_stretch_is_exact_for_equal_values() {
        let turn = |v: DVec3, by: f64| DMat3::from_quat(DQuat::from_axis_angle(v.normalize(), by));
        for scale in [
            DVec3::new(1.0, 1.0, 0.5),
            DVec3::new(0.05, 1.0, 1.0),
            DVec3::new(1.0, 0.3, 1e-5),
            DVec3::ONE,
        ] {
            for i in 0..50 {
                let i = i as f64;
                let m = turn(DVec3::new(1.0, i, 2.0), 0.37 * i)
                    * DMat3::from_diagonal(scale)
                    * turn(DVec3::new(i, -1.0, 0.3), 1.1 + i);
                let s = largest_stretch(&DMat4::from_mat3(m));
                assert!((s - 1.0).abs() < 1e-14, "{scale:?}: {:e}", s - 1.0);
            }
        }
    }
}
