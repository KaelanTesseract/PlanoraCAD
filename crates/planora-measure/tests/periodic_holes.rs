//! Löcher in geschlossenen Freiformflächen: Jede Randschleife wird für sich aufgerollt und kann eine
//! Periode neben dem äußeren Rand landen. Volumen, Fläche und Begrenzung dürfen davon nicht abhängen.

use planora_kernel::primitives::{make_box, make_cylinder, make_sphere, make_torus};
use planora_kernel::{
    AnalyticKernel, BoolOp, Kernel, Profile, ProfileLoop, Segment, Solid, Surface, revolve_sweep,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec3, Frame, PI, Tolerance};
use planora_measure::{BodyMass, face_area, mass_properties};
use planora_mesh::{TessellationOptions, tessellate};
use std::f64::consts::TAU;
use std::sync::Arc;

const TOL: Tolerance = Tolerance {
    linear: 1e-6,
    angular: 1e-9,
};
const K: AnalyticKernel = AnalyticKernel { tolerance: TOL };

fn mass(s: &Solid) -> BodyMass {
    let m = mass_properties(s, 1e-8, &|| false).unwrap();
    assert!(m.reached);
    m
}

/// Halbe Ellipse als Spline, voll um z gedreht: eine Freiformfläche mit zwei Polen.
fn egg() -> Solid {
    let points: Vec<DVec3> = (0..=8)
        .map(|i| {
            let t = PI * f64::from(i) / 8.0;
            let r = if i % 8 == 0 { 0.0 } else { 3.0 * t.sin() };
            DVec3::new(r, -5.0 * t.cos(), 0.0)
        })
        .collect();
    let knots: Vec<f64> = (0..=8).map(f64::from).collect();
    let curve = Arc::new(NurbsCurve::natural_cubic(&points, &knots).unwrap());
    let start = points[0].truncate();
    let profile = Profile {
        outer: ProfileLoop {
            start,
            segments: vec![Segment::Nurbs { curve }, Segment::Line { to: start }],
        },
        holes: vec![],
    };
    revolve_sweep(&profile, &Frame::WORLD, 0.0, TAU, &TOL).unwrap()
}

/// Bohrer, von der Mitte aus in Richtung `turn` um `axis`.
fn drill(radius: f64, axis: DVec3, turn: f64) -> Solid {
    let side = axis.any_orthonormal_vector();
    let to = DMat4::from_axis_angle(axis, turn).transform_vector3(side);
    let frame = DMat4::from_quat(planora_math::DQuat::from_rotation_arc(DVec3::Z, to));
    make_cylinder(radius, 20.0, &TOL)
        .unwrap()
        .transformed(&frame)
        .unwrap()
}

/// Freiformflächen, ihr Körper und die Achse, um die sie geschlossen sind.
fn bodies() -> Vec<(&'static str, Solid, DVec3)> {
    let squash = |s: Solid, k: DVec3| s.scaled(DVec3::ZERO, k).unwrap();
    vec![
        ("Ei", egg(), DVec3::Z),
        (
            "Kugel",
            squash(make_sphere(4.0, &TOL).unwrap(), DVec3::new(1.0, 1.3, 0.8)),
            DVec3::Z,
        ),
        (
            "Ring",
            squash(make_torus(5.0, 1.5), DVec3::new(1.0, 1.2, 0.8)),
            DVec3::Z,
        ),
    ]
}

/// Körper ohne Bohrung = Körper mit Bohrung + Bohrkern: Sackbohrungen in drei Richtungen und quer
/// durch, auch durch die Naht der Fläche.
#[test]
fn a_hole_in_a_closed_face_keeps_the_volume() {
    let mut wrong = Vec::new();
    for (name, body, axis) in bodies() {
        let whole = mass(&body).volume;
        let mut tools: Vec<(String, Solid)> = (0..3)
            .map(|i| 0.2 + TAU * f64::from(i) / 3.0)
            .map(|turn| (format!("{turn:.2}"), drill(0.6, axis, turn)))
            .collect();
        for turn in [0.0, 1.0] {
            let both = K
                .boolean(
                    &drill(0.6, axis, turn),
                    &drill(0.6, axis, turn + PI),
                    BoolOp::Union,
                )
                .unwrap();
            tools.push((format!("{turn:.2} quer durch"), both));
        }
        for (place, tool) in tools {
            let rest = mass(&K.boolean(&body, &tool, BoolOp::Difference).unwrap()).volume;
            let core = mass(&K.boolean(&body, &tool, BoolOp::Intersection).unwrap()).volume;
            // Die Schnittkanten sind angenähert.
            let near = (rest + core - whole).abs() < 1e-5 * whole;
            if !near {
                wrong.push(format!("{name} {place}: {rest} + {core} statt {whole}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Der Flächeninhalt gelochter Freiformflächen, einzeln und als Teil des Körpers, gegen ein feines Netz.
#[test]
fn a_hole_in_a_closed_face_keeps_the_area() {
    let mut wrong = Vec::new();
    for (name, body, axis) in bodies() {
        for i in 0..3 {
            let turn = 0.2 + TAU * f64::from(i) / 3.0;
            let cut = K
                .boolean(&body, &drill(0.6, axis, turn), BoolOp::Difference)
                .unwrap();
            let sum: f64 = cut.faces.iter().map(|(id, _)| face_area(&cut, id)).sum();
            let total = mass(&cut).area;
            let options = TessellationOptions {
                chord_tolerance: 0.001,
            };
            let mesh = planora_measure::mesh_area(&tessellate(&cut, &options).unwrap());
            let near = (sum - total).abs() < 1e-6 * total && (mesh - total).abs() < 2e-3 * total;
            if !near {
                wrong.push(format!("{name} {turn:.2}: {sum}, {total}, Netz {mesh}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Ein weggebohrter äußerster Punkt zählt nicht mehr zur Begrenzung, auch wenn die Bohrung in einer
/// anderen Periode liegt.
#[test]
fn a_drilled_away_extreme_leaves_the_bounds() {
    for (name, body, _) in bodies() {
        if name == "Ring" {
            continue;
        }
        for dir in [DVec3::X, DVec3::NEG_X] {
            let full = mass(&body).bbox;
            let place = DMat4::from_quat(planora_math::DQuat::from_rotation_arc(DVec3::Z, dir));
            let tool = make_cylinder(1.0, 20.0, &TOL)
                .unwrap()
                .transformed(&place)
                .unwrap();
            let cut = mass(&K.boolean(&body, &tool, BoolOp::Difference).unwrap()).bbox;
            let (before, after) = if dir.x > 0.0 {
                (full.1.x, cut.1.x)
            } else {
                (-full.0.x, -cut.0.x)
            };
            assert!(
                after < before - 0.05,
                "{name} {dir}: {after} statt < {before}"
            );
        }
    }
}

/// Vier Bohrungen an verschiedenen Stellen und ein abgeschnittenes Stück: mehrere Löcher auf einmal.
#[test]
fn several_holes_are_all_taken_out() {
    let body = egg();
    let whole = mass(&body).volume;
    let mut rest = body.clone();
    let mut cores = 0.0;
    for (turn, z) in [(0.4, -2.0), (2.1, -0.6), (3.5, 0.7), (5.2, 1.9)] {
        let tool = drill(0.4, DVec3::Z, turn);
        // Verschiedene Höhen, damit sich die Bohrungen nicht treffen.
        let tool = tool
            .transformed(&DMat4::from_translation(DVec3::Z * z))
            .unwrap();
        let common = K.boolean(&rest, &tool, BoolOp::Intersection).unwrap();
        cores += mass(&common).volume;
        rest = K.boolean(&rest, &tool, BoolOp::Difference).unwrap();
    }
    let plate = make_box(DVec3::new(20.0, 20.0, 1.0), &TOL)
        .unwrap()
        .transformed(&DMat4::from_translation(DVec3::new(-10.0, -10.0, 3.8)))
        .unwrap();
    cores += mass(&K.boolean(&rest, &plate, BoolOp::Intersection).unwrap()).volume;
    rest = K.boolean(&rest, &plate, BoolOp::Difference).unwrap();
    let holed = |s: &Solid| {
        s.faces
            .iter()
            .filter(|(_, f)| matches!(f.surface, Surface::Nurbs(_)))
            .map(|(_, f)| f.inner.len())
            .sum::<usize>()
    };
    assert!(holed(&rest) >= 3);
    let got = mass(&rest).volume + cores;
    assert!((got - whole).abs() < 1e-5 * whole, "{got} statt {whole}");
}
