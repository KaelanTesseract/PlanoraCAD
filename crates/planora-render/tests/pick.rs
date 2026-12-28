use glam::{Vec2, Vec3};
use planora_kernel::*;
use planora_math::DVec3;
use planora_mesh::*;
use planora_render::*;

mod pick_common;
use pick_common::*;

fn box_mesh() -> (Solid, Mesh) {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 2.0, 2.0))
        .unwrap();
    let mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
    (solid, mesh)
}

#[test]
fn ray_from_above_hits_the_top_face() {
    let (solid, mesh) = box_mesh();
    let hit = pick_face(&mesh, Vec3::new(1.0, 1.0, 10.0), Vec3::new(0.0, 0.0, -1.0)).unwrap();
    assert!((hit.distance - 8.0).abs() < 1e-4);
    let Surface::Plane { frame } = &solid.faces[hit.face].surface else {
        panic!("Quader hat nur ebene Flächen")
    };
    assert!((frame.origin.z - 2.0).abs() < 1e-9);
}

#[test]
fn ray_that_misses_returns_none() {
    let (_, mesh) = box_mesh();
    assert!(
        pick_face(
            &mesh,
            Vec3::new(50.0, 50.0, 10.0),
            Vec3::new(0.0, 0.0, -1.0)
        )
        .is_none()
    );
}

#[test]
fn empty_mesh_never_picks() {
    let mesh = Mesh::default();
    assert!(pick_face(&mesh, Vec3::ZERO, Vec3::Z).is_none());
    let cam = OrbitCamera::default();
    assert!(
        pick_edge(
            &mesh,
            &cam,
            Vec2::new(800.0, 600.0),
            Vec2::new(400.0, 300.0),
            6.0,
            None
        )
        .is_none()
    );
}

#[test]
fn cursor_near_an_edge_picks_that_edge() {
    let (_, mesh) = box_mesh();
    let mut cam = OrbitCamera::default();
    cam.frame_bounds(Vec3::ZERO, Vec3::splat(2.0));
    let viewport = Vec2::new(800.0, 600.0);
    cam.set_viewport(viewport.x, viewport.y);
    let line = &mesh.edge_lines[0];
    let a = line.points[0];
    let b = *line.points.last().unwrap();
    let mid = Vec3::new(
        ((a.x + b.x) / 2.0) as f32,
        ((a.y + b.y) / 2.0) as f32,
        ((a.z + b.z) / 2.0) as f32,
    );
    let cursor = cam.project(mid, viewport).unwrap() + Vec2::new(2.0, 1.0);
    let hit = pick_edge(&mesh, &cam, viewport, cursor, 6.0, None).unwrap();
    assert!(hit.pixel_distance <= 3.0);
}

#[test]
fn cursor_far_from_all_edges_picks_nothing() {
    let (_, mesh) = box_mesh();
    let mut cam = OrbitCamera::default();
    cam.frame_bounds(Vec3::ZERO, Vec3::splat(2.0));
    let viewport = Vec2::new(800.0, 600.0);
    cam.set_viewport(viewport.x, viewport.y);
    assert!(pick_edge(&mesh, &cam, viewport, Vec2::new(2.0, 2.0), 6.0, None).is_none());
}

#[test]
fn occluded_edges_are_ignored() {
    let (_, mesh) = box_mesh();
    let mut cam = OrbitCamera::default();
    cam.frame_bounds(Vec3::ZERO, Vec3::splat(2.0));
    let viewport = Vec2::new(800.0, 600.0);
    cam.set_viewport(viewport.x, viewport.y);
    let line = &mesh.edge_lines[0];
    let a = line.points[0];
    let mid = Vec3::new(a.x as f32, a.y as f32, a.z as f32);
    let cursor = cam.project(mid, viewport).unwrap();
    // Eine Fläche ganz nah an der Kamera verdeckt alles dahinter.
    assert!(pick_edge(&mesh, &cam, viewport, cursor, 6.0, Some(0.1)).is_none());
}

fn edge_midpoint(mesh: &Mesh, want: Vec3) -> (Vec3, Id<Edge>) {
    mesh.edge_lines
        .iter()
        .map(|l| {
            let a = l.points[0];
            let b = *l.points.last().unwrap();
            let m = Vec3::new(
                ((a.x + b.x) / 2.0) as f32,
                ((a.y + b.y) / 2.0) as f32,
                ((a.z + b.z) / 2.0) as f32,
            );
            (m, l.edge)
        })
        .min_by(|x, y| (x.0 - want).length().total_cmp(&(y.0 - want).length()))
        .unwrap()
}

/// Rückt die Kamera weit weg und verengt den Blickwinkel so, dass das Bild gleich groß bleibt
/// (Teleobjektiv). So bleiben die Kanten im Bild auseinander, auch bei großem Abstand.
fn far_away(cam: &mut OrbitCamera, distance: f32) {
    let half_height = cam.distance * (cam.fov_y * 0.5).tan();
    cam.distance = distance;
    cam.fov_y = 2.0 * (half_height / distance).atan();
}

fn occluder_at(mesh: &Mesh, cam: &OrbitCamera, viewport: Vec2, cursor: Vec2) -> Option<f32> {
    let ndc = Vec2::new(
        2.0 * cursor.x / viewport.x - 1.0,
        1.0 - 2.0 * cursor.y / viewport.y,
    );
    let (origin, dir) = cam.ray(ndc);
    pick_face(mesh, origin, dir).map(|h| h.distance)
}

#[test]
fn visible_edge_stays_pickable_at_large_camera_distances() {
    let (_, mesh) = box_mesh();
    let viewport = Vec2::new(800.0, 600.0);
    // Standardansicht: Kamera bei +x, -y, +z; die Kante (2, 0, 1) liegt vorn.
    let (mid, edge) = edge_midpoint(&mesh, Vec3::new(2.0, 0.0, 1.0));
    for distance in [50.0, 5000.0, 20000.0] {
        let mut cam = OrbitCamera::default();
        cam.frame_bounds(Vec3::ZERO, Vec3::splat(2.0));
        far_away(&mut cam, distance);
        cam.set_viewport(viewport.x, viewport.y);
        let cursor = cam.project(mid, viewport).unwrap();
        let occluder = occluder_at(&mesh, &cam, viewport, cursor).expect("Fläche getroffen");
        let hit = pick_edge(&mesh, &cam, viewport, cursor, 6.0, Some(occluder));
        assert_eq!(hit.map(|h| h.edge), Some(edge), "Abstand {distance}");
    }
}

#[test]
fn visible_edges_are_pickable_with_a_realistic_camera() {
    for factor in [1.0_f32, 2.0] {
        let (mesh, cam, viewport) = realistic_setup(100.0, factor, Projection::Perspective);
        check_visible_edges_pickable(&mesh, &cam, viewport, 100.0);
    }
}

#[test]
fn hidden_edges_are_not_picked_with_a_realistic_camera() {
    for factor in [1.0_f32, 2.0] {
        let (mesh, cam, viewport) = realistic_setup(100.0, factor, Projection::Perspective);
        check_hidden_edges_rejected(&mesh, &cam, viewport, 100.0);
    }
}

// --- Suchbaum der Auswahl (TP 10 Rest, Task 5) ---

/// Kleiner fester Zufallsgenerator (LCG), damit die Strahlen bei jedem Lauf gleich sind.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// Gitternetz über `[-1, 1]²` mit Höhe `height(x, y)`, in Flächenbereichen zu je 16 Zeilen.
fn grid_mesh(n: usize, height: impl Fn(f64, f64) -> f64) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (
                -1.0 + 2.0 * i as f64 / n as f64,
                -1.0 + 2.0 * j as f64 / n as f64,
            );
            mesh.positions.push(DVec3::new(x, y, height(x, y)));
        }
    }
    let w = (n + 1) as u32;
    for band in (0..n).step_by(16) {
        let first = mesh.indices.len() as u32;
        for j in band..(band + 16).min(n) {
            for i in 0..n {
                let a = j as u32 * w + i as u32;
                mesh.indices
                    .extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
            }
        }
        mesh.face_ranges.push(FaceRange {
            face: Id::from_index(band / 16),
            first_index: first,
            index_count: mesh.indices.len() as u32 - first,
        });
    }
    mesh
}

/// UV-Kugel mit mehr als 20 000 Dreiecken.
fn sphere_mesh() -> Mesh {
    let (rings, segs) = (100usize, 120usize);
    let mut mesh = Mesh::default();
    for r in 0..=rings {
        let th = std::f64::consts::PI * r as f64 / rings as f64;
        for s in 0..=segs {
            let ph = std::f64::consts::TAU * s as f64 / segs as f64;
            mesh.positions.push(DVec3::new(
                th.sin() * ph.cos(),
                th.sin() * ph.sin(),
                th.cos(),
            ));
        }
    }
    let w = (segs + 1) as u32;
    for band in (0..rings).step_by(10) {
        let first = mesh.indices.len() as u32;
        for r in band..(band + 10).min(rings) {
            for s in 0..segs {
                let a = r as u32 * w + s as u32;
                mesh.indices
                    .extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
            }
        }
        mesh.face_ranges.push(FaceRange {
            face: Id::from_index(band / 10),
            first_index: first,
            index_count: mesh.indices.len() as u32 - first,
        });
    }
    assert!(mesh.indices.len() / 3 >= 20_000);
    mesh
}

fn same_hit(a: Option<FaceHit>, b: Option<FaceHit>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.face == b.face && a.distance.to_bits() == b.distance.to_bits(),
        _ => false,
    }
}

#[test]
fn bvh_matches_brute_force_on_random_rays() {
    let plate = grid_mesh(60, |x, y| 0.3 * (4.0 * x).sin() * (3.0 * y).cos());
    let meshes = [
        ("Quader", box_mesh().1),
        ("Platte", plate),
        ("Kugel", sphere_mesh()),
    ];
    for (name, mesh) in &meshes {
        let index = PickBvh::build(mesh);
        assert!(!index.is_empty(), "{name}");
        let mut rng = Rng(0x5eed_0001);
        let mut hits = 0;
        for k in 0..2200 {
            let origin = Vec3::new(
                rng.range(-3.0, 3.0),
                rng.range(-3.0, 3.0),
                rng.range(-3.0, 3.0),
            );
            let target = Vec3::new(
                rng.range(-1.2, 2.2),
                rng.range(-1.2, 2.2),
                rng.range(-1.2, 2.2),
            );
            let dir = (target - origin).normalize_or_zero();
            let brute = pick_face(mesh, origin, dir);
            let fast = pick_face_indexed(mesh, &index, origin, dir);
            assert!(
                same_hit(brute, fast),
                "{name}, Strahl {k}: {brute:?} gegen {fast:?}"
            );
            if k < 2000 {
                hits += usize::from(brute.is_some());
            } else {
                // Mit Slice-Versatz, wie in `AppState::nearest_face_along`.
                let skip = rng.range(0.0, 4.0);
                let start = origin + dir * skip;
                assert!(
                    same_hit(
                        pick_face(mesh, start, dir),
                        pick_face_indexed(mesh, &index, start, dir)
                    ),
                    "{name}, Versatz {k}"
                );
            }
        }
        assert!(
            hits > 100,
            "{name}: zu wenige Treffer ({hits}) für den Test"
        );
    }
}

#[test]
fn bvh_handles_empty_and_degenerate() {
    let empty = Mesh::default();
    let index = PickBvh::build(&empty);
    assert!(index.is_empty());
    assert!(pick_face_indexed(&empty, &index, Vec3::ZERO, Vec3::Z).is_none());

    // Dreiecke ohne Fläche, mit nicht endlicher Ecke, mit fehlender Ecke, ein Bereich über das
    // Ende der Indizes hinaus; dazu zwei gleiche Dreiecke in zwei Flächen (Gleichstand).
    let mut mesh = Mesh::default();
    mesh.positions.extend([
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(1.0, 0.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
        DVec3::new(0.5, 0.5, 0.5),
        DVec3::new(0.5, 0.5, 0.5),
        DVec3::new(0.5, 0.5, 0.5),
        DVec3::new(f64::NAN, 0.0, 0.0),
        DVec3::new(f64::INFINITY, 0.0, 0.0),
    ]);
    let tris: [[u32; 3]; 5] = [[3, 4, 5], [0, 1, 2], [0, 1, 6], [0, 7, 2], [0, 1, 99]];
    for (i, t) in tris.iter().enumerate() {
        mesh.indices.extend_from_slice(t);
        mesh.face_ranges.push(FaceRange {
            face: Id::from_index(i),
            first_index: 3 * i as u32,
            index_count: 3,
        });
    }
    // Das gleiche Dreieck noch einmal, als spätere Fläche.
    mesh.indices.extend_from_slice(&[0, 1, 2]);
    mesh.face_ranges.push(FaceRange {
        face: Id::from_index(5),
        first_index: 15,
        index_count: 3,
    });
    mesh.face_ranges.push(FaceRange {
        face: Id::from_index(6),
        first_index: 1000,
        index_count: 30,
    });
    let index = PickBvh::build(&mesh);
    let mut rng = Rng(7);
    for _ in 0..300 {
        let origin = Vec3::new(rng.range(-0.2, 1.0), rng.range(-0.2, 1.0), 3.0);
        for dir in [
            Vec3::NEG_Z,
            Vec3::new(0.01, 0.02, -1.0),
            Vec3::ZERO,
            Vec3::NAN,
        ] {
            assert!(same_hit(
                pick_face(&mesh, origin, dir),
                pick_face_indexed(&mesh, &index, origin, dir)
            ));
        }
    }
    // Gleichstand: das Dreieck, das in `pick_face` zuerst kommt (Fläche 1), nicht Fläche 5.
    let hit = pick_face_indexed(&mesh, &index, Vec3::new(0.2, 0.2, 3.0), Vec3::NEG_Z).unwrap();
    assert_eq!(hit.face, Id::from_index(1));
}

#[test]
fn bvh_with_zero_area_triangles_matches_brute_force() {
    // Ein Gitter mit lauter entarteten Dreiecken (gleiche Ecken auf einer Linie).
    let mut mesh = Mesh::default();
    for i in 0..400 {
        let x = i as f64 * 0.01;
        mesh.positions.push(DVec3::new(x, 0.0, 0.0));
        mesh.positions.push(DVec3::new(x + 0.005, 0.0, 0.0));
        mesh.positions.push(DVec3::new(x + 0.01, 0.0, 0.0));
        mesh.indices
            .extend_from_slice(&[3 * i as u32, 3 * i as u32 + 1, 3 * i as u32 + 2]);
    }
    mesh.face_ranges.push(FaceRange {
        face: Id::from_index(0),
        first_index: 0,
        index_count: mesh.indices.len() as u32,
    });
    let index = PickBvh::build(&mesh);
    let mut rng = Rng(11);
    for _ in 0..500 {
        let o = Vec3::new(
            rng.range(0.0, 4.0),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        );
        let d = Vec3::new(
            rng.range(-0.2, 0.2),
            rng.range(-1.0, 1.0),
            rng.range(-1.0, 1.0),
        )
        .normalize_or_zero();
        assert!(same_hit(
            pick_face(&mesh, o, d),
            pick_face_indexed(&mesh, &index, o, d)
        ));
    }
}

#[test]
fn edge_boxes_match_unfiltered() {
    let kernel = AnalyticKernel::default();
    let solids = [
        kernel.make_box(DVec3::new(2.0, 2.0, 2.0)).unwrap(),
        kernel.make_cylinder(1.0, 2.0).unwrap(),
        kernel.make_sphere(1.0).unwrap(),
    ];
    let viewport = Vec2::new(1920.0, 1080.0);
    let cuts_list = [
        Cuts::default(),
        Cuts {
            slice: Some(slice_plane(
                DVec3::new(0.0, 0.0, 0.5),
                DVec3::Z,
                DVec3::new(5.0, 5.0, 5.0),
            )),
            section: None,
        },
    ];
    for solid in &solids {
        let mesh = tessellate(solid, &TessellationOptions::default()).unwrap();
        let boxes = EdgeBoxes::build(&mesh);
        for (yaw, dist) in [(0.0f32, 1.0f32), (1.1, 0.3), (2.5, 0.05)] {
            let mut cam = OrbitCamera::default();
            cam.frame_bounds(Vec3::splat(-1.0), Vec3::splat(2.0));
            cam.orbit(yaw * 40.0, 0.0);
            cam.zoom(dist - 1.0);
            cam.set_viewport(viewport.x, viewport.y);
            let mut rng = Rng(99);
            for k in 0..500 {
                let cursor = Vec2::new(rng.range(-50.0, 1970.0), rng.range(-50.0, 1130.0));
                let max_px = if k % 2 == 0 { 6.0 } else { 14.0 };
                let occluder = [None, Some(rng.range(0.5, 12.0))][k % 2];
                let cuts = cuts_list[k % 2];
                assert_eq!(
                    pick_edge_sliced(&mesh, &cam, viewport, cursor, max_px, occluder, cuts),
                    pick_edge_boxed(
                        &mesh, &boxes, &cam, viewport, cursor, max_px, occluder, cuts
                    ),
                    "Kante {k}"
                );
                assert_eq!(
                    pick_vertex_sliced(
                        &[(3, &mesh)],
                        &cam,
                        viewport,
                        cursor,
                        max_px,
                        occluder,
                        cuts
                    ),
                    pick_vertex_boxed(
                        &[(3, &mesh, &boxes)],
                        &cam,
                        viewport,
                        cursor,
                        max_px,
                        occluder,
                        cuts
                    ),
                    "Ecke {k}"
                );
            }
        }
    }
}

/// Strahlen genau auf die gemeinsamen Kanten zweier Dreiecke, die beide der Kamera zugewandt sind
/// (Umrisskanten zählen nicht: Dort darf der gerundete Strahl vorbeigehen). Der Treffer muss dort
/// liegen, nie auf der Fläche dahinter. Liefert die Zahl der Strahlen und der Fehlgriffe.
fn seam_misses(mesh: &Mesh, eye: Vec3) -> (usize, usize) {
    let index = PickBvh::build(mesh);
    let mid = mesh.positions.iter().sum::<DVec3>() / mesh.positions.len() as f64;
    // Kanten nach Lage (auch über Flächengrenzen, wo jede Fläche eigene Ecken hat).
    let key = |p: DVec3| (p * 1e6).round().as_i64vec3().to_array();
    let mut seams = std::collections::HashMap::new();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let p = tri.map(|i| mesh.positions[i as usize]);
        // Die Netze hier sind konvex: Außen ist die Seite, die von der Mitte wegzeigt.
        let mut n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if n.dot(p[0] - mid) < 0.0 {
            n = -n;
        }
        if n.dot((p[0] - eye.as_dvec3()).normalize()) > -0.05 {
            continue;
        }
        for (a, b) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            let k = (key(a).min(key(b)), key(a).max(key(b)));
            seams.entry(k).or_insert((a, b, 0)).2 += 1;
        }
    }
    let (mut rays, mut misses) = (0, 0);
    for (a, b, _) in seams.into_values().filter(|s| s.2 == 2) {
        for s in [0.13, 0.37, 0.5, 0.71, 0.93] {
            let to = dvec_to_vec3(a + (b - a) * s) - eye;
            rays += 1;
            let hit = pick_face_indexed(mesh, &index, eye, to.normalize());
            if !hit.is_some_and(|h| (h.distance - to.length()).abs() < 1e-3 * to.length()) {
                misses += 1;
            }
        }
    }
    (rays, misses)
}

/// M-A1: Ein Klick genau auf die gemeinsame Kante zweier Dreiecke trifft die vordere Fläche.
#[test]
fn click_on_a_triangle_seam_hits_the_front_face() {
    let kernel = AnalyticKernel::default();
    let cylinder = kernel.make_cylinder(17.3, 41.7).unwrap();
    let quader = kernel.make_box(DVec3::new(31.3, 17.9, 23.1)).unwrap();
    let mut meshes = vec![("Kugel", sphere_mesh())];
    for (name, solid) in [("Zylinder", cylinder), ("Quader", quader)] {
        meshes.push((
            name,
            tessellate(&solid, &TessellationOptions::default()).unwrap(),
        ));
    }
    for (name, mesh) in &mut meshes {
        // Außermittig, damit die Zahlen krumm sind.
        for p in &mut mesh.positions {
            *p += DVec3::new(3.7, -11.3, 5.9);
        }
        let mut total = 0;
        for eye in [
            Vec3::new(91.7, -73.1, 88.3),
            Vec3::new(-61.9, -97.3, 57.7),
            Vec3::new(-713.3, 641.7, 903.1),
        ] {
            let (rays, misses) = seam_misses(mesh, eye);
            assert_eq!(misses, 0, "{name} von {eye}: {misses} von {rays}");
            total += rays;
        }
        assert!(total > 30, "{name}: {total}");
    }
}

/// Gegenprobe zu M-A1: Knapp neben dem Körper trifft nichts, knapp darauf schon.
#[test]
fn click_just_beside_the_body_misses() {
    let (_, mesh) = box_mesh();
    let down = Vec3::NEG_Z;
    for s in [0.1f32, 0.77, 1.0, 1.9] {
        for (beside, on) in [
            (
                Vec3::new(2.0 + 1e-6, s, 10.0),
                Vec3::new(2.0 - 1e-6, s, 10.0),
            ),
            (Vec3::new(-1e-6, s, 10.0), Vec3::new(1e-6, s, 10.0)),
            (
                Vec3::new(s, 2.0 + 1e-6, 10.0),
                Vec3::new(s, 2.0 - 1e-6, 10.0),
            ),
            (Vec3::new(s, -1e-6, 10.0), Vec3::new(s, 1e-6, 10.0)),
        ] {
            assert_eq!(pick_face(&mesh, beside, down), None, "{beside}");
            assert!(pick_face(&mesh, on, down).is_some(), "{on}");
        }
    }
}
