//! Handtest dev.10, Teil 5: Esc schließt die eigenständigen Fenster („Netz importieren“, „STEP
//! importieren“, „Exportieren“, „Projekte“, „Einstellungen“, „Zusatzmodule“, „Protokoll“, „Über“)
//! wie „Abbrechen“ oder das Schließkreuz; tippt ein Feld, verlässt das erste Esc nur das Feld. Ein
//! laufendes Werkzeug dahinter bleibt.

use common::Seen;
use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::export_dialog::{
    ExportDialog, ExportFormat, ExportItem, ExportStatus, StepPrepared,
};
use planora_app::import_dialog::ImportDialog;
use planora_app::sketch_kinds::ToolKind;
use planora_app::step_import_dialog::StepImportDialog;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_exchange::Progress;
use planora_feature::{SketchPlane, StandardPlane};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;

mod common;

struct Rig {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl Rig {
    fn new() -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        PlanoraApp::setup_context(&ctx);
        let root = common::temp_root("planora-window-escape");
        let ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
        let mut rig = Rig {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        rig.settle();
        rig
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Seen> {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        let seen = common::collect_seen(&out.shapes);
        out.drop_without_applying_deltas();
        seen
    }

    fn settle(&mut self) -> Vec<Seen> {
        for _ in 0..3 {
            self.frame(vec![]);
        }
        self.frame(vec![])
    }

    fn esc(&mut self) {
        self.frame(vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.settle();
    }

    fn click(&mut self, p: Pos2) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    fn at(&mut self, text: &str) -> Pos2 {
        let seen = self.settle();
        seen.iter()
            .rfind(|s| s.text == text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt"))
            .rect
            .center()
    }
}

#[test]
fn escape_closes_the_import_windows() {
    let mut rig = Rig::new();
    let dir = common::temp_root("planora-window-escape-dir");
    rig.app.ws_mut().active_tab_mut().import_dialog = Some(ImportDialog::new(dir.clone()));
    rig.settle();
    rig.esc();
    assert!(rig.app.ws_mut().active_tab().import_dialog.is_none());
    rig.app.ws_mut().active_tab_mut().step_import_dialog = Some(StepImportDialog::new(dir));
    rig.settle();
    rig.esc();
    assert!(rig.app.ws_mut().active_tab().step_import_dialog.is_none());
}

#[test]
fn escape_closes_projects_after_its_name_window() {
    let mut rig = Rig::new();
    rig.app.windows_mut().1.open();
    rig.settle();
    {
        let (ws, projects, _) = rig.app.windows_mut();
        projects.wait_for_scan(ws);
        planora_app::project_actions::request_new_project(&mut projects.ui, "Neu");
    }
    rig.settle();
    let open = |rig: &mut Rig| {
        let (_, p, _) = rig.app.windows_mut();
        (
            p.is_open(),
            planora_app::project_actions::dialog_open(&p.ui),
        )
    };
    assert_eq!(open(&mut rig), (true, true));
    // Das Namensfeld hat den Fokus: Das erste Esc verlässt nur das Feld.
    rig.esc();
    assert_eq!(open(&mut rig), (true, true));
    rig.esc();
    assert_eq!(open(&mut rig), (true, false));
    rig.esc();
    assert_eq!(open(&mut rig), (false, false));
}

#[test]
fn escape_closes_the_settings_like_the_close_button() {
    let mut rig = Rig::new();
    rig.app.settings_window_mut().open(false);
    // Die offene Ordnerauswahl zuerst.
    let p = rig.at(&planora_app::settings_window::change_directory());
    rig.click(p);
    assert!(rig.app.settings_window_mut().chooser_mut().is_some());
    rig.esc();
    assert!(rig.app.settings_window_mut().chooser_mut().is_none());
    assert!(rig.app.settings_window().is_open());
    // Ein getippter Name bleibt wie beim Schließkreuz erhalten.
    let label = rig.at(&planora_app::settings_window::author_label());
    rig.click(label + vec2(140.0, 0.0));
    rig.frame(vec![Event::Text("Büro".into())]);
    rig.esc();
    assert!(rig.app.settings_window().is_open(), "erst das Feld");
    rig.esc();
    assert!(!rig.app.settings_window().is_open());
    assert_eq!(rig.app.ws_mut().drawing_author(), "Büro");
}

#[test]
fn escape_for_a_window_leaves_the_sketch_tool_alone() {
    let mut rig = Rig::new();
    let state = &mut rig.app.ws_mut().active_tab_mut().state;
    let id = state
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    state.open_sketch(id).unwrap();
    let (se, sk) = state.session_sketch_mut().unwrap();
    se.choose_tool(sk, ToolKind::CircleCenter.tool());
    let tool = |rig: &mut Rig| {
        let state = &mut rig.app.ws_mut().active_tab_mut().state;
        state.session_sketch_mut().unwrap().0.tool
    };
    let before = tool(&mut rig);
    rig.app.settings_window_mut().open(false);
    rig.settle();
    rig.esc();
    assert!(!rig.app.settings_window().is_open());
    assert_eq!(tool(&mut rig), before);
}

/// Eine Prüfung, die erst mit „Abbrechen“ endet.
fn endless_check(_: &[ExportItem], progress: &Progress) -> Result<StepPrepared, String> {
    while !progress.is_cancelled() {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Err("abgebrochen".into())
}

/// Öffnet „Exportieren“ für einen Quader, Format STEP.
fn open_export(rig: &mut Rig, endless: bool) {
    let tab = rig.app.ws_mut().active_tab_mut();
    if tab.state.bodies.is_empty() {
        tab.state
            .create_box(DVec3::new(10.0, 20.0, 30.0))
            .expect("Quader");
    }
    let mut d = ExportDialog::new(&tab.state);
    d.format = ExportFormat::Step;
    if endless {
        d.set_step_prepare(endless_check);
    } else {
        d.tick(&tab.state, true);
    }
    tab.export_dialog = Some(d);
    rig.settle();
}

fn export(rig: &mut Rig) -> Option<(&ExportDialog, ExportStatus)> {
    let tab = rig.app.ws_mut().active_tab();
    let d = tab.export_dialog.as_ref()?;
    Some((d, d.status(&tab.state)))
}

#[test]
fn escape_closes_export_after_its_file_chooser() {
    let mut rig = Rig::new();
    open_export(&mut rig, false);
    let tab = rig.app.ws_mut().active_tab_mut();
    tab.export_dialog
        .as_mut()
        .unwrap()
        .begin_save(common::temp_root("planora-window-escape-dir"), &tab.state);
    rig.settle();
    assert!(export(&mut rig).unwrap().0.chooser().is_some());
    // Hat das Namensfeld den Fokus, verlässt das erste Esc nur das Feld.
    if rig.ctx.egui_wants_keyboard_input() {
        rig.esc();
        assert!(export(&mut rig).unwrap().0.chooser().is_some());
    }
    rig.esc();
    assert!(export(&mut rig).expect("offen").0.chooser().is_none());
    rig.esc();
    assert!(export(&mut rig).is_none());
}

#[test]
fn escape_stops_a_running_export_first() {
    let mut rig = Rig::new();
    open_export(&mut rig, true);
    let status = export(&mut rig).unwrap().1;
    assert!(matches!(status, ExportStatus::Computing(_)), "{status:?}");
    rig.esc();
    let status = export(&mut rig).expect("bleibt offen").1;
    assert!(matches!(status, ExportStatus::Failed(_)), "{status:?}");
    rig.esc();
    assert!(export(&mut rig).is_none());
}

#[test]
fn escape_closes_the_addins_after_their_file_chooser() {
    let mut rig = Rig::new();
    rig.app.addins_window_mut().open();
    rig.settle();
    rig.app.addins_window_mut().start_choosing();
    rig.settle();
    rig.esc();
    if rig.app.addins_window().is_choosing() {
        rig.esc();
    }
    assert!(!rig.app.addins_window().is_choosing());
    assert!(rig.app.addins_window().is_open());
    rig.esc();
    assert!(!rig.app.addins_window().is_open());
}

/// „Zusatzmodule“ und „Protokoll“ stehen neben anderen Fenstern: Je Esc schließt eins, das
/// oberste zuerst.
#[test]
fn escape_closes_one_window_at_a_time() {
    let mut rig = Rig::new();
    rig.app.settings_window_mut().open(false);
    rig.settle();
    rig.app.addins_window_mut().open();
    rig.settle();
    planora_app::plugin_log_window::open(&mut rig.app.ws_mut().plugins, "probe");
    rig.settle();
    let open = |rig: &mut Rig| {
        (
            rig.app.settings_window().is_open(),
            rig.app.addins_window().is_open(),
            rig.app.ws_mut().plugins.log_windows.len(),
        )
    };
    assert_eq!(open(&mut rig), (true, true, 1));
    rig.esc();
    assert_eq!(open(&mut rig), (true, true, 0));
    rig.esc();
    assert_eq!(open(&mut rig), (true, false, 0));
    rig.esc();
    assert_eq!(open(&mut rig), (false, false, 0));
}

#[test]
fn escape_closes_the_about_window_only() {
    let mut rig = Rig::new();
    let state = &mut rig.app.ws_mut().active_tab_mut().state;
    let id = state
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    state.open_sketch(id).unwrap();
    let (se, sk) = state.session_sketch_mut().unwrap();
    se.choose_tool(sk, ToolKind::CircleCenter.tool());
    let before = se.tool;
    rig.app.ws_mut().about_open = true;
    rig.settle();
    rig.esc();
    assert!(!rig.app.ws_mut().about_open);
    let state = &mut rig.app.ws_mut().active_tab_mut().state;
    assert_eq!(state.session_sketch_mut().unwrap().0.tool, before);
}
