//! Querschnittanalyse (10c): zweite Schnittebene mit fester Seite, gemeinsamer Pick-Schnitt.

use glam::{DVec3, Vec2, Vec3};
use planora_kernel::*;
use planora_mesh::*;
use planora_render::*;

fn plane_z5() -> [f32; 4] {
    section_plane(DVec3::new(1.0, 2.0, 5.0), DVec3::Z)
}

fn cuts_section(plane: [f32; 4], p: DVec3) -> bool {
    Cuts {
        slice: None,
        section: Some(plane),
    }
    .cuts(p)
}

#[test]
fn section_plane_hides_only_hidden_side() {
    let plane = plane_z5();
    assert!(cuts_section(plane, DVec3::new(0.0, 0.0, 6.0)));
    assert!(!cuts_section(plane, DVec3::new(0.0, 0.0, 4.0)));
}

#[test]
fn face_in_plane_stays() {
    let plane = plane_z5();
    let eps = f64::from(SLICE_EPS);
    assert!(!cuts_section(plane, DVec3::new(3.0, 3.0, 5.0)));
    assert!(!cuts_section(plane, DVec3::new(3.0, 3.0, 5.0 + 0.5 * eps)));
    assert!(cuts_section(plane, DVec3::new(3.0, 3.0, 5.0 + 20.0 * eps)));
}

#[test]
fn side_does_not_follow_camera() {
    // Kein Augenpunkt im Aufruf: gleiche Eingabe, gleiche Seite; die Gegennormale kehrt sie um.
    let a = section_plane(DVec3::new(0.0, 0.0, 5.0), DVec3::Z);
    let b = section_plane(DVec3::new(0.0, 0.0, 5.0), DVec3::Z);
    assert_eq!(a, b);
    let flipped = section_plane(DVec3::new(0.0, 0.0, 5.0), -DVec3::Z);
    assert!(cuts_section(flipped, DVec3::new(0.0, 0.0, 4.0)));
    assert!(!cuts_section(flipped, DVec3::new(0.0, 0.0, 6.0)));
}

#[test]
fn cuts_combine_slice_and_section() {
    // Slice schneidet x > 0 weg, der Schnitt z > 5: sichtbar bleibt nur x <= 0 und z <= 5.
    let slice = slice_plane(DVec3::ZERO, DVec3::X, DVec3::new(10.0, 0.0, 0.0));
    let both = Cuts {
        slice: Some(slice),
        section: Some(plane_z5()),
    };
    assert!(both.cuts(DVec3::new(1.0, 0.0, 0.0)));
    assert!(both.cuts(DVec3::new(-1.0, 0.0, 6.0)));
    assert!(!both.cuts(DVec3::new(-1.0, 0.0, 4.0)));
    assert!(!Cuts::default().cuts(DVec3::new(9.0, 9.0, 9.0)));
}

#[test]
fn ray_start_takes_the_later_plane() {
    // Strahl von oben nach unten durch z = 5 (Schnitt, +Z weg) und z = 2 (Slice, Kamera oben).
    let slice = slice_plane(
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        DVec3::new(0.0, 0.0, 50.0),
    );
    let cuts = Cuts {
        slice: Some(slice),
        section: Some(plane_z5()),
    };
    let t = cuts
        .ray_start(DVec3::new(0.0, 0.0, 10.0), -DVec3::Z)
        .expect("Strahl bleibt teils sichtbar");
    let eps = SLICE_EPS;
    // Die spätere Ebene (z = 2) bestimmt den Start: etwa 8 mm.
    assert!((t - (8.0 - eps)).abs() < 5.0 * eps, "t = {t}");
    // Ohne Slice gilt die Schnittebene: etwa 5 mm.
    let only = Cuts {
        slice: None,
        section: Some(plane_z5()),
    };
    let t = only
        .ray_start(DVec3::new(0.0, 0.0, 10.0), -DVec3::Z)
        .unwrap();
    assert!((t - 5.0).abs() < 5.0 * eps, "t = {t}");
    // Beginnt der Strahl im Sichtbaren, ist der Start 0.
    assert_eq!(
        only.ray_start(DVec3::new(0.0, 0.0, 1.0), -DVec3::Z),
        Some(0.0)
    );
}

#[test]
fn ray_fully_hidden_gives_none() {
    let only = Cuts {
        slice: None,
        section: Some(plane_z5()),
    };
    // Von oben weg von der Ebene: bleibt ganz auf der ausgeblendeten Seite.
    assert_eq!(only.ray_start(DVec3::new(0.0, 0.0, 10.0), DVec3::Z), None);
    // Parallel zur Ebene, ausgeblendet.
    assert_eq!(only.ray_start(DVec3::new(0.0, 0.0, 10.0), DVec3::X), None);
}

#[test]
fn pick_edge_ignores_hidden_side() {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 2.0, 2.0))
        .unwrap();
    let mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
    let mut cam = OrbitCamera::default();
    cam.frame_bounds(Vec3::ZERO, Vec3::splat(2.0));
    let viewport = Vec2::new(1920.0, 1080.0);
    cam.set_viewport(viewport.x, viewport.y);
    let mid_of = |z: f64| {
        let line = mesh
            .edge_lines
            .iter()
            .find(|l| l.points.iter().all(|p| (p.z - z).abs() < 1e-9))
            .expect("Kante auf der Höhe");
        let (a, b) = (line.points[0], *line.points.last().unwrap());
        let m = Vec3::new(
            ((a.x + b.x) / 2.0) as f32,
            ((a.y + b.y) / 2.0) as f32,
            ((a.z + b.z) / 2.0) as f32,
        );
        (line.edge, cam.project(m, viewport).unwrap())
    };
    // Schnitt bei z = 1, +Z ausgeblendet: obere Kanten weg, untere bleiben.
    let cuts = Cuts {
        slice: None,
        section: Some(section_plane(DVec3::new(0.0, 0.0, 1.0), DVec3::Z)),
    };
    let (top, top_at) = mid_of(2.0);
    let (bottom, bottom_at) = mid_of(0.0);
    let all = pick_edge_sliced(&mesh, &cam, viewport, top_at, 4.0, None, Cuts::default());
    assert_eq!(all.map(|h| h.edge), Some(top), "ohne Schnitt wählbar");
    let hit = pick_edge_sliced(&mesh, &cam, viewport, top_at, 4.0, None, cuts);
    assert_ne!(hit.map(|h| h.edge), Some(top), "obere Kante ist weg");
    let hit = pick_edge_sliced(&mesh, &cam, viewport, bottom_at, 4.0, None, cuts);
    assert_eq!(hit.map(|h| h.edge), Some(bottom), "untere Kante bleibt");
}

#[test]
fn edges_near_uses_the_screen_hull_of_the_uncut_points() {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 2.0, 2.0))
        .unwrap();
    let mesh = tessellate(&solid, &TessellationOptions::default()).unwrap();
    let mut cam = OrbitCamera::default();
    cam.frame_bounds(Vec3::ZERO, Vec3::splat(2.0));
    let viewport = Vec2::new(1920.0, 1080.0);
    cam.set_viewport(viewport.x, viewport.y);
    let line = |z: f64| {
        mesh.edge_lines
            .iter()
            .find(|l| l.points.iter().all(|p| (p.z - z).abs() < 1e-9))
            .expect("Kante auf der Höhe")
    };
    let at = |p: DVec3| cam.project(p.as_vec3(), viewport).unwrap();
    let (top, bottom) = (line(2.0), line(0.0));
    let top_at = at((top.points[0] + *top.points.last().unwrap()) / 2.0);
    let bottom_at = at((bottom.points[0] + *bottom.points.last().unwrap()) / 2.0);
    let all = edges_near(&mesh, &cam, viewport, top_at, 4.0, Cuts::default());
    assert!(all.contains(&top.edge), "ohne Schnitt dabei");
    let mut unique = all.clone();
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "jede Kante nur einmal");
    // Schnitt bei z = 1: Die obere Kante hat keine Punkte mehr, die untere bleibt.
    let cuts = Cuts {
        slice: None,
        section: Some(section_plane(DVec3::new(0.0, 0.0, 1.0), DVec3::Z)),
    };
    let cut = edges_near(&mesh, &cam, viewport, top_at, 0.5, cuts);
    assert!(!cut.contains(&top.edge), "obere Kante ist weg");
    let cut = edges_near(&mesh, &cam, viewport, bottom_at, 4.0, cuts);
    assert!(cut.contains(&bottom.edge), "untere Kante bleibt");
    // Weit weg vom Körper: nichts.
    let far = edges_near(
        &mesh,
        &cam,
        viewport,
        Vec2::new(5.0, 5.0),
        12.0,
        Cuts::default(),
    );
    assert!(far.is_empty(), "{far:?}");
}

#[test]
fn wgsl_has_section_uniform_and_still_validates() {
    let src = planora_render::gpu::viewport_shader_source();
    let module = naga::front::wgsl::parse_str(&src).expect("WGSL parst");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("WGSL gültig");
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, t)| t.name.as_deref() == Some("Uniforms"))
        .unwrap();
    let naga::TypeInner::Struct { members, .. } = &ty.inner else {
        panic!("Struktur")
    };
    let at = |name: &str| {
        members
            .iter()
            .find(|m| m.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("Feld {name} fehlt"))
            .offset
    };
    assert_eq!(at("section"), 128);
    assert_eq!(at("section_on"), 144);
}
