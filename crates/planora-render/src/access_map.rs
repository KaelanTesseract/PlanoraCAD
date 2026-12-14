//! Tiefenkarten der Zugänglichkeit (Entformung Task 6): je Ebene eine orthografische
//! Tiefenkarte aus der Zugriffsrichtung, wie bei einer Schattenkarte. Der Analyse-Shader prüft
//! je Pixel gegen sie (`access.wgsl`).

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt as _;
use glam::{DVec3, Mat4, Vec3};
use std::sync::Arc;

/// Höchstens so viele Ebenen (Zugänglichkeitsanalysen je Richtung) zugleich, wenn der
/// Grafikspeicher reicht (TP 10 Paket 3, P3-17).
pub const MAX_ACCESS_LAYERS: usize = 8;
/// Frühere Grenze: so viele Ebenen, wenn die Textur mit mehr Ebenen auch in der kleinsten
/// Kantenlänge nicht angelegt werden kann ([`access_layer_attempts`]).
pub const ACCESS_FALLBACK_LAYERS: usize = 4;
/// Kantenlänge der Karte in Texeln, höchstens `max_texture_dimension_2d` ([`access_map_size`]).
pub const ACCESS_MAP_SIZE: u32 = 4096;
/// Rand der Karte je Seite als Anteil der größeren Kante (dazu 2 Texel).
pub const ACCESS_MAP_MARGIN: f32 = 0.02;
/// Der geprüfte Punkt rückt so viele Texel entlang seiner Normale heraus (`access.wgsl`).
pub const ACCESS_NORMAL_OFFSET_TEXELS: f32 = 1.5;
/// Spielraum der Tiefe in Texeln (`access.wgsl`).
pub const ACCESS_DEPTH_BIAS_TEXELS: f32 = 1.0;

/// Rand der Tiefe je Seite als Anteil des Bereichs, mindestens [`ACCESS_DEPTH_MARGIN_MIN`] mm.
const ACCESS_DEPTH_MARGIN: f64 = 0.01;
const ACCESS_DEPTH_MARGIN_MIN: f64 = 1e-3;

/// Format der Karten.
pub const ACCESS_DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Art der Bindung der Kartentextur im Analyse-Shader: ungefilterte Gleitkommatextur (WebGPU
/// erlaubt dafür Tiefenformate). Mit `TextureSampleType::Depth` bräuchte der Shader
/// `texture_depth_2d_array`, und `textureLoad` daraus gibt es unter OpenGL nicht.
pub const ACCESS_SAMPLE_TYPE: wgpu::TextureSampleType =
    wgpu::TextureSampleType::Float { filterable: false };

/// WGSL des Tiefendurchgangs (nur Eckpunkte).
pub const ACCESS_DEPTH_WGSL: &str = include_str!("access_depth.wgsl");

/// Eine Ebene: Zugriffsrichtung (Einheitsvektor, das Werkzeug kommt von der +d-Seite) und die
/// verdeckenden Dreiecke in Weltkoordinaten. Ebenen mit demselben Netz (dieselben `Arc`, etwa
/// „Beide“) laden es nur einmal hoch ([`mesh_groups`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessLayerInput {
    pub direction: Vec3,
    pub positions: Arc<Vec<[f32; 3]>>,
    pub indices: Arc<Vec<u32>>,
}

/// Alle Ebenen eines Bildes (höchstens [`MAX_ACCESS_LAYERS`]). Die Karten entstehen nur neu,
/// wenn sich `key` ändert (Geometrie, Richtungen, Seiten, sichtbare Körper; nicht die Kamera).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessMaps {
    pub key: u64,
    pub layers: Vec<AccessLayerInput>,
}

/// Je Ebene von `maps` der Index der ersten Ebene mit demselben Netz (`Arc::ptr_eq` von
/// Eckpunkten und Indizes); gleicher Inhalt in eigenen `Arc` zählt als eigenes Netz.
pub fn mesh_groups(maps: &AccessMaps) -> Vec<usize> {
    let layers = &maps.layers;
    layers
        .iter()
        .enumerate()
        .map(|(k, a)| {
            layers[..k]
                .iter()
                .position(|b| {
                    Arc::ptr_eq(&a.positions, &b.positions) && Arc::ptr_eq(&a.indices, &b.indices)
                })
                .unwrap_or(k)
        })
        .collect()
}

/// Abbildung einer Ebene: Welt → Karte (`x, y` in −1..1, `z = (s_max − s) / (s_max − s_min)`),
/// Texelgröße und Tiefenbereich `s_max − s_min` in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccessFrame {
    pub view_proj: Mat4,
    pub texel: f32,
    pub depth_range: f32,
}

/// Uniform `AccessMaps` in `access.wgsl` (Bindung 5): je Ebene Abbildung und
/// `scale = [Texel, s_max − s_min, 0, 0]`; nicht gerenderte Ebenen bleiben 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct AccessMapsUniform {
    pub view_proj: [[[f32; 4]; 4]; MAX_ACCESS_LAYERS],
    pub scale: [[f32; 4]; MAX_ACCESS_LAYERS],
}

/// Kantenlänge der Karten auf diesem Gerät.
pub fn access_map_size(limits: &wgpu::Limits) -> u32 {
    ACCESS_MAP_SIZE.min(limits.max_texture_dimension_2d)
}

/// Fester Vektor senkrecht zu `d`: Kreuzprodukt mit X, bei fast paralleler Richtung mit Y.
fn any_orthogonal(d: DVec3) -> DVec3 {
    if d.x.abs() > 0.9 {
        d.cross(DVec3::Y)
    } else {
        d.cross(DVec3::X)
    }
}

/// Abbildung der Ebene mit Richtung `direction` über die Eckpunkte `positions` der Verdecker
/// für eine Karte mit `size` Texeln Kante. Basis `right = normalize(any_orthogonal(d))`,
/// `up = d × right`; das xy-Rechteck wächst je Seite um 2 % der größeren Kante plus 2 Texel und
/// wird quadratisch, der Tiefenbereich je Seite um 1 % (mindestens 1e-3 mm).
pub fn access_frame(direction: Vec3, positions: &[[f32; 3]], size: u32) -> AccessFrame {
    let d = direction.as_dvec3().normalize_or(DVec3::Z);
    let right = any_orthogonal(d).normalize();
    let up = d.cross(right);
    let mut lo = DVec3::splat(f64::MAX);
    let mut hi = DVec3::splat(f64::MIN);
    for p in positions {
        let p = Vec3::from(*p).as_dvec3();
        let v = DVec3::new(p.dot(right), p.dot(up), p.dot(d));
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if positions.is_empty() {
        lo = DVec3::ZERO;
        hi = DVec3::ZERO;
    }
    let size = f64::from(size.max(8));
    let larger = (hi.x - lo.x).max(hi.y - lo.y).max(ACCESS_DEPTH_MARGIN_MIN);
    // Kante = größere + 2 · (Rand · größere + 2 · Kante / size).
    let edge = larger * (1.0 + 2.0 * f64::from(ACCESS_MAP_MARGIN)) / (1.0 - 4.0 / size);
    let half = edge / 2.0;
    let (cx, cy) = ((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let margin = (ACCESS_DEPTH_MARGIN * (hi.z - lo.z)).max(ACCESS_DEPTH_MARGIN_MIN);
    let s_max = hi.z + margin;
    let range = hi.z - lo.z + 2.0 * margin;
    let row = |axis: DVec3, scale: f64, offset: f64| {
        [
            (axis.x * scale) as f32,
            (axis.y * scale) as f32,
            (axis.z * scale) as f32,
            (offset * scale) as f32,
        ]
    };
    let rows = [
        row(right, 1.0 / half, -cx),
        row(up, 1.0 / half, -cy),
        row(-d, 1.0 / range, s_max),
        [0.0, 0.0, 0.0, 1.0],
    ];
    AccessFrame {
        view_proj: Mat4::from_cols_array_2d(&rows).transpose(),
        texel: (edge / size) as f32,
        depth_range: range as f32,
    }
}

/// Kartentextur `size × size × layers` (`Depth32Float`), zum Rendern und Lesen.
pub fn create_access_texture(device: &wgpu::Device, size: u32, layers: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("planora-access-maps"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: ACCESS_DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// Kantenlängen, die nacheinander versucht werden: erst `size`, dann 2048 und 1024 (soweit
/// kleiner).
pub fn access_fallback_sizes(size: u32) -> Vec<u32> {
    let mut sizes = vec![size];
    sizes.extend([2048, 1024].into_iter().filter(|&s| s < size));
    sizes
}

/// Ebenenzahlen der Kartentextur, die nacheinander versucht werden (je mit allen Kantenlängen
/// aus [`access_fallback_sizes`]): erst `layers`, bei mehr als [`ACCESS_FALLBACK_LAYERS`] danach
/// diese frühere Grenze.
pub fn access_layer_attempts(layers: u32) -> Vec<u32> {
    let fallback = ACCESS_FALLBACK_LAYERS as u32;
    if layers > fallback {
        vec![layers, fallback]
    } else {
        vec![layers]
    }
}

/// Speicher der Karten in Byte: `layers × size² × 4` (`Depth32Float`).
pub fn access_texture_bytes(size: u32, layers: u32) -> u64 {
    u64::from(layers) * u64::from(size) * u64::from(size) * 4
}

/// Wie [`create_access_texture`], fängt aber Speichermangel ab: bei Fehler die nächstkleinere
/// Kantenlänge ([`access_fallback_sizes`]). `None`, wenn auch die kleinste nicht passt; sonst
/// Textur und tatsächliche Kantenlänge.
pub fn create_access_texture_checked(
    device: &wgpu::Device,
    size: u32,
    layers: u32,
) -> Option<(wgpu::Texture, u32)> {
    for size in access_fallback_sizes(size) {
        let scope = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = create_access_texture(device, size, layers);
        match pollster::block_on(scope.pop()) {
            None => return Some((texture, size)),
            Some(error) => crate::protokoll::warn(&format!(
                "accessibility maps: {size}x{size}x{layers} texture failed ({error})"
            )),
        }
    }
    None
}

/// Ansicht der Kartentextur als `texture_2d_array<f32>` (Bindung 4, [`ACCESS_SAMPLE_TYPE`]).
pub fn access_texture_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("planora-access-maps"),
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

/// Pipeline des Tiefendurchgangs: nur Eckpunkte (`access_depth.wgsl`), `Depth32Float`,
/// Vergleich `Less`, ohne Cull. Von [`crate::gpu::GpuScene`] und den Tests gemeinsam genutzt.
pub struct AccessDepthPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

impl AccessDepthPass {
    pub fn new(device: &wgpu::Device) -> AccessDepthPass {
        Self::new_cached(device, None)
    }

    /// Wie [`AccessDepthPass::new`], mit einem Pipeline-Cache.
    pub fn new_cached(
        device: &wgpu::Device,
        cache: Option<&wgpu::PipelineCache>,
    ) -> AccessDepthPass {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("planora-access-depth"),
            source: wgpu::ShaderSource::Wgsl(ACCESS_DEPTH_WGSL.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("planora-access-depth"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("planora-access-depth"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("planora-access-depth"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_access_depth"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<[f32; 3]>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x3,
                        offset: 0,
                        shader_location: 0,
                    }],
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: ACCESS_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });
        AccessDepthPass { pipeline, layout }
    }

    /// Rendert jede Ebene von `maps` in die gleichnamige Ebene von `target` (Kante `size`;
    /// Ebenen über die Textur hinaus entfallen) und liefert das Uniform dazu. Jede Ebene wird
    /// erst auf 1,0 geleert; unbenutzte Ebenen der Textur bleiben unberührt.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        maps: &AccessMaps,
        size: u32,
        target: &wgpu::Texture,
    ) -> AccessMapsUniform {
        let mut uniform = AccessMapsUniform::zeroed();
        let layers = (target.depth_or_array_layers() as usize).min(MAX_ACCESS_LAYERS);
        let groups = mesh_groups(maps);
        // Je Netz ein Pufferpaar (bei der ersten Ebene der Gruppe angelegt, danach geteilt).
        let mut meshes: Vec<Option<(wgpu::Buffer, wgpu::Buffer, u32)>> = Vec::new();
        for (k, input) in maps.layers.iter().take(layers).enumerate() {
            let frame = access_frame(input.direction, &input.positions, size);
            uniform.view_proj[k] = frame.view_proj.to_cols_array_2d();
            uniform.scale[k] = [frame.texel, frame.depth_range, 0.0, 0.0];
            let view = target.create_view(&wgpu::TextureViewDescriptor {
                label: Some("planora-access-layer"),
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: k as u32,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let view_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("planora-access-view"),
                contents: bytemuck::bytes_of(&uniform.view_proj[k]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("planora-access-depth"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view_buffer.as_entire_binding(),
                }],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("planora-access-depth"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mesh = if groups[k] == k {
                upload_mesh(device, input)
            } else {
                // Gleiches Netz wie eine frühere Ebene (etwa „Beide“): deren Puffer.
                meshes[groups[k]].clone()
            };
            meshes.push(mesh.clone());
            let Some((vertices, indices, count)) = mesh else {
                continue;
            };
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..count, 0, 0..1);
        }
        uniform
    }
}

/// Eckpunkt- und Indexpuffer einer Ebene mit der Indexzahl; `None` ohne Dreiecke (oder mit mehr
/// Indizes als `u32` fasst).
fn upload_mesh(
    device: &wgpu::Device,
    input: &AccessLayerInput,
) -> Option<(wgpu::Buffer, wgpu::Buffer, u32)> {
    let count = u32::try_from(input.indices.len()).ok()?;
    if count == 0 || input.positions.is_empty() {
        return None;
    }
    let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("planora-access-vertices"),
        contents: bytemuck::cast_slice(input.positions.as_slice()),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("planora-access-indices"),
        contents: bytemuck::cast_slice(input.indices.as_slice()),
        usage: wgpu::BufferUsages::INDEX,
    });
    Some((vertices, indices, count))
}
