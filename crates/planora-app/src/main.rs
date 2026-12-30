#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use planora_app::app::PlanoraApp;
use planora_render::gpu::{DEPTH_BUFFER_BITS, MSAA_SAMPLES, STENCIL_BUFFER_BITS};

fn main() -> eframe::Result {
    // Nur mit dem Feature `fernsteuerung-test` (nie in Release-Builds): Eine andere Adresse als
    // dieser Rechner beendet das Programm, bevor eframe sie öffnet.
    #[cfg(feature = "fernsteuerung-test")]
    let remote = match planora_app::remote_test::addr_from_env() {
        Ok(addr) => addr,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    // Protokoll im Datenordner (neben der Konfiguration), noch vor allem anderen.
    let mut run = (None, planora_app::crash::StartFinding::Clean);
    if let Some(data_dir) = planora_project::config::Config::config_path().parent() {
        planora_app::diag::init_global(data_dir);
        // Absturzbericht nach `abstuerze/`; der bisherige Hook läuft danach weiter.
        planora_app::crash::install_hook(data_dir.join(planora_app::crash::CRASH_DIR));
        // Harte Abstürze (Zugriffsfehler, Stapelüberlauf; nur Windows) gehen am Hook vorbei:
        // ein Ausnahmefilter schreibt dann einen kurzen Bericht in denselben Ordner.
        planora_app::hard_crash::install(
            data_dir.join(planora_app::crash::CRASH_DIR),
            planora_app::crash::UserMask::from_env(),
        );
        // Laufmarker anlegen und nachsehen, wie der letzte Lauf endete (Rückfrage in der App).
        run = planora_app::crash::start_run(data_dir, std::process::id());
    }
    let (marker, finding) = run;
    // Eine vorhandene Konfiguration ohne Genauigkeit behält „Hoch“: festhalten, bevor die
    // neue Vorgabe „Niedrig“ greift. Schlägt das fehl, liest `load` sie trotzdem als „Hoch“.
    if let Err(e) = planora_project::config::Config::pin_legacy_accuracy_at(
        &planora_project::config::Config::config_path(),
    ) {
        planora_app::diag::warn(&format!("could not pin the stored accuracy: {e}"));
    }
    let config = planora_project::config::Config::load();
    // Sprache vor dem ersten Text: zusätzliche Sprachdateien laden (Probleme ins Protokoll),
    // dann die gespeicherte Wahl, sonst beim ersten Start die Sprache von Windows.
    planora_app::system_language::apply_at_start(config.language.as_deref());
    // Maßeinheit der Anzeige: gespeicherte Wahl, unbekannt oder leer → Millimeter.
    planora_i18n::set_global_unit(
        config
            .length_unit
            .as_deref()
            .and_then(planora_i18n::DisplayUnit::from_id)
            .unwrap_or_default(),
    );
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("PlanoraCAD")
        .with_inner_size([1400.0, 900.0])
        // Darunter überlappen sich die schwebenden Felder.
        .with_min_inner_size([800.0, 600.0]);
    // Nach einem Update öffnet das Fenster in Größe, Lage und Zustand der alten Version (sie hat
    // es mit dem begonnenen Update in die Konfiguration geschrieben; der Installer hat die neue
    // Version gestartet).
    // Nach einem Update wie die alte Version, sonst wie beim letzten Schließen (Fusion).
    // Nur die Größe über den Builder; Lage und „maximiert“ setzt das erste Bild.
    let mut place = None;
    if let Some((window, p)) =
        planora_app::main_window::at_start(&config, &planora_app::running_version())
    {
        viewport = planora_app::update_install::restore_window(viewport, &window);
        place = Some(p);
    }
    #[cfg(feature = "fernsteuerung-test")]
    if remote.is_some() {
        // Ohne Fokus öffnen: Wer gerade am Rechner tippt, soll nicht unterbrochen werden.
        viewport = viewport
            .with_inner_size(planora_app::remote_test::WINDOW_SIZE)
            .with_active(false);
        place = None;
    }
    // Ohne lesbares Symbol bleibt das Standardsymbol des Systems.
    if let Some(icon) = planora_app::logo::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let mut options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        multisampling: MSAA_SAMPLES as u16,
        depth_buffer: DEPTH_BUFFER_BITS,
        stencil_buffer: STENCIL_BUFFER_BITS,
        ..Default::default()
    };
    // Pipeline-Cache (nur wo wgpu ihn kann: Vulkan): das Gerät bekommt die Fähigkeit, wenn der
    // Adapter sie hat. Sonst bleibt die Geräteeinstellung von egui-wgpu unverändert.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let standard = std::sync::Arc::clone(&setup.device_descriptor);
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let mut descriptor = standard(adapter);
            let feature = eframe::wgpu::Features::PIPELINE_CACHE;
            let vulkan = planora_render::gpu::pipeline_cache_path(
                &adapter.get_info(),
                std::path::Path::new(""),
            )
            .is_some();
            if vulkan && adapter.features().contains(feature) {
                descriptor.required_features |= feature;
            }
            descriptor
        });
    }
    let marker_file = marker.is_some().then(|| {
        planora_project::config::Config::config_path()
            .parent()
            .map(|d| planora_app::crash::marker_path(d, std::process::id()))
    });
    let result = planora_app::gl_start::run(
        "PlanoraCAD",
        options,
        Box::new(move |cc| {
            let mut app = PlanoraApp::new(cc, marker, finding);
            app.set_start_place(place);
            Ok(Box::new(app))
        }),
    );
    // Start sichtbar gescheitert (etwa ohne Grafik): kein „unerwartet beendet“ beim nächsten
    // Mal. Marker und App sind hier schon weg, die Datei ist also nicht mehr offen.
    if result.is_err()
        && let Some(Some(path)) = marker_file
    {
        let _ = std::fs::remove_file(path);
    }
    result
}
