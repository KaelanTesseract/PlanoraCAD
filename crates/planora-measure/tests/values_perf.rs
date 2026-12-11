//! Laufzeit von `face_area` auf einer knotenreichen Freiformfläche (nur im Release sinnvoll):
//! `cargo test -p planora-measure --release --test values_perf -- --ignored --nocapture --test-threads=1`.

use planora_kernel::{Curve, Edge, Face, HalfEdge, Loop, Solid, Surface, UvRect, Vertex};
use planora_math::nurbs::{NurbsCurve, NurbsSurface};
use planora_math::{DVec3, Frame, TAU};
use planora_measure::face_area;
use std::time::{Duration, Instant};

/// Zylindermantel r = 5, h = 10 als rationale Fläche: in u der rationale Kreis (4 Spannen mit
/// doppelten Knoten), in v `v_spans` gleiche Spannen (Grad 2, linear belegt, also exakt).
fn knotty_cylinder(v_spans: usize) -> (Solid, planora_kernel::Id<Face>) {
    let circle = NurbsCurve::elliptic_arc(
        DVec3::ZERO,
        DVec3::new(5.0, 0.0, 0.0),
        DVec3::new(0.0, 5.0, 0.0),
        0.0,
        TAU,
    )
    .unwrap();
    let (nu, nv) = (circle.control_points().len(), v_spans + 2);
    let mut kv = vec![0.0; 3];
    kv.extend((1..v_spans).map(|i| i as f64 / v_spans as f64));
    kv.extend([1.0; 3]);
    // Greville-Abszissen: linear belegte Kontrollpunkte ergeben z = 10 v exakt
    let z: Vec<f64> = (0..nv)
        .map(|j| 10.0 * (kv[j + 1] + kv[j + 2]) / 2.0)
        .collect();
    let mut control = Vec::new();
    let mut weights = Vec::new();
    for (c, w) in circle.control_points().iter().zip(circle.weights()) {
        for zj in &z {
            control.push(DVec3::new(c.x, c.y, *zj));
            weights.push(*w);
        }
    }
    let ku = circle.knots().knots().to_vec();
    let surf = NurbsSurface::new(circle.degree(), 2, ku, kv, nu, nv, control, weights).unwrap();
    let ((u0, u1), (v0, v1)) = surf.domain();
    let surface = Surface::nurbs(surf, true, false).unwrap();

    let mut s = Solid::default();
    let vtx = |s: &mut Solid, p: DVec3| s.vertices.push(Vertex { point: p });
    let (a, b) = (
        vtx(&mut s, DVec3::new(5.0, 0.0, 0.0)),
        vtx(&mut s, DVec3::new(5.0, 0.0, 10.0)),
    );
    let circ = |z: f64| Curve::Circle {
        frame: Frame {
            origin: DVec3::new(0.0, 0.0, z),
            ..Frame::WORLD
        },
        radius: 5.0,
    };
    let edge = |s: &mut Solid, curve, t1, start, end| {
        s.edges.push(Edge {
            curve,
            t0: 0.0,
            t1,
            start,
            end,
        })
    };
    let bottom = edge(&mut s, circ(0.0), TAU, a, a);
    let seam = edge(
        &mut s,
        Curve::Line {
            origin: DVec3::new(5.0, 0.0, 0.0),
            dir: DVec3::Z,
        },
        10.0,
        a,
        b,
    );
    let top = edge(&mut s, circ(10.0), TAU, b, b);
    let h = |edge, forward| HalfEdge { edge, forward };
    let face = s.faces.push(Face {
        surface,
        same_sense: true,
        outer: Loop {
            half_edges: vec![
                h(bottom, true),
                h(seam, true),
                h(top, false),
                h(seam, false),
            ],
        },
        inner: vec![],
        patch: Some(UvRect { u0, u1, v0, v1 }),
        tag: None,
    });
    (s, face)
}

#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn freeform_area_on_a_knot_rich_face() {
    for spans in [1usize, 10, 20] {
        let (s, f) = knotty_cylinder(spans);
        let mut times = Vec::new();
        let mut area = 0.0;
        for _ in 0..5 {
            let t = Instant::now();
            area = face_area(&s, f);
            times.push(t.elapsed());
        }
        eprintln!("4 x {spans} Spannen: {times:?}, Fläche {area}");
        assert!((area - 314.1592653589793).abs() < 1e-7 * 314.16, "{area}");
        times.sort();
        let median = times[times.len() / 2];
        assert!(
            median < Duration::from_millis(20),
            "{spans} spans: {median:?}"
        );
    }
}

/// Ebenes B-Spline-Stück (Grad 2, `n` × `n` Spannen, `x = 10 (0,2u + 0,8u²)`, `y = 4v` exakt)
/// mit dem Dreieck (0,0), (10,0), (10,4): Die Diagonale ist im Parameterraum gekrümmt, jede
/// Verfeinerungsstufe zerlegt das Gebiet neu. Fläche genau 20.
fn knotty_triangle(spans: usize) -> (Solid, planora_kernel::Id<Face>) {
    let nb = spans + 2;
    let mut kn = vec![0.0; 3];
    kn.extend((1..spans).map(|i| i as f64 / spans as f64));
    kn.extend([1.0; 3]);
    let g: Vec<f64> = (0..nb).map(|j| (kn[j + 1] + kn[j + 2]) / 2.0).collect();
    // Marsden: Σ Nᵢ·tᵢ₊₁·tᵢ₊₂ = u² reproduziert u² exakt (nicht Σ Nᵢ·gᵢ²)
    let sq: Vec<f64> = (0..nb).map(|j| kn[j + 1] * kn[j + 2]).collect();
    let mut control = Vec::new();
    for i in 0..nb {
        for gy in &g {
            control.push(DVec3::new(10.0 * (0.2 * g[i] + 0.8 * sq[i]), 4.0 * gy, 0.0));
        }
    }
    let surf =
        NurbsSurface::new(2, 2, kn.clone(), kn, nb, nb, control, vec![1.0; nb * nb]).unwrap();
    let surface = Surface::nurbs(surf, false, false).unwrap();
    let mut s = Solid::default();
    let pts = [
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 4.0, 0.0),
    ];
    let v: Vec<_> = pts
        .iter()
        .map(|p| s.vertices.push(Vertex { point: *p }))
        .collect();
    let mut half = Vec::new();
    for i in 0..3 {
        let (a, b) = (pts[i], pts[(i + 1) % 3]);
        let edge = s.edges.push(Edge {
            curve: Curve::Line {
                origin: a,
                dir: (b - a).normalize(),
            },
            t0: 0.0,
            t1: a.distance(b),
            start: v[i],
            end: v[(i + 1) % 3],
        });
        half.push(HalfEdge {
            edge,
            forward: true,
        });
    }
    let face = s.faces.push(Face {
        surface,
        same_sense: true,
        outer: Loop { half_edges: half },
        inner: vec![],
        patch: Some(UvRect {
            u0: 0.0,
            u1: 1.0,
            v0: 0.0,
            v1: 1.0,
        }),
        tag: None,
    });
    (s, face)
}

#[test]
#[ignore = "Laufzeitmessung, nur im Release"]
fn freeform_area_with_a_curved_parameter_edge() {
    for spans in [1usize, 10, 20] {
        let (s, f) = knotty_triangle(spans);
        let mut times = Vec::new();
        let mut area = 0.0;
        for _ in 0..3 {
            let t = Instant::now();
            area = face_area(&s, f);
            times.push(t.elapsed());
        }
        eprintln!("{spans} x {spans} Spannen, gekrümmter Rand: {times:?}, Fläche {area}");
        assert!((area - 20.0).abs() < 1e-9 * 20.0, "{area}");
    }
}
