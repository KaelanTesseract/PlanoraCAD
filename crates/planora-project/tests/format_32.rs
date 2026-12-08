//! Dateiformat 32 (Plug-in-Schnittstelle 1.1, Task 6): das Feld `verjuengung` einer Extrusion.
//! Nur eine Extrusion mit Verjüngungswinkel ≠ 0 (oder einer Formel dafür) wird mit Format 32
//! geschrieben; alle anderen Dokumente bleiben bytegleich im alten Format.

use planora_feature::*;
use planora_math::{DVec2, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::model::Sketch;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

/// Dokument mit einem Quadrat und einer Extrusion mit Winkel `taper`.
fn document(taper: f64) -> (Document, FeatureId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let mut d = Document::new();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 5.0,
                taper,
            },
        )
        .unwrap();
    (d, e)
}

/// Die Extrusion in der Datei (JSON).
fn extrusion(v: &serde_json::Value) -> &serde_json::Value {
    v["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["art"]["typ"] == "extrusion" || f["art"].get("hoehe").is_some())
        .map(|f| &f["art"])
        .unwrap()
}

#[test]
fn newest_format_is_32() {
    assert_eq!(FORMAT_VERSION, 32);
}

#[test]
fn an_extrusion_without_taper_keeps_the_old_format_and_has_no_field() {
    let (d, _) = document(0.0);
    let snap = d.snapshot();
    assert!(required_format(&snap) < 32);
    let text = encode_version(&snap).unwrap();
    assert!(format_of(&text) < 32);
    assert!(!text.contains("verjuengung"), "{text}");
    // Rundreise bytegleich.
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn an_extrusion_with_taper_is_format_32_and_round_trips() {
    let (d, e) = document(-7.5);
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 32);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 32);
    assert_eq!(extrusion(&value(&text))["verjuengung"], -7.5);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let d2 = Document::from_snapshot(back, 0.01).unwrap();
    match &d2.feature(e).unwrap().kind {
        FeatureKind::Extrude { taper, .. } => assert_eq!(*taper, -7.5),
        k => panic!("{k:?}"),
    }
}

#[test]
fn a_formula_for_the_angle_needs_format_32_even_when_it_gives_zero() {
    let (mut d, e) = document(0.0);
    d.update_with_formulas(e, |_| {}, [(FieldKey::Verjuengung, "0".to_string())].into())
        .unwrap();
    assert_eq!(required_format(&d.snapshot()), 32);
}

#[test]
fn files_before_32_read_taper_zero() {
    let (d, e) = document(0.0);
    let text = encode_version(&d.snapshot()).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    let d2 = Document::from_snapshot(back, 0.01).unwrap();
    match &d2.feature(e).unwrap().kind {
        FeatureKind::Extrude { taper, .. } => assert_eq!(*taper, 0.0),
        k => panic!("{k:?}"),
    }
}

#[test]
fn an_old_file_with_the_new_field_is_refused() {
    let (d, _) = document(10.0);
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 31.into();
    assert!(
        matches!(load_err(&v), ProjectError::Corrupt { .. }),
        "{:?}",
        load_err(&v)
    );
}

#[test]
fn a_non_finite_angle_is_refused() {
    let (d, _) = document(10.0);
    let text = encode_version(&d.snapshot()).unwrap();
    assert!(text.contains("\"verjuengung\": 10.0"), "{text}");
    for bad in ["1e999", "null", "\"x\""] {
        let broken = text.replace("\"verjuengung\": 10.0", &format!("\"verjuengung\":{bad}"));
        assert!(decode_version(&broken, "x.json").is_err(), "{bad}");
    }
}
