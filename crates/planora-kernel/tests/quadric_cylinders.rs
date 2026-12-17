//! Exakter Schnitt zweier Zylinder in allgemeiner Lage (TP 6 Task 3): Querbohrung, schräge
//! Bohrung, Streifen, Berührung. Geprüft wird an 1000 Stellen je Kurve zwischen den
//! Stützpunkten, als Abstand zu beiden Zylindern (`|Abstand zur Achse − r|`).

use planora_kernel::Curve;
use planora_kernel::boolean::{
    MAX_EXACT_POINTS, SurfaceIntersection, cylinder_cylinder_for_tests, hidden_root_pairs_for_tests,
};
use planora_math::{DVec3, Frame, Tolerance};

/// Welle: Achse Z durch den Ursprung.
fn shaft() -> Frame {
    Frame::WORLD
}

/// Bohrung mit Achse X, um `offset` in Y versetzt.
fn hole_x(offset: f64) -> Frame {
    Frame {
        origin: DVec3::new(0.0, offset, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    }
}

/// Abstand eines Punktes zum Zylindermantel.
fn off_cylinder(f: &Frame, r: f64, p: DVec3) -> f64 {
    let w = p - f.origin;
    ((w - f.z * w.dot(f.z)).length() - r).abs()
}

struct Checked {
    curves: Vec<Curve>,
    /// Größter Abstand aller Prüfstellen zu den beiden Zylindern.
    worst: f64,
}

/// Prüft jede Kurve an 1000 Stellen zwischen den Stützpunkten gegen beide Zylinder, verlangt
/// das Kennzeichen „exakt“ und eine geschlossene Kurve.
fn check(fa: &Frame, ra: f64, fb: &Frame, rb: f64, res: SurfaceIntersection) -> Checked {
    let tol = Tolerance::default();
    let SurfaceIntersection::Curves(curves) = res else {
        panic!("expected curves, got {res:?}");
    };
    let mut worst = 0.0_f64;
    for c in &curves {
        let Curve::Nurbs(n) = c else {
            panic!("expected a NURBS curve, got {c:?}");
        };
        assert!(n.is_exact_quadric(), "curve must carry the exact flag");
        let (a, b) = n.domain();
        assert!(
            n.point(a).distance(n.point(b)) <= tol.linear,
            "curve must be closed"
        );
        for k in 0..1000 {
            let u = a + (b - a) * (k as f64 + 0.5) / 1000.0;
            let p = n.point(u);
            worst = worst
                .max(off_cylinder(fa, ra, p))
                .max(off_cylinder(fb, rb, p));
        }
    }
    assert!(
        worst <= 0.5 * tol.linear,
        "points off the cylinders by {worst:e}"
    );
    Checked { curves, worst }
}

fn run(fa: &Frame, ra: f64, fb: &Frame, rb: f64) -> (SurfaceIntersection, usize) {
    let (res, points) = cylinder_cylinder_for_tests(fa, ra, fb, rb, &Tolerance::default());
    eprintln!("support points per curve (max): {points}");
    (res, points)
}

fn curves_of(fa: &Frame, ra: f64, fb: &Frame, rb: f64) -> Checked {
    let (res, points) = run(fa, ra, fb, rb);
    assert!(points <= MAX_EXACT_POINTS);
    let c = check(fa, ra, fb, rb, res);
    eprintln!("worst distance: {:e}", c.worst);
    c
}

#[test]
fn through_hole_gives_two_closed_curves() {
    let c = curves_of(&shaft(), 10.0, &hole_x(0.0), 4.0);
    assert_eq!(c.curves.len(), 2);
    // Argumente vertauscht: dasselbe Ergebnis.
    let c = curves_of(&hole_x(0.0), 4.0, &shaft(), 10.0);
    assert_eq!(c.curves.len(), 2);
}

#[test]
fn offset_hole_gives_two_closed_curves() {
    let c = curves_of(&shaft(), 10.0, &hole_x(3.0), 4.0);
    assert_eq!(c.curves.len(), 2);
}

#[test]
fn grazing_hole_gives_one_closed_curve() {
    let c = curves_of(&shaft(), 10.0, &hole_x(8.0), 4.0);
    assert_eq!(c.curves.len(), 1);
}

#[test]
fn oblique_hole_60_degrees() {
    let a = 60f64.to_radians();
    let z = DVec3::new(a.sin(), 0.0, a.cos());
    let hole = Frame {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: z.cross(DVec3::Y),
        z,
    };
    assert!(hole.is_orthonormal(1e-12));
    let c = curves_of(&shaft(), 10.0, &hole, 4.0);
    assert_eq!(c.curves.len(), 2);
}

/// Achsabstand 6 = r_a − r_b: die Bohrung berührt die Wellenwand von innen. Die Schnittkurve
/// ist eine Acht: zwei geschlossene Schleifen, die sich im Berührpunkt (0, 10, 0) treffen
/// (Fusion: zwei geschlossene Kanten mit gemeinsamer Ecke).
#[test]
fn inner_tangent_hole_gives_a_figure_eight() {
    let tol = Tolerance::default();
    let touch = DVec3::new(0.0, 10.0, 0.0);
    for (fa, ra, fb, rb) in [
        (shaft(), 10.0, hole_x(6.0), 4.0),
        (hole_x(6.0), 4.0, shaft(), 10.0),
    ] {
        let c = curves_of(&fa, ra, &fb, rb);
        assert_eq!(c.curves.len(), 2);
        for curve in &c.curves {
            let Curve::Nurbs(n) = curve else {
                unreachable!()
            };
            let (a, b) = n.domain();
            assert!(
                n.point(a).distance(touch) <= tol.linear,
                "loop must start at the touch point, starts at {:?}",
                n.point(a)
            );
            assert!(n.point(b).distance(touch) <= tol.linear);
        }
    }
}

/// Fast innen berührend, aber mit Spalt: Achsabstand 6 + 1e-3 ragt die Bohrung um 1e-3 über die
/// Welle hinaus, die Kurve ist eine einzige Schleife (keine falsche Teilung an der
/// fast-doppelten Nullstelle).
#[test]
fn nearly_inner_tangent_is_one_loop_or_falls_back() {
    let (res, _) = run(&shaft(), 10.0, &hole_x(6.0 + 1e-3), 4.0);
    match res {
        SurfaceIntersection::Unsupported => {}
        res => {
            let c = check(&shaft(), 10.0, &hole_x(6.0 + 1e-3), 4.0, res);
            eprintln!("worst distance: {:e}", c.worst);
            assert_eq!(c.curves.len(), 1);
        }
    }
}

/// Gegenstück: Achsabstand 6 − 1e-3 liegt die Bohrung ganz in der Welle, es sind zwei getrennte
/// Schleifen ohne gemeinsamen Punkt (keine falsche Acht).
#[test]
fn nearly_inner_tangent_from_inside_gives_two_separate_loops() {
    let (res, _) = run(&shaft(), 10.0, &hole_x(6.0 - 1e-3), 4.0);
    let c = check(&shaft(), 10.0, &hole_x(6.0 - 1e-3), 4.0, res);
    eprintln!("worst distance: {:e}", c.worst);
    assert_eq!(c.curves.len(), 2);
    let sample = |c: &Curve| -> Vec<DVec3> {
        let Curve::Nurbs(n) = c else { unreachable!() };
        let (a, b) = n.domain();
        (0..=2000)
            .map(|k| n.point(a + (b - a) * k as f64 / 2000.0))
            .collect()
    };
    let (p, q) = (sample(&c.curves[0]), sample(&c.curves[1]));
    let gap = p
        .iter()
        .flat_map(|x| q.iter().map(move |y| x.distance(*y)))
        .fold(f64::INFINITY, f64::min);
    eprintln!("gap between the loops: {gap}");
    assert!(gap > 0.1, "loops must stay apart, gap {gap}");
}

/// Fast außen berührend: das Maximum von D liegt zwischen zwei Proben (Bohrungsrahmen um eine
/// halbe Probenweite gedreht), alle Proben sind negativ. Nur das Nachschärfen des Extremwerts
/// findet die kleine Schleife; `None` wäre eine stille Lücke.
#[test]
fn outer_nearly_tangent_between_samples_is_found() {
    let e = std::f64::consts::PI / 4096.0;
    let (s, c) = e.sin_cos();
    for gap in [1e-6, 3e-7] {
        let hole = Frame {
            origin: DVec3::new(0.0, 14.0 - gap, 0.0),
            x: DVec3::new(0.0, c, s),
            y: DVec3::new(0.0, -s, c),
            z: DVec3::X,
        };
        assert!(hole.is_orthonormal(1e-12));
        // Alle 4096 Proben (Mantellinien der Bohrung bei θ = 2πi/4096) liegen außerhalb der
        // Welle: Abstand der Linie zur Wellenachse = |y| > 10.
        for i in 0..4096 {
            let t = i as f64 * std::f64::consts::TAU / 4096.0;
            let y = hole.origin.y + 4.0 * (hole.x.y * t.cos() + hole.y.y * t.sin());
            assert!(y.abs() > 10.0, "sample {i} already inside: {y}");
        }
        let before = hidden_root_pairs_for_tests();
        let (res, points) = run(&shaft(), 10.0, &hole, 4.0);
        assert!(
            hidden_root_pairs_for_tests() > before,
            "the root pair between samples was not searched"
        );
        match res {
            SurfaceIntersection::Unsupported => {}
            res => {
                assert!(points <= MAX_EXACT_POINTS);
                let c = check(&shaft(), 10.0, &hole, 4.0, res);
                eprintln!("gap {gap:e}: worst distance {:e}", c.worst);
                assert_eq!(c.curves.len(), 1);
            }
        }
    }
}

/// Fast parallele Achsen: gültige Kurven oder Rückfall, keine Panik, schnell.
#[test]
fn nearly_parallel_axes_give_curves_or_fall_back() {
    for a in [1e-3, 1e-5, 1e-8] {
        let z = DVec3::new(f64::sin(a), 0.0, f64::cos(a));
        let hole = Frame {
            origin: DVec3::ZERO,
            x: DVec3::Y,
            y: z.cross(DVec3::Y),
            z,
        };
        assert!(hole.is_orthonormal(1e-12));
        let t = std::time::Instant::now();
        let (res, points) = run(&shaft(), 10.0, &hole, 4.0);
        let el = t.elapsed();
        eprintln!("angle {a:e}: {el:?}");
        assert!(el.as_secs_f64() < 1.0, "angle {a:e} took {el:?}");
        match res {
            SurfaceIntersection::Unsupported => eprintln!("angle {a:e}: Unsupported"),
            res => {
                assert!(points <= MAX_EXACT_POINTS);
                let c = check(&shaft(), 10.0, &hole, 4.0, res);
                eprintln!(
                    "angle {a:e}: {} curves, worst {:e}",
                    c.curves.len(),
                    c.worst
                );
            }
        }
    }
}

#[test]
fn equal_radii_offset_gives_one_closed_curve() {
    let c = curves_of(&shaft(), 10.0, &hole_x(0.5), 10.0);
    assert_eq!(c.curves.len(), 1);
}

/// Gleiche Radien mit sich schneidenden Achsen (zwei Ellipsen, die sich kreuzen) ist der
/// singuläre Fall: hier noch Rückfall.
#[test]
fn equal_radii_crossing_falls_back() {
    let (res, _) = run(&shaft(), 10.0, &hole_x(0.0), 10.0);
    assert!(
        matches!(res, SurfaceIntersection::Unsupported),
        "got {res:?}"
    );
}

#[test]
fn outer_tangent_is_touch() {
    let (res, _) = run(&shaft(), 10.0, &hole_x(14.0), 4.0);
    assert!(matches!(res, SurfaceIntersection::Touch), "got {res:?}");
    let (res, _) = run(&hole_x(14.0), 4.0, &shaft(), 10.0);
    assert!(matches!(res, SurfaceIntersection::Touch), "got {res:?}");
}

#[test]
fn apart_is_none() {
    let (res, _) = run(&shaft(), 10.0, &hole_x(15.0), 4.0);
    assert!(matches!(res, SurfaceIntersection::None), "got {res:?}");
}

/// Bohrung auf θ = 0 der Welle, außerdem ein Streifschnitt, dessen Bereich über die Naht
/// (θ = 0) der Bohrung läuft: geschlossen, kein Sprung.
#[test]
fn cross_hole_across_the_seam_is_closed() {
    let tol = Tolerance::default();
    // Streifschnitt mit Bohrungs-x-Achse zur Wellenachse hin: der Bereich mit Schnitt liegt
    // um θ = 0 der Bohrung.
    let grazing = Frame {
        origin: DVec3::new(0.0, 8.0, 0.0),
        x: -DVec3::Y,
        y: -DVec3::Z,
        z: DVec3::X,
    };
    assert!(grazing.is_orthonormal(1e-12));
    for (fa, ra, fb, rb, count) in [
        (shaft(), 10.0, hole_x(0.0), 4.0, 2),
        (hole_x(0.0), 4.0, shaft(), 10.0, 2),
        (shaft(), 10.0, grazing, 4.0, 1),
        (grazing, 4.0, shaft(), 10.0, 1),
    ] {
        let c = curves_of(&fa, ra, &fb, rb);
        assert_eq!(c.curves.len(), count);
        for curve in &c.curves {
            let Curve::Nurbs(n) = curve else {
                unreachable!()
            };
            let (a, b) = n.domain();
            let pts: Vec<DVec3> = (0..=1000)
                .map(|k| n.point(a + (b - a) * k as f64 / 1000.0))
                .collect();
            let length: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            let jump = pts
                .windows(2)
                .map(|w| w[0].distance(w[1]))
                .fold(0.0, f64::max);
            assert!(pts[0].distance(pts[1000]) <= tol.linear, "not closed");
            assert!(
                jump <= 10.0 * length / 1000.0,
                "jump {jump} on a curve of length {length}"
            );
        }
    }
}

/// Dünne Bohrung in dicker Welle: Genauigkeit erreicht oder Rückfall, keine Panik. Belegt
/// zugleich, dass `MAX_EXACT_POINTS` für diesen Fall reicht.
#[test]
fn thin_hole_in_thick_shaft_meets_the_accuracy() {
    let (res, points) = run(&shaft(), 50.0, &hole_x(0.0), 0.05);
    assert!(points <= MAX_EXACT_POINTS);
    let c = check(&shaft(), 50.0, &hole_x(0.0), 0.05, res);
    eprintln!("worst distance: {:e}", c.worst);
    assert_eq!(c.curves.len(), 2);
}
