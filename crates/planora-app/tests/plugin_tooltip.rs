//! Plug-ins Etappe 4, Task 7: Tooltips auf der Fläche und an Baumknoten. Ruht der Zeiger 500 ms über
//! einem Element ohne Werkzeug, fragt das Programm das Plug-in (`tooltip`, Vertrag 0.4) und zeigt
//! die Antwort aus dem Speicher; sie bleibt, bis sich das Element ändert. Zu lange Texte werden
//! gekürzt; mit Werkzeug oder offenem Kontextmenü gibt es keinen Tooltip. Ein Baumknoten bringt
//! seinen Tooltip selbst mit (kein Aufruf).
//!
//! Das Test-Plug-in `test-faelle` (Arbeitsbereich `pruef`) antwortet für Element 1 mit „Maß 10 × 5“
//! (nach `tooltip-neu` „Maß 20 × 5“), für Element 2 mit 2 KiB Text und sonst mit nichts.
//! Konfiguration und Projektverzeichnis liegen in Temp (nie in AppData).

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::canvas::view;
use planora_app::canvas::xform::CanvasXform;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{browser, fonts, plugin_canvas, plugin_document, theme};
use planora_plugin_api::draw::{Color, ColorRole, Element, Geometry, Style, Units};
use planora_plugin_host::EntryState;
use planora_plugin_host::canvas::CanvasCall;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

fn orte(root: &Path) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    p
}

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

/// Arbeitsbereich mit laufendem `test-faelle`.
fn arbeitsbereich(name: &str) -> Workspace {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-tooltip-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(orte(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = kontext();
    let start = Instant::now();
    loop {
        ctx.run_ui(raw(0.0, Vec::new()), |ui| plugins::show(ui.ctx(), &mut ws))
            .drop_without_applying_deltas();
        let state = ws.plugins.host.entries().iter().find(|e| e.id == FAELLE);
        if state.is_some_and(|e| e.state == EntryState::Running) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    ws.plugins.update(&mut ws.config);
    ws.plugins.take_messages();
    ws
}

fn w() -> WsRef {
    intern(FAELLE, "pruef")
}

fn befehl(ws: &mut Workspace, id: &str) {
    plugin_document::run_command(ws, FAELLE, id);
    ws.plugins.update(&mut ws.config);
    ws.plugins.take_messages();
}

/// Eine Fläche mit den Elementen des Befehls `befehl_id`, Ansicht 10 px je mm, Mitte im Ursprung.
fn mit_flaeche(name: &str, befehl_id: &str) -> Workspace {
    let mut ws = arbeitsbereich(name);
    befehl(&mut ws, befehl_id);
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
    ws
}

/// Der Ort im Bild zum Weltpunkt (x, y): die Fläche füllt das ganze Fenster (1920 × 1080).
fn bei(x: f64, y: f64) -> Pos2 {
    Pos2::new((960.0 + 10.0 * x) as f32, (540.0 - 10.0 * y) as f32)
}

/// Ein Bild der Fläche zur Zeit `zeit` mit `events`; danach die Zustellung. Liefert die Texte.
fn bild(
    ws: &mut Workspace,
    ctx: &egui::Context,
    zeit: f64,
    events: Vec<Event>,
) -> common::plugin_rig::Shot {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let out = ctx.run_ui(raw(zeit, events), |ui| {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            view::show_in(ui, &mut ws.active_tab_mut().state, &shared, w(), tab, true);
        });
    });
    let shot = common::plugin_rig::texts(&out);
    out.drop_without_applying_deltas();
    plugin_canvas::deliver(ws);
    shot
}

/// Bilder ab `von` im Abstand von 0,1 s bis `bis` (einschließlich), ohne Eingabe; das letzte Bild
/// zählt.
fn warten(ws: &mut Workspace, ctx: &egui::Context, von: f64, bis: f64) -> common::plugin_rig::Shot {
    let mut t = von;
    let mut last = bild(ws, ctx, t, Vec::new());
    while t + 0.05 < bis {
        t += 0.1;
        last = bild(ws, ctx, t, Vec::new());
    }
    last
}

fn gefragt(ws: &Workspace, id: u64) -> Option<Option<String>> {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.tooltip_peek(tab, w(), id)
}

fn knopf(at: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::default(),
    }
}

#[test]
fn tooltip_after_rest() {
    let mut ws = mit_flaeche("rest", "fl-element");
    let ctx = kontext();
    let at = bei(0.0, 2.5);
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(at)]);
    // Nach 0,4 s: noch nichts, und das Plug-in wurde nicht gefragt.
    let shot = warten(&mut ws, &ctx, 1.1, 1.4);
    assert!(shot.rect_of("Maß 10 × 5").is_none(), "{:?}", shot.0);
    assert_eq!(gefragt(&ws, 1), None);
    // Nach 0,6 s: der Tooltip steht.
    let shot = warten(&mut ws, &ctx, 1.5, 1.7);
    assert!(shot.rect_of("Maß 10 × 5").is_some(), "{:?}", shot.0);
    assert_eq!(gefragt(&ws, 1), Some(Some("Maß 10 × 5".to_string())));
    // Bewegung blendet ihn aus; ohne Element gibt es keinen.
    let shot = bild(
        &mut ws,
        &ctx,
        1.8,
        vec![Event::PointerMoved(bei(5.0, -8.0))],
    );
    assert!(shot.rect_of("Maß 10 × 5").is_none(), "{:?}", shot.0);
}

#[test]
fn giant_tooltip_is_clipped() {
    // `fl-zeichnen` legt die Elemente 1 bis 3 an; Element 2 geht von (10, 0) nach (10, 10).
    let mut ws = mit_flaeche("riese", "fl-zeichnen");
    let ctx = kontext();
    bild(
        &mut ws,
        &ctx,
        1.0,
        vec![Event::PointerMoved(bei(10.0, 5.0))],
    );
    warten(&mut ws, &ctx, 1.1, 1.8);
    let text = gefragt(&ws, 2).flatten().expect("Antwort");
    assert!(text.len() <= 1024, "{}", text.len());
    assert!(text.starts_with("xxx"), "{text:?}");
    // Gezeigt wird derselbe gekürzte Text.
    let shot = warten(&mut ws, &ctx, 1.9, 2.0);
    let gezeigt = shot
        .0
        .iter()
        .find(|(t, _)| t.starts_with("xxx"))
        .unwrap_or_else(|| panic!("{:?}", shot.0.len()));
    assert!(gezeigt.0.len() <= 1024, "{}", gezeigt.0.len());
}

/// Linie 1 mit anderem Inhalt (bis 0/6 statt 0/5), direkt in den Speicher geschrieben.
fn linie_geaendert(ws: &Workspace) {
    let e = Element {
        id: 1,
        style: Style {
            color: Color::Role(ColorRole::Foreground),
            width: 1.0,
            width_units: Units::Screen,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Line {
            a: [0.0, 0.0],
            b: [0.0, 6.0],
        },
    };
    ws.plugins
        .document
        .canvas
        .apply(
            FAELLE,
            CanvasCall::Upsert {
                workspace: "pruef".into(),
                layer: "a".into(),
                elements: vec![e],
            },
        )
        .unwrap();
}

#[test]
fn upsert_clears_cached_tooltip() {
    let mut ws = mit_flaeche("neu", "fl-element");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    let shot = warten(&mut ws, &ctx, 1.1, 1.8);
    assert!(shot.rect_of("Maß 10 × 5").is_some(), "{:?}", shot.0);
    // Das Plug-in antwortet künftig anders; Element 1 ändert sich: die Antwort wird vergessen
    // und neu geholt.
    befehl(&mut ws, "tooltip-neu");
    linie_geaendert(&ws);
    assert_eq!(gefragt(&ws, 1), None);
    // Die Änderung blendet aus; nach neuer Ruhe (0,5 s) kommt der neue Text (Handtest F5).
    let shot = warten(&mut ws, &ctx, 1.9, 2.0);
    assert!(shot.rect_of("Maß 10 × 5").is_none(), "{:?}", shot.0);
    let shot = warten(&mut ws, &ctx, 2.1, 2.7);
    assert!(shot.rect_of("Maß 20 × 5").is_some(), "{:?}", shot.0);
    assert!(shot.rect_of("Maß 10 × 5").is_none(), "{:?}", shot.0);
}

/// Ein `upsert` mit gleichem Inhalt (wie `beispiel-flaeche`, das bei jeder Änderung alles neu
/// schreibt) behält die gemerkte Antwort: kein neues Warten, keine neue Frage (E4-023). Die
/// Antwort hängt am Inhalt des Elements; was das Plug-in sonst noch bedenkt, zählt nicht (E4-012).
#[test]
fn tooltip_kept_for_identical_upsert() {
    let mut ws = mit_flaeche("gleich", "fl-element");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    warten(&mut ws, &ctx, 1.1, 1.8);
    assert_eq!(gefragt(&ws, 1), Some(Some("Maß 10 × 5".to_string())));
    // `tooltip-neu` schreibt Linie 1 unverändert neu.
    befehl(&mut ws, "tooltip-neu");
    assert_eq!(gefragt(&ws, 1), Some(Some("Maß 10 × 5".to_string())));
    let shot = warten(&mut ws, &ctx, 1.9, 2.0);
    assert!(shot.rect_of("Maß 10 × 5").is_some(), "{:?}", shot.0);
}

/// Nach einem `upsert` mit gleichem Inhalt steht der Tooltip schon im nächsten Bild weiter, ohne
/// ein leeres Bild dazwischen (E4-012).
#[test]
fn tooltip_no_blank_frame_after_upsert() {
    let mut ws = mit_flaeche("kein-leerbild", "fl-element");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    let shot = warten(&mut ws, &ctx, 1.1, 1.8);
    assert!(shot.rect_of("Maß 10 × 5").is_some(), "{:?}", shot.0);
    for (i, t) in [1.85, 1.9, 1.95].into_iter().enumerate() {
        befehl(&mut ws, "fl-element");
        let shot = bild(&mut ws, &ctx, t, Vec::new());
        assert!(
            shot.rect_of("Maß 10 × 5").is_some(),
            "Bild {i}: {:?}",
            shot.0
        );
    }
}

/// Handtest F5 (Fixrunde 2): Eine Änderung eines anderen Elements stört den gezeigten Tooltip
/// nicht; nur ein Wechsel des Treffers oder eine Änderung genau dieses Elements.
#[test]
fn change_of_another_element_keeps_tooltip() {
    let mut ws = mit_flaeche("anderes", "fl-element");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    let shot = warten(&mut ws, &ctx, 1.1, 1.8);
    assert!(shot.rect_of("Maß 10 × 5").is_some(), "{:?}", shot.0);
    // Linie 7 in einer anderen Ebene, fern vom Zeiger.
    befehl(&mut ws, "fl-zieh-ebene");
    let shot = warten(&mut ws, &ctx, 1.9, 2.0);
    assert!(shot.rect_of("Maß 10 × 5").is_some(), "{:?}", shot.0);
}

#[test]
fn clear_forgets_answers() {
    let mut ws = mit_flaeche("leeren", "fl-element");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    warten(&mut ws, &ctx, 1.1, 1.8);
    assert!(gefragt(&ws, 1).is_some());
    ws.plugins.document.canvas.clear_tooltips();
    assert_eq!(gefragt(&ws, 1), None);
}

/// Stoppt das Plug-in, gelten seine gemerkten Antworten nicht mehr (auch nicht für eine neue
/// Instanz).
#[test]
fn stopping_the_plugin_forgets_its_tooltips() {
    let mut ws = mit_flaeche("stopp", "fl-element");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    warten(&mut ws, &ctx, 1.1, 1.8);
    assert!(gefragt(&ws, 1).is_some());
    ws.plugins.set_enabled("planora.test-faelle", false);
    assert_eq!(gefragt(&ws, 1), None);
}

#[test]
fn no_tooltip_while_tool_runs() {
    let mut ws = mit_flaeche("werkzeug", "fl-element");
    befehl(&mut ws, "fl-werkzeug");
    let ctx = kontext();
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(bei(0.0, 2.5))]);
    let shot = warten(&mut ws, &ctx, 1.1, 2.0);
    assert!(shot.rect_of("Maß 10 × 5").is_none(), "{:?}", shot.0);
    assert_eq!(gefragt(&ws, 1), None);
}

#[test]
fn no_tooltip_while_context_menu_is_open() {
    let mut ws = mit_flaeche("menue", "fl-element");
    let ctx = kontext();
    let at = bei(0.0, 2.5);
    bild(&mut ws, &ctx, 1.0, vec![Event::PointerMoved(at)]);
    bild(
        &mut ws,
        &ctx,
        1.05,
        vec![knopf(at, PointerButton::Secondary, true)],
    );
    bild(
        &mut ws,
        &ctx,
        1.1,
        vec![knopf(at, PointerButton::Secondary, false)],
    );
    let offen = ws
        .active_tab()
        .state
        .canvas_ui
        .views
        .get(&w())
        .is_some_and(|v| v.menu.is_some());
    assert!(offen, "Menü sollte offen sein");
    // Der Zeiger ruht über demselben Element, aber neben dem Menü.
    bild(&mut ws, &ctx, 1.2, vec![Event::PointerMoved(bei(0.0, 4.5))]);
    let shot = warten(&mut ws, &ctx, 1.3, 2.5);
    assert!(shot.rect_of("Maß 10 × 5").is_none(), "{:?}", shot.0);
    assert_eq!(gefragt(&ws, 1), None);
}

/// Ein Bild des Browsers mit den Plug-ins zur Zeit `zeit`.
fn browser_bild(
    ws: &mut Workspace,
    ctx: &egui::Context,
    zeit: f64,
    events: Vec<Event>,
) -> Vec<common::Seen> {
    let out = ctx.run_ui(raw(zeit, events), |ui| {
        browser::show(ui, &mut ws.active_tab_mut().state);
        plugins::show(ui.ctx(), ws);
    });
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

#[test]
fn tree_node_tooltip_shows() {
    let mut ws = arbeitsbereich("baum");
    befehl(&mut ws, "baum-tooltip");
    let tab = ws.active_tab().id;
    ws.plugins.document.tree.invalidate_tab(tab);
    let ctx = kontext();
    let mut t = 1.0;
    let mut seen = browser_bild(&mut ws, &ctx, t, Vec::new());
    for _ in 0..3 {
        t += 0.1;
        seen = browser_bild(&mut ws, &ctx, t, Vec::new());
    }
    let node = ws
        .active_tab()
        .state
        .plugin_nodes
        .iter()
        .find(|n| n.node.as_deref() == Some("knoten-a"))
        .expect("Knoten");
    assert_eq!(node.tooltip.as_deref(), Some("Knoten A"));
    let zeile = seen
        .iter()
        .find(|s| s.text == "knoten-a")
        .expect("Zeile")
        .rect;
    // Ohne Zeiger kein Tooltip; nach der Ruhe über der Zeile steht er da.
    assert!(!seen.iter().any(|s| s.text == "Knoten A"));
    browser_bild(
        &mut ws,
        &ctx,
        t + 0.1,
        vec![Event::PointerMoved(zeile.center())],
    );
    let mut gesehen = false;
    for i in 0..12 {
        let seen = browser_bild(&mut ws, &ctx, t + 0.2 + 0.1 * f64::from(i), Vec::new());
        gesehen |= seen.iter().any(|s| s.text == "Knoten A");
    }
    assert!(gesehen, "Tooltip des Knotens fehlt");
}
