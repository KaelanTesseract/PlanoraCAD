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
    AnalyticKernel, Curve, Edge, Face, Id, Kernel, Solid, Surface, curve_is_freeform, validate,
};
use planora_math::{DMat4, DVec3, PI, Tolerance};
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
