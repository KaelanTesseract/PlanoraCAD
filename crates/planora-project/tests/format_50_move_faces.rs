//! Dateiformat 50 (TP 13): Flächen verschieben. Alle anderen Dokumente bleiben bytegleich im alten
//! Format.

use planora_feature::planes::{AxisRef, PointRef, StdAxis};
use planora_feature::*;
use planora_kernel::blend::topo::face_name;
use planora_math::{DQuat, DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_50, required_format,
};

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

/// Ein Würfel, dessen Deckel nacheinander auf jede Art wandert.
fn with_steps() -> (Document, Vec<FeatureId>) {
    let mut d = Document::new();
    let kind = FeatureKind::Box {
        size: DVec3::splat(20.0),
        origin: DVec3::ZERO,
    };
    let cube = d.add_feature("Würfel", kind).unwrap();
    let mut body = BodyRef {
        feature: cube,
        index: 0,
    };
    let origin = || SnapRef::Point(PointRef::Origin);
    let z_axis = || AxisRef::Standard(StdAxis::Z);
    let mut ids = Vec::new();
    for motion in [
        Motion::Free {
            rotation: DQuat::from_rotation_y(0.1),
            translation: DVec3::new(1.0, 2.0, 3.0),
        },
        Motion::Translate {
            space: Space::Design,
            delta: DVec3::new(0.0, 0.5, 2.0),
        },
        Motion::Along {
            dir: DirRef::Axis(z_axis()),
            distance: -1.5,
        },
        Motion::Rotate {
            axis: LineRef::Axis(z_axis()),
            angle_deg: -12.5,
        },
        Motion::PointToPosition {
            point: origin(),
            space: Space::Component,
            position: DVec3::new(0.0, 0.0, 1.25),
        },
    ] {
        let s = d.body(body).unwrap();
        let faces: Vec<FaceRef> = s
            .faces
            .iter()
            .filter(|(f, _)| face_name(s, *f) == "Deckel")
            .map(|(f, _)| FaceRef::from_face(s, f, &Tolerance::default()).unwrap())
            .collect();
        let picks = vec![FacePick { body, faces }];
        let kind = FeatureKind::MoveFaces(MoveFacesSpec { picks, motion });
        let id = d.add_feature("Verschieben", kind).unwrap();
        assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
        ids.push(id);
        body.feature = id;
    }
    // Der Bezug darf auch einen Fehler geben: hier zweimal derselbe Punkt, also keine Bewegung.
    let mut last = d.feature(body.feature).unwrap().kind.clone();
    if let FeatureKind::MoveFaces(s) = &mut last {
        s.motion = Motion::PointToPoint {
            from: origin(),
            to: origin(),
        };
    }
    ids.push(d.add_feature("Verschieben", last).unwrap());
    (d, ids)
}

#[test]
fn round_trip_keeps_every_motion() {
    let (d, ids) = with_steps();
    let snap = d.snapshot();
    assert!(needs_format_50(&snap));
    assert_eq!(required_format(&snap), 50);
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["format"], 50);
    let back = decode_version(&text, "x").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.01).unwrap();
    for id in ids {
        let (a, b) = (loaded.feature(id).unwrap(), d.feature(id).unwrap());
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.status, b.status);
    }
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 54);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_50(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() < 50, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn deleting_the_steps_restores_the_old_format() {
    let (mut d, ids) = with_steps();
    for id in ids.into_iter().rev() {
        assert_eq!(required_format(&d.snapshot()), 50);
        d.delete(id).unwrap();
    }
    assert!(required_format(&d.snapshot()) < 50);
}

/// 49 gehört dem Schritt „Gewinde“ und ist bekannt.
#[test]
fn only_higher_numbers_are_too_new() {
    let (d, _) = with_steps();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    for (format, new) in [
        (49, false),
        (50, false),
        (51, false),
        (52, false),
        (53, false),
        (54, false),
        (55, true),
    ] {
        v["format"] = format.into();
        let got = decode_version(&v.to_string(), "x");
        let refused = matches!(got, Err(ProjectError::TooNew { found, .. }) if found == format);
        assert_eq!(refused, new, "Format {format}");
    }
}

fn corrupt(v: &serde_json::Value) -> String {
    match decode_version(&v.to_string(), "x") {
        Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
        Err(e) => panic!("{e:?}"),
        Ok(_) => panic!("geladen"),
    }
}

#[test]
fn bad_values_are_a_clear_error() {
    let (mut d, ids) = with_steps();
    // „Ausrichten“ bewegt nur ganze Körper.
    let FeatureKind::MoveFaces(first) = d.feature(ids[0]).unwrap().kind.clone() else {
        unreachable!()
    };
    let deck = first.picks[0].faces[0].clone();
    d.update(ids[1], |k| {
        let FeatureKind::MoveFaces(s) = k else {
            unreachable!()
        };
        s.motion = Motion::Align {
            from: AlignRef::Face(deck.clone()),
            to: AlignRef::Face(deck.clone()),
            flip: false,
            quarter_turns: 0,
        };
    })
    .unwrap();
    let e = encode_version(&d.snapshot()).unwrap_err().to_string();
    assert!(
        e.contains(&planora_i18n::t("feature-move-faces-align")),
        "{e}"
    );

    let (d, _) = with_steps();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    let at = |v: &serde_json::Value| {
        let list = v["features"].as_array().unwrap();
        list.iter()
            .position(|f| f["art"]["typ"] == "flaechen_verschieben")
            .unwrap()
    };
    let i = at(&good);
    let mut v = good.clone();
    v["features"][i]["art"]["auswahl"] = serde_json::json!([]);
    corrupt(&v);
    let mut v = good.clone();
    v["features"][i]["art"]["bewegung"] = serde_json::json!({"art": "falten"});
    corrupt(&v);
    let mut v = good;
    v["format"] = 48.into();
    assert!(corrupt(&v).contains("50"));
}
