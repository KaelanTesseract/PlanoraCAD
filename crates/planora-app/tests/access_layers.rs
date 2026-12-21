//! Entformung Task 7: Zugänglichkeit in der App — Ebenen der Tiefenkarten verteilen (neueste
//! zuerst, „Beide“ braucht zwei), Inhalt und Schlüssel der Karten, Hinweise der Zeile. Die ganze
//! App bei 1920 × 1080 (je Bild `zebra::sync` vor dem Zeichnen), Würfel wie in
//! `draft_assignment.rs`.

mod common;

use eframe::App as _;
use egui::{Rect, pos2};
use planora_app::access_layers::{
    AccessGpu, access_maps, allocate_layers, lacks_layer, set_gpu_status,
};
use planora_app::app::PlanoraApp;
use planora_app::browser::{AnalysisRow, analysis_row_hint};
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::zebra::{self, Owner};
use planora_drawing::BodyKey;
use planora_feature::planes::{PlaneBase, StdAxis};
use planora_feature::{
    AccessSides, AccessibilityDef, DirectionRef, FaceRef, FeatureId, SectionDef, StandardPlane,
    ZebraDef,
};
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::OrbitCamera;
use planora_render::access_map::{ACCESS_FALLBACK_LAYERS, MAX_ACCESS_LAYERS};
use planora_render::gpu::AnalysisDraw;

const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const NONE: [i32; 2] = [-1, -1];

fn workspace(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    let mut ws = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    let cfg = common::temp_root(&format!("{prefix}-cfg"));
    std::fs::create_dir_all(&cfg).unwrap();
    ws.config_path = cfg.join("config.json");
    ws
}

/// `n` Würfel 10 (je ein Quader-Feature); liefert die Feature-Kennungen.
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

struct App {
    ctx: egui::Context,
    app: PlanoraApp,
    time: f64,
}

impl App {
    fn cubes(prefix: &str, n: usize) -> App {
        let mut ws = workspace(prefix);
        cubes(&mut ws, n);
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

    /// Zugänglichkeit über `bodies` aus +Z mit den Seiten `sides`.
    fn access_on(&mut self, bodies: &[usize], sides: AccessSides) -> u32 {
        let mut def = AccessibilityDef::new(self.keys(bodies), DirectionRef::Axis(StdAxis::Z));
        def.sides = sides;
        let id = self.state().document.add_accessibility(def);
        assert_ne!(id, 0, "accessibility added");
        self.settle(1);
        id
    }

    /// Ebenen `[A, B]` der Analyse `id` in den Parametern ihres Platzes.
    fn layers_of(&self, id: u32) -> [i32; 2] {
        let s = self.st();
        let d = draw(s).expect("analysis draws");
        let (body, _) = zebra::assignment(s)
            .into_iter()
            .find(|&(_, o)| o == Owner::Analysis(id))
            .expect("analysis owns a body");
        // Eckpunkte liegen je Körper in der Reihenfolge des Baus hintereinander.
        let first: usize = d
            .data
            .bodies
            .iter()
            .take_while(|&&b| b != body)
            .map(|&b| s.bodies[b].mesh.positions.len())
            .sum();
        let p = d.params[d.data.vertices[first].slot as usize];
        assert_eq!(p.mode[0], 6.0, "accessibility mode");
        assert_eq!(p.mode[3], 1.0, "opacity 100 %");
        [p.mode[1] as i32, p.mode[2] as i32]
    }

    fn hint(&self, id: u32) -> String {
        let a = self.st().document.analysis(id).unwrap();
        analysis_row_hint(self.st(), id, AnalysisRow::of(a)).1
    }
}

fn analysis(id: u32) -> Owner {
    Owner::Analysis(id)
}

// TP 10 Paket 3 Task 11 (P3-17): bis zu acht Ebenen, wenn der Grafikspeicher reicht.
#[test]
fn eight_single_layers_fit_when_memory_allows() {
    assert_eq!(MAX_ACCESS_LAYERS, 8);
    let order: Vec<(Owner, AccessSides)> = (1..=8)
        .rev()
        .map(|id| (analysis(id), AccessSides::One))
        .collect();
    let got = allocate_layers(&order);
    for (n, &(owner, layers)) in got.iter().enumerate() {
        assert_eq!(owner, analysis(8 - n as u32));
        assert_eq!(layers, [n as i32, -1]);
    }

    let mut a = App::cubes("access-eight", 8);
    let ids: Vec<u32> = (0..8)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    let maps = access_maps(a.st()).expect("maps");
    assert_eq!(maps.layers.len(), 8);
    // Neueste zuerst: die zuletzt angelegte bekommt Ebene 0.
    for (n, &id) in ids.iter().rev().enumerate() {
        assert_eq!(a.layers_of(id), [n as i32, -1]);
        assert!(!lacks_layer(a.st(), id));
    }
}

#[test]
fn ninth_is_grey() {
    let order: Vec<(Owner, AccessSides)> = (1..=9)
        .rev()
        .map(|id| (analysis(id), AccessSides::One))
        .collect();
    let got = allocate_layers(&order);
    assert_eq!(got[7], (analysis(2), [7, -1]));
    assert_eq!(got[8], (analysis(1), NONE), "oldest gets no layer");

    let mut a = App::cubes("access-ninth", 9);
    let ids: Vec<u32> = (0..9)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    assert_eq!(access_maps(a.st()).unwrap().layers.len(), 8);
    assert_eq!(a.layers_of(ids[0]), NONE, "oldest is grey");
    assert!(lacks_layer(a.st(), ids[0]));
    assert!(
        !zebra::has_warning(a.st(), ids[0]),
        "no warning, only a hint"
    );
    assert_eq!(a.hint(ids[0]), planora_i18n::t("access-too-many"));
    assert!(!lacks_layer(a.st(), ids[1]));
    assert_ne!(a.hint(ids[1]), planora_i18n::t("access-too-many"));
}

// P3-17: Reicht der Grafikspeicher nicht für acht Ebenen, meldet die Grafikkarte die frühere
// Grenze (vier); dann ist schon die fünfte grau.
#[test]
fn fifth_is_grey_when_memory_is_short() {
    let mut a = App::cubes("access-short", 5);
    let ids: Vec<u32> = (0..5)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    assert_eq!(access_maps(a.st()).unwrap().layers.len(), 5);
    set_gpu_status(
        a.st(),
        AccessGpu {
            layer_limit: ACCESS_FALLBACK_LAYERS,
            needs_retry: None,
        },
    );
    a.settle(1);
    assert_eq!(access_maps(a.st()).unwrap().layers.len(), 4);
    assert_eq!(a.layers_of(ids[0]), NONE, "oldest is grey");
    assert_eq!(a.hint(ids[0]), planora_i18n::t("access-too-many"));
    assert_eq!(a.layers_of(ids[1]), [3, -1]);
}

#[test]
fn both_needs_two_and_stays_grey_with_one_left() {
    let order = [
        (analysis(9), AccessSides::One),
        (analysis(8), AccessSides::One),
        (analysis(7), AccessSides::One),
        (analysis(6), AccessSides::One),
        (analysis(5), AccessSides::One),
        (analysis(4), AccessSides::Both),
        (analysis(3), AccessSides::Both),
        (analysis(2), AccessSides::One),
        (analysis(1), AccessSides::One),
    ];
    assert_eq!(
        allocate_layers(&order),
        [
            (analysis(9), [0, -1]),
            (analysis(8), [1, -1]),
            (analysis(7), [2, -1]),
            (analysis(6), [3, -1]),
            (analysis(5), [4, -1]),
            (analysis(4), [5, 6]),
            (analysis(3), NONE),
            (analysis(2), [7, -1]),
            (analysis(1), NONE),
        ],
        "both with one layer left is grey; a later single one still fits"
    );

    let mut a = App::cubes("access-both-grey", 8);
    let both = a.access_on(&[0], AccessSides::Both);
    for i in 1..8 {
        a.access_on(&[i], AccessSides::One);
    }
    a.settle(1);
    assert_eq!(a.layers_of(both), NONE, "completely grey");
    assert!(lacks_layer(a.st(), both));
    assert_eq!(a.hint(both), planora_i18n::t("access-too-many"));
    assert_eq!(access_maps(a.st()).unwrap().layers.len(), 7);
}

#[test]
fn freed_layer_recolours_after_delete() {
    let mut a = App::cubes("access-freed", 8);
    let both = a.access_on(&[0], AccessSides::Both);
    let ones: Vec<u32> = (1..8)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    assert_eq!(a.layers_of(both), NONE);
    let key = access_maps(a.st()).unwrap().key;

    a.state().document.delete_analysis(ones[1]);
    a.settle(2);
    assert_eq!(a.layers_of(both), [6, 7], "both gets the two free layers");
    assert!(!lacks_layer(a.st(), both));
    assert_ne!(a.hint(both), planora_i18n::t("access-too-many"));
    let maps = access_maps(a.st()).unwrap();
    assert_eq!(maps.layers.len(), 8);
    assert_ne!(maps.key, key, "maps rebuilt");
    assert_eq!(maps.layers[6].direction, glam::Vec3::Z);
    assert_eq!(maps.layers[7].direction, -glam::Vec3::Z);
}

/// Höchster Punkt von Körper `i` (z) und Mitte seiner Oberseite.
fn top_centre(s: &AppState, i: usize) -> DVec3 {
    let p = &s.bodies[i].mesh.positions;
    let lo = p.iter().fold(DVec3::splat(f64::MAX), |a, &b| a.min(b));
    let hi = p.iter().fold(DVec3::splat(f64::MIN), |a, &b| a.max(b));
    DVec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, hi.z)
}

/// Liegt über `p` (entlang `layer.direction`) ein Dreieck der Verdecker? Dann erreicht das
/// Werkzeug `p` aus dieser Richtung nicht (dieselbe Frage wie die Tiefenkarte).
fn covered(layer: &planora_render::access_map::AccessLayerInput, p: DVec3) -> bool {
    let d = layer.direction.as_dvec3();
    let right = d.any_orthonormal_vector();
    let up = d.cross(right);
    let flat = |q: DVec3| glam::DVec2::new(q.dot(right), q.dot(up));
    let at = flat(p);
    layer.indices.chunks(3).any(|t| {
        let v: Vec<DVec3> = t
            .iter()
            .map(|&k| glam::Vec3::from(layer.positions[k as usize]).as_dvec3())
            .collect();
        let (a, b, c) = (flat(v[0]), flat(v[1]), flat(v[2]));
        let cross = |o: glam::DVec2, x: glam::DVec2, y: glam::DVec2| (x - o).perp_dot(y - o);
        let (s1, s2, s3) = (cross(a, b, at), cross(b, c, at), cross(c, a, at));
        let inside = (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0);
        let above = v.iter().map(|q| q.dot(d)).fold(f64::MIN, f64::max) > p.dot(d) + 1.0;
        inside && above && cross(a, b, c).abs() > 1e-9
    })
}

/// Zwei Würfel, Würfel 1 über Würfel 0 geschoben (Abstand 10 mm).
fn stacked(prefix: &str) -> App {
    let mut a = App::cubes(prefix, 2);
    let lo = |s: &AppState, i: usize| {
        s.bodies[i]
            .mesh
            .positions
            .iter()
            .fold(DVec3::splat(f64::MAX), |a, &b| a.min(b))
    };
    let (l0, l1) = (lo(a.st(), 0), lo(a.st(), 1));
    let offset = DVec3::new(l0.x - l1.x, l0.y - l1.y, l0.z - l1.z + 20.0);
    a.state().move_body(1, offset).expect("body moved");
    a.settle(3);
    a
}

// TP 10 Paket 3 Task 11 (P3-16, F5): Auch ein sichtbarer, nicht gewählter Körper verdeckt.
#[test]
fn unselected_visible_bodies_occlude() {
    let mut a = stacked("access-unselected");
    a.access_on(&[0], AccessSides::One);
    a.settle(1);
    let n0 = a.st().bodies[0].mesh.positions.len();
    let n1 = a.st().bodies[1].mesh.positions.len();
    let maps = access_maps(a.st()).expect("maps");
    assert_eq!(maps.layers.len(), 1);
    assert_eq!(
        maps.layers[0].positions.len(),
        n0 + n1,
        "the unselected body is an occluder"
    );
    let top = top_centre(a.st(), 0);
    assert!(
        covered(&maps.layers[0], top),
        "body 1 hides the top of body 0 from +Z"
    );
    // Nur Körper 0 ist gewählt: Körper 1 wird nicht eingefärbt.
    let owners: Vec<usize> = zebra::assignment(a.st()).iter().map(|&(b, _)| b).collect();
    assert_eq!(owners, [0]);
}

#[test]
fn hidden_unselected_body_does_not_occlude() {
    let mut a = stacked("access-unselected-hidden");
    a.access_on(&[0], AccessSides::One);
    a.state().set_body_hidden(1, true);
    a.settle(2);
    let maps = access_maps(a.st()).expect("maps");
    assert_eq!(
        maps.layers[0].positions.len(),
        a.st().bodies[0].mesh.positions.len(),
        "hidden bodies do not occlude"
    );
    assert!(!covered(&maps.layers[0], top_centre(a.st(), 0)));
}

#[test]
fn hidden_body_leaves_map_and_rebuilds() {
    let mut a = App::cubes("access-hidden", 2);
    a.access_on(&[0, 1], AccessSides::One);
    a.settle(1);
    let n0 = a.st().bodies[0].mesh.positions.len();
    let n1 = a.st().bodies[1].mesh.positions.len();
    let before = access_maps(a.st()).unwrap();
    assert_eq!(before.layers.len(), 1);
    assert_eq!(before.layers[0].positions.len(), n0 + n1);

    a.state().set_body_hidden(1, true);
    a.settle(2);
    let after = access_maps(a.st()).unwrap();
    assert_ne!(after.key, before.key, "hiding rebuilds the map");
    let body0: Vec<[f32; 3]> = a.st().bodies[0]
        .mesh
        .positions
        .iter()
        .map(|p| p.as_vec3().to_array())
        .collect();
    assert_eq!(*after.layers[0].positions, body0, "only the visible body");
    assert_eq!(
        after.layers[0].indices.len(),
        a.st().bodies[0].mesh.indices.len()
    );

    a.state().set_body_hidden(1, false);
    a.settle(2);
    let back = access_maps(a.st()).unwrap();
    assert_eq!(back.layers[0].positions.len(), n0 + n1);
    assert_ne!(back.key, after.key);
}

#[test]
fn section_does_not_change_map() {
    let mut a = App::cubes("access-section", 1);
    a.access_on(&[0], AccessSides::One);
    a.settle(1);
    let before = access_maps(a.st()).unwrap();
    let section = a
        .state()
        .document
        .add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    assert_ne!(section, 0);
    a.settle(2);
    let after = access_maps(a.st()).unwrap();
    assert_eq!(after.key, before.key);
    assert_eq!(after.layers, before.layers);
}

#[test]
fn unrelated_analysis_keeps_key() {
    let mut a = App::cubes("access-unrelated", 2);
    a.access_on(&[0], AccessSides::One);
    a.settle(1);
    let before = access_maps(a.st()).unwrap();
    // Ein Zebra baut die Analysegeometrie neu, die Tiefenkarten bleiben.
    let key = key_of(a.st(), 1);
    let zebra = a.state().document.add_zebra(ZebraDef::new(vec![key]));
    assert_ne!(zebra, 0);
    a.settle(2);
    let after = access_maps(a.st()).unwrap();
    assert_eq!(after.key, before.key);
    assert!(
        std::sync::Arc::ptr_eq(&before, &after),
        "maps are kept, not rebuilt"
    );
    a.state().document.delete_analysis(zebra);
    a.settle(2);
    let last = access_maps(a.st()).unwrap();
    assert!(std::sync::Arc::ptr_eq(&before, &last));
}

#[test]
fn camera_change_keeps_key() {
    let mut a = App::cubes("access-camera", 1);
    a.access_on(&[0], AccessSides::One);
    a.settle(1);
    let before = access_maps(a.st()).unwrap();
    a.state().camera_mut().distance = 90.0;
    let yaw = a.state().camera().yaw();
    a.state().camera_mut().set_yaw(yaw + 0.7);
    a.settle(2);
    let after = access_maps(a.st()).unwrap();
    assert_eq!(after.key, before.key);
    assert!(
        std::sync::Arc::ptr_eq(&before, &after),
        "maps are kept, not rebuilt"
    );
}

#[test]
fn flipped_uses_minus_d() {
    let mut a = App::cubes("access-flipped", 2);
    let flipped = a.access_on(&[0], AccessSides::Flipped);
    a.settle(1);
    assert_eq!(a.layers_of(flipped), [0, -1]);
    let maps = access_maps(a.st()).unwrap();
    assert_eq!(maps.layers.len(), 1);
    assert_eq!(maps.layers[0].direction, -glam::Vec3::Z);

    let both = a.access_on(&[1], AccessSides::Both);
    a.settle(1);
    assert_eq!(a.layers_of(both), [0, 1], "newest first");
    assert_eq!(a.layers_of(flipped), [2, -1]);
    let maps = access_maps(a.st()).unwrap();
    let dirs: Vec<glam::Vec3> = maps.layers.iter().map(|l| l.direction).collect();
    assert_eq!(dirs, [glam::Vec3::Z, -glam::Vec3::Z, -glam::Vec3::Z]);
}

#[test]
fn missing_direction_warns() {
    let mut a = App::cubes("access-lost", 1);
    let def = AccessibilityDef::new(
        a.keys(&[0]),
        DirectionRef::Face(FaceRef {
            origin: 987_654,
            role: "gone".into(),
            hint: DVec3::new(5.0, 5.0, 10.0),
        }),
    );
    let id = a.state().document.add_accessibility(def);
    assert_ne!(id, 0);
    a.settle(2);
    assert!(zebra::has_warning(a.st(), id));
    assert_eq!(
        zebra::row_hint(a.st(), id),
        planora_i18n::t("draft-direction-gone")
    );
    assert_eq!(a.hint(id), planora_i18n::t("draft-direction-gone"));
    assert!(zebra::assignment(a.st()).is_empty(), "no slot");
    assert!(draw(a.st()).is_none(), "nothing coloured");
    assert!(access_maps(a.st()).is_none(), "no layer");
    assert!(!lacks_layer(a.st(), id), "warning, not the too-many hint");
}

// 10h Task 10: „Beide“ baut das Netz der Verdecker nur einmal; beide Ebenen teilen es.
#[test]
fn both_sides_share_one_mesh() {
    let mut a = App::cubes("access-both-shared", 2);
    a.access_on(&[0, 1], AccessSides::Both);
    a.settle(1);
    let maps = access_maps(a.st()).expect("maps");
    assert_eq!(maps.layers.len(), 2);
    let (up, down) = (&maps.layers[0], &maps.layers[1]);
    assert_eq!(up.direction, glam::Vec3::Z);
    assert_eq!(down.direction, -glam::Vec3::Z);
    assert!(!up.positions.is_empty(), "mesh built");
    assert!(
        std::sync::Arc::ptr_eq(&up.positions, &down.positions),
        "positions shared"
    );
    assert!(
        std::sync::Arc::ptr_eq(&up.indices, &down.indices),
        "indices shared"
    );
    assert_eq!(
        planora_render::access_map::mesh_groups(&maps),
        [0, 0],
        "one upload"
    );
}

// 10h Task 10: Die Kartentextur wird freigegeben, wenn das vorige Bild die Modellansicht zeigte
// und nun ein anderer Tab aktiv ist oder die Modellansicht nicht mehr zu sehen ist.
#[test]
fn release_on_tab_switch_or_leaving_3d() {
    use planora_app::app::access_release_due;
    // Gleicher Tab, weiter 3D: nichts.
    assert!(!access_release_due((0, true), (0, true)));
    // Tabwechsel aus der Modellansicht (in 3D oder in eine Zeichnung).
    assert!(access_release_due((0, true), (1, true)));
    assert!(access_release_due((1, true), (0, false)));
    // Modellansicht verlassen (Zeichnung, Plug-in-Fläche).
    assert!(access_release_due((0, true), (0, false)));
    // Vorher keine Modellansicht: keine Textur aus diesem Tab, nichts freizugeben.
    assert!(!access_release_due((0, false), (0, false)));
    assert!(!access_release_due((0, false), (1, true)));
    assert!(!access_release_due((0, false), (0, true)));
}
