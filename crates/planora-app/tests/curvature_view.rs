//! Krümmung Task 7: gemeinsame Zuordnung der Flächenanalysen (Zebra, Krümmungskarte,
//! Minimalradius), Vorschauen, Parameter je Platz und Protokoll. Die ganze App bei 1920 × 1080
//! (je Bild `zebra::sync` vor dem Zeichnen), Würfel wie in `center_of_mass.rs`.

mod common;

use eframe::App as _;
use egui::{Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::curvature_map;
use planora_app::curvature_map_dialog::CurvatureMapDialog;
use planora_app::feature_dialog::FeatureDialog;
use planora_app::min_radius_dialog::MinRadiusDialog;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::zebra::{self, Owner};
use planora_drawing::BodyKey;
use planora_exchange::ExchangeMesh;
use planora_feature::{CurvatureDef, FeatureId, MinRadiusDef, NewStepBody, StepShape, ZebraDef};
use planora_kernel::{AnalyticKernel, Kernel, Solid, Surface, UvRect};
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DVec3, TAU};
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::analysis::{ANALYSIS_GAUSS, gauss_factor, mesh_curvature_runs};
use planora_render::gpu::{AnalysisDraw, analysed_for_paint};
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

/// `n` Würfel 10 nebeneinander (je ein Quader-Feature); liefert die Feature-Kennungen.
fn cubes(ws: &mut Workspace, n: usize) -> Vec<FeatureId> {
    let tab = ws.active_tab_mut();
    (0..n)
        .map(|_| {
            let id = tab.state.create_box(DVec3::splat(10.0)).unwrap();
            tab.observe_history(false);
            id
        })
        .collect()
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

/// Raumdiagonale der gemeinsamen Hülle der Körper `idx` (unabhängig nachgerechnet).
fn diagonal(s: &AppState, idx: &[usize]) -> f64 {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &i in idx {
        lo = lo.min(s.bodies[i].bounds.0);
        hi = hi.max(s.bodies[i].bounds.1);
    }
    (hi - lo).length()
}

/// Zeilen im Programmprotokoll, die `text` enthalten.
fn log_hits(text: &str) -> Vec<String> {
    planora_app::diag::recent_lines(400)
        .into_iter()
        .filter(|l| l.contains(text))
        .collect()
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

    fn keys(&self, bodies: &[usize]) -> Vec<BodyKey> {
        bodies.iter().map(|&i| key_of(self.st(), i)).collect()
    }

    fn zebra_on(&mut self, bodies: &[usize]) -> u32 {
        let def = ZebraDef::new(self.keys(bodies));
        let id = self.state().document.add_zebra(def);
        assert_ne!(id, 0, "zebra added");
        self.settle(1);
        id
    }

    fn curvature_on(&mut self, bodies: &[usize]) -> u32 {
        let def = CurvatureDef::new(self.keys(bodies));
        let id = self.state().document.add_curvature(def);
        assert_ne!(id, 0, "curvature added");
        self.settle(1);
        id
    }

    fn min_radius_on(&mut self, bodies: &[usize]) -> u32 {
        let def = MinRadiusDef::new(self.keys(bodies));
        let id = self.state().document.add_min_radius(def);
        assert_ne!(id, 0, "minimum radius added");
        self.settle(1);
        id
    }

    /// Besitzer des Körpers `i` nach der gemeinsamen Zuordnung.
    fn owner(&self, i: usize) -> Option<Owner> {
        zebra::assignment(self.st())
            .into_iter()
            .find(|&(j, _)| j == i)
            .map(|(_, o)| o)
    }

    fn add_step_body(&mut self, solid: Solid) {
        let s = self.state();
        let shape = StepShape::with_solid("NURBS".into(), 1e-6, solid);
        s.document
            .add_step_bodies(vec![NewStepBody {
                name: "Body".into(),
                shape: Arc::new(shape),
            }])
            .unwrap();
        s.refresh();
        self.settle(1);
    }
}

#[test]
fn visible_curvature_puts_its_bodies_into_the_analysis() {
    let mut a = App::cubes("curv-visible", 2);
    a.curvature_on(&[0]);
    let d = draw(a.st()).expect("analysis drawn");
    assert_eq!(d.data.bodies, vec![0]);
    assert_eq!(d.params.len(), 1);
    assert!(d.data.vertices.iter().all(|v| v.slot == 0));
    let l_a = diagonal(a.st(), &[0]);
    assert!((l_a - 300f64.sqrt()).abs() < 1e-9, "{l_a}");
    assert_eq!(d.params[0].mode[0], ANALYSIS_GAUSS);
    assert_eq!(d.params[0].mode[1], 0.0, "smooth");
    assert_eq!(d.params[0].mode[2], gauss_factor(l_a, 50));
    assert_eq!(d.params[0].mode[3], 1.0, "opacity");
    assert_eq!(d.params[0].flags, [0.0; 4]);
}

#[test]
fn reference_length_follows_selection_and_geometry() {
    let mut ws = workspace("curv-length");
    let ids = cubes(&mut ws, 3);
    let mut a = App::with(ws);
    let (ka, kb) = (key_of(a.st(), 0), key_of(a.st(), 1));
    let id = a.curvature_on(&[0, 1]);
    let l_ab = diagonal(a.st(), &[0, 1]);
    let l_a = diagonal(a.st(), &[0]);
    assert!(l_ab > l_a + 1.0, "{l_ab} {l_a}");
    assert!((curvature_map::reference_length(a.st(), &[ka, kb]) - l_ab).abs() < 1e-12);
    assert_eq!(
        draw(a.st()).unwrap().params[0].mode[2],
        gauss_factor(l_ab, 50)
    );

    // B aus der Auswahl.
    a.state()
        .document
        .edit_curvature(id, CurvatureDef::new(vec![ka]));
    a.settle(1);
    assert_eq!(
        draw(a.st()).unwrap().params[0].mode[2],
        gauss_factor(l_a, 50)
    );

    // A vergrößern (Feature ändern): neue Hülle, neuer Wert.
    {
        let s = a.state();
        let mut d = FeatureDialog::new(s, ids[0]).expect("box dialog");
        d.set_box_size(DVec3::splat(20.0));
        d.apply(s).unwrap();
    }
    a.settle(1);
    let i = planora_app::mass_cache::body_index(a.st(), ka).unwrap();
    let l_big = diagonal(a.st(), &[i]);
    assert!((l_big - 1200f64.sqrt()).abs() < 1e-9, "{l_big}");
    assert_eq!(
        draw(a.st()).unwrap().params[0].mode[2],
        gauss_factor(l_big, 50)
    );

    // Andere Analysen ändern `L` nicht.
    a.zebra_on(&[2]);
    a.min_radius_on(&[1, 2]);
    let d = draw(a.st()).unwrap();
    let gauss: Vec<f32> = d
        .params
        .iter()
        .filter(|p| p.mode[0] == ANALYSIS_GAUSS)
        .map(|p| p.mode[2])
        .collect();
    assert_eq!(gauss, vec![gauss_factor(l_big, 50)]);
    // Gelöschte Körper zählen nicht; ohne Körper 0.
    assert_eq!(curvature_map::reference_length(a.st(), &[]), 0.0);
}

#[test]
fn newest_wins_across_kinds() {
    let mut a = App::cubes("curv-newest", 2);
    let z = a.zebra_on(&[0, 1]);
    let c = a.curvature_on(&[1]);
    let m = a.min_radius_on(&[0]);
    assert_eq!(a.owner(0), Some(Owner::Analysis(m)));
    assert_eq!(a.owner(1), Some(Owner::Analysis(c)));
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 2, "zebra owns no body");
    let n0 = a.st().bodies[0].mesh.positions.len();
    let kinds = |range: std::ops::Range<usize>| {
        let mut k: Vec<f32> = d.data.vertices[range]
            .iter()
            .map(|v| d.params[v.slot as usize].mode[0])
            .collect();
        k.dedup();
        k
    };
    assert_eq!(kinds(0..n0), vec![4.0], "body A: minimum radius");
    assert_eq!(kinds(n0..d.data.vertices.len()), vec![1.0], "body B: Gauss");

    a.state().document.set_analysis_visible(m, false);
    a.settle(1);
    assert_eq!(a.owner(0), Some(Owner::Analysis(z)));
    assert_eq!(a.owner(1), Some(Owner::Analysis(c)));
}

#[test]
fn preview_of_each_dialog_wins() {
    let mut a = App::cubes("curv-preview", 2);
    let z = a.zebra_on(&[0, 1]);
    let c = a.curvature_on(&[1]);
    let m = a.min_radius_on(&[0]);
    let keys_a = a.keys(&[0]);
    let keys_ab = a.keys(&[0, 1]);

    // Neue Krümmungsvorschau auf A schlägt Analyse 3.
    // Über das offene Fenster: es schreibt die Vorschau je Bild und räumt sie sonst weg.
    a.app.ws_mut().active_tab_mut().curvature_map_dialog = Some(CurvatureMapDialog {
        def: CurvatureDef::new(keys_a.clone()),
        editing: None,
        gone_message: None,
        gone_id: None,
    });
    a.settle(1);
    assert_eq!(a.owner(0), Some(Owner::Preview));
    assert_eq!(a.owner(1), Some(Owner::Analysis(c)));
    let (editing, surface) = zebra::active_preview(a.st()).unwrap();
    assert_eq!(editing, None);
    assert!(matches!(surface, planora_feature::SurfaceRef::Curvature(_)));

    // Vorschau der bearbeiteten Analyse 2 gilt als neueste (P3-10): sie schlägt auch die
    // neuere Analyse 3 an A; B hat ebenfalls die Vorschau.
    a.app.ws_mut().active_tab_mut().curvature_map_dialog = Some(CurvatureMapDialog {
        def: CurvatureDef::new(keys_ab.clone()),
        editing: Some(c),
        gone_message: None,
        gone_id: None,
    });
    a.settle(1);
    assert_eq!(a.owner(0), Some(Owner::Preview));
    assert_ne!(a.owner(0), Some(Owner::Analysis(m)));
    assert_eq!(a.owner(1), Some(Owner::Preview));

    // Minimalradius-Vorschau: ebenso; ohne Vorschau wieder die Analysen.
    planora_app::curvature_map_dialog::close(a.app.ws_mut().active_tab_mut());
    a.app.ws_mut().active_tab_mut().min_radius_dialog = Some(MinRadiusDialog {
        def: MinRadiusDef::new(keys_ab),
        editing: None,
        gone_message: None,
        gone_id: None,
    });
    a.settle(1);
    assert_eq!(a.owner(0), Some(Owner::Preview));
    assert_eq!(a.owner(1), Some(Owner::Preview));
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.params[0].mode[0], 4.0);
    a.app.ws_mut().active_tab_mut().min_radius_dialog = Some(MinRadiusDialog {
        def: MinRadiusDef::new(Vec::new()),
        editing: Some(m),
        gone_message: None,
        gone_id: None,
    });
    a.settle(1);
    assert_eq!(
        a.owner(0),
        Some(Owner::Analysis(z)),
        "edited 3 without bodies"
    );
    planora_app::min_radius_dialog::close(a.app.ws_mut().active_tab_mut());
    a.settle(1);
    assert_eq!(a.owner(0), Some(Owner::Analysis(m)));
}

#[test]
fn more_than_32_mixed_analyses_keep_the_newest() {
    const LINE: &str = "Surface analysis: 8 analyses exceed the 32 slots; the oldest are not shown";
    let mut a = App::cubes("curv-40", 40);
    assert_eq!(a.st().bodies.len(), 40);
    for i in 0..40 {
        let key = key_of(a.st(), i);
        let id = if i < 20 {
            a.state().document.add_zebra(ZebraDef::new(vec![key]))
        } else {
            a.state()
                .document
                .add_curvature(CurvatureDef::new(vec![key]))
        };
        assert_ne!(id, 0);
    }
    a.settle(3);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 32);
    assert_eq!(d.data.bodies, (8..40).collect::<Vec<_>>());
    assert!(d.data.vertices.iter().all(|v| (v.slot as usize) < 32));
    assert_eq!(d.params.iter().filter(|p| p.mode[0] == 0.0).count(), 12);
    assert_eq!(d.params.iter().filter(|p| p.mode[0] == 1.0).count(), 20);
    // Hover baut nicht neu und protokolliert nicht erneut.
    let face = a.st().bodies[10].mesh.face_ranges[0].face;
    a.state()
        .set_hover(Some(Pick::Face(FaceRef { body: 10, face })));
    a.settle(2);
    assert_eq!(log_hits(LINE).len(), 1, "{:?}", log_hits("slots"));
}

#[test]
fn min_radius_params_hold_inverse_radii() {
    let mut a = App::cubes("curv-minradius", 1);
    a.min_radius_on(&[0]);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params[0].mode, [4.0, 1.0, 0.04, 1.0]);
    assert_eq!(d.params[0].flags, [0.0; 4]);
}

/// Netzkugel (gemeinsame Ecken, nach außen gewendet) mit Radius `r`, 32 Segmente, 16 Ringe.
fn sphere_mesh(r: f32) -> ExchangeMesh {
    let (segments, rings) = (32u32, 16u32);
    let mut positions = vec![[0.0, 0.0, r]];
    for i in 1..rings {
        let theta = std::f32::consts::PI * i as f32 / rings as f32;
        for j in 0..segments {
            let phi = std::f32::consts::TAU * j as f32 / segments as f32;
            positions.push([
                r * theta.sin() * phi.cos(),
                r * theta.sin() * phi.sin(),
                r * theta.cos(),
            ]);
        }
    }
    positions.push([0.0, 0.0, -r]);
    let south = (positions.len() - 1) as u32;
    let ring = |i: u32, j: u32| 1 + (i - 1) * segments + j % segments;
    let mut indices = Vec::new();
    for j in 0..segments {
        indices.extend([0, ring(1, j), ring(1, j + 1)]);
        indices.extend([south, ring(rings - 1, j + 1), ring(rings - 1, j)]);
    }
    for i in 1..rings - 1 {
        for j in 0..segments {
            let (a, b) = (ring(i, j), ring(i, j + 1));
            let (c, d) = (ring(i + 1, j), ring(i + 1, j + 1));
            indices.extend([a, c, b, b, c, d]);
        }
    }
    ExchangeMesh { positions, indices }
}

/// TP 10 Paket 3 Task 10 (P3-14): Ein Netzkörper in der Krümmungskarte bekommt diskrete
/// Krümmungen je Ecke, auf dem exakten Weg in `uv` (Zeile mit `MESH_VERTEX_CURVATURE`), im
/// Rückfall in der Eckentextur. Eine geschlossene Netzkugel hat keine grau gezeichnete Ecke.
#[test]
fn mesh_body_gets_discrete_curvature_colours() {
    use planora_render::analysis::{FACE_MESH, MESH_VERTEX_CURVATURE, VERTEX_INVALID_K};
    let mut a = App::cubes("curv-mesh", 1);
    a.state()
        .import_mesh("Mesh", Arc::new(sphere_mesh(5.0)), 10.0)
        .unwrap();
    a.settle(1);
    let mesh = (0..a.st().bodies.len())
        .find(|&i| a.st().is_mesh(i))
        .expect("mesh body");
    a.curvature_on(&[mesh]);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.bodies, vec![mesh], "drawn, not invisible");
    assert_eq!(analysed_for_paint(false, &d.data.bodies), None);
    assert_eq!(analysed_for_paint(true, &d.data.bodies), Some(&[mesh][..]));
    assert_eq!(d.data.faces.len(), 1);
    assert_eq!(d.data.faces[0].kind, FACE_MESH);
    assert_eq!(d.data.faces[0].a, MESH_VERTEX_CURVATURE);
    assert!(!d.data.vertices.is_empty());
    assert!(
        d.data.vertex_evals.is_empty(),
        "exact path needs no texture"
    );
    // Kugel r ≈ 5 (die Einheit des Imports zählt nicht): alle Ecken mit Wert, konvex.
    for v in d.data.vertices.iter() {
        assert!(
            v.uv[0] < VERTEX_INVALID_K && v.uv[1] < VERTEX_INVALID_K,
            "{:?}",
            v.uv
        );
        assert!(v.uv[0] > 0.0 && v.uv[1] > 0.0, "convex: {:?}", v.uv);
    }

    // Rückfall ohne Speicherpuffer: dieselben Werte in der Eckentextur.
    let exact: Vec<[f32; 2]> = d.data.vertices.iter().map(|v| v.uv).collect();
    a.app.ws_mut().analysis_exact = false;
    a.settle(2);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.data.vertex_evals.len(), d.data.vertices.len());
    for (e, k) in d.data.vertex_evals.iter().zip(&exact) {
        assert_eq!([e.k1, e.k2], *k, "same values as on the exact path");
    }
}

/// Mittlere erste Hauptkrümmung der Ecken der Analyse.
fn mean_k1(s: &AppState) -> f32 {
    let d = draw(s).unwrap();
    let n = d.data.vertices.len() as f32;
    d.data.vertices.iter().map(|v| v.uv[0]).sum::<f32>() / n
}

fn mesh_index(a: &App) -> usize {
    (0..a.st().bodies.len())
        .find(|&i| a.st().is_mesh(i))
        .expect("mesh body")
}

/// TP 10 Nacharbeit Task 7 (N6): Ohne Krümmungskarte rechnet ein Netzkörper keine Krümmung.
#[test]
fn zebra_on_a_mesh_body_computes_no_curvature() {
    let mut a = App::cubes("curv-mesh-zebra", 1);
    a.state()
        .import_mesh("Mesh", Arc::new(sphere_mesh(5.0)), 10.0)
        .unwrap();
    a.settle(1);
    let mesh = mesh_index(&a);
    a.zebra_on(&[mesh]);
    assert_eq!(mesh_curvature_runs(), 0);
}

/// Ein zweiter Neubau mit demselben Netz nimmt die Krümmung aus dem Zwischenspeicher.
#[test]
fn two_curvature_rebuilds_compute_once() {
    let mut a = App::cubes("curv-mesh-cache", 2);
    a.state()
        .import_mesh("Mesh", Arc::new(sphere_mesh(5.0)), 10.0)
        .unwrap();
    a.settle(1);
    let mesh = mesh_index(&a);
    a.curvature_on(&[mesh]);
    assert_eq!(mesh_curvature_runs(), 1);
    let before = a.st().analysis_geometry_version;
    // Eine zweite Analyse auf einem Würfel anlegen und wieder ausblenden: beides baut die Analyse
    // neu; die Krümmung des Netzes kommt dabei aus dem Zwischenspeicher.
    let other = a.curvature_on(&[0]);
    a.state().document.set_analysis_visible(other, false);
    a.settle(2);
    assert_ne!(a.st().analysis_geometry_version, before, "rebuilt");
    assert_eq!(mesh_curvature_runs(), 1);
    let d = draw(a.st()).unwrap();
    for v in d.data.vertices.iter() {
        assert!(v.uv[0] > 0.0 && v.uv[1] > 0.0, "convex: {:?}", v.uv);
    }
}

/// Review Focus 5: Ein anderer Maßstab ist ein anderer Stand, die alte Krümmung gilt nicht mehr.
#[test]
fn scaled_mesh_body_does_not_reuse_stale_curvature() {
    use planora_exchange::MeshTransform;
    let mut a = App::cubes("curv-mesh-scale", 1);
    a.state()
        .import_mesh("Mesh", Arc::new(sphere_mesh(5.0)), 10.0)
        .unwrap();
    a.settle(1);
    let mesh = mesh_index(&a);
    a.curvature_on(&[mesh]);
    let first = mean_k1(a.st());
    a.state()
        .set_mesh_transform(
            mesh,
            MeshTransform {
                // Der Import mit Einheit 10 hat Maßstab 10; doppelt so groß ist 20.
                scale: 20.0,
                ..MeshTransform::IDENTITY
            },
        )
        .unwrap();
    a.settle(2);
    assert_eq!(mesh_curvature_runs(), 2);
    let second = mean_k1(a.st());
    assert!(
        (second / first - 0.5).abs() < 0.1,
        "k halves with double radius: {first} -> {second}"
    );
}

#[test]
fn degenerate_faces_are_logged_once() {
    const LINE: &str = "Curvature analysis: 1 faces have degenerate points drawn grey";
    let cone = || {
        let mut ws = workspace("curv-cone");
        ws.active_tab_mut().state.create_cone(5.0, 10.0).unwrap();
        ws.active_tab_mut().observe_history(false);
        App::with(ws)
    };
    // Als Zebra-Analyse nie.
    let mut z = cone();
    z.zebra_on(&[0]);
    z.settle(2);
    // Nur dieser Test erzeugt Kegelspitzen (das Protokoll ist prozessweit).
    assert!(log_hits("faces have degenerate points").is_empty());
    drop(z);

    let mut a = cone();
    assert_eq!(a.st().bodies.len(), 1);
    a.curvature_on(&[0]);
    assert_eq!(log_hits(LINE).len(), 1, "{:?}", log_hits("Curvature"));
    // Weitere Bilder, Hover, zweiter sync ohne Änderung: kein neuer Eintrag.
    let face = a.st().bodies[0].mesh.face_ranges[0].face;
    a.state()
        .set_hover(Some(Pick::Face(FaceRef { body: 0, face })));
    a.settle(2);
    zebra::sync(a.state());
    assert_eq!(log_hits(LINE).len(), 1);
}

/// Zylinder r, h, dessen Mantel eine NURBS-Drehfläche vom Grad 8 entlang der Achse ist (über
/// der Grenze der GPU, ohne Pole).
fn degree8_cylinder(r: f64, h: f64) -> Solid {
    let mut solid = AnalyticKernel::default().make_cylinder(r, h).unwrap();
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![DVec3::new(r, 0.0, 0.0), DVec3::new(r, 0.0, h)],
        vec![1.0, 1.0],
    )
    .unwrap()
    .elevated(8)
    .unwrap();
    let ns = NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
    let ((u0, u1), (v0, v1)) = ns.domain();
    let surface = Surface::nurbs(ns, true, false).unwrap();
    let (id, f) = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    let p = DVec3::new(r * 0.6, r * 0.8, h * 0.5);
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

/// Preflight F11: über die GPU-Grenzen gewachsene NURBS-Flächen zeichnet die Krümmung grau
/// und meldet sie; die Zebra-Texte („mesh normals“) gelten nur für Zebra-Besitzer.
#[test]
fn over_limit_nurbs_face_is_logged_for_curvature() {
    const CURVATURE: &str = "Curvature analysis: 1 faces exceed GPU limits and are drawn grey";
    const ZEBRA: &str = "Zebra analysis: 1 faces exceed GPU limits and use mesh normals";
    // Seit TP 10 Paket 3 Task 6 wertet die GPU jeden Kernel-Grad aus: Test-Grenze Grad 7 über
    // die Grenzen der App (`Workspace::analysis_limits`).
    let mut ws = workspace("curv-over-limit");
    ws.analysis_limits.max_degree = 7;
    let mut a = App::with(ws);
    a.add_step_body(degree8_cylinder(5.0, 10.0));
    assert_eq!(a.st().bodies.len(), 1);
    let c = a.curvature_on(&[0]);
    assert_eq!(a.st().analysis.as_ref().unwrap().fallback_faces, 1);
    a.settle(2);
    assert_eq!(log_hits(CURVATURE).len(), 1, "{:?}", log_hits("GPU limits"));
    assert!(log_hits(ZEBRA).is_empty());

    // Als Zebra-Analyse: der Zebra-Text, kein weiterer Krümmungstext.
    a.state().document.set_analysis_visible(c, false);
    a.settle(1);
    a.zebra_on(&[0]);
    a.settle(2);
    assert_eq!(log_hits(ZEBRA).len(), 1);
    assert_eq!(log_hits(CURVATURE).len(), 1);
}

/// Legt eine Analyse der Art `kind` über die Körper `bodies` an.
fn add_kind(a: &mut App, kind: &str, bodies: &[usize]) -> u32 {
    match kind {
        "curvature" => a.curvature_on(bodies),
        _ => a.min_radius_on(bodies),
    }
}

#[test]
fn deleted_body_is_skipped_and_warns_when_none_left() {
    for kind in ["curvature", "min_radius"] {
        let mut a = App::cubes(&format!("curv-deleted-{kind}"), 2);
        let k1 = key_of(a.st(), 1);
        let id = add_kind(&mut a, kind, &[0, 1]);
        assert!(!zebra::has_warning(a.st(), id), "{kind}");
        assert_eq!(zebra::row_hint(a.st(), id), "");

        a.state().delete_body(0).unwrap();
        a.settle(1);
        assert!(a.st().document.analysis(id).is_some(), "analysis stays");
        assert!(!zebra::has_warning(a.st(), id), "{kind}");
        let rest = planora_app::mass_cache::body_index(a.st(), k1).unwrap();
        assert_eq!(draw(a.st()).unwrap().data.bodies, vec![rest], "{kind}");

        a.state().delete_body(rest).unwrap();
        a.settle(2);
        assert!(a.st().bodies.is_empty());
        assert!(a.st().document.analysis(id).is_some(), "analysis stays");
        assert!(zebra::has_warning(a.st(), id), "{kind}");
        assert_eq!(zebra::row_hint(a.st(), id), tr("analysis-no-bodies"));
        assert!(draw(a.st()).is_none(), "{kind}");
    }
}

#[test]
fn rolled_back_body_is_skipped() {
    for kind in ["curvature", "min_radius"] {
        let mut a = App::cubes(&format!("curv-rollback-{kind}"), 2);
        add_kind(&mut a, kind, &[0, 1]);
        assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0, 1], "{kind}");
        let n = a.st().document.features().len();

        // Marke vor das Feature des zweiten Würfels.
        a.state().document.set_marker(1).unwrap();
        a.state().refresh();
        a.settle(1);
        assert_eq!(a.st().bodies.len(), 1);
        assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0], "{kind}");

        a.state().document.set_marker(n).unwrap();
        a.state().refresh();
        a.settle(1);
        assert_eq!(draw(a.st()).unwrap().data.bodies, vec![0, 1], "{kind}");
    }
}

/// TP 10 Paket 3 Task 6 (P3-5): die 32 Plätze gelten je sichtbarer Analyse. 40 Analysen, die
/// 8 neuesten ausgeblendet: die 32 sichtbaren (auch die ältesten) bekommen alle einen Platz,
/// keine fällt weg, kein Protokoll über verworfene Plätze.
#[test]
fn hidden_analyses_take_no_slot() {
    let mut a = App::cubes("curv-40-hidden", 40);
    assert_eq!(a.st().bodies.len(), 40);
    let mut ids = Vec::new();
    for i in 0..40 {
        let key = key_of(a.st(), i);
        let id = if i % 2 == 0 {
            a.state().document.add_zebra(ZebraDef::new(vec![key]))
        } else {
            a.state()
                .document
                .add_curvature(CurvatureDef::new(vec![key]))
        };
        assert_ne!(id, 0);
        ids.push(id);
    }
    for &id in &ids[32..] {
        a.state().document.set_analysis_visible(id, false);
    }
    a.settle(3);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params.len(), 32);
    assert_eq!(d.data.bodies, (0..32).collect::<Vec<_>>());
    assert!(d.data.vertices.iter().all(|v| (v.slot as usize) < 32));
    assert!(
        log_hits("slots; the oldest are not shown").is_empty(),
        "{:?}",
        log_hits("slots")
    );
}
