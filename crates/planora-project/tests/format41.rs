//! Dateiformat 41 (TP 8 Etappe 3 Task 2): Sperre („Nicht auswählbar“) und Isolierung in der
//! Sichtbarkeit. Nur ein Dokument mit einer Sperre oder einer Isolierung wird mit Format 41
//! geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_41, required_format,
};
use planora_sketch::Sketch;
use std::collections::BTreeSet;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn cube(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Box {
            size: DVec3::new(40.0, 20.0, 10.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

fn sketch(d: &mut Document, name: &str) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Sketch(SketchFeature {
            sketch: Sketch::new(Frame::WORLD, name, Tolerance::default()),
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: TextFormulas::new(),
        }),
    )
    .unwrap()
}

fn key(f: FeatureId) -> BodyKey {
    BodyKey {
        feature: f.0,
        index: 0,
    }
}

/// Zwei Quader und eine Skizze in einer Gruppe.
fn base() -> (Document, FeatureId, FeatureId, FeatureId) {
    let mut d = Document::new();
    let a = cube(&mut d, "A");
    let b = cube(&mut d, "B");
    let s = sketch(&mut d, "Skizze1");
    (d, a, b, s)
}

#[test]
fn old_file_bytes_unchanged() {
    assert_eq!(FORMAT_VERSION, 41);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_41(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) <= 40, "{name}");
        assert!(!back.contains("gesperrt"), "{name}");
        assert!(!back.contains("isolierung"), "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn locked_needs_41_and_round_trips() {
    let (mut d, a, _, s) = base();
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(a));
    v.locked.features.insert(s);
    d.set_visibility(v);
    let snap = d.snapshot();
    assert!(needs_format_41(&snap));
    assert_eq!(required_format(&snap), 41);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 41);
    let v = value(&text);
    let g = &v["sichtbarkeit"]["gesperrt"];
    assert_eq!(g["koerper"], serde_json::json!([[a.0, 0]]));
    assert_eq!(g["features"], serde_json::json!([s.0]));
    assert!(v["sichtbarkeit"].get("isolierung").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.visibility, snap.visibility);
    assert_eq!(encode_version(&back).unwrap(), text);
    // Nur ein gesperrter Körper (ohne Features): das Feld `features` fehlt.
    let (mut d, a, _, _) = base();
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(a));
    d.set_visibility(v);
    let text = encode_version(&d.snapshot()).unwrap();
    assert!(
        value(&text)["sichtbarkeit"]["gesperrt"]
            .get("features")
            .is_none()
    );
}

#[test]
fn isolation_round_trips() {
    let (mut d, a, b, s) = base();
    let g = d.create_sketch_group(&[GroupItem::Sketch(s)]).unwrap();
    let mut v = d.visibility().clone();
    // Ein eigenes Auge daneben: bleibt unberührt erhalten.
    v.bodies.insert(key(a));
    v.isolation = Some(Isolation {
        isolated: BTreeSet::from([key(a)]),
        hidden_bodies: BTreeSet::from([key(b)]),
        hidden_features: BTreeSet::from([s]),
        hidden_groups: BTreeSet::from([g]),
        hidden_origin: [false, true, false],
    });
    d.set_visibility(v);
    let snap = d.snapshot();
    assert!(needs_format_41(&snap));
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 41);
    let i = &value(&text)["sichtbarkeit"]["isolierung"];
    assert_eq!(i["isoliert"], serde_json::json!([[a.0, 0]]));
    assert_eq!(i["koerper"], serde_json::json!([[b.0, 0]]));
    assert_eq!(i["features"], serde_json::json!([s.0]));
    assert_eq!(i["gruppen"], serde_json::json!([g.0]));
    assert_eq!(i["grundebenen"], serde_json::json!(["xz"]));
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.visibility, snap.visibility);
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.05).unwrap();
    assert_eq!(loaded.visibility(), d.visibility());

    // Eine Datei mit Sperre oder Isolierung, aber älterer Formatnummer, ist beschädigt.
    let mut v = value(&text);
    v["format"] = 40.into();
    let e = decode_version(&v.to_string(), "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::Corrupt { .. }), "{e:?}");
    // Eine Datei aus der Zukunft meldet „zu neu“.
    v["format"] = 42.into();
    let e = decode_version(&v.to_string(), "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::TooNew { found: 42, .. }), "{e:?}");
    // Eine Isolierung ohne isolierten Körper gibt es nicht: Sie wird beim Lesen verworfen.
    let mut v = value(&text);
    v["sichtbarkeit"]["isolierung"]["isoliert"] = serde_json::json!([]);
    let back = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(back.visibility.isolation, None);
}

#[test]
fn empty_layers_fall_back() {
    // Ohne Augen: Die Sichtbarkeit fehlt ganz in der Datei.
    let (mut d, a, _, _) = base();
    let old = encode_version(&d.snapshot()).unwrap();
    let old_format = format_of(&old);
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(a));
    d.set_visibility(v);
    assert_eq!(format_of(&encode_version(&d.snapshot()).unwrap()), 41);
    let mut v = d.visibility().clone();
    v.locked.bodies.clear();
    d.set_visibility(v);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), old_format);
    assert_eq!(text, old);

    // Mit einem eigenen Auge: Format 16 bleibt, die Datei ist bytegleich.
    let (mut d, a, b, _) = base();
    let mut v = d.visibility().clone();
    v.bodies.insert(key(b));
    d.set_visibility(v);
    let old = encode_version(&d.snapshot()).unwrap();
    let old_format = format_of(&old);
    assert!(old_format < 41);
    let mut v = d.visibility().clone();
    v.isolation = Some(Isolation {
        isolated: BTreeSet::from([key(a)]),
        hidden_bodies: BTreeSet::new(),
        hidden_features: BTreeSet::new(),
        hidden_groups: BTreeSet::new(),
        hidden_origin: [false; 3],
    });
    d.set_visibility(v);
    assert_eq!(format_of(&encode_version(&d.snapshot()).unwrap()), 41);
    let mut v = d.visibility().clone();
    v.isolation = None;
    d.set_visibility(v);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), old_format);
    assert_eq!(text, old);
}
