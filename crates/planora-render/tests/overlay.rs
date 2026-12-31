//! Überlagerung der Kollisionsergebnisse (10d): Reihenfolge und Farben.

use planora_math::DVec3;
use planora_mesh::{EdgeLine, Mesh};
use planora_render::{OverlayDraw, overlay_edges, overlay_triangles};

/// Würfel mit Kantenlänge 2 um `center`, zwölf Dreiecke mit eigenen Eckpunkten.
fn cube(center: DVec3) -> Mesh {
    let mut mesh = Mesh::default();
    let corner = |i: usize| {
        center
            + DVec3::new(
                if i & 1 == 0 { -1.0 } else { 1.0 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            )
    };
    let quads = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    for q in quads {
        for tri in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            for c in tri {
                mesh.indices.push(mesh.positions.len() as u32);
                mesh.positions.push(corner(c));
                mesh.normals.push(DVec3::Z);
            }
        }
    }
    mesh
}

/// Netze kommen am Stück, das hintere zuerst; die Dreiecke eines Netzes bleiben in seiner
/// Reihenfolge, unabhängig vom Auge.
#[test]
fn meshes_come_whole_and_back_to_front() {
    let a = cube(DVec3::ZERO);
    let b = cube(DVec3::new(0.0, 0.0, 10.0));
    let (red, blue) = ([1.0, 0.0, 0.0, 0.55], [0.0, 0.0, 1.0, 0.55]);
    let meshes = [(&a, red), (&b, blue)];
    for (z, first) in [(100.0, &meshes[0]), (-100.0, &meshes[1])] {
        let out = overlay_triangles(&meshes, DVec3::new(0.0, 0.0, z));
        assert_eq!(out.len(), 24 * 3);
        let (far, near) = out.split_at(12 * 3);
        assert!(far.iter().all(|v| v.color == first.1));
        assert!(near.iter().all(|v| v.color != first.1));
        let order: Vec<DVec3> = far
            .iter()
            .map(|v| v.position.map(f64::from).into())
            .collect();
        assert_eq!(order, first.0.positions);
    }
}

#[test]
fn colors_are_passed_through() {
    let a = cube(DVec3::ZERO);
    let color = [0.2, 0.4, 0.6, 0.55];
    let out = overlay_triangles(&[(&a, color)], DVec3::new(0.0, 0.0, 50.0));
    assert!(out.iter().all(|v| v.color == color));
}

#[test]
fn edges_have_full_alpha_color_given() {
    let mut mesh = cube(DVec3::ZERO);
    mesh.edge_lines.push(EdgeLine {
        edge: planora_kernel::Id::from_index(0),
        points: vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0)],
        faces: Vec::new(),
    });
    let color = [1.0, 0.5, 0.0, 1.0];
    let out = overlay_edges(&mesh, color);
    // Zwei Segmente, je zwei Eckpunkte.
    assert_eq!(out.len(), 4);
    assert!(out.iter().all(|v| v.color == color));
}

#[test]
fn empty_overlay_is_default() {
    let o = OverlayDraw::default();
    assert!(o.triangles.is_empty() && o.lines.is_empty());
}
