//! TP 10 Rest Task 3: feste Szene für Referenzbilder der Analyse. Ein Quader mit
//! NURBS-Deckel (Grad 9, [`super::degree_nine_box`]) und eine Kugel daneben, feste Kamera,
//! 128×128, gezeichnet über `GpuScene` mit einer frei wählbaren Quelle des Analyse-Shaders
//! ([`GpuScene::new_with_analysis_source`]). Die Zugänglichkeit (Stufe 6) rendert ihre
//! Tiefenkarte mit dem echten `AccessDepthPass` (über `AnalysisDraw::access`).

use super::{degree_nine_box, gpu, gpu_lock, opts, tol};
use egui_wgpu::wgpu;
use glam::Vec3;
use planora_kernel::Solid;
use planora_math::{DMat4, DVec3};
use planora_mesh::{Mesh, tessellate};
use planora_render::OrbitCamera;
use planora_render::access_map::{AccessLayerInput, AccessMaps};
use planora_render::analysis::{
    AccessLook, AnalysisBody, AnalysisData, AnalysisGroup, AnalysisLimits, AnalysisParams,
    CurvatureLook, CurvatureMode, DraftLook, StripeDirection, StripeFrame, ZebraLook,
    build_analysis, exact_from,
};
use planora_render::gpu::{AnalysisDraw, DEPTH_FORMAT, GpuScene, MSAA_SAMPLES, ViewportCallback};
use planora_render::{Highlight, Palette};
use std::sync::{Arc, OnceLock};

/// Seitenlänge der Referenzbilder (quadratisch).
pub const REFERENCE_SIZE: u32 = 128;

/// Daten der festen Szene (einmal je Testprogramm).
struct ReferenceScene {
    data: Arc<AnalysisData>,
    access: Arc<AccessMaps>,
    cam: OrbitCamera,
}

fn world_positions(mesh: &Mesh) -> Vec<[f32; 3]> {
    mesh.positions
        .iter()
        .map(|p| p.as_vec3().to_array())
        .collect()
}

fn reference_scene() -> &'static ReferenceScene {
    static SCENE: OnceLock<ReferenceScene> = OnceLock::new();
    SCENE.get_or_init(|| {
        let (nurbs_box, _) = degree_nine_box();
        let sphere: Solid = planora_kernel::primitives::make_sphere(4.0, &tol())
            .expect("sphere")
            .transformed(&DMat4::from_translation(DVec3::new(17.0, 5.0, 4.0)))
            .expect("placed sphere");
        let meshes: Vec<Mesh> = [&nurbs_box, &sphere]
            .iter()
            .map(|s| tessellate(s, &opts(0.05)).expect("tessellation"))
            .collect();
        let solids = [&nurbs_box, &sphere];
        let bodies: Vec<AnalysisBody> = meshes
            .iter()
            .zip(solids)
            .enumerate()
            .map(|(body, (mesh, solid))| AnalysisBody {
                body,
                mesh,
                solid: Some(solid),
                slot: 0,
                curvature: None,
            })
            .collect();
        let data = build_analysis(
            &bodies,
            &Highlight::default(),
            &[],
            &[],
            &Palette::dark(),
            &AnalysisLimits::default(),
        );
        // Zugänglichkeit von oben, leicht nach −x geneigt: beide Körper verdecken.
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        for mesh in &meshes {
            let base = positions.len() as u32;
            positions.extend(world_positions(mesh));
            indices.extend(mesh.indices.iter().map(|i| base + i));
        }
        let access = AccessMaps {
            key: 1,
            layers: vec![AccessLayerInput {
                direction: Vec3::new(-0.3, 0.0, 1.0).normalize(),
                positions: Arc::new(positions),
                indices: Arc::new(indices),
            }],
        };
        let mut cam = OrbitCamera::default();
        cam.set_viewport(REFERENCE_SIZE as f32, REFERENCE_SIZE as f32);
        cam.look_along(Vec3::new(0.8, -1.0, 0.9), Vec3::Z);
        cam.frame_bounds(Vec3::new(0.0, 0.0, 0.0), Vec3::new(21.0, 10.0, 11.0));
        // Einpassen lässt viel Rand (Kugel um den Quader); näher heran, damit die Körper das
        // Bild füllen.
        cam.distance *= 0.55;
        ReferenceScene {
            data: Arc::new(data),
            access: Arc::new(access),
            cam,
        }
    })
}

/// Parameter der Modusstufe `mode` (0 Zebra, 1–4 Krümmung, 5 Entformschräge,
/// 6 Zugänglichkeit), feste Werte; hohe Qualität, wo es sie gibt.
pub fn reference_params(mode: u32, cam: &OrbitCamera) -> AnalysisParams {
    let curvature = |mode| {
        AnalysisParams::curvature(&CurvatureLook {
            mode,
            opacity: 1.0,
            high_quality: true,
        })
    };
    match mode {
        0 => AnalysisParams::zebra(&ZebraLook {
            direction: StripeDirection::Vertical,
            repetitions: 12,
            opacity: 1.0,
            high_quality: true,
            frame: StripeFrame::from_camera(cam),
        }),
        1 => curvature(CurvatureMode::Gauss {
            bands: true,
            factor: planora_render::analysis::gauss_factor(10.0, 50),
        }),
        2 => curvature(CurvatureMode::PrincipalMin { limit: 0.2 }),
        3 => curvature(CurvatureMode::PrincipalMax { limit: 0.3 }),
        4 => curvature(CurvatureMode::MinRadius {
            min_radius: 3.0,
            tool_radius: 5.0,
        }),
        5 => AnalysisParams::draft(&DraftLook {
            direction: Vec3::Z,
            angle_neg: -10.0,
            angle_pos: 10.0,
            tolerance: Some((-3.0, 3.0)),
            opacity: 1.0,
            high_quality: true,
        }),
        6 => AnalysisParams::access(&AccessLook {
            layers: [0, -1],
            opacity: 1.0,
        }),
        _ => panic!("unknown analysis mode {mode}"),
    }
}

/// Ob das Gerät den exakten Weg (Speicherpuffer im Fragment-Shader) kann; `None` ohne GPU.
pub fn exact_supported() -> Option<bool> {
    let (adapter, device, _) = gpu()?;
    Some(exact_from(&adapter, &device))
}

/// Grafikkarte und Schnittstelle des Testgeräts, z. B. `NVIDIA GeForce RTX 5080 (Vulkan)`;
/// `None` ohne GPU.
pub fn adapter_label() -> Option<String> {
    let (adapter, _, _) = gpu()?;
    let info = adapter.get_info();
    Some(format!("{} ({:?})", info.name, info.backend))
}

/// Zeichnet die feste Szene mit der Modusstufe `mode` und dem Analyse-Shader aus `source` als
/// Pipeline der Gruppe von `mode` (exakter Weg) und gibt die Pixel zurück: RGBA8, Zeilen von oben, 128×128×4 Byte, schwarzer
/// Hintergrund. Leer ohne GPU (`PLANORA_NO_GPU=1`).
pub fn render_analysis_mode(mode: u32, source: &str) -> Vec<u8> {
    use egui_wgpu::CallbackTrait;
    let Some((_, device, queue)) = gpu() else {
        return Vec::new();
    };
    let _serial = gpu_lock();
    let scene = reference_scene();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let size = REFERENCE_SIZE;
    let mut resources = egui_wgpu::CallbackResources::default();
    resources.insert(GpuScene::new_with_analysis_source(
        &device,
        format,
        true,
        AnalysisGroup::of_kind(mode),
        source,
    ));
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [size, size],
        pixels_per_point: 1.0,
    };
    let cam = &scene.cam;
    let cb = ViewportCallback {
        moved: None,
        view_proj: cam.view_proj().to_cols_array_2d(),
        light_dir: cam.light_dir().to_array(),
        eye: cam.eye().to_array(),
        scene: Arc::new(planora_render::SceneData::default()),
        scene_version: 1,
        grid: Vec::new(),
        canvases: Vec::new(),
        canvas_textures: Vec::new(),
        strokes: Vec::new(),
        world_strokes: None,
        slice: None,
        section: None,
        overlay: Default::default(),
        analysis: Some(AnalysisDraw {
            data: scene.data.clone(),
            geometry_version: 1,
            look_version: 1,
            params: vec![reference_params(mode, cam)],
            access: (mode == 6).then(|| scene.access.clone()),
        }),
        style: planora_render::VisualStyle::default(),
        viewport_px: [size as f32, size as f32],
        pane: 0,
    };
    let texture = |label: &str, format, samples, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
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
        "reference color",
        format,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let resolved = texture(
        "reference resolved",
        format,
        1,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = texture(
        "reference depth",
        DEPTH_FORMAT,
        MSAA_SAMPLES,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
    let (color_view, resolved_view, depth_view) = (view(&color), view(&resolved), view(&depth));
    let mut encoder =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    let extra = cb.prepare(&device, &queue, &screen, &mut encoder, &mut resources);
    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("reference"),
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
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(size as f32));
        let info = egui::PaintCallbackInfo {
            viewport: rect,
            clip_rect: rect,
            pixels_per_point: 1.0,
            screen_size_px: [size, size],
        };
        cb.paint(info, &mut pass.forget_lifetime(), &resources);
    }
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("reference readback"),
        size: u64::from(size * size * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        resolved.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(size),
            },
        },
        wgpu::Extent3d {
            width: size,
            height: size,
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
    let pixels = readback.slice(..).get_mapped_range().expect("mapped range");
    pixels.to_vec()
}
