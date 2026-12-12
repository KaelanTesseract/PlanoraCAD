//! 10h, Task 3: Kammstellen auf Isokurven und Kanten.

use planora_feature::{
    FaceIso, IsoParams, IsoPiece, IsoUv, curve_comb_piece, edge_comb_piece, face_isocurves,
};
use planora_kernel::*;
use planora_math::{DMat4, DQuat, DVec3, Frame, PI, TAU, Tolerance};
use planora_sketch::comb::{CombPiece, comb_drawing};

fn tol() -> Tolerance {
    Tolerance::default()
}

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn never() -> bool {
    false
}

fn combed(s: &Solid, f: Id<Face>, uv: IsoUv, count: u8, density: u32) -> FaceIso {
    let p = IsoParams {
        uv,
        count,
        density: Some(density),
    };
    face_isocurves(s, f, p, &tol(), &never).expect("isocurves")
}

fn faces_of_kind(s: &Solid, kind: SurfaceKind) -> Vec<Id<Face>> {
    s.faces
        .iter()
        .filter(|(_, f)| f.surface.kind() == kind)
        .map(|(id, _)| id)
        .collect()
}

fn face_of_kind(s: &Solid, kind: SurfaceKind) -> Id<Face> {
    faces_of_kind(s, kind)[0]
}

fn combs(it: &FaceIso) -> Vec<&CombPiece> {
    it.pieces
        .iter()
        .map(|p: &IsoPiece| p.comb.as_ref().expect("comb filled"))
        .collect()
}

/// Gedreht um eine schräge Achse und weit vom Ursprung verschoben (große Koordinaten
/// verstärken jedes Rechenrauschen).
fn tilt() -> DMat4 {
    DMat4::from_rotation_translation(
        DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7),
        DVec3::new(123.4, -567.8, 910.1),
    )
}

fn circle(r: f64) -> Curve {
    Curve::Circle {
        frame: Frame::WORLD,
        radius: r,
    }
}

fn ellipse() -> Curve {
    Curve::Ellipse {
        frame: Frame::WORLD,
        major: 10.0,
        minor: 5.0,
    }
}

fn tooth_len(t: &(DVec3, DVec3)) -> f64 {
    t.0.distance(t.1)
}

fn longest(teeth: &[(DVec3, DVec3)]) -> (DVec3, DVec3) {
    *teeth
        .iter()
        .max_by(|a, b| tooth_len(a).total_cmp(&tooth_len(b)))
        .expect("teeth")
}

#[test]
fn cylinder_v_comb_kappa_0_1() {
    let s = k().make_cylinder(10.0, 30.0).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Cylinder);
    let it = combed(&s, f, IsoUv::V, 1, 20);
    assert_eq!(it.pieces.len(), 1);
    let comb = it.pieces[0].comb.as_ref().expect("comb filled");
    assert!(comb.closed);
    assert_eq!(comb.samples.len(), 20);
    for smp in &comb.samples {
        assert!((smp.kappa - 0.1).abs() < 1e-6, "kappa {}", smp.kappa);
        let radial = DVec3::new(smp.at.x, smp.at.y, 0.0).normalize();
        assert!(smp.out.dot(radial) > 1.0 - 1e-9, "out {:?}", smp.out);
    }
}

#[test]
fn cylinder_u_comb_is_flat() {
    let s = k().make_cylinder(10.0, 30.0).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Cylinder);
    let it = combed(&s, f, IsoUv::U, 5, 20);
    let pieces = combs(&it);
    assert!(!pieces.is_empty());
    for p in &pieces {
        assert!(!p.samples.is_empty());
        for smp in &p.samples {
            assert!(smp.kappa < 1e-9, "kappa {}", smp.kappa);
        }
    }
    let d = comb_drawing(&pieces, 1.0);
    assert!(d.teeth.is_empty() && d.hulls.is_empty());
}

#[test]
fn no_comb_without_density() {
    let s = k().make_cylinder(10.0, 30.0).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Cylinder);
    let p = IsoParams {
        uv: IsoUv::Both,
        count: 3,
        density: None,
    };
    let it = face_isocurves(&s, f, p, &tol(), &never).unwrap();
    assert!(it.pieces.iter().all(|p| p.comb.is_none()));
}

/// Regel F2: Auf einer gedrehten Ebene und auf den Mantellinien eines gedrehten Zylinders
/// darf kein Rauschen der zweiten Ableitung Zähne erzeugen.
#[test]
fn tilted_plane_and_cylinder_generator_have_no_teeth() {
    let boxed = k().make_box(DVec3::new(20.0, 30.0, 40.0)).unwrap();
    let boxed = k().transform(&boxed, &tilt()).unwrap();
    let planes = faces_of_kind(&boxed, SurfaceKind::Plane);
    assert_eq!(planes.len(), 6);
    let isos: Vec<FaceIso> = planes
        .iter()
        .map(|&f| combed(&boxed, f, IsoUv::Both, 5, 20))
        .collect();
    let pieces: Vec<&CombPiece> = isos.iter().flat_map(combs).collect();
    assert!(pieces.iter().all(|p| !p.samples.is_empty()));
    let d = comb_drawing(&pieces, 1.0);
    assert!(d.teeth.is_empty(), "plane teeth: {}", d.teeth.len());

    let cyl = k().make_cylinder(10.0, 30.0).unwrap();
    let cyl = k().transform(&cyl, &tilt()).unwrap();
    let f = face_of_kind(&cyl, SurfaceKind::Cylinder);
    let it = combed(&cyl, f, IsoUv::U, 7, 20);
    let pieces = combs(&it);
    assert!(pieces.iter().all(|p| !p.samples.is_empty()));
    let d = comb_drawing(&pieces, 1.0);
    assert!(d.teeth.is_empty(), "generator teeth: {}", d.teeth.len());
}

#[test]
fn sphere_comb_has_no_nan_at_poles() {
    let s = k().make_sphere(10.0).unwrap();
    let f = face_of_kind(&s, SurfaceKind::Sphere);
    let it = combed(&s, f, IsoUv::Both, 5, 20);
    let pieces = combs(&it);
    assert!(pieces.iter().any(|p| !p.samples.is_empty()));
    for p in &pieces {
        assert!(p.length.is_finite());
        for smp in &p.samples {
            assert!(smp.at.is_finite() && smp.out.is_finite() && smp.kappa.is_finite());
        }
    }
    let d = comb_drawing(&pieces, 1.0);
    assert!(d.teeth.iter().all(|t| t.0.is_finite() && t.1.is_finite()));
}

#[test]
fn circle_edge_r5_equal_teeth_outward() {
    let p = curve_comb_piece(&circle(5.0), 0.0, TAU, 20).expect("piece");
    assert!(p.closed);
    assert_eq!(p.samples.len(), 20);
    let d = comb_drawing(&[&p], 1.0);
    assert_eq!(d.teeth.len(), 20);
    let want = 0.15 * 10.0 * PI;
    for t in &d.teeth {
        assert!((tooth_len(t) - want).abs() < 1e-9, "tooth {}", tooth_len(t));
        let dir = (t.1 - t.0).normalize();
        assert!(dir.dot(t.0.normalize()) > 1.0 - 1e-9, "inward tooth");
    }
    assert_eq!(d.hulls.len(), 1);
    assert_eq!(d.hulls[0].len(), 21);
}

#[test]
fn line_edge_has_no_teeth() {
    let line = Curve::Line {
        origin: DVec3::new(100.0, -200.0, 300.0),
        dir: DVec3::new(1.0, 2.0, 3.0).normalize(),
    };
    let p = curve_comb_piece(&line, -5.0, 37.0, 20).expect("piece");
    assert!(!p.closed);
    assert_eq!(p.samples.len(), 20);
    assert!((p.length - 42.0).abs() < 1e-9);
    let d = comb_drawing(&[&p], 1.0);
    assert!(d.teeth.is_empty() && d.hulls.is_empty());
}

#[test]
fn degenerate_curve_has_no_piece() {
    assert!(curve_comb_piece(&circle(5.0), 1.0, 1.0, 20).is_none());
    assert!(curve_comb_piece(&circle(0.0), 0.0, TAU, 20).is_none());
    assert!(curve_comb_piece(&circle(5.0), 0.0, f64::NAN, 20).is_none());
}

#[test]
fn ellipse_longest_tooth_at_major_vertex() {
    let p = curve_comb_piece(&ellipse(), 0.0, TAU, 40).expect("piece");
    let kmax = p.samples.iter().map(|s| s.kappa).fold(0.0, f64::max);
    assert!((kmax - 0.4).abs() < 1e-9, "kappa_max {kmax}");
    let d = comb_drawing(&[&p], 1.0);
    let foot = longest(&d.teeth).0;
    let gap = foot
        .distance(DVec3::new(10.0, 0.0, 0.0))
        .min(foot.distance(DVec3::new(-10.0, 0.0, 0.0)));
    assert!(gap < 1e-9, "longest tooth at {foot:?}");
}

/// Bogenlänge der Ellipse von 0 bis `t` (Simpson, fein genug für den Vergleich).
fn ellipse_arc(t: f64) -> f64 {
    let e = ellipse();
    let n = 20_000;
    let h = t / n as f64;
    let f = |x: f64| e.tangent(x).length();
    let mut sum = f(0.0) + f(t);
    for i in 1..n {
        sum += f(i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * h / 3.0
}

#[test]
fn teeth_even_in_arc_length() {
    let e = ellipse();
    let n = 40;
    let p = curve_comb_piece(&e, 0.0, TAU, n).expect("piece");
    assert_eq!(p.samples.len(), n as usize);
    let total = ellipse_arc(TAU);
    assert!((p.length - total).abs() < 1e-9 * total);
    let s: Vec<f64> = p
        .samples
        .iter()
        .map(|smp| ellipse_arc(e.project(smp.at).rem_euclid(TAU)))
        .collect();
    let step = p.length / n as f64;
    for w in s.windows(2) {
        assert!(
            ((w[1] - w[0]) - step).abs() < 0.01 * step,
            "gap {}",
            w[1] - w[0]
        );
    }
    // über die Naht zurück zur ersten Stelle
    let last = total - s[s.len() - 1] + s[0];
    assert!((last - step).abs() < 0.01 * step);
}

fn same_set(a: &[(DVec3, DVec3)], b: &[(DVec3, DVec3)]) {
    assert_eq!(a.len(), b.len());
    for t in a {
        let hit = b
            .iter()
            .any(|u| t.0.distance(u.0) < 1e-9 && t.1.distance(u.1) < 1e-9);
        assert!(hit, "tooth {t:?} missing");
    }
}

#[test]
fn reversed_edge_range_works() {
    let e = ellipse();
    let fwd = curve_comb_piece(&e, 0.3, 2.0, 10).expect("piece");
    let rev = curve_comb_piece(&e, 2.0, 0.3, 10).expect("piece");
    assert!((fwd.length - rev.length).abs() < 1e-9);
    let (a, b) = (comb_drawing(&[&fwd], 1.0), comb_drawing(&[&rev], 1.0));
    assert_eq!(a.teeth.len(), 10);
    same_set(&a.teeth, &b.teeth);

    let fwd = curve_comb_piece(&e, 0.0, TAU, 16).expect("piece");
    let rev = curve_comb_piece(&e, TAU, 0.0, 16).expect("piece");
    assert!(fwd.closed && rev.closed);
    same_set(
        &comb_drawing(&[&fwd], 1.0).teeth,
        &comb_drawing(&[&rev], 1.0).teeth,
    );
}

#[test]
fn edge_comb_piece_reads_the_edge() {
    let s = k().make_cylinder(5.0, 10.0).unwrap();
    let (id, e) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Circle { .. }))
        .expect("circle edge");
    let p = edge_comb_piece(&s, id, 20).expect("piece");
    let q = curve_comb_piece(&e.curve, e.t0, e.t1, 20).expect("piece");
    assert_eq!(p, q);
    assert!(p.samples.iter().all(|s| (s.kappa - 0.2).abs() < 1e-9));
}

#[test]
fn large_and_small_longest_tooth() {
    for r in [0.5, 5000.0] {
        let p = curve_comb_piece(&circle(r), 0.0, TAU, 20).expect("piece");
        for scale in [1.0, 2.5] {
            let d = comb_drawing(&[&p], scale);
            let want = 0.15 * TAU * r * scale;
            let got = tooth_len(&longest(&d.teeth));
            assert!((got - want).abs() < 1e-9 * want, "r {r}: {got} vs {want}");
        }
    }
}

/// P3-21: Eine gerade NURBS-Kante (Grad 3, 32 Steuerpunkte auf 1 mm) mit Rauschen 1e-12 in den
/// Steuerpunkten trägt keine Zähne: Krümmungen unter `1e-6 / L` zählen als null.
#[test]
fn straight_nurbs_edge_has_no_teeth() {
    let n = 32;
    let inner = n - 4;
    let mut knots = vec![0.0; 4];
    knots.extend((1..=inner).map(|i| i as f64 / (inner + 1) as f64));
    knots.extend([1.0; 4]);
    let control: Vec<DVec3> = (0..n)
        .map(|i| {
            let noise = if i % 2 == 0 { 1e-12 } else { -1e-12 };
            DVec3::new(i as f64 / (n - 1) as f64, noise, -noise)
        })
        .collect();
    let curve = Curve::nurbs(
        planora_math::nurbs::NurbsCurve::new(3, knots, control, vec![1.0; n]).expect("nurbs"),
    );
    let p = curve_comb_piece(&curve, 0.0, 1.0, 50).expect("piece");
    assert!((p.length - 1.0).abs() < 1e-6, "length {}", p.length);
    let d = comb_drawing(&[&p], 10.0);
    assert!(
        d.teeth.is_empty() && d.hulls.is_empty(),
        "{} noise teeth",
        d.teeth.len()
    );
}
