//! Exakte Flächenkrümmung: Hauptkrümmungen und Hauptrichtungen aus erster und zweiter
//! Grundform. Vorzeichen bezogen auf die natürliche Normale `S_u × S_v` (bei [`Face`] mit
//! `same_sense`): nach außen gewölbt (Kugel von außen) ist positiv.

use crate::geometry::Surface;
use crate::nurbs_surface::NurbsSurfaceData;
use crate::topology::Face;
use planora_math::{DVec3, Frame};

/// Entartet, wenn `|S_u × S_v| ≤ DEGENERATE_SIN · |S_u| · |S_v|` (dieselbe Zahl wie
/// `planora_render::analysis::DEGENERATE_SIN`, damit CPU und GPU gleich entscheiden).
pub const DEGENERATE_SIN: f64 = 1e-6;

/// Pol einer NURBS-Fläche: Liegt die kleinere der beiden Tangentenreichweiten
/// (`|S_u|·Breite_u`, `|S_v|·Breite_v`) unter `POLE_TANGENT_RATIO · Größe der Steuerpunkte`,
/// ist die Tangente Rundungsrauschen (dieselbe Zahl wie `analysis::POLE_TANGENT_RATIO`).
pub const POLE_TANGENT_RATIO: f64 = 1e-4;

/// Kegelspitze: `|ρ| ≤ APEX_RATIO · max(|radius|, 1)` gilt als entartet (dieselbe Schwelle
/// wie im Shader).
pub const APEX_RATIO: f64 = 1e-6;

/// Nabelpunkt: `H² − K ≤ UMBILIC_RATIO · H²`.
const UMBILIC_RATIO: f64 = 1e-12;

/// Krümmung einer Fläche an einem Punkt. `k1 ≥ k2`; `d1`/`d2` sind die zugehörigen
/// Einheits-Hauptrichtungen (Welt). Entartete Stellen haben nicht endliche Krümmungen
/// (siehe [`Curvature::is_finite`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curvature {
    pub k1: f64,
    pub k2: f64,
    pub d1: DVec3,
    pub d2: DVec3,
    /// Gauß-Krümmung `k1 · k2`.
    pub gauss: f64,
    /// Mittlere Krümmung `(k1 + k2) / 2`.
    pub mean: f64,
}

impl Curvature {
    /// Aus zwei Hauptkrümmungen mit Richtungen; ordnet nach Größe (`k1 ≥ k2`).
    fn from_principal(ka: f64, da: DVec3, kb: f64, db: DVec3) -> Curvature {
        let (k1, d1, k2, d2) = if ka >= kb || ka.is_nan() {
            (ka, da, kb, db)
        } else {
            (kb, db, ka, da)
        };
        Curvature {
            k1,
            k2,
            d1,
            d2,
            gauss: k1 * k2,
            mean: 0.5 * (k1 + k2),
        }
    }

    /// Dieselbe Stelle mit umgedrehter Normale (`same_sense == false`): Vorzeichen kehren sich
    /// um, `k1`/`k2` und die Richtungen tauschen, die Gauß-Krümmung bleibt.
    pub fn flipped(self) -> Curvature {
        Curvature {
            k1: -self.k2,
            k2: -self.k1,
            d1: self.d2,
            d2: self.d1,
            gauss: self.gauss,
            mean: -self.mean,
        }
    }

    /// Entartete Stelle (Pol, Kegelspitze, keine Normale): alle Krümmungen NaN. Die Richtungen
    /// werden nicht geprüft; am Kugelpol sind sie fest, aber beliebig.
    pub fn nan() -> Curvature {
        Curvature {
            k1: f64::NAN,
            k2: f64::NAN,
            d1: DVec3::NAN,
            d2: DVec3::NAN,
            gauss: f64::NAN,
            mean: f64::NAN,
        }
    }

    /// Alle vier Krümmungswerte endlich (die Richtungen zählen nicht).
    pub fn is_finite(&self) -> bool {
        self.k1.is_finite()
            && self.k2.is_finite()
            && self.gauss.is_finite()
            && self.mean.is_finite()
    }

    /// Größerer Betrag der Hauptkrümmungen.
    pub fn max_abs(&self) -> f64 {
        self.k1.abs().max(self.k2.abs())
    }

    /// Kleinerer Betrag der Hauptkrümmungen.
    pub fn min_abs(&self) -> f64 {
        self.k1.abs().min(self.k2.abs())
    }
}

/// Krümmung aus den Ableitungen einer Fläche: erste und zweite Grundform
/// (`E, F, G`; `L = −S_uu·n`, `M = −S_uv·n`, `N = −S_vv·n` mit `n = S_u × S_v` normiert).
/// Entartete erste Grundform (parallele oder verschwindende Tangenten) ergibt
/// [`Curvature::nan`].
pub fn from_derivatives(su: DVec3, sv: DVec3, suu: DVec3, suv: DVec3, svv: DVec3) -> Curvature {
    let c = su.cross(sv);
    let len = c.length();
    let (lu, lv) = (su.length(), sv.length());
    // Der Vergleich ist so geschrieben, dass NaN ebenfalls entartet.
    let regular = len > DEGENERATE_SIN * lu * lv;
    if !regular {
        return Curvature::nan();
    }
    let n = c / len;
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let (l, m, nn) = (-suu.dot(n), -suv.dot(n), -svv.dot(n));
    let det = e * g - f * f;
    let positive = det > 0.0;
    if !positive {
        return Curvature::nan();
    }
    // Formoperator I⁻¹·II. Seine Eigenwerte sind die Hauptkrümmungen. Die Diskriminante wird
    // aus den Einträgen gebildet statt aus H² − K: Dort löschen sich bei Nabelpunkten zwei fast
    // gleiche Zahlen aus, die Wurzel würde den Fehler auf ~1e-8 relativ verstärken.
    let a11 = (l * g - m * f) / det;
    let a12 = (m * g - nn * f) / det;
    let a21 = (m * e - l * f) / det;
    let a22 = (nn * e - m * f) / det;
    let h = 0.5 * (a11 + a22);
    let half_diff = 0.5 * (a11 - a22);
    let disc = (half_diff * half_diff + a12 * a21).max(0.0);
    let s = disc.sqrt();
    let (k1, k2) = (h + s, h - s);
    let (d1, d2) = if disc <= UMBILIC_RATIO * h * h {
        // Nabelpunkt: jede Richtung ist Hauptrichtung.
        let d1 = su / lu;
        (d1, n.cross(d1))
    } else {
        // Eigenvektor von (II − k·I) in (du, dv): Kern der besser bestimmten Zeile.
        let a = l - k1 * e;
        let b = m - k1 * f;
        let cc = nn - k1 * g;
        let (du, dv) = if a.hypot(b) >= b.hypot(cc) {
            (-b, a)
        } else {
            (-cc, b)
        };
        let d1 = (su * du + sv * dv).normalize();
        (d1, n.cross(d1))
    };
    Curvature {
        k1,
        k2,
        d1,
        d2,
        gauss: k1 * k2,
        mean: h,
    }
}

/// Tangente der `u`-Linie `-sin u · x + cos u · y` (Einheitsvektor).
fn around(frame: &Frame, u: f64) -> DVec3 {
    frame.y * u.cos() - frame.x * u.sin()
}

fn radial(frame: &Frame, u: f64) -> DVec3 {
    frame.x * u.cos() + frame.y * u.sin()
}

fn nurbs_curvature(d: &NurbsSurfaceData, u: f64, v: f64) -> Curvature {
    let (u, v) = d.wrap(u, v);
    let s = d.surface().derivs(u, v, 2);
    let (su, sv) = (s[1][0], s[0][1]);
    // Pol: eine Tangente im Rundungsrauschen (nicht an `S_u × S_v` allein erkennbar).
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (lo, hi) = d.control_bounds();
    let far = lo.abs().max(hi.abs());
    let scale = (hi - lo).length().max(far.max_element());
    let reach = (su.length() * (u1 - u0)).min(sv.length() * (v1 - v0));
    let regular = reach >= POLE_TANGENT_RATIO * scale;
    if !regular {
        return Curvature::nan();
    }
    from_derivatives(su, sv, s[2][0], s[1][1], s[0][2])
}

impl Surface {
    /// Krümmung bei `(u, v)` bezogen auf die natürliche Normale (konvex positiv). Analytische
    /// Flächen geschlossen, NURBS aus den Ableitungen bis zur zweiten Ordnung. An entarteten
    /// Stellen (Kegelspitze, NURBS-Pol) sind die Krümmungen NaN.
    pub fn curvature(&self, u: f64, v: f64) -> Curvature {
        match self {
            Surface::Plane { frame } => Curvature::from_principal(0.0, frame.x, 0.0, frame.y),
            Surface::Cylinder { frame, radius } => {
                Curvature::from_principal(1.0 / radius, around(frame, u), 0.0, frame.z)
            }
            Surface::Cone {
                frame,
                radius,
                slope,
            } => {
                let rho = radius + slope * v;
                let regular = rho.abs() > APEX_RATIO * radius.abs().max(1.0);
                if !regular {
                    return Curvature::nan();
                }
                let sec = (1.0 + slope * slope).sqrt();
                let generator = (radial(frame, u) * *slope + frame.z) / sec;
                Curvature::from_principal(1.0 / (rho * sec), around(frame, u), 0.0, generator)
            }
            Surface::Sphere { frame, radius } => {
                // Nabelpunkt; die Richtungen kommen aus dem Rahmen und sind auch am Pol endlich.
                let n = radial(frame, u) * v.cos() + frame.z * v.sin();
                let d1 = around(frame, u);
                let k = 1.0 / radius;
                Curvature::from_principal(k, d1, k, n.cross(d1))
            }
            Surface::Torus {
                frame,
                major,
                minor,
            } => {
                let n = radial(frame, u) * v.cos() + frame.z * v.sin();
                let tube = around(frame, u).cross(n);
                Curvature::from_principal(
                    1.0 / minor,
                    tube,
                    v.cos() / (major + minor * v.cos()),
                    around(frame, u),
                )
            }
            Surface::Nurbs(d) => nurbs_curvature(d, u, v),
        }
    }
}

impl Face {
    /// Krümmung der Fläche bei `(u, v)` bezogen auf die nach außen zeigende Normale.
    pub fn curvature(&self, u: f64, v: f64) -> Curvature {
        let c = self.surface.curvature(u, v);
        if self.same_sense { c } else { c.flipped() }
    }
}
