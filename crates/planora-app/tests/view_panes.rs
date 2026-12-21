//! Kamera je Ansichtsfenster (TP 8 Etappe 2), Aufteilung 2×2, aktives Fenster und Eingabe je
//! Fenster (Task 20, Spec §5.8). Ohne Fenster: Rohereignisse je Bild gegen einen egui-Kontext.

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::Vec2;
use planora_app::extrude_dialog::ExtrudeForm;
use planora_app::extrude_grip::{grip_point, world_for};
use planora_app::nav_tool::NavTool;
use planora_app::plane_dialog::PlaneClick;
use planora_app::sketch_state::Tool;
use planora_app::state::{AppState, PickFilter, pick_body_of};
use planora_app::view_panes::pane_rects;
use planora_app::workspace::Workspace;
use planora_app::{fonts, viewport};
use planora_feature::{CameraMode, FeatureId, FeatureKind, SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_render::{CubeRegion, OrbitCamera, Pick, ViewFace, VisualStyle, current_region};

#[test]
fn camera_mut_changes_camera() {
    let mut s = AppState::new();
    s.camera_mut().distance = 42.0;
    assert_eq!(s.camera().distance, 42.0);
}

#[test]
fn new_state_has_one_pane_with_default_camera() {
    let s = AppState::new();
    assert_eq!(s.panes().panes().len(), 1);
    assert_eq!(s.panes().active_index(), 0);
    // Orthogonal wie ein neues Dokument in Fusion.
    assert_eq!(s.panes().active().mode, CameraMode::Orthographic);
    let mut cam = OrbitCamera::default();
    cam.projection = planora_render::Projection::Orthographic;
    assert_eq!(*s.camera(), cam);
}

// ---- Task 20: vier Fenster ---------------------------------------------------------------------

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1201.0, 901.0),
};

const NONE: Modifiers = Modifiers::NONE;

fn tr(id: &str) -> String {
    planora_i18n::t(id)
}

/// Bilder gegen einen egui-Kontext; das freie Rechteck ist die ganze Fläche.
struct Rig {
    ctx: egui::Context,
    time: f64,
}

impl Rig {
    fn new() -> Rig {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        Rig { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) -> Vec<ClippedShape> {
        self.time += 1.0 / 60.0;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| {
            viewport::show_in(ui, s, Some(SCREEN));
            viewport::remember_keyboard_focus(ui.ctx());
        });
        let shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
        shapes
    }

    fn button(&mut self, s: &mut AppState, b: PointerButton, at: Pos2, down: bool) {
        self.frame(
            s,
            vec![Event::PointerButton {
                pos: at,
                button: b,
                pressed: down,
                modifiers: NONE,
            }],
        );
    }

    fn click_with(&mut self, s: &mut AppState, at: Pos2, b: PointerButton) {
        self.frame(s, vec![Event::PointerMoved(at)]);
        self.button(s, b, at, true);
        self.button(s, b, at, false);
        self.frame(s, vec![]);
    }

    fn click(&mut self, s: &mut AppState, at: Pos2) {
        self.click_with(s, at, PointerButton::Primary);
    }

    /// Linksziehen von `from` nach `to` in sechs Schritten; `during` sieht den Zustand vor dem
    /// Loslassen.
    fn drag(&mut self, s: &mut AppState, from: Pos2, to: Pos2, during: impl FnOnce(&AppState)) {
        self.frame(s, vec![Event::PointerMoved(from)]);
        self.button(s, PointerButton::Primary, from, true);
        for i in 1..=6 {
            let p = from + (to - from) * (i as f32 / 6.0);
            self.frame(s, vec![Event::PointerMoved(p)]);
        }
        during(s);
        self.button(s, PointerButton::Primary, to, false);
        self.frame(s, vec![]);
    }

    fn settle(&mut self, s: &mut AppState) {
        self.frame(s, vec![]);
        self.frame(s, vec![]);
    }
}

fn texts(shapes: &[ClippedShape]) -> Vec<(String, Rect)> {
    fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
            Shape::Text(t) => out.push((
                t.galley.text().to_string(),
                Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn pane_rect(s: &AppState, i: usize) -> Rect {
    s.panes().panes()[i].rect
}

fn pane_cam(s: &AppState, i: usize) -> OrbitCamera {
    s.panes().panes()[i].camera
}

fn local(r: Rect, p: Pos2) -> (Vec2, Vec2) {
    (
        Vec2::new(p.x - r.left(), p.y - r.top()),
        Vec2::new(r.width(), r.height()),
    )
}

fn region(s: &AppState, i: usize) -> Option<CubeRegion> {
    current_region(&pane_cam(s, i).in_frame(s.cube_frame()), 1.0)
}

/// Ein Quader (Kante `size`) an `origin`.
fn quader(s: &mut AppState, origin: DVec3, size: f64) -> FeatureId {
    let id = s
        .document
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::splat(size),
                origin,
            },
        )
        .unwrap();
    s.refresh();
    id
}

/// Die ebene Fläche des Körpers 0, deren Außennormale `n` ist.
fn face_with_normal(s: &AppState, n: DVec3) -> Pick {
    let b = &s.bodies[0];
    let face = b
        .mesh
        .face_ranges
        .iter()
        .map(|r| r.face)
        .find(|f| planora_sketch::plane_of_face(&b.solid, *f).is_some_and(|fr| fr.z.dot(n) > 0.999))
        .expect("Fläche");
    Pick::Face(planora_render::FaceRef { body: 0, face })
}

/// Die Blickrichtung zurück (vom Ziel zum Auge) des Fensters `i`, auf Achsen gerundet.
fn back_axis(s: &AppState, i: usize) -> DVec3 {
    pane_cam(s, i).back().as_dvec3().round()
}

/// Ein eingepasster Quader in der Einzelansicht, dann vier Fenster, mit bekannten Rechtecken.
fn split_model() -> (AppState, Rig) {
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    let mut r = Rig::new();
    r.settle(&mut s);
    s.split_view_four();
    r.settle(&mut s);
    (s, r)
}

#[test]
fn four_panes_tile_without_overlap() {
    let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1001.0, 801.0));
    assert_eq!(pane_rects(area, 1), vec![area]);
    let r = pane_rects(area, 4);
    assert_eq!(r.len(), 4);
    // Reihenfolge links oben, rechts oben, links unten, rechts unten.
    assert_eq!(r[0], Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 400.0)));
    assert_eq!(
        r[1],
        Rect::from_min_max(pos2(501.0, 0.0), pos2(1001.0, 400.0))
    );
    assert_eq!(
        r[2],
        Rect::from_min_max(pos2(0.0, 401.0), pos2(500.0, 801.0))
    );
    assert_eq!(
        r[3],
        Rect::from_min_max(pos2(501.0, 401.0), pos2(1001.0, 801.0))
    );
    // Keine Überlappung (Schnitte ohne Fläche), Lücken genau 1 px.
    for i in 0..4 {
        for j in i + 1..4 {
            let cut = r[i].intersect(r[j]);
            assert!(!cut.is_positive(), "{i} und {j} überlappen: {cut:?}");
        }
    }
    assert_eq!(r[1].min.x - r[0].max.x, 1.0);
    assert_eq!(r[3].min.x - r[2].max.x, 1.0);
    assert_eq!(r[2].min.y - r[0].max.y, 1.0);
    assert_eq!(r[3].min.y - r[1].max.y, 1.0);
    // Vereinigung und Trenner ergeben die Fläche.
    assert_eq!(r[0].width() + 1.0 + r[1].width(), area.width());
    assert_eq!(r[0].height() + 1.0 + r[2].height(), area.height());
    let union = r.iter().fold(Rect::NOTHING, |a, b| a.union(*b));
    assert_eq!(union, area);
}

#[test]
fn split_four_layout() {
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(glam::Vec3::splat(50.0), 400.0, 0.7, 0.4);
    s.set_camera_mode(CameraMode::Perspective);
    s.set_visual_style(VisualStyle::Wireframe);
    let before = *s.camera();
    s.split_view_four();
    let panes = s.panes().panes();
    assert_eq!(panes.len(), 4);
    assert_eq!(s.panes().active_index(), 1);
    for (i, face) in [
        (0, ViewFace::Top),
        (2, ViewFace::Front),
        (3, ViewFace::Right),
    ] {
        assert_eq!(region(&s, i), Some(CubeRegion::Face(face)), "Fenster {i}");
        assert_eq!(panes[i].mode, CameraMode::Orthographic, "Fenster {i}");
        assert_eq!(
            panes[i].camera.projection,
            planora_render::Projection::Orthographic,
            "Fenster {i}"
        );
    }
    assert_eq!(panes[1].camera, before, "rechts oben die vorige Kamera");
    assert_eq!(panes[1].mode, CameraMode::Perspective);
    assert!(panes.iter().all(|p| p.style == VisualStyle::Wireframe));
    // Die Einzelansicht ist gemerkt (für „Ansichten zurücksetzen“).
    assert_eq!(s.panes().single_view().map(|p| p.camera), Some(before));
}

#[test]
fn join_keeps_active_pane() {
    let (mut s, mut r) = split_model();
    // Klick ins Leere von Fenster 1 macht es aktiv.
    let at = pane_rect(&s, 2).min + egui::vec2(20.0, 20.0);
    r.click(&mut s, at);
    assert_eq!(s.panes().active_index(), 2);
    let cam = pane_cam(&s, 2);
    s.join_views();
    assert_eq!(s.panes().panes().len(), 1);
    assert_eq!(s.panes().active_index(), 0);
    assert_eq!(*s.camera(), cam);
    assert!(s.panes().single_view().is_none());
    // Wieder eine Ansicht: ein Fenster über die ganze Fläche.
    r.settle(&mut s);
    assert_eq!(pane_rect(&s, 0), SCREEN);
}

#[test]
fn click_in_pane_3_activates_and_selects_there() {
    let (mut s, mut r) = split_model();
    assert_eq!(s.panes().active_index(), 1);
    // Mitte des Quaders im Fenster links unten (Index 2, Rechts).
    let rect = pane_rect(&s, 3);
    let at = rect.center();
    r.click(&mut s, at);
    assert_eq!(s.panes().active_index(), 3);
    let (cursor, view) = local(rect, at);
    let Some(PlaneClick::View(expected)) = s.select_click_at_in(&pane_cam(&s, 3), cursor, view)
    else {
        panic!("Fenster 2 sieht den Quader");
    };
    assert_eq!(expected, face_with_normal(&s, back_axis(&s, 3)));
    assert_eq!(s.selection.primary(), Some(expected));
}

#[test]
fn hover_in_inactive_pane_uses_its_camera() {
    let (mut s, mut r) = split_model();
    let at = pane_rect(&s, 0).center();
    // Fenster 3 (aktiv) sieht an dieser Stelle nichts: Sie liegt außerhalb seines Rechtecks.
    let (cursor3, view3) = local(pane_rect(&s, 1), at);
    assert_eq!(s.pick_with(cursor3, view3, PickFilter::SELECT), None);
    r.frame(&mut s, vec![Event::PointerMoved(at)]);
    r.frame(&mut s, vec![]);
    assert_eq!(s.panes().active_index(), 1, "Hover macht nicht aktiv");
    assert_eq!(back_axis(&s, 0), DVec3::Z, "Fenster 0 blickt von oben");
    assert_eq!(s.hover, Some(face_with_normal(&s, DVec3::Z)));
}

#[test]
fn window_select_stays_in_start_pane() {
    let mut s = AppState::new();
    // A am Ursprung, B in +Y dahinter: von vorne verdeckt A den Körper B, von oben liegen sie
    // nebeneinander.
    quader(&mut s, DVec3::ZERO, 10.0);
    quader(&mut s, DVec3::new(0.0, 50.0, 0.0), 10.0);
    let mut r = Rig::new();
    r.settle(&mut s);
    s.split_view_four();
    r.settle(&mut s);
    let (r0, r1) = (pane_rect(&s, 0), pane_rect(&s, 1));
    let cam0 = pane_cam(&s, 0);
    let screen = |p: DVec3| {
        let v = cam0
            .project(p.as_vec3(), Vec2::new(r0.width(), r0.height()))
            .unwrap();
        pos2(r0.left() + v.x, r0.top() + v.y)
    };
    let (a, b) = (
        screen(DVec3::new(5.0, 5.0, 5.0)),
        screen(DVec3::new(5.0, 55.0, 5.0)),
    );
    let mid = (a.y + b.y) / 2.0;
    // Fenster von links (in Fenster 0) bis in Fenster 1 hinein, nur über der Hälfte mit B.
    let (from, to) = if b.y < a.y {
        (r0.min + egui::vec2(4.0, 4.0), pos2(r1.center().x, mid))
    } else {
        (
            pos2(r0.min.x + 4.0, mid),
            pos2(r1.center().x, r0.max.y - 4.0),
        )
    };
    r.drag(&mut s, from, to, |s| {
        let d = s.drag_select.as_ref().expect("Ziehauswahl läuft");
        assert_eq!(d.pane, 0, "Startfenster");
        let end = *d.points.last().unwrap();
        assert!(
            end.x <= r0.width(),
            "Rahmen auf Fenster 0 begrenzt: {end:?}"
        );
    });
    assert_eq!(s.panes().active_index(), 0);
    let picks = s.selection.items();
    assert!(!picks.is_empty(), "B gewählt");
    assert!(
        picks.iter().all(|p| pick_body_of(*p) == Some(1)),
        "nur B (Kamera 0, von oben): {picks:?}"
    );
}

#[test]
fn cube_menu_per_pane() {
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    s.set_camera_mode(CameraMode::PerspectiveOrthoFaces);
    let mut r = Rig::new();
    r.settle(&mut s);
    s.split_view_four();
    r.settle(&mut s);
    // Der Würfel steht nur im aktiven Fenster: erst Fenster 2 aktiv machen.
    s.activate_pane(2);
    r.settle(&mut s);
    let cube = viewport::cube_rect(pane_rect(&s, 2));
    r.click_with(&mut s, cube.center(), PointerButton::Secondary);
    assert_eq!(s.panes().active_index(), 2);
    let entry = texts(&r.frame(&mut s, vec![]))
        .into_iter()
        .find(|(t, _)| *t == tr("camera-perspective"))
        .map(|(_, rect)| rect.center())
        .expect("Würfelmenü offen");
    r.click(&mut s, entry);
    let modes: Vec<CameraMode> = s.panes().panes().iter().map(|p| p.mode).collect();
    assert_eq!(
        modes,
        vec![
            CameraMode::Orthographic,
            CameraMode::PerspectiveOrthoFaces,
            CameraMode::Perspective,
            CameraMode::Orthographic,
        ]
    );
}

#[test]
fn grips_only_in_active_pane() {
    let mut s = AppState::new();
    let q = quader(&mut s, DVec3::ZERO, 10.0);
    // Skizze auf der Oberseite, Fenster „Extrudieren“ mit Griff (Pfeil nach oben).
    let solid = s
        .document
        .body(planora_feature::BodyRef {
            feature: q,
            index: 0,
        })
        .unwrap();
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap();
    let face = planora_feature::FaceRef::from_face(solid, top, &planora_math::Tolerance::default())
        .unwrap();
    let sk = s.add_sketch(SketchPlane::OnFace(face)).unwrap();
    s.open_sketch(sk).unwrap();
    s.session_sketch_mut()
        .unwrap()
        .1
        .add_rectangle(DVec2::new(2.0, 2.0), DVec2::new(8.0, 8.0))
        .unwrap();
    s.close_sketch();
    let mut r = Rig::new();
    r.settle(&mut s);
    s.split_view_four();
    r.settle(&mut s);
    // Fenster 1 weiter heraus, damit der Pfeil über dem Quader ins Bild passt.
    s.panes_mut().panes_mut()[2]
        .camera
        .frame_bounds(glam::Vec3::splat(-30.0), glam::Vec3::splat(40.0));
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.publish_grip(&mut s);
    r.settle(&mut s);
    // Griffpunkt im Fenster 1 (Vorne: der Pfeil steht senkrecht im Bild).
    let rect = pane_rect(&s, 2);
    s.activate_pane(2);
    let from = grip_point(&s, rect, 0).expect("Griff im Fenster 1");
    let to = world_for(&s, rect, 0, from, 12.0).expect("Ziel im Bild");
    s.activate_pane(1);
    assert!(
        rect.contains(from) && rect.contains(to),
        "{from:?} {to:?} in {rect:?}"
    );
    // Fenster 3 aktiv: Der Druck macht 1 aktiv, greift aber keinen Griff.
    r.drag(&mut s, from, to, |_| {});
    assert_eq!(s.panes().active_index(), 2);
    assert!(
        !f.take_grip(&mut s),
        "Griff im inaktiven Fenster nicht greifbar"
    );
    // Jetzt ist 1 aktiv: derselbe Zug setzt den Wert.
    r.drag(&mut s, from, to, |_| {});
    assert!(f.take_grip(&mut s), "Griff im aktiven Fenster greifbar");
}

#[test]
fn splitting_is_not_dirty_and_no_undo() {
    let mut ws = Workspace::new(None, Config::default());
    let tab = ws.active_tab_mut();
    let steps = tab.history().undo_len();
    tab.state.split_view_four();
    tab.observe_history(false);
    assert_eq!(tab.state.panes().panes().len(), 4);
    assert!(!tab.is_dirty(), "Aufteilen: nicht geändert");
    assert_eq!(tab.history().undo_len(), steps, "Aufteilen: kein Schritt");
    tab.state.activate_pane(2);
    tab.state.join_views();
    tab.observe_history(false);
    assert_eq!(tab.state.panes().panes().len(), 1);
    assert!(!tab.is_dirty(), "Zusammenlegen: nicht geändert");
    assert_eq!(
        tab.history().undo_len(),
        steps,
        "Zusammenlegen: kein Schritt"
    );
    // Die Aktion „Mehrere Ansichten“ schaltet um, ebenso ohne Schritt.
    let _ =
        planora_app::commands::run_action(&mut ws, planora_app::keymap::Action::ViewMultiToggle);
    let tab = ws.active_tab_mut();
    tab.observe_history(false);
    assert_eq!(tab.state.panes().panes().len(), 4);
    assert!(!tab.is_dirty());
    assert_eq!(tab.history().undo_len(), steps);
}

/// Mit vier Fenstern liegt ein Rahmen (2 px, Akzentfarbe) um das aktive Fenster; mit einem
/// nicht.
#[test]
fn active_frame_only_with_four_panes() {
    fn frames(shapes: &[ClippedShape], color: egui::Color32) -> Vec<Rect> {
        fn walk(s: &Shape, c: egui::Color32, out: &mut Vec<Rect>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|x| walk(x, c, out)),
                Shape::Rect(r) if r.stroke.color == c && r.stroke.width == 2.0 => out.push(r.rect),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|x| walk(&x.shape, color, &mut out));
        out
    }
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    let mut r = Rig::new();
    let accent = planora_app::theme::pane_active_frame(s.dark);
    assert!(frames(&r.frame(&mut s, vec![]), accent).is_empty());
    s.split_view_four();
    r.frame(&mut s, vec![]);
    assert_eq!(
        frames(&r.frame(&mut s, vec![]), accent),
        vec![pane_rect(&s, 1)]
    );
}

// ---- Task 21: Synchronisieren, Zurücksetzen, Skizzen und Slice je Fenster, Menüs ---------------

fn wheel(dy: f32) -> Event {
    Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: NONE,
    }
}

/// Ausrichtung, Ziel und Abstand einer Kamera (ohne Bildgröße).
fn pose(c: &OrbitCamera) -> (glam::Quat, glam::Vec3, f32) {
    (c.rotation(), c.target, c.distance)
}

fn same_rotation(a: glam::Quat, b: glam::Quat) -> bool {
    a.dot(b).abs() > 1.0 - 1e-6
}

/// Eine Skizze auf der Ebene XY, geöffnet im aktiven Fenster.
fn open_xy_sketch(s: &mut AppState) -> FeatureId {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    id
}

/// Wie [`Rig::frame`], aber mit dem Menü „Ansicht“ statt der Ansicht.
fn menu_frame(
    ctx: &egui::Context,
    time: &mut f64,
    ws: &mut Workspace,
    events: Vec<Event>,
) -> Vec<(String, Rect)> {
    *time += 1.0 / 60.0;
    let raw = egui::RawInput {
        screen_rect: Some(SCREEN),
        events,
        time: Some(*time),
        ..Default::default()
    };
    let mut shell = planora_app::shell::ShellState::default();
    let out = ctx.run_ui(raw, |ui| {
        planora_app::theme::menu_style(ui.style_mut());
        ui.set_width(320.0);
        planora_app::app::view_menu(ui, ws, &mut shell);
    });
    let shapes = texts(&out.shapes);
    out.drop_without_applying_deltas();
    shapes
}

/// Callbacks der 3D-Szene in einem Bild (eines je Fenster).
fn scene_callbacks(shapes: &[ClippedShape]) -> usize {
    fn walk(s: &Shape) -> usize {
        match s {
            Shape::Vec(v) => v.iter().map(walk).sum(),
            Shape::Callback(_) => 1,
            _ => 0,
        }
    }
    shapes.iter().map(|c| walk(&c.shape)).sum()
}

#[test]
fn sync_couples_the_standard_views_only() {
    let (mut s, mut r) = split_model();
    assert!(s.panes().synchronized, "Vorgabe an wie in Fusion");
    let c = pane_rect(&s, 3).center();
    // Schwenken in 3: Die Ziele der Standardansichten wandern um denselben Weltvektor, sonst bleibt alles.
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    s.start_nav_tool(NavTool::Pan);
    r.drag(&mut s, c, c + egui::vec2(40.0, 25.0), |_| {});
    s.end_nav_tool();
    let shift = pane_cam(&s, 3).target - before[3].1;
    assert!(shift.length() > 1.0, "Fenster 3 geschwenkt: {shift:?}");
    for (i, b) in [(0, &before[0]), (2, &before[2])] {
        let now = pose(&pane_cam(&s, i));
        assert!(
            (now.1 - b.1 - shift).length() < 1e-3,
            "Fenster {i}: Ziel um denselben Vektor"
        );
        assert_eq!(now.2, b.2, "Fenster {i}: Abstand bleibt");
        assert!(same_rotation(now.0, b.0), "Fenster {i}: Ausrichtung bleibt");
    }
    assert_eq!(pose(&pane_cam(&s, 1)), before[1], "Einzelansicht bleibt");
    // Zoomen in 3 (Rad): gleiches Verhältnis in den Standardansichten.
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    r.frame(&mut s, vec![Event::PointerMoved(c)]);
    r.frame(&mut s, vec![wheel(120.0)]);
    // egui verteilt das Rad über mehrere Bilder: warten, bis der Zoom steht.
    let mut still = 0;
    for _ in 0..240 {
        let d = pane_cam(&s, 3).distance;
        r.frame(&mut s, vec![]);
        still = if pane_cam(&s, 3).distance == d {
            still + 1
        } else {
            0
        };
        if still >= 3 {
            break;
        }
    }
    assert!(still >= 3, "Zoom kommt zur Ruhe");
    let ratio = pane_cam(&s, 3).distance / before[3].2;
    assert!((ratio - 1.0).abs() > 0.01, "Fenster 3 gezoomt: {ratio}");
    for (i, b) in [(0, &before[0]), (2, &before[2])] {
        let now = pose(&pane_cam(&s, i));
        assert!(
            (now.2 / b.2 - ratio).abs() < 1e-4,
            "Fenster {i}: gleiches Verhältnis ({} statt {ratio})",
            now.2 / b.2
        );
        assert!(same_rotation(now.0, b.0), "Fenster {i}: Ausrichtung bleibt");
    }
    assert_eq!(pose(&pane_cam(&s, 1)), before[1], "Einzelansicht bleibt");
    // Drehen in 3 wird nicht übertragen.
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    s.start_nav_tool(NavTool::Orbit);
    r.drag(&mut s, c, c + egui::vec2(60.0, 30.0), |_| {});
    s.end_nav_tool();
    assert!(
        !same_rotation(pane_cam(&s, 3).rotation(), before[3].0),
        "Fenster 3 gedreht"
    );
    for (i, b) in [(0, &before[0]), (2, &before[2])] {
        assert_eq!(
            pose(&pane_cam(&s, i)),
            *b,
            "Fenster {i}: Drehen bleibt je Fenster"
        );
    }
    // Zoomen in der Einzelansicht lässt die anderen stehen.
    s.activate_pane(1);
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    s.pan_zoom(|c| c.zoom(50.0));
    assert_ne!(pose(&pane_cam(&s, 1)), before[1]);
    for i in [0, 2, 3] {
        assert_eq!(pose(&pane_cam(&s, i)), before[i], "Fenster {i}");
    }
    // Ohne Haken wirkt Schwenken nur im aktiven Fenster.
    s.panes_mut().synchronized = false;
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    s.start_nav_tool(NavTool::Pan);
    r.drag(&mut s, c, c + egui::vec2(-30.0, 10.0), |_| {});
    s.end_nav_tool();
    assert_ne!(pose(&pane_cam(&s, 3)), before[3]);
    for (i, b) in [(0, &before[0]), (2, &before[2])] {
        assert_eq!(pose(&pane_cam(&s, i)), *b, "Fenster {i}");
    }
}

#[test]
fn reset_restores_layout_and_fits() {
    let (mut s, mut r) = split_model();
    let single = s.panes().single_view().unwrap().clone();
    // Alles verstellen: Fenster 0 gedreht und verschoben, 2 gezoomt, 1 auf Oben.
    s.activate_pane(0);
    s.camera_mut().orbit(50.0, 30.0);
    s.camera_mut().target += glam::Vec3::splat(500.0);
    s.activate_pane(2);
    s.camera_mut().distance *= 7.0;
    s.activate_pane(1);
    s.set_view(ViewFace::Top);
    s.activate_pane(3);
    s.reset_views();
    assert_eq!(s.panes().panes().len(), 4);
    assert_eq!(s.panes().active_index(), 1, "aktiv wie nach dem Aufteilen");
    for (i, face) in [
        (0, ViewFace::Top),
        (2, ViewFace::Front),
        (3, ViewFace::Right),
    ] {
        assert_eq!(region(&s, i), Some(CubeRegion::Face(face)), "Fenster {i}");
        assert_eq!(s.panes().panes()[i].mode, CameraMode::Orthographic);
    }
    assert!(same_rotation(
        pane_cam(&s, 1).rotation(),
        single.camera.rotation()
    ));
    assert_eq!(s.panes().panes()[1].mode, single.mode);
    // Alle eingepasst: Einpassen ändert nichts mehr.
    r.settle(&mut s);
    for i in 0..4 {
        s.activate_pane(i);
        let (rot, target, distance) = pose(s.camera());
        s.frame_all();
        let now = pose(s.camera());
        assert!(same_rotation(rot, now.0), "Fenster {i}");
        assert!(
            (target - now.1).length() < 1e-2,
            "Fenster {i}: Ziel {target:?} {now:?}"
        );
        assert!(
            (distance - now.2).abs() < 1e-2 * distance,
            "Fenster {i}: Abstand {distance} {}",
            now.2
        );
    }
    // Ein Fenster: Startansicht des Dokuments und eingepasst (kein No-op).
    s.join_views();
    s.camera_mut().orbit(80.0, -20.0);
    s.camera_mut().target += glam::Vec3::splat(300.0);
    s.reset_views();
    assert_eq!(s.panes().panes().len(), 1);
    let after = pose(s.camera());
    s.go_home();
    s.frame_all();
    let home = pose(s.camera());
    assert!(same_rotation(after.0, home.0), "Startansicht");
    assert!((after.1 - home.1).length() < 1e-2);
    assert!((after.2 - home.2).abs() < 1e-2 * home.2);
}

#[test]
fn sketch_opens_in_active_pane_only() {
    let (mut s, mut r) = split_model();
    s.activate_pane(2);
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    open_xy_sketch(&mut s);
    r.settle(&mut s);
    assert_eq!(back_axis(&s, 2), DVec3::Z, "Fenster 2 blickt senkrecht");
    for i in [0, 1, 3] {
        assert_eq!(pose(&pane_cam(&s, i)), before[i], "Fenster {i} bleibt");
    }
    // Die anderen Fenster zeigen die Skizze mit, mit ihrer eigenen Kamera: dieselben Striche
    // wie in dem Fenster, wenn es selbst aktiv wäre.
    let strokes = |s: &AppState, i: usize| {
        let pv = s.panes().panes()[i].view();
        let view = viewport::stroke_view(&pv.camera, pv.rect, 1.0);
        let mut out = Vec::new();
        planora_app::sketch_view::open_sketch_strokes(s, &pv.camera, &view, &mut out);
        (out.len(), format!("{out:?}"))
    };
    let inactive = strokes(&s, 0);
    // Das Skizzenraster allein hat viele Linien zu je mehreren Ecken.
    assert!(
        inactive.0 >= 24,
        "Fenster 0 zeigt die Skizze: {} Ecken",
        inactive.0
    );
    assert_ne!(
        inactive.1,
        strokes(&s, 2).1,
        "andere Kamera, andere Striche"
    );
    s.activate_pane(0);
    assert_eq!(inactive, strokes(&s, 0), "mit der Kamera von Fenster 0");
    // Beim Schließen springt nur Fenster 2 zurück, auch wenn ein anderes aktiv ist.
    let still: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    s.close_sketch();
    r.settle(&mut s);
    let back = pose(&pane_cam(&s, 2));
    assert!(same_rotation(back.0, before[2].0), "Fenster 2 zurück");
    assert!((back.1 - before[2].1).length() < 1e-3);
    assert!((back.2 - before[2].2).abs() < 1e-3);
    for i in [0, 1, 3] {
        assert_eq!(
            pose(&pane_cam(&s, i)),
            still[i],
            "Fenster {i} bleibt beim Schließen"
        );
    }
}

#[test]
fn slice_uses_each_panes_camera_side() {
    let (mut s, _r) = split_model();
    let id = open_xy_sketch(&mut s);
    let mut d = s.document.sketch_display(id);
    d.slice = true;
    s.document.set_sketch_display(id, d);
    // Fenster 0 blickt von oben, Fenster 1 von unten.
    assert_eq!(back_axis(&s, 0), DVec3::Z);
    s.activate_pane(2);
    s.set_view(ViewFace::Bottom);
    assert_eq!(back_axis(&s, 2), -DVec3::Z);
    let p0 = s
        .active_slice(&pane_cam(&s, 0))
        .expect("Slice in Fenster 0");
    let p1 = s
        .active_slice(&pane_cam(&s, 2))
        .expect("Slice in Fenster 1");
    let n = |p: [f32; 4]| glam::Vec3::new(p[0], p[1], p[2]).normalize();
    assert!(
        n(p0).dot(n(p1)) < -0.99,
        "entgegengesetzte Normalen: {p0:?} {p1:?}"
    );
}

#[test]
fn viewport_menu_entries_toggle() {
    // Menü „Ansicht“ ▸ Ansichtsfenster.
    let mut ws = Workspace::new(None, Config::default());
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut time = 0.0;
    let mut click = |ws: &mut Workspace, text: &str| {
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = menu_frame(&ctx, &mut time, ws, vec![]);
        }
        let open = seen
            .iter()
            .find(|(t, _)| *t == tr("menu-view-viewports"))
            .unwrap_or_else(|| panic!("Ansichtsfenster fehlt: {seen:?}"))
            .1
            .center();
        menu_frame(&ctx, &mut time, ws, vec![Event::PointerMoved(open)]);
        menu_frame(&ctx, &mut time, ws, vec![press(open, true)]);
        menu_frame(&ctx, &mut time, ws, vec![press(open, false)]);
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen = menu_frame(&ctx, &mut time, ws, vec![]);
        }
        let at = seen
            .iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt: {seen:?}"))
            .1
            .center();
        menu_frame(&ctx, &mut time, ws, vec![Event::PointerMoved(at)]);
        menu_frame(&ctx, &mut time, ws, vec![press(at, true)]);
        menu_frame(&ctx, &mut time, ws, vec![press(at, false)]);
        menu_frame(
            &ctx,
            &mut time,
            ws,
            vec![Event::PointerMoved(pos2(5.0, 890.0))],
        );
    };
    let panes = |ws: &Workspace| ws.active_tab().state.panes().panes().len();
    click(&mut ws, &tr("viewports-multiple"));
    assert_eq!(panes(&ws), 4, "Mehrere Ansichten");
    assert!(ws.active_tab().state.panes().synchronized, "Vorgabe an");
    click(&mut ws, &tr("viewports-sync"));
    assert!(!ws.active_tab().state.panes().synchronized, "Haken aus");
    ws.active_tab_mut().state.activate_pane(0);
    click(&mut ws, &tr("viewports-reset"));
    assert_eq!(
        ws.active_tab().state.panes().active_index(),
        1,
        "zurückgesetzt"
    );
    click(&mut ws, &tr("viewports-sync"));
    assert!(ws.active_tab().state.panes().synchronized, "Haken an");
    click(&mut ws, &tr("viewports-single"));
    assert_eq!(panes(&ws), 1, "Einzelansicht");

    // Leiste ▸ Ansichtsfenster.
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    let mut r = Rig::new();
    r.settle(&mut s);
    let bar = |r: &mut Rig, s: &mut AppState, text: &str| {
        let b =
            planora_app::nav_bar::button_rect(&r.ctx, planora_app::nav_bar::NavButton::Viewports)
                .expect("Knopf Ansichtsfenster");
        r.click(s, b.center());
        let seen = texts(&r.frame(s, vec![]));
        let at = seen
            .iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("„{text}“ fehlt"))
            .1
            .center();
        r.click(s, at);
        r.settle(s);
    };
    bar(&mut r, &mut s, &tr("viewports-multiple"));
    assert_eq!(s.panes().panes().len(), 4);
    bar(&mut r, &mut s, &tr("viewports-sync"));
    assert!(!s.panes().synchronized);
    s.activate_pane(2);
    // Die Leiste zieht mit ins aktive Fenster.
    r.settle(&mut s);
    bar(&mut r, &mut s, &tr("viewports-reset"));
    assert_eq!(s.panes().active_index(), 1);
    bar(&mut r, &mut s, &tr("viewports-single"));
    assert_eq!(s.panes().panes().len(), 1);
}

fn press(at: Pos2, down: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: down,
        modifiers: NONE,
    }
}

/// Mit offener Skizze aktiviert der erste Klick in ein anderes Fenster es und wirkt dort (Spec
/// §5.8: erst aktiv, dann ausgewertet).
#[test]
fn first_click_in_other_pane_acts_in_sketch() {
    let (mut s, mut r) = split_model();
    open_xy_sketch(&mut s);
    let (se, sk) = s.session_sketch_mut().unwrap();
    se.set_tool(sk, Tool::Point);
    r.settle(&mut s);
    assert_eq!(s.panes().active_index(), 1);
    let at = pane_rect(&s, 0).center() + egui::vec2(30.0, -20.0);
    r.click(&mut s, at);
    assert_eq!(s.panes().active_index(), 0);
    assert_eq!(
        s.session_sketch().unwrap().points().count(),
        1,
        "der erste Klick setzt den Punkt"
    );
}

/// Ein Material oder Erscheinungsbild aus dem Fenster landet im Ansichtsfenster unter dem Zeiger,
/// ohne es aktiv zu machen (das Ziehen beginnt im Fenster, nicht in der Ansicht).
#[test]
fn drop_lands_in_pane_under_pointer() {
    let (mut s, mut r) = split_model();
    let at = pane_rect(&s, 0).center();
    let material = planora_material::library()[0].clone();
    s.material_drag = Some(planora_app::material_dialog::MaterialDrag {
        material: material.clone(),
    });
    r.frame(&mut s, vec![Event::PointerMoved(at)]);
    r.frame(&mut s, vec![]);
    assert_eq!(
        s.material_drop,
        Some(0),
        "Körper in Fenster 0 hervorgehoben"
    );
    r.frame(&mut s, vec![press(at, false)]);
    let key = s.document.body_key(s.bodies[0].source);
    assert_eq!(
        s.document.body_material(key).map(|m| m.id),
        Some(material.id)
    );
    assert_eq!(s.panes().active_index(), 1, "Ablegen macht nicht aktiv");

    let appearance = planora_material::appearance_library()[0].clone();
    s.appearance_drag = Some(planora_app::appearance_dialog::AppearanceDrag {
        appearance: appearance.clone(),
        faces: false,
    });
    let at = pane_rect(&s, 2).center();
    r.frame(&mut s, vec![Event::PointerMoved(at)]);
    r.frame(&mut s, vec![]);
    assert_eq!(
        s.appearance_drop,
        Some(planora_app::appearance_dialog::AppearanceDrop::Body(0)),
        "Körper in Fenster 1 hervorgehoben"
    );
}

/// Schaltet eine Ansichtsaktion im Bild die Zahl der Fenster um, zeichnet dasselbe Bild schon die
/// neue Aufteilung (kein leeres Bild).
#[test]
fn switching_pane_count_draws_the_same_frame() {
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    let mut r = Rig::new();
    r.settle(&mut s);
    assert_eq!(scene_callbacks(&r.frame(&mut s, vec![])), 1);
    let b = planora_app::nav_bar::button_rect(&r.ctx, planora_app::nav_bar::NavButton::Viewports)
        .expect("Knopf Ansichtsfenster");
    r.click(&mut s, b.center());
    let seen = texts(&r.frame(&mut s, vec![]));
    let at = seen
        .iter()
        .find(|(t, _)| *t == tr("viewports-multiple"))
        .expect("Mehrere Ansichten")
        .1
        .center();
    r.frame(&mut s, vec![Event::PointerMoved(at)]);
    r.frame(&mut s, vec![press(at, true)]);
    let shapes = r.frame(&mut s, vec![press(at, false)]);
    assert_eq!(s.panes().panes().len(), 4);
    assert_eq!(scene_callbacks(&shapes), 4, "im selben Bild vier Fenster");
}

/// Inaktive Fenster zeigen die offene Skizze ganz (Spec §5.8): Punkte an ihrer Lage in diesem
/// Fenster und den Wert eines Maßes, gemalt beim Zeichnen des Fensters, ohne Griffe und Felder.
#[test]
fn inactive_pane_paints_points_and_dimensions() {
    let (mut s, mut r) = split_model();
    open_xy_sketch(&mut s);
    let (_, sk) = s.session_sketch_mut().unwrap();
    let a = sk.add_point(10.0, 20.0).unwrap();
    let b = sk.add_point(47.0, 20.0).unwrap();
    sk.add_constraint(planora_sketch::ConstraintKind::Distance(a, b, 37.0))
        .unwrap();
    r.settle(&mut s);
    let shapes = r.frame(&mut s, vec![]);
    assert_eq!(s.panes().active_index(), 1);
    let rect0 = pane_rect(&s, 0);
    let map = planora_app::sketch_view::Mapper {
        camera: pane_cam(&s, 0),
        frame: *s.session_sketch().unwrap().frame(),
        rect: rect0,
    };
    fn circles(s: &Shape, out: &mut Vec<Pos2>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|x| circles(x, out)),
            Shape::Circle(c) => out.push(c.center),
            _ => {}
        }
    }
    let mut centers = Vec::new();
    shapes.iter().for_each(|c| circles(&c.shape, &mut centers));
    for (x, y) in [(10.0, 20.0), (47.0, 20.0)] {
        let at = map.to_screen3(DVec3::new(x, y, 0.0)).expect("im Bild");
        assert!(rect0.contains(at));
        assert!(
            centers.iter().any(|c| c.distance(at) < 0.5),
            "Punkt ({x}, {y}) in Fenster 0 bei {at:?}"
        );
    }
    let labels: Vec<_> = texts(&shapes)
        .into_iter()
        .filter(|(t, r)| t.contains("37") && rect0.contains(r.center()))
        .collect();
    assert_eq!(labels.len(), 1, "Maß in Fenster 0: {labels:?}");
    // Dasselbe Maß steht auch im aktiven Fenster (einmal je Fenster).
    let rect3 = pane_rect(&s, 1);
    assert_eq!(
        texts(&shapes)
            .iter()
            .filter(|(t, r)| t.contains("37") && rect3.contains(r.center()))
            .count(),
        1
    );
}

/// Picks mit der Kamera eines Fensters schneiden mit dessen Slice-Seite, nicht mit der des
/// aktiven Fensters.
#[test]
fn picks_in_pane_use_its_slice_side() {
    // Ein Quader ganz über der Skizzenebene z = 0 (ohne Fläche in der Ebene).
    let mut s = AppState::new();
    quader(&mut s, DVec3::new(0.0, 0.0, 10.0), 100.0);
    let mut r = Rig::new();
    r.settle(&mut s);
    s.split_view_four();
    r.settle(&mut s);
    let id = open_xy_sketch(&mut s);
    let mut d = s.document.sketch_display(id);
    d.slice = true;
    s.document.set_sketch_display(id, d);
    // Fenster 1 blickt von unten (schneidet unten weg,
    // der Quader bleibt), Fenster 0 von oben (schneidet oben weg, der Quader verschwindet).
    s.activate_pane(2);
    s.set_view(ViewFace::Bottom);
    s.frame_all();
    let pv1 = s.panes().panes()[2].view();
    let pv0 = s.panes().panes()[0].view();
    let mid = |pv: &planora_app::view_panes::PaneView| {
        let (c, v) = local(pv.rect, pv.rect.center());
        (c, v)
    };
    let (c1, v1) = mid(&pv1);
    assert!(
        s.pick_face_under_in(&pv1.camera, c1, v1).is_some(),
        "von unten bleibt der Quader"
    );
    let (c0, v0) = mid(&pv0);
    assert_eq!(
        s.pick_face_under_in(&pv0.camera, c0, v0),
        None,
        "von oben ist der Quader weggeschnitten"
    );
    assert_eq!(
        s.pick_with_in(&pv0.camera, c0, v0, PickFilter::SELECT),
        None
    );
}

/// Rücksprung nach Skizzenende, wenn sich die Fensterzahl geändert hat: aus der Einzelansicht
/// geöffnet und dann geteilt → rechts oben; in Fenster k geöffnet und zusammengelegt → nur,
/// wenn k bleibt.
#[test]
fn sketch_close_after_pane_count_changed() {
    // 1 → 4
    let mut s = AppState::new();
    quader(&mut s, DVec3::ZERO, 100.0);
    let mut r = Rig::new();
    r.settle(&mut s);
    let before = pose(s.camera());
    open_xy_sketch(&mut s);
    r.settle(&mut s);
    s.split_view_four();
    r.settle(&mut s);
    s.activate_pane(0);
    let others: Vec<_> = [0, 2, 3].map(|i| (i, pose(&pane_cam(&s, i)))).to_vec();
    s.close_sketch();
    let back = pose(&pane_cam(&s, 1));
    assert!(same_rotation(back.0, before.0), "rechts oben zurück");
    assert!((back.1 - before.1).length() < 1e-3 && (back.2 - before.2).abs() < 1e-3);
    for (i, o) in others {
        assert_eq!(pose(&pane_cam(&s, i)), o, "Fenster {i} bleibt");
    }

    // 4 → 1, das Fenster der Skizze bleibt.
    let (mut s, mut r) = split_model();
    s.activate_pane(3);
    let before = pose(&pane_cam(&s, 3));
    open_xy_sketch(&mut s);
    r.settle(&mut s);
    s.join_views();
    r.settle(&mut s);
    s.close_sketch();
    let back = pose(s.camera());
    assert!(same_rotation(back.0, before.0), "Fenster 2 blieb: zurück");
    assert!((back.1 - before.1).length() < 1e-3);

    // 4 → 1, ein anderes Fenster bleibt: kein Rücksprung.
    let (mut s, mut r) = split_model();
    s.activate_pane(3);
    open_xy_sketch(&mut s);
    r.settle(&mut s);
    s.activate_pane(2);
    s.join_views();
    r.settle(&mut s);
    let kept = pose(s.camera());
    s.close_sketch();
    assert_eq!(pose(s.camera()), kept, "Ansicht bleibt beim Beenden");
}

/// Oben, Vorne und Rechts zeigen das Modell gleich groß und auf dieselbe Mitte (wie Fusion),
/// auch bei einem Körper, der in jeder Ansicht anders groß ist.
#[test]
fn standard_views_share_scale_and_target() {
    let mut s = AppState::new();
    s.document
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(200.0, 30.0, 80.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    s.refresh();
    let mut r = Rig::new();
    r.settle(&mut s);
    s.split_view_four();
    let check = |s: &AppState| {
        let first = pane_cam(s, 0);
        for i in [2, 3] {
            let cam = pane_cam(s, i);
            assert!((cam.distance - first.distance).abs() < 1e-3, "Fenster {i}");
            assert!((cam.target - first.target).length() < 1e-3, "Fenster {i}");
        }
    };
    check(&s);
    r.settle(&mut s);
    s.reset_views();
    check(&s);
}

/// Schon beim ersten Aufteilen zählt nur das freie Rechteck: Nichts liegt unter dem Baum.
#[test]
fn first_split_fits_beside_the_panels() {
    let (mut s, mut r) = split_model();
    let area = pane_rect(&s, 0).union(pane_rect(&s, 3));
    s.join_views();
    r.settle(&mut s);
    // Links verdeckt ein Feld 300 Punkte.
    let free = Rect::from_min_max(pos2(area.min.x + 300.0, area.min.y), area.max);
    s.panes_mut().free = Some(free);
    s.split_view_four();
    for i in [0, 2, 3] {
        let (rect, cam) = (pane_rect(&s, i), pane_cam(&s, i));
        let seen = rect.intersect(free);
        for k in 0..8 {
            let p = glam::Vec3::new(
                (k & 1) as f32 * 100.0,
                (k >> 1 & 1) as f32 * 100.0,
                (k >> 2) as f32 * 100.0,
            );
            let v = cam
                .project(p, Vec2::new(rect.width(), rect.height()))
                .unwrap();
            let at = rect.min + egui::vec2(v.x, v.y);
            assert!(
                seen.contains(at),
                "Fenster {i}: Ecke {p} bei {at:?} in {seen:?}"
            );
        }
    }
}

/// Würfel und Navigationsleiste stehen nur im aktiven Fenster (wie Fusion).
#[test]
fn cube_and_bar_follow_the_active_pane() {
    let (mut s, mut r) = split_model();
    for i in [1, 0, 3, 2] {
        s.activate_pane(i);
        r.settle(&mut s);
        let bar =
            planora_app::nav_bar::button_rect(&r.ctx, planora_app::nav_bar::NavButton::Viewports)
                .expect("Leiste");
        assert!(pane_rect(&s, i).contains_rect(bar), "Leiste in Fenster {i}");
    }
    // Ein Klick auf die Stelle des Würfels in einem anderen Fenster dreht nichts.
    let before: Vec<_> = (0..4).map(|i| pose(&pane_cam(&s, i))).collect();
    let cube = viewport::cube_rect(pane_rect(&s, 1));
    r.click(&mut s, cube.center());
    assert_eq!(s.panes().active_index(), 1);
    for (i, b) in before.iter().enumerate() {
        assert_eq!(pose(&pane_cam(&s, i)), *b, "Fenster {i}");
    }
}
