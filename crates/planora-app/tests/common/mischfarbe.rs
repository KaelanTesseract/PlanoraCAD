//! Gemischte Farbe einer durchscheinenden Überlagerung, so wie die Grafikkarte sie zeichnet:
//! alle Dreiecke in ihrer Reihenfolge, ohne Tiefentest.

use planora_math::DVec3;
use planora_render::OverlayDraw;

/// Wo der Strahl `from` + t·`dir` das Dreieck trifft (Möller–Trumbore), ohne Randtreffer.
fn hit(from: DVec3, dir: DVec3, [a, b, c]: [DVec3; 3]) -> bool {
    let (e1, e2) = (b - a, c - a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-14 {
        return false;
    }
    let s = (from - a) / det;
    let q = s.cross(e1);
    let (u, v) = (s.dot(p), dir.dot(q));
    u >= 0.0 && v >= 0.0 && u + v <= 1.0 && e2.dot(q) > 0.0
}

/// Farbe über grauem Grund, wo das Auge bei `eye` den Punkt `at` sieht, und wie viele Dreiecke
/// dort übereinanderliegen.
pub fn mixed(overlay: &OverlayDraw, eye: DVec3, at: DVec3) -> ([f32; 3], usize) {
    let mut out = [0.35_f32; 3];
    let mut layers = 0;
    let dir = (at - eye).normalize();
    for tri in overlay.triangles.as_chunks::<3>().0 {
        let corner = |i: usize| DVec3::from(tri[i].position.map(f64::from));
        if hit(eye, dir, [corner(0), corner(1), corner(2)]) {
            let [r, g, b, a] = tri[0].color;
            for (o, c) in out.iter_mut().zip([r, g, b]) {
                *o = *o * (1.0 - a) + c * a;
            }
            layers += 1;
        }
    }
    (out, layers)
}

/// Größter Farbunterschied zwischen Stellen aus `points`, an denen gleich viele Flächen
/// übereinanderliegen; ohne Streifen fast null.
pub fn streaks(overlay: &OverlayDraw, eye: DVec3, points: &[DVec3]) -> f32 {
    let seen: Vec<_> = points.iter().map(|p| mixed(overlay, eye, *p)).collect();
    let mut worst = 0.0_f32;
    for (a, n) in &seen {
        for (b, _) in seen.iter().filter(|(_, m)| m == n) {
            let gap = (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max);
            worst = worst.max(gap);
        }
    }
    worst
}
