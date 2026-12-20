//! Zebra Task 8: Zuordnung der Körper zu den Zebra-Analysen und was die Modellansicht zeichnet.
//! Die ganze App bei 1920 × 1080 (je Bild `zebra::sync` vor dem Zeichnen), Würfel wie in
//! `center_of_mass.rs`.

mod common;

use eframe::App as _;
use egui::{Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::zebra;
use planora_drawing::BodyKey;
use planora_feature::{NewStepBody, StepShape, ZebraDef, ZebraView};
use planora_kernel::{AnalyticKernel, Kernel, Solid, Surface, UvRect};
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DVec3, TAU};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::analysis::AnalysisParams;
use planora_render::gpu::AnalysisDraw;
use planora_render::{FaceRef, OrbitCamera, Pick};
use std::sync::Arc;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// `n` Würfel 10 nebeneinander (je ein Quader-Feature, kein Verschieben).
fn cubes(ws: &mut Workspace, n: usize) {
    let tab = ws.active_tab_mut();
    for _ in 0..n {
        tab.state.create_box(DVec3::splat(10.0)).unwrap();
        tab.observe_history(false);
    }
}

fn aim(s: &mut AppState) {
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        glam::Vec3::new(5.0, 5.0, 5.0),
        160.0,
        OrbitCamera::DEFAULT_YAW,
        1.0,
    );
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.fit_pending = false;
}

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

fn draw(s: &AppState) -> Option<AnalysisDraw> {
    zebra::draw(s, s.camera())
}

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn cubes(prefix: &str, n: usize) -> App {
        let mut ws = workspace(prefix);
        cubes(&mut ws, n);
        App::with(ws)
    }

    fn with(ws: Workspace) -> App {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        let mut a = App {
            ctx,
            app: PlanoraApp::for_tests(ws),
            time: 0.0,
        };
        a.settle(3);
        aim(a.state());
        a.settle(2);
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
            screen_rect: Some(SCREEN),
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

    /// Legt eine Zebra-Analyse an und zeichnet ein Bild; gibt die Kennung zurück.
    fn zebra(&mut self, def: ZebraDef) -> u32 {
        let id = self.state().document.add_zebra(def);
        assert_ne!(id, 0, "Zebra angelegt");
        self.settle(1);
        id
    }

    fn zebra_on(&mut self, bodies: &[usize], repetitions: u32) -> u32 {
        let keys = bodies.iter().map(|&i| key_of(self.st(), i)).collect();
        let mut def = ZebraDef::new(keys);
        def.repetitions = repetitions;
        self.zebra(def)
    }
}

/// Wiederholungen der Plätze, die die Eckpunkte `range` benutzen (ohne Doppelte).
fn repetitions_of(d: &AnalysisDraw, range: std::ops::Range<usize>) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for v in &d.data.vertices[range] {
        let r = d.params[v.slot as usize].mode[2];
        if !out.contains(&r) {
            out.push(r);
        }
    }
    out
}

#[test]
fn visible_zebra_puts_its_bodies_into_the_analysis() {
    let mut a = App::cubes("zebra-visible", 2);
    a.zebra(ZebraDef::new(vec![key_of(a.st(), 0)]));
    let d = draw(a.st()).expect("Analyse gezeichnet");
    assert_eq!(d.data.bodies, vec![0]);
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.params[0].mode[2], 20.0);
    assert!(d.data.vertices.iter().all(|v| v.slot == 0));
}

#[test]
fn hidden_zebra_draws_nothing() {
    let mut a = App::cubes("zebra-hidden", 2);
    let id = a.zebra_on(&[0, 1], 20);
    assert!(draw(a.st()).is_some());
    a.state().document.set_analysis_visible(id, false);
    a.settle(1);
    assert!(draw(a.st()).is_none());
    assert!(a.st().analysis.is_none());
}

#[test]
fn newest_visible_analysis_wins_per_body() {
    let mut a = App::cubes("zebra-newest", 2);
    a.zebra_on(&[0, 1], 5);
    let b = a.zebra_on(&[1], 9);
    let n0 = a.st().bodies[0].mesh.positions.len();
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![0, 1]);
    assert_eq!(d.params.len(), 2);
    assert_eq!(repetitions_of(&d, 0..n0), vec![5.0], "Körper 0 bei A");
    let all = d.data.vertices.len();
    assert_eq!(repetitions_of(&d, n0..all), vec![9.0], "Körper 1 bei B");

    a.state().document.set_analysis_visible(b, false);
    a.settle(1);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![0, 1]);
    assert_eq!(d.params.len(), 1);
    assert_eq!(
        repetitions_of(&d, 0..d.data.vertices.len()),
        vec![5.0],
        "B ausgeblendet: Körper 1 wieder bei A"
    );
}

#[test]
fn several_zebras_visible_at_once() {
    let mut a = App::cubes("zebra-several", 2);
    a.zebra_on(&[0], 4);
    a.zebra_on(&[1], 7);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![0, 1]);
    assert_eq!(d.params.len(), 2);
    let n0 = a.st().bodies[0].mesh.positions.len();
    assert_eq!(repetitions_of(&d, 0..n0), vec![4.0]);
    assert_eq!(repetitions_of(&d, n0..d.data.vertices.len()), vec![7.0]);
}

#[test]
fn deleted_body_is_skipped_and_warns_when_none_left() {
    let mut a = App::cubes("zebra-deleted", 2);
    let k1 = key_of(a.st(), 1);
    let id = a.zebra_on(&[0, 1], 20);
    assert!(!zebra::has_warning(a.st(), id));
    assert_eq!(zebra::row_hint(a.st(), id), "");

    a.state().delete_body(0).unwrap();
    a.settle(1);
    assert!(a.st().document.analysis(id).is_some(), "Analyse bleibt");
    assert!(!zebra::has_warning(a.st(), id));
    let rest = planora_app::mass_cache::body_index(a.st(), k1).unwrap();
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![rest]);

    a.state().delete_body(rest).unwrap();
    a.settle(2);
    assert!(a.st().bodies.is_empty());
    assert!(a.st().document.analysis(id).is_some(), "Analyse bleibt");
    assert!(zebra::has_warning(a.st(), id));
    assert_eq!(zebra::row_hint(a.st(), id), tr("analysis-no-bodies"));
    assert!(draw(a.st()).is_none());
}

#[test]
fn rolled_back_body_is_skipped() {
    let mut a = App::cubes("zebra-rollback", 2);
    a.zebra_on(&[0, 1], 20);
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0, 1]);
    let n = a.st().document.features().len();

    // Marke vor das Feature des zweiten Würfels.
    a.state().document.set_marker(1).unwrap();
    a.state().refresh();
    a.settle(1);
    assert_eq!(a.st().bodies.len(), 1);
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0]);

    a.state().document.set_marker(n).unwrap();
    a.state().refresh();
    a.settle(1);
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0, 1]);
}

#[test]
fn hidden_body_is_not_analysed() {
    let mut a = App::cubes("zebra-hidden-body", 2);
    a.zebra_on(&[0, 1], 20);
    a.state().set_body_hidden(1, true);
    a.settle(1);
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0]);
    a.state().set_body_hidden(1, false);
    a.settle(1);
    assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0, 1]);
}

#[test]
fn no_analysis_without_zebra() {
    let a = App::cubes("zebra-none", 2);
    assert!(draw(a.st()).is_none());
    assert!(a.st().analysis.is_none());
}

#[test]
fn fixed_frame_survives_camera_moves() {
    let mut a = App::cubes("zebra-fixed", 1);
    let mut def = ZebraDef::new(vec![key_of(a.st(), 0)]);
    def.fixed = Some(ZebraView::orthonormal(
        DVec3::new(5.0, -80.0, 40.0),
        DVec3::X,
        DVec3::new(0.0, 0.4, 0.9),
    ));
    let id = a.zebra(def.clone());
    let cam1 = *a.st().camera();
    let mut cam2 = cam1;
    cam2.set_yaw(cam2.yaw() + 0.7);
    cam2.set_pitch(cam2.pitch() - 0.4);
    let s = a.st();
    let p1: AnalysisParams = zebra::draw(s, &cam1).unwrap().params[0];
    let p2 = zebra::draw(s, &cam2).unwrap().params[0];
    assert_eq!(p1, p2, "fixiert: gleiche Streifenbasis unter zwei Kameras");

    def.fixed = None;
    a.state().document.edit_zebra(id, def);
    a.settle(1);
    let s = a.st();
    let p1 = zebra::draw(s, &cam1).unwrap().params[0];
    let p2 = zebra::draw(s, &cam2).unwrap().params[0];
    assert_ne!(p1.eye, p2.eye, "nicht fixiert: folgt der Kamera");
}

#[test]
fn hover_only_bumps_look_version() {
    let mut a = App::cubes("zebra-hover", 2);
    a.zebra_on(&[0], 20);
    zebra::sync(a.state());
    let (g, l) = (
        a.st().analysis_geometry_version,
        a.st().analysis_look_version,
    );
    let faces = a.st().analysis.as_ref().unwrap().faces.clone();
    let tints: Vec<[f32; 4]> = a
        .st()
        .analysis
        .as_ref()
        .unwrap()
        .vertices
        .iter()
        .map(|v| v.tint)
        .collect();

    let face = a.st().bodies[0].mesh.face_ranges[0].face;
    let s = a.state();
    s.set_hover(Some(Pick::Face(FaceRef { body: 0, face })));
    zebra::sync(s);
    let data = s.analysis.as_ref().unwrap();
    assert!(s.analysis_look_version > l, "Aussehen neu");
    assert_eq!(s.analysis_geometry_version, g, "Geometrie bleibt");
    assert_eq!(data.faces, faces);
    let now: Vec<[f32; 4]> = data.vertices.iter().map(|v| v.tint).collect();
    assert_ne!(now, tints, "Hover färbt die Fläche");
    // Ohne Änderung bleibt alles.
    let l2 = s.analysis_look_version;
    zebra::sync(s);
    assert_eq!(s.analysis_look_version, l2);

    let k1 = key_of(s, 1);
    s.document.add_zebra(ZebraDef::new(vec![k1]));
    zebra::sync(s);
    assert!(
        s.analysis_geometry_version > g,
        "neue Analyse: Geometrie neu"
    );
}

/// Kugel r um den Ursprung, deren Fläche eine NURBS-Drehfläche ist; Pole auf der z-Achse (wie
/// `planora-mesh/tests/nurbs_common`).
fn nurbs_sphere_solid(r: f64) -> Solid {
    let mut solid = AnalyticKernel::default().make_sphere(r).unwrap();
    let half = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, -r),
        DVec3::new(r, 0.0, 0.0),
        0.0,
        std::f64::consts::PI,
    )
    .unwrap();
    let ns = NurbsSurface::revolve(&half, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
    let ((u0, u1), (v0, v1)) = ns.domain();
    let surface = Surface::nurbs(ns, true, false).unwrap();
    let (id, f) = solid.faces.iter().next().unwrap();
    let p = DVec3::new(r * 0.6, r * 0.8, 0.0);
    let (ou, ov) = f.surface.project(p);
    let outward = f.surface.normal(ou, ov) * if f.same_sense { 1.0 } else { -1.0 };
    let (nu, nv) = surface.project(p);
    let same_sense = surface.normal(nu, nv).dot(outward) > 0.0;
    let f = &mut solid.faces[id];
    f.surface = surface;
    f.same_sense = same_sense;
    f.patch = Some(UvRect { u0, u1, v0, v1 });
    solid
}

#[test]
fn pole_faces_are_logged_once() {
    const LINE: &str = "pole faces use mesh normals near poles";
    let mut ws = workspace("zebra-pole");
    {
        let s = &mut ws.active_tab_mut().state;
        let shape = StepShape::with_solid("NURBS".into(), 1e-6, nurbs_sphere_solid(10.0));
        s.document
            .add_step_bodies(vec![NewStepBody {
                name: "Kugel".into(),
                shape: Arc::new(shape),
            }])
            .unwrap();
        s.refresh();
    }
    let mut a = App::with(ws);
    assert_eq!(a.st().bodies.len(), 1);
    a.zebra_on(&[0], 20);
    assert_eq!(a.st().analysis.as_ref().unwrap().pole_faces, 1);
    // Weitere Bilder, Hover und Aussehen: kein neuer Eintrag.
    let face = a.st().bodies[0].mesh.face_ranges[0].face;
    a.state()
        .set_hover(Some(Pick::Face(FaceRef { body: 0, face })));
    a.settle(3);
    a.state().set_hover(None);
    a.settle(2);
    let lines = planora_app::diag::recent_lines(200);
    let hits: Vec<&String> = lines.iter().filter(|l| l.contains(LINE)).collect();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].contains("Zebra analysis: 1 pole faces use mesh normals near poles"));
}

#[test]
fn more_than_32_visible_zebras_keep_the_newest() {
    let mut a = App::cubes("zebra-33", 33);
    assert_eq!(a.st().bodies.len(), 33);
    for i in 0..33 {
        let key = key_of(a.st(), i);
        let id = a.state().document.add_zebra(ZebraDef::new(vec![key]));
        assert_ne!(id, 0);
    }
    a.settle(1);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 32);
    assert_eq!(d.data.bodies.len(), 32);
    assert!(!d.data.bodies.contains(&0), "der Körper der ältesten fehlt");
    assert!(d.data.vertices.iter().all(|v| (v.slot as usize) < 32));
}

/// „Analyse zu groß für die Grafikkarte“ landet im Programmprotokoll (die Release-App hat kein
/// sichtbares stderr), genau einmal je Geometrie-Version über mehrere Bilder. Ohne echte
/// GPU-Grenze: die reine Prüfung entscheidet „passt nicht“, die Meldung geht den Weg des
/// Renderers über die von `diag` angemeldete Senke.
#[test]
fn too_large_analysis_is_logged_once_per_geometry() {
    use planora_app::diag;
    use planora_render::gpu::{TOO_LARGE_WARNING, analysis_fits, report_too_large};
    diag::connect_sinks();
    let count = || {
        diag::recent_lines(diag::RING_LINES)
            .iter()
            .filter(|l| l.contains(TOO_LARGE_WARNING))
            .count()
    };
    let before = count();
    // Eckpunktpuffer über der Gerätegrenze: passt nicht.
    assert!(!analysis_fits(2048, 64, &[16], 1024, 1024));
    let mut reported = None;
    let geometry = u64::MAX - 7;
    for _frame in 0..5 {
        report_too_large(&mut reported, geometry);
    }
    assert_eq!(count(), before + 1, "{:?}", diag::recent_lines(20));
    // Neue Geometrie, wieder zu groß: eine weitere Zeile.
    for _frame in 0..3 {
        report_too_large(&mut reported, geometry + 1);
    }
    assert_eq!(count(), before + 2);
}

/// Alle Texte eines Bildes (wie `scan` in `curvature_map_dialog.rs`).
fn texts_of(out: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(s) => s.iter().for_each(|x| walk(x, texts)),
            egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for c in &out.shapes {
        walk(&c.shape, &mut texts);
    }
    texts
}

/// TP 10 Paket 3 Task 6 (P3-6): passt die Analyse nicht ganz auf die Grafikkarte (künstlich
/// kleine Puffergrenze über `Workspace::analysis_limits`), kommen die Körper hoch, die passen;
/// der übrige erscheint normal. Das Fenster nennt die Zahl, das Protokoll einmal je
/// Geometrie-Stand, nicht je Bild.
#[test]
fn oversized_analysis_uploads_what_fits_and_names_the_rest() {
    use planora_app::diag;
    use planora_render::analysis::{AnalysisLimits, AnalysisVertex, GpuFace};
    use planora_render::gpu::TOO_LARGE_WARNING;
    diag::connect_sinks();
    let count = || {
        diag::recent_lines(diag::RING_LINES)
            .iter()
            .filter(|l| l.contains(TOO_LARGE_WARNING))
            .count()
    };
    let mut a = App::cubes("zebra-too-large", 3);
    a.state().set_body_selection(vec![0, 1, 2]);
    planora_app::zebra_dialog::open(a.app.ws_mut());
    a.settle(2);
    let full = draw(a.st()).expect("Vorschau gezeichnet");
    assert_eq!(full.data.bodies, vec![0, 1, 2]);
    // Grenze: genau die ersten zwei Körper passen.
    let two = full.data.body_ends[1];
    let bytes = [
        two.vertices * std::mem::size_of::<AnalysisVertex>(),
        two.indices * 4,
        two.faces * std::mem::size_of::<GpuFace>(),
        16,
    ];
    let before = count();
    a.app.ws_mut().analysis_limits = AnalysisLimits {
        max_buffer_size: *bytes.iter().max().unwrap() as u64,
        ..AnalysisLimits::default()
    };
    let mut seen = Vec::new();
    for _ in 0..10 {
        a.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(a.time),
            ..Default::default()
        };
        let mut f = eframe::Frame::_new_kittest();
        let app = &mut a.app;
        let out = a.ctx.run_ui(raw, |ui| app.ui(ui, &mut f));
        seen = texts_of(&out);
        out.drop_without_applying_deltas();
    }
    let d = draw(a.st()).expect("Analyse gezeichnet");
    assert_eq!(
        d.data.bodies,
        vec![0, 1],
        "zwei Körper gefärbt, einer normal"
    );
    let hint = planora_i18n::t_args("analysis-too-large", &[("n", 1i64.into())]);
    assert!(seen.contains(&hint), "{hint:?} not in {seen:?}");
    let faces = planora_i18n::t_args("analysis-face-over-limit", &[("n", 1i64.into())]);
    assert!(!seen.contains(&faces));
    assert_eq!(count(), before + 1, "{:?}", diag::recent_lines(20));
}
