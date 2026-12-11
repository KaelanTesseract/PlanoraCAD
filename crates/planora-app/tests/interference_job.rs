//! Paarrechnung der Kollisionsprüfung (Kollision Task 3).

use planora_app::interference_job::{PairOutcome, candidate_pairs, check_pair, overlap_threshold};
use planora_feature::plane_rect::solid_bounds;
use planora_kernel::Solid;
use planora_kernel::boolean::{BoolOp, BooleanError, boolean};
use planora_kernel::primitives::{make_box, make_cylinder, make_sphere, make_torus};
use planora_math::{DMat4, DVec3, Tolerance};
use std::sync::atomic::AtomicBool;

const MASS_TOL: f64 = 1e-9;

fn boxed(size: DVec3, at: DVec3) -> Solid {
    make_box(size, &Tolerance::default())
        .unwrap()
        .transformed(&DMat4::from_translation(at))
        .unwrap()
}

fn threshold(a: &Solid, b: &Solid) -> f64 {
    overlap_threshold(solid_bounds(a).unwrap(), solid_bounds(b).unwrap())
}

fn run(a: &Solid, b: &Solid, contacts: bool) -> planora_app::interference_job::PairCheck {
    check_pair(
        a,
        b,
        contacts,
        MASS_TOL,
        threshold(a, b),
        &AtomicBool::new(false),
    )
    .expect("not cancelled")
}

#[test]
fn overlapping_boxes_give_exact_volume() {
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let b = boxed(DVec3::splat(10.0), DVec3::new(5.0, 0.0, 0.0));
    match run(&a, &b, false).outcome {
        PairOutcome::Overlap { volume, mesh } => {
            assert!((volume - 500.0).abs() < 1e-6, "volume {volume}");
            assert!(!mesh.indices.is_empty());
        }
        o => panic!("expected overlap, got {o:?}"),
    }
}

#[test]
fn contained_body_gives_inner_volume() {
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let b = boxed(DVec3::splat(2.0), DVec3::splat(4.0));
    match run(&a, &b, false).outcome {
        PairOutcome::Overlap { volume, .. } => assert!((volume - 8.0).abs() < 1e-6),
        o => panic!("expected overlap, got {o:?}"),
    }
}

#[test]
fn touching_boxes_without_option_are_clear() {
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let b = boxed(DVec3::splat(10.0), DVec3::new(10.0, 0.0, 0.0));
    assert!(matches!(run(&a, &b, false).outcome, PairOutcome::Clear));
}

#[test]
fn touching_boxes_with_option_are_contact() {
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let b = boxed(DVec3::splat(10.0), DVec3::new(10.0, 0.0, 0.0));
    match run(&a, &b, true).outcome {
        PairOutcome::Contact { outlines } => assert!(!outlines.is_empty()),
        o => panic!("expected contact, got {o:?}"),
    }
}

#[test]
fn shaft_in_hole_is_clear_without_option_and_contact_with_it() {
    let tol = Tolerance::default();
    let shaft = make_cylinder(5.0, 20.0, &tol).unwrap();
    let block = boxed(DVec3::new(30.0, 30.0, 10.0), DVec3::new(-15.0, -15.0, 5.0));
    let hole = make_cylinder(5.0, 10.0, &tol)
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::new(0.0, 0.0, 5.0)))
        .unwrap();
    let plate = boolean(&block, &hole, BoolOp::Difference, &tol).unwrap();
    assert!(matches!(
        run(&shaft, &plate, false).outcome,
        PairOutcome::Clear
    ));
    assert!(matches!(
        run(&shaft, &plate, true).outcome,
        PairOutcome::Contact { .. }
    ));
}

#[test]
fn ball_in_socket_is_clear_without_option_and_contact_with_it() {
    // Gleiche Geometrie wie `ball_in_socket` in planora-kernel/tests/contact.rs.
    let tol = Tolerance::default();
    let block = boxed(DVec3::splat(20.0), DVec3::ZERO);
    let ball = make_sphere(5.0, &tol)
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::new(10.0, 10.0, 20.0)))
        .unwrap();
    let socket = boolean(&block, &ball, BoolOp::Difference, &tol).unwrap();
    let off = run(&ball, &socket, false).outcome;
    assert!(matches!(off, PairOutcome::Clear), "{off:?}");
    match run(&ball, &socket, true).outcome {
        PairOutcome::Contact { outlines } => assert!(!outlines.is_empty()),
        o => panic!("expected contact, got {o:?}"),
    }
}

#[test]
fn disjoint_boxes_are_clear() {
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let b = boxed(DVec3::splat(10.0), DVec3::new(50.0, 0.0, 0.0));
    assert!(matches!(run(&a, &b, true).outcome, PairOutcome::Clear));
}

#[test]
fn thirty_disjoint_boxes_have_no_candidates() {
    let bounds: Vec<(DVec3, DVec3)> = (0..30)
        .map(|i| {
            let x = f64::from(i) * 15.0;
            (DVec3::new(x, 0.0, 0.0), DVec3::new(x + 10.0, 10.0, 10.0))
        })
        .collect();
    assert!(candidate_pairs(&bounds, 1e-6).is_empty());
    // Berührende Rahmen sind Kandidaten.
    let touching = [
        (DVec3::ZERO, DVec3::splat(10.0)),
        (DVec3::new(10.0, 0.0, 0.0), DVec3::new(20.0, 10.0, 10.0)),
    ];
    assert_eq!(candidate_pairs(&touching, 1e-6), vec![(0, 1)]);
}

#[test]
fn cancel_flag_returns_none() {
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let b = boxed(DVec3::splat(10.0), DVec3::new(5.0, 0.0, 0.0));
    let cancel = AtomicBool::new(true);
    assert!(check_pair(&a, &b, true, MASS_TOL, threshold(&a, &b), &cancel).is_none());
}

#[test]
fn cylinder_on_box_with_tangent_rim_is_a_contact() {
    let tol = Tolerance::default();
    let a = boxed(DVec3::splat(10.0), DVec3::ZERO);
    let cyl = make_cylinder(5.0, 10.0, &tol)
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::new(5.0, 5.0, 10.0)))
        .unwrap();
    // Der Zylinderboden liegt auf der Quaderfläche, sein Rand berührt alle vier Kanten
    // tangential. Früher lieferte der Kern dafür AmbiguousContact; seit die Krümmung tangential
    // abgehende Schnittkurven ordnet, rechnet er die Lage: kein gemeinsames Volumen. Eine
    // Berührlage, für die der Kern beim Schneiden noch AmbiguousContact meldet, gibt es nicht
    // mehr verlässlich; den Weg dafür prüfen `ambiguous_contact_with_hit_is_*` in
    // interference_job.rs.
    assert!(matches!(
        boolean(&a, &cyl, BoolOp::Intersection, &tol),
        Err(BooleanError::EmptyResult)
    ));
    assert!(matches!(run(&a, &cyl, false).outcome, PairOutcome::Clear));
    assert!(matches!(
        run(&a, &cyl, true).outcome,
        PairOutcome::Contact { .. }
    ));
}

#[test]
fn ring_in_groove_is_contact_with_option_and_clear_without() {
    let tol = Tolerance::default();
    let ring = || {
        make_torus(10.0, 2.0)
            .transformed(&DMat4::from_translation(DVec3::new(20.0, 20.0, 10.0)))
            .unwrap()
    };
    let block = boxed(DVec3::new(40.0, 40.0, 10.0), DVec3::ZERO);
    let block = boolean(&block, &ring(), BoolOp::Difference, &tol).unwrap();
    let with = run(&block, &ring(), true);
    assert!(matches!(with.outcome, PairOutcome::Contact { .. }));
    assert!(!with.contact_unsupported);
    assert!(matches!(
        run(&block, &ring(), false).outcome,
        PairOutcome::Clear
    ));
}

#[test]
fn pin_in_large_block_counts_and_large_touching_faces_do_not() {
    let tol = Tolerance::default();
    let block = boxed(DVec3::new(1000.0, 1000.0, 100.0), DVec3::ZERO);
    // Stift r = 0,5, Länge 10, steckt 1 mm tief im Block (z = 99 … 109).
    let pin = make_cylinder(0.5, 10.0, &tol)
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::new(500.0, 500.0, 99.0)))
        .unwrap();
    match run(&block, &pin, false).outcome {
        PairOutcome::Overlap { volume, .. } => {
            let want = std::f64::consts::PI * 0.25;
            assert!((volume - want).abs() < 1e-6, "volume {volume}");
        }
        o => panic!("expected overlap, got {o:?}"),
    }
    // Zwei große Blöcke Fläche an Fläche: Berührung, keine Überlappung.
    let top = boxed(
        DVec3::new(1000.0, 1000.0, 100.0),
        DVec3::new(0.0, 0.0, 100.0),
    );
    assert!(matches!(
        run(&block, &top, false).outcome,
        PairOutcome::Clear
    ));
    assert!(matches!(
        run(&block, &top, true).outcome,
        PairOutcome::Contact { .. }
    ));
}

#[test]
fn large_blocks_overlapping_by_a_hundredth_count() {
    let a = boxed(DVec3::new(1000.0, 1000.0, 100.0), DVec3::ZERO);
    let b = boxed(
        DVec3::new(1000.0, 1000.0, 100.0),
        DVec3::new(0.0, 0.0, 99.99),
    );
    match run(&a, &b, false).outcome {
        PairOutcome::Overlap { volume, .. } => {
            assert!((volume - 1e4).abs() < 1e-2, "volume {volume}");
        }
        o => panic!("expected overlap, got {o:?}"),
    }
}
