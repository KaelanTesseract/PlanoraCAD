//! TP 8 Task 4: Fenster- und Freihandauswahl als reine Geometrie (Spec §5.3). Links nach rechts
//! nimmt nur ganz Umschlossenes, rechts nach links (Kreuzung) alles Berührte; die gröbste erlaubte
//! Art gewinnt (Körper vor Flächen); Verdecktes nur mit „Durch alles wählen“; Punkte hinter der
//! Kamera sind nie umschlossen. Ohne Fenster, 1920×1080.

use glam::{Vec2, Vec3};
use planora_app::select_filter::{Priority, SelectFilter, SelectionTools};
use planora_app::sketch_state::Tool;
use planora_app::state::{AppState, StandardPlane};
use planora_app::window_select::{self, Region};
use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::{FeatureKind, SketchPlane};
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick};
use std::time::{Duration, Instant};

const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

/// Zwei getrennte Quader (Kante 20): Körper 0 bei x 0..20, Körper 1 bei x 40..60; Blick von
/// schräg vorn (−y-Seite), so dass Körper 0 links und Körper 1 rechts im Bild liegt.
fn scene() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    s.create_box(DVec3::splat(20.0)).unwrap();
    let x = s.bodies[1].bounds.0.x;
    s.move_body(1, DVec3::new(40.0 - x, 0.0, 0.0)).unwrap();
    s.camera = OrbitCamera {
        target: Vec3::new(30.0, 10.0, 10.0),
        distance: 260.0,
        yaw: -std::f32::consts::FRAC_PI_2 + 0.3,
        pitch: 0.5,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s
}

/// Bildschirmrechteck (min, max) der acht Ecken des Körpers `b`.
fn screen_box(s: &AppState, b: usize) -> (Vec2, Vec2) {
    let (lo, hi) = s.bodies[b].bounds;
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for i in 0..8 {
        let p = Vec3::new(
            if i & 1 == 0 { lo.x } else { hi.x } as f32,
            if i & 2 == 0 { lo.y } else { hi.y } as f32,
            if i & 4 == 0 { lo.z } else { hi.z } as f32,
        );
        let q = s.camera.project(p, VIEW).expect("vor der Kamera");
        min = min.min(q);
        max = max.max(q);
    }
    (min, max)
}

/// Rechteck um Körper 0 ganz und Körper 1 bis zur Hälfte.
fn rect_zero_and_half_one(s: &AppState) -> (Vec2, Vec2) {
    let (min0, max0) = screen_box(s, 0);
    let (min1, max1) = screen_box(s, 1);
    assert!(max0.x < min1.x, "Körper 0 links von Körper 1");
    let a = Vec2::new(min0.x - 10.0, min0.y.min(min1.y) - 10.0);
    let b = Vec2::new((min1.x + max1.x) * 0.5, max0.y.max(max1.y) + 10.0);
    (a, b)
}

fn find(s: &AppState, region: &Region, filter: &SelectFilter) -> Vec<Pick> {
    window_select::find(s, VIEW, region, filter)
}

fn priority(p: Priority) -> SelectFilter {
    let mut t = SelectionTools::default();
    t.set_priority(Some(p));
    t.filter
}

#[test]
fn region_direction_decides_crossing() {
    let a = Vec2::new(10.0, 10.0);
    let b = Vec2::new(100.0, 80.0);
    assert!(!Region::Rect { a, b }.crossing(), "links nach rechts");
    assert!(Region::Rect { a: b, b: a }.crossing(), "rechts nach links");
    let lasso = |last_x: f32| {
        Region::Lasso(vec![
            Vec2::new(50.0, 50.0),
            Vec2::new(80.0, 0.0),
            Vec2::new(last_x, 90.0),
        ])
    };
    assert!(!lasso(60.0).crossing(), "letzter Punkt rechts vom ersten");
    assert!(lasso(40.0).crossing(), "letzter Punkt links vom ersten");
}

#[test]
fn window_left_to_right_takes_enclosed_body_only() {
    let s = scene();
    let (a, b) = rect_zero_and_half_one(&s);
    let got = find(&s, &Region::Rect { a, b }, &SelectFilter::default());
    assert_eq!(got, vec![Pick::Body(0)]);
}

#[test]
fn crossing_takes_touched_bodies() {
    let s = scene();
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

#[test]
fn face_priority_window_gives_faces_not_body() {
    let s = scene();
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

/// Die Fläche von Körper `body`, deren Netzpunkte alle auf x = `x` liegen.
fn face_at_x(s: &AppState, body: usize, x: f64) -> Pick {
    let m = &s.bodies[body].mesh;
    let r = m
        .face_ranges
        .iter()
        .find(|r| {
            let idx = &m.indices[r.first_index as usize..(r.first_index + r.index_count) as usize];
            idx.iter()
                .all(|&i| (m.positions[i as usize].x - x).abs() < 1e-6)
        })
        .expect("Fläche");
    Pick::Face(planora_render::FaceRef { body, face: r.face })
}

#[test]
fn hidden_faces_need_select_through() {
    let mut s = AppState::new();
    s.create_box(DVec3::splat(20.0)).unwrap();
    // Gerade von vorn (+x-Seite): Die Fläche bei x = 0 liegt ganz hinten.
    s.camera = OrbitCamera {
        target: Vec3::new(10.0, 10.0, 10.0),
        distance: 200.0,
        yaw: 0.0,
        pitch: 0.0,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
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

#[test]
fn body_behind_camera_never_enclosed() {
    let mut s = scene();
    // Auge bei (45, −5, 10), Blick nach −x: Körper 0 liegt ganz vor der Kamera, Körper 1
    // (x 40..60) zum größten Teil dahinter.
    s.camera = OrbitCamera {
        target: Vec3::new(35.0, -5.0, 10.0),
        distance: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
    let filter = SelectFilter {
        through: true,
        ..SelectFilter::default()
    };
    // Ein riesiges Fenster: Alles, was vor der Kamera liegt, ist darin.
    let huge = Region::Rect {
        a: Vec2::splat(-1.0e7),
        b: Vec2::splat(1.0e7),
    };
    let got = find(&s, &huge, &filter);
    assert!(got.contains(&Pick::Body(0)), "{got:?}");
    assert!(
        !got.contains(&Pick::Body(1)),
        "halb hinter der Kamera: {got:?}"
    );
    let crossing = Region::Rect {
        a: Vec2::new(1.0e7, -1.0e7),
        b: Vec2::new(-1.0e7, 1.0e7),
    };
    let got = find(&s, &crossing, &filter);
    assert!(
        got.contains(&Pick::Body(1)),
        "Kreuzung berührt den Teil davor: {got:?}"
    );

    // Ganz hinter der Kamera: weder umschlossen noch berührt.
    s.camera.target = Vec3::new(25.0, 10.0, 10.0);
    s.camera.distance = 10.0;
    let got = find(&s, &huge, &filter);
    assert!(!got.contains(&Pick::Body(1)), "{got:?}");
    let got = find(&s, &crossing, &filter);
    assert!(!got.contains(&Pick::Body(1)), "{got:?}");
}

#[test]
fn lasso_same_rules_as_rect() {
    let s = scene();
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

#[test]
fn sketch_curves_and_planes_by_window() {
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
    s.camera = OrbitCamera {
        target: Vec3::new(0.0, 0.0, 15.0),
        distance: 600.0,
        yaw: 0.4,
        pitch: 0.6,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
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
    let mid = s.camera.project(Vec3::ZERO, VIEW).unwrap();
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

#[test]
fn nan_camera_returns_empty() {
    let mut s = scene();
    s.camera.distance = f32::NAN;
    let all = Region::Rect {
        a: Vec2::ZERO,
        b: VIEW,
    };
    assert!(find(&s, &all, &SelectFilter::default()).is_empty());
    let s = scene();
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

/// Viele Quader mit zusammen über 2000 Flächen, Kamera auf das Ganze.
fn big_scene() -> AppState {
    let mut s = AppState::new();
    // 18 × 19 Quader = 342 Körper zu je 6 Flächen = 2052 Flächen.
    for i in 0..342usize {
        s.create_box(DVec3::splat(8.0)).unwrap();
        let (x, y) = ((i % 18) as f64 * 12.0, (i / 18) as f64 * 12.0);
        let lo = s.bodies[i].bounds.0;
        s.move_body(i, DVec3::new(x - lo.x, y - lo.y, 0.0)).unwrap();
    }
    s.camera = OrbitCamera {
        target: Vec3::new(105.0, 110.0, 4.0),
        distance: 450.0,
        yaw: -1.2,
        pitch: 0.7,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s
}

/// Zeitgrenze für ein Fenster über ein Modell mit über 2000 Flächen (Release). Gemessen im Bau
/// von TP 8 Task 4 (Median): Körper 0,8 ms (Fenster), 0,5 ms (Kreuzung), 1,2 ms (Freihand mit
/// 200 Punkten); Flächen 2,4 ms; Kanten 7,0 ms (der teuerste Fall). Grenze etwa 3 × 7 ms. Mit
/// dem Raster der Handtest-Nacharbeit (Runde 2, Vorrat 8192 Strahlen): Flächen 2,5 ms, Kanten
/// 7,9 ms; unter der Platte (`window_select_occluded_perf`) Körper/Flächen 4,6 ms, Kanten 8,1 ms.
const FIND_LIMIT: Duration = Duration::from_millis(21);

#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn window_select_perf() {
    let s = big_scene();
    let faces: usize = s.bodies.iter().map(|b| b.mesh.face_ranges.len()).sum();
    assert!(faces >= 2000, "{faces} Flächen");
    let all = Region::Rect {
        a: Vec2::new(2.0, 2.0),
        b: VIEW - Vec2::splat(2.0),
    };
    let crossing = Region::Rect {
        a: VIEW - Vec2::splat(2.0),
        b: Vec2::new(2.0, 2.0),
    };
    let lasso = Region::Lasso(
        (0..200)
            .map(|i| {
                let t = i as f32 / 200.0 * std::f32::consts::TAU;
                VIEW * 0.5 + Vec2::new(t.cos() * 900.0, t.sin() * 500.0)
            })
            .collect(),
    );
    for (name, region, filter) in [
        ("Fenster", &all, SelectFilter::default()),
        ("Kreuzung", &crossing, SelectFilter::default()),
        ("Freihand", &lasso, SelectFilter::default()),
        ("Fenster Flächen", &all, priority(Priority::Face)),
        ("Kreuzung Flächen", &crossing, priority(Priority::Face)),
        ("Fenster Kanten", &all, priority(Priority::Edge)),
        (
            "Fenster durch alles",
            &all,
            SelectFilter {
                through: true,
                ..SelectFilter::default()
            },
        ),
    ] {
        let mut times: Vec<Duration> = (0..7)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(find(&s, region, &filter));
                t.elapsed()
            })
            .collect();
        times.sort();
        let median = times[times.len() / 2];
        let n = find(&s, region, &filter).len();
        println!("{name}: Median {median:?}, {n} Treffer");
        assert!(n > 0, "{name}");
        assert!(median < FIND_LIMIT, "{name}: Median {median:?}");
    }
}

// ---- Nacharbeit aus der Abschlussprüfung ------------------------------------------------------

/// Abschlussprüfung Minor 2: Der Filter „Netzkörper“ gilt auch beim Klick (wie beim Fenster).
#[test]
fn mesh_filter_applies_to_click() {
    let mut s = AppState::new();
    let cube = planora_exchange::ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    };
    s.import_mesh("Netz", std::sync::Arc::new(cube), 20.0)
        .unwrap();
    assert!(s.is_mesh(0));
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s.frame_all();
    let at = VIEW * 0.5;
    assert!(
        s.select_click_at(at, VIEW).is_some(),
        "mit Filter: Netzkörper getroffen"
    );
    s.tools.filter.mesh_bodies = false;
    assert!(s.select_click_at(at, VIEW).is_none(), "ohne Filter: nichts");
    // Ein Fenster folgt demselben Filter.
    let all = Region::Rect {
        a: Vec2::new(2.0, 2.0),
        b: VIEW - Vec2::splat(2.0),
    };
    assert!(find(&s, &all, &s.tools.filter.clone()).is_empty());
}

/// Zeitgrenze für eine Vorschau-Rechnung samt Szenenaufbau (Abschlussprüfung Important 5): Das
/// Budget [`planora_app::select_drag::PREVIEW_BUDGET`] misst `find` und `rebuild_scene`. Bei über
/// 2000 Flächen im Modell bleibt die Vorschau für Körper und Flächen an; Kanten werden nicht
/// geprüft und liegen seit dem Raster der Handtest-Nacharbeit über dem Budget (9,3 ms), dort
/// zeigt die Vorschau bei `big_scene` also nur den Rahmen. Der Szenenaufbau mit über 1000 bzw.
/// 3000 Vorschau-Elementen ist nicht mehr quadratisch. Gemessen (Release, Median, Handtest-
/// Nacharbeit): Körper 2,1 ms, Flächen 3,7 ms, Kanten 9,3 ms für Suche und Szene; Szene allein
/// 0,6 bis 0,9 ms.
#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn window_preview_with_scene_perf() {
    use planora_app::select_drag::PREVIEW_BUDGET;
    use planora_app::selection::SelectMode;
    let mut s = big_scene();
    let to = VIEW - Vec2::splat(2.0);
    for (name, filter, budget) in [
        ("Körper", SelectFilter::default(), true),
        ("Flächen", priority(Priority::Face), true),
        ("Kanten", priority(Priority::Edge), false),
    ] {
        s.tools.filter = filter;
        let mut previews = 0;
        let mut drags: Vec<Duration> = (0..7)
            .map(|_| {
                s.drag_select = None;
                s.rebuild_scene();
                s.begin_drag_select(
                    Vec2::new(2.0, 2.0),
                    Vec2::new(3.0, 3.0),
                    VIEW,
                    SelectMode::Replace,
                );
                let t = Instant::now();
                s.drag_select_to(to, VIEW);
                let e = t.elapsed();
                previews = s.drag_preview().len();
                e
            })
            .collect();
        drags.sort();
        let drag = drags[drags.len() / 2];
        // Nur der Szenenaufbau mit allen Treffern als Vorschau.
        let found = find(
            &s,
            &Region::Rect {
                a: Vec2::new(2.0, 2.0),
                b: to,
            },
            &filter,
        );
        s.drag_select.as_mut().unwrap().picks = found.clone();
        let mut scenes: Vec<Duration> = (0..7)
            .map(|_| {
                let t = Instant::now();
                s.rebuild_scene();
                t.elapsed()
            })
            .collect();
        scenes.sort();
        let scene = scenes[scenes.len() / 2];
        println!(
            "{name}: find + Szene {drag:?} (Vorschau {previews}), Szene allein {scene:?} bei {} Treffern",
            found.len()
        );
        assert!(found.len() > 300, "{name}");
        assert!(scene < PREVIEW_BUDGET / 2, "{name}: Szene {scene:?}");
        if budget {
            assert!(drag < PREVIEW_BUDGET, "{name}: {drag:?}");
            assert_eq!(previews, found.len(), "{name}: Vorschau bleibt an");
        }
        s.drag_select = None;
    }
}

// ---- Befunde aus dem Handtest 2026-12-19 ------------------------------------------------------

/// Aufbau des Handtests: Quader 40 × 30 × 20 und Zylinder r 15, h 30 (beide mit den Vorgaben
/// von „Erzeugen“, der Zylinder also rechts daneben), Startansicht, 1920 × 1080.
fn handtest_scene() -> AppState {
    let mut s = AppState::new();
    s.create_box(DVec3::new(40.0, 30.0, 20.0)).unwrap();
    s.create_cylinder(15.0, 30.0).unwrap();
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s.camera.home();
    s.frame_all();
    s
}

/// Bildschirmrechteck um beide Körper (10 px Rand), links oben nach rechts unten.
fn around_all(s: &AppState) -> Region {
    let (min0, max0) = screen_box(s, 0);
    let (min1, max1) = screen_box(s, 1);
    Region::Rect {
        a: min0.min(min1) - Vec2::splat(10.0),
        b: max0.max(max1) + Vec2::splat(10.0),
    }
}

/// Befund 1: Die +x-Seite des Quaders ist bis auf einen schmalen Streifen zwischen Quader und
/// Zylinder verdeckt. Sie liegt ganz im Fenster und ist zu sehen, also wird sie gewählt; die
/// drei abgewandten Seiten nicht.
#[test]
fn handtest_partly_hidden_face_in_window_is_selected() {
    let s = handtest_scene();
    let got = find(&s, &around_all(&s), &priority(Priority::Face));
    assert!(got.contains(&face_at_x(&s, 0, 40.0)), "+x-Seite: {got:?}");
    assert!(!got.contains(&face_at_x(&s, 0, 0.0)), "−x-Seite: {got:?}");
    let box_faces = got
        .iter()
        .filter(|p| matches!(p, Pick::Face(f) if f.body == 0))
        .count();
    assert_eq!(box_faces, 3, "Deckel, Vorder- und rechte Seite: {got:?}");
}

/// Die Kanten von Körper 0 aus `picks` als Endpunktpaare (gerundet), sortiert.
fn edge_ends(s: &AppState, picks: &[Pick]) -> Vec<[[i64; 3]; 2]> {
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

/// Befund 2: Ein Fenster um den Quader nimmt nur die neun sichtbaren Kanten; die drei Kanten an
/// der verdeckten Ecke (0, 30, 0) nicht, auch wenn ihr anderes Ende auf dem Umriss sichtbar ist.
/// Gleich für den Kantenfilter eines Dialogfelds und die Priorität „Kante“.
#[test]
fn handtest_window_takes_only_visible_box_edges() {
    let s = handtest_scene();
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

/// Zylinder r 15, h 30 um die z-Achse, davor (bei x 20..22) zwei Platten, die ihn bis auf ein
/// waagrechtes Band z 13..17 verdecken; Blick von +x waagrecht auf die Bandmitte aus `distance`.
fn banded_cylinder(distance: f32) -> AppState {
    let mut s = AppState::new();
    s.create_cylinder(15.0, 30.0).unwrap();
    for (lo, hi) in [(-5.0, 13.0), (17.0, 35.0)] {
        s.create_box(DVec3::new(2.0, 60.0, hi - lo)).unwrap();
        let j = s.bodies.len() - 1;
        let b = s.bodies[j].bounds.0;
        s.move_body(j, DVec3::new(20.0 - b.x, -30.0 - b.y, lo - b.z))
            .unwrap();
    }
    s.camera = OrbitCamera {
        target: Vec3::new(0.0, 0.0, 15.0),
        distance,
        yaw: 0.0,
        pitch: 0.0,
        ..OrbitCamera::default()
    };
    s.camera.set_viewport(VIEW.x, VIEW.y);
    s
}

/// Runde 2, Prüferhinweis 2: Die Mantelfläche ist bis auf ein Band (gut 8 px hoch) verdeckt; die
/// Schwerpunkte ihrer Dreiecke liegen hinter den Platten. Ihre Streifendreiecke sind im Bild nur
/// etwa 5 px breit, ein Abstand von 4 px zu jeder Dreieckskante ließe keine Rasterprobe übrig;
/// es zählt nur der Abstand zum Umriss der Fläche.
#[test]
fn narrow_band_of_curved_face_is_visible() {
    let s = banded_cylinder(600.0);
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

/// `big_scene` unter einer großen Platte (z 20..22, über alle Quader): Die zugewandten Flächen,
/// Kanten und Körper darunter sind (fast) alle ganz verdeckt, jedes Element liefe also durch die
/// zweite Stufe (Raster). Prüferhinweis Runde 2: Der Vorrat `MAX_RASTER_RAYS` je `find` hält
/// die Zeitgrenze auch hier.
fn occluded_scene() -> AppState {
    let mut s = big_scene();
    s.create_box(DVec3::new(240.0, 252.0, 2.0)).unwrap();
    let j = s.bodies.len() - 1;
    let lo = s.bodies[j].bounds.0;
    s.move_body(j, DVec3::new(-10.0 - lo.x, -10.0 - lo.y, 20.0 - lo.z))
        .unwrap();
    s
}

#[test]
#[ignore = "Messtest, nur im Release sinnvoll"]
fn window_select_occluded_perf() {
    let s = occluded_scene();
    let all = Region::Rect {
        a: Vec2::new(2.0, 2.0),
        b: VIEW - Vec2::splat(2.0),
    };
    let crossing = Region::Rect {
        a: VIEW - Vec2::splat(2.0),
        b: Vec2::new(2.0, 2.0),
    };
    for (name, region, filter) in [
        ("Fenster Körper", &all, SelectFilter::default()),
        ("Fenster Flächen", &all, priority(Priority::Face)),
        ("Kreuzung Flächen", &crossing, priority(Priority::Face)),
        ("Fenster Kanten", &all, priority(Priority::Edge)),
    ] {
        let mut times: Vec<Duration> = (0..7)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(find(&s, region, &filter));
                t.elapsed()
            })
            .collect();
        times.sort();
        let median = times[times.len() / 2];
        let n = find(&s, region, &filter).len();
        println!("Platte, {name}: Median {median:?}, {n} Treffer");
        assert!(median < FIND_LIMIT, "{name}: Median {median:?}");
    }
}
