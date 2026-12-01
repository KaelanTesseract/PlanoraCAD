//! Plug-ins Etappe 3, Task 9: Ereignisse der Zeichenfläche ans Plug-in und Werkzeuge im
//! laufenden Programm. Esc, Rechtsklick und ein anderer Befehl beenden ein Werkzeug mit
//! `tool-ended`, Rückgängig und Tab-Wechsel nur lesend mit `cancelled`; ein Werkzeug mit zwei
//! Klicks ist ein Schritt; ein Absturz mitten im Werkzeug hinterlässt nichts; ohne Werkzeug wählt
//! das Programm und Esc leert die Auswahl.
//!
//! Das Test-Plug-in `test-faelle` (Arbeitsbereich `pruef`) meldet, was es von der Fläche bekommt,
//! als Nachricht; Konfiguration und Projektverzeichnis liegen in Temp (nie in AppData).

mod common;

use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::canvas::tool;
use planora_app::canvas::xform::CanvasXform;
use planora_app::commands;
use planora_app::drawing_state::WorkArea;
use planora_app::keymap::dispatch;
use planora_app::keymap::{Action, Binding, KeyChord};
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, plugin_canvas, plugin_document, theme};
use planora_feature::SectionData;
use planora_plugin_host::EntryState;
use planora_plugin_host::canvas::CanvasMode;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::ToolEnd;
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

/// Arbeitsbereich mit laufendem `test-faelle`; die Fläche `pruef` zeigt 10 Punkte je mm.
fn arbeitsbereich(name: &str) -> Workspace {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugcanvas-{name}"));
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
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), &mut ws))
            .drop_without_applying_deltas();
        let state = ws.plugins.host.entries().iter().find(|e| e.id == FAELLE);
        if state.is_some_and(|e| e.state == EntryState::Running) {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    nachrichten(&mut ws);
    ws
}

fn w() -> WsRef {
    intern(FAELLE, "pruef")
}

/// Die Fläche `pruef` ist der Arbeitsbereich des aktiven Tabs (gemeldet, damit kein
/// `workspace-activated` zwischen die Meldungen der Tests kommt).
fn zeige_flaeche(ws: &mut Workspace) {
    let state = &mut ws.active_tab_mut().state;
    state.drawing_ui.area = WorkArea::Plugin(w());
    state.canvas_ui.announced = Some(w());
}

/// 200 × 200 Punkte, Mitte im Ursprung.
fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))
}

fn bei(x: f64, y: f64) -> Pos2 {
    Pos2::new((100.0 + 10.0 * x) as f32, (100.0 - 10.0 * y) as f32)
}

/// Ein Bild mit diesen Eingaben auf der Fläche, danach die Zustellung.
fn eingabe(ws: &mut Workspace, events: &[Event]) {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    ui.views.entry(w()).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    tool::frame_input(ui, &shared, tab, w(), rect(), events);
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

fn klick(ws: &mut Workspace, x: f64, y: f64) {
    let at = bei(x, y);
    eingabe(
        ws,
        &[
            Event::PointerMoved(at),
            knopf(at, PointerButton::Primary, true),
            knopf(at, PointerButton::Primary, false),
        ],
    );
}

fn bewege(ws: &mut Workspace, x: f64, y: f64) {
    eingabe(ws, &[Event::PointerMoved(bei(x, y))]);
}

fn esc(ws: &mut Workspace) {
    let e = Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    };
    eingabe(ws, &[e]);
}

fn befehl(ws: &mut Workspace, id: &str) {
    plugin_document::run_command(ws, FAELLE, id);
}

fn rueckgaengig(ws: &mut Workspace) {
    ws.active_tab_mut().undo().unwrap();
    plugin_document::sync(ws);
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

/// Grund und Modus des letzten `tool-ended`, wie das Plug-in es gesehen hat.
fn letztes_ende(ws: &mut Workspace) -> Option<(ToolEnd, CanvasMode)> {
    let all = nachrichten(ws);
    let m = all.iter().rev().find(|m| m.contains("werkzeug-ende"))?;
    let grund = [
        ("escape", ToolEnd::Escape),
        ("context", ToolEnd::Context),
        ("switched", ToolEnd::Switched),
        ("cancelled", ToolEnd::Cancelled),
    ]
    .into_iter()
    .find(|(n, _)| m.contains(&format!("werkzeug-ende {n}")))?
    .1;
    let modus = if m.contains("schreiben: ok") {
        CanvasMode::Write
    } else if m.contains("nur lesen") {
        CanvasMode::ReadOnly
    } else {
        panic!("Modus unklar: {m}");
    };
    Some((grund, modus))
}

/// Läuft in irgendeinem Tab ein Werkzeug von `pruef`?
fn werkzeug_laeuft(ws: &Workspace) -> bool {
    let shared = ws.plugins.document.canvas.clone();
    ws.tabs
        .iter()
        .any(|t| shared.with_store(t.id, w(), |s| s.tool))
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Der Abschnitt von `test-faelle` im aktiven Tab.
fn abschnitt(ws: &Workspace) -> Option<Vec<u8>> {
    let s = ws.active_tab().state.document.plugin_section(FAELLE)?;
    match &s.data {
        SectionData::Loaded { bytes, .. } => Some(bytes.to_vec()),
        SectionData::Damaged { .. } => panic!("beschädigt"),
    }
}

fn dokument_stand(ws: &Workspace) -> (Option<Vec<u8>>, usize, bool) {
    (abschnitt(ws), schritte(ws), ws.active_tab().is_dirty())
}

/// Die Zahl der Elemente der Ebene `id` von `pruef` im aktiven Tab.
fn ebene(ws: &Workspace, id: &str) -> usize {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.with_store(tab, w(), |s| {
        s.layers()
            .iter()
            .find(|l| l.info.id == id)
            .map_or(0, |l| l.elements.len() + l.anonymous.len())
    })
}

fn auswahl(ws: &Workspace) -> Vec<u64> {
    let tab = ws.active_tab().id;
    ws.plugins
        .document
        .canvas
        .with_store(tab, w(), |s| s.selection.iter().copied().collect())
}

/// Ein laufendes Werkzeug `fl-werkzeug`.
fn mit_werkzeug(ws: &mut Workspace) {
    befehl(ws, "fl-werkzeug");
    assert!(werkzeug_laeuft(ws));
}

enum Aktion {
    Esc,
    Rechtsklick,
    Befehl(&'static str),
    Rueckgaengig,
    TabWechsel,
}

fn ausfuehren(ws: &mut Workspace, a: Aktion) {
    match a {
        Aktion::Esc => esc(ws),
        Aktion::Rechtsklick => {
            let at = bei(2.0, 2.0);
            eingabe(
                ws,
                &[
                    knopf(at, PointerButton::Secondary, true),
                    knopf(at, PointerButton::Secondary, false),
                ],
            );
        }
        Aktion::Befehl(id) => befehl(ws, id),
        Aktion::Rueckgaengig => rueckgaengig(ws),
        Aktion::TabWechsel => {
            ws.new_tab();
            plugin_document::sync(ws);
        }
    }
}

#[test]
fn tool_end_reasons() {
    use CanvasMode::{ReadOnly, Write};
    let mut ws = arbeitsbereich("ende");
    for (aktion, grund, modus) in [
        (Aktion::Esc, ToolEnd::Escape, Write),
        (Aktion::Rechtsklick, ToolEnd::Context, Write),
        (Aktion::Befehl("fl-zeichnen"), ToolEnd::Switched, Write),
        (Aktion::Rueckgaengig, ToolEnd::Cancelled, ReadOnly),
        (Aktion::TabWechsel, ToolEnd::Cancelled, ReadOnly),
    ] {
        if matches!(aktion, Aktion::Rueckgaengig) {
            // Etwas zum Rückgängigmachen.
            befehl(&mut ws, "transaktion");
        }
        mit_werkzeug(&mut ws);
        // Der erste Punkt: Vorschau, noch kein Schritt.
        klick(&mut ws, 1.0, 1.0);
        assert_eq!(ebene(&ws, "vorschau"), 1);
        nachrichten(&mut ws);
        let vorher = schritte(&ws);
        ausfuehren(&mut ws, aktion);
        assert_eq!(letztes_ende(&mut ws), Some((grund, modus)));
        assert!(!werkzeug_laeuft(&ws));
        if grund != ToolEnd::Cancelled {
            // Das Ende hinterlässt nichts und räumt die Vorschau.
            assert_eq!(schritte(&ws), vorher);
            assert_eq!(ebene(&ws, "vorschau"), 0);
        }
    }
}

#[test]
fn tool_commits_one_step() {
    let mut ws = arbeitsbereich("schritt");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    klick(&mut ws, 5.0, 5.0);
    assert_eq!(schritte(&ws), 1);
    assert_eq!(abschnitt(&ws).as_deref(), Some(&b"linie"[..]));
    // Das Plug-in hat das Werkzeug selbst beendet.
    assert!(!werkzeug_laeuft(&ws));
    rueckgaengig(&mut ws);
    assert!(abschnitt(&ws).is_none());
}

#[test]
fn tool_error_leaves_nothing() {
    let mut ws = arbeitsbereich("fehler");
    // Ein Befehl beendet ein Werkzeug: darum vor dem Werkzeug.
    befehl(&mut ws, "fl-fehler-an");
    mit_werkzeug(&mut ws);
    let vorher = dokument_stand(&ws);
    // Das Plug-in öffnet eine Transaktion und stürzt ab.
    klick(&mut ws, 1.0, 1.0);
    assert_eq!(dokument_stand(&ws), vorher);
    assert_eq!(schritte(&ws), 0);
    assert!(!werkzeug_laeuft(&ws));
    // Ein Ausfall: kein `tool-ended` an das gestoppte Plug-in.
    assert!(letztes_ende(&mut ws).is_none());
    let state = ws.plugins.host.entries().iter().find(|e| e.id == FAELLE);
    assert!(state.is_some_and(|e| e.state != EntryState::Running));
}

#[test]
fn tool_plugin_error_cancels_read_only() {
    let mut ws = arbeitsbereich("plugfehler");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    // Ein gesperrter Tab: `begin` scheitert, das Plug-in meldet einen Fehler.
    ws.active_tab_mut().read_only = true;
    let vorher = dokument_stand(&ws);
    klick(&mut ws, 5.0, 5.0);
    assert_eq!(dokument_stand(&ws), vorher);
    assert!(!werkzeug_laeuft(&ws));
    let seen = nachrichten(&mut ws);
    // Die Meldung des Fehlers schreibt der Host, genau einmal.
    let fehler = seen.iter().filter(|m| !m.contains("flaeche")).count();
    assert_eq!(fehler, 1, "{seen:?}");
    // Das Plug-in läuft weiter und bekommt das Ende nur lesend.
    let ende = seen.iter().find(|m| m.contains("werkzeug-ende"));
    assert!(
        ende.is_some_and(|m| m.contains("werkzeug-ende cancelled") && m.contains("nur lesen")),
        "{seen:?}"
    );
    assert_eq!(ebene(&ws, "vorschau"), 0);
}

#[test]
fn preview_follows_pointer() {
    let mut ws = arbeitsbereich("vorschau");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    bewege(&mut ws, 4.0, 2.0);
    assert_eq!(ebene(&ws, "vorschau"), 1);
    let tab = ws.active_tab().id;
    let ende = ws.plugins.document.canvas.with_store(tab, w(), |s| {
        let l = s.layers().iter().find(|l| l.info.id == "vorschau").unwrap();
        l.elements.values().next().map(|e| e.geometry.clone())
    });
    assert!(
        matches!(ende, Some(planora_plugin_api::draw::Geometry::Line { a, b }) if a == [1.0, 1.0] && b == [4.0, 2.0]),
        "{ende:?}"
    );
}

#[test]
fn escape_without_tool_clears_selection() {
    let mut ws = arbeitsbereich("esc");
    befehl(&mut ws, "fl-zeichnen");
    nachrichten(&mut ws);
    // Klick auf die untere Kante des Dreiecks: das Programm wählt, das Plug-in hört davon.
    klick(&mut ws, 5.0, 0.0);
    let sel = auswahl(&ws);
    assert_eq!(sel.len(), 1);
    let seen = nachrichten(&mut ws);
    assert!(
        seen.iter()
            .any(|m| m.contains(&format!("flaeche auswahl {sel:?}"))),
        "{seen:?}"
    );
    // Ohne Werkzeug gehen Zeiger nicht ans Plug-in (kein Echo).
    assert_eq!(ebene(&ws, "echo"), 0);
    esc(&mut ws);
    assert!(auswahl(&ws).is_empty());
    let seen = nachrichten(&mut ws);
    assert!(
        seen.iter().any(|m| m.contains("flaeche auswahl []")),
        "{seen:?}"
    );
    assert!(
        seen.iter().any(|m| m.contains("flaeche escape")),
        "{seen:?}"
    );
}

#[test]
fn hover_highlights_without_plugin_call() {
    let mut ws = arbeitsbereich("hover");
    befehl(&mut ws, "fl-zeichnen");
    nachrichten(&mut ws);
    // Das erste Bild meldet die Ansicht.
    bewege(&mut ws, 20.0, 20.0);
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    tool::frame_input(
        ui,
        &shared,
        tab,
        w(),
        rect(),
        &[Event::PointerMoved(bei(5.0, 0.0))],
    );
    // Kein `pointer-move` ans Plug-in: es hat weder Werkzeug noch `want-hover`.
    assert!(ui.outbox.is_empty(), "{:?}", ui.outbox);
    // Das Aufleuchten rechnet die Ansicht je Bild aus dem Zeigerort (`tool::hover_at`).
    let mut hover = |p: Option<Pos2>| {
        let view = ui.views.get_mut(&w()).unwrap();
        shared.with_store(tab, w(), |s| tool::hover_at(view, s, rect(), p));
        view.hover
    };
    assert!(hover(Some(bei(5.0, 0.0))).is_some());
    assert_eq!(hover(Some(bei(50.0, 50.0))), None);
    // Ohne Zeiger frei auf der Fläche leuchtet nichts.
    assert_eq!(hover(None), None);
}

#[test]
fn context_without_tool_goes_to_plugin() {
    let mut ws = arbeitsbereich("kontext");
    ausfuehren(&mut ws, Aktion::Rechtsklick);
    let seen = nachrichten(&mut ws);
    assert!(
        seen.iter().any(|m| m.contains("flaeche context")),
        "{seen:?}"
    );
}

#[test]
fn close_tab_with_tool_cancels_read_only() {
    let mut ws = arbeitsbereich("schliessen");
    ws.new_tab();
    plugin_document::sync(&mut ws);
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    let i = ws.tab_index(ws.active_tab().id).unwrap();
    ws.close_tab(i);
    plugin_document::sync(&mut ws);
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Cancelled, CanvasMode::ReadOnly))
    );
    assert!(!werkzeug_laeuft(&ws));
    // Das Werkzeug ist im Plug-in zu Ende: ein neues beginnt wieder beim ersten Punkt.
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    assert_eq!(schritte(&ws), 0);
    assert_eq!(ebene(&ws, "vorschau"), 1);
}

/// Eine Taste auf der Fläche wie im Programm: erst Aktionen und Befehle der Tastenbelegung (sie
/// verbrauchen ihr Ereignis), was übrig bleibt, geht an die Fläche.
fn taste(ws: &mut Workspace, key: Key) {
    zeige_flaeche(ws);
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
    // Wie `PlanoraApp::run_pressed`: die Aktionen in der Reihenfolge der Tabelle.
    let pressed = dispatch::pressed_in(&mut events, true, &ws.keymap, area, |_| true);
    for &a in Action::ALL.iter().filter(|a| pressed.contains(a)) {
        let _ = commands::run_key_pressed(ws, a);
    }
    let ids = dispatch::pressed_plugin_in(&mut events, true, &ws.keymap, scope.as_deref());
    plugins::run_keys(ws, &ids);
    eingabe(ws, &events);
}

/// Belegt den Befehl `fl-zeichnen` mit einer Taste (im Arbeitsbereich `pruef`).
fn belege_zeichnen(ws: &mut Workspace, key: Key) {
    plugins::sync_keys(ws);
    let id = format!("{FAELLE}.fl-zeichnen");
    let b = Binding::Key(KeyChord {
        key,
        ctrl: false,
        shift: false,
        alt: false,
    });
    ws.keymap.set_plugin(&id, 0, b).expect("Taste frei");
}

#[test]
fn bound_key_ends_tool() {
    let mut ws = arbeitsbereich("taste-belegt");
    belege_zeichnen(&mut ws, Key::W);
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    taste(&mut ws, Key::W);
    let nachr = nachrichten(&mut ws);
    // Der Befehl lief, das Werkzeug endete mit `switched` (schreibend), `key` kam nicht an.
    assert_eq!(ebene(&ws, "a"), 3);
    assert!(!werkzeug_laeuft(&ws));
    let ende = nachr.iter().find(|m| m.contains("werkzeug-ende"));
    assert!(
        ende.is_some_and(|m| m.contains("switched") && m.contains("schreiben: ok")),
        "{nachr:?}"
    );
    assert!(!nachr.iter().any(|m| m.contains("key:")), "{nachr:?}");
}

#[test]
fn builtin_key_ends_tool_but_canvas_key_does_not() {
    let mut ws = arbeitsbereich("taste-aktion");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    // F6 (Einpassen) gehört der Fläche: das Werkzeug läuft weiter, die Ansicht passt neu ein.
    ws.active_tab_mut()
        .state
        .canvas_ui
        .views
        .entry(w())
        .or_default()
        .xform
        .fit_pending = false;
    zeige_flaeche(&mut ws);
    let mut f6 = vec![Event::Key {
        key: Key::F6,
        physical_key: Some(Key::F6),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }];
    let area = dispatch::current_area(&ws.active_tab().state);
    let pressed = dispatch::pressed_in(&mut f6, true, &ws.keymap, area, |_| true);
    assert_eq!(pressed, [Action::CanvasFit]);
    let _ = commands::run_key_pressed(&mut ws, Action::CanvasFit);
    assert!(werkzeug_laeuft(&ws));
    assert!(
        ws.active_tab().state.canvas_ui.views[&w()]
            .xform
            .fit_pending
    );
    assert_eq!(letztes_ende(&mut ws), None);
    // Strg+S (Speichern) ist ein Befehl des Programms: das Werkzeug endet mit `switched`.
    let mut events = vec![Event::Key {
        key: Key::S,
        physical_key: Some(Key::S),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }];
    let area = dispatch::current_area(&ws.active_tab().state);
    let pressed = dispatch::pressed_in(&mut events, true, &ws.keymap, area, |_| true);
    assert!(pressed.contains(&Action::Save));
    let _ = commands::run_key_pressed(&mut ws, Action::Save);
    assert!(!werkzeug_laeuft(&ws));
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Switched, CanvasMode::Write))
    );
}

#[test]
fn unbound_key_goes_to_plugin() {
    let mut ws = arbeitsbereich("taste-frei");
    belege_zeichnen(&mut ws, Key::W);
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    taste(&mut ws, Key::Q);
    let nachr = nachrichten(&mut ws);
    assert!(
        nachr.iter().any(|m| m.contains("flaeche key:Q")),
        "{nachr:?}"
    );
    // Das Werkzeug läuft weiter, der Befehl lief nicht.
    assert!(werkzeug_laeuft(&ws));
    assert_eq!(ebene(&ws, "a"), 0);
}

#[test]
fn scoped_key_ignored_outside_workspace() {
    // Ohne Fläche im Tab (kein Arbeitsbereich aktiv) löst die Taste den Befehl nicht aus.
    let mut ws = arbeitsbereich("taste-aussen");
    belege_zeichnen(&mut ws, Key::W);
    let mut events = vec![Event::Key {
        key: Key::W,
        physical_key: Some(Key::W),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }];
    let scope = dispatch::current_scope(&ws.active_tab().state);
    assert_eq!(scope, None);
    assert!(dispatch::pressed_plugin_in(&mut events, true, &ws.keymap, None).is_empty());
}

// ---------------------------------------------------------------- Task 11: Ziehen und Fangen

/// Ein Arbeitsbereich mit der verschiebbaren Linie `id` (`fl-element`: Linie 1 von (0, 0) nach
/// (0, 5)).
fn mit_element(id: u64) -> Workspace {
    let mut ws = arbeitsbereich("ziehen");
    befehl(&mut ws, "fl-element");
    assert!(lage_von(&ws, id).is_some(), "Element {id} fehlt");
    nachrichten(&mut ws);
    ws
}

/// Wählt das Element `id` (Linie 1) mit einem Klick auf seine Mitte.
fn waehlen(ws: &mut Workspace, id: u64) {
    klick(ws, 0.0, 2.5);
    assert_eq!(auswahl(ws), vec![id]);
}

/// Ein Bild wie [`eingabe`]; liefert, was dabei ans Plug-in ging.
fn eingabe_gesehen(ws: &mut Workspace, events: &[Event]) -> Vec<String> {
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    ui.views.entry(w()).or_default().xform = CanvasXform {
        px_per_mm: 10.0,
        center_mm: [0.0, 0.0],
        fit_pending: false,
    };
    tool::frame_input(ui, &shared, tab, w(), rect(), events);
    let seen = ui.outbox.iter().map(|(_, e, _)| art(e)).collect();
    plugin_canvas::deliver(ws);
    seen
}

/// Die Art eines Ereignisses wie im Vertrag.
fn art(e: &planora_plugin_host::runtime::CanvasEvent) -> String {
    use planora_plugin_host::runtime::CanvasEvent as E;
    match e {
        E::PointerDown(_) => "pointer-down",
        E::PointerUp(_) => "pointer-up",
        E::PointerMove(_) => "pointer-move",
        E::DragFinished(_) => "drag-finished",
        E::SelectionChanged(_) => "selection-changed",
        E::Escape => "escape",
        E::Context(_) => "context",
        E::ViewChanged(_) => "view-changed",
        E::ToolEnded(_) => "tool-ended",
        E::Key(_) => "key",
        E::WorkspaceActivated => "workspace-activated",
        E::WorkspaceDeactivated => "workspace-deactivated",
    }
    .to_string()
}

/// Zieht mit gedrückter linker Taste von `von` nach `nach` in `schritte` Bildern (ein Bild
/// drücken, `schritte` Bilder bewegen, ein Bild loslassen); liefert, was ans Plug-in ging.
fn ziehen(ws: &mut Workspace, von: [f64; 2], nach: [f64; 2], schritte: usize) -> Vec<String> {
    let a = bei(von[0], von[1]);
    let mut seen = eingabe_gesehen(
        ws,
        &[
            Event::PointerMoved(a),
            knopf(a, PointerButton::Primary, true),
        ],
    );
    for i in 1..=schritte {
        let t = i as f64 / schritte as f64;
        let p = bei(
            von[0] + (nach[0] - von[0]) * t,
            von[1] + (nach[1] - von[1]) * t,
        );
        seen.extend(eingabe_gesehen(ws, &[Event::PointerMoved(p)]));
    }
    let b = bei(nach[0], nach[1]);
    seen.extend(eingabe_gesehen(
        ws,
        &[knopf(b, PointerButton::Primary, false)],
    ));
    seen
}

fn gesehene(seen: &[String], art: &str) -> usize {
    seen.iter().filter(|s| *s == art).count()
}

/// Anfang der Linie `id` im Speicher.
fn lage_von(ws: &Workspace, id: u64) -> Option<[f64; 2]> {
    let tab = ws.active_tab().id;
    ws.plugins.document.canvas.with_store(tab, w(), |s| {
        s.element(id).and_then(|(_, e)| match e.geometry {
            planora_plugin_api::draw::Geometry::Line { a, .. } => Some(a),
            _ => None,
        })
    })
}

fn lage(ws: &Workspace, id: u64) -> [f64; 2] {
    lage_von(ws, id).expect("Element fehlt")
}

fn ansicht(ws: &Workspace) -> &tool::CanvasViewState {
    &ws.active_tab().state.canvas_ui.views[&w()]
}

fn kein_ziehen(ws: &Workspace) -> bool {
    let v = ansicht(ws);
    v.drag.is_none() && v.drag_mesh.is_none() && !v.drag_sent && v.drag_press.is_none()
}

fn esc_taste() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }
}

/// Drückt bei `von` und zieht nach `nach`, ohne loszulassen.
fn ziehen_ohne_loslassen(ws: &mut Workspace, von: [f64; 2], nach: [f64; 2]) -> Vec<String> {
    let a = bei(von[0], von[1]);
    let mut seen = eingabe_gesehen(
        ws,
        &[
            Event::PointerMoved(a),
            knopf(a, PointerButton::Primary, true),
        ],
    );
    seen.extend(eingabe_gesehen(
        ws,
        &[Event::PointerMoved(bei(nach[0], nach[1]))],
    ));
    seen
}

#[test]
fn drag_finished_once_and_one_step() {
    let mut ws = mit_element(1);
    waehlen(&mut ws, 1);
    let seen = ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 5);
    assert_eq!(gesehene(&seen, "drag-finished"), 1, "{seen:?}");
    assert_eq!(gesehene(&seen, "pointer-move"), 0, "{seen:?}");
    // Während des Ziehens nichts außer dem Ende (die Auswahl bleibt, kein Rahmen).
    assert_eq!(seen, vec!["drag-finished"], "{seen:?}");
    assert_eq!(schritte(&ws), 1);
    assert_eq!(lage(&ws, 1)[0], 10.0);
    let msgs = nachrichten(&mut ws);
    assert!(
        msgs.iter().any(|m| m.contains("flaeche gezogen [1] 10 0")),
        "{msgs:?}"
    );
    assert!(kein_ziehen(&ws));
    assert_eq!(auswahl(&ws), vec![1]);
}

#[test]
fn drag_offset_stays_until_delivery() {
    let mut ws = mit_element(1);
    waehlen(&mut ws, 1);
    ziehen_ohne_loslassen(&mut ws, [0.0, 0.0], [4.0, 0.0]);
    let shared = ws.plugins.document.canvas.clone();
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    tool::frame_input(
        ui,
        &shared,
        tab,
        w(),
        rect(),
        &[knopf(bei(4.0, 0.0), PointerButton::Primary, false)],
    );
    // Losgelassen, noch nicht zugestellt: der Versatz steht und wird gezeichnet.
    let v = &ui.views[&w()];
    assert!(v.drag_sent);
    assert_eq!(v.drag.as_ref().map(|d| d.offset), Some([4.0, 0.0]));
    plugin_canvas::deliver(&mut ws);
    assert!(kein_ziehen(&ws));
    assert_eq!(lage(&ws, 1)[0], 4.0);
}

#[test]
fn drag_failure_snaps_back() {
    let mut ws = mit_element(1);
    befehl(&mut ws, "fl-fehler-an");
    waehlen(&mut ws, 1);
    let seen = ziehen(&mut ws, [0.0, 0.0], [10.0, 0.0], 5);
    assert_eq!(gesehene(&seen, "drag-finished"), 1, "{seen:?}");
    assert_eq!(lage(&ws, 1)[0], 0.0);
    assert_eq!(schritte(&ws), 0);
    assert!(abschnitt(&ws).is_none());
    assert!(kein_ziehen(&ws));
}

#[test]
fn plugin_drag_layer_moves_along() {
    let mut ws = mit_element(1);
    befehl(&mut ws, "fl-zieh-ebene");
    waehlen(&mut ws, 1);
    ziehen_ohne_loslassen(&mut ws, [0.0, 2.0], [3.0, 2.0]);
    let v = ansicht(&ws);
    let m = v.drag_mesh.as_ref().expect("kein Zieh-Netz");
    assert_eq!(m.ids, vec![1, 7]);
    assert!(!m.moved.is_empty() && !m.dim.is_empty());
    // Gemeldet werden nur die gewählten; die Zieh-Ebene wandert im Bild mit.
    assert_eq!(v.drag.as_ref().map(|d| d.ids.clone()), Some(vec![1]));
    eingabe(
        &mut ws,
        &[knopf(bei(3.0, 2.0), PointerButton::Primary, false)],
    );
    assert_eq!(lage(&ws, 1)[0], 3.0);
    assert_eq!(lage(&ws, 7), [3.0, 0.0]);
    assert_eq!(schritte(&ws), 1);
}

#[test]
fn escape_cancels_drag_silently() {
    let mut ws = mit_element(1);
    waehlen(&mut ws, 1);
    let mut seen = ziehen_ohne_loslassen(&mut ws, [0.0, 0.0], [5.0, 0.0]);
    assert!(ansicht(&ws).drag.is_some());
    seen.extend(eingabe_gesehen(&mut ws, &[esc_taste()]));
    seen.extend(eingabe_gesehen(
        &mut ws,
        &[
            Event::PointerMoved(bei(8.0, 0.0)),
            knopf(bei(8.0, 0.0), PointerButton::Primary, false),
        ],
    ));
    assert_eq!(gesehene(&seen, "drag-finished"), 0, "{seen:?}");
    // Esc bricht nur das Ziehen ab: kein `escape`, die Auswahl bleibt.
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(auswahl(&ws), vec![1]);
    assert_eq!(lage(&ws, 1), [0.0, 0.0]);
    assert_eq!(schritte(&ws), 0);
    assert!(kein_ziehen(&ws));
}

#[test]
fn command_cancels_drag_silently() {
    let mut ws = mit_element(1);
    waehlen(&mut ws, 1);
    ziehen_ohne_loslassen(&mut ws, [0.0, 0.0], [5.0, 0.0]);
    assert!(ansicht(&ws).drag.is_some());
    befehl(&mut ws, "fl-langsam-an");
    assert!(kein_ziehen(&ws));
    let seen = eingabe_gesehen(
        &mut ws,
        &[knopf(bei(5.0, 0.0), PointerButton::Primary, false)],
    );
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(lage(&ws, 1), [0.0, 0.0]);
}

#[test]
fn press_on_unselected_boxes_instead_of_dragging() {
    let mut ws = mit_element(1);
    // Nicht gewählt: ein Zug ist ein Rahmen, kein Ziehen.
    let seen = ziehen(&mut ws, [-1.0, -1.0], [2.0, 6.0], 3);
    assert_eq!(gesehene(&seen, "drag-finished"), 0, "{seen:?}");
    assert_eq!(auswahl(&ws), vec![1]);
    assert_eq!(lage(&ws, 1), [0.0, 0.0]);
}

#[test]
fn tool_pointer_is_snapped_to_grid() {
    let mut ws = arbeitsbereich("fang");
    mit_werkzeug(&mut ws);
    // Gitter 1 mm (Vorgabe): 1,3/0,8 fängt auf 1/1.
    klick(&mut ws, 1.3, 0.8);
    bewege(&mut ws, 4.0, 2.0);
    let tab = ws.active_tab().id;
    let ende = ws.plugins.document.canvas.with_store(tab, w(), |s| {
        let l = s.layers().iter().find(|l| l.info.id == "vorschau").unwrap();
        l.elements.values().next().map(|e| e.geometry.clone())
    });
    assert!(
        matches!(ende, Some(planora_plugin_api::draw::Geometry::Line { a, .. }) if a == [1.0, 1.0]),
        "{ende:?}"
    );
}

// -------------------------------------------------------------------------------------------
// Restpunkte Task 11
// -------------------------------------------------------------------------------------------

/// E3-033: Das Ende der Werkzeuge verwirft nur die Ereignisse des Werkzeugs; wartende
/// `selection-changed` und `view-changed` gehen weiter ans Plug-in.
#[test]
fn end_tools_keeps_view_and_selection_events() {
    use planora_plugin_host::runtime::{CanvasEvent as E, ViewInfo};
    let mut ws = arbeitsbereich("ende-bleibt");
    mit_werkzeug(&mut ws);
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    let ansicht = ViewInfo {
        min: (0.0, 0.0),
        max: (1.0, 1.0),
        px_per_mm: 10.0,
    };
    ui.outbox.push((w(), E::Escape, CanvasMode::Write));
    ui.outbox
        .push((w(), E::SelectionChanged(vec![7]), CanvasMode::Write));
    ui.outbox
        .push((w(), E::ViewChanged(ansicht), CanvasMode::Write));
    ui.outbox.push((w(), E::Escape, CanvasMode::Write));
    plugin_canvas::end_tools(&mut ws, tab, ToolEnd::Switched);
    let wartend: Vec<String> = ws
        .active_tab()
        .state
        .canvas_ui
        .outbox
        .iter()
        .map(|(_, e, _)| art(e))
        .collect();
    assert_eq!(
        wartend,
        ["selection-changed", "view-changed", "tool-ended"],
        "Auswahl und Ansicht bleiben, die Ereignisse des Werkzeugs entfallen"
    );
}

/// E3-040: Strg+Z bricht ein Werkzeug des Plug-ins immer ab (`cancelled`, nur lesend), auch wenn
/// es nichts rückgängig zu machen gibt.
#[test]
fn undo_with_empty_history_ends_plugin_tool() {
    let mut ws = arbeitsbereich("rueck-leer");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    assert_eq!(schritte(&ws), 0, "nichts rückgängig zu machen");
    commands::run_action(&mut ws, Action::Undo);
    assert!(!werkzeug_laeuft(&ws), "das Werkzeug ist zu Ende");
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Cancelled, CanvasMode::ReadOnly))
    );
    assert_eq!(schritte(&ws), 0);
}

/// E3-040: Auch bei offener Skizze (Rückgängig gilt dort der Skizze, der Verlauf des Dokuments
/// springt nicht) endet das Werkzeug des Plug-ins.
#[test]
fn undo_in_sketch_ends_plugin_tool() {
    use planora_feature::{SketchPlane, StandardPlane};
    let mut ws = arbeitsbereich("rueck-skizze");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    let state = &mut ws.active_tab_mut().state;
    let skizze = state
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    state.open_sketch(skizze).unwrap();
    let vorher = schritte(&ws);
    commands::run_action(&mut ws, Action::Undo);
    assert!(ws.active_tab().state.sketch_session.is_some());
    assert!(!werkzeug_laeuft(&ws), "das Werkzeug ist zu Ende");
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Cancelled, CanvasMode::ReadOnly))
    );
    assert_eq!(schritte(&ws), vorher, "der Verlauf bleibt");
}

/// Eine Regel für Strg+Z (und Strg+Y): Läuft ein Werkzeug, bricht der Tastendruck es nur ab
/// (`cancelled`, nur lesend) und nimmt keinen Schritt zurück; erst das nächste Strg+Z springt.
#[test]
fn undo_with_steps_still_cancels_read_only() {
    let mut ws = arbeitsbereich("rueck-schritt");
    befehl(&mut ws, "transaktion");
    mit_werkzeug(&mut ws);
    klick(&mut ws, 1.0, 1.0);
    nachrichten(&mut ws);
    assert_eq!(schritte(&ws), 1);
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert!(!werkzeug_laeuft(&ws));
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Cancelled, CanvasMode::ReadOnly))
    );
    assert_eq!(schritte(&ws), 1, "der Abbruch nimmt nichts zurück");
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert_eq!(
        schritte(&ws),
        0,
        "das nächste Strg+Z nimmt den Schritt zurück"
    );
}

/// Wie Rückgängig: Strg+Y bei laufendem Werkzeug bricht nur ab und wiederholt nichts.
#[test]
fn redo_with_tool_only_cancels() {
    let mut ws = arbeitsbereich("wiederholen-werkzeug");
    befehl(&mut ws, "transaktion");
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert_eq!(ws.active_tab().history().redo_len(), 1);
    mit_werkzeug(&mut ws);
    nachrichten(&mut ws);
    commands::run_action(&mut ws, Action::Redo);
    plugin_document::sync(&mut ws);
    assert!(!werkzeug_laeuft(&ws));
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Cancelled, CanvasMode::ReadOnly))
    );
    assert_eq!(ws.active_tab().history().redo_len(), 1, "nichts wiederholt");
    commands::run_action(&mut ws, Action::Redo);
    plugin_document::sync(&mut ws);
    assert_eq!(ws.active_tab().history().redo_len(), 0);
    assert_eq!(schritte(&ws), 1);
}

/// Laufen ein langer Schritt und ein Werkzeug zugleich, bricht ein Strg+Z beide ab (das
/// Werkzeug mit `cancelled`) und nimmt nichts zurück; erst das nächste Strg+Z springt.
#[test]
fn undo_cancels_long_step_and_tool_together() {
    let mut ws = arbeitsbereich("rueck-beides");
    befehl(&mut ws, "transaktion");
    befehl(&mut ws, "lang-beginn");
    befehl(&mut ws, "lang-setzen-a");
    mit_werkzeug(&mut ws);
    nachrichten(&mut ws);
    assert!(ws.plugins.host.has_long_step(FAELLE));
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FAELLE), "Schritt verworfen");
    assert!(!werkzeug_laeuft(&ws), "das Werkzeug ist zu Ende");
    assert_eq!(
        letztes_ende(&mut ws),
        Some((ToolEnd::Cancelled, CanvasMode::ReadOnly))
    );
    assert_eq!(schritte(&ws), 1, "der Abbruch nimmt nichts zurück");
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert_eq!(schritte(&ws), 0);
}

/// Nur ein langer Schritt offen: Strg+Z verwirft ihn und nimmt nichts zurück; das nächste
/// Strg+Z springt.
#[test]
fn undo_cancels_long_step_only_then_steps() {
    let mut ws = arbeitsbereich("rueck-lang");
    befehl(&mut ws, "transaktion");
    befehl(&mut ws, "lang-beginn");
    befehl(&mut ws, "lang-setzen-a");
    nachrichten(&mut ws);
    assert!(ws.plugins.host.has_long_step(FAELLE));
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert!(!ws.plugins.host.has_long_step(FAELLE));
    assert_eq!(schritte(&ws), 1, "der Abbruch nimmt nichts zurück");
    commands::run_action(&mut ws, Action::Undo);
    plugin_document::sync(&mut ws);
    assert_eq!(schritte(&ws), 0);
}

/// Gemerkte `selection-changed`/`view-changed` eines Arbeitsbereichs, dessen Werkzeug mit
/// `cancelled` endet, gehen nur lesend ans Plug-in: Der Abbruch hinterlässt nichts.
#[test]
fn cancelled_tool_end_makes_kept_events_read_only() {
    use planora_plugin_host::runtime::CanvasEvent as E;
    let mut ws = arbeitsbereich("ende-nur-lesen");
    mit_werkzeug(&mut ws);
    let tab = ws.active_tab().id;
    let ui = &mut ws.active_tab_mut().state.canvas_ui;
    ui.outbox
        .push((w(), E::SelectionChanged(vec![7]), CanvasMode::Write));
    plugin_canvas::end_tools(&mut ws, tab, ToolEnd::Cancelled);
    let modi: Vec<(String, CanvasMode)> = ws
        .active_tab()
        .state
        .canvas_ui
        .outbox
        .iter()
        .map(|(_, e, m)| (art(e), *m))
        .collect();
    assert_eq!(
        modi,
        [
            ("selection-changed".to_string(), CanvasMode::ReadOnly),
            ("tool-ended".to_string(), CanvasMode::ReadOnly)
        ]
    );
}
