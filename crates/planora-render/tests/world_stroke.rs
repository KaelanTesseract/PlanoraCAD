//! Weltstriche mit Breite im Shader (TP 10 Nacharbeit, N8): Aufbau der Vierecke (CPU-Spiegel
//! `expand_cpu`), Schnittebene und Hochladen des Instanzpuffers auf der Grafikkarte.
//!
//! Die GPU-Tests laufen nur mit Grafikkarte; ohne Adapter scheitern sie, außer `PLANORA_NO_GPU=1`
//! (dann werden sie übersprungen, wie die anderen GPU-Tests).

mod analysis_common;

use std::sync::Arc;

use analysis_common::{gpu, gpu_lock};
use egui_wgpu::{CallbackTrait, wgpu};
use glam::{DVec3, Mat4, Vec2, Vec3};
use planora_render::gpu::{DEPTH_FORMAT, GpuScene, MSAA_SAMPLES, ViewportCallback};
use planora_render::*;

const SIZE: u32 = 64;
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

/// Perspektivische Ansicht 1920×1080 von (0, 0, 10) auf den Ursprung.
fn view(pixels_per_point: f32) -> StrokeView {
    let eye = Vec3::new(0.0, 0.0, 10.0);
    let proj = glam::camera::rh::proj::directx::perspective(
        60f32.to_radians(),
        1920.0 / 1080.0,
        0.1,
        1000.0,
    );
    StrokeView {
        view_proj: proj * glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y),
        size_px: Vec2::new(1920.0, 1080.0),
        depth_bias: STROKE_DEPTH_BIAS,
        pixels_per_point,
        ortho_bias: None,
    }
}

fn segment(a: [f32; 3], b: [f32; 3], width_pt: f32) -> WorldSegment {
    WorldSegment {
        a,
        b,
        color: RED,
        width_pt,
        flags: 0,
    }
}

/// Abstand zweier Ecken in Pixeln.
fn px_distance(v: &StrokeView, p: &StrokeVertex, q: &StrokeVertex) -> f32 {
    let d = Vec2::new(p.ndc[0] - q.ndc[0], p.ndc[1] - q.ndc[1]);
    (d * v.size_px * 0.5).length()
}

#[test]
fn segment_and_uniform_sizes() {
    assert_eq!(std::mem::size_of::<WorldSegment>(), 48);
    // 112 seit TP 8 Etappe 2 Task 8 (`ortho_bias` und Auffüllung auf 16 Byte).
    assert_eq!(std::mem::size_of::<WorldStrokeUniform>(), 112);
}

/// Parallelprojektion (TP 8 Etappe 2 Task 8): Der lineare Tiefenversatz kommt ins Uniform, und
/// der CPU-Spiegel des Shaders zieht die Tiefe genau wie `push_stroke` um `ortho_bias` vor.
#[test]
fn ortho_bias_reaches_uniform_and_shader_mirror() {
    let mut cam = OrbitCamera::default();
    cam.projection = Projection::Orthographic;
    cam.set_viewport(1920.0, 1080.0);
    let bias = ortho_stroke_bias(&cam, STROKE_DEPTH_BIAS).unwrap();
    let v = StrokeView {
        view_proj: cam.view_proj(),
        ortho_bias: Some(bias),
        ..view(1.0)
    };
    let u = WorldStrokeUniform::new(&v, None);
    assert_eq!(u.ortho_bias, bias);
    assert_eq!(WorldStrokeUniform::new(&view(1.0), None).ortho_bias, -1.0);
    let r = cam.right() * 0.2 * cam.distance;
    let (a, b) = (cam.target - r, cam.target + r);
    let q = expand_cpu(&segment(a.to_array(), b.to_array(), 2.0), &u).unwrap();
    let mut cpu = Vec::new();
    push_stroke(&mut cpu, &v, &[a.as_dvec3(), b.as_dvec3()], 2.0, RED, None);
    let unbiased = (cam.view_proj() * a.extend(1.0)).z;
    for (i, j) in [(0, 0), (1, 1), (2, 2), (5, 5)] {
        assert!((q[i].ndc[2] - cpu[j].ndc[2]).abs() < 1e-6);
        assert!(
            (unbiased - q[i].ndc[2] - bias).abs() < 1e-6,
            "{}",
            q[i].ndc[2]
        );
    }
}

#[test]
fn quad_width_and_depth_match_the_cpu_stroke() {
    let v = view(1.0);
    let u = WorldStrokeUniform::new(&v, None);
    let (a, b) = ([-2.0, 0.5, 0.0], [2.0, 1.0, -3.0]);
    let seg = segment(a, b, 3.0);
    let q = expand_cpu(&seg, &u).expect("segment is in front of the camera");
    let expected = 3.0 + 2.0 * STROKE_FEATHER_PX;
    // Ecken 0/1 gehören zu a, 2/5 zu b (Reihenfolge wie beim CPU-Weg).
    for (hi, lo) in [(0, 1), (2, 5)] {
        let w = px_distance(&v, &q[hi], &q[lo]);
        assert!((w - expected).abs() < 1e-3, "quer {w} statt {expected}");
        assert_eq!((q[hi].edge, q[lo].edge), (1.0, -1.0));
    }
    // Tiefe wie die Ecken desselben Endes aus dem CPU-Weg.
    let mut cpu = Vec::new();
    let path = [DVec3::from(Vec3::from(a)), DVec3::from(Vec3::from(b))];
    push_stroke(&mut cpu, &v, &path, 3.0, RED, None);
    assert_eq!(cpu.len(), 6);
    for (i, j) in [(0, 0), (1, 1), (2, 2), (5, 5)] {
        let (z, z_cpu) = (q[i].ndc[2], cpu[j].ndc[2]);
        assert!((z - z_cpu).abs() < 1e-6, "Tiefe {z} statt {z_cpu}");
    }
    // Verlängert um die halbe Breite: Die Mitte der Anfangsecken liegt vor dem CPU-Anfang.
    let mid = |p: &StrokeVertex, r: &StrokeVertex| {
        Vec2::new(p.ndc[0] + r.ndc[0], p.ndc[1] + r.ndc[1]) * 0.5 * v.size_px * 0.5
    };
    let shift = (mid(&q[0], &q[1]) - mid(&cpu[0], &cpu[1])).length();
    assert!((shift - 1.5).abs() < 1e-2, "Verlängerung {shift}");
    assert_eq!(q[0].color, RED);
}

#[test]
fn width_scales_with_pixels_per_point() {
    let v = view(1.5);
    let u = WorldStrokeUniform::new(&v, None);
    let q = expand_cpu(&segment([-2.0, 0.0, 0.0], [2.0, 0.0, 0.0], 2.0), &u).unwrap();
    let w = px_distance(&v, &q[0], &q[1]);
    let expected = 1.5 * 2.0 + 2.0 * STROKE_FEATHER_PX;
    assert!((w - expected).abs() < 1e-3, "quer {w} statt {expected}");
}

#[test]
fn segment_crossing_the_near_plane_is_clipped_not_flipped() {
    let v = view(1.0);
    let u = WorldStrokeUniform::new(&v, None);
    // a vor der Kamera (z = 0), b dahinter (z = 30, Kamera bei z = 10): im Bild läuft die Strecke
    // von a nach rechts. Ohne Kürzen an der Nahebene kehrte sich die Richtung um.
    let front = expand_cpu(&segment([1.0, 0.0, 0.0], [1.0, 0.0, 30.0], 2.0), &u).unwrap();
    assert!(front.iter().all(|p| p.ndc.iter().all(|c| c.is_finite())));
    assert!(front.iter().all(|p| p.ndc[2] <= 1.0));
    let (a_x, b_x) = (front[0].ndc[0], front[2].ndc[0]);
    assert!(b_x > a_x, "Richtung gekehrt: a {a_x}, b {b_x}");
    // Vertauscht: dasselbe Bild, Richtung von a (hinten) nach b (vorn) läuft nach links.
    let back = expand_cpu(&segment([1.0, 0.0, 30.0], [1.0, 0.0, 0.0], 2.0), &u).unwrap();
    assert!(back[2].ndc[0] < back[0].ndc[0]);
    // Das vordere Ende liegt in beiden Fällen am selben Bildpunkt.
    assert!((front[0].ndc[0] - back[2].ndc[0]).abs() < 1e-3);
    // Ganz dahinter: nichts.
    assert!(expand_cpu(&segment([1.0, 0.0, 20.0], [2.0, 0.0, 30.0], 2.0), &u).is_none());
}

#[test]
fn push_path_makes_one_segment_per_leg() {
    let mut s = WorldStrokes::default();
    let p = |x: f64| DVec3::new(x, 0.0, 0.0);
    s.push_path(
        &[p(0.0), p(1.0), p(1.0), p(3.0)],
        2.0,
        RED,
        SEGMENT_KEEP_CUT,
    );
    assert_eq!(s.segments.len(), 2);
    assert_eq!(s.segments[1].a, [1.0, 0.0, 0.0]);
    assert_eq!(s.segments[1].b, [3.0, 0.0, 0.0]);
    assert_eq!(s.segments[1].flags, SEGMENT_KEEP_CUT);
}

// ---- Grafikkarte -----------------------------------------------------------------------------

/// Ansicht ohne Perspektive: Weltpunkte (x, y in −1…1, z in 0…1) sind schon Bildpunkte.
fn flat_view() -> StrokeView {
    StrokeView {
        view_proj: Mat4::IDENTITY,
        size_px: Vec2::splat(SIZE as f32),
        depth_bias: 0.0,
        pixels_per_point: 1.0,
        ortho_bias: None,
    }
}

fn frame(world: Option<WorldStrokeDraw>, strokes: Vec<StrokeVertex>) -> ViewportCallback {
    ViewportCallback {
        moved: None,
        view_proj: Mat4::IDENTITY.to_cols_array_2d(),
        light_dir: [0.0, 0.0, 1.0],
        eye: [0.0, 0.0, 10.0],
        scene: Arc::new(SceneData::default()),
        scene_version: 1,
        grid: Vec::new(),
        canvases: Vec::new(),
        canvas_textures: Vec::new(),
        strokes,
        world_strokes: world,
        slice: None,
        section: None,
        overlay: Default::default(),
        analysis: None,
        style: VisualStyle::default(),
        viewport_px: [SIZE as f32, SIZE as f32],
        pane: 0,
    }
}

fn draw(
    segments: Vec<WorldSegment>,
    version: u64,
    view: &StrokeView,
    cut: Option<(DVec3, DVec3)>,
) -> WorldStrokeDraw {
    WorldStrokeDraw {
        strokes: Arc::new(WorldStrokes { segments, version }),
        uniform: WorldStrokeUniform::new(view, cut),
    }
}

/// Zeichnet ein Bild in ein Rgba8Unorm-Ziel 64×64 (Hintergrund schwarz) und liest die Pixel
/// zeilenweise von oben nach unten zurück. `resources` hält die `GpuScene` über mehrere Bilder.
fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resources: &mut egui_wgpu::CallbackResources,
    cb: &ViewportCallback,
) -> Vec<[u8; 4]> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [SIZE, SIZE],
        pixels_per_point: 1.0,
    };
    let texture = |format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("world stroke test"),
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let color = texture(format, MSAA_SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let resolved = texture(
        format,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        DEPTH_FORMAT,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (color_view, resolved_view, depth_view) = (view(&color), view(&resolved), view(&depth));

    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    let extra = cb.prepare(device, queue, &screen, &mut encoder, resources);
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world stroke test"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: Some(&resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(SIZE as f32));
        let info = egui::PaintCallbackInfo {
            viewport: rect,
            clip_rect: rect,
            pixels_per_point: 1.0,
            screen_size_px: [SIZE, SIZE],
        };
        cb.paint(info, &mut pass.forget_lifetime(), resources);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("world stroke readback"),
        size: u64::from(SIZE * SIZE * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(extra.into_iter().chain([encoder.finish()]));
    readback
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let data = readback.slice(..).get_mapped_range().expect("mapped range");
    data.as_chunks::<4>().0.to_vec()
}

fn at(pixels: &[[u8; 4]], (x, y): (usize, usize)) -> [u8; 4] {
    pixels[y * SIZE as usize + x]
}

fn is_red(p: [u8; 4]) -> bool {
    p[0] >= 150 && p[1] <= 80 && p[2] <= 80
}

fn is_green(p: [u8; 4]) -> bool {
    p[1] >= 150 && p[0] <= 80 && p[2] <= 80
}

fn scene_resources(device: &wgpu::Device) -> egui_wgpu::CallbackResources {
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ));
    resources
}

#[test]
fn cut_plane_discards_only_unflagged_segments() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let mut resources = scene_resources(&device);
    // Zwei waagerechte Strecken über x = 0 (Bildmitte); die untere trägt SEGMENT_KEEP_CUT.
    let cut_me = segment([-0.8, 0.4, 0.5], [0.8, 0.4, 0.5], 4.0);
    let keep_me = WorldSegment {
        color: GREEN,
        flags: SEGMENT_KEEP_CUT,
        ..segment([-0.8, -0.4, 0.5], [0.8, -0.4, 0.5], 4.0)
    };
    // Weggeschnitten wird x > 0.
    let cut = Some((DVec3::ZERO, DVec3::X));
    let cb = frame(
        Some(draw(vec![cut_me, keep_me], 1, &flat_view(), cut)),
        Vec::new(),
    );
    let pixels = render(&device, &queue, &mut resources, &cb);
    // NDC y = ±0,4 liegt in Zeile 19 und 44.
    assert!(
        is_red(at(&pixels, (16, 19))),
        "links oben: {:?}",
        at(&pixels, (16, 19))
    );
    assert!(
        is_green(at(&pixels, (16, 44))),
        "links unten: {:?}",
        at(&pixels, (16, 44))
    );
    assert_eq!(
        at(&pixels, (48, 19))[..3],
        [0, 0, 0],
        "rechts oben bleibt leer"
    );
    assert!(
        is_green(at(&pixels, (48, 44))),
        "rechts unten: {:?}",
        at(&pixels, (48, 44))
    );
}

/// Schlussreview B: Mit `SEGMENT_CUT_BY_A` fällt die ganze Strecke weg, wenn ihr Punkt `a`
/// (Fuß eines Kammzahns) auf der weggeschnittenen Seite liegt; sonst bleibt sie ganz, auch über
/// die Ebene hinaus (mit `SEGMENT_KEEP_CUT`). Zwei Strecken über x = 0, weggeschnitten wird x > 0.
fn foot_cut_segments() -> (WorldSegment, WorldSegment) {
    let flags = SEGMENT_KEEP_CUT | SEGMENT_CUT_BY_A;
    // Oben: Fuß rechts (weggeschnitten), Spitze links.
    let foot_cut = WorldSegment {
        color: GREEN,
        flags,
        ..segment([0.8, 0.4, 0.5], [-0.8, 0.4, 0.5], 4.0)
    };
    // Unten: Fuß links (bleibt), Spitze rechts hinter der Ebene.
    let foot_kept = WorldSegment {
        color: GREEN,
        flags,
        ..segment([-0.8, -0.4, 0.5], [0.8, -0.4, 0.5], 4.0)
    };
    (foot_cut, foot_kept)
}

#[test]
fn cut_by_a_drops_the_whole_segment_on_the_cpu() {
    let (foot_cut, foot_kept) = foot_cut_segments();
    let cut = Some((DVec3::ZERO, DVec3::X));
    let u = WorldStrokeUniform::new(&flat_view(), cut);
    assert!(expand_cpu(&foot_cut, &u).is_none(), "foot on the cut side");
    assert!(
        expand_cpu(&foot_kept, &u).is_some(),
        "foot on the kept side"
    );
    // Ohne Schnitt bleiben beide.
    let whole = WorldStrokeUniform::new(&flat_view(), None);
    assert!(expand_cpu(&foot_cut, &whole).is_some());
    // Ohne das Flag entscheidet `a` nicht.
    let plain = WorldSegment {
        flags: SEGMENT_KEEP_CUT,
        ..foot_cut
    };
    assert!(expand_cpu(&plain, &u).is_some());
}

#[test]
fn cut_by_a_drops_the_whole_segment_on_the_gpu() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let mut resources = scene_resources(&device);
    let (foot_cut, foot_kept) = foot_cut_segments();
    let cut = Some((DVec3::ZERO, DVec3::X));
    let cb = frame(
        Some(draw(vec![foot_cut, foot_kept], 1, &flat_view(), cut)),
        Vec::new(),
    );
    let pixels = render(&device, &queue, &mut resources, &cb);
    // NDC y = ±0,4 liegt in Zeile 19 und 44.
    for x in [16, 48] {
        assert_eq!(
            at(&pixels, (x, 19))[..3],
            [0, 0, 0],
            "foot cut away: the whole segment drops ({x})"
        );
        assert!(
            is_green(at(&pixels, (x, 44))),
            "foot kept: the whole segment stays ({x}): {:?}",
            at(&pixels, (x, 44))
        );
    }
}

#[test]
fn instances_upload_only_on_new_version() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let mut resources = scene_resources(&device);
    let uploads =
        |r: &egui_wgpu::CallbackResources| r.get::<GpuScene>().unwrap().world_stroke_uploads();
    let seg = vec![segment([-0.8, 0.0, 0.5], [0.8, 0.0, 0.5], 4.0)];
    assert_eq!(uploads(&resources), 0);
    let first = frame(Some(draw(seg.clone(), 7, &flat_view(), None)), Vec::new());
    render(&device, &queue, &mut resources, &first);
    assert_eq!(uploads(&resources), 1);
    // Gleiche Version, andere Kamera: kein neuer Upload, das Bild folgt dem neuen Uniform.
    let mut moved = flat_view();
    moved.view_proj = Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0));
    let second = frame(Some(draw(seg.clone(), 7, &moved, None)), Vec::new());
    let pixels = render(&device, &queue, &mut resources, &second);
    assert_eq!(uploads(&resources), 1);
    // y = 0,5 → Zeile 16.
    assert!(is_red(at(&pixels, (32, 16))), "{:?}", at(&pixels, (32, 16)));
    assert_eq!(at(&pixels, (32, 32))[..3], [0, 0, 0]);
    // Neue Version: neu geschrieben.
    let third = frame(Some(draw(seg, 8, &moved, None)), Vec::new());
    render(&device, &queue, &mut resources, &third);
    assert_eq!(uploads(&resources), 2);
}

#[test]
fn shader_line_looks_like_the_cpu_stroke() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let v = flat_view();
    let (a, b) = ([-0.6, -0.3, 0.5], [0.6, 0.5, 0.5]);
    let width = 3.0;
    let mut resources = scene_resources(&device);
    let world = frame(
        Some(draw(vec![segment(a, b, width)], 1, &v, None)),
        Vec::new(),
    );
    let via_shader = render(&device, &queue, &mut resources, &world);
    let mut cpu = Vec::new();
    let path = [DVec3::from(Vec3::from(a)), DVec3::from(Vec3::from(b))];
    push_stroke(&mut cpu, &v, &path, width, RED, None);
    let mut resources = scene_resources(&device);
    let via_cpu = render(&device, &queue, &mut resources, &frame(None, cpu));
    // Mitte der Linie (die Enden unterscheiden sich im Abschluss).
    let mut painted = 0;
    for y in 0..SIZE as usize {
        for x in 20..44 {
            let (p, q) = (at(&via_shader, (x, y)), at(&via_cpu, (x, y)));
            if p[0] > 0 {
                painted += 1;
            }
            for c in 0..3 {
                assert!(
                    p[c].abs_diff(q[c]) <= 4,
                    "Pixel ({x}, {y}): {p:?} gegen {q:?}"
                );
            }
        }
    }
    assert!(painted > 24, "die Linie wurde nicht gezeichnet");
}

#[test]
fn cut_uniform_matches_the_section_plane_of_the_faces() {
    let (o, n) = (DVec3::new(1000.0, 0.0, 0.0), DVec3::X);
    let u = WorldStrokeUniform::new(&flat_view(), Some((o, n)));
    assert_eq!(u.cut, section_plane(o, n));
    assert_eq!(WORLD_CUT_EPS, SLICE_EPS);
    // Ohne Schnitt wird nie etwas verworfen.
    assert_eq!(
        WorldStrokeUniform::new(&flat_view(), None).cut,
        [0.0, 0.0, 0.0, -1.0]
    );
}

#[test]
fn line_exactly_in_the_cut_plane_stays_at_large_coordinates() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let mut resources = scene_resources(&device);
    // Ebene x = 1000 mm; die Linie liegt genau darin (senkrecht im Bild), Weltpunkte um 1 m
    // verschoben: ndc = (x - 1000) / 1000 + ... über die Ansicht, damit sie im Bild bleibt.
    let mut v = flat_view();
    v.view_proj = Mat4::from_cols_array(&[
        0.001, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 1.0,
    ]);
    let seg = segment([1000.0, -0.8, 0.5], [1000.0, 0.8, 0.5], 4.0);
    let cut = Some((DVec3::new(1000.0, 0.0, 0.0), DVec3::X));
    let cb = frame(Some(draw(vec![seg], 1, &v, cut)), Vec::new());
    for _ in 0..3 {
        let pixels = render(&device, &queue, &mut resources, &cb);
        // x = 1000 -> ndc 0 -> Spalte 32.
        for y in [16, 32, 48] {
            assert!(
                is_red(at(&pixels, (32, y))),
                "Zeile {y}: {:?}",
                at(&pixels, (32, y))
            );
        }
    }
}
