//! Umrisslinien gekrümmter Flächen in den Drahtkörper-Stilen (TP 8 Etappe 2, wie Fusion): Dort,
//! wo die Fläche sich vom Blick abwendet. Ohne sie wäre eine Kugel im Drahtkörper unsichtbar und
//! ein Zylinder hätte nur seine zwei Kreise.
//!
//! Der Umriss läuft auf den Netzkanten zwischen einem Dreieck zum Auge hin und einem vom Auge
//! weg. So liegt er nie hinter dem eigenen Netz und bleibt auch mit Tiefenprüfung bei jedem
//! Winkel und Zoom sichtbar; vom wahren Umriss weicht er höchstens um die Sehnentoleranz ab.

use crate::moved::{MovedBodies, face_range};
use crate::scene::{LineVertex, SceneData};
use glam::Vec3;

/// Über dieser Zahl von Dreiecken entfallen die Umrisslinien: Die Kantenliste entsteht je Szene,
/// die Auswahl daraus je Kamerastellung auf der CPU.
pub const MAX_SILHOUETTE_TRIANGLES: usize = 2_000_000;

/// Wie [`silhouette_lines`]; die Körper aus `moved` stehen dabei in ihrer gezeichneten Lage.
pub(crate) fn placed_silhouette_lines(
    scene: &SceneData,
    edges: &[ContourEdge],
    eye: Vec3,
    moved: Option<&MovedBodies>,
) -> Vec<LineVertex> {
    let Some(m) = moved else {
        return silhouette_lines(scene, edges, eye);
    };
    let ranges: Vec<_> = scene
        .bodies
        .iter()
        .filter(|b| m.bodies.contains(&b.body))
        .map(face_range)
        .collect();
    let (away, still): (Vec<_>, Vec<_>) = edges
        .iter()
        .copied()
        .partition(|e| ranges.iter().any(|r| r.contains(&(e.tris[0] * 3))));
    let here = if m.keep_original { edges } else { &still };
    let mut lines = silhouette_lines(scene, here, eye);
    // Der Umriss entsteht in der alten Lage, vom ebenso zurückbewegten Auge aus.
    let local_eye = m.matrix.inverse().transform_point3(eye);
    let away = silhouette_lines(scene, &away, local_eye);
    lines.extend(away.into_iter().map(|v| LineVertex {
        position: m.matrix.transform_point3(v.position.into()).to_array(),
        ..v
    }));
    lines
}

/// So ähnlich müssen die Eckennormalen zweier Dreiecke sein (Skalarprodukt), damit die Fläche
/// über ihre Kante glatt weiterläuft. Scharfe Kanten zeichnet die Szene schon selbst.
const SMOOTH_DOT: f32 = 0.999;

/// Rasterschritte über die größte Koordinate der Szene, in denen Ecken als gleich gelten (etwa die
/// Genauigkeit von `f32` mit etwas Luft: 0,001 mm bei 1 m).
const SNAP_STEPS: f32 = 1_048_576.0;

/// Faktor der schnellen Streuung (wie FxHash).
const HASH_FACTOR: u64 = 0x517c_c1b7_2722_0a95;

/// Eine glatte Netzkante zwischen zwei nicht ebenen Dreiecken: mögliches Stück eines Umrisses.
#[derive(Clone, Copy, Debug)]
pub struct ContourEdge {
    ends: [Vec3; 2],
    /// Normalen der beiden Dreiecke (nicht normiert).
    normals: [Vec3; 2],
    /// Nummern der beiden Dreiecke (für die Farbe gewählter Flächen).
    tris: [u32; 2],
}

/// Alle Netzkanten der Szene, die einen Umriss bilden können. Flächen und Nahtstellen werden über
/// gleiche Ecken verbunden, also auch ein Zylinder an seiner Naht und eine Verrundung an der
/// ebenen Fläche daneben. Hängt nur von der Geometrie ab ([`geometry_key`]).
pub fn contour_edges(scene: &SceneData) -> Vec<ContourEdge> {
    let tris = scene.face_indices.as_chunks::<3>().0;
    if tris.len() > MAX_SILHOUETTE_TRIANGLES {
        return Vec::new();
    }
    let position = |i: u32| Vec3::from(scene.face_vertices[i as usize].position);
    let normal = |i: u32| Vec3::from(scene.face_vertices[i as usize].normal);
    // Gleiche Ecken werden auf einem feinen Raster verglichen: Am Pol einer Kugel weichen sie um
    // Rundungsreste voneinander ab, bitgleich wären sie nicht.
    let extent = scene
        .face_vertices
        .iter()
        .flat_map(|v| v.position)
        .fold(0.0_f32, |m, x| m.max(x.abs()));
    let per_step = SNAP_STEPS / extent.max(f32::MIN_POSITIVE);
    let snapped = |i: u32| (position(i) * per_step).round().as_ivec3().to_array();
    let facet = |t: usize| {
        let [a, b, c] = tris[t].map(position);
        (b - a).cross(c - a)
    };
    // Ecken der Kante `side` von Dreieck `t`, in einer Reihenfolge, die nur von ihrer Lage abhängt.
    let edge = |t: usize, side: usize| {
        let (i, j) = (tris[t][side], tris[t][(side + 1) % 3]);
        if snapped(i) <= snapped(j) {
            (i, j)
        } else {
            (j, i)
        }
    };
    let mut sides: Vec<(u64, u32, u8)> = Vec::with_capacity(tris.len() * 3);
    for (t, tri) in tris.iter().enumerate() {
        // Entartete Dreiecke (Pole) haben keine Richtung; ihre Nachbarn treffen sich direkt.
        let [a, b, c] = tri.map(snapped);
        if a == b || b == c || c == a || facet(t) == Vec3::ZERO {
            continue;
        }
        for side in 0..3 {
            let (i, j) = edge(t, side);
            let hash = snapped(i).into_iter().chain(snapped(j)).fold(0u64, |h, b| {
                (h.rotate_left(5) ^ u64::from(b as u32)).wrapping_mul(HASH_FACTOR)
            });
            sides.push((hash, t as u32, side as u8));
        }
    }
    sides.sort_unstable();
    let mut out = Vec::new();
    let mut rest: Vec<(u32, u8)> = Vec::new();
    for group in sides.chunk_by(|a, b| a.0 == b.0) {
        rest.clear();
        for &(_, t, side) in group {
            let (i, j) = edge(t as usize, side.into());
            // Der Nachbar hat dieselben Ecken und dort (fast) dieselbe Normale.
            let partner = rest.iter().position(|&(u, other)| {
                let (k, l) = edge(u as usize, other.into());
                snapped(i) == snapped(k)
                    && snapped(j) == snapped(l)
                    && normal(i).dot(normal(k)) > SMOOTH_DOT
                    && normal(j).dot(normal(l)) > SMOOTH_DOT
            });
            let Some(at) = partner else {
                rest.push((t, side));
                continue;
            };
            let (u, _) = rest.swap_remove(at);
            let normals = [facet(t as usize), facet(u as usize)];
            // In einer Ebene wenden sich beide zugleich ab: nie ein Umriss.
            let flat = normals[0]
                .normalize_or_zero()
                .dot(normals[1].normalize_or_zero());
            if flat > 1.0 - 1e-7 {
                continue;
            }
            out.push(ContourEdge {
                ends: [position(i), position(j)],
                normals,
                tris: [t, u],
            });
        }
    }
    out
}

/// Kennzahl der Geometrie der Szene: Hover und Auswahl ändern nur Farben, dann gelten die
/// [`contour_edges`] weiter.
pub fn geometry_key(scene: &SceneData) -> u64 {
    let step = |h: u64, v: u32| (h.rotate_left(5) ^ u64::from(v)).wrapping_mul(HASH_FACTOR);
    let key = scene.face_indices.iter().fold(0, |h, &i| step(h, i));
    scene.face_vertices.iter().fold(key, |h, v| {
        v.position
            .iter()
            .chain(&v.normal)
            .fold(h, |h, x| step(h, x.to_bits()))
    })
}

/// Die Umrisslinien aus `edges` ([`contour_edges`] derselben Szene) für ein Auge in `eye`, als
/// Linienliste. Parallel kommt `eye` weit entlang der Blickachse
/// ([`crate::OrbitCamera::shading_eye`]). Gewählte und überfahrene Flächen färben ihren Umriss
/// ([`SceneData::outline_marks`]).
pub fn silhouette_lines(scene: &SceneData, edges: &[ContourEdge], eye: Vec3) -> Vec<LineVertex> {
    let mut marks: Vec<_> = scene.outline_marks.iter().collect();
    marks.sort_unstable_by_key(|(range, _)| range.start);
    let color_of = |t: u32| {
        let first = t * 3;
        let after = marks.partition_point(|(range, _)| range.start <= first);
        let (range, color) = marks.get(after.checked_sub(1)?)?;
        range.contains(&first).then_some(*color)
    };
    edges
        .iter()
        .filter(|e| {
            let [a, b] = e.normals.map(|n| n.dot(eye - e.ends[0]) >= 0.0);
            a != b
        })
        .flat_map(|e| {
            let color = color_of(e.tris[0])
                .or_else(|| color_of(e.tris[1]))
                .unwrap_or(scene.edge_base);
            e.ends.map(|p| LineVertex {
                position: p.to_array(),
                color,
            })
        })
        .collect()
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
            silhouette_lines(&scene, &contour_edges(&scene), Vec3::new(0.0, 0.0, 1e5))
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

    /// Gewählte und überfahrene Körper färben ihren Umriss, die anderen bleiben.
    #[test]
    fn a_marked_body_colors_its_outline() {
        let kernel = AnalyticKernel::default();
        let palette = Palette::dark();
        let ball = tessellate(
            &kernel.make_sphere(10.0).unwrap(),
            &TessellationOptions::default(),
        )
        .unwrap();
        let pick = Some(crate::Pick::Body(1));
        for (highlight, color) in [
            (Highlight::single(pick, None), palette.edge_hover),
            (Highlight::single(None, pick), palette.edge_selected),
        ] {
            let scene =
                crate::build_scene_view(&[&ball, &ball], &highlight, &[], &[], &palette, true);
            let lines = silhouette_lines(&scene, &contour_edges(&scene), Vec3::new(0.0, 0.0, 1e5));
            let marked = lines.iter().filter(|v| v.color == color).count();
            let plain = lines
                .iter()
                .filter(|v| v.color == palette.edge_base)
                .count();
            assert!(marked > 32);
            assert_eq!((marked, marked + plain), (plain, lines.len()));
        }
    }

    /// Aus jeder Richtung ist der Umriss der Kugel ein geschlossener Kreis, auch über die Pole
    /// (Befund des Nachtests: Dort klaffte er bei Vorne und Rechts).
    #[test]
    fn a_sphere_outline_is_closed_from_every_side() {
        let palette = Palette::dark();
        let mesh = tessellate(
            &AnalyticKernel::default().make_sphere(10.0).unwrap(),
            &TessellationOptions::default(),
        )
        .unwrap();
        let scene = build_scene(&[&mesh], &Highlight::default(), &palette);
        let edges = contour_edges(&scene);
        for dir in [
            Vec3::X,
            -Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, -1.2, 0.9),
            Vec3::new(0.3, 0.1, -0.01),
        ] {
            let dir = dir.normalize();
            let lines = silhouette_lines(&scene, &edges, dir * 1e5);
            // Quer zum Blick zerlegt: Jeder Winkelschritt des Kreises ist belegt.
            let (u, v) = dir.any_orthonormal_pair();
            let mut covered = [false; 360];
            for s in lines.as_chunks::<2>().0 {
                let [a, b] = [s[0], s[1]].map(|e| Vec3::from(e.position));
                for k in 0..=40 {
                    let p = a.lerp(b, k as f32 / 40.0);
                    let angle = p.dot(v).atan2(p.dot(u)).to_degrees().rem_euclid(360.0);
                    covered[(angle as usize).min(359)] = true;
                }
            }
            let gaps = covered.iter().filter(|c| !**c).count();
            assert_eq!(gaps, 0, "{dir}: {gaps} Grad ohne Umriss");
        }
    }

    /// Zeitmessung von Hand (Release): Aufbau, Kennzahl und ein Auge bei über einer Million
    /// Dreiecken.
    #[test]
    #[ignore = "Messung"]
    fn timing_of_a_large_scene() {
        let ball = tessellate(
            &AnalyticKernel::default().make_sphere(10.0).unwrap(),
            &TessellationOptions::default(),
        )
        .unwrap();
        let count = 1 + 1_000_000 / (ball.indices.len() / 3);
        let mut scene = build_scene(&vec![&ball; count], &Highlight::default(), &Palette::dark());
        for (i, v) in scene.face_vertices.iter_mut().enumerate() {
            v.position[0] += 30.0 * (i / ball.positions.len()) as f32;
        }
        let t0 = std::time::Instant::now();
        let edges = contour_edges(&scene);
        let t1 = std::time::Instant::now();
        let key = geometry_key(&scene);
        let t2 = std::time::Instant::now();
        let lines = silhouette_lines(&scene, &edges, Vec3::new(0.0, 0.0, 1e5)).len();
        eprintln!(
            "{} Dreiecke: Kanten {:?}, Kennzahl {:?} ({key}), Auge {:?} ({lines})",
            scene.face_indices.len() / 3,
            t1 - t0,
            t2 - t1,
            t2.elapsed()
        );
    }
}
