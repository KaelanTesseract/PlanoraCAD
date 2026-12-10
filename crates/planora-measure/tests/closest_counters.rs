//! Grobnetz je Fläche und Lote der genauen Stufe, über die Testzähler
//! (`meshed_faces_for_tests`, `foot_stats_for_tests`). Eigene Testdatei: Zähler und
//! Zwischenspeicher gelten prozessweit; die Tests hier laufen nacheinander (gemeinsame Sperre),
//! damit keiner die Zuwächse des anderen mitzählt.

use planora_kernel::primitives::make_box;
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop, Solid, extrude};
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use planora_measure::{Element, closest, foot_stats_for_tests, meshed_faces_for_tests, warm};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn never() -> bool {
    false
}

/// Platte `n · 10` mm im Quadrat, 5 mm dick, mit `n x n` Bohrungen r = 2 (wie in `closest_perf`).
fn plate(n: usize) -> Solid {
    let w = 10.0 * n as f64;
    let holes = (0..n)
        .flat_map(|i| (0..n).map(move |j| (i, j)))
        .map(|(i, j)| {
            ProfileLoop::circle(
                DVec2::new(5.0 + 10.0 * i as f64, 5.0 + 10.0 * j as f64),
                2.0,
            )
        })
        .collect();
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(w, w)),
        holes,
    };
    extrude(&profile, &Frame::WORLD, 5.0, &Tolerance::default()).unwrap()
}

fn moved(s: &Solid, by: DVec3) -> Solid {
    AnalyticKernel::default()
        .transform(s, &DMat4::from_translation(by))
        .unwrap()
}

/// Lochplatte 22 x 22: Eine Fläche gegen einen Punkt vernetzt nur diese Fläche.
#[test]
fn measuring_one_face_meshes_only_that_face() {
    let _guard = serial();
    let solid = Arc::new(plate(22));
    let face = solid.faces.iter().map(|(id, _)| id).nth(7).unwrap();
    let el = Element::Face {
        solid: solid.clone(),
        face,
    };
    let before = meshed_faces_for_tests();
    let c = closest(&el, &Element::Point(DVec3::new(-3.0, -4.0, -20.0)), &never).unwrap();
    assert!(c.distance.is_finite());
    assert_eq!(meshed_faces_for_tests() - before, 1);
}

/// Z-10a-6: `warm` vernetzt jede Fläche des Körpers; das folgende Messen vernetzt nichts mehr.
#[test]
fn warm_fills_the_cache_for_every_face() {
    let _guard = serial();
    let a = plate(3);
    let faces = a.faces.len();
    let b = moved(&a, DVec3::new(0.0, 0.0, 9.0));
    let (ea, eb) = (
        Element::Body { solid: Arc::new(a) },
        Element::Body { solid: Arc::new(b) },
    );
    let before = meshed_faces_for_tests();
    warm(&ea, &never).unwrap();
    assert_eq!(meshed_faces_for_tests() - before, faces);
    warm(&eb, &never).unwrap();
    let before = meshed_faces_for_tests();
    let c = closest(&ea, &eb, &never).unwrap();
    assert!((c.distance - 4.0).abs() < 1e-9, "{c:?}");
    assert_eq!(meshed_faces_for_tests() - before, 0);
}

/// Zwei Quader Fläche an Fläche mit 1 mm Spalt: Das wechselweise Lot fällt ein schon bekanntes
/// Lot nicht neu.
#[test]
fn refine_reuses_known_feet() {
    let _guard = serial();
    let tol = Tolerance::default();
    let a = make_box(DVec3::splat(10.0), &tol).unwrap();
    let b = moved(&a, DVec3::new(11.0, 0.0, 0.0));
    let before = foot_stats_for_tests();
    let c = closest(
        &Element::Body { solid: Arc::new(a) },
        &Element::Body { solid: Arc::new(b) },
        &never,
    )
    .unwrap();
    assert!((c.distance - 1.0).abs() < 1e-12, "{c:?}");
    let after = foot_stats_for_tests();
    assert!(after.0 > before.0, "no foot computed");
    assert!(
        after.1 > before.1,
        "no foot reused: {before:?} -> {after:?}"
    );
}
