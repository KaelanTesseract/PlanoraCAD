//! TP 7 E2, Task 5: Konstruktionspunkte in Ansicht, Auswahl und Baum: Symbol (Kreis mit
//! Mittelpunkt in Bildschirmgröße), Treffer wie bei Ecken (8 px), Filter „Konstruktionsgeometrie“,
//! Fensterwahl, Baumzeile mit Auge, Umbenennen, Löschen als ein Schritt, Symbol und Eigenschaften.
//! 1920×1080, ohne Fenster.

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::icons::FeatureIcon;
use planora_app::select_filter::SelectFilter;
use planora_app::selection::SelectMode;
use planora_app::state::{AppState, PickFilter, StandardPlane};
use planora_app::testing::point_strokes;
use planora_app::window_select::{self, Region};
use planora_app::workspace::Workspace;
use planora_app::{browser, fonts, properties, theme};
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{FeatureId, FeatureKind, Formulas};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{OrbitCamera, Pick};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

fn ws() -> Workspace {
    let root = common::temp_root("planora-point-state");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn look_from_above(s: &mut AppState) {
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(Vec3::ZERO, 120.0, OrbitCamera::DEFAULT_YAW, 1.2);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn screen(s: &AppState, p: Vec3) -> Vec2 {
    s.camera().project(p, VIEW).unwrap()
}

fn undo_len(w: &Workspace) -> usize {
    w.active_tab().history().undo_len()
}

/// Konstruktionspunkt im Ursprung (drei Grundebenen).
fn origin_point(s: &mut AppState) -> FeatureId {
    s.add_feature_with(
        None,
        FeatureKind::Point(PointFeature {
            def: PointDef::ThreePlanes([
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::YZ),
                PlaneBase::Standard(StandardPlane::XZ),
            ]),
        }),
        Formulas::new(),
    )
    .unwrap()
}

#[test]
fn point_markers_skip_hidden_suppressed_and_edited_points() {
    let mut s = AppState::new();
    let id = origin_point(&mut s);
    assert_eq!(s.document.feature(id).unwrap().name, "Punkt 1");
    s.selected_feature = None;
    let m = s.point_markers();
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].0, m[0].1, m[0].2), (id, DVec3::ZERO, false));
    // Wird er im Fenster bearbeitet, fehlt der alte Punkt in der Ansicht.
    s.construct_editing = Some(id);
    assert!(s.point_markers().is_empty());
    s.construct_editing = None;
    // Ausgeblendet.
    s.set_feature_hidden(id, true);
    assert!(s.point_markers().is_empty());
    s.set_feature_hidden(id, false);
    assert_eq!(s.point_markers().len(), 1);
    // Unterdrückt.
    s.document.set_suppressed(id, true).unwrap();
    assert!(s.point_markers().is_empty());
    s.document.set_suppressed(id, false).unwrap();
    assert_eq!(s.point_markers().len(), 1);
    // Zurückgerollt (Marker vor dem Punkt).
    s.document.set_marker(0).unwrap();
    assert!(s.point_markers().is_empty());
}

#[test]
fn point_is_picked_near_its_symbol_and_only_with_the_filter() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let id = origin_point(&mut s);
    s.selected_feature = None;
    let at = screen(&s, Vec3::ZERO);
    assert_eq!(s.pick(at, VIEW), Some(Pick::Point(id)));
    // Wie bei Ecken: bis 8 px.
    assert_eq!(
        s.pick_with(at + Vec2::new(7.0, 0.0), VIEW, PickFilter::SELECT),
        Some(Pick::Point(id))
    );
    assert_ne!(
        s.pick_with(at + Vec2::new(12.0, 0.0), VIEW, PickFilter::SELECT),
        Some(Pick::Point(id))
    );
    // Ohne den Filter (Messen, Geometrie, Punktwahl) zählt er nicht.
    for f in [
        PickFilter::MEASURE,
        PickFilter::GEOMETRY,
        PickFilter::POINTS,
    ] {
        assert_ne!(s.pick_with(at, VIEW, f), Some(Pick::Point(id)), "{f:?}");
    }
    // „3D-Geometrie einbeziehen“ trifft ihn (TP 7 E2, Task 7).
    assert_eq!(
        s.pick_with(at, VIEW, PickFilter::INCLUDE),
        Some(Pick::Point(id))
    );
    // Ausgeblendet: nicht mehr anklickbar, Auswahl und Hover entfallen.
    s.set_selection(Some(Pick::Point(id)));
    s.set_hover(Some(Pick::Point(id)));
    s.set_feature_hidden(id, true);
    assert_eq!(s.pick(at, VIEW), None);
    assert_eq!(s.primary_pick(), None);
    assert_eq!(s.hover, None);
    s.set_feature_hidden(id, false);
    assert_eq!(s.pick(at, VIEW), Some(Pick::Point(id)));
}

#[test]
fn a_point_behind_a_body_is_not_picked() {
    let build = |with_box: bool| {
        let mut s = AppState::new();
        if with_box {
            s.create_box(DVec3::splat(10.0)).unwrap();
        }
        look_from_above(&mut s);
        let at = screen(&s, Vec3::new(5.0, 5.0, 10.0));
        let ndc = Vec2::new(2.0 * at.x / VIEW.x - 1.0, 1.0 - 2.0 * at.y / VIEW.y);
        let (o, d) = s.camera().ray(ndc);
        let t = (-5.0 - o.z) / d.z;
        let (x0, y0) = (f64::from(o.x + d.x * t), f64::from(o.y + d.y * t));
        let mut plane = |base, distance| {
            let p = s
                .add_plane(PlaneDef::Offset {
                    base: PlaneBase::Standard(base),
                    distance,
                    to: None,
                })
                .unwrap();
            s.set_feature_hidden(p, true);
            PlaneBase::Plane(p)
        };
        let planes = [
            plane(StandardPlane::XY, -5.0),
            plane(StandardPlane::YZ, x0),
            plane(StandardPlane::XZ, -y0),
        ];
        let id = s
            .add_feature_with(
                None,
                FeatureKind::Point(PointFeature {
                    def: PointDef::ThreePlanes(planes),
                }),
                Formulas::new(),
            )
            .unwrap();
        let (_, p, _) = s.point_markers()[0];
        assert!(
            (p.x - x0).abs() < 1e-3 && (p.y - y0).abs() < 1e-3 && (p.z + 5.0).abs() < 1e-6,
            "{p:?} {x0} {y0}"
        );
        (s, id, at)
    };
    let (s, id, at) = build(false);
    assert_eq!(s.pick(at, VIEW), Some(Pick::Point(id)));
    let (s, id, at) = build(true);
    assert_ne!(s.pick(at, VIEW), Some(Pick::Point(id)));
    assert!(matches!(s.pick(at, VIEW), Some(Pick::Face(_))));
}

#[test]
fn the_symbol_is_drawn_and_highlighted_when_selected() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let id = origin_point(&mut s);
    s.selected_feature = None;
    let normal = point_strokes(&s, SCREEN);
    assert!(!normal.is_empty());
    // Bildschirmgröße: nichts ragt weiter als etwa 9 px vom Punkt.
    let c = screen(&s, Vec3::ZERO);
    for v in &normal {
        let px = Vec2::new(
            (v.ndc[0] + 1.0) * 0.5 * VIEW.x,
            (1.0 - v.ndc[1]) * 0.5 * VIEW.y,
        );
        assert!((px - c).length() < 9.0, "{px:?} {c:?}");
    }
    let colors = |v: &[planora_render::StrokeVertex]| v.iter().map(|v| v.color).collect::<Vec<_>>();
    s.set_selection(Some(Pick::Point(id)));
    assert_eq!(s.selected_feature, Some(id));
    assert_eq!(s.selected_body, None);
    assert_ne!(colors(&normal), colors(&point_strokes(&s, SCREEN)));
    // Auswahl aufheben, nur Hover: ebenfalls hervorgehoben.
    s.set_selection(None);
    s.selected_feature = None;
    assert_eq!(colors(&normal), colors(&point_strokes(&s, SCREEN)));
    s.set_hover(Some(Pick::Point(id)));
    assert_ne!(colors(&normal), colors(&point_strokes(&s, SCREEN)));
    s.set_hover(None);
    s.set_feature_hidden(id, true);
    assert!(point_strokes(&s, SCREEN).is_empty());
}

#[test]
fn selection_filter_and_window_select_take_points() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let id = origin_point(&mut s);
    s.selected_feature = None;
    // Filter „Konstruktionsgeometrie“ steuert die Punkte.
    assert!(SelectFilter::default().to_pick_filter().points);
    let off = SelectFilter {
        construction: false,
        ..SelectFilter::default()
    };
    assert!(!off.to_pick_filter().points);
    const { assert!(PickFilter::SELECT.points) };
    const { assert!(PickFilter::INCLUDE.points) };
    for f in [
        PickFilter::GEOMETRY,
        PickFilter::POINTS,
        PickFilter::EDGES,
        PickFilter::MEASURE,
    ] {
        assert!(!f.points, "{f:?}");
    }
    // Fenster um den Punkt.
    let c = screen(&s, Vec3::ZERO);
    let region = Region::Rect {
        a: c - Vec2::splat(30.0),
        b: c + Vec2::splat(30.0),
    };
    let got = window_select::find(&s, s.camera(), VIEW, &region, &SelectFilter::default());
    assert!(got.contains(&Pick::Point(id)), "{got:?}");
    assert!(!window_select::find(&s, s.camera(), VIEW, &region, &off).contains(&Pick::Point(id)));
    // Daneben: nichts.
    let far = Region::Rect {
        a: c + Vec2::new(100.0, 100.0),
        b: c + Vec2::new(160.0, 160.0),
    };
    assert!(
        !window_select::find(&s, s.camera(), VIEW, &far, &SelectFilter::default())
            .contains(&Pick::Point(id))
    );
    // Die Auswahlliste nimmt den Punkt auf.
    s.apply_selection(&got, SelectMode::Replace);
    assert!(s.selection.contains(&Pick::Point(id)));
    assert_eq!(s.selected_feature, Some(id));
}

/// Baum mit Augen, wie in `axis_state.rs`.
struct Tree {
    ctx: egui::Context,
    time: f64,
}

impl Tree {
    fn new() -> Tree {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Tree { ctx, time: 0.0 }
    }

    fn frame(&mut self, s: &mut AppState, events: Vec<Event>) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| browser::show(ui, s));
        out.drop_without_applying_deltas();
    }

    fn settle(&mut self, s: &mut AppState) {
        self.frame(s, vec![]);
        self.frame(s, vec![]);
    }

    fn click(&mut self, s: &mut AppState, p: Pos2) {
        let button = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for events in [
            vec![Event::PointerMoved(p)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ] {
            self.frame(s, events);
        }
    }

    fn eye(&self, name: &str) -> Option<Rect> {
        browser::eye_rects(&self.ctx)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| r)
    }
}

#[test]
fn point_shows_in_the_construction_folder_and_hides_with_the_eye() {
    let mut s = AppState::new();
    look_from_above(&mut s);
    let mut t = Tree::new();
    t.settle(&mut s);
    assert!(t.eye("Punkt 1").is_none(), "ohne Punkt kein Ordner");
    let id = origin_point(&mut s);
    t.settle(&mut s);
    let eye = t.eye("Punkt 1").expect("Zeile im Ordner „Konstruktion“");
    assert!(!s.is_feature_hidden(id));
    t.click(&mut s, eye.center());
    assert!(s.is_feature_hidden(id));
    assert!(point_strokes(&s, SCREEN).is_empty());
    t.settle(&mut s);
    let eye = t.eye("Punkt 1").unwrap();
    t.click(&mut s, eye.center());
    assert!(!s.is_feature_hidden(id));
    assert!(!point_strokes(&s, SCREEN).is_empty());
    // Ein Klick auf die Zeile wählt den Punkt im Baum: Symbol hervorgehoben.
    let row = browser::row_rects(&t.ctx)
        .into_iter()
        .find(|(n, _)| n == "Punkt 1")
        .expect("Zeile")
        .1;
    t.click(&mut s, row.center());
    assert_eq!(s.selected_feature, Some(id));
    assert!(s.point_markers()[0].2);
    // Taste V schaltet den gewählten Punkt um.
    assert!(s.toggle_selected_visibility());
    assert!(s.is_feature_hidden(id));
}

#[test]
fn rename_and_delete_are_one_step_each() {
    let mut w = ws();
    w.observe_history(false);
    let before = undo_len(&w);
    let id = origin_point(&mut w.active_tab_mut().state);
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 1);
    w.active_tab_mut()
        .state
        .rename_feature(id, "Mitte")
        .unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 2);
    assert_eq!(
        w.active_tab().state.document.feature(id).unwrap().name,
        "Mitte"
    );
    w.active_tab_mut().state.delete_feature(id).unwrap();
    w.observe_history(false);
    assert_eq!(undo_len(&w), before + 3);
    assert!(w.active_tab().state.document.feature(id).is_none());
    assert!(w.active_tab().state.point_markers().is_empty());
    w.active_tab_mut().undo().unwrap();
    assert!(w.active_tab().state.document.feature(id).is_some());
    assert_eq!(w.active_tab().state.point_markers().len(), 1);
}

#[test]
fn the_point_has_its_own_icon_and_properties_show_method_and_inputs() {
    let mut s = AppState::new();
    let id = origin_point(&mut s);
    let kind = s.document.feature(id).unwrap().kind.clone();
    assert_eq!(FeatureIcon::of(&kind), FeatureIcon::Point);
    assert_ne!(FeatureIcon::Point, FeatureIcon::Axis);
    let rows = properties::parameter_rows(&s, &kind);
    assert_eq!(rows[0].0, tr!("props-point-command"));
    assert_eq!(rows[0].1, tr!("point-cmd-three-planes"));
    // Drei Ebenen als Eingaben, alle mit Namen.
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|(k, v)| !k.is_empty() && !v.is_empty()));
    // Punkt an einem Konstruktionspunkt: Eingabe ist der Name des Punkts.
    let at = s
        .add_feature_with(
            None,
            FeatureKind::Point(PointFeature {
                def: PointDef::AtPoint(PointRef::Construction(id)),
            }),
            Formulas::new(),
        )
        .unwrap();
    let kind = s.document.feature(at).unwrap().kind.clone();
    let rows = properties::parameter_rows(&s, &kind);
    assert_eq!(rows[0].1, tr!("point-cmd-at-point"));
    assert_eq!(rows[1].1, "Punkt 1");
}

/// Konstruktionspunkt bei `p` als Schnitt dreier ausgeblendeter Versatzebenen der Grundebenen.
fn point_at(s: &mut AppState, p: DVec3) -> FeatureId {
    let mut plane = |base, distance| {
        let id = s
            .add_plane(PlaneDef::Offset {
                base: PlaneBase::Standard(base),
                distance,
                to: None,
            })
            .unwrap();
        s.set_feature_hidden(id, true);
        PlaneBase::Plane(id)
    };
    // Die Versatzrichtung der XZ-Ebene zeigt nach −y.
    let planes = [
        plane(StandardPlane::XY, p.z),
        plane(StandardPlane::YZ, p.x),
        plane(StandardPlane::XZ, -p.y),
    ];
    let id = s
        .add_feature_with(
            None,
            FeatureKind::Point(PointFeature {
                def: PointDef::ThreePlanes(planes),
            }),
            Formulas::new(),
        )
        .unwrap();
    let at = s.document.point_pos(id).unwrap();
    assert!((at - p).length() < 1e-9, "{at:?} {p:?}");
    id
}

/// Handtest 2026-12-21, Befund 1: Ein Konstruktionspunkt auf einer Körperecke ist wählbar; der
/// Eckpunkt an derselben Stelle verdrängt ihn nicht (in der normalen Auswahl mit dem
/// voreingestellten Filter und in Punktfeldern mit Ecken und Punkten).
#[test]
fn a_point_on_a_body_corner_wins_over_the_corner() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    look_from_above(&mut s);
    let id = point_at(&mut s, DVec3::splat(10.0));
    let at = screen(&s, Vec3::splat(10.0));
    let corners_and_points = PickFilter {
        vertices: true,
        ..PickFilter::SELECT
    };
    assert_eq!(
        s.pick_with(at, VIEW, corners_and_points),
        Some(Pick::Point(id))
    );
    assert_eq!(
        s.select_click_at(at, VIEW),
        Some(planora_app::plane_dialog::PlaneClick::View(Pick::Point(id)))
    );
    // Ohne den Punkt (ausgeblendet) bleibt es die Ecke.
    s.set_feature_hidden(id, true);
    assert!(matches!(
        s.pick_with(at, VIEW, corners_and_points),
        Some(Pick::Vertex { .. })
    ));
}

/// Handtest 2026-12-21, Befund 2: Das Symbol eines Punkts auf einer schräg gesehenen Fläche
/// liegt ganz vor dieser Fläche (vorher verdeckte sie den halben Kreis); ein Punkt hinter einem
/// Körper zeichnet gar nichts.
#[test]
fn the_symbol_of_a_point_on_a_slanted_face_is_not_hidden_by_it() {
    slanted_symbol(false);
}

/// Dasselbe mit der orthogonalen Kamera (TP 8 E2): dort zählt der eigene Tiefenversatz.
#[test]
fn the_symbol_of_a_point_on_a_slanted_face_is_not_hidden_by_it_ortho() {
    slanted_symbol(true);
}

fn slanted_symbol(ortho: bool) {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(10.0)).unwrap();
    look_from_above(&mut s);
    // Flacher Blick auf die Deckfläche z = 10 (etwa 80° zur Flächennormale).
    s.camera_mut().set_pitch(0.18);
    if ortho {
        common::make_ortho(s.camera_mut(), false);
    }
    let id = point_at(&mut s, DVec3::new(5.0, 5.0, 10.0));
    let strokes = point_strokes(&s, SCREEN);
    assert!(!strokes.is_empty());
    let vp = s.camera().view_proj();
    for v in &strokes {
        let (o, d) = s.camera().ray(Vec2::new(v.ndc[0], v.ndc[1]));
        let t = (10.0 - o.z) / d.z;
        let q = o + d * t;
        let c = vp * q.extend(1.0);
        let face = c.z / c.w;
        assert!(v.ndc[2] < face, "{v:?} hinter der Fläche ({face})");
    }
    // Derselbe Punkt unter dem Quader (vom Blick aus hinter ihm): kein Symbol.
    s.set_feature_hidden(id, true);
    s.camera_mut().set_pitch(1.2);
    point_at(&mut s, DVec3::new(5.0, 5.0, -5.0));
    assert!(point_strokes(&s, SCREEN).is_empty());
}
