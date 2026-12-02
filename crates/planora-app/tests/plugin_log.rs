//! Plug-ins Etappe 7, Task 14: das Protokoll je Plug-in (wie die Ausgabe von „Skripts und
//! Add-Ins“ in Fusion). Ring mit höchstens `MAX_LOG_ENTRIES` Einträgen, Filter nach Stufe und
//! Text, „Kopieren“ als Zeilen „HH:MM:SS  STUFE  Text“; Quellen: Einträge des Plug-ins,
//! Rechte-Entscheidungen und Zeitüberschreitungen. Der Knopf „Protokoll …“ steht in den Details
//! auch ohne Entwicklermodus und öffnet das Fenster „Protokoll – <Plug-in>“.
//!
//! Das Test-Plug-in `test-faelle` (aus `planora-plugin-host/tests/data`) ist in Temp installiert;
//! Konfiguration in Temp (nie in AppData).

mod common;

use common::{Seen, collect_seen, join};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::addins_window::AddinsWindow;
use planora_app::plugin_document;
use planora_app::plugin_log::{LogKind, MAX_LOG_ENTRIES, PluginLog, clock_text};
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, prompts, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::rights::Answer;
use planora_plugin_host::runtime::{CommandContext, Level};
use planora_project::config::Config;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
/// Fälle des Befehls `vertrag` von test-faelle (Ziel des Aufrufs; gleiche Namen im Plug-in).
const VERTRAG_LOG: u64 = 1;

fn paket() -> Package {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    Package::read(&std::fs::read(file).unwrap()).unwrap()
}

struct H {
    ws: Workspace,
    ctx: egui::Context,
    w: AddinsWindow,
}

/// Arbeitsbereich mit `test-faelle` (vom Nutzer installiert) und Konfiguration in Temp.
fn harness(name: &str, config: Config) -> H {
    harness_mit(name, config, false)
}

/// Wie [`harness`]; mit `ordner` verlangt `test-faelle` auch das Recht `fs-folder` (wie in
/// `plugin_files`).
fn harness_mit(name: &str, config: Config, ordner: bool) -> H {
    let root = common::temp_root(&format!("planora-plugin-log-{name}"));
    let places = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    std::fs::create_dir_all(&places.user).unwrap();
    plugin_places::install(&places, &paket(), None).unwrap();
    if ordner {
        let manifest = places.user.join(FAELLE).join("plugin.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let neu = text.replace("rights = [\"net\"]", "rights = [\"net\", \"fs-folder\"]");
        assert_ne!(text, neu, "Rechte-Zeile im Manifest nicht gefunden");
        std::fs::write(&manifest, neu).unwrap();
    }
    let mut ws = Workspace::new(None, config.clone());
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(places, &config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let mut h = H {
        ws,
        ctx,
        w: AddinsWindow::default(),
    };
    warten(&mut h);
    assert!(
        h.ws.plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == FAELLE && e.state == EntryState::Running),
        "test-faelle läuft"
    );
    h
}

fn bild(h: &mut H, events: Vec<Event>) -> Vec<Seen> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let (ws, w) = (&mut h.ws, &mut h.w);
    let out = h.ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        prompts::show(&ctx, ws);
        w.show_in(&ctx, ws);
        plugins::show(&ctx, ws);
    });
    let seen = collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

/// Bilder, bis kein Plug-in mehr lädt (höchstens 60 s).
fn warten(h: &mut H) {
    let start = Instant::now();
    loop {
        bild(h, vec![]);
        let busy =
            h.ws.plugins
                .host
                .entries()
                .iter()
                .any(|e| e.state == EntryState::Loading);
        if !busy {
            bild(h, vec![]);
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn klick(h: &mut H, seen: &[Seen], text: &str) -> Vec<Seen> {
    let at = seen
        .iter()
        .rev()
        .find(|s| s.text == text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect
        .center();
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

fn befehl(h: &mut H, id: &str) {
    plugin_document::run_command_in(
        &mut h.ws,
        FAELLE,
        id,
        CommandContext {
            workspace: None,
            target: None,
        },
    );
    bild(h, vec![]);
    bild(h, vec![]);
}

fn eintraege(h: &H, kind: LogKind) -> Vec<String> {
    h.ws.plugins
        .log
        .entries(FAELLE)
        .filter(|e| e.kind == kind)
        .map(|e| e.text.clone())
        .collect()
}

#[test]
fn ring_haelt_hoechstens() {
    let mut log = PluginLog::default();
    for i in 0..=MAX_LOG_ENTRIES {
        log.push("a.b", Level::Info, LogKind::Plugin, format!("zeile {i}"));
    }
    let texte: Vec<&str> = log.entries("a.b").map(|e| e.text.as_str()).collect();
    assert_eq!(texte.len(), MAX_LOG_ENTRIES);
    assert_eq!(MAX_LOG_ENTRIES, 2000);
    assert_eq!(texte[0], "zeile 1", "der erste ist weg");
    assert_eq!(
        texte[MAX_LOG_ENTRIES - 1],
        format!("zeile {MAX_LOG_ENTRIES}")
    );
    // Andere Plug-ins (und `dev/<id>`) haben je ihren eigenen Ring.
    assert_eq!(log.entries("dev/a.b").count(), 0);
    log.clear("a.b");
    assert_eq!(log.entries("a.b").count(), 0);
}

#[test]
fn filter_nach_stufe_und_text() {
    let mut log = PluginLog::default();
    log.push("a.b", Level::Info, LogKind::Plugin, "Start fertig".into());
    log.push("a.b", Level::Warning, LogKind::Plugin, "Langsam".into());
    log.push("a.b", Level::Error, LogKind::Error, "Datei fehlt".into());
    log.push(
        "a.b",
        Level::Info,
        LogKind::Right,
        "Recht „net“: abgelehnt".into(),
    );
    let texte = |min, s: &str| -> Vec<String> {
        log.filtered("a.b", min, s)
            .into_iter()
            .map(|e| e.text.clone())
            .collect()
    };
    assert_eq!(texte(Level::Info, "").len(), 4);
    assert_eq!(texte(Level::Warning, ""), ["Langsam", "Datei fehlt"]);
    assert_eq!(texte(Level::Error, ""), ["Datei fehlt"]);
    // Suche ohne Groß/klein, zusammen mit der Stufe.
    assert_eq!(texte(Level::Info, "DATEI"), ["Datei fehlt"]);
    assert_eq!(
        texte(Level::Info, "a"),
        [
            "Start fertig",
            "Langsam",
            "Datei fehlt",
            "Recht „net“: abgelehnt"
        ]
    );
    assert!(texte(Level::Error, "langsam").is_empty());
    assert!(log.filtered("x.y", Level::Info, "").is_empty());
}

#[test]
fn kopieren_gibt_zeilen() {
    planora_i18n::with_lang(&planora_i18n::english(), || {
        let mut log = PluginLog::default();
        let t = jiff::Timestamp::from_second(1_800_000_000).unwrap();
        log.push_at("a.b", t, Level::Info, LogKind::Plugin, "text".into());
        log.push_at("a.b", t, Level::Error, LogKind::Error, "kaputt".into());
        let uhr = clock_text(t);
        assert_eq!(uhr.len(), 8, "{uhr}");
        assert!(
            uhr.chars().enumerate().all(|(i, c)| if i == 2 || i == 5 {
                c == ':'
            } else {
                c.is_ascii_digit()
            }),
            "{uhr}"
        );
        assert_eq!(
            log.copy_text("a.b", Level::Info, ""),
            format!("{uhr}  INFO  text\n{uhr}  ERROR  kaputt")
        );
        // Kopiert wird, was der Filter zeigt.
        assert_eq!(
            log.copy_text("a.b", Level::Warning, ""),
            format!("{uhr}  ERROR  kaputt")
        );
        assert_eq!(log.copy_text("a.b", Level::Info, "nichts"), "");
    });
}

#[test]
fn log_write_steht_im_protokoll() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        // `test-faelle` meldet beim Start einen unbekannten Platz (`menu.nirgends`) als Eintrag
        // in sein Protokoll (`HostEvent::Log`, wie `log.write`).
        let mut h = harness("log", Config::default());
        let plugin = eintraege(&h, LogKind::Plugin);
        assert!(
            plugin.iter().any(|t| t.contains("menu.nirgends")),
            "{plugin:?}"
        );
        let e =
            h.ws.plugins
                .log
                .entries(FAELLE)
                .find(|e| e.kind == LogKind::Plugin)
                .unwrap();
        assert_eq!(e.level, Level::Warning);
        // Ein echter Aufruf von `log.write` aus dem Plug-in (`vertrag` Fall 1, Beweis vor dem
        // Einfrieren): Text und Stufe kommen unverändert an, und zwar nur einmal.
        plugin_document::run_command_in(
            &mut h.ws,
            FAELLE,
            "vertrag",
            CommandContext {
                workspace: None,
                target: Some(VERTRAG_LOG),
            },
        );
        bild(&mut h, vec![]);
        bild(&mut h, vec![]);
        let neu: Vec<_> =
            h.ws.plugins
                .log
                .entries(FAELLE)
                .filter(|e| e.kind == LogKind::Plugin && e.text == "vertrag log.write")
                .map(|e| e.level)
                .collect();
        assert_eq!(
            neu,
            [Level::Warning],
            "{:?}",
            eintraege(&h, LogKind::Plugin)
        );
    });
}

#[test]
fn rechte_entscheidung_steht_im_protokoll() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("recht", Config::default());
        befehl(&mut h, "recht");
        assert_eq!(h.ws.plugins.prompts.len(), 1, "eine Nachfrage zu net");
        assert_eq!(h.ws.plugins.prompts[0].right, Right::Net);
        h.ws.plugins.answer(Answer::Deny);
        assert_eq!(eintraege(&h, LogKind::Right), ["Recht „net“: abgelehnt"]);
        // „Zurücknehmen“ steht ebenso darin.
        h.ws.plugins.revoke(FAELLE, Right::Net);
        assert_eq!(
            eintraege(&h, LogKind::Right),
            ["Recht „net“: abgelehnt", "Recht „net“: zurückgenommen"]
        );
    });
}

/// L-E7-017: „Zurücknehmen“ ohne Entscheidung über das Recht schreibt nichts ins Protokoll.
#[test]
fn revoke_without_right_logs_nothing() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("zuruecknehmen-leer", Config::default());
        h.ws.plugins.revoke(FAELLE, Right::Net);
        assert!(eintraege(&h, LogKind::Right).is_empty());
        // Nach einer Entscheidung ist es ein Eintrag, ein zweites Zurücknehmen keiner mehr.
        befehl(&mut h, "recht");
        h.ws.plugins.answer(Answer::Allow);
        h.ws.plugins.revoke(FAELLE, Right::Net);
        h.ws.plugins.revoke(FAELLE, Right::Net);
        assert_eq!(
            eintraege(&h, LogKind::Right),
            ["Recht „net“: erlaubt", "Recht „net“: zurückgenommen"]
        );
    });
}

/// L-E7-017: Das Entfernen des Plug-ins leert sein Protokoll.
#[test]
fn remove_clears_log() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("entfernen-protokoll", Config::default());
        befehl(&mut h, "recht");
        h.ws.plugins.answer(Answer::Deny);
        assert!(h.ws.plugins.log.entries(FAELLE).count() > 0);
        plugins::remove(&mut h.ws, FAELLE);
        assert_eq!(h.ws.plugins.log.entries(FAELLE).count(), 0);
    });
}

#[test]
fn zeitueberschreitung_steht_im_protokoll() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("frist", Config::default());
        befehl(&mut h, "endlos");
        let timeout = eintraege(&h, LogKind::Timeout);
        assert_eq!(timeout.len(), 1, "{timeout:?}");
        assert!(!timeout[0].is_empty());
        assert!(eintraege(&h, LogKind::Crash).is_empty());
        let e =
            h.ws.plugins
                .log
                .entries(FAELLE)
                .find(|e| e.kind == LogKind::Timeout)
                .unwrap();
        assert_eq!(e.level, Level::Error);
    });
}

#[test]
fn protokoll_auch_ohne_entwicklermodus() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut config = Config::default();
        config.plugin_dev.enabled = false;
        let mut h = harness("knopf", config);
        assert!(!h.ws.config.plugin_dev.enabled);
        h.w.open();
        h.w.select(FAELLE);
        bild(&mut h, vec![]);
        let seen = bild(&mut h, vec![]);
        let seen = klick(&mut h, &seen, "Protokoll …");
        assert_eq!(h.ws.plugins.log_windows.len(), 1);
        assert_eq!(h.ws.plugins.log_windows[0].key, FAELLE);
        let seen = {
            bild(&mut h, vec![]);
            let _ = seen;
            bild(&mut h, vec![])
        };
        let titel = format!("Protokoll – {}", h.ws.plugins.plugin_name(FAELLE));
        assert!(
            seen.iter().any(|s| s.text == titel),
            "Fenster „{titel}“ fehlt: {}",
            join(&seen)
        );
        // Die Zeile des Start-Eintrags steht im Fenster.
        assert!(
            seen.iter().any(|s| s.text.contains("menu.nirgends")),
            "{}",
            join(&seen)
        );
        // Ein zweiter Klick öffnet kein zweites Fenster für dasselbe Plug-in.
        planora_app::plugin_log_window::open(&mut h.ws.plugins, FAELLE);
        assert_eq!(h.ws.plugins.log_windows.len(), 1);
    });
}

#[test]
fn dev_absturz_steht_als_trace_im_protokoll() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("trace-dev", Config::default());
        // Der Entwicklungsordner gewinnt gegen das installierte Plug-in gleicher Kennung.
        let dir = common::temp_root("planora-plugin-log-trace-dev-bau")
            .join("planora")
            .join(FAELLE);
        paket().unpack_to(&dir).unwrap();
        h.ws.plugins.host.add_dev(dir).unwrap();
        warten(&mut h);
        befehl(&mut h, "absturz-trap");
        // Der Stacktrace steht unter dem Schlüssel `dev/<id>` (Ruling 9), nicht unter der Kennung.
        let key = format!("dev/{FAELLE}");
        let trace: Vec<String> =
            h.ws.plugins
                .log
                .entries(&key)
                .filter(|e| e.kind == LogKind::Trace)
                .map(|e| e.text.clone())
                .collect();
        assert_eq!(trace.len(), 1, "{trace:?}");
        assert!(trace[0].contains("test_faelle"), "{}", trace[0]);
        assert!(trace[0].contains(".rs:"), "{}", trace[0]);
        let e =
            h.ws.plugins
                .log
                .entries(&key)
                .find(|e| e.kind == LogKind::Trace)
                .unwrap();
        assert_eq!(e.level, Level::Error);
        assert!(
            h.ws.plugins
                .log
                .entries(&key)
                .any(|e| e.kind == LogKind::Crash),
            "der Absturz selbst steht auch darin"
        );
    });
}

#[test]
fn installierter_absturz_hat_keinen_trace_eintrag() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("trace-installiert", Config::default());
        befehl(&mut h, "absturz-trap");
        assert!(eintraege(&h, LogKind::Trace).is_empty());
        assert_eq!(eintraege(&h, LogKind::Crash).len(), 1);
    });
}

// --- Restpunkte Task 8 ---------------------------------------------------------------------------

/// L-E7-015: Die Suche schreibt den Text jedes Eintrags nur einmal klein (beim Anfügen), nicht
/// bei jeder Suche (also nicht je Bild).
#[test]
fn log_search_lowercases_once() {
    let mut log = PluginLog::default();
    let vorher = planora_app::plugin_log::lowercasings();
    for i in 0..5 {
        log.push(
            "a.b",
            Level::Info,
            LogKind::Plugin,
            format!("Eintrag {i} GROSS"),
        );
    }
    assert_eq!(planora_app::plugin_log::lowercasings() - vorher, 5);
    for _ in 0..10 {
        assert_eq!(log.filtered("a.b", Level::Info, "gross").len(), 5);
        assert_eq!(log.filtered("a.b", Level::Info, "  EINTRAG 3 ").len(), 1);
    }
    assert_eq!(
        planora_app::plugin_log::lowercasings() - vorher,
        5,
        "die Suche bildet nicht neu klein"
    );
}

/// Wie [`bild`], liefert aber auch, was ins Zwischenfach kopiert wurde.
fn bild_kopie(h: &mut H, events: Vec<Event>) -> (Vec<Seen>, Vec<String>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let (ws, w) = (&mut h.ws, &mut h.w);
    let out = h.ctx.run_ui(raw, |ui| {
        let ctx = ui.ctx().clone();
        prompts::show(&ctx, ws);
        w.show_in(&ctx, ws);
        plugins::show(&ctx, ws);
    });
    let seen = collect_seen(&out.shapes);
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
    (seen, copied)
}

/// Klick wie [`klick`], sammelt aber alles Kopierte der Bilder.
fn klick_kopie(h: &mut H, seen: &[Seen], text: &str) -> (Vec<Seen>, Vec<String>) {
    let at = seen
        .iter()
        .rev()
        .find(|s| s.text == text)
        .unwrap_or_else(|| panic!("„{text}“ fehlt: {}", join(seen)))
        .rect
        .center();
    let b = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut copied = Vec::new();
    for events in [vec![Event::PointerMoved(at)], vec![b(true)], vec![b(false)]] {
        copied.extend(bild_kopie(h, events).1);
    }
    let (seen, c) = bild_kopie(h, vec![]);
    copied.extend(c);
    (seen, copied)
}

/// Öffnet das Protokollfenster zu `key` und zeichnet es.
fn protokoll_offen(h: &mut H, key: &str) -> Vec<Seen> {
    planora_app::plugin_log_window::open(&mut h.ws.plugins, key);
    bild(h, vec![]);
    bild(h, vec![])
}

/// L-E7-014: „Kopieren“ legt die gezeigten Zeilen ins Zwischenfach, „Leeren“ löscht das Protokoll
/// des Plug-ins (und nur dieses).
#[test]
fn log_clear_and_copy() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("leeren-kopieren", Config::default());
        h.ws.plugins
            .log_push(FAELLE, Level::Info, LogKind::Plugin, "erste Zeile".into());
        h.ws.plugins.log_push(
            "planora.anderes",
            Level::Info,
            LogKind::Plugin,
            "fremd".into(),
        );
        let seen = protokoll_offen(&mut h, FAELLE);
        assert!(
            seen.iter().any(|s| s.text.contains("erste Zeile")),
            "{}",
            join(&seen)
        );
        let (seen, copied) = klick_kopie(&mut h, &seen, "Kopieren");
        assert_eq!(copied.len(), 1, "{copied:?}");
        assert!(copied[0].contains("erste Zeile"), "{}", copied[0]);
        assert!(
            copied[0].contains("menu.nirgends"),
            "auch der Starteintrag: {}",
            copied[0]
        );
        assert!(!copied[0].contains("fremd"), "{}", copied[0]);
        assert!(h.ws.plugins.log.entries(FAELLE).count() > 0);
        let (seen, copied) = klick_kopie(&mut h, &seen, "Leeren");
        assert!(copied.is_empty(), "{copied:?}");
        assert_eq!(h.ws.plugins.log.entries(FAELLE).count(), 0);
        assert_eq!(h.ws.plugins.log.entries("planora.anderes").count(), 1);
        assert!(
            !seen.iter().any(|s| s.text.contains("erste Zeile")),
            "{}",
            join(&seen)
        );
    });
}

/// L-E7-014: Ein Absturz (Failed/Crash) und ein Fehler (Failed/Error) stehen im Fenster als
/// Zeilen der Stufe FEHLER mit ihrem Text.
#[test]
fn failed_crash_and_error_shown() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("absturz-fehler", Config::default());
        befehl(&mut h, "absturz-trap");
        assert_eq!(eintraege(&h, LogKind::Crash).len(), 1);
        h.ws.plugins.log_push(
            FAELLE,
            Level::Error,
            LogKind::Error,
            "Laden gescheitert: kaputt".into(),
        );
        let crash = eintraege(&h, LogKind::Crash).remove(0);
        let seen = protokoll_offen(&mut h, FAELLE);
        let zeilen: Vec<&Seen> = seen.iter().filter(|s| s.text.contains("FEHLER")).collect();
        assert!(
            zeilen.iter().any(|s| s.text.ends_with(&crash)),
            "Absturz fehlt: {}",
            join(&seen)
        );
        assert!(
            zeilen
                .iter()
                .any(|s| s.text.ends_with("Laden gescheitert: kaputt")),
            "Fehler fehlt: {}",
            join(&seen)
        );
        // Beide überstehen die Mindeststufe Warnung.
        let alle = h.ws.plugins.log.filtered(FAELLE, Level::Warning, "");
        assert!(alle.iter().any(|e| e.kind == LogKind::Crash));
        assert!(alle.iter().any(|e| e.kind == LogKind::Error));
    });
}

/// L-E7-014: Die Entwicklungsfassung (`dev/<id>`) hat ihr eigenes Protokoll: „Protokoll …“ in den
/// Details öffnet es unter dem Zustandsschlüssel `dev/<id>`; das Fenster zeigt deren Zeilen, nicht
/// die der installierten Fassung.
#[test]
fn dev_entry_state_root() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness("dev-wurzel", Config::default());
        let dir = common::temp_root("planora-plugin-log-dev-wurzel-bau")
            .join("planora")
            .join(FAELLE);
        paket().unpack_to(&dir).unwrap();
        h.ws.plugins.host.add_dev(dir).unwrap();
        warten(&mut h);
        let key = format!("dev/{FAELLE}");
        // Unter dem Schlüssel der Fassung selbst (`log_push` nähme den der laufenden).
        h.ws.plugins
            .log
            .push(&key, Level::Info, LogKind::Plugin, "nur dev".into());
        h.ws.plugins.log.push(
            FAELLE,
            Level::Info,
            LogKind::Plugin,
            "nur installiert".into(),
        );
        h.w.open();
        h.w.select(FAELLE);
        bild(&mut h, vec![]);
        let seen = bild(&mut h, vec![]);
        klick(&mut h, &seen, "Protokoll …");
        assert_eq!(h.ws.plugins.log_windows.len(), 1);
        assert_eq!(h.ws.plugins.log_windows[0].key, key);
        bild(&mut h, vec![]);
        let seen = bild(&mut h, vec![]);
        assert!(
            seen.iter().any(|s| s.text.contains("nur dev")),
            "{}",
            join(&seen)
        );
        assert!(
            !seen.iter().any(|s| s.text.contains("nur installiert")),
            "{}",
            join(&seen)
        );
    });
}

/// Ruft `ordner-recht` auf und wartet auf die Nachfrage zu `fs-folder`.
fn ordner_nachfrage(h: &mut H) {
    befehl(h, "ordner-recht");
    let start = Instant::now();
    while h.ws.plugins.prompts.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(30), "keine Nachfrage");
        bild(h, vec![]);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        h.ws.plugins.prompts.front().map(|p| p.right),
        Some(Right::FsFolder)
    );
}

/// L-E7-014: Die Antwort auf die Ordner-Nachfrage geht über `answer`/`answer_folder` ins
/// Protokoll: „Erlauben“ mit Ordner steht darin, ohne Ordner bleibt die Nachfrage (kein Eintrag),
/// „Zurücknehmen“ und „Ablehnen“ stehen ebenso.
#[test]
fn answer_folder_wired() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let mut h = harness_mit("ordner-antwort", Config::default(), true);
        let ordner = common::temp_root("planora-plugin-log-ordner-antwort-daten");
        std::fs::create_dir_all(&ordner).unwrap();
        ordner_nachfrage(&mut h);
        // Ohne gewählten Ordner bleibt die Nachfrage, nichts im Protokoll.
        h.ws.plugins.answer(Answer::Allow);
        h.ws.plugins.answer_folder(Answer::Allow, None, false);
        assert_eq!(h.ws.plugins.prompts.len(), 1);
        assert!(eintraege(&h, LogKind::Right).is_empty());
        h.ws.plugins
            .answer_folder(Answer::Allow, Some(ordner), true);
        assert_eq!(h.ws.plugins.prompts.len(), 0);
        assert_eq!(
            eintraege(&h, LogKind::Right),
            ["Recht „fs-folder“: erlaubt"]
        );
        // Zurücknehmen und Ablehnen.
        h.ws.plugins.revoke(FAELLE, Right::FsFolder);
        ordner_nachfrage(&mut h);
        h.ws.plugins.answer_folder(Answer::Deny, None, false);
        assert_eq!(
            eintraege(&h, LogKind::Right),
            [
                "Recht „fs-folder“: erlaubt",
                "Recht „fs-folder“: zurückgenommen",
                "Recht „fs-folder“: abgelehnt"
            ]
        );
    });
}
