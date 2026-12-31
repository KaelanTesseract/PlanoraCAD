//! Plug-ins im Programm (Plug-ins Etappe 1, Task 5): Datei → „Zusatzmodule“, Meldungen in der
//! Statuszeile, Rechte-Nachfrage, Netzanfragen und die Fehlerleiste. Ohne Fenster: Rohereignisse
//! je Bild gegen einen egui-Kontext. Die Test-Pakete aus `planora-plugin-host` werden in eigene
//! Temp-Fundorte installiert, die Konfiguration liegt in Temp; das Netz ist eine Nachbildung.

mod common;

use common::{Seen, collect_seen, find, join};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::{self, MenuRequest, PlanoraApp};
use planora_app::plugins::{self, Plugins};
use planora_app::shell::ShellState;
use planora_app::workspace::{Prompt, Workspace};
use planora_app::{fonts, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::rights::{Answer, Grant};
use planora_project::config::{Config, PluginConfig};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const HALLO: &str = "planora.beispiel-hallo";
const FAELLE: &str = "planora.test-faelle";

/// Fundorte in Temp mit den Paketen `pakete` (Namen der Dateien in den Testdaten des Hosts).
fn orte(name: &str, pakete: &[&str]) -> Places {
    let root = common::temp_root(&format!("planora-plugins-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    for paket in pakete {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../planora-plugin-host/tests/data")
            .join(format!("{paket}.pcplugin"));
        let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
        plugin_places::install(&p, &pkg, None).unwrap();
    }
    p
}

/// Arbeitsbereich mit Konfiguration in Temp und gestarteten Plug-ins aus `pakete`; `config` ist
/// der gespeicherte Stand beim Start.
fn arbeitsbereich(name: &str, pakete: &[&str], config: Config) -> (Workspace, egui::Context) {
    let mut ws = Workspace::new(None, config);
    let cfg = common::temp_root(&format!("planora-plugins-cfg-{name}"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws.plugins = Plugins::new(orte(name, pakete), &ws.config);
    ws.plugins.host.set_language("de");
    ws.plugins.fetch = netz_ok;
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    warten(&mut ws, &ctx);
    for paket in pakete {
        assert_eq!(state(&ws, &format!("planora.{paket}")), EntryState::Running);
    }
    (ws, ctx)
}

fn state(ws: &Workspace, id: &str) -> EntryState {
    ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .state
        .clone()
}

fn net_grant(ws: &Workspace) -> Option<Grant> {
    ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .rights
        .state(Right::Net)
}

/// Ein Bild mit `events`; zeichnet nur, was `plugins::show` zeichnet. Liefert die Texte.
fn bild(ws: &mut Workspace, ctx: &egui::Context, events: Vec<Event>) -> Vec<Seen> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    let seen = collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

/// Bilder, bis kein Plug-in mehr lädt und kein Netz-Auftrag mehr läuft (höchstens 60 s).
fn warten(ws: &mut Workspace, ctx: &egui::Context) -> Vec<Seen> {
    let start = Instant::now();
    loop {
        let seen = bild(ws, ctx, vec![]);
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading)
            || !ws.plugins.net_jobs.is_empty();
        if !busy {
            return seen;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Klick auf den Text `text` im letzten Bild `seen` (drei Bilder: hin, drücken, loslassen).
fn klick(ws: &mut Workspace, ctx: &egui::Context, seen: &[Seen], text: &str) -> Vec<Seen> {
    let at = find(seen, text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect
        .center();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    bild(ws, ctx, vec![Event::PointerMoved(at)]);
    bild(ws, ctx, vec![b(true)]);
    bild(ws, ctx, vec![b(false)])
}

fn escape() -> Vec<Event> {
    vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]
}

fn netz_ok(_url: &str) -> Result<(u16, Vec<u8>), String> {
    Ok((200, b"ok".to_vec()))
}

static ADRESSEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Offen: [`netz_tor`] antwortet (nur `late_net_result_dropped` nutzt es).
static TOR: AtomicBool = AtomicBool::new(false);

/// Wie [`netz_ok`], antwortet aber erst, wenn [`TOR`] offen ist.
fn netz_tor(_url: &str) -> Result<(u16, Vec<u8>), String> {
    while !TOR.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok((200, b"ok".to_vec()))
}

fn netz_merken(url: &str) -> Result<(u16, Vec<u8>), String> {
    ADRESSEN.lock().unwrap().push(url.to_string());
    Ok((404, b"nicht da".to_vec()))
}

/// Hat [`netz_merken`] die Adresse `url` schon abgerufen?
fn gefragt_bei(url: &str) -> bool {
    ADRESSEN.lock().unwrap().iter().any(|u| u == url)
}

/// Bilder, bis `bedingung` gilt (je Bild geprüft, höchstens 5 s); sonst scheitert der Test mit
/// `was`. Unter Last braucht ein Aufruf des Plug-ins mehr Bilder als einzeln.
fn bis(
    ws: &mut Workspace,
    ctx: &egui::Context,
    was: &str,
    bedingung: impl Fn(&Workspace) -> bool,
) -> Vec<Seen> {
    let start = Instant::now();
    loop {
        let seen = bild(ws, ctx, vec![]);
        if bedingung(ws) {
            return seen;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{was}: nach 5 s nicht erreicht"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn gespeichert(ws: &Workspace) -> Option<PluginConfig> {
    Config::load_from(&ws.config_path)
        .plugins
        .get(FAELLE)
        .cloned()
}

/// Ein Bild der Menüleiste, Rückgabe: Texte und der Menü-Wunsch.
fn menue_bild(
    ws: &mut Workspace,
    ctx: &egui::Context,
    shell: &mut ShellState,
    events: Vec<Event>,
    got: &mut MenuRequest,
) -> Vec<Seen> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        let r = app::menu_bar(ui, ws, shell);
        if r != MenuRequest::None {
            *got = r;
        }
    });
    let seen = collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

fn menue_klick(
    ws: &mut Workspace,
    ctx: &egui::Context,
    shell: &mut ShellState,
    seen: &[Seen],
    text: &str,
    got: &mut MenuRequest,
) -> Vec<Seen> {
    let at = find(seen, text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect
        .center();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    menue_bild(ws, ctx, shell, vec![Event::PointerMoved(at)], got);
    menue_bild(ws, ctx, shell, vec![b(true)], got);
    menue_bild(ws, ctx, shell, vec![b(false)], got);
    menue_bild(ws, ctx, shell, vec![], got)
}

#[test]
fn menu_lists_plugin_command() {
    let (mut ws, ctx) = arbeitsbereich("menue", &["beispiel-hallo"], Config::default());
    let mut shell = ShellState::default();
    let mut got = MenuRequest::None;
    let seen = menue_bild(&mut ws, &ctx, &mut shell, vec![], &mut got);
    assert!(
        find(&seen, "Hilfsprogramme").is_none(),
        "kein eigenes Menü in der Leiste"
    );
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Datei", &mut got);
    // „Zusatzmodule“ steht direkt über „Einstellungen …“.
    let zusatz = find(&seen, "Zusatzmodule").unwrap_or_else(|| panic!("{}", join(&seen)));
    let einstellungen = find(&seen, &app::settings_entry()).unwrap().rect;
    assert!(zusatz.rect.top() < einstellungen.top());
    assert!(
        einstellungen.top() - zusatz.rect.bottom() < 16.0,
        "direkt darüber: {:?} {einstellungen:?}",
        zusatz.rect
    );
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Zusatzmodule", &mut got);
    assert!(find(&seen, "Verwalten …").is_some(), "{}", join(&seen));
    // Mehrere Befehle eines Plug-ins stehen in einem Untermenü mit seinem Namen.
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Beispiel-Hallo", &mut got);
    for text in [
        "Hallo sagen",
        "Hallo zählen",
        "Text importieren",
        "Profil lesen",
    ] {
        assert!(find(&seen, text).is_some(), "„{text}“: {}", join(&seen));
    }

    // Der Befehl läuft: das Beispiel öffnet seinen Dialog.
    menue_klick(&mut ws, &ctx, &mut shell, &seen, "Hallo sagen", &mut got);
    assert_eq!(got, MenuRequest::None);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog vermerkt");
    assert_eq!(ws.plugins.dialogs[0].plugin, HALLO);
    assert_eq!(ws.plugins.dialogs[0].spec.id, "gruss");
}

#[test]
fn plugin_message_in_status_line() {
    let (mut ws, ctx) = arbeitsbereich("meldung", &["test-faelle"], Config::default());
    ws.plugins.host.run_command("planora.test-faelle", "fehler");
    bild(&mut ws, &ctx, vec![]);
    let msg = ws.active_tab().state.message.clone().unwrap_or_default();
    assert!(msg.starts_with("Test-Fälle: "), "{msg}");
    assert!(msg.contains("absichtlich"), "{msg}");
    assert_eq!(state(&ws, FAELLE), EntryState::Running, "kein Ausfall");
}

#[test]
fn ask_then_allow_saves_config() {
    let (mut ws, ctx) = arbeitsbereich("erlauben", &["test-faelle"], Config::default());
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    let seen = bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.prompts.len(), 1);
    let seen = if find(&seen, "Erlauben").is_some() {
        seen
    } else {
        bild(&mut ws, &ctx, vec![])
    };
    assert!(
        find(&seen, "Recht für Test-Fälle").is_some(),
        "{}",
        join(&seen)
    );
    assert!(
        find(
            &seen,
            "Das Plug-in Test-Fälle möchte Verbindungen zu example.org aufbauen."
        )
        .is_some(),
        "{}",
        join(&seen)
    );
    assert!(find(&seen, "Nur diesmal").is_some());
    assert!(find(&seen, "Ablehnen").is_some());

    klick(&mut ws, &ctx, &seen, "Erlauben");
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.plugins.prompts.is_empty());
    let rights = &ws.config.plugins[FAELLE].rights;
    assert_eq!(rights.get("net").map(String::as_str), Some("allowed"));
    assert_eq!(
        gespeichert(&ws).unwrap().rights["net"],
        "allowed",
        "auf der Platte"
    );
    // Das Plug-in gilt als berechtigt (sein `on_result(Granted)` ist zugestellt).
    assert_eq!(net_grant(&ws), Some(Grant::Allowed));
    assert_eq!(state(&ws, FAELLE), EntryState::Running);
}

#[test]
fn once_not_saved() {
    let (mut ws, ctx) = arbeitsbereich("einmal", &["test-faelle"], Config::default());
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.prompts.len(), 1);
    ws.plugins.answer(Answer::Once);
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert!(!ws.config.plugins.contains_key(FAELLE));
    assert_eq!(gespeichert(&ws), None);

    // „Nur diesmal“ galt nur für diese Anfrage: die nächste fragt wieder.
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.prompts.len(), 1);
    assert_eq!(net_grant(&ws), None);
}

#[test]
fn net_without_right_asks_first() {
    let (mut ws, ctx) = arbeitsbereich("netz-fragt", &["test-faelle"], Config::default());
    ws.plugins.fetch = netz_merken;
    ws.plugins.host.run_command("planora.test-faelle", "netz");
    // Unter Last braucht der Aufruf des Plug-ins mehr als ein Bild: mit Zeitgrenze warten.
    bis(&mut ws, &ctx, "erst fragen", |ws| {
        !ws.plugins.prompts.is_empty()
    });
    assert_eq!(ws.plugins.prompts.len(), 1, "erst fragen");
    assert!(ws.plugins.net_jobs.is_empty(), "noch nicht ins Netz");
    assert!(!gefragt_bei("https://example.org/"), "noch nicht ins Netz");
    assert_eq!(ws.plugins.prompts[0].right, Right::Net);

    ws.plugins.answer(Answer::Allow);
    bis(&mut ws, &ctx, "jetzt ins Netz", |_| {
        gefragt_bei("https://example.org/")
    });
    warten(&mut ws, &ctx);
    assert!(
        gefragt_bei("https://example.org/"),
        "genau die Adresse des Plug-ins"
    );
    // Ein 404 ist eine Antwort, kein Ausfall.
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(state(&ws, FAELLE), EntryState::Running);
    assert!(ws.plugins.banners.is_empty());
}

#[test]
fn net_denied_gives_denied() {
    let (mut ws, ctx) = arbeitsbereich("netz-nein", &["test-faelle"], Config::default());
    ws.plugins.host.run_command("planora.test-faelle", "netz");
    let mut seen = bis(&mut ws, &ctx, "erst fragen", |ws| {
        !ws.plugins.prompts.is_empty()
    });
    if find(&seen, "Ablehnen").is_none() {
        seen = bild(&mut ws, &ctx, vec![]);
    }
    assert!(find(&seen, "Ablehnen").is_some(), "{}", join(&seen));
    // Esc wirkt wie „Ablehnen“.
    bild(&mut ws, &ctx, escape());
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.plugins.prompts.is_empty());
    assert!(ws.plugins.net_jobs.is_empty(), "kein Auftrag gestartet");
    assert_eq!(net_grant(&ws), Some(Grant::Denied));
    assert_eq!(gespeichert(&ws).unwrap().rights["net"], "denied");

    // Danach ohne Nachfrage abgelehnt, wieder ohne Auftrag.
    ws.plugins.host.run_command("planora.test-faelle", "netz");
    bild(&mut ws, &ctx, vec![]);
    assert!(ws.plugins.prompts.is_empty());
    assert!(ws.plugins.net_jobs.is_empty());
}

#[test]
fn escape_answers_only_one_prompt() {
    let (mut ws, ctx) = arbeitsbereich(
        "esc-einmal",
        &["test-faelle", "beispiel-hallo"],
        Config::default(),
    );
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    bild(&mut ws, &ctx, vec![]);
    // Eine zweite Nachfrage wartet (von Hand eingereiht: das Beispiel beantragt nichts).
    let mut zweite = ws.plugins.prompts[0].clone();
    zweite.request += 1000;
    ws.plugins.prompts.push_back(zweite);
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, escape());
    assert_eq!(
        ws.plugins.prompts.len(),
        1,
        "nur eine Nachfrage beantwortet"
    );
}

#[test]
fn every_plugin_message_is_logged() {
    let (mut ws, ctx) = arbeitsbereich("meldungen-protokoll", &["test-faelle"], Config::default());
    ws.plugins
        .host
        .run_command("planora.test-faelle", "umgebung");
    ws.plugins.host.run_command("planora.test-faelle", "fehler");
    bild(&mut ws, &ctx, vec![]);
    // Die Statuszeile zeigt nur die letzte Meldung des Bildes, das Protokoll aber beide.
    let msg = ws.active_tab().state.message.clone().unwrap_or_default();
    assert!(msg.contains("absichtlich"), "{msg}");
    let log = planora_app::diag::recent_lines(500).join("\n");
    assert!(
        log.contains("Plug-in planora.test-faelle: ") && log.contains("Variablen, Ordner:"),
        "erste Meldung fehlt im Protokoll"
    );
    assert!(
        log.contains("absichtlich"),
        "zweite Meldung fehlt im Protokoll"
    );
}

#[test]
fn escape_closes_topmost_first() {
    let (mut ws, ctx) = arbeitsbereich(
        "esc-oben",
        &["test-faelle", "beispiel-hallo"],
        Config::default(),
    );
    // Ein Installationsdialog ist offen, dann kommt eine Rechte-Nachfrage dazu (sie liegt oben).
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-hallo.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    ws.plugins.offer_install(pkg, None);
    bild(&mut ws, &ctx, vec![]);
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    bild(&mut ws, &ctx, vec![]);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.prompts.len(), 1);
    assert!(ws.plugins.install.is_some());
    // Das erste Esc lehnt die Nachfrage ab; der Installationsdialog darunter bleibt.
    bild(&mut ws, &ctx, escape());
    assert!(ws.plugins.prompts.is_empty(), "Nachfrage beantwortet");
    assert!(ws.plugins.install.is_some(), "Installationsdialog bleibt");
    // Das zweite Esc schließt ihn.
    bild(&mut ws, &ctx, escape());
    assert!(ws.plugins.install.is_none());
}

#[test]
fn late_answer_dropped() {
    let (mut ws, ctx) = arbeitsbereich("spaet", &["test-faelle"], Config::default());
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.prompts.len(), 1);
    // Neustart am Host vorbei: die offene Nachfrage gehört zur alten Generation.
    ws.plugins.host.restart(FAELLE);
    ws.plugins.answer(Answer::Allow);
    warten(&mut ws, &ctx);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(state(&ws, FAELLE), EntryState::Running);
    assert!(
        !ws.config.plugins.contains_key(FAELLE),
        "nichts gespeichert"
    );
    assert_eq!(
        net_grant(&ws),
        None,
        "die neue Instanz ist nicht berechtigt"
    );
    ws.plugins.host.run_command("planora.test-faelle", "recht");
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.prompts.len(), 1, "die neue Instanz fragt wieder");

    // Über `Plugins::restart` fällt die offene Nachfrage gleich weg.
    ws.plugins.restart(FAELLE);
    assert!(ws.plugins.prompts.is_empty());
    warten(&mut ws, &ctx);
}

#[test]
fn late_net_result_dropped() {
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
    let (mut ws, ctx) = arbeitsbereich("netz-spaet", &["test-faelle"], config);
    // Die Antwort kommt erst, wenn der Test das Tor öffnet (nicht nach einer Zahl von Bildern).
    ws.plugins.fetch = netz_tor;
    ws.plugins.host.run_command("planora.test-faelle", "netz");
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.net_jobs.len(), 1, "erlaubt: gleich ins Netz");
    let alt = ws.plugins.host.generation(FAELLE).expect("läuft");
    // Aus- und wieder eingeschaltet am Host vorbei: das Ergebnis gehört zur alten Generation
    // und wird verworfen, die neue Instanz läuft ungestört.
    ws.plugins.host.set_enabled(FAELLE, false);
    ws.plugins.host.set_enabled(FAELLE, true);
    // Warten auf den Zustand: die neue Instanz läuft.
    let start = Instant::now();
    while !ws.plugins.host.generation(FAELLE).is_some_and(|g| g > alt) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "startet nicht neu"
        );
        bild(&mut ws, &ctx, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Erst jetzt kommt die Antwort an die alte Instanz; warten, bis kein Auftrag mehr läuft.
    TOR.store(true, Ordering::SeqCst);
    warten(&mut ws, &ctx);
    // Eine angenommene Antwort ginge erst beim nächsten `poll` an das Plug-in: warten, bis der
    // Host nichts mehr zuzustellen hat.
    let start = Instant::now();
    while ws.plugins.host.has_pending() {
        assert!(start.elapsed() < Duration::from_secs(60), "stellt nicht zu");
        bild(&mut ws, &ctx, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(&ws, FAELLE), EntryState::Running);
    assert!(ws.plugins.banners.is_empty());
    // Die neue Instanz bekam kein Ergebnis (Zähler `on-result` in test-faelle, Fall 24).
    ws.plugins.host.run_command_in(
        FAELLE,
        "vertrag",
        planora_plugin_host::runtime::CommandContext {
            workspace: None,
            target: Some(24),
        },
    );
    bild(&mut ws, &ctx, vec![]);
    let msg = ws.active_tab().state.message.clone().unwrap_or_default();
    assert!(msg.ends_with("ergebnisse 0"), "{msg}");

    // Über `Plugins::set_enabled` fällt ein laufender Auftrag gleich weg. Das Tor wieder zu:
    // sonst kann die Antwort schon im selben Bild da sein und der Auftrag fehlt.
    TOR.store(false, Ordering::SeqCst);
    ws.plugins.host.run_command("planora.test-faelle", "netz");
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.net_jobs.len(), 1);
    ws.plugins.set_enabled(FAELLE, false);
    assert!(ws.plugins.net_jobs.is_empty());
    // Den verworfenen Abruf zu Ende laufen lassen.
    TOR.store(true, Ordering::SeqCst);
    bild(&mut ws, &ctx, vec![]);
    assert!(
        !ws.config.plugins[FAELLE].enabled,
        "ausgeschaltet gespeichert"
    );
    assert!(!gespeichert(&ws).unwrap().enabled);
}

#[test]
fn failure_banner_and_restart() {
    let (mut ws, ctx) = arbeitsbereich("ausfall", &["test-faelle"], Config::default());
    let failed = "Das Plug-in Test-Fälle wurde wegen eines Fehlers angehalten.";
    for runde in 1..=2 {
        ws.plugins.host.run_command("planora.test-faelle", "panik");
        let mut seen = bild(&mut ws, &ctx, vec![]);
        if find(&seen, failed).is_none() {
            seen = bild(&mut ws, &ctx, vec![]);
        }
        assert_eq!(ws.plugins.banners.len(), 1, "Runde {runde}");
        assert!(find(&seen, failed).is_some(), "{}", join(&seen));
        assert!(find(&seen, "Schließen").is_some());
        klick(&mut ws, &ctx, &seen, "Neu starten");
        assert!(ws.plugins.banners.is_empty(), "Leiste weg nach Neustart");
        warten(&mut ws, &ctx);
        assert_eq!(state(&ws, FAELLE), EntryState::Running, "Runde {runde}");
    }
    // Der dritte Ausfall: bleibt aus, kein „Neu starten“.
    ws.plugins.host.run_command("planora.test-faelle", "panik");
    let mut seen = bild(&mut ws, &ctx, vec![]);
    let stopped = "Das Plug-in Test-Fälle bleibt bis zum Neustart des Programms aus.";
    if find(&seen, stopped).is_none() {
        seen = bild(&mut ws, &ctx, vec![]);
    }
    assert_eq!(state(&ws, FAELLE), EntryState::Stopped);
    assert!(find(&seen, stopped).is_some(), "{}", join(&seen));
    assert!(find(&seen, "Neu starten").is_none());
    klick(&mut ws, &ctx, &seen, "Schließen");
    assert!(ws.plugins.banners.is_empty());
}

#[test]
fn addins_menu_opens_addins_window() {
    let (mut ws, ctx) = arbeitsbereich("einstellungen", &[], Config::default());
    let mut shell = ShellState::default();
    let mut got = MenuRequest::None;
    let seen = menue_bild(&mut ws, &ctx, &mut shell, vec![], &mut got);
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Datei", &mut got);
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Zusatzmodule", &mut got);
    // Ohne Plug-ins nur der Eintrag „Verwalten …“.
    menue_klick(&mut ws, &ctx, &mut shell, &seen, "Verwalten …", &mut got);
    assert_eq!(got, MenuRequest::Addins);

    // Ein eigenes Fenster, nicht die Einstellungen (Handtest W1).
    let mut app = PlanoraApp::for_tests(ws);
    app.apply_menu_request(&ctx, got);
    assert!(app.addins_window().is_open());
    assert!(!app.settings_window().is_open());
    // Datei → „Einstellungen …“ öffnet die Einstellungen.
    app.apply_menu_request(&ctx, MenuRequest::Settings);
    assert!(app.settings_window().is_open());
}

#[test]
fn persist_writes_plugins_only_when_pending() {
    let (mut ws, _ctx) = arbeitsbereich("speichern", &[], Config::default());
    let eintrag = PluginConfig {
        enabled: false,
        rights: BTreeMap::new(),
        ..Default::default()
    };
    ws.config
        .plugins
        .insert(FAELLE.to_string(), eintrag.clone());
    // Ohne Vormerkung schreibt der bestehende Weg nur seine Felder.
    assert!(ws.try_persist_config());
    assert_eq!(gespeichert(&ws), None);
    ws.plugins_pending = true;
    assert!(ws.try_persist_config());
    assert!(!ws.plugins_pending);
    assert_eq!(gespeichert(&ws), Some(eintrag.clone()));
    // Ein anderes Feld zu speichern lässt die Plug-ins auf der Platte stehen.
    ws.set_theme(false);
    assert_eq!(gespeichert(&ws), Some(eintrag));
}

#[test]
fn manage_disabled_while_prompt_open() {
    let (mut ws, ctx) = arbeitsbereich("verwalten-gesperrt", &[], Config::default());
    ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    ws.prompt = Some(Prompt::Notice("offen".to_string()));
    let mut shell = ShellState::default();
    let mut got = MenuRequest::None;
    let seen = menue_bild(&mut ws, &ctx, &mut shell, vec![], &mut got);
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Datei", &mut got);
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Zusatzmodule", &mut got);
    // Wie „Einstellungen“: der Grund beim Überfahren.
    let at = find(&seen, "Verwalten …").unwrap().rect.center();
    // Tooltips brauchen vergehende Zeit: Bilder im Abstand von 0,1 s.
    let mut hovered = Vec::new();
    for i in 0..10 {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            events: vec![Event::PointerMoved(at)],
            time: Some(100.0 + f64::from(i) * 0.1),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            app::menu_bar(ui, &mut ws, &mut shell);
        });
        hovered = collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }
    assert!(
        find(&hovered, "Zuerst die offene Rückfrage beantworten.").is_some(),
        "{}",
        join(&hovered)
    );
    menue_klick(&mut ws, &ctx, &mut shell, &hovered, "Verwalten …", &mut got);
    assert_eq!(
        got,
        MenuRequest::None,
        "bei offener Rückfrage nicht wählbar"
    );
}

#[test]
fn addins_request_leaves_window_alone_while_prompt_open() {
    let (ws, ctx) = arbeitsbereich("zusatzmodule-rueckfrage", &[], Config::default());
    let mut app = PlanoraApp::for_tests(ws);
    app.apply_menu_request(&ctx, MenuRequest::Addins);
    assert!(app.addins_window().is_open());
    app.addins_window_mut().start_choosing();
    app.ws_mut().prompt = Some(Prompt::Notice("offen".to_string()));
    // Ein schon offenes Fenster bleibt, wie es ist (keine neue Öffnung).
    app.apply_menu_request(&ctx, MenuRequest::Addins);
    assert!(app.addins_window().is_open());
    assert!(
        app.addins_window().is_choosing(),
        "die Auswahl bleibt offen"
    );
    // Ein geschlossenes öffnet bei offener Rückfrage nicht.
    app.addins_window_mut().close();
    app.apply_menu_request(&ctx, MenuRequest::Addins);
    assert!(!app.addins_window().is_open());
}

/// Ein fertiges Netz-Ergebnis geht erst beim nächsten `poll` an das Plug-in: das Bild, in dem es
/// ankommt, verlangt deshalb gleich ein weiteres (sonst wartete es im Leerlauf bis zur nächsten
/// Eingabe).
#[test]
fn finished_net_result_requests_repaint() {
    // Der Netzweg wartet, bis der laufende Auftrag geprüft ist: Ohne das konnte er schon in dem
    // Bild enden, in dem er begann.
    static FREI: AtomicBool = AtomicBool::new(false);
    fn netz(_: &str) -> Result<(u16, Vec<u8>), String> {
        let start = Instant::now();
        while !FREI.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok((200, Vec::new()))
    }
    let (mut ws, ctx) = arbeitsbereich("netz-neuzeichnen", &["test-faelle"], Config::default());
    ws.plugins.fetch = netz;
    ws.plugins.host.run_command("planora.test-faelle", "netz");
    bild(&mut ws, &ctx, vec![]);
    ws.plugins.answer(Answer::Allow);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(ws.plugins.net_jobs.len(), 1);
    FREI.store(true, Ordering::SeqCst);
    let start = Instant::now();
    loop {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), &mut ws));
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        out.drop_without_applying_deltas();
        if ws.plugins.net_jobs.is_empty() {
            // In diesem Bild kam das Ergebnis an; es wartet im Postfach auf das nächste `poll`.
            assert!(ws.plugins.host.has_pending());
            assert!(delay <= Duration::from_millis(50), "{delay:?}");
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "Netz-Auftrag endet nicht"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    bild(&mut ws, &ctx, vec![]);
    assert!(!ws.plugins.host.has_pending(), "zugestellt");
}

/// Handtest F2: „Zusatzmodule“ und das Untermenü eines Plug-ins mit mehreren Befehlen zeigen
/// den Pfeil der App (Phosphor-Symbol wie die anderen Untermenüs), nicht egui's `⏵` (das der
/// Schrift fehlt und als „?“ erschien).
#[test]
fn addins_submenus_use_app_arrow() {
    let (mut ws, ctx) = arbeitsbereich("pfeil", &["test-faelle"], Config::default());
    let mut shell = ShellState::default();
    let mut got = MenuRequest::None;
    let arrow = planora_app::icons::glyph(planora_app::icons::Icon::PathSeparator).to_string();
    let seen = menue_bild(&mut ws, &ctx, &mut shell, vec![], &mut got);
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Datei", &mut got);
    assert!(
        !seen.iter().any(|s| s.text.contains('⏵')),
        "{}",
        join(&seen)
    );
    let zusatz = find(&seen, "Zusatzmodule").unwrap().rect;
    assert!(
        seen.iter()
            .any(|s| s.text == arrow && (s.rect.center().y - zusatz.center().y).abs() < 4.0),
        "Pfeil neben „Zusatzmodule“: {}",
        join(&seen)
    );
    let seen = menue_klick(&mut ws, &ctx, &mut shell, &seen, "Zusatzmodule", &mut got);
    assert!(
        !seen.iter().any(|s| s.text.contains('⏵')),
        "{}",
        join(&seen)
    );
    let faelle = find(&seen, "Test-Fälle").unwrap_or_else(|| panic!("{}", join(&seen)));
    assert!(
        seen.iter()
            .any(|s| s.text == arrow && (s.rect.center().y - faelle.rect.center().y).abs() < 4.0),
        "Pfeil neben „Test-Fälle“: {}",
        join(&seen)
    );
}

// ---- Hinweis auf den Katalog beim ersten Start (Plug-in-Katalog Task 4) ----

/// App mit dem Hinweis (in Tests sonst aus), Konfiguration in Temp mit dem Stand `config`.
struct HinweisApp {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
    seen: Vec<Seen>,
    cfg: PathBuf,
}

impl HinweisApp {
    fn neu(name: &str, config: Config) -> Self {
        let dir = common::temp_root(&format!("planora-hinweis-{name}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ws = Workspace::new(
            Some(planora_project::library::Library::open(&dir.join("Projekte")).unwrap()),
            config,
        );
        ws.config_path = dir.join("config.json");
        assert_ne!(ws.config_path, Config::config_path(), "nie die echte Datei");
        let cfg = ws.config_path.clone();
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut app = PlanoraApp::for_tests(ws);
        app.enable_catalog_hint();
        HinweisApp {
            ctx,
            app,
            time: 0.0,
            seen: Vec::new(),
            cfg,
        }
    }

    fn bild(&mut self, events: Vec<Event>) {
        use eframe::App as _;
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        self.seen = collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
    }

    fn einschwingen(&mut self) {
        for _ in 0..4 {
            self.bild(vec![]);
        }
    }

    fn sieht(&self, text: &str) -> bool {
        find(&self.seen, text).is_some()
    }

    fn klick(&mut self, text: &str) {
        let at = find(&self.seen, text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(&self.seen)))
            .rect
            .center();
        let b = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.bild(vec![Event::PointerMoved(at)]);
        self.bild(vec![b(true)]);
        self.bild(vec![b(false)]);
        self.einschwingen();
    }

    fn gespeichert(&self) -> bool {
        Config::read_from(&self.cfg).unwrap().catalog_hint_shown
    }
}

const HINWEIS_TEXT: &str = "Es gibt Zusatzmodule für PlanoraCAD, z. B. Elektronik. Jetzt ansehen?";

#[test]
fn hint_shown_once() {
    let mut a = HinweisApp::neu("einmal", Config::default());
    a.einschwingen();
    assert!(a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
    assert!(a.sieht("Katalog öffnen") && a.sieht("Später"));
    a.klick("Später");
    assert!(!a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
    assert!(!a.app.addins_window().is_open());
    assert!(a.app.ws().config.catalog_hint_shown);
    assert!(a.gespeichert());
    // Neuer Start mit der gespeicherten Konfiguration: kein Hinweis.
    let mut b = HinweisApp::neu("einmal2", Config::read_from(&a.cfg).unwrap());
    b.einschwingen();
    assert!(!b.sieht(HINWEIS_TEXT), "{}", join(&b.seen));
}

#[test]
fn hint_escape_is_later() {
    let mut a = HinweisApp::neu("escape", Config::default());
    a.einschwingen();
    assert!(a.sieht(HINWEIS_TEXT));
    a.bild(escape());
    a.einschwingen();
    assert!(!a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
    assert!(!a.app.addins_window().is_open());
    assert!(a.gespeichert());
}

#[test]
fn hint_opens_catalog() {
    use planora_app::addins_window::AddinsTab;
    let mut a = HinweisApp::neu("katalog", Config::default());
    a.einschwingen();
    a.klick("Katalog öffnen");
    assert!(!a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
    assert!(a.app.addins_window().is_open());
    assert_eq!(a.app.addins_window().tab(), AddinsTab::Catalog);
    assert!(a.gespeichert());
}

#[test]
fn hint_waits_for_other_prompt() {
    let mut a = HinweisApp::neu("wartet", Config::default());
    a.app.ws_mut().prompt = Some(Prompt::Notice("offen".to_string()));
    a.einschwingen();
    assert!(!a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
    assert!(!a.app.ws().config.catalog_hint_shown);
    a.app.ws_mut().prompt = None;
    a.einschwingen();
    assert!(a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
}

#[test]
fn hint_off_when_already_shown() {
    let config = Config {
        catalog_hint_shown: true,
        ..Config::default()
    };
    let mut a = HinweisApp::neu("schon", config);
    a.einschwingen();
    assert!(!a.sieht(HINWEIS_TEXT), "{}", join(&a.seen));
}

/// E4-028: Eine Meldung aus `ui.status` verdrängt den reinen Hinweis (`info`) nur im Tab bzw.
/// Fenster, aus dem sie kommt. Ein Befehl aus dem Kontextmenü einer Fläche in einem eigenen
/// Fenster lässt den Hinweis des Hauptfensters stehen; aus der Fläche im Hauptfenster weicht er
/// (Handtest F4).
#[test]
fn info_kept_for_message_from_other_window() {
    use planora_app::canvas::registry::intern;
    let (mut ws, ctx) = arbeitsbereich("hinweis-fenster", &["test-faelle"], Config::default());
    let w = intern(FAELLE, "pruef");
    // Der Arbeitsbereich ist gezeigt (sein Wechsel meldet selbst etwas, vorher abklingen lassen).
    planora_app::plugin_canvas::switch_area(
        &mut ws,
        planora_app::drawing_state::WorkArea::Plugin(w),
    );
    for _ in 0..3 {
        bild(&mut ws, &ctx, vec![]);
    }
    let waehlen = |ws: &mut Workspace, fenster: bool| {
        let ui = &mut ws.active_tab_mut().state.canvas_ui;
        if fenster {
            ui.detached.insert(w);
        } else {
            ui.detached.remove(&w);
        }
        ui.chosen.push((w, "status-knopf".to_string(), None));
        planora_app::plugin_canvas::deliver(ws);
    };
    let gemeldet = |ws: &Workspace| {
        let texte: Vec<String> = ws
            .plugins
            .status
            .history()
            .map(|e| e.text.clone())
            .collect();
        (
            texte.iter().filter(|t| t.ends_with("Fertig: 3")).count(),
            texte,
        )
    };
    ws.active_tab_mut().state.info = Some("Rückgängig: Quader".into());
    waehlen(&mut ws, true);
    bild(&mut ws, &ctx, vec![]);
    let (n, texte) = gemeldet(&ws);
    assert_eq!(n, 1, "die Meldung kam: {texte:?}");
    assert_eq!(
        ws.active_tab().state.info.as_deref(),
        Some("Rückgängig: Quader"),
        "aus einem anderen Fenster bleibt der Hinweis"
    );
    waehlen(&mut ws, false);
    bild(&mut ws, &ctx, vec![]);
    assert_eq!(
        gemeldet(&ws).0,
        2,
        "{:?} {:?}",
        gemeldet(&ws).1,
        ws.active_tab().state.message
    );
    assert_eq!(
        ws.active_tab().state.info,
        None,
        "aus dem Hauptfenster weicht er: {:?}",
        gemeldet(&ws).1
    );
}
