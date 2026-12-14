//! Entformung Task 6: Tiefenkarten der Zugänglichkeit. Lage der Parameter und Geometrie der
//! Karte auf der CPU (`access_frame`), dazu GPU-Proben: die Karten entstehen mit dem echten
//! Tiefendurchgang ([`AccessDepthPass`]), danach wertet die Compute-Probe `probe_access.wgsl`
//! hinter `access.wgsl` an festen Punkten `access_visible` und `access_pixel` aus.
//!
//! Die GPU-Tests laufen nur mit Grafikkarte; ohne Adapter scheitern sie, außer
//! `PLANORA_NO_GPU=1`.

mod analysis_common;

use analysis_common::{gpu, gpu_lock, storage_entry};
use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt as _;
use glam::{Vec3, Vec4};
use planora_render::access_map::{
    ACCESS_DEPTH_BIAS_TEXELS, ACCESS_MAP_MARGIN, ACCESS_MAP_SIZE, ACCESS_NORMAL_OFFSET_TEXELS,
    AccessDepthPass, AccessLayerInput, AccessMaps, AccessMapsUniform, MAX_ACCESS_LAYERS,
    access_frame, access_map_size, access_texture_view, create_access_texture, mesh_groups,
};
use planora_render::analysis::{
    ACCESS_WGSL, ANALYSIS_ACCESS, ANALYSIS_PARAMS_WGSL, AccessLook, AnalysisParams,
};
use std::sync::Arc;

const PROBE_ACCESS_WGSL: &str = include_str!("probe_access.wgsl");

/// Farbschranke (Global Constraints).
const COLOR_TOL: f32 = 5e-3;

// Farben (Festlegungen).
const REACHABLE: [f32; 3] = [0.15, 0.70, 0.20];
const HIDDEN: [f32; 3] = [0.85, 0.12, 0.12];
const GREY: [f32; 3] = [0.5, 0.5, 0.5];

const UP: Vec3 = Vec3::Z;
const DOWN: Vec3 = Vec3::NEG_Z;

// ---------------------------------------------------------------- CPU

#[test]
fn access_params_layout() {
    assert_eq!(ANALYSIS_ACCESS, 6.0);
    assert_eq!(MAX_ACCESS_LAYERS, 8);
    assert_eq!(ACCESS_MAP_SIZE, 4096);
    assert_eq!(ACCESS_MAP_MARGIN, 0.02);
    assert_eq!(ACCESS_NORMAL_OFFSET_TEXELS, 1.5);
    assert_eq!(ACCESS_DEPTH_BIAS_TEXELS, 1.0);
    let p = AnalysisParams::access(&AccessLook {
        layers: [2, -1],
        opacity: 0.6,
    });
    assert_eq!(p.mode, [ANALYSIS_ACCESS, 2.0, -1.0, 0.6]);
    assert_eq!(p.flags, [0.0; 4]);
    assert_eq!(p.eye, [0.0; 4]);
    assert_eq!(p.right, [0.0; 4]);
    assert_eq!(p.up, [0.0; 4]);
    assert_eq!(p.back, [0.0; 4]);
    let both = AnalysisParams::access(&AccessLook {
        layers: [0, 3],
        opacity: 1.0,
    });
    assert_eq!(both.mode, [ANALYSIS_ACCESS, 0.0, 3.0, 1.0]);
    // Uniform `AccessMaps`: 8 Matrizen + 8 vec4.
    assert_eq!(std::mem::size_of::<AccessMapsUniform>(), 8 * 64 + 8 * 16);
    // Dieselben Zahlen im Shader.
    for line in [
        "const ACCESS_NORMAL_OFFSET_TEXELS: f32 = 1.5;",
        "const ACCESS_DEPTH_BIAS_TEXELS: f32 = 1.0;",
        "view_proj: array<mat4x4<f32>, 8>,",
        "scale: array<vec4<f32>, 8>,",
        "const ACCESS_MAX_LAYERS: i32 = 8;",
    ] {
        assert!(ACCESS_WGSL.contains(line), "access.wgsl lacks `{line}`");
    }
}

#[test]
fn access_map_size_follows_the_device() {
    let limits = |max_texture_dimension_2d| wgpu::Limits {
        max_texture_dimension_2d,
        ..Default::default()
    };
    assert_eq!(access_map_size(&limits(2048)), 2048);
    assert_eq!(access_map_size(&limits(16384)), ACCESS_MAP_SIZE);
}

fn box_corners(min: Vec3, max: Vec3) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    for i in 0..8 {
        out.push([
            if i & 1 == 0 { min.x } else { max.x },
            if i & 2 == 0 { min.y } else { max.y },
            if i & 4 == 0 { min.z } else { max.z },
        ]);
    }
    out
}

fn ndc(m: glam::Mat4, p: [f32; 3]) -> Vec3 {
    let c = m * Vec4::new(p[0], p[1], p[2], 1.0);
    c.truncate() / c.w
}

#[test]
fn access_frame_is_square_with_margin() {
    let size = 1000;
    let positions = box_corners(Vec3::new(3.0, -1.0, 5.0), Vec3::new(13.0, 3.0, 7.0));
    for d in [UP, DOWN, Vec3::X, Vec3::new(0.6, 0.0, 0.8)] {
        let f = access_frame(d, &positions, size);
        // Größere Kante 10 (bei Z, −Z); Rand je Seite 2 % plus 2 Texel.
        let projected: Vec<Vec3> = positions.iter().map(|&p| ndc(f.view_proj, p)).collect();
        let span = |k: usize| {
            let lo = projected.iter().map(|v| v[k]).fold(f32::MAX, f32::min);
            let hi = projected.iter().map(|v| v[k]).fold(f32::MIN, f32::max);
            (lo, hi)
        };
        let (x0, x1) = span(0);
        let (y0, y1) = span(1);
        // Mittig.
        assert!((x0 + x1).abs() < 1e-5, "{d}: x not centred ({x0}, {x1})");
        assert!((y0 + y1).abs() < 1e-5, "{d}: y not centred ({y0}, {y1})");
        let edge = f.texel * size as f32;
        let larger = (x1 - x0).max(y1 - y0) * edge / 2.0;
        let expected = larger * (1.0 + 2.0 * ACCESS_MAP_MARGIN) / (1.0 - 4.0 / size as f32);
        assert!(
            (edge - expected).abs() < 1e-4 * expected,
            "{d}: edge {edge}, expected {expected}"
        );
        // Größere Ausdehnung füllt bis auf den Rand.
        let fill = (x1 - x0).max(y1 - y0) / 2.0;
        let margin = 1.0 - fill;
        let expected_margin = (ACCESS_MAP_MARGIN * larger + 2.0 * f.texel) / (edge / 2.0);
        assert!(
            (margin - expected_margin).abs() < 1e-4,
            "{d}: margin {margin}, expected {expected_margin}"
        );
        if d == UP || d == DOWN {
            // Gleicher Maßstab in x und y: Ausdehnungen 10 und 4.
            let mut spans = [(x1 - x0) * edge / 2.0, (y1 - y0) * edge / 2.0];
            spans.sort_by(f32::total_cmp);
            assert!((spans[0] - 4.0).abs() < 1e-3, "{d}: {spans:?}");
            assert!((spans[1] - 10.0).abs() < 1e-3, "{d}: {spans:?}");
        }
    }
}

#[test]
fn access_frame_depth_is_zero_at_top() {
    let positions = box_corners(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 4.0, 2.0));
    let f = access_frame(UP, &positions, 512);
    // 1 % Rand je Seite: Bereich 2,04.
    assert!((f.depth_range - 2.04).abs() < 1e-5, "{}", f.depth_range);
    let top = ndc(f.view_proj, [1.0, 1.0, 2.0]).z;
    let bottom = ndc(f.view_proj, [1.0, 1.0, 0.0]).z;
    assert!((top - 0.02 / 2.04).abs() < 1e-5, "top z {top}");
    assert!((bottom - 2.02 / 2.04).abs() < 1e-5, "bottom z {bottom}");
    assert!(top < 0.02 && bottom > 0.98);
    // Werkzeug von unten: nun ist z = 0 oben.
    let g = access_frame(DOWN, &positions, 512);
    assert!(ndc(g.view_proj, [1.0, 1.0, 0.0]).z < 0.02);
    assert!(ndc(g.view_proj, [1.0, 1.0, 2.0]).z > 0.98);
    // Flach: mindestens 1e-3 mm je Seite.
    let flat = access_frame(UP, &[[0.0, 0.0, 1.0], [5.0, 3.0, 1.0]], 512);
    assert!(
        (flat.depth_range - 2e-3).abs() < 1e-6,
        "{}",
        flat.depth_range
    );
}

// 10h Task 10: „Beide“ lädt ein Netz einmal hoch. Ebenen mit demselben Netz (`Arc`) bilden eine
// Gruppe; Index ist die erste Ebene mit diesem Netz.
#[test]
fn shared_mesh_grouped_once() {
    let one = layer(UP, &[aabb([0.0; 3], [1.0; 3])]);
    let shared = AccessLayerInput {
        direction: DOWN,
        ..one.clone()
    };
    assert_eq!(
        mesh_groups(&maps(vec![one.clone(), shared.clone()])),
        [0, 0]
    );
    // Gleicher Inhalt, aber eigene Netze: getrennt.
    let separate = layer(DOWN, &[aabb([0.0; 3], [1.0; 3])]);
    assert_eq!(separate.positions, one.positions, "same content");
    assert_eq!(
        mesh_groups(&maps(vec![one.clone(), separate.clone()])),
        [0, 1]
    );
    // Gemischt: „Beide“ hinter einer Einzelseite.
    assert_eq!(
        mesh_groups(&maps(vec![separate.clone(), one.clone(), shared])),
        [0, 1, 1]
    );
    assert_eq!(mesh_groups(&maps(Vec::new())), Vec::<usize>::new());
}

// ---------------------------------------------------------------- GPU

#[derive(Clone, Copy)]
struct Aabb(Vec3, Vec3);

fn aabb(min: [f32; 3], max: [f32; 3]) -> Aabb {
    Aabb(Vec3::from(min), Vec3::from(max))
}

/// Dreiecke der Quader (je 12, Welt) als Verdecker einer Ebene.
fn layer(direction: Vec3, boxes: &[Aabb]) -> AccessLayerInput {
    const QUADS: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for b in boxes {
        let base = positions.len() as u32;
        positions.extend(box_corners(b.0, b.1));
        for q in QUADS {
            let q = q.map(|k| base + k as u32);
            indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        }
    }
    AccessLayerInput {
        direction,
        positions: Arc::new(positions),
        indices: Arc::new(indices),
    }
}

/// Anfrage an die Probe (Lage wie `struct AccessQuery` in `probe_access.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct AccessQuery {
    world: [f32; 4],
    normal: [f32; 4],
}

/// Ein Prüfpunkt: Ort, Normale, Ebene für `access_visible`.
#[derive(Clone, Copy, Debug)]
struct Point {
    at: Vec3,
    n: Vec3,
    layer: i32,
}

fn pt(at: [f32; 3], n: Vec3) -> Point {
    Point {
        at: Vec3::from(at),
        n,
        layer: 0,
    }
}

/// Antwort: Farbe von `access_pixel` und `access_visible`.
#[derive(Clone, Copy, Debug)]
struct Answer {
    rgb: [f32; 3],
    visible: bool,
}

/// Rendert die Karten mit dem echten Tiefendurchgang in eine Textur der Gerätegröße und wertet
/// die Punkte aus; `None` ohne Grafikkarte.
fn probe(maps: &AccessMaps, look: AccessLook, points: &[Point]) -> Option<Vec<Answer>> {
    let (_adapter, device, queue) = gpu()?;
    let _serial = gpu_lock();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let size = access_map_size(&device.limits());
    // Mindestens zwei Ebenen: eine einzelne Ebene wäre unter GL keine Array-Textur.
    let layers = maps.layers.len().max(2) as u32;
    let texture = create_access_texture(&device, size, layers);
    let pass = AccessDepthPass::new(&device);
    let mut encoder = device.create_command_encoder(&Default::default());
    let uniform = pass.encode(&device, &mut encoder, maps, size, &texture);
    queue.submit([encoder.finish()]);

    let queries: Vec<AccessQuery> = points
        .iter()
        .map(|p| AccessQuery {
            world: p.at.extend(p.layer as f32).to_array(),
            normal: p.n.extend(0.0).to_array(),
        })
        .collect();
    let params = vec![AnalysisParams::access(&look); points.len()];
    let source = format!("{ANALYSIS_PARAMS_WGSL}\n{ACCESS_WGSL}\n{PROBE_ACCESS_WGSL}");
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("access probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let group0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("access probe 0"),
        entries: &[
            storage_entry(0, true),
            storage_entry(1, true),
            storage_entry(2, false),
        ],
    });
    let group1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("access probe 1"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: planora_render::access_map::ACCESS_SAMPLE_TYPE,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let query_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("access probe queries"),
        contents: bytemuck::cast_slice(&queries),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let param_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("access probe params"),
        contents: bytemuck::cast_slice(&params),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let out_size = (points.len() * 16) as wgpu::BufferAddress;
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("access probe result"),
        size: out_size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("access probe maps"),
        contents: bytemuck::bytes_of(&uniform),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let view = access_texture_view(&texture);
    let bind0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("access probe 0"),
        layout: &group0,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: query_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: param_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: output.as_entire_binding(),
            },
        ],
    });
    let bind1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("access probe 1"),
        layout: &group1,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("access probe"),
        bind_group_layouts: &[Some(&group0), Some(&group1)],
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("access probe"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some("cs_access"),
        compilation_options: Default::default(),
        cache: None,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("access probe readback"),
        size: out_size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut cpass = encoder.begin_compute_pass(&Default::default());
        cpass.set_pipeline(&pipeline);
        cpass.set_bind_group(0, &bind0, &[]);
        cpass.set_bind_group(1, &bind1, &[]);
        cpass.dispatch_workgroups(points.len().div_ceil(64) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, out_size);
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).expect("map result channel");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU finishes the probe");
    rx.recv()
        .expect("map callback ran")
        .expect("probe result mapped");
    let mapped = slice.get_mapped_range().expect("mapped probe result");
    let values: Vec<[f32; 4]> = bytemuck::cast_slice(&mapped).to_vec();
    drop(mapped);
    readback.unmap();
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "validation error: {error:?}");
    Some(
        values
            .iter()
            .map(|v| Answer {
                rgb: [v[0], v[1], v[2]],
                visible: v[3] > 0.5,
            })
            .collect(),
    )
}

fn assert_rgb(got: [f32; 3], expected: [f32; 3], what: &str) {
    let d = (0..3)
        .map(|i| (got[i] - expected[i]).abs())
        .fold(0.0, f32::max);
    assert!(d <= COLOR_TOL, "{what}: got {got:?}, expected {expected:?}");
}

/// Eine Ebene (A = 0, B = keine): sichtbar → grün, sonst rot.
fn check_single(maps: &AccessMaps, cases: &[(&str, Point, bool)]) {
    let points: Vec<Point> = cases.iter().map(|c| c.1).collect();
    let look = AccessLook {
        layers: [0, -1],
        opacity: 1.0,
    };
    let Some(answers) = probe(maps, look, &points) else {
        return;
    };
    for ((what, p, reachable), a) in cases.iter().zip(&answers) {
        assert_eq!(a.visible, *reachable, "{what} at {:?} n {:?}", p.at, p.n);
        let expected = if *reachable { REACHABLE } else { HIDDEN };
        assert_rgb(a.rgb, expected, what);
    }
}

fn maps(layers: Vec<AccessLayerInput>) -> AccessMaps {
    AccessMaps { key: 1, layers }
}

/// Quader 40×40×20 mit Tasche 20×20×10, oben offen (Boden z = 10, Wände x/y = 10 und 30).
fn pocket_box() -> Vec<Aabb> {
    vec![
        aabb([0.0, 0.0, 0.0], [40.0, 40.0, 10.0]),
        aabb([0.0, 0.0, 10.0], [10.0, 40.0, 20.0]),
        aabb([30.0, 0.0, 10.0], [40.0, 40.0, 20.0]),
        aabb([10.0, 0.0, 10.0], [30.0, 10.0, 20.0]),
        aabb([10.0, 30.0, 10.0], [30.0, 40.0, 20.0]),
    ]
}

#[test]
fn pocket_from_top() {
    let m = maps(vec![layer(UP, &pocket_box())]);
    let (x, y) = (Vec3::X, Vec3::Y);
    check_single(
        &m,
        &[
            ("pocket floor centre", pt([20.0, 20.0, 10.0], UP), true),
            ("pocket floor corner", pt([10.1, 10.1, 10.0], UP), true),
            ("pocket wall x=10", pt([10.0, 20.0, 15.0], x), true),
            ("pocket wall x=30", pt([30.0, 20.0, 15.0], -x), true),
            ("pocket wall y=10", pt([20.0, 10.0, 15.0], y), true),
            ("pocket wall y=30", pt([20.0, 30.0, 15.0], -y), true),
            ("wall 0.1 above floor", pt([10.0, 20.0, 10.1], x), true),
            ("wall 0.1 from side wall", pt([10.0, 10.1, 15.0], x), true),
            ("wall 0.1 below rim", pt([30.0, 29.9, 19.9], -x), true),
            ("top face", pt([5.0, 5.0, 20.0], UP), true),
            ("top face far corner", pt([39.0, 39.0, 20.0], UP), true),
            ("outer wall", pt([0.0, 20.0, 10.0], -x), true),
            ("underside centre", pt([20.0, 20.0, 0.0], DOWN), false),
            ("underside corner", pt([5.0, 5.0, 0.0], DOWN), false),
            ("inside material", pt([5.0, 5.0, 10.0], UP), false),
            ("below pocket floor", pt([20.0, 20.0, 5.0], UP), false),
        ],
    );
}

#[test]
fn undercut_is_hidden() {
    // Sockel, Säule links, Arm darüber nach rechts: unter dem Arm ist hinterschnitten.
    let boxes = [
        aabb([0.0, 0.0, 0.0], [40.0, 20.0, 10.0]),
        aabb([0.0, 0.0, 10.0], [10.0, 20.0, 40.0]),
        aabb([10.0, 0.0, 30.0], [40.0, 20.0, 40.0]),
    ];
    let m = maps(vec![layer(UP, &boxes)]);
    check_single(
        &m,
        &[
            ("under the overhang", pt([25.0, 10.0, 10.0], UP), false),
            ("underside of the arm", pt([25.0, 10.0, 30.0], DOWN), false),
            (
                "column under the arm",
                pt([10.0, 10.0, 20.0], Vec3::X),
                false,
            ),
            ("top of the arm", pt([25.0, 10.0, 40.0], UP), true),
            (
                "outer column wall",
                pt([0.0, 10.0, 20.0], Vec3::NEG_X),
                true,
            ),
            ("arm end face", pt([40.0, 10.0, 35.0], Vec3::X), true),
        ],
    );
}

#[test]
fn both_sides_box_all_green() {
    let b = [aabb([-3.0, 2.0, 1.0], [7.0, 12.0, 11.0])];
    let m = maps(vec![layer(UP, &b), layer(DOWN, &b)]);
    // (Name, Punkt, Normale, sichtbar in Ebene 0 (+Z), sichtbar in Ebene 1 (−Z)).
    let faces = [
        ("top", [2.0, 7.0, 11.0], UP, true, false),
        ("bottom", [2.0, 7.0, 1.0], DOWN, false, true),
        ("-x", [-3.0, 7.0, 6.0], Vec3::NEG_X, true, true),
        ("+x", [7.0, 7.0, 6.0], Vec3::X, true, true),
        ("-y", [2.0, 2.0, 6.0], Vec3::NEG_Y, true, true),
        ("+y", [2.0, 12.0, 6.0], Vec3::Y, true, true),
    ];
    let mut points = Vec::new();
    for (_, at, n, _, _) in faces {
        for layer in [0, 1] {
            points.push(Point {
                at: Vec3::from(at),
                n,
                layer,
            });
        }
    }
    let look = AccessLook {
        layers: [0, 1],
        opacity: 1.0,
    };
    let Some(answers) = probe(&m, look, &points) else {
        return;
    };
    for (k, (name, _, _, in_a, in_b)) in faces.iter().enumerate() {
        let (a, b) = (answers[2 * k], answers[2 * k + 1]);
        assert_eq!(a.visible, *in_a, "{name} in layer +Z");
        assert_eq!(b.visible, *in_b, "{name} in layer -Z");
        assert_rgb(a.rgb, REACHABLE, name);
    }
    // Ohne Ebene: grau.
    let grey = AccessLook {
        layers: [-1, -1],
        opacity: 1.0,
    };
    let answers = probe(&m, grey, &points[..2]).expect("GPU");
    for a in answers {
        assert_rgb(a.rgb, GREY, "no layer");
    }
}

#[test]
fn second_body_occludes() {
    let body = aabb([0.0, 0.0, 0.0], [20.0, 20.0, 20.0]);
    let plate = aabb([-10.0, -10.0, 30.0], [30.0, 30.0, 32.0]);
    let points = [
        ("top under the plate", pt([10.0, 10.0, 20.0], UP), false),
        (
            "wall under the plate",
            pt([0.0, 10.0, 10.0], Vec3::NEG_X),
            false,
        ),
        ("plate top", pt([10.0, 10.0, 32.0], UP), true),
    ];
    check_single(&maps(vec![layer(UP, &[body, plate])]), &points);
    // Ohne die Platte ist die Oberseite frei.
    check_single(
        &maps(vec![layer(UP, &[body])]),
        &[
            ("top without plate", pt([10.0, 10.0, 20.0], UP), true),
            (
                "wall without plate",
                pt([0.0, 10.0, 10.0], Vec3::NEG_X),
                true,
            ),
        ],
    );
}

/// Review-Fokus 4: kein Schattenakne auf ebenen Oberseiten, kein Rot an Wänden dicht unter
/// der Oberkante, bei 2 mm und bei 5000 mm Kantenlänge.
#[test]
fn no_acne_small_and_large() {
    let Some((_adapter, device, _queue)) = gpu() else {
        return;
    };
    let size = access_map_size(&device.limits());
    for (min, edge) in [
        (Vec3::new(0.5, -1.0, 0.25), 2.0f32),
        (Vec3::new(1000.0, -3000.0, 200.0), 5000.0),
    ] {
        let max = min + Vec3::splat(edge);
        let input = layer(UP, &[Aabb(min, max)]);
        let texel = access_frame(UP, &input.positions, size).texel;
        let mut cases = Vec::new();
        let f = [0.02f32, 0.27, 0.5, 0.73, 0.98];
        for &a in &f {
            for &b in &f {
                let at = Vec3::new(min.x + a * edge, min.y + b * edge, max.z);
                cases.push(("top face", pt(at.to_array(), UP), true));
            }
        }
        // Zehn Punkte auf den Wänden, 1 Texel unter der Oberkante.
        let z = max.z - texel;
        let walls = [
            ([min.x, min.y + 0.1 * edge, z], Vec3::NEG_X),
            ([min.x, min.y + 0.6 * edge, z], Vec3::NEG_X),
            ([min.x, min.y + 0.99 * edge, z], Vec3::NEG_X),
            ([max.x, min.y + 0.3 * edge, z], Vec3::X),
            ([max.x, min.y + 0.8 * edge, z], Vec3::X),
            ([min.x + 0.2 * edge, min.y, z], Vec3::NEG_Y),
            ([min.x + 0.5 * edge, min.y, z], Vec3::NEG_Y),
            ([min.x + 0.01 * edge, min.y, z], Vec3::NEG_Y),
            ([min.x + 0.4 * edge, max.y, z], Vec3::Y),
            ([min.x + 0.9 * edge, max.y, z], Vec3::Y),
        ];
        for (at, n) in walls {
            cases.push(("wall below the rim", pt(at, n), true));
        }
        check_single(&maps(vec![input]), &cases);

        // Schräge Richtung: die Oberseite steigt in der Karte an (dort entstünde Akne ohne
        // Versatz und Spielraum); die zur Richtung gewandten Wände +X und +Y bleiben frei.
        let tilted = Vec3::new(0.25, 0.15, 1.0).normalize();
        let input = layer(tilted, &[Aabb(min, max)]);
        let texel = access_frame(tilted, &input.positions, size).texel;
        let z = max.z - texel;
        let mut cases = Vec::new();
        for &a in &f {
            for &b in &f {
                let at = Vec3::new(min.x + a * edge, min.y + b * edge, max.z);
                cases.push(("tilted top face", pt(at.to_array(), UP), true));
            }
            cases.push((
                "tilted +x wall",
                pt([max.x, min.y + a * edge, z], Vec3::X),
                true,
            ));
            cases.push((
                "tilted +y wall",
                pt([min.x + a * edge, max.y, z], Vec3::Y),
                true,
            ));
        }
        check_single(&maps(vec![input]), &cases);
    }
}

/// Rendert `maps` mit dem echten Tiefendurchgang in eine kleine Textur (Kante `size`, zwei
/// Ebenen) und liest das Uniform und je Ebene die Tiefen; `None` ohne Grafikkarte.
fn render_depths(maps: &AccessMaps, size: u32) -> Option<(AccessMapsUniform, Vec<Vec<f32>>)> {
    let (_adapter, device, queue) = gpu()?;
    let _serial = gpu_lock();
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let layers = maps.layers.len().max(2) as u32;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("access depth readback"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let pass = AccessDepthPass::new(&device);
    let mut encoder = device.create_command_encoder(&Default::default());
    let uniform = pass.encode(&device, &mut encoder, maps, size, &texture);
    // Lesen über `textureLoad` in einem Compute-Durchgang, gebunden wie im Programm
    // (`ACCESS_SAMPLE_TYPE`): Tiefentexturen in Puffer kopieren können nicht alle Grafikkarten
    // (`DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES` fehlt etwa unter OpenGL).
    let texels = (size * size * layers) as usize;
    let out_bytes = (texels * 4) as u64;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("access depth readback"),
        source: wgpu::ShaderSource::Wgsl(
            "@group(0) @binding(0) var depth: texture_2d_array<f32>;
@group(0) @binding(1) var<storage, read_write> out: array<f32>;
@compute @workgroup_size(64)
fn cs_read(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(depth);
    let per_layer = dims.x * dims.y;
    if id.x >= per_layer * textureNumLayers(depth) {
        return;
    }
    let r = id.x % per_layer;
    let xy = vec2<i32>(i32(r % dims.x), i32(r / dims.x));
    out[id.x] = textureLoad(depth, xy, i32(id.x / per_layer), 0).r;
}"
            .into(),
        ),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("access depth readback"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Texture {
                    sample_type: planora_render::access_map::ACCESS_SAMPLE_TYPE,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            storage_entry(1, false),
        ],
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("access depth readback"),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("access depth readback"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            }),
        ),
        module: &module,
        entry_point: Some("cs_read"),
        compilation_options: Default::default(),
        cache: None,
    });
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("access depth readback out"),
        size: out_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("access depth readback"),
        size: out_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("access depth readback"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&access_texture_view(&texture)),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out.as_entire_binding(),
            },
        ],
    });
    {
        let mut cpass = encoder.begin_compute_pass(&Default::default());
        cpass.set_pipeline(&pipeline);
        cpass.set_bind_group(0, &bind, &[]);
        cpass.dispatch_workgroups(texels.div_ceil(64) as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&out, 0, &readback, 0, out_bytes);
    queue.submit([encoder.finish()]);
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        tx.send(r).expect("map result channel");
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("GPU finishes the depth pass");
    rx.recv()
        .expect("map callback ran")
        .expect("depth readback mapped");
    let mapped = slice.get_mapped_range().expect("mapped depth readback");
    let all: &[f32] = bytemuck::cast_slice(&mapped);
    let per_layer = (size * size) as usize;
    let depths = (0..maps.layers.len())
        .map(|k| all[k * per_layer..(k + 1) * per_layer].to_vec())
        .collect();
    drop(mapped);
    readback.unmap();
    let error = pollster::block_on(scope.pop());
    assert!(error.is_none(), "validation error: {error:?}");
    Some((uniform, depths))
}

// 10h Task 10: „Beide“ mit einem gemeinsamen Netz zeichnet dieselben Karten wie früher mit zwei
// getrennt hochgeladenen Netzen gleichen Inhalts.
#[test]
fn both_renders_like_two_uploads() {
    let boxes = pocket_box();
    let up = layer(UP, &boxes);
    let shared = AccessLayerInput {
        direction: DOWN,
        ..up.clone()
    };
    let separate = layer(DOWN, &boxes);
    let one = maps(vec![up.clone(), shared]);
    let two = maps(vec![up, separate]);
    assert_eq!(mesh_groups(&one), [0, 0], "one shared mesh");
    assert_eq!(mesh_groups(&two), [0, 1], "two uploads");
    let Some((u_one, d_one)) = render_depths(&one, 256) else {
        return;
    };
    let (u_two, d_two) = render_depths(&two, 256).expect("GPU");
    assert_eq!(u_one, u_two, "uniform");
    for k in 0..2 {
        // Die Karte ist nicht leer (sonst bewiese der Vergleich nichts).
        assert!(d_one[k].iter().any(|&z| z < 1.0), "layer {k} has geometry");
        assert_eq!(d_one[k], d_two[k], "depth map of layer {k}");
    }
}
