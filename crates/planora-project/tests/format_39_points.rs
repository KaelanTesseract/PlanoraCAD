//! Dateiformat 39 (TP 7 Etappe 2 Task 4): Konstruktionspunkte und die Bezüge darauf. Nur ein
//! Dokument mit einem Punkt oder einem Punktbezug in einer Ebene oder Achse wird mit Format 39
//! geschrieben; alle anderen bleiben bytegleich im alten Format, auch die Platzhalter
//! „Konstruktionspunkt“ beim Einbeziehen aus Format 20.

use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PlaneSize, PointRef,
    StdAxis, UvDirection,
};
use planora_feature::points::{CenterRef, PointDef, PointFeature};
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::model::Sketch;
use planora_sketch::{CurveId, PointId};

/// Format-38-Probe mit allen Ebeneninhalten aus Format 38, Achsen durch Punkte und einer Skizze
/// mit dem alten Platzhalter „Konstruktionspunkt“ (Format 20), geschrieben vom Stand vor
/// Format 39.
const PROBE_38: &str = include_str!("probe_format38/ebenen_punktplatzhalter.json");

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

fn plane(def: PlaneDef) -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(def))
}

fn point(def: PointDef) -> FeatureKind {
    FeatureKind::Point(PointFeature { def })
}

fn xy() -> PlaneBase {
    PlaneBase::Standard(StandardPlane::XY)
}

/// Skizze auf XY mit einer Linie und den Kopien `copies` (Ziel je ein eingezogener Punkt).
fn sketch_with(copies: Vec<CopySource>) -> FeatureKind {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(5.0, 0.0).unwrap(),
    );
    sk.add_line(p, q).unwrap();
    let mut out = Vec::new();
    for (k, source) in copies.into_iter().enumerate() {
        let ids = sk
            .add_included(&planora_sketch::helpers::Included::Point(DVec3::new(
                k as f64, 60.0, 0.0,
            )))
            .unwrap();
        out.push(EdgeCopy {
            target: CopyTarget::Point(ids.points[0]),
            source,
            piece: 0,
            of: 1,
        });
    }
    FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: out,
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

/// Quader (1), Zylinder (2) und Skizze mit einer Linie auf XY (3).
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
    let sketch = d.add_feature("Skizze 1", sketch_with(vec![])).unwrap();
    (d, cube, cyl, sketch)
}

/// Die Probe: Ebenen mit Inhalt aus Format 38 (Versatz, Größe, „Bis Objekt“, lotrecht, durch zwei
/// Kanten, entlang Pfad), eine Achse durch zwei Punkte, eine senkrecht zur Fläche und eine Skizze
/// mit dem alten Platzhalter „Konstruktionspunkt“ (Feature 99 gibt es nicht).
fn probe_38() -> Document {
    let (mut d, cube, cyl, sketch) = base();
    let a = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPoints(
                    PointRef::Origin,
                    PointRef::EdgeEnd {
                        edge: edge(cube.0),
                        end: true,
                    },
                ),
            }),
        )
        .unwrap();
    d.add_feature(
        "Achse 2",
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::PerpToFace {
                plane: xy(),
                point: PointRef::SketchPoint {
                    sketch,
                    point: PointId::from_index(1),
                },
            },
        }),
    )
    .unwrap();
    let mut versatz = PlaneFeature::new(PlaneDef::Offset {
        base: xy(),
        distance: 3.0,
        to: Some(PointRef::Origin),
    });
    versatz.offset = 1.5;
    versatz.size = PlaneSize::Extended;
    d.add_feature("Ebene 1", FeatureKind::Plane(versatz))
        .unwrap();
    let defs = [
        PlaneDef::Perpendicular {
            base: PerpBase::Curved(face(cyl.0, "side")),
            direction: UvDirection::V,
            distance: 4.0,
            reference: Some(PointRef::SketchPoint {
                sketch,
                point: PointId::from_index(0),
            }),
        },
        PlaneDef::TwoEdges {
            a: AxisRef::Construction(a),
            b: AxisRef::Edge(edge(cube.0)),
        },
        PlaneDef::AlongPath {
            path: PathRef::Edges(vec![
                AxisEdgeRef::Body(edge(cube.0)),
                AxisEdgeRef::Sketch {
                    sketch,
                    curve: CurveId::from_index(0),
                },
            ]),
            extent: PathExtent::ToObject(PointRef::Origin),
            value: 2.5,
            tangent_chain: true,
        },
    ];
    for (n, def) in defs.into_iter().enumerate() {
        d.add_feature(format!("Ebene {}", n + 2), plane(def))
            .unwrap();
    }
    d.add_feature(
        "Skizze 2",
        sketch_with(vec![CopySource::Include(IncludeRef::ConstructionPoint(
            FeatureId(99),
        ))]),
    )
    .unwrap();
    d
}

#[test]
fn format38_probe_stays_byte_identical() {
    let text = PROBE_38.replace("\r\n", "\n");
    let text = text.trim_end_matches('\n');
    assert_eq!(format_of(text), 38);
    let snap = decode_version(text, "probe.json").unwrap();
    assert_eq!(required_format(&snap), 38);
    assert_eq!(encode_version(&snap).unwrap(), text);
    // Die Probe entspricht dem Dokument, aus dem sie geschrieben wurde, und der Schreiber
    // schreibt es heute noch genauso.
    let built = probe_38().snapshot();
    assert_eq!(snap.features.len(), built.features.len());
    for (a, b) in snap.features.iter().zip(&built.features) {
        assert!(same_kind(&a.kind, &b.kind), "{}", b.name);
    }
    assert_eq!(required_format(&built), 38);
    assert_eq!(encode_version(&built).unwrap(), text);
}

#[test]
fn a_point_needs_format_39() {
    assert_eq!(FORMAT_VERSION, 54);
    let (mut d, _, _, _) = base();
    assert!(required_format(&d.snapshot()) < 39);
    d.add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 39);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 39);
    let art = &value(&text)["features"][3]["art"];
    assert_eq!(art["typ"], "konstruktionspunkt");
    assert_eq!(art["art"], "an_scheitelpunkt");
    assert_eq!(art["punkt"]["typ"], "ursprung");
}

/// Schreibt den Stand mit Format 39, liest ihn zurück und vergleicht Art für Art; liefert die
/// Datei. Der zweite Schreibvorgang muss bytegleich sein.
fn assert_39_roundtrip(snap: &Snapshot) -> String {
    assert_eq!(required_format(snap), 39);
    let text = encode_version(snap).unwrap();
    assert_eq!(format_of(&text), 39);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features.len(), snap.features.len());
    for (a, b) in back.features.iter().zip(&snap.features) {
        assert_eq!(a.id, b.id);
        assert!(same_kind(&a.kind, &b.kind), "{}: {:?}", b.name, a.kind);
    }
    assert_eq!(encode_version(&back).unwrap(), text);
    text
}

#[test]
fn every_point_method_roundtrips() {
    let (mut d, cube, cyl, sketch) = base();
    let first = d
        .add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    let ax = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPlanes(xy(), PlaneBase::Standard(StandardPlane::XZ)),
            }),
        )
        .unwrap();
    let pl = d
        .add_feature(
            "Ebene 1",
            plane(PlaneDef::Offset {
                base: xy(),
                distance: 5.0,
                to: None,
            }),
        )
        .unwrap();
    let defs: Vec<(PointDef, &str)> = vec![
        (
            PointDef::AtPoint(PointRef::EdgeEnd {
                edge: edge(cube.0),
                end: true,
            }),
            "an_scheitelpunkt",
        ),
        (
            PointDef::AtPoint(PointRef::SketchPoint {
                sketch,
                point: PointId::from_index(1),
            }),
            "an_scheitelpunkt",
        ),
        (
            PointDef::AtPoint(PointRef::Construction(first)),
            "an_scheitelpunkt",
        ),
        (
            PointDef::TwoEdges(AxisRef::Edge(edge(cube.0)), AxisRef::Construction(ax)),
            "durch_zwei_kanten",
        ),
        (
            PointDef::TwoEdges(
                AxisRef::Standard(StdAxis::Z),
                AxisRef::SketchLine {
                    sketch,
                    curve: CurveId::from_index(0),
                },
            ),
            "durch_zwei_kanten",
        ),
        (
            PointDef::ThreePlanes([
                xy(),
                PlaneBase::Face(face(cube.0, "front")),
                PlaneBase::Plane(pl),
            ]),
            "durch_drei_ebenen",
        ),
        (
            PointDef::Center(CenterRef::Edge(edge(cyl.0))),
            "mittelpunkt",
        ),
        (
            PointDef::Center(CenterRef::SketchCurve {
                sketch,
                curve: CurveId::from_index(0),
            }),
            "mittelpunkt",
        ),
        (
            PointDef::Center(CenterRef::Face(face(cyl.0, "side"))),
            "mittelpunkt",
        ),
        (
            PointDef::EdgePlane(AxisRef::Edge(edge(cube.0)), PlaneBase::Plane(pl)),
            "kante_und_ebene",
        ),
        (
            PointDef::AlongPath {
                path: PathRef::Edges(vec![
                    AxisEdgeRef::Body(edge(cube.0)),
                    AxisEdgeRef::Sketch {
                        sketch,
                        curve: CurveId::from_index(0),
                    },
                ]),
                mode: PathExtent::Proportional,
                value: 0.25,
            },
            "entlang_pfad",
        ),
        (
            PointDef::AlongPath {
                path: PathRef::Axis(AxisRef::Construction(ax)),
                mode: PathExtent::Absolute,
                value: -7.5,
            },
            "entlang_pfad",
        ),
        (
            PointDef::AlongPath {
                path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
                mode: PathExtent::ToObject(PointRef::Construction(first)),
                value: 1.25,
            },
            "entlang_pfad",
        ),
    ];
    let methods: Vec<&str> = defs.iter().map(|(_, m)| *m).collect();
    for (n, (def, _)) in defs.into_iter().enumerate() {
        d.add_feature(format!("Punkt {}", n + 2), point(def))
            .unwrap();
    }
    let text = assert_39_roundtrip(&d.snapshot());
    let v = value(&text);
    let features = v["features"].as_array().unwrap();
    let points: Vec<_> = features
        .iter()
        .filter(|f| f["art"]["typ"] == "konstruktionspunkt")
        .collect();
    assert_eq!(points.len(), methods.len() + 1);
    for (f, m) in points[1..].iter().zip(&methods) {
        assert_eq!(f["art"]["art"], *m, "{f}");
    }
    // Stichproben der Schlüssel.
    assert_eq!(points[3]["art"]["punkt"]["typ"], "konstruktionspunkt");
    assert_eq!(points[3]["art"]["punkt"]["punkt"], first.0);
    assert_eq!(points[6]["art"]["ebenen"].as_array().unwrap().len(), 3);
    assert_eq!(points[7]["art"]["mitte"]["typ"], "kante");
    assert_eq!(points[8]["art"]["mitte"]["typ"], "skizzenkurve");
    assert_eq!(points[9]["art"]["mitte"]["typ"], "flaeche");
    assert_eq!(points[10]["art"]["kante"]["typ"], "kante");
    assert_eq!(points[10]["art"]["ebene"]["typ"], "ebene");
    assert_eq!(points[11]["art"]["ausdehnung"]["typ"], "proportional");
    assert_eq!(points[11]["art"]["wert"], 0.25);
    assert_eq!(points[13]["art"]["ausdehnung"]["typ"], "bis_objekt");
    // Kein Feld der Ebenen (Versatz, Größe, Tangentenkette) am Punkt.
    for p in &points {
        for key in ["versatz", "groesse", "tangentenkette"] {
            assert!(p["art"].get(key).is_none(), "{key}: {p}");
        }
    }
}

/// Jeder Ort eines Punktbezugs in Ebenen und Achsen; der Bezug allein (ohne das Punkt-Feature,
/// etwa nach dem Löschen) braucht schon Format 39.
fn point_ref_users(c: PointRef) -> Vec<FeatureKind> {
    vec![
        plane(PlaneDef::Offset {
            base: xy(),
            distance: 2.0,
            to: Some(c.clone()),
        }),
        plane(PlaneDef::ThreePoints([
            PointRef::Origin,
            c.clone(),
            PointRef::Origin,
        ])),
        plane(PlaneDef::Perpendicular {
            base: PerpBase::Flat(xy()),
            direction: UvDirection::U,
            distance: 1.0,
            reference: Some(c.clone()),
        }),
        plane(PlaneDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(StdAxis::Y)),
            extent: PathExtent::ToObject(c.clone()),
            value: 0.0,
            tangent_chain: false,
        }),
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::TwoPoints(c.clone(), PointRef::Origin),
        }),
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::PerpToFace {
                plane: xy(),
                point: c,
            },
        }),
    ]
}

/// Stand mit Punkt 1 und dem Nutzer Nummer `k` aus [`point_ref_users`]; mit `keep_point ==
/// false` fehlt der Punkt im Stand (gelöscht: der Bezug zeigt ins Leere, bleibt aber stehen).
fn point_user_snapshot(k: usize, keep_point: bool) -> Snapshot {
    let (mut d, _, _, _) = base();
    let p = d
        .add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    let user = point_ref_users(PointRef::Construction(p)).swap_remove(k);
    d.add_feature("Nutzer", user).unwrap();
    let mut snap = d.snapshot();
    if !keep_point {
        snap.features.retain(|f| f.id != p);
    }
    snap
}

#[test]
fn point_references_in_planes_and_axes_need_39_and_roundtrip() {
    for k in 0..point_ref_users(PointRef::Origin).len() {
        for keep_point in [false, true] {
            let text = assert_39_roundtrip(&point_user_snapshot(k, keep_point));
            let v = value(&text);
            let user = v["features"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["name"] == "Nutzer")
                .unwrap()
                .to_string();
            assert!(user.contains("\"konstruktionspunkt\""), "{k}: {user}");
        }
    }
    // Die alten Punktarten allein bleiben unter 39.
    for user in point_ref_users(PointRef::Origin) {
        let (mut d, _, _, _) = base();
        d.add_feature("Nutzer", user).unwrap();
        assert!(required_format(&d.snapshot()) < 39);
    }
}

#[test]
fn included_construction_points_roundtrip_and_placeholders_stay_old() {
    // Der alte Platzhalter (kein Punkt mit dieser Kennung) erzwingt kein Format 39.
    let (mut d, _, _, _) = base();
    d.add_feature(
        "Skizze 2",
        sketch_with(vec![CopySource::Include(IncludeRef::ConstructionPoint(
            FeatureId(99),
        ))]),
    )
    .unwrap();
    assert!(required_format(&d.snapshot()) < 39);

    // Ein echter Punkt, eingezogen und auf eine Fläche projiziert: Format 39 und Rundlauf.
    let (mut d, cube, _, _) = base();
    let p = d
        .add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    d.add_feature(
        "Skizze 2",
        sketch_with(vec![
            CopySource::Include(IncludeRef::ConstructionPoint(p)),
            CopySource::OnSurface(SurfaceProjection {
                sources: vec![CurveSource::ConstructionPoint(p)],
                faces: vec![FaceTarget::Face(face(cube.0, "top"))],
                kind: ProjectType::ClosestPoint,
                exact: false,
            }),
        ]),
    )
    .unwrap();
    let text = assert_39_roundtrip(&d.snapshot());
    let v = value(&text);
    let kopien = &v["features"][4]["art"]["kopien"];
    assert_eq!(kopien[0]["einbezug"]["typ"], "konstruktionspunkt");
    assert_eq!(kopien[0]["einbezug"]["feature"], p.0);
}

#[test]
fn format39_data_in_older_file_is_rejected() {
    let expected = planora_i18n::tr!(
        "proj-since-format",
        what = planora_i18n::tr!("proj-l-construction-points"),
        format = "39"
    );
    // Das Punkt-Feature selbst.
    let (mut d, _, _, _) = base();
    d.add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    assert_eq!(v["format"], 39);
    v["format"] = 38.into();
    let e = load_err(&v);
    assert!(e.to_string().contains(&expected), "{e}");
    // Ein Bezug allein (jede Stelle in Ebenen und Achsen).
    for k in 0..point_ref_users(PointRef::Origin).len() {
        let mut v = value(&encode_version(&point_user_snapshot(k, false)).unwrap());
        assert_eq!(v["format"], 39);
        v["format"] = 38.into();
        let e = load_err(&v);
        assert!(e.to_string().contains(&expected), "{e}");
    }
}

#[test]
fn a_file_from_the_future_is_too_new() {
    let (mut d, _, _, _) = base();
    d.add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = 55.into();
    match load_err(&v) {
        ProjectError::TooNew { found, .. } => assert_eq!(found, 55),
        e => panic!("{e:?}"),
    }
}

#[test]
fn invalid_values_in_a_point_are_refused() {
    let (mut d, _, _, _) = base();
    d.add_feature(
        "Punkt 1",
        point(PointDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
            mode: PathExtent::Absolute,
            value: 1.0,
        }),
    )
    .unwrap();
    let good = value(&encode_version(&d.snapshot()).unwrap());
    // Zahl außerhalb des Bereichs.
    let mut v = good.clone();
    v["features"][3]["art"]["wert"] = 1e300.into();
    let mut text = v.to_string();
    text = text.replace("1e300", "1e999");
    assert!(decode_version(&text, "x.json").is_err());
    // Unbekannte Achse beim Pfad.
    let mut v = good.clone();
    v["features"][3]["art"]["pfad"]["achse"]["achse"] = "w".into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
    // Unbekannte Methode.
    let mut v = good;
    v["features"][3]["art"]["art"] = "irgendwo".into();
    assert!(decode_version(&v.to_string(), "x.json").is_err());
}

/// Ein unterdrückter oder zurückgerollter Punkt steht weiter in der Datei: Sein Rezept muss
/// geschrieben werden, also Format 39 (er allein genügt).
#[test]
fn a_suppressed_or_rolled_back_point_still_needs_39() {
    let (mut d, _, _, _) = base();
    let p = d
        .add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    d.set_suppressed(p, true).unwrap();
    let text = assert_39_roundtrip(&d.snapshot());
    assert_eq!(
        value(&text)["features"][3]["art"]["typ"],
        "konstruktionspunkt"
    );

    d.set_suppressed(p, false).unwrap();
    d.set_marker(3).unwrap();
    let snap = d.snapshot();
    assert_eq!(snap.marker, 3);
    let text = assert_39_roundtrip(&snap);
    assert_eq!(
        value(&text)["features"][3]["art"]["typ"],
        "konstruktionspunkt"
    );
}

/// Der Wert „Entlang Pfad“ mit Formel: Die Formel bleibt beim Speichern und Laden erhalten
/// (Schlüssel `anteil` bzw. `abstand`), samt dem berechneten Wert.
#[test]
fn along_path_point_formula_roundtrips() {
    for (mode, key, text, want) in [
        (PathExtent::Proportional, FieldKey::Anteil, "1/4", 0.25),
        (PathExtent::Absolute, FieldKey::Abstand, "-2*3", -6.0),
    ] {
        let (mut d, _, _, _) = base();
        d.add_feature_with_formulas(
            "Punkt 1",
            point(PointDef::AlongPath {
                path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
                mode,
                value: 0.0,
            }),
            Formulas::from([(key, text.to_string())]),
        )
        .unwrap();
        let snap = d.snapshot();
        let file = assert_39_roundtrip(&snap);
        let back = decode_version(&file, "x.json").unwrap();
        assert_eq!(back.features[3].formulas, snap.features[3].formulas);
        assert_eq!(
            back.features[3].formulas.get(&key).map(String::as_str),
            Some(text)
        );
        assert!(matches!(
            &back.features[3].kind,
            FeatureKind::Point(p) if matches!(p.def, PointDef::AlongPath { value, .. } if (value - want).abs() < 1e-9)
        ));
        // Wieder in ein Dokument geladen: Die Formel rechnet weiter.
        let doc = Document::from_snapshot(back, 0.1).unwrap();
        assert_eq!(
            doc.features()[3].formulas().get(&key).map(String::as_str),
            Some(text)
        );
    }
}

/// Öffnet man die Probe im Programm, steht „Punkt 2“ auf „Kante nicht mehr vorhanden“ (Handtest
/// dev.10). Das liegt an der Probe, nicht am Lesen: Sie nennt die Flächen „top“ und „front“, der
/// Quader hat aber „Deckel“ und „Wand 1“. Alle anderen Schritte rechnen.
#[test]
fn only_the_invented_edge_of_the_probe_is_missing() {
    let text = include_str!("probe_format39/ebenen_achsen_punkte.json");
    let d = Document::from_snapshot(decode_version(text, "x.json").unwrap(), 0.05).unwrap();
    for f in d.features() {
        if f.name == "Punkt 2" {
            let missing = FeatureError::EdgeNotFound {
                a: "top".into(),
                b: "front".into(),
            };
            assert_eq!(f.status, FeatureStatus::Error(missing.to_string()));
        } else {
            assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
        }
    }
    let first = d.features()[0].id;
    let cube = d
        .body(BodyRef {
            feature: first,
            index: 0,
        })
        .unwrap();
    let roles: Vec<&str> = cube
        .faces
        .iter()
        .filter_map(|(_, f)| f.tag.as_ref())
        .map(|t| t.role.as_str())
        .collect();
    assert!(roles.contains(&"Deckel"), "{roles:?}");
    assert!(!roles.contains(&"top") && !roles.contains(&"front"));
}
