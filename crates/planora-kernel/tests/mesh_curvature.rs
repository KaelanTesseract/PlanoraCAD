//! TP 10 Paket 3, Task 10 (P3-14): diskrete Krümmung je Netzecke für Netzkörper
//! (`planora_kernel::mesh_curvature::vertex_curvatures`).

use planora_kernel::mesh_curvature::vertex_curvatures;
use planora_math::DVec3;
use std::collections::HashMap;

/// Ikosaeder mit Radius `r`, `levels`-mal unterteilt (Kantenmitten auf die Kugel geschoben),
/// Dreiecke nach außen gewendet.
fn icosphere(r: f64, levels: usize) -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut positions: Vec<DVec3> = [
        (-1.0, t, 0.0),
        (1.0, t, 0.0),
        (-1.0, -t, 0.0),
        (1.0, -t, 0.0),
        (0.0, -1.0, t),
        (0.0, 1.0, t),
        (0.0, -1.0, -t),
        (0.0, 1.0, -t),
        (t, 0.0, -1.0),
        (t, 0.0, 1.0),
        (-t, 0.0, -1.0),
        (-t, 0.0, 1.0),
    ]
    .iter()
    .map(|&(x, y, z)| DVec3::new(x, y, z).normalize() * r)
    .collect();
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..levels {
        let mut mids: HashMap<(u32, u32), u32> = HashMap::new();
        let mut mid = |a: u32, b: u32, positions: &mut Vec<DVec3>| {
            let key = (a.min(b), a.max(b));
            *mids.entry(key).or_insert_with(|| {
                let p = (positions[a as usize] + positions[b as usize]).normalize() * r;
                positions.push(p);
                (positions.len() - 1) as u32
            })
        };
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for &[a, b, c] in &triangles {
            let ab = mid(a, b, &mut positions);
            let bc = mid(b, c, &mut positions);
            let ca = mid(c, a, &mut positions);
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        triangles = next;
    }
    // Nach außen gewendet (die Tabelle oben ist es schon; hier festgehalten).
    let (a, b, c) = (
        positions[triangles[0][0] as usize],
        positions[triangles[0][1] as usize],
        positions[triangles[0][2] as usize],
    );
    assert!((b - a).cross(c - a).dot(a) > 0.0, "outward winding");
    (positions, triangles)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Ebenes Gitter `n × n` Zellen der Weite 1 in z = 0 (Normale +z).
fn flat_grid(n: u32) -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let mut positions = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            positions.push(DVec3::new(f64::from(i), f64::from(j), 0.0));
        }
    }
    let at = |i: u32, j: u32| j * (n + 1) + i;
    let mut triangles = Vec::new();
    for j in 0..n {
        for i in 0..n {
            triangles.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            triangles.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    (positions, triangles)
}

#[test]
fn sphere_mesh_vertex_curvature_is_inverse_radius() {
    let (positions, triangles) = icosphere(5.0, 4);
    let c = vertex_curvatures(&positions, &triangles);
    assert_eq!(c.len(), positions.len());
    assert!(
        c.iter().all(|c| c.is_finite()),
        "closed mesh has no boundary"
    );
    for (name, values) in [
        ("k1", c.iter().map(|c| c.k1).collect::<Vec<_>>()),
        ("k2", c.iter().map(|c| c.k2).collect::<Vec<_>>()),
    ] {
        let m = median(values);
        assert!((m - 0.2).abs() <= 0.02 * 0.2, "median {name} = {m}");
    }
    // Konvex nach außen positiv, `k1 ≥ k2`, Gauß und Mittel passen dazu.
    for c in &c {
        assert!(c.k1 >= c.k2);
        assert!((c.gauss - c.k1 * c.k2).abs() <= 1e-12);
        assert!((c.mean - 0.5 * (c.k1 + c.k2)).abs() <= 1e-12);
    }
}

#[test]
fn flat_grid_has_zero_curvature() {
    let (positions, triangles) = flat_grid(6);
    let c = vertex_curvatures(&positions, &triangles);
    assert_eq!(c.len(), positions.len());
    let inner: Vec<_> = (1..6u32)
        .flat_map(|j| (1..6u32).map(move |i| (j * 7 + i) as usize))
        .collect();
    assert_eq!(inner.len(), 25);
    for &i in &inner {
        assert!(c[i].is_finite(), "inner vertex {i}");
        assert!(c[i].k1.abs() < 1e-12, "k1 at {i}: {}", c[i].k1);
        assert!(c[i].k2.abs() < 1e-12, "k2 at {i}: {}", c[i].k2);
    }
}

#[test]
fn boundary_vertices_are_nan() {
    let (positions, triangles) = flat_grid(6);
    let c = vertex_curvatures(&positions, &triangles);
    for j in 0..=6u32 {
        for i in 0..=6u32 {
            let k = &c[(j * 7 + i) as usize];
            let boundary = i == 0 || j == 0 || i == 6 || j == 6;
            assert_eq!(!k.is_finite(), boundary, "vertex ({i}, {j})");
            if boundary {
                assert!(k.k1.is_nan() && k.k2.is_nan());
            }
        }
    }
    // Ecke ohne Dreieck: auch kein Wert.
    let mut positions = positions;
    positions.push(DVec3::new(9.0, 9.0, 9.0));
    let c = vertex_curvatures(&positions, &triangles);
    assert!(c.last().unwrap().k1.is_nan());
}

#[test]
fn coincident_corners_share_their_curvature() {
    // Netze aus Importen haben je Dreieck eigene Ecken (z. B. an Normalen-Kanten): Ecken an
    // derselben Lage zählen als eine, sonst wäre jede Ecke ein Rand.
    let (positions, triangles) = icosphere(5.0, 2);
    let mut split = Vec::new();
    let mut tris = Vec::new();
    for t in &triangles {
        let base = split.len() as u32;
        split.extend(t.iter().map(|&i| positions[i as usize]));
        tris.push([base, base + 1, base + 2]);
    }
    let welded = vertex_curvatures(&positions, &triangles);
    let c = vertex_curvatures(&split, &tris);
    for (t, corners) in triangles.iter().zip(&tris) {
        for (&a, &b) in t.iter().zip(corners) {
            assert_eq!(c[b as usize].k1, welded[a as usize].k1);
            assert_eq!(c[b as usize].k2, welded[a as usize].k2);
        }
    }
}
