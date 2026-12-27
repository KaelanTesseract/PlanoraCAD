//! Ansichten bleiben, wie sie vor dem Beschleunigen der Gewindeansichten waren (Task 8c): Körper
//! ohne Gewinde und Bolzen mit zwei und vier modellierten Gängen, mit und ohne Querloch. Die Tabelle
//! `fixtures/views_unchanged.txt` stammt aus der Fassung davor (812e2b2c), siehe [`row`]. Weil
//! dieselbe Kreislinie seitdem ohne Zerlegung erkannt wird, entfallen überzählige Teilstellen; auf
//! die Stücke wirkt das nicht.

#[path = "common/bolt.rs"]
mod bolt;
#[path = "common/model.rs"]
#[allow(dead_code)]
mod model;

use bolt::{bolt, drilled};
use model::*;
use planora_drawing::{Basis, DrawBody, Piece, ViewKind, ViewLines, Visibility, compute_view};
use planora_exchange::Progress;
use planora_kernel::{Curve, Solid};
use planora_math::{DVec2, DVec3};
use std::fmt::Write;

/// Zulässiger Unterschied der Länge (mm), des Moments (mm²) und der Stückzahl. Stücke bis 0,02 mm darf
/// der Vergleich übersehen.
///
/// So grob, weil Rundung in der letzten Stelle (anderes `sin` und `cos` unter Linux) Ansichten bewegt, in
/// denen Linien genau aufeinander liegen. Gemessen mit allen Körpern, um 1e-15 bis 1e-12 rad gedreht:
/// Gewinde von oben bis 1,3e-3 mm und zwei Stücke, Torus von vorn bis 8e-3 mm und 8e-2 mm², zwei
/// Zufallskörper ein Stück; alle anderen unter 1e-5 mm. Was fehlt oder kippt, ist länger
/// (`losing_or_flipping_a_helix_is_noticed`).
const LENGTH_TOL: f64 = 0.02;
const MOMENT_TOL: f64 = 0.5;
const COUNT_TOL: f64 = 3.0;

/// Feste Körper, gerade und verdreht, dazu zufällige.
fn solids() -> Vec<(String, Solid)> {
    let d = DVec3::new(0.3, 0.5, 0.8).normalize();
    let block = box_solid(30.0, 30.0, 30.0);
    let fixed = [
        ("quader", box_solid(10.0, 20.0, 30.0)),
        ("zylinder", cylinder_solid(5.0, 20.0)),
        ("kugel", sphere_solid(7.0)),
        ("kegel", cone_solid(6.0, 2.0, 9.0)),
        ("schraeg", slanted_cylinder_solid(5.0, 20.0)),
        ("torus", torus_solid(10.0, 3.0)),
        ("pol", nurbs_pole_solid()),
        ("beule", bulged_plate_solid()),
        (
            "eine_rundung",
            box_with_one_rounded_edge(10.0, 20.0, 30.0, 2.0),
        ),
        ("gerundet", rounded_box(10.0, 20.0, 30.0, 2.0)),
        ("kreuzloch", cylinder_cross_hole(5.0, 20.0, 2.0)),
        ("kugel_auf_quader", sphere_on_box(10.0, 4.0)),
        ("loch", box_with_hole(10.0, 20.0, 30.0, 2.0, DVec3::Z)),
        ("lochplatte", plate_with_holes(4, 4, 10.0, 3.0, 5.0)),
        ("kerbe", notched_cylinder(5.0, 20.0, 5.0, 8.0)),
        ("kugelloch", sphere_with_radial_hole(10.0, 3.0, d)),
        ("winkel", l_bracket(10.0, 20.0, 30.0, 3.0)),
        (
            "schlitz",
            slanted_slot(&block, DVec3::splat(15.0), 3.0, 4.0, 25.0),
        ),
    ];
    let mut out: Vec<(String, Solid)> = Vec::new();
    for (name, s) in fixed {
        out.push((format!("{name}_gedreht"), rotated(&s, d, 0.7)));
        out.push((name.into(), s));
    }
    out.extend((0..40).map(|k| (format!("zufall{k}"), random_body(k))));
    out
}

/// Zeilen des Körpers `solid`, eine je Ansicht (siehe [`row`]).
fn rows(name: &str, solid: &Solid) -> String {
    let body = [DrawBody {
        name: name.into(),
        solid,
    }];
    [ViewKind::Front, ViewKind::Top, ViewKind::Isometric]
        .map(|kind| match compute_view(&body, kind, &Progress::new()) {
            Ok(v) => format!("{}\n", row(name, kind, &v)),
            // Umriss an einem Pol.
            Err(_) => format!("{name} {kind:?} Fehler\n"),
        })
        .concat()
}

/// `Körper Ansicht Striche` und je Sichtbarkeit (sichtbar, verdeckt) `Zahl Länge Mx My`: Länge und
/// Moment (Länge mal Mitte, im Bild) aller Stücke zusammen. Das Moment verrät verschobene Stücke
/// gleicher Länge.
fn row(name: &str, kind: ViewKind, v: &ViewLines) -> String {
    let mut out = format!("{name} {kind:?} {}", v.strokes.len());
    for vis in [Visibility::Visible, Visibility::Hidden] {
        let (mut count, mut length, mut moment) = (0, 0.0, DVec2::ZERO);
        for p in v.pieces.iter().filter(|p| p.vis == vis) {
            let (l, m) = measure(v, p, &Basis::of(kind));
            count += 1;
            length += l;
            moment += m;
        }
        write!(out, " {count} {length:.7} {:.7} {:.7}", moment.x, moment.y).unwrap();
    }
    out
}

/// Bildlänge und Moment eines Stücks.
fn measure(v: &ViewLines, p: &Piece, basis: &Basis) -> (f64, DVec2) {
    let at = |i: usize| {
        let t = p.t0 + (p.t1 - p.t0) * i as f64 / 64.0;
        v.strokes[p.stroke].point2(basis, t)
    };
    (0..64).fold((0.0, DVec2::ZERO), |(length, moment), i| {
        let (a, b) = (at(i), at(i + 1));
        let l = a.distance(b);
        (length + l, moment + (a + b) * 0.5 * l)
    })
}

/// Vergleicht die Ansichten von `solids` mit ihren Zeilen der Tabelle.
///
/// Mit `PLANORA_WRITE_VIEWS=<Ordner>` schreibt der Test stattdessen seine Zeilen nach
/// `<Ordner>/<part>.txt` (mit der Fassung aufrufen, gegen die verglichen werden soll).
fn check(part: &str, solids: &[(String, Solid)]) {
    let got: String = solids.iter().map(|(n, s)| rows(n, s)).collect();
    if let Ok(dir) = std::env::var("PLANORA_WRITE_VIEWS") {
        std::fs::write(format!("{dir}/{part}.txt"), &got).unwrap();
        return;
    }
    let names: Vec<&str> = solids.iter().map(|(n, _)| n.as_str()).collect();
    let want: Vec<&str> = include_str!("fixtures/views_unchanged.txt")
        .lines()
        .filter(|l| names.contains(&l.split(' ').next().unwrap()))
        .collect();
    assert_eq!(got.lines().count(), want.len());
    let wrong: Vec<String> = got
        .lines()
        .zip(want)
        .filter(|(g, w)| !same_row(g, w))
        .map(|(g, w)| format!("jetzt  {g}\nvorher {w}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Gleicht `got` der Zeile `want` bis auf Rundung? Name, Ansicht und Zahl der Striche genau.
fn same_row(got: &str, want: &str) -> bool {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.split(' ').collect(), want.split(' ').collect());
    let near = |(k, (x, y)): (usize, (&&str, &&str))| {
        let tol = [COUNT_TOL, LENGTH_TOL, MOMENT_TOL, MOMENT_TOL][k % 4];
        (x.parse::<f64>().unwrap() - y.parse::<f64>().unwrap()).abs() <= tol
    };
    g.len() == w.len()
        && g.iter().zip(&w).take(3).all(|(x, y)| x == y)
        && g.iter().zip(&w).skip(3).enumerate().all(near)
}

#[test]
fn views_without_threads_stay_as_they_were() {
    check("ohne_gewinde", &solids());
}

/// Bolzen M10 mit `turns` Gängen, mit `hole` samt Querloch in dieser Höhe.
fn thread(turns: u32, hole: Option<f64>) -> [(String, Solid); 1] {
    let s = bolt(turns);
    [match hole {
        Some(z) => (format!("gewinde{turns}_querloch"), drilled(&s, z)),
        None => (format!("gewinde{turns}"), s),
    }]
}

#[test]
fn two_turns_stay_as_they_were() {
    check("zwei", &thread(2, None));
}

#[test]
fn two_turns_with_a_cross_hole_stay_as_they_were() {
    check("zwei_querloch", &thread(2, Some(1.6)));
}

#[test]
fn four_turns_stay_as_they_were() {
    check("vier", &thread(4, None));
}

#[test]
fn four_turns_with_a_cross_hole_stay_as_they_were() {
    check("vier_querloch", &thread(4, Some(3.1)));
}

/// Der Vergleich ist trotz der Toleranzen scharf: Fehlt ein einziges Stück einer Schraubenlinie oder
/// kippt seine Sichtbarkeit, fällt es auf.
#[test]
fn losing_or_flipping_a_helix_is_noticed() {
    let [(name, solid)] = &thread(2, None);
    let body = [DrawBody {
        name: name.clone(),
        solid,
    }];
    for kind in [ViewKind::Front, ViewKind::Top, ViewKind::Isometric] {
        let v = compute_view(&body, kind, &Progress::new()).unwrap();
        let whole = row(name, kind, &v);
        assert!(same_row(&whole, &whole));
        let (mut checked, mut tiny) = (0, 0);
        for (i, p) in v.pieces.iter().enumerate() {
            if !matches!(v.strokes[p.stroke].curve, Curve::Nurbs(_)) {
                continue;
            }
            // Kürzer als die Strichbreite: Solche Reste darf der Vergleich übersehen.
            if measure(&v, p, &Basis::of(kind)).0 <= LENGTH_TOL {
                tiny += 1;
                continue;
            }
            let mut without = v.clone();
            without.pieces.remove(i);
            assert!(!same_row(&row(name, kind, &without), &whole), "{i} fehlt");
            let mut flipped = v.clone();
            flipped.pieces[i].vis = match p.vis {
                Visibility::Visible => Visibility::Hidden,
                Visibility::Hidden => Visibility::Visible,
            };
            assert!(!same_row(&row(name, kind, &flipped), &whole), "{i} kippt");
            checked += 1;
        }
        println!("{kind:?}: {checked} geprüft, {tiny} winzig");
        assert!(
            checked >= 6 && tiny * 4 <= checked,
            "{kind:?}: {checked}, {tiny}"
        );
    }
}
