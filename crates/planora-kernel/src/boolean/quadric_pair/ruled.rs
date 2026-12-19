//! Bausteine für Quadrikpaare (TP 6 Etappe 2): die Geradenschar einer Regelfläche (Mantellinien
//! von Zylinder und Kegel) und die implizite Form einer Quadrik (Zylinder, Kegel, Kugel).
//!
//! Eine Mantellinie `p(θ) + h d(θ)` in die Quadrik eingesetzt ergibt `α h² + β h + γ`. Die
//! Quadrik ist um ihren Ursprung `o` geschrieben (`y = x − o`): `Q = B(y, y) + 2 L·y + c` mit
//! der symmetrischen Form `B` und dem linearen Teil `L`. Daraus folgen α, β, γ und ihre
//! Ableitungen nach θ allein über `B` und `L` (Produktregel).

use crate::geometry::Surface;
use planora_math::{DVec3, Frame, Tolerance};

/// Rahmen mit Achsen der Länge 1 (die Rechnung setzt Einheitsvektoren voraus).
fn unit(f: &Frame) -> Frame {
    Frame {
        origin: f.origin,
        x: f.x.normalize(),
        y: f.y.normalize(),
        z: f.z.normalize(),
    }
}

/// Geradenschar einer Regelfläche, Parameter θ = `u` von [`Surface::point`]. Die Mantellinie
/// bei θ beginnt bei `v = 0` und läuft mit `v`.
#[derive(Clone, Copy, Debug)]
pub(super) enum Ruled {
    Cylinder {
        frame: Frame,
        radius: f64,
    },
    Cone {
        frame: Frame,
        radius: f64,
        slope: f64,
    },
}

impl Ruled {
    /// Zylinder mit normierten Achsen.
    pub(super) fn cylinder(frame: &Frame, radius: f64) -> Ruled {
        Ruled::Cylinder {
            frame: unit(frame),
            radius,
        }
    }

    /// Kegel mit normierten Achsen.
    pub(super) fn cone(frame: &Frame, radius: f64, slope: f64) -> Ruled {
        Ruled::Cone {
            frame: unit(frame),
            radius,
            slope,
        }
    }

    fn frame(&self) -> &Frame {
        match self {
            Ruled::Cylinder { frame, .. } | Ruled::Cone { frame, .. } => frame,
        }
    }

    /// `(radius, slope)`; der Zylinder hat die Steigung 0.
    fn shape(&self) -> (f64, f64) {
        match *self {
            Ruled::Cylinder { radius, .. } => (radius, 0.0),
            Ruled::Cone { radius, slope, .. } => (radius, slope),
        }
    }

    /// Fußpunkt (bei `v = 0`) und Richtung der Mantellinie bei θ.
    pub(super) fn line(&self, t: f64) -> (DVec3, DVec3) {
        let f = self.frame();
        let (s, c) = t.sin_cos();
        let radial = f.x * c + f.y * s;
        match *self {
            Ruled::Cylinder { radius, .. } => (f.origin + radial * radius, f.z),
            Ruled::Cone { radius, slope, .. } => (f.origin + radial * radius, radial * slope + f.z),
        }
    }

    /// Erste und zweite Ableitung von Fußpunkt und Richtung nach θ.
    pub(super) fn line_derivs(&self, t: f64) -> [(DVec3, DVec3); 2] {
        let f = self.frame();
        let (s, c) = t.sin_cos();
        let radial = f.x * c + f.y * s;
        let radial1 = f.y * c - f.x * s;
        let (radius, slope) = self.shape();
        let (d1, d2) = match self {
            Ruled::Cylinder { .. } => (DVec3::ZERO, DVec3::ZERO),
            Ruled::Cone { .. } => (radial1 * slope, -(radial * slope)),
        };
        [(radial1 * radius, d1), (-(radial * radius), d2)]
    }

    /// Die Fläche als Quadrik.
    pub(super) fn quadric(&self) -> Quadric {
        let (radius, slope) = self.shape();
        Quadric {
            frame: *self.frame(),
            radius,
            shape: match self {
                Ruled::Cylinder { .. } => Shape::Cylinder,
                Ruled::Cone { .. } => Shape::Cone { slope },
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    /// `Q = |y⊥|² − r²`.
    Cylinder,
    /// `Q = |y⊥|² − (r + s·h)²` mit `h = y·z`: beide Äste (über die Spitze hinaus).
    Cone { slope: f64 },
    /// `Q = |y|² − r²`.
    Sphere,
}

/// Implizite Form einer Quadrik, `Q(x) = 0` auf der Fläche.
#[derive(Clone, Copy, Debug)]
pub(super) struct Quadric {
    frame: Frame,
    radius: f64,
    shape: Shape,
}

impl Quadric {
    /// Zylinder, Kegel und Kugel; sonst `None`.
    pub(super) fn from_surface(s: &Surface) -> Option<Quadric> {
        let (frame, radius, shape) = match *s {
            Surface::Cylinder { frame, radius } => (frame, radius, Shape::Cylinder),
            Surface::Cone {
                frame,
                radius,
                slope,
            } => (frame, radius, Shape::Cone { slope }),
            Surface::Sphere { frame, radius } => (frame, radius, Shape::Sphere),
            _ => return None,
        };
        Some(Quadric {
            frame: unit(&frame),
            radius,
            shape,
        })
    }

    /// Anteil senkrecht zur Achse.
    fn perp(&self, v: DVec3) -> DVec3 {
        v - self.frame.z * v.dot(self.frame.z)
    }

    /// Symmetrische Form `B(u, v)`.
    fn form(&self, u: DVec3, v: DVec3) -> f64 {
        match self.shape {
            Shape::Cylinder => self.perp(u).dot(self.perp(v)),
            Shape::Cone { slope } => {
                let z = self.frame.z;
                self.perp(u).dot(self.perp(v)) - slope * slope * u.dot(z) * v.dot(z)
            }
            Shape::Sphere => u.dot(v),
        }
    }

    /// Linearer Teil `L·v` (nur beim Kegel ungleich 0: `L = −r s z`).
    fn lin(&self, v: DVec3) -> f64 {
        match self.shape {
            Shape::Cone { slope } => -self.radius * slope * v.dot(self.frame.z),
            Shape::Cylinder | Shape::Sphere => 0.0,
        }
    }

    /// `Q(x)` (nur die Tests brauchen den Wert selbst).
    #[cfg(test)]
    pub(super) fn value(&self, x: DVec3) -> f64 {
        let y = x - self.frame.origin;
        self.form(y, y) + 2.0 * self.lin(y) - self.radius * self.radius
    }

    /// α, β, γ von `Q(p + h d) = α h² + β h + γ`.
    pub(super) fn line_coeffs(&self, p: DVec3, d: DVec3) -> (f64, f64, f64) {
        let y = p - self.frame.origin;
        (
            self.form(d, d),
            2.0 * (self.form(y, d) + self.lin(d)),
            self.form(y, y) + 2.0 * self.lin(y) - self.radius * self.radius,
        )
    }

    /// Erste und zweite Ableitung von α, β, γ nach θ aus Fußpunkt und Richtung der Mantellinie
    /// `(p, d)` und deren Ableitungen `[(p', d'), (p'', d'')]`.
    pub(super) fn line_coeff_derivs(
        &self,
        (p, d): (DVec3, DVec3),
        [(p1, d1), (p2, d2)]: [(DVec3, DVec3); 2],
    ) -> [(f64, f64, f64); 2] {
        let y = p - self.frame.origin;
        let b = |u, v| self.form(u, v);
        [
            (
                2.0 * b(d, d1),
                2.0 * (b(p1, d) + b(y, d1) + self.lin(d1)),
                2.0 * (b(y, p1) + self.lin(p1)),
            ),
            (
                2.0 * (b(d1, d1) + b(d, d2)),
                2.0 * (b(p2, d) + 2.0 * b(p1, d1) + b(y, d2) + self.lin(d2)),
                2.0 * (b(p1, p1) + b(y, p2) + self.lin(p2)),
            ),
        ]
    }

    /// Halber Gradient von `Q` bei `x` (Richtung der Flächennormale, nicht normiert).
    pub(super) fn normal(&self, x: DVec3) -> DVec3 {
        let y = x - self.frame.origin;
        let z = self.frame.z;
        match self.shape {
            Shape::Cylinder => self.perp(y),
            Shape::Cone { slope } => self.perp(y) - z * (slope * (self.radius + slope * y.dot(z))),
            Shape::Sphere => y,
        }
    }

    /// Vorzeichenbehafteter Abstand zur Fläche wie [`Surface::implicit`] (außen positiv; beim
    /// Kegel nur zum Ast `r + s·h ≥ 0`).
    pub(super) fn distance(&self, x: DVec3) -> f64 {
        let frame = self.frame;
        let radius = self.radius;
        match self.shape {
            Shape::Cylinder => Surface::Cylinder { frame, radius }.implicit(x),
            Shape::Cone { slope } => Surface::Cone {
                frame,
                radius,
                slope,
            }
            .implicit(x),
            Shape::Sphere => Surface::Sphere { frame, radius }.implicit(x),
        }
    }

    /// Abstand zur ganzen Quadrik wie [`Quadric::distance`], beim Kegel aber zum Ast auf der
    /// Seite der Höhe `h` von `x` (`(ρ − |r + s·h|) / √(1 + s²)`): gemessen wird zur Mantelgeraden
    /// des Asts in dieser Höhe, nicht zum näheren Ast; nahe der Spitze ist das nur eine Näherung.
    pub(super) fn distance_any_sheet(&self, x: DVec3) -> f64 {
        match self.shape {
            Shape::Cone { slope } => {
                let y = x - self.frame.origin;
                let h = y.dot(self.frame.z);
                let rho = self.perp(y).length();
                (rho - (self.radius + slope * h).abs()) / (1.0 + slope * slope).sqrt()
            }
            Shape::Cylinder | Shape::Sphere => self.distance(x),
        }
    }

    /// Spitze eines Kegels (`h = −r/s`); `None` bei Zylinder, Kugel und Steigung 0.
    pub(super) fn apex(&self) -> Option<DVec3> {
        match self.shape {
            Shape::Cone { slope } if slope != 0.0 => {
                Some(self.frame.origin - self.frame.z * (self.radius / slope))
            }
            _ => None,
        }
    }

    /// Achse (Punkt und Einheitsrichtung) von Zylinder und Kegel; `None` bei der Kugel.
    pub(super) fn axis(&self) -> Option<(DVec3, DVec3)> {
        match self.shape {
            Shape::Cylinder | Shape::Cone { .. } => Some((self.frame.origin, self.frame.z)),
            Shape::Sphere => None,
        }
    }

    /// Berührkreis einer Kugel um den Achsenpunkt `c` mit Radius `ρ` (eingeschriebene Kugel):
    /// Achsrichtung `z` und Lage `δ` seiner Ebene, `(x − c)·z = δ`. Beim Zylinder `δ = 0`; beim
    /// Kegel liegt der Kreis um `ρ sin φ` zur Spitze hin (`tan φ = |s|`, Ast der Höhe von `c`).
    /// `None` bei der Kugel.
    pub(super) fn contact_plane(&self, c: DVec3, rho: f64) -> Option<(DVec3, f64)> {
        let z = self.frame.z;
        match self.shape {
            Shape::Cylinder => Some((z, 0.0)),
            Shape::Cone { slope } => {
                // Vorzeichen des Radius in der Höhe von c: Ast, in dem c liegt.
                let g = self.radius + slope * (c - self.frame.origin).dot(z);
                let side = if g < 0.0 { -1.0 } else { 1.0 };
                Some((z, -rho * slope * side / (1.0 + slope * slope).sqrt()))
            }
            Shape::Sphere => None,
        }
    }

    pub(super) fn is_sphere(&self) -> bool {
        matches!(self.shape, Shape::Sphere)
    }

    /// Liegt `x` auf dem Ast der Fläche, den `Surface` meint? Beim Kegel `r + s·h ≥ −tol.linear`
    /// (der Ast jenseits der Spitze zählt nicht), sonst immer.
    pub(super) fn on_sheet(&self, x: DVec3, tol: &Tolerance) -> bool {
        match self.shape {
            Shape::Cone { slope } => {
                self.radius + slope * (x - self.frame.origin).dot(self.frame.z) >= -tol.linear
            }
            Shape::Cylinder | Shape::Sphere => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tilted() -> Frame {
        let z = DVec3::new(0.3, -0.4, 0.8).normalize();
        let x = z.any_orthonormal_vector();
        Frame {
            origin: DVec3::new(1.5, -2.0, 0.7),
            x,
            y: z.cross(x),
            z,
        }
    }

    fn check_line(q: &Quadric, p: DVec3, d: DVec3) {
        let (a, b, g) = q.line_coeffs(p, d);
        for h in [-7.0, -1.5, 0.0, 2.25, 9.0] {
            let x = p + d * h;
            let want = q.value(x);
            let got = a * h * h + b * h + g;
            // Maßstab: Größe der Terme (sonst ist „relativ“ bei Q ≈ 0 sinnlos).
            let scale = (x - q.frame.origin).length_squared() + q.radius * q.radius;
            assert!(
                (got - want).abs() <= 1e-9 * scale,
                "line coefficients disagree at h = {h}: {got} vs {want}"
            );
        }
    }

    #[test]
    fn line_coeffs_match_the_implicit_form() {
        let f = tilted();
        let cone = Surface::Cone {
            frame: f,
            radius: 3.0,
            slope: -0.6,
        };
        let surfaces = [
            Surface::Cylinder {
                frame: f,
                radius: 4.0,
            },
            cone.clone(),
            Surface::Sphere {
                frame: f,
                radius: 5.0,
            },
        ];
        let lines = [
            (DVec3::new(0.2, 1.0, -3.0), DVec3::new(1.0, 0.5, 0.25)),
            (DVec3::new(-4.0, 2.0, 6.0), DVec3::new(-0.3, 0.9, -1.2)),
            (f.origin, f.z),
        ];
        for s in &surfaces {
            let q = Quadric::from_surface(s).expect("quadric");
            for (p, d) in lines {
                check_line(&q, p, d);
            }
            // Unabhängiger Anker: Punkte aus der Parameterform von `Surface` erfüllen Q = 0.
            for (u, v) in [(0.0, -0.4), (1.3, 0.9), (2.8, -1.2), (4.4, 0.2), (6.0, 1.4)] {
                let x = s.point(u, v);
                assert!(
                    q.value(x).abs() <= 1e-9 * (1.0 + x.length_squared()),
                    "surface point off the implicit form at u = {u}, v = {v}"
                );
            }
        }
        // Mantellinien des Kegels selbst, auch über die Spitze hinaus (Spitze bei v = −r/s = 5;
        // v = 7.5 und 12 liegen auf dem zweiten Ast): Q = 0 auf beiden Ästen.
        let q = Quadric::from_surface(&cone).expect("quadric");
        let ruled = Ruled::cone(&f, 3.0, -0.6);
        for t in [0.0, 1.1, 2.5, 4.0, 5.9] {
            let (p, d) = ruled.line(t);
            check_line(&q, p, d);
            for v in [-8.0, -1.0, 2.0, 7.5, 12.0] {
                let x = cone.point(t, v);
                assert!(
                    q.value(x).abs() <= 1e-9 * (1.0 + x.length_squared()),
                    "cone point off the implicit form at u = {t}, v = {v}"
                );
                assert!((ruled.line(t).0 + ruled.line(t).1 * v - x).length() <= 1e-11);
            }
        }
    }

    #[test]
    fn on_sheet_rejects_the_far_nappe_of_a_cone() {
        let f = tilted();
        let tol = Tolerance::default();
        let cone = Surface::Cone {
            frame: f,
            radius: 3.0,
            slope: -0.6,
        };
        let q = Quadric::from_surface(&cone).expect("quadric");
        // Spitze bei v = 5.
        assert!(q.on_sheet(cone.point(1.0, 2.0), &tol));
        assert!(q.on_sheet(cone.point(1.0, 5.0), &tol));
        assert!(!q.on_sheet(cone.point(1.0, 9.0), &tol));
        // Spitze und Abstand zu beiden Ästen.
        let apex = q.apex().expect("a cone has an apex");
        assert!(apex.distance(cone.point(2.0, 5.0)) <= 1e-12);
        let far = cone.point(1.0, 9.0);
        assert!(q.distance_any_sheet(far).abs() <= 1e-12);
        assert!(q.distance(far) > 1.0, "the far nappe is not the surface");
        let near = cone.point(1.0, 2.0);
        assert!((q.distance_any_sheet(near) - q.distance(near)).abs() <= 1e-12);
        let c = Quadric::from_surface(&Surface::Cylinder {
            frame: f,
            radius: 2.0,
        })
        .expect("quadric");
        assert!(c.on_sheet(f.origin + f.z * 100.0, &tol));
        assert!(Quadric::from_surface(&Surface::Plane { frame: f }).is_none());
    }
}
