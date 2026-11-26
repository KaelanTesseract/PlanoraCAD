//! Plug-ins Etappe 3, Task 12: der Arbeitsbereich eines Plug-ins im Programm. Umschalter, Leiste,
//! Baum je Arbeitsbereich, Rückfall auf „Konstruktion“, Ebenen je Tab.
//!
//! Das Test-Plug-in `test-faelle` bietet den Arbeitsbereich `pruef` („Prüfen“) mit den Knöpfen
//! `fl-werkzeug` („Werkzeug“) und `fl-zeichnen` („Zeichnen“: drei Linien in Ebene `a`) an; sein
//! Baum nennt die Kennungen der gezeichneten Elemente. Konfiguration und Projektordner liegen in
//! Temp (nie in AppData).

mod common;

use eframe::App as _;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::drawing_state::WorkArea;
use planora_app::plugins::{self, Plugins};
use planora_app::shell::ShellMode;
use planora_app::workspace::Workspace;
use planora_app::{fonts, plugin_canvas, plugin_document, shell_panels, theme, workarea_switcher};
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
const SIZE: egui::Vec2 = vec2(1920.0, 1080.0);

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

/// Die ganze App mit laufendem `test-faelle`; mit `screen` auch mit echten Kindfenstern.
struct Rig {
    app: PlanoraApp,
    ctx: egui::Context,
    root: PathBuf,
    screen: Option<common::Screen>,
}

fn rig(name: &str) -> Rig {
    rig_with(name, None, Config::default())
}

/// Wie [`rig`], mit echten Kindfenstern (abgedockte Flächen).
fn rig_fenster(name: &str) -> Rig {
    rig_fenster_mit(name, Config::default())
}

/// Wie [`rig_fenster`] mit der Konfiguration `config` (wie nach einem Neustart).
fn rig_fenster_mit(name: &str, config: Config) -> Rig {
    rig_with(
        name,
        Some(common::Screen::with_viewports(SIZE.x, SIZE.y)),
        config,
    )
}

fn rig_with(name: &str, screen: Option<common::Screen>, config: Config) -> Rig {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugws-{name}"));
    let mut ws = Workspace::new(Some(Library::open(&root.join("projekte")).unwrap()), config);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(orte(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = screen
        .as_ref()
        .map_or_else(egui::Context::default, |s| s.ctx.clone());
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let start = Instant::now();
    loop {
        ctx.run_ui(raw(Vec::new()), |ui| plugins::show(ui.ctx(), &mut ws))
            .drop_without_applying_deltas();
        let up = ws
            .plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .is_some_and(|e| e.state == EntryState::Running);
        if up {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut r = Rig {
        app: PlanoraApp::for_tests(ws),
        ctx,
        root,
        screen,
    };
    r.frame(Vec::new());
    r
}

fn raw(events: Vec<Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    }
}

/// Was ein Bild an Text gezeichnet hat.
struct Shot(Vec<(String, Rect)>);

impl Shot {
    fn rect_of(&self, text: &str) -> Option<Rect> {
        self.0.iter().find(|(t, _)| t == text).map(|(_, r)| *r)
    }
}

fn texts(out: &egui::FullOutput) -> Shot {
    texts_of(&out.shapes)
}

fn texts_of(shapes: &[egui::epaint::ClippedShape]) -> Shot {
    fn walk(shape: &egui::epaint::Shape, s: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Vec(v) => v.iter().for_each(|x| walk(x, s)),
            egui::epaint::Shape::Text(t) => s.push((
                t.galley.text().to_string(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => {}
        }
    }
    let mut v = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut v);
    }
    Shot(v)
}

impl Rig {
    fn ws(&self) -> &Workspace {
        self.app.ws()
    }

    fn ws_mut(&mut self) -> &mut Workspace {
        self.app.ws_mut()
    }

    fn frame(&mut self, events: Vec<Event>) -> Shot {
        let mut f = eframe::Frame::_new_kittest();
        if let Some(s) = &mut self.screen {
            let app = &mut self.app;
            let (_, shapes) = s.frame_ui_shapes(events, &mut |ui| app.ui(ui, &mut f));
            return texts_of(&shapes);
        }
        let out = self.ctx.run_ui(raw(events), |ui| self.app.ui(ui, &mut f));
        let shot = texts(&out);
        out.drop_without_applying_deltas();
        shot
    }

    /// Mehrere Bilder, bis sich die Felder gesetzt haben.
    fn settle(&mut self) -> Shot {
        let mut last = self.frame(Vec::new());
        for _ in 0..4 {
            last = self.frame(Vec::new());
        }
        last
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        let b = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        self.frame(vec![b(true)]);
        self.frame(vec![b(false)]);
        self.frame(Vec::new());
    }

    fn area(&self) -> WorkArea {
        self.ws().active_tab().state.drawing_ui.area
    }

    fn mode(&self) -> ShellMode {
        shell_panels::mode_of(&self.ws().active_tab().state)
    }
}

fn w() -> WsRef {
    intern(FAELLE, "pruef")
}

/// Die Texte der Einträge des Umschalters.
fn eintraege(r: &Rig) -> Vec<String> {
    let list = plugin_canvas::switcher_spaces(r.ws());
    workarea_switcher::items(&r.ws().active_tab().state, &list)
        .into_iter()
        .map(|i| i.label)
        .collect()
}

fn wechseln(r: &mut Rig, to: WorkArea) {
    plugin_canvas::switch_area(r.ws_mut(), to);
    r.settle();
}

/// Die Zahl der Elemente der Ebene `id` im Tab mit der Nummer `index`.
fn ebene_in_tab(r: &Rig, index: usize, id: &str) -> usize {
    let tab = r.ws().tabs[index].id;
    r.ws().plugins.document.canvas.with_store(tab, w(), |s| {
        s.layers()
            .iter()
            .find(|l| l.info.id == id)
            .map_or(0, |l| l.elements.len() + l.anonymous.len())
    })
}

fn ebene(r: &Rig, id: &str) -> usize {
    ebene_in_tab(r, r.ws().active, id)
}

fn baumzeilen(r: &Rig) -> Vec<(String, bool, Option<String>)> {
    r.ws()
        .active_tab()
        .state
        .plugin_nodes
        .iter()
        .map(|n| (n.label.clone(), n.root, n.workspace.clone()))
        .collect()
}

#[test]
fn switcher_lists_plugin_workspaces() {
    let mut r = rig("umschalter");
    let l = eintraege(&r);
    assert_eq!(&l[..2], ["Konstruktion", "Zeichnung"]);
    assert!(l.contains(&"Prüfen".to_string()), "{l:?}");
    // Ohne Zeichnung im Dokument ist „Zeichnung“ gesperrt und sagt warum.
    let list = plugin_canvas::switcher_spaces(r.ws());
    let items = workarea_switcher::items(&r.ws().active_tab().state, &list);
    assert_eq!(items[0].target, Some(WorkArea::Model));
    assert!(items[0].current);
    assert_eq!(items[1].target, None);
    assert!(items[1].why.is_some());
    assert_eq!(items[2].target, Some(WorkArea::Plugin(w())));
    // Gezeichnet steht der aktuelle Bereich im oberen Feld.
    let shot = r.settle();
    assert!(shot.rect_of("Konstruktion").is_some());
}

#[test]
fn activating_sends_events_and_mode() {
    let mut r = rig("aktiv");
    assert_eq!(r.mode(), ShellMode::Model);
    let art = |r: &Rig| -> Vec<&'static str> {
        use planora_plugin_host::runtime::CanvasEvent as E;
        r.ws()
            .active_tab()
            .state
            .canvas_ui
            .outbox
            .iter()
            .map(|(_, e, _)| match e {
                E::WorkspaceActivated => "workspace-activated",
                E::WorkspaceDeactivated => "workspace-deactivated",
                E::ToolEnded(_) => "tool-ended",
                _ => "anderes",
            })
            .collect()
    };
    // Der Bereich wird (wie vom Umschalter) gesetzt; das Plug-in erfährt es im selben Durchgang.
    r.ws_mut().active_tab_mut().state.drawing_ui.area = WorkArea::Plugin(w());
    plugin_canvas::sync_areas(r.ws_mut());
    assert_eq!(art(&r), ["workspace-activated"]);
    plugin_canvas::deliver(r.ws_mut());
    assert_eq!(r.mode(), ShellMode::Canvas);
    // Zurück: `workspace-deactivated`, und nur einmal.
    r.ws_mut().active_tab_mut().state.drawing_ui.area = WorkArea::Model;
    plugin_canvas::sync_areas(r.ws_mut());
    assert_eq!(art(&r), ["workspace-deactivated"]);
    plugin_canvas::sync_areas(r.ws_mut());
    assert_eq!(art(&r), ["workspace-deactivated"]);
    plugin_canvas::deliver(r.ws_mut());
    assert_eq!(r.mode(), ShellMode::Model);
}

#[test]
fn switching_ends_a_running_tool() {
    let mut r = rig("werkzeug");
    wechseln(&mut r, WorkArea::Plugin(w()));
    assert_eq!(r.mode(), ShellMode::Canvas);
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    let tab = r.ws().active_tab().id;
    assert!(
        r.ws()
            .plugins
            .document
            .canvas
            .with_store(tab, w(), |s| s.tool)
    );
    r.ws_mut().plugins.take_messages();
    plugin_canvas::switch_area(r.ws_mut(), WorkArea::Model);
    assert!(
        !r.ws()
            .plugins
            .document
            .canvas
            .with_store(tab, w(), |s| s.tool)
    );
    assert_eq!(r.ws().active_tab().state.canvas_ui.announced, None);
    let mut cfg = r.ws().config.clone();
    r.ws_mut().plugins.update(&mut cfg);
    let msgs: Vec<String> = r
        .ws_mut()
        .plugins
        .take_messages()
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    assert!(
        msgs.iter().any(|m| m.contains("werkzeug-ende switched")),
        "{msgs:?}"
    );
}

#[test]
fn toolbar_runs_command() {
    let mut r = rig("leiste");
    wechseln(&mut r, WorkArea::Plugin(w()));
    let shot = r.settle();
    let tool = shell_panels::last_layout(&r.ctx)
        .and_then(|l| l.tool)
        .expect("Werkzeugfeld");
    let name = shot.rect_of("Zeichnen").expect("Knopf „Zeichnen“");
    assert!(tool.contains_rect(name), "{tool:?} {name:?}");
    assert!(shot.rect_of("Werkzeug").is_some());
    assert_eq!(ebene(&r, "a"), 0);
    r.click(name.center());
    assert_eq!(ebene(&r, "a"), 3);
}

#[test]
fn tree_is_per_workspace() {
    let mut r = rig("baum");
    // Das Plug-in kennt seine Elemente erst nach dem Zeichnen.
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-zeichnen");
    r.settle();
    assert!(
        baumzeilen(&r).iter().all(|(_, _, w)| w.is_none()),
        "im Modell nur die Bäume der Plug-ins"
    );
    wechseln(&mut r, WorkArea::Plugin(w()));
    let rows = baumzeilen(&r);
    assert!(!rows.is_empty(), "kein Baum des Arbeitsbereichs");
    // Nur die Knoten des Arbeitsbereichs, keine Wurzelzeile des Plug-ins.
    assert!(
        rows.iter()
            .all(|(_, root, w)| !root && w.as_deref() == Some("pruef")),
        "{rows:?}"
    );
    assert!(rows.iter().any(|(l, ..)| l.starts_with('e')), "{rows:?}");
    // Zurück: wieder die Bäume der Plug-ins.
    wechseln(&mut r, WorkArea::Model);
    assert!(baumzeilen(&r).iter().all(|(_, _, w)| w.is_none()));
}

#[test]
fn missing_plugin_falls_back() {
    let mut r = rig("fehlt");
    wechseln(&mut r, WorkArea::Plugin(w()));
    assert_eq!(r.area(), WorkArea::Plugin(w()));
    r.ws_mut().plugins.host.set_enabled(FAELLE, false);
    r.frame(Vec::new());
    r.frame(Vec::new());
    assert_eq!(r.area(), WorkArea::Model);
    assert_eq!(r.mode(), ShellMode::Model);
    assert!(
        !eintraege(&r).contains(&"Prüfen".to_string()),
        "{:?}",
        eintraege(&r)
    );
    let msg = r
        .ws()
        .active_tab()
        .state
        .message
        .clone()
        .unwrap_or_default();
    assert!(msg.contains("pruef"), "{msg}");
}

#[test]
fn layers_are_per_tab_and_redrawn() {
    let mut r = rig("tabs");
    wechseln(&mut r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-zeichnen");
    assert_eq!(ebene_in_tab(&r, 0, "a"), 3);
    // Tab 2 ist leer; Tab 1 behält seinen Stand.
    r.ws_mut().new_tab();
    r.settle();
    assert_eq!(ebene_in_tab(&r, 1, "a"), 0);
    assert_eq!(ebene_in_tab(&r, 0, "a"), 3);
    // Zurück in Tab 1: sein Stand ist sofort da, ohne dass das Plug-in neu zeichnen müsste.
    r.ws_mut().activate(0);
    r.frame(Vec::new());
    assert_eq!(ebene_in_tab(&r, 0, "a"), 3);
    assert_eq!(r.area(), WorkArea::Plugin(w()));
}

/// Alle Dateien unter `dir` mit ihrem Inhalt.
fn dateien(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(dateien(&p));
        } else {
            let b = std::fs::read(&p).unwrap();
            out.push((p, b));
        }
    }
    out.sort();
    out
}

#[test]
fn file_stays_byte_identical() {
    let mut r = rig("datei");
    let lib = r.ws().library.as_ref().unwrap();
    let p = lib.create_project("P").unwrap();
    let doc = r.ws_mut().save_as(&p, "Teil", "").unwrap();
    let dir = r.ws().library.as_ref().unwrap().document_dir(&doc).unwrap();
    let vorher = dateien(&dir);
    // Die Fläche benutzen: zeichnen (ohne `commit`), Bereich wechseln, ansehen.
    wechseln(&mut r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-zeichnen");
    r.settle();
    wechseln(&mut r, WorkArea::Model);
    assert!(!r.ws().active_tab().is_dirty());
    assert_eq!(r.ws().active_tab().history().undo_len(), 0);
    assert!(
        r.ws()
            .active_tab()
            .state
            .document
            .plugin_section(FAELLE)
            .is_none()
    );
    // Speichern schreibt eine weitere Version (die Liste `dokument.json` wächst); alle übrigen
    // Dateien der ersten bleiben bytegleich, und das Dokument bekommt keine Daten des Plug-ins
    // (kein Abschnitt).
    r.ws_mut().save_active("zweite", None).unwrap();
    let nachher = dateien(&dir);
    for (pfad, bytes) in vorher.iter().filter(|(p, _)| !p.ends_with("dokument.json")) {
        let neu = nachher.iter().find(|(p, _)| p == pfad);
        assert_eq!(neu.map(|(_, b)| b), Some(bytes), "{pfad:?}");
    }
    let snap = r.ws().active_tab().state.snapshot();
    assert!(snap.plugin_sections.is_empty());
    let _ = &r.root;
}

/// Die Fläche (freies Rechteck) im letzten Bild.
fn flaeche(r: &Rig) -> Rect {
    shell_panels::last_layout(&r.ctx).expect("Layout").free
}

#[test]
fn view_fits_first_data_and_selects_by_click() {
    let mut r = rig("ansicht");
    wechseln(&mut r, WorkArea::Plugin(w()));
    // Ohne Daten bleibt das Einpassen offen; die Vorgabe gilt.
    assert!(view_state(&r).xform.fit_pending);
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-zeichnen");
    r.settle();
    let x = view_state(&r).xform.clone();
    assert!(!x.fit_pending);
    assert!(x.px_per_mm > 10.0, "eingepasst: {}", x.px_per_mm);
    // Ein Klick auf die Mitte der ersten Linie (5, 0) wählt sie.
    let at = x.to_screen(flaeche(&r), [5.0, 0.0]);
    let tab = r.ws().active_tab().id;
    assert!(
        r.ws()
            .plugins
            .document
            .canvas
            .with_store(tab, w(), |s| s.selection.is_empty())
    );
    r.click(at);
    let sel = r
        .ws()
        .plugins
        .document
        .canvas
        .with_store(tab, w(), |s| s.selection.len());
    assert_eq!(sel, 1);
}

#[test]
fn pointer_over_the_canvas_shows_coordinates_in_the_status() {
    let mut r = rig("status");
    wechseln(&mut r, WorkArea::Plugin(w()));
    let c = flaeche(&r).center();
    r.frame(vec![Event::PointerMoved(c)]);
    r.frame(vec![Event::PointerMoved(c + vec2(1.0, 1.0))]);
    let t = r.ws().active_tab().state.canvas_ui.status.clone();
    assert!(t.is_some_and(|t| t.starts_with("X ")), "Koordinaten fehlen");
    // Über dem Baum (außerhalb der Fläche) verschwindet der Text.
    r.frame(vec![Event::PointerMoved(Pos2::new(5.0, 500.0))]);
    assert!(r.ws().active_tab().state.canvas_ui.status.is_none());
}

fn view_state(r: &Rig) -> &planora_app::canvas::tool::CanvasViewState {
    r.ws()
        .active_tab()
        .state
        .canvas_ui
        .views
        .get(&w())
        .expect("Ansicht")
}

fn esc() -> Event {
    Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

fn werkzeug(r: &Rig) -> bool {
    let tab = r.ws().active_tab().id;
    r.ws()
        .plugins
        .document
        .canvas
        .with_store(tab, w(), |s| s.tool)
}

fn mit_werkzeug(r: &mut Rig) {
    wechseln(r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    r.settle();
    assert!(werkzeug(r));
}

#[test]
fn escape_with_canvas_focus_ends_the_tool() {
    let mut r = rig("esc-fokus");
    mit_werkzeug(&mut r);
    // Ein Klick in die Fläche gibt ihr den Tastaturfokus (das Werkzeug läuft weiter).
    r.click(flaeche(&r).center());
    assert!(werkzeug(&r));
    r.frame(vec![esc()]);
    r.frame(Vec::new());
    assert!(!werkzeug(&r), "Esc mit Fokus beendet das Werkzeug");
}

#[test]
fn escape_without_canvas_focus_does_not_reach_the_tool() {
    let mut r = rig("esc-ohne");
    mit_werkzeug(&mut r);
    // Kein Fokus auf der Fläche (nichts angeklickt), Zeiger über dem Baum.
    r.frame(vec![Event::PointerMoved(Pos2::new(5.0, 500.0))]);
    r.frame(vec![esc()]);
    r.frame(Vec::new());
    assert!(
        werkzeug(&r),
        "Esc ohne Fokus darf das Werkzeug nicht beenden"
    );
}

#[test]
fn escape_while_another_widget_has_focus_does_not_reach_the_tool() {
    let mut r = rig("esc-fremd");
    mit_werkzeug(&mut r);
    r.click(flaeche(&r).center());
    // Ein anderes Bedienelement (Zeile im Baum, Feld im Dialog) nimmt den Fokus.
    let other = egui::Id::unique("fremdes-feld");
    r.ctx.memory_mut(|m| m.request_focus(other));
    r.frame(Vec::new());
    r.ctx.memory_mut(|m| m.request_focus(other));
    r.frame(vec![esc()]);
    r.frame(Vec::new());
    assert!(
        werkzeug(&r),
        "Esc mit fremdem Fokus darf das Werkzeug nicht beenden"
    );
}

#[test]
fn switcher_item_gets_the_package_icon() {
    let _r = rig("symbol");
    let dir = common::temp_root("planora-plugws-icon");
    std::fs::create_dir_all(&dir).unwrap();
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, 2, 2);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&[255; 16])
            .unwrap();
    }
    std::fs::create_dir_all(dir.join("icons")).unwrap();
    std::fs::write(dir.join("icons").join("pruef.png"), &bytes).unwrap();
    // Auflösung: Schlüssel mit und ohne Endung; fremde Pfade nicht.
    let icons = dir.join("icons");
    let sym = |key: &str| planora_app::plugin_icons::IconRef {
        dir: icons.clone(),
        key: key.into(),
    };
    assert!(planora_app::plugin_icons::resolve(&sym("pruef.png"), false, 1.0).is_some());
    assert!(planora_app::plugin_icons::resolve(&sym("../x"), false, 1.0).is_none());
    let space = workarea_switcher::Space {
        ws: w(),
        label: "Prüfen".into(),
        icon: planora_app::plugin_icons::Icon::new(&sym("pruef")),
    };
    let r = rig("symbol2");
    let items = workarea_switcher::items(&r.ws().active_tab().state, &[space]);
    let item = items.last().unwrap();
    let icon = item.icon.as_ref().expect("Symbol im Eintrag");
    assert!(planora_app::plugin_icons::texture(&egui::Context::default(), icon, false).is_some());
    assert!(items[0].icon.is_none() && items[1].icon.is_none());
}

// -------------------------------------------------------------------------------------------
// Task 13: die Fläche im eigenen Fenster
// -------------------------------------------------------------------------------------------

use planora_app::canvas::window as canvas_window;
use planora_app::detach::{self, Place};

/// Das Fenster der Fläche von `pruef`.
fn fenster() -> egui::ViewportId {
    detach::viewport_id(Place::Canvas(w().0))
}

fn abdocken(r: &mut Rig) {
    let ctx = r.ctx.clone();
    canvas_window::detach(&ctx, r.ws_mut(), w());
    r.settle();
}

fn abgedockt(r: &Rig) -> bool {
    canvas_window::is_detached(&r.ws().active_tab().state, w())
}

fn bildschirm(r: &mut Rig) -> &mut common::Screen {
    r.screen.as_mut().expect("rig_fenster")
}

/// Schließt das Fenster wie das Betriebssystem (Schließen-Symbol, Alt+F4).
fn fenster_x(r: &mut Rig) {
    bildschirm(r).child_info(fenster(), |i| i.events.push(egui::ViewportEvent::Close));
    r.settle();
}

/// Die Mitte des Fensters (Punkte des Fensters; dort liegt die Fläche).
fn fenstermitte(r: &mut Rig) -> Pos2 {
    let size = bildschirm(r)
        .child_builder(fenster())
        .and_then(|b| b.inner_size)
        .expect("Fenster offen");
    (size / 2.0).to_pos2()
}

/// Ein Linksklick im Fenster, jedes Bild mit der App.
fn klick_im_fenster(r: &mut Rig, at: Pos2) {
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    for e in [Event::PointerMoved(at), b(true), b(false)] {
        bildschirm(r).queue_child(fenster(), vec![e]);
        r.frame(Vec::new());
    }
    r.frame(Vec::new());
}

fn taste_im_fenster(r: &mut Rig, key: egui::Key) {
    let e = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::default(),
    };
    bildschirm(r).queue_child(fenster(), vec![e(true), e(false)]);
    r.frame(Vec::new());
}

fn meldungen(r: &mut Rig) -> Vec<String> {
    let mut cfg = r.ws().config.clone();
    r.ws_mut().plugins.update(&mut cfg);
    r.ws_mut()
        .plugins
        .take_messages()
        .into_iter()
        .map(|(_, t)| t)
        .collect()
}

fn werkzeug_in(r: &Rig, tab: u64) -> bool {
    r.ws()
        .plugins
        .document
        .canvas
        .with_store(tab, w(), |s| s.tool)
}

#[test]
fn detach_and_dock_with_x() {
    let mut r = rig_fenster("abdocken");
    wechseln(&mut r, WorkArea::Plugin(w()));
    abdocken(&mut r);
    assert!(abgedockt(&r));
    // Das Hauptfenster zeigt den anderen Bereich (test-faelle hat nur einen Arbeitsbereich).
    assert_eq!(r.area(), WorkArea::Model);
    assert!(
        bildschirm(&mut r).child_runs(fenster()) > 0,
        "Fenster gezeichnet"
    );
    let title = bildschirm(&mut r)
        .child_builder(fenster())
        .and_then(|b| b.title)
        .unwrap_or_default();
    assert!(title.contains("Prüfen"), "{title}");
    fenster_x(&mut r);
    assert!(!abgedockt(&r));
    let runs = bildschirm(&mut r).child_runs(fenster());
    r.settle();
    assert_eq!(bildschirm(&mut r).child_runs(fenster()), runs, "zu");
}

#[test]
fn detached_window_runs_while_main_shows_other() {
    let mut r = rig_fenster("nebenher");
    wechseln(&mut r, WorkArea::Plugin(w()));
    abdocken(&mut r);
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    assert_eq!(ebene(&r, "vorschau"), 0);
    let at = fenstermitte(&mut r);
    klick_im_fenster(&mut r, at);
    // `pointer-down` an das Werkzeug: der erste Punkt zeigt die Vorschau, im Tab der Fläche.
    assert_eq!(ebene(&r, "vorschau"), 1);
    assert_eq!(r.area(), WorkArea::Model);
}

#[test]
fn detaching_keeps_the_workspace_active_and_its_tool_running() {
    let mut r = rig_fenster("aktiv-bleibt");
    wechseln(&mut r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    meldungen(&mut r);
    abdocken(&mut r);
    let tab = r.ws().active_tab().id;
    assert!(werkzeug_in(&r, tab), "das Werkzeug läuft im Fenster weiter");
    // Weder Ende noch Abmeldung: der Arbeitsbereich bleibt zu sehen.
    let ui = &r.ws().active_tab().state.canvas_ui;
    assert_eq!(ui.announced, None);
    assert!(ui.announced_detached.contains(&w()));
    assert!(
        !meldungen(&mut r)
            .iter()
            .any(|m| m.contains("werkzeug-ende"))
    );
    // Andocken beendet das Werkzeug (die Fläche ist nicht mehr zu sehen).
    let ctx = r.ctx.clone();
    canvas_window::dock(&ctx, r.ws_mut(), w());
    assert!(!abgedockt(&r));
    assert!(!werkzeug_in(&r, tab));
    let msgs = meldungen(&mut r);
    assert!(
        msgs.iter().any(|m| m.contains("werkzeug-ende switched")),
        "{msgs:?}"
    );
}

#[test]
fn position_is_remembered() {
    let mut r = rig_fenster("lage");
    wechseln(&mut r, WorkArea::Plugin(w()));
    let p = Place::Canvas(w().0);
    assert_eq!(r.ws().detach.get(p), None);
    abdocken(&mut r);
    assert!(r.ws().detach.get(p).is_some(), "beim Abdocken gemerkt");
    // Das Fenster wurde verschoben: der Eintrag hält Lage und Größe, solange es abgedockt ist.
    let moved = planora_project::config::DetachedWindow {
        x: 300.0,
        y: 200.0,
        width: 640.0,
        height: 480.0,
    };
    r.ws_mut().detach.set(p, moved);
    r.settle();
    assert!(abgedockt(&r));
    assert_eq!(r.ws().detach.get(p), Some(moved));
    // Gemerkt unter dem Schlüssel des Arbeitsbereichs.
    let windows = r.ws().detach.windows().unwrap();
    assert!(
        windows.contains_key("canvas:planora.test-faelle/pruef"),
        "{windows:?}"
    );
    // Andocken entfernt den Eintrag (wie bei den Feldern).
    fenster_x(&mut r);
    assert!(!abgedockt(&r));
    assert_eq!(r.ws().detach.get(p), None, "nach dem Andocken");
}

fn fenster_lage() -> planora_project::config::DetachedWindow {
    planora_project::config::DetachedWindow {
        x: 200.0,
        y: 100.0,
        width: 800.0,
        height: 600.0,
    }
}

#[test]
fn detached_canvas_reopens_after_restart() {
    let fehlt = intern("planora.fehlt", "nirgends");
    let mut config = Config::default();
    config
        .detached
        .insert("canvas:planora.test-faelle/pruef".into(), fenster_lage());
    // Ein Arbeitsbereich ohne laufendes Plug-in: bleibt zu, sein Eintrag bleibt.
    config
        .detached
        .insert("canvas:planora.fehlt/nirgends".into(), fenster_lage());
    let mut r = rig_fenster_mit("neustart", config);
    r.settle();
    assert!(abgedockt(&r), "öffnet wieder abgedockt");
    assert!(
        bildschirm(&mut r).child_runs(fenster()) > 0,
        "Fenster gezeichnet"
    );
    assert_eq!(r.area(), WorkArea::Model);
    assert!(!canvas_window::is_detached(
        &r.ws().active_tab().state,
        fehlt
    ));
    let id = detach::viewport_id(Place::Canvas(fehlt.0));
    assert_eq!(bildschirm(&mut r).child_runs(id), 0, "ohne Plug-in zu");
    assert_eq!(
        r.ws().detach.get(Place::Canvas(fehlt.0)),
        Some(fenster_lage()),
        "Eintrag bleibt"
    );
}

#[test]
fn off_screen_position_is_replaced_on_detach() {
    let mut r = rig_fenster("ausserhalb");
    wechseln(&mut r, WorkArea::Plugin(w()));
    let p = Place::Canvas(w().0);
    // Gemerkt auf einem Bildschirm, den es nicht mehr gibt: angedockt („Monitor fehlt“).
    let off = planora_project::config::DetachedWindow {
        x: -100_000.0,
        ..fenster_lage()
    };
    r.ws_mut().detach.set(p, off);
    r.settle();
    assert!(!abgedockt(&r));
    assert_eq!(r.area(), WorkArea::Plugin(w()));
    // Abdocken nimmt dann die Stelle der freien Fläche des Hauptfensters.
    abdocken(&mut r);
    assert!(abgedockt(&r));
    let now = r.ws().detach.get(p).expect("gemerkt");
    assert!(now.x > -1000.0, "{now:?}");
    assert!(bildschirm(&mut r).child_runs(fenster()) > 0);
}

#[test]
fn keys_in_the_window_reach_its_canvas() {
    let mut r = rig_fenster("tasten");
    wechseln(&mut r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-zeichnen");
    abdocken(&mut r);
    let pending = |r: &Rig| {
        r.ws()
            .active_tab()
            .state
            .canvas_ui
            .views
            .get(&w())
            .is_some_and(|v| v.xform.fit_pending)
    };
    assert!(!pending(&r), "erste Daten schon eingepasst");
    // F6 (Einpassen, Bereich „Fläche“) im Fenster wirkt auf seine Fläche, obwohl das
    // Hauptfenster „Konstruktion“ zeigt.
    taste_im_fenster(&mut r, egui::Key::F6);
    assert!(pending(&r));
    assert_eq!(r.area(), WorkArea::Model);
}

/// Schlusswelle: Ist im Hauptfenster eine Skizze offen, gehören die Tasten des Fensters trotzdem
/// der Fläche (Bereich „Fläche“): R startet nicht das Rechteck der Skizze, Entf löscht nichts in
/// ihr, Esc bricht ihr Werkzeug nicht ab, F6 passt die Fläche ein. Die Befehle des Arbeitsbereichs
/// ruhen wie die Leiste des Fensters, solange die Skizze offen ist; danach wirkt R wieder.
#[test]
fn keys_in_the_window_do_not_reach_the_sketch_of_the_main_window() {
    use planora_app::keymap::{Binding, KeyChord};
    use planora_app::sketch_state::{Item, Tool};
    use planora_feature::{SketchPlane, StandardPlane};
    let mut r = rig_fenster("tasten-skizze");
    wechseln(&mut r, WorkArea::Plugin(w()));
    abdocken(&mut r);
    plugins::sync_keys(r.ws_mut());
    let id = format!("{FAELLE}.fl-zeichnen");
    let taste = |key| {
        Binding::Key(KeyChord {
            key,
            ctrl: false,
            shift: false,
            alt: false,
        })
    };
    r.ws_mut()
        .keymap
        .set_plugin(&id, 0, taste(egui::Key::R))
        .expect("R ist im Arbeitsbereich frei");
    // Skizze im Hauptfenster mit einer gewählten Linie und dem Werkzeug Linie.
    let state = &mut r.ws_mut().active_tab_mut().state;
    let sketch = state
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    state.open_sketch(sketch).unwrap();
    let curve = {
        let (_, sk) = state.session_sketch_mut().unwrap();
        let a = sk.add_point(-10.0, 0.0).unwrap();
        let b = sk.add_point(10.0, 0.0).unwrap();
        sk.add_line(a, b).unwrap()
    };
    r.settle();
    let session = |r: &Rig| {
        let s = r.ws().active_tab().state.sketch_session.as_ref().unwrap();
        (s.tool, s.selection.clone())
    };
    {
        let state = &mut r.ws_mut().active_tab_mut().state;
        let (se, sk) = state.session_sketch_mut().unwrap();
        se.set_tool(sk, Tool::Line);
        se.selection = vec![Item::Curve(curve)];
    }
    r.settle();
    let before = session(&r);
    assert_eq!(before.0, Tool::Line);
    for key in [egui::Key::R, egui::Key::Delete, egui::Key::Escape] {
        taste_im_fenster(&mut r, key);
        r.settle();
        assert_eq!(session(&r), before, "{key:?} traf die Skizze");
        let state = &mut r.ws_mut().active_tab_mut().state;
        let (_, sk) = state.session_sketch_mut().unwrap();
        assert!(sk.curve(curve).is_some(), "{key:?} löschte in der Skizze");
    }
    // Der Befehl des Arbeitsbereichs ruht bei offener Skizze (wie die Leiste des Fensters).
    assert_eq!(ebene(&r, "a"), 0);
    // F6 (Bereich „Fläche“) wirkt auf die Fläche des Fensters, auch bei offener Skizze.
    let pending = |r: &Rig| {
        r.ws()
            .active_tab()
            .state
            .canvas_ui
            .views
            .get(&w())
            .is_some_and(|v| v.xform.fit_pending)
    };
    if let Some(v) = r
        .ws_mut()
        .active_tab_mut()
        .state
        .canvas_ui
        .views
        .get_mut(&w())
    {
        v.xform.fit_pending = false;
    }
    taste_im_fenster(&mut r, egui::Key::F6);
    assert!(pending(&r));
    assert!(r.ws().active_tab().state.sketch_session.is_some());
    assert_eq!(r.ws().active_tab().state.canvas_ui.key_window, None);
    // Skizze zu: R im Fenster führt den Befehl des Arbeitsbereichs aus.
    r.ws_mut().active_tab_mut().state.close_sketch();
    r.settle();
    taste_im_fenster(&mut r, egui::Key::R);
    r.settle();
    assert_eq!(ebene(&r, "a"), 3);
}

#[test]
fn a_command_key_in_the_window_ends_its_tool() {
    let mut r = rig_fenster("tastenende");
    wechseln(&mut r, WorkArea::Plugin(w()));
    abdocken(&mut r);
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    meldungen(&mut r);
    // „Messen“ (I) ist ein Befehl des Programms: er beendet das Werkzeug des Fensters.
    taste_im_fenster(&mut r, egui::Key::I);
    let tab = r.ws().active_tab().id;
    assert!(!werkzeug_in(&r, tab));
    let msgs = meldungen(&mut r);
    assert!(
        msgs.iter().any(|m| m.contains("werkzeug-ende switched")),
        "{msgs:?}"
    );
}

#[test]
fn switch_tools_ends_the_tool_of_the_given_tab() {
    let mut r = rig("tabwerkzeug");
    wechseln(&mut r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    let a = r.ws().active_tab().id;
    // Ein zweiter Tab wird aktiv, ohne dass das Werkzeug in A schon endete.
    r.ws_mut().new_tab();
    meldungen(&mut r);
    plugin_canvas::switch_tools(r.ws_mut(), a);
    assert!(!werkzeug_in(&r, a));
    let msgs = meldungen(&mut r);
    assert!(
        msgs.iter().any(|m| m.contains("werkzeug-ende switched")),
        "{msgs:?}"
    );
}

#[test]
fn events_of_another_tab_write_to_its_document() {
    use planora_plugin_host::canvas::CanvasMode;
    use planora_plugin_host::runtime::{
        CanvasEvent, Modifiers as Mods, MouseButton, Pointer, SnapKind,
    };
    let mut r = rig("tabdokument");
    wechseln(&mut r, WorkArea::Plugin(w()));
    plugin_document::run_command(r.ws_mut(), FAELLE, "fl-werkzeug");
    let a = r.ws().active_tab().id;
    let b_index = r.ws_mut().new_tab();
    let zeiger = |x: f64| Pointer {
        pos: (x, x),
        raw: (x, x),
        snap: SnapKind::None,
        button: MouseButton::Left,
        mods: Mods::empty(),
    };
    // Zwei Klicks des Werkzeugs in Tab A (erster Punkt, dann `commit` der Linie), zugestellt,
    // während B der aktive Tab ist.
    let i = r.ws().tab_index(a).unwrap();
    r.ws_mut().tabs[i].state.canvas_ui.outbox.extend([
        (
            w(),
            CanvasEvent::PointerDown(zeiger(1.0)),
            CanvasMode::Write,
        ),
        (
            w(),
            CanvasEvent::PointerDown(zeiger(5.0)),
            CanvasMode::Write,
        ),
    ]);
    plugin_canvas::deliver(r.ws_mut());
    let has = |r: &Rig, index: usize| {
        r.ws().tabs[index]
            .state
            .document
            .plugin_sections()
            .contains_key(FAELLE)
    };
    assert!(has(&r, i), "die Linie steht im Dokument von Tab A");
    assert!(!has(&r, b_index), "nicht im aktiven Tab B");
    assert_eq!(r.ws().active, b_index);
}

#[test]
fn undock_button_in_the_toolbar_detaches() {
    let mut r = rig_fenster("leistenknopf");
    wechseln(&mut r, WorkArea::Plugin(w()));
    let shot = r.settle();
    let tool = shell_panels::last_layout(&r.ctx)
        .and_then(|l| l.tool)
        .expect("Werkzeugfeld");
    // Das Symbol „Abdocken“ (arrow-square-out) im Werkzeugfeld, nicht das des Baums.
    let undock = shot
        .0
        .iter()
        .find(|(t, rect)| t == "\u{e5de}" && tool.contains_rect(*rect))
        .map(|(_, rect)| *rect)
        .expect("Symbol „Abdocken“ in der Leiste");
    r.click(undock.center());
    assert!(abgedockt(&r));
    assert_eq!(r.area(), WorkArea::Model);
}
