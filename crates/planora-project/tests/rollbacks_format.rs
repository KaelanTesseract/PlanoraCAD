//! Dateiformat 11: Rückrollstellen je Körper gab es nur in Format 11 und gibt es nicht mehr. Eine
//! solche Datei wird gelesen, die Stellen werden gezählt und verworfen; geschrieben wird ohne das
//! Feld und mit der Nummer, die der übrige Inhalt braucht. Dateien ohne Stellen bleiben Byte für
//! Byte wie bisher.

use planora_feature::*;
use planora_kernel::BoolOp;
use planora_math::DVec3;
use planora_project::{ProjectError, decode_version, encode_version, required_format};
use serde_json::{Value, json};

// ---- Bausteine ----------------------------------------------------------------------------

fn body(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn moved(d: &mut Document, name: &str, of: FeatureId, delta: DVec3) -> FeatureId {
    d.add_feature(
        name,
        FeatureKind::Move {
            body: body(of),
            delta,
        },
    )
    .unwrap()
}

/// Quader, Verschieben, Zylinder, Verschieben, Vereinigen. Liefert `[a, ma, b, mb, u]`.
fn union_model() -> (Document, [FeatureId; 5]) {
    let mut d = Document::new();
    let a = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::splat(4.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let ma = moved(&mut d, "Verschieben 1", a, DVec3::new(1.0, 0.0, 0.0));
    let b = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 1.0,
                height: 6.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let mb = moved(&mut d, "Verschieben 2", b, DVec3::new(0.0, 1.0, 0.0));
    let u = d
        .add_feature(
            "Vereinigen 1",
            FeatureKind::Boolean {
                target: body(ma),
                tool: body(mb),
                op: BoolOp::Union,
            },
        )
        .unwrap();
    (d, [a, ma, b, mb, u])
}

fn bad(text: &str) -> ProjectError {
    decode_version(text, "x.json").unwrap_err()
}

fn edited(text: &str, f: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).unwrap();
    f(&mut v);
    serde_json::to_string_pretty(&v).unwrap()
}

fn fixture(sub: &str, name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(sub)
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

// ---- Tests --------------------------------------------------------------------------------

#[test]
fn file_without_rollbacks_is_byte_identical_to_format_10() {
    // Eingefrorene Format-10-Datei: lesen, bauen, schreiben → dieselben Bytes, weiter Format 10.
    let text = fixture("step_fixtures", "format10_step.json");
    let s = decode_version(&text, "format10_step.json").unwrap();
    assert_eq!(s.dropped_rollbacks, 0);
    assert_eq!(required_format(&s), 10);
    let d = Document::from_snapshot(s, 0.05).unwrap();
    let again = encode_version(&d.snapshot()).unwrap();
    assert_eq!(again.replace("\r\n", "\n"), text.replace("\r\n", "\n"));
    assert!(!again.contains("rueckrollstellen"));

    // Alle älteren eingefrorenen Dateien: kein neues Feld, Format unverändert.
    for (sub, name) in [
        ("data", "format1.json"),
        ("data", "format1_voll.json"),
        ("data", "format2.json"),
        ("data", "format3.json"),
        ("fixtures", "format7_parts.json"),
    ] {
        let text = fixture(sub, name);
        let s = decode_version(&text, name).unwrap();
        assert!(required_format(&s) < 11, "{name}");
        let again = encode_version(&s).unwrap();
        assert!(!again.contains("rueckrollstellen"), "{name}");
        assert_eq!(
            again.replace("\r\n", "\n"),
            text.replace("\r\n", "\n"),
            "{name}"
        );
    }

    // Ein Dokument ohne Stellen schreibt die Formatnummer wie vorher (hier 1).
    let (d, _) = union_model();
    assert_eq!(required_format(&d.snapshot()), 1);
}

/// Format-11-Datei mit zwei Rückrollstellen (Schritte 1 und 3), Marker 4 von 5 Schritten. Mit dem
/// alten Programm erzeugt, bevor es die Stellen nicht mehr gab.
const MARKER_IN_DER_DATEI: usize = 4;

fn format_11() -> String {
    fixture("fixtures_format11", "format11_zwei_stellen.json")
}

#[test]
fn format_11_wird_gelesen_gezaehlt_und_ohne_feld_geschrieben() {
    let text = format_11();
    assert!(text.contains("\"format\": 11") && text.contains("\"rueckrollstellen\""));
    let snap = decode_version(&text, "x.json").unwrap();
    assert_eq!(snap.dropped_rollbacks, 2);
    assert_eq!(snap.marker, MARKER_IN_DER_DATEI); // Marker bleibt, wo er war
    let bytes = encode_version(&snap).unwrap();
    assert!(!bytes.contains("rueckrollstellen"));
    // Nur Rückrollstellen als 11er-Merkmal: die Nummer des übrigen Inhalts.
    assert_eq!(required_format(&snap), 1);
    assert!(
        bytes.contains("\"format\": 1,")
            || bytes.contains(
                "\"format\": 1
"
            )
    );
    // Gelesen und wieder gelesen: nichts mehr zu zählen, derselbe Inhalt.
    let again = decode_version(&bytes, "x.json").unwrap();
    assert_eq!(again.dropped_rollbacks, 0);
    assert_eq!(encode_version(&again).unwrap(), bytes);

    // Alle Körper sind ganz berechnet.
    let d = Document::from_snapshot(snap, 0.05).unwrap();
    assert!(
        d.features()
            .iter()
            .take(4)
            .all(|f| f.status == FeatureStatus::Ok)
    );
    assert_eq!(d.marker(), MARKER_IN_DER_DATEI);
}

#[test]
fn format_11_mit_unbekannter_stelle_laedt_und_zaehlt() {
    let t = edited(&format_11(), |v| v["rueckrollstellen"] = json!([999]));
    let snap = decode_version(&t, "x.json").unwrap();
    assert_eq!(snap.dropped_rollbacks, 1);
    assert!(Document::from_snapshot(snap, 0.05).is_ok());
    // Doppelt oder zwei Stellen in einer Kette: wird nicht mehr geprüft, nur gezählt.
    let t = edited(&format_11(), |v| v["rueckrollstellen"] = json!([1, 1, 2]));
    assert_eq!(decode_version(&t, "x.json").unwrap().dropped_rollbacks, 3);
}

#[test]
fn format_11_mit_leerer_oder_fehlender_liste_zaehlt_nichts() {
    let empty = edited(&format_11(), |v| v["rueckrollstellen"] = json!([]));
    assert_eq!(
        decode_version(&empty, "x.json").unwrap().dropped_rollbacks,
        0
    );
    let absent = edited(&format_11(), |v| {
        v.as_object_mut().unwrap().remove("rueckrollstellen");
    });
    assert_eq!(
        decode_version(&absent, "x.json").unwrap().dropped_rollbacks,
        0
    );
}

#[test]
fn rueckrollstellen_vor_format_11_bleiben_fehler() {
    let text = format_11();
    // Keine Liste von Zahlen: beschädigt.
    let t = edited(&text, |v| v["rueckrollstellen"] = json!("ganz anders"));
    assert!(matches!(bad(&t), ProjectError::Corrupt { .. }));
    // Stellen in einer Datei mit Format 10: beschädigt, mit der Meldung zur Formatnummer.
    let t = text.replacen("\"format\": 11", "\"format\": 10", 1);
    let e = bad(&t);
    assert!(matches!(e, ProjectError::Corrupt { .. }), "{e:?}");
    let m = e.to_string();
    assert!(
        m.contains("Rückrollstellen gibt es erst ab Dateiformat 11"),
        "{m}"
    );
    // Zu viele Stellen: Grenze (`proj-l-rollbacks`).
    let t = edited(&text, |v| {
        v["rueckrollstellen"] = Value::Array((0..2_000_000u64).map(Value::from).collect());
    });
    let e = bad(&t);
    assert!(matches!(e, ProjectError::Corrupt { .. }), "{e:?}");
}

#[test]
fn older_program_limit() {
    let text = format_11();
    let e = bad(&text.replacen("\"format\": 11", "\"format\": 29", 1));
    assert!(matches!(e, ProjectError::TooNew { found: 29, .. }), "{e:?}");
    let e = bad("{\"format\": 29, \"rueckrollstellen\": \"ganz anders\"}");
    assert!(matches!(e, ProjectError::TooNew { found: 29, .. }), "{e:?}");
    // Format 11 selbst ist nicht zu neu.
    assert!(decode_version(&text, "x.json").is_ok());
}
