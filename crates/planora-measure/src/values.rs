//! Einzelwerte eines Elements: Längen, Flächen, Randlängen, Radien, Kreise, Netzfläche.
//!
//! Alles wird auf der echten Geometrie gerechnet, nicht auf dem Netz (Spec §8.3):
//! - Länge: Formel für Gerade und Kreis, sonst Gauß-Legendre je Knotenabschnitt, bis sich der
//!   Wert um weniger als 1e-12 (relativ) ändert.
//! - Fläche einer ebenen Fläche: Greenscher Satz über die echten Randkurven.
//! - Fläche einer gekrümmten Fläche: `∬ |Sᵤ × Sᵥ| du dv` über das beschnittene Parametergebiet.
//!   Die Randpolygone im Parameterraum werden immer feiner abgetastet und mit dem
//!   Romberg-Verfahren (Sehnenfehler ∝ h²) zur Grenze extrapoliert, bis sich der Wert um weniger
//!   als 1e-11 (relativ) ändert.

use crate::region::triangulate;
use planora_kernel::boolean::{FaceGeom, Seg, face_geom, points_to_uv};
use planora_kernel::{
    Curve, Edge, Face, FaceTag, Id, NurbsSurfaceData, Solid, Surface, nurbs_divisions,
};
use planora_math::{DVec2, DVec3, Frame, TAU};
use planora_mesh::Mesh;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Kreis (oder Kreisbogen) im Raum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: DVec3,
    pub axis: DVec3,
    pub radius: f64,
    /// Voller Kreis (sonst Bogen).
    pub full: bool,
}

// ---------------------------------------------------------------------------------------------
// Gauß-Legendre
// ---------------------------------------------------------------------------------------------

/// Gauß-Legendre-Regel auf [0, 1].
struct Rule {
    x: Vec<f64>,
    w: Vec<f64>,
}

fn legendre_rule(n: usize) -> Rule {
    let nf = n as f64;
    let mut x = Vec::with_capacity(n);
    let mut w = Vec::with_capacity(n);
    for i in 0..n {
        let mut t = (std::f64::consts::PI * (i as f64 + 0.75) / (nf + 0.5)).cos();
        let mut dp = 1.0;
        for _ in 0..100 {
            let (mut p0, mut p1) = (1.0, t);
            for k in 2..=n {
                let kf = k as f64;
                let p2 = ((2.0 * kf - 1.0) * t * p1 - (kf - 1.0) * p0) / kf;
                p0 = p1;
                p1 = p2;
            }
            dp = nf * (t * p1 - p0) / (t * t - 1.0);
            let step = p1 / dp;
            t -= step;
            if step.abs() < 1e-16 {
                break;
            }
        }
        x.push(0.5 * (1.0 + t));
        w.push(1.0 / ((1.0 - t * t) * dp * dp));
    }
    Rule { x, w }
}

fn rule(n: usize) -> &'static Rule {
    static R5: OnceLock<Rule> = OnceLock::new();
    static R8: OnceLock<Rule> = OnceLock::new();
    static R16: OnceLock<Rule> = OnceLock::new();
    match n {
        5 => R5.get_or_init(|| legendre_rule(5)),
        8 => R8.get_or_init(|| legendre_rule(8)),
        _ => R16.get_or_init(|| legendre_rule(16)),
    }
}

/// Höchste Zahl der Abschnitte der adaptiven Integration.
const MAX_PANELS: usize = 1 << 14;

/// Gauß-Legendre (8 Punkte) über `panels` gleiche Abschnitte; liefert Wert und Integral von |f|.
fn gauss(f: &dyn Fn(f64) -> f64, a: f64, b: f64, panels: usize) -> (f64, f64) {
    let r = rule(8);
    let h = (b - a) / panels as f64;
    let (mut sum, mut abs) = (0.0, 0.0);
    for p in 0..panels {
        let lo = a + h * p as f64;
        for (x, w) in r.x.iter().zip(&r.w) {
            let y = f(lo + h * x) * w;
            sum += y;
            abs += y.abs();
        }
    }
    (sum * h, abs * h)
}

/// Integral über `[a, b]`, die Abschnitte verdoppeln sich, bis sich der Wert um weniger als
/// 1e-12 (relativ zu ∫|f|) ändert.
fn integrate(f: &dyn Fn(f64) -> f64, a: f64, b: f64, panels0: usize) -> f64 {
    if a == b {
        return 0.0;
    }
    let mut n = panels0.max(1);
    let (mut prev, _) = gauss(f, a, b, n);
    loop {
        n *= 2;
        let (cur, abs) = gauss(f, a, b, n);
        if (cur - prev).abs() <= 1e-12 * abs || n >= MAX_PANELS || !cur.is_finite() {
            return cur;
        }
        prev = cur;
    }
}

/// Teilintervalle von `[lo, hi]`, an deren Grenzen die Kurve nicht glatt sein muss (innere
/// Knoten einer Freiformkurve) samt Startzahl der Abschnitte.
fn pieces(curve: &Curve, lo: f64, hi: f64) -> Vec<(f64, f64, usize)> {
    match curve {
        Curve::Nurbs(c) => {
            let (d0, d1) = c.domain();
            let eps = 1e-12 * (d1 - d0).abs().max(1.0);
            if lo >= d0 - eps && hi <= d1 + eps {
                let mut cuts = vec![lo];
                cuts.extend(
                    c.knots()
                        .knots()
                        .iter()
                        .copied()
                        .filter(|k| *k > lo + eps && *k < hi - eps),
                );
                cuts.push(hi);
                cuts.dedup_by(|b, a| (*b - *a).abs() <= eps);
                return cuts.windows(2).map(|w| (w[0], w[1], 2)).collect();
            }
            vec![(lo, hi, nurbs_divisions(c, lo, hi, 0.2))]
        }
        Curve::Line { .. } => vec![(lo, hi, 2)],
        _ => vec![(lo, hi, 4)],
    }
}

/// `∫ g(t) dt` von `t0` nach `t1` (Vorzeichen wechselt mit der Richtung), knotenweise adaptiv.
fn line_integral(curve: &Curve, t0: f64, t1: f64, g: &dyn Fn(f64) -> f64) -> f64 {
    let (lo, hi, sign) = if t0 <= t1 {
        (t0, t1, 1.0)
    } else {
        (t1, t0, -1.0)
    };
    sign * pieces(curve, lo, hi)
        .into_iter()
        .map(|(a, b, n)| integrate(g, a, b, n))
        .sum::<f64>()
}

// ---------------------------------------------------------------------------------------------
// Längen
// ---------------------------------------------------------------------------------------------

/// Länge der Kurve von `t0` bis `t1` (die Richtung ist gleichgültig).
pub fn curve_length(curve: &Curve, t0: f64, t1: f64) -> f64 {
    match curve {
        Curve::Line { dir, .. } => (t1 - t0).abs() * dir.length(),
        Curve::Circle { radius, .. } => (t1 - t0).abs() * radius.abs(),
        _ => line_integral(curve, t0, t1, &|t| curve.tangent(t).length()).abs(),
    }
}

pub fn edge_length(solid: &Solid, edge: Id<Edge>) -> f64 {
    let e = &solid.edges[edge];
    curve_length(&e.curve, e.t0, e.t1)
}

/// Gesamte Randlänge einer Fläche (alle Ränder). Kanten, die in der Fläche zweimal vorkommen
/// (Nähte), sind keine Ränder und zählen nicht.
pub fn loop_length(solid: &Solid, face: Id<Face>) -> f64 {
    let f = &solid.faces[face];
    let mut seen: HashMap<Id<Edge>, usize> = HashMap::new();
    for he in std::iter::once(&f.outer)
        .chain(f.inner.iter())
        .flat_map(|l| l.half_edges.iter())
    {
        *seen.entry(he.edge).or_default() += 1;
    }
    seen.into_iter()
        .filter(|(_, n)| *n == 1)
        .map(|(e, _)| edge_length(solid, e))
        .sum()
}

// ---------------------------------------------------------------------------------------------
// Kreise und Radien
// ---------------------------------------------------------------------------------------------

/// Kreiskante (voll oder Bogen); andere Kurven sind keine Kreise.
pub fn edge_circle(solid: &Solid, edge: Id<Edge>) -> Option<Circle> {
    let e = &solid.edges[edge];
    let Curve::Circle { frame, radius } = &e.curve else {
        return None;
    };
    Some(Circle {
        center: frame.origin,
        axis: frame.z,
        radius: *radius,
        full: (e.t1 - e.t0).abs() >= TAU - 1e-9,
    })
}

/// Ebene Kreisfläche: eine Ebene, deren einziger Rand aus Stücken eines Kreises besteht, die
/// zusammen den ganzen Kreis ergeben.
pub fn face_circle(solid: &Solid, face: Id<Face>) -> Option<Circle> {
    let f = &solid.faces[face];
    if !matches!(f.surface, Surface::Plane { .. }) || !f.inner.is_empty() {
        return None;
    }
    let mut first: Option<(Frame, f64)> = None;
    let mut sweep = 0.0;
    for he in &f.outer.half_edges {
        let e = &solid.edges[he.edge];
        let Curve::Circle { frame, radius } = &e.curve else {
            return None;
        };
        match &first {
            None => first = Some((*frame, *radius)),
            Some((f0, r0)) => {
                let eps = 1e-9 * r0.abs().max(1.0);
                if (radius - r0).abs() > eps
                    || frame.origin.distance(f0.origin) > eps
                    || frame.z.cross(f0.z).length() > 1e-9
                {
                    return None;
                }
            }
        }
        sweep += (e.t1 - e.t0).abs();
    }
    let (frame, radius) = first?;
    if (sweep - TAU).abs() > 1e-9 {
        return None;
    }
    Some(Circle {
        center: frame.origin,
        axis: frame.z,
        radius,
        full: true,
    })
}

/// Rundungsfläche? (Rollen „Rundung n“ aus dem Kernel; der Bezeichner bleibt deutsch.)
fn is_fillet(tag: &Option<FaceTag>) -> bool {
    tag.as_ref().is_some_and(|t| t.role.starts_with("Rundung"))
}

/// Radius einer Fläche mit konstantem Radius samt Punkt und Richtung der Achse: Zylinder und
/// Torus einer Rundung (dort der kleine Radius, die Achse ist die Torusachse).
pub fn face_radius(solid: &Solid, face: Id<Face>) -> Option<(f64, DVec3, DVec3)> {
    let f = &solid.faces[face];
    match &f.surface {
        Surface::Cylinder { frame, radius } => Some((*radius, frame.origin, frame.z)),
        Surface::Torus { frame, minor, .. } if is_fillet(&f.tag) => {
            Some((*minor, frame.origin, frame.z))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Flächen
// ---------------------------------------------------------------------------------------------

/// Fläche der (beschnittenen) Fläche.
pub fn face_area(solid: &Solid, face: Id<Face>) -> f64 {
    let geom = face_geom(solid, face);
    match &geom.surface {
        Surface::Plane { frame } => plane_area(&geom, frame),
        _ => curved_area(&geom),
    }
}

/// Ebene Fläche: `½ ∮ (p − o) × dp · z` über alle Ränder (Löcher laufen entgegengesetzt).
fn plane_area(geom: &FaceGeom, frame: &Frame) -> f64 {
    let mut total = 0.0;
    for seg in geom.loops.iter().flatten() {
        let Seg { curve, t0, t1 } = seg;
        total += line_integral(curve, *t0, *t1, &|t| {
            0.5 * (curve.point(t) - frame.origin)
                .cross(curve.tangent(t))
                .dot(frame.z)
        });
    }
    total.abs()
}

/// Stammfunktion `G(v)` von `|Sᵤ × Sᵥ|` (die bei allen Analytikflächen nur von `v` abhängt).
fn antiderivative(surface: &Surface) -> Option<Box<dyn Fn(f64) -> f64 + '_>> {
    match surface {
        Surface::Cylinder { radius, .. } => {
            let r = *radius;
            Some(Box::new(move |v| r * v))
        }
        Surface::Cone { radius, slope, .. } => {
            let (r, s) = (*radius, *slope);
            let k = (1.0 + s * s).sqrt();
            Some(Box::new(move |v| k * (r * v + 0.5 * s * v * v)))
        }
        Surface::Sphere { radius, .. } => {
            let r2 = radius * radius;
            Some(Box::new(move |v| r2 * v.sin()))
        }
        Surface::Torus { major, minor, .. } => {
            let (a, b) = (*major, *minor);
            Some(Box::new(move |v| b * (a * v + b * v.sin())))
        }
        _ => None,
    }
}

/// Abtastpunkte einer Schleife; `level` verdoppelt die Zahl der Punkte je Stück.
fn loop_samples(lp: &[Seg], level: usize) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for s in lp {
        let span = (s.t1 - s.t0).abs();
        let base = match &s.curve {
            Curve::Line { .. } => 1,
            Curve::Nurbs(c) => nurbs_divisions(c, s.t0, s.t1, TAU / 72.0).max(2),
            _ => ((span / TAU * 72.0).ceil() as usize).max(2),
        };
        let n = if matches!(s.curve, Curve::Line { .. }) {
            base
        } else {
            base << level
        };
        pts.extend((0..n).map(|j| s.at(j as f64 / n as f64)));
    }
    pts
}

fn curved_area(geom: &FaceGeom) -> f64 {
    let nurbs = matches!(geom.surface, Surface::Nurbs(_));
    let polys_at = |level: usize| -> Vec<Vec<DVec2>> {
        geom.loops
            .iter()
            .map(|lp| points_to_uv(&geom.surface, geom.same_sense, &loop_samples(lp, level)))
            .collect()
    };
    let level_area = |level: usize| -> f64 {
        let polys = polys_at(level);
        match (&geom.surface, antiderivative(&geom.surface)) {
            (_, Some(g)) => green_area(&polys, &*g),
            (Surface::Nurbs(d), None) => nurbs_area(d, &polys),
            _ => 0.0,
        }
    };
    romberg(if nurbs { 4 } else { 8 }, level_area)
}

/// Romberg-Extrapolation über die Verfeinerungsstufen (Fehler des Sehnenpolygons ∝ h², h²·…).
/// Ende, sobald sich der extrapolierte Wert um weniger als 1e-11 (relativ) ändert.
fn romberg(max_level: usize, level: impl Fn(usize) -> f64) -> f64 {
    let mut prev_row: Vec<f64> = Vec::new();
    let mut last: Option<f64> = None;
    for k in 0..=max_level {
        let mut row = vec![level(k)];
        for j in 1..=k {
            let p = 4f64.powi(j as i32);
            row.push((p * row[j - 1] - prev_row[j - 1]) / (p - 1.0));
        }
        let best = row[k];
        if !best.is_finite() {
            return last.unwrap_or(0.0);
        }
        if k >= 2 {
            if let Some(l) = last
                && (best - l).abs() <= 1e-11 * best.abs()
            {
                return best;
            }
            last = Some(best);
        }
        prev_row = row;
    }
    last.unwrap_or(0.0)
}

/// `∮ G(v) du` über die Polygone (Greenscher Satz: Gebiet = |∮|, Löcher laufen entgegengesetzt).
fn green_area(polys: &[Vec<DVec2>], g: &dyn Fn(f64) -> f64) -> f64 {
    let r = rule(16);
    let mut total = 0.0;
    for poly in polys {
        let n = poly.len();
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let du = b.x - a.x;
            if du == 0.0 {
                continue;
            }
            let mean: f64 =
                r.x.iter()
                    .zip(&r.w)
                    .map(|(x, w)| w * g(a.y + x * (b.y - a.y)))
                    .sum();
            total += du * mean;
        }
    }
    total.abs()
}

/// Freiformfläche: Dreiecke des Parametergebiets, je Dreieck Gauß-Punkte, adaptiv verfeinert.
fn nurbs_area(d: &NurbsSurfaceData, polys: &[Vec<DVec2>]) -> f64 {
    let density = |p: DVec2| -> f64 {
        let (u, v) = d.wrap(p.x, p.y);
        let s = d.surface().derivs(u, v, 1);
        s[1][0].cross(s[0][1]).length()
    };
    let rings: Vec<Vec<DVec2>> = polys.iter().map(|p| simplify(p)).collect();
    triangulate(&rings)
        .into_iter()
        .map(|t| {
            let twice_area = (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
            let whole = triangle_rule(&density, t, twice_area);
            refine_triangle(&density, t, twice_area, whole, 0)
        })
        .sum()
}

/// Entfernt Punkte, die (bis auf 1e-12 der Länge) auf der Strecke ihrer Nachbarn liegen: Gerade
/// Ränder im Parameterraum (Isolinien) brauchen keine Zwischenpunkte, und sie erzeugten sonst
/// Hunderte schmale Dreiecke.
fn simplify(ring: &[DVec2]) -> Vec<DVec2> {
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let mut out: Vec<DVec2> = Vec::with_capacity(n);
    for i in 0..n {
        let p = ring[i];
        let next = ring[(i + 1) % n];
        match out.last() {
            Some(&prev) => {
                let chord = next - prev;
                let len = chord.length();
                let on_chord = len > 0.0
                    && chord.perp_dot(p - prev).abs() <= 1e-12 * len * len
                    && (p - prev).dot(chord) > 0.0
                    && (p - prev).dot(chord) < len * len;
                if !on_chord {
                    out.push(p);
                }
            }
            None => out.push(p),
        }
    }
    if out.len() < 3 { ring.to_vec() } else { out }
}

/// 5 × 5 Gauß-Punkte auf dem Dreieck (Duffy-Abbildung des Quadrats).
/// `twice_area` wird übergeben (statt aus den Ecken gerechnet), damit die vier Teildreiecke beim
/// Verfeinern genau ein Viertel haben und schmale Dreiecke keinen Rundungsfehler einschleppen.
fn triangle_rule(f: &dyn Fn(DVec2) -> f64, t: [DVec2; 3], twice_area: f64) -> f64 {
    let r = rule(5);
    let mut sum = 0.0;
    for (a, wa) in r.x.iter().zip(&r.w) {
        for (b, wb) in r.x.iter().zip(&r.w) {
            let p = t[0] + (t[1] - t[0]) * *a + (t[2] - t[1]) * (a * b);
            sum += wa * wb * a * f(p);
        }
    }
    sum * twice_area
}

/// Teilt das Dreieck in vier, bis sich der Wert um weniger als 1e-11 (relativ) ändert.
fn refine_triangle(
    f: &dyn Fn(DVec2) -> f64,
    t: [DVec2; 3],
    twice_area: f64,
    whole: f64,
    depth: usize,
) -> f64 {
    let quarter = twice_area * 0.25;
    let m = [
        (t[0] + t[1]) * 0.5,
        (t[1] + t[2]) * 0.5,
        (t[2] + t[0]) * 0.5,
    ];
    let kids = [
        [t[0], m[0], m[2]],
        [m[0], t[1], m[1]],
        [m[2], m[1], t[2]],
        [m[0], m[1], m[2]],
    ];
    let parts = kids.map(|k| triangle_rule(f, k, quarter));
    let sum: f64 = parts.iter().sum();
    if depth >= 6 || (sum - whole).abs() <= 1e-11 * sum.abs() {
        return sum;
    }
    kids.iter()
        .zip(parts)
        .map(|(k, p)| refine_triangle(f, *k, quarter, p, depth + 1))
        .sum()
}

/// Fläche eines Netzes: Summe aller Dreiecke.
pub fn mesh_area(mesh: &Mesh) -> f64 {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let p = |i: u32| mesh.positions[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            0.5 * (b - a).cross(c - a).length()
        })
        .sum()
}
