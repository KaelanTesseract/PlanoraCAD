//! Plug-ins Etappe 3, Task 15: das Beispiel-Plug-in `beispiel-flaeche` (Vertrag 0.3) im Programm.
//! (Plug-ins Etappe 4, Task 12: das Paket ist jetzt Vertrag 0.4 – Kontextmenü, Tooltip, Einstellung,
//! Statuszeile, Menü „Erstellen“, Zwischenablage. Plug-ins Etappe 5: beide Pakete sind Vertrag 0.5.)
//! Zwei Arbeitsbereiche „Fläche A“ und „Fläche B“ mit Symbol aus dem Paket; Zeichnen, Wählen,
//! Verschieben und Löschen sind je ein Schritt; beide Flächen gleichzeitig zu sehen (eine im
//! Hauptfenster, eine abgedockt); `beispiel-hallo` läuft daneben weiter.
//!
//! Beide Pakete kommen aus `planora-plugin-host/tests/data`; Konfiguration und Projektordner
//! liegen in Temp (nie in AppData).

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::{self, PlanoraApp};
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::canvas::tool;
use planora_app::canvas::window as canvas_window;
use planora_app::canvas::xform::CanvasXform;
use planora_app::commands;
use planora_app::detach::{self, Place};
use planora_app::drawing_state::WorkArea;
use planora_app::keymap::dispatch;
use planora_app::keymap::{Action, Binding, KeyChord};
use planora_app::plugin_canvas::Clip;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{
    fonts, plugin_canvas, plugin_document, plugin_places as app_places, plugin_status, theme,
    workarea_switcher,
};
use planora_feature::SectionData;
use planora_plugin_host::EntryState;
use planora_plugin_host::command_places::CommandPlace;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::{
    DocumentEvent, Environment, FieldValue, LengthUnit, MenuKind, Theme,
};
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FLAECHE: &str = "planora.beispiel-flaeche";
const HALLO: &str = "planora.beispiel-hallo";
const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

/// Installiert `beispiel-flaeche` und `beispiel-hallo` in Temp.
fn orte(root: &Path) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    for name in ["beispiel-flaeche", "beispiel-hallo"] {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../planora-plugin-host/tests/data/{name}.pcplugin"));
        let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
        plugin_places::install(&p, &pkg, None).unwrap();
    }
    p
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    }
}

/// Ein Arbeitsbereich (Programm ohne Oberfläche) mit beiden laufenden Plug-ins.
fn arbeitsbereich(name: &str, ctx: &egui::Context) -> Workspace {
    arbeitsbereich_mit(name, ctx, Config::default())
}

/// Wie [`arbeitsbereich`], mit der gespeicherten Konfiguration `config` (Neustart).
fn arbeitsbereich_mit(name: &str, ctx: &egui::Context, config: Config) -> Workspace {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-bflaeche-{name}"));
    let mut ws = Workspace::new(Some(Library::open(&root.join("projekte")).unwrap()), config);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(orte(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    ctx.set_fonts(fonts::definitions());
    theme::apply(ctx, true);
    let start = Instant::now();
    loop {
        ctx.run_ui(raw(Vec::new()), |ui| plugins::show(ui.ctx(), &mut ws))
            .drop_without_applying_deltas();
        let laeuft = |id: &str| state(&ws, id) == Some(EntryState::Running);
        if laeuft(FLAECHE) && laeuft(HALLO) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    ws.plugins.update(&mut ws.config);
    ws.plugins.take_messages();
    ws
}

fn state(ws: &Workspace, id: &str) -> Option<EntryState> {
    ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.state.clone())
}

fn bereich_ref(name: &str) -> WsRef {
    intern(FLAECHE, name)
}

/// Der Plug-in-Arbeitsbereich, den das aktive Tab zeigt (ohne: „Fläche A“).
fn aktiv(ws: &Workspace) -> WsRef {
    match ws.active_tab().state.drawing_ui.area {
        WorkArea::Plugin(w) => w,
        _ => bereich_ref("flaeche-a"),
    }
}

/// Die Kennung des Plug-in-Arbeitsbereichs, den das aktive Tab zeigt (sonst leer).
fn bereich(ws: &Workspace) -> String {
    match ws.active_tab().state.drawing_ui.area {
        WorkArea::Plugin(w) => planora_app::canvas::registry::name(w)
            .map(|(_, w)| w)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// Die Texte der Einträge des Umschalters.
fn eintraege(ws: &Workspace) -> Vec<String> {
    let list = plugin_canvas::switcher_spaces(ws);
    workarea_switcher::items(&ws.active_tab().state, &list)
        .into_iter()
        .map(|i| i.label)
        .collect()
}

fn wechseln(ws: &mut Workspace, name: &str) {
    plugin_canvas::switch_area(ws, WorkArea::Plugin(bereich_ref(name)));
}

/// Ein Befehl des gezeigten Arbeitsbereichs (`rechteck` → `rechteck-a` in „Fläche A“).
fn befehl(ws: &mut Workspace, name: &str) {
    let k = if bereich(ws) == "flaeche-b" { "b" } else { "a" };
    plugin_document::run_command(ws, FLAECHE, &format!("{name}-{k}"));
}

/// 800 × 800 Punkte, Mitte im Ursprung, 10 Punkte je mm.
fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800.0, 800.0))
}

fn bei(p: [f64; 2]) -> Pos2 {
    Pos2::new((400.0 + 10.0 * p[0]) as f32, (400.0 - 10.0 * p[1]) as f32)
}

/// Ein Bild mit diesen Eingaben auf der gezeigten Fläche, danach die Zustellung.
fn eingabe(ws: &mut Workspace, events: &[Event]) {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let w = aktiv(ws);
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    ui.views.entry(w).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    tool::frame_input(ui, &shared, tab, w, rect(), events);
    plugin_canvas::deliver(ws);
}

fn knopf(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn klick(ws: &mut Workspace, p: [f64; 2]) {
    let at = bei(p);
    eingabe(
        ws,
        &[Event::PointerMoved(at), knopf(at, true), knopf(at, false)],
    );
}

fn bewege(ws: &mut Workspace, p: [f64; 2]) {
    eingabe(ws, &[Event::PointerMoved(bei(p))]);
}

/// Zieht mit gedrückter linker Taste von `von` nach `nach` in `schritte` Bildern.
fn ziehen(ws: &mut Workspace, von: [f64; 2], nach: [f64; 2], schritte: usize) {
    let a = bei(von);
    eingabe(ws, &[Event::PointerMoved(a), knopf(a, true)]);
    for i in 1..=schritte {
        let t = i as f64 / schritte as f64;
        bewege(
            ws,
            [
                von[0] + (nach[0] - von[0]) * t,
                von[1] + (nach[1] - von[1]) * t,
            ],
        );
    }
    eingabe(ws, &[knopf(bei(nach), false)]);
}

/// Ein Rahmen von links nach rechts (wählt, was ganz drin liegt).
fn rahmen_von_links(ws: &mut Workspace, von: [f64; 2], nach: [f64; 2]) {
    assert!(von[0] < nach[0]);
    ziehen(ws, von, nach, 3);
}

/// Eine Taste auf der Fläche wie im Programm: erst Aktionen und Befehle der Tastenbelegung, was
/// übrig bleibt, geht an die Fläche.
fn taste(ws: &mut Workspace, key: Key) {
    let w = aktiv(ws);
    ws.active_tab_mut().state.drawing_ui.area = WorkArea::Plugin(w);
    plugins::sync_keys(ws);
    let mut events = vec![Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }];
    let state = &ws.active_tab().state;
    let (area, scope) = (
        dispatch::current_area(state),
        dispatch::current_scope(state),
    );
    let pressed = dispatch::pressed_in(&mut events, true, &ws.keymap, area, |_| true);
    for &a in Action::ALL.iter().filter(|a| pressed.contains(a)) {
        let _ = commands::run_key_pressed(ws, a);
    }
    let ids = dispatch::pressed_plugin_in(&mut events, true, &ws.keymap, scope.as_deref());
    plugins::run_keys(ws, &ids);
    eingabe(ws, &events);
}

fn rueckgaengig(ws: &mut Workspace) {
    ws.active_tab_mut().undo().unwrap();
    plugin_document::sync(ws);
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Der Abschnitt von `beispiel-flaeche` im aktiven Tab.
fn abschnitt(ws: &Workspace) -> Option<Vec<u8>> {
    let s = ws.active_tab().state.document.plugin_section(FLAECHE)?;
    match &s.data {
        SectionData::Loaded { bytes, .. } => Some(bytes.to_vec()),
        SectionData::Damaged { .. } => panic!("beschädigt"),
    }
}

/// Die Kennungen der Ebene `id` der gezeigten Fläche im aktiven Tab.
fn ebene(ws: &Workspace, id: &str) -> Vec<u64> {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.with_store(tab, aktiv(ws), |s| {
        s.layers()
            .iter()
            .find(|l| l.info.id == id)
            .map_or(Vec::new(), |l| l.elements.keys().copied().collect())
    })
}

fn auswahl(ws: &Workspace) -> Vec<u64> {
    let tab = ws.active_tab().id;
    ws.plugins
        .document
        .canvas
        .with_store(tab, aktiv(ws), |s| s.selection.iter().copied().collect())
}

/// Alle Elemente der gezeigten Fläche.
fn gesamt(ws: &Workspace) -> usize {
    let tab = ws.active_tab().id;
    ws.plugins
        .document
        .canvas
        .with_store(tab, aktiv(ws), |s| s.len())
}

#[test]
fn two_workspaces_in_switcher() {
    let ctx = egui::Context::default();
    let ws = arbeitsbereich("umschalter", &ctx);
    let l = eintraege(&ws);
    assert!(
        l.ends_with(&["Fläche A".into(), "Fläche B".into()]),
        "{l:?}"
    );
    // Das Symbol kommt echt aus dem installierten Paket (`icons/flaeche.png`).
    let spaces = plugin_canvas::switcher_spaces(&ws);
    assert_eq!(spaces.len(), 2);
    for s in &spaces {
        let icon = s.icon.as_ref().expect("Symbol aus dem Paket");
        assert!(planora_app::plugin_icons::texture(&ctx, icon, false).is_some());
    }
    // Der Umschalter baut seine Liste in jedem Bild neu: die Platte wird nur beim ersten Mal
    // abgesucht (je Plug-in, Generation und Schlüssel), nicht in jedem Bild.
    let probes = ws.plugins.icons.probes();
    assert!(probes >= 1, "beim ersten Bau gesucht");
    for _ in 0..5 {
        assert_eq!(plugin_canvas::switcher_spaces(&ws), spaces);
    }
    assert_eq!(ws.plugins.icons.probes(), probes, "kein erneutes Suchen");
}

#[test]
fn draw_select_move_delete_each_one_step() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("schritte", &ctx);
    wechseln(&mut ws, "flaeche-a");
    // Rechteck mit Taste R: zwei Klicks, dazwischen Vorschau, ein Schritt.
    taste(&mut ws, Key::R);
    klick(&mut ws, [0.0, 0.0]);
    bewege(&mut ws, [20.0, 10.0]);
    assert_eq!(ebene(&ws, "vorschau").len() + vorschau_anonym(&ws), 1);
    klick(&mut ws, [20.0, 10.0]);
    assert_eq!(ebene(&ws, "rahmen").len(), 1);
    assert_eq!(vorschau_anonym(&ws), 0, "Vorschau geräumt");
    assert_eq!(schritte(&ws), 1);
    // Wie in Fusion bleibt das Werkzeug aktiv, bis Esc es beendet (ohne Schritt).
    assert!(werkzeug(&ws));
    taste(&mut ws, Key::Escape);
    assert!(!werkzeug(&ws));
    assert_eq!(schritte(&ws), 1);
    // Wählen mit dem Rahmen von links (nur ganz Umschlossenes).
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    assert_eq!(auswahl(&ws).len(), 1);
    // Verschieben: das Programm zieht, das Plug-in übernimmt `drag-finished` als einen Schritt.
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 3);
    assert_eq!(schritte(&ws), 2);
    assert_eq!(auswahl(&ws).len(), 1, "bleibt gewählt");
    // Entf gehört dem Befehl „Löschen“ dieses Arbeitsbereichs: ein Schritt.
    assert_eq!(
        ws.keymap.plugin_bindings(&format!("{FLAECHE}.loeschen-a")),
        [Binding::Key(KeyChord {
            key: Key::Delete,
            ctrl: false,
            shift: false,
            alt: false,
        })]
    );
    taste(&mut ws, Key::Delete);
    assert_eq!(ebene(&ws, "rahmen").len(), 0);
    assert_eq!(schritte(&ws), 3);
    for _ in 0..3 {
        rueckgaengig(&mut ws);
    }
    assert!(abschnitt(&ws).is_none());
    assert_eq!(gesamt(&ws), 0, "nach Rückgängig neu gezeichnet");
}

/// Läuft ein Werkzeug auf der gezeigten Fläche?
fn werkzeug(ws: &Workspace) -> bool {
    let tab = ws.active_tab().id;
    ws.plugins
        .document
        .canvas
        .with_store(tab, aktiv(ws), |s| s.tool)
}

#[test]
fn line_tool_continues_from_the_last_end() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("linie", &ctx);
    wechseln(&mut ws, "flaeche-a");
    taste(&mut ws, Key::L);
    for p in [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]] {
        klick(&mut ws, p);
    }
    // Zwei Linien, je ein Schritt; die zweite beginnt am Ende der ersten.
    assert_eq!(ebene(&ws, "linien").len(), 2);
    assert_eq!(schritte(&ws), 2);
    assert!(werkzeug(&ws));
    // Ein anderer Befehl beendet das Werkzeug.
    befehl(&mut ws, "rechteck");
    taste(&mut ws, Key::Escape);
    assert!(!werkzeug(&ws));
    assert_eq!(schritte(&ws), 2);
}

#[test]
fn delete_key_is_rebindable() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("umbelegen", &ctx);
    wechseln(&mut ws, "flaeche-a");
    befehl(&mut ws, "zweitausend");
    let ganz = |ws: &mut Workspace| rahmen_von_links(ws, [-1.0, -1.0], [5.0, 4.0]);
    ganz(&mut ws);
    assert_eq!(auswahl(&ws).len(), 1, "ein Rechteck in der Ecke");
    let k = Binding::Key(KeyChord {
        key: Key::K,
        ctrl: false,
        shift: false,
        alt: false,
    });
    ws.keymap
        .set_plugin(&format!("{FLAECHE}.loeschen-a"), 0, k)
        .expect("K frei");
    // Entf gehört jetzt niemandem mehr und löscht nichts; K löscht.
    taste(&mut ws, Key::Delete);
    assert_eq!(gesamt(&ws), 2000);
    taste(&mut ws, Key::K);
    assert_eq!(gesamt(&ws), 1999);
}

/// Die Elemente ohne Kennung in der Ebene `vorschau`.
fn vorschau_anonym(ws: &Workspace) -> usize {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.with_store(tab, aktiv(ws), |s| {
        s.layers()
            .iter()
            .find(|l| l.info.id == "vorschau")
            .map_or(0, |l| l.anonymous.len())
    })
}

#[test]
fn two_thousand_command() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("zweitausend", &ctx);
    wechseln(&mut ws, "flaeche-a");
    befehl(&mut ws, "zweitausend");
    assert_eq!(gesamt(&ws), 2000);
    assert_eq!(schritte(&ws), 1);
    // Der Baum zeigt die Ebenen mit Auge und darunter die Elemente.
    let baum = ws
        .plugins
        .host
        .workspace_tree(FLAECHE, "flaeche-a")
        .unwrap();
    assert_eq!(baum.len(), 2002);
    assert!(baum.iter().filter(|n| n.visible.is_some()).count() == 2);
}

#[test]
fn hallo_still_runs_next_to_flaeche() {
    let ctx = egui::Context::default();
    let ws = arbeitsbereich("hallo", &ctx);
    assert_eq!(state(&ws, HALLO), Some(EntryState::Running));
    assert_eq!(state(&ws, FLAECHE), Some(EntryState::Running));
}

// -------------------------------------------------------------------------------------------
// Beide Flächen gleichzeitig: die ganze App mit echten Kindfenstern
// -------------------------------------------------------------------------------------------

struct App {
    app: PlanoraApp,
    screen: common::Screen,
}

impl App {
    fn neu(name: &str) -> App {
        let screen = common::Screen::with_viewports(SIZE.x, SIZE.y);
        let ws = arbeitsbereich(name, &screen.ctx);
        let mut a = App {
            app: PlanoraApp::for_tests(ws),
            screen,
        };
        a.settle();
        a
    }

    fn ws(&self) -> &Workspace {
        self.app.ws()
    }

    fn ws_mut(&mut self) -> &mut Workspace {
        self.app.ws_mut()
    }

    fn frame(&mut self) {
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        self.screen
            .frame_ui_shapes(Vec::new(), &mut |ui| app.ui(ui, &mut f));
    }

    fn settle(&mut self) {
        for _ in 0..5 {
            self.frame();
        }
    }
}

/// Das Fenster der Fläche `name`.
fn fenster(name: &str) -> egui::ViewportId {
    detach::viewport_id(Place::Canvas(bereich_ref(name).0))
}

/// Hat die Ansicht von `name` im aktiven Tab den Stand der Ebene `rahmen` gebaut?
fn gebaut(a: &App, name: &str) -> bool {
    let w = bereich_ref(name);
    let tab = a.ws().active_tab().id;
    let stand = a.ws().plugins.document.canvas.with_store(tab, w, |s| {
        s.layers()
            .iter()
            .find(|l| l.info.id == "rahmen")
            .map(|l| l.revision)
    });
    let view = a.ws().active_tab().state.canvas_ui.views.get(&w);
    let netz = view.and_then(|v| v.cache.get("rahmen")).map(|m| m.revision);
    stand.is_some() && netz == stand
}

#[test]
fn both_canvases_visible_at_once() {
    let mut a = App::neu("beide");
    wechseln(a.ws_mut(), "flaeche-b");
    a.settle();
    // Abdocken der gezeigten Fläche B: das Hauptfenster geht auf den Geschwister-Arbeitsbereich
    // desselben Plug-ins (Fläche A), nicht auf „Konstruktion“.
    let ctx = a.screen.ctx.clone();
    canvas_window::detach(&ctx, a.ws_mut(), bereich_ref("flaeche-b"));
    a.settle();
    assert!(canvas_window::is_detached(
        &a.ws().active_tab().state,
        bereich_ref("flaeche-b")
    ));
    assert_eq!(
        bereich(a.ws()),
        "flaeche-a",
        "Geschwister statt Konstruktion"
    );
    wechseln(a.ws_mut(), "flaeche-a");
    assert!(
        a.screen.child_runs(fenster("flaeche-b")) > 0,
        "Fenster offen"
    );
    // Beide Flächen bekommen Inhalt; ein einziges Bild zeichnet beide.
    plugin_document::run_command(a.ws_mut(), FLAECHE, "zweitausend-a");
    plugin_document::run_command(a.ws_mut(), FLAECHE, "zweitausend-b");
    assert!(!gebaut(&a, "flaeche-a") && !gebaut(&a, "flaeche-b"));
    let vorher = a.screen.child_runs(fenster("flaeche-b"));
    a.frame();
    assert!(
        a.screen.child_runs(fenster("flaeche-b")) > vorher,
        "Fenster offen"
    );
    assert!(gebaut(&a, "flaeche-a"), "Hauptfenster zeichnet Fläche A");
    assert!(gebaut(&a, "flaeche-b"), "Fenster zeichnet Fläche B");
    // Auf GitHub (Ubuntu) stand hier einmal „Konstruktion“: Meldung, Zustand und Protokoll des
    // Plug-ins sagen, warum der Bereich wegfiel.
    let ws = a.ws();
    let protokoll: Vec<String> = ws
        .plugins
        .log
        .entries(FLAECHE)
        .map(planora_app::plugin_log::line)
        .collect();
    assert_eq!(
        bereich(ws),
        "flaeche-a",
        "Meldung {:?}, Zustand {:?}, Protokoll {protokoll:?}",
        ws.active_tab().state.message,
        state(ws, FLAECHE)
    );
}

// -------------------------------------------------------------------------------------------
// Vertrag 0.4 (Plug-ins Etappe 4, Task 12)
// -------------------------------------------------------------------------------------------

/// Die Nachrichten und Statusmeldungen der Plug-ins ankommen lassen.
fn nachrichten(ws: &mut Workspace) -> Vec<String> {
    ws.plugins.update(&mut ws.config);
    ws.plugins
        .take_messages()
        .into_iter()
        .map(|(_, t)| t)
        .collect()
}

/// Zeichnet in „Fläche A“ ein Rechteck von (0, 0) nach (20, 10) (ein Schritt) und beendet das
/// Werkzeug.
fn mit_rechteck(name: &str) -> Workspace {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich(name, &ctx);
    wechseln(&mut ws, "flaeche-a");
    taste(&mut ws, Key::R);
    klick(&mut ws, [0.0, 0.0]);
    klick(&mut ws, [20.0, 10.0]);
    taste(&mut ws, Key::Escape);
    assert_eq!(gesamt(&ws), 1);
    assert_eq!(schritte(&ws), 1);
    ws
}

fn rechtsklick(ws: &mut Workspace, p: [f64; 2]) {
    let at = bei(p);
    let taste = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::default(),
    };
    eingabe(ws, &[Event::PointerMoved(at), taste(true), taste(false)]);
}

/// Ein Kontextmenü als Ziel und Einträge: (Ebene, „c:<Befehl>“ | „s:<Schlüssel>“ | „-“).
type Menue = (Option<u64>, Vec<(u8, String)>);

/// Das offene Kontextmenü der gezeigten Fläche.
fn menue(ws: &Workspace) -> Option<Menue> {
    let m = ws
        .active_tab()
        .state
        .canvas_ui
        .views
        .get(&aktiv(ws))?
        .menu
        .as_ref()?;
    let items = m
        .items
        .iter()
        .map(|i| {
            let t = match &i.kind {
                MenuKind::Command(c) => format!("c:{c}"),
                MenuKind::Separator => "-".to_string(),
                MenuKind::Submenu(k) => format!("s:{k}"),
            };
            (i.level, t)
        })
        .collect();
    Some((m.target, items))
}

#[test]
fn flaeche_0_4_context_menu_deletes_with_undo_button() {
    let mut ws = mit_rechteck("kontextmenue");
    let id = ebene(&ws, "rahmen")[0];
    // Rechtsklick auf die untere Kante: „Löschen“ und das Untermenü „Ebene“ (mit der anderen
    // Ebene), Ziel ist das Element unter dem Zeiger.
    rechtsklick(&mut ws, [10.0, 0.0]);
    let (ziel, items) = menue(&ws).expect("Kontextmenü");
    assert_eq!(ziel, Some(id));
    assert_eq!(
        items,
        vec![
            (0, "c:loeschen-a".to_string()),
            (0, "s:menue-ebene".to_string()),
            (1, "c:ebene-linien-a".to_string()),
        ]
    );
    // „Löschen“ wählen: das Element ist weg, ein Schritt mehr.
    let w = aktiv(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w, "loeschen-a".to_string(), ziel));
    plugin_canvas::deliver(&mut ws);
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 0);
    assert_eq!(schritte(&ws), 2);
    // Die Statuszeile meldet den Erfolg mit dem Knopf „Rückgängig“.
    let meldung = ws
        .plugins
        .status
        .history()
        .next()
        .cloned()
        .expect("Statusmeldung");
    assert!(meldung.text.ends_with("1 Element gelöscht"), "{meldung:?}");
    assert_eq!(meldung.expires_s, 5);
    let (beschriftung, befehl) = meldung.button.expect("Knopf");
    assert_eq!(beschriftung, "Rückgängig");
    // Der Knopf holt das Element zurück (auch ein Schritt).
    plugin_status::run_button(&mut ws, FLAECHE, &befehl);
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 1);
    assert_eq!(ebene(&ws, "rahmen").len(), 1);
    assert_eq!(schritte(&ws), 3);
}

#[test]
fn flaeche_context_menu_moves_to_other_layer() {
    let mut ws = mit_rechteck("ebene");
    let id = ebene(&ws, "rahmen")[0];
    let w = aktiv(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w, "ebene-linien-a".to_string(), Some(id)));
    plugin_canvas::deliver(&mut ws);
    nachrichten(&mut ws);
    assert!(ebene(&ws, "rahmen").is_empty());
    assert_eq!(ebene(&ws, "linien"), vec![id]);
    assert_eq!(schritte(&ws), 2);
    // Rückgängig bringt es zurück.
    rueckgaengig(&mut ws);
    assert_eq!(ebene(&ws, "rahmen"), vec![id]);
}

#[test]
fn flaeche_tooltip_shows_size() {
    let mut ws = mit_rechteck("tooltip");
    let id = ebene(&ws, "rahmen")[0];
    assert_eq!(
        ws.plugins.host.tooltip(FLAECHE, "flaeche-a", id).as_deref(),
        Some("20 × 10 mm")
    );
    assert_eq!(
        ws.plugins.host.tooltip(FLAECHE, "flaeche-a", id + 100),
        None
    );
    // Der Baumknoten bringt denselben Tooltip mit.
    let baum = ws
        .plugins
        .host
        .workspace_tree(FLAECHE, "flaeche-a")
        .unwrap();
    let knoten = baum.iter().find(|n| n.id == format!("e{id}")).unwrap();
    assert_eq!(knoten.tooltip.as_deref(), Some("20 × 10 mm"));
}

/// Das Raster der Fläche `name` im aktiven Tab (mm).
fn raster(ws: &Workspace, name: &str) -> f64 {
    let tab = ws.active_tab().id;
    ws.plugins
        .document
        .canvas
        .with_store(tab, bereich_ref(name), |s| s.grid_mm)
}

#[test]
fn flaeche_grid_setting_applies_and_persists() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("gitter", &ctx);
    wechseln(&mut ws, "flaeche-a");
    assert_eq!(raster(&ws, "flaeche-a"), 1.0, "Vorgabe wie bisher");
    // „Gitterweite“ 2 mm im Einstellungsdialog (wie nach „OK“).
    assert!(ws.plugins.host.has_settings(FLAECHE));
    ws.plugins
        .host
        .apply_settings(
            FLAECHE,
            &[(
                "gitter".to_string(),
                FieldValue::Number((2.0, String::new())),
            )],
        )
        .unwrap();
    nachrichten(&mut ws);
    assert_eq!(raster(&ws, "flaeche-a"), 2.0);
    assert_eq!(raster(&ws, "flaeche-b"), 2.0);
    assert!(plugins::persist(&mut ws));
    let config = Config::read_from(&ws.config_path).expect("config.json");
    assert_eq!(config.plugins[FLAECHE].settings["gitter"], "2");
    drop(ws);
    // Nach dem Neustart gilt sie wieder.
    let mut ws = arbeitsbereich_mit("gitter-neu", &ctx, config);
    wechseln(&mut ws, "flaeche-a");
    nachrichten(&mut ws);
    assert_eq!(raster(&ws, "flaeche-a"), 2.0);
}

#[test]
fn flaeche_rectangle_in_create_menu() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("erstellen", &ctx);
    // „Rechteck“ steht unter „Erstellen“ nur im eigenen Arbeitsbereich (Handtest F1) und bleibt
    // in der Leiste.
    wechseln(&mut ws, "flaeche-b");
    let gruppen = app_places::commands_at(&ws, CommandPlace::MenuCreate);
    let eigene: Vec<_> = gruppen.iter().filter(|g| g.plugin == FLAECHE).collect();
    assert_eq!(eigene.len(), 1, "{gruppen:?}");
    let ids: Vec<&str> = eigene[0]
        .commands
        .iter()
        .map(|c| c.command.as_str())
        .collect();
    assert_eq!(ids, ["rechteck-b", "raster-b"]);
    let labels: Vec<&str> = eigene[0]
        .commands
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(labels, ["Rechteck", "Raster füllen"]);
    // Die Wahl führt den Befehl mit dem Arbeitsbereich der Anmeldung aus; das Werkzeug startet
    // dort.
    app_places::run(&mut ws, FLAECHE, "rechteck-b");
    nachrichten(&mut ws);
    assert_eq!(bereich(&ws), "flaeche-b");
    let tab = ws.active_tab().id;
    let laeuft = |name: &str| {
        ws.plugins
            .document
            .canvas
            .with_store(tab, bereich_ref(name), |s| s.tool)
    };
    assert!(laeuft("flaeche-b"));
    assert!(!laeuft("flaeche-a"));
}

#[test]
fn flaeche_paste_is_one_step() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("einfuegen", &ctx);
    wechseln(&mut ws, "flaeche-a");
    let w = aktiv(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w)
        .or_default()
        .had_focus = true;
    plugin_canvas::clipboard(
        &mut ws,
        Clip::Paste("rechteck 0 0 4 2\nunsinn\nlinie 1 1 5 5\n".into()),
    );
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 2);
    assert_eq!(schritte(&ws), 1);
    assert_eq!(auswahl(&ws).len(), 2, "das Eingefügte ist gewählt");
    rueckgaengig(&mut ws);
    assert_eq!(gesamt(&ws), 0);
}

#[test]
fn hallo_is_1_1_in_addins_only() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-hallo.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(pkg.manifest.api, "1.1");
    assert_eq!(pkg.manifest.version.to_string(), "0.3.0");
    // Der Befehl steht nur unter „Zusatzmodule“.
    let ctx = egui::Context::default();
    let ws = arbeitsbereich("hallo-02", &ctx);
    let hat_hallo = |place| {
        app_places::commands_at(&ws, place)
            .iter()
            .any(|g| g.plugin == HALLO)
    };
    assert!(hat_hallo(CommandPlace::MenuAddins));
    for place in [
        CommandPlace::MenuCreate,
        CommandPlace::MenuInsert,
        CommandPlace::MenuInspect,
        CommandPlace::ToolbarCreate,
        CommandPlace::ToolbarModify,
        CommandPlace::ToolbarInspect,
        CommandPlace::TreeBody,
    ] {
        assert!(!hat_hallo(place), "{place:?}");
    }
}

/// Die Hilfsbefehle (Kontextmenü, Statusknopf) tragen den Platz `hidden`: sie stehen unter
/// keinem Platz und nicht in der Tastenbelegung.
#[test]
fn helper_commands_are_hidden() {
    let ctx = egui::Context::default();
    let ws = arbeitsbereich("hilfsbefehle", &ctx);
    let cmds = ws.plugins.host.commands();
    let hilfs: Vec<_> = cmds
        .iter()
        .filter(|c| c.command.starts_with("rueckgaengig-") || c.command.starts_with("ebene-"))
        .collect();
    assert!(!hilfs.is_empty());
    assert!(
        hilfs.iter().all(|c| c.places == [CommandPlace::Hidden]),
        "{:?}",
        hilfs
            .iter()
            .map(|c| (&c.command, &c.places))
            .collect::<Vec<_>>()
    );
    // Die Befehle der Leiste bleiben sichtbar.
    assert!(
        cmds.iter()
            .any(|c| c.command == "linie-a" && c.places == [CommandPlace::MenuAddins])
    );
}

/// Das gezeigte Rechteck „löschen“ wie im Kontextmenü gewählt.
fn loeschen_per_menue(ws: &mut Workspace, id: u64) {
    let w = aktiv(ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .chosen
        .push((w, "loeschen-a".to_string(), Some(id)));
    plugin_canvas::deliver(ws);
    nachrichten(ws);
}

/// Der Knopf „Rückgängig“ der jüngsten Meldung.
fn status_knopf(ws: &mut Workspace) {
    let (_, befehl) = ws
        .plugins
        .status
        .history()
        .find_map(|m| m.button.clone())
        .expect("Knopf");
    plugin_status::run_button(ws, FLAECHE, &befehl);
    nachrichten(ws);
}

#[test]
fn flaeche_section_is_schema_2_and_upgrades_from_1() {
    let ws = mit_rechteck("schema");
    let s = ws
        .active_tab()
        .state
        .document
        .plugin_section(FLAECHE)
        .unwrap();
    assert_eq!(s.schema, 2);
    // Schema 1 hat dieselben Bytes: die Umstellung gibt sie unverändert zurück.
    let mut ws = ws;
    let bytes = vec![1, 2, 3];
    assert_eq!(
        ws.plugins.host.upgrade_section(FLAECHE, 1, bytes.clone()),
        Ok(bytes)
    );
    assert!(ws.plugins.host.upgrade_section(FLAECHE, 0, vec![]).is_err());
    let lesen = |name: &str| {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../planora-plugin-host/tests/data/{name}.pcplugin"));
        Package::read(&std::fs::read(file).unwrap())
            .unwrap()
            .manifest
            .document_schema
    };
    assert_eq!(lesen("beispiel-flaeche"), Some(2));
}

#[test]
fn flaeche_undo_button_after_ctrl_z_makes_no_duplicate() {
    let mut ws = mit_rechteck("knopf-strg-z");
    let id = ebene(&ws, "rahmen")[0];
    loeschen_per_menue(&mut ws, id);
    assert_eq!(gesamt(&ws), 0);
    rueckgaengig(&mut ws);
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 1);
    let schritte_vorher = schritte(&ws);
    status_knopf(&mut ws);
    assert_eq!(gesamt(&ws), 1, "kein Duplikat");
    assert_eq!(schritte(&ws), schritte_vorher);
}

#[test]
fn flaeche_undo_button_after_tab_switch_inserts_nothing() {
    let mut ws = mit_rechteck("knopf-tab");
    let id = ebene(&ws, "rahmen")[0];
    loeschen_per_menue(&mut ws, id);
    ws.new_tab();
    // Das Programm meldet den Wechsel des Tabs (`switched`).
    plugin_document::sync(&mut ws);
    nachrichten(&mut ws);
    status_knopf(&mut ws);
    assert_eq!(gesamt(&ws), 0, "nichts im anderen Tab");
    assert_eq!(schritte(&ws), 0);
    ws.activate(0);
    plugin_document::sync(&mut ws);
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 0, "auch nicht zurück im ersten");
}

#[test]
fn flaeche_old_undo_button_does_nothing_after_other_steps() {
    let mut ws = mit_rechteck("knopf-alt");
    let id = ebene(&ws, "rahmen")[0];
    loeschen_per_menue(&mut ws, id);
    let alt = ws.plugins.status.history().next().cloned().unwrap();
    // Danach ein anderer Schritt: ein Rechteck wird eingefügt.
    let w = aktiv(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w)
        .or_default()
        .had_focus = true;
    plugin_canvas::clipboard(&mut ws, Clip::Paste("rechteck 0 0 1 1".into()));
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 1);
    let (_, befehl) = alt.button.unwrap();
    plugin_status::run_button(&mut ws, FLAECHE, &befehl);
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 1, "der alte Knopf tut nichts");
}

/// Der Text, den die Plug-ins nach Kopieren oder Ausschneiden in die Zwischenablage gelegt haben.
fn zwischenablage(ws: &mut Workspace) -> Vec<String> {
    let ctx = egui::Context::default();
    let out = ctx.run_ui(raw(Vec::new()), |ui| plugins::show(ui.ctx(), ws));
    let texte = out
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    out.drop_without_applying_deltas();
    texte
}

fn fokus(ws: &mut Workspace) {
    let w = aktiv(ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w)
        .or_default()
        .had_focus = true;
}

#[test]
fn flaeche_copy_and_cut_write_text() {
    let mut ws = mit_rechteck("kopieren");
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    assert_eq!(auswahl(&ws).len(), 1);
    fokus(&mut ws);
    plugin_canvas::clipboard(&mut ws, Clip::Copy);
    assert_eq!(zwischenablage(&mut ws), ["rechteck 0 0 20 10\n"]);
    assert_eq!(gesamt(&ws), 1, "Kopieren ändert nichts");
    // Ausschneiden: derselbe Text, die Elemente sind weg; Schritt und Meldung heißen „Ausschneiden“.
    plugin_canvas::clipboard(&mut ws, Clip::Cut);
    nachrichten(&mut ws);
    assert_eq!(zwischenablage(&mut ws), ["rechteck 0 0 20 10\n"]);
    assert_eq!(gesamt(&ws), 0);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Ausschneiden")
    );
    let m = ws.plugins.status.history().next().cloned().unwrap();
    assert!(m.text.ends_with("1 Element ausgeschnitten"), "{m:?}");
}

#[test]
fn flaeche_line_tooltip_and_decimal_comma() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("linie-tooltip", &ctx);
    wechseln(&mut ws, "flaeche-a");
    fokus(&mut ws);
    plugin_canvas::clipboard(
        &mut ws,
        Clip::Paste("linie 0 0 3 4\nrechteck 4 2.5 0 0\n".into()),
    );
    nachrichten(&mut ws);
    let ids = ebene(&ws, "linien");
    assert_eq!(ids.len(), 1);
    assert_eq!(
        ws.plugins
            .host
            .tooltip(FLAECHE, "flaeche-a", ids[0])
            .as_deref(),
        Some("Länge 5 mm")
    );
    // Auf Deutsch mit Komma, sobald das Programm es meldet.
    ws.plugins.host.set_environment(Environment {
        theme: Theme::Dark,
        unit: LengthUnit::Mm,
        decimal: ",".into(),
        language: "de".into(),
    });
    ws.plugins.host.deliver_environment();
    nachrichten(&mut ws);
    let rahmen = ebene(&ws, "rahmen");
    assert_eq!(
        ws.plugins
            .host
            .tooltip(FLAECHE, "flaeche-a", rahmen[0])
            .as_deref(),
        Some("4 × 2,5 mm")
    );
    // Das Rechteck mit umgekehrten Ecken ist normalisiert: `a` unten links.
    let bytes = abschnitt(&ws).unwrap();
    let f = |von: usize| f64::from_le_bytes(bytes[von..von + 8].try_into().unwrap());
    let zeile = |n: usize| 4 + n * 42;
    let rechteck = (0..2).map(zeile).find(|z| bytes[z + 9] == 0).unwrap();
    assert_eq!((f(rechteck + 10), f(rechteck + 18)), (0.0, 0.0));
    assert_eq!((f(rechteck + 26), f(rechteck + 34)), (4.0, 2.5));
}

// -------------------------------------------------------------------------------------------
// Handtest Etappe 4 (2026-11-27): Funde F1 bis F6, möglichst über den echten Weg durch die App
// -------------------------------------------------------------------------------------------

impl App {
    /// Ein Bild der ganzen App mit diesen Eingaben; liefert die Texte im Bild.
    fn bild(&mut self, events: Vec<Event>) -> Vec<common::Seen> {
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        self.screen
            .frame_ui_shapes(events, &mut |ui| app.ui(ui, &mut f))
            .0
    }

    /// Ein Bild der ganzen App; liefert die ganze Ausgabe (Befehle an die Plattform).
    fn bild_ausgabe(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        self.screen
            .frame_ui_output(events, &mut |ui| app.ui(ui, &mut f))
    }

    /// Der Bildpunkt des Weltpunkts `p` (mm) auf der gezeigten Fläche.
    fn punkt(&self, p: [f64; 2]) -> Pos2 {
        let rect = planora_app::shell_panels::last_layout(&self.screen.ctx)
            .expect("Layout")
            .free;
        let w = aktiv(self.ws());
        self.ws().active_tab().state.canvas_ui.views[&w]
            .xform
            .to_screen(rect, p)
    }

    /// Ein Klick mit `button` an `at` in drei Bildern (Bewegen, Drücken, Loslassen).
    fn klick_mit(&mut self, at: Pos2, button: PointerButton) -> Vec<common::Seen> {
        let b = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::default(),
        };
        self.bild(vec![Event::PointerMoved(at)]);
        self.bild(vec![b(true)]);
        self.bild(vec![b(false)])
    }

    /// `n` Bilder ohne Eingabe; liefert die Texte des letzten.
    fn ruhe(&mut self, n: usize) -> Vec<common::Seen> {
        let mut seen = Vec::new();
        for _ in 0..n {
            seen = self.bild(Vec::new());
        }
        seen
    }

    /// Strg gedrückt, `event` (so liefert winit Strg+C/X/V), Strg los, danach ein paar Bilder;
    /// liefert, was ins Systemfenster zu kopieren war.
    fn kuerzel(&mut self, event: Event) -> Vec<String> {
        let mut copied = Vec::new();
        for events in [
            vec![Event::ModifiersChanged(Modifiers::COMMAND)],
            vec![event],
            vec![Event::ModifiersChanged(Modifiers::default())],
            Vec::new(),
            Vec::new(),
        ] {
            let out = self.bild_ausgabe(events);
            copied.extend(kopiert(&out));
            out.drop_without_applying_deltas();
        }
        copied
    }
}

/// Was eine Ausgabe ins Systemfenster kopieren lässt.
fn kopiert(out: &egui::FullOutput) -> Vec<String> {
    out.platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// Die ganze App in „Fläche A“ mit einem Rechteck von (0, 0) nach (20, 10) (ein Schritt, Werkzeug
/// beendet); die Fläche ist eingeschwungen.
fn app_mit_rechteck(name: &str) -> App {
    let mut a = App::neu(name);
    wechseln(a.ws_mut(), "flaeche-a");
    a.ruhe(5);
    {
        let ws = a.ws_mut();
        taste(ws, Key::R);
        klick(ws, [0.0, 0.0]);
        klick(ws, [20.0, 10.0]);
        taste(ws, Key::Escape);
    }
    a.ruhe(5);
    assert_eq!(gesamt(a.ws()), 1, "Rechteck gezeichnet");
    assert_eq!(schritte(a.ws()), 1);
    a
}

/// Rechtsklick auf die untere Kante und „Löschen“ im Kontextmenü (über die Oberfläche).
fn loeschen_ueber_kontextmenue(a: &mut App) {
    let kante = a.punkt([10.0, 0.0]);
    a.klick_mit(kante, PointerButton::Secondary);
    let seen = a.ruhe(3);
    assert!(menue(a.ws()).is_some(), "Kontextmenü offen");
    // Das Menü liegt über allem: der letzte Text „Löschen“ im Bild (der erste ist die Leiste).
    let loeschen = seen
        .iter()
        .rfind(|x| x.text == "Löschen")
        .unwrap_or_else(|| panic!("Löschen: {}", common::join(&seen)))
        .rect
        .center();
    a.klick_mit(loeschen, PointerButton::Primary);
    a.ruhe(3);
    assert_eq!(gesamt(a.ws()), 0, "gelöscht");
}

/// Die Befehle von `beispiel-flaeche` unter „Erstellen“ im gezeigten Bereich.
fn erstellen(ws: &Workspace) -> Vec<String> {
    app_places::commands_at(ws, CommandPlace::MenuCreate)
        .into_iter()
        .filter(|g| g.plugin == FLAECHE)
        .flat_map(|g| g.commands)
        .map(|c| c.command)
        .collect()
}

/// F1 und F2: Ein Befehl mit Arbeitsbereich steht an seinen Plätzen nur, solange dieser
/// Arbeitsbereich aktiv ist (wie in Fusion gehören Menüs und Leisten zum aktiven Arbeitsbereich).
#[test]
fn f1_workspace_commands_only_in_their_workspace() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("f1-plaetze", &ctx);
    assert_eq!(ws.active_tab().state.drawing_ui.area, WorkArea::Model);
    assert!(erstellen(&ws).is_empty(), "in Konstruktion kein Rechteck");
    wechseln(&mut ws, "flaeche-a");
    assert_eq!(erstellen(&ws), ["rechteck-a", "raster-a"]);
    wechseln(&mut ws, "flaeche-b");
    assert_eq!(erstellen(&ws), ["rechteck-b", "raster-b"]);
    // Befehle ohne Arbeitsbereich (beispiel-hallo) bleiben überall.
    let hallo = |ws: &Workspace| {
        app_places::commands_at(ws, CommandPlace::MenuAddins)
            .iter()
            .any(|g| g.plugin == HALLO)
    };
    assert!(hallo(&ws));
    plugin_canvas::switch_area(&mut ws, WorkArea::Model);
    assert!(hallo(&ws));
}

/// F3: Der Knopf „Rückgängig“ in der Statuszeile verschwindet nicht unter dem Zeiger. Im
/// Handtest lief die Meldung (5 s) ab, während der Zeiger auf dem Knopf lag: der Klick ging ins
/// Leere, die Meldung verschwand, das Rechteck kam nicht zurück.
#[test]
fn f3_status_button_stays_while_pointer_rests_on_it() {
    let mut a = app_mit_rechteck("f3-knopf");
    loeschen_ueber_kontextmenue(&mut a);
    let seen = a.ruhe(1);
    let knopf = common::find(&seen, "Rückgängig")
        .unwrap_or_else(|| panic!("Knopf: {}", common::join(&seen)))
        .rect
        .center();
    // Der Zeiger kommt über die Fläche zum Knopf und liest dort länger als die Ablaufzeit.
    let start = a.punkt([10.0, 0.0]);
    for i in 1..=10 {
        let t = i as f32 / 10.0;
        a.bild(vec![Event::PointerMoved(start + (knopf - start) * t)]);
    }
    for _ in 0..7 {
        a.screen.advance(1.0);
        a.bild(Vec::new());
    }
    let seen = a.ruhe(1);
    assert!(
        common::find(&seen, "Rückgängig").is_some(),
        "Knopf noch da: {}",
        common::join(&seen)
    );
    a.klick_mit(knopf, PointerButton::Primary);
    a.ruhe(3);
    assert_eq!(gesamt(a.ws()), 1, "der Knopf holt das Rechteck zurück");
    assert_eq!(schritte(a.ws()), 3);
    // Weg vom Feld läuft die Meldung ab.
    let weg = a.punkt([-30.0, -30.0]);
    a.bild(vec![Event::PointerMoved(weg)]);
    for _ in 0..7 {
        a.screen.advance(1.0);
        a.bild(Vec::new());
    }
    let seen = a.ruhe(1);
    assert!(
        common::find(&seen, "Rückgängig").is_none(),
        "abgelaufen: {}",
        common::join(&seen)
    );
}

/// F4: Ein reiner Hinweis des Programms („Rückgängig: …“) weicht einer jüngeren Meldung eines
/// Plug-ins; die jüngste gewinnt.
#[test]
fn f4_younger_plugin_status_beats_undo_hint() {
    let mut a = app_mit_rechteck("f4-hinweis");
    // Strg+Z über die Tastenbelegung: die Statuszeile zeigt „Rückgängig: …“.
    let _ = commands::run_key_pressed(a.ws_mut(), Action::Undo);
    let seen = a.ruhe(3);
    assert!(
        seen.iter().any(|x| x.text.starts_with("Rückgängig: ")),
        "{}",
        common::join(&seen)
    );
    let _ = commands::run_key_pressed(a.ws_mut(), Action::Redo);
    a.ruhe(3);
    assert_eq!(gesamt(a.ws()), 1);
    loeschen_ueber_kontextmenue(&mut a);
    let seen = a.ruhe(2);
    assert!(
        seen.iter().any(|x| x.text.ends_with("1 Element gelöscht")),
        "die Meldung des Plug-ins steht vorn: {}",
        common::join(&seen)
    );
    // Ein jüngerer Hinweis des Programms gewinnt wieder (der Zeiger steht über der Fläche, die
    // Zeile zeigt dann die Koordinaten; die Meldung des Plug-ins ist nicht mehr vorn).
    let _ = commands::run_key_pressed(a.ws_mut(), Action::Undo);
    let seen = a.ruhe(2);
    assert!(
        a.ws()
            .active_tab()
            .state
            .info
            .as_deref()
            .is_some_and(|i| i.starts_with("Rückgängig: ")),
        "{:?}",
        a.ws().active_tab().state.info
    );
    assert!(
        !seen.iter().any(|x| x.text.ends_with("1 Element gelöscht")),
        "{}",
        common::join(&seen)
    );
}

/// Steht ein Tooltip mit `text` im Bild?
fn tooltip_da(seen: &[common::Seen], text: &str) -> bool {
    common::find(seen, text).is_some()
}

/// F5: Der Tooltip erscheint nur, solange der Treffer unter dem Zeiger genau dieses Element
/// ist. Im Handtest stand er nach dem Statusknopf (im Verlauf) und nach dem Schließen des
/// Einstellungsdialogs am Zeiger fern vom Element: der Zeiger lag auf einem Fenster über der
/// Fläche, das dann verschwand (kein Zeigerereignis der Fläche), und das Programm hielt das
/// Element von vorher unter dem Zeiger fest. Hier ist das Fenster das Kontextmenü.
#[test]
fn f5_tooltip_only_over_its_element() {
    let mut a = app_mit_rechteck("f5-tooltip");
    let kante = a.punkt([10.0, 0.0]);
    a.bild(vec![Event::PointerMoved(kante)]);
    let seen = a.ruhe(20);
    assert!(tooltip_da(&seen, "20 × 10 mm"), "{}", common::join(&seen));
    // Rechtsklick: das Menü liegt über der Fläche; der Zeiger geht auf einen Eintrag fern vom
    // Element (die Fläche sieht diese Bewegung nicht).
    a.klick_mit(kante, PointerButton::Secondary);
    let seen = a.ruhe(3);
    assert!(menue(a.ws()).is_some(), "Kontextmenü offen");
    assert!(!tooltip_da(&seen, "20 × 10 mm"), "mit Menü kein Tooltip");
    let eintrag = seen
        .iter()
        .rfind(|x| x.text == "Löschen")
        .unwrap_or_else(|| panic!("Löschen: {}", common::join(&seen)))
        .rect;
    let auf_menue = Pos2::new(eintrag.right() + 10.0, eintrag.center().y);
    assert!(auf_menue.distance(kante) > 20.0, "fern vom Element");
    a.bild(vec![Event::PointerMoved(auf_menue)]);
    a.ruhe(3);
    // Esc schließt das Menü; der Zeiger liegt still über leerer Fläche: kein Tooltip.
    for pressed in [true, false] {
        a.bild(vec![Event::Key {
            key: Key::Escape,
            physical_key: Some(Key::Escape),
            pressed,
            repeat: false,
            modifiers: Modifiers::default(),
        }]);
    }
    let seen = a.ruhe(20);
    assert!(menue(a.ws()).is_none(), "Menü zu");
    assert!(
        !tooltip_da(&seen, "20 × 10 mm"),
        "der Zeiger liegt nicht über dem Element: {}",
        common::join(&seen)
    );
    // Zurück über dem Element erscheint er wieder; ein Klick blendet ihn aus.
    a.bild(vec![Event::PointerMoved(kante)]);
    let seen = a.ruhe(20);
    assert!(tooltip_da(&seen, "20 × 10 mm"));
    let b = |pressed| Event::PointerButton {
        pos: kante,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    a.bild(vec![b(true)]);
    let seen = a.bild(vec![b(false)]);
    assert!(!tooltip_da(&seen, "20 × 10 mm"), "nach dem Klick weg");
}

/// Das Menü „Bearbeiten“ zweimal gezeichnet; liefert (Text, gesperrt) seiner Einträge.
fn bearbeiten(ws: &mut Workspace) -> Vec<(String, bool)> {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut found = Vec::new();
    for _ in 0..2 {
        let mut out = ctx.run_ui(raw(Vec::new()), |ui| app::edit_menu(ui, ws));
        found.clear();
        if let Some(u) = out.platform_output.accesskit_update.take() {
            for (_, n) in &u.nodes {
                if let Some(l) = n.label() {
                    found.push((l.to_string(), n.is_disabled()));
                }
            }
        }
        out.drop_without_applying_deltas();
    }
    found
}

/// Der Eintrag `label` im Menü „Bearbeiten“: `Some(gesperrt)`.
fn bearbeiten_eintrag(ws: &mut Workspace, label: &str) -> Option<bool> {
    bearbeiten(ws)
        .into_iter()
        .find(|(l, _)| l == label || l.starts_with(&format!("{label} ")))
        .map(|(_, g)| g)
}

/// Klickt den Eintrag `label` im Menü „Bearbeiten“; liefert die Ausgabe des Klickbilds.
fn bearbeiten_klick(ws: &mut Workspace, label: &str) -> egui::FullOutput {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut at = None;
    for _ in 0..2 {
        let out = ctx.run_ui(raw(Vec::new()), |ui| app::edit_menu(ui, ws));
        at = common::plugin_rig::texts(&out).rect_of(label);
        out.drop_without_applying_deltas();
    }
    let at = at.unwrap_or_else(|| panic!("Eintrag {label}")).center();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    for events in [vec![Event::PointerMoved(at)], vec![b(true)]] {
        ctx.run_ui(raw(events), |ui| app::edit_menu(ui, ws))
            .drop_without_applying_deltas();
    }
    ctx.run_ui(raw(vec![b(false)]), |ui| app::edit_menu(ui, ws))
}

/// F6: Strg+C kommt unter Windows als `Event::Copy` (kein Tastenereignis); auf der Fläche mit
/// Fokus erreicht es `on-copy`, der Text landet in der Zwischenablage.
#[test]
fn f6_copy_event_on_canvas_reaches_plugin() {
    let mut a = app_mit_rechteck("f6-kopieren");
    // Klick auf die Kante wählt das Rechteck und gibt der Fläche den Fokus.
    let kante = a.punkt([10.0, 0.0]);
    a.klick_mit(kante, PointerButton::Primary);
    a.ruhe(3);
    assert_eq!(auswahl(a.ws()).len(), 1, "gewählt");
    assert_eq!(a.kuerzel(Event::Copy), ["rechteck 0 0 20 10\n"]);
    assert_eq!(schritte(a.ws()), 1, "Kopieren ist kein Schritt");
}

/// F6: `Event::Paste` auf der Fläche mit Fokus ist ein Rückgängig-Schritt.
#[test]
fn f6_paste_event_on_canvas_is_one_step() {
    let mut a = app_mit_rechteck("f6-einfuegen");
    let leer = a.punkt([-30.0, -30.0]);
    a.klick_mit(leer, PointerButton::Primary);
    a.ruhe(2);
    a.kuerzel(Event::Paste("rechteck 30 0 34 2\nlinie 0 20 5 25\n".into()));
    a.ruhe(2);
    assert_eq!(gesamt(a.ws()), 3);
    assert_eq!(schritte(a.ws()), 2, "ein Schritt fürs Einfügen");
    rueckgaengig(a.ws_mut());
    assert_eq!(gesamt(a.ws()), 1);
}

/// F6: Bearbeiten → Kopieren, Ausschneiden, Einfügen sind in einer Fläche eines 0.4-Plug-ins
/// aktiv und gehen denselben Weg wie die Tasten; im Modell ohne Skizze bleiben sie gesperrt.
#[test]
fn f6_edit_menu_clipboard_entries_on_canvas() {
    let mut a = app_mit_rechteck("f6-menue");
    // Konstruktion ohne Skizze: gesperrt.
    plugin_canvas::switch_area(a.ws_mut(), WorkArea::Model);
    assert_eq!(bearbeiten_eintrag(a.ws_mut(), "Kopieren"), Some(true));
    wechseln(a.ws_mut(), "flaeche-a");
    a.ruhe(3);
    for label in ["Kopieren", "Ausschneiden", "Einfügen"] {
        assert_eq!(
            bearbeiten_eintrag(a.ws_mut(), label),
            Some(false),
            "{label} aktiv: {:?}",
            bearbeiten(a.ws_mut())
        );
    }
    // Kopieren über das Menü (ohne Fokus der Fläche): die Auswahl kommt in die Zwischenablage.
    rahmen_von_links(a.ws_mut(), [-1.0, -1.0], [21.0, 11.0]);
    assert_eq!(auswahl(a.ws()).len(), 1);
    for v in a
        .ws_mut()
        .active_tab_mut()
        .state
        .canvas_ui
        .views
        .values_mut()
    {
        v.had_focus = false;
    }
    bearbeiten_klick(a.ws_mut(), "Kopieren").drop_without_applying_deltas();
    assert_eq!(zwischenablage(a.ws_mut()), ["rechteck 0 0 20 10\n"]);
    // Einfügen über das Menü holt den Text der Systemzwischenablage (`RequestPaste`); er kommt
    // im nächsten Bild als `Event::Paste` und wird ein Schritt in der Fläche.
    let out = bearbeiten_klick(a.ws_mut(), "Einfügen");
    let gefragt = out
        .viewport_output
        .values()
        .any(|v| v.commands.contains(&egui::ViewportCommand::RequestPaste));
    out.drop_without_applying_deltas();
    assert!(gefragt, "RequestPaste");
    let vorher = schritte(a.ws());
    a.bild(vec![Event::Paste("rechteck 40 0 41 1".into())]);
    a.ruhe(2);
    assert_eq!(gesamt(a.ws()), 2);
    assert_eq!(schritte(a.ws()), vorher + 1);
    // Ausschneiden über das Menü: ein Schritt, das Gewählte ist weg.
    bearbeiten_klick(a.ws_mut(), "Ausschneiden").drop_without_applying_deltas();
    nachrichten(a.ws_mut());
    assert_eq!(schritte(a.ws()), vorher + 2);
}

// -------------------------------------------------------------------------------------------
// Fixrunde 2 zur Handtest-Fixwelle
// -------------------------------------------------------------------------------------------

/// F3 sichtbar: Tut „Rückgängig“ nichts (hier nach Strg+Z), meldet das Beispiel es.
#[test]
fn f3_empty_undo_button_says_nothing_to_restore() {
    let mut ws = mit_rechteck("knopf-leer");
    let id = ebene(&ws, "rahmen")[0];
    loeschen_per_menue(&mut ws, id);
    rueckgaengig(&mut ws);
    nachrichten(&mut ws);
    status_knopf(&mut ws);
    let m = ws
        .plugins
        .status
        .history()
        .next()
        .cloned()
        .expect("Meldung");
    assert!(m.text.ends_with("Nichts zum Zurückholen"), "{m:?}");
    assert!(m.button.is_none());
}

/// Minor 1: Der Zeiger auf der Statuszeile hält nur eine Meldung, die die Zeile gerade zeigt;
/// hinter einer Meldung des Programms läuft sie ab.
#[test]
fn f3_hidden_status_is_not_held() {
    let mut a = app_mit_rechteck("halten-verdeckt");
    loeschen_ueber_kontextmenue(&mut a);
    a.ws_mut().active_tab_mut().state.message = Some("Hinweis des Programms".into());
    let seen = a.ruhe(2);
    let feld = common::find(&seen, "Hinweis des Programms")
        .unwrap_or_else(|| panic!("{}", common::join(&seen)))
        .rect
        .center();
    a.bild(vec![Event::PointerMoved(feld)]);
    for _ in 0..7 {
        a.screen.advance(1.0);
        a.bild(Vec::new());
    }
    a.ws_mut().active_tab_mut().state.message = None;
    let seen = a.ruhe(1);
    assert!(
        !seen.iter().any(|x| x.text.ends_with("1 Element gelöscht")),
        "abgelaufen: {}",
        common::join(&seen)
    );
}

/// Minor 6: „Bearbeiten → Einfügen“ nimmt das `Event::Paste` nicht, während ein Textfeld tippt.
#[test]
fn f6_menu_paste_leaves_paste_to_text_field() {
    let mut a = app_mit_rechteck("menue-einfuegen-tippen");
    let w = aktiv(a.ws());
    let ctx = a.screen.ctx.clone();
    plugin_canvas::request_menu_paste(&ctx, a.ws_mut(), w);
    let feld = egui::Id::unique("fremdes-textfeld-menue");
    ctx.memory_mut(|m| m.request_focus(feld));
    a.bild(Vec::new());
    ctx.memory_mut(|m| m.request_focus(feld));
    let vorher = schritte(a.ws());
    a.bild(vec![Event::Paste("rechteck 40 0 41 1".into())]);
    a.ruhe(2);
    assert_eq!(schritte(a.ws()), vorher, "nichts eingefügt");
    assert_eq!(gesamt(a.ws()), 1);
    assert!(a.ws().menu_paste.is_none(), "die Anfrage verfällt");
}

// ---------------------------------------------------------------- Vertrag 0.5 (Etappe 5, Task 12)

/// Ein Bild wie im Programm (Plug-ins, Jobs, Dokument).
fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    ctx.run_ui(raw(Vec::new()), |ui| plugins::show(ui.ctx(), ws))
        .drop_without_applying_deltas();
}

/// Bilder, bis `fertig` gilt (höchstens 30 s).
fn bilder_bis(
    ws: &mut Workspace,
    ctx: &egui::Context,
    was: &str,
    fertig: impl Fn(&Workspace) -> bool,
) {
    let start = Instant::now();
    while !fertig(ws) {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{was} bleibt aus"
        );
        bild(ws, ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Der Testordner des Arbeitsbereichs (`<root>/cfg/config.json`).
fn wurzel(ws: &Workspace) -> PathBuf {
    ws.config_path
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

/// Der eigene Datenordner von `beispiel-flaeche` (`data` oder `cache`).
fn datenordner(ws: &Workspace, bereich: &str) -> PathBuf {
    wurzel(ws)
        .join("plugins")
        .join("plugin-data")
        .join(FLAECHE)
        .join(bereich)
}

fn dateien(dir: &Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    n.sort();
    n
}

fn kein_job(ws: &Workspace) -> bool {
    ws.plugins.status.shown_progress().is_none() && ws.plugins.waiting_jobs() == 0
}

#[test]
fn raster_job_adds_one_step() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("raster", &ctx);
    wechseln(&mut ws, "flaeche-a");
    befehl(&mut ws, "raster");
    bild(&mut ws, &ctx);
    // Der Job rechnet im Hintergrund: Balken in der Statuszeile, noch kein Schritt.
    assert!(ws.plugins.status.shown_progress().is_some(), "Balken");
    assert_eq!(schritte(&ws), 0);
    bilder_bis(&mut ws, &ctx, "Ergebnis", |ws| schritte(ws) == 1);
    assert_eq!(ebene(&ws, "rahmen").len(), 400);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Raster füllen: 400 Rechtecke")
    );
    bilder_bis(&mut ws, &ctx, "Ende des Balkens", kein_job);
    // Die zuletzt benutzte Gitterweite steht im Datenordner, die Vorschau im Zwischenspeicher.
    assert_eq!(
        std::fs::read_to_string(datenordner(&ws, "data").join("einstellungen.txt")).unwrap(),
        "gitter=1\n"
    );
    let cache = dateien(&datenordner(&ws, "cache"));
    assert_eq!(cache.len(), 1, "{cache:?}");
    assert!(cache[0].starts_with("raster-") && cache[0].ends_with(".bin"));
    // Ein zweites Mal kommt aus dem Zwischenspeicher: wieder genau ein Schritt.
    befehl(&mut ws, "raster");
    bilder_bis(&mut ws, &ctx, "zweites Ergebnis", |ws| schritte(ws) == 2);
    assert_eq!(ebene(&ws, "rahmen").len(), 800);
    rueckgaengig(&mut ws);
    assert_eq!(ebene(&ws, "rahmen").len(), 400);
}

#[test]
fn raster_cancel_leaves_nothing() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("raster-abbruch", &ctx);
    wechseln(&mut ws, "flaeche-a");
    befehl(&mut ws, "raster");
    bild(&mut ws, &ctx);
    let id = ws
        .plugins
        .status
        .shown_progress()
        .and_then(|(bar, _)| bar.cancellable)
        .expect("Balken mit Abbrechen");
    ws.plugins.host.cancel_job(FLAECHE, id);
    bilder_bis(&mut ws, &ctx, "Ende des Jobs", kein_job);
    for _ in 0..10 {
        bild(&mut ws, &ctx);
    }
    assert_eq!(schritte(&ws), 0);
    assert!(abschnitt(&ws).is_none());
    assert_eq!(gesamt(&ws), 0);
    assert!(
        dateien(&datenordner(&ws, "cache")).is_empty(),
        "keine halbe Vorschau"
    );
}

/// Die linke untere Ecke (x) des ersten Elements im Abschnitt (Schema 2: Anzahl, dann je Element
/// Kennung, Bereich, Art, vier f64).
fn erstes_x(ws: &Workspace) -> f64 {
    let b = abschnitt(ws).expect("Abschnitt");
    f64::from_le_bytes(b[14..22].try_into().unwrap())
}

/// Liegt auf der Fläche ein Rechteck mit der linken unteren Ecke bei `x`? Die Fläche zeigt, was
/// das Plug-in zuletzt gezeichnet hat (im offenen langen Schritt: den Zwischenstand).
fn gezeichnet_bei(ws: &Workspace, x: f64) -> bool {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.with_store(tab, aktiv(ws), |s| {
        s.layers().iter().any(|l| {
            l.elements.values().any(|e| match &e.geometry {
                planora_plugin_api::draw::Geometry::Polyline { points, .. } => {
                    points.first().is_some_and(|p| (p[0] - x).abs() < 1e-9)
                }
                _ => false,
            })
        })
    })
}

/// Startet „Rechtecke verschieben“ mit dem gewählten Rechteck aus [`mit_rechteck`].
fn verschieben_starten(name: &str) -> (Workspace, Option<Vec<u8>>) {
    let mut ws = mit_rechteck(name);
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    assert_eq!(auswahl(&ws).len(), 1);
    let vorher = abschnitt(&ws);
    befehl(&mut ws, "verschieben");
    nachrichten(&mut ws);
    assert!(
        ws.plugins.host.has_long_step(FLAECHE),
        "langer Schritt offen"
    );
    (ws, vorher)
}

#[test]
fn move_mode_two_drags_are_one_long_step() {
    let (mut ws, vorher) = verschieben_starten("verschieben-zwei");
    // Erstes Ziehen: ein Zwischenstand, noch kein Schritt, das Dokument unverändert.
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 4);
    nachrichten(&mut ws);
    assert_eq!(schritte(&ws), 1);
    assert_eq!(abschnitt(&ws), vorher, "noch nicht übernommen");
    assert!(ws.plugins.host.has_long_step(FLAECHE));
    // Das Plug-in zeichnet den Zwischenstand (aus `document.get` im offenen Schritt) …
    assert!(gezeichnet_bei(&ws, 10.0));
    // … und das zweite Ziehen setzt dort an.
    rahmen_von_links(&mut ws, [9.0, -1.0], [31.0, 11.0]);
    ziehen(&mut ws, [10.0, 0.0], [20.0, 0.0], 4);
    nachrichten(&mut ws);
    assert_eq!(schritte(&ws), 1);
    assert!(gezeichnet_bei(&ws, 20.0));
    // Eingabe übernimmt beides als genau einen Schritt.
    taste(&mut ws, Key::Enter);
    nachrichten(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FLAECHE));
    assert_eq!(schritte(&ws), 2);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Rechtecke verschieben")
    );
    assert_eq!(erstes_x(&ws), 20.0);
    rueckgaengig(&mut ws);
    assert_eq!(abschnitt(&ws), vorher);
}

#[test]
fn move_mode_escape_leaves_nothing() {
    let (mut ws, vorher) = verschieben_starten("verschieben-esc");
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 4);
    nachrichten(&mut ws);
    assert!(gezeichnet_bei(&ws, 10.0));
    // Esc außerhalb einer Geste verwirft den ganzen Befehl.
    taste(&mut ws, Key::Escape);
    nachrichten(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FLAECHE));
    assert_eq!(schritte(&ws), 1);
    assert_eq!(abschnitt(&ws), vorher);
    assert!(gezeichnet_bei(&ws, 0.0), "zurück an der alten Stelle");
    // „Verschieben abbrechen“ ebenso.
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    befehl(&mut ws, "verschieben");
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 4);
    befehl(&mut ws, "verschieben-abbrechen");
    nachrichten(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FLAECHE));
    assert_eq!(schritte(&ws), 1);
    assert_eq!(abschnitt(&ws), vorher);
}

#[test]
fn move_mode_ctrl_z_cancels_then_drag_is_normal_step() {
    let (mut ws, vorher) = verschieben_starten("verschieben-strg-z");
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 4);
    nachrichten(&mut ws);
    // Strg+Z bricht den offenen Befehl ab und nimmt nichts zurück (wie Fusion).
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    nachrichten(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FLAECHE));
    assert_eq!(schritte(&ws), 1);
    assert_eq!(abschnitt(&ws), vorher);
    assert!(gezeichnet_bei(&ws, 0.0), "Fläche aus dem Abschnitt neu");
    // Das Plug-in hat den Befehl verlassen: freies Ziehen ist wieder ein eigener Schritt.
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 4);
    nachrichten(&mut ws);
    assert_eq!(schritte(&ws), 2);
    assert_eq!(ws.active_tab().undo_label().as_deref(), Some("Verschieben"));
    assert_eq!(erstes_x(&ws), 10.0);
}

#[test]
fn free_drag_is_one_normal_step() {
    let mut ws = mit_rechteck("ziehen-frei");
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 4);
    nachrichten(&mut ws);
    assert_eq!(schritte(&ws), 2);
    assert!(!ws.plugins.host.has_long_step(FLAECHE));
    assert_eq!(erstes_x(&ws), 10.0);
}

/// Startet den Datei-Dialog mit dem Befehl `name` und wählt `path`.
fn datei_befehl(ws: &mut Workspace, ctx: &egui::Context, name: &str, path: &Path) {
    befehl(ws, name);
    bild(ws, ctx);
    assert!(ws.plugins.file_request().is_some(), "kein Datei-Dialog");
    ws.plugins.finish_file(Some(path.to_path_buf()));
    for _ in 0..4 {
        bild(ws, ctx);
    }
}

/// Die Zeilen mit Elementen (ohne Kommentare).
fn elementzeilen(text: &str) -> Vec<String> {
    text.lines()
        .filter(|z| !z.starts_with('#') && !z.trim().is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn import_export_roundtrip_in_chunks() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("import-export", &ctx);
    wechseln(&mut ws, "flaeche-a");
    let ordner = wurzel(&ws).join("daten");
    std::fs::create_dir_all(&ordner).unwrap();
    // Gut 3 MiB: 1000 Rechtecke, jedes mit einer langen Kommentarzeile dahinter; manche Zeilen
    // liegen über einer 1-MiB-Grenze.
    let mut text = String::from("# PlanoraCAD beispiel-flaeche 2026-01-01T00:00:00Z\n");
    let fuell = "x".repeat(3200);
    for i in 0..1000u32 {
        let (x, y) = (f64::from(i % 40) * 6.0, f64::from(i / 40) * 6.0);
        text.push_str(&format!("rechteck {x} {y} {} {}\n", x + 3.5, y + 2.25));
        text.push_str(&format!("# {i} {fuell}\n"));
    }
    assert!(text.len() > 3 << 20);
    let ein = ordner.join("ein.txt");
    std::fs::write(&ein, &text).unwrap();
    datei_befehl(&mut ws, &ctx, "importieren", &ein);
    assert_eq!(ebene(&ws, "rahmen").len(), 1000);
    assert_eq!(schritte(&ws), 1);
    assert_eq!(ws.active_tab().undo_label().as_deref(), Some("Importieren"));
    // Exportieren schreibt stückweise in eine Zwischendatei und ersetzt dann das Ziel.
    let aus = ordner.join("aus.txt");
    std::fs::write(&aus, "alt").unwrap();
    datei_befehl(&mut ws, &ctx, "exportieren", &aus);
    let geschrieben = std::fs::read_to_string(&aus).unwrap();
    assert_eq!(elementzeilen(&geschrieben), elementzeilen(&text));
    assert_eq!(
        dateien(&ordner),
        ["aus.txt", "ein.txt"],
        "keine Zwischendatei"
    );
    assert_eq!(schritte(&ws), 1, "Exportieren ist kein Schritt");
    // Zurück in „Fläche B“: dieselben Elemente.
    wechseln(&mut ws, "flaeche-b");
    datei_befehl(&mut ws, &ctx, "importieren", &aus);
    assert_eq!(ebene(&ws, "rahmen").len(), 1000);
    assert_eq!(schritte(&ws), 2);
}

/// Tage seit 1970-01-01 zu einem Datum (gregorianisch).
fn tage(j: i64, m: i64, t: i64) -> i64 {
    let j = if m <= 2 { j - 1 } else { j };
    let era = j.div_euclid(400);
    let yoe = j - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + t - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[test]
fn export_header_has_utc_time() {
    let ctx = egui::Context::default();
    let mut ws = mit_rechteck("export-kopf");
    let ordner = wurzel(&ws).join("daten");
    std::fs::create_dir_all(&ordner).unwrap();
    let aus = ordner.join("kopf.txt");
    datei_befehl(&mut ws, &ctx, "exportieren", &aus);
    let text = std::fs::read_to_string(&aus).unwrap();
    let mut zeilen = text.lines();
    let kopf = zeilen.next().unwrap();
    let zeit = kopf
        .strip_prefix("# PlanoraCAD beispiel-flaeche ")
        .unwrap_or_else(|| panic!("Kopf: {kopf}"));
    // `JJJJ-MM-TTThh:mm:ssZ`
    let b = zeit.as_bytes();
    assert_eq!(b.len(), 20, "{zeit}");
    let trenner = [
        (4, b'-'),
        (7, b'-'),
        (10, b'T'),
        (13, b':'),
        (16, b':'),
        (19, b'Z'),
    ];
    assert!(trenner.iter().all(|(i, c)| b[*i] == *c), "{zeit}");
    let zahl = |r: std::ops::Range<usize>| zeit[r].parse::<i64>().unwrap();
    let sekunden = tage(zahl(0..4), zahl(5..7), zahl(8..10)) * 86_400
        + zahl(11..13) * 3600
        + zahl(14..16) * 60
        + zahl(17..19);
    let jetzt = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((jetzt - sekunden).abs() < 120, "{zeit} statt {jetzt}");
    assert_eq!(zeilen.collect::<Vec<_>>(), ["rechteck 0 0 20 10"]);
}

/// Ändert sich der Abschnitt, während „Raster füllen“ rechnet, kommt `stale`: das Plug-in startet
/// höchstens dreimal neu und meldet dann „Ergebnis veraltet“, ohne etwas zu schreiben.
#[test]
fn raster_restarts_on_stale_then_gives_up() {
    let ctx = egui::Context::default();
    let mut ws = arbeitsbereich("raster-veraltet", &ctx);
    wechseln(&mut ws, "flaeche-a");
    let w = aktiv(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w)
        .or_default()
        .had_focus = true;
    befehl(&mut ws, "raster");
    let veraltet = |ws: &Workspace| {
        ws.plugins
            .status
            .history()
            .filter(|e| e.text.ends_with("Raster füllen: Ergebnis veraltet"))
            .count()
    };
    // Vor jedem Bild ein neues Element: jeder Job (auch jeder Neustart, der sofort aus dem
    // Zwischenspeicher kommt) findet bei der Zustellung einen geänderten Abschnitt.
    let mut eingefuegt = 0;
    let start = Instant::now();
    while veraltet(&ws) == 0 {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "keine Meldung: {} {:?}",
            ebene(&ws, "rahmen").len(),
            ws.plugins
                .status
                .history()
                .map(|e| e.text.clone())
                .collect::<Vec<_>>()
        );
        plugin_canvas::clipboard(
            &mut ws,
            Clip::Paste(format!("rechteck {eingefuegt} 0 {} 1", eingefuegt + 1)),
        );
        eingefuegt += 1;
        bild(&mut ws, &ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Danach kein weiterer Neustart und nichts vom Raster.
    bilder_bis(&mut ws, &ctx, "Ruhe", kein_job);
    for _ in 0..10 {
        bild(&mut ws, &ctx);
    }
    assert_eq!(veraltet(&ws), 1);
    assert_eq!(ebene(&ws, "rahmen").len(), eingefuegt);
    assert_ne!(
        ws.active_tab().undo_label().as_deref(),
        Some("Raster füllen: 400 Rechtecke")
    );
}

/// E5-044: `on-document(recovered)` (neue Instanz nach einem Ausfall) baut die Fläche aus dem
/// Abschnitt neu auf: Die Elemente bleiben, die Auswahl ist leer, und ein „Rückgängig“ von vor dem
/// Ausfall holt nichts zurück.
#[test]
fn beispiel_flaeche_recovered_clears_selection() {
    let mut ws = mit_rechteck("recovered");
    // Ein zweites Rechteck, das gelöscht wird (für den Knopf „Rückgängig“).
    let w = aktiv(&ws);
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w)
        .or_default()
        .had_focus = true;
    plugin_canvas::clipboard(&mut ws, Clip::Paste("rechteck 40 0 50 10".into()));
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 2);
    let zweites = *ebene(&ws, "rahmen").iter().max().unwrap();
    loeschen_per_menue(&mut ws, zweites);
    assert_eq!(gesamt(&ws), 1);
    rahmen_von_links(&mut ws, [-1.0, -1.0], [21.0, 11.0]);
    assert_eq!(auswahl(&ws).len(), 1, "gewählt");
    let schritte_vorher = schritte(&ws);
    ws.plugins
        .host
        .deliver_document_event(FLAECHE, DocumentEvent::Recovered);
    nachrichten(&mut ws);
    assert_eq!(gesamt(&ws), 1, "neu gezeichnet");
    assert!(auswahl(&ws).is_empty(), "Auswahl leer");
    status_knopf(&mut ws);
    assert_eq!(gesamt(&ws), 1, "nichts zurückgeholt");
    assert_eq!(schritte(&ws), schritte_vorher);
}

/// Handtest dev.10: Mit zwei Gruppen in der Leiste reichte der Trennstrich dazwischen bis zum
/// unteren Rand des Fensters, und die Zeichenfläche bekam keinen Platz.
#[test]
fn detached_canvas_keeps_its_place_below_a_toolbar_with_groups() {
    let mut a = App::neu("leiste");
    wechseln(a.ws_mut(), "flaeche-b");
    a.settle();
    let ctx = a.screen.ctx.clone();
    canvas_window::detach(&ctx, a.ws_mut(), bereich_ref("flaeche-b"));
    a.settle();
    let id = fenster("flaeche-b");
    let size = a
        .screen
        .child_builder(id)
        .and_then(|b| b.inner_size)
        .expect("Fenster offen");
    // Knapp unter der Leiste, in der Mitte und unten: überall liegt die Fläche unter dem Zeiger.
    for y in [140.0, size.y / 2.0, size.y - 60.0] {
        a.ws_mut().active_tab_mut().state.canvas_ui.status = None;
        let at = egui::pos2(size.x / 2.0, y);
        a.screen
            .queue_child(id, vec![egui::Event::PointerMoved(at)]);
        a.frame();
        a.frame();
        assert!(
            a.ws().active_tab().state.canvas_ui.status.is_some(),
            "keine Fläche bei y = {y} (Fenster {size:?})"
        );
    }
}
