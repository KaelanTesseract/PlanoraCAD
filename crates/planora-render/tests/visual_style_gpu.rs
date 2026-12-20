//! Darstellungsstile (TP 8 E2, Spec §5.6) auf der Grafikkarte: Ein Würfel wird schräg von
//! vorn-oben mit `GpuScene` in ein Ziel von 64×64 Pixeln gezeichnet (Fläche blau, Kanten
//! schwarz, Hintergrund weiß) und die Pixel werden gelesen. Geprüft werden eine Flächenstelle,
//! eine sichtbare Kante und eine Pixelreihe entlang einer verdeckten hinteren Kante, die keine
//! sichtbare Kante kreuzt.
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

const SIZE: u32 = 64;
const BLUE: [f32; 4] = [0.1, 0.1, 0.9, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// Eine schwarze 1-px-Linie auf Weiß: mit MSAA deckt sie oft nur die Hälfte eines Pixels (Grau
/// 127), darum gilt als Linie, was deutlich unter Weiß (765) bleibt.
const LINE_SUM: i32 = 3 * 200;

/// Würfel mit Kantenlänge 2, kleinste Ecke im Ursprung.
fn cube() -> Mesh {
    let solid = AnalyticKernel::default()
        .make_box(DVec3::splat(2.0))
        .unwrap();
    tessellate(&solid, &TessellationOptions::default()).unwrap()
}

fn bounds(mesh: &Mesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::MAX);
    let mut hi = Vec3::splat(f32::MIN);
    for p in &mesh.positions {
        lo = lo.min(p.as_vec3());
        hi = hi.max(p.as_vec3());
    }
    (lo, hi)
}

/// Blick schräg von vorn-oben (+X, −Y, +Z); die hintere untere linke Ecke ist verdeckt.
fn camera(mesh: &Mesh) -> OrbitCamera {
    let mut cam = OrbitCamera::default();
    cam.set_viewport(SIZE as f32, SIZE as f32);
    cam.look_along(Vec3::new(1.0, -1.2, 0.9), Vec3::Z);
    let (lo, hi) = bounds(mesh);
    cam.frame_bounds(lo, hi);
    cam
}

/// Prüfstellen in Weltkoordinaten.
struct Probes {
    /// Mitte der Oberseite (sichtbare Fläche, fern aller Kanten).
    face: Vec3,
    /// Die drei verdeckten Kanten an der hinteren unteren linken Ecke.
    hidden: Vec<(Vec3, Vec3)>,
    /// Die neun sichtbaren Kanten.
    visible: Vec<(Vec3, Vec3)>,
    /// Sichtbare Kante von der vorderen oberen Ecke nach unten.
    front: (Vec3, Vec3),
}

fn probes(mesh: &Mesh) -> Probes {
    let (lo, hi) = bounds(mesh);
    let corner = |i: usize| {
        Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    };
    // Ecke 2 = (lo.x, hi.y, lo.z) liegt dem Auge am fernsten.
    let (mut hidden, mut visible) = (Vec::new(), Vec::new());
    for i in 0..8usize {
        for bit in [1usize, 2, 4] {
            let j = i | bit;
            if j != i {
                let edge = (corner(i), corner(j));
                if i == 2 || j == 2 {
                    hidden.push(edge);
                } else {
                    visible.push(edge);
                }
            }
        }
    }
    Probes {
        face: Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, hi.z),
        hidden,
        visible,
        front: (Vec3::new(hi.x, lo.y, hi.z), Vec3::new(hi.x, lo.y, lo.z)),
    }
}

fn pixel_of(cam: &OrbitCamera, p: Vec3) -> (usize, usize) {
    let s = cam.project(p, Vec2::splat(SIZE as f32)).unwrap();
    (s.x as usize, s.y as usize)
}

/// Zeichnet den Würfel im Stil `style` und liest die Pixel zurück (Zeilen von oben).
fn render(style: VisualStyle) -> Option<(Vec<[u8; 4]>, OrbitCamera, Probes)> {
    let (_, device, queue) = gpu()?;
    let _g = gpu_lock();
    let mesh = cube();
    let cam = camera(&mesh);
    let palette = Palette {
        face_base: BLUE,
        edge_base: BLACK,
        ..Palette::light()
    };
    let scene = build_scene(&[&mesh], &Highlight::default(), &palette);
    let cb = ViewportCallback {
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
        section: None,
        overlay: Default::default(),
        analysis: None,
        style,
        viewport_px: [SIZE as f32, SIZE as f32],
    };
    let pixels = draw(&device, &queue, &cb);
    let probes = probes(&mesh);
    Some((pixels, cam, probes))
}

/// Zeichnet `cb` in ein Rgba8Unorm-Ziel 64×64 mit MSAA wie das Programm, weißer Hintergrund.
fn draw(device: &wgpu::Device, queue: &wgpu::Queue, cb: &ViewportCallback) -> Vec<[u8; 4]> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(device, format, false));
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
        "style color",
        format,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let resolved = texture(
        "style resolved",
        format,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        "style depth",
        DEPTH_FORMAT,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (color_view, resolved_view, depth_view) = (view(&color), view(&resolved), view(&depth));

    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    let extra = cb.prepare(device, queue, &screen, &mut encoder, &mut resources);
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("style test"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                depth_slice: None,
                resolve_target: Some(&resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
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
        cb.paint(info, &mut pass.forget_lifetime(), &resources);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("style readback"),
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

/// Helligkeit als Summe der Farbkanäle (0..765).
fn sum(p: [u8; 4]) -> i32 {
    i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2])
}

/// Dunkelstes Pixel der 3×3-Nachbarschaft: eine 1-px-Linie trifft mit MSAA nicht jedes Pixel
/// voll, liegt aber stets in dieser Nachbarschaft.
fn darkest(pixels: &[[u8; 4]], (x, y): (usize, usize)) -> [u8; 4] {
    let mut best = at(pixels, (x, y));
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let q = (
                (x as i32 + dx).clamp(0, SIZE as i32 - 1) as usize,
                (y as i32 + dy).clamp(0, SIZE as i32 - 1) as usize,
            );
            let p = at(pixels, q);
            if sum(p) < sum(best) {
                best = p;
            }
        }
    }
    best
}

/// Blau wie die Fläche (beleuchtet): Blau deutlich über Rot und Grün.
fn is_blue(p: [u8; 4]) -> bool {
    p[2] >= 100
        && i32::from(p[2]) >= i32::from(p[0]) + 60
        && i32::from(p[2]) >= i32::from(p[1]) + 60
}

fn is_white(p: [u8; 4]) -> bool {
    p[0] >= 240 && p[1] >= 240 && p[2] >= 240
}

/// Pixelstellen entlang der Mitte der verdeckten Kante (20 % bis 80 %, je etwa ein Pixel).
fn hidden_samples(cam: &OrbitCamera, probes: &Probes) -> Vec<(usize, usize)> {
    let screen = |p: Vec3| cam.project(p, Vec2::splat(SIZE as f32)).unwrap();
    let visible: Vec<(Vec2, Vec2)> = probes
        .visible
        .iter()
        .map(|&(a, b)| (screen(a), screen(b)))
        .collect();
    // Abstand zur nächsten sichtbaren Kante im Bild.
    let clearance = |q: Vec2| {
        visible
            .iter()
            .map(|&(a, b)| {
                let d = b - a;
                let t = ((q - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
                q.distance(a + d * t)
            })
            .fold(f32::MAX, f32::min)
    };
    // Die verdeckte Kante mit den meisten Stellen fern aller sichtbaren Kanten.
    let samples = probes
        .hidden
        .iter()
        .map(|&(a, b)| {
            let len = screen(a).distance(screen(b)).ceil() as usize;
            (0..=len)
                .map(|i| a.lerp(b, i as f32 / len.max(1) as f32))
                .map(screen)
                .filter(|&q| clearance(q) >= 3.0)
                .map(|q| (q.x as usize, q.y as usize))
                .collect::<Vec<_>>()
        })
        .max_by_key(Vec::len)
        .unwrap();
    assert!(
        samples.len() >= 12,
        "hidden edge too short on screen: {} px",
        samples.len()
    );
    samples
}

fn visible_mid(cam: &OrbitCamera, probes: &Probes) -> (usize, usize) {
    let (a, b) = probes.front;
    pixel_of(cam, a.lerp(b, 0.5))
}

/// Die Stichproben der verdeckten Kante: (Mitte, dunkelstes 3×3) je Stelle.
fn along_hidden(pixels: &[[u8; 4]], cam: &OrbitCamera, probes: &Probes) -> Vec<([u8; 4], [u8; 4])> {
    hidden_samples(cam, probes)
        .into_iter()
        .map(|q| (at(pixels, q), darkest(pixels, q)))
        .collect()
}

#[test]
fn default_style_is_shaded_visible_edges() {
    assert_eq!(VisualStyle::default(), VisualStyle::ShadedVisibleEdges);
}

#[test]
fn shaded_has_no_edges() {
    let Some((pixels, cam, probes)) = render(VisualStyle::Shaded) else {
        return;
    };
    let f = at(&pixels, pixel_of(&cam, probes.face));
    assert!(is_blue(f), "face is blue: {f:?}");
    for (centre, dark) in along_hidden(&pixels, &cam, &probes) {
        assert!(is_blue(dark), "no hidden edge: {centre:?} / {dark:?}");
    }
    let v = darkest(&pixels, visible_mid(&cam, &probes));
    assert!(is_blue(v), "no visible edge either: {v:?}");
}

#[test]
fn shaded_visible_edges_hides_hidden() {
    let Some((pixels, cam, probes)) = render(VisualStyle::ShadedVisibleEdges) else {
        return;
    };
    for (centre, dark) in along_hidden(&pixels, &cam, &probes) {
        assert!(
            is_blue(dark),
            "hidden edge stays hidden: {centre:?} / {dark:?}"
        );
    }
    let v = darkest(&pixels, visible_mid(&cam, &probes));
    assert!(sum(v) < 150, "visible edge is dark: {v:?}");
}

#[test]
fn shaded_hidden_edges_are_dashed() {
    let Some((reference, ..)) = render(VisualStyle::Shaded) else {
        return;
    };
    let Some((pixels, cam, probes)) = render(VisualStyle::ShadedHiddenEdges) else {
        return;
    };
    let samples = hidden_samples(&cam, &probes);
    // Dunkler als die Fläche an derselben Stelle ohne Kanten (Paare: mit Kante, ohne).
    let darker: Vec<([u8; 4], [u8; 4])> = samples
        .iter()
        .map(|&q| (darkest(&pixels, q), darkest(&reference, q)))
        .filter(|(p, r)| sum(*p) + 40 < sum(*r))
        .collect();
    let blue = samples
        .iter()
        .filter(|&&q| at(&pixels, q) == at(&reference, q) && is_blue(at(&pixels, q)))
        .count();
    assert!(
        !darker.is_empty(),
        "some pixels along the hidden edge are darker"
    );
    assert!(
        blue > 0,
        "some pixels along the hidden edge stay blue (gaps)"
    );
    // Schwarz voll deckend ginge gegen 0; mit `HIDDEN_ALPHA` bleibt mindestens die Hälfte der
    // Fläche (etwas Spiel für die Kantenglättung).
    for (p, r) in &darker {
        assert!(
            f32::from(p[2]) >= 0.4 * f32::from(r[2]),
            "hidden edge is blended, not black: {p:?} over {r:?}"
        );
    }
    let v = darkest(&pixels, visible_mid(&cam, &probes));
    assert!(sum(v) < 150, "visible edge is dark: {v:?}");
}

#[test]
fn wireframe_shows_hidden_solid() {
    let Some((pixels, cam, probes)) = render(VisualStyle::Wireframe) else {
        return;
    };
    let f = at(&pixels, pixel_of(&cam, probes.face));
    assert!(is_white(f), "no face colour: {f:?}");
    for (centre, dark) in along_hidden(&pixels, &cam, &probes) {
        assert!(
            sum(dark) < LINE_SUM,
            "hidden edge solid and dark: {centre:?} / {dark:?}"
        );
    }
    let v = darkest(&pixels, visible_mid(&cam, &probes));
    assert!(sum(v) < LINE_SUM, "visible edge is dark: {v:?}");
}

#[test]
fn wireframe_hidden_edges_dashed_on_background() {
    let Some((pixels, cam, probes)) = render(VisualStyle::WireframeHiddenEdges) else {
        return;
    };
    let f = at(&pixels, pixel_of(&cam, probes.face));
    assert!(is_white(f), "no face colour: {f:?}");
    let samples = along_hidden(&pixels, &cam, &probes);
    let grey: Vec<[u8; 4]> = samples
        .iter()
        .map(|s| s.1)
        .filter(|p| !is_white(*p))
        .collect();
    let white = samples.iter().filter(|s| is_white(s.0)).count();
    assert!(!grey.is_empty(), "dashes along the hidden edge");
    assert!(white > 0, "gaps along the hidden edge");
    for p in &grey {
        assert!(
            sum(*p) >= 3 * 90,
            "dashes are dimmed grey, not black: {p:?}"
        );
    }
    let v = darkest(&pixels, visible_mid(&cam, &probes));
    assert!(sum(v) < LINE_SUM, "visible edge is dark: {v:?}");
}

#[test]
fn wireframe_visible_edges_hides_hidden() {
    let Some((pixels, cam, probes)) = render(VisualStyle::WireframeVisibleEdges) else {
        return;
    };
    let f = at(&pixels, pixel_of(&cam, probes.face));
    assert!(is_white(f), "no face colour: {f:?}");
    for (centre, dark) in along_hidden(&pixels, &cam, &probes) {
        assert!(
            is_white(dark),
            "hidden edge stays hidden: {centre:?} / {dark:?}"
        );
    }
    let v = darkest(&pixels, visible_mid(&cam, &probes));
    assert!(sum(v) < LINE_SUM, "visible edge is dark: {v:?}");
}
