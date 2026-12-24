//! Schnitte mit elliptischen Zylindern und Kegeln (TP 9 E3).

use planora_kernel::boolean::{
    SurfaceIntersection, bounded_nurbs, cancel_at_check_for_tests, checks_for_tests,
    coincident_contacts, imprint, intersect_bounded, intersect_surfaces,
};
use planora_kernel::primitives::{make_cone, make_cylinder};
use planora_kernel::{
    AnalyticKernel, BoolOp, Curve, Kernel, Profile, ProfileLoop, Solid, Surface, section_by_plane,
    section_by_plane_partial,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3};
use std::sync::atomic::AtomicBool;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};

/// Achsverhältnisse vom fast runden bis zum äußersten Fall.
const RATIOS: [f64; 4] = [0.9, 0.5, 0.05, 1e-3];

fn frame() -> Frame {
    Frame::from_origin_normal(DVec3::new(1.0, -2.0, 3.0), DVec3::new(0.2, 0.5, 0.8))
}

fn cylinder(major: f64, minor: f64) -> Surface {
    Surface::EllipticCylinder {
        frame: frame(),
        major,
        minor,
    }
}

fn cone(radius: f64, slope: f64, ratio: f64) -> Surface {
    Surface::EllipticCone {
        frame: frame(),
        radius,
        slope,
        ratio,
    }
}

/// Richtung aus Koordinaten im Rahmen.
fn dir(f: &Frame, x: f64, y: f64, z: f64) -> DVec3 {
    (f.x * x + f.y * y + f.z * z).normalize()
}

fn plane(p: DVec3, n: DVec3) -> Surface {
    Surface::Plane {
        frame: Frame::from_origin_normal(p, n),
    }
}

fn round(origin: DVec3, axis: DVec3, radius: f64) -> Surface {
    Surface::Cylinder {
        frame: Frame::from_origin_normal(origin, axis),
        radius,
    }
}

fn curves(r: SurfaceIntersection) -> Vec<Curve> {
    match r {
        SurfaceIntersection::Curves(cs) => cs,
        other => panic!("Kurven erwartet: {other:?}"),
    }
}

/// Schnitt in beiden Reihenfolgen, gleiche Art verlangt.
fn both(a: &Surface, b: &Surface) -> SurfaceIntersection {
    let (x, y) = (
        intersect_surfaces(a, b, &TOL),
        intersect_surfaces(b, a, &TOL),
    );
    assert_eq!(
        std::mem::discriminant(&x),
        std::mem::discriminant(&y),
        "{x:?}\n{y:?}"
    );
    x
}

fn range(c: &Curve) -> (f64, f64) {
    match c {
        Curve::Line { .. } => (-30.0, 30.0),
        Curve::Circle { .. } | Curve::Ellipse { .. } => (0.0, TAU),
        Curve::Nurbs(n) => n.domain(),
    }
}

/// Abstand von `q` zur Kurve mit den Proben `points` (aus [`samples`]): um die nächste Probe herum
/// verfeinert. Schneller als `Curve::project` bei Kurven mit sehr vielen Kontrollpunkten.
/// `thorough`: auch dort, wo sie zwischen zwei Proben mehrere Täler hat.
fn curve_distance(c: &Curve, points: &[DVec3], q: DVec3, thorough: bool) -> f64 {
    let (t0, t1) = range(c);
    let step = (t1 - t0) / (points.len() - 1) as f64;
    let mut near: Vec<(usize, f64)> = points.iter().map(|p| p.distance(q)).enumerate().collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let at = |t: f64| c.point(t.clamp(t0, t1)).distance(q);
    // Dicht an einer Fast-Kreuzung läuft die Kurve in einem winzigen Stück ihres Parameters um die
    // Ecke; dort hat der Abstand zwischen zwei Proben mehrere Täler.
    let fine = |i: usize| {
        const N: usize = 300;
        let (mut a, mut width) = (t0 + step * (i as f64 - 1.0), 2.0 * step);
        let mut best = f64::INFINITY;
        for _ in 0..5 {
            let (d, k) = (0..=N)
                .map(|k| (at(a + width * k as f64 / N as f64), k))
                .min_by(|x, y| x.0.total_cmp(&y.0))
                .unwrap();
            best = best.min(d);
            a += width * (k as f64 - 1.0) / N as f64;
            width *= 2.0 / N as f64;
        }
        best
    };
    // Mehrere Startstellen: An der Naht einer geschlossenen Kurve zählen beide Enden.
    let quick = near
        .iter()
        .take(4)
        .map(|&(i, coarse)| {
            let (mut a, mut b) = (t0 + step * (i as f64 - 1.0), t0 + step * (i as f64 + 1.0));
            for _ in 0..40 {
                let (l, r) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
                if at(l) < at(r) {
                    b = r;
                } else {
                    a = l;
                }
            }
            coarse.min(at(0.5 * (a + b)))
        })
        .fold(f64::INFINITY, f64::min);
    if !thorough {
        return quick;
    }
    near.iter()
        .take(4)
        .map(|&(i, _)| fine(i))
        .fold(quick, f64::min)
}

fn samples(c: &Curve) -> Vec<DVec3> {
    let (t0, t1) = range(c);
    (0..=997)
        .map(|i| c.point(t0 + (t1 - t0) * i as f64 / 997.0))
        .collect()
}

fn assert_on(cs: &[Curve], surfaces: [&Surface; 2]) {
    assert!(!cs.is_empty());
    for c in cs {
        for p in samples(c) {
            for s in surfaces {
                let d = s.implicit(p).abs();
                assert!(d < 1e-6, "{d:e} neben {s:?} bei {p:?} auf {c:?}");
            }
        }
    }
}

fn is_closed(c: &Curve) -> bool {
    let p = samples(c);
    p[0].distance(p[p.len() - 1]) < 1e-6
}

/// Alle Vorzeichenwechsel von `b` auf einem Raster von `a` (Höhen `vs`) liegen auf einer Kurve:
/// Es fehlt kein Ast und kein Stück.
fn assert_complete(cs: &[Curve], a: &Surface, vs: (f64, f64), b: &Surface) {
    const N: usize = 90;
    let at = |i: f64, j: f64| {
        a.point(
            TAU * i / N as f64 + 0.01,
            vs.0 + (vs.1 - vs.0) * j / N as f64,
        )
    };
    let points: Vec<Vec<DVec3>> = cs.iter().map(samples).collect();
    let mut found = 0;
    for i in 0..N {
        for j in 0..N {
            let (i, j) = (i as f64, j as f64);
            for (di, dj) in [(1.0, 0.0), (0.0, 1.0)] {
                let p = |t: f64| at(i + di * t, j + dj * t);
                let (f0, f1) = (b.implicit(p(0.0)), b.implicit(p(1.0)));
                if f0 * f1 >= 0.0 {
                    continue;
                }
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..50 {
                    let m = 0.5 * (lo + hi);
                    if b.implicit(p(m)) * f0 > 0.0 {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                let q = p(lo);
                let distance = |thorough: bool| {
                    cs.iter()
                        .zip(&points)
                        .map(|(c, points)| curve_distance(c, points, q, thorough))
                        .fold(f64::INFINITY, f64::min)
                };
                let quick = distance(false);
                let d = if quick < 1e-4 { quick } else { distance(true) };
                assert!(d < 1e-4, "{q:?} liegt {d:e} neben allen Kurven");
                found += 1;
            }
        }
    }
    assert!(found > 0, "kein Vorzeichenwechsel");
}

/// Jedes offene Kurvenende schließt an ein anderes an oder liegt außerhalb von `inside`: keine
/// Lücke zwischen Teilstücken.
fn assert_joined(cs: &[Curve], inside: impl Fn(DVec3) -> bool) {
    let mut ends = Vec::new();
    for c in cs.iter().filter(|c| !is_closed(c)) {
        let p = samples(c);
        ends.extend([p[0], p[p.len() - 1]]);
    }
    for (i, p) in ends.iter().enumerate() {
        let next = ends
            .iter()
            .enumerate()
            .any(|(j, q)| j != i && p.distance(*q) <= 1e-6);
        assert!(next || !inside(*p), "loses Ende bei {p:?}");
    }
}

/// Liegt `p` zwischen den Höhen `v0` und `v1` von `s`?
fn between(s: &Surface, (v0, v1): (f64, f64)) -> impl Fn(DVec3) -> bool {
    let f = *s.frame();
    move |p| (v0..=v1).contains(&f.to_local(p).z)
}

/// Randpunkte eines Mantels zwischen den Höhen `v0` und `v1`.
fn rims(s: &Surface, v0: f64, v1: f64) -> Vec<DVec3> {
    (0..32)
        .flat_map(|i| [v0, v1].map(|v| s.point(TAU * i as f64 / 32.0, v)))
        .collect()
}

#[test]
fn affine_images_are_exact() {
    let f = frame();
    let squeeze = DMat4::from_scale(DVec3::new(1.0, 0.02, 3.0))
        * DMat4::from_translation(DVec3::new(4.0, 5.0, -6.0))
        * DMat4::from_rotation_x(0.7);
    let mirror = DMat4::from_scale(DVec3::new(-1.0, 2.0, 0.5));
    let nurbs = NurbsCurve::elliptic_arc(f.origin, f.x * 4.0, f.y * 2.0, 0.3, 4.0).unwrap();
    let all = [
        Curve::Line {
            origin: f.origin,
            dir: f.x,
        },
        Curve::Circle {
            frame: f,
            radius: 5.0,
        },
        Curve::Ellipse {
            frame: f,
            major: 5.0,
            minor: 2.0,
        },
        Curve::nurbs(nurbs),
    ];
    for m in [squeeze, mirror, DMat4::IDENTITY] {
        for c in &all {
            let image = c.affine_image(&m).unwrap();
            let (t0, t1) = c.domain().unwrap_or((-3.0, 9.0));
            let mut last: Option<f64> = None;
            for i in 0..=100 {
                let t = t0 + (t1 - t0) * i as f64 / 100.0;
                let want = m.transform_point3(c.point(t));
                let at = image.project(want);
                assert!(image.point(at).distance(want) < 1e-12, "{c:?} {t}");
                // Gleiche Richtung.
                let step = m.transform_vector3(c.tangent(t));
                assert!(step.dot(image.tangent(at)) > 0.0, "{c:?} {t}");
                // Gleicher Durchlauf: Der Winkel verschiebt sich nur um einen festen Betrag.
                if matches!(image, Curve::Circle { .. } | Curve::Ellipse { .. }) {
                    let shift = (at - t).rem_euclid(TAU);
                    let gap = (shift - *last.get_or_insert(shift) + PI).rem_euclid(TAU) - PI;
                    assert!(gap.abs() < 1e-9, "{c:?} {t}: {gap}");
                }
            }
            if let Curve::Ellipse {
                frame,
                major,
                minor,
            } = &image
            {
                assert!(major >= minor && *minor > 0.0);
                assert!(frame.is_orthonormal(1e-12));
            }
        }
    }
    assert!(matches!(
        all[1].affine_image(&DMat4::IDENTITY).unwrap(),
        Curve::Circle { .. }
    ));
}

#[test]
fn an_ellipse_becomes_a_circle_again() {
    let f = frame();
    let c = Curve::Ellipse {
        frame: f,
        major: 5.0,
        minor: 0.005,
    };
    let m = cylinder(5.0, 0.005).round_map().unwrap();
    let Curve::Circle { frame, radius } = c.affine_image(&m).unwrap() else {
        panic!("kein Kreis")
    };
    assert!((radius - 5.0).abs() < 1e-11);
    assert!(frame.z.distance(f.z) < 1e-12 && frame.origin.distance(f.origin) < 1e-12);
}

#[test]
fn impossible_images_are_refused() {
    let circle = Curve::Circle {
        frame: Frame::WORLD,
        radius: 2.0,
    };
    let line = Curve::Line {
        origin: DVec3::ZERO,
        dir: DVec3::X,
    };
    let flat = DMat4::from_scale(DVec3::new(0.0, 1.0, 1.0));
    let mut perspective = DMat4::IDENTITY;
    perspective.x_axis.w = 0.01;
    let broken = DMat4::from_scale(DVec3::new(f64::NAN, 1.0, 1.0));
    for c in [&circle, &line] {
        for m in [&flat, &perspective, &broken] {
            assert!(c.affine_image(m).is_err(), "{c:?} {m:?}");
        }
    }
}

/// Das Kennzeichen „exakter Quadrikschnitt“ sagt einen Abstand zu; Vergrößern hebt ihn auf.
#[test]
fn only_a_shrinking_image_stays_an_exact_quadric() {
    let c = NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X, DVec3::Y, 0.0, 1.0)
        .unwrap()
        .with_exact_quadric();
    let c = Curve::nurbs(c);
    let exact = |m: DMat4| match c.affine_image(&m).unwrap() {
        Curve::Nurbs(n) => n.is_exact_quadric(),
        other => panic!("{other:?}"),
    };
    let turn = DMat4::from_rotation_z(0.6) * DMat4::from_rotation_x(1.1);
    let unmap = turn * DMat4::from_scale(DVec3::new(1.0, 1e-3, 1.0)) * turn.inverse();
    assert!(exact(turn));
    assert!(exact(unmap));
    assert!(!exact(unmap.inverse()));
    assert!(!exact(DMat4::from_scale(DVec3::new(1.0, 1.0, 1.001))));
}

#[test]
fn a_plane_cuts_an_elliptic_cylinder_in_lines_or_an_ellipse() {
    let f = frame();
    for k in RATIOS {
        let s = cylinder(5.0, 5.0 * k);
        // Quer: die Grundellipse selbst.
        let p = plane(f.point(0.0, 0.0, 4.0), f.z);
        let cs = curves(both(&s, &p));
        let [Curve::Ellipse { major, minor, .. }] = &cs[..] else {
            panic!("{cs:?}")
        };
        assert!((major - 5.0).abs() < 1e-11 && (minor - 5.0 * k).abs() < 1e-11);
        assert_on(&cs, [&s, &p]);
        // Schräg in mehreren Richtungen, auch sehr steil.
        for (x, y, z) in [(0.4, 0.3, 1.0), (1.0, 0.0, 0.2), (0.0, 1.0, 0.1)] {
            let p = plane(f.point(1.0, 2.0, 4.0), dir(&f, x, y, z));
            let cs = curves(both(&s, &p));
            assert!(matches!(&cs[..], [Curve::Ellipse { .. }]), "{cs:?}");
            assert_on(&cs, [&s, &p]);
        }
        // Längs: zwei Mantellinien.
        for a in [0.0, 0.7, FRAC_PI_2, 4.0] {
            let p = plane(
                f.point(0.1 * a.cos(), 0.1 * k, 9.0),
                dir(&f, a.cos(), a.sin(), 0.0),
            );
            let cs = curves(both(&s, &p));
            assert!(
                matches!(&cs[..], [Curve::Line { .. }, Curve::Line { .. }]),
                "{cs:?}"
            );
            assert_on(&cs, [&s, &p]);
        }
    }
}

/// Ein Kegel ohne Steigung ist ein Zylinder, auch hier.
#[test]
fn a_cone_without_slope_is_cut_like_a_cylinder() {
    let f = frame();
    let s = cone(5.0, 0.0, 0.4);
    let along = plane(f.origin, f.y);
    assert_eq!(curves(both(&s, &along)).len(), 2);
    let across = plane(f.origin, dir(&f, 0.3, 0.4, 1.0));
    let cs = curves(both(&s, &across));
    assert!(matches!(&cs[..], [Curve::Ellipse { .. }]), "{cs:?}");
    assert_on(&cs, [&s, &across]);
    assert!(matches!(
        both(&s, &cylinder(5.0, 2.0)),
        SurfaceIntersection::Coincident
    ));
}

/// Um die große Achse gekippt, bis die kleine gleich lang erscheint: ein Kreis.
#[test]
fn the_circular_section_is_a_circle() {
    let f = frame();
    let s = cylinder(5.0, 3.0);
    let (cos, sin) = (0.6, 0.8);
    let p = plane(f.origin, dir(&f, 0.0, sin, cos));
    let cs = curves(both(&s, &p));
    let [Curve::Circle { radius, .. }] = &cs[..] else {
        panic!("{cs:?}")
    };
    assert!((radius - 5.0).abs() < 1e-11);
    assert_on(&cs, [&s, &p]);
}

/// Berührung zählt im wirklichen Raum: knapp innerhalb und außerhalb der Toleranz, rundum.
#[test]
fn a_plane_beside_the_cylinder_touches_within_the_real_tolerance() {
    let f = frame();
    for k in RATIOS {
        let s = cylinder(5.0, 5.0 * k);
        for i in 0..24 {
            let a = TAU * i as f64 / 24.0;
            let n = dir(&f, a.cos(), a.sin(), 0.0);
            let reach = 5.0 * a.cos().hypot(k * a.sin());
            let at = |gap: f64| plane(f.point(0.0, 0.0, 7.0) + n * (reach + gap), n);
            for gap in [-0.8e-6, 0.0, 0.8e-6] {
                let r = both(&s, &at(gap));
                assert!(
                    matches!(r, SurfaceIntersection::Touch),
                    "{k} {a} {gap}: {r:?}"
                );
            }
            for gap in [1.2e-6, 1e-3] {
                let r = both(&s, &at(gap));
                assert!(
                    matches!(r, SurfaceIntersection::None),
                    "{k} {a} {gap}: {r:?}"
                );
            }
            let p = at(-1.2e-6);
            let cs = curves(both(&s, &p));
            assert_eq!(cs.len(), 2, "{k} {a}");
            assert_on(&cs, [&s, &p]);
        }
    }
}

#[test]
fn a_plane_cuts_an_elliptic_cone() {
    let f = frame();
    for k in RATIOS {
        // Spitze bei v = 12.
        let s = cone(6.0, -0.5, k);
        // Quer und schräg: Ellipse.
        for (x, y, z) in [
            (0.0, 0.0, 1.0),
            (3e-5, 0.0, 1.0),
            (0.3, 0.2, 1.0),
            (0.0, 0.8, 1.0),
        ] {
            let p = plane(f.point(0.0, 0.0, 2.0), dir(&f, x, y, z));
            let cs = curves(both(&s, &p));
            assert!(matches!(&cs[..], [Curve::Ellipse { .. }]), "{cs:?}");
            assert_on(&cs, [&s, &p]);
        }
        // Durch die Achse: zwei Mantellinien (bis zur Spitze geprüft).
        for a in [0.0, 0.7, FRAC_PI_2] {
            let p = plane(f.point(0.0, 0.0, 1.0), dir(&f, a.cos(), a.sin(), 0.0));
            let cs = curves(both(&s, &p));
            assert_eq!(cs.len(), 2);
            for c in &cs {
                assert!(matches!(c, Curve::Line { .. }));
                for p in samples(c).into_iter().filter(|p| f.to_local(*p).z < 12.0) {
                    assert!(s.implicit(p).abs() < 1e-9);
                }
            }
        }
        // Quer hinter der Spitze: nichts. Durch die Spitze: Berührung.
        let behind = plane(f.point(0.0, 0.0, 13.0), dir(&f, 0.1, 0.0, 1.0));
        assert!(matches!(both(&s, &behind), SurfaceIntersection::None));
        for off in [0.0, 0.9e-6, -0.9e-6] {
            for (x, z) in [(0.0, 1.0), (0.1, 1.0)] {
                let n = dir(&f, x, 0.0, z);
                let p = plane(f.point(0.0, 0.0, 12.0) + n * off, n);
                let r = both(&s, &p);
                assert!(matches!(r, SurfaceIntersection::Touch), "{k} {off}: {r:?}");
            }
        }
    }
}

/// Ebene schräg durch die Spitze: zwei Geraden, auch wenn sie im gestreckten Raum weit neben der
/// Spitze läge.
#[test]
fn a_plane_through_the_apex_gives_two_lines() {
    let f = frame();
    for k in RATIOS {
        let s = cone(6.0, -0.5, k);
        let apex = f.point(0.0, 0.0, 12.0);
        for a in [0.0, 0.9, FRAC_PI_2] {
            // Nur wenig gegen die Achse geneigt, damit die Ebene den Mantel schneidet.
            let n = dir(&f, a.cos(), a.sin(), 0.1 * k);
            for off in [0.0, 0.9e-6, -0.9e-6] {
                let p = plane(apex + n * off, n);
                let cs = curves(both(&s, &p));
                assert_eq!(cs.len(), 2, "{k} {a} {off}");
                for c in &cs {
                    assert!(matches!(c, Curve::Line { .. }));
                    for q in samples(c).into_iter().filter(|q| f.to_local(*q).z < 12.0) {
                        assert!(s.implicit(q).abs() < 1.5e-6 && p.implicit(q).abs() < 1.5e-6);
                    }
                }
            }
        }
    }
}

/// Eine Tangentialebene durch die Spitze: nur Berührung; eine Spur gekippt zwei Geraden oder nur
/// die Spitze (auch das ist Berührung).
#[test]
fn a_tangent_plane_of_the_cone_touches() {
    let f = frame();
    for k in RATIOS {
        let s = cone(6.0, -0.5, k);
        let apex = f.point(0.0, 0.0, 12.0);
        for u in [0.0, 0.4, 1.2, FRAC_PI_2, 3.0] {
            let n = s.normal(u, 0.0);
            let along = (s.point(u, 0.0) - apex).normalize();
            let tilted = |a: f64| {
                let n = (n * a.cos() + along * a.sin()).normalize();
                plane(apex, n)
            };
            assert!(matches!(both(&s, &tilted(0.0)), SurfaceIntersection::Touch));
            let results = [1e-6, -1e-6].map(|a| both(&s, &tilted(a)));
            let cut = results
                .iter()
                .filter(|r| matches!(r, SurfaceIntersection::Curves(cs) if cs.len() == 2))
                .count();
            let touch = results
                .iter()
                .filter(|r| matches!(r, SurfaceIntersection::Touch))
                .count();
            assert_eq!((cut, touch), (1, 1), "{k} {u}: {results:?}");
        }
    }
}

/// Parabel und Hyperbel brauchen eine Begrenzung: ohne sie wie beim runden Kegel kein Ergebnis,
/// mit Randpunkten exakte Bézier-Stücke.
#[test]
fn open_conics_need_the_rims() {
    let f = frame();
    for k in RATIOS {
        let s = cone(6.0, -0.5, k);
        let pts = rims(&s, 0.0, 10.0);
        // Achsparallel (Hyperbel) und parallel zu einer Mantellinie (Parabel).
        let hyperbola = plane(f.point(2.0, 0.0, 0.0), f.x);
        let parabola = plane(f.point(2.0, 0.0, 0.0), dir(&f, 1.0, 0.0, 0.5));
        for p in [&hyperbola, &parabola] {
            assert!(matches!(both(&s, p), SurfaceIntersection::Unsupported));
            let cs = curves(intersect_bounded(&s, &pts, p, &[], &TOL));
            assert!(
                cs.iter()
                    .all(|c| matches!(c, Curve::Nurbs(n) if n.degree() == 2))
            );
            assert_on(&cs, [&s, p]);
            assert_complete(&cs, &s, (0.0, 10.0), p);
        }
    }
}

#[test]
fn the_same_elliptic_cylinder_is_coincident() {
    let f = frame();
    for k in RATIOS {
        let s = cylinder(5.0, 5.0 * k);
        // Verschoben, umgedreht, halb gedreht: dieselbe Fläche.
        let shifted = Frame {
            origin: f.point(0.0, 0.0, -17.0),
            ..f
        };
        let flipped = Frame {
            origin: f.point(0.0, 0.0, 5.0),
            x: f.x,
            y: -f.y,
            z: -f.z,
        };
        let turned = Frame {
            x: -f.x,
            y: -f.y,
            ..f
        };
        for frame in [f, shifted, flipped, turned] {
            let o = Surface::EllipticCylinder {
                frame,
                major: 5.0,
                minor: 5.0 * k,
            };
            assert!(matches!(both(&s, &o), SurfaceIntersection::Coincident));
        }
        // Knapp innerhalb der Toleranz versetzt (auch quer zur kleinen Halbachse).
        for (x, y) in [(0.8e-6, 0.0), (0.0, 0.8e-6), (-0.5e-6, 0.5e-6)] {
            let o = Surface::EllipticCylinder {
                frame: Frame {
                    origin: f.point(x, y, 3.0),
                    ..f
                },
                major: 5.0,
                minor: 5.0 * k,
            };
            let r = both(&s, &o);
            assert!(matches!(r, SurfaceIntersection::Coincident), "{k}: {r:?}");
        }
        // Knapp außerhalb ist es eine andere Fläche.
        for (x, y) in [(3e-6, 0.0), (0.0, 3e-6)] {
            let o = Surface::EllipticCylinder {
                frame: Frame {
                    origin: f.point(x, y, 3.0),
                    ..f
                },
                major: 5.0,
                minor: 5.0 * k,
            };
            let r = both(&s, &o);
            assert!(!matches!(r, SurfaceIntersection::Coincident), "{k}: {r:?}");
        }
        // Größer mit gleichem Verhältnis: ineinander, kein Punkt gemeinsam.
        let bigger = cylinder(5.5, 5.5 * k);
        assert!(matches!(both(&s, &bigger), SurfaceIntersection::None));
    }
}

#[test]
fn the_same_elliptic_cone_is_coincident() {
    let f = frame();
    for k in RATIOS {
        let s = cone(6.0, -0.5, k);
        let same = Surface::EllipticCone {
            frame: Frame {
                origin: f.point(0.0, 0.0, 2.0),
                x: f.x,
                y: -f.y,
                z: -f.z,
            },
            radius: 5.0,
            slope: 0.5,
            ratio: k,
        };
        assert!(matches!(both(&s, &same), SurfaceIntersection::Coincident));
        // Die andere Schale desselben Doppelkegels berührt nur in der Spitze.
        let mirrored = Surface::EllipticCone {
            frame: f,
            radius: -6.0,
            slope: 0.5,
            ratio: k,
        };
        let r = both(&s, &mirrored);
        assert!(!matches!(r, SurfaceIntersection::Coincident), "{k}: {r:?}");
        // Etwas andere Steigung ist eine andere Fläche.
        let other = cone(6.0, -0.500_01, k);
        assert!(!matches!(both(&s, &other), SurfaceIntersection::Coincident));
    }
}

#[test]
fn coaxial_same_ratio_uses_the_round_case() {
    let f = frame();
    for k in RATIOS {
        let c = cone(6.0, -0.5, k);
        // Zylinder im Kegel: eine Ellipse auf der Höhe v = 2.
        let s = cylinder(5.0, 5.0 * k);
        let cs = curves(both(&s, &c));
        let [Curve::Ellipse { frame, major, .. }] = &cs[..] else {
            panic!("{cs:?}")
        };
        assert!(frame.origin.distance(f.point(0.0, 0.0, 2.0)) < 1e-9);
        assert!((major - 5.0).abs() < 1e-9);
        assert_on(&cs, [&s, &c]);
        // Zwei Kegel gegeneinander.
        let d = cone(2.0, 0.5, k);
        let cs = curves(both(&c, &d));
        assert!(matches!(&cs[..], [Curve::Ellipse { .. }]), "{cs:?}");
        assert_on(&cs, [&c, &d]);
        // Treffen sie sich nur hinter der Spitze, haben sie nichts gemeinsam.
        let e = cone(5.0, -0.4, k);
        assert!(matches!(both(&c, &e), SurfaceIntersection::Curves(_)));
        let e = cone(5.0, -0.25, k);
        assert!(matches!(
            both(&c, &cone(0.5, -0.5, k)),
            SurfaceIntersection::None
        ));
        assert_on(&curves(both(&c, &e)), [&c, &e]);
    }
}

/// Gleiche Achsrichtung, gleiches Verhältnis, versetzt: zwei Mantellinien; die Berührung außen und
/// innen zählt im wirklichen Raum.
#[test]
fn parallel_cylinders_of_the_same_ratio() {
    let f = frame();
    for k in RATIOS {
        let a = cylinder(5.0, 5.0 * k);
        for i in 0..12 {
            let t = TAU * i as f64 / 12.0 + 0.1;
            let (r, e) = (2.0, (t.cos(), k * t.sin()));
            // Wirklicher Abstand paralleler Tangentialebenen je Längeneinheit im runden Raum.
            let real = 1.0 / t.cos().hypot(t.sin() / k);
            let at = |d: f64| Surface::EllipticCylinder {
                frame: Frame {
                    origin: f.point(e.0 * d, e.1 * d, 8.0),
                    ..f
                },
                major: r,
                minor: r * k,
            };
            for (touch, outward) in [(7.0, 1.0), (3.0, -1.0)] {
                for gap in [-0.7e-6, 0.7e-6] {
                    let b = at(touch + gap / real);
                    let m = both(&a, &b);
                    assert!(matches!(m, SurfaceIntersection::Touch), "{k} {t}: {m:?}");
                }
                let b = at(touch + outward * 1.5e-6 / real);
                assert!(matches!(both(&a, &b), SurfaceIntersection::None));
                let b = at(touch - outward * 1.5e-6 / real);
                assert_eq!(curves(both(&a, &b)).len(), 2);
            }
            let b = at(5.0);
            let cs = curves(both(&a, &b));
            assert!(matches!(&cs[..], [Curve::Line { .. }, Curve::Line { .. }]));
            assert_on(&cs, [&a, &b]);
        }
    }
}

/// Rahmen um `o` mit der Achse in der (x, z)-Ebene von [`frame`], um `angle` gegen z geneigt; `y`
/// bleibt gemeinsam.
fn leaning(o: DVec3, angle: f64) -> Frame {
    let f = frame();
    let z = dir(&f, angle.sin(), 0.0, angle.cos());
    Frame {
        origin: o,
        x: f.y.cross(z),
        y: f.y,
        z,
    }
}

/// Exakte Kurven: Kegelschnitte oder als exakt gekennzeichnete Quadrikschnitte.
fn assert_exact(cs: &[Curve]) {
    for c in cs {
        let exact = match c {
            Curve::Nurbs(n) => n.is_exact_quadric(),
            _ => true,
        };
        assert!(exact, "nur angenähert: {c:?}");
    }
}

/// Exakt, auf beiden Flächen und ohne fehlenden Ast.
fn assert_exact_and_complete(cs: &[Curve], a: &Surface, b: &Surface) {
    assert_exact(cs);
    assert_on(cs, [a, b]);
    assert_complete(cs, a, (-14.0, 14.0), b);
    assert_joined(cs, |_| true);
}

/// Zwei Bohrungen quer zueinander, quer zu beiden Achsen gestaucht: Eine Streckung macht beide
/// rund, auch wenn die Achsen nicht parallel sind.
#[test]
fn crossing_cylinders_with_a_common_stretch_are_exact() {
    let f = frame();
    for k in [0.5, 0.05] {
        let a = cylinder(5.0, 5.0 * k);
        for angle in [FRAC_PI_2, 1.0] {
            let at = |major: f64, y: f64| Surface::EllipticCylinder {
                frame: leaning(f.point(0.0, y, 0.0), angle),
                major,
                minor: major * k,
            };
            // Gleich groß: zwei Ellipsen, die sich kreuzen.
            let b = at(5.0, 0.0);
            let cs = curves(both(&a, &b));
            assert!(
                matches!(&cs[..], [Curve::Ellipse { .. }, Curve::Ellipse { .. }]),
                "{cs:?}"
            );
            assert_exact_and_complete(&cs, &a, &b);
            // Dünner, durch die Achse und versetzt.
            for y in [0.0, 0.7 * k] {
                let b = at(3.0, y);
                let cs = curves(both(&a, &b));
                assert_eq!(cs.len(), 2);
                assert_exact_and_complete(&cs, &a, &b);
            }
            // Angeschnitten: eine Schleife.
            let b = at(3.0, 4.0 * k);
            let cs = curves(both(&a, &b));
            assert_eq!(cs.len(), 1);
            assert_exact_and_complete(&cs, &a, &b);
            // Von innen am Scheitel der kleinen Halbachse berührt und zugleich geschnitten: die Acht.
            let b = at(3.0, 2.0 * k);
            let cs = curves(both(&a, &b));
            assert_exact_and_complete(&cs, &a, &b);
        }
    }
}

/// Fast gleiche Radien und fast genau sich schneidende Achsen: Der Ast fehlt weder knapp innerhalb
/// noch knapp außerhalb der Toleranz.
#[test]
fn nearly_equal_crossing_cylinders_are_complete() {
    let f = frame();
    for k in [0.5, 0.05] {
        let a = cylinder(5.0, 5.0 * k);
        for angle in [FRAC_PI_2, 1.0] {
            // Wirklicher Unterschied an der Berührstelle (Scheitel der kleinen Halbachse).
            for real in [0.8e-6, 1.2e-6, -0.8e-6, -1.2e-6] {
                for (major, y) in [(5.0 + real / k, 0.0), (5.0, real)] {
                    let b = Surface::EllipticCylinder {
                        frame: leaning(f.point(0.0, y, 0.0), angle),
                        major,
                        minor: major * k,
                    };
                    let (pa, pb) = (rims(&a, -14.0, 14.0), rims(&b, -14.0, 14.0));
                    let cs = curves(intersect_bounded(&a, &pa, &b, &pb, &TOL));
                    assert_exact_and_complete(&cs, &a, &b);
                }
            }
        }
    }
}

/// Von außen am gemeinsamen Lot: Berührung zählt im wirklichen Raum.
#[test]
fn crossing_cylinders_touch_within_the_real_tolerance() {
    let f = frame();
    for k in [0.5, 0.05, 1e-3] {
        let a = cylinder(5.0, 5.0 * k);
        for angle in [FRAC_PI_2, 1.0] {
            let at = |gap: f64| Surface::EllipticCylinder {
                frame: leaning(f.point(0.0, 8.0 * k + gap, 0.0), angle),
                major: 3.0,
                minor: 3.0 * k,
            };
            for gap in [-0.8e-6, 0.0, 0.8e-6] {
                let r = both(&a, &at(gap));
                assert!(matches!(r, SurfaceIntersection::Touch), "{k} {gap}: {r:?}");
            }
            let r = both(&a, &at(1.2e-6));
            assert!(matches!(r, SurfaceIntersection::None), "{k}: {r:?}");
            // Knapp jenseits der Toleranz ist die Schleife winzig. Den runden Weg überfordert das
            // bis etwa 1e-5 auch bei runden Zylindern: dann abgelehnt, aber nie als Berührung.
            match intersect_surfaces(&a, &at(-1.2e-6), &TOL) {
                SurfaceIntersection::Curves(cs) => {
                    assert_exact(&cs);
                    assert_on(&cs, [&a, &at(-1.2e-6)]);
                }
                SurfaceIntersection::Unsupported => {}
                other => panic!("{k}: {other:?}"),
            }
            let b = at(-1e-4);
            let cs = curves(both(&a, &b));
            assert_exact(&cs);
            assert_on(&cs, [&a, &b]);
        }
    }
}

/// Ein runder Zylinder oder Kegel entlang der Streckrichtung bleibt rund.
#[test]
fn a_round_partner_along_the_stretch_is_exact() {
    let f = frame();
    for k in [0.5, 0.05] {
        let along = Frame {
            origin: f.point(0.4, 0.0, 1.0),
            x: f.z,
            y: f.x,
            z: f.y,
        };
        let bore = Surface::Cylinder {
            frame: along,
            radius: 1.5,
        };
        let sink = Surface::Cone {
            frame: along,
            radius: 2.0,
            slope: 0.3,
        };
        let a = cylinder(5.0, 5.0 * k);
        for b in [&bore, &sink] {
            let cs = curves(both(&a, b));
            assert_eq!(cs.len(), 2, "{k}");
            assert_exact_and_complete(&cs, &a, b);
        }
        let c = cone(6.0, -0.5, k);
        let cs = curves(both(&c, &bore));
        assert_exact(&cs);
        assert_on(&cs, [&c, &bore]);
        assert_complete(&cs, &c, (-8.0, 11.9), &bore);
    }
}

#[test]
fn a_cone_partner_with_a_common_stretch_is_exact() {
    let f = frame();
    for k in [0.5, 0.05] {
        let c = cone(6.0, -0.5, k);
        for angle in [FRAC_PI_2, 1.2] {
            for (major, y) in [(1.5, 0.0), (1.0, 0.8 * k)] {
                let b = Surface::EllipticCylinder {
                    frame: leaning(f.point(0.0, y, 1.0), angle),
                    major,
                    minor: major * k,
                };
                let cs = curves(both(&c, &b));
                assert_eq!(cs.len(), 2, "{k} {angle}");
                assert_exact(&cs);
                assert_on(&cs, [&c, &b]);
                assert_complete(&cs, &c, (-10.0, 11.9), &b);
            }
        }
    }
}

/// Entlang der gemeinsamen Richtung verlängert statt gestaucht: Gemeinsam sind die großen
/// Halbachsen. Und in allen drei Richtungen verschieden gestreckt.
#[test]
fn stretched_bodies_have_a_common_stretch_too() {
    let f = frame();
    for k in [0.5, 0.05] {
        // Achsen z und y, beide mit der großen Halbachse entlang x.
        let a = cylinder(5.0, 5.0 * k);
        let turned = |origin: DVec3| Frame {
            origin,
            x: f.x,
            y: -f.z,
            z: f.y,
        };
        for (major, count) in [(5.0, 2), (3.0, 2)] {
            let b = Surface::EllipticCylinder {
                frame: turned(f.origin),
                major,
                minor: major * k,
            };
            let cs = curves(both(&a, &b));
            assert_eq!(cs.len(), count);
            assert_exact(&cs);
            assert_on(&cs, [&a, &b]);
            assert_complete(&cs, &a, (-6.0, 6.0), &b);
        }
        // Achsen z und x; Halbachsen y und z des zweiten in einem anderen Verhältnis.
        let b = Surface::EllipticCylinder {
            frame: Frame {
                origin: f.point(0.0, 0.0, 1.0),
                x: f.z,
                y: -f.y,
                z: f.x,
            },
            major: 8.0,
            minor: 5.0 * k,
        };
        let cs = curves(both(&a, &b));
        assert!(
            matches!(&cs[..], [Curve::Ellipse { .. }, Curve::Ellipse { .. }]),
            "{cs:?}"
        );
        assert_exact_and_complete(&cs, &a, &b);
        // Runde Bohrung entlang x, weder parallel zur Streckung noch elliptisch.
        let b = round(f.point(0.0, 0.0, 1.0), f.x, 2.0 * k);
        let cs = curves(both(&a, &b));
        assert_eq!(cs.len(), 2);
        assert_exact_and_complete(&cs, &a, &b);
    }
}

/// Ineinander, entlang der großen Halbachse versetzt: Am nächsten kommen sich sehr flache Zylinder
/// an der kleinen Halbachse, nicht auf der Verbindung der Mitten.
#[test]
fn nested_flat_cylinders_touch_at_the_minor_axis() {
    let f = frame();
    let at = |major: f64, x: f64| Surface::EllipticCylinder {
        frame: Frame {
            origin: f.point(x, 0.0, 2.0),
            ..f
        },
        major,
        minor: major * 1e-3,
    };
    let a = at(5.0, 0.0);
    let r = both(&a, &at(4.9991, 1e-4));
    assert!(matches!(r, SurfaceIntersection::Touch), "{r:?}");
    // Abstand dort 1,2e-6.
    let r = both(&a, &at(4.9988, 1e-4));
    assert!(matches!(r, SurfaceIntersection::None), "{r:?}");
}

/// Mantel des runden Zylinders um `origin` entlang `axis`, der mit `factor` entlang der
/// Einheitsrichtung `along` gestreckt ist (Bezugspunkt: Ursprung von [`frame`]).
fn scaled(origin: DVec3, axis: DVec3, radius: f64, along: DVec3, factor: f64) -> Surface {
    let center = frame().origin;
    let s = |v: DVec3| v + along * ((factor - 1.0) * v.dot(along));
    let f = Frame::from_origin_normal(origin, axis);
    let z = s(f.z).normalize();
    let flat = |v: DVec3| (v - z * v.dot(z)) * radius;
    let (p, q) = (flat(s(f.x)), flat(s(f.y)));
    let (sin, cos) = (0.5 * (2.0 * p.dot(q)).atan2(p.dot(p) - q.dot(q))).sin_cos();
    let (long, short) = (p * cos + q * sin, q * cos - p * sin);
    let (major, minor) = (long.length(), short.length());
    let x = long / major;
    let frame = Frame {
        origin: center + s(origin - center),
        x,
        y: z.cross(x),
        z,
    };
    if major - minor < 1e-12 * major {
        Surface::Cylinder {
            frame,
            radius: major,
        }
    } else {
        Surface::EllipticCylinder {
            frame,
            major,
            minor,
        }
    }
}

/// Halbe Breite des Zylinders `s` in Richtung `n`.
fn half_width(s: &Surface, n: DVec3) -> f64 {
    let f = s.frame();
    let (major, minor) = match s {
        Surface::Cylinder { radius, .. } => (*radius, *radius),
        Surface::EllipticCylinder { major, minor, .. } => (*major, *minor),
        _ => unreachable!(),
    };
    (major * n.dot(f.x)).hypot(minor * n.dot(f.y))
}

/// In beiden Reihenfolgen dieselbe Zahl exakter, vollständiger Kurven.
fn assert_both_orders(a: &Surface, b: &Surface, count: usize) {
    for (a, b) in [(a, b), (b, a)] {
        let cs = curves(intersect_surfaces(a, b, &TOL));
        assert_eq!(cs.len(), count, "{a:?}\n{b:?}");
        assert_exact_and_complete(&cs, a, b);
    }
}

/// Richtung in der (x, z)-Ebene von [`frame`], um `degrees` gegen z geneigt.
fn tilted(degrees: f64) -> DVec3 {
    let (sin, cos) = degrees.to_radians().sin_cos();
    dir(&frame(), sin, 0.0, cos)
}

/// Rohrabzweige, in einer Richtung gestreckt, die zu keiner Achse passen muss: Die gemeinsame
/// Streckung gibt es immer, unabhängig von der Reihenfolge.
#[test]
fn scaled_branches_are_exact_in_both_orders() {
    let f = frame();
    for (first, second) in [(0.0, 45.0), (30.0, 75.0), (0.0, 90.0)] {
        for along in [f.x, f.y, f.z, dir(&f, 0.4, -0.7, 0.6)] {
            for factor in [0.5, 1.5, 0.05] {
                let a = scaled(f.origin, tilted(first), 5.0, along, factor);
                // Gleich groß durch einen Punkt: zwei Ellipsen.
                let b = scaled(f.origin, tilted(second), 5.0, along, factor);
                assert_both_orders(&a, &b, 2);
                assert!(
                    curves(both(&a, &b))
                        .iter()
                        .all(|c| matches!(c, Curve::Ellipse { .. } | Curve::Circle { .. }))
                );
                // Dünner: durch die Achse und windschief daran vorbei.
                for offset in [0.0, 0.7] {
                    let o = f.point(0.0, offset, 0.0);
                    let b = scaled(o, tilted(second), 3.0, along, factor);
                    assert_both_orders(&a, &b, 2);
                }
            }
        }
    }
}

/// Zwei beliebige elliptische Zylinder mit windschiefen Achsen: Auch ohne gemeinsamen Ursprung in
/// einem gestreckten Körper macht eine Abbildung beide rund.
#[test]
fn unrelated_skew_cylinders_are_exact() {
    let f = frame();
    let at = |o: DVec3, axis: DVec3, major: f64, minor: f64| Surface::EllipticCylinder {
        frame: Frame::from_origin_normal(o, axis),
        major,
        minor,
    };
    let a = at(f.origin, dir(&f, 0.1, 0.2, 1.0), 5.0, 3.0);
    let b = at(f.point(0.3, 0.6, 1.0), dir(&f, 1.0, 0.3, 0.4), 1.5, 0.4);
    let c = round(f.point(0.4, 0.3, 1.0), dir(&f, 1.0, 1.0, 0.3), 1.0);
    assert_both_orders(&a, &b, 2);
    assert_both_orders(&a, &c, 2);
}

/// Achsen nur 2° auseinander.
#[test]
fn branches_at_a_small_angle_are_exact() {
    let f = frame();
    for along in [f.x, f.y, f.z, dir(&f, 0.4, -0.7, 0.6)] {
        for factor in [0.5, 1.5] {
            let a = scaled(f.origin, tilted(0.0), 5.0, along, factor);
            for radius in [5.0, 3.0] {
                let b = scaled(f.origin, tilted(2.0), radius, along, factor);
                for (a, b) in [(&a, &b), (&b, &a)] {
                    let cs = curves(intersect_surfaces(a, b, &TOL));
                    assert_eq!(cs.len(), 2);
                    assert_exact(&cs);
                    assert_on(&cs, [a, b]);
                    assert_complete(&cs, a, (-300.0, 300.0), b);
                    assert_joined(&cs, |_| true);
                }
            }
        }
    }
}

/// Knapp innerhalb und außerhalb der Toleranz, mit einer Streckung schräg zu beiden Achsen.
#[test]
fn oblique_branches_touch_within_the_real_tolerance() {
    let f = frame();
    for along in [f.x, f.z, dir(&f, 0.4, -0.7, 0.6)] {
        for factor in [0.5, 1.5, 0.05] {
            let a = scaled(f.origin, tilted(0.0), 5.0, along, factor);
            let b = scaled(f.origin, tilted(45.0), 3.0, along, factor);
            let n = a.frame().z.cross(b.frame().z).normalize();
            let moved = |by: f64| {
                let mut b = b.clone();
                if let Surface::Cylinder { frame, .. } | Surface::EllipticCylinder { frame, .. } =
                    &mut b
                {
                    frame.origin += n * by;
                }
                b
            };
            let sum = half_width(&a, n) + half_width(&b, n);
            for gap in [-0.8e-6, 0.0, 0.8e-6] {
                let r = both(&a, &moved(sum + gap));
                assert!(matches!(r, SurfaceIntersection::Touch), "{gap}: {r:?}");
            }
            let r = both(&a, &moved(sum + 1.2e-6));
            assert!(matches!(r, SurfaceIntersection::None), "{r:?}");
            let b = moved(sum - 1e-3);
            for (a, b) in [(&a, &b), (&b, &a)] {
                let cs = curves(intersect_surfaces(a, b, &TOL));
                assert_exact(&cs);
                assert_on(&cs, [a, b]);
            }
            // Gleich breit bis auf die Toleranz: zwei Ellipsen oder zwei dicht getrennte Äste.
            for real in [0.8e-6, 1.2e-6, -0.8e-6, -1.2e-6] {
                let equal = scaled(f.origin, tilted(45.0), 5.0, along, factor);
                let radius = 5.0 * (1.0 + real / half_width(&equal, n));
                let b = scaled(f.origin, tilted(45.0), radius, along, factor);
                for (a, b) in [(&a, &b), (&b, &a)] {
                    let (pa, pb) = (rims(a, -14.0, 14.0), rims(b, -14.0, 14.0));
                    let cs = curves(intersect_bounded(a, &pa, b, &pb, &TOL));
                    assert_exact_and_complete(&cs, a, b);
                }
            }
        }
    }
}

/// Bei Eindringtiefen um 1e-4 und darunter kann der Schnitt abgelehnt werden; ob, darf nicht davon
/// abhängen, welcher Körper zuerst genannt ist.
#[test]
fn shallow_branches_do_not_depend_on_the_order() {
    let f = frame();
    for along in [f.x, f.z, dir(&f, 0.4, -0.7, 0.6)] {
        for factor in [0.5, 1.5, 0.05] {
            for angle in [45.0, 80.0] {
                let a = scaled(f.origin, tilted(0.0), 5.0, along, factor);
                let b = scaled(f.origin, tilted(angle), 3.0, along, factor);
                let n = a.frame().z.cross(b.frame().z).normalize();
                let sum = half_width(&a, n) + half_width(&b, n);
                for depth in [1e-3, 1e-4, 5e-5, 2e-5, 1e-5, 5e-6, 2e-6] {
                    let mut b = b.clone();
                    if let Surface::Cylinder { frame, .. }
                    | Surface::EllipticCylinder { frame, .. } = &mut b
                    {
                        frame.origin += n * (sum - depth);
                    }
                    let one = format!("{:?}", intersect_surfaces(&a, &b, &TOL));
                    let other = format!("{:?}", intersect_surfaces(&b, &a, &TOL));
                    assert!(
                        one == other,
                        "{along} {factor} {angle} {depth}\n{one}\n{other}"
                    );
                }
            }
        }
    }
}

/// Rohr schräg in einen Kegel, entlang der Kegelachse oder quer dazu gestreckt.
#[test]
fn a_scaled_cone_with_a_branch_is_exact_in_both_orders() {
    let f = frame();
    let turned = Frame {
        origin: f.origin,
        x: f.y,
        y: -f.x,
        z: f.z,
    };
    for k in [0.5, 1.5, 0.05] {
        let elliptic = |frame: Frame, by: f64, ratio: f64| Surface::EllipticCone {
            frame,
            radius: 6.0 * by,
            slope: -0.5 * by,
            ratio,
        };
        let lengthwise = Surface::Cone {
            frame: f,
            radius: 6.0,
            slope: -0.5 / k,
        };
        let (over_x, over_y) = if k < 1.0 {
            (elliptic(turned, 1.0, k), elliptic(f, 1.0, k))
        } else {
            (elliptic(f, k, 1.0 / k), elliptic(turned, k, 1.0 / k))
        };
        for (c, along, height) in [(lengthwise, f.z, k), (over_x, f.x, 1.0), (over_y, f.y, 1.0)] {
            for degrees in [45.0, 80.0] {
                let b = scaled(f.point(0.0, 0.2, 1.0), tilted(degrees), 1.5, along, k);
                for (first, second) in [(&c, &b), (&b, &c)] {
                    let cs = curves(intersect_surfaces(first, second, &TOL));
                    assert_eq!(cs.len(), 2, "{k} {degrees} {along:?}");
                    assert_exact(&cs);
                    assert_on(&cs, [&c, &b]);
                    assert_complete(&cs, &c, (-14.0 * height, 11.9 * height), &b);
                }
            }
        }
    }
}

/// Fast parallele Achsen und zu starke Verzerrung: Der exakte Weg gibt die Lage ab, eine Lücke
/// erkennt er auch dann, solange das gemeinsame Lot feststeht.
#[test]
fn badly_conditioned_cylinder_pairs_are_left_to_the_general_way() {
    let f = frame();
    let a = cylinder(5.0, 3.0);
    let b = round(f.origin, dir(&f, 1e-7, 0.0, 1.0), 4.0);
    assert!(matches!(both(&a, &b), SurfaceIntersection::Unsupported));
    let flat = cylinder(5.0, 5e-6);
    let at = |x: f64| round(f.point(x, 0.0, 0.0), f.y, 1.0);
    assert!(matches!(
        both(&flat, &at(1.0)),
        SurfaceIntersection::Unsupported
    ));
    assert!(matches!(both(&flat, &at(6.1)), SurfaceIntersection::None));
}

#[test]
fn other_pairs_go_through_nurbs() {
    let f = frame();
    let s = cone(6.0, -0.5, 0.6);
    let pts = rims(&s, -10.0, 11.0);
    // Querbohrungen: durch die Naht (u = 0), etwa entlang der kleinen Achse, schräg daneben. Eine
    // Streckung entlang der Kegelachsen macht keine davon rund.
    for (o, axis, r) in [
        (f.origin, dir(&f, 1.0, 0.2, 0.1), 1.5),
        (f.origin, dir(&f, 0.2, 1.0, 0.1), 2.0),
        (f.point(0.4, 0.3, 1.0), dir(&f, 1.0, 1.0, 0.3), 1.0),
    ] {
        let b = round(o, axis, r);
        // Ohne Begrenzung wie bei runden Zylindern kein Ergebnis.
        assert!(
            matches!(both(&s, &b), SurfaceIntersection::Unsupported),
            "{b:?}"
        );
        let hole = rims(&b, -9.0, 9.0);
        for r in [
            intersect_bounded(&s, &pts, &b, &hole, &TOL),
            intersect_bounded(&b, &hole, &s, &pts, &TOL),
        ] {
            let cs = curves(r);
            assert_eq!(cs.len(), 2, "{cs:?}");
            assert!(cs.iter().all(is_closed));
            assert_on(&cs, [&s, &b]);
            assert_complete(&cs, &s, (-10.0, 11.0), &b);
        }
    }
}

/// Gegen eine Freiformfläche begrenzt diese selbst den Schnitt.
#[test]
fn a_freeform_partner_needs_no_rims() {
    let f = frame();
    let b = round(f.origin, f.x, 1.5);
    let n = bounded_nurbs(&b, &rims(&b, -9.0, 9.0)).unwrap();
    for s in [cylinder(5.0, 3.0), cone(6.0, -0.5, 0.6)] {
        let cs = curves(both(&s, &n));
        assert_eq!(cs.len(), 2);
        assert_on(&cs, [&s, &b]);
        assert_complete(&cs, &b, (-8.5, 8.5), &s);
    }
    // Der Bereich der Freiformfläche liegt ganz hinter der Spitze.
    let far = round(f.point(0.0, 0.0, 20.0), f.x, 1.5);
    let n = bounded_nurbs(&far, &rims(&far, -9.0, 9.0)).unwrap();
    assert!(matches!(
        both(&cone(6.0, -0.5, 0.6), &n),
        SurfaceIntersection::None
    ));
}

/// Fläche mit den Höhen ihrer beiden Ränder.
type Band = (Surface, (f64, f64));

/// Paare ohne gemeinsame Streckung, quer durcheinander.
fn general_pairs() -> Vec<[Band; 2]> {
    let f = frame();
    let across = Frame::from_origin_normal(f.point(0.3, 0.2, 0.0), dir(&f, 1.0, 0.2, 0.1));
    vec![
        // Elliptischer Zylinder quer durch einen elliptischen Kegel.
        [
            (cone(6.0, -0.5, 0.6), (-4.0, 8.0)),
            (
                Surface::EllipticCylinder {
                    frame: across,
                    major: 2.0,
                    minor: 1.0,
                },
                (-9.0, 9.0),
            ),
        ],
        // Gleiche Achse, anderes Verhältnis: vier Mantellinien.
        [
            (cylinder(5.0, 2.0), (-4.0, 4.0)),
            (
                Surface::Cylinder {
                    frame: f,
                    radius: 3.0,
                },
                (-4.0, 4.0),
            ),
        ],
        // Runder Kegel um die Achse des elliptischen Zylinders.
        [
            (cylinder(5.0, 4.0), (-10.0, 10.0)),
            (
                Surface::Cone {
                    frame: f,
                    radius: 4.5,
                    slope: 0.3,
                },
                (-9.0, 9.0),
            ),
        ],
        // Elliptischer Kegel, quer gebohrt.
        [
            (cone(6.0, -0.5, 0.6), (-4.0, 8.0)),
            (
                Surface::Cylinder {
                    frame: across,
                    radius: 1.2,
                },
                (-12.0, 12.0),
            ),
        ],
    ]
}

#[test]
fn general_pairs_are_complete() {
    for [(a, va), (b, vb)] in general_pairs() {
        // Kein exakter Weg.
        assert!(matches!(both(&a, &b), SurfaceIntersection::Unsupported));
        let (pa, pb) = (rims(&a, va.0, va.1), rims(&b, vb.0, vb.1));
        let cs = curves(intersect_bounded(&a, &pa, &b, &pb, &TOL));
        assert_on(&cs, [&a, &b]);
        // Innerhalb beider Ränder fehlt nichts.
        assert_complete(&cs, &a, va, &b);
        assert_complete(&cs, &b, vb, &a);
        let (in_a, in_b) = (between(&a, va), between(&b, vb));
        assert_joined(&cs, |p| in_a(p) && in_b(p));
    }
}

#[test]
fn sphere_and_torus_meet_an_elliptic_cylinder() {
    let f = frame();
    let s = cylinder(5.0, 3.0);
    let pts = rims(&s, -10.0, 10.0);
    let sphere = Surface::Sphere {
        frame: Frame {
            origin: f.point(4.0, 1.0, 0.0),
            ..f
        },
        radius: 2.0,
    };
    let torus = Surface::Torus {
        frame: f,
        major: 5.0,
        minor: 1.0,
    };
    for o in [sphere, torus] {
        let cs = curves(intersect_bounded(&s, &pts, &o, &[], &TOL));
        assert_on(&cs, [&s, &o]);
        assert_complete(&cs, &s, (-10.0, 10.0), &o);
        assert_joined(&cs, |_| true);
    }
}

/// Schnitt durch die Kegelspitze, Schnitt mit Berührung: vollständig. Liegt die Spitze auf dem Mantel
/// des Zylinders, geht das nur auf dem exakten Weg; der angenäherte lehnt ab.
#[test]
fn singular_positions_are_complete_or_refused() {
    let f = frame();
    let c = cone(6.0, -0.5, 0.6);
    let pts = rims(&c, -2.0, 12.0);
    let apex = f.point(0.0, 0.0, 12.0);
    let solved = [
        // Die Spitze liegt im Zylinder.
        round(apex, f.x, 1.0),
        round(apex, dir(&f, 1.0, 0.3, 0.1), 1.0),
        // Sie liegt auf seinem Mantel, und eine Streckung macht beide rund.
        round(apex + f.y, f.x, 1.0),
        // Schneidet und berührt zugleich am Scheitel der kleinen bzw. großen Halbachse.
        round(f.point(0.0, 4.6, 0.0), f.z, 1.0),
        round(f.point(7.0, 0.0, 0.0), f.y, 1.0),
    ];
    for b in &solved {
        let cs = curves(intersect_bounded(&c, &pts, b, &rims(b, -9.0, 9.0), &TOL));
        assert_on(&cs, [&c, b]);
        assert_complete(&cs, &c, (-2.0, 12.0 - 1e-9), b);
        assert_joined(&cs, between(&c, (-2.0, 12.0)));
    }
    let axis = dir(&f, 1.0, 0.3, 0.1);
    let b = round(apex + axis.cross(f.z).normalize(), axis, 1.0);
    let r = intersect_bounded(&c, &pts, &b, &rims(&b, -9.0, 9.0), &TOL);
    assert!(
        matches!(&r, SurfaceIntersection::UnsupportedBecause(m) if !m.is_empty()),
        "{r:?}"
    );
}

/// Zylinder längs einer Mantellinie, die er von außen berührt: Berührung oder benannte Ablehnung.
#[test]
fn a_touching_cylinder_gives_no_curves() {
    for s in [cylinder(5.0, 3.0), cone(6.0, -0.5, 0.6)] {
        for u in [0.0, 0.7, FRAC_PI_2] {
            let p = s.point(u, 3.0);
            let along = s.point(u, 4.0) - p;
            let b = round(p + s.normal(u, 3.0), along, 1.0);
            let r = intersect_bounded(&s, &rims(&s, -2.0, 9.0), &b, &rims(&b, -4.0, 4.0), &TOL);
            assert!(
                matches!(
                    r,
                    SurfaceIntersection::Touch | SurfaceIntersection::UnsupportedBecause(_)
                ),
                "{u}: {r:?}"
            );
        }
    }
}

/// Sehr flache Ellipsen (Krümmungsradius am Scheitel weit unter einem Hundertstel). Abgelehnt ist
/// nur der äußerste Kegel mit einer Bohrung flach entlang der großen Halbachse; Zylinder haben immer
/// eine gemeinsame Streckung.
#[test]
fn extreme_ratios_are_complete_or_refused() {
    let f = frame();
    for k in [0.1, 0.03, 0.01, 1e-3] {
        for s in [cylinder(5.0, 5.0 * k), cone(6.0, -0.5, k)] {
            let lengthwise = dir(&f, 1.0, 0.1, 0.2);
            for axis in [f.x, f.y, dir(&f, 1.0, 1.0, 0.2), lengthwise] {
                let b = round(f.point(0.1, 0.0, 1.0), axis, 1.0);
                let r = intersect_bounded(&s, &rims(&s, -3.0, 8.0), &b, &rims(&b, -9.0, 9.0), &TOL);
                if k == 1e-3 && axis == lengthwise && matches!(s, Surface::EllipticCone { .. }) {
                    assert!(
                        matches!(&r, SurfaceIntersection::UnsupportedBecause(m) if !m.is_empty()),
                        "{r:?}"
                    );
                    continue;
                }
                let cs = curves(r);
                assert_on(&cs, [&s, &b]);
                assert_complete(&cs, &s, (-3.0, 8.0), &b);
                assert_joined(&cs, between(&s, (-3.0, 8.0)));
            }
        }
    }
}

#[test]
fn every_curve_lies_on_both_surfaces() {
    let f = frame();
    for k in [0.9, 0.5, 0.2] {
        let surfaces = [cylinder(5.0, 5.0 * k), cone(6.0, -0.5, k)];
        for s in &surfaces {
            let pts = rims(s, 0.0, 10.0);
            for i in 0..10 {
                let a = 0.3 + 0.61 * i as f64;
                let axis = dir(&f, a.cos(), a.sin(), 0.35 * (2.0 * a).sin());
                let through = f.point(0.2 * a.sin(), 0.2 * k, 4.0);
                let others = [
                    plane(through, axis),
                    plane(through, dir(&f, 0.3 * a.cos(), 0.3 * a.sin(), 1.0)),
                    round(through, axis, 0.8 * k),
                ];
                for o in &others {
                    let rim = rims(&Surface::Plane { frame: *o.frame() }, 0.0, 1.0);
                    let rim = match o {
                        Surface::Cylinder { .. } => rims(o, -8.0, 8.0),
                        _ => rim,
                    };
                    let cs = curves(intersect_bounded(s, &pts, o, &rim, &TOL));
                    if !matches!(&cs[..], [Curve::Line { .. }, ..]) {
                        assert_on(&cs, [s, o]);
                    }
                    assert_complete(&cs, s, (0.0, 10.0), o);
                    if matches!(o, Surface::Cylinder { .. }) {
                        assert_joined(&cs, between(s, (0.0, 10.0)));
                    }
                }
            }
        }
    }
}

// ---- Körper ----

/// Kegelstumpf um z: Radius 6 unten, 2 oben, Höhe 12.
fn frustum() -> Solid {
    let p = Profile {
        outer: ProfileLoop::circle(DVec2::ZERO, 6.0),
        holes: vec![],
    };
    let angle = -(4.0_f64 / 12.0).atan().to_degrees();
    AnalyticKernel::default()
        .extrude_tapered(&p, &Frame::WORLD, 12.0, angle)
        .unwrap()
}

/// Runder Körper entlang y gestaucht; Naht und Ecken liegen bei y = 0 und bleiben.
fn squashed(solid: &Solid, k: f64) -> Solid {
    let mut out = solid.clone();
    for (id, e) in solid.edges.iter() {
        if let Curve::Circle { frame, radius } = &e.curve {
            out.edges[id].curve = Curve::Ellipse {
                frame: *frame,
                major: *radius,
                minor: k * radius,
            };
        }
    }
    for (id, f) in solid.faces.iter() {
        out.faces[id].surface = match &f.surface {
            Surface::Cylinder { frame, radius } => Surface::EllipticCylinder {
                frame: *frame,
                major: *radius,
                minor: k * radius,
            },
            Surface::Cone {
                frame,
                radius,
                slope,
            } => Surface::EllipticCone {
                frame: *frame,
                radius: *radius,
                slope: *slope,
                ratio: k,
            },
            s => s.clone(),
        };
    }
    out
}

/// Die Schnittstücke des gestauchten Körpers sind die gestauchten Stücke des runden: gleiche
/// Zahl, und jeder Punkt liegt auf Ebene und Fläche.
#[test]
fn a_plane_cuts_a_body_with_elliptic_faces() {
    let k = 0.4;
    let squeeze = DMat4::from_scale(DVec3::new(1.0, k, 1.0));
    let bodies = [
        make_cylinder(5.0, 12.0, &TOL).unwrap(),
        frustum(),
        make_cone(6.0, 12.0, &TOL).unwrap(),
    ];
    let cuts = [
        (DVec3::new(0.0, 0.0, 5.0), DVec3::Z),
        (DVec3::new(0.0, 0.0, 5.0), DVec3::new(0.2, 0.3, 1.0)),
        (DVec3::new(0.5, 0.0, 5.0), DVec3::new(1.0, 0.3, 0.6)),
        (DVec3::new(0.5, 0.3, 5.0), DVec3::new(1.0, 0.7, 0.0)),
        (DVec3::new(0.0, 0.0, 5.0), DVec3::Y),
    ];
    for body in &bodies {
        let flat = squashed(body, k);
        for (p, n) in cuts {
            let n = n.normalize();
            let before = section_by_plane(body, &Frame::from_origin_normal(p, n), None, &TOL)
                .expect("runder Schnitt");
            // Dieselbe Ebene, mit gestaucht (Normale mit der inversen Transponierten).
            let q = squeeze.transform_point3(p);
            let m = DVec3::new(n.x, n.y / k, n.z).normalize();
            let cut = Frame::from_origin_normal(q, m);
            let after = section_by_plane(&flat, &cut, None, &TOL).expect("elliptischer Schnitt");
            assert_eq!(after.len(), before.len(), "{p:?} {n:?}");
            for piece in &after {
                let s = &flat.faces[piece.face].surface;
                for i in 0..=20 {
                    let t = piece.t0 + (piece.t1 - piece.t0) * i as f64 / 20.0;
                    let x = piece.curve.point(t);
                    assert!((x - q).dot(m).abs() < 1e-6 && s.implicit(x).abs() < 1e-6);
                    assert!(x.z > -1e-6 && x.z < 12.0 + 1e-6);
                }
            }
            // Gleiche Länge, wenn man die runden Stücke staucht.
            let length = |pt: &dyn Fn(f64) -> DVec3, t0: f64, t1: f64| -> f64 {
                (0..2000)
                    .map(|i| {
                        let t = |i: usize| t0 + (t1 - t0) * i as f64 / 2000.0;
                        pt(t(i)).distance(pt(t(i + 1)))
                    })
                    .sum()
            };
            let want: f64 = before
                .iter()
                .map(|b| length(&|t| squeeze.transform_point3(b.curve.point(t)), b.t0, b.t1))
                .sum();
            let got: f64 = after
                .iter()
                .map(|b| length(&|t| b.curve.point(t), b.t0, b.t1))
                .sum();
            assert!((want - got).abs() < 1e-3, "{p:?} {n:?}: {got} statt {want}");
        }
    }
}

/// Die Schnittstücke auf dem elliptischen Mantel schließen sich, wenn ein Körper ihn durchdringt
/// (Weg der Booleschen Operationen bis vor das Teilen der Flächen).
#[test]
fn bodies_leave_closed_outlines_on_an_elliptic_face() {
    let k = AnalyticKernel::default();
    let pin = make_cylinder(1.0, 30.0, &TOL).unwrap();
    let bar = k.make_box(DVec3::new(2.0, 1.5, 30.0)).unwrap();
    let across = DMat4::from_rotation_z(0.2)
        * DMat4::from_translation(DVec3::new(-15.0, 0.1, 5.0))
        * DMat4::from_rotation_y(FRAC_PI_2);
    for body in [
        make_cylinder(5.0, 12.0, &TOL).unwrap(),
        frustum(),
        make_cone(6.0, 12.0, &TOL).unwrap(),
    ] {
        let body = squashed(&body, 0.6);
        for tool in [&pin, &bar] {
            let tool = k.transform(tool, &across).unwrap();
            let (work, _) = imprint(&body, &tool, &TOL).unwrap();
            let side = work.iter().find(|w| w.geom.surface.is_elliptic()).unwrap();
            assert!(side.sections.len() >= 2);
            let ends: Vec<DVec3> = side
                .sections
                .iter()
                .flat_map(|s| [s.start(), s.end()])
                .collect();
            for (i, p) in ends.iter().enumerate() {
                assert!(side.geom.surface.implicit(*p).abs() < 1e-6);
                let next = ends
                    .iter()
                    .enumerate()
                    .any(|(j, q)| j != i && p.distance(*q) < 2e-5);
                assert!(next, "loses Ende bei {p:?}");
            }
        }
    }
}

/// Zwei gleich große, gleich gestauchte Zylinder über Kreuz: Die Schnittstücke enden an den beiden
/// Kreuzungen der Ellipsen.
#[test]
fn crossing_outlines_stop_at_the_crossings() {
    let k = AnalyticKernel::default();
    let bar = squashed(&make_cylinder(5.0, 30.0, &TOL).unwrap(), 0.4);
    let place = |m: DMat4| {
        k.transform(
            &bar,
            &(m * DMat4::from_translation(DVec3::new(0.0, 0.0, -15.0))),
        )
        .unwrap()
    };
    let (a, b) = (
        place(DMat4::IDENTITY),
        place(DMat4::from_rotation_y(FRAC_PI_2)),
    );
    let (wa, wb) = imprint(&a, &b, &TOL).unwrap();
    for work in [wa, wb] {
        let side = work.iter().find(|w| w.geom.surface.is_elliptic()).unwrap();
        for cross in [DVec3::Y * 2.0, DVec3::Y * -2.0] {
            let ends = side
                .sections
                .iter()
                .flat_map(|s| [s.start(), s.end()])
                .filter(|p| p.distance(cross) < 1e-6)
                .count();
            assert_eq!(ends, 4, "{cross:?}");
        }
    }
}

/// Ein Abbruch während der Rechnung einer elliptischen Fläche liefert keinen Teilschnitt.
#[test]
fn a_cancelled_section_of_an_elliptic_face_is_none() {
    let body = squashed(&frustum(), 0.4);
    let side = body
        .faces
        .iter()
        .find(|(_, f)| f.surface.is_elliptic())
        .map(|(id, _)| id)
        .unwrap();
    let plane = Frame::from_origin_normal(DVec3::new(0.0, 0.0, 5.0), DVec3::new(0.2, 0.3, 1.0));
    let cancel = AtomicBool::new(false);
    // Erste Prüfstelle: vor der Fläche. Zweite: nach ihrem Schnitt.
    let _guard = cancel_at_check_for_tests(checks_for_tests() + 2);
    let cut = section_by_plane_partial(&body, &plane, Some(&[side]), &TOL, Some(&cancel));
    assert!(cut.is_none(), "{cut:?}");
}

/// Eine sehr schlanke Ellipse kommt am elliptischen Kegel wie am runden als Bézier-Stück am nahen
/// Scheitel, nicht als ganze Ellipse.
#[test]
fn a_slender_section_of_an_elliptic_cone_is_an_arc() {
    let body = make_cone(6.0, 12.0, &TOL).unwrap();
    // Fast parallel zur Mantellinie bei u = 0 (Steigung −1/2).
    let tilt = 0.5 + 1e-8;
    let plane = Frame::from_origin_normal(DVec3::new(2.0, 0.0, 0.0), DVec3::new(1.0, 0.0, tilt));
    for solid in [&body, &squashed(&body, 0.5)] {
        let pieces = section_by_plane(solid, &plane, None, &TOL).unwrap();
        assert!(
            pieces.iter().any(|p| matches!(p.curve, Curve::Nurbs(_))),
            "{pieces:?}"
        );
        assert!(
            pieces
                .iter()
                .all(|p| !matches!(p.curve, Curve::Ellipse { .. }))
        );
    }
}

/// Ein elliptischer Bolzen in seinem Loch berührt dessen Wand flächig, genau wie der runde.
#[test]
fn coincident_elliptic_faces_are_a_contact() {
    let k = AnalyticKernel::default();
    let pin = make_cylinder(5.0, 12.0, &TOL).unwrap();
    let block = k.make_box(DVec3::new(20.0, 20.0, 12.0)).unwrap();
    let block = k
        .transform(
            &block,
            &DMat4::from_translation(DVec3::new(-10.0, -10.0, 0.0)),
        )
        .unwrap();
    let hole = k.boolean(&block, &pin, BoolOp::Difference).unwrap();
    let round = coincident_contacts(&pin, &hole, &TOL, 0.01).unwrap();
    assert!(!round.outlines.is_empty());
    let (pin, hole) = (squashed(&pin, 0.4), squashed(&hole, 0.4));
    let report = coincident_contacts(&pin, &hole, &TOL, 0.01).unwrap();
    assert!(!report.unsupported_surfaces);
    assert_eq!(report.outlines.len(), round.outlines.len());
    // Ein Körper anderer Form ist keine unentschiedene Fläche.
    let other = squashed(&frustum(), 0.7);
    let report = coincident_contacts(&pin, &other, &TOL, 0.01).unwrap();
    assert!(!report.unsupported_surfaces);
}

#[test]
fn a_tilted_round_cylinder_is_not_taken_for_round() {
    // Achse in der (y, z)-Ebene: In der Streckung des elliptischen Zylinders ist er nicht rund.
    let f = frame();
    let s = cylinder(5.0, 2.0);
    let b = round(
        f.origin,
        dir(&f, 0.0, FRAC_PI_3.sin(), FRAC_PI_3.cos()),
        1.0,
    );
    let cs = curves(intersect_bounded(
        &s,
        &rims(&s, -10.0, 10.0),
        &b,
        &rims(&b, -9.0, 9.0),
        &TOL,
    ));
    assert_eq!(cs.len(), 2);
    assert_on(&cs, [&s, &b]);
}
