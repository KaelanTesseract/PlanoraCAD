//! Körper, die sich nur an einer geraden Kante berühren (TP 5a): Masse bleibt exakt.

use planora_kernel::topology::nonmanifold_edges;
use planora_kernel::*;
use planora_math::*;
use planora_measure::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn cube(size: f64) -> Solid {
    k().make_box(DVec3::splat(size)).unwrap()
}

fn never() -> bool {
    false
}

#[test]
fn edge_touching_union_mass_is_exact() {
    let b = k()
        .transform(
            &cube(10.0),
            &DMat4::from_translation(DVec3::new(10.0, 10.0, 0.0)),
        )
        .unwrap();
    let s = k().boolean(&cube(10.0), &b, BoolOp::Union).unwrap();
    assert_eq!(nonmanifold_edges(&s).len(), 1);
    let m = mass_properties(&s, 1e-6, &never).unwrap();
    assert!((m.volume - 2000.0).abs() < 1e-6, "{}", m.volume);
    assert!((m.area - 1200.0).abs() < 1e-6, "{}", m.area);
    assert!((m.centroid - DVec3::new(10.0, 10.0, 5.0)).length() < 1e-6);
    assert!(m.reached);
}
