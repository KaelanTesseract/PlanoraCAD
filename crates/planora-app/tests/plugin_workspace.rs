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

/// Die ganze App mit laufendem `test-faelle`.
struct Rig {
    app: PlanoraApp,
    ctx: egui::Context,
    root: PathBuf,
}

fn rig(name: &str) -> Rig {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugws-{name}"));
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(orte(&root.join("plugins")), &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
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
    for c in &out.shapes {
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
    let found = planora_app::plugin_tree::package_image(&dir, "icons/pruef.png").unwrap();
    assert!(planora_app::plugin_tree::package_image(&dir, "icons/../x").is_none());
    let space = workarea_switcher::Space {
        ws: w(),
        label: "Prüfen".into(),
        icon: Some(found),
    };
    let r = rig("symbol2");
    let items = workarea_switcher::items(&r.ws().active_tab().state, &[space]);
    let item = items.last().unwrap();
    let path = item.icon.as_ref().expect("Symbol im Eintrag");
    assert!(planora_app::plugin_tree::icon_texture(&egui::Context::default(), path).is_some());
    assert!(items[0].icon.is_none() && items[1].icon.is_none());
}
