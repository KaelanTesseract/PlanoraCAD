//! Umrisslinien gekrümmter Flächen in den Drahtkörper-Stilen (TP 8 Etappe 2, wie Fusion): Dort,
//! wo die Normale quer zum Blick steht. Ohne sie wäre eine Kugel im Drahtkörper unsichtbar und
//! ein Zylinder hätte nur seine zwei Kreise.

use crate::scene::{LineVertex, SceneData};
use glam::Vec3;

/// Über dieser Zahl von Dreiecken entfallen die Umrisslinien: Sie entstehen je Bild auf der CPU.
pub const MAX_SILHOUETTE_TRIANGLES: usize = 2_000_000;

/// Umrisslinien aller Flächen der Szene für ein Auge in `eye`, als Linienliste in `color`.
/// Parallel kommt `eye` weit entlang der Blickachse ([`crate::OrbitCamera::shading_eye`]).
///
/// Je Dreieck wird `n · (eye − p)` an den Ecken bestimmt und zwischen ihnen linear die Null
/// gesucht. Ebene Flächen haben an allen Ecken denselben Wert und ergeben keine Linie.
pub fn silhouette_lines(scene: &SceneData, eye: Vec3, color: [f32; 4]) -> Vec<LineVertex> {
    let mut out = Vec::new();
    if scene.face_indices.len() / 3 > MAX_SILHOUETTE_TRIANGLES {
        return out;
    }
    for tri in scene.face_indices.as_chunks::<3>().0 {
        let v = [tri[0], tri[1], tri[2]].map(|i| &scene.face_vertices[i as usize]);
        // Gleiche Normalen: eben, kein Umriss (billig vor dem Rechnen aussortiert).
        if v[0].normal == v[1].normal && v[1].normal == v[2].normal {
            continue;
        }
        let p = v.map(|v| Vec3::from(v.position));
        let d = [0, 1, 2].map(|k| Vec3::from(v[k].normal).dot(eye - p[k]));
        let front = d.map(|d| d >= 0.0);
        if front[0] == front[1] && front[1] == front[2] {
            continue;
        }
        // Genau zwei der drei Seiten wechseln das Vorzeichen.
        let ends = [(0, 1), (1, 2), (2, 0)]
            .into_iter()
            .filter(|&(a, b)| front[a] != front[b])
            .map(|(a, b)| p[a].lerp(p[b], d[a] / (d[a] - d[b])));
        out.extend(ends.map(|q| LineVertex {
            position: q.to_array(),
            color,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Highlight, Palette, build_scene};
    use planora_kernel::{AnalyticKernel, Kernel};
    use planora_math::DVec3;
    use planora_mesh::{TessellationOptions, tessellate};

    #[test]
    fn a_sphere_has_a_closed_circle_and_a_box_nothing() {
        let kernel = AnalyticKernel::default();
        let palette = Palette::dark();
        let lines = |solid| {
            let mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
            let scene = build_scene(&[&mesh], &Highlight::default(), &palette);
            silhouette_lines(&scene, Vec3::new(0.0, 0.0, 1e5), palette.edge_base)
        };
        let ball = lines(kernel.make_sphere(10.0).unwrap());
        assert!(ball.len() >= 32 && ball.len() % 2 == 0, "{}", ball.len());
        for v in &ball {
            let p = Vec3::from(v.position);
            assert!(p.z.abs() < 0.5 && (p.length() - 10.0).abs() < 0.5, "{p}");
        }
        let total: f32 = ball
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| Vec3::from(s[0].position).distance(s[1].position.into()))
            .sum();
        let circle = std::f32::consts::TAU * 10.0;
        assert!((total - circle).abs() < 0.05 * circle, "{total}");
        assert!(lines(kernel.make_box(DVec3::splat(2.0)).unwrap()).is_empty());
    }
}
