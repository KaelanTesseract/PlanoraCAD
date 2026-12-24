//! Verteiler der Tastenkürzel (`keymap::dispatch`): die heutigen Kürzel laufen über die
//! Tastenbelegung, mit denselben Sperren wie vorher (Tippen, Rückfrage, zweiter Durchgang; für
//! Rückgängig/Wiederholen zusätzlich offene Fenster und gedrückte Maustaste). Menüs, Tooltips
//! und Hinweise zeigen die Taste aus der Tabelle.
//!
//! Mit echten Bildern der ganzen App (`PlanoraApp::for_tests`, `eframe::App::ui`) bzw. einem
//! nackten egui-Kontext und rohen Tastenereignissen; Bibliothek und Konfiguration nur im
//! Temp-Ordner.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::app::{self, PlanoraApp};
use planora_app::export_dialog::ExportDialog;
use planora_app::keymap::dispatch::{self, current_area};
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, SetResult, shortcut_hint};
use planora_app::state::AppState;
use planora_app::workspace::{Prompt, Workspace};
use planora_app::{fonts, prompts, shell_panels, theme, viewport};
use planora_feature::{SketchPlane, StandardPlane};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use std::collections::BTreeMap;

const SIZE: Vec2 = vec2(1400.0, 900.0);

const SHIFT_COMMAND: Modifiers = Modifiers {
    alt: false,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};

// ---- Hilfen ---------------------------------------------------------------------------------

fn ws() -> Workspace {
    let root = common::temp_root("planora-keymap-dispatch");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

fn chord(key: Key, ctrl: bool, shift: bool, alt: bool) -> KeyChord {
    KeyChord {
        key,
        ctrl,
        shift,
        alt,
    }
}

fn key(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn repeat(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: true,
        modifiers,
    }
}

fn keymap_from(entries: &[(&str, &[&str])]) -> Keymap {
    let map: BTreeMap<String, Vec<String>> = entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect();
    let (km, notes) = Keymap::from_overrides(&map);
    assert!(notes.is_empty(), "{notes:?}");
    km
}

/// Ein Bild mit nacktem Kontext: erst `before` (etwa ein fokussierter Knopf), dann der
/// Verteiler; liefert dessen Aktionen und ob danach noch Tastenereignisse übrig sind.
fn dispatch_frame(
    ctx: &egui::Context,
    km: &Keymap,
    area: Area,
    events: Vec<Event>,
    before: &mut dyn FnMut(&mut egui::Ui),
) -> (Vec<Action>, bool) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let mut got = Vec::new();
    let mut left = false;
    let out = ctx.run_ui(raw, |ui| {
        before(ui);
        got = dispatch::pressed(ui.ctx(), km, area);
        left = ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { .. })));
    });
    out.drop_without_applying_deltas();
    (got, left)
}

fn dispatch_once(km: &Keymap, area: Area, events: Vec<Event>) -> (Vec<Action>, bool) {
    dispatch_frame(&egui::Context::default(), km, area, events, &mut |_| {})
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
    /// Blieben nach dem Bild Tastenereignisse übrig (nicht verbraucht)?
    left_over: bool,
    passes: usize,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
            left_over: false,
            passes: 0,
        };
        rig.settle();
        rig
    }

    fn ws(&mut self) -> &mut Workspace {
        self.app.ws_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.app.ws_mut().active_tab_mut().state
    }

    fn run(&mut self, events: Vec<Event>, two_passes: bool) -> Vec<Seen> {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let mut left_over = false;
        let mut passes = 0;
        let out = self.ctx.run_ui(raw, |ui| {
            passes += 1;
            if two_passes && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("Test: zweiter Durchgang");
            }
            app.ui(ui, &mut f);
            // Nur der erste Durchgang bekommt die rohen Ereignisse; ob eine Taste liegen blieb,
            // entscheidet sich also dort. Ein weiterer Durchgang (etwa weil ein Dialog seine
            // Höhe ändert, sobald ein Hintergrundauftrag fertig ist) sieht keine Taste mehr und
            // darf das Ergebnis nicht überschreiben.
            if ui.ctx().current_pass_index() == 0 {
                left_over = ui.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, Event::Key { pressed: true, .. }))
                });
            }
        });
        self.left_over = left_over;
        self.passes = passes;
        let mut seen = Vec::new();
        for c in &out.shapes {
            walk(&c.shape, &mut seen);
        }
        out.drop_without_applying_deltas();
        seen
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        self.run(events, false)
    }

    fn settle(&mut self) -> Vec<Seen> {
        self.frame(vec![]);
        self.frame(vec![]);
        self.frame(vec![])
    }

    fn press(&mut self, k: Key, m: Modifiers) {
        self.frame(vec![key(k, m)]);
    }

    fn tabs(&mut self) -> usize {
        self.ws().tabs.len()
    }

    fn bodies(&mut self) -> usize {
        self.st().bodies.len()
    }

    fn undo_len(&mut self) -> usize {
        self.ws().active_tab().history().undo_len()
    }

    fn redo_len(&mut self) -> usize {
        self.ws().active_tab().history().redo_len()
    }

    /// Texte, während die Maus über `p` steht (Tooltip ohne Verzögerung).
    fn hover(&mut self, p: Pos2) -> Vec<String> {
        let mut seen = vec![];
        for _ in 0..5 {
            self.time += 0.3;
            seen = self.frame(vec![Event::PointerMoved(p)]);
        }
        seen.into_iter().map(|s| s.text).collect()
    }

    /// Klick an `p` (hin, drücken, loslassen, ein Bild danach).
    fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![button(p, true)]);
        self.frame(vec![button(p, false)]);
        self.frame(vec![]);
    }
}

/// Ein gezeichneter Text mit seinem Rechteck.
struct Seen {
    text: String,
    rect: Rect,
}

fn walk(shape: &egui::epaint::Shape, out: &mut Vec<Seen>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
        egui::epaint::Shape::Text(t) => out.push(Seen {
            text: t.galley.text().to_string(),
            rect: Rect::from_min_size(t.pos, t.galley.size()),
        }),
        _ => {}
    }
}

fn button(p: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Quader, dann Kugel, die Kugel zurückgenommen: es gibt Rückgängig und Wiederholen.
fn box_sphere_undone() -> Rig {
    let mut w = ws();
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    w.observe_history(false);
    w.active_tab_mut().state.create_sphere(3.0).unwrap();
    w.observe_history(false);
    w.active_tab_mut().undo().unwrap();
    let mut rig = Rig::new(w);
    assert_eq!((rig.bodies(), rig.undo_len(), rig.redo_len()), (1, 1, 1));
    rig
}

// ---- Verteiler ohne App ---------------------------------------------------------------------

#[test]
fn default_keys_still_trigger_the_same_actions() {
    let km = Keymap::defaults();
    for (k, m, want) in [
        (Key::N, Modifiers::COMMAND, Action::New),
        (Key::O, Modifiers::COMMAND, Action::Projects),
        (Key::S, Modifiers::COMMAND, Action::Save),
        (Key::W, Modifiers::COMMAND, Action::Close),
        (Key::E, SHIFT_COMMAND, Action::Export),
        (Key::Z, Modifiers::COMMAND, Action::Undo),
        (Key::Y, Modifiers::COMMAND, Action::Redo),
        (Key::Z, SHIFT_COMMAND, Action::Redo),
    ] {
        for area in [Area::Model, Area::Sketch, Area::Drawing] {
            let (got, left) = dispatch_once(&km, area, vec![key(k, m)]);
            assert_eq!(got, [want], "{k:?} {m:?} in {area:?}");
            assert!(!left, "{k:?}: verbraucht");
        }
    }
    // Auch Strg als `ctrl` (so meldet Windows die Taste: `ctrl` und `command`).
    let ctrl = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    assert_eq!(
        dispatch_once(&km, Area::Model, vec![key(Key::S, ctrl)]).0,
        [Action::Save]
    );
    // Ohne Strg, mit Alt dazu oder einer fremden Taste: nichts, und nichts verbraucht. (S allein
    // öffnet im Modell die Übersicht der Tastenkürzel, daher hier H.)
    for (k, m) in [
        (Key::H, Modifiers::NONE),
        (Key::S, Modifiers::ALT | Modifiers::COMMAND),
        (Key::Z, Modifiers::ALT | Modifiers::COMMAND),
        (Key::Q, Modifiers::COMMAND),
    ] {
        let (got, left) = dispatch_once(&km, Area::Model, vec![key(k, m)]);
        assert!(got.is_empty(), "{k:?} {m:?}: {got:?}");
        assert!(left, "{k:?} {m:?} bleibt liegen");
    }

    // Die ganze App: jedes Kürzel tut, was es vorher tat.
    let mut w = ws();
    w.active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    w.observe_history(false);
    let mut rig = Rig::new(w);
    rig.press(Key::N, Modifiers::COMMAND);
    rig.settle();
    assert_eq!(rig.tabs(), 2, "Strg+N: neuer Tab");
    rig.press(Key::W, Modifiers::COMMAND);
    rig.settle();
    assert_eq!(rig.tabs(), 1, "Strg+W: Tab zu");
    rig.press(Key::E, SHIFT_COMMAND);
    rig.settle();
    assert!(
        rig.ws().active_tab().export_dialog.is_some(),
        "Strg+Umschalt+E"
    );
    rig.ws().active_tab_mut().export_dialog = None;
    rig.settle();
    rig.press(Key::S, Modifiers::COMMAND);
    assert!(
        matches!(rig.ws().prompt, Some(Prompt::SaveAs { .. })),
        "Strg+S"
    );
    rig.ws().prompt = None;
    rig.settle();
    rig.press(Key::O, Modifiers::COMMAND);
    rig.settle();
    assert!(rig.app.windows_mut().1.is_open(), "Strg+O: Projekte");
    rig.app.windows_mut().1.close();
    rig.settle();
    rig.press(Key::Z, Modifiers::COMMAND);
    assert_eq!(rig.bodies(), 0, "Strg+Z");
    rig.press(Key::Y, Modifiers::COMMAND);
    assert_eq!(rig.bodies(), 1, "Strg+Y");
    rig.press(Key::Z, Modifiers::COMMAND);
    rig.press(Key::Z, SHIFT_COMMAND);
    assert_eq!(rig.bodies(), 1, "Strg+Umschalt+Z");
}

#[test]
fn ctrl_shift_z_is_redo_and_not_undo() {
    let km = Keymap::defaults();
    let (got, left) = dispatch_once(&km, Area::Model, vec![key(Key::Z, SHIFT_COMMAND)]);
    assert_eq!(got, [Action::Redo]);
    assert!(!left);
    // Beide in einem Bild: mehr Umschalttasten zuerst, jede Aktion einmal.
    let (got, _) = dispatch_once(
        &km,
        Area::Model,
        vec![key(Key::Z, Modifiers::COMMAND), key(Key::Z, SHIFT_COMMAND)],
    );
    assert_eq!(got, [Action::Redo, Action::Undo]);
    let (got, _) = dispatch_once(
        &km,
        Area::Model,
        vec![key(Key::N, Modifiers::COMMAND), key(Key::E, SHIFT_COMMAND)],
    );
    assert_eq!(got, [Action::Export, Action::New]);
    // Hat Wiederholen Strg+Umschalt+Z nicht mehr, wird daraus kein Rückgängig.
    let km = keymap_from(&[("bearbeiten.wiederholen", &["Strg+Y"])]);
    let (got, left) = dispatch_once(&km, Area::Model, vec![key(Key::Z, SHIFT_COMMAND)]);
    assert!(got.is_empty(), "{got:?}");
    assert!(left);

    // In der App: ein Schritt vor, keiner zurück.
    let mut rig = box_sphere_undone();
    rig.press(Key::Z, SHIFT_COMMAND);
    assert_eq!((rig.bodies(), rig.undo_len(), rig.redo_len()), (2, 2, 0));
    assert!(!rig.left_over);
}

#[test]
fn a_held_key_fires_once_per_frame() {
    let km = Keymap::defaults();
    let (got, left) = dispatch_once(
        &km,
        Area::Model,
        vec![
            key(Key::N, Modifiers::COMMAND),
            repeat(Key::N, Modifiers::COMMAND),
            repeat(Key::N, Modifiers::COMMAND),
        ],
    );
    assert_eq!(got, [Action::New], "eine Aktion je Bild");
    assert!(!left, "alle Wiederholungen verbraucht");
    // Zwei Belegungen derselben Aktion in einem Bild: auch nur einmal.
    let (got, _) = dispatch_once(
        &km,
        Area::Model,
        vec![key(Key::Y, Modifiers::COMMAND), key(Key::Z, SHIFT_COMMAND)],
    );
    assert_eq!(got, [Action::Redo]);

    let mut rig = Rig::new(ws());
    rig.frame(vec![
        key(Key::N, Modifiers::COMMAND),
        repeat(Key::N, Modifiers::COMMAND),
    ]);
    assert_eq!(rig.tabs(), 2, "ein neuer Tab im Bild");
    rig.frame(vec![repeat(Key::N, Modifiers::COMMAND)]);
    assert_eq!(rig.tabs(), 3, "nächstes Bild, nächster Tab");
}

/// Ein Bedienelement mit Tastaturfokus (kein Eingabefeld) sperrt nur die Leertaste.
#[test]
fn focus_on_a_widget_blocks_only_the_space_key() {
    let km = keymap_from(&[
        ("datei.neu", &["Leertaste"]),
        ("modell.befehl_wiederholen", &[]),
        ("skizze.werkzeug_wiederholen", &[]),
    ]);
    let ctx = egui::Context::default();
    let id = egui::Id::unique("knopf");
    let mut button = |ui: &mut egui::Ui| {
        let r = ui.push_id(id, |ui| ui.button("Knopf")).inner;
        r.request_focus();
    };
    for _ in 0..3 {
        dispatch_frame(&ctx, &km, Area::Model, vec![], &mut button);
    }
    assert!(
        ctx.memory(|m| m.focused()).is_some(),
        "der Knopf hat den Fokus"
    );
    let (got, left) = dispatch_frame(
        &ctx,
        &km,
        Area::Model,
        vec![key(Key::Space, Modifiers::NONE)],
        &mut button,
    );
    assert!(got.is_empty(), "{got:?}");
    assert!(left, "die Leertaste bleibt dem Knopf");
    let (got, left) = dispatch_frame(
        &ctx,
        &km,
        Area::Model,
        vec![key(Key::S, Modifiers::COMMAND)],
        &mut button,
    );
    assert_eq!(got, [Action::Save], "andere Kürzel wirken");
    assert!(!left);
    // Ohne Fokus wirkt die Leertaste.
    let (got, left) = dispatch_once(&km, Area::Model, vec![key(Key::Space, Modifiers::NONE)]);
    assert_eq!(got, [Action::New]);
    assert!(!left);
}

#[test]
fn area_follows_sketch_and_drawing() {
    let mut s = AppState::new();
    assert_eq!(current_area(&s), Area::Model);
    s.create_box(DVec3::splat(10.0)).unwrap();
    let d = s
        .document
        .add_drawing(
            "Blatt 1",
            planora_drawing::Sheet {
                paper: planora_drawing::Paper::A4,
                landscape: true,
            },
            planora_drawing::Projection::First,
        )
        .unwrap();
    s.drawing_ui.open(d);
    assert_eq!(current_area(&s), Area::Drawing);
    s.drawing_ui.area = planora_app::drawing_state::WorkArea::Model;
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    assert_eq!(current_area(&s), Area::Sketch);
}

// ---- Sperren -------------------------------------------------------------------------------

#[test]
fn no_key_fires_while_typing_or_prompt() {
    // Tippen: das Namensfeld im Fenster „Umbenennen“ hat die Tastatur.
    let mut w = ws();
    let id = w
        .active_tab_mut()
        .state
        .create_box(DVec3::splat(10.0))
        .unwrap();
    w.observe_history(false);
    w.active_tab_mut().state.rename_draft = Some((id, "Teil".into()));
    let mut rig = Rig::new(w);
    let at = rig
        .settle()
        .into_iter()
        .find(|s| s.text == "Teil")
        .expect("Feld im Fenster „Umbenennen“")
        .rect
        .center();
    rig.click(at);
    assert!(viewport::typing(&rig.ctx), "das Namensfeld nimmt Tasten an");
    rig.press(Key::N, Modifiers::COMMAND);
    rig.settle();
    assert_eq!(rig.tabs(), 1, "beim Tippen kein neuer Tab");

    // Rückfrage offen.
    let mut rig = Rig::new(ws());
    rig.ws().prompt = Some(Prompt::Notice("Hinweis".into()));
    rig.settle();
    rig.press(Key::N, Modifiers::COMMAND);
    assert_eq!(rig.tabs(), 1, "bei offener Rückfrage kein neuer Tab");
    assert!(rig.left_over, "die Taste bleibt liegen");
}

#[test]
fn key_runs_once_even_when_the_frame_needs_a_second_pass() {
    // egui gibt die rohen Ereignisse nur dem ersten Durchgang; der zweite sieht die Taste gar
    // nicht mehr. Der Test belegt also das Ergebnis (genau ein Tab), nicht die Sperre
    // `current_pass_index() != 0` in `shortcuts`, die damit nur eine zusätzliche Absicherung ist.
    let mut rig = Rig::new(ws());
    rig.run(vec![key(Key::N, Modifiers::COMMAND)], true);
    assert_eq!(rig.passes, 2);
    assert_eq!(rig.tabs(), 2, "genau ein neuer Tab");
}

#[test]
fn undo_redo_stay_blocked_by_open_windows_and_pressed_mouse_button() {
    for case in 0..6 {
        let mut rig = box_sphere_undone();
        match case {
            0 => rig.ws().about_open = true,
            1 => {
                let t = rig.ws().active_tab_mut();
                t.export_dialog = Some(ExportDialog::new(&t.state));
            }
            2 => rig.app.windows_mut().2.open(false),
            3 => {
                let p = rig
                    .ws()
                    .library
                    .as_ref()
                    .unwrap()
                    .create_project("P")
                    .unwrap();
                planora_app::project_actions::request_delete(rig.app.panels_mut().1, p);
            }
            4 => {
                let p = rig
                    .ws()
                    .library
                    .as_ref()
                    .unwrap()
                    .create_project("P")
                    .unwrap();
                rig.ws().save_as(&p, "Teil", "Anfang").unwrap();
                rig.st().create_cone(1.0, 2.0).unwrap();
                rig.ws().observe_history(false);
                let (w, _, versions) = rig.app.panels_mut();
                planora_app::versions_panel::request_delete_version(w, versions, 1);
                assert!(planora_app::versions_panel::has_pending(versions));
            }
            _ => {
                let p = shell_panels::last_layout(&rig.ctx).unwrap().free.center();
                rig.frame(vec![Event::PointerMoved(p)]);
                rig.frame(vec![button(p, true)]);
            }
        }
        if case < 5 {
            rig.settle();
        }
        let steps = (rig.bodies(), rig.undo_len(), rig.redo_len());
        for (k, m) in [
            (Key::Z, Modifiers::COMMAND),
            (Key::Y, Modifiers::COMMAND),
            (Key::Z, SHIFT_COMMAND),
        ] {
            rig.press(k, m);
            assert!(rig.left_over, "Fall {case}: {k:?} bleibt unverbraucht");
            assert_eq!(
                (rig.bodies(), rig.undo_len(), rig.redo_len()),
                steps,
                "Fall {case}: {k:?} ändert nichts"
            );
        }
        // Die übrigen Kürzel sind davon nicht gesperrt (wie bisher).
        if case == 0 {
            rig.press(Key::N, Modifiers::COMMAND);
            assert_eq!(rig.tabs(), 2, "„Über“ offen: Strg+N wirkt");
        }
    }
}

/// Ursache des früher wackeligen Tests oben: Kam das Ergebnis eines Hintergrundauftrags (Fall 1:
/// das Vernetzen des Export-Fensters) genau im Bild mit der Taste an, wuchs der Dialog und egui
/// verwarf den Durchgang. Der zweite Durchgang sieht keine Ereignisse; „liegen geblieben“ muss
/// trotzdem aus dem ersten kommen. Hier fest mit einem erzwungenen zweiten Durchgang.
#[test]
fn blocked_undo_key_stays_left_over_when_the_frame_needs_a_second_pass() {
    let mut rig = box_sphere_undone();
    rig.ws().about_open = true;
    rig.settle();
    for (k, m) in [
        (Key::Z, Modifiers::COMMAND),
        (Key::Y, Modifiers::COMMAND),
        (Key::Z, SHIFT_COMMAND),
    ] {
        rig.run(vec![key(k, m)], true);
        assert_eq!(rig.passes, 2);
        assert!(rig.left_over, "{k:?} bleibt unverbraucht");
        assert_eq!((rig.bodies(), rig.undo_len(), rig.redo_len()), (1, 1, 1));
    }
}

// ---- Ändern wirkt sofort, Anzeige folgt -----------------------------------------------------

#[test]
fn rebinding_changes_dispatch_immediately() {
    let mut rig = Rig::new(ws());
    let mut km = rig.ws().keymap.clone();
    assert_eq!(
        km.set(
            Action::Save,
            0,
            Binding::Key(chord(Key::S, true, true, false))
        ),
        SetResult::Ok
    );
    rig.ws().keymap = km;
    rig.press(Key::S, Modifiers::COMMAND);
    assert!(rig.ws().prompt.is_none(), "Strg+S tut nichts mehr");
    assert!(rig.left_over);
    rig.settle();
    rig.press(Key::S, SHIFT_COMMAND);
    assert!(
        matches!(rig.ws().prompt, Some(Prompt::SaveAs { .. })),
        "Strg+Umschalt+S speichert"
    );
}

#[test]
fn menu_and_tooltip_text_follow_the_keymap() {
    let mut km = Keymap::defaults();
    assert_eq!(shortcut_hint(&km, Action::Save), "Strg+S");
    // Mehrere Belegungen: im Menü die erste.
    assert_eq!(shortcut_hint(&km, Action::Redo), "Strg+Y");
    km.set(
        Action::Save,
        0,
        Binding::Key(chord(Key::S, true, true, false)),
    );
    assert_eq!(shortcut_hint(&km, Action::Save), "Strg+Umschalt+S");
    // Ohne Belegung: kein Text.
    let none = keymap_from(&[("datei.speichern", &[])]);
    assert_eq!(shortcut_hint(&none, Action::Save), "");

    // Das Menü „Datei“ zeigt die neue Taste.
    let mut w = ws();
    w.keymap = km.clone();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut texts = String::new();
    for _ in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            app::file_menu(ui, &mut w);
        });
        texts = planora_app::testing::collect_texts(&out);
        out.drop_without_applying_deltas();
    }
    let lines: Vec<&str> = texts.lines().collect();
    assert!(lines.contains(&"Strg+Umschalt+S"), "{lines:?}");
    assert!(!lines.contains(&"Strg+S"), "{lines:?}");
    assert!(lines.contains(&"Strg+N"), "{lines:?}");

    // Tooltip des Knopfs „Rückgängig“ im oberen Feld.
    let mut rig = box_sphere_undone();
    let mut km = Keymap::defaults();
    km.set(
        Action::Undo,
        0,
        Binding::Key(chord(Key::Z, true, false, true)),
    );
    rig.ws().keymap = km;
    rig.settle();
    let at = shell_panels::history_buttons_seen(&rig.ctx)
        .into_iter()
        .find(|(l, _)| l == "Rückgängig")
        .expect("Knopf „Rückgängig“")
        .1
        .center();
    let texts = rig.hover(at);
    assert!(
        texts
            .iter()
            .any(|t| t == "Rückgängig: Quader anlegen (Strg+Alt+Z)"),
        "{texts:?}"
    );

    // Keine festen Tastentexte mehr in Tabs, Feldern und Hinweisen (Kommentare ausgenommen).
    for (name, src) in [
        ("tabs.rs", include_str!("../src/tabs.rs")),
        ("shell_panels.rs", include_str!("../src/shell_panels.rs")),
        ("prompts.rs", include_str!("../src/prompts.rs")),
        ("app.rs", include_str!("../src/app.rs")),
    ] {
        for (i, line) in src.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            assert!(!code.contains("Strg+"), "{name}:{}: {line}", i + 1);
        }
    }
}

#[test]
fn prompt_hint_uses_the_current_projects_key() {
    let km = Keymap::defaults();
    assert_eq!(
        prompts::no_project_hint(&km),
        "Noch kein Projekt vorhanden. Bitte mit „Abbrechen“ schließen, dann mit Strg+O das Fenster Projekte öffnen und ein Projekt anlegen."
    );
    let km = keymap_from(&[("datei.projekte", &["Strg+P"])]);
    let hint = prompts::no_project_hint(&km);
    assert!(hint.contains("mit Strg+P das Fenster Projekte"), "{hint}");
    assert!(!hint.contains("Strg+O"), "{hint}");
    // Ohne Taste: der Weg über das Menü.
    let km = keymap_from(&[("datei.projekte", &[])]);
    let hint = prompts::no_project_hint(&km);
    assert!(!hint.contains("Strg"), "{hint}");
    assert!(hint.contains(&app::projects_entry()), "{hint}");
}

// ---- Strg+C, Strg+X, Strg+V als Tasten (Skizzen 11b, Task 3) ------------------------------------

use planora_app::keymap::clipboard_keys::{self, PasteLatch, clipboard_events_as_keys};

fn release(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: false,
        repeat: false,
        modifiers,
    }
}

/// Wie ein Bild des Hauptfensters: erst die Umwandlung, dann der Verteiler im Bereich Skizze.
fn sketch_frame(
    km: &Keymap,
    events: &mut Vec<Event>,
    typing: bool,
    latch: &mut PasteLatch,
) -> Vec<Action> {
    clipboard_events_as_keys(events, typing, latch);
    dispatch::pressed_in(events, false, km, Area::Sketch, |_| true)
}

#[test]
fn copy_event_becomes_ctrl_c() {
    let km = Keymap::defaults();
    let mut events = vec![Event::Copy];
    let got = sketch_frame(&km, &mut events, false, &mut PasteLatch::default());
    assert_eq!(got, vec![Action::SketchCopy]);
    let mut events = vec![Event::Cut];
    let got = sketch_frame(&km, &mut events, false, &mut PasteLatch::default());
    assert_eq!(got, vec![Action::SketchCut]);
}

#[test]
fn paste_event_becomes_ctrl_v_once() {
    let km = Keymap::defaults();
    let mut latch = PasteLatch::default();
    // Mit Text in der Systemzwischenablage: `Paste`, dann das Loslassen von V.
    let mut events = vec![
        Event::Paste("x".into()),
        release(Key::V, Modifiers::COMMAND),
    ];
    let got = sketch_frame(&km, &mut events, false, &mut latch);
    assert_eq!(got, vec![Action::SketchPaste], "genau einmal");
    assert!(!latch.paste_seen, "das Loslassen setzt den Riegel zurück");
    // Das Loslassen liegt nicht mehr herum, ein zweiter Aufruf im selben Bild findet nichts.
    let again = sketch_frame(&km, &mut events, false, &mut latch);
    assert!(again.is_empty());
    // Das Loslassen in einem späteren Bild als `Paste`: auch dann nur einmal.
    let mut latch = PasteLatch::default();
    let mut first = vec![Event::Paste("x".into())];
    assert_eq!(
        sketch_frame(&km, &mut first, false, &mut latch),
        vec![Action::SketchPaste]
    );
    assert!(latch.paste_seen);
    let mut later = vec![release(Key::V, Modifiers::COMMAND)];
    assert!(sketch_frame(&km, &mut later, false, &mut latch).is_empty());
}

#[test]
fn ctrl_v_with_empty_system_clipboard_pastes() {
    // Prüf-Schwerpunkt 1: Ohne Text in der Systemzwischenablage kommt kein `Paste`, nur das
    // Loslassen von V mit Strg.
    let km = Keymap::defaults();
    let mut latch = PasteLatch::default();
    let mut events = vec![release(Key::V, Modifiers::COMMAND)];
    assert_eq!(
        sketch_frame(&km, &mut events, false, &mut latch),
        vec![Action::SketchPaste]
    );
    // Wird Strg vor V losgelassen, ist das Loslassen von V kein Strg+V mehr.
    let mut events = vec![release(Key::V, Modifiers::NONE)];
    assert!(sketch_frame(&km, &mut events, false, &mut latch).is_empty());
    // Ein weiteres Strg+V ist ein weiteres Einfügen (es kommt wieder nur das Loslassen).
    let mut events = vec![release(Key::V, Modifiers::COMMAND)];
    assert_eq!(
        sketch_frame(&km, &mut events, false, &mut latch),
        vec![Action::SketchPaste]
    );
}

#[test]
fn typing_keeps_clipboard_events() {
    let km = Keymap::defaults();
    let mut latch = PasteLatch::default();
    let before = vec![
        Event::Copy,
        Event::Cut,
        Event::Paste("x".into()),
        release(Key::V, Modifiers::COMMAND),
    ];
    let mut events = before.clone();
    let got = sketch_frame(&km, &mut events, true, &mut latch);
    assert!(got.is_empty(), "keine Aktion");
    assert_eq!(events, before, "Copy, Cut und Paste bleiben dem Feld");
    // Dasselbe über den Kontext mit einem fokussierten Textfeld.
    let ctx = egui::Context::default();
    let mut text = String::new();
    // Erstes Bild: Fokus holen; zweites: die Ereignisse.
    let (_, _) = dispatch_frame(&ctx, &km, Area::Sketch, vec![], &mut |ui| {
        ui.text_edit_singleline(&mut text).request_focus();
    });
    let (got, _) = dispatch_frame(&ctx, &km, Area::Sketch, vec![Event::Copy], &mut |ui| {
        ui.text_edit_singleline(&mut text);
    });
    assert!(
        got.is_empty(),
        "im Textfeld keine Aktion der Skizze: {got:?}"
    );
}

#[test]
fn rebound_copy_works_with_plain_key() {
    let mut km = Keymap::defaults();
    assert_eq!(
        km.set(
            Action::SketchCopy,
            0,
            Binding::Key(chord(Key::K, true, false, false))
        ),
        SetResult::Ok
    );
    // Strg+K kopiert.
    let mut events = vec![key(Key::K, Modifiers::COMMAND)];
    assert_eq!(
        sketch_frame(&km, &mut events, false, &mut PasteLatch::default()),
        vec![Action::SketchCopy]
    );
    // `Event::Copy` ist Strg+C und tut nichts mehr.
    let mut events = vec![Event::Copy];
    assert!(sketch_frame(&km, &mut events, false, &mut PasteLatch::default()).is_empty());
}

// ---- Korrekturrunde 1 ------------------------------------------------------------------------

/// Ein Bild des Hauptfensters über den Kontext (mit den gehaltenen Umschalttasten `held`).
fn ctx_frame(area: Area, events: Vec<Event>, held: Modifiers) -> (Vec<Action>, Vec<Event>) {
    let ctx = egui::Context::default();
    let mut all = vec![Event::ModifiersChanged(held)];
    all.extend(events);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events: all,
        ..Default::default()
    };
    let km = Keymap::defaults();
    let mut got = Vec::new();
    let mut left = Vec::new();
    let out = ctx.run_ui(raw, |ui| {
        got = dispatch::pressed(ui.ctx(), &km, area);
        left = ui.input(|i| {
            i.events
                .iter()
                .filter(|e| !matches!(e, Event::ModifiersChanged(_)))
                .cloned()
                .collect()
        });
    });
    out.drop_without_applying_deltas();
    (got, left)
}

#[test]
fn without_an_open_sketch_copy_and_cut_events_stay_untouched() {
    let events = || vec![Event::Copy, Event::Cut, Event::Paste("x".into())];
    let (got, left) = ctx_frame(Area::Drawing, events(), Modifiers::COMMAND);
    assert!(got.is_empty());
    assert_eq!(left, events());
    // Im Modell gelten sie Körpern (TP 9).
    let (got, _) = ctx_frame(Area::Model, events(), Modifiers::COMMAND);
    assert_eq!(got, vec![Action::BodyCopy, Action::BodyPaste]);
    // Mit offener Skizze werden sie zu Tasten.
    let (got, _) = ctx_frame(Area::Sketch, vec![Event::Copy], Modifiers::COMMAND);
    assert_eq!(got, vec![Action::SketchCopy]);
}

/// Strg+C aus markiertem Text einer Beschriftung (egui) darf im Modell nicht verschluckt werden.
#[test]
fn marked_label_text_keeps_copy_in_the_model() {
    let ctx = egui::Context::default();
    let km = Keymap::defaults();
    let frame = |events: Vec<Event>| {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let mut got = Vec::new();
        let mut copied = false;
        let mut text = Rect::NOTHING;
        let out = ctx.run_ui(raw, |ui| {
            got = dispatch::pressed(ui.ctx(), &km, Area::Model);
            text = ui.add(egui::Label::new("Meldung").selectable(true)).rect;
            copied = ui.input(|i| i.events.contains(&Event::Copy));
        });
        out.drop_without_applying_deltas();
        (got, copied, text)
    };
    let text = frame(vec![]).2;
    let (from, to) = (text.left_center(), text.right_center());
    frame(vec![Event::PointerMoved(from), button(from, true)]);
    frame(vec![Event::PointerMoved(to)]);
    frame(vec![button(to, false)]);
    let copy = || vec![Event::ModifiersChanged(Modifiers::COMMAND), Event::Copy];
    let (got, copied, _) = frame(copy());
    assert!(got.is_empty() && copied, "{got:?}");
    // Ein Klick daneben hebt die Markierung auf: Jetzt gilt Strg+C den Körpern.
    let away = to + Vec2::new(200.0, 200.0);
    let none = Event::ModifiersChanged(Modifiers::NONE);
    frame(vec![none, Event::PointerMoved(away), button(away, true)]);
    frame(vec![button(away, false)]);
    frame(vec![]);
    assert_eq!(frame(copy()).0, vec![Action::BodyCopy]);
}

#[test]
fn paste_in_a_text_field_does_not_paste_into_the_sketch_after_focus_loss() {
    let km = Keymap::defaults();
    let mut latch = PasteLatch::default();
    // Strg+V im Textfeld: das Feld liest `Paste`.
    let mut in_field = vec![Event::Paste("x".into())];
    assert!(sketch_frame(&km, &mut in_field, true, &mut latch).is_empty());
    // Das Feld verliert den Fokus, dann kommt das Loslassen.
    let mut later = vec![release(Key::V, Modifiers::COMMAND)];
    assert!(
        sketch_frame(&km, &mut later, false, &mut latch).is_empty(),
        "das Loslassen gehört zum Einfügen im Feld"
    );
    // Das nächste Strg+V (leere Systemzwischenablage) fügt wieder ein.
    let mut next = vec![release(Key::V, Modifiers::COMMAND)];
    assert_eq!(
        sketch_frame(&km, &mut next, false, &mut latch),
        vec![Action::SketchPaste]
    );
}

#[test]
fn only_exactly_ctrl_c_x_v_become_the_sketch_keys() {
    let ctrl_shift = Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    };
    // Strg+Umschalt+C: kopiert nicht, ist aber die Taste Strg+Umschalt+C (zum Belegen).
    let (got, left) = ctx_frame(Area::Sketch, vec![Event::Copy], ctrl_shift);
    assert!(got.is_empty(), "{got:?}");
    assert!(left.iter().any(|e| matches!(
        e,
        Event::Key { key: Key::C, pressed: true, modifiers, .. } if modifiers.shift && modifiers.command
    )));
    // Umschalt+Alt statt nur Umschalt (Umschalt+Entf, Umschalt+Einfg): bleibt, was es ist.
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ..Modifiers::NONE
    };
    let (got, left) = ctx_frame(
        Area::Sketch,
        vec![Event::Cut, Event::Paste("x".into())],
        shift_alt,
    );
    assert!(got.is_empty());
    assert_eq!(left, vec![Event::Cut, Event::Paste("x".into())]);
    // Strg+Umschalt+V mit leerer Zwischenablage (nur das Loslassen) fügt nichts ein.
    let (got, _) = ctx_frame(Area::Sketch, vec![release(Key::V, ctrl_shift)], ctrl_shift);
    assert!(got.is_empty(), "{got:?}");
}

// ---- Plug-ins Etappe 4, Task 10: Zwischenablage der Fläche ------------------------------------

/// Ein Bild in der Fläche eines Plug-ins mit der Tastenbelegung `km`.
fn canvas_frame(km: &Keymap, events: Vec<Event>, held: Modifiers) -> Vec<Action> {
    let ctx = egui::Context::default();
    let mut all = vec![Event::ModifiersChanged(held)];
    all.extend(events);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events: all,
        ..Default::default()
    };
    let mut got = Vec::new();
    let out = ctx.run_ui(raw, |ui| {
        // Die Fläche hat den Tastaturfokus (sonst bleiben die Ereignisse unverändert).
        planora_app::keymap::clipboard_keys::note_canvas_focus(ui.ctx());
        got = dispatch::pressed(ui.ctx(), km, Area::Canvas)
    });
    out.drop_without_applying_deltas();
    got
}

#[test]
fn canvas_clipboard_keys_are_bindable() {
    // Vorgabe: Strg+C/X/V gehören der Fläche.
    let km = Keymap::defaults();
    assert_eq!(
        canvas_frame(&km, vec![Event::Copy], Modifiers::COMMAND),
        vec![Action::CanvasCopy]
    );
    assert_eq!(
        canvas_frame(&km, vec![Event::Cut], Modifiers::COMMAND),
        vec![Action::CanvasCut]
    );
    assert_eq!(
        canvas_frame(&km, vec![Event::Paste("abc".into())], Modifiers::COMMAND),
        vec![Action::CanvasPaste]
    );
    // CanvasPaste auf Strg+Umschalt+V umgelegt: Strg+V tut nichts mehr.
    let mut km = Keymap::defaults();
    assert_eq!(
        km.set(
            Action::CanvasPaste,
            0,
            Binding::Key(chord(Key::V, true, true, false))
        ),
        SetResult::Ok
    );
    assert!(canvas_frame(&km, vec![Event::Paste("abc".into())], Modifiers::COMMAND).is_empty());
    let ctrl_shift = Modifiers {
        shift: true,
        ..Modifiers::COMMAND
    };
    assert_eq!(
        canvas_frame(&km, vec![key(Key::V, ctrl_shift)], ctrl_shift),
        vec![Action::CanvasPaste]
    );
    // Die Skizze behält ihre eigenen Tasten.
    assert_eq!(
        Action::SketchPaste.area(),
        Area::Sketch,
        "eigene Aktion je Bereich"
    );
}

/// Windows-Klassiker (E4-025): egui meldet Strg+Einfg als `Copy` mit Strg, Umschalt+Entf als `Cut`
/// und Umschalt+Einfg als `Paste` mit nur Umschalt; sie zählen wie Strg+C, Strg+X, Strg+V.
#[test]
fn classic_windows_clipboard_keys_convert() {
    // Strg+Einfg (Kopieren).
    let (got, _) = ctx_frame(Area::Sketch, vec![Event::Copy], Modifiers::COMMAND);
    assert_eq!(got, [Action::SketchCopy]);
    // Umschalt+Entf (Ausschneiden).
    let (got, left) = ctx_frame(Area::Sketch, vec![Event::Cut], Modifiers::SHIFT);
    assert_eq!(got, [Action::SketchCut]);
    assert!(left.is_empty(), "{left:?}");
    // Umschalt+Einfg (Einfügen), samt Text für die Fläche.
    let (got, left) = ctx_frame(
        Area::Sketch,
        vec![Event::Paste("x".into())],
        Modifiers::SHIFT,
    );
    assert_eq!(got, [Action::SketchPaste]);
    assert!(left.is_empty(), "{left:?}");
    // Der Riegel bleibt frei: ein späteres Strg+V mit leerer Zwischenablage (nur das Loslassen
    // von V) fügt ein.
    let km = Keymap::defaults();
    let mut latch = PasteLatch::default();
    let mut shift = vec![Event::Paste("x".into())];
    clipboard_keys::clipboard_events_as_keys_with(&mut shift, false, &mut latch, Modifiers::SHIFT);
    assert_eq!(latch.text.as_deref(), Some("x"));
    assert!(!latch.paste_seen);
    let mut next = vec![release(Key::V, Modifiers::COMMAND)];
    assert_eq!(
        sketch_frame(&km, &mut next, false, &mut latch),
        vec![Action::SketchPaste]
    );
}

/// E3-041: Ist im Tab einer Plug-in-Fläche eine Skizze offen, gelten nach den Tasten der Skizze auch
/// die der Fläche; eine Taste der Skizze behält ihre Aktion.
#[test]
fn canvas_area_checked_with_open_sketch() {
    use planora_app::canvas::registry::WsRef;
    use planora_app::drawing_state::WorkArea;
    let mut s = AppState::new();
    s.drawing_ui.area = WorkArea::Plugin(WsRef(0));
    assert_eq!(
        dispatch::extra_area(&s),
        None,
        "ohne Skizze gilt nur die Fläche"
    );
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.drawing_ui.area = WorkArea::Plugin(WsRef(0));
    assert_eq!(current_area(&s), Area::Sketch);
    assert_eq!(dispatch::extra_area(&s), Some(Area::Canvas));
    // Ohne Fläche (Modell) kommt nichts dazu.
    s.drawing_ui.area = WorkArea::Model;
    assert_eq!(dispatch::extra_area(&s), None);

    // Ganze App: F6 wird mit offener Skizze im Modell-Tab von „Einpassen (Skizze)“ verbraucht
    // (TP 8 E2, wie Fusion), im Fläche-Tab vom „Einpassen“ der Fläche (die 3D-Kamera bleibt).
    let mut w = ws();
    {
        let st = &mut w.active_tab_mut().state;
        let id = st
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        st.open_sketch(id).unwrap();
    }
    let mut rig = Rig::new(w);
    rig.st().camera_mut().zoom(3.0);
    let moved = *rig.st().camera();
    rig.press(Key::F6, Modifiers::NONE);
    assert!(!rig.left_over, "ohne Fläche passt F6 die Skizze ein");
    assert_ne!(*rig.st().camera(), moved, "eingepasst");
    rig.st().drawing_ui.area = WorkArea::Plugin(WsRef(0));
    rig.st().camera_mut().zoom(3.0);
    let moved = *rig.st().camera();
    rig.press(Key::F6, Modifiers::NONE);
    assert!(!rig.left_over, "F6 gehört der Fläche");
    assert_eq!(
        *rig.st().camera(),
        moved,
        "die 3D-Kamera bleibt im Fläche-Tab"
    );

    // Vorrang der Skizze: dieselbe Taste in Skizze und Fläche geht an die Skizze, die Fläche
    // bekommt sie nicht mehr.
    let km = keymap_from(&[("skizze.rechteck", &["Q"]), ("flaeche.fang-raster", &["Q"])]);
    let mut events = vec![key(Key::Q, Modifiers::NONE)];
    let first = dispatch::pressed_in(&mut events, false, &km, Area::Sketch, |_| true);
    let second = dispatch::pressed_in(&mut events, false, &km, Area::Canvas, |a| {
        a.area() == Area::Canvas
    });
    assert_eq!(first.len(), 1, "{first:?}");
    assert!(second.is_empty(), "{second:?}");
}

/// Umschalt+1: Deutsche und englische Tastaturen melden „!“ mit der Zifferntaste dahinter; das
/// zählt als Umschalt+1. Auf dem Ziffernblock schickt Umschalt „Ende“, das zählt nicht.
#[test]
fn shift_digit_matches_the_digit_key() {
    let km = Keymap::defaults();
    let event = |k: Key| Event::Key {
        key: k,
        physical_key: Some(Key::Num1),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    };
    for area in [Area::Model, Area::Sketch] {
        for k in [Key::Exclamationmark, Key::Num1] {
            let (got, _) = dispatch_once(&km, area, vec![event(k)]);
            assert_eq!(got, [Action::ViewMultiToggle], "{k:?} {area:?}");
        }
        let (got, _) = dispatch_once(&km, area, vec![event(Key::End)]);
        assert!(got.is_empty(), "{got:?}");
    }
}

/// Früher speicherte Umschalt+1 das Zeichen „!“. Aus der Datei wird daraus Umschalt+1, und die
/// eigene Belegung geht der Vorgabe vor.
#[test]
fn stored_exclamation_mark_is_shift_1() {
    let stored = BTreeMap::from([(
        Action::SketchLine.id().to_string(),
        vec!["Umschalt+Exclamationmark".to_string()],
    )]);
    let (km, notes) = Keymap::from_overrides(&stored);
    assert_eq!(notes.len(), 1, "Hinweis zur verdrängten Vorgabe: {notes:?}");
    let own = Binding::Key(chord(Key::Num1, false, true, false));
    assert_eq!(km.bindings(Action::SketchLine), [own]);
    assert!(km.bindings(Action::ViewMultiToggle).is_empty());
    let mut fresh = Keymap::defaults();
    assert_eq!(
        fresh.set(Action::SketchLine, 0, own),
        SetResult::Conflict(Action::ViewMultiToggle)
    );
}

/// Auf der deutschen Tastatur meldet Umschalt+7 „/“: Eine alte Belegung des Zeichens geht der
/// Ziffer vor, ohne sie wirkt die Ziffer.
#[test]
fn the_reported_character_beats_the_digit() {
    let press = || {
        vec![Event::Key {
            key: Key::Slash,
            physical_key: Some(Key::Num7),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }]
    };
    let digit = (Action::New.id(), &["Umschalt+7"] as &[&str]);
    let km = keymap_from(&[digit]);
    assert_eq!(dispatch_once(&km, Area::Model, press()).0, [Action::New]);
    let km = keymap_from(&[digit, (Action::Save.id(), &["Umschalt+Slash"])]);
    assert_eq!(dispatch_once(&km, Area::Model, press()).0, [Action::Save]);
}

/// Halten einer Zifferntaste mit Umschalt („Z sperren“): egui führt nur „!“ als gedrückt.
#[test]
fn a_held_shift_digit_counts_until_released() {
    let mut km = Keymap::defaults();
    let b = Binding::Key(chord(Key::Num8, false, true, false));
    assert_eq!(km.set(Action::SketchLockZ, 0, b), SetResult::Ok);
    let ctx = egui::Context::default();
    let event = |key: Key, pressed: bool, modifiers: Modifiers| Event::Key {
        key,
        physical_key: Some(Key::Num8),
        pressed,
        repeat: false,
        modifiers,
    };
    let frame = |events: Vec<Event>, modifiers: Modifiers| {
        let mut held = false;
        let mut all = vec![Event::ModifiersChanged(modifiers)];
        all.extend(events);
        let raw = egui::RawInput {
            events: all,
            focused: true,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            dispatch::track_held_digits(ui.ctx());
            held = dispatch::held(ui.ctx(), &km, Area::Sketch, Action::SketchLockZ);
        })
        .drop_without_applying_deltas();
        held
    };
    let shift = Modifiers::SHIFT;
    assert!(!frame(vec![], shift));
    assert!(frame(vec![event(Key::OpenBracket, true, shift)], shift));
    assert!(frame(vec![], shift), "weiter gehalten");
    // Umschalt zuerst los: Das Loslassen meldet dann die nackte Ziffer.
    assert!(!frame(vec![], Modifiers::NONE));
    assert!(!frame(
        vec![event(Key::Num8, false, Modifiers::NONE)],
        Modifiers::NONE
    ));
    assert!(!frame(vec![], shift));
}
