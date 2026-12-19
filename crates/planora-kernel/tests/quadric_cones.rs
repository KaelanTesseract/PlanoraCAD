//! Exakter Schnitt von Zylinder und Kegel sowie Kegel und Kegel (TP 6 Etappe 2 Task 2).
//! Geprüft wird an 1000 Stellen je Kurve zwischen den Stützpunkten, als Abstand zu beiden
//! Flächen (`Surface::implicit`, beim Kegel nur der eigene Ast), dazu der Ast selbst
//! (`r + s·h ≥ 0`). Maße der Fälle 8 und 10 aus Spec Abschnitt 6 („Messwerte Etappe 2“).

use planora_kernel::boolean::{SurfaceIntersection, quadric_quadric_for_tests};
use planora_kernel::{Curve, Surface};
use planora_math::{DVec3, Frame, Tolerance};

/// Welle der Fälle 8, 9, 12, 13: Zylinder r 10, Achse Z.
fn shaft() -> Surface {
    Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    }
}

/// Rahmen mit Achse `z` durch `origin` (rechtshändig, `x` senkrecht zu `z`).
fn frame(origin: DVec3, z: DVec3) -> Frame {
    let z = z.normalize();
    let x = z.any_orthonormal_vector();
    Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    }
}

/// Kegel mit Achse Z, Rahmen im Ursprung, r 5, Steigung 0,5: Spitze bei z −10, Öffnung nach +Z.
fn cone_z() -> Surface {
    Surface::Cone {
        frame: Frame::WORLD,
        radius: 5.0,
        slope: 0.5,
    }
}

/// Zylinder r `r` mit Achse X durch `origin`.
fn cylinder_x(origin: DVec3, r: f64) -> Surface {
    Surface::Cylinder {
        frame: frame(origin, DVec3::X),
        radius: r,
    }
}

/// Fall 8: Kegel, Spitze im Ursprung, Achse in der XZ-Ebene 60° zur Z-Achse, Höhe 30,
/// Grundkreis r 16 (Rahmen in der Spitze, r 0, Steigung 16/30).
fn countersink() -> Surface {
    let a = 60f64.to_radians();
    Surface::Cone {
        frame: frame(DVec3::ZERO, DVec3::new(a.sin(), 0.0, a.cos())),
        radius: 0.0,
        slope: 16.0 / 30.0,
    }
}

/// Fall 10, Kegelstumpf A: Achse Z, r 10 bei z −20, r 5 bei z 20.
fn frustum_a() -> Surface {
    Surface::Cone {
        frame: Frame {
            origin: DVec3::new(0.0, 0.0, -20.0),
            ..Frame::WORLD
        },
        radius: 10.0,
        slope: -5.0 / 40.0,
    }
}

/// Fall 10, Kegelstumpf B: Achse X, r 2 bei x −30, r 6 bei x 30; um `dy` in Y versetzt.
fn frustum_b(dy: f64) -> Surface {
    Surface::Cone {
        frame: frame(DVec3::new(-30.0, dy, 0.0), DVec3::X),
        radius: 2.0,
        slope: 4.0 / 60.0,
    }
}

fn run(a: &Surface, b: &Surface) -> SurfaceIntersection {
    let (res, points) = quadric_quadric_for_tests(a, b, &Tolerance::default());
    eprintln!("support points per curve (max): {points}");
    res
}

/// `r + s·h` eines Punktes (Radius des Kegelasts in seiner Höhe); beim Zylinder 1.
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

/// Fall 8: Senkung schräg zur Welle, eine geschlossene Kurve (der Gegenast des Kegels schneidet
/// die Welle ebenfalls; diese Schleife fällt weg).
#[test]
fn countersink_oblique_to_shaft() {
    let (a, b) = (shaft(), countersink());
    let curves = check(&a, &b, run(&a, &b));
    assert_eq!(curves.len(), 1, "case 8: one closed curve");
    // Andersherum übergeben: dasselbe Ergebnis (der Zylinder ist immer die Geradenschar).
    let curves = check(&b, &a, run(&b, &a));
    assert_eq!(curves.len(), 1, "case 8 swapped: one closed curve");
}

/// Fall 10: Kegelstumpf B durchdringt Kegelstumpf A, zwei geschlossene Kurven.
#[test]
fn cone_through_cone() {
    let (a, b) = (frustum_a(), frustum_b(0.0));
    let curves = check(&a, &b, run(&a, &b));
    assert_eq!(curves.len(), 2, "case 10: two closed curves");
}

/// Fall 10 mit Kegelstumpf B um 2 in Y versetzt: weiter zwei geschlossene Kurven.
#[test]
fn cone_hole_off_centre() {
    let (a, b) = (frustum_a(), frustum_b(2.0));
    let curves = check(&a, &b, run(&a, &b));
    assert_eq!(curves.len(), 2, "off-centre cone: two closed curves");
}

/// Der Zylinder (r 3, Achse X durch z −30) schneidet nur den Gegenast des Kegels (Spitze bei
/// z −10): die Schleifen gehören zu keiner Fläche, das Ergebnis ist `None`.
#[test]
fn wrong_nappe_loops_are_dropped() {
    let (a, b) = (cone_z(), cylinder_x(DVec3::new(0.0, 0.0, -30.0), 3.0));
    let res = run(&a, &b);
    assert!(
        matches!(res, SurfaceIntersection::None),
        "expected None, got {res:?}"
    );
}

/// Zylinderachse parallel zu einer Mantellinie des Kegels: ein Ast läuft ins Unendliche,
/// Rückfall auf den numerischen Weg.
#[test]
fn cylinder_along_a_cone_generatrix_falls_back() {
    // Mantellinie bei u = 0: Richtung (0,5; 0; 1). Zylinder r 2 durch (3, 0, 0).
    let cyl = Surface::Cylinder {
        frame: frame(DVec3::new(3.0, 0.0, 0.0), DVec3::new(0.5, 0.0, 1.0)),
        radius: 2.0,
    };
    let res = run(&cone_z(), &cyl);
    assert!(
        matches!(res, SurfaceIntersection::Unsupported),
        "expected Unsupported, got {res:?}"
    );
}

/// Zwei Kegel mit 45° halbem Öffnungswinkel und senkrechten Achsen: Die Richtungskegel berühren
/// sich längs einer Geraden, `α(θ) = 2 sin²(θ − φ)` hat doppelte Nullstellen ohne
/// Vorzeichenwechsel. φ = 0,3 liegt zwischen den Proben (keine trifft α = 0 genau). Ein Ast
/// läuft ins Unendliche: Rückfall, nie eine falsche Kurve.
#[test]
fn double_zero_of_alpha_falls_back() {
    let phi = 0.3_f64;
    let a = Surface::Cone {
        frame: Frame::WORLD,
        radius: 5.0,
        slope: 1.0,
    };
    let b = Surface::Cone {
        frame: frame(
            DVec3::new(0.0, 0.0, 10.0),
            DVec3::new(phi.cos(), phi.sin(), 0.0),
        ),
        radius: 3.0,
        slope: 1.0,
    };
    for res in [run(&a, &b), run(&b, &a)] {
        assert!(
            matches!(res, SurfaceIntersection::Unsupported),
            "expected Unsupported, got {res:?}"
        );
    }
}

/// Zylinder weit neben dem Kegel: kein Schnitt.
#[test]
fn cone_apart_is_none() {
    let res = run(&cone_z(), &cylinder_x(DVec3::new(0.0, 30.0, 0.0), 3.0));
    assert!(
        matches!(res, SurfaceIntersection::None),
        "expected None, got {res:?}"
    );
}

/// Zylinder r 3 mit Achse X durch (0, c, 0) berührt den Kegel (Achse Z, r 5, Steigung 0,5) von
/// außen in einem Punkt. In der YZ-Ebene ist die Mantellinie `y = 5 + 0,5 z`; der Kreis des
/// Zylinders (Mitte (c, 0), r 3) berührt sie bei `(c − 5) / √1,25 = 3`, also
/// `c = 5 + 3 √1,25`. Außerhalb der YZ-Ebene ist der Kegelquerschnitt schmaler, der Zylinder
/// liegt dort weiter weg; der Berührpunkt (z ≈ 1,34) liegt auf dem eigenen Ast.
#[test]
fn cone_touching_cylinder_is_touch() {
    let c = 5.0 + 3.0 * 1.25f64.sqrt();
    let res = run(&cone_z(), &cylinder_x(DVec3::new(0.0, c, 0.0), 3.0));
    assert!(
        matches!(res, SurfaceIntersection::Touch),
        "expected Touch, got {res:?}"
    );
}

/// Dieselbe Berührung am Gegenast (Mitte (c, −30) mit `c = 10 + 3 √1,25`, dort ist der
/// Gegenast `y = −5 − 0,5 z`): die Flächen berühren sich nicht, das Ergebnis ist `None`.
#[test]
fn far_nappe_touch_is_none() {
    let c = 10.0 + 3.0 * 1.25f64.sqrt();
    let res = run(&cone_z(), &cylinder_x(DVec3::new(0.0, c, -30.0), 3.0));
    assert!(
        matches!(res, SurfaceIntersection::None),
        "expected None, got {res:?}"
    );
}

/// Zylinder parallel zur Kegelachse (α < 0 auf allen Mantellinien): je Mantellinie ein Punkt
/// auf jedem Ast; es bleibt die Schleife auf dem eigenen Ast.
#[test]
fn parallel_cylinder_keeps_the_own_nappe() {
    let cyl = Surface::Cylinder {
        frame: Frame {
            origin: DVec3::new(1.0, 0.0, 0.0),
            ..Frame::WORLD
        },
        radius: 3.0,
    };
    let (a, b) = (cone_z(), cyl);
    let curves = check(&a, &b, run(&a, &b));
    assert_eq!(curves.len(), 1, "one closed curve on the own nappe");
}
