//! TP 10 Rest Task 2: Beenden während des Kaltbaus der Analyse-Pipelines. Kein Test ruft
//! `hard_exit` (es beendet auch den Testlauf); geprüft wird, was `finish` mit dem Ergebnis von
//! `prepare_exit` tut, und dass `release` vorher Dokumentsperren und Plug-ins freigibt (das harte
//! Ende überspringt alle Destruktoren). `prepare_exit` selbst und der Hintergrund-Faden sind in
//! `planora-render/tests/analysis_gpu.rs` geprüft.
//!
//! Nur mit cargo-nextest (jeder Test ein eigener Prozess). Unter einem einfachen `cargo test`
//! laufen alle Tests des Programms in einem Prozess: Ein Test, der `prepare_exit` ruft, hielte
//! die Speichersperre des Pipeline-Caches bis zum Prozessende fest (jedes spätere Speichern in
//! einem anderen Test hinge), und ein echtes `hard_exit` beendete das ganze Testprogramm samt
//! aller übrigen Tests. Die Tests hier schreiben zudem ins gemeinsame Protokoll (prozessweit);
//! gezählt wird darum nur der Zuwachs.

use planora_app::exit::{HARD_EXIT_LOG, finish, release};
use planora_app::plugins::Plugins;
use planora_app::workspace::Workspace;
use planora_plugin_host::EntryState;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Places};
use planora_plugin_host::runtime::CommandContext;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::ExitMode;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn hard_lines() -> usize {
    planora_app::diag::recent_lines(usize::MAX)
        .iter()
        .filter(|l| l.contains(HARD_EXIT_LOG))
        .count()
}

#[test]
fn hard_mode_logs_and_exits_with_zero() {
    let before = hard_lines();
    let mut code = None;
    finish(ExitMode::Hard, |c| code = Some(c));
    assert_eq!(code, Some(0), "hard exit with code 0");
    assert_eq!(hard_lines(), before + 1, "one English log line first");
}

#[test]
fn normal_mode_neither_logs_nor_exits() {
    let before = hard_lines();
    let mut called = false;
    finish(ExitMode::Normal, |_| called = true);
    assert!(!called, "normal exit returns to main");
    assert_eq!(hard_lines(), before);
}

const FAELLE: &str = "planora.test-faelle";
/// Fall des Befehls `vertrag` von test-faelle: beim `on-shutdown` schreibt das Plug-in
/// `data/vertrag/beendet.txt` in seinen Datenordner.
const VERTRAG_BEENDEN: u64 = 11;

/// Fundorte unter `root` mit test-faelle als mitgeliefertem Paket.
fn orte(root: &Path) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    places::install(&p, &pkg, None).unwrap();
    p
}

/// F1 der Schlussprüfung: `release` (in `on_exit` vor `finish`) gibt die Sperre jedes offenen
/// Dokuments frei und beendet die Plug-ins (`on-shutdown` läuft), bevor `finish(Hard)` den
/// Prozess ohne Destruktoren beenden würde. Ein zweites Freigeben (und das spätere `Drop` auf
/// dem normalen Weg) beendet kein Plug-in ein zweites Mal.
#[test]
fn release_frees_locks_and_shuts_plugins_down_before_finish() {
    let root = std::env::temp_dir().join(format!(
        "planora-exit-release-{}",
        planora_project::fsutil::new_id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let orte = orte(&root.join("plugins"));
    let beendet = orte.data().join(FAELLE).join("data/vertrag/beendet.txt");
    let mut ws = Workspace::new(
        Some(Library::open(&root.join("projekte")).unwrap()),
        Config::default(),
    );
    ws.plugins = Plugins::new(orte, &ws.config);
    let start = Instant::now();
    while !ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == FAELLE && e.state == EntryState::Running)
    {
        ws.plugins.host.poll();
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    ws.plugins.host.run_command_in(
        FAELLE,
        "vertrag",
        CommandContext {
            workspace: None,
            target: Some(VERTRAG_BEENDEN),
        },
    );
    ws.plugins.host.poll();
    // Ein gespeichertes, offenes Dokument hält seine Sperre.
    let project = ws.library.as_ref().unwrap().create_project("P").unwrap();
    let path = ws.save_as(&project, "Teil", "").unwrap();
    let dir = ws.library.as_ref().unwrap().root().resolve(&path).unwrap();
    let lock = dir.join(".sperre");
    assert!(lock.exists(), "the open document holds its lock");
    assert!(!beendet.exists(), "on-shutdown has not run yet");

    release(&mut ws);
    // Erst jetzt käme `finish(Hard)`: bis dahin ist alles freigegeben.
    let mut code = None;
    finish(ExitMode::Hard, |c| {
        assert!(!lock.exists(), "lock released before the hard exit");
        assert_eq!(
            std::fs::read(&beendet).ok().as_deref(),
            Some(&b"beendet"[..]),
            "on-shutdown ran before the hard exit"
        );
        code = Some(c);
    });
    assert_eq!(code, Some(0));
    // Nichts mehr zu beenden: weder ein zweites `release` noch das `Drop` des normalen Wegs
    // ruft `on-shutdown` noch einmal.
    assert_eq!(
        ws.plugins.host.shutdown_all(),
        0,
        "no plugin shut down twice"
    );
    release(&mut ws);
    drop(ws);
    let _ = std::fs::remove_dir_all(&root);
}
