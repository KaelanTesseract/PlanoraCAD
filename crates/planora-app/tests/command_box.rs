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
    // Seit der Objektsichtbarkeit (TP 7 E3) füllen deren Einträge die zwölf Plätze vor
    // „Skizzenebene neu festlegen“ (nach Name); ein Teilwort-Treffer bleibt ein Teilwort-Treffer.
    let sub = index(&hits, "Objektsichtbarkeit: Konstruktionsebenen");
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
    // Die Skizzenbox findet „Skizze fertig stellen“ über Anfangsstücke der Wörter, ohne Rücksicht
    // auf die Schreibung.
    let hits = search("SKIZZE fert", Area::Sketch, &w);
    assert_eq!(
        hits.first().map(|h| h.label.as_str()),
        Some("Skizze fertig stellen")
    );
    assert_eq!(hits[0].action, HitAction::App(Action::FinishSketch));
    // Im Modell: „Skizze erstellen“.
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

/// Das Fenster heißt wie in Fusion „Kombinieren“, die Befehle heißen nach dem Vorgang.
#[test]
fn search_combine_finds_the_three_operations() {
    de();
    let w = model_ws();
    let combine = [
        HitAction::App(Action::BooleanUnion),
        HitAction::App(Action::BooleanSubtract),
        HitAction::App(Action::BooleanIntersect),
    ];
    let hits = search("Kombinieren", Area::Model, &w);
    assert!(
        combine.iter().all(|c| hits.iter().any(|h| h.action == *c)),
        "{hits:?}"
    );
    let en = planora_i18n::with_lang(&planora_i18n::english(), || {
        search("combine", Area::Model, &w)
    });
    assert!(
        combine.iter().all(|c| en.iter().any(|h| h.action == *c)),
        "{en:?}"
    );
}

/// „Flächen verschieben“ ist in Fusion wie hier eine Wahl im Fenster „Verschieben/Kopieren“.
#[test]
fn search_move_faces_finds_the_move_command() {
    de();
    let w = model_ws();
    let found = |hits: Vec<planora_app::command_box::Hit>| {
        hits.iter()
            .any(|h| h.action == HitAction::App(Action::MoveCopy))
    };
    assert!(found(search("Flächen verschieben", Area::Model, &w)));
    let en = planora_i18n::with_lang(&planora_i18n::english(), || {
        search("move faces", Area::Model, &w)
    });
    assert!(found(en));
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
        self.frame_seen(events);
    }

    /// Ein Bild; liefert die gezeichneten Texte mit Lage.
    fn frame_seen(&mut self, events: Vec<Event>) -> Vec<common::Seen> {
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
        let seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
        seen
    }

    /// Lage des Texts `text` im jetzigen Bild (die letzte Fundstelle: Box und Menüs liegen oben).
    fn find(&mut self, text: &str) -> Rect {
        let seen = self.frame_seen(vec![]);
        seen.iter()
            .rev()
            .find(|s| s.text == text)
            .map(|s| s.rect)
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", common::join(&seen)))
    }

    /// Klick mit `button` bei `pos` (Bewegen, Drücken, Loslassen), danach drei leere Bilder.
    fn click_with(&mut self, pos: Pos2, b: egui::PointerButton) {
        let ev = |pressed| Event::PointerButton {
            pos,
            button: b,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle();
    }

    fn click(&mut self, pos: Pos2) {
        self.click_with(pos, egui::PointerButton::Primary);
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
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

// ---- Fix-Runde 1: Tasten bei offener Box -------------------------------------------------------

#[test]
fn s_with_text_types_into_the_field() {
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    rig.type_text("Kreis");
    rig.press_s();
    assert_eq!(
        rig.query(),
        Some(("Kreiss".into(), 0)),
        "S bei gefülltem Feld tippt, die Box bleibt offen"
    );
}

#[test]
fn enter_on_grey_hit_does_nothing() {
    // Ohne Skizze ist Extrudieren grau.
    let mut rig = Rig::new(ws());
    rig.press_s();
    rig.type_text("extru");
    let steps = rig.steps();
    let hits = search("extru", Area::Model, rig.app.ws());
    assert!(hits[0].enabled.is_err(), "grau");
    rig.press(Key::Enter);
    assert_eq!(rig.query(), Some(("extru".into(), 0)), "Box bleibt offen");
    assert!(rig.tab().dialog.is_none(), "nichts ausgeführt");
    assert_eq!(rig.steps(), steps, "kein Schritt");
}

#[test]
fn single_keys_type_instead_of_running_commands() {
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    let steps = rig.steps();
    for (k, t) in [(Key::E, "e"), (Key::L, "l"), (Key::C, "c")] {
        rig.frame(vec![key(k), Event::Text(t.into())]);
        rig.settle();
    }
    assert_eq!(rig.query().map(|q| q.0), Some("elc".into()));
    assert!(rig.tab().dialog.is_none(), "E öffnet kein Extrudieren");
    assert!(rig.st().sketch_session.is_none());
    assert_eq!(rig.steps(), steps);
}

// ---- Fix-Runde 1: Anheften und Lösen über die Oberfläche ------------------------------------

/// Ein Workspace mit Körper und Skizze, dessen `config.json` schon geschrieben ist; dazu deren
/// Bytes.
fn ws_with_file() -> (Workspace, std::path::PathBuf, Vec<u8>) {
    let w = model_ws();
    let path = w.config_path.clone();
    w.config.save_to(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    (w, path, bytes)
}

fn model_list(path: &std::path::Path) -> Option<Vec<String>> {
    Config::load_from(path).verknuepfungen_modell
}

#[test]
fn right_click_on_symbol_unpins() {
    let (w, path, _) = ws_with_file();
    let mut rig = Rig::new(w);
    rig.press_s();
    // Die Symbolreihe liegt zwischen Titel und Suchfeld; das erste Symbol ist Extrudieren.
    let title = rig.find("Konstruktion-Verknüpfungen");
    let field = rig.find("Suchen");
    let y = (title.bottom() + field.center().y - 13.0) / 2.0;
    let first = Pos2::new(title.left() + 12.0, y);
    rig.click_with(first, egui::PointerButton::Secondary);
    let item = rig.find("Von Verknüpfungen lösen");
    rig.click(item.center());
    assert!(rig.st().command_box.is_some(), "die Box bleibt offen");
    assert_eq!(
        pins(&rig.app.ws().config, Area::Model),
        [HitAction::App(Action::Fillet)]
    );
    assert_eq!(
        model_list(&path),
        Some(vec![Action::Fillet.id().to_string()])
    );
}

#[test]
fn arrow_at_hit_pins_and_unpins() {
    let (w, path, before) = ws_with_file();
    let mut rig = Rig::new(w);
    rig.press_s();
    rig.type_text("quader");
    // Pfeil rechts an der Zeile „Quader“ (Zeile 300 px breit, Name 28 px nach ihrem Anfang).
    let arrow = |rig: &mut Rig| {
        let label = rig.find("Quader");
        Pos2::new(label.left() - 28.0 + 300.0 - 11.0, label.center().y)
    };
    let at = arrow(&mut rig);
    rig.click(at);
    let item = rig.find("An Verknüpfungen anheften");
    rig.click(item.center());
    assert!(rig.st().command_box.is_some(), "die Box bleibt offen");
    let pinned = vec![
        Action::ExtrudeSketch.id().to_string(),
        Action::Fillet.id().to_string(),
        Action::CreateBox.id().to_string(),
    ];
    assert_eq!(model_list(&path), Some(pinned));
    assert!(rig.tab().dialog.is_none(), "Anheften führt nichts aus");

    // Erneut über den Pfeil lösen: zurück zur Vorgabe, die Datei wieder bytegleich.
    let at = arrow(&mut rig);
    rig.click(at);
    let item = rig.find("Von Verknüpfungen lösen");
    rig.click(item.center());
    assert!(rig.app.ws().config.verknuepfungen_modell.is_none());
    assert_eq!(model_list(&path), None);
    assert_eq!(std::fs::read(&path).unwrap(), before, "bytegleich");
}

/// Handtest Befund 6: Ein langer Treffer macht die Box breiter (bis `BOX_W_MAX`) und bleibt in
/// ihrem Rand; was dann nicht passt, endet mit „…“.
#[test]
fn long_hits_widen_the_box_and_stay_inside() {
    use planora_app::command_box::{BOX_W, BOX_W_MAX, elided};
    let mut rig = Rig::new(model_ws());
    rig.press_s();
    rig.type_text("Namen der Konstruktionsebenen");
    let label = "Objektsichtbarkeit: Namen der Konstruktionsebenen";
    let hit = rig.find(label);
    let bx = rig
        .st()
        .command_box
        .as_ref()
        .and_then(|b| b.rect())
        .expect("Box offen");
    assert!(bx.width() > BOX_W, "breiter als die Vorgabe: {bx:?}");
    assert!(
        bx.width() <= BOX_W_MAX + 40.0,
        "nicht beliebig breit: {bx:?}"
    );
    assert!(bx.contains_rect(hit), "Treffer {hit:?} in der Box {bx:?}");

    // Über der größten Breite: eine Zeile mit „…“, nicht breiter als erlaubt.
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut seen = None;
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let g = elided(
            ui,
            label,
            egui::FontId::proportional(14.0),
            egui::Color32::WHITE,
            120.0,
        );
        seen = Some((g.elided, g.size().x, g.rows.len()));
    });
    out.drop_without_applying_deltas();
    let (cut, w, rows) = seen.unwrap();
    assert!(cut, "gekürzt");
    assert!(w <= 120.0 + 0.5, "Breite {w}");
    assert_eq!(rows, 1);
}
