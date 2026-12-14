//! Gemeinsame Körper der Analyse-Tests (Zebra, `analysis_scene.rs` und folgende). Die
//! NURBS-Körper stehen nur einmal in `planora-mesh/tests/nurbs_common/mod.rs` und werden hier
//! eingebunden, nicht kopiert. Dazu die GPU-Helfer der Compute-Proben (`analysis_gpu.rs`,
//! Streifen-Tests).

#![allow(dead_code, unused_imports)]

#[path = "../../../planora-mesh/tests/nurbs_common/mod.rs"]
mod nurbs_common;

pub use nurbs_common::*;

/// Quellen des Analyse-Shaders je Art (Messung und Vergleich, TP 10 Rest Task 3).
pub mod kinds;
/// Feste Szene der Referenzbilder ([`render::render_analysis_mode`]).
pub mod render;

use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt as _;

/// Hält die Proben eines Testprogramms nacheinander: mit mehreren Geräten und gleichzeitigem
/// Übersetzen aus mehreren Test-Threads bricht der D3D12-Shaderübersetzer (FXC) sporadisch ab
/// („compilation aborted unexpectedly“). Darum ein Gerät je Testprogramm und eine Sperre um
/// jede Probe.
static GPU_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

type Gpu = (wgpu::Adapter, wgpu::Device, wgpu::Queue);

static GPU: std::sync::OnceLock<Option<Gpu>> = std::sync::OnceLock::new();

/// Grafikkarte für die Compute-Proben (ein Gerät je Testprogramm). Ohne Adapter scheitert der
/// Test, außer `PLANORA_NO_GPU=1` ist gesetzt (dann `None`, der Test überspringt sich).
pub fn gpu() -> Option<Gpu> {
    GPU.get_or_init(open_gpu).clone()
}

/// Sperre für GPU-Arbeit außerhalb von [`run_compute`] (etwa Pipelines anlegen), aus demselben
/// Grund wie dort.
pub fn gpu_lock() -> std::sync::MutexGuard<'static, ()> {
    GPU_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Instanz und Adapter wie egui-wgpu 0.37 beim Programmstart: Backends, Flags und
/// DX12-Compiler aus der Umgebung (`WGPU_BACKEND`, `WGPU_DX12_COMPILER`, …), sonst
/// Vulkan/DX12/Metal und GL, und die leistungsstarke Grafik (`WGPU_POWER_PREF` ändert das).
/// So prüfen die Tests das Backend und die Karte, die auch das Programm nähme, und CI bzw. ein
/// Entwickler kann sie fest wählen. Nur für Tests (das Programm wertet sie nicht aus):
/// `WGPU_ADAPTER_NAME` wählt einen bestimmten Adapter, `WGPU_FORCE_FALLBACK_ADAPTER=1` den
/// Software-Adapter (unter DX12: WARP).
fn open_gpu() -> Option<Gpu> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::from_env()
            .unwrap_or(wgpu::Backends::PRIMARY | wgpu::Backends::GL),
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display: None,
    });
    let fallback = std::env::var("WGPU_FORCE_FALLBACK_ADAPTER").as_deref() == Ok("1");
    let chosen =
        match pollster::block_on(wgpu::util::initialize_adapter_from_env(&instance, None)) {
            Ok(named) if !fallback => Ok(named),
            _ => pollster::block_on(
                instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::from_env()
                        .unwrap_or(wgpu::PowerPreference::HighPerformance),
                    force_fallback_adapter: fallback,
                    compatible_surface: None,
                    ..Default::default()
                }),
            ),
        };
    let adapter = match chosen {
        Ok(adapter) => adapter,
        Err(_) => {
            if std::env::var("PLANORA_NO_GPU").as_deref() == Ok("1") {
                eprintln!("skipped: no GPU adapter");
                return None;
            }
            panic!("no GPU adapter; set PLANORA_NO_GPU=1 to skip");
        }
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("analysis probe"),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("GPU device for the probe");
    Some((adapter, device, queue))
}

/// Eintrag eines Bind-Gruppen-Layouts: Speicherpuffer für den Compute-Einstieg.
pub fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// Führt den Compute-Einstieg `entry` aus `source` aus und liest das Ergebnis.
///
/// `layout[g]` sind die Einträge der Bind-Gruppe `g` (ausdrückliches Layout, nicht
/// `layout: None`, das unbenutzte Bindungen verwerfen würde), `buffers[g][k]` die Daten zum
/// Eintrag `layout[g][k]`. Genau ein Eintrag ist ein schreibbarer Speicherpuffer: das Ergebnis
/// mit `out_len` Werten `vec4<f32>`; seine Daten müssen leer sein. Leere Eingabepuffer werden
/// durch 16 Byte Platzhalter ersetzt (Puffer dürfen nicht leer gebunden werden). Ein Thread je
/// Ergebniswert, Arbeitsgruppen zu 64.
pub fn run_compute(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    source: &str,
    entry: &str,
    layout: &[&[wgpu::BindGroupLayoutEntry]],
    buffers: &[&[&[u8]]],
    out_len: usize,
) -> Vec<[f32; 4]> {
    assert_eq!(
        layout.len(),
        buffers.len(),
        "one buffer list per bind group"
    );
    assert!(out_len > 0, "the probe needs at least one result");
    let _serial = GPU_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let out_size = (out_len * 16) as wgpu::BufferAddress;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("analysis probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let group_layouts: Vec<wgpu::BindGroupLayout> = layout
        .iter()
        .map(|entries| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("analysis probe"),
                entries,
            })
        })
        .collect();
    let mut output: Option<wgpu::Buffer> = None;
    let group_buffers: Vec<Vec<wgpu::Buffer>> = layout
        .iter()
        .zip(buffers)
        .map(|(entries, data)| {
            assert_eq!(entries.len(), data.len(), "one buffer per layout entry");
            entries
                .iter()
                .zip(data.iter())
                .map(|(e, bytes)| {
                    let writable = matches!(
                        e.ty,
                        wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: false },
                            ..
                        }
                    );
                    if writable {
                        assert!(bytes.is_empty(), "the result buffer takes no data");
                        assert!(output.is_none(), "exactly one result buffer");
                        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("analysis probe result"),
                            size: out_size,
                            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                            mapped_at_creation: false,
                        });
                        output = Some(buffer.clone());
                        buffer
                    } else {
                        let placeholder = [0u8; 16];
                        let contents = if bytes.is_empty() {
                            &placeholder[..]
                        } else {
                            bytes
                        };
                        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("analysis probe input"),
                            contents,
                            usage: wgpu::BufferUsages::STORAGE,
                        })
                    }
                })
                .collect()
        })
        .collect();
    let output = output.expect("exactly one result buffer");
    let groups: Vec<wgpu::BindGroup> = group_layouts
        .iter()
        .zip(layout)
        .zip(&group_buffers)
        .map(|((bgl, entries), bufs)| {
            let bind: Vec<wgpu::BindGroupEntry> = entries
                .iter()
                .zip(bufs)
                .map(|(e, b)| wgpu::BindGroupEntry {
                    binding: e.binding,
                    resource: b.as_entire_binding(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("analysis probe"),
                layout: bgl,
                entries: &bind,
            })
        })
        .collect();
    let layouts: Vec<Option<&wgpu::BindGroupLayout>> = group_layouts.iter().map(Some).collect();
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("analysis probe"),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("analysis probe"),
        layout: Some(&pipeline_layout),
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("analysis probe readback"),
        size: out_size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        for (g, group) in groups.iter().enumerate() {
            pass.set_bind_group(g as u32, group, &[]);
        }
        pass.dispatch_workgroups(out_len.div_ceil(64) as u32, 1, 1);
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
    let view = slice.get_mapped_range().expect("mapped probe result");
    let values: Vec<[f32; 4]> = bytemuck::cast_slice(&view).to_vec();
    drop(view);
    readback.unmap();
    values
}

/// Vollring (eine Torusfläche, zwei Nähte, v über [0, 2π]), Achse z, Mitte im Ursprung
/// (Krümmung Task 5; Aufbau wie `torus_solid` in `planora-drawing/tests/common/model.rs`).
pub fn torus_solid(major: f64, minor: f64) -> planora_kernel::Solid {
    use planora_kernel::{Curve, Face, HalfEdge, Loop, Solid, Surface, UvRect, validate};
    use planora_math::{DVec3, Frame, TAU};
    let mut s = Solid::new();
    let v = s.add_vertex(DVec3::new(major + minor, 0.0, 0.0));
    // Meridiankreis bei u = 0: Punkt(t) = Torus(u = 0, v = t).
    let meridian = Frame {
        origin: DVec3::new(major, 0.0, 0.0),
        x: DVec3::X,
        y: DVec3::Z,
        z: -DVec3::Y,
    };
    let e_v = s.add_edge(
        Curve::Circle {
            frame: meridian,
            radius: minor,
        },
        0.0,
        TAU,
        v,
        v,
    );
    // Äußerer Parallelkreis bei v = 0: Punkt(t) = Torus(u = t, v = 0).
    let e_u = s.add_edge(
        Curve::Circle {
            frame: Frame::WORLD,
            radius: major + minor,
        },
        0.0,
        TAU,
        v,
        v,
    );
    let he = |edge, forward| HalfEdge { edge, forward };
    s.add_face(Face {
        surface: Surface::Torus {
            frame: Frame::WORLD,
            major,
            minor,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![he(e_u, true), he(e_v, true), he(e_u, false), he(e_v, false)],
        },
        inner: vec![],
        patch: Some(UvRect {
            u0: 0.0,
            u1: TAU,
            v0: 0.0,
            v1: TAU,
        }),
        tag: None,
    });
    s.seal();
    validate(&s).expect("valid torus");
    s
}

/// TP 10 Paket 3 Task 6: rationale Fläche vom Grad 9 × 3 (9 ist der höchste Grad des Kernels,
/// `planora_math::nurbs::MAX_DEGREE`) über dem Quadrat [0, 10]² mit einer Beule
/// z = 10 + c·x(10 − x)·y(10 − y) (Bernstein-Koeffizienten), Gewichte innen 1,25. Die Ränder
/// hängen nur an den Randpunkten: sie sind die geraden Kanten des Quadrats auf z = 10.
pub fn degree_nine_surface() -> planora_kernel::Surface {
    use planora_math::DVec3;
    use planora_math::nurbs::NurbsSurface;
    let (p, q) = (9usize, 3usize);
    let (nu, nv) = (p + 1, q + 1);
    let bump = 0.002;
    let mut control = Vec::new();
    let mut weights = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let (fi, fj) = (i as f64, j as f64);
            let bx = 100.0 * fi * (p as f64 - fi) / (p * (p - 1)) as f64;
            let by = 100.0 * fj * (q as f64 - fj) / (q * (q - 1)) as f64;
            control.push(DVec3::new(
                10.0 * fi / p as f64,
                10.0 * fj / q as f64,
                10.0 + bump * bx * by,
            ));
            let inner = i > 0 && i < p && j > 0 && j < q;
            weights.push(if inner { 1.25 } else { 1.0 });
        }
    }
    let clamped = |d: usize| -> Vec<f64> {
        std::iter::repeat_n(0.0, d + 1)
            .chain(std::iter::repeat_n(1.0, d + 1))
            .collect()
    };
    let ns = NurbsSurface::new(p, q, clamped(p), clamped(q), nu, nv, control, weights)
        .expect("degree 9 x 3 surface");
    planora_kernel::Surface::nurbs(ns, false, false).expect("degree 9 x 3 face")
}

/// Würfel 10 ab dem Ursprung, dessen Deckfläche (z = 10) [`degree_nine_surface`] ist; dazu die
/// Kennung dieser Fläche.
pub fn degree_nine_box() -> (
    planora_kernel::Solid,
    planora_kernel::Id<planora_kernel::Face>,
) {
    use planora_kernel::{Surface, UvRect};
    use planora_math::DVec3;
    let mut solid = box_solid(DVec3::splat(10.0), DVec3::ZERO);
    let id = solid
        .faces
        .iter()
        .find(|(_, f)| {
            matches!(&f.surface, Surface::Plane { frame }
                if (frame.origin.z - 10.0).abs() < 1e-9 && frame.z.z.abs() > 0.99)
        })
        .map(|(id, _)| id)
        .expect("top face of the box");
    let surface = degree_nine_surface();
    let f = &solid.faces[id];
    let at = DVec3::new(5.0, 5.0, 10.0);
    let (ou, ov) = f.surface.project(at);
    let outward = f.surface.normal(ou, ov) * if f.same_sense { 1.0 } else { -1.0 };
    let same_sense = surface.normal(0.5, 0.5).dot(outward) > 0.0;
    let f = &mut solid.faces[id];
    f.surface = surface;
    f.same_sense = same_sense;
    f.patch = Some(UvRect {
        u0: 0.0,
        u1: 1.0,
        v0: 0.0,
        v1: 1.0,
    });
    (solid, id)
}
