//! Dateiformat 47 (TP 9): die Schritte „Verschieben“, „Maßstab“, „Körper kopieren/einfügen“ und
//! „Entfernen“ für Körper. Nur ein Dokument mit einem solchen Schritt wird mit Format 47
//! geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_drawing::BodyKey;
use planora_feature::planes::{AxisRef, PlaneBase, PointRef, StdAxis};
use planora_feature::thread_library::{ThreadLibrary, ThreadStandard};
use planora_feature::*;
use planora_i18n::tr;
use planora_kernel::Surface;
use planora_math::{DQuat, DVec2, DVec3, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_47, required_format,
};
use planora_sketch::PointId;
use serde_json::Value;

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn body(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn add_box(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::new(x, 0.0, 0.0),
    };
    body(d.add_feature(name, kind).unwrap())
}

fn moved(bodies: &[BodyRef], motion: Motion) -> FeatureKind {
    FeatureKind::MoveBodies(BodyMove {
        bodies: bodies.to_vec(),
        motion,
    })
}

/// Schreibt, liest und schreibt erneut: gleiche Schritte und Formeln, gleiche Bytes, Format 47.
#[track_caller]
fn roundtrip(d: &Document) -> String {
    let snap = d.snapshot();
    assert!(needs_format_47(&snap));
    assert_eq!(required_format(&snap), 47);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 47);
    let back = decode_version(&text, "v").unwrap();
    assert_eq!(back.features.len(), snap.features.len());
    for (a, b) in back.features.iter().zip(&snap.features) {
        assert_eq!(a.kind, b.kind, "{}", b.name);
        assert_eq!(a.formulas, b.formulas, "{}", b.name);
    }
    assert_eq!(encode_version(&back).unwrap(), text);
    text
}

/// Zylindermantel des Körpers `r` als stabiler Bezug.
fn mantle(d: &Document, r: BodyRef) -> FaceRef {
    let s = d.body(r).unwrap();
    let id = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap()
        .0;
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

#[test]
fn every_motion_roundtrips() {
    use FieldKey::{Abstand, Winkel, X, Y, Z};
    let mut d = Document::new();
    d.add_parameter("a", "7", ParamUnit::Length, "").unwrap();
    d.add_parameter("w", "33", ParamUnit::Angle, "").unwrap();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    let cylinder = FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::new(0.0, 100.0, 0.0),
    };
    let c = body(d.add_feature("Zylinder", cylinder).unwrap());
    let origin = || SnapRef::Point(PointRef::Origin);
    let delta = DVec3::new(0.1, -2.0 / 3.0, 1e-7);
    let x_axis = || AxisRef::Standard(StdAxis::X);
    // Nicht glatt darstellbare Drehungen: die Bytes dürfen sich beim erneuten Speichern
    // trotzdem nicht ändern.
    let turned = DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    let twice = turned * DQuat::from_rotation_y(1.0 / 3.0) * turned;
    let motions: Vec<(Motion, Vec<(FieldKey, &str)>)> = vec![
        (
            Motion::Free {
                rotation: turned,
                translation: delta,
            },
            vec![],
        ),
        (
            Motion::Free {
                rotation: twice,
                translation: DVec3::ZERO,
            },
            vec![],
        ),
        (
            Motion::Translate {
                space: Space::Component,
                delta,
            },
            vec![(X, "a"), (Y, "2*a"), (Z, "3*a")],
        ),
        (
            Motion::Along {
                dir: DirRef::Axis(x_axis()),
                distance: 1.0,
            },
            vec![(Abstand, "a/3")],
        ),
        (
            Motion::Rotate {
                axis: LineRef::Axis(x_axis()),
                angle_deg: 1.0,
            },
            vec![(Winkel, "w")],
        ),
        (
            Motion::Rotate {
                axis: LineRef::Revolved(mantle(&d, c)),
                angle_deg: -45.5,
            },
            vec![],
        ),
        (
            Motion::PointToPoint {
                from: origin(),
                to: origin(),
            },
            vec![],
        ),
        (
            Motion::PointToPosition {
                point: origin(),
                space: Space::Design,
                position: delta,
            },
            vec![(X, "a"), (Y, "2*a"), (Z, "3*a")],
        ),
    ];
    // Jeder Schritt bewegt die Körper, wie sie nach dem vorigen heißen.
    let mut bodies = [a, b];
    for (i, (motion, formulas)) in motions.into_iter().enumerate() {
        let formulas = formulas
            .into_iter()
            .map(|(k, t)| (k, t.to_string()))
            .collect();
        let id = d
            .add_feature_with_formulas(format!("Verschieben {i}"), moved(&bodies, motion), formulas)
            .unwrap();
        bodies = [
            BodyRef {
                feature: id,
                index: 0,
            },
            BodyRef {
                feature: id,
                index: 1,
            },
        ];
    }
    roundtrip(&d);
}

/// Kante und ebene Fläche des Quaders `r` als stabile Bezüge.
fn edge_and_face(d: &Document, r: BodyRef) -> (EdgeRef, FaceRef) {
    let s = d.body(r).unwrap();
    let tol = Tolerance::default();
    let edge = s.edges.iter().next().unwrap().0;
    let face = s.faces.iter().next().unwrap().0;
    (
        EdgeRef::from_edge(s, edge, &tol).unwrap(),
        FaceRef::from_face(s, face, &tol).unwrap(),
    )
}

fn aligned(from: AlignRef, to: AlignRef, flip: bool, quarter_turns: u8) -> Motion {
    Motion::Align {
        from,
        to,
        flip,
        quarter_turns,
    }
}

/// Jede Art der Auswahl auf beiden Seiten, „Umkehren“ und alle Winkel.
#[test]
fn align_roundtrips_in_format_47() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    let (edge, face) = edge_and_face(&d, a);
    let point = PointRef::EdgeEnd {
        edge: edge.clone(),
        end: true,
    };
    let middle = SnapRef::Face {
        face: face.clone(),
        at: FaceAt::Center,
    };
    let from = [
        AlignRef::Point(point),
        AlignRef::Edge(edge),
        AlignRef::Face(face),
        AlignRef::Snap(middle),
    ];
    let (edge, face) = edge_and_face(&d, b);
    let to = [
        AlignRef::Point(PointRef::Origin),
        AlignRef::Edge(edge),
        AlignRef::Face(face),
        AlignRef::Snap(SnapRef::Point(PointRef::Origin)),
    ];
    let mut body_now = a;
    for (i, from) in from.iter().enumerate() {
        for (j, to) in to.iter().enumerate() {
            let motion = aligned(from.clone(), to.clone(), i % 2 == 0, j as u8);
            let id = d
                .add_feature(format!("Ausrichten {i} {j}"), moved(&[body_now], motion))
                .unwrap();
            assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok, "{i} {j}");
            body_now = body(id);
        }
    }
    let text = roundtrip(&d);
    assert!(text.contains("ausrichten"));
    // Nach dem Laden liegt der Körper an derselben Stelle.
    let back = Document::from_snapshot(decode_version(&text, "v").unwrap(), 0.05).unwrap();
    let points = |d: &Document| -> Vec<DVec3> {
        let s = d.body(body_now).unwrap();
        s.vertices.iter().map(|(_, v)| v.point).collect()
    };
    for (p, q) in points(&d).into_iter().zip(points(&back)) {
        assert!(p.distance(q) < 1e-9, "{p} {q}");
    }
}

/// Mehr als drei Vierteldrehungen zählen modulo 4 und werden so gespeichert; in einer Datei sind
/// sie ein Fehler.
#[test]
fn quarter_turns_above_three() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let origin = || AlignRef::Point(PointRef::Origin);
    d.add_feature(
        "Ausrichten 1",
        moved(&[a], aligned(origin(), origin(), false, 7)),
    )
    .unwrap();
    let text = encode_version(&d.snapshot()).unwrap();
    let mut v = value(&text);
    assert_eq!(*field(&mut v, "vierteldrehungen").unwrap(), 3);
    decode_version(&text, "v").unwrap();
    for (turns, own_message) in [(4, true), (255, true), (256, false), (-1, false)] {
        *field(&mut v, "vierteldrehungen").unwrap() = turns.into();
        match decode_version(&v.to_string(), "v") {
            Err(ProjectError::Corrupt { msg, .. }) if own_message => {
                let want = tr!("proj-align-turns", value = turns.to_string());
                assert!(msg.contains(&want), "{msg}");
            }
            Err(ProjectError::Corrupt { .. }) => {}
            other => panic!("{turns}: {other:?}"),
        }
    }
}

#[test]
fn copies_and_removals_roundtrip() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    d.add_body_copy("Körper kopieren/einfügen 1", &[a, b])
        .unwrap();
    let name = d.removal_name(a);
    d.add_feature(name, FeatureKind::RemoveBody { body: a })
        .unwrap();
    let text = roundtrip(&d);
    assert!(text.contains("koerper_kopieren"));
    assert!(text.contains("koerper_entfernen"));
}

fn scaled(bodies: &[BodyRef], point: PointRef, factors: ScaleFactors) -> FeatureKind {
    FeatureKind::ScaleBodies(BodyScale {
        bodies: bodies.to_vec(),
        point,
        factors,
    })
}

/// Beide Skalierungstypen, Punkte jeder Art, Formeln und Fehlerwerte (sie bleiben im Dokument).
#[test]
fn scale_roundtrips_in_format_47() {
    use FieldKey::{Massstab, MassstabX, MassstabZ};
    let mut d = Document::new();
    d.add_parameter("f", "3", ParamUnit::Number, "").unwrap();
    let a = add_box(&mut d, "A", 0.0);
    let b = add_box(&mut d, "B", 100.0);
    let (edge, _) = edge_and_face(&d, a);
    let feature = FeatureId(1);
    let points = [
        PointRef::Origin,
        PointRef::EdgeEnd { edge, end: true },
        PointRef::SketchPoint {
            sketch: feature,
            point: PointId::from_index(2),
        },
        PointRef::Construction(feature),
        PointRef::Ucs(feature),
    ];
    for point in points {
        for factors in [
            ScaleFactors::Uniform(0.1),
            ScaleFactors::Axes(DVec3::new(1.0 / 3.0, 1.0, 1e5)),
            ScaleFactors::Uniform(3e6),
            ScaleFactors::Uniform(0.0),
            ScaleFactors::Axes(DVec3::new(1.0, -1.0, 1e-9)),
        ] {
            let kind = scaled(&[b, a], point.clone(), factors);
            let id = d.add_feature("Maßstab", kind).unwrap();
            let text = roundtrip(&d);
            assert!(text.contains("koerper_skalieren"));
            d.delete(id).unwrap();
        }
    }
    for (factors, keys) in [
        (ScaleFactors::Uniform(1.0), vec![Massstab]),
        (ScaleFactors::Axes(DVec3::ONE), vec![MassstabX, MassstabZ]),
    ] {
        let texts = keys.iter().map(|k| (*k, "f/2".to_string())).collect();
        let kind = scaled(&[a], PointRef::Origin, factors);
        let id = d.add_feature_with_formulas("Maßstab", kind, texts).unwrap();
        let back = decode_version(&roundtrip(&d), "v").unwrap();
        let back = Document::from_snapshot(back, 0.05).unwrap();
        assert_eq!(back.feature(id).unwrap().status, FeatureStatus::Ok);
        d.delete(id).unwrap();
    }
}

/// Ein Dokument mit genau einem neuen Schritt; `which`: verschieben, kopieren, entfernen,
/// ausrichten, skalieren.
fn with_step(which: usize) -> Document {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    match which {
        0 => {
            let motion = Motion::Free {
                rotation: DQuat::IDENTITY,
                translation: DVec3::X,
            };
            d.add_feature("Verschieben 1", moved(&[a], motion)).unwrap();
        }
        1 => {
            d.add_body_copy("Körper kopieren/einfügen 1", &[a]).unwrap();
        }
        3 => {
            let (edge, _) = edge_and_face(&d, a);
            let to = AlignRef::Point(PointRef::Origin);
            let motion = aligned(AlignRef::Edge(edge), to, true, 2);
            d.add_feature("Ausrichten 1", moved(&[a], motion)).unwrap();
        }
        4 => {
            let kind = scaled(&[a], PointRef::Origin, ScaleFactors::Uniform(2.0));
            d.add_feature("Maßstab 1", kind).unwrap();
        }
        _ => {
            d.add_feature("Entfernen", FeatureKind::RemoveBody { body: a })
                .unwrap();
        }
    }
    d
}

fn text_with_step(which: usize) -> String {
    roundtrip(&with_step(which))
}

#[test]
fn documents_without_new_steps_stay_byte_identical() {
    assert_eq!(FORMAT_VERSION, 54);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_47(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) <= 43, "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
    // Eine Sperre bleibt bei 43; erst ein neuer Schritt hebt auf 47, Löschen senkt wieder.
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(BodyKey {
        feature: a.feature.0,
        index: 0,
    });
    d.set_visibility(v);
    let before = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&before), 43);
    let copy = d.add_body_copy("Körper kopieren/einfügen 1", &[a]).unwrap();
    assert_eq!(required_format(&d.snapshot()), 47);
    d.delete(copy).unwrap();
    assert_eq!(required_format(&d.snapshot()), 43);
}

#[test]
fn an_older_format_with_a_new_step_is_rejected() {
    for which in 0..5 {
        let mut v = value(&text_with_step(which));
        for format in [46, 45, 44, 43, 1] {
            v["format"] = format.into();
            let got = decode_version(&v.to_string(), "v");
            match got {
                Err(ProjectError::Corrupt { msg, .. }) => {
                    let what = tr!("proj-l-body-steps");
                    let want = tr!("proj-since-format", what = what, format = "47");
                    assert_eq!(msg, want, "{which}/{format}");
                }
                other => panic!("{which}/{format}: {other:?}"),
            }
        }
        v["format"] = 55.into();
        assert!(matches!(
            decode_version(&v.to_string(), "v"),
            Err(ProjectError::TooNew { found: 55, .. })
        ));
    }
}

/// Das erste Objekt mit dem Feld `key`, und darin dieses Feld.
fn field<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match v {
        Value::Object(m) => {
            if m.contains_key(key) {
                return m.get_mut(key);
            }
            m.values_mut().find_map(|x| field(x, key))
        }
        Value::Array(a) => a.iter_mut().find_map(|x| field(x, key)),
        _ => None,
    }
}

/// Die Datei `which` mit geändertem Schritt (zweites Feature) muss als beschädigt gelten.
#[track_caller]
fn rejected(which: usize, key: &str, new: Value) {
    let mut v = value(&text_with_step(which));
    *field(&mut v["features"][1], key).expect(key) = new.clone();
    let got = decode_version(&v.to_string(), "v");
    assert!(
        matches!(got, Err(ProjectError::Corrupt { .. })),
        "{key} = {new}: {got:?}"
    );
}

#[test]
fn non_finite_and_empty_values_are_rejected() {
    use serde_json::json;
    rejected(0, "koerper", json!([]));
    rejected(1, "kopien", json!([]));
    for name in ["", "  "] {
        rejected(
            1,
            "kopien",
            json!([{ "koerper": { "feature": 1, "index": 0 }, "name": name }]),
        );
    }
    for index in [json!(usize::MAX), json!(1_000_000), json!(-1)] {
        let body = json!({ "feature": 1, "index": index });
        rejected(0, "koerper", json!([body]));
        rejected(1, "kopien", json!([{ "koerper": body, "name": "n" }]));
        rejected(2, "koerper", body.clone());
        rejected(4, "koerper", json!([body]));
    }
    rejected(0, "drehung", json!([0.0, 0.0, 0.0, 0.0]));
    rejected(0, "drehung", json!([0.0, 0.0, 0.0, 1.000002]));
    rejected(0, "drehung", json!([0.0, 0.0, 0.0, 0.999998]));
    rejected(0, "versatz", json!([1e300, 0.0, 0.0]));
    for side in ["von", "nach"] {
        rejected(3, side, Value::Null);
        rejected(3, side, json!({ "typ": "unbekannt" }));
    }
    rejected(4, "koerper", json!([]));
    rejected(4, "punkt", Value::Null);
    rejected(4, "faktoren", Value::Null);
    rejected(4, "faktoren", json!({ "typ": "einheitlich" }));
    rejected(3, "umkehren", json!(1));
    rejected(3, "vierteldrehungen", json!(1.5));
    // Eine nicht endliche Zahl lässt sich in JSON nur als Überlauf schreiben.
    let text = text_with_step(0);
    for (from, to) in [
        ("\"drehung\"", "\"drehung\": [1e999, 0, 0, 1], \"alt\""),
        ("\"versatz\"", "\"versatz\": [1e999, 0, 0], \"alt\""),
    ] {
        let got = decode_version(&text.replacen(from, to, 1), "v");
        assert!(matches!(got, Err(ProjectError::Corrupt { .. })), "{got:?}");
    }
    let text = text_with_step(4);
    let huge = text.replacen("\"faktor\"", "\"faktor\": 1e999, \"alt\"", 1);
    let got = decode_version(&huge, "v");
    assert!(matches!(got, Err(ProjectError::Corrupt { .. })), "{got:?}");
}

#[test]
fn a_nearly_unit_rotation_is_normalised_on_reading() {
    let mut v = value(&text_with_step(0));
    *field(&mut v["features"][1], "drehung").unwrap() =
        serde_json::json!([0.0, 0.0, 0.6000003, 0.8000004]);
    let snap = decode_version(&v.to_string(), "v").unwrap();
    let FeatureKind::MoveBodies(m) = &snap.features[1].kind else {
        panic!("Verschieben erwartet");
    };
    let Motion::Free { rotation, .. } = m.motion else {
        panic!("freie Bewegung erwartet");
    };
    assert!((rotation.length() - 1.0).abs() < 1e-12);
    assert!((rotation.z - 0.6).abs() < 1e-12);
    let text = encode_version(&snap).unwrap();
    let again = decode_version(&text, "v").unwrap();
    assert_eq!(encode_version(&again).unwrap(), text);
}

/// Der Kern nimmt jede Drehung ungleich null an; gespeichert wird sie normiert, sonst ließe
/// sich die Datei nicht mehr öffnen.
#[test]
fn a_rotation_of_length_two_is_saved_normalised() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 10.0);
    let unit = DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    let motion = Motion::Free {
        rotation: unit * 2.0,
        translation: DVec3::X,
    };
    let id = d.add_feature("Verschieben 1", moved(&[a], motion)).unwrap();
    let pose = |d: &Document| -> Vec<DVec3> {
        let solid = d.body(body(id)).unwrap();
        solid.vertices.iter().map(|(_, v)| v.point).collect()
    };
    let text = encode_version(&d.snapshot()).unwrap();
    let back = decode_version(&text, "v").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let loaded = Document::from_snapshot(back, 0.05).unwrap();
    let (want, got) = (pose(&d), pose(&loaded));
    assert_eq!(want.len(), got.len());
    for (w, g) in want.iter().zip(&got) {
        assert!(w.distance(*g) < 1e-9, "{w} {g}");
    }
}

/// Mit einer Schale: Sie allein bleibt bei 44, erst ein Schritt aus TP 9 hebt auf 47.
#[test]
fn a_shell_alone_stays_at_44_and_both_need_47() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let spec = ShellSpec {
        targets: vec![ShellTarget {
            body: a,
            faces: vec![],
        }],
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: 2.0,
        outside: 0.0,
    };
    let s = body(d.add_feature("Schale 1", FeatureKind::Shell(spec)).unwrap());
    let before = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&before), 44);
    assert!(!needs_format_47(&d.snapshot()));

    let motion = Motion::Free {
        rotation: DQuat::IDENTITY,
        translation: DVec3::X,
    };
    let m = d.add_feature("Verschieben 1", moved(&[s], motion)).unwrap();
    let c = d
        .add_body_copy("Körper kopieren/einfügen 1", &[body(m)])
        .unwrap();
    let text = roundtrip(&d);
    let back = Document::from_snapshot(decode_version(&text, "v").unwrap(), 0.05).unwrap();
    for f in back.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
    // Ohne die neuen Schritte genügt wieder 44.
    d.delete(c).unwrap();
    d.delete(m).unwrap();
    assert_eq!(required_format(&d.snapshot()), 44);
}

/// Mit einer versetzten Fläche: Sie allein bleibt bei 45 und lädt so, erst ein Schritt aus TP 9
/// hebt auf 47. Gibt sich eine solche Datei als 45 aus, wird sie abgelehnt.
#[test]
fn offset_faces_alone_stay_at_45_and_both_need_47() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let solid = d.body(a).unwrap();
    let (id, _) = solid.faces.iter().next().unwrap();
    let face = FaceRef::from_face(solid, id, &Tolerance::default()).unwrap();
    let spec = OffsetFacesSpec {
        picks: vec![FacePick {
            body: a,
            faces: vec![face],
        }],
        distance: 1.0,
    };
    let f = body(
        d.add_feature("Fläche versetzen 1", FeatureKind::OffsetFaces(spec))
            .unwrap(),
    );
    let before = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&before), 45);
    let back = decode_version(&before, "v").unwrap();
    assert_eq!(encode_version(&back).unwrap(), before);

    let c = d.add_body_copy("Körper kopieren/einfügen 1", &[f]).unwrap();
    let mut v = value(&roundtrip(&d));
    v["format"] = 45.into();
    match decode_version(&v.to_string(), "v") {
        Err(ProjectError::Corrupt { msg, .. }) => assert!(msg.contains("47"), "{msg}"),
        other => panic!("{other:?}"),
    }
    d.delete(c).unwrap();
    assert_eq!(required_format(&d.snapshot()), 45);
}

/// Ein Profil als Fangpunkt einer Bewegung nennt nur Kurven seiner Skizze (wie beim BKS).
#[test]
fn unknown_profile_curves_in_a_motion_are_refused() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let mut sk =
        planora_sketch::Sketch::new(planora_math::Frame::WORLD, "Skizze", Tolerance::default());
    let center = sk.add_point(5.0, 5.0).unwrap();
    sk.add_circle(center, 2.0).unwrap();
    let profile = |curve: usize| {
        let mut refs = sk.profiles().refs;
        refs[0].outer[0].curve = planora_sketch::CurveId::from_index(curve);
        ProfileSel::Refs(refs)
    };
    let known = sk.profiles().refs[0].outer[0].curve.index();
    let sketch = SketchFeature {
        sketch: sk.clone(),
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    };
    let sketch = d
        .add_feature("Skizze", FeatureKind::Sketch(sketch))
        .unwrap();
    let origin = || SnapRef::Point(PointRef::Origin);
    let motions = |curve: usize| {
        let snap = || SnapRef::Profile {
            sketch,
            profile: profile(curve),
        };
        let align = |from, to| Motion::Align {
            from,
            to,
            flip: false,
            quarter_turns: 0,
        };
        vec![
            Motion::PointToPoint {
                from: snap(),
                to: origin(),
            },
            Motion::PointToPoint {
                from: origin(),
                to: snap(),
            },
            Motion::PointToPosition {
                point: snap(),
                space: Space::Component,
                position: DVec3::ZERO,
            },
            align(AlignRef::Snap(snap()), AlignRef::Point(PointRef::Origin)),
            align(AlignRef::Point(PointRef::Origin), AlignRef::Snap(snap())),
        ]
    };
    let m = moved(&[a], motions(known).remove(0));
    d.add_feature("Verschieben 1", m).unwrap();
    let load = |motion: Motion| {
        let mut snap = d.snapshot();
        snap.features.last_mut().unwrap().kind = moved(&[a], motion);
        // Geprüft wird beim Lesen; das Schreiben liest sein Ergebnis zur Probe.
        encode_version(&snap).and_then(|text| decode_version(&text, "v"))
    };
    for motion in motions(known) {
        assert!(load(motion).is_ok());
    }
    let want = tr!("proj-profile-curve-unknown", curve = "77");
    for motion in motions(77) {
        let e = load(motion.clone())
            .expect_err(&format!("{motion:?}"))
            .to_string();
        assert!(e.contains(&want), "{e}");
    }
}

/// Bohrung (46) und jeder Schritt aus TP 9 in einem Dokument: 47, und beide kommen gleich zurück.
/// Ohne den Schritt bleibt es bei 46.
#[test]
fn a_hole_alone_stays_at_46_and_both_need_47() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 0.0);
    let solid = d.body(a).unwrap();
    let is_top = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.role == "Deckel");
    let (top, _) = solid.faces.iter().find(|(_, f)| is_top(f)).unwrap();
    let top = FaceRef::from_face(solid, top, &Tolerance::default()).unwrap();
    let thread = ThreadSpec::from_library(
        &ThreadLibrary::default(),
        ThreadStandard::IsoMetric,
        "M3x0.5",
        "6H",
        true,
        false,
    )
    .unwrap();
    let hole = HoleFeature {
        placement: HolePlacement::AtPoint {
            plane: PlaneBase::Face(top),
            point: HolePoint::Free(DVec2::ZERO),
            edges: vec![],
        },
        shape: HoleShape::Simple,
        tap: HoleTap::Tapped {
            thread,
            range: None,
            modeled: false,
        },
        diameter: 3.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(4.0),
        flip: false,
        participants: Participants::Auto,
        kept: Vec::new(),
    };
    let kind = FeatureKind::Hole(Box::new(hole));
    let hole = body(d.add_feature("Bohrung 1", kind).unwrap());
    let before = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&before), 46);
    assert!(!needs_format_47(&d.snapshot()));

    let motion = Motion::Free {
        rotation: DQuat::from_rotation_x(0.5),
        translation: DVec3::X,
    };
    let c = d
        .add_body_copy("Körper kopieren/einfügen 1", &[hole])
        .unwrap();
    let m = d
        .add_feature("Verschieben 1", moved(&[body(c)], motion))
        .unwrap();
    let kind = scaled(&[body(m)], PointRef::Origin, ScaleFactors::Uniform(2.0));
    let s = d.add_feature("Maßstab 1", kind).unwrap();
    let r = d
        .add_feature("Entfernen", FeatureKind::RemoveBody { body: hole })
        .unwrap();
    // Speichern, laden und wieder speichern: gleich.
    let text = roundtrip(&d);
    assert_eq!(format_of(&text), 47);
    let back = decode_version(&text, "v").unwrap();
    let back = Document::from_snapshot(back, 0.05).unwrap();
    for f in back.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
    }
    let threads = cosmetic_threads(&back);
    assert_eq!(threads, cosmetic_threads(&d));
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].body, body(s));

    for id in [r, s, m, c] {
        d.delete(id).unwrap();
    }
    assert_eq!(required_format(&d.snapshot()), 46);
}
