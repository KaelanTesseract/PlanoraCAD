//! Dateiformat 32 (Entformung 10g, Task 3): die Listen `entformungen` und `zugaenglichkeiten`.
//! Nur ein Dokument mit einer Entformschrägen- oder Zugänglichkeitsanalyse wird mit Format 32
//! geschrieben; alle anderen bleiben bytegleich im alten Format. Beide Arten teilen sich
//! Kennungen und Zähler mit den übrigen Analysen.

use planora_drawing::BodyKey;
use planora_feature::planes::{PlaneBase, StdAxis};
use planora_feature::*;
use planora_math::DVec3;
use planora_project::{ProjectError, decode_version, encode_version, required_format};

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

fn face(origin: u64, role: &str) -> FaceRef {
    FaceRef {
        origin,
        role: role.into(),
        hint: DVec3::new(1.0, 2.0, 3.0),
    }
}

fn edge() -> EdgeRef {
    EdgeRef {
        a: face(1, "top"),
        b: face(1, "front"),
        hint: DVec3::new(0.5, 0.0, 10.0),
    }
}

fn axis_draft(keys: Vec<BodyKey>) -> DraftDef {
    DraftDef::new(
        keys,
        PullDirection {
            reference: DirectionRef::Axis(StdAxis::Z),
            flip: false,
        },
    )
}

/// Gespeicherter Stand mit einer Vorgabe-Entformschrägen-Analyse als JSON.
fn one_draft_value() -> serde_json::Value {
    let (mut d, keys) = document();
    assert_eq!(d.add_draft(axis_draft(keys)), 1);
    value(&encode_version(&d.snapshot()).unwrap())
}

/// Gespeicherter Stand mit einer Vorgabe-Zugänglichkeitsanalyse als JSON.
fn one_access_value() -> serde_json::Value {
    let (mut d, keys) = document();
    let def = AccessibilityDef::new(keys, DirectionRef::Axis(StdAxis::X));
    assert_eq!(d.add_accessibility(def), 1);
    value(&encode_version(&d.snapshot()).unwrap())
}

#[test]
fn draft_bumps_to_32() {
    let (mut d, keys) = document();
    d.add_draft(axis_draft(keys));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 32);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 32);
    let m = &value(&text)["materialien"];
    let list = m["entformungen"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    for other in ["analysen", "zebras", "kruemmungen", "zugaenglichkeiten"] {
        assert!(m.get(other).is_none(), "{other} written: {m}");
    }
    // Ausgeschaltetes steht nicht in der Datei; Winkel stehen immer da. Die Toleranzzone ist ab
    // Werk an (TP 10 Paket 3, Task 11, wie Fusion) und steht deshalb drin.
    let e = list[0].as_object().unwrap();
    for key in ["umkehren", "hohe_qualitaet", "aus"] {
        assert!(!e.contains_key(key), "default draft writes {key}: {e:?}");
    }
    assert_eq!(e["toleranz"], true);
    assert_eq!(e["richtung"], serde_json::json!({"achse": "z"}));
    assert_eq!(e["winkel_start"], -2.0);
    assert_eq!(e["winkel_stopp"], 2.0);
    assert_eq!(e["toleranz_start"], -2.5);
    assert_eq!(e["toleranz_stopp"], 2.5);
    assert_eq!(e["deckkraft"], 100);
    assert_eq!(e["koerper"].as_array().unwrap().len(), 1);
}

#[test]
fn access_bumps_to_32() {
    let (mut d, keys) = document();
    d.add_accessibility(AccessibilityDef::new(keys, DirectionRef::Axis(StdAxis::X)));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 32);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 32);
    let m = &value(&text)["materialien"];
    let list = m["zugaenglichkeiten"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    for other in ["analysen", "zebras", "kruemmungen", "entformungen"] {
        assert!(m.get(other).is_none(), "{other} written: {m}");
    }
    let z = list[0].as_object().unwrap();
    assert!(!z.contains_key("aus"));
    assert_eq!(z["richtung"], serde_json::json!({"achse": "x"}));
    assert_eq!(z["seiten"], "eins");
    assert_eq!(z["deckkraft"], 100);
}

/// Ohne Entformschräge oder Zugänglichkeit bleibt die Datei im alten Format, bytegleich.
#[test]
fn format_31_file_writes_byte_identical() {
    let (mut d, keys) = document();
    d.add_curvature(CurvatureDef::new(keys.clone()));
    d.add_min_radius(MinRadiusDef::new(keys));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 31);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 31);
    let m = &value(&text)["materialien"];
    assert!(m.get("entformungen").is_none() && m.get("zugaenglichkeiten").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    // Ein Dokument ganz ohne Analysen auch.
    let (d, _) = document();
    let text = encode_version(&d.snapshot()).unwrap();
    assert!(format_of(&text) < 32);
}

#[test]
fn format_32_roundtrip_all_direction_kinds() {
    let (mut d, keys) = document();
    let refs = [
        DirectionRef::Axis(StdAxis::X),
        DirectionRef::Axis(StdAxis::Y),
        DirectionRef::Axis(StdAxis::Z),
        DirectionRef::Plane(PlaneBase::Standard(StandardPlane::XZ)),
        DirectionRef::Plane(PlaneBase::Face(face(2, "side"))),
        DirectionRef::Plane(PlaneBase::Plane(FeatureId(7))),
        DirectionRef::Edge(edge()),
        DirectionRef::Face(face(3, "bottom")),
    ];
    let mut ids = Vec::new();
    for (n, r) in refs.iter().enumerate() {
        let def = DraftDef {
            direction: PullDirection {
                reference: r.clone(),
                flip: n % 2 == 1,
            },
            angle_neg: -1.5,
            angle_pos: 4.25,
            tolerance: n % 3 == 0,
            tolerance_neg: -6.0,
            tolerance_pos: 8.5,
            opacity_pct: 30 + n as u32,
            high_quality: n % 2 == 0,
            ..axis_draft(keys.clone())
        };
        ids.push(d.add_draft(def.clone()));
        let sides = [AccessSides::One, AccessSides::Flipped, AccessSides::Both][n % 3];
        let acc = AccessibilityDef {
            sides,
            opacity_pct: 10 + n as u32,
            ..AccessibilityDef::new(keys.clone(), r.clone())
        };
        ids.push(d.add_accessibility(acc));
    }
    d.set_analysis_visible(ids[2], false);
    d.set_analysis_visible(ids[3], false);
    d.rename_analysis(ids[3], "Haube".into());
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
    assert_eq!(back.materials.analyses.len(), 16);
    // Gemischte Reihenfolge bleibt nach Kennung.
    let order: Vec<u32> = back.materials.analyses.iter().map(|a| a.id).collect();
    assert_eq!(order, (1..=16).collect::<Vec<u32>>());
    assert!(!back.materials.analyses[2].visible);
    assert!(!back.materials.analyses[3].visible);
    assert!(back.materials.analyses[4].visible);
    assert_eq!(back.materials.analyses[3].name, "Haube");
    assert_eq!(back.materials.next_analysis, 17);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn bad_draft_angles_are_corrupt() {
    let cases: [(&str, serde_json::Value); 8] = [
        ("winkel_start", 1.0.into()),
        ("winkel_start", (-91.0).into()),
        ("winkel_stopp", (-1.0).into()),
        ("winkel_stopp", 91.0.into()),
        // Toleranz muss außerhalb der Winkel liegen (Vorgabe ±2°).
        ("toleranz_start", (-1.0).into()),
        ("toleranz_stopp", 1.0.into()),
        ("toleranz_stopp", 91.0.into()),
        ("deckkraft", 101.into()),
    ];
    for (field, bad) in cases {
        let mut v = one_draft_value();
        v["materialien"]["entformungen"][0]["name"] = "Prüfling".into();
        v["materialien"]["entformungen"][0][field] = bad.clone();
        let e = load_err(&v).to_string();
        assert!(e.contains("Prüfling"), "{field} = {bad}: {e}");
    }
    let mut v = one_access_value();
    v["materialien"]["zugaenglichkeiten"][0]["name"] = "Prüfling".into();
    v["materialien"]["zugaenglichkeiten"][0]["deckkraft"] = 101.into();
    assert!(load_err(&v).to_string().contains("Prüfling"));
    // Gegenprobe: Grenzwerte sind gültig.
    let mut v = one_draft_value();
    v["materialien"]["entformungen"][0]["winkel_start"] = (-90.0).into();
    v["materialien"]["entformungen"][0]["toleranz_start"] = (-90.0).into();
    v["materialien"]["entformungen"][0]["winkel_stopp"] = 90.0.into();
    v["materialien"]["entformungen"][0]["toleranz_stopp"] = 90.0.into();
    assert!(decode_version(&v.to_string(), "x.json").is_ok());
}

#[test]
fn unknown_direction_or_sides_is_an_error() {
    let mut v = one_draft_value();
    v["materialien"]["entformungen"][0]["richtung"] = serde_json::json!({"achse": "w"});
    assert!(decode_version(&v.to_string(), "x.json").is_err());
    let mut v = one_draft_value();
    v["materialien"]["entformungen"][0]["richtung"] = serde_json::json!({"kugel": 1});
    assert!(decode_version(&v.to_string(), "x.json").is_err());
    let mut v = one_access_value();
    v["materialien"]["zugaenglichkeiten"][0]["seiten"] = "alle".into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
    for s in ["eins", "umgekehrt", "beide"] {
        let mut v = one_access_value();
        v["materialien"]["zugaenglichkeiten"][0]["seiten"] = s.into();
        assert!(decode_version(&v.to_string(), "x.json").is_ok(), "{s}");
    }
}

#[test]
fn duplicate_ids_across_lists_rejected() {
    let mut v = one_draft_value();
    v["materialien"]["zugaenglichkeiten"] = serde_json::json!([{
        "kennung": 1, "name": "Z1", "richtung": {"achse": "x"},
        "seiten": "eins", "deckkraft": 100
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    let mut v = one_access_value();
    v["materialien"]["kruemmungen"] = serde_json::json!([{
        "kennung": 1, "name": "K1", "skala": 50,
        "hoechstgrenze": 0.1, "mindestgrenze": 0.1, "deckkraft": 100
    }]);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
    let mut v = one_draft_value();
    let first = v["materialien"]["entformungen"][0].clone();
    v["materialien"]["entformungen"]
        .as_array_mut()
        .unwrap()
        .push(first);
    assert!(load_err(&v).to_string().contains("ungültige Kennung"));
}

#[test]
fn too_many_analyses_counts_new_lists() {
    let max = 10_000;
    let draft = one_draft_value()["materialien"]["entformungen"][0].clone();
    let access = one_access_value()["materialien"]["zugaenglichkeiten"][0].clone();
    let mut v = one_draft_value();
    let with_ids = |item: &serde_json::Value, from: u64, n: usize| -> Vec<serde_json::Value> {
        (0..n)
            .map(|i| {
                let mut x = item.clone();
                x["kennung"] = (from + i as u64).into();
                x
            })
            .collect()
    };
    // Jede Liste für sich unter der Grenze, zusammen darüber.
    v["materialien"]["entformungen"] = with_ids(&draft, 1, max / 2 + 1).into();
    v["materialien"]["zugaenglichkeiten"] = with_ids(&access, 20_000, max / 2).into();
    let e = load_err(&v).to_string();
    assert!(
        e.contains("Schwerpunkt-Analysen") && e.contains("zu viele"),
        "count must fail first: {e}"
    );
    // Eine einzelne Liste über der Grenze nennt ihre Bezeichnung.
    let mut v = one_draft_value();
    v["materialien"]["zugaenglichkeiten"] = with_ids(&access, 1, max + 1).into();
    v["materialien"]["entformungen"] = serde_json::json!([]);
    let e = load_err(&v).to_string();
    assert!(
        e.contains("Zugänglichkeitsanalysen") && e.contains("zu viele"),
        "{e}"
    );
}

#[test]
fn toleranz_off_keeps_values() {
    let (mut d, keys) = document();
    let def = DraftDef {
        tolerance: false,
        tolerance_neg: -7.5,
        tolerance_pos: 12.0,
        ..axis_draft(keys)
    };
    let id = d.add_draft(def.clone());
    let text = encode_version(&d.snapshot()).unwrap();
    let e = &value(&text)["materialien"]["entformungen"][0];
    assert!(e.get("toleranz").is_none());
    assert_eq!(e["toleranz_start"], -7.5);
    assert_eq!(e["toleranz_stopp"], 12.0);
    let back = decode_version(&text, "x.json").unwrap();
    let got = back
        .materials
        .analyses
        .iter()
        .find(|a| a.id == id)
        .and_then(|a| a.draft())
        .unwrap();
    assert!(!got.tolerance);
    assert_eq!(got.tolerance_neg, -7.5);
    assert_eq!(got.tolerance_pos, 12.0);
}

#[test]
fn format_31_file_with_new_kinds_is_rejected() {
    let mut v = one_draft_value();
    v["format"] = 31.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("32"), "{e}");
    assert!(e.contains("Entformschrägen-Analysen"), "{e}");
    let mut v = one_access_value();
    v["format"] = 31.into();
    let e = load_err(&v).to_string();
    assert!(e.contains("32"), "{e}");
    assert!(e.contains("Zugänglichkeitsanalysen"), "{e}");
}

// TP 10 Paket 3 Task 11: Die Vorgaben der Toleranz sind jetzt wie Fusion (Versatz 0,5°, an);
// eine ältere Datei mit Winkel 20° und Toleranz 3° darüber (Schalter aus) lädt unverändert und
// schreibt sich bytegleich wieder.
#[test]
fn old_wide_draft_loads_and_saves_unchanged() {
    let mut v = one_draft_value();
    let e = &mut v["materialien"]["entformungen"][0];
    e["winkel_stopp"] = 20.0.into();
    e["toleranz_stopp"] = 23.0.into();
    e["toleranz_start"] = (-5.0).into();
    e.as_object_mut().unwrap().remove("toleranz");
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    let got = snap.materials.analyses[0].draft().unwrap().clone();
    assert_eq!((got.angle_neg, got.angle_pos), (-2.0, 20.0));
    assert_eq!((got.tolerance_neg, got.tolerance_pos), (-5.0, 23.0));
    assert!(!got.tolerance, "a stored switch stays as it was");
    let text = encode_version(&snap).unwrap();
    assert_eq!(
        format_of(&text),
        v["format"].as_u64().unwrap(),
        "format unchanged"
    );
    let again = encode_version(&decode_version(&text, "x.json").unwrap()).unwrap();
    assert_eq!(again, text);
}
