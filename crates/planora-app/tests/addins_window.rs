//! Plug-ins Etappe 1, Task 7 und Handtest W1/W2: das Fenster „Zusatzmodule“ (Verwaltung der
//! Plug-ins, früher ein Abschnitt der Einstellungen) und der Installationsdialog. Gezeichnet
//! wird, was die App je Bild zeichnet: Rückfragen, das Fenster und die Plug-ins (mit dem
//! Installationsdialog), bei 1920 × 1080.

mod common;

use common::{Seen, collect_seen, find, join};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::addins_window::{AddinsTab, AddinsWindow};
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::{Prompt, Workspace};
use planora_app::{fonts, prompts, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::{Package, Signature};
use planora_plugin_host::places::{self as plugin_places, Origin, Places, Provenance};
use planora_plugin_host::rights::Grant;
use planora_project::config::{Config, PluginConfig};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const HALLO: &str = "planora.beispiel-hallo";
const FAELLE: &str = "planora.test-faelle";

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../planora-plugin-host/tests/data")
}

fn paket(name: &str) -> Package {
    let file = data_dir().join(format!("{name}.pcplugin"));
    Package::read(&std::fs::read(file).unwrap()).unwrap()
}

/// Fundorte in Temp: `mitgeliefert` und `installiert` sind Paketnamen der Testdaten.
fn orte(name: &str, mitgeliefert: &[&str], installiert: &[&str]) -> Places {
    let root = common::temp_root(&format!("planora-plugin-settings-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let bundled = Places {
        bundled: Vec::new(),
        user: p.bundled[0].clone(),
        cache: p.cache.clone(),
    };
    for name in mitgeliefert {
        plugin_places::install(&bundled, &paket(name), None).unwrap();
    }
    for name in installiert {
        plugin_places::install(&p, &paket(name), None).unwrap();
    }
    std::fs::create_dir_all(&p.user).unwrap();
    p
}

fn fresh_ctx() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    // Aufklappen ohne Animation (die Tests lassen keine Zeit vergehen).
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    ctx
}

struct H {
    ws: Workspace,
    ctx: egui::Context,
    w: AddinsWindow,
    /// Bildschirmgröße (Vorgabe 1920 × 1080).
    size: egui::Vec2,
}

/// Arbeitsbereich mit Konfiguration in Temp und gestarteten Plug-ins; das Fenster
/// „Zusatzmodule“ ist offen.
fn harness(name: &str, places: Places, config: Config) -> H {
    let mut ws = Workspace::new(None, config);
    let cfg = common::temp_root(&format!("planora-plugin-settings-cfg-{name}"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws.plugins = Plugins::new(places, &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = fresh_ctx();
    let mut w = AddinsWindow::default();
    w.open();
    let mut h = H {
        ws,
        ctx,
        w,
        size: vec2(1920.0, 1080.0),
    };
    warten(&mut h);
    h
}

fn bild(h: &mut H, events: Vec<Event>) -> Vec<Seen> {
    collect_seen(&bild_formen(h, events))
}

/// Wie [`bild`]; liefert die gezeichneten Formen.
fn bild_formen(h: &mut H, events: Vec<Event>) -> Vec<egui::epaint::ClippedShape> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
        events,
        ..Default::default()
    };
    let (ws, w) = (&mut h.ws, &mut h.w);
    let mut out = h.ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        prompts::show(&ctx, ws);
        w.show_in(&ctx, ws);
        plugins::show(&ctx, ws);
    });
    let shapes = std::mem::take(&mut out.shapes);
    out.drop_without_applying_deltas();
    shapes
}

/// Bilder, bis kein Plug-in mehr lädt und kein Paket mehr gelesen wird (höchstens 60 s).
fn warten(h: &mut H) -> Vec<Seen> {
    let start = Instant::now();
    loop {
        bild(h, vec![]);
        let busy =
            h.ws.plugins
                .host
                .entries()
                .iter()
                .any(|e| e.state == EntryState::Loading)
                || h.ws.plugins.is_reading();
        if !busy {
            // Noch zwei Bilder, damit Fenster und Rollen stehen.
            bild(h, vec![]);
            return bild(h, vec![]);
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Klick auf das letzte Vorkommen von `text` im Bild `seen` (das oberste Fenster zeichnet
/// zuletzt).
fn klick(h: &mut H, seen: &[Seen], text: &str) -> Vec<Seen> {
    let at = seen
        .iter()
        .rev()
        .find(|s| s.text == text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect
        .center();
    klick_at(h, at)
}

fn klick_at(h: &mut H, at: Pos2) -> Vec<Seen> {
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    bild(h, vec![Event::PointerMoved(at)]);
    bild(h, vec![b(true)]);
    bild(h, vec![b(false)]);
    bild(h, vec![])
}

/// Wählt `id` in der Liste (ein Klick auf den Namen): rechts stehen seine Details.
fn waehlen(h: &mut H, id: &str) -> Vec<Seen> {
    let name = h.ws.plugins.plugin_name(id);
    let seen = bild(h, vec![]);
    let toggle = h.w.last_toggles[id];
    // Der Name steht in derselben Zeile rechts neben dem Schalter.
    let at = seen
        .iter()
        .find(|s| {
            s.text == name
                && s.rect.left() > toggle.right()
                && (s.rect.center().y - toggle.center().y).abs() < 4.0
        })
        .unwrap_or_else(|| panic!("„{name}“ fehlt in der Liste: {}", join(&seen)))
        .rect
        .center();
    klick_at(h, at);
    assert_eq!(h.w.selected_in(&h.ws.plugins).as_deref(), Some(id));
    bild(h, vec![])
}

/// Klick auf den Schalter von `id` in der Liste.
fn schalten(h: &mut H, id: &str) -> Vec<Seen> {
    bild(h, vec![]);
    let at = h.w.last_toggles[id].center();
    klick_at(h, at)
}

fn entry_state(h: &H, id: &str) -> Option<EntryState> {
    h.ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.state.clone())
}

fn gespeichert(h: &H, id: &str) -> Option<PluginConfig> {
    Config::load_from(&h.ws.config_path)
        .plugins
        .get(id)
        .cloned()
}

fn has(seen: &[Seen], text: &str) -> bool {
    find(seen, text).is_some()
}

/// Steht `text` rechts im Katalog, in den Details des gewählten Eintrags (nicht in der Liste
/// links)? Prüft nur die Spalte der Details, nicht die ganze Seite.
fn in_details(h: &H, seen: &[Seen], text: &str) -> bool {
    let left = h.w.last_rect.expect("Fenster offen").left() + planora_app::addins_window::LIST_W;
    seen.iter().any(|s| s.text == text && s.rect.left() > left)
}

#[test]
fn install_flow_starts_plugin() {
    let mut h = harness(
        "installieren",
        orte("installieren", &[], &[]),
        Config::default(),
    );
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Keine Plug-ins gefunden."), "{}", join(&seen));
    klick(&mut h, &seen, "Aus Datei…");
    assert!(h.w.is_choosing());
    let c = h.w.chooser_mut().unwrap();
    c.dir_text = data_dir().display().to_string();
    assert!(c.go_to_text());
    let names: Vec<&str> = c.entries().iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"test-faelle.pcplugin"), "{names:?}");
    assert!(
        !names.iter().any(|n| n.ends_with(".quelle-sha256")),
        "nur *.pcplugin: {names:?}"
    );
    c.select("test-faelle.pcplugin");
    let seen = bild(&mut h, vec![]);
    klick(&mut h, &seen, "Öffnen");
    assert!(h.w.chooser_mut().is_none(), "Wählen schließt die Auswahl");
    let seen = warten(&mut h);
    assert!(h.ws.plugins.install.is_some());
    for text in [
        "Plug-in installieren",
        "Test-Fälle",
        "Version: 0.1.0",
        "Autor: Dennis Guse",
        "Lizenz: GPL-3.0-only",
        "Netz (example.org)",
        "Das Programm fragt beim ersten Gebrauch nach.",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    assert!(!has(&seen, "Lizenz unbekannt oder nicht GPL-verträglich"));
    assert!(!seen.iter().any(|s| s.text.starts_with("Speicherbedarf")));
    assert!(!seen.iter().any(|s| s.text.contains("ersetzen durch")));
    klick(&mut h, &seen, "Installieren");
    assert!(h.ws.plugins.install.is_none());
    let seen = warten(&mut h);
    // Ohne Neustart: das Plug-in läuft, installiert, und steht im Abschnitt.
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    let e =
        h.ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
    assert_eq!(e.found[e.active.unwrap()].origin, Origin::User);
    assert!(
        h.ws.plugins
            .host
            .commands()
            .iter()
            .any(|c| c.plugin == FAELLE)
    );
    for text in ["Test-Fälle", "0.1.0", "installiert", "läuft"] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    assert_eq!(h.ws.plugins.note, None);
}

#[test]
fn install_shows_license_hint() {
    let mut h = harness("lizenz", orte("lizenz", &[], &[]), Config::default());
    let mut pkg = paket("test-faelle");
    let signed = match pkg.signature {
        Signature::None => "Signatur: nicht signiert",
        Signature::Present => "Signatur: signiert, nicht geprüft",
    };
    pkg.manifest.license = "MIT AND Proprietary".to_string();
    pkg.manifest.memory_mb = 256;
    h.ws.plugins
        .offer_install(pkg.clone(), Some("C:/irgendwo/test-faelle.pcplugin".into()));
    let seen = bild(&mut h, vec![]);
    for text in [
        "Lizenz: MIT AND Proprietary",
        "Lizenz unbekannt oder nicht GPL-verträglich",
        "Speicherbedarf: 256 MB",
        signed,
        "Quelle: C:/irgendwo/test-faelle.pcplugin",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    // „Abbrechen“ installiert nichts.
    klick(&mut h, &seen, "Abbrechen");
    assert!(h.ws.plugins.install.is_none());
    warten(&mut h);
    assert_eq!(entry_state(&h, FAELLE), None);

    // Eine verträgliche Lizenz (eine Seite eines OR genügt) zeigt keinen Hinweis.
    pkg.manifest.license = "MIT OR Proprietary".to_string();
    h.ws.plugins.offer_install(pkg, None);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Lizenz: MIT OR Proprietary"), "{}", join(&seen));
    assert!(!has(&seen, "Lizenz unbekannt oder nicht GPL-verträglich"));
    assert!(!seen.iter().any(|s| s.text.starts_with("Quelle:")));
}

/// Alle Rechte setzt diese Version um (`model-write` seit Etappe 6): Der Dialog zeigt keines als
/// „noch nicht verfügbar“, sondern fragt beim ersten Gebrauch.
#[test]
fn install_shows_rights_as_available() {
    let mut h = harness(
        "nicht-verfuegbar",
        orte("nicht-verfuegbar", &[], &[]),
        Config::default(),
    );
    let mut pkg = paket("test-faelle");
    pkg.manifest.rights = [Right::ModelWrite].into();
    pkg.manifest.net_hosts.clear();
    h.ws.plugins.offer_install(pkg, None);
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "in dieser Version noch nicht verfügbar"));
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
    // `fs-folder` gilt im Programm als verfügbar (die Dienste bieten es an).
    let mut pkg = paket("test-faelle");
    pkg.manifest.rights = [Right::FsFolder].into();
    pkg.manifest.net_hosts.clear();
    h.ws.plugins.offer_install(pkg, None);
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "in dieser Version noch nicht verfügbar"));
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
    // `model-read` ebenso (Plug-ins Etappe 2, Task 9).
    let mut pkg = paket("test-faelle");
    pkg.manifest.rights = [Right::ModelRead].into();
    pkg.manifest.net_hosts.clear();
    h.ws.plugins.offer_install(pkg, None);
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "in dieser Version noch nicht verfügbar"));
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
}

#[test]
fn install_replace_asks() {
    let places = orte("ersetzen", &[], &["test-faelle"]);
    // Die installierte Fassung wird zu 0.0.9 (wie eine ältere Version).
    let toml = places.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("version = \"0.1.0\"", "version = \"0.0.9\""),
    )
    .unwrap();
    let mut h = harness("ersetzen", places, Config::default());
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "Version 0.0.9 ersetzen durch Version 0.1.0?"),
        "{}",
        join(&seen)
    );
    klick(&mut h, &seen, "Installieren");
    warten(&mut h);
    let e =
        h.ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
    assert_eq!(e.found.len(), 1, "ersetzt, nicht daneben");
    assert_eq!(e.found[0].manifest.version.to_string(), "0.1.0");
    assert_eq!(e.state, EntryState::Running, "startet ohne Neustart neu");
}

#[test]
fn toggle_off_stops_and_saves() {
    let mut h = harness(
        "schalter",
        orte("schalter", &[], &["test-faelle"]),
        Config::default(),
    );
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "läuft"), "{}", join(&seen));
    let seen = schalten(&mut h, FAELLE);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Off));
    assert_eq!(
        gespeichert(&h, FAELLE),
        Some(PluginConfig {
            enabled: false,
            rights: BTreeMap::new(),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        }),
        "gleich gespeichert"
    );
    let seen = if has(&seen, "aus") {
        seen
    } else {
        bild(&mut h, vec![])
    };
    assert!(has(&seen, "aus"), "{}", join(&seen));
    // Wieder an: läuft, und der Eintrag (Voreinstellung) fällt aus der Datei.
    schalten(&mut h, FAELLE);
    warten(&mut h);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    assert_eq!(gespeichert(&h, FAELLE), None);
}

#[test]
fn revoke_returns_to_ask() {
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
        PluginConfig {
            enabled: true,
            rights: BTreeMap::from([("net".to_string(), "allowed".to_string())]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    let mut h = harness(
        "zuruecknehmen",
        orte("zuruecknehmen", &[], &["test-faelle"]),
        config,
    );
    let seen = waehlen(&mut h, FAELLE);
    for text in [
        "Autor: Dennis Guse",
        "Dieses Plug-in: GPL-3.0-only",
        "Verlangte Rechte:",
        "Netz (example.org)",
        "erlaubt",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    klick(&mut h, &seen, "Zurücknehmen");
    let e =
        h.ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
    assert_eq!(e.rights.state(Right::Net), None);
    assert_eq!(gespeichert(&h, FAELLE), None, "gleich gespeichert");
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
}

#[test]
fn denied_right_shown() {
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
        PluginConfig {
            enabled: true,
            rights: BTreeMap::from([("net".to_string(), "denied".to_string())]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    let mut h = harness(
        "abgelehnt",
        orte("abgelehnt", &[], &["test-faelle"]),
        config,
    );
    let e =
        h.ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
    assert_eq!(e.rights.state(Right::Net), Some(Grant::Denied));
    let seen = waehlen(&mut h, FAELLE);
    assert!(has(&seen, "abgelehnt"), "{}", join(&seen));
}

#[test]
fn remove_user_plugin_only() {
    let places = orte("entfernen", &["beispiel-hallo"], &["test-faelle"]);
    let user_dir = places.user.join(FAELLE);
    let mut h = harness("entfernen", places, Config::default());
    // Im Fenster, ganz zu sehen.
    let window = h.w.last_rect.unwrap();
    let removes = |seen: &[Seen]| -> Vec<Rect> {
        seen.iter()
            .filter(|s| {
                s.text == "Entfernen"
                    && window.contains_rect(s.rect)
                    && s.clip.contains_rect(s.rect)
            })
            .map(|s| s.rect)
            .collect()
    };
    let seen = waehlen(&mut h, HALLO);
    // Beispiel-Hallo 0.2 verlangt „Modell lesen“ (noch nicht gefragt).
    assert!(has(&seen, "Modell lesen"), "{}", join(&seen));
    assert!(removes(&seen).is_empty(), "mitgeliefert: {}", join(&seen));
    let seen = waehlen(&mut h, FAELLE);
    let found = removes(&seen);
    assert_eq!(found.len(), 1, "installiert: {}", join(&seen));
    let at = found[0].center();
    let seen = klick_at(&mut h, at);
    assert!(
        matches!(&h.ws.prompt, Some(Prompt::RemovePlugin { id, .. }) if id == FAELLE),
        "erst die Rückfrage"
    );
    assert!(
        has(&seen, "Plug-in Test-Fälle entfernen?"),
        "{}",
        join(&seen)
    );
    assert!(user_dir.exists());
    // „Abbrechen“ lässt es stehen.
    klick(&mut h, &seen, "Abbrechen");
    assert!(h.ws.prompt.is_none());
    assert!(user_dir.exists());
    let seen = klick_at(&mut h, at);
    assert!(h.ws.prompt.is_some());
    // Das letzte „Entfernen“ ist das der Rückfrage (sie zeichnet zuoberst).
    klick(&mut h, &seen, "Entfernen");
    assert!(h.ws.prompt.is_none());
    warten(&mut h);
    assert!(!user_dir.exists());
    assert_eq!(entry_state(&h, FAELLE), None);
    assert_eq!(entry_state(&h, HALLO), Some(EntryState::Running));
    assert_eq!(h.ws.plugins.note, None);
}

#[test]
fn shadowed_entry_shown() {
    let places = orte("ueberdeckt", &["test-faelle"], &["test-faelle"]);
    // Die mitgelieferte Fassung ist neuer und läuft.
    let toml = places.bundled[0].join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("version = \"0.1.0\"", "version = \"0.2.0\""),
    )
    .unwrap();
    let mut h = harness("ueberdeckt", places, Config::default());
    let seen = bild(&mut h, vec![]);
    for text in [
        "0.2.0",
        "mitgeliefert",
        "installiert 0.1.0: überdeckt von Version 0.2.0",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
}

/// Handtest W1/W2 bei 1920 × 1080: das Fenster steht ganz im Bild unter der Menüleiste, links
/// die Liste, rechts die Details des gewählten Plug-ins; seine Rechte stehen mit Stand und
/// „Zurücknehmen“ gleich da, ohne Aufklappen.
#[test]
fn window_shows_list_and_details_with_rights() {
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
        PluginConfig {
            enabled: true,
            rights: BTreeMap::from([("net".to_string(), "allowed".to_string())]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    let places = orte("fenster", &["beispiel-hallo"], &["test-faelle"]);
    let user = places.user.clone();
    let mut h = harness("fenster", places, config);
    let seen = bild(&mut h, vec![]);
    let window = h.w.last_rect.unwrap();
    let screen = Rect::from_min_size(Pos2::ZERO, h.size);
    assert!(screen.contains_rect(window), "{window:?}");
    assert!(
        window.top() >= theme::HEADER_H,
        "unter der Menüleiste: {window:?}"
    );
    for text in [
        "Zusatzmodule",
        "Plug-ins",
        "Aus Datei…",
        "Holen",
        "Schließen",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    // Der Ordner der installierten Plug-ins steht da (so fällt ein falscher Ordner auf).
    let folder = format!(
        "Installierte Plug-ins liegen in: {}",
        planora_app::file_chooser::display_path(&user)
    );
    assert!(has(&seen, &folder), "{}", join(&seen));
    // Ohne Wahl das erste der Liste (nach Kennung: Beispiel-Hallo), rechts seine Details.
    assert_eq!(h.w.selected_in(&h.ws.plugins).as_deref(), Some(HALLO));
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
    // Test-Fälle wählen: Rechte mit Stand und „Zurücknehmen“ sofort sichtbar.
    let seen = waehlen(&mut h, FAELLE);
    let toggle = h.w.last_toggles[FAELLE];
    for text in ["Netz (example.org)", "erlaubt", "Zurücknehmen", "Entfernen"] {
        let s = find(&seen, text).unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(&seen)));
        assert!(window.contains_rect(s.rect), "„{text}“ im Fenster");
        assert!(s.clip.contains_rect(s.rect), "„{text}“ ganz zu sehen");
        assert!(
            s.rect.left() > toggle.right() + 200.0,
            "„{text}“ rechts der Liste"
        );
    }
    assert!(
        !has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
}

/// Ein Plug-in für eine ältere Fassung der Schnittstelle steht in der Liste; die Details zeigen
/// die Meldung statt der Einstellungen, es startet nicht.
#[test]
fn addins_shows_incompatible_message() {
    let places = orte("api-alt", &[], &["test-faelle"]);
    let toml = places.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(text.contains("api = \"1.1\""), "{text}");
    std::fs::write(&toml, text.replace("api = \"1.1\"", "api = \"0.4\"")).unwrap();
    let mut h = harness("api-alt", places, Config::default());
    assert_eq!(
        entry_state(&h, FAELLE),
        Some(EntryState::Incompatible { api: "0.4".into() })
    );
    bild(&mut h, vec![]);
    let seen = waehlen(&mut h, FAELLE);
    let message = "Dieses Plug-in ist für die Schnittstelle 0.4 gebaut; PlanoraCAD braucht 1.1. \
                   Bitte eine neue Fassung des Plug-ins installieren.";
    assert!(
        seen.iter().any(|s| s.text.contains(message)),
        "Meldung fehlt: {}",
        join(&seen)
    );
    assert!(
        !has(&seen, &planora_app::addins_window::settings_label()),
        "{}",
        join(&seen)
    );
    // Der Schalter lässt sich nicht einschalten: es bleibt unverträglich.
    schalten(&mut h, FAELLE);
    bild(&mut h, vec![]);
    assert_eq!(
        entry_state(&h, FAELLE),
        Some(EntryState::Incompatible { api: "0.4".into() })
    );
}

/// Ein Plug-in-Ordner, der da ist, sich aber nicht lesen lässt, steht als Hinweis im Fenster
/// (sonst hieße es nur „Keine Plug-ins gefunden.“).
#[test]
fn unreadable_folder_is_reported() {
    let places = orte("unlesbar", &[], &[]);
    std::fs::remove_dir_all(&places.user).unwrap();
    std::fs::write(&places.user, b"keine Ordner").unwrap();
    let mut h = harness("unlesbar", places, Config::default());
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Keine Plug-ins gefunden."), "{}", join(&seen));
    assert!(
        seen.iter().any(|s| s
            .text
            .starts_with("Der Ordner der installierten Plug-ins lässt sich nicht lesen:")),
        "{}",
        join(&seen)
    );
}

/// Die Einstellungen verwalten keine Plug-ins mehr; ihr Abschnitt „Plug-ins“ hat nur noch den
/// Schalter „Entwicklermodus“ (Etappe 7, Task 12).
#[test]
fn settings_window_has_no_plugin_section() {
    let mut h = harness(
        "einstellungen",
        orte("einstellungen", &[], &["test-faelle"]),
        Config::default(),
    );
    h.w.close();
    let mut settings = planora_app::settings_window::SettingsWindow::default();
    settings.open(false);
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
        ..Default::default()
    };
    let mut seen = Vec::new();
    for _ in 0..3 {
        let out = h.ctx.run_ui(raw.clone(), |ui| {
            let ctx = ui.ctx().clone();
            settings.show_in(&ctx, &mut h.ws);
        });
        seen = collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }
    assert!(has(&seen, "Tastenkürzel"), "{}", join(&seen));
    assert!(has(&seen, "Entwicklermodus"), "{}", join(&seen));
    for text in ["Test-Fälle", "Aus Datei…", "Repo-Link", "Aus Ordner laden…"] {
        assert!(!has(&seen, text), "„{text}“: {}", join(&seen));
    }
}

// --- Fix-Runde 1: Rechte bei Entfernen und Ersetzen -------------------------------------------

fn netz_erlaubt() -> Config {
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
        PluginConfig {
            enabled: true,
            rights: BTreeMap::from([("net".to_string(), "allowed".to_string())]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: vec!["example.org".to_string()],
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    config
}

fn net_state(h: &H) -> Option<Grant> {
    h.ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .rights
        .state(Right::Net)
}

#[test]
fn remove_then_reinstall_has_no_grants() {
    let mut h = harness(
        "neu-ohne-rechte",
        orte("neu-ohne-rechte", &[], &["test-faelle"]),
        netz_erlaubt(),
    );
    assert_eq!(net_state(&h), Some(Grant::Allowed));
    plugins::remove(&mut h.ws, FAELLE);
    assert!(!h.ws.config.plugins.contains_key(FAELLE));
    assert_eq!(gespeichert(&h, FAELLE), None, "ganzer Eintrag gelöscht");
    warten(&mut h);
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    assert_eq!(
        h.ws.plugins.install.as_ref().unwrap().grants,
        vec![(Right::Net, None)]
    );
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
    assert!(has(&seen, "Das Programm fragt beim ersten Gebrauch nach."));
    klick(&mut h, &seen, "Installieren");
    warten(&mut h);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    assert_eq!(net_state(&h), None, "fragt wieder");
    assert_eq!(gespeichert(&h, FAELLE), None);
}

#[test]
fn fresh_install_ignores_stale_config() {
    // Kein Fundort, aber ein alter Eintrag in der Konfiguration (etwa von Hand entfernt).
    let mut h = harness(
        "alter-eintrag",
        orte("alter-eintrag", &[], &[]),
        netz_erlaubt(),
    );
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    assert_eq!(
        h.ws.plugins.install.as_ref().unwrap().grants,
        vec![(Right::Net, None)]
    );
    assert!(h.ws.plugins.install_offered(&mut h.ws.config));
    warten(&mut h);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    assert_eq!(net_state(&h), None);
    assert!(!h.ws.config.plugins.contains_key(FAELLE));
}

#[test]
fn replace_same_author_keeps_grants_and_restarts() {
    let mut h = harness(
        "ersetzen-rechte",
        orte("ersetzen-rechte", &[], &["test-faelle"]),
        netz_erlaubt(),
    );
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    assert_eq!(
        h.ws.plugins.install.as_ref().unwrap().grants,
        vec![(Right::Net, Some(Grant::Allowed))]
    );
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "bereits erlaubt"), "{}", join(&seen));
    assert!(
        !has(&seen, "Das Programm fragt beim ersten Gebrauch nach."),
        "nichts mehr zu fragen"
    );
    assert!(has(&seen, "Version 0.1.0 ersetzen durch Version 0.1.0?"));
    // Gleiche Version: startet trotzdem neu, damit der neue Code läuft.
    assert!(h.ws.plugins.install_offered(&mut h.ws.config));
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Loading));
    warten(&mut h);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    assert_eq!(net_state(&h), Some(Grant::Allowed));
}

#[test]
fn dialog_shows_dropped_grants() {
    let mut h = harness(
        "ersetzen-anzeige",
        orte("ersetzen-anzeige", &[], &["test-faelle"]),
        netz_erlaubt(),
    );
    // Anderer Autor: alles wird wieder gefragt.
    let mut pkg = paket("test-faelle");
    pkg.manifest.author = "Jemand anders".to_string();
    h.ws.plugins.offer_install(pkg, None);
    assert_eq!(
        h.ws.plugins.install.as_ref().unwrap().grants,
        vec![(Right::Net, None)]
    );
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
    assert!(!has(&seen, "bereits erlaubt"));
    // Andere Rechner: `net` wird wieder gefragt; nur anders geschrieben: bleibt.
    let mut pkg = paket("test-faelle");
    pkg.manifest.net_hosts = vec!["example.com".to_string()];
    h.ws.plugins.offer_install(pkg, None);
    assert_eq!(
        h.ws.plugins.install.as_ref().unwrap().grants,
        vec![(Right::Net, None)]
    );
    let mut pkg = paket("test-faelle");
    pkg.manifest.net_hosts = vec!["Example.ORG".to_string()];
    h.ws.plugins.offer_install(pkg, None);
    assert_eq!(
        h.ws.plugins.install.as_ref().unwrap().grants,
        vec![(Right::Net, Some(Grant::Allowed))]
    );
}

#[test]
fn removed_user_copy_leaves_bundled_without_grants() {
    let mut h = harness(
        "mitgeliefert-ohne-rechte",
        orte(
            "mitgeliefert-ohne-rechte",
            &["test-faelle"],
            &["test-faelle"],
        ),
        netz_erlaubt(),
    );
    let e =
        h.ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
    assert_eq!(e.found[e.active.unwrap()].origin, Origin::User);
    assert_eq!(net_state(&h), Some(Grant::Allowed));
    plugins::remove(&mut h.ws, FAELLE);
    warten(&mut h);
    let e =
        h.ws.plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
    assert_eq!(e.found.len(), 1);
    assert_eq!(e.found[0].origin, Origin::Bundled);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    assert_eq!(net_state(&h), None);
    assert_eq!(gespeichert(&h, FAELLE), None);
}

#[test]
fn install_locked_while_prompt_open() {
    let mut h = harness("gesperrt", orte("gesperrt", &[], &[]), Config::default());
    h.ws.prompt = Some(Prompt::Notice("offen".to_string()));
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    let seen = bild(&mut h, vec![]);
    klick(&mut h, &seen, "Installieren");
    assert!(h.ws.plugins.install.is_some(), "gesperrt");
    assert_eq!(entry_state(&h, FAELLE), None);
    // Grund beim Überfahren (Tooltips brauchen vergehende Zeit).
    h.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    let at = seen
        .iter()
        .rev()
        .find(|s| s.text == "Installieren")
        .unwrap()
        .rect
        .center();
    let mut hovered = Vec::new();
    for i in 0..10 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
            events: vec![Event::PointerMoved(at)],
            time: Some(100.0 + f64::from(i) * 0.1),
            ..Default::default()
        };
        let (ws, w) = (&mut h.ws, &mut h.w);
        let out = h.ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx().clone();
            w.show_in(&ctx, ws);
            plugins::show(&ctx, ws);
        });
        hovered = collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }
    assert!(
        has(&hovered, "Zuerst die offene Rückfrage beantworten."),
        "{}",
        join(&hovered)
    );
    // Rückfrage beantwortet: jetzt geht es.
    h.ws.prompt = None;
    let seen = bild(&mut h, vec![]);
    klick(&mut h, &seen, "Installieren");
    assert!(h.ws.plugins.install.is_none());
    warten(&mut h);
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
}

/// Handtest F1: Beispiel-Hallo ausschalten, Test-Fälle entfernen, Programm neu starten (neues
/// `Plugins::new` auf denselben Ordnern und der geschriebenen Konfiguration). Das ausgeschaltete
/// Plug-in bleibt in der Liste (Haken aus) und sein Zustand in der Datei.
#[test]
fn disabled_plugin_survives_remove_and_restart() {
    let places = orte("aus-bleibt", &[], &["beispiel-hallo", "test-faelle"]);
    let mut h = harness("aus-bleibt", places.clone(), Config::default());
    assert_eq!(entry_state(&h, HALLO), Some(EntryState::Running));
    schalten(&mut h, HALLO);
    assert_eq!(entry_state(&h, HALLO), Some(EntryState::Off));
    assert_eq!(
        gespeichert(&h, HALLO).map(|c| c.enabled),
        Some(false),
        "Ausschalten gleich gespeichert"
    );
    plugins::remove(&mut h.ws, FAELLE);
    warten(&mut h);
    assert_eq!(
        gespeichert(&h, HALLO).map(|c| c.enabled),
        Some(false),
        "Entfernen eines anderen ändert nichts"
    );
    // Neustart: das alte Programm endet, das neue liest Ordner und Datei.
    let config_path = h.ws.config_path.clone();
    drop(h);
    let mut ws = Workspace::new(None, Config::load_from(&config_path));
    ws.config_path = config_path;
    ws.plugins = Plugins::new(places, &ws.config);
    ws.plugins.host.set_language("de");
    let mut w = AddinsWindow::default();
    w.open();
    let mut h = H {
        ws,
        ctx: fresh_ctx(),
        w,
        size: vec2(1920.0, 1080.0),
    };
    let seen = warten(&mut h);
    assert_eq!(entry_state(&h, HALLO), Some(EntryState::Off));
    assert_eq!(entry_state(&h, FAELLE), None);
    assert!(has(&seen, "Beispiel-Hallo"), "{}", join(&seen));
    assert!(!has(&seen, "Keine Plug-ins gefunden."), "{}", join(&seen));
    assert_eq!(gespeichert(&h, HALLO).map(|c| c.enabled), Some(false));
    // Das Protokoll sagt, wie viele Plug-ins der Start gefunden hat (eine leere Liste fällt so
    // im Protokoll auf).
    assert!(
        planora_app::diag::recent_lines(planora_app::diag::RING_LINES)
            .iter()
            .any(|l| l.ends_with("Plug-ins found: 1 (installed: 1, switched off: 1)")),
        "{:?}",
        planora_app::diag::recent_lines(20)
    );
}

/// Wie [`disabled_plugin_survives_remove_and_restart`], aber wie im Handtest: Test-Fälle ist
/// vorher dreimal abgestürzt (angehalten), dann erst wird Beispiel-Hallo ausgeschaltet.
#[test]
fn disabled_plugin_survives_remove_of_stopped_plugin() {
    let places = orte("aus-bleibt-2", &[], &["beispiel-hallo", "test-faelle"]);
    let mut h = harness("aus-bleibt-2", places.clone(), Config::default());
    for _ in 0..3 {
        h.ws.plugins.host.run_command(FAELLE, "panik");
        let start = Instant::now();
        while !matches!(
            entry_state(&h, FAELLE),
            Some(EntryState::Failed(_) | EntryState::Stopped)
        ) {
            bild(&mut h, vec![]);
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
        }
        h.ws.plugins.restart(FAELLE);
        warten(&mut h);
    }
    schalten(&mut h, HALLO);
    assert_eq!(gespeichert(&h, HALLO).map(|c| c.enabled), Some(false));
    plugins::remove(&mut h.ws, FAELLE);
    warten(&mut h);
    assert_eq!(gespeichert(&h, HALLO).map(|c| c.enabled), Some(false));
    let config_path = h.ws.config_path.clone();
    drop(h);
    let mut ws = Workspace::new(None, Config::load_from(&config_path));
    ws.config_path = config_path;
    ws.plugins = Plugins::new(places, &ws.config);
    assert_eq!(
        ws.plugins
            .host
            .entries()
            .iter()
            .map(|e| (e.id.clone(), e.state.clone()))
            .collect::<Vec<_>>(),
        vec![(HALLO.to_string(), EntryState::Off)]
    );
}

// ---------------------------------------------------------------------------------------------
// Plug-in-Katalog Task 3: der Reiter „Katalog“. Das Netz ist eine Nachbildung (Antworten je
// Adresse aus einer Tabelle); die Adresse des Katalog-Repos ist fest, darum laufen diese Tests
// nacheinander (`REIHE`). Zwischenspeicher und Konfiguration liegen in Temp.
// ---------------------------------------------------------------------------------------------

type Answer = Result<(u16, Vec<u8>), String>;

static REIHE: Mutex<()> = Mutex::new(());
static NETZ: Mutex<Vec<(String, Answer)>> = Mutex::new(Vec::new());
static GEFRAGT: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Kein Netz: jede Frage scheitert.
static NETZ_AUS: Mutex<bool> = Mutex::new(false);

const KATALOG_TAG: &str = "katalog-1";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn antwort(url: &str, a: Answer) {
    let mut netz = lock(&NETZ);
    netz.retain(|(u, _)| u != url);
    netz.push((url.to_string(), a));
}

fn netz(url: &str, max: u64, _timeout: Duration) -> Answer {
    lock(&GEFRAGT).push(url.to_string());
    if *lock(&NETZ_AUS) {
        return Err("keine Verbindung".to_string());
    }
    let found = lock(&NETZ)
        .iter()
        .find(|(u, _)| u == url)
        .map(|(_, a)| a.clone());
    match found {
        Some(Ok((_, body))) if body.len() as u64 > max => Err("zu groß".to_string()),
        Some(a) => a,
        None => Ok((404, b"Not Found".to_vec())),
    }
}

fn gefragt(url: &str) -> usize {
    lock(&GEFRAGT).iter().filter(|u| u.as_str() == url).count()
}

/// Sperrt die Reihe und leert die Nachbildung.
fn netz_anfang() -> MutexGuard<'static, ()> {
    let g = lock(&REIHE);
    lock(&NETZ).clear();
    lock(&GEFRAGT).clear();
    *lock(&NETZ_AUS) = false;
    g
}

fn katalog_asset(name: &str) -> String {
    format!(
        "https://github.com/{}/{}/releases/download/{KATALOG_TAG}/{name}",
        planora_update::catalog::CATALOG_OWNER,
        planora_update::catalog::CATALOG_REPO
    )
}

/// Ein Eintrag der `katalog.json`: Kennung, Name (de), Beschreibung (de), Kategorie, Repo.
type Eintrag = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    String,
);

/// Legt ein Katalog-Release mit `text` als `katalog.json` in die Nachbildung.
fn katalog_text(text: &str) {
    let release = format!(
        "{{\"tag_name\":\"{KATALOG_TAG}\",\"draft\":false,\"assets\":[{{\"name\":\"katalog.json\",\
         \"browser_download_url\":\"{}\",\"size\":{}}}]}}",
        katalog_asset("katalog.json"),
        text.len()
    );
    antwort(
        &planora_update::catalog::latest_release_url(),
        Ok((200, release.into_bytes())),
    );
    antwort(
        &katalog_asset("katalog.json"),
        Ok((200, text.as_bytes().to_vec())),
    );
}

/// Legt ein Katalog-Release mit diesen Einträgen (Format `format`) in die Nachbildung.
fn katalog_release(format: u32, entries: &[Eintrag]) {
    let list: Vec<String> = entries
        .iter()
        .map(|(id, name, desc, cat, repo)| {
            format!(
                "{{\"id\":\"{id}\",\"name\":{{\"de\":\"{name}\",\"en\":\"{name}\"}},\
                 \"beschreibung\":{{\"de\":\"{desc}\",\"en\":\"{desc}\"}},\
                 \"kategorie\":\"{cat}\",\"repo\":\"{repo}\"}}"
            )
        })
        .collect();
    katalog_text(&format!(
        "{{\"format\":{format},\"eintraege\":[{}]}}",
        list.join(",")
    ));
}

const HALLO_REPO: &str = "https://github.com/KaelanTesseract/PlanoraCAD-Plugin-Hallo";

/// Zwei Einträge: Elektronik-Helfer (elektronik) und Hallo-Beispiel (beispiele).
fn zwei_eintraege() -> Vec<Eintrag> {
    vec![
        (
            "planora.elektronik-helfer",
            "Elektronik-Helfer",
            "Schaltpläne und Bauteile",
            "elektronik",
            "https://github.com/jemand/elektronik-helfer".to_string(),
        ),
        (
            HALLO,
            "Hallo-Beispiel",
            "Ein kleines Beispiel",
            "beispiele",
            HALLO_REPO.to_string(),
        ),
    ]
}

/// Fenster auf dem Reiter „Katalog“ mit der Nachbildung als Netz; wartet, bis nichts mehr lädt.
fn katalog_harness(name: &str, places: Places) -> H {
    katalog_harness_mit(name, places, netz)
}

/// Wie [`katalog_harness`] mit dem Netzweg `fetch` (er gilt schon für die Details des ersten
/// Eintrags, die das Fenster beim Öffnen holt).
fn katalog_harness_mit(
    name: &str,
    places: Places,
    fetch: planora_app::plugin_repo::RepoFetch,
) -> H {
    let mut h = harness(name, places, Config::default());
    h.ws.plugins.repo_fetch = fetch;
    h.w.open_at(AddinsTab::Catalog);
    katalog_warten(&mut h);
    h
}

/// Bilder, bis der Katalog fest ruht ([`Plugins::settled`]: geladen und gezeigt, Details des
/// gezeigten Eintrags da, kein Holen und kein Prüfen). Die 60 s sind nur ein Fehlerwächter.
///
/// [`Plugins::settled`]: planora_app::plugins::Plugins::settled
fn katalog_warten(h: &mut H) -> Vec<Seen> {
    let start = Instant::now();
    loop {
        bild(h, vec![]);
        // Erst ein Bild, das schon im Ruhezustand gezeichnet wurde, zeigt dessen Stand (das
        // Ergebnis eines Abrufs wird erst nach dem Zeichnen abgeholt).
        if h.ws.plugins.settled() {
            let seen = bild(h, vec![]);
            if h.ws.plugins.settled() {
                return seen;
            }
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Bilder, bis `bedingung` für die gezeichneten Texte gilt (je Bild geprüft, höchstens 5 s);
/// sonst scheitert der Test mit `was` und dem letzten Bild.
fn katalog_bis(h: &mut H, was: &str, bedingung: impl Fn(&[Seen]) -> bool) -> Vec<Seen> {
    let start = Instant::now();
    loop {
        let seen = bild(h, vec![]);
        if bedingung(&seen) {
            return seen;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{was}: nach 5 s nicht erreicht; {}",
            join(&seen)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn leere_orte(name: &str) -> Places {
    orte(name, &[], &[])
}

#[test]
fn catalog_tab_lists_entries() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-liste", leere_orte("kat-liste"));
    let seen = bild(&mut h, vec![]);
    assert_eq!(h.w.tab(), AddinsTab::Catalog);
    for text in [
        "Installiert",
        "Katalog",
        "Elektronik-Helfer",
        "Hallo-Beispiel",
        "Elektronik",
        "Beispiele",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    // Der Reiter „Installiert“ bringt die bisherige Ansicht zurück.
    klick(&mut h, &seen, "Installiert");
    assert_eq!(h.w.tab(), AddinsTab::Installed);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Keine Plug-ins gefunden."), "{}", join(&seen));
    assert!(!has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
}

/// Der Reiter „Installiert“ zeigt die Beschreibung aus dem Katalog in der Sprache der Oberfläche
/// (`plugin.toml` hat nur eine); ohne Katalogeintrag bleibt die aus dem Manifest.
#[test]
fn installed_description_follows_ui_language() {
    let _g = netz_anfang();
    katalog_text(&format!(
        "{{\"format\":1,\"eintraege\":[{{\"id\":\"{HALLO}\",\
         \"name\":{{\"de\":\"Hallo-Beispiel\",\"en\":\"Hello example\"}},\
         \"beschreibung\":{{\"de\":\"Sagt auf Deutsch Hallo\",\"en\":\"Says hello in English\"}},\
         \"kategorie\":\"beispiele\",\"repo\":\"{HALLO_REPO}\"}}]}}"
    ));
    let mut h = katalog_harness_mit(
        "kat-sprache",
        orte("kat-sprache", &[], &["beispiel-hallo"]),
        netz,
    );
    let manifest = h.ws.plugins.host.entries()[0].found[0]
        .manifest
        .description
        .clone();
    assert!(!manifest.is_empty());
    // Hier steht „Installiert“ auch als Knopf in den Katalogdetails: den Reiter direkt wählen.
    h.w.open_at(AddinsTab::Installed);
    assert_eq!(h.w.tab(), AddinsTab::Installed);
    waehlen(&mut h, HALLO);
    // Englische Oberfläche: der englische Katalogtext, nicht der deutsche aus dem Manifest.
    planora_i18n::with_lang(&planora_i18n::english(), || {
        let seen = bild(&mut h, vec![]);
        assert!(
            in_details(&h, &seen, "Says hello in English"),
            "{}",
            join(&seen)
        );
        assert!(!has(&seen, "Sagt auf Deutsch Hallo"), "{}", join(&seen));
        assert!(!has(&seen, &manifest), "{}", join(&seen));
    });
    // Deutsche Oberfläche: der deutsche Katalogtext.
    let seen = bild(&mut h, vec![]);
    assert!(
        in_details(&h, &seen, "Sagt auf Deutsch Hallo"),
        "{}",
        join(&seen)
    );
    assert!(!has(&seen, "Says hello in English"), "{}", join(&seen));
}

/// Ohne Katalog zeigt der Reiter „Installiert“ die Beschreibung aus dem Manifest.
#[test]
fn installed_description_without_catalog_uses_manifest() {
    let mut h = harness(
        "kat-ohne",
        orte("kat-ohne", &[], &["beispiel-hallo"]),
        Config::default(),
    );
    let manifest = h.ws.plugins.host.entries()[0].found[0]
        .manifest
        .description
        .clone();
    waehlen(&mut h, HALLO);
    planora_i18n::with_lang(&planora_i18n::english(), || {
        let seen = bild(&mut h, vec![]);
        assert!(in_details(&h, &seen, &manifest), "{}", join(&seen));
    });
}

#[test]
fn switching_to_catalog_requests_it() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = harness("kat-wechsel", leere_orte("kat-wechsel"), Config::default());
    h.ws.plugins.repo_fetch = netz;
    let seen = bild(&mut h, vec![]);
    assert_eq!(h.w.tab(), AddinsTab::Installed);
    assert_eq!(gefragt(&planora_update::catalog::latest_release_url()), 0);
    klick(&mut h, &seen, "Katalog");
    assert_eq!(h.w.tab(), AddinsTab::Catalog);
    katalog_warten(&mut h);
    assert_eq!(gefragt(&planora_update::catalog::latest_release_url()), 1);
}

#[test]
fn search_filters() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-suche", leere_orte("kat-suche"));
    h.w.set_search("ELEK");
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Elektronik-Helfer"), "{}", join(&seen));
    assert!(!has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    // Auch die Beschreibung zählt, ohne Groß/Klein.
    h.w.set_search("kleines bei");
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    assert!(!has(&seen, "Elektronik-Helfer"), "{}", join(&seen));
    h.w.set_search("gibtesnicht");
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "Keine passenden Plug-ins gefunden."),
        "{}",
        join(&seen)
    );
}

#[test]
fn category_filter() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-kategorie", leere_orte("kat-kategorie"));
    assert_eq!(h.w.categories(&h.ws.plugins), ["elektronik", "beispiele"]);
    h.w.set_category(Some("beispiele"));
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    assert!(!has(&seen, "Elektronik-Helfer"), "{}", join(&seen));
    h.w.set_category(None);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Elektronik-Helfer"), "{}", join(&seen));
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
}

#[test]
fn unknown_category_is_other() {
    let _g = netz_anfang();
    katalog_release(
        1,
        &[(
            "planora.seltsam",
            "Seltsam",
            "x",
            "voellig-unbekannt",
            "https://github.com/jemand/seltsam".to_string(),
        )],
    );
    let mut h = katalog_harness("kat-sonstiges", leere_orte("kat-sonstiges"));
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Sonstiges"), "{}", join(&seen));
    assert!(!has(&seen, "voellig-unbekannt"), "{}", join(&seen));
}

#[test]
fn details_show_source_and_rights_note() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-details", leere_orte("kat-details"));
    h.w.select_catalog(HALLO);
    // Das Repo antwortet nicht (404): nach dem Abruf bleibt die Katalogangabe.
    let seen = katalog_warten(&mut h);
    for text in [
        "Ein kleines Beispiel",
        "Kategorie: Beispiele",
        &format!("Quelle: {HALLO_REPO}"),
        "Neueste Version: –",
        "Rechte werden beim Installieren angezeigt",
        "Installieren",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
}

#[test]
fn install_button_starts_link_install() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-install", leere_orte("kat-install"));
    h.w.select_catalog(HALLO);
    // Die Details holen beim Öffnen schon einmal aus demselben Repo; gezählt wird erst der Klick.
    let seen = katalog_warten(&mut h);
    lock(&GEFRAGT).clear();
    klick(&mut h, &seen, "Installieren");
    // Der Abruf läuft für die Adresse des Katalogeintrags.
    katalog_warten(&mut h);
    let url = "https://api.github.com/repos/KaelanTesseract/PlanoraCAD-Plugin-Hallo/releases?per_page=100";
    assert_eq!(gefragt(url), 1, "{:?}", lock(&GEFRAGT));
}

/// Hallo-Beispiel (0.3.0) ist installiert; `owner` ist sein Repo.
fn installiert_aus_katalog(name: &str, owner: &str, catalog: bool) -> Places {
    let p = leere_orte(name);
    plugin_places::install(
        &p,
        &paket("beispiel-hallo"),
        Some(&Provenance {
            link: format!("https://github.com/{owner}/hallo"),
            tag: "v0.3.0".to_string(),
            catalog,
        }),
    )
    .unwrap();
    p
}

fn hallo_eintrag(owner: &str) -> Vec<Eintrag> {
    vec![(
        HALLO,
        "Hallo-Beispiel",
        "Ein kleines Beispiel",
        "beispiele",
        format!("https://github.com/{owner}/hallo"),
    )]
}

#[test]
fn installed_shows_installed() {
    let _g = netz_anfang();
    katalog_release(1, &hallo_eintrag("kat-inst"));
    let mut h = katalog_harness(
        "kat-installiert",
        installiert_aus_katalog("kat-installiert", "kat-inst", true),
    );
    h.w.select_catalog(HALLO);
    let seen = katalog_warten(&mut h);
    assert!(has(&seen, "Neueste Version: 0.3.0"), "{}", join(&seen));
    assert!(!in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    assert!(
        !seen.iter().any(|s| s.text.starts_with("Aktualisieren auf")),
        "{}",
        join(&seen)
    );
    // Der Reiter „Installiert“ und der abgeschaltete Knopf „Installiert“.
    let n = seen.iter().filter(|s| s.text == "Installiert").count();
    assert_eq!(n, 2, "{}", join(&seen));
    // Ein Klick auf den Knopf tut nichts.
    klick(&mut h, &seen, "Installiert");
    assert!(!h.ws.plugins.is_fetching());
    assert_eq!(h.w.tab(), AddinsTab::Catalog);
}

/// Review Focus 5: ist ein Update gefunden, steht statt „Installiert“ „Aktualisieren auf …“
/// und der Knopf öffnet den bestehenden Aktualisieren-Dialog.
#[test]
fn update_shows_update_button() {
    let _g = netz_anfang();
    let owner = "kat-upd";
    katalog_release(1, &hallo_eintrag(owner));
    // Ein Release v0.4.0 des Plug-ins in der Nachbildung.
    let neu = paket_version("0.4.0");
    let name = "hallo.pcplugin";
    let pkg_url = format!("https://github.com/{owner}/hallo/releases/download/v0.4.0/{name}");
    antwort(&pkg_url, Ok((200, neu.clone())));
    let sum_url = format!("{pkg_url}.sha256");
    let summe = format!("{}  {name}\n", planora_update::sha256::hex_digest(&neu));
    antwort(&sum_url, Ok((200, summe.into_bytes())));
    let json = format!(
        "[{{\"tag_name\":\"v0.4.0\",\"draft\":false,\"prerelease\":false,\"body\":\"Neu\",\
         \"assets\":[{{\"name\":\"{name}\",\"browser_download_url\":\"{pkg_url}\",\"size\":{}}},\
         {{\"name\":\"{name}.sha256\",\"browser_download_url\":\"{sum_url}\",\"size\":80}}]}}]",
        neu.len()
    );
    antwort(
        &format!("https://api.github.com/repos/{owner}/hallo/releases?per_page=100"),
        Ok((200, json.into_bytes())),
    );
    let mut h = katalog_harness(
        "kat-update",
        installiert_aus_katalog("kat-update", owner, true),
    );
    h.ws.plugins.check_updates(true);
    katalog_warten(&mut h);
    assert_eq!(h.ws.plugins.updates().len(), 1);
    h.w.select_catalog(HALLO);
    let seen = katalog_warten(&mut h);
    assert!(has(&seen, "Aktualisieren auf 0.4.0"), "{}", join(&seen));
    assert!(has(&seen, "Neueste Version: 0.4.0"), "{}", join(&seen));
    assert!(!in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    klick(&mut h, &seen, "Aktualisieren auf 0.4.0");
    assert_eq!(h.ws.plugins.update_dialog.as_deref(), Some(HALLO));
}

/// Der Katalog kennt das `api` erst nach dem Herunterladen: ein Paket für eine andere Fassung
/// wird abgelehnt, die Katalogzeile zeigt danach die Meldung statt „Installieren“.
/// Legt ein Release `v<version>` des Repos `owner/hallo` mit dem Paket `paket` in die Nachbildung.
fn repo_release(owner: &str, version: &str, paket: &[u8]) {
    repo_release_in(&format!("{owner}/hallo"), version, paket);
}

/// Wie [`repo_release`] für das Repo `<Eigentümer>/<Name>`.
fn repo_release_in(repo: &str, version: &str, paket: &[u8]) {
    let name = "hallo.pcplugin";
    let pkg_url = format!("https://github.com/{repo}/releases/download/v{version}/{name}");
    antwort(&pkg_url, Ok((200, paket.to_vec())));
    let sum_url = format!("{pkg_url}.sha256");
    let summe = format!("{}  {name}\n", planora_update::sha256::hex_digest(paket));
    antwort(&sum_url, Ok((200, summe.into_bytes())));
    let json = format!(
        "[{{\"tag_name\":\"v{version}\",\"draft\":false,\"prerelease\":false,\"body\":\"Neu\",\
         \"assets\":[{{\"name\":\"{name}\",\"browser_download_url\":\"{pkg_url}\",\"size\":{}}},\
         {{\"name\":\"{name}.sha256\",\"browser_download_url\":\"{sum_url}\",\"size\":80}}]}}]",
        paket.len()
    );
    antwort(
        &format!("https://api.github.com/repos/{repo}/releases?per_page=100"),
        Ok((200, json.into_bytes())),
    );
}

/// Wie [`netz`], aber die Release-Liste der Plug-in-Repos fehlt (404): die Details des Katalogs
/// bleiben bei der Katalogangabe.
fn netz_ohne_repo(url: &str, max: u64, timeout: Duration) -> Answer {
    if url.contains("/releases?per_page=") {
        lock(&GEFRAGT).push(url.to_string());
        return Ok((404, b"Not Found".to_vec()));
    }
    netz(url, max, timeout)
}

/// Der Katalog kennt das `api` erst nach dem Herunterladen: ein Paket für eine andere Fassung
/// wird abgelehnt, die Katalogzeile zeigt danach die Meldung statt „Installieren“. (Die Details
/// holen das Paket beim Öffnen schon; hier fehlen sie, damit der Weg über „Installieren“ allein
/// geprüft wird.)
#[test]
fn catalog_row_shows_incompatible_after_download() {
    let _g = netz_anfang();
    let owner = "kat-alt";
    katalog_release(1, &hallo_eintrag(owner));
    repo_release(owner, "0.3.0", &paket_mit_api("0.3.0", "0.4"));
    let mut h = katalog_harness_mit("kat-alt", leere_orte("kat-alt"), netz_ohne_repo);
    h.w.select_catalog(HALLO);
    katalog_warten(&mut h);
    h.ws.plugins.repo_fetch = netz;
    let seen = bild(&mut h, vec![]);
    klick(&mut h, &seen, "Installieren");
    katalog_warten(&mut h);
    let seen = bild(&mut h, vec![]);
    assert!(h.ws.plugins.install.is_none(), "kein Installationsdialog");
    assert!(entry_state(&h, HALLO).is_none(), "nichts installiert");
    assert!(
        seen.iter()
            .any(|s| s.text.contains("für die Schnittstelle 0.4 gebaut")),
        "{}",
        join(&seen)
    );
    assert!(!in_details(&h, &seen, "Installieren"), "{}", join(&seen));
}

/// Ein Paket aus dem Wasm von beispiel-hallo mit der Version `version`.
fn paket_version(version: &str) -> Vec<u8> {
    paket_mit_api(version, "1.1")
}

/// Wie [`paket_version`], mit der Schnittstellenfassung `api` im Manifest.
fn paket_mit_api(version: &str, api: &str) -> Vec<u8> {
    paket_mit_rechten(version, api, "")
}

/// Wie [`paket_mit_api`], mit zusätzlichen Zeilen im Manifest (z. B. `rights = ["net"]`).
fn paket_mit_rechten(version: &str, api: &str, extra: &str) -> Vec<u8> {
    paket_voll(HALLO, version, api, extra)
}

/// Ein Paket mit der Kennung `id` (Wasm von beispiel-hallo).
fn paket_voll(id: &str, version: &str, api: &str, extra: &str) -> Vec<u8> {
    let hallo = paket("beispiel-hallo");
    let toml = format!(
        "id = \"{id}\"\nname = \"Beispiel-Hallo\"\nversion = \"{version}\"\napi = \"{api}\"\n\
         author = \"Dennis Guse\"\nlicense = \"GPL-3.0-only\"\ndescription = \"Test\"\n{extra}"
    );
    let mut zip = planora_exchange::ZipWriter::new(Vec::new());
    zip.add_entry("plugin.toml", &|w| w.write_all(toml.as_bytes()))
        .unwrap();
    zip.add_entry("plugin.wasm", &|w| w.write_all(&hallo.wasm))
        .unwrap();
    for (lang, text) in &hallo.languages {
        zip.add_entry(&format!("languages/{lang}.ftl"), &|w| {
            w.write_all(text.as_bytes())
        })
        .unwrap();
    }
    zip.finish().unwrap()
}

#[test]
fn failed_shows_retry() {
    let _g = netz_anfang();
    // Kein Release in der Nachbildung: 404, kein Zwischenspeicher.
    let mut h = katalog_harness("kat-fehler", leere_orte("kat-fehler"));
    let seen = bild(&mut h, vec![]);
    for text in [
        "Der Katalog konnte nicht geladen werden",
        "Erneut versuchen",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    let url = planora_update::catalog::latest_release_url();
    let vorher = gefragt(&url);
    assert!(vorher >= 1);
    // „Erneut versuchen“ holt sofort neu (auch innerhalb der Wartezeit); jetzt gibt es ihn.
    katalog_release(1, &zwei_eintraege());
    klick(&mut h, &seen, "Erneut versuchen");
    katalog_warten(&mut h);
    assert_eq!(gefragt(&url), vorher + 1);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    assert!(!has(&seen, "Erneut versuchen"), "{}", join(&seen));
}

#[test]
fn offline_hint_shown() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-offline", leere_orte("kat-offline"));
    let seen = bild(&mut h, vec![]);
    assert!(
        !seen.iter().any(|s| s.text.starts_with("offline")),
        "{}",
        join(&seen)
    );
    let fetched = h.ws.plugins.catalog.fetched_at().unwrap();
    // Netz weg, neu holen: der alte Stand bleibt, dazu der Hinweis mit dem Datum.
    *lock(&NETZ_AUS) = true;
    let spaeter = planora_app::update_check::now_unix() + 3600;
    h.ws.plugins.catalog.request(netz, spaeter, true);
    katalog_warten(&mut h);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    let hinweis = format!(
        "offline – Stand vom {}",
        planora_app::local_time::unix_time_text(fetched as i64)
    );
    assert!(has(&seen, &hinweis), "„{hinweis}“ fehlt: {}", join(&seen));
}

#[test]
fn too_new_hint_shown() {
    let _g = netz_anfang();
    katalog_release(99, &zwei_eintraege());
    let mut h = katalog_harness("kat-zu-neu", leere_orte("kat-zu-neu"));
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "Der Katalog braucht eine neuere PlanoraCAD-Version."),
        "{}",
        join(&seen)
    );
    assert!(!has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
}

#[test]
fn empty_name_shows_id() {
    let _g = netz_anfang();
    katalog_text(
        "{\"format\":1,\"eintraege\":[{\"id\":\"planora.ohne-namen\",\"name\":{},\
         \"kategorie\":\"werkzeuge\",\"repo\":\"https://github.com/jemand/ohne-namen\"}]}",
    );
    let mut h = katalog_harness("kat-ohne-namen", leere_orte("kat-ohne-namen"));
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "planora.ohne-namen"), "{}", join(&seen));
}

#[test]
fn catalog_provenance_shown() {
    let _g = netz_anfang();
    let mut h = harness(
        "kat-herkunft",
        installiert_aus_katalog("kat-herkunft", "kat-h", true),
        Config::default(),
    );
    let seen = bild(&mut h, vec![]);
    assert_eq!(h.w.tab(), AddinsTab::Installed);
    assert!(has(&seen, "aus dem Katalog"), "{}", join(&seen));
    // Über einen Link installiert: kein Vermerk.
    let mut h = harness(
        "kat-herkunft-link",
        installiert_aus_katalog("kat-herkunft-link", "kat-h", false),
        Config::default(),
    );
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "aus dem Katalog"), "{}", join(&seen));
}

#[test]
fn layout_1920x1080_fits() {
    let _g = netz_anfang();
    let eintraege: Vec<Eintrag> = (0..30)
        .map(|i| {
            let id: &'static str =
                Box::leak(format!("planora.langer-eintrag-{i}").into_boxed_str());
            (
                id,
                "Ein Plug-in mit einem ziemlich langen Namen für den Katalog",
                "Eine lange Beschreibung, die über mehrere Zeilen umbrechen muss, damit man sieht, \
                 dass nichts aus dem Fenster ragt und alles in der Breite des Fensters bleibt.",
                "elektronik",
                format!("https://github.com/jemand/langer-eintrag-{i}"),
            )
        })
        .collect();
    katalog_release(1, &eintraege);
    let mut h = katalog_harness("kat-layout", leere_orte("kat-layout"));
    let seen = katalog_warten(&mut h);
    let window = h.w.last_rect.unwrap();
    let screen = Rect::from_min_size(Pos2::ZERO, h.size);
    assert!(screen.contains_rect(window), "{window:?}");
    assert!(window.top() >= theme::HEADER_H, "{window:?}");
    for text in [
        "Installiert",
        "Katalog",
        "Installieren",
        "Rechte werden beim Installieren angezeigt",
        "Schließen",
    ] {
        let s = find(&seen, text).unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(&seen)));
        assert!(window.contains_rect(s.rect), "„{text}“ im Fenster");
        assert!(s.clip.contains_rect(s.rect), "„{text}“ ganz zu sehen");
    }
    // Nichts ragt rechts aus dem Fenster.
    for s in &seen {
        if s.clip.intersects(window) && window.intersects(s.rect) {
            assert!(
                s.rect.right() <= window.right() + 0.5,
                "„{}“ ragt rechts heraus",
                s.text
            );
        }
    }
}

/// Symbole: PNG und (Restpunkte Task 13) SVG werden gelesen; unsichere SVG, kaputte und zu große
/// Bilder ergeben `None` (dann steht das Standardsymbol), ein Eintrag mit kaputtem Symbol erscheint
/// trotzdem in der Liste.
#[test]
fn symbols_decode_or_fall_back() {
    use planora_app::addins_window::decode_symbol;
    let png = planora_app::logo::ICON_64;
    let image = decode_symbol(png).expect("PNG lesbar");
    assert_eq!(image.size, [64, 64]);
    let svg = decode_symbol(b"<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24'/>")
        .expect("SVG lesbar");
    assert_eq!(svg.size, [48, 48], "doppelte eigene Größe");
    assert!(
        decode_symbol(b"<svg xmlns='http://www.w3.org/2000/svg'><image href='a.png'/></svg>")
            .is_none(),
        "SVG mit Bild von außen"
    );
    assert!(decode_symbol(&png[..40]).is_none(), "abgeschnitten");
    assert!(decode_symbol(b"kein Bild").is_none());
    // Kopf mit 100000 x 100000 Pixeln: abgelehnt, ohne zu entpacken.
    let mut riesig = png.to_vec();
    riesig[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    riesig[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    assert!(decode_symbol(&riesig).is_none());
}

#[test]
fn broken_symbol_entry_still_listed() {
    let _g = netz_anfang();
    let text = "{\"format\":1,\"eintraege\":[{\"id\":\"planora.mit-symbol\",\
        \"name\":{\"de\":\"Mit Symbol\"},\"kategorie\":\"werkzeuge\",\
        \"repo\":\"https://github.com/jemand/mit-symbol\",\"symbol\":\"s.png\"}]}";
    let release = format!(
        "{{\"tag_name\":\"{KATALOG_TAG}\",\"draft\":false,\"assets\":[\
         {{\"name\":\"katalog.json\",\"browser_download_url\":\"{}\",\"size\":{}}},\
         {{\"name\":\"s.png\",\"browser_download_url\":\"{}\",\"size\":9}}]}}",
        katalog_asset("katalog.json"),
        text.len(),
        katalog_asset("s.png")
    );
    antwort(
        &planora_update::catalog::latest_release_url(),
        Ok((200, release.into_bytes())),
    );
    antwort(
        &katalog_asset("katalog.json"),
        Ok((200, text.as_bytes().to_vec())),
    );
    antwort(&katalog_asset("s.png"), Ok((200, b"kein Bild".to_vec())));
    let mut h = katalog_harness("kat-symbol", leere_orte("kat-symbol"));
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Mit Symbol"), "{}", join(&seen));
}

/// Fix-Runde 1: Symbole über 256 px Kantenlänge gelten als unbrauchbar (Standardsymbol); der
/// Kopf wird vorab geprüft.
#[test]
fn symbol_size_is_capped() {
    use planora_app::addins_window::{SYMBOL_MAX_PIXELS, decode_symbol};
    assert_eq!(SYMBOL_MAX_PIXELS, 256);
    let png = planora_app::logo::ICON_256;
    // Das 256-px-Symbol des Programms liegt genau auf der Grenze und wird gelesen.
    assert_eq!(decode_symbol(png).expect("256 px").size, [256, 256]);
    let mut breit = png.to_vec();
    breit[16..20].copy_from_slice(&257u32.to_be_bytes());
    breit[20..24].copy_from_slice(&1u32.to_be_bytes());
    assert!(decode_symbol(&breit).is_none(), "257 x 1");
    let mut hoch = png.to_vec();
    hoch[16..20].copy_from_slice(&1u32.to_be_bytes());
    hoch[20..24].copy_from_slice(&257u32.to_be_bytes());
    assert!(decode_symbol(&hoch).is_none(), "1 x 257");
}

/// Ein Katalog mit dem Eintrag `id` und dem Symbol `s.png` mit den Bytes `png`.
fn katalog_mit_symbol(png: &[u8]) {
    let text = "{\"format\":1,\"eintraege\":[{\"id\":\"planora.mit-symbol\",\
        \"name\":{\"de\":\"Mit Symbol\"},\"kategorie\":\"werkzeuge\",\
        \"repo\":\"https://github.com/jemand/mit-symbol\",\"symbol\":\"s.png\"}]}";
    let release = format!(
        "{{\"tag_name\":\"{KATALOG_TAG}\",\"draft\":false,\"assets\":[\
         {{\"name\":\"katalog.json\",\"browser_download_url\":\"{}\",\"size\":{}}},\
         {{\"name\":\"s.png\",\"browser_download_url\":\"{}\",\"size\":{}}}]}}",
        katalog_asset("katalog.json"),
        text.len(),
        katalog_asset("s.png"),
        png.len()
    );
    antwort(
        &planora_update::catalog::latest_release_url(),
        Ok((200, release.into_bytes())),
    );
    antwort(
        &katalog_asset("katalog.json"),
        Ok((200, text.as_bytes().to_vec())),
    );
    antwort(&katalog_asset("s.png"), Ok((200, png.to_vec())));
}

/// Fix-Runde 1: ein neuer Stand mit gleichem Symbolnamen und gleicher Länge, aber anderem Inhalt
/// ergibt eine neue Textur (der Zwischenspeicher hängt am Stand, nicht an Name und Länge).
#[test]
fn symbol_texture_refreshed_on_new_catalog() {
    let _g = netz_anfang();
    let alt = planora_app::logo::ICON_64.to_vec();
    // Gleicher Name, gleiche Länge (hier dasselbe Bild): maßgeblich ist der neue Stand, nicht
    // Name und Länge.
    let neu = alt.clone();
    katalog_mit_symbol(&alt);
    let mut h = katalog_harness("kat-textur", leere_orte("kat-textur"));
    bild(&mut h, vec![]);
    let erste = h.w.symbol_texture_id("s.png").expect("Textur");
    // Derselbe Stand: dieselbe Textur.
    bild(&mut h, vec![]);
    assert_eq!(h.w.symbol_texture_id("s.png"), Some(erste));
    // Neuer Stand (anderer Zeitpunkt), gleicher Name, gleiche Länge: neue Textur.
    katalog_mit_symbol(&neu);
    let spaeter = planora_app::update_check::now_unix() + 3600;
    h.ws.plugins.catalog.request(netz, spaeter, true);
    katalog_warten(&mut h);
    bild(&mut h, vec![]);
    let zweite = h.w.symbol_texture_id("s.png").expect("neue Textur");
    assert_ne!(zweite, erste, "alter Stand bleibt nicht stehen");
}

/// Fix-Runde 1: eine gewählte Kategorie, die nach dem Neuladen fehlt, wird zu „Alle“.
#[test]
fn missing_category_resets_to_all() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-kat-weg", leere_orte("kat-kat-weg"));
    h.w.set_category(Some("beispiele"));
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "Elektronik-Helfer"), "{}", join(&seen));
    assert_eq!(h.w.category(), Some("beispiele"));
    // Der neue Stand kennt nur noch Elektronik.
    katalog_release(1, &zwei_eintraege()[..1]);
    let spaeter = planora_app::update_check::now_unix() + 3600;
    h.ws.plugins.catalog.request(netz, spaeter, true);
    katalog_warten(&mut h);
    let seen = bild(&mut h, vec![]);
    assert_eq!(h.w.category(), None);
    assert!(has(&seen, "Elektronik-Helfer"), "{}", join(&seen));
}

/// Ein PNG mit einem Pixel der Farbe `rgba`.
fn png_1x1(rgba: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 1, 1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    out
}

/// Handtest dev.10, Teil 5: Ein dunkles Symbol verschwand im dunklen Design. Es bekommt einen
/// hellen Grund, ein weißes im hellen Design einen dunklen; was sich abhebt, bleibt ohne.
#[test]
fn a_symbol_close_to_the_window_color_gets_a_ground() {
    use egui::Color32;
    use planora_app::{addins_window::symbol_ground, theme};
    for panel in [true, false].map(|d| theme::palette(d).bg_panel) {
        for c in [20, 60, 128, 200, 255].map(Color32::from_gray) {
            let ground = symbol_ground(c, panel);
            let seen = theme::contrast_ratio(c, ground.unwrap_or(panel));
            assert!(seen >= 2.5, "{c:?} auf {panel:?}: {seen}");
        }
    }
    let _g = netz_anfang();
    katalog_mit_symbol(&png_1x1([20, 22, 26, 255]));
    let mut h = katalog_harness("kat-dunkel", leere_orte("kat-dunkel"));
    let grounds = |h: &mut H| {
        let mut n = 0;
        for s in &bild_formen(h, vec![]) {
            if let egui::Shape::Rect(r) = &s.shape
                && r.fill == Color32::from_gray(225)
            {
                n += 1;
            }
        }
        n
    };
    assert_eq!(grounds(&mut h), 1);
}

/// Fix-Runde 2: zwei verschiedene PNG gleicher Länge unter demselben Namen und demselben
/// `fetched_at` ergeben zwei Texturen (der Zwischenspeicher vergleicht den Inhalt, nicht die Länge).
#[test]
fn symbol_texture_follows_content_not_length() {
    let _g = netz_anfang();
    let (rot, blau) = (png_1x1([255, 0, 0, 255]), png_1x1([0, 0, 255, 255]));
    assert_eq!(rot.len(), blau.len());
    assert_ne!(rot, blau);
    katalog_mit_symbol(&rot);
    let mut h = harness("kat-inhalt", leere_orte("kat-inhalt"), Config::default());
    h.ws.plugins.repo_fetch = netz;
    let jetzt = planora_app::update_check::now_unix();
    h.ws.plugins.catalog.request(netz, jetzt, true);
    h.w.open_at(AddinsTab::Catalog);
    katalog_warten(&mut h);
    let erste = h.w.symbol_texture_id("s.png").expect("Textur");
    // Gleicher Zeitpunkt, gleicher Name, gleiche Länge, anderer Inhalt.
    katalog_mit_symbol(&blau);
    h.ws.plugins.catalog.request(netz, jetzt, true);
    katalog_warten(&mut h);
    assert_eq!(h.ws.plugins.catalog.fetched_at(), Some(jetzt));
    let zweite = h.w.symbol_texture_id("s.png").expect("neue Textur");
    assert_ne!(zweite, erste);
}

/// Abschluss: auch bei einem alten Stand (offline oder fehlerhaft) gibt es „Erneut versuchen“;
/// es holt sofort neu, danach ist der Hinweis weg.
#[test]
fn stale_shows_retry() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-alt-erneut", leere_orte("kat-alt-erneut"));
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "Erneut versuchen"), "{}", join(&seen));
    let url = planora_update::catalog::latest_release_url();
    // Offline: alter Stand mit Hinweis und Knopf.
    *lock(&NETZ_AUS) = true;
    let spaeter = planora_app::update_check::now_unix() + 3600;
    h.ws.plugins.catalog.request(netz, spaeter, true);
    katalog_warten(&mut h);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    assert!(has(&seen, "Erneut versuchen"), "{}", join(&seen));
    // Fehlerhaft: ebenso.
    *lock(&NETZ_AUS) = false;
    katalog_text("{ kaputt");
    h.ws.plugins.catalog.request(netz, spaeter + 3600, true);
    katalog_warten(&mut h);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Hallo-Beispiel"), "{}", join(&seen));
    assert!(has(&seen, "Erneut versuchen"), "{}", join(&seen));
    // Wieder in Ordnung: der Knopf holt sofort neu (auch in der Wartezeit).
    katalog_release(1, &zwei_eintraege());
    let vorher = gefragt(&url);
    klick(&mut h, &seen, "Erneut versuchen");
    katalog_warten(&mut h);
    assert_eq!(gefragt(&url), vorher + 1);
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "Erneut versuchen"), "{}", join(&seen));
    assert!(
        !has(&seen, "Der Katalog ist nicht lesbar."),
        "{}",
        join(&seen)
    );
}

/// Hält Anfragen an die Release-Liste von Plug-in-Repos fest, solange es gesetzt ist.
static HALTEN: Mutex<bool> = Mutex::new(false);

fn netz_haelt(url: &str, max: u64, timeout: Duration) -> Answer {
    if url.contains("/releases?per_page=") {
        let start = Instant::now();
        while *lock(&HALTEN) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    netz(url, max, timeout)
}

/// Abschluss: beim Installieren aus dem Katalog steht neben „Wird geholt…“ auch „Abbrechen“,
/// wie im Reiter „Installiert“; es verwirft das Holen.
#[test]
fn catalog_install_can_be_cancelled() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-abbrechen", leere_orte("kat-abbrechen"));
    h.ws.plugins.repo_fetch = netz_haelt;
    *lock(&HALTEN) = true;
    h.w.select_catalog(HALLO);
    let seen = bild(&mut h, vec![]);
    let seen = klick(&mut h, &seen, "Installieren");
    assert!(h.ws.plugins.is_fetching());
    let seen = if has(&seen, "Abbrechen") {
        seen
    } else {
        bild(&mut h, vec![])
    };
    assert!(has(&seen, "Abbrechen"), "{}", join(&seen));
    klick(&mut h, &seen, "Abbrechen");
    *lock(&HALTEN) = false;
    assert!(!h.ws.plugins.is_fetching());
    assert!(h.ws.plugins.install.is_none());
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "Abbrechen"), "{}", join(&seen));
    // Der verworfene Abruf läuft in seinem Faden noch zu Ende (`netz_haelt` lässt ihn jetzt
    // los). Erst danach die Reihe freigeben: sonst zählt der nächste Netztest seine Frage mit
    // (so scheiterte `install_button_starts_link_install` direkt nach diesem Test).
    let url = "https://api.github.com/repos/KaelanTesseract/PlanoraCAD-Plugin-Hallo/releases?per_page=100";
    let start = Instant::now();
    while gefragt(url) == 0 {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "Abruf endet nicht"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Abschluss: ein langer Name wird in der Liste gekürzt („…“); die Liste wird nicht breiter, die
/// Kategorie steht daneben noch in der Liste.
#[test]
fn long_name_truncated_in_list() {
    let _g = netz_anfang();
    let lang =
        "Ein Plug-in mit einem wirklich außerordentlich langen Namen, der nicht in die Liste passt";
    katalog_release(
        1,
        &[(
            "planora.lang",
            lang,
            "Kurz",
            "werkzeuge",
            "https://github.com/jemand/lang".to_string(),
        )],
    );
    let mut h = katalog_harness("kat-lang", leere_orte("kat-lang"));
    let seen = bild(&mut h, vec![]);
    let window = h.w.last_rect.unwrap();
    let install = find(&seen, "Installieren").unwrap_or_else(|| panic!("{}", join(&seen)));
    // Die Liste reicht höchstens bis vor die Details.
    let in_list: Vec<&Seen> = seen
        .iter()
        .filter(|s| s.rect.left() < install.rect.left() && window.contains_rect(s.rect))
        .collect();
    let name = in_list
        .iter()
        .filter(|s| s.text.starts_with("Ein Plug-in mit"))
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .unwrap_or_else(|| panic!("Name fehlt: {}", join(&seen)));
    let category = in_list
        .iter()
        .find(|s| s.text == "Werkzeuge")
        .unwrap_or_else(|| panic!("Kategorie fehlt: {}", join(&seen)));
    assert!(name.rect.width() < 320.0, "Name {:?}", name.rect);
    assert!(
        category.rect.left() >= name.rect.right(),
        "{:?} {:?}",
        name.rect,
        category.rect
    );
    assert!(
        category.rect.right() <= window.left() + 340.0,
        "Liste verbreitert: {:?} (Fenster {:?})",
        category.rect,
        window
    );
}

/// Bilder, bis keine Belegung eines Datenordners mehr gezählt wird (höchstens 60 s).
fn zaehlen_warten(h: &mut H) -> Vec<Seen> {
    let start = Instant::now();
    while h.ws.plugins.is_counting_usage() {
        assert!(start.elapsed() < Duration::from_secs(60), "zählt zu lange");
        bild(h, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    bild(h, vec![]);
    bild(h, vec![])
}

/// Plug-ins Etappe 5, Task 6: die Details zeigen die im Hintergrund gezählte Belegung des eigenen
/// Datenordners (nicht je Bild neu gezählt); „Zwischenspeicher leeren“ leert nur den
/// Zwischenspeicher und zählt neu; Entfernen löscht den Datenordner.
#[test]
fn addins_shows_usage_and_clears_cache() {
    let places = orte("belegung", &[], &["test-faelle"]);
    let ordner = places.data().join(FAELLE);
    std::fs::create_dir_all(ordner.join("data/sub")).unwrap();
    std::fs::create_dir_all(ordner.join("cache")).unwrap();
    std::fs::write(ordner.join("data/sub/a.bin"), vec![1u8; 2_000_000]).unwrap();
    std::fs::write(ordner.join("cache/c.bin"), vec![2u8; 300_000]).unwrap();
    let mut h = harness("belegung", places, Config::default());
    waehlen(&mut h, FAELLE);
    let seen = zaehlen_warten(&mut h);
    let vorher = "Daten: 2,0 MB · Zwischenspeicher: 0,3 MB";
    assert!(has(&seen, vorher), "{}", join(&seen));
    assert_eq!(h.ws.plugins.data_usage(FAELLE), Some((2_000_000, 300_000)));
    // Zwischengespeichert: weitere Bilder zählen nicht neu.
    std::fs::write(ordner.join("data/b.bin"), vec![3u8; 1_000_000]).unwrap();
    for _ in 0..5 {
        bild(&mut h, vec![]);
        assert!(!h.ws.plugins.is_counting_usage());
    }
    assert!(has(&bild(&mut h, vec![]), vorher));
    // „Zwischenspeicher leeren“: Daten bleiben, neu gezählt.
    let seen = bild(&mut h, vec![]);
    klick(&mut h, &seen, "Zwischenspeicher leeren");
    let seen = zaehlen_warten(&mut h);
    assert!(
        has(&seen, "Daten: 3,0 MB · Zwischenspeicher: unter 0,1 MB"),
        "{}",
        join(&seen)
    );
    assert!(!ordner.join("cache/c.bin").exists());
    assert!(ordner.join("cache").is_dir());
    assert!(ordner.join("data/sub/a.bin").is_file());
    assert_eq!(h.ws.plugins.note, None);
    // Englisch.
    planora_i18n::with_lang(&planora_i18n::english(), || {
        assert_eq!(
            planora_app::addins_window::usage_text(12_000_000, 0),
            "Data: 12.0 MB · Cache: under 0.1 MB"
        );
        assert_eq!(
            planora_app::addins_window::clear_cache_label(),
            "Clear cache"
        );
    });
    // Entfernen löscht den Datenordner.
    let mut config = h.ws.config.clone();
    assert!(h.ws.plugins.remove(FAELLE, &mut config));
    // Der Datenordner geht im Hintergrund; `poll` holt das Ende ab.
    let start = std::time::Instant::now();
    while h.ws.plugins.host.has_pending() {
        h.ws.plugins.host.poll();
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!ordner.exists());
    assert_eq!(h.ws.plugins.data_usage(FAELLE), None);
}

// --- Etappe 7, Task 12: Entwicklermodus -------------------------------------------------------

/// `test-faelle` als Entwicklungsordner in Temp (wie `cargo planora build` ihn anlegt).
fn dev_faelle(name: &str) -> PathBuf {
    let dir = common::temp_root(&format!("planora-addins-dev-{name}"))
        .join("target")
        .join("planora")
        .join(FAELLE);
    paket("test-faelle").unpack_to(&dir).unwrap();
    dir
}

/// „Aus Ordner laden…“ steht nur im Entwicklermodus in der Werkzeugleiste; der Schalter in den
/// Einstellungen schaltet ihn um.
#[test]
fn knopf_aus_ordner_nur_im_entwicklermodus() {
    let label = planora_app::addins_window::load_folder_label();
    let mut h = harness("dev-knopf", orte("dev-knopf", &[], &[]), Config::default());
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Aus Datei…"), "{}", join(&seen));
    assert!(!has(&seen, &label), "aus: kein Knopf: {}", join(&seen));
    let mut config = h.ws.config.clone();
    h.ws.plugins.set_dev_mode(true, &mut config);
    h.ws.config = config;
    let seen = bild(&mut h, vec![]);
    assert_eq!(label, "Aus Ordner laden…");
    assert!(has(&seen, &label), "an: Knopf da: {}", join(&seen));
    // Der Knopf öffnet die Auswahl eines Ordners.
    klick(&mut h, &seen, &label);
    assert!(h.w.is_choosing());
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "Ordner des Plug-ins oder seiner Kiste wählen"),
        "{}",
        join(&seen)
    );
}

/// Installiert und Dev mit derselben Kennung: beim Laden und in den Details steht der Hinweis,
/// dass das Entwicklungs-Plug-in Körper des installierten bearbeiten darf (Spec Festlegung 4);
/// Liste und Details zeigen „Entwicklung“ und den Pfad, die Details „Neu laden“,
/// „Bei Änderung neu laden“, „Aus Entwicklermodus entfernen“ und „Installiertes entfernen“
/// (Final-Review: zwei verschiedene Knöpfe, die Rückfrage nennt die Handlung).
#[test]
fn hinweis_bei_gleicher_id() {
    let hinweis = planora_app::addins_window::dev_same_id_text();
    assert_eq!(
        hinweis,
        "Eigene Daten, Einstellungen und Rechte; Körper im Dokument gehören der Kennung – das Entwicklungs-Plug-in kann Körper des installierten bearbeiten."
    );
    let mut config = Config::default();
    config.plugin_dev.enabled = true;
    let mut h = harness(
        "dev-hinweis",
        orte("dev-hinweis", &[], &["test-faelle"]),
        config,
    );
    let dev = dev_faelle("hinweis");
    let seen = waehlen(&mut h, FAELLE);
    assert!(!has(&seen, &hinweis), "nur installiert: kein Hinweis");
    // Wie nach der Wahl in der Ordnerauswahl.
    h.w.load_folder(&mut h.ws, dev.clone());
    assert_eq!(
        h.ws.plugins.note.as_deref(),
        Some(hinweis.as_str()),
        "Meldung beim Laden"
    );
    assert_eq!(h.ws.config.plugin_dev.folders, vec![dev.clone()]);
    let seen = warten(&mut h);
    assert!(
        seen.iter().filter(|s| s.text == hinweis).count() >= 2,
        "oben und in den Details: {}",
        join(&seen)
    );
    for text in [
        "Entwicklung",
        "Neu laden",
        "Bei Änderung neu laden",
        "Aus Entwicklermodus entfernen",
        "Installiertes entfernen",
    ] {
        assert!(has(&seen, text), "„{text}“: {}", join(&seen));
    }
    // Final-Review (Task 12): Die zwei Knöpfe heißen verschieden, kein bloßes „Entfernen“.
    assert!(!has(&seen, "Entfernen"), "{}", join(&seen));
    let pfad = format!("Ordner: {}", planora_app::file_chooser::display_path(&dev));
    assert!(has(&seen, &pfad), "{pfad}: {}", join(&seen));
    // Die Rückfrage zum installierten sagt, was geschieht und dass die Dev-Kopie bleibt.
    let seen = klick(&mut h, &seen, "Installiertes entfernen");
    assert!(
        matches!(&h.ws.prompt, Some(Prompt::RemovePlugin { id, dev_twin: true, .. }) if id == FAELLE),
        "erst die Rückfrage"
    );
    let frage = "Das installierte Plug-in Test-Fälle entfernen? Sein Datenordner wird gelöscht. Die Entwicklungskopie bleibt im Entwicklermodus geladen.";
    assert!(has(&seen, frage), "{}", join(&seen));
    let seen = klick(&mut h, &seen, "Abbrechen");
    assert!(h.ws.prompt.is_none());
    // „Aus Entwicklermodus entfernen“ fragt nicht und löscht nichts.
    klick(&mut h, &seen, "Aus Entwicklermodus entfernen");
    assert!(h.ws.prompt.is_none());
    assert!(h.ws.config.plugin_dev.folders.is_empty());
    assert!(dev.join("plugin.wasm").is_file(), "nichts gelöscht");
    let seen = warten(&mut h);
    assert!(!has(&seen, &hinweis), "{}", join(&seen));
    let seen = waehlen(&mut h, FAELLE);
    assert!(has(&seen, "Entfernen"), "nur installiert: {}", join(&seen));
    assert!(!has(&seen, "Installiertes entfernen"), "{}", join(&seen));
}

/// Fix-Runde 1 (I1, Review Focus 4): Fehlt der Dev-Ordner (etwa nach `cargo clean`) und läuft
/// das installierte derselben Kennung, bleiben „Entwicklung“, der Pfad, „Neu laden“ und
/// „Entfernen“ zu sehen; nach dem neuen Bau lädt „Neu laden“ wieder die Dev-Kopie.
#[test]
fn neu_laden_bleibt_bei_fehlendem_dev_ordner() {
    let mut config = Config::default();
    config.plugin_dev.enabled = true;
    let mut h = harness("dev-weg", orte("dev-weg", &[], &["test-faelle"]), config);
    let dev = dev_faelle("weg");
    h.w.load_folder(&mut h.ws, dev.clone());
    warten(&mut h);
    let ist_dev = |h: &H| h.ws.plugins.entry(FAELLE).is_some_and(|e| e.is_dev());
    assert!(ist_dev(&h));
    // Wie `cargo clean`: der Bauordner ist weg; „Neu laden“ findet ihn nicht.
    let weg = dev.with_file_name("weg-gelegt");
    std::fs::rename(&dev, &weg).unwrap();
    h.ws.plugins.reload_dev(FAELLE);
    let seen = warten(&mut h);
    assert!(!ist_dev(&h), "das installierte läuft");
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    let seen = if has(&seen, "Neu laden") {
        seen
    } else {
        waehlen(&mut h, FAELLE)
    };
    let pfad = format!("Ordner: {}", planora_app::file_chooser::display_path(&dev));
    for text in [
        "Entwicklung",
        "Neu laden",
        "Aus Entwicklermodus entfernen",
        "Installiertes entfernen",
        pfad.as_str(),
    ] {
        assert!(has(&seen, text), "„{text}“: {}", join(&seen));
    }
    // Neu gebaut: „Neu laden“ in den Details lädt wieder die Dev-Kopie.
    std::fs::rename(&weg, &dev).unwrap();
    klick(&mut h, &seen, "Neu laden");
    warten(&mut h);
    assert!(ist_dev(&h), "wieder aus dem Entwicklungsordner");
    assert_eq!(entry_state(&h, FAELLE), Some(EntryState::Running));
    assert_eq!(h.ws.config.plugin_dev.folders, vec![dev]);
}

// ---------------------------------------------------------------------------------------------
// Abschnitt „Lizenzen“ in den Details (Etappe 7, Task 16)
// ---------------------------------------------------------------------------------------------

/// Schreibt eine `licenses.toml` in den Ordner des installierten Plug-ins `id`.
fn lizenzliste_schreiben(places: &Places, id: &str, inhalt: &[u8]) {
    std::fs::write(places.user.join(id).join("licenses.toml"), inhalt).unwrap();
}

const LIZENZLISTE: &str = r#"
[[library]]
name = "serde"
version = "1.0.200"
license = "MIT OR Apache-2.0"
text = "Der MIT-Lizenztext von serde"

[[library]]
name = "geheim"
version = "0.3.1"
license = "Proprietary"
text = ""
"#;

fn anzahl(seen: &[Seen], text: &str) -> usize {
    seen.iter().filter(|s| s.text == text).count()
}

/// Je Bibliothek eine Zeile „Name Version – SPDX“ unter „Lizenzen“.
#[test]
fn lizenzabschnitt_zeigt_bibliotheken() {
    let places = orte("lizenz-liste", &[], &["beispiel-hallo"]);
    lizenzliste_schreiben(&places, HALLO, LIZENZLISTE.as_bytes());
    let mut h = harness("lizenz-liste", places, Config::default());
    let seen = bild(&mut h, vec![]);
    assert_eq!(h.w.selected_in(&h.ws.plugins).as_deref(), Some(HALLO));
    for text in [
        "Lizenzen",
        "serde 1.0.200 – MIT OR Apache-2.0",
        "geheim 0.3.1 – Proprietary",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    assert!(!has(&seen, "keine Angaben"), "{}", join(&seen));
}

/// Ohne Liste und mit kaputter Liste: „keine Angaben“, bei der kaputten mit Grund; das Plug-in
/// läuft trotzdem.
#[test]
fn lizenzabschnitt_ohne_angaben() {
    // Keine Datei.
    let places = orte("lizenz-fehlt", &[], &["beispiel-hallo"]);
    // Das Testpaket bringt eine Liste mit: sie wegnehmen.
    std::fs::remove_file(places.user.join(HALLO).join("licenses.toml")).unwrap();
    let mut h = harness("lizenz-fehlt", places, Config::default());
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Lizenzen"), "{}", join(&seen));
    assert!(has(&seen, "keine Angaben"), "{}", join(&seen));
    assert!(!seen.iter().any(|s| s.text.contains("nicht lesbar")));

    // Kein TOML und kein UTF-8: „keine Angaben“ plus Grund.
    for (name, bytes) in [
        ("toml", b"das ist kein toml = = =".to_vec()),
        ("utf8", vec![0xff, 0xfe, b'a']),
    ] {
        let places = orte(&format!("lizenz-kaputt-{name}"), &[], &["beispiel-hallo"]);
        lizenzliste_schreiben(&places, HALLO, &bytes);
        let mut h = harness(&format!("lizenz-kaputt-{name}"), places, Config::default());
        let seen = bild(&mut h, vec![]);
        assert!(has(&seen, "keine Angaben"), "{name}: {}", join(&seen));
        assert!(
            seen.iter().any(|s| s
                .text
                .starts_with("Die Lizenzliste (licenses.toml) ist nicht lesbar")),
            "{name}: {}",
            join(&seen)
        );
        assert!(matches!(entry_state(&h, HALLO), Some(EntryState::Running)));
    }
}

/// Eine nicht GPL-verträgliche Bibliothek zeigt nur den Hinweis; der Schalter bleibt bedienbar.
#[test]
fn unvertraegliche_lizenz_nur_hinweis() {
    let places = orte("lizenz-hinweis", &[], &["beispiel-hallo"]);
    lizenzliste_schreiben(&places, HALLO, LIZENZLISTE.as_bytes());
    let mut h = harness("lizenz-hinweis", places, Config::default());
    let hinweis = "Lizenz unbekannt oder nicht GPL-verträglich";
    let seen = bild(&mut h, vec![]);
    // Der eigene Eintrag des Manifests ist verträglich: der Hinweis kommt von der Bibliothek.
    assert_eq!(anzahl(&seen, hinweis), 1, "{}", join(&seen));
    assert!(matches!(entry_state(&h, HALLO), Some(EntryState::Running)));
    schalten(&mut h, HALLO);
    assert!(
        matches!(entry_state(&h, HALLO), Some(EntryState::Off)),
        "{:?}",
        entry_state(&h, HALLO)
    );
    schalten(&mut h, HALLO);
    // Das Einschalten startet im Hintergrund: erst warten, bis es nicht mehr lädt.
    warten(&mut h);
    assert!(matches!(entry_state(&h, HALLO), Some(EntryState::Running)));
}

const OLDER_WARNING: &str = "Achtung: Version 0.0.5 ist älter als die mitgelieferte Version 0.1.0.";

/// Ist das angebotene Paket älter als die mitgelieferte Version, warnt der Dialog (Herabstufen);
/// Installieren bleibt möglich. Bei einer neueren Version, oder ohne mitgelieferte Fassung, nicht.
#[test]
fn install_older_version_warns() {
    let places = orte("herabstufen", &["test-faelle"], &[]);
    let mut h = harness("herabstufen", places, Config::default());
    // Angebot 0.0.5 gegen mitgeliefert 0.1.0.
    let mut alt = paket("test-faelle");
    alt.manifest.version = semver::Version::new(0, 0, 5);
    h.ws.plugins.offer_install(alt.clone(), None);
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, OLDER_WARNING), "{}", join(&seen));
    // Warnung, kein Verbot: „Installieren“ ist nicht gesperrt und installiert.
    klick(&mut h, &seen, "Installieren");
    warten(&mut h);
    assert!(h.ws.plugins.install.is_none(), "installiert");
    // Angebot 0.2.0: keine Warnung.
    let mut neu = paket("test-faelle");
    neu.manifest.version = semver::Version::new(0, 2, 0);
    h.ws.plugins.offer_install(neu, None);
    let seen = bild(&mut h, vec![]);
    assert!(
        !has(&seen, "ist älter als die mitgelieferte"),
        "{}",
        join(&seen)
    );
    klick(&mut h, &seen, "Abbrechen");
    // Ohne mitgelieferte Fassung gibt es nichts, wogegen herabgestuft würde.
    let places = orte("herabstufen-ohne", &[], &["test-faelle"]);
    let mut h = harness("herabstufen-ohne", places, Config::default());
    h.ws.plugins.offer_install(alt, None);
    let seen = bild(&mut h, vec![]);
    assert!(
        !has(&seen, "ist älter als die mitgelieferte"),
        "{}",
        join(&seen)
    );
}

/// Hat sich der vorhandene Stand zwischen Angebot und „Installieren“ geändert, stimmt die Frage
/// nicht mehr: der Dialog fragt neu (mit der jetzt vorhandenen Version), nichts wird installiert.
#[test]
fn stale_replace_question_asks_again() {
    let places = orte("veraltet", &[], &[]);
    let mut h = harness("veraltet", places, Config::default());
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    let seen = bild(&mut h, vec![]);
    assert!(!has(&seen, "Version 0.1.0 ersetzen durch Version 0.1.0?"));
    // Inzwischen kommt dieselbe Kennung auf anderem Weg dazu.
    let orte = h.ws.plugins.host.places().clone();
    plugin_places::install(&orte, &paket("test-faelle"), None).unwrap();
    h.ws.plugins.host.rescan(&BTreeMap::new());
    klick(&mut h, &seen, "Installieren");
    let seen = bild(&mut h, vec![]);
    assert!(h.ws.plugins.install.is_some(), "Angebot bleibt offen");
    assert!(
        has(&seen, "Version 0.1.0 ersetzen durch Version 0.1.0?"),
        "{}",
        join(&seen)
    );
}

/// Die Verwaltung zeigt „noch nicht verfügbar“ nur für ein Recht, das diese Version nicht
/// umsetzt. `model-write` setzt das Programm seit Etappe 6 um: dort steht wie im
/// Installationsdialog „wird beim ersten Gebrauch gefragt“.
#[test]
fn settings_show_unavailable_right() {
    use planora_app::plugin_prompts::grant_text_available;
    let ask = grant_text_available(true, None);
    assert!(ask.contains("wird beim ersten Gebrauch gefragt"), "{ask}");
    for grant in [None, Some(Grant::Allowed), Some(Grant::Denied)] {
        assert_eq!(
            grant_text_available(false, grant),
            "in dieser Version noch nicht verfügbar"
        );
    }
    // Im Fenster: ein installiertes Plug-in mit `model-write` (statt `net`).
    let places = orte("recht-fenster", &[], &["test-faelle"]);
    let toml = places.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    let neu = text
        .replace("rights = [\"net\"]", "rights = [\"model-write\"]")
        .replace(
            "net-hosts = [\"example.org\"]
",
            "",
        );
    assert_ne!(neu, text, "das Test-Manifest hat sich geändert");
    std::fs::write(&toml, neu).unwrap();
    let mut h = harness("recht-fenster", places, Config::default());
    let seen = waehlen(&mut h, FAELLE);
    assert!(
        has(&seen, "wird beim ersten Gebrauch gefragt"),
        "{}",
        join(&seen)
    );
    assert!(!has(&seen, "in dieser Version noch nicht verfügbar"));
}

// --- Restpunkte Task 8: Katalog-Details und Merker ---------------------------------------------

/// Bilder, bis der Katalog dasteht (ohne auf Abrufe der Details zu warten).
fn katalog_bereit(h: &mut H) {
    let start = Instant::now();
    while !matches!(
        h.ws.plugins.catalog.state(),
        planora_app::plugin_catalog::CatalogState::Ready { .. }
    ) {
        bild(h, vec![]);
        assert!(start.elapsed() < Duration::from_secs(60), "Katalog fehlt");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// K-003: Beim Öffnen der Details holt das Fenster die neueste Version und die verlangten Rechte
/// aus dem Plug-in-Repo (einmal je Sitzung); bis zur Antwort steht „wird geladen“ und
/// „Installieren“ bleibt bedienbar, ohne Antwort bleibt die Katalogangabe.
#[test]
fn catalog_details_fetch_latest() {
    let _g = netz_anfang();
    let owner = "kat-neu";
    let rechte = "rights = [\"net\"]\nnet-hosts = [\"example.org\"]\n";
    katalog_release(1, &hallo_eintrag(owner));
    repo_release(owner, "0.3.0", &paket_mit_rechten("0.3.0", "1.1", rechte));
    let mut h = harness("kat-neu", leere_orte("kat-neu"), Config::default());
    h.ws.plugins.repo_fetch = netz_haelt;
    *lock(&HALTEN) = true;
    h.w.open_at(AddinsTab::Catalog);
    katalog_bereit(&mut h);
    let seen = bild(&mut h, vec![]);
    assert!(
        has(&seen, "Neueste Version: wird geladen …"),
        "{}",
        join(&seen)
    );
    assert!(
        has(&seen, "Verlangte Rechte: wird geladen …"),
        "{}",
        join(&seen)
    );
    assert!(in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    *lock(&HALTEN) = false;
    let seen = katalog_warten(&mut h);
    for text in [
        "Neueste Version: 0.3.0",
        "Verlangte Rechte:",
        "Netz (example.org)",
    ] {
        assert!(has(&seen, text), "„{text}“ fehlt: {}", join(&seen));
    }
    assert!(!has(&seen, "Rechte werden beim Installieren angezeigt"));
    // Gemerkt: weitere Bilder und ein erneutes Öffnen holen nicht noch einmal.
    let url = format!("https://api.github.com/repos/{owner}/hallo/releases?per_page=100");
    for _ in 0..3 {
        bild(&mut h, vec![]);
    }
    h.w.open_at(AddinsTab::Catalog);
    katalog_warten(&mut h);
    assert_eq!(gefragt(&url), 1, "{:?}", lock(&GEFRAGT));
}

/// K-003: Ohne Antwort des Repos (offline) bleibt die Katalogangabe stehen: keine neueste Version,
/// der Hinweis auf die Rechte beim Installieren.
#[test]
fn catalog_details_offline_keeps_catalog_text() {
    let _g = netz_anfang();
    katalog_release(1, &hallo_eintrag("kat-aus"));
    let mut h = katalog_harness("kat-aus", leere_orte("kat-aus"));
    let seen = katalog_warten(&mut h);
    assert!(has(&seen, "Neueste Version: –"), "{}", join(&seen));
    assert!(
        has(&seen, "Rechte werden beim Installieren angezeigt"),
        "{}",
        join(&seen)
    );
    assert!(in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    assert!(!has(&seen, "wird geladen"), "{}", join(&seen));
    // Der Grund steht kurz da (404 des Repos).
    assert!(
        seen.iter().any(|s| s
            .text
            .starts_with("Neueste Version und Rechte nicht abrufbar:")),
        "{}",
        join(&seen)
    );
}

/// Während der Abruf der Details läuft, fordert das Fenster ein Neuzeichnen an (sonst bliebe
/// „wird geladen …“ im Leerlauf stehen); ohne Abruf nicht. Ohne künstliches Neuzeichnen: ein
/// Bild, dann der gewünschte Abstand.
#[test]
fn details_loading_requests_repaint() {
    let _g = netz_anfang();
    katalog_release(1, &hallo_eintrag("kat-neuzeichnen"));
    let mut h = harness(
        "kat-neuzeichnen",
        leere_orte("kat-neuzeichnen"),
        Config::default(),
    );
    h.ws.plugins.repo_fetch = netz_haelt;
    *lock(&HALTEN) = true;
    h.w.open_at(AddinsTab::Catalog);
    katalog_bereit(&mut h);
    bild(&mut h, vec![]);
    assert!(h.ws.plugins.catalog.is_loading_details());
    let delay = bild_abstand(&mut h);
    assert!(
        delay < Duration::from_secs(1),
        "kein Neuzeichnen: {delay:?}"
    );
    *lock(&HALTEN) = false;
    katalog_warten(&mut h);
    assert!(!h.ws.plugins.catalog.is_loading_details());
    let delay = bild_abstand(&mut h);
    assert!(
        delay > Duration::from_secs(1),
        "ohne Abruf kein Neuzeichnen: {delay:?}"
    );
}

/// Der gewünschte Abstand bis zum nächsten Bild nach einem Bild.
fn bild_abstand(h: &mut H) -> Duration {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, h.size)),
        ..Default::default()
    };
    let (ws, w) = (&mut h.ws, &mut h.w);
    let out = h.ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        prompts::show(&ctx, ws);
        w.show_in(&ctx, ws);
        plugins::show(&ctx, ws);
    });
    let delay = out
        .viewport_output
        .values()
        .map(|v| v.repaint_delay)
        .min()
        .unwrap();
    out.drop_without_applying_deltas();
    delay
}

/// „Installieren“ nimmt das bei den Details geholte Paket, statt es noch einmal herunterzuladen.
#[test]
fn install_reuses_detail_package() {
    let _g = netz_anfang();
    let owner = "kat-wieder";
    katalog_release(1, &hallo_eintrag(owner));
    repo_release(owner, "0.3.0", &paket_version("0.3.0"));
    let mut h = katalog_harness("kat-wieder", leere_orte("kat-wieder"));
    h.w.select_catalog(HALLO);
    let seen = katalog_warten(&mut h);
    let pkg = format!("https://github.com/{owner}/hallo/releases/download/v0.3.0/hallo.pcplugin");
    let liste = format!("https://api.github.com/repos/{owner}/hallo/releases?per_page=100");
    assert_eq!((gefragt(&liste), gefragt(&pkg)), (1, 1));
    klick(&mut h, &seen, "Installieren");
    katalog_warten(&mut h);
    assert!(h.ws.plugins.install.is_some(), "Installationsdialog");
    assert_eq!(
        (gefragt(&liste), gefragt(&pkg)),
        (1, 1),
        "nichts neu geholt"
    );
}

/// E5-009: Der Merker „Paket abgelehnt“ gilt je (Kennung, Fassung). Kennt der Katalog die neueste
/// Fassung, zeigt die Zeile die Meldung nur für genau diese; eine neuere Fassung bekommt wieder
/// „Installieren“.
#[test]
fn catalog_marker_per_version() {
    let _g = netz_anfang();
    let owner = "kat-merker";
    katalog_release(1, &hallo_eintrag(owner));
    repo_release(owner, "0.4.0", &paket_version("0.4.0"));
    let mut h = katalog_harness("kat-merker", leere_orte("kat-merker"));
    h.ws.plugins
        .catalog
        .mark_incompatible(HALLO, "0.3.0", "Merker der alten Fassung".to_string());
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Neueste Version: 0.4.0"), "{}", join(&seen));
    assert!(
        !has(&seen, "Merker der alten Fassung"),
        "alter Merker gilt nicht für 0.4.0: {}",
        join(&seen)
    );
    assert!(in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    // Der Merker der neuesten Fassung gilt.
    h.ws.plugins
        .catalog
        .mark_incompatible(HALLO, "0.4.0", "Merker der neuen Fassung".to_string());
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, "Merker der neuen Fassung"), "{}", join(&seen));
    assert!(!in_details(&h, &seen, "Installieren"), "{}", join(&seen));
}

/// E5-009: Wurde das Plug-in installiert (hier aus einer Datei, nicht aus dem Katalog), gilt eine
/// frühere Ablehnung nicht mehr, auch nicht nach dem Entfernen.
#[test]
fn catalog_marker_cleared_after_file_install() {
    let _g = netz_anfang();
    katalog_release(1, &hallo_eintrag("kat-datei"));
    let mut h = katalog_harness("kat-datei", leere_orte("kat-datei"));
    h.ws.plugins
        .catalog
        .mark_incompatible(HALLO, "0.3.0", "Merker".to_string());
    assert!(
        h.ws.plugins
            .catalog
            .incompatible_text(HALLO, None)
            .is_some()
    );
    h.ws.plugins.offer_install(paket("beispiel-hallo"), None);
    let mut config = h.ws.config.clone();
    assert!(h.ws.plugins.install_offered(&mut config));
    assert_eq!(h.ws.plugins.catalog.incompatible_text(HALLO, None), None);
    assert!(h.ws.plugins.remove(HALLO, &mut config));
    assert_eq!(h.ws.plugins.catalog.incompatible_text(HALLO, None), None);
    warten(&mut h);
    let seen = katalog_warten(&mut h);
    assert!(!has(&seen, "Merker"), "{}", join(&seen));
    assert!(in_details(&h, &seen, "Installieren"), "{}", join(&seen));
}

/// E5-010: „Installieren“ steht im Katalog in den Details des gewählten Eintrags, nicht in der
/// Liste; ist der gewählte Eintrag installiert, gibt es den Knopf dort nicht (die Liste wird nicht
/// mit abgesucht).
#[test]
fn catalog_install_button_in_row() {
    let _g = netz_anfang();
    katalog_release(1, &zwei_eintraege());
    let mut h = katalog_harness("kat-zeile", orte("kat-zeile", &[], &["beispiel-hallo"]));
    h.w.select_catalog("planora.elektronik-helfer");
    let seen = katalog_warten(&mut h);
    assert!(in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    assert_eq!(anzahl(&seen, "Installieren"), 1, "{}", join(&seen));
    h.w.select_catalog(HALLO);
    let seen = katalog_warten(&mut h);
    assert!(!in_details(&h, &seen, "Installieren"), "{}", join(&seen));
    assert!(in_details(&h, &seen, "Installiert"), "{}", join(&seen));
}

// --- Restpunkte Task 8: Belegung, Lizenzen, Knopfzeile ------------------------------------------

/// E5-021: Ändert sich der Stand des Plug-ins (hier: ausgeschaltet, dann erneut installiert), zählt
/// das Fenster die Belegung neu, auch ohne Wechsel der Auswahl.
#[test]
fn usage_refreshed_after_change() {
    let places = orte("belegung-neu", &[], &["test-faelle"]);
    let ordner = places.data().join(FAELLE);
    std::fs::create_dir_all(ordner.join("data")).unwrap();
    std::fs::write(ordner.join("data/a.bin"), vec![1u8; 2_000_000]).unwrap();
    let mut h = harness("belegung-neu", places, Config::default());
    waehlen(&mut h, FAELLE);
    let seen = zaehlen_warten(&mut h);
    let zeile = |mb: &str| format!("Daten: {mb} MB · Zwischenspeicher: unter 0,1 MB");
    assert!(has(&seen, &zeile("2,0")), "{}", join(&seen));
    // Das Plug-in schreibt weiter; ohne Änderung des Stands zählt das Fenster nicht neu.
    std::fs::write(ordner.join("data/b.bin"), vec![2u8; 1_000_000]).unwrap();
    for _ in 0..3 {
        bild(&mut h, vec![]);
    }
    assert!(!h.ws.plugins.is_counting_usage());
    assert_eq!(h.ws.plugins.data_usage(FAELLE), Some((2_000_000, 0)));
    // Ausschalten ändert den Stand: neu gezählt.
    schalten(&mut h, FAELLE);
    let seen = zaehlen_warten(&mut h);
    assert!(has(&seen, &zeile("3,0")), "{}", join(&seen));
    // Erneutes Installieren ebenso.
    std::fs::write(ordner.join("data/c.bin"), vec![3u8; 1_000_000]).unwrap();
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    let mut config = h.ws.config.clone();
    assert!(h.ws.plugins.install_offered(&mut config));
    warten(&mut h);
    let seen = zaehlen_warten(&mut h);
    assert!(has(&seen, &zeile("4,0")), "{}", join(&seen));
}

/// L-E7-024: Die eigene Lizenz steht nur im Abschnitt „Lizenzen“, nicht noch einmal oben.
#[test]
fn own_license_shown_once() {
    let mut h = harness(
        "eigene-lizenz",
        orte("eigene-lizenz", &[], &["beispiel-hallo"]),
        Config::default(),
    );
    let seen = bild(&mut h, vec![]);
    assert_eq!(h.w.selected_in(&h.ws.plugins).as_deref(), Some(HALLO));
    assert_eq!(
        anzahl(&seen, "Dieses Plug-in: GPL-3.0-only"),
        1,
        "{}",
        join(&seen)
    );
    assert!(
        !seen.iter().any(|s| s.text.starts_with("Lizenz: ")),
        "{}",
        join(&seen)
    );
}

/// Klick auf den Aufklapppfeil links neben der Zeile `text`.
fn klick_pfeil(h: &mut H, seen: &[Seen], text: &str) -> Vec<Seen> {
    let r = seen
        .iter()
        .rev()
        .find(|s| s.text == text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect;
    klick_at(h, Pos2::new(r.left() - 8.0, r.center().y))
}

/// L-E7-025: Ein Klick auf die Zeile einer Bibliothek klappt ihren Lizenztext auf, ein zweiter zu.
#[test]
fn license_section_expands() {
    let places = orte("lizenz-auf", &[], &["beispiel-hallo"]);
    lizenzliste_schreiben(&places, HALLO, LIZENZLISTE.as_bytes());
    let mut h = harness("lizenz-auf", places, Config::default());
    let zeile = "serde 1.0.200 – MIT OR Apache-2.0";
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, zeile), "{}", join(&seen));
    assert!(
        !has(&seen, "Der MIT-Lizenztext von serde"),
        "{}",
        join(&seen)
    );
    let seen = klick_pfeil(&mut h, &seen, zeile);
    assert!(
        has(&seen, "Der MIT-Lizenztext von serde"),
        "{}",
        join(&seen)
    );
    // Die zweite Bibliothek ohne Text bleibt zu.
    assert!(!has(&seen, "Lizenztext fehlt"), "{}", join(&seen));
    let seen = klick_pfeil(&mut h, &seen, zeile);
    assert!(
        !has(&seen, "Der MIT-Lizenztext von serde"),
        "{}",
        join(&seen)
    );
}

/// L-E7-025: Steht bei einer Bibliothek keine SPDX-Angabe, zeigt die Zeile „ohne Angabe“ mit dem
/// Hinweis „Lizenz unbekannt …“; aufgeklappt ohne Text steht „Lizenztext fehlt“.
#[test]
fn empty_spdx_shows_no_details() {
    let places = orte("lizenz-leer", &[], &["beispiel-hallo"]);
    let liste =
        "[[library]]\nname = \"namenlos\"\nversion = \"2.0.0\"\nlicense = \"\"\ntext = \"\"\n";
    lizenzliste_schreiben(&places, HALLO, liste.as_bytes());
    let mut h = harness("lizenz-leer", places, Config::default());
    let zeile = "namenlos 2.0.0 – ohne Angabe";
    let seen = bild(&mut h, vec![]);
    assert!(has(&seen, zeile), "{}", join(&seen));
    assert_eq!(
        anzahl(&seen, "Lizenz unbekannt oder nicht GPL-verträglich"),
        1,
        "{}",
        join(&seen)
    );
    assert!(!has(&seen, "Lizenztext fehlt"), "{}", join(&seen));
    let seen = klick_pfeil(&mut h, &seen, zeile);
    assert!(has(&seen, "Lizenztext fehlt"), "{}", join(&seen));
    assert!(matches!(entry_state(&h, HALLO), Some(EntryState::Running)));
}

/// L-E7-016: Reicht die Breite der Details nicht für „Einstellungen …“ und „Protokoll …“
/// nebeneinander, bricht die Zeile um (statt aus dem Fenster zu ragen). Breite Knöpfe (große
/// Innenabstände) ersetzen hier lange Beschriftungen: das Fenster selbst lässt sich nicht schmaler
/// machen.
#[test]
fn button_row_wraps() {
    let mut h = harness(
        "knopfzeile",
        orte("knopfzeile", &[], &["test-faelle"]),
        Config::default(),
    );
    waehlen(&mut h, FAELLE);
    h.ctx
        .all_styles_mut(|s| s.spacing.button_padding = vec2(130.0, 4.0));
    bild(&mut h, vec![]);
    let seen = bild(&mut h, vec![]);
    let pos = |t: &str| {
        find(&seen, t)
            .unwrap_or_else(|| panic!("„{t}“ fehlt: {}", join(&seen)))
            .rect
    };
    let (settings, log) = (pos("Einstellungen …"), pos("Protokoll …"));
    let window = h.w.last_rect.expect("Fenster");
    assert!(
        log.top() >= settings.bottom(),
        "„Protokoll …“ steht in der nächsten Zeile: {settings:?} {log:?}"
    );
    assert!(window.contains_rect(settings), "{settings:?} {window:?}");
    assert!(window.contains_rect(log), "{log:?} {window:?}");
}

/// Ein frischer Katalog vergisst die Details und Pakete: erscheint in der Sitzung eine neuere
/// Release, holen die Details sie neu.
#[test]
fn fresh_catalog_forgets_details() {
    let _g = netz_anfang();
    let owner = "kat-frisch";
    katalog_release(1, &hallo_eintrag(owner));
    repo_release(owner, "0.3.0", &paket_version("0.3.0"));
    let mut h = katalog_harness("kat-frisch", leere_orte("kat-frisch"));
    // Unter Last kommen Katalog und Details später: mit Zeitgrenze auf die Anzeige warten.
    katalog_bis(&mut h, "alte Release", |s| has(s, "Neueste Version: 0.3.0"));
    // Neue Release; der Katalog wird neu geholt.
    repo_release(owner, "0.4.0", &paket_version("0.4.0"));
    h.ws.plugins.catalog.request(netz, u64::MAX / 2, true);
    katalog_bis(&mut h, "neue Release", |s| has(s, "Neueste Version: 0.4.0"));
}

/// Von den geholten Paketen bleiben nur die drei zuletzt angesehenen im Speicher.
#[test]
fn detail_packages_keep_last_three() {
    let _g = netz_anfang();
    let ids = ["planora.a", "planora.b", "planora.c", "planora.d"];
    let eintraege: Vec<Eintrag> = ids
        .iter()
        .map(|id| {
            (
                *id,
                *id,
                "Beschreibung",
                "beispiele",
                format!("https://github.com/kat-lru/{id}"),
            )
        })
        .collect();
    katalog_release(1, &eintraege);
    for id in ids {
        let paket = paket_voll(id, "0.3.0", "1.1", "");
        repo_release_in(&format!("kat-lru/{id}"), "0.3.0", &paket);
    }
    let mut h = katalog_harness("kat-lru", leere_orte("kat-lru"));
    let repo = |id: &str| format!("https://github.com/kat-lru/{id}");
    // Nacheinander angesehen (das Fenster fordert den gewählten Eintrag an).
    for id in &ids[1..] {
        h.w.select_catalog(id);
        katalog_warten(&mut h);
    }
    let c = &h.ws.plugins.catalog;
    assert!(
        c.fetched(ids[0], &repo(ids[0])).is_none(),
        "ältestes fällt weg"
    );
    for id in &ids[1..] {
        assert!(c.fetched(id, &repo(id)).is_some(), "{id} bleibt");
    }
    // Die Details selbst bleiben bekannt.
    assert!(c.detail(ids[0], &repo(ids[0])).is_some());
}

/// Das Installieren schreibt Autor, Rechner (`net-hosts`) und Herkunft in die Konfiguration, damit
/// gespeicherte Rechte beim nächsten Start nicht neu gefragt werden müssen.
#[test]
fn install_writes_author_hosts_and_source() {
    let places = orte("felder", &[], &[]);
    let mut h = harness("felder", places, Config::default());
    h.ws.plugins.offer_install(paket("test-faelle"), None);
    let seen = bild(&mut h, vec![]);
    klick(&mut h, &seen, "Installieren");
    warten(&mut h);
    // Ein erteiltes Recht macht den Eintrag speicherwürdig (ohne Rechte steht nichts da).
    h.ws.plugins.host.run_command(FAELLE, "recht");
    bild(&mut h, vec![]);
    bild(&mut h, vec![]);
    h.ws.plugins
        .answer(planora_plugin_host::rights::Answer::Allow);
    bild(&mut h, vec![]);
    bild(&mut h, vec![]);
    let c = h.ws.config.plugins.get(FAELLE).expect("Eintrag");
    assert_eq!(c.rights.get("net").map(String::as_str), Some("allowed"));
    assert_eq!(c.author.as_deref(), Some("Dennis Guse"));
    assert_eq!(c.net_hosts, vec!["example.org".to_string()]);
    assert_eq!(c.source.as_deref(), Some("file"));
}
