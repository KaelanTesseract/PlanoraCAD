//! Task 12 (N9): Messung, wie lange der Bau aller Szene-Pipelines beim Programmstart dauert.
//! Gemessen wird mit Instanz, Adapter und Gerät so, wie egui-wgpu 0.37 sie beim Start wählt
//! (Backends `PRIMARY | GL`, Leistungswahl `HighPerformance`, Gerät mit `adapter.limits()`).
//! Der Test ist `ignored` und nur für Messläufe im Release-Bau gedacht:
//! `cargo nextest run -p planora-render --cargo-profile release --run-ignored only --no-capture
//! -E 'test(=pipeline_timing::scene_pipelines_build_time)'`

mod analysis_common;

use analysis_common::kinds::with_nonce;
use egui_wgpu::wgpu;
use planora_render::access_map::AccessDepthPass;
use planora_render::analysis::{AnalysisGroup, analysis_group_source, exact_from};
use planora_render::gpu::{GpuScene, analysis_kind_ready, analysis_pipeline_for_timing};
use std::time::Instant;

/// Instanz, Adapter und Gerät wie egui-wgpu 0.37 beim Start; `features` zusätzlich, soweit der
/// Adapter sie kann. `None` ohne Adapter bei `PLANORA_NO_GPU=1`.
fn timing_device(features: wgpu::Features) -> Option<(wgpu::Adapter, wgpu::Device)> {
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
    let (device, _queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("pipeline timing"),
        required_features: features & adapter.features(),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("GPU device for the timing");
    Some((adapter, device))
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn scene_pipelines_build_time() {
    let Some((adapter, device)) = timing_device(wgpu::Features::empty()) else {
        return;
    };
    let info = adapter.get_info();
    let exact = exact_from(&adapter, &device);
    // Start: nur das, was das Programm beim Start im UI-Faden baut.
    let start = Instant::now();
    let mut scene = GpuScene::new_cached(&device, wgpu::TextureFormat::Bgra8Unorm, exact, None);
    let start_ms = start.elapsed().as_secs_f64() * 1000.0;
    // Kappen: im ersten Bild mit Schnitt, im UI-Faden.
    let caps = Instant::now();
    scene.ensure_caps(&device);
    let caps_ms = caps.elapsed().as_secs_f64() * 1000.0;
    // Analyse und Zugänglichkeit: im Hintergrund-Faden, je Gruppe ein `on_ready`; hier bis zum
    // Ende abgewartet.
    let (done, wait) = std::sync::mpsc::channel();
    let analysis = Instant::now();
    scene.spawn_analysis_build(
        &device,
        std::sync::Arc::new(move || {
            let _ = done.send(());
        }),
    );
    let mut first_ms = None;
    while wait.recv().is_ok() {
        first_ms.get_or_insert(analysis.elapsed().as_secs_f64() * 1000.0);
        if !planora_render::analysis_build_running() {
            break;
        }
    }
    assert!((0..7).all(analysis_kind_ready), "all analysis kinds built");
    let analysis_ms = analysis.elapsed().as_secs_f64() * 1000.0;
    drop(scene);
    eprintln!(
        "pipelines: backend {:?}, adapter {}, start {:.1} ms (UI thread), \
         caps {:.1} ms (UI thread, first section frame), \
         analysis: first group {:.1} ms, all {:.1} ms (background thread)",
        info.backend,
        info.name,
        start_ms,
        caps_ms,
        first_ms.unwrap_or(0.0),
        analysis_ms
    );
}

// ------------------------------------------------------------------ Kaltbau je Analysegruppe
//
// TP 10 Rest Task 3 maß drei Varianten (a: ein Über-Shader, b: `override KIND`, c: gekürzte
// Quelle je Art); seit Task 4 baut das Programm vier Gruppen (Zebra, Krümmung 1–4 in einer
// Pipeline, Entformschräge, Zugänglichkeit samt Tiefendurchgang) aus
// `analysis_group_source`. Gemessen wird diese Variante `p` in der Bau-Reihenfolge des
// Programms ohne Vorliebe (Zebra, Zugänglichkeit, Entformschräge, Krümmung).
//
// „Kalt“ heißt: kein wgpu-Cache (frischer `wgpu::PipelineCache` ohne Daten, keine Datei) und
// kein Treiber-Cache. Der Treiber (NVIDIA) hält einen eigenen Shader-Cache auf der Platte. Den
// echten Cache-Ordner des Benutzers fasst der Test nie an; stattdessen läuft jede Variante in
// einem eigenen Kindprozess (dieses Testprogramm noch einmal), dem vor dem Start
//   - `__GL_SHADER_DISK_CACHE_PATH` = ein neuer, leerer Ordner im Temp-Verzeichnis und
//   - je nach `PLANORA_COLD_MODE`: `path` (Vorgabe, nur der Ordner), `off` (dazu
//     `__GL_SHADER_DISK_CACHE=0`), `none` (keins von beiden, zum Gegenprüfen)
// mitgegeben werden (im eigenen Prozess gesetzt sähe sie der Treiber unter Windows nicht
// sicher, er liest die Umgebung über die C-Laufzeit). Zusätzlich bekommt jede Quelle eine
// Kennung je Lauf ([`with_nonce`]), so dass ihre SPIR-V neu ist, selbst wenn der Treiber die
// Variablen nicht beachtet; `PLANORA_COLD_NONCE=0` schaltet das ab. Nach dem Lauf meldet der
// Elternprozess, ob der Treiber in den neuen Ordner geschrieben hat, und löscht nur diesen.
//
// Aufruf: `cargo nextest run --release -p planora-render --run-ignored only
// -E 'test(/^pipeline_timing::cold_build_per_kind/)' --no-capture`; mehrere Läufe nacheinander
// mit `PLANORA_TIMING_VARIANTS` (Vorgabe `p`, etwa `pp` für zwei Läufe).

/// Name dieses Tests im Testprogramm `all` (für den Kindprozess).
const COLD_TEST: &str = "pipeline_timing::cold_build_per_kind";

#[test]
#[ignore = "nur im Release"]
fn cold_build_per_kind() {
    if let Ok(variant) = std::env::var("PLANORA_COLD_CHILD") {
        cold_child(&variant);
        return;
    }
    let variants = std::env::var("PLANORA_TIMING_VARIANTS").unwrap_or_else(|_| "p".into());
    let mode = std::env::var("PLANORA_COLD_MODE").unwrap_or_else(|_| "path".into());
    assert!(
        ["path", "off", "none"].contains(&mode.as_str()),
        "PLANORA_COLD_MODE must be path, off or none"
    );
    let nonce_on = std::env::var("PLANORA_COLD_NONCE").as_deref() != Ok("0");
    let exe = std::env::current_exe().expect("test program path");
    let mut rows = Vec::new();
    for variant in variants.chars() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "planora-cold-cache-{}-{variant}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("fresh driver cache folder");
        let mut child = std::process::Command::new(&exe);
        child
            .args([
                COLD_TEST,
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("PLANORA_COLD_CHILD", variant.to_string())
            .env(
                "PLANORA_COLD_NONCE_VALUE",
                if nonce_on {
                    (stamp % 1_000_000 + 1).to_string()
                } else {
                    "0".into()
                },
            )
            .env_remove("__GL_SHADER_DISK_CACHE_PATH")
            .env_remove("__GL_SHADER_DISK_CACHE");
        if mode != "none" {
            child.env("__GL_SHADER_DISK_CACHE_PATH", &dir);
            child.env("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1");
        }
        if mode == "off" {
            child.env("__GL_SHADER_DISK_CACHE", "0");
        }
        let out = child.output().expect("start the measuring child");
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "variant {variant} failed:\n{text}");
        rows.extend(
            text.lines()
                .filter_map(|l| l.strip_prefix("timing: "))
                .map(str::to_owned),
        );
        // Was der Treiber in den neuen Ordner geschrieben hat (Beleg, dass er ihn nimmt).
        let (files, bytes) = folder_size(&dir);
        rows.push(format!(
            "{variant} driver-cache-folder files {files} bytes {bytes} (mode {mode}, nonce {nonce_on})"
        ));
        std::fs::remove_dir_all(&dir).ok();
    }
    eprintln!("cold build per kind:");
    for row in &rows {
        eprintln!("  {row}");
    }
}

/// Dateien und Bytes unter `dir` (rekursiv).
fn folder_size(dir: &std::path::Path) -> (u64, u64) {
    let mut total = (0, 0);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let (f, b) = folder_size(&path);
            total = (total.0 + f, total.1 + b);
        } else {
            total = (
                total.0 + 1,
                total.1 + entry.metadata().map(|m| m.len()).unwrap_or(0),
            );
        }
    }
    total
}

/// Kindprozess: baut die Variante `variant` (nur `p`, die Gruppen des Programms) kalt und
/// schreibt je Gruppe eine Zeile `timing: <Variante> <Gruppe> <ms>` sowie die Zeit ab Beginn,
/// bis die Gruppe fertig wäre.
fn cold_child(variant: &str) {
    let Some((adapter, device)) = timing_device(wgpu::Features::PIPELINE_CACHE) else {
        return;
    };
    assert!(
        exact_from(&adapter, &device),
        "the measurement needs the exact analysis path"
    );
    let info = adapter.get_info();
    let nonce: u32 = std::env::var("PLANORA_COLD_NONCE_VALUE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mark = |source: String| {
        if nonce == 0 {
            source
        } else {
            with_nonce(&source, nonce)
        }
    };
    // Frischer wgpu-Cache ohne Daten (wie das Programm beim ersten Start), keine Datei.
    let cache = device
        .features()
        .contains(wgpu::Features::PIPELINE_CACHE)
        .then(|| {
            // SAFETY: ohne Daten legt wgpu einen leeren Cache an; nichts wird geladen.
            unsafe {
                device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                    label: Some("cold timing"),
                    data: None,
                    fallback: true,
                })
            }
        });
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let module = |source: &str| {
        let start = Instant::now();
        let m = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cold timing"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        (m, start.elapsed().as_secs_f64() * 1000.0)
    };
    let build = |m: &wgpu::ShaderModule, constants: &[(&str, f64)]| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let start = Instant::now();
        let pipeline =
            analysis_pipeline_for_timing(&device, format, true, m, constants, cache.as_ref());
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        if let Some(e) = pollster::block_on(scope.pop()) {
            panic!("pipeline of variant {variant} invalid: {e}");
        }
        drop(pipeline);
        ms
    };
    // Leere Zeile zuerst: libtest schreibt „test … ...“ ohne Zeilenende davor.
    println!();
    println!(
        "timing: {variant} device {} {:?} driver {} {}",
        info.name, info.backend, info.driver, info.driver_info
    );
    assert_eq!(variant, "p", "unknown variant {variant}");
    let mut total = 0.0;
    for group in AnalysisGroup::BUILD_ORDER {
        let (m, module_ms) = module(&mark(analysis_group_source(group, true)));
        let mut ms = module_ms + build(&m, &[]);
        let mut extra = String::new();
        if group == AnalysisGroup::Access {
            // Der Tiefendurchgang entsteht im Programm mit der Gruppe.
            let start = Instant::now();
            let pass = AccessDepthPass::new_cached(&device, cache.as_ref());
            let pass_ms = start.elapsed().as_secs_f64() * 1000.0;
            drop(pass);
            ms += pass_ms;
            extra = format!(", depth pass {pass_ms:.0} ms");
        }
        total += ms;
        println!(
            "timing: p {} {ms:.0} ms (module {module_ms:.0} ms{extra}), ready after {total:.0} ms",
            group.name()
        );
    }
    println!("timing: {variant} total {total:.0} ms");
}
