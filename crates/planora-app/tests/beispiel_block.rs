//! Plug-in-Schnittstelle 1.1, Task 11: das mitgelieferte Beispiel `beispiel-block` im Programm.
//! „Block mit Tasche“ setzt einen zusammengesetzten Körper (Block, Tasche, Löcher im Boden der
//! Tasche, verrundete Kanten) als einen Schritt ins Modell; Doppelklick öffnet den Dialog mit den
//! gespeicherten Werten und ersetzt die Anleitung. Das Volumen kommt aus dem gebauten Körper und
//! wird gegen die Formel geprüft.
//!
//! Das Paket wird in Temp-Fundorte installiert, `model-write` ist dauerhaft erlaubt; die
//! Konfiguration liegt in Temp (nie in AppData). Dialoge bedient der Test direkt über
//! `dialog_event` (wie die Oberfläche).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{FeatureId, FeatureStatus};
use planora_plugin_host::EntryState;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::{CommandContext, DialogEvent, FieldKind, FieldValue};
use planora_project::config::Config;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BLOCK: &str = "planora.beispiel-block";
const PI: f64 = std::f64::consts::PI;

/// Arbeitsbereich mit laufendem `beispiel-block` (`model-write` dauerhaft erlaubt).
fn arbeitsbereich(name: &str) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-beispiel-block-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-block.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    let rechte =
        std::collections::BTreeMap::from([("model-write".to_string(), "allowed".to_string())]);
    let mut config = Config::default();
    config.plugins.insert(
        BLOCK.to_string(),
        planora_project::config::PluginConfig {
            enabled: true,
            rights: rechte,
            author: Some("Dennis Guse".to_string()),
            net_hosts: Vec::new(),
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    let mut ws = Workspace::new(None, config.clone());
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(p, &config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let start = Instant::now();
    while ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.state == EntryState::Loading)
    {
        bild(&mut ws, &ctx);
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    bild(&mut ws, &ctx);
    assert!(
        ws.plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == BLOCK && e.state == EntryState::Running),
        "beispiel-block läuft"
    );
    assert!(ws.plugins.host.granted(BLOCK, Right::ModelWrite));
    let _ = meldungen(&mut ws, &ctx);
    (ws, ctx)
}

/// Ein Bild der Plug-ins ([`plugins::show`]).
fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

/// Schritte übernehmen, zwei Bilder; die Texte im Verlauf der Statuszeile.
fn meldungen(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    plugin_document::apply_commits(ws);
    bild(ws, ctx);
    bild(ws, ctx);
    ws.plugins
        .status
        .history()
        .map(|e| e.text.clone())
        .collect()
}

/// Befehl `block`, dann ein Bild (der Dialog geht auf).
fn befehl(ws: &mut Workspace, ctx: &egui::Context) {
    plugin_document::run_command_in(
        ws,
        BLOCK,
        "block",
        CommandContext {
            workspace: None,
            target: None,
        },
    );
    bild(ws, ctx);
    bild(ws, ctx);
}

/// Die Werte des Dialogs wie beim „OK“ der Oberfläche.
fn werte(
    breite: f64,
    tiefe: f64,
    hoehe: f64,
    tasche: f64,
    loecher: f64,
    rundung: f64,
) -> Vec<(String, FieldValue)> {
    [
        ("breite", breite),
        ("tiefe", tiefe),
        ("hoehe", hoehe),
        ("tasche", tasche),
        ("loecher", loecher),
        ("rundung", rundung),
    ]
    .into_iter()
    .map(|(id, x)| (id.to_string(), FieldValue::Number((x, String::new()))))
    .collect()
}

/// „OK“ im Dialog `block` mit `values`; danach die Meldungen.
fn ok(ws: &mut Workspace, ctx: &egui::Context, values: Vec<(String, FieldValue)>) -> Vec<String> {
    ws.plugins
        .dialogs
        .retain(|d| !(d.plugin == BLOCK && d.spec.id == "block"));
    ws.plugins
        .host
        .dialog_event(BLOCK, "block", DialogEvent::Ok(values));
    meldungen(ws, ctx)
}

/// Die Plug-in-Körper des aktiven Tabs.
fn koerper(ws: &Workspace) -> Vec<u64> {
    ws.active_tab()
        .state
        .document
        .plugin_bodies()
        .into_iter()
        .map(|(id, _)| id.0)
        .collect()
}

/// „Block mit Tasche“ mit OK: die Kennung des neuen Körpers.
fn block(ws: &mut Workspace, ctx: &egui::Context, values: Vec<(String, FieldValue)>) -> u64 {
    let vorher = koerper(ws);
    befehl(ws, ctx);
    assert!(
        ws.plugins
            .dialogs
            .iter()
            .any(|d| d.plugin == BLOCK && d.spec.id == "block"),
        "Dialog offen"
    );
    let m = ok(ws, ctx, values);
    let neu: Vec<u64> = koerper(ws)
        .into_iter()
        .filter(|k| !vorher.contains(k))
        .collect();
    assert_eq!(neu.len(), 1, "ein neuer Körper: {m:?}");
    neu[0]
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

fn volumen(ws: &Workspace, id: u64) -> f64 {
    planora_app::plugin_bodies::body_info(&ws.active_tab().state.document, FeatureId(id))
        .and_then(|b| b.volume)
        .expect("Volumen")
}

/// Doppelklick auf den Körper `id`: Bearbeiten über das Plug-in, danach ein Bild.
fn doppelklick(ws: &mut Workspace, ctx: &egui::Context, id: u64) {
    planora_app::browser::edit(&mut ws.active_tab_mut().state, FeatureId(id));
    planora_app::plugin_bodies::deliver_edits(ws);
    bild(ws, ctx);
    bild(ws, ctx);
}

/// Der Zahlenwert des Feldes `feld` im offenen Dialog.
fn feldwert(ws: &Workspace, feld: &str) -> f64 {
    let d = ws
        .plugins
        .dialogs
        .iter()
        .find(|d| d.plugin == BLOCK && d.spec.id == "block")
        .expect("Dialog offen");
    match &d.spec.fields.iter().find(|f| f.id == feld).unwrap().kind {
        FieldKind::Number(n) => n.value,
        k => panic!("{feld}: {k:?}"),
    }
}

fn alle_ok(ws: &Workspace) -> bool {
    ws.active_tab()
        .state
        .document
        .features()
        .iter()
        .all(|f| f.status == FeatureStatus::Ok)
}

/// Toleranz (mm³) bei gekrümmten Flächen: Das Programm rechnet das Volumen über das Netz des
/// Körpers (Dreiecke, rund), der Test-Host des SDK exakt; kleine Abweichungen sind normal.
const TOLERANZ: f64 = 3.0;

/// Volumen eines Blocks 40 × 30 × 20 mit Tasche 15 tief (Wand 4 mm): 24 000 − 32 · 22 · 15.
const GRUNDVOLUMEN: f64 = 13_440.0;

#[test]
fn block_mit_tasche_hat_das_volumen_der_formel() {
    let (mut ws, ctx) = arbeitsbereich("volumen");
    let vorher = schritte(&ws);
    let id = block(&mut ws, &ctx, werte(40.0, 30.0, 20.0, 15.0, 0.0, 0.0));
    assert_eq!(schritte(&ws), vorher + 1, "ein Rückgängig-Schritt");
    assert!(alle_ok(&ws));
    let v = volumen(&ws, id);
    assert!((v - GRUNDVOLUMEN).abs() < 1e-3, "{v}");
    let info =
        planora_app::plugin_bodies::body_info(&ws.active_tab().state.document, FeatureId(id))
            .unwrap();
    assert!(
        (info.max.0 - 40.0).abs() < 1e-6 && (info.max.1 - 30.0).abs() < 1e-6,
        "{info:?}"
    );
    assert!((info.max.2 - 20.0).abs() < 1e-6 && info.min.2.abs() < 1e-6);
    // Zurück: nichts mehr.
    planora_app::commands::run_action(&mut ws, planora_app::keymap::Action::Undo);
    assert!(koerper(&ws).is_empty());
}

#[test]
fn loecher_und_rundung_nehmen_material_weg() {
    let (mut ws, ctx) = arbeitsbereich("loecher");
    // Zwei Löcher Ø 3 durch den Boden der Tasche (5 mm dick).
    let id = block(&mut ws, &ctx, werte(40.0, 30.0, 20.0, 15.0, 2.0, 0.0));
    let loecher = 2.0 * PI * 1.5 * 1.5 * 5.0;
    let v = volumen(&ws, id);
    assert!(
        (v - (GRUNDVOLUMEN - loecher)).abs() < TOLERANZ,
        "{v} statt {}",
        GRUNDVOLUMEN - loecher
    );
    // Dazu vier senkrechte Kanten mit Radius 2: je (1 − π/4) · r² · Höhe weniger.
    let id = block(&mut ws, &ctx, werte(40.0, 30.0, 20.0, 15.0, 2.0, 2.0));
    let rund = (4.0 - PI) * 2.0 * 2.0 * 20.0;
    let v = volumen(&ws, id);
    assert!(
        (v - (GRUNDVOLUMEN - loecher - rund)).abs() < TOLERANZ,
        "{v} statt {}",
        GRUNDVOLUMEN - loecher - rund
    );
    assert!(alle_ok(&ws));
}

#[test]
fn ungueltige_werte_oeffnen_den_dialog_wieder() {
    let (mut ws, ctx) = arbeitsbereich("ungueltig");
    befehl(&mut ws, &ctx);
    let vorher = schritte(&ws);
    // Die Tasche ist so tief wie der Block: kein Boden.
    let m = ok(&mut ws, &ctx, werte(40.0, 30.0, 20.0, 20.0, 0.0, 0.0));
    assert!(m.iter().any(|t| t.contains("Tasche")), "{m:?}");
    bild(&mut ws, &ctx);
    assert_eq!(feldwert(&ws, "tasche"), 20.0, "Dialog wieder offen");
    assert_eq!(schritte(&ws), vorher);
    assert!(koerper(&ws).is_empty());
}

#[test]
fn doppelklick_zeigt_gespeicherte_werte_und_ersetzt() {
    let (mut ws, ctx) = arbeitsbereich("bearbeiten");
    let id = block(&mut ws, &ctx, werte(40.0, 30.0, 20.0, 15.0, 0.0, 0.0));
    let vorher = schritte(&ws);
    doppelklick(&mut ws, &ctx, id);
    assert_eq!(feldwert(&ws, "breite"), 40.0);
    assert_eq!(feldwert(&ws, "tiefe"), 30.0);
    assert_eq!(feldwert(&ws, "hoehe"), 20.0);
    assert_eq!(feldwert(&ws, "tasche"), 15.0);
    assert_eq!(feldwert(&ws, "loecher"), 0.0);
    assert_eq!(feldwert(&ws, "rundung"), 0.0);
    // Tiefere Tasche, andere Höhe: dasselbe Feature, ein Schritt.
    let m = ok(&mut ws, &ctx, werte(40.0, 30.0, 25.0, 20.0, 0.0, 0.0));
    assert_eq!(koerper(&ws), vec![id], "{m:?}");
    assert_eq!(schritte(&ws), vorher + 1);
    let v = volumen(&ws, id);
    let soll = 40.0 * 30.0 * 25.0 - 32.0 * 22.0 * 20.0;
    assert!((v - soll).abs() < 1e-3, "{v} statt {soll}");
    assert!(alle_ok(&ws));
}

/// Task 13, I1: „OK“ im Dialog ist ein Aufruf der Oberfläche (Frist 2 s), setzt aber einen
/// Dokumentschritt. Baut er darin einen Verbund, gilt die Frist eines Befehls (ab Aufrufbeginn):
/// Ein Verbund-Bau, der länger als 2 s dauert, wird fertig statt mit `cancelled` abzubrechen, und
/// das folgende `commit` reißt keine Frist. Die Dauer kommt aus einer
/// künstlichen Verlängerung je Schritt, nicht aus der Geschwindigkeit des Kerns.
#[test]
fn langer_bau_aus_dialog_ok_wird_fertig() {
    let (mut ws, ctx) = arbeitsbereich("lang");
    let vorher = schritte(&ws);
    let start = Instant::now();
    let id = {
        let _lang = planora_compound::delay_steps_for_tests(Duration::from_millis(1300));
        block(&mut ws, &ctx, werte(40.0, 30.0, 20.0, 15.0, 0.0, 0.0))
    };
    assert!(
        start.elapsed() > Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(schritte(&ws), vorher + 1, "ein Rückgängig-Schritt");
    assert!(alle_ok(&ws));
    let v = volumen(&ws, id);
    assert!((v - GRUNDVOLUMEN).abs() < 1e-3, "{v}");
}
