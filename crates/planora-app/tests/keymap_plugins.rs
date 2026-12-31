//! Plug-in-Befehle in der Tastenbelegung (Plug-ins Etappe 2, Task 5): vorgeschlagenes Kürzel nur,
//! wenn frei und ohne gespeicherte Belegung; Belegungen bleiben ohne das Plug-in erhalten;
//! Doppelbelegung über beide Arten; eine Taste löst den Befehl aus; die Einstellungen zeigen
//! eine Gruppe je Plug-in (1920 × 1080).

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::keymap::dispatch;
use planora_app::keymap::{Action, Area, Binding, KeyChord, Keymap, Target};
use planora_app::plugins::Plugins;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_project::config::Config;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SIZE: Vec2 = vec2(1920.0, 1080.0);
const HALLO: &str = "planora.beispiel-hallo";
const HALLO_CMD: &str = "planora.beispiel-hallo.hallo";
const CMD_A: &str = "firma.werkzeug.eins";
const CMD_B: &str = "firma.werkzeug.zwei";

fn chord(key: Key, ctrl: bool, shift: bool) -> Binding {
    Binding::Key(KeyChord {
        key,
        ctrl,
        shift,
        alt: false,
    })
}

fn ctrl(k: Key) -> Binding {
    chord(k, true, false)
}

fn ctrl_shift(k: Key) -> Binding {
    chord(k, true, true)
}

fn overrides(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.iter().map(|s| s.to_string()).collect()))
        .collect()
}

fn press(k: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers,
    }
}

const CTRL_SHIFT: Modifiers = Modifiers {
    alt: false,
    ctrl: true,
    shift: true,
    mac_cmd: false,
    command: true,
};

fn cmds(list: &[(&str, Option<Binding>)]) -> Vec<(String, Option<Binding>)> {
    list.iter().map(|(i, b)| (i.to_string(), *b)).collect()
}

// ---- Vorschlag -------------------------------------------------------------------------------

#[test]
fn suggested_key_only_if_free() {
    // Frei: das Kürzel gilt.
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::K)))]));
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    // Ohne gespeicherte Abweichung steht nichts in der Konfiguration (es ist die Vorgabe).
    assert!(km.to_overrides().is_empty(), "{:?}", km.to_overrides());

    // Von einer Aktion belegt (Strg+S = Speichern): kein Kürzel, die Aktion behält es.
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl(Key::S)))]));
    assert!(km.plugin_bindings(CMD_A).is_empty());
    assert!(km.bindings(Action::Save).contains(&ctrl(Key::S)));
    assert!(km.to_overrides().is_empty());

    // Von einem anderen Plug-in-Befehl belegt: der erste behält es.
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&cmds(&[
        (CMD_A, Some(ctrl_shift(Key::K))),
        (CMD_B, Some(ctrl_shift(Key::K))),
    ]));
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert!(km.plugin_bindings(CMD_B).is_empty());

    // Eine gespeicherte Belegung geht dem Vorschlag vor; „ohne Belegung“ (leere Liste) auch.
    let (mut km, notes) =
        Keymap::from_overrides(&overrides(&[(CMD_A, &["Strg+Umschalt+L"]), (CMD_B, &[])]));
    assert!(notes.is_empty(), "{notes:?}");
    km.set_plugin_commands(&cmds(&[
        (CMD_A, Some(ctrl_shift(Key::K))),
        (CMD_B, Some(ctrl_shift(Key::M))),
    ]));
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::L)]);
    assert!(km.plugin_bindings(CMD_B).is_empty());
}

#[test]
fn unusable_suggestions_are_ignored() {
    assert_eq!(
        Keymap::suggested_binding("Strg+Umschalt+K", false),
        Some(ctrl_shift(Key::K))
    );
    // Nicht lesbar, nur Maus oder Umschalttaste, oder eine feste Taste der Ansichten.
    for bad in [
        "",
        "Quatsch",
        "Strg+Strg+K",
        "Strg allein",
        "Tab",
        "Entf",
        "Eingabe",
        "Mausrad",
    ] {
        assert_eq!(Keymap::suggested_binding(bad, false), None, "„{bad}“");
    }
}

// ---- Erhalten ohne Plug-in -------------------------------------------------------------------

#[test]
fn binding_persists_without_plugin() {
    let stored = overrides(&[
        (CMD_A, &["Strg+Umschalt+K"]),
        ("datei.neu", &["Strg+Umschalt+N"]),
    ]);
    let (mut km, notes) = Keymap::from_overrides(&stored);
    // Plug-in-Ids sind keine „unbekannten Aktionen“.
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert!(!km.is_plugin_registered(CMD_A));
    // Plug-in fehlt oder läuft nicht: die Belegung bleibt in der Konfiguration.
    km.set_plugin_commands(&[]);
    assert_eq!(km.to_overrides(), stored);

    // Läuft es später, gilt sie weiter; auch nach dem Ausfall bleibt sie stehen.
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::J)))]));
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert_eq!(km.to_overrides(), stored);
    km.set_plugin_commands(&[]);
    assert_eq!(km.to_overrides(), stored);

    // Auch die ausdrückliche Leere eines fehlenden Plug-ins bleibt.
    let stored = overrides(&[(CMD_B, &[])]);
    let (mut km, _) = Keymap::from_overrides(&stored);
    km.set_plugin_commands(&[]);
    assert_eq!(km.to_overrides(), stored);
}

#[test]
fn changed_plugin_binding_is_written_and_reset_to_suggestion() {
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::K)))]));
    let id = Target::Plugin(CMD_A.to_string());
    km.swap_target(&id, 0, ctrl_shift(Key::L));
    assert_eq!(
        km.to_overrides(),
        overrides(&[(CMD_A, &["Strg+Umschalt+L"])])
    );
    assert!(!km.plugin_is_default(CMD_A));
    km.reset_plugin(CMD_A);
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert!(km.to_overrides().is_empty());
    // Entfernen: ausdrücklich ohne Belegung, bleibt gespeichert.
    km.remove_plugin(CMD_A, 0);
    assert_eq!(km.to_overrides(), overrides(&[(CMD_A, &[])]));
    // Alles zurücksetzen bringt den Vorschlag zurück.
    km.reset_all();
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert!(km.to_overrides().is_empty());
}

// ---- Doppelbelegung --------------------------------------------------------------------------

#[test]
fn conflict_builtin_vs_plugin() {
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::K))), (CMD_B, None)]));
    let a = Target::Plugin(CMD_A.to_string());
    let b = Target::Plugin(CMD_B.to_string());
    // Plug-in-Befehl gegen Aktion.
    assert_eq!(
        km.conflict_target(&b, &ctrl(Key::S)),
        Some(Target::Builtin(Action::Save))
    );
    // Aktion gegen Plug-in-Befehl.
    assert_eq!(
        km.conflict_target(&Target::Builtin(Action::Save), &ctrl_shift(Key::K)),
        Some(a.clone())
    );
    // Plug-in-Befehl gegen Plug-in-Befehl, die eigene Belegung zählt nicht.
    assert_eq!(km.conflict_target(&b, &ctrl_shift(Key::K)), Some(a.clone()));
    assert_eq!(km.conflict_target(&a, &ctrl_shift(Key::K)), None);
    assert_eq!(km.conflict_target(&b, &ctrl_shift(Key::U)), None);

    // Tauschen nimmt sie dem anderen weg, bei Aktion wie bei Plug-in.
    let mut t = km.clone();
    t.swap_target(&b, 0, ctrl(Key::S));
    assert_eq!(t.plugin_bindings(CMD_B), [ctrl(Key::S)]);
    assert!(!t.bindings(Action::Save).contains(&ctrl(Key::S)));
    let mut t = km.clone();
    t.swap(Action::Save, 0, ctrl_shift(Key::K));
    assert!(t.plugin_bindings(CMD_A).is_empty());
    assert_eq!(t.bindings(Action::Save), [ctrl_shift(Key::K)]);
    // Zurücksetzen einer Aktion nimmt dem Plug-in die Voreinstellung weg, nicht umgekehrt.
    let mut t = km.clone();
    t.swap_target(&a, 0, ctrl(Key::S));
    t.reset(Action::Save);
    assert!(t.plugin_bindings(CMD_A).is_empty());
    assert_eq!(t.bindings(Action::Save), [ctrl(Key::S)]);
    // Eine Taste gehört nach jeder Änderung höchstens einem Ziel.
    for &x in Action::ALL {
        for bd in t.bindings(x) {
            assert_eq!(t.conflict_target(&Target::Builtin(x), bd), None, "{x:?}");
        }
    }
}

#[test]
fn hand_edited_tie_goes_to_the_builtin_and_is_reported() {
    let (km, notes) = Keymap::from_overrides(&overrides(&[
        (CMD_A, &["Strg+S"]),
        (CMD_B, &["Strg+Umschalt+K", "Tab"]),
    ]));
    assert!(km.plugin_bindings(CMD_A).is_empty());
    assert!(km.bindings(Action::Save).contains(&ctrl(Key::S)));
    // Strg+S (belegt) und Tab (fest) werden gemeldet, Strg+Umschalt+K bleibt.
    assert_eq!(km.plugin_bindings(CMD_B), [ctrl_shift(Key::K)]);
    let all = notes.join("\n");
    assert_eq!(notes.len(), 2, "{all}");
    assert!(all.contains(CMD_A) && all.contains("Strg+S"), "{all}");
    assert!(all.contains(CMD_B), "{all}");
    // Zwei Plug-ins mit derselben Taste in der Datei: das erste (nach Id) behält sie.
    let (km, notes) = Keymap::from_overrides(&overrides(&[
        (CMD_A, &["Strg+Umschalt+K"]),
        (CMD_B, &["Strg+Umschalt+K"]),
    ]));
    // Ob zwei Befehle sich stören, hängt von ihren Arbeitsbereichen ab: erst die Anmeldung löst es.
    assert!(notes.is_empty(), "{notes:?}");
    let mut km = km;
    km.set_plugin_commands(&cmds(&[(CMD_A, None), (CMD_B, None)]));
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert!(km.plugin_bindings(CMD_B).is_empty());
}

// ---- Auslösen --------------------------------------------------------------------------------

#[test]
fn key_runs_plugin_command() {
    let mut km = Keymap::defaults();
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::K)))]));
    let k = KeyChord {
        key: Key::K,
        ctrl: true,
        shift: true,
        alt: false,
    };
    assert_eq!(
        km.target_for_key(Area::Model, None, &k),
        Some(Target::Plugin(CMD_A.to_string()))
    );
    // Ein Bild: die Taste löst den Befehl aus und wird verbraucht.
    let other = press(Key::F9, Modifiers::NONE);
    let mut events = vec![press(Key::K, CTRL_SHIFT), other.clone()];
    let out = dispatch::pressed_plugin_in(&mut events, false, &km, None);
    assert_eq!(out, [CMD_A.to_string()]);
    assert_eq!(events, [other]);
    // Jede Taste höchstens einmal je Bild, auch mit Wiederholungen.
    let mut events = vec![press(Key::K, CTRL_SHIFT), press(Key::K, CTRL_SHIFT)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut events, false, &km, None).len(),
        1
    );

    // Die Aktionen gehen vor: ihre Tasten löst der Befehlsweg nicht aus und verbraucht sie nicht.
    let mut events = vec![press(Key::S, Modifiers::COMMAND)];
    assert!(dispatch::pressed_plugin_in(&mut events, false, &km, None).is_empty());
    assert_eq!(events.len(), 1);

    // Fehlt das Plug-in (Belegung nur gespeichert): nichts läuft, die Taste bleibt unverbraucht.
    let (mut gone, _) = Keymap::from_overrides(&overrides(&[(CMD_A, &["Strg+Umschalt+K"])]));
    gone.set_plugin_commands(&[]);
    let mut events = vec![press(Key::K, CTRL_SHIFT)];
    assert!(dispatch::pressed_plugin_in(&mut events, false, &gone, None).is_empty());
    assert_eq!(events.len(), 1);
    assert_eq!(gone.target_for_key(Area::Model, None, &k), None);
}

// ---- Arbeitsbereiche (Plug-ins Etappe 3, Task 10) --------------------------------------------

fn key_r() -> Binding {
    chord(Key::R, false, false)
}

fn scoped(
    list: &[(&str, Option<&str>, Option<&str>)],
) -> Vec<(String, Option<String>, Option<String>)> {
    list.iter()
        .map(|(i, s, w)| (i.to_string(), s.map(str::to_string), w.map(str::to_string)))
        .collect()
}

#[test]
fn scoped_commands_share_keys() {
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[
        ("p.a1", Some("R"), Some("p/a")),
        ("p.b1", Some("R"), Some("p/b")),
    ]));
    assert_eq!(km.plugin_bindings("p.a1"), &[key_r()]);
    assert_eq!(km.plugin_bindings("p.b1"), &[key_r()]);
    assert_eq!(km.plugin_scope("p.a1"), Some("p/a"));
    assert_eq!(km.plugin_scope("p.b1"), Some("p/b"));
}

#[test]
fn global_vs_scoped_conflicts() {
    // Ein Befehl ohne Arbeitsbereich stört jeden mit; nur einer bekommt R, der spätere (nach Id)
    // verliert seinen Vorschlag.
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[
        ("p.a1", Some("R"), Some("p/a")),
        ("p.g", Some("R"), None),
    ]));
    assert_eq!(km.plugin_bindings("p.a1"), &[key_r()]);
    assert!(km.plugin_bindings("p.g").is_empty());
    // Zwei im selben Arbeitsbereich stören sich ebenso.
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[
        ("p.a1", Some("R"), Some("p/a")),
        ("p.a2", Some("R"), Some("p/a")),
    ]));
    assert_eq!(km.plugin_bindings("p.a1"), &[key_r()]);
    assert!(km.plugin_bindings("p.a2").is_empty());
}

#[test]
fn scoped_command_ignores_sketch_keys() {
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[("p.a1", None, Some("p/a"))]));
    let who = Target::Plugin("p.a1".into());
    // R ist in der Skizze „Rechteck“ (Bereich Skizze): stört im Arbeitsbereich nicht.
    assert_eq!(km.conflict_target(&who, &key_r()), None);
    // Strg+S (Speichern, überall) und F6 (Fläche) stören.
    assert!(km.conflict_target(&who, &ctrl(Key::S)).is_some());
    assert_eq!(
        km.conflict_target(&who, &chord(Key::F6, false, false)),
        Some(Target::Builtin(Action::CanvasFit))
    );
    // Ein Befehl ohne Arbeitsbereich stört die Skizze weiterhin.
    km.sync_plugin_commands(&scoped(&[("p.g", None, None)]));
    let global = Target::Plugin("p.g".into());
    assert!(matches!(
        km.conflict_target(&global, &key_r()),
        Some(Target::Builtin(_))
    ));
    // Umgekehrt stört ein Befehl mit Arbeitsbereich eine Aktion der Skizze nicht, einer ohne schon.
    km.sync_plugin_commands(&scoped(&[
        ("p.a1", Some("R"), Some("p/a")),
        ("p.g", None, None),
    ]));
    let rect = Action::ALL
        .iter()
        .copied()
        .find(|a| a.area() == Area::Sketch && km.bindings(*a).contains(&key_r()))
        .expect("R gehört in der Skizze einer Aktion");
    assert_eq!(km.plugin_bindings("p.a1"), &[key_r()]);
    assert_eq!(km.conflict_target(&Target::Builtin(rect), &key_r()), None);
}

#[test]
fn delete_and_enter_only_for_scoped_commands() {
    let del = chord(Key::Delete, false, false);
    let enter = chord(Key::Enter, false, false);
    // Im Arbeitsbereich eines Plug-ins ist nie eine Skizze offen: Entf und Eingabe gehen dort.
    assert_eq!(Keymap::suggested_binding("Entf", true), Some(del));
    assert_eq!(Keymap::suggested_binding("Entf", false), None);
    assert!(Keymap::plugin_fixed_text(&del, true).is_none());
    assert!(Keymap::plugin_fixed_text(&enter, true).is_none());
    assert!(Keymap::plugin_fixed_text(&del, false).is_some());
    assert!(Keymap::plugin_fixed_text(&enter, false).is_some());
    // Tab und die Pfeile der Verlaufsleiste bleiben für alle fest.
    assert!(Keymap::plugin_fixed_text(&chord(Key::Tab, false, false), true).is_some());
    assert!(Keymap::plugin_fixed_text(&chord(Key::ArrowLeft, false, false), true).is_some());
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[("p.x.a1", Some("Entf"), Some("p/a"))]));
    assert_eq!(km.plugin_bindings("p.x.a1"), &[del]);
    let mut ev = vec![press(Key::Delete, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, Some("p/a")),
        ["p.x.a1".to_string()]
    );
    // Gespeichert und neu geladen bleibt Entf beim Befehl mit Arbeitsbereich.
    let (mut km, notes) = Keymap::from_overrides(&km.to_overrides());
    assert!(notes.is_empty(), "{notes:?}");
    km.sync_plugin_commands(&scoped(&[("p.x.a1", Some("Entf"), Some("p/a"))]));
    assert_eq!(km.plugin_bindings("p.x.a1"), &[del]);
    // Ein Befehl ohne Arbeitsbereich bekommt Entf weder vorgeschlagen noch aus der Datei.
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[("p.x.g", Some("Entf"), None)]));
    assert!(km.plugin_bindings("p.x.g").is_empty());
    let stored = overrides(&[("p.x.g", &["Entf"])]);
    let (mut km, _) = Keymap::from_overrides(&stored);
    km.sync_plugin_commands(&scoped(&[("p.x.g", None, None)]));
    assert!(km.plugin_bindings("p.x.g").is_empty());
}

#[test]
fn stored_scoped_bindings_survive_restart_and_reset() {
    let two = scoped(&[("p.x.a1", None, Some("p/a")), ("p.x.b1", None, Some("p/b"))]);
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&two);
    km.set_plugin("p.x.a1", 0, key_r()).unwrap();
    km.set_plugin("p.x.b1", 0, key_r()).unwrap();
    // Neustart: gespeichert, geladen (ohne Plug-ins), angemeldet.
    let stored = km.to_overrides();
    let (mut km, notes) = Keymap::from_overrides(&stored);
    assert!(notes.is_empty(), "{notes:?}");
    // Ohne Plug-in nimmt eine Aktion der Skizze mit R (Tausch, Rücksetzen) die Taste nicht weg.
    let rect = Action::ALL
        .iter()
        .copied()
        .find(|a| a.area() == Area::Sketch && km.bindings(*a).contains(&key_r()))
        .unwrap();
    km.swap(rect, 0, key_r());
    assert_eq!(km.plugin_bindings("p.x.a1"), &[key_r()]);
    km.reset(rect);
    assert_eq!(km.plugin_bindings("p.x.b1"), &[key_r()]);
    km.sync_plugin_commands(&two);
    assert_eq!(km.plugin_bindings("p.x.a1"), &[key_r()]);
    assert_eq!(km.plugin_bindings("p.x.b1"), &[key_r()]);
    // Auch „Alle zurücksetzen“ behält die Arbeitsbereiche.
    km.reset_all();
    assert_eq!(km.plugin_scope("p.x.a1"), Some("p/a"));
    assert_eq!(km.plugin_scope("p.x.b1"), Some("p/b"));
    km.set_plugin("p.x.a1", 0, key_r()).unwrap();
    km.set_plugin("p.x.b1", 0, key_r()).unwrap();
    let mut ev = vec![press(Key::R, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, Some("p/b")),
        ["p.x.b1".to_string()]
    );
}

/// Schlusswelle (Ledger L97): Verliert eine gespeicherte Belegung bei der Anmeldung eine
/// Doppelbelegung, ruht sie nur: Hinweis mit Taste und Befehl, nicht wirksam, aber weiter in der
/// Konfiguration; fällt der andere Befehl weg, gilt sie wieder.
#[test]
fn conflicting_stored_binding_rests_and_returns() {
    let stored = overrides(&[("p.x.a0", &["R"]), ("p.x.a1", &["R"])]);
    let (mut km, notes) = Keymap::from_overrides(&stored);
    assert!(notes.is_empty(), "{notes:?}");
    let beide = scoped(&[("p.x.a0", None, Some("p/a")), ("p.x.a1", None, Some("p/a"))]);
    km.sync_plugin_commands(&beide);
    // Der Befehl mit der kleineren Id behält R; der andere ruht.
    assert_eq!(km.plugin_bindings("p.x.a0"), &[key_r()]);
    assert!(km.plugin_bindings("p.x.a1").is_empty());
    let mut ev = vec![press(Key::R, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, Some("p/a")),
        ["p.x.a0".to_string()]
    );
    let notes = km.parked_notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].contains('R') && notes[0].contains("p.x.a1") && notes[0].contains("p.x.a0"),
        "{notes:?}"
    );
    // Die Konfiguration behält die Belegung des Nutzers (auch nach Neustart).
    let out = km.to_overrides();
    assert_eq!(out.get("p.x.a1"), Some(&vec!["R".to_string()]));
    // Das andere Plug-in ist weg: R gilt wieder für p.x.a1, kein Hinweis mehr.
    km.sync_plugin_commands(&scoped(&[("p.x.a1", None, Some("p/a"))]));
    assert_eq!(km.plugin_bindings("p.x.a1"), &[key_r()]);
    assert!(km.parked_notes().is_empty());
    let mut ev = vec![press(Key::R, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, Some("p/a")),
        ["p.x.a1".to_string()]
    );
    // Gibt der Nutzer R ausdrücklich einer Aktion der Fläche, verlieren beide Befehle die Taste
    // für immer: die ruhende kehrt nicht zurück und steht nicht mehr in der Konfiguration.
    let (mut km, _) = Keymap::from_overrides(&stored);
    km.sync_plugin_commands(&beide);
    km.swap(Action::CanvasFit, 0, key_r());
    assert!(km.parked_notes().is_empty());
    km.sync_plugin_commands(&scoped(&[("p.x.a1", None, Some("p/a"))]));
    assert!(km.plugin_bindings("p.x.a1").is_empty());
    assert!(km.to_overrides().get("p.x.a1").is_none_or(Vec::is_empty));
}

#[test]
fn pressed_respects_scope() {
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[
        ("p.a1", Some("R"), Some("p/a")),
        ("p.b1", Some("R"), Some("p/b")),
    ]));
    let mut ev = vec![press(Key::R, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, Some("p/a")),
        ["p.a1".to_string()]
    );
    assert!(ev.is_empty());
    let mut ev = vec![press(Key::R, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, Some("p/b")),
        ["p.b1".to_string()]
    );
    // Außerhalb eines Arbeitsbereichs und in einem fremden löst R nichts aus und bleibt liegen.
    for scope in [None, Some("q/x")] {
        let mut ev = vec![press(Key::R, Modifiers::NONE)];
        assert!(dispatch::pressed_plugin_in(&mut ev, false, &km, scope).is_empty());
        assert_eq!(ev.len(), 1);
    }
}

#[test]
fn canvas_actions_bindable() {
    assert!(Action::ALL.contains(&Action::CanvasFit));
    assert_eq!(Action::CanvasFit.area(), Area::Canvas);
    assert_eq!(Action::CanvasToggleGridSnap.area(), Area::Canvas);
    assert_eq!(Area::Canvas.label(), "Zeichenfläche");
    // Befehle des Programms beenden ein Werkzeug, die Tasten der Fläche selbst nicht.
    assert!(Action::Save.ends_canvas_tool());
    assert!(!Action::CanvasFit.ends_canvas_tool());
    // F6 gehört der Fläche und löst dort die Aktion aus; im Modell seit TP 8 E2 dem Einpassen.
    let f6 = KeyChord {
        key: Key::F6,
        ctrl: false,
        shift: false,
        alt: false,
    };
    let km = Keymap::defaults();
    assert_eq!(
        km.action_for_key(Area::Canvas, &f6),
        Some(Action::CanvasFit)
    );
    assert_eq!(km.action_for_key(Area::Model, &f6), Some(Action::ViewFit));
    // Die Fläche stört sich mit „Überall“, nicht mit Modell, Skizze und Zeichnung.
    assert!(Keymap::areas_overlap(Area::Canvas, Area::All));
    assert!(!Keymap::areas_overlap(Area::Canvas, Area::Sketch));
    // Belegbar: die Aktion ohne Voreinstellung nimmt eine freie Taste an.
    let mut km = Keymap::defaults();
    assert!(matches!(
        km.set(Action::CanvasToggleGridSnap, 0, chord(Key::G, false, false)),
        planora_app::keymap::SetResult::Ok
    ));
    assert_eq!(
        km.action_for_key(
            Area::Canvas,
            &KeyChord {
                key: Key::G,
                ctrl: false,
                shift: false,
                alt: false
            }
        ),
        Some(Action::CanvasToggleGridSnap)
    );
}

#[test]
fn scoped_binding_swap_keeps_other_workspace() {
    // Belegt p.b1 die Taste R schon, nimmt der Tausch sie nur dem, der sich stört.
    let mut km = Keymap::defaults();
    km.sync_plugin_commands(&scoped(&[
        ("p.a1", None, Some("p/a")),
        ("p.b1", Some("R"), Some("p/b")),
        ("p.g", None, None),
    ]));
    km.swap_target(&Target::Plugin("p.a1".into()), 0, key_r());
    assert_eq!(km.plugin_bindings("p.a1"), &[key_r()]);
    assert_eq!(km.plugin_bindings("p.b1"), &[key_r()]);
    km.swap_target(&Target::Plugin("p.g".into()), 0, key_r());
    assert_eq!(km.plugin_bindings("p.g"), &[key_r()]);
    assert!(km.plugin_bindings("p.a1").is_empty());
    assert!(km.plugin_bindings("p.b1").is_empty());
}

// ---- Mit dem ganzen Programm -----------------------------------------------------------------

fn places(name: &str) -> Places {
    let root = common::temp_root(&format!("planora-keymap-plugins-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-hallo.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    p
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
    seen: Vec<common::Seen>,
}

impl Rig {
    fn new(name: &str, config: Config) -> Rig {
        let mut ws = Workspace::new(None, config);
        let cfg = common::temp_root(&format!("planora-keymap-plugins-cfg-{name}"));
        std::fs::create_dir_all(&cfg).unwrap();
        ws.config_path = cfg.join("config.json");
        ws.plugins = Plugins::new(places(name), &ws.config);
        ws.plugins.host.set_language("de");
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
            seen: Vec::new(),
        };
        let start = Instant::now();
        while !rig.running() {
            rig.frame(vec![], Modifiers::NONE);
            assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
            std::thread::sleep(Duration::from_millis(10));
        }
        rig.settle();
        rig
    }

    fn running(&mut self) -> bool {
        self.app
            .ws_mut()
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == HALLO && e.state == EntryState::Running)
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![], Modifiers::NONE);
        }
    }

    fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
        self.time += 1.0 / 60.0;
        let mut all = vec![Event::ModifiersChanged(modifiers)];
        all.extend(events);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events: all,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        self.seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }

    fn sees(&self, text: &str) -> bool {
        self.seen.iter().any(|s| s.text == text)
    }

    fn texts(&self) -> Vec<&str> {
        self.seen.iter().map(|s| s.text.as_str()).collect()
    }
}

#[test]
fn plugin_key_opens_the_dialog_of_the_command() {
    let config = Config {
        keys: overrides(&[(HALLO_CMD, &["Strg+Umschalt+H"])]),
        ..Config::default()
    };
    let mut r = Rig::new("taste", config);
    assert!(r.app.ws_mut().plugins.dialogs.is_empty());
    assert!(r.app.ws_mut().keymap.is_plugin_registered(HALLO_CMD));
    assert_eq!(
        r.app.ws_mut().keymap.plugin_bindings(HALLO_CMD),
        [ctrl_shift(Key::H)]
    );
    r.frame(vec![press(Key::H, CTRL_SHIFT)], CTRL_SHIFT);
    r.settle();
    assert!(
        r.app
            .ws_mut()
            .plugins
            .dialogs
            .iter()
            .any(|d| d.plugin == HALLO),
        "der Befehl lief nicht"
    );
}

#[test]
fn settings_group_per_plugin() {
    let config = Config {
        keys: overrides(&[
            (HALLO_CMD, &["Strg+Umschalt+H"]),
            (CMD_A, &["Strg+Umschalt+K"]),
        ]),
        ..Config::default()
    };
    let mut r = Rig::new("gruppe", config);
    // Einstellungen öffnen (wie die Tests der Tastenkürzel).
    r.app.windows_mut().2.open(false);
    r.settle();
    let ws = r.app.ws_mut();
    let name = ws.plugins.plugin_name(HALLO);
    let label = ws
        .plugins
        .host
        .commands()
        .into_iter()
        .find(|c| c.full_id == HALLO_CMD)
        .unwrap()
        .label;
    assert_ne!(name, HALLO, "der Anzeigename fehlt");
    // Die Gruppe trägt den Namen des Plug-ins, der Befehl seine übersetzte Beschriftung.
    r.app.windows_mut().2.keys_mut().filter = label.clone();
    r.settle();
    assert!(r.sees(&name), "{:?}", r.texts());
    assert!(r.sees(&label), "{:?}", r.texts());
    assert!(r.sees(&planora_app::keymap::text::binding_text(&ctrl_shift(
        Key::H
    ))));
    // Das Fenster passt auf den Bildschirm.
    let window = r.app.windows_mut().2.last_rect.unwrap();
    assert!(
        Rect::from_min_size(Pos2::ZERO, SIZE).contains_rect(window),
        "{window:?}"
    );
    // Ein Plug-in, das nicht läuft, aber gespeicherte Belegungen hat: die volle Id statt der
    // Beschriftung.
    r.app.windows_mut().2.keys_mut().filter = CMD_A.to_string();
    r.settle();
    assert!(r.sees(CMD_A), "{:?}", r.texts());
}

impl Rig {
    fn click_text(&mut self, text: &str) {
        let p = self
            .seen
            .iter()
            .find(|s| s.text == text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {:?}", self.texts()))
            .rect
            .center();
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(p)], Modifiers::NONE);
        self.frame(vec![button(true)], Modifiers::NONE);
        self.frame(vec![button(false)], Modifiers::NONE);
        self.settle();
    }
}

#[test]
fn settings_assign_plugin_key_with_conflict_and_swap() {
    use planora_app::keymap::settings_ui::{add, change, conflict_text_named, swap};
    let mut r = Rig::new("belegen", Config::default());
    r.app.windows_mut().2.open(false);
    r.settle();
    let label = r
        .app
        .ws_mut()
        .plugins
        .host
        .commands()
        .into_iter()
        .find(|c| c.full_id == HALLO_CMD)
        .unwrap()
        .label;
    r.app.windows_mut().2.keys_mut().filter = label.clone();
    r.settle();
    // Ohne Vorschlag und ohne gespeicherte Belegung: „Hinzufügen“, Taste drücken.
    r.click_text(&add());
    assert!(r.app.windows_mut().2.keys_mut().plugin_capturing.is_some());
    r.frame(vec![press(Key::J, CTRL_SHIFT)], CTRL_SHIFT);
    r.settle();
    assert_eq!(
        r.app.ws_mut().keymap.plugin_bindings(HALLO_CMD),
        [ctrl_shift(Key::J)]
    );
    // Gespeichert unter der vollen Id.
    let path = r.app.ws_mut().config_path.clone();
    assert_eq!(
        Config::load_from(&path).keys,
        overrides(&[(HALLO_CMD, &["Strg+Umschalt+J"])])
    );
    // Eine Taste einer Aktion: Rückfrage, Tauschen nimmt sie der Aktion weg.
    r.click_text(&change());
    r.frame(vec![press(Key::S, Modifiers::COMMAND)], Modifiers::COMMAND);
    r.settle();
    assert_eq!(
        r.app.ws_mut().keymap.plugin_bindings(HALLO_CMD),
        [ctrl_shift(Key::J)]
    );
    let want = conflict_text_named(&ctrl(Key::S), &Action::Save.label());
    assert!(r.sees(&want), "{:?}", r.texts());
    r.click_text(&swap());
    assert_eq!(
        r.app.ws_mut().keymap.plugin_bindings(HALLO_CMD),
        [ctrl(Key::S)]
    );
    assert!(r.app.ws_mut().keymap.bindings(Action::Save).is_empty());
}

/// Wächter: Eine Id mit mindestens zwei Punkten gilt als Plug-in-Befehl
/// (`<plug-in-id>.<befehl>`, die Plug-in-Id hat selbst mindestens einen Punkt). Damit eine
/// Belegung einer eingebauten Aktion nie als Plug-in-Befehl gelesen wird, hat jede eingebaute
/// Id genau einen Punkt.
#[test]
fn builtin_action_ids_have_exactly_one_dot() {
    for &a in Action::ALL {
        let id = a.id();
        assert_eq!(id.matches('.').count(), 1, "{id}");
        assert!(!Keymap::is_plugin_id(id), "{id}");
    }
    assert!(Keymap::is_plugin_id(HALLO_CMD));
    assert!(Keymap::is_plugin_id(CMD_A));
}

// ---- Restpunkte Task 12 -----------------------------------------------------------------------

/// E2-024: Die Tastenübersicht führt die Befehle laufender Plug-ins unter dem Namen des Plug-ins,
/// durchsuchbar wie die Aktionen; Befehle nicht laufender Plug-ins fehlen.
#[test]
fn overview_lists_plugin_commands() {
    let config = Config {
        keys: overrides(&[
            (HALLO_CMD, &["Strg+Umschalt+H"]),
            (CMD_A, &["Strg+Umschalt+K"]),
        ]),
        ..Config::default()
    };
    let mut r = Rig::new("uebersicht", config);
    let ws = r.app.ws_mut();
    let name = ws.plugins.plugin_name(HALLO);
    let label = ws
        .plugins
        .host
        .commands()
        .into_iter()
        .find(|c| c.full_id == HALLO_CMD)
        .unwrap()
        .label;
    r.app.overview_mut().open_focused();
    r.settle();
    // Gruppe mit Namen des Plug-ins, Befehl mit Beschriftung und seiner Taste.
    r.app.overview_mut().filter = name.clone();
    r.settle();
    assert!(r.sees(&name), "{:?}", r.texts());
    assert!(r.sees(&label), "{:?}", r.texts());
    let key = planora_app::keymap::text::binding_text(&ctrl_shift(Key::H));
    assert!(r.sees(&key), "{:?}", r.texts());
    // Suche nach der Beschriftung und nach der Taste findet ihn ebenso.
    for filter in [label.clone(), key.clone()] {
        r.app.overview_mut().filter = filter;
        r.settle();
        assert!(r.sees(&label), "{:?}", r.texts());
    }
    // Ein Befehl, dessen Plug-in nicht läuft, steht nicht in der Übersicht (er löst nichts aus).
    r.app.overview_mut().filter = CMD_A.to_string();
    r.settle();
    let nothing = planora_app::keymap::overview::nothing_found();
    assert!(r.sees(&nothing), "{:?}", r.texts());
    // Passt nichts, steht der Hinweis „nichts gefunden“ da.
    r.app.overview_mut().filter = "qqqqzzzz".to_string();
    r.settle();
    assert!(!r.sees(&label), "{:?}", r.texts());
    assert!(r.sees(&nothing), "{:?}", r.texts());
}

/// E2-025: Nicht angenommene Plug-in-Einträge der Konfiguration (ungültig, fest belegt, von einer
/// Aktion gehalten) bleiben roh erhalten und werden unverändert zurückgeschrieben.
#[test]
fn rejected_plugin_entries_kept_raw() {
    let stored = overrides(&[
        // Teils brauchbar: Strg+Umschalt+K gilt, die übrigen werden nicht angenommen.
        (
            CMD_A,
            &["Strg+Umschalt+K", "Quatsch+Taste", "Tab", "Strg+S"],
        ),
        // Nur Unbrauchbares: als fehlte der Eintrag, aber nichts geht verloren.
        (CMD_B, &["Hokuspokus"]),
    ]);
    let (mut km, notes) = Keymap::from_overrides(&stored);
    assert_eq!(notes.len(), 4, "{notes:?}");
    assert_eq!(km.plugin_bindings(CMD_A), [ctrl_shift(Key::K)]);
    assert!(km.plugin_bindings(CMD_B).is_empty());
    let out = km.to_overrides();
    assert_eq!(out, stored, "unverändert zurück");
    // Auch nach einer Änderung der gültigen Belegung bleiben die Rohtexte stehen.
    km.set_plugin_commands(&cmds(&[(CMD_A, None), (CMD_B, None)]));
    km.set_plugin(CMD_A, 0, ctrl_shift(Key::U)).unwrap();
    let out = km.to_overrides();
    assert_eq!(
        out.get(CMD_A),
        Some(
            &overrides(&[(
                CMD_A,
                &["Strg+Umschalt+U", "Quatsch+Taste", "Tab", "Strg+S"]
            )])[CMD_A]
        )
    );
    assert_eq!(out.get(CMD_B), Some(&vec!["Hokuspokus".to_string()]));
    // Neu geladen sind sie wieder beim Befehl, das Plug-in ist inzwischen "wieder installiert":
    // eine bis dahin freie Taste kommt zurück.
    let (km2, _) = Keymap::from_overrides(&out);
    assert_eq!(km2.plugin_bindings(CMD_A), [ctrl_shift(Key::U)]);
    // Zurücksetzen verwirft sie.
    km.reset_plugin(CMD_A);
    assert!(!km.to_overrides().contains_key(CMD_A));
}

/// E3-042: Eine gespeicherte Belegung eines angemeldeten Plug-in-Befehls geht der Voreinstellung
/// einer Aktion der Fläche vor: F6 gehört dem Befehl, „Einpassen“ verliert sie nur in der
/// laufenden Belegung (mit Hinweis). Fehlt der Befehl, hat „Einpassen“ F6 wieder; die Datei
/// bleibt dabei bytegleich. Eine Taste, die der Nutzer selbst einer Aktion gegeben hat, behält
/// die Aktion.
#[test]
fn saved_f6_wins_over_default() {
    let f6 = chord(Key::F6, false, false);
    let stored = overrides(&[(CMD_A, &["F6"])]);
    let (mut km, notes) = Keymap::from_overrides(&stored);
    // Beim Laden ohne Plug-in ändert sich nichts: „Einpassen“ hat F6, die Datei bleibt gleich.
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(km.bindings(Action::CanvasFit), [f6]);
    assert_eq!(km.plugin_bindings(CMD_A), [f6]);
    assert_eq!(km.to_overrides(), stored);
    // Der Befehl ist angemeldet: F6 gehört ihm, mit Hinweis.
    km.set_plugin_commands(&cmds(&[(CMD_A, None)]));
    assert_eq!(km.plugin_bindings(CMD_A), [f6]);
    assert!(km.bindings(Action::CanvasFit).is_empty());
    assert!(km.is_default(Action::CanvasFit));
    // Ebenso „Einpassen (3D)“ und „Einpassen (Skizze)“ (F6 seit TP 8 E2); der Doppelklick
    // bleibt ihnen.
    for a in [Action::ViewFit, Action::SketchFit] {
        assert!(!km.bindings(a).contains(&f6), "{a:?}");
        assert_eq!(km.bindings(a).len(), 1, "{a:?}");
        assert!(km.is_default(a), "{a:?}");
    }
    // „Einpassen (Zeichnung)“ hat F6 seit dev.10 und gibt es ebenso her.
    assert!(km.bindings(Action::DrawingFit).is_empty());
    assert!(km.is_default(Action::DrawingFit));
    let notes = km.parked_notes();
    assert_eq!(notes.len(), 4, "{notes:?}");
    assert!(
        notes.iter().all(|n| n.contains("F6") && n.contains(CMD_A)),
        "{notes:?}"
    );
    // Je ein Hinweis für das Einpassen der Fläche, im Modell, in der Skizze und in der Zeichnung, unabhängig von
    // der Reihenfolge.
    for a in [
        Action::CanvasFit,
        Action::ViewFit,
        Action::SketchFit,
        Action::DrawingFit,
    ] {
        let name = format!("„{}“", a.label());
        assert_eq!(
            notes.iter().filter(|n| n.contains(&name)).count(),
            1,
            "{a:?} {notes:?}"
        );
    }
    // Die Leihe geschieht zur Laufzeit, nicht in der Datei; der Hinweis nennt den Anzeigenamen
    // des Befehls statt seiner Id.
    let notes = km.parked_notes_with(|id| {
        if id == CMD_A {
            "Rechteck zeichnen".to_string()
        } else {
            id.to_string()
        }
    });
    assert_eq!(notes.len(), 4, "{notes:?}");
    assert!(
        notes
            .iter()
            .all(|n| n.contains("„Rechteck zeichnen“") && !n.contains(CMD_A)),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .all(|n| !n.contains("in der Datei") && !n.contains("in the file")),
        "{notes:?}"
    );
    let mut ev = vec![press(Key::F6, Modifiers::NONE)];
    assert_eq!(
        dispatch::pressed_plugin_in(&mut ev, false, &km, None),
        [CMD_A.to_string()]
    );
    // In der Konfiguration steht für „Einpassen“ nichts.
    assert_eq!(km.to_overrides(), stored);
    // Das Plug-in ist weg (oder der Befehl entfällt): F6 geht an „Einpassen“ zurück.
    km.set_plugin_commands(&[]);
    assert_eq!(km.bindings(Action::CanvasFit), [f6]);
    assert_eq!(
        km.bindings(Action::ViewFit),
        Action::ViewFit.default_bindings()
    );
    assert_eq!(
        km.bindings(Action::SketchFit),
        Action::SketchFit.default_bindings()
    );
    assert!(km.parked_notes().is_empty());
    assert_eq!(km.to_overrides(), stored);
    // Ein neuer Start mit der Datei, ohne das Plug-in: dasselbe.
    let (km2, _) = Keymap::from_overrides(&km.to_overrides());
    assert_eq!(km2.bindings(Action::CanvasFit), [f6]);
    // Wieder angemeldet, dann ändert der Nutzer „Einpassen“ selbst: die Leihe entfällt, die Aktion
    // behält ihre Wahl und wird gespeichert.
    km.set_plugin_commands(&cmds(&[(CMD_A, None)]));
    assert!(km.bindings(Action::CanvasFit).is_empty());
    km.set_plugin_commands(&[]);
    km.swap(Action::CanvasFit, 0, ctrl(Key::K));
    km.set_plugin_commands(&cmds(&[(CMD_A, None)]));
    assert_eq!(km.bindings(Action::CanvasFit), [ctrl(Key::K)]);
    // Hat der Nutzer F6 ausdrücklich einer Aktion der Fläche gegeben, behält diese sie.
    let (km, notes) = Keymap::from_overrides(&overrides(&[
        (CMD_A, &["F6"]),
        ("flaeche.fang-raster", &["F6"]),
    ]));
    assert!(km.plugin_bindings(CMD_A).is_empty());
    assert_eq!(km.bindings(Action::CanvasToggleGridSnap), [f6]);
    assert_eq!(notes.len(), 2, "{notes:?}"); // Einpassen verliert F6 an die Aktion; Befehl auch
}

/// E2-025: Leert der Nutzer einen Befehl ausdrücklich, entfallen auch seine nicht angenommenen
/// Rohtexte; geschrieben wird „leer“, und das bleibt so.
#[test]
fn emptied_command_drops_rejected_raw() {
    let stored = overrides(&[(CMD_A, &["Strg+Umschalt+K", "Quatsch+Taste"])]);
    let (mut km, _) = Keymap::from_overrides(&stored);
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::U)))]));
    km.remove_plugin(CMD_A, 0);
    let out = km.to_overrides();
    assert_eq!(out, overrides(&[(CMD_A, &[])]));
    // Neu geladen und angemeldet mit einem Vorschlag: der Befehl bleibt ohne Belegung.
    let (mut km, notes) = Keymap::from_overrides(&out);
    assert!(notes.is_empty(), "{notes:?}");
    km.set_plugin_commands(&cmds(&[(CMD_A, Some(ctrl_shift(Key::U)))]));
    assert!(km.plugin_bindings(CMD_A).is_empty());
    assert_eq!(km.to_overrides(), out);
}

/// Abgenommene Vorgaben stehen vor den entfallenen Vorschlägen: Viele Vorschläge verdrängen sie
/// nicht aus der gekürzten Liste.
#[test]
fn many_taken_suggestions_do_not_hide_a_lent_default() {
    let (mut km, _) = Keymap::from_overrides(&overrides(&[(CMD_A, &["F6"])]));
    let taken = km.bindings(Action::Undo)[0];
    let names: Vec<String> = (0..30)
        .map(|i| format!("firma.viele.befehl{i:02}"))
        .collect();
    let mut list = vec![(CMD_A.to_string(), None)];
    list.extend(names.iter().map(|n| (n.clone(), Some(taken))));
    km.set_plugin_commands(&list);
    let notes = km.parked_notes();
    assert_eq!(notes.len(), planora_app::keymap::MAX_NOTES + 1);
    for a in [Action::CanvasFit, Action::ViewFit, Action::SketchFit] {
        let name = format!("„{}“", a.label());
        assert!(notes.iter().any(|n| n.contains(&name)), "{a:?} {notes:?}");
    }
}

// ---- Pakete 1b: M-A4 und M-A5 ----------------------------------------------------------------

/// M-A5: Die Taste, an der der Vorschlag eines Befehls scheiterte, wird frei: Der Befehl bekommt
/// sie beim nächsten Abgleich, nicht erst beim nächsten Anmelden.
#[test]
fn freed_key_reaches_the_plugin_without_a_new_login() {
    let mut km = Keymap::defaults();
    let list = scoped(&[(CMD_A, Some("Strg+Z"), None)]);
    km.sync_plugin_commands(&list);
    assert!(km.plugin_bindings(CMD_A).is_empty(), "Rückgängig hat sie");
    // Nutzer gibt die Taste frei: Abgleich mit derselben Liste.
    km.remove(Action::Undo, 0);
    assert!(km.sync_plugin_commands(&list), "es wird neu gerechnet");
    assert_eq!(km.plugin_bindings(CMD_A), &[ctrl(Key::Z)]);
}

/// M-A5: Dasselbe über die anderen Änderer (`set`, `swap`, `reset`).
#[test]
fn every_change_of_an_action_triggers_a_new_sync() {
    let list = scoped(&[(CMD_A, Some("Strg+Z"), None)]);
    let free = |km: &mut Keymap| {
        km.sync_plugin_commands(&list);
        assert!(km.plugin_bindings(CMD_A).is_empty());
    };
    // `set` auf eine andere Taste.
    let mut km = Keymap::defaults();
    free(&mut km);
    assert_eq!(
        km.set(Action::Undo, 0, ctrl_shift(Key::K)),
        planora_app::keymap::SetResult::Ok
    );
    km.sync_plugin_commands(&list);
    assert_eq!(km.plugin_bindings(CMD_A), &[ctrl(Key::Z)]);
    // `swap` ebenso.
    let mut km = Keymap::defaults();
    free(&mut km);
    km.swap(Action::Undo, 0, ctrl_shift(Key::K));
    km.sync_plugin_commands(&list);
    assert_eq!(km.plugin_bindings(CMD_A), &[ctrl(Key::Z)]);
}

/// M-A4: Hat „Einpassen (3D)“ F6 an den Befehl abgegeben und ändert der Nutzer danach eine
/// andere Taste der Aktion, steht F6 weiter in ihrer Liste (und in der Datei): Eine vom Nutzer
/// angepasste Aktion behält alle ihre Tasten, der Befehl verliert F6 mit Hinweis.
#[test]
fn editing_a_lending_action_keeps_the_lent_key() {
    let f6 = chord(Key::F6, false, false);
    let (mut km, _) = Keymap::from_overrides(&overrides(&[(CMD_A, &["F6"])]));
    let list = scoped(&[(CMD_A, None, None)]);
    km.sync_plugin_commands(&list);
    let kept: Vec<Binding> = Action::ViewFit
        .default_bindings()
        .iter()
        .copied()
        .filter(|b| *b != f6)
        .collect();
    assert_eq!(km.bindings(Action::ViewFit), kept, "F6 ist verliehen");
    // Nutzer fügt eine eigene Taste hinzu.
    assert_eq!(
        km.set(Action::ViewFit, kept.len(), ctrl(Key::K)),
        planora_app::keymap::SetResult::Ok
    );
    // In der Datei steht F6 mit.
    let stored = km.to_overrides();
    let texts = stored.get(Action::ViewFit.id()).expect("Eintrag");
    assert!(texts.iter().any(|t| t == "F6"), "{texts:?}");
    // Nach dem nächsten Abgleich hat die Aktion F6 wieder, der Befehl nicht.
    km.sync_plugin_commands(&list);
    assert!(km.bindings(Action::ViewFit).contains(&f6));
    assert!(km.bindings(Action::ViewFit).contains(&ctrl(Key::K)));
    assert!(km.plugin_bindings(CMD_A).is_empty());
    assert_eq!(
        km.to_overrides().get(Action::ViewFit.id()),
        Some(texts),
        "gleiche Liste wie vorher"
    );
    // Neu geladen ohne das Plug-in: dieselben Tasten.
    let (km2, _) = Keymap::from_overrides(&km.to_overrides());
    assert!(km2.bindings(Action::ViewFit).contains(&f6));
    assert!(km2.bindings(Action::ViewFit).contains(&ctrl(Key::K)));
}
