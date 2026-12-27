//! Arbeitsgrenze der Booleschen Operationen mit Freiformflächen (Review, I2): Ein Drehkörper aus
//! einem Skizzen-Spline mit vielen Punkten gegen einen Zylinder darf nicht beliebig lange rechnen.
//! Die Grenze zählt NURBS-Auswertungen, nicht Zeit; das Ergebnis ist bei jedem Lauf gleich.

use planora_kernel::boolean::{
    BooleanError, MAX_FREEFORM_EVALUATIONS, boolean, boolean_limited, evaluation_limit,
    legacy_paths_for_tests, too_expensive,
};
use planora_kernel::{AnalyticKernel, BoolOp, Kernel, ProfileLoop, Segment, Solid, revolve};
use planora_math::nurbs::{NurbsCurve, evaluations};
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Pseudozufallszahl in [0, 1) (lineare Kongruenz, fester Startwert).
fn lcg(s: &mut u64) -> f64 {
    *s = s
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    ((*s >> 11) as f64) / ((1u64 << 53) as f64)
}

/// Drehkörper um die y-Achse der Skizze: Spline durch `n` Punkte mit Radius 3 … 8 (zufällig)
/// und Höhe 0 … 10 (gleichmäßig steigend), unten und oben über Linien zur Achse geschlossen.
fn spline_vase(seed: u64, n: usize) -> Solid {
    let mut s = seed;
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

/// Zylinder r = 2 quer durch die Vase (Achse x, auf halber Höhe).
fn crossing_cylinder() -> Solid {
    let k = AnalyticKernel::default();
    k.transform(
        &k.make_cylinder(2.0, 30.0).unwrap(),
        &(DMat4::from_translation(DVec3::new(-15.0, 5.0, 0.0)) * DMat4::from_rotation_y(PI / 2.0)),
    )
    .unwrap()
}

#[test]
fn a_spline_with_39_points_stops_at_a_small_work_limit_with_a_named_error() {
    // Kleine Grenze, damit der Test im Debug-Lauf kurz bleibt; das Verhalten an der Grenze ist
    // dasselbe wie bei der echten Grenze.
    const SMALL: u64 = 300_000;
    let (a, b) = (spline_vase(7, 39), crossing_cylinder());
    let run = || {
        let start = evaluations();
        let r = boolean_limited(&a, &b, BoolOp::Union, &Tolerance::default(), SMALL);
        (r, evaluations() - start)
    };
    let t = Instant::now();
    let (first, used) = run();
    assert_eq!(
        first.as_ref().map(|_| ()),
        Err(&BooleanError::TooExpensive),
        "{first:?}"
    );
    assert!(too_expensive().contains("zu aufwendig"));
    // Die Grenze greift an der nächsten Prüfstelle; der Überhang ist eine Stufe der Pipeline.
    assert!(used > SMALL && used < 20 * SMALL, "{used}");
    assert!(t.elapsed() < Duration::from_secs(25), "{:?}", t.elapsed());
    // Deterministisch: derselbe Lauf endet gleich und an derselben Stelle.
    let (second, used2) = run();
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
    assert_eq!(used, used2);
}

#[test]
fn analytic_booleans_have_no_work_limit() {
    // Ohne Freiformfläche gilt keine Grenze, auch nicht mit Grenze 0.
    let k = AnalyticKernel::default();
    let a = k.make_box(DVec3::splat(4.0)).unwrap();
    let b = k
        .transform(
            &k.make_cylinder(1.0, 10.0).unwrap(),
            &DMat4::from_translation(DVec3::new(2.0, 2.0, -3.0)),
        )
        .unwrap();
    let limited = boolean_limited(&a, &b, BoolOp::Difference, &Tolerance::default(), 0);
    let normal = boolean(&a, &b, BoolOp::Difference, &Tolerance::default());
    assert!(limited.is_ok());
    assert_eq!(format!("{limited:?}"), format!("{normal:?}"));
}

/// Mit der echten Grenze endet der 39-Punkte-Fall mit einem Körper oder einer benannten Meldung,
/// in wenigen Sekunden (Release; im Debug-Lauf zu langsam).
#[test]
#[ignore = "nur mit --release --ignored (etwa 5 s je Operation)"]
fn a_spline_with_39_points_ends_within_the_real_limit() {
    let b = crossing_cylinder();
    for seed in [1, 3, 7] {
        let a = spline_vase(seed, 39);
        for op in [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection] {
            let t = Instant::now();
            let start = evaluations();
            let r = boolean(&a, &b, op, &Tolerance::default());
            let used = evaluations() - start;
            assert!(
                used <= MAX_FREEFORM_EVALUATIONS + MAX_FREEFORM_EVALUATIONS / 2,
                "{seed} {op:?}: {used}"
            );
            assert!(
                t.elapsed() < Duration::from_secs(20),
                "{seed} {op:?}: {:?}",
                t.elapsed()
            );
            if let Err(e) = r {
                assert!(
                    matches!(
                        e,
                        BooleanError::Unsupported(_)
                            | BooleanError::FreeformLimit(_)
                            // Endenprüfung (TP 6 Task 8): ehrliche Meldung statt falschen Körpers
                            | BooleanError::IntersectionGap { .. }
                            | BooleanError::TooExpensive
                            | BooleanError::AmbiguousContact
                            | BooleanError::AmbiguousClassification
                            | BooleanError::InvalidInput(_)
                    ),
                    "{seed} {op:?}: {e:?}"
                );
            }
        }
    }
}

/// Drehkörper wie [`spline_vase`], aber aus `pieces` übereinanderliegenden Splines durch je vier
/// Punkte: viele Freiformflächen (Achse z, Höhe 0 … 10).
fn stacked_vase(seed: u64, pieces: usize) -> Solid {
    let mut s = seed;
    let h = 10.0 / pieces as f64;
    let mut r = 3.0 + 5.0 * lcg(&mut s);
    let mut segments = vec![Segment::Line {
        to: DVec2::new(r, 0.0),
    }];
    for i in 0..pieces {
        let y0 = h * i as f64;
        let mut pts = vec![DVec3::new(r, y0, 0.0)];
        for k in 1..4 {
            r = 3.0 + 5.0 * lcg(&mut s);
            pts.push(DVec3::new(r, y0 + h * k as f64 / 3.0, 0.0));
        }
        let curve = NurbsCurve::natural_cubic(&pts, &[0.0, 1.0, 2.0, 3.0]).unwrap();
        segments.push(Segment::Nurbs {
            curve: Arc::new(curve),
        });
    }
    segments.push(Segment::Line {
        to: DVec2::new(0.0, 10.0),
    });
    revolve(
        &ProfileLoop {
            start: DVec2::ZERO,
            segments,
        },
        &Frame::from_origin_normal(DVec3::ZERO, DVec3::Z),
        &Tolerance::default(),
    )
    .unwrap()
}

/// Zylinder r = 1 neben der Vase (Achse x, y = 9.5, z = 0): Die Hüllquader
/// überlappen, die Körper nicht. Kaum ein Stück braucht eine Lagebestimmung.
fn side_cylinder() -> Solid {
    let k = AnalyticKernel::default();
    k.transform(
        &k.make_cylinder(1.0, 30.0).unwrap(),
        &(DMat4::from_translation(DVec3::new(-15.0, 9.5, 0.0)) * DMat4::from_rotation_y(PI / 2.0)),
    )
    .unwrap()
}

/// Kern-Tempo (Gesamtreview I1/I2): Mit den Abkürzungen zählt eine Operation mit Freiformflächen
/// höchstens so viele NURBS-Auswertungen wie der alte Weg (`legacy_paths_for_tests`), bei
/// gleichem Ergebnis. Die Hilfen für Punkt-in-Fläche entstehen erst bei Bedarf und nur einmal je
/// Operation; die Arbeitsgrenze greift also nie früher als auf dem alten Weg. Für die Vase aus
/// vielen Freiformflächen neben dem Zylinder gilt zudem die Zählung vor Kern-Tempo (a3c52035)
/// als Obergrenze: Dort baute der Zwischenstand die Hilfen aller Flächen vorab, zweimal, und lag
/// auf beiden Wegen gut 17 % darüber.
#[test]
fn shortcuts_never_count_more_nurbs_work_than_the_legacy_path() {
    let tol = Tolerance::default();
    let cases = [
        (spline_vase(1, 9), crossing_cylinder(), None),
        (spline_vase(7, 9), crossing_cylinder(), None),
        (
            stacked_vase(5, 6),
            side_cylinder(),
            Some([217_365, 217_365, 197_098]),
        ),
    ];
    for (case, (a, b, before)) in cases.iter().enumerate() {
        let ops = [BoolOp::Union, BoolOp::Difference, BoolOp::Intersection];
        for (k, op) in ops.into_iter().enumerate() {
            let start = evaluations();
            let legacy = {
                let _alt = legacy_paths_for_tests();
                boolean(a, b, op, &tol)
            };
            let legacy_used = evaluations() - start;
            let start = evaluations();
            let fast = boolean(a, b, op, &tol);
            let fast_used = evaluations() - start;
            assert_eq!(
                format!("{fast:?}"),
                format!("{legacy:?}"),
                "{case} {op:?}: different result"
            );
            assert!(
                fast_used <= legacy_used,
                "{case} {op:?}: shortcuts {fast_used} > legacy {legacy_used}"
            );
            // Voraussetzung: Die Operation rechnet tatsächlich mit Freiformflächen.
            assert!(legacy_used > 0, "{case} {op:?}");
            if let Some(before) = before {
                assert!(
                    legacy_used <= before[k],
                    "{case} {op:?}: legacy {legacy_used} > before {}",
                    before[k]
                );
            }
        }
    }
}

/// Die Grenze wächst mit der Zahl der Freiformflächen; bis 8 Flächen bleibt sie, wie sie war.
#[test]
fn limit_grows_with_the_faces() {
    assert_eq!(MAX_FREEFORM_EVALUATIONS, 15_000_000);
    for n in 0..=8 {
        assert_eq!(evaluation_limit(n), 15_000_000, "{n} Flächen");
    }
    for n in 8..200 {
        assert!(
            evaluation_limit(n + 1) >= evaluation_limit(n),
            "{n} Flächen"
        );
    }
    // Vierkant auf M64 mit 20 Gängen (82 Flächen): 56,1 Millionen gemessen.
    assert!(evaluation_limit(82) >= 84_000_000);
    assert!(evaluation_limit(usize::MAX) >= evaluation_limit(200));
}
