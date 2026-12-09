//! Vertrag 1.1: Verbund-Körper über `bodies.insert-compound`/`replace-compound` im echten
//! Programm. `test-faelle` setzt einen Block mit Tasche (Volumen 18 500 mm³), ersetzt ihn beim
//! Bearbeiten durch einen größeren und meldet die Fehler der Anleitung mit Kennung und
//! „Schritt n (key)“. Eine Anleitung mit mehr Schritten, als die Grenze erlaubt, lehnt schon der
//! Host beim Heben ab, vor jedem Bau.
//!
//! Das Test-Plug-in wird in Temp-Fundorte installiert, mit `model-write` erlaubt; Konfiguration
//! liegt in Temp (nie in AppData).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{FeatureId, FeatureStatus, PluginRecipe};
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::CommandContext;
use planora_plugin_host::{EntryState, HostEvent};
use planora_project::config::Config;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

/// Arbeitsbereich mit laufendem `test-faelle` (`model-write` im Manifest und dauerhaft erlaubt).
fn arbeitsbereich(name: &str) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugin-compound-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    let toml = p.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("rights = [\"net\"]", "rights = [\"net\", \"model-write\"]"),
    )
    .unwrap();
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
        planora_project::config::PluginConfig {
            enabled: true,
            rights: std::collections::BTreeMap::from([(
                "model-write".to_string(),
                "allowed".to_string(),
            )]),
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
    warten(&mut ws, &ctx);
    assert!(
        ws.plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == FAELLE && e.state == EntryState::Running),
        "test-faelle läuft"
    );
    assert!(ws.plugins.host.granted(FAELLE, Right::ModelWrite));
    let _ = bild_meldungen(&mut ws, &ctx);
    (ws, ctx)
}

/// Bilder, bis kein Plug-in mehr lädt.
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

/// Ein Bild der Plug-ins ([`plugins::show`]) bei 1920 × 1080.
fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

/// Die wartenden Meldungen der Plug-ins direkt aus dem Host, ein Bild und die Statuszeile.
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

/// Ein Verbund-Fall von `test-faelle` (Befehl `koerper`, Ziel = Fall).
fn fall(ws: &mut Workspace, ctx: &egui::Context, name: &str) -> Vec<String> {
    let n = match name {
        "verbund" => 25,
        "verbund-doppelt" => 26,
        "verbund-verjuengung" => 27,
        "verbund-keine-kante" => 28,
        "verbund-zu-viele" => 29,
        "verbund-volumen" => 30,
        _ => panic!("unbekannter Fall {name}"),
    };
    plugin_document::run_command_in(
        ws,
        FAELLE,
        "koerper",
        CommandContext {
            workspace: None,
            target: Some(n),
        },
    );
    bild_meldungen(ws, ctx)
}

/// Die Zahl hinter „<wort> “ in den Meldungen.
fn zahl_nach(meldungen: &[String], wort: &str) -> String {
    meldungen
        .iter()
        .find_map(|m| m.strip_prefix(&format!("{wort} ")))
        .unwrap_or_else(|| panic!("keine Meldung „{wort} …“: {meldungen:?}"))
        .to_string()
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Nichts vom Plug-in übrig: kein Feature, kein Körper, der Verlauf wie vorher.
fn nichts_uebrig(ws: &Workspace, verlauf: usize) {
    let s = &ws.active_tab().state;
    assert!(s.document.plugin_bodies().is_empty(), "kein Plug-in-Körper");
    assert!(s.document.features().is_empty(), "kein Feature");
    assert!(s.bodies.is_empty(), "kein Körper in der Ansicht");
    assert_eq!(schritte(ws), verlauf, "Verlauf unverändert");
}

/// Ein Verbund steht als ein Rückgängig-Schritt im Dokument; `own()` nennt sein Volumen.
fn verbund_einfuegen(ws: &mut Workspace, ctx: &egui::Context) -> u64 {
    let m = fall(ws, ctx, "verbund");
    zahl_nach(&m, "verbund-eingefuegt").parse().unwrap()
}

#[test]
fn verbund_einfuegen_ist_ein_schritt_mit_volumen() {
    let (mut ws, ctx) = arbeitsbereich("einfuegen");
    let m = fall(&mut ws, &ctx, "verbund");
    let id: u64 = zahl_nach(&m, "verbund-eingefuegt").parse().unwrap();
    assert_eq!(schritte(&ws), 1, "genau ein Schritt");
    let doc = &ws.active_tab().state.document;
    let body = doc.plugin_body(FeatureId(id)).expect("Verbund-Körper");
    assert!(matches!(body.recipe, PluginRecipe::Compound(_)));
    assert_eq!(&*body.params, b"verbund");
    assert_eq!(ws.active_tab().state.bodies.len(), 1, "in der Ansicht");
    // Block 40 × 40 × 20 minus Tasche 30 × 30 × 15.
    let m = fall(&mut ws, &ctx, "verbund-volumen");
    let v: f64 = zahl_nach(&m, "verbund-volumen").parse().unwrap();
    assert!((v - 18_500.0).abs() < 1e-3, "{v}");
}

#[test]
fn bearbeiten_ersetzt_per_replace_compound() {
    let (mut ws, ctx) = arbeitsbereich("ersetzen");
    let id = verbund_einfuegen(&mut ws, &ctx);
    planora_app::browser::edit(&mut ws.active_tab_mut().state, FeatureId(id));
    planora_app::plugin_bodies::deliver_edits(&mut ws);
    let m = bild_meldungen(&mut ws, &ctx);
    assert!(m.contains(&format!("bearbeiten {id} 7")), "{m:?}");
    assert_eq!(zahl_nach(&m, "verbund-ersetzt"), id.to_string(), "{m:?}");
    // Dasselbe Feature, neuer Stand als eigener Schritt.
    assert_eq!(schritte(&ws), 2);
    assert_eq!(ws.active_tab().state.document.plugin_bodies().len(), 1);
    // Block 50 × 50 × 20 minus Tasche 40 × 40 × 15.
    let m = fall(&mut ws, &ctx, "verbund-volumen");
    let v: f64 = zahl_nach(&m, "verbund-volumen").parse().unwrap();
    assert!((v - 26_000.0).abs() < 1e-3, "{v}");
}

#[test]
fn fehler_der_anleitung_mit_kennung_und_schritt() {
    let (mut ws, ctx) = arbeitsbereich("fehler");
    let faelle = [
        (
            "verbund-doppelt",
            "invalid-recipe: Schritt 2 (block): Der Schlüssel kommt im Körper schon vor.",
        ),
        (
            "verbund-verjuengung",
            "invalid-recipe: Schritt 1 (spitze): Verjüngung zu groß",
        ),
        (
            "verbund-keine-kante",
            "invalid-recipe: Schritt 3 (rund): keine Kante gefunden",
        ),
    ];
    for (name, text) in faelle {
        let m = fall(&mut ws, &ctx, name);
        assert!(m.iter().any(|t| t.contains(text)), "{name}: {m:?}");
        nichts_uebrig(&ws, 0);
    }
}

#[test]
fn zu_viele_schritte_lehnt_der_host_vor_dem_bau_ab() {
    let (mut ws, ctx) = arbeitsbereich("zu-viele");
    let m = fall(&mut ws, &ctx, "verbund-zu-viele");
    // Ohne „Schritt n“: die Grenze gilt für die ganze Anleitung.
    assert!(
        m.iter()
            .any(|t| t.contains("invalid-recipe: Die Anleitung hat mehr als 10000 Schritte.")),
        "{m:?}"
    );
    nichts_uebrig(&ws, 0);
}

/// Task 13: Die Abbruchmarke des Verbund-Baus fällt, sobald Schritt 1 gebaut ist (der Aufruf
/// läuft in diesem Thread). Das Plug-in erhält `cancelled: …`, im Dokument bleibt nichts.
#[test]
fn abbruch_beim_einfuegen_meldet_cancelled_und_hinterlaesst_nichts() {
    let (mut ws, ctx) = arbeitsbereich("abbruch-einfuegen");
    let m = {
        let _hook = planora_compound::cancel_after_steps_for_tests(1);
        fall(&mut ws, &ctx, "verbund")
    };
    assert!(
        m.iter()
            .any(|t| t.starts_with("cancelled: Schritt 2 (tasche): ")),
        "{m:?}"
    );
    nichts_uebrig(&ws, 0);
    assert!(
        !ws.plugins.document.build_cancel().load(Ordering::Relaxed),
        "die Marke gilt nur für einen Bau"
    );
    // Danach baut derselbe Befehl wieder.
    verbund_einfuegen(&mut ws, &ctx);
    assert_eq!(schritte(&ws), 1);
}

#[test]
fn abbruch_beim_ersetzen_meldet_cancelled_und_hinterlaesst_nichts() {
    let (mut ws, ctx) = arbeitsbereich("abbruch-ersetzen");
    let id = verbund_einfuegen(&mut ws, &ctx);
    let vorher = ws
        .active_tab()
        .state
        .document
        .plugin_body(FeatureId(id))
        .unwrap()
        .clone();
    let m = {
        let _hook = planora_compound::cancel_after_steps_for_tests(1);
        planora_app::browser::edit(&mut ws.active_tab_mut().state, FeatureId(id));
        planora_app::plugin_bodies::deliver_edits(&mut ws);
        bild_meldungen(&mut ws, &ctx)
    };
    assert!(
        m.iter()
            .any(|t| t.starts_with("cancelled: Schritt 2 (tasche): ")),
        "{m:?}"
    );
    assert!(!m.iter().any(|t| t.starts_with("verbund-ersetzt")), "{m:?}");
    assert_eq!(schritte(&ws), 1, "kein neuer Schritt");
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.plugin_body(FeatureId(id)), Some(&vorher));
    let m = fall(&mut ws, &ctx, "verbund-volumen");
    let v: f64 = zahl_nach(&m, "verbund-volumen").parse().unwrap();
    assert!((v - 18_500.0).abs() < 1e-3, "{v}");
}

// ---- Teil 2: Vorbau im Hintergrund (Vorschlag A) ------------------------------------------

/// Ein Bild mit dem Vorbau der Verbund-Körper und den Schritten für Rückgängig, wie in
/// `PlanoraApp::update`.
fn bild_vorbau(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        ws.serve_compound_builds(ui.ctx());
        ws.observe_history(false);
    });
    out.drop_without_applying_deltas();
}

/// Bilder, bis kein Vorbau mehr läuft (höchstens 60 s); `abbrechen` bricht ihn im ersten Bild
/// nach dem Start ab.
fn vorbau_abwarten(ws: &mut Workspace, ctx: &egui::Context, abbrechen: bool) {
    let start = Instant::now();
    bild_vorbau(ws, ctx);
    assert!(ws.active_tab().compound_build_running(), "Vorbau gestartet");
    if abbrechen {
        // Wie Esc mitten im Bau: Der erste Schritt ist fertig, der zweite wird abgebrochen.
        ws.active_tab().cancel_compound_build();
    }
    while ws.active_tab().compound_build_running() {
        assert!(start.elapsed() < Duration::from_secs(60), "Vorbau zu lange");
        std::thread::sleep(Duration::from_millis(5));
        bild_vorbau(ws, ctx);
    }
    // Ein weiteres Bild: Ein Befehl wird erst nach dem Vorbau ein Schritt.
    bild_vorbau(ws, ctx);
}

fn status(ws: &Workspace, id: u64) -> FeatureStatus {
    ws.active_tab()
        .state
        .document
        .feature(FeatureId(id))
        .unwrap()
        .status
        .clone()
}

fn abgebrochen() -> FeatureStatus {
    FeatureStatus::Error(planora_feature::FeatureError::Cancelled.to_string())
}

#[test]
fn wiederholen_baut_den_verbund_im_hintergrund() {
    let (mut ws, ctx) = arbeitsbereich("vorbau-wiederholen");
    let id = verbund_einfuegen(&mut ws, &ctx);
    ws.active_tab_mut().undo().unwrap();
    // Wiederholen: Der Verbund fehlt im aktuellen Stand, er muss gebaut werden. Das Dokument
    // rechnet bis davor und wartet auf den Vorbau.
    ws.active_tab_mut().redo().unwrap();
    assert_eq!(status(&ws, id), FeatureStatus::NotComputed);
    assert!(ws.active_tab().state.bodies.is_empty());
    vorbau_abwarten(&mut ws, &ctx, false);
    assert_eq!(status(&ws, id), FeatureStatus::Ok);
    assert_eq!(ws.active_tab().state.bodies.len(), 1, "in der Ansicht");
    assert_eq!(schritte(&ws), 1, "Wiederholen ist kein neuer Schritt");
    let m = fall(&mut ws, &ctx, "verbund-volumen");
    let v: f64 = zahl_nach(&m, "verbund-volumen").parse().unwrap();
    assert!((v - 18_500.0).abs() < 1e-3, "{v}");
}

#[test]
fn abbruch_beim_wiederholen_laesst_das_dokument_gueltig() {
    let (mut ws, ctx) = arbeitsbereich("vorbau-abbruch");
    let id = verbund_einfuegen(&mut ws, &ctx);
    ws.active_tab_mut().undo().unwrap();
    ws.active_tab_mut().redo().unwrap();
    vorbau_abwarten(&mut ws, &ctx, true);
    assert_eq!(status(&ws, id), abgebrochen());
    assert!(
        ws.active_tab().state.bodies.is_empty(),
        "kein halber Körper"
    );
    assert_eq!(schritte(&ws), 1, "Wiederholen bleibt, kein neuer Schritt");
    ws.active_tab().state.document.check_invariants().unwrap();
}

#[test]
fn abbruch_eines_befehls_nimmt_ihn_zurueck() {
    let (mut ws, ctx) = arbeitsbereich("vorbau-befehl");
    let id = verbund_einfuegen(&mut ws, &ctx);
    // Unterdrücken ist ein Schritt; danach braucht das Aufheben einen Neubau.
    ws.active_tab_mut()
        .state
        .document
        .set_suppressed(FeatureId(id), true)
        .unwrap();
    bild_vorbau(&mut ws, &ctx);
    assert_eq!(schritte(&ws), 2);
    // Der Befehl „Unterdrückung aufheben“ löst den Bau aus; abgebrochen bleibt nichts von ihm.
    ws.active_tab_mut()
        .state
        .document
        .set_suppressed(FeatureId(id), false)
        .unwrap();
    vorbau_abwarten(&mut ws, &ctx, true);
    assert_eq!(
        schritte(&ws),
        2,
        "kein Schritt für den abgebrochenen Befehl"
    );
    assert_eq!(
        status(&ws, id),
        FeatureStatus::Suppressed,
        "wie vor dem Befehl"
    );
    // Derselbe Befehl ohne Abbruch: ein Schritt, der Körper steht.
    ws.active_tab_mut()
        .state
        .document
        .set_suppressed(FeatureId(id), false)
        .unwrap();
    vorbau_abwarten(&mut ws, &ctx, false);
    assert_eq!(schritte(&ws), 3, "genau ein Schritt");
    assert_eq!(status(&ws, id), FeatureStatus::Ok);
    assert_eq!(ws.active_tab().state.bodies.len(), 1);
}

/// Ein Bild des ganzen Programms ([`PlanoraApp::ui`]) mit `events`.
fn app_bild(app: &mut planora_app::app::PlanoraApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        events,
        ..Default::default()
    };
    let mut f = eframe::Frame::_new_kittest();
    let out = ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut f));
    out.drop_without_applying_deltas();
}

fn taste(key: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }]
}

/// Task 13, I2: Solange ein Verbund im Hintergrund entsteht, ändert nichts das Dokument:
/// Tastenkürzel wirken nicht, abgedockte Fenster sind gesperrt, Plug-ins können nicht schreiben.
/// Esc im Fortschrittsfenster bleibt bedienbar und hebt die Sperre auf.
#[test]
fn waehrend_des_baus_ist_die_bedienung_gesperrt() {
    let (mut ws, ctx) = arbeitsbereich("vorbau-sperre");
    // Der erste Verbund steht fertig in der Ansicht (Ziel für „Alles wählen“ und „Löschen“),
    // der zweite muss nach dem Wiederholen gebaut werden.
    let erster = verbund_einfuegen(&mut ws, &ctx);
    let id = verbund_einfuegen(&mut ws, &ctx);
    ws.active_tab_mut().undo().unwrap();
    ws.active_tab_mut().redo().unwrap();
    // Jeder Schritt dauert künstlich 30 s (bis zum Abbruch): Der Bau läuft sicher weiter.
    let _lang = planora_compound::delay_steps_for_tests(Duration::from_secs(30));
    let mut app = planora_app::app::PlanoraApp::for_tests(ws);
    app_bild(&mut app, &ctx, vec![]);
    app_bild(&mut app, &ctx, vec![]);
    assert!(app.ws().compound_build_running(), "Bau läuft");
    assert_eq!(status(app.ws(), erster), FeatureStatus::Ok);
    assert_eq!(
        app.ws().active_tab().state.bodies.len(),
        1,
        "der erste ist sichtbar"
    );
    assert!(app.input_locked());
    assert!(planora_app::detach::document_locked(&ctx));
    let vorher = app.ws().active_tab().history().undo_len();
    let bearbeitet = app.ws().active_tab().state.document.edit_count();
    // Tastenkürzel ändern nichts: Rückgängig, „Sichtbarkeit“ (V) und „Löschen“ am gewählten
    // ersten Körper.
    {
        let st = &mut app.ws_mut().active_tab_mut().state;
        st.selected_body = Some(0);
        st.selected_bodies = vec![0];
    }
    app_bild(
        &mut app,
        &ctx,
        taste(egui::Key::Z, egui::Modifiers::COMMAND),
    );
    app_bild(&mut app, &ctx, taste(egui::Key::V, egui::Modifiers::NONE));
    app_bild(
        &mut app,
        &ctx,
        taste(egui::Key::Delete, egui::Modifiers::NONE),
    );
    // Ein Plug-in kann keinen Schritt öffnen.
    let m = fall(app.ws_mut(), &ctx, "verbund");
    assert!(
        m.iter()
            .any(|t| t.contains("Verbund-Körper werden noch berechnet")),
        "{m:?}"
    );
    assert!(app.ws().compound_build_running(), "Bau läuft noch");
    assert_eq!(app.ws().active_tab().history().undo_len(), vorher);
    assert_eq!(
        app.ws().active_tab().state.document.edit_count(),
        bearbeitet,
        "Dokument unverändert"
    );
    // Esc im Fortschrittsfenster bricht ab; danach ist die Bedienung frei.
    app_bild(
        &mut app,
        &ctx,
        taste(egui::Key::Escape, egui::Modifiers::NONE),
    );
    let start = Instant::now();
    while app.ws().compound_build_running() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "Abbruch zu langsam"
        );
        std::thread::sleep(Duration::from_millis(5));
        app_bild(&mut app, &ctx, vec![]);
    }
    app_bild(&mut app, &ctx, vec![]);
    assert!(!app.input_locked());
    assert!(!planora_app::detach::document_locked(&ctx));
    assert_eq!(status(app.ws(), id), abgebrochen());
    assert_eq!(status(app.ws(), erster), FeatureStatus::Ok);
    assert_eq!(app.ws().active_tab().history().undo_len(), vorher);
}

/// Task 13, I3: Ein abgebrochener Befehl lässt das Dokument genau wie vorher, auch einen fertigen
/// Verbund hinter dem, der gebaut werden musste.
#[test]
fn abbruch_eines_befehls_laesst_den_hinteren_verbund_unberuehrt() {
    let (mut ws, ctx) = arbeitsbereich("vorbau-zwei");
    let vorne = verbund_einfuegen(&mut ws, &ctx);
    let hinten = verbund_einfuegen(&mut ws, &ctx);
    ws.active_tab_mut()
        .state
        .document
        .set_suppressed(FeatureId(vorne), true)
        .unwrap();
    ws.active_tab_mut().state.refresh();
    bild_vorbau(&mut ws, &ctx);
    let schritte_vorher = schritte(&ws);
    assert_eq!(ws.active_tab().state.bodies.len(), 1, "nur der hintere");
    // „Unterdrückung aufheben“ muss den vorderen bauen; Abbruch nimmt den Befehl zurück.
    ws.active_tab_mut()
        .state
        .document
        .set_suppressed(FeatureId(vorne), false)
        .unwrap();
    vorbau_abwarten(&mut ws, &ctx, true);
    assert_eq!(schritte(&ws), schritte_vorher, "kein Schritt");
    assert_eq!(status(&ws, vorne), FeatureStatus::Suppressed);
    assert_eq!(
        status(&ws, hinten),
        FeatureStatus::Ok,
        "der hintere bleibt fertig"
    );
    assert_eq!(
        ws.active_tab().state.bodies.len(),
        1,
        "der hintere ist zu sehen"
    );
    assert!(!ws.active_tab().compound_build_running(), "kein neuer Bau");
    ws.active_tab().state.document.check_invariants().unwrap();
}
