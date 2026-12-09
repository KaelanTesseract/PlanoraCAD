//! Entformung Task 7: Zugänglichkeit in der App — Ebenen der Tiefenkarten verteilen (neueste
//! zuerst, „Beide“ braucht zwei), Inhalt und Schlüssel der Karten, Hinweise der Zeile. Die ganze
//! App bei 1920 × 1080 (je Bild `zebra::sync` vor dem Zeichnen), Würfel wie in
//! `draft_assignment.rs`.

mod common;

use eframe::App as _;
use egui::{Rect, pos2};
use planora_app::access_layers::{access_maps, allocate_layers, lacks_layer};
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
    s.camera = OrbitCamera {
        target: glam::Vec3::new(5.0, 5.0, 5.0),
        distance: 160.0,
        pitch: 1.0,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s.fit_pending = false;
}

fn key_of(s: &AppState, i: usize) -> BodyKey {
    s.document.body_key(s.bodies[i].source)
}

fn draw(s: &AppState) -> Option<AnalysisDraw> {
    zebra::draw(s, &s.camera)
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

#[test]
fn four_single_layers_fit() {
    let order = [
        (analysis(4), AccessSides::One),
        (analysis(3), AccessSides::Flipped),
        (analysis(2), AccessSides::One),
        (Owner::Preview, AccessSides::Flipped),
    ];
    assert_eq!(
        allocate_layers(&order),
        [
            (analysis(4), [0, -1]),
            (analysis(3), [1, -1]),
            (analysis(2), [2, -1]),
            (Owner::Preview, [3, -1]),
        ]
    );

    let mut a = App::cubes("access-four", 4);
    let ids: Vec<u32> = (0..4)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    let maps = access_maps(a.st()).expect("maps");
    assert_eq!(maps.layers.len(), 4);
    // Neueste zuerst: die zuletzt angelegte bekommt Ebene 0.
    for (n, &id) in ids.iter().rev().enumerate() {
        assert_eq!(a.layers_of(id), [n as i32, -1]);
        assert!(!lacks_layer(a.st(), id));
    }
}

#[test]
fn fifth_is_grey() {
    let order: Vec<(Owner, AccessSides)> = (1..=5)
        .rev()
        .map(|id| (analysis(id), AccessSides::One))
        .collect();
    let got = allocate_layers(&order);
    assert_eq!(got[3], (analysis(2), [3, -1]));
    assert_eq!(got[4], (analysis(1), NONE), "oldest gets no layer");

    let mut a = App::cubes("access-fifth", 5);
    let ids: Vec<u32> = (0..5)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    assert_eq!(access_maps(a.st()).unwrap().layers.len(), 4);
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

#[test]
fn both_needs_two_and_stays_grey_with_one_left() {
    let order = [
        (analysis(5), AccessSides::One),
        (analysis(4), AccessSides::Both),
        (analysis(3), AccessSides::Both),
        (analysis(2), AccessSides::One),
        (analysis(1), AccessSides::One),
    ];
    assert_eq!(
        allocate_layers(&order),
        [
            (analysis(5), [0, -1]),
            (analysis(4), [1, 2]),
            (analysis(3), NONE),
            (analysis(2), [3, -1]),
            (analysis(1), NONE),
        ],
        "both with one layer left is grey; a later single one still fits"
    );

    let mut a = App::cubes("access-both-grey", 4);
    let both = a.access_on(&[0], AccessSides::Both);
    for i in 1..4 {
        a.access_on(&[i], AccessSides::One);
    }
    a.settle(1);
    assert_eq!(a.layers_of(both), NONE, "completely grey");
    assert!(lacks_layer(a.st(), both));
    assert_eq!(a.hint(both), planora_i18n::t("access-too-many"));
    assert_eq!(access_maps(a.st()).unwrap().layers.len(), 3);
}

#[test]
fn freed_layer_recolours_after_delete() {
    let mut a = App::cubes("access-freed", 4);
    let both = a.access_on(&[0], AccessSides::Both);
    let ones: Vec<u32> = (1..4)
        .map(|i| a.access_on(&[i], AccessSides::One))
        .collect();
    a.settle(1);
    assert_eq!(a.layers_of(both), NONE);
    let key = access_maps(a.st()).unwrap().key;

    a.state().document.delete_analysis(ones[1]);
    a.settle(2);
    assert_eq!(a.layers_of(both), [2, 3], "both gets the two free layers");
    assert!(!lacks_layer(a.st(), both));
    assert_ne!(a.hint(both), planora_i18n::t("access-too-many"));
    let maps = access_maps(a.st()).unwrap();
    assert_eq!(maps.layers.len(), 4);
    assert_ne!(maps.key, key, "maps rebuilt");
    assert_eq!(maps.layers[2].direction, glam::Vec3::Z);
    assert_eq!(maps.layers[3].direction, -glam::Vec3::Z);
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
    a.state().camera.distance = 90.0;
    a.state().camera.yaw += 0.7;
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
