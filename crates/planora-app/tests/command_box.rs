//! Befehlsbox (Taste S, TP 8 E3, Spec §6): Suche und Reihenfolge der Treffer, Vorgaben und
//! Anheften samt Neustart (Konfiguration), unbekannte Namen, S mit eigener Belegung, bytegleiche
//! Konfiguration ohne Anheftungen; in der laufenden App Öffnen am Zeiger, Pfeiltasten, Enter,
//! Esc, S bei leerem Feld, laufender Befehl, Klick daneben und Tabwechsel.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::command_box::{Hit, HitAction, MAX_HITS, pin, pinned_hits, pins, search, unpin};
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::keymap::{Action, Area, Binding, Keymap};
use planora_app::state::AppState;
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{fonts, theme};
use planora_feature::{SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;

const SIZE: Vec2 = vec2(1920.0, 1080.0);

fn de() {
    planora_i18n::set_global(planora_i18n::german());
}

fn ws() -> Workspace {
    let root = common::temp_root("planora-command-box");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.json");
    w
}

/// Ein Quader und eine fertige Skizze mit Rechteck, nichts gewählt (Extrudieren geht im Menü).
fn model_ws() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(30.0, 0.0), DVec2::new(40.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.selected_feature = None;
    w.observe_history(false);
    w
}

/// Ein Quader und eine offene, leere Skizze auf XY.
fn sketch_open_ws() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    w.observe_history(false);
    w
}

fn labels(hits: &[Hit]) -> Vec<String> {
    hits.iter().map(|h| h.label.clone()).collect()
}

fn index(hits: &[Hit], label: &str) -> usize {
    hits.iter()
        .position(|h| h.label == label)
        .unwrap_or_else(|| panic!("„{label}“ fehlt in {:?}", labels(hits)))
}

// ---- Suche ----------------------------------------------------------------------------------

#[test]
fn search_prefix_before_word_before_substring() {
    de();
    let w = model_ws();
    // „ex“: beide Treffer beginnen so, darin nach Name.
    let hits = search("ex", Area::Model, &w);
    assert_eq!(labels(&hits)[..2], ["Exportieren", "Extrudieren"]);
    assert!(hits.iter().all(|h| h.enabled.is_ok()), "{hits:?}");
    // „ebene“: Name beginnt so vor Wortanfang vor Teilwort.
    let hits = search("ebene", Area::Model, &w);
    let prefix = index(&hits, "Ebene versetzen");
    let word = index(&hits, "Achse durch zwei Ebenen");
    let sub = index(&hits, "Skizzenebene neu festlegen");
    assert!(prefix < word && word < sub, "{:?}", labels(&hits));
    // Innerhalb eines Rangs nach Name.
    assert!(index(&hits, "Ebene an Winkel") < prefix);
    for h in &hits {
        assert!(h.label.to_lowercase().contains("ebene"), "{}", h.label);
    }
}

#[test]
fn search_all_words_case_insensitive() {
    de();
    let w = model_ws();
    // „Skizze fertig stellen“ ist keine Aktion (das Skizzenrad hat den Platz, Task 6); dieselbe
    // Regel an „Skizze erstellen“.
    let hits = search("SKIZZE ers", Area::Model, &w);
    assert_eq!(
        hits.first().map(|h| h.label.as_str()),
        Some("Skizze erstellen")
    );
    assert_eq!(hits[0].action, HitAction::App(Action::CreateSketch));
    // Alle Wörter müssen vorkommen, ihre Reihenfolge ist gleich.
    let hits = search("  erst   SKIZ ", Area::Model, &w);
    assert_eq!(labels(&hits), ["Skizze erstellen"]);
    assert!(search("skizze xyzzy", Area::Model, &w).is_empty());
    assert!(search("   ", Area::Model, &w).is_empty(), "leere Anfrage");
    // Ohne Groß-/Kleinschreibung auch in Englisch.
    let en = planora_i18n::with_lang(&planora_i18n::english(), || {
        search("eXTRU", Area::Model, &w)
    });
    assert_eq!(en[0].action, HitAction::App(Action::ExtrudeSketch));
}

#[test]
fn search_caps_at_12_and_grey_last() {
    de();
    let w = ws();
    let hits = search("e", Area::Model, &w);
    assert_eq!(hits.len(), MAX_HITS);
    // Mit Körper, ohne offene Skizze: „Text“ grau (mit Grund), Exportieren nicht.
    let hits = search("ex", Area::Sketch, &model_ws());
    assert_eq!(hits.first().map(|h| h.label.as_str()), Some("Exportieren"));
    assert!(hits.iter().any(|h| h.enabled.is_ok()), "{hits:?}");
    assert!(hits.iter().any(|h| h.enabled.is_err()), "{hits:?}");
    let first_grey = hits.iter().position(|h| h.enabled.is_err()).unwrap();
    assert!(
        hits[first_grey..].iter().all(|h| h.enabled.is_err()),
        "grau am Ende"
    );
    for h in &hits[first_grey..] {
        assert!(
            !h.enabled.as_ref().unwrap_err().is_empty(),
            "Grund an {}",
            h.label
        );
    }
    // Ohne Skizze ist Extrudieren grau und steht trotzdem in der Liste.
    let hits = search("extru", Area::Model, &w);
    assert_eq!(labels(&hits), ["Extrudieren"]);
    assert!(hits[0].enabled.is_err());
    // Die Box listet sich nicht selbst.
    assert!(search("verknüpfungen", Area::Model, &w).is_empty());
}

// ---- Anheften -------------------------------------------------------------------------------

#[test]
fn default_pins_model_and_sketch() {
    let cfg = Config::default();
    assert_eq!(
        pins(&cfg, Area::Model),
        [
            HitAction::App(Action::ExtrudeSketch),
            HitAction::App(Action::Fillet)
        ]
    );
    assert_eq!(
        pins(&cfg, Area::Sketch),
        [
            HitAction::App(Action::SketchLine),
            HitAction::App(Action::SketchRectangle),
            HitAction::App(Action::SketchCircle)
        ]
    );
    assert!(cfg.verknuepfungen_modell.is_none() && cfg.verknuepfungen_skizze.is_none());
    // Als Treffer mit Namen (Fusion-Namen der Aktionen).
    de();
    let w = sketch_open_ws();
    let hits = pinned_hits(&w, Area::Sketch);
    assert_eq!(
        labels(&hits),
        ["Linie", "2-Punkt-Rechteck", "Mittelpunkt-Durchmesser-Kreis"]
    );
    assert!(hits.iter().all(|h| h.enabled.is_ok()));
}

#[test]
fn pin_survives_config_round_trip() {
    let mut cfg = Config::default();
    pin(&mut cfg, Area::Model, HitAction::App(Action::CreateBox));
    unpin(&mut cfg, Area::Sketch, HitAction::App(Action::SketchCircle));
    // Doppelt anheften ändert nichts.
    pin(&mut cfg, Area::Model, HitAction::App(Action::CreateBox));
    let model = vec![
        HitAction::App(Action::ExtrudeSketch),
        HitAction::App(Action::Fillet),
        HitAction::App(Action::CreateBox),
    ];
    assert_eq!(pins(&cfg, Area::Model), model);
    assert_eq!(
        cfg.verknuepfungen_modell.clone().unwrap(),
        [
            "modell.extrudieren",
            "modell.verrunden",
            Action::CreateBox.id()
        ]
    );

    // Über den Workspace gespeichert und neu geladen („Neustart“).
    let mut w = ws();
    w.config = cfg.clone();
    w.pins_pending = true;
    assert!(w.try_persist_config());
    let again = Config::load_from(&w.config_path);
    assert_eq!(pins(&again, Area::Model), model);
    assert_eq!(
        pins(&again, Area::Sketch),
        [
            HitAction::App(Action::SketchLine),
            HitAction::App(Action::SketchRectangle)
        ]
    );
    let w2 = Workspace::new(None, again);
    assert_eq!(pins(&w2.config, Area::Model), model);

    // Zurück zur Vorgabe: kein Eintrag mehr.
    unpin(&mut cfg, Area::Model, HitAction::App(Action::CreateBox));
    pin(&mut cfg, Area::Sketch, HitAction::App(Action::SketchCircle));
    assert!(cfg.verknuepfungen_modell.is_none() && cfg.verknuepfungen_skizze.is_none());
}

#[test]
fn unknown_pin_skipped_but_kept() {
    // Ein Name, den es nicht gibt, ein entferntes Plug-in, eine Aktion des anderen Bereichs.
    let mut cfg = Config {
        verknuepfungen_modell: Some(vec![
            "gibt.es_nicht".into(),
            "entfernt.plugin.befehl".into(),
            Action::SketchLine.id().into(),
            Action::Fillet.id().into(),
        ]),
        ..Config::default()
    };
    assert_eq!(
        pins(&cfg, Area::Model),
        [
            HitAction::Plugin("entfernt.plugin.befehl".into()),
            HitAction::App(Action::Fillet)
        ]
    );
    // Angezeigt nur, was es gibt.
    let mut w = ws();
    w.config = cfg.clone();
    assert_eq!(
        pinned_hits(&w, Area::Model)
            .into_iter()
            .map(|h| h.action)
            .collect::<Vec<_>>(),
        [HitAction::App(Action::Fillet)]
    );
    // Anheften und Lösen lassen die unbekannten Namen stehen.
    pin(&mut cfg, Area::Model, HitAction::App(Action::CreateBox));
    unpin(&mut cfg, Area::Model, HitAction::App(Action::Fillet));
    let kept = cfg.verknuepfungen_modell.clone().unwrap();
    assert_eq!(
        kept,
        [
            "gibt.es_nicht",
            "entfernt.plugin.befehl",
            Action::SketchLine.id(),
            Action::CreateBox.id()
        ]
    );
    // Und über die Datei hinweg.
    let root = common::temp_root("planora-command-box-unknown");
    let path = root.join("config.json");
    cfg.save_to(&path).unwrap();
    assert_eq!(Config::load_from(&path).verknuepfungen_modell, Some(kept));
    // Eine unlesbare Liste gilt als Vorgabe.
    std::fs::write(&path, r#"{"verknuepfungen_skizze": 5}"#).unwrap();
    let c = Config::load_from(&path);
    assert!(c.verknuepfungen_skizze.is_none());
    assert_eq!(pins(&c, Area::Sketch).len(), 3);
}

#[test]
fn s_opens_box_and_shortcuts_lose_s() {
    // Vorgabe: S öffnet die Box in Modell und Skizze, die Übersicht der Tastenkürzel hat keine.
    let km = Keymap::defaults();
    let s = |a: Action| {
        km.bindings(a).iter().any(
            |b| matches!(b, Binding::Key(c) if c.key == Key::S && !c.ctrl && !c.shift && !c.alt),
        )
    };
    assert!(s(Action::CommandBox) && s(Action::SketchCommandBox));
    assert!(km.bindings(Action::ShowShortcuts).is_empty());
    assert!(km.bindings(Action::SketchShowShortcuts).is_empty());

    // In der App: S öffnet am Zeiger, S bei leerem Feld schließt.
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    let bx = rig.st().command_box.clone().expect("Box offen");
    assert_eq!(bx.area, Area::Model);
    assert_eq!(bx.query, "", "das „s“ landet nicht im Feld");
    assert_eq!(bx.pos, Some(POINTER));
    rig.press_s();
    assert!(rig.st().command_box.is_none(), "S bei leerem Feld schließt");
    // In der Skizze die Box der Skizze.
    let mut rig = Rig::new(sketch_open_ws());
    rig.press_s();
    assert_eq!(
        rig.st().command_box.as_ref().map(|b| b.area),
        Some(Area::Sketch)
    );

    // Eigene Belegung von S (Übersicht der Tastenkürzel) bleibt: S öffnet die Übersicht.
    let mut o = std::collections::BTreeMap::new();
    o.insert(
        Action::ShowShortcuts.id().to_string(),
        vec!["S".to_string()],
    );
    let mut w = model_ws();
    w.config.keys = o.clone();
    let (km, _) = Keymap::from_overrides(&o);
    assert!(km.bindings(Action::CommandBox).is_empty());
    w.keymap = km;
    let mut rig = Rig::new(w);
    rig.press_s();
    assert!(rig.st().command_box.is_none());
    assert!(rig.app.overview_mut().open, "Übersicht offen");
}

#[test]
fn config_without_pins_written_unchanged() {
    let root = common::temp_root("planora-command-box-config");
    let path = root.join("config.json");
    let cfg = Config {
        favorites: vec![root.join("Fav")],
        panel_transparency: 20,
        ..Config::default()
    };
    cfg.save_to(&path).unwrap();
    let before = std::fs::read(&path).unwrap();
    let text = String::from_utf8(before.clone()).unwrap();
    assert!(!text.contains("verknuepfungen"), "{text}");
    // Laden und Speichern: bytegleich.
    let mut loaded = Config::load_from(&path);
    loaded.save_to(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // Anheften und wieder lösen: auch.
    pin(&mut loaded, Area::Model, HitAction::App(Action::CreateBox));
    loaded.save_to(&path).unwrap();
    let pinned = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
    assert!(pinned.contains("\"verknuepfungen_modell\""), "{pinned}");
    unpin(&mut loaded, Area::Model, HitAction::App(Action::CreateBox));
    loaded.save_to(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

// ---- In der App -----------------------------------------------------------------------------

const POINTER: Pos2 = Pos2::new(700.0, 500.0);

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        de();
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
        };
        rig.frame(vec![Event::PointerMoved(POINTER)]);
        rig.settle();
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn press(&mut self, k: Key) {
        self.frame(vec![key(k)]);
        self.settle();
    }

    /// S wie von egui: Taste und Text.
    fn press_s(&mut self) {
        self.frame(vec![key(Key::S), Event::Text("s".into())]);
        self.settle();
    }

    fn type_text(&mut self, t: &str) {
        self.frame(vec![Event::Text(t.into())]);
        self.settle();
    }

    fn query(&mut self) -> Option<(String, usize)> {
        self.st()
            .command_box
            .as_ref()
            .map(|b| (b.query.clone(), b.selected))
    }
}

#[test]
fn typing_arrows_and_enter_run_the_hit() {
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    rig.type_text("ebene");
    assert_eq!(rig.query(), Some(("ebene".into(), 0)));
    rig.press(Key::ArrowDown);
    rig.press(Key::ArrowDown);
    assert_eq!(rig.query(), Some(("ebene".into(), 2)));
    rig.press(Key::ArrowUp);
    assert_eq!(rig.query(), Some(("ebene".into(), 1)));
    // Neuer Text wählt wieder den obersten Treffer.
    rig.type_text("n");
    assert_eq!(rig.query(), Some(("ebenen".into(), 0)));
    rig.press(Key::Escape);
    assert!(rig.st().command_box.is_none(), "Esc schließt");
    assert!(rig.tab().dialog.is_none(), "Esc hinterlässt nichts");

    // Enter führt den obersten Treffer aus wie das Menü: Extrudieren nimmt die letzte Skizze.
    let steps = rig.tab().history().undo_len();
    rig.press_s();
    rig.type_text("extru");
    rig.press(Key::Enter);
    assert!(rig.st().command_box.is_none());
    assert!(rig.tab().dialog.is_some(), "Fenster „Extrudieren“ offen");
    assert_eq!(
        rig.tab().history().undo_len(),
        steps,
        "die Box selbst ist kein Schritt"
    );
}

#[test]
fn running_command_blocks_but_idle_sketch_tool_does_not() {
    // Ein offenes Befehlsfenster: die Aktion ist grau mit Grund und öffnet nichts.
    let mut rig = Rig::new(model_ws());
    commands::run_action_from(rig.app.ws_mut(), Action::CreateBox, Origin::Menu);
    rig.settle();
    assert!(rig.st().running_command().is_some());
    de();
    let why = availability(rig.app.ws_mut(), Action::CommandBox).unwrap_err();
    assert_eq!(why, "Erst den laufenden Befehl beenden");
    commands::run_action_from(rig.app.ws_mut(), Action::CommandBox, Origin::Menu);
    assert!(rig.st().command_box.is_none());

    // Ein Navigationswerkzeug beginnt: Es schließt die Box, S öffnet sie nicht wieder.
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    assert!(rig.st().command_box.is_some());
    commands::run_action_from(rig.app.ws_mut(), Action::ViewPanTool, Origin::Menu);
    rig.settle();
    assert!(rig.st().nav_tool.is_some());
    assert!(rig.st().command_box.is_none(), "laufender Befehl schließt");
    rig.press_s();
    assert!(rig.st().command_box.is_none());

    // Linie ohne begonnene Form: die Box geht auf (wie in Fusion) und läuft nicht als Befehl.
    let mut rig = Rig::new(sketch_open_ws());
    commands::run_action_from(rig.app.ws_mut(), Action::SketchLine, Origin::Menu);
    rig.settle();
    let running = rig.st().running_command();
    assert!(running.is_some());
    assert_eq!(
        availability(rig.app.ws_mut(), Action::SketchCommandBox),
        Ok(())
    );
    rig.press_s();
    assert!(rig.st().command_box.is_some());
    assert_eq!(
        rig.st().running_command(),
        running,
        "die Box ist kein Befehl"
    );
}

#[test]
fn tab_switch_and_click_outside_close() {
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    assert!(rig.st().command_box.is_some());
    // Klick in die Box schließt nicht, daneben schon.
    let inside = POINTER + vec2(20.0, 10.0);
    rig.frame(vec![Event::PointerMoved(inside), button(inside, true)]);
    rig.frame(vec![button(inside, false)]);
    rig.settle();
    assert!(rig.st().command_box.is_some(), "Klick in die Box");
    let outside = Pos2::new(100.0, 900.0);
    rig.frame(vec![Event::PointerMoved(outside), button(outside, true)]);
    rig.frame(vec![button(outside, false)]);
    rig.settle();
    assert!(rig.st().command_box.is_none(), "Klick daneben schließt");

    // Tabwechsel schließt.
    rig.frame(vec![Event::PointerMoved(POINTER)]);
    rig.press_s();
    assert!(rig.st().command_box.is_some());
    rig.app.ws_mut().new_tab();
    rig.settle();
    rig.app.ws_mut().activate(0);
    rig.settle();
    assert!(rig.st().command_box.is_none(), "Tabwechsel schließt");
}
