//! Ebenen, Achsen und Punkte in „Anordnung“ und „Spiegeln“ (TP 12 E2). Zahlen aus der Messung.

use planora_feature::pattern::construct::*;
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::placement::LineRef;
use planora_feature::planes::*;
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn near(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 2e-3
}

const X: AxisRef = AxisRef::Standard(StdAxis::X);
const Y: AxisRef = AxisRef::Standard(StdAxis::Y);
const Z: AxisRef = AxisRef::Standard(StdAxis::Z);
const YZ: PlaneBase = PlaneBase::Standard(StandardPlane::YZ);

fn sketch(sketch: Sketch) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

fn empty_sketch() -> Sketch {
    Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default())
}

/// Ebene `distance` vor YZ.
fn plane(d: &mut Document, distance: f64) -> FeatureId {
    let def = PlaneDef::Offset {
        base: YZ,
        distance,
        to: None,
    };
    let kind = FeatureKind::Plane(PlaneFeature {
        def,
        offset: 0.0,
        size: PlaneSize::Standard,
    });
    d.add_feature("Ebene 1", kind).unwrap()
}

/// Achse durch (10,10) und (20,30).
fn axis(d: &mut Document) -> FeatureId {
    let mut sk = empty_sketch();
    let a = sk.add_point(10.0, 10.0).unwrap();
    let b = sk.add_point(20.0, 30.0).unwrap();
    let curve = sk.add_line(a, b).unwrap();
    let sketch = d.add_feature("Skizze1", sketch(sk)).unwrap();
    let def = AxisDef::Edge(AxisEdgeRef::Sketch { sketch, curve });
    d.add_feature("Achse 1", FeatureKind::Axis(AxisFeature { def }))
        .unwrap()
}

/// Punkt bei (10,10).
fn point(d: &mut Document) -> FeatureId {
    let mut sk = empty_sketch();
    let point = sk.add_point(10.0, 10.0).unwrap();
    let sketch = d.add_feature("Skizze1", sketch(sk)).unwrap();
    let def = PointDef::AtPoint(PointRef::SketchPoint { sketch, point });
    d.add_feature("Punkt 1", FeatureKind::Point(PointFeature { def }))
        .unwrap()
}

fn of_plane(id: FeatureId) -> ConstructionRef {
    ConstructionRef::Plane(PlaneBase::Plane(id))
}

fn of_axis(id: FeatureId) -> ConstructionRef {
    ConstructionRef::Axis(AxisRef::Construction(id))
}

fn of_point(id: FeatureId) -> ConstructionRef {
    ConstructionRef::Point(PointRef::Construction(id))
}

fn pattern(source: ConstructionRef, layout: PatternLayout) -> PatternStep {
    PatternStep {
        objects: PlacedObjects::Construction(source),
        layout,
        suppressed: vec![],
        names: Default::default(),
    }
}

fn add(d: &mut Document, s: PatternStep) -> FeatureId {
    let id = d
        .add_feature("Anordnung1", FeatureKind::Pattern(Box::new(s)))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    id
}

fn refused(d: &mut Document, kind: FeatureKind) {
    let failed = match d.add_feature("Falsch", kind) {
        Ok(id) => matches!(d.feature(id).unwrap().status, FeatureStatus::Error(_)),
        Err(_) => true,
    };
    assert!(failed);
}

fn row(axis: Option<AxisRef>, count: f64, value: f64) -> Row {
    Row {
        axis,
        count,
        spread: Spread::Spacing,
        value,
        way: Way::One,
    }
}

fn rect(first: Row, second: Row) -> PatternLayout {
    PatternLayout::Rect { first, second }
}

fn along(axis: AxisRef, count: f64) -> PatternLayout {
    rect(row(Some(axis), count, 20.0), row(None, 1.0, 20.0))
}

fn round(axis: AxisRef) -> PatternLayout {
    PatternLayout::Circle {
        axis: LineRef::Axis(axis),
        count: 4.0,
        spread: CircleSpread::Full,
        angle: 360.0,
    }
}

/// Linie 40 mm in X, dann Viertelbogen r = 20; vier Stück alle 20 mm.
fn track(d: &mut Document) -> PatternLayout {
    let mut sk = empty_sketch();
    let [a, b, c, e] = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (60.0, 20.0)]
        .map(|(x, y)| sk.add_point(x, y).unwrap());
    let curves = [sk.add_line(a, b).unwrap(), sk.add_arc(c, b, e).unwrap()];
    let sketch = d.add_feature("Pfad", sketch(sk)).unwrap();
    PatternLayout::Path(PathRow {
        edges: curves
            .map(|curve| AxisEdgeRef::Sketch { sketch, curve })
            .to_vec(),
        flip: false,
        closed: false,
        count: 4.0,
        spread: Spread::Spacing,
        value: 20.0,
        start: 0.0,
        way: Way::One,
        along: true,
    })
}

fn set_count(d: &mut Document, id: FeatureId, n: f64) {
    d.update(id, |kind| match kind {
        FeatureKind::Pattern(p) => p.layout = along(X, n),
        _ => unreachable!(),
    })
    .unwrap();
}

fn copies(d: &Document) -> Vec<(FeatureId, String, ConstructionGeom)> {
    d.construction_copies()
        .map(|c| (c.id, c.name.to_string(), c.geom))
        .collect()
}

fn frame(g: ConstructionGeom) -> Frame {
    match g {
        ConstructionGeom::Plane(f) => f,
        _ => panic!("keine Ebene"),
    }
}

fn line(g: ConstructionGeom) -> (DVec3, DVec3) {
    match g {
        ConstructionGeom::Axis(a) => (a.point, a.dir),
        _ => panic!("keine Achse"),
    }
}

fn spot(g: ConstructionGeom) -> DVec3 {
    match g {
        ConstructionGeom::Point(p) => p,
        _ => panic!("kein Punkt"),
    }
}

#[test]
fn copies_follow_the_path_like_fusion() {
    let mut d = Document::new();
    let layout = track(&mut d);
    let (e, a, p) = (plane(&mut d, 15.0), axis(&mut d), point(&mut d));
    let sources = [
        of_plane(e),
        of_point(p),
        ConstructionRef::Plane(YZ),
        of_axis(a),
        ConstructionRef::Axis(X),
    ];
    let mut last = Vec::new();
    for s in sources {
        add(&mut d, pattern(s, layout.clone()));
        last.push(copies(&d).last().unwrap().2);
    }
    let f = frame(last[0]);
    assert!(near(f.origin, v(71.829, 9.194, 0.0)) && near(f.z, v(0.5403, 0.8415, 0.0)));
    assert!(near(spot(last[1]), v(58.415, 14.597, 0.0)));
    assert!(near(frame(last[2]).origin, v(56.829, 9.194, 0.0)));
    // Der gemeldete Punkt einer Achse kann auf ihr verschoben sein; die Gerade zählt.
    for (g, at, dir) in [
        (last[3], v(60.713, 10.39, 0.0), v(-0.511, 0.8596, 0.0)),
        (last[4], v(62.403, -1.009, 0.0), v(0.5403, 0.8415, 0.0)),
    ] {
        let (p, u) = line(g);
        assert!(near(u, dir) && (p - at).cross(dir).length() < 5e-3, "{p}");
    }
}

#[test]
fn names_count_on_and_stay() {
    let mut d = Document::new();
    let e = plane(&mut d, 15.0);
    let id = add(&mut d, pattern(of_plane(e), along(X, 3.0)));
    let first = copies(&d);
    let names: Vec<_> = first.iter().map(|c| c.1.as_str()).collect();
    assert_eq!(names, ["Ebene 2", "Ebene 3"]);
    assert!(near(frame(first[1].2).origin, v(55.0, 0.0, 0.0)));
    assert_eq!(first[1].0.owner(), id);
    d.rename(first[1].0, "Deckel").unwrap();
    assert_eq!(d.object_name(first[1].0), "Deckel");
    // Weg und wieder da: gleiche Kennung, gleicher Name.
    for n in [2.0, 3.0] {
        set_count(&mut d, id, n);
        assert_eq!(copies(&d).len(), n as usize - 1);
    }
    assert_eq!(copies(&d)[1].0, first[1].0);
    assert_eq!(copies(&d)[1].1, "Deckel");
}

#[test]
fn a_sketch_on_a_copy_waits_for_its_instance() {
    let mut d = Document::new();
    let e = plane(&mut d, 15.0);
    let id = add(&mut d, pattern(of_plane(e), along(X, 3.0)));
    let second = copies(&d)[1].0;
    let mut kind = sketch(empty_sketch());
    if let FeatureKind::Sketch(s) = &mut kind {
        s.plane = SketchPlane::OnPlane(second);
    }
    let sk = d.add_feature("Skizze2", kind).unwrap();
    let at = |d: &Document| d.sketch_of(sk).unwrap().frame().origin.x;
    assert_eq!(d.feature(sk).unwrap().status, FeatureStatus::Ok);
    assert!((at(&d) - 55.0).abs() < 1e-9);
    assert_eq!(d.dependents(id), [sk]);
    assert_eq!(d.dependents(e), [id, sk]);

    set_count(&mut d, id, 2.0);
    let FeatureStatus::Error(text) = &d.feature(sk).unwrap().status else {
        panic!("die Skizze hat keine Ebene mehr");
    };
    assert!(text.to_string().contains("Exemplar"), "{text}");
    set_count(&mut d, id, 3.0);
    assert_eq!(d.feature(sk).unwrap().status, FeatureStatus::Ok);
    assert!((at(&d) - 55.0).abs() < 1e-9);

    d.set_suppressed(id, true).unwrap();
    assert!(copies(&d).is_empty());
    assert!(matches!(
        d.feature(sk).unwrap().status,
        FeatureStatus::Skipped(_)
    ));
}

#[test]
fn copies_serve_as_source_again() {
    let mut d = Document::new();
    let e = plane(&mut d, 15.0);
    add(&mut d, pattern(of_plane(e), along(X, 2.0)));
    let copy = copies(&d)[0].0;
    let m = MirrorStep {
        objects: PlacedObjects::Construction(of_plane(copy)),
        plane: YZ,
        join: false,
        names: Default::default(),
    };
    let id = d
        .add_feature("Spiegeln1", FeatureKind::Mirror(Box::new(m)))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    let last = copies(&d).pop().unwrap();
    assert_eq!(last.1, "Ebene 3");
    assert!(near(frame(last.2).origin, v(-35.0, 0.0, 0.0)));
}

#[test]
fn turning_about_an_axis() {
    let mut d = Document::new();
    let e = plane(&mut d, 15.0);
    add(&mut d, pattern(of_plane(e), round(Z)));
    let wanted = [
        (v(0.0, 15.0, 0.0), DVec3::Y),
        (v(-15.0, 0.0, 0.0), -DVec3::X),
        (v(0.0, -15.0, 0.0), -DVec3::Y),
    ];
    for (c, (at, n)) in copies(&d).into_iter().zip(wanted) {
        assert!(near(frame(c.2).origin, at) && near(frame(c.2).z, n));
    }
    // Um eine Achse senkrecht zur Ebene liegen alle aufeinander; Fusion erlaubt das.
    add(&mut d, pattern(of_plane(e), round(X)));
    let stacked = copies(&d).split_off(3);
    assert_eq!(stacked.len(), 3);
    for c in stacked {
        assert!(near(frame(c.2).origin, v(15.0, 0.0, 0.0)));
    }
}

#[test]
fn useless_directions_are_refused() {
    let mut d = Document::new();
    let (e, a, p) = (plane(&mut d, 15.0), axis(&mut d), point(&mut d));
    let step = |s, l| FeatureKind::Pattern(Box::new(pattern(s, l)));
    refused(&mut d, step(of_plane(e), along(Y, 3.0)));
    refused(&mut d, step(ConstructionRef::Axis(X), along(X, 3.0)));
    // Anzahl 1 in der falschen Richtung stört nicht.
    let ok = rect(row(Some(X), 3.0, 20.0), row(Some(Y), 1.0, 10.0));
    add(&mut d, pattern(of_plane(e), ok));
    let grid = rect(row(Some(X), 3.0, 20.0), row(Some(Y), 2.0, 10.0));
    let before = copies(&d).len();
    add(&mut d, pattern(of_point(p), grid.clone()));
    let mut spots: Vec<_> = copies(&d)[before..].iter().map(|c| spot(c.2)).collect();
    spots.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
    let wanted = [(30, 10), (50, 10), (10, 20), (30, 20), (50, 20)];
    assert_eq!(spots.len(), wanted.len());
    for (s, (x, y)) in spots.into_iter().zip(wanted) {
        assert!(near(s, v(f64::from(x), f64::from(y), 0.0)), "{s}");
    }
    add(&mut d, pattern(of_axis(a), grid));
}

#[test]
fn mirrored_like_fusion() {
    let mut d = Document::new();
    let (e, a, p) = (plane(&mut d, 15.0), axis(&mut d), point(&mut d));
    let step = |s, plane, join| {
        FeatureKind::Mirror(Box::new(MirrorStep {
            objects: PlacedObjects::Construction(s),
            plane,
            join,
            names: Default::default(),
        }))
    };
    for s in [of_plane(e), of_axis(a), of_point(p)] {
        let id = d.add_feature("Spiegeln1", step(s, YZ, false)).unwrap();
        assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    }
    let c = copies(&d);
    let names: Vec<_> = c.iter().map(|c| c.1.as_str()).collect();
    assert_eq!(names, ["Ebene 2", "Achse 2", "Punkt 2"]);
    let f = frame(c[0].2);
    assert!(near(f.origin, v(-15.0, 0.0, 0.0)) && near(f.z, -DVec3::X));
    assert!(near(f.x.cross(f.y), f.z), "rechtshändig");
    let (at, dir) = line(c[1].2);
    assert!(near(dir, v(-0.4472, 0.8944, 0.0)));
    assert!((at - v(-10.0, 10.0, 0.0)).cross(dir).length() < 1e-3);
    assert!(near(spot(c[2].2), v(-10.0, 10.0, 0.0)));

    let xz = PlaneBase::Standard(StandardPlane::XZ);
    let origin = ConstructionRef::Point(PointRef::Origin);
    for kind in [
        step(ConstructionRef::Plane(YZ), YZ, false),
        step(of_plane(e), xz, false),
        step(ConstructionRef::Axis(X), YZ, false),
        step(ConstructionRef::Axis(Y), YZ, false),
        step(origin, YZ, false),
        step(of_point(p), YZ, true),
    ] {
        refused(&mut d, kind);
    }
}

#[test]
fn hiding_a_copy_survives_a_missing_instance() {
    let mut d = Document::new();
    let e = plane(&mut d, 15.0);
    let id = add(&mut d, pattern(of_plane(e), along(X, 3.0)));
    let second = copies(&d)[1].0;
    let mut shown = d.visibility().clone();
    shown.features.insert(second);
    d.set_visibility(shown);
    assert!(d.visibility().features.contains(&second));
    d.delete(id).unwrap();
    assert!(d.visibility().features.is_empty());
}

/// Fehlt das Exemplar eines Punkts, nennt die Meldung ihn beim Namen.
#[test]
fn a_missing_point_copy_is_named() {
    let mut d = Document::new();
    let p = point(&mut d);
    let id = add(&mut d, pattern(of_point(p), along(X, 3.0)));
    let last = copies(&d)[1].clone();
    let def = PointDef::AtPoint(PointRef::Construction(last.0));
    let on = d
        .add_feature("Punkt 9", FeatureKind::Point(PointFeature { def }))
        .unwrap();
    assert_eq!(d.feature(on).unwrap().status, FeatureStatus::Ok);
    set_count(&mut d, id, 2.0);
    let FeatureStatus::Error(text) = &d.feature(on).unwrap().status else {
        panic!("der Punkt hat keine Lage mehr");
    };
    let text = text.to_string();
    assert!(
        text.contains("Exemplar") && text.contains(&last.1),
        "{text}"
    );
}
