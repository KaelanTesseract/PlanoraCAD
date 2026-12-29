//! Schnitte mit elliptischen Zylindern und Kegeln (TP 9 E3).
//!
//! Eine Streckung entlang der kleinen Halbachse macht die elliptische Fläche rund
//! ([`Surface::round_map`]), zwei Mäntel macht [`Stretch`] gemeinsam rund. Ist die andere Fläche darin eben oder rund, rechnet der vorhandene
//! exakte Weg im **runden Raum**, und die Kurven kommen mit [`Curve::affine_image`] zurück. Alle
//! anderen Paare gehen über die exakte Freiformfläche ([`super::general`]).
//!
//! Gemeinsame Streckung zweier Mäntel:
//! - Zwei Zylinder mit nicht parallelen Achsen haben immer eine ([`Stretch::joining`]). Angenähert
//!   wird nur, wenn sie zu stark verzerrt ([`MAX_DISTORTION`]), die Achsen fast parallel sind
//!   ([`MIN_AXIS_SINE`]) oder der runde Weg die Lage ablehnt.
//! - Zwei parallele Zylinder haben sie nur bei gleicher Lage und gleichem Verhältnis der Halbachsen.
//! - Mit einem Kegel werden nur Streckungen entlang der Achsen einer der beiden Flächen gesucht.
//!   **Grenze:** Ist ein Körper schräg zur Kegelachse gestreckt, gibt es eine gemeinsame Streckung,
//!   sie wird aber nicht gefunden; diese Paare gehen angenähert über die Freiformfläche.
//!
//! **Toleranzen gelten im wirklichen Raum.** Der runde Raum ist nirgends kürzer und in manchen
//! Richtungen länger, bei einer Fläche entlang der kleinen Halbachse um `1/k`. Zwei Folgen:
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
use crate::affine::largest_stretch;
use crate::elliptic::EllipticShape;
use crate::geometry::{Curve, Surface};
use crate::nurbs_surface::NurbsSurfaceData;
use planora_math::{DMat3, DMat4, DVec3, Frame, PI, TAU, Tolerance};

/// Punkte je Querschnitt beim Vergleich zweier Mäntel.
const RING: usize = 16;
/// Größtes Verhältnis zwischen der stärksten und der schwächsten Dehnung einer gemeinsamen
/// Streckung. Im runden Raum sind Koordinaten so viel größer, in einer kaum gedehnten Richtung
/// bleibt ihr Rundungsfehler aber stehen: Bei 1000 mm sind das `1e3 · 1e5 · 2e-16 = 2e-8`, weit
/// unter der Toleranz 1e-6. Darüber der Freiform-Weg.
const MAX_DISTORTION: f64 = 1e5;
/// Kleinster Sinus zwischen zwei Zylinderachsen, bei dem ihr gemeinsames Lot genau genug ist: Sein
/// Fehler (`2e-16 / sin`) verschiebt den Abstand auf 1000 mm um höchstens 2e-7.
const MIN_AXIS_SINE: f64 = 1e-6;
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
pub(super) fn mantle(s: &Surface) -> Option<EllipticShape> {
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

/// Lineare Abbildung um `origin`, die zwei Mäntel zugleich rund macht. Sie verkürzt nichts: Der
/// Rückweg verlängert nichts (siehe Modulkopf).
struct Stretch {
    origin: DVec3,
    map: DMat3,
    inverse: DMat3,
}

impl Stretch {
    /// Aus der Rückabbildung, gleichmäßig so vergrößert, dass sie nichts verlängert. `None`, wenn
    /// die Streckung zwei Richtungen um mehr als [`MAX_DISTORTION`] verschieden behandelt.
    fn new(origin: DVec3, inverse: DMat3) -> Option<Stretch> {
        let largest = |m: DMat3| largest_stretch(&DMat4::from_mat3(m));
        let map = inverse.inverse();
        let grow = largest(inverse);
        let distortion = grow * largest(map);
        // Auch NaN (singuläre Abbildung) fällt heraus.
        (distortion <= MAX_DISTORTION).then(|| Stretch {
            origin,
            map: map * grow,
            inverse: inverse * grow.recip(),
        })
    }

    /// Streckung um `scale` entlang der drei Achsen von `frame`.
    fn along(frame: &Frame, scale: DVec3) -> Option<Stretch> {
        let axes = DMat3::from_cols(frame.x, frame.y, frame.z);
        let inverse = axes * DMat3::from_diagonal(scale.recip()) * axes.transpose();
        Stretch::new(frame.origin, inverse)
    }

    /// Gemeinsame Streckung zweier Zylinder mit nicht parallelen Achsen. Es gibt sie immer:
    ///
    /// Die halbe Breite des Zylinders in einer Richtung `w` quer zur Achse ist `r·√Q(w, w)` mit
    /// `Q(v, w) = (v·x)(w·x) + k²·(v·y)(w·y)`. Mit der Rückabbildung `N` wird er genau dann rund,
    /// wenn `|Nᵀw|² = c·Q(w, w)` für alle `w` quer zur Achse gilt. Die beiden Querebenen teilen
    /// nur das gemeinsame Lot `n`; mit `u = n × z` spannen `n` und `u` je eine auf. Auf `Q(n, n) = 1`
    /// gebracht ist `Q(u, u) − Q(n, u)² = (k/Q(n, n))²` (Determinante von `Q`), also erfüllt
    /// `Nᵀn = n`, `Nᵀu = Q(n, u)·n + k/Q(n, n)·u` für beide Zylinder die Bedingung.
    /// `n`, `u_a`, `u_b` sind eine Basis, das legt `N` fest: ohne Unterschied zwischen `a` und `b`,
    /// und bei zwei runden Zylindern ist `N` die Identität. (Frei wäre noch der Winkel zwischen
    /// den Bildern von `u_a` und `u_b`; hier bleibt er, wie er ist.)
    fn joining(a: &EllipticShape, b: &EllipticShape, n: DVec3, origin: DVec3) -> Option<Stretch> {
        let column = |s: &EllipticShape| {
            let u = n.cross(s.frame.z);
            let across = support(s, n, n);
            (u, n * (support(s, n, u) / across) + u * (s.ratio / across))
        };
        let ((ua, image_a), (ub, image_b)) = (column(a), column(b));
        let transposed =
            DMat3::from_cols(n, image_a, image_b) * DMat3::from_cols(n, ua, ub).inverse();
        Stretch::new(origin, transposed.transpose())
    }

    /// Streckungen entlang der Achsen des Mantels `s`, die ihn rund machen und für `partner`
    /// infrage kommen. Quer zur Achse liegt das Verhältnis fest, entlang der Achse ist der Faktor
    /// frei:
    /// - Ein Zylinder als Partner legt ihn fest ([`Stretch::axial_factor`]).
    /// - Für einen Kegel: 1 (Körper entlang der kleinen Halbachse gestaucht), `1/k` (entlang der
    ///   großen verlängert) und passend zu einem Querschnitt des Partners, der entlang der Achsen
    ///   von `s` liegt.
    fn candidates(s: &EllipticShape, partner: &EllipticShape) -> impl Iterator<Item = Stretch> {
        let f = s.frame;
        let (dx, dy) = (1.0, 1.0 / s.ratio);
        let factors = if partner.slope == 0.0 {
            vec![Stretch::axial_factor(s, partner)]
        } else {
            let half = |dir: DVec3| support(partner, dir, dir).sqrt();
            let along = half(f.z);
            vec![dx, dy, half(f.x) * dx / along, half(f.y) * dy / along]
        };
        factors
            .into_iter()
            .filter(|dz| dz.is_finite() && *dz > 0.0)
            .filter_map(move |dz| Stretch::along(&f, DVec3::new(dx, dy, dz)))
    }

    /// Faktor entlang der Achse von `s`, der den Zylinder `partner` rund machen kann. Mit
    /// `h = 1/dz²` hat das Bild in den Richtungen `x`, `y` der Halbachsen des Partners die Form
    /// `H(v, w) = v_x·w_x + k²·v_y·w_y + h·v_z·w_z`; verlangt sind `H(x, y) = 0` und
    /// `H(y, y) = k_p²·H(x, x)`: zwei lineare Gleichungen für `h`, im Mittel gelöst. Ob beide
    /// erfüllt sind, prüft [`Stretch::image`].
    fn axial_factor(s: &EllipticShape, partner: &EllipticShape) -> f64 {
        let (x, y) = (partner.frame.x, partner.frame.y);
        let (xz, yz) = (x.dot(s.frame.z), y.dot(s.frame.z));
        let k2 = partner.ratio * partner.ratio;
        let fixed = [support(s, x, y), k2 * support(s, x, x) - support(s, y, y)];
        let free = [xz * yz, k2 * xz * xz - yz * yz];
        let weight = free[0] * free[0] + free[1] * free[1];
        if weight <= ANG * ANG {
            // Parallel oder ohne Einfluss: nichts entlang der Achse.
            return 1.0;
        }
        let h = -(fixed[0] * free[0] + fixed[1] * free[1]) / weight;
        h.sqrt().recip()
    }

    fn point(&self, p: DVec3) -> DVec3 {
        self.origin + self.map * (p - self.origin)
    }

    fn to_real(&self) -> DMat4 {
        DMat4::from_translation(self.origin)
            * DMat4::from_mat3(self.inverse)
            * DMat4::from_translation(-self.origin)
    }

    /// Wirklicher Abstand zweier Ebenen, die im runden Raum die Einheitsnormale `n` und den Abstand
    /// `gap` haben. Das gilt auch für zwei Flächen kurz vor der Berührung: Dort sind ihre
    /// Tangentialebenen parallel, im runden wie im wirklichen Raum.
    fn real_gap(&self, n: DVec3, gap: f64) -> f64 {
        gap / (self.map.transpose() * n).length()
    }

    /// Bild des Mantels, wenn es rund ist.
    fn image(&self, s: &EllipticShape) -> Option<EllipticShape> {
        let axis = self.map * s.frame.z;
        let z = axis.normalize();
        let (mut p, mut q) = (self.map * s.frame.x, self.map * s.frame.y * s.ratio);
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
    let parallel = sa.frame.z.cross(sb.frame.z).length() < ANG;
    let images = |s: &Stretch| Some((s.image(&sa)?, s.image(&sb)?));
    if sa.slope == 0.0 && sb.slope == 0.0 {
        if !parallel {
            return crossing_cylinders(&sa, &sb, tol);
        }
        let across = DVec3::new(1.0, 1.0 / sa.ratio, 1.0);
        let found = Stretch::along(&sa.frame, across).and_then(|s| {
            let (ra, rb) = images(&s)?;
            Some(parallel_cylinders(&sa, &sb, &s, (&ra, &rb), tol))
        });
        return found.unwrap_or(SurfaceIntersection::Unsupported);
    }
    let coaxial_pair =
        parallel && dist_to_axis(sb.frame.origin, sa.frame.origin, sa.frame.z) <= tol.linear;
    // Von beiden Flächen aus: Die Reihenfolge darf nichts ändern.
    for stretch in Stretch::candidates(&sa, &sb).chain(Stretch::candidates(&sb, &sa)) {
        let Some((ra, rb)) = images(&stretch) else {
            continue;
        };
        if coaxial_pair {
            return coaxial(&stretch, sa.frame.y, &ra, &rb, tol);
        }
        let found = with_a_cone(&stretch, (&ra, &rb), (a, b), tol);
        if !matches!(found, SurfaceIntersection::Unsupported) {
            return found;
        }
    }
    SurfaceIntersection::Unsupported
}

/// Zwei Mäntel, mindestens ein Kegel: Es gibt keine einzelne Stelle, an der sich die Berührung
/// entscheidet. `Unsupported`, wo der runde Raum die Lage nicht sicher entscheidet.
fn with_a_cone(
    stretch: &Stretch,
    (ra, rb): (&EllipticShape, &EllipticShape),
    (a, b): (&Surface, &Surface),
    tol: &Tolerance,
) -> SurfaceIntersection {
    match quadric_quadric(&rounded(ra, ra.frame), &rounded(rb, rb.frame), tol) {
        // Im runden Raum innerhalb der Toleranz, im wirklichen erst recht.
        SurfaceIntersection::Touch => SurfaceIntersection::Touch,
        found @ SurfaceIntersection::Curves(_) => {
            let found = back(&stretch.to_real(), found, tol);
            // Ein Ast, an dem sich die Flächen nirgends deutlich kreuzen, könnte eine Berührung
            // innerhalb der wirklichen Toleranz sein. Das ist vorsichtig: Manche echte flache
            // Kreuzung von Kegel und Zylinder wird mit abgelehnt (99 von 1140 gezielten Fällen;
            // die übrigen waren alle richtig).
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

/// `Q(v, w)` des Querschnitts mit großer Halbachse 1: `radius·√Q(w, w)` ist die halbe Breite des
/// Zylinders in der Richtung `w`.
fn support(s: &EllipticShape, v: DVec3, w: DVec3) -> f64 {
    let (x, y) = (s.frame.x, s.frame.y);
    v.dot(x) * w.dot(x) + s.ratio * s.ratio * v.dot(y) * w.dot(y)
}

/// Ordnet zwei Mäntel nach ihren Zahlen (Größe, Verhältnis, Lage), unabhängig vom Aufrufer.
fn before(a: &EllipticShape, b: &EllipticShape) -> bool {
    let key = |s: &EllipticShape| {
        let (o, z, x) = (s.frame.origin, s.frame.z, s.frame.x);
        [
            s.radius, s.ratio, o.x, o.y, o.z, z.x, z.y, z.z, x.x, x.y, x.z,
        ]
    };
    key(a)
        .iter()
        .zip(&key(b))
        .map(|(x, y)| x.total_cmp(y))
        .find(|o| o.is_ne())
        .is_some_and(|o| o.is_lt())
}

/// Zwei Zylinder, deren Achsen nicht parallel sind. Ganz verfehlen oder nur berühren können sie
/// sich allein am gemeinsamen Lot der Achsen: Eine trennende Ebene enthält beide Achsrichtungen.
/// Das entscheidet sich ganz im wirklichen Raum.
fn crossing_cylinders(
    a: &EllipticShape,
    b: &EllipticShape,
    tol: &Tolerance,
) -> SurfaceIntersection {
    // Feste Reihenfolge: Bei Eindringtiefen um 1e-4 und darunter entscheidet sonst die Rundung der
    // Rechnung, ob ein Weg gefunden wird, und die hängt davon ab, wer zuerst genannt ist.
    let (a, b) = if before(b, a) { (b, a) } else { (a, b) };
    let across = a.frame.z.cross(b.frame.z);
    let sin = across.length();
    if sin < MIN_AXIS_SINE {
        return SurfaceIntersection::Unsupported;
    }
    let n = across / sin;
    let between = b.frame.origin - a.frame.origin;
    let half = |s: &EllipticShape| s.radius * support(s, n, n).sqrt();
    let gap = between.dot(n).abs() - half(a) - half(b);
    if gap > tol.linear {
        return SurfaceIntersection::None;
    }
    if gap >= -tol.linear {
        return SurfaceIntersection::Touch;
    }
    // Um die Mitte des Lots gestreckt: Dort liegt der Schnitt, die Koordinaten bleiben klein.
    let foot = |s: &EllipticShape, other: &EllipticShape| {
        s.frame.origin + s.frame.z * (between.cross(other.frame.z).dot(n) / sin)
    };
    let middle = 0.5 * (foot(a, b) + foot(b, a));
    let found = Stretch::joining(a, b, n, middle).and_then(|stretch| {
        let (ra, rb) = (stretch.image(a)?, stretch.image(b)?);
        let found = quadric_quadric(&rounded(&ra, ra.frame), &rounded(&rb, rb.frame), tol);
        Some(back(&stretch.to_real(), found, tol))
    });
    found.unwrap_or(SurfaceIntersection::Unsupported)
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

/// Zwei Mäntel mit gemeinsamer Achse und kleiner Halbachse entlang `minor`, mindestens ein Kegel.
fn coaxial(
    stretch: &Stretch,
    minor: DVec3,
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
        let n = (minor - fa.z * ra.slope) / len;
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
        Some(n) => {
            let found = intersect_nurbs_within(&n, other, tol, ELLIPTIC_FIT_TOL).into();
            retried(found, || in_the_round(e, other, tol))
        }
        None => SurfaceIntersection::Unsupported,
    }
}

/// `found`, oder das Ergebnis von `again`, wenn der Schnittrechner die Lage abgelehnt hat und der
/// zweite Weg eine Antwort hat.
pub(super) fn retried(
    found: SurfaceIntersection,
    again: impl FnOnce() -> Option<SurfaceIntersection>,
) -> SurfaceIntersection {
    let refused = |s: &SurfaceIntersection| {
        matches!(
            s,
            SurfaceIntersection::Unsupported | SurfaceIntersection::UnsupportedBecause(_)
        )
    };
    if refused(&found)
        && let Some(second) = again()
        && !refused(&second)
    {
        return second;
    }
    found
}

/// Schnitt der elliptischen Fläche `e` mit der Freiformfläche `other` im runden Raum: `e` ist dort
/// ein exakter runder Mantel ohne Ränder und Naht, an denen die Ersatzfläche aus
/// [`bounded_nurbs`] den Schnittrechner scheitern lässt; `other` geht über seine Kontrollpunkte
/// genau hinüber. Der runde Raum ist gedehnt, eine Abweichung schrumpft also auf dem Rückweg.
pub(super) fn in_the_round(
    e: &Surface,
    other: &Surface,
    tol: &Tolerance,
) -> Option<SurfaceIntersection> {
    let Surface::Nurbs(d) = other else {
        return None;
    };
    let (to_round, to_real) = (e.round_map()?, e.round_unmap()?);
    let shape = e.elliptic_shape()?;
    let round = rounded(&shape, shape.frame);
    let d = d.transformed(|p| to_round.transform_point3(p)).ok()?;
    let other = Surface::Nurbs(std::sync::Arc::new(d));
    let found = intersect_nurbs_within(&round, &other, tol, ELLIPTIC_FIT_TOL).into();
    Some(back(&to_real, found, tol))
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
