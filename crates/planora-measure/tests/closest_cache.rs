//! Zwischenspeicher der Grobstücke beim Abstand. Eigene Testdatei: Zähler und Zwischenspeicher
//! gelten prozessweit, parallel laufende Messungen anderer Tests würden mitzählen oder Einträge
//! verdrängen. Hier steht deshalb nur ein Test.

use planora_kernel::primitives::make_box;
use planora_kernel::{AnalyticKernel, Kernel, Solid};
use planora_math::{DMat4, DVec3, Tolerance};
use planora_measure::{Element, built_faces_for_tests, closest, warm};
use std::sync::Arc;

fn never() -> bool {
    false
}

fn cube_at(size: f64, at: DVec3) -> Element {
    let s: Solid = make_box(DVec3::splat(size), &Tolerance::default()).unwrap();
    let s = AnalyticKernel::default()
        .transform(&s, &DMat4::from_translation(at))
        .unwrap();
    Element::Body { solid: Arc::new(s) }
}

/// Review-Fokus 3: zwei Würfel mit 0,01 mm Kante und 0,005 mm Spalt bei x = 5e4. Die Messung ist
/// genau (keine falsche Berührung), und nach dem Vorwärmen beider Körper baut sie keine
/// Grobstücke neu (Sehne je Element, gleicher Schlüssel wie beim Vorwärmen).
#[test]
fn far_and_tiny_bodies_measure_exactly_and_reuse_the_cache() {
    let a = cube_at(0.01, DVec3::new(5e4, 0.0, 0.0));
    let b = cube_at(0.01, DVec3::new(5e4 + 0.015, 0.0, 0.0));
    let before_warm = built_faces_for_tests();
    warm(&a, &never).unwrap();
    warm(&b, &never).unwrap();
    let before = built_faces_for_tests();
    assert_eq!(before - before_warm, 12, "warm builds every face");
    let c = closest(&a, &b, &never).unwrap();
    assert!((c.distance - 0.005).abs() < 1e-9, "{c:?}");
    assert_eq!(built_faces_for_tests() - before, 0);
}
