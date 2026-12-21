//! Dateiformat 30 (Zebra-Analyse 10e, Task 3): die Liste `zebras`. Nur ein Dokument mit einer
//! Zebra-Analyse wird mit Format 30 geschrieben; alle anderen bleiben bytegleich im alten Format.
//! Zebras teilen sich Kennungen und Zähler mit Schwerpunkten und Querschnitten.

use planora_drawing::BodyKey;
use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_math::DVec3;
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

fn document() -> (Document, Vec<BodyKey>) {
    let mut d = Document::new();
    let id = d
        .add_feature(
            "Quader1",
            FeatureKind::Box {
                size: DVec3::new(40.0, 20.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let keys = vec![BodyKey {
        feature: id.0,
        index: 0,
    }];
    (d, keys)
}

/// Gespeicherter Stand mit einer Vorgabe-Zebra-Analyse als JSON, den Tests von Hand ändern.
fn one_zebra_value() -> serde_json::Value {
    let (mut d, keys) = document();
    assert_eq!(d.add_zebra(ZebraDef::new(keys)), 1);
    value(&encode_version(&d.snapshot()).unwrap())
}

#[test]
fn newest_format_is_30() {
    assert_eq!(FORMAT_VERSION, 39);
}

#[test]
fn zebra_document_is_format_30() {
    let (mut d, keys) = document();
    d.add_zebra(ZebraDef::new(keys));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 30);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 30);
    let m = &value(&text)["materialien"];
    let zebras = m["zebras"].as_array().unwrap();
    assert_eq!(zebras.len(), 1);
    // Nie als Eintrag der Schwerpunkt-Liste.
    assert!(m.get("analysen").is_none());
    // Vorgaben stehen nicht in der Datei.
    let z = zebras[0].as_object().unwrap();
    for key in ["waagerecht", "fixiert", "hohe_qualitaet", "aus"] {
        assert!(!z.contains_key(key), "default zebra writes {key}: {z:?}");
    }
    assert_eq!(z["wiederholungen"], 20);
    assert_eq!(z["deckkraft"], 100);
    assert_eq!(z["koerper"].as_array().unwrap().len(), 1);
}

#[test]
fn zebra_round_trip_keeps_all_fields() {
    let (mut d, keys) = document();
    let a = d.add_zebra(ZebraDef::new(keys.clone()));
    let b = d.add_zebra(ZebraDef::new(keys.clone()));
    let view = ZebraView::orthonormal(
        DVec3::new(120.5, -80.25, 64.0),
        DVec3::new(0.8, 0.6, 0.0),
        DVec3::new(-0.3, 0.4, 0.866),
    );
    let def = ZebraDef {
        direction: ZebraDirection::Horizontal,
        repetitions: 7,
        opacity_pct: 40,
        fixed: Some(view),
        high_quality: true,
        ..ZebraDef::new(keys)
    };
    d.edit_zebra(b, def.clone());
    d.set_analysis_visible(b, false);
    d.rename_analysis(b, "Haube".into());
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    let zb = back.materials.analyses.iter().find(|x| x.id == b).unwrap();
    assert_eq!(zb.zebra(), Some(&def));
    assert_eq!(zb.name, "Haube");
    assert!(!zb.visible);
    let za = back.materials.analyses.iter().find(|x| x.id == a).unwrap();
    assert!(za.visible);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn mixed_kinds_keep_creation_order() {
    let (mut d, keys) = document();
    let c1 = d.add_center_of_mass(keys.clone());
    let s1 = d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let z1 = d.add_zebra(ZebraDef::new(keys.clone()));
    let c2 = d.add_center_of_mass(keys.clone());
    let z2 = d.add_zebra(ZebraDef::new(keys));
    assert_eq!([c1, s1, z1, c2, z2], [1, 2, 3, 4, 5]);
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 30);
    let m = &value(&text)["materialien"];
    assert_eq!(m["analysen"].as_array().unwrap().len(), 2);
    assert_eq!(m["querschnitte"].as_array().unwrap().len(), 1);
    assert_eq!(m["zebras"].as_array().unwrap().len(), 2);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    let kind = |a: &Analysis| {
        if a.is_center_of_mass() {
            'c'
        } else if a.section().is_some() {
            's'
        } else if a.zebra().is_some() {
            'z'
        } else {
            '?'
        }
    };
    let order: Vec<(u32, char)> = back
        .materials
        .analyses
        .iter()
        .map(|a| (a.id, kind(a)))
        .collect();
    assert_eq!(order, [(1, 'c'), (2, 's'), (3, 'z'), (4, 'c'), (5, 'z')]);
    assert_eq!(back.materials.next_analysis, 6);
}

#[test]
fn format_29_text_stays_29() {
    let (mut d, _) = document();
    d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 29);
    assert!(value(&text)["materialien"].get("zebras").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(required_format(&back), 29);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn bad_zebra_values_are_rejected() {
    let fixed = serde_json::json!({
        "auge": [0.0, 0.0, 100.0],
        "rechts": [2.0, 0.0, 0.0],
        "oben": [0.0, 1.0, 0.0],
        "hinten": [0.0, 0.0, 1.0]
    });
    let cases: [(&str, serde_json::Value); 4] = [
        ("wiederholungen", 0.into()),
        ("wiederholungen", 101.into()),
        ("deckkraft", 101.into()),
        ("fixiert", fixed),
    ];
    for (field, bad) in cases {
        let mut v = one_zebra_value();
        v["materialien"]["zebras"][0]["name"] = "Prüfling".into();
        v["materialien"]["zebras"][0][field] = bad.clone();
        let e = load_err(&v).to_string();
        assert!(e.contains("Prüfling"), "{field} = {bad}: {e}");
    }
    // Gegenprobe: dieselbe Kamera mit sauberer Achse lädt.
    let mut v = one_zebra_value();
    v["materialien"]["zebras"][0]["fixiert"] = serde_json::json!({
        "auge": [0.0, 0.0, 100.0],
        "rechts": [1.0, 0.0, 0.0],
        "oben": [0.0, 1.0, 0.0],
        "hinten": [0.0, 0.0, 1.0]
    });
    assert!(decode_version(&v.to_string(), "x.json").is_ok());
}

#[test]
fn zebra_id_clashing_with_section_is_rejected() {
    let mut v = one_zebra_value();
    v["materialien"]["querschnitte"] = serde_json::json!([{
        "kennung": 1, "name": "Q1",
        "ebene": { "typ": "standard", "ebene": "xy" },
        "abstand": 0.0, "winkel": 0.0, "schraffur": true
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
}

#[test]
fn format_29_file_with_zebras_is_rejected() {
    let mut v = one_zebra_value();
    v["format"] = 29.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("30"), "{e}");
    assert!(e.contains("Zebra-Analysen"), "{e}");
}

#[test]
fn duplicate_zebra_bodies_load_once() {
    let mut v = one_zebra_value();
    let body = v["materialien"]["zebras"][0]["koerper"][0].clone();
    let other = serde_json::json!([body[0].as_u64().unwrap(), 1]);
    v["materialien"]["zebras"][0]["koerper"] =
        serde_json::json!([body.clone(), other.clone(), body, other.clone()]);
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    let def = snap.materials.analyses[0].zebra().unwrap();
    let keys: Vec<[u64; 2]> = def
        .bodies
        .iter()
        .map(|k| [k.feature, u64::from(k.index)])
        .collect();
    assert_eq!(keys, [[body_feature(&v), 0], [body_feature(&v), 1]]);
    // Wie das Dokument: Der Stand lässt sich wiederherstellen.
    assert!(Document::from_snapshot(snap, 0.05).is_ok());
}

fn body_feature(v: &serde_json::Value) -> u64 {
    v["materialien"]["zebras"][0]["koerper"][0][0]
        .as_u64()
        .unwrap()
}

#[test]
fn too_long_zebra_name_is_rejected() {
    let ok = "Z".repeat(200);
    let mut v = one_zebra_value();
    v["materialien"]["zebras"][0]["name"] = ok.as_str().into();
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    assert!(Document::from_snapshot(snap, 0.05).is_ok());
    let long = "Z".repeat(201);
    v["materialien"]["zebras"][0]["name"] = long.as_str().into();
    let e = load_err(&v).to_string();
    assert!(e.contains("Zebra-Analyse"), "{e}");
    assert!(e.contains(&long), "{e}");
}
