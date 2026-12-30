//! Lage eines Dreiecksnetzes gegen eine Begrenzungsform (TP 8 E3, „Nach Begrenzung auswählen“,
//! Spec §7): Quader, Zylinder oder Kugel um einen Mittelpunkt, achsparallel zur Welt, die
//! Zylinderachse in X.
//!
//! Geprüft werden die Dreiecke, nicht nur der Hüllquader des Körpers: Liegen alle Ecken in der
//! Form, ist das Netz ganz innen (die Formen sind konvex, also auch jedes Dreieck); schneidet eine
//! Kante oder Fläche den Rand, ist es geschnitten; sonst liegt es außen. Der Rand zählt als innen.
//! Ein Netz, das die Form ganz umschließt, ohne sie zu berühren, liegt nach dieser Regel außen.
//!
//! Für große Netze entscheidet zuerst der Hüllquader des Netzes (ganz neben der Form → außen, ganz
//! in ihr → innen), dann je Dreieck dessen Hüllquader; das Netz endet beim ersten gemischten
//! Dreieck.

use crate::Mesh;
use planora_math::{DVec2, DVec3};

/// Spielraum für „auf dem Rand“ (mm): Ecken, die rechnerisch knapp neben dem Rand liegen, zählen
/// als innen.
const EPS: f64 = 1e-9;

/// Begrenzungsform um einen Mittelpunkt, achsparallel zur Welt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoundShape {
    /// Quader mit den halben Kantenlängen `half` (X, Y, Z).
    Box { half: DVec3 },
    /// Zylinder mit Achse X: Radius quer zur Achse, halbe Länge entlang X.
    Cylinder { radius: f64, half_len: f64 },
    /// Kugel.
    Sphere { radius: f64 },
}

/// Lage eines Netzes gegen eine Form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
    /// Alle Ecken liegen in der Form (der Rand zählt mit).
    Fully,
    /// Eine Kante oder Fläche schneidet den Rand.
    Partly,
    /// Kein Punkt des Netzes liegt in der Form.
    Outside,
}

impl BoundShape {
    /// Halbe Ausdehnung des Hüllquaders der Form.
    fn extent(&self) -> DVec3 {
        match *self {
            BoundShape::Box { half } => half.abs(),
            BoundShape::Cylinder { radius, half_len } => {
                DVec3::new(half_len.abs(), radius.abs(), radius.abs())
            }
            BoundShape::Sphere { radius } => DVec3::splat(radius.abs()),
        }
    }

    /// Liegt `p` (relativ zum Mittelpunkt) in der Form?
    fn contains(&self, p: DVec3) -> bool {
        match *self {
            BoundShape::Box { half } => {
                let h = half.abs() + DVec3::splat(EPS);
                p.x.abs() <= h.x && p.y.abs() <= h.y && p.z.abs() <= h.z
            }
            BoundShape::Cylinder { radius, half_len } => {
                let r = radius.abs() + EPS;
                p.x.abs() <= half_len.abs() + EPS && p.y * p.y + p.z * p.z <= r * r
            }
            BoundShape::Sphere { radius } => {
                let r = radius.abs() + EPS;
                p.length_squared() <= r * r
            }
        }
    }

    /// Berührt das Dreieck `t` (relativ zum Mittelpunkt) die Form? Für Dreiecke ohne Ecke in der
    /// Form: Dann schneidet eine Kante oder die Fläche den Rand.
    fn touches(&self, t: [DVec3; 3]) -> bool {
        match *self {
            BoundShape::Box { half } => {
                // Das Dreieck an den sechs Seitenebenen beschneiden; bleibt etwas, berührt es.
                let h = half.abs() + DVec3::splat(EPS);
                let mut poly = t.to_vec();
                for axis in 0..3 {
                    poly = clip(&poly, axis, h[axis], 1.0);
                    poly = clip(&poly, axis, h[axis], -1.0);
                    if poly.is_empty() {
                        return false;
                    }
                }
                true
            }
            BoundShape::Cylinder { radius, half_len } => {
                // Zwischen den Stirnebenen beschneiden, dann quer zur Achse (Ebene YZ) gegen den
                // Kreis prüfen: Der Zylinder ist dort genau der Kreis.
                let h = half_len.abs() + EPS;
                let poly = clip(&clip(&t, 0, h, 1.0), 0, h, -1.0);
                if poly.is_empty() {
                    return false;
                }
                let flat: Vec<DVec2> = poly.iter().map(|p| DVec2::new(p.y, p.z)).collect();
                disc_touches_polygon(&flat, radius.abs() + EPS)
            }
            BoundShape::Sphere { radius } => {
                let r = radius.abs() + EPS;
                closest_on_triangle(DVec3::ZERO, t).length_squared() <= r * r
            }
        }
    }
}

/// Lage des Netzes `mesh` gegen die Form `shape` um `center`. Ein leeres Netz liegt außen.
pub fn classify(mesh: &Mesh, center: DVec3, shape: &BoundShape) -> Inside {
    classify_counted(mesh, center, shape).0
}

/// Wie [`classify`], dazu die Zahl der einzeln geprüften Dreiecke (0, wenn der Hüllquader des
/// Netzes entschieden hat).
pub fn classify_counted(mesh: &Mesh, center: DVec3, shape: &BoundShape) -> (Inside, usize) {
    let Some((lo, hi)) = bounds(mesh.positions.iter().copied()) else {
        return (Inside::Outside, 0);
    };
    let (lo, hi) = (lo - center, hi - center);
    let ext = shape.extent() + DVec3::splat(EPS);
    // Vorfilter über den Hüllquader des Netzes.
    if !boxes_overlap(lo, hi, -ext, ext) {
        return (Inside::Outside, 0);
    }
    let corners = (0..8).map(|k| {
        DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        )
    });
    if corners.clone().all(|c| shape.contains(c)) {
        // Die Form ist konvex: Liegt der Hüllquader in ihr, liegt das ganze Netz in ihr.
        return (Inside::Fully, 0);
    }
    let (mut any_in, mut any_out) = (false, false);
    let mut tested = 0;
    for tri in mesh.indices.as_chunks::<3>().0 {
        tested += 1;
        let Some(t) = triangle(mesh, tri, center) else {
            continue;
        };
        let inside = t.map(|p| shape.contains(p));
        let tri_in = inside.iter().any(|b| *b);
        let tri_out = inside.iter().any(|b| !*b);
        any_in |= tri_in;
        any_out |= tri_out;
        if any_in && any_out {
            return (Inside::Partly, tested);
        }
        // Ohne Ecke in der Form kann noch eine Kante oder die Fläche hineinreichen; der
        // Hüllquader des Dreiecks schließt die meisten aus.
        if !tri_in
            && let Some((a, b)) = bounds(t.into_iter())
            && boxes_overlap(a, b, -ext, ext)
            && shape.touches(t)
        {
            return (Inside::Partly, tested);
        }
    }
    let inside = if any_out {
        Inside::Outside
    } else if any_in {
        Inside::Fully
    } else {
        // Nur ungültige Dreiecke (Indizes außerhalb): wie ein leeres Netz.
        Inside::Outside
    };
    (inside, tested)
}

/// Ecken eines Dreiecks relativ zu `center`; `None` bei Indizes außerhalb des Netzes.
fn triangle(mesh: &Mesh, tri: &[u32; 3], center: DVec3) -> Option<[DVec3; 3]> {
    let p = |i: u32| mesh.positions.get(i as usize).map(|p| *p - center);
    Some([p(tri[0])?, p(tri[1])?, p(tri[2])?])
}

/// Hüllquader von Punkten; `None` ohne Punkte.
fn bounds(points: impl Iterator<Item = DVec3>) -> Option<(DVec3, DVec3)> {
    points.fold(None, |acc, p| match acc {
        None => Some((p, p)),
        Some((lo, hi)) => Some((lo.min(p), hi.max(p))),
    })
}

fn boxes_overlap(a_lo: DVec3, a_hi: DVec3, b_lo: DVec3, b_hi: DVec3) -> bool {
    a_lo.x <= b_hi.x
        && b_lo.x <= a_hi.x
        && a_lo.y <= b_hi.y
        && b_lo.y <= a_hi.y
        && a_lo.z <= b_hi.z
        && b_lo.z <= a_hi.z
}

/// Beschneidet das Vieleck `poly` an der Ebene `sign · p[axis] <= limit` (Sutherland-Hodgman).
fn clip(poly: &[DVec3], axis: usize, limit: f64, sign: f64) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    let dist = |p: DVec3| sign * p[axis] - limit;
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (da, db) = (dist(a), dist(b));
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    out
}

/// Berührt der Kreis um den Ursprung mit Radius `r` das (konvexe, evtl. entartete) Vieleck?
fn disc_touches_polygon(poly: &[DVec2], r: f64) -> bool {
    let n = poly.len();
    // Nahe an einer Kante (oder Ecke)?
    let near = (0..n).any(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let ab = b - a;
        let t = if ab.length_squared() > 0.0 {
            (-a).dot(ab) / ab.length_squared()
        } else {
            0.0
        };
        (a + ab * t.clamp(0.0, 1.0)).length_squared() <= r * r
    });
    if near {
        return true;
    }
    // Sonst liegt der Ursprung im Vieleck, oder es gibt keine Berührung. Das Vieleck ist konvex:
    // Der Ursprung liegt innen, wenn er auf derselben Seite aller Kanten liegt.
    if n < 3 {
        return false;
    }
    // Entartet (Fläche nahe 0, etwa ein Dreieck in einer Ebene durch die Achse): Das Vieleck ist
    // eine Strecke, und die hat die Kantenprüfung oben schon entschieden. Die Seitenprüfung
    // ergäbe hier überall 0 und damit fälschlich „innen“.
    let area2: f64 = (0..n)
        .map(|i| poly[i].perp_dot(poly[(i + 1) % n]))
        .sum::<f64>()
        .abs();
    let span = poly
        .iter()
        .flat_map(|p| poly.iter().map(move |q| (*p - *q).length_squared()))
        .fold(0.0, f64::max);
    if area2 <= 1e-12 * span.max(f64::MIN_POSITIVE) {
        return false;
    }
    let sides = (0..n).map(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        (b - a).perp_dot(-a)
    });
    sides.clone().all(|s| s >= 0.0) || sides.clone().all(|s| s <= 0.0)
}

/// Nächster Punkt des Dreiecks `t` zu `p` (Ericson, „Real-Time Collision Detection“, 5.1.5).
pub fn closest_on_triangle(p: DVec3, t: [DVec3; 3]) -> DVec3 {
    let [a, b, c] = t;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = va + vb + vc;
    if denom.abs() < f64::MIN_POSITIVE {
        // Entartetes Dreieck (alle Ecken auf einer Geraden): die nächste Ecke.
        return [a, b, c]
            .into_iter()
            .min_by(|x, y| {
                (*x - p)
                    .length_squared()
                    .total_cmp(&(*y - p).length_squared())
            })
            .unwrap_or(a);
    }
    let v = vb / denom;
    let w = vc / denom;
    a + ab * v + ac * w
}
