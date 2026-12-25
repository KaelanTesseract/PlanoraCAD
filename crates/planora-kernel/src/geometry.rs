use crate::elliptic::EllipticShape;
use crate::error::KernelError;
use crate::nurbs_surface::NurbsSurfaceData;
use planora_i18n::tr;
use planora_math::nurbs::{NurbsCurve, NurbsSurface, polygon_turning};
use planora_math::{DVec3, Frame, PI, TAU, Tolerance};
use std::cell::Cell;
use std::sync::Arc;

/// Probestellen je Kontrollpunkt bei der Rückrechnung eines Punkts auf eine NURBS-Kurve.
const CURVE_SAMPLES_PER_CONTROL: usize = 16;
/// Zahl der besten örtlichen Probenminima, von denen Newton startet (dazu beide Enden).
const CURVE_NEWTON_STARTS: usize = 3;
/// Höchstzahl Newton-Schritte je Start.
const CURVE_NEWTON_STEPS: usize = 30;
/// Newton endet, wenn der Schritt kleiner als dieser Bruchteil des Parameterbereichs ist.
const CURVE_STEP_RATIO: f64 = 1e-15;

/// Parametrische Kurve. Die Parameterbereiche stehen an der [`Edge`](crate::Edge).
#[derive(Clone, Debug)]
pub enum Curve {
    /// `origin + dir * t`, `dir` hat die Länge 1 (t = Länge entlang der Geraden).
    Line { origin: DVec3, dir: DVec3 },
    /// `origin + radius * (cos t * x + sin t * y)`
    Circle { frame: Frame, radius: f64 },
    /// `origin + major * cos t * x + minor * sin t * y`
    Ellipse {
        frame: Frame,
        major: f64,
        minor: f64,
    },
    /// Freiformkurve; `t` ist der NURBS-Parameter, Bereich = `curve.domain()`. Bei geschlossenen
    /// Kurven werden Parameter außerhalb des Bereichs um die Periode gefaltet.
    Nurbs(Arc<NurbsCurve>),
}

/// Anfang und Ende einer NURBS-Kurve fallen innerhalb der Längentoleranz zusammen.
fn nurbs_closed(c: &NurbsCurve) -> bool {
    c.is_closed(Tolerance::default().linear)
}

/// Rundungsüberhang über ein Bereichsende in Vielfachen von `ε · max(|Ende|, 1)`, der noch als
/// das Ende selbst gilt. `t0 + (t1 − t0)` landet bei `a ≠ 0` leicht ein paar ulp hinter `b`;
/// gefaltet wäre das der Anfang, und bei einer am Anfang geknickten Kurve käme die Tangente von
/// der falschen Seite (Befund 4a, Prüfung M1). Echte Umläufe über die Naht liegen weit darüber.
const END_OVERHANG_ULPS: f64 = 8.0;

/// Faltet `t` bei geschlossenen Kurven in den Bereich (nur außerhalb, damit die Enden selbst
/// erhalten bleiben; ein Überhang von wenigen ulp gilt als das Ende); sonst unverändert (die
/// Auswertung begrenzt dann auf den Bereich).
fn nurbs_param(c: &NurbsCurve, t: f64) -> f64 {
    let (a, b) = c.domain();
    let slack = |e: f64| END_OVERHANG_ULPS * f64::EPSILON * e.abs().max(1.0);
    if t > b && t - b <= slack(b) {
        return b;
    }
    if t < a && a - t <= slack(a) {
        return a;
    }
    if t.is_finite() && (t < a || t > b) && nurbs_closed(c) {
        a + (t - a).rem_euclid(b - a)
    } else {
        t
    }
}

/// Zahl der Abschnitte, in die das Stück `t0 … t1` einer Freiformkurve mindestens zu teilen ist,
/// nach ihrer Struktur statt nach der Breite des Parameterbereichs (der bei NURBS oft nur
/// `[0, 1]` ist): `max(Bézier-Stücke · Grad, 2 · Bézier-Stücke, ⌈Knickwinkel / dtheta⌉)`.
/// Der Knickwinkel ist die Winkelsumme des Kontrollpolygons, anteilig zur Länge des Stücks;
/// die Bézier-Stücke werden für das Stück gezählt (bei geschlossenen Kurven auch über die Naht).
/// Mindestens 1; keine Obergrenze (die setzt der Aufrufer). Nicht endliche Grenzen oder ein
/// nicht positives `dtheta` zählen wie die ganze Kurve bzw. ohne Winkelanteil.
pub fn nurbs_divisions(c: &NurbsCurve, t0: f64, t1: f64, dtheta: f64) -> usize {
    let (d0, d1) = c.domain();
    let width = d1 - d0;
    let knots = c.knots();
    let len = (t1 - t0).abs();
    let (spans, frac) = if !len.is_finite() || len >= width {
        (knots.spans_in(d0, d1), 1.0)
    } else {
        let mut a = t0.min(t1);
        if (a < d0 || a > d1) && nurbs_closed(c) {
            a = d0 + (a - d0).rem_euclid(width);
        }
        let b = a + len;
        let mut s = knots.spans_in(a, b.min(d1));
        if b > d1 && nurbs_closed(c) {
            s += knots.spans_in(d0, d0 + (b - d1));
        }
        (s.max(1), len / width)
    };
    let by_angle = if dtheta > 0.0 {
        let a = (polygon_turning(c.control_points()) * frac / dtheta).ceil();
        if a.is_finite() {
            a.max(0.0) as usize
        } else {
            0
        }
    } else {
        0
    };
    (spans * c.degree()).max(2 * spans).max(by_angle).max(1)
}

/// Newton auf `(C(u) − p) · C'(u) = 0` von `u` aus (begrenzt auf den Bereich); liefert den
/// besten gesehenen Parameter samt Abstandsquadrat.
fn nurbs_newton(c: &NurbsCurve, u: f64, p: DVec3) -> (f64, f64) {
    let (a, b) = c.domain();
    let mut u = u.clamp(a, b);
    let mut best = (u, c.point(u).distance_squared(p));
    for _ in 0..CURVE_NEWTON_STEPS {
        let d = c.derivs(u, 2);
        let r = d[0] - p;
        let f = r.dot(d[1]);
        let df = d[1].length_squared() + r.dot(d[2]);
        if df.is_nan() || df <= 0.0 || !f.is_finite() {
            break;
        }
        let next = (u - f / df).clamp(a, b);
        let dn = c.point(next).distance_squared(p);
        if dn < best.1 {
            best = (next, dn);
        }
        if (next - u).abs() <= CURVE_STEP_RATIO * (b - a) {
            break;
        }
        u = next;
    }
    best
}

/// Parameter des nächsten Kurvenpunkts (grobe Probe, dann Newton von den besten örtlichen
/// Minima und beiden Enden); nicht endliche Punkte ergeben den Anfang des Bereichs.
fn nurbs_closest_param(c: &NurbsCurve, p: DVec3) -> f64 {
    let (a, b) = c.domain();
    if !p.is_finite() {
        return a;
    }
    let n = CURVE_SAMPLES_PER_CONTROL * c.control_points().len();
    let u_at = |i: usize| a + (b - a) * i as f64 / n as f64;
    let d: Vec<f64> = (0..=n)
        .map(|i| c.point(u_at(i)).distance_squared(p))
        .collect();
    let mut minima: Vec<usize> = (0..=n)
        .filter(|&i| (i == 0 || d[i] <= d[i - 1]) && (i == n || d[i] <= d[i + 1]))
        .collect();
    minima.sort_by(|x, y| d[*x].total_cmp(&d[*y]));
    minima
        .iter()
        .take(CURVE_NEWTON_STARTS)
        .map(|i| u_at(*i))
        .chain([a, b])
        .map(|u| nurbs_newton(c, u, p))
        .fold((a, f64::INFINITY), |x, y| if y.1 < x.1 { y } else { x })
        .0
}

/// Ist die Kurve eine Freiformkurve? Das sind NURBS-Kurven, die nicht als exakte
/// Quadrik-Schnittkurve gekennzeichnet sind; für Letztere gilt der analytische Weg (feine
/// Toleranz).
pub fn curve_is_freeform(c: &Curve) -> bool {
    matches!(c, Curve::Nurbs(n) if !n.is_exact_quadric())
}

impl Curve {
    pub fn nurbs(c: NurbsCurve) -> Curve {
        Curve::Nurbs(Arc::new(c))
    }

    /// Periode des Parameters: Kreis und Ellipse `TAU`, geschlossene NURBS-Kurve die Breite des
    /// Parameterbereichs, sonst `None`.
    pub fn period(&self) -> Option<f64> {
        match self {
            Curve::Line { .. } => None,
            Curve::Circle { .. } | Curve::Ellipse { .. } => Some(TAU),
            Curve::Nurbs(c) => nurbs_closed(c).then(|| {
                let (a, b) = c.domain();
                b - a
            }),
        }
    }

    /// Parameterbereich (nur NURBS-Kurven haben einen festen Bereich).
    pub fn domain(&self) -> Option<(f64, f64)> {
        match self {
            Curve::Nurbs(c) => Some(c.domain()),
            _ => None,
        }
    }

    pub fn point(&self, t: f64) -> DVec3 {
        match self {
            Curve::Line { origin, dir } => *origin + *dir * t,
            Curve::Circle { frame, radius } => {
                frame.origin + (frame.x * t.cos() + frame.y * t.sin()) * *radius
            }
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => frame.origin + frame.x * (major * t.cos()) + frame.y * (minor * t.sin()),
            Curve::Nurbs(c) => c.point(nurbs_param(c, t)),
        }
    }
}

/// Rechteckiger Parameterbereich einer gekrümmten Fläche.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvRect {
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
}

/// Analytische Fläche. Die natürliche Normale ist `∂P/∂u × ∂P/∂v`.
#[derive(Clone, Debug)]
pub enum Surface {
    /// `P = origin + u * x + v * y`, Normale `z`.
    Plane { frame: Frame },
    /// `u` = Winkel um `z`, `v` = Höhe entlang `z`.
    Cylinder { frame: Frame, radius: f64 },
    /// `u` = Winkel, `v` = Höhe; Radius an der Stelle `v` ist `radius + slope * v`.
    Cone {
        frame: Frame,
        radius: f64,
        slope: f64,
    },
    /// `u` = Länge, `v` = Breite in [-π/2, π/2].
    Sphere { frame: Frame, radius: f64 },
    /// `u` = Winkel um `z`, `v` = Winkel um das Rohr.
    Torus {
        frame: Frame,
        major: f64,
        minor: f64,
    },
    /// `P = origin + major * cos u * x + minor * sin u * y + v * z`, immer `major > minor > 0`.
    /// Anlegen über [`Surface::elliptic_cylinder`].
    EllipticCylinder {
        frame: Frame,
        major: f64,
        minor: f64,
    },
    /// `P = origin + (radius + slope * v) * (cos u * x + ratio * sin u * y) + v * z`, immer
    /// `0 < ratio < 1`. Anlegen über [`Surface::elliptic_cone`].
    EllipticCone {
        frame: Frame,
        radius: f64,
        slope: f64,
        ratio: f64,
    },
    /// Freiformfläche; `(u, v)` sind die NURBS-Parameter, Bereich = `surface().domain()`.
    /// Geschlossene Richtungen (Naht wie beim Zylinder) falten Parameter außerhalb des Bereichs.
    Nurbs(Arc<NurbsSurfaceData>),
}

fn radial(frame: &Frame, u: f64) -> DVec3 {
    frame.x * u.cos() + frame.y * u.sin()
}

impl Surface {
    pub fn frame(&self) -> &Frame {
        match self {
            Surface::Plane { frame }
            | Surface::Cylinder { frame, .. }
            | Surface::Cone { frame, .. }
            | Surface::Sphere { frame, .. }
            | Surface::Torus { frame, .. }
            | Surface::EllipticCylinder { frame, .. }
            | Surface::EllipticCone { frame, .. } => frame,
            Surface::Nurbs(d) => d.frame(),
        }
    }

    /// Freiformfläche mit Prüfung der Kennzeichen (siehe [`NurbsSurfaceData::new`]).
    pub fn nurbs(
        surface: NurbsSurface,
        periodic_u: bool,
        periodic_v: bool,
    ) -> Result<Surface, KernelError> {
        Ok(Surface::Nurbs(Arc::new(NurbsSurfaceData::new(
            surface, periodic_u, periodic_v,
        )?)))
    }

    /// Wie [`Surface::project`], mit Startwert (für fortlaufende Punkte einer Schleife). Das
    /// Ergebnis liegt im Parameterbereich (geschlossene Richtungen gefaltet), es wird **nicht**
    /// fortlaufend zum Startwert entfaltet; das macht der Aufrufer. Für analytische Flächen ist
    /// der Startwert ohne Bedeutung.
    pub fn project_near(&self, p: DVec3, hint: (f64, f64)) -> (f64, f64) {
        match self {
            Surface::Nurbs(d) => d.project_near(p, hint),
            _ => self.project(p),
        }
    }

    pub fn point(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Surface::Plane { frame } => frame.origin + frame.x * u + frame.y * v,
            Surface::Cylinder { frame, radius } => {
                frame.origin + radial(frame, u) * *radius + frame.z * v
            }
            Surface::Cone {
                frame,
                radius,
                slope,
            } => frame.origin + radial(frame, u) * (*radius + *slope * v) + frame.z * v,
            Surface::Sphere { frame, radius } => {
                frame.origin + (radial(frame, u) * v.cos() + frame.z * v.sin()) * *radius
            }
            Surface::Torus {
                frame,
                major,
                minor,
            } => {
                frame.origin
                    + radial(frame, u) * (*major + *minor * v.cos())
                    + frame.z * (*minor * v.sin())
            }
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => EllipticShape::cylinder(frame, *major, *minor).point(u, v),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => EllipticShape::cone(frame, *radius, *slope, *ratio).point(u, v),
            Surface::Nurbs(d) => d.point(u, v),
        }
    }

    /// Natürliche Einheitsnormale `∂P/∂u × ∂P/∂v`.
    pub fn normal(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Surface::Plane { frame } => frame.z,
            Surface::Cylinder { frame, .. } => radial(frame, u),
            Surface::Cone { frame, slope, .. } => {
                (radial(frame, u) - frame.z * *slope) / (1.0 + slope * slope).sqrt()
            }
            Surface::Sphere { frame, .. } | Surface::Torus { frame, .. } => {
                radial(frame, u) * v.cos() + frame.z * v.sin()
            }
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => EllipticShape::cylinder(frame, *major, *minor).normal(u, v),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => EllipticShape::cone(frame, *radius, *slope, *ratio).normal(u, v),
            Surface::Nurbs(d) => d.normal(u, v),
        }
    }
}

impl Curve {
    /// Parameter `t` des Kurvenpunkts, der `p` am nächsten liegt (für Punkte auf der Kurve exakt).
    pub fn project(&self, p: DVec3) -> f64 {
        match self {
            Curve::Line { origin, dir } => (p - *origin).dot(*dir),
            Curve::Circle { frame, .. } => {
                let l = frame.to_local(p);
                l.y.atan2(l.x)
            }
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => {
                let l = frame.to_local(p);
                (l.y / minor).atan2(l.x / major)
            }
            Curve::Nurbs(c) => nurbs_closest_param(c, p),
        }
    }

    /// Ableitung nach `t` (nicht normiert).
    pub fn tangent(&self, t: f64) -> DVec3 {
        match self {
            Curve::Line { dir, .. } => *dir,
            Curve::Circle { frame, radius } => (frame.y * t.cos() - frame.x * t.sin()) * *radius,
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => frame.y * (minor * t.cos()) - frame.x * (major * t.sin()),
            Curve::Nurbs(c) => c.tangent(nurbs_param(c, t)),
        }
    }

    /// Zweite Ableitung nach `t` (für die Krümmung, wo sich zwei Kurven berühren).
    pub fn second_derivative(&self, t: f64) -> DVec3 {
        match self {
            Curve::Line { .. } => DVec3::ZERO,
            Curve::Circle { frame, radius } => -(frame.x * t.cos() + frame.y * t.sin()) * *radius,
            Curve::Ellipse {
                frame,
                major,
                minor,
            } => -(frame.x * (major * t.cos()) + frame.y * (minor * t.sin())),
            Curve::Nurbs(c) => c.derivs(nurbs_param(c, t), 2)[2],
        }
    }
}

impl Surface {
    /// Vorzeichenbehaftete Abstandsfunktion: > 0 auf der Seite der natürlichen Normale,
    /// 0 auf der Fläche (Zylinder, Kegel, Kugel, Torus: außen positiv).
    pub fn implicit(&self, p: DVec3) -> f64 {
        match self {
            Surface::Plane { frame } => (p - frame.origin).dot(frame.z),
            Surface::Cylinder { frame, radius } => {
                let d = p - frame.origin;
                let h = d.dot(frame.z);
                (d - frame.z * h).length() - radius
            }
            Surface::Cone {
                frame,
                radius,
                slope,
            } => {
                let d = p - frame.origin;
                let h = d.dot(frame.z);
                let rho = (d - frame.z * h).length();
                (rho - (radius + slope * h)) / (1.0 + slope * slope).sqrt()
            }
            Surface::Sphere { frame, radius } => (p - frame.origin).length() - radius,
            Surface::Torus {
                frame,
                major,
                minor,
            } => {
                let d = p - frame.origin;
                let h = d.dot(frame.z);
                let rho = (d - frame.z * h).length();
                ((rho - major).powi(2) + h * h).sqrt() - minor
            }
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => EllipticShape::cylinder(frame, *major, *minor).signed_distance(p),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => EllipticShape::cone(frame, *radius, *slope, *ratio).signed_distance(p),
            Surface::Nurbs(d) => d.signed_distance(p),
        }
    }

    /// Umkehrabbildung Punkt → (u, v). Bei periodischen analytischen Flächen liegt `u` in
    /// (−π, π]. Elliptische Flächen: nächster Punkt (hinter der Kegelspitze die Spitze).
    /// Freiformflächen: nächster Punkt (im Bereich, gefaltet); konvergiert die Suche
    /// nicht, der nächste Rasterpunkt – ein echter Flächenpunkt (Aufrufer prüfen den Abstand
    /// selbst; das Scheitern selbst meldet `NurbsSurfaceData::closest` mit `None`).
    pub fn project(&self, p: DVec3) -> (f64, f64) {
        let l = self.frame().to_local(p);
        let u = l.y.atan2(l.x);
        let rho = (l.x * l.x + l.y * l.y).sqrt();
        match self {
            Surface::Plane { .. } => (l.x, l.y),
            Surface::Cylinder { .. } | Surface::Cone { .. } => (u, l.z),
            Surface::Sphere { .. } => (u, l.z.atan2(rho)),
            Surface::Torus { major, minor, .. } => {
                // Spindeltorus (kleiner Radius größer als der große): Der Schlauchkreis reicht über
                // die Achse, seine Innenseite hat negativen Radius `a + b cos v`. Ein Punkt dort
                // liegt bei `ρ ≥ 0` auf dem gespiegelten Kreis: Parameter `(u + π, v)` mit
                // `a + b cos v = −ρ`.
                if *minor > major.abs() {
                    let off_front = ((rho - major).hypot(l.z) - minor).abs();
                    let off_back = ((rho + major).hypot(l.z) - minor).abs();
                    if off_back < off_front {
                        let u_back = if u > 0.0 { u - PI } else { u + PI };
                        return (u_back, l.z.atan2(-rho - major));
                    }
                }
                (u, l.z.atan2(rho - major))
            }
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => EllipticShape::cylinder(frame, *major, *minor).project(p),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => EllipticShape::cone(frame, *radius, *slope, *ratio).project(p),
            Surface::Nurbs(d) => d.project(p),
        }
    }

    /// Geschlossen in mindestens einer Richtung (Freiformflächen: Kennzeichen in u oder v).
    /// Wie [`Surface::implicit`]; bei Freiformflächen dient `hint` als Startwert der
    /// Fußpunktsuche und erhält den neuen Fußpunkt (für fortlaufende Auswertungen entlang einer
    /// Kurve). Der Startwert wird gegen das Raster geprüft und ändert das Ergebnis nicht.
    /// Analytische Flächen: genau `implicit`, `hint` bleibt unberührt.
    pub fn implicit_hinted(&self, p: DVec3, hint: &Cell<Option<(f64, f64)>>) -> f64 {
        match self {
            Surface::Nurbs(d) => {
                let (s, foot) = d.signed_distance_hinted(p, hint.get());
                hint.set(foot);
                s
            }
            _ => self.implicit(p),
        }
    }

    pub fn is_periodic(&self) -> bool {
        match self {
            Surface::Plane { .. } => false,
            Surface::Nurbs(d) => d.is_periodic_u() || d.is_periodic_v(),
            _ => true,
        }
    }

    /// Periode von `u`: analytische gekrümmte Flächen `TAU` (Winkel), Freiformflächen die Breite
    /// des u-Bereichs, wenn sie in u geschlossen sind; sonst (und bei Ebenen) `None`.
    pub fn u_period(&self) -> Option<f64> {
        match self {
            Surface::Plane { .. } => None,
            Surface::Nurbs(d) => d.is_periodic_u().then(|| {
                let ((u0, u1), _) = d.surface().domain();
                u1 - u0
            }),
            _ => Some(TAU),
        }
    }

    /// Periode von `v`: Torus `TAU` (Winkel um das Rohr), Freiformflächen die Breite des
    /// v-Bereichs, wenn sie in v geschlossen sind; sonst `None`.
    pub fn v_period(&self) -> Option<f64> {
        match self {
            Surface::Torus { .. } => Some(TAU),
            Surface::Nurbs(d) => d.is_periodic_v().then(|| {
                let (_, (v0, v1)) = d.surface().domain();
                v1 - v0
            }),
            _ => None,
        }
    }

    /// Werte von `v`, bei denen die u-Linie zu einem Punkt zusammenfällt (Kugelpole, Kegelspitze).
    ///
    /// Torus: Beim Spindeltorus (`minor > major`) schneidet das Rohr die Achse bei
    /// `major + minor·cos v = 0`, also `v = ±acos(−major/minor)`; beim Horntorus
    /// (`minor = major`, Grenze `1e-12 · max(major, minor)`) berührt es sie bei `v = π`. Der
    /// Ringtorus hat keine Pole.
    pub fn pole_vs(&self) -> Vec<f64> {
        match self {
            Surface::Sphere { .. } => vec![-PI / 2.0, PI / 2.0],
            Surface::Cone { radius, slope, .. } | Surface::EllipticCone { radius, slope, .. }
                if slope.abs() > 1e-12 =>
            {
                vec![-radius / slope]
            }
            Surface::Torus { major, minor, .. } => {
                let eps = 1e-12 * major.max(*minor);
                if (minor - major).abs() <= eps {
                    vec![PI]
                } else if *minor > major + eps {
                    let a = (-major / minor).acos();
                    vec![-a, a]
                } else {
                    vec![]
                }
            }
            Surface::Nurbs(d) => d.poles_v().to_vec(),
            _ => vec![],
        }
    }
}

/// Art einer Fläche ohne Parameter, für Anzeigen in der Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    EllipticCylinder,
    EllipticCone,
    Nurbs,
}

impl SurfaceKind {
    /// Anzeigename in der aktuellen Sprache.
    pub fn label(self) -> String {
        match self {
            SurfaceKind::Plane => tr!("kernel-kind-plane"),
            SurfaceKind::Cylinder => tr!("kernel-kind-cylinder"),
            SurfaceKind::Cone => tr!("kernel-kind-cone"),
            SurfaceKind::Sphere => tr!("kernel-kind-sphere"),
            SurfaceKind::Torus => tr!("kernel-kind-torus"),
            SurfaceKind::EllipticCylinder => tr!("kernel-kind-elliptic-cylinder"),
            SurfaceKind::EllipticCone => tr!("kernel-kind-elliptic-cone"),
            SurfaceKind::Nurbs => tr!("kernel-kind-nurbs"),
        }
    }
}

impl Surface {
    pub fn kind(&self) -> SurfaceKind {
        match self {
            Surface::Plane { .. } => SurfaceKind::Plane,
            Surface::Cylinder { .. } => SurfaceKind::Cylinder,
            Surface::Cone { .. } => SurfaceKind::Cone,
            Surface::Sphere { .. } => SurfaceKind::Sphere,
            Surface::Torus { .. } => SurfaceKind::Torus,
            Surface::EllipticCylinder { .. } => SurfaceKind::EllipticCylinder,
            Surface::EllipticCone { .. } => SurfaceKind::EllipticCone,
            Surface::Nurbs(_) => SurfaceKind::Nurbs,
        }
    }
}

/// Art einer Kurve ohne Parameter, für Anzeigen in der Oberfläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CurveKind {
    Line,
    Circle,
    Ellipse,
    Nurbs,
}

impl CurveKind {
    /// Deutscher Anzeigename.
    pub fn label(self) -> &'static str {
        match self {
            CurveKind::Line => "Gerade",
            CurveKind::Circle => "Kreis",
            CurveKind::Ellipse => "Ellipse",
            CurveKind::Nurbs => "Freiformkurve",
        }
    }
}

impl Curve {
    pub fn kind(&self) -> CurveKind {
        match self {
            Curve::Line { .. } => CurveKind::Line,
            Curve::Circle { .. } => CurveKind::Circle,
            Curve::Ellipse { .. } => CurveKind::Ellipse,
            Curve::Nurbs(_) => CurveKind::Nurbs,
        }
    }
}

#[cfg(test)]
mod end_overhang_tests {
    use super::*;

    /// Prüfung M1 zu Befund 4a: Geschlossenes, am Anfang geknicktes Dreieck auf [−0,7; 0,3].
    /// `a + (b − a)` liegt ein ulp hinter `b`; die Tangente dort ist die am Ende, nicht die am
    /// (gefalteten) Anfang.
    #[test]
    fn a_rounding_overhang_at_the_end_is_the_end() {
        let (a, b) = (-0.7, 0.3);
        let third = (b - a) / 3.0;
        let c = NurbsCurve::new(
            1,
            vec![a, a, a + third, a + 2.0 * third, b, b],
            vec![DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::ZERO],
            vec![1.0; 4],
        )
        .unwrap();
        let curve = Curve::Nurbs(Arc::new(c));
        let t = a + (b - a);
        assert!(t > b, "Testannahme: Überhang {t} > {b}");
        let at_end = curve.tangent(b).normalize();
        assert!(curve.tangent(t).normalize().distance(at_end) < 1e-12);
        assert!(curve.tangent(a).normalize().distance(at_end) > 0.1);
        // Ein echter Umlauf über die Naht wird weiter gefaltet.
        let wrapped = curve.tangent(b + 0.1 * third).normalize();
        assert!(wrapped.distance(curve.tangent(a + 0.1 * third).normalize()) < 1e-12);
    }
}
