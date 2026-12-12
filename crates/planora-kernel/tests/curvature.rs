//! Exakte Flächenkrümmung des Kernels gegen geschlossene Werte und gegen einen unabhängigen
//! Bezug aus Differenzen von `Surface::point`.

mod common;

use common::*;
use planora_kernel::topology::Loop;
use planora_kernel::{Curvature, Face, Surface};
use planora_math::{DVec3, PI};

/// Relative Grenze der geschlossenen Werte.
const REL: f64 = 1e-9;

fn assert_close(actual: f64, expected: f64, scale: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= REL * scale,
        "{what}: {actual} != {expected} (scale {scale})"
    );
}

fn face(surface: Surface, same_sense: bool) -> Face {
    Face {
        surface,
        same_sense,
        outer: Loop::default(),
        inner: Vec::new(),
        patch: None,
        tag: None,
    }
}

#[test]
fn plane_is_flat() {
    let s = plane();
    for (u, v) in grid(PLANE_R) {
        let c = s.curvature(u, v);
        for (x, what) in [
            (c.k1, "k1"),
            (c.k2, "k2"),
            (c.gauss, "gauss"),
            (c.mean, "mean"),
        ] {
            assert!(x.abs() <= 1e-12, "plane {what} = {x}");
        }
        assert!(c.is_finite());
        // Gleichstand der Krümmungen: d1 bleibt die erste Richtung (fängt `>` statt `>=`).
        assert_eq!(c.d1, s.frame().x);
        assert_eq!(c.d2, s.frame().y);
    }
}

#[test]
fn cylinder_has_one_principal_curvature() {
    let s = cylinder();
    let z = s.frame().z;
    let k = 1.0 / CYL_RADIUS;
    for (u, v) in grid(CYL_R) {
        let c = s.curvature(u, v);
        assert_close(c.k1, k, k, "cylinder k1");
        assert_eq!(c.k2, 0.0, "cylinder k2 must be exactly zero");
        assert_eq!(c.gauss, 0.0);
        assert_close(c.mean, 0.5 * k, k, "cylinder mean");
        // d1 parallel zur u-Linie (Tangente aus Differenzen), d2 parallel zur Achse.
        let (su, _, _, _, _) = fd_derivs(&s, u, v);
        assert!(c.d1.cross(su.normalize()).length() <= 1e-8, "d1 vs S_u");
        assert!(c.d2.cross(z).length() <= 1e-12, "d2 vs axis");
    }
}

#[test]
fn sphere_is_umbilic_and_positive() {
    let s = sphere();
    let k = 1.0 / SPHERE_RADIUS;
    let mut points = grid(SPHERE_R);
    // Pole: Krümmung endlich, Richtungen fest aus dem Rahmen.
    for u in [0.0, 1.0, 4.0] {
        points.push((u, PI / 2.0));
        points.push((u, -PI / 2.0));
    }
    for (u, v) in points {
        let c = s.curvature(u, v);
        assert!(c.is_finite(), "sphere at ({u}, {v})");
        assert_close(c.k1, k, k, "sphere k1");
        assert_close(c.k2, k, k, "sphere k2");
        assert_close(c.gauss, k * k, k * k, "sphere gauss");
        assert!(
            c.d1.is_finite() && c.d2.is_finite(),
            "sphere directions at ({u}, {v})"
        );
        assert!(c.d1.dot(c.d2).abs() <= 1e-12);
        // Nabelpunkt: d1 folgt der Längenlinie (u-Richtung), auch am Pol.
        let f = s.frame();
        assert!(
            (c.d1 - (f.y * u.cos() - f.x * u.sin())).length() <= 1e-12,
            "sphere d1"
        );
        assert!((c.d1.length() - 1.0).abs() <= 1e-12 && (c.d2.length() - 1.0).abs() <= 1e-12);
    }
}

#[test]
fn cone_curvature_follows_radius() {
    let s = cone();
    let sec = (1.0 + CONE_SLOPE * CONE_SLOPE).sqrt();
    for (u, v) in grid(CONE_R) {
        let rho = CONE_RADIUS + CONE_SLOPE * v;
        let k = 1.0 / (rho * sec);
        let c = s.curvature(u, v);
        assert_close(c.k1, k, k, "cone k1");
        assert_eq!(c.k2, 0.0, "cone k2 must be exactly zero");
        assert_eq!(c.gauss, 0.0);
    }
    // Spitze bei ρ = 0: entartet.
    let apex = -CONE_RADIUS / CONE_SLOPE;
    assert!(
        !s.curvature(1.0, apex).is_finite(),
        "apex must be degenerate"
    );
    // Dicht neben der Spitze noch gültig und sehr stark gekrümmt.
    let near = apex + 1e-3;
    let c = s.curvature(1.0, near);
    assert!(c.is_finite(), "next to the apex");
    assert_close(c.k1, 1.0 / (CONE_SLOPE * 1e-3 * sec), c.k1, "near apex k1");
}

#[test]
fn torus_outer_equator_is_elliptic() {
    let s = torus();
    for u in [0.3, 2.0, 5.5] {
        let c = s.curvature(u, 0.0);
        assert_close(c.k1, 1.0 / TORUS_MINOR, 0.2, "outer k1");
        assert_close(c.k2, 1.0 / (TORUS_MAJOR + TORUS_MINOR), 0.2, "outer k2");
        assert!(c.gauss > 0.0);
    }
}

#[test]
fn torus_inner_equator_is_a_saddle() {
    let s = torus();
    for u in [0.3, 2.0, 5.5] {
        let c = s.curvature(u, PI);
        assert_close(c.k1, 1.0 / TORUS_MINOR, 0.2, "inner k1");
        assert_close(c.k2, -1.0 / (TORUS_MAJOR - TORUS_MINOR), 0.2, "inner k2");
        assert!(c.gauss < 0.0, "inner equator is a saddle");
    }
    // Ganzer Rohrumlauf gegen die geschlossenen Formeln.
    for (u, v) in grid(TORUS_R) {
        let tube = 1.0 / TORUS_MINOR;
        let around = v.cos() / (TORUS_MAJOR + TORUS_MINOR * v.cos());
        let (k1, k2) = (tube.max(around), tube.min(around));
        let c = s.curvature(u, v);
        assert_close(c.k1, k1, 0.2, "torus k1");
        assert_close(c.k2, k2, 0.2, "torus k2");
        assert_close(c.gauss, tube * around, 0.04, "torus gauss");
        assert_close(c.mean, 0.5 * (tube + around), 0.2, "torus mean");
    }
}

#[test]
fn reversed_face_flips_signs() {
    // Kugel
    let k = 1.0 / SPHERE_RADIUS;
    let f = face(sphere(), false);
    for (u, v) in grid(SPHERE_R) {
        let c = f.curvature(u, v);
        assert_close(c.k1, -k, k, "reversed sphere k1");
        assert_close(c.k2, -k, k, "reversed sphere k2");
    }
    // Torus innen: (k1, k2) = (1/15, -1/5), Gauß gleich, Mittel negiert, Richtungen getauscht.
    let t = torus();
    let ft = face(t.clone(), false);
    let fo = face(t, true);
    for u in [0.3, 2.0, 5.5] {
        let a = fo.curvature(u, PI);
        let b = ft.curvature(u, PI);
        assert_close(b.k1, 1.0 / (TORUS_MAJOR - TORUS_MINOR), 0.2, "flipped k1");
        assert_close(b.k2, -1.0 / TORUS_MINOR, 0.2, "flipped k2");
        assert!(b.k1 >= b.k2);
        assert_eq!(b.gauss, a.gauss);
        assert_eq!(b.mean, -a.mean);
        assert_eq!(b.d1, a.d2);
        assert_eq!(b.d2, a.d1);
    }
    // same_sense == true ändert nichts.
    let c = Surface::curvature(&sphere(), 1.0, 0.3);
    assert_eq!(face(sphere(), true).curvature(1.0, 0.3), c);
}

#[test]
fn flipped_twice_is_identity() {
    let c = torus().curvature(0.5, 2.0);
    assert_eq!(c.flipped().flipped(), c);
}

/// Vorzeichen der natürlichen Normale gegenüber "nach außen" einer Kugel um `center`.
fn outward_sign(s: &Surface, center: DVec3, u: f64, v: f64) -> f64 {
    (s.point(u, v) - center).dot(s.normal(u, v)).signum()
}

#[test]
fn weighted_nurbs_sphere_matches_radius() {
    let center = DVec3::new(3.0, -2.0, 5.0);
    let r = 10.0;
    let s = nurbs_sphere_surface(center, r);
    let (_, _, pts) = all_points()
        .into_iter()
        .find(|(name, _, _)| *name == "nurbs sphere")
        .expect("nurbs sphere case");
    for (u, v) in pts {
        let k = outward_sign(&s, center, u, v) / r;
        let c = s.curvature(u, v);
        assert!(c.is_finite(), "NURBS sphere at ({u}, {v})");
        assert_close(c.k1, k, k.abs(), "NURBS sphere k1");
        assert_close(c.k2, k, k.abs(), "NURBS sphere k2");
        assert_close(c.gauss, k * k, k * k, "NURBS sphere gauss");
    }
    // Pole: Tangente im Rundungsrauschen; die Krümmung ist der Grenzwert aus der
    // Nachbarschaft (TP 10 Paket 3 Task 5), also wieder 1/r.
    let (u0, u1, v0, v1) = nurbs_range(&s);
    for v in [v0, v1] {
        for f in [0.1, 0.4, 0.8] {
            let u = u0 + (u1 - u0) * f;
            let c = s.curvature(u, v);
            assert!(c.is_finite(), "NURBS pole at ({u}, {v})");
            assert!((c.k1.abs() - 1.0 / r).abs() <= 1e-6, "pole k1 {}", c.k1);
            assert!((c.k2.abs() - 1.0 / r).abs() <= 1e-6, "pole k2 {}", c.k2);
        }
    }
}

#[test]
fn weighted_nurbs_cylinder_matches_radius() {
    let center = DVec3::new(3.0, -2.0, 5.0);
    let s = nurbs_cylinder_surface(center, 3.0, 5.0);
    for (u, v) in grid(nurbs_range(&s)) {
        // Natürliche Normale gegen die Achse: nach außen oder innen, je nach Profilrichtung.
        let p = s.point(u, v) - center;
        let radial = DVec3::new(p.x, p.y, 0.0);
        let sign = radial.dot(s.normal(u, v)).signum();
        let k = sign / 3.0;
        let c = s.curvature(u, v);
        assert_close(c.k1.max(c.k2), k.max(0.0), 1.0 / 3.0, "NURBS cylinder k1");
        assert_close(c.k1.min(c.k2), k.min(0.0), 1.0 / 3.0, "NURBS cylinder k2");
        assert!(c.d1.dot(c.d2).abs() <= 1e-12);
    }
}

#[test]
fn nurbs_matches_independent_reference() {
    // Bikubische NURBS mit dreifachem Innenknoten gegen Krümmungen aus Differenzen von
    // `Surface::point`: prüft die Ableitungen aus `derivs` *und* die Formeln unabhängig.
    let s = bicubic_triple_knot();
    for (u, v) in grid(nurbs_range(&s)) {
        let c = s.curvature(u, v);
        let (k1, k2) = fd_principal(&s, u, v);
        let scale = k1.abs().max(k2.abs());
        assert!(scale > 1e-3, "test surface must be curved");
        assert!(
            (c.k1 - k1).abs() <= 1e-6 * scale,
            "k1 {} vs {k1} at ({u}, {v})",
            c.k1
        );
        assert!(
            (c.k2 - k2).abs() <= 1e-6 * scale,
            "k2 {} vs {k2} at ({u}, {v})",
            c.k2
        );
    }
}

#[test]
fn principal_directions_are_orthonormal_and_exact() {
    for (name, s, pts) in all_points() {
        for (u, v) in pts {
            let c = s.curvature(u, v);
            assert!(c.is_finite(), "{name} at ({u}, {v})");
            let scale = c.max_abs();
            if (c.k1 - c.k2).abs() <= 1e-9 * scale || scale == 0.0 {
                continue; // Nabelpunkt: jede Richtung ist Hauptrichtung
            }
            let n = s.normal(u, v);
            assert!(c.d1.dot(c.d2).abs() <= 1e-12, "{name}: d1.d2");
            assert!(c.d1.dot(n).abs() <= 1e-12, "{name}: d1.n");
            assert!(c.d2.dot(n).abs() <= 1e-12, "{name}: d2.n");
            assert!((c.d1.length() - 1.0).abs() <= 1e-12, "{name}: |d1|");
            assert!((c.d2.length() - 1.0).abs() <= 1e-12, "{name}: |d2|");
            // Normalkrümmung II/I aus Differenzen von `point`, nicht aus `from_derivatives`.
            let kn1 = fd_normal_curvature(&s, u, v, c.d1);
            let kn2 = fd_normal_curvature(&s, u, v, c.d2);
            assert!(
                (kn1 - c.k1).abs() <= 1e-6 * scale,
                "{name}: II/I along d1 {kn1} vs {}",
                c.k1
            );
            assert!(
                (kn2 - c.k2).abs() <= 1e-6 * scale,
                "{name}: II/I along d2 {kn2} vs {}",
                c.k2
            );
        }
    }
}

#[test]
fn curvature_fields_are_consistent() {
    for (name, s, pts) in all_points() {
        for (u, v) in pts {
            let c = s.curvature(u, v);
            assert!(c.is_finite(), "{name} at ({u}, {v})");
            let scale = c.max_abs();
            assert!(c.k1 >= c.k2, "{name}: k1 >= k2 ({} {})", c.k1, c.k2);
            assert!(
                (c.mean - 0.5 * (c.k1 + c.k2)).abs() <= 1e-12 * scale,
                "{name}: mean"
            );
            assert!(
                (c.gauss - c.k1 * c.k2).abs() <= 1e-12 * scale * scale,
                "{name}: gauss"
            );
        }
    }
}

#[test]
fn degenerate_points_are_not_finite() {
    assert!(!Curvature::nan().is_finite());
    let c = torus().curvature(0.2, 0.4);
    assert!(c.is_finite());
    assert!(c.max_abs() >= c.min_abs());
    assert!(!cone().curvature(0.0, -CONE_RADIUS / CONE_SLOPE).is_finite());
}

#[test]
fn spindle_torus_curvature_is_finite_or_nan_never_inf() {
    // Spindeltorus (major 2 < minor 3) und Horntorus (major = minor = 3, bei v = π genau auf der
    // Achse): Wo `major + minor·cos v` verschwindet, ist der Punkt entartet (NaN), sonst endlich.
    for (major, minor) in [(2.0, 3.0), (3.0, 3.0)] {
        let torus = Surface::Torus {
            frame: oblique_frame(),
            major,
            minor,
        };
        // 99 Rasterpunkte und genau die Stelle auf der Achse (Horntorus: v = π).
        let mut points: Vec<(f64, f64)> = (0..99)
            .map(|i| (0.37 * i as f64, -PI + 2.0 * PI * (i % 33) as f64 / 33.0))
            .collect();
        points.push((0.3, (-major / minor).acos()));
        points.push((0.3, PI));
        for (u, v) in points {
            let c = torus.curvature(u, v);
            for (name, k) in [
                ("k1", c.k1),
                ("k2", c.k2),
                ("gauss", c.gauss),
                ("mean", c.mean),
            ] {
                assert!(
                    !k.is_infinite(),
                    "{name} infinite at ({u}, {v}) on torus {major}/{minor}: {c:?}"
                );
            }
            let w = major + minor * v.cos();
            if w.abs() <= 1e-6 * (major + minor) {
                assert!(
                    !c.is_finite(),
                    "degenerate point ({u}, {v}) must be NaN: {c:?}"
                );
            }
        }
    }
}

// TP 10 Paket 3 Task 5 (P3-1): Grenzwert an Polen.

#[test]
fn nurbs_sphere_pole_has_limit_normal_and_curvature() {
    use planora_kernel::curvature::{limit_curvature, limit_normal};
    let center = DVec3::new(3.0, -2.0, 5.0);
    let r = 5.0;
    let s = nurbs_sphere_surface(center, r);
    let (u0, u1, v0, _) = nurbs_range(&s);
    // Pol bei v = v0 (unterer Pol, Achse z): Richtung der natürlichen Normale aus einem Punkt
    // dicht daneben, dann auf die Achse gelegt.
    let near = s.normal(u0 + 0.3 * (u1 - u0), v0 + 1e-3 * (u1 - u0));
    let axis = DVec3::Z * near.z.signum();
    for f in [0.0, 0.1, 0.37, 0.8] {
        let u = u0 + (u1 - u0) * f;
        let n = limit_normal(&s, u, v0).expect("sphere pole has a limit normal");
        assert!(
            n.cross(axis).length() <= 1e-6 && n.dot(axis) > 0.0,
            "limit normal {n} vs axis {axis} at u {u}"
        );
        let c = limit_curvature(&s, u, v0);
        let k = outward_sign(&s, center, u0 + 0.3 * (u1 - u0), v0 + 1e-3 * (u1 - u0)) / r;
        assert!(c.is_finite(), "pole curvature must be finite: {c:?}");
        assert!((c.k1 - k).abs() <= 1e-4, "k1 {} vs {k}", c.k1);
        assert!((c.k2 - k).abs() <= 1e-4, "k2 {} vs {k}", c.k2);
        // `Surface::curvature` nimmt am Pol denselben Grenzwert.
        let d = s.curvature(u, v0);
        assert!((d.k1 - c.k1).abs() <= 1e-12 && (d.k2 - c.k2).abs() <= 1e-12);
    }
}

#[test]
fn cone_apex_has_no_limit_normal() {
    use planora_kernel::curvature::{limit_curvature, limit_normal};
    let s = cone();
    let apex = -CONE_RADIUS / CONE_SLOPE;
    for u in [0.0, 1.0, 4.0] {
        assert_eq!(limit_normal(&s, u, apex), None, "apex at u {u}");
        assert!(!limit_curvature(&s, u, apex).is_finite());
    }
    // Neben der Spitze gibt es die gewöhnliche Normale.
    let n = limit_normal(&s, 1.0, 0.5).expect("regular cone point");
    assert!((n - s.normal(1.0, 0.5)).length() <= 1e-12);
}

/// NURBS-Kegel (Drehfläche einer Strecke von der Spitze auf der Achse zum Rand): An der Spitze
/// laufen die Normalen auseinander, es gibt keinen Grenzwert (wie beim analytischen Kegel).
#[test]
fn nurbs_cone_apex_has_no_limit() {
    use planora_kernel::curvature::{limit_curvature, limit_normal};
    use planora_math::nurbs::{NurbsCurve, NurbsSurface};
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![DVec3::new(0.0, 0.0, 6.0), DVec3::new(4.0, 0.0, 0.0)],
        vec![1.0; 2],
    )
    .expect("line");
    let ns = NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, std::f64::consts::TAU)
        .expect("NURBS cone");
    let s = Surface::nurbs(ns, true, false).expect("NURBS cone surface");
    let (u0, u1, v0, v1) = nurbs_range(&s);
    // Spitze am Rand des Bereichs, an dem der Punkt auf der Achse liegt.
    let apex_v = if s.point(u0, v0).truncate().length() < 1e-9 {
        v0
    } else {
        v1
    };
    for f in [0.0, 0.3, 0.7] {
        let u = u0 + (u1 - u0) * f;
        assert!(
            s.point(u, apex_v).truncate().length() < 1e-9,
            "apex on the axis"
        );
        assert_eq!(limit_normal(&s, u, apex_v), None, "apex at u {u}");
        assert!(!limit_curvature(&s, u, apex_v).is_finite());
        assert!(!s.curvature(u, apex_v).is_finite());
    }
}
