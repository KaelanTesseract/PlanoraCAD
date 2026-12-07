//! Abbruch Boolescher Operationen über ein Flag (`boolean_cancellable`).

use planora_kernel::boolean::{BooleanError, boolean, boolean_cancellable};
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, ProfileLoop, Segment, Solid, revolve};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Zwei sich überlappende Quader.
fn two_boxes() -> (Solid, Solid) {
    let k = AnalyticKernel::default();
    let a = k.make_box(DVec3::splat(4.0)).unwrap();
    let b = k
        .transform(
            &k.make_box(DVec3::splat(4.0)).unwrap(),
            &DMat4::from_translation(DVec3::new(2.0, 1.0, 1.0)),
        )
        .unwrap();
    (a, b)
}

/// Pseudozufallszahl in [0, 1) (lineare Kongruenz, fester Startwert).
fn lcg(s: &mut u64) -> f64 {
    *s = s
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*s >> 11) as f64) / ((1u64 << 53) as f64)
}

/// Drehkörper aus einem Spline durch 39 Punkte (wie in `nurbs_budget`).
fn spline_vase() -> Solid {
    let n = 39;
    let mut s = 7;
    let pts: Vec<DVec3> = (0..n)
        .map(|i| {
            DVec3::new(
                3.0 + 5.0 * lcg(&mut s),
                10.0 * i as f64 / (n - 1) as f64,
                0.0,
            )
        })
        .collect();
    let params: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let spline = NurbsCurve::natural_cubic(&pts, &params).unwrap();
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(pts[0].x, 0.0),
            },
            Segment::Nurbs {
                curve: Arc::new(spline),
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    };
    revolve(
        &chain,
        &Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
        &Tolerance::default(),
    )
    .unwrap()
}

fn crossing_cylinder() -> Solid {
    let k = AnalyticKernel::default();
    k.transform(
        &k.make_cylinder(2.0, 30.0).unwrap(),
        &(DMat4::from_translation(DVec3::new(-15.0, 5.0, 0.0)) * DMat4::from_rotation_y(PI / 2.0)),
    )
    .unwrap()
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-6, &|| false)
        .unwrap()
        .volume
}

#[test]
fn cancel_set_before_start_returns_cancelled() {
    let (a, b) = two_boxes();
    let flag = AtomicBool::new(true);
    let r = boolean_cancellable(&a, &b, BoolOp::Union, &Tolerance::default(), &flag);
    assert_eq!(r.map(|_| ()), Err(BooleanError::Cancelled));
}

#[test]
fn cancel_not_set_gives_same_result_as_boolean() {
    let (a, b) = two_boxes();
    let tol = Tolerance::default();
    let flag = AtomicBool::new(false);
    for op in [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection] {
        let x = boolean_cancellable(&a, &b, op, &tol, &flag).unwrap();
        let y = boolean(&a, &b, op, &tol).unwrap();
        assert_eq!(x.faces.len(), y.faces.len(), "{op:?}");
        assert!((volume(&x) - volume(&y)).abs() < 1e-9, "{op:?}");
    }
}

#[test]
fn cancel_during_freeform_operation_stops_early() {
    let (a, b) = (spline_vase(), crossing_cylinder());
    let flag = AtomicBool::new(false);
    let start = Instant::now();
    let r = std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(50));
            flag.store(true, Ordering::Relaxed);
        });
        boolean_cancellable(&a, &b, BoolOp::Union, &Tolerance::default(), &flag)
    });
    assert_eq!(r.map(|_| ()), Err(BooleanError::Cancelled));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn cancelled_run_leaves_no_flag_behind() {
    let (a, b) = two_boxes();
    let tol = Tolerance::default();
    let flag = AtomicBool::new(true);
    let r = boolean_cancellable(&a, &b, BoolOp::Union, &tol, &flag);
    assert_eq!(r.map(|_| ()), Err(BooleanError::Cancelled));
    // Das Flag gilt nur für den abgebrochenen Lauf, nicht für spätere im selben Thread.
    assert!(boolean(&a, &b, BoolOp::Union, &tol).is_ok());
}
