//! Körper mit eigenem Faktor je Weltachse skalieren (TP 9 E3, Messung S5 bis S8).
//!
//! Alles wird exakt abgebildet, nichts angenähert: Geraden, Kegelschnitte und Freiformkurven über
//! [`Curve::affine_image`], Ebenen, Zylinder und Kegel über ihre Gleichung, Kugel und Torus als
//! exakte Freiformflächen (wie Fusion immer, auch wenn sie rund blieben). Aufbau, Kennungen und
//! Marken bleiben. Einzige Ausnahme: Angenäherte Schnittkanten, deren Restfehler beim Vergrößern
//! über die Toleranz wächst, werden auf ihren Flächen neu angenähert (`scale_fit`).
//!
//! Die Parameter bleiben dabei **nicht** stehen (Hauptachsen liegen im Bild woanders, bei schräger
//! Achse sind Randkreise keine Linien mit festem `v` mehr): Kantenbereiche werden mit ihrer Kurve
//! umgerechnet, der Bereich einer Fläche wird aus ihrem Rand neu bestimmt (Festlegung B).

use crate::affine::ellipse;
use crate::boolean::{FaceGeom, Seg, face_geom};
use crate::error::KernelError;
use crate::geometry::{Curve, Surface, UvRect};
use crate::rim::{PARAM_SNAP, rim_range};
use crate::scale_fit::fitted;
use crate::topology::{Edge, Face, Solid};
use planora_i18n::tr;
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DMat3, DMat4, DVec3, Frame, PI, TAU, Tolerance};

/// Faktoren, die sich relativ um höchstens so viel unterscheiden, sind gleich (nur Rundung).
const EQUAL_FACTORS: f64 = 1e-12;
/// Bis hierher schrumpft jedes Modell unter die Längentoleranz.
const TINY_FACTOR: f64 = 2e-12;
/// Durchläufe des Jacobi-Verfahrens; es konvergiert quadratisch, meist reichen vier.
const JACOBI_SWEEPS: usize = 30;

impl Solid {
    /// Streckt den Körper um `factors` entlang der Weltachsen; `point` bleibt liegen.
    ///
    /// Gleiche Faktoren sind eine Ähnlichkeit ([`Solid::transformed`]): Alle Flächen behalten ihre
    /// Art. Sonst werden Zylinder und Kegel rund oder elliptisch, je nach ihrem Querschnitt, Kugel
    /// und Torus Freiformflächen. Kennungen und Marken bleiben.
    ///
    /// Fehler: [`KernelError::InvalidScale`] (Faktor nicht größer als 0 oder nicht endlich),
    /// [`KernelError::InvalidDimension`] (ein Maß fiele unter die Längentoleranz),
    /// [`KernelError::ScaleMisfit`] (Kanten passen auch neu gerechnet nicht
    /// innerhalb der Modelltoleranz auf ihre Flächen).
    pub fn scaled(&self, point: DVec3, factors: DVec3) -> Result<Solid, KernelError> {
        if !(factors.is_finite() && factors.cmpgt(DVec3::ZERO).all()) {
            return Err(KernelError::InvalidScale);
        }
        if !point.is_finite() {
            return Err(KernelError::InvalidFrame);
        }
        let tol = Tolerance::default();
        let (least, most) = (factors.min_element(), factors.max_element());
        let shift = |k: DVec3| {
            let mut m = DMat4::from_scale(k);
            m.w_axis = (point - point * k).extend(1.0);
            m
        };
        // So klein gilt eine Matrix nicht mehr als Ähnlichkeit; genannt wird das zu kleine Maß.
        if most <= TINY_FACTOR {
            return Err(KernelError::InvalidDimension(largest(self) * most));
        }
        let out = if most - least <= EQUAL_FACTORS * most {
            self.transformed(&shift(DVec3::splat(factors.x)))?
        } else {
            self.stretched(&shift(factors), &tol)?
        };
        check_size(self, &out, least, &tol)?;
        fitted(self, out, most, &tol)
    }

    /// Bild unter der Streckung `m` (diagonal, alle Faktoren > 0).
    pub(crate) fn stretched(&self, m: &DMat4, tol: &Tolerance) -> Result<Solid, KernelError> {
        let mut out = Solid::new();
        for (_, v) in self.vertices.iter() {
            out.add_vertex(m.transform_point3(v.point));
        }
        for (_, e) in self.edges.iter() {
            let (curve, t0, t1) = edge_image(e, m)?;
            let (start, end) = out.counterpart_ends(e);
            out.add_edge(curve, t0, t1, start, end);
        }
        for (id, f) in self.faces.iter() {
            let old = face_geom(self, id);
            let face = out.counterpart_face(f);
            let id = out.add_face(Face {
                surface: surface_image(&old, m, tol)?,
                patch: None,
                ..face
            });
            if matches!(f.surface, Surface::Plane { .. }) {
                continue;
            }
            // Freiformflächen behalten ihre Parameter.
            if matches!(f.surface, Surface::Nurbs(_)) {
                out.faces[id].patch = f.patch;
                continue;
            }
            let mut new = face_geom(&out, id);
            new.same_sense = same_side(&old, &new, m);
            out.faces[id].same_sense = new.same_sense;
            out.faces[id].patch =
                Some(rim_range(&new).ok_or(KernelError::ScaleMisfit("face without a rim".into()))?);
        }
        out.shells = out.counterpart_shells(&self.shells);
        Ok(out)
    }
}

/// Bild einer Kante: die Kurve und ihr Bereich.
fn edge_image(e: &Edge, m: &DMat4) -> Result<(Curve, f64, f64), KernelError> {
    let image = e.curve.affine_image(m)?;
    let (t0, t1) = match &e.curve {
        Curve::Line { dir, .. } => {
            let k = m.transform_vector3(*dir).length();
            (e.t0 * k, e.t1 * k)
        }
        // Der Winkel verschiebt sich um einen festen Betrag.
        Curve::Circle { .. } | Curve::Ellipse { .. } => {
            let t0 = image.project(m.transform_point3(e.curve.point(e.t0)));
            (t0, t0 + (e.t1 - e.t0))
        }
        Curve::Nurbs(_) => (e.t0, e.t1),
    };
    Ok((image, t0, t1))
}

/// Trägerfläche des Bilds der Fläche `g`.
fn surface_image(g: &FaceGeom, m: &DMat4, tol: &Tolerance) -> Result<Surface, KernelError> {
    match &g.surface {
        Surface::Plane { frame } => plane_image(frame, m),
        Surface::Cylinder { frame, radius } => cylinder_image(frame, *radius, *radius, m, tol),
        Surface::EllipticCylinder {
            frame,
            major,
            minor,
        } => cylinder_image(frame, *major, *minor, m, tol),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => cone_image(frame, *radius, *slope, 1.0, m, tol),
        Surface::EllipticCone {
            frame,
            radius,
            slope,
            ratio,
        } => cone_image(frame, *radius, *slope, *ratio, m, tol),
        Surface::Sphere { frame, radius } => {
            let r = rim_range(g).ok_or(KernelError::ScaleMisfit("face without a rim".into()))?;
            let meridian = Meridian {
                axis: frame,
                seam: free_start(r.u0, r.u1),
                off_axis: 0.0,
                radius: *radius,
                span: (-0.5 * PI, 0.5 * PI),
                closed: false,
            };
            nurbs_image(&meridian.revolved()?, m)
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let r = rim_range(g).ok_or(KernelError::ScaleMisfit("face without a rim".into()))?;
            let (span, closed) = tube_span(&g.surface, &r)?;
            let meridian = Meridian {
                axis: frame,
                seam: free_start(r.u0, r.u1),
                off_axis: *major,
                radius: *minor,
                span,
                closed,
            };
            nurbs_image(&meridian.revolved()?, m)
        }
        Surface::Nurbs(_) => nurbs_image(&g.surface, m),
    }
}

/// Rahmen mit `z` und der zu `z` senkrechten Richtung, die `x` am nächsten liegt.
fn upright(origin: DVec3, x: DVec3, z: DVec3) -> Result<Frame, KernelError> {
    let x = (x - z * x.dot(z))
        .try_normalize()
        .ok_or(KernelError::InvalidFrame)?;
    Ok(Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    })
}

fn plane_image(frame: &Frame, m: &DMat4) -> Result<Surface, KernelError> {
    let (x, y) = (m.transform_vector3(frame.x), m.transform_vector3(frame.y));
    // Normalen bilden sich mit der Umkehrung ab; genauer als `x × y`, wenn beide fast
    // gleich liegen.
    let factors = DVec3::new(m.x_axis.x, m.y_axis.y, m.z_axis.z);
    let z = (frame.z / factors)
        .try_normalize()
        .ok_or(KernelError::InvalidFrame)?;
    let along = if x.length() >= y.length() {
        x
    } else {
        y.cross(z)
    };
    Ok(Surface::Plane {
        frame: upright(m.transform_point3(frame.origin), along, z)?,
    })
}

/// Bild des Zylinders mit den Halbachsen `a`, `b`: Die Achse ist das Bild der Achse, der
/// Querschnitt das Bild eines Querschnitts, entlang der neuen Achse geworfen.
fn cylinder_image(
    frame: &Frame,
    a: f64,
    b: f64,
    m: &DMat4,
    tol: &Tolerance,
) -> Result<Surface, KernelError> {
    let z = m.transform_vector3(frame.z).normalize();
    let radius = |d: DVec3| {
        let d = m.transform_vector3(d);
        d - z * d.dot(z)
    };
    let section = ellipse(
        m.transform_point3(frame.origin),
        radius(frame.x * a),
        radius(frame.y * b),
    )?;
    let (f, major, minor) = match section {
        Curve::Circle { frame, radius } => (frame, radius, radius),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => (frame, major, minor),
        Curve::Line { .. } | Curve::Nurbs(_) => unreachable!("a cross-section is a conic"),
    };
    Surface::elliptic_cylinder(upright(f.origin, f.x, z)?, major, minor, tol)
}

/// Bild des Kegels mit den Halbachsen `r + s·v` und `k·(r + s·v)`. Vor der Abbildung gilt an der
/// Spitze `Q = x²+ (y/k)² − (s·z)² = 0`; danach gilt `M⁻ᵀ Q M⁻¹`. Ihre Eigenvektoren sind die
/// Achsen des Bilds, die Drehachse gehört zum einzigen negativen Eigenwert.
fn cone_image(
    frame: &Frame,
    radius: f64,
    slope: f64,
    ratio: f64,
    m: &DMat4,
    tol: &Tolerance,
) -> Result<Surface, KernelError> {
    if slope == 0.0 {
        return cylinder_image(frame, radius, radius * ratio, m, tol);
    }
    let apex = m.transform_point3(frame.origin - frame.z * (radius / slope));
    let back = DMat3::from_mat4(*m).inverse();
    let axes = DMat3::from_cols(frame.x, frame.y / ratio, frame.z * slope).transpose() * back;
    let signs = DMat3::from_diagonal(DVec3::new(1.0, 1.0, -1.0));
    let (values, vectors) = symmetric_axes(axes.transpose() * signs * axes);
    let k = (0..3)
        .min_by(|&i, &j| values[i].total_cmp(&values[j]))
        .unwrap_or(2);
    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
    if !(values[k] < 0.0 && values[i] > 0.0 && values[j] > 0.0) {
        return Err(KernelError::ScaleMisfit("not a cone".into()));
    }
    // Das Bild der alten Achse läuft im Inneren desselben Mantels: Die Seite der Spitze, und
    // damit das Vorzeichen der Neigung, bleibt.
    let along = m.transform_vector3(frame.z);
    let z = vectors[k] * vectors[k].dot(along).signum();
    let reach = |l: f64| (-values[k] / l).sqrt();
    let (ri, rj) = (reach(values[i]), reach(values[j]));
    let (x, long, short) = if ri >= rj {
        (vectors[i], ri, rj)
    } else {
        (vectors[j], rj, ri)
    };
    // Beim runden Kegel ist die Richtung von x unbestimmt: möglichst die alte.
    let round = long - short <= tol.angular * long;
    let x = if round {
        m.transform_vector3(frame.x)
    } else {
        x
    };
    // Ursprung auf der neuen Achse neben dem Bild des alten.
    let v = (m.transform_point3(frame.origin) - apex).dot(z);
    let steep = long * slope.signum();
    Surface::elliptic_cone(
        upright(apex + z * v, x, z)?,
        steep * v,
        steep,
        short / long,
        tol,
    )
}

/// Eigenwerte und -vektoren einer symmetrischen Matrix (zyklisches Jacobi-Verfahren).
pub(crate) fn symmetric_axes(mut a: DMat3) -> ([f64; 3], [DVec3; 3]) {
    let mut v = DMat3::IDENTITY;
    for _ in 0..JACOBI_SWEEPS {
        let mut done = true;
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            let (app, aqq, apq) = (a.col(p)[p], a.col(q)[q], a.col(q)[p]);
            // Vergleich mit beiden Diagonalwerten: hält auch kleine Eigenwerte genau.
            if apq.abs() <= f64::EPSILON * (app.abs() * aqq.abs()).sqrt() {
                continue;
            }
            done = false;
            let theta = (aqq - app) / (2.0 * apq);
            let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let mut turn = DMat3::IDENTITY;
            turn.col_mut(p)[p] = c;
            turn.col_mut(q)[q] = c;
            turn.col_mut(q)[p] = t * c;
            turn.col_mut(p)[q] = -t * c;
            a = turn.transpose() * a * turn;
            v *= turn;
        }
        if done {
            break;
        }
    }
    (
        [a.x_axis.x, a.y_axis.y, a.z_axis.z],
        [v.x_axis, v.y_axis, v.z_axis],
    )
}

fn nurbs_image(s: &Surface, m: &DMat4) -> Result<Surface, KernelError> {
    let Surface::Nurbs(d) = s else {
        unreachable!("only called with freeform surfaces")
    };
    let d = d.transformed(|p| m.transform_point3(p))?;
    Ok(Surface::Nurbs(std::sync::Arc::new(d)))
}

/// Beginn einer Umdrehung, die den Bereich `a … b` nicht zerschneidet: Deckt er sie ganz, liegt
/// die Naht an seinem Anfang (dort läuft die Nahtkante), sonst gegenüber seiner Mitte.
fn free_start(a: f64, b: f64) -> f64 {
    if b - a >= TAU * (1.0 - PARAM_SNAP) {
        a
    } else {
        0.5 * (a + b) - PI
    }
}

/// Bereich des Rohrwinkels für die Freiformfläche eines Torus und ob sie sich dort schließt. Beim
/// Horn- und Spindeltorus schneidet das Rohr die Achse; die Fläche liegt auf einer Seite davon, und
/// nur diese Seite wird gebildet (mit Polen an den Enden).
fn tube_span(torus: &Surface, r: &UvRect) -> Result<((f64, f64), bool), KernelError> {
    let poles = torus.pole_vs();
    let Some(&a) = poles.last() else {
        let start = free_start(r.v0, r.v1);
        return Ok(((start, start + TAU), true));
    };
    let mid = 0.5 * (r.v0 + r.v1);
    let near = mid - TAU * (mid / TAU).round();
    let (lo, hi) = if near.abs() <= a {
        (-a, a)
    } else {
        (a, TAU - a)
    };
    let turns = ((mid - 0.5 * (lo + hi)) / TAU).round() * TAU;
    let (lo, hi) = (lo + turns, hi + turns);
    let slack = PARAM_SNAP * TAU;
    if r.v0 < lo - slack || r.v1 > hi + slack {
        return Err(KernelError::InvalidSurface(tr!(
            "kernel-surface-inner-pole"
        )));
    }
    Ok(((lo, hi), false))
}

/// Halbkreis oder Rohrkreis, der um `axis.z` gedreht eine Kugel oder einen Torus ergibt.
struct Meridian<'a> {
    axis: &'a Frame,
    /// Winkel um die Achse, an dem die Naht liegt.
    seam: f64,
    /// Abstand des Kreismittelpunkts von der Achse.
    off_axis: f64,
    radius: f64,
    span: (f64, f64),
    /// Schließt sich der Kreis?
    closed: bool,
}

impl Meridian<'_> {
    fn revolved(&self) -> Result<Surface, KernelError> {
        let f = self.axis;
        let x = f.x * self.seam.cos() + f.y * self.seam.sin();
        let circle = NurbsCurve::elliptic_arc(
            f.origin + x * self.off_axis,
            x * self.radius,
            f.z * self.radius,
            self.span.0,
            // `start + TAU − start` rundet manchmal knapp über einen vollen Umlauf.
            if self.closed {
                TAU
            } else {
                (self.span.1 - self.span.0).min(TAU)
            },
        )
        .map_err(|e| KernelError::InvalidCurve(e.to_string()))?;
        let s = NurbsSurface::revolve(&circle, f.origin, f.z, 0.0, TAU)
            .map_err(|e| KernelError::InvalidSurface(e.to_string()))?;
        Surface::nurbs(s, true, self.closed)
    }
}

/// `same_sense` des Bilds `new` der Fläche `old`: Außen bleibt außen.
fn same_side(old: &FaceGeom, new: &FaceGeom, m: &DMat4) -> bool {
    let factors = DVec3::new(m.x_axis.x, m.y_axis.y, m.z_axis.z);
    // Deutlichste Randmitte; an einem Pol ist die Normale unbestimmt.
    let agreement = old
        .loops
        .iter()
        .flatten()
        .map(|s| {
            let p = s.at(0.5);
            let (u, v) = old.surface.project(p);
            let n = (old.surface.normal(u, v) / factors).normalize_or_zero();
            let (u, v) = new.surface.project(m.transform_point3(p));
            n.dot(new.surface.normal(u, v))
        })
        .filter(|d| d.is_finite())
        .fold(
            0.0,
            |best: f64, d| if d.abs() > best.abs() { d } else { best },
        );
    old.same_sense == (agreement >= 0.0)
}

/// Längste Kante, für Meldungen.
fn largest(s: &Solid) -> f64 {
    let length = |e: &Edge| Seg::new(e.curve.clone(), e.t0, e.t1).length();
    s.edges.iter().map(|(_, e)| length(e)).fold(0.0, f64::max)
}

/// Lehnt Ergebnisse ab, bei denen ein Maß unter die Längentoleranz fällt (wie bei den
/// Grundkörpern). `least` ist der kleinste Faktor.
fn check_size(old: &Solid, new: &Solid, least: f64, tol: &Tolerance) -> Result<(), KernelError> {
    let large_enough = |x: f64| {
        if x > tol.linear {
            Ok(())
        } else {
            Err(KernelError::InvalidDimension(x))
        }
    };
    for ((_, a), (_, b)) in old.edges.iter().zip(new.edges.iter()) {
        if a.is_point() {
            continue;
        }
        let length = |e: &Edge| Seg::new(e.curve.clone(), e.t0, e.t1).length();
        let after = length(b);
        if after <= tol.linear && length(a) > tol.linear {
            return Err(KernelError::InvalidDimension(after));
        }
        match &b.curve {
            Curve::Circle { radius, .. } => large_enough(*radius)?,
            Curve::Ellipse { major, minor, .. } => large_enough(major.min(*minor))?,
            Curve::Line { .. } | Curve::Nurbs(_) => {}
        }
    }
    for ((_, a), (_, b)) in old.faces.iter().zip(new.faces.iter()) {
        match &b.surface {
            Surface::Cylinder { radius, .. } => large_enough(*radius)?,
            Surface::EllipticCylinder { minor, .. } => large_enough(*minor)?,
            _ => {}
        }
        // Höhe des Mantels: Ein flach gedrückter Kegel hat lange Kanten und große Halbachsen.
        if !matches!(b.surface, Surface::Nurbs(_))
            && let (Some(before), Some(after)) = (a.patch, b.patch)
            && (before.v1 - before.v0).abs() > tol.linear
        {
            large_enough(after.v1 - after.v0)?;
        }
        // Kugel und Rohr: Die dünnste Stelle liegt entlang der am stärksten gestauchten Achse.
        if let Surface::Sphere { radius, .. } | Surface::Torus { minor: radius, .. } = &a.surface {
            large_enough(radius * least)?;
        }
    }
    Ok(())
}
