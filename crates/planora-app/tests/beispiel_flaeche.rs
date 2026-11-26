//! Plug-ins Etappe 3, Task 15: das Beispiel-Plug-in `beispiel-flaeche` (Vertrag 0.3) im Programm.
//! Zwei Arbeitsbereiche „Fläche A“ und „Fläche B“ mit Symbol aus dem Paket; Zeichnen, Wählen,
//! Verschieben und Löschen sind je ein Schritt; beide Flächen gleichzeitig zu sehen (eine im
//! Hauptfenster, eine abgedockt); `beispiel-hallo` (Vertrag 0.2) läuft daneben weiter.
//!
//! Beide Pakete kommen aus `planora-plugin-host/tests/data`; Konfiguration und Projektordner
//! liegen in Temp (nie in AppData).

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::canvas::tool;
use planora_app::canvas::window as canvas_window;
use planora_app::canvas::xform::CanvasXform;
use planora_app::commands;
use planora_app::detach::{self, Place};
use planora_app::drawing_state::WorkArea;
use planora_app::keymap::dispatch;
use planora_app::keymap::{Action, Binding, KeyChord};
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, plugin_canvas, plugin_document, theme, workarea_switcher};
use planora_feature::SectionData;
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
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
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-bflaeche-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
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
    ws.active_tab_mut().state.canvas_ui.active = Some(w);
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
    assert_eq!(bereich(a.ws()), "flaeche-a");
}
