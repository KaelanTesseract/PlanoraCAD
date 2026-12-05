//! Plug-ins Etappe 7, Task 12: der Entwicklermodus in der App (wie „Skripts und Add-Ins“ in
//! Fusion). „Aus Ordner laden…“ merkt nur den aufgelösten Pfad, ohne Entwicklermodus wird nichts
//! geladen, Ausschalten entlädt und behält die Ordner, „Neu laden“ verwirft einen offenen langen
//! Schritt und die Dialoge des Plug-ins, die Taste „Neu laden“ ist belegbar und ohne Vorbelegung.
//! Dazu Ruling 25: Ordnerfreigaben je Zustandsschlüssel (`dev/<id>` getrennt von `<id>`), über
//! einen Neustart gemerkt.
//!
//! Das Test-Plug-in `test-faelle` liegt als Entwicklungsordner (wie `cargo planora build` ihn
//! unter `target/planora/<id>` anlegt) in Temp; Konfiguration in Temp (nie in AppData).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::keymap::{Action, Binding, KeyChord, Keymap, SetResult};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_plugin_host::dev::resolve_dev_dir;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Origin, Places};
use planora_plugin_host::rights::Answer;
use planora_plugin_host::runtime::CommandContext;
use planora_plugin_host::{EntryState, HostEvent};
use planora_project::config::{Config, PluginConfig};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
const DEV_FAELLE: &str = "dev/planora.test-faelle";

fn paket() -> Package {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    Package::read(&std::fs::read(file).unwrap()).unwrap()
}

/// Verlangte Rechte im Manifest unter `dir` ersetzen (`test-faelle` verlangt nur `net`).
fn rechte_setzen(dir: &Path, rechte: &str) {
    let toml = dir.join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("rights = [\"net\"]", rechte)).unwrap();
}

/// Leere Fundorte unter `root`; mit `installiert` ist `test-faelle` vom Nutzer installiert.
fn orte(root: &Path, installiert: bool, rechte: &str) -> Places {
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    std::fs::create_dir_all(&p.user).unwrap();
    if installiert {
        plugin_places::install(&p, &paket(), None).unwrap();
        rechte_setzen(&p.user.join(FAELLE), rechte);
    }
    p
}

/// `test-faelle` als Entwicklungsordner unter `root/kiste/target/planora/<id>`.
fn dev_ordner(root: &Path, rechte: &str) -> PathBuf {
    let dir = root
        .join("kiste")
        .join("target")
        .join("planora")
        .join(FAELLE);
    paket().unpack_to(&dir).unwrap();
    rechte_setzen(&dir, rechte);
    dir
}

/// Gespeicherter Stand mit den Rechten `rechte` (alle erlaubt), für die Herkunft `herkunft`.
fn stand(rechte: &[&str], herkunft: &str, ordner: Option<&Path>) -> PluginConfig {
    PluginConfig {
        enabled: true,
        rights: rechte
            .iter()
            .map(|r| (r.to_string(), "allowed".to_string()))
            .collect(),
        author: Some("Dennis Guse".to_string()),
        net_hosts: Vec::new(),
        source: Some(herkunft.to_string()),
        folder: ordner.map(Path::to_path_buf),
        folder_write: false,
        settings: Default::default(),
    }
}

fn arbeitsbereich(root: &Path, places: Places, config: Config) -> (Workspace, egui::Context) {
    let mut ws = Workspace::new(None, config.clone());
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(places, &config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    warten(&mut ws, &ctx);
    (ws, ctx)
}

fn eintrag_laeuft(ws: &Workspace) -> bool {
    ws.plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == FAELLE && e.state == EntryState::Running)
}

fn ist_dev(ws: &Workspace) -> bool {
    ws.plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == FAELLE && e.is_dev())
}

/// Bilder, bis kein Plug-in mehr lädt (höchstens 60 s).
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

fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

/// Die wartenden Meldungen direkt aus dem Host, ein Bild und die Statuszeile.
fn bild_meldungen(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let mut seen = abholen(ws);
    ws.active_tab_mut().state.message = None;
    bild(ws, ctx);
    seen.extend(ws.active_tab().state.message.clone());
    seen.extend(abholen(ws));
    seen
}

fn abholen(ws: &mut Workspace) -> Vec<String> {
    ws.plugins
        .host
        .poll()
        .into_iter()
        .filter_map(|e| match e {
            HostEvent::Message { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn befehl(ws: &mut Workspace, ctx: &egui::Context, id: &str, target: Option<u64>) -> Vec<String> {
    plugin_document::run_command_in(
        ws,
        FAELLE,
        id,
        CommandContext {
            workspace: None,
            target,
        },
    );
    bild_meldungen(ws, ctx)
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Nichts vom Plug-in im Dokument (es hatte vorher nichts darin): kein Körper, kein Feature, kein
/// Abschnitt des Plug-ins, Verlauf leer.
fn nichts_im_dokument(ws: &Workspace) {
    let doc = &ws.active_tab().state.document;
    assert!(doc.plugin_bodies().is_empty(), "kein Plug-in-Körper");
    assert!(doc.features().is_empty(), "kein Feature");
    assert!(
        doc.plugin_section(FAELLE).is_none(),
        "kein Abschnitt des Plug-ins"
    );
    assert_eq!(schritte(ws), 0, "kein Verlaufsschritt");
}

#[test]
fn ordner_laden_merkt_pfad() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-laden");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let (mut ws, ctx) = arbeitsbereich(&root, orte(&root, false, ""), Config::default());
        let mut config = Config::default();
        ws.plugins.set_dev_mode(true, &mut config);
        assert!(config.plugin_dev.enabled);
        // Gewählt wird der Ordner der Kiste; gemerkt wird der aufgelöste Bauordner.
        let id = ws
            .plugins
            .load_dev_folder(root.join("kiste"), &mut config)
            .unwrap();
        assert_eq!(id, FAELLE);
        assert_eq!(
            config.plugin_dev.folders,
            vec![resolve_dev_dir(&dev).unwrap()]
        );
        assert_eq!(config.plugin_dev.folders, vec![dev.clone()]);
        assert!(ist_dev(&ws), "Eintrag aus dem Entwicklungsordner");
        warten(&mut ws, &ctx);
        assert!(eintrag_laeuft(&ws));
        // Derselbe Ordner noch einmal: einmal gemerkt.
        ws.plugins
            .load_dev_folder(dev.clone(), &mut config)
            .unwrap();
        assert_eq!(config.plugin_dev.folders, vec![dev]);
    });
}

#[test]
fn ohne_entwicklermodus_kein_laden() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-aus");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let (mut ws, _ctx) = arbeitsbereich(&root, orte(&root, false, ""), Config::default());
        let mut config = Config::default();
        let e = ws.plugins.load_dev_folder(dev, &mut config).unwrap_err();
        assert_eq!(e, planora_i18n::tr!("plugin-dev-mode-off"));
        assert!(config.plugin_dev.folders.is_empty(), "nichts gemerkt");
        assert!(ws.plugins.host.dev_dirs().is_empty());
        assert!(ws.plugins.host.entries().is_empty());
        // Die Taste tut ohne Entwicklermodus nichts.
        planora_app::commands::run_action(&mut ws, Action::PluginReload);
        assert!(ws.plugins.host.entries().is_empty());
    });
}

#[test]
fn ausschalten_entlaedt_und_merkt() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-ausschalten");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        // Dieselbe Kennung ist installiert: aus dem Entwicklermodus läuft danach das installierte.
        let (mut ws, ctx) = arbeitsbereich(
            &root,
            orte(&root, true, "rights = [\"net\"]"),
            Config::default(),
        );
        let mut config = Config::default();
        ws.plugins.set_dev_mode(true, &mut config);
        ws.plugins
            .load_dev_folder(dev.clone(), &mut config)
            .unwrap();
        warten(&mut ws, &ctx);
        assert!(ist_dev(&ws));
        ws.plugins.set_dev_mode(false, &mut config);
        assert!(!config.plugin_dev.enabled);
        assert_eq!(
            config.plugin_dev.folders,
            vec![dev.clone()],
            "Ordner bleiben gemerkt"
        );
        assert!(ws.plugins.host.dev_dirs().is_empty());
        assert!(!ist_dev(&ws), "kein Dev-Eintrag aktiv");
        warten(&mut ws, &ctx);
        let e = ws.plugins.entry(FAELLE).unwrap();
        assert_eq!(e.found[e.active.unwrap()].origin, Origin::User);
        assert!(eintrag_laeuft(&ws), "das installierte läuft wieder");
        // Wieder ein: die gemerkten Ordner laden wieder.
        ws.plugins.set_dev_mode(true, &mut config);
        assert_eq!(ws.plugins.host.dev_dirs(), vec![dev]);
        assert!(ist_dev(&ws));
        warten(&mut ws, &ctx);
        assert!(eintrag_laeuft(&ws));
    });
}

/// Review Focus 3: „Neu laden“ bei offenem langen Schritt (mit Körper und Abschnitt) und
/// offenem Dialog verwirft den Schritt wie das Entfernen; es bleibt kein Verlaufsschritt, der
/// Dialog ist zu, die Befehle sind nach dem Start wieder da.
#[test]
fn neu_laden_bei_langem_schritt_verwirft() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-lang");
        let dev = dev_ordner(&root, "rights = [\"net\", \"model-write\"]");
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.folders = vec![dev];
        config
            .plugins
            .insert(DEV_FAELLE.to_string(), stand(&["model-write"], "dev", None));
        let (mut ws, ctx) = arbeitsbereich(&root, orte(&root, false, ""), config);
        assert!(ist_dev(&ws), "beim Start aus dem gemerkten Ordner geladen");
        assert!(eintrag_laeuft(&ws));
        assert!(ws.plugins.host.granted(FAELLE, Right::ModelWrite));
        let _ = bild_meldungen(&mut ws, &ctx);
        // Langer Schritt mit Körper und Abschnitt, dazu ein Dialog.
        let m = befehl(&mut ws, &ctx, "koerper", Some(13));
        assert!(m.iter().any(|t| t.starts_with("koerper ")), "{m:?}");
        let _ = befehl(&mut ws, &ctx, "lang-setzen-a", None);
        assert!(ws.plugins.host.has_long_step(FAELLE), "Schritt offen");
        // Ohne `bild_meldungen`: das holte das Öffnen des Dialogs vorher ab.
        plugin_document::run_command(&mut ws, FAELLE, "bausteine");
        for _ in 0..3 {
            bild(&mut ws, &ctx);
        }
        assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog des Plug-ins offen");
        nichts_im_dokument(&ws);
        let generation = ws.plugins.host.generation(FAELLE);
        ws.plugins.reload_dev(FAELLE);
        assert!(ws.plugins.dialogs.is_empty(), "Dialog zu");
        assert!(!ws.plugins.host.has_long_step(FAELLE), "Schritt verworfen");
        warten(&mut ws, &ctx);
        let _ = bild_meldungen(&mut ws, &ctx);
        assert!(eintrag_laeuft(&ws));
        assert_ne!(
            ws.plugins.host.generation(FAELLE),
            generation,
            "neue Instanz"
        );
        assert!(
            ws.plugins
                .host
                .commands()
                .iter()
                .any(|c| c.plugin == FAELLE && c.command == "lang-ende"),
            "Befehle wieder da"
        );
        nichts_im_dokument(&ws);
        // Ein `commit` der neuen Instanz findet keinen Schritt mehr.
        let _ = befehl(&mut ws, &ctx, "lang-ende", None);
        nichts_im_dokument(&ws);
        // Auch die Taste lädt neu (alle Entwicklungs-Plug-ins).
        let generation = ws.plugins.host.generation(FAELLE);
        planora_app::commands::run_action(&mut ws, Action::PluginReload);
        warten(&mut ws, &ctx);
        assert_ne!(ws.plugins.host.generation(FAELLE), generation);
    });
}

/// Final-Review I1: Installieren (und erneutes Installieren wie ein Update) des installierten
/// Zwillings lässt eine laufende Dev-Kopie in Ruhe: gleiche Generation, der lange Schritt und
/// der Dialog bleiben offen, die Ordner-Nachfrage behält ihren Schlüssel `dev/<id>` (M4). Die
/// erste Installation neben der Dev-Kopie gilt als neu und räumt einen veralteten Stand `<id>`.
#[test]
fn installieren_des_zwillings_laesst_dev_laufen() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-zwilling");
        let rechte = "rights = [\"net\", \"model-write\", \"fs-folder\"]";
        let dev = dev_ordner(&root, rechte);
        let (a, b) = (root.join("ordner-a"), root.join("ordner-b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.folders = vec![dev];
        config
            .plugins
            .insert(DEV_FAELLE.to_string(), stand(&["model-write"], "dev", None));
        // Veralteter Stand eines früher installierten (nicht mehr vorhandenen) Zwillings.
        config
            .plugins
            .insert(FAELLE.to_string(), stand(&["fs-folder"], "file", Some(&a)));
        let (mut ws, ctx) = arbeitsbereich(&root, orte(&root, false, ""), config);
        let files = ws.plugins.document.files.clone();
        assert!(ist_dev(&ws));
        assert!(eintrag_laeuft(&ws));
        assert_eq!(files.folder(FAELLE).map(|g| g.root), Some(a.clone()));
        let _ = bild_meldungen(&mut ws, &ctx);
        // Langer Schritt, Dialog und eine offene Ordner-Nachfrage der Dev-Kopie.
        let m = befehl(&mut ws, &ctx, "koerper", Some(13));
        assert!(m.iter().any(|t| t.starts_with("koerper ")), "{m:?}");
        let _ = befehl(&mut ws, &ctx, "lang-setzen-a", None);
        assert!(ws.plugins.host.has_long_step(FAELLE), "Schritt offen");
        plugin_document::run_command(&mut ws, FAELLE, "bausteine");
        for _ in 0..3 {
            bild(&mut ws, &ctx);
        }
        assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog des Plug-ins offen");
        plugin_document::run_command(&mut ws, FAELLE, "ordner-recht");
        bild(&mut ws, &ctx);
        let front = ws.plugins.prompts.front().expect("Nachfrage").clone();
        assert_eq!(front.right, Right::FsFolder);
        assert_eq!(front.state_key, DEV_FAELLE, "Schlüssel beim Fragen");
        let generation = ws.plugins.host.generation(FAELLE);

        let ungestoert = |ws: &Workspace, wann: &str| {
            assert!(ist_dev(ws), "{wann}: die Dev-Kopie gewinnt");
            assert!(eintrag_laeuft(ws), "{wann}: läuft");
            assert_eq!(
                ws.plugins.host.generation(FAELLE),
                generation,
                "{wann}: kein Neustart"
            );
            assert!(
                ws.plugins.host.has_long_step(FAELLE),
                "{wann}: Schritt offen"
            );
            assert_eq!(ws.plugins.dialogs.len(), 1, "{wann}: Dialog offen");
            assert_eq!(ws.plugins.prompts.len(), 1, "{wann}: Nachfrage offen");
            assert_eq!(ws.plugins.prompts[0].state_key, DEV_FAELLE);
        };

        // Erste Installation des Zwillings: neu, der veraltete Stand `<id>` fällt weg.
        let mut config = ws.config.clone();
        ws.plugins.offer_install(paket(), None);
        assert!(
            ws.plugins.install_offered(&mut config),
            "{:?}",
            ws.plugins.note
        );
        ungestoert(&ws, "Installieren");
        assert_eq!(files.folder(FAELLE), None, "veralteter Ordner geräumt");
        assert!(
            config
                .plugins
                .get(FAELLE)
                .is_none_or(|c| c.rights.is_empty()),
            "veraltete Rechte geräumt"
        );
        for _ in 0..3 {
            bild(&mut ws, &ctx);
        }
        ungestoert(&ws, "nach dem Installieren");

        // Noch einmal (wie ein Update über das vorhandene): wieder kein Neustart.
        ws.plugins.offer_install(paket(), None);
        assert!(
            ws.plugins.install_offered(&mut config),
            "{:?}",
            ws.plugins.note
        );
        for _ in 0..3 {
            bild(&mut ws, &ctx);
        }
        ungestoert(&ws, "Aktualisieren");

        // Die Antwort landet beim Stand der Dev-Kopie, die gefragt hat.
        ws.plugins
            .answer_folder(Answer::Allow, Some(b.clone()), false);
        assert_eq!(files.folder(DEV_FAELLE).map(|g| g.root), Some(b));
        assert_eq!(files.folder(FAELLE), None);
        assert_eq!(ws.plugins.host.generation(FAELLE), generation);

        // Aus dem Entwicklermodus genommen, läuft der installierte Zwilling.
        ws.plugins.remove_dev_folder(FAELLE, &mut config);
        warten(&mut ws, &ctx);
        let e = ws.plugins.entry(FAELLE).unwrap();
        assert_eq!(e.found[e.active.unwrap()].origin, Origin::User);
        assert!(eintrag_laeuft(&ws), "das installierte läuft");
    });
}

/// Verschiebung der Testuhr in Millisekunden (nur `bei_aenderung_neu_laden` stellt sie).
static UHR_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static UHR_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Die Testuhr der Dateiüberwachung: fester Start plus [`UHR_MS`].
fn uhr() -> Instant {
    *UHR_START.get_or_init(Instant::now)
        + Duration::from_millis(UHR_MS.load(std::sync::atomic::Ordering::SeqCst))
}

/// Ein neuer Bau: Version im Manifest setzen und `plugin.wasm` neu schreiben (mit späterer
/// Änderungszeit, damit der Stand sicher abweicht).
fn neu_bauen(dev: &Path, version: &str, spaeter: u64) {
    let toml = dev.join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    let alt = text
        .lines()
        .find(|l| l.starts_with("version = "))
        .unwrap()
        .to_string();
    std::fs::write(
        &toml,
        text.replace(&alt, &format!("version = \"{version}\"")),
    )
    .unwrap();
    let wasm = dev.join("plugin.wasm");
    let bytes = std::fs::read(&wasm).unwrap();
    std::fs::write(&wasm, &bytes).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&wasm)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(spaeter))
        .unwrap();
}

fn aktive_version(ws: &Workspace) -> String {
    let e = ws.plugins.entry(FAELLE).unwrap();
    e.found[e.active.unwrap()].manifest.version.to_string()
}

/// Final-Review M5 (Task 13): die Verdrahtung „Bei Änderung neu laden“ in `Plugins::frame`.
/// Ein neuer Bau der `plugin.wasm` lädt nach [`plugin_watch::POLL`] und `SETTLE` (Testuhr)
/// genau einmal neu; ohne `auto_reload` lädt nichts.
///
/// [`plugin_watch::POLL`]: planora_app::plugin_watch::POLL
#[test]
fn bei_aenderung_neu_laden() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        use planora_app::plugin_watch::{POLL, SETTLE};
        // Die Ruhezeit ist eine Konstante und kürzer als die Abfrage: ein Schritt der Testuhr von
        // einer Abfrage Länge sieht den neuen Stand, der nächste lädt (L-E7-009).
        assert_eq!(SETTLE, Duration::from_millis(500));
        assert!(SETTLE < POLL);
        let schritt = POLL.as_millis() as u64;
        let weiter = |ws: &mut Workspace, ctx: &egui::Context| {
            UHR_MS.fetch_add(schritt, std::sync::atomic::Ordering::SeqCst);
            bild(ws, ctx);
        };
        let root = common::temp_root("planora-plugin-dev-wache");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.auto_reload = true;
        config.plugin_dev.folders = vec![dev.clone()];
        let (mut ws, ctx) = arbeitsbereich(&root, orte(&root, false, ""), config);
        ws.plugins.dev_clock = uhr;
        assert!(ist_dev(&ws));
        assert!(eintrag_laeuft(&ws));
        let version = aktive_version(&ws);
        let generation = ws.plugins.host.generation(FAELLE);
        // Ohne Änderung lädt nichts neu.
        for _ in 0..3 {
            weiter(&mut ws, &ctx);
        }
        assert_eq!(ws.plugins.host.generation(FAELLE), generation);

        // Neuer Bau: erst gesehen (noch kein Laden), nach SETTLE unverändert geladen. Die Schleife
        // wartet auf den Zustand, nicht auf eine feste Zahl Bilder.
        neu_bauen(&dev, "9.9.9", 10);
        weiter(&mut ws, &ctx);
        warten(&mut ws, &ctx);
        assert_eq!(
            ws.plugins.host.generation(FAELLE),
            generation,
            "gesehen, aber die Ruhezeit läuft noch"
        );
        for _ in 0..5 {
            if ws.plugins.host.generation(FAELLE) != generation {
                break;
            }
            weiter(&mut ws, &ctx);
        }
        warten(&mut ws, &ctx);
        assert!(eintrag_laeuft(&ws));
        assert_eq!(aktive_version(&ws), "9.9.9", "neuer Bau aktiv");
        let neu = ws.plugins.host.generation(FAELLE);
        assert_ne!(neu, generation, "neue Instanz");
        // Genau einmal: weitere Bilder ohne Änderung laden nicht wieder.
        for _ in 0..3 {
            weiter(&mut ws, &ctx);
        }
        warten(&mut ws, &ctx);
        assert_eq!(ws.plugins.host.generation(FAELLE), neu, "nur einmal");

        // Ohne `auto_reload` lädt ein neuer Bau nicht.
        ws.config.plugin_dev.auto_reload = false;
        neu_bauen(&dev, "9.9.10", 20);
        for _ in 0..4 {
            weiter(&mut ws, &ctx);
        }
        warten(&mut ws, &ctx);
        assert_eq!(
            ws.plugins.host.generation(FAELLE),
            neu,
            "aus: kein Neuladen"
        );
        assert_eq!(aktive_version(&ws), "9.9.9");
        assert_ne!(version, "9.9.9");
    });
}

#[test]
fn taste_neu_laden_ist_belegbar() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        assert!(Action::ALL.contains(&Action::PluginReload));
        assert_eq!(Action::PluginReload.id(), "zusatzmodule.neu-laden");
        assert!(
            Action::PluginReload.default_bindings().is_empty(),
            "keine Vorbelegung"
        );
        for lang in [planora_i18n::german(), planora_i18n::english()] {
            planora_i18n::with_lang(&lang, || {
                let label = Action::PluginReload.label();
                assert!(
                    !label.is_empty() && label != "action-plugin-reload",
                    "{label}"
                );
            });
        }
        let mut keymap = Keymap::defaults();
        assert!(keymap.bindings(Action::PluginReload).is_empty());
        let chord = KeyChord {
            key: egui::Key::F5,
            ctrl: true,
            shift: true,
            alt: true,
        };
        assert_eq!(
            keymap.set(Action::PluginReload, 0, Binding::Key(chord)),
            SetResult::Ok
        );
        assert_eq!(
            keymap.action_for_key(planora_app::keymap::Area::Model, &chord),
            Some(Action::PluginReload)
        );
        // Die Belegung kommt in die Konfiguration und wieder zurück.
        let (back, problems) = Keymap::from_overrides(&keymap.to_overrides());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.bindings(Action::PluginReload), &[Binding::Key(chord)]);
    });
}

/// Ruling 25: Die Ordnerfreigabe der Dev-Kopie liegt unter `dev/<id>`. Sie erbt die des
/// installierten nicht und überschreibt sie nicht, beide werden gespeichert und nach einem
/// Neustart wiedergefunden; das Entfernen des installierten löscht nur `<id>`.
#[test]
fn dev_ordnerfreigabe_getrennt() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-ordner");
        let rechte = "rights = [\"net\", \"fs-folder\"]";
        let dev = dev_ordner(&root, rechte);
        let (a, b) = (root.join("ordner-a"), root.join("ordner-b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("a.txt"), b"aa").unwrap();
        std::fs::write(b.join("a.txt"), b"bbb").unwrap();
        let mut config = Config::default();
        config
            .plugins
            .insert(FAELLE.to_string(), stand(&["fs-folder"], "file", Some(&a)));
        let places = orte(&root, true, rechte);
        let (mut ws, ctx) = arbeitsbereich(&root, places.clone(), config);
        let files = ws.plugins.document.files.clone();
        assert_eq!(
            ws.plugins.folder_grant(FAELLE).map(|g| g.root),
            Some(a.clone())
        );
        let m = befehl(&mut ws, &ctx, "ordner-lesen", None);
        assert!(m.iter().any(|t| t.ends_with("a.txt: 2 Bytes")), "{m:?}");

        // Dev-Kopie derselben Kennung: erbt den Ordner nicht.
        let mut config = ws.config.clone();
        ws.plugins.set_dev_mode(true, &mut config);
        ws.plugins
            .load_dev_folder(dev.clone(), &mut config)
            .unwrap();
        warten(&mut ws, &ctx);
        assert!(ist_dev(&ws));
        assert_eq!(
            ws.plugins.folder_grant(FAELLE),
            None,
            "kein geerbter Ordner"
        );
        assert!(
            files.folder_list(FAELLE, "").is_err(),
            "Dienst sieht keinen Ordner"
        );
        // Eigener Ordner der Dev-Kopie über die Nachfrage („Erlauben“).
        plugin_document::run_command(&mut ws, FAELLE, "ordner-recht");
        bild(&mut ws, &ctx);
        let front = ws.plugins.prompts.front().expect("Nachfrage").clone();
        assert_eq!(front.right, Right::FsFolder);
        ws.plugins
            .answer_folder(Answer::Allow, Some(b.clone()), false);
        let _ = bild_meldungen(&mut ws, &ctx);
        let m = befehl(&mut ws, &ctx, "ordner-lesen", None);
        assert!(m.iter().any(|t| t.ends_with("a.txt: 3 Bytes")), "{m:?}");
        assert_eq!(
            files.folder(FAELLE).map(|g| g.root),
            Some(a.clone()),
            "nicht überschrieben"
        );
        plugins::write_states(&ws.plugins.host, &files, &mut config);
        assert_eq!(config.plugins[FAELLE].folder, Some(a.clone()));
        assert_eq!(config.plugins[DEV_FAELLE].folder, Some(b.clone()));

        // Neustart: beide Ordner wieder da, der Dienst findet den der Dev-Kopie.
        let path = root.join("cfg").join("neustart.json");
        config.save_to(&path).unwrap();
        let config = Config::read_from(&path).unwrap();
        let (mut ws, ctx) = arbeitsbereich(&root, places, config.clone());
        let files = ws.plugins.document.files.clone();
        assert!(ist_dev(&ws), "Dev-Ordner über den Neustart gemerkt");
        assert_eq!(
            ws.plugins.folder_grant(FAELLE).map(|g| g.root),
            Some(b.clone())
        );
        assert_eq!(files.folder(FAELLE).map(|g| g.root), Some(a));
        let m = befehl(&mut ws, &ctx, "ordner-lesen", None);
        assert!(m.iter().any(|t| t.ends_with("a.txt: 3 Bytes")), "{m:?}");

        // Entfernen des installierten: nur `<id>` fällt weg, die Dev-Kopie liest weiter.
        let mut config = config;
        assert!(ws.plugins.remove(FAELLE, &mut config));
        warten(&mut ws, &ctx);
        assert_eq!(files.folder(FAELLE), None);
        assert_eq!(files.folder(DEV_FAELLE).map(|g| g.root), Some(b.clone()));
        let m = befehl(&mut ws, &ctx, "ordner-lesen", None);
        assert!(m.iter().any(|t| t.ends_with("a.txt: 3 Bytes")), "{m:?}");
        plugins::write_states(&ws.plugins.host, &files, &mut config);
        assert!(!config.plugins.contains_key(FAELLE));
        assert_eq!(config.plugins[DEV_FAELLE].folder, Some(b));
    });
}

/// Beim Start lädt die App bei eingeschaltetem Entwicklermodus alle gemerkten Ordner; ein
/// Ordner, der sich nicht laden lässt, wird ein Eintrag mit Grund (kein Abbruch) und bleibt
/// gemerkt. „Entfernen“ vergisst ihn.
#[test]
fn dev_pfade_ueber_neustart() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-neustart");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let weg = root.join("gibt-es-nicht");
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.folders = vec![weg.clone(), dev.clone()];
        let path = root.join("start.json");
        config.save_to(&path).unwrap();
        let config = Config::read_from(&path).unwrap();
        assert_eq!(config.plugin_dev.folders, vec![weg.clone(), dev.clone()]);
        let (mut ws, _ctx) = arbeitsbereich(&root, orte(&root, false, ""), config.clone());
        assert!(ist_dev(&ws));
        assert!(eintrag_laeuft(&ws));
        let failures = ws.plugins.dev_failures().to_vec();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert_eq!(failures[0].0, weg);
        assert!(!failures[0].1.is_empty(), "mit Grund");
        // Ein `Changed` (hier: ein zurückgenommenes Recht) gleicht die gemerkten Ordner mit dem Host
        // ab und vergisst den gescheiterten nicht (L-E7-002: ohne `Changed` prüfte das nichts).
        let mut config = config;
        ws.plugins.revoke(FAELLE, Right::Net);
        assert!(
            ws.plugins.update(&mut config),
            "das Changed des Hosts kam an"
        );
        assert_eq!(config.plugin_dev.folders, vec![weg.clone(), dev.clone()]);
        ws.plugins.forget_dev_failure(&weg, &mut config);
        assert!(ws.plugins.dev_failures().is_empty());
        assert_eq!(config.plugin_dev.folders, vec![dev.clone()]);
        // „Entfernen“ des Dev-Plug-ins vergisst nur (der Ordner bleibt liegen).
        ws.plugins.remove_dev_folder(FAELLE, &mut config);
        assert!(config.plugin_dev.folders.is_empty());
        assert!(dev.join("plugin.wasm").is_file(), "nichts gelöscht");
        assert!(ws.plugins.host.entries().is_empty());
    });
}

/// Handtest-Fix: Schalter, „Bei Änderung neu laden“ und Dev-Ordner stehen nach dem Speichern über
/// den echten Weg (`plugins::persist` → `try_persist_config`) in der Konfigurationsdatei.
#[test]
fn entwicklermodus_wird_gespeichert() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-speichern");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let (mut ws, _ctx) = arbeitsbereich(&root, orte(&root, false, ""), Config::default());
        let path = ws.config_path.clone();

        ws.plugins.set_dev_mode(true, &mut ws.config);
        assert!(plugins::persist(&mut ws));
        ws.plugins
            .load_dev_folder(dev.clone(), &mut ws.config)
            .unwrap();
        assert!(plugins::persist(&mut ws));
        ws.config.plugin_dev.auto_reload = false;
        assert!(plugins::persist(&mut ws));

        let disk = Config::read_from(&path).unwrap();
        assert!(disk.plugin_dev.enabled);
        assert_eq!(disk.plugin_dev.folders, vec![dev.clone()]);
        assert!(!disk.plugin_dev.auto_reload);

        // Ausschalten wird ebenfalls gespeichert, die Ordner bleiben gemerkt.
        ws.plugins.set_dev_mode(false, &mut ws.config);
        assert!(plugins::persist(&mut ws));
        let disk = Config::read_from(&path).unwrap();
        assert!(!disk.plugin_dev.enabled);
        assert_eq!(disk.plugin_dev.folders, vec![dev]);
    });
}

// --- Restpunkte Task 4: Verdrahtung der Fenster, Rückweg, Überwachung -------------------------

/// Ein Mausklick (Bewegen, Drücken, Loslassen, je ein Bild) auf die Mitte von `rect` im Fenster
/// „Einstellungen“.
fn klick_in_einstellungen(
    ws: &mut Workspace,
    ctx: &egui::Context,
    settings: &mut planora_app::settings_window::SettingsWindow,
    rect: Rect,
) {
    let pos = rect.center();
    let knopf = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for event in [egui::Event::PointerMoved(pos), knopf(true), knopf(false)] {
        einstellungen_bild(ws, ctx, settings, vec![event]);
    }
}

/// Ein Bild des Fensters „Einstellungen“; gibt die gezeichneten Texte zurück.
fn einstellungen_bild(
    ws: &mut Workspace,
    ctx: &egui::Context,
    settings: &mut planora_app::settings_window::SettingsWindow,
    events: Vec<egui::Event>,
) -> Vec<common::Seen> {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        let c = ui.ctx().clone();
        settings.show_in(&c, ws);
    });
    let seen = common::collect_seen(&out.shapes);
    out.drop_without_applying_deltas();
    seen
}

/// Schaltet „Entwicklermodus“ im Fenster „Einstellungen“ um (Klick auf den Schalter).
fn entwicklermodus_klicken(
    ws: &mut Workspace,
    ctx: &egui::Context,
    settings: &mut planora_app::settings_window::SettingsWindow,
) {
    let label = planora_app::settings_window::developer_mode_label();
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen = einstellungen_bild(ws, ctx, settings, vec![]);
    }
    let rect = seen
        .iter()
        .rev()
        .find(|s| s.text == label)
        .unwrap_or_else(|| panic!("„{label}“ nicht gezeichnet: {}", common::join(&seen)))
        .rect;
    klick_in_einstellungen(ws, ctx, settings, rect);
    einstellungen_bild(ws, ctx, settings, vec![]);
}

/// L-E7-044/045: Die Fenster sind verdrahtet, nicht nur ihre Bestandteile. Der Schalter in den
/// Einstellungen schaltet den Entwicklermodus (Host und Konfigurationsdatei), „Aus Ordner
/// laden…“ des Fensters „Zusatzmodule“ lädt und merkt den Ordner (Datei), und der Rückweg stellt
/// den Grundzustand her: das installierte Plug-in läuft wieder, die Ordner bleiben gemerkt.
#[test]
fn dev_windows_are_wired() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-fenster");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let places = orte(&root, true, "rights = [\"net\"]");
        let (mut ws, ctx) = arbeitsbereich(&root, places, Config::default());
        let path = ws.config_path.clone();
        assert!(!ws.config.plugin_dev.enabled);
        assert!(eintrag_laeuft(&ws), "das installierte läuft");
        assert!(!ist_dev(&ws));
        let mut settings = planora_app::settings_window::SettingsWindow::default();
        settings.open(false);

        // Schalter an: Konfiguration, Datei.
        entwicklermodus_klicken(&mut ws, &ctx, &mut settings);
        assert!(ws.config.plugin_dev.enabled, "Schalter wirkt");
        assert!(
            Config::read_from(&path).unwrap().plugin_dev.enabled,
            "gespeichert"
        );

        // „Aus Ordner laden…“ (Fenster „Zusatzmodule“): geladen, gemerkt, gespeichert.
        let mut fenster = planora_app::addins_window::AddinsWindow::default();
        fenster.load_folder(&mut ws, dev.clone());
        assert!(ist_dev(&ws), "Entwicklungsordner geladen");
        warten(&mut ws, &ctx);
        assert!(eintrag_laeuft(&ws));
        assert_eq!(ws.config.plugin_dev.folders, vec![dev.clone()]);
        assert_eq!(
            Config::read_from(&path).unwrap().plugin_dev.folders,
            vec![dev.clone()],
            "Ordner gespeichert"
        );
        assert_eq!(ws.plugins.host.dev_dirs(), vec![dev.clone()]);

        // Schalter aus: Rückweg in den Grundzustand (Host und Datei), Ordner bleiben gemerkt.
        entwicklermodus_klicken(&mut ws, &ctx, &mut settings);
        assert!(!ws.config.plugin_dev.enabled);
        let disk = Config::read_from(&path).unwrap();
        assert!(!disk.plugin_dev.enabled);
        assert_eq!(disk.plugin_dev.folders, vec![dev.clone()]);
        assert!(ws.plugins.host.dev_dirs().is_empty());
        assert!(!ist_dev(&ws));
        warten(&mut ws, &ctx);
        let e = ws.plugins.entry(FAELLE).unwrap();
        assert_eq!(e.found.len(), 1, "nur das installierte");
        assert_eq!(e.found[e.active.unwrap()].origin, Origin::User);
        assert!(eintrag_laeuft(&ws), "das installierte läuft wieder");
        // Ohne Entwicklermodus lädt „Aus Ordner laden…“ nichts und merkt nichts.
        fenster.load_folder(&mut ws, dev);
        assert!(ws.plugins.host.dev_dirs().is_empty());
        assert!(ws.plugins.note.is_some(), "Hinweis statt Laden");
    });
}

/// L-E7-045: Nach `set_dev_mode(false)` hat der Host keinen Entwicklungszustand mehr (keine
/// Ordner, keine Einträge, keinen Zustandsschlüssel `dev/…`), Dev-Ausfälle sind vergessen; ein
/// erneutes Einschalten lädt die gemerkten Ordner und meldet den fehlenden wieder.
#[test]
fn dev_mode_off_restores_state() {
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-aus");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let weg = root.join("gibt-es-nicht");
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.folders = vec![weg.clone(), dev.clone()];
        let places = orte(&root, true, "rights = [\"net\"]");
        let (mut ws, ctx) = arbeitsbereich(&root, places, config);
        assert!(ist_dev(&ws));
        assert_eq!(ws.plugins.dev_failures().len(), 1);
        assert_eq!(ws.plugins.host.state_key(FAELLE), DEV_FAELLE);
        let mut config = ws.config.clone();
        ws.plugins.set_dev_mode(false, &mut config);
        assert!(!config.plugin_dev.enabled);
        assert_eq!(config.plugin_dev.folders, vec![weg.clone(), dev.clone()]);
        assert!(ws.plugins.host.dev_dirs().is_empty());
        assert!(ws.plugins.dev_failures().is_empty(), "Ausfälle vergessen");
        assert!(!ist_dev(&ws));
        warten(&mut ws, &ctx);
        assert_eq!(
            ws.plugins.host.state_key(FAELLE),
            FAELLE,
            "kein dev/-Schlüssel"
        );
        assert!(eintrag_laeuft(&ws));
        assert_eq!(ws.plugins.host.entries().len(), 1);
        // Wieder ein: derselbe Zustand wie beim Start.
        ws.plugins.set_dev_mode(true, &mut config);
        warten(&mut ws, &ctx);
        assert!(ist_dev(&ws));
        assert_eq!(ws.plugins.host.dev_dirs(), vec![dev]);
        assert_eq!(ws.plugins.dev_failures().len(), 1);
        assert_eq!(ws.plugins.dev_failures()[0].0, weg);
    });
}

/// Verschiebung der zweiten Testuhr in Millisekunden (nur die Tests der Überwachung unten).
static UHR2_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static UHR2_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn uhr2() -> Instant {
    *UHR2_START.get_or_init(Instant::now)
        + Duration::from_millis(UHR2_MS.load(std::sync::atomic::Ordering::SeqCst))
}

/// Eine eigene Uhr für `write_during_load_triggers_reload`. Mit der Uhr eines anderen Tests läge
/// ihr Nullpunkt bei dessen Start: Dauert das Laden länger (auf GitHub), liegt sie hinter der
/// letzten Abfrage mit der echten Uhr, und die Überwachung fragt in den sechs Schritten nie.
static UHR3_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static UHR3_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn uhr3() -> Instant {
    *UHR3_START.get_or_init(Instant::now)
        + Duration::from_millis(UHR3_MS.load(std::sync::atomic::Ordering::SeqCst))
}

/// Ein Bild; gibt zurück, wann das Programm von sich aus wieder zeichnen will.
fn bild_mit_wunsch(ws: &mut Workspace, ctx: &egui::Context) -> Duration {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    let delay = out
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(Duration::MAX, |v| v.repaint_delay);
    out.drop_without_applying_deltas();
    delay
}

/// L-E7-011: Ein Dev-Plug-in, dessen Laden gescheitert ist, bleibt überwacht (ein neuer Bau
/// lädt), hält aber kein Neuzeichnen je Sekunde in Gang: die Oberfläche wird nur geweckt, wenn
/// sich der Stand der Datei ändert. Ein gesundes hält das Neuzeichnen in Gang.
#[test]
fn failed_dev_load_no_idle_repaint() {
    use planora_app::plugin_watch::POLL;
    use std::sync::atomic::{AtomicUsize, Ordering};
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-kaputt");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let gut = std::fs::read(dev.join("plugin.wasm")).unwrap();
        std::fs::write(dev.join("plugin.wasm"), b"kein wasm").unwrap();
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.auto_reload = true;
        config.plugin_dev.folders = vec![dev.clone()];
        let (mut ws, ctx) = arbeitsbereich(&root, orte(&root, false, ""), config);
        ws.plugins.dev_clock = uhr2;
        let e = ws
            .plugins
            .host
            .entries()
            .iter()
            .find(|e| e.id == FAELLE)
            .unwrap();
        assert!(matches!(e.state, EntryState::Failed(_)), "{:?}", e.state);
        // Kein Neuzeichnen je Sekunde, solange sich nichts ändert (auch nicht von selbst).
        for _ in 0..10 {
            bild(&mut ws, &ctx);
        }
        let geweckt = std::sync::Arc::new(AtomicUsize::new(0));
        let z = std::sync::Arc::clone(&geweckt);
        ctx.set_request_repaint_callback(move |_| {
            z.fetch_add(1, Ordering::SeqCst);
        });
        for _ in 0..3 {
            let wunsch = bild_mit_wunsch(&mut ws, &ctx);
            assert!(wunsch > POLL, "{wunsch:?}");
        }
        std::thread::sleep(POLL * 2 + Duration::from_millis(300));
        assert_eq!(
            geweckt.load(Ordering::SeqCst),
            0,
            "ohne Änderung kein Wecken"
        );
        // Es bleibt überwacht: der Bau wird besser, die Oberfläche wird geweckt, und er lädt.
        std::fs::write(dev.join("plugin.wasm"), &gut).unwrap();
        std::fs::File::options()
            .write(true)
            .open(dev.join("plugin.wasm"))
            .unwrap()
            .set_modified(std::time::SystemTime::now() + Duration::from_secs(30))
            .unwrap();
        let start = Instant::now();
        while geweckt.load(Ordering::SeqCst) == 0 {
            assert!(start.elapsed() < Duration::from_secs(10), "nie geweckt");
            std::thread::sleep(Duration::from_millis(50));
        }
        for _ in 0..6 {
            UHR2_MS.fetch_add(POLL.as_millis() as u64, Ordering::SeqCst);
            bild(&mut ws, &ctx);
            if ws.plugins.host.entries().iter().any(|e| {
                e.id == FAELLE && matches!(e.state, EntryState::Loading | EntryState::Running)
            }) {
                break;
            }
        }
        warten(&mut ws, &ctx);
        assert!(eintrag_laeuft(&ws), "der neue Bau lädt");
        // Das gesunde Plug-in hält das Neuzeichnen in Gang.
        for _ in 0..10 {
            bild(&mut ws, &ctx);
        }
        assert_eq!(bild_mit_wunsch(&mut ws, &ctx), POLL);
    });
}

/// L-E7-010: Schreibt jemand noch einmal, während das Plug-in lädt (nach dem Stand, der vor dem
/// Laden genommen wurde), lädt die Überwachung noch einmal.
#[test]
fn write_during_load_triggers_reload() {
    use planora_app::plugin_watch::POLL;
    planora_i18n::with_lang(&planora_i18n::german(), || {
        let root = common::temp_root("planora-plugin-dev-schreiben");
        let dev = dev_ordner(&root, "rights = [\"net\"]");
        let mut config = Config::default();
        config.plugin_dev.enabled = true;
        config.plugin_dev.auto_reload = true;
        config.plugin_dev.folders = vec![dev.clone()];
        let (mut ws, ctx) = arbeitsbereich(&root, orte(&root, false, ""), config);
        ws.plugins.dev_clock = uhr3;
        assert!(eintrag_laeuft(&ws));
        // Der Haken schreibt (neue Änderungszeit) mitten im Laden, nach dem Stand davor.
        let wasm = dev.join("plugin.wasm");
        ws.plugins.host.set_start_hook(std::sync::Arc::new(move || {
            std::fs::File::options()
                .write(true)
                .open(&wasm)
                .unwrap()
                .set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
                .unwrap();
        }));
        ws.plugins.reload_dev(FAELLE);
        warten(&mut ws, &ctx);
        let nach_laden = ws.plugins.host.generation(FAELLE);
        // Die Überwachung sieht den Unterschied und lädt noch einmal.
        for _ in 0..6 {
            UHR3_MS.fetch_add(POLL.as_millis() as u64, std::sync::atomic::Ordering::SeqCst);
            bild(&mut ws, &ctx);
            if ws.plugins.host.generation(FAELLE) != nach_laden {
                break;
            }
        }
        warten(&mut ws, &ctx);
        assert_ne!(
            ws.plugins.host.generation(FAELLE),
            nach_laden,
            "Schreiben während des Ladens ging nicht verloren"
        );
        assert!(eintrag_laeuft(&ws));
    });
}
