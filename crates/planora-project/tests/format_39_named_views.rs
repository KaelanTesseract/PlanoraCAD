//! Dateiformat 39 (TP 8 Etappe 2 Task 16): benannte Ansichten, Home-Ansicht und Rahmen „Vorne“.
//! Nur ein Dokument mit mindestens einem dieser Inhalte wird mit Format 39 geschrieben; alle
//! anderen bleiben bytegleich im alten Format.

use planora_feature::*;
use planora_math::{DQuat, DVec3, Frame};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

fn cam(distance: f64, mode: CameraMode) -> ViewCam {
    ViewCam {
        target: DVec3::new(10.5, -2.25, 3.0),
        distance,
        rotation: DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7),
        mode,
    }
}

fn frame() -> Frame {
    Frame {
        origin: DVec3::new(1.0, 2.0, 3.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    }
}

fn base() -> Document {
    let mut d = Document::new();
    d.add_feature(
        "Quader",
        FeatureKind::Box {
            size: DVec3::new(40.0, 20.0, 10.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap();
    d
}

/// Dokument mit allem: zwei benannte Ansichten (die erste gelöscht), Home und „Vorne“.
fn with_views() -> Document {
    let mut d = base();
    let a = d
        .create_named_view("Benannte Ansicht1", cam(5.0, CameraMode::Orthographic))
        .unwrap();
    d.create_named_view("Seitlich", cam(80.0, CameraMode::PerspectiveOrthoFaces))
        .unwrap();
    d.create_named_view("Nah", cam(1.5, CameraMode::Perspective))
        .unwrap();
    d.remove_named_view(a);
    d.set_home_view(Some(HomeView {
        cam: cam(120.0, CameraMode::Perspective),
        fit: true,
    }))
    .unwrap();
    d.set_front_frame(Some(frame())).unwrap();
    d
}

#[test]
fn views_need_format_39() {
    assert_eq!(FORMAT_VERSION, 39);
    let mut only_user = base();
    only_user
        .create_named_view("A", cam(5.0, CameraMode::Perspective))
        .unwrap();
    let mut only_home = base();
    only_home
        .set_home_view(Some(HomeView {
            cam: cam(5.0, CameraMode::Perspective),
            fit: false,
        }))
        .unwrap();
    let mut only_front = base();
    only_front.set_front_frame(Some(frame())).unwrap();
    for d in [only_user, only_home, only_front, with_views()] {
        let snap = d.snapshot();
        assert_eq!(required_format(&snap), 39);
        assert_eq!(format_of(&encode_version(&snap).unwrap()), 39);
    }
    // Ohne Ansichten bleibt das Dokument im alten Format.
    assert!(required_format(&base().snapshot()) < 39);
    // Die Felder der Datei.
    let text = encode_version(&with_views().snapshot()).unwrap();
    let v = value(&text);
    let a = &v["benannte_ansichten"];
    assert_eq!(a["benannt"].as_array().unwrap().len(), 2);
    assert_eq!(a["benannt"][0]["name"], "Seitlich");
    assert_eq!(a["benannt"][0]["kennung"], 2);
    assert_eq!(a["naechste_kennung"], 4);
    assert_eq!(a["home"]["einpassen"], true);
    assert!(a["vorne"].is_object());
}

#[test]
fn roundtrip_file_with_views() {
    let d = with_views();
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    let (a, b) = (&snap.views, &back.views);
    assert_eq!(a.front_frame, b.front_frame);
    assert_eq!(a.next_id, b.next_id);
    assert_eq!(a.user.len(), b.user.len());
    let same = |x: &ViewCam, y: &ViewCam| {
        assert_eq!(x.target, y.target);
        assert_eq!(x.distance, y.distance);
        assert_eq!(x.mode, y.mode);
        assert!(x.rotation.abs_diff_eq(y.rotation, 1e-12));
    };
    for (x, y) in a.user.iter().zip(&b.user) {
        assert_eq!((x.id, &x.name), (y.id, &y.name));
        same(&x.cam, &y.cam);
    }
    let (ha, hb) = (a.home.unwrap(), b.home.unwrap());
    assert_eq!(ha.fit, hb.fit);
    assert!(hb.fit);
    same(&ha.cam, &hb.cam);
    assert_eq!(
        b.user.iter().map(|v| v.cam.mode).collect::<Vec<_>>(),
        [CameraMode::PerspectiveOrthoFaces, CameraMode::Perspective]
    );
    // Noch einmal schreiben ergibt denselben Text.
    assert_eq!(encode_version(&back).unwrap(), text);
    // Home ohne Einpassen bleibt ohne Einpassen.
    let mut d = base();
    d.set_home_view(Some(HomeView {
        cam: cam(9.0, CameraMode::Orthographic),
        fit: false,
    }))
    .unwrap();
    let back = decode_version(&encode_version(&d.snapshot()).unwrap(), "x.json").unwrap();
    assert!(!back.views.home.unwrap().fit);
    assert_eq!(back.views.home.unwrap().cam.mode, CameraMode::Orthographic);
}

#[test]
fn removing_last_view_and_home_drops_back_to_old_format() {
    let old = encode_version(&base().snapshot()).unwrap();
    let mut d = with_views();
    let ids: Vec<_> = d.named_views().user.iter().map(|v| v.id).collect();
    for id in ids {
        assert!(d.remove_named_view(id));
    }
    assert!(d.set_home_view(None).unwrap());
    // „Vorne“ hält die Datei noch auf 39.
    assert_eq!(required_format(&d.snapshot()), 39);
    assert!(d.set_front_frame(None).unwrap());
    let snap = d.snapshot();
    // Der Zähler allein braucht kein neues Format.
    assert!(snap.views.next_id > 1);
    assert!(required_format(&snap) < 39);
    let text = encode_version(&snap).unwrap();
    assert_eq!(text, old);
    assert!(!text.contains("benannte_ansichten"));
}

#[test]
fn file_without_views_is_bytewise_unchanged() {
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(snap.views.is_default(), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) <= 38, "{name}");
        assert!(!back.contains("benannte_ansichten"), "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn old_program_rejects_39() {
    let mut v = value(&encode_version(&with_views().snapshot()).unwrap());
    // Eine Datei aus der Zukunft meldet „zu neu“.
    v["format"] = 40.into();
    assert!(matches!(
        load_err(&v),
        ProjectError::TooNew { found: 40, .. }
    ));
    // Eine Datei mit Ansichten, aber älterer Formatnummer, ist beschädigt.
    v["format"] = 38.into();
    let e = load_err(&v);
    assert!(
        e.to_string().contains(&planora_i18n::tr!(
            "proj-since-format",
            what = planora_i18n::tr!("proj-feat-named-views"),
            format = "39"
        )),
        "{e}"
    );
}

#[test]
fn broken_view_name_is_rejected_on_load() {
    let good = value(&encode_version(&with_views().snapshot()).unwrap());
    let corrupt = |v: &serde_json::Value| {
        assert!(matches!(load_err(v), ProjectError::Corrupt { .. }), "{v}");
    };
    // Leerer Name.
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["name"] = " ".into();
    corrupt(&v);
    // Zu langer Name.
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["name"] =
        "x".repeat(MAX_NAMED_VIEW_NAME_CHARS + 1).into();
    corrupt(&v);
    // Doppelter Name (Groß/klein egal).
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][1]["name"] = "SEITLICH".into();
    corrupt(&v);
    // Doppelte und ungültige Kennung, zu kleiner Zähler.
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][1]["kennung"] = 2.into();
    corrupt(&v);
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["kennung"] = 0.into();
    corrupt(&v);
    let mut v = good.clone();
    v["benannte_ansichten"]["naechste_kennung"] = 3.into();
    corrupt(&v);
    // Unbrauchbare Kamera: Abstand 0, Drehung null.
    let mut v = good.clone();
    v["benannte_ansichten"]["home"]["kamera"]["abstand"] = 0.0.into();
    corrupt(&v);
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["kamera"]["drehung"] =
        serde_json::json!([0.0, 0.0, 0.0, 0.0]);
    corrupt(&v);
    // Unbekannte Kameraart.
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["kamera"]["art"] = "fisheye".into();
    corrupt(&v);
    // Der unveränderte Stand lädt.
    assert!(decode_version(&good.to_string(), "x.json").is_ok());
    // Fehlender Zähler wird aus den Kennungen abgeleitet.
    let mut v = good;
    v["benannte_ansichten"]
        .as_object_mut()
        .unwrap()
        .remove("naechste_kennung");
    let s = decode_version(&v.to_string(), "x.json").unwrap();
    assert_eq!(s.views.next_id, 4);
}

/// Nur Home oder nur „Vorne“ (keine benannte Ansicht, Zähler 0): Laden und Schreiben ändert
/// nichts, weder den Text noch den Stand.
#[test]
fn only_home_or_only_front_roundtrips_exactly() {
    let mut only_home = base();
    only_home
        .set_home_view(Some(HomeView {
            cam: cam(33.0, CameraMode::Orthographic),
            fit: true,
        }))
        .unwrap();
    let mut only_front = base();
    only_front.set_front_frame(Some(frame())).unwrap();
    for d in [only_home, only_front] {
        let snap = d.snapshot();
        assert_eq!(snap.views.next_id, 0);
        let text = encode_version(&snap).unwrap();
        assert!(!text.contains("naechste_kennung"));
        let back = decode_version(&text, "x.json").unwrap();
        assert_eq!(back.views, snap.views);
        assert!(back.same_content(&snap));
        assert_eq!(encode_version(&back).unwrap(), text);
    }
}

#[test]
fn bad_cameras_and_frames_are_refused_on_load() {
    let good = value(&encode_version(&with_views().snapshot()).unwrap());
    let corrupt = |v: &serde_json::Value| {
        assert!(matches!(load_err(v), ProjectError::Corrupt { .. }), "{v}");
    };
    // Drehung der Länge 2.
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["kamera"]["drehung"] =
        serde_json::json!([0.0, 0.0, 0.0, 2.0]);
    corrupt(&v);
    // Ziel und Abstand jenseits der Zahlengrenze.
    let mut v = good.clone();
    v["benannte_ansichten"]["benannt"][0]["kamera"]["ziel"] = serde_json::json!([1e13, 0.0, 0.0]);
    corrupt(&v);
    let mut v = good.clone();
    v["benannte_ansichten"]["home"]["kamera"]["abstand"] = 1e13.into();
    corrupt(&v);
    // Schiefer Rahmen „Vorne“.
    let mut v = good.clone();
    v["benannte_ansichten"]["vorne"]["x"] = serde_json::json!([1.0, 1.0, 0.0]);
    corrupt(&v);
}

/// Ein leerer Block `benannte_ansichten: {}` in einer Datei ab Format 39 wird wie die Vorgabe
/// gelesen (wie eine leere Liste der Auswahlsätze); beim Schreiben fällt das Feld weg.
#[test]
fn empty_views_block_is_read_as_default() {
    let mut v = value(&encode_version(&with_views().snapshot()).unwrap());
    v["benannte_ansichten"] = serde_json::json!({});
    let s = decode_version(&v.to_string(), "x.json").unwrap();
    assert!(s.views.is_default());
    assert_eq!(s.views.next_id, 0);
}
