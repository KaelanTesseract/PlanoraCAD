//! STEP-Import erkennt exakte Schnittkanten (TP 6 Raumkurven, Task 6): Die Schnittkanten einer
//! Querbohrung sind im Kernel als exakt gekennzeichnete NURBS-Kurven gespeichert
//! (`NurbsCurve::is_exact_quadric`). STEP kennt dieses Kennzeichen nicht; der Export schreibt die
//! Kante als B-Spline. Beim Lesen wird darum jede NURBS-Kante zwischen zwei Quadriken geprüft und
//! wieder gekennzeichnet, sonst fiele eine eingelesene Querbohrung auf die Freiform-Toleranz
//! zurück. Aufbau wie Fall 1 in `planora-kernel/tests/boolean_cross_hole.rs`.

mod common;

use common::export;
use planora_exchange::Progress;
use planora_kernel::boolean::BoolOp;
use planora_kernel::{
    AnalyticKernel, Curve, Edge, Face, HalfEdge, Id, Kernel, Loop, Solid, Surface,
    curve_is_freeform, validate,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec3, Frame, PI, TAU, Tolerance};
use planora_step::read::topo::mark_exact_edges;
use planora_step::{ImportOptions, ReadLimits, StepFile, import_bodies};
use std::collections::HashMap;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

/// Welle r = 10, Achse z, z −20 … 20.
fn shaft() -> Solid {
    k().transform(
        &k().make_cylinder(10.0, 40.0).unwrap(),
        &DMat4::from_translation(DVec3::new(0.0, 0.0, -20.0)),
    )
    .unwrap()
}

/// Werkzeugzylinder mit Radius `r` entlang x von `x0` bis `x1`, Achse bei `y` (z = 0).
fn tool_x(r: f64, y: f64, x0: f64, x1: f64) -> Solid {
    k().transform(
        &k().make_cylinder(r, x1 - x0).unwrap(),
        &(DMat4::from_translation(DVec3::new(x0, y, 0.0)) * DMat4::from_rotation_y(PI / 2.0)),
    )
    .unwrap()
}

/// Fall 1: Welle Ø20 × 40 minus Bohrung Ø8 quer durch die Mitte.
fn cross_hole() -> Solid {
    k().boolean(&shaft(), &tool_x(4.0, 0.0, -30.0, 30.0), BoolOp::Difference)
        .unwrap()
}

/// Kanten zwischen zwei verschiedenen Zylinderflächen.
fn cylinder_cylinder_edges(s: &Solid) -> Vec<(Id<Edge>, Id<Face>, Id<Face>)> {
    let mut users: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    for (fid, f) in s.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                users.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let cylinder = |f: Id<Face>| matches!(s.faces[f].surface, Surface::Cylinder { .. });
    let mut out: Vec<_> = users
        .into_iter()
        .filter_map(|(e, u)| match u.as_slice() {
            &[a, b] if a != b && cylinder(a) && cylinder(b) => Some((e, a, b)),
            _ => None,
        })
        .collect();
    out.sort_by_key(|(e, _, _)| e.index());
    out
}

/// Größter Abstand von 1000 Punkten der Kante zu beiden Flächen (`|implicit|` ist bei Zylindern
/// der echte Abstand).
fn worst_off(s: &Solid, e: Id<Edge>, a: Id<Face>, b: Id<Face>) -> f64 {
    let edge = &s.edges[e];
    (0..=1000)
        .map(|i| {
            let t = edge.t0 + (edge.t1 - edge.t0) * i as f64 / 1000.0;
            let p = edge.curve.point(t);
            s.faces[a]
                .surface
                .implicit(p)
                .abs()
                .max(s.faces[b].surface.implicit(p).abs())
        })
        .fold(0.0, f64::max)
}

fn read_back(text: &str) -> Solid {
    let file = StepFile::parse(
        text.as_bytes().to_vec(),
        &ReadLimits::DEFAULT,
        &Progress::new(),
    )
    .expect("file parses");
    let import = import_bodies(&file, &ImportOptions::default(), &Progress::new()).expect("import");
    assert_eq!(import.bodies.len(), 1, "one body");
    match &import.bodies[0].outcome {
        Ok(n) => n.solid.clone(),
        Err(e) => panic!("body skipped: {e}"),
    }
}

#[test]
fn step_cross_hole_edges_are_exact() {
    let tol = Tolerance::default();
    let original = cross_hole();
    let before = cylinder_cylinder_edges(&original);
    assert!(!before.is_empty(), "cross hole has cylinder-cylinder edges");
    for &(e, a, b) in &before {
        assert!(
            !curve_is_freeform(&original.edges[e].curve),
            "original edge {e:?} is exact"
        );
        let off = worst_off(&original, e, a, b);
        eprintln!("edge {e:?}: worst distance to both cylinders before writing {off:e}");
    }

    let (text, report) = export(&[("Querbohrung", &original)]);
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    // Der Export schreibt die exakte Kante als B-Spline (STEP kennt kein Kennzeichen).
    assert!(
        text.contains("B_SPLINE_CURVE"),
        "exact edge written as B-spline"
    );

    let read = read_back(&text);
    validate(&read).unwrap();
    let after = cylinder_cylinder_edges(&read);
    assert_eq!(
        after.len(),
        before.len(),
        "same number of intersection edges"
    );
    for &(e, a, b) in &after {
        let Curve::Nurbs(n) = &read.edges[e].curve else {
            panic!("edge {e:?} is not a NURBS curve: {:?}", read.edges[e].curve);
        };
        let off = worst_off(&read, e, a, b);
        eprintln!("edge {e:?}: worst distance to both cylinders after reading {off:e}");
        assert!(off <= tol.linear, "edge {e:?} off by {off:e}");
        assert!(n.is_exact_quadric(), "edge {e:?} must be flagged exact");
    }
    assert!(
        read.edges.iter().all(|(_, e)| !curve_is_freeform(&e.curve)),
        "no freeform edge after reading"
    );
}

/// Unsicherheit im geometrischen Kontext des Exports (`LENGTH_MEASURE(…)` vor
/// `'distance_accuracy_value'`).
fn uncertainty_of(text: &str) -> &str {
    let end = text
        .find("'distance_accuracy_value'")
        .expect("uncertainty in the file");
    let start = text[..end]
        .rfind("LENGTH_MEASURE(")
        .expect("length measure")
        + 15;
    let close = start + text[start..].find(')').expect("closing bracket");
    &text[start..close]
}

/// Exakte Kanten zählen beim Export nicht als Freiform: Fall 1 wird mit der Längentoleranz
/// 1e-6 geschrieben (nicht mit `NURBS_EDGE_TOL` = 1e-5).
#[test]
fn step_export_of_the_cross_hole_has_linear_uncertainty() {
    let (text, _) = export(&[("Querbohrung", &cross_hole())]);
    assert_eq!(uncertainty_of(&text), "1.E-6");
}

/// Fall 1 mit einer Beule mitten auf jeder Schnittkante: In die Knotenspanne um die Mitte der
/// Kante werden Knoten eingefügt und ein Kontrollpunkt, dessen Basisfunktion nur in dieser
/// Spanne wirkt, radial (zur Wellenachse) nach außen verschoben. Die Kurven tragen kein
/// Kennzeichen mehr (Freiform). Liefert den Körper und je Kante den Parameter der Beulenmitte.
fn bumped_cross_hole(push: f64) -> (Solid, Vec<(Id<Edge>, f64)>) {
    let mut s = cross_hole();
    let mut centers = Vec::new();
    for (e, _, _) in cylinder_cylinder_edges(&s) {
        let edge = &s.edges[e];
        let Curve::Nurbs(n) = &edge.curve else {
            panic!("expected a NURBS edge");
        };
        let (lo, hi) = (edge.t0.min(edge.t1), edge.t0.max(edge.t1));
        let tm = 0.5 * (lo + hi);
        let mut c = (**n).clone();
        // Knotenspanne [ka, kb] um die Mitte der Kante.
        let old = c.knots().knots();
        let ka = old
            .iter()
            .copied()
            .filter(|&k| k <= tm)
            .fold(f64::MIN, f64::max);
        let kb = old
            .iter()
            .copied()
            .filter(|&k| k > tm)
            .fold(f64::MAX, f64::min);
        // Grad + 2 neue Knoten: genau eine Basisfunktion hat ihren Träger zwischen dem ersten
        // und dem letzten von ihnen.
        let p = c.degree();
        let at: Vec<f64> = (0..=p + 1)
            .map(|j| ka + (kb - ka) * (0.2 + 0.6 * j as f64 / (p + 1) as f64))
            .collect();
        for &u in &at {
            c = c.insert_knot(u, 1).unwrap();
        }
        let knots = c.knots().knots().to_vec();
        let i = (0..knots.len() - p - 1)
            .find(|&i| knots[i] == at[0] && knots[i + p + 1] == at[p + 1])
            .expect("basis function around the middle");
        let mut points = c.control_points().to_vec();
        let q = points[i];
        points[i] = q + DVec3::new(q.x, q.y, 0.0).normalize() * push;
        let bumped = NurbsCurve::new(p, knots, points, c.weights().to_vec()).unwrap();
        assert!(!bumped.is_exact_quadric());
        s.edges[e].curve = Curve::nurbs(bumped);
        centers.push((e, 0.5 * (at[0] + at[p + 1])));
    }
    (s, centers)
}

/// Eine Schnittkante, die etwa 5e-6 neben ihren Flächen liegt (zwischen `tol.linear` und
/// `NURBS_EDGE_TOL`), wird gelesen, aber nicht als exakt gekennzeichnet.
#[test]
fn step_edge_off_its_quadrics_stays_freeform() {
    let (body, centers) = bumped_cross_hole(7e-6);
    validate(&body).unwrap();
    let edges = cylinder_cylinder_edges(&body);
    assert!(!edges.is_empty());
    for &(e, a, b) in &edges {
        let t = centers
            .iter()
            .find(|(c, _)| *c == e)
            .expect("bumped edge")
            .1;
        let p = body.edges[e].curve.point(t);
        let off = body.faces[a]
            .surface
            .implicit(p)
            .abs()
            .max(body.faces[b].surface.implicit(p).abs());
        eprintln!("edge {e:?}: off its cylinders in the middle by {off:e}");
        assert!((2e-6..=1e-5).contains(&off), "bump of about 5e-6: {off:e}");
    }
    let (text, report) = export(&[("Beule", &body)]);
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    // Freiformkanten: Export mit `NURBS_EDGE_TOL`.
    assert_eq!(uncertainty_of(&text), "1.E-5");
    let read = read_back(&text);
    validate(&read).unwrap();
    let after = cylinder_cylinder_edges(&read);
    assert_eq!(after.len(), edges.len());
    for &(e, _, _) in &after {
        let Curve::Nurbs(n) = &read.edges[e].curve else {
            panic!("edge {e:?} is not a NURBS curve");
        };
        assert!(!n.is_exact_quadric(), "edge {e:?} must stay freeform");
    }
}

/// Kreis r = 3 um die z-Achse: liegt genau auf dem Zylinder r = 3 und der Kugel r = 3.
fn ring() -> Curve {
    Curve::nurbs(
        NurbsCurve::elliptic_arc(DVec3::ZERO, DVec3::X * 3.0, DVec3::Y * 3.0, 0.0, TAU).unwrap(),
    )
}

fn face(surface: Surface, half_edges: Vec<HalfEdge>) -> Face {
    Face {
        surface,
        same_sense: true,
        outer: Loop { half_edges },
        inner: vec![],
        patch: None,
        tag: None,
    }
}

/// `mark_exact_edges` direkt: Nur eine Kante zwischen zwei verschiedenen Quadriken wird
/// gekennzeichnet; eine Kante mit nur einer Fläche und eine Nahtkante (zweimal dieselbe Fläche)
/// bleiben Freiform, obwohl ihre Kurve genau auf den Flächen liegt.
#[test]
fn mark_exact_edges_needs_two_different_faces() {
    let cyl = Surface::Cylinder {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let sphere = Surface::Sphere {
        frame: Frame::WORLD,
        radius: 3.0,
    };
    let mut s = Solid::new();
    let v = s.add_vertex(ring().point(0.0));
    let single = s.add_edge(ring(), 0.0, 1.0, v, v);
    let seam = s.add_edge(ring(), 0.0, 1.0, v, v);
    let shared = s.add_edge(ring(), 0.0, 1.0, v, v);
    let he = |edge, forward| HalfEdge { edge, forward };
    s.add_face(face(cyl.clone(), vec![he(single, true)]));
    s.add_face(face(cyl.clone(), vec![he(seam, true), he(seam, false)]));
    s.add_face(face(cyl, vec![he(shared, true)]));
    s.add_face(face(sphere, vec![he(shared, false)]));
    mark_exact_edges(&mut s);
    let exact = |e: Id<Edge>| !curve_is_freeform(&s.edges[e].curve);
    assert!(!exact(single), "edge with one face stays freeform");
    assert!(!exact(seam), "seam edge stays freeform");
    assert!(exact(shared), "edge between cylinder and sphere is exact");
}

/// Fall 8 (TP 6 Etappe 2): Welle minus Senkung (Kegel, Spitze im Ursprung, Achse in der XZ-Ebene
/// 60° zur Z-Achse, Höhe 30, Grundkreis r 16). Die Schnittkante zwischen Welle und Kegel bleibt
/// nach Schreiben und Lesen exakt gekennzeichnet (`mark_exact_edges` deckt den Kegel ab).
#[test]
fn countersink_edge_is_exact_after_step_round_trip() {
    let h = 30.0;
    // `make_cone`: Grundkreis bei z 0, Spitze bei z h; Spitze in den Ursprung, dann um Y um 240°
    // drehen (−Z wird zu (sin 60°, 0, cos 60°)).
    let tool = k()
        .transform(
            &k().make_cone(16.0, h).unwrap(),
            &(DMat4::from_rotation_y(240f64.to_radians())
                * DMat4::from_translation(DVec3::new(0.0, 0.0, -h))),
        )
        .unwrap();
    let original = k().boolean(&shaft(), &tool, BoolOp::Difference).unwrap();
    assert!(
        original
            .edges
            .iter()
            .all(|(_, e)| !curve_is_freeform(&e.curve)),
        "countersink edge is exact before writing"
    );
    let (text, report) = export(&[("Senkung", &original)]);
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    let read = read_back(&text);
    validate(&read).unwrap();
    let mut users: HashMap<Id<Edge>, Vec<Id<Face>>> = HashMap::new();
    for (fid, f) in read.faces.iter() {
        for lp in std::iter::once(&f.outer).chain(f.inner.iter()) {
            for he in &lp.half_edges {
                users.entry(he.edge).or_default().push(fid);
            }
        }
    }
    let kind = |f: Id<Face>| match read.faces[f].surface {
        Surface::Cylinder { .. } => 1,
        Surface::Cone { .. } => 2,
        _ => 0,
    };
    let meeting: Vec<Id<Edge>> = users
        .into_iter()
        .filter_map(|(e, u)| match u.as_slice() {
            &[a, b] if kind(a) + kind(b) == 3 => Some(e),
            _ => None,
        })
        .collect();
    assert!(!meeting.is_empty(), "cylinder-cone edges after reading");
    for e in meeting {
        let Curve::Nurbs(n) = &read.edges[e].curve else {
            panic!("edge {e:?} is not a NURBS curve: {:?}", read.edges[e].curve);
        };
        assert!(n.is_exact_quadric(), "edge {e:?} must be flagged exact");
    }
    assert!(
        read.edges.iter().all(|(_, e)| !curve_is_freeform(&e.curve)),
        "no freeform edge after reading"
    );
}
