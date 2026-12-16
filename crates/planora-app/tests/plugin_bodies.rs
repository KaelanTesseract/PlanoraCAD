//! Plug-ins Etappe 6, Task 6: Körper im Schritt schreiben. `bodies.insert`/`replace`/`remove`
//! sammeln im offenen Schritt; `commit` legt alles als genau einen Rückgängig-Schritt an,
//! `rollback` und ein verworfener langer Schritt hinterlassen nichts. Fehler der Anleitung kommen
//! sofort (`invalid-recipe: …`, `unsupported: …`), fremde Körper sind tabu (`not-owner`), ein
//! Feature des Nutzers zwischen `insert` und `commit` lässt `commit` scheitern
//! (`document-changed`).
//!
//! Das Test-Plug-in `test-faelle` wird in Temp-Fundorte installiert, mit `model-write` erlaubt;
//! Konfiguration liegt in Temp (nie in AppData).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{
    BodyRef, ExtrudeDirection, FeatureId, FeatureKind, NewPluginBody, NewRecipe, PluginBodyOp,
};
use planora_kernel::{Profile as KProfile, ProfileLoop};
use planora_math::{DVec2, DVec3, Frame};
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::runtime::{
    BodyProps, BodyRecipe, CommandContext, ExtrudeDirection as WitDirection, ExtrudeRecipe,
    Placement, Pose, Profile, Segment, StepRecipe,
};
use planora_plugin_host::{EntryState, HostEvent, HostServices};
use planora_project::config::Config;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";

/// Arbeitsbereich mit laufendem `test-faelle` (`model-write` im Manifest und dauerhaft erlaubt)
/// und den echten Diensten des Programms.
fn arbeitsbereich(name: &str) -> (Workspace, egui::Context) {
    arbeitsbereich_mit(name, false)
}

/// Wie [`arbeitsbereich`]; mit `lesen` hat `test-faelle` auch `model-read` und meldet
/// `on-model` („modell [...]“).
fn arbeitsbereich_mit(name: &str, lesen: bool) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugin-bodies-{name}"));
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
        text.replace(
            "rights = [\"net\"]",
            if lesen {
                "rights = [\"net\", \"model-write\", \"model-read\"]"
            } else {
                "rights = [\"net\", \"model-write\"]"
            },
        ),
    )
    .unwrap();
    let mut rechte =
        std::collections::BTreeMap::from([("model-write".to_string(), "allowed".to_string())]);
    if lesen {
        rechte.insert("model-read".to_string(), "allowed".to_string());
    }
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
    warten(&mut ws, &ctx);
    assert!(laeuft(&ws), "test-faelle läuft");
    assert!(ws.plugins.host.granted(FAELLE, Right::ModelWrite));
    // Was beim Start kam (etwa „start …“), stört die Prüfungen nicht.
    let _ = bild_meldungen(&mut ws, &ctx);
    (ws, ctx)
}

fn laeuft(ws: &Workspace) -> bool {
    ws.plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == FAELLE && e.state == EntryState::Running)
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

/// Ein Bild der Plug-ins ([`plugins::show`]).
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

/// Führt den Befehl `id` (Ziel `target`) aus und liefert die Meldungen danach.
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

/// Ein Körper-Fall von `test-faelle` (Befehl `koerper`, Ziel = Kennung · 100 + Fall).
fn fall(ws: &mut Workspace, ctx: &egui::Context, name: &str, kennung: u64) -> Vec<String> {
    let n = match name {
        "koerper-einfuegen" => 5,
        "koerper-zwei" => 6,
        "koerper-ersetzen" => 7,
        "koerper-entfernen" => 8,
        "koerper-rollback" => 9,
        "koerper-ungueltig" => 10,
        "koerper-drehen-loch" => 11,
        "koerper-step-zweimal" => 12,
        "koerper-lang" => 13,
        "koerper-eigene" => 14,
        "koerper-liste" => 15,
        "koerper-abstand" => 16,
        "koerper-ueberschneidung" => 17,
        "profil-key" => 21,
        "profil-wieder" => 22,
        "koerper-dialog" => 23,
        "koerper-ersetzen-ordner" => 24,
        _ => panic!("unbekannter Fall {name}"),
    };
    befehl(ws, ctx, "koerper", Some(kennung * 100 + n))
}

/// Die Kennungen aus der Meldung „<wort> <a> <b> …“.
fn kennungen(meldungen: &[String], wort: &str) -> Vec<u64> {
    let m = meldungen
        .iter()
        .find_map(|m| m.strip_prefix(&format!("{wort} ")))
        .unwrap_or_else(|| panic!("keine Meldung „{wort} …“: {meldungen:?}"));
    m.split_whitespace().map(|t| t.parse().unwrap()).collect()
}

/// Die Plug-in-Körper des aktiven Tabs (Kennung, Besitzer).
fn koerper(ws: &Workspace) -> Vec<(u64, String)> {
    ws.active_tab()
        .state
        .document
        .plugin_bodies()
        .into_iter()
        .map(|(id, b)| (id.0, b.owner.clone()))
        .collect()
}

fn schritte(ws: &Workspace) -> usize {
    ws.active_tab().history().undo_len()
}

/// Strg+Z wie über Taste, Menü oder Verlaufsknopf.
fn rueckgaengig(ws: &mut Workspace) {
    planora_app::commands::run_action(ws, planora_app::keymap::Action::Undo);
}

/// Nichts vom Plug-in übrig: kein Feature, keine Form, kein Netz, kein Körper in der Ansicht,
/// der Verlauf wie vorher.
fn nichts_uebrig(ws: &Workspace, verlauf: usize) {
    let s = &ws.active_tab().state;
    assert!(koerper(ws).is_empty(), "kein Plug-in-Körper");
    assert!(s.document.features().is_empty(), "kein Feature");
    let snap = s.document.snapshot();
    assert!(snap.step_shapes.is_empty(), "keine Form");
    assert!(snap.meshes.is_empty(), "kein Netz");
    assert!(s.bodies.is_empty(), "kein Körper in der Ansicht");
    assert_eq!(schritte(ws), verlauf, "Verlauf unverändert");
}

#[test]
fn einfuegen_ist_ein_rueckgaengig_schritt() {
    let (mut ws, ctx) = arbeitsbereich("einfuegen");
    let vorher = schritte(&ws);
    let m = fall(&mut ws, &ctx, "koerper-zwei", 0);
    let ids = kennungen(&m, "koerper");
    assert_eq!(ids.len(), 2);
    assert_eq!(
        koerper(&ws),
        ids.iter()
            .map(|i| (*i, FAELLE.to_string()))
            .collect::<Vec<_>>()
    );
    assert_eq!(schritte(&ws), vorher + 1, "genau ein Schritt");
    assert_eq!(
        ws.active_tab().state.bodies.len(),
        2,
        "beide in der Ansicht"
    );
    let b = ws
        .active_tab()
        .state
        .document
        .plugin_body(FeatureId(ids[0]))
        .unwrap()
        .clone();
    assert_eq!(b.owner_name, "Test-Fälle");
    assert_eq!(b.color, Some(0xff00_00ff));
    assert_eq!(b.folder.as_deref(), Some("Teile"));
    assert_eq!(b.note.as_deref(), Some("Prüfkörper aus Test-Fälle"));
    rueckgaengig(&mut ws);
    nichts_uebrig(&ws, vorher);
}

#[test]
fn rollback_verwirft_koerper() {
    let (mut ws, ctx) = arbeitsbereich("rollback");
    let m = fall(&mut ws, &ctx, "koerper-rollback", 0);
    nichts_uebrig(&ws, 0);
    assert!(m.is_empty(), "kein Fehler: {m:?}");
}

#[test]
fn ungueltige_anleitung_sofort() {
    let (mut ws, ctx) = arbeitsbereich("ungueltig");
    let m = fall(&mut ws, &ctx, "koerper-ungueltig", 0);
    assert!(m.iter().any(|t| t.starts_with("invalid-recipe: ")), "{m:?}");
    nichts_uebrig(&ws, 0);
}

#[test]
fn drehung_mit_loch_ergibt_einen_koerper() {
    // Seit TP 5b dreht der Kern auch Profile mit Löchern (Spec §5): kein Fehler, ein Körper.
    let (mut ws, ctx) = arbeitsbereich("drehen-loch");
    let vorher = schritte(&ws);
    let m = fall(&mut ws, &ctx, "koerper-drehen-loch", 0);
    assert!(m.is_empty(), "kein Fehler: {m:?}");
    assert_eq!(koerper(&ws).len(), 1, "ein Plug-in-Körper");
    assert_eq!(ws.active_tab().state.bodies.len(), 1, "in der Ansicht");
    assert_eq!(schritte(&ws), vorher + 1, "genau ein Schritt");
    rueckgaengig(&mut ws);
    nichts_uebrig(&ws, vorher);
}

#[test]
fn step_zweimal_eine_form_in_der_app() {
    let (mut ws, ctx) = arbeitsbereich("step-zweimal");
    let m = fall(&mut ws, &ctx, "koerper-step-zweimal", 0);
    assert_eq!(kennungen(&m, "koerper").len(), 2, "{m:?}");
    assert_eq!(koerper(&ws).len(), 2);
    let snap = ws.active_tab().state.document.snapshot();
    assert_eq!(snap.step_shapes.len(), 1, "eine Form für beide Körper");
    assert_eq!(ws.active_tab().state.bodies.len(), 2);
    assert_eq!(schritte(&ws), 1);
}

/// Ein Körper des Plug-ins „planora.anderes“ direkt im Dokument (ohne Verlauf).
fn fremder_koerper(ws: &mut Workspace) -> u64 {
    let s = &mut ws.active_tab_mut().state;
    let id = s.document.next_id();
    let profil = KProfile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 10.0),
        ])
        .unwrap(),
        holes: Vec::new(),
    };
    s.document
        .apply_plugin_bodies(
            "planora.anderes",
            "Anderes",
            vec![PluginBodyOp::Insert {
                id: FeatureId(id),
                name: "Fremd".into(),
                body: NewPluginBody {
                    recipe: NewRecipe::Extrude {
                        frame: Frame::WORLD,
                        profile: profil,
                        depth: 4.0,
                        direction: ExtrudeDirection::OneSide,
                    },
                    color: None,
                    folder: None,
                    note: None,
                    params: b"fremd".to_vec().into(),
                    probe: None,
                },
            }],
        )
        .unwrap();
    s.refresh();
    id
}

#[test]
fn fremden_koerper_ersetzen_abgelehnt() {
    let (mut ws, ctx) = arbeitsbereich("fremd");
    let id = fremder_koerper(&mut ws);
    let _ = bild_meldungen(&mut ws, &ctx);
    let vorher = ws.active_tab().state.document.snapshot();
    let verlauf = schritte(&ws);
    let m = fall(&mut ws, &ctx, "koerper-ersetzen", id);
    assert!(m.iter().any(|t| t == "not-owner"), "{m:?}");
    let m = fall(&mut ws, &ctx, "koerper-entfernen", id);
    assert!(m.iter().any(|t| t == "not-owner"), "{m:?}");
    // Eine unbekannte Kennung.
    let m = fall(&mut ws, &ctx, "koerper-ersetzen", id + 100);
    assert!(m.iter().any(|t| t == "unknown-body"), "{m:?}");
    let s = &ws.active_tab().state;
    assert!(
        s.document.snapshot().same_content(&vorher),
        "nichts geändert"
    );
    assert_eq!(schritte(&ws), verlauf);
    let b = s.document.plugin_body(FeatureId(id)).unwrap();
    assert_eq!(b.owner, "planora.anderes");
    assert_eq!(&*b.params, b"fremd");
}

#[test]
fn eigene_koerper() {
    let (mut ws, ctx) = arbeitsbereich("eigene");
    let fremd = fremder_koerper(&mut ws);
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let ids = kennungen(&m, "koerper");
    assert_eq!(ids.len(), 1);
    assert_ne!(ids[0], fremd);
    let m = fall(&mut ws, &ctx, "koerper-eigene", 0);
    assert_eq!(kennungen(&m, "eigene"), ids, "genau der eigene Körper");
}

#[test]
fn langer_schritt_verwirft_koerper() {
    let (mut ws, ctx) = arbeitsbereich("lang");
    // Strg+Z bricht den Schritt ab; seine Körper kommen nie ins Dokument.
    let m = fall(&mut ws, &ctx, "koerper-lang", 0);
    assert_eq!(kennungen(&m, "koerper").len(), 1, "{m:?}");
    nichts_uebrig(&ws, 0);
    rueckgaengig(&mut ws);
    let _ = bild_meldungen(&mut ws, &ctx);
    let _ = befehl(&mut ws, &ctx, "lang-ende", None);
    nichts_uebrig(&ws, 0);
    // Tab-Wechsel.
    let _ = fall(&mut ws, &ctx, "koerper-lang", 0);
    ws.new_tab();
    ws.activate(1);
    let _ = bild_meldungen(&mut ws, &ctx);
    ws.activate(0);
    let _ = befehl(&mut ws, &ctx, "lang-ende", None);
    nichts_uebrig(&ws, 0);
    // Das Plug-in stürzt ab und wird neu gestartet.
    let _ = fall(&mut ws, &ctx, "koerper-lang", 0);
    let _ = befehl(&mut ws, &ctx, "panik", None);
    assert!(!laeuft(&ws), "abgestürzt");
    nichts_uebrig(&ws, 0);
    ws.plugins.restart(FAELLE);
    warten(&mut ws, &ctx);
    assert!(laeuft(&ws));
    let _ = befehl(&mut ws, &ctx, "lang-ende", None);
    nichts_uebrig(&ws, 0);
}

#[test]
fn commit_nach_fremder_aenderung_lehnt_ab() {
    let (mut ws, ctx) = arbeitsbereich("fremde-aenderung");
    let m = fall(&mut ws, &ctx, "koerper-lang", 0);
    assert_eq!(kennungen(&m, "koerper").len(), 1, "{m:?}");
    let quader = ws
        .active_tab_mut()
        .state
        .create_box(DVec3::new(5.0, 5.0, 5.0))
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let verlauf = schritte(&ws);
    let m = befehl(&mut ws, &ctx, "lang-ende", None);
    assert!(m.iter().any(|t| t == "document-changed"), "{m:?}");
    let s = &ws.active_tab().state;
    assert!(koerper(&ws).is_empty(), "kein Plug-in-Körper");
    let ids: Vec<FeatureId> = s.document.features().iter().map(|f| f.id).collect();
    assert_eq!(ids, vec![quader], "nur der Quader des Nutzers");
    assert_eq!(schritte(&ws), verlauf, "kein Schritt dazu");
}

#[test]
fn bearbeiten_schritt_heisst_name_bearbeiten() {
    let (mut ws, ctx) = arbeitsbereich("bearbeiten");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    let m = fall(&mut ws, &ctx, "koerper-ersetzen", id);
    assert!(m.is_empty(), "{m:?}");
    assert_eq!(schritte(&ws), 2);
    // Der Name kommt aus dem `replace` („Deckel“), nicht aus dem alten Körper („Quader“).
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Deckel bearbeiten")
    );
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.feature(FeatureId(id)).unwrap().name, "Deckel");
    assert_eq!(&*doc.plugin_body(FeatureId(id)).unwrap().params, b"neu");
}

/// Ein Verschieben des Nutzers am Körper `id` (hängt an ihm, Features des Nutzers).
fn verschieben(ws: &mut Workspace, id: u64) -> FeatureId {
    let t = ws.active_tab_mut();
    let m = t
        .state
        .add_feature(
            Some("Verschieben"),
            FeatureKind::Move {
                body: BodyRef {
                    feature: FeatureId(id),
                    index: 0,
                },
                delta: DVec3::X,
            },
        )
        .unwrap();
    t.observe_history(false);
    m
}

#[test]
fn entfernen_mit_nutzerfeature_ist_in_use() {
    let (mut ws, ctx) = arbeitsbereich("in-use");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    verschieben(&mut ws, id);
    let verlauf = schritte(&ws);
    let m = fall(&mut ws, &ctx, "koerper-entfernen", id);
    assert!(
        m.iter()
            .any(|t| t.starts_with("in-use: ") && t.contains("Verschieben")),
        "{m:?}"
    );
    assert_eq!(koerper(&ws).len(), 1, "der Körper bleibt");
    assert_eq!(schritte(&ws), verlauf, "kein Schritt");
    // Ersetzen bleibt erlaubt (Bezüge folgen dem Körper).
    let m = fall(&mut ws, &ctx, "koerper-ersetzen", id);
    assert!(m.is_empty(), "{m:?}");
    assert_eq!(schritte(&ws), verlauf + 1);
}

#[test]
fn eigenes_entfernen_ende_zu_ende() {
    let (mut ws, ctx) = arbeitsbereich("entfernen");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    let m = fall(&mut ws, &ctx, "koerper-entfernen", id);
    assert!(m.is_empty(), "{m:?}");
    assert!(koerper(&ws).is_empty(), "entfernt");
    assert!(
        ws.active_tab().state.bodies.is_empty(),
        "nicht mehr in der Ansicht"
    );
    assert_eq!(schritte(&ws), 2);
    // Strg+Z bringt ihn zurück.
    rueckgaengig(&mut ws);
    assert_eq!(koerper(&ws), vec![(id, FAELLE.to_string())]);
    // Nach `commit` kennt der Dienst den Körper sofort nicht mehr (zweiter Schritt im selben
    // Aufruf, noch vor dem Anlegen).
    plugin_document::publish(&mut ws);
    let mut d = ws.plugins.document.services();
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    d.bodies_remove(FAELLE, id).unwrap();
    d.document_commit(FAELLE).unwrap();
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    assert_eq!(d.bodies_remove(FAELLE, id).unwrap_err(), "unknown-body");
    d.document_rollback(FAELLE);
    plugin_document::apply_commits(&mut ws);
    assert!(koerper(&ws).is_empty());
}

fn wit_quader(dicke: f64) -> BodyRecipe {
    BodyRecipe::Extrude(ExtrudeRecipe {
        plane: Placement {
            origin: (0.0, 0.0, 0.0),
            x_dir: (1.0, 0.0, 0.0),
            normal: (0.0, 0.0, 1.0),
        },
        profile: Profile {
            outer: vec![Segment::Polyline(vec![
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
                (0.0, 0.0),
            ])],
            holes: Vec::new(),
            key: "q".into(),
        },
        depth: dicke,
        direction: WitDirection::OneSide,
    })
}

fn props(name: &str) -> BodyProps {
    BodyProps {
        name: name.into(),
        color: None,
        folder: None,
        note: None,
    }
}

#[test]
fn ersetzen_und_entfernen_eines_eingefuegten_im_selben_schritt() {
    let (mut ws, _ctx) = arbeitsbereich("im-schritt");
    plugin_document::publish(&mut ws);
    let mut d = ws.plugins.document.services();
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    let a = d
        .bodies_insert(FAELLE, wit_quader(5.0), props("A"), Vec::new())
        .unwrap();
    let b = d
        .bodies_insert(FAELLE, wit_quader(3.0), props("B"), Vec::new())
        .unwrap();
    assert_eq!(b, a + 1);
    d.bodies_replace(FAELLE, a, wit_quader(8.0), props("A2"), b"x".to_vec())
        .unwrap();
    d.bodies_remove(FAELLE, b).unwrap();
    assert_eq!(d.bodies_remove(FAELLE, b).unwrap_err(), "unknown-body");
    d.document_commit(FAELLE).unwrap();
    plugin_document::apply_commits(&mut ws);
    assert_eq!(koerper(&ws), vec![(a, FAELLE.to_string())]);
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.feature(FeatureId(a)).unwrap().name, "A2");
    assert_eq!(&*doc.plugin_body(FeatureId(a)).unwrap().params, b"x");
    assert_eq!(schritte(&ws), 1, "ein Schritt");
}

#[test]
fn commit_prueft_ziele_erneut() {
    let (mut ws, ctx) = arbeitsbereich("ziele-erneut");
    let m = fall(&mut ws, &ctx, "koerper-zwei", 0);
    let ids = kennungen(&m, "koerper");
    // Langer Schritt entfernt `ids[0]`; der Nutzer löscht den Körper vorher selbst.
    plugin_document::publish(&mut ws);
    let mut d = ws.plugins.document.services();
    d.document_begin(FAELLE, "k", "K", true).unwrap();
    d.bodies_remove(FAELLE, ids[0]).unwrap();
    let t = ws.active_tab_mut();
    t.state.delete_feature(FeatureId(ids[0])).unwrap();
    t.observe_history(false);
    let verlauf = schritte(&ws);
    plugin_document::publish(&mut ws);
    assert_eq!(d.document_commit(FAELLE).unwrap_err(), "unknown-body");
    plugin_document::apply_commits(&mut ws);
    assert_eq!(schritte(&ws), verlauf, "nichts angelegt");
    // Langer Schritt ersetzt und entfernt `ids[1]`; der Nutzer hängt ein Feature daran.
    d.document_begin(FAELLE, "k", "K", true).unwrap();
    d.bodies_remove(FAELLE, ids[1]).unwrap();
    verschieben(&mut ws, ids[1]);
    let verlauf = schritte(&ws);
    plugin_document::publish(&mut ws);
    let e = d.document_commit(FAELLE).unwrap_err();
    assert!(e.starts_with("in-use: "), "{e}");
    plugin_document::apply_commits(&mut ws);
    assert_eq!(schritte(&ws), verlauf);
    assert_eq!(koerper(&ws), vec![(ids[1], FAELLE.to_string())]);
}

#[test]
fn step_summengrenze_sofort() {
    let (mut ws, _ctx) = arbeitsbereich("step-summe");
    let a = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-faelle/src/quader.step"),
    )
    .unwrap();
    let step = || {
        BodyRecipe::Step(StepRecipe {
            bytes: a.clone(),
            pose: Pose {
                r0: (1.0, 0.0, 0.0, 0.0),
                r1: (0.0, 1.0, 0.0, 0.0),
                r2: (0.0, 0.0, 1.0, 0.0),
            },
        })
    };
    // Die Dienste laufen hier im Test-Faden: die Grenze gilt für sie. Keine Form passt.
    plugin_document::publish(&mut ws);
    let mut d = ws.plugins.document.services();
    {
        let _grenze = planora_feature::limit_step_text_sum_for_tests(1);
        d.document_begin(FAELLE, "k", "K", false).unwrap();
        let e = d
            .bodies_insert(FAELLE, step(), props("A"), Vec::new())
            .unwrap_err();
        assert!(e.starts_with("invalid-recipe: "), "{e}");
        // Andere Körper gehen weiter.
        d.bodies_insert(FAELLE, wit_quader(5.0), props("Q"), Vec::new())
            .unwrap();
        d.document_rollback(FAELLE);
    }
    // Ohne Grenze angelegt; dann genau so groß wie die Tabelle: dieselbe Form passt noch (sie
    // zählt nicht doppelt), im Schritt wie gegen die Tabelle.
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    d.bodies_insert(FAELLE, step(), props("A"), Vec::new())
        .unwrap();
    d.document_commit(FAELLE).unwrap();
    plugin_document::apply_commits(&mut ws);
    let groesse: usize = ws
        .active_tab()
        .state
        .document
        .step_shape_table()
        .iter()
        .map(|s| s.text().len())
        .sum();
    let _grenze = planora_feature::limit_step_text_sum_for_tests(groesse);
    plugin_document::publish(&mut ws);
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    d.bodies_insert(FAELLE, step(), props("B"), Vec::new())
        .unwrap();
    d.bodies_insert(FAELLE, step(), props("C"), Vec::new())
        .unwrap();
    d.document_commit(FAELLE).unwrap();
    plugin_document::apply_commits(&mut ws);
    assert_eq!(koerper(&ws).len(), 3);
    assert_eq!(ws.active_tab().state.document.step_shape_table().len(), 1);
    // Eine Grenze unter der Tabelle lehnt jede neue STEP-Anleitung ab.
    let _enger = planora_feature::limit_step_text_sum_for_tests(groesse - 1);
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    let e = d
        .bodies_insert(FAELLE, step(), props("D"), Vec::new())
        .unwrap_err();
    assert!(e.starts_with("invalid-recipe: "), "{e}");
    d.document_rollback(FAELLE);
}

/// Die Kennungen aus der letzten Meldung „modell [a, b]“ (`on-model`); leer, wenn keine kam.
fn modell(meldungen: &[String]) -> Vec<u64> {
    let Some(m) = meldungen.iter().rev().find(|m| m.starts_with("modell [")) else {
        return Vec::new();
    };
    let inner = &m["modell [".len()..m.find(']').unwrap()];
    inner
        .split(',')
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.trim().parse().unwrap())
        .collect()
}

/// Ein Körper des Nutzers (Quader) mit festem Ursprung und Größe.
fn nutzer_quader(ws: &mut Workspace, origin: DVec3, size: DVec3) -> FeatureId {
    let t = ws.active_tab_mut();
    let id = t
        .state
        .add_feature(None, FeatureKind::Box { size, origin })
        .unwrap();
    t.observe_history(false);
    id
}

/// Index des Körpers des Features `id` in der Ansicht.
fn koerper_index(ws: &Workspace, id: FeatureId) -> usize {
    ws.active_tab()
        .state
        .bodies
        .iter()
        .position(|b| b.source.feature == id)
        .unwrap_or_else(|| panic!("Körper {id:?} nicht in der Ansicht"))
}

#[test]
fn verrechneter_koerper_ist_weg() {
    let (mut ws, ctx) = arbeitsbereich_mit("verrechnet", true);
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    assert_eq!(modell(&m), vec![id], "neu: on-model nennt ihn");
    // Der Quader des Nutzers ragt in den Plug-in-Körper (z 2 bis 4 liegt in beiden).
    let ziel = nutzer_quader(
        &mut ws,
        DVec3::new(-5.0, -5.0, 2.0),
        DVec3::new(20.0, 20.0, 10.0),
    );
    let _ = bild_meldungen(&mut ws, &ctx);
    let (a, b) = (koerper_index(&ws, ziel), koerper_index(&ws, FeatureId(id)));
    ws.active_tab_mut()
        .state
        .add_boolean(a, b, planora_kernel::BoolOp::Difference)
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let m = bild_meldungen(&mut ws, &ctx);
    let gemeldet = modell(&m);
    assert!(
        gemeldet.contains(&id),
        "der verrechnete Körper wird gemeldet: {m:?}"
    );
    assert!(
        gemeldet.contains(&ziel.0),
        "der Zielkörper hat einen neuen Stand: {m:?}"
    );
    // Er ist kein eigener Körper mehr.
    let m = fall(&mut ws, &ctx, "koerper-eigene", 0);
    assert!(kennungen(&m, "eigene").is_empty(), "keine eigenen: {m:?}");
    for name in ["koerper-ersetzen", "koerper-entfernen"] {
        let m = fall(&mut ws, &ctx, name, id);
        assert!(m.iter().any(|t| t == "unknown-body"), "{name}: {m:?}");
    }
    // Der Zielkörper bleibt ein Körper des Nutzers.
    let s = &ws.active_tab().state;
    assert!(s.document.plugin_body(ziel).is_none());
    assert_eq!(s.document.bodies_of_creator(ziel).len(), 1);
    assert!(s.document.bodies_of_creator(FeatureId(id)).is_empty());
    let m = fall(&mut ws, &ctx, "koerper-ersetzen", ziel.0);
    assert!(m.iter().any(|t| t == "unknown-body"), "{m:?}");
}

#[test]
fn verschobener_koerper_bleibt_eigen() {
    let (mut ws, ctx) = arbeitsbereich_mit("verschoben", true);
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    plugin_document::publish(&mut ws);
    let vorher = ws
        .plugins
        .document
        .services()
        .bodies_own(FAELLE)
        .unwrap()
        .remove(0);
    let _ = bild_meldungen(&mut ws, &ctx);
    verschieben(&mut ws, id);
    let m = bild_meldungen(&mut ws, &ctx);
    assert_eq!(modell(&m), vec![id], "Form geändert: {m:?}");
    let m = fall(&mut ws, &ctx, "koerper-eigene", 0);
    assert_eq!(kennungen(&m, "eigene"), vec![id], "weiter eigen");
    plugin_document::publish(&mut ws);
    let nachher = ws
        .plugins
        .document
        .services()
        .bodies_own(FAELLE)
        .unwrap()
        .remove(0);
    assert_eq!(nachher.id, id, "dieselbe Kennung");
    assert!(
        (nachher.min.0 - vorher.min.0 - 1.0).abs() < 1e-6
            && (nachher.max.0 - vorher.max.0 - 1.0).abs() < 1e-6,
        "die Hülle ist um 1 mm in x verschoben: {:?} -> {:?}",
        (vorher.min, vorher.max),
        (nachher.min, nachher.max)
    );
}

/// Das Plug-in merkt die Kennung des ersten Profils (Datenordner) und findet es wieder; ist die
/// Kurve gelöscht, meldet es `profil weg` (Warnung, kein Fehler).
#[test]
fn plugin_findet_gemerktes_profil_wieder() {
    let (mut ws, ctx) = arbeitsbereich_mit("profil-wieder", true);
    let s = &mut ws.active_tab_mut().state;
    let id = s
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    s.open_sketch(id).unwrap();
    let lines = s
        .session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(20.0, 10.0))
        .unwrap()
        .lines;
    s.close_sketch();
    let _ = bild_meldungen(&mut ws, &ctx);
    let m = fall(&mut ws, &ctx, "profil-key", 0);
    assert!(m.iter().any(|x| x.starts_with("key p1:")), "{m:?}");
    let m = fall(&mut ws, &ctx, "profil-wieder", 0);
    assert!(m.contains(&"profil da".to_string()), "{m:?}");
    let s = &mut ws.active_tab_mut().state;
    s.open_sketch(id).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .remove_curve(lines[1])
        .unwrap();
    s.close_sketch();
    let _ = bild_meldungen(&mut ws, &ctx);
    let m = fall(&mut ws, &ctx, "profil-wieder", 0);
    assert!(m.contains(&"profil weg".to_string()), "{m:?}");
}

// ---- Task 11: Bearbeiten über das Plug-in ---------------------------------------------------

/// Doppelklick im Baum, in der Leiste oder „Bearbeiten“ im Menü: `browser::edit`, dann liefert
/// die App im Bild die Wünsche ([`plugin_bodies::deliver_edits`]); danach die Meldungen.
fn bearbeiten(ws: &mut Workspace, ctx: &egui::Context, id: FeatureId) -> Vec<String> {
    planora_app::browser::edit(&mut ws.active_tab_mut().state, id);
    planora_app::plugin_bodies::deliver_edits(ws);
    bild_meldungen(ws, ctx)
}

fn namen_im_verlauf(ws: &Workspace) -> Vec<String> {
    ws.plugins
        .status
        .history()
        .map(|e| e.text.clone())
        .collect()
}

#[test]
fn doppelklick_ruft_on_edit_body() {
    let (mut ws, ctx) = arbeitsbereich("edit-ruf");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    assert_eq!(schritte(&ws), 1);
    planora_app::browser::edit(&mut ws.active_tab_mut().state, FeatureId(id));
    assert_eq!(
        ws.active_tab().state.plugin_edit_requests,
        vec![FeatureId(id)],
        "eingereiht statt edit_request"
    );
    assert!(ws.active_tab().state.edit_request.is_none());
    planora_app::plugin_bodies::deliver_edits(&mut ws);
    assert!(ws.active_tab().state.plugin_edit_requests.is_empty());
    let m = bild_meldungen(&mut ws, &ctx);
    // `koerper-einfuegen` speichert params „q“ (1 Byte).
    assert!(m.contains(&format!("bearbeiten {id} 1")), "{m:?}");
    assert_eq!(schritte(&ws), 1, "ohne commit kein Schritt");
}

#[test]
fn doppelklick_auf_verschobenen_koerper() {
    let (mut ws, ctx) = arbeitsbereich("edit-verschoben");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    let mv = verschieben(&mut ws, id);
    let doc = &ws.active_tab().state.document;
    let r = BodyRef {
        feature: mv,
        index: 0,
    };
    assert_eq!(doc.body_creator(r), FeatureId(id), "Ersteller des Körpers");
    let ziel = doc.naming_origin(r).feature;
    // Die Körperzeile bearbeitet über den Ersteller, nicht über das Verschieben.
    let ersteller = planora_app::browser::body_edit_id(doc, doc.body_creator(r), ziel);
    assert_eq!(ersteller, FeatureId(id));
    let vorher = schritte(&ws);
    let m = bearbeiten(&mut ws, &ctx, ersteller);
    assert!(m.contains(&format!("bearbeiten {id} 1")), "{m:?}");
    assert_eq!(schritte(&ws), vorher);
}

#[test]
fn ohne_plugin_meldung_in_der_statuszeile() {
    let (mut ws, ctx) = arbeitsbereich("edit-ohne");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    ws.plugins.host.set_enabled(FAELLE, false);
    bild(&mut ws, &ctx);
    assert!(!laeuft(&ws));
    let schritte_vorher = schritte(&ws);
    let (features, edits) = {
        let d = &ws.active_tab().state.document;
        (d.features().len(), d.edit_count())
    };
    let m = bearbeiten(&mut ws, &ctx, FeatureId(id));
    assert!(
        !m.iter().any(|x| x.starts_with("bearbeiten")),
        "kein Aufruf: {m:?}"
    );
    let text = planora_i18n::tr!(
        "plugin-body-owner-missing",
        name = ws.plugins.plugin_name(FAELLE)
    );
    assert!(text.contains("nicht läuft"), "{text}");
    assert_eq!(
        namen_im_verlauf(&ws).first(),
        Some(&text),
        "Statuszeile: {:?}",
        namen_im_verlauf(&ws)
    );
    let warnung = ws.plugins.status.history().next().unwrap();
    assert_eq!(
        warnung.level,
        planora_plugin_host::runtime::StatusLevel::Warning
    );
    assert_eq!(schritte(&ws), schritte_vorher);
    let d = &ws.active_tab().state.document;
    assert_eq!(d.features().len(), features);
    assert_eq!(d.edit_count(), edits, "Dokument unverändert");
    assert_eq!(&*d.plugin_body(FeatureId(id)).unwrap().params, b"q");
}

#[test]
fn bearbeiten_bei_offener_skizze_schliesst_sie_zuerst() {
    let (mut ws, ctx) = arbeitsbereich("edit-skizze");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    let s = &mut ws.active_tab_mut().state;
    let skizze = s
        .add_sketch(planora_feature::SketchPlane::Standard(
            planora_app::state::StandardPlane::XY,
        ))
        .unwrap();
    s.open_sketch(skizze).unwrap();
    assert_eq!(s.open_sketch_id(), Some(skizze));
    planora_app::browser::edit(s, FeatureId(id));
    assert_eq!(s.open_sketch_id(), None, "Skizze zuerst beendet");
    assert_eq!(s.plugin_edit_requests, vec![FeatureId(id)]);
    planora_app::plugin_bodies::deliver_edits(&mut ws);
    let m = bild_meldungen(&mut ws, &ctx);
    assert!(m.contains(&format!("bearbeiten {id} 1")), "{m:?}");
}

/// Der Dialog des Plug-ins nach „Bearbeiten“ eines `koerper-dialog`-Körpers.
fn dialog_offen(ws: &mut Workspace, ctx: &egui::Context) -> u64 {
    let m = fall(ws, ctx, "koerper-dialog", 0);
    let id = kennungen(&m, "koerper")[0];
    // Ohne `bild_meldungen`: das holt die Ereignisse (auch „Dialog öffnen“) vorher ab.
    ws.active_tab_mut().state.message = None;
    planora_app::browser::edit(&mut ws.active_tab_mut().state, FeatureId(id));
    planora_app::plugin_bodies::deliver_edits(ws);
    bild(ws, ctx);
    let m = ws.active_tab().state.message.clone().unwrap_or_default();
    assert!(m.contains(&format!("bearbeiten {id} 6")), "{m:?}");
    assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog des Plug-ins offen");
    assert_eq!(ws.plugins.dialogs[0].spec.id, "bearbeiten");
    id
}

#[test]
fn bearbeiten_abbrechen_hinterlaesst_nichts() {
    let (mut ws, ctx) = arbeitsbereich("edit-abbruch");
    let id = dialog_offen(&mut ws, &ctx);
    let vorher = schritte(&ws);
    let edits = ws.active_tab().state.document.edit_count();
    ws.plugins.host.dialog_event(
        FAELLE,
        "bearbeiten",
        planora_plugin_host::runtime::DialogEvent::Cancel,
    );
    plugin_document::apply_commits(&mut ws);
    let m = bild_meldungen(&mut ws, &ctx);
    assert!(m.contains(&"abgebrochen".to_string()), "{m:?}");
    assert_eq!(schritte(&ws), vorher, "kein Schritt ohne commit");
    assert_eq!(ws.active_tab().state.document.edit_count(), edits);
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.feature(FeatureId(id)).unwrap().name, "Quader");
    assert_eq!(&*doc.plugin_body(FeatureId(id)).unwrap().params, b"dialog");
}

#[test]
fn bearbeiten_ok_ersetzt_den_koerper_als_ein_schritt() {
    let (mut ws, ctx) = arbeitsbereich("edit-ok");
    let id = dialog_offen(&mut ws, &ctx);
    let vorher = schritte(&ws);
    ws.plugins.host.dialog_event(
        FAELLE,
        "bearbeiten",
        planora_plugin_host::runtime::DialogEvent::Ok(vec![]),
    );
    plugin_document::apply_commits(&mut ws);
    let m = bild_meldungen(&mut ws, &ctx);
    assert!(m.contains(&"bearbeitet".to_string()), "{m:?}");
    assert_eq!(schritte(&ws), vorher + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Deckel bearbeiten")
    );
    rueckgaengig(&mut ws);
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.feature(FeatureId(id)).unwrap().name, "Quader");
}

#[test]
fn verrechneter_plugin_koerper_behaelt_boolesches_ziel() {
    let (mut ws, ctx) = arbeitsbereich("edit-boolesch");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = kennungen(&m, "koerper")[0];
    let werkzeug = nutzer_quader(
        &mut ws,
        DVec3::new(-5.0, -5.0, 2.0),
        DVec3::new(20.0, 20.0, 10.0),
    );
    // Der Plug-in-Körper ist das Ziel, der Quader des Nutzers schneidet ihn.
    let (a, b) = (
        koerper_index(&ws, FeatureId(id)),
        koerper_index(&ws, werkzeug),
    );
    ws.active_tab_mut()
        .state
        .add_boolean(a, b, planora_kernel::BoolOp::Difference)
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    let doc = &ws.active_tab().state.document;
    let boolesch = doc.features().last().unwrap().id;
    let r = BodyRef {
        feature: boolesch,
        index: 0,
    };
    let (creator, ziel) = (doc.body_creator(r), doc.naming_origin(r).feature);
    assert_eq!(creator, FeatureId(id), "Ersteller ist der Plug-in-Körper");
    assert_eq!(
        ziel, boolesch,
        "Umbenennen/Unterdrücken/Löschen: das Boolesche Feature"
    );
    // Nur „Bearbeiten“ nimmt den Ersteller; `r.target` (= ziel) bleibt für den Rest.
    assert_eq!(
        planora_app::browser::body_edit_id(doc, creator, ziel),
        FeatureId(id)
    );
    assert_ne!(ziel, FeatureId(id));
    // Löschen der Zeile trifft das Boolesche Feature.
    let plan = planora_app::browser::delete_plan(&ws.active_tab().state, ziel);
    assert_eq!(plan.target, boolesch);
}

#[test]
fn nutzerkoerper_bearbeiten_bleibt_normal() {
    let (mut ws, _ctx) = arbeitsbereich("edit-nutzer");
    let q = nutzer_quader(
        &mut ws,
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(5.0, 5.0, 5.0),
    );
    let s = &mut ws.active_tab_mut().state;
    planora_app::browser::edit(s, q);
    assert_eq!(s.edit_request, Some(q), "normaler Dialog");
    assert!(s.plugin_edit_requests.is_empty());
}

// ---- Anzeige (Etappe 6, Task 12) -------------------------------------------------------------

use planora_app::browser::{BodyTreeEntry, body_tree};
use planora_app::plugin_look::{LookEdit, apply_look};

/// Die Farben der Eckpunkte jedes Körpers in der Szene, in der Reihenfolge der Körper.
fn szene_farben(ws: &Workspace) -> Vec<Vec<[f32; 4]>> {
    let s = &ws.active_tab().state;
    let mut start = 0;
    s.bodies
        .iter()
        .map(|b| {
            let n = b.mesh.positions.len();
            let farben = s.scene.face_vertices[start..start + n]
                .iter()
                .map(|v| v.color)
                .collect();
            start += n;
            farben
        })
        .collect()
}

/// Index des (sichtbaren) Körpers, den `creator` angelegt hat (auch nach einem Verschieben).
fn koerper_index_von_ersteller(ws: &Workspace, creator: FeatureId) -> usize {
    let s = &ws.active_tab().state;
    s.bodies
        .iter()
        .position(|b| s.document.body_creator(b.source) == creator)
        .expect("Körper des Erstellers")
}

#[test]
fn farbe_des_koerpers_in_der_szene() {
    let (mut ws, ctx) = arbeitsbereich("farbe-szene");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let nutzer = nutzer_quader(
        &mut ws,
        DVec3::new(50.0, 0.0, 0.0),
        DVec3::new(5.0, 5.0, 5.0),
    );
    let _ = bild_meldungen(&mut ws, &ctx);
    let (p, n) = (koerper_index(&ws, id), koerper_index(&ws, nutzer));
    let farben = szene_farben(&ws);
    // Der Körper des Plug-ins ist rot (`0xff0000ff`), der des Nutzers hat die Vorgabe.
    let rot = [1.0, 0.0, 0.0, 1.0];
    assert!(!farben[p].is_empty());
    assert!(farben[p].iter().all(|c| *c == rot), "Plug-in-Körper rot");
    let vorgabe = ws.active_tab().state.palette().face_base;
    assert!(
        farben[n].iter().all(|c| *c == vorgabe),
        "Nutzerkörper Vorgabe"
    );
    // Ein Verschieben ändert die Farbe nicht (folgt dem Ersteller).
    verschieben(&mut ws, id.0);
    let farben = szene_farben(&ws);
    let p = koerper_index_von_ersteller(&ws, id);
    assert!(farben[p].iter().all(|c| *c == rot), "verschoben bleibt rot");
}

#[test]
fn gleicher_ordner_ein_unterordner() {
    let (mut ws, ctx) = arbeitsbereich("ordner");
    let m = fall(&mut ws, &ctx, "koerper-zwei", 0);
    let ids = kennungen(&m, "koerper");
    assert_eq!(ids.len(), 2);
    nutzer_quader(
        &mut ws,
        DVec3::new(50.0, 0.0, 0.0),
        DVec3::new(5.0, 5.0, 5.0),
    );
    let _ = bild_meldungen(&mut ws, &ctx);
    let baum = body_tree(&ws.active_tab().state);
    let ordner: Vec<&BodyTreeEntry> = baum
        .iter()
        .filter(|e| matches!(e, BodyTreeEntry::Folder { .. }))
        .collect();
    assert_eq!(ordner.len(), 1, "ein Unterordner: {baum:?}");
    let BodyTreeEntry::Folder { owner, name, rows } = ordner[0] else {
        unreachable!()
    };
    assert_eq!((owner.as_str(), name.as_str()), (FAELLE, "Teile"));
    let namen: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(namen, ["Quader", "Platte"]);
    assert_eq!(rows[0].creator.0, ids[0]);
    // Der Körper des Nutzers steht als gewöhnliche Zeile daneben.
    assert_eq!(baum.len(), 2, "{baum:?}");
    assert!(
        baum.iter()
            .any(|e| matches!(e, BodyTreeEntry::Row(r) if r.hint.is_none()))
    );
}

#[test]
fn hinweis_ohne_plugin() {
    let (mut ws, ctx) = arbeitsbereich("hinweis");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let hinweis = |ws: &Workspace| {
        let baum = body_tree(&ws.active_tab().state);
        let rows: Vec<_> = baum
            .iter()
            .flat_map(|e| match e {
                BodyTreeEntry::Row(r) => vec![r.clone()],
                BodyTreeEntry::Folder { rows, .. } => rows.clone(),
            })
            .filter(|r| r.creator == id)
            .collect();
        assert_eq!(rows.len(), 1, "eine Zeile: {baum:?}");
        rows[0].hint.clone()
    };
    assert_eq!(hinweis(&ws), None, "das Plug-in läuft");
    // Abgeschaltet: Hinweis mit dem Namen des Plug-ins.
    ws.plugins.host.set_enabled(FAELLE, false);
    bild(&mut ws, &ctx);
    assert!(!laeuft(&ws));
    let name = ws.plugins.plugin_name(FAELLE);
    let erwartet = planora_i18n::tr!("plugin-body-owner-missing-tooltip", name = name.clone());
    assert!(
        erwartet.contains(&name) && erwartet.contains("läuft nicht"),
        "{erwartet}"
    );
    assert_eq!(hinweis(&ws), Some(erwartet));
    // Wieder an (gleiche Kennung): der Hinweis verschwindet.
    ws.plugins.host.set_enabled(FAELLE, true);
    warten(&mut ws, &ctx);
    assert!(laeuft(&ws));
    bild(&mut ws, &ctx);
    assert_eq!(hinweis(&ws), None, "das Plug-in läuft wieder");
}

#[test]
fn nutzerfarbe_gewinnt_bei_replace() {
    let (mut ws, ctx) = arbeitsbereich("nutzerfarbe");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let b = |ws: &Workspace| {
        ws.active_tab()
            .state
            .document
            .plugin_body(id)
            .unwrap()
            .clone()
    };
    let blau = [0.0, 0.0, 1.0, 1.0];
    let vorher = b(&ws);
    assert_eq!(vorher.color, Some(0xff00_00ff));
    assert!(!vorher.user_set.color && !vorher.user_set.folder);
    let verlauf = schritte(&ws);
    // Der Nutzer färbt den Körper blau: ein Rückgängig-Schritt, das Merkmal ist gesetzt.
    apply_look(
        &mut ws.active_tab_mut().state,
        id,
        LookEdit::Color(Some(0x0000_ffff)),
    )
    .unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(schritte(&ws), verlauf + 1, "ein Schritt");
    assert_eq!(
        ws.active_tab().undo_label().as_deref(),
        Some("Plug-in-Körper: Aussehen ändern")
    );
    assert_eq!(b(&ws).color, Some(0x0000_ffff));
    assert!(b(&ws).user_set.color);
    assert!(!b(&ws).user_set.folder, "der Ordner blieb unberührt");
    let i = koerper_index_von_ersteller(&ws, id);
    assert!(szene_farben(&ws)[i].iter().all(|c| *c == blau));
    // Das Plug-in ersetzt den Körper mit Grün und dem Ordner „Neu“: die Nutzerfarbe bleibt, der
    // Ordner (vom Nutzer nicht angefasst) wird der neue.
    let m = fall(&mut ws, &ctx, "koerper-ersetzen-ordner", id.0);
    assert!(m.is_empty(), "{m:?}");
    let nach = b(&ws);
    assert_eq!(nach.color, Some(0x0000_ffff), "Nutzerfarbe bleibt");
    assert_eq!(nach.folder.as_deref(), Some("Neu"), "neuer Ordner gilt");
    assert_eq!(nach.note.as_deref(), Some("neu"));
    let i = koerper_index_von_ersteller(&ws, id);
    assert!(szene_farben(&ws)[i].iter().all(|c| *c == blau));
    // Ändert der Nutzer nun den Ordner, übersteht auch er das nächste `replace`.
    apply_look(
        &mut ws.active_tab_mut().state,
        id,
        LookEdit::Folder("Mein Ordner".into()),
    )
    .unwrap();
    ws.active_tab_mut().observe_history(false);
    assert!(b(&ws).user_set.folder);
    let m = fall(&mut ws, &ctx, "koerper-ersetzen-ordner", id.0);
    assert!(m.is_empty(), "{m:?}");
    assert_eq!(b(&ws).folder.as_deref(), Some("Mein Ordner"));
    // Dasselbe `replace` noch einmal ändert nichts und macht keinen neuen Schritt.
    assert_eq!(schritte(&ws), verlauf + 3, "Farbe, replace, Ordner");
    // Rückgängig nimmt jede Änderung des Nutzers einzeln zurück.
    rueckgaengig(&mut ws); // der Ordner des Nutzers
    assert!(!b(&ws).user_set.folder, "Merkmal des Ordners zurück");
    assert_eq!(b(&ws).folder.as_deref(), Some("Neu"));
    assert!(b(&ws).user_set.color, "Farbe des Nutzers noch gesetzt");
    rueckgaengig(&mut ws); // das erste replace
    assert_eq!(b(&ws).folder.as_deref(), Some("Teile"));
    assert_eq!(b(&ws).color, Some(0x0000_ffff), "Nutzerfarbe bleibt");
    rueckgaengig(&mut ws); // die Farbe des Nutzers
    assert_eq!(b(&ws).color, Some(0xff00_00ff));
    assert!(!b(&ws).user_set.color);
    assert_eq!(schritte(&ws), verlauf);
}

#[test]
fn bemerkung_in_der_stueckliste() {
    use planora_drawing::sheet_info::FieldValue;
    use planora_drawing::{BodyKey, RowOverride};
    let (mut ws, ctx) = arbeitsbereich("stueckliste");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let zelle = |ws: &Workspace| ws.active_tab().state.document.parts_cells()[0][4].clone();
    // Die Bemerkung des Plug-ins füllt die Spalte.
    assert_eq!(zelle(&ws), "Prüfkörper aus Test-Fälle");
    // Ein eigener Text des Nutzers gewinnt; wieder „Auto“ zeigt die Bemerkung wieder.
    let key = BodyKey {
        feature: id.0,
        index: 0,
    };
    ws.active_tab_mut()
        .state
        .document
        .set_parts_override(
            key,
            RowOverride {
                note: FieldValue::Text("Eigener Text".into()),
                ..RowOverride::default()
            },
        )
        .unwrap();
    assert_eq!(zelle(&ws), "Eigener Text");
    ws.active_tab_mut()
        .state
        .document
        .set_parts_override(key, RowOverride::default())
        .unwrap();
    assert_eq!(zelle(&ws), "Prüfkörper aus Test-Fälle");
    // Eine lange Bemerkung wird ganz gespeichert (1000 Zeichen), in der Liste aber gekürzt.
    let lang = format!("{}Ende", "x".repeat(996));
    assert_eq!(lang.chars().count(), 1000);
    apply_look(
        &mut ws.active_tab_mut().state,
        id,
        LookEdit::Note(lang.clone()),
    )
    .unwrap();
    let gespeichert = |ws: &Workspace| {
        ws.active_tab()
            .state
            .document
            .plugin_body(id)
            .unwrap()
            .note
            .clone()
    };
    assert_eq!(gespeichert(&ws).as_deref(), Some(lang.as_str()));
    let z = zelle(&ws);
    assert_eq!(
        z.chars().count(),
        planora_drawing::parts::MAX_PARTS_NOTE_CHARS
    );
    assert!(z.ends_with('…') && z.starts_with("xxxx"), "{z}");
    // Mehr als 1000 Zeichen lehnt `apply_look` ab, die Bemerkung bleibt.
    let zu_lang = "y".repeat(1001);
    assert!(apply_look(&mut ws.active_tab_mut().state, id, LookEdit::Note(zu_lang)).is_err());
    assert_eq!(gespeichert(&ws).as_deref(), Some(lang.as_str()));
    // Ohne Bemerkung bleibt die Zelle leer.
    apply_look(
        &mut ws.active_tab_mut().state,
        id,
        LookEdit::Note(String::new()),
    )
    .unwrap();
    assert_eq!(zelle(&ws), "");
}

#[test]
fn dokument_ohne_plugin_oeffnen_rechnen_speichern() {
    use planora_app::state::AppState;
    use planora_feature::FeatureStatus;
    use planora_project::{decode_version, encode_version};
    let (mut ws, ctx) = arbeitsbereich("ohne-plugin");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let text = encode_version(&ws.active_tab().state.snapshot()).unwrap();
    // Öffnen ohne Plug-in: ein Zustand, der nichts von Plug-ins weiß.
    let mut s = AppState::from_snapshot(decode_version(&text, "x.json").unwrap()).unwrap();
    assert!(s.plugin_owners.is_empty());
    let alle_ok = |s: &AppState| {
        s.document
            .features()
            .iter()
            .all(|f| f.status == FeatureStatus::Ok)
    };
    assert!(alle_ok(&s));
    assert_eq!(s.bodies.len(), 1);
    // Der Hinweis steht (das Plug-in läuft nicht), der Körper ist unverändert da.
    let baum = body_tree(&s);
    let hinweis = baum.iter().find_map(|e| match e {
        BodyTreeEntry::Folder { rows, .. } => rows.first().and_then(|r| r.hint.clone()),
        BodyTreeEntry::Row(r) => r.hint.clone(),
    });
    assert!(
        hinweis.is_some_and(|h| h.contains("läuft nicht")),
        "{baum:?}"
    );
    // Verschieben und eine Bohrung (Zylinder abziehen) rechnen ohne das Plug-in.
    s.add_feature(
        Some("Verschieben"),
        FeatureKind::Move {
            body: BodyRef {
                feature: id,
                index: 0,
            },
            delta: DVec3::X,
        },
    )
    .unwrap();
    assert!(alle_ok(&s), "nach dem Verschieben");
    let zyl = s
        .add_feature(
            Some("Bohrung"),
            FeatureKind::Cylinder {
                radius: 1.0,
                height: 20.0,
                origin: DVec3::new(6.0, 5.0, -5.0),
            },
        )
        .unwrap();
    let a = s
        .bodies
        .iter()
        .position(|b| s.document.body_creator(b.source) == id)
        .unwrap();
    let b = s
        .bodies
        .iter()
        .position(|b| b.source.feature == zyl)
        .unwrap();
    s.add_boolean(a, b, planora_kernel::BoolOp::Difference)
        .unwrap();
    assert!(alle_ok(&s), "nach der Bohrung");
    // Speichern, wieder öffnen: alles Ok, `params` und Eigenschaften unverändert.
    let neu = encode_version(&s.snapshot()).unwrap();
    let s2 = AppState::from_snapshot(decode_version(&neu, "y.json").unwrap()).unwrap();
    assert!(alle_ok(&s2), "nach dem erneuten Öffnen");
    let alt = ws.active_tab().state.document.plugin_body(id).unwrap();
    let nach = s2.document.plugin_body(id).unwrap();
    assert_eq!(&*nach.params, &*alt.params);
    assert_eq!(&*nach.params, b"q");
    assert_eq!(nach, alt, "Körper bis auf das Letzte gleich");
    assert_eq!(s2.document.feature(id).unwrap().name, "Quader");
}

#[test]
fn art_und_symbol_folgen_der_bauanleitung() {
    use planora_app::history_bar::steps;
    use planora_app::icons::FeatureIcon;
    use planora_app::state::BodyKind;
    let (mut ws, ctx) = arbeitsbereich("art");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let s = &ws.active_tab().state;
    // Eine Extrusion: Art „Extrusion“ (nicht „Vereinigt“) und dasselbe Symbol in Baum und Verlauf.
    let i = koerper_index(&ws, id);
    assert_eq!(s.bodies[i].kind, BodyKind::Extrusion);
    let feature = s.document.feature(id).unwrap();
    assert_eq!(
        FeatureIcon::of(&feature.kind),
        FeatureIcon::Body(BodyKind::Extrusion)
    );
    // Der Verlauf zeigt den Eintrag mit dem Namen des Features und nennt das Plug-in.
    let schritte = steps(s);
    let eintrag = schritte.iter().find(|v| v.id == id).expect("Schritt");
    assert_eq!(eintrag.name, "Quader");
    assert_eq!(eintrag.plugin.as_deref(), Some(FAELLE));
    // Das Plug-in bringt kein Symbol mit: die App zeichnet das allgemeine Plug-in-Symbol.
    assert!(
        s.plugin_owners
            .get(FAELLE)
            .is_some_and(|o| o.running && o.icon.is_none()),
        "{:?}",
        s.plugin_owners
    );
}

#[test]
fn nutzerbemerkung_gewinnt_bei_replace() {
    let (mut ws, ctx) = arbeitsbereich("nutzerbemerkung");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let b = |ws: &Workspace| {
        ws.active_tab()
            .state
            .document
            .plugin_body(id)
            .unwrap()
            .clone()
    };
    assert!(!b(&ws).user_set.note);
    apply_look(
        &mut ws.active_tab_mut().state,
        id,
        LookEdit::Note("Meine Bemerkung".into()),
    )
    .unwrap();
    ws.active_tab_mut().observe_history(false);
    assert!(b(&ws).user_set.note, "Merkmal der Bemerkung gesetzt");
    // Das Plug-in ersetzt den Körper mit der Bemerkung „neu“: die des Nutzers bleibt.
    let m = fall(&mut ws, &ctx, "koerper-ersetzen-ordner", id.0);
    assert!(m.is_empty(), "{m:?}");
    assert_eq!(b(&ws).note.as_deref(), Some("Meine Bemerkung"));
    assert_eq!(
        ws.active_tab().state.document.parts_cells()[0][4],
        "Meine Bemerkung"
    );
}

#[test]
fn vorgabe_bringt_die_farbe_des_plugins_zurueck() {
    let (mut ws, ctx) = arbeitsbereich("vorgabe");
    let m = fall(&mut ws, &ctx, "koerper-einfuegen", 0);
    let id = FeatureId(kennungen(&m, "koerper")[0]);
    let b = |ws: &Workspace| {
        ws.active_tab()
            .state
            .document
            .plugin_body(id)
            .unwrap()
            .clone()
    };
    apply_look(
        &mut ws.active_tab_mut().state,
        id,
        LookEdit::Color(Some(0x0000_ffff)),
    )
    .unwrap();
    assert!(b(&ws).user_set.color);
    // „Vorgabe“: keine Farbe, das Merkmal fällt, die Ansicht zeigt die Vorgabe der Palette.
    apply_look(&mut ws.active_tab_mut().state, id, LookEdit::Color(None)).unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(b(&ws).color, None);
    assert!(!b(&ws).user_set.color);
    let i = koerper_index_von_ersteller(&ws, id);
    let vorgabe = ws.active_tab().state.palette().face_base;
    assert!(szene_farben(&ws)[i].iter().all(|c| *c == vorgabe));
    // Das nächste `replace` bringt die Farbe des Plug-ins (grün) zurück.
    let m = fall(&mut ws, &ctx, "koerper-ersetzen-ordner", id.0);
    assert!(m.is_empty(), "{m:?}");
    assert_eq!(b(&ws).color, Some(0x00ff_00ff));
    let i = koerper_index_von_ersteller(&ws, id);
    assert!(
        szene_farben(&ws)[i]
            .iter()
            .all(|c| *c == [0.0, 1.0, 0.0, 1.0])
    );
}

/// Ein Netzkörper des Plug-ins `FAELLE` direkt im Dokument (Tetraeder, Lage `offset`), danach
/// der Verlauf beobachtet.
fn plugin_netz(ws: &mut Workspace, offset: DVec3, replace: Option<u64>) -> u64 {
    let t = ws.active_tab_mut();
    let id = replace.unwrap_or_else(|| t.state.document.next_id());
    let body = NewPluginBody {
        recipe: NewRecipe::Mesh {
            mesh: std::sync::Arc::new(planora_exchange::ExchangeMesh {
                positions: vec![
                    [0.0, 0.0, 0.0],
                    [10.0, 0.0, 0.0],
                    [0.0, 10.0, 0.0],
                    [0.0, 0.0, 10.0],
                ],
                indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
            }),
            rotation: planora_math::DQuat::IDENTITY,
            offset,
        },
        color: None,
        folder: None,
        note: None,
        params: b"netz".to_vec().into(),
        probe: None,
    };
    let op = match replace {
        None => PluginBodyOp::Insert {
            id: FeatureId(id),
            name: "Netz".into(),
            body,
        },
        Some(_) => PluginBodyOp::Replace {
            id: FeatureId(id),
            name: "Netz".into(),
            body,
        },
    };
    t.state
        .document
        .apply_plugin_bodies(FAELLE, "Test-Fälle", vec![op])
        .unwrap();
    t.state.refresh();
    t.observe_history(false);
    id
}

/// Lage des Netzkörpers des Features `id` in der Ansicht.
fn netz_lage(ws: &Workspace, id: u64) -> planora_exchange::MeshTransform {
    let i = koerper_index(ws, FeatureId(id));
    ws.active_tab()
        .state
        .mesh_transform(i)
        .expect("Netz-Körper")
}

/// Ruling 20: Ein Plug-in-Netzkörper lässt sich verschieben (Ziehen wie Positionsfeld), jede
/// Änderung ist ein Rückgängig-Schritt, der Maßstab bleibt 1 und ein `replace` des Plug-ins
/// lässt die Lage des Nutzers stehen.
#[test]
fn plugin_netz_verschieben_rueckgaengig_replace_behaelt_lage() {
    use planora_feature::FieldKey;
    let mut ws = Workspace::new(None, Config::default());
    let id = plugin_netz(&mut ws, DVec3::new(0.0, 0.0, 5.0), None);
    let start = schritte(&ws);
    let i = koerper_index(&ws, FeatureId(id));
    assert!(ws.active_tab().state.is_mesh(i));
    // Verschieben (wie das Ziehen in der Ansicht): ein Schritt, die Lage gilt.
    let mut t = netz_lage(&ws, id);
    t.offset += DVec3::new(15.0, 0.0, 0.0);
    ws.active_tab_mut().state.set_mesh_transform(i, t).unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(schritte(&ws), start + 1);
    assert_eq!(netz_lage(&ws, id).offset, DVec3::new(15.0, 0.0, 5.0));
    // Der Maßstab bleibt 1: abgelehnt, nichts ändert sich.
    let gross = planora_exchange::MeshTransform { scale: 2.0, ..t };
    assert!(
        ws.active_tab_mut()
            .state
            .set_mesh_transform(i, gross)
            .is_err()
    );
    ws.active_tab_mut().observe_history(false);
    assert_eq!(schritte(&ws), start + 1);
    assert_eq!(netz_lage(&ws, id).scale, 1.0);
    // Das Positionsfeld x wirkt (kein „state-field-no-formula“), der Maßstab ist kein Feld.
    ws.active_tab_mut()
        .state
        .set_mesh_formula(i, FieldKey::X, "20")
        .unwrap();
    ws.active_tab_mut().observe_history(false);
    assert_eq!(schritte(&ws), start + 2);
    assert_eq!(netz_lage(&ws, id).offset, DVec3::new(20.0, 0.0, 5.0));
    assert!(
        ws.active_tab_mut()
            .state
            .set_mesh_formula(i, FieldKey::Massstab, "2")
            .is_err()
    );
    // Rückgängig: Schritt für Schritt zurück bis zur Lage der Bauanleitung.
    rueckgaengig(&mut ws);
    assert_eq!(netz_lage(&ws, id).offset, DVec3::new(15.0, 0.0, 5.0));
    rueckgaengig(&mut ws);
    assert_eq!(netz_lage(&ws, id).offset, DVec3::new(0.0, 0.0, 5.0));
    let doc = &ws.active_tab().state.document;
    assert_eq!(doc.plugin_body(FeatureId(id)).unwrap().user_pose, None);
    // Wieder verschieben, dann ersetzt das Plug-in den Körper mit neuer Lage: die des Nutzers
    // bleibt.
    let i = koerper_index(&ws, FeatureId(id));
    let t = planora_exchange::MeshTransform {
        offset: DVec3::new(-8.0, 3.0, 5.0),
        ..netz_lage(&ws, id)
    };
    ws.active_tab_mut().state.set_mesh_transform(i, t).unwrap();
    ws.active_tab_mut().observe_history(false);
    plugin_netz(&mut ws, DVec3::new(0.0, 0.0, 40.0), Some(id));
    assert_eq!(netz_lage(&ws, id).offset, DVec3::new(-8.0, 3.0, 5.0));
    let b = ws
        .active_tab()
        .state
        .document
        .plugin_body(FeatureId(id))
        .unwrap()
        .clone();
    assert!(
        matches!(b.recipe, planora_feature::PluginRecipe::Mesh { offset, .. } if offset.z == 40.0)
    );
}

/// Deferred T6: Dieselbe STEP-Form in sieben Schritten eines Aufrufs zählt in der Tabelle der
/// Dienste nur einmal; kein falsches `invalid-recipe: … MB`.
#[test]
fn dieselbe_step_form_in_sieben_schritten() {
    let (mut ws, _ctx) = arbeitsbereich("step-sieben");
    let a = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/test-faelle/src/quader.step"),
    )
    .unwrap();
    let step = || {
        BodyRecipe::Step(StepRecipe {
            bytes: a.clone(),
            pose: Pose {
                r0: (1.0, 0.0, 0.0, 0.0),
                r1: (0.0, 1.0, 0.0, 0.0),
                r2: (0.0, 0.0, 1.0, 0.0),
            },
        })
    };
    let probe = planora_feature::step_shape_from_bytes(&a).unwrap();
    // Platz für drei Formen dieser Größe: Doppelt gezählt schlüge der fünfte Schritt fehl.
    let _grenze = planora_feature::limit_step_text_sum_for_tests(3 * probe.text().len());
    plugin_document::publish(&mut ws);
    let mut d = ws.plugins.document.services();
    for i in 0..7 {
        d.document_begin(FAELLE, "k", "K", false).unwrap();
        d.bodies_insert(FAELLE, step(), props(&format!("S{i}")), Vec::new())
            .unwrap_or_else(|e| panic!("Schritt {i}: {e}"));
        d.document_commit(FAELLE)
            .unwrap_or_else(|e| panic!("Schritt {i}: {e}"));
    }
    plugin_document::apply_commits(&mut ws);
    assert_eq!(koerper(&ws).len(), 7);
    assert_eq!(ws.active_tab().state.document.step_shape_table().len(), 1);
}

/// Important 2: Die Körperangaben der Dienste (Besitz, Stand, in Benutzung, `own`) werden nur
/// neu gerechnet, wenn sich das Dokument geändert hat, nicht in jedem Bild.
#[test]
fn unveraenderter_stand_rechnet_nicht_neu() {
    let mut ws = Workspace::new(None, Config::default());
    plugin_netz(&mut ws, DVec3::ZERO, None);
    fremder_koerper(&mut ws);
    plugin_document::publish(&mut ws);
    let n = ws.plugins.document.body_scans();
    for _ in 0..5 {
        plugin_document::publish(&mut ws);
    }
    assert_eq!(
        ws.plugins.document.body_scans(),
        n,
        "gleicher Stand: nichts gerechnet"
    );
    // Eine Änderung am Dokument (Feature des Nutzers): einmal neu, danach wieder nicht.
    nutzer_quader(&mut ws, DVec3::new(50.0, 0.0, 0.0), DVec3::splat(5.0));
    plugin_document::publish(&mut ws);
    plugin_document::publish(&mut ws);
    assert_eq!(ws.plugins.document.body_scans(), n + 1);
    // Rückgängig ist ebenfalls eine Änderung.
    rueckgaengig(&mut ws);
    plugin_document::publish(&mut ws);
    assert_eq!(ws.plugins.document.body_scans(), n + 2);
}

// Restpunkte Task 14: Summengrenze der Plug-in-Netze über die Dienste, Überschneidung über das
// echte Plug-in.

/// Ein Netz-Tetraeder (4 Punkte, 12 Indizes: 96 Bytes) als Anleitung der Schnittstelle.
fn wit_netz() -> BodyRecipe {
    BodyRecipe::Mesh(planora_plugin_host::runtime::MeshRecipe {
        points: vec![
            (0.0, 0.0, 0.0),
            (10.0, 0.0, 0.0),
            (0.0, 10.0, 0.0),
            (0.0, 0.0, 10.0),
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        pose: Pose {
            r0: (1.0, 0.0, 0.0, 0.0),
            r1: (0.0, 1.0, 0.0, 0.0),
            r2: (0.0, 0.0, 1.0, 0.0),
        },
    })
}

const NETZ_BYTES: usize = 4 * 12 + 12 * 4;

/// `insert` und `replace` lehnen mit `step-too-large` ab, wenn die Netze der Plug-in-Körper im
/// Dokument über die Summengrenze wüchsen (Bestand im Dokument plus offene Änderungen des
/// Schritts); `commit` prüft nach, wenn sich die Grenze danach ändert. Nichts bleibt zurück.
#[test]
fn netz_summengrenze_bei_insert_replace_und_commit() {
    let (mut ws, _ctx) = arbeitsbereich("netz-summe");
    // Bestand: ein Plug-in-Netz im Dokument.
    let bestand = plugin_netz(&mut ws, DVec3::ZERO, None);
    plugin_document::publish(&mut ws);
    let _g = planora_feature::limit_document_mesh_for_tests(2 * NETZ_BYTES);
    let mut d = ws.plugins.document.services();
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    // Das zweite Netz passt genau, das dritte nicht (Bestand und offener Schritt zählen).
    let zwei = d
        .bodies_insert(FAELLE, wit_netz(), props("Zwei"), Vec::new())
        .unwrap();
    let e = d
        .bodies_insert(FAELLE, wit_netz(), props("Drei"), Vec::new())
        .unwrap_err();
    assert!(e.starts_with("step-too-large: "), "{e}");
    // Ein Quader ohne Netz geht trotzdem.
    d.bodies_insert(FAELLE, wit_quader(5.0), props("Quader"), Vec::new())
        .unwrap();
    // Ein Netz durch ein Netz ersetzen ändert die Summe nicht.
    d.bodies_replace(FAELLE, zwei, wit_netz(), props("Zwei"), Vec::new())
        .unwrap();
    // Die Grenze sinkt vor dem `commit`: abgelehnt, nichts angelegt.
    drop(_g);
    let _g = planora_feature::limit_document_mesh_for_tests(NETZ_BYTES);
    let schritte_vorher = schritte(&ws);
    // Der gemerkte Stand des Tabs kennt das Netz im Bestand: der Schritt würde wachsen.
    let e = d.document_commit(FAELLE).unwrap_err();
    assert!(e.starts_with("step-too-large: "), "{e}");
    plugin_document::apply_commits(&mut ws);
    assert_eq!(schritte(&ws), schritte_vorher, "nichts angelegt");
    assert_eq!(koerper(&ws), vec![(bestand, FAELLE.to_string())]);
    // Liegt der Bestand über der Grenze, darf ein Ersetzen das Netz verkleinern (Quader).
    drop(_g);
    let _g = planora_feature::limit_document_mesh_for_tests(NETZ_BYTES / 2);
    plugin_document::publish(&mut ws);
    let mut d = ws.plugins.document.services();
    d.document_begin(FAELLE, "k", "K", false).unwrap();
    d.bodies_replace(FAELLE, bestand, wit_quader(5.0), props("Q"), Vec::new())
        .unwrap();
    d.document_commit(FAELLE).unwrap();
    plugin_document::apply_commits(&mut ws);
    assert_eq!(koerper(&ws), vec![(bestand, FAELLE.to_string())]);
    let doc = &ws.active_tab().state.document;
    assert!(doc.plugin_mesh_table().is_empty(), "das Netz wurde ersetzt");
}

/// Die Überschneidung zweier Körper läuft durch das echte Plug-in (`model.interference`, Fall 17
/// `koerper-ueberschneidung` von `test-faelle`): zwei Körper am selben Ort (Querschnitt 10 × 10
/// mit Dreieck- und Kreisloch, Dicke 5 und 3) überschneiden sich auf 3 mm Dicke; mit weniger als
/// zwei Körpern meldet der Fall den Fehler.
#[test]
fn interference_through_app() {
    let (mut ws, ctx) = arbeitsbereich_mit("ueberschneidung", true);
    let m = fall(&mut ws, &ctx, "koerper-ueberschneidung", 0);
    assert!(
        m.iter().any(|t| t.starts_with("Fehler")
            || t.contains("weniger als zwei Körper")
            || t.contains("less than two")),
        "ohne Körper: {m:?}"
    );
    let m = fall(&mut ws, &ctx, "koerper-zwei", 0);
    assert_eq!(kennungen(&m, "koerper").len(), 2);
    let m = fall(&mut ws, &ctx, "koerper-ueberschneidung", 0);
    let wert = m
        .iter()
        .find_map(|t| t.strip_prefix("ueberschneidung "))
        .unwrap_or_else(|| panic!("keine Meldung „ueberschneidung …“: {m:?}"));
    let v: f64 = wert.parse().unwrap_or_else(|_| panic!("kein Wert: {wert}"));
    // Querschnitt: 10 × 10 ohne das Dreieck (Fläche 2) und die Bohrung (Radius 1), 3 mm gemeinsam.
    let soll = (100.0 - 2.0 - std::f64::consts::PI) * 3.0;
    assert!(
        (v - soll).abs() < 1e-3,
        "Überschneidung {v}, erwartet {soll}"
    );
    // Der Abstand (Fall 16) der sich überschneidenden Körper ist 0.
    let m = fall(&mut ws, &ctx, "koerper-abstand", 0);
    let wert = m
        .iter()
        .find_map(|t| t.strip_prefix("abstand "))
        .unwrap_or_else(|| panic!("keine Meldung „abstand …“: {m:?}"));
    assert!(wert.parse::<f64>().unwrap().abs() < 1e-6, "{wert}");
}
