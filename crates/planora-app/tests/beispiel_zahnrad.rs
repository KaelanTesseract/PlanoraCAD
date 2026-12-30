//! Plug-ins Etappe 6, Task 13: das mitgelieferte Beispiel `beispiel-zahnrad` (Vertrag 0.6) im
//! Programm. „Zahnrad“ setzt ein Stirnrad als Plug-in-Körper ein (ein Schritt, Ordner
//! „Zahnräder“); Doppelklick öffnet den Dialog mit den gespeicherten Werten und ersetzt; eine
//! Bohrung des Nutzers in einer Seitenwand (und im Deckel) überlebt das Ersetzen; „Abstand prüfen“
//! nennt Abstand und Überschneidung in der Statuszeile und hebt beide Körper hervor; ein
//! Skizzenprofil findet das Plug-in über seine stabile Kennung (`key`) wieder.
//!
//! Das Paket wird in Temp-Fundorte installiert, `model-read` und `model-write` sind dauerhaft
//! erlaubt; die Konfiguration liegt in Temp (nie in AppData). Dialoge bedient der Test direkt über
//! `dialog_event` (wie die Oberfläche).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{
    BodyRef, FeatureId, FeatureKind, FeatureStatus, PluginRecipe, ProfileSel, SketchPlane,
};
use planora_math::{DVec2, DVec3};
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::{CommandContext, DialogEvent, FieldKind, FieldValue, Picked};
use planora_plugin_host::{EntryState, HostServices};
use planora_project::config::Config;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const ZAHNRAD: &str = "planora.beispiel-zahnrad";

/// Arbeitsbereich mit laufendem `beispiel-zahnrad` (beide Rechte dauerhaft erlaubt).
fn arbeitsbereich(name: &str) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-beispiel-zahnrad-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-zahnrad.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    let rechte = std::collections::BTreeMap::from([
        ("model-write".to_string(), "allowed".to_string()),
        ("model-read".to_string(), "allowed".to_string()),
    ]);
    let mut config = Config::default();
    config.plugins.insert(
        ZAHNRAD.to_string(),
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
            .any(|e| e.id == ZAHNRAD && e.state == EntryState::Running),
        "beispiel-zahnrad läuft"
    );
    assert!(ws.plugins.host.granted(ZAHNRAD, Right::ModelWrite));
    assert!(ws.plugins.host.granted(ZAHNRAD, Right::ModelRead));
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

/// Schritte übernehmen, zwei Bilder (Dialoge, Meldungen und Statuszeile kommen beim Programm
/// an); die Texte im Verlauf der Statuszeile.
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

/// Befehl `id` des Plug-ins, dann ein Bild (der Dialog geht auf).
fn befehl(ws: &mut Workspace, ctx: &egui::Context, id: &str) {
    plugin_document::run_command_in(
        ws,
        ZAHNRAD,
        id,
        CommandContext {
            workspace: None,
            target: None,
        },
    );
    bild(ws, ctx);
    bild(ws, ctx);
}

fn zahl(id: &str, x: f64) -> (String, FieldValue) {
    (id.to_string(), FieldValue::Number((x, String::new())))
}

/// Die Werte eines Zahnrad-Dialogs wie beim „OK“ der Oberfläche (Profil nicht gewählt).
fn werte(zaehne: f64, modul: f64, dicke: f64, bohrung: f64) -> Vec<(String, FieldValue)> {
    vec![
        zahl("zaehne", zaehne),
        zahl("modul", modul),
        zahl("dicke", dicke),
        zahl("bohrung", bohrung),
        ("profil".to_string(), FieldValue::Picked(Picked::None)),
    ]
}

/// „OK“ im Dialog `dialog` mit `values`; danach die Meldungen.
fn ok(
    ws: &mut Workspace,
    ctx: &egui::Context,
    dialog: &str,
    values: Vec<(String, FieldValue)>,
) -> Vec<String> {
    ws.plugins
        .dialogs
        .retain(|d| !(d.plugin == ZAHNRAD && d.spec.id == dialog));
    ws.plugins
        .host
        .dialog_event(ZAHNRAD, dialog, DialogEvent::Ok(values));
    meldungen(ws, ctx)
}

/// „Zahnrad“ mit OK: die Kennung des neuen Körpers.
fn zahnrad(ws: &mut Workspace, ctx: &egui::Context, values: Vec<(String, FieldValue)>) -> u64 {
    let vorher: Vec<u64> = koerper(ws);
    befehl(ws, ctx, "zahnrad");
    assert!(
        ws.plugins
            .dialogs
            .iter()
            .any(|d| d.plugin == ZAHNRAD && d.spec.id == "zahnrad"),
        "Zahnrad-Dialog offen"
    );
    let m = ok(ws, ctx, "zahnrad", values);
    let neu: Vec<u64> = koerper(ws)
        .into_iter()
        .filter(|k| !vorher.contains(k))
        .collect();
    assert_eq!(neu.len(), 1, "ein neuer Körper: {m:?}");
    neu[0]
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

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Doppelklick auf den Körper `id`: Bearbeiten über das Plug-in, danach ein Bild.
fn doppelklick(ws: &mut Workspace, ctx: &egui::Context, id: u64) {
    planora_app::browser::edit(&mut ws.active_tab_mut().state, FeatureId(id));
    planora_app::plugin_bodies::deliver_edits(ws);
    bild(ws, ctx);
    bild(ws, ctx);
}

/// Der Zahlenwert des Feldes `feld` im offenen Zahnrad-Dialog.
fn feldwert(ws: &Workspace, feld: &str) -> f64 {
    let d = ws
        .plugins
        .dialogs
        .iter()
        .find(|d| d.plugin == ZAHNRAD && d.spec.id == "zahnrad")
        .expect("Zahnrad-Dialog offen");
    match &d.spec.fields.iter().find(|f| f.id == feld).unwrap().kind {
        FieldKind::Number(n) => n.value,
        k => panic!("{feld}: {k:?}"),
    }
}

/// Ursprung der Ebene des Zahnrads (Mitte des Rads).
fn mitte(ws: &Workspace, id: u64) -> DVec3 {
    match &ws
        .active_tab()
        .state
        .document
        .plugin_body(FeatureId(id))
        .unwrap()
        .recipe
    {
        PluginRecipe::Extrude { frame, .. } => frame.origin,
        r => panic!("Extrusion erwartet: {r:?}"),
    }
}

fn volumen(ws: &Workspace, id: u64) -> f64 {
    planora_app::plugin_bodies::body_info(&ws.active_tab().state.document, FeatureId(id))
        .and_then(|b| b.volume)
        .expect("Volumen")
}

fn alle_ok(ws: &Workspace) -> bool {
    ws.active_tab()
        .state
        .document
        .features()
        .iter()
        .all(|f| f.status == FeatureStatus::Ok)
}

/// Fläche einer Zahnradscheibe (Kontur ohne Bohrung) aus dem Volumen bei Dicke `dicke`.
fn flaeche(ws: &Workspace, id: u64, dicke: f64) -> f64 {
    volumen(ws, id) / dicke
}

#[test]
fn zahnrad_einfuegen_ein_schritt() {
    let (mut ws, ctx) = arbeitsbereich("einfuegen");
    let vorher = schritte(&ws);
    let id = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    assert_eq!(schritte(&ws), vorher + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Zahnrad einfügen")
    );
    let doc = &ws.active_tab().state.document;
    let pb = doc.plugin_body(FeatureId(id)).unwrap();
    assert_eq!(pb.owner, ZAHNRAD);
    assert_eq!(pb.folder.as_deref(), Some("Zahnräder"));
    assert_eq!(pb.note.as_deref(), Some("20 Zähne, Modul 2 mm"));
    assert_eq!(doc.feature(FeatureId(id)).unwrap().name, "Zahnrad");
    assert_eq!(
        doc.feature(FeatureId(id)).unwrap().status,
        FeatureStatus::Ok
    );
    // Teilkreis r 20, Kopfkreis 22, Fußkreis 17,5; Bohrung r 4. Die Scheibe liegt zwischen
    // Fuß- und Kopfkreis, abzüglich der Bohrung.
    let v = volumen(&ws, id);
    let pi = std::f64::consts::PI;
    let bohrung = pi * 16.0 * 10.0;
    assert!(v > pi * 17.5 * 17.5 * 10.0 - bohrung, "{v}");
    assert!(v < pi * 22.0 * 22.0 * 10.0 - bohrung, "{v}");
    // Hülle: Kopfkreis 22 um den Ursprung, 10 dick (z 0 bis 10).
    let info = planora_app::plugin_bodies::body_info(doc, FeatureId(id)).unwrap();
    assert!(
        (info.max.2 - 10.0).abs() < 1e-6 && info.min.2.abs() < 1e-6,
        "{info:?}"
    );
    assert!(info.max.0 > 21.0 && info.max.0 <= 22.0 + 1e-6, "{info:?}");
    assert_eq!(mitte(&ws, id), DVec3::ZERO);
    // Zurück: nichts mehr.
    planora_app::commands::run_action(&mut ws, planora_app::keymap::Action::Undo);
    assert!(koerper(&ws).is_empty());
}

#[test]
fn ungueltige_werte_oeffnen_den_dialog_wieder() {
    let (mut ws, ctx) = arbeitsbereich("ungueltig");
    befehl(&mut ws, &ctx, "zahnrad");
    let vorher = schritte(&ws);
    let m = ok(&mut ws, &ctx, "zahnrad", werte(5.0, 2.0, 10.0, 8.0));
    assert!(
        m.iter().any(|t| t.contains("ganze Zahl von 6 bis 200")),
        "{m:?}"
    );
    bild(&mut ws, &ctx);
    assert_eq!(
        feldwert(&ws, "zaehne"),
        5.0,
        "Dialog wieder offen, Wert bleibt"
    );
    assert_eq!(schritte(&ws), vorher);
    assert!(koerper(&ws).is_empty());
}

#[test]
fn doppelklick_zeigt_gespeicherte_werte_und_ersetzt() {
    let (mut ws, ctx) = arbeitsbereich("bearbeiten");
    let id = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let a10 = flaeche(&ws, id, 10.0);
    let vorher = schritte(&ws);
    doppelklick(&mut ws, &ctx, id);
    assert_eq!(feldwert(&ws, "zaehne"), 20.0);
    assert_eq!(feldwert(&ws, "modul"), 2.0);
    assert_eq!(feldwert(&ws, "dicke"), 10.0);
    assert_eq!(feldwert(&ws, "bohrung"), 8.0);
    // Abbrechen: nichts geändert.
    ws.plugins.dialogs.clear();
    ws.plugins
        .host
        .dialog_event(ZAHNRAD, "zahnrad", DialogEvent::Cancel);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(schritte(&ws), vorher, "Abbrechen hinterlässt nichts");
    // OK mit Dicke 12: derselbe Körper, ein Schritt „Zahnrad bearbeiten“.
    doppelklick(&mut ws, &ctx, id);
    let m = ok(&mut ws, &ctx, "zahnrad", werte(20.0, 2.0, 12.0, 8.0));
    assert_eq!(koerper(&ws), vec![id], "gleiche Kennung: {m:?}");
    assert_eq!(schritte(&ws), vorher + 1);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Zahnrad bearbeiten")
    );
    let a12 = flaeche(&ws, id, 12.0);
    assert!(
        (a10 - a12).abs() < 1e-3 * a10,
        "gleiche Scheibe: {a10} {a12}"
    );
    let info =
        planora_app::plugin_bodies::body_info(&ws.active_tab().state.document, FeatureId(id))
            .unwrap();
    assert!((info.max.2 - 12.0).abs() < 1e-6, "{info:?}");
    // Der nächste Doppelklick zeigt die neuen Werte.
    doppelklick(&mut ws, &ctx, id);
    assert_eq!(feldwert(&ws, "dicke"), 12.0);
}

/// Bohrung des Nutzers in das Zahnrad `id`: Skizze auf der Fläche, für die `waehle(Rolle, Ebene)`
/// gilt, Kreis r `r` um den Weltpunkt `punkt`, 4 mm extrudiert, `tiefe` mm in den Körper
/// geschoben und vom Zahnrad abgezogen. Liefert Skizze und Rolle der Fläche.
fn bohrung_setzen(
    ws: &mut Workspace,
    ctx: &egui::Context,
    id: u64,
    waehle: impl Fn(&str, &planora_math::Frame) -> bool,
    punkt: DVec3,
    r: f64,
    tiefe: f64,
) -> (FeatureId, String) {
    let s = &mut ws.active_tab_mut().state;
    let index = s
        .bodies
        .iter()
        .position(|b| s.document.body_creator(b.source) == FeatureId(id))
        .unwrap();
    let (flaeche, rolle) = {
        let solid = &s.bodies[index].solid;
        solid
            .faces
            .iter()
            .find_map(|(f, face)| {
                let rolle = &face.tag.as_ref()?.role;
                let ebene = planora_sketch::plane_of_face(solid, f)?;
                waehle(rolle, &ebene).then(|| (f, rolle.clone()))
            })
            .expect("Fläche für die Bohrung")
    };
    let skizze = s.new_sketch_on_face(index, flaeche).unwrap();
    s.open_sketch(skizze).unwrap();
    let frame = *s.document.sketch_of(skizze).unwrap().frame();
    let lokal = punkt - frame.origin;
    assert!(
        lokal.dot(frame.z).abs() < 1e-6,
        "Punkt liegt auf der Fläche"
    );
    let sk = s.session_sketch_mut().unwrap().1;
    let c = sk
        .add_point(lokal.dot(frame.x), lokal.dot(frame.y))
        .unwrap();
    sk.add_circle(c, r).unwrap();
    s.close_sketch();
    let e = s
        .add_feature(
            Some("Kreis"),
            FeatureKind::Extrude {
                sketch: skizze,
                profiles: ProfileSel::Index(0),
                height: 4.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let m = s
        .add_feature(
            Some("Werkzeug schieben"),
            FeatureKind::Move {
                body: BodyRef {
                    feature: e,
                    index: 0,
                },
                delta: frame.z * -tiefe,
            },
        )
        .unwrap();
    let a = s
        .bodies
        .iter()
        .position(|b| s.document.body_creator(b.source) == FeatureId(id))
        .unwrap();
    let b = s.bodies.iter().position(|b| b.source.feature == m).unwrap();
    s.add_boolean(a, b, planora_kernel::BoolOp::Difference)
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let _ = meldungen(ws, ctx);
    (skizze, rolle)
}

/// Volumen eines frischen Zahnrads mit `values` (eingefügt, gemessen, wieder rückgängig).
fn referenz_volumen(
    ws: &mut Workspace,
    ctx: &egui::Context,
    values: Vec<(String, FieldValue)>,
) -> f64 {
    let vorher = schritte(ws);
    let r = zahnrad(ws, ctx, values);
    let v = volumen(ws, r);
    planora_app::commands::run_action(ws, planora_app::keymap::Action::Undo);
    let _ = meldungen(ws, ctx);
    assert_eq!(schritte(ws), vorher);
    assert!(!koerper(ws).contains(&r));
    v
}

/// Bearbeiten mit `values`: alle Features Ok, das Volumen ist das eines frischen Rads minus
/// `loch`, und die Kontur beginnt am Fuß des ersten Zahns (gleicher Winkel).
fn bearbeiten_prueft(
    ws: &mut Workspace,
    ctx: &egui::Context,
    id: u64,
    values: Vec<(String, FieldValue)>,
    loch: f64,
    was: &str,
) {
    let soll = referenz_volumen(ws, ctx, values.clone()) - loch;
    let start = startpunkt(ws, id);
    doppelklick(ws, ctx, id);
    let m = ok(ws, ctx, "zahnrad", values);
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Zahnrad bearbeiten"),
        "{was}: {m:?}"
    );
    for f in ws.active_tab().state.document.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{was}: {}", f.name);
    }
    let v = volumen(ws, id);
    assert!(
        (v - soll).abs() < 0.3,
        "{was}: Volumen {v}, erwartet {soll}"
    );
    let neu = startpunkt(ws, id);
    assert!(
        (neu.y.atan2(neu.x) - start.y.atan2(start.x)).abs() < 1e-9,
        "{was}: {start:?} {neu:?}"
    );
}

/// x der Kopfwand des ersten Zahns: der äußerste Konturpunkt nahe der x-Achse.
fn kopf_x(ws: &Workspace, id: u64) -> f64 {
    let doc = &ws.active_tab().state.document;
    let PluginRecipe::Extrude { profile, .. } = &doc.plugin_body(FeatureId(id)).unwrap().recipe
    else {
        panic!("Extrusion erwartet")
    };
    profile
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            planora_kernel::Segment::Line { to } if to.y.abs() < 1.0 => Some(to.x),
            _ => None,
        })
        .fold(f64::MIN, f64::max)
}

#[test]
fn bohrung_des_nutzers_ueberlebt_bearbeiten() {
    // Die Bohrung sitzt in einer Seitenfläche: dem Kopf des ersten Zahns (Wand mit Normale +x
    // auf dem Kopfkreis). Ihre Rolle hängt an Segmentnummer und Startsegment (Festlegung 3).
    let (mut ws, ctx) = arbeitsbereich("bohrung-wand");
    let id = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let voll = volumen(&ws, id);
    let x = kopf_x(&ws, id);
    assert!(x > 21.9 && x <= 22.0, "{x}");
    // Bohrung r 0,5 mitten in die Kopfwand (gut 1,4 mm breit), 3 mm tief.
    let (r, tiefe) = (0.5, 3.0);
    let loch = std::f64::consts::PI * r * r * tiefe;
    let (skizze, rolle) = bohrung_setzen(
        &mut ws,
        &ctx,
        id,
        |rolle, e| rolle.starts_with("Wand") && e.z.x > 0.999_999 && e.origin.x > 21.0,
        DVec3::new(x, 0.0, 5.0),
        r,
        tiefe,
    );
    assert!(rolle.starts_with("Wand"), "Seitenfläche: {rolle}");
    assert!(alle_ok(&ws), "vor dem Bearbeiten");
    let v = volumen(&ws, id);
    assert!(
        (voll - loch - v).abs() < 0.3,
        "Bohrung abgezogen: {v} {voll}"
    );
    // Dicke, Modul und Bohrung ändern (Zähne bleiben): Skizze, Werkzeug und Bohrung rechnen
    // jedes Mal weiter, das Loch bleibt gleich groß.
    bearbeiten_prueft(
        &mut ws,
        &ctx,
        id,
        werte(20.0, 2.0, 12.0, 8.0),
        loch,
        "Dicke",
    );
    bearbeiten_prueft(
        &mut ws,
        &ctx,
        id,
        werte(20.0, 2.5, 12.0, 8.0),
        loch,
        "Modul",
    );
    bearbeiten_prueft(
        &mut ws,
        &ctx,
        id,
        werte(20.0, 2.5, 12.0, 12.0),
        loch,
        "Bohrung",
    );
    // Die Skizze sitzt weiter auf der Kopfwand, jetzt auf dem Kopfkreis r 27,5.
    let frame = *ws
        .active_tab()
        .state
        .document
        .sketch_of(skizze)
        .unwrap()
        .frame();
    assert!(frame.z.x > 0.999_999, "{frame:?}");
    assert!((frame.origin.x - kopf_x(&ws, id)).abs() < 1e-6, "{frame:?}");
}

#[test]
fn bohrung_im_deckel_ueberlebt_dicke() {
    let (mut ws, ctx) = arbeitsbereich("bohrung-deckel");
    let id = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let voll = volumen(&ws, id);
    // Kreis r 1,5 bei (10, 0) im Deckel, 3 mm tief.
    let loch = std::f64::consts::PI * 1.5 * 1.5 * 3.0;
    let (skizze, _) = bohrung_setzen(
        &mut ws,
        &ctx,
        id,
        |rolle, _| rolle == "Deckel",
        DVec3::new(10.0, 0.0, 10.0),
        1.5,
        3.0,
    );
    assert!(alle_ok(&ws), "vor dem Bearbeiten");
    assert!((voll - loch - volumen(&ws, id)).abs() < 0.5);
    bearbeiten_prueft(
        &mut ws,
        &ctx,
        id,
        werte(20.0, 2.0, 12.0, 8.0),
        loch,
        "Dicke",
    );
    // Die Skizze sitzt auf dem neuen Deckel (z 12).
    let frame = *ws
        .active_tab()
        .state
        .document
        .sketch_of(skizze)
        .unwrap()
        .frame();
    assert!((frame.origin.z - 12.0).abs() < 1e-6, "{frame:?}");
}

#[test]
fn grenzfaelle_einfuegen() {
    // Kleinste und größte Zahl der Zähne, die Grenze des Fußpunkts (38/39, 41/42) und kleine
    // Module; die Bohrung jeweils so groß wie erlaubt (ein Modul unter dem Fußkreis).
    let (mut ws, ctx) = arbeitsbereich("grenzen");
    for (z, m) in [
        (6.0, 2.0),
        (38.0, 0.3),
        (39.0, 0.3),
        (41.0, 2.0),
        (41.0, 0.1),
        (42.0, 0.1),
        (200.0, 1.0),
    ] {
        let fuss = m * z / 2.0 - 1.25 * m;
        let bohrung = 2.0 * (fuss - m);
        let id = zahnrad(&mut ws, &ctx, werte(z, m, 5.0, bohrung));
        let f = ws
            .active_tab()
            .state
            .document
            .feature(FeatureId(id))
            .unwrap();
        assert_eq!(f.status, FeatureStatus::Ok, "z {z}, m {m}");
        let v = volumen(&ws, id);
        let pi = std::f64::consts::PI;
        let innen = pi * (fuss * fuss - bohrung * bohrung / 4.0) * 5.0;
        let aussen = pi * ((fuss + 2.25 * m).powi(2) - bohrung * bohrung / 4.0) * 5.0;
        assert!(
            v > innen && v < aussen,
            "z {z}, m {m}: {v} ({innen}..{aussen})"
        );
    }
}

/// Erster Punkt der Außenkontur des Zahnrads (Skizzenkoordinaten der Ebene).
fn startpunkt(ws: &Workspace, id: u64) -> DVec2 {
    match &ws
        .active_tab()
        .state
        .document
        .plugin_body(FeatureId(id))
        .unwrap()
        .recipe
    {
        PluginRecipe::Extrude { profile, .. } => profile.outer.start,
        r => panic!("Extrusion erwartet: {r:?}"),
    }
}

#[test]
fn abstand_pruefen() {
    let (mut ws, ctx) = arbeitsbereich("abstand");
    let a = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let b = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    // Das zweite Rad 15 mm nach oben: zwischen den Rädern 5 mm Luft.
    let t = ws.active_tab_mut();
    t.state
        .add_feature(
            Some("Schieben"),
            FeatureKind::Move {
                body: BodyRef {
                    feature: FeatureId(b),
                    index: 0,
                },
                delta: DVec3::new(0.0, 0.0, 15.0),
            },
        )
        .unwrap();
    t.observe_history(false);
    let _ = meldungen(&mut ws, &ctx);
    befehl(&mut ws, &ctx, "abstand");
    // Im Dialog nur Schlüssel: zwei Wahlfelder und der Hinweis.
    let d = ws
        .plugins
        .dialogs
        .iter()
        .find(|d| d.plugin == ZAHNRAD && d.spec.id == "abstand")
        .expect("Dialog „Abstand prüfen“ offen");
    let felder: Vec<(&str, &str)> = d
        .spec
        .fields
        .iter()
        .map(|f| (f.id.as_str(), f.label_key.as_str()))
        .collect();
    assert_eq!(
        felder,
        vec![
            ("a", "feld-koerper-a"),
            ("b", "feld-koerper-b"),
            ("hinweis", "abstand-waehlen"),
        ]
    );
    let ergebnis = "Abstand: 5 mm · Überschneidung: 0 mm³";
    // Wählen wie im Dialog: je Feld ein `changed`. Mit einem Körper nur die Hervorhebung.
    let m = waehlen(&mut ws, &ctx, "a", a);
    assert!(!m.iter().any(|t| t.contains("Abstand:")), "{m:?}");
    assert_eq!(ws.active_tab().state.plugin_highlight, vec![FeatureId(a)]);
    let m = waehlen(&mut ws, &ctx, "b", b);
    assert!(
        m.last().is_some_and(|t| t.contains(ergebnis)),
        "Statuszeile: {m:?}"
    );
    assert_eq!(
        ws.active_tab().state.plugin_highlight,
        vec![FeatureId(a), FeatureId(b)],
        "beide hervorgehoben"
    );
    // Schließen: Hervorhebung aus.
    ws.plugins.dialogs.clear();
    ws.plugins
        .host
        .dialog_event(ZAHNRAD, "abstand", DialogEvent::Cancel);
    let _ = meldungen(&mut ws, &ctx);
    assert!(ws.active_tab().state.plugin_highlight.is_empty());
}

/// Wahl des Körpers `k` im Feld `feld` von „Abstand prüfen“; danach die Statustexte.
fn waehlen(ws: &mut Workspace, ctx: &egui::Context, feld: &str, k: u64) -> Vec<String> {
    ws.plugins.host.dialog_event(
        ZAHNRAD,
        "abstand",
        DialogEvent::Changed((feld.to_string(), FieldValue::Picked(Picked::Body(k)))),
    );
    meldungen(ws, ctx)
}

#[test]
fn profil_ueber_key_wiedergefunden() {
    let (mut ws, ctx) = arbeitsbereich("profil");
    // Skizze auf XY mit einem Rechteck 20 × 20 um (40, 10).
    let s = &mut ws.active_tab_mut().state;
    let skizze = s
        .add_sketch(SketchPlane::Standard(planora_app::state::StandardPlane::XY))
        .unwrap();
    s.open_sketch(skizze).unwrap();
    let linien = s
        .session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(30.0, 0.0), DVec2::new(50.0, 20.0))
        .unwrap()
        .lines;
    s.close_sketch();
    ws.active_tab_mut().observe_history(false);
    let _ = meldungen(&mut ws, &ctx);
    let key = planora_sketch::profile_key(
        &ws.active_tab()
            .state
            .document
            .sketch_of(skizze)
            .unwrap()
            .profiles()
            .refs[0],
    );
    // Gewählt mit einem Index, den es nicht gibt: Nur über die Kennung findet das Plug-in das
    // Profil.
    let mut v = werte(20.0, 2.0, 10.0, 8.0);
    v[4] = (
        "profil".to_string(),
        FieldValue::Picked(Picked::Profile((skizze.0, 99, key.clone()))),
    );
    let id = zahnrad(&mut ws, &ctx, v);
    assert_eq!(mitte(&ws, id), DVec3::new(40.0, 10.0, 0.0));
    // Das Plug-in hat die Kennung in seinen Werten gemerkt.
    let params = ws
        .active_tab()
        .state
        .document
        .plugin_body(FeatureId(id))
        .unwrap()
        .params
        .clone();
    assert!(
        params.windows(key.len()).any(|w| w == key.as_bytes()),
        "Kennung in params"
    );
    // Ein zweites Profil in der Skizze (andere Reihenfolge möglich): Bearbeiten findet das
    // gemerkte über die Kennung.
    let s = &mut ws.active_tab_mut().state;
    s.open_sketch(skizze).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(-60.0, -60.0), DVec2::new(-40.0, -40.0))
        .unwrap();
    s.close_sketch();
    ws.active_tab_mut().observe_history(false);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(
        ws.active_tab()
            .state
            .document
            .sketch_of(skizze)
            .unwrap()
            .profiles()
            .refs
            .len(),
        2
    );
    doppelklick(&mut ws, &ctx, id);
    let m = ok(&mut ws, &ctx, "zahnrad", werte(20.0, 2.0, 11.0, 8.0));
    assert_eq!(
        mitte(&ws, id),
        DVec3::new(40.0, 10.0, 0.0),
        "wiedergefunden"
    );
    assert!(
        !m.iter()
            .any(|t| t.contains("Skizzenprofil ist nicht mehr da")),
        "keine Warnung: {m:?}"
    );
    // Eine Kante des Profils gelöscht: Das Profil ist weg; Warnung, Lage auf der XY-Ebene.
    let s = &mut ws.active_tab_mut().state;
    s.open_sketch(skizze).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .remove_curve(linien[1])
        .unwrap();
    s.close_sketch();
    ws.active_tab_mut().observe_history(false);
    let _ = meldungen(&mut ws, &ctx);
    doppelklick(&mut ws, &ctx, id);
    let m = ok(&mut ws, &ctx, "zahnrad", werte(20.0, 2.0, 12.0, 8.0));
    assert_eq!(mitte(&ws, id), DVec3::ZERO, "XY-Ebene");
    assert!(
        m.iter()
            .any(|t| t.contains("Skizzenprofil ist nicht mehr da")),
        "Warnung: {m:?}"
    );
    assert_eq!(
        ws.active_tab()
            .state
            .document
            .feature(FeatureId(id))
            .unwrap()
            .status,
        FeatureStatus::Ok,
        "eine Warnung, kein Fehler"
    );
}

/// Ein Befehl des Plug-ins mit dem Körper `ziel` (Rechtsklick im Browser), danach die Meldungen.
fn befehl_mit_ziel(ws: &mut Workspace, ctx: &egui::Context, id: &str, ziel: u64) -> Vec<String> {
    plugin_document::run_command_in(
        ws,
        ZAHNRAD,
        id,
        CommandContext {
            workspace: None,
            target: Some(ziel),
        },
    );
    meldungen(ws, ctx)
}

/// Die Dienste des Programms für das Plug-in, mit dem aktiven Tab bereitgelegt.
fn dienste(ws: &mut Workspace) -> impl HostServices {
    plugin_document::publish(ws);
    ws.plugins.document.services()
}

#[test]
fn gegenrad_im_echten_modell() {
    let (mut ws, ctx) = arbeitsbereich("gegenrad");
    let a = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let schritte_vorher = schritte(&ws);
    let m = befehl_mit_ziel(&mut ws, &ctx, "gegenrad", a);
    assert_eq!(schritte(&ws), schritte_vorher + 1, "ein Schritt: {m:?}");
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Gegenrad einfügen")
    );
    let neu: Vec<u64> = koerper(&ws).into_iter().filter(|k| *k != a).collect();
    assert_eq!(neu.len(), 1, "ein Gegenrad: {m:?}");
    let b = neu[0];
    assert!(alle_ok(&ws), "alle Features in Ordnung");
    // Der Achsabstand ist m·(z₁ + z₂)/2 = 2·(20 + 24)/2 = 44 mm in +x-Richtung.
    let (ma, mb) = (mitte(&ws, a), mitte(&ws, b));
    assert!((mb.x - ma.x - 44.0).abs() < 1e-9, "{ma:?} {mb:?}");
    assert!((mb.y - ma.y).abs() < 1e-9 && (mb.z - ma.z).abs() < 1e-9);
    assert_eq!(
        ws.active_tab()
            .state
            .document
            .plugin_body(FeatureId(b))
            .unwrap()
            .note
            .as_deref(),
        Some("24 Zähne, Modul 2 mm")
    );
    // Die Räder berühren sich nicht und überschneiden sich nicht, die Flanken laufen aber eng
    // (unter 0,05 Modul): Die Zähne greifen ineinander (das Gegenrad ist um eine halbe Teilung
    // gedreht).
    let mut s = dienste(&mut ws);
    let abstand = s.model_distance(ZAHNRAD, a, b).unwrap();
    let ueberschneidung = s.model_interference(ZAHNRAD, a, b).unwrap();
    assert!(abstand > 0.0 && abstand < 0.05 * 2.0, "Abstand {abstand}");
    assert!(
        ueberschneidung.abs() < 1e-6,
        "Überschneidung {ueberschneidung}"
    );
}

/// Schreibt eine Zahnradliste mit `n` Zeilen in eine Datei im Temp-Ordner des Arbeitsbereichs.
fn liste_schreiben(name: &str, n: usize) -> PathBuf {
    let ordner = common::temp_root(&format!("planora-zahnradliste-{name}"));
    std::fs::create_dir_all(&ordner).unwrap();
    let mut text = String::from("modul;zaehne;dicke;x;y\n");
    for i in 0..n {
        text.push_str(&format!("2;20;10;{};0\n", i * 50));
    }
    let pfad = ordner.join("satz.csv");
    std::fs::write(&pfad, text).unwrap();
    pfad
}

#[test]
fn satz_ist_ein_rueckgaengig_schritt() {
    let (mut ws, ctx) = arbeitsbereich("satz");
    let pfad = liste_schreiben("satz", 3);
    let vorher = schritte(&ws);
    befehl(&mut ws, &ctx, "satz");
    assert!(ws.plugins.file_request().is_some(), "kein Datei-Dialog");
    ws.plugins.finish_file(Some(pfad));
    // Der Job läuft im Hintergrund; auf sein Ergebnis warten.
    let start = Instant::now();
    while koerper(&ws).len() < 3 {
        assert!(start.elapsed() < Duration::from_secs(30), "Satz bleibt aus");
        let _ = meldungen(&mut ws, &ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    let m = meldungen(&mut ws, &ctx);
    assert_eq!(koerper(&ws).len(), 3, "{m:?}");
    assert_eq!(schritte(&ws), vorher + 1, "alle drei in einem Schritt");
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Zahnradsatz einfügen")
    );
    assert!(alle_ok(&ws));
    // Rückgängig (wie Strg+Z, hier über `undo()` des Tabs) nimmt alle Räder auf einmal zurück.
    ws.active_tab_mut().undo().unwrap();
    plugin_document::sync(&mut ws);
    let _ = meldungen(&mut ws, &ctx);
    assert!(koerper(&ws).is_empty(), "keine Räder mehr");
    assert_eq!(schritte(&ws), vorher);
}

/// Die Knoten des Baums des Plug-ins: Kennung und Tooltip, nach Kennung sortiert.
fn baum(ws: &mut Workspace) -> Vec<(u64, String)> {
    plugin_document::publish(ws);
    let mut v: Vec<(u64, String)> = ws
        .plugins
        .host
        .tree(ZAHNRAD)
        .unwrap()
        .into_iter()
        .map(|n| (n.id.parse().unwrap(), n.tooltip.unwrap_or_default()))
        .collect();
    v.sort();
    v
}

#[test]
fn baum_folgt_loeschen_rueckgaengig_wiederholen_und_bearbeiten() {
    let (mut ws, ctx) = arbeitsbereich("baum");
    let a = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let _ = befehl_mit_ziel(&mut ws, &ctx, "gegenrad", a);
    let b = koerper(&ws).into_iter().find(|k| *k != a).unwrap();
    let beide = vec![
        (a, "Modul 2 mm, 20 Zähne".to_string()),
        (b, "Modul 2 mm, 24 Zähne".to_string()),
    ];
    assert_eq!(baum(&mut ws), beide);
    // Löschen des Nutzers: Baum und Körper stimmen überein (dass das Gegenrad danach noch eigene
    // Befehle bekommt, prüft `opposite_gear_reachable`).
    ws.active_tab_mut()
        .state
        .delete_feature(FeatureId(a))
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(koerper(&ws), vec![b]);
    assert_eq!(baum(&mut ws), vec![beide[1].clone()]);
    // Rückgängig: beide wieder da, auch im Baum; Wiederholen: wieder nur das Gegenrad.
    ws.active_tab_mut().undo().unwrap();
    plugin_document::sync(&mut ws);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(baum(&mut ws), beide);
    ws.active_tab_mut().redo().unwrap();
    plugin_document::sync(&mut ws);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(koerper(&ws), vec![b]);
    assert_eq!(baum(&mut ws), vec![beide[1].clone()]);
    ws.active_tab_mut().undo().unwrap();
    plugin_document::sync(&mut ws);
    let _ = meldungen(&mut ws, &ctx);
    // Bearbeiten (Doppelklick, 30 Zähne): der Tooltip folgt, Rückgängig stellt ihn wieder her.
    doppelklick(&mut ws, &ctx, a);
    let m = ok(&mut ws, &ctx, "zahnrad", werte(30.0, 2.0, 10.0, 8.0));
    let ergebnis = baum(&mut ws);
    assert_eq!(
        ergebnis[0],
        (a, "Modul 2 mm, 30 Zähne".to_string()),
        "{m:?}"
    );
    assert_eq!(ergebnis.len(), 2);
    ws.active_tab_mut().undo().unwrap();
    plugin_document::sync(&mut ws);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(baum(&mut ws), beide);
}

/// Handtest dev.10, Teil 5: Wird ein Zahnrad gelöscht, verschwindet sein Eintrag im Browser im
/// nächsten Bild von selbst, nicht erst nach einem Befehl des Plug-ins oder einem Tab-Wechsel.
#[test]
fn browser_folgt_dem_loeschen_eines_zahnrads() {
    let (mut ws, ctx) = arbeitsbereich("browser");
    let a = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let zeilen = |ws: &mut Workspace| {
        plugin_document::sync(ws);
        let nodes = &ws.active_tab().state.plugin_nodes;
        nodes
            .iter()
            .filter(|n| format!("{n:?}").contains("20 Zähne"))
            .count()
    };
    assert_eq!(zeilen(&mut ws), 1);
    let fragen = ws.plugins.document.tree.fetches();
    assert_eq!(zeilen(&mut ws), 1);
    assert_eq!(
        ws.plugins.document.tree.fetches(),
        fragen,
        "ohne Änderung keine Abfrage"
    );
    ws.active_tab_mut()
        .state
        .delete_feature(FeatureId(a))
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(zeilen(&mut ws), 0);
    ws.active_tab_mut().undo().unwrap();
    assert_eq!(zeilen(&mut ws), 1);
}

/// L-E7-031 (N1): Ein zweiter „Zahnradsatz aus Liste“, während der erste noch läuft, startet
/// nichts (kein Datei-Dialog, Meldung `satz-laeuft`); am Ende steht genau ein Schritt.
#[test]
fn second_set_rejected() {
    let (mut ws, ctx) = arbeitsbereich("satz-zweiter");
    let pfad = liste_schreiben("satz-zweiter", 50);
    let vorher = schritte(&ws);
    befehl(&mut ws, &ctx, "satz");
    assert!(ws.plugins.file_request().is_some(), "kein Datei-Dialog");
    ws.plugins.finish_file(Some(pfad));
    // Ein Durchlauf stellt `on-result` zu (der Job startet); sein Ergebnis kommt frühestens beim
    // nächsten.
    ws.plugins.update(&mut ws.config);
    plugin_document::run_command(&mut ws, ZAHNRAD, "satz");
    assert!(
        ws.plugins.file_request().is_none(),
        "kein zweiter Datei-Dialog"
    );
    let start = Instant::now();
    let mut m = Vec::new();
    while koerper(&ws).len() < 50 {
        assert!(start.elapsed() < Duration::from_secs(60), "Satz bleibt aus");
        m = meldungen(&mut ws, &ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    m.extend(meldungen(&mut ws, &ctx));
    assert!(
        m.iter().any(
            |t| t.ends_with("Es läuft schon ein Zahnradsatz; der zweite wird nicht gestartet.")
        ),
        "{m:?}"
    );
    assert_eq!(koerper(&ws).len(), 50);
    assert_eq!(schritte(&ws), vorher + 1, "genau ein Schritt");
}

/// L-E7-031 (N2): Nach dem Löschen des ersten Rads (durch den Nutzer) bleibt das Gegenrad ein
/// Zahnrad des Plug-ins: „Gegenrad einfügen“ darauf setzt ein neues Rad ein (ein Schritt).
#[test]
fn opposite_gear_reachable() {
    let (mut ws, ctx) = arbeitsbereich("gegenrad-erreichbar");
    let a = zahnrad(&mut ws, &ctx, werte(20.0, 2.0, 10.0, 8.0));
    let _ = befehl_mit_ziel(&mut ws, &ctx, "gegenrad", a);
    let b = koerper(&ws).into_iter().find(|k| *k != a).unwrap();
    ws.active_tab_mut()
        .state
        .delete_feature(FeatureId(a))
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let _ = meldungen(&mut ws, &ctx);
    assert_eq!(koerper(&ws), vec![b]);
    let vorher = schritte(&ws);
    let m = befehl_mit_ziel(&mut ws, &ctx, "gegenrad", b);
    assert_eq!(schritte(&ws), vorher + 1, "ein Schritt: {m:?}");
    let neu: Vec<u64> = koerper(&ws).into_iter().filter(|k| *k != b).collect();
    assert_eq!(neu.len(), 1, "ein neues Gegenrad: {m:?}");
    // Achsabstand 2·(24 + 24)/2 = 48 mm in +x-Richtung vom Gegenrad aus.
    let (mb, mc) = (mitte(&ws, b), mitte(&ws, neu[0]));
    assert!((mc.x - mb.x - 48.0).abs() < 1e-9, "{mb:?} {mc:?}");
    assert_eq!(baum(&mut ws).len(), 2);
}
