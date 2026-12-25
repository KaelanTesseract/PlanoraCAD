//! Mehrere Ansichtsfenster (TP 8 E2, Task 19, Spec §5.8): Zwei Callbacks mit verschiedenen
//! Kameras zeichnen in ein gemeinsames Ziel von 128×64 Pixeln, links Fenster 0, rechts Fenster 1.
//! Wie in egui laufen erst beide `prepare`, dann beide `paint`. Jedes Fenster muss seine eigene
//! Kamera behalten; die Szene wird je `scene_version` nur einmal hochgeladen.
//!
//! Die Tests laufen nur mit Grafikkarte; ohne Adapter scheitern sie, außer `PLANORA_NO_GPU=1`
//! (dann werden sie übersprungen, wie die anderen GPU-Tests).

mod analysis_common;

use analysis_common::{gpu, gpu_lock};
use egui_wgpu::{CallbackTrait, wgpu};
use glam::{DVec3, Vec2, Vec3};
use planora_kernel::{AnalyticKernel, Kernel};
use planora_mesh::{Mesh, TessellationOptions, tessellate};
use planora_render::gpu::{DEPTH_FORMAT, GpuScene, MSAA_SAMPLES, ViewportCallback};
use planora_render::*;

/// Kante eines Fensters in Pixeln; das Ziel ist zwei Fenster breit.
const PANE: u32 = 64;
const WIDTH: u32 = 2 * PANE;
const BLUE: [f32; 4] = [0.1, 0.1, 0.9, 1.0];
const BACKGROUND: [u8; 4] = [0, 0, 0, 255];

/// Hoher, flacher Quader: x 0..2, y 0..1, z 0..4. Von vorn hoch, von oben flach.
fn tall_box() -> Mesh {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::new(2.0, 1.0, 4.0))
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

/// Kamera eines Fensters von 64×64, die den Quader füllt.
fn camera(to_camera: Vec3, up: Vec3) -> OrbitCamera {
    let mut cam = OrbitCamera::default();
    cam.set_viewport(PANE as f32, PANE as f32);
    cam.look_along(to_camera, up);
    cam.frame_bounds(Vec3::ZERO, Vec3::new(2.0, 1.0, 4.0));
    cam
}

/// Vorn (Blick aus −Y, Oben = +Z) und Oben (Blick aus +Z, Oben = +Y) wie in Fusion.
fn front() -> OrbitCamera {
    camera(-Vec3::Y, Vec3::Z)
}

fn top() -> OrbitCamera {
    camera(Vec3::Z, Vec3::Y)
}

/// Bildpunkt im Fenster (0..64) von Weltpunkt `p`.
fn pixel_of(cam: &OrbitCamera, p: Vec3) -> (usize, usize) {
    let s = cam.project(p, Vec2::splat(PANE as f32)).unwrap();
    (s.x as usize, s.y as usize)
}

/// Bild des Fensters `pane` mit der Kamera `cam` und der Szene `scene` (Stand `version`).
fn frame(
    pane: usize,
    cam: &OrbitCamera,
    scene: &std::sync::Arc<SceneData>,
    version: u64,
) -> ViewportCallback {
    ViewportCallback {
        moved: None,
        view_proj: cam.view_proj().to_cols_array_2d(),
        light_dir: cam.light_dir().to_array(),
        eye: cam.eye().to_array(),
        scene: scene.clone(),
        scene_version: version,
        grid: Vec::new(),
        canvases: Vec::new(),
        canvas_textures: Vec::new(),
        strokes: Vec::new(),
        world_strokes: None,
        slice: None,
        section: None,
        overlay: Default::default(),
        analysis: None,
        style: VisualStyle::default(),
        viewport_px: [PANE as f32, PANE as f32],
        pane,
    }
}

fn scene_of(mesh: &Mesh) -> std::sync::Arc<SceneData> {
    let style = BodyStyle::layered(None, Some((BLUE, 0.4)), Vec::new());
    std::sync::Arc::new(build_scene_styled(
        &[mesh],
        &Highlight::default(),
        &[],
        &[style],
        &Palette::dark(),
    ))
}

/// Zeichnet die Callbacks `cbs` nebeneinander (Callback `i` in die Spalte `i`, je 64 Pixel)
/// in ein Rgba8Unorm-Ziel 128×64: erst alle `prepare`, dann alle `paint`, wie egui es tut.
/// Liefert die Pixel Zeile für Zeile von oben nach unten.
fn render_panes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    cbs: &[ViewportCallback],
    resources: &mut egui_wgpu::CallbackResources,
) -> Vec<[u8; 4]> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [WIDTH, PANE],
        pixels_per_point: 1.0,
    };
    let texture = |label: &str, format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: WIDTH,
                height: PANE,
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
        "panes color",
        format,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let resolved = texture(
        "panes resolved",
        format,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        "panes depth",
        DEPTH_FORMAT,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (color_view, resolved_view, depth_view) = (view(&color), view(&resolved), view(&depth));

    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    // Alle `prepare` vor allen `paint`.
    let mut extra = Vec::new();
    for cb in cbs {
        extra.extend(cb.prepare(device, queue, &screen, &mut encoder, resources));
    }
    {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("panes test"),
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
            })
            .forget_lifetime();
        for (i, cb) in cbs.iter().enumerate() {
            // Wie egui: Sicht- und Scherenrechteck auf das Fenster setzen.
            let x = i as u32 * PANE;
            pass.set_viewport(x as f32, 0.0, PANE as f32, PANE as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, 0, PANE, PANE);
            let rect = egui::Rect::from_min_size(
                egui::pos2(x as f32, 0.0),
                egui::Vec2::splat(PANE as f32),
            );
            let info = egui::PaintCallbackInfo {
                viewport: rect,
                clip_rect: rect,
                pixels_per_point: 1.0,
                screen_size_px: [WIDTH, PANE],
            };
            cb.paint(info, &mut pass, resources);
        }
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("panes readback"),
        size: u64::from(WIDTH * PANE * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: Some(PANE),
            },
        },
        wgpu::Extent3d {
            width: WIDTH,
            height: PANE,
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

/// Pixel (x, y) im Fenster `pane`.
fn at(pixels: &[[u8; 4]], pane: usize, (x, y): (usize, usize)) -> [u8; 4] {
    pixels[y * WIDTH as usize + pane * PANE as usize + x]
}

fn new_resources(device: &wgpu::Device) -> egui_wgpu::CallbackResources {
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ));
    resources
}

#[test]
fn two_panes_keep_own_camera() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = tall_box();
    let scene = scene_of(&mesh);
    let (front, top) = (front(), top());
    // Oberes Stück des Quaders: von vorn nahe dem oberen Bildrand, von oben in der Mitte.
    let high = Vec3::new(1.0, 0.5, 3.7);
    let probe = pixel_of(&front, high);
    // Im Bild von oben ist der Quader nur 1 hoch: Die Probe liegt dort sicher über ihm.
    let top_edge = pixel_of(&top, Vec3::new(1.0, 1.0, 4.0)).1;
    assert!(
        probe.1 + 4 < top_edge,
        "probe {probe:?} must lie above the box seen from the top (edge row {top_edge})"
    );
    let centre = (PANE as usize / 2, PANE as usize / 2);

    let mut resources = new_resources(&device);
    let pixels = render_panes(
        &device,
        &queue,
        &[frame(0, &front, &scene, 1), frame(1, &top, &scene, 1)],
        &mut resources,
    );
    // Links von vorn: die Probe trifft den hohen Quader.
    assert_ne!(
        at(&pixels, 0, probe),
        BACKGROUND,
        "left pane (front) must show the top of the tall box at {probe:?}"
    );
    assert_ne!(at(&pixels, 0, centre), BACKGROUND, "left pane centre");
    // Rechts von oben: derselbe Bildpunkt ist Hintergrund, die Mitte Körper.
    assert_eq!(
        at(&pixels, 1, probe),
        BACKGROUND,
        "right pane (top) must show background at {probe:?}"
    );
    assert_ne!(at(&pixels, 1, centre), BACKGROUND, "right pane centre");
}

#[test]
fn scene_uploaded_once_per_version() {
    let Some((_, device, queue)) = gpu() else {
        return;
    };
    let _g = gpu_lock();
    let mesh = tall_box();
    let scene = scene_of(&mesh);
    let (front, top) = (front(), top());
    let uploads = |r: &egui_wgpu::CallbackResources| r.get::<GpuScene>().unwrap().upload_count();
    let mut resources = new_resources(&device);
    assert_eq!(uploads(&resources), 0);
    // Fenster 1 kommt zuerst: die Szene wird trotzdem nur einmal hochgeladen.
    render_panes(
        &device,
        &queue,
        &[frame(1, &top, &scene, 1), frame(0, &front, &scene, 1)],
        &mut resources,
    );
    assert_eq!(uploads(&resources), 1, "two panes, one scene version");
    // Nächstes Bild, gleicher Stand: nichts Neues.
    render_panes(
        &device,
        &queue,
        &[frame(0, &front, &scene, 1), frame(1, &top, &scene, 1)],
        &mut resources,
    );
    assert_eq!(uploads(&resources), 1, "same version, next frame");
    // Neuer Stand: genau einmal neu, gleich welches Fenster zuerst kommt.
    render_panes(
        &device,
        &queue,
        &[frame(1, &top, &scene, 2), frame(0, &front, &scene, 2)],
        &mut resources,
    );
    assert_eq!(uploads(&resources), 2, "new version, uploaded once");
}
