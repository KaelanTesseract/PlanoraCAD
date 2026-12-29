//! Gewinde anordnen und spiegeln (TP 12 E5): Bohrung mit Gewinde (g, u, w) und Schritt „Gewinde“
//! (t, x). Zahlen aus der Nachmessung in Fusion: Platte 100×40×10, M6×1 bei (20|20).

use crate::pattern_features::*;
use crate::pattern_holes::{ALL, THICK, block, drill, plane};
use planora_feature::extrude_options::{BodyOp, Extent, Participants};
use planora_feature::hole::{HoleExtent, HoleFeature, HoleTap, ThreadRange, ThreadSpec};
use planora_feature::hole_profile::HoleShape;
use planora_feature::pattern::features::Compute;
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_kernel::{Solid, Surface, validate};
use planora_math::{DVec3, Tolerance};

const NEW: [Compute; 2] = [Compute::Identical, Compute::Adjusted];

const THIN: [(f64, f64); 6] = [
    (0.0, 0.0),
    (50.0, 0.0),
    (50.0, 6.0),
    (100.0, 6.0),
    (100.0, 10.0),
    (0.0, 10.0),
];

pub(crate) const HERE: [(f64, f64); 1] = [(20.0, 20.0)];

fn metric(name: &str, internal: bool, right: bool) -> ThreadSpec {
    let class = if internal { "6H" } else { "6g" };
    let (library, standard) = (ThreadLibrary::default(), ThreadStandard::IsoMetric);
    ThreadSpec::from_library(&library, standard, name, class, internal, right).unwrap()
}

/// M6 durch alles; `range` ist Länge und Versatz.
pub(crate) fn tapped_at(
    d: &mut Document,
    at: &[(f64, f64)],
    modeled: bool,
    range: Option<(f64, f64)>,
) -> FeatureId {
    tapped_as(d, at, modeled, range, "M6x1", |_| ())
}

/// Wie [`tapped_at`] mit dem Gewinde `name` und weiteren Änderungen.
fn tapped_as(
    d: &mut Document,
    at: &[(f64, f64)],
    modeled: bool,
    range: Option<(f64, f64)>,
    name: &str,
    change: impl FnOnce(&mut HoleFeature),
) -> FeatureId {
    drill(d, at, 10.0, |h| {
        change(h);
        h.tap = HoleTap::Tapped {
            thread: metric(name, true, true),
            range: range.map(|(length, offset)| ThreadRange { length, offset }),
            modeled,
        }
    })
}

pub(crate) fn tapped(d: &mut Document) -> FeatureId {
    tapped_at(d, &HERE, true, None)
}

/// Schritt „Gewinde“ an den runden Flächen mit dem Radius `r` des letzten Körpers.
pub(crate) fn thread_on(
    d: &mut Document,
    r: f64,
    name: &str,
    part: Option<ThreadPart>,
) -> FeatureId {
    let last = d.visible_bodies().last().unwrap().body;
    let s = d.body(last).unwrap();
    let round = |f: &planora_kernel::Face| matches!(&f.surface, Surface::Cylinder { radius, .. } if (radius - r).abs() < 1e-9);
    let walls: Vec<_> = s.faces.iter().filter(|(_, f)| round(f)).collect();
    let internal = !walls[0].1.same_sense;
    let faces = walls
        .iter()
        .map(|(f, _)| FaceRef::from_face(s, *f, &Tolerance::default()).unwrap())
        .collect();
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick { body: last, faces }],
        thread: metric(name, internal, true),
        internal,
        part,
        modeled: name == "M6x1",
    }));
    let id = add(d, kind);
    ok(d, id);
    id
}

fn bore(d: &mut Document) -> FeatureId {
    pin(d, (20.0, 20.0), 2.5, 0.0, 10.0, BodyOp::Cut)
}

pub(crate) fn stud(d: &mut Document) -> FeatureId {
    pin(d, (20.0, 20.0), 3.0, 10.0, 12.0, BodyOp::Join)
}

pub(crate) fn mirror(d: &mut Document, steps: &[FeatureId], compute: Compute) -> FeatureId {
    mirror_at(d, 50.0, steps, compute)
}

/// Spiegelt an der Ebene x = `x`.
fn mirror_at(d: &mut Document, x: f64, steps: &[FeatureId], compute: Compute) -> FeatureId {
    let mid = plane(
        d,
        PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::YZ),
            distance: x,
            to: None,
        },
    );
    let kind = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: set(steps, compute),
        plane: PlaneBase::Plane(mid),
        join: false,
        names: Default::default(),
    }));
    add(d, kind)
}

pub(crate) fn volume(s: &Solid) -> f64 {
    let m = planora_measure::mass_properties(s, 1e-9, &|| false);
    m.unwrap().volume
}

/// Volumen aller Körper. Je Gewinde weicht Fusion bis 1,5 mm³ ab: Es rundet die Maße und beginnt den
/// Gang an anderer Stelle, an einem Sackloch endet er außerdem früher (bis 5,2 mm³).
#[track_caller]
fn volumes(d: &Document, want: &[f64]) {
    let all = d.visible_bodies();
    let got: Vec<f64> = all.iter().map(|b| volume(b.solid)).collect();
    for b in &all {
        validate(b.solid).unwrap();
    }
    let near = |(g, w): (&f64, &f64)| (g - w).abs() < 5.2;
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(near),
        "{got:?} statt {want:?}"
    );
}

/// Gangrichtung der Schraubenlinien um die Achse durch (`x`|`y`); `None` ohne Gewinde.
pub(crate) fn right_handed(s: &Solid, x: f64, y: f64) -> Option<bool> {
    let mut found = None;
    for (_, e) in s.edges.iter() {
        let at = |i: f64| e.curve.point(e.t0 + (e.t1 - e.t0) * i) - DVec3::new(x, y, 0.0);
        let (a, b, end) = (at(0.0), at(0.1), at(1.0));
        let from_axis = |p: DVec3| p.truncate().length();
        let spin = a.truncate().perp_dot(b.truncate());
        let helix = from_axis(a) < 4.0
            && (from_axis(a) - from_axis(end)).abs() < 1e-6
            && (a.z - end.z).abs() > 0.1
            && spin.abs() > 1e-3;
        if helix {
            let right = spin * (b.z - a.z) > 0.0;
            assert!(found.is_none_or(|f| f == right), "beide Richtungen");
            found = Some(right);
        }
    }
    found
}

fn hand(d: &Document, x: f64) -> Option<bool> {
    right_handed(d.visible_bodies()[0].solid, x, 20.0)
}

/// Ordnet, was `build` anlegt, zweimal im Abstand `step` an und vergleicht je Art.
#[track_caller]
fn twice(build: impl Fn(&mut Document) -> Vec<FeatureId>, step: f64, want: [(Compute, &[f64]); 2]) {
    for (mode, want) in want {
        let mut d = Document::new();
        let steps = build(&mut d);
        let p = add(&mut d, pattern(&steps, 2.0, step, mode));
        ok(&d, p);
        volumes(&d, want);
    }
}

const fn both(want: &[f64]) -> [(Compute, &[f64]); 2] {
    [(Compute::Identical, want), (Compute::Adjusted, want)]
}

fn on_plate(
    build: impl Fn(&mut Document) -> Vec<FeatureId>,
) -> impl Fn(&mut Document) -> Vec<FeatureId> {
    move |d| {
        plate(d);
        build(d)
    }
}

// --- Bohrung mit Gewinde ---

#[test]
fn g1_a_tapped_hole_is_repeated_with_its_thread() {
    twice(on_plate(|d| vec![tapped(d)]), 40.0, both(&[39524.31]));
    let mut d = Document::new();
    plate(&mut d);
    let h = tapped(&mut d);
    let p = add(&mut d, pattern(&[h], 2.0, 40.0, Compute::Adjusted));
    ok(&d, p);
    assert_eq!(hand(&d, 60.0), Some(true));
}

#[test]
fn g2_a_mirrored_thread_keeps_its_hand() {
    for mode in NEW {
        for right in [true, false] {
            let mut d = Document::new();
            plate(&mut d);
            let h = tapped(&mut d);
            d.update(h, |k| {
                if let FeatureKind::Hole(h) = k
                    && let HoleTap::Tapped { thread, .. } = &mut h.tap
                {
                    thread.right_handed = right;
                }
            })
            .unwrap();
            let m = mirror(&mut d, &[h], mode);
            ok(&d, m);
            volumes(&d, &[39524.0]);
            assert_eq!(hand(&d, 20.0), Some(right));
            assert_eq!(hand(&d, 80.0), Some(right));
        }
    }
}

#[test]
fn g3_a_thread_half_over_the_edge() {
    twice(on_plate(|d| vec![tapped(d)]), 80.0, both(&[39643.62]));
}

/// g5: „Angepasst“ bohrt durch den dickeren Teil, das Gewinde bleibt so lang wie am Original.
#[test]
fn g5_the_thread_of_a_deeper_copy_keeps_its_length() {
    let build = |d: &mut Document| {
        block(d, &THICK);
        vec![tapped(d)]
    };
    let want: [(Compute, &[f64]); 2] = [
        (Compute::Identical, &[59530.03]),
        (Compute::Adjusted, &[59330.56]),
    ];
    twice(build, 60.0, want);
}

/// u4, w1: Das volle Gewinde passt nicht in den dünneren Teil, auch als Linie nicht.
#[test]
fn u4_a_full_thread_does_not_fit_a_thinner_part() {
    for mode in NEW {
        for modeled in [true, false] {
            let mut d = Document::new();
            block(&mut d, &THIN);
            let h = tapped_at(&mut d, &HERE, modeled, None);
            let p = add(&mut d, pattern(&[h], 2.0, 60.0, mode));
            error(&d, p, "pattern-error-thread-depth");
        }
    }
    // w2: Mit einer Länge geht es.
    let build = |d: &mut Document| {
        block(d, &THIN);
        vec![tapped_at(d, &HERE, true, Some((3.0, 0.0)))]
    };
    twice(build, 60.0, both(&[27701.01]));
}

#[test]
fn u2_a_blind_hole_with_a_partial_thread() {
    let build = on_plate(|d| {
        let h = tapped_at(d, &HERE, true, Some((5.0, 1.0)));
        d.update(h, |k| {
            if let FeatureKind::Hole(h) = k {
                h.extent = HoleExtent::Distance(8.0);
            }
        })
        .unwrap();
        vec![h]
    });
    twice(build, 40.0, both(&[39630.60]));
}

#[test]
fn u3_two_directions() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        let row = |axis, count, value| Row {
            axis: Some(AxisRef::Standard(axis)),
            count,
            spread: Spread::Spacing,
            value,
            way: Way::One,
        };
        let rows = |first, second| {
            FeatureKind::Pattern(Box::new(PatternStep {
                objects: set(&[h], mode),
                layout: PatternLayout::Rect { first, second },
                suppressed: vec![],
                names: Default::default(),
            }))
        };
        let p = add(
            &mut d,
            rows(row(StdAxis::X, 3.0, 30.0), row(StdAxis::Y, 2.0, 12.0)),
        );
        ok(&d, p);
        volumes(&d, &[38574.72]);
    }
}

#[test]
fn u6_a_pattern_of_a_pattern() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        let inner = add(&mut d, pattern(&[h], 2.0, 15.0, mode));
        let m = mirror(&mut d, &[h, inner], mode);
        ok(&d, m);
        volumes(&d, &[39048.01]);
        for x in [20.0, 35.0, 65.0, 80.0] {
            assert_eq!(hand(&d, x), Some(true), "x = {x}");
        }
    }
}

#[test]
fn w3_w4_copies_beside_the_plate_drop_out() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        let p = add(&mut d, pattern(&[h], 3.0, 60.0, mode));
        ok(&d, p);
        volumes(&d, &[39524.31]);

        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_at(&mut d, &[(20.0, 10.0), (70.0, 30.0)], true, None);
        let p = add(&mut d, pattern(&[h], 2.0, 40.0, mode));
        ok(&d, p);
        volumes(&d, &[39287.36]);

        // u1: gar keine trifft.
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        let p = add(&mut d, pattern(&[h], 2.0, 120.0, mode));
        error(&d, p, "pattern-error-no-instance-hits");
    }
}

#[test]
fn x3_threads_that_cut_into_each_other() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        let p = add(&mut d, pattern(&[h], 3.0, 6.5, mode));
        ok(&d, p);
        volumes(&d, &[39285.24]);
    }
}

#[test]
fn a_cosmetic_thread_only_repeats_the_hole() {
    for mode in ALL {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_at(&mut d, &HERE, false, None);
        let one = 40000.0 - volume(d.visible_bodies()[0].solid);
        let p = add(&mut d, pattern(&[h], 2.0, 40.0, mode));
        ok(&d, p);
        volumes(&d, &[40000.0 - 2.0 * one]);
    }
}

// --- Schritt „Gewinde“ ---

pub(crate) fn bore_and_thread(d: &mut Document) -> Vec<FeatureId> {
    vec![bore(d), thread_on(d, 2.5, "M6x1", None)]
}

pub(crate) fn stud_and_thread(d: &mut Document) -> Vec<FeatureId> {
    vec![stud(d), thread_on(d, 3.0, "M6x1", None)]
}

#[test]
fn t1_a_bore_and_its_thread() {
    twice(on_plate(bore_and_thread), 40.0, both(&[39525.51]));
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let steps = bore_and_thread(&mut d);
        let m = mirror(&mut d, &steps, mode);
        ok(&d, m);
        volumes(&d, &[39526.71]);
        assert_eq!(hand(&d, 80.0), Some(true));
    }
}

#[test]
fn w9_a_bore_and_its_thread_half_over_the_edge() {
    twice(on_plate(bore_and_thread), 80.0, both(&[39643.99]));
}

/// w7: Das Teilgewinde beginnt auch gespiegelt am selben Ende.
#[test]
fn w7_a_partial_thread_stays_at_its_end() {
    for (end, mode) in [ThreadEnd::Low, ThreadEnd::High]
        .into_iter()
        .flat_map(|e| NEW.map(|m| (e, m)))
    {
        let mut d = Document::new();
        plate(&mut d);
        let part = ThreadPart {
            end,
            length: 4.0,
            offset: 1.0,
        };
        let steps = [bore(&mut d), thread_on(&mut d, 2.5, "M6x1", Some(part))];
        let m = mirror(&mut d, &steps, mode);
        ok(&d, m);
        volumes(&d, &[39571.10]);
        let bodies = d.visible_bodies();
        let deep = |x: f64| {
            let wide = |p: &DVec3| (p.truncate() - planora_math::DVec2::new(x, 20.0)).length();
            let all = bodies[0].solid.vertices.iter().map(|(_, v)| v.point);
            let on = all.filter(|p| (2.6..4.0).contains(&wide(p))).map(|p| p.z);
            on.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), z| {
                (a.min(z), b.max(z))
            })
        };
        let (a, b) = (deep(20.0), deep(80.0));
        assert!(
            (a.0 - b.0).abs() < 1.01 && (a.1 - b.1).abs() < 1.01,
            "{a:?} statt {b:?}"
        );
    }
}

/// t2, t3: Ohne den Schritt mit der Wand geschieht nichts, und es ist kein Fehler.
#[test]
fn t2_a_thread_alone_changes_nothing() {
    for mode in NEW {
        for walls in [false, true] {
            let mut d = Document::new();
            plate(&mut d);
            let b = bore(&mut d);
            let g = thread_on(&mut d, 2.5, "M6x1", None);
            if walls {
                add(&mut d, pattern(&[b], 2.0, 40.0, mode));
            }
            let before: Vec<f64> = d.visible_bodies().iter().map(|b| volume(b.solid)).collect();
            let p = add(&mut d, pattern(&[g], 2.0, 40.0, mode));
            ok(&d, p);
            volumes(&d, &before);
        }
    }
}

#[test]
fn t4_a_stud_and_its_thread() {
    twice(on_plate(stud_and_thread), 40.0, both(&[40529.23]));
    twice(on_plate(stud_and_thread), 80.0, both(&[40529.56]));
}

/// t6: Neben der Platte bleibt der Zapfen frei, „Identisch“ glatt, „Angepasst“ mit Gewinde.
#[test]
fn t6_a_loose_stud_is_threaded_only_when_adjusted() {
    let want: [(Compute, &[f64]); 2] = [
        (Compute::Identical, &[40264.62, 339.29]),
        (Compute::Adjusted, &[40264.62, 264.83]),
    ];
    twice(on_plate(stud_and_thread), 120.0, want);
}

#[test]
fn t7_the_stud_alone_stays_smooth() {
    let build = on_plate(|d| {
        let s = stud(d);
        thread_on(d, 3.0, "M6x1", None);
        vec![s]
    });
    twice(build, 40.0, both(&[40603.48]));
}

/// t8: Ein kosmetisches M5 bringt auch die Kopie auf sein Maß.
#[test]
fn t8_a_cosmetic_thread_resizes_the_copy() {
    let build = on_plate(|d| vec![stud(d), thread_on(d, 3.0, "M5x0.8", None)]);
    twice(build, 40.0, both(&[40452.76]));
}

/// w8, x1: Beim Schritt „Gewinde“ zählt die Wand der Kopie.
#[test]
fn w8_x1_a_full_thread_follows_the_wall_of_the_copy() {
    let cut = |d: &mut Document| {
        let b = bore(d);
        d.update(b, |k| {
            if let FeatureKind::Extrude {
                options: Some(o), ..
            } = k
            {
                o.extent = Extent::All { flip: true };
                o.participants = Participants::Auto;
                if let extrude_options::ExtrudeStart::Offset(z) = &mut o.start {
                    *z = 10.0;
                }
            }
        })
        .unwrap();
        vec![b, thread_on(d, 2.5, "M6x1", None)]
    };
    let thin = |d: &mut Document| {
        block(d, &THIN);
        cut(d)
    };
    twice(thin, 60.0, both(&[27669.96]));
    let thick = |d: &mut Document| {
        block(d, &THICK);
        cut(d)
    };
    let want: [(Compute, &[f64]); 2] = [
        (Compute::Identical, &[59530.03]),
        (Compute::Adjusted, &[59292.20]),
    ];
    twice(thick, 60.0, want);
}

// --- „Optimiert“ und Flächen: Gespiegelt wird aus rechts links ---

const OPT: Compute = Compute::Optimized;

/// Ordnet mit „Optimiert“ zweimal im Abstand `step` an.
#[track_caller]
fn optimized(
    build: impl Fn(&mut Document) -> Vec<FeatureId>,
    step: f64,
    want: f64,
) -> (Document, FeatureId) {
    let mut d = Document::new();
    let steps = build(&mut d);
    let p = add(&mut d, pattern(&steps, 2.0, step, OPT));
    ok(&d, p);
    volumes(&d, &[want]);
    (d, p)
}

#[test]
fn optimized_repeats_holes_with_threads() {
    let hole = |d: &mut Document| vec![tapped(d)];
    let (d, _) = optimized(on_plate(hole), 40.0, 39524.31);
    assert_eq!(hand(&d, 60.0), Some(true));
    optimized(on_plate(hole), 80.0, 39642.19);
}

/// g5, u4: Das Gewinde wächst und schrumpft mit der Wand.
#[test]
fn an_optimized_thread_follows_the_wall() {
    for (outline, want) in [(&THICK, 59283.06), (&THIN, 27666.02)] {
        let build = |d: &mut Document| {
            block(d, outline);
            vec![tapped(d)]
        };
        optimized(build, 60.0, want);
    }
}

#[test]
fn an_optimized_mirror_turns_the_hand() {
    for step in [false, true] {
        let mut d = Document::new();
        plate(&mut d);
        let steps = if step {
            bore_and_thread(&mut d)
        } else {
            vec![tapped(&mut d)]
        };
        let m = mirror(&mut d, &steps, OPT);
        ok(&d, m);
        volumes(&d, &[39523.10]);
        assert_eq!(hand(&d, 20.0), Some(true));
        assert_eq!(hand(&d, 80.0), Some(false));
    }
}

#[test]
fn optimized_steps_with_a_thread() {
    optimized(on_plate(bore_and_thread), 40.0, 39525.51);
    optimized(on_plate(bore_and_thread), 80.0, 39645.42);
    optimized(on_plate(stud_and_thread), 40.0, 40529.23);
    // t7: Das Gewinde am fertigen Zapfen geht mit.
    let stud_only = |d: &mut Document| vec![stud_and_thread(d)[0]];
    let (d, _) = optimized(on_plate(stud_only), 40.0, 40529.23);
    assert_eq!(hand(&d, 60.0), Some(true));
}

type Build<'a> = &'a dyn Fn(&mut Document) -> Vec<FeatureId>;

/// t2, t5, t6: Fehler wie in Fusion.
#[test]
fn optimized_threads_without_a_place_are_errors() {
    let thread_only = |d: &mut Document| vec![bore_and_thread(d)[1]];
    let cases: [(Build, f64, &str); 3] = [
        (&thread_only, 40.0, "pattern-error-no-faces"),
        (&stud_and_thread, 80.0, "pattern-error-no-instance-hits"),
        (&stud_and_thread, 120.0, "pattern-error-no-instance-hits"),
    ];
    for (build, step, key) in cases {
        let mut d = Document::new();
        plate(&mut d);
        let steps = build(&mut d);
        let p = add(&mut d, pattern(&steps, 2.0, step, OPT));
        error(&d, p, key);
    }
}

/// Handtest dev.10: Nur das Gewinde ohne seine Bohrung ändert wie in Fusion nichts; der Schritt
/// sagt es aber. Mit der Bohrung oder an einer schon vorhandenen zweiten Bohrung steht nichts da.
#[test]
fn a_thread_without_its_bore_says_that_nothing_happens() {
    use planora_i18n::tr;
    let want = tr!("pattern-warning-thread-without-wall");
    for mirrored in [false, true] {
        for with_bore in [false, true] {
            let mut d = Document::new();
            plate(&mut d);
            let mut steps = bore_and_thread(&mut d);
            if !with_bore {
                steps.remove(0);
            }
            let before = volume(d.visible_bodies()[0].solid);
            let p = if mirrored {
                mirror(&mut d, &steps, Compute::Identical)
            } else {
                add(&mut d, pattern(&steps, 2.0, 40.0, Compute::Identical))
            };
            ok(&d, p);
            let warning = d.feature(p).unwrap().warning();
            if with_bore {
                assert_eq!(warning, None);
            } else {
                assert_eq!(warning, Some(want.as_str()), "gespiegelt {mirrored}");
                assert_eq!(volume(d.visible_bodies()[0].solid), before);
            }
        }
    }
}

#[test]
fn u5_the_faces_of_a_tapped_hole_are_repeated() {
    let mut d = Document::new();
    plate(&mut d);
    let h = tapped(&mut d);
    let body = d.visible_bodies()[0].body;
    let s = d.body(body).unwrap();
    let own = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.origin == h.0);
    let faces = s.faces.iter().filter(|(_, f)| own(f));
    let faces = faces
        .map(|(f, _)| FaceRef::from_face(s, f, &Tolerance::default()).unwrap())
        .collect();
    let mut kind = pattern(&[h], 2.0, 40.0, OPT);
    if let FeatureKind::Pattern(p) = &mut kind {
        p.objects = PlacedObjects::Faces(vec![FacePick { body, faces }]);
    }
    let p = add(&mut d, kind);
    ok(&d, p);
    volumes(&d, &[39524.31]);
    assert_eq!(hand(&d, 60.0), Some(true));
}

#[test]
fn an_optimized_pattern_of_an_optimized_pattern() {
    let mut d = Document::new();
    plate(&mut d);
    let h = tapped(&mut d);
    let inner = add(&mut d, pattern(&[h], 2.0, 15.0, OPT));
    let m = mirror(&mut d, &[h, inner], OPT);
    ok(&d, m);
    volumes(&d, &[39048.01]);
    for (x, right) in [(35.0, true), (65.0, false), (80.0, false)] {
        assert_eq!(hand(&d, x), Some(right), "x = {x}");
    }
}

// --- Kopie genau auf dem Original (y1, y2) ---

/// „Angepasst“ lässt das Gewinde wie Fusion in Ruhe. Bei „Identisch“ schneidet Fusion ein zweites
/// hinein; hier bleibt es heil.
#[test]
fn y1_y2_a_thread_on_the_mirror_plane_stays_as_it_is() {
    for mode in NEW {
        for (at, want) in [
            (&[(50.0, 20.0)][..], 39762.45),
            (&[(20.0, 20.0), (50.0, 20.0)], 39287.36),
        ] {
            let mut d = Document::new();
            plate(&mut d);
            let h = tapped_at(&mut d, at, true, None);
            let m = mirror(&mut d, &[h], mode);
            ok(&d, m);
            volumes(&d, &[want]);
            assert_eq!(hand(&d, 50.0), Some(true));
            assert_eq!(hand(&d, 80.0), (at.len() == 2).then_some(true));
        }
    }
}

#[test]
fn y1_optimized_says_that_the_copy_lies_on_the_original() {
    let mut d = Document::new();
    plate(&mut d);
    let h = tapped_at(&mut d, &[(20.0, 20.0), (50.0, 20.0)], true, None);
    let m = mirror(&mut d, &[h], OPT);
    error(&d, m, "pattern-error-thread-on-itself");
}

/// Mit einer Anordnung zusammen gespiegelt: 20, 50 und 80 liegen danach wieder aufeinander.
#[test]
fn a_symmetric_row_is_mirrored_onto_itself() {
    let mut d = Document::new();
    plate(&mut d);
    let h = tapped(&mut d);
    let row = add(&mut d, pattern(&[h], 3.0, 30.0, Compute::Adjusted));
    let before = volume(d.visible_bodies()[0].solid);
    let m = mirror(&mut d, &[h, row], Compute::Adjusted);
    ok(&d, m);
    assert!((volume(d.visible_bodies()[0].solid) - before).abs() < 1e-6);
}

/// An der Mittelebene liegt die Bohrung von unten auf derselben Bohrung.
#[test]
fn a_through_thread_is_mirrored_at_the_middle_of_the_plate() {
    let mut d = Document::new();
    plate(&mut d);
    let h = tapped(&mut d);
    let m = upside_down(&mut d, h, Compute::Adjusted);
    ok(&d, m);
    volumes(&d, &[39762.45]);
}

/// Spiegelt an der Mittelebene der Platte.
fn upside_down(d: &mut Document, step: FeatureId, compute: Compute) -> FeatureId {
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 5.0,
        to: None,
    };
    let mid = plane(d, def);
    let kind = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: set(&[step], compute),
        plane: PlaneBase::Plane(mid),
        join: false,
        names: Default::default(),
    }));
    add(d, kind)
}

/// Die Senkung kommt auf die andere Seite, das Gewinde bleibt.
#[test]
fn a_countersink_is_mirrored_to_the_other_side_of_its_thread() {
    let sunk = |h: &mut HoleFeature| {
        h.shape = HoleShape::Countersink {
            diameter: 9.0,
            angle: 90.0,
        }
    };
    let bored = |h: &mut HoleFeature| {
        h.shape = HoleShape::Counterbore {
            diameter: 10.0,
            depth: 3.0,
        }
    };
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_as(&mut d, &HERE, true, None, "M6x1", sunk);
        let m = upside_down(&mut d, h, mode);
        ok(&d, m);
        volumes(&d, &[39698.40]);
        assert_eq!(hand(&d, 20.0), Some(true));
        for range in [None, Some((4.0, 0.0))] {
            let mut d = Document::new();
            plate(&mut d);
            let h = tapped_as(&mut d, &HERE, false, range, "M6x1", sunk);
            let m = upside_down(&mut d, h, mode);
            ok(&d, m);
            volumes(&d, &[39722.40]);
            let mut d = Document::new();
            plate(&mut d);
            let h = tapped_as(&mut d, &HERE, false, range, "M6x1", bored);
            let m = upside_down(&mut d, h, mode);
            ok(&d, m);
        }
    }
}

/// Eine Senkbohrung auf der Spiegelebene: Auch ihre Senkung liegt auf sich selbst.
#[test]
fn a_sunk_thread_on_the_mirror_plane_stays_as_it_is() {
    for modeled in [true, false] {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_as(&mut d, &[(50.0, 20.0)], modeled, None, "M6x1", |h| {
            h.shape = HoleShape::Countersink {
                diameter: 9.0,
                angle: 90.0,
            }
        });
        let before = volume(d.visible_bodies()[0].solid);
        let m = mirror(&mut d, &[h], Compute::Adjusted);
        ok(&d, m);
        assert!((volume(d.visible_bodies()[0].solid) - before).abs() < 1e-3);
    }
}

/// Ein anderes Gewinde an derselben Stelle ist kein Grund, die Kopie wegzulassen.
#[test]
fn a_larger_thread_is_cut_over_a_smaller_one() {
    let build = |mode| {
        let mut d = Document::new();
        plate(&mut d);
        let small = tapped_at(&mut d, &[(50.0, 20.0)], true, None);
        let large = tapped_as(&mut d, &[(80.0, 20.0)], true, None, "M10x1.5", |_| ());
        let p = add(&mut d, pattern(&[small, large], 2.0, -30.0, mode));
        (d, p)
    };
    for mode in [OPT, Compute::Identical, Compute::Adjusted] {
        let (d, p) = build(mode);
        ok(&d, p);
        volumes(&d, &[38425.99]);
    }
}

/// Dieselbe Bohrung aus einem anderen Schritt zählt wie das Original.
#[test]
fn a_copy_on_the_same_thread_of_another_step_changes_nothing() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        tapped_at(&mut d, &[(50.0, 20.0)], true, None);
        let before = volume(d.visible_bodies()[0].solid);
        let p = add(&mut d, pattern(&[h], 2.0, 30.0, mode));
        ok(&d, p);
        assert!((volume(d.visible_bodies()[0].solid) - before).abs() < 1e-6);
        let back = add(&mut d, pattern(&[p], 2.0, -30.0, mode));
        ok(&d, back);
        assert!((volume(d.visible_bodies()[0].solid) - before).abs() < 1e-6);
    }
}

/// Zwei Sacklöcher von beiden Seiten auf einer Achse sind zwei Gewinde.
#[test]
fn blind_threads_from_both_sides_are_two() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_as(&mut d, &HERE, true, Some((3.0, 0.0)), "M6x1", |h| {
            h.extent = HoleExtent::Distance(4.0);
            h.tip_angle = None;
        });
        let one = 40000.0 - volume(d.visible_bodies()[0].solid);
        let m = upside_down(&mut d, h, mode);
        ok(&d, m);
        volumes(&d, &[40000.0 - 2.0 * one]);
    }
}

/// Berührt das Bohrloch das andere Gewinde nur teilweise, sagt die Meldung, woran es liegt.
#[test]
fn meeting_another_thread_has_a_clear_error() {
    let mut d = Document::new();
    plate(&mut d);
    tapped_as(&mut d, &[(50.0, 20.0)], true, None, "M6x1", |h| {
        h.extent = HoleExtent::Distance(5.0);
    });
    let h = tapped_at(&mut d, &[(80.0, 20.0)], true, None);
    let p = add(&mut d, pattern(&[h], 2.0, -30.0, Compute::Adjusted));
    let FeatureStatus::Error(text) = &d.feature(p).unwrap().status else {
        panic!("Fehler erwartet");
    };
    assert!(text.contains("anderes modelliertes Gewinde"), "{text}");
}

/// M-G2: Die Kopie endet genau dort, wo das andere Gewinde endet. Ihre Gänge liegen anders, zwischen
/// beiden bliebe kein Material; auch das sagt die Meldung.
#[test]
fn ending_at_the_end_of_another_thread_has_a_clear_error() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_at(&mut d, &HERE, true, Some((5.0, 0.0)));
        let m = upside_down(&mut d, h, mode);
        let FeatureStatus::Error(text) = &d.feature(m).unwrap().status else {
            panic!("{mode:?}: Fehler erwartet");
        };
        assert!(text.contains("anderes modelliertes Gewinde"), "{text}");
    }
}

/// Kosmetisch und ohne Gewinde geht es genauso: Die Kopie auf sich selbst ist kein Fehler.
#[test]
fn a_smooth_hole_is_mirrored_onto_itself() {
    for mode in NEW {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped_at(&mut d, &HERE, false, None);
        let m = upside_down(&mut d, h, mode);
        ok(&d, m);
        volumes(&d, &[40000.0 - volume_of_core()]);
    }
}

fn volume_of_core() -> f64 {
    let ThreadSpec { dims, .. } = metric("M6x1", true, true);
    std::f64::consts::PI * (dims.minor / 2.0).powi(2) * 10.0
}

/// Die Flächen einer Kopie bringen ihr Gewinde mit.
#[test]
fn the_faces_of_a_copy_keep_their_thread() {
    for mode in [OPT, Compute::Adjusted] {
        let mut d = Document::new();
        plate(&mut d);
        let h = tapped(&mut d);
        let row = add(&mut d, pattern(&[h], 2.0, 20.0, mode));
        let body = d.visible_bodies()[0].body;
        let s = d.body(body).unwrap();
        let own = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.origin == row.0);
        let faces = s.faces.iter().filter(|(_, f)| own(f));
        let faces = faces
            .map(|(f, _)| FaceRef::from_face(s, f, &Tolerance::default()).unwrap())
            .collect();
        let mut kind = pattern(&[h], 2.0, 40.0, OPT);
        if let FeatureKind::Pattern(p) = &mut kind {
            p.objects = PlacedObjects::Faces(vec![FacePick { body, faces }]);
        }
        let p = add(&mut d, kind);
        ok(&d, p);
        volumes(&d, &[39287.38]);
        assert_eq!(hand(&d, 80.0), Some(true));
    }
}

/// Jede weitere Anordnung mit „Optimiert“ rechnet den Verlauf davor genau einmal zusätzlich.
#[test]
fn optimized_patterns_do_not_multiply_the_work() {
    let mut d = Document::new();
    plate(&mut d);
    let short = |h: &mut HoleFeature| h.extent = HoleExtent::Distance(4.0);
    let part = Some((3.0, 0.0));
    let holes =
        [10.0, 20.0, 30.0].map(|y| tapped_as(&mut d, &[(20.0, y)], true, part, "M6x1", short));
    for h in &holes {
        let p = add(&mut d, pattern(&[*h], 2.0, 40.0, OPT));
        ok(&d, p);
    }
    let first = holes[0];
    let before = recompute_runs();
    d.update(first, |k| {
        if let FeatureKind::Hole(h) = k {
            h.tip_angle = None;
        }
    })
    .unwrap();
    // Das Dokument selbst und je Anordnung eines.
    assert_eq!(recompute_runs() - before, 4);
}

// --- M-G3: Schritt „Gewinde“, Kopie genau auf dem Original ---

/// In Fusion gemessen: Das Loch lässt sich dort nicht noch einmal schneiden (Fehler), der Zapfen
/// bleibt ohne Fehler unverändert. „Optimiert“ zerstört in Fusion das Loch und lehnt den Zapfen ab;
/// hier ist beides eine Meldung.
#[test]
fn a_thread_step_mirrored_onto_itself() {
    for compute in [OPT, Compute::Identical, Compute::Adjusted] {
        let mut d = Document::new();
        plate(&mut d);
        let steps = bore_and_thread(&mut d);
        let before = bodies(&d);
        let m = mirror_at(&mut d, 20.0, &steps, compute);
        error(&d, m, "pattern-error-bore-on-itself");
        assert_eq!(bodies(&d), before, "der Körper bleibt");

        let mut d = Document::new();
        plate(&mut d);
        let steps = stud_and_thread(&mut d);
        let before = bodies(&d);
        let m = mirror_at(&mut d, 20.0, &steps, compute);
        if compute == OPT {
            error(&d, m, "pattern-error-thread-on-itself");
        } else {
            ok(&d, m);
        }
        assert_eq!(bodies(&d), before, "{compute:?}: unverändert");
    }
}

/// Geht wenigstens eine Kopie, fällt nur die auf dem Original weg: 20, 50 und 80 an x = 50
/// gespiegelt liegen auf sich selbst, die Bohrung bei 35 bekommt ihr Gegenstück.
#[test]
fn only_the_copy_on_the_original_is_left_out() {
    for build in [bore_and_thread, stud_and_thread] {
        let mut d = Document::new();
        plate(&mut d);
        let mut steps = build(&mut d);
        let row = add(&mut d, pattern(&steps, 3.0, 30.0, Compute::Adjusted));
        ok(&d, row);
        let other = pin(&mut d, (35.0, 20.0), 2.0, 0.0, 10.0, BodyOp::Cut);
        let before = volume(d.visible_bodies()[0].solid);
        steps.extend([row, other]);
        let m = mirror(&mut d, &steps, Compute::Adjusted);
        ok(&d, m);
        let gone = before - volume(d.visible_bodies()[0].solid);
        assert!((gone - 125.664).abs() < 1e-2, "{gone}");
    }
}
