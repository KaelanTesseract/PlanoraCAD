//! Dateiformat 43 (TP 8 Etappe 3 Task 2): Sperre („Nicht auswählbar“) und Isolierung in der
//! Sichtbarkeit. Nur ein Dokument mit einer Sperre oder einer Isolierung wird mit Format 43
//! geschrieben; alle anderen bleiben bytegleich im alten Format (auch Format 41 mit einem
//! Benutzerkoordinatensystem, TP 7 Etappe 3, und Format 42 mit einer Achse als Quelle, TP 7
//! Nachtrag Achsstrecken).

use planora_drawing::BodyKey;
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_43, required_format,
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
    assert_eq!(FORMAT_VERSION, 54);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_43(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) <= 42, "{name}");
        assert!(!back.contains("gesperrt"), "{name}");
        assert!(!back.contains("isolierung"), "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn locked_needs_43_and_round_trips() {
    let (mut d, a, _, s) = base();
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(key(a));
    v.locked.features.insert(s);
    d.set_visibility(v);
    let snap = d.snapshot();
    assert!(needs_format_43(&snap));
    assert_eq!(required_format(&snap), 43);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 43);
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
        hidden_origin_parts: [false; 4],
    });
    d.set_visibility(v);
    let snap = d.snapshot();
    assert!(needs_format_43(&snap));
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 43);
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
    v["format"] = 42.into();
    let e = decode_version(&v.to_string(), "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::Corrupt { .. }), "{e:?}");
    // Eine Datei aus der Zukunft meldet „zu neu“.
    v["format"] = 55.into();
    let e = decode_version(&v.to_string(), "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::TooNew { found: 55, .. }), "{e:?}");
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
    assert_eq!(format_of(&encode_version(&d.snapshot()).unwrap()), 43);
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
    assert!(old_format < 43);
    let mut v = d.visibility().clone();
    v.isolation = Some(Isolation {
        isolated: BTreeSet::from([key(a)]),
        hidden_bodies: BTreeSet::new(),
        hidden_features: BTreeSet::new(),
        hidden_groups: BTreeSet::new(),
        hidden_origin: [false; 3],
        hidden_origin_parts: [false; 4],
    });
    d.set_visibility(v);
    assert_eq!(format_of(&encode_version(&d.snapshot()).unwrap()), 43);
    let mut v = d.visibility().clone();
    v.isolation = None;
    d.set_visibility(v);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), old_format);
    assert_eq!(text, old);
}

/// [`base`] mit einem Benutzerkoordinatensystem am Ursprung (Format 41, TP 7 Etappe 3).
fn with_ucs() -> (Document, FeatureId, FeatureId) {
    let (mut d, a, _, _) = base();
    let u = d
        .add_feature(
            "BKS 1",
            FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(planes::PointRef::Origin))),
        )
        .unwrap();
    (d, a, u)
}

#[test]
fn ucs_alone_stays_41_and_a_lock_moves_it_to_43() {
    // Nur ein BKS (mit eingeblendetem Kind): Format 41, ohne Sperre und Isolierung.
    let (mut d, a, u) = with_ucs();
    let mut v = d.visibility().clone();
    v.ucs_parts.insert((u, UcsPart::Origin));
    d.set_visibility(v);
    let snap = d.snapshot();
    assert!(!needs_format_43(&snap));
    assert_eq!(required_format(&snap), 41);
    let old = encode_version(&snap).unwrap();
    assert_eq!(format_of(&old), 41);
    assert!(!old.contains("gesperrt") && !old.contains("isolierung"));
    let back = decode_version(&old, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), old);

    // BKS gesperrt und ein Körper isoliert: Format 43, BKS und Kind bleiben erhalten.
    let mut v = d.visibility().clone();
    v.locked.features.insert(u);
    v.isolation = Some(Isolation {
        isolated: BTreeSet::from([key(a)]),
        hidden_bodies: BTreeSet::new(),
        hidden_features: BTreeSet::from([u]),
        hidden_groups: BTreeSet::new(),
        hidden_origin: [false; 3],
        hidden_origin_parts: [false; 4],
    });
    d.set_visibility(v);
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 43);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 43);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.visibility, snap.visibility);
    assert!(back.visibility.locked.features.contains(&u));
    assert!(back.visibility.ucs_parts.contains(&(u, UcsPart::Origin)));
    assert_eq!(encode_version(&back).unwrap(), text);

    // Entsperrt und Isolierung aufgehoben: wieder Format 41, bytegleich wie vorher.
    let mut v = d.visibility().clone();
    v.locked.features.clear();
    v.isolation = None;
    d.set_visibility(v);
    assert_eq!(encode_version(&d.snapshot()).unwrap(), old);
}

#[test]
fn an_empty_isolation_is_never_written() {
    // Ein Stand mit einer Isolierung ohne isolierten Körper (am Dokument vorbei): weder
    // Format 43 noch ein leeres `isolierung` oder `gesperrt` in der Datei.
    let (d, _, _, _) = base();
    let old = encode_version(&d.snapshot()).unwrap();
    let mut snap = d.snapshot();
    snap.visibility.isolation = Some(Isolation {
        isolated: BTreeSet::new(),
        hidden_bodies: BTreeSet::new(),
        hidden_features: BTreeSet::new(),
        hidden_groups: BTreeSet::new(),
        hidden_origin: [false; 3],
        hidden_origin_parts: [false; 4],
    });
    assert!(!needs_format_43(&snap));
    let text = encode_version(&snap).unwrap();
    assert_eq!(text, old);
    assert!(!text.contains("isolierung") && !text.contains("gesperrt"));
}

/// [`base`] mit einer Konstruktionsachse (Grundebenen XY und YZ) und einer Skizze, die sie
/// einzieht: Achse als Quelle, Format 42 (TP 7 Nachtrag Achsstrecken).
fn with_included_axis() -> (Document, FeatureId, FeatureId) {
    use planora_feature::axes::{AxisDef, AxisFeature};
    use planora_feature::planes::PlaneBase;
    use planora_sketch::helpers::Included;
    let (mut d, a, _, _) = base();
    let axis = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPlanes(
                    PlaneBase::Standard(StandardPlane::XY),
                    PlaneBase::Standard(StandardPlane::YZ),
                ),
            }),
        )
        .unwrap();
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze 2", Tolerance::default());
    let ids = sketch
        .add_included(&Included::Line(
            DVec3::new(-5.0, 0.0, 0.0),
            DVec3::new(5.0, 0.0, 0.0),
        ))
        .unwrap();
    let s = d
        .add_feature(
            "Skizze 2",
            FeatureKind::Sketch(SketchFeature {
                sketch,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![EdgeCopy {
                    target: CopyTarget::Curve(ids.curves[0]),
                    source: CopySource::Include(IncludeRef::ConstructionAxis(axis)),
                    piece: 0,
                    of: 1,
                }],
                formulas: Default::default(),
                text_formulas: TextFormulas::new(),
            }),
        )
        .unwrap();
    assert_eq!(d.feature(s).unwrap().status, FeatureStatus::Ok);
    (d, a, s)
}

#[test]
fn axis_alone_stays_42_and_a_lock_moves_it_to_43() {
    // Ein BKS allein: 41 (oben). Eine Achse als Quelle ohne Sperre und Isolierung: 42.
    let (mut d, a, s) = with_included_axis();
    let snap = d.snapshot();
    assert!(!needs_format_43(&snap));
    assert_eq!(required_format(&snap), 42);
    let old = encode_version(&snap).unwrap();
    assert_eq!(format_of(&old), 42);
    assert!(!old.contains("gesperrt") && !old.contains("isolierung"));
    let back = decode_version(&old, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), old);

    // Skizze gesperrt und ein Körper isoliert: Format 43, die Achse als Quelle bleibt erhalten.
    let mut v = d.visibility().clone();
    v.locked.features.insert(s);
    v.isolation = Some(Isolation {
        isolated: BTreeSet::from([key(a)]),
        hidden_bodies: BTreeSet::new(),
        hidden_features: BTreeSet::from([s]),
        hidden_groups: BTreeSet::new(),
        hidden_origin: [false; 3],
        hidden_origin_parts: [false; 4],
    });
    d.set_visibility(v);
    let snap = d.snapshot();
    assert!(needs_format_43(&snap));
    assert_eq!(required_format(&snap), 43);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 43);
    assert!(text.contains("\"konstruktionsachse\""), "{text}");
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.visibility, snap.visibility);
    let copies = |snap: &Snapshot| {
        let f = snap.features.iter().find(|f| f.id == s).unwrap();
        let FeatureKind::Sketch(sf) = &f.kind else {
            panic!("keine Skizze")
        };
        sf.copies.clone()
    };
    assert_eq!(copies(&back), copies(&snap));
    assert_eq!(encode_version(&back).unwrap(), text);
    // Mit der Formatnummer der Achsen (42) ist die Sperre beschädigt.
    let mut v = value(&text);
    v["format"] = 42.into();
    let e = decode_version(&v.to_string(), "x.json").unwrap_err();
    assert!(matches!(e, ProjectError::Corrupt { .. }), "{e:?}");

    // Entsperrt und Isolierung aufgehoben: wieder Format 42, bytegleich wie vorher.
    let mut v = d.visibility().clone();
    v.locked.features.clear();
    v.isolation = None;
    d.set_visibility(v);
    let again = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&again), 42);
    assert_eq!(again, old);
}
