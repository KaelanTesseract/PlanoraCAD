//! Flächen versetzen an Körpern ohne Rundungen (Teilprojekt 13, Etappe 2). Sollwerte aus Fusion:
//! Entwurf §9, Fälle O, N und U.

mod face_common;
mod shell_common;

use face_common::*;
use planora_kernel::*;
use planora_math::DVec3;
use shell_common::*;

const X: DVec3 = DVec3::X;
const Z: DVec3 = DVec3::Z;

/// Je Fall: Abstand, Volumen, Flächenzahl.
fn each(name: &str, s: &Solid, faces: &[Id<Face>], cases: &[(f64, f64, usize)]) {
    for &(d, v, f) in cases {
        expect(&format!("{name} {d:+}"), offset(s, faces, d), v, f);
    }
}

#[test]
fn box_top_and_all() {
    let s = quader();
    let top = [plane_at(&s, Z, 20.0)];
    each("O1", &s, &top, &[(5.0, 30000.0, 6), (-5.0, 18000.0, 6)]);
    expect_vanished("O1c", offset(&s, &top, -20.0));
    let all: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    each("O8/U4", &s, &all, &[(2.0, 35904.0, 6), (-9.0, 528.0, 6)]);
}

#[test]
fn pocket_floor_and_wall() {
    let s = pocket();
    let floor = [plane_at(&s, Z, 15.0)];
    each(
        "O6",
        &s,
        &floor,
        &[
            (3.0, 23800.0, 11),
            (5.0, 24000.0, 6),
            (8.0, 24300.0, 11),
            (-15.0, 22000.0, 10),
            (-17.0, 22000.0, 10),
        ],
    );
    let wall = [plane_at(&s, X, 15.0)];
    each(
        "N5",
        &s,
        &wall,
        &[
            (3.0, 23650.0, 11),
            (10.0, 24000.0, 6),
            (12.0, 24000.0, 6),
            (-15.0, 22750.0, 10),
            (-18.0, 22750.0, 10),
        ],
    );
}

#[test]
fn step_up_and_down() {
    let s = step();
    each(
        "N17 Stufe",
        &s,
        &[plane_at(&s, Z, 10.0)],
        &[
            (5.0, 21000.0, 8),
            (10.0, 24000.0, 6),
            (13.0, 25800.0, 8),
            (-10.0, 12000.0, 6),
            (-12.0, 12000.0, 6),
        ],
    );
    each(
        "N17 oben",
        &s,
        &[plane_at(&s, Z, 20.0)],
        &[(-10.0, 12000.0, 6), (-13.0, 10200.0, 8)],
    );
}

#[test]
fn bore_and_boss() {
    let s = bored(20.0);
    let area = |r: f64| 24000.0 - planora_math::PI * r * r * 20.0;
    each(
        "O3",
        &s,
        &cylinder_r(&s, 4.0),
        &[
            (1.0, area(3.0), 7),
            (-1.0, area(5.0), 7),
            (4.0, 24000.0, 6),
            (6.0, 24000.0, 6),
        ],
    );
    let s = round_boss();
    each(
        "N4 Mantel",
        &s,
        &cylinder_r(&s, 4.0),
        &[
            (2.0, 25130.9734, 8),
            (-2.0, 24125.6637, 8),
            (-4.0, 24000.0, 6),
            (-6.0, 24000.0, 6),
        ],
    );
    each(
        "N4 Deckel",
        &s,
        &[plane_at(&s, Z, 30.0)],
        &[
            (-5.0, 24251.3274, 8),
            (-10.0, 24000.0, 6),
            (-13.0, 23849.2036, 8),
        ],
    );
}

#[test]
fn cone() {
    let s = frustum();
    each(
        "N16 Deckel",
        &s,
        &[plane_at(&s, Z, 10.0)],
        &[
            (5.0, 2061.6702, 3),
            (9.0, 2094.1333, 3),
            (12.0, 2094.3951, 2),
            (-5.0, 1210.8222, 3),
        ],
    );
    let mantle: Vec<_> = s
        .faces
        .iter()
        .filter(|(_, f)| matches!(f.surface, Surface::Cone { .. }))
        .map(|(id, _)| id)
        .collect();
    each(
        "N16 Mantel",
        &s,
        &mantle,
        &[
            (2.0, 3043.3976, 3),
            (-3.0, 605.4416, 3),
            (-5.0, 179.6074, 2),
        ],
    );
}

#[test]
fn side_meets_bore() {
    let s = bored(30.0);
    each(
        "N18",
        &s,
        &[plane_at(&s, X, 40.0)],
        &[
            (-8.0, 18391.2295, 8),
            (-14.0, 15600.0, 6),
            (-16.0, 14400.0, 6),
        ],
    );
}

/// Fusion liefert bei −6 V 19394,6904: Die Ebene berührt die Bohrung nur längs einer Linie. Solche
/// Keile mit Winkel null kennt die Gültigkeitsprüfung nicht; es kommt eine klare Meldung.
#[test]
fn exact_touch_is_a_clear_error() {
    let s = bored(30.0);
    let side = [plane_at(&s, X, 40.0)];
    let e = offset(&s, &side, -6.0).unwrap_err();
    assert_eq!(e.to_string(), planora_i18n::t("kernel-face-op-touching"));
    expect(
        "knapp davor",
        offset(&s, &side, -5.99),
        34.01 * 600.0 - 320.0 * planora_math::PI,
        7,
    );
}

#[test]
fn whole_cylinder() {
    let s = circle_at(0.0, 0.0, 10.0, 0.0, 20.0);
    expect_vanished("N20", offset(&s, &cylinder_r(&s, 10.0), -10.0));
}

#[test]
fn counterbore_mantle_and_floor() {
    let s = counterbore();
    each(
        "N21 Mantel",
        &s,
        &cylinder_r(&s, 8.0),
        &[
            (3.0, 22853.3187, 9),
            (4.0, 22994.6904, 7),
            (5.0, 23104.6461, 9),
            (-2.0, 21675.2214, 9),
        ],
    );
    each(
        "N21 Boden",
        &s,
        &[plane_at(&s, Z, 15.0)],
        &[
            (5.0, 22994.6904, 7),
            (7.0, 23296.2832, 9),
            (-15.0, 19978.7614, 7),
        ],
    );
}

#[test]
fn split_corner() {
    let s = pyramid(10.0);
    expect("Pyramide", Ok(vec![s.clone()]), 4000.0 / 3.0, 5);
    let one = faces_where(&s, |_, n| n.z > 0.1 && n.y > 0.1);
    assert_eq!(one.len(), 1);
    each(
        "N3 eine",
        &s,
        &one,
        &[(1.0, 1474.7547, 5), (-1.0, 1192.1477, 5)],
    );
    let all = faces_where(&s, |_, n| n.z > 0.1);
    each("N3 alle", &s, &all, &[(1.0, 1982.7900, 5)]);
}

#[test]
fn turned_twice() {
    let walls = |s: &Solid| faces_where(s, |p, n| p.z > 20.0 && n.z.abs() < 0.1);
    let s = square_boss(10.0);
    each(
        "U1",
        &s,
        &walls(&s),
        &[(-4.0, 24040.0, 11), (-5.0, 24000.0, 6), (-6.0, 24040.0, 11)],
    );
    let two = faces_where(&s, |p, n| p.z > 20.0 && n.x.abs() > 0.9);
    each("U1c", &s, &two, &[(-6.0, 24000.0, 6)]);
    let mut with_top = walls(&s);
    with_top.push(plane_at(&s, Z, 30.0));
    each("U2c", &s, &with_top, &[(-12.0, 23608.0, 11)]);
    let s = square_boss(16.0);
    each("U1b", &s, &walls(&s), &[(-6.0, 24000.0, 6)]);
    let s = pocket();
    let mut inner = faces_where(&s, |p, n| {
        n.z.abs() < 0.1 && p.x > 14.0 && p.x < 26.0 && p.y > 9.0 && p.y < 21.0
    });
    assert_eq!(inner.len(), 4);
    each("U2", &s, &inner, &[(6.0, 23980.0, 11)]);
    inner.push(plane_at(&s, Z, 15.0));
    each("U2b", &s, &inner, &[(8.0, 24108.0, 11)]);
}

#[test]
fn frustum_to_the_tip() {
    let s = pyramid(6.0);
    let top = [plane_at(&s, Z, 6.0)];
    each("U3", &s, &top, &[(3.0, 1332.0, 6), (4.0, 4000.0 / 3.0, 5)]);
    // Zwei Pyramiden, die sich in einem Punkt berühren: 4000/3 + 4·4·2/3.
    let got = offset(&s, &top, 6.0).unwrap();
    let list: Vec<_> = got.iter().map(|b| (volume(b), k().counts(b).0)).collect();
    assert_eq!(list.iter().map(|x| x.1).sum::<usize>(), 10, "{list:?}");
    assert!(
        (list.iter().map(|x| x.0).sum::<f64>() - 1344.0).abs() < 1e-3,
        "{list:?}"
    );
}

#[test]
fn body_turned_inside_out_vanishes() {
    let s = quader();
    let all: Vec<_> = s.faces.iter().map(|(id, _)| id).collect();
    expect_vanished("U4 -11", offset(&s, &all, -11.0));
    expect_vanished("U4 -16", offset(&s, &all, -16.0));
    let sides = faces_where(&s, |_, n| n.z.abs() < 0.1);
    each("U5", &s, &sides, &[(-14.0, 480.0, 6)]);
    expect_vanished("U5 -16", offset(&s, &sides, -16.0));
    let two = faces_where(&s, |_, n| n.x.abs() > 0.9);
    expect_vanished("U6", offset(&s, &two, -21.0));
}
