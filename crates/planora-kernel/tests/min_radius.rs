//! Kleinster Krümmungsradius je Flächenart und scharfe Kanten (Krümmung, Task 2).

use planora_kernel::blend::chain::CHAIN_ANGLE;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::boolean::{Containment, face_geom, face_polys, point_in_face_at};
use planora_kernel::curvature::{Cancelled, MinRadius, face_min_radius, min_radius, sharp_edges};
use planora_kernel::topology::{HalfEdge, Loop};
use planora_kernel::*;
use planora_math::nurbs::NurbsSurface;
use planora_math::{DMat4, DVec2, DVec3, Frame, PI, Tolerance};

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn never() -> bool {
    false
}

fn radius_of(s: &Solid) -> MinRadius {
    min_radius(s, &[], &never)
        .expect("not cancelled")
        .expect("curved body")
}

fn assert_radius(s: &Solid, want: f64, tol: f64) {
    let r = radius_of(s);
    assert!(
        (r.radius - want).abs() <= tol,
        "radius {} != {want}",
        r.radius
    );
    // Die Stelle liegt auf der gemeldeten Fläche.
    let f = &s.faces[r.face];
    let (u, v) = f.surface.project(r.point);
    assert!(
        (f.surface.point(u, v) - r.point).length() < 1e-6,
        "point {} not on face",
        r.point
    );
}

fn edge_between(s: &Solid, a: &str, b: &str) -> Id<Edge> {
    s.edges
        .iter()
        .map(|(id, _)| id)
        .find(|&id| {
            let n: Vec<String> = edge_uses(s, id)
                .iter()
                .map(|u| face_name(s, u.face))
                .collect();
            n.len() == 2 && ((n[0] == a && n[1] == b) || (n[0] == b && n[1] == a))
        })
        .unwrap_or_else(|| panic!("no edge between {a} and {b}"))
}

/// Quader 20 mit einer Rundung r 2 an der Kante Deckel/Wand 1.
fn filleted_box() -> Solid {
    let s = k().make_box(DVec3::splat(20.0)).unwrap();
    let e = edge_between(&s, "Deckel", "Wand 1");
    let req = BlendRequest {
        edges: vec![BlendEdge {
            edge: e,
            first_face: None,
        }],
        kind: BlendKind::Fillet { radius: 2.0 },
        tangent_chain: false,
    };
    k().blend(&s, &req).unwrap().solid
}

fn revolved(start: DVec2, segments: Vec<Segment>) -> Solid {
    let s = k()
        .revolve(&ProfileLoop { start, segments }, &Frame::WORLD)
        .unwrap();
    validate(&s).unwrap();
    s
}

/// Ring um die Achse: Kreis r 5 im Abstand `major`, über 7/4 des Kreises (π liegt innen).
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

#[test]
fn filleted_box_reports_fillet_radius() {
    assert_radius(&filleted_box(), 2.0, 1e-9);
}

#[test]
fn torus_reports_minor_radius() {
    assert_radius(&ring(20.0), 5.0, 1e-9);
}

#[test]
fn torus_inner_equator_can_win() {
    // Zweite Hauptkrümmung am Innenäquator: 1/(R − r) = 1/3.
    assert_radius(&ring(8.0), 3.0, 1e-9);
}

#[test]
fn torus_face_without_inner_equator() {
    // D-Profil: äußere Halbkreishälfte um x = 8; der v-Bereich enthält π nicht.
    let s = revolved(
        DVec2::new(0.0, -5.0),
        vec![
            Segment::Line {
                to: DVec2::new(8.0, -5.0),
            },
            Segment::Arc {
                center: DVec2::new(8.0, 0.0),
                sweep: PI,
            },
            Segment::Line {
                to: DVec2::new(0.0, 5.0),
            },
        ],
    );
    assert_radius(&s, 5.0, 1e-9);
}

#[test]
fn cone_frustum_uses_the_small_end() {
    let s = revolved(
        DVec2::new(0.0, 0.0),
        vec![
            Segment::Line {
                to: DVec2::new(10.0, 0.0),
            },
            Segment::Line {
                to: DVec2::new(4.0, 12.0),
            },
            Segment::Line {
                to: DVec2::new(0.0, 12.0),
            },
        ],
    );
    assert_radius(&s, 4.0 * 1.25f64.sqrt(), 1e-6);
    // Die Stelle liegt am kleinen Ende.
    assert!((radius_of(&s).point.z - 12.0).abs() < 1e-6);
}

#[test]
fn pointed_cone_reports_zero() {
    let s = k().make_cone(3.0, 6.0).unwrap();
    let r = radius_of(&s);
    assert!(r.radius.abs() <= 1e-9, "{}", r.radius);
    assert!(
        (r.point - DVec3::new(0.0, 0.0, 6.0)).length() < 1e-6,
        "{}",
        r.point
    );
}

#[test]
fn cylinder_hole_counts_like_convex() {
    let b = k().make_box(DVec3::splat(20.0)).unwrap();
    let c = k().make_cylinder(3.0, 40.0).unwrap();
    let c = k()
        .transform(&c, &DMat4::from_translation(DVec3::new(10.0, 10.0, -10.0)))
        .unwrap();
    let s = k().boolean(&b, &c, BoolOp::Difference).unwrap();
    assert_radius(&s, 3.0, 1e-9);
}

#[test]
fn planes_only_is_none() {
    let s = k().make_box(DVec3::splat(20.0)).unwrap();
    assert_eq!(min_radius(&s, &[], &never), Ok(None));
}

/// Gleichmäßige geklemmte Knoten für Grad 3 und `n` Kontrollpunkte.
fn clamped_knots(n: usize) -> Vec<f64> {
    let inner = n - 4;
    let mut k = vec![0.0; 4];
    k.extend((1..=inner).map(|i| i as f64 / (inner + 1) as f64));
    k.extend([1.0; 4]);
    k
}

/// Greville-Stellen der Knoten (Grad 3): Kontrollpunkte dort machen `x(u)` linear.
fn greville(knots: &[f64], n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| (knots[i + 1] + knots[i + 2] + knots[i + 3]) / 3.0)
        .collect()
}

/// Bikubische Fläche 10 × 10 über `[0, 1]²` mit flacher Beule um `u ≈ 0,22` (Träger
/// `u ∈ [0,0625, 0,375]`) und steiler Beule um `u = 0,75` (Träger `u ∈ [0,625, 0,875]`), beide
/// in der Mitte von v. Die flache Beule besteht aus je zwei benachbarten Kontrollpunkten in u und
/// v: Ihr Krümmungsmaximum liegt mitten in einem Knotenintervall und ist dort glatt (an einem
/// Knoten hätte die Krümmung eine Spitze, die ein Raster nur auf etwa 1 % trifft).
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

/// Einzelne NURBS-Fläche, beschnitten auf `u ∈ [0, 0,5]` (x ∈ [0, 5]), `v ∈ [0, 1]`; der Rand
/// besteht aus vier Strecken in der Ebene z = 0.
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

/// Größtes `max|k|` über `n × n` Rasterpunkte (Zellmitten) in `[u0, u1] × [v0, v1]`.
fn fine_max_k(surface: &Surface, (u0, u1, v0, v1): (f64, f64, f64, f64), n: usize) -> f64 {
    let mut best = 0.0f64;
    for i in 0..n {
        for j in 0..n {
            let u = u0 + (u1 - u0) * (i as f64 + 0.5) / n as f64;
            let v = v0 + (v1 - v0) * (j as f64 + 0.5) / n as f64;
            let c = surface.curvature(u, v);
            if c.is_finite() {
                best = best.max(c.max_abs());
            }
        }
    }
    best
}

#[test]
fn trimmed_nurbs_ignores_curvature_outside_the_face() {
    let (s, f) = trimmed_bump();
    let surface = &s.faces[f].surface;
    // Die Rasterpunkte liegen innerhalb der Schleife.
    let g = face_geom(&s, f);
    let polys = face_polys(&g);
    for (u, v) in [(0.01, 0.01), (0.49, 0.99), (0.25, 0.5)] {
        let p = surface.point(u, v);
        let c = point_in_face_at(&g, &polys, p, (u, v), &Tolerance::default());
        assert_ne!(c, Containment::Outside, "({u}, {v})");
    }
    let inside = 1.0 / fine_max_k(surface, (0.0, 0.5, 0.0, 1.0), 400);
    let whole = 1.0 / fine_max_k(surface, (0.0, 1.0, 0.0, 1.0), 400);
    let r = face_min_radius(&s, f, &[], &never)
        .unwrap()
        .expect("curved face");
    assert!(
        r.radius <= inside * (1.0 + 1e-9) && r.radius >= 0.999 * inside,
        "radius {} vs fine {inside} at {} uv {:?}",
        r.radius,
        r.point,
        surface.project(r.point)
    );
    assert!(
        r.radius > 2.0 * whole,
        "radius {} vs whole {whole}",
        r.radius
    );
    // Das Maximum liegt im Inneren (flache Beule), nicht am Rand.
    assert!(r.point.x > 0.5 && r.point.x < 4.5, "{}", r.point);
}

#[test]
fn cancel_returns_cancelled() {
    let (s, f) = trimmed_bump();
    assert_eq!(min_radius(&s, &[], &|| true), Err(Cancelled));
    assert_eq!(face_min_radius(&s, f, &[], &|| true), Err(Cancelled));
}

#[test]
fn seeds_are_used_for_nurbs() {
    // Ein Netz-Startwert an der Spitze der flachen Beule: das Ergebnis wird nicht schlechter.
    let (s, f) = trimmed_bump();
    let plain = face_min_radius(&s, f, &[], &never).unwrap().unwrap();
    let seeded = face_min_radius(&s, f, &[DVec2::new(0.25, 0.5)], &never)
        .unwrap()
        .unwrap();
    assert!(seeded.radius <= plain.radius * (1.0 + 1e-9));
    let by_face = min_radius(&s, &[(f, vec![DVec2::new(0.25, 0.5)])], &never)
        .unwrap()
        .unwrap();
    assert_eq!(by_face, seeded);
}

#[test]
fn sharp_edges_of_box_and_filleted_box() {
    let b = k().make_box(DVec3::splat(20.0)).unwrap();
    let all: Vec<Id<Edge>> = b.edges.iter().map(|(id, _)| id).collect();
    assert_eq!(all.len(), 12);
    assert_eq!(sharp_edges(&b, &|| false).unwrap(), all);
    // Abbruch: sofort und nach der dritten Kante.
    assert_eq!(sharp_edges(&b, &|| true), Err(Cancelled));
    let asked = std::cell::Cell::new(0);
    let after_three = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };
    assert_eq!(sharp_edges(&b, &after_three), Err(Cancelled));
    assert_eq!(asked.get(), 4, "cancel is asked once per edge");

    let s = filleted_box();
    let tangent: Vec<Id<Edge>> = s
        .edges
        .iter()
        .filter(|(id, e)| {
            matches!(e.curve, Curve::Line { .. })
                && edge_uses(&s, *id)
                    .iter()
                    .any(|u| matches!(s.faces[u.face].surface, Surface::Cylinder { .. }))
        })
        .map(|(id, _)| id)
        .collect();
    assert_eq!(tangent.len(), 2);
    let want: Vec<Id<Edge>> = s
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|id| !tangent.contains(id))
        .collect();
    let got = sharp_edges(&s, &|| false).unwrap();
    assert_eq!(got, want);
    assert!(got.windows(2).all(|w| w[0] < w[1]), "ascending");
}

/// Profil mit Knick `deg` Grad bei (10, 0), extrudiert; dazu die Knickkante.
fn kinked(deg: f64) -> (Solid, Id<Edge>) {
    let a = deg.to_radians();
    let pts = [
        DVec2::new(0.0, 0.0),
        DVec2::new(10.0, 0.0),
        DVec2::new(10.0 + 10.0 * a.cos(), 10.0 * a.sin()),
        DVec2::new(20.0, 10.0),
        DVec2::new(0.0, 10.0),
    ];
    let profile = Profile {
        outer: ProfileLoop::polygon(&pts).unwrap(),
        holes: vec![],
    };
    let s = k().extrude(&profile, &Frame::WORLD, 5.0).unwrap();
    let kink = s
        .edges
        .iter()
        .find(|(_, e)| {
            let p = e.curve.point(0.5 * (e.t0 + e.t1));
            (p - DVec3::new(10.0, 0.0, 2.5)).length() < 1e-9
        })
        .map(|(id, _)| id)
        .expect("kink edge");
    (s, kink)
}

#[test]
fn sharp_edge_threshold_is_chain_angle() {
    assert!(0.4f64.to_radians() < CHAIN_ANGLE && 0.6f64.to_radians() > CHAIN_ANGLE);
    let (s, e) = kinked(0.4);
    assert!(
        !sharp_edges(&s, &|| false).unwrap().contains(&e),
        "0.4° kink is not sharp"
    );
    let (s, e) = kinked(0.6);
    assert!(
        sharp_edges(&s, &|| false).unwrap().contains(&e),
        "0.6° kink is sharp"
    );

    // Naht des Zylindermantels: nie scharf; die beiden Kreiskanten schon.
    let c = k().make_cylinder(5.0, 10.0).unwrap();
    let seams: Vec<Id<Edge>> = c
        .edges
        .iter()
        .map(|(id, _)| id)
        .filter(|&id| {
            let u = edge_uses(&c, id);
            u.len() == 2 && u[0].face == u[1].face
        })
        .collect();
    assert!(!seams.is_empty());
    let sharp = sharp_edges(&c, &|| false).unwrap();
    assert!(seams.iter().all(|e| !sharp.contains(e)));
    assert_eq!(sharp.len(), c.edges.len() - seams.len());
}
