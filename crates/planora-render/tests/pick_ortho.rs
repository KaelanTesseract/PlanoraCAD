//! TP 8 Etappe 2 Task 8: Kanten- und Eckenwahl bei Parallelprojektion. Dieselben Fälle wie die
//! realistische Kamera in `pick.rs` (gemeinsam in `pick_common`), dazu ein Würfel hinter dem
//! virtuellen Auge: Er ist zu sehen, also wählbar, und verdeckt seine hinteren Kanten.

use glam::{Vec2, Vec3};
use planora_kernel::*;
use planora_mesh::*;
use planora_render::*;

mod pick_common;
use pick_common::*;

/// Würfelgrößen: 2 mm (die Toleranz muss kleiner als der Würfel sein, obwohl der Strahlursprung
/// über 1e4 entfernt liegt) und 100 mm wie in `pick.rs`.
const SIZES: [f64; 2] = [2.0, 100.0];

/// Kamera parallel schräg auf den Würfel; mit `behind_eye` liegt die Würfelmitte bei
/// `target + back()·1.5·distance`, also hinter dem virtuellen Auge (gleiches Bild).
fn ortho_setup(size: f64, factor: f32, behind_eye: bool) -> (Mesh, OrbitCamera, Vec2) {
    let (mesh, mut cam, viewport) = realistic_setup(size, factor, Projection::Orthographic);
    if behind_eye {
        let center = Vec3::splat(size as f32 * 0.5);
        cam.target = center - cam.back() * (1.5 * cam.distance);
        let eye_depth = (center - cam.eye()).dot(cam.view_dir());
        assert!(eye_depth < 0.0, "Würfel hinter dem Auge: {eye_depth}");
    }
    (mesh, cam, viewport)
}

#[test]
fn edge_pick_ortho_hits_visible_edge() {
    for size in SIZES {
        for factor in [1.0_f32, 2.0] {
            for behind_eye in [false, true] {
                let (mesh, cam, viewport) = ortho_setup(size, factor, behind_eye);
                check_visible_edges_pickable(&mesh, &cam, viewport, size);
            }
        }
    }
}

#[test]
fn edge_pick_ortho_rejects_hidden_edge() {
    for size in SIZES {
        for factor in [1.0_f32, 2.0] {
            for behind_eye in [false, true] {
                let (mesh, cam, viewport) = ortho_setup(size, factor, behind_eye);
                check_hidden_edges_rejected(&mesh, &cam, viewport, size);
            }
        }
    }
}

/// Weltpunkt der gewählten Ecke (Anfang oder Ende der Kante).
fn vertex_point(mesh: &Mesh, hit: Option<(usize, Id<Edge>, bool)>) -> Option<Vec3> {
    let (_, edge, end) = hit?;
    let line = mesh.edge_lines.iter().find(|l| l.edge == edge)?;
    let p = if end {
        *line.points.last()?
    } else {
        line.points[0]
    };
    Some(dvec_to_vec3(p))
}

/// Die vordere Ecke (der Kamera am nächsten) wird parallel genauso gewählt wie perspektivisch,
/// auf der Ecke und 3 px daneben; die abgewandte Ecke nie.
#[test]
fn vertex_pick_ortho_same_as_perspective_at_front() {
    for size in SIZES {
        let (mesh, persp, viewport) = realistic_setup(size, 1.0, Projection::Perspective);
        let (_, ortho, _) = ortho_setup(size, 1.0, false);
        let (_, behind, _) = ortho_setup(size, 1.0, true);
        let s = size as f32;
        let corners: Vec<Vec3> = (0..8)
            .map(|i| {
                Vec3::new(
                    if i & 1 == 0 { 0.0 } else { s },
                    if i & 2 == 0 { 0.0 } else { s },
                    if i & 4 == 0 { 0.0 } else { s },
                )
            })
            .collect();
        let nearest = |cam: &OrbitCamera, far: bool| {
            let depth = |p: &&Vec3| (**p - cam.target).dot(cam.view_dir());
            let it = corners.iter();
            if far {
                *it.max_by(|a, b| depth(a).total_cmp(&depth(b))).unwrap()
            } else {
                *it.min_by(|a, b| depth(a).total_cmp(&depth(b))).unwrap()
            }
        };
        let front = nearest(&persp, false);
        assert_eq!(nearest(&ortho, false), front, "gleiche vordere Ecke");
        let back = nearest(&ortho, true);
        let pick = |cam: &OrbitCamera, at: Vec3, offset: Vec2| {
            let cursor = cam.project(at, viewport).unwrap() + offset;
            let od = cursor_hit(&mesh, cam, viewport, cursor).map(|h| h.0);
            vertex_point(
                &mesh,
                pick_vertex(&[(0, &mesh)], cam, viewport, cursor, 6.0, od),
            )
        };
        for offset in [Vec2::ZERO, Vec2::new(3.0, 0.0), Vec2::new(0.0, -3.0)] {
            let want = pick(&persp, front, offset);
            assert_eq!(want, Some(front), "perspektivisch (Größe {size}, {offset})");
            for (name, cam) in [("parallel", &ortho), ("hinter dem Auge", &behind)] {
                assert_eq!(
                    pick(cam, front, offset),
                    want,
                    "{name} (Größe {size}, {offset})"
                );
                // Die abgewandte Ecke liegt im Bild innerhalb des Würfels: verdeckt.
                let got = pick(cam, back, offset);
                assert_ne!(got, Some(back), "{name}: abgewandte Ecke (Größe {size})");
            }
        }
    }
}
