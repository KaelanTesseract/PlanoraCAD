//! Dateiformat 46 (TP 13 Etappe 1): Schritt „Schale“. Nur ein Dokument mit einer Schale wird mit
//! Format 46 geschrieben, alle anderen bleiben bytegleich im alten Format. Die Nummern 44 und 45
//! gehören TP 9 und TP 11.

use planora_feature::*;
use planora_math::{DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_46, required_format,
};

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn cube(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::splat(20.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    BodyRef {
        feature: d.add_feature(name, kind).unwrap(),
        index: 0,
    }
}

fn top(d: &Document, body: BodyRef) -> FaceRef {
    let s = d.body(body).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (id, _) = s.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Zwei Würfel, einer oben offen, in einer Schale mit den Werten `edit`.
fn with_shell(edit: impl FnOnce(&mut ShellSpec)) -> (Document, FeatureId) {
    let mut d = Document::new();
    let (a, b) = (cube(&mut d, "A", 0.0), cube(&mut d, "B", 50.0));
    let mut spec = ShellSpec {
        targets: vec![
            ShellTarget {
                body: a,
                faces: vec![],
            },
            ShellTarget {
                body: b,
                faces: vec![top(&d, b)],
            },
        ],
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: 2.0,
        outside: 0.0,
    };
    edit(&mut spec);
    let f = d.add_feature("Schale 1", FeatureKind::Shell(spec)).unwrap();
    (d, f)
}

#[test]
fn round_trip_keeps_every_field() {
    let kinds = [ShellKind::Sharp, ShellKind::Rounded];
    let directions = [
        ShellDirection::Inside,
        ShellDirection::Outside,
        ShellDirection::Both,
    ];
    for kind in kinds {
        for direction in directions {
            let (d, _) = with_shell(|s| {
                (s.kind, s.direction) = (kind, direction);
                (s.inside, s.outside) = (1.5, 0.75);
                s.tangent_chain = kind == ShellKind::Sharp;
            });
            let snap = d.snapshot();
            assert!(needs_format_46(&snap));
            assert_eq!(required_format(&snap), 46);
            let text = encode_version(&snap).unwrap();
            assert_eq!(value(&text)["format"], 46);
            let back = decode_version(&text, "x.json").unwrap();
            assert_eq!(back.features[2].kind, snap.features[2].kind);
            assert_eq!(encode_version(&back).unwrap(), text);
        }
    }
}

/// Auch die Formel der Dicke und die Kennung eines Bezugs auf ein Ergebnis bleiben erhalten.
#[test]
fn formula_and_later_reference_survive() {
    let (mut d, f) = with_shell(|_| {});
    let body = BodyRef {
        feature: f,
        index: 1,
    };
    let delta = DVec3::new(0.0, 0.0, 5.0);
    d.add_feature("Verschieben 1", FeatureKind::Move { body, delta })
        .unwrap();
    let mut snap = d.snapshot();
    snap.features[2]
        .formulas
        .insert(FieldKey::InnereDicke, "1 + 1".into());
    assert_eq!(snap.features[3].body_keys.len(), 1);
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features[2].formulas, snap.features[2].formulas);
    assert_eq!(back.features[3].body_keys, snap.features[3].body_keys);
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 46);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_46(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() < 44, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

/// Ohne die Schale fällt das Dokument auf sein altes Format zurück, bytegleich wie vorher.
#[test]
fn deleting_the_shell_restores_the_old_format() {
    let (mut d, f) = with_shell(|_| {});
    d.delete(f).unwrap();
    let mut plain = Document::new();
    cube(&mut plain, "A", 0.0);
    cube(&mut plain, "B", 50.0);
    let (a, b) = (d.snapshot(), plain.snapshot());
    assert_eq!(required_format(&a), 1);
    let strip = |s: &Snapshot| {
        let mut v = value(&encode_version(s).unwrap());
        v.as_object_mut().unwrap().remove("naechste_id");
        v
    };
    assert_eq!(strip(&a)["features"], strip(&b)["features"]);
}

/// Dicke 0 (etwa aus einer Formel) lädt und meldet sich am Schritt; sonst ließe sich die eigene
/// Datei nie wieder öffnen.
#[test]
fn zero_thickness_loads_as_an_error_at_the_step() {
    let (d, f) = with_shell(|s| s.inside = 0.0);
    let text = encode_version(&d.snapshot()).unwrap();
    let back = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.01).unwrap();
    let status = &back.feature(f).unwrap().status;
    assert!(matches!(status, FeatureStatus::Error(_)), "{status:?}");
    assert_eq!(back.visible_bodies().len(), 2);
}

fn corrupt(text: &str) -> String {
    match decode_version(text, "x.json") {
        Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("geladen"),
    }
}

#[test]
fn bad_values_are_a_clear_error() {
    let (d, _) = with_shell(|_| {});
    let text = encode_version(&d.snapshot()).unwrap();
    for (from, to) in [("scharf", "eckig"), ("\"innen\"", "\"oben\"")] {
        assert!(text.contains(from), "{from}");
        let e = corrupt(&text.replacen(from, to, 1));
        assert!(
            e.contains(to.trim_matches('"')) && e.contains("Schale 1"),
            "{e}"
        );
    }
    let mut v = value(&text);
    v["features"][2]["art"]["ziele"] = serde_json::json!([]);
    corrupt(&v.to_string());
    let mut v = value(&text);
    v["format"] = 43.into();
    assert!(corrupt(&v.to_string()).contains("46"));
}
