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
    a.state()
        .selection
        .set_single(Some(Pick::Face(FaceRef { body: 0, face })));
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

/// Die Ecken der Fläche `face` des Körpers `i` (Indizes ins Netz des Körpers).
fn face_corners(
    a: &App,
    i: usize,
    face: planora_kernel::Id<planora_kernel::Face>,
) -> Vec<FaceVertex> {
    let all = a.corners(i);
    let mesh = &a.st().bodies[i].mesh;
    let r = mesh.face_ranges.iter().find(|r| r.face == face).unwrap();
    let (first, n) = (r.first_index as usize, r.index_count as usize);
    mesh.indices[first..first + n]
        .iter()
        .map(|&k| all[k as usize])
        .collect()
}

fn look(id: &str) -> planora_material::Appearance {
    planora_material::builtin_appearance(id).unwrap().clone()
}

/// Task 4 (R2, R5): Flächen-Überschreibung vor Körper-Überschreibung vor Material.
#[test]
fn body_and_face_overrides_show_in_scene() {
    let mut a = App::new("appearance-overrides");
    let key = a.key(0);
    let m = steel();
    a.state().document.assign_material(&[key], &m);
    let red = look("paint-red");
    a.state().document.assign_appearance(&[key], &red);
    let (face, r) = {
        let b = &a.st().bodies[0];
        let face = b.mesh.face_ranges[0].face;
        let r = planora_feature::FaceRef::from_face(&b.solid, face, &Default::default()).unwrap();
        (face, r)
    };
    let blue = look("plastic-blue");
    a.state()
        .document
        .assign_face_appearance(&[(key, r)], &blue);
    a.settle(1);
    let blue_v = (color_rgba(blue.color), gloss_value(blue.gloss));
    let red_v = (color_rgba(red.color), gloss_value(red.gloss));
    assert!(
        face_corners(&a, 0, face)
            .iter()
            .all(|v| (v.color, v.gloss) == blue_v),
        "Fläche in ihrer Überschreibung"
    );
    let other = a.st().bodies[0].mesh.face_ranges[1].face;
    assert!(
        face_corners(&a, 0, other)
            .iter()
            .all(|v| (v.color, v.gloss) == red_v),
        "übrige Flächen in der Körper-Überschreibung, nicht im Material"
    );
    // Körper-Überschreibung entfernen: Material wieder sichtbar, Flächen-Überschreibung weg.
    a.state().document.remove_appearance(&[key]);
    a.settle(1);
    let steel_v = (color_rgba(m.color), gloss_value(m.gloss));
    assert!(a.corners(0).iter().all(|v| (v.color, v.gloss) == steel_v));
    // Der andere Körper blieb die ganze Zeit graublau.
    let base = a.st().palette().face_base;
    assert!(
        a.corners(1)
            .iter()
            .all(|v| v.color == base && v.gloss == 0.0)
    );
}

/// Rückgängig stellt das vorige Aussehen wieder her (Material bzw. graublau).
#[test]
fn undo_restores_previous_look() {
    let mut a = App::new("appearance-undo");
    let (k0, k1) = (a.key(0), a.key(1));
    let m = steel();
    a.state().document.assign_material(&[k0], &m);
    a.app.ws_mut().active_tab_mut().observe_history(false);
    a.settle(1);
    let red = look("paint-red");
    a.state().document.assign_appearance(&[k0, k1], &red);
    a.app.ws_mut().active_tab_mut().observe_history(false);
    a.settle(1);
    let red_v = color_rgba(red.color);
    for i in 0..2 {
        assert!(a.corners(i).iter().all(|v| v.color == red_v));
    }
    assert_eq!(
        a.app.ws_mut().active_tab_mut().undo_label().as_deref(),
        Some("Erscheinungsbild zuweisen")
    );
    a.app.ws_mut().active_tab_mut().undo().unwrap();
    a.settle(1);
    assert!(
        a.st().document.appearances().is_default(),
        "Rückgängig nimmt Zuweisung und Kopie zurück"
    );
    let steel_v = color_rgba(m.color);
    assert!(
        a.corners(0).iter().all(|v| v.color == steel_v),
        "wieder Stahl"
    );
    let base = a.st().palette().face_base;
    assert!(
        a.corners(1).iter().all(|v| v.color == base),
        "wieder graublau"
    );
    // Wiederholen: wieder rot.
    a.app.ws_mut().active_tab_mut().redo().unwrap();
    a.settle(1);
    assert_eq!(a.st().document.body_appearance(k1).unwrap().id, red.id);
    for i in 0..2 {
        assert!(
            a.corners(i).iter().all(|v| v.color == red_v),
            "Körper {i} nach Wiederholen rot"
        );
    }
}

/// Eine Änderung, die das Aussehen nicht betrifft (Schwerpunkt-Analyse), baut die Szene nicht neu.
#[test]
fn analysis_change_keeps_scene() {
    let mut a = App::new("appearance-analysis");
    let key = a.key(0);
    a.settle(1);
    let before = a.st().scene_version;
    assert!(a.state().document.add_center_of_mass(vec![key]) != 0);
    a.settle(2);
    assert_eq!(a.st().scene_version, before, "kein Neubau für Analysen");
    // Eine Zuweisung dagegen schon.
    a.state()
        .document
        .assign_appearance(&[key], &look("paint-red"));
    a.settle(1);
    assert_ne!(a.st().scene_version, before);
}
