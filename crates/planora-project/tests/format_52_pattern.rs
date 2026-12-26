//! Dateiformat 52 (TP 12): Anordnung und Spiegeln von Körpern. Alle anderen Dokumente bleiben
//! bytegleich im alten Format.

use planora_feature::formulas::{FieldKey, Formulas};
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::*;
use planora_feature::planes::{AxisRef, PlaneBase, StdAxis};
use planora_feature::*;
use planora_math::DVec3;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_52, required_format,
};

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
            objects: vec![cube],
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
        objects: vec![body(ids[0], 1)],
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
    assert_eq!(FORMAT_VERSION, 52);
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
    v["format"] = 53.into();
    let got = decode_version(&v.to_string(), "x");
    assert!(matches!(got, Err(ProjectError::TooNew { found: 53, .. })));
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
