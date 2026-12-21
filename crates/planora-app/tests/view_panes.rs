//! Kamera je Ansichtsfenster (TP 8 Etappe 2), Aufteilung 2×2, aktives Fenster und Eingabe je
//! Fenster (Task 20, Spec §5.8). Ohne Fenster: Rohereignisse je Bild gegen einen egui-Kontext.

use egui::epaint::{ClippedShape, Shape};
use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::Vec2;
use planora_app::extrude_dialog::ExtrudeForm;
use planora_app::extrude_grip::{grip_point, world_for};
use planora_app::plane_dialog::PlaneClick;
use planora_app::state::{AppState, PickFilter, pick_body_of};
use planora_app::view_panes::pane_rects;
use planora_app::workspace::Workspace;
use planora_app::{fonts, viewport};
use planora_feature::{CameraMode, FeatureId, FeatureKind, SketchPlane};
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
    assert_eq!(*s.camera(), planora_render::OrbitCamera::default());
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
    assert_eq!(s.panes().active_index(), 3);
    for (i, face) in [ViewFace::Top, ViewFace::Front, ViewFace::Right]
        .into_iter()
        .enumerate()
    {
        assert_eq!(region(&s, i), Some(CubeRegion::Face(face)), "Fenster {i}");
        assert_eq!(panes[i].mode, CameraMode::Orthographic, "Fenster {i}");
        assert_eq!(
            panes[i].camera.projection,
            planora_render::Projection::Orthographic,
            "Fenster {i}"
        );
    }
    assert_eq!(panes[3].camera, before, "rechts unten die vorige Kamera");
    assert_eq!(panes[3].mode, CameraMode::Perspective);
    assert!(panes.iter().all(|p| p.style == VisualStyle::Wireframe));
    // Die Einzelansicht ist gemerkt (für „Ansichten zurücksetzen“).
    assert_eq!(s.panes().single_view().map(|p| p.camera), Some(before));
}

#[test]
fn join_keeps_active_pane() {
    let (mut s, mut r) = split_model();
    // Klick ins Leere von Fenster 1 macht es aktiv.
    let at = pane_rect(&s, 1).min + egui::vec2(20.0, 20.0);
    r.click(&mut s, at);
    assert_eq!(s.panes().active_index(), 1);
    let cam = pane_cam(&s, 1);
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
    assert_eq!(s.panes().active_index(), 3);
    // Mitte des Quaders im Fenster links unten (Index 2, Rechts).
    let rect = pane_rect(&s, 2);
    let at = rect.center();
    r.click(&mut s, at);
    assert_eq!(s.panes().active_index(), 2);
    let (cursor, view) = local(rect, at);
    let Some(PlaneClick::View(expected)) = s.select_click_at_in(&pane_cam(&s, 2), cursor, view)
    else {
        panic!("Fenster 2 sieht den Quader");
    };
    assert_eq!(expected, face_with_normal(&s, back_axis(&s, 2)));
    assert_eq!(s.selection.primary(), Some(expected));
}

#[test]
fn hover_in_inactive_pane_uses_its_camera() {
    let (mut s, mut r) = split_model();
    let at = pane_rect(&s, 0).center();
    // Fenster 3 (aktiv) sieht an dieser Stelle nichts: Sie liegt außerhalb seines Rechtecks.
    let (cursor3, view3) = local(pane_rect(&s, 3), at);
    assert_eq!(s.pick_with(cursor3, view3, PickFilter::SELECT), None);
    r.frame(&mut s, vec![Event::PointerMoved(at)]);
    r.frame(&mut s, vec![]);
    assert_eq!(s.panes().active_index(), 3, "Hover macht nicht aktiv");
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
    let cube = viewport::cube_rect(pane_rect(&s, 1));
    r.click_with(&mut s, cube.center(), PointerButton::Secondary);
    assert_eq!(s.panes().active_index(), 1, "Rechtsklick macht aktiv");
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
            CameraMode::Perspective,
            CameraMode::Orthographic,
            CameraMode::PerspectiveOrthoFaces,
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
    s.panes_mut().panes_mut()[1]
        .camera
        .frame_bounds(glam::Vec3::splat(-30.0), glam::Vec3::splat(40.0));
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    f.publish_grip(&mut s);
    r.settle(&mut s);
    // Griffpunkt im Fenster 1 (Vorne: der Pfeil steht senkrecht im Bild).
    let rect = pane_rect(&s, 1);
    s.activate_pane(1);
    let from = grip_point(&s, rect, 0).expect("Griff im Fenster 1");
    let to = world_for(&s, rect, 0, from, 12.0).expect("Ziel im Bild");
    s.activate_pane(3);
    assert!(
        rect.contains(from) && rect.contains(to),
        "{from:?} {to:?} in {rect:?}"
    );
    // Fenster 3 aktiv: Der Druck macht 1 aktiv, greift aber keinen Griff.
    r.drag(&mut s, from, to, |_| {});
    assert_eq!(s.panes().active_index(), 1);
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
    tab.state.activate_pane(1);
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
        vec![pane_rect(&s, 3)]
    );
}
