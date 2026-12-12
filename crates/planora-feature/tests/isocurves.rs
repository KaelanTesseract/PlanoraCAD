//! 10h, Task 2: Isokurven einer Fläche mit Beschnitt.

use planora_feature::isoparametric::IsoDirection;
use planora_feature::{FaceIso, IsoError, IsoParams, IsoUv, face_isocurves, iso_fractions};
use planora_kernel::boolean::{Containment, face_geom, point_in_face};
use planora_kernel::topology::{HalfEdge, Loop};
use planora_kernel::*;
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, TAU, Tolerance};

fn tol() -> Tolerance {
    Tolerance::default()
}

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn never() -> bool {
    false
}

fn params(uv: IsoUv, count: u8) -> IsoParams {
    IsoParams {
        uv,
        count,
        density: None,
    }
}

fn iso(s: &Solid, f: Id<Face>, p: IsoParams) -> FaceIso {
    face_isocurves(s, f, p, &tol(), &never).expect("isocurves")
}

fn face_where(s: &Solid, f: impl Fn(&Face) -> bool) -> Id<Face> {
    s.faces
        .iter()
        .find(|(_, face)| f(face))
        .map(|(id, _)| id)
        .expect("face not found")
}

fn face_of_kind(s: &Solid, kind: SurfaceKind) -> Id<Face> {
    face_where(s, |f| f.surface.kind() == kind)
}

fn of_dir(it: &FaceIso, dir: IsoDirection) -> Vec<&planora_feature::IsoPiece> {
    it.pieces.iter().filter(|p| p.dir == dir).collect()
}

fn xy_radius(p: DVec3) -> f64 {
    p.x.hypot(p.y)
}

/// Abstand des Winkels `a` zu `b` modulo 2π.
fn angle_gap(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

fn cylinder(r: f64, h: f64) -> (Solid, Id<Face>) {
    let s = k().make_cylinder(r, h).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Cylinder);
    (s, f)
}

#[test]
fn fractions_open_and_closed() {
    let open = iso_fractions(5, false);
    for (got, i) in open.iter().zip(1..) {
        assert!((got - i as f64 / 6.0).abs() < 1e-12);
    }
    assert_eq!(open.len(), 5);
    assert_eq!(iso_fractions(4, true), vec![0.0, 0.25, 0.5, 0.75]);
    assert_eq!(iso_fractions(1, false), vec![0.5]);
    assert_eq!(iso_fractions(1, true), vec![0.0]);
    assert_eq!(iso_fractions(20, false).len(), 20);
    assert_eq!(iso_fractions(20, true).len(), 20);
}

#[test]
fn cylinder_counts() {
    let (s, f) = cylinder(10.0, 20.0);
    let it = iso(&s, f, params(IsoUv::Both, 5));
    let us = of_dir(&it, IsoDirection::U);
    let vs = of_dir(&it, IsoDirection::V);
    assert_eq!((us.len(), vs.len()), (5, 5));
    // U-Linien: gerade, entlang der Achse, bei u = i·2π/5.
    let mut angles: Vec<f64> = Vec::new();
    for p in &us {
        assert!(!p.closed);
        let (a, b) = (p.points[0], *p.points.last().unwrap());
        assert!((xy_radius(a) - 10.0).abs() < 1e-9);
        assert!((a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
        assert!(((a.z - b.z).abs() - 20.0).abs() < 1e-9);
        angles.push(a.y.atan2(a.x));
    }
    for i in 0..5 {
        let want = i as f64 * TAU / 5.0;
        assert!(
            angles.iter().any(|a| angle_gap(*a, want) < 1e-9),
            "no U line at u = {want}"
        );
    }
    // V-Linien: geschlossene Kreise bei v = 20·i/6.
    let mut heights: Vec<f64> = Vec::new();
    for p in &vs {
        assert!(p.closed);
        let z = p.points[0].z;
        assert!(p.points.iter().all(|q| (q.z - z).abs() < 1e-9));
        heights.push(z);
    }
    for i in 1..=5 {
        let want = 20.0 * i as f64 / 6.0;
        assert!(
            heights.iter().any(|z| (z - want).abs() < 1e-9),
            "no V line at v = {want}, got {heights:?}"
        );
    }
}

#[test]
fn cylinder_v_line_is_circle_r10() {
    let (s, f) = cylinder(10.0, 20.0);
    let it = iso(&s, f, params(IsoUv::V, 5));
    for p in &it.pieces {
        assert!(p.closed);
        let n = p.points.len();
        for i in 0..n {
            let (a, b) = (p.points[i], p.points[(i + 1) % n]);
            assert!((xy_radius(a) - 10.0).abs() < 1e-9);
            assert!(xy_radius(0.5 * (a + b)) >= 10.0 - 0.01, "sag too large");
        }
    }
}

#[test]
fn seam_line_drawn_once() {
    let (s, f) = cylinder(10.0, 20.0);
    let it = iso(&s, f, params(IsoUv::U, 5));
    // Die Naht liegt bei u = 0 (Punkt (10, 0)).
    let on_seam = of_dir(&it, IsoDirection::U)
        .iter()
        .filter(|p| {
            p.points
                .iter()
                .all(|q| (q.x - 10.0).abs() < 1e-9 && q.y.abs() < 1e-9)
        })
        .count();
    assert_eq!(on_seam, 1);
}

#[test]
fn sphere_lines_end_at_poles() {
    let s = k().make_sphere(10.0).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Sphere);
    let n = 4u8;
    let it = iso(&s, f, params(IsoUv::Both, n));
    let us = of_dir(&it, IsoDirection::U);
    let vs = of_dir(&it, IsoDirection::V);
    assert_eq!((us.len(), vs.len()), (4, 4));
    for p in &us {
        let (a, b) = (p.points[0], *p.points.last().unwrap());
        let poles = [DVec3::new(0.0, 0.0, 10.0), DVec3::new(0.0, 0.0, -10.0)];
        for e in [a, b] {
            assert!(poles.iter().any(|q| q.distance(e) < 1e-9), "end {e:?}");
        }
        assert!(p.points.iter().all(|q| q.is_finite()));
    }
    let mut zs: Vec<f64> = vs.iter().map(|p| p.points[0].z).collect();
    zs.sort_by(f64::total_cmp);
    for (i, z) in zs.iter().enumerate() {
        let v = -PI / 2.0 + (i + 1) as f64 * PI / (n as f64 + 1.0);
        assert!((z - 10.0 * v.sin()).abs() < 1e-9, "V line {i}: z {z}");
    }
}

fn plate_with_hole() -> (Solid, Id<Face>) {
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0)),
        holes: vec![ProfileLoop::circle(DVec2::new(10.0, 10.0), 3.0)],
    };
    let s = k().extrude(&profile, &Frame::WORLD, 5.0).unwrap();
    let f = face_where(&s, |f| {
        matches!(&f.surface, Surface::Plane { frame }
            if (frame.origin.z - 5.0).abs() < 1e-9 && frame.z.z.abs() > 0.5)
            && f.inner.len() == 1
            && f.same_sense == (f.surface.frame().z.z > 0.0)
    });
    (s, f)
}

#[test]
fn plate_hole_splits_line() {
    let (s, f) = plate_with_hole();
    let it = iso(&s, f, params(IsoUv::U, 1));
    assert_eq!(it.pieces.len(), 2, "{:?}", it.pieces.len());
    let centre = DVec3::new(10.0, 10.0, 5.0);
    let mut inner = 0;
    for p in &it.pieces {
        for e in [p.points[0], *p.points.last().unwrap()] {
            let d = e.distance(centre);
            if d < 5.0 {
                assert!((d - 3.0).abs() < 1e-6 * 20.0, "inner end at {d}");
                inner += 1;
            }
        }
    }
    assert_eq!(inner, 2);
}

#[test]
fn lines_stay_inside_face() {
    let (s, f) = plate_with_hole();
    let g = face_geom(&s, f);
    let it = iso(&s, f, params(IsoUv::Both, 7));
    assert!(!it.pieces.is_empty());
    for p in &it.pieces {
        for q in &p.points {
            assert_ne!(point_in_face(&g, *q, &tol()), Containment::Outside, "{q:?}");
        }
    }
}

fn revolved(start: DVec2, segments: Vec<Segment>) -> Solid {
    let s = k()
        .revolve(&ProfileLoop { start, segments }, &Frame::WORLD)
        .unwrap();
    validate(&s).unwrap();
    s
}

/// Ring um die Achse: Kreis r 5 im Abstand `major`, über 7/4 des Kreises.
fn ring(major: f64) -> Solid {
    let end = 1.25 * PI;
    let y = 5.0 * end.sin();
    revolved(
        DVec2::new(0.0, -5.0),
        vec![
            Segment::Line {
                to: DVec2::new(major, -5.0),
            },
            Segment::Arc {
                center: DVec2::new(major, 0.0),
                sweep: 1.75 * PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, y),
            },
        ],
    )
}

fn clamped_knots(n: usize) -> Vec<f64> {
    let inner = n - 4;
    let mut k = vec![0.0; 4];
    k.extend((1..=inner).map(|i| i as f64 / (inner + 1) as f64));
    k.extend([1.0; 4]);
    k
}

fn greville(knots: &[f64], n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0)
        .collect()
}

fn bump_surface() -> Surface {
    let (nu, nv) = (19, 8);
    let (ku, kv) = (clamped_knots(nu), clamped_knots(nv));
    let (gu, gv) = (greville(&ku, nu), greville(&kv, nv));
    let mut control = Vec::new();
    for (i, x) in gu.iter().enumerate() {
        for (j, y) in gv.iter().enumerate() {
            let z = match (i, j) {
                (4 | 5, 3 | 4) => 1.0,
                (13, 3 | 4) => 6.0,
                _ => 0.0,
            };
            control.push(DVec3::new(10.0 * x, 10.0 * y, z));
        }
    }
    let ns = NurbsSurface::new(3, 3, ku, kv, nu, nv, control, vec![1.0; nu * nv]).unwrap();
    Surface::nurbs(ns, false, false).unwrap()
}

/// Einzelne NURBS-Fläche über einem Rechteck 5 × 10 in der Ebene z = 0.
fn trimmed_bump() -> (Solid, Id<Face>) {
    let mut s = Solid::new();
    let corners = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(5.0, 10.0, 0.0),
        DVec3::new(0.0, 10.0, 0.0),
    ];
    let vs: Vec<_> = corners.iter().map(|&p| s.add_vertex(p)).collect();
    let half_edges = (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let edge = s.add_edge(
                Curve::Line {
                    origin: a,
                    dir: (b - a).normalize(),
                },
                0.0,
                (b - a).length(),
                vs[i],
                vs[(i + 1) % 4],
            );
            HalfEdge {
                edge,
                forward: true,
            }
        })
        .collect();
    let f = s.add_face(Face {
        surface: bump_surface(),
        same_sense: true,
        outer: Loop { half_edges },
        inner: vec![],
        patch: None,
        tag: None,
    });
    s.seal();
    (s, f)
}

fn assert_on_surface(s: &Solid, f: Id<Face>, it: &FaceIso) {
    let surface = &s.faces[f].surface;
    assert!(!it.pieces.is_empty());
    for p in &it.pieces {
        for q in &p.points {
            let (u, v) = surface.project(*q);
            let d = surface.point(u, v).distance(*q);
            assert!(d < 1e-6, "point {q:?} is {d} off the surface");
        }
    }
}

#[test]
fn torus_and_nurbs_points_on_surface() {
    let s = ring(15.0);
    let f = face_of_kind(&s, SurfaceKind::Torus);
    assert_on_surface(&s, f, &iso(&s, f, params(IsoUv::Both, 5)));
    let (s, f) = trimmed_bump();
    let it = iso(&s, f, params(IsoUv::Both, 5));
    assert_eq!(it.pieces.len(), 10);
    assert_on_surface(&s, f, &it);
}

#[test]
fn typ_u_and_v_alone() {
    let (s, f) = cylinder(10.0, 20.0);
    let u = iso(&s, f, params(IsoUv::U, 3));
    assert_eq!(u.pieces.len(), 3);
    assert!(u.pieces.iter().all(|p| p.dir == IsoDirection::U));
    let v = iso(&s, f, params(IsoUv::V, 3));
    assert_eq!(v.pieces.len(), 3);
    assert!(v.pieces.iter().all(|p| p.dir == IsoDirection::V));
}

#[test]
fn small_and_large_cylinder() {
    for r in [0.5, 5000.0] {
        let (s, f) = cylinder(r, 20.0);
        let it = iso(&s, f, params(IsoUv::Both, 5));
        assert_eq!(it.pieces.len(), 10);
        // Pfeilhöhe: mindestens 0,01 mm, bei großen Flächen 1e-4 der Diagonale.
        let sag = 0.01_f64.max(1e-4 * (8.0 * r * r + 400.0).sqrt());
        for p in &it.pieces {
            assert!(p.points.len() <= 4096, "{} points", p.points.len());
            let n = p.points.len();
            let last = if p.closed { n } else { n - 1 };
            for i in 0..last {
                let (a, b) = (p.points[i], p.points[(i + 1) % n]);
                assert!((xy_radius(a) - r).abs() < 1e-6 * r.max(1.0));
                assert!(xy_radius(0.5 * (a + b)) >= r - sag - 1e-9);
            }
        }
    }
}

#[test]
fn sag_scales_with_the_face_size() {
    // Eine sehr große Fläche braucht nicht Tausende Punkte je Kreis: Die Pfeilhöhe wächst mit
    // der Diagonale (1e-4), eine kleine bleibt bei 0,01 mm.
    let points = |r: f64| {
        let (s, f) = cylinder(r, 20.0);
        let it = iso(&s, f, params(IsoUv::V, 1));
        assert_eq!(it.pieces.len(), 1);
        it.pieces[0].points.len()
    };
    let (small, large) = (points(50.0), points(1.0e6));
    assert!(
        small > 64,
        "small circle keeps the fine sag: {small} points"
    );
    assert!(
        large <= 400,
        "a huge circle needs few points with a relative sag: {large}"
    );
}

#[test]
fn small_trimmed_face_gets_all_lines() {
    // Zylinder mit großem Flächenbereich, auf ein Stück von 10 × 10 mm beschnitten.
    let big = k().make_cylinder(50.0, 50.0).unwrap();
    let cutter = k().make_box(DVec3::new(10.0, 10.0, 10.0)).unwrap();
    let cutter = k()
        .transform(
            &cutter,
            &DMat4::from_translation(DVec3::new(45.0, 0.0, 20.0)),
        )
        .unwrap();
    let s = k().boolean(&big, &cutter, BoolOp::Intersection).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Cylinder);
    let patch = s.faces[f].patch.expect("curved face has a patch");
    let g = face_geom(&s, f);
    let range = planora_feature::isoparametric::iso_range(&g);
    assert!(
        (range.u.1 - range.u.0) < 0.5 * (patch.u1 - patch.u0),
        "hull {range:?} vs patch {patch:?}"
    );
    let it = iso(&s, f, params(IsoUv::Both, 5));
    assert_eq!(of_dir(&it, IsoDirection::U).len(), 5);
    assert_eq!(of_dir(&it, IsoDirection::V).len(), 5);
    for p in &it.pieces {
        for q in &p.points {
            assert!(
                q.x > 44.0 && q.x < 56.0 && q.z > 19.9 && q.z < 30.1,
                "{q:?}"
            );
        }
    }
}

#[test]
fn cancel_returns_cancelled() {
    let (s, f) = cylinder(10.0, 20.0);
    let r = face_isocurves(&s, f, params(IsoUv::Both, 5), &tol(), &|| true);
    assert_eq!(r, Err(IsoError::Cancelled));
}

#[test]
fn patch_narrower_than_hull_clips_one_direction_only() {
    // Zylinder r 10, h 20: Hülle u = voller Umlauf, v = [0, 20]. Der Flächenbereich ist in v auf
    // [5, 15] verengt (wirkt) und in u auf [0, 1] (darf bei vollem Umlauf nicht wirken).
    let (mut s, f) = cylinder(10.0, 20.0);
    s.faces[f].patch = Some(UvRect {
        u0: 0.0,
        u1: 1.0,
        v0: 5.0,
        v1: 15.0,
    });
    let it = iso(&s, f, params(IsoUv::Both, 5));
    let us = of_dir(&it, IsoDirection::U);
    let vs = of_dir(&it, IsoDirection::V);
    assert_eq!((us.len(), vs.len()), (5, 5));
    for p in &it.pieces {
        for q in &p.points {
            assert!(
                q.z >= 5.0 - 1e-9 && q.z <= 15.0 + 1e-9,
                "z {} outside patch",
                q.z
            );
        }
    }
    // V-Linien liegen gleichmäßig in (5, 15): z = 5 + 10·i/6.
    let mut zs: Vec<f64> = vs.iter().map(|p| p.points[0].z).collect();
    zs.sort_by(f64::total_cmp);
    for (i, z) in zs.iter().enumerate() {
        let want = 5.0 + 10.0 * (i + 1) as f64 / 6.0;
        assert!((z - want).abs() < 1e-9, "V line {i}: z {z}, want {want}");
        assert!(vs[i].closed);
    }
    // U-Linien laufen über den vollen Umlauf: Winkel i·2π/5, nicht auf [0, 1] gedrückt.
    let angles: Vec<f64> = us
        .iter()
        .map(|p| p.points[0].y.atan2(p.points[0].x))
        .collect();
    for i in 0..5 {
        let want = i as f64 * TAU / 5.0;
        assert!(
            angles.iter().any(|a| angle_gap(*a, want) < 1e-9),
            "no U line at u = {want}"
        );
    }
    for p in &us {
        let (a, b) = (p.points[0].z, p.points.last().unwrap().z);
        assert!(
            (a - 5.0).abs() < 1e-9 && (b - 15.0).abs() < 1e-9
                || (a - 15.0).abs() < 1e-9 && (b - 5.0).abs() < 1e-9
        );
    }
}

// ---- Krümmung der Linien (Kammstellen) -----------------------------------------------------

/// Einstellungen mit Kamm.
fn comb_params(uv: IsoUv) -> IsoParams {
    IsoParams {
        uv,
        count: 3,
        density: Some(20),
    }
}

/// Alle Kammstellen (Ort, Krümmung) der Stücke in Richtung `dir`.
fn comb_kappas(it: &FaceIso, dir: IsoDirection) -> Vec<(DVec3, f64)> {
    let pieces = of_dir(it, dir);
    assert!(!pieces.is_empty(), "pieces in {dir:?}");
    pieces
        .iter()
        .flat_map(|p| {
            p.comb
                .as_ref()
                .expect("comb piece")
                .samples
                .iter()
                .map(|s| (s.at, s.kappa))
        })
        .collect()
}

/// Jede V-Linie (v konstant) einer Drehfläche um die z-Achse ist ein Kreis um die Achse: Ihre
/// Krümmung ist `1 / Abstand von der Achse` (Torus: `1 / (major + minor·cos v)`, Kegel:
/// `1 / ρ`, Kugel: `1 / (R·cos v)`).
fn assert_v_lines_are_circles_around_z(s: &Solid, f: Id<Face>) {
    let it = iso(s, f, comb_params(IsoUv::V));
    let samples = comb_kappas(&it, IsoDirection::V);
    assert!(samples.len() >= 3);
    for (at, kappa) in samples {
        let want = 1.0 / xy_radius(at);
        assert!(
            (kappa - want).abs() < 1e-6 * want,
            "kappa {kappa} vs {want} at {at:?}"
        );
    }
}

#[test]
fn torus_v_line_kappa_is_one_over_major_plus_minor_cos_v() {
    let s = ring(15.0);
    assert_v_lines_are_circles_around_z(&s, face_of_kind(&s, SurfaceKind::Torus));
}

#[test]
fn cone_v_line_kappa_is_one_over_rho() {
    let s = k().make_cone(6.0, 10.0).unwrap();
    assert_v_lines_are_circles_around_z(&s, face_of_kind(&s, SurfaceKind::Cone));
}

#[test]
fn sphere_v_line_kappa_is_one_over_r_cos_v() {
    let s = k().make_sphere(8.0).unwrap();
    assert_v_lines_are_circles_around_z(&s, face_of_kind(&s, SurfaceKind::Sphere));
}

/// Zylinder (Mantel) mit NURBS-Fläche statt der analytischen (rational, wie aus einer Drehung).
fn nurbs_cylinder(r: f64, h: f64) -> (Solid, Id<Face>) {
    let (mut s, f) = cylinder(r, h);
    let line = NurbsCurve::new(
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![DVec3::new(r, 0.0, 0.0), DVec3::new(r, 0.0, h)],
        vec![1.0; 2],
    )
    .unwrap();
    let nurbs = NurbsSurface::revolve(&line, DVec3::ZERO, DVec3::Z, 0.0, TAU).unwrap();
    s.faces[f].surface = Surface::nurbs(nurbs, true, false).unwrap();
    s.faces[f].patch = Some(UvRect {
        u0: 0.0,
        u1: TAU,
        v0: 0.0,
        v1: 1.0,
    });
    (s, f)
}

#[test]
fn nurbs_cylinder_has_the_curvature_of_the_analytic_one() {
    // Die NURBS-Ableitungen (S_u, S_v, S_uu, S_vv aus `derivs`) müssen an den richtigen Stellen
    // stehen: V-Linien sind Kreise (1/r), U-Linien (Mantellinien) gerade.
    let r = 4.0;
    let (s, f) = nurbs_cylinder(r, 10.0);
    let (analytic, fa) = cylinder(r, 10.0);
    let it = iso(&s, f, comb_params(IsoUv::Both));
    let on_analytic = iso(&analytic, fa, comb_params(IsoUv::Both));
    for dir in [IsoDirection::U, IsoDirection::V] {
        let (n, a) = (comb_kappas(&it, dir), comb_kappas(&on_analytic, dir));
        let want = if dir == IsoDirection::V { 1.0 / r } else { 0.0 };
        for (at, kappa) in n {
            assert!(
                (kappa - want).abs() < 1e-6,
                "{dir:?}: kappa {kappa} at {at:?}"
            );
        }
        for (_, kappa) in a {
            assert!(
                (kappa - want).abs() < 1e-6,
                "{dir:?}: analytic kappa {kappa}"
            );
        }
    }
}

#[test]
fn spindle_torus_iso_lines_have_finite_teeth() {
    // Spindeltorus major 2 < minor 3 (auf der Achse bei cos v = −2/3, v ≈ ±2,30), Band
    // v ∈ [−2,2; 2,2] knapp davor, oben und unten waagerecht zur Achse geschlossen.
    let (major, minor, end) = (2.0, 3.0, 2.2_f64);
    let at = |v: f64| DVec2::new(major + minor * v.cos(), minor * v.sin());
    let s = revolved(
        DVec2::new(0.0, at(-end).y),
        vec![
            Segment::Line { to: at(-end) },
            Segment::Arc {
                center: DVec2::new(major, 0.0),
                sweep: 2.0 * end,
            },
            Segment::Line {
                to: DVec2::new(0.0, at(end).y),
            },
        ],
    );
    let f = face_of_kind(&s, SurfaceKind::Torus);
    let it = iso(&s, f, comb_params(IsoUv::Both));
    for dir in [IsoDirection::U, IsoDirection::V] {
        let samples = comb_kappas(&it, dir);
        assert!(!samples.is_empty(), "{dir:?}: comb samples");
        for (at, kappa) in samples {
            assert!(kappa.is_finite(), "{dir:?}: tooth {kappa} at {at:?}");
            assert!(at.is_finite(), "{dir:?}: tooth at {at:?}");
        }
    }
}
