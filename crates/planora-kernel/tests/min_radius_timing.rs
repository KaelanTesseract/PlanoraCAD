//! Tempo der Schrankensuche für den kleinsten Radius (TP 10 Paket 3, Task 4). Nur im Release:
//! `cargo nextest run -p planora-kernel --release --run-ignored only -E 'test(=min_radius_timing::bounded_search_on_filleted_nurbs_body)'`.

use planora_kernel::boolean::face_geom;
use planora_kernel::curvature::min_radius;
use planora_kernel::curvature_bound::{BOUND_REL, nurbs_max_curvature_bounded};
use planora_kernel::*;
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, Frame, TAU};
use std::sync::Arc;
use std::time::Instant;

/// Platte 5 mm hoch, deren Umriss aus `n` nach außen gewölbten Rundungen r = 1 auf einem Kreis
/// R = 50 besteht. Jede Rundung ist ein rationaler NURBS-Bogen (wie `nurbs_arc` in
/// `blend_freeform.rs`); ausgetragen wird daraus je eine rationale NURBS-Wand mit überall gleicher
/// Krümmung wie eine Rundungsfläche, also der aufwendigste Fall der Schrankensuche.
fn lobed_plate(n: usize) -> Solid {
    let (big, r) = (50.0, 1.0);
    let at = |i: usize| {
        let t = TAU * i as f64 / n as f64;
        DVec2::new(big * t.cos(), big * t.sin())
    };
    let segments = (0..n)
        .map(|i| {
            let (a, b) = (at(i), at(i + 1));
            let mid = 0.5 * (a + b);
            let half = 0.5 * (b - a).length();
            let center = mid - mid.normalize() * (r * r - half * half).sqrt();
            let x = a - center;
            let y = DVec2::new(-x.y, x.x);
            let sweep = 2.0 * (half / r).asin();
            let arc = NurbsCurve::elliptic_arc(
                center.extend(0.0),
                x.extend(0.0),
                y.extend(0.0),
                0.0,
                sweep,
            )
            .unwrap();
            Segment::Nurbs {
                curve: Arc::new(arc),
            }
        })
        .collect();
    let profile = Profile {
        outer: ProfileLoop {
            start: at(0),
            segments,
        },
        holes: vec![],
    };
    AnalyticKernel::default()
        .extrude(&profile, &Frame::WORLD, 5.0)
        .unwrap()
}

#[test]
#[ignore = "Laufzeit, nur im Release"]
fn bounded_search_on_filleted_nurbs_body() {
    let s = lobed_plate(200);
    let nurbs = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        .count();
    assert_eq!(nurbs, 200);
    let start = Instant::now();
    let r = min_radius(&s, &[], &|| false)
        .unwrap()
        .expect("curved body");
    let secs = start.elapsed().as_secs_f64();
    eprintln!("min radius bounded search: {secs:.3} s for {nurbs} NURBS faces");
    let radius = r.radius().expect("radius");
    assert!((radius - 1.0).abs() <= 0.01, "radius {radius}");
    // Die Schranke wird erreicht (Stichprobe über einige Wände).
    for (id, _) in s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
        .step_by(40)
    {
        let b = nurbs_max_curvature_bounded(&face_geom(&s, id), BOUND_REL, &|| false)
            .unwrap()
            .expect("curved wall");
        assert!(b.upper <= b.value * (1.0 + BOUND_REL), "{b:?}");
    }
}
