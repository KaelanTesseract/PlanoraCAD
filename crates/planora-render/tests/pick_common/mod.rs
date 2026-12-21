//! Gemeinsame Fälle der Kantenwahl mit realistischer Kamera: `pick.rs` prüft sie perspektivisch,
//! `pick_ortho.rs` parallel (TP 8 Etappe 2 Task 8). Dieselben Fälle, nicht kopiert.

#![allow(dead_code)]

use glam::{Vec2, Vec3};
use planora_kernel::*;
use planora_math::DVec3;
use planora_mesh::*;
use planora_render::*;

/// Würfel mit Kante `size` von (0, 0, 0) bis (`size`, `size`, `size`).
pub fn cube_mesh(size: f64) -> Mesh {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::splat(size))
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

/// Realistische Kamera: Standard-Blickwinkel (45 Grad), Würfel mit Kante `size` eingepasst,
/// Abstand mal `distance_factor`, 1280x800, Projektion `projection`.
pub fn realistic_setup(
    size: f64,
    distance_factor: f32,
    projection: Projection,
) -> (Mesh, OrbitCamera, Vec2) {
    let mesh = cube_mesh(size);
    let viewport = Vec2::new(1280.0, 800.0);
    let mut cam = OrbitCamera::default();
    cam.projection = projection;
    cam.frame_bounds(Vec3::ZERO, Vec3::splat(size as f32));
    cam.distance *= distance_factor;
    cam.set_viewport(viewport.x, viewport.y);
    (mesh, cam, viewport)
}

pub fn dvec_to_vec3(p: DVec3) -> Vec3 {
    Vec3::new(p.x as f32, p.y as f32, p.z as f32)
}

/// Mausstrahl durch den Cursor.
pub fn cursor_ray(cam: &OrbitCamera, viewport: Vec2, cursor: Vec2) -> (Vec3, Vec3) {
    let ndc = Vec2::new(
        2.0 * cursor.x / viewport.x - 1.0,
        1.0 - 2.0 * cursor.y / viewport.y,
    );
    cam.ray(ndc)
}

/// Strahl durch den Cursor und Abstand der vordersten getroffenen Fläche.
pub fn cursor_hit(
    mesh: &Mesh,
    cam: &OrbitCamera,
    viewport: Vec2,
    cursor: Vec2,
) -> Option<(f32, Vec3)> {
    let (origin, dir) = cursor_ray(cam, viewport, cursor);
    pick_face(mesh, origin, dir).map(|h| (h.distance, origin + dir * h.distance))
}

/// Alle Probepunkte: (Kante, Weltpunkt, Cursor).
pub fn edge_samples(
    mesh: &Mesh,
    cam: &OrbitCamera,
    viewport: Vec2,
    offset_px: f32,
) -> Vec<(Id<Edge>, Vec3, Vec2)> {
    let mut out = Vec::new();
    for line in &mesh.edge_lines {
        let a = dvec_to_vec3(line.points[0]);
        let b = dvec_to_vec3(*line.points.last().unwrap());
        for t in [0.1_f32, 0.25, 0.5, 0.75, 0.9] {
            let p = a + (b - a) * t;
            let pa = cam.project(a, viewport).unwrap();
            let pb = cam.project(b, viewport).unwrap();
            let dir2 = (pb - pa).normalize_or_zero();
            let normal = Vec2::new(-dir2.y, dir2.x);
            for sign in [1.0_f32, -1.0] {
                let cursor = cam.project(p, viewport).unwrap() + normal * offset_px * sign;
                out.push((line.edge, p, cursor));
                if offset_px == 0.0 {
                    break;
                }
            }
        }
    }
    out
}

/// Jede sichtbare Kantenprobe (der Strahl trifft die Fläche praktisch am Kantenpunkt) ist
/// wählbar, direkt auf der Kante und 3 px daneben. Maße relativ zur Würfelkante `size`
/// (bei 100 mm wie früher in Millimetern).
pub fn check_visible_edges_pickable(mesh: &Mesh, cam: &OrbitCamera, viewport: Vec2, size: f64) {
    let scale = size as f32 / 100.0;
    for offset in [0.0_f32, 3.0] {
        let mut checked = 0;
        for (edge, p, cursor) in edge_samples(mesh, cam, viewport, offset) {
            let Some((od, hit)) = cursor_hit(mesh, cam, viewport, cursor) else {
                continue;
            };
            // Sichtbar: der Strahl trifft die Fläche praktisch an diesem Kantenpunkt.
            let tolerance = (0.05 + offset * 2.0) * scale;
            if (hit - p).length() > tolerance {
                continue;
            }
            checked += 1;
            let result = pick_edge(mesh, cam, viewport, cursor, 6.0, Some(od));
            let h = result.unwrap_or_else(|| {
                panic!("Kante {edge:?} bei {p:?} (Größe {size}, Versatz {offset}) verworfen")
            });
            assert!(h.pixel_distance <= 6.0);
        }
        assert!(checked >= 20, "zu wenige sichtbare Proben: {checked}");
    }
}

/// Die drei Kanten der abgewandten Ecke sind an keinem Probepunkt sichtbar und werden nie
/// gewählt (eine sichtbare Kante im Pixelradius darf treffen). Maße relativ zu `size`.
pub fn check_hidden_edges_rejected(mesh: &Mesh, cam: &OrbitCamera, viewport: Vec2, size: f64) {
    let scale = size as f32 / 100.0;
    let samples = edge_samples(mesh, cam, viewport, 0.0);
    // Verdeckt: an jedem Probepunkt liegt eine Fläche deutlich (> 5 % der Kante) vor der Kante.
    let is_visible = |edge: Id<Edge>| {
        samples
            .iter()
            .filter(|s| s.0 == edge)
            .any(|(_, p, cursor)| {
                let (origin, dir) = cursor_ray(cam, viewport, *cursor);
                let along = (*p - origin).dot(dir);
                cursor_hit(mesh, cam, viewport, *cursor)
                    .is_none_or(|(od, _)| od > along - 5.0 * scale)
            })
    };
    let hidden: Vec<_> = mesh
        .edge_lines
        .iter()
        .map(|l| l.edge)
        .filter(|e| !is_visible(*e))
        .collect();
    assert_eq!(hidden.len(), 3, "Größe {size}: {hidden:?}");
    let mut rejected = 0;
    for (edge, _, cursor) in samples.iter().filter(|s| hidden.contains(&s.0)) {
        let (od, _) = cursor_hit(mesh, cam, viewport, *cursor).expect("Würfel verdeckt");
        match pick_edge(mesh, cam, viewport, *cursor, 6.0, Some(od)) {
            None => rejected += 1,
            // Liegt zufällig eine sichtbare Kante im Pixelradius, darf sie getroffen werden.
            Some(h) => assert!(
                !hidden.contains(&h.edge),
                "verdeckte Kante {edge:?} getroffen (Größe {size})"
            ),
        }
    }
    assert!(rejected > 0, "Größe {size}");
}
