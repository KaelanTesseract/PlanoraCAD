//! Laufender Befehl, OK und Abbrechen von außen (TP 8 E3, Spec §5.2): Das zuletzt begonnene
//! Befehlsfenster, der Wahlmodus ohne Fenster, ein Zeichen- oder Navigationswerkzeug läuft;
//! Material, Darstellung, Parameter, Eigenschaften, Einstellungen, Projekte und Ergebnislisten
//! nicht. OK wirkt wie Enter, Abbrechen wie Esc an der Stelle des Befehls; ein Befehl bleibt ein
//! Rückgängig-Schritt, ein Abbruch hinterlässt nichts.

mod common;

use eframe::App as _;
use egui::{Event, Key, Modifiers, Pos2, Rect, Vec2, vec2};
use planora_app::app::PlanoraApp;
use planora_app::command_catalog::availability;
use planora_app::commands::{self, Origin};
use planora_app::detach::DIALOG_KEYS;
use planora_app::dialog::{Dialog, DialogSize};
use planora_app::keymap::Action;
use planora_app::running_command::{
    Confirm, NOT_COMMANDS, RunningCommand, RunningKind, is_command_key,
};
use planora_app::sketch_state::Tool;
use planora_app::state::AppState;
use planora_app::workspace::{DocTab, Workspace};
use planora_app::{fonts, theme};
use planora_feature::{FeatureId, SketchPlane, StandardPlane};
use planora_i18n::{english, german, with_lang};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;

const SIZE: Vec2 = vec2(1920.0, 1080.0);

/// Die Befehlsfenster nach ihrem Platz in `DIALOG_KEYS` (Spec §5.2: Features, Konstruktion,
/// Einfügen, Messen, Prüfen, Skizzenbefehle mit Fenster, Plug-in-Befehle). Spätere Fenster (etwa
/// die Auswahlwerkzeuge, Tasks 10–14) kommen hier dazu.
const COMMAND_WINDOWS: &[&str] = &[
    "move_bodies",
    "align",
    "scale_bodies",
    "boolean",
    "box",
    "cylinder",
    "sphere",
    "cone",
    "extrude",
    "revolve",
    "hole",
    "shell",
    "offset_face",
    "press_pull",
    "replace_face",
    "thread",
    "split_body",
    "split_face",
    "silhouette_split",
    "taper",
    "pattern",
    "mirror_bodies",
    "fillet",
    "chamfer",
    "edit_box",
    "edit_cylinder",
    "edit_sphere",
    "edit_cone",
    "edit_extrude",
    "edit_revolve",
    "edit_fillet",
    "edit_chamfer",
    "edit_feature",
    "construct",
    // Benutzerkoordinatensystem (TP 7 E3, mit master eingemergt).
    "ucs",
    "measure",
    "center_of_mass",
    "section_analysis",
    "interference",
    "zebra",
    "draft",
    "accessibility",
    "curvature_map",
    "min_radius",
    "isocurves",
    "curvature_comb",
    "select_by_name",
    "select_by_boundary",
    "select_by_size",
    "select_seed_boundary",
    "insert_dxf",
    "insert_svg",
    "canvas",
    "sketch_project_to_surface",
    "sketch_intersection_curve",
    "sketch_spun_profile",
    "sketch_isoparametric",
    "plugin_dialog",
];

// ---- Hilfen ---------------------------------------------------------------------------------

fn key(k: Key) -> Event {
    Event::Key {
        key: k,
        physical_key: Some(k),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn ws() -> Workspace {
    let root = common::temp_root("planora-running-command");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    w.config_path = root.join("config.toml");
    w
}

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new(w: Workspace) -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(w),
            time: 0.0,
        };
        rig.settle();
        rig
    }

    fn tab(&mut self) -> &mut DocTab {
        self.app.ws_mut().active_tab_mut()
    }

    fn st(&mut self) -> &mut AppState {
        &mut self.tab().state
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    fn press(&mut self, k: Key) {
        self.frame(vec![key(k)]);
        self.settle();
    }

    /// Führt `a` wie aus dem Menü aus und lässt die Fenster sich zeigen.
    fn run(&mut self, a: Action) {
        commands::run_action_from(self.app.ws_mut(), a, Origin::Menu);
        self.settle();
    }

    fn running(&mut self) -> Option<RunningCommand> {
        self.st().running_command()
    }

    fn running_key(&mut self) -> Option<&'static str> {
        self.st().running_window_key()
    }

    fn steps(&mut self) -> usize {
        self.tab().history().undo_len()
    }

    fn features(&mut self) -> usize {
        self.st().document.features().len()
    }
}

/// Ein Quader (Körper zum Prüfen und Verrunden) und eine fertige Skizze mit Rechteck.
fn model_ws() -> (Workspace, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(30.0, 0.0), DVec2::new(40.0, 10.0))
        .unwrap();
    s.close_sketch();
    s.selected_feature = Some(sk);
    w.observe_history(false);
    (w, sk)
}

/// Ein Quader und eine offene, leere Skizze auf XY.
fn sketch_open_ws() -> Workspace {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    s.create_box(DVec3::splat(20.0)).unwrap();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    w.observe_history(false);
    w
}

/// Öffnet „Extrudieren“ für die gewählte Skizze (Taste E) und prüft, dass es läuft.
fn extrude_rig() -> Rig {
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.press(Key::E);
    assert!(rig.tab().dialog.is_some(), "Fenster „Extrudieren“ offen");
    assert_eq!(rig.running_key(), Some("extrude"));
    assert!(rig.running().unwrap().ok_ready, "mit Profil bereit");
    rig
}

// ---- Tests ----------------------------------------------------------------------------------

#[test]
fn material_window_is_not_a_command() {
    assert!(!is_command_key("material"));
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.run(Action::PhysicalMaterial);
    assert!(
        rig.tab().material_dialog.is_some(),
        "Fenster „Material“ offen"
    );
    assert_eq!(rig.running(), None);
    // Grau mit Grund in beiden Sprachen.
    for a in [Action::MarkingOk, Action::MarkingCancel] {
        let de = with_lang(&german(), || availability(rig.app.ws_mut(), a));
        let en = with_lang(&english(), || availability(rig.app.ws_mut(), a));
        assert_eq!(de, Err("Es läuft kein Befehl".to_string()), "{a:?}");
        assert_eq!(en, Err("No command is running".to_string()), "{a:?}");
    }
}

#[test]
fn last_opened_window_wins() {
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.run(Action::Measure);
    assert_eq!(rig.running_key(), Some("measure"));
    rig.run(Action::Fillet);
    assert!(rig.tab().blend_dialog.is_some());
    assert_eq!(
        rig.running_key(),
        Some("fillet"),
        "Verrunden zuletzt begonnen"
    );

    // Zwei laufen zugleich: In der Skizze bleibt die Linie, während Messen offen ist. Abbrechen
    // gilt nur dem zuletzt begonnenen: Messen schließt, die Linie läuft weiter.
    let mut rig = Rig::new(sketch_open_ws());
    rig.run(Action::SketchLine);
    rig.run(Action::Measure);
    assert!(rig.tab().measure_dialog.is_some());
    assert_eq!(rig.running_key(), Some("measure"));
    rig.st().request_confirm(Confirm::Cancel);
    rig.settle();
    assert!(rig.tab().measure_dialog.is_none());
    let tool = rig.st().sketch_session.as_ref().map(|se| se.tool);
    assert_eq!(tool, Some(Tool::Line), "Linie läuft weiter");
    assert_eq!(rig.running().map(|r| r.kind), Some(RunningKind::SketchTool));
}

#[test]
fn ok_request_applies_extrude_like_enter() {
    let mut rig = extrude_rig();
    let (before, steps) = (rig.features(), rig.steps());
    assert_eq!(availability(rig.app.ws_mut(), Action::MarkingOk), Ok(()));
    // Über die Aktion wie aus dem Rad.
    rig.run(Action::MarkingOk);
    rig.settle();
    assert!(rig.tab().dialog.is_none(), "Fenster zu");
    assert_eq!(rig.features(), before + 1, "ein Feature");
    assert_eq!(rig.steps(), steps + 1, "ein Rückgängig-Schritt");
    assert_eq!(rig.running(), None);
    // Die Anfrage gilt ein Bild lang: später wirkt sie nicht noch einmal.
    rig.settle();
    assert_eq!(rig.features(), before + 1);
}

#[test]
fn cancel_request_leaves_nothing() {
    let mut rig = extrude_rig();
    let (before, steps) = (rig.features(), rig.steps());
    assert_eq!(
        availability(rig.app.ws_mut(), Action::MarkingCancel),
        Ok(())
    );
    rig.run(Action::MarkingCancel);
    rig.settle();
    assert!(rig.tab().dialog.is_none(), "Fenster zu");
    assert_eq!(rig.features(), before);
    assert_eq!(rig.steps(), steps, "kein Schritt");
    assert!(rig.st().profile_pick.is_none(), "Wahlmodus beendet");
    assert_eq!(rig.running(), None);
}

#[test]
fn ok_not_ready_does_nothing() {
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.st().selected_feature = None;
    rig.run(Action::Fillet);
    assert_eq!(rig.running_key(), Some("fillet"));
    assert!(!rig.running().unwrap().ok_ready, "ohne Kante nicht bereit");
    let de = with_lang(&german(), || {
        availability(rig.app.ws_mut(), Action::MarkingOk)
    });
    let en = with_lang(&english(), || {
        availability(rig.app.ws_mut(), Action::MarkingOk)
    });
    assert!(de.as_ref().is_err_and(|e| !e.is_empty()), "{de:?}");
    assert!(en.as_ref().is_err_and(|e| !e.is_empty()), "{en:?}");
    assert_ne!(de, en, "übersetzt");
    assert_eq!(
        availability(rig.app.ws_mut(), Action::MarkingCancel),
        Ok(())
    );
    let (before, steps) = (rig.features(), rig.steps());
    // Auch direkt angefragt (am grauen Eintrag vorbei) übernimmt das Fenster nicht.
    rig.st().request_confirm(Confirm::Ok);
    rig.settle();
    assert!(rig.tab().blend_dialog.is_some(), "Fenster bleibt");
    assert_eq!(rig.features(), before);
    assert_eq!(rig.steps(), steps, "kein Schritt");
}

/// Zeigt einen leeren Dialog mit dem Platz `key` ein Bild lang zwischen Anfang und Ende des
/// laufenden Befehls; danach der Platz des laufenden Befehls.
fn bare_window(key: &'static str) -> Option<&'static str> {
    let mut w = ws();
    let state = &mut w.active_tab_mut().state;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let ctx = ui.ctx().clone();
            state.begin_running_frame(&ctx);
            let mut open = true;
            Dialog::new(format!("Fenster {key}"), DialogSize::Normal)
                .dock_key(key)
                .open(&mut open)
                .show(&ctx, |ui| ui.label(key));
            state.end_running_frame(&ctx);
        });
        out.drop_without_applying_deltas();
    }
    state.running_window_key()
}

/// Abbrechen von außen für das laufende Fenster `key`: Es ist zu und hinterlässt nichts (kein
/// Schritt, kein Feature, kein Wahlmodus, keine Kantenmarken, keine Vorschau). `before`: Schritte
/// und Features vor dem Öffnen.
fn cancel_leaves_nothing(rig: &mut Rig, key: &str, before: (usize, usize)) {
    assert_eq!(
        availability(rig.app.ws_mut(), Action::MarkingCancel),
        Ok(()),
        "{key}"
    );
    rig.run(Action::MarkingCancel);
    rig.settle();
    assert!(
        rig.running()
            .is_none_or(|r| !matches!(r.kind, RunningKind::Window(_))),
        "{key}: Fenster zu, läuft noch: {:?}",
        rig.running_key()
    );
    assert_eq!(
        (rig.steps(), rig.features()),
        before,
        "{key}: nichts angelegt"
    );
    let s = rig.st();
    let rest = [
        ("edge_picking", s.edge_picking),
        ("marked_edges", !s.marked_edges.is_empty()),
        ("plane_pick", s.plane_pick.is_some()),
        ("move_preview", s.move_preview.is_some()),
        ("extrude_view_pick", s.extrude_view_pick),
        ("profile_pick", s.profile_pick.is_some()),
        ("insert_preview", s.insert_preview.is_some()),
        ("insert_grips", s.insert_grips.is_some()),
        ("canvas_preview", s.canvas_preview.is_some()),
        ("pending_pick", s.pending_pick.is_some()),
        ("calibrate", s.calibrate.is_some()),
        ("measure_pick", s.measure_pick.is_some()),
        ("com_pick", s.com_pick.is_some()),
        ("interference_pick", s.interference_pick.is_some()),
        ("zebra_pick", s.zebra_pick.is_some()),
        ("curvature_pick", s.curvature_pick.is_some()),
        ("draft_pick", s.draft_pick.is_some()),
        ("access_pick", s.access_pick.is_some()),
        ("min_radius_pick", s.min_radius_pick.is_some()),
        ("iso_pick", s.iso_pick.is_some()),
        ("comb_pick", s.comb_pick.is_some()),
        ("pull_pick", s.pull_pick.is_some()),
    ];
    for (name, left) in rest {
        assert!(!left, "{key}: Rest {name}");
    }
}

#[test]
fn every_command_window_reports() {
    // Jeder Platz ist entweder ein Befehlsfenster oder steht mit Grund in der Ausnahmeliste.
    for key in DIALOG_KEYS {
        let command = COMMAND_WINDOWS.contains(key);
        let exception = NOT_COMMANDS.iter().find(|(k, _)| k == key);
        assert!(
            command != exception.is_some(),
            "„{key}“: Befehlsfenster oder Ausnahme, genau eins"
        );
        if let Some((_, why)) = exception {
            assert!(!why.trim().is_empty(), "„{key}“ ohne Grund");
        }
        assert_eq!(is_command_key(key), command, "{key}");
    }
    for (k, _) in NOT_COMMANDS {
        assert!(DIALOG_KEYS.contains(k), "Ausnahme „{k}“ gibt es nicht");
    }
    for k in COMMAND_WINDOWS {
        assert!(
            DIALOG_KEYS.contains(k),
            "Befehlsfenster „{k}“ gibt es nicht"
        );
    }

    // Der Dialog-Rahmen meldet jedes Befehlsfenster, keine Ausnahme.
    for key in DIALOG_KEYS {
        let expect = COMMAND_WINDOWS.contains(key).then_some(*key);
        assert_eq!(bare_window(key), expect, "Rahmen: {key}");
    }

    // Die echten Fenster, über ihren Befehl geöffnet.
    let model = [
        (Action::CreateBox, "box"),
        (Action::CreateCylinder, "cylinder"),
        (Action::CreateSphere, "sphere"),
        (Action::CreateCone, "cone"),
        (Action::ExtrudeSketch, "extrude"),
        (Action::RevolveSketch, "revolve"),
        (Action::Hole, "hole"),
        (Action::Thread, "thread"),
        (Action::Fillet, "fillet"),
        (Action::Chamfer, "chamfer"),
        (Action::Shell, "shell"),
        (Action::OffsetFace, "offset_face"),
        (Action::ReplaceFace, "replace_face"),
        (Action::SplitBody, "split_body"),
        (Action::SplitFace, "split_face"),
        (Action::Taper, "taper"),
        (Action::SilhouetteSplit, "silhouette_split"),
        (Action::PatternRect, "pattern"),
        (Action::PatternCircle, "pattern"),
        (Action::MirrorBodies, "mirror_bodies"),
        (Action::PressPull, "press_pull"),
        (Action::BooleanUnion, "boolean"),
        (Action::PlaneOffset, "construct"),
        (Action::Ucs, "ucs"),
        (Action::MoveCopy, "move_bodies"),
        (Action::Align, "align"),
        (Action::Scale, "scale_bodies"),
        (Action::Measure, "measure"),
        (Action::CenterOfMass, "center_of_mass"),
        (Action::SectionAnalysis, "section_analysis"),
        (Action::Interference, "interference"),
        (Action::ZebraAnalysis, "zebra"),
        (Action::DraftAnalysis, "draft"),
        (Action::AccessibilityAnalysis, "accessibility"),
        (Action::CurvatureMap, "curvature_map"),
        (Action::MinimumRadius, "min_radius"),
        (Action::IsocurveAnalysis, "isocurves"),
        (Action::CurvatureCombAnalysis, "curvature_comb"),
        (Action::InsertDxf, "insert_dxf"),
        (Action::InsertSvg, "insert_svg"),
        (Action::InsertCanvas, "canvas"),
        (Action::SelectByName, "select_by_name"),
        (Action::SelectByBoundary, "select_by_boundary"),
        (Action::SelectBySize, "select_by_size"),
        (Action::SelectSeedBoundary, "select_seed_boundary"),
    ];
    let mut opened = Vec::new();
    for (a, key) in model {
        let (w, _) = model_ws();
        let mut rig = Rig::new(w);
        if a == Action::PressPull {
            // Mit gewählter Skizze öffnete es „Extrudieren“.
            rig.st().selected_feature = None;
        }
        if a == Action::BooleanUnion {
            // Kombinieren braucht einen zweiten Körper.
            rig.st().create_box(DVec3::splat(5.0)).unwrap();
            rig.app.ws_mut().observe_history(false);
        }
        let before = (rig.steps(), rig.features());
        rig.run(a);
        assert_eq!(rig.running_key(), Some(key), "{a:?}");
        cancel_leaves_nothing(&mut rig, key, before);
        opened.push(key);
    }
    let sketch = [
        (Action::SketchProjectToSurface, "sketch_project_to_surface"),
        (Action::SketchIntersectionCurve, "sketch_intersection_curve"),
        (Action::SketchSpunProfile, "sketch_spun_profile"),
        (Action::SketchIsoparametric, "sketch_isoparametric"),
    ];
    for (a, key) in sketch {
        let mut rig = Rig::new(sketch_open_ws());
        let before = (rig.steps(), rig.features());
        rig.run(a);
        assert_eq!(rig.running_key(), Some(key), "{a:?}");
        cancel_leaves_nothing(&mut rig, key, before);
        opened.push(key);
    }
    // „Bohrung“ öffnet über den Zustand; die Aktion dazu kommt mit Taste und Menü (TP 11).
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    let before = (rig.steps(), rig.features());
    rig.st().request_hole_dialog();
    rig.settle();
    assert_eq!(rig.running_key(), Some("hole"));
    cancel_leaves_nothing(&mut rig, "hole", before);
    opened.push("hole");
    // Bearbeiten: Quader, Zylinder, Kugel, Kegel (über ihr Fenster angelegt), Extrusion und
    // Verschieben.
    let (w, sk) = model_ws();
    let mut rig = Rig::new(w);
    let e = rig.st().extrude_sketch(sk, 0, 5.0).unwrap();
    let delta = DVec3::new(3.0, 0.0, 0.0);
    rig.st().move_body(0, delta).unwrap();
    rig.app.ws_mut().observe_history(false);
    let mut edits = vec![
        (rig.st().document.features()[0].id, "edit_box"),
        (e, "edit_extrude"),
        // „Verschieben“ hat zum Bearbeiten dasselbe Fenster wie zum Anlegen.
        (
            rig.st().document.features().last().unwrap().id,
            "move_bodies",
        ),
    ];
    for (a, key) in [
        (Action::CreateCylinder, "edit_cylinder"),
        (Action::CreateSphere, "edit_sphere"),
        (Action::CreateCone, "edit_cone"),
    ] {
        rig.run(a);
        rig.press(Key::Enter);
        edits.push((rig.st().document.features().last().unwrap().id, key));
    }
    for (id, key) in edits {
        rig.tab().open_edit(id);
        rig.settle();
        assert_eq!(rig.running_key(), Some(key), "{key}");
        rig.st().request_confirm(Confirm::Cancel);
        rig.settle();
        assert_eq!(rig.running(), None, "{key}: abgebrochen");
        opened.push(key);
    }
    // Nur über den Rahmen geprüft (oben), weil ihr Öffnen hier viel Aufbau bräuchte: Bearbeiten
    // von Drehung, Kombinieren, Verrunden, Fase und den übrigen Features sowie die
    // Dialoge der Plug-ins. Sie gehen durch denselben Rahmen und dieselbe Enter-/Esc-Stelle.
    let rest: Vec<&str> = COMMAND_WINDOWS
        .iter()
        .copied()
        .filter(|k| !opened.contains(k))
        .collect();
    assert_eq!(
        rest,
        [
            "edit_revolve",
            "edit_fillet",
            "edit_chamfer",
            "edit_feature",
            "plugin_dialog",
        ]
    );
}

#[test]
fn sketch_tool_cancel_request_ends_tool() {
    let mut rig = Rig::new(sketch_open_ws());
    rig.run(Action::SketchLine);
    let tool = |rig: &mut Rig| rig.st().sketch_session.as_ref().map(|se| se.tool);
    assert_eq!(tool(&mut rig), Some(Tool::Line));
    assert_eq!(
        rig.running(),
        Some(RunningCommand {
            kind: RunningKind::SketchTool,
            ok_ready: true
        })
    );
    let steps = rig.steps();
    rig.run(Action::MarkingCancel);
    rig.settle();
    assert_eq!(tool(&mut rig), Some(Tool::Select), "Werkzeug beendet");
    assert!(rig.st().sketch_session.is_some(), "Skizze bleibt offen");
    assert_eq!(rig.steps(), steps, "nichts hinterlassen");
    assert_eq!(rig.running(), None);
}

#[test]
fn nav_tool_and_pick_mode_are_commands() {
    // Navigationswerkzeug: Abbrechen beendet es, ein offenes Fenster bleibt.
    let mut rig = extrude_rig();
    rig.run(Action::ViewPanTool);
    assert!(rig.st().nav_tool.is_some());
    assert_eq!(rig.running().map(|r| r.kind), Some(RunningKind::NavTool));
    rig.run(Action::MarkingCancel);
    rig.settle();
    assert!(rig.st().nav_tool.is_none());
    assert!(rig.tab().dialog.is_some(), "Extrudieren bleibt");
    assert_eq!(rig.running_key(), Some("extrude"));

    // Wahlmodus „Skizze erstellen“: OK grau, Abbrechen beendet ihn.
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.st().selected_feature = None;
    rig.run(Action::CreateSketch);
    assert!(rig.st().pending_pick.is_some());
    assert_eq!(
        rig.running(),
        Some(RunningCommand {
            kind: RunningKind::PickMode,
            ok_ready: false
        })
    );
    assert!(availability(rig.app.ws_mut(), Action::MarkingOk).is_err());
    rig.run(Action::MarkingCancel);
    rig.settle();
    assert!(rig.st().pending_pick.is_none());
    assert_eq!(rig.running(), None);
}

#[test]
fn ok_without_enter_effect_ends_sketch_tool() {
    // Stutzen bestätigt mit Enter nichts: OK beendet das Werkzeug wie in Fusion.
    let mut rig = Rig::new(sketch_open_ws());
    rig.run(Action::SketchTrim);
    let tool = |rig: &mut Rig| rig.st().sketch_session.as_ref().map(|se| se.tool);
    assert_eq!(tool(&mut rig), Some(Tool::Trim));
    assert!(rig.running().unwrap().ok_ready);
    let steps = rig.steps();
    rig.run(Action::MarkingOk);
    rig.settle();
    assert_eq!(tool(&mut rig), Some(Tool::Select), "Werkzeug beendet");
    assert_eq!(rig.steps(), steps);

    // Linie mit begonnener Kette, kein Wert getippt: OK beendet die Kette ohne neuen Punkt am
    // Zeiger (Entscheidung TP 8 E3 Task 9), das Werkzeug läuft weiter; das zweite OK beendet es.
    rig.run(Action::SketchLine);
    let curves = |rig: &mut Rig| {
        rig.st()
            .session_sketch_mut()
            .map_or(0, |(_, sk)| sk.curves().count())
    };
    {
        let (se, sk) = rig.st().session_sketch_mut().unwrap();
        se.click(sk, DVec2::new(0.0, 0.0), 0.01, false).unwrap();
        se.click(sk, DVec2::new(10.0, 0.0), 0.01, false).unwrap();
        assert!(se.enter_has_effect(), "Kette begonnen");
    }
    rig.settle();
    let drawn = curves(&mut rig);
    assert!(drawn >= 1);
    rig.run(Action::MarkingOk);
    rig.settle();
    assert_eq!(tool(&mut rig), Some(Tool::Line), "Werkzeug bleibt");
    assert_eq!(
        curves(&mut rig),
        drawn,
        "kein neuer Punkt, Gezeichnetes bleibt"
    );
    assert!(
        !rig.st().sketch_session.as_ref().unwrap().enter_has_effect(),
        "die Kette ist beendet"
    );
    rig.run(Action::MarkingOk);
    rig.settle();
    assert_eq!(tool(&mut rig), Some(Tool::Select), "ohne Kette: beendet");
    assert_eq!(curves(&mut rig), drawn, "Gezeichnetes bleibt");
}

#[test]
fn escape_key_cancels_fillet_and_combine() {
    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.run(Action::Fillet);
    assert!(rig.tab().blend_dialog.is_some());
    rig.press(Key::Escape);
    assert!(rig.tab().blend_dialog.is_none(), "Esc bricht Verrunden ab");
    assert!(!rig.st().edge_picking);

    let (w, _) = model_ws();
    let mut rig = Rig::new(w);
    rig.st().create_box(DVec3::splat(5.0)).unwrap();
    rig.app.ws_mut().observe_history(false);
    let (steps, features) = (rig.steps(), rig.features());
    rig.run(Action::BooleanUnion);
    assert_eq!(rig.running_key(), Some("boolean"));
    rig.press(Key::Escape);
    assert_eq!(rig.running(), None, "Esc bricht Kombinieren ab");
    assert_eq!((rig.steps(), rig.features()), (steps, features));
}
