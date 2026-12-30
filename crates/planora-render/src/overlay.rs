//! Überlagerung der Kollisionsergebnisse (10d): Die Ergebnisse sind Volumina innerhalb beider
//! Körper, daher werden sie durchscheinend über das Modell gelegt (ohne Tiefentest gegen die
//! Szene), die Kanten in voller Farbe.

use crate::scene::LineVertex;
use planora_kernel::{Edge, Id};
use planora_math::DVec3;
use planora_mesh::Mesh;

/// Überlagerung eines Bildes in Weltkoordinaten; Farben mit Alpha.
#[derive(Clone, Debug, Default)]
pub struct OverlayDraw {
    /// Dreiecksliste (durchscheinend), von hinten nach vorn sortiert.
    pub triangles: Vec<LineVertex>,
    /// Linienliste (Kanten), je Segment zwei Eckpunkte.
    pub lines: Vec<LineVertex>,
}

fn vertex(p: DVec3, color: [f32; 4]) -> LineVertex {
    LineVertex {
        position: [p.x as f32, p.y as f32, p.z as f32],
        color,
    }
}

/// Alle Dreiecke der Netze, je Netz in seiner Farbe, nach Abstand des Schwerpunkts vom Auge
/// absteigend sortiert (hinten zuerst), damit die Alphamischung stimmt.
pub fn overlay_triangles(meshes: &[(&Mesh, [f32; 4])], eye: DVec3) -> Vec<LineVertex> {
    let parts = meshes.iter();
    let parts: Vec<_> = parts
        .map(|(m, color)| (&m.positions[..], &m.indices[..], *color))
        .collect();
    overlay_parts(&parts, eye)
}

/// Wie [`overlay_triangles`] für Teile von Netzen: Punkte, Ecken der Dreiecke und Farbe.
pub fn overlay_parts(parts: &[(&[DVec3], &[u32], [f32; 4])], eye: DVec3) -> Vec<LineVertex> {
    let mut tris: Vec<(f64, [LineVertex; 3])> = Vec::new();
    for (positions, indices, color) in parts {
        for tri in indices.as_chunks::<3>().0 {
            let p = tri.map(|i| positions[i as usize]);
            let centroid = (p[0] + p[1] + p[2]) / 3.0;
            tris.push((
                (centroid - eye).length_squared(),
                [
                    vertex(p[0], *color),
                    vertex(p[1], *color),
                    vertex(p[2], *color),
                ],
            ));
        }
    }
    tris.sort_by(|a, b| b.0.total_cmp(&a.0));
    tris.into_iter().flat_map(|(_, t)| t).collect()
}

/// Kantenlinien des Netzes als Liniensegmente in der gegebenen Farbe.
pub fn overlay_edges(mesh: &Mesh, color: [f32; 4]) -> Vec<LineVertex> {
    overlay_edges_by(mesh, |_| color)
}

/// Wie [`overlay_edges`], die Farbe bestimmt `color` je Kante.
pub fn overlay_edges_by(mesh: &Mesh, color: impl Fn(Id<Edge>) -> [f32; 4]) -> Vec<LineVertex> {
    let mut out = Vec::new();
    for line in &mesh.edge_lines {
        let color = color(line.edge);
        for seg in line.points.windows(2) {
            out.push(vertex(seg[0], color));
            out.push(vertex(seg[1], color));
        }
    }
    out
}
