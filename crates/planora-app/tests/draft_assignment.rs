//! Entformung Task 5: Zuordnung und Parameter der Entformschräge in der gemeinsamen Zuordnung
//! der Flächenanalysen. Die ganze App bei 1920 × 1080 (je Bild `zebra::sync` vor dem Zeichnen),
//! Würfel wie in `curvature_view.rs`.

mod common;

use eframe::App as _;
use egui::{Rect, pos2};
use planora_app::app::PlanoraApp;
use planora_app::curvature_map::DraftPreview;
use planora_app::state::AppState;
use planora_app::workspace::Workspace;
use planora_app::zebra::{self, Owner};
use planora_drawing::BodyKey;
use planora_feature::planes::StdAxis;
use planora_feature::{DirectionRef, DraftDef, FaceRef, FeatureId, PullDirection, ZebraDef};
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

    fn draft_on(&mut self, bodies: &[usize], flip: bool) -> u32 {
        let def = DraftDef::new(self.keys(bodies), up(flip));
        let id = self.state().document.add_draft(def);
        assert_ne!(id, 0, "draft added");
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
}

/// Richtung +Z der Ursprungsachse (umgekehrt: −Z).
fn up(flip: bool) -> PullDirection {
    PullDirection {
        reference: DirectionRef::Axis(StdAxis::Z),
        flip,
    }
}

/// Richtung über eine Fläche, die es nicht gibt (verlorener Bezug).
fn lost() -> PullDirection {
    PullDirection {
        reference: DirectionRef::Face(FaceRef {
            origin: 987_654,
            role: "gone".into(),
            hint: DVec3::new(5.0, 5.0, 10.0),
        }),
        flip: false,
    }
}

#[test]
fn draft_body_gets_slot_and_params() {
    let mut a = App::cubes("draft-slot", 1);
    let id = a.draft_on(&[0], false);
    assert_eq!(a.owner(0), Some(Owner::Analysis(id)));
    assert!(!zebra::has_warning(a.st(), id));
    assert_eq!(zebra::row_hint(a.st(), id), "");
    let d = draw(a.st()).expect("draft draws");
    assert_eq!(d.params.len(), 1);
    let p = &d.params[0];
    // Toleranzzone ab Werk an wie Fusion (TP 10 Paket 3, Task 11): ±0,5° über den Winkeln.
    assert_eq!(p.mode, [5.0, 1.0, 0.0, 1.0]);
    assert_eq!(p.flags, [0.0; 4]);
    assert_eq!(p.eye, [-2.0, 2.0, -2.5, 2.5], "zone on: 0.5° offset");
    assert_eq!(p.right, [0.0, 0.0, 1.0, 0.0], "pull direction +Z");
    assert!(d.data.vertices.iter().all(|v| v.slot == 0));
}

#[test]
fn newest_wins_across_kinds() {
    let mut a = App::cubes("draft-newest", 2);
    let z = a.zebra_on(&[0, 1]);
    let d = a.draft_on(&[1], false);
    assert_eq!(a.owner(0), Some(Owner::Analysis(z)));
    assert_eq!(a.owner(1), Some(Owner::Analysis(d)));
    let z2 = a.zebra_on(&[1]);
    assert_eq!(
        a.owner(1),
        Some(Owner::Analysis(z2)),
        "newer zebra wins back"
    );
    a.state().document.set_analysis_visible(z2, false);
    a.settle(1);
    assert_eq!(a.owner(1), Some(Owner::Analysis(d)));
    let draw = draw(a.st()).unwrap();
    let n0 = a.st().bodies[0].mesh.positions.len();
    let mode = |i: usize| draw.params[draw.data.vertices[i].slot as usize].mode[0];
    assert_eq!(mode(0), 0.0, "body A: zebra");
    assert_eq!(mode(n0), 5.0, "body B: draft");
}

#[test]
fn missing_direction_warns_and_draws_nothing() {
    let mut a = App::cubes("draft-lost", 1);
    let def = DraftDef::new(a.keys(&[0]), lost());
    let id = a.state().document.add_draft(def);
    assert_ne!(id, 0);
    a.settle(2);
    assert_eq!(a.owner(0), None, "no slot without a direction");
    assert!(draw(a.st()).is_none(), "body keeps its colour");
    assert!(zebra::has_warning(a.st(), id));
    assert_eq!(
        zebra::row_hint(a.st(), id),
        planora_i18n::t("draft-direction-gone")
    );

    // Ein älteres Zebra färbt den Körper weiter, solange die Richtung fehlt.
    let mut b = App::cubes("draft-lost-zebra", 1);
    let z = b.zebra_on(&[0]);
    let def = DraftDef::new(b.keys(&[0]), lost());
    b.state().document.add_draft(def);
    b.settle(2);
    assert_eq!(b.owner(0), Some(Owner::Analysis(z)));

    // Keine Körper mehr: weiter Warnung, mit dem Text „keine Körper“.
    a.state().delete_body(0).unwrap();
    a.settle(2);
    assert!(zebra::has_warning(a.st(), id));
    assert_eq!(
        zebra::row_hint(a.st(), id),
        planora_i18n::t("analysis-no-bodies")
    );
}

#[test]
fn deleted_body_warns_with_resolvable_direction() {
    let mut a = App::cubes("draft-deleted", 1);
    let id = a.draft_on(&[0], false);
    a.state().delete_body(0).unwrap();
    a.settle(2);
    assert!(zebra::has_warning(a.st(), id));
    assert_eq!(
        zebra::row_hint(a.st(), id),
        planora_i18n::t("analysis-no-bodies")
    );
    assert!(draw(a.st()).is_none());
}

#[test]
fn flip_reverses_direction_param() {
    let mut a = App::cubes("draft-flip", 1);
    a.draft_on(&[0], true);
    let d = draw(a.st()).unwrap();
    assert_eq!(d.params[0].right, [0.0, 0.0, -1.0, 0.0]);
}

#[test]
fn toggle_tolerance_keeps_values_in_preview() {
    let mut a = App::cubes("draft-tol", 1);
    let keys = a.keys(&[0]);
    let mut def = DraftDef::new(keys, up(false));
    def.tolerance_neg = -5.0;
    def.tolerance_pos = 6.0;
    let mut set = |a: &mut App, on: bool| {
        def.tolerance = on;
        a.state().draft_preview = Some(DraftPreview {
            editing: None,
            def: def.clone(),
        });
        a.settle(1);
    };

    set(&mut a, true);
    let p = draw(a.st()).unwrap().params[0];
    assert_eq!(p.mode[..2], [5.0, 1.0]);
    assert_eq!(p.eye, [-2.0, 2.0, -5.0, 6.0]);
    assert_eq!(a.owner(0), Some(Owner::Preview));

    set(&mut a, false);
    let p = draw(a.st()).unwrap().params[0];
    assert_eq!(p.mode[..2], [5.0, 0.0]);
    assert_eq!(p.eye, [-2.0, 2.0, -2.0, 2.0], "zone off");
    let kept = &a.st().draft_preview.as_ref().unwrap().def;
    assert_eq!((kept.tolerance_neg, kept.tolerance_pos), (-5.0, 6.0));

    set(&mut a, true);
    let p = draw(a.st()).unwrap().params[0];
    assert_eq!(p.eye, [-2.0, 2.0, -5.0, 6.0], "values back");
}

/// Richtungsbezug über eine ebene Fläche des Körpers 0.
fn face_direction(a: &App) -> DirectionRef {
    let s = a.st();
    let solid = &s.bodies[0].solid;
    solid
        .faces
        .iter()
        .find_map(|(id, _)| {
            let r = FaceRef::from_face(solid, id, &s.kernel.tolerance).ok()?;
            let d = DirectionRef::Face(r);
            planora_feature::resolve_direction(&s.document, &d, &[solid], &s.kernel.tolerance)
                .ok()
                .map(|_| d)
        })
        .expect("a planar face")
}

#[test]
fn face_direction_is_cached_per_revision_and_lost_with_the_face() {
    let mut a = App::cubes("draft-cache", 1);
    let r = face_direction(&a);
    let def = DraftDef::new(
        a.keys(&[0]),
        PullDirection {
            reference: r.clone(),
            flip: false,
        },
    );
    let id = a.state().document.add_draft(def);
    assert_ne!(id, 0);
    a.settle(3);
    let misses = a.st().direction_cache.misses();
    assert_eq!(
        misses, 1,
        "frames, browser hints and properties share one resolve"
    );
    for _ in 0..3 {
        assert!(planora_app::direction_cache::resolved_direction(a.st(), &r).is_some());
        assert!(!zebra::has_warning(a.st(), id));
        zebra::row_hint(a.st(), id);
    }
    assert_eq!(
        a.st().direction_cache.misses(),
        misses,
        "same revision: cache hit"
    );

    a.state().delete_body(0).unwrap();
    a.settle(2);
    assert_eq!(
        planora_app::direction_cache::resolved_direction(a.st(), &r),
        None
    );
    assert!(
        a.st().direction_cache.misses() > misses,
        "new revision: resolved again"
    );
    assert!(zebra::has_warning(a.st(), id));
}

#[test]
fn rollback_invalidates_the_cached_direction() {
    let mut a = App::cubes("draft-cache-rollback", 1);
    let r = face_direction(&a);
    assert!(planora_app::direction_cache::resolved_direction(a.st(), &r).is_some());
    a.state().document.set_marker(0).unwrap();
    a.state().refresh();
    a.settle(1);
    assert_eq!(
        planora_app::direction_cache::resolved_direction(a.st(), &r),
        None
    );
}
