//! Schnitte mit elliptischen Zylindern und Kegeln (TP 9 E3).
//!
//! Eine Streckung entlang der kleinen Halbachse macht die elliptische Fläche rund
//! ([`Surface::round_map`]). Ist die andere Fläche darin eben oder rund, rechnet der vorhandene
//! exakte Weg im **runden Raum**, und die Kurven kommen mit [`Curve::affine_image`] zurück. Alle
//! anderen Paare gehen über die exakte Freiformfläche ([`super::general`]).
//!
//! **Toleranzen gelten im wirklichen Raum.** Der runde Raum ist entlang der kleinen Halbachse um
//! `1/k` länger. Zwei Folgen:
//! - Ein Fehler wird auf dem Rückweg höchstens kleiner. Was die runden Wege mit `tol` rechnen,
//!   hält also auch hier.
//! - Eine Lücke von `tol` kann im runden Raum `tol/k` groß sein. Ob sich zwei Flächen berühren,
//!   zusammenfallen oder verfehlen, entscheidet darum immer diese Datei, bevor sie rechnet; eine
//!   Lage innerhalb der Toleranz wird auf die genaue Lage gerückt.

use super::general::{bounded_nurbs, conic_bounds, intersect_general};
use super::nurbs_ssi::intersect_nurbs_within;
use super::section::{conic_is_ellipse, plane_cone_conic};
use super::surfsurf::{ANG, SurfaceIntersection, dist_to_axis, intersect_surfaces};
use crate::elliptic::EllipticShape;
use crate::geometry::{Curve, Surface};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_math::{DVec3, Frame, TAU, Tolerance};

/// Punkte je Querschnitt beim Vergleich zweier Mäntel.
const RING: usize = 16;
/// Stichproben je Richtung beim Vergleich mit einer Freiformfläche (wie im Schnittrechner).
const GRID: usize = 10;
/// Fehlerschranke der angenäherten Schnittkurven (mm): enger als bei Freiformflächen, damit sie wie
/// die exakten Kurven innerhalb 1e-6 auf beiden Flächen liegen.
pub(super) const ELLIPTIC_FIT_TOL: f64 = 1e-6;
/// Quader ohne Grenze für Kegelschnitte, die keine brauchen (Ellipsen).
const UNBOUNDED: f64 = 1e30;

/// Schnitt zweier Flächen, von denen mindestens eine elliptisch ist, ohne Kenntnis ihrer Ränder.
/// `Unsupported` wie bei runden Flächen, wenn der Weg eine Begrenzung braucht (Parabel, Hyperbel,
/// Paare ohne gemeinsame Streckung): dann [`intersect_bounded`].
pub(super) fn intersect_elliptic(a: &Surface, b: &Surface, tol: &Tolerance) -> SurfaceIntersection {
    let (e, other) = if a.is_elliptic() { (a, b) } else { (b, a) };
    match other {
        Surface::Plane { frame } => plane_section(frame, e, None, tol),
        Surface::Nurbs(d) => freeform_section(e, other, d, tol),
        Surface::Sphere { .. } | Surface::Torus { .. } => SurfaceIntersection::Unsupported,
        Surface::Cylinder { .. }
        | Surface::Cone { .. }
        | Surface::EllipticCylinder { .. }
        | Surface::EllipticCone { .. } => {
            if same_mantle(e, other, tol) {
                SurfaceIntersection::Coincident
            } else {
                common_stretch(e, other, tol)
            }
        }
    }
}

/// Schnitt zweier Flächen mit Punkten `pts_a`, `pts_b` auf den Rändern ihrer Körperflächen; sie
/// begrenzen Mäntel entlang ihrer Achse. Für Paare mit elliptischer Fläche der vollständige Weg:
/// exakt, wo es geht, sonst über die Freiformfläche. Ebene, Kugel, Torus und Freiformfläche
/// brauchen keine Punkte. Ohne elliptische Fläche: [`intersect_surfaces`], danach der allgemeine
/// Weg (die exakten Wege der Booleschen Operationen dazwischen fehlen).
pub fn intersect_bounded(
    a: &Surface,
    pts_a: &[DVec3],
    b: &Surface,
    pts_b: &[DVec3],
    tol: &Tolerance,
) -> SurfaceIntersection {
    let found = match (a, b) {
        (Surface::Plane { frame }, e) if e.is_elliptic() => {
            plane_section(frame, e, Some(pts_b), tol)
        }
        (e, Surface::Plane { frame }) if e.is_elliptic() => {
            plane_section(frame, e, Some(pts_a), tol)
        }
        _ => intersect_surfaces(a, b, tol),
    };
    if matches!(found, SurfaceIntersection::Unsupported) {
        intersect_general(a, pts_a, b, pts_b, tol).unwrap_or(SurfaceIntersection::Unsupported)
    } else {
        found
    }
}

/// Bringt die Kurven aus dem runden Raum der Fläche `e` zurück.
fn back(e: &Surface, found: SurfaceIntersection, tol: &Tolerance) -> SurfaceIntersection {
    let SurfaceIntersection::Curves(cs) = found else {
        return found;
    };
    let Some(m) = e.round_unmap() else {
        return SurfaceIntersection::Unsupported;
    };
    let Ok(cs) = cs
        .iter()
        .map(|c| c.affine_image(&m))
        .collect::<Result<Vec<_>, _>>()
    else {
        return SurfaceIntersection::Unsupported;
    };
    // Schmaler als die Toleranz: Die Flächen durchdringen sich nicht messbar (dicht an der Spitze).
    let vanishing = |c: &Curve| match c {
        Curve::Circle { radius, .. } => *radius <= tol.linear,
        Curve::Ellipse { minor, .. } => *minor <= tol.linear,
        Curve::Line { .. } | Curve::Nurbs(_) => false,
    };
    if cs.iter().all(vanishing) {
        SurfaceIntersection::Touch
    } else {
        SurfaceIntersection::Curves(cs)
    }
}

/// `v`, entlang der Einheitsrichtung `y` auf das `factor`-Fache gestreckt.
fn stretched(v: DVec3, y: DVec3, factor: f64) -> DVec3 {
    v + y * ((factor - 1.0) * v.dot(y))
}

/// Wirklicher Abstand zweier Ebenen, die im runden Raum die Einheitsnormale `n` und den Abstand
/// `gap` haben. Das gilt auch für zwei Flächen kurz vor der Berührung: Dort sind ihre
/// Tangentialebenen parallel, im runden wie im wirklichen Raum.
fn real_gap(shape: &EllipticShape, n: DVec3, gap: f64) -> f64 {
    gap / stretched(n, shape.frame.y, 1.0 / shape.ratio).length()
}

// ---- Ebene ----

/// Ebene gegen elliptische Fläche. `pts`: Randpunkte der elliptischen Fläche, nur für Parabel und
/// Hyperbel nötig.
fn plane_section(
    plane: &Frame,
    e: &Surface,
    pts: Option<&[DVec3]>,
    tol: &Tolerance,
) -> SurfaceIntersection {
    let (Some(shape), Some(m)) = (e.elliptic_shape(), e.round_map()) else {
        return SurfaceIntersection::Unsupported;
    };
    // Dieselbe Ebene durch `p` mit der wirklichen Normalen `n`, im runden Raum.
    let in_round = |p: DVec3, n: DVec3| {
        let n = stretched(n, shape.frame.y, shape.ratio).normalize();
        Frame::from_origin_normal(m.transform_point3(p), n)
    };
    let round = rounded(&shape, shape.frame);
    let found = if shape.slope == 0.0 {
        cylinder_section(&shape, plane, in_round, &round, tol)
    } else {
        let bounds = pts.and_then(|p| conic_bounds(e, p));
        cone_section(&shape, plane, in_round, &round, bounds, tol)
    };
    on_the_mantle(&shape, back(e, found, tol))
}

fn cylinder_section(
    shape: &EllipticShape,
    plane: &Frame,
    in_round: impl Fn(DVec3, DVec3) -> Frame,
    round: &Surface,
    tol: &Tolerance,
) -> SurfaceIntersection {
    let f = &shape.frame;
    let across = plane.z.dot(f.z);
    let cut = if across.abs() < ANG {
        // Längs der Achse: Die Ebene berührt, wo sie so weit entfernt ist, wie die Ellipse reicht.
        let n = (plane.z - f.z * across).normalize();
        let dist = n.dot(f.origin - plane.origin);
        let reach = shape.radius * n.dot(f.x).hypot(shape.ratio * n.dot(f.y));
        let gap = dist.abs() - reach;
        if gap > tol.linear {
            return SurfaceIntersection::None;
        }
        if gap >= -tol.linear {
            return SurfaceIntersection::Touch;
        }
        in_round(f.origin - n * dist, n)
    } else {
        in_round(plane.origin, plane.z)
    };
    intersect_surfaces(&Surface::Plane { frame: cut }, round, tol)
}

fn cone_section(
    shape: &EllipticShape,
    plane: &Frame,
    in_round: impl Fn(DVec3, DVec3) -> Frame,
    round: &Surface,
    bounds: Option<(DVec3, DVec3)>,
    tol: &Tolerance,
) -> SurfaceIntersection {
    // Rahmen, Radius und Steigung sind im runden Raum dieselben.
    let f = &shape.frame;
    let (axis, radius, slope) = (f, shape.radius, shape.slope);
    let everywhere = (DVec3::splat(-UNBOUNDED), DVec3::splat(UNBOUNDED));
    let across = plane.z.dot(f.z);
    let dist = plane.z.dot(f.origin - plane.origin);
    if across.abs() < ANG && dist.abs() <= tol.linear {
        // Durch die Achse, auch wenn die Spitze sehr weit weg liegt.
        let cut = in_round(f.origin, (plane.z - f.z * across).normalize());
        return intersect_surfaces(&Surface::Plane { frame: cut }, round, tol);
    }
    let to_apex = -radius / slope;
    if (dist + across * to_apex).abs() <= tol.linear {
        // Durch die Spitze. `depth`: wie tief der Mantel je Längeneinheit entlang der
        // Mantellinie, die der Ebene am nächsten kommt, hinter die Ebene reicht.
        let (nx, ny) = (plane.z.dot(f.x), shape.ratio * plane.z.dot(f.y));
        let flat = nx.hypot(ny);
        let (cos, sin) = if flat > 0.0 {
            (nx / flat, ny / flat)
        } else {
            (1.0, 0.0)
        };
        let line = (slope * cos).hypot(slope * shape.ratio * sin).hypot(1.0);
        let depth = (slope.abs() * flat - across.abs()) / line;
        if depth <= ANG {
            return SurfaceIntersection::Touch;
        }
        let cut = in_round(f.origin + f.z * to_apex, plane.z);
        return plane_cone_conic(&cut, axis, radius, slope, everywhere, tol);
    }
    // Auch quer zur Achse: Die Kreisformel des runden Kegels gilt dort schon bei einer Neigung um
    // 4e-5, der Kegelschnitt ist in jeder Lage genau.
    let cut = in_round(plane.origin, plane.z);
    match bounds {
        Some(b) => plane_cone_conic(&cut, axis, radius, slope, b, tol),
        None if conic_is_ellipse(&cut, axis, slope) => {
            plane_cone_conic(&cut, axis, radius, slope, everywhere, tol)
        }
        None => SurfaceIntersection::Unsupported,
    }
}

/// Lässt Kegelschnitte auf der Schale hinter der Spitze weg: Sie gehören nicht zur Fläche.
/// Geraden laufen durch die Spitze und bleiben ganz, wie beim runden Kegel.
fn on_the_mantle(shape: &EllipticShape, found: SurfaceIntersection) -> SurfaceIntersection {
    let SurfaceIntersection::Curves(mut cs) = found else {
        return found;
    };
    cs.retain(|c| {
        let p = match c {
            Curve::Line { .. } => return true,
            Curve::Circle { .. } | Curve::Ellipse { .. } => c.point(0.0),
            Curve::Nurbs(n) => {
                let (a, b) = n.domain();
                c.point(0.5 * (a + b))
            }
        };
        shape.radius + shape.slope * shape.frame.to_local(p).z > 0.0
    });
    if cs.is_empty() {
        SurfaceIntersection::None
    } else {
        SurfaceIntersection::Curves(cs)
    }
}

// ---- Mäntel gegeneinander ----

/// Die runde Fläche zu `shape` im runden Raum, mit dem Rahmen `frame` (bei der gestreckten Fläche
/// selbst ihr eigener). Ohne Steigung ist auch ein Kegel ein Zylinder.
fn rounded(shape: &EllipticShape, frame: Frame) -> Surface {
    let (radius, slope) = (shape.radius, shape.slope);
    if slope == 0.0 {
        Surface::Cylinder { frame, radius }
    } else {
        Surface::Cone {
            frame,
            radius,
            slope,
        }
    }
}

/// Zylinder und Kegel, rund oder elliptisch, in gemeinsamer Form.
fn mantle(s: &Surface) -> Option<EllipticShape> {
    match s {
        Surface::Cylinder { frame, radius } => Some(EllipticShape::cone(frame, *radius, 0.0, 1.0)),
        Surface::Cone {
            frame,
            radius,
            slope,
        } => Some(EllipticShape::cone(frame, *radius, *slope, 1.0)),
        _ => s.elliptic_shape(),
    }
}

/// Dieselbe Fläche? Zwei Querschnitte von `b` liegen innerhalb `tol.linear` auf `a`, der zweite so
/// weit vom ersten entfernt, dass damit auch Richtung und Steigung innerhalb `tol.angular` gleich
/// sind.
fn same_mantle(a: &Surface, b: &Surface, tol: &Tolerance) -> bool {
    let Some(s) = mantle(b) else {
        return false;
    };
    // Vom Ursprung (oder der Spitze davor) aus dorthin, wo der Mantel weiter wird.
    let start = if s.radius < 0.0 {
        -s.radius / s.slope
    } else {
        0.0
    };
    let far = start + (tol.linear / tol.angular).copysign(s.slope);
    [start, far].into_iter().all(|v| {
        (0..RING).all(|i| {
            let p = s.point(TAU * i as f64 / RING as f64, v);
            a.implicit(p).abs() <= tol.linear
        })
    })
}

/// Zwei verschiedene elliptische Mäntel mit paralleler Achse, gleicher Lage der Halbachsen und
/// gleichem Verhältnis: Eine Streckung macht beide rund. Runde Partner sind in der Streckung nicht
/// rund und bleiben wie alle anderen `Unsupported`.
fn common_stretch(a: &Surface, b: &Surface, tol: &Tolerance) -> SurfaceIntersection {
    let (Some(sa), Some(sb), Some(m)) = (a.elliptic_shape(), b.elliptic_shape(), a.round_map())
    else {
        return SurfaceIntersection::Unsupported;
    };
    let (fa, fb) = (&sa.frame, &sb.frame);
    if fa.z.cross(fb.z).length() >= ANG
        || fa.y.cross(fb.y).length() >= ANG
        || (sa.ratio - sb.ratio).abs() >= ANG
    {
        return SurfaceIntersection::Unsupported;
    }
    let coaxial = dist_to_axis(fb.origin, fa.origin, fa.z) <= tol.linear;
    // Achsen innerhalb der Toleranz zusammen: genau zusammengelegt.
    let origin = if coaxial {
        fa.origin + fa.z * (fb.origin - fa.origin).dot(fa.z)
    } else {
        m.transform_point3(fb.origin)
    };
    let round_a = rounded(&sa, *fa);
    let round_b = rounded(&sb, Frame { origin, ..*fb });
    if coaxial {
        let found = intersect_surfaces(&round_a, &round_b, tol);
        return match found {
            // Ineinander ohne Schnitt: Am nächsten kommen sie sich an der kleinen Halbachse.
            SurfaceIntersection::None | SurfaceIntersection::Coincident
                if nested_gap(&sa, &sb) <= tol.linear =>
            {
                SurfaceIntersection::Touch
            }
            SurfaceIntersection::Coincident => SurfaceIntersection::None,
            found => back(a, found, tol),
        };
    }
    if sa.slope != 0.0 || sb.slope != 0.0 {
        return SurfaceIntersection::Unsupported;
    }
    // Zwei Kreise im runden Raum: Die Berührstelle liegt auf der Verbindung der Mitten.
    let between = origin - fa.origin;
    let between = between - fa.z * between.dot(fa.z);
    let d = between.length();
    let outside = d - (sa.radius + sb.radius);
    let inside = (sa.radius - sb.radius).abs() - d;
    let gap = real_gap(&sa, between / d, outside.max(inside));
    if gap > tol.linear {
        SurfaceIntersection::None
    } else if gap >= -tol.linear {
        SurfaceIntersection::Touch
    } else {
        back(a, intersect_surfaces(&round_a, &round_b, tol), tol)
    }
}

/// Wirklicher Abstand zweier koaxialer Mäntel gleicher Steigung und gleichen Verhältnisses,
/// gemessen an der kleinen Halbachse; unendlich, wenn sich die Steigungen unterscheiden.
fn nested_gap(a: &EllipticShape, b: &EllipticShape) -> f64 {
    let sign = a.frame.z.dot(b.frame.z).signum();
    let slope = b.slope * sign;
    if (a.slope - slope).abs() >= ANG {
        return f64::INFINITY;
    }
    let h = (b.frame.origin - a.frame.origin).dot(a.frame.z);
    let offset = (b.radius - slope * h - a.radius).abs();
    let len = 1.0_f64.hypot(a.slope);
    let n = (a.frame.y - a.frame.z * a.slope) / len;
    real_gap(a, n, offset / len)
}

// ---- Freiform ----

/// Gegen eine Freiformfläche: Deren Hüllquader begrenzt die elliptische Fläche.
fn freeform_section(
    e: &Surface,
    other: &Surface,
    d: &NurbsSurfaceData,
    tol: &Tolerance,
) -> SurfaceIntersection {
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let lies_on = (0..GRID * GRID).all(|i| {
        let at = |i: usize| (i as f64 + 0.5) / GRID as f64;
        let p = d.point(u0 + (u1 - u0) * at(i / GRID), v0 + (v1 - v0) * at(i % GRID));
        e.implicit(p).abs() <= tol.linear
    });
    if lies_on {
        return SurfaceIntersection::Coincident;
    }
    let Some(shape) = e.elliptic_shape() else {
        return SurfaceIntersection::Unsupported;
    };
    let (lo, hi) = d.control_bounds();
    let mut corners = box_corners((lo, hi)).to_vec();
    if shape.slope != 0.0 {
        // Nur vor der Spitze: Was dahinter liegt, trifft den Mantel nicht.
        let apex = shape.frame.point(0.0, 0.0, -shape.radius / shape.slope);
        let front = |p: DVec3| shape.radius + shape.slope * shape.frame.to_local(p).z > 0.0;
        if !corners.iter().any(|p| front(*p)) {
            return SurfaceIntersection::None;
        }
        for p in &mut corners {
            if !front(*p) {
                *p = apex;
            }
        }
    }
    match bounded_nurbs(e, &corners) {
        Some(n) => intersect_nurbs_within(&n, other, tol, ELLIPTIC_FIT_TOL).into(),
        None => SurfaceIntersection::Unsupported,
    }
}

/// Ecken des Quaders `(lo, hi)`.
fn box_corners((lo, hi): (DVec3, DVec3)) -> [DVec3; 8] {
    std::array::from_fn(|i| {
        DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    })
}
