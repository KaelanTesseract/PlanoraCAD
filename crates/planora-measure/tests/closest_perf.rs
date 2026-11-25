//! Laufzeit von `closest` (nur im Release sinnvoll):
//! `cargo test -p planora-measure --release --test closest_perf -- --ignored --nocapture`.
//! Ziele (Spezifikation 8.4): einfache Paare < 20 ms, Körper–Körper je ~500 Flächen < 300 ms;
//! geprüft wird die warme Zeit (Grobnetz zwischengespeichert), die kalte wird ausgegeben.

use planora_kernel::primitives::{make_box, make_sphere};
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop, Solid, extrude};
use planora_math::{DMat4, DVec2, DVec3, Frame, Tolerance};
use planora_measure::{Element, closest};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn moved(s: &Solid, by: DVec3) -> Solid {
    AnalyticKernel::default()
        .transform(s, &DMat4::from_translation(by))
        .unwrap()
}

/// Platte `n · 10` mm im Quadrat, 5 mm dick, mit `n x n` Bohrungen r = 2 im Raster 10 mm.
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

/// Misst zweimal: kalt (Grobnetz wird erst gebaut) und warm (Grobnetz je Fläche aus dem
/// Zwischenspeicher, wie bei wiederholtem Messen derselben Körper). Gibt die warme Zeit zurück.
fn timed(name: &str, a: &Element, b: &Element, expected: f64) -> Duration {
    let mut times = Vec::new();
    for _ in 0..2 {
        let t = Instant::now();
        let c = closest(a, b, &|| false).unwrap();
        times.push(t.elapsed());
        assert!(
            (c.distance - expected).abs() < 1e-9,
            "{name}: {} statt {expected}",
            c.distance
        );
    }
    eprintln!("{name}: kalt {:?}, warm {:?}", times[0], times[1]);
    times[1]
}

fn body(s: Solid) -> Element {
    Element::Body { solid: Arc::new(s) }
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn simple_pairs_under_20_ms() {
    let tol = Tolerance::default();
    let cube = make_box(DVec3::splat(10.0), &tol).unwrap();
    let limit = Duration::from_millis(20);

    let dt = timed(
        "Würfel–Würfel",
        &body(cube.clone()),
        &body(moved(&cube, DVec3::new(25.0, 0.0, 0.0))),
        15.0,
    );
    assert!(dt < limit);

    let sphere = make_sphere(5.0, &tol).unwrap();
    let dt = timed(
        "Kugel–Würfel",
        &body(sphere),
        &body(moved(&cube, DVec3::new(-5.0, -5.0, 10.0))),
        5.0,
    );
    assert!(dt < limit);

    // Platte 100 x 100 mit 100 Bohrungen gegen Kugel r = 5, Mitte 8 mm über der Deckfläche
    let sphere = moved(
        &make_sphere(5.0, &tol).unwrap(),
        DVec3::new(47.0, 52.0, 13.0),
    );
    let dt = timed(
        "Platte mit 100 Bohrungen–Kugel",
        &body(plate(10)),
        &body(sphere),
        3.0,
    );
    assert!(dt < limit);
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn bodies_with_500_faces_under_300_ms() {
    // 22 x 22 Bohrungen: 484 Bohrungsflächen + 6 = 490 Flächen je Körper
    let a = plate(22);
    let faces = a.faces.len();
    eprintln!("Flächen je Körper: {faces}");
    assert!(faces >= 480);
    let limit = Duration::from_millis(300);

    // nebeneinander, 5 mm Spalt
    let b = moved(&a, DVec3::new(225.0, 0.0, 0.0));
    let dt = timed(
        "Platte–Platte nebeneinander",
        &body(a.clone()),
        &body(b),
        5.0,
    );
    assert!(dt < limit);

    // übereinander, 3 mm Spalt, seitlich versetzt (Bohrungen nicht fluchtend)
    let b = moved(&a, DVec3::new(3.0, 4.0, 8.0));
    let dt = timed("Platte–Platte übereinander", &body(a), &body(b), 3.0);
    assert!(dt < limit);
}
