//! Viele Löcher auf einmal abziehen (Tempo, 0.0.2-dev.10): dasselbe Ergebnis wie einzeln, auch für
//! spätere Schritte.

use crate::pattern_features::*;
use crate::pattern_holes::{ALL, THICK, block, drill};
use planora_feature::extrude_options::BodyOp;
use planora_feature::hole::HoleExtent;
use planora_feature::pattern::features::Compute;
use planora_feature::pattern::step::PatternLayout;
use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::*;
use planora_kernel::boolean::checks_for_tests;
use planora_kernel::{Face, Solid};
use planora_math::DVec3;
use std::time::{Duration, Instant};

fn slab(d: &mut Document, x: f64, y: f64) -> FeatureId {
    let kind = FeatureKind::Box {
        size: DVec3::new(x, y, 10.0),
        origin: DVec3::ZERO,
    };
    d.add_feature("Platte", kind).unwrap()
}

fn one_by_one(work: impl FnOnce() -> Document) -> Document {
    one_by_one_for_tests(true);
    let d = work();
    one_by_one_for_tests(false);
    d
}

/// Die Ecken einer Fläche, sortiert.
fn corners(s: &Solid, f: &Face) -> String {
    let mut out: Vec<String> = f
        .inner
        .iter()
        .chain([&f.outer])
        .flat_map(|l| &l.half_edges)
        .filter_map(|h| s.edges.get(h.edge))
        .flat_map(|e| [e.start, e.end])
        .map(|v| {
            let p = s.vertices[v].point + DVec3::splat(1e-9);
            format!("{:.5} {:.5} {:.5}", p.x, p.y, p.z)
        })
        .collect();
    out.sort();
    out.join("; ")
}

/// Status, Körper (Volumen, Flächen mit Marke und Lage) aller Schritte.
fn picture(d: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for f in d.features() {
        out.push(format!("{} {:?}", f.name, f.status));
        for index in 0.. {
            let Some(s) = d.body(BodyRef {
                feature: f.id,
                index,
            }) else {
                break;
            };
            let mut faces: Vec<String> = s
                .faces
                .iter()
                .map(|(_, f)| format!("{:?} {}", f.tag, corners(s, f)))
                .collect();
            faces.sort();
            out.push(format!("Körper {index} mit {}", faces.len()));
            out.extend(faces);
        }
    }
    for (v, n) in bodies(d) {
        out.push(format!("{v:.6} {n}"));
    }
    out
}

/// Wie [`picture`] bei einem Aufbau mit Schritten dahinter, gegen den alten Weg.
#[track_caller]
fn same(build: impl Fn() -> Document) -> Document {
    let (new, old) = (build(), one_by_one(&build));
    let (a, b) = (picture(&new), picture(&old));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a, b);
    }
    assert_eq!(a.len(), b.len());
    new
}

fn grid(n: usize, step: f64) -> Vec<(f64, f64)> {
    (0..n * n)
        .map(|k| (10.0 + step * (k % n) as f64, 10.0 + step * (k / n) as f64))
        .collect()
}

/// Schritt `step`, `n` mal `n` im Abstand `value`.
fn square(d: &mut Document, step: FeatureId, n: usize, value: f64, mode: Compute) -> FeatureId {
    let FeatureKind::Pattern(mut p) = pattern(&[step], n as f64, value, mode) else {
        unreachable!()
    };
    if let PatternLayout::Rect { second, .. } = &mut p.layout {
        second.axis = Some(AxisRef::Standard(StdAxis::Y));
        second.count = n as f64;
        second.value = value;
    }
    add(d, FeatureKind::Pattern(p))
}

#[test]
fn a_grid_of_holes_and_the_steps_behind_it() {
    for mode in ALL {
        let d = same(|| {
            let mut d = Document::new();
            slab(&mut d, 80.0, 80.0);
            let h = drill(&mut d, &[(10.0, 10.0)], 10.0, |_| {});
            let p = square(&mut d, h, 6, 12.0, mode);
            ok(&d, p);
            // Bezug auf den Rand einer Kopie, dann noch einmal Löcher.
            blend(&mut d, p, 10.0, round(0.5));
            let h = drill(&mut d, &[(16.0, 16.0)], 10.0, |h| h.diameter = 2.0);
            let p = square(&mut d, h, 4, 12.0, mode);
            ok(&d, p);
            d
        });
        assert_eq!(bodies(&d)[0].1, 6 + 36 + 1 + 16);
    }
}

#[test]
fn a_sketch_with_many_points() {
    same(|| {
        let mut d = Document::new();
        slab(&mut d, 80.0, 80.0);
        drill(&mut d, &grid(6, 12.0), 10.0, |_| {});
        d
    });
}

/// Löcher, die sich überlappen, am Rand austreten oder den Körper verfehlen.
#[test]
fn touching_leaving_and_missing_holes() {
    for mode in ALL {
        for (at, count, value) in [
            ((10.0, 20.0), 12.0, 4.0),
            ((10.0, 20.0), 10.0, 6.0),
            ((10.0, 20.0), 14.0, 10.0),
            ((4.0, 38.0), 14.0, 8.0),
        ] {
            same(|| {
                let mut d = Document::new();
                plate(&mut d);
                let h = drill(&mut d, &[at], 10.0, |_| {});
                add(&mut d, pattern(&[h], count, value, mode));
                d
            });
        }
    }
}

/// Jeder Schnitt teilt die Platte; die Stücke und ihre Reihenfolge bleiben.
#[test]
fn cuts_that_split_the_body() {
    for mode in ALL {
        same(|| {
            let mut d = Document::new();
            plate(&mut d);
            let h = pin(&mut d, (10.0, 20.0), 21.0, 0.0, 15.0, BodyOp::Cut);
            add(&mut d, pattern(&[h], 3.0, 45.0, mode));
            d
        });
    }
}

#[test]
fn blind_holes_in_a_stepped_block_and_a_second_body() {
    for mode in ALL {
        same(|| {
            let mut d = Document::new();
            block(&mut d, &THICK);
            let kind = FeatureKind::Box {
                size: DVec3::new(100.0, 40.0, 5.0),
                origin: DVec3::new(0.0, 0.0, 12.0),
            };
            add(&mut d, kind);
            let h = drill(&mut d, &[(10.0, 20.0)], 17.0, |h| {
                h.extent = HoleExtent::Distance(15.0)
            });
            add(&mut d, pattern(&[h], 8.0, 12.0, mode));
            d
        });
    }
}

/// Der Aufwand wächst mit der Zahl der Löcher, nicht mit ihrem Quadrat.
#[test]
fn the_work_grows_with_the_number_of_holes() {
    let work = |n: usize, mode: Compute| {
        let mut d = Document::new();
        slab(&mut d, 170.0, 170.0);
        let h = drill(&mut d, &[(5.0, 5.0)], 10.0, |_| {});
        let before = checks_for_tests();
        let p = square(&mut d, h, n, 10.0, mode);
        ok(&d, p);
        checks_for_tests() - before
    };
    for mode in ALL {
        let (few, many) = (work(4, mode), work(12, mode));
        assert!(many < 18 * few, "{mode:?}: {few} und {many}");
    }
}

/// Zeiten für den Bericht: `cargo nextest run -p planora-feature --run-ignored only many_holes`.
#[test]
#[ignore = "misst nur Zeiten"]
fn times() {
    for old in [false, true] {
        for (n, mode) in [
            (16, Compute::Optimized),
            (16, Compute::Identical),
            (22, Compute::Identical),
            (32, Compute::Identical),
        ] {
            if old && n == 32 {
                continue;
            }
            let mut d = Document::new();
            slab(&mut d, 330.0, 330.0);
            let h = drill(&mut d, &[(5.0, 5.0)], 10.0, |_| {});
            one_by_one_for_tests(old);
            let start = Instant::now();
            let p = square(&mut d, h, n, 10.0, mode);
            let took: Duration = start.elapsed();
            one_by_one_for_tests(false);
            ok(&d, p);
            println!("einzeln {old}, {} Löcher, {mode:?}: {took:.1?}", n * n);
        }
    }
}
