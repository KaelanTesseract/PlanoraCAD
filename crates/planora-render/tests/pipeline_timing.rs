//! Task 12 (N9): Messung, wie lange der Bau aller Szene-Pipelines beim Programmstart dauert.
//! Gemessen wird mit Instanz, Adapter und Gerät so, wie egui-wgpu 0.37 sie beim Start wählt
//! (Backends `PRIMARY | GL`, Leistungswahl `HighPerformance`, Gerät mit `adapter.limits()`).
//! Der Test ist `ignored` und nur für Messläufe im Release-Bau gedacht:
//! `cargo nextest run -p planora-render --cargo-profile release --run-ignored only --no-capture
//! -E 'test(=pipeline_timing::scene_pipelines_build_time)'`

use egui_wgpu::wgpu;
use planora_render::analysis::exact_from;
use planora_render::gpu::GpuScene;
use std::time::Instant;

#[test]
#[ignore = "Messlauf, nur bei Bedarf"]
fn scene_pipelines_build_time() {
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
            return;
        }
        Err(e) => panic!("no GPU adapter ({e}); set PLANORA_NO_GPU=1 to skip"),
    };
    let (device, _queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("pipeline timing"),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("GPU device for the timing");
    let info = adapter.get_info();
    let exact = exact_from(&adapter, &device);
    let start = Instant::now();
    let scene = GpuScene::new(&device, wgpu::TextureFormat::Bgra8Unorm, exact);
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    drop(scene);
    eprintln!(
        "pipelines: backend {:?}, adapter {}, {:.1} ms",
        info.backend, info.name, ms
    );
}
