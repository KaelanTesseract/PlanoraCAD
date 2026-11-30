//! Stacktrace beim Absturz eines Entwicklungs-Plug-ins und Panic-Hook des SDK (Plug-ins Etappe 7,
//! Task 15): Ein Dev-Plug-in, das abstürzt, liefert `HostEvent::Trace` mit Rahmen je Zeile; ein
//! installiertes behält die kurze Meldung. Die Panik des Plug-ins steht vor dem Ausfall im
//! Protokoll (gekürzt auf `MAX_TEXT`).

use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Places};
use planora_plugin_host::runtime::{
    Dialog, Engine, HostCalls, HostInfo, LengthUnit, Level, Right, Theme, TraceFrame, format_trace,
};
use planora_plugin_host::{EntryState, FailKind, HostEvent, MAX_TEXT, PluginHost};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

fn wurzel(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "planora-plugin-trace-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn paket() -> Package {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    Package::read(&std::fs::read(file).unwrap()).unwrap()
}

fn orte(root: &std::path::Path, installiert: bool) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    if installiert {
        places::install(&p, &paket(), None).unwrap();
    }
    p
}

fn warten(h: &mut PluginHost) {
    let start = Instant::now();
    loop {
        h.poll();
        let state = h
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap()
            .state
            .clone();
        if state != EntryState::Loading {
            assert_eq!(state, EntryState::Running);
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Ein Host mit test-faelle: als Entwicklungsordner (`dev`) oder installiert.
fn gestartet(name: &str, dev: bool) -> (PluginHost, PathBuf) {
    let root = wurzel(name);
    let mut h = PluginHost::new(orte(&root, !dev));
    h.start_all(&BTreeMap::new());
    if dev {
        let dir = root.join("bau").join("planora").join(FAELLE);
        paket().unpack_to(&dir).unwrap();
        h.add_dev(dir).unwrap();
    }
    warten(&mut h);
    (h, root)
}

/// Die Meldung ist kurz: eine Zeile, ohne Stacktrace und ohne Pfade.
fn kurz(reason: &str) {
    assert!(!reason.is_empty());
    assert!(!reason.contains('\n'), "mehrzeilig: {reason}");
    assert!(!reason.contains("backtrace"), "{reason}");
    assert!(!reason.contains(".rs"), "{reason}");
    assert!(!reason.contains('\\'), "{reason}");
    assert!(!reason.contains("test_faelle"), "{reason}");
}

#[test]
fn dev_absturz_hat_stacktrace() {
    let (mut h, root) = gestartet("dev-trap", true);
    h.run_command(FAELLE, "absturz-trap");
    let events = h.poll();
    let traces: Vec<&String> = events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Trace { plugin, text } if plugin == FAELLE => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(traces.len(), 1, "{events:?}");
    let text = traces[0];
    assert!(text.contains("test_faelle"), "{text}");
    assert!(text.contains(".rs:"), "{text}");
    // Der Ausfall selbst bleibt: genau einmal, als Absturz, mit kurzer Meldung (der Stack steht
    // nur im Trace-Ereignis, nicht doppelt im Grund).
    let gruende: Vec<&String> = events
        .iter()
        .filter_map(|e| match e {
            HostEvent::Failed {
                reason,
                kind: FailKind::Crash,
                ..
            } => Some(reason),
            _ => None,
        })
        .collect();
    assert_eq!(gruende.len(), 1, "{events:?}");
    kurz(gruende[0]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn ohne_entwicklermodus_kein_stacktrace() {
    let (mut h, root) = gestartet("installiert", false);
    h.run_command(FAELLE, "absturz-trap");
    let events = h.poll();
    assert!(
        !events.iter().any(|e| matches!(e, HostEvent::Trace { .. })),
        "{events:?}"
    );
    // Die kurze Meldung wie vor Task 15: eine Zeile, kein Stacktrace, keine Pfade.
    let reason = events
        .iter()
        .find_map(|e| match e {
            HostEvent::Failed {
                reason,
                kind: FailKind::Crash,
                ..
            } => Some(reason),
            _ => None,
        })
        .unwrap_or_else(|| panic!("kein Absturz: {events:?}"));
    kurz(reason);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn panik_steht_im_protokoll() {
    let (mut h, root) = gestartet("panik", false);
    h.run_command(FAELLE, "absturz-panik");
    let events = h.poll();
    let log = events.iter().position(|e| {
        matches!(
            e,
            HostEvent::Log { level: Level::Error, text, .. } if text.starts_with("panic: absichtlich")
        )
    });
    let ausfall = events
        .iter()
        .position(|e| matches!(e, HostEvent::Failed { .. }));
    let (Some(log), Some(ausfall)) = (log, ausfall) else {
        panic!("Protokoll oder Ausfall fehlt: {events:?}");
    };
    assert!(log < ausfall, "die Panik steht vor dem Ausfall");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn riesige_panik_wird_gekuerzt() {
    let (mut h, root) = gestartet("panik-gross", false);
    h.run_command(FAELLE, "absturz-panik-gross");
    let events = h.poll();
    let text = events
        .iter()
        .find_map(|e| match e {
            HostEvent::Log {
                level: Level::Error,
                text,
                ..
            } if text.starts_with("panic: ") => Some(text),
            _ => None,
        })
        .unwrap_or_else(|| panic!("keine Panik im Protokoll: {events:?}"));
    assert!(text.len() <= MAX_TEXT, "{} Bytes", text.len());
    // Gekürzt, nicht vollständig: „panic: “, dann der Anfang der Meldung (100 KiB „ä“, weit über
    // `MAX_TEXT`) und am Ende „…“ an einer Zeichengrenze (`clip_to`), bis zur Grenze gefüllt.
    assert!(text.starts_with("panic: "), "{text}");
    assert!(
        text.ends_with('\u{2026}'),
        "kein Auslassungszeichen am Ende"
    );
    assert!(
        text.len() > MAX_TEXT - 4,
        "bis zur Grenze gefüllt: {} Bytes",
        text.len()
    );
    // Vor dem Auslassungszeichen steht nur Text der Meldung, kein Zeichen ist zerrissen.
    let rumpf = text["panic: ".len()..].trim_end_matches('\u{2026}');
    assert!(
        !rumpf.is_empty() && rumpf.chars().all(|c| c == 'ä'),
        "{rumpf:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn format_trace_ohne_angaben() {
    let leer = TraceFrame {
        function: None,
        file: None,
        line: None,
    };
    assert_eq!(format_trace(&[leer]), "  0: <unbekannt>");
    let voll = TraceFrame {
        function: Some("zahnrad::kontur".into()),
        file: Some("src/lib.rs".into()),
        line: Some(231),
    };
    let zwei = format_trace(&[
        TraceFrame {
            function: None,
            file: None,
            line: None,
        },
        TraceFrame {
            function: None,
            file: None,
            line: None,
        },
        voll,
    ]);
    assert_eq!(
        zwei.lines().last(),
        Some("  2: zahnrad::kontur (src/lib.rs:231)")
    );
}

#[test]
fn dev_absturz_in_init_hat_stacktrace() {
    let root = wurzel("init-trap");
    let mut h = PluginHost::new(orte(&root, false));
    h.set_language("x-init-absturz");
    h.start_all(&BTreeMap::new());
    let dir = root.join("bau").join("planora").join(FAELLE);
    paket().unpack_to(&dir).unwrap();
    h.add_dev(dir).unwrap();
    let start = Instant::now();
    let mut events = Vec::new();
    while !events.iter().any(|e| matches!(e, HostEvent::Failed { .. })) {
        events.extend(h.poll());
        assert!(start.elapsed() < Duration::from_secs(60), "{events:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    let text = events
        .iter()
        .find_map(|e| match e {
            HostEvent::Trace { plugin, text } if plugin == FAELLE => Some(text),
            _ => None,
        })
        .unwrap_or_else(|| panic!("kein Trace: {events:?}"));
    assert!(text.contains("test_faelle"), "{text}");
    assert!(text.contains(".rs:"), "{text}");
    let reason = events
        .iter()
        .find_map(|e| match e {
            HostEvent::Failed { reason, .. } => Some(reason),
            _ => None,
        })
        .unwrap();
    kurz(reason);
    let _ = std::fs::remove_dir_all(root);
}

/// Ein Host, der nichts mitschreibt.
struct Still;

impl HostCalls for Still {
    fn log(&mut self, _level: Level, _text: &str) {}
    fn message(&mut self, _level: Level, _text: &str) {}
    fn open_dialog(&mut self, _d: Dialog) -> Result<(), String> {
        Ok(())
    }
    fn close_dialog(&mut self, _id: &str) {}
    fn request_right(&mut self, _r: Right) -> u64 {
        1
    }
    fn right_granted(&self, _r: Right) -> bool {
        false
    }
    fn net_get(&mut self, _url: &str) -> Result<u64, String> {
        Ok(1)
    }
}

/// Der Stacktrace von `absturz-trap` auf der Laufzeit `engine`, mit eingeschaltetem Aufzeichnen
/// (wie bei einem Entwicklungs-Plug-in).
fn trace_auf(engine: &Engine) -> Vec<TraceFrame> {
    let p = paket();
    let mut inst = engine
        .instantiate(&p.manifest, &p.wasm, &p.languages, Box::new(Still))
        .expect("instantiate");
    inst.init(HostInfo {
        api_version: "1.0".into(),
        program_version: "0.0.0".into(),
        language: "de".into(),
        theme: Theme::Light,
        unit: LengthUnit::Mm,
        decimal: ".".into(),
        settings: vec![],
    })
    .expect("init");
    inst.set_trace(true);
    assert!(inst.run_command("absturz-trap").is_err());
    inst.last_trace().to_vec()
}

/// Die normale Laufzeit baut keine Debug-Angaben in den Stacktrace (kein addr2line-Kontext bei
/// jedem Trap, E7-019): es gibt Rahmen, aber ohne Datei und Zeile.
#[test]
fn release_engine_has_no_backtrace_details() {
    let rahmen = trace_auf(&Engine::new().unwrap());
    assert!(!rahmen.is_empty(), "keine Rahmen");
    assert!(
        rahmen.iter().all(|r| r.file.is_none() && r.line.is_none()),
        "{rahmen:?}"
    );
}

/// Die Laufzeit für Entwicklungs-Plug-ins liefert Namen, Datei und Zeile.
#[test]
fn dev_engine_has_backtrace_details() {
    let rahmen = trace_auf(&Engine::new_dev().unwrap());
    assert!(
        rahmen.iter().any(|r| {
            r.function
                .as_deref()
                .is_some_and(|f| f.contains("test_faelle"))
                && r.file.as_deref().is_some_and(|f| f.ends_with(".rs"))
                && r.line.is_some()
        }),
        "{rahmen:?}"
    );
}
