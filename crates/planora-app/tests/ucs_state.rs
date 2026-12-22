//! TP 7 E3, Task 4: Benutzerkoordinatensysteme in Ansicht, Auswahl und Baum: Dreibein in
//! Bildschirmgröße, eingeblendete Kinder (Ursprung, Achsen, Ebenen) gezeichnet und wählbar wie
//! eigene Konstruktionsgeometrie, Reihenfolge der Treffer, Fensterwahl, Baumzeile mit
//! aufklappbaren Kindern. 1920×1080, ohne Fenster.

mod common;

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::measure_target::{MeasureTarget, to_element};
use planora_app::select_filter::SelectFilter;
use planora_app::selection::SelectMode;
use planora_app::state::{AppState, PickFilter, StandardPlane};
use planora_app::testing::{plane_count, point_strokes, ucs_strokes};
use planora_app::window_select::{self, Region};
use planora_app::workspace::Workspace;
use planora_app::{browser, fonts, theme};
use planora_feature::planes::{PlaneBase, PlaneDef, PointRef, StdAxis};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{
    FeatureId, FeatureKind, Formulas, SectionDef, SketchPlane, SnapRef, UcsFeature, UcsPart,
};
use planora_i18n::tr;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{OrbitCamera, Pick, StrokeVertex};

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

const XY: UcsPart = UcsPart::Plane(StandardPlane::XY);
const X: UcsPart = UcsPart::Axis(StdAxis::X);

fn look(s: &mut AppState, distance: f32, pitch: f32) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() =
        OrbitCamera::from_yaw_pitch(Vec3::ZERO, distance, OrbitCamera::DEFAULT_YAW, pitch);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn screen(s: &AppState, p: Vec3) -> Vec2 {
    s.camera().project(p, VIEW).unwrap()
}

/// BKS am Fangpunkt `at`; danach ist nichts gewählt.
fn ucs_on(s: &mut AppState, at: PointRef) -> FeatureId {
    let id = s
        .add_feature_with(
            None,
            FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(at))),
            Formulas::new(),
        )
        .unwrap();
    s.selected_feature = None;
    id
}

/// BKS im Ursprung, Blick schräg von oben.
fn state_with_ucs() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    look(&mut s, 120.0, 0.6);
    let id = ucs_on(&mut s, PointRef::Origin);
    (s, id)
}

/// Konstruktionspunkt bei `p` als Schnitt dreier ausgeblendeter Versatzebenen.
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
    s.selected_feature = None;
    id
}

/// Bildspitzen der drei Pfeile (X, Y, Z) des BKS `id`.
fn tips(s: &AppState, id: FeatureId) -> [Vec2; 3] {
    let frame = s.document.ucs_frame(id).unwrap();
    s.ucs_arrow_tips(s.camera(), &frame, VIEW)
        .unwrap()
        .map(|p| screen(s, p.as_vec3()))
}

fn rgb(v: &StrokeVertex) -> [u8; 3] {
    [0, 1, 2].map(|k| (v.color[k] * 255.0).round() as u8)
}

fn axis_lines(s: &AppState) -> Vec<StrokeVertex> {
    planora_app::testing::axis_strokes(s, SCREEN)
}

#[test]
fn a_ucs_draws_three_arrows_in_screen_size_and_axis_colours() {
    let (mut s, id) = state_with_ucs();
    let p = theme::palette(s.dark);
    let want = [p.axis_x, p.axis_y, p.axis_z].map(|c| [c.r(), c.g(), c.b()]);
    let size = |s: &AppState| {
        let c = screen(s, Vec3::ZERO);
        let v = ucs_strokes(s, SCREEN);
        assert!(!v.is_empty());
        v.iter()
            .map(|v| {
                let at = Vec2::new(
                    (v.ndc[0] + 1.0) * 0.5 * VIEW.x,
                    (1.0 - v.ndc[1]) * 0.5 * VIEW.y,
                );
                (at - c).length()
            })
            .fold(0.0f32, f32::max)
    };
    let mut colours: Vec<[u8; 3]> = Vec::new();
    for v in ucs_strokes(&s, SCREEN) {
        if !colours.contains(&rgb(&v)) {
            colours.push(rgb(&v));
        }
    }
    assert_eq!(colours, want);
    // Bildschirmgröße: näher heran bleibt das Dreibein gleich groß.
    let far = size(&s);
    look(&mut s, 30.0, 0.6);
    let near = size(&s);
    assert!((far - near).abs() < 4.0, "{far} {near}");
    assert!((40.0..90.0).contains(&far), "{far}");
    // Die Kinder zeichnet ein neues BKS nicht.
    assert_eq!(plane_count(&s, SCREEN), 0);
    assert!(axis_lines(&s).is_empty() && point_strokes(&s, SCREEN).is_empty());
    // Gewählt und unter dem Zeiger: wie andere Konstruktionsgeometrie hervorgehoben.
    let lit = theme::sketch_colors(s.dark).axis_line_active;
    let lit = [lit.r(), lit.g(), lit.b()];
    s.set_selection(Some(Pick::Ucs(id)));
    assert_eq!(s.selected_feature, Some(id));
    assert!(ucs_strokes(&s, SCREEN).iter().all(|v| rgb(v) == lit));
    s.set_selection(None);
    s.selected_feature = None;
    s.set_hover(Some(Pick::Ucs(id)));
    assert!(ucs_strokes(&s, SCREEN).iter().all(|v| rgb(v) == lit));
}

#[test]
fn hidden_edited_suppressed_and_rolled_back_ucs_and_its_children_are_gone() {
    let (mut s, id) = state_with_ucs();
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(id, part, true);
    }
    let drawn = |s: &AppState| {
        [
            !ucs_strokes(s, SCREEN).is_empty(),
            !axis_lines(s).is_empty(),
            !point_strokes(s, SCREEN).is_empty(),
            plane_count(s, SCREEN) == 3,
        ]
    };
    let none = |s: &AppState| {
        assert_eq!(drawn(s), [false; 4]);
        assert_eq!(plane_count(s, SCREEN), 0);
        assert_eq!(s.pick(screen(s, Vec3::ZERO), VIEW), None);
        assert_eq!(s.pick(tips(s, id)[0], VIEW), None);
    };
    assert_eq!(drawn(&s), [true; 4]);
    // Auge des BKS: alles weg, die Augen der Kinder bleiben an.
    s.set_feature_hidden(id, true);
    none(&s);
    assert!(UcsPart::ALL.iter().all(|p| s.is_ucs_part_shown(id, *p)));
    s.set_feature_hidden(id, false);
    assert_eq!(drawn(&s), [true; 4]);
    // Ordner „Konstruktion“.
    s.toggle_folder_hidden(browser::Folder::Construction);
    none(&s);
    s.toggle_folder_hidden(browser::Folder::Construction);
    // Im Fenster bearbeitet.
    s.construct_editing = Some(id);
    none(&s);
    s.construct_editing = None;
    // Unterdrückt und zurückgerollt.
    s.document.set_suppressed(id, true).unwrap();
    assert_eq!(drawn(&s), [false; 4]);
    s.document.set_suppressed(id, false).unwrap();
    assert_eq!(drawn(&s), [true; 4]);
    s.document.set_marker(0).unwrap();
    assert_eq!(drawn(&s), [false; 4]);
}

#[test]
fn a_shown_child_is_drawn_like_construction_geometry_and_can_be_picked() {
    let (mut s, id) = state_with_ucs();
    let o = Vec3::ZERO;
    // Ebene: Rechteck mittig auf dem Ursprung; wählbar neben dem Dreibein.
    s.set_ucs_part_shown(id, XY, true);
    assert_eq!(plane_count(&s, SCREEN), 1);
    let rects = s.ucs_plane_rects();
    assert_eq!(rects.len(), 1);
    assert_eq!((rects[0].0, rects[0].1), (id, StandardPlane::XY));
    assert_eq!(rects[0].2.frame.origin, DVec3::ZERO);
    let on_plane = screen(&s, Vec3::new(-15.0, -15.0, 0.0));
    let plane = Pick::UcsPart(id, XY);
    assert_eq!(s.pick(on_plane, VIEW), Some(plane));
    assert_eq!(s.pick_with(on_plane, VIEW, PickFilter::GEOMETRY), None);
    s.set_selection(Some(plane));
    // Ein Kind ist nicht das BKS: Löschen darf nicht das Feature treffen.
    assert_eq!((s.selected_feature, s.selected_body), (None, None));
    s.set_ucs_part_shown(id, XY, false);
    assert_eq!(s.pick(on_plane, VIEW), None);
    // Achse: mittig auf dem Ursprung; jenseits der Pfeilspitze trifft der Klick die Achse.
    s.set_selection(None);
    s.set_ucs_part_shown(id, X, true);
    assert!(!axis_lines(&s).is_empty());
    let (_, _, a, b) = s.ucs_axis_segments()[0];
    assert!((a + b).length() < 1e-9 && (b - a).normalize().distance(DVec3::X) < 1e-9);
    let on_axis = screen(&s, Vec3::new(-20.0, 0.0, 0.0));
    assert_eq!(s.pick(on_axis, VIEW), Some(Pick::UcsPart(id, X)));
    let only_axes = PickFilter {
        ucs: false,
        ucs_axes: false,
        ..PickFilter::SELECT
    };
    assert_eq!(s.pick(tips(&s, id)[0], VIEW), Some(Pick::Ucs(id)));
    assert_eq!(
        s.pick_with(tips(&s, id)[0], VIEW, only_axes),
        Some(Pick::UcsPart(id, X))
    );
    s.set_ucs_part_shown(id, X, false);
    // Ursprung: Symbol wie ein Konstruktionspunkt, vor dem Dreibein wählbar.
    assert_eq!(s.pick(screen(&s, o), VIEW), Some(Pick::Ucs(id)));
    s.set_ucs_part_shown(id, UcsPart::Origin, true);
    assert!(!point_strokes(&s, SCREEN).is_empty());
    assert_eq!(
        s.pick(screen(&s, o), VIEW),
        Some(Pick::UcsPart(id, UcsPart::Origin))
    );
    // Hervorhebung unter dem Zeiger.
    let plain = point_strokes(&s, SCREEN)[0].color;
    s.set_hover(Some(Pick::UcsPart(id, UcsPart::Origin)));
    assert_ne!(point_strokes(&s, SCREEN)[0].color, plain);
}

#[test]
fn the_child_planes_follow_a_turned_ucs_away_from_the_origin() {
    let mut s = AppState::new();
    look(&mut s, 200.0, 0.6);
    let p = point_at(&mut s, DVec3::new(12.0, -7.0, 5.0));
    let mut uf = UcsFeature::new(SnapRef::Point(PointRef::Construction(p)));
    uf.angles = [0.0, 0.0, 90.0];
    let id = s
        .add_feature_with(None, FeatureKind::Ucs(uf), Formulas::new())
        .unwrap();
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(id, part, true);
    }
    let o = DVec3::new(12.0, -7.0, 5.0);
    for (_, plane, r) in s.ucs_plane_rects() {
        // Mitte ist der Ursprung des BKS, nicht der Fußpunkt des Welt-Ursprungs.
        assert!(r.frame.origin.distance(o) < 1e-9, "{plane:?}");
    }
    let (_, axis, a, b) = s.ucs_axis_segments()[0];
    assert_eq!(axis, StdAxis::X);
    assert!(((a + b) * 0.5).distance(o) < 1e-9);
    assert!((b - a).normalize().distance(DVec3::Y) < 1e-9);
}

#[test]
fn arrows_pick_the_ucs_and_the_order_at_one_spot_is_point_origin_vertex_triad() {
    let (s, id) = state_with_ucs();
    for t in tips(&s, id) {
        let c = screen(&s, Vec3::ZERO);
        assert_eq!(s.pick(c.lerp(t, 0.7), VIEW), Some(Pick::Ucs(id)));
        assert_ne!(s.pick(c.lerp(t, 1.4), VIEW), Some(Pick::Ucs(id)));
    }
    assert_ne!(
        s.pick_with(tips(&s, id)[0], VIEW, PickFilter::MEASURE),
        Some(Pick::Ucs(id))
    );
    // Quader mit einer Ecke im BKS: Die Ecke geht dem bloßen Dreibein vor.
    let mut s = AppState::new();
    look(&mut s, 120.0, 0.6);
    s.create_box(DVec3::new(20.0, 20.0, 10.0)).unwrap();
    let corner = DVec3::new(20.0, 20.0, 10.0);
    let point = point_at(&mut s, corner);
    s.set_feature_hidden(point, true);
    let id = ucs_on(&mut s, PointRef::Construction(point));
    // Die Kamera auf die Ecke zu drehen reicht: sie ist die vordere obere.
    let mut seen = false;
    for k in 0..8 {
        s.camera_mut()
            .set_yaw(k as f32 * std::f32::consts::FRAC_PI_4 + 0.2);
        if s.point_unoccluded(s.camera(), corner, VIEW) {
            seen = true;
            break;
        }
    }
    assert!(seen);
    let at = screen(&s, corner.as_vec3());
    let filter = SelectFilter::default().to_pick_filter();
    assert!(filter.vertices && filter.ucs);
    let pick = |s: &AppState| s.pick_with(at, VIEW, filter);
    assert!(
        matches!(pick(&s), Some(Pick::Vertex { .. })),
        "{:?}",
        pick(&s)
    );
    let no_vertices = PickFilter {
        vertices: false,
        ..filter
    };
    assert_eq!(s.pick_with(at, VIEW, no_vertices), Some(Pick::Ucs(id)));
    // Der eingeblendete Ursprung geht der Ecke vor, ein Konstruktionspunkt beiden.
    s.set_ucs_part_shown(id, UcsPart::Origin, true);
    assert_eq!(pick(&s), Some(Pick::UcsPart(id, UcsPart::Origin)));
    s.set_feature_hidden(point, false);
    assert_eq!(pick(&s), Some(Pick::Point(point)));
}

#[test]
fn a_ucs_behind_a_body_is_neither_drawn_nor_picked() {
    let mut s = AppState::new();
    look(&mut s, 120.0, 1.2);
    let id = ucs_on(&mut s, PointRef::Origin);
    assert!(!ucs_strokes(&s, SCREEN).is_empty());
    s.create_box(DVec3::splat(20.0)).unwrap();
    // Von unten verdeckt nichts den Ursprung, von der anderen Ecke her der Quader.
    let mut hidden = 0;
    for k in 0..8 {
        s.camera_mut()
            .set_yaw(k as f32 * std::f32::consts::FRAC_PI_4 + 0.2);
        let free = s.point_unoccluded(s.camera(), DVec3::ZERO, VIEW);
        assert_eq!(!ucs_strokes(&s, SCREEN).is_empty(), free);
        if !free {
            hidden += 1;
            for t in tips(&s, id) {
                assert_ne!(s.pick(t, VIEW), Some(Pick::Ucs(id)));
            }
            assert_ne!(s.pick(screen(&s, Vec3::ZERO), VIEW), Some(Pick::Ucs(id)));
        }
    }
    assert!(hidden > 0);
}

#[test]
fn a_hidden_origin_just_inside_an_outline_is_not_picked_from_beside_it() {
    let mut s = AppState::new();
    look(&mut s, 120.0, 1.2);
    s.create_box(DVec3::splat(20.0)).unwrap();
    // Unter dem Quader von frei nach verdeckt: die erste verdeckte Stelle liegt knapp innerhalb
    // des Umrisses.
    let at = |k: i32| DVec3::new(-60.0 + 0.05 * f64::from(k), 10.0, -30.0);
    assert!(s.point_unoccluded(s.camera(), at(0), VIEW));
    let k = (0..2400).find(|k| !s.point_unoccluded(s.camera(), at(*k), VIEW));
    let p = at(k.expect("verdeckte Stelle"));
    let point = point_at(&mut s, p);
    let id = ucs_on(&mut s, PointRef::Construction(point));
    s.set_ucs_part_shown(id, UcsPart::Origin, true);
    // Zeiger neben dem Umriss: höchstens 8 px vom Ursprung, aber keine Fläche darunter.
    let c = screen(&s, p.as_vec3());
    let cursor = (0..16)
        .map(|k| c + Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.0) * 5.0)
        .find(|q| s.pick_with(*q, VIEW, PickFilter::FACES).is_none())
        .expect("Zeiger neben dem Quader");
    assert!(ucs_strokes(&s, SCREEN).is_empty() && point_strokes(&s, SCREEN).is_empty());
    let origin = Pick::UcsPart(id, UcsPart::Origin);
    let all = [Pick::Point(point), origin, Pick::Ucs(id)];
    // Ohne den Quader trifft derselbe Zeiger sie der Reihe nach, mit ihm keines.
    let mut wrong = Vec::new();
    for want in all {
        s.set_body_hidden(0, true);
        assert_eq!(s.pick(cursor, VIEW), Some(want));
        s.set_body_hidden(0, false);
        wrong.extend(s.pick(cursor, VIEW).filter(|g| all.contains(g)));
        match want {
            Pick::Point(_) => s.set_feature_hidden(point, true),
            _ => s.set_ucs_part_shown(id, UcsPart::Origin, false),
        }
    }
    assert!(wrong.is_empty(), "Unsichtbares gewählt: {wrong:?}");
}

#[test]
fn an_arrow_on_a_body_edge_wins_and_beyond_its_tip_the_edge() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    // Die Pfeile liegen genau auf den drei Kanten der Ecke (0, 0, 0).
    let id = ucs_on(&mut s, PointRef::Origin);
    look(&mut s, 60.0, 0.5);
    let filter = SelectFilter::default().to_pick_filter();
    let c = |s: &AppState| screen(s, Vec3::ZERO);
    let seen = (0..16).any(|k| {
        s.camera_mut()
            .set_yaw(k as f32 * std::f32::consts::FRAC_PI_8 + 0.2);
        // Blick auf beide Seitenflächen der Ecke, damit alle drei Kanten sichtbar sind.
        let eye = s.camera().eye();
        eye.x < -5.0
            && eye.y < -5.0
            && s.point_unoccluded(s.camera(), DVec3::ZERO, VIEW)
            && tips(&s, id).iter().all(|t| (*t - c(&s)).length() > 20.0)
    });
    assert!(seen);
    // Auch die Kinderachse auf der Kante bleibt hinter der Kante.
    s.set_ucs_part_shown(id, X, true);
    for t in tips(&s, id) {
        let pick = |f: f32| s.pick_with(c(&s).lerp(t, f), VIEW, filter);
        assert!(matches!(pick(1.7), Some(Pick::Edge(_))), "{:?}", pick(1.7));
        assert_eq!(pick(0.7), Some(Pick::Ucs(id)));
    }
    assert!(matches!(
        s.pick_with(c(&s), VIEW, filter),
        Some(Pick::Vertex { .. })
    ));
}

/// Quader mit einem BKS in seiner Mitte (10, 10, 5), Blick von oben.
fn ucs_inside_a_box() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    look(&mut s, 120.0, 1.2);
    s.create_box(DVec3::new(20.0, 20.0, 10.0)).unwrap();
    let point = point_at(&mut s, DVec3::new(10.0, 10.0, 5.0));
    s.set_feature_hidden(point, true);
    let id = ucs_on(&mut s, PointRef::Construction(point));
    assert!(ucs_strokes(&s, SCREEN).is_empty());
    assert_ne!(s.pick(tips(&s, id)[0], VIEW), Some(Pick::Ucs(id)));
    (s, id)
}

#[test]
fn section_and_slice_uncover_a_ucs_inside_a_body() {
    let uncovered = |s: &AppState, id: FeatureId| {
        assert!(!ucs_strokes(s, SCREEN).is_empty());
        let c = screen(s, Vec3::new(10.0, 10.0, 5.0));
        assert_eq!(s.pick(c, VIEW), Some(Pick::Ucs(id)));
        let on_arrow = c.lerp(tips(s, id)[0], 0.7);
        assert_eq!(s.pick(on_arrow, VIEW), Some(Pick::Ucs(id)));
    };
    // Querschnitt durch das BKS blendet die obere Hälfte aus.
    let (mut s, id) = ucs_inside_a_box();
    s.document.add_section(SectionDef {
        offset_mm: 5.0,
        ..SectionDef::new(PlaneBase::Standard(StandardPlane::XY))
    });
    uncovered(&s, id);
    // Slice an der XY-Ebene des BKS.
    let (mut s, id) = ucs_inside_a_box();
    let sketch = s
        .add_sketch(SketchPlane::OnUcs(id, StandardPlane::XY))
        .unwrap();
    let mut d = s.document.sketch_display(sketch);
    d.slice = true;
    s.document.set_sketch_display(sketch, d);
    s.open_sketch(sketch).unwrap();
    look(&mut s, 120.0, 1.2);
    uncovered(&s, id);
}

#[test]
fn filter_window_selection_measure_and_sets() {
    let (mut s, id) = state_with_ucs();
    let off = SelectFilter {
        construction: false,
        ..SelectFilter::default()
    };
    assert!(SelectFilter::default().to_pick_filter().ucs && !off.to_pick_filter().ucs);
    const { assert!(PickFilter::SELECT.ucs) };
    for f in [
        PickFilter::GEOMETRY,
        PickFilter::POINTS,
        PickFilter::INCLUDE,
        PickFilter::BASES,
        PickFilter::EDGES,
        PickFilter::MEASURE,
    ] {
        assert!(!f.ucs, "{f:?}");
    }
    let c = screen(&s, Vec3::ZERO);
    let small = Region::Rect {
        a: c - Vec2::splat(30.0),
        b: c + Vec2::splat(30.0),
    };
    let all = Region::Rect {
        a: Vec2::ZERO,
        b: VIEW,
    };
    let find =
        |s: &AppState, r: &Region, f: &SelectFilter| window_select::find(s, s.camera(), VIEW, r, f);
    let on = SelectFilter::default();
    assert_eq!(find(&s, &small, &on), vec![Pick::Ucs(id)]);
    assert!(find(&s, &all, &off).is_empty());
    for part in UcsPart::ALL {
        s.set_ucs_part_shown(id, part, true);
    }
    let through = SelectFilter {
        through: true,
        ..SelectFilter::default()
    };
    let got = find(&s, &all, &through);
    assert!(got.contains(&Pick::Ucs(id)));
    for part in UcsPart::ALL {
        assert!(got.contains(&Pick::UcsPart(id, part)), "{part:?} {got:?}");
    }
    // Messen: die Kinderebene wie eine Konstruktionsebene, Achse und Ursprung wie dort nicht.
    let at = screen(&s, Vec3::new(-15.0, -15.0, 0.0));
    let target = planora_app::measure_target::measure_pick(
        &s,
        at,
        VIEW,
        planora_app::measure_target::MeasureFilter::FaceEdgeVertex,
        false,
        Default::default(),
    );
    assert!(
        matches!(target, Some(MeasureTarget::UcsPlane(i, _)) if i == id),
        "{target:?}"
    );
    assert!(to_element(&s, &target.unwrap()).is_some());
    // Auswahlmengen kennen BKS und Kinder nicht: Sie zählen als ausgelassen.
    s.apply_selection(&[Pick::Ucs(id), Pick::UcsPart(id, XY)], SelectMode::Replace);
    assert!(s.create_selection_set().is_err());
}

#[test]
fn hiding_drops_selection_and_hover_and_v_toggles_a_child() {
    let (mut s, id) = state_with_ucs();
    s.set_ucs_part_shown(id, XY, true);
    let child = Pick::UcsPart(id, XY);
    s.set_selection(Some(child));
    s.set_hover(Some(child));
    s.set_feature_hidden(id, true);
    assert_eq!((s.primary_pick(), s.hover), (None, None));
    s.set_feature_hidden(id, false);
    // Taste V schaltet das Auge des gewählten Kinds, auch mehrmals (wie bei Grundebenen).
    s.select_ucs_part(id, XY);
    for shown in [false, true, false] {
        assert!(s.toggle_selected_visibility());
        assert_eq!(s.is_ucs_part_shown(id, XY), shown);
    }
    // … und das des gewählten BKS.
    s.set_selection(Some(Pick::Ucs(id)));
    assert!(s.toggle_selected_visibility());
    assert!(s.is_feature_hidden(id));
    // Gelöscht: Auswahl weg.
    s.set_feature_hidden(id, false);
    s.set_ucs_part_shown(id, XY, true);
    s.set_selection(Some(child));
    s.delete_feature(id).unwrap();
    assert_eq!(s.primary_pick(), None);
}

fn collect_texts(shape: &egui::Shape, out: &mut Vec<(String, Pos2)>) {
    match shape {
        egui::Shape::Text(t) => {
            out.push((t.galley.text().to_string(), t.pos + t.galley.size() * 0.5));
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect_texts(s, out)),
        _ => {}
    }
}

/// Feature-Baum ohne Fenster.
struct Tree {
    ctx: egui::Context,
    time: f64,
    w: Workspace,
}

impl Tree {
    fn new() -> Tree {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        let root = common::temp_root("planora-ucs-state");
        let w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
        Tree { ctx, time: 0.0, w }
    }

    fn state(&mut self) -> &mut AppState {
        &mut self.w.active_tab_mut().state
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.texts(events);
    }

    /// Ein Bild; liefert die gezeichneten Texte mit ihrer Mitte.
    fn texts(&mut self, events: Vec<Event>) -> Vec<(String, Pos2)> {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let s = &mut self.w.active_tab_mut().state;
        let out = self.ctx.run_ui(input, |ui| browser::show(ui, s));
        let mut texts = Vec::new();
        for c in &out.shapes {
            collect_texts(&c.shape, &mut texts);
        }
        out.drop_without_applying_deltas();
        texts
    }

    fn settle(&mut self) {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
    }

    fn click_with(&mut self, pos: Pos2, button: PointerButton) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    fn click(&mut self, pos: Pos2) {
        self.click_with(pos, PointerButton::Primary);
    }

    fn eye(&self, name: &str) -> Pos2 {
        let r = browser::eye_rects(&self.ctx);
        r.iter().find(|(n, _)| n == name).unwrap().1.center()
    }

    fn row(&self, name: &str) -> Option<Rect> {
        let r = browser::row_rects(&self.ctx);
        r.iter().find(|(n, _)| n == name).map(|(_, r)| *r)
    }

    fn undo_len(&mut self) -> usize {
        self.w.observe_history(false);
        self.w.active_tab().history().undo_len()
    }

    /// Klickt auf den Pfeil der Zeile `name`.
    fn caret(&mut self, name: &str) {
        let r = browser::caret_rects(&self.ctx);
        let at = r.iter().find(|(n, _)| n == name).unwrap().1.center();
        self.click(at);
    }
}

const PARTS: [&str; 7] = ["O", "X", "Y", "Z", "XY", "XZ", "YZ"];

#[test]
fn the_tree_row_unfolds_to_seven_children_with_eyes() {
    let mut t = Tree::new();
    let id = ucs_on(t.state(), PointRef::Origin);
    let name = t.state().document.feature(id).unwrap().name.clone();
    t.settle();
    assert!(
        browser::folder_rects(&t.ctx)
            .iter()
            .any(|(f, _)| *f == browser::Folder::Construction)
    );
    assert!(t.row(&name).is_some());
    assert!(PARTS.iter().all(|p| t.row(p).is_none()));
    t.caret(&name);
    // Der Pfeil klappt nur auf, er wählt nicht.
    assert_eq!(t.state().selected_feature, None);
    let tops: Vec<f32> = PARTS.iter().map(|p| t.row(p).unwrap().min.y).collect();
    assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");
    assert!(tops[0] > t.row(&name).unwrap().min.y);
    // Je Augenklick ein Rückgängig-Schritt.
    let mut before = t.undo_len();
    for (part, label) in UcsPart::ALL.into_iter().zip(PARTS) {
        let eye = t.eye(label);
        t.click(eye);
        assert!(t.state().is_ucs_part_shown(id, part), "{label}");
        let now = t.undo_len();
        assert_eq!(now, before + 1, "{label}");
        before = now;
    }
    t.w.active_tab_mut().undo().unwrap();
    assert!(!t.state().is_ucs_part_shown(id, UcsPart::ALL[6]));
    assert!(t.state().is_ucs_part_shown(id, UcsPart::ALL[5]));
    // Auge des BKS: ein Schritt; die Augen der Kinder bleiben an.
    let before = t.undo_len();
    let eye = t.eye(&name);
    t.click(eye);
    assert_eq!(t.undo_len(), before + 1);
    assert!(t.state().is_feature_hidden(id));
    assert!(t.state().is_ucs_part_shown(id, UcsPart::ALL[0]));
    // Klick auf die Zeilen wählt das Kind bzw. das BKS.
    let at = t.row("XY").unwrap().center();
    t.click(at);
    assert_eq!(t.state().primary_pick(), Some(Pick::UcsPart(id, XY)));
    assert_eq!(t.state().selected_feature, None);
    let at = t.row(&name).unwrap().center();
    t.click(at);
    assert_eq!(t.state().selected_feature, Some(id));
    t.caret(&name);
    assert!(t.row("XY").is_none());
}

#[test]
fn only_child_planes_offer_create_sketch() {
    let mut t = Tree::new();
    let id = ucs_on(t.state(), PointRef::Origin);
    let name = t.state().document.feature(id).unwrap().name.clone();
    t.settle();
    t.caret(&name);
    // Lage des gezeichneten Texts `text`.
    let find = |t: &mut Tree, text: &str| -> Option<Pos2> {
        let texts = t.texts(Vec::new());
        texts.into_iter().find(|(x, _)| x == text).map(|(_, p)| p)
    };
    let (create, rename, delete) = (
        tr!("tree-create-sketch"),
        tr!("tree-rename"),
        tr!("tree-delete"),
    );
    for label in PARTS {
        let at = t.row(label).unwrap().center();
        t.click_with(at, PointerButton::Secondary);
        assert_eq!(find(&mut t, &create).is_some(), label.len() == 2, "{label}");
        assert!(find(&mut t, &rename).is_none() && find(&mut t, &delete).is_none());
        // Menü schließen.
        t.click(pos2(1900.0, 1070.0));
    }
    let at = t.row("XZ").unwrap().center();
    t.click_with(at, PointerButton::Secondary);
    let entry = find(&mut t, &create).unwrap();
    t.click(entry);
    let s = t.state();
    let sketch = s.open_sketch_id().expect("Skizze offen");
    let Some(FeatureKind::Sketch(sf)) = s.document.feature(sketch).map(|f| &f.kind) else {
        panic!("keine Skizze");
    };
    assert_eq!(sf.plane, SketchPlane::OnUcs(id, StandardPlane::XZ));
}

/// TP 8 E2 bringt die Parallelprojektion (Vorgabe): Auch dort liegt das Dreibein um den
/// Tiefenversatz des BKS vor seinem Ursprung (linear, wie die Konstruktionspunkte), nicht nur um
/// den gewöhnlicher Linien, sonst verschwänden Pfeile, die in einen Körper zeigen. Die Pfeile
/// bleiben wählbar.
#[test]
fn in_parallel_projection_the_triad_keeps_its_lift_and_its_arrows_pick() {
    for behind_eye in [false, true] {
        let (mut s, id) = state_with_ucs();
        common::make_ortho(s.camera_mut(), behind_eye);
        let view = planora_app::viewport::stroke_view(s.camera(), SCREEN, 1.0);
        let clip = view.view_proj * Vec3::ZERO.extend(1.0);
        let at = clip.z / clip.w;
        let lift = planora_render::ortho_stroke_bias(s.camera(), 0.1).unwrap();
        let v = ucs_strokes(&s, SCREEN);
        assert!(!v.is_empty());
        // Die Linien beginnen im Ursprung: Dort liegen ihre ersten Ecken.
        assert!(
            v.iter().any(|v| (v.ndc[2] - (at - lift)).abs() <= 1e-5),
            "hinter dem Auge {behind_eye}: keine Ecke in Tiefe {}",
            at - lift
        );
        for t in tips(&s, id) {
            let c = screen(&s, Vec3::ZERO);
            assert_eq!(s.pick(c.lerp(t, 0.7), VIEW), Some(Pick::Ucs(id)));
        }
    }
}

/// Parallel entscheidet die Wahl zwischen Pfeil und Kante wie die Zeichnung, auch wenn der
/// Ursprung des BKS fern der Zieltiefe (hinter dem virtuellen Auge) liegt: Der Pfeil liegt um
/// `ortho_stroke_bias(cam, 0.1)` (in Weltmaß 10 % des Abstands) vorn. Eine Kante um 7,5 % des
/// Abstands vor dem Pfeil verdeckt ihn nicht, eine um 12,5 % schon.
#[test]
fn in_parallel_projection_arrow_or_edge_is_decided_like_the_drawing() {
    for behind_eye in [false, true] {
        for (share, arrow_wins) in [(0.075, true), (0.125, false)] {
            let mut s = AppState::new();
            s.set_camera_mode(planora_feature::CameraMode::Orthographic);
            *s.camera_mut() =
                OrbitCamera::from_yaw_pitch(Vec3::ZERO, 120.0, OrbitCamera::DEFAULT_YAW, 0.5);
            s.camera_mut().set_view(planora_render::ViewFace::Top);
            s.camera_mut().set_viewport(VIEW.x, VIEW.y);
            common::make_ortho(s.camera_mut(), behind_eye);
            let id = ucs_on(&mut s, PointRef::Origin);
            let cam = *s.camera();
            let (near, far) = cam.depth_range();
            let drawn = planora_render::ortho_stroke_bias(&cam, 0.1).unwrap() * (far - near);
            let ahead = f64::from(share * cam.distance);
            assert_eq!(f64::from(drawn) > ahead, arrow_wins, "Zeichnung");
            // Quader über dem Pfeil X: seine Kante (y = 0, z = ahead) liegt im Bild auf dem Pfeil,
            // der Ursprung bleibt frei.
            let frame = s.document.ucs_frame(id).unwrap();
            let len = s.ucs_arrow_tips(&cam, &frame, VIEW).unwrap()[0].x;
            let per_px = len / f64::from((tips(&s, id)[0] - screen(&s, Vec3::ZERO)).length());
            s.add_feature_with(
                None,
                FeatureKind::Box {
                    size: DVec3::new(40.0, 20.0, 30.0),
                    origin: DVec3::new(0.3 * len, -20.0, ahead - 30.0),
                },
                Formulas::new(),
            )
            .unwrap();
            // Der erste Körper rahmt die Ansicht neu ein: die Kamera von vorher zurück.
            *s.camera_mut() = cam;
            assert!(s.point_unoccluded(&cam, DVec3::ZERO, VIEW));
            let at = screen(&s, Vec3::new((0.7 * len) as f32, -per_px as f32, 0.0));
            let got = s.pick_with(at, VIEW, SelectFilter::default().to_pick_filter());
            if arrow_wins {
                assert_eq!(got, Some(Pick::Ucs(id)), "hinter dem Auge {behind_eye}");
            } else {
                assert!(
                    matches!(got, Some(Pick::Edge(_))),
                    "hinter dem Auge {behind_eye}: {got:?}"
                );
            }
        }
    }
}
