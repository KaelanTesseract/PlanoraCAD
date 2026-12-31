//! Körper ungleichmäßig skalieren (TP 9 E3): Flächenarten wie Fusion (S5 bis S8), exakte Kanten,
//! Parameterbereiche beschnittener Flächen, Fehler.

use planora_kernel::boolean::{face_geom, loop_points, points_to_uv};
use planora_kernel::bounds::exact_bounds;
use planora_kernel::primitives::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use planora_kernel::{
    AnalyticKernel, BlendEdge, BlendError, BlendKind, BlendRequest, BoolOp, Curve, CurveKind, Edge,
    Id, Kernel, KernelError, Profile, ProfileLoop, Segment, Solid, Surface, SurfaceKind,
    curve_is_freeform, revolve_sweep, validate,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use planora_measure::mass_properties;

use planora_mesh::{TessellationOptions, is_watertight, tessellate};
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};
const K: AnalyticKernel = AnalyticKernel { tolerance: TOL };

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Volumen. `reached` bleibt außen vor: Bei Kugelpolen und flachen Freiformflächen sagt die Messung
/// ihr Ziel manchmal nicht zu; die Tests vergleichen mit einem bekannten Wert.
fn volume(s: &Solid) -> f64 {
    mass_properties(s, 1e-8, &|| false).unwrap().volume
}

/// Schief im Raum: Achse z wird (1, 1, 1).
fn tilted(s: &Solid) -> Solid {
    let f = Frame::from_origin_normal(v(3.0, -2.0, 5.0), DVec3::ONE.normalize());
    let m = DMat4::from_cols(
        f.x.extend(0.0),
        f.y.extend(0.0),
        f.z.extend(0.0),
        f.origin.extend(1.0),
    );
    s.transformed(&m).unwrap()
}

fn kinds(s: &Solid) -> Vec<SurfaceKind> {
    s.faces.iter().map(|(_, f)| f.surface.kind()).collect()
}

fn count(s: &Solid, kind: SurfaceKind) -> usize {
    kinds(s).iter().filter(|k| **k == kind).count()
}

/// Kreissektor (Radius `r`, Öffnung `sweep`) als Profil.
fn sector(r: f64, sweep: f64) -> Profile {
    Profile {
        outer: ProfileLoop {
            start: DVec2::ZERO,
            segments: vec![
                Segment::Line {
                    to: DVec2::new(r, 0.0),
                },
                Segment::Arc {
                    center: DVec2::ZERO,
                    sweep,
                },
                Segment::Line { to: DVec2::ZERO },
            ],
        },
        holes: vec![],
    }
}

fn polygon(pts: &[(f64, f64)]) -> Profile {
    let p = |k: usize| DVec2::new(pts[k].0, pts[k].1);
    Profile {
        outer: ProfileLoop {
            start: p(0),
            segments: (1..=pts.len())
                .map(|k| Segment::Line {
                    to: p(k % pts.len()),
                })
                .collect(),
        },
        holes: vec![],
    }
}

/// (r, z)-Profil um die Weltachse z, ab `start` um `sweep`.
fn turned(p: &Profile, start: f64, sweep: f64) -> Solid {
    revolve_sweep(p, &Frame::WORLD, start, sweep, &TOL).unwrap()
}

fn fillet(s: &Solid, radius: f64, pick: impl Fn(&Edge) -> bool) -> Solid {
    let edges: Vec<BlendEdge> = s
        .edges
        .iter()
        .filter(|(_, e)| pick(e))
        .map(|(edge, _)| BlendEdge {
            edge,
            first_face: None,
        })
        .collect();
    assert!(!edges.is_empty());
    K.blend(
        s,
        &BlendRequest {
            edges,
            kind: BlendKind::Fillet { radius },
            tangent_chain: false,
        },
    )
    .unwrap()
    .solid
}

/// Grundkörper und beschnittene Flächen aller Arten (Name, Körper).
fn bodies() -> Vec<(&'static str, Solid)> {
    let cylinder = make_cylinder(5.0, 12.0, &TOL).unwrap();
    let block = make_box(v(10.0, 9.0, 8.0), &TOL).unwrap();
    let cone = |start, sweep| {
        turned(
            &polygon(&[(0.0, 0.0), (5.0, 0.0), (0.0, 12.0)]),
            start,
            sweep,
        )
    };
    let frustum = |start, sweep| {
        turned(
            &polygon(&[(0.0, 0.0), (5.0, 0.0), (2.0, 7.0), (0.0, 7.0)]),
            start,
            sweep,
        )
    };
    let half_disc = Profile {
        outer: ProfileLoop {
            start: DVec2::new(0.0, -4.0),
            segments: vec![
                Segment::Arc {
                    center: DVec2::ZERO,
                    sweep: PI,
                },
                Segment::Line {
                    to: DVec2::new(0.0, -4.0),
                },
            ],
        },
        holes: vec![],
    };
    // Bogen von der Achse außen herum zur Achse: Mittelpunkt `c` neben der Achse, Radius 3.
    let lens = |c: f64| {
        let h = (9.0 - c * c).sqrt();
        let half = (-c / 3.0).acos();
        let back = Segment::Line {
            to: DVec2::new(0.0, -h),
        };
        Profile {
            outer: ProfileLoop {
                start: DVec2::new(0.0, -h),
                segments: vec![
                    Segment::Arc {
                        center: DVec2::new(c, 0.0),
                        sweep: 2.0 * half,
                    },
                    back,
                ],
            },
            holes: vec![],
        }
    };
    let ball_octant = K
        .boolean(
            &make_sphere(4.0, &TOL).unwrap(),
            &make_box(DVec3::splat(9.0), &TOL).unwrap(),
            BoolOp::Intersection,
        )
        .unwrap();
    vec![
        ("Quader", block.clone()),
        ("Zylinder", cylinder.clone()),
        ("Kegel", make_cone(5.0, 12.0, &TOL).unwrap()),
        ("Kugel", make_sphere(4.0, &TOL).unwrap()),
        ("Torus", make_torus(7.0, 2.0)),
        (
            "halber Zylinder",
            K.extrude(&sector(5.0, PI), &Frame::WORLD, 6.0).unwrap(),
        ),
        (
            "Viertelzylinder",
            K.extrude(&sector(5.0, FRAC_PI_2), &Frame::WORLD, 6.0)
                .unwrap(),
        ),
        ("Kegelstumpf", frustum(0.0, TAU)),
        ("Dreiviertelstumpf", frustum(0.4, 1.5 * PI)),
        ("Viertelkegel mit Spitze", cone(2.9, FRAC_PI_2)),
        ("Kugelkeil", turned(&half_disc, 2.5, 2.0)),
        ("Kugelachtel", ball_octant),
        ("Spindeltorus", turned(&lens(1.5), 0.0, TAU)),
        ("Spindeltorus, Drittel", turned(&lens(1.5), 1.0, TAU / 3.0)),
        (
            "schon elliptisch",
            tilted(&cylinder)
                .scaled(DVec3::ZERO, v(1.0, 0.6, 1.3))
                .unwrap(),
        ),
        (
            "schon Freiform",
            make_sphere(4.0, &TOL)
                .unwrap()
                .scaled(DVec3::ZERO, v(1.0, 0.6, 1.3))
                .unwrap(),
        ),
        (
            "Verrundete Quaderecke",
            fillet(&block, 2.0, |e| {
                let corner = v(10.0, 9.0, 8.0);
                let ends = [e.curve.point(e.t0), e.curve.point(e.t1)];
                ends.iter().any(|p| p.distance(corner) < 1e-9)
            }),
        ),
        (
            "Zylinder mit Randverrundung",
            fillet(
                &cylinder,
                1.5,
                |e| matches!(&e.curve, Curve::Circle { frame, .. } if frame.origin.z > 6.0),
            ),
        ),
    ]
}

/// Prüft Aufbau, Netz und die Parameterbereiche: Jeder Bereich umschließt den Rand seiner Fläche
/// und ist nicht größer als nötig.
fn check(name: &str, s: &Solid) {
    validate(s).unwrap_or_else(|e| panic!("{name}: {e}"));
    let b = exact_bounds(s, &[], &TOL);
    let size = b.map_or(10.0, |b| (b.max - b.min).max_element());
    let mesh = tessellate(
        s,
        &TessellationOptions {
            chord_tolerance: 0.002 * size,
        },
    )
    .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(
        is_watertight(&mesh, 1e-9 * size.max(1.0)),
        "{name}: Netz offen"
    );
    for (id, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(&f.inner) {
            for h in &lp.half_edges {
                let e = &s.edges[h.edge];
                for k in 0..=16 {
                    let p = e.curve.point(e.t0 + (e.t1 - e.t0) * k as f64 / 16.0);
                    let d = f.surface.implicit(p).abs();
                    assert!(d < 2e-6, "{name}: Kante {d} neben {:?}", f.surface.kind());
                }
            }
        }
        let Some(r) = f.patch else { continue };
        if matches!(f.surface, Surface::Nurbs(_)) {
            let Surface::Nurbs(d) = &f.surface else {
                unreachable!()
            };
            let ((u0, u1), (v0, v1)) = d.surface().domain();
            let slack = 1e-9 * (u1 - u0).max(v1 - v0);
            assert!(
                r.u0 >= u0 - slack
                    && r.u1 <= u1 + slack
                    && r.v0 >= v0 - slack
                    && r.v1 <= v1 + slack,
                "{name}: {r:?} außerhalb von {u0}..{u1}, {v0}..{v1}"
            );
        }
        let g = face_geom(s, id);
        let poly = points_to_uv(&g.surface, g.same_sense, &loop_points(&g.loops[0]));
        let span = |c: fn(&DVec2) -> f64| {
            poly.iter()
                .map(c)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                    (a.min(x), b.max(x))
                })
        };
        let ((pu0, pu1), (pv0, pv1)) = (span(|p| p.x), span(|p| p.y));
        for (lo, hi, a, b) in [(r.u0, r.u1, pu0, pu1), (r.v0, r.v1, pv0, pv1)] {
            let (want, got) = (b - a, hi - lo);
            assert!(
                got >= want * (1.0 - 1e-9) && got <= want * 1.02,
                "{name}: Bereich {got} statt {want} ({:?})",
                f.surface.kind()
            );
        }
    }
}

/// Punkte des alten Körpers liegen nach dem Skalieren auf dem neuen: Ecken, Kanten, Flächen, mit
/// der Außennormale auf derselben Seite.
fn check_image(name: &str, old: &Solid, new: &Solid, about: DVec3, k: DVec3) {
    let image = |p: DVec3| about + (p - about) * k;
    for ((_, a), (_, b)) in old.vertices.iter().zip(new.vertices.iter()) {
        assert!(image(a.point).distance(b.point) < 1e-9, "{name}");
    }
    for ((_, a), (_, b)) in old.edges.iter().zip(new.edges.iter()) {
        assert_eq!((a.start, a.end), (b.start, b.end));
        assert_eq!(curve_is_freeform(&a.curve), curve_is_freeform(&b.curve));
        for i in 0..=12 {
            let f = i as f64 / 12.0;
            let p = image(a.curve.point(a.t0 + (a.t1 - a.t0) * f));
            let q = b.curve.point(b.t0 + (b.t1 - b.t0) * f);
            assert!(
                p.distance(q) < 1e-8,
                "{name}: Kante {} daneben",
                p.distance(q)
            );
        }
    }
    for ((_, a), (_, b)) in old.faces.iter().zip(new.faces.iter()) {
        let (p, n) = match a.patch {
            Some(r) => {
                let (u, w) = (0.5 * (r.u0 + r.u1), r.v0 + 0.4 * (r.v1 - r.v0));
                (a.surface.point(u, w), a.surface.normal(u, w))
            }
            None => (a.surface.frame().origin, a.surface.frame().z),
        };
        let n = if a.same_sense { n } else { -n };
        let q = image(p);
        let (u, w) = b.surface.project(q);
        assert!(b.surface.implicit(q).abs() < 1e-7, "{name}: Fläche daneben");
        let m = b.surface.normal(u, w);
        let m = if b.same_sense { m } else { -m };
        assert!(
            m.dot((n / k).normalize()) > 0.999,
            "{name}: Normale {m} {n}"
        );
    }
}

#[test]
fn a_box_scales_exactly() {
    let b = make_box(v(40.0, 30.0, 20.0), &TOL).unwrap();
    let s = b.scaled(DVec3::ZERO, v(2.0, 1.0, 0.5)).unwrap();
    let b = exact_bounds(&s, &[], &TOL).unwrap();
    assert!(b.min.distance(DVec3::ZERO) < 1e-12);
    assert!(b.max.distance(v(80.0, 30.0, 10.0)) < 1e-12);
    // Um einen anderen Punkt: Er bleibt liegen.
    let b = make_box(v(40.0, 30.0, 20.0), &TOL).unwrap();
    let s = b.scaled(v(40.0, 30.0, 20.0), v(2.0, 1.0, 0.5)).unwrap();
    let b = exact_bounds(&s, &[], &TOL).unwrap();
    assert!(b.min.distance(v(-40.0, 0.0, 10.0)) < 1e-12);
    assert!(b.max.distance(v(40.0, 30.0, 20.0)) < 1e-12);
}

/// S5: (2, 1, 1) macht den Zylinder elliptisch, die Randkreise werden Ellipsen (S8).
#[test]
fn a_cylinder_scaled_across_is_elliptic() {
    let c = make_cylinder(5.0, 12.0, &TOL).unwrap();
    for (k, major, minor) in [
        (v(2.0, 1.0, 1.0), 10.0, 5.0),
        (v(1.0, 2.0, 3.0), 10.0, 5.0),
        (v(0.5, 1.0, 1.0), 5.0, 2.5),
    ] {
        let s = c.scaled(DVec3::ZERO, k).unwrap();
        let found = s
            .faces
            .iter()
            .find_map(|(_, f)| match f.surface {
                Surface::EllipticCylinder { major, minor, .. } => Some((major, minor)),
                _ => None,
            })
            .unwrap();
        assert!((found.0 - major).abs() < 1e-12 && (found.1 - minor).abs() < 1e-12);
        assert_eq!(
            s.edges
                .iter()
                .filter(|(_, e)| e.curve.kind() == CurveKind::Ellipse)
                .count(),
            2
        );
    }
}

/// S5: (2, 2, 1) und (1, 1, 3) lassen den Zylinder rund, auch bei schräger Achse.
#[test]
fn along_its_axis_stays_round() {
    let c = make_cylinder(5.0, 12.0, &TOL).unwrap();
    for (k, radius, height) in [
        (v(2.0, 2.0, 1.0), 10.0, 12.0),
        (v(1.0, 1.0, 3.0), 5.0, 36.0),
    ] {
        let s = c.scaled(DVec3::ZERO, k).unwrap();
        assert_eq!(count(&s, SurfaceKind::Cylinder), 1);
        let (_, f) = s.faces.iter().find(|(_, f)| f.patch.is_some()).unwrap();
        let Surface::Cylinder { radius: r, .. } = f.surface else {
            unreachable!()
        };
        let p = f.patch.unwrap();
        assert!((r - radius).abs() < 1e-12 && (p.v1 - p.v0 - height).abs() < 1e-12);
        assert!((p.u1 - p.u0 - TAU).abs() < 1e-12);
        assert!(
            s.edges
                .iter()
                .all(|(_, e)| e.curve.kind() != CurveKind::Ellipse)
        );
    }
    // Kein Sonderfall der Weltachsen: Ein elliptischer Zylinder wird durch die Umkehrung rund.
    let back = tilted(&c)
        .scaled(DVec3::ONE, v(2.0, 1.0, 0.4))
        .unwrap()
        .scaled(DVec3::ONE, v(0.5, 1.0, 2.5))
        .unwrap();
    assert_eq!(count(&back, SurfaceKind::Cylinder), 1);
    check("hin und zurück", &back);
}

/// S6, mit und ohne Spitze; entlang der Achse bleibt der Kegel rund.
#[test]
fn a_cone_becomes_elliptic() {
    for (name, s) in bodies().iter().filter(|(n, _)| n.contains("egel")) {
        let e = s.scaled(DVec3::ZERO, v(2.0, 1.0, 1.0)).unwrap();
        assert_eq!(count(&e, SurfaceKind::EllipticCone), 1, "{name}");
        let r = s.scaled(DVec3::ZERO, v(2.0, 2.0, 0.7)).unwrap();
        assert_eq!(count(&r, SurfaceKind::Cone), 1, "{name}");
    }
    let c = make_cone(5.0, 12.0, &TOL).unwrap();
    let e = c.scaled(DVec3::ZERO, v(2.0, 1.0, 1.0)).unwrap();
    let ratio = e.faces.iter().find_map(|(_, f)| match f.surface {
        Surface::EllipticCone { ratio, .. } => Some(ratio),
        _ => None,
    });
    assert!((ratio.unwrap() - 0.5).abs() < 1e-12);
}

/// S7: immer Freiform, sogar bei (2, 2, 1).
#[test]
fn sphere_and_torus_become_nurbs() {
    for s in [make_sphere(4.0, &TOL).unwrap(), make_torus(7.0, 2.0)] {
        for k in [v(2.0, 2.0, 1.0), v(1.0, 3.0, 2.0)] {
            let out = s.scaled(v(1.0, 2.0, 3.0), k).unwrap();
            assert!(kinds(&out).iter().all(|k| *k == SurfaceKind::Nurbs));
        }
    }
}

#[test]
fn equal_factors_keep_all_types() {
    for (name, s) in bodies() {
        let about = v(1.0, 2.0, 3.0);
        let k = DVec3::splat(2.5);
        let out = s.scaled(about, k).unwrap();
        assert_eq!(kinds(&out), kinds(&s), "{name}");
        check_image(name, &s, &out, about, k);
    }
}

#[test]
fn zero_and_negative_are_rejected() {
    let b = make_box(DVec3::ONE, &TOL).unwrap();
    for bad in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for k in [
            v(bad, 1.0, 1.0),
            v(1.0, bad, 1.0),
            v(1.0, 2.0, bad),
            DVec3::splat(bad),
        ] {
            assert_eq!(
                b.scaled(DVec3::ZERO, k).unwrap_err(),
                KernelError::InvalidScale
            );
        }
    }
    assert!(b.scaled(v(f64::NAN, 0.0, 0.0), v(1.0, 2.0, 1.0)).is_err());
    assert!(b.scaled(v(f64::NAN, 0.0, 0.0), DVec3::ONE).is_err());
}

/// Was unter die Längentoleranz schrumpft, wird benannt abgelehnt.
#[test]
fn too_small_results_are_refused() {
    let cases = [
        make_box(DVec3::ONE, &TOL).unwrap(),
        make_cylinder(1.0, 1.0, &TOL).unwrap(),
        make_cone(1.0, 1.0, &TOL).unwrap(),
        make_sphere(1.0, &TOL).unwrap(),
        make_torus(3.0, 1.0),
    ];
    for s in cases {
        let equal = [1e-7, 1e-11, 1e-12, 1e-13, 1e-100].map(DVec3::splat);
        for k in [v(1e-7, 1.0, 1.0), v(1.0, 1.0, 1e-7)]
            .into_iter()
            .chain(equal)
        {
            match s.scaled(DVec3::ZERO, k) {
                Err(KernelError::InvalidDimension(x)) => assert!(x <= 1e-6, "{x}"),
                other => panic!("{:?}: {other:?}", kinds(&s)),
            }
        }
        if let Err(e) = s.scaled(DVec3::ZERO, v(1e-3, 1.0, 1.0)) {
            panic!("{:?}: {e}", kinds(&s));
        }
    }
}

#[test]
fn an_oblique_cylinder_scales_to_a_closed_solid() {
    let c = tilted(&make_cylinder(5.0, 12.0, &TOL).unwrap());
    let s = c.scaled(DVec3::ZERO, v(2.0, 1.0, 1.0)).unwrap();
    assert_eq!(count(&s, SurfaceKind::EllipticCylinder), 1);
    check("schräger Zylinder", &s);
    check_image("schräger Zylinder", &c, &s, DVec3::ZERO, v(2.0, 1.0, 1.0));
    let want = PI * 25.0 * 12.0 * 2.0;
    assert!((volume(&s) - want).abs() < 1e-6 * want);
}

#[test]
fn the_volume_is_the_product_of_the_factors() {
    let about = v(1.0, -2.0, 3.0);
    for (name, s) in bodies() {
        let plain = volume(&s);
        for (tilt, body) in [("gerade", s.clone()), ("schräg", tilted(&s))] {
            for k in [v(2.0, 1.0, 1.0), v(1.0, 1.0, 3.0), v(0.5, 2.0, 1.5)] {
                let name = format!("{name} {tilt} {k}");
                let out = body
                    .scaled(about, k)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                check(&name, &out);
                check_image(&name, &body, &out, about, k);
                let want = plain * k.element_product();
                let got = volume(&out);
                assert!(
                    (got - want).abs() < 1e-6 * want,
                    "{name}: {got} statt {want}"
                );
            }
        }
    }
}

#[test]
fn strong_factors_stay_within_tolerance() {
    for (name, s) in bodies() {
        let plain = volume(&s);
        for (tilt, body) in [("gerade", s.clone()), ("schräg", tilted(&s))] {
            for k in [v(100.0, 1.0, 1.0), v(1.0, 0.01, 1.0), v(1.0, 1.0, 0.01)] {
                let name = format!("{name} {tilt} {k}");
                let out = body
                    .scaled(DVec3::ZERO, k)
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                check_image(&name, &body, &out, DVec3::ZERO, k);
                check(&name, &out);
                let want = plain * k.element_product();
                let got = volume(&out);
                assert!(
                    (got - want).abs() < 1e-5 * want,
                    "{name}: {got} statt {want}"
                );
            }
        }
    }
}

/// Querbohrung: Die exakte Schnittkurve behält ihr Kennzeichen beim Verkleinern und verliert es
/// beim Vergrößern; die Kante liegt immer innerhalb der zugesagten Toleranz auf beiden Flächen.
#[test]
fn the_exact_quadric_flag_stays_true() {
    let bore = make_cylinder(2.0, 40.0, &TOL)
        .unwrap()
        .transformed(
            &(DMat4::from_translation(v(-20.0, 0.0, 10.0)) * DMat4::from_rotation_y(FRAC_PI_2)),
        )
        .unwrap();
    let body = K
        .boolean(
            &make_cylinder(5.0, 20.0, &TOL).unwrap(),
            &bore,
            BoolOp::Difference,
        )
        .unwrap();
    let nurbs = |s: &Solid| -> Vec<bool> {
        s.edges
            .iter()
            .filter(|(_, e)| matches!(e.curve, Curve::Nurbs(_)))
            .map(|(_, e)| curve_is_freeform(&e.curve))
            .collect()
    };
    assert!(!nurbs(&body).is_empty() && nurbs(&body).iter().all(|f| !f));
    let plain = volume(&body);
    for (k, freeform) in [
        (v(0.01, 1.0, 1.0), false),
        (v(1.0, 0.3, 0.9), false),
        (v(3.0, 1.0, 1.0), true),
    ] {
        let s = body.scaled(DVec3::ZERO, k).unwrap();
        assert!(nurbs(&s).iter().all(|f| *f == freeform), "{k}");
        validate(&s).unwrap();
        for (_, f) in s.faces.iter() {
            for h in std::iter::once(&f.outer)
                .chain(&f.inner)
                .flat_map(|l| &l.half_edges)
            {
                let e = &s.edges[h.edge];
                let limit = if curve_is_freeform(&e.curve) {
                    1e-5
                } else {
                    1e-6
                };
                for i in 0..=200 {
                    let p = e.curve.point(e.t0 + (e.t1 - e.t0) * i as f64 / 200.0);
                    assert!(f.surface.implicit(p).abs() <= limit, "{k}");
                }
            }
        }
        let want = plain * k.element_product();
        assert!((volume(&s) - want).abs() < 1e-6 * want, "{k}");
    }
    // Stark vergrößert passt die Kurve vielleicht nicht mehr: dann ein Fehler, kein Körper.
    match body.scaled(DVec3::ZERO, v(1e5, 1.0, 1.0)) {
        Ok(s) => check("1e5", &s),
        Err(e) => assert!(matches!(e, KernelError::ScaleMisfit(_)), "{e:?}"),
    }
}

/// Eine elliptische Fläche anderswo am Körper stört eine Rundung nicht. Ihre eigenen Kanten lassen
/// sich seit den Restpunkten vor dev.10 (Aufgabe 5.1) auch runden, siehe `blend_oval`.
#[test]
fn an_elliptic_face_elsewhere_does_not_block_a_fillet() {
    let block = make_box(v(30.0, 20.0, 10.0), &TOL).unwrap();
    let post = make_cylinder(3.0, 6.0, &TOL)
        .unwrap()
        .transformed(&DMat4::from_translation(v(15.0, 10.0, 10.0)))
        .unwrap()
        .scaled(v(15.0, 10.0, 10.0), v(2.0, 1.0, 1.0))
        .unwrap();
    let body = K.boolean(&block, &post, BoolOp::Union).unwrap();
    assert_eq!(count(&body, SurfaceKind::EllipticCylinder), 1);
    let blend = |radius: f64, pick: &dyn Fn(&Edge) -> bool| {
        let (edge, _) = body.edges.iter().find(|(_, e)| pick(e)).unwrap();
        K.blend(
            &body,
            &BlendRequest {
                edges: vec![BlendEdge {
                    edge,
                    first_face: None,
                }],
                kind: BlendKind::Fillet { radius },
                tangent_chain: false,
            },
        )
    };
    let line = |e: &Edge, along: DVec3| match &e.curve {
        Curve::Line { dir, origin } => dir.cross(along).length() < 1e-9 && origin.x < 1e-9,
        _ => false,
    };
    // Eine Außenkante: senkrecht und entlang der Fläche, auf der der Zylinder steht.
    for (along, length, r) in [
        (DVec3::Z, 10.0, 2.0),
        (DVec3::Y, 20.0, 2.0),
        (DVec3::Y, 20.0, 8.9),
    ] {
        let out = blend(r, &|e| {
            line(e, along) && e.curve.point(e.t0).z.max(e.curve.point(e.t1).z) > 9.0
        })
        .unwrap()
        .solid;
        check("verrundet", &out);
        let want = volume(&body) - (1.0 - PI / 4.0) * r * r * length;
        assert!((volume(&out) - want).abs() < 1e-6 * want);
    }
    // Der Zylinder beginnt 9 mm neben der Kante: Reicht die Rundung hinein, entsteht kein Körper.
    let top = |e: &Edge| line(e, DVec3::Y) && e.curve.point(e.t0).z > 9.0;
    assert!(blend(9.5, &top).is_err());
    let oval = |z: f64| {
        move |e: &Edge| {
            e.curve.kind() == CurveKind::Ellipse && (e.curve.point(e.t0).z - z).abs() < 1e-9
        }
    };
    let foot = blend(2.0, &oval(10.0)).unwrap().solid;
    K.validate(&foot).unwrap();
    // Zwickelfläche mal Weg ihres Schwerpunkts um das Oval 12 × 6.
    let n = 720;
    let around: f64 = (0..n)
        .map(|i| {
            let (s, c) = (2.0 * PI * i as f64 / n as f64).sin_cos();
            (6.0 * s).hypot(3.0 * c) * 2.0 * PI / n as f64
        })
        .sum();
    let centroid = 2.0 * (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI));
    let want = volume(&body) + (4.0 - PI) * (around + 2.0 * PI * centroid);
    assert!((volume(&foot) - want).abs() < 1e-6 * want);
    // Oben ist die Spitze des Ovals enger (3²/6 = 1,5) als der Radius.
    match blend(2.0, &oval(16.0)) {
        Err(BlendError::RadiusAboveOval { limit, .. }) => assert!((limit - 1.5).abs() < 1e-6),
        other => panic!("{other:?}"),
    }
}

#[test]
fn tags_and_ids_stay() {
    for (name, mut s) in bodies() {
        s.assign_origin(7);
        let out = s.scaled(DVec3::ZERO, v(2.0, 1.0, 0.5)).unwrap();
        assert_eq!(s.faces.len(), out.faces.len());
        for ((ia, a), (ib, b)) in s.faces.iter().zip(out.faces.iter()) {
            assert_eq!((ia, &a.tag), (ib, &b.tag), "{name}");
            assert_eq!((&a.outer, &a.inner), (&b.outer, &b.inner), "{name}");
        }
        let ends = |s: &Solid| -> Vec<_> {
            s.edges
                .iter()
                .map(|(i, e): (Id<Edge>, _)| (i, e.start, e.end))
                .collect()
        };
        assert_eq!(ends(&s), ends(&out), "{name}");
        assert_eq!(s.vertices.len(), out.vertices.len());
        assert_eq!(s.shells.len(), out.shells.len());
    }
}

/// Punkte einer flach gedrückten geschlossenen Freiformfläche liegen auf ihr: Die Fußpunktsuche
/// findet auch an der scharfen Falte und bei eng benachbarten Seiten die richtige Stelle.
#[test]
fn points_on_a_squashed_surface_have_no_distance() {
    let ring = |major: f64, minor: f64| make_torus(major, minor);
    let ball = make_sphere(5.0, &TOL).unwrap();
    let mut cases = vec![
        ("20/3", ring(20.0, 3.0), v(1.0, 0.1, 1.0)),
        ("5/0,5", ring(5.0, 0.5), v(1.0, 0.1, 1.0)),
        ("5/0,5", ring(5.0, 0.5), v(1.0, 0.01, 1.0)),
        ("5/1,8", ring(5.0, 1.8), v(1.0, 0.05, 1.0)),
    ];
    for k in [0.5, 0.2, 0.1, 0.04, 0.01] {
        for k in [v(1.0, k, 1.0), v(1.0, 1.0, k), v(k, k, 1.0)] {
            cases.push(("Kugel", ball.clone(), k));
            cases.push(("6/2", ring(6.0, 2.0), k));
        }
    }
    let mut wrong = Vec::new();
    for (name, s, k) in cases {
        let out = s.scaled(DVec3::ZERO, k).unwrap();
        let (_, face) = out.faces.iter().next().unwrap();
        let Surface::Nurbs(d) = &face.surface else {
            panic!("{name}")
        };
        let ((u0, u1), (v0, v1)) = d.surface().domain();
        let (mut worst, mut count): (f64, usize) = (0.0, 0);
        for i in 0..97 {
            for j in 0..89 {
                let at = |a: f64, b: f64, x: f64| a + (b - a) * x;
                let p = d.point(
                    at(u0, u1, (f64::from(i) + 0.31) / 97.0),
                    at(v0, v1, (f64::from(j) + 0.47) / 89.0),
                );
                let gap = face.surface.implicit(p).abs();
                if gap.is_nan() || gap > 1e-8 {
                    count += 1;
                    worst = worst.max(gap);
                }
            }
        }
        if count > 0 {
            wrong.push(format!("{name} {k}: {count} Punkte, bis {worst:.2e}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// An und dicht neben den Polen: Dort fällt eine Parameterrichtung zusammen, und auf einer flachen
/// Kugel liegt die Gegenseite nahe. Punkte auf der Fläche haben den Abstand 0, Punkte knapp darüber
/// ihren Abstand; nie den zur Gegenseite.
#[test]
fn points_near_a_pole_have_no_distance() {
    let heights = [0.0, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3];
    let mut wrong = Vec::new();
    let mut check =
        |name: &str, face: &planora_kernel::Face, size: f64, points: &[(DVec3, f64)]| {
            let (mut worst, mut count): (f64, usize) = (0.0, 0);
            for (p, want) in points {
                let gap = (face.surface.implicit(*p).abs() - want).abs();
                // Rundungsgrenze der Suche: 1e-9 der Größe.
                if gap.is_nan() || gap > 1e-8_f64.max(1e-9 * size) {
                    count += 1;
                    worst = worst.max(gap);
                }
            }
            if count > 0 {
                wrong.push(format!(
                    "{name}: {count} von {} Punkten, bis {worst:.2e}",
                    points.len()
                ));
            }
        };
    let r = 4.0;
    let ball = make_sphere(r, &TOL).unwrap();
    for f in [0.01, 0.02, 0.05, 0.1, 0.3, 1.2, 25.4, 100.0] {
        for k in [v(1.0, 1.0, f), v(f, 1.0, 1.0), v(1.0, f, 1.0)] {
            let out = ball.scaled(DVec3::ZERO, k).unwrap();
            let (_, face) = out.faces.iter().next().unwrap();
            let size = 2.0 * r * k.max_element();
            let mut on = Vec::new();
            let mut off = Vec::new();
            for h in heights {
                for i in 0..40 {
                    let a = 0.37 + f64::from(i) * TAU / 40.0;
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let q = v(h * a.cos(), h * a.sin(), side * (r * r - h * h).sqrt());
                    let up = (q / k).normalize();
                    on.push((q * k, 0.0));
                    off.extend([1e-7, 1e-5, 1e-3].map(|d| (q * k + up * d, d)));
                }
            }
            check(&format!("Kugel {k} auf"), face, size, &on);
            check(&format!("Kugel {k} über"), face, size, &off);
        }
    }
    let spindle = bodies()
        .into_iter()
        .find(|b| b.0 == "Spindeltorus")
        .unwrap()
        .1;
    for f in [0.02, 0.1, 25.4] {
        for k in [v(1.0, 1.0, f), v(f, 1.0, 1.0), v(1.0, f, 1.0)] {
            let out = spindle.scaled(DVec3::ZERO, k).unwrap();
            for (_, face) in out.faces.iter() {
                let Surface::Nurbs(d) = &face.surface else {
                    continue;
                };
                let ((u0, u1), (v0, v1)) = d.surface().domain();
                let (lo, hi) = d.control_bounds();
                let size = (hi - lo).max_element();
                let mut on = Vec::new();
                for pole in d.poles_v() {
                    let inward = if *pole <= v0 { 1.0 } else { -1.0 };
                    for h in heights {
                        for i in 0..40 {
                            let u = u0 + (u1 - u0) * (f64::from(i) + 0.37) / 40.0;
                            on.push((d.point(u, pole + inward * h * (v1 - v0)), 0.0));
                        }
                    }
                }
                assert!(!on.is_empty(), "kein Pol");
                check(&format!("Spindeltorus {k}"), face, size, &on);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Profil aus einem Spline und der Sehne zurück zum Anfang.
fn spline_profile(points: &[(f64, f64)]) -> Profile {
    let q: Vec<DVec3> = points.iter().map(|a| v(a.0, a.1, 0.0)).collect();
    let t: Vec<f64> = (0..q.len()).map(|i| i as f64).collect();
    let curve = Arc::new(NurbsCurve::natural_cubic(&q, &t).unwrap());
    let start = DVec2::new(points[0].0, points[0].1);
    Profile {
        outer: ProfileLoop {
            start,
            segments: vec![Segment::Nurbs { curve }, Segment::Line { to: start }],
        },
        holes: vec![],
    }
}

/// Teilweise gedrehte Splineprofile (offene Freiformflächen, mit Pol und ohne: „Vase“) und ein
/// gezogener Flügel.
fn open_bodies() -> Vec<(String, Solid)> {
    let egg = [(0.0, -4.0), (3.0, -2.6), (4.0, 0.0), (3.0, 2.6), (0.0, 4.0)];
    let cone = [(0.0, -5.0), (2.0, -2.0), (3.0, 0.5), (1.5, 3.0), (0.0, 6.0)];
    let bowl = [
        (0.0, 0.0),
        (3.0, 1.0),
        (5.0, 3.5),
        (4.6, 3.9),
        (2.8, 1.8),
        (0.0, 0.8),
    ];
    let dimple = [
        (0.0, -1.0),
        (3.0, -0.5),
        (5.0, -1.0),
        (4.0, 2.0),
        (2.0, 2.0),
        (1.0, 0.4),
        (0.0, 0.0),
    ];
    let vase = [(1.0, -3.0), (3.0, -2.0), (4.0, 0.0), (2.5, 2.0), (1.0, 3.0)];
    let mut out = Vec::new();
    let profiles: [(&str, &[(f64, f64)]); 5] = [
        ("Ei", &egg),
        ("Kegel", &cone),
        ("Schale", &bowl),
        ("Delle", &dimple),
        ("Vase", &vase),
    ];
    for (name, points) in profiles {
        for sweep in [FRAC_PI_2, 4.0] {
            let body = revolve_sweep(&spline_profile(points), &Frame::WORLD, 0.0, sweep, &TOL);
            out.push((format!("{name} {sweep:.1}"), body.unwrap()));
        }
    }
    let wing = [
        (0.0, 0.0),
        (1.0, 2.0),
        (6.0, 2.5),
        (9.0, 0.5),
        (5.0, -1.5),
        (0.4, -0.6),
    ];
    let wing = K.extrude(&spline_profile(&wing), &Frame::WORLD, 12.0);
    out.push(("Flügel".into(), wing.unwrap()));
    out
}

/// Auch auf offenen Flächen (Teildrehung, gezogener Spline) liegt die Gegenseite nach dem Stauchen
/// nahe: Punkte auf der Fläche haben den Abstand 0.
#[test]
fn points_on_a_squashed_open_surface_have_no_distance() {
    let mut wrong = Vec::new();
    for (name, body) in open_bodies() {
        let mut factors = vec![v(1.0, 1.0, 1.0), v(10.0, 1.0, 10.0)];
        for f in [0.1, 0.03, 0.01] {
            factors.extend([v(1.0, f, 1.0), v(f, 1.0, 1.0), v(1.0, 1.0, f)]);
        }
        for k in factors {
            let out = match body.scaled(DVec3::ZERO, k) {
                Ok(s) => s,
                Err(e) => {
                    wrong.push(format!("{name} {k}: {e:?}"));
                    continue;
                }
            };
            for (_, face) in out.faces.iter() {
                let Surface::Nurbs(d) = &face.surface else {
                    continue;
                };
                let ((u0, u1), (v0, v1)) = d.surface().domain();
                let (mut worst, mut count): (f64, usize) = (0.0, 0);
                for i in 0..=40 {
                    for j in 0..=100 {
                        let at = |a: f64, b: f64, x: f64| a + (b - a) * x;
                        let p = d.point(
                            at(u0, u1, f64::from(i) / 40.0),
                            at(v0, v1, f64::from(j) / 100.0),
                        );
                        let gap = face.surface.implicit(p).abs();
                        if gap.is_nan() || gap > 1e-7 {
                            count += 1;
                            worst = worst.max(gap);
                        }
                    }
                }
                if count > 0 {
                    wrong.push(format!("{name} {k}: {count} Punkte, bis {worst:.2e}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Knapp über einer schmalen offenen Fläche neben dem Pol: Der Pol ist dort ein guter Kandidat, aber
/// nicht der Fußpunkt; die Gegenprobe darf seinetwegen nicht entfallen.
#[test]
fn points_beside_the_pole_of_an_open_surface_keep_their_distance() {
    let dimple = [
        (0.0, -1.0),
        (3.0, -0.5),
        (5.0, -1.0),
        (4.0, 2.0),
        (2.0, 2.0),
        (1.0, 0.4),
        (0.0, 0.0),
    ];
    let body = revolve_sweep(&spline_profile(&dimple), &Frame::WORLD, 0.0, 1.0, &TOL).unwrap();
    let mut wrong = Vec::new();
    for k in [DVec3::ONE, v(0.02, 1.0, 1.0), v(1.0, 1.0, 30.0)] {
        for (_, face) in body.faces.iter() {
            let Surface::Nurbs(d) = &face.surface else {
                continue;
            };
            let d = d.transformed(|p| p * k).unwrap();
            let ((u0, u1), (v0, v1)) = d.surface().domain();
            for i in 0..4000 {
                // Gleichmäßig gestreute Stellen (goldener Schnitt), Höhe 1e-8 bis 1e-3.
                let part = |s: f64| (f64::from(i) * s + 0.5).fract();
                let u = u0 + (u1 - u0) * part(0.618_033_988_75);
                let h = 10f64.powf(-8.0 + 5.0 * part(0.754_877_666_2)) * (v1 - v0);
                let at = if i % 2 == 0 { v0 + h } else { v1 - h };
                let off = if i % 4 < 2 { 1e-6 } else { 1e-3 };
                let p = d.point(u, at) + d.normal(u, at) * off;
                let gap = d.signed_distance(p).abs();
                let near = gap <= off * 1.0102 + 1e-9;
                if !near {
                    wrong.push(format!("{k} Punkt {i}: {gap:e} statt {off:e}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} {wrong:#?}", wrong.len());
}

/// Ein Rohrstück mit vollem Umlauf: `start + TAU − start` rundet je nach Lage knapp über TAU.
#[test]
fn a_cut_torus_scales_wherever_it_is_cut() {
    let pose = DMat4::from_translation(v(
        1.9667474435396324,
        -1.8002904597272122,
        2.029640123970279,
    )) * DMat4::from_rotation_x(1.5 * PI)
        * DMat4::from_rotation_y(0.5 * PI);
    let torus = make_torus(6.080851391545014, 2.926920785111868);
    let torus = torus.transformed(&pose).unwrap();
    let axis = v(
        -0.169_028_177_637_427_56,
        -0.984_925_539_097_013_3,
        -0.036_758_095_693_709_594,
    );
    let place = DMat4::from_axis_angle(axis, 1.0)
        * DMat4::from_translation(v(0.31237027779877313, -15.0, -15.0));
    let block = make_box(DVec3::splat(30.0), &TOL).unwrap();
    let k = v(1.4310133265011356, 0.4301963362092165, 2.5730775574920766);
    let mut refused = Vec::new();
    for i in 0..=40 {
        let shift = DMat4::from_translation(DVec3::X * 1e-3 * f64::from(i));
        let block = block.transformed(&(shift * place)).unwrap();
        let cut = K.boolean(&torus, &block, BoolOp::Difference).unwrap();
        if let Err(e) = cut.scaled(DVec3::ZERO, k) {
            refused.push(format!("{i}: {e}"));
        }
    }
    assert!(
        refused.is_empty(),
        "{}\n{}",
        refused.len(),
        refused.join("\n")
    );
}
