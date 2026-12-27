//! Ansichten von Körpern ohne Gewinde bleiben, wie sie vor dem Beschleunigen der
//! Gewindeansichten waren (Task 8c): je Ansicht die Striche und, sichtbar und verdeckt getrennt,
//! Zahl und Bildlänge der Stücke. Die Tabelle `fixtures/views_unchanged.txt` stammt aus der Fassung
//! davor (812e2b2c). Weil dieselbe Kreislinie seitdem ohne Zerlegung erkannt wird, entfallen
//! überzählige Teilstellen; auf die Stücke wirkt das nicht.

#[path = "common/model.rs"]
#[allow(dead_code)]
mod model;

use model::*;
use planora_drawing::{Basis, DrawBody, ViewKind, Visibility, compute_view};
use planora_exchange::Progress;
use planora_kernel::Solid;
use planora_math::DVec3;
use std::fmt::Write;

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

/// Zeilen `Körper Ansicht Striche (Zahl Länge) (Zahl Länge)`: sichtbar, dann verdeckt; `Fehler`,
/// wo die Ansicht nicht geht (Umriss an einem Pol).
fn table() -> String {
    let mut out = String::new();
    for (name, solid) in &solids() {
        let body = [DrawBody {
            name: name.clone(),
            solid,
        }];
        for kind in [ViewKind::Front, ViewKind::Top, ViewKind::Isometric] {
            let Ok(v) = compute_view(&body, kind, &Progress::new()) else {
                writeln!(out, "{name} {kind:?} Fehler").unwrap();
                continue;
            };
            let basis = Basis::of(kind);
            write!(out, "{name} {kind:?} {}", v.strokes.len()).unwrap();
            for vis in [Visibility::Visible, Visibility::Hidden] {
                let of = v.pieces.iter().filter(|p| p.vis == vis);
                let length: f64 = of
                    .clone()
                    .map(|p| {
                        let at = |i: usize| {
                            let t = p.t0 + (p.t1 - p.t0) * i as f64 / 64.0;
                            v.strokes[p.stroke].point2(&basis, t)
                        };
                        (0..64).map(|i| at(i).distance(at(i + 1))).sum::<f64>()
                    })
                    .sum();
                write!(out, " {} {length:.7}", of.count()).unwrap();
            }
            out.push('\n');
        }
    }
    out
}

#[test]
fn views_without_threads_stay_as_they_were() {
    let got = table();
    // Tabelle neu schreiben (mit der Fassung, gegen die verglichen werden soll).
    if let Ok(path) = std::env::var("PLANORA_WRITE_VIEWS") {
        std::fs::write(path, &got).unwrap();
        return;
    }
    let want = include_str!("fixtures/views_unchanged.txt");
    assert_eq!(got.lines().count(), want.lines().count());
    for (g, w) in got.lines().zip(want.lines()) {
        let (g, w): (Vec<&str>, Vec<&str>) = (g.split(' ').collect(), w.split(' ').collect());
        assert_eq!(g.len(), w.len(), "{g:?} gegen {w:?}");
        for (x, y) in g.iter().zip(&w) {
            let same = match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(a), Ok(b)) => (a - b).abs() <= 1e-5,
                _ => x == y,
            };
            assert!(same, "{g:?} gegen {w:?}");
        }
    }
}
