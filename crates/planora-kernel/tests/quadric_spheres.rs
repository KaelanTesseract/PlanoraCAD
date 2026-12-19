//! Exakter Schnitt von Kugel und Zylinder sowie Kugel und Kegel, Mittelpunkt neben der Achse
//! (TP 6 Etappe 2 Task 3). Geprüft wird wie in `quadric_cones` an 1000 Stellen je Kurve
//! zwischen den Stützpunkten, als Abstand zu beiden Flächen (`Surface::implicit`, beim Kegel nur
//! der eigene Ast), dazu der Ast selbst (`r + s·h ≥ 0`). Maße der Fälle 9 und 11 aus Spec
//! Abschnitt 6 („Messwerte Etappe 2“).

use planora_kernel::boolean::{SurfaceIntersection, intersect_surfaces, quadric_quadric_for_tests};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec3, Frame, Tolerance};

/// Welle der Fälle 8, 9, 12, 13: Zylinder r 10, Achse Z.
fn shaft() -> Surface {
    Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    }
}

/// Kugel r `r` um `centre`.
fn sphere(centre: DVec3, r: f64) -> Surface {
    Surface::Sphere {
        frame: Frame {
            origin: centre,
            ..Frame::WORLD
        },
        radius: r,
    }
}

/// Fall 11, Kegelstumpf: Achse Z, r 10 bei z −20, r 5 bei z 20.
fn frustum() -> Surface {
    Surface::Cone {
        frame: Frame {
            origin: DVec3::new(0.0, 0.0, -20.0),
            ..Frame::WORLD
        },
        radius: 10.0,
        slope: -5.0 / 40.0,
    }
}

fn run(a: &Surface, b: &Surface) -> SurfaceIntersection {
    let (res, points) = quadric_quadric_for_tests(a, b, &Tolerance::default());
    eprintln!("support points per curve (max): {points}");
    res
}

/// `r + s·h` eines Punktes (Radius des Kegelasts in seiner Höhe); sonst 1.
fn sheet(s: &Surface, p: DVec3) -> f64 {
    match s {
        Surface::Cone {
            frame,
            radius,
            slope,
        } => radius + slope * (p - frame.origin).dot(frame.z.normalize()),
        _ => 1.0,
    }
}

/// Prüft jede Kurve: exakt gekennzeichnet, geschlossen, an 1000 Stellen auf beiden Flächen
/// (≤ 0,5 · `tol.linear`) und auf dem eigenen Kegelast. Liefert die Kurven.
fn check(a: &Surface, b: &Surface, res: SurfaceIntersection) -> Vec<Curve> {
    let tol = Tolerance::default();
    let SurfaceIntersection::Curves(curves) = res else {
        panic!("expected curves, got {res:?}");
    };
    for c in &curves {
        let Curve::Nurbs(n) = c else {
            panic!("expected a NURBS curve, got {c:?}");
        };
        assert!(n.is_exact_quadric(), "curve must carry the exact flag");
        let (u0, u1) = n.domain();
        assert!(
            n.point(u0).distance(n.point(u1)) <= tol.linear,
            "curve must be closed"
        );
        let mut worst = 0.0_f64;
        for k in 0..1000 {
            let p = n.point(u0 + (u1 - u0) * (k as f64 + 0.5) / 1000.0);
            worst = worst.max(a.implicit(p).abs()).max(b.implicit(p).abs());
            assert!(
                sheet(a, p) >= 0.0 && sheet(b, p) >= 0.0,
                "point {p:?} lies on the far nappe of a cone"
            );
        }
        assert!(
            worst <= 0.5 * tol.linear,
            "points off the surfaces by {worst:e}"
        );
    }
    curves
}

/// Prüft das Paar in beiden Reihenfolgen und liefert die Kurvenzahl.
fn curves_both_ways(a: &Surface, b: &Surface) -> usize {
    let n = check(a, b, run(a, b)).len();
    assert_eq!(
        check(b, a, run(b, a)).len(),
        n,
        "swapped order must give the same number of curves"
    );
    n
}

fn assert_both_ways(a: &Surface, b: &Surface, want: fn(&SurfaceIntersection) -> bool) {
    for res in [run(a, b), run(b, a)] {
        assert!(want(&res), "unexpected result {res:?}");
    }
}

/// Fall 9: Kugel r 6 um (8, 3, 5) auf der Welle, eine geschlossene Kurve.
#[test]
fn sphere_off_centre_on_shaft() {
    let n = curves_both_ways(&shaft(), &sphere(DVec3::new(8.0, 3.0, 5.0), 6.0));
    assert_eq!(n, 1, "case 9: one closed curve");
}

/// Fall 11: Kugel r 5 um (8, 0, 0) gegen den Kegelstumpf, eine geschlossene Kurve.
#[test]
fn sphere_off_axis_on_cone() {
    let n = curves_both_ways(&frustum(), &sphere(DVec3::new(8.0, 0.0, 0.0), 5.0));
    assert_eq!(n, 1, "case 11: one closed curve");
}

/// Kugel um (3, 0, 0) gegen die Welle. Der Abstand der Mantellinie bei θ zum Mittelpunkt ist
/// `√(109 − 60 cos θ)`, also 7 bis 13. Bei r 14 trifft jede Mantellinie die Kugel zweimal:
/// zwei Ringe oben und unten. Bei r 12 verfehlen die Mantellinien mit `cos θ < −35/60` die
/// Kugel; die beiden Höhen laufen dort zusammen, es bleibt eine geschlossene Kurve.
#[test]
fn sphere_through_shaft() {
    let n = curves_both_ways(&shaft(), &sphere(DVec3::new(3.0, 0.0, 0.0), 14.0));
    assert_eq!(n, 2, "r 14: two closed curves");
    let n = curves_both_ways(&shaft(), &sphere(DVec3::new(3.0, 0.0, 0.0), 12.0));
    assert_eq!(n, 1, "r 12: one closed curve");
}

/// Kugel r 4 um (6, 0, 0) berührt die Welle r 10 innen bei (10, 0, 0), Kugel r 4 um
/// (14, 0, 0) außen: jeweils `Touch` (Review Focus 4).
#[test]
fn sphere_touching_cylinder_inside_is_touch() {
    for centre in [DVec3::new(6.0, 0.0, 0.0), DVec3::new(14.0, 0.0, 0.0)] {
        assert_both_ways(&shaft(), &sphere(centre, 4.0), |r| {
            matches!(r, SurfaceIntersection::Touch)
        });
    }
}

/// Kugel um (20, 0, 0) mit r 30 enthält die Welle bis zur Mantellinie bei (−10, 0, ·), die sie
/// innen berührt: Schneiden und Berühren zugleich (Review Focus 4). Wie die Acht in Etappe 1
/// (`inner_tangent_hole_gives_a_figure_eight`): zwei geschlossene Schleifen, die beide durch
/// den Berührpunkt (−10, 0, 0) laufen und dort mit bitgleichem ersten Kontrollpunkt beginnen.
#[test]
fn sphere_touching_and_cutting_is_a_figure_eight() {
    let tol = Tolerance::default();
    let touch = DVec3::new(-10.0, 0.0, 0.0);
    let (a, b) = (shaft(), sphere(DVec3::new(20.0, 0.0, 0.0), 30.0));
    for (a, b) in [(&a, &b), (&b, &a)] {
        let curves = check(a, b, run(a, b));
        assert_eq!(curves.len(), 2, "figure eight: two closed loops");
        let first: Vec<DVec3> = curves
            .iter()
            .map(|c| {
                let Curve::Nurbs(n) = c else { unreachable!() };
                n.control_points()[0]
            })
            .collect();
        assert!(
            first[0].distance(touch) <= tol.linear,
            "loops must start at the touch point, got {first:?}"
        );
        assert_eq!(
            first[0].to_array().map(f64::to_bits),
            first[1].to_array().map(f64::to_bits),
            "loops must share the first point bitwise: {first:?}"
        );
    }
}

/// Kugel weit neben Welle und Kegel: kein Schnitt.
#[test]
fn sphere_apart_is_none() {
    let ball = sphere(DVec3::new(20.0, 0.0, 0.0), 3.0);
    for other in [shaft(), frustum()] {
        assert_both_ways(&other, &ball, |r| matches!(r, SurfaceIntersection::None));
    }
}

/// Mittelpunkt auf der Wellenachse: `intersect_surfaces` rechnet das koaxiale Paar schon exakt
/// (`revolve_pair`), das Ergebnis bleibt zwei Kreise.
#[test]
fn sphere_centre_on_axis_stays_coaxial() {
    let tol = Tolerance::default();
    let ball = sphere(DVec3::new(0.0, 0.0, 5.0), 12.0);
    let SurfaceIntersection::Curves(cs) = intersect_surfaces(&shaft(), &ball, &tol) else {
        panic!("expected curves for the coaxial pair");
    };
    assert_eq!(cs.len(), 2, "two circles");
    assert!(
        cs.iter().all(|c| matches!(c, Curve::Circle { .. })),
        "coaxial pair must stay circles, got {cs:?}"
    );
}
