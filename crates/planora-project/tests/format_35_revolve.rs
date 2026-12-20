//! Dateiformat 35 (TP 5b Drehen, Task 4): die Optionen einer Rotation (`optionen`). Nur ein
//! Dokument, das davon etwas nutzt, wird mit Format 35 geschrieben; alle anderen bleiben
//! bytegleich im alten Format.

use planora_feature::planes::{AxisRef, PlaneBase, StdAxis};
use planora_feature::*;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::{ProjectError, decode_version, encode_version, required_format};
use planora_sketch::model::Sketch;
use planora_sketch::{CurveId, ProfileRef};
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

/// Quader (1), Skizze mit Achslinie und Rechteck (2).
struct Base {
    doc: Document,
    cube: FeatureId,
    sketch: FeatureId,
    axis: CurveId,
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
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, -1.0).unwrap(),
        sk.add_point(0.0, 11.0).unwrap(),
    );
    let axis = sk.add_line(p, q).unwrap();
    sk.set_construction(axis, true).unwrap();
    sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(20.0, 10.0))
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
        sketch,
        axis,
        refs,
    }
}

impl Base {
    fn revolve(&mut self, name: &str, options: Option<RevolveOptions>) -> FeatureId {
        self.doc
            .add_feature(
                name,
                FeatureKind::Revolve {
                    sketch: self.sketch,
                    profiles: ProfileSel::Refs(self.refs.clone()),
                    axis: self.axis,
                    options: options.map(Box::new),
                },
            )
            .unwrap()
    }
}

/// Die Arten der Rotationen: JSON-Objekt der Art.
fn arts(v: &serde_json::Value) -> Vec<&serde_json::Value> {
    v["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["art"])
        .filter(|a| a["typ"] == "rotation")
        .collect()
}

#[test]
fn revolve_without_options_keeps_the_old_format_and_has_no_field() {
    let mut b = base();
    b.revolve("Rotation 1", None);
    let snap = b.doc.snapshot();
    assert!(required_format(&snap) < 35);
    let text = encode_version(&snap).unwrap();
    assert!(format_of(&text) < 35);
    let v = value(&text);
    let a = arts(&v);
    assert_eq!(a.len(), 1);
    for key in ["optionen", "flaechen", "kurven"] {
        assert!(a[0].get(key).is_none(), "{key}: {}", a[0]);
    }
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn revolve_options_with_only_defaults_are_written_like_none() {
    let mut plain = base();
    plain.revolve("Rotation 1", None);
    let want = encode_version(&plain.doc.snapshot()).unwrap();

    let mut b = base();
    b.revolve("Rotation 1", Some(RevolveOptions::default()));
    let snap = b.doc.snapshot();
    assert!(required_format(&snap) < 35);
    assert_eq!(encode_version(&snap).unwrap(), want);

    // Bei voller Drehung gelten Richtung und Winkel nicht: Geisterwerte ändern nichts.
    let mut ghost = base();
    ghost.revolve(
        "Rotation 1",
        Some(RevolveOptions {
            direction: RevolveDirection::Symmetric,
            angle: 90.0,
            ..Default::default()
        }),
    );
    let snap = ghost.doc.snapshot();
    assert!(required_format(&snap) < 35);
    assert_eq!(encode_version(&snap).unwrap(), want);
}

#[test]
fn revolve_options_need_format_35() {
    let mut b = base();
    b.revolve(
        "Rotation 1",
        Some(RevolveOptions {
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
    // Nur Abweichungen von der Vorgabe stehen in der Datei.
    assert_eq!(
        arts(&v)[0]["optionen"],
        serde_json::json!({"operation": "verbinden", "automatisch": true})
    );

    let mut c = base();
    c.revolve(
        "Rotation 1",
        Some(RevolveOptions {
            project_axis: false,
            extent: RevolveExtent::Angle,
            angle: 90.0,
            ..Default::default()
        }),
    );
    let v = value(&encode_version(&c.doc.snapshot()).unwrap());
    assert_eq!(
        arts(&v)[0]["optionen"],
        serde_json::json!({"projizieren": false, "grenze": {"typ": "winkel"}, "winkel": 90.0})
    );
}

#[test]
fn faces_as_revolve_profile_need_format_35() {
    let mut b = base();
    let cube = b.cube;
    let faces = b
        .doc
        .add_feature(
            "Rotation 1",
            FeatureKind::Revolve {
                sketch: cube,
                profiles: ProfileSel::Faces(vec![face(cube.0, "top")]),
                axis: b.axis,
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
    assert_eq!(a[0]["flaechen"].as_array().unwrap().len(), 1);
    assert!(a[0].get("optionen").is_none());
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    let before = &snap.features.iter().find(|f| f.id == faces).unwrap().kind;
    let after = &back.features.iter().find(|f| f.id == faces).unwrap().kind;
    assert_eq!(before, after);
}

/// Dokument mit je einer Rotation pro Variante jedes Enums (jede mindestens einmal).
fn every_variant() -> Base {
    let mut b = base();
    let cube = b.cube;
    let sketch = b.sketch;
    let body = BodyRef {
        feature: cube,
        index: 0,
    };
    let plane = b
        .doc
        .add_feature(
            "Ebene 1",
            FeatureKind::Plane(planora_feature::planes::PlaneFeature::new(
                planora_feature::planes::PlaneDef::Offset {
                    base: PlaneBase::Standard(StandardPlane::XY),
                    distance: 3.0,
                    to: None,
                },
            )),
        )
        .unwrap();
    // A: Ursprungsachse, nicht projiziert, Winkel, Verbinden mit automatischen Körpern.
    b.revolve(
        "Rotation A",
        Some(RevolveOptions {
            axis: Some(RevolveAxisRef::Axis(AxisRef::Standard(StdAxis::Z))),
            project_axis: false,
            extent: RevolveExtent::Angle,
            angle: 90.0,
            op: BodyOp::Join,
            participants: Participants::Auto,
            ..Default::default()
        }),
    );
    // B: Körperkante, Ziel eine Ebene, Ausschneiden mit festem Körper.
    b.revolve(
        "Rotation B",
        Some(RevolveOptions {
            axis: Some(RevolveAxisRef::Axis(AxisRef::Edge(edge(cube.0)))),
            extent: RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Plane(plane))),
            op: BodyOp::Cut,
            participants: Participants::Fixed(vec![body]),
            ..Default::default()
        }),
    );
    // C: Skizzenlinie, negativer Winkel, zwei Seiten mit Winkel, Schnittmenge.
    b.revolve(
        "Rotation C",
        Some(RevolveOptions {
            axis: Some(RevolveAxisRef::Axis(AxisRef::SketchLine {
                sketch,
                curve: b.axis,
            })),
            extent: RevolveExtent::Angle,
            angle: -45.0,
            direction: RevolveDirection::TwoSides(RevolveSide2 {
                extent: RevolveExtent::Angle,
                angle: 30.0,
            }),
            op: BodyOp::Intersect,
            participants: Participants::Fixed(vec![BodyRef {
                feature: cube,
                index: BodyRef::LOST_INDEX,
            }]),
            ..Default::default()
        }),
    );
    // D: Zylinderfläche, Ziel ein Eckpunkt, zwei Seiten mit Ziel eine Fläche.
    b.revolve(
        "Rotation D",
        Some(RevolveOptions {
            axis: Some(RevolveAxisRef::CylinderFace(face(cube.0, "side"))),
            extent: RevolveExtent::ToObject(ExtentTarget::Vertex(VertexRef {
                edge: edge(cube.0),
                end: true,
            })),
            direction: RevolveDirection::TwoSides(RevolveSide2 {
                extent: RevolveExtent::ToObject(ExtentTarget::Base(PlaneBase::Face(face(
                    cube.0, "top",
                )))),
                angle: 0.0,
            }),
            ..Default::default()
        }),
    );
    // E: symmetrisch mit Winkel.
    b.revolve(
        "Rotation E",
        Some(RevolveOptions {
            extent: RevolveExtent::Angle,
            angle: 120.0,
            direction: RevolveDirection::Symmetric,
            ..Default::default()
        }),
    );
    // F: volle Drehung, nur mit Operation.
    b.revolve(
        "Rotation F",
        Some(RevolveOptions {
            op: BodyOp::Cut,
            participants: Participants::Auto,
            ..Default::default()
        }),
    );
    b
}

#[test]
fn format_35_revolve_roundtrip_keeps_every_field() {
    let b = every_variant();
    let snap = b.doc.snapshot();
    assert_eq!(required_format(&snap), 35);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 35);
    let back = decode_version(&text, "x.json").unwrap();
    // Bytegleich beim zweiten Schreiben.
    assert_eq!(encode_version(&back).unwrap(), text);
    // Jede Rotation kommt mit gleichen Optionen zurück.
    let mut checked = 0;
    for f in &snap.features {
        if !matches!(f.kind, FeatureKind::Revolve { .. }) {
            continue;
        }
        let after = back.features.iter().find(|g| g.id == f.id).unwrap();
        assert_eq!(f.kind, after.kind, "{}", f.name);
        checked += 1;
    }
    assert_eq!(checked, 6);
    // Die Zylinderfläche steht als Achsart in der Datei.
    let v = value(&text);
    let kinds: Vec<_> = arts(&v)
        .into_iter()
        .filter_map(|a| a["optionen"]["achse"]["typ"].as_str())
        .collect();
    assert_eq!(
        kinds,
        ["standard", "kante", "skizzenlinie", "zylinderflaeche"]
    );
    // Und das Dokument lässt sich daraus wieder aufbauen.
    let d2 = Document::from_snapshot(back, 0.05).unwrap();
    d2.check_invariants().unwrap();
}

#[test]
fn formulas_for_the_angles_round_trip() {
    let mut b = base();
    let r = b.revolve(
        "Rotation 1",
        Some(RevolveOptions {
            extent: RevolveExtent::Angle,
            angle: 10.0,
            direction: RevolveDirection::TwoSides(RevolveSide2 {
                extent: RevolveExtent::Angle,
                angle: 20.0,
            }),
            ..Default::default()
        }),
    );
    let mut snap = b.doc.snapshot();
    let f = snap.features.iter_mut().find(|f| f.id == r).unwrap();
    f.formulas.insert(FieldKey::Winkel2, "2 * 15".into());
    let d = Document::from_snapshot(snap, 0.05).unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 35);
    let text = encode_version(&snap).unwrap();
    assert!(text.contains("winkel2"));
    let back = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.05).unwrap();
    assert_eq!(
        field_value(&back.feature(r).unwrap().kind, FieldKey::Winkel2),
        Some(30.0)
    );
}

fn name_of(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn old_documents_stay_byte_identical() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let (mut compared, mut with_rotation) = (0, 0);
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
            let snap = decode_version(&text, "golden.json")
                .unwrap_or_else(|e| panic!("{shown} lässt sich nicht mehr laden: {e:?}"));
            let written = format_of(&text);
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
                if snap
                    .features
                    .iter()
                    .any(|f| matches!(f.kind, FeatureKind::Revolve { .. }))
                {
                    with_rotation += 1;
                }
            }
        }
    }
    assert!(compared >= 21, "nur {compared} Golden-Dateien verglichen");
    assert!(with_rotation >= 1, "keine Golden-Datei mit Rotation");
}

#[test]
fn an_old_file_with_revolve_options_is_refused() {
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
fn invalid_numbers_in_the_revolve_options_are_refused() {
    let mut b = base();
    b.revolve(
        "Rotation 1",
        Some(RevolveOptions {
            extent: RevolveExtent::Angle,
            angle: 90.0,
            direction: RevolveDirection::TwoSides(RevolveSide2 {
                extent: RevolveExtent::Angle,
                angle: 20.0,
            }),
            ..Default::default()
        }),
    );
    let good = value(&encode_version(&b.doc.snapshot()).unwrap());
    // Unendlich lässt sich in JSON nicht schreiben; ein zu großer Wert ist so ungültig wie NaN.
    for (path, bad) in [("winkel", 1e300), ("richtung.winkel", 1e300)] {
        let mut v = good.clone();
        for f in v["features"].as_array_mut().unwrap() {
            if f["art"]["typ"] == "rotation" {
                let o = &mut f["art"]["optionen"];
                match path {
                    "winkel" => o["winkel"] = serde_json::json!(bad),
                    _ => o["richtung"]["winkel"] = serde_json::json!(bad),
                }
            }
        }
        assert!(
            matches!(load_err(&v), ProjectError::Corrupt { .. }),
            "{path}: {:?}",
            load_err(&v)
        );
    }
}

/// Quader weit weg, dann Drehung 270° als neuer Körper und −90° mit Verbinden (füllt die Lücke);
/// `merge`: Merker „gleiche Flächen zusammenführen“.
fn ring_and_gap(merge: bool) -> Base {
    let mut b = base();
    let with = |op: BodyOp, angle: f64| RevolveOptions {
        op,
        extent: RevolveExtent::Angle,
        angle,
        participants: Participants::Auto,
        merge_faces: merge && op == BodyOp::Join,
        ..Default::default()
    };
    b.revolve("Rotation 1", Some(with(BodyOp::NewBody, 270.0)));
    b.revolve("Rotation 2", Some(with(BodyOp::Join, -90.0)));
    b
}

/// Flächenzahl des Körpers der Drehungen nach dem Laden aus `text`.
fn faces_after_load(text: &str) -> usize {
    let snap = decode_version(text, "x.json").unwrap();
    let d = Document::from_snapshot(snap, 0.05).unwrap();
    let bodies: Vec<_> = d
        .visible_bodies()
        .into_iter()
        .map(|v| v.body)
        .filter(|r| r.feature != FeatureId(1))
        .collect();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    d.body(bodies[0]).unwrap().faces.len()
}

#[test]
fn merge_marker_is_written_only_for_a_new_join_and_round_trips() {
    // Fix-Runde 1 (I1): Neue Verbinden-Schritte tragen den Merker in der Datei.
    let b = ring_and_gap(true);
    let text = encode_version(&b.doc.snapshot()).unwrap();
    assert_eq!(format_of(&text), 35);
    let v = value(&text);
    let a = arts(&v);
    assert!(a[0]["optionen"].get("flaechen_zusammenfuehren").is_none());
    assert_eq!(a[1]["optionen"]["flaechen_zusammenfuehren"], true);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
    // Die Rotationen kommen mit gleichen Optionen zurück (samt Merker).
    let kinds = |fs: &[SnapshotFeature]| -> Vec<FeatureKind> {
        fs.iter()
            .filter(|f| matches!(f.kind, FeatureKind::Revolve { .. }))
            .map(|f| f.kind.clone())
            .collect()
    };
    assert_eq!(kinds(&back.features), kinds(&b.doc.snapshot().features));
}

#[test]
fn an_older_file_without_the_marker_recomputes_without_merging() {
    // Fix-Runde 1 (I1): Eine Datei ohne Merker (geschrieben vor dem Zusammenführen) rechnet wie
    // bisher; erst der Merker führt die gleichen Flächen zusammen. Format 34 (Release) kennt
    // kein Verbinden (`optionen` brauchen Format 35, siehe `an_old_file_with_revolve_options_is_refused`).
    let old = encode_version(&ring_and_gap(false).doc.snapshot()).unwrap();
    assert!(!old.contains("flaechen_zusammenfuehren"));
    let new = encode_version(&ring_and_gap(true).doc.snapshot()).unwrap();
    let (before, after) = (faces_after_load(&old), faces_after_load(&new));
    // Wie vor dem Zusammenführen gerechnet: dieselbe Flächenzahl wie das Dokument ohne Merker.
    let doc = ring_and_gap(false).doc;
    let direct: Vec<_> = doc
        .visible_bodies()
        .into_iter()
        .map(|v| v.body)
        .filter(|r| r.feature != FeatureId(1))
        .collect();
    assert_eq!(before, doc.body(direct[0]).unwrap().faces.len());
    assert!(after < before, "{after} / {before}");
}

#[test]
fn new_body_with_a_stored_list_is_written_unchanged() {
    // TP 5c M3: Eine gespeicherte Beteiligtenliste bei „Neuer Körper“ bleibt in der Datei; sie
    // wird beim Lesen und Schreiben nicht normalisiert (bytegleich), bindet aber nicht mehr an
    // den Quader (siehe `new_body_does_not_depend_on_a_stored_participant_list`).
    let mut b = base();
    let list = Participants::Fixed(vec![BodyRef {
        feature: b.cube,
        index: 0,
    }]);
    b.revolve(
        "Rotation 1",
        Some(RevolveOptions {
            op: BodyOp::NewBody,
            extent: RevolveExtent::Angle,
            angle: 90.0,
            participants: list.clone(),
            ..Default::default()
        }),
    );
    let text = encode_version(&b.doc.snapshot()).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    let kept = back
        .features
        .iter()
        .find_map(|f| match &f.kind {
            FeatureKind::Revolve {
                options: Some(o), ..
            } => Some(o.participants.clone()),
            _ => None,
        })
        .expect("Drehung mit Optionen");
    assert_eq!(kept, list);
    assert_eq!(encode_version(&back).unwrap(), text);
}
