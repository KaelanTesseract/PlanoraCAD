//! Fenster „Bohrung“ (TP 11, Task 12, Spec §3 und §6): Vorauswahl, Wahl von Fläche, Punkt,
//! Skizzenpunkten, Bezugskanten und Ziel in der Ansicht, Griffe und Vorschau. Mit echten Klicks in
//! die Ansicht; das Fenster selbst zeichnet `hole_dialog.rs`. Bilder bei 1920×1080.

mod common;

use common::mischfarbe::streaks;
use common::vorschaubild::{Painter, SIZE};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use planora_app::extrude_dialog::ExtrudeForm;
use planora_app::extrude_grip::Pointer;
use planora_app::extrude_preview::ExtrudePreview;
use planora_app::hole_dialog::{
    HoleExtentKind, HoleField, HoleForm, HolePlacementKind, HoleShapeKind, HoleTapKind,
};
use planora_app::hole_grip::{self, DEPTH, DIAMETER};
use planora_app::hole_pick::HoleHit;
use planora_app::hole_state::HoleSpec;
use planora_app::plane_dialog::PlaneClick;
use planora_app::selection::SelectMode;
use planora_app::state::AppState;
use planora_app::{fonts, viewport};
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
use planora_feature::*;
use planora_i18n::{DisplayUnit, tr, with_unit};
use planora_math::{DVec2, DVec3};
use planora_render::{OrbitCamera, Pick};
use planora_sketch::model::PointId;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: glam::Vec2 = glam::Vec2::new(1920.0, 1080.0);

// ---- Hilfen ---------------------------------------------------------------------------------

/// Zustand mit Fenster; ein Bild läuft wie [`HoleForm::show`] ohne dessen Zeichnung.
struct Rig {
    ctx: egui::Context,
    s: AppState,
    f: HoleForm,
}

/// Quader 60×60×40, in x und y mittig um den Ursprung, Ansicht schräg von oben.
fn quader() -> AppState {
    planora_i18n::set_global(planora_i18n::german());
    let mut s = AppState::new();
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 40.0),
        origin: DVec3::new(-30.0, -30.0, 0.0),
    };
    s.document.add_feature("Quader", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    look(&mut s);
    s
}

fn look(s: &mut AppState) {
    let target = glam::Vec3::new(0.0, 0.0, 40.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 200.0, OrbitCamera::DEFAULT_YAW, 1.2);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    // Das erste Bild stellt die Projektion ein; erst danach stimmen berechnete Klickorte.
    view_frame(&context(), s, vec![]);
}

fn context() -> egui::Context {
    let c = egui::Context::default();
    c.set_fonts(fonts::definitions());
    c
}

fn screen(s: &AppState, p: DVec3) -> Pos2 {
    let v = s.camera().project(p.as_vec3(), VIEW).expect("im Bild");
    pos2(v.x, v.y)
}

fn view_frame(ctx: &egui::Context, s: &mut AppState, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(SCREEN),
        events,
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| viewport::show_in(ui, s, None));
    out.drop_without_applying_deltas();
}

fn click_events(p: Pos2) -> [Vec<Event>; 3] {
    let button = |pressed| Event::PointerButton {
        pos: p,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    [
        vec![Event::PointerMoved(p)],
        vec![button(true)],
        vec![button(false)],
    ]
}

impl Rig {
    fn new(s: AppState) -> Rig {
        let f = HoleForm::new_create(&s);
        Rig::with(s, f)
    }

    fn with(s: AppState, f: HoleForm) -> Rig {
        let mut rig = Rig {
            ctx: context(),
            s,
            f,
        };
        rig.window();
        rig
    }

    fn window(&mut self) {
        self.f.take_clicks(&mut self.s);
        self.f.take_grip(&mut self.s);
        self.f.publish(&mut self.s);
        self.f.publish_grip(&mut self.s);
        self.f.sync_preview(&mut self.s);
    }

    fn click(&mut self, p: DVec3) {
        let at = screen(&self.s, p);
        self.click_px(at);
    }

    fn click_px(&mut self, at: Pos2) {
        for e in click_events(at) {
            view_frame(&self.ctx, &mut self.s, e);
        }
        self.window();
    }

    fn settle_preview(&mut self) {
        let mut pv = self.s.extrude_preview.take().expect("Vorschau");
        pv.settle(&self.s);
        self.s.extrude_preview = Some(pv);
    }

    fn error(&self) -> Option<String> {
        self.f.error(&self.s)
    }

    fn feature(&self) -> HoleFeature {
        self.f.spec(&self.s).expect("vollständig").feature
    }

    fn edges(&self) -> Vec<HoleEdge> {
        match self.feature().placement {
            HolePlacement::AtPoint { edges, .. } => edges,
            p => panic!("{p:?}"),
        }
    }

    /// Die Bohrachse der ersten Bohrung.
    fn origin(&self) -> DVec3 {
        let bodies: Vec<BodyRef> = self
            .s
            .document
            .visible_bodies()
            .iter()
            .map(|v| v.body)
            .collect();
        hole_axes(&self.s.document, &self.feature(), &bodies).unwrap()[0].origin
    }

    /// Zieht den Griff `i` auf den Wert `v`; `end`: der letzte Zeigerzustand.
    fn drag(&mut self, i: usize, v: f64, end: Pointer) {
        let from = hole_grip::grip_point(&self.s, SCREEN, i).expect("Griff im Bild");
        let to = hole_grip::screen_for(&self.s, SCREEN, i, from, v).expect("Ziel im Bild");
        let held = |p, pressed| Pointer {
            down: true,
            pressed,
            pos: Some(p),
            ..Pointer::default()
        };
        hole_grip::grip_input(&mut self.s, SCREEN, Some(from), held(from, true));
        self.window();
        hole_grip::grip_input(&mut self.s, SCREEN, Some(to), held(to, false));
        self.window();
        hole_grip::grip_input(&mut self.s, SCREEN, Some(to), end);
        self.window();
    }
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 0.01, "{a:?} statt {b:?}");
}

/// Skizze auf `plane` mit freien Punkten.
fn sketch(s: &mut AppState, plane: SketchPlane, at: &[DVec2]) -> (FeatureId, Vec<PointId>) {
    let id = s.add_sketch(plane).unwrap();
    s.open_sketch(id).unwrap();
    let session = s.session_sketch_mut().unwrap().1;
    let points = at
        .iter()
        .map(|p| session.add_point(p.x, p.y).unwrap())
        .collect();
    s.close_sketch();
    s.set_selection(None);
    look(s);
    (id, points)
}

fn above(s: &mut AppState, z: f64) -> SketchPlane {
    let plane = s
        .add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: z,
            to: None,
        })
        .unwrap();
    SketchPlane::OnPlane(plane)
}

/// Quader mit einer durchgehenden Bohrung Ø 20 bei (10, 10).
fn drilled() -> (AppState, FeatureId) {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(10.0, 10.0, 40.0));
    let mut feature = rig.feature();
    feature.diameter = 20.0;
    feature.extent = HoleExtent::All;
    let mut s = rig.s;
    HoleForm::finish(&mut s);
    let spec = HoleSpec {
        feature,
        formulas: Formulas::new(),
    };
    let id = s.create_hole(spec).unwrap();
    s.set_selection(None);
    look(&mut s);
    (s, id)
}

// ---- Vorauswahl -----------------------------------------------------------------------------

#[test]
fn nothing_selected_starts_empty_from_sketch() {
    let rig = Rig::new(quader());
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!((rig.f.plane(), rig.f.point()), (None, None));
    assert_eq!(rig.f.active(), HoleField::Points);
    assert!(rig.f.sketch_points().is_empty());
    assert!(rig.s.hole_grip.is_none());
}

/// Messung A1: Eine vorgewählte Kante wird übergangen, das Fenster öffnet leer.
#[test]
fn a_selected_edge_is_ignored() {
    let mut s = quader();
    let c = context();
    for e in click_events(screen(&s, DVec3::new(30.0, 0.0, 40.0))) {
        view_frame(&c, &mut s, e);
    }
    assert!(matches!(s.primary_pick(), Some(Pick::Edge(_))));
    let mut rig = Rig::new(s);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!((rig.f.plane(), rig.f.point()), (None, None));
    assert!(rig.f.sketch_points().is_empty());
    // Der erste Klick auf eine Fläche bohrt dort „An Punkt“.
    rig.click(DVec3::new(8.0, -5.0, 40.0));
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::AtPoint);
    near(rig.origin(), DVec3::new(8.0, -5.0, 40.0));
}

#[test]
fn a_selected_face_starts_at_the_click() {
    let mut s = quader();
    let at = DVec3::new(8.0, -5.0, 40.0);
    let c = context();
    for e in click_events(screen(&s, at)) {
        view_frame(&c, &mut s, e);
    }
    assert!(matches!(s.primary_pick(), Some(Pick::Face(_))));
    let rig = Rig::new(s);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::AtPoint);
    assert!(matches!(rig.f.point(), Some(HolePoint::Free(_))));
    near(rig.origin(), at);
}

/// Ohne Klickort (etwa aus der Fensterauswahl) steht nur die Fläche.
#[test]
fn a_face_without_a_click_leaves_the_point_open() {
    let mut s = quader();
    let p = screen(&s, DVec3::new(8.0, -5.0, 40.0));
    let click = s.view_click_at(glam::Vec2::new(p.x, p.y), VIEW);
    let Some(PlaneClick::View(face @ Pick::Face(_))) = click else {
        panic!("{click:?}")
    };
    s.set_selection(Some(face));
    let rig = Rig::new(s);
    assert!(rig.f.plane().is_some());
    assert_eq!(rig.f.point(), None);
}

#[test]
fn selected_sketch_points_start_from_sketch() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let at = [DVec2::new(5.0, 5.0), DVec2::new(-10.0, 0.0)];
    let (sk, ids) = sketch(&mut s, plane, &at);
    let picks: Vec<Pick> = ids
        .iter()
        .map(|p| Pick::SketchPoint {
            sketch: sk,
            point: *p,
        })
        .collect();
    s.apply_selection(&picks, SelectMode::Replace);
    let rig = Rig::new(s);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0]), (sk, ids[1])]);
    assert_eq!(rig.error(), None);
}

// ---- Aus Skizze -----------------------------------------------------------------------------

#[test]
fn a_second_click_removes_a_sketch_point() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let (sk, ids) = sketch(
        &mut s,
        plane,
        &[DVec2::new(5.0, 5.0), DVec2::new(-10.0, 0.0)],
    );
    let world = ids.iter().map(|p| {
        let sketch = s.document.sketch_of(sk).unwrap();
        let q = sketch.point_xyz(*p).unwrap();
        sketch.frame().point(q.x, q.y, q.z)
    });
    let world: Vec<DVec3> = world.collect();
    let mut rig = Rig::new(s);
    rig.f.set_placement_kind(HolePlacementKind::FromSketch);
    rig.window();
    rig.click(world[0]);
    rig.click(world[1]);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0]), (sk, ids[1])]);
    rig.click(world[0]);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[1])]);
}

#[test]
fn sketch_points_need_parallel_planes() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let (a, pa) = sketch(&mut s, plane, &[DVec2::new(5.0, 5.0)]);
    let plane = above(&mut s, 60.0);
    let (b, pb) = sketch(&mut s, plane, &[DVec2::new(1.0, 2.0)]);
    let xz = SketchPlane::Standard(StandardPlane::XZ);
    let (c, pc) = sketch(&mut s, xz, &[DVec2::new(3.0, 3.0)]);
    let pick = |sketch, point| Pick::SketchPoint { sketch, point };
    // Als Vorauswahl …
    let all = [pick(a, pa[0]), pick(b, pb[0]), pick(c, pc[0])];
    s.apply_selection(&all, SelectMode::Replace);
    let mut rig = Rig::new(s);
    let want = Some(tr!("hole-error-planes-parallel"));
    assert_eq!(rig.f.sketch_points(), [(a, pa[0]), (b, pb[0])]);
    assert_eq!(rig.error(), want);
    // … und als Klick; die bisherige Wahl bleibt.
    rig.f.take_click(&rig.s, PlaneClick::View(pick(b, pb[0])));
    assert_eq!(rig.error(), None);
    rig.f.take_click(&rig.s, PlaneClick::View(pick(c, pc[0])));
    assert_eq!(rig.f.sketch_points(), [(a, pa[0])]);
    assert_eq!(rig.error(), want);
}

// ---- An Punkt -------------------------------------------------------------------------------

#[test]
fn clicks_snap_to_middles_and_corners_else_stay_free() {
    let mut rig = Rig::new(quader());
    let at = DVec3::new(7.0, 3.0, 40.0);
    rig.click(at);
    assert!(matches!(rig.f.point(), Some(HolePoint::Free(_))));
    near(rig.origin(), at);
    // Etwas neben der Stelle, noch auf der Fläche.
    rig.click(DVec3::new(0.0, -29.5, 40.0));
    assert!(matches!(rig.f.point(), Some(HolePoint::EdgeMid(_))));
    near(rig.origin(), DVec3::new(0.0, -30.0, 40.0));
    rig.click(DVec3::new(29.6, -29.6, 40.0));
    assert!(
        matches!(rig.f.point(), Some(HolePoint::At(PointRef::EdgeEnd { .. }))),
        "{:?}",
        rig.f.point()
    );
    near(rig.origin(), DVec3::new(30.0, -30.0, 40.0));
}

#[test]
fn round_edges_give_their_centre() {
    let centre = DVec3::new(10.0, 10.0, 40.0);
    let is_centre = |rig: &Rig| {
        assert!(
            matches!(rig.f.point(), Some(HolePoint::Center(CenterRef::Edge(_)))),
            "{:?}",
            rig.f.point()
        );
        near(rig.origin(), centre);
    };
    // Klick auf den Rand.
    let mut rig = Rig::new(drilled().0);
    rig.click(centre + DVec3::new(0.0, -10.0, 0.0));
    is_centre(&rig);
    // Klick über dem Loch: Die gewählte Fläche kennt die Mitte.
    let mut rig = Rig::new(drilled().0);
    rig.click(DVec3::new(-15.0, -12.0, 40.0));
    rig.click(centre);
    is_centre(&rig);
}

#[test]
fn a_construction_plane_takes_the_place_of_the_click() {
    let mut s = quader();
    let SketchPlane::OnPlane(plane) = above(&mut s, 40.0) else {
        panic!()
    };
    let mut rig = Rig::new(s);
    // Aus dem Browser: nur die Ebene.
    rig.f
        .take_click(&rig.s, PlaneClick::View(Pick::Plane(plane)));
    assert_eq!(rig.f.plane(), Some(&PlaneBase::Plane(plane)));
    assert_eq!(rig.f.point(), None);
}

/// Eine Mantelfläche taugt nicht als Platzierung; die Wahl bleibt, der Grund steht im Fenster.
#[test]
fn an_unsuitable_click_keeps_the_choice_and_says_why() {
    let mut rig = Rig::new(drilled().0);
    rig.click(DVec3::new(-15.0, -12.0, 40.0));
    let before = rig.feature().placement;
    let wall = (0..rig.s.bodies.len()).find_map(|body| {
        let solid = &rig.s.bodies[body].solid;
        let mut faces = solid.faces.iter();
        let (face, _) = faces.find(|(f, _)| planora_sketch::plane_of_face(solid, *f).is_none())?;
        Some(Pick::Face(planora_render::FaceRef { body, face }))
    });
    rig.f
        .take_click(&rig.s, PlaneClick::View(wall.expect("Mantel")));
    assert_eq!(rig.error(), Some(tr!("plane-face-not-flat")));
    assert_eq!(rig.feature().placement, before);
}

// ---- Bezugskanten ---------------------------------------------------------------------------

#[test]
fn edges_become_references_with_the_present_distance() {
    let mut rig = Rig::new(quader());
    let at = DVec3::new(10.0, -5.0, 40.0);
    rig.click(at);
    rig.f.set_active(HoleField::Edges);
    rig.window();
    // Vordere Kante (y = −30), rechte (x = 30), dann hintere (y = 30).
    rig.click(DVec3::new(5.0, -30.0, 40.0));
    let d = |rig: &Rig| -> Vec<f64> { rig.edges().iter().map(|e| e.distance).collect() };
    assert!((d(&rig)[0] - 25.0).abs() < 0.01, "{:?}", rig.edges());
    near(rig.origin(), at);
    rig.click(DVec3::new(30.0, 5.0, 40.0));
    assert!((d(&rig)[1] - 20.0).abs() < 0.01, "{:?}", rig.edges());
    near(rig.origin(), at);
    // Je Bezug eine Maßlinie von der Bohrung zur Kante (A3).
    let lines = rig.s.hole_pick.as_ref().unwrap().edge_lines.clone();
    assert_eq!(lines.len(), 2);
    for (l, d) in lines.iter().zip([25.0, 20.0]) {
        near(l.from, at);
        assert!((l.from.distance(l.to) - d).abs() < 0.01 && (l.distance - d).abs() < 0.01);
    }
    near(lines[0].to, DVec3::new(10.0, -30.0, 40.0));
    let second = rig.edges()[1].edge.clone();
    // Ein geänderter Abstand rückt die Bohrung; die nächste Kante misst von dort.
    assert!(rig.f.set_text(FieldKey::Abstand1, "15"));
    rig.window();
    rig.f.remove_edge(1);
    rig.click(DVec3::new(-30.0, 5.0, 40.0));
    assert_eq!(rig.edges().len(), 2);
    near(rig.origin(), DVec3::new(10.0, -15.0, 40.0));
    rig.click(DVec3::new(30.0, 5.0, 40.0));
    let list = rig.edges();
    assert_eq!(list.len(), 2, "die dritte ersetzt die zweite");
    assert_eq!((list[0].distance, &list[1].edge), (15.0, &second));
    // Dieselbe Kante noch einmal nimmt sie weg.
    rig.click(DVec3::new(30.0, 5.0, 40.0));
    assert_eq!(rig.edges().len(), 1);
}

#[test]
fn a_new_point_measures_the_distances_again_a_new_plane_drops_them() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(10.0, -5.0, 40.0));
    rig.f.set_active(HoleField::Edges);
    rig.window();
    rig.click(DVec3::new(5.0, -30.0, 40.0));
    rig.f.set_active(HoleField::Points);
    rig.window();
    let before = rig.edges();
    let at = DVec3::new(-12.0, 6.0, 40.0);
    rig.click(at);
    assert_eq!(rig.edges()[0].edge, before[0].edge);
    assert!((rig.edges()[0].distance - 36.0).abs() < 0.01);
    near(rig.origin(), at);
    rig.f
        .take_click(&rig.s, PlaneClick::Standard(StandardPlane::XZ));
    assert_eq!(rig.f.point(), None);
    rig.f.set_placement_kind(HolePlacementKind::AtPoint);
    assert!(rig.f.text(FieldKey::Abstand1).is_none());
}

// ---- „Bis“ ----------------------------------------------------------------------------------

#[test]
fn the_target_takes_curved_faces_planes_and_corners() {
    let mut rig = Rig::new(drilled().0);
    rig.click(DVec3::new(-15.0, -12.0, 40.0));
    rig.f.set_extent(HoleExtentKind::To);
    rig.f.set_active(HoleField::Target);
    rig.window();
    assert!(rig.s.hole_pick.as_ref().is_some_and(|p| !p.active));
    let solid = &rig.s.bodies[0].solid;
    let (wall, _) = solid
        .faces
        .iter()
        .find(|(f, _)| planora_sketch::plane_of_face(solid, *f).is_none())
        .unwrap();
    let wall = Pick::Face(planora_render::FaceRef {
        body: 0,
        face: wall,
    });
    rig.f.take_click(&rig.s, PlaneClick::View(wall));
    assert!(matches!(
        rig.f.target(),
        Some(HoleTarget::Base(PlaneBase::Face(_)))
    ));
    assert_eq!(rig.f.active(), HoleField::Points);
    rig.f.set_active(HoleField::Target);
    rig.f
        .take_click(&rig.s, PlaneClick::Standard(StandardPlane::XY));
    assert_eq!(
        rig.f.target(),
        Some(&HoleTarget::Base(PlaneBase::Standard(StandardPlane::XY)))
    );
    rig.f.set_active(HoleField::Target);
    rig.window();
    rig.click(DVec3::new(30.0, -30.0, 40.0));
    assert!(
        matches!(
            rig.f.target(),
            Some(HoleTarget::Point(PointRef::EdgeEnd { .. }))
        ),
        "{:?} {:?}",
        rig.f.target(),
        rig.error()
    );
}

/// Wie Fusion: Steht die Grenze schon auf „Bis“, setzt der erste Klick die Bohrung, der nächste das Ziel.
#[test]
fn to_chosen_first_places_the_hole_before_the_target() {
    let mut rig = Rig::new(quader());
    rig.f.set_extent(HoleExtentKind::To);
    assert_eq!(rig.f.active(), HoleField::Points);
    rig.click(DVec3::new(-15.0, -12.0, 40.0));
    assert!(rig.f.plane().is_some() && rig.f.point().is_some());
    assert_eq!(rig.f.target(), None);
    assert_eq!(rig.f.active(), HoleField::Target);
    rig.f
        .take_click(&rig.s, PlaneClick::Standard(StandardPlane::XY));
    assert!(rig.f.target().is_some());
    assert_eq!(rig.f.active(), HoleField::Points);
}

/// Mit gesetzter Bohrung wartet „Bis“ sofort auf das Ziel.
#[test]
fn to_chosen_after_the_face_waits_for_the_target() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(-15.0, -12.0, 40.0));
    rig.f.set_extent(HoleExtentKind::To);
    assert_eq!(rig.f.active(), HoleField::Target);
}

/// „Aus Skizze“ nimmt mehrere Punkte: Auch bei „Bis“ gilt der nächste Klick wieder einem Punkt.
#[test]
fn to_with_sketch_points_keeps_taking_points() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let at = [DVec2::new(5.0, 5.0), DVec2::new(-10.0, 0.0)];
    let (sk, ids) = sketch(&mut s, plane, &at);
    let mut rig = Rig::new(s);
    rig.f.set_extent(HoleExtentKind::To);
    for (n, point) in ids.into_iter().enumerate() {
        rig.f.take_click(
            &rig.s,
            PlaneClick::View(Pick::SketchPoint { sketch: sk, point }),
        );
        assert_eq!(rig.f.sketch_points().len(), n + 1);
        assert_eq!(rig.f.active(), HoleField::Points);
    }
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.target(), None);
}

#[test]
fn later_geometry_is_refused_when_editing() {
    let (mut s, id) = drilled();
    let SketchPlane::OnPlane(late) = above(&mut s, 5.0) else {
        panic!()
    };
    let mut f = HoleForm::edit(&s, id).unwrap();
    f.set_extent(HoleExtentKind::To);
    f.set_active(HoleField::Target);
    f.take_click(&s, PlaneClick::View(Pick::Plane(late)));
    assert_eq!(f.target(), None);
    assert_eq!(f.error(&s), Some(tr!("hole-later-geometry")));
}

// ---- Griffe ---------------------------------------------------------------------------------

#[test]
fn grips_change_depth_and_diameter_and_replace_the_formula() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(0.0, 0.0, 40.0) + DVec3::new(6.0, 4.0, 0.0));
    assert!(rig.f.set_text(FieldKey::Tiefe, "10+5"));
    assert!(rig.f.set_text(FieldKey::Durchmesser, "4+4"));
    rig.window();
    assert_eq!(rig.f.spec(&rig.s).unwrap().formulas.len(), 2);
    rig.drag(DEPTH, 22.4, Pointer::default());
    let HoleExtent::Distance(depth) = rig.feature().extent else {
        panic!()
    };
    // Schritt an diesem Zoom: 2 mm in der Tiefe, 5 mm im Durchmesser.
    assert_eq!(depth, 22.0);
    rig.drag(DIAMETER, 14.0, Pointer::default());
    assert_eq!(rig.feature().diameter, 15.0);
    assert!(rig.f.spec(&rig.s).unwrap().formulas.is_empty());
}

#[test]
fn esc_takes_back_only_the_drag() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    assert!(rig.f.set_text(FieldKey::Tiefe, "10+5"));
    rig.window();
    let before = rig.f.spec(&rig.s).unwrap();
    // Zuerst nur ziehen: Die Tiefe hat sich wirklich geändert.
    let from = hole_grip::grip_point(&rig.s, SCREEN, DEPTH).unwrap();
    let to = hole_grip::screen_for(&rig.s, SCREEN, DEPTH, from, 24.0).unwrap();
    let held = |p, pressed| Pointer {
        down: true,
        pressed,
        pos: Some(p),
        ..Pointer::default()
    };
    for (p, pressed) in [(from, true), (to, false)] {
        hole_grip::grip_input(&mut rig.s, SCREEN, Some(p), held(p, pressed));
        rig.window();
    }
    let HoleExtent::Distance(depth) = rig.feature().extent else {
        panic!()
    };
    assert_eq!(depth, 24.0);
    let esc = Pointer {
        esc: true,
        ..held(to, false)
    };
    hole_grip::grip_input(&mut rig.s, SCREEN, Some(to), esc);
    rig.window();
    assert_eq!(rig.f.spec(&rig.s).unwrap(), before);
    assert_eq!(rig.f.text(FieldKey::Tiefe), Some("10+5"));
}

#[test]
fn grips_only_for_what_the_window_can_change() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    let shown = |rig: &mut Rig| {
        rig.window();
        let g = rig.s.hole_grip;
        [DEPTH, DIAMETER].map(|i| g.is_some_and(|g| g.grip(i).is_some()))
    };
    assert_eq!(shown(&mut rig), [true, true]);
    rig.f.set_tap(&rig.s, HoleTapKind::Tapped);
    assert_eq!(shown(&mut rig), [true, false]);
    rig.f.set_tap(&rig.s, HoleTapKind::Tapered);
    assert_eq!(shown(&mut rig), [true, false]);
    // Beim Durchgang kommt der Durchmesser aus der Norm.
    rig.f.set_tap(&rig.s, HoleTapKind::Clearance);
    assert_eq!(shown(&mut rig), [true, false]);
    rig.f.set_extent(HoleExtentKind::All);
    assert_eq!(shown(&mut rig), [false, false]);
    rig.f.set_tap(&rig.s, HoleTapKind::Simple);
    assert_eq!(shown(&mut rig), [false, true]);
}

// ---- Vorschau -------------------------------------------------------------------------------

#[test]
fn the_preview_shows_the_cut_and_finish_removes_it() {
    let mut rig = Rig::new(quader());
    assert_eq!(rig.s.extrude_preview.as_ref().unwrap().mesh_count(), 0);
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    rig.settle_preview();
    let body = rig.s.document.visible_bodies()[0].body;
    let pv = rig.s.extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert_eq!((pv.mesh_count(), pv.result_count()), (1, 1));
    assert!(pv.hides(body));
    assert!(pv.threads().is_some_and(|t| t.lines.is_empty()));
    let n = rig.s.document.features().len();
    HoleForm::finish(&mut rig.s);
    let s = &rig.s;
    assert!(s.extrude_preview.is_none() && s.hole_grip.is_none() && s.hole_pick.is_none());
    assert!(s.plane_pick.is_none() && !s.extrude_view_pick);
    assert_eq!(s.document.features().len(), n);
}

#[test]
fn the_preview_shows_thread_lines_and_names_the_field_of_an_error() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    rig.f.set_tap(&rig.s, HoleTapKind::Tapped);
    rig.window();
    rig.settle_preview();
    let pv = rig.s.extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert!(pv.threads().is_some_and(|t| !t.lines.is_empty()));
    rig.f.set_full_length(false);
    assert!(rig.f.set_text(FieldKey::GewindeLaenge, "300"));
    rig.window();
    rig.settle_preview();
    let want = format!("Gewindelänge: {}", tr!("hole-error-thread-length"));
    assert_eq!(rig.error(), Some(want));
    // Übernehmen geht damit nicht.
    let n = rig.s.document.features().len();
    assert!(!rig.f.clone().run(&mut rig.s));
    assert_eq!(rig.s.document.features().len(), n);
}

#[test]
fn editing_replaces_the_old_hole_in_the_preview() {
    let (s, id) = drilled();
    let f = HoleForm::edit(&s, id).unwrap();
    let mut rig = Rig::with(s, f);
    assert!(rig.f.set_text(FieldKey::Durchmesser, "12"));
    rig.window();
    rig.settle_preview();
    let pv = rig.s.extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert_eq!(pv.result_count(), 1);
    let old = BodyRef {
        feature: id,
        index: 0,
    };
    assert!(pv.hides(old), "{:?}", pv.hidden());
}

// ---- Korrekturrunde 1 -------------------------------------------------------------------------

/// Skizzenpunkte gewinnen vor Flächen; Kurven und Kanten zählen nicht.
#[test]
fn a_mixed_selection_takes_only_the_sketch_points() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let (sk, ids) = sketch(&mut s, plane, &[DVec2::new(5.0, 5.0)]);
    let solid = &s.bodies[0].solid;
    let face = Pick::Face(planora_render::FaceRef {
        body: 0,
        face: solid.faces.iter().next().unwrap().0,
    });
    let edge = Pick::Edge(planora_render::EdgeRef {
        body: 0,
        edge: solid.edges.iter().next().unwrap().0,
    });
    let point = Pick::SketchPoint {
        sketch: sk,
        point: ids[0],
    };
    s.apply_selection(&[face, point, edge], SelectMode::Replace);
    let rig = Rig::new(s);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0])]);
    assert_eq!(rig.f.plane(), None);
    assert_eq!(rig.error(), None);
}

/// Ein gelöschter Skizzenpunkt lässt sich nicht wählen. Steckt er in einer Bohrung, bleiben deren
/// übrige Punkte gültig, und er lässt sich abwählen; ohne übrige nennt das Fenster den Fehler.
#[test]
fn a_deleted_sketch_point_is_named_and_can_be_removed() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let at = [DVec2::new(5.0, 5.0), DVec2::new(-10.0, 0.0)];
    let (sk, ids) = sketch(&mut s, plane, &at);
    let mut f = HoleForm::new_create(&s);
    f.set_placement(HolePlacement::FromSketch(vec![(sk, ids[0]), (sk, ids[1])]));
    let spec = f.spec(&s).unwrap();
    let id = s.create_hole(spec).unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .remove_point(ids[1])
        .unwrap();
    s.close_sketch();
    look(&mut s);
    let gone = Pick::SketchPoint {
        sketch: sk,
        point: ids[1],
    };
    let mut fresh = HoleForm::new_create(&s);
    fresh.set_placement_kind(HolePlacementKind::FromSketch);
    fresh.take_click(&s, PlaneClick::View(gone));
    assert!(fresh.sketch_points().is_empty());
    assert_eq!(fresh.error(&s), Some(tr!("hole-error-no-point")));
    let f = HoleForm::edit(&s, id).unwrap();
    let mut rig = Rig::with(s, f);
    rig.settle_preview();
    assert_eq!(rig.error(), None);
    // Messung A2: Beim Bearbeiten zählt das Fenster nur noch den vorhandenen Punkt.
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0])]);
    rig.f
        .set_placement(HolePlacement::FromSketch(vec![(sk, ids[1])]));
    rig.window();
    rig.settle_preview();
    let error = rig.error().expect("der Verlust steht im Fenster");
    assert!(
        error.contains(&tr!("feature-plane-point-missing")),
        "{error}"
    );
    assert!(!rig.f.clone().run(&mut rig.s));
}

/// Befund 4: Lässt sich die Seite einer Bezugskante am neuen Punkt nicht bestimmen, bleibt die
/// Wahl, wie sie war, und der Grund steht im Fenster.
#[test]
fn a_new_point_reports_an_edge_it_cannot_measure() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(10.0, -5.0, 40.0));
    let mut feature = rig.feature();
    let solid = &rig.s.bodies[0].solid;
    let (e, _) = solid.edges.iter().next().unwrap();
    let mut lost = EdgeRef::from_edge(solid, e, &planora_math::Tolerance::default()).unwrap();
    lost.a.role = "Weg".into();
    lost.b.role = "Fort".into();
    lost.a.origin = 999;
    lost.b.origin = 999;
    let HolePlacement::AtPoint { edges, .. } = &mut feature.placement else {
        panic!()
    };
    edges.push(HoleEdge {
        edge: lost,
        distance: 5.0,
        opposite: true,
    });
    rig.f.set_placement(feature.placement);
    rig.window();
    let before = rig.f.point().cloned();
    rig.click(DVec3::new(-12.0, 6.0, 40.0));
    assert_eq!(rig.f.point().cloned(), before);
    let own = rig.error().expect("Meldung");
    // Die Meldung kommt vom Klick, nicht erst aus der Vorschau.
    rig.s.extrude_preview = None;
    assert_eq!(rig.error(), Some(own));
}

// ---- Abschlussprüfung: kein Schnitt im Thread der Oberfläche ------------------------------------

/// Zustand mit zwei Quadern übereinander: oben 0 bis 40, unten −20 bis 0.
fn stacked() -> (AppState, BodyRef, BodyRef) {
    let mut s = quader();
    let kind = FeatureKind::Box {
        size: DVec3::new(60.0, 60.0, 20.0),
        origin: DVec3::new(-30.0, -30.0, -20.0),
    };
    let under = s.document.add_feature("Unten", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    look(&mut s);
    let top = s.document.features()[0].id;
    let first = |feature| BodyRef { feature, index: 0 };
    (s, first(top), first(under))
}

fn set_depth(rig: &mut Rig, text: &str) {
    assert!(rig.f.set_text(FieldKey::Tiefe, text));
    rig.window();
}

fn settled(rig: &mut Rig) -> Vec<(BodyRef, bool)> {
    rig.settle_preview();
    rig.window();
    rig.f.body_list(&rig.s)
}

#[test]
fn typing_picking_and_dragging_never_cut_in_the_ui_thread() {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let at = [DVec2::new(5.0, 5.0), DVec2::new(-10.0, 0.0)];
    let (sk, ids) = sketch(&mut s, plane, &at);
    let mut rig = Rig::new(s);
    let start = combine_runs();
    // Punkt an der Fläche, Tippen, beide Griffe.
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    assert_eq!(combine_runs(), start, "Klick auf die Fläche");
    for text in ["1", "15", "15+", "15+2"] {
        set_depth(&mut rig, text);
    }
    assert_eq!(combine_runs(), start, "Tippen");
    rig.drag(DEPTH, 22.0, Pointer::default());
    rig.drag(DIAMETER, 14.0, Pointer::default());
    assert_eq!(combine_runs(), start, "Ziehen");
    // Weitere Skizzenpunkte.
    rig.f.set_placement_kind(HolePlacementKind::FromSketch);
    for point in ids {
        rig.f.take_click(
            &rig.s,
            PlaneClick::View(Pick::SketchPoint { sketch: sk, point }),
        );
        rig.window();
    }
    assert_eq!(rig.f.sketch_points().len(), 2);
    assert_eq!(combine_runs(), start, "Skizzenpunkte");
    // Auch das fertige Ergebnis abzuholen schneidet nichts; übernommen wird mit einem Schnitt.
    let list = settled(&mut rig);
    assert_eq!((list.len(), rig.error()), (1, None));
    assert_eq!(combine_runs(), start, "Ergebnis abholen");
    assert!(rig.f.run(&mut rig.s), "{:?}", rig.error());
    assert_eq!(combine_runs(), start + 1, "Übernehmen");
}

#[test]
fn the_body_list_follows_the_background_job() {
    let (s, top, under) = stacked();
    let mut rig = Rig::new(s);
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    set_depth(&mut rig, "20");
    assert_eq!(settled(&mut rig), [(top, true)]);
    // Bis das Ergebnis da ist, bleibt die alte Liste stehen, ohne Fehler.
    set_depth(&mut rig, "50");
    assert_eq!(rig.f.body_list(&rig.s), [(top, true)]);
    assert_eq!(rig.error(), None);
    let both = [(top, true), (under, true)];
    assert_eq!(settled(&mut rig), both);
    assert_eq!(rig.feature().participants, Participants::Auto);
    // Schnell hin und zurück: Es gilt der letzte Stand.
    set_depth(&mut rig, "20");
    set_depth(&mut rig, "50");
    assert_eq!(settled(&mut rig), both);
    set_depth(&mut rig, "20");
    assert_eq!(settled(&mut rig), [(top, true)]);
    set_depth(&mut rig, "50");
    set_depth(&mut rig, "20");
    assert_eq!(settled(&mut rig), [(top, true)]);
}

/// Haken des Nutzers gelten auch für Körper, die erst das Ergebnis im Hintergrund bringt; Enter
/// vor dem Ergebnis übernimmt genau die Felder.
#[test]
fn checked_bodies_and_enter_do_not_wait_for_the_job() {
    let (s, top, under) = stacked();
    let mut rig = Rig::new(s);
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    set_depth(&mut rig, "50");
    settled(&mut rig);
    rig.f.set_body_checked(under, false);
    set_depth(&mut rig, "20");
    assert_eq!(settled(&mut rig), [(top, true)]);
    assert_eq!(rig.feature().participants, Participants::Auto);
    set_depth(&mut rig, "50");
    assert_eq!(settled(&mut rig), [(top, true), (under, false)]);
    set_depth(&mut rig, "20");
    settled(&mut rig);
    set_depth(&mut rig, "50");
    assert!(rig.f.run(&mut rig.s), "{:?}", rig.error());
    let kind = rig.s.document.features().last().unwrap().kind.clone();
    let FeatureKind::Hole(h) = kind else { panic!() };
    assert_eq!(h.extent, HoleExtent::Distance(50.0));
    assert_eq!(h.participants, Participants::Fixed(vec![top]));
}

/// Ein ausgeblendeter Körper bleibt heil, auch wenn Enter schneller ist als der Hintergrund; das
/// Auge zählt nach dem Umschalten neu.
#[test]
fn a_hidden_body_stays_whole_without_waiting() {
    for wait in [false, true] {
        let (mut s, top, under) = stacked();
        let j = s.bodies.iter().position(|b| b.source == under).unwrap();
        s.set_body_hidden(j, true);
        let mut rig = Rig::new(s);
        rig.click(DVec3::new(6.0, 4.0, 40.0));
        set_depth(&mut rig, "50");
        if wait {
            assert_eq!(settled(&mut rig), [(top, true), (under, false)]);
            let pv = rig.s.extrude_preview.as_ref().unwrap();
            // Schon die erste Vorschau schneidet nur den gezeigten Körper.
            assert_eq!((pv.result_count(), pv.busy()), (1, false));
        }
        assert!(rig.f.run(&mut rig.s), "{:?}", rig.error());
        let id = rig.s.document.features().last().unwrap().id;
        assert_eq!(rig.s.document.consumed_by(id), [top], "gewartet: {wait}");
    }
}

/// Beim Bearbeiten: gespeicherte Körper bleiben gewählt, neu getroffene kommen ohne Haken dazu.
#[test]
fn editing_lists_newly_hit_bodies_from_the_job() {
    let (s, top, under) = stacked();
    let mut rig = Rig::new(s);
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    set_depth(&mut rig, "20");
    let mut feature = rig.feature();
    feature.participants = Participants::Fixed(vec![top]);
    let mut s = rig.s;
    HoleForm::finish(&mut s);
    let formulas = Formulas::new();
    let id = s.create_hole(HoleSpec { feature, formulas }).unwrap();
    let f = HoleForm::edit(&s, id).unwrap();
    let mut rig = Rig::with(s, f);
    let start = combine_runs();
    set_depth(&mut rig, "50");
    assert_eq!(settled(&mut rig), [(top, true), (under, false)]);
    rig.f.set_body_checked(under, true);
    rig.window();
    assert_eq!(settled(&mut rig), [(top, true), (under, true)]);
    assert_eq!(rig.error(), None);
    assert_eq!(combine_runs(), start);
    assert_eq!(
        rig.feature().participants,
        Participants::Fixed(vec![top, under])
    );
}

// ---- Abschlussprüfung: Seite der Bezugskante ------------------------------------------------------

/// Ein neuer Punkt misst den Abstand positiv neu, die Seite ist die des Klicks; auch nach einem
/// negativen Abstand (als Zahl oder Formel). Ein positiver Wert zählt danach zur selben Seite.
#[test]
fn a_new_point_measures_from_its_own_side() {
    for text in ["-5", "2-7", "5"] {
        let mut rig = Rig::new(quader());
        rig.click(DVec3::new(10.0, -5.0, 40.0));
        rig.f.set_active(HoleField::Edges);
        rig.window();
        rig.click(DVec3::new(30.0, 5.0, 40.0));
        rig.f.set_active(HoleField::Points);
        for x in [12.0, 38.0, 12.0] {
            assert!(rig.f.set_text(FieldKey::Abstand1, text));
            rig.window();
            // Außerhalb des Quaders gibt es nichts anzuklicken: derselbe Weg mit fertiger Stelle.
            let pos = DVec3::new(x, 6.0, 40.0);
            let hit = HoleHit {
                plane: None,
                point: None,
                pos,
            };
            rig.f.take_point(&rig.s, hit).unwrap();
            rig.window();
            near(rig.origin(), pos);
            let shown = if x < 30.0 { "18" } else { "8" };
            assert_eq!(rig.f.text(FieldKey::Abstand1), Some(shown));
            assert!(rig.f.spec(&rig.s).unwrap().formulas.is_empty());
            assert!(rig.f.set_text(FieldKey::Abstand1, "5"));
            rig.window();
            let want = if x < 30.0 { 25.0 } else { 35.0 };
            near(rig.origin(), DVec3::new(want, 6.0, 40.0));
        }
    }
}

// ---- Abschlussprüfung: Durchmessergriff in jeder Ansicht -------------------------------------------

/// Der Pfeil am Durchmesser ist in den Standardansichten zu sehen und zu ziehen; während des Zugs
/// bleibt seine Richtung, auch wenn die Kamera sich dreht.
#[test]
fn the_diameter_grip_never_points_at_the_camera() {
    let shape = |s: &AppState| {
        let shape = s.hole_grip.unwrap().grip(DIAMETER).unwrap().shape;
        let planora_app::plane_grip::GripShape::Distance { dir, .. } = shape else {
            panic!()
        };
        dir
    };
    for (yaw, pitch) in [
        (0.0, 0.0),
        (90.0, 0.0),
        (180.0, 0.0),
        (270.0, 0.0),
        (270.0, 89.99),
    ] {
        let mut rig = Rig::new(quader());
        rig.click(DVec3::new(0.0, 0.0, 40.0));
        let turn = |s: &mut AppState, yaw: f32, pitch: f32| {
            let target = glam::Vec3::new(0.0, 0.0, 40.0);
            let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
            *s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 200.0, yaw, pitch);
            s.camera_mut().set_viewport(VIEW.x, VIEW.y);
            view_frame(&context(), s, vec![]);
        };
        turn(&mut rig.s, yaw, pitch);
        rig.window();
        assert!(
            hole_grip::grip_point(&rig.s, SCREEN, DIAMETER).is_some(),
            "{yaw}/{pitch}: kein Griff"
        );
        let dir = shape(&rig.s);
        assert!(dir.dot(DVec3::Z).abs() < 1e-9, "quer zur Bohrung: {dir}");
        rig.drag(DIAMETER, 14.0, Pointer::default());
        let d = rig.feature().diameter;
        assert_eq!(d, 15.0, "{yaw}/{pitch}: Schritt 5 mm");
        // Im Zug hält die Richtung.
        rig.window();
        let from = hole_grip::grip_point(&rig.s, SCREEN, DIAMETER).unwrap();
        let held = Pointer {
            down: true,
            pressed: true,
            pos: Some(from),
            ..Pointer::default()
        };
        hole_grip::grip_input(&mut rig.s, SCREEN, Some(from), held);
        assert!(rig.s.hole_grip.unwrap().dragging());
        let dir = shape(&rig.s);
        // Ohne Bild der Ansicht: Dort wäre die Maustaste nicht gedrückt und der Zug zu Ende.
        let target = glam::Vec3::new(0.0, 0.0, 40.0);
        let (y, p) = ((yaw + 50.0).to_radians(), 0.4);
        *rig.s.camera_mut() = OrbitCamera::from_yaw_pitch(target, 200.0, y, p);
        rig.s.camera_mut().set_viewport(VIEW.x, VIEW.y);
        rig.window();
        assert_eq!(shape(&rig.s), dir);
        hole_grip::grip_input(&mut rig.s, SCREEN, Some(from), Pointer::default());
        rig.window();
        assert!(!rig.s.hole_grip.unwrap().dragging());
        // Danach folgt sie wieder dem Blick.
        rig.window();
        assert_ne!(shape(&rig.s), dir);
    }
}

/// Ein verborgenes Maß außerhalb des Zahlenbereichs kommt nicht ins Dokument.
#[test]
fn hidden_sizes_out_of_range_never_reach_the_document() {
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(6.0, 4.0, 40.0));
    let huge = "5000000000";
    rig.f.set_shape(&rig.s, HoleShapeKind::Counterbore);
    for k in [
        FieldKey::Durchmesser,
        FieldKey::Tiefe,
        FieldKey::SenkDurchmesser,
        FieldKey::SenkTiefe,
    ] {
        assert!(rig.f.set_text(k, huge));
    }
    rig.window();
    rig.f.set_shape(&rig.s, HoleShapeKind::Simple);
    rig.f.set_extent(HoleExtentKind::All);
    rig.f.set_tap(&rig.s, HoleTapKind::Tapped);
    rig.f.set_full_length(false);
    assert!(rig.f.set_text(FieldKey::GewindeLaenge, huge));
    rig.window();
    rig.f.set_full_length(true);
    rig.window();
    assert!(rig.f.run(&mut rig.s), "{:?}", rig.error());
    let snapshot = rig.s.document.snapshot();
    let text = planora_project::encode_version(&snapshot).expect("speicherbar");
    planora_project::decode_version(&text, "test").expect("lesbar");
}

// ---- Angleich an Fusion, Aufgabe 2 ----------------------------------------------------------------

/// Nachkommastellen eines Felds.
fn places(text: &str) -> usize {
    text.split_once([',', '.']).map_or(0, |(_, d)| d.len())
}

/// Gemessene und gezogene Maße: Stellen je Anzeigeeinheit, auf 0,001 mm genau, und gespeichert
/// wird genau das Gezeigte.
#[test]
fn measured_distances_are_stored_as_shown() {
    for (unit, most) in [
        (DisplayUnit::Millimeter, 3),
        (DisplayUnit::Zentimeter, 4),
        (DisplayUnit::Meter, 6),
        (DisplayUnit::Zoll, 5),
    ] {
        with_unit(unit, || {
            let shown = |rig: &Rig, key| {
                let text = rig.f.text(key).unwrap();
                assert!(places(text) <= most, "{unit:?} {key:?}: {text}");
                unit.from_display(planora_i18n::parse_num(text).unwrap())
            };
            let check = |rig: &Rig, at: DVec3| {
                let edges = rig.edges();
                assert_eq!(edges.len(), 2);
                for (e, (key, exact)) in edges.iter().zip([
                    (FieldKey::Abstand1, 30.0 + at.y),
                    (FieldKey::Abstand2, 30.0 - at.x),
                ]) {
                    assert!((e.distance - shown(rig, key)).abs() < 1e-12, "{key:?}");
                    let off = (e.distance - exact).abs();
                    assert!(off <= 5.01e-4, "{unit:?} {key:?}: {off}");
                }
            };
            let mut rig = Rig::new(quader());
            let place = |rig: &mut Rig, pos| {
                let hit = HoleHit {
                    plane: None,
                    point: None,
                    pos,
                };
                rig.f.take_point(&rig.s, hit).unwrap();
                rig.window();
            };
            rig.click(DVec3::new(0.0, 0.0, 40.0));
            let at = DVec3::new(10.123456, -5.654321, 40.0);
            place(&mut rig, at);
            rig.f.set_active(HoleField::Edges);
            rig.window();
            rig.click(DVec3::new(5.0, -30.0, 40.0));
            rig.click(DVec3::new(30.0, 5.0, 40.0));
            check(&rig, at);
            let at = DVec3::new(-12.345678, 6.789123, 40.0);
            place(&mut rig, at);
            check(&rig, at);
            // So nah an der Kante, dass 0 dasteht: Dann ist es auch 0.
            place(&mut rig, DVec3::new(29.999_999_9, 0.0, 40.0));
            assert_eq!(rig.f.text(FieldKey::Abstand2), Some("0"));
            assert_eq!(rig.edges()[1].distance, 0.0);
            place(&mut rig, at);
            rig.drag(DEPTH, 21.7, Pointer::default());
            rig.drag(DIAMETER, 13.3, Pointer::default());
            let h = rig.feature();
            let HoleExtent::Distance(depth) = h.extent else {
                panic!()
            };
            assert!((depth - shown(&rig, FieldKey::Tiefe)).abs() < 1e-12);
            assert!((h.diameter - shown(&rig, FieldKey::Durchmesser)).abs() < 1e-12);
            let unit = planora_i18n::current_unit().mm_per_unit();
            assert!((h.diameter - 13.3).abs() < 2.6, "{} ({unit})", h.diameter);
        });
    }
}

/// Quader mit zwei Skizzenpunkten auf der Oberseite.
fn with_points() -> (AppState, FeatureId, Vec<PointId>) {
    let mut s = quader();
    let plane = above(&mut s, 40.0);
    let at = [DVec2::new(5.0, 5.0), DVec2::new(-10.0, 0.0)];
    let (sk, ids) = sketch(&mut s, plane, &at);
    (s, sk, ids)
}

const POINT_A: DVec3 = DVec3::new(5.0, 5.0, 40.0);
const POINT_B: DVec3 = DVec3::new(-10.0, 0.0, 40.0);

#[test]
fn a_sketch_point_without_a_face_switches_to_from_sketch() {
    let (s, sk, ids) = with_points();
    let mut rig = Rig::new(s);
    rig.f.set_placement_kind(HolePlacementKind::AtPoint);
    rig.window();
    rig.click(POINT_A);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0])]);
    assert_eq!(rig.error(), None);
    rig.click(POINT_B);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0]), (sk, ids[1])]);
    // Mit gewählten Punkten stellt ein Klick auf die Fläche nichts um.
    rig.click(DVec3::new(20.0, -20.0, 40.0));
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.sketch_points().len(), 2);
    // Von Hand zurück ohne Fläche: Der Klick wählt nur diesen Punkt, auch einen gemerkten.
    rig.f.set_placement_kind(HolePlacementKind::AtPoint);
    rig.window();
    rig.click(POINT_A);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0])]);
}

/// Ein gemerkter Punkt einer schrägen Skizze lehnt den Klick auf einen anderen nicht ab; ein
/// abgelehnter Klick lässt die gemerkten, wie sie sind.
#[test]
fn remembered_points_do_not_block_the_switch() {
    let (mut s, sk, ids) = with_points();
    let xz = SketchPlane::Standard(StandardPlane::XZ);
    let (other, po) = sketch(&mut s, xz, &[DVec2::new(3.0, 3.0)]);
    let mut rig = Rig::new(s);
    rig.f.toggle_sketch_point(&rig.s, other, po[0]).unwrap();
    rig.f.set_placement_kind(HolePlacementKind::AtPoint);
    rig.window();
    let click = |sketch, point| PlaneClick::View(Pick::SketchPoint { sketch, point });
    // Kein Skizzenpunkt: Das erste Feature ist der Quader.
    let block = rig.s.document.features()[0].id;
    rig.f.take_click(&rig.s, click(block, ids[0]));
    assert_eq!(rig.error(), Some(tr!("hole-error-no-point")));
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::AtPoint);
    assert_eq!(rig.f.sketch_points(), [(other, po[0])]);
    rig.f.take_click(&rig.s, click(sk, ids[1]));
    assert_eq!(rig.error(), None);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[1])]);
}

/// Von selbst stellt nur eine Körperfläche auf „An Punkt“ um; von Hand gestellt gehen Ebenen.
#[test]
fn a_plane_does_not_switch_to_at_a_point() {
    let mut s = quader();
    let SketchPlane::OnPlane(plane) = above(&mut s, 60.0) else {
        panic!()
    };
    look(&mut s);
    let mut rig = Rig::new(s);
    // Von oben liegt die Ebene vor der Oberseite des Quaders.
    let at = DVec3::new(20.0, -20.0, 60.0);
    rig.f.set_placement_kind(HolePlacementKind::FromSketch);
    rig.window();
    for click in [
        PlaneClick::View(Pick::Plane(plane)),
        PlaneClick::Standard(StandardPlane::XY),
    ] {
        rig.f.take_click(&rig.s, click);
        assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
        assert_eq!(rig.error(), Some(tr!("hole-error-no-point")));
        assert_eq!(rig.f.plane(), None);
    }
    rig.click(at);
    assert!(!matches!(rig.f.plane(), Some(PlaneBase::Plane(_))));
    rig.f.set_placement_kind(HolePlacementKind::AtPoint);
    rig.f
        .take_click(&rig.s, PlaneClick::View(Pick::Plane(plane)));
    assert_eq!(rig.f.plane(), Some(&PlaneBase::Plane(plane)));
}

#[test]
fn a_face_without_a_sketch_point_switches_to_at_a_point() {
    let (s, sk, ids) = with_points();
    let mut rig = Rig::new(s);
    rig.f.set_placement_kind(HolePlacementKind::FromSketch);
    rig.window();
    rig.click(POINT_A);
    assert_eq!(rig.f.sketch_points(), [(sk, ids[0])]);
    // Der letzte Punkt geht wieder: Jetzt zählt die Fläche.
    rig.click(POINT_A);
    assert!(rig.f.sketch_points().is_empty());
    let at = DVec3::new(20.0, -20.0, 40.0);
    rig.click(at);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::AtPoint);
    near(rig.origin(), at);
    // Ist die Fläche gewählt, bleibt der Skizzenpunkt ein Punktbezug.
    rig.click(POINT_B);
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::AtPoint);
    assert!(
        matches!(rig.f.point(), Some(HolePoint::At(PointRef::SketchPoint { sketch, point }))
            if (*sketch, *point) == (sk, ids[1])),
        "{:?}",
        rig.f.point()
    );
}

/// Ein Klick, der nicht passt, stellt nichts um.
#[test]
fn a_refused_click_does_not_switch() {
    // Eine Skizze, die nach der Bohrung kommt.
    let (mut s, id) = drilled();
    let plane = above(&mut s, 40.0);
    let (sk, ids) = sketch(&mut s, plane, &[DVec2::new(-10.0, 0.0)]);
    let mut f = HoleForm::edit(&s, id).unwrap();
    f.set_placement_kind(HolePlacementKind::FromSketch);
    let mut rig = Rig::with(s, f);
    let pick = Pick::SketchPoint {
        sketch: sk,
        point: ids[0],
    };
    rig.f.take_click(&rig.s, PlaneClick::View(pick));
    assert_eq!(rig.error(), Some(tr!("hole-later-geometry")));
    assert!(rig.f.sketch_points().is_empty());
    // Eine Mantelfläche ist keine Platzierung.
    let solid = &rig.s.bodies[0].solid;
    let mut faces = solid.faces.iter();
    let (face, _) = faces
        .find(|(f, _)| planora_sketch::plane_of_face(solid, *f).is_none())
        .unwrap();
    let wall = Pick::Face(planora_render::FaceRef { body: 0, face });
    rig.f.take_click(&rig.s, PlaneClick::View(wall));
    assert_eq!(rig.f.placement_kind(), HolePlacementKind::FromSketch);
    assert_eq!(rig.error(), Some(tr!("plane-face-not-flat")));
}

// ---- Handtest dev.10: Streifen in der roten Vorschau ---------------------------------------------

/// Werkzeug und Lochwand liegen aufeinander, mit verschieden feinen Dreiecken: Die Mischfarbe der
/// Wand ist trotzdem auf ganzer Breite gleich, in jeder Ansicht.
#[test]
fn the_red_preview_of_a_round_hole_has_no_streaks() {
    for tap in [HoleTapKind::Simple, HoleTapKind::Tapered] {
        let mut rig = Rig::new(quader());
        rig.click(DVec3::new(0.0, 0.0, 40.0));
        rig.f.set_extent(HoleExtentKind::All);
        rig.f.set_tap(&rig.s, tap);
        rig.window();
        rig.settle_preview();
        assert_eq!(rig.error(), None);
        let o = rig.origin();
        let pv = rig.s.extrude_preview.as_ref().unwrap();
        for step in 0..12 {
            let turn = f64::from(step) * 0.11;
            let side = DVec3::new(turn.cos(), turn.sin(), 0.0);
            let eye = o + side * 150.0 + DVec3::Z * 60.0;
            let across = side.cross(DVec3::Z);
            // Quer über die Wand, unter der halben Höhe.
            let points: Vec<DVec3> = (-30..=30)
                .map(|i| o + across * (f64::from(i) * 0.05) - DVec3::Z * 28.0)
                .collect();
            let gap = streaks(&pv.overlay(true, eye), eye, &points);
            assert!(gap < 0.01, "{tap:?}, Ansicht {step}: {gap}");
        }
    }
}

/// Ausschneiden mit der Skizze `draw` auf der Oberseite des Quaders, 25 mm tief.
fn cut_preview(draw: impl Fn(&mut planora_sketch::Sketch)) -> ExtrudePreview {
    let mut s = quader();
    let body = s.document.visible_bodies()[0].body;
    let solid = s.document.body(body).unwrap();
    let top = |f: &_| {
        planora_sketch::plane_of_face(solid, *f).is_some_and(|p| p.z.z > 0.999 && p.origin.z > 1.0)
    };
    let (face, _) = solid.faces.iter().find(|(f, _)| top(f)).unwrap();
    let face = FaceRef::from_face(solid, face, &Default::default()).unwrap();
    let sk = s.add_sketch(SketchPlane::OnFace(face)).unwrap();
    s.open_sketch(sk).unwrap();
    draw(s.session_sketch_mut().unwrap().1);
    s.close_sketch();
    let mut spec = ExtrudeForm::new_create(&s, sk, None).spec(&s).unwrap();
    spec.height = -25.0;
    spec.options.op = BodyOp::Cut;
    spec.options.participants = Participants::Fixed(vec![body]);
    let mut pv = ExtrudePreview::new();
    pv.request(&s, spec, None);
    pv.settle(&s);
    assert_eq!(pv.error(), None);
    pv
}

/// Am echt gerenderten Bild: Wo gleich viele Flächen von Körper und Werkzeug liegen, ist die Farbe
/// überall gleich, in jeder Ansicht, hell und dunkel. Dieselben Körper wie im Handtest.
#[test]
fn the_red_preview_has_one_color_per_stack_of_faces() {
    let Some(mut painter) = Painter::new() else {
        return;
    };
    let mut rig = Rig::new(quader());
    rig.click(DVec3::new(0.0, 0.0, 40.0));
    rig.f.set_tap(&rig.s, HoleTapKind::Tapered);
    assert!(rig.f.set_text(FieldKey::Tiefe, "30"));
    rig.window();
    rig.settle_preview();
    assert_eq!(rig.error(), None);
    let shapes = [
        ("NPT", rig.s.extrude_preview.take().unwrap()),
        (
            "Zylinder",
            cut_preview(|k| {
                let c = k.frame().to_local(DVec3::new(6.0, 4.0, 40.0));
                let c = k.add_point(c.x, c.y).unwrap();
                k.add_circle(c, 8.0).unwrap();
            }),
        ),
        (
            "Tasche",
            cut_preview(|k| {
                let corner = |x, y| k.frame().to_local(DVec3::new(x, y, 40.0)).truncate();
                let (a, b) = (corner(-14.0, -7.0), corner(12.0, 8.0));
                k.add_rectangle(a, b).unwrap();
            }),
        ),
    ];
    let mut bad = Vec::new();
    for (name, pv) in &shapes {
        for step in 0..12_i8 {
            let (yaw, pitch) = (0.2 + f32::from(step) * 0.53, -1.1 + f32::from(step) * 0.2);
            let target = glam::Vec3::new(0.0, 0.0, 25.0);
            let mut cam = OrbitCamera::from_yaw_pitch(target, 75.0, yaw, pitch);
            cam.set_viewport(SIZE as f32, SIZE as f32);
            for (dark, back) in [(true, 0.35), (false, 0.9)] {
                let o = pv.overlay(dark, cam.shading_eye().as_dvec3());
                let (gap, compared) = painter.patches(&o, &cam, back);
                assert!(compared > 5_000, "{name}, Ansicht {step}: {compared}");
                if gap > 2 {
                    bad.push(format!("{name}, Ansicht {step}, dunkel {dark}: {gap}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Kontrast zweier Farben (1…21, wie bei Text im Web).
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let linear = |v: f32| match v <= 0.04045 {
        true => v / 12.92,
        false => ((v + 0.055) / 1.055).powf(2.4),
    };
    let light =
        |c: [f32; 3]| 0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2]) + 0.05;
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// Handtest dev.10, Teil 6: Im hellen Design standen die Körperkanten der Vorschau hellblau auf
/// hellblau. Am gerenderten Bild: an jeder Körperkante liegt eine Farbe, die sich vom Körper abhebt.
/// Das dunkle Design und das Rot des Werkzeugs bleiben.
#[test]
fn the_body_edges_of_the_preview_stand_out_in_the_light_design() {
    use planora_app::extrude_preview::color_of;
    use planora_feature::BodyOp;
    let pv = cut_preview(|k| {
        let c = k.frame().to_local(DVec3::new(6.0, 4.0, 40.0));
        let c = k.add_point(c.x, c.y).unwrap();
        k.add_circle(c, 8.0).unwrap();
    });
    let eye = DVec3::new(90.0, -80.0, 90.0);
    let red = color_of(BodyOp::Cut, false);
    let light = pv.overlay(false, eye);
    let dark = pv.overlay(true, eye);
    assert!(light.lines.iter().any(|v| v.color == red), "rote Kanten");
    let plain = color_of(BodyOp::NewBody, true);
    let kept = |c: [f32; 4]| c == red || c == plain;
    assert!(
        dark.lines.iter().all(|v| kept(v.color)),
        "dunkel unverändert"
    );

    let Some(mut painter) = Painter::new() else {
        return;
    };
    let target = glam::Vec3::new(0.0, 0.0, 25.0);
    let mut cam = OrbitCamera::from_yaw_pitch(target, 110.0, 0.7, 0.5);
    cam.set_viewport(SIZE as f32, SIZE as f32);
    let with = painter.image(light.clone(), &cam, 0.93);
    let mut bare = light;
    bare.lines.clear();
    let without = painter.image(bare, &cam, 0.93);
    let rgb = |c: [u8; 4]| [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.0);
    // Bildpunkte der Körperkanten: wo die Linien etwas ändern, außerhalb des roten Werkzeugs.
    let mut best: Vec<f32> = Vec::new();
    for (a, b) in with.iter().zip(&without) {
        let (a, b) = (rgb(*a), rgb(*b));
        if b[0] < b[2] && a != b {
            best.push(contrast(a, b));
        }
    }
    best.sort_by(f32::total_cmp);
    assert!(best.len() > 200, "{}", best.len());
    // Die Ränder der Linien sind geglättet: Es zählt das kräftigste Viertel.
    let strong = best[best.len() * 3 / 4];
    assert!(strong > 3.0, "Kontrast der Kanten nur {strong}");
}
