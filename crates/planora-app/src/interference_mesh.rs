//! Kollision für Netzkörper: Ein Netz hat kein Volumen, die Prüfung sagt nur, ob sich zwei Netze
//! durchdringen. Grundlage ist der Dreiecks-Schnitttest nach Möller (1997); liegt kein Dreieck
//! quer zu einem anderen, zählt Enthaltensein.

use planora_math::DVec3;
use planora_mesh::Mesh;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// Abstände zur Ebene unterhalb dieses Werts (mm) gelten als „auf der Ebene“.
const PLANE_EPS: f64 = 1e-9;
/// Raster, auf dem Eckpunkte beim Prüfen auf ein geschlossenes Netz gleich werden (mm).
const WELD: f64 = 1e-6;

/// Ein Dreieck samt Hüllquader.
#[derive(Clone, Copy)]
struct Tri {
    v: [DVec3; 3],
    lo: DVec3,
    hi: DVec3,
}

/// Die Dreiecke des Netzes, deren Hüllquader den Quader `lo`…`hi` berührt.
fn triangles_in(mesh: &Mesh, lo: DVec3, hi: DVec3) -> Vec<Tri> {
    let mut out = Vec::new();
    for t in mesh.indices.as_chunks::<3>().0.iter() {
        let (Some(&a), Some(&b), Some(&c)) = (
            mesh.positions.get(t[0] as usize),
            mesh.positions.get(t[1] as usize),
            mesh.positions.get(t[2] as usize),
        ) else {
            continue;
        };
        let (tlo, thi) = (a.min(b).min(c), a.max(b).max(c));
        if tlo.cmple(hi).all() && thi.cmpge(lo).all() {
            out.push(Tri {
                v: [a, b, c],
                lo: tlo,
                hi: thi,
            });
        }
    }
    out
}

fn bounds(mesh: &Mesh) -> Option<(DVec3, DVec3)> {
    let first = *mesh.positions.first()?;
    Some(
        mesh.positions
            .iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
    )
}

/// Durchdringen sich zwei Netze? Dreieckspaare aus der Hüllquader-Vorauswahl, Schnitttest nach
/// Möller (1997). Ohne Schnitt zählt Enthaltensein: ein Eckpunkt des einen Netzes im anderen
/// (Strahl entlang +x, gerade-ungerade). Das gilt nur für geschlossene Netze; ob eines geschlossen
/// ist, sagen `a_closed` und `b_closed` (je Körper einmal mit [`is_closed`] bestimmt). `None`,
/// wenn `cancel` gesetzt wurde.
pub fn mesh_pair_overlaps(
    a: &Mesh,
    a_closed: bool,
    b: &Mesh,
    b_closed: bool,
    cancel: &AtomicBool,
) -> Option<bool> {
    let (Some((alo, ahi)), Some((blo, bhi))) = (bounds(a), bounds(b)) else {
        return Some(false);
    };
    let (lo, hi) = (alo.max(blo), ahi.min(bhi));
    if !lo.cmple(hi).all() {
        return Some(false);
    }
    let mut ta = triangles_in(a, lo, hi);
    let mut tb = triangles_in(b, lo, hi);
    ta.sort_by(|x, y| x.lo.x.total_cmp(&y.lo.x));
    tb.sort_by(|x, y| x.lo.x.total_cmp(&y.lo.x));
    if sweep_hits(&ta, &tb, cancel)? {
        return Some(true);
    }
    // Kein Dreieck liegt quer: entweder getrennt oder das eine Netz steckt ganz im anderen.
    Some((b_closed && contains_vertex(a, b)) || (a_closed && contains_vertex(b, a)))
}

/// Gibt es ein Paar aus `ta` und `tb`, dessen Dreiecke sich schneiden? Beide Listen sind nach
/// `lo.x` sortiert (Sweep entlang x, dann Hüllquader in y und z, dann der genaue Test).
fn sweep_hits(ta: &[Tri], tb: &[Tri], cancel: &AtomicBool) -> Option<bool> {
    let boxes_meet = |p: &Tri, q: &Tri| p.lo.cmple(q.hi).all() && q.lo.cmple(p.hi).all();
    let (mut i, mut j) = (0, 0);
    while i < ta.len() && j < tb.len() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if ta[i].lo.x <= tb[j].lo.x {
            for q in tb[j..].iter().take_while(|q| q.lo.x <= ta[i].hi.x) {
                if boxes_meet(&ta[i], q) && triangles_cross(&ta[i].v, &q.v) {
                    return Some(true);
                }
            }
            i += 1;
        } else {
            for p in ta[i..].iter().take_while(|p| p.lo.x <= tb[j].hi.x) {
                if boxes_meet(p, &tb[j]) && triangles_cross(&p.v, &tb[j].v) {
                    return Some(true);
                }
            }
            j += 1;
        }
    }
    Some(false)
}

/// Abstände der Ecken von `t` zur Ebene durch `p0` mit Normale `n` (Werte nahe 0 auf 0 gesetzt).
fn plane_distances(t: &[DVec3; 3], p0: DVec3, n: DVec3) -> [f64; 3] {
    t.map(|v| {
        let d = n.dot(v - p0);
        if d.abs() < PLANE_EPS { 0.0 } else { d }
    })
}

/// Liegt das Dreieck mit den Abständen `d` echt auf beiden Seiten der Ebene?
fn straddles(d: &[f64; 3]) -> bool {
    d.iter().any(|&x| x > 0.0) && d.iter().any(|&x| x < 0.0)
}

/// Das Intervall, in dem das Dreieck `t` (Abstände `d` zur anderen Ebene) die Schnittgerade
/// trifft, als Parameter der Projektion `proj` der Ecken auf die Gerade. Ein Eck liegt allein auf
/// einer Seite; die zwei Kanten von ihm zur anderen Seite liefern die Enden.
fn interval(proj: [f64; 3], d: [f64; 3]) -> (f64, f64) {
    // Das einzelne Eck: das Eck, dessen Vorzeichen (streng) nur einmal vorkommt; Ecken auf der
    // Ebene (0) gehören zu keiner Seite.
    let pos = d.iter().filter(|&&x| x > 0.0).count();
    let want_positive = pos == 1;
    let lone = d
        .iter()
        .position(|&x| if want_positive { x > 0.0 } else { x < 0.0 })
        .unwrap_or(0);
    let (i, j) = match lone {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    };
    let at = |k: usize| proj[lone] + (proj[k] - proj[lone]) * d[lone] / (d[lone] - d[k]);
    let (s, e) = (at(i), at(j));
    (s.min(e), s.max(e))
}

/// Schneiden sich die Dreiecke echt (nicht nur in Rand oder Ebene)? Möller (1997): Liegt ein
/// Dreieck ganz auf einer Seite der Ebene des anderen oder beide in einer Ebene, schneiden sie
/// sich nicht in diesem Sinn; sonst müssen sich die Intervalle auf der Schnittgeraden überdecken.
fn triangles_cross(t1: &[DVec3; 3], t2: &[DVec3; 3]) -> bool {
    let n2 = (t2[1] - t2[0]).cross(t2[2] - t2[0]);
    let d1 = plane_distances(t1, t2[0], n2);
    if !straddles(&d1) {
        return false;
    }
    let n1 = (t1[1] - t1[0]).cross(t1[2] - t1[0]);
    let d2 = plane_distances(t2, t1[0], n1);
    if !straddles(&d2) {
        return false;
    }
    // Richtung der Schnittgeraden; größte Komponente zum Projizieren.
    let dir = n1.cross(n2);
    let axis = if dir.x.abs() >= dir.y.abs() && dir.x.abs() >= dir.z.abs() {
        0
    } else if dir.y.abs() >= dir.z.abs() {
        1
    } else {
        2
    };
    if dir[axis].abs() < 1e-18 {
        return false;
    }
    let proj = |t: &[DVec3; 3]| t.map(|v| v[axis]);
    let (a0, a1) = interval(proj(t1), d1);
    let (b0, b1) = interval(proj(t2), d2);
    a0.max(b0) < a1.min(b1) - PLANE_EPS
}

/// Ist jede Kante des Netzes mit einer gleichen Kante verbunden (Eckpunkte auf dem Raster
/// `WELD` verschmolzen)? Nur dann hat das Netz ein Innen.
pub fn is_closed(mesh: &Mesh) -> bool {
    let key = |p: DVec3| {
        (
            (p.x / WELD).round() as i64,
            (p.y / WELD).round() as i64,
            (p.z / WELD).round() as i64,
        )
    };
    let mut edges: HashMap<_, u32> = HashMap::new();
    for t in mesh.indices.as_chunks::<3>().0.iter() {
        let Some(k) = t
            .iter()
            .map(|&i| mesh.positions.get(i as usize).copied().map(key))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        for (p, q) in [(k[0], k[1]), (k[1], k[2]), (k[2], k[0])] {
            *edges
                .entry(if p <= q { (p, q) } else { (q, p) })
                .or_insert(0) += 1;
        }
    }
    !edges.is_empty() && edges.values().all(|&n| n % 2 == 0)
}

/// Liegt der erste Eckpunkt von `inner` im Inneren des geschlossenen Netzes `outer`? Strahl entlang +x, die Treffer
/// werden gezählt (ungerade: innen). Der Strahl wird um ein Winziges versetzt, damit er keine
/// Kante und kein Eck genau trifft.
fn contains_vertex(inner: &Mesh, outer: &Mesh) -> bool {
    let Some(&p) = inner.positions.first() else {
        return false;
    };
    let (py, pz) = (p.y + 1.234_567e-7, p.z + 7.654_321e-8);
    let mut hits = 0usize;
    for t in outer.indices.as_chunks::<3>().0.iter() {
        let (Some(&a), Some(&b), Some(&c)) = (
            outer.positions.get(t[0] as usize),
            outer.positions.get(t[1] as usize),
            outer.positions.get(t[2] as usize),
        ) else {
            continue;
        };
        // Dreieck in die y-z-Ebene projiziert: liegt (py, pz) darin?
        let edge = |u: DVec3, v: DVec3| (v.y - u.y) * (pz - u.z) - (v.z - u.z) * (py - u.y);
        let (e0, e1, e2) = (edge(a, b), edge(b, c), edge(c, a));
        let inside = (e0 > 0.0 && e1 > 0.0 && e2 > 0.0) || (e0 < 0.0 && e1 < 0.0 && e2 < 0.0);
        if !inside {
            continue;
        }
        // x der Ebene des Dreiecks an dieser Stelle.
        let n = (b - a).cross(c - a);
        if n.x.abs() < 1e-18 {
            continue;
        }
        let x = a.x - (n.y * (py - a.y) + n.z * (pz - a.z)) / n.x;
        if x > p.x {
            hits += 1;
        }
    }
    hits % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Würfelnetz mit Kantenlänge `s`, Ecke bei `at`; 12 Dreiecke, geteilte Eckpunkte.
    fn cube(at: DVec3, s: f64) -> Mesh {
        let corner = |i: u32| {
            at + DVec3::new(
                f64::from(i & 1) * s,
                f64::from((i >> 1) & 1) * s,
                f64::from((i >> 2) & 1) * s,
            )
        };
        Mesh {
            positions: (0..8).map(corner).collect(),
            indices: vec![
                0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2,
                4, 6, 1, 3, 5, 3, 7, 5,
            ],
            ..Mesh::default()
        }
    }

    /// Prüft das Paar mit den echten Geschlossenheiten der Netze.
    fn pair(a: &Mesh, b: &Mesh) -> bool {
        mesh_pair_overlaps(a, is_closed(a), b, is_closed(b), &AtomicBool::new(false)).unwrap()
    }

    #[test]
    fn overlapping_cubes_overlap() {
        let a = cube(DVec3::ZERO, 10.0);
        let b = cube(DVec3::new(5.0, 5.0, 5.0), 10.0);
        assert!(pair(&a, &b));
        assert!(pair(&b, &a));
    }

    #[test]
    fn separate_cubes_do_not_overlap() {
        let a = cube(DVec3::ZERO, 10.0);
        assert!(!pair(&a, &cube(DVec3::new(30.0, 0.0, 0.0), 10.0)));
    }

    #[test]
    fn touching_cubes_do_not_overlap() {
        let a = cube(DVec3::ZERO, 10.0);
        assert!(!pair(&a, &cube(DVec3::new(10.0, 0.0, 0.0), 10.0)));
    }

    #[test]
    fn small_cube_inside_big_cube_overlaps() {
        let big = cube(DVec3::ZERO, 10.0);
        let small = cube(DVec3::splat(4.0), 2.0);
        assert!(pair(&big, &small));
        assert!(pair(&small, &big));
    }

    #[test]
    fn open_mesh_has_no_inside() {
        // Ein Würfel ohne Deckel enthält nichts.
        let mut open = cube(DVec3::ZERO, 10.0);
        open.indices.truncate(open.indices.len() - 6);
        assert!(!is_closed(&open));
        assert!(!pair(&open, &cube(DVec3::splat(4.0), 2.0)));
    }

    #[test]
    fn cancel_flag_stops_the_test() {
        let a = cube(DVec3::ZERO, 10.0);
        let b = cube(DVec3::splat(5.0), 10.0);
        let cancel = AtomicBool::new(true);
        assert_eq!(mesh_pair_overlaps(&a, true, &b, true, &cancel), None);
    }
}
