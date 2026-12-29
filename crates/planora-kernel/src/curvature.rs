//! Exakte Flächenkrümmung: Hauptkrümmungen und Hauptrichtungen aus erster und zweiter
//! Grundform. Vorzeichen bezogen auf die natürliche Normale `S_u × S_v` (bei [`Face`] mit
//! `same_sense`): nach außen gewölbt (Kugel von außen) ist positiv.

use crate::blend::chain::CHAIN_ANGLE;
use crate::blend::topo::outward_normal;
use crate::boolean::{
    Containment, FaceGeom, face_geom, face_polys, on_face_boundary, winding_containment,
};
use crate::curvature_bound::{BOUND_MAX_CELLS, BOUND_REL, nurbs_max};
use crate::elliptic::EllipticShape;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::nurbs_surface::NurbsSurfaceData;
use crate::topology::{Edge, Face, Solid};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};
use std::collections::HashMap;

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

/// Größenmaß des Pol-Tests einer NURBS-Fläche: größeres aus der Diagonale des Hüllquaders
/// aller Steuerpunkte und ihrem größten Koordinatenbetrag (Welt). Der Shader bekommt denselben
/// Wert über die Flächentabelle (`planora_render::analysis::GpuFace::a`), damit Kernel und GPU
/// dieselben Punkte als Pol werten.
pub fn pole_scale(d: &NurbsSurfaceData) -> f64 {
    let (lo, hi) = d.control_bounds();
    let far = lo.abs().max(hi.abs());
    (hi - lo).length().max(far.max_element())
}

/// Krümmung einer NURBS-Fläche; am Pol der Grenzwert aus der Nachbarschaft
/// ([`limit_curvature`]).
fn nurbs_curvature(d: &NurbsSurfaceData, u: f64, v: f64) -> Curvature {
    let (u, v) = d.wrap(u, v);
    let c = nurbs_curvature_of(d, &d.surface().derivs(u, v, 2));
    if c.is_finite() {
        return c;
    }
    nurbs_limit_curvature(d, u, v)
}

/// Krümmung einer NURBS-Fläche aus ihren Ableitungen `s[k][l]` bis zur zweiten Ordnung an einer
/// Stelle (mit Pol-Test wie [`Surface::curvature`]).
pub(crate) fn nurbs_curvature_of(d: &NurbsSurfaceData, s: &[Vec<DVec3>]) -> Curvature {
    nurbs_curvature_scaled(d, pole_scale(d), s)
}

/// [`nurbs_curvature_of`] mit schon bekanntem Größenmaß `scale` ([`pole_scale`]).
pub(crate) fn nurbs_curvature_scaled(
    d: &NurbsSurfaceData,
    scale: f64,
    s: &[Vec<DVec3>],
) -> Curvature {
    let (su, sv) = (s[1][0], s[0][1]);
    // Pol: eine Tangente im Rundungsrauschen (nicht an `S_u × S_v` allein erkennbar).
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let reach = (su.length() * (u1 - u0)).min(sv.length() * (v1 - v0));
    let regular = reach >= POLE_TANGENT_RATIO * scale;
    if !regular {
        return Curvature::nan();
    }
    from_derivatives(su, sv, s[2][0], s[1][1], s[0][2])
}

/// Anteil des Wegs zur Bereichsmitte, um den die Grenzwert-Regel der Krümmung an einem
/// entarteten Punkt verschiebt (Ring im Kernel, Auswertestelle im Shader). Klein genug für den
/// Grenzwert, groß genug, dass `f32` im Shader dort noch rechnen kann (Kugel R 5 am Pol: bei
/// 1e-4 Krümmung um ein Vielfaches daneben, bei 1e-3 um 10 %, bei 1e-2 unter 0,5 %). Steht
/// gleichlautend als `LIMIT_STEP` in `planora_render::analysis` und `surface_eval.wgsl`.
pub const LIMIT_STEP: f64 = 1e-2;

/// Punkte des Rings um einen entarteten Punkt (Grenzwert-Regel).
const LIMIT_RING: usize = 8;

/// Größter Winkel (rad) einer Ring-Normale zur mittleren Normale; größere Abweichungen sind
/// Ausreißer. Laufen mehr als die Hälfte auseinander (Kegelspitze), gibt es keinen Grenzwert.
/// Der Shader prüft mit derselben Schwelle zwei Punkte der Pollinie gegeneinander (steht
/// gleichlautend als `LIMIT_NORMAL_SPREAD` in `planora_render::analysis` und
/// `surface_eval.wgsl`).
pub const LIMIT_NORMAL_SPREAD: f64 = 1e-3;

/// Größte relative Abweichung einer Ring-Krümmung vom Median (bezogen auf den größeren Betrag
/// der Mediane); größere sind Ausreißer.
const LIMIT_CURVATURE_SPREAD: f64 = 1e-2;

/// Welche Tangente am entarteten NURBS-Punkt `(u, v)` zusammenfällt: `Some(true)` für `S_u`
/// (Pol bei festem `v`), `Some(false)` für `S_v`, `None` bei parallelen, aber endlichen
/// Tangenten. Dieselbe Reichweiten-Regel wie [`nurbs_curvature_of`].
fn collapsed_u(d: &NurbsSurfaceData, su: DVec3, sv: DVec3) -> Option<bool> {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let limit = POLE_TANGENT_RATIO * pole_scale(d);
    let (ru, rv) = (su.length() * (u1 - u0), sv.length() * (v1 - v0));
    match (ru < limit, rv < limit) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        (true, true) => Some(ru <= rv),
        (false, false) => None,
    }
}

/// Ist der NURBS-Punkt `(u, v)` regulär (Pol- und Winkeltest wie [`nurbs_curvature_of`])?
fn nurbs_regular(d: &NurbsSurfaceData, su: DVec3, sv: DVec3) -> bool {
    collapsed_u(d, su, sv).is_none()
        && su.cross(sv).length() > DEGENERATE_SIN * su.length() * sv.length()
}

/// Ring der Parameter um den entarteten Punkt `(u, v)`. Fällt `S_u` zusammen (Pol bei festem
/// `v`), laufen die Punkte über den ganzen `u`-Bereich, um [`LIMIT_STEP`] des Wegs zur
/// Bereichsmitte in `v` verschoben (entsprechend für `S_v`). Sonst ein kleiner Kreis um den
/// Punkt, in den Bereich geklemmt.
fn limit_ring(d: &NurbsSurfaceData, u: f64, v: f64, collapsed: Option<bool>) -> Vec<(f64, f64)> {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (uc, vc) = (0.5 * (u0 + u1), 0.5 * (v0 + v1));
    let at = |a: f64, b: f64, j: usize| a + (b - a) * (j as f64 + 0.5) / LIMIT_RING as f64;
    (0..LIMIT_RING)
        .map(|j| match collapsed {
            Some(true) => (at(u0, u1, j), v + (vc - v) * LIMIT_STEP),
            Some(false) => (u + (uc - u) * LIMIT_STEP, at(v0, v1, j)),
            None => {
                let a = TAU * j as f64 / LIMIT_RING as f64;
                (
                    (u + LIMIT_STEP * (u1 - u0) * a.cos()).clamp(u0, u1),
                    (v + LIMIT_STEP * (v1 - v0) * a.sin()).clamp(v0, v1),
                )
            }
        })
        .collect()
}

/// Mittel der Einheitsvektoren `ns` ohne Ausreißer (Winkel zur Mitte über
/// [`LIMIT_NORMAL_SPREAD`]); `None`, wenn nicht mehr als die Hälfte übrig bleibt.
fn limit_mean(ns: &[DVec3]) -> Option<DVec3> {
    let mean = ns.iter().copied().sum::<DVec3>().normalize_or_zero();
    if mean == DVec3::ZERO {
        return None;
    }
    let keep: Vec<DVec3> = ns
        .iter()
        .copied()
        .filter(|n| n.cross(mean).length() <= LIMIT_NORMAL_SPREAD && n.dot(mean) > 0.0)
        .collect();
    if 2 * keep.len() <= ns.len() {
        return None;
    }
    let m = keep.iter().copied().sum::<DVec3>().normalize_or_zero();
    (m != DVec3::ZERO).then_some(m)
}

/// Grenz-Normale einer NURBS-Fläche am entarteten Punkt `(u, v)`. Fällt `S_u` zusammen, ist
/// `S_u(u, v + t) ≈ t · S_uv`, die Normale also `±(S_uv × S_v)` (Vorzeichen der Richtung in
/// den Bereich hinein); je Ringpunkt über den ganzen `u`-Bereich, dann gemittelt mit
/// Ausreißerprüfung. Sonst Mittel der Normalen auf einem kleinen Kreis um den Punkt.
fn nurbs_limit_normal(d: &NurbsSurfaceData, u: f64, v: f64) -> Option<DVec3> {
    let s = d.surface().derivs(u, v, 2);
    let collapsed = collapsed_u(d, s[1][0], s[0][1]);
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let ns: Vec<DVec3> = match collapsed {
        Some(along_u) => {
            // Richtung in den Bereich hinein (zur Mitte).
            let t = if along_u {
                (0.5 * (v0 + v1) - v).signum()
            } else {
                (0.5 * (u0 + u1) - u).signum()
            };
            limit_ring(d, u, v, collapsed)
                .into_iter()
                .map(|(a, b)| {
                    // Auf der entarteten Linie selbst: `v` (bzw. `u`) bleibt.
                    let (a, b) = if along_u { (a, v) } else { (u, b) };
                    let e = d.surface().derivs(a, b, 2);
                    let n = if along_u {
                        e[1][1].cross(e[0][1])
                    } else {
                        e[1][0].cross(e[1][1])
                    };
                    (n * t).normalize_or_zero()
                })
                .filter(|n| *n != DVec3::ZERO)
                .collect()
        }
        None => limit_ring(d, u, v, None)
            .into_iter()
            .map(|(a, b)| d.surface().normal(a, b))
            .filter(|n| *n != DVec3::ZERO)
            .collect(),
    };
    if ns.is_empty() {
        return None;
    }
    limit_mean(&ns)
}

/// Grenz-Krümmung einer NURBS-Fläche am entarteten Punkt `(u, v)`: Krümmungen auf dem Ring
/// [`limit_ring`] (ohne Pol-Test, in `f64` dort regulär), Ausreißer gegen den Median verworfen,
/// der Rest gemittelt. Kein Grenzwert der Normale (Kegelspitze) → [`Curvature::nan`].
fn nurbs_limit_curvature(d: &NurbsSurfaceData, u: f64, v: f64) -> Curvature {
    if nurbs_limit_normal(d, u, v).is_none() {
        return Curvature::nan();
    }
    let s = d.surface().derivs(u, v, 1);
    let collapsed = collapsed_u(d, s[1][0], s[0][1]);
    let ring: Vec<Curvature> = limit_ring(d, u, v, collapsed)
        .into_iter()
        .map(|(a, b)| {
            let e = d.surface().derivs(a, b, 2);
            from_derivatives(e[1][0], e[0][1], e[2][0], e[1][1], e[0][2])
        })
        .filter(Curvature::is_finite)
        .collect();
    if ring.is_empty() {
        return Curvature::nan();
    }
    let median = |f: fn(&Curvature) -> f64| {
        let mut xs: Vec<f64> = ring.iter().map(f).collect();
        xs.sort_by(f64::total_cmp);
        xs[xs.len() / 2]
    };
    let (m1, m2) = (median(|c| c.k1), median(|c| c.k2));
    let tol = LIMIT_CURVATURE_SPREAD * m1.abs().max(m2.abs());
    let keep: Vec<&Curvature> = ring
        .iter()
        .filter(|c| (c.k1 - m1).abs() <= tol && (c.k2 - m2).abs() <= tol)
        .collect();
    if 2 * keep.len() <= ring.len() {
        return Curvature::nan();
    }
    let n = keep.len() as f64;
    let k1 = keep.iter().map(|c| c.k1).sum::<f64>() / n;
    let k2 = keep.iter().map(|c| c.k2).sum::<f64>() / n;
    Curvature::from_principal(k1, keep[0].d1, k2, keep[0].d2)
}

/// Natürliche Einheitsnormale bei `(u, v)`, an einem entarteten Punkt der Grenzwert aus der
/// Nachbarschaft (NURBS-Pol: [`nurbs_limit_normal`]). Kegelspitze und Torus auf der Achse: die
/// Normalen laufen auseinander, kein Grenzwert (`None`).
pub fn limit_normal(surface: &Surface, u: f64, v: f64) -> Option<DVec3> {
    match surface {
        Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. } => {
            let rho = radius + slope * v;
            let regular = rho.abs() > APEX_RATIO * radius.abs().max(1.0);
            regular.then(|| surface.normal(u, v))
        }
        Surface::Torus { major, minor, .. } => {
            (!torus_on_axis(*major, *minor, v)).then(|| surface.normal(u, v))
        }
        Surface::Nurbs(d) => {
            let (u, v) = d.wrap(u, v);
            let s = d.surface().derivs(u, v, 1);
            if nurbs_regular(d, s[1][0], s[0][1]) {
                let n = s[1][0].cross(s[0][1]).normalize_or_zero();
                return (n != DVec3::ZERO).then_some(n);
            }
            nurbs_limit_normal(d, u, v)
        }
        _ => Some(surface.normal(u, v)),
    }
}

/// Krümmung bei `(u, v)` wie [`Surface::curvature`], an einem entarteten Punkt mit eindeutigem
/// Grenzwert (NURBS-Pol) der Grenzwert aus der Nachbarschaft; sonst (Kegelspitze, Torus auf der
/// Achse) [`Curvature::nan`].
pub fn limit_curvature(surface: &Surface, u: f64, v: f64) -> Curvature {
    surface.curvature(u, v)
}

impl Surface {
    /// Krümmung bei `(u, v)` bezogen auf die natürliche Normale (konvex positiv). Analytische
    /// Flächen geschlossen, NURBS aus den Ableitungen bis zur zweiten Ordnung. Am NURBS-Pol der
    /// Grenzwert aus der Nachbarschaft ([`limit_curvature`]); an entarteten Stellen ohne
    /// Grenzwert (Kegelspitze, auch als NURBS, Torus auf der Achse) sind die Krümmungen NaN.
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
                // Spindel-/Horntorus: Auf der Achse verschwindet der Nenner, der Punkt ist
                // entartet wie eine Kegelspitze.
                if torus_on_axis(*major, *minor, v) {
                    return Curvature::nan();
                }
                let n = radial(frame, u) * v.cos() + frame.z * v.sin();
                let tube = around(frame, u).cross(n);
                Curvature::from_principal(
                    1.0 / minor,
                    tube,
                    v.cos() / (major + minor * v.cos()),
                    around(frame, u),
                )
            }
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => EllipticShape::cylinder(frame, *major, *minor).curvature(u, v),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => {
                let rho = radius + slope * v;
                let regular = rho.abs() > APEX_RATIO * radius.abs().max(1.0);
                if !regular {
                    return Curvature::nan();
                }
                EllipticShape::cone(frame, *radius, *slope, *ratio).curvature(u, v)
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

/// Rasterweite der NURBS-Suche nach dem kleinsten Radius: `MIN_RADIUS_GRID` × `MIN_RADIUS_GRID`
/// Punkte über dem Parameterbereich der Fläche.
pub const MIN_RADIUS_GRID: usize = 64;

/// Höchstzahl der Auswertungen der Mustersuche je Startwert.
pub const MIN_RADIUS_REFINE_EVALS: usize = 60;

/// Abtastpunkte je Randkante beim Kegel.
pub const EDGE_SAMPLES: usize = 64;

/// Größte Krümmung (1/mm), bei der eine Fläche als eben gilt.
pub const FLAT_CURVATURE: f64 = 1e-9;

/// Prüfstellen (Anteile des Kantenbereichs) für scharfe Kanten.
pub const SHARP_EDGE_PROBES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// Höchstzahl der verfeinerten Rasterstartwerte (lokale Maxima der Rasterkrümmung).
const RASTER_STARTS: usize = 32;

/// Höchstzahl der verfeinerten Netz-Startwerte (die mit der größten Krümmung).
const SEED_STARTS: usize = 64;

/// Schritte des Goldenen Schnitts um den besten Abtastpunkt einer Kegelkante.
const GOLDEN_STEPS: usize = 40;

/// Mustersuche endet, wenn der Schritt unter `REFINE_STOP · Spanne` fällt.
const REFINE_STOP: f64 = 1e-9;

/// Was an der Stelle des kleinsten Radius gefunden wurde.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MinRadiusHit {
    /// Krümmungsradius in mm (konvex und konkav gleich gezählt).
    Radius(f64),
    /// Spitze ohne Krümmungsradius (Kegelspitze): Sie gilt wie eine scharfe Kante, gewinnt über
    /// mehrere Flächen nicht gegen einen echten Radius, wird aber gemeldet, wenn es keinen gibt.
    Sharp,
}

/// Kleinster Krümmungsradius einer Fläche oder eines Körpers mit der Stelle, an der er liegt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinRadius {
    pub hit: MinRadiusHit,
    pub face: Id<Face>,
    pub point: DVec3,
}

impl MinRadius {
    /// Radius in mm; `None` bei einer Spitze.
    pub fn radius(&self) -> Option<f64> {
        match self.hit {
            MinRadiusHit::Radius(r) => Some(r),
            MinRadiusHit::Sharp => None,
        }
    }

    /// Schlägt `self` das bisher beste Ergebnis `best`? Ein echter Radius schlägt eine Spitze,
    /// unter Radien gewinnt der kleinere, unter Spitzen bleibt die erste.
    fn beats(&self, best: &MinRadius) -> bool {
        match (self.hit, best.hit) {
            (MinRadiusHit::Radius(a), MinRadiusHit::Radius(b)) => a < b,
            (MinRadiusHit::Radius(_), MinRadiusHit::Sharp) => true,
            (MinRadiusHit::Sharp, _) => false,
        }
    }
}

/// Spindeltorus (auch Horntorus): Das Rohr reicht bis an die Achse oder über sie hinaus
/// (`|minor| ≥ |major|`). Dort, wo `major + minor·cos v` verschwindet, ist die Fläche entartet.
pub fn spindle_torus(major: f64, minor: f64) -> bool {
    minor.abs() >= major.abs()
}

/// Liegt der Torus-Parameter `v` auf der Achse, also
/// `|major + minor·cos v| ≤ DEGENERATE_SIN · (|major| + |minor|)`? Dort gehört der Punkt zu allen
/// `u`, die Krümmung ist entartet (dieselbe Regel wie im Shader, `surface_eval.wgsl`). Beim
/// Ringtorus nie. Der Vergleich ist so geschrieben, dass NaN ebenfalls entartet.
pub fn torus_on_axis(major: f64, minor: f64, v: f64) -> bool {
    let w = major + minor * v.cos();
    let regular = w.abs() > DEGENERATE_SIN * (major.abs() + minor.abs());
    !regular
}

/// Die Berechnung wurde über `cancel()` abgebrochen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

/// Kleinster Radius eines Körpers: Minimum über alle Flächen. `seeds` sind je Fläche die
/// Netzpunkte `(u, v)` (nur für NURBS genutzt, NURBS-Parameter unverschoben). Eine Spitze
/// ([`MinRadiusHit::Sharp`]) zählt wie eine scharfe Kante: Sie gewinnt nicht gegen einen echten
/// Radius, wird aber gemeldet, wenn es keinen gibt. `Ok(None)`: alle Flächen sind eben.
pub fn min_radius(
    solid: &Solid,
    seeds: &[(Id<Face>, Vec<DVec2>)],
    cancel: &dyn Fn() -> bool,
) -> Result<Option<MinRadius>, Cancelled> {
    let mut best: Option<MinRadius> = None;
    for (id, _) in solid.faces.iter() {
        let face_seeds = seeds
            .iter()
            .find(|(f, _)| *f == id)
            .map_or(&[][..], |(_, s)| s.as_slice());
        if let Some(r) = face_min_radius(solid, id, face_seeds, cancel)?
            && best.is_none_or(|b| r.beats(&b))
        {
            best = Some(r);
        }
    }
    Ok(best)
}

/// Kleinster Radius einer Fläche, nur innerhalb der begrenzten Fläche (Rand zählt mit).
/// Ebene: keiner; Zylinder und Kugel: Radius; Torus: geschlossen über die `v`-Werte der Fläche
/// (aus den Randkanten); Kegel und elliptische Flächen: über die Randkanten, die Spitze als
/// [`MinRadiusHit::Sharp`];
/// NURBS: Raster und Netz-Startwerte `seeds`, danach Mustersuche als Startwert der Schrankensuche
/// ([`crate::curvature_bound`]): Der wahre kleinste Radius liegt höchstens `BOUND_REL` (1 %)
/// unter dem gemeldeten (oder die Suche hat `BOUND_MAX_CELLS` erreicht). `Ok(None)`: die Fläche
/// ist eben (`max|k| ≤ FLAT_CURVATURE`).
pub fn face_min_radius(
    solid: &Solid,
    face: Id<Face>,
    seeds: &[DVec2],
    cancel: &dyn Fn() -> bool,
) -> Result<Option<MinRadius>, Cancelled> {
    if cancel() {
        return Err(Cancelled);
    }
    let f = &solid.faces[face];
    let geom = face_geom(solid, face);
    let radius = |found: Option<(f64, DVec3)>| found.map(|(r, p)| (MinRadiusHit::Radius(r), p));
    let found = match &f.surface {
        Surface::Plane { .. } => None,
        Surface::Cylinder { radius, .. } | Surface::Sphere { radius, .. } => {
            Some((MinRadiusHit::Radius(radius.abs()), any_point(&geom)))
        }
        Surface::Torus { major, minor, .. } => {
            radius(Some(torus_min_radius(f, *major, *minor, &geom)))
        }
        Surface::Cone { radius, slope, .. } => cone_min_radius(&geom, *radius, *slope),
        Surface::EllipticCylinder { .. } | Surface::EllipticCone { .. } => {
            elliptic_min_radius(&geom)
        }
        Surface::Nurbs(d) => {
            let found = nurbs_max(&geom, d, seeds, BOUND_REL, BOUND_MAX_CELLS, cancel)?;
            radius(found.map(|b| (1.0 / b.value, f.surface.point(b.at.0, b.at.1))))
        }
    };
    Ok(found
        .filter(|(hit, _)| match hit {
            MinRadiusHit::Radius(r) => 1.0 / r > FLAT_CURVATURE,
            MinRadiusHit::Sharp => true,
        })
        .map(|(hit, point)| MinRadius { hit, face, point }))
}

/// Irgendein Punkt der Fläche (Anfang der ersten Randkante).
fn any_point(geom: &FaceGeom) -> DVec3 {
    geom.loops
        .iter()
        .flatten()
        .next()
        .map_or_else(|| geom.surface.point(0.0, 0.0), |s| s.at(0.0))
}

/// Liegt `c + k·TAU` für ein ganzes `k` in `[lo, hi]`?
fn angle_in(c: f64, lo: f64, hi: f64) -> bool {
    c + TAU * ((lo - c) / TAU).ceil() <= hi
}

/// Torus: `min(|minor|, 1/max|k_u|)` mit `k_u = cos v/(major + minor·cos v)`. `k_u` ist in
/// `cos v` monoton, also liegt das Maximum bei `cos v = ±1` (wenn 0 bzw. π auf der Fläche liegt)
/// oder auf dem Rand der Fläche. Die Kandidaten kommen aus den echten Randkanten (je Kante
/// `EDGE_SAMPLES` Punkte, `(u, v)` aus der Projektion) und aus 0 und π, wenn ein Punkt
/// `(u, 0)` bzw. `(u, π)` laut Enthaltensein-Test auf der Fläche liegt. Ohne Kanten (Volltorus
/// ohne Rand) gilt `patch`. Punkte auf der Achse (Spindeltorus, [`torus_on_axis`]) sind entartet
/// und zählen nicht.
fn torus_min_radius(f: &Face, major: f64, minor: f64, geom: &FaceGeom) -> (f64, DVec3) {
    let candidates = torus_edge_candidates(geom).unwrap_or_else(|| torus_patch_candidates(f));
    let k_u = |v: f64| (v.cos() / (major + minor * v.cos())).abs();
    let best = candidates
        .into_iter()
        .filter(|&(_, v)| !torus_on_axis(major, minor, v))
        .map(|(u, v)| (k_u(v), u, v))
        .filter(|(k, _, _)| k.is_finite())
        .max_by(|a, b| a.0.total_cmp(&b.0));
    match best {
        Some((k, u, v)) if minor.abs() > 1.0 / k => (1.0 / k, f.surface.point(u, v)),
        _ => (minor.abs(), any_point(geom)),
    }
}

/// `(u, v)`-Kandidaten aus `patch`: Enden des v-Bereichs, dazu 0 und π, wenn sie darin liegen;
/// `u` ist die Mitte des u-Bereichs.
fn torus_patch_candidates(f: &Face) -> Vec<(f64, f64)> {
    let (u_mid, vs) = match f.patch {
        Some(p) if p.v1 - p.v0 < TAU => {
            let mut c = vec![p.v0, p.v1];
            for a in [0.0, std::f64::consts::PI] {
                if angle_in(a, p.v0, p.v1) {
                    c.push(a);
                }
            }
            (0.5 * (p.u0 + p.u1), c)
        }
        Some(p) => (0.5 * (p.u0 + p.u1), vec![0.0, std::f64::consts::PI]),
        None => (0.0, vec![0.0, std::f64::consts::PI]),
    };
    vs.into_iter().map(|v| (u_mid, v)).collect()
}

/// `(u, v)`-Kandidaten aus den Randkanten der Fläche; `None` ohne Kanten.
fn torus_edge_candidates(geom: &FaceGeom) -> Option<Vec<(f64, f64)>> {
    let segs: Vec<_> = geom.loops.iter().flatten().collect();
    if segs.is_empty() {
        return None;
    }
    let mut c: Vec<(f64, f64)> = Vec::with_capacity(segs.len() * (EDGE_SAMPLES + 1) + 2);
    for s in &segs {
        for k in 0..=EDGE_SAMPLES {
            c.push(geom.surface.project(s.at(k as f64 / EDGE_SAMPLES as f64)));
        }
    }
    // Äquatoren v = 0 und v = π: auf der Fläche, wenn ein Punkt darauf innerhalb liegt. Geprüft
    // werden die u-Werte der Randpunkte und ein gleichmäßiges Raster.
    let polys = face_polys(geom);
    let tol = Tolerance::default();
    let mut us: Vec<f64> = c.iter().map(|&(u, _)| u).collect();
    us.extend((0..EDGE_SAMPLES).map(|i| TAU * i as f64 / EDGE_SAMPLES as f64));
    for a in [0.0, std::f64::consts::PI] {
        let on_face = us.iter().copied().find(|&u| {
            winding_containment(geom, &polys, (u, a)) == Containment::Inside
                || on_face_boundary(geom, geom.surface.point(u, a), &tol)
        });
        if let Some(u) = on_face {
            c.push((u, a));
        }
    }
    Some(c)
}

/// Kegel: Radius `|ρ|·sqrt(1 + slope²)` mit `ρ = radius + slope·v`; wächst linear entlang der
/// Achse, also liegt das Minimum auf dem Rand. Je Randkante `EDGE_SAMPLES` Punkte, um den besten
/// Punkt Goldener Schnitt. Liegt das Minimum an der Spitze (`|ρ| ≤ APEX_RATIO · max(|radius|, 1)`,
/// dieselbe Schwelle wie [`Surface::curvature`]), ist das Ergebnis [`MinRadiusHit::Sharp`].
fn cone_min_radius(geom: &FaceGeom, radius: f64, slope: f64) -> Option<(MinRadiusHit, DVec3)> {
    let sec = (1.0 + slope * slope).sqrt();
    let at = |s: &crate::boolean::Seg, t: f64| {
        let p = s.at(t);
        let (_, v) = geom.surface.project(p);
        ((radius + slope * v).abs() * sec, p)
    };
    let mut best: Option<(f64, usize, f64)> = None;
    let segs: Vec<_> = geom.loops.iter().flatten().collect();
    for (i, s) in segs.iter().enumerate() {
        for k in 0..=EDGE_SAMPLES {
            let t = k as f64 / EDGE_SAMPLES as f64;
            let (r, _) = at(s, t);
            if r.is_finite() && best.is_none_or(|b| r < b.0) {
                best = Some((r, i, t));
            }
        }
    }
    let (_, i, t) = best?;
    let s = segs[i];
    let h = 1.0 / EDGE_SAMPLES as f64;
    let (mut a, mut b) = ((t - h).max(0.0), (t + h).min(1.0));
    let g = 0.5 * (5f64.sqrt() - 1.0);
    for _ in 0..GOLDEN_STEPS {
        let (x1, x2) = (b - g * (b - a), a + g * (b - a));
        if at(s, x1).0 <= at(s, x2).0 {
            b = x2;
        } else {
            a = x1;
        }
    }
    // Bester Punkt: Abtastwert oder Ergebnis des Goldenen Schnitts, je nachdem was kleiner ist.
    let (r, p) = [at(s, t), at(s, 0.5 * (a + b))]
        .into_iter()
        .filter(|(r, _)| r.is_finite())
        .min_by(|x, y| x.0.total_cmp(&y.0))?;
    let apex = r / sec <= APEX_RATIO * radius.abs().max(1.0);
    Some((
        if apex {
            MinRadiusHit::Sharp
        } else {
            MinRadiusHit::Radius(r)
        },
        p,
    ))
}

/// Elliptischer Zylinder und Kegel: Entlang jeder Mantellinie ist der Radius fest (Zylinder)
/// oder wächst mit dem Abstand von der Spitze, also liegt das Minimum auf dem Rand. Je Randkante
/// `EDGE_SAMPLES` Punkte und um den besten Goldener Schnitt, denn bei schlanken Ellipsen ist der
/// Scheitel viel schmaler als der Probenabstand. An der Spitze wie [`cone_min_radius`].
fn elliptic_min_radius(geom: &FaceGeom) -> Option<(MinRadiusHit, DVec3)> {
    let at = |s: &crate::boolean::Seg, t: f64| {
        let p = s.at(t);
        let (u, v) = geom.surface.project(p);
        let k = geom.surface.curvature(u, v);
        // NaN nur in der Spitze: Radius 0.
        let r = if k.is_finite() {
            1.0 / k.max_abs()
        } else {
            0.0
        };
        (r, p)
    };
    let less = |x: &(f64, DVec3), y: &(f64, DVec3)| x.0.total_cmp(&y.0);
    let (r, p) = geom
        .loops
        .iter()
        .flatten()
        .filter_map(|s| {
            let t = |k: usize| k as f64 / EDGE_SAMPLES as f64;
            let k = (0..=EDGE_SAMPLES).min_by(|&i, &j| less(&at(s, t(i)), &at(s, t(j))))?;
            let (mut a, mut b) = (t(k.saturating_sub(1)), t((k + 1).min(EDGE_SAMPLES)));
            let g = 0.5 * (5f64.sqrt() - 1.0);
            for _ in 0..GOLDEN_STEPS {
                let (x1, x2) = (b - g * (b - a), a + g * (b - a));
                if at(s, x1).0 <= at(s, x2).0 {
                    b = x2;
                } else {
                    a = x1;
                }
            }
            [at(s, t(k)), at(s, 0.5 * (a + b))].into_iter().min_by(less)
        })
        .min_by(less)?;
    let hit = if r > 0.0 {
        MinRadiusHit::Radius(r)
    } else {
        MinRadiusHit::Sharp
    };
    Some((hit, p))
}

/// Suche des kleinsten Radius auf einer NURBS-Fläche: größtes `max(|k1|, |k2|)` innerhalb der
/// Fläche. Die Rastersuche liefert den Startwert der Schrankensuche
/// ([`crate::curvature_bound`]).
pub(crate) struct NurbsSearch<'a> {
    pub(crate) surface: &'a Surface,
    pub(crate) data: &'a NurbsSurfaceData,
    pub(crate) geom: &'a FaceGeom,
    pub(crate) polys: Vec<Vec<DVec2>>,
    tol: Tolerance,
    /// Suchbereich: `face.patch` bzw. der Flächenbereich.
    pub(crate) lo: DVec2,
    pub(crate) hi: DVec2,
    /// Bisher größte Krümmung innerhalb der Fläche und ihre Stelle.
    pub(crate) best: Option<(f64, DVec2)>,
}

impl<'a> NurbsSearch<'a> {
    /// Suche auf der NURBS-Fläche `data` von `geom` (`geom.surface` ist `Surface::Nurbs(data)`).
    pub(crate) fn new(data: &'a NurbsSurfaceData, geom: &'a FaceGeom) -> Self {
        let ((u0, u1), (v0, v1)) = data.surface().domain();
        let (lo, hi) = match geom.domain {
            Some(p) => (DVec2::new(p.u0, p.v0), DVec2::new(p.u1, p.v1)),
            None => (DVec2::new(u0, v0), DVec2::new(u1, v1)),
        };
        let polys = face_polys(geom);
        NurbsSearch {
            surface: &geom.surface,
            data,
            geom,
            polys,
            tol: Tolerance::default(),
            lo,
            hi,
            best: None,
        }
    }

    /// Krümmungsbetrag bei `uv` (geschlossene Richtungen gefaltet); `None` außerhalb des
    /// Flächenbereichs oder an entarteten Stellen.
    fn value(&self, uv: DVec2) -> Option<(DVec2, f64)> {
        let (u, v) = self.data.wrap(uv.x, uv.y);
        let ((u0, u1), (v0, v1)) = self.data.surface().domain();
        if !(u0..=u1).contains(&u) || !(v0..=v1).contains(&v) {
            return None;
        }
        let c = self.surface.curvature(u, v);
        c.is_finite().then(|| (DVec2::new(u, v), c.max_abs()))
    }

    /// Zählt der Punkt (innerhalb der Fläche oder auf ihrem Rand)? Grob über die Windungszahl;
    /// die genaue Randprüfung nur, wenn der Wert den bisher besten schlägt. Merkt den besten.
    fn counts(&mut self, uv: DVec2, k: f64) -> bool {
        let beats = self.best.is_none_or(|b| k > b.0);
        let inside = winding_containment(self.geom, &self.polys, (uv.x, uv.y))
            == Containment::Inside
            || (beats && on_face_boundary(self.geom, self.surface.point(uv.x, uv.y), &self.tol));
        if inside && beats {
            self.best = Some((k, uv));
        }
        inside
    }

    /// Wert bei `uv`, wenn der Punkt zählt; zählt die Auswertung mit.
    fn probe(&mut self, uv: DVec2, evals: &mut usize) -> Option<(DVec2, f64)> {
        *evals += 1;
        let (uv, k) = self.value(uv)?;
        self.counts(uv, k).then_some((uv, k))
    }

    /// Erkundung um `(x, f)`: je Achse `+h`, sonst `−h`, wenn besser.
    fn explore(
        &mut self,
        (mut x, mut f): (DVec2, f64),
        h: DVec2,
        evals: &mut usize,
    ) -> (DVec2, f64) {
        for step in [DVec2::new(h.x, 0.0), DVec2::new(0.0, h.y)] {
            for cand in [x + step, x - step] {
                if *evals >= MIN_RADIUS_REFINE_EVALS {
                    return (x, f);
                }
                if let Some((c, g)) = self.probe(cand, evals)
                    && g > f
                {
                    (x, f) = (c, g);
                    break;
                }
            }
        }
        (x, f)
    }

    /// Mustersuche nach Hooke-Jeeves auf `max(|k1|, |k2|)` ab `start`; Startschritt halbe
    /// Rasterweite, Halbieren ohne Verbesserung. Schritte aus der Fläche werden verworfen.
    fn refine(&mut self, start: (DVec2, f64)) {
        let span = self.hi - self.lo;
        let mut h = span * (0.5 / (MIN_RADIUS_GRID - 1) as f64);
        let stop = span * REFINE_STOP;
        let mut evals = 0;
        let mut base = start;
        while evals < MIN_RADIUS_REFINE_EVALS && (h.x >= stop.x || h.y >= stop.y) {
            let mut next = self.explore(base, h, &mut evals);
            if next.1 <= base.1 {
                h *= 0.5;
                continue;
            }
            // Mustersprünge, solange die Erkundung um den Sprungpunkt weiter verbessert.
            loop {
                let jump = next.0 + (next.0 - base.0);
                base = next;
                if evals >= MIN_RADIUS_REFINE_EVALS {
                    return;
                }
                let center = self.probe(jump, &mut evals).unwrap_or(base);
                let tried = self.explore(center, h, &mut evals);
                if tried.1 > base.1 {
                    next = tried;
                } else {
                    break;
                }
            }
        }
    }

    /// Rastersuche mit Startwerten `seeds`, danach Mustersuche; das Ergebnis steht in `best`.
    pub(crate) fn run(
        &mut self,
        seeds: &[DVec2],
        cancel: &dyn Fn() -> bool,
    ) -> Result<(), Cancelled> {
        let mut starts = self.raster_starts(cancel)?;
        let mut seeded: Vec<(DVec2, f64)> = seeds.iter().filter_map(|&uv| self.value(uv)).collect();
        seeded.sort_by(|a, b| b.1.total_cmp(&a.1));
        seeded.truncate(SEED_STARTS);
        starts.extend(seeded);
        starts.sort_by(|a, b| b.1.total_cmp(&a.1));
        for start in starts {
            if cancel() {
                return Err(Cancelled);
            }
            if self.counts(start.0, start.1) {
                self.refine(start);
            }
        }
        if self.best.is_none() {
            // Kein Startwert innerhalb (schmale Fläche): Randpunkte als Startwerte.
            let mut rim: Vec<(DVec2, f64)> = self
                .polys
                .iter()
                .flatten()
                .filter_map(|&uv| self.value(uv))
                .collect();
            rim.sort_by(|a, b| b.1.total_cmp(&a.1));
            for start in rim {
                if cancel() {
                    return Err(Cancelled);
                }
                if self.counts(start.0, start.1) {
                    self.refine(start);
                    break;
                }
            }
        }
        Ok(())
    }

    /// Lokale Maxima der Krümmung auf dem Raster (nur Punkte innerhalb), die größten zuerst,
    /// höchstens `RASTER_STARTS`.
    fn raster_starts(&mut self, cancel: &dyn Fn() -> bool) -> Result<Vec<(DVec2, f64)>, Cancelled> {
        let n = MIN_RADIUS_GRID;
        let span = self.hi - self.lo;
        let mut grid: Vec<Option<(DVec2, f64)>> = Vec::with_capacity(n * n);
        for i in 0..n {
            if cancel() {
                return Err(Cancelled);
            }
            for j in 0..n {
                let uv = self.lo
                    + DVec2::new(
                        span.x * i as f64 / (n - 1) as f64,
                        span.y * j as f64 / (n - 1) as f64,
                    );
                let inside = self.value(uv).filter(|(uv, _)| {
                    winding_containment(self.geom, &self.polys, (uv.x, uv.y)) == Containment::Inside
                });
                grid.push(inside);
            }
        }
        let at = |i: isize, j: isize| -> Option<(DVec2, f64)> {
            if i < 0 || j < 0 || i >= n as isize || j >= n as isize {
                return None;
            }
            grid[i as usize * n + j as usize]
        };
        let mut maxima = Vec::new();
        for i in 0..n as isize {
            for j in 0..n as isize {
                let Some(here) = at(i, j) else { continue };
                let peak = (-1..=1)
                    .flat_map(|di| (-1..=1).map(move |dj| (di, dj)))
                    .filter_map(|(di, dj)| at(i + di, j + dj))
                    .all(|(_, k)| k <= here.1);
                if peak {
                    maxima.push(here);
                }
            }
        }
        maxima.sort_by(|a, b| b.1.total_cmp(&a.1));
        maxima.truncate(RASTER_STARTS);
        Ok(maxima)
    }
}

/// Scharfe Kanten: An mindestens einer Stelle von `SHARP_EDGE_PROBES` weichen die Außennormalen
/// der beiden Nachbarflächen um mehr als `CHAIN_ANGLE` ab. Kanten mit ≠ 2 Nutzungen und Nähte
/// (beide Seiten dieselbe Fläche) sind nie scharf; Klemmkanten (gerade Zahl ≥ 4 Nutzungen
/// durch mindestens drei verschiedene Flächen, TP 5a) sind immer scharf: Dort stoßen
/// Körperteile zusammen. Aufsteigend nach Kennung. `cancel` wird je
/// Kante gefragt; liefert es `true`, endet die Suche mit [`Cancelled`].
pub fn sharp_edges(solid: &Solid, cancel: &dyn Fn() -> bool) -> Result<Vec<Id<Edge>>, Cancelled> {
    // Die Nutzungen aller Kanten einmal vorab (ein Lauf über alle Halbkanten) statt `edge_uses`
    // je Kante: das wäre O(Kanten · Halbkanten). Dieselbe Reihenfolge wie `edge_uses`.
    let mut uses_of: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    for (fid, f) in solid.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                uses_of.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let mut out: Vec<Id<Edge>> = Vec::new();
    for (id, e) in solid.edges.iter() {
        if cancel() {
            return Err(Cancelled);
        }
        let Some(uses) = uses_of.get(&id) else {
            continue;
        };
        if uses.len() >= 4 && uses.len() % 2 == 0 {
            let mut distinct = uses.clone();
            distinct.sort();
            distinct.dedup();
            if distinct.len() >= 3 {
                out.push(id);
            }
            // Weniger als drei Flächen oder ungerade Nutzung (≥ 3): nie scharf (ungültige Körper).
            continue;
        }
        if uses.len() != 2 || uses[0] == uses[1] {
            continue;
        }
        let (fa, fb) = (&solid.faces[uses[0]], &solid.faces[uses[1]]);
        let sharp = SHARP_EDGE_PROBES.iter().any(|&f| {
            let p = e.curve.point(e.t0 + (e.t1 - e.t0) * f);
            outward_normal(fa, p).angle_between(outward_normal(fb, p)) > CHAIN_ANGLE
        });
        if sharp {
            out.push(id);
        }
    }
    out.sort();
    Ok(out)
}
