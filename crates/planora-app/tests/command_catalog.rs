//! Der Befehlskatalog (TP 8 E3, Spec §4): jede Aktion hat einen Eintrag oder steht mit Grund in
//! der Ausnahmeliste; `availability` nennt den Grund eines grauen Befehls in beiden Sprachen;
//! das Menü gilt für Extrusion, die Taste bleibt strenger.

mod common;

use planora_app::command_catalog::{NOT_IN_CATALOG, availability, entry, searchable};
use planora_app::commands::{self, Origin};
use planora_app::keymap::{Action, Area, Binding, Keymap};
use planora_app::workspace::Workspace;
use planora_feature::{FeatureId, SketchPlane, StandardPlane};
use planora_math::DVec2;
use planora_project::config::Config;
use planora_project::library::Library;

fn ws() -> Workspace {
    let root = common::temp_root("planora-command-catalog");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

/// Ein Dokument mit einer fertigen Skizze (Rechteck), nichts gewählt.
fn sketch_ws() -> (Workspace, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.selected_feature = None;
    w.observe_history(false);
    (w, sk)
}

#[test]
fn every_action_is_in_catalog_or_listed() {
    for a in Action::ALL {
        let listed = NOT_IN_CATALOG.iter().any(|(x, _)| x == a);
        assert!(entry(*a).is_some() ^ listed, "{a:?}");
    }
    for (a, why) in NOT_IN_CATALOG {
        assert!(!why.is_empty(), "{a:?}: Grund fehlt");
    }
}

#[test]
fn every_grey_reason_has_de_and_en() {
    let w = ws();
    for lang in [planora_i18n::german(), planora_i18n::english()] {
        planora_i18n::with_lang(&lang, || {
            for a in Action::ALL {
                if let Err(t) = availability(&w, *a) {
                    assert!(
                        !t.is_empty() && !t.starts_with("catalog-"),
                        "{a:?} ({}): {t:?}",
                        lang.id()
                    );
                }
            }
        });
    }
}

#[test]
fn press_pull_is_grey_with_reason() {
    for a in [Action::PressPull, Action::Hole, Action::MoveCopy] {
        let why = availability(&ws(), a).expect_err("grau");
        assert!(!why.is_empty() && !why.starts_with("catalog-"), "{why}");
    }
    // In der Skizze ist „Verschieben/Kopieren“ die eigene Skizzenaktion.
    assert_eq!(
        entry(Action::SketchMoveCopy).unwrap().areas,
        &[Area::Sketch]
    );
    assert_eq!(entry(Action::MoveCopy).unwrap().areas, &[Area::Model]);
}

/// Befehle, deren Wirkung erst später kommt (Drücken/Ziehen in einem späteren Teilprojekt), sind
/// grau mit „noch nicht“ und tun nichts. „Anfangsknoten und Umgrenzung“ ist seit Task 13 frei
/// (`select_seed`), „In Fenster suchen“ seit Task 14 (`find_in`, ohne Auswahl grau mit eigenem
/// Grund).
#[test]
fn later_actions_are_grey_and_do_nothing() {
    assert_eq!(availability(&ws(), Action::SelectSeedBoundary), Ok(()));
    for a in [Action::PressPull, Action::Hole, Action::MoveCopy] {
        assert_eq!(
            availability(&ws(), a),
            Err(planora_i18n::t("catalog-not-yet")),
            "{a:?}"
        );
        let (mut w, _) = sketch_ws();
        let before = w.active_tab().state.document.features().len();
        commands::run_action_from(&mut w, a, Origin::Menu);
        assert_eq!(w.active_tab().state.document.features().len(), before);
    }
    for a in [
        Action::FindInBrowser,
        Action::FindInWindow,
        Action::FindInTimeline,
    ] {
        assert_ne!(
            availability(&ws(), a),
            Err(planora_i18n::t("catalog-not-yet")),
            "{a:?}"
        );
    }
}

#[test]
fn extrude_from_menu_uses_last_sketch_without_selection() {
    let (mut w, sk) = sketch_ws();
    assert_eq!(availability(&w, Action::ExtrudeSketch), Ok(()));
    commands::run_action_from(&mut w, Action::ExtrudeSketch, Origin::Menu);
    let tab = w.active_tab();
    assert!(tab.dialog.is_some(), "Extrusionsfenster offen");
    assert!(tab.state.message.is_none() && tab.state.info.is_none());
    let _ = sk;
}

#[test]
fn extrude_key_rule_unchanged() {
    let (mut w, _) = sketch_ws();
    commands::run_action_from(&mut w, Action::ExtrudeSketch, Origin::Key);
    let tab = w.active_tab();
    assert!(tab.dialog.is_none(), "kein Fenster mit der Taste");
    assert_eq!(
        tab.state.info.as_deref(),
        Some(commands::need_sketch().as_str())
    );
}

#[test]
fn availability_matches_menu_enabled() {
    let mut w = ws();
    assert!(availability(&w, Action::Undo).is_err());
    assert!(availability(&w, Action::Redo).is_err());
    assert_eq!(availability(&w, Action::Save), Ok(()));
    w.active_tab_mut().read_only = true;
    for a in [Action::Undo, Action::Redo, Action::Save] {
        assert!(availability(&w, a).is_err(), "{a:?} in alter Version");
    }
    assert!(availability(&w, Action::CreateBox).is_err());
    // Ansehen bleibt erlaubt.
    assert_eq!(availability(&w, Action::Measure), Ok(()));
}

#[test]
fn create_box_runs_like_the_menu() {
    let mut w = ws();
    assert_eq!(availability(&w, Action::CreateBox), Ok(()));
    commands::run_action_from(&mut w, Action::CreateBox, Origin::Menu);
    assert!(w.active_tab().dialog.is_some());
}

#[test]
fn command_box_takes_s_and_shortcuts_lose_it() {
    let km = Keymap::defaults();
    for (a, area) in [
        (Action::CommandBox, Area::Model),
        (Action::SketchCommandBox, Area::Sketch),
    ] {
        assert_eq!(a.area(), area);
        assert_eq!(a.default_bindings().len(), 1, "{a:?}");
        assert!(matches!(a.default_bindings()[0], Binding::Key(c) if c.key == egui::Key::S));
        assert_eq!(km.bindings(a).len(), 1);
    }
    for a in [Action::ShowShortcuts, Action::SketchShowShortcuts] {
        assert!(a.default_bindings().is_empty(), "{a:?}");
    }
}

#[test]
fn a_users_own_s_binding_stays() {
    // Wer S selbst belegt hat, behält es; die Befehlsbox verliert nur ihre Vorgabe.
    let mut o = std::collections::BTreeMap::new();
    o.insert(
        Action::ShowShortcuts.id().to_string(),
        vec!["S".to_string()],
    );
    let (km, _notes) = Keymap::from_overrides(&o);
    assert_eq!(km.bindings(Action::ShowShortcuts).len(), 1);
    assert!(km.bindings(Action::CommandBox).is_empty());
}

#[test]
fn searchable_lists_model_and_sketch_commands() {
    let model: Vec<Action> = searchable(Area::Model).collect();
    assert!(model.contains(&Action::ExtrudeSketch));
    assert!(model.contains(&Action::CreateBox));
    assert!(!model.contains(&Action::SketchLine));
    let sketch: Vec<Action> = searchable(Area::Sketch).collect();
    assert!(sketch.contains(&Action::SketchLine));
    assert!(!sketch.contains(&Action::ExtrudeSketch));
}

#[test]
fn every_catalog_entry_has_an_icon() {
    // `entry` liefert nur mit eigener Symbol-Zuordnung etwas: eine neue Aktion ohne Zuordnung
    // steht hier, statt still ein falsches Symbol zu bekommen.
    let missing: Vec<_> = Action::ALL
        .iter()
        .filter(|a| !NOT_IN_CATALOG.iter().any(|(x, _)| x == *a) && entry(**a).is_none())
        .collect();
    assert!(missing.is_empty(), "ohne Symbol: {missing:?}");
}

#[test]
fn move_copy_and_intersect_keep_the_fusion_names() {
    use planora_i18n::{english, german, with_lang};
    with_lang(&german(), || {
        assert_eq!(Action::MoveCopy.label(), "Verschieben/Kopieren");
        assert_eq!(Action::SketchMoveCopy.label(), "Verschieben/Kopieren");
        assert_eq!(Action::BooleanIntersect.label(), "Schneiden");
    });
    with_lang(&english(), || {
        assert_eq!(Action::MoveCopy.label(), "Move/Copy");
        assert_eq!(Action::BooleanIntersect.label(), "Intersect");
    });
}
