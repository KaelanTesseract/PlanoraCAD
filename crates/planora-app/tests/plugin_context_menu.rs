//! Plug-ins Etappe 4, Task 6: das Kontextmenü auf der Fläche. Ein Rechtsklick ohne Werkzeug fragt
//! das Plug-in (`context-menu`, Vertrag 0.4) nach einem Menü an dieser Stelle; eine nicht leere,
//! geprüfte Antwort steht an der Stelle des Klicks (Befehle, Trennlinie, Untermenü), die Wahl
//! führt den Befehl mit Arbeitsbereich und Ziel aus. Mit Werkzeug beendet der Rechtsklick nur das
//! Werkzeug; ein Plug-in vor 0.4 bekommt kein Menü; eine Antwort ohne Ende ist ein Ausfall.
//!
//! Das Test-Plug-in `test-faelle` (Arbeitsbereich `pruef`) antwortet auf Treffer mit Befehl,
//! Trennlinie und Untermenü, auf Element 99 mit 1000 Einträgen und ohne Treffer mit nichts.
//! Konfiguration und Projektverzeichnis liegen in Temp (nie in AppData).

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::canvas::context_menu::{self, CanvasMenu, MenuOutcome};
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::canvas::tool;
use planora_app::canvas::view;
use planora_app::canvas::xform::CanvasXform;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, plugin_canvas, plugin_document, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::MenuKind;
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

fn orte(root: &Path, paket: &str) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../planora-plugin-host/tests/data/{paket}.pcplugin"
    ));
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    p
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    }
}

/// Wartet, bis das Plug-in `id` läuft.
fn warten(ws: &mut Workspace, id: &str) {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let start = Instant::now();
    loop {
        ctx.run_ui(raw(Vec::new()), |ui| plugins::show(ui.ctx(), ws))
            .drop_without_applying_deltas();
        let state = ws.plugins.host.entries().iter().find(|e| e.id == id);
        if state.is_some_and(|e| e.state == EntryState::Running) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Arbeitsbereich mit dem laufenden Paket `paket` (Plug-in `id`).
fn arbeitsbereich_mit(name: &str, paket: &str, id: &str) -> Workspace {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-ctxmenu-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(orte(&root.join("plugins"), paket), &ws.config);
    ws.plugins.host.set_language("de");
    warten(&mut ws, id);
    nachrichten(&mut ws);
    ws
}

fn arbeitsbereich(name: &str) -> Workspace {
    arbeitsbereich_mit(name, "test-faelle", FAELLE)
}

fn w() -> WsRef {
    intern(FAELLE, "pruef")
}

/// 200 × 200 Punkte, Mitte im Ursprung.
fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))
}

fn bei(x: f64, y: f64) -> Pos2 {
    Pos2::new((100.0 + 10.0 * x) as f32, (100.0 - 10.0 * y) as f32)
}

fn befehl(ws: &mut Workspace, id: &str) {
    plugin_document::run_command(ws, FAELLE, id);
}

/// Die Nachrichten der Plug-ins seit dem letzten Aufruf.
fn nachrichten(ws: &mut Workspace) -> Vec<String> {
    ws.plugins.update(&mut ws.config);
    ws.plugins
        .take_messages()
        .into_iter()
        .map(|(_, t)| t)
        .collect()
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Ein Bild mit diesen Eingaben auf der Fläche `w`, danach die Zustellung.
fn eingabe_in(ws: &mut Workspace, w: WsRef, events: &[Event]) {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    ui.views.entry(w).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    tool::frame_input(ui, &shared, tab, w, rect(), events);
    plugin_canvas::deliver(ws);
}

fn knopf(at: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: Modifiers::default(),
    }
}

/// Ein Rechtsklick (Druck und Loslassen) auf der Fläche `w`.
fn rechtsklick_in(ws: &mut Workspace, w: WsRef, x: f64, y: f64) {
    let at = bei(x, y);
    eingabe_in(
        ws,
        w,
        &[
            Event::PointerMoved(at),
            knopf(at, PointerButton::Secondary, true),
            knopf(at, PointerButton::Secondary, false),
        ],
    );
}

fn rechtsklick(ws: &mut Workspace, x: f64, y: f64) {
    rechtsklick_in(ws, w(), x, y);
}

fn menue_von(ws: &Workspace, w: WsRef) -> Option<&CanvasMenu> {
    ws.active_tab()
        .state
        .canvas_ui
        .views
        .get(&w)
        .and_then(|v| v.menu.as_ref())
}

fn menue(ws: &Workspace) -> Option<&CanvasMenu> {
    menue_von(ws, w())
}

/// Eine Fläche mit Element 1 (Linie von (0, 0) nach (0, 5) in Ebene `a`).
fn mit_element() -> Workspace {
    let mut ws = arbeitsbereich("element");
    befehl(&mut ws, "fl-element");
    nachrichten(&mut ws);
    ws
}

/// Die Einträge des Menüs als Text („c:<id>“, „s:<schlüssel>“, „-“) mit Ebene.
fn gestalt(m: &CanvasMenu) -> Vec<(u8, String)> {
    m.items
        .iter()
        .map(|i| {
            let t = match &i.kind {
                MenuKind::Command(c) => format!("c:{c}"),
                MenuKind::Separator => "-".to_string(),
                MenuKind::Submenu(s) => format!("s:{s}"),
            };
            (i.level, t)
        })
        .collect()
}

/// Ein Bild der Fläche mit `events` über `show_in` (zeichnet auch das Menü); liefert die Texte.
fn bild(ws: &mut Workspace, ctx: &egui::Context, events: Vec<Event>) -> common::plugin_rig::Shot {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let out = ctx.run_ui(raw(events), |ui| {
        egui::CentralPanel::no_frame().show(ui, |ui| {
            view::show_in(ui, &mut ws.active_tab_mut().state, &shared, w(), tab, true);
        });
    });
    let shot = common::plugin_rig::texts(&out);
    out.drop_without_applying_deltas();
    plugin_canvas::deliver(ws);
    shot
}

/// Mehrere Bilder ohne Eingabe, bis das Menü steht.
fn setzen(ws: &mut Workspace, ctx: &egui::Context) -> common::plugin_rig::Shot {
    let mut last = bild(ws, ctx, Vec::new());
    for _ in 0..4 {
        last = bild(ws, ctx, Vec::new());
    }
    last
}

/// Ein linker Klick auf die Mitte von `r`.
fn klick(ws: &mut Workspace, ctx: &egui::Context, r: Rect) {
    let at = r.center();
    bild(ws, ctx, vec![Event::PointerMoved(at)]);
    bild(ws, ctx, vec![knopf(at, PointerButton::Primary, true)]);
    bild(ws, ctx, vec![knopf(at, PointerButton::Primary, false)]);
}

fn kontext() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    ctx
}

#[test]
fn right_click_shows_plugin_menu_with_submenu() {
    let mut ws = mit_element();
    rechtsklick(&mut ws, 0.0, 2.5);
    let m = menue(&ws).expect("Menü");
    assert_eq!(
        gestalt(m),
        vec![
            (0, "c:fl-zeichnen".to_string()),
            (0, "-".to_string()),
            (0, "s:menue-ebene".to_string()),
            (1, "c:kontext".to_string()),
        ]
    );
    // Ziel ist das Element unter dem Zeiger; das Menü steht an der Stelle des Klicks.
    assert_eq!(m.target, Some(1));
    assert!(m.screen.distance(bei(0.0, 2.5)) < 1.0, "{:?}", m.screen);
    assert_eq!(m.labels["fl-zeichnen"], "Zeichnen");
    assert_eq!(m.titles["menue-ebene"], "Ebene");
    // Gezeichnet: Befehl und Untermenü stehen da, der Befehl im Untermenü erst nach dem Öffnen.
    let ctx = kontext();
    let shot = setzen(&mut ws, &ctx);
    assert!(shot.rect_of("Zeichnen").is_some(), "{:?}", shot.0);
    let ebene = shot.rect_of("Ebene").expect("Untermenü");
    assert!(shot.rect_of("Kontext").is_none());
    klick(&mut ws, &ctx, ebene);
    let shot = setzen(&mut ws, &ctx);
    assert!(shot.rect_of("Kontext").is_some(), "{:?}", shot.0);
}

#[test]
fn choosing_runs_command_with_workspace() {
    let mut ws = mit_element();
    rechtsklick(&mut ws, 0.0, 2.5);
    let ctx = kontext();
    let ebene = setzen(&mut ws, &ctx).rect_of("Ebene").unwrap();
    klick(&mut ws, &ctx, ebene);
    let befehl_rect = setzen(&mut ws, &ctx).rect_of("Kontext").unwrap();
    let vorher = schritte(&ws);
    nachrichten(&mut ws);
    klick(&mut ws, &ctx, befehl_rect);
    setzen(&mut ws, &ctx);
    let n = nachrichten(&mut ws);
    assert_eq!(
        n.iter()
            .filter(|t| t.ends_with("kontext Some(\"pruef\") Some(1)"))
            .count(),
        1,
        "{n:?}"
    );
    // Das Menü ist nach der Wahl zu; der Befehl hat nichts am Dokument geändert.
    assert!(menue(&ws).is_none());
    assert_eq!(schritte(&ws), vorher);
}

#[test]
fn chosen_command_is_run_with_the_first_hit_as_target() {
    let mut ws = mit_element();
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w(), "kontext".to_string(), Some(7)));
    plugin_canvas::deliver(&mut ws);
    let n = nachrichten(&mut ws);
    assert!(
        n.iter()
            .any(|t| t.ends_with("kontext Some(\"pruef\") Some(7)")),
        "{n:?}"
    );
}

#[test]
fn menu_closes_on_escape_and_click_beside() {
    let mut ws = mit_element();
    let ctx = kontext();
    for schliessen in ["esc", "daneben"] {
        rechtsklick(&mut ws, 0.0, 2.5);
        setzen(&mut ws, &ctx);
        assert!(menue(&ws).is_some(), "{schliessen}");
        if schliessen == "esc" {
            let esc = Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::default(),
            };
            bild(&mut ws, &ctx, vec![esc]);
        } else {
            let weit_weg = Rect::from_center_size(Pos2::new(900.0, 700.0), vec2(2.0, 2.0));
            klick(&mut ws, &ctx, weit_weg);
        }
        setzen(&mut ws, &ctx);
        assert!(menue(&ws).is_none(), "{schliessen}");
    }
}

fn auswahl(ws: &Workspace) -> Vec<u64> {
    let tab = ws.active_tab().id;
    ws.plugins
        .document
        .canvas
        .with_store(tab, w(), |s| s.selection.iter().copied().collect())
}

fn elemente(ws: &Workspace) -> usize {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.with_store(tab, w(), |s| s.len())
}

/// Wählt Element 1 mit einem Klick auf seine Mitte und öffnet das Menü darauf.
fn gewaehlt_mit_menue(ws: &mut Workspace) {
    let at = bei(0.0, 2.5);
    eingabe_in(
        ws,
        w(),
        &[
            Event::PointerMoved(at),
            knopf(at, PointerButton::Primary, true),
            knopf(at, PointerButton::Primary, false),
        ],
    );
    assert_eq!(auswahl(ws), vec![1]);
    rechtsklick(ws, 0.0, 2.5);
    assert!(menue(ws).is_some());
    nachrichten(ws);
}

#[test]
fn escape_and_closing_click_only_close_the_menu() {
    let ctx = kontext();
    for schliessen in ["esc", "daneben"] {
        let mut ws = mit_element();
        gewaehlt_mit_menue(&mut ws);
        setzen(&mut ws, &ctx);
        if schliessen == "esc" {
            let esc = Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::default(),
            };
            bild(&mut ws, &ctx, vec![esc]);
        } else {
            let weit_weg = Rect::from_center_size(Pos2::new(900.0, 700.0), vec2(2.0, 2.0));
            klick(&mut ws, &ctx, weit_weg);
        }
        assert!(menue(&ws).is_none(), "{schliessen}");
        assert_eq!(auswahl(&ws), vec![1], "{schliessen}: Auswahl bleibt");
        assert!(
            ws.active_tab().state.canvas_ui.outbox.is_empty(),
            "{schliessen}"
        );
        let n = nachrichten(&mut ws);
        assert!(
            n.iter().all(|t| !t.contains("escape")),
            "{schliessen}: {n:?}"
        );
        // Der nächste Esc ist wieder der der Fläche und leert die Auswahl.
        let esc = Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        };
        eingabe_in(&mut ws, w(), &[esc]);
        assert!(auswahl(&ws).is_empty(), "{schliessen}");
    }
}

#[test]
fn locked_document_greys_menu_commands() {
    let mut ws = mit_element();
    rechtsklick(&mut ws, 0.0, 2.5);
    let ctx = kontext();
    setzen(&mut ws, &ctx);
    let vorher = elemente(&ws);
    // Ein Wahlmodus oder eine alte Version sperrt das Dokument, während das Menü offen ist.
    ws.active_tab_mut().read_only = true;
    let shot = setzen(&mut ws, &ctx);
    let zeichnen = shot.rect_of("Zeichnen").expect("Eintrag");
    assert!(menue(&ws).unwrap().locked.is_some());
    klick(&mut ws, &ctx, zeichnen);
    assert_eq!(elemente(&ws), vorher, "gesperrt: nichts gezeichnet");
    // Auch ein schon gewählter Befehl läuft nicht mehr.
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w(), "fl-zeichnen".to_string(), None));
    plugin_canvas::deliver(&mut ws);
    assert_eq!(elemente(&ws), vorher);
    ws.active_tab_mut().read_only = false;
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w(), "fl-zeichnen".to_string(), None));
    plugin_canvas::deliver(&mut ws);
    assert!(elemente(&ws) > vorher);
}

#[test]
fn mutating_menu_command_is_one_undo_step() {
    let mut ws = mit_element();
    let vorher = schritte(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w(), "baum-plus".to_string(), Some(1)));
    plugin_canvas::deliver(&mut ws);
    assert_eq!(schritte(&ws), vorher + 1);
}

#[test]
fn command_id_and_submenu_key_do_not_collide() {
    use planora_plugin_host::runtime::MenuItem;
    let mut ws = mit_element();
    rechtsklick(&mut ws, 0.0, 2.5);
    let mut m = menue(&ws).unwrap().clone();
    m.items = vec![
        MenuItem {
            level: 0,
            kind: MenuKind::Submenu("x".into()),
        },
        MenuItem {
            level: 1,
            kind: MenuKind::Command("x".into()),
        },
    ];
    m.labels.insert("x".into(), "Befehl-X".into());
    m.titles.insert("x".into(), "Titel-X".into());
    assert_eq!(m.label(&m.items[0].kind), "Titel-X");
    assert_eq!(m.label(&m.items[1].kind), "Befehl-X");
}

#[test]
fn switching_the_workspace_closes_the_menu() {
    let mut ws = mit_element();
    rechtsklick(&mut ws, 0.0, 2.5);
    assert!(menue(&ws).is_some());
    plugin_canvas::switch_area(&mut ws, planora_app::drawing_state::WorkArea::Plugin(w()));
    assert!(menue(&ws).is_none());
}

#[test]
fn show_keeps_the_menu_open_without_input() {
    let mut ws = mit_element();
    rechtsklick(&mut ws, 0.0, 2.5);
    let m = menue(&ws).unwrap().clone();
    let ctx = kontext();
    let mut outcome = MenuOutcome::Closed;
    for _ in 0..3 {
        ctx.run_ui(raw(Vec::new()), |ui| {
            outcome = context_menu::show(ui, &m, &|k| m.label(k));
        })
        .drop_without_applying_deltas();
    }
    assert_eq!(outcome, MenuOutcome::Open);
}

#[test]
fn right_click_with_tool_ends_tool_without_menu() {
    let mut ws = arbeitsbereich("werkzeug");
    befehl(&mut ws, "fl-werkzeug");
    nachrichten(&mut ws);
    rechtsklick(&mut ws, 2.0, 2.0);
    let n = nachrichten(&mut ws);
    assert!(
        n.iter()
            .any(|t| t.contains("werkzeug-ende") && t.contains("context")),
        "{n:?}"
    );
    assert!(menue(&ws).is_none());
    let v = &ws.active_tab().state.canvas_ui.views[&w()];
    assert!(v.context_ask.is_none());
}

#[test]
fn empty_answer_shows_nothing() {
    let mut ws = mit_element();
    // Ins Leere: keine Treffer, das Plug-in antwortet mit nichts.
    rechtsklick(&mut ws, 20.0, 20.0);
    let v = &ws.active_tab().state.canvas_ui.views[&w()];
    assert!(v.context_ask.is_none() && v.menu.is_none());
    let ctx = kontext();
    let shot = setzen(&mut ws, &ctx);
    assert!(shot.rect_of("Zeichnen").is_none(), "{:?}", shot.0);
}

#[test]
fn giant_menu_is_cut() {
    let mut ws = mit_element();
    // Ein zweites Element mit Kennung 99 an derselben Stelle.
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    shared.with_store(tab, w(), |s| {
        let mut e = s.element(1).unwrap().1.clone();
        e.id = 99;
        s.upsert("a", vec![e]).unwrap();
    });
    rechtsklick(&mut ws, 0.0, 2.5);
    let m = menue(&ws).expect("Menü");
    assert!(!m.items.is_empty() && m.items.len() <= planora_plugin_host::MAX_MENU_ITEMS);
    assert!(
        m.items
            .iter()
            .all(|i| i.level < planora_plugin_host::MAX_MENU_DEPTH)
    );
    let state = &ws
        .plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .state;
    assert_eq!(*state, EntryState::Running);
}

#[test]
fn endless_context_menu_counts_as_failure() {
    let mut ws = mit_element();
    for n in 1..=3 {
        befehl(&mut ws, "menue-endlos-an");
        let t = Instant::now();
        rechtsklick(&mut ws, 0.0, 2.5);
        assert!(menue(&ws).is_none());
        assert!(
            t.elapsed() < Duration::from_millis(2500),
            "{:?}",
            t.elapsed()
        );
        let state = ws
            .plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap()
            .state
            .clone();
        if n < 3 {
            assert!(matches!(state, EntryState::Failed(_)), "{n}: {state:?}");
            // Neu starten: neue Instanz ohne den Schalter.
            ws.plugins.host.restart(FAELLE);
            warten(&mut ws, FAELLE);
            befehl(&mut ws, "fl-element");
        } else {
            assert_eq!(state, EntryState::Stopped);
        }
    }
}

/// E4-006: Wechselt der Arbeitsbereich auf anderem Weg als über `switch_area` (etwa durch eine
/// Zeichnung im Baum oder weil das Plug-in ausfällt), schließt das offene Kontextmenü der Fläche
/// trotzdem; es steht beim Zurückkehren nicht wieder da.
#[test]
fn context_menu_closes_on_area_switch() {
    use planora_app::drawing_state::WorkArea;
    let mut ws = mit_element();
    plugin_canvas::switch_area(&mut ws, WorkArea::Plugin(w()));
    rechtsklick(&mut ws, 0.0, 2.5);
    assert!(menue(&ws).is_some());
    // Der Bereich wird gesetzt, ohne `switch_area`.
    ws.active_tab_mut().state.drawing_ui.area = WorkArea::Model;
    plugin_document::sync(&mut ws);
    assert!(
        menue(&ws).is_none(),
        "das Menü gehört der verlassenen Fläche"
    );
    plugin_canvas::switch_area(&mut ws, WorkArea::Plugin(w()));
    assert!(menue(&ws).is_none(), "und steht nicht wieder da");
}
