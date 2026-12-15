//! Klemmkanten sind scharfe Kanten (TP 5a).

use planora_kernel::curvature::sharp_edges;
use planora_kernel::topology::nonmanifold_edges;
use planora_kernel::*;
use planora_math::*;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

#[test]
fn pinch_edge_is_sharp() {
    let a = k().make_box(DVec3::splat(10.0)).unwrap();
    let b = k()
        .transform(&a, &DMat4::from_translation(DVec3::new(10.0, 10.0, 0.0)))
        .unwrap();
    let s = k().boolean(&a, &b, BoolOp::Union).unwrap();
    let pinch = nonmanifold_edges(&s);
    assert_eq!(pinch.len(), 1);
    let sharp = sharp_edges(&s, &|| false).unwrap();
    assert!(sharp.contains(&pinch[0]));
    // Alle 23 Kanten: 22 gewöhnliche (scharf) + Klemmkante; ohne Schlitze/Ecken-Schleifen hier alle scharf.
    assert_eq!(sharp.len(), s.edges.len());
}
