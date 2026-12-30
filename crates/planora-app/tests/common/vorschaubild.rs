//! Echt gerendertes Bild einer durchscheinenden Überlagerung (GPU, wie im Fenster) und die Prüfung,
//! ob ihre Farbe je Bildpunkt nur davon abhängt, welche Flächen dort liegen.
//!
//! Ohne Grafikkarte scheitert die Prüfung, außer `PLANORA_NO_GPU=1` ist gesetzt. Backend und Karte
//! wählen `WGPU_BACKEND` und `WGPU_ADAPTER_NAME` wie bei den Tests von planora-render.

use eframe::egui_wgpu::{self, CallbackTrait, wgpu};
use planora_render::gpu::{DEPTH_FORMAT, GpuScene, MSAA_SAMPLES, ViewportCallback};
use planora_render::{LineVertex, OrbitCamera, OverlayDraw};
use std::collections::HashMap;

/// Breite und Höhe des Bildes in Bildpunkten.
pub const SIZE: u32 = 256;

type Color = [u8; 4];
type Image = Vec<Color>;

/// Wartet auf eine Anfrage an wgpu (auf dem Rechner sofort fertig).
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

pub struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    resources: egui_wgpu::CallbackResources,
}

impl Painter {
    /// `None` ohne Grafikkarte, wenn `PLANORA_NO_GPU=1` das erlaubt.
    pub fn new() -> Option<Painter> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::from_env()
                .unwrap_or(wgpu::Backends::PRIMARY | wgpu::Backends::GL),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            display: None,
        });
        let named = wait(wgpu::util::initialize_adapter_from_env(&instance, None));
        let adapter = named.or_else(|_| {
            wait(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            }))
        });
        let Ok(adapter) = adapter else {
            let skip = std::env::var("PLANORA_NO_GPU").as_deref() == Ok("1");
            assert!(skip, "no GPU adapter; set PLANORA_NO_GPU=1 to skip");
            eprintln!("skipped: no GPU adapter");
            return None;
        };
        let info = adapter.get_info();
        eprintln!("GPU: {} ({:?})", info.name, info.backend);
        let (device, queue) = wait(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("preview test"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .expect("GPU device");
        let mut resources = egui_wgpu::CallbackResources::default();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        resources.insert(GpuScene::new_cached(&device, format, false, None));
        Some(Painter {
            device,
            queue,
            resources,
        })
    }

    /// Das Bild von `overlay` allein, vor dem Grund `back`.
    pub fn image(&mut self, overlay: OverlayDraw, cam: &OrbitCamera, back: f64) -> Image {
        let (device, queue) = (&self.device, &self.queue);
        let extent = wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        };
        let target = |format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("preview test"),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        };
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let color = target(format, MSAA_SAMPLES, wgpu::TextureUsages::empty());
        let resolved = target(format, 1, wgpu::TextureUsages::COPY_SRC);
        let depth = target(DEPTH_FORMAT, MSAA_SAMPLES, wgpu::TextureUsages::empty());
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let callback = ViewportCallback {
            moved: None,
            view_proj: cam.view_proj().to_cols_array_2d(),
            light_dir: cam.light_dir().to_array(),
            eye: cam.eye().to_array(),
            scene: Default::default(),
            scene_version: 1,
            grid: Vec::new(),
            canvases: Vec::new(),
            canvas_textures: Vec::new(),
            strokes: Vec::new(),
            world_strokes: None,
            slice: None,
            section: None,
            overlay,
            analysis: None,
            style: Default::default(),
            viewport_px: [SIZE as f32; 2],
            pane: 0,
        };
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [SIZE; 2],
            pixels_per_point: 1.0,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        let extra = callback.prepare(device, queue, &screen, &mut encoder, &mut self.resources);
        {
            let clear = wgpu::Color {
                r: back,
                g: back,
                b: back,
                a: 1.0,
            };
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("preview test"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view(&color),
                        depth_slice: None,
                        resolve_target: Some(&view(&resolved)),
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(clear),
                            store: wgpu::StoreOp::Discard,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &view(&depth),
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
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(SIZE as f32));
            let info = egui::PaintCallbackInfo {
                viewport: rect,
                clip_rect: rect,
                pixels_per_point: 1.0,
                screen_size_px: [SIZE; 2],
            };
            callback.paint(info, &mut pass, &self.resources);
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("preview test"),
            size: u64::from(SIZE * SIZE * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIZE * 4),
                rows_per_image: Some(SIZE),
            },
        };
        encoder.copy_texture_to_buffer(resolved.as_image_copy(), to, extent);
        queue.submit(extra.into_iter().chain([encoder.finish()]));
        let all = buffer.slice(..);
        all.map_async(wgpu::MapMode::Read, |r| r.unwrap());
        let idle = wgpu::PollType::wait_indefinitely();
        device.poll(idle).expect("poll");
        let data = all.get_mapped_range().expect("mapped range");
        data.as_chunks::<4>().0.to_vec()
    }

    /// Größter Farbunterschied (0 bis 255) zwischen Bildpunkten, an denen gleich viele Flächen
    /// jeder Farbe liegen, und die Zahl der verglichenen Bildpunkte. Wie viele es sind, zeigt je
    /// Farbe ein eigenes Bild nur ihrer Dreiecke. Bildpunkte an Rändern zählen nicht, auch nicht an
    /// denen im ganzen Bild: DX12 rechnet dort einzelne um wenige Stufen anders.
    pub fn patches(&mut self, overlay: &OverlayDraw, cam: &OrbitCamera, back: f64) -> (u8, usize) {
        let only = |keep: &dyn Fn(&LineVertex) -> bool| OverlayDraw {
            triangles: overlay
                .triangles
                .iter()
                .filter(|v| keep(v))
                .copied()
                .collect(),
            lines: Vec::new(),
        };
        let mut colors: Vec<[f32; 4]> = Vec::new();
        for v in &overlay.triangles {
            if !colors.contains(&v.color) {
                colors.push(v.color);
            }
        }
        let counts: Vec<Image> = colors
            .iter()
            .map(|c| self.image(only(&|v| v.color == *c), cam, back))
            .collect();
        let whole = self.image(only(&|_| true), cam, back);
        let width = SIZE as usize;
        let mut seen: HashMap<Vec<Color>, (Color, Color)> = HashMap::new();
        let mut compared = 0;
        for y in 1..width - 1 {
            for x in 1..width - 1 {
                let at = y * width + x;
                let flat = |i: &Image| {
                    let around = [at - 1, at + 1, at - width, at + width];
                    around.iter().all(|n| i[*n] == i[at])
                };
                if !counts.iter().chain([&whole]).all(flat) {
                    continue;
                }
                let color = whole[at];
                let key = counts.iter().map(|i| i[at]).collect();
                let (low, high) = seen.entry(key).or_insert((color, color));
                for k in 0..4 {
                    low[k] = low[k].min(color[k]);
                    high[k] = high[k].max(color[k]);
                }
                compared += 1;
            }
        }
        let gaps = seen.values().flat_map(|(l, h)| (0..4).map(|k| h[k] - l[k]));
        (gaps.max().unwrap_or(0), compared)
    }
}
