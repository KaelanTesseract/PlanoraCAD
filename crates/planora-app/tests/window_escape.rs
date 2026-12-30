//! Handtest dev.10, Teil 5: Esc schließt „Netz importieren“, „STEP importieren“, „Projekte“ und
//! „Einstellungen“ wie „Abbrechen“ oder das Schließkreuz; tippt ein Feld, verlässt das erste Esc
//! nur das Feld. Ein laufendes Werkzeug dahinter bleibt.

use common::Seen;
use eframe::App as _;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::import_dialog::ImportDialog;
use planora_app::sketch_kinds::ToolKind;
use planora_app::step_import_dialog::StepImportDialog;
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{SketchPlane, StandardPlane};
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
    let dir = std::env::temp_dir();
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
