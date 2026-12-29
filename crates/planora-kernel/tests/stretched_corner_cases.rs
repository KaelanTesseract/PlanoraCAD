//! Sonderfälle gestreckter Körper (T-C13, Restpunkte 5.10). Nicht in Fusion gemessen; die Sollwerte
//! sind unabhängig nachgerechnet.

mod shell_common;

use planora_kernel::*;
use planora_math::{DMat4, DQuat, DVec3, PI};
use shell_common::*;

fn at(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
    moved(s, &DMat4::from_translation(v3(x, y, z)))
}

/// Alle drei Verknüpfungen; `common` ist das gemeinsame Volumen.
#[track_caller]
fn all(what: &str, a: &Solid, b: &Solid, common: f64, faces: [usize; 3]) {
    let (va, vb) = (volume(a), volume(b));
    let ops = [
        (BoolOp::Intersection, common),
        (BoolOp::Difference, va - common),
        (BoolOp::Union, va + vb - common),
    ];
    for ((op, want), faces) in ops.into_iter().zip(faces) {
        let s = k()
            .boolean(a, b, op)
            .unwrap_or_else(|e| panic!("{what} {op:?}: {e}"));
        validate(&s).unwrap();
        let got = volume(&s);
        assert!(
            (got - want).abs() < 2e-5,
            "{what} {op:?}: {got} statt {want}"
        );
        assert_eq!(s.faces.len(), faces, "{what} {op:?}");
    }
}

/// Kegel r 6, Höhe 12, rund und auf 0,6 gestaucht; Stab r 1, sein Mantel geht durch die Spitze. Er
/// liegt daneben (die Kurve beginnt und endet in der Spitze) oder darunter (sie läuft um sie herum).
#[test]
fn a_cone_tip_on_a_cylinder_wall() {
    let cone = k().make_cone(6.0, 12.0).unwrap();
    let oval = cone.scaled(DVec3::ZERO, v3(1.0, 0.6, 1.0)).unwrap();
    let rod = at(&k().make_cylinder(1.0, 40.0).unwrap(), 0.0, 0.0, -20.0);
    for (name, c, axis, beside, below) in [
        ("rund", &cone, v3(1.0, 0.0, 0.0), 0.015128, 1.779622),
        ("rund", &cone, v3(1.0, 0.3, 0.1), 0.015593, 1.807441),
        ("rund", &cone, v3(0.2, 1.0, -0.3), 0.019950, 2.050745),
        ("oval", &oval, v3(1.0, 0.0, 0.0), 0.002484, 1.178796),
        ("oval", &oval, v3(1.0, 0.3, 0.1), 0.002923, 1.187426),
        ("oval", &oval, v3(0.2, 1.0, -0.3), 0.012012, 1.212535),
        ("oval", &oval, v3(1.0, 1.0, 0.0), 0.005707, 1.119562),
        (
            "rund, geneigt",
            &cone,
            v3(1.0, 0.0, -0.4),
            0.024865,
            2.296522,
        ),
        (
            "oval, geneigt",
            &oval,
            v3(1.0, 0.0, -0.4),
            0.004255,
            1.546289,
        ),
    ] {
        let axis = axis.normalize();
        let turn = DMat4::from_quat(DQuat::from_rotation_arc(DVec3::Z, axis));
        let side = axis.cross(DVec3::Z).normalize();
        let under = axis.cross(side).normalize();
        for (which, side, common) in [("daneben", side, beside), ("darunter", under, below)] {
            let place = DMat4::from_translation(v3(0.0, 0.0, 12.0) + side) * turn;
            let what = format!("{name} {axis:.2} {which}");
            all(&what, c, &moved(&rod, &place), common, [2, 3, 5]);
        }
    }
}

/// Zwischen „daneben“ und „darunter“: Die Kurve verlässt die Spitze über weniger oder mehr als einen
/// halben Umlauf.
#[test]
fn the_curve_leaves_the_tip_at_any_angle() {
    let cone = k().make_cone(6.0, 12.0).unwrap();
    let oval = cone.scaled(DVec3::ZERO, v3(1.0, 0.6, 1.0)).unwrap();
    let rod = at(&k().make_cylinder(1.0, 40.0).unwrap(), 0.0, 0.0, -20.0);
    let axis = v3(1.0, 0.3, -0.1).normalize();
    let turn = DMat4::from_quat(DQuat::from_rotation_arc(DVec3::Z, axis));
    let side = axis.cross(DVec3::Z).normalize();
    let under = axis.cross(side).normalize();
    for (name, c, want) in [
        ("rund", &cone, [0.001340, 0.070499, 0.160091]),
        ("oval", &oval, [0.000039, 0.026619, 0.075693]),
    ] {
        for (angle, common) in [-0.2f64, 0.2, 0.35].into_iter().zip(want) {
            let out = side * angle.cos() + under * angle.sin();
            let place = DMat4::from_translation(v3(0.0, 0.0, 12.0) + out) * turn;
            let what = format!("{name} {angle}");
            all(&what, c, &moved(&rod, &place), common, [2, 3, 5]);
        }
    }
}

/// Streckung (100; 0,02; 1): 2000 mm lang und 0,4 mm dick.
#[test]
fn extremely_flat_bodies_can_be_cut() {
    let flat = |s: &Solid| s.scaled(DVec3::ZERO, v3(100.0, 0.02, 1.0)).unwrap();
    let rod = flat(&at(
        &k().make_cylinder(10.0, 20.0).unwrap(),
        0.0,
        0.0,
        -10.0,
    ));
    let cone = flat(&at(&k().make_cone(10.0, 20.0).unwrap(), 0.0, 0.0, -10.0));
    let cut = k().make_box(v3(4000.0, 40.0, 40.0)).unwrap();
    let cut = at(&cut, 100.0, -20.0, -20.0);
    let bore = at(&k().make_cylinder(3.0, 40.0).unwrap(), 200.0, 0.0, -20.0);
    let turn = DMat4::from_axis_angle(v3(1.0, 2.0, -0.5).normalize(), 0.8);
    for place in [DMat4::IDENTITY, turn] {
        let [rod, cone, cut, bore] = [&rod, &cone, &cut, &bore].map(|s| moved(s, &place));
        all("Zylinder", &rod, &cut, ROD_CUT, [4, 4, 9]);
        all("Kegel", &cone, &cut, CONE_CUT, [3, 3, 8]);
        all("Zylinder, Bohrung", &rod, &bore, ROD_BORE, [6, 8, 9]);
    }
}

const ROD_CUT: f64 = 5484.520_65;
const CONE_CUT: f64 = 1699.499_52;
const ROD_BORE: f64 = 46.996_662;

/// Bei der Kugel zählt eine Verknüpfung: Das Volumen so flacher Freiformflächen rechnet lange.
#[test]
fn an_extremely_flat_ball_can_be_cut() {
    let ball = k().make_sphere(10.0).unwrap();
    let ball = ball.scaled(DVec3::ZERO, v3(100.0, 0.02, 1.0)).unwrap();
    let bore = at(&k().make_cylinder(3.0, 40.0).unwrap(), 200.0, 0.0, -20.0);
    let got = k().boolean(&ball, &bore, BoolOp::Intersection).unwrap();
    validate(&got).unwrap();
    assert!((volume(&got) - 36.171_722).abs() < 1e-5, "{}", volume(&got));
    let cut = k().make_box(v3(4000.0, 40.0, 40.0)).unwrap();
    let cut = at(&cut, 100.0, -20.0, -20.0);
    let got = k().boolean(&ball, &cut, BoolOp::Intersection).unwrap();
    // Kappe der Kugel ab x 1, Höhe 9, mal 2.
    let cap = 2.0 * PI * 81.0 * 21.0 / 3.0;
    assert!((volume(&got) - cap).abs() < 1e-4, "{}", volume(&got));
}
