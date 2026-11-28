//! Plug-ins Etappe 4, Task 11: Design, Längeneinheit und Sprache erreichen die Plug-ins
//! (`on-environment`, nur 0.4) höchstens einmal je Bild; die gemerkten Tooltips verfallen.
//! Eigene Datei: die Wechsel ändern die globale Sprache und Einheit des Prozesses, darum laufen die
//! Tests nacheinander.

mod common;

use egui::{Event, Pos2, Rect, vec2};
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::canvas::view;
use planora_app::canvas::xform::CanvasXform;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, plugin_canvas, plugin_document, theme};
use planora_i18n::DisplayUnit;
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
static GLOBAL: Mutex<()> = Mutex::new(());

fn kontext() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    ctx
}

fn raw(zeit: f64, events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        time: Some(zeit),
        events,
        ..Default::default()
    }
}

fn arbeitsbereich(name: &str, paket: &str, id: &str) -> Workspace {
    planora_i18n::set_global(planora_i18n::german());
    planora_i18n::set_global_unit(DisplayUnit::Millimeter);
    let root = common::temp_root(&format!("planora-umgebung-{name}"));
    let places = Places {
        bundled: vec![root.join("plugins").join("mitgeliefert")],
        user: root.join("plugins").join("benutzer"),
        cache: root.join("plugins").join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../planora-plugin-host/tests/data/{paket}.pcplugin"
    ));
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&places, &pkg, None).unwrap();
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(places, &ws.config);
    let ctx = kontext();
    let start = Instant::now();
    loop {
        frame(&mut ws, &ctx, 0.0);
        let state = ws.plugins.host.entries().iter().find(|e| e.id == id);
        if state.is_some_and(|e| e.state == EntryState::Running) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    frame(&mut ws, &ctx, 0.0);
    ws.active_tab_mut().state.plugin_message = None;
    ws
}

/// Ein Bild der Plug-ins; liefert die Meldung des Plug-ins in der Statuszeile (und räumt sie ab).
fn frame(ws: &mut Workspace, ctx: &egui::Context, zeit: f64) -> Option<String> {
    ctx.run_ui(raw(zeit, Vec::new()), |ui| plugins::show(ui.ctx(), ws))
        .drop_without_applying_deltas();
    ws.active_tab_mut()
        .state
        .plugin_message
        .take()
        // Die Statuszeile setzt den Namen des Plug-ins davor („Name: Text“).
        .map(|(text, _)| {
            text.split_once(": ")
                .map_or(text.clone(), |(_, t)| t.to_string())
        })
}

#[test]
fn theme_unit_language_reach_plugin() {
    let _g = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut ws = arbeitsbereich("alle", "test-faelle", FAELLE);
    let ctx = kontext();
    ws.set_theme(false);
    ws.set_length_unit(DisplayUnit::Zoll);
    ws.set_language(&planora_i18n::english());
    // Alle drei Wechsel im selben Bild: genau eine Meldung mit dem Endstand.
    assert_eq!(
        frame(&mut ws, &ctx, 1.0).as_deref(),
        Some("umgebung light inch . en")
    );
    // Danach ist nichts mehr zu melden.
    assert_eq!(frame(&mut ws, &ctx, 2.0), None);
    ws.set_theme(true);
    assert_eq!(
        frame(&mut ws, &ctx, 3.0).as_deref(),
        Some("umgebung dark inch . en")
    );
    // Dieselbe Wahl noch einmal ändert nichts.
    ws.set_theme(true);
    assert_eq!(frame(&mut ws, &ctx, 4.0), None);
    ws.set_language(&planora_i18n::german());
    ws.set_length_unit(DisplayUnit::Millimeter);
    assert_eq!(
        frame(&mut ws, &ctx, 5.0).as_deref(),
        Some("umgebung dark mm , de")
    );
}

fn w() -> WsRef {
    intern(FAELLE, "pruef")
}

fn bild(ws: &mut Workspace, ctx: &egui::Context, zeit: f64, events: Vec<Event>) {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let out = ctx.run_ui(raw(zeit, events), |ui| {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            view::show_in(ui, &mut ws.active_tab_mut().state, &shared, w(), tab, true);
        });
    });
    out.drop_without_applying_deltas();
    plugin_canvas::deliver(ws);
}

#[test]
fn environment_clears_tooltips() {
    let _g = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    let mut ws = arbeitsbereich("tooltips", "test-faelle", FAELLE);
    plugin_document::run_command(&mut ws, FAELLE, "fl-element");
    ws.plugins.update(&mut ws.config);
    ws.plugins.take_messages();
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    shared.with_store(tab, w(), |s| s.fit_pending = false);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w())
        .or_default()
        .xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    let ctx = kontext();
    bild(
        &mut ws,
        &ctx,
        1.0,
        vec![Event::PointerMoved(Pos2::new(960.0, 515.0))],
    );
    for i in 1..9 {
        bild(&mut ws, &ctx, 1.0 + f64::from(i) * 0.1, Vec::new());
    }
    let gefragt = |ws: &Workspace| ws.plugins.document.canvas.tooltip_peek(tab, w(), 1);
    assert!(gefragt(&ws).is_some());
    ws.set_language(&planora_i18n::english());
    frame(&mut ws, &ctx, 3.0);
    assert_eq!(gefragt(&ws), None);
}

#[test]
fn zero_three_gets_no_environment() {
    let _g = GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
    let id = "planora.beispiel-flaeche";
    let mut ws = arbeitsbereich("alt", "beispiel-flaeche-0-3", id);
    let ctx = kontext();
    ws.set_theme(false);
    ws.set_language(&planora_i18n::english());
    // Kein Aufruf, also auch keine Meldung (weder in der Statuszeile noch im Postfach).
    assert_eq!(frame(&mut ws, &ctx, 1.0), None);
    assert_eq!(frame(&mut ws, &ctx, 2.0), None);
    assert!(ws.plugins.take_messages().is_empty());
    let e = ws
        .plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == id)
        .unwrap();
    assert_eq!(e.state, EntryState::Running);
    assert_eq!(e.failures, 0);
}
