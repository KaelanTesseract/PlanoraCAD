//! Achsen auf Körperflächen exakt projiziert (M-B7, gemessen an Zylinder, Kegelstumpf und ebener
//! Fläche): Das Bild einer Geraden liegt in einer Ebene, sein Träger ist deshalb der Schnitt
//! dieser Ebene mit der Fläche, also Linie, Kreis, Ellipse oder ein anderer Kegelschnitt.
//!
//! - **„Entlang Vektor“:** Ebene durch Achse und Vektor. Wie in Fusion zählen alle Stücke im
//!   Streifen über der Strecke, auch auf der Rückseite der Fläche.
//! - **„Nächster Punkt“:** nur auf ebenen Flächen und wenn die Achse mit der Flächenachse in einer
//!   Ebene liegt. Dann sind alle Lote parallel und das Bild ist ein Stück einer Mantellinie. In
//!   jeder anderen Lage ist es keine einfache Kurve und bleibt ein Spline.

use planora_kernel::boolean::{
    Containment, FaceGeom, SurfaceIntersection, intersect_bounded, plane_cone_conic,
    point_in_face_at,
};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec2, DVec3, Frame, TAU, Tolerance};

/// Eine getrimmte Körperfläche als Ziel.
pub(crate) struct FaceTrim<'a> {
    pub(crate) geom: &'a FaceGeom,
    pub(crate) polys: &'a [Vec<DVec2>],
    /// Hüllquader des Körpers (nur bei „Entlang Vektor“ bekannt).
    pub(crate) bounds: Option<(DVec3, DVec3)>,
}

/// Ein Kurvenstück in Weltkoordinaten.
pub(crate) type Piece = (Curve, f64, f64);

/// Proben je Träger, zwischen denen ein Wechsel von innen nach außen gesucht wird.
const PROBES: usize = 512;
/// Halbierungen je Ende eines Stücks.
const BISECTIONS: usize = 60;
/// Kleinster Sinus zwischen zwei Richtungen, die nicht als parallel gelten.
const PARALLEL: f64 = 1e-9;

/// Die Strecke `a … b` auf der Fläche; `None`, wenn es kein exaktes Bild gibt.
pub(crate) fn segment_on_face(
    face: &FaceTrim,
    (a, b): (DVec3, DVec3),
    dir: Option<DVec3>,
    tol: &Tolerance,
) -> Option<Vec<Piece>> {
    let Some(d) = dir else {
        let (d, side) = foot_direction(&face.geom.surface, a, b, tol)?;
        let mut out = strip_section(face, (a, b), d, tol)?;
        if let Some((origin, radial)) = side {
            // Von den beiden Mantellinien der Ebene zählt die auf der Seite der Achse.
            out.retain(|(c, t0, t1)| (c.point(0.5 * (t0 + t1)) - origin).dot(radial) > 0.0);
        }
        return Some(out);
    };
    strip_section(face, (a, b), d, tol)
}

/// Gemeinsame Richtung der Lote von `a … b` auf die Fläche, bei einem Mantel dazu Ursprung und
/// Radialrichtung der Seite, auf der die Strecke liegt.
fn foot_direction(
    surface: &Surface,
    a: DVec3,
    b: DVec3,
    tol: &Tolerance,
) -> Option<(DVec3, Option<(DVec3, DVec3)>)> {
    let (frame, slope) = match surface {
        Surface::Plane { frame } => return Some((frame.z, None)),
        Surface::Cylinder { frame, .. } => (frame, 0.0),
        Surface::Cone { frame, slope, .. } => (frame, *slope),
        _ => return None,
    };
    let across = |p: DVec3| {
        let w = p - frame.origin;
        w - frame.z * w.dot(frame.z)
    };
    let (ra, rb) = (across(a), across(b));
    let far = if ra.length() >= rb.length() { ra } else { rb };
    let radial = far.normalize_or_zero();
    // Beide Enden auf derselben Seite der Flächenachse und in einer Ebene mit ihr.
    let coplanar = |r: DVec3| (r - radial * r.dot(radial)).length() <= tol.linear;
    let beside = |r: DVec3| r.dot(radial) > tol.linear;
    (radial != DVec3::ZERO && [ra, rb].into_iter().all(|r| coplanar(r) && beside(r))).then(|| {
        let normal = (radial - frame.z * slope).normalize();
        (normal, Some((frame.origin, radial)))
    })
}

/// Der Schnitt der Ebene durch `a … b` und `d` mit der Fläche, beschnitten auf die Fläche und den
/// Streifen, der entlang `d` über der Strecke liegt.
fn strip_section(
    face: &FaceTrim,
    (a, b): (DVec3, DVec3),
    d: DVec3,
    tol: &Tolerance,
) -> Option<Vec<Piece>> {
    let n = (b - a).cross(d);
    if n.length() <= PARALLEL * (b - a).length() {
        return None;
    }
    let along = |p: DVec3| (p - a).cross(d).dot(n) / n.length_squared();
    let slack = tol.linear / (b - a).length();
    let surface = &face.geom.surface;
    let inside = |p: DVec3| {
        let s = along(p);
        s >= -slack
            && s <= 1.0 + slack
            && point_in_face_at(face.geom, face.polys, p, surface.project(p), tol)
                != Containment::Outside
    };
    let mut out = Vec::new();
    for c in carriers(face, &Frame::from_origin_normal(a, n.normalize()), tol)? {
        let (t0, t1) = match &c {
            // Bis zu den Rändern des Streifens; längs `d` gibt es kein eindeutiges Bild.
            Curve::Line { .. } => {
                let (s0, s1) = (along(c.point(0.0)), along(c.point(1.0)));
                let k = s1 - s0;
                if (k * (b - a).length()).abs() <= PARALLEL {
                    continue;
                }
                let (x, y) = (-s0 / k, (1.0 - s0) / k);
                (x.min(y), x.max(y))
            }
            Curve::Circle { .. } | Curve::Ellipse { .. } => (0.0, TAU),
            Curve::Nurbs(n) => n.domain(),
        };
        let parts = clip(&c, t0, t1, &inside);
        out.extend(parts.into_iter().map(|(x, y)| (c.clone(), x, y)));
    }
    out.retain(|(c, t0, t1)| c.point(*t0).distance(c.point(0.5 * (t0 + t1))) > tol.linear);
    Some(out)
}

/// Trägerkurven des Schnitts der Ebene mit der unbeschnittenen Fläche.
fn carriers(face: &FaceTrim, plane: &Frame, tol: &Tolerance) -> Option<Vec<Curve>> {
    let surface = &face.geom.surface;
    let cut = Surface::Plane { frame: *plane };
    let found = match surface {
        Surface::Cone {
            frame,
            radius,
            slope,
        } => match intersect_bounded(&cut, &[], surface, &[], tol) {
            SurfaceIntersection::Unsupported => {
                plane_cone_conic(plane, frame, *radius, *slope, face.bounds?, tol)
            }
            other => other,
        },
        Surface::Plane { .. } | Surface::Cylinder { .. } => {
            intersect_bounded(&cut, &[], surface, &[], tol)
        }
        _ => return None,
    };
    match found {
        SurfaceIntersection::Curves(cs) => Some(cs),
        SurfaceIntersection::None => Some(Vec::new()),
        _ => None,
    }
}

/// Die Teile von `c(t0 … t1)`, deren Punkte `inside` erfüllen. Ein ganz erfüllter Kreis bleibt ganz;
/// ein teilweise erfüllter beginnt außerhalb, damit kein Stück an der Naht zerfällt.
fn clip(c: &Curve, t0: f64, t1: f64, inside: &impl Fn(DVec3) -> bool) -> Vec<(f64, f64)> {
    let step = (t1 - t0) / PROBES as f64;
    let at = |t: f64| inside(c.point(t));
    let mut start = t0;
    if c.period().is_some() {
        match (0..PROBES).map(|i| t0 + step * i as f64).find(|t| !at(*t)) {
            Some(t) => start = t,
            None => return vec![(t0, t1)],
        }
    }
    let border = |mut x: f64, mut y: f64, first: bool| {
        // `x` hat den Zustand `first`, `y` den anderen.
        for _ in 0..BISECTIONS {
            let m = 0.5 * (x + y);
            if at(m) == first {
                x = m;
            } else {
                y = m;
            }
        }
        if first { x } else { y }
    };
    let mut out = Vec::new();
    let mut open = at(start).then_some(start);
    let mut before = start;
    for i in 1..=PROBES {
        let t = start + step * i as f64;
        match (open, at(t)) {
            (None, true) => open = Some(border(before, t, false)),
            (Some(s), false) => {
                out.push((s, border(before, t, true)));
                open = None;
            }
            _ => {}
        }
        before = t;
    }
    if let Some(s) = open {
        out.push((s, before));
    }
    out
}
