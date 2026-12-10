//! Laufzeit von `closest` (nur im Release sinnvoll):
//! `cargo test -p planora-measure --release --test closest_perf -- --ignored --nocapture`.
//! Ziele: einfache Paare < 20 ms (warm); Körper–Körper je 490 Flächen kalt < 150 ms (Grobnetz
//! wird erst gebaut) und warm < 50 ms (Grobnetz je Fläche aus dem Zwischenspeicher).

use planora_kernel::primitives::{make_box, make_sphere};
use planora_kernel::{AnalyticKernel, Kernel, Profile, ProfileLoop, Solid, extrude};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, TAU, Tolerance};
use planora_measure::{Element, closest, meshed_faces_for_tests};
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

/// Platte wie [`plate`], aber mit Löchern aus Freiform-Ellipsen (Halbachsen 2,5 und 1,5): Ränder
/// und Lochmäntel sind NURBS (Lote auf Freiformkanten tasten fein ab).
fn freeform_plate(n: usize) -> Solid {
    let w = 10.0 * n as f64;
    let holes = (0..n)
        .flat_map(|i| (0..n).map(move |j| (i, j)))
        .map(|(i, j)| {
            let c = DVec3::new(5.0 + 10.0 * i as f64, 5.0 + 10.0 * j as f64, 0.0);
            let e = NurbsCurve::elliptic_arc(c, DVec3::X * 2.5, DVec3::Y * 1.5, 0.0, TAU).unwrap();
            ProfileLoop::nurbs_loop(e).unwrap()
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

/// Median der Laufzeiten.
fn median(mut t: Vec<Duration>) -> Duration {
    t.sort();
    t[t.len() / 2]
}

/// Kalt: Median aus 5 Läufen, jeder mit frisch kopierten Körpern (neue `Arc`s, also nichts im
/// Zwischenspeicher). Warm: Median aus 5 Läufen auf denselben `Arc`s nach einem ersten Lauf.
fn cold_warm(name: &str, a: &Solid, b: &Solid, expected: f64) -> (Duration, Duration) {
    let check = |c: planora_measure::Closest| {
        assert!(
            (c.distance - expected).abs() < 1e-9,
            "{name}: {} instead of {expected}",
            c.distance
        );
    };
    let mut cold = Vec::new();
    for _ in 0..5 {
        let (ea, eb) = (body(moved(a, DVec3::ZERO)), body(moved(b, DVec3::ZERO)));
        let meshed = meshed_faces_for_tests();
        let t = Instant::now();
        let c = closest(&ea, &eb, &|| false).unwrap();
        cold.push(t.elapsed());
        eprintln!(
            "  {name}: {} Flächen vernetzt",
            meshed_faces_for_tests() - meshed
        );
        check(c);
    }
    let (ea, eb) = (body(a.clone()), body(b.clone()));
    check(closest(&ea, &eb, &|| false).unwrap());
    let warm: Vec<Duration> = (0..5)
        .map(|_| {
            let t = Instant::now();
            let c = closest(&ea, &eb, &|| false).unwrap();
            let dt = t.elapsed();
            check(c);
            dt
        })
        .collect();
    let (cold, warm) = (median(cold), median(warm));
    eprintln!("{name}: kalt {cold:?}, warm {warm:?}");
    (cold, warm)
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn bodies_with_490_faces_cold_150_warm_50_ms() {
    // 22 x 22 Bohrungen: 484 Bohrungsflächen + 6 = 490 Flächen je Körper
    let a = plate(22);
    let faces = a.faces.len();
    assert_eq!(faces, 490);
    let (cold_limit, warm_limit) = (Duration::from_millis(150), Duration::from_millis(50));

    // nebeneinander, 5 mm Spalt
    let b = moved(&a, DVec3::new(225.0, 0.0, 0.0));
    let (cold, warm) = cold_warm("Platte–Platte nebeneinander", &a, &b, 5.0);
    assert!(cold < cold_limit, "side by side cold {cold:?}");
    assert!(warm < warm_limit, "side by side warm {warm:?}");

    // übereinander, 3 mm Spalt, seitlich versetzt (Bohrungen nicht fluchtend)
    let b = moved(&a, DVec3::new(3.0, 4.0, 8.0));
    let (cold, warm) = cold_warm("Platte–Platte übereinander", &a, &b, 3.0);
    assert!(cold < cold_limit, "stacked cold {cold:?}");
    assert!(warm < warm_limit, "stacked warm {warm:?}");
}

/// Auflage aus Task 4: Lote nahe Freiformkanten tasten bis 4096-fach ab; die Tempoziele gelten
/// trotzdem. Platten mit 22 x 22 Löchern aus Freiform-Ellipsen, so dass Lote auf die Lochränder
/// fallen (übereinander, Löcher versetzt; nebeneinander).
#[test]
#[ignore = "Laufzeit, nur im Release"]
fn freeform_edges_cold_150_warm_50_ms() {
    let a = freeform_plate(22);
    assert_eq!(a.faces.len(), 490);
    let (cold_limit, warm_limit) = (Duration::from_millis(150), Duration::from_millis(50));
    for (name, by, d) in [
        (
            "Freiform-Platten nebeneinander",
            DVec3::new(225.0, 0.0, 0.0),
            5.0,
        ),
        (
            "Freiform-Platten übereinander",
            DVec3::new(3.0, 4.0, 8.0),
            3.0,
        ),
    ] {
        let b = moved(&a, by);
        let (cold, warm) = cold_warm(name, &a, &b, d);
        assert!(cold < cold_limit, "{name}: cold {cold:?}");
        assert!(warm < warm_limit, "{name}: warm {warm:?}");
    }
}
