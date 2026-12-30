//! Querschnittanalyse (10c), Stencil-Füllung auf der Grafikkarte: Die Szene wird mit `GpuScene`
//! in ein Ziel von 64×64 Pixeln gezeichnet und die Pixel werden gelesen. Geprüft wird, was die
//! CPU-Tests nicht sehen: Innen gefüllt, Hohlräume und Lücken bleiben frei, der Stencil wird je
//! Körper zurückgesetzt, `no_cap` füllt nicht, die Schraffur dunkelt einzelne Pixel ab.
//!
//! Die Tests laufen nur mit Grafikkarte; ohne Adapter scheitern sie, außer `PLANORA_NO_GPU=1`
//! (dann werden sie übersprungen, wie die anderen GPU-Tests).

mod analysis_common;

use analysis_common::{gpu, gpu_lock};
use egui_wgpu::{CallbackTrait, wgpu};
use glam::{DMat4, DVec3, Vec2, Vec3};
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, Solid};
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::gpu::{DEPTH_FORMAT, GpuScene, MSAA_SAMPLES, ViewportCallback};
use planora_render::*;

const SIZE: u32 = 64;
const BLUE: [f32; 4] = [0.1, 0.1, 0.9, 1.0];
const CAP: [f32; 3] = [0.9, 0.1, 0.1];

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn mesh_of(solid: &Solid) -> Mesh {
    tessellate(solid, &TessellationOptions::default()).unwrap()
}

/// Quader mit der Größe `size`, dessen kleinste Ecke bei `at` liegt.
fn block(size: DVec3, at: DVec3) -> Solid {
    let solid = k().make_box(size).unwrap();
    k().transform(&solid, &DMat4::from_translation(at)).unwrap()
}

fn bounds_of(meshes: &[&Mesh]) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for p in meshes.iter().flat_map(|m| &m.positions) {
        lo = lo.min(p.as_vec3());
        hi = hi.max(p.as_vec3());
    }
    (lo, hi)
}

fn blue() -> BodyStyle {
    BodyStyle::layered(None, Some((BLUE, 0.4)), Vec::new())
}

fn red(p: [u8; 4]) -> bool {
    p[0] >= 150 && p[1] <= 80 && p[2] <= 80
}

/// Die Kamera blickt von +Z auf die Körper (Oben = +Y, rechts = +X).
fn camera(meshes: &[&Mesh]) -> OrbitCamera {
    let mut cam = OrbitCamera::default();
    cam.set_viewport(SIZE as f32, SIZE as f32);
    cam.look_along(Vec3::Z, Vec3::Y);
    let (lo, hi) = bounds_of(meshes);
    cam.frame_bounds(lo, hi);
    cam
}

/// Bildpunkt (x, y) von Weltpunkt `p`.
fn pixel_of(cam: &OrbitCamera, p: Vec3) -> (usize, usize) {
    let s = cam.project(p, Vec2::splat(SIZE as f32)).unwrap();
    (s.x as usize, s.y as usize)
}

/// Zeichnet die Szene mit `GpuScene` in ein Rgba8Unorm-Ziel 64×64 mit Tiefe/Stencil
/// `DEPTH_FORMAT` (Stencil auf 0 geleert, Hintergrund schwarz) und liest die Pixel zurück.
/// Zeile für Zeile von oben nach unten.
fn render(device: &wgpu::Device, queue: &wgpu::Queue, cb: &ViewportCallback) -> Vec<[u8; 4]> {
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ));
    render_in(device, queue, cb, &mut resources)
}

/// Wie [`render`], aber mit den schon angelegten Ressourcen (`GpuScene` darin) des Aufrufers.
fn render_in(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    cb: &ViewportCallback,
    resources: &mut egui_wgpu::CallbackResources,
) -> Vec<[u8; 4]> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [SIZE, SIZE],
        pixels_per_point: 1.0,
    };
    let texture = |label: &str, format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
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
    let color = texture(
        "cap color",
        format,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let resolved = texture(
        "cap resolved",
        format,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        "cap depth",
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
            label: Some("cap test"),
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
        label: Some("cap readback"),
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

/// Ein Bild mit den Körpern `solids` (alle blau, außer `styles` setzt etwas anderes), der
/// Schnittebene durch `origin` mit der ausgeblendeten Seite `normal`, ohne oder mit Schraffur.
fn frame(
    meshes: &[&Mesh],
    styles: &[BodyStyle],
    cam: &OrbitCamera,
    origin: DVec3,
    normal: DVec3,
    hatch: bool,
) -> ViewportCallback {
    let scene = build_scene_styled(meshes, &Highlight::default(), &[], styles, &Palette::dark());
    ViewportCallback {
        moved: None,
        view_proj: cam.view_proj().to_cols_array_2d(),
        light_dir: cam.light_dir().to_array(),
        eye: cam.eye().to_array(),
        scene: std::sync::Arc::new(scene),
        scene_version: 1,
        grid: Vec::new(),
        canvases: Vec::new(),
        canvas_textures: Vec::new(),
        strokes: Vec::new(),
        world_strokes: None,
        slice: None,
        section: Some(SectionDraw {
            plane: section_plane(origin, normal),
            origin,
            fill: SectionFill::Custom(CAP),
            hatch,
        }),
        overlay: Default::default(),
        analysis: None,
        style: VisualStyle::default(),
        viewport_px: [SIZE as f32, SIZE as f32],
        pane: 0,
    }
}

fn at(pixels: &[[u8; 4]], (x, y): (usize, usize)) -> [u8; 4] {
    pixels[y * SIZE as usize + x]
}

#[test]
fn box_cut_shows_cap_color_inside_and_background_outside() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let cb = frame(
        &[&mesh],
        &[blue()],
        &cam,
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        false,
    );
    let pixels = render(&device, &queue, &cb);
    let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
    assert!(
        red(centre),
        "image centre must show the section colour: {centre:?}"
    );
    assert_eq!(at(&pixels, (1, 1)), [0, 0, 0, 255], "background outside");
}

#[test]
fn hollow_body_leaves_the_hole_unfilled() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let outer = block(DVec3::new(10.0, 10.0, 4.0), DVec3::new(-5.0, -5.0, 0.0));
    let hole = block(DVec3::new(4.0, 4.0, 10.0), DVec3::new(-2.0, -2.0, -3.0));
    let solid = k().boolean(&outer, &hole, BoolOp::Difference).unwrap();
    let mesh = mesh_of(&solid);
    let cam = camera(&[&mesh]);
    let cb = frame(
        &[&mesh],
        &[blue()],
        &cam,
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        false,
    );
    let pixels = render(&device, &queue, &cb);
    let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
    assert!(!red(centre), "hole stays empty: {centre:?}");
    let wall = at(&pixels, pixel_of(&cam, Vec3::new(3.5, 0.0, 2.0)));
    assert!(red(wall), "wall is filled: {wall:?}");
}

#[test]
fn two_bodies_get_independent_stencil_passes() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let a = mesh_of(&block(DVec3::new(2.0, 2.0, 4.0), DVec3::ZERO));
    let b = mesh_of(&block(DVec3::new(2.0, 2.0, 4.0), DVec3::new(4.0, 0.0, 0.0)));
    let cam = camera(&[&a, &b]);
    let cb = frame(
        &[&a, &b],
        &[blue(), blue()],
        &cam,
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        false,
    );
    let pixels = render(&device, &queue, &cb);
    for (name, p) in [
        ("a", Vec3::new(1.0, 1.0, 2.0)),
        ("b", Vec3::new(5.0, 1.0, 2.0)),
    ] {
        let got = at(&pixels, pixel_of(&cam, p));
        assert!(red(got), "centre of {name} is filled: {got:?}");
    }
    let gap = at(&pixels, pixel_of(&cam, Vec3::new(3.0, 1.0, 2.0)));
    assert!(!red(gap), "gap stays empty: {gap:?}");
}

#[test]
fn no_cap_body_shows_no_fill() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let style = BodyStyle {
        no_cap: true,
        ..blue()
    };
    let cb = frame(
        &[&mesh],
        &[style],
        &cam,
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        false,
    );
    let pixels = render(&device, &queue, &cb);
    let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
    assert!(!red(centre), "no section colour without fill: {centre:?}");
}

#[test]
fn hatch_darkens_some_cap_pixels() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let cb = frame(
        &[&mesh],
        &[blue()],
        &cam,
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        true,
    );
    let pixels = render(&device, &queue, &cb);
    // Zeile 32, innerhalb des Quaders (zwei Pixel Abstand zum Rand).
    let row = 32;
    let (x0, _) = pixel_of(&cam, Vec3::new(0.0, 1.5, 2.0));
    let (x1, _) = pixel_of(&cam, Vec3::new(2.0, 1.5, 2.0));
    let reds: Vec<u8> = (x0 + 2..x1 - 2)
        .map(|x| pixels[row * SIZE as usize + x])
        .filter(|&p| red(p))
        .map(|p| p[0])
        .collect();
    let bright = reds.iter().copied().max().expect("red pixels in row 32");
    let light = reds.iter().filter(|&&r| r >= bright - 3).count();
    let dark = reds
        .iter()
        .filter(|&&r| {
            let f = f32::from(r) / f32::from(bright);
            (0.6..=0.8).contains(&f)
        })
        .count();
    assert!(light > 0, "bright pixels missing: {reds:?}");
    assert!(dark > 0, "darkened pixels missing: {reds:?}");
}

/// Task 12 (N9): Ohne Schnitt und Analyse zeichnet schon das erste Bild die Körper, ohne die
/// späten Pipelines zu bauen; das erste Bild mit Schnitt baut sie und füllt die Kappe.
#[test]
fn first_frame_draws_bodies_before_the_late_pipelines_exist() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        &device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ));
    let lazy = |resources: &egui_wgpu::CallbackResources| {
        resources
            .get::<GpuScene>()
            .expect("scene")
            .has_cap_pipelines()
    };
    let z2 = DVec3::new(0.0, 0.0, 2.0);
    let mut plain = frame(&[&mesh], &[blue()], &cam, z2, DVec3::Z, false);
    plain.section = None;
    let pixels = render_in(&device, &queue, &plain, &mut resources);
    let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
    assert!(
        centre != [0, 0, 0, 255] && !red(centre) && centre[2] > centre[0],
        "the body must be drawn in the first frame: {centre:?}"
    );
    assert!(
        !lazy(&resources),
        "a frame without section builds no cap pipelines"
    );
    let cut = frame(&[&mesh], &[blue()], &cam, z2, DVec3::Z, false);
    let pixels = render_in(&device, &queue, &cut, &mut resources);
    assert!(
        lazy(&resources),
        "the first section frame builds the cap pipelines"
    );
    assert!(
        red(at(&pixels, (SIZE as usize / 2, SIZE as usize / 2))),
        "the cap must be filled in that very frame"
    );
}

/// Task 12 Fix 1: Wartet die Analyse auf ihre Pipeline, zeichnet das Bild die Körper trotzdem
/// ganz mit der normalen Flächen-Pipeline und blockiert nicht.
#[test]
fn bodies_are_drawn_while_the_analysis_pipeline_is_missing() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _serial = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new_cached(
        &device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
        None,
    ));
    let mut cb = frame(&[&mesh], &[blue()], &cam, DVec3::ZERO, DVec3::Z, false);
    cb.section = None;
    cb.analysis = Some(planora_render::gpu::AnalysisDraw {
        data: std::sync::Arc::new(Default::default()),
        geometry_version: 1,
        look_version: 1,
        params: vec![bytemuck::Zeroable::zeroed()],
        access: None,
    });
    let pixels = render_in(&device, &queue, &cb, &mut resources);
    let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
    assert!(
        centre != [0, 0, 0, 255] && centre[2] > centre[0],
        "the body must be drawn while the analysis waits: {centre:?}"
    );
    assert!(planora_render::gpu::analysis_pipeline_waiting());
}

/// Eine stark verkleinerte Leinwand mittelt ihre Bildpunkte: Feine Linien (jede achte Spalte schwarz)
/// geben ein gleichmäßiges Grau statt eines Musters aus zufällig getroffenen Spalten.
#[test]
fn a_shrunk_canvas_averages_fine_lines() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let mut cb = frame(&[&mesh], &[blue()], &cam, DVec3::ZERO, DVec3::Z, false);
    const EDGE: u32 = 1024;
    let texels: Vec<u8> = (0..EDGE * EDGE)
        .flat_map(|i| {
            let v = if (i % EDGE).is_multiple_of(8) { 0 } else { 255 };
            [v, v, v, 255]
        })
        .collect();
    cb.canvas_textures = vec![CanvasTexture {
        key: 1,
        width: EDGE,
        height: EDGE,
        rgba: texels.into(),
    }];
    let (l, r, b, t) = (-1.0, 3.0, -0.5, 3.5);
    cb.canvases = vec![CanvasDraw {
        key: 1,
        corners: [[l, t, 4.5], [r, t, 4.5], [r, b, 4.5], [l, b, 4.5]],
        opacity: 1.0,
        display_through: true,
    }];
    let pixels = render(&device, &queue, &cb);
    let (x0, y0) = pixel_of(&cam, Vec3::new(0.0, 2.5, 4.5));
    let (x1, y1) = pixel_of(&cam, Vec3::new(2.0, 0.5, 4.5));
    assert!(x1 > x0 + 8 && y1 > y0 + 8, "{x0} {y0} {x1} {y1}");
    for y in y0..y1 {
        for x in x0..x1 {
            let got = at(&pixels, (x, y))[0];
            assert!((215..=231).contains(&got), "({x}, {y}): {got}");
        }
    }
}

/// Scheitern die Pipelines der Deckflächen in der Grafikkarte, bleibt das Bild ohne Deckfläche
/// stehen, statt das Programm abzubrechen; auch die Darstellungsstile fallen auf die Vorgabe zurück.
#[test]
fn failed_late_pipelines_leave_the_picture_without_cap() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(2.0, 3.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let mut cb = frame(
        &[&mesh],
        &[blue()],
        &cam,
        DVec3::new(0.0, 0.0, 2.0),
        DVec3::Z,
        false,
    );
    cb.style = VisualStyle::Wireframe;
    let mut scene = GpuScene::new(&device, wgpu::TextureFormat::Rgba8Unorm, false);
    scene.break_late_pipelines_for_tests();
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(scene);
    for _ in 0..2 {
        let pixels = render_in(&device, &queue, &cb, &mut resources);
        let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
        assert!(!red(centre), "no section colour: {centre:?}");
        assert_ne!(centre, [0, 0, 0, 255], "the body is still drawn");
    }
    assert!(!resources.get::<GpuScene>().unwrap().has_cap_pipelines());
}

/// Bild mit Slice statt Querschnitt: Ebene durch `origin`, weggeschnitten wird die Seite `normal`.
fn slice_frame(
    mesh: &Mesh,
    cam: &OrbitCamera,
    origin: DVec3,
    normal: DVec3,
    hatch: bool,
) -> ViewportCallback {
    let mut cb = frame(&[mesh], &[blue()], cam, origin, normal, hatch);
    cb.section = None;
    cb.slice = Some(SectionDraw {
        plane: slice_plane(origin, normal),
        origin,
        fill: SectionFill::Custom(SLICE_FILL),
        hatch,
    });
    cb
}

fn beige(p: [u8; 4]) -> bool {
    p[0] >= 235 && p[1] >= 225 && (170..=215).contains(&p[2])
}

#[test]
fn slice_fills_the_cut_and_leaves_holes_open() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let outer = block(DVec3::new(10.0, 10.0, 4.0), DVec3::new(-5.0, -5.0, 0.0));
    let hole = block(DVec3::new(4.0, 4.0, 10.0), DVec3::new(-2.0, -2.0, -3.0));
    let solid = k().boolean(&outer, &hole, BoolOp::Difference).unwrap();
    let mesh = mesh_of(&solid);
    let cam = camera(&[&mesh]);
    let mid = DVec3::new(0.0, 0.0, 2.0);
    let wall_px = pixel_of(&cam, Vec3::new(3.5, 0.0, 2.0));
    let pixels = render(
        &device,
        &queue,
        &slice_frame(&mesh, &cam, mid, DVec3::Z, false),
    );
    let wall = at(&pixels, wall_px);
    assert!(beige(wall), "Schnittfläche gefüllt: {wall:?}");
    let centre = at(&pixels, (SIZE as usize / 2, SIZE as usize / 2));
    assert_eq!(centre, [0, 0, 0, 255], "Loch bleibt frei");
    // Blick von der stehenden Seite: Die Deckfläche des Körpers verdeckt den Schnitt.
    let pixels = render(
        &device,
        &queue,
        &slice_frame(&mesh, &cam, mid, -DVec3::Z, false),
    );
    let wall = at(&pixels, wall_px);
    assert!(!beige(wall), "Schnitt liegt hinter dem Körper: {wall:?}");
}

#[test]
fn slice_hatch_is_black() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&k().make_box(DVec3::new(4.0, 4.0, 4.0)).unwrap());
    let cam = camera(&[&mesh]);
    let mid = DVec3::new(0.0, 0.0, 2.0);
    let pixels = render(
        &device,
        &queue,
        &slice_frame(&mesh, &cam, mid, DVec3::Z, true),
    );
    let c = SIZE as usize / 2;
    let row: Vec<_> = (c - 8..c + 8).map(|x| at(&pixels, (x, c))).collect();
    let dark = row.iter().filter(|p| p[0] < 40 && p[1] < 40 && p[2] < 40);
    assert_eq!(dark.count(), 2, "zwei Linien auf 16 Bildpunkten: {row:?}");
    assert!(row.iter().filter(|p| beige(**p)).count() >= 12, "{row:?}");
}

#[test]
fn slice_and_section_fill_together() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = mesh_of(&block(DVec3::splat(10.0), DVec3::splat(-5.0)));
    let mut cam = OrbitCamera::default();
    cam.set_viewport(SIZE as f32, SIZE as f32);
    cam.look_along(Vec3::new(1.0, 0.0, 1.0).normalize(), Vec3::Y);
    cam.frame_bounds(Vec3::splat(-5.0), Vec3::splat(5.0));
    // Slice nimmt z > 0 weg, der Querschnitt x > 0: Beide Schnittflächen enden an der anderen.
    let mut cb = slice_frame(&mesh, &cam, DVec3::ZERO, DVec3::Z, false);
    cb.section = Some(SectionDraw {
        plane: section_plane(DVec3::ZERO, DVec3::X),
        origin: DVec3::ZERO,
        fill: SectionFill::Custom(CAP),
        hatch: false,
    });
    let pixels = render(&device, &queue, &cb);
    let on_slice = at(&pixels, pixel_of(&cam, Vec3::new(-2.0, 0.0, 0.0)));
    assert!(beige(on_slice), "Fläche von Slice: {on_slice:?}");
    let on_section = at(&pixels, pixel_of(&cam, Vec3::new(0.0, 0.0, -2.0)));
    assert!(red(on_section), "Fläche des Querschnitts: {on_section:?}");
    // Genau von oben: Neben dem Querschnitt (x > 0) ist auch die Schnittfläche von Slice weg.
    let top = camera(&[&mesh]);
    cb.view_proj = top.view_proj().to_cols_array_2d();
    let pixels = render(&device, &queue, &cb);
    let left = at(&pixels, pixel_of(&top, Vec3::new(-2.0, 0.0, 0.0)));
    assert!(beige(left), "Fläche von Slice: {left:?}");
    let right = at(&pixels, pixel_of(&top, Vec3::new(3.0, 0.0, 0.0)));
    assert_eq!(right, [0, 0, 0, 255], "vom Querschnitt weggenommen");
}
