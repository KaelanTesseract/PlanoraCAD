//! Dateiformat 45 (TP 13 Etappe 2): versetzte und ersetzte Flächen. Nur ein Dokument damit wird mit
//! Format 45 geschrieben, alle anderen bleiben bytegleich im alten Format.

use planora_feature::planes::PlaneBase;
use planora_feature::*;
use planora_math::{DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_45, required_format,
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

/// Zwei Würfel, oben versetzt, danach einer durch `target` ersetzt.
fn with_faces(
    target: impl FnOnce(&Document, BodyRef) -> ReplaceWith,
) -> (Document, [FeatureId; 2]) {
    let mut d = Document::new();
    let (a, b) = (cube(&mut d, "A", 0.0), cube(&mut d, "B", 50.0));
    let pick = |d: &Document, body| FacePick {
        body,
        faces: vec![top(d, body)],
    };
    let spec = OffsetFacesSpec {
        picks: vec![pick(&d, a), pick(&d, b)],
        distance: -2.5,
    };
    let f = d
        .add_feature("Fläche versetzen 1", FeatureKind::OffsetFaces(spec))
        .unwrap();
    let body = |index| BodyRef { feature: f, index };
    let spec = ReplaceFacesSpec {
        picks: vec![pick(&d, body(0))],
        tangent_chain: false,
        target: target(&d, body(1)),
    };
    let g = d
        .add_feature("Fläche ersetzen 1", FeatureKind::ReplaceFaces(spec))
        .unwrap();
    (d, [f, g])
}

fn at_origin(_: &Document, _: BodyRef) -> ReplaceWith {
    ReplaceWith::Plane(PlaneBase::Standard(StandardPlane::XY))
}

#[test]
fn round_trip_keeps_every_field() {
    let plane_of = |d: &Document, b| ReplaceWith::Plane(PlaneBase::Face(top(d, b)));
    let on_face = |d: &Document, b| ReplaceWith::Face(top(d, b));
    for (d, _) in [
        with_faces(at_origin),
        with_faces(plane_of),
        with_faces(on_face),
    ] {
        let snap = d.snapshot();
        assert!(needs_format_45(&snap));
        assert_eq!(required_format(&snap), 45);
        let text = encode_version(&snap).unwrap();
        assert_eq!(value(&text)["format"], 45);
        let back = decode_version(&text, "x.json").unwrap();
        for (x, y) in snap.features.iter().zip(&back.features) {
            assert_eq!(x.kind, y.kind);
        }
        assert_eq!(encode_version(&back).unwrap(), text);
    }
}

#[test]
fn old_files_stay_the_same() {
    assert_eq!(FORMAT_VERSION, 46);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_45(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(value(&back)["format"].as_u64().unwrap() < 45, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

/// Ohne die neuen Schritte fällt das Dokument auf sein altes Format zurück.
#[test]
fn deleting_the_steps_restores_the_old_format() {
    let (mut d, [f, g]) = with_faces(at_origin);
    d.delete(g).unwrap();
    assert_eq!(required_format(&d.snapshot()), 45);
    d.delete(f).unwrap();
    assert_eq!(required_format(&d.snapshot()), 1);
}

/// Abstand 0 (etwa aus einer Formel) lädt und meldet sich am Schritt.
#[test]
fn zero_distance_loads_as_an_error_at_the_step() {
    let (d, [f, _]) = with_faces(at_origin);
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["features"][2]["art"]["abstand"] = 0.0.into();
    let snap = decode_version(&v.to_string(), "x.json").unwrap();
    let back = Document::from_snapshot(snap, 0.01).unwrap();
    let status = &back.feature(f).unwrap().status;
    assert!(matches!(status, FeatureStatus::Error(_)), "{status:?}");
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
    let (d, _) = with_faces(at_origin);
    let good = value(&encode_version(&d.snapshot()).unwrap());
    let with = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v = good.clone();
        edit(&mut v);
        corrupt(&v.to_string())
    };
    with(&|v| v["features"][2]["art"]["auswahl"] = serde_json::json!([]));
    with(&|v| v["features"][3]["art"]["auswahl"][0]["flaechen"] = serde_json::json!([]));
    // Zu viele Körper und zu viele Flächen (Grenze MAX_FACE_PICKS).
    let e = with(&|v| {
        let list = v["features"][2]["art"]["auswahl"].as_array_mut().unwrap();
        let one = list[0].clone();
        list.resize(MAX_FACE_PICKS + 1, one);
    });
    assert!(e.contains(&MAX_FACE_PICKS.to_string()), "{e}");
    let e = with(&|v| {
        let list = &mut v["features"][3]["art"]["auswahl"][0]["flaechen"];
        let list = list.as_array_mut().unwrap();
        let one = list[0].clone();
        list.resize(MAX_FACE_PICKS + 1, one);
    });
    assert!(e.contains("Fläche ersetzen 1"), "{e}");
    assert!(with(&|v| v["format"] = 44.into()).contains("45"));
}

/// Das Gewinde an einer Fläche hat noch kein Dateiformat: Speichern meldet das, statt den Schritt
/// zu verlieren.
#[test]
fn a_thread_step_refuses_to_save() {
    use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
    let mut d = Document::new();
    let body = cube(&mut d, "A", 0.0);
    let faces = vec![top(&d, body)];
    let thread = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M10x1.5",
        "6g",
        false,
        true,
    )
    .unwrap();
    let kind = FeatureKind::Thread(Box::new(ThreadFeature {
        picks: vec![FacePick { body, faces }],
        thread,
        internal: false,
        part: None,
    }));
    let id = d.add_feature("Gewinde 1", kind).unwrap();
    let want = planora_i18n::t("proj-thread-not-storable");
    match encode_version(&d.snapshot()) {
        Err(ProjectError::Invalid(m)) => assert_eq!(m, want),
        r => panic!("{r:?}"),
    }
    d.delete(id).unwrap();
    encode_version(&d.snapshot()).unwrap();
}
