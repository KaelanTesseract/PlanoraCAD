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
    assert!(ui.views[&w()].hover.is_some());
    // Kein `pointer-move` ans Plug-in: es hat weder Werkzeug noch `want-hover`.
    assert!(ui.outbox.is_empty(), "{:?}", ui.outbox);
    bewege(&mut ws, 50.0, 50.0);
    assert_eq!(ws.active_tab().state.canvas_ui.views[&w()].hover, None);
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
    ws.active_tab_mut().state.canvas_ui.active = Some(w());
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
    ws.active_tab_mut().state.canvas_ui.active = Some(w());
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
