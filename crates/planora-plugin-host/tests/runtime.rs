//! Die Laufzeit der Plug-ins (Plug-ins Etappe 1, Task 2): Vertrag, Fristen, Speichergrenze, Abschottung.

#[path = "support/source_hash.rs"]
mod source_hash;

use planora_plugin_host::canvas::CanvasCall;
use planora_plugin_host::manifest::Manifest;
use planora_plugin_host::package::Package;
use planora_plugin_host::runtime::{
    CallKind, Engine, HostCalls, Instance, JobSignal, PluginError, Speicherkonto,
};
use planora_plugin_host::runtime::{
    CanvasEvent, CommandContext, Dialog, DialogEvent, FieldValue, HostInfo, LengthUnit, Level,
    RequestResult, Right, StatusLevel, StatusText, Theme,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Was der Fake-Host mitgeschrieben hat.
#[derive(Default)]
struct Protokoll {
    meldungen: Vec<(Level, String)>,
    dialoge: Vec<Dialog>,
    rechte: Vec<Right>,
    netz: Vec<String>,
    /// Aufrufe an die Zeichenfläche (nimmt sie an, ohne zu zeichnen).
    zeichenflaeche: usize,
    /// Warnungen im Protokoll.
    warnungen: Vec<String>,
    /// `ui.status`.
    status: Vec<StatusText>,
    /// `ui.progress`: Schlüssel, Beschriftung, Anteil.
    balken: Vec<(String, String, Option<f32>)>,
    /// Die zuletzt gemeldete harte Frist des Aufrufs (`service_until`).
    frist: Option<Instant>,
    /// `data_usage` arbeitet langsam, wie eine Abfrage mit Schleife (bis zu 5 s).
    langsam: bool,
}

#[derive(Clone, Default)]
struct FakeHost(Arc<Mutex<Protokoll>>);

impl HostCalls for FakeHost {
    fn log(&mut self, level: Level, text: &str) {
        if level == Level::Warning {
            self.0.lock().unwrap().warnungen.push(text.to_string());
        }
    }
    fn status(&mut self, s: StatusText) {
        self.0.lock().unwrap().status.push(s);
    }
    fn progress(&mut self, key: &str, label: &str, fraction: Option<f32>) {
        let b = (key.to_string(), label.to_string(), fraction);
        self.0.lock().unwrap().balken.push(b);
    }
    fn message(&mut self, level: Level, text: &str) {
        self.0
            .lock()
            .unwrap()
            .meldungen
            .push((level, text.to_string()));
    }
    fn open_dialog(&mut self, d: Dialog) -> Result<(), String> {
        self.0.lock().unwrap().dialoge.push(d);
        Ok(())
    }
    fn close_dialog(&mut self, _id: &str) {}
    fn request_right(&mut self, r: Right) -> u64 {
        self.0.lock().unwrap().rechte.push(r);
        7
    }
    fn right_granted(&self, _r: Right) -> bool {
        false
    }
    fn net_get(&mut self, url: &str) -> Result<u64, String> {
        self.0.lock().unwrap().netz.push(url.to_string());
        Ok(9)
    }
    fn canvas(&mut self, _call: CanvasCall) -> Result<(), String> {
        self.0.lock().unwrap().zeichenflaeche += 1;
        Ok(())
    }
    fn service_until(&mut self, until: Instant) {
        self.0.lock().unwrap().frist = Some(until);
    }
    fn data_usage(&mut self) -> u64 {
        let (langsam, frist) = {
            let p = self.0.lock().unwrap();
            (p.langsam, p.frist)
        };
        if langsam {
            // Eine Abfrage mit Schleife über 5 s, die die gemeldete Frist selbst prüft; ohne
            // Frist liefe sie die ganzen 5 s.
            let ende = Instant::now() + Duration::from_secs(5);
            while Instant::now() < ende && frist.is_none_or(|f| Instant::now() < f) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        7
    }
}

fn data(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(file)
}

fn laden(name: &str) -> (Manifest, Package) {
    let bytes = std::fs::read(data(&format!("{name}.pcplugin"))).expect("Paket fehlt");
    let p = Package::read(&bytes).expect("Paket nicht lesbar");
    (p.manifest.clone(), p)
}

fn info(sprache: &str) -> HostInfo {
    HostInfo {
        api_version: "1.0".into(),
        program_version: "0.0.0".into(),
        language: sprache.into(),
        theme: Theme::Light,
        unit: LengthUnit::Mm,
        decimal: ".".into(),
        settings: vec![],
    }
}

fn instanz(engine: &Engine, m: &Manifest, p: &Package) -> (Instance, FakeHost) {
    let host = FakeHost::default();
    let inst = engine
        .instantiate(m, &p.wasm, &p.languages, Box::new(host.clone()))
        .expect("instantiate");
    (inst, host)
}

fn starten(name: &str, engine: &Engine) -> (Instance, FakeHost) {
    let (m, p) = laden(name);
    let (mut inst, host) = instanz(engine, &m, &p);
    inst.init(info("de")).expect("init");
    (inst, host)
}

#[test]
fn hallo_registers_command() {
    let engine = Engine::new().unwrap();
    let (m, p) = laden("beispiel-hallo");
    let (mut inst, _h) = instanz(&engine, &m, &p);
    let reg = inst.init(info("de")).unwrap();
    assert_eq!(reg.commands[0].id, "hallo");
    assert_eq!(reg.commands[0].label_key, "hallo-befehl");
}

#[test]
fn hallo_dialog_roundtrip() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("beispiel-hallo", &engine);
    inst.run_command("hallo").unwrap();
    {
        let p = host.0.lock().unwrap();
        assert_eq!(p.dialoge.len(), 1);
        assert_eq!(p.dialoge[0].id, "gruss");
        assert_eq!(p.dialoge[0].fields.len(), 2);
    }
    inst.handle_dialog(
        "gruss",
        DialogEvent::Ok(vec![
            ("name".into(), FieldValue::Text("Dennis".into())),
            ("laut".into(), FieldValue::Toggle(true)),
        ]),
    )
    .unwrap();
    let p = host.0.lock().unwrap();
    assert_eq!(
        p.meldungen,
        vec![(Level::Info, "HALLO, DENNIS!".to_string())]
    );
}

#[test]
fn hallo_falls_back_to_english() {
    let engine = Engine::new().unwrap();
    let (m, p) = laden("beispiel-hallo");
    let (mut inst, host) = instanz(&engine, &m, &p);
    inst.init(info("fr")).unwrap();
    inst.handle_dialog(
        "gruss",
        DialogEvent::Ok(vec![("name".into(), FieldValue::Text("Ann".into()))]),
    )
    .unwrap();
    assert_eq!(
        host.0.lock().unwrap().meldungen,
        vec![(Level::Info, "Hello, Ann!".to_string())]
    );
}

#[test]
fn endless_loop_times_out() {
    let engine = Engine::new().unwrap();
    let (mut inst, _h) = starten("test-faelle", &engine);
    let t = Instant::now();
    assert_eq!(inst.run_command("endlos"), Err(PluginError::Timeout));
    // Die Frist zählt Takte der Epochen-Uhr (5 s); auf einem ausgelasteten Prüfrechner kommen
    // die Takte verspätet (auf GitHub 12,8 s). Fest zugesagt ist nur die Wanduhr-Grenze (30 s).
    assert!(t.elapsed() < Duration::from_secs(35), "{:?}", t.elapsed());
}

#[test]
fn ui_call_deadline() {
    let engine = Engine::new().unwrap();
    let (mut inst, _h) = starten("test-faelle", &engine);
    inst.run_command("langsam-dialog").unwrap();
    let t = Instant::now();
    assert_eq!(
        inst.handle_dialog("langsam", DialogEvent::Cancel),
        Err(PluginError::Timeout)
    );
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
}

#[test]
fn memory_limit() {
    let engine = Engine::new().unwrap();
    let (mut m, p) = laden("test-faelle");
    m.memory_mb = 64;
    let (mut inst, _h) = instanz(&engine, &m, &p);
    inst.init(info("de")).unwrap();
    assert_eq!(inst.run_command("speicher"), Err(PluginError::OutOfMemory));
    // Das Programm lebt weiter: eine zweite Instanz lässt sich anlegen und benutzen.
    let (mut zweite, _h) = starten("test-faelle", &engine);
    assert_eq!(
        zweite.run_command("fehler"),
        Err(PluginError::Plugin("absichtlich".into()))
    );
}

#[test]
fn panic_is_trap() {
    let engine = Engine::new().unwrap();
    let (mut inst, _h) = starten("test-faelle", &engine);
    assert!(matches!(
        inst.run_command("panik"),
        Err(PluginError::Trap(_))
    ));
}

#[test]
fn plugin_error_is_not_failure() {
    let engine = Engine::new().unwrap();
    let (mut inst, _h) = starten("test-faelle", &engine);
    assert_eq!(
        inst.run_command("fehler"),
        Err(PluginError::Plugin("absichtlich".into()))
    );
    // Der Fehlertext des Plug-ins ist kein Ausfall: die Instanz arbeitet weiter.
    assert_eq!(
        inst.run_command("fehler"),
        Err(PluginError::Plugin("absichtlich".into()))
    );
}

#[test]
fn instance_unusable_after_trap() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    // `init` meldet noch „ablage-verboten“ (Task 10): hier zählt nur, was danach kommt.
    host.0.lock().unwrap().meldungen.clear();
    assert!(matches!(
        inst.run_command("panik"),
        Err(PluginError::Trap(_))
    ));
    assert!(matches!(
        inst.run_command("umgebung"),
        Err(PluginError::Load(_))
    ));
    assert!(matches!(
        inst.handle_dialog("x", DialogEvent::Cancel),
        Err(PluginError::Load(_))
    ));
    assert!(matches!(
        inst.on_result(1, RequestResult::Granted),
        Err(PluginError::Load(_))
    ));
    // Es wurde nichts mehr ausgeführt: keine Meldung von `umgebung`.
    assert!(host.0.lock().unwrap().meldungen.is_empty());
}

#[test]
fn wasi_is_empty() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    // `init` meldet noch „ablage-verboten“ (Task 10): hier zählt nur, was danach kommt.
    host.0.lock().unwrap().meldungen.clear();
    inst.run_command("umgebung").unwrap();
    let meldungen = host.0.lock().unwrap().meldungen.clone();
    assert_eq!(meldungen.len(), 1);
    // Die Zeit ist seit Etappe 5 die echte Uhr (siehe `wall_clock_is_real_and_whole_seconds`).
    let rest = meldungen[0]
        .1
        .strip_prefix("0 Variablen, Ordner: Fehler, Zeit: ")
        .expect("Umgebung leer");
    assert!(rest.parse::<u64>().unwrap() > 1_700_000_000);
}

#[test]
fn net_and_rights_reach_host() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    inst.run_command("netz").unwrap();
    inst.run_command("recht").unwrap();
    let p = host.0.lock().unwrap();
    assert_eq!(p.netz, vec!["https://example.org/".to_string()]);
    assert_eq!(p.rechte, vec![Right::Net]);
}

#[test]
fn call_kinds_have_deadlines() {
    assert_eq!(CallKind::Ui.ticks(), 20);
    assert_eq!(CallKind::Command.ticks(), 500);
}

#[test]
fn sources_match_packages() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for name in [
        "beispiel-hallo",
        "beispiel-flaeche",
        "beispiel-zahnrad",
        "beispiel-block",
        "test-faelle",
    ] {
        let jetzt = source_hash::source_hash(&root.join(".."), &root.join(name)).unwrap();
        let gespeichert = std::fs::read_to_string(data(&format!("{name}.quelle-sha256"))).unwrap();
        assert_eq!(
            jetzt,
            gespeichert.trim(),
            "Die Quellen von plugins/{name} (oder des SDK) passen nicht mehr zum Paket in tests/data. \
             Bitte tools/build-plugins.ps1 (oder .sh) ausführen und die Pakete mit einchecken."
        );
    }
}

/// Die Paketbytes sind an einen eingecheckten Hash gebunden: Ein ausgetauschtes oder neu gebautes
/// Paket ohne neuen `<name>.paket-sha256` fällt auf.
#[test]
fn packages_match_byte_hash() {
    for name in [
        "beispiel-hallo",
        "beispiel-flaeche",
        "beispiel-zahnrad",
        "beispiel-block",
        "test-faelle",
    ] {
        let bytes = std::fs::read(data(&format!("{name}.pcplugin"))).unwrap();
        let gespeichert = std::fs::read_to_string(data(&format!("{name}.paket-sha256"))).unwrap();
        assert_eq!(
            source_hash::bytes_hash(&bytes),
            gespeichert.trim(),
            "{name}.pcplugin passt nicht zu {name}.paket-sha256. Bitte tools/build-plugins.ps1 \
             (oder .sh) ausführen und Pakete und Hashes mit einchecken."
        );
    }
}

/// Ein Repo in Temp mit dem Plug-in-Ordner `plugins/p` und allen Zusatzquellen als Dateien.
fn hash_repo(name: &str) -> PathBuf {
    let repo =
        std::env::temp_dir().join(format!("planora-quellhash-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(repo.join("plugins/p")).unwrap();
    std::fs::write(repo.join("plugins/p/lib.rs"), "fn main() {}\r\n").unwrap();
    for rel in source_hash::ZUSATZ_QUELLEN {
        let f = repo.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, rel).unwrap();
    }
    repo
}

#[test]
fn source_hash_covers_sources_outside_the_plugin() {
    let repo = hash_repo("umfang");
    let plugin = repo.join("plugins/p");
    let grund = source_hash::source_hash(&repo, &plugin).unwrap();
    // Zeilenenden zählen nicht.
    std::fs::write(plugin.join("lib.rs"), "fn main() {}\n").unwrap();
    assert_eq!(source_hash::source_hash(&repo, &plugin).unwrap(), grund);
    for quelle in source_hash::ZUSATZ_QUELLEN {
        std::fs::write(repo.join(quelle), "geändert").unwrap();
        assert_ne!(
            source_hash::source_hash(&repo, &plugin).unwrap(),
            grund,
            "{quelle} muss im Hash stehen"
        );
        std::fs::write(repo.join(quelle), quelle).unwrap();
        assert_eq!(source_hash::source_hash(&repo, &plugin).unwrap(), grund);
    }
    let _ = std::fs::remove_dir_all(&repo);
}

/// Legt eine Verknüpfung `link` auf `ziel` an: unter Unix eine symbolische, unter Windows erst
/// eine symbolische (braucht den Entwicklermodus oder Adminrechte), sonst eine Junction auf den
/// Ordner (geht ohne besondere Rechte). `false`, wenn nichts davon gelingt.
fn verknuepfen(ziel: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(ziel, link).is_ok()
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(ziel, link).is_ok()
            || std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(link)
                .arg(ziel)
                .output()
                .is_ok_and(|o| o.status.success())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (ziel, link);
        false
    }
}

#[test]
fn source_hash_rejects_links() {
    let repo = hash_repo("verknuepfung");
    let ziel = repo.join("draussen");
    std::fs::create_dir_all(&ziel).unwrap();
    std::fs::write(ziel.join("geheim.txt"), "x").unwrap();
    let link = repo.join("plugins").join("p").join("link");
    if verknuepfen(&ziel, &link) {
        let e = source_hash::source_hash(&repo, &repo.join("plugins/p")).unwrap_err();
        assert!(e.to_string().contains("Verknüpfung"), "{e}");
    } else {
        // Sichtbar übersprungen: ohne Recht zum Anlegen gibt es nichts zu prüfen.
        eprintln!(
            "source_hash_rejects_links ÜBERSPRUNGEN: Verknüpfung ließ sich nicht anlegen ({})",
            link.display()
        );
    }
    let _ = std::fs::remove_dir_all(&repo);
}

#[test]
fn api_version_mismatch() {
    // Nur "1.x" mit x ≤ Minor des Programms lädt; 0.x (auch 0.6) und künftige Fassungen nicht.
    for wanted in ["0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "1.2", "2.0"] {
        let (mut m, p) = laden("beispiel-hallo");
        m.api = wanted.into();
        let Err(PluginError::Load(t)) = Engine::new().unwrap().instantiate(
            &m,
            &p.wasm,
            &p.languages,
            Box::new(FakeHost::default()),
        ) else {
            panic!("Load erwartet");
        };
        // Die Meldung nennt den Bereich, den das Programm lädt („1.0“ bis „1.1“).
        assert!(
            t.contains(wanted) && t.contains("1.0") && t.contains("1.1"),
            "{t}"
        );
    }
}

/// Eine winzige Komponente, die `planora:plugin/log@<version>` importiert.
fn komponente_mit_vertrag(version: &str) -> Vec<u8> {
    use wasm_encoder::{
        Component, ComponentImportSection, ComponentTypeRef, ComponentTypeSection, InstanceType,
    };
    let mut instanz = InstanceType::new();
    instanz
        .ty()
        .function()
        .params([] as [(&str, wasm_encoder::ComponentValType); 0])
        .result(None);
    instanz.export("ping", ComponentTypeRef::Func(0));
    let mut typen = ComponentTypeSection::new();
    typen.instance(&instanz);
    let mut importe = ComponentImportSection::new();
    importe.import(
        format!("planora:plugin/log@{version}"),
        ComponentTypeRef::Instance(0),
    );
    let mut bau = Component::new();
    bau.section(&typen).section(&importe);
    bau.finish()
}

#[test]
fn vertrag_neuer_als_api_wird_klar_abgelehnt() {
    // Gegen 1.1 gebaut, aber `api = "1.0"`: eine feste Meldung statt eines rohen Linker-Fehlers.
    let (mut m, p) = laden("beispiel-hallo");
    m.api = "1.0".into();
    let wasm = komponente_mit_vertrag("1.1.0");
    let Err(PluginError::Load(t)) =
        Engine::new()
            .unwrap()
            .instantiate(&m, &wasm, &p.languages, Box::new(FakeHost::default()))
    else {
        panic!("Load erwartet");
    };
    assert!(t.contains("1.1") && t.contains("api"), "{t}");
    assert!(
        !t.contains("could not be loaded") && !t.contains("ließ sich nicht"),
        "{t}"
    );
}

#[test]
fn api_ist_1_1() {
    assert_eq!(planora_plugin_api::API_VERSION, "1.1");
    assert_eq!(planora_plugin_host::runtime::VERTRAG, "1.1.0");
}

#[test]
fn examples_are_1_1() {
    // Pakete und Quellen der Beispiele sind gegen den Vertrag 1.1 gebaut und sprechen darum 1.1
    // (mit `api = "1.0"` meldeten sie `plugin-contract-newer`). Ein 1.0-Plug-in prüft
    // `vertrag_nebenversion::plugin_1_0_laeuft_mit_programm_1_1`.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for name in [
        "beispiel-hallo",
        "beispiel-flaeche",
        "beispiel-zahnrad",
        "beispiel-block",
        "test-faelle",
    ] {
        let (m, _) = laden(name);
        assert_eq!(m.api, "1.1", "{name}");
        let toml = std::fs::read_to_string(root.join(name).join("plugin.toml")).unwrap();
        assert!(toml.contains("api = \"1.1\""), "{name}: {toml}");
    }
}

#[test]
fn hallo_runs_on_1_0() {
    // beispiel-hallo: init, Befehl über `run-command-in`, Dialog, ok, Meldung wie bisher.
    let engine = Engine::new().unwrap();
    let (m, p) = laden("beispiel-hallo");
    let (mut inst, host) = instanz(&engine, &m, &p);
    let reg = inst.init(info("de")).unwrap();
    assert!(reg.workspaces.is_empty());
    assert!(reg.commands.iter().all(|c| c.workspace.is_none()));
    let ctx = CommandContext {
        workspace: None,
        target: None,
    };
    inst.run_command_in("hallo", &ctx).unwrap();
    let d = host.0.lock().unwrap().dialoge[0].clone();
    assert_eq!(d.fields.len(), 2);
    inst.handle_dialog(
        &d.id,
        DialogEvent::Ok(vec![
            ("name".into(), FieldValue::Text("Dennis".into())),
            ("laut".into(), FieldValue::Toggle(false)),
        ]),
    )
    .unwrap();
    assert_eq!(
        host.0.lock().unwrap().meldungen,
        vec![(Level::Info, "Hallo, Dennis!".to_string())]
    );
    // Ohne Zeichenfläche und Arbeitsbereiche: nichts zu tun, kein Fehler.
    assert_eq!(inst.on_canvas("x", &CanvasEvent::Escape), Ok(()));
    assert_eq!(inst.workspace_tree("x"), Ok(vec![]));
}

#[test]
fn faelle_runs_commands_in() {
    let (mut i, _) = starten("test-faelle", &Engine::new().unwrap());
    // Ein Befehl läuft über `run-command-in`: der Fehler des Plug-ins kommt an.
    let ctx = CommandContext {
        workspace: None,
        target: None,
    };
    assert_eq!(
        i.run_command_in("fehler", &ctx),
        Err(PluginError::Plugin("absichtlich".into()))
    );
}

#[test]
fn context_reaches_plugin() {
    let (mut i, host) = starten("test-faelle", &Engine::new().unwrap());
    let ctx = CommandContext {
        workspace: Some("pruef".into()),
        target: Some(42),
    };
    i.run_command_in("kontext", &ctx).unwrap();
    let m = host.0.lock().unwrap();
    assert!(
        m.meldungen
            .iter()
            .any(|(_, t)| t == "kontext Some(\"pruef\") Some(42)"),
        "{:?}",
        m.meldungen
    );
}

#[test]
fn host_sleep_cannot_outlast_deadline() {
    // `std::thread::sleep` wird zu monotonic-clock.subscribe-duration + poll im Host; die Epochen-
    // Unterbrechung greift dort nicht, deshalb lehnt die Laufzeit zu lange Wartezeiten selbst ab.
    let engine = Engine::new().unwrap();
    let (mut inst, _h) = starten("test-faelle", &engine);
    let t = Instant::now();
    assert_eq!(inst.run_command("schlafen"), Err(PluginError::Timeout));
    assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
    assert!(matches!(
        inst.run_command("fehler"),
        Err(PluginError::Load(_))
    ));
}

/// Der Host meldet dem Dienst vor dem Aufruf die harte Frist (2 s in der Oberfläche; E2-018). Der
/// Test-Host wertet sie selbst aus; bewiesen ist die Weitergabe, nicht, dass die Dienste des
/// Programms (Task 13) sie nutzen. Ohne die gemeldete Frist liefe der Dienst hier 5 s.
#[test]
fn service_deadline_is_passed_to_host() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    host.0.lock().unwrap().langsam = true;
    let t = Instant::now();
    let r = inst.tooltip("pruef", 6);
    let dauer = t.elapsed();
    let frist = host.0.lock().unwrap().frist.expect("Frist gemeldet");
    // Die Frist liegt am Ende der Oberflächen-Wanduhr (2 s ab Beginn des Aufrufs), nicht darüber.
    let bis = frist.duration_since(t);
    assert!(
        bis >= Duration::from_millis(1900) && bis <= Duration::from_millis(2500),
        "{bis:?}"
    );
    assert!(dauer < Duration::from_millis(3500), "{dauer:?}");
    // Nach der Frist ist der Aufruf zu Ende: ein Ergebnis aus Zeit oder die Zeitüberschreitung,
    // nie ein Ausfall anderer Art.
    assert!(matches!(r, Ok(_) | Err(PluginError::Timeout)), "{r:?}");
}

/// Nach `shutdown` ist die Instanz tot: Ein weiterer Aufruf rechnet nicht mehr im beendeten
/// Plug-in, sondern meldet das (Restpunkte Task 1a).
#[test]
fn instance_unusable_after_shutdown() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    inst.shutdown();
    host.0.lock().unwrap().meldungen.clear();
    assert!(matches!(
        inst.run_command("fehler"),
        Err(PluginError::Load(_))
    ));
    assert!(matches!(
        inst.run_command_in(
            "kontext",
            &CommandContext {
                workspace: None,
                target: None,
            }
        ),
        Err(PluginError::Load(_))
    ));
    assert!(host.0.lock().unwrap().meldungen.is_empty());
}

/// Fälle des Befehls `vertrag` im Prüf-Plug-in (Restpunkte Task 1a; Namen wie in
/// `plugins/test-faelle/src/lib.rs`).
const VERTRAG_ARGUMENTE: u64 = 19;
const VERTRAG_WARTEN_KURZ: u64 = 20;
const VERTRAG_WARTEN_MEHRFACH: u64 = 21;
const VERTRAG_WARTEN_INSTANT: u64 = 22;
const VERTRAG_TABELLE_FUELLEN: u64 = 23;
const VERTRAG_ERGEBNISSE: u64 = 24;

/// Ruft `vertrag` mit dem Fall `fall` als Ziel.
fn vertrag(inst: &mut Instance, fall: u64) -> Result<(), PluginError> {
    let ctx = CommandContext {
        workspace: None,
        target: Some(fall),
    };
    inst.run_command_in("vertrag", &ctx)
}

fn meldungen(h: &FakeHost) -> Vec<String> {
    h.0.lock()
        .unwrap()
        .meldungen
        .iter()
        .map(|(_, t)| t.clone())
        .collect()
}

#[test]
fn args_are_reported() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    host.0.lock().unwrap().meldungen.clear();
    vertrag(&mut inst, VERTRAG_ARGUMENTE).unwrap();
    // Das Plug-in bekommt keine Aufrufargumente (höchstens einen Programmnamen).
    let m = meldungen(&host);
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(
        m[0] == "argumente 0 []" || m[0].starts_with("argumente 1 ["),
        "{m:?}"
    );
}

#[test]
fn short_waits_within_deadline_succeed() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    host.0.lock().unwrap().meldungen.clear();
    // Eine Wartezeit und mehrere kurze hintereinander: jede passt in die Frist des Befehls.
    vertrag(&mut inst, VERTRAG_WARTEN_KURZ).unwrap();
    vertrag(&mut inst, VERTRAG_WARTEN_MEHRFACH).unwrap();
    assert_eq!(
        meldungen(&host),
        ["gewartet true", "mehrfach gewartet true"]
    );
}

#[test]
fn subscribe_instant_wakes() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    host.0.lock().unwrap().meldungen.clear();
    let t = Instant::now();
    // `monotonic-clock.subscribe-instant` (eigene Fassung im Linker): wacht zum Zeitpunkt auf.
    vertrag(&mut inst, VERTRAG_WARTEN_INSTANT).unwrap();
    assert!(
        t.elapsed() >= Duration::from_millis(40),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(meldungen(&host), ["instant gewartet true"]);
}

#[test]
fn full_resource_table_traps() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    host.0.lock().unwrap().meldungen.clear();
    let t = Instant::now();
    // 5000 Wartegriffe passen nicht in die Tabelle (4096): ein Trap, kein Hängen.
    assert!(matches!(
        vertrag(&mut inst, VERTRAG_TABELLE_FUELLEN),
        Err(PluginError::Trap(_))
    ));
    assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
    assert!(meldungen(&host).is_empty());
    assert!(matches!(
        inst.run_command("fehler"),
        Err(PluginError::Load(_))
    ));
}

#[test]
fn on_result_is_counted_by_the_plugin() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    host.0.lock().unwrap().meldungen.clear();
    vertrag(&mut inst, VERTRAG_ERGEBNISSE).unwrap();
    inst.on_result(1, RequestResult::Granted).unwrap();
    inst.on_result(2, RequestResult::Denied).unwrap();
    vertrag(&mut inst, VERTRAG_ERGEBNISSE).unwrap();
    assert_eq!(meldungen(&host), ["ergebnisse 0", "ergebnisse 2"]);
}

#[test]
fn status_reaches_host_translated() {
    let (mut i, host) = starten("test-faelle", &Engine::new().unwrap());
    i.run_command("status-knopf").unwrap();
    let p = host.0.lock().unwrap();
    assert_eq!(
        p.status,
        [StatusText {
            level: StatusLevel::Success,
            text: "Fertig: 3".into(),
            expires_s: 2,
            button: Some(("Rückgängig".into(), "status-ziel".into())),
        }]
    );
}

#[test]
fn progress_fraction_and_key_limits() {
    let (mut i, host) = starten("test-faelle", &Engine::new().unwrap());
    i.run_command("fortschritt-grenzen").unwrap();
    let p = host.0.lock().unwrap();
    // NaN ist unbestimmt, 7 wird 1; der zu lange Schlüssel kommt nicht an.
    assert_eq!(
        p.balken,
        [
            ("nan".to_string(), "Rechnet".to_string(), None),
            ("hoch".to_string(), "Rechnet".to_string(), Some(1.0)),
        ]
    );
    assert!(p.status.is_empty(), "{:?}", p.status);
    assert_eq!(p.warnungen.len(), 2, "{:?}", p.warnungen);
}

#[test]
fn status_args_over_budget_are_refused() {
    let (mut i, host) = starten("test-faelle", &Engine::new().unwrap());
    i.run_command("status-riesig").unwrap();
    let p = host.0.lock().unwrap();
    // Das Argument (2 MiB) liegt über der Grenze von `i18n.text`: keine Meldung, eine Warnung
    // mit der Grenze der Daten (nicht der Länge eines Schlüssels).
    assert!(p.status.is_empty(), "{:?}", p.status);
    assert_eq!(p.warnungen.len(), 1, "{:?}", p.warnungen);
    assert!(p.warnungen[0].contains("MiB"), "{:?}", p.warnungen);
}

#[test]
fn wall_clock_is_real_and_whole_seconds() {
    let engine = Engine::new().unwrap();
    let (mut inst, host) = starten("test-faelle", &engine);
    inst.run_command("uhr").unwrap();
    let text = host.0.lock().unwrap().meldungen.last().unwrap().1.clone();
    let mut teile = text.split(' ');
    assert_eq!(teile.next(), Some("uhr"));
    let sekunden: u64 = teile.next().unwrap().parse().unwrap();
    let nanos: u32 = teile.next().unwrap().parse().unwrap();
    let jetzt = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(sekunden.abs_diff(jetzt) <= 5, "{sekunden} vs {jetzt}");
    assert_eq!(nanos, 0, "nur ganze Sekunden");
}

#[test]
fn account_counts_initial_memory_and_releases_on_drop() {
    let engine = Engine::new().unwrap();
    let (inst, _host) = starten("test-faelle", &engine);
    let konto = inst.konto();
    assert!(konto.belegt() > 0, "der Anfangsspeicher ist gebucht");
    drop(inst);
    assert_eq!(konto.belegt(), 0, "beim Ende der Instanz zurückgegeben");
}

#[test]
fn account_counts_growth_and_limit_is_shared_sum() {
    let engine = Engine::new().unwrap();
    let (m, p) = laden("test-faelle");
    let mut m = m;
    m.memory_mb = 64;
    let (mut inst, host) = instanz(&engine, &m, &p);
    inst.init(info("de")).unwrap();
    let vorher = inst.konto().belegt();
    inst.run_command("speicher-16").unwrap();
    assert_eq!(
        host.0.lock().unwrap().meldungen.last().unwrap().1,
        "speicher-ok 16"
    );
    assert!(inst.konto().belegt() >= vorher + (16 << 20));
    // Mehr als das Konto fasst: Grenze erreicht.
    assert_eq!(
        inst.run_command("speicher-80").unwrap_err(),
        PluginError::OutOfMemory
    );
}

/// Eine Job-Instanz bucht schon ihren Anfangsspeicher auf das Konto des Plug-ins: passt er nicht,
/// ist das `OutOfMemory` (der Host macht daraus `crashed` „Speicher voll“), und nichts bleibt
/// gebucht. Mit Platz läuft `run-job` und gibt beim Ende alles zurück.
#[test]
fn job_initial_memory_comes_from_account() {
    let engine = Engine::new().unwrap();
    let (m, p) = laden("test-faelle");
    let component = engine.compile(&m, &p.wasm).unwrap();
    let voll = Speicherkonto::new(1);
    let r = engine.instantiate_job(
        &m,
        &component,
        &p.languages,
        "de",
        std::sync::Arc::clone(&voll),
        Box::new(FakeHost::default()),
        JobSignal::new(),
    );
    assert_eq!(r.err(), Some(PluginError::OutOfMemory));
    assert_eq!(voll.belegt(), 0);

    let konto = Speicherkonto::new(512);
    let mut job = engine
        .instantiate_job(
            &m,
            &component,
            &p.languages,
            "de",
            std::sync::Arc::clone(&konto),
            Box::new(FakeHost::default()),
            JobSignal::new(),
        )
        .unwrap();
    assert!(konto.belegt() > 1 << 20);
    assert_eq!(job.run_job("echo", b"abc"), Ok(Ok(b"abc".to_vec())));
    drop(job);
    assert_eq!(konto.belegt(), 0);
}

#[test]
fn on_edit_body_export_is_callable_on_1_0() {
    // Der neue Export `on-edit-body` (seit 0.6): die Beispiele melden `Ok(())`.
    let engine = Engine::new().unwrap();
    for name in ["beispiel-hallo", "beispiel-flaeche", "test-faelle"] {
        let (m, p) = laden(name);
        let (mut inst, _host) = instanz(&engine, &m, &p);
        inst.init(info("de")).unwrap();
        assert_eq!(inst.on_edit_body(7, b"params"), Ok(()), "{name}");
    }
}

/// Die gespeicherten Werte von `beispiel-zahnrad` (Fassung 1): Zähne, Modul, Dicke, Bohrung,
/// ohne Profil.
fn zahnrad_params(zaehne: u32, modul: f64, dicke: f64, bohrung: f64) -> Vec<u8> {
    let mut b = vec![1u8];
    b.extend(zaehne.to_le_bytes());
    for x in [modul, dicke, bohrung] {
        b.extend(x.to_le_bytes());
    }
    b.push(0);
    b
}

#[test]
fn zahnrad_on_edit_body_liest_seine_params() {
    // `beispiel-zahnrad` öffnet mit lesbaren Werten den Dialog (Ok), fremde Bytes lehnt es ab.
    let engine = Engine::new().unwrap();
    let (m, p) = laden("beispiel-zahnrad");
    let (mut inst, _host) = instanz(&engine, &m, &p);
    let reg = inst.init(info("de")).unwrap();
    let befehle: Vec<(&str, &[String])> = reg
        .commands
        .iter()
        .map(|c| (c.id.as_str(), c.places.as_slice()))
        .collect();
    assert_eq!(
        befehle,
        vec![
            ("zahnrad", &["menu.create".to_string()][..]),
            ("satz", &["menu.create".to_string()][..]),
            ("gegenrad", &["tree.body".to_string()][..]),
            ("abstand", &["menu.inspect".to_string()][..]),
        ]
    );
    assert_eq!(
        inst.on_edit_body(7, &zahnrad_params(20, 2.0, 10.0, 8.0)),
        Ok(())
    );
    assert!(matches!(
        inst.on_edit_body(7, b"params"),
        Err(PluginError::Plugin(_))
    ));
}
