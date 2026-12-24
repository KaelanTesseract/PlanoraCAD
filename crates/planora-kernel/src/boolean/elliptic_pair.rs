//! Schnitte mit elliptischen Zylindern und Kegeln (TP 9 E3).
//!
//! Eine Streckung entlang der kleinen Halbachse macht die elliptische Fläche rund
//! ([`Surface::round_map`]); für zwei Mäntel sucht [`Stretch`] eine gemeinsame, auch bei Achsen,
//! die nicht parallel sind. Ist die andere Fläche darin eben oder rund, rechnet der vorhandene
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
use super::quadric_pair::{golden_min, quadric_quadric};
use super::section::{conic_is_ellipse, plane_cone_conic};
use super::surfsurf::{ANG, SurfaceIntersection, dist_to_axis, intersect_surfaces};
use crate::elliptic::EllipticShape;
use crate::geometry::{Curve, Surface};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_math::{DMat4, DVec3, Frame, PI, TAU, Tolerance};

/// Punkte je Querschnitt beim Vergleich zweier Mäntel.
const RING: usize = 16;
/// Kleinster Faktor entlang der Achse einer gemeinsamen Streckung (und Kehrwert des größten).
const MIN_AXIAL_SCALE: f64 = 1e-6;
/// Richtungen bei der Suche nach der engsten Stelle zweier paralleler Zylinder.
const GAP_SAMPLES: usize = 180;
/// Ab diesem Sinus zwischen den Normalen durchdringen sich zwei Flächen deutlich: Bei der
/// Toleranz 1e-6 bis zu einem Krümmungsradius von 2e-4 mm.
const CLEAR_CROSSING: f64 = 0.1;
/// Prüfstellen je Kurve für [`CLEAR_CROSSING`].
const CROSSING_SAMPLES: usize = 64;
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

/// Bringt die Kurven mit `to_real` aus dem runden Raum zurück.
fn back(to_real: &DMat4, found: SurfaceIntersection, tol: &Tolerance) -> SurfaceIntersection {
    let SurfaceIntersection::Curves(cs) = found else {
        return found;
    };
    let Ok(cs) = cs
        .iter()
        .map(|c| c.affine_image(to_real))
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

// ---- Ebene ----

/// Ebene gegen elliptische Fläche. `pts`: Randpunkte der elliptischen Fläche, nur für Parabel und
/// Hyperbel nötig.
fn plane_section(
    plane: &Frame,
    e: &Surface,
    pts: Option<&[DVec3]>,
    tol: &Tolerance,
) -> SurfaceIntersection {
    let (Some(shape), Some(m), Some(unmap)) = (e.elliptic_shape(), e.round_map(), e.round_unmap())
    else {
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
    on_the_mantle(&shape, back(&unmap, found, tol))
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

/// Streckung entlang der drei Achsen von `frame`, die zwei Mäntel zugleich rund macht. Die Faktoren
/// `scale` sind mindestens 1: Der Rückweg verlängert nichts (siehe Modulkopf).
struct Stretch {
    frame: Frame,
    scale: DVec3,
}

impl Stretch {
    /// Streckungen, die den elliptischen Mantel `a` rund machen und für `b` infrage kommen. Quer
    /// zur Achse von `a` liegt das Verhältnis fest, entlang der Achse ist der Faktor frei:
    /// - 1: nur entlang der kleinen Halbachse gestreckt (Körper in einer Richtung gestaucht),
    /// - `1/k`: alles außer der großen Halbachse (Körper in einer Richtung verlängert),
    /// - passend zu einem Querschnitt von `b`, der entlang der Achsen von `a` liegt (Körper in
    ///   allen drei Richtungen verschieden gestreckt).
    fn candidates(a: &EllipticShape, b: &EllipticShape) -> impl Iterator<Item = Stretch> {
        let f = a.frame;
        let (dx, dy) = (1.0, 1.0 / a.ratio);
        let half = |dir: DVec3| dir.dot(b.frame.x).hypot(b.ratio * dir.dot(b.frame.y));
        let along = half(f.z);
        let fit = |dir: DVec3, d: f64| half(dir) * d / along;
        [dx, dy, fit(f.x, dx), fit(f.y, dy)]
            .into_iter()
            .filter(|dz| (MIN_AXIAL_SCALE..=1.0 / MIN_AXIAL_SCALE).contains(dz))
            .map(move |dz| {
                let scale = DVec3::new(dx, dy, dz);
                Stretch {
                    frame: f,
                    scale: scale / scale.min_element(),
                }
            })
    }

    fn vector(&self, v: DVec3) -> DVec3 {
        let f = &self.frame;
        f.x * (self.scale.x * v.dot(f.x))
            + f.y * (self.scale.y * v.dot(f.y))
            + f.z * (self.scale.z * v.dot(f.z))
    }

    fn point(&self, p: DVec3) -> DVec3 {
        self.frame.origin + self.vector(p - self.frame.origin)
    }

    fn to_real(&self) -> DMat4 {
        let inverse = Stretch {
            frame: self.frame,
            scale: self.scale.recip(),
        };
        DMat4::from_cols(
            inverse.vector(DVec3::X).extend(0.0),
            inverse.vector(DVec3::Y).extend(0.0),
            inverse.vector(DVec3::Z).extend(0.0),
            inverse.point(DVec3::ZERO).extend(1.0),
        )
    }

    /// Wirklicher Abstand zweier Ebenen, die im runden Raum die Einheitsnormale `n` und den Abstand
    /// `gap` haben. Das gilt auch für zwei Flächen kurz vor der Berührung: Dort sind ihre
    /// Tangentialebenen parallel, im runden wie im wirklichen Raum.
    fn real_gap(&self, n: DVec3, gap: f64) -> f64 {
        gap / self.vector(n).length()
    }

    /// Bild des Mantels, wenn es rund ist.
    fn image(&self, s: &EllipticShape) -> Option<EllipticShape> {
        let axis = self.vector(s.frame.z);
        let z = axis.normalize();
        let (mut p, mut q) = (self.vector(s.frame.x), self.vector(s.frame.y) * s.ratio);
        if s.slope == 0.0 {
            // Beim Zylinder zählt nur der Querschnitt.
            p -= z * p.dot(z);
            q -= z * q.dot(z);
        }
        let (r, other) = (p.length(), q.length());
        let round = (r - other).abs() <= ANG * r
            && p.dot(q).abs() <= ANG * r * other
            && p.dot(z).abs().max(q.dot(z).abs()) <= ANG * r;
        let x = p / r;
        round.then(|| EllipticShape {
            frame: Frame {
                origin: self.point(s.frame.origin),
                x,
                y: z.cross(x),
                z,
            },
            radius: s.radius * r,
            slope: s.slope * r / axis.length(),
            ratio: 1.0,
        })
    }
}

/// Zwei verschiedene Mäntel (`a` elliptisch, `b` rund oder elliptisch), die eine gemeinsame
/// Streckung rund macht; `Unsupported`, wenn es keine gibt oder der runde Weg die Lage nicht
/// sicher entscheidet.
fn common_stretch(a: &Surface, b: &Surface, tol: &Tolerance) -> SurfaceIntersection {
    let (Some(sa), Some(sb)) = (a.elliptic_shape(), mantle(b)) else {
        return SurfaceIntersection::Unsupported;
    };
    let Some((stretch, ra, rb)) = Stretch::candidates(&sa, &sb)
        .find_map(|s| Some((s.image(&sa)?, s.image(&sb)?)).map(|(ra, rb)| (s, ra, rb)))
    else {
        return SurfaceIntersection::Unsupported;
    };
    let cylinders = sa.slope == 0.0 && sb.slope == 0.0;
    if sa.frame.z.cross(sb.frame.z).length() < ANG {
        if cylinders {
            return parallel_cylinders(&sa, &sb, &stretch, (&ra, &rb), tol);
        }
        if dist_to_axis(sb.frame.origin, sa.frame.origin, sa.frame.z) <= tol.linear {
            return coaxial(&stretch, &ra, &rb, tol);
        }
    }
    let round = (rounded(&ra, ra.frame), rounded(&rb, rb.frame));
    if cylinders {
        return crossing_cylinders(&stretch, (&ra, &rb), &round, tol);
    }
    // Mit einem Kegel gibt es keine einzelne Stelle, an der sich die Berührung entscheidet.
    match quadric_quadric(&round.0, &round.1, tol) {
        // Im runden Raum innerhalb der Toleranz, im wirklichen erst recht.
        SurfaceIntersection::Touch => SurfaceIntersection::Touch,
        found @ SurfaceIntersection::Curves(_) => {
            let found = back(&stretch.to_real(), found, tol);
            // Ein Ast, an dem sich die Flächen nirgends deutlich kreuzen, könnte eine Berührung
            // innerhalb der wirklichen Toleranz sein.
            match &found {
                SurfaceIntersection::Curves(cs) if cs.iter().all(|c| crosses_clearly(c, a, b)) => {
                    found
                }
                _ => SurfaceIntersection::Unsupported,
            }
        }
        // „Kein Punkt“ kann im wirklichen Raum eine Berührung sein.
        _ => SurfaceIntersection::Unsupported,
    }
}

/// Stehen die Normalen irgendwo auf der Kurve um mehr als [`CLEAR_CROSSING`] auseinander? Eine
/// Eindringtiefe `t` bei der Krümmung `κ` gibt am Rand der Linse den Sinus `√(2·κ·t)`.
fn crosses_clearly(c: &Curve, a: &Surface, b: &Surface) -> bool {
    let (t0, t1) = c.domain().unwrap_or((0.0, TAU));
    (0..CROSSING_SAMPLES).any(|i| {
        let p = c.point(t0 + (t1 - t0) * (i as f64 + 0.5) / CROSSING_SAMPLES as f64);
        let normal = |s: &Surface| {
            let (u, v) = s.project(p);
            s.normal(u, v)
        };
        normal(a).cross(normal(b)).length() > CLEAR_CROSSING
    })
}

/// Zwei Zylinder, deren Achsen nicht parallel sind. Ganz verfehlen oder nur berühren können sie
/// sich allein am gemeinsamen Lot der Achsen.
fn crossing_cylinders(
    stretch: &Stretch,
    (ra, rb): (&EllipticShape, &EllipticShape),
    round: &(Surface, Surface),
    tol: &Tolerance,
) -> SurfaceIntersection {
    let across = ra.frame.z.cross(rb.frame.z);
    if across.length() <= ANG {
        return SurfaceIntersection::Unsupported;
    }
    let n = across.normalize();
    let d = n.dot(rb.frame.origin - ra.frame.origin).abs();
    let gap = stretch.real_gap(n, d - (ra.radius + rb.radius));
    if gap > tol.linear {
        SurfaceIntersection::None
    } else if gap >= -tol.linear {
        SurfaceIntersection::Touch
    } else {
        let found = quadric_quadric(&round.0, &round.1, tol);
        back(&stretch.to_real(), found, tol)
    }
}

/// Zwei Zylinder mit paralleler Achse: höchstens zwei Mantellinien.
fn parallel_cylinders(
    a: &EllipticShape,
    b: &EllipticShape,
    stretch: &Stretch,
    (ra, rb): (&EllipticShape, &EllipticShape),
    tol: &Tolerance,
) -> SurfaceIntersection {
    let gap = parallel_gap(a, b);
    if gap > tol.linear {
        return SurfaceIntersection::None;
    }
    if gap >= -tol.linear {
        return SurfaceIntersection::Touch;
    }
    // Genau parallel; die Neigung innerhalb der Winkeltoleranz wüchse im runden Raum mit.
    let frame = Frame {
        origin: rb.frame.origin,
        ..ra.frame
    };
    let found = intersect_surfaces(&rounded(ra, ra.frame), &rounded(rb, frame), tol);
    back(&stretch.to_real(), found, tol)
}

/// Wirklicher Abstand zweier Ellipsen gleicher Lage und gleichen Verhältnisses (Querschnitte
/// paralleler Zylinder), negativ: wie tief sie sich mindestens überlappen bzw. wie weit die innere
/// aus der äußeren ragt. Für konvexe Umrisse steckt beides in den Stützebenen:
/// - nebeneinander: der größte Abstand zweier trennender paralleler Ebenen,
/// - ineinander: der kleinste Abstand paralleler Stützebenen auf derselben Seite.
fn parallel_gap(a: &EllipticShape, b: &EllipticShape) -> f64 {
    let c = b.frame.origin - a.frame.origin;
    let (cx, cy) = (c.dot(a.frame.x), c.dot(a.frame.y));
    let k = a.ratio;
    let support = |x: f64, y: f64| x.hypot(k * y);
    let sum = a.radius + b.radius;
    let difference = (a.radius - b.radius).abs();
    let outside = |t: f64| {
        let (y, x) = t.sin_cos();
        (cx * x + cy * y).abs() - sum * support(x, y)
    };
    let inside = |t: f64| {
        let (y, x) = t.sin_cos();
        difference * support(x, y) - (cx * x + cy * y).abs()
    };
    // Alle Größen haben die Periode π. Richtungen gleichmäßig im wirklichen und im runden Raum:
    // Bei kleinem Verhältnis ändert sich alles dicht an der kleinen Halbachse.
    let mut ts: Vec<f64> = (0..GAP_SAMPLES)
        .flat_map(|i| {
            let t = PI * i as f64 / GAP_SAMPLES as f64;
            [t, t.sin().atan2(k * t.cos()).rem_euclid(PI)]
        })
        .collect();
    // Richtung der Berührstelle auf der Verbindung der Mitten im runden Raum.
    ts.push((cy / (k * k)).atan2(cx).rem_euclid(PI));
    ts.sort_by(f64::total_cmp);
    let largest = |f: &dyn Fn(f64) -> f64| {
        let n = ts.len();
        let (i, best) = ts
            .iter()
            .map(|t| f(*t))
            .enumerate()
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap_or((0, f64::NEG_INFINITY));
        let before = if i == 0 { ts[n - 1] - PI } else { ts[i - 1] };
        let after = if i + 1 == n { ts[0] + PI } else { ts[i + 1] };
        let t = golden_min(|t| -f(t), before, after);
        best.max(f(t))
    };
    largest(&outside).max(-largest(&|t| -inside(t)))
}

/// Zwei Mäntel mit gemeinsamer Achse, mindestens ein Kegel.
fn coaxial(
    stretch: &Stretch,
    ra: &EllipticShape,
    rb: &EllipticShape,
    tol: &Tolerance,
) -> SurfaceIntersection {
    let (fa, fb) = (&ra.frame, &rb.frame);
    let h = (fb.origin - fa.origin).dot(fa.z);
    // Achsen innerhalb der Toleranz zusammen: genau zusammengelegt.
    let sign = fa.z.dot(fb.z).signum();
    let frame = Frame {
        origin: fa.origin + fa.z * h,
        x: fa.x,
        y: fa.y * sign,
        z: fa.z * sign,
    };
    let found = intersect_surfaces(&rounded(ra, *fa), &rounded(rb, frame), tol);
    if !matches!(
        found,
        SurfaceIntersection::None | SurfaceIntersection::Coincident
    ) {
        return back(&stretch.to_real(), found, tol);
    }
    // Ineinander ohne Schnitt: Bei gleicher Steigung kommen sie sich an der kleinen Halbachse am
    // nächsten.
    let slope = rb.slope * sign;
    if (ra.slope - slope).abs() < ANG {
        let offset = (rb.radius - slope * h - ra.radius).abs();
        let len = 1.0_f64.hypot(ra.slope);
        let n = (stretch.frame.y - fa.z * ra.slope) / len;
        if stretch.real_gap(n, offset / len) <= tol.linear {
            return SurfaceIntersection::Touch;
        }
    }
    SurfaceIntersection::None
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
