//! GPU-Zeit der Weltstriche (TP 10 Rest, Task 7): 1000 gekrümmte Kämme mit 359 020 Strecken auf
//! einem Ziel von 1920×1080, Median über 100 Bilder. Nur im Release:
//! `cargo nextest run --release -p planora-render --run-ignored only -E 'test(/^world_stroke_gpu_timing::/)' --no-capture`
//!
//! Gemessen wird mit Zeitstempelabfragen um den Durchgang (`TIMESTAMP_QUERY`). Fehlt das
//! Merkmal, gilt ersatzweise die Wanduhr um `queue.submit` und `device.poll(Wait)`. Das Ziel
//! (Spec: 4 ms je Bild) wird nur auf einer echten Grafikkarte geprüft; auf Software-Adaptern
//! (llvmpipe) wird nur gemessen.

use std::sync::Arc;
use std::time::Instant;

use egui_wgpu::{CallbackTrait, wgpu};
use glam::{DVec3, Mat4, Vec2};
use planora_render::gpu::{DEPTH_FORMAT, GpuScene, MSAA_SAMPLES, ViewportCallback};
use planora_render::*;

const W: u32 = 1920;
const H: u32 = 1080;
const FRAMES: usize = 100;
const COMBS: usize = 1000;
/// Strecken je Kamm: Linie 120, Hülle 119, Zähne 120.
const PER_COMB: usize = 359;
/// Die Szene der Messung aus Task 10/11 hat 359 020 Strecken: 20 Zähne mehr im letzten Kamm.
const TOTAL: usize = COMBS * PER_COMB + 20;
const GOAL_MS: f64 = 4.0;
const COLOR: [f32; 4] = [0.9, 0.3, 0.1, 1.0];

/// Gleiche Zahl und Verteilung wie die Kämme der Handtest-Szene: 1000 Zellen eines Rasters
/// 50 × 20, je eine gebogene Linie mit Hüllkurve und Zähnen dazwischen (Breite 1 pt).
fn comb_segments() -> Vec<WorldSegment> {
    let mut out = Vec::with_capacity(TOTAL);
    let seg = |a: [f32; 3], b: [f32; 3]| WorldSegment {
        a,
        b,
        color: COLOR,
        width_pt: 1.0,
        flags: 0,
    };
    for k in 0..COMBS {
        let (cx, cy) = (
            -1.0 + 2.0 * ((k % 50) as f32 + 0.5) / 50.0,
            -1.0 + 2.0 * ((k / 50) as f32 + 0.5) / 20.0,
        );
        // Bogen über die Zelle (0,03 breit, 0,06 hoch in Bildkoordinaten).
        let on = |t: f32, lift: f32| -> [f32; 3] {
            let x = cx + 0.015 * (2.0 * t - 1.0);
            let y = cy + 0.02 * (1.0 - (2.0 * t - 1.0).powi(2)) + lift;
            [x, y, 0.5]
        };
        let teeth = if k == COMBS - 1 { 140 } else { 120 };
        for i in 0..120 {
            out.push(seg(
                on(i as f32 / 120.0, 0.0),
                on((i + 1) as f32 / 120.0, 0.0),
            ));
        }
        for i in 0..119 {
            out.push(seg(
                on(i as f32 / 119.0, 0.02),
                on((i + 1) as f32 / 119.0, 0.02),
            ));
        }
        for i in 0..teeth {
            let t = i as f32 / teeth as f32;
            out.push(seg(on(t, 0.0), on(t, 0.02)));
        }
    }
    assert_eq!(out.len(), TOTAL);
    out
}

fn device(features: wgpu::Features) -> Option<(wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env()
            .unwrap_or(wgpu::Backends::PRIMARY | wgpu::Backends::GL),
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    let power = wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance);
    let adapter = match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: power,
        ..Default::default()
    })) {
        Ok(adapter) => adapter,
        Err(_) if std::env::var("PLANORA_NO_GPU").as_deref() == Ok("1") => {
            eprintln!("skipped: no GPU adapter");
            return None;
        }
        Err(e) => panic!("no GPU adapter ({e}); set PLANORA_NO_GPU=1 to skip"),
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("world stroke gpu timing"),
        required_features: features & adapter.features(),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("GPU device for the timing");
    Some((adapter, device, queue))
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn world_strokes_gpu_time() {
    let Some((adapter, device, queue)) = device(wgpu::Features::TIMESTAMP_QUERY) else {
        return;
    };
    let info = adapter.get_info();
    let stamps = device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    let real_gpu = matches!(
        info.device_type,
        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
    );

    let view = StrokeView {
        view_proj: Mat4::IDENTITY,
        size_px: Vec2::new(W as f32, H as f32),
        depth_bias: 0.0,
        pixels_per_point: 1.0,
        ortho_bias: None,
    };
    let strokes = Arc::new(WorldStrokes {
        segments: comb_segments(),
        version: 1,
    });
    let cb = ViewportCallback {
        moved: None,
        view_proj: Mat4::IDENTITY.to_cols_array_2d(),
        light_dir: [0.0, 0.0, 1.0],
        eye: [0.0, 0.0, 10.0],
        scene: Arc::new(SceneData::default()),
        scene_version: 1,
        grid: Vec::new(),
        canvases: Vec::new(),
        canvas_textures: Vec::new(),
        strokes: Vec::new(),
        world_strokes: Some(WorldStrokeDraw {
            strokes,
            uniform: WorldStrokeUniform::new(&view, None::<(DVec3, DVec3)>),
        }),
        slice: None,
        section: None,
        overlay: Default::default(),
        analysis: None,
        style: VisualStyle::default(),
        viewport_px: [W as f32, H as f32],
        pane: 0,
    };

    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new(
        &device,
        wgpu::TextureFormat::Rgba8Unorm,
        false,
    ));
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [W, H],
        pixels_per_point: 1.0,
    };
    let texture = |format, samples, usage| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("world stroke gpu timing"),
                size: wgpu::Extent3d {
                    width: W,
                    height: H,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let color = texture(format, MSAA_SAMPLES, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let resolved_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("world stroke gpu timing resolved"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let resolved = resolved_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let depth = texture(
        DEPTH_FORMAT,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );

    let query = stamps.then(|| {
        device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("world stroke stamps"),
            ty: wgpu::QueryType::Timestamp,
            count: 2,
        })
    });
    let resolve = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stamps resolve"),
        size: 16,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stamps readback"),
        size: 16,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let period = f64::from(queue.get_timestamp_period());

    let mut frame = |measure: bool| -> f64 {
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let extra = cb.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world stroke gpu timing"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    depth_slice: None,
                    resolve_target: Some(&resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: query.as_ref().map(|q| wgpu::RenderPassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let rect =
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(W as f32, H as f32));
            let info = egui::PaintCallbackInfo {
                viewport: rect,
                clip_rect: rect,
                pixels_per_point: 1.0,
                screen_size_px: [W, H],
            };
            cb.paint(info, &mut pass.forget_lifetime(), &resources);
        }
        if let Some(q) = &query {
            encoder.resolve_query_set(q, 0..2, &resolve, 0);
            encoder.copy_buffer_to_buffer(&resolve, 0, &readback, 0, 16);
        }
        let start = Instant::now();
        queue.submit(extra.into_iter().chain([encoder.finish()]));
        if query.is_some() && measure {
            readback
                .slice(..)
                .map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let wall_ms = start.elapsed().as_secs_f64() * 1e3;
        if query.is_none() || !measure {
            return wall_ms;
        }
        let ms = {
            let data = readback.slice(..).get_mapped_range().expect("mapped range");
            let t: [u64; 2] = [
                u64::from_le_bytes(data[0..8].try_into().unwrap()),
                u64::from_le_bytes(data[8..16].try_into().unwrap()),
            ];
            t[1].saturating_sub(t[0]) as f64 * period / 1e6
        };
        readback.unmap();
        ms
    };

    // Erstes Bild: Hochladen des Instanzpuffers und Pipelines; zählt nicht.
    frame(false);
    frame(false);
    let times: Vec<f64> = (0..FRAMES).map(|_| frame(true)).collect();
    let med = median(times.clone());
    let max = times.iter().cloned().fold(0.0, f64::max);
    // Plausibilität: Es wurde einmal hochgeladen und wirklich gezeichnet.
    drop(frame);
    assert_eq!(
        resources.get::<GpuScene>().unwrap().world_stroke_uploads(),
        1,
        "one upload for the one version"
    );
    let pixels = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("world stroke pixels"),
        size: u64::from(W * H * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    encoder.copy_texture_to_buffer(
        resolved_texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &pixels,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 4),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    pixels
        .slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let painted = pixels
        .slice(..)
        .get_mapped_range()
        .expect("mapped range")
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 100)
        .count();
    assert!(painted > 10_000, "only {painted} painted pixels");
    let how = if stamps {
        "GPU timestamps around the pass"
    } else {
        "CPU wall time around submit + poll (no TIMESTAMP_QUERY)"
    };
    eprintln!(
        "world strokes: {TOTAL} segments, {W}x{H}, adapter {:?} ({:?}, {:?}), {how}: \
         median {med:.3} ms, max {max:.3} ms over {FRAMES} frames, goal {GOAL_MS} ms, \
         {painted} painted pixels",
        info.name, info.device_type, info.backend
    );
    if !real_gpu {
        eprintln!(
            "skip assert: adapter is {:?}, not a discrete or integrated GPU",
            info.device_type
        );
        return;
    }
    assert!(
        med < GOAL_MS,
        "world strokes {med:.3} ms per frame, goal {GOAL_MS} ms"
    );
}
