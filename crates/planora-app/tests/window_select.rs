//! TP 8 Task 4: Fenster- und Freihandauswahl als reine Geometrie (Spec §5.3). Links nach rechts
//! nimmt nur ganz Umschlossenes, rechts nach links (Kreuzung) alles Berührte; die gröbste erlaubte
//! Art gewinnt (Körper vor Flächen); Verdecktes nur mit „Durch alles wählen“; Punkte hinter der
//! Kamera sind nie umschlossen. Ohne Fenster, 1920×1080. Perspektivisch; dieselben Fälle
//! parallel in `window_select_ortho.rs` (gemeinsam in `window_common`).

use glam::{Vec2, Vec3};
use planora_app::select_filter::{Priority, SelectFilter};
use planora_app::state::AppState;
use planora_app::window_select::Region;
use planora_render::{OrbitCamera, Pick, Projection};
use std::time::{Duration, Instant};

mod window_common;
use window_common::*;

const P: Projection = Projection::Perspective;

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
    window_common::window_left_to_right_takes_enclosed_body_only(P);
}

#[test]
fn crossing_takes_touched_bodies() {
    window_common::crossing_takes_touched_bodies(P);
}

#[test]
fn face_priority_window_gives_faces_not_body() {
    window_common::face_priority_window_gives_faces_not_body(P);
}

#[test]
fn hidden_faces_need_select_through() {
    window_common::hidden_faces_need_select_through(P);
}

#[test]
fn lasso_same_rules_as_rect() {
    window_common::lasso_same_rules_as_rect(P);
}

#[test]
fn sketch_curves_and_planes_by_window() {
    window_common::sketch_curves_and_planes_by_window(P);
}

#[test]
fn nan_camera_returns_empty() {
    window_common::nan_camera_returns_empty(P);
}

#[test]
fn body_behind_camera_never_enclosed() {
    let mut s = scene(P);
    // Auge bei (45, −5, 10), Blick nach −x: Körper 0 liegt ganz vor der Kamera, Körper 1
    // (x 40..60) zum größten Teil dahinter.
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(Vec3::new(35.0, -5.0, 10.0), 10.0, 0.0, 0.0);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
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
    s.camera_mut().target = Vec3::new(25.0, 10.0, 10.0);
    s.camera_mut().distance = 10.0;
    let got = find(&s, &huge, &filter);
    assert!(!got.contains(&Pick::Body(1)), "{got:?}");
    let got = find(&s, &crossing, &filter);
    assert!(!got.contains(&Pick::Body(1)), "{got:?}");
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
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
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

#[test]
fn handtest_partly_hidden_face_in_window_is_selected() {
    window_common::handtest_partly_hidden_face_in_window_is_selected(P);
}

#[test]
fn handtest_window_takes_only_visible_box_edges() {
    window_common::handtest_window_takes_only_visible_box_edges(P);
}

#[test]
fn narrow_band_of_curved_face_is_visible() {
    window_common::narrow_band_of_curved_face_is_visible(P);
}

// ---- Klick und Malen (TP 8 Etappe 2 Task 8) --------------------------------------------------

#[test]
fn click_selects_front_face() {
    window_common::click_selects_front_face(P);
}

#[test]
fn paint_collects_faces_under_path() {
    window_common::paint_collects_faces_under_path(P);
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
