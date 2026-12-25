//! Liegen zwei Seiten einer Fläche enger beieinander, als das Raster der Fußpunktsuche auflöst?
//! Das gilt für geschlossene wie für offene Flächen (Teildrehung, gezogener Spline).

use super::TILE;
use planora_math::DVec3;
use planora_math::nurbs::BezierPatch;

/// Kosinus der größten Drehung der Normale in einem Flicken, der den Fußpunkt enthält und nichts
/// Näheres bringt: Mit höchstens 8° Neigung `a` kommt man auf `cos a` des Abstands heran (1 %).
const SAME_SIDE: f64 = 0.99;

/// Ausschnitt des Rasters mit Hüllquader, mittlerer Normale, Kosinus des größten Winkels dazu und
/// größter Zelle.
struct Patch {
    members: Vec<usize>,
    lo: DVec3,
    hi: DVec3,
    axis: DVec3,
    spread: f64,
    reach: f64,
}

/// Gibt es zwei Rasterpunkte mit entgegengesetzten Normalen, die näher beieinanderliegen als ihre
/// Nachbarn im Raster? Dann kann der nächste Rasterpunkt auf der falschen Seite liegen.
pub(super) fn sheets_close(points: &[DVec3], normals: &[DVec3], nv: usize) -> bool {
    // Alle Normalen in einem Kegel von 45° um die mittlere: Keine zwei stehen gegeneinander.
    let axis = normals.iter().sum::<DVec3>().normalize_or_zero();
    if normals.iter().all(|n| n.dot(axis) > 0.708) {
        return false;
    }
    let nu = points.len() / nv;
    let reach = |k: usize| {
        let (i, j) = (k / nv, k % nv);
        let near = [
            (i > 0).then(|| k - nv),
            (i + 1 < nu).then(|| k + nv),
            (j > 0).then(|| k - 1),
            (j + 1 < nv).then(|| k + 1),
        ];
        near.into_iter()
            .flatten()
            .map(|m| points[k].distance(points[m]))
            .fold(0.0, f64::max)
    };
    let reaches: Vec<f64> = (0..points.len()).map(reach).collect();
    let mut patches = Vec::new();
    for i0 in (0..nu).step_by(TILE) {
        for j0 in (0..nv).step_by(TILE) {
            let members: Vec<usize> = (i0..(i0 + TILE).min(nu))
                .flat_map(|i| (j0..(j0 + TILE).min(nv)).map(move |j| i * nv + j))
                .collect();
            let all = || members.iter().copied();
            let axis = all().map(|k| normals[k]).sum::<DVec3>().normalize_or_zero();
            patches.push(Patch {
                lo: all().fold(DVec3::splat(f64::INFINITY), |a, k| a.min(points[k])),
                hi: all().fold(DVec3::splat(f64::NEG_INFINITY), |a, k| a.max(points[k])),
                spread: all().map(|k| normals[k].dot(axis)).fold(1.0, f64::min),
                reach: all().map(|k| reaches[k]).fold(0.0, f64::max),
                axis,
                members,
            });
        }
    }
    let angle = |c: f64| c.clamp(-1.0, 1.0).acos();
    patches.iter().enumerate().any(|(i, a)| {
        patches[i..].iter().any(|b| {
            let gap = (a.lo - b.hi).max(b.lo - a.hi).max(DVec3::ZERO).length();
            let widest = angle(a.axis.dot(b.axis)) + angle(a.spread) + angle(b.spread);
            gap < a.reach.max(b.reach)
                && widest > std::f64::consts::FRAC_PI_2
                && a.members.iter().any(|&k| {
                    b.members.iter().any(|&m| {
                        normals[k].dot(normals[m]) < 0.0
                            && points[k].distance(points[m]) < reaches[k].max(reaches[m])
                    })
                })
        })
    })
}

/// Enthält der Flicken den Fußpunkt `foot` (Parameter, Normale `normal`) und ist er so flach, dass in
/// ihm nichts nennenswert Näheres liegt? Er muss ihn enthalten: Eine gleich gerichtete Nachbarlage
/// sieht sonst ebenso aus.
pub(super) fn flat_at_foot(q: &BezierPatch, foot: (f64, f64), normal: DVec3) -> bool {
    let holds = |(a, b): (f64, f64), x: f64| a <= x && x <= b;
    let nv = q.degree_v + 1;
    holds(q.u, foot.0)
        && holds(q.v, foot.1)
        && (0..q.degree_u).all(|i| {
            (0..q.degree_v).all(|j| {
                let k = i * nv + j;
                let [a, b, c, d] = [k, k + nv, k + 1, k + nv + 1].map(|k| q.control[k]);
                let turn = (d - a).cross(c - b).normalize_or_zero();
                turn.dot(normal) >= SAME_SIDE
            })
        })
}
