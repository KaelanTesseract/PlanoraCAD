//! Plug-ins Etappe 2, Task 8: der Datei-Dialog für Plug-ins (Griffe je Instanz, Speichern
//! atomar) und das Ordner-Recht (Wahl in der Nachfrage, Pfadprüfung, Zurücknehmen, Konfiguration).
//! Alles in Temp-Ordnern mit dem Prüf-Plug-in `test-faelle` (dem dafür `fs-folder` ins Manifest
//! geschrieben wird).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_plugin_host::EntryState;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::rights::Answer;
use planora_plugin_host::runtime::{CommandContext, FileMode};
use planora_project::config::{Config, PluginConfig};
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
/// Fälle des Befehls `vertrag` von test-faelle (Ziel des Aufrufs; gleiche Namen im Plug-in).
const VERTRAG_GRIFF_ABBRUCH: u64 = 10;
const VERTRAG_ORDNER_ABBRUCH: u64 = 12;
const VERTRAG_RECHT: u64 = 13;

/// Fundorte in Temp mit `test-faelle`, das hier auch `fs-folder` verlangt.
fn orte(root: &Path) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    let manifest = std::fs::read_dir(&p.user)
        .unwrap()
        .map(|e| e.unwrap().path().join("plugin.toml"))
        .find(|m| m.is_file())
        .unwrap();
    let text = std::fs::read_to_string(&manifest).unwrap();
    let neu = text.replace("rights = [\"net\"]", "rights = [\"net\", \"fs-folder\"]");
    assert_ne!(text, neu, "Rechte-Zeile im Manifest nicht gefunden");
    std::fs::write(&manifest, neu).unwrap();
    p
}

/// Arbeitsbereich mit Konfiguration in Temp und laufendem `test-faelle` (Konfiguration `config`).
fn arbeitsbereich_mit(
    name: &str,
    config: Config,
    root: Option<PathBuf>,
) -> (Workspace, egui::Context, PathBuf) {
    planora_i18n::set_global(planora_i18n::german());
    let neu = root.is_none();
    let root = root.unwrap_or_else(|| common::temp_root(&format!("planora-plugfiles-{name}")));
    let mut ws = Workspace::new(Some(Library::open(&root.join("projekte")).unwrap()), config);
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    let places = if neu {
        orte(&root.join("plugins"))
    } else {
        let p = root.join("plugins");
        Places {
            bundled: vec![p.join("mitgeliefert")],
            user: p.join("benutzer"),
            cache: p.join("cache"),
        }
    };
    ws.plugins = Plugins::new(places, &ws.config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    warten(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    std::fs::create_dir_all(root.join("daten")).unwrap();
    (ws, ctx, root)
}

fn arbeitsbereich(name: &str) -> (Workspace, egui::Context, PathBuf) {
    arbeitsbereich_mit(name, Config::default(), None)
}

fn state(ws: &Workspace) -> EntryState {
    ws.plugins
        .host
        .entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .state
        .clone()
}

fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

fn warten(ws: &mut Workspace, ctx: &egui::Context) {
    let start = Instant::now();
    loop {
        bild(ws, ctx);
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        if !busy {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Einige Bilder; die Meldungen der Plug-ins aus der Statuszeile.
fn meldungen(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..4 {
        ws.active_tab_mut().state.message = None;
        bild(ws, ctx);
        seen.extend(ws.active_tab().state.message.clone());
    }
    seen
}

/// Führt den Befehl aus und liefert die Meldungen danach.
fn befehl(ws: &mut Workspace, ctx: &egui::Context, command: &str) -> Vec<String> {
    plugin_document::run_command(ws, FAELLE, command);
    meldungen(ws, ctx)
}

/// Eine Meldung, die `teil` enthält, muss dabei sein.
fn hat(m: &[String], teil: &str) {
    assert!(
        m.iter().any(|t| t.contains(teil)),
        "„{teil}“ fehlt in {m:?}"
    );
}

/// Startet den Datei-Dialog mit `command` und wählt `path` (oder bricht ab).
fn waehlen(
    ws: &mut Workspace,
    ctx: &egui::Context,
    command: &str,
    path: Option<PathBuf>,
) -> Vec<String> {
    plugin_document::run_command(ws, FAELLE, command);
    bild(ws, ctx);
    assert!(ws.plugins.file_request().is_some(), "kein Datei-Dialog");
    ws.plugins.finish_file(path);
    meldungen(ws, ctx)
}

/// Fragt das Ordner-Recht an und beantwortet die Nachfrage mit `folder`/`write`.
fn ordner_erlauben(ws: &mut Workspace, ctx: &egui::Context, a: Answer, folder: &Path, write: bool) {
    plugin_document::run_command(ws, FAELLE, "ordner-recht");
    bild(ws, ctx);
    let front = ws.plugins.prompts.front().expect("Nachfrage").clone();
    assert_eq!(front.right, Right::FsFolder);
    // Ohne Ordner gilt „Erlauben“ nicht: die Nachfrage bleibt.
    ws.plugins.answer(Answer::Allow);
    assert_eq!(ws.plugins.prompts.front(), Some(&front));
    ws.plugins
        .answer_folder(a, Some(folder.to_path_buf()), write);
    hat(&meldungen(ws, ctx), "ergebnis: granted");
}

#[test]
fn open_file_read() {
    let (mut ws, ctx, root) = arbeitsbereich("open");
    let a = root.join("daten").join("a.txt");
    std::fs::write(&a, "hallo").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "datei");
    bild(&mut ws, &ctx);
    let r = ws.plugins.file_request().expect("Datei-Dialog");
    assert_eq!(r.plugin, FAELLE);
    assert_eq!(r.mode, FileMode::Open);
    assert_eq!(r.chooser.mode, planora_app::file_chooser::ChooserMode::Open);
    // Der Dialog wird gezeichnet (ohne Panik), dann wählt der Nutzer.
    bild(&mut ws, &ctx);
    ws.plugins.finish_file(Some(a));
    hat(&meldungen(&mut ws, &ctx), "datei 1: 5 Bytes");
    assert!(ws.plugins.file_request().is_none());
}

#[test]
fn save_file_write() {
    let (mut ws, ctx, root) = arbeitsbereich("save");
    let b = root.join("daten").join("b.txt");
    std::fs::write(&b, "alt und länger").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "speichern");
    bild(&mut ws, &ctx);
    let r = ws.plugins.file_request().expect("Datei-Dialog");
    assert_eq!(r.mode, FileMode::Save);
    assert_eq!(r.chooser.mode, planora_app::file_chooser::ChooserMode::Save);
    assert_eq!(r.chooser.file_name, "b.txt");
    ws.plugins.finish_file(Some(b.clone()));
    hat(&meldungen(&mut ws, &ctx), "gespeichert 1: ok");
    assert_eq!(std::fs::read(&b).unwrap(), b"gespeichert");
    // Atomar: keine Zwischendatei bleibt liegen.
    let namen: Vec<String> = std::fs::read_dir(root.join("daten"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(namen, ["b.txt"]);
}

#[test]
fn cancelled_result() {
    let (mut ws, ctx, _root) = arbeitsbereich("cancel");
    let m = waehlen(&mut ws, &ctx, "datei", None);
    hat(&m, "ergebnis: cancelled");
    assert!(ws.plugins.file_request().is_none());
}

#[test]
fn handle_invalid_after_restart() {
    let (mut ws, ctx, root) = arbeitsbereich("restart");
    let a = root.join("daten").join("a.txt");
    std::fs::write(&a, "abc").unwrap();
    hat(
        &waehlen(&mut ws, &ctx, "datei", Some(a)),
        "datei 1: 3 Bytes",
    );
    hat(&befehl(&mut ws, &ctx, "griff-eins"), "datei 1: 3 Bytes");
    ws.plugins.restart(FAELLE);
    warten(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    hat(
        &befehl(&mut ws, &ctx, "griff-eins"),
        &planora_i18n::tr!("plugin-file-bad-handle"),
    );
}

#[test]
fn file_limit_64mib() {
    let (mut ws, ctx, root) = arbeitsbereich("limit");
    let gross = root.join("daten").join("a.txt");
    let f = std::fs::File::create(&gross).unwrap();
    f.set_len((64 << 20) + 1).unwrap();
    drop(f);
    let zu_gross = planora_i18n::tr!("plugin-data-too-large", max = "64");
    hat(&waehlen(&mut ws, &ctx, "datei", Some(gross)), &zu_gross);
    // Ebenso im freigegebenen Ordner.
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &root.join("daten"), false);
    hat(&befehl(&mut ws, &ctx, "ordner-lesen"), &zu_gross);
}

#[test]
fn folder_read_list() {
    let (mut ws, ctx, root) = arbeitsbereich("read");
    let daten = root.join("daten");
    std::fs::write(daten.join("a.txt"), "1234").unwrap();
    std::fs::create_dir(daten.join("unter")).unwrap();
    // Ohne Recht: Fehler.
    hat(
        &befehl(&mut ws, &ctx, "ordner-lesen"),
        &planora_i18n::tr!("plugin-right-missing", right = "fs-folder"),
    );
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, false);
    hat(
        &befehl(&mut ws, &ctx, "ordner-lesen"),
        "ordner: a.txt,unter/ a.txt: 4 Bytes",
    );
    // Gespeichert mit Ordner, ohne Schreiben.
    let c = &ws.config.plugins[FAELLE];
    assert_eq!(
        c.rights.get("fs-folder").map(String::as_str),
        Some("allowed")
    );
    assert_eq!(c.folder.as_deref(), Some(daten.as_path()));
    assert!(!c.folder_write);
}

#[test]
fn folder_once_not_saved() {
    let (mut ws, ctx, root) = arbeitsbereich("once");
    let daten = root.join("daten");
    std::fs::write(daten.join("a.txt"), "1").unwrap();
    ordner_erlauben(&mut ws, &ctx, Answer::Once, &daten, false);
    hat(&befehl(&mut ws, &ctx, "ordner-lesen"), "a.txt: 1 Bytes");
    let c = ws.config.plugins.get(FAELLE).cloned().unwrap_or_default();
    assert_eq!(c.folder, None);
    assert!(!c.rights.contains_key("fs-folder"));
    // Nach dem Neustart gilt der Ordner nicht mehr.
    ws.plugins.restart(FAELLE);
    warten(&mut ws, &ctx);
    hat(
        &befehl(&mut ws, &ctx, "ordner-lesen"),
        &planora_i18n::tr!("plugin-right-missing", right = "fs-folder"),
    );
}

#[test]
fn folder_write_needs_flag() {
    let (mut ws, ctx, root) = arbeitsbereich("write");
    let daten = root.join("daten");
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, false);
    hat(
        &befehl(&mut ws, &ctx, "ordner-schreiben"),
        &planora_i18n::tr!("plugin-folder-read-only"),
    );
    assert!(!daten.join("neu.txt").exists());
    ws.plugins.revoke(FAELLE, Right::FsFolder);
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    assert!(ws.config.plugins[FAELLE].folder_write);
    hat(&befehl(&mut ws, &ctx, "ordner-schreiben"), "geschrieben");
    assert_eq!(std::fs::read(daten.join("neu.txt")).unwrap(), b"neu");
}

#[test]
fn folder_escape_dotdot() {
    let (mut ws, ctx, root) = arbeitsbereich("dotdot");
    let daten = root.join("daten");
    std::fs::write(root.join("geheim.txt"), "geheim").unwrap();
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    hat(
        &befehl(&mut ws, &ctx, "ordner-ausbruch"),
        &planora_i18n::tr!("plugin-folder-bad-path", path = "../geheim.txt"),
    );
}

/// Legt in `dir` einen Verweis `name` auf den Ordner `target` an (Windows: Junction, sonst
/// symbolischer Link).
fn verweis(dir: &Path, name: &str, target: &Path) {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(dir.join(name))
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J: {out:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, dir.join(name)).unwrap();
}

/// Review Focus 5. Unter Windows eine echte Junction (`mklink /J`, braucht keine Rechte): sie muss
/// über `symlink_metadata().file_type().is_symlink()` als Verweis erkannt werden (rohe
/// Analysepunkt-Attribute prüft das Programm absichtlich nicht, sonst fielen OneDrive-Platzhalter
/// mit); unter Linux ein symbolischer Link.
#[test]
fn folder_escape_symlink() {
    let (mut ws, ctx, root) = arbeitsbereich("link");
    let daten = root.join("daten");
    let draussen = root.join("draussen");
    std::fs::create_dir_all(&draussen).unwrap();
    std::fs::write(draussen.join("geheim.txt"), "geheim").unwrap();
    verweis(&daten, "verweis", &draussen);
    assert!(daten.join("verweis").join("geheim.txt").is_file());
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    let link = planora_i18n::tr!("plugin-folder-link");
    let m = befehl(&mut ws, &ctx, "ordner-verweis");
    hat(&m, &format!("verweis: {link} | {link} | {link}"));
    assert!(!draussen.join("neu.txt").exists());
    // Die Wurzel selbst darf ein Verweis sein (der Nutzer hat sie gewählt): sie wird einmal
    // aufgelöst, nur Verweise darunter werden abgelehnt.
    let wurzel = root.join("wurzel-verweis");
    verweis(&root, "wurzel-verweis", &daten);
    ws.plugins.revoke(FAELLE, Right::FsFolder);
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &wurzel, false);
    std::fs::write(daten.join("a.txt"), "1").unwrap();
    hat(&befehl(&mut ws, &ctx, "ordner-lesen"), "a.txt: 1 Bytes");
}

#[test]
fn revoked_folder_errors() {
    let (mut ws, ctx, root) = arbeitsbereich("revoke");
    let daten = root.join("daten");
    std::fs::write(daten.join("a.txt"), "1").unwrap();
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    hat(&befehl(&mut ws, &ctx, "ordner-lesen"), "a.txt: 1 Bytes");
    ws.plugins.revoke(FAELLE, Right::FsFolder);
    let revoked = planora_i18n::tr!("plugin-right-revoked", right = "fs-folder");
    hat(&befehl(&mut ws, &ctx, "ordner-lesen"), &revoked);
    hat(&befehl(&mut ws, &ctx, "ordner-schreiben"), &revoked);
    let c = ws.config.plugins.get(FAELLE).cloned().unwrap_or_default();
    assert_eq!(c.folder, None);
    assert!(!c.folder_write);
    assert!(!c.rights.contains_key("fs-folder"));
}

#[test]
fn config_folder_roundtrip_lenient() {
    // Nur gesetzte Felder werden geschrieben.
    let leer = serde_json::to_value(PluginConfig::default()).unwrap();
    assert!(leer.get("folder").is_none() && leer.get("folder_write").is_none());
    // Ein absoluter Pfad dieses Systems (unter Linux ist „C:/…“ relativ).
    let daten = std::env::temp_dir().join("Daten");
    let mit = PluginConfig {
        folder: Some(daten.clone()),
        folder_write: true,
        ..PluginConfig::default()
    };
    let v = serde_json::to_value(&mit).unwrap();
    assert_eq!(v["folder"], daten.to_str().unwrap());
    assert_eq!(v["folder_write"], true);
    let mut c = Config::default();
    c.plugins.insert("a".into(), mit.clone());
    let text = serde_json::to_string(&c).unwrap();
    let zurueck: Config = serde_json::from_str(&text).unwrap();
    assert_eq!(zurueck.plugins["a"], mit);
    // Nachsichtig: falsche Typen kosten nur das eine Feld.
    let kaputt: Config = serde_json::from_str(
        r#"{"plugins": {"a": {"enabled": false, "folder": 5, "folder_write": "ja"},
                        "b": {"folder": "", "folder_write": true},
                        "c": {"folder": "relativ/ordner"}}}"#,
    )
    .unwrap();
    assert!(!kaputt.plugins["a"].enabled);
    assert_eq!(kaputt.plugins["a"].folder, None);
    assert!(!kaputt.plugins["a"].folder_write);
    assert_eq!(kaputt.plugins["b"].folder, None);
    // Ein relativer Ordner gilt als nicht gesetzt.
    assert_eq!(kaputt.plugins["c"].folder, None);

    // Im Programm: erlaubt mit Ordner ⇒ nach einem Neustart des Programms gilt beides weiter.
    let (mut ws, ctx, root) = arbeitsbereich("config");
    let daten = root.join("daten");
    std::fs::write(daten.join("a.txt"), "12").unwrap();
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    let config = ws.config.clone();
    drop(ws);
    let (mut ws, ctx, _) = arbeitsbereich_mit("config", config, Some(root.clone()));
    assert_eq!(
        ws.plugins.folder_grant(FAELLE).map(|g| (g.root, g.write)),
        Some((daten.clone(), true))
    );
    hat(&befehl(&mut ws, &ctx, "ordner-lesen"), "a.txt: 2 Bytes");
    hat(&befehl(&mut ws, &ctx, "ordner-schreiben"), "geschrieben");
    // „erlaubt“ ohne Ordner gilt nicht: es wird wieder gefragt.
    let mut ohne = ws.config.clone();
    if let Some(p) = ohne.plugins.get_mut(FAELLE) {
        p.folder = None;
    }
    drop(ws);
    let (mut ws, ctx, _) = arbeitsbereich_mit("config", ohne, Some(root));
    assert!(ws.plugins.folder_grant(FAELLE).is_none());
    hat(
        &befehl(&mut ws, &ctx, "ordner-lesen"),
        &planora_i18n::tr!("plugin-right-missing", right = "fs-folder"),
    );
}

#[test]
fn write_error_hides_path() {
    let (mut ws, ctx, root) = arbeitsbereich("pfad");
    // Der Ordner der gewählten Datei fehlt: das Schreiben scheitert.
    let ziel = root.join("daten").join("weg").join("b.txt");
    plugin_document::run_command(&mut ws, FAELLE, "speichern");
    bild(&mut ws, &ctx);
    ws.plugins.finish_file(Some(ziel));
    let m = meldungen(&mut ws, &ctx);
    hat(&m, "gespeichert 1: ");
    assert!(!m.iter().any(|t| t.ends_with(": ok")), "{m:?}");
    let pfad = root.display().to_string();
    let roh = std::fs::canonicalize(&root).unwrap().display().to_string();
    assert!(
        !m.iter()
            .any(|t| t.contains(&pfad) || t.contains(&roh) || t.contains("daten")),
        "Pfad im Fehler: {m:?}"
    );
}

#[test]
fn filter_extensions_plain() {
    use planora_app::plugin_files::extensions;
    use planora_plugin_host::runtime::FileFilter;
    let f = FileFilter {
        label_key: "x".into(),
        extensions: vec![
            "TXT".into(),
            ".csv".into(),
            "*.Step".into(),
            "*".into(),
            "a/b".into(),
            "ä".into(),
            "tar gz".into(),
            "my_ext-2".into(),
            "txt".into(),
        ],
    };
    assert_eq!(extensions(&[f]), ["txt", "csv", "step", "my_ext-2"]);
}

// ---- Plug-ins Etappe 5, Task 5: Dateien und Ordner in Stücken ----

/// FNV-1a mit 64 Bit, wie in `test-faelle`.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Die Namen im Ordner, sortiert.
fn namen(dir: &Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    n.sort();
    n
}

/// Wählt `path` mit `stueck-ziel` zum Speichern (ohne zu schreiben).
fn ziel_waehlen(ws: &mut Workspace, ctx: &egui::Context, path: &Path) {
    hat(
        &waehlen(ws, ctx, "stueck-ziel", Some(path.to_path_buf())),
        "ziel ",
    );
}

#[test]
fn read_large_file_in_chunks() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-lesen");
    let gross = root.join("daten").join("gross.txt");
    // 70 MiB, kein einfaches Muster (ein vertauschtes Stück fiele auf).
    let mut x: u32 = 1;
    let bytes: Vec<u8> = (0..70usize << 20)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    std::fs::write(&gross, &bytes).unwrap();
    // Am Stück scheitert es (über 64 MiB) …
    let zu_gross = planora_i18n::tr!("plugin-data-too-large", max = "64");
    hat(&waehlen(&mut ws, &ctx, "datei", Some(gross)), &zu_gross);
    // … in Stücken nicht.
    hat(
        &befehl(&mut ws, &ctx, "stueck-lesen"),
        &format!("gelesen 73400320 {:016x}", fnv(&bytes)),
    );
}

#[test]
fn read_at_past_end_is_short_then_empty() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-rand");
    let a = root.join("daten").join("a.txt");
    std::fs::write(&a, "0123456789").unwrap();
    hat(
        &waehlen(&mut ws, &ctx, "datei", Some(a)),
        "datei 1: 10 Bytes",
    );
    hat(&befehl(&mut ws, &ctx, "stueck-rand"), "rand 2 0");
}

#[test]
fn append_then_finish_replaces_target_atomically() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-fertig");
    let daten = root.join("daten");
    let b = daten.join("b.txt");
    std::fs::write(&b, "alt").unwrap();
    ziel_waehlen(&mut ws, &ctx, &b);
    hat(&befehl(&mut ws, &ctx, "stueck-halb"), "halb ok");
    // Bis `finish` bleibt das Ziel, wie es war; die Zwischendatei liegt daneben.
    assert_eq!(std::fs::read(&b).unwrap(), b"alt");
    assert_eq!(
        namen(&daten),
        ["b.txt", "b.txt.planora.test-faelle.planora-part"]
    );
    hat(&befehl(&mut ws, &ctx, "stueck-fertig"), "fertig ok");
    assert_eq!(std::fs::read(&b).unwrap(), b"teil1 teil2");
    assert_eq!(namen(&daten), ["b.txt"]);
    // Mehrere MiB in Stücken.
    hat(
        &befehl(&mut ws, &ctx, "stueck-schreiben-3"),
        "geschrieben 3145728",
    );
    let neu = std::fs::read(&b).unwrap();
    assert_eq!(neu.len(), 3 << 20);
    assert!(neu.iter().enumerate().all(|(i, v)| *v == (i % 251) as u8));
    assert_eq!(namen(&daten), ["b.txt"]);
}

/// `files.abort` (Beweis vor dem Einfrieren, Task 18): `vertrag` Fall 10 hängt an den gewählten
/// Griff an und verwirft; die Zwischendatei ist weg, das Ziel bleibt, `finish` danach scheitert
/// mit `not-appending`.
#[test]
fn abort_drops_appended_bytes() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-abbruch");
    let daten = root.join("daten");
    let b = daten.join("b.txt");
    std::fs::write(&b, "alt").unwrap();
    ziel_waehlen(&mut ws, &ctx, &b);
    plugin_document::run_command_in(
        &mut ws,
        FAELLE,
        "vertrag",
        CommandContext {
            workspace: None,
            target: Some(VERTRAG_GRIFF_ABBRUCH),
        },
    );
    hat(&meldungen(&mut ws, &ctx), "vertrag-griff not-appending");
    assert_eq!(std::fs::read(&b).unwrap(), b"alt");
    assert_eq!(namen(&daten), ["b.txt"]);
}

#[test]
fn instance_end_mid_append_keeps_target() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-ende");
    let daten = root.join("daten");
    let b = daten.join("b.txt");
    std::fs::write(&b, "alt").unwrap();
    let pruefen = |daten: &Path| {
        assert_eq!(std::fs::read(daten.join("b.txt")).unwrap(), b"alt");
        assert_eq!(namen(daten), ["b.txt"]);
    };
    // Neustart.
    ziel_waehlen(&mut ws, &ctx, &b);
    hat(&befehl(&mut ws, &ctx, "stueck-halb"), "halb ok");
    assert!(
        daten
            .join("b.txt.planora.test-faelle.planora-part")
            .exists()
    );
    ws.plugins.restart(FAELLE);
    warten(&mut ws, &ctx);
    pruefen(&daten);
    // Ausfall.
    ziel_waehlen(&mut ws, &ctx, &b);
    hat(&befehl(&mut ws, &ctx, "stueck-halb"), "halb ok");
    plugin_document::run_command(&mut ws, FAELLE, "panik");
    meldungen(&mut ws, &ctx);
    assert!(matches!(state(&ws), EntryState::Failed(_)));
    pruefen(&daten);
    // Abschalten.
    ws.plugins.restart(FAELLE);
    warten(&mut ws, &ctx);
    ziel_waehlen(&mut ws, &ctx, &b);
    hat(&befehl(&mut ws, &ctx, "stueck-halb"), "halb ok");
    ws.plugins.set_enabled(FAELLE, false);
    bild(&mut ws, &ctx);
    pruefen(&daten);
}

#[test]
fn finish_without_append_fails() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-ohne");
    let b = root.join("daten").join("b.txt");
    std::fs::write(&b, "alt").unwrap();
    ziel_waehlen(&mut ws, &ctx, &b);
    hat(&befehl(&mut ws, &ctx, "stueck-fertig"), "not-appending");
    assert_eq!(std::fs::read(&b).unwrap(), b"alt");
}

#[test]
fn append_needs_save_handle() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-offen");
    let daten = root.join("daten");
    let a = daten.join("a.txt");
    std::fs::write(&a, "alt").unwrap();
    hat(
        &waehlen(&mut ws, &ctx, "datei", Some(a.clone())),
        "datei 1: 3 Bytes",
    );
    hat(
        &befehl(&mut ws, &ctx, "stueck-halb"),
        &planora_i18n::tr!("plugin-file-read-only"),
    );
    assert_eq!(std::fs::read(&a).unwrap(), b"alt");
    assert_eq!(namen(&daten), ["a.txt"]);
}

#[test]
fn folder_chunks_need_write_grant() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-ordner");
    let daten = root.join("daten");
    std::fs::write(daten.join("a.txt"), "12345").unwrap();
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, false);
    let nur_lesen = planora_i18n::tr!("plugin-folder-read-only");
    hat(
        &befehl(&mut ws, &ctx, "ordner-stuecke"),
        &format!("ordner-stuecke: size 5 | read 234 | append {nur_lesen} | finish {nur_lesen}"),
    );
    assert_eq!(namen(&daten), ["a.txt"]);
    // Mit „auch schreiben“.
    ws.plugins.revoke(FAELLE, Right::FsFolder);
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    hat(
        &befehl(&mut ws, &ctx, "ordner-stuecke"),
        "ordner-stuecke: size 5 | read 234 | append ok | finish ok",
    );
    assert_eq!(std::fs::read(daten.join("neu.txt")).unwrap(), b"stueck");
    assert_eq!(namen(&daten), ["a.txt", "neu.txt"]);
}

/// Beweis vor dem Einfrieren (Task 18): `rights.granted` meldet die Freigabe des Ordners, ohne
/// zu fragen (`vertrag` Fall 13), und `folder.abort` verwirft einen Anhang: keine Teildatei, das
/// Ziel bleibt, `finish` danach scheitert mit `not-appending` (Fall 12).
#[test]
fn folder_abort_and_granted() {
    let (mut ws, ctx, root) = arbeitsbereich("ordner-abbruch");
    let daten = root.join("daten");
    std::fs::write(daten.join("vertrag.txt"), "alt").unwrap();
    let fall = |ws: &mut Workspace, ctx: &egui::Context, n: u64| {
        plugin_document::run_command_in(
            ws,
            FAELLE,
            "vertrag",
            CommandContext {
                workspace: None,
                target: Some(n),
            },
        );
        meldungen(ws, ctx)
    };
    hat(&fall(&mut ws, &ctx, VERTRAG_RECHT), "vertrag-recht false");
    assert!(ws.plugins.prompts.is_empty(), "granted fragt nicht");
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    hat(&fall(&mut ws, &ctx, VERTRAG_RECHT), "vertrag-recht true");
    hat(
        &fall(&mut ws, &ctx, VERTRAG_ORDNER_ABBRUCH),
        "vertrag-ordner not-appending",
    );
    assert_eq!(std::fs::read(daten.join("vertrag.txt")).unwrap(), b"alt");
    assert_eq!(namen(&daten), ["vertrag.txt"]);
}

/// Eine neue Instanz hängt im Ordner an, bevor ihr erstes Ereignis (Datei-Dialog, Nachfrage,
/// Netz) das Programm erreicht: das späte Aufräumen der alten Instanz darf ihren Anhang nicht
/// verwerfen (sonst fehlte dem Ziel nach `finish` der erste Teil).
#[test]
fn late_generation_event_keeps_live_append() {
    let (mut ws, ctx, root) = arbeitsbereich("stueck-generation");
    let daten = root.join("daten");
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    ws.plugins.restart(FAELLE);
    warten(&mut ws, &ctx);
    assert_eq!(state(&ws), EntryState::Running);
    hat(&befehl(&mut ws, &ctx, "ordner-teil-1"), "teil ok");
    // Das erste Ereignis der neuen Instanz kommt erst jetzt an.
    hat(
        &waehlen(&mut ws, &ctx, "datei", None),
        "ergebnis: cancelled",
    );
    hat(&befehl(&mut ws, &ctx, "ordner-teil-2"), "teile fertig");
    assert_eq!(
        std::fs::read(daten.join("teil.txt")).unwrap(),
        b"teil1 teil2"
    );
    assert_eq!(namen(&daten), ["teil.txt"]);
}

/// Anhänge gehören einer Generation: ein spätes `forget_older` derselben lässt sie stehen, eine
/// neuere Instanz (`chunk_instance`) oder das Ende der Instanz verwirft sie.
#[test]
fn appends_belong_to_their_generation() {
    use planora_app::plugin_files::FilesShared;
    let root = common::temp_root("planora-plugfiles-generation");
    std::fs::create_dir_all(&root).unwrap();
    let ziel = root.join("z.txt");
    std::fs::write(&ziel, "alt").unwrap();
    let f = FilesShared::default();
    let h = f.register("p", ziel.clone(), FileMode::Save);
    f.chunk_instance("p", 5);
    f.append("p", h, b"a").unwrap();
    // Das erste Ereignis derselben Instanz kommt spät: nichts wird verworfen.
    f.forget_older("p", 5);
    let h = f.register("p", ziel.clone(), FileMode::Save);
    f.chunk_instance("p", 5);
    f.append("p", h, b"b").unwrap();
    f.finish("p", h).unwrap();
    assert_eq!(std::fs::read(&ziel).unwrap(), b"ab");
    // Eine neuere Instanz verwirft den Anhang der alten.
    f.chunk_instance("p", 5);
    f.append("p", h, b"x").unwrap();
    f.chunk_instance("p", 6);
    assert_eq!(f.finish("p", h), Err("not-appending".to_string()));
    // Ebenso ein spätes `forget_older` mit neuerer Generation und das Ende der Instanz.
    f.append("p", h, b"y").unwrap();
    f.forget_older("p", 7);
    let h = f.register("p", ziel.clone(), FileMode::Save);
    f.chunk_instance("p", 7);
    f.append("p", h, b"z").unwrap();
    f.forget_instance("p");
    assert_eq!(std::fs::read(&ziel).unwrap(), b"ab");
    assert_eq!(namen(&root), ["z.txt"]);
}

/// Ein Job liest den Griff aus dem Datei-Dialog über `FilesShared` (nur lesen).
#[test]
fn job_reads_chosen_file() {
    let (mut ws, ctx, root) = arbeitsbereich("job-datei");
    let a = root.join("daten").join("a.txt");
    std::fs::write(&a, "hallo").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "datei");
    bild(&mut ws, &ctx);
    ws.plugins.finish_file(Some(a));
    hat(&meldungen(&mut ws, &ctx), "datei 1: 5 Bytes");
    // Fall 7: `datei` mit dem zuletzt gewählten Griff.
    ws.plugins.host.run_command_in(
        FAELLE,
        "job",
        planora_plugin_host::runtime::CommandContext {
            workspace: None,
            target: Some(7),
        },
    );
    // Das Ergebnis stellt die App im Bild zu (Task 10): `on-job` meldet es.
    let want = "job 1 done size 5 teil al alles hallo | schreiben not-in-job";
    let start = Instant::now();
    while !ws.plugins.status.history().any(|e| e.text.ends_with(want)) {
        bild(&mut ws, &ctx);
        assert!(start.elapsed() < Duration::from_secs(30), "Job kam nicht");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// ---- Restpunkte Task 5: Filter, Fehlerpfade, Generationen, egui-Klicks, eigene Anhänge ----

fn filter(label: &str, ext: &[&str]) -> planora_plugin_host::runtime::FileFilter {
    planora_plugin_host::runtime::FileFilter {
        label_key: label.into(),
        extensions: ext.iter().map(|e| e.to_string()).collect(),
    }
}

/// Die Namen der Dateien, die die Auswahl gerade zeigt.
fn gezeigt(c: &planora_app::file_chooser::FileChooser) -> Vec<String> {
    let mut n: Vec<String> = c
        .entries()
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.name.clone())
        .collect();
    n.sort();
    n
}

/// E2-012: Mehrere Filter eines Plug-ins bleiben getrennt (je Filter ein Dateityp wie im
/// System-Dialog); die Liste zeigt die Dateien des gewählten, beim Speichern kommt seine Endung
/// an den Namen.
#[test]
fn filters_stay_separate() {
    use planora_app::file_chooser::FileType;
    use planora_app::plugin_files::FileRequest;
    let root = common::temp_root("filter-getrennt");
    std::fs::create_dir_all(&root).unwrap();
    for n in ["a.txt", "b.png", "c.csv", "d.bin"] {
        std::fs::write(root.join(n), "x").unwrap();
    }
    let texte = |k: &str| format!("<{k}>");
    let mut r = FileRequest::new(
        "p.x".into(),
        1,
        1,
        FileMode::Save,
        &[filter("text", &["txt", "csv"]), filter("bild", &["PNG"])],
        &texte,
        "neu",
        root.clone(),
    );
    assert_eq!(
        r.chooser.file_types(),
        [
            FileType {
                label: "<text>".into(),
                extensions: vec!["txt".into(), "csv".into()]
            },
            FileType {
                label: "<bild>".into(),
                extensions: vec!["png".into()]
            },
        ]
    );
    assert_eq!(r.chooser.file_type(), 0);
    assert_eq!(gezeigt(&r.chooser), ["a.txt", "c.csv"]);
    assert_eq!(r.chooser.target(), Some(root.join("neu.txt")));
    r.chooser.set_file_type(1);
    assert_eq!(gezeigt(&r.chooser), ["b.png"]);
    assert_eq!(r.chooser.target(), Some(root.join("neu.png")));
    assert_eq!(
        planora_app::file_chooser::file_type_text(&r.chooser.file_types()[0]),
        "<text> (*.txt; *.csv)"
    );
}

/// E2-036: Mehrteilige Endungen (`tar.gz`) bleiben im Filter und werden gegen das Ende des ganzen
/// Namens geprüft.
#[test]
fn multi_part_extension_matches() {
    use planora_app::plugin_files::{FileRequest, filter_extensions};
    let f = filter(
        "archiv",
        &["*.tar.gz", ".Tar.Bz2", "tar..gz", "tar.", "zip"],
    );
    assert_eq!(filter_extensions(&f), ["tar.gz", "tar.bz2", "zip"]);
    let root = common::temp_root("filter-mehrteilig");
    std::fs::create_dir_all(&root).unwrap();
    for n in ["a.tar.gz", "b.gz", "c.tar", "d.zip", "e.TAR.GZ"] {
        std::fs::write(root.join(n), "x").unwrap();
    }
    let texte = |k: &str| k.to_string();
    let r = FileRequest::new(
        "p.x".into(),
        1,
        1,
        FileMode::Save,
        &[f],
        &texte,
        "paket",
        root.clone(),
    );
    assert_eq!(gezeigt(&r.chooser), ["a.tar.gz", "d.zip", "e.TAR.GZ"]);
    assert_eq!(r.chooser.target(), Some(root.join("paket.tar.gz")));
}

/// E2-037: `folder.write` im Fehlerfall (das Ziel lässt sich nicht ersetzen, hier unter Windows
/// schreibgeschützt; unter Linux läuft die Prüfkopie als root und darf das): Fehler ohne Pfad,
/// das Ziel bleibt, keine Zwischendatei bleibt liegen.
#[cfg(windows)]
#[test]
fn folder_write_error_path() {
    let (mut ws, ctx, root) = arbeitsbereich("ordner-fehler");
    let daten = root.join("daten");
    let neu = daten.join("neu.txt");
    std::fs::write(&neu, "alt").unwrap();
    let mut rechte = std::fs::metadata(&neu).unwrap().permissions();
    rechte.set_readonly(true);
    std::fs::set_permissions(&neu, rechte.clone()).unwrap();
    ordner_erlauben(&mut ws, &ctx, Answer::Allow, &daten, true);
    let m = befehl(&mut ws, &ctx, "ordner-schreiben");
    let fehler = planora_i18n::tr!("plugin-file-failed", error = "");
    hat(&m, &fehler);
    assert!(!m.iter().any(|t| t.contains("geschrieben")), "{m:?}");
    let pfad = root.display().to_string();
    let roh = std::fs::canonicalize(&root).unwrap().display().to_string();
    assert!(
        !m.iter()
            .any(|t| t.contains(&pfad) || t.contains(&roh) || t.contains("daten")),
        "Pfad im Fehler: {m:?}"
    );
    assert_eq!(std::fs::read(&neu).unwrap(), b"alt");
    assert_eq!(namen(&daten), ["neu.txt"], "keine Zwischendatei");
    #[allow(
        clippy::permissions_set_readonly_false,
        reason = "nur Aufräumen im Test"
    )]
    rechte.set_readonly(false);
    std::fs::set_permissions(&neu, rechte).unwrap();
}

/// E2-037: Eine Dateiwahl, die noch der alten Instanz gehört (die Instanz wurde neu gestartet,
/// bevor der Nutzer gewählt hat), vergibt keinen Griff: weder die neue Instanz noch ein anderer
/// Aufruf kann die Datei damit lesen.
#[test]
fn stale_generation_handle_refused() {
    let (mut ws, ctx, root) = arbeitsbereich("alte-generation");
    let a = root.join("daten").join("a.txt");
    std::fs::write(&a, "abc").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "datei");
    bild(&mut ws, &ctx);
    let alt = ws.plugins.file_request().expect("Datei-Dialog").generation;
    // Neustart nur im Host: Die Dateiwahl der alten Instanz steht noch offen (das erste
    // Ereignis der neuen Instanz, das sie wegräumt, ist noch nicht angekommen), der Nutzer wählt.
    ws.plugins.host.restart(FAELLE);
    assert_ne!(ws.plugins.host.generation(FAELLE), Some(alt));
    assert_eq!(ws.plugins.file_request().map(|r| r.generation), Some(alt));
    ws.plugins.finish_file(Some(a));
    warten(&mut ws, &ctx);
    for h in 1..=3 {
        assert_eq!(
            ws.plugins.document.files.read(FAELLE, h),
            Err(planora_i18n::tr!("plugin-file-bad-handle")),
            "Griff {h}"
        );
    }
    hat(
        &befehl(&mut ws, &ctx, "griff-eins"),
        &planora_i18n::tr!("plugin-file-bad-handle"),
    );
}

/// Ein Bild mit `events`; liefert die Texte im Bild (mit Lage).
fn bild_mit(
    ws: &mut Workspace,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> Vec<common::Seen> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

/// Wartet (Bild für Bild), bis eine Meldung mit `teil` im Verlauf der Statuszeile steht (sie kann
/// schon in einem der Bilder eines Klicks angekommen sein).
fn im_verlauf(ws: &mut Workspace, ctx: &egui::Context, teil: &str) {
    let start = Instant::now();
    while !ws.plugins.status.history().any(|e| e.text.contains(teil)) {
        bild(ws, ctx);
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "„{teil}“ kam nicht"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Klickt mit der Maus auf den Text `text` im Bild (wie ein Nutzer: bewegen, drücken, loslassen)
/// und zeichnet danach noch ein Bild.
fn klick(ws: &mut Workspace, ctx: &egui::Context, text: &str) -> Vec<common::Seen> {
    let seen = bild_mit(ws, ctx, vec![]);
    let at = common::find(&seen, text)
        .unwrap_or_else(|| panic!("„{text}“ nicht im Bild: {}", common::join(&seen)))
        .rect
        .center();
    let knopf = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    bild_mit(ws, ctx, vec![egui::Event::PointerMoved(at)]);
    bild_mit(ws, ctx, vec![knopf(true)]);
    bild_mit(ws, ctx, vec![knopf(false)]);
    bild_mit(ws, ctx, vec![])
}

/// E2-037: Die Ordner-Nachfrage mit echten Klicks: „Ordner wählen …“ öffnet die Auswahl, dort
/// „Diesen Ordner wählen“, dann der Haken „auch schreiben“ und „Erlauben“. Der Ordner gilt danach
/// mit Schreibrecht, das Plug-in schreibt hinein.
#[test]
fn folder_prompt_click_through_egui() {
    let (mut ws, ctx, root) = arbeitsbereich("ordner-klicks");
    let daten = root.join("daten");
    plugin_document::run_command(&mut ws, FAELLE, "ordner-recht");
    bild(&mut ws, &ctx);
    assert_eq!(
        ws.plugins.prompts.front().map(|p| p.right),
        Some(Right::FsFolder)
    );
    klick(
        &mut ws,
        &ctx,
        &planora_i18n::tr!("plugin-ask-folder-choose"),
    );
    let chooser = ws
        .plugins
        .folder_ask
        .chooser
        .as_mut()
        .expect("Ordnerauswahl");
    // Den Ordner tippt der Nutzer oben ein (Enter wechselt dorthin).
    chooser.dir_text = daten.display().to_string();
    assert!(chooser.go_to_text());
    klick(&mut ws, &ctx, &planora_app::file_chooser::choose_folder());
    assert!(ws.plugins.folder_ask.chooser.is_none(), "Auswahl zu");
    assert_eq!(
        ws.plugins
            .folder_ask
            .folder
            .as_deref()
            .map(|f| std::fs::canonicalize(f).unwrap()),
        Some(std::fs::canonicalize(&daten).unwrap())
    );
    assert!(!ws.plugins.folder_ask.write);
    klick(&mut ws, &ctx, &planora_i18n::tr!("plugin-ask-folder-write"));
    assert!(ws.plugins.folder_ask.write, "Haken gesetzt");
    klick(&mut ws, &ctx, &planora_i18n::tr!("plugin-ask-allow"));
    im_verlauf(&mut ws, &ctx, "ergebnis: granted");
    let g = ws.plugins.folder_grant(FAELLE).expect("Ordner frei");
    assert!(g.write && g.saved, "{g:?}");
    hat(&befehl(&mut ws, &ctx, "ordner-schreiben"), "geschrieben");
    assert_eq!(std::fs::read(daten.join("neu.txt")).unwrap(), b"neu");
}

/// E2-037: Der Datei-Dialog mit echten Klicks: eine Datei in der Liste anklicken, dann „Öffnen“;
/// das Plug-in liest sie über den neuen Griff.
#[test]
fn file_dialog_click_through_egui() {
    let (mut ws, ctx, root) = arbeitsbereich("datei-klicks");
    let daten = root.join("daten");
    std::fs::write(daten.join("a.txt"), "hallo").unwrap();
    std::fs::write(daten.join("b.png"), "nein").unwrap();
    plugin_document::run_command(&mut ws, FAELLE, "datei");
    bild(&mut ws, &ctx);
    let r = ws.plugins.file_requests.front_mut().expect("Datei-Dialog");
    r.chooser.dir_text = daten.display().to_string();
    assert!(r.chooser.go_to_text());
    // Der Filter des Plug-ins zeigt nur Textdateien.
    let seen = bild_mit(&mut ws, &ctx, vec![]);
    assert!(
        common::find(&seen, "b.png").is_none(),
        "{}",
        common::join(&seen)
    );
    klick(&mut ws, &ctx, "a.txt");
    klick(&mut ws, &ctx, &planora_i18n::tr!("chooser-open"));
    assert!(ws.plugins.file_request().is_none(), "Dialog zu");
    im_verlauf(&mut ws, &ctx, "datei 1: 5 Bytes");
}

/// E5-018: Zwei Plug-ins hängen an dieselbe Datei an: jedes hat seine eigene Zwischendatei
/// `<Ziel>.<Kennung>.planora-part`, keines zerstört die des anderen.
#[test]
fn two_plugins_have_own_append_path() {
    use planora_app::plugin_files::FilesShared;
    let root = common::temp_root("zwei-anhaenge");
    std::fs::create_dir_all(&root).unwrap();
    let ziel = root.join("b.txt");
    std::fs::write(&ziel, "alt").unwrap();
    let f = FilesShared::default();
    let ha = f.register("a.eins", ziel.clone(), FileMode::Save);
    let hb = f.register("b.zwei", ziel.clone(), FileMode::Save);
    f.append("a.eins", ha, b"AAA").unwrap();
    f.append("b.zwei", hb, b"BBB").unwrap();
    f.append("a.eins", ha, b"aaa").unwrap();
    assert_eq!(
        namen(&root),
        [
            "b.txt",
            "b.txt.a.eins.planora-part",
            "b.txt.b.zwei.planora-part"
        ]
    );
    f.finish("a.eins", ha).unwrap();
    assert_eq!(std::fs::read(&ziel).unwrap(), b"AAAaaa");
    f.finish("b.zwei", hb).unwrap();
    assert_eq!(std::fs::read(&ziel).unwrap(), b"BBB");
    assert_eq!(namen(&root), ["b.txt"]);
}
