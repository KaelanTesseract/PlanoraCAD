//! Genaue achsenparallele Hülle eines Körpers (TP 10 Nacharbeit N1).
//!
//! Anders als die Netzhülle (die Sehnen des Netzes liegen innen, ein Zylinder r 15 wäre
//! 29,95 breit) erreicht diese Hülle die wahren Extremwerte: Kanten über ihre genaue Hülle,
//! Kugel und Torus über ihre analytischen Extrempunkte im Inneren der Fläche. Bei
//! Freiformflächen und -kanten bleibt nur eine Näherung von innen; das meldet
//! `exact == false`.

use crate::boolean::uv::{Containment, FaceAccel, face_geom, point_in_face_at_with};
use crate::geometry::{Curve, Surface};
use crate::ids::Id;
use crate::topology::{Face, Solid};
use planora_math::{DVec3, Frame, PI, TAU, Tolerance};

/// Zahl der Kurvenpunkte einer Freiformkante (Enden eingeschlossen).
const NURBS_EDGE_SAMPLES: usize = 64;
/// Zahl der Punkte auf dem Scheitelkreis eines Torus, dessen Achse längs einer Weltachse liegt.
const TORUS_RING_SAMPLES: usize = 16;

/// Achsenparallele Hülle `min … max`; `exact == false`, wenn sie nur von innen genähert ist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExactBounds {
    pub min: DVec3,
    pub max: DVec3,
    pub exact: bool,
}

/// Genaue Hülle: Vereinigung aus Ecken, genauen Kantenhüllen (Kreis/Ellipse über ihre
/// Scheitel, NURBS über Kurvenpunkte), `points` (Netzpunkte) und den Extrempunkten im Inneren
/// von Kugel- und Torusflächen, soweit sie in der beschnittenen Fläche liegen.
/// `exact == false`, sobald eine NURBS-Fläche oder NURBS-Kante beteiligt ist.
///
/// Ebene, Zylinder und Kegel (auch elliptisch) erreichen ihr Äußerstes immer am Rand und
/// liefern keine Innenpunkte.
/// Alle Punkte liegen auf dem Körper, Netzpunkte höchstens um den Sehnenfehler des Netzes
/// daneben: Die Hülle ist nie merklich zu groß. `None` bei leerem Körper oder nicht endlichen
/// Werten.
pub fn exact_bounds(solid: &Solid, points: &[DVec3], tol: &Tolerance) -> Option<ExactBounds> {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    let mut exact = true;
    let add = |lo: &mut DVec3, hi: &mut DVec3, p: DVec3| {
        *lo = lo.min(p);
        *hi = hi.max(p);
    };
    for (_, v) in solid.vertices.iter() {
        add(&mut lo, &mut hi, v.point);
    }
    for p in points {
        add(&mut lo, &mut hi, *p);
    }
    for (_, e) in solid.edges.iter() {
        if let Curve::Nurbs(_) = e.curve {
            exact = false;
        }
        for p in curve_extremes(&e.curve, e.t0, e.t1) {
            add(&mut lo, &mut hi, p);
        }
    }
    for (id, f) in solid.faces.iter() {
        let candidates: Vec<Vec<DVec3>> = match &f.surface {
            Surface::Sphere { frame, radius } => sphere_extremes(frame, *radius),
            Surface::Torus {
                frame,
                major,
                minor,
            } => torus_extremes(frame, *major, *minor),
            Surface::Nurbs(_) => {
                exact = false;
                continue;
            }
            // Aus Geraden gebildet: Das Äußerste liegt am Rand.
            Surface::Plane { .. }
            | Surface::Cylinder { .. }
            | Surface::Cone { .. }
            | Surface::EllipticCylinder { .. }
            | Surface::EllipticCone { .. } => continue,
        };
        // Fläche und Hilfen (Randpolygone, Kantenindex) sind teuer; sie entstehen erst, wenn eine Gruppe die Hülle
        // überhaupt erweitern könnte.
        let mut prepared = None;
        for group in candidates {
            // Liegen alle Punkte der Gruppe schon in der Hülle, ändert sie weder die Hülle noch
            // die Genauigkeit: Alle Punkte einer Gruppe haben denselben Wert in ihrer
            // Richtung, und der reicht nicht über die Hülle hinaus.
            if group.iter().all(|p| p.cmpge(lo).all() && p.cmple(hi).all()) {
                continue;
            }
            let (geom, accel) =
                prepared.get_or_insert_with(|| (face_geom(solid, id), FaceAccel::new()));
            // Eine Gruppe beschreibt dasselbe Extrem (gleicher Wert längs der Achse). Tastet sie
            // einen ganzen Extremkreis ab und trifft keiner ihrer Punkte die Fläche, kann das
            // Extrem trotzdem zwischen ihnen in der Fläche liegen: dann nicht genau.
            let mut hit = false;
            for p in &group {
                let uv = geom.surface.project(*p);
                if point_in_face_at_with(geom, accel, *p, uv, tol) != Containment::Outside {
                    add(&mut lo, &mut hi, *p);
                    hit = true;
                }
            }
            if !hit && group.len() > 1 {
                exact = false;
            }
        }
    }
    (lo.is_finite() && hi.is_finite()).then_some(ExactBounds {
        min: lo,
        max: hi,
        exact,
    })
}

/// Punkte, deren Hülle die Hülle des Kurvenstücks `t0 … t1` ist: Geraden über ihre Enden,
/// Kreis und Ellipse über Enden und Scheitel im Bereich (genau), Freiformkurven über
/// [`NURBS_EDGE_SAMPLES`] Kurvenpunkte (von innen genähert; die Kontrollpunkte lägen außen).
pub(crate) fn curve_extremes(curve: &Curve, t0: f64, t1: f64) -> Vec<DVec3> {
    curve_extremes_along(curve, t0, t1, &[DVec3::X, DVec3::Y, DVec3::Z])
}

/// Wie `curve_extremes`, aber für die Hülle entlang der Richtungen `dirs`.
pub fn curve_extremes_along(curve: &Curve, t0: f64, t1: f64, dirs: &[DVec3]) -> Vec<DVec3> {
    let mut out = vec![curve.point(t0), curve.point(t1)];
    let (frame, ax, ay) = match curve {
        Curve::Line { .. } => return out,
        Curve::Circle { frame, radius } => (frame, *radius, *radius),
        Curve::Ellipse {
            frame,
            major,
            minor,
        } => (frame, *major, *minor),
        Curve::Nurbs(_) => {
            let n = NURBS_EDGE_SAMPLES - 1;
            out.extend((1..n).map(|i| curve.point(t0 + (t1 - t0) * i as f64 / n as f64)));
            return out;
        }
    };
    // Koordinate längs d: o + ax·(x·d)·cos t + ay·(y·d)·sin t = o + A·cos(t − φ);
    // Scheitel bei t = φ + mπ.
    let (tmin, tmax) = (t0.min(t1), t0.max(t1));
    let full = tmax - tmin >= TAU;
    for d in dirs {
        let (c, s) = (ax * frame.x.dot(*d), ay * frame.y.dot(*d));
        let phi = s.atan2(c);
        let (first, last) = if full {
            (0, 1)
        } else {
            (
                ((tmin - phi) / PI).ceil() as i64,
                ((tmax - phi) / PI).floor() as i64,
            )
        };
        for m in first..=last.min(first + 2) {
            out.push(curve.point(phi + m as f64 * PI));
        }
    }
    out
}

/// Kugel: je Weltrichtung `±e_k` ein Punkt `origin ± r·e_k` (jeder eine eigene Gruppe).
pub(crate) fn sphere_extremes(frame: &Frame, radius: f64) -> Vec<Vec<DVec3>> {
    let r = radius.abs();
    directions().map(|d| vec![frame.origin + d * r]).collect()
}

/// Torus mit Achse `z`: Für die Richtung `d` liegt das Äußerste bei
/// `origin + R·d⊥/|d⊥| + r·d` (`d⊥` = Anteil von `d` quer zur Achse). Ist `d` parallel zur
/// Achse, ist es ein ganzer Kreis; dann [`TORUS_RING_SAMPLES`] gleich verteilte Punkte darauf.
pub(crate) fn torus_extremes(frame: &Frame, major: f64, minor: f64) -> Vec<Vec<DVec3>> {
    let (big, small) = (major.abs(), minor.abs());
    directions()
        .map(|d| {
            let across = d - frame.z * d.dot(frame.z);
            let len = across.length();
            if len > 1e-12 {
                vec![frame.origin + across / len * big + d * small]
            } else {
                (0..TORUS_RING_SAMPLES)
                    .map(|i| {
                        let a = TAU * i as f64 / TORUS_RING_SAMPLES as f64;
                        let rho = frame.x * a.cos() + frame.y * a.sin();
                        frame.origin + rho * big + d * small
                    })
                    .collect()
            }
        })
        .collect()
}

/// Die sechs Richtungen `±e_x, ±e_y, ±e_z`.
fn directions() -> impl Iterator<Item = DVec3> {
    [DVec3::X, DVec3::Y, DVec3::Z]
        .into_iter()
        .flat_map(|e| [e, -e])
}

/// Hülle einer einzelnen Fläche; bei gekrümmten kann sie etwas größer sein.
pub fn face_bounds(solid: &Solid, face: Id<Face>, tol: &Tolerance) -> (DVec3, DVec3) {
    crate::boolean::face_box(&crate::boolean::face_geom(solid, face), tol)
}
