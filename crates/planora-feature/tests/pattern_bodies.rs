//! Schritt „Anordnung“ mit Körpern (TP 12 E1). Lagen wie in der Messung.

use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::*;
use planora_kernel::validate;
use planora_math::DVec3;

const EPS: f64 = 1e-6;

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn add_box(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(10.0, 8.0, 6.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    body(d.add_feature(name, kind).unwrap(), 0)
}

fn row(axis: Option<StdAxis>, count: f64, value: f64) -> Row {
    Row {
        axis: axis.map(AxisRef::Standard),
        count,
        spread: Spread::Spacing,
        value,
        way: Way::One,
    }
}

fn rect(first: Row, second: Row) -> PatternLayout {
    PatternLayout::Rect { first, second }
}

fn along_x(count: f64) -> PatternLayout {
    rect(row(Some(StdAxis::X), count, 20.0), row(None, 1.0, 0.0))
}

fn circle(count: f64, angle: f64, spread: CircleSpread) -> PatternLayout {
    PatternLayout::Circle {
        axis: LineRef::Axis(AxisRef::Standard(StdAxis::Z)),
        count,
        angle,
        spread,
    }
}

fn step(bodies: &[BodyRef], layout: PatternLayout) -> PatternStep {
    PatternStep {
        objects: bodies.to_vec().into(),
        layout,
        suppressed: vec![],
        names: Default::default(),
    }
}

fn add(d: &mut Document, s: PatternStep) -> FeatureId {
    let id = d
        .add_feature("R-Anordnung1", FeatureKind::Pattern(Box::new(s)))
        .unwrap();
    assert_eq!(status(d, id), FeatureStatus::Ok);
    id
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn edit(d: &mut Document, id: FeatureId, f: impl FnOnce(&mut PatternStep)) {
    d.update(id, |k| {
        let FeatureKind::Pattern(s) = k else {
            panic!("keine Anordnung")
        };
        f(s);
    })
    .unwrap();
}

/// Kleinste Ecke des Körpers.
fn corner(d: &Document, r: BodyRef) -> DVec3 {
    d.body(r)
        .unwrap()
        .vertices
        .iter()
        .fold(DVec3::INFINITY, |m, (_, v)| m.min(v.point))
}

fn corners(d: &Document, id: FeatureId) -> Vec<DVec3> {
    (0..)
        .map(|i| body(id, i))
        .take_while(|r| d.body(*r).is_some())
        .map(|r| corner(d, r))
        .collect()
}

fn same(got: &[DVec3], want: &[[f64; 3]]) {
    let ok = got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(g, w)| (*g - DVec3::from_array(*w)).length() < EPS);
    assert!(ok, "{got:?} statt {want:?}");
}

#[test]
fn a_row_keeps_the_original_and_adds_copies() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 5.0);
    let id = add(&mut d, step(&[a], along_x(3.0)));
    same(&corners(&d, id), &[[25.0, 0.0, 0.0], [45.0, 0.0, 0.0]]);
    assert_eq!(d.visible_bodies().len(), 3);
    for i in 0..2 {
        let s = d.body(body(id, i)).unwrap();
        assert!(validate(s).is_ok());
    }
}

#[test]
fn the_second_direction_is_perpendicular_by_default() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let want = [[20.0, 0.0, 0.0], [0.0, 15.0, 0.0], [20.0, 15.0, 0.0]];
    for second in [None, Some(StdAxis::X), Some(StdAxis::Y)] {
        let l = rect(row(Some(StdAxis::X), 2.0, 20.0), row(second, 2.0, 15.0));
        let id = add(&mut d, step(&[a], l));
        same(&corners(&d, id), &want);
        d.delete(id).unwrap();
    }
}

#[test]
fn counts_round_and_one_leaves_only_the_original() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = add(&mut d, step(&[a], along_x(2.4)));
    assert_eq!(corners(&d, id).len(), 1);
    for n in [1.0, 0.0, -2.0] {
        edit(&mut d, id, |s| s.layout = along_x(n));
        assert_eq!(status(&d, id), FeatureStatus::Ok);
        assert_eq!(d.visible_bodies().len(), 1);
    }
    let too_many = step(&[a], along_x(10_001.0));
    let id = d.add_feature("X", FeatureKind::Pattern(Box::new(too_many)));
    assert!(id.is_err() || matches!(status(&d, id.unwrap()), FeatureStatus::Error(_)));
}

#[test]
fn a_circle_turns_the_copies() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 20.0);
    let id = add(&mut d, step(&[a], circle(4.0, 90.0, CircleSpread::Full)));
    same(
        &corners(&d, id),
        &[[-8.0, 20.0, 0.0], [-30.0, -8.0, 0.0], [0.0, -30.0, 0.0]],
    );
    edit(&mut d, id, |s| {
        s.layout = circle(2.0, 90.0, CircleSpread::Angle)
    });
    same(&corners(&d, id), &[[-8.0, 20.0, 0.0]]);
    edit(&mut d, id, |s| {
        s.layout = circle(3.0, 180.0, CircleSpread::Symmetric)
    });
    same(&corners(&d, id), &[[0.0, -30.0, 0.0], [-8.0, 20.0, 0.0]]);
}

#[test]
fn copies_have_running_names() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let b = add_box(&mut d, "Keil", 100.0);
    let id = add(&mut d, step(&[a, b], along_x(3.0)));
    let names: Vec<_> = (0..4)
        .map(|i| d.body_display_name(body(id, i)).unwrap())
        .collect();
    assert_eq!(names, ["Klotz (1)", "Klotz (2)", "Keil (1)", "Keil (2)"]);
    d.rename_body(body(id, 1), "Mitte").unwrap();
    edit(&mut d, id, |s| s.layout = along_x(4.0));
    let name = |i| d.body_display_name(body(id, i)).unwrap();
    assert_eq!(
        [name(0), name(1), name(2)],
        ["Klotz (1)", "Mitte", "Klotz (2)"]
    );
    assert_eq!(d.body_display_name(a).unwrap(), "Klotz");
    assert_eq!(d.shape_origin(body(id, 4)), b);
}

#[test]
fn a_later_step_stays_at_its_instance() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = add(&mut d, step(&[a], along_x(3.0)));
    let kind = FeatureKind::MoveBodies(BodyMove {
        bodies: vec![body(id, 1)],
        motion: Motion::Translate {
            space: Space::Component,
            delta: DVec3::new(0.0, 0.0, 50.0),
        },
    });
    let m = d.add_feature("Verschieben1", kind).unwrap();
    same(&corners(&d, m), &[[40.0, 0.0, 50.0]]);

    // Erstes Exemplar abgewählt: Der Platz rückt nach, der Bezug bleibt.
    edit(&mut d, id, |s| s.suppressed = vec![[1, 0]]);
    assert_eq!(corners(&d, id).len(), 1);
    same(&corners(&d, m), &[[40.0, 0.0, 50.0]]);

    // Exemplar weg: Fehler statt eines anderen Körpers; danach wieder da.
    edit(&mut d, id, |s| {
        s.suppressed.clear();
        s.layout = along_x(2.0);
    });
    let FeatureStatus::Error(e) = status(&d, m) else {
        panic!("{:?}", status(&d, m))
    };
    assert!(e.contains("Klotz (2)"), "{e}");
    edit(&mut d, id, |s| s.layout = along_x(3.0));
    same(&corners(&d, m), &[[40.0, 0.0, 50.0]]);
}

#[test]
fn faces_of_the_copies_are_distinct_and_lead_back() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = add(&mut d, step(&[a], along_x(4.0)));
    let mut seen = std::collections::HashSet::new();
    for i in 0..3 {
        for (_, f) in d.body(body(id, i)).unwrap().faces.iter() {
            let tag = f.tag.clone().unwrap();
            assert_eq!(tag.origin, id.0);
            assert!(seen.insert(tag.role));
        }
    }
}

#[test]
fn a_suppressed_source_lets_the_step_rest() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = add(&mut d, step(&[a], along_x(3.0)));
    d.set_suppressed(a.feature, true).unwrap();
    assert!(matches!(status(&d, id), FeatureStatus::Skipped(_)));
    d.set_suppressed(a.feature, false).unwrap();
    assert_eq!(status(&d, id), FeatureStatus::Ok);
}

#[test]
fn a_pattern_of_a_pattern() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let one = add(&mut d, step(&[a], along_x(2.0)));
    let l = rect(row(Some(StdAxis::Y), 2.0, 30.0), row(None, 1.0, 0.0));
    let two = add(&mut d, step(&[a, body(one, 0)], l));
    same(&corners(&d, two), &[[0.0, 30.0, 0.0], [20.0, 30.0, 0.0]]);
}

#[test]
fn wrong_input_is_refused() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let bad = [
        step(&[], along_x(2.0)),
        step(&[a, a], along_x(2.0)),
        step(&[a], rect(row(None, 2.0, 20.0), row(None, 1.0, 0.0))),
        step(&[a], circle(3.0, 0.0, CircleSpread::Angle)),
        step(&[a], along_x(f64::NAN)),
    ];
    for s in bad {
        let text = format!("{s:?}");
        let r = d.add_feature("X", FeatureKind::Pattern(Box::new(s)));
        let refused = match r {
            Err(_) => true,
            Ok(id) => matches!(status(&d, id), FeatureStatus::Error(_)),
        };
        assert!(refused, "{text}");
    }
}

#[test]
fn only_the_original_leaves_no_own_body() {
    let mut d = Document::new();
    let a = add_box(&mut d, "Klotz", 0.0);
    let id = add(&mut d, step(&[a], along_x(1.0)));
    assert_eq!(d.body_ends().open(), [a]);
    edit(&mut d, id, |s| s.layout = along_x(3.0));
    assert_eq!(d.body_ends().open(), [a, body(id, 0), body(id, 1)]);
    edit(&mut d, id, |s| s.suppressed = vec![[1, 0], [2, 0]]);
    assert_eq!(d.body_ends().open(), [a]);
}

/// Farbe und Platz einer Kopie kommen von ihrem Original, nicht von den anderen Körpern des
/// Schritts und nicht vom Körper der Achse.
#[test]
fn a_copy_descends_from_its_original_only() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    let id = add(&mut d, step(&[a, b], along_x(3.0)));
    for (i, from) in [a, a, b, b].into_iter().enumerate() {
        let copy = body(id, i);
        assert_eq!(d.body_origin_chain(copy), [from.feature, id], "{i}");
        assert_eq!(d.body_chain(copy), [from.feature, id], "{i}");
    }
    assert_ne!(d.chain_key(body(id, 0)), d.chain_key(body(id, 2)));

    let s = d.body(a).unwrap();
    let along = s.edges.iter().find(|(_, e)| {
        let [p, q] = [e.start, e.end].map(|v| s.vertices.get(v).unwrap().point);
        (q - p).normalize().dot(DVec3::X).abs() > 0.999
    });
    let edge = EdgeRef::from_edge(s, along.unwrap().0, &Default::default()).unwrap();
    edit(&mut d, id, |s| {
        s.objects = vec![b].into();
        let mut first = row(None, 3.0, 20.0);
        first.axis = Some(AxisRef::Edge(edge));
        s.layout = rect(first, row(None, 1.0, 0.0));
    });
    assert_eq!(status(&d, id), FeatureStatus::Ok);
    assert_eq!(d.body_origin_chain(body(id, 0)), [b.feature, id]);
    let whole = d.body_chain(body(id, 0));
    assert_eq!(whole, [a.feature, b.feature, id], "die Lage braucht A");
}

/// Gemessen in Fusion (Handtest E1): Richtung 2 hängt nur von Richtung 1 ab und liegt waagerecht,
/// die Nachbarflächen der Kante zählen nicht.
#[test]
fn the_free_second_direction_lies_flat() {
    let mut d = Document::new();
    let b = add_box(&mut d, "Quader", 0.0);
    let free = row(None, 2.0, 5.0);
    let directions = |axis: AxisRef| {
        let first = Row {
            axis: Some(axis),
            ..free.clone()
        };
        let s = d.body(b).unwrap();
        rect_directions(&first, &free, &d, &[s], &Default::default()).unwrap()
    };
    let near = |got: DVec3, want: DVec3| assert!((got - want).length() < EPS, "{got} statt {want}");
    for (axis, second) in [
        (StdAxis::X, DVec3::Y),
        (StdAxis::Y, DVec3::NEG_X),
        (StdAxis::Z, DVec3::X),
    ] {
        near(directions(AxisRef::Standard(axis))[1], second);
    }
    let s = d.body(b).unwrap();
    let mut seen = 0;
    for (e, _) in s.edges.iter() {
        let edge = EdgeRef::from_edge(s, e, &Default::default()).unwrap();
        let [u, v] = directions(AxisRef::Edge(edge));
        let want = if u.z.abs() > 0.5 {
            DVec3::X * u.z.signum()
        } else {
            DVec3::Z.cross(u)
        };
        near(v, want);
        seen += 1;
    }
    assert_eq!(seen, 12);
}
