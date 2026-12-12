//! Diskrete Krümmung je Netzecke für Netzkörper (TP 10 Paket 3, P3-14). Netzkörper haben keine
//! Flächengleichung; die Krümmungskarte färbt sie mit diesen Eckenwerten.
//!
//! Verfahren nach den üblichen diskreten Operatoren (Meyer, Desbrun, Schröder, Barr 2003):
//! - mittlere Krümmung über den Kotangens-Laplace der Lage,
//! - Gauß-Krümmung über den Winkeldefekt `2π − Σθ`,
//! - beide bezogen auf die gemischte Voronoi-Fläche der Ecke.
//!
//! Die Hauptkrümmungen folgen aus `k = H ± √(H² − K)` (negativer Ausdruck unter der Wurzel wird
//! 0: Nabelpunkt). Bezug ist die Normale aus der Drehrichtung der Dreiecke (gegen den
//! Uhrzeigersinn von außen gesehen = nach außen), konvex positiv wie
//! [`crate::curvature::Curvature`].
//!
//! Ecken an genau derselben Lage zählen als eine (Netze aus Importen haben je Dreieck eigene
//! Ecken). Randecken (eine Kante mit nur einem Dreieck, oder mehr als zwei), Ecken ohne Dreieck
//! und Ecken ohne Fläche bekommen [`Curvature::nan`].

use crate::curvature::Curvature;
use planora_math::{DVec3, TAU};
use std::collections::HashMap;

/// Winkeldefekte unter dieser Grenze (rad) gelten als 0: die Winkelsumme einer ebenen Ecke
/// rauscht in `f64` um einige `1e-16`, und `√(H² − K)` würde daraus `1e-8` machen.
const DEFECT_NOISE: f64 = 1e-12;

/// Hauptkrümmungen je Ecke von `positions` für das Dreiecksnetz `triangles` (Ecken-Indizes, nach
/// außen gewendet). Ergebnis hat die Länge von `positions`; Richtungen `d1`/`d2` sind NaN (das
/// Netz liefert keine).
pub fn vertex_curvatures(positions: &[DVec3], triangles: &[[u32; 3]]) -> Vec<Curvature> {
    // Ecken an derselben Lage zusammenfassen (bitgleich, −0 = +0).
    let key = |p: DVec3| {
        let b = |x: f64| if x == 0.0 { 0u64 } else { x.to_bits() };
        (b(p.x), b(p.y), b(p.z))
    };
    let mut ids: HashMap<(u64, u64, u64), u32> = HashMap::with_capacity(positions.len());
    let weld: Vec<u32> = positions
        .iter()
        .map(|&p| {
            let next = ids.len() as u32;
            *ids.entry(key(p)).or_insert(next)
        })
        .collect();
    let n = ids.len();
    let mut at = vec![DVec3::ZERO; n];
    for (i, &w) in weld.iter().enumerate() {
        at[w as usize] = positions[i];
    }

    let mut laplace = vec![DVec3::ZERO; n];
    let mut normal = vec![DVec3::ZERO; n];
    let mut area = vec![0.0f64; n];
    let mut angles = vec![0.0f64; n];
    let mut used = vec![false; n];
    let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(triangles.len() * 3 / 2);
    for t in triangles {
        let Some(c) = t
            .iter()
            .map(|&i| weld.get(i as usize).copied())
            .collect::<Option<Vec<u32>>>()
        else {
            continue;
        };
        if c[0] == c[1] || c[1] == c[2] || c[2] == c[0] {
            continue;
        }
        let p = [at[c[0] as usize], at[c[1] as usize], at[c[2] as usize]];
        let cross = (p[1] - p[0]).cross(p[2] - p[0]);
        let double_area = cross.length();
        if !double_area.is_finite() || double_area <= 0.0 {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
        // Winkel und Kotangens je Ecke (Ecke k gegenüber der Kante (k+1, k+2)).
        let mut theta = [0.0f64; 3];
        let mut cot = [0.0f64; 3];
        for k in 0..3 {
            let e1 = p[(k + 1) % 3] - p[k];
            let e2 = p[(k + 2) % 3] - p[k];
            let s = e1.cross(e2).length();
            let d = e1.dot(e2);
            theta[k] = s.atan2(d);
            cot[k] = d / s;
        }
        let obtuse = theta.iter().position(|&a| a > TAU / 4.0);
        for k in 0..3 {
            let v = c[k] as usize;
            let (j, l) = ((k + 1) % 3, (k + 2) % 3);
            let (pj, pl) = (p[j] - p[k], p[l] - p[k]);
            // Kotangens-Laplace: Kante (k, j) gewichtet mit dem Kotangens gegenüber (bei l).
            laplace[v] += cot[l] * (p[k] - p[j]) + cot[j] * (p[k] - p[l]);
            normal[v] += cross;
            angles[v] += theta[k];
            used[v] = true;
            area[v] += match obtuse {
                None => (pj.length_squared() * cot[l] + pl.length_squared() * cot[j]) / 8.0,
                Some(o) if o == k => double_area / 4.0,
                Some(_) => double_area / 8.0,
            };
        }
    }

    let mut boundary = vec![false; n];
    for (&(a, b), &count) in &edges {
        if count != 2 {
            boundary[a as usize] = true;
            boundary[b as usize] = true;
        }
    }

    let per_vertex: Vec<Curvature> = (0..n)
        .map(|v| {
            let a = area[v];
            let nrm = normal[v].normalize_or_zero();
            if !used[v] || boundary[v] || a.is_nan() || a <= 0.0 || nrm == DVec3::ZERO {
                return Curvature::nan();
            }
            // Kotangens-Laplace = 2·H·n·(2·A) mit n nach außen und H konvex positiv.
            let hn = laplace[v] / (4.0 * a);
            let h = hn.length().copysign(hn.dot(nrm));
            let mut defect = TAU - angles[v];
            if defect.abs() < DEFECT_NOISE {
                defect = 0.0;
            }
            let k = defect / a;
            let s = (h * h - k).max(0.0).sqrt();
            let (k1, k2) = (h + s, h - s);
            let c = Curvature {
                k1,
                k2,
                d1: DVec3::NAN,
                d2: DVec3::NAN,
                gauss: k1 * k2,
                mean: h,
            };
            if c.is_finite() { c } else { Curvature::nan() }
        })
        .collect();
    weld.iter().map(|&w| per_vertex[w as usize]).collect()
}
