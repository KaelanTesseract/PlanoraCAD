//! Laufzeit der genauen Hülle bei vielen Kugel- und Torusflächen mit NURBS-Rand (TP 10 Rest,
//! Task 7). Nur im Release:
//! `cargo nextest run --release -p planora-kernel --run-ignored only -E 'test(/^bounds_timing::/)' --no-capture`

use planora_kernel::boolean::{BoolOp, boolean};
use planora_kernel::bounds::exact_bounds;
use planora_kernel::primitives::{make_box, make_sphere, make_torus};
use planora_kernel::*;
use planora_math::{DMat4, DVec3, Tolerance};
use std::time::Instant;

/// Platte 100 × 100 × 10, aus der ein Raster 10 × 10 sich überschneidender Kugeln (r = 6, Raster
/// 10) und ebenso vieler Ringe (R = 5, r = 2,5, etwas tiefer) herausgeschnitten ist. Wo Kugeln
/// und Ringe einander schneiden, sind die Kanten NURBS-Kurven. Eine Ring-Operation, die der Kern
/// ablehnt (tangential berührende Nachbarringe), wird übersprungen; das Ergebnis bleibt gültig.
fn dished_plate(tol: &Tolerance) -> Solid {
    let mut body = make_box(DVec3::new(100.0, 100.0, 10.0), tol).unwrap();
    let at = |x: f64, y: f64, z: f64| DMat4::from_translation(DVec3::new(x, y, z));
    for i in 0..10 {
        for j in 0..10 {
            let (x, y) = (10.0 * i as f64, 10.0 * j as f64);
            let sphere = make_sphere(6.0, tol)
                .unwrap()
                .transformed(&at(x + 5.0, y + 5.0, 10.0))
                .unwrap();
            body = boolean(&body, &sphere, BoolOp::Difference, tol).unwrap();
            let ring = make_torus(5.0, 2.5).transformed(&at(x, y, 8.0)).unwrap();
            if let Ok(b) = boolean(&body, &ring, BoolOp::Difference, tol) {
                body = b;
            }
        }
    }
    body
}

fn median(mut ms: Vec<f64>) -> f64 {
    ms.sort_by(|a, b| a.total_cmp(b));
    ms[ms.len() / 2]
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn exact_bounds_many_curved_faces() {
    let tol = Tolerance::default();
    let built = Instant::now();
    let body = dished_plate(&tol);
    let build_ms = built.elapsed().as_secs_f64() * 1e3;

    let curved = body
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Sphere { .. } | Surface::Torus { .. }))
        .count();
    let nurbs_edges = body
        .edges
        .iter()
        .filter(|(_, e)| matches!(e.curve, Curve::Nurbs(_)))
        .count();
    assert!(curved >= 200, "only {curved} sphere/torus faces");
    assert!(nurbs_edges >= 100, "only {nurbs_edges} NURBS edges");

    let start = Instant::now();
    let cold = exact_bounds(&body, &[], &tol).expect("bounds");
    let cold_ms = start.elapsed().as_secs_f64() * 1e3;
    let warm: Vec<f64> = (0..10)
        .map(|_| {
            let start = Instant::now();
            let b = exact_bounds(&body, &[], &tol).expect("bounds");
            std::hint::black_box(&b);
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let med = median(warm);
    eprintln!(
        "exact_bounds: {} faces ({curved} sphere/torus), {} edges ({nurbs_edges} NURBS), \
         cold {cold_ms:.2} ms, median of 10 {med:.2} ms (body build {build_ms:.0} ms), exact={}",
        body.faces.iter().count(),
        body.edges.iter().count(),
        cold.exact
    );
    assert!(
        cold_ms < 100.0 && med < 100.0,
        "hull too slow: cold {cold_ms:.2} ms, median {med:.2} ms"
    );
}
