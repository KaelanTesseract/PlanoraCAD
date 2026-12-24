//! Zeitleiste wie Fusion, Task 5: Bearbeiten mit vorübergehendem Markersprung (Spec §4.10).
//! Beim Öffnen eines Schritts (Leiste, Baum) merkt sich die Bearbeitung den Marker `m0` und setzt
//! ihn hinter den Schritt; Bestätigen ist genau ein Rückgängig-Schritt, dessen Bilder beide `m0`
//! tragen, Abbrechen hinterlässt nichts. Während der Bearbeitung ist die Leiste gesperrt und kein
//! fremdes Plug-in schreibt; Speichern schreibt `m0`.
//!
//! Das Test-Plug-in `test-faelle` wird in Temp-Fundorte installiert, mit `model-write` erlaubt;
//! Konfiguration und Projekte liegen in Temp (nie in AppData).

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use planora_app::browser;
use planora_app::history_bar;
use planora_app::insert::canvas_dialog::CanvasDialog;
use planora_app::plane_dialog::PlaneClick;
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::state::*;
use planora_app::workspace::{SaveOutcome, Workspace};
use planora_app::{fonts, theme};
use planora_feature::{FeatureId, FeatureKind, FeatureStatus, SketchPlane};
use planora_math::{DVec2, DVec3};
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::{CommandContext, DialogEvent};
use planora_plugin_host::{EntryState, HostEvent};
use planora_project::config::Config;
use planora_project::library::Library;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SIZE: Vec2 = vec2(1920.0, 1080.0);

/// Vier Quader im Tab eines Arbeitsbereichs ohne Bibliothek, Marker am Ende, alles beobachtet.
fn four_boxes() -> (Workspace, [FeatureId; 4]) {
    let mut ws = Workspace::new(None, Config::default());
    let ids = four_boxes_in(&mut ws);
    (ws, ids)
}

/// Legt vier Quader im aktiven Tab an (je ein Schritt) und liefert ihre Kennungen.
fn four_boxes_in(ws: &mut Workspace) -> [FeatureId; 4] {
    let mut ids = [FeatureId(0); 4];
    for (i, id) in ids.iter_mut().enumerate() {
        let s = &mut ws.active_tab_mut().state;
        *id = s.create_box(DVec3::splat(10.0 + i as f64)).unwrap();
        ws.observe_history(false);
    }
    ids
}

fn marker(ws: &Workspace) -> usize {
    ws.active_tab().state.document.marker()
}

fn undo_len(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Das Fenster schließt ohne OK (Abbrechen, Esc, Schließkreuz) und das Bild endet.
fn cancel_dialog(ws: &mut Workspace) {
    ws.active_tab_mut().feature_dialog = None;
    ws.observe_history(false);
}

// ---- Dialog „Bearbeiten“ ------------------------------------------------------------------------

#[test]
fn doppelklick_auf_fruehen_schritt_setzt_marker_dahinter() {
    let (mut ws, ids) = four_boxes();
    assert_eq!(marker(&ws), 4);
    history_bar::open_step(&mut ws, ids[1]);
    let s = &ws.active_tab().state;
    assert!(ws.active_tab().feature_dialog.is_some(), "Dialog offen");
    assert_eq!(s.document.marker(), 2, "Marker hinter dem Schritt");
    assert_eq!(s.edit_marker.as_ref().unwrap().m0, 4);
    assert_eq!(s.edit_marker.as_ref().unwrap().step, ids[1]);
    assert_eq!(s.snapshot().marker, 4, "das Bild trägt m0");
    // Der Sprung ist kein Rückgängig-Schritt.
    let n0 = undo_len(&ws);
    ws.observe_history(false);
    assert_eq!(undo_len(&ws), n0, "Öffnen ist kein Schritt");
    assert!(
        ws.active_tab().state.edit_marker.is_some(),
        "Dialog noch offen"
    );
}

#[test]
fn ok_uebernimmt_und_kehrt_zurueck_ein_rueckgaengig_schritt() {
    let (mut ws, ids) = four_boxes();
    let n0 = undo_len(&ws);
    history_bar::open_step(&mut ws, ids[1]);
    ws.observe_history(false);
    let tab = ws.active_tab_mut();
    let mut dialog = tab.feature_dialog.take().expect("Dialog des Quaders");
    dialog.set_box_size(DVec3::splat(33.0));
    dialog.apply(&mut tab.state).unwrap();
    ws.observe_history(false);
    let tab = ws.active_tab();
    assert_eq!(tab.state.document.marker(), 4, "zurück auf m0");
    assert!(tab.state.edit_marker.is_none());
    assert_eq!(undo_len(&ws), n0 + 1, "genau ein Schritt");
    let before = tab.history().peek_undo().unwrap();
    assert_eq!(before.marker, 4, "Bild vorher trägt m0");
    assert_eq!(tab.history().current().marker, 4, "Bild nachher trägt m0");
    // Alle Schritte sind wieder berechnet.
    for id in ids {
        let f = tab.state.document.feature(id).unwrap();
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
}

#[test]
fn abbrechen_laesst_inhalt_gleich_ohne_rueckgaengig_eintrag() {
    let (mut ws, ids) = four_boxes();
    let n0 = undo_len(&ws);
    let content = ws.active_tab().state.snapshot();
    history_bar::open_step(&mut ws, ids[0]);
    assert_eq!(marker(&ws), 1);
    ws.observe_history(false);
    cancel_dialog(&mut ws);
    let s = &ws.active_tab().state;
    assert_eq!(s.document.marker(), 4, "zurück auf m0");
    assert!(s.edit_marker.is_none());
    assert!(s.snapshot().same_content(&content), "Inhalt gleich");
    assert_eq!(undo_len(&ws), n0, "kein Rückgängig-Eintrag");
}

#[test]
fn schritt_hinter_dem_marker_springt_nach_vorn_und_zurueck() {
    let (mut ws, ids) = four_boxes();
    history_bar::move_marker(&mut ws.active_tab_mut().state, 1).unwrap();
    ws.observe_history(false);
    let n0 = undo_len(&ws);
    history_bar::open_step(&mut ws, ids[3]);
    let s = &ws.active_tab().state;
    assert_eq!(s.document.marker(), 4, "nach vorn hinter den Schritt");
    assert_eq!(s.edit_marker.unwrap().m0, 1);
    assert_eq!(s.snapshot().marker, 1);
    cancel_dialog(&mut ws);
    let s = &ws.active_tab().state;
    assert_eq!(s.document.marker(), 1, "zurück auf m0");
    for id in &ids[1..] {
        assert_eq!(
            s.document.feature(*id).unwrap().status,
            FeatureStatus::NotComputed,
            "dahinter wieder unberechnet"
        );
    }
    assert_eq!(undo_len(&ws), n0);
}

#[test]
fn schliessen_der_fenster_beendet_die_bearbeitung() {
    // Ruling F1: Parameteränderung und `close_dialogs` kehren auf m0 zurück.
    let (mut ws, ids) = four_boxes();
    history_bar::open_step(&mut ws, ids[0]);
    assert_eq!(marker(&ws), 1);
    ws.active_tab_mut().after_parameter_change();
    assert!(ws.active_tab().feature_dialog.is_none());
    assert_eq!(marker(&ws), 4, "Parameteränderung: zurück auf m0");
    assert!(ws.active_tab().state.edit_marker.is_none());

    history_bar::open_step(&mut ws, ids[2]);
    assert_eq!(marker(&ws), 3);
    ws.active_tab_mut().close_dialogs();
    assert_eq!(marker(&ws), 4, "close_dialogs: zurück auf m0");
    assert!(ws.active_tab().state.edit_marker.is_none());
}

#[test]
fn rueckgaengig_nimmt_den_marker_des_bilds() {
    // Ruling F1: Nach Rückgängig gilt der Marker des zurückgeholten Bilds, ohne Rückkehr auf m0.
    let (mut ws, ids) = four_boxes();
    // Letzter Schritt: Marker auf 3 (m0 = 3, der Marker des Bilds davor ist 4).
    history_bar::move_marker(&mut ws.active_tab_mut().state, 3).unwrap();
    ws.observe_history(false);
    history_bar::open_step(&mut ws, ids[0]);
    assert_eq!(marker(&ws), 1);
    assert_eq!(ws.active_tab().state.edit_marker.unwrap().m0, 3);
    let tab = ws.active_tab_mut();
    let target = tab.history().peek_undo().unwrap().marker;
    tab.undo().unwrap();
    assert_eq!(target, 4, "Bild vor dem Setzen des Markers");
    assert_eq!(marker(&ws), 4, "Marker des Bilds, nicht m0");
    assert!(ws.active_tab().state.edit_marker.is_none());
    assert!(ws.active_tab().feature_dialog.is_none(), "Fenster zu");
}

#[test]
fn speichern_waehrend_der_bearbeitung_schreibt_m0() {
    let root = common::temp_root("planora-timeline-edit-save");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root("planora-timeline-edit-save-cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    let project = ws.library.as_ref().unwrap().create_project("P").unwrap();
    let ids = four_boxes_in(&mut ws);
    ws.save_as(&project, "Teil", "Anfang").unwrap();
    history_bar::open_step(&mut ws, ids[1]);
    assert_eq!(marker(&ws), 2);
    // Eine Änderung während der Bearbeitung, damit eine neue Version entsteht.
    ws.active_tab_mut()
        .state
        .rename_feature(ids[3], "Deckel")
        .unwrap();
    let n = match ws.save_active("Bearbeitung", None).unwrap() {
        SaveOutcome::Saved(n) => n,
        _ => panic!("gespeichert"),
    };
    let tab = ws.active_tab();
    let saved = tab.store.as_ref().unwrap().load_version(n).unwrap();
    assert_eq!(saved.marker, 4, "gespeichert wird m0");
    assert_eq!(
        tab.state.document.marker(),
        2,
        "die Bearbeitung läuft weiter"
    );
    assert!(tab.feature_dialog.is_some());
}

#[test]
fn rueckkehr_auf_m0_bleibt_in_der_liste() {
    // Eingefügt vor m0 (das darf nur noch der Besitzer eines Plug-in-Körpers, siehe
    // `insert_place`): zählt mit, der neue Schritt ist danach aktiv.
    let mut s = AppState::new();
    let ids: Vec<FeatureId> = (0..4)
        .map(|i| s.create_box(DVec3::splat(10.0 + i as f64)).unwrap())
        .collect();
    s.begin_edit_marker(ids[1]).unwrap();
    assert_eq!(s.document.marker(), 2);
    let kind = FeatureKind::Box {
        size: DVec3::splat(5.0),
        origin: DVec3::ZERO,
    };
    let new = s.document.add_feature("Zusatz", kind).unwrap();
    s.refresh();
    assert_eq!(
        s.document.index_of(new),
        Some(2),
        "am vorübergehenden Marker"
    );
    assert_eq!(s.snapshot().marker, 5, "Bild zählt den neuen Schritt mit");
    s.end_edit_marker();
    assert_eq!(s.document.marker(), 5);
    assert_eq!(s.document.feature(new).unwrap().status, FeatureStatus::Ok);

    // Gelöscht während der Bearbeitung: höchstens die Länge der Liste, keine Panik.
    s.begin_edit_marker(ids[0]).unwrap();
    assert_eq!(s.edit_marker.unwrap().m0, 5);
    s.delete_feature(ids[3]).unwrap();
    s.delete_feature(ids[2]).unwrap();
    s.end_edit_marker();
    assert_eq!(s.document.marker(), s.document.features().len());
    assert_eq!(s.document.marker(), 3);

    // Ein zweites Öffnen behält das erste m0.
    s.document.set_marker(1).unwrap();
    s.refresh();
    s.begin_edit_marker(ids[1]).unwrap();
    s.begin_edit_marker(new).unwrap();
    assert_eq!(s.edit_marker.unwrap().m0, 1);
    assert_eq!(s.edit_marker.unwrap().step, new);
    s.end_edit_marker();
    assert_eq!(s.document.marker(), 1);
}

// ---- Skizze -------------------------------------------------------------------------------------

#[test]
fn skizze_oeffnen_und_fertig_stellen_ebenso() {
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.extrude_sketch(sk, 0, 2.0).unwrap();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(11.0)).unwrap();
    ws.observe_history(false);
    assert_eq!(marker(&ws), 4);
    let n0 = undo_len(&ws);

    // Öffnen und ohne Änderung fertig stellen: nichts bleibt.
    history_bar::open_step(&mut ws, sk);
    assert_eq!(ws.active_tab().state.open_sketch_id(), Some(sk));
    assert_eq!(marker(&ws), 1, "Marker hinter der Skizze");
    ws.observe_history(false);
    ws.active_tab_mut().state.close_sketch();
    ws.observe_history(false);
    assert_eq!(marker(&ws), 4, "zurück auf m0");
    assert!(ws.active_tab().state.edit_marker.is_none());
    assert_eq!(undo_len(&ws), n0, "kein Schritt ohne Änderung");

    // Mit Änderung: genau ein Schritt, beide Bilder tragen m0.
    history_bar::open_step(&mut ws, sk);
    assert_eq!(marker(&ws), 1);
    ws.active_tab_mut()
        .state
        .session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(20.0, 0.0), DVec2::new(25.0, 10.0))
        .unwrap();
    ws.observe_history(false);
    ws.active_tab_mut().state.close_sketch();
    ws.observe_history(false);
    assert_eq!(marker(&ws), 4);
    assert_eq!(undo_len(&ws), n0 + 1, "ein Schritt");
    let tab = ws.active_tab();
    assert_eq!(tab.history().peek_undo().unwrap().marker, 4);
    assert_eq!(tab.history().current().marker, 4);
}

// ---- Leiste -------------------------------------------------------------------------------------

/// Ein Bild der Leiste mit anschließender Beobachtung, wie in `PlanoraApp`.
fn bar_frame(ctx: &egui::Context, ws: &mut Workspace, time: f64, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| {
        history_bar::show(ui.ctx(), &mut ws.active_tab_mut().state)
    });
    out.drop_without_applying_deltas();
    ws.observe_history(history_bar::is_playing(ctx));
}

fn click_bar_button(ctx: &egui::Context, ws: &mut Workspace, time: &mut f64, label: &str) {
    let rect = history_bar::bar_rects(ctx)
        .buttons
        .iter()
        .find(|b| b.0 == label)
        .unwrap_or_else(|| panic!("Knopf {label}"))
        .1;
    let p = rect.center();
    for pressed in [true, false] {
        *time += 0.1;
        let ev = vec![
            Event::PointerMoved(p),
            Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ];
        bar_frame(ctx, ws, *time, ev);
    }
}

#[test]
fn leiste_ist_waehrend_der_bearbeitung_gesperrt() {
    planora_i18n::set_global(planora_i18n::german());
    let (mut ws, ids) = four_boxes();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let mut time = 0.0;
    bar_frame(&ctx, &mut ws, time, vec![]);
    history_bar::open_step(&mut ws, ids[1]);
    assert_eq!(marker(&ws), 2);
    bar_frame(&ctx, &mut ws, time, vec![]);
    // Kein Abspielen …
    for label in ["Abspielen", "Zum Anfang", "Zum Ende"] {
        click_bar_button(&ctx, &mut ws, &mut time, label);
        for _ in 0..5 {
            time += 0.1;
            bar_frame(&ctx, &mut ws, time, vec![]);
        }
        assert!(!history_bar::is_playing(&ctx), "kein Abspielen ({label})");
        assert_eq!(marker(&ws), 2, "Marker bleibt ({label})");
    }
    // … und kein Setzen des Markers über das Modell (Ziehen, Pfeiltasten, „Zum Ende“).
    let s = &mut ws.active_tab_mut().state;
    assert!(history_bar::move_marker(s, 0).is_err());
    assert!(history_bar::to_end(s).is_err());
    assert!(browser::roll_to_end(s).is_err());
    assert_eq!(s.document.marker(), 2);
    assert!(s.edit_marker.is_some(), "Bearbeitung läuft weiter");
    // Nach dem Abbrechen geht die Leiste wieder.
    cancel_dialog(&mut ws);
    assert!(history_bar::move_marker(&mut ws.active_tab_mut().state, 1).is_ok());
}

// ---- Leinwand und Plug-in-Körper ----------------------------------------------------------------

/// PNG `w` × `h`, deckend rot.
fn png(w: u32, h: u32) -> Vec<u8> {
    let data: Vec<u8> = (0..w * h).flat_map(|_| [200, 30, 30, 255]).collect();
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().unwrap();
        wr.write_image_data(&data).unwrap();
    }
    out
}

/// Fügt eine Leinwand auf XY ein (über das Fenster „Leinwand“, wie der Nutzer).
fn insert_canvas(state: &mut AppState, dir: &Path) -> FeatureId {
    let path = dir.join("bild.png");
    std::fs::write(&path, png(8, 4)).unwrap();
    let mut d = CanvasDialog::new(dir.to_path_buf(), state);
    d.load(path);
    d.tick(true);
    assert!(d.loaded.is_some(), "gelesen: {:?}", d.error_text());
    d.target
        .take_click(state, PlaneClick::Standard(StandardPlane::XY));
    d.insert(state).unwrap()
}

/// Leinwand vorn, drei Quader dahinter; bearbeiten mit OK und mit Abbrechen.
fn canvas_case() {
    let dir = common::temp_root("planora-timeline-edit-canvas");
    std::fs::create_dir_all(&dir).unwrap();
    let mut ws = Workspace::new(None, Config::default());
    let c = insert_canvas(&mut ws.active_tab_mut().state, &dir);
    ws.observe_history(false);
    for i in 0..3 {
        let s = &mut ws.active_tab_mut().state;
        s.create_box(DVec3::splat(10.0 + i as f64)).unwrap();
        ws.observe_history(false);
    }
    assert_eq!(marker(&ws), 4);
    let n0 = undo_len(&ws);

    // Abbrechen.
    history_bar::open_step(&mut ws, c);
    assert!(
        ws.active_tab().canvas_dialog.is_some(),
        "Fenster „Leinwand“"
    );
    assert_eq!(marker(&ws), 1, "Marker hinter der Leinwand");
    ws.observe_history(false);
    ws.active_tab_mut().close_dialogs();
    ws.observe_history(false);
    assert_eq!(marker(&ws), 4);
    assert_eq!(undo_len(&ws), n0, "Abbrechen: kein Schritt");

    // OK mit Änderung.
    history_bar::open_step(&mut ws, c);
    assert_eq!(marker(&ws), 1);
    let tab = ws.active_tab_mut();
    let mut d = tab.canvas_dialog.take().unwrap();
    d.opacity = 20;
    d.insert(&mut tab.state).unwrap();
    CanvasDialog::finish(&mut tab.state);
    ws.observe_history(false);
    assert_eq!(marker(&ws), 4, "OK: zurück auf m0");
    assert_eq!(undo_len(&ws), n0 + 1, "OK: ein Schritt");
    let tab = ws.active_tab();
    assert_eq!(tab.history().peek_undo().unwrap().marker, 4);
    assert_eq!(tab.history().current().marker, 4);
}

const FAELLE: &str = "planora.test-faelle";

/// Arbeitsbereich mit laufendem `test-faelle` (`model-write` erlaubt) und den echten Diensten.
fn plugin_ws(name: &str) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-timeline-edit-{name}"));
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
    let rechte =
        std::collections::BTreeMap::from([("model-write".to_string(), "allowed".to_string())]);
    let mut config = Config::default();
    config.plugins.insert(
        FAELLE.to_string(),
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
    loop {
        frame(&mut ws, &ctx);
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        if !busy {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        ws.plugins
            .host
            .entries()
            .iter()
            .any(|e| e.id == FAELLE && e.state == EntryState::Running),
        "test-faelle läuft"
    );
    let _ = messages(&mut ws, &ctx);
    (ws, ctx)
}

/// Ein Bild der Plug-ins ([`plugins::show`]) mit anschließender Beobachtung des Verlaufs.
fn frame(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
    ws.observe_history(false);
}

/// Die wartenden Meldungen der Plug-ins, ein Bild und die Statuszeile.
fn messages(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    let take = |ws: &mut Workspace| -> Vec<String> {
        ws.plugins
            .host
            .poll()
            .into_iter()
            .filter_map(|e| match e {
                HostEvent::Message { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    };
    let mut seen = take(ws);
    ws.active_tab_mut().state.message = None;
    frame(ws, ctx);
    seen.extend(ws.active_tab().state.message.clone());
    seen.extend(take(ws));
    seen
}

/// Ein Körper-Fall von `test-faelle` (Befehl `koerper`, Ziel = Kennung · 100 + Fall).
fn case(ws: &mut Workspace, ctx: &egui::Context, n: u64) -> Vec<String> {
    plugin_document::run_command_in(
        ws,
        FAELLE,
        "koerper",
        CommandContext {
            workspace: None,
            target: Some(n),
        },
    );
    messages(ws, ctx)
}

const EINFUEGEN: u64 = 5;
const DIALOG: u64 = 23;

/// Die Kennung aus der Meldung „koerper <id> …“.
fn body_id(m: &[String]) -> FeatureId {
    let line = m
        .iter()
        .find_map(|m| m.strip_prefix("koerper "))
        .unwrap_or_else(|| panic!("keine Meldung „koerper …“: {m:?}"));
    FeatureId(line.split_whitespace().next().unwrap().parse().unwrap())
}

/// Plug-in-Körper vorn (Fall `koerper-dialog`), zwei Quader dahinter; alles beobachtet.
fn plugin_body_first(ws: &mut Workspace, ctx: &egui::Context) -> FeatureId {
    let id = body_id(&case(ws, ctx, DIALOG));
    for i in 0..2 {
        let s = &mut ws.active_tab_mut().state;
        s.create_box(DVec3::splat(10.0 + i as f64)).unwrap();
        ws.observe_history(false);
    }
    assert_eq!(marker(ws), 3);
    id
}

/// „Bearbeiten“ des Plug-in-Körpers wie ein Doppelklick: Wunsch, Zustellen, ein Bild. Der Dialog
/// des Plug-ins ist danach offen.
fn edit_plugin_body(ws: &mut Workspace, ctx: &egui::Context, id: FeatureId) {
    browser::edit(&mut ws.active_tab_mut().state, id);
    assert_eq!(marker(ws), 1, "Marker hinter dem Plug-in-Körper");
    planora_app::plugin_bodies::deliver_edits(ws);
    frame(ws, ctx);
    assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog des Plug-ins offen");
    assert_eq!(marker(ws), 1, "offen: der Marker bleibt hinter dem Schritt");
    assert!(ws.active_tab().state.edit_marker.is_some());
}

/// Knopf im Dialog des Plug-ins, wie die Oberfläche ihn weitergibt.
fn plugin_dialog_button(ws: &mut Workspace, ev: DialogEvent) {
    ws.plugins.dialogs.retain(|d| d.plugin != FAELLE);
    ws.plugins.host.dialog_event(FAELLE, "bearbeiten", ev);
}

fn plugin_case() {
    let (mut ws, ctx) = plugin_ws("koerper");
    let id = plugin_body_first(&mut ws, &ctx);
    let n0 = undo_len(&ws);

    // Abbrechen im Dialog des Plug-ins.
    edit_plugin_body(&mut ws, &ctx, id);
    plugin_dialog_button(&mut ws, DialogEvent::Cancel);
    let m = messages(&mut ws, &ctx);
    assert!(m.contains(&"abgebrochen".to_string()), "{m:?}");
    assert_eq!(marker(&ws), 3, "Abbrechen: zurück auf m0");
    assert!(ws.active_tab().state.edit_marker.is_none());
    assert_eq!(undo_len(&ws), n0, "Abbrechen: kein Schritt");

    // OK: das Plug-in ersetzt seinen Körper.
    edit_plugin_body(&mut ws, &ctx, id);
    plugin_dialog_button(&mut ws, DialogEvent::Ok(vec![]));
    let m = messages(&mut ws, &ctx);
    assert!(m.contains(&"bearbeitet".to_string()), "{m:?}");
    assert_eq!(marker(&ws), 3, "OK: zurück auf m0");
    assert!(ws.active_tab().state.edit_marker.is_none());
    assert_eq!(undo_len(&ws), n0 + 1, "OK: ein Schritt");
    let tab = ws.active_tab();
    assert_eq!(tab.undo_label().as_deref(), Some("Deckel bearbeiten"));
    assert_eq!(tab.history().peek_undo().unwrap().marker, 3);
    assert_eq!(tab.history().current().marker, 3);
}

#[test]
fn leinwand_und_plugin_koerper_ebenso() {
    canvas_case();
    plugin_case();
}

#[test]
fn fremdes_plugin_schreibt_nicht_waehrend_der_bearbeitung() {
    // Ruling F3: Während ein Schritt bearbeitet wird, fügt kein anderes Plug-in ein.
    let (mut ws, ctx) = plugin_ws("fremd");
    let ids = four_boxes_in(&mut ws);
    history_bar::open_step(&mut ws, ids[0]);
    assert_eq!(marker(&ws), 1);
    let m = case(&mut ws, &ctx, EINFUEGEN);
    assert_eq!(
        ws.active_tab().state.document.features().len(),
        4,
        "nichts eingefügt: {m:?}"
    );
    assert!(
        m.iter().any(|t| t.contains("bearbeitet wird")),
        "Grund genannt: {m:?}"
    );
    assert_eq!(marker(&ws), 1, "die Bearbeitung läuft weiter");
    // Nach dem Ende fügt das Plug-in wieder am Marker ein, nicht mitten in die Liste.
    cancel_dialog(&mut ws);
    assert_eq!(marker(&ws), 4);
    let id = body_id(&case(&mut ws, &ctx, EINFUEGEN));
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.index_of(id), Some(4), "am Ende eingefügt");
}

#[test]
fn strg_z_beendet_zuerst_das_bearbeiten_eines_plugin_koerpers() {
    // Restpunkte-Regel (Entscheidung 4): Strg+Z bricht zuerst Laufendes ab, ohne Verlaufsschritt.
    let (mut ws, ctx) = plugin_ws("strg-z");
    let id = plugin_body_first(&mut ws, &ctx);
    let n0 = undo_len(&ws);
    let content = ws.active_tab().state.snapshot();
    edit_plugin_body(&mut ws, &ctx, id);
    planora_app::commands::run_action(&mut ws, planora_app::keymap::Action::Undo);
    // Der Dialog des Plug-ins schließt, das Plug-in bekommt seinen Abbruch (Fix-Runde 1, I2).
    assert!(ws.plugins.dialogs.is_empty(), "Dialog des Plug-ins zu");
    let m = messages(&mut ws, &ctx);
    assert!(
        m.contains(&"abgebrochen".to_string()),
        "Abbruch ans Plug-in: {m:?}"
    );
    assert_eq!(marker(&ws), 3, "zurück auf m0");
    assert!(ws.active_tab().state.edit_marker.is_none());
    assert_eq!(undo_len(&ws), n0, "kein Verlaufsschritt in diesem Druck");
    assert!(ws.active_tab().state.snapshot().same_content(&content));
    // Der nächste Druck springt im Verlauf.
    planora_app::commands::run_action(&mut ws, planora_app::keymap::Action::Undo);
    assert_eq!(undo_len(&ws), n0 - 1, "jetzt Rückgängig");
}

// ---- Fix-Runde 1 --------------------------------------------------------------------------------

/// Deckfläche des sichtbaren Körpers `i`.
fn top_face(s: &AppState, i: usize) -> planora_kernel::Id<planora_kernel::Face> {
    let solid = &s.bodies[i].solid;
    let top_z = s.bodies[i].bounds.1.z;
    solid
        .faces
        .iter()
        .find(|(id, _)| {
            planora_sketch::plane_of_face(solid, *id)
                .is_some_and(|f| f.z.z > 0.5 && (f.origin.z - top_z).abs() < 1e-9)
        })
        .map(|(id, _)| id)
        .expect("Deckfläche")
}

/// Quader, Skizze auf seiner Deckfläche, zweiter Quader. Der Marker steht hinter dem ersten
/// Quader, und der ist danach höher geworden: Die Skizze dahinter trägt einen veralteten
/// Ebenen-Hinweis, den erst das Nachrechnen ersetzt. Liefert `[quader, skizze, zweiter]`.
fn stale_sketch_behind_marker() -> (Workspace, [FeatureId; 3]) {
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    let b = s.create_box(DVec3::splat(10.0)).unwrap();
    let face = top_face(s, 0);
    let sk = s.new_sketch_on_face(0, face).unwrap();
    s.close_sketch();
    let b2 = s.create_box(DVec3::splat(5.0)).unwrap();
    ws.observe_history(false);
    history_bar::move_marker(&mut ws.active_tab_mut().state, 1).unwrap();
    ws.observe_history(false);
    history_bar::open_step(&mut ws, b);
    let tab = ws.active_tab_mut();
    let mut d = tab.feature_dialog.take().unwrap();
    d.set_box_size(DVec3::new(10.0, 10.0, 20.0));
    d.apply(&mut tab.state).unwrap();
    ws.observe_history(false);
    assert_eq!(marker(&ws), 1);
    assert!(ws.active_tab().state.edit_marker.is_none());
    (ws, [b, sk, b2])
}

#[test]
fn abbrechen_hinter_m0_hinterlaesst_auch_nachgerechnetes_nicht() {
    // Fix-Runde 1, I1: Der Sprung nach vorn rechnet die Skizze nach (neuer Ebenen-Hinweis). Ein
    // Bild bei offenem Dialog macht daraus keinen Schritt, Abbrechen stellt alles wieder her.
    let (mut ws, [_, _, b2]) = stale_sketch_behind_marker();
    ws.active_tab_mut().history_mut().mark_saved();
    assert!(!ws.active_tab().is_dirty());
    let n0 = undo_len(&ws);
    let before = ws.active_tab().state.document.snapshot();
    history_bar::open_step(&mut ws, b2);
    assert_eq!(marker(&ws), 3);
    assert!(
        !ws.active_tab().state.snapshot().same_content(&before),
        "das Nachrechnen hat zurückgeschrieben (sonst prüft der Test nichts)"
    );
    ws.observe_history(false);
    assert_eq!(undo_len(&ws), n0, "kein Schritt bei offenem Dialog");
    cancel_dialog(&mut ws);
    let tab = ws.active_tab();
    assert_eq!(undo_len(&ws), n0, "Abbrechen: kein Schritt");
    assert_eq!(tab.state.document.marker(), 1);
    assert!(
        tab.state.document.snapshot().same_content(&before),
        "Dokument wie vor dem Öffnen"
    );
    assert!(!tab.is_dirty(), "gespeichert bleibt gespeichert");
}

#[test]
fn bestaetigen_hinter_m0_ist_ein_schritt_mit_dem_nachgerechneten() {
    let (mut ws, [_, sk, b2]) = stale_sketch_behind_marker();
    let n0 = undo_len(&ws);
    let hint = |ws: &Workspace| {
        ws.active_tab()
            .state
            .document
            .snapshot()
            .features
            .iter()
            .find(|f| f.id == sk)
            .unwrap()
            .kind
            .clone()
    };
    let stale = hint(&ws);
    history_bar::open_step(&mut ws, b2);
    ws.observe_history(false);
    assert_eq!(undo_len(&ws), n0, "kein Schritt bei offenem Dialog");
    let tab = ws.active_tab_mut();
    let mut d = tab.feature_dialog.take().unwrap();
    d.set_box_size(DVec3::splat(7.0));
    d.apply(&mut tab.state).unwrap();
    ws.observe_history(false);
    let tab = ws.active_tab();
    assert_eq!(undo_len(&ws), n0 + 1, "genau ein Schritt");
    assert_eq!(tab.state.document.marker(), 1);
    assert_eq!(tab.history().current().marker, 1);
    assert_eq!(tab.history().peek_undo().unwrap().marker, 1);
    assert_ne!(hint(&ws), stale, "das Nachgerechnete liegt im Schritt");
    // Rückgängig nimmt beides zurück.
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(hint(&ws), stale);
}

#[test]
fn tab_wechsel_laesst_die_bearbeitung_im_tab() {
    // Minor 1: Dialoge und Sprung liegen je Tab; der Hintergrund-Tab schreibt m0.
    let (mut ws, ids) = four_boxes();
    history_bar::open_step(&mut ws, ids[1]);
    assert_eq!(marker(&ws), 2);
    let other = ws.new_tab();
    ws.activate(other);
    ws.observe_history(false);
    ws.activate(0);
    let tab = ws.active_tab();
    assert!(tab.feature_dialog.is_some(), "Fenster im Tab offen");
    assert_eq!(tab.state.document.marker(), 2, "Sprung steht weiter");
    assert_eq!(tab.state.snapshot().marker, 4, "das Bild trägt m0");
    cancel_dialog(&mut ws);
    assert_eq!(marker(&ws), 4);
}

#[test]
fn messen_bei_offener_skizzenbearbeitung_laesst_den_sprung() {
    // Minor 1: „Messen“ schließt die Fenster (close_dialogs), die Skizze bleibt offen und mit ihr
    // der Sprung; „Skizze fertig stellen“ kehrt zurück.
    let mut ws = Workspace::new(None, Config::default());
    let s = &mut ws.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.close_sketch();
    s.create_box(DVec3::splat(10.0)).unwrap();
    s.create_box(DVec3::splat(11.0)).unwrap();
    ws.observe_history(false);
    history_bar::open_step(&mut ws, sk);
    assert_eq!(marker(&ws), 1);
    planora_app::app::open_measure(&mut ws);
    assert!(ws.active_tab().measure_dialog.is_some(), "Messen offen");
    assert_eq!(ws.active_tab().state.open_sketch_id(), Some(sk));
    assert_eq!(marker(&ws), 1, "Sprung bleibt");
    ws.observe_history(false);
    assert_eq!(marker(&ws), 1);
    ws.active_tab_mut().state.close_sketch();
    ws.observe_history(false);
    assert_eq!(marker(&ws), 3);
}
