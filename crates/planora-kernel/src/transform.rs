use crate::error::KernelError;
use crate::geometry::{Curve, Surface, UvRect};
use crate::topology::{Face, Loop, Solid};
use planora_math::DMat4;
use planora_math::nurbs::NurbsCurve;
use std::sync::Arc;

impl Solid {
    /// Wendet eine Ähnlichkeitstransformation an (verschieben, drehen, spiegeln,
    /// gleichmäßig skalieren). Die Nummern von Ecken, Kanten und Flächen bleiben erhalten; eine
    /// Kennung des alten Körpers gilt im neuen erst nach [`crate::Arena::counterpart`].
    pub fn transformed(&self, m: &DMat4) -> Result<Solid, KernelError> {
        let det = m.determinant();
        let s = det.abs().cbrt();
        let cols = [
            m.x_axis.truncate(),
            m.y_axis.truncate(),
            m.z_axis.truncate(),
        ];
        let eps = 1e-9 * s.max(1.0);
        // Alle Einträge müssen endlich sein, auch die Verschiebung (nicht nur die Determinante).
        let is_similarity = m.is_finite()
            && s.is_finite()
            && s > 1e-12
            && cols.iter().all(|c| (c.length() - s).abs() <= eps)
            && cols[0].dot(cols[1]).abs() <= eps * s
            && cols[0].dot(cols[2]).abs() <= eps * s
            && cols[1].dot(cols[2]).abs() <= eps * s
            && m.x_axis.w == 0.0
            && m.y_axis.w == 0.0
            && m.z_axis.w == 0.0
            && m.w_axis.w == 1.0;
        if !is_similarity {
            return Err(KernelError::NonSimilarityTransform);
        }
        let mirrored = det < 0.0;

        let mut out = Solid::new();
        for (_, v) in self.vertices.iter() {
            out.add_vertex(m.transform_point3(v.point));
        }
        for (_, e) in self.edges.iter() {
            let (curve, t0, t1) = transform_curve(&e.curve, e.t0, e.t1, m, s)?;
            let (start, end) = out.counterpart_ends(e);
            out.add_edge(curve, t0, t1, start, end);
        }
        for (_, f) in self.faces.iter() {
            let (surface, same_sense, patch) = transform_surface(f, m, s, mirrored)?;
            let fix = |l: &Loop| {
                let l = out.counterpart_loop(l);
                if mirrored { l.reversed() } else { l }
            };
            let face = Face {
                surface,
                same_sense,
                outer: fix(&f.outer),
                inner: f.inner.iter().map(fix).collect(),
                patch,
                tag: f.tag.clone(),
            };
            out.add_face(face);
        }
        out.shells = out.counterpart_shells(&self.shells);
        Ok(out)
    }
}

/// Freiformkurven behalten ihren Parameter (die Kontrollpunkte werden abgebildet); die Prüfung
/// läuft erneut (etwa Koordinatengrenze nach starker Skalierung). Beim Vergrößern verlieren
/// exakte Quadrik-Schnittkurven ihr Kennzeichen (siehe unten).
pub(crate) fn transform_curve(
    c: &Curve,
    t0: f64,
    t1: f64,
    m: &DMat4,
    s: f64,
) -> Result<(Curve, f64, f64), KernelError> {
    Ok(match c {
        Curve::Line { origin, dir } => (
            Curve::Line {
                origin: m.transform_point3(*origin),
                dir: m.transform_vector3(*dir).normalize(),
            },
            t0 * s,
            t1 * s,
        ),
        Curve::Circle { frame, radius } => (
            Curve::Circle {
                frame: frame.transformed(m),
                radius: radius * s,
            },
            t0,
            t1,
        ),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => (
            Curve::Ellipse {
                frame: frame.transformed(m),
                major: major * s,
                minor: minor * s,
            },
            t0,
            t1,
        ),
        Curve::Nurbs(c) => {
            let map = |p| m.transform_point3(p);
            // Das Kennzeichen `exact_quadric` sagt zu, dass die Kurve höchstens 0,5 · tol.linear
            // neben beiden Flächen liegt. Vergrößern vergrößert diesen Abstand mit: Dann fällt das
            // Kennzeichen weg (`NurbsCurve::new`), und die Kante gilt wieder als Freiform.
            let n = if s > 1.0 + 1e-9 {
                NurbsCurve::new(
                    c.degree(),
                    c.knots().knots().to_vec(),
                    c.control_points().iter().map(|&p| map(p)).collect(),
                    c.weights().to_vec(),
                )
            } else {
                c.transformed(map)
            };
            (
                Curve::nurbs(n.map_err(|e| KernelError::InvalidCurve(e.to_string()))?),
                t0,
                t1,
            )
        }
    })
}

/// Bei einer Spiegelung bleibt die Parametrisierung `(u, v)` erhalten, außer dass `v` (die Achse
/// bzw. der Breitenwinkel) das Vorzeichen wechselt. Ebenen behalten `(u, v)`, ihre natürliche
/// Normale `x × y` zeigt aber nach der Spiegelung entgegengesetzt, daher kippt `same_sense`.
/// Freiformflächen ebenso: `(u, v)` bleibt (Kontrollpunkte werden abgebildet), die natürliche
/// Normale `S_u × S_v` kehrt sich bei einer Spiegelung gegenüber der abgebildeten Normale um.
fn transform_surface(
    f: &Face,
    m: &DMat4,
    s: f64,
    mirrored: bool,
) -> Result<(Surface, bool, Option<UvRect>), KernelError> {
    let length_range = |r: UvRect| {
        if mirrored {
            UvRect {
                v0: -s * r.v1,
                v1: -s * r.v0,
                ..r
            }
        } else {
            UvRect {
                v0: s * r.v0,
                v1: s * r.v1,
                ..r
            }
        }
    };
    let angle_range = |r: UvRect| {
        if mirrored {
            UvRect {
                v0: -r.v1,
                v1: -r.v0,
                ..r
            }
        } else {
            r
        }
    };
    Ok(match &f.surface {
        Surface::Plane { frame } => (
            Surface::Plane {
                frame: frame.transformed(m),
            },
            if mirrored {
                !f.same_sense
            } else {
                f.same_sense
            },
            None,
        ),
        Surface::Cylinder { frame, radius } => (
            Surface::Cylinder {
                frame: frame.transformed(m),
                radius: radius * s,
            },
            f.same_sense,
            f.patch.map(length_range),
        ),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => (
            Surface::Cone {
                frame: frame.transformed(m),
                radius: radius * s,
                slope: if mirrored { -slope } else { *slope },
            },
            f.same_sense,
            f.patch.map(length_range),
        ),
        Surface::EllipticCylinder {
            frame,
            major,
            minor,
        } => (
            Surface::EllipticCylinder {
                frame: frame.transformed(m),
                major: major * s,
                minor: minor * s,
            },
            f.same_sense,
            f.patch.map(length_range),
        ),
        Surface::EllipticCone {
            frame,
            radius,
            slope,
            ratio,
        } => (
            Surface::EllipticCone {
                frame: frame.transformed(m),
                radius: radius * s,
                slope: if mirrored { -slope } else { *slope },
                ratio: *ratio,
            },
            f.same_sense,
            f.patch.map(length_range),
        ),
        Surface::Sphere { frame, radius } => (
            Surface::Sphere {
                frame: frame.transformed(m),
                radius: radius * s,
            },
            f.same_sense,
            f.patch.map(angle_range),
        ),
        Surface::Torus {
            frame,
            major,
            minor,
        } => (
            Surface::Torus {
                frame: frame.transformed(m),
                major: major * s,
                minor: minor * s,
            },
            f.same_sense,
            f.patch.map(angle_range),
        ),
        Surface::Nurbs(d) => (
            Surface::Nurbs(Arc::new(d.transformed(|p| m.transform_point3(p))?)),
            if mirrored {
                !f.same_sense
            } else {
                f.same_sense
            },
            f.patch,
        ),
    })
}
