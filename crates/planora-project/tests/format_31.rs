//! Dateiformat 31 (Krümmung 10f, Task 4): die Listen `kruemmungen` und `minimalradien`. Nur ein
//! Dokument mit einer Krümmungskarte oder Minimalradius-Analyse wird mit Format 31 geschrieben;
//! alle anderen bleiben bytegleich im alten Format. Beide Arten teilen sich Kennungen und
//! Zähler mit den übrigen Analysen.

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

/// Gespeicherter Stand mit einer Vorgabe-Krümmungskarte als JSON, den Tests von Hand ändern.
fn one_curvature_value() -> serde_json::Value {
    let (mut d, keys) = document();
    assert_eq!(d.add_curvature(CurvatureDef::new(keys)), 1);
    value(&encode_version(&d.snapshot()).unwrap())
}

/// Gespeicherter Stand mit einer Vorgabe-Minimalradius-Analyse als JSON.
fn one_min_radius_value() -> serde_json::Value {
    let (mut d, keys) = document();
    assert_eq!(d.add_min_radius(MinRadiusDef::new(keys)), 1);
    value(&encode_version(&d.snapshot()).unwrap())
}

#[test]
fn newest_format_is_31() {
    assert_eq!(FORMAT_VERSION, 41);
}

#[test]
fn curvature_document_is_format_31() {
    let (mut d, keys) = document();
    d.add_curvature(CurvatureDef::new(keys));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 31);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 31);
    let m = &value(&text)["materialien"];
    let list = m["kruemmungen"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    // Nie als Eintrag einer anderen Liste.
    for other in ["analysen", "zebras", "querschnitte", "minimalradien"] {
        assert!(m.get(other).is_none(), "{other} written: {m}");
    }
    // Vorgaben stehen nicht in der Datei.
    let c = list[0].as_object().unwrap();
    for key in ["art", "baender", "hohe_qualitaet", "aus"] {
        assert!(
            !c.contains_key(key),
            "default curvature writes {key}: {c:?}"
        );
    }
    assert_eq!(c["skala"], 50);
    assert_eq!(c["deckkraft"], 100);
    assert_eq!(c["koerper"].as_array().unwrap().len(), 1);
}

#[test]
fn min_radius_document_is_format_31() {
    let (mut d, keys) = document();
    d.add_min_radius(MinRadiusDef::new(keys));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 31);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 31);
    let m = &value(&text)["materialien"];
    let list = m["minimalradien"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    for other in ["analysen", "zebras", "querschnitte", "kruemmungen"] {
        assert!(m.get(other).is_none(), "{other} written: {m}");
    }
    let r = list[0].as_object().unwrap();
    for key in ["scharfe_kanten", "aus"] {
        assert!(
            !r.contains_key(key),
            "default min radius writes {key}: {r:?}"
        );
    }
    assert_eq!(r["werkzeugradius"], 25.0);
    assert_eq!(r["minimalradius"], 1.0);
    assert_eq!(r["deckkraft"], 100);
}

#[test]
fn round_trip_keeps_all_fields() {
    let (mut d, keys) = document();
    let c_default = d.add_curvature(CurvatureDef::new(keys.clone()));
    let c_other = d.add_curvature(CurvatureDef::new(keys.clone()));
    let r_default = d.add_min_radius(MinRadiusDef::new(keys.clone()));
    let r_other = d.add_min_radius(MinRadiusDef::new(keys.clone()));
    let curv = CurvatureDef {
        kind: CurvatureKind::PrincipalMax,
        style: CurvatureStyle::Bands,
        scale: 7,
        upper_limit: 0.25,
        lower_limit: 0.03,
        opacity_pct: 40,
        high_quality: true,
        ..CurvatureDef::new(keys.clone())
    };
    d.edit_curvature(c_other, curv.clone());
    d.set_analysis_visible(c_other, false);
    d.rename_analysis(c_other, "Haube".into());
    let rad = MinRadiusDef {
        tool_radius_mm: 3.0,
        min_radius_mm: 0.5,
        opacity_pct: 60,
        sharp_edges: true,
        ..MinRadiusDef::new(keys.clone())
    };
    d.edit_min_radius(r_other, rad.clone());
    d.set_analysis_visible(r_other, false);
    d.rename_analysis(r_other, "Fräser".into());
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    let find = |id: u32| back.materials.analyses.iter().find(|x| x.id == id).unwrap();
    assert_eq!(find(c_other).curvature(), Some(&curv));
    assert_eq!(find(c_other).name, "Haube");
    assert!(!find(c_other).visible);
    assert_eq!(find(r_other).min_radius(), Some(&rad));
    assert_eq!(find(r_other).name, "Fräser");
    assert!(!find(r_other).visible);
    assert!(find(c_default).visible && find(r_default).visible);
    assert_eq!(find(c_default).curvature(), Some(&CurvatureDef::new(keys)));
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn mixed_kinds_keep_creation_order() {
    let (mut d, keys) = document();
    let c1 = d.add_center_of_mass(keys.clone());
    let z1 = d.add_zebra(ZebraDef::new(keys.clone()));
    let k1 = d.add_curvature(CurvatureDef::new(keys.clone()));
    let s1 = d.add_section(SectionDef::new(PlaneBase::Standard(StandardPlane::XY)));
    let m1 = d.add_min_radius(MinRadiusDef::new(keys.clone()));
    let k2 = d.add_curvature(CurvatureDef::new(keys));
    assert_eq!([c1, z1, k1, s1, m1, k2], [1, 2, 3, 4, 5, 6]);
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 31);
    let m = &value(&text)["materialien"];
    assert_eq!(m["analysen"].as_array().unwrap().len(), 1);
    assert_eq!(m["zebras"].as_array().unwrap().len(), 1);
    assert_eq!(m["kruemmungen"].as_array().unwrap().len(), 2);
    assert_eq!(m["querschnitte"].as_array().unwrap().len(), 1);
    assert_eq!(m["minimalradien"].as_array().unwrap().len(), 1);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    let kind = |a: &Analysis| {
        if a.is_center_of_mass() {
            'c'
        } else if a.section().is_some() {
            's'
        } else if a.zebra().is_some() {
            'z'
        } else if a.curvature().is_some() {
            'k'
        } else if a.min_radius().is_some() {
            'm'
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
    assert_eq!(
        order,
        [(1, 'c'), (2, 'z'), (3, 'k'), (4, 's'), (5, 'm'), (6, 'k')]
    );
    assert_eq!(back.materials.next_analysis, 7);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn format_30_text_stays_30() {
    let (mut d, keys) = document();
    d.add_zebra(ZebraDef::new(keys));
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 30);
    let m = &value(&text)["materialien"];
    assert!(m.get("kruemmungen").is_none());
    assert!(m.get("minimalradien").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(required_format(&back), 30);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn bad_values_are_rejected() {
    let curvature_cases: [(&str, serde_json::Value); 5] = [
        ("skala", 101.into()),
        ("hoechstgrenze", 0.0.into()),
        ("mindestgrenze", (-1.0).into()),
        ("deckkraft", 101.into()),
        ("hoechstgrenze", 2.0e6.into()),
    ];
    for (field, bad) in curvature_cases {
        let mut v = one_curvature_value();
        v["materialien"]["kruemmungen"][0]["name"] = "Prüfling".into();
        v["materialien"]["kruemmungen"][0][field] = bad.clone();
        let e = load_err(&v).to_string();
        assert!(e.contains("Prüfling"), "{field} = {bad}: {e}");
    }
    let radius_cases: [(&str, serde_json::Value); 4] = [
        ("werkzeugradius", 0.0.into()),
        // Minimalradius über dem Werkzeugradius (Vorgabe 25 mm).
        ("minimalradius", 30.0.into()),
        ("minimalradius", 0.0.into()),
        ("deckkraft", 101.into()),
    ];
    for (field, bad) in radius_cases {
        let mut v = one_min_radius_value();
        v["materialien"]["minimalradien"][0]["name"] = "Prüfling".into();
        v["materialien"]["minimalradien"][0][field] = bad.clone();
        let e = load_err(&v).to_string();
        assert!(e.contains("Prüfling"), "{field} = {bad}: {e}");
    }
    // Gegenprobe: Minimalradius gleich Werkzeugradius ist gültig.
    let mut v = one_min_radius_value();
    v["materialien"]["minimalradien"][0]["minimalradius"] = 25.0.into();
    assert!(decode_version(&v.to_string(), "x.json").is_ok());
}

/// Ruling F6: ein unbekannter `art`-Wert scheitert schon beim Parsen (ohne Analysenamen), lädt
/// aber nie still als Gauß.
#[test]
fn unknown_curvature_kind_is_an_error() {
    let mut v = one_curvature_value();
    v["materialien"]["kruemmungen"][0]["art"] = "sattel".into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
    // Gegenprobe: die bekannten Werte laden.
    for art in ["gauss", "minimum", "maximum"] {
        let mut v = one_curvature_value();
        v["materialien"]["kruemmungen"][0]["art"] = art.into();
        assert!(decode_version(&v.to_string(), "x.json").is_ok(), "{art}");
    }
}

#[test]
fn curvature_id_clashing_with_zebra_is_rejected() {
    let mut v = one_curvature_value();
    v["materialien"]["zebras"] = serde_json::json!([{
        "kennung": 1, "name": "Z1", "wiederholungen": 20, "deckkraft": 100
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    let mut v = one_min_radius_value();
    v["materialien"]["kruemmungen"] = serde_json::json!([{
        "kennung": 1, "name": "K1", "skala": 50,
        "hoechstgrenze": 0.1, "mindestgrenze": 0.1, "deckkraft": 100
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
}

#[test]
fn format_30_file_with_new_kinds_is_rejected() {
    let mut v = one_curvature_value();
    v["format"] = 30.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("31"), "{e}");
    assert!(e.contains("Krümmungskarten"), "{e}");
    let mut v = one_min_radius_value();
    v["format"] = 30.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("31"), "{e}");
    assert!(e.contains("Minimalradius-Analysen"), "{e}");
}
