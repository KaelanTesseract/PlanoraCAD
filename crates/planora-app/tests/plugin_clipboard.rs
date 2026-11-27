//! Plug-ins Etappe 4, Task 10: Zwischenablage. Strg+V, Strg+C und Strg+X erreichen das Plug-in
//! der Fläche mit dem Tastaturfokus (`on-paste`, `on-copy`, `on-cut`) oder den zuletzt
//! angeklickten Plug-in-Dialog (solange seither nicht außerhalb geklickt wurde) ohne Textfeld im
//! Fokus; das Plug-in schreibt mit `clipboard.write-text` in die
//! Zwischenablage des Systems (`ctx.copy_text`). Das Test-Plug-in `test-faelle` meldet „eingefuegt
//! <art> <id> <text>“ und schreibt bei `on-copy` „kopiert“. Konfiguration und Projektordner liegen
//! in Temp (nie in AppData).

mod common;

use common::plugin_rig::{Rig, SIZE, raw, rig_mit, rig_with};
use egui::{Event, Modifiers, Pos2, Rect};
use planora_app::canvas::registry::{WsRef, intern};
use planora_app::drawing_state::WorkArea;
use planora_app::{plugin_canvas, plugin_document, shell_panels};
use planora_plugin_host::EntryState;
use planora_project::config::Config;

const FAELLE: &str = "planora.test-faelle";
const ALT: &str = "planora.beispiel-flaeche";

fn rig(name: &str) -> Rig {
    rig_with(name, None, Config::default())
}

fn w() -> WsRef {
    intern(FAELLE, "pruef")
}

fn wechseln(r: &mut Rig, to: WorkArea) {
    plugin_canvas::switch_area(r.ws_mut(), to);
    r.settle();
}

fn flaeche(r: &Rig) -> Rect {
    shell_panels::last_layout(&r.ctx).expect("Layout").free
}

/// Ein Bild mit Strg gehalten (wie beim Kürzel); gibt zurück, was ins Systemfenster zu kopieren war.
fn bild(r: &mut Rig, mut events: Vec<Event>) -> Vec<String> {
    use eframe::App as _;
    let mut f = eframe::Frame::_new_kittest();
    if !events.is_empty() {
        events.insert(0, Event::ModifiersChanged(Modifiers::COMMAND));
    }
    let input = raw(events);
    let app = &mut r.app;
    let out = r.ctx.run_ui(input, |ui| app.ui(ui, &mut f));
    let copied = out
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        })
        .collect();
    out.drop_without_applying_deltas();
    copied
}

/// Das Kürzel, danach noch ein paar Bilder; alles, was ins Systemfenster zu kopieren war.
fn kuerzel(r: &mut Rig, events: Vec<Event>) -> Vec<String> {
    let mut copied = bild(r, events);
    for _ in 0..3 {
        copied.extend(bild(r, Vec::new()));
    }
    copied
}

/// Die jüngste Meldung des Plug-ins in der Statuszeile.
fn meldung(r: &Rig) -> Option<String> {
    r.ws().active_tab().state.message.clone()
}

fn fokus_auf_flaeche(r: &mut Rig) {
    wechseln(r, WorkArea::Plugin(w()));
    r.click(flaeche(r).center());
    r.ws_mut().active_tab_mut().state.message = None;
    assert!(r.ws().active_tab().state.canvas_ui.views[&w()].had_focus);
}

#[test]
fn paste_on_canvas_reaches_plugin() {
    let mut r = rig("einfuegen-flaeche");
    fokus_auf_flaeche(&mut r);
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("eingefuegt canvas pruef abc")),
        "{:?}",
        meldung(&r)
    );
}

#[test]
fn paste_without_canvas_focus_reaches_shown_canvas_only() {
    // Modell aktiv.
    let mut r = rig("einfuegen-modell");
    r.ws_mut().active_tab_mut().state.message = None;
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert_eq!(meldung(&r), None);
    // Fläche aktiv, aber ohne Fokus (nichts angeklickt): seit Fixrunde 2 bekommt die gezeigte
    // Fläche eines 0.4-Plug-ins Strg+V trotzdem, solange kein anderes Element den Fokus hat.
    let mut r = rig("einfuegen-ohne-fokus");
    wechseln(&mut r, WorkArea::Plugin(w()));
    r.ws_mut().active_tab_mut().state.message = None;
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("eingefuegt canvas pruef abc")),
        "{:?}",
        meldung(&r)
    );
    // Ein anderes Bedienelement (Textfeld) hat die Tastatur.
    let mut r = rig("einfuegen-feld");
    fokus_auf_flaeche(&mut r);
    let other = egui::Id::unique("fremdes-feld");
    r.ctx.memory_mut(|m| m.request_focus(other));
    r.frame(Vec::new());
    r.ctx.memory_mut(|m| m.request_focus(other));
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert_eq!(meldung(&r), None);
    // Leere Zwischenablage (nur das Loslassen von V): nichts einzufügen.
    let mut r = rig("einfuegen-leer");
    fokus_auf_flaeche(&mut r);
    kuerzel(
        &mut r,
        vec![Event::Key {
            key: egui::Key::V,
            physical_key: Some(egui::Key::V),
            pressed: false,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    assert_eq!(meldung(&r), None);
}

#[test]
fn copy_writes_system_clipboard() {
    let mut r = rig("kopieren");
    fokus_auf_flaeche(&mut r);
    let copied = kuerzel(&mut r, vec![Event::Copy]);
    assert_eq!(copied, ["kopiert"]);
}

#[test]
fn cut_reaches_plugin() {
    let mut r = rig("ausschneiden");
    fokus_auf_flaeche(&mut r);
    kuerzel(&mut r, vec![Event::Cut]);
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("ausgeschnitten")),
        "{:?}",
        meldung(&r)
    );
}

#[test]
fn paste_into_plugin_dialog() {
    let mut r = rig("einfuegen-dialog");
    plugin_document::run_command(r.ws_mut(), FAELLE, "bausteine");
    r.settle();
    assert!(!r.ws().plugins.dialogs.is_empty(), "Dialog offen");
    r.ws_mut().active_tab_mut().state.message = None;
    // Ohne Klick in den Dialog hat er den Fokus nicht.
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert_eq!(meldung(&r), None, "ungeklickter Dialog bekommt nichts");
    // Ein Klick in den Dialog gibt ihm den Fokus.
    r.click(dialogmitte(&r));
    r.ws_mut().active_tab_mut().state.message = None;
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    // Die Statuszeile nennt das Plug-in vor seiner Meldung.
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("eingefuegt dialog bausteine abc")),
        "{:?}",
        meldung(&r)
    );
}

/// Ein Punkt im Fenster des Dialogs `bausteine` (seine Titelzeile).
fn dialogmitte(r: &Rig) -> Pos2 {
    let id = r.ws().plugins.dialogs[0].window_id();
    let rect = r.ctx.memory(|m| m.area_rect(id)).expect("Dialog gezeigt");
    rect.min + egui::vec2(rect.width() / 2.0, 10.0)
}

#[test]
fn click_outside_the_dialog_takes_its_focus() {
    let mut r = rig("einfuegen-dialog-aus");
    plugin_document::run_command(r.ws_mut(), FAELLE, "bausteine");
    r.settle();
    r.click(dialogmitte(&r));
    // Ein Klick auf die 3D-Ansicht (weit weg vom Dialog) nimmt ihm den Fokus.
    r.click(Pos2::new(SIZE.x - 20.0, SIZE.y - 200.0));
    r.ws_mut().active_tab_mut().state.message = None;
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    kuerzel(&mut r, vec![Event::Copy]);
    assert_eq!(meldung(&r), None);
}

#[test]
fn dialog_with_focus_beats_the_open_sketch() {
    let mut r = rig("einfuegen-dialog-skizze");
    plugin_document::run_command(r.ws_mut(), FAELLE, "bausteine");
    r.settle();
    let state = &mut r.ws_mut().active_tab_mut().state;
    let id = state
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_feature::StandardPlane::XY,
        ))
        .unwrap();
    state.open_sketch(id).unwrap();
    r.click(dialogmitte(&r));
    r.ws_mut().active_tab_mut().state.message = None;
    kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("eingefuegt dialog bausteine abc")),
        "{:?}",
        meldung(&r)
    );
}

#[test]
fn zero_three_gets_no_paste() {
    let mut r = rig_mit(&["beispiel-flaeche-0-3"]);
    let w = intern(ALT, "flaeche-a");
    wechseln(&mut r, WorkArea::Plugin(w));
    r.click(flaeche(&r).center());
    r.ws_mut().active_tab_mut().state.message = None;
    let copied = kuerzel(&mut r, vec![Event::Paste("abc".into())]);
    assert!(copied.is_empty());
    assert_eq!(meldung(&r), None);
    let e = r.ws().plugins.host.entries().iter().find(|e| e.id == ALT);
    assert!(e.is_some_and(|e| e.state == EntryState::Running));
}

// ---- Abgedockte Fenster ---------------------------------------------------------------------

fn lage() -> planora_project::config::DetachedWindow {
    planora_project::config::DetachedWindow {
        x: 200.0,
        y: 100.0,
        width: 800.0,
        height: 600.0,
    }
}

fn rig_fenster(name: &str, key: &str) -> Rig {
    let mut config = Config::default();
    config.detached.insert(key.into(), lage());
    rig_with(
        name,
        Some(common::Screen::with_viewports(SIZE.x, SIZE.y)),
        config,
    )
}

fn kind(r: &mut Rig, id: egui::ViewportId, events: Vec<Event>) {
    let screen = r.screen.as_mut().expect("mit Fenstern");
    let mut all = vec![Event::ModifiersChanged(Modifiers::COMMAND)];
    all.extend(events);
    screen.queue_child(id, all);
    for _ in 0..3 {
        r.frame(Vec::new());
    }
}

#[test]
fn paste_into_detached_canvas() {
    let mut r = rig_fenster("fenster-flaeche", "canvas:planora.test-faelle/pruef");
    r.settle();
    let id = planora_app::detach::viewport_id(planora_app::detach::Place::Canvas(w().0));
    assert!(r.screen.as_mut().unwrap().child_runs(id) > 0, "abgedockt");
    // Klick in die Fläche im Fenster gibt ihr den Fokus.
    let size = r
        .screen
        .as_mut()
        .unwrap()
        .child_builder(id)
        .and_then(|b| b.inner_size)
        .expect("Fenster offen");
    let at = (size / 2.0).to_pos2();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    for e in [Event::PointerMoved(at), b(true), b(false)] {
        r.screen.as_mut().unwrap().queue_child(id, vec![e]);
        r.frame(Vec::new());
    }
    r.settle();
    r.ws_mut().active_tab_mut().state.message = None;
    kind(&mut r, id, vec![Event::Paste("abc".into())]);
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("eingefuegt canvas pruef abc")),
        "{:?}",
        meldung(&r)
    );
}

#[test]
fn paste_into_detached_dialog() {
    let mut r = rig_fenster("fenster-dialog", "dialog:plugin_dialog");
    plugin_document::run_command(r.ws_mut(), FAELLE, "bausteine");
    r.settle();
    let id = planora_app::detach::viewport_id(planora_app::detach::Place::Dialog("plugin_dialog"));
    assert!(r.screen.as_mut().unwrap().child_runs(id) > 0, "abgedockt");
    r.ws_mut().active_tab_mut().state.message = None;
    kind(&mut r, id, vec![Event::Paste("abc".into())]);
    assert!(
        meldung(&r).is_some_and(|m| m.ends_with("eingefuegt dialog bausteine abc")),
        "{:?}",
        meldung(&r)
    );
}

/// Handtest F6 (Fixrunde 2): Esc nimmt der Fläche den egui-Fokus. Strg+C (`Event::Copy`) geht
/// trotzdem an die gezeigte Fläche, solange kein anderes Element den Fokus hat.
#[test]
fn copy_after_escape_still_reaches_canvas() {
    let mut r = rig("kopieren-nach-esc");
    fokus_auf_flaeche(&mut r);
    for pressed in [true, false] {
        bild(
            &mut r,
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed,
                repeat: false,
                modifiers: Modifiers::default(),
            }],
        );
    }
    r.settle();
    assert!(
        !r.ws().active_tab().state.canvas_ui.views[&w()].had_focus,
        "Esc nimmt den Fokus"
    );
    let copied = kuerzel(&mut r, vec![Event::Copy]);
    assert_eq!(copied, ["kopiert"]);
}

/// Handtest F6 (Fixrunde 2): Hat ein echtes Textfeld (`TextEdit`) den Fokus, gehört ihm
/// `Event::Copy`; die Fläche bekommt nichts.
#[test]
fn focused_text_field_keeps_copy() {
    use eframe::App as _;
    let mut r = rig("kopieren-textfeld");
    fokus_auf_flaeche(&mut r);
    let feld_id = egui::Id::unique("test-textfeld");
    let mut text = String::from("abc");
    let mut copied = Vec::new();
    let mut fokus_beim_kopieren = false;
    // Die App mit einem Textfeld darüber, das den Fokus hat.
    for (i, events) in [
        Vec::new(),
        Vec::new(),
        vec![Event::ModifiersChanged(Modifiers::COMMAND)],
        vec![Event::Copy],
        vec![Event::ModifiersChanged(Modifiers::default())],
        Vec::new(),
        Vec::new(),
    ]
    .into_iter()
    .enumerate()
    {
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut r.app;
        let text = &mut text;
        let out = r.ctx.run_ui(raw(events), |ui| {
            app.ui(ui, &mut f);
            egui::Area::new(egui::Id::unique("test-textfeld-bereich"))
                .fixed_pos(Pos2::new(600.0, 300.0))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    let r = ui.add(egui::TextEdit::singleline(text).id(feld_id));
                    // Das Programm gibt den Fokus nicht von selbst an ein fremdes Feld zurück;
                    // der Test hält ihn, wie ein Nutzer, der hineingeklickt hat.
                    r.request_focus();
                    if i == 3 {
                        fokus_beim_kopieren = r.has_focus();
                    }
                });
        });
        copied.extend(out.platform_output.commands.iter().filter_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t.clone()),
            _ => None,
        }));
        out.drop_without_applying_deltas();
    }
    assert!(
        r.ctx.memory(|m| m.has_focus(feld_id)),
        "das Textfeld hat den Fokus"
    );
    assert!(!copied.iter().any(|t| t == "kopiert"), "{copied:?}");
    assert_eq!(meldung(&r), None);
}
