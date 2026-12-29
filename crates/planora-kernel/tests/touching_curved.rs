//! Gekrümmte Flächen, die sich nur berühren, ohne Nachbarn zu sein (T-C14). Nicht in Fusion gemessen;
//! die Volumen folgen aus den Körpern selbst.

mod face_common;
mod shell_common;

use face_common::ellipsoid;
use planora_kernel::BooleanError;
use planora_kernel::primitives::make_torus;
use planora_kernel::*;
use planora_math::{DMat4, DVec3, PI};
use shell_common::*;

fn at(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
    moved(s, &DMat4::from_translation(v3(x, y, z)))
}

/// Alle Verknüpfungen von `a` und `b`, die genau `common` gemeinsam haben.
#[track_caller]
fn all(what: &str, a: &Solid, b: &Solid, common: f64) {
    let (va, vb) = (volume(a), volume(b));
    for (op, want) in [
        (BoolOp::Intersection, common),
        (BoolOp::Difference, va - common),
        (BoolOp::Union, va + vb - common),
    ] {
        let got = k().boolean(a, b, op);
        if want == 0.0 {
            let empty = BooleanError::EmptyResult.to_string();
            assert_eq!(got.unwrap_err().to_string(), empty, "{what}");
            continue;
        }
        let s = got.unwrap_or_else(|e| panic!("{what} {op:?}: {e}"));
        validate(&s).unwrap();
        let v = volume(&s);
        assert!((v - want).abs() < 1e-4, "{what} {op:?}: {v} statt {want}");
    }
}

#[test]
fn bodies_that_only_touch_can_be_combined() {
    let rod = k().make_cylinder(5.0, 20.0).unwrap();
    let ball = k().make_sphere(5.0).unwrap();
    let small = k().make_sphere(2.0).unwrap();
    let ring = make_torus(10.0, 3.0);
    let oval = rod.scaled(DVec3::ZERO, v3(1.0, 0.6, 1.0)).unwrap();
    let plate = at(
        &k().make_box(v3(40.0, 40.0, 10.0)).unwrap(),
        -20.0,
        -20.0,
        -10.0,
    );
    let lying = moved(&rod, &DMat4::from_rotation_y(PI / 2.0));
    let block = at(
        &k().make_box(v3(40.0, 40.0, 20.0)).unwrap(),
        -20.0,
        -20.0,
        0.0,
    );
    let bored = minus(&block, &rod);
    let whole = |s: &Solid| volume(s);
    for (what, a, b, inner) in [
        ("Stab an Stab", &rod, at(&rod, 10.0, 0.0, 3.0), false),
        ("Stäbe gekreuzt", &rod, at(&lying, -10.0, 10.0, 10.0), false),
        ("Oval an Oval", &oval, at(&oval, 10.0, 0.0, 3.0), false),
        (
            "Stab auf Platte",
            &plate,
            at(&lying, -10.0, 0.0, 5.0),
            false,
        ),
        ("Kugel auf Platte", &plate, at(&ball, 0.0, 0.0, 5.0), false),
        ("Kugel an Kante", &plate, at(&ball, 25.0, 0.0, 0.0), false),
        ("Kugel an Kugel", &ball, at(&ball, 0.0, 0.0, 10.0), false),
        ("Kugel in Bohrung", &bored, at(&ball, 0.0, 0.0, 10.0), false),
        ("Ring auf Platte", &plate, at(&ring, 0.0, 0.0, 3.0), false),
        (
            "Ellipsoid auf Platte",
            &plate,
            at(&ellipsoid(), 0.0, 0.0, 16.0),
            false,
        ),
        ("Kugel im Stab", &rod, at(&ball, 0.0, 0.0, 10.0), true),
        ("Kugel in Kugel", &ball, at(&small, 3.0, 0.0, 0.0), true),
        ("Ring in Platte", &plate, at(&ring, 0.0, 0.0, -3.0), true),
    ] {
        let common = if inner { whole(&b) } else { 0.0 };
        // Innen berührt: Die Vereinigung ist der größere Körper, der Schnitt der kleinere.
        all(what, a, &b, common);
    }
}

/// Eine Bohrung, die von innen genau an die Wand stößt, auch wenn die Nähte beider Mäntel auf der
/// Berührlinie liegen. Rohr mit Zapfen: in Fusion gemessen (T-C11).
#[test]
fn a_hole_touching_a_round_wall_from_inside() {
    let rod = k().make_cylinder(5.0, 20.0).unwrap();
    let pin = k().make_cylinder(3.0, 40.0).unwrap();
    let inner = PI * 9.0 * 20.0;
    for turn in [1.0, PI] {
        let pin = at(&moved(&pin, &DMat4::from_rotation_z(turn)), 2.0, 0.0, -10.0);
        all("gedreht", &rod, &pin, inner);
    }
    let on_seam = at(&pin, 2.0, 0.0, -10.0);
    all("auf der Naht", &rod, &on_seam, inner);
    all(
        "knapp darunter",
        &rod,
        &at(&pin, 1.999_999, 0.0, -10.0),
        inner,
    );
    all("knapp innen", &rod, &at(&pin, 1.99, 0.0, -10.0), inner);
}

/// Die vier in Fusion gemessenen Berührungen (T-C11), alle mit den Nähten auf der Berührlinie oder am
/// ebenen Rand. Kein Fehler, keine Warnung.
#[test]
fn touching_from_inside_as_measured() {
    let cylinder = |r: f64, h: f64| k().make_cylinder(r, h).unwrap();
    let drill = |r: f64, x: f64, y: f64| at(&cylinder(r, 40.0), x, y, -10.0);
    let block = k().make_box(v3(40.0, 40.0, 10.0)).unwrap();
    let once = minus(&block, &drill(5.0, 15.0, 20.0));
    let tube = minus(&cylinder(10.0, 10.0), &drill(6.0, 0.0, 0.0));
    let difference = BoolOp::Difference;
    for (what, a, b, op, want) in [
        (
            "Quader",
            &block,
            drill(5.0, 5.0, 20.0),
            difference,
            15214.602,
        ),
        (
            "Zylinder",
            &cylinder(10.0, 10.0),
            drill(5.0, 5.0, 0.0),
            difference,
            2356.194,
        ),
        (
            "Loch an Loch",
            &once,
            drill(5.0, 25.0, 20.0),
            difference,
            14429.204,
        ),
        (
            "Rohr",
            &tube,
            at(&cylinder(2.0, 10.0), 4.0, 0.0, 0.0),
            BoolOp::Union,
            2136.283,
        ),
    ] {
        let s = k()
            .boolean(a, &b, op)
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        validate(&s).unwrap();
        let v = volume(&s);
        assert!((v - want).abs() < 6e-4, "{what}: {v} statt {want}");
    }
}
