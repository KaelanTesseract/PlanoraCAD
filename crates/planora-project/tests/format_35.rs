//! Dateiformat 35 (TP 5a Extrudieren, Task 2): die Optionen einer Extrusion (`optionen`) und
//! Flächen oder Kurven als Profil (`flaechen`, `kurven`). Nur ein Dokument, das davon etwas
//! nutzt, wird mit Format 35 geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::*;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::ProfileRef;
use planora_sketch::model::Sketch;
use std::path::Path;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

fn face(origin: u64, role: &str) -> FaceRef {
    FaceRef {
        origin,
        role: role.into(),
        hint: DVec3::new(1.0, 2.0, 3.0),
    }
}

fn edge(origin: u64) -> EdgeRef {
    EdgeRef {
        a: face(origin, "top"),
        b: face(origin, "front"),
        hint: DVec3::new(0.5, 0.0, 10.0),
    }
}

/// Quader (1), Konstruktionsebene (2), Skizze mit Quadrat (3).
struct Base {
    doc: Document,
    cube: FeatureId,
    plane: FeatureId,
    sketch: FeatureId,
    refs: Vec<ProfileRef>,
}

fn base() -> Base {
    let mut doc = Document::new();
    let cube = doc
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(5.0, 5.0, 5.0),
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let plane = doc
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 3.0,
                to: None,
            })),
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(10.0, 10.0))
        .unwrap();
    let refs = sk.profiles().refs;
    let sketch = doc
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
    Base {
        doc,
        cube,
        plane,
        sketch,
        refs,
    }
}

impl Base {
    fn extrude(&mut self, name: &str, options: Option<ExtrudeOptions>) -> FeatureId {
        self.doc
            .add_feature(
                name,
                FeatureKind::Extrude {
                    sketch: self.sketch,
                    profiles: ProfileSel::Refs(self.refs.clone()),
                    height: 5.0,
                    taper: 0.0,
                    options: options.map(Box::new),
                },
            )
            .unwrap()
    }
}

/// Die Dateien der Extrusionen: JSON-Objekt der Art.
fn arts(v: &serde_json::Value) -> Vec<&serde_json::Value> {
    v["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["art"])
        .filter(|a| a["typ"] == "extrusion")
        .collect()
}

#[test]
fn newest_format_is_35() {
    assert_eq!(FORMAT_VERSION, 54);
}

#[test]
fn options_none_keeps_the_old_format_and_has_no_field() {
    let mut b = base();
    b.extrude("Extrusion 1", None);
    let snap = b.doc.snapshot();
    assert!(required_format(&snap) < 35);
    let text = encode_version(&snap).unwrap();
    assert!(format_of(&text) < 35);
    // (`kurven` steht auch in der Skizze, darum nur die Art der Extrusion prüfen.)
    let v = value(&text);
    for art in arts(&v) {
        for key in ["optionen", "flaechen", "kurven"] {
            assert!(art.get(key).is_none(), "{key}: {art}");
        }
    }
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn options_with_only_defaults_are_written_like_none() {
    let mut plain = base();
    plain.extrude("Extrusion 1", None);
    let want = encode_version(&plain.doc.snapshot()).unwrap();

    let mut b = base();
    b.extrude("Extrusion 1", Some(ExtrudeOptions::default()));
    let snap = b.doc.snapshot();
    assert!(required_format(&snap) < 35);
    assert_eq!(encode_version(&snap).unwrap(), want);
}

#[test]
fn extrude_options_need_format_35() {
    let mut b = base();
    b.extrude(
        "Extrusion 1",
        Some(ExtrudeOptions {
            op: BodyOp::Join,
            participants: Participants::Auto,
            ..Default::default()
        }),
    );
    let snap = b.doc.snapshot();
    assert_eq!(required_format(&snap), 35);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 35);
    let v = value(&text);
    let o = &arts(&v)[0]["optionen"];
    // Nur Abweichungen von der Vorgabe stehen in der Datei.
    assert_eq!(
        o,
        &serde_json::json!({"operation": "verbinden", "automatisch": true})
    );
}

#[test]
fn faces_and_curves_as_profile_need_format_35() {
    let mut b = base();
    let cube = b.cube;
    let faces = b
        .doc
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![face(cube.0, "top"), face(cube.0, "front")]),
                height: 2.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let curves = b
        .doc
        .add_feature(
            "Extrusion 2",
            FeatureKind::Extrude {
                sketch: b.sketch,
                profiles: ProfileSel::Curves(vec![
                    planora_sketch::CurveId::from_index(0),
                    planora_sketch::CurveId::from_index(2),
                ]),
                height: 2.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let snap = b.doc.snapshot();
    assert_eq!(required_format(&snap), 35);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 35);
    let v = value(&text);
    let a = arts(&v);
    assert_eq!(a[0]["flaechen"].as_array().unwrap().len(), 2);
    assert_eq!(a[1]["kurven"], serde_json::json!([0, 2]));
    assert!(a[0].get("profil").is_none() && a[0].get("profile").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    for id in [faces, curves] {
        let before = &snap.features.iter().find(|f| f.id == id).unwrap().kind;
        let after = &back.features.iter().find(|f| f.id == id).unwrap().kind;
        assert_eq!(before, after);
    }
}

/// Dokument mit je einer Extrusion pro Variante jedes Enums (jede mindestens einmal).
fn every_variant() -> Base {
    let mut b = base();
    let cube = b.cube;
    let cube0 = BodyRef {
        feature: cube,
        index: 0,
    };
    b.extrude(
        "A",
        Some(ExtrudeOptions {
            start: ExtrudeStart::Offset(2.5),
            op: BodyOp::Join,
            participants: Participants::Fixed(vec![cube0]),
            ..Default::default()
        }),
    );
    b.extrude(
        "B",
        Some(ExtrudeOptions {
            start: ExtrudeStart::Object(PlaneBase::Plane(b.plane)),
            extent: Extent::ToObject {
                target: ExtentTarget::Base(PlaneBase::Face(face(cube.0, "top"))),
                extend: ExtendMode::AdjacentFaces,
                offset: 0.75,
            },
            direction: ExtrudeDirection2::TwoSides(Side2 {
                extent: Extent::ToObject {
                    target: ExtentTarget::Vertex(VertexRef {
                        edge: edge(cube.0),
                        end: true,
                    }),
                    extend: ExtendMode::SelectedFace,
                    offset: -1.0,
                },
                distance: 4.0,
                taper: 6.0,
            }),
            thin: Some(Thin {
                thickness: 1.5,
                location: WallLocation::Side2,
                tangent_chain: true,
            }),
            op: BodyOp::Cut,
            participants: Participants::Auto,
            merge_faces: false,
            merge_whole: false,
        }),
    );
    b.extrude(
        "C",
        Some(ExtrudeOptions {
            start: ExtrudeStart::Object(PlaneBase::Standard(StandardPlane::XZ)),
            extent: Extent::All { flip: true },
            // Symmetrisch gibt es nur mit Abstand (Handtest D2); hier Eine Seite.
            direction: ExtrudeDirection2::OneSide,
            thin: Some(Thin {
                thickness: 0.5,
                location: WallLocation::Center,
                tangent_chain: false,
            }),
            op: BodyOp::Intersect,
            participants: Participants::Fixed(vec![
                cube0,
                BodyRef {
                    feature: cube,
                    index: BodyRef::LOST_INDEX,
                },
            ]),
            merge_faces: false,
            merge_whole: false,
        }),
    );
    b.extrude(
        "D",
        Some(ExtrudeOptions {
            start: ExtrudeStart::Object(PlaneBase::Face(face(cube.0, "front"))),
            extent: Extent::ToObject {
                target: ExtentTarget::Base(PlaneBase::Standard(StandardPlane::YZ)),
                extend: ExtendMode::SelectedFace,
                offset: 0.0,
            },
            direction: ExtrudeDirection2::TwoSides(Side2 {
                extent: Extent::All { flip: false },
                distance: 1.0,
                taper: 0.0,
            }),
            thin: Some(Thin {
                thickness: 2.0,
                location: WallLocation::Side1,
                tangent_chain: false,
            }),
            ..Default::default()
        }),
    );
    b.extrude(
        "E",
        Some(ExtrudeOptions {
            direction: ExtrudeDirection2::Symmetric { full_length: true },
            ..Default::default()
        }),
    );
    b
}

#[test]
fn format_35_roundtrip_keeps_every_field() {
    let b = every_variant();
    let snap = b.doc.snapshot();
    assert_eq!(required_format(&snap), 35);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 35);
    let back = decode_version(&text, "x.json").unwrap();
    // Bytegleich beim zweiten Schreiben.
    assert_eq!(encode_version(&back).unwrap(), text);
    // Jede Extrusion kommt mit gleichen Optionen zurück.
    let mut checked = 0;
    for f in &snap.features {
        if !matches!(f.kind, FeatureKind::Extrude { .. }) {
            continue;
        }
        let after = back.features.iter().find(|g| g.id == f.id).unwrap();
        assert_eq!(f.kind, after.kind, "{}", f.name);
        checked += 1;
    }
    assert_eq!(checked, 5);
    // Und das Dokument lässt sich daraus wieder aufbauen.
    let d2 = Document::from_snapshot(back, 0.05).unwrap();
    d2.check_invariants().unwrap();
}

#[test]
fn formulas_for_the_new_fields_round_trip() {
    let mut b = base();
    let e = b.extrude(
        "Extrusion 1",
        Some(ExtrudeOptions {
            start: ExtrudeStart::Offset(2.0),
            thin: Some(Thin {
                thickness: 1.0,
                location: WallLocation::Side1,
                tangent_chain: false,
            }),
            ..Default::default()
        }),
    );
    b.doc
        .update_with_formulas(
            e,
            |_| {},
            [
                (FieldKey::StartVersatz, "2 + 1".to_string()),
                (FieldKey::Wandstaerke, "1.5".to_string()),
            ]
            .into(),
        )
        .unwrap();
    let snap = b.doc.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 35);
    assert!(
        text.contains("startversatz") && text.contains("wandstaerke"),
        "{text}"
    );
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let f = back.features.iter().find(|f| f.id == e).unwrap();
    assert_eq!(f.formulas.get(&FieldKey::StartVersatz).unwrap(), "2 + 1");
    assert_eq!(field_value(&f.kind, FieldKey::StartVersatz), Some(3.0));
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn old_documents_stay_byte_identical() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut compared = 0;
    for dir in std::fs::read_dir(&root).unwrap().flatten() {
        let name = dir.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("fixtures") || name == "data") || !dir.path().is_dir() {
            continue;
        }
        for file in std::fs::read_dir(dir.path()).unwrap().flatten() {
            let path = file.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            // Der Checkout kann Zeilenenden in CRLF wandeln; verglichen wird mit LF.
            let text = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let shown = path.display();
            // Jede Datei muss sich laden lassen (keine ist absichtlich kaputt).
            let snap = decode_version(&text, "golden.json")
                .unwrap_or_else(|e| panic!("{shown} lässt sich nicht mehr laden: {e:?}"));
            let written = format_of(&text);
            // Das Format bleibt, was die Datei hat, und die Bytes sind gleich. Nur Dateien, die
            // schon vor Format 35 in einem kleineren Format geschrieben werden (die Nummer 11
            // gab es nur für Rückrollstellen), stehen mit ihrem erwarteten Format in der Liste.
            let required = u64::from(required_format(&snap));
            let expected = match name_of(&path).as_str() {
                "format11_zwei_stellen.json" => 1,
                _ => written,
            };
            assert_eq!(required, expected, "{shown}: Format");
            if required == written {
                assert_eq!(
                    encode_version(&snap).unwrap(),
                    text.trim_end_matches('\n'),
                    "{shown} nicht bytegleich"
                );
                compared += 1;
            }
        }
    }
    assert!(compared >= 21, "nur {compared} Golden-Dateien verglichen");
}

#[test]
fn a_header_newer_than_the_reader_is_rejected_with_the_known_message() {
    // Ein Leser mit FORMAT_VERSION kennt den Kopf `FORMAT_VERSION + 1` nicht: bekannte Meldung
    // „neuere Version“ (derselbe Weg, den ein Programm vor Format 35 für eine Datei in Format 35
    // geht).
    let mut b = base();
    b.extrude("Extrusion 1", None);
    let mut v = value(&encode_version(&b.doc.snapshot()).unwrap());
    v["format"] = (FORMAT_VERSION + 1).into();
    match load_err(&v) {
        ProjectError::TooNew { found, .. } => assert_eq!(found, FORMAT_VERSION + 1),
        e => panic!("{e:?}"),
    }
}

#[test]
fn an_old_file_with_the_new_fields_is_refused() {
    let b = every_variant();
    let text = encode_version(&b.doc.snapshot()).unwrap();
    let mut v = value(&text);
    v["format"] = 34.into();
    assert!(
        matches!(load_err(&v), ProjectError::Corrupt { .. }),
        "{:?}",
        load_err(&v)
    );
}

#[test]
fn a_profile_field_must_be_exactly_one() {
    let mut b = base();
    let cube = b.cube;
    b.doc
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![face(cube.0, "top")]),
                height: 2.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let mut v = value(&encode_version(&b.doc.snapshot()).unwrap());
    for f in v["features"].as_array_mut().unwrap() {
        if f["art"]["typ"] == "extrusion" {
            f["art"]["kurven"] = serde_json::json!([0]);
        }
    }
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
}

#[test]
fn invalid_numbers_in_the_options_are_refused() {
    let mut b = base();
    b.extrude(
        "Extrusion 1",
        Some(ExtrudeOptions {
            start: ExtrudeStart::Offset(2.0),
            ..Default::default()
        }),
    );
    let mut v = value(&encode_version(&b.doc.snapshot()).unwrap());
    for f in v["features"].as_array_mut().unwrap() {
        if f["art"]["typ"] == "extrusion" {
            f["art"]["optionen"]["start"]["abstand"] = serde_json::json!(1e300);
        }
    }
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
}

// --- TP 5a Task 6 Fix-Runde 2: gemerkte Körperkennungen ----------------------------------

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn move_body(d: &Document, m: FeatureId) -> BodyRef {
    match &d.feature(m).unwrap().kind {
        FeatureKind::Move { body, .. } => *body,
        k => panic!("{k:?}"),
    }
}

/// A, B, Ausschneiden mit `Auto` (trifft nur B), Verschieben M auf das Ergebnis; M unterdrückt,
/// dann rückt A unter das Werkzeug (M wird nicht gerechnet, nicht umgehängt).
fn keyed_document() -> (Document, [FeatureId; 4]) {
    let mut d = Document::new();
    let cube = |d: &mut Document, name: &str, at: DVec3| {
        d.add_feature(
            name,
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: at,
            },
        )
        .unwrap()
    };
    let a = cube(&mut d, "Quader 1", DVec3::new(50.0, 0.0, 0.0));
    let b = cube(&mut d, "Quader 2", DVec3::ZERO);
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sk.add_rectangle(DVec2::new(2.0, 2.0), DVec2::new(4.0, 4.0))
        .unwrap();
    let refs = sk.profiles().refs;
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
    let ext = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height: 30.0,
                taper: 0.0,
                options: Some(Box::new(ExtrudeOptions {
                    start: ExtrudeStart::Offset(-5.0),
                    op: BodyOp::Cut,
                    participants: Participants::Auto,
                    ..Default::default()
                })),
            },
        )
        .unwrap();
    let m = d
        .add_feature(
            "Verschieben 1",
            FeatureKind::Move {
                body: body(ext, 0),
                delta: DVec3::new(0.0, 0.0, 100.0),
            },
        )
        .unwrap();
    assert_eq!(d.feature(m).unwrap().status, FeatureStatus::Ok);
    d.set_suppressed(m, true).unwrap();
    d.update(a, |k| {
        if let FeatureKind::Box { origin, .. } = k {
            *origin = DVec3::new(1.0, 1.0, 0.0);
        }
    })
    .unwrap();
    (d, [a, b, ext, m])
}

/// Der stille Pfad aus der Nachprüfung über Speichern und Laden: Eingeschaltet folgt M weiter B.
#[test]
fn body_keys_round_trip_and_keep_the_later_ref_on_its_body() {
    let (d, [_, b, ext, m]) = keyed_document();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 35);
    let text = encode_version(&snap).unwrap();
    let v = value(&text);
    let saved = v["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == m.0)
        .unwrap();
    assert_eq!(saved["koerperkennungen"].as_array().unwrap().len(), 1);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(
        encode_version(&back).unwrap(),
        text,
        "bytegleich beim zweiten Schreiben"
    );
    let mut d2 = Document::from_snapshot(back, 0.05).unwrap();
    d2.set_suppressed(m, false).unwrap();
    assert_eq!(d2.feature(m).unwrap().status, FeatureStatus::Ok);
    assert_eq!(move_body(&d2, m), body(ext, 1), "M folgt B");
    assert_eq!(d2.body_key(body(m, 0)), d2.body_key(body(b, 0)));
}

#[test]
fn an_old_file_with_body_keys_is_refused() {
    let (d, _) = keyed_document();
    let text = encode_version(&d.snapshot()).unwrap();
    let mut v = value(&text);
    v["format"] = 34.into();
    // Nur die Kennungen sind neu: Optionen der Extrusion entfernen, damit genau sie greifen.
    for f in v["features"].as_array_mut().unwrap() {
        if let Some(a) = f["art"].as_object_mut() {
            a.remove("optionen");
        }
    }
    assert!(
        matches!(load_err(&v), ProjectError::Corrupt { .. }),
        "{:?}",
        load_err(&v)
    );
}
