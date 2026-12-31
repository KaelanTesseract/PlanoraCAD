//! Versatzfläche als Freiform (Aufgabe 5.3): Fehler gegen die genaue Versatzfläche an Stellen, die
//! das Verfahren selbst nicht misst, hin und zurück, Krümmungsgrenze, Pole, Knicke, Verlängern.

#[path = "common/mod.rs"]
mod common;

use planora_kernel::face_ops::{OffsetError, OffsetFit, extended, least_radius, offset_fitted};
use planora_kernel::{NurbsSurfaceData, Surface, UvRect};
use planora_math::nurbs::{NurbsSurface, uniform_clamped_knots};
use planora_math::{DVec3, TAU};

/// Grenze auf dem zweiten Messraster (mm).
const MOST: f64 = 7.5e-6;

/// Fester Zufall (xorshift), damit jeder Lauf dasselbe prüft.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, a: f64, b: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        a + (b - a) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn rect(u0: f64, u1: f64, v0: f64, v1: f64) -> UvRect {
    UvRect { u0, u1, v0, v1 }
}

fn data(s: &Surface) -> &NurbsSurfaceData {
    match s {
        Surface::Nurbs(d) => d,
        _ => panic!("keine Freiformfläche"),
    }
}

fn whole(s: &Surface) -> UvRect {
    let ((u0, u1), (v0, v1)) = data(s).surface().domain();
    rect(u0, u1, v0, v1)
}

fn oval_cylinder(major: f64, minor: f64) -> Surface {
    Surface::EllipticCylinder {
        frame: common::oblique_frame(),
        major,
        minor,
    }
}

fn oval_cone(radius: f64, slope: f64, ratio: f64) -> Surface {
    Surface::EllipticCone {
        frame: common::oblique_frame(),
        radius,
        slope,
        ratio,
    }
}

fn ellipsoid(x: f64, y: f64, z: f64) -> Surface {
    let ball = common::nurbs_sphere_surface(DVec3::ZERO, 1.0);
    let half = DVec3::new(x, y, z);
    Surface::Nurbs(data(&ball).transformed(|p| p * half).unwrap().into())
}

/// Fläche über einem Netz von Höhen.
fn hills(n: usize, step: f64, height: impl FnMut(usize, usize) -> f64) -> Surface {
    let knots = uniform_clamped_knots(3, n);
    let end = knots[knots.len() - 1];
    let knots = knots.iter().map(|k| k / end).collect();
    sheet((3, knots), n, step, height)
}

fn sheet(
    (degree, knots): (usize, Vec<f64>),
    n: usize,
    step: f64,
    mut height: impl FnMut(usize, usize) -> f64,
) -> Surface {
    let control = (0..n * n)
        .map(|k| {
            let (i, j) = (k / n, k % n);
            DVec3::new(i as f64 * step, j as f64 * step, height(i, j))
        })
        .collect();
    let weights = vec![1.0; n * n];
    let s = NurbsSurface::new(degree, degree, knots.clone(), knots, n, n, control, weights);
    Surface::nurbs(s.unwrap(), false, false).unwrap()
}

/// Größter Abstand zur genauen Versatzfläche auf einem Raster, das nicht das des Verfahrens ist.
fn error(s: &Surface, d: f64, fit: &OffsetFit, r: UvRect) -> f64 {
    const N: usize = 157;
    let mut worst: f64 = 0.0;
    for i in 0..=N {
        for j in 0..=N {
            let u = r.u0 + (r.u1 - r.u0) * i as f64 / N as f64;
            // Am Pol selbst liefert `normal` nur die Richtung einer Stelle daneben.
            let j = (j as f64).clamp(1e-4, N as f64 - 1e-4);
            let v = r.v0 + (r.v1 - r.v0) * j / N as f64;
            let exact = s.point(u, v) + s.normal(u, v) * d;
            let e = fit.surface.point(u, v).distance(exact);
            worst = worst.max(e);
        }
    }
    worst
}

#[track_caller]
fn checked(s: &Surface, d: f64, r: UvRect) -> OffsetFit {
    let fit = offset_fitted(s, true, d, r).unwrap_or_else(|e| panic!("{e}: {e:?} {s:?} {d}"));
    let e = error(s, d, &fit, r);
    assert!(
        fit.error <= MOST && e <= MOST,
        "{} {e} {:?}",
        fit.error,
        fit.spans
    );
    fit
}

/// Hin und um denselben Betrag zurück trifft wieder die alte Fläche. Der Rückweg hebelt den kleinen
/// Winkelfehler der ersten Annäherung mit `d` (gemessen bis 9e-5 rad, zurück bis 6e-4 mm); darüber
/// hinaus darf nichts dazukommen.
#[track_caller]
fn there_and_back(s: &Surface, d: f64, r: UvRect) {
    let out = checked(s, d, r);
    let mut tilt: f64 = 0.0;
    for i in 1..157 {
        for j in 1..157 {
            let u = r.u0 + (r.u1 - r.u0) * f64::from(i) / 157.0;
            let v = r.v0 + (r.v1 - r.v0) * f64::from(j) / 157.0;
            tilt = tilt.max(out.surface.normal(u, v).distance(s.normal(u, v)));
        }
    }
    let back = offset_fitted(&out.surface, true, -d, r).unwrap_or_else(|e| panic!("{e:?} {s:?}"));
    let e = error(s, 0.0, &back, r);
    assert!(
        e <= 2.0 * MOST + 1.2 * d.abs() * tilt,
        "{e} {tilt} {s:?} {d}"
    );
}

#[test]
fn oval_cylinders_stay_within_the_limit() {
    let s = oval_cylinder(20.0, 12.0);
    let r = rect(0.0, TAU, 0.0, 30.0);
    for d in [2.0, -2.0, -7.0, 25.0] {
        let fit = checked(&s, d, r);
        // Rundum geschlossen, längs gerade.
        assert!(data(&fit.surface).is_periodic_u());
        assert_eq!(
            (data(&fit.surface).surface().degree_v(), fit.spans.1),
            (1, 1)
        );
    }
    checked(&s, 2.0, rect(0.3, 1.9, -4.0, 9.0));
}

#[test]
fn oval_cones_stay_within_the_limit() {
    let r = rect(-1.0, TAU - 1.0, 0.0, 20.0);
    for (slope, d) in [(-0.4, 2.0), (-0.4, -1.0), (0.3, -2.0), (0.3, 5.0)] {
        checked(&oval_cone(20.0, slope, 0.6), d, r);
    }
}

#[test]
fn a_nearly_round_oval_agrees_with_the_round_offset() {
    let s = oval_cylinder(10.0, 10.0 * (1.0 - 1e-9));
    let fit = checked(&s, 1.5, rect(0.0, TAU, 0.0, 5.0));
    let axis = common::oblique_frame();
    for i in 0..100 {
        let p = fit.surface.point(0.0628 * f64::from(i), 2.0);
        let r = (p - axis.origin).cross(axis.z).length();
        assert!((r - 11.5).abs() <= MOST, "{r}");
    }
}

#[test]
fn ellipsoids_offset_through_their_poles() {
    let s = ellipsoid(30.0, 20.0, 16.0);
    let r = whole(&s);
    for d in [1.0, 2.0, -1.0, -3.0] {
        let fit = checked(&s, d, r);
        assert_eq!(data(&fit.surface).poles_v().len(), 2);
        assert!(data(&fit.surface).is_periodic_u());
    }
}

#[test]
fn a_freeform_ball_offsets_to_a_ball() {
    let s = common::nurbs_sphere_surface(DVec3::new(1.0, 2.0, 3.0), 10.0);
    let fit = checked(&s, 2.5, whole(&s));
    for (u, v) in common::grid(common::nurbs_range(&fit.surface)) {
        let r = fit.surface.point(u, v).distance(DVec3::new(1.0, 2.0, 3.0));
        assert!((r - 12.5).abs() <= MOST, "{r}");
    }
}

#[test]
fn a_reversed_face_offsets_to_the_other_side() {
    let s = oval_cylinder(20.0, 12.0);
    let r = rect(0.0, TAU, 0.0, 30.0);
    let fit = offset_fitted(&s, false, 2.0, r).unwrap();
    assert!(error(&s, -2.0, &fit, r) <= MOST);
}

#[test]
fn the_curvature_radius_is_the_limit() {
    // b²/a = 100/16.
    let s = oval_cylinder(16.0, 10.0);
    let r = rect(0.0, TAU, 0.0, 30.0);
    let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() <= 1e-6 * b;
    assert!(near(least_radius(&s, true, -1.0, r), 6.25));
    assert!(near(least_radius(&s, false, 1.0, r), 6.25));
    assert_eq!(least_radius(&s, true, 1.0, r), None);
    checked(&s, -6.0, r);
    match offset_fitted(&s, true, -6.25, r) {
        Err(OffsetError::Curvature { radius, .. }) => assert!((radius - 6.25).abs() < 1e-5),
        other => panic!("{other:?}"),
    }
    // Nur der benutzte Bereich zählt: An der flachen Seite geht mehr.
    checked(&s, -8.0, rect(1.2, 1.9, 0.0, 30.0));
    // Kegel: am dünnen Ende am engsten.
    let cone = oval_cone(16.0, -0.2, 0.625);
    let thin = least_radius(&cone, true, -1.0, rect(0.0, TAU, 0.0, 30.0)).unwrap();
    let thick = least_radius(&cone, true, -1.0, rect(0.0, TAU, 0.0, 1.0)).unwrap();
    assert!(thin < 0.7 * thick, "{thin} {thick}");
    // Ellipsoid: 16²/30.
    let e = ellipsoid(30.0, 20.0, 16.0);
    let least = least_radius(&e, true, -1.0, whole(&e)).unwrap();
    let exact = 256.0 / 30.0;
    assert!(
        least <= exact * (1.0 + 1e-9) && least >= exact * 0.998,
        "{least}"
    );
    assert!(matches!(
        offset_fitted(&e, true, -10.0, whole(&e)),
        Err(OffsetError::Curvature { .. })
    ));
}

#[test]
fn a_saddle_has_a_limit_on_both_sides() {
    let s = hills(6, 8.0, |i, j| {
        let (x, y) = (i as f64 - 2.5, j as f64 - 2.5);
        x * x - 0.5 * y * y
    });
    let r = whole(&s);
    let (up, down) = (
        least_radius(&s, true, 1.0, r).unwrap(),
        least_radius(&s, true, -1.0, r).unwrap(),
    );
    assert!(up < down, "{up} {down}");
    for (d, ok) in [
        (0.95 * up, true),
        (1.01 * up, false),
        (-0.95 * down, true),
        (-1.01 * down, false),
    ] {
        assert_eq!(offset_fitted(&s, true, d, r).is_ok(), ok, "{d}");
    }
}

#[test]
fn tips_and_creases_are_named() {
    // Bis zur Spitze und darüber hinaus.
    let cone = oval_cone(10.0, -0.5, 0.6);
    for top in [20.0, 25.0] {
        let got = offset_fitted(&cone, true, 1.0, rect(0.0, TAU, 0.0, top));
        assert!(matches!(got, Err(OffsetError::Pole)), "{got:?}");
    }
    // Knick: dreifacher Knoten mit Höhensprung der Tangente.
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0];
    let roof = sheet((3, knots.clone()), 7, 5.0, |i, _| {
        -2.0 * (i as f64 - 3.0).abs()
    });
    assert_eq!(
        offset_fitted(&roof, true, 0.5, whole(&roof)).unwrap_err(),
        OffsetError::Kink
    );
    // Derselbe Knoten ohne Knick, aber mit springender Krümmung, geht.
    let bent = sheet((3, knots), 7, 5.0, |i, j| {
        let x = (i as f64 - 3.0).max(0.0);
        if i <= 4 {
            0.0
        } else {
            0.6 * x + 0.1 * j as f64
        }
    });
    checked(&bent, 0.7, whole(&bent));
}

#[test]
fn analytic_faces_are_not_fitted() {
    let r = rect(0.0, 1.0, 0.0, 1.0);
    for s in [common::plane(), common::cylinder(), common::torus()] {
        assert!(offset_fitted(&s, true, 1.0, r).is_err());
    }
}

#[test]
fn extending_keeps_the_old_face() {
    let s = hills(7, 6.0, |i, j| ((i * 3 + j * 5) % 7) as f64 * 0.4);
    let d = data(&s);
    let long = extended(d, rect(-0.05, 1.08, -0.1, 1.03)).unwrap();
    assert_eq!(long.domain(), ((-0.05, 1.08), (-0.1, 1.03)));
    for (u, v) in common::grid(common::nurbs_range(&s)) {
        assert!(long.point(u, v).distance(s.point(u, v)) < 1e-10);
    }
    // Jenseits des Rands läuft sie glatt weiter: gleiche zweite Ableitung zu beiden Seiten.
    for x in [0.13, 0.5, 0.91] {
        let (a, b) = (long.derivs(-1e-7, x, 2), long.derivs(1e-7, x, 2));
        assert!(a[2][0].distance(b[2][0]) < 1e-2 * (1.0 + a[2][0].length()));
    }
    // Mehr als das halbe letzte Stück (0,25 lang) ist zu viel.
    assert!(extended(d, rect(-0.2, 1.0, 0.0, 1.0)).is_err());
    // Rationale Fläche: der Viertelzylinder läuft rund weiter; am Pol geht es nicht weiter.
    let ball = common::nurbs_sphere_surface(DVec3::ZERO, 10.0);
    let ((_, _), (v0, v1)) = data(&ball).surface().domain();
    assert!(extended(data(&ball), rect(0.0, 1.0, v0 - 0.01, v1)).is_err());
    let tube = common::nurbs_cylinder_surface(DVec3::ZERO, 5.0, 10.0);
    let r = whole(&tube);
    let up = extended(
        data(&tube),
        rect(r.u0, r.u1, r.v0, r.v1 + 0.3 * (r.v1 - r.v0)),
    )
    .unwrap();
    let p = up.point(0.3 * (r.u0 + r.u1), up.domain().1.1);
    assert!(
        (p.truncate().length() - 5.0).abs() < 1e-10 && (p.z.abs() - 13.0).abs() < 1e-9,
        "{p}"
    );
}

#[test]
fn a_range_beyond_the_face_extends_before_offsetting() {
    let s = hills(7, 6.0, |i, j| ((i * 3 + j * 5) % 7) as f64 * 0.2);
    let r = rect(-0.05, 1.0, 0.0, 1.05);
    let fit = offset_fitted(&s, true, 0.8, r).unwrap();
    assert_eq!(whole(&fit.surface), r);
    assert!(error(&s, 0.8, &fit, whole(&s)) <= MOST);
}

#[test]
fn random_ovals_go_there_and_back() {
    let mut dice = Dice(0x5eed_1234_9876_0001);
    for _ in 0..140 {
        let major = dice.roll(2.0, 60.0);
        let ratio = dice.roll(0.3, 0.98);
        let from = dice.roll(-3.0, 3.0);
        let turn = if dice.roll(0.0, 1.0) < 0.5 {
            TAU
        } else {
            dice.roll(0.3, 5.0)
        };
        let height = dice.roll(1.0, 40.0);
        let r = rect(from, from + turn, 0.0, height);
        let s = if dice.roll(0.0, 1.0) < 0.5 {
            oval_cylinder(major, ratio * major)
        } else {
            let steepest = 0.8 * major / height;
            oval_cone(major, dice.roll(-steepest.min(1.5), 1.5), ratio)
        };
        let inward = least_radius(&s, true, -1.0, r).unwrap();
        // Hinaus bis zum Doppelten der Halbachse, hinein bis neun Zehntel des Erlaubten.
        let d = dice.roll(-0.9 * inward, 2.0 * major);
        there_and_back(&s, d, r);
    }
}

#[test]
fn random_freeform_faces_go_there_and_back() {
    let mut dice = Dice(0x5eed_4321_1111_0007);
    // 60 Fälle liefen beim Bauen; so viele dauern fast zwei Minuten.
    for k in 0..16 {
        let step = dice.roll(4.0, 10.0);
        let s = if k % 4 == 0 {
            let (a, b, c) = (
                dice.roll(10.0, 40.0),
                dice.roll(10.0, 40.0),
                dice.roll(10.0, 40.0),
            );
            ellipsoid(a, b, c)
        } else {
            let n = 4 + k % 4;
            hills(n, step, |_, _| dice.roll(-0.25 * step, 0.25 * step))
        };
        let r = whole(&s);
        let side = if dice.roll(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
        let most = least_radius(&s, true, side, r).unwrap_or(f64::INFINITY);
        let d = side * dice.roll(0.05, 0.7) * most.min(10.0);
        there_and_back(&s, d, r);
    }
}

#[test]
fn messages_name_the_limit() {
    let s = oval_cylinder(16.0, 10.0);
    let e = offset_fitted(&s, true, -9.0, rect(0.0, TAU, 0.0, 30.0)).unwrap_err();
    assert!(
        e.to_string().contains("6,25") || e.to_string().contains("6.25"),
        "{e}"
    );
}
