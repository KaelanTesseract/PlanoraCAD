//! Dateiformat 36 (TP 5c Task 7): Konstruktionsachsen und die Bezüge darauf. Nur ein Dokument mit
//! einer Achse wird mit Format 36 geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_drawing::BodyKey;
use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis};
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::CurveId;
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

/// Gleiche Art; bei Skizzen zählen Ebene und Kopien (die Änderungszahl der Skizze nicht).
fn same_kind(a: &FeatureKind, b: &FeatureKind) -> bool {
    match (a, b) {
        (FeatureKind::Sketch(x), FeatureKind::Sketch(y)) => {
            x.plane == y.plane && x.copies == y.copies
        }
        _ => a == b,
    }
}

fn axis(def: AxisDef) -> FeatureKind {
    FeatureKind::Axis(AxisFeature { def })
}

/// Quader (1), Zylinder (2) und Skizze mit einer Linie (3).
fn base() -> (Document, FeatureId, FeatureId, FeatureId) {
    let mut d = Document::new();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::new(10.0, 10.0, 10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let cyl = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 10.0,
                origin: DVec3::new(30.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(5.0, 0.0).unwrap(),
    );
    sk.add_line(p, q).unwrap();
    let sketch = d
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
    (d, cube, cyl, sketch)
}

fn xy_xz() -> AxisDef {
    AxisDef::TwoPlanes(
        PlaneBase::Standard(StandardPlane::XY),
        PlaneBase::Standard(StandardPlane::XZ),
    )
}

#[test]
fn document_without_axis_keeps_its_format() {
    let (mut d, _, _, _) = base();
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(PlaneFeature {
            def: PlaneDef::Angle {
                axis: AxisRef::Standard(StdAxis::X),
                angle: 30.0,
            },
        }),
    )
    .unwrap();
    let snap = d.snapshot();
    assert!(required_format(&snap) <= 35);
    let text = encode_version(&snap).unwrap();
    assert!(format_of(&text) <= 35);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn axis_needs_format_36() {
    assert_eq!(FORMAT_VERSION, 36);
    let (mut d, _, _, _) = base();
    d.add_feature("Achse 1", axis(xy_xz())).unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 36);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 36);
    let v = value(&text);
    let art = &v["features"][3]["art"];
    assert_eq!(art["typ"], "konstruktionsachse");
    assert_eq!(art["art"], "zwei_ebenen");
}

#[test]
fn format_36_roundtrip_keeps_every_axis_kind() {
    let (mut d, cube, cyl, sketch) = base();
    let defs = [
        AxisDef::Revolved(face(cyl.0, "side")),
        AxisDef::PerpAtPoint {
            face: face(cube.0, "top"),
            at: DVec3::new(1.5, 2.5, 10.0),
        },
        xy_xz(),
        AxisDef::TwoPoints(
            PointRef::Origin,
            PointRef::EdgeEnd {
                edge: edge(cube.0),
                end: true,
            },
        ),
        AxisDef::Edge(AxisEdgeRef::Body(edge(cube.0))),
        AxisDef::Edge(AxisEdgeRef::Sketch {
            sketch,
            curve: CurveId::from_index(0),
        }),
        AxisDef::PerpToFace {
            plane: PlaneBase::Face(face(cube.0, "top")),
            point: PointRef::SketchPoint {
                sketch,
                point: planora_sketch::PointId::from_index(1),
            },
        },
    ];
    for (n, def) in defs.iter().enumerate() {
        d.add_feature(format!("Achse {}", n + 1), axis(def.clone()))
            .unwrap();
    }
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 36);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features.len(), snap.features.len());
    for (a, b) in back.features.iter().zip(&snap.features) {
        assert!(same_kind(&a.kind, &b.kind), "{}", b.name);
    }
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn construction_axis_references_roundtrip() {
    let (mut d, _, _, sketch) = base();
    let a = d.add_feature("Achse 1", axis(xy_xz())).unwrap();
    // Ebene unter Winkel
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(PlaneFeature {
            def: PlaneDef::Angle {
                axis: AxisRef::Construction(a),
                angle: 45.0,
            },
        }),
    )
    .unwrap();
    // Drehen-Optionen
    d.add_feature(
        "Rotation 1",
        FeatureKind::Revolve {
            sketch,
            profiles: ProfileSel::Index(0),
            axis: CurveId::from_index(0),
            options: Some(Box::new(RevolveOptions {
                axis: Some(RevolveAxisRef::Axis(AxisRef::Construction(a))),
                ..Default::default()
            })),
        },
    )
    .unwrap();
    // Rotationsprofil einer Skizze
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(5.0, 0.0).unwrap(),
    );
    let line = sk.add_line(p, q).unwrap();
    d.add_feature(
        "Skizze 2",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![EdgeCopy::new(
                line,
                CopySource::SpunProfile(SpunSpec {
                    selection: SpunSelection::Bodies(vec![]),
                    axis: SpunAxis::Ref(AxisRef::Construction(a)),
                    tolerance: 0.1,
                    flip: false,
                }),
            )],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap();
    // Zugrichtung einer Entformungs- und einer Zugänglichkeitsanalyse
    let keys = vec![BodyKey {
        feature: 1,
        index: 0,
    }];
    d.add_draft(DraftDef::new(
        keys.clone(),
        PullDirection {
            reference: DirectionRef::ConstructionAxis(a),
            flip: true,
        },
    ));
    d.add_accessibility(AccessibilityDef::new(
        keys,
        DirectionRef::ConstructionAxis(a),
    ));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 36);
    let text = encode_version(&snap).unwrap();
    let back = decode_version(&text, "x.json").unwrap();
    for (x, y) in back.features.iter().zip(&snap.features) {
        assert!(same_kind(&x.kind, &y.kind), "{}", y.name);
    }
    assert_eq!(back.materials, snap.materials);
    assert_eq!(encode_version(&back).unwrap(), text);
    // Die Bezüge stehen als eigene Schlüssel in der Datei.
    let v = value(&text);
    let flat = v.to_string();
    // Achse selbst, Ebene unter Winkel, Drehoptionen und Drehprofil; die Zugrichtungen stehen als
    // eigener Schlüssel (unten).
    assert_eq!(
        flat.matches(r#""typ":"konstruktionsachse""#).count(),
        4,
        "{flat}"
    );
    assert_eq!(
        v["materialien"]["entformungen"][0]["richtung"]["konstruktionsachse"],
        a.0
    );
    assert_eq!(
        v["materialien"]["zugaenglichkeiten"][0]["richtung"]["konstruktionsachse"],
        a.0
    );
}

/// Alle Dateien unter den vorhandenen Format-Testdaten; `exact` ist `true` für die Ordner, deren
/// Dateien schon bisher Byte für Byte zurückgeschrieben werden.
fn old_files() -> Vec<(String, String, bool)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&root).unwrap() {
        let dir = entry.unwrap().path();
        let n = dir.file_name().unwrap().to_string_lossy().to_string();
        if !dir.is_dir() || !(n == "data" || n == "step_fixtures" || n.starts_with("fixtures")) {
            continue;
        }
        let exact =
            ["data", "step_fixtures", "fixtures", "fixtures_format18"].contains(&n.as_str());
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        for p in files {
            out.push((
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"),
                exact,
            ));
        }
    }
    assert!(out.len() >= 14, "{}", out.len());
    out
}

#[test]
fn old_documents_stay_byte_identical() {
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) < 36, "{name}");
        if exact {
            assert_eq!(format_of(&back), format_of(text), "{name}");
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn an_old_file_with_an_axis_is_refused() {
    let (mut d, _, _, _) = base();
    let a = d.add_feature("Achse 1", axis(xy_xz())).unwrap();
    let text = encode_version(&d.snapshot()).unwrap();
    let mut v = value(&text);
    v["format"] = 35.into();
    let e = load_err(&v);
    assert!(
        e.to_string().contains(&planora_i18n::tr!(
            "proj-since-format",
            what = planora_i18n::tr!("proj-l-axes"),
            format = "36"
        )),
        "{e}"
    );

    // Auch ein Bezug auf eine Achse (Ebene unter Winkel) braucht Format 36.
    d.add_feature(
        "Ebene 1",
        FeatureKind::Plane(PlaneFeature {
            def: PlaneDef::Angle {
                axis: AxisRef::Construction(a),
                angle: 10.0,
            },
        }),
    )
    .unwrap();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 35.into();
    // Ohne die Achse selbst bleibt nur der Bezug.
    let features = v["features"].as_array_mut().unwrap();
    features.retain(|f| f["art"]["typ"] != "konstruktionsachse");
    let e = load_err(&v);
    assert!(
        e.to_string().contains(&planora_i18n::tr!(
            "proj-since-format",
            what = planora_i18n::tr!("proj-l-axes"),
            format = "36"
        )),
        "{e}"
    );
}

#[test]
fn invalid_numbers_in_an_axis_are_refused() {
    let (mut d, cube, _, _) = base();
    d.add_feature(
        "Achse 1",
        axis(AxisDef::PerpAtPoint {
            face: face(cube.0, "top"),
            at: DVec3::new(1.0, 2.0, 10.0),
        }),
    )
    .unwrap();
    let base_v = value(&encode_version(&d.snapshot()).unwrap());
    assert_eq!(base_v["features"][3]["art"]["art"], "senkrecht_an_punkt");
    // NaN und unendlich lassen sich in JSON nicht schreiben: `null` ist beschädigt, eine zu
    // große Zahl liegt außerhalb des Rechenbereichs.
    for bad in [
        serde_json::Value::Null,
        1e300.into(),
        (-1e300).into(),
        serde_json::Value::String("NaN".into()),
    ] {
        let mut v = base_v.clone();
        v["features"][3]["art"]["punkt"][1] = bad.clone();
        load_err(&v);
    }
    // Im Speicher wird ein nicht endlicher Punkt gar nicht erst als Zahl geschrieben.
    let mut d2 = Document::new();
    let b = d2
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let r = d2.add_feature(
        "Achse 1",
        axis(AxisDef::PerpAtPoint {
            face: face(b.0, "top"),
            at: DVec3::new(f64::NAN, 0.0, 0.0),
        }),
    );
    if r.is_ok() {
        encode_version(&d2.snapshot()).unwrap_err();
    }
}

/// Skizze mit einem Drehprofil um die Achse `a` (schwacher Bezug, hält die Achse nicht fest).
fn spun_sketch(a: FeatureId) -> FeatureKind {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(5.0, 0.0).unwrap(),
    );
    let line = sk.add_line(p, q).unwrap();
    FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![EdgeCopy::new(
            line,
            CopySource::SpunProfile(SpunSpec {
                selection: SpunSelection::Bodies(vec![]),
                axis: SpunAxis::Ref(AxisRef::Construction(a)),
                tolerance: 0.1,
                flip: false,
            }),
        )],
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

#[test]
fn a_dangling_spun_axis_reference_is_still_saved_and_loaded() {
    let (mut d, _, _, _) = base();
    let a = d.add_feature("Achse 1", axis(xy_xz())).unwrap();
    d.add_feature("Skizze 2", spun_sketch(a)).unwrap();
    // Die Achse ist nur ein schwacher Bezug der Skizze und lässt sich löschen.
    d.delete(a).unwrap();
    let snap = d.snapshot();
    assert!(
        !snap
            .features
            .iter()
            .any(|f| matches!(f.kind, FeatureKind::Axis(_)))
    );
    assert_eq!(required_format(&snap), 36);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 36);
    let back = decode_version(&text, "x.json").unwrap();
    let last = back.features.last().unwrap();
    assert!(same_kind(&last.kind, &spun_sketch(a)));
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn a_dangling_pull_direction_is_still_saved_and_loaded() {
    let (mut d, _, _, _) = base();
    let a = d.add_feature("Achse 1", axis(xy_xz())).unwrap();
    let keys = vec![BodyKey {
        feature: 1,
        index: 0,
    }];
    d.add_draft(DraftDef::new(
        keys.clone(),
        PullDirection {
            reference: DirectionRef::ConstructionAxis(a),
            flip: false,
        },
    ));
    d.add_accessibility(AccessibilityDef::new(
        keys,
        DirectionRef::ConstructionAxis(a),
    ));
    d.delete(a).unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 36);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 36);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.materials, snap.materials);
}
