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
    /// Dreiecksliste (durchscheinend), gezeichnet in dieser Reihenfolge ([`overlay_triangles`]).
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

/// Alle Dreiecke der Netze, je Netz in seiner Farbe: die Netze am Stück, das hintere (Mitte
/// seines Quaders) zuerst, bei gleichem Abstand in der gegebenen Reihenfolge.
///
/// Dreiecke werden absichtlich nicht einzeln sortiert. Lagen gleicher Farbe und Deckkraft ergeben
/// in jeder Reihenfolge dieselbe Mischfarbe; nur zwischen Farben zählt sie. Nach Dreiecken
/// sortiert wechselte sie mitten auf einer Fläche, je nach deren Aufteilung (Streifen, Keile).
/// So hängt die Farbe eines Bildpunkts nur davon ab, wie viele Flächen jedes Netzes dort liegen.
pub fn overlay_triangles(meshes: &[(&Mesh, [f32; 4])], eye: DVec3) -> Vec<LineVertex> {
    let mut order: Vec<_> = meshes
        .iter()
        .map(|(m, color)| ((center(m) - eye).length_squared(), *m, *color))
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let corners = order.into_iter().flat_map(|(_, m, color)| {
        let points = m.indices.iter().map(|i| m.positions[*i as usize]);
        points.map(move |p| vertex(p, color))
    });
    corners.collect()
}

/// Mitte des Quaders um das Netz.
fn center(mesh: &Mesh) -> DVec3 {
    let mut points = mesh.positions.iter();
    let Some(&first) = points.next() else {
        return DVec3::ZERO;
    };
    let (low, high) = points.fold((first, first), |(l, h), p| (l.min(*p), h.max(*p)));
    (low + high) / 2.0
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
