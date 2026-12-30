//! Mehrere Boolesche Operationen hintereinander an einem Körper mit offenen Freiformkanten, deren
//! Parameterbereich nicht bei 0 beginnt (so schreiben andere Programme ihre STEP-Dateien): Das
//! Ergebnis jeder Rechnung muss als Eingang der nächsten taugen.

use planora_kernel::{
    AnalyticKernel, BoolOp, Kernel, Profile, ProfileLoop, Segment, Solid, validate,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DMat4, DVec2, DVec3, Frame};
use std::sync::Arc;

/// Bereich, bei dem `t0 + (t1 − t0)` in beiden Laufrichtungen durch Rundung hinter dem Ende landet.
const FROM: f64 = -0.542;
const TO: f64 = 3.836;

fn k() -> AnalyticKernel {
    AnalyticKernel::default()
}

fn moved(s: &Solid, v: DVec3) -> Solid {
    k().transform(s, &DMat4::from_translation(v)).unwrap()
}

/// Platte 40 × 20 × 10, deren hintere Wand ein gewellter Spline ist.
fn wavy_plate() -> Solid {
    let pts = [
        DVec3::new(40.0, 20.0, 0.0),
        DVec3::new(30.0, 22.0, 0.0),
        DVec3::new(20.0, 19.0, 0.0),
        DVec3::new(10.0, 22.0, 0.0),
        DVec3::new(0.0, 20.0, 0.0),
    ];
    let params: Vec<f64> = (0..5)
        .map(|i| match i {
            0 => FROM,
            4 => TO,
            _ => FROM + (TO - FROM) * f64::from(i) / 4.0,
        })
        .collect();
    let spline = NurbsCurve::natural_cubic(&pts, &params).unwrap();
    assert_eq!(spline.domain(), (FROM, TO));
    let line = |x: f64, y: f64| Segment::Line {
        to: DVec2::new(x, y),
    };
    let outer = ProfileLoop {
        start: DVec2::ZERO,
        segments: vec![
            line(40.0, 0.0),
            line(40.0, 20.0),
            Segment::Nurbs {
                curve: Arc::new(spline),
            },
            line(0.0, 0.0),
        ],
    };
    let profile = Profile {
        outer,
        holes: vec![],
    };
    k().extrude(&profile, &Frame::WORLD, 10.0).unwrap()
}

/// Größter Überhang der Kantenenden über den Bereich ihrer Freiformkurve.
fn overhang(s: &Solid) -> f64 {
    s.edges
        .iter()
        .filter_map(|(_, e)| Some((e, e.curve.domain()?)))
        .flat_map(|(e, (a, b))| [e.t0, e.t1].map(|t| (a - t).max(t - b)))
        .fold(0.0, f64::max)
}

#[test]
fn drill_join_cut_and_drill_again() {
    let drill = |x: f64| {
        moved(
            &k().make_cylinder(2.0, 14.0).unwrap(),
            DVec3::new(x, 8.0, -2.0),
        )
    };
    let block = |at: DVec3| moved(&k().make_box(DVec3::new(6.0, 6.0, 6.0)).unwrap(), at);
    let steps = [
        ("bohren", drill(10.0), BoolOp::Difference),
        (
            "verbinden",
            block(DVec3::new(-3.0, 5.0, 2.0)),
            BoolOp::Union,
        ),
        (
            "abziehen",
            block(DVec3::new(37.0, 5.0, 2.0)),
            BoolOp::Difference,
        ),
        (
            "in die Welle",
            block(DVec3::new(17.0, 16.0, 7.0)),
            BoolOp::Difference,
        ),
        ("noch einmal bohren", drill(30.0), BoolOp::Difference),
    ];
    let mut body = wavy_plate();
    for (what, tool, op) in &steps {
        body = k()
            .boolean(&body, tool, *op)
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        validate(&body).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(overhang(&body), 0.0, "{what}");
    }
}

/// Auch als zweiter Körper und in umgekehrter Reihenfolge.
#[test]
fn a_result_serves_as_the_second_body() {
    let block = moved(
        &k().make_box(DVec3::splat(6.0)).unwrap(),
        DVec3::new(-3.0, 5.0, 2.0),
    );
    let drill = moved(
        &k().make_cylinder(2.0, 14.0).unwrap(),
        DVec3::new(10.0, 8.0, -2.0),
    );
    let joined = k().boolean(&block, &wavy_plate(), BoolOp::Union).unwrap();
    let rest = k().boolean(&drill, &joined, BoolOp::Difference).unwrap();
    validate(&rest).unwrap();
    let drilled = k().boolean(&joined, &drill, BoolOp::Difference).unwrap();
    validate(&drilled).unwrap();
}
