//! Darstellungsstil je Fenster (TP 8 E2 Task 11): Ansichtszustand ohne Änderungsmarke und
//! Rückgängig-Schritt, Wählen im Drahtgitter über die unsichtbaren Flächen, Hinweis im
//! Analysefenster.

mod common;

use eframe::App as _;
use egui::epaint::Shape;
use egui::{Modifiers, Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::commands;
use planora_app::keymap::Action;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{Pick, VisualStyle};

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

#[test]
fn style_change_is_not_dirty_and_no_undo() {
    let mut ws = Workspace::new(None, Config::default());
    let tab = ws.active_tab_mut();
    let steps = tab.history().undo_len();
    assert_eq!(
        tab.state.panes().active().style,
        VisualStyle::ShadedVisibleEdges
    );
    assert!(!tab.state.active_wireframe());
    tab.state.set_visual_style(VisualStyle::Wireframe);
    tab.observe_history(false);
    assert!(!tab.is_dirty(), "Stil allein: nicht geändert");
    assert_eq!(tab.history().undo_len(), steps, "Stil allein: kein Schritt");
    assert_eq!(tab.state.panes().active().style, VisualStyle::Wireframe);
    assert!(tab.state.active_wireframe());
    for style in VisualStyle::ALL {
        tab.state.set_visual_style(style);
        assert_eq!(tab.state.active_wireframe(), !style.faces_colored());
    }
}

#[test]
fn click_inside_face_selects_it_in_wireframe() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(100.0)).unwrap();
    s.camera_mut().home();
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.set_visual_style(VisualStyle::Wireframe);
    // Mitte der Deckfläche: nur die (unsichtbare) Fläche liegt dort, keine Kante.
    let top = s
        .camera()
        .project(glam::Vec3::new(50.0, 50.0, 100.0), VIEW)
        .expect("in view");
    assert!(
        matches!(s.view_pick(top, VIEW), Some(Pick::Face(_))),
        "Klick in die Fläche trifft sie auch im Drahtgitter: {:?}",
        s.view_pick(top, VIEW)
    );
}

struct Seen(Vec<String>);

fn scan(out: &egui::FullOutput) -> Seen {
    fn walk(shape: &Shape, texts: &mut Vec<String>) {
        match shape {
            Shape::Vec(s) => s.iter().for_each(|x| walk(x, texts)),
            Shape::Text(t) => texts.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut texts);
    }
    Seen(texts)
}

fn frames(ctx: &egui::Context, app: &mut PlanoraApp, time: &mut f64, n: usize) -> Seen {
    let mut seen = Seen(Vec::new());
    for _ in 0..n {
        *time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events: vec![egui::Event::ModifiersChanged(Modifiers::NONE)],
            time: Some(*time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let out = ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        seen = scan(&out);
        out.drop_without_applying_deltas();
    }
    seen
}

#[test]
fn analysis_dialog_shows_wireframe_hint() {
    let root = common::temp_root("planora-style-hint");
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root("planora-style-hint-cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    let tab = ws.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let ctx = egui::Context::default();
    ctx.set_fonts(planora_app::fonts::definitions());
    let mut app = PlanoraApp::for_tests(ws);
    let mut time = 0.0;
    frames(&ctx, &mut app, &mut time, 3);
    commands::run_action(app.ws_mut(), Action::ZebraAnalysis);
    let hint = planora_i18n::t("analysis-wireframe-hint");
    let shaded = frames(&ctx, &mut app, &mut time, 3);
    assert!(
        shaded
            .0
            .iter()
            .any(|t| *t == planora_i18n::t("zebra-title")),
        "Fenster offen: {:?}",
        shaded.0
    );
    assert!(!shaded.0.contains(&hint), "schattiert: kein Hinweis");
    app.ws_mut()
        .active_tab_mut()
        .state
        .set_visual_style(VisualStyle::Wireframe);
    let wire = frames(&ctx, &mut app, &mut time, 3);
    assert!(wire.0.contains(&hint), "Drahtgitter: Hinweis {:?}", wire.0);
    app.ws_mut()
        .active_tab_mut()
        .state
        .set_visual_style(VisualStyle::WireframeVisibleEdges);
    let wire = frames(&ctx, &mut app, &mut time, 3);
    assert!(wire.0.contains(&hint), "auch mit Tiefe");
    app.ws_mut()
        .active_tab_mut()
        .state
        .set_visual_style(VisualStyle::ShadedVisibleEdges);
    let back = frames(&ctx, &mut app, &mut time, 3);
    assert!(!back.0.contains(&hint), "wieder schattiert: kein Hinweis");
}
