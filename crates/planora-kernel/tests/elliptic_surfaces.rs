//! Elliptische Zylinder und Kegel (TP 9 E3): Geometrie der beiden Flächen im Kern.

use planora_kernel::boolean::{
    Containment, FaceGeom, Seg, bounded_nurbs, face_geom, point_in_face,
};
use planora_kernel::bounds::exact_bounds;
use planora_kernel::curvature::{MinRadiusHit, from_derivatives, limit_normal, min_radius};
use planora_kernel::primitives::{make_cone, make_cylinder};
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendError, BlendKind, BlendRequest, Curve, Face, Kernel,
    KernelError, Loop, ProfileLoop, Segment, Solid, Surface, SurfaceKind, UvRect, revolve,
    silhouette, validate,
};
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use std::f64::consts::FRAC_PI_2;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};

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

/// Flächen aller Größenordnungen, auch mit äußerstem Achsverhältnis.
fn surfaces() -> Vec<Surface> {
    vec![
        cylinder(5.0, 3.0),
        cylinder(5.0, 4.999),
        cylinder(5.0, 0.005),
        cone(6.0, 0.4, 0.5),
        cone(6.0, -0.5, 0.8),
        cone(6.0, -3.0, 0.001),
        cone(0.0, 1.5, 0.3),
        cone(6.0, 1e-9, 0.6),
        cone(6.0, 0.0, 0.6),
    ]
}

/// Höchster und tiefster Wert von `v`, bei dem der Radius ≥ 0 ist (in ±40).
fn v_range(s: &Surface) -> (f64, f64) {
    match *s {
        Surface::EllipticCone { radius, slope, .. } if slope > 0.0 => {
            ((-radius / slope).max(-40.0), 40.0)
        }
        Surface::EllipticCone { radius, slope, .. } if slope < 0.0 => {
            (-40.0, (-radius / slope).min(40.0))
        }
        _ => (-40.0, 40.0),
    }
}

fn numeric_normal(s: &Surface, u: f64, v: f64) -> DVec3 {
    let h = 1e-6;
    let du = (s.point(u + h, v) - s.point(u - h, v)) / (2.0 * h);
    let dv = (s.point(u, v + h) - s.point(u, v - h)) / (2.0 * h);
    du.cross(dv).normalize()
}

#[test]
fn points_normals_and_implicit_agree() {
    for s in surfaces() {
        for u in [0.0, 0.3, FRAC_PI_2, 1.9, PI, 4.4, 6.0] {
            for v in [-1.2, 0.5, 1.7] {
                let (v0, v1) = v_range(&s);
                if v <= v0 || v >= v1 {
                    continue;
                }
                let (p, n) = (s.point(u, v), s.normal(u, v));
                assert!((n.length() - 1.0).abs() < 1e-12, "{s:?} {u} {v}");
                assert!(n.distance(numeric_normal(&s, u, v)) < 1e-5, "{s:?} {u} {v}");
                assert!(s.implicit(p).abs() < 1e-12, "{s:?} {u} {v}");
                // Außen (Seite der Normale) positiv, innen negativ, und zwar als echter Abstand.
                // Der Schritt bleibt unter dem kleinsten Krümmungsradius (b²/a).
                let d = 1e-7;
                assert!((s.implicit(p + n * d) - d).abs() < 1e-12, "{s:?} {u} {v}");
                assert!((s.implicit(p - n * d) + d).abs() < 1e-12, "{s:?} {u} {v}");
                let (pu, pv) = s.project(p);
                assert!(s.point(pu, pv).distance(p) < 1e-12, "{s:?} {u} {v}");
                assert!(pu > -PI && pu <= PI);
            }
        }
    }
}

#[test]
fn points_follow_the_formula() {
    let f = frame();
    let (u, v) = (0.7_f64, 1.3);
    let p = f.point(5.0 * u.cos(), 3.0 * u.sin(), v);
    assert!(cylinder(5.0, 3.0).point(u, v).distance(p) < 1e-14);
    let r = 6.0 - 0.5 * v;
    let p = f.point(r * u.cos(), 0.8 * r * u.sin(), v);
    assert!(cone(6.0, -0.5, 0.8).point(u, v).distance(p) < 1e-14);
}

/// Kleinster Abstand auf der Mantellinie `u` (konvex in `v`): Goldener Schnitt.
fn line_distance(s: &Surface, u: f64, p: DVec3, (mut a, mut b): (f64, f64)) -> f64 {
    let g = 0.618_033_988_749_894_9;
    let at = |v: f64| s.point(u, v).distance(p);
    for _ in 0..55 {
        let (c, d) = (b - g * (b - a), a + g * (b - a));
        if at(c) < at(d) {
            b = d;
        } else {
            a = c;
        }
    }
    at(0.5 * (a + b))
}

/// Kleinster Abstand über 10 000 Mantellinien, um die beste herum verfeinert.
fn sampled_distance(s: &Surface, p: DVec3) -> f64 {
    const N: usize = 10_000;
    let vs = v_range(s);
    let step = TAU / N as f64;
    let (i, coarse) = (0..N)
        .map(|i| (i, line_distance(s, i as f64 * step, p, vs)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    let u = i as f64 * step;
    let (mut a, mut b) = (u - step, u + step);
    let g = 0.618_033_988_749_894_9;
    for _ in 0..40 {
        let (c, d) = (b - g * (b - a), a + g * (b - a));
        if line_distance(s, c, p, vs) < line_distance(s, d, p, vs) {
            b = d;
        } else {
            a = c;
        }
    }
    coarse.min(line_distance(s, 0.5 * (a + b), p, vs))
}

#[test]
fn project_finds_the_nearest_point() {
    let f = frame();
    // Außen, innen, nahe der Achse, auf der Nebenachse, hinter der Kegelspitze.
    let points = [
        f.point(7.0, 4.0, 1.0),
        f.point(-1.0, 0.8, -2.0),
        f.point(0.01, -0.02, 0.5),
        f.point(0.0, 9.0, 3.0),
        f.point(3.0, -2.0, 14.0),
    ];
    for s in surfaces() {
        for p in points {
            let (u, v) = s.project(p);
            let d = s.point(u, v).distance(p);
            let best = sampled_distance(&s, p);
            assert!((d - best).abs() < 1e-7, "{s:?} {p:?}: {d} statt {best}");
            assert!((s.implicit(p).abs() - d).abs() < 1e-9, "{s:?} {p:?}");
        }
    }
}

/// Jedes örtliche Minimum des Abstands über den Umlauf steht in der Liste der stationären Punkte.
#[test]
fn stationary_points_contain_every_local_minimum() {
    const N: usize = 1440;
    let f = frame();
    let points = [
        f.point(7.0, 4.0, 1.0),
        f.point(-1.0, 0.8, -2.0),
        f.point(0.3, -0.2, 0.5),
        f.point(0.0, 9.0, 3.0),
        f.point(0.0, 0.5, 3.0),
        f.point(-0.5, 0.0, 3.0),
        f.point(8.0, 0.0, -1.0),
        f.point(0.0, 0.0, 2.0),
    ];
    let mut several = 0;
    for s in surfaces() {
        for p in points {
            let list: Vec<f64> = s
                .elliptic_stationary_points(p)
                .into_iter()
                .map(|(u, v)| s.point(u, v).distance(p))
                .collect();
            let d: Vec<f64> = (0..N)
                .map(|i| line_distance(&s, i as f64 * TAU / N as f64, p, v_range(&s)))
                .collect();
            let mut minima = 0;
            for i in 0..N {
                let (before, after) = (d[(i + N - 1) % N], d[(i + 1) % N]);
                if d[i] < before - 1e-7 && d[i] < after - 1e-7 {
                    minima += 1;
                    // Zwischen zwei Abtastwinkeln liegt das Minimum höchstens so viel tiefer.
                    let slack = 2.0 * (before - d[i]).max(after - d[i]) + 1e-7;
                    assert!(
                        list.iter().any(|x| *x <= d[i] + 1e-7 && *x >= d[i] - slack),
                        "{s:?} {p:?}: {} fehlt in {list:?}",
                        d[i]
                    );
                }
            }
            several += usize::from(minima > 1);
        }
    }
    assert!(several > 10, "{several}");
}

/// Dicht neben einer Symmetrieebene bleiben alle Fußpunkte erhalten, die es auf ihr gibt.
#[test]
fn stationary_points_survive_next_to_a_symmetry_plane() {
    let f = frame();
    for ratio in [0.1, 0.4, 0.9] {
        let mut shapes = Vec::new();
        shapes.push(Surface::EllipticCylinder {
            frame: f,
            major: 5.0,
            minor: 5.0 * ratio,
        });
        shapes.push(Surface::EllipticCone {
            frame: f,
            radius: 5.0,
            slope: -0.3,
            ratio,
        });
        for s in &shapes {
            let distances = |p: DVec3| -> Vec<f64> {
                s.elliptic_stationary_points(p)
                    .into_iter()
                    .map(|(u, v)| s.point(u, v).distance(p))
                    .collect()
            };
            for far in [0.7, 1.0, 3.0, 8.0, -1.0, -8.0] {
                for along_x in [false, true] {
                    let at = |off: f64| {
                        if along_x {
                            f.point(far, off, 1.0)
                        } else {
                            f.point(off, far, 1.0)
                        }
                    };
                    let on = distances(at(0.0));
                    for power in 0..=24 {
                        let off = 10f64.powf(-13.0 + 0.25 * f64::from(power));
                        for off in [off, -off] {
                            let near = distances(at(off));
                            for d in &on {
                                assert!(
                                    near.iter().any(|n| (n - d).abs() < 1e-5),
                                    "{s:?} {far} {off:e}: {d} fehlt in {near:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Punkte hinter und neben der Kegelspitze: Liegt der Fußpunkt auf der nächsten Mantellinie hinter
/// der Spitze, ist dann wirklich die Spitze der nächste Punkt, oder läge auf einer anderen
/// Mantellinie einer davor? Zufällige Lagen (fester Startwert) über Verhältnisse und Steigungen.
#[test]
fn project_near_the_apex_finds_the_nearest_point() {
    let f = frame();
    let mut state = 0x5851_f42d_4c95_7f2d_u64;
    let mut random = move |lo: f64, hi: f64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        lo + (hi - lo) * (state >> 11) as f64 / (1_u64 << 53) as f64
    };
    let (mut at_apex, mut on_mantle) = (0, 0);
    for _ in 0..400 {
        let ratio = 10.0_f64.powf(random(-3.0, -0.001));
        let slope = 10.0_f64.powf(random(-1.5, 1.5)) * random(-1.0, 1.0).signum();
        let s = cone(random(0.0, 5.0), slope, ratio);
        let Surface::EllipticCone { radius, .. } = s else {
            unreachable!()
        };
        let apex_v = -radius / slope;
        // `back` > 0: hinter der Spitze.
        let back = random(-1.0, 3.0) * 10.0_f64.powf(random(-2.0, 0.5));
        let side = 10.0_f64.powf(random(-2.0, 1.0));
        let turn = random(0.0, TAU);
        let p = f.point(
            side * turn.cos(),
            side * turn.sin(),
            apex_v - back * slope.signum(),
        );
        let (u, v) = s.project(p);
        let d = s.point(u, v).distance(p);
        // Weit genug entlang des Mantels abgetastet (der Fußpunkt liegt höchstens |p| entfernt).
        let reach = 2.0 * (side + back.abs());
        let vs = if slope > 0.0 {
            (apex_v, apex_v + reach)
        } else {
            (apex_v - reach, apex_v)
        };
        let best = (0..2_000)
            .map(|i| line_distance(&s, i as f64 * TAU / 2_000.0, p, vs))
            .fold(f64::INFINITY, f64::min);
        // Nie weiter als die beste Probe, und erreichbar (der Punkt liegt auf der Fläche).
        assert!(d <= best + 1e-9, "{s:?} {p:?}: {d} statt {best}");
        assert!((v - apex_v) * slope.signum() >= -1e-9, "{s:?} {p:?}");
        if (v - apex_v).abs() < 1e-9 {
            at_apex += 1;
        } else {
            on_mantle += 1;
        }
    }
    assert!(at_apex > 50 && on_mantle > 50, "{at_apex} {on_mantle}");
}

/// Achse, Mitte, Symmetrieachsen und der Punkt, an dem auf der Hauptachse der Fußpunkt kippt.
#[test]
fn project_is_safe_on_the_axes_of_symmetry() {
    let f = frame();
    for ratio in [0.999_999, 0.6, 0.1, 1e-3] {
        let (a, b) = (5.0, 5.0 * ratio);
        let s = cylinder(a, b);
        let flip = (a * a - b * b) / a;
        for (x, y, d) in [
            (0.0, 0.0, -b),
            (2.0 * a, 0.0, a),
            (-2.0 * a, 0.0, a),
            (a, 0.0, 0.0),
            (0.0, 2.0 * b, b),
            (0.0, -b, 0.0),
            (flip, 0.0, flip - a),
        ] {
            for z in [0.0, -7.0] {
                let p = f.point(x, y, z);
                let (u, v) = s.project(p);
                assert!((v - z).abs() < 1e-12);
                assert!(
                    (s.point(u, v).distance(p) - d.abs()).abs() < 1e-9,
                    "{ratio} {x} {y}"
                );
                assert!((s.implicit(p) - d).abs() < 1e-9, "{ratio} {x} {y}");
            }
        }
        // Kegel: dieselben Stellen, dazu Spitze (v = 10) und Punkte dahinter; nirgends NaN.
        let c = cone(5.0, -0.5, ratio);
        for z in [0.0, 9.999_999, 10.0, 10.000_001, 40.0] {
            for (x, y) in [
                (0.0, 0.0),
                (a, 0.0),
                (0.0, b),
                (1e-300, 1e-300),
                (flip, 0.0),
            ] {
                let p = f.point(x, y, z);
                let (u, v) = c.project(p);
                assert!(u.is_finite() && v.is_finite(), "{ratio} {x} {y} {z}");
                assert!(v <= 10.0 + 1e-12, "über die Spitze: {v}");
                let d = c.implicit(p);
                assert!((d.abs() - c.point(u, v).distance(p)).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn equal_axes_give_the_round_surface() {
    let f = frame();
    match Surface::elliptic_cylinder(f, 4.0, 4.0, &TOL).unwrap() {
        Surface::Cylinder { frame, radius } => {
            assert_eq!(frame, f);
            assert_eq!(radius, 4.0);
        }
        s => panic!("{s:?}"),
    }
    let kind = |a: f64, b: f64| Surface::elliptic_cylinder(f, a, b, &TOL).unwrap().kind();
    assert_eq!(kind(4.0, 4.0 + 0.9e-6), SurfaceKind::Cylinder);
    assert_eq!(kind(4.0, 4.0 + 1.1e-6), SurfaceKind::EllipticCylinder);

    match Surface::elliptic_cone(f, 4.0, -0.5, 1.0, &TOL).unwrap() {
        Surface::Cone {
            frame,
            radius,
            slope,
        } => {
            assert_eq!(frame, f);
            assert_eq!((radius, slope), (4.0, -0.5));
        }
        s => panic!("{s:?}"),
    }
    let kind = |r: f64, s: f64, k: f64| Surface::elliptic_cone(f, r, s, k, &TOL).unwrap().kind();
    assert_eq!(kind(4.0, 0.5, 1.0 - 1e-10), SurfaceKind::Cone);
    // Radius 0 im Ursprung: Die Halbachsen dort sind gleich, der Kegel ist trotzdem elliptisch.
    assert_eq!(kind(0.0, 0.5, 0.5), SurfaceKind::EllipticCone);
    assert_eq!(kind(4.0, 0.5, 1.0 - 1e-6), SurfaceKind::EllipticCone);
}

#[test]
fn swapped_axes_are_normalised() {
    let f = frame();
    let s = Surface::elliptic_cylinder(f, 3.0, 5.0, &TOL).unwrap();
    let Surface::EllipticCylinder {
        frame,
        major,
        minor,
    } = s
    else {
        panic!("{s:?}")
    };
    assert_eq!((major, minor), (5.0, 3.0));
    assert!(frame.is_orthonormal(1e-12) && frame.x == f.y && frame.z == f.z);
    // Dieselbe Fläche, der Winkel um 90° versetzt.
    for (u, v) in [(0.0_f64, 0.0), (0.9, 2.0), (4.0, -3.0)] {
        let p = f.point(3.0 * u.cos(), 5.0 * u.sin(), v);
        assert!(s.point(u - FRAC_PI_2, v).distance(p) < 1e-12);
    }

    let s = Surface::elliptic_cone(f, 2.0, 0.5, 4.0, &TOL).unwrap();
    let Surface::EllipticCone {
        radius,
        slope,
        ratio,
        ..
    } = s
    else {
        panic!("{s:?}")
    };
    assert_eq!((radius, slope, ratio), (8.0, 2.0, 0.25));
    for (u, v) in [(0.0_f64, 0.0), (0.9, 2.0), (4.0, -3.0)] {
        let r = 2.0 + 0.5 * v;
        let p = f.point(r * u.cos(), 4.0 * r * u.sin(), v);
        assert!(s.point(u - FRAC_PI_2, v).distance(p) < 1e-12);
    }
}

#[test]
fn impossible_axes_are_refused() {
    let f = frame();
    for (a, b) in [
        (0.0, 1.0),
        (2.0, -1.0),
        (f64::NAN, 1.0),
        (1.0, f64::INFINITY),
    ] {
        assert!(matches!(
            Surface::elliptic_cylinder(f, a, b, &TOL),
            Err(KernelError::InvalidSurface(_))
        ));
    }
    for (r, s, k) in [
        (1.0, 0.5, 0.0),
        (1.0, 0.5, -0.5),
        (0.0, 0.0, 0.5),
        (f64::NAN, 0.5, 0.5),
        (1.0, f64::INFINITY, 0.5),
    ] {
        assert!(matches!(
            Surface::elliptic_cone(f, r, s, k, &TOL),
            Err(KernelError::InvalidSurface(_))
        ));
    }
}

/// Größte Abweichung der Ersatzfläche und ihr Bereich entlang der Achse.
fn check_nurbs(s: &Surface, pts: &[DVec3]) -> (f64, f64) {
    let n = bounded_nurbs(s, pts).unwrap();
    let Surface::Nurbs(d) = &n else {
        panic!("keine Freiformfläche")
    };
    assert!(d.is_periodic_u() && !d.is_periodic_v());
    let ((u0, u1), (v0, v1)) = d.surface().domain();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..=48 {
        for j in 0..=12 {
            let (u, v) = (
                u0 + (u1 - u0) * i as f64 / 48.0,
                v0 + (v1 - v0) * j as f64 / 12.0,
            );
            let p = d.surface().point(u, v);
            // Unabhängig von `project`: die Gleichung der Fläche selbst.
            let q = s.frame().to_local(p);
            let (r, k) = match *s {
                Surface::EllipticCylinder { major, minor, .. } => (major, minor / major),
                Surface::EllipticCone {
                    radius,
                    slope,
                    ratio,
                    ..
                } => (radius + slope * q.z, ratio),
                _ => unreachable!(),
            };
            assert!((q.x.hypot(q.y / k) - r).abs() < 1e-9, "{s:?} {q:?}");
            (lo, hi) = (lo.min(q.z), hi.max(q.z));
        }
    }
    (lo, hi)
}

#[test]
fn nurbs_form_is_exact() {
    for s in [
        cylinder(5.0, 3.0),
        cylinder(5.0, 0.5),
        cone(6.0, 0.4, 0.5),
        cone(6.0, -0.5, 0.8),
    ] {
        let pts: Vec<DVec3> = [-2.0, 9.0]
            .into_iter()
            .flat_map(|v| (0..8).map(move |i| (i as f64, v)))
            .map(|(u, v)| s.point(u, v))
            .collect();
        let (lo, hi) = check_nurbs(&s, &pts);
        assert!(lo < -2.0 && hi > 9.0, "{lo}..{hi} deckt −2..9 nicht");
        // Die natürliche Normale zeigt weiter nach außen.
        let Surface::Nurbs(d) = bounded_nurbs(&s, &pts).unwrap() else {
            panic!()
        };
        let p = s.point(0.4, 3.0);
        let (u, v) = d.project(p);
        assert!(d.normal(u, v).dot(s.normal(0.4, 3.0)) > 1.0 - 1e-9);
    }
}

#[test]
fn the_cone_stops_at_its_apex() {
    // Radius 6 bei v = 0, Spitze bei v = 12; die Fläche liegt darunter.
    let s = cone(6.0, -0.5, 0.4);
    assert_eq!(s.pole_vs(), vec![12.0]);
    let pts: Vec<DVec3> = (0..8)
        .map(|i| s.point(i as f64, 0.0))
        .chain([s.point(0.0, 12.0)])
        .collect();
    let (lo, hi) = check_nurbs(&s, &pts);
    assert!(lo < 0.0 && hi <= 12.0 + 1e-9, "{lo}..{hi}");
    // Punkte hinter der Spitze treffen die Spitze, nicht den gespiegelten Mantel.
    let apex = s.point(0.0, 12.0);
    for p in [
        frame().point(0.0, 0.0, 20.0),
        frame().point(1.0, 0.2, 30.0),
        frame().point(-4.0, 1.6, 20.0),
    ] {
        let (u, v) = s.project(p);
        assert!((v - 12.0).abs() < 1e-12);
        assert!(s.point(u, v).distance(apex) < 1e-12);
        assert!((s.implicit(p) - p.distance(apex)).abs() < 1e-12);
    }
}

/// Dreht, verschiebt, spiegelt und streckt gleichmäßig; Fläche und Bereich bleiben passend.
#[test]
fn similar_transforms_keep_the_type() {
    let turn = DMat4::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    let shift = DMat4::from_translation(DVec3::new(4.0, -5.0, 6.0));
    let mirror = DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0));
    let patch = UvRect {
        u0: 0.2,
        u1: 1.4,
        v0: 1.0,
        v1: 3.0,
    };
    for m in [
        shift * turn,
        shift * turn * DMat4::from_scale(DVec3::splat(2.5)),
        shift * mirror * turn,
    ] {
        for s in [cylinder(5.0, 3.0), cone(6.0, -0.5, 0.8)] {
            let mut solid = Solid::new();
            solid.add_face(Face {
                surface: s.clone(),
                same_sense: true,
                outer: Loop { half_edges: vec![] },
                inner: vec![],
                patch: Some(patch),
                tag: None,
            });
            let out = solid.transformed(&m).unwrap();
            let (_, f) = out.faces.iter().next().unwrap();
            assert_eq!(f.surface.kind(), s.kind());
            let r = f.patch.unwrap();
            let mirrored = m.determinant() < 0.0;
            for (u, v) in [(0.2, 1.0), (1.4, 3.0), (0.9, 2.2)] {
                let t = (v - patch.v0) / (patch.v1 - patch.v0);
                let t = if mirrored { 1.0 - t } else { t };
                let q = f.surface.point(u, r.v0 + t * (r.v1 - r.v0));
                assert!(q.distance(m.transform_point3(s.point(u, v))) < 1e-9);
                let n = m.transform_vector3(s.normal(u, v)).normalize();
                assert!(f.same_sense);
                assert!(f.surface.normal(u, r.v0 + t * (r.v1 - r.v0)).distance(n) < 1e-9);
            }
        }
    }
}

#[test]
fn the_round_map_makes_the_surface_round() {
    let f = frame();
    for s in [cylinder(5.0, 3.0), cone(6.0, -0.5, 0.001)] {
        let m = s.round_map().unwrap();
        for (u, v) in [(0.0, 0.0), (0.7, 2.0), (4.0, -3.0)] {
            let q = f.to_local(m.transform_point3(s.point(u, v)));
            let r = match s {
                Surface::EllipticCone { radius, slope, .. } => radius + slope * v,
                _ => 5.0,
            };
            assert!((q.x.hypot(q.y) - r).abs() < 1e-11 && (q.z - v).abs() < 1e-12);
        }
    }
    let round = Surface::Cylinder {
        frame: f,
        radius: 2.0,
    };
    assert!(round.round_map().is_none());
    assert!(Surface::Plane { frame: f }.round_map().is_none());
}

#[test]
fn both_surfaces_are_closed_around_the_axis() {
    for s in [cylinder(5.0, 3.0), cone(6.0, -0.5, 0.8)] {
        assert!(s.is_periodic());
        assert_eq!(s.u_period(), Some(TAU));
        assert_eq!(s.v_period(), None);
    }
    assert!(cylinder(5.0, 3.0).pole_vs().is_empty());
}

/// `solid` (Zylinder oder Kegel um die Weltachse z) entlang y auf `k` gestaucht: Kreise werden
/// Ellipsen, die Mantelfläche elliptisch. Naht und Ecken liegen bei y = 0 und bleiben.
fn squashed(solid: &Solid, k: f64) -> Solid {
    let mut out = solid.clone();
    for (id, e) in solid.edges.iter() {
        if let Curve::Circle { frame, radius } = &e.curve {
            assert!(frame.x.cross(DVec3::X).length() < 1e-12, "{frame:?}");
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

/// Mantelfläche des gestauchten Körpers.
fn side(s: &Solid) -> planora_kernel::Id<Face> {
    s.faces
        .iter()
        .find(|(_, f)| f.surface.is_elliptic())
        .map(|(id, _)| id)
        .unwrap()
}

#[test]
fn a_body_with_elliptic_faces_is_valid_and_has_exact_bounds() {
    let tilt = DMat4::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    for round in [
        make_cylinder(5.0, 12.0, &TOL).unwrap(),
        make_cone(5.0, 12.0, &TOL).unwrap(),
    ] {
        let s = squashed(&round, 0.4);
        validate(&s).unwrap();
        let b = exact_bounds(&s, &[], &TOL).unwrap();
        assert!(b.exact);
        assert!(b.min.distance(DVec3::new(-5.0, -2.0, 0.0)) < 1e-12);
        assert!(b.max.distance(DVec3::new(5.0, 2.0, 12.0)) < 1e-12);

        // Schräg: nie kleiner als dichte Flächenpunkte, und eng.
        let s = s.transformed(&tilt).unwrap();
        let b = exact_bounds(&s, &[], &TOL).unwrap();
        let surface = &s.faces[side(&s)].surface;
        let patch = s.faces[side(&s)].patch.unwrap();
        let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        for i in 0..=2000 {
            for v in [patch.v0, patch.v1] {
                let p = surface.point(TAU * i as f64 / 2000.0, v);
                (lo, hi) = (lo.min(p), hi.max(p));
            }
        }
        assert!(b.min.distance(lo) < 1e-4 && b.max.distance(hi) < 1e-4);
    }
}

#[test]
fn curvature_matches_the_ellipse() {
    // Scheitel der Ellipse: a/b² und b/a²; entlang der Mantellinie gerade.
    let s = cylinder(5.0, 3.0);
    for (u, k) in [(0.0, 5.0 / 9.0), (FRAC_PI_2, 3.0 / 25.0)] {
        let c = s.curvature(u, 1.0);
        assert!((c.max_abs() - k).abs() < 1e-12 && c.min_abs() < 1e-12);
        // Konvex positiv, wie beim runden Zylinder.
        assert!(c.k1 > 0.0);
    }
    // Kegel gegen Differenzen.
    let s = cone(6.0, -0.5, 0.8);
    let h = 1e-4;
    for (u, v) in [(0.3, 1.0), (2.0, -3.0), (5.0, 8.0)] {
        let p = |i: f64, j: f64| s.point(u + i * h, v + j * h);
        let o = p(0.0, 0.0);
        let want = from_derivatives(
            (p(1.0, 0.0) - p(-1.0, 0.0)) / (2.0 * h),
            (p(0.0, 1.0) - p(0.0, -1.0)) / (2.0 * h),
            (p(1.0, 0.0) + p(-1.0, 0.0) - o * 2.0) / (h * h),
            (p(1.0, 1.0) + p(-1.0, -1.0) - p(1.0, -1.0) - p(-1.0, 1.0)) / (4.0 * h * h),
            DVec3::ZERO,
        );
        let c = s.curvature(u, v);
        assert!((c.k1 - want.k1).abs() < 1e-5 && (c.k2 - want.k2).abs() < 1e-5);
    }
    assert!(!s.curvature(0.3, 12.0).is_finite());
    assert!(limit_normal(&s, 0.3, 12.0).is_none());
}

#[test]
fn the_smallest_radius_is_at_the_vertex_of_the_ellipse() {
    for k in [0.4, 1e-3] {
        let s = squashed(&make_cylinder(5.0, 12.0, &TOL).unwrap(), k);
        let r = min_radius(&s, &[], &|| false).unwrap().unwrap();
        let MinRadiusHit::Radius(got) = r.hit else {
            panic!("{r:?}")
        };
        let want = 5.0 * k * k;
        assert!((got - want).abs() < 1e-6 * want, "{got} statt {want}");
        assert!((r.point.x.abs() - 5.0).abs() < 1e-6);
    }
    let s = squashed(&make_cone(5.0, 12.0, &TOL).unwrap(), 0.4);
    let r = min_radius(&s, &[], &|| false).unwrap().unwrap();
    assert_eq!(r.hit, MinRadiusHit::Sharp);
}

/// Was an elliptischen Flächen noch nicht geht, sagt es mit dem Namen der Fläche.
#[test]
fn unfinished_operations_name_the_surface() {
    let k = AnalyticKernel::default();
    for (s, name) in [
        (
            squashed(&make_cylinder(5.0, 12.0, &TOL).unwrap(), 0.4),
            "Elliptischer Zylinder",
        ),
        (
            squashed(&make_cone(5.0, 12.0, &TOL).unwrap(), 0.4),
            "Elliptischer Kegel",
        ),
    ] {
        let edge = s
            .edges
            .iter()
            .find(|(_, e)| matches!(e.curve, Curve::Ellipse { .. }))
            .map(|(id, _)| id)
            .unwrap();
        let round = |radius: f64| {
            let request = BlendRequest {
                edges: vec![BlendEdge {
                    edge,
                    first_face: None,
                }],
                kind: BlendKind::Fillet { radius },
                tangent_chain: false,
            };
            k.blend(&s, &request)
        };
        // Runden geht (Restpunkte vor dev.10, Aufgabe 5.1), solange der Radius in die Spitze des
        // Ovals passt (2²/5 = 0,8 am Zylinder, am Kegel etwas mehr).
        let out = round(0.2).unwrap();
        k.validate(&out.solid).unwrap();
        assert!(out.volume_change < 0.0);
        match round(1.0) {
            Err(BlendError::RadiusAboveOval { limit, .. }) => {
                assert!((0.8 - 1e-6..1.0).contains(&limit), "{limit}")
            }
            other => panic!("{:?}", other.map(|b| b.volume_change)),
        }
        assert!(s.faces[side(&s)].surface.is_elliptic(), "{name}");
    }
}

/// T-B20, in Fusion gemessen: Zylinder r 10 und Kegelstumpf r 10 → 5, h 30, in x auf das
/// 1,6-fache gestreckt. Auf Ebenen durch den Ursprung, um 30° gekippt, werden die beiden
/// Umrisslinien so lang.
#[test]
fn oblique_outlines_match_fusion() {
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let stretch = DVec3::new(1.6, 1.0, 1.0);
    let cylinder = make_cylinder(10.0, 30.0, &TOL).unwrap();
    let to = |r: f64, z: f64| Segment::Line {
        to: DVec2::new(r, z),
    };
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![to(10.0, 0.0), to(5.0, 30.0), to(0.0, 30.0)],
    };
    let cone = revolve(&chain, &Frame::WORLD, &TOL).unwrap();
    for (round, view, want) in [
        (&cylinder, DVec3::new(0.0, sin, cos), 15.0),
        (&cylinder, DVec3::new(sin, 0.0, cos), 15.0),
        (&cone, DVec3::new(0.0, sin, cos), 15.739),
        (&cone, DVec3::new(sin, 0.0, cos), 12.606),
        (&cone, DVec3::new(sin, cos, 0.0), 30.891),
        (&cone, DVec3::Y, 31.048),
    ] {
        let s = round.scaled(DVec3::ZERO, stretch).unwrap();
        let pieces = silhouette(&s, side(&s), view, &TOL).unwrap();
        assert_eq!(pieces.len(), 2, "{view}");
        for p in &pieces {
            let d = p.curve.point(p.t1) - p.curve.point(p.t0);
            let seen = (d - view * d.dot(view)).length();
            assert!((seen - want).abs() < 6e-4, "{view}: {seen} statt {want}");
        }
    }
}

/// Umriss quer zur Achse: zwei Mantellinien, auf denen die Normale quer zum Blick steht; längs der
/// Achse keiner.
#[test]
fn silhouettes_run_where_the_normal_turns() {
    for (cone, factor) in [(false, 0.4), (false, 2.5), (true, 0.4), (true, 2.5)] {
        let round = if cone {
            make_cone(5.0, 12.0, &TOL)
        } else {
            make_cylinder(5.0, 12.0, &TOL)
        };
        let s = squashed(&round.unwrap(), factor);
        let surface = &s.faces[side(&s)].surface;
        for i in 0..12 {
            let (sin, cos) = (0.1 + i as f64 * TAU / 12.0).sin_cos();
            let view = DVec3::new(cos, sin, 0.0);
            let pieces = silhouette(&s, side(&s), view, &TOL).unwrap();
            assert_eq!(pieces.len(), 2);
            for p in &pieces {
                assert!((p.t1 - p.t0 > 12.0 - 1e-6) && matches!(p.curve, Curve::Line { .. }));
                for t in [0.1, 0.5, 0.9] {
                    let q = p.curve.point(p.t0 + t * (p.t1 - p.t0));
                    let (u, v) = surface.project(q);
                    assert!(surface.point(u, v).distance(q) < 1e-9);
                    assert!(surface.normal(u, v).dot(view).abs() < 1e-9);
                }
            }
        }
        assert!(silhouette(&s, side(&s), DVec3::Z, &TOL).unwrap().is_empty());
    }
}

/// Ganzer Mantel, danach der halbe (y > 0) aus zwei Mantellinien und zwei halben Ellipsen.
#[test]
fn point_in_face_follows_the_trim() {
    let s = squashed(&make_cylinder(5.0, 12.0, &TOL).unwrap(), 0.4);
    let whole = face_geom(&s, side(&s));
    let surface = whole.surface.clone();
    for i in 0..16 {
        let u = 0.2 + TAU * i as f64 / 16.0;
        for (v, want) in [
            (6.0, Containment::Inside),
            (12.0, Containment::Boundary),
            (12.5, Containment::Outside),
        ] {
            assert_eq!(point_in_face(&whole, surface.point(u, v), &TOL), want);
        }
    }
    let at = |u: f64, v: f64| surface.point(u, v);
    let line = |a: DVec3, b: DVec3| Seg {
        curve: Curve::Line {
            origin: a,
            dir: (b - a).normalize(),
        },
        t0: 0.0,
        t1: a.distance(b),
    };
    let arc = |z: f64, t0: f64, t1: f64| Seg {
        curve: Curve::Ellipse {
            frame: Frame {
                origin: DVec3::Z * z,
                ..Frame::WORLD
            },
            major: 5.0,
            minor: 2.0,
        },
        t0,
        t1,
    };
    let half = FaceGeom {
        loops: vec![vec![
            arc(0.0, 0.0, PI),
            line(at(PI, 0.0), at(PI, 12.0)),
            arc(12.0, PI, 0.0),
            line(at(0.0, 12.0), at(0.0, 0.0)),
        ]],
        ..whole
    };
    for (u, want) in [
        (0.1, Containment::Inside),
        (3.0, Containment::Inside),
        (3.3, Containment::Outside),
        (6.2, Containment::Outside),
    ] {
        assert_eq!(point_in_face(&half, at(u, 6.0), &TOL), want, "{u}");
    }
}
