//! Genaue Masseneigenschaften (Spec §10, §13) gegen geschlossene Formeln: Volumen, Fläche,
//! Schwerpunkt, Trägheitstensor, Hauptachsen und Begrenzungsrahmen bei Genauigkeit „Hoch“.

use planora_kernel::boolean::BoolOp;
use planora_kernel::primitives::{make_box, make_cylinder, make_sphere};
use planora_kernel::{
    AnalyticKernel, Curve, Edge, Face, HalfEdge, Kernel, Loop, Profile, ProfileLoop, Segment,
    Solid, Surface, Vertex, extrude, revolve,
};
use planora_material::{Accuracy, builtin};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat3, DMat4, DQuat, DVec2, DVec3, Frame, PI, TAU, Tolerance};
use planora_measure::{BodyMass, MassError, face_area, mass_properties};
use planora_mesh::Mesh;
use std::cell::Cell;
use std::sync::Arc;

fn tol() -> Tolerance {
    Tolerance::default()
}

fn high() -> f64 {
    Accuracy::High.tolerance()
}

fn never() -> bool {
    false
}

/// Masseneigenschaften bei „Hoch“; das Ziel muss erreicht sein.
fn mass(s: &Solid) -> BodyMass {
    let m = mass_properties(s, high(), &never).expect("Masseneigenschaften");
    assert!(m.reached, "Genauigkeit nicht erreicht");
    m
}

/// `|a − b| ≤ 1e-8 · scale`.
fn near(a: f64, b: f64, scale: f64, what: &str) {
    let lim = high() * scale.abs();
    assert!(
        (a - b).abs() <= lim,
        "{what}: {a} statt {b} (Abweichung {:e}, relativ {:e})",
        (a - b).abs(),
        (a - b).abs() / scale.abs()
    );
}

fn rel(a: f64, b: f64, what: &str) {
    near(a, b, b, what);
}

fn vec_near(a: DVec3, b: DVec3, scale: f64, what: &str) {
    for i in 0..3 {
        near(a[i], b[i], scale, &format!("{what}[{i}]"));
    }
}

/// Tensor komponentenweise bis 1e-8 · Spur.
fn tensor_near(a: DMat3, b: DMat3, what: &str) {
    let scale = b.x_axis.x + b.y_axis.y + b.z_axis.z;
    for c in 0..3 {
        for r in 0..3 {
            near(
                a.col(c)[r],
                b.col(c)[r],
                scale,
                &format!("{what}[{r}][{c}]"),
            );
        }
    }
}

fn diag(x: f64, y: f64, z: f64) -> DMat3 {
    DMat3::from_diagonal(DVec3::new(x, y, z))
}

fn trace(m: DMat3) -> f64 {
    m.x_axis.x + m.y_axis.y + m.z_axis.z
}

/// Deviationsmomente betragsmäßig ≤ 1e-8 · Spur (Fusion-Forumfehler „Würfel nicht diagonal“).
fn off_diagonal_vanish(m: DMat3) {
    let t = trace(m);
    for (r, c) in [(0, 1), (0, 2), (1, 2)] {
        assert!(
            m.col(c)[r].abs() <= high() * t && m.col(r)[c].abs() <= high() * t,
            "Deviationsmoment [{r}][{c}] = {:e} bei Spur {t}",
            m.col(c)[r]
        );
    }
}

fn kernel() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn moved(s: &Solid, m: DMat4) -> Solid {
    kernel().transform(s, &m).unwrap()
}

// ---------------------------------------------------------------------------------------------
// Grundkörper
// ---------------------------------------------------------------------------------------------

#[test]
fn box_10_20_30() {
    let s = make_box(DVec3::new(10.0, 20.0, 30.0), &tol()).unwrap();
    let m = mass(&s);
    rel(m.volume, 6000.0, "Volumen");
    rel(m.area, 2200.0, "Fläche");
    vec_near(m.centroid, DVec3::new(5.0, 10.0, 15.0), 30.0, "Schwerpunkt");
    let want = diag(650_000.0, 500_000.0, 250_000.0);
    tensor_near(m.inertia_cm, want, "Tensor");
    off_diagonal_vanish(m.inertia_cm);
    vec_near(m.bbox.0, DVec3::ZERO, 30.0, "Rahmen min");
    vec_near(m.bbox.1, DVec3::new(10.0, 20.0, 30.0), 30.0, "Rahmen max");
    // Hauptachsen: aufsteigend z, y, x
    let (moments, axes) = m.principal();
    rel(moments[0], 250_000.0, "I1");
    rel(moments[1], 500_000.0, "I2");
    rel(moments[2], 650_000.0, "I3");
    for (a, want) in axes.iter().zip([DVec3::Z, DVec3::Y, DVec3::X]) {
        vec_near(*a, want, 1.0, "Hauptachse");
    }
}

#[test]
fn cylinder_r5_h10() {
    let s = make_cylinder(5.0, 10.0, &tol()).unwrap();
    let m = mass(&s);
    let v = PI * 25.0 * 10.0;
    rel(m.volume, v, "Volumen");
    rel(m.area, 2.0 * PI * 5.0 * 10.0 + 2.0 * PI * 25.0, "Fläche");
    vec_near(m.centroid, DVec3::new(0.0, 0.0, 5.0), 10.0, "Schwerpunkt");
    let ixx = v * (3.0 * 25.0 + 100.0) / 12.0;
    tensor_near(m.inertia_cm, diag(ixx, ixx, v * 25.0 / 2.0), "Tensor");
    vec_near(m.bbox.0, DVec3::new(-5.0, -5.0, 0.0), 10.0, "Rahmen min");
    vec_near(m.bbox.1, DVec3::new(5.0, 5.0, 10.0), 10.0, "Rahmen max");
}

#[test]
fn sphere_r5() {
    let s = make_sphere(5.0, &tol()).unwrap();
    let m = mass(&s);
    let v = 4.0 / 3.0 * PI * 125.0;
    rel(m.volume, v, "Volumen");
    rel(m.area, 4.0 * PI * 25.0, "Fläche");
    vec_near(m.centroid, DVec3::ZERO, 5.0, "Schwerpunkt");
    let i = 2.0 / 5.0 * v * 25.0;
    tensor_near(m.inertia_cm, diag(i, i, i), "Tensor");
    off_diagonal_vanish(m.inertia_cm);
    vec_near(m.bbox.0, DVec3::splat(-5.0), 5.0, "Rahmen min");
    vec_near(m.bbox.1, DVec3::splat(5.0), 5.0, "Rahmen max");
}

/// Kegelstumpf R 5 unten, r 3 oben, Höhe 10 (Rotation eines Trapezes).
#[test]
fn cone_frustum() {
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(5.0, 0.0),
            },
            Segment::Line {
                to: DVec2::new(3.0, 10.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    };
    let s = revolve(&chain, &Frame::WORLD, &tol()).unwrap();
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Cone { .. })),
        "Kegelfläche"
    );
    let m = mass(&s);
    let (r1, r2, h) = (5.0f64, 3.0f64, 10.0f64);
    let v = PI * h / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2);
    rel(m.volume, v, "Volumen");
    let slant = ((r1 - r2).powi(2) + h * h).sqrt();
    rel(
        m.area,
        PI * (r1 + r2) * slant + PI * (r1 * r1 + r2 * r2),
        "Fläche",
    );
    let zc = h * (r1 * r1 + 2.0 * r1 * r2 + 3.0 * r2 * r2) / (4.0 * (r1 * r1 + r1 * r2 + r2 * r2));
    vec_near(m.centroid, DVec3::new(0.0, 0.0, zc), 10.0, "Schwerpunkt");
    // Izz = π h (R⁵ − r⁵) / (10 (R − r)); Ixx am Boden = Izz/2 + π ∫ ρ(z)² z² dz
    let izz = PI * h * (r1.powi(5) - r2.powi(5)) / (10.0 * (r1 - r2));
    // ρ(z) = 5 − 0,2 z: ∫₀¹⁰ (25 − 2z + 0,04 z²) z² dz
    let rho2_z2 = 25.0 * 1000.0 / 3.0 - 2.0 * 10_000.0 / 4.0 + 0.04 * 100_000.0 / 5.0;
    let ixx = izz / 2.0 + PI * rho2_z2 - v * zc * zc;
    tensor_near(m.inertia_cm, diag(ixx, ixx, izz), "Tensor");
}

/// Torus R 10, r 2 als eine Fläche mit zwei Nähten durch eine Ecke (wie ein STEP-Ring).
fn torus_ring(major: f64, minor: f64) -> Solid {
    let mut s = Solid::default();
    let a = s.vertices.push(Vertex {
        point: DVec3::new(major + minor, 0.0, 0.0),
    });
    // v = 0: Kreis in der xy-Ebene (u läuft)
    let big = s.edges.push(Edge {
        curve: Curve::Circle {
            frame: Frame::WORLD,
            radius: major + minor,
        },
        t0: 0.0,
        t1: TAU,
        start: a,
        end: a,
    });
    // u = 0: Rohrkreis in der xz-Ebene (v läuft)
    let tube = s.edges.push(Edge {
        curve: Curve::Circle {
            frame: Frame {
                origin: DVec3::new(major, 0.0, 0.0),
                x: DVec3::X,
                y: DVec3::Z,
                z: DVec3::NEG_Y,
            },
            radius: minor,
        },
        t0: 0.0,
        t1: TAU,
        start: a,
        end: a,
    });
    let h = |edge, forward| HalfEdge { edge, forward };
    s.faces.push(Face {
        surface: Surface::Torus {
            frame: Frame::WORLD,
            major,
            minor,
        },
        same_sense: true,
        outer: Loop {
            half_edges: vec![h(big, true), h(tube, true), h(big, false), h(tube, false)],
        },
        inner: vec![],
        patch: None,
        tag: None,
    });
    s.seal();
    s
}

#[test]
fn torus_r10_r2() {
    let s = torus_ring(10.0, 2.0);
    let m = mass(&s);
    let v = 2.0 * PI * PI * 10.0 * 4.0;
    rel(m.volume, v, "Volumen");
    rel(m.area, 4.0 * PI * PI * 10.0 * 2.0, "Fläche");
    vec_near(m.centroid, DVec3::ZERO, 12.0, "Schwerpunkt");
    let izz = v * (100.0 + 0.75 * 4.0);
    let ixx = v * (50.0 + 5.0 / 8.0 * 4.0);
    tensor_near(m.inertia_cm, diag(ixx, ixx, izz), "Tensor");
    vec_near(m.bbox.0, DVec3::new(-12.0, -12.0, -2.0), 12.0, "Rahmen min");
    vec_near(m.bbox.1, DVec3::new(12.0, 12.0, 2.0), 12.0, "Rahmen max");
}

// ---------------------------------------------------------------------------------------------
// Beschnittene Flächen, Freiform
// ---------------------------------------------------------------------------------------------

fn plate_with_hole_solid() -> Solid {
    let plate = make_box(DVec3::new(100.0, 100.0, 10.0), &tol()).unwrap();
    let hole = kernel().make_cylinder(10.0, 30.0).unwrap();
    let hole = moved(
        &hole,
        DMat4::from_translation(DVec3::new(50.0, 50.0, -10.0)),
    );
    kernel().boolean(&plate, &hole, BoolOp::Difference).unwrap()
}

#[test]
fn plate_with_hole() {
    let s = plate_with_hole_solid();
    let m = mass(&s);
    let v = 100_000.0 - PI * 1000.0;
    rel(m.volume, v, "Volumen");
    rel(
        m.area,
        2.0 * (10_000.0 - PI * 100.0) + 4.0 * 1000.0 + TAU * 10.0 * 10.0,
        "Fläche",
    );
    vec_near(
        m.centroid,
        DVec3::new(50.0, 50.0, 5.0),
        100.0,
        "Schwerpunkt",
    );
    // Quader minus Zylinder, beide um denselben Schwerpunkt
    let (vb, vc) = (100_000.0, PI * 1000.0);
    let ixx = vb * (10_000.0 + 100.0) / 12.0 - vc * (3.0 * 100.0 + 100.0) / 12.0;
    let izz = vb * 20_000.0 / 12.0 - vc * 100.0 / 2.0;
    tensor_near(m.inertia_cm, diag(ixx, ixx, izz), "Tensor");
}

/// Rotationskörper, dessen Mantel aus einer Bézier-Kurve (5,0) → (8,5) → (5,10) entsteht
/// (Freiformfläche): Pappus mit `x(t) = 5 + a`, `a = 6t(1 − t)`, `y = 10t`.
#[test]
fn revolved_nurbs_profile_matches_pappus() {
    let bezier = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(8.0, 5.0, 0.0),
            DVec3::new(5.0, 10.0, 0.0),
        ],
        vec![1.0; 3],
    )
    .unwrap();
    let chain = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            Segment::Line {
                to: DVec2::new(5.0, 0.0),
            },
            Segment::Nurbs {
                curve: Arc::new(bezier),
            },
            Segment::Line {
                to: DVec2::new(0.0, 10.0),
            },
        ],
    };
    let s = revolve(&chain, &Frame::WORLD, &tol()).unwrap();
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_))),
        "Freiformmantel"
    );
    let m = mass(&s);
    // Momente des Profils: ∫a = 1, ∫a² = 6/5, ∫a³ = 54/35, ∫a⁴ = 72/35 (t von 0 bis 1)
    let (a1, a2, a3, a4) = (1.0, 1.2, 54.0 / 35.0, 72.0 / 35.0);
    // ∬ x dA: Rechteck 125 + Bauch 5 (10 ∫a + ∫a²)
    let x1 = 125.0 + 5.0 * (10.0 * a1 + a2);
    // ∬ x³ dA: Rechteck 10·5⁴/4 + Bauch 2,5 ∫ (500a + 150a² + 20a³ + a⁴)
    let x3 = 1562.5 + 2.5 * (500.0 * a1 + 150.0 * a2 + 20.0 * a3 + a4);
    rel(m.volume, TAU * x1, "Volumen (Pappus)");
    rel(m.inertia_cm.z_axis.z, TAU * x3, "Izz");
    // Symmetrisch in z um 5 (Bauch symmetrisch zu t = ½)
    vec_near(m.centroid, DVec3::new(0.0, 0.0, 5.0), 10.0, "Schwerpunkt");
    off_diagonal_vanish(m.inertia_cm);
}

/// Geschlossenes Freiform-Profil (rationaler B-Spline Grad 2, sternförmig um den Ursprung).
fn blob() -> NurbsCurve {
    let radii = [10.0, 7.0, 9.0, 6.0, 10.0, 8.0, 7.0, 9.0];
    let mut control: Vec<DVec3> = radii
        .iter()
        .enumerate()
        .map(|(k, r)| {
            let a = k as f64 * TAU / 8.0;
            DVec3::new(r * a.cos(), r * a.sin(), 0.0)
        })
        .collect();
    control.push(control[0]);
    let n = control.len();
    let mut knots = vec![0.0; 3];
    knots.extend((1..n - 2).map(|i| i as f64 / (n - 2) as f64));
    knots.extend([1.0; 3]);
    let weights = vec![1.0, 1.3, 0.8, 1.1, 1.0, 0.9, 1.2, 1.0, 1.0];
    NurbsCurve::new(2, knots, control, weights).unwrap()
}

fn blob_solid(h: f64) -> Solid {
    let profile = Profile {
        outer: ProfileLoop::nurbs_loop(blob()).unwrap(),
        holes: vec![],
    };
    extrude(&profile, &Frame::WORLD, h, &tol()).unwrap()
}

/// Sehr feines Netz desselben Körpers: Profil gleichmäßig im Parameter abgetastet, Prisma mit
/// Deckeln als Fächer um den Ursprung.
fn blob_mesh(h: f64, n: usize) -> Mesh {
    let c = blob();
    let (t0, t1) = c.domain();
    let mut positions = Vec::new();
    for k in 0..n {
        let p = c.point(t0 + (t1 - t0) * k as f64 / n as f64);
        positions.push(DVec3::new(p.x, p.y, 0.0));
        positions.push(DVec3::new(p.x, p.y, h));
    }
    let (b0, b1) = (positions.len() as u32, positions.len() as u32 + 1);
    positions.push(DVec3::ZERO);
    positions.push(DVec3::new(0.0, 0.0, h));
    let mut indices = Vec::new();
    for k in 0..n {
        let (a, b) = (2 * k as u32, 2 * ((k + 1) % n) as u32);
        // Mantel nach außen (Profil gegen den Uhrzeigersinn)
        indices.extend([a, b, b + 1, a, b + 1, a + 1]);
        indices.extend([b0, b, a]);
        indices.extend([b1, a + 1, b + 1]);
        let (pa, pb) = (positions[a as usize], positions[b as usize]);
        assert!(pa.x * pb.y - pa.y * pb.x > 0.0, "Profil nicht sternförmig");
    }
    Mesh {
        positions,
        indices,
        ..Mesh::default()
    }
}

#[test]
fn freeform_against_fine_mesh() {
    let h = 6.0;
    let s = blob_solid(h);
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_))),
        "Freiformmantel"
    );
    let m = mass(&s);
    let net = planora_mesh::mass_properties(&blob_mesh(h, 1 << 15));
    assert!(net.closed, "Vergleichsnetz geschlossen");
    let r = |a: f64, b: f64, what: &str| {
        assert!(
            (a - b).abs() <= 1e-6 * b.abs(),
            "{what}: {a} statt {b} ({:e})",
            (a - b).abs() / b.abs()
        );
    };
    r(m.volume, net.volume, "Volumen");
    r(m.area, net.surface_area, "Fläche");
    let scale = (m.volume).cbrt();
    for i in 0..3 {
        assert!(
            (m.centroid[i] - net.centroid[i]).abs() <= 1e-6 * scale,
            "Schwerpunkt {i}: {} statt {}",
            m.centroid[i],
            net.centroid[i]
        );
    }
    let t = trace(net.inertia_cm);
    for c in 0..3 {
        for row in 0..3 {
            let (a, b) = (m.inertia_cm.col(c)[row], net.inertia_cm.col(c)[row]);
            assert!(
                (a - b).abs() <= 1e-6 * t,
                "Tensor [{row}][{c}]: {a} statt {b}"
            );
        }
    }
}

/// Dasselbe Freiform-Prisma gegen den Greenschen Satz über die genaue Profilkurve (1e-8).
#[test]
fn freeform_prism_matches_green_on_the_profile() {
    let h = 6.0;
    let m = mass(&blob_solid(h));
    let c = blob();
    // ∮ über die Kurve, je Knotenabschnitt 400 Gauß-Punkte (Mittelpunktregel genügt nicht:
    // Simpson zusammengesetzt, glatt je Abschnitt)
    let knots: Vec<f64> = {
        let mut k: Vec<f64> = c.knots().knots().to_vec();
        k.dedup();
        k
    };
    let (mut a, mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for w in knots.windows(2) {
        let n = 2000;
        let hstep = (w[1] - w[0]) / n as f64;
        for k in 0..=n {
            let t = w[0] + hstep * k as f64;
            let wt = if k == 0 || k == n {
                1.0
            } else if k % 2 == 1 {
                4.0
            } else {
                2.0
            } * hstep
                / 3.0;
            let p = c.point(t);
            let d = c.tangent(t);
            let (x, y, dx, dy) = (p.x, p.y, d.x, d.y);
            a += wt * 0.5 * (x * dy - y * dx);
            sx += wt * 0.5 * x * x * dy;
            sy += wt * -0.5 * y * y * dx;
            sxx += wt * x * x * x * dy / 3.0;
            syy += wt * -y * y * y * dx / 3.0;
            sxy += wt * 0.5 * x * x * y * dy;
        }
    }
    let v = a * h;
    rel(m.volume, v, "Volumen");
    let cen = DVec3::new(sx / a, sy / a, h / 2.0);
    vec_near(m.centroid, cen, 10.0, "Schwerpunkt");
    // Zweite Momente am Schwerpunkt
    let cxx = h * sxx - v * cen.x * cen.x;
    let cyy = h * syy - v * cen.y * cen.y;
    let czz = a * h * h * h / 12.0;
    let cxy = h * sxy - v * cen.x * cen.y;
    let want = DMat3::from_cols(
        DVec3::new(cyy + czz, -cxy, 0.0),
        DVec3::new(-cxy, cxx + czz, 0.0),
        DVec3::new(0.0, 0.0, cxx + cyy),
    );
    tensor_near(m.inertia_cm, want, "Tensor");
}

// ---------------------------------------------------------------------------------------------
// Lage, Drehung, mehrere Körper
// ---------------------------------------------------------------------------------------------

#[test]
fn far_from_origin_same_as_at_origin() {
    let s = make_box(DVec3::new(10.0, 20.0, 30.0), &tol()).unwrap();
    let base = mass(&s);
    let shift = DVec3::splat(50_000.0);
    let far = mass(&moved(&s, DMat4::from_translation(shift)));
    rel(far.volume, base.volume, "Volumen");
    rel(far.area, base.area, "Fläche");
    vec_near(far.centroid - shift, base.centroid, 30.0, "Schwerpunkt");
    tensor_near(far.inertia_cm, base.inertia_cm, "Tensor");
    off_diagonal_vanish(far.inertia_cm);
    vec_near(far.bbox.0 - shift, base.bbox.0, 30.0, "Rahmen min");
    vec_near(far.bbox.1 - shift, base.bbox.1, 30.0, "Rahmen max");
    // Auch eine gekrümmte Fläche weit draußen
    let cyl = make_cylinder(5.0, 10.0, &tol()).unwrap();
    let near_m = mass(&cyl);
    let far_m = mass(&moved(&cyl, DMat4::from_translation(shift)));
    rel(far_m.volume, near_m.volume, "Zylinder Volumen");
    tensor_near(far_m.inertia_cm, near_m.inertia_cm, "Zylinder Tensor");
}

#[test]
fn rotated_box_principal_axes() {
    let s = make_box(DVec3::new(10.0, 20.0, 30.0), &tol()).unwrap();
    let q = DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    let m = mass(&moved(
        &s,
        DMat4::from_translation(DVec3::new(3.0, -4.0, 5.0)) * DMat4::from_quat(q),
    ));
    rel(m.volume, 6000.0, "Volumen");
    let (moments, axes) = m.principal();
    rel(moments[0], 250_000.0, "I1");
    rel(moments[1], 500_000.0, "I2");
    rel(moments[2], 650_000.0, "I3");
    for (a, unit) in axes.iter().zip([DVec3::Z, DVec3::Y, DVec3::X]) {
        let want = q * unit;
        let d = a.dot(want).abs();
        assert!((d - 1.0).abs() <= 1e-8, "Hauptachse {a} statt ±{want}");
        // Vorzeichen: größte Komponente positiv
        let big = (0..3)
            .max_by(|i, j| a[*i].abs().total_cmp(&a[*j].abs()))
            .unwrap();
        assert!(a[big] > 0.0, "Vorzeichen von {a}");
    }
    // Rahmen eines gedrehten Quaders: Ecken
    let corners: Vec<DVec3> = (0..8)
        .map(|k| {
            let p = DVec3::new(
                if k & 1 == 0 { 0.0 } else { 10.0 },
                if k & 2 == 0 { 0.0 } else { 20.0 },
                if k & 4 == 0 { 0.0 } else { 30.0 },
            );
            q * p + DVec3::new(3.0, -4.0, 5.0)
        })
        .collect();
    let lo = corners.iter().fold(DVec3::INFINITY, |a, p| a.min(*p));
    let hi = corners.iter().fold(DVec3::NEG_INFINITY, |a, p| a.max(*p));
    vec_near(m.bbox.0, lo, 30.0, "Rahmen min");
    vec_near(m.bbox.1, hi, 30.0, "Rahmen max");
}

#[test]
fn combine_two_materials() {
    let cube = make_box(DVec3::splat(10.0), &tol()).unwrap();
    let steel = mass(&cube);
    let pla = mass(&moved(
        &cube,
        DMat4::from_translation(DVec3::new(20.0, 0.0, 0.0)),
    ));
    // g/mm³ aus der Bibliothek (kg/m³ · 1e-6)
    let rho_steel = builtin("steel").unwrap().density_g_cm3() * 1e-3;
    let rho_pla = builtin("pla").unwrap().density_g_cm3() * 1e-3;
    let (all, total) = BodyMass::combine(&[(steel, rho_steel), (pla, rho_pla)]);
    let (m1, m2) = (1000.0 * rho_steel, 1000.0 * rho_pla);
    rel(total, m1 + m2, "Masse");
    rel(all.volume, 2000.0, "Volumen");
    rel(all.area, 1200.0, "Fläche");
    let cx = (m1 * 5.0 + m2 * 25.0) / (m1 + m2);
    vec_near(all.centroid, DVec3::new(cx, 5.0, 5.0), 30.0, "Schwerpunkt");
    // Steiner: je Würfel m·a²/6 am eigenen Schwerpunkt, dazu m·d² quer zur x-Achse
    let own = |m: f64| m * 100.0 / 6.0;
    let (d1, d2) = (cx - 5.0, 25.0 - cx);
    let ixx = own(m1) + own(m2);
    let iyy = ixx + m1 * d1 * d1 + m2 * d2 * d2;
    // Massentensor = mittlere Dichte · Tensor des Ergebnisses
    let mean = total / all.volume;
    tensor_near(all.inertia_cm * mean, diag(ixx, iyy, iyy), "Tensor");
    // Auch am Ursprung: Steiner mit der Masse über die mittlere Dichte
    let at0 = all.inertia_at(DVec3::ZERO) * mean;
    let want0 = diag(ixx, iyy, iyy)
        + (m1 + m2)
            * (DMat3::IDENTITY * all.centroid.length_squared()
                - DMat3::from_cols(
                    all.centroid * all.centroid.x,
                    all.centroid * all.centroid.y,
                    all.centroid * all.centroid.z,
                ));
    tensor_near(at0, want0, "Tensor am Ursprung");
    vec_near(all.bbox.0, DVec3::ZERO, 30.0, "Rahmen min");
    vec_near(all.bbox.1, DVec3::new(30.0, 10.0, 10.0), 30.0, "Rahmen max");
    assert!(all.reached);
}

#[test]
fn inertia_at_is_steiner() {
    let m = mass(&make_box(DVec3::new(10.0, 20.0, 30.0), &tol()).unwrap());
    // Am Ursprung (Ecke): Ixx = V (b² + c²)/3, Ixy = −V a b / 4
    let i = m.inertia_at(DVec3::ZERO);
    let v = 6000.0;
    let want = DMat3::from_cols(
        DVec3::new(
            v * (400.0 + 900.0) / 3.0,
            -v * 200.0 / 4.0,
            -v * 300.0 / 4.0,
        ),
        DVec3::new(
            -v * 200.0 / 4.0,
            v * (100.0 + 900.0) / 3.0,
            -v * 600.0 / 4.0,
        ),
        DVec3::new(
            -v * 300.0 / 4.0,
            -v * 600.0 / 4.0,
            v * (100.0 + 400.0) / 3.0,
        ),
    );
    tensor_near(i, want, "Tensor an der Ecke");
}

// ---------------------------------------------------------------------------------------------
// Pole, Nähte, Beschnitt; Fläche wie `face_area`; Abbruch
// ---------------------------------------------------------------------------------------------

fn tilted_cut(solid: &Solid, d: f64) -> Solid {
    let block = make_box(DVec3::splat(80.0), &tol()).unwrap();
    let place = DMat4::from_rotation_x(30f64.to_radians())
        * DMat4::from_translation(DVec3::new(-40.0, -40.0, d));
    kernel()
        .boolean(solid, &moved(&block, place), BoolOp::Difference)
        .unwrap()
}

fn sphere_with_bore() -> Solid {
    let sphere = make_sphere(7.0, &tol()).unwrap();
    let bore = kernel().make_cylinder(2.0, 20.0).unwrap();
    let bore = moved(&bore, DMat4::from_translation(DVec3::new(0.0, 0.0, -10.0)));
    kernel()
        .boolean(&sphere, &bore, BoolOp::Difference)
        .unwrap()
}

#[test]
fn sphere_poles_and_seams_integrate() {
    // Volle Kugel: Pole und Naht im Parameterraum
    let m = mass(&make_sphere(7.0, &tol()).unwrap());
    rel(m.volume, 4.0 / 3.0 * PI * 343.0, "Kugel");
    assert!(m.inertia_cm.to_cols_array().iter().all(|x| x.is_finite()));
    // Bohrung durch beide Pole: Kugel minus Zylinder minus zwei Kappen
    let m = mass(&sphere_with_bore());
    let (r, a) = (7.0f64, 2.0f64);
    let half = (r * r - a * a).sqrt();
    let cap = |h: f64| PI * h * h * (3.0 * r - h) / 3.0;
    let v = 4.0 / 3.0 * PI * r.powi(3) - PI * a * a * 2.0 * half - 2.0 * cap(r - half);
    rel(m.volume, v, "Kugel mit Bohrung");
    vec_near(m.centroid, DVec3::ZERO, 7.0, "Schwerpunkt mit Bohrung");
    // Gekippter Schnitt: Rand im Parameterraum gekrümmt, Kappe der Höhe R − d fehlt
    let d = 3.0;
    let m = mass(&tilted_cut(&make_sphere(7.0, &tol()).unwrap(), d));
    let h = r - d;
    rel(
        m.volume,
        4.0 / 3.0 * PI * r.powi(3) - cap(h),
        "Kugel gekippt geschnitten",
    );
    // Schwerpunkt liegt auf der gekippten Normale, Abstand aus den Momenten der Kappe
    let n = DMat3::from_rotation_x(30f64.to_radians()) * DVec3::Z;
    // ∫ (x·n) dV der Kappe = π ∫_d^R s (R² − s²) ds
    let moment = PI * (r * r * (r * r - d * d) / 2.0 - (r.powi(4) - d.powi(4)) / 4.0);
    vec_near(
        m.centroid,
        n * (-moment / m.volume),
        7.0,
        "Schwerpunkt gekippt",
    );
}

#[test]
fn face_area_unchanged() {
    let solids = [
        make_box(DVec3::new(10.0, 20.0, 30.0), &tol()).unwrap(),
        make_cylinder(5.0, 10.0, &tol()).unwrap(),
        make_sphere(7.0, &tol()).unwrap(),
        sphere_with_bore(),
        plate_with_hole_solid(),
        tilted_cut(&make_sphere(7.0, &tol()).unwrap(), 3.0),
        blob_solid(6.0),
        torus_ring(10.0, 2.0),
    ];
    for s in &solids {
        let sum: f64 = s.faces.iter().map(|(id, _)| face_area(s, id)).sum();
        let m = mass(s);
        assert!(
            (m.area - sum).abs() <= 1e-9 * sum,
            "Fläche {} statt Summe face_area {sum}",
            m.area
        );
    }
}

#[test]
fn cancel_stops() {
    let s = plate_with_hole_solid();
    let yes = || true;
    assert_eq!(
        mass_properties(&s, high(), &yes).unwrap_err(),
        MassError::Cancelled
    );
    // Abbruch mitten in der Rechnung
    let calls = Cell::new(0usize);
    let later = || {
        calls.set(calls.get() + 1);
        calls.get() > 3
    };
    assert_eq!(
        mass_properties(&s, high(), &later).unwrap_err(),
        MassError::Cancelled
    );
}

#[test]
fn open_shell_is_not_solid() {
    let mut s = make_box(DVec3::splat(10.0), &tol()).unwrap();
    let n = s.faces.len();
    s.faces.truncate(n - 1);
    assert_eq!(
        mass_properties(&s, high(), &never).unwrap_err(),
        MassError::NotSolid
    );
    assert_eq!(
        mass_properties(&Solid::default(), high(), &never).unwrap_err(),
        MassError::NotSolid
    );
}

#[test]
fn lower_accuracy_is_close_and_reached() {
    let s = tilted_cut(&make_sphere(7.0, &tol()).unwrap(), 3.0);
    let exact = mass(&s);
    for acc in [Accuracy::Low, Accuracy::Medium, Accuracy::VeryHigh] {
        let m = mass_properties(&s, acc.tolerance(), &never).unwrap();
        assert!(m.reached, "{acc:?} nicht erreicht");
        assert!(
            (m.volume - exact.volume).abs() <= acc.tolerance().max(1e-8) * exact.volume,
            "{acc:?}: {} statt {}",
            m.volume,
            exact.volume
        );
    }
}

/// Unerreichbares Ziel (1e-20, unter der Rundung): Der Wert kommt trotzdem, `reached` ist falsch.
#[test]
fn unreachable_tolerance_reports_not_reached() {
    let s = tilted_cut(&make_sphere(7.0, &tol()).unwrap(), 3.0);
    let m = mass_properties(&s, 1e-20, &never).expect("Wert trotz verfehltem Ziel");
    assert!(!m.reached, "1e-20 kann nicht erreicht sein");
    let exact = mass(&s);
    assert!((m.volume - exact.volume).abs() <= 1e-8 * exact.volume);
}

/// Gerade Freiformstrecke (rational, also ungleichmäßig im Parameter) von `a` nach `b`.
fn straight_nurbs(a: DVec2, b: DVec2, mid: f64, w: f64) -> Segment {
    let m = a + (b - a) * mid;
    let c = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(a.x, a.y, 0.0),
            DVec3::new(m.x, m.y, 0.0),
            DVec3::new(b.x, b.y, 0.0),
        ],
        vec![1.0, w, 1.0],
    )
    .unwrap();
    Segment::Nurbs { curve: Arc::new(c) }
}

/// Dünne Platte 100 × 1 × 100, deren große Seiten Freiformflächen sind (Volumen ≪ Fläche · L).
#[test]
fn thin_freeform_plate_is_exact_and_reached() {
    let outer = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            straight_nurbs(DVec2::ZERO, DVec2::new(100.0, 0.0), 0.3, 2.0),
            Segment::Line {
                to: DVec2::new(100.0, 1.0),
            },
            straight_nurbs(DVec2::new(100.0, 1.0), DVec2::new(0.0, 1.0), 0.6, 0.5),
            Segment::Line { to: DVec2::ZERO },
        ],
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, 100.0, &tol()).unwrap();
    assert!(
        s.faces
            .iter()
            .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
            .count()
            >= 2,
        "große Seiten als Freiformflächen"
    );
    let m = mass(&s);
    let v = 10_000.0;
    rel(m.volume, v, "Volumen");
    rel(m.area, 2.0 * (10_000.0 + 100.0 + 100.0), "Fläche");
    vec_near(
        m.centroid,
        DVec3::new(50.0, 0.5, 50.0),
        100.0,
        "Schwerpunkt",
    );
    let (a, b, c) = (100.0f64, 1.0f64, 100.0f64);
    let want = diag(
        v * (b * b + c * c) / 12.0,
        v * (a * a + c * c) / 12.0,
        v * (a * a + b * b) / 12.0,
    );
    tensor_near(m.inertia_cm, want, "Tensor");
}

/// P1-35: Der Schwerpunkt hat eine eigene Fehlerschranke (tol/10 · Diagonale). Halber Zylinder
/// r 10, h 20 mit Freiform-Mantel bei „Niedrig“: Schwerpunkt `4r/(3π)` von der Schnittebene.
#[test]
fn center_of_mass_meets_its_own_tolerance() {
    let (r, h) = (10.0, 20.0);
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let half = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        vec![
            DVec3::new(r, 0.0, 0.0),
            DVec3::new(r, r, 0.0),
            DVec3::new(0.0, r, 0.0),
            DVec3::new(-r, r, 0.0),
            DVec3::new(-r, 0.0, 0.0),
        ],
        vec![1.0, w, 1.0, w, 1.0],
    )
    .unwrap();
    let profile = Profile {
        outer: ProfileLoop {
            start: DVec2::new(-r, 0.0),
            segments: vec![
                Segment::Line {
                    to: DVec2::new(r, 0.0),
                },
                Segment::Nurbs {
                    curve: Arc::new(half),
                },
            ],
        },
        holes: vec![],
    };
    let s = extrude(&profile, &Frame::WORLD, h, &tol()).unwrap();
    assert!(
        s.faces
            .iter()
            .any(|(_, f)| matches!(f.surface, Surface::Nurbs(_))),
        "freeform side face"
    );
    let m = mass_properties(&s, Accuracy::Low.tolerance(), &never).unwrap();
    let diag = (m.bbox.1 - m.bbox.0).length();
    assert!((diag - 30.0).abs() < 1e-6, "diagonal {diag}");
    let want = DVec3::new(0.0, 4.0 * r / (3.0 * PI), 0.5 * h);
    let err = (m.centroid - want).length();
    assert!(
        err <= 1e-4 * diag,
        "centroid {:?} instead of {want:?}: error {err:e} > {:e}",
        m.centroid,
        1e-4 * diag
    );
}

/// P1-11: Eine nach innen gekehrte STEP-Schale wird beim Lesen gedreht und ist dann ein
/// geschlossener Körper (vorher `NotSolid`).
#[test]
fn inside_out_step_shell_is_measurable() {
    use planora_exchange::Progress;
    use planora_step::{
        ImportOptions, ReadLimits, StepBody, StepFile, StepOptions, import_bodies, write_step,
    };
    let cube = make_box(DVec3::splat(10.0), &tol()).unwrap();
    // Ohne Drehen gilt der Körper nicht als geschlossen.
    assert!(matches!(
        mass_properties(&cube.turned_inside_out(), high(), &never),
        Err(MassError::NotSolid)
    ));
    let mut out = Vec::new();
    write_step(
        &[StepBody {
            name: "K".into(),
            solid: &cube,
        }],
        &StepOptions::new("k.step"),
        &mut out,
        &Progress::new(),
    )
    .unwrap();
    // Sinn aller Flächen und Ränder tauschen: in sich stimmig, aber nach innen gekehrt.
    let text: String = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| {
            let face = ["ADVANCED_FACE(", "FACE_OUTER_BOUND(", "FACE_BOUND("]
                .iter()
                .any(|k| l.contains(k));
            match (face, l.strip_suffix(".T.);"), l.strip_suffix(".F.);")) {
                (true, Some(h), _) => format!("{h}.F.);"),
                (true, _, Some(h)) => format!("{h}.T.);"),
                _ => l.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let file = StepFile::parse(text.into_bytes(), &ReadLimits::DEFAULT, &Progress::new()).unwrap();
    let imp = import_bodies(&file, &ImportOptions::default(), &Progress::new()).unwrap();
    let body = &imp.bodies[0];
    assert!(body.shell_turned);
    let n = body.outcome.as_ref().expect("imported");
    let m = mass_properties(&n.solid, high(), &never).expect("measurable");
    assert!((m.volume - 1000.0).abs() <= 1e-9, "{}", m.volume);
}

/// Platte mit Freiformloch (`blob`) und 12 Bohrungen: genug gekrümmte Flächen, dass die Flächen
/// parallel rechnen.
fn plate_with_many_curved_holes() -> Solid {
    let mut holes = vec![ProfileLoop::nurbs_loop(blob()).unwrap()];
    holes.extend((0..12).map(|k| {
        let a = k as f64 * TAU / 12.0;
        ProfileLoop::circle(DVec2::new(20.0 * a.cos(), 20.0 * a.sin()), 2.0)
    }));
    let profile = Profile {
        outer: ProfileLoop::rectangle(DVec2::splat(-30.0), DVec2::splat(30.0)),
        holes,
    };
    extrude(&profile, &Frame::WORLD, 8.0, &tol()).unwrap()
}

/// Alle Zahlen eines Ergebnisses als Bitmuster.
fn bits(m: &BodyMass) -> Vec<u64> {
    [m.volume, m.area, m.centroid.x, m.centroid.y, m.centroid.z]
        .into_iter()
        .chain(m.inertia_cm.to_cols_array())
        .chain(m.bbox.0.to_array())
        .chain(m.bbox.1.to_array())
        .map(f64::to_bits)
        .collect()
}

/// Parallel (Standardpool) und nacheinander (Pool mit einem Thread) rechnen bitgleich, beim
/// Grundkörper (rechnet ohnehin im Thread des Aufrufers) wie bei vielen gekrümmten Flächen.
#[test]
fn parallel_and_serial_mass_are_bit_identical() {
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let many = plate_with_many_curved_holes();
    assert!(
        many.faces
            .iter()
            .filter(|(_, f)| !matches!(f.surface, Surface::Plane { .. }))
            .count()
            >= 13
    );
    for s in [make_cylinder(5.0, 10.0, &tol()).unwrap(), many] {
        let par = mass_properties(&s, high(), &never).unwrap();
        let ser = one.install(|| mass_properties(&s, high(), &never)).unwrap();
        assert_eq!(bits(&par), bits(&ser), "{} faces", s.faces.len());
        assert_eq!(par.reached, ser.reached);
    }
}
