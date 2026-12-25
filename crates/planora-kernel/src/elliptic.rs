//! Elliptische Zylinder und Kegel (TP 9): Sie entstehen, wenn ein runder Körper je Achse
//! verschieden gestreckt wird. Beide sind derselbe Fall
//! `P = o + (r + s·v)·(cos u·x + k·sin u·y) + v·z` mit `0 < k < 1`; der Zylinder hat `s = 0`.
//! Die große Halbachse liegt immer entlang `x`. Mantel hinter der Kegelspitze (`r + s·v < 0`)
//! gehört nicht zur Fläche, wie beim runden Kegel.

use crate::blend::topo::vertex_faces;
use crate::boolean::{surface_label, surface_name};
use crate::curvature::{Curvature, from_derivatives};
use crate::error::KernelError;
use crate::geometry::Surface;
use crate::ids::Id;
use crate::topology::{Edge, Solid};
use planora_i18n::tr;
use planora_math::{DMat4, DVec3, Frame, PI, Tolerance};
use std::f64::consts::FRAC_PI_2;

/// Höchstzahl Schritte der Winkelsuche; Halbieren allein braucht ab π/2 höchstens 54.
const ANGLE_STEPS: usize = 60;
/// Die Winkelsuche endet, wenn sich der Winkel um weniger ändert (Rechengenauigkeit).
const ANGLE_STEP: f64 = 1e-16;
/// Abstand des Startwinkels von den Symmetrieachsen: Dort ist die Ableitung immer null, auch
/// wenn der nächste Punkt woanders liegt.
const START_MARGIN: f64 = 1e-3;
/// So weit neben den Grenzen seiner Abschnitte liest [`EllipticShape::stationary`] das Vorzeichen ab.
const END_STEP: f64 = 1e-9;

/// Gemeinsame Form beider Flächen (siehe Modulkopf).
#[derive(Clone, Copy, Debug)]
pub(crate) struct EllipticShape {
    pub(crate) frame: Frame,
    pub(crate) radius: f64,
    pub(crate) slope: f64,
    pub(crate) ratio: f64,
}

/// Nächster Flächenpunkt.
struct Foot {
    u: f64,
    v: f64,
    /// Der Fußpunkt ist die Kegelspitze (dort steht der Abstand nicht auf der Normalen).
    at_apex: bool,
}

impl EllipticShape {
    pub(crate) fn cylinder(frame: &Frame, major: f64, minor: f64) -> Self {
        Self::cone(frame, major, 0.0, minor / major)
    }

    pub(crate) fn cone(frame: &Frame, radius: f64, slope: f64, ratio: f64) -> Self {
        EllipticShape {
            frame: *frame,
            radius,
            slope,
            ratio,
        }
    }

    pub(crate) fn point(&self, u: f64, v: f64) -> DVec3 {
        let r = self.radius + self.slope * v;
        self.frame.point(r * u.cos(), self.ratio * r * u.sin(), v)
    }

    /// `∂P/∂u × ∂P/∂v`, normiert (auf der Seite `r + s·v > 0` nach außen).
    pub(crate) fn normal(&self, u: f64, _v: f64) -> DVec3 {
        let f = &self.frame;
        (f.x * (self.ratio * u.cos()) + f.y * u.sin() - f.z * (self.slope * self.ratio)).normalize()
    }

    /// Hauptkrümmungen; in der Spitze NaN (parallele Tangenten).
    pub(crate) fn curvature(&self, u: f64, v: f64) -> Curvature {
        let f = &self.frame;
        let (sin, cos) = u.sin_cos();
        let r = self.radius + self.slope * v;
        let out = f.x * cos + f.y * (self.ratio * sin);
        let around = f.y * (self.ratio * cos) - f.x * sin;
        from_derivatives(
            around * r,
            out * self.slope + f.z,
            -out * r,
            around * self.slope,
            DVec3::ZERO,
        )
    }

    /// Nächster Flächenpunkt als `(u, v)`, `u` in (−π, π].
    pub(crate) fn project(&self, p: DVec3) -> (f64, f64) {
        let foot = self.foot(self.frame.to_local(p));
        (foot.u, foot.v)
    }

    /// Abstand mit Vorzeichen, außen positiv.
    pub(crate) fn signed_distance(&self, p: DVec3) -> f64 {
        let l = self.frame.to_local(p);
        let foot = self.foot(l);
        let d = p - self.point(foot.u, foot.v);
        if foot.at_apex {
            // Nur Punkte außerhalb haben die Spitze als nächsten Punkt.
            d.length()
        } else {
            d.dot(self.normal(foot.u, foot.v))
        }
    }

    /// Nächster Flächenpunkt zu `l` (Koordinaten im Rahmen). Aus Symmetrie genügt der erste
    /// Quadrant. Je Mantellinie steht der nächste Punkt fest; der Winkel ist die Nullstelle der
    /// Ableitung des Abstands. Alles ist auf die Höhe von `l` bezogen statt auf die Spitze,
    /// damit fast zylindrische Kegel (Spitze sehr weit weg) genau bleiben.
    ///
    /// Liegt der Fußpunkt der gefundenen Mantellinie hinter der Spitze, ist die Spitze der nächste
    /// Punkt: Die Nullstelle gehört zur größten Lotlänge `t(u)` von der Spitze aus, mit Vorzeichen
    /// nach vorn. Ist schon die größte negativ, liegt auf keiner Mantellinie ein Lotfußpunkt vorn.
    fn foot(&self, l: DVec3) -> Foot {
        let (s, k) = (self.slope, self.ratio);
        let (x, y) = (l.x.abs(), l.y.abs());
        let r = self.radius + s * l.z;
        let q = quadrant_angle(
            x * (1.0 + s * s * k * k),
            k * y * (1.0 + s * s),
            r * (1.0 - k * k),
            (y / k).atan2(x),
        );
        let (sin, cos) = q.sin_cos();
        let along = (r * cos - x) * cos + (k * r * sin - y) * k * sin;
        let dv = -s * along / (1.0 + s * s * (cos * cos + k * k * sin * sin));
        let at_apex = s != 0.0 && r + s * dv < 0.0;
        let v = if at_apex { -self.radius / s } else { l.z + dv };
        let half = if l.x < 0.0 { PI - q } else { q };
        let u = if l.y < 0.0 && half < PI { -half } else { half };
        Foot { u, v, at_apex }
    }

    /// Alle stationären Punkte des Abstands zu `p` als `(u, v)`: je Winkel mit
    /// `h(u) = a·sin u − b·cos u − c·sin u·cos u = 0` das Lot auf die Mantellinie, beim Kegel dazu
    /// die Spitze. Lote hinter der Spitze gehören nicht zur Fläche.
    ///
    /// Gespiegelt in den ersten Quadranten (`a, b ≥ 0`) hat `h` dort und gegenüber je eine
    /// Nullstelle, in jedem der beiden übrigen Quadranten keine oder zwei, getrennt durch
    /// `tan³ w = b/a`.
    fn stationary(&self, p: DVec3) -> Vec<(f64, f64)> {
        let l = self.frame.to_local(p);
        let (s, k) = (self.slope, self.ratio);
        let (x, y) = (l.x.abs(), l.y.abs());
        let r = self.radius + s * l.z;
        let (a, b, c) = (
            x * (1.0 + s * s * k * k),
            k * y * (1.0 + s * s),
            r * (1.0 - k * k),
        );
        let h = |u: f64| {
            let (sin, cos) = u.sin_cos();
            a * sin - b * cos - c * sin * cos
        };
        let w = b.cbrt().atan2(a.cbrt());
        let ends = [-FRAC_PI_2, -w, 0.0, FRAC_PI_2, PI - w, PI, PI + FRAC_PI_2];
        // Auf einer Symmetrieebene ist die Achsrichtung selbst Nullstelle; weitere im Inneren zeigt
        // erst das Vorzeichen dicht daneben.
        let flat = 1e-12 * (a + b + c.abs());
        let mut angles: Vec<f64> = ends.into_iter().filter(|e| h(*e).abs() <= flat).collect();
        for e in ends.windows(2) {
            let (mut lo, mut hi) = (e[0], e[1]);
            // Nur wo das Ende selbst schon Nullstelle ist, zählt das Vorzeichen daneben: Eine
            // Nullstelle zwischen Ende und Schritt bliebe sonst unbemerkt.
            let step = END_STEP.min(0.25 * (hi - lo));
            let sign = |end: f64, inside: f64| {
                let at = h(end);
                if at.abs() > flat { at } else { h(inside) }
            };
            let (at_lo, at_hi) = (sign(lo, lo + step), sign(hi, hi - step));
            if (at_lo > 0.0) == (at_hi > 0.0) {
                continue;
            }
            for _ in 0..ANGLE_STEPS {
                let mid = 0.5 * (lo + hi);
                if (h(mid) > 0.0) == (at_hi > 0.0) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            angles.push(0.5 * (lo + hi));
        }
        let mut out: Vec<(f64, f64)> = angles
            .into_iter()
            .filter_map(|q| {
                let (sin, cos) = q.sin_cos();
                let along = (r * cos - x) * cos + (k * r * sin - y) * k * sin;
                let dv = -s * along / (1.0 + s * s * (cos * cos + k * k * sin * sin));
                let half = if l.x < 0.0 { PI - q } else { q };
                let u = if l.y < 0.0 { -half } else { half };
                (r + s * dv >= 0.0).then(|| (u.sin().atan2(u.cos()), l.z + dv))
            })
            .collect();
        if s != 0.0 {
            out.push((0.0, -self.radius / s));
        }
        out
    }
}

/// Einzige Stelle in [0, π/2], an der `h(u) = a·sin u − b·cos u − c·sin u·cos u` (`a, b ≥ 0`)
/// von − nach + wechselt; ohne Wechsel das Ende, zu dem `h` abfällt. Geteilt durch `sin·cos` ist
/// der Ausdruck streng monoton, darum gibt es nur eine. Newton ab `start`, Rückfall Halbierung.
fn quadrant_angle(a: f64, b: f64, c: f64, start: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, FRAC_PI_2);
    let mut u = start.clamp(START_MARGIN, FRAC_PI_2 - START_MARGIN);
    for _ in 0..ANGLE_STEPS {
        let (sin, cos) = u.sin_cos();
        let h = a * sin - b * cos - c * sin * cos;
        if h > 0.0 {
            hi = u;
        } else {
            lo = u;
        }
        let slope = a * cos + b * sin - c * (cos * cos - sin * sin);
        let newton = u - h / slope;
        let next = if newton > lo && newton < hi {
            newton
        } else {
            0.5 * (lo + hi)
        };
        let step = (next - u).abs();
        u = next;
        if step <= ANGLE_STEP {
            break;
        }
    }
    u
}

/// Streckt entlang `frame.y` um `factor`, fest bleibt die Ebene durch den Ursprung des Rahmens.
fn stretch_y(frame: &Frame, factor: f64) -> DMat4 {
    let (y, g) = (frame.y, factor - 1.0);
    DMat4::from_cols(
        (DVec3::X + y * (g * y.x)).extend(0.0),
        (DVec3::Y + y * (g * y.y)).extend(0.0),
        (DVec3::Z + y * (g * y.z)).extend(0.0),
        (y * (-g * y.dot(frame.origin))).extend(1.0),
    )
}

/// Rahmen um 90° um `z` weitergedreht: Die alte y-Achse wird die neue x-Achse.
fn quarter_turned(f: &Frame) -> Frame {
    Frame {
        origin: f.origin,
        x: f.y,
        y: -f.x,
        z: f.z,
    }
}

/// Meldung der Stellen, die elliptische Flächen noch nicht kennen.
pub(crate) fn unsupported(s: &Surface) -> String {
    tr!(
        "kernel-elliptic-unsupported",
        surface = surface_label(surface_name(s))
    )
}

/// [`unsupported`] zur ersten elliptischen Fläche, die an der Kante `edge` oder an einer ihrer
/// Ecken anliegt; `None`, wenn keine das tut.
pub(crate) fn unsupported_at(solid: &Solid, edge: Id<Edge>) -> Option<String> {
    let e = solid.edges.get(edge)?;
    [e.start, e.end]
        .into_iter()
        .flat_map(|v| vertex_faces(solid, v))
        .map(|f| &solid.faces[f].surface)
        .find(|s| s.is_elliptic())
        .map(unsupported)
}

fn invalid_axes() -> KernelError {
    KernelError::InvalidSurface(tr!("kernel-surface-elliptic-axes"))
}

impl Surface {
    /// Zylinder mit den Halbachsen `a` entlang `frame.x` und `b` entlang `frame.y`. Sind sie
    /// innerhalb der Längentoleranz gleich, entsteht der runde Zylinder; ist `b` größer, dreht
    /// der Rahmen um 90° weiter (`u` verschiebt sich um −π/2, die Fläche bleibt dieselbe).
    pub fn elliptic_cylinder(
        frame: Frame,
        a: f64,
        b: f64,
        tol: &Tolerance,
    ) -> Result<Surface, KernelError> {
        if !(a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0) {
            return Err(invalid_axes());
        }
        Ok(if (a - b).abs() <= tol.linear {
            Surface::Cylinder {
                frame,
                radius: 0.5 * (a + b),
            }
        } else if a > b {
            Surface::EllipticCylinder {
                frame,
                major: a,
                minor: b,
            }
        } else {
            Surface::EllipticCylinder {
                frame: quarter_turned(&frame),
                major: b,
                minor: a,
            }
        })
    }

    /// Kegel mit den Halbachsen `radius + slope·v` entlang `frame.x` und dem `ratio`-fachen
    /// entlang `frame.y` (`ratio > 0`, auch über 1; dann dreht der Rahmen wie bei
    /// [`Surface::elliptic_cylinder`]). Rund wird er, wenn die Halbachsen im Ursprung innerhalb
    /// der Längentoleranz **und** die Neigungen des Mantels innerhalb der Winkeltoleranz gleich
    /// sind: Der Unterschied wächst mit der Höhe, und im Ursprung kann der Radius 0 sein.
    pub fn elliptic_cone(
        frame: Frame,
        radius: f64,
        slope: f64,
        ratio: f64,
        tol: &Tolerance,
    ) -> Result<Surface, KernelError> {
        let finite = radius.is_finite() && slope.is_finite() && ratio.is_finite();
        if !finite || ratio <= 0.0 || (slope == 0.0 && radius <= 0.0) {
            return Err(invalid_axes());
        }
        let (radius_y, slope_y) = (radius * ratio, slope * ratio);
        let round = (radius - radius_y).abs() <= tol.linear
            && (slope.atan() - slope_y.atan()).abs() <= tol.angular;
        Ok(if round {
            Surface::Cone {
                frame,
                radius: 0.5 * (radius + radius_y),
                slope: 0.5 * (slope + slope_y),
            }
        } else if ratio < 1.0 {
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            }
        } else {
            Surface::EllipticCone {
                frame: quarter_turned(&frame),
                radius: radius_y,
                slope: slope_y,
                ratio: 1.0 / ratio,
            }
        })
    }

    /// Rahmen, dessen `z` die Achse ist: runde und elliptische Zylinder und Kegel. Alle anderen
    /// Flächen haben keine (Kugel, Torus) oder keine eigene Achse.
    pub fn axis_frame(&self) -> Option<&Frame> {
        match self {
            Surface::Cylinder { frame, .. }
            | Surface::Cone { frame, .. }
            | Surface::EllipticCylinder { frame, .. }
            | Surface::EllipticCone { frame, .. } => Some(frame),
            _ => None,
        }
    }

    /// Elliptischer Zylinder oder Kegel?
    pub fn is_elliptic(&self) -> bool {
        self.elliptic_ratio().is_some()
    }

    /// Streckung entlang der kleinen Halbachse, die eine elliptische Fläche rund macht (Radius =
    /// große Halbachse, gleicher Rahmen); `None` für alle anderen Flächen.
    pub fn round_map(&self) -> Option<DMat4> {
        let (frame, ratio) = self.elliptic_ratio()?;
        Some(stretch_y(frame, 1.0 / ratio))
    }

    /// Umkehrung von [`Surface::round_map`].
    pub(crate) fn round_unmap(&self) -> Option<DMat4> {
        let (frame, ratio) = self.elliptic_ratio()?;
        Some(stretch_y(frame, ratio))
    }

    /// Kleine durch große Halbachse; 1 für alle nicht elliptischen Flächen.
    pub fn axis_ratio(&self) -> f64 {
        self.elliptic_shape().map_or(1.0, |shape| shape.ratio)
    }

    /// Gemeinsame Form einer elliptischen Fläche; `None` für alle anderen Flächen.
    pub(crate) fn elliptic_shape(&self) -> Option<EllipticShape> {
        match self {
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => Some(EllipticShape::cylinder(frame, *major, *minor)),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ratio,
            } => Some(EllipticShape::cone(frame, *radius, *slope, *ratio)),
            _ => None,
        }
    }

    /// Parameter aller stationären Punkte des Abstands zu `p` auf der unbeschnittenen elliptischen
    /// Fläche (nahe, ferne und örtliche Fußpunkte, Kegelspitze); leer für alle anderen Flächen.
    /// Bei beschnittenen Flächen kann jeder davon der nächste sein.
    pub fn elliptic_stationary_points(&self, p: DVec3) -> Vec<(f64, f64)> {
        self.elliptic_shape()
            .map_or_else(Vec::new, |shape| shape.stationary(p))
    }

    /// Runde Fläche mit der großen Halbachse als Radius und gleichem Rahmen; die elliptische
    /// entsteht aus ihr durch Stauchen entlang `frame.y`. `None` für alle anderen Flächen.
    pub fn round_counterpart(&self) -> Option<Surface> {
        match *self {
            Surface::EllipticCylinder { frame, major, .. } => Some(Surface::Cylinder {
                frame,
                radius: major,
            }),
            Surface::EllipticCone {
                frame,
                radius,
                slope,
                ..
            } => Some(Surface::Cone {
                frame,
                radius,
                slope,
            }),
            _ => None,
        }
    }

    /// Rahmen und Verhältnis der Halbachsen (klein / groß) einer elliptischen Fläche.
    fn elliptic_ratio(&self) -> Option<(&Frame, f64)> {
        match self {
            Surface::EllipticCylinder {
                frame,
                major,
                minor,
            } => Some((frame, minor / major)),
            Surface::EllipticCone { frame, ratio, .. } => Some((frame, *ratio)),
            Surface::Plane { .. }
            | Surface::Cylinder { .. }
            | Surface::Cone { .. }
            | Surface::Sphere { .. }
            | Surface::Torus { .. }
            | Surface::Nurbs(_) => None,
        }
    }
}
