//! Darstellungsstile (TP 8 E2, Spec §5.6) auf der Grafikkarte: Ein Würfel wird schräg von
//! vorn-oben mit `GpuScene` in ein Ziel von 64×64 Pixeln gezeichnet (Fläche blau, Kanten
//! schwarz, Hintergrund weiß) und die Pixel werden gelesen. Geprüft werden eine Flächenstelle,
//! eine sichtbare Kante und eine Pixelreihe entlang einer verdeckten hinteren Kante, die keine
//! sichtbare Kante kreuzt. Dazu ein Zylinder, dessen verdeckter Bodenrand aus vielen kurzen
//! Strecken besteht (das Strichmuster läuft durch), und ein nicht quadratisches Bild.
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

/// Zylinder (Radius 1, Höhe 2) um die z-Achse, Boden im Ursprung.
fn cylinder() -> Mesh {
    let solid = AnalyticKernel::default().make_cylinder(1.0, 2.0).unwrap();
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

/// Blickrichtung zur Kamera: schräg von vorn-oben (+X, −Y, +Z).
const TO_CAMERA: Vec3 = Vec3::new(1.0, -1.2, 0.9);

/// Ein gelesenes Bild: Pixel Zeile für Zeile von oben.
struct Image {
    w: usize,
    h: usize,
    px: Vec<[u8; 4]>,
}

/// Ein gezeichnetes Bild samt Kamera.
struct Shot {
    img: Image,
    cam: OrbitCamera,
}

impl Shot {
    fn screen(&self, p: Vec3) -> Vec2 {
        self.cam
            .project(p, Vec2::new(self.img.w as f32, self.img.h as f32))
            .unwrap()
    }

    fn pixel_of(&self, p: Vec3) -> (usize, usize) {
        let s = self.screen(p);
        (s.x as usize, s.y as usize)
    }
}

/// Zeichnet `mesh` im Stil `style` in ein Bild `w`×`h` (Breite × 4 ein Vielfaches von 256).
fn shoot(style: VisualStyle, mesh: &Mesh, w: u32, h: u32) -> Option<Shot> {
    shoot_with(style, mesh, w, h, |_, _| {})
}

/// Wie [`shoot`]; `edit` ändert das Bild vor dem Zeichnen.
fn shoot_with(
    style: VisualStyle,
    mesh: &Mesh,
    w: u32,
    h: u32,
    edit: impl FnOnce(&mut ViewportCallback, &OrbitCamera),
) -> Option<Shot> {
    let (_, device, queue) = gpu()?;
    let _g = gpu_lock();
    let mut cam = OrbitCamera::default();
    cam.set_viewport(w as f32, h as f32);
    cam.look_along(TO_CAMERA, Vec3::Z);
    let (lo, hi) = bounds(mesh);
    cam.frame_bounds(lo, hi);
    let palette = Palette {
        face_base: BLUE,
        edge_base: BLACK,
        ..Palette::light()
    };
    let scene = build_scene(&[mesh], &Highlight::default(), &palette);
    let mut cb = ViewportCallback {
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
        section: None,
        overlay: Default::default(),
        analysis: None,
        style,
        viewport_px: [w as f32, h as f32],
        pane: 0,
    };
    edit(&mut cb, &cam);
    let px = draw(&device, &queue, &cb, w, h);
    Some(Shot {
        img: Image {
            w: w as usize,
            h: h as usize,
            px,
        },
        cam,
    })
}

/// Zeichnet `cb` in ein Rgba8Unorm-Ziel `w`×`h` mit MSAA wie das Programm, weißer Hintergrund.
fn draw(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    cb: &ViewportCallback,
    w: u32,
    h: u32,
) -> Vec<[u8; 4]> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(device, format, false));
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [w, h],
        pixels_per_point: 1.0,
    };
    let texture = |label: &str, format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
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
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(w as f32, h as f32));
        let info = egui::PaintCallbackInfo {
            viewport: rect,
            clip_rect: rect,
            pixels_per_point: 1.0,
            screen_size_px: [w, h],
        };
        cb.paint(info, &mut pass.forget_lifetime(), &resources);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("style readback"),
        size: u64::from(w * h * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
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

fn at(img: &Image, (x, y): (usize, usize)) -> [u8; 4] {
    img.px[y * img.w + x]
}

/// Helligkeit als Summe der Farbkanäle (0..765).
fn sum(p: [u8; 4]) -> i32 {
    i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2])
}

/// Dunkelstes Pixel der 3×3-Nachbarschaft: eine 1-px-Linie trifft mit MSAA nicht jedes Pixel
/// voll, liegt aber stets in dieser Nachbarschaft.
fn darkest(img: &Image, (x, y): (usize, usize)) -> [u8; 4] {
    let mut best = at(img, (x, y));
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let q = (
                (x as i32 + dx).clamp(0, img.w as i32 - 1) as usize,
                (y as i32 + dy).clamp(0, img.h as i32 - 1) as usize,
            );
            let p = at(img, q);
            if sum(p) < sum(best) {
                best = p;
            }
        }
    }
    best
}

/// Stelle auf einer Linie im Bild: Punkt und Richtung der Linie dort.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: Vec2,
    dir: Vec2,
}

/// Dunkelstes Pixel quer zur Linie: das Pixel der Stelle und die beiden Nachbarn senkrecht zur
/// Linie. Längs der Linie reicht das nur etwa ein halbes Pixel weit, so bleibt eine Lücke von
/// `HIDDEN_GAP_PX` sichtbar; eine durchgehende Linie liegt dagegen immer darin.
fn across(img: &Image, spot: Spot) -> [u8; 4] {
    let n = Vec2::new(-spot.dir.y, spot.dir.x);
    let mut best = [255; 4];
    for k in [-1.0f32, 0.0, 1.0] {
        let q = spot.at + n * k;
        let p = at(
            img,
            (
                (q.x.max(0.0) as usize).min(img.w - 1),
                (q.y.max(0.0) as usize).min(img.h - 1),
            ),
        );
        if sum(p) < sum(best) {
            best = p;
        }
    }
    best
}

impl Spot {
    fn at_pixel(self) -> (usize, usize) {
        (self.at.x as usize, self.at.y as usize)
    }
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

/// Abstand von `q` zur Strecke `a`–`b` im Bild.
fn segment_distance(q: Vec2, (a, b): (Vec2, Vec2)) -> f32 {
    let d = b - a;
    let t = ((q - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    q.distance(a + d * t)
}

/// Bildstellen (je etwa ein Pixel) entlang der verdeckten Strecken `hidden`, die mindestens
/// 3 px von allen sichtbaren Strecken `visible` entfernt liegen. Je Kantenzug in `hidden` wird
/// der mit den meisten solchen Stellen genommen.
fn clear_samples(shot: &Shot, hidden: &[Vec<(Vec3, Vec3)>], visible: &[(Vec3, Vec3)]) -> Vec<Spot> {
    let visible: Vec<(Vec2, Vec2)> = visible
        .iter()
        .map(|&(a, b)| (shot.screen(a), shot.screen(b)))
        .collect();
    let clearance = |q: Vec2| {
        visible
            .iter()
            .map(|&s| segment_distance(q, s))
            .fold(f32::MAX, f32::min)
    };
    let samples = hidden
        .iter()
        .map(|chain| {
            let mut out: Vec<Spot> = Vec::new();
            for &(a, b) in chain {
                let (sa, sb) = (shot.screen(a), shot.screen(b));
                let dir = (sb - sa).normalize_or_zero();
                let len = sa.distance(sb).ceil() as usize;
                for i in 0..len {
                    let q = shot.screen(a.lerp(b, i as f32 / len as f32));
                    if clearance(q) >= 3.0 {
                        out.push(Spot { at: q, dir });
                    }
                }
            }
            out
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

/// Prüfstellen des Würfels in Weltkoordinaten.
struct Probes {
    /// Mitte der Oberseite (sichtbare Fläche, fern aller Kanten).
    face: Vec3,
    /// Die drei verdeckten Kanten an der hinteren unteren linken Ecke, je ein Kantenzug.
    hidden: Vec<Vec<(Vec3, Vec3)>>,
    /// Die neun sichtbaren Kanten.
    visible: Vec<(Vec3, Vec3)>,
    /// Sichtbare Kante von der vorderen oberen Ecke nach unten.
    front: (Vec3, Vec3),
}

fn cube_probes(mesh: &Mesh) -> Probes {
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
                    hidden.push(vec![edge]);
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

/// Der Würfel im Stil `style`, 64×64, samt Prüfstellen.
fn render(style: VisualStyle) -> Option<(Shot, Probes)> {
    let mesh = cube();
    let shot = shoot(style, &mesh, SIZE, SIZE)?;
    Some((shot, cube_probes(&mesh)))
}

/// Stellen (je etwa ein Pixel) entlang der verdeckten Würfelkante mit den meisten Stellen fern
/// aller sichtbaren Kanten (mindestens 3 px Abstand).
fn hidden_samples(shot: &Shot, probes: &Probes) -> Vec<Spot> {
    clear_samples(shot, &probes.hidden, &probes.visible)
}

fn visible_mid(shot: &Shot, probes: &Probes) -> (usize, usize) {
    let (a, b) = probes.front;
    shot.pixel_of(a.lerp(b, 0.5))
}

/// Strichmuster auf weißem Grund (Drahtgitter): Striche (quer zur Linie nicht weiß, aber nur
/// gedämpft grau) und Lücken (quer zur Linie alles weiß, [`across`]) wechseln sich ab. Eine
/// durchgehende Linie hätte keine Lücke, auch nicht bei Kantenglättung.
fn assert_dashed_on_white(img: &Image, samples: &[Spot]) {
    let dark: Vec<[u8; 4]> = samples.iter().map(|&q| across(img, q)).collect();
    let dashes: Vec<[u8; 4]> = dark.iter().copied().filter(|p| !is_white(*p)).collect();
    let gaps = dark.iter().filter(|p| is_white(**p)).count();
    assert!(!dashes.is_empty(), "dashes along the hidden edge: {dark:?}");
    assert!(gaps > 0, "gaps along the hidden edge: {dark:?}");
    for p in &dashes {
        assert!(
            sum(*p) >= 3 * 90,
            "dashes are dimmed grey, not black: {p:?}"
        );
    }
}

#[test]
fn default_style_is_shaded_visible_edges() {
    assert_eq!(VisualStyle::default(), VisualStyle::ShadedVisibleEdges);
}

#[test]
fn shaded_has_no_edges() {
    let Some((shot, probes)) = render(VisualStyle::Shaded) else {
        return;
    };
    let f = at(&shot.img, shot.pixel_of(probes.face));
    assert!(is_blue(f), "face is blue: {f:?}");
    for q in hidden_samples(&shot, &probes) {
        let dark = darkest(&shot.img, q.at_pixel());
        assert!(is_blue(dark), "no hidden edge: {dark:?}");
    }
    let v = darkest(&shot.img, visible_mid(&shot, &probes));
    assert!(is_blue(v), "no visible edge either: {v:?}");
}

#[test]
fn shaded_visible_edges_hides_hidden() {
    let Some((shot, probes)) = render(VisualStyle::ShadedVisibleEdges) else {
        return;
    };
    for q in hidden_samples(&shot, &probes) {
        let dark = darkest(&shot.img, q.at_pixel());
        assert!(is_blue(dark), "hidden edge stays hidden: {dark:?}");
    }
    let v = darkest(&shot.img, visible_mid(&shot, &probes));
    assert!(sum(v) < 150, "visible edge is dark: {v:?}");
}

#[test]
fn shaded_hidden_edges_are_dashed() {
    let Some((reference, _)) = render(VisualStyle::Shaded) else {
        return;
    };
    let Some((shot, probes)) = render(VisualStyle::ShadedHiddenEdges) else {
        return;
    };
    let samples = hidden_samples(&shot, &probes);
    // Je Stelle (mit Kante, ohne Kante), jeweils das dunkelste quer zur Linie.
    let pairs: Vec<([u8; 4], [u8; 4])> = samples
        .iter()
        .map(|&q| (across(&shot.img, q), across(&reference.img, q)))
        .collect();
    let darker: Vec<_> = pairs
        .iter()
        .filter(|(p, r)| sum(*p) + 40 < sum(*r))
        .collect();
    // Lücke: quer zur Linie so hell wie ohne Kante; eine durchgehende Linie hätte keine.
    let gaps = pairs.iter().filter(|(p, r)| sum(*p) + 6 >= sum(*r)).count();
    assert!(
        !darker.is_empty(),
        "some pixels along the hidden edge are darker: {pairs:?}"
    );
    assert!(gaps > 0, "gaps along the hidden edge: {pairs:?}");
    // Schwarz voll deckend ginge gegen 0; mit `HIDDEN_ALPHA` bleibt mindestens die Hälfte der
    // Fläche (etwas Spiel für die Kantenglättung).
    for (p, r) in &darker {
        assert!(
            f32::from(p[2]) >= 0.4 * f32::from(r[2]),
            "hidden edge is blended, not black: {p:?} over {r:?}"
        );
    }
    let v = darkest(&shot.img, visible_mid(&shot, &probes));
    assert!(sum(v) < 150, "visible edge is dark: {v:?}");
}

#[test]
fn wireframe_shows_hidden_solid() {
    let Some((shot, probes)) = render(VisualStyle::Wireframe) else {
        return;
    };
    let f = at(&shot.img, shot.pixel_of(probes.face));
    assert!(is_white(f), "no face colour: {f:?}");
    for q in hidden_samples(&shot, &probes) {
        let dark = darkest(&shot.img, q.at_pixel());
        assert!(sum(dark) < LINE_SUM, "hidden edge solid and dark: {dark:?}");
    }
    let v = darkest(&shot.img, visible_mid(&shot, &probes));
    assert!(sum(v) < LINE_SUM, "visible edge is dark: {v:?}");
}

#[test]
fn wireframe_hidden_edges_dashed_on_background() {
    let Some((shot, probes)) = render(VisualStyle::WireframeHiddenEdges) else {
        return;
    };
    let f = at(&shot.img, shot.pixel_of(probes.face));
    assert!(is_white(f), "no face colour: {f:?}");
    assert_dashed_on_white(&shot.img, &hidden_samples(&shot, &probes));
    let v = darkest(&shot.img, visible_mid(&shot, &probes));
    assert!(sum(v) < LINE_SUM, "visible edge is dark: {v:?}");
}

#[test]
fn wireframe_visible_edges_hides_hidden() {
    let Some((shot, probes)) = render(VisualStyle::WireframeVisibleEdges) else {
        return;
    };
    let f = at(&shot.img, shot.pixel_of(probes.face));
    assert!(is_white(f), "no face colour: {f:?}");
    for q in hidden_samples(&shot, &probes) {
        let dark = darkest(&shot.img, q.at_pixel());
        assert!(is_white(dark), "hidden edge stays hidden: {dark:?}");
    }
    let v = darkest(&shot.img, visible_mid(&shot, &probes));
    assert!(sum(v) < LINE_SUM, "visible edge is dark: {v:?}");
}

/// Nicht quadratisches Bild (128×64): Das Strichmuster rechnet mit Breite und Höhe.
#[test]
fn hidden_edges_dashed_in_a_wide_viewport() {
    let mesh = cube();
    let Some(shot) = shoot(VisualStyle::WireframeHiddenEdges, &mesh, 2 * SIZE, SIZE) else {
        return;
    };
    let probes = cube_probes(&mesh);
    assert_dashed_on_white(&shot.img, &hidden_samples(&shot, &probes));
}

/// Ein verdeckter Kreisbogen aus vielen kurzen Strecken (kürzer als ein Strich) ist trotzdem
/// gestrichelt: Das Muster läuft entlang des Kantenzugs weiter, statt je Strecke neu zu
/// beginnen (wie in Fusion).
#[test]
fn hidden_circle_is_dashed_along_the_arc() {
    let mesh = cylinder();
    let Some(shot) = shoot(VisualStyle::WireframeHiddenEdges, &mesh, SIZE, SIZE) else {
        return;
    };
    // Bodenrand (z = 0): hintere Hälfte verdeckt, vordere sichtbar; alle anderen Kanten sichtbar.
    let back = Vec2::new(-TO_CAMERA.x, -TO_CAMERA.y).normalize();
    let (mut hidden, mut visible, mut short) = (Vec::new(), Vec::new(), 0usize);
    for line in &mesh.edge_lines {
        let bottom = line.points.iter().all(|p| p.z.abs() < 1e-6);
        for seg in line.points.windows(2) {
            let (a, b) = (seg[0].as_vec3(), seg[1].as_vec3());
            let mid = (a + b) * 0.5;
            if bottom && Vec2::new(mid.x, mid.y).dot(back) > 0.3 {
                if shot.screen(a).distance(shot.screen(b)) < HIDDEN_DASH_PX {
                    short += 1;
                }
                hidden.push((a, b));
            } else {
                visible.push((a, b));
            }
        }
    }
    assert!(
        short * 2 > hidden.len(),
        "most hidden segments are shorter than a dash: {short} of {}",
        hidden.len()
    );
    let samples = clear_samples(&shot, &[hidden], &visible);
    assert_dashed_on_white(&shot.img, &samples);
}

const WIRE_STYLES: [VisualStyle; 3] = [
    VisualStyle::Wireframe,
    VisualStyle::WireframeHiddenEdges,
    VisualStyle::WireframeVisibleEdges,
];

/// Handtest TP 8 E2: Die Drahtkörper-Stile zeichnen Kanten in `edge_wire` (hell auf dunklem
/// Grund), die schattierten in `edge_base` — aus derselben Szene.
#[test]
fn wireframe_edges_use_the_wire_colour() {
    let mesh = cube();
    let probes = cube_probes(&mesh);
    let red = |p: [u8; 4]| p[0] > 240 && p[1] < 200 && p[2] < 200;
    for style in VisualStyle::ALL {
        if !style.visible_edges() {
            continue;
        }
        let Some(shot) = shoot_with(style, &mesh, SIZE, SIZE, |cb, _| {
            std::sync::Arc::make_mut(&mut cb.scene).edge_wire = [1.0, 0.0, 0.0, 1.0];
        }) else {
            return;
        };
        let p = darkest(&shot.img, visible_mid(&shot, &probes));
        assert_eq!(red(p), WIRE_STYLES.contains(&style), "{style:?}: {p:?}");
    }
}

/// Der unsichtbare Körper verdeckt im Drahtkörper weder Raster noch Skizzen; schattiert schon.
#[test]
fn wireframe_does_not_hide_grid_and_sketches() {
    let mesh = cube();
    let (lo, hi) = bounds(&mesh);
    // Auf der Bodenfläche hinter dem Körper; davor liegt die Vorderfläche, fern aller Kanten.
    let size = hi - lo;
    let floor = lo + size * Vec3::new(0.3, 0.53, 0.0);
    let half = Vec3::X * 0.3;
    for style in VisualStyle::ALL {
        // Dort liegen die gestrichelten verdeckten Kanten zu nah an der Prüfstelle.
        if style == VisualStyle::ShadedHiddenEdges {
            continue;
        }
        let grid = shoot_with(style, &mesh, SIZE, SIZE, |cb, _| {
            cb.grid = [floor - half, floor + half]
                .map(|p| LineVertex {
                    position: p.to_array(),
                    color: BLACK,
                })
                .to_vec();
        });
        let stroke = shoot_with(style, &mesh, SIZE, SIZE, |cb, cam| {
            let c = cam.view_proj().project_point3(floor);
            cb.strokes = [(-0.1, -0.1), (0.1, -0.1), (0.0, 0.15)]
                .map(|(x, y)| StrokeVertex {
                    ndc: [c.x + x, c.y + y, c.z],
                    color: BLACK,
                    edge: 0.0,
                })
                .to_vec();
        });
        let wire = WIRE_STYLES.contains(&style);
        for (what, shot) in [("Raster", grid), ("Skizze", stroke)] {
            let Some(shot) = shot else { return };
            let p = darkest(&shot.img, shot.pixel_of(floor));
            assert_eq!(!is_blue(p), wire, "{style:?}, {what}: {p:?}");
            if wire {
                assert!(sum(p) < LINE_SUM, "{style:?}, {what}: {p:?}");
            }
        }
    }
}

/// Die Mantellinien bleiben bei jedem Winkel und auch stark vergrößert da: Sie liegen nie hinter
/// dem eigenen Netz (Befund der Prüfung: Sie flackerten beim Drehen).
#[test]
fn the_outline_never_flickers_while_orbiting() {
    const N: u32 = 512;
    let mesh = cylinder();
    for style in WIRE_STYLES {
        for step in 0..24 {
            let yaw = 0.3 + step as f32 * 0.037;
            let to_eye = Vec3::new(yaw.cos(), yaw.sin(), 0.4);
            let mut near = OrbitCamera::default();
            let Some(shot) = shoot_with(style, &mesh, N, N, |cb, cam| {
                near = *cam;
                near.projection = Projection::Orthographic;
                near.look_along(to_eye, Vec3::Z);
                near.target = Vec3::Z;
                near.distance = 3.0;
                cb.view_proj = near.view_proj().to_cols_array_2d();
                cb.eye = near.shading_eye().to_array();
            }) else {
                return;
            };
            let size = Vec2::splat(N as f32);
            for sign in [-1.0, 1.0] {
                // Quer zum Blick nach außen über den Rand; andere Kanten kreuzen dort nicht.
                let side = Vec3::new(-yaw.sin(), yaw.cos(), 0.0) * sign;
                let found = (0..=200).any(|k| {
                    let p = Vec3::Z + side * (0.85 + 0.2 * k as f32 / 200.0);
                    let s = near.project(p, size).unwrap();
                    sum(shot.img.px[s.y as usize * N as usize + s.x as usize]) < LINE_SUM
                });
                assert!(
                    found,
                    "{style:?}, Schritt {step}, Seite {sign}: kein Umriss"
                );
            }
        }
    }
}

/// Ein Querschnitt deckt in allen Drahtkörper-Stilen: Raster und Skizzen dahinter bleiben weg,
/// ein Raster davor bleibt da.
#[test]
fn a_section_cap_covers_what_is_behind_it() {
    let mesh = cube();
    for style in WIRE_STYLES {
        for (what, z, covered) in [("dahinter", 0.2, true), ("davor", 1.4, false)] {
            // Unter der Deckfläche (z = 1) liegt der Prüfpunkt auf demselben Sehstrahl.
            let mut probe = Vec3::ZERO;
            let point = |cam: &OrbitCamera| {
                // Nicht die Mitte: Dort läuft die hintere Würfelkante, die im Drahtkörper zu
                // sehen ist, je nach Grafikweg (DX12, WARP) einen Bildpunkt daneben vorbei.
                let on_cap = Vec3::new(1.3, 1.3, 1.0);
                let dir = (on_cap - cam.eye()).normalize();
                (on_cap, on_cap + dir * ((z - 1.0) / dir.z))
            };
            let section = |cb: &mut ViewportCallback| {
                cb.section = Some(SectionDraw {
                    plane: section_plane(DVec3::Z, DVec3::Z),
                    origin: DVec3::Z,
                    fill: SectionFill::Custom([BLUE[0], BLUE[1], BLUE[2]]),
                    hatch: false,
                });
            };
            let grid = shoot_with(style, &mesh, SIZE, SIZE, |cb, cam| {
                section(cb);
                let (cap, p) = point(cam);
                probe = cap;
                let half = Vec3::new(0.3, 0.3, 0.0);
                cb.grid = [p - half, p + half]
                    .map(|p| LineVertex {
                        position: p.to_array(),
                        color: BLACK,
                    })
                    .to_vec();
            });
            let stroke = shoot_with(style, &mesh, SIZE, SIZE, |cb, cam| {
                section(cb);
                let c = cam.view_proj().project_point3(point(cam).1);
                cb.strokes = [(-0.1, -0.1), (0.1, -0.1), (0.0, 0.15)]
                    .map(|(x, y)| StrokeVertex {
                        ndc: [c.x + x, c.y + y, c.z],
                        color: BLACK,
                        edge: 0.0,
                    })
                    .to_vec();
            });
            for (kind, shot) in [("Raster", grid), ("Skizze", stroke)] {
                let Some(shot) = shot else { return };
                let p = darkest(&shot.img, shot.pixel_of(probe));
                // Blau der Deckfläche 182 bis 205; eine 1-px-Linie davor halbiert es.
                assert_eq!(p[2] > 150, covered, "{style:?}, {kind} {what}: {p:?}");
            }
        }
    }
}

/// Der Zylinder hat im Drahtkörper seine beiden Mantellinien als Umriss (wie Fusion).
#[test]
fn wireframe_draws_the_outline_of_a_cylinder() {
    let mesh = cylinder();
    for style in WIRE_STYLES {
        let Some(shot) = shoot(style, &mesh, 128, 128) else {
            return;
        };
        let to_eye = (shot.cam.eye() - Vec3::Z).truncate();
        // Tangentenpunkte des Kreises (Radius 1) vom Auge aus.
        let dist = to_eye.length();
        let turn = (1.0 / dist).acos();
        for sign in [-1.0, 1.0] {
            let d = Vec2::from_angle(sign * turn).rotate(to_eye / dist);
            let p = darkest(&shot.img, shot.pixel_of(d.extend(1.0)));
            assert!(sum(p) < LINE_SUM, "{style:?}: {p:?}");
        }
    }
}

/// Vorschau beim Verschieben (TP 9): Ein Körper mit Matrix sieht in jedem Stil, mit und ohne
/// Querschnitt, aus wie das ebenso umgerechnete Netz, ohne dass die Szene neu gebaut wird.
#[test]
fn a_moved_body_looks_like_its_transformed_mesh() {
    check_moved_body(false);
}

/// Mit „Kopie erstellen“ steht der Körper an beiden Stellen, wie zwei Netze in einer Szene.
#[test]
fn a_kept_original_and_its_copy_look_like_two_meshes() {
    check_moved_body(true);
}

/// Die Vorschau von „Maßstab“ streckt je Achse anders: Auch die Beleuchtung stimmt.
#[test]
fn a_stretched_body_is_lit_like_a_stretched_mesh() {
    let matrix = glam::DMat4::from_scale_rotation_translation(
        DVec3::new(1.6, 0.4, 0.7),
        glam::DQuat::IDENTITY,
        DVec3::new(0.2, -0.1, 0.1),
    );
    // Gedreht gestreckt stehen auch die ebenen Flächen schräg zu den Achsen.
    let turned = matrix * glam::DMat4::from_rotation_z(0.6);
    check_placed_body(matrix, false, 24);
    check_placed_body(turned, false, 24);
}

fn check_moved_body(keep_original: bool) {
    let matrix = glam::DMat4::from_rotation_translation(
        glam::DQuat::from_rotation_z(0.5),
        DVec3::new(0.7, -0.3, 0.2),
    );
    check_placed_body(matrix, keep_original, 120);
}

/// Zeichnet Würfel und Zylinder mit `matrix` als Vorschau und vergleicht mit wirklich
/// umgerechneten Netzen; `far` ist der Unterschied der Farbsumme, ab dem ein Bildpunkt zählt.
fn check_placed_body(matrix: glam::DMat4, keep_original: bool, far: i32) {
    let normals = matrix.inverse().transpose();
    for (mesh, what) in [(cube(), "Würfel"), (cylinder(), "Zylinder")] {
        let mut placed = mesh.clone();
        for p in &mut placed.positions {
            *p = matrix.transform_point3(*p);
        }
        for n in &mut placed.normals {
            *n = normals.transform_vector3(*n).normalize();
        }
        for p in placed.edge_lines.iter_mut().flat_map(|l| &mut l.points) {
            *p = matrix.transform_point3(*p);
        }
        let palette = Palette {
            face_base: BLUE,
            edge_base: BLACK,
            ..Palette::light()
        };
        for (style, cut) in VisualStyle::ALL
            .into_iter()
            .flat_map(|s| [(s, false), (s, true)])
        {
            let section = |cb: &mut ViewportCallback| {
                cb.section = cut.then(|| SectionDraw {
                    plane: section_plane(DVec3::Z, DVec3::Z),
                    origin: DVec3::Z,
                    fill: SectionFill::FromBody,
                    hatch: false,
                });
            };
            let both = [&mesh, &placed];
            let meshes = if keep_original { &both[..] } else { &both[1..] };
            let still = shoot_with(style, &mesh, 128, 128, |cb, _| section(cb));
            let moved = shoot_with(style, &mesh, 128, 128, |cb, _| {
                section(cb);
                cb.moved = Some(MovedBodies {
                    bodies: vec![0],
                    matrix: matrix.as_mat4(),
                    keep_original,
                });
            });
            let wanted = shoot_with(style, &mesh, 128, 128, |cb, _| {
                section(cb);
                let scene = build_scene(meshes, &Highlight::default(), &palette);
                cb.scene = std::sync::Arc::new(scene);
            });
            let (Some(still), Some(moved), Some(wanted)) = (still, moved, wanted) else {
                return;
            };
            let differing = |a: &Image, b: &Image| {
                let differs = |(p, q): (&[u8; 4], &[u8; 4])| (sum(*p) - sum(*q)).abs() > far;
                a.px.iter().zip(&b.px).filter(|pair| differs(*pair)).count()
            };
            let what = format!("{what}, {style:?}, Schnitt {cut}");
            // Rundung verschiebt höchstens einzelne Linienpunkte; genauer verglichen zählen auch
            // die geglätteten Ränder gestrichelter Linien. Falsche Normalen färben über 1000 um.
            let off = differing(&moved.img, &wanted.img);
            let most = if far < 120 { 100 } else { 20 };
            assert!(off < most, "{what}: {off} Bildpunkte anders");
            let away = differing(&moved.img, &still.img);
            // Bleibt das Original stehen, kommt nur der Teil der Kopie daneben dazu.
            let least = if keep_original { 100 } else { 200 };
            assert!(away > least, "{what}: nur {away} Bildpunkte bewegt");
        }
    }
}

/// Handtest dev.10: Schließt das Werkzeug bündig mit dem Zielkörper ab, liegt seine Farbe an der
/// gemeinsamen Fläche vorn, egal in welcher Reihenfolge die Körper stehen; seine Kanten bleiben.
#[test]
fn a_front_body_wins_at_flush_faces() {
    use planora_render::{BodyStyle, build_scene_styled};
    let target = cube();
    let mut tool = cube();
    let inside = |p: &mut DVec3| *p = DVec3::new(0.5 + p.x / 2.0, 0.5 + p.y / 2.0, p.z);
    tool.positions.iter_mut().for_each(inside);
    let lines = tool.edge_lines.iter_mut();
    lines.flat_map(|l| &mut l.points).for_each(inside);
    let red = BodyStyle {
        base: Some(([0.9, 0.1, 0.1, 1.0], 0.0)),
        front: true,
        ..BodyStyle::default()
    };
    let plain = BodyStyle::default();
    let orders = [
        ([&target, &tool], [plain.clone(), red.clone()]),
        ([&tool, &target], [red, plain]),
    ];
    for (meshes, styles) in orders {
        let palette = Palette {
            face_base: BLUE,
            edge_base: BLACK,
            ..Palette::light()
        };
        let none = Highlight::default();
        let scene = build_scene_styled(&meshes, &none, &[], &styles, &palette);
        let shot = shoot_with(VisualStyle::default(), &target, 256, 256, |cb, _| {
            cb.scene = std::sync::Arc::new(scene);
        });
        let Some(shot) = shot else {
            return;
        };
        // Quer über die gemeinsame Deckfläche, nicht nur ein Bildpunkt.
        for (x, y) in [(0.7, 0.7), (1.0, 1.0), (1.3, 0.8), (0.8, 1.3)] {
            let p = at(&shot.img, shot.pixel_of(Vec3::new(x, y, 2.0)));
            assert!(
                p[0] > 100 && p[0] > p[2].saturating_add(60),
                "{x} {y}: {p:?}"
            );
        }
        let beside = at(&shot.img, shot.pixel_of(Vec3::new(0.25, 1.0, 2.0)));
        assert!(is_blue(beside), "{beside:?}");
        let edge = shot.pixel_of(Vec3::new(1.0, 0.5, 2.0));
        assert!(sum(darkest(&shot.img, edge)) < 250, "Kante des Werkzeugs");
    }
}
