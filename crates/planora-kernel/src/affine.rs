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

fn not_exact() -> KernelError {
    KernelError::InvalidCurve(tr!("kernel-curve-affine"))
}

/// Größte Streckung einer Richtung durch `m` (größter Singulärwert des linearen Teils).
fn largest_stretch(m: &DMat4) -> f64 {
    let c = [DVec3::X, DVec3::Y, DVec3::Z].map(|e| m.transform_vector3(e));
    // Größter Eigenwert von mᵀm in geschlossener Form.
    let (xx, yy, zz) = (c[0].dot(c[0]), c[1].dot(c[1]), c[2].dot(c[2]));
    let (xy, xz, yz) = (c[0].dot(c[1]), c[0].dot(c[2]), c[1].dot(c[2]));
    let mean = (xx + yy + zz) / 3.0;
    let (a, b, d) = (xx - mean, yy - mean, zz - mean);
    let p = ((a * a + b * b + d * d + 2.0 * (xy * xy + xz * xz + yz * yz)) / 6.0).sqrt();
    if p == 0.0 {
        return mean.sqrt();
    }
    let det = a * (b * d - yz * yz) - xy * (xy * d - yz * xz) + xz * (xy * yz - b * xz);
    let angle = (det / (2.0 * p * p * p)).clamp(-1.0, 1.0).acos() / 3.0;
    (mean + 2.0 * p * angle.cos()).max(0.0).sqrt()
}

/// Ellipse `center + p·cos t + q·sin t` aus zwei beliebigen (konjugierten) Halbmessern, auf ihre
/// Hauptachsen gebracht.
fn ellipse(center: DVec3, p: DVec3, q: DVec3) -> Result<Curve, KernelError> {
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
