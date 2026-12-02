//! Plug-ins Etappe 4, Task 9: Einstellungen eines Plug-ins. Im Fenster „Zusatzmodule“ öffnet
//! „Einstellungen …“ den Einstellungsdialog des gewählten Plug-ins (`registration.settings`);
//! „OK“ speichert die Werte in `config.plugins[id].settings` und meldet die geänderten
//! Kennungen (`on-settings`). Das Test-Plug-in `test-faelle` meldet sie als
//! „einstellungen [..]“, sein Befehl `einstellung-lesen` meldet `settings.get("gitter")`.

mod common;

use common::plugin_rig::{Rig, Shot, rig_with};
use planora_app::plugins;
use planora_i18n::DisplayUnit;
use planora_plugin_host::runtime::FieldValue;
use planora_project::config::Config;
use std::sync::{Mutex, MutexGuard};

const FAELLE: &str = "planora.test-faelle";

/// Die Maßeinheit ist global: die Tests hier laufen nacheinander.
fn nacheinander() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Setzt die globale Maßeinheit beim Verlassen des Tests (auch bei einer fehlgeschlagenen
/// Prüfung) auf Millimeter zurück, damit sie kein anderer Test geerbt bekommt.
struct EinheitZurueck;

impl Drop for EinheitZurueck {
    fn drop(&mut self) {
        planora_i18n::set_global_unit(DisplayUnit::Millimeter);
    }
}

/// Die Meldungen der Plug-ins in der Statuszeile des aktiven Tabs, über einige Bilder.
fn meldungen(r: &mut Rig) -> Vec<String> {
    let mut seen: Vec<String> = r
        .ws()
        .active_tab()
        .state
        .message
        .clone()
        .into_iter()
        .collect();
    for _ in 0..4 {
        r.frame(Vec::new());
        seen.extend(r.ws().active_tab().state.message.clone());
    }
    seen
}

/// Leert die Statuszeile (eine Meldung bleibt sonst bis zur nächsten stehen).
fn leeren(r: &mut Rig) {
    meldungen(r);
    let state = &mut r.ws_mut().active_tab_mut().state;
    state.message = None;
    state.plugin_message = None;
}

fn hat(m: &[String], text: &str) -> bool {
    m.iter().any(|t| t.ends_with(text))
}

/// Öffnet „Zusatzmodule“ mit `test-faelle` gewählt und klickt „Einstellungen …“.
fn einstellungen_oeffnen(r: &mut Rig) -> Shot {
    r.app.addins_window_mut().open();
    r.app.addins_window_mut().select(FAELLE);
    let shot = r.settle();
    let knopf = shot
        .rect_of("Einstellungen …")
        .unwrap_or_else(|| panic!("Knopf „Einstellungen …“ fehlt: {:?}", shot.0));
    r.click(knopf.center());
    r.settle()
}

/// Setzt das Feld `gitter` im offenen Einstellungsdialog auf `mm` (wie getippt, in mm).
fn gitter_setzen(r: &mut Rig, mm: f64) {
    let s = r
        .ws_mut()
        .plugins
        .settings
        .as_mut()
        .expect("Einstellungsdialog offen");
    s.dialog.number_texts.remove("gitter");
    s.dialog
        .values
        .insert("gitter".into(), FieldValue::Number((mm, String::new())));
}

/// Klickt „OK“ im Einstellungsdialog.
fn ok(r: &mut Rig) {
    let shot = r.frame(Vec::new());
    let ok = shot.rect_of("OK").expect("Knopf „OK“");
    r.click(ok.center());
}

/// Die gespeicherte `config.json` des Rigs.
fn gespeichert(r: &Rig) -> Config {
    Config::read_from(&r.ws().config_path).expect("config.json")
}

fn gitter_10_mit_ok(name: &str) -> Rig {
    let mut r = rig_with(name, None, Config::default());
    let shot = einstellungen_oeffnen(&mut r);
    assert!(
        shot.rect_of("Einstellungen Testfälle").is_some(),
        "Dialog fehlt: {:?}",
        shot.0
    );
    assert!(shot.rect_of("Gitterweite").is_some(), "{:?}", shot.0);
    gitter_setzen(&mut r, 10.0);
    ok(&mut r);
    r
}

#[test]
fn settings_button_opens_dialog_and_ok_notifies() {
    let _g = nacheinander();
    let mut r = gitter_10_mit_ok("einst-ok");
    let m = meldungen(&mut r);
    // Nur `gitter` hat sich geändert (der leere Name ist die Vorgabe).
    assert!(hat(&m, "einstellungen [\"gitter\"]"), "{m:?}");
    assert!(r.ws().plugins.settings.is_none(), "Dialog nach OK zu");
    let c = gespeichert(&r);
    assert_eq!(c.plugins[FAELLE].settings["gitter"], "10");
}

#[test]
fn cancel_changes_nothing() {
    let _g = nacheinander();
    let mut r = rig_with("einst-abbrechen", None, Config::default());
    einstellungen_oeffnen(&mut r);
    gitter_setzen(&mut r, 10.0);
    let shot = r.frame(Vec::new());
    r.click(shot.rect_of("Abbrechen").expect("Abbrechen").center());
    let m = meldungen(&mut r);
    assert!(!m.iter().any(|t| t.contains("einstellungen")), "{m:?}");
    assert!(r.ws().plugins.settings.is_none());
    assert!(r.ws().plugins.host.settings(FAELLE).is_empty());
}

#[test]
fn settings_survive_restart() {
    let _g = nacheinander();
    let r = gitter_10_mit_ok("einst-neustart");
    let config = gespeichert(&r);
    drop(r);
    let mut r = rig_with("einst-neustart-2", None, config);
    plugins::run_keys(r.ws_mut(), &[format!("{FAELLE}.einstellung-lesen")]);
    let m = meldungen(&mut r);
    assert!(hat(&m, "einstellung Some(\"10\")"), "{m:?}");
    // Der Dialog zeigt den gespeicherten Wert.
    let shot = einstellungen_oeffnen(&mut r);
    assert!(shot.rect_of("10").is_some(), "{:?}", shot.0);
}

#[test]
fn settings_survive_write_states() {
    let _g = nacheinander();
    let mut r = gitter_10_mit_ok("einst-aus");
    // Abschalten und speichern (wie der Schalter im Fenster): die Einstellungen bleiben.
    r.ws_mut().plugins.set_enabled(FAELLE, false);
    assert!(plugins::persist(r.ws_mut()));
    let c = gespeichert(&r);
    assert!(!c.plugins[FAELLE].enabled);
    assert_eq!(c.plugins[FAELLE].settings["gitter"], "10");
    // Ein Schreiben über einen anderen Weg (Maßeinheit) behält sie auch.
    r.ws_mut().set_length_unit(DisplayUnit::Millimeter);
    assert_eq!(gespeichert(&r).plugins[FAELLE].settings["gitter"], "10");
}

#[test]
fn unit_change_sends_no_on_settings() {
    let _g = nacheinander();
    let _einheit = EinheitZurueck;
    let mut r = gitter_10_mit_ok("einst-einheit");
    leeren(&mut r);
    r.ws_mut().set_length_unit(DisplayUnit::Zoll);
    let m = meldungen(&mut r);
    assert!(!m.iter().any(|t| t.contains("einstellungen")), "{m:?}");
    assert_eq!(r.ws().plugins.host.settings(FAELLE)["gitter"], "10");
    // Der Dialog zeigt den Wert in der Anzeigeeinheit; OK ohne Änderung meldet nichts.
    let shot = einstellungen_oeffnen(&mut r);
    assert!(shot.rect_of("in").is_some(), "{:?}", shot.0);
    ok(&mut r);
    let m = meldungen(&mut r);
    r.ws_mut().set_length_unit(DisplayUnit::Millimeter);
    assert!(!m.iter().any(|t| t.contains("einstellungen")), "{m:?}");
    assert_eq!(gespeichert(&r).plugins[FAELLE].settings["gitter"], "10");
}

/// Eine zu große Einstellung (über der Grenze): Der Dialog bleibt offen, die Eingabe bleibt, und
/// die Meldung steht im Dialog unter dem Feld; gespeichert und gemeldet wird nichts (E4-008).
#[test]
fn too_large_setting_keeps_dialog_open() {
    let _g = nacheinander();
    let mut r = rig_with("einst-zu-gross", None, Config::default());
    einstellungen_oeffnen(&mut r);
    let gross = "x".repeat(5000);
    let s = r.ws_mut().plugins.settings.as_mut().expect("Dialog offen");
    s.dialog
        .values
        .insert("name".into(), FieldValue::Text(gross.clone()));
    ok(&mut r);
    let shot = r.settle();
    let s = r.ws().plugins.settings.as_ref();
    assert!(s.is_some(), "Dialog bleibt offen");
    assert_eq!(
        s.unwrap().dialog.values.get("name"),
        Some(&FieldValue::Text(gross)),
        "Eingabe bleibt"
    );
    assert!(
        r.ws().plugins.host.settings(FAELLE).is_empty(),
        "nichts übernommen"
    );
    let meldung = shot
        .0
        .iter()
        .find(|(t, _)| t.starts_with("Die Einstellungen sind zu groß"))
        .unwrap_or_else(|| panic!("Meldung im Dialog fehlt: {:?}", shot.0));
    let ok = shot.rect_of("OK").expect("OK");
    assert!(meldung.1.max.y <= ok.min.y, "über den Knöpfen");
    // Die Meldung steht unter dem Feld „Name“ (nicht daneben) und über den Knöpfen.
    let name = shot.rect_of("Name").expect("Beschriftung „Name“");
    assert!(
        meldung.1.min.y >= name.max.y,
        "unter dem Feld: {meldung:?} {name:?}"
    );
    assert!(
        meldung.1.min.x < name.max.x + 200.0,
        "nicht daneben: {meldung:?} {name:?}"
    );
}

/// Nach der Ablehnung hinterlässt „Abbrechen“ nichts, und eine Änderung löscht die Meldung
/// (Fix-Runde 1, E4-008).
#[test]
fn rejected_setting_cancel_and_edit() {
    let _g = nacheinander();
    let mut r = rig_with("einst-abgelehnt", None, Config::default());
    einstellungen_oeffnen(&mut r);
    let gross = "x".repeat(5000);
    r.ws_mut()
        .plugins
        .settings
        .as_mut()
        .unwrap()
        .dialog
        .values
        .insert("name".into(), FieldValue::Text(gross));
    ok(&mut r);
    r.settle();
    let s = r.ws().plugins.settings.as_ref().expect("offen");
    assert!(s.dialog.error.is_some(), "Meldung gesetzt");
    // Eine Änderung (anderes Feld getippt) löscht die Meldung.
    let shot = r.settle();
    let gitter = shot.rect_of("Gitterweite").expect("Gitterweite");
    r.click(egui::pos2(gitter.max.x + 40.0, gitter.center().y));
    r.frame(vec![egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]);
    r.frame(vec![egui::Event::Text("7".into())]);
    r.settle();
    let s = r.ws().plugins.settings.as_ref().expect("offen");
    assert!(s.dialog.error.is_none(), "Änderung löscht die Meldung");
    // Wieder ablehnen, dann Abbrechen: nichts bleibt.
    ok(&mut r);
    r.settle();
    assert!(
        r.ws()
            .plugins
            .settings
            .as_ref()
            .unwrap()
            .dialog
            .error
            .is_some()
    );
    let shot = r.frame(Vec::new());
    r.click(shot.rect_of("Abbrechen").expect("Abbrechen").center());
    r.settle();
    assert!(r.ws().plugins.settings.is_none(), "Dialog zu");
    assert!(
        r.ws().plugins.host.settings(FAELLE).is_empty(),
        "nichts übernommen"
    );
    assert!(
        !gespeichert(&r).plugins.contains_key(FAELLE)
            || gespeichert(&r).plugins[FAELLE].settings.is_empty()
    );
    // Neu geöffnet: frischer Dialog ohne Meldung.
    einstellungen_oeffnen(&mut r);
    assert!(
        r.ws()
            .plugins
            .settings
            .as_ref()
            .unwrap()
            .dialog
            .error
            .is_none()
    );
}
