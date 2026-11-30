//! Entwicklermodus im Host (Plug-ins Etappe 7, Task 11): der Fundort `Origin::Dev` gewinnt gegen
//! ein installiertes Plug-in derselben Kennung, hat eigene Daten, Einstellungen und
//! Rechte-Entscheidungen (`dev/<id>`), „Neu laden“ liest das Manifest neu, und der Ordner wird
//! auch aus dem Ordner einer Kiste im Arbeitsbereich gefunden.

use planora_plugin_host::dev::resolve_dev_dir;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Origin, Places};
use planora_plugin_host::{EntryState, PluginEntry, PluginHost, PluginState};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const HALLO: &str = "planora.beispiel-hallo";

fn wurzel(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("planora-plugin-dev-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn paket(name: &str) -> Package {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(format!("{name}.pcplugin"));
    Package::read(&std::fs::read(file).unwrap()).unwrap()
}

/// Fundorte unter `root`; die genannten Pakete sind vom Nutzer installiert.
fn orte(root: &Path, installiert: &[&str]) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    for name in installiert {
        places::install(&p, &paket(name), None).unwrap();
    }
    p
}

/// Entpackt das Paket als Entwicklungsordner nach `root/bau/planora/<id>` (wie
/// `cargo planora build` es unter `target/planora/<id>` anlegt).
fn dev_ordner(root: &Path, name: &str) -> PathBuf {
    let pkg = paket(name);
    let dir = root.join("bau").join("planora").join(&pkg.manifest.id);
    pkg.unpack_to(&dir).unwrap();
    dir
}

fn version_setzen(dir: &Path, version: &str) {
    let file = dir.join("plugin.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let neu: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("version = ") {
                format!("version = \"{version}\"")
            } else {
                l.to_string()
            }
        })
        .collect();
    std::fs::write(file, neu.join("\n")).unwrap();
}

fn eintrag<'a>(h: &'a PluginHost, id: &str) -> &'a PluginEntry {
    h.entries().iter().find(|e| e.id == id).unwrap()
}

fn state(h: &PluginHost, id: &str) -> EntryState {
    eintrag(h, id).state.clone()
}

/// `poll`, bis `id` nicht mehr lädt (höchstens 60 s).
fn warten(h: &mut PluginHost, id: &str) {
    let start = Instant::now();
    loop {
        h.poll();
        if state(h, id) != EntryState::Loading {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn aktiver_ursprung(h: &PluginHost, id: &str) -> Origin {
    let e = eintrag(h, id);
    e.found[e.active.expect("kein aktiver Fundort")].origin
}

/// Ein Host mit installiertem Hallo, gestartet und fertig geladen.
fn mit_installiertem(name: &str) -> (PluginHost, PathBuf) {
    let root = wurzel(name);
    let p = orte(&root, &["beispiel-hallo"]);
    let mut h = PluginHost::new(p);
    h.start_all(&BTreeMap::new());
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    (h, root)
}

fn gespeichert(recht: &str, wert: &str, herkunft: &str) -> PluginState {
    PluginState {
        enabled: true,
        rights: BTreeMap::from([(recht.to_string(), wert.to_string())]),
        author: Some("Dennis Guse".to_string()),
        net_hosts: Vec::new(),
        source: Some(herkunft.to_string()),
        settings: BTreeMap::new(),
    }
}

#[test]
fn dev_gewinnt_bei_gleicher_id() {
    let (mut h, root) = mit_installiertem("gewinnt");
    let dir = dev_ordner(&root, "beispiel-hallo");
    version_setzen(&dir, "0.0.1");
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::User);
    let id = h.add_dev(dir.clone()).unwrap();
    assert_eq!(id, HALLO);
    // Trotz der niedrigeren Version läuft der Entwicklungsordner.
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::Dev);
    assert_eq!(eintrag(&h, HALLO).found.len(), 2);
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert!(eintrag(&h, HALLO).is_dev());
    assert_eq!(h.dev_dirs(), vec![dir]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn dev_hat_eigene_wurzel() {
    let (mut h, root) = mit_installiertem("wurzel");
    // Der installierte Stand: Daten unter `<id>`.
    let installiert = h.data_folder(HALLO).unwrap();
    assert!(installiert.root().ends_with(HALLO));
    assert!(!installiert.root().ends_with(format!("dev/{HALLO}")));
    assert_eq!(eintrag(&h, HALLO).state_key(), HALLO);
    drop(installiert);
    let dir = dev_ordner(&root, "beispiel-hallo");
    h.add_dev(dir).unwrap();
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert_eq!(eintrag(&h, HALLO).state_key(), format!("dev/{HALLO}"));
    assert_eq!(h.state_key(HALLO), format!("dev/{HALLO}"));
    let data = h.data_folder(HALLO).unwrap();
    assert!(
        data.root().ends_with(format!("dev/{HALLO}")),
        "{}",
        data.root().display()
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn dev_rechte_getrennt() {
    let root = wurzel("rechte");
    let mut h = PluginHost::new(orte(&root, &["beispiel-hallo"]));
    // Gespeichert: das Recht `model-read` und eine Einstellung des installierten Stands.
    let mut alt = gespeichert("model-read", "allowed", "file");
    alt.settings.insert("farbe".to_string(), "rot".to_string());
    h.start_all(&BTreeMap::from([(HALLO.to_string(), alt)]));
    warten(&mut h, HALLO);
    assert!(eintrag(&h, HALLO).rights.saved().next().is_some());
    assert_eq!(
        h.settings(HALLO).get("farbe").map(String::as_str),
        Some("rot")
    );

    let dir = dev_ordner(&root, "beispiel-hallo");
    h.add_dev(dir.clone()).unwrap();
    warten(&mut h, HALLO);
    // Das Entwicklungs-Plug-in fragt wieder, und seine Einstellungen sind leer.
    assert!(eintrag(&h, HALLO).rights.saved().next().is_none());
    assert!(h.settings(HALLO).is_empty());
    let states = h.plugin_states();
    // Das Recht steht weiter unter `<id>`, nicht unter `dev/<id>`.
    let installiert = states.get(HALLO).expect("Stand des installierten fehlt");
    assert_eq!(
        installiert.rights.get("model-read").map(String::as_str),
        Some("allowed")
    );
    assert_eq!(installiert.source.as_deref(), Some("file"));
    assert!(!states.contains_key(&format!("dev/{HALLO}")));

    // Ein neuer Host mit gespeicherten Ständen beider: jedes bekommt seinen.
    let mut stand = states.clone();
    stand.insert(
        format!("dev/{HALLO}"),
        gespeichert("model-read", "denied", "dev"),
    );
    let mut h2 = PluginHost::new(orte(&root, &["beispiel-hallo"]));
    h2.start_all(&stand);
    h2.add_dev(dir).unwrap();
    warten(&mut h2, HALLO);
    assert!(eintrag(&h2, HALLO).is_dev());
    let r: Vec<(String, String)> = eintrag(&h2, HALLO)
        .rights
        .saved()
        .map(|(r, g)| (r.id().to_string(), format!("{g:?}")))
        .collect();
    assert_eq!(r, vec![("model-read".to_string(), "Denied".to_string())]);

    // Zurück zum installierten: dessen Entscheidung ist wieder da, die des Dev-Stands bleibt.
    h2.remove_dev(HALLO);
    assert!(!eintrag(&h2, HALLO).is_dev());
    let r = eintrag(&h2, HALLO)
        .rights
        .saved()
        .next()
        .map(|(_, g)| format!("{g:?}"));
    assert_eq!(r.as_deref(), Some("Allowed"));
    assert!(h2.plugin_states().contains_key(&format!("dev/{HALLO}")));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn neu_laden_liest_neues_manifest() {
    let (mut h, root) = mit_installiertem("neuladen");
    let dir = dev_ordner(&root, "beispiel-hallo");
    version_setzen(&dir, "0.0.1");
    h.add_dev(dir.clone()).unwrap();
    warten(&mut h, HALLO);
    let version = |h: &PluginHost| {
        let e = eintrag(h, HALLO);
        e.found[e.active.unwrap()].manifest.version.to_string()
    };
    assert_eq!(version(&h), "0.0.1");
    let generation = h.generation(HALLO);
    version_setzen(&dir, "0.0.2");
    h.reload(HALLO);
    assert_eq!(version(&h), "0.0.2");
    assert!(matches!(
        state(&h, HALLO),
        EntryState::Loading | EntryState::Running
    ));
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert_ne!(h.generation(HALLO), generation);
    // Auch bei gleicher Version startet „Neu laden“ eine neue Instanz.
    let generation = h.generation(HALLO);
    h.reload(HALLO);
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert_ne!(h.generation(HALLO), generation);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn kaputte_dev_wasm_zeigt_fehler() {
    let (mut h, root) = mit_installiertem("kaputt");
    let dir = dev_ordner(&root, "beispiel-hallo");
    h.add_dev(dir.clone()).unwrap();
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    std::fs::write(dir.join("plugin.wasm"), b"kaputt").unwrap();
    h.reload(HALLO);
    warten(&mut h, HALLO);
    assert!(
        matches!(state(&h, HALLO), EntryState::Failed(_)),
        "{:?}",
        state(&h, HALLO)
    );
    // Der Entwicklungsordner bleibt der aktive Fundort; es läuft nichts anderes.
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::Dev);
    // Repariert: „Neu laden“ startet wieder (der Ausfall zählt nicht mehr).
    paket("beispiel-hallo").unpack_to(&dir).unwrap();
    h.reload(HALLO);
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn dev_ordner_weg_installiertes_laeuft() {
    let (mut h, root) = mit_installiertem("weg");
    let dir = dev_ordner(&root, "beispiel-hallo");
    h.add_dev(dir.clone()).unwrap();
    warten(&mut h, HALLO);
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::Dev);
    std::fs::remove_dir_all(&dir).unwrap();
    h.reload(HALLO);
    warten(&mut h, HALLO);
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::User);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    let e = eintrag(&h, HALLO);
    let dev = e.found.iter().find(|f| f.origin == Origin::Dev).unwrap();
    assert!(dev.problem.is_some(), "der Grund fehlt");
    assert!(!e.is_dev());
    assert_eq!(e.state_key(), HALLO);
    // Der Pfad bleibt gemerkt: kommt der Bau zurück, gewinnt er wieder.
    assert_eq!(h.dev_dirs(), vec![dir.clone()]);
    paket("beispiel-hallo").unpack_to(&dir).unwrap();
    h.reload(HALLO);
    warten(&mut h, HALLO);
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::Dev);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    let _ = std::fs::remove_dir_all(root);
}

/// Die `plugin.toml` des Hallo-Pakets mit der Kennung `id`.
fn toml_mit_kennung(root: &Path, id: &str) -> String {
    let vorlage = root.join("vorlage");
    if !vorlage.exists() {
        paket("beispiel-hallo").unpack_to(&vorlage).unwrap();
    }
    std::fs::read_to_string(vorlage.join("plugin.toml"))
        .unwrap()
        .replace(HALLO, id)
}

#[test]
fn ordner_aus_crate_im_arbeitsbereich() {
    let root = wurzel("crate");
    let ws = root.join("ws");
    let krate = ws.join("a");
    let bau = ws.join("target").join("planora").join("x.y");
    let anderer = ws.join("target").join("planora").join("x.z");
    for d in [&krate, &bau, &anderer] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = [\"a\"]\n").unwrap();
    std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"a\"\n").unwrap();
    std::fs::write(krate.join("plugin.toml"), toml_mit_kennung(&root, "x.y")).unwrap();
    std::fs::write(bau.join("plugin.toml"), toml_mit_kennung(&root, "x.y")).unwrap();
    std::fs::write(bau.join("plugin.wasm"), b"0").unwrap();
    // Ein neuerer Bau einer anderen Kennung darf aus der Kiste nicht gewählt werden.
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(anderer.join("plugin.toml"), toml_mit_kennung(&root, "x.z")).unwrap();
    std::fs::write(anderer.join("plugin.wasm"), b"0").unwrap();
    assert_eq!(resolve_dev_dir(&krate).unwrap(), bau);
    // Der Arbeitsbereich selbst: der neueste Bau darunter.
    assert_eq!(resolve_dev_dir(&ws).unwrap(), anderer);
    // Ein fertiger Ordner gilt, wie er ist.
    assert_eq!(resolve_dev_dir(&bau).unwrap(), bau);
    let _ = std::fs::remove_dir_all(root);
}

/// Final-Review M1: Aus dem Ordner einer Kiste wird höchstens bis zur Wurzel ihres
/// Arbeitsbereichs gesucht. Ein `target/planora/<id>` darüber (etwa ein fremdes
/// `C:\target\planora\<id>`) wird nie gefunden: weder über einem Arbeitsbereich mit
/// `[workspace]`, noch über einer Kiste mit `Cargo.lock`, noch ganz ohne Arbeitsbereich.
#[test]
fn suche_endet_am_arbeitsbereich() {
    let root = wurzel("grenze");
    let pflanzen = |oben: &Path, id: &str| {
        let fremd = oben.join("target").join("planora").join(id);
        std::fs::create_dir_all(&fremd).unwrap();
        std::fs::write(fremd.join("plugin.toml"), toml_mit_kennung(&root, id)).unwrap();
        std::fs::write(fremd.join("plugin.wasm"), b"0").unwrap();
        fremd
    };
    let kiste = |dir: &Path, id: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"k\"\n").unwrap();
        std::fs::write(dir.join("plugin.toml"), toml_mit_kennung(&root, id)).unwrap();
    };

    // Arbeitsbereich mit `[workspace]`, ungebaut; darüber ein gepflanzter Bau.
    let oben = root.join("a");
    pflanzen(&oben, "x.y");
    let ws = oben.join("ws");
    kiste(&ws.join("k"), "x.y");
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = [\"k\"]\n").unwrap();
    let err = resolve_dev_dir(&ws.join("k")).unwrap_err();
    assert!(err.contains("x.y"), "nicht gebaut: {err}");
    // Gebaut im Arbeitsbereich: genau dieser Bau.
    let eigen = ws.join("target").join("planora").join("x.y");
    std::fs::create_dir_all(&eigen).unwrap();
    std::fs::write(eigen.join("plugin.toml"), toml_mit_kennung(&root, "x.y")).unwrap();
    std::fs::write(eigen.join("plugin.wasm"), b"0").unwrap();
    assert_eq!(resolve_dev_dir(&ws.join("k")).unwrap(), eigen);

    // Eigenständige Kiste mit `Cargo.lock`; darüber ein gepflanzter Bau.
    let oben = root.join("b");
    pflanzen(&oben, "x.z");
    let k = oben.join("k");
    kiste(&k, "x.z");
    std::fs::write(k.join("Cargo.lock"), "version = 4\n").unwrap();
    assert!(resolve_dev_dir(&k).is_err(), "nicht über Cargo.lock hinaus");

    // Kiste ganz ohne Arbeitsbereich (noch nie gebaut): nur in ihr selbst.
    let oben = root.join("c");
    pflanzen(&oben, "x.w");
    let k = oben.join("tief").join("k");
    kiste(&k, "x.w");
    assert!(
        resolve_dev_dir(&k).is_err(),
        "ohne Arbeitsbereich nur die Kiste"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn ordner_ohne_plugin() {
    let root = wurzel("leer");
    let err = resolve_dev_dir(&root).unwrap_err();
    assert!(!err.is_empty());
    let mut h = PluginHost::new(orte(&root, &[]));
    assert!(h.add_dev(root.clone()).is_err());
    assert!(h.dev_dirs().is_empty());
    // Eine Kiste ohne Bau: der Hinweis nennt die Kennung.
    let krate = root.join("k");
    std::fs::create_dir_all(&krate).unwrap();
    std::fs::write(krate.join("Cargo.toml"), "[package]\nname = \"k\"\n").unwrap();
    std::fs::write(krate.join("plugin.toml"), toml_mit_kennung(&root, "k.k")).unwrap();
    let err = resolve_dev_dir(&krate).unwrap_err();
    assert!(err.contains("k.k"), "{err}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn entfernen_loescht_nichts() {
    let (mut h, root) = mit_installiertem("entfernen");
    let dir = dev_ordner(&root, "beispiel-hallo");
    h.add_dev(dir.clone()).unwrap();
    warten(&mut h, HALLO);
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::Dev);
    h.remove_dev(HALLO);
    assert!(dir.join("plugin.wasm").is_file());
    assert!(h.dev_dirs().is_empty());
    // Das installierte Plug-in läuft wieder.
    assert_eq!(aktiver_ursprung(&h, HALLO), Origin::User);
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert_eq!(eintrag(&h, HALLO).found.len(), 1);
    // Ohne installiertes Plug-in verschwindet der Eintrag ganz; der Ordner bleibt.
    let root2 = wurzel("entfernen2");
    let dir2 = dev_ordner(&root2, "beispiel-hallo");
    let mut h2 = PluginHost::new(orte(&root2, &[]));
    h2.add_dev(dir2.clone()).unwrap();
    warten(&mut h2, HALLO);
    assert_eq!(state(&h2, HALLO), EntryState::Running);
    h2.remove_dev(HALLO);
    assert!(h2.entries().iter().all(|e| e.id != HALLO));
    assert!(dir2.is_dir());
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(root2);
}

#[test]
fn installiertes_entfernen_laesst_dev_in_ruhe() {
    let root = wurzel("entf-inst");
    let mut h = PluginHost::new(orte(&root, &["beispiel-hallo"]));
    let mut alt = gespeichert("model-read", "allowed", "file");
    alt.settings.insert("farbe".to_string(), "rot".to_string());
    h.start_all(&BTreeMap::from([(HALLO.to_string(), alt)]));
    warten(&mut h, HALLO);
    let dev_stand = gespeichert("model-read", "denied", "dev");
    let mut stand = h.plugin_states();
    stand.insert(format!("dev/{HALLO}"), dev_stand);
    let mut h = PluginHost::new(orte(&root, &["beispiel-hallo"]));
    h.start_all(&stand);
    h.add_dev(dev_ordner(&root, "beispiel-hallo")).unwrap();
    warten(&mut h, HALLO);
    assert!(eintrag(&h, HALLO).is_dev());
    let generation = h.generation(HALLO);

    // Das installierte Plug-in wird entfernt (wie die App es tut).
    h.uninstall(HALLO).unwrap();
    h.forget_state(HALLO);
    let mut config = h.plugin_states();
    config.remove(HALLO);
    h.rescan(&config);
    warten(&mut h, HALLO);

    assert_eq!(state(&h, HALLO), EntryState::Running);
    assert_eq!(h.generation(HALLO), generation, "Dev wurde neu gestartet");
    assert!(eintrag(&h, HALLO).is_dev());
    let rechte: Vec<String> = eintrag(&h, HALLO)
        .rights
        .saved()
        .map(|(_, g)| format!("{g:?}"))
        .collect();
    assert_eq!(rechte, vec!["Denied".to_string()]);
    assert!(h.plugin_states().contains_key(&format!("dev/{HALLO}")));
    assert!(!h.plugin_states().contains_key(HALLO));

    // Umgekehrt: `remove_dev` lässt den Stand des installierten in Ruhe. Hier ist keiner mehr
    // installiert; also neu installieren und prüfen.
    places::install(&orte(&root, &[]), &paket("beispiel-hallo"), None).unwrap();
    let mut inst = gespeichert("model-read", "allowed", "file");
    inst.settings
        .insert("farbe".to_string(), "blau".to_string());
    let mut stand = h.plugin_states();
    stand.insert(HALLO.to_string(), inst);
    h.rescan(&stand);
    h.remove_dev(HALLO);
    warten(&mut h, HALLO);
    assert!(!eintrag(&h, HALLO).is_dev());
    assert_eq!(
        h.settings(HALLO).get("farbe").map(String::as_str),
        Some("blau")
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Eine Kennung mit `..` oder `/` im Manifest eines Entwicklungsordners wird abgewiesen: nichts
/// wird aufgenommen, kein Datenordner außerhalb von `<plugin-data>/dev/` entsteht.
#[test]
fn kennung_mit_pfadteilen_abgewiesen() {
    let (mut h, root) = mit_installiertem("boese-kennung");
    for (n, id) in [
        "planora/../boese",
        "planora..boese",
        "../planora.boese",
        "planora.a/b",
    ]
    .into_iter()
    .enumerate()
    {
        let dir = root.join(format!("boese-{n}"));
        paket("beispiel-hallo").unpack_to(&dir).unwrap();
        std::fs::write(dir.join("plugin.toml"), toml_mit_kennung(&root, id)).unwrap();
        assert!(h.add_dev(dir).is_err(), "{id} abgewiesen");
        assert!(h.dev_dirs().is_empty(), "{id}: nichts gemerkt");
    }
    assert!(h.entries().iter().all(|e| !e.is_dev()));
    assert!(
        !h.places().data().join("dev").exists(),
        "kein Dev-Datenordner"
    );
    let _ = std::fs::remove_dir_all(root);
}

/// Ändert sich die Kennung im Manifest eines Entwicklungsordners auf die eines anderen
/// Entwicklungsordners, gilt weiter höchstens ein Ordner je Kennung: der geänderte ersetzt den
/// anderen (wie bei `add_dev`).
#[test]
fn kennungswechsel_laesst_einen_dev_ordner_je_kennung() {
    let (mut h, root) = mit_installiertem("kennungswechsel");
    let a = dev_ordner(&root, "beispiel-hallo");
    let b = root.join("zweiter");
    paket("beispiel-hallo").unpack_to(&b).unwrap();
    std::fs::write(
        b.join("plugin.toml"),
        toml_mit_kennung(&root, "planora.anders"),
    )
    .unwrap();
    h.add_dev(a.clone()).unwrap();
    h.add_dev(b.clone()).unwrap();
    assert_eq!(h.dev_dirs().len(), 2);
    // `b` bekommt die Kennung von `a`; „Neu laden“ liest das Manifest neu.
    std::fs::write(b.join("plugin.toml"), toml_mit_kennung(&root, HALLO)).unwrap();
    h.reload("planora.anders");
    assert_eq!(h.dev_dirs(), vec![b.clone()], "ein Dev-Ordner je Kennung");
    let e = eintrag(&h, HALLO);
    assert_eq!(
        e.found.iter().filter(|f| f.origin == Origin::Dev).count(),
        1,
        "ein Dev-Fundort"
    );
    assert_eq!(e.found[e.active.unwrap()].dir, b);
    assert!(h.entries().iter().all(|e| e.id != "planora.anders"));
    warten(&mut h, HALLO);
    assert_eq!(state(&h, HALLO), EntryState::Running);
    let _ = std::fs::remove_dir_all(root);
}
