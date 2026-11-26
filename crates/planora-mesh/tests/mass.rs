//! Masseneigenschaften aus dem Netz: zweite Momente, Fläche, Rahmen, geschlossen.

use planora_math::{DMat3, DVec3};
use planora_mesh::{Mesh, mass_properties};

/// Quader `a × b × c` mit Ecke bei `at`, 12 Dreiecke nach außen.
fn cuboid(at: DVec3, a: f64, b: f64, c: f64) -> Mesh {
    let positions: Vec<DVec3> = (0..8)
        .map(|k| {
            at + DVec3::new(
                if k & 1 == 0 { 0.0 } else { a },
                if k & 2 == 0 { 0.0 } else { b },
                if k & 4 == 0 { 0.0 } else { c },
            )
        })
        .collect();
    let indices = vec![
        0, 2, 3, 0, 3, 1, // z = 0 (nach unten)
        4, 5, 7, 4, 7, 6, // z = c
        0, 1, 5, 0, 5, 4, // y = 0
        2, 6, 7, 2, 7, 3, // y = b
        0, 4, 6, 0, 6, 2, // x = 0
        1, 3, 7, 1, 7, 5, // x = a
    ];
    Mesh {
        positions,
        indices,
        ..Mesh::default()
    }
}

fn close(a: f64, b: f64, scale: f64) {
    assert!(
        (a - b).abs() <= 1e-10 * scale,
        "{a} statt {b} ({:e})",
        (a - b).abs() / scale
    );
}

#[test]
fn mesh_cube_inertia() {
    let at = DVec3::new(1000.0, -2000.0, 3000.0);
    let m = mass_properties(&cuboid(at, 10.0, 20.0, 30.0));
    assert!(m.closed);
    close(m.volume, 6000.0, 6000.0);
    close(m.surface_area, 2200.0, 2200.0);
    let c = at + DVec3::new(5.0, 10.0, 15.0);
    for i in 0..3 {
        close(m.centroid[i], c[i], 30.0);
    }
    let want = DMat3::from_diagonal(DVec3::new(650_000.0, 500_000.0, 250_000.0));
    let scale = 1_400_000.0;
    for col in 0..3 {
        for row in 0..3 {
            close(m.inertia_cm.col(col)[row], want.col(col)[row], scale);
        }
    }
    for i in 0..3 {
        close(m.bbox.0[i], at[i], 30.0);
        close(m.bbox.1[i], (at + DVec3::new(10.0, 20.0, 30.0))[i], 30.0);
    }
}

#[test]
fn open_mesh_not_closed() {
    let mut mesh = cuboid(DVec3::ZERO, 1.0, 1.0, 1.0);
    mesh.indices.truncate(mesh.indices.len() - 3);
    let m = mass_properties(&mesh);
    assert!(!m.closed);
    // Rahmen und Fläche gibt es trotzdem
    close(m.surface_area, 5.5, 6.0);
    close(m.bbox.1.x, 1.0, 1.0);
    assert!(!mass_properties(&Mesh::default()).closed);
}
