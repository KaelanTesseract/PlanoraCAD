//! Erscheinungsbild Task 3 (Spec §8): Körper mit Material erscheinen in dessen Farbe und Glanz,
//! Körper ohne Material graublau ohne Glanz; Hervorhebung und Skizzen-Modus wirken darüber.
//! Ganze App bei 1920 × 1080; die Szene wird nach Material-Änderungen im nächsten Bild neu gebaut.

mod common;

use eframe::App as _;
use egui::{Pos2, Rect, vec2};
use planora_app::app::PlanoraApp;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_drawing::BodyKey;
use planora_material::{Material, builtin, color_rgba};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{FaceRef, FaceVertex, Palette, Pick, gloss_value};

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    /// Zwei Würfel 10 (x = 0 und x = 25), ohne Material.
    fn new(prefix: &str) -> App {
        let root = common::temp_root(prefix);
        let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
        let cfg = common::temp_root(&format!("{prefix}-cfg"));
        std::fs::create_dir_all(&cfg).unwrap();
        ws.config_path = cfg.join("config.json");
        let tab = ws.active_tab_mut();
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
        let x = tab.state.bodies[1].bounds.0.x;
        tab.state
            .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
            .unwrap();
        tab.observe_history(false);
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
        a
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.app.ws_mut().active_tab_mut().state
    }

    fn st(&self) -> &AppState {
        &self.app.ws().active_tab().state
    }

    fn frame(&mut self) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
            time: Some(self.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut self.app;
        let out = self.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    fn key(&self, i: usize) -> BodyKey {
        let s = self.st();
        s.document.body_key(s.bodies[i].source)
    }

    /// Die Ecken des Körpers `i` im Eckpuffer der Szene.
    fn corners(&self, i: usize) -> Vec<FaceVertex> {
        let s = self.st();
        let start: usize = s.bodies[..i].iter().map(|b| b.mesh.positions.len()).sum();
        let n = s.bodies[i].mesh.positions.len();
        assert!(n > 0, "Körper {i} hat ein Netz");
        s.scene.face_vertices[start..start + n].to_vec()
    }
}

fn steel() -> Material {
    builtin("steel").unwrap().clone()
}

#[test]
fn material_color_reaches_vertex_buffer() {
    let mut a = App::new("appearance-steel");
    let key = a.key(0);
    let m = steel();
    a.state().document.assign_material(&[key], &m);
    // Die Szene folgt der Zuweisung im nächsten Bild, ohne eigenen Aufruf.
    a.settle(1);
    let rgba = color_rgba(m.color);
    assert_eq!(gloss_value(m.gloss), 1.0, "Stahl ist glänzend");
    assert!(
        a.corners(0)
            .iter()
            .all(|v| v.color == rgba && v.gloss == 1.0),
        "Stahl-Körper in Stahlfarbe, Glanz 1"
    );
    let base = a.st().palette().face_base;
    assert!(
        a.corners(1)
            .iter()
            .all(|v| v.color == base && v.gloss == 0.0),
        "der andere Körper bleibt graublau"
    );
    // Material entfernen: wieder graublau ohne Glanz.
    a.state().document.remove_material(&[key]);
    a.settle(1);
    assert!(
        a.corners(0)
            .iter()
            .all(|v| v.color == base && v.gloss == 0.0)
    );
}

#[test]
fn no_material_keeps_face_base() {
    let a = App::new("appearance-none");
    assert!(a.st().document.body_material(a.key(0)).is_none());
    let base = a.st().palette().face_base;
    for i in 0..2 {
        assert!(
            a.corners(i)
                .iter()
                .all(|v| v.color == base && v.gloss == 0.0),
            "Körper {i} ohne Material: graublau, kein Glanz"
        );
    }
}

#[test]
fn default_material_colors_bodies_without_assignment() {
    let mut a = App::new("appearance-default");
    let m = builtin("copper").unwrap().clone();
    a.state().document.set_default_material(&m);
    a.settle(1);
    let rgba = color_rgba(m.color);
    for i in 0..2 {
        assert!(
            a.corners(i)
                .iter()
                .all(|v| v.color == rgba && v.gloss == gloss_value(m.gloss))
        );
    }
}

#[test]
fn highlight_wins_over_material_and_gloss() {
    let mut a = App::new("appearance-highlight");
    let key = a.key(0);
    a.state().document.assign_material(&[key], &steel());
    a.settle(1);
    let face = a.st().bodies[0].mesh.face_ranges[0].face;
    a.state().selection = Some(Pick::Face(FaceRef { body: 0, face }));
    a.state().rebuild_scene();
    let selected = a.st().palette().face_selected;
    let corners = a.corners(0);
    assert!(
        corners
            .iter()
            .any(|v| v.color == selected && v.gloss == 0.0),
        "gewählte Fläche in Auswahlfarbe ohne Glanz"
    );
    assert!(
        corners
            .iter()
            .all(|v| v.color != selected || v.gloss == 0.0)
    );
    let rgba = color_rgba(steel().color);
    assert!(corners.iter().any(|v| v.color == rgba && v.gloss == 1.0));
}

#[test]
fn sketch_mode_dims_material_colors() {
    let mut a = App::new("appearance-sketch");
    let key = a.key(0);
    let m = steel();
    a.state().document.assign_material(&[key], &m);
    a.settle(1);
    // Skizze auf einer Fläche des anderen Würfels: der Stahl-Körper bleibt unverändert im Bild.
    let face = a.st().bodies[1].mesh.face_ranges[0].face;
    let sketch = a.state().new_sketch_on_face(1, face).unwrap();
    a.state().open_sketch(sketch).unwrap();
    a.settle(1);
    assert!(a.st().sketch_session.is_some());
    let dim = Palette::dim_color(color_rgba(m.color));
    let gloss = Palette::dim_gloss(gloss_value(m.gloss));
    assert!(gloss < 1.0);
    let i = a
        .st()
        .bodies
        .iter()
        .position(|b| a.st().document.body_key(b.source) == key)
        .unwrap();
    assert!(
        a.corners(i)
            .iter()
            .all(|v| v.color == dim && v.gloss == gloss),
        "Materialfarbe und Glanz im Skizzen-Modus gedämpft"
    );
}
