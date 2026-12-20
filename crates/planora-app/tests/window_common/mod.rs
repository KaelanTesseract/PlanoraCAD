//! Gemeinsame Szenen und Fälle der Fenster-, Freihand-, Mal- und Klickauswahl (TP 8 Task 4,
//! Etappe 2 Task 8): `window_select.rs` prüft sie perspektivisch, `window_select_ortho.rs`
//! parallel. Jeder Fall nimmt die Projektion als Parameter, statt kopiert zu werden.

#![allow(dead_code)]

use glam::{Vec2, Vec3};
use planora_app::select_filter::{Priority, SelectFilter, SelectTool, SelectionTools};
use planora_app::selection::SelectMode;
use planora_app::sketch_state::Tool;
use planora_app::state::{AppState, StandardPlane};
use planora_app::window_select::{self, Region};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::{FeatureKind, SketchPlane};
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick, Projection};

pub const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

/// Kamera aus Blickwinkeln mit Projektion `proj`, Ansicht 1920×1080.
pub fn camera(proj: Projection, target: Vec3, distance: f32, yaw: f32, pitch: f32) -> OrbitCamera {
    let mut cam = OrbitCamera::from_yaw_pitch(target, distance, yaw, pitch);
    cam.projection = proj;
    cam.set_viewport(VIEW.x, VIEW.y);
    cam
}

/// Zwei getrennte Quader (Kante 20): Körper 0 bei x 0..20, Körper 1 bei x 40..60; Blick von
/// schräg vorn (−y-Seite), so dass Körper 0 links und Körper 1 rechts im Bild liegt.
pub fn scene(proj: Projection) -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let x = s.bodies[1].bounds.0.x;
    s.move_body(1, DVec3::new(40.0 - x, 0.0, 0.0)).unwrap();
    *s.camera_mut() = camera(
        proj,
        Vec3::new(30.0, 10.0, 10.0),
        260.0,
        -std::f32::consts::FRAC_PI_2 + 0.3,
        0.5,
    );
    s
}

/// Bildschirmrechteck (min, max) der acht Ecken des Körpers `b`.
pub fn screen_box(s: &AppState, b: usize) -> (Vec2, Vec2) {
    let (lo, hi) = s.bodies[b].bounds;
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let p = Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x } as f32,
            if i & 2 == 0 { lo.y } else { hi.y } as f32,
            if i & 4 == 0 { lo.z } else { hi.z } as f32,
        );
        let q = s.camera().project(p, VIEW).expect("vor der Kamera");
        min = min.min(q);
        max = max.max(q);
    }
    (min, max)
}

/// Rechteck um Körper 0 ganz und Körper 1 bis zur Hälfte.
pub fn rect_zero_and_half_one(s: &AppState) -> (Vec2, Vec2) {
    let (min0, max0) = screen_box(s, 0);
    let (min1, max1) = screen_box(s, 1);
    assert!(max0.x < min1.x, "Körper 0 links von Körper 1");
    let a = Vec2::new(min0.x - 10.0, min0.y.min(min1.y) - 10.0);
    let b = Vec2::new((min1.x + max1.x) * 0.5, max0.y.max(max1.y) + 10.0);
    (a, b)
}

pub fn find(s: &AppState, region: &Region, filter: &SelectFilter) -> Vec<Pick> {
    window_select::find(s, s.camera(), VIEW, region, filter)
}

pub fn priority(p: Priority) -> SelectFilter {
    let mut t = SelectionTools::default();
    t.set_priority(Some(p));
    t.filter
}

/// Die Fläche von Körper `body`, deren Netzpunkte alle in Achse `axis` (0 = x, 1 = y, 2 = z)
/// auf dem Wert `v` liegen.
pub fn face_at(s: &AppState, body: usize, axis: usize, v: f64) -> Pick {
    let m = &s.bodies[body].mesh;
    let r = m
        .face_ranges
        .iter()
        .find(|r| {
            let idx = &m.indices[r.first_index as usize..(r.first_index + r.index_count) as usize];
            idx.iter()
                .all(|&i| (m.positions[i as usize][axis] - v).abs() < 1e-6)
        })
        .expect("Fläche");
    Pick::Face(planora_render::FaceRef { body, face: r.face })
}

/// Die Fläche von Körper `body`, deren Netzpunkte alle auf x = `x` liegen.
pub fn face_at_x(s: &AppState, body: usize, x: f64) -> Pick {
    face_at(s, body, 0, x)
}

/// Viele Quader mit zusammen über 2000 Flächen, Kamera auf das Ganze.
pub fn big_scene() -> AppState {
    let mut s = AppState::new();
    // 18 × 19 Quader = 342 Körper zu je 6 Flächen = 2052 Flächen.
    for i in 0..342usize {
        s.create_box(DVec3::splat(8.0)).unwrap();
        let (x, y) = ((i % 18) as f64 * 12.0, (i / 18) as f64 * 12.0);
        let lo = s.bodies[i].bounds.0;
        s.move_body(i, DVec3::new(x - lo.x, y - lo.y, 0.0)).unwrap();
    }
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(Vec3::new(105.0, 110.0, 4.0), 450.0, -1.2, 0.7);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s
}

/// `big_scene` unter einer großen Platte (z 20..22, über alle Quader): Die zugewandten Flächen,
/// Kanten und Körper darunter sind (fast) alle ganz verdeckt, jedes Element liefe also durch die
/// zweite Stufe (Raster). Prüferhinweis Runde 2: Der Vorrat `MAX_RASTER_RAYS` je `find` hält
/// die Zeitgrenze auch hier.
pub fn occluded_scene() -> AppState {
    let mut s = big_scene();
    s.create_box(DVec3::new(240.0, 252.0, 2.0)).unwrap();
    let j = s.bodies.len() - 1;
    let lo = s.bodies[j].bounds.0;
    s.move_body(j, DVec3::new(-10.0 - lo.x, -10.0 - lo.y, 20.0 - lo.z))
        .unwrap();
    s
}

/// Aufbau des Handtests: Quader 40 × 30 × 20 und Zylinder r 15, h 30 (beide mit den Vorgaben
/// von „Erzeugen“, der Zylinder also rechts daneben), Startansicht, 1920 × 1080.
pub fn handtest_scene(proj: Projection) -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::new(40.0, 30.0, 20.0)).unwrap();
    s.create_cylinder(15.0, 30.0).unwrap();
    s.camera_mut().projection = proj;
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
    s.camera_mut().home();
    s.frame_all();
    s
}

/// Bildschirmrechteck um beide Körper (10 px Rand), links oben nach rechts unten.
pub fn around_all(s: &AppState) -> Region {
    let (min0, max0) = screen_box(s, 0);
    let (min1, max1) = screen_box(s, 1);
    Region::Rect {
        a: min0.min(min1) - Vec2::splat(10.0),
        b: max0.max(max1) + Vec2::splat(10.0),
    }
}

/// Die Kanten von Körper 0 aus `picks` als Endpunktpaare (gerundet), sortiert.
pub fn edge_ends(s: &AppState, picks: &[Pick]) -> Vec<[[i64; 3]; 2]> {
    let m = &s.bodies[0].mesh;
    let mut out: Vec<[[i64; 3]; 2]> = picks
        .iter()
        .filter_map(|p| match p {
            Pick::Edge(e) if e.body == 0 => {
                let l = m.edge_lines.iter().find(|l| l.edge == e.edge)?;
                let r = |p: DVec3| [p.x, p.y, p.z].map(|v| v.round() as i64);
                let mut ends = [r(l.points[0]), r(*l.points.last()?)];
                ends.sort();
                Some(ends)
            }
            _ => None,
        })
        .collect();
    out.sort();
    out
}

/// Zylinder r 15, h 30 um die z-Achse, davor (bei x 20..22) zwei Platten, die ihn bis auf ein
/// waagrechtes Band z 13..17 verdecken; Blick von +x waagrecht auf die Bandmitte aus `distance`.
pub fn banded_cylinder(proj: Projection, distance: f32) -> AppState {
    let mut s = AppState::new();
    s.create_cylinder(15.0, 30.0).unwrap();
    for (lo, hi) in [(-5.0, 13.0), (17.0, 35.0)] {
        s.create_box(DVec3::new(2.0, 60.0, hi - lo)).unwrap();
        let j = s.bodies.len() - 1;
        let b = s.bodies[j].bounds.0;
        s.move_body(j, DVec3::new(20.0 - b.x, -30.0 - b.y, lo - b.z))
            .unwrap();
    }
    *s.camera_mut() = camera(proj, Vec3::new(0.0, 0.0, 15.0), distance, 0.0, 0.0);
    s
}

// ---- Fälle, je Projektion ------------------------------------------------------------------

pub fn window_left_to_right_takes_enclosed_body_only(proj: Projection) {
    let s = scene(proj);
    let (a, b) = rect_zero_and_half_one(&s);
    let got = find(&s, &Region::Rect { a, b }, &SelectFilter::default());
    assert_eq!(got, vec![Pick::Body(0)]);
}

pub fn crossing_takes_touched_bodies(proj: Projection) {
    let s = scene(proj);
    let (a, b) = rect_zero_and_half_one(&s);
    let got = find(
        &s,
        &Region::Rect {
            a: Vec2::new(b.x, a.y),
            b: Vec2::new(a.x, b.y),
        },
        &SelectFilter::default(),
    );
    assert_eq!(got, vec![Pick::Body(0), Pick::Body(1)]);
}

pub fn face_priority_window_gives_faces_not_body(proj: Projection) {
    let s = scene(proj);
    let (a, b) = rect_zero_and_half_one(&s);
    let got = find(&s, &Region::Rect { a, b }, &priority(Priority::Face));
    assert!(!got.is_empty());
    assert!(
        got.iter()
            .all(|p| matches!(p, Pick::Face(f) if f.body == 0)),
        "nur Flächen von Körper 0: {got:?}"
    );
    // Von schräg vorn oben: Deckel, Vorder- und rechte Seitenfläche sind zu sehen, der Rest
    // liegt dahinter.
    assert_eq!(got.len(), 3, "{got:?}");
}

pub fn hidden_faces_need_select_through(proj: Projection) {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    // Gerade von vorn (+x-Seite): Die Fläche bei x = 0 liegt ganz hinten.
    *s.camera_mut() = camera(proj, Vec3::new(10.0, 10.0, 10.0), 200.0, 0.0, 0.0);
    let back = face_at_x(&s, 0, 0.0);
    let front = face_at_x(&s, 0, 20.0);
    let all = Region::Rect {
        a: Vec2::new(5.0, 5.0),
        b: VIEW - Vec2::splat(5.0),
    };
    let mut filter = priority(Priority::Face);
    let got = find(&s, &all, &filter);
    assert!(got.contains(&front), "{got:?}");
    assert!(!got.contains(&back), "ohne „Durch alles wählen“: {got:?}");
    filter.through = true;
    let got = find(&s, &all, &filter);
    assert!(got.contains(&front) && got.contains(&back), "{got:?}");
    assert_eq!(got.len(), 6, "alle Flächen: {got:?}");
}

pub fn lasso_same_rules_as_rect(proj: Projection) {
    let s = scene(proj);
    let (min0, max0) = screen_box(&s, 0);
    let c = (min0 + max0) * 0.5;
    // Breite Grundseite unter Körper 0 (bis zur halben Lücke), Spitze weit oben: Das Dreieck
    // umschließt Körper 0 und berührt Körper 1 nicht.
    let (min1, _) = screen_box(&s, 1);
    let margin = (min1.x - max0.x) * 0.5;
    let first = Vec2::new(min0.x - margin, max0.y + 20.0);
    let tip = Vec2::new(c.x, min0.y - 5000.0);
    let last = Vec2::new(max0.x + margin, max0.y + 20.0);
    let window = Region::Lasso(vec![first, tip, last]);
    assert!(!window.crossing());
    assert_eq!(
        find(&s, &window, &SelectFilter::default()),
        vec![Pick::Body(0)]
    );
    // Dasselbe Dreieck kleiner, so dass es Körper 0 nur schneidet: umschlossen nichts, als
    // Kreuzung (letzter Punkt links vom ersten) Körper 0.
    let small = [
        c + Vec2::new(-5.0, 5.0),
        c + Vec2::new(0.0, -5.0),
        c + Vec2::new(5.0, 5.0),
    ];
    assert!(find(&s, &Region::Lasso(small.to_vec()), &SelectFilter::default()).is_empty());
    let crossing = Region::Lasso(vec![small[2], small[1], small[0]]);
    assert!(crossing.crossing());
    assert_eq!(
        find(&s, &crossing, &SelectFilter::default()),
        vec![Pick::Body(0)]
    );
}

pub fn sketch_curves_and_planes_by_window(proj: Projection) {
    let mut s = AppState::new();
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    {
        let (se, sk) = s.session_sketch_mut().unwrap();
        se.set_three_d(sk, true);
        se.choose_tool(sk, Tool::Line);
        se.place_point_3d(sk, DVec3::new(-20.0, 0.0, 0.0), None)
            .unwrap();
        se.place_point_3d(sk, DVec3::new(20.0, 0.0, 0.0), None)
            .unwrap();
        se.choose_tool(sk, Tool::Select);
    }
    s.observe_sketch(false);
    s.close_sketch();
    let plane = s
        .document
        .add_feature(
            "Ebene",
            FeatureKind::Plane(PlaneFeature {
                def: PlaneDef::Offset {
                    base: PlaneBase::Standard(StandardPlane::XY),
                    distance: 30.0,
                },
            }),
        )
        .unwrap();
    s.refresh();
    *s.camera_mut() = camera(proj, Vec3::new(0.0, 0.0, 15.0), 600.0, 0.4, 0.6);
    let all = Region::Rect {
        a: Vec2::new(2.0, 2.0),
        b: VIEW - Vec2::splat(2.0),
    };
    let got = find(&s, &all, &SelectFilter::default());
    let curves = got
        .iter()
        .filter(|p| matches!(p, Pick::SketchCurve { sketch, .. } if *sketch == id))
        .count();
    let points = got
        .iter()
        .filter(|p| matches!(p, Pick::SketchPoint { sketch, .. } if *sketch == id))
        .count();
    assert_eq!(curves, 1, "{got:?}");
    assert_eq!(points, 2, "{got:?}");
    assert!(got.contains(&Pick::Plane(plane)), "{got:?}");

    // Kreuzung quer über die Linienmitte: nur die Kurve, keine Endpunkte, keine Ebene.
    let mid = s.camera().project(Vec3::ZERO, VIEW).unwrap();
    let cross = Region::Rect {
        a: mid + Vec2::new(4.0, -4.0),
        b: mid + Vec2::new(-4.0, 4.0),
    };
    let got = find(&s, &cross, &SelectFilter::default());
    assert!(
        got.iter().all(|p| matches!(p, Pick::SketchCurve { .. })) && got.len() == 1,
        "{got:?}"
    );

    // Filter aus: nichts davon.
    let off = SelectFilter {
        sketch_curves: false,
        sketch_points: false,
        construction: false,
        ..SelectFilter::default()
    };
    assert!(find(&s, &all, &off).is_empty());
}

pub fn nan_camera_returns_empty(proj: Projection) {
    let mut s = scene(proj);
    s.camera_mut().distance = f32::NAN;
    let all = Region::Rect {
        a: Vec2::ZERO,
        b: VIEW,
    };
    assert!(find(&s, &all, &SelectFilter::default()).is_empty());
    let s = scene(proj);
    let nan = Region::Lasso(vec![Vec2::NAN, Vec2::new(5.0, 5.0), Vec2::new(9.0, 1.0)]);
    assert!(find(&s, &nan, &SelectFilter::default()).is_empty());
    assert!(
        find(
            &s,
            &Region::Lasso(vec![Vec2::ZERO]),
            &SelectFilter::default()
        )
        .is_empty()
    );
}

/// Befund 1: Die +x-Seite des Quaders ist bis auf einen schmalen Streifen zwischen Quader und
/// Zylinder verdeckt. Sie liegt ganz im Fenster und ist zu sehen, also wird sie gewählt; die
/// drei abgewandten Seiten nicht.
pub fn handtest_partly_hidden_face_in_window_is_selected(proj: Projection) {
    let s = handtest_scene(proj);
    let got = find(&s, &around_all(&s), &priority(Priority::Face));
    assert!(got.contains(&face_at_x(&s, 0, 40.0)), "+x-Seite: {got:?}");
    assert!(!got.contains(&face_at_x(&s, 0, 0.0)), "−x-Seite: {got:?}");
    let box_faces = got
        .iter()
        .filter(|p| matches!(p, Pick::Face(f) if f.body == 0))
        .count();
    assert_eq!(box_faces, 3, "Deckel, Vorder- und rechte Seite: {got:?}");
}

/// Befund 2: Ein Fenster um den Quader nimmt nur die neun sichtbaren Kanten; die drei Kanten an
/// der verdeckten Ecke (0, 30, 0) nicht, auch wenn ihr anderes Ende auf dem Umriss sichtbar ist.
/// Gleich für den Kantenfilter eines Dialogfelds und die Priorität „Kante“.
pub fn handtest_window_takes_only_visible_box_edges(proj: Projection) {
    let s = handtest_scene(proj);
    let (lo, hi) = screen_box(&s, 0);
    let region = Region::Rect {
        a: lo - Vec2::splat(10.0),
        b: hi + Vec2::splat(10.0),
    };
    for filter in [
        planora_app::window_target::FieldKind::Edges.filter(),
        priority(Priority::Edge),
    ] {
        let ends = edge_ends(&s, &find(&s, &region, &filter));
        assert_eq!(ends.len(), 9, "{ends:?}");
        assert!(
            ends.iter().all(|e| !e.contains(&[0, 30, 0])),
            "keine Kante an der verdeckten Ecke: {ends:?}"
        );
    }
}

/// Runde 2, Prüferhinweis 2: Die Mantelfläche ist bis auf ein Band (gut 8 px hoch) verdeckt; die
/// Schwerpunkte ihrer Dreiecke liegen hinter den Platten. Ihre Streifendreiecke sind im Bild nur
/// etwa 5 px breit, ein Abstand von 4 px zu jeder Dreieckskante ließe keine Rasterprobe übrig;
/// es zählt nur der Abstand zum Umriss der Fläche.
pub fn narrow_band_of_curved_face_is_visible(proj: Projection) {
    let s = banded_cylinder(proj, 600.0);
    let side = s.bodies[0]
        .mesh
        .face_ranges
        .iter()
        .max_by_key(|r| r.index_count)
        .unwrap()
        .face;
    let all = Region::Rect {
        a: Vec2::splat(2.0),
        b: VIEW - Vec2::splat(2.0),
    };
    let got = find(&s, &all, &priority(Priority::Face));
    assert!(
        got.contains(&Pick::Face(planora_render::FaceRef {
            body: 0,
            face: side
        })),
        "Mantel: {got:?}"
    );
}

/// Werkzeug und Priorität der normalen Auswahl setzen.
fn set_tool(s: &mut AppState, tool: SelectTool, p: Priority) {
    let mut tools = s.tools.clone();
    tools.select_tool(tool);
    tools.set_priority(Some(p));
    s.set_tools(tools);
}

/// Ein Klick (Priorität „Fläche“) auf die Mitte einer zugewandten Fläche wählt sie; ein Klick
/// auf die Stelle, an der die Mitte einer abgewandten Fläche im Bild liegt, wählt die Fläche
/// davor, nie die verdeckte.
pub fn click_selects_front_face(proj: Projection) {
    let mut s = scene(proj);
    set_tool(&mut s, SelectTool::Window, Priority::Face);
    let at = |s: &AppState, p: Vec3| s.camera().project(p, VIEW).unwrap();
    // Körper 0 (0..20): Vorderseite y = 0, Deckel z = 20, rechte Seite x = 20 sind zu sehen.
    for (centre, axis, v) in [
        (Vec3::new(10.0, 0.0, 10.0), 1, 0.0),
        (Vec3::new(10.0, 10.0, 20.0), 2, 20.0),
        (Vec3::new(20.0, 10.0, 10.0), 0, 20.0),
    ] {
        let got = s.select_pick_at(at(&s, centre), VIEW);
        assert_eq!(got, Some(face_at(&s, 0, axis, v)), "Mitte {centre}");
    }
    for (centre, axis, v) in [
        (Vec3::new(10.0, 20.0, 10.0), 1, 20.0),
        (Vec3::new(10.0, 10.0, 0.0), 2, 0.0),
        (Vec3::new(0.0, 10.0, 10.0), 0, 0.0),
    ] {
        let got = s.select_pick_at(at(&s, centre), VIEW);
        assert!(
            matches!(got, Some(Pick::Face(f)) if f.body == 0),
            "abgewandt {centre}: {got:?}"
        );
        assert_ne!(got, Some(face_at(&s, 0, axis, v)), "verdeckt {centre}");
    }
}

/// Malen (Priorität „Fläche“) sammelt jede Fläche, die ein Klick an einem Punkt des Wegs wählen
/// würde, quer über beide Körper.
pub fn paint_collects_faces_under_path(proj: Projection) {
    let mut s = scene(proj);
    set_tool(&mut s, SelectTool::Paint, Priority::Face);
    let (min0, max0) = screen_box(&s, 0);
    let (min1, max1) = screen_box(&s, 1);
    let y = (min0.y.max(min1.y) + max0.y.min(max1.y)) * 0.5;
    let (from, to) = (
        Vec2::new((min0.x + max0.x) * 0.5, y),
        Vec2::new((min1.x + max1.x) * 0.5, y),
    );
    let mut expected: Vec<Pick> = Vec::new();
    let steps = (to.x - from.x).ceil() as usize;
    for i in 0..=steps {
        let at = from + (to - from) * (i as f32 / steps as f32);
        if let Some(p) = s.select_pick_at(at, VIEW)
            && !expected.contains(&p)
        {
            expected.push(p);
        }
    }
    assert!(
        expected
            .iter()
            .any(|p| matches!(p, Pick::Face(f) if f.body == 0))
            && expected
                .iter()
                .any(|p| matches!(p, Pick::Face(f) if f.body == 1)),
        "Weg über beide Körper: {expected:?}"
    );
    s.begin_drag_select(from, from, VIEW, SelectMode::Replace);
    for i in 1..=20 {
        s.drag_select_to(from + (to - from) * (i as f32 / 20.0), VIEW);
    }
    s.finish_drag_select(VIEW);
    let mut got = s.selection.items().to_vec();
    got.sort_by_key(|p| format!("{p:?}"));
    expected.sort_by_key(|p| format!("{p:?}"));
    assert_eq!(got, expected, "Malen sammelt jede Fläche unter dem Weg");
}
