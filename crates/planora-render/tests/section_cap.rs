//! Querschnittanalyse (10c), Bild B: Füllung der Schnittflächen per Stencil je Körper und
//! Schraffur. Geprüft wird die Geometrie ohne GPU, der Shader per naga und das Tiefenformat.

use glam::{DVec3, Vec3};
use planora_kernel::{AnalyticKernel, Kernel};
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::gpu::{DEPTH_BUFFER_BITS, DEPTH_FORMAT, STENCIL_BUFFER_BITS};
use planora_render::*;

fn box_mesh() -> Mesh {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 3.0, 4.0))
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

/// Wie [`box_mesh`], um `offset` verschoben.
fn moved_box(offset: DVec3) -> Mesh {
    let mut mesh = box_mesh();
    for p in &mut mesh.positions {
        *p += offset;
    }
    mesh
}

fn bounds_of(mesh: &Mesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for p in &mesh.positions {
        let p = p.as_vec3();
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn range(body: usize, lo: [f32; 3], hi: [f32; 3], cap: bool) -> BodyRange {
    BodyRange {
        body,
        first_index: 0,
        index_count: 36,
        bounds: (Vec3::from(lo), Vec3::from(hi)),
        color: [0.5, 0.5, 0.5, 1.0],
        cap,
        front: false,
    }
}

const KOERPER: [f32; 4] = [0.1, 0.6, 0.2, 1.0];

#[test]
fn bodies_ranges_follow_body_order_and_skip_hidden() {
    let a = box_mesh();
    let hidden = Mesh::default();
    let b = moved_box(DVec3::new(10.0, 0.0, 0.0));
    let scene = build_scene(&[&a, &hidden, &b], &Highlight::default(), &Palette::dark());
    assert_eq!(scene.bodies.len(), 2, "leere Netze bekommen keinen Eintrag");
    let (ra, rb) = (&scene.bodies[0], &scene.bodies[1]);
    // `body` bleibt der Index in der Körperliste, auch hinter einem ausgeblendeten Körper.
    assert_eq!((ra.body, rb.body), (0, 2));
    assert_eq!(ra.first_index, 0);
    assert_eq!(ra.index_count as usize, a.indices.len());
    assert_eq!(rb.first_index as usize, a.indices.len());
    assert_eq!(rb.index_count as usize, b.indices.len());
    assert_eq!(
        (ra.first_index + ra.index_count + rb.index_count) as usize,
        scene.face_indices.len()
    );
    assert_eq!(ra.bounds, bounds_of(&a));
    assert_eq!(rb.bounds, bounds_of(&b));
    assert!(ra.cap && rb.cap);
}

#[test]
fn mesh_bodies_get_no_cap() {
    let a = box_mesh();
    let b = box_mesh();
    let styles = [
        BodyStyle::default(),
        BodyStyle {
            no_cap: true,
            ..BodyStyle::default()
        },
    ];
    let scene = build_scene_styled(
        &[&a, &b],
        &Highlight::default(),
        &[],
        &styles,
        &Palette::dark(),
    );
    assert!(scene.bodies[0].cap);
    assert!(!scene.bodies[1].cap, "Netzkörper werden nicht gefüllt");
    // Ebene mitten durch beide Körper: nur der B-rep-Körper kostet einen Durchgang.
    let plane = section_plane(DVec3::new(1.0, 1.5, 2.0), DVec3::Z);
    assert_eq!(cap_bodies(&scene.bodies, plane), vec![0]);
}

#[test]
fn only_bodies_hit_by_the_plane_cost_a_pass() {
    let plane = section_plane(DVec3::ZERO, DVec3::X);
    let eps = SLICE_EPS;
    let bodies = [
        range(0, [-3.0, 0.0, 0.0], [-1.0, 1.0, 1.0], true), // ganz links
        range(1, [1.0, 0.0, 0.0], [3.0, 1.0, 1.0], true),   // ganz rechts
        range(2, [-1.0, 0.0, 0.0], [1.0, 1.0, 1.0], true),  // durch die Ebene
        range(3, [-2.0, 0.0, 0.0], [0.0, 1.0, 1.0], true),  // berührt sie von links
        range(4, [-2.0, 0.0, 0.0], [0.5 * eps, 1.0, 1.0], true), // innerhalb SLICE_EPS
        range(5, [0.0, 0.0, 0.0], [2.0, 1.0, 1.0], true),   // berührt sie von rechts
        range(6, [-1.0, 0.0, 0.0], [1.0, 1.0, 1.0], false), // Netzkörper durch die Ebene
    ];
    assert_eq!(cap_bodies(&bodies, plane), vec![2]);
}

#[test]
fn plane_missing_all_bodies_costs_no_pass() {
    let plane = section_plane(DVec3::new(0.0, 0.0, 100.0), DVec3::Z);
    let bodies = [
        range(0, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], true),
        range(1, [5.0, 5.0, 5.0], [6.0, 6.0, 6.0], true),
    ];
    assert!(cap_bodies(&bodies, plane).is_empty());
    assert!(cap_bodies(&[], plane).is_empty());
}

/// Liegt `p` (in der Ebene des Dreiecks) im Dreieck `t`, mit kleiner Toleranz?
fn in_triangle(p: Vec3, t: [Vec3; 3]) -> bool {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    (0..3).all(|i| {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        (b - a).cross(p - a).dot(n) >= -1e-4 * n.length()
    })
}

#[test]
fn cap_quad_covers_bounds_projection() {
    for (normal, origin) in [
        (
            DVec3::new(1.0, 2.0, 3.0).normalize(),
            DVec3::new(0.5, 0.2, 1.0),
        ),
        (DVec3::Z, DVec3::new(30.0, -20.0, 2.0)),
        (-DVec3::X, DVec3::new(1.0, 0.0, 0.0)),
    ] {
        let plane = section_plane(origin, normal);
        let bounds = (Vec3::new(-1.0, -2.0, -3.0), Vec3::new(4.0, 5.0, 6.0));
        let quad = cap_quad(plane, origin, bounds);
        let n = Vec3::new(plane[0], plane[1], plane[2]);
        let quad: Vec<Vec3> = quad.iter().map(|&q| Vec3::from(q)).collect();
        for q in &quad {
            assert!(
                (n.dot(*q) + plane[3]).abs() < 1e-4,
                "Rechteck liegt in der Ebene: {q}"
            );
        }
        let tris = [[quad[0], quad[1], quad[2]], [quad[3], quad[4], quad[5]]];
        let (lo, hi) = bounds;
        for i in 0..8 {
            let c = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let p = c - (n.dot(c) + plane[3]) * n;
            assert!(
                tris.iter().any(|&t| in_triangle(p, t)),
                "Ecke {c} projiziert ({p}) liegt außerhalb des Rechtecks"
            );
        }
    }
}

#[test]
fn body_color_is_kept_without_selection_tint() {
    let mesh = box_mesh();
    let face = mesh.face_ranges[0].face;
    let palette = Palette::dark();
    let selected = Highlight {
        hover: Some(Pick::Face(FaceRef { body: 0, face })),
        selected: [Pick::Face(FaceRef { body: 0, face })].into(),
        previews: Default::default(),
    };
    let styled = build_scene_styled(
        &[&mesh],
        &selected,
        &[],
        &[BodyStyle::layered(None, Some((KOERPER, 0.4)), Vec::new())],
        &palette,
    );
    assert_eq!(styled.bodies[0].color, KOERPER);
    let plain = build_scene(&[&mesh], &selected, &palette);
    assert_eq!(plain.bodies[0].color, palette.face_base);
}

#[test]
fn fill_from_body_is_darkened_custom_is_kept() {
    let body = [0.5, 0.4, 1.0, 1.0];
    assert_eq!(
        SectionFill::FromBody.rgb(body),
        [
            0.5 * SECTION_DARKEN,
            0.4 * SECTION_DARKEN,
            1.0 * SECTION_DARKEN
        ]
    );
    assert_eq!(
        SectionFill::Custom([0.1, 0.2, 0.3]).rgb(body),
        [0.1, 0.2, 0.3]
    );
    const { assert!(SECTION_DARKEN < 1.0 && HATCH_DARKEN < 1.0) };
}

#[test]
fn cap_vertices_carry_fill_and_hatch_per_body() {
    let mut a = range(0, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], true);
    a.color = [0.5, 0.5, 0.5, 1.0];
    let b = range(3, [5.0, 5.0, 5.0], [6.0, 6.0, 6.0], true); // nicht getroffen
    let mut c = range(4, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], true);
    c.color = [1.0, 0.0, 0.0, 1.0];
    let section = SectionDraw {
        plane: section_plane(DVec3::ZERO, DVec3::Z),
        origin: DVec3::ZERO,
        fill: SectionFill::FromBody,
        hatch: true,
    };
    let (vertices, hit) = cap_vertices(&[a, b, c], &section, CapCut::Section);
    assert_eq!(hit, vec![0, 2]);
    assert_eq!(vertices.len(), 12, "sechs Ecken je getroffenem Körper");
    let d = SECTION_DARKEN;
    assert!(
        vertices[..6]
            .iter()
            .all(|v| v.color == [0.5 * d, 0.5 * d, 0.5 * d, 1.0])
    );
    assert!(vertices[6..].iter().all(|v| v.color == [d, 0.0, 0.0, 1.0]));
    assert!(vertices.iter().all(|v| v.hatch == 1.0));
    let quad = cap_quad(section.plane, section.origin, a.bounds);
    assert!(vertices[..6].iter().zip(quad).all(|(v, q)| v.position == q));

    let plain = SectionDraw {
        fill: SectionFill::Custom([0.2, 0.3, 0.4]),
        hatch: false,
        ..section
    };
    let (vertices, _) = cap_vertices(&[a], &plain, CapCut::Slice);
    assert!(vertices.iter().all(|v| v.slice == 1.0));
    assert!(vertices.iter().all(|v| v.hatch == 0.0));
    assert!(vertices.iter().all(|v| v.color == [0.2, 0.3, 0.4, 1.0]));
}

#[test]
fn hatch_is_diagonal_with_8px_period() {
    let mut set = 0;
    let mut total = 0;
    for j in 0..64 {
        for i in 0..64 {
            // Bildpunktmitten wie `@builtin(position)` im Fragment-Shader.
            let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
            let h = hatch_on(x, y);
            assert_eq!(h, hatch_on(x + HATCH_SPACING_PX, y), "Periode in x");
            assert_eq!(h, hatch_on(x, y + HATCH_SPACING_PX), "Periode in y");
            assert_eq!(h, hatch_on(x + 1.0, y - 1.0), "Linien unter 45°");
            set += usize::from(h);
            total += 1;
        }
    }
    let share = set as f32 / total as f32;
    assert!((0.1..=0.2).contains(&share), "Anteil der Schraffur {share}");
    assert_eq!(HATCH_SPACING_PX, 8.0);
}

/// Zusammengesetzte Quelle der Ansicht (`common.wgsl` + `shader.wgsl`).
fn shader() -> String {
    planora_render::gpu::viewport_shader_source()
}

#[test]
fn wgsl_cap_entry_points_validate() {
    let module = naga::front::wgsl::parse_str(&shader()).expect("WGSL muss sich parsen lassen");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("WGSL muss die Validierung bestehen");
    let entries: Vec<_> = module
        .entry_points
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    for name in ["vs_cap", "fs_cap"] {
        assert!(entries.contains(&name), "Einstiegspunkt {name} fehlt");
    }
}

#[test]
fn wgsl_hatch_constants_match_cpu() {
    for line in [
        format!("const HATCH_SPACING_PX: f32 = {HATCH_SPACING_PX:?};"),
        format!("const HATCH_DARKEN: f32 = {HATCH_DARKEN:?};"),
    ] {
        assert!(shader().contains(&line), "shader.wgsl braucht `{line}`");
    }
}

/// Wertet `hatch_on` aus `shader.wgsl` für einen Bildpunkt mit naga als Konstante aus: Rumpf
/// der Funktion mit `p.x`, `p.y` als Zahlen, `let` als `const`, `return` als Ergebnis.
fn wgsl_hatch_on(x: f32, y: f32) -> bool {
    let head = "fn hatch_on(p: vec2<f32>) -> bool {";
    let shader = shader();
    let start = shader.find(head).expect("shader.wgsl braucht hatch_on") + head.len();
    let body = &shader[start..start + shader[start..].find('}').unwrap()];
    let body = body
        .replace("p.x", &format!("{x:?}"))
        .replace("p.y", &format!("{y:?}"))
        .replace("let ", "const ")
        .replace("return ", "const hatch_result = ");
    let source = format!("const HATCH_SPACING_PX: f32 = {HATCH_SPACING_PX:?};\n{body}");
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}\n{source}", e.emit_to_string(&source)));
    let (_, result) = module
        .constants
        .iter()
        .find(|(_, c)| c.name.as_deref() == Some("hatch_result"))
        .expect("Ergebnis");
    match module.global_expressions[result.init] {
        naga::Expression::Literal(naga::Literal::Bool(b)) => b,
        ref e => panic!("keine ausgewertete Konstante: {e:?}"),
    }
}

#[test]
fn wgsl_hatch_matches_cpu_samples() {
    for (i, j) in [
        (0, 0),
        (1, 0),
        (3, 4),
        (7, 0),
        (4, 3),
        (100, 27),
        (1919, 1079),
        (5, 5),
        (12, 13),
        (640, 361),
    ] {
        let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
        assert_eq!(wgsl_hatch_on(x, y), hatch_on(x, y), "Bildpunkt ({i}, {j})");
    }
}

#[test]
fn depth_options_match_depth_format() {
    assert!(
        DEPTH_FORMAT.has_stencil_aspect(),
        "Füllung braucht den Stencil"
    );
    assert_eq!(
        egui_wgpu::depth_format_from_bits(DEPTH_BUFFER_BITS, STENCIL_BUFFER_BITS),
        Some(DEPTH_FORMAT)
    );
    let main = include_str!("../../planora-app/src/main.rs");
    for option in [
        "depth_buffer: DEPTH_BUFFER_BITS,",
        "stencil_buffer: STENCIL_BUFFER_BITS,",
    ] {
        assert!(main.contains(option), "main.rs braucht `{option}`");
    }
}
