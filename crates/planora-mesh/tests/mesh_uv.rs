//! Flächenparameter je Netzpunkt: `Mesh::uvs` läuft parallel zu `positions` und gibt Punkt und
//! Normale der Vernetzung wieder (Grundlage der Zebra-Analyse auf der GPU).

mod nurbs_common;

use nurbs_common::{nurbs_cylinder_solid, nurbs_sphere_solid};
use planora_kernel::{AnalyticKernel, Kernel, Solid, Surface};
use planora_math::{DVec2, DVec3};
use planora_mesh::{TessellationOptions, tessellate};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn bodies() -> Vec<(&'static str, Solid)> {
    vec![
        ("box", k().make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap()),
        ("cylinder", k().make_cylinder(5.0, 12.0).unwrap()),
        ("cone", k().make_cone(5.0, 12.0).unwrap()),
        ("sphere", k().make_sphere(7.0).unwrap()),
        ("nurbs cylinder", nurbs_cylinder_solid(5.0, 12.0)),
        ("nurbs sphere", nurbs_sphere_solid(6.0)),
    ]
}

fn options() -> TessellationOptions {
    TessellationOptions {
        chord_tolerance: 0.01,
    }
}

#[test]
fn uvs_parallel_to_positions_for_all_paths() {
    for (name, solid) in bodies() {
        let mesh = tessellate(&solid, &options()).unwrap();
        assert!(!mesh.positions.is_empty(), "{name}: empty mesh");
        assert_eq!(mesh.uvs.len(), mesh.positions.len(), "{name}");
    }
}

/// Eckpunkte jeder Fläche samt Fläche; Hüllquader-Diagonale der Flächenpunkte.
fn for_each_corner(
    solid: &Solid,
    mesh: &planora_mesh::Mesh,
    mut check: impl FnMut(&planora_kernel::Face, usize, f64),
) {
    for range in &mesh.face_ranges {
        let face = &solid.faces[range.face];
        let first = range.first_index as usize;
        let idx = &mesh.indices[first..first + range.index_count as usize];
        let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        for &i in idx {
            lo = lo.min(mesh.positions[i as usize]);
            hi = hi.max(mesh.positions[i as usize]);
        }
        let diagonal = (hi - lo).length();
        for &i in idx {
            check(face, i as usize, diagonal);
        }
    }
}

#[test]
fn uv_maps_back_to_the_vertex() {
    for (name, solid) in bodies() {
        let mesh = tessellate(&solid, &options()).unwrap();
        for_each_corner(&solid, &mesh, |face, i, diagonal| {
            let uv = mesh.uvs[i];
            let d = face.surface.point(uv.x, uv.y).distance(mesh.positions[i]);
            // Beschnittene Freiformflächen: Randpunkte stammen aus der Kantenauswertung.
            let limit = if matches!(face.surface, Surface::Nurbs(_)) {
                1e-5 * diagonal
            } else {
                1e-7
            };
            assert!(d < limit, "{name}: vertex {i} off by {d} (limit {limit})");
        });
    }
}

#[test]
fn uv_gives_the_mesh_normal() {
    for (name, solid) in bodies() {
        let mesh = tessellate(&solid, &options()).unwrap();
        for_each_corner(&solid, &mesh, |face, i, _| {
            let uv = mesh.uvs[i];
            let sign = if face.same_sense { 1.0 } else { -1.0 };
            assert_eq!(
                face.surface.normal(uv.x, uv.y) * sign,
                mesh.normals[i],
                "{name}: vertex {i}"
            );
        });
    }
}

#[test]
fn planar_uv_is_frame_projection() {
    let solid = k().make_box(DVec3::new(10.0, 20.0, 30.0)).unwrap();
    let mesh = tessellate(&solid, &options()).unwrap();
    let mut checked = 0;
    for_each_corner(&solid, &mesh, |face, i, _| {
        let Surface::Plane { frame } = &face.surface else {
            panic!("box face is not planar");
        };
        let p = mesh.positions[i];
        let want = DVec2::new(
            (p - frame.origin).dot(frame.x),
            (p - frame.origin).dot(frame.y),
        );
        let got = mesh.uvs[i];
        assert!((got - want).length() < 1e-12, "vertex {i}: {got} vs {want}");
        checked += 1;
    });
    assert!(checked >= 36, "all 12 triangles of 6 faces were checked");
}
