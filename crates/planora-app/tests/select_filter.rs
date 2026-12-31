//! TP 8 Task 3: Auswahlfilter, Priorität, Strg/Umschalt-Klick und Hover der 3D-Ansicht
//! (Spec §4, §5.2, §5.4, §5.5). Ohne Fenster, 1920×1080.

use egui::{Event, Modifiers, PointerButton, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::plane_dialog::PlaneClick;
use planora_app::select_filter::{Priority, SelectFilter, SelectTool, SelectionTools};
use planora_app::state::AppState;
use planora_app::viewport;
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);
const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};

/// Zwei getrennte Quader (Kante 20) nebeneinander, Kamera schräg von oben.
fn scene() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let x = s.bodies[1].bounds.0.x;
    s.move_body(1, DVec3::new(40.0 - x, 0.0, 0.0)).unwrap();
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        Vec3::new(30.0, 10.0, 10.0),
        260.0,
        OrbitCamera::DEFAULT_YAW,
        1.2,
    );
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s
}

fn screen(s: &AppState, p: Vec3) -> Vec2 {
    s.camera().project(p, VIEW).unwrap()
}

fn hit(s: &AppState, at: Vec2) -> Option<Pick> {
    match s.select_click_at(at, VIEW) {
        Some(PlaneClick::View(p)) => Some(p),
        _ => None,
    }
}

/// Mitte der oberen Fläche von Körper `b` (Körper 0: x 0..20, Körper 1: x 40..60).
fn top_of(s: &AppState, b: usize) -> Vec2 {
    screen(s, Vec3::new(10.0 + 40.0 * b as f32, 10.0, 20.0))
}

#[test]
fn priority_body_turns_face_hit_into_body() {
    let mut s = scene();
    let at = top_of(&s, 0);
    assert!(matches!(hit(&s, at), Some(Pick::Face(_))), "ohne Priorität");
    s.tools.set_priority(Some(Priority::Body));
    assert_eq!(hit(&s, at), Some(Pick::Body(0)));
}

#[test]
fn priority_edge_ignores_faces() {
    let mut s = scene();
    s.tools.set_priority(Some(Priority::Edge));
    assert_eq!(hit(&s, top_of(&s, 0)), None, "mitten auf der Fläche");
    let on_edge = screen(&s, Vec3::new(10.0, 0.0, 20.0));
    assert!(matches!(hit(&s, on_edge), Some(Pick::Edge(_))), "auf Kante");
}

#[test]
fn priority_face_ignores_edges() {
    let mut s = scene();
    s.tools.set_priority(Some(Priority::Face));
    let on_edge = screen(&s, Vec3::new(10.0, 0.0, 20.0));
    assert!(matches!(hit(&s, on_edge), Some(Pick::Face(_))));
}

#[test]
fn priority_off_restores_previous_filters_not_manual_edits() {
    let mut t = SelectionTools::default();
    t.filter.canvas = false;
    t.filter.sketch_points = false;
    let before = t.filter;
    t.set_priority(Some(Priority::Face));
    assert!(t.filter.body_faces && !t.filter.bodies && !t.filter.body_edges);
    // Von Hand dazwischen: gehen beim Aufheben verloren.
    t.filter.body_vertices = true;
    t.filter.canvas = true;
    // Andere Priorität behält die Filter von vor der ersten.
    t.set_priority(Some(Priority::Edge));
    assert!(t.filter.body_edges && !t.filter.body_faces);
    assert_eq!(t.saved, Some(before));
    // Dieselbe erneut hebt auf.
    t.set_priority(Some(Priority::Edge));
    assert_eq!(t.priority, None);
    assert_eq!(t.filter, before);
    assert_eq!(t.saved, None);
    // `None` ohne Priorität ändert nichts.
    t.set_priority(None);
    assert_eq!(t.filter, before);
}

#[test]
fn defaults_and_all_on() {
    let t = SelectionTools::default();
    assert_eq!(t.tool, SelectTool::Window);
    assert!(!t.filter.through && t.filter.bodies && t.filter.construction);
    let mut f = SelectFilter {
        through: true,
        bodies: false,
        sketch_curves: false,
        ..SelectFilter::default()
    };
    f.all_on();
    assert!(f.through, "Durch alles wählen bleibt");
    assert!(f.bodies && f.sketch_curves);
}

#[test]
fn vertices_selectable_with_filter() {
    let mut s = scene();
    let corner = screen(&s, Vec3::new(20.0, 0.0, 20.0));
    let near = corner + Vec2::new(3.0, 0.0);
    assert!(matches!(hit(&s, near), Some(Pick::Vertex { .. })));
    s.tools.filter.body_vertices = false;
    assert!(!matches!(hit(&s, near), Some(Pick::Vertex { .. })));
}

#[test]
fn filtered_out_faces_still_occlude() {
    let plain = scene();
    let mut only_edges = scene();
    only_edges.tools.set_priority(Some(Priority::Edge));
    // Untere Kanten: Trifft die normale Auswahl dort eine Fläche statt der Kante, liegt die
    // Kante verdeckt. Mit nur Kanten darf sie dann nicht wählbar sein, obwohl Flächen aus sind.
    let mids = [
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(10.0, 20.0, 0.0),
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(20.0, 10.0, 0.0),
    ];
    let mut hidden = 0;
    for m in mids {
        let at = screen(&plain, m);
        if matches!(hit(&plain, at), Some(Pick::Face(_))) {
            hidden += 1;
            assert_eq!(hit(&only_edges, at), None, "verdeckte Kante bei {m:?}");
        }
    }
    assert!(hidden >= 1, "mindestens eine untere Kante liegt verdeckt");
}

// ---- Klick durch die Ansicht ------------------------------------------------------------

struct View {
    ctx: egui::Context,
    time: f64,
}

impl View {
    fn new() -> View {
        let ctx = egui::Context::default();
        ctx.set_fonts(planora_app::fonts::definitions());
        View { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| viewport::show_in(ui, s, None));
        out.drop_without_applying_deltas();
    }

    fn click(&mut self, s: &mut AppState, at: Vec2, modifiers: Modifiers) {
        let p = pos2(at.x, at.y);
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        for e in [
            vec![Event::PointerMoved(p)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ] {
            self.frame(s, e);
        }
    }
}

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    command: true,
    ..Modifiers::NONE
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};

#[test]
fn shift_click_adds_ctrl_click_toggles() {
    let mut s = scene();
    let mut v = View::new();
    let a = top_of(&s, 0);
    let b = top_of(&s, 1);
    v.click(&mut s, a, Modifiers::NONE);
    let fa = s.primary_pick().expect("Fläche A");
    assert!(matches!(fa, Pick::Face(_)));
    // Umschalt fügt hinzu, auch ein zweites Mal ohne Wirkung (entfernt nie).
    v.click(&mut s, b, SHIFT);
    assert_eq!(s.selection.len(), 2);
    v.click(&mut s, b, SHIFT);
    assert_eq!(s.selection.len(), 2, "Umschalt entfernt nie");
    // Strg schaltet das getroffene Element um: nur die Fläche, nicht der Körper.
    v.click(&mut s, b, CTRL);
    assert_eq!(s.selection.items(), &[fa]);
    v.click(&mut s, b, CTRL);
    assert_eq!(s.selection.len(), 2);
    // Klick ins Leere mit Strg lässt die Auswahl stehen, ohne löscht sie.
    let empty = Vec2::new(60.0, 60.0);
    v.click(&mut s, empty, CTRL);
    assert_eq!(s.selection.len(), 2);
    v.click(&mut s, empty, Modifiers::NONE);
    assert!(s.selection.is_empty());
}

#[test]
fn hover_follows_user_filter() {
    let mut s = scene();
    let mut v = View::new();
    s.tools.set_priority(Some(Priority::Edge));
    let at = top_of(&s, 0);
    v.frame(&mut s, vec![Event::PointerMoved(pos2(at.x, at.y))]);
    assert_eq!(s.hover, None, "Fläche ist ausgefiltert");
    s.tools.set_priority(Some(Priority::Face));
    v.frame(&mut s, vec![Event::PointerMoved(pos2(at.x + 1.0, at.y))]);
    assert!(matches!(s.hover, Some(Pick::Face(_))));
}

#[test]
fn tools_are_shared_across_tabs() {
    use planora_app::workspace::Workspace;
    use planora_project::config::Config;
    let mut w = Workspace::new(None, Config::default());
    w.new_tab();
    let mut t = w.tabs[0].state.tools.clone();
    t.set_priority(Some(Priority::Body));
    w.tabs[0].state.set_tools(t.clone());
    w.sync_selection_tools();
    assert_eq!(w.tabs[1].state.tools, t);
    assert_eq!(w.tabs[0].state.tools, t);
}

#[test]
fn shift_and_ctrl_click_on_origin_plane() {
    use planora_app::state::StandardPlane;
    let mut s = scene();
    // Platz für die Grundebene (2,5…20 in x und y).
    s.move_body(0, DVec3::new(0.0, -40.0, 0.0)).unwrap();
    s.set_origin_plane_shown(StandardPlane::XY, true);
    let mut v = View::new();
    let plane_at = screen(&s, Vec3::new(11.0, 11.0, 0.0));
    assert!(
        matches!(
            s.select_click_at(plane_at, VIEW),
            Some(PlaneClick::Standard(StandardPlane::XY))
        ),
        "Grundebene getroffen"
    );
    let face = top_of(&s, 1);
    v.click(&mut s, face, Modifiers::NONE);
    let f = s.primary_pick().unwrap();
    v.click(&mut s, plane_at, SHIFT);
    assert_eq!(s.selection.len(), 2, "Umschalt fügt hinzu");
    assert!(s.selection.contains(&Pick::OriginPlane(StandardPlane::XY)));
    v.click(&mut s, plane_at, CTRL);
    assert_eq!(s.selection.items(), &[f], "Strg schaltet heraus");
    v.click(&mut s, plane_at, Modifiers::NONE);
    assert_eq!(
        s.selection.items(),
        &[Pick::OriginPlane(StandardPlane::XY)],
        "ohne Taste ersetzt"
    );
}
