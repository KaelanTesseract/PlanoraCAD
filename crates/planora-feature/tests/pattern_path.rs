//! „Anordnung auf Pfad“ mit Körpern (TP 12 E2). Lagen wie in der Messung.

use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::step::*;
use planora_feature::*;
use planora_kernel::validate;
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, CurvePick, PointId, Sketch};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

/// Quader mit der Mitte `m`.
fn block(d: &mut Document, m: DVec3) -> BodyRef {
    let size = v(4.0, 4.0, 4.0);
    let kind = FeatureKind::Box {
        size,
        origin: m - size * 0.5,
    };
    body(d.add_feature("Klotz", kind).unwrap(), 0)
}

fn on_xy(sketch: Sketch) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

struct Track {
    sketch: FeatureId,
    line: CurveId,
    arc: CurveId,
    points: [PointId; 4],
}

/// Linie 40 mm in X, dann Viertelbogen r = 20 nach +Y.
fn track(d: &mut Document) -> Track {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let points = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (60.0, 20.0)]
        .map(|(x, y)| sk.add_point(x, y).unwrap());
    let [a, b, c, e] = points;
    let line = sk.add_line(a, b).unwrap();
    let arc = sk.add_arc(c, b, e).unwrap();
    let kind = on_xy(sk);
    Track {
        sketch: d.add_feature("Skizze1", kind).unwrap(),
        line,
        arc,
        points,
    }
}

fn curve(t: &Track, curve: CurveId) -> AxisEdgeRef {
    AxisEdgeRef::Sketch {
        sketch: t.sketch,
        curve,
    }
}

fn row(t: &Track, count: f64, value: f64) -> PathRow {
    PathRow {
        edges: vec![curve(t, t.line), curve(t, t.arc)],
        flip: false,
        closed: false,
        count,
        spread: Spread::Spacing,
        value,
        start: 0.0,
        way: Way::One,
        along: true,
    }
}

fn step(bodies: &[BodyRef], row: PathRow) -> PatternStep {
    PatternStep {
        objects: bodies.to_vec().into(),
        layout: PatternLayout::Path(row),
        suppressed: vec![],
        names: Default::default(),
    }
}

fn add(d: &mut Document, s: PatternStep) -> FeatureId {
    let id = d
        .add_feature("Pfadanordnung1", FeatureKind::Pattern(Box::new(s)))
        .unwrap();
    assert_eq!(status(d, id), FeatureStatus::Ok);
    id
}

fn status(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

fn edit(d: &mut Document, id: FeatureId, f: impl FnOnce(&mut PatternStep, &mut PathRow)) {
    d.update(id, |k| {
        let FeatureKind::Pattern(s) = k else {
            panic!("keine Anordnung")
        };
        let PatternLayout::Path(mut row) = s.layout.clone() else {
            panic!("kein Pfad")
        };
        f(s, &mut row);
        s.layout = PatternLayout::Path(row);
    })
    .unwrap();
}

/// Mitten der Kopien.
fn middles(d: &Document, id: FeatureId) -> Vec<DVec3> {
    (0..)
        .map_while(|i| d.body(body(id, i)))
        .map(|s| {
            let n = s.vertices.len() as f64;
            assert!(validate(s).is_ok());
            s.vertices.iter().map(|(_, v)| v.point).sum::<DVec3>() / n
        })
        .collect()
}

#[track_caller]
fn same(got: &[DVec3], want: &[DVec3]) {
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(g.distance(*w) < 2e-3, "{got:?} instead of {want:?}");
    }
}

/// Mitte (15 | 0) bei s = 60 dreht 57,3° mit; „Identisch“ verschiebt nur.
#[test]
fn copies_follow_the_path() {
    let mut d = Document::new();
    let t = track(&mut d);
    let a = block(&mut d, v(15.0, 5.0, 2.0));
    let id = add(&mut d, step(&[a], row(&t, 4.0, 20.0)));
    let turned = v(71.829 - 5.0 * 1f64.sin(), 9.194 + 5.0 * 1f64.cos(), 2.0);
    same(
        &middles(&d, id),
        &[v(35.0, 5.0, 2.0), v(55.0, 5.0, 2.0), turned],
    );
    edit(&mut d, id, |_, r| r.along = false);
    same(&middles(&d, id)[2..], &[v(71.829, 14.194, 2.0)]);
    // Hinter dem Ende (Länge 71,416) gerade weiter.
    edit(&mut d, id, |_, r| (r.count, r.value) = (2.0, 81.4159));
    same(&middles(&d, id), &[v(75.0, 35.0, 2.0)]);
}

/// Alle Körper drehen gemeinsam um den Pfadpunkt neben der Mitte ihrer Hülle.
#[test]
fn several_bodies_turn_together() {
    let mut d = Document::new();
    let t = track(&mut d);
    let far = block(&mut d, v(57.5, 22.5, 2.0));
    let near = block(&mut d, v(0.0, 0.0, 2.0));
    let id = add(&mut d, step(&[far, near], row(&t, 2.0, 20.0)));
    same(&middles(&d, id), &[v(77.5, 22.5, 2.0), v(20.0, 0.0, 2.0)]);
}

#[test]
fn start_point_direction_and_both_ways() {
    let mut d = Document::new();
    let t = track(&mut d);
    let a = block(&mut d, v(0.0, 0.0, 2.0));
    let line_only = PathRow {
        edges: vec![curve(&t, t.line)],
        along: false,
        ..row(&t, 2.0, 15.0)
    };
    let id = add(&mut d, step(&[a], line_only));
    // Der Abstand zählt ab dem Anfang des Pfads (in Fusion gemessen), der Startpunkt liegt bei 20.
    edit(&mut d, id, |_, r| (r.start, r.value) = (0.5, 35.0));
    same(&middles(&d, id), &[v(15.0, 0.0, 2.0)]);
    edit(&mut d, id, |_, r| r.flip = true);
    same(&middles(&d, id), &[v(-15.0, 0.0, 2.0)]);
    edit(&mut d, id, |_, r| {
        (r.flip, r.count, r.way) = (false, 4.0, Way::Symmetric)
    });
    same(
        &middles(&d, id),
        &[-30.0, -15.0, 15.0].map(|x| v(x, 0.0, 2.0)),
    );
    edit(&mut d, id, |_, r| r.spread = Spread::Extent);
    same(&middles(&d, id)[2..], &[v(10.0, 0.0, 2.0)]);
}

/// Gemessen im Fenster von Fusion 2707.1.38: Linie 40, Viertelbogen r = 20, Linie 40, nach einer
/// Ecke Linie 40; Startpunkt 0,2 (30,283 mm), „Identisch“.
#[test]
fn the_distance_counts_from_the_beginning_of_the_path() {
    let mut d = Document::new();
    let mut s = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let at = [
        (0.0, 0.0),
        (40.0, 0.0),
        (60.0, 20.0),
        (60.0, 60.0),
        (100.0, 60.0),
    ];
    let p = at.map(|(x, y)| s.add_point(x, y).unwrap());
    let c = s.add_point(40.0, 20.0).unwrap();
    let curves = [
        s.add_line(p[0], p[1]).unwrap(),
        s.add_arc(c, p[1], p[2]).unwrap(),
        s.add_line(p[2], p[3]).unwrap(),
        s.add_line(p[3], p[4]).unwrap(),
    ];
    let sketch = d.add_feature("Skizze1", on_xy(s)).unwrap();
    let a = block(&mut d, DVec3::ZERO);
    let r = PathRow {
        edges: curves
            .map(|curve| AxisEdgeRef::Sketch { sketch, curve })
            .to_vec(),
        flip: false,
        closed: false,
        count: 3.0,
        spread: Spread::Extent,
        value: 60.0,
        start: 0.2,
        way: Way::One,
        along: false,
    };
    let id = add(&mut d, step(&[a], r));
    let near = |got: Vec<DVec3>, want: [(f64, f64); 2]| {
        assert_eq!(got.len(), 2);
        for (g, (x, y)) in got.iter().zip(want) {
            assert!(g.distance(v(x, y, 0.0)) < 2e-3, "{g:?} statt {x}|{y}");
        }
    };
    near(middles(&d, id), [(14.802, 0.657), (26.546, 9.194)]);
    edit(&mut d, id, |_, r| {
        (r.spread, r.value) = (Spread::Spacing, 40.0)
    });
    near(middles(&d, id), [(9.717, 0.0), (19.056, 2.314)]);
}

#[test]
fn wrong_input_is_refused() {
    let mut d = Document::new();
    let t = track(&mut d);
    let a = block(&mut d, DVec3::ZERO);
    let bad: [fn(&mut PathRow); 8] = [
        |r| r.value = -1.0,
        |r| r.start = 1.2,
        |r| r.start = -0.1,
        |r| r.edges.clear(),
        |r| r.count = 10_001.0,
        |r| r.value = f64::NAN,
        // Bis zum Startpunkt oder davor bleibt kein Abstand übrig.
        |r| r.value = 0.0,
        |r| (r.start, r.value) = (0.5, 10.0),
    ];
    for f in bad {
        let mut r = row(&t, 3.0, 20.0);
        f(&mut r);
        let kind = FeatureKind::Pattern(Box::new(step(&[a], r)));
        let id = d.add_feature("P", kind).unwrap();
        assert!(matches!(status(&d, id), FeatureStatus::Error(_)));
        assert!(d.body(body(id, 0)).is_none());
    }
    // Ein unterbrochener Pfad ist ein Fehler des Schritts.
    let mut other = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    let p = [100.0, 120.0].map(|x| other.add_point(x, 0.0).unwrap());
    let line = other.add_line(p[0], p[1]).unwrap();
    let kind = on_xy(other);
    let sketch = d.add_feature("Skizze2", kind).unwrap();
    let mut r = row(&t, 3.0, 20.0);
    r.edges.push(AxisEdgeRef::Sketch {
        sketch,
        curve: line,
    });
    let kind = FeatureKind::Pattern(Box::new(step(&[a], r)));
    let id = d.add_feature("P", kind).unwrap();
    assert!(matches!(status(&d, id), FeatureStatus::Error(_)));
}

/// Wird der Pfad länger oder wandert der Körper, folgen die Exemplare; die Laufrichtung bleibt.
#[test]
fn copies_follow_changes_without_turning_round() {
    let mut d = Document::new();
    let t = track(&mut d);
    let a = block(&mut d, v(0.0, 0.0, 2.0));
    let mut r = row(&t, 2.0, 0.0);
    (r.edges, r.spread) = (vec![curve(&t, t.line)], Spread::Extent);
    r.value = 40.0;
    let id = add(&mut d, step(&[a], r));
    d.update(a.feature, |k| {
        let FeatureKind::Box { origin, .. } = k else {
            panic!()
        };
        *origin += v(38.0, 0.0, 0.0);
    })
    .unwrap();
    same(&middles(&d, id), &[v(78.0, 0.0, 2.0)]);
    // Linie schräg gestellt: gleiche Länge, neue Richtung.
    d.update(t.sketch, |k| {
        let FeatureKind::Sketch(s) = k else { panic!() };
        let [a, b, c, e] = t.points;
        for (p, x, y) in [
            (b, 0.0, 40.0),
            (c, -20.0, 40.0),
            (e, -20.0, 60.0),
            (a, 0.0, 0.0),
        ] {
            s.sketch.set_point_xy(p, x, y).unwrap();
        }
    })
    .unwrap();
    same(&middles(&d, id), &[v(38.0, 40.0, 2.0)]);
}

/// Körperkanten als Pfad, um eine Ecke herum.
#[test]
fn body_edges_make_a_path() {
    let mut d = Document::new();
    let big = d
        .add_feature(
            "Würfel",
            FeatureKind::Box {
                size: DVec3::splat(30.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let edge = |d: &Document, p: DVec3, q: DVec3| {
        let s = d.body(body(big, 0)).unwrap();
        let (id, _) = s
            .edges
            .iter()
            .find(|(_, e)| {
                let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
                (a == p && b == q) || (a == q && b == p)
            })
            .unwrap();
        AxisEdgeRef::Body(EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap())
    };
    let c = [
        DVec3::ZERO,
        v(30.0, 0.0, 0.0),
        v(30.0, 30.0, 0.0),
        v(30.0, 30.0, 30.0),
    ];
    let edges: Vec<_> = (0..3).map(|k| edge(&d, c[k], c[k + 1])).collect();
    let a = block(&mut d, v(0.0, -4.0, 0.0));
    let mut r = PathRow {
        edges,
        flip: false,
        closed: false,
        count: 6.0,
        spread: Spread::Spacing,
        value: 14.0,
        start: 0.0,
        way: Way::One,
        along: true,
    };
    // Die Kante selbst kann in −X laufen; das Fenster stellt die Richtung ein.
    let solids = [d.body(body(big, 0)).unwrap()];
    let path = r.resolve(&d, &solids, &Tolerance::default()).unwrap();
    r.flip = path.starts_far_from(DVec3::ZERO);
    let id = add(&mut d, step(&[a], r));
    // Die Seite −Y wandert um Z nach +X und bleibt dort beim Knick nach oben.
    same(
        &middles(&d, id),
        &[
            v(14.0, -4.0, 0.0),
            v(28.0, -4.0, 0.0),
            v(34.0, 12.0, 0.0),
            v(34.0, 26.0, 0.0),
            v(34.0, 30.0, 10.0),
        ],
    );
}

#[test]
fn formulas_drive_the_path() {
    use FieldKey::{Abstand1, Anteil, Anzahl1};
    let mut d = Document::new();
    d.add_parameter("n", "3", ParamUnit::Number, "").unwrap();
    d.add_parameter("a", "10", ParamUnit::Length, "").unwrap();
    let t = track(&mut d);
    let b = block(&mut d, v(0.0, 0.0, 2.0));
    let mut r = row(&t, 1.0, 1.0);
    r.along = false;
    let kind = FeatureKind::Pattern(Box::new(step(&[b], r)));
    assert_eq!(field_keys(&kind), [Anzahl1, Abstand1, Anteil]);
    assert_eq!(field_label(&kind, Anteil), "Startpunkt");
    let texts = [(Anzahl1, "n"), (Abstand1, "a"), (Anteil, "n/30")];
    let texts = texts.map(|(k, t)| (k, t.to_string())).into();
    let id = d.add_feature_with_formulas("P", kind, texts).unwrap();
    // Startpunkt 3/30 der Länge 40 + 10π; ab dort bleibt der Rest von 10.
    let step = 10.0 - (40.0 + 10.0 * std::f64::consts::PI) * 0.1;
    same(
        &middles(&d, id),
        &[v(step, 0.0, 2.0), v(2.0 * step, 0.0, 2.0)],
    );
}

/// Ein späterer Bezug auf Exemplar 2 bleibt dort (3 → 2 → 3), und der Schritt hängt an der Skizze.
#[test]
fn later_steps_and_the_sketch() {
    let mut d = Document::new();
    let t = track(&mut d);
    let a = block(&mut d, v(0.0, 0.0, 2.0));
    let id = add(&mut d, step(&[a], row(&t, 3.0, 20.0)));
    let kind = FeatureKind::RemoveBody { body: body(id, 1) };
    let gone = d.add_feature("Entfernen", kind).unwrap();
    edit(&mut d, id, |_, r| r.count = 2.0);
    assert!(matches!(status(&d, gone), FeatureStatus::Error(_)));
    edit(&mut d, id, |_, r| r.count = 3.0);
    assert_eq!(status(&d, gone), FeatureStatus::Ok);
    d.set_suppressed(t.sketch, true).unwrap();
    assert!(!matches!(status(&d, id), FeatureStatus::Ok));
    d.set_suppressed(t.sketch, false).unwrap();
    assert_eq!(status(&d, id), FeatureStatus::Ok);
}

/// Körperanordnung auf dem Rechteck 40 × 30 ab der Linie (0 | 0)–(40 | 0), 9 Stück im Abstand 12;
/// Verschiebungen in Fusion gemessen (M-D6). Eine gerundete Ecke öffnet den Pfad: Er beginnt am
/// freien Ende der ersten Linie. Bei Ecke (0 | 0) springt Fusion nach 35 mm, PlanoraCAD läuft
/// weiter.
#[test]
fn a_closed_path_opens_at_a_rounded_corner() {
    let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 30.0), (0.0, 30.0)];
    let pick = |sk: &Sketch, i: usize, lines: &[CurveId; 4]| {
        let middle = |k: usize| {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            planora_math::DVec2::new((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
        };
        let [a, b] = [i, (i + 3) % 4].map(|k| CurvePick {
            curve: lines[k],
            at: middle(k),
        });
        sk.fillet_plan(a, b, 5.0).unwrap()
    };
    let closed = [
        (12.0, 0.0),
        (24.0, 0.0),
        (36.0, 0.0),
        (40.0, 8.0),
        (40.0, 20.0),
        (38.0, 30.0),
        (26.0, 30.0),
        (14.0, 30.0),
    ];
    let first = [
        (12.0, 0.0),
        (24.0, 0.0),
        (35.0, 1.0),
        (35.0, 13.0),
        (35.0, 25.0),
        (28.0, 30.0),
        (16.0, 30.0),
        (4.0, 30.0),
    ];
    let second = first.map(|(x, y)| (-x, y));
    for (corner, want) in [(0, first), (1, second)] {
        let mut d = Document::new();
        let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
        let p = corners.map(|(x, y)| sk.add_point(x, y).unwrap());
        let lines = [0, 1, 2, 3].map(|i| sk.add_line(p[i], p[(i + 1) % 4]).unwrap());
        let sketch = d.add_feature("Skizze1", on_xy(sk)).unwrap();
        let a = block(&mut d, DVec3::ZERO);
        let row = PathRow {
            edges: lines
                .map(|curve| AxisEdgeRef::Sketch { sketch, curve })
                .to_vec(),
            flip: false,
            closed: true,
            count: 9.0,
            spread: Spread::Spacing,
            value: 12.0,
            start: 0.0,
            way: Way::One,
            along: false,
        };
        let id = add(&mut d, step(&[a], row));
        let at = |w: [(f64, f64); 8]| w.map(|(x, y)| v(x, y, 0.0));
        same(&middles(&d, id), &at(closed));
        d.update(sketch, |k| {
            let FeatureKind::Sketch(f) = k else {
                panic!("keine Skizze")
            };
            let plan = pick(&f.sketch, corner, &lines);
            f.sketch.add_fillet(&plan, None).unwrap();
        })
        .unwrap();
        assert_eq!(status(&d, id), FeatureStatus::Ok);
        same(&middles(&d, id), &at(want));
    }
}
