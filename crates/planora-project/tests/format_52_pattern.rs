//! Dateiformat 52 (TP 12): Anordnung und Spiegeln von Körpern. Alle anderen Dokumente bleiben
//! bytegleich im alten Format.

use planora_feature::formulas::{FieldKey, Formulas};
use planora_feature::pattern::construct::ConstructionRef;
use planora_feature::pattern::features::{Compute, FeatureSet};
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, PlaneBase, PointRef, StdAxis};
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_52, required_format,
};
use planora_sketch::Sketch;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn row(axis: Option<StdAxis>, count: f64, spread: Spread, way: Way) -> Row {
    Row {
        axis: axis.map(AxisRef::Standard),
        count,
        spread,
        value: 30.0,
        way,
    }
}

/// Ein Würfel mit jeder Verteilung, dazu ein Schritt an einer Kopie.
fn with_steps() -> (Document, Vec<FeatureId>) {
    let mut d = Document::new();
    let kind = FeatureKind::Box {
        size: DVec3::splat(10.0),
        origin: DVec3::new(5.0, 0.0, 0.0),
    };
    let cube = body(d.add_feature("Würfel", kind).unwrap(), 0);
    let circle = |spread| PatternLayout::Circle {
        axis: LineRef::Axis(AxisRef::Standard(StdAxis::Z)),
        count: 3.0,
        angle: 90.0,
        spread,
    };
    let layouts = [
        PatternLayout::Rect {
            first: row(Some(StdAxis::X), 4.0, Spread::Spacing, Way::Symmetric),
            second: row(None, 2.0, Spread::Extent, Way::One),
        },
        circle(CircleSpread::Full),
        circle(CircleSpread::Angle),
        circle(CircleSpread::Symmetric),
    ];
    let mut ids = Vec::new();
    for (n, layout) in layouts.into_iter().enumerate() {
        let step = PatternStep {
            objects: vec![cube].into(),
            layout,
            suppressed: if n == 0 { vec![[-1, 1]] } else { vec![] },
            names: Default::default(),
        };
        ids.push(
            d.add_feature("A", FeatureKind::Pattern(Box::new(step)))
                .unwrap(),
        );
    }
    let mirror = MirrorStep {
        objects: vec![body(ids[0], 1)].into(),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join: true,
        names: Default::default(),
    };
    ids.push(
        d.add_feature("S", FeatureKind::Mirror(Box::new(mirror)))
            .unwrap(),
    );
    for id in &ids {
        assert_eq!(d.feature(*id).unwrap().status, FeatureStatus::Ok);
    }
    (d, ids)
}

#[test]
fn round_trip_keeps_every_layout() {
    let (mut d, ids) = with_steps();
    d.rename_body(body(ids[0], 0), "Eigener Name").unwrap();
    let snap = d.snapshot();
    assert!(needs_format_52(&snap));
    assert_eq!(required_format(&snap), 52);
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], 52);
    let back = decode_version(&text, "x").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.01).unwrap();
    for id in ids {
        let (a, b) = (loaded.feature(id).unwrap(), d.feature(id).unwrap());
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.status, b.status);
    }
    let names = |d: &Document| -> Vec<_> {
        let all = d.visible_bodies().into_iter();
        all.map(|v| (d.body_key(v.body), d.body_display_name(v.body)))
            .collect()
    };
    assert_eq!(names(&loaded), names(&d));
    assert_eq!(encode_version(&loaded.snapshot()).unwrap(), text);
}

#[test]
fn formulas_drive_count_and_distance() {
    let (mut d, ids) = with_steps();
    let id = ids[0];
    d.delete(*ids.last().unwrap()).unwrap();
    let formulas: Formulas = [
        (FieldKey::Anzahl1, "1 + 1".to_string()),
        (FieldKey::Abstand1, "2 * 25 mm".to_string()),
    ]
    .into();
    d.update_with_formulas(id, |_| (), formulas).unwrap();
    let step = |d: &Document| {
        let FeatureKind::Pattern(p) = d.feature(id).unwrap().kind.clone() else {
            panic!()
        };
        p
    };
    let PatternLayout::Rect { first, .. } = &step(&d).layout else {
        panic!()
    };
    assert_eq!((first.count, first.value), (2.0, 50.0));
    let text = encode_version(&d.snapshot()).unwrap();
    let back = Document::from_snapshot(decode_version(&text, "x").unwrap(), 0.01).unwrap();
    assert_eq!(step(&back), step(&d));
    assert_eq!(
        back.feature(id).unwrap().formulas(),
        d.feature(id).unwrap().formulas()
    );
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 54);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_52(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() < 52, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn deleting_the_steps_restores_the_old_format() {
    let (mut d, ids) = with_steps();
    for id in ids.into_iter().rev() {
        assert_eq!(required_format(&d.snapshot()), 52);
        d.delete(id).unwrap();
    }
    assert!(required_format(&d.snapshot()) < 52);
}

#[test]
fn other_numbers_are_refused() {
    let (d, _) = with_steps();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 55.into();
    let got = decode_version(&v.to_string(), "x");
    assert!(matches!(got, Err(ProjectError::TooNew { found: 55, .. })));
    v["format"] = 51.into();
    let got = decode_version(&v.to_string(), "x");
    assert!(matches!(got, Err(ProjectError::Corrupt { .. })));
}

#[test]
fn bad_values_are_a_clear_error() {
    let (d, _) = with_steps();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    let edits: [fn(&mut serde_json::Value); 4] = [
        |a| a["koerper"] = serde_json::json!([]),
        |a| a["lage"]["richtung1"]["verteilung"] = "quer".into(),
        |a| a["lage"]["richtung1"]["anzahl"] = 1e300.into(),
        |a| a["namen"] = serde_json::json!({"5": " "}),
    ];
    for (n, edit) in edits.iter().enumerate() {
        let mut v = good.clone();
        let steps = v["features"].as_array_mut().unwrap();
        let hit = steps
            .iter_mut()
            .find(|f| f.to_string().contains("rechteckig"))
            .unwrap();
        let kind = hit.as_object_mut().unwrap();
        let nested = kind.values_mut().find(|v| v.get("lage").is_some());
        match nested {
            Some(k) => edit(k),
            None => edit(hit),
        }
        let got = decode_version(&v.to_string(), "x");
        assert!(matches!(got, Err(ProjectError::Corrupt { .. })), "Fall {n}");
    }
}

/// Ebene, Achse und Punkt des Ursprungs auf einem Pfad, dazu eine Skizze auf einer Kopie.
fn with_construction() -> (Document, Vec<FeatureId>) {
    let mut d = Document::new();
    let mut sk = Sketch::new(Frame::WORLD, "Pfad", Tolerance::default());
    let (a, b) = (sk.add_point(0.0, 0.0), sk.add_point(90.0, 0.0));
    let curve = sk.add_line(a.unwrap(), b.unwrap()).unwrap();
    let on = |sketch, plane| {
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane,
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        })
    };
    let standard = SketchPlane::Standard(StandardPlane::XY);
    let sketch = d.add_feature("Pfad", on(sk, standard)).unwrap();
    let path = |spread, way, along: bool| PathRow {
        edges: vec![AxisEdgeRef::Sketch { sketch, curve }],
        flip: !along,
        closed: false,
        count: 3.0,
        spread,
        // Zählt ab dem Anfang des Pfads: Startpunkt 22,5 mm und 20 mm dahinter.
        value: 42.5,
        start: 0.25,
        way,
        along,
    };
    let steps = [
        (
            ConstructionRef::Plane(PlaneBase::Standard(StandardPlane::YZ)),
            path(Spread::Spacing, Way::One, true),
        ),
        (
            ConstructionRef::Axis(AxisRef::Standard(StdAxis::Y)),
            path(Spread::Extent, Way::Symmetric, false),
        ),
        (
            ConstructionRef::Point(PointRef::Origin),
            path(Spread::Extent, Way::One, true),
        ),
    ];
    let mut ids = Vec::new();
    for (source, row) in steps {
        let step = PatternStep {
            objects: PlacedObjects::Construction(source),
            layout: PatternLayout::Path(row),
            suppressed: vec![],
            names: Default::default(),
        };
        let kind = FeatureKind::Pattern(Box::new(step));
        ids.push(d.add_feature("A", kind).unwrap());
    }
    let first = d.construction_copies().next().unwrap().id;
    let mirror = MirrorStep {
        objects: PlacedObjects::Construction(ConstructionRef::Plane(PlaneBase::Plane(first))),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join: false,
        names: Default::default(),
    };
    let kind = FeatureKind::Mirror(Box::new(mirror));
    ids.push(d.add_feature("S", kind).unwrap());
    let empty = Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default());
    let kind = on(empty, SketchPlane::OnPlane(first));
    ids.push(d.add_feature("Skizze2", kind).unwrap());
    for id in &ids {
        assert_eq!(d.feature(*id).unwrap().status, FeatureStatus::Ok);
    }
    (d, ids)
}

#[test]
fn round_trip_keeps_paths_and_construction() {
    let (d, ids) = with_construction();
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(value(&text)["format"], 52);
    let back = decode_version(&text, "x").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.01).unwrap();
    for id in ids {
        let (a, b) = (loaded.feature(id).unwrap(), d.feature(id).unwrap());
        // Skizzen zählen beim Laden ihren Stand neu; sie vergleicht der Text oben.
        if !matches!(a.kind, FeatureKind::Sketch(_)) {
            assert_eq!(a.kind, b.kind);
        }
        assert_eq!(a.status, b.status);
    }
    let copies = |d: &Document| -> Vec<_> {
        d.construction_copies()
            .map(|c| (c.id, c.name.to_string(), c.geom))
            .collect()
    };
    assert_eq!(copies(&d).len(), 7);
    assert_eq!(copies(&loaded), copies(&d));
    assert_eq!(encode_version(&loaded.snapshot()).unwrap(), text);
}

#[test]
fn bodies_and_construction_do_not_mix() {
    let (d, _) = with_construction();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    let step = &mut v["features"][1]["art"];
    assert!(step.get("koerper").is_none(), "{step}");
    step["koerper"] = serde_json::json!([{"feature": 1, "index": 0}]);
    let got = decode_version(&v.to_string(), "x");
    assert!(matches!(got, Err(ProjectError::Corrupt { .. })));
}

#[test]
fn step_numbers_stay_below_the_copies() {
    let (d, _) = with_construction();
    let mut snap = d.snapshot();
    snap.next_id = 1 << 32;
    assert!(Document::from_snapshot(snap, 0.01).is_err());
}

/// Eine Skizze mit einer Linie als Pfad und einem Kreis als Vorlage; `on_path` ordnet auf dem Pfad
/// an, sonst rechteckig.
fn sketch_pattern(on_path: bool) -> Document {
    use planora_sketch::{PatternDir, PatternKind, PatternPlan};
    let mut sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let (a, b) = (sk.add_point(0.0, 0.0), sk.add_point(40.0, 0.0));
    let line = sk.add_line(a.unwrap(), b.unwrap()).unwrap();
    let c = sk.add_point(0.0, 5.0).unwrap();
    let circle = sk.add_circle(c, 1.0).unwrap();
    let kind = if on_path {
        PatternKind::Path {
            curves: vec![line],
            extent: true,
            symmetric: true,
            flip: true,
            along: false,
        }
    } else {
        PatternKind::Rect {
            dirs: [PatternDir::Line(line), PatternDir::Perpendicular],
            extent: [false; 2],
            symmetric: [false; 2],
        }
    };
    sk.add_pattern(&PatternPlan {
        kind,
        sources: vec![circle],
        counts: [3, 1],
        values: if on_path { [20.0, 0.25] } else { [10.0; 2] },
        suppressed: vec![],
    })
    .unwrap();
    let mut d = Document::new();
    let sketch = SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    };
    d.add_feature("Skizze", FeatureKind::Sketch(sketch))
        .unwrap();
    d
}

#[test]
fn only_a_path_in_a_sketch_needs_the_format() {
    let old = sketch_pattern(false).snapshot();
    assert!(!needs_format_52(&old));
    let snap = sketch_pattern(true).snapshot();
    assert!(needs_format_52(&snap));
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], 52);
    let back = decode_version(&text, "x").unwrap();
    let again = encode_version(&back).unwrap();
    assert_eq!(value(&again), value(&text));
    let kinds = |s: &Snapshot| -> Vec<planora_sketch::PatternKind> {
        let sketch = s.features.iter().find_map(|f| match &f.kind {
            FeatureKind::Sketch(k) => Some(k),
            _ => None,
        });
        let all = sketch.unwrap().sketch.patterns();
        all.map(|(_, d)| d.kind.clone()).collect()
    };
    assert_eq!(kinds(&back), kinds(&snap));
}

/// Würfel, an x angeordnet und an YZ gespiegelt, als Arbeitsschritte.
fn with_features(compute: Compute) -> Document {
    let mut d = Document::new();
    let size = DVec3::splat(10.0);
    let origin = DVec3::new(5.0, 0.0, 0.0);
    let cube = d
        .add_feature("Würfel", FeatureKind::Box { size, origin })
        .unwrap();
    let objects = |steps: &[FeatureId]| {
        PlacedObjects::Features(FeatureSet {
            steps: steps.to_vec(),
            compute,
        })
    };
    let layout = PatternLayout::Rect {
        first: row(Some(StdAxis::X), 3.0, Spread::Spacing, Way::One),
        second: row(None, 1.0, Spread::Spacing, Way::One),
    };
    let kind = FeatureKind::Pattern(Box::new(PatternStep {
        objects: objects(&[cube]),
        layout,
        suppressed: vec![[1, 0]],
        names: Default::default(),
    }));
    let pattern = d.add_feature("Anordnung", kind).unwrap();
    let kind = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: objects(&[pattern, cube]),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join: false,
        names: Default::default(),
    }));
    d.add_feature("Spiegeln", kind).unwrap();
    d
}

#[test]
fn round_trip_keeps_features_and_their_compute_option() {
    for compute in [Compute::Identical, Compute::Adjusted, Compute::Optimized] {
        let d = with_features(compute);
        assert_eq!(d.visible_bodies().len(), 4);
        let text = encode_version(&d.snapshot()).unwrap();
        assert_eq!(value(&text)["format"], 52);
        let loaded = Document::from_snapshot(decode_version(&text, "x").unwrap(), 0.01).unwrap();
        for (a, b) in d.features().iter().zip(loaded.features()) {
            assert_eq!((&a.kind, &a.status), (&b.kind, &b.status));
            assert_eq!(b.status, FeatureStatus::Ok);
        }
        assert_eq!(encode_version(&loaded.snapshot()).unwrap(), text);
    }
}

#[test]
fn bad_feature_lists_are_refused() {
    let good = value(&encode_version(&with_features(Compute::Adjusted).snapshot()).unwrap());
    let edits: [fn(&mut serde_json::Value); 4] = [
        |a| a["berechnen"] = "optimal".into(),
        |a| a["berechnen"] = serde_json::Value::Null,
        |a| a["koerper"] = serde_json::json!([{"feature": 1, "index": 0}]),
        |a| a["schritte"] = serde_json::json!([]),
    ];
    for (n, edit) in edits.iter().enumerate() {
        let mut v = good.clone();
        edit(&mut v["features"][1]["art"]);
        let got = decode_version(&v.to_string(), "x");
        assert!(matches!(got, Err(ProjectError::Corrupt { .. })), "Fall {n}");
    }
    // Ein Schritt, den es nicht gibt, der Schritt selbst oder ein späterer: nur ein Fehler am
    // Schritt, kein Absturz.
    for wrong in [99, 2, 3] {
        let mut v = good.clone();
        v["features"][1]["art"]["schritte"] = serde_json::json!([wrong]);
        if let Ok(s) = decode_version(&v.to_string(), "x")
            && let Ok(d) = Document::from_snapshot(s, 0.01)
        {
            let status = &d.features()[1].status;
            assert_ne!(*status, FeatureStatus::Ok, "{wrong}");
        }
    }
}

/// Die Flächen eines Würfels, an x angeordnet und an YZ gespiegelt.
fn with_faces() -> Document {
    let mut d = Document::new();
    let size = DVec3::splat(10.0);
    let origin = DVec3::new(5.0, 0.0, 0.0);
    let cube = d
        .add_feature("Würfel", FeatureKind::Box { size, origin })
        .unwrap();
    let solid = d.body(body(cube, 0)).unwrap();
    let tol = planora_math::Tolerance::default();
    let ids = solid.faces.iter().map(|(f, _)| f);
    let faces = ids.map(|f| FaceRef::from_face(solid, f, &tol).unwrap());
    let picks = vec![FacePick {
        body: body(cube, 0),
        faces: faces.collect(),
    }];
    let layout = PatternLayout::Rect {
        first: row(Some(StdAxis::X), 3.0, Spread::Spacing, Way::One),
        second: row(None, 1.0, Spread::Spacing, Way::One),
    };
    let kind = FeatureKind::Pattern(Box::new(PatternStep {
        objects: PlacedObjects::Faces(picks.clone()),
        layout,
        suppressed: vec![[1, 0]],
        names: Default::default(),
    }));
    d.add_feature("Anordnung", kind).unwrap();
    let kind = FeatureKind::Mirror(Box::new(MirrorStep {
        objects: PlacedObjects::Faces(picks),
        plane: PlaneBase::Standard(StandardPlane::YZ),
        join: false,
        names: Default::default(),
    }));
    d.add_feature("Spiegeln", kind).unwrap();
    d
}

#[test]
fn round_trip_keeps_faces() {
    let d = with_faces();
    assert_eq!(d.visible_bodies().len(), 3);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(value(&text)["format"], 52);
    let loaded = Document::from_snapshot(decode_version(&text, "x").unwrap(), 0.01).unwrap();
    for (a, b) in d.features().iter().zip(loaded.features()) {
        assert_eq!((&a.kind, &a.status), (&b.kind, &b.status));
        assert_eq!(b.status, FeatureStatus::Ok);
    }
    assert_eq!(encode_version(&loaded.snapshot()).unwrap(), text);
}

#[test]
fn bad_faces_are_refused() {
    let good = value(&encode_version(&with_faces().snapshot()).unwrap());
    let edits: [fn(&mut serde_json::Value); 4] = [
        |a| a["berechnen"] = "optimiert".into(),
        |a| a["koerper"] = serde_json::json!([{"feature": 1, "index": 0}]),
        |a| a["flaechen"][0]["flaechen"] = serde_json::json!([]),
        |a| a["schritte"] = serde_json::json!([1]),
    ];
    for step in [1, 2] {
        for (n, edit) in edits.iter().enumerate() {
            let mut v = good.clone();
            edit(&mut v["features"][step]["art"]);
            let got = decode_version(&v.to_string(), "x");
            assert!(matches!(got, Err(ProjectError::Corrupt { .. })), "Fall {n}");
        }
    }
}
