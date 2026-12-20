//! Dateiformat 38 (TP 7 Etappe 1 Task 4): Versatz, Größe und „Bis Objekt“ an Konstruktionsebenen
//! sowie die Methoden Lotrechte Ebene, Durch zwei Kanten und Entlang Pfad. Nur ein Dokument mit
//! solchem Inhalt wird mit Format 38 geschrieben; alle anderen bleiben bytegleich im alten Format.

use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PlaneSize, PointRef,
    StdAxis, UvDirection,
};
use planora_feature::*;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::model::Sketch;
use planora_sketch::{CurveId, PointId};

/// Format-36-Probe mit allen alten Ebenenarten, einer Achse und einer Skizze auf einer Ebene,
/// geschrieben vom Stand vor Format 38.
const PROBE_36: &str = include_str!("probe_format36/ebenen_achsen.json");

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

fn plane(p: PlaneFeature) -> FeatureKind {
    FeatureKind::Plane(p)
}

fn sketch_on(plane: SketchPlane) -> FeatureKind {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let (p, q) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(5.0, 0.0).unwrap(),
    );
    sk.add_line(p, q).unwrap();
    FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane,
        copies: vec![],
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
    let sketch = d
        .add_feature(
            "Skizze 1",
            sketch_on(SketchPlane::Standard(StandardPlane::XY)),
        )
        .unwrap();
    (d, cube, cyl, sketch)
}

fn xy() -> PlaneBase {
    PlaneBase::Standard(StandardPlane::XY)
}

fn offset_xy(distance: f64) -> PlaneDef {
    PlaneDef::Offset {
        base: xy(),
        distance,
        to: None,
    }
}

/// Die Probe: Achse, alle alten Ebenenarten (auch auf einer Achse und einer Ebene) und eine
/// Skizze auf einer Konstruktionsebene.
fn probe_36() -> Document {
    let (mut d, cube, cyl, sketch) = base();
    let a = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPlanes(xy(), PlaneBase::Standard(StandardPlane::XZ)),
            }),
        )
        .unwrap();
    let p1 = d
        .add_feature("Ebene 1", plane(PlaneFeature::new(offset_xy(5.0))))
        .unwrap();
    let defs = [
        PlaneDef::Angle {
            axis: AxisRef::Construction(a),
            angle: 30.0,
        },
        PlaneDef::Angle {
            axis: AxisRef::Standard(StdAxis::Y),
            angle: -12.5,
        },
        PlaneDef::Mid {
            a: xy(),
            b: PlaneBase::Face(face(cube.0, "top")),
        },
        PlaneDef::ThreePoints([
            PointRef::Origin,
            PointRef::EdgeEnd {
                edge: edge(cube.0),
                end: true,
            },
            PointRef::SketchPoint {
                sketch,
                point: PointId::from_index(1),
            },
        ]),
        PlaneDef::Tangent {
            face: face(cyl.0, "side"),
            base: xy(),
            angle: 15.0,
        },
        PlaneDef::Offset {
            base: PlaneBase::Plane(p1),
            distance: 2.0,
            to: None,
        },
    ];
    for (n, def) in defs.into_iter().enumerate() {
        d.add_feature(format!("Ebene {}", n + 2), plane(PlaneFeature::new(def)))
            .unwrap();
    }
    d.add_feature("Skizze 2", sketch_on(SketchPlane::OnPlane(p1)))
        .unwrap();
    d
}

#[test]
fn format36_planes_roundtrip_bytegleich() {
    let text = PROBE_36.replace("\r\n", "\n");
    let text = text.trim_end_matches('\n');
    assert_eq!(format_of(text), 36);
    let snap = decode_version(text, "probe.json").unwrap();
    let back = encode_version(&snap).unwrap();
    assert_eq!(back, text);
    // Die Probe entspricht dem Dokument, aus dem sie geschrieben wurde.
    let built = probe_36().snapshot();
    assert_eq!(snap.features.len(), built.features.len());
    for (a, b) in snap.features.iter().zip(&built.features) {
        assert!(same_kind(&a.kind, &b.kind), "{}", b.name);
    }
}

#[test]
fn plain_planes_stay_below_38() {
    let snap = probe_36().snapshot();
    assert_eq!(required_format(&snap), 36);
    // Ohne Achse bleiben alte Ebenen bei Format 16.
    let (mut d, _, _, _) = base();
    d.add_feature("Ebene 1", plane(PlaneFeature::new(offset_xy(5.0))))
        .unwrap();
    assert_eq!(required_format(&d.snapshot()), 16);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 16);
    let art = &value(&text)["features"][3]["art"];
    assert_eq!(art["art"], "versatz");
    for key in ["versatz", "groesse", "bis"] {
        assert!(art.get(key).is_none(), "{key}: {art}");
    }
}

/// Prüft, dass `kind` Format 38 braucht, als Format 38 geschrieben wird und nach dem Rundlauf
/// gleich bleibt (auch eine Skizze auf der Ebene); liefert die geschriebene Datei.
fn assert_needs_38_and_roundtrips(make: impl FnOnce(&mut Document) -> FeatureKind) -> String {
    assert_eq!(FORMAT_VERSION, 38);
    let (mut d, _, _, _) = base();
    let kind = make(&mut d);
    let p = d.add_feature("Ebene neu", kind).unwrap();
    d.add_feature("Skizze auf Ebene", sketch_on(SketchPlane::OnPlane(p)))
        .unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 38);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 38);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features.len(), snap.features.len());
    for (a, b) in back.features.iter().zip(&snap.features) {
        assert!(same_kind(&a.kind, &b.kind), "{}", b.name);
    }
    assert_eq!(encode_version(&back).unwrap(), text);
    text
}

/// Art-Objekt des zuletzt vor der Skizze angelegten Features (der neuen Ebene).
fn new_plane_json(text: &str) -> serde_json::Value {
    let v = value(text);
    let features = v["features"].as_array().unwrap();
    features[features.len() - 2]["art"].clone()
}

#[test]
fn offset_needs_38_and_roundtrips() {
    let text = assert_needs_38_and_roundtrips(|_| {
        let mut p = PlaneFeature::new(PlaneDef::Angle {
            axis: AxisRef::Standard(StdAxis::X),
            angle: 20.0,
        });
        p.offset = -3.5;
        plane(p)
    });
    let art = new_plane_json(&text);
    assert_eq!(art["art"], "winkel");
    assert_eq!(art["versatz"], -3.5);
    assert!(art.get("groesse").is_none());
}

#[test]
fn size_needs_38_and_roundtrips() {
    let text = assert_needs_38_and_roundtrips(|_| {
        let mut p = PlaneFeature::new(offset_xy(4.0));
        p.size = PlaneSize::Extended;
        plane(p)
    });
    let art = new_plane_json(&text);
    assert_eq!(art["groesse"], "erweitert");
    assert!(art.get("versatz").is_none());
    assert!(art.get("bis").is_none());
}

#[test]
fn to_needs_38_and_roundtrips() {
    let text = assert_needs_38_and_roundtrips(|d| {
        let cube = d.snapshot().features[0].id;
        plane(PlaneFeature::new(PlaneDef::Offset {
            base: xy(),
            distance: 7.0,
            to: Some(PointRef::EdgeEnd {
                edge: edge(cube.0),
                end: false,
            }),
        }))
    });
    let art = new_plane_json(&text);
    assert_eq!(art["art"], "versatz");
    assert_eq!(art["abstand"], 7.0);
    assert_eq!(art["bis"]["typ"], "kantenende");
}

#[test]
fn perpendicular_needs_38_and_roundtrips() {
    // Ebene Basis mit Richtung U und Abstand.
    let text = assert_needs_38_and_roundtrips(|_| {
        plane(PlaneFeature::new(PlaneDef::Perpendicular {
            base: PerpBase::Flat(xy()),
            direction: UvDirection::U,
            distance: 12.0,
            reference: None,
        }))
    });
    let art = new_plane_json(&text);
    assert_eq!(art["art"], "lotrecht");
    assert_eq!(art["richtung"], "u");
    assert!(art.get("bezug").is_none());
    // Gekrümmte Basis mit Richtung V, Bezugspunkt und Versatz.
    let text = assert_needs_38_and_roundtrips(|d| {
        let cyl = d.snapshot().features[1].id;
        let mut p = PlaneFeature::new(PlaneDef::Perpendicular {
            base: PerpBase::Curved(face(cyl.0, "side")),
            direction: UvDirection::V,
            distance: 3.0,
            reference: Some(PointRef::Origin),
        });
        p.offset = 1.25;
        plane(p)
    });
    let art = new_plane_json(&text);
    assert_eq!(art["richtung"], "v");
    assert_eq!(art["basis"]["typ"], "gekruemmt");
    assert_eq!(art["bezug"]["typ"], "ursprung");
}

#[test]
fn two_edges_needs_38_and_roundtrips() {
    let text = assert_needs_38_and_roundtrips(|d| {
        let snap = d.snapshot();
        let (cube, sketch) = (snap.features[0].id, snap.features[2].id);
        plane(PlaneFeature::new(PlaneDef::TwoEdges {
            a: AxisRef::Edge(edge(cube.0)),
            b: AxisRef::SketchLine {
                sketch,
                curve: CurveId::from_index(0),
            },
        }))
    });
    let art = new_plane_json(&text);
    assert_eq!(art["art"], "zwei_kanten");
    assert_eq!(art["a"]["typ"], "kante");
    assert_eq!(art["b"]["typ"], "skizzenlinie");
    // Auch mit einer Konstruktionsachse und einer Ursprungsachse.
    assert_needs_38_and_roundtrips(|d| {
        let a = d
            .add_feature(
                "Achse 1",
                FeatureKind::Axis(AxisFeature {
                    def: AxisDef::TwoPlanes(xy(), PlaneBase::Standard(StandardPlane::XZ)),
                }),
            )
            .unwrap();
        plane(PlaneFeature::new(PlaneDef::TwoEdges {
            a: AxisRef::Construction(a),
            b: AxisRef::Standard(StdAxis::Z),
        }))
    });
}

#[test]
fn along_path_needs_38_and_roundtrips() {
    // Kette aus Körperkante und Skizzenkurve, Anteil.
    let text = assert_needs_38_and_roundtrips(|d| {
        let snap = d.snapshot();
        let (cube, sketch) = (snap.features[0].id, snap.features[2].id);
        plane(PlaneFeature::new(PlaneDef::AlongPath {
            path: PathRef::Edges(vec![
                AxisEdgeRef::Body(edge(cube.0)),
                AxisEdgeRef::Sketch {
                    sketch,
                    curve: CurveId::from_index(0),
                },
            ]),
            extent: PathExtent::Proportional,
            value: 0.25,
            tangent_chain: true,
        }))
    });
    let art = new_plane_json(&text);
    assert_eq!(art["art"], "entlang_pfad");
    assert_eq!(art["pfad"]["typ"], "kanten");
    assert_eq!(art["ausdehnung"]["typ"], "proportional");
    assert_eq!(art["wert"], 0.25);
    assert_eq!(art["tangentenkette"], true);
    // Achse als Pfad, Abstand.
    let text = assert_needs_38_and_roundtrips(|_| {
        plane(PlaneFeature::new(PlaneDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
            extent: PathExtent::Absolute,
            value: 8.0,
            tangent_chain: false,
        }))
    });
    let art = new_plane_json(&text);
    assert_eq!(art["pfad"]["typ"], "achse");
    assert_eq!(art["ausdehnung"]["typ"], "absolut");
    assert_eq!(art["tangentenkette"], false);
    // Bis Objekt mit Versatz entlang der Laufrichtung.
    let text = assert_needs_38_and_roundtrips(|d| {
        let sketch = d.snapshot().features[2].id;
        plane(PlaneFeature::new(PlaneDef::AlongPath {
            path: PathRef::Edges(vec![AxisEdgeRef::Sketch {
                sketch,
                curve: CurveId::from_index(0),
            }]),
            extent: PathExtent::ToObject(PointRef::SketchPoint {
                sketch,
                point: PointId::from_index(1),
            }),
            value: -2.0,
            tangent_chain: true,
        }))
    });
    let art = new_plane_json(&text);
    assert_eq!(art["ausdehnung"]["typ"], "bis_objekt");
    assert_eq!(art["ausdehnung"]["punkt"]["typ"], "skizzenpunkt");
}

#[test]
fn format38_data_in_older_file_is_rejected() {
    let expected = planora_i18n::tr!(
        "proj-since-format",
        what = planora_i18n::tr!("proj-l-plane-options"),
        format = "38"
    );
    let cases: [fn(&mut Document) -> FeatureKind; 4] = [
        |_| {
            let mut p = PlaneFeature::new(offset_xy(1.0));
            p.offset = 2.0;
            plane(p)
        },
        |_| {
            let mut p = PlaneFeature::new(offset_xy(1.0));
            p.size = PlaneSize::Extended;
            plane(p)
        },
        |_| {
            plane(PlaneFeature::new(PlaneDef::Offset {
                base: xy(),
                distance: 1.0,
                to: Some(PointRef::Origin),
            }))
        },
        |_| {
            plane(PlaneFeature::new(PlaneDef::TwoEdges {
                a: AxisRef::Standard(StdAxis::X),
                b: AxisRef::Standard(StdAxis::Y),
            }))
        },
    ];
    for make in cases {
        let (mut d, _, _, _) = base();
        let kind = make(&mut d);
        d.add_feature("Ebene 1", kind).unwrap();
        let mut v = value(&encode_version(&d.snapshot()).unwrap());
        assert_eq!(v["format"], 38);
        v["format"] = 36.into();
        let e = load_err(&v);
        assert!(e.to_string().contains(&expected), "{e}");
    }
}

#[test]
fn invalid_numbers_in_a_plane_are_refused() {
    let (mut d, _, _, _) = base();
    let mut p = PlaneFeature::new(PlaneDef::AlongPath {
        path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
        extent: PathExtent::Absolute,
        value: 8.0,
        tangent_chain: false,
    });
    p.offset = 1.0;
    d.add_feature("Ebene 1", plane(p)).unwrap();
    let base_v = value(&encode_version(&d.snapshot()).unwrap());
    for field in ["wert", "versatz"] {
        for bad in [
            serde_json::Value::Null,
            1e300.into(),
            serde_json::Value::String("NaN".into()),
        ] {
            let mut v = base_v.clone();
            v["features"][3]["art"][field] = bad.clone();
            load_err(&v);
        }
    }
    // Unbekannte Größe oder Richtung ist beschädigt.
    let mut v = base_v.clone();
    v["features"][3]["art"]["groesse"] = "riesig".into();
    load_err(&v);
}

/// Formeln für Versatz und Anteil (TP 7 Task 6, Korrektur): Sie brauchen Format 38, auch wenn der
/// Wert 0 ist (der Schlüssel muss gelesen werden), überstehen den Rundlauf und werden in einer
/// älteren Datei abgelehnt.
#[test]
fn offset_and_proportion_formulas_need_38() {
    let expected = planora_i18n::tr!(
        "proj-since-format",
        what = planora_i18n::tr!("proj-l-plane-options"),
        format = "38"
    );
    // Versatz mit Formel und Wert 0 an einer sonst alten Ebene.
    let (mut d, _, _, _) = base();
    let id = d
        .add_feature_with_formulas(
            "Ebene 1",
            plane(PlaneFeature::new(offset_xy(1.0))),
            Formulas::from([(FieldKey::Versatz, "1 mm - 1 mm".to_string())]),
        )
        .unwrap();
    assert!(matches!(&d.feature(id).unwrap().kind, FeatureKind::Plane(p) if p.offset == 0.0));
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 38);
    let text = encode_version(&snap).unwrap();
    let mut v = value(&text);
    assert_eq!(v["format"], 38);
    assert_eq!(v["features"][3]["formeln"]["versatz"], "1 mm - 1 mm");
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features[3].formulas, snap.features[3].formulas);
    assert_eq!(encode_version(&back).unwrap(), text);
    v["format"] = 36.into();
    let e = load_err(&v);
    assert!(e.to_string().contains(&expected), "{e}");
    // Anteil entlang Pfad (ohne Einheit).
    let (mut d, _, _, _) = base();
    d.add_feature_with_formulas(
        "Ebene 1",
        plane(PlaneFeature::new(PlaneDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(StdAxis::X)),
            extent: PathExtent::Proportional,
            value: 0.0,
            tangent_chain: true,
        })),
        Formulas::from([(FieldKey::Anteil, "1/4".to_string())]),
    )
    .unwrap();
    let snap = d.snapshot();
    let text = encode_version(&snap).unwrap();
    assert_eq!(value(&text)["features"][3]["formeln"]["anteil"], "1/4");
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features[3].formulas, snap.features[3].formulas);
    assert!(matches!(
        &back.features[3].kind,
        FeatureKind::Plane(p)
            if matches!(p.def, PlaneDef::AlongPath { value, .. } if value == 0.25)
    ));
}

/// Nach dem Merge von TP 8: Ebenendaten (38) und Auswahlsätze (37) zusammen ergeben 38 und
/// laufen bytegleich zurück; eine Datei 37 mit Ebenendaten ist beschädigt, eine Datei 37 mit
/// Auswahlsätzen allein bleibt 37.
#[test]
fn planes_and_selection_sets_need_38_sets_alone_37() {
    let (mut d, _, _, _) = base();
    let p = d
        .add_feature("Ebene 1", plane(PlaneFeature::new(offset_xy(1.0))))
        .unwrap();
    d.selection_sets_mut()
        .create("Auswahlsatz1", vec![SetItem::Plane(p)])
        .unwrap();
    assert_eq!(required_format(&d.snapshot()), 37);
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 37);
    assert_eq!(
        encode_version(&decode_version(&text, "x.json").unwrap()).unwrap(),
        text
    );
    d.update(p, |k| {
        if let FeatureKind::Plane(pf) = k {
            pf.offset = 2.0;
        }
    })
    .unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 38);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 38);
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.selection_sets, snap.selection_sets);
    assert_eq!(encode_version(&back).unwrap(), text);
    let mut v = value(&text);
    v["format"] = 37.into();
    let e = load_err(&v);
    assert!(
        e.to_string().contains(&planora_i18n::tr!(
            "proj-since-format",
            what = planora_i18n::tr!("proj-l-plane-options"),
            format = "38"
        )),
        "{e}"
    );
}

/// Bis Format 39 (TP 7 E2 Task 4) lassen sich Bezüge auf Konstruktionspunkte nicht speichern:
/// Meldung statt einer halben Datei, auch wenn nur eine Ebene oder Achse auf den Punkt zeigt.
#[test]
fn construction_point_refs_are_not_saved_yet() {
    use planora_feature::points::{PointDef, PointFeature};
    let unsupported = planora_i18n::tr!("proj-point-unsupported");
    let (mut d, _, _, _) = base();
    let pt = d
        .add_feature(
            "Punkt 1",
            FeatureKind::Point(PointFeature {
                def: PointDef::AtPoint(PointRef::Origin),
            }),
        )
        .unwrap();
    let c = PointRef::Construction(pt);
    d.add_feature(
        "Ebene neu",
        plane(PlaneFeature::new(PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XY),
            distance: 0.0,
            to: Some(c.clone()),
        })),
    )
    .unwrap();
    d.add_feature(
        "Achse neu",
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::TwoPoints(PointRef::Origin, c),
        }),
    )
    .unwrap();
    // Ohne das Punkt-Feature selbst trifft die Meldung die Bezüge in Ebene und Achse.
    let mut snap = d.snapshot();
    snap.features.retain(|f| f.id != pt);
    let only_axis = {
        let mut s = snap.clone();
        s.features.retain(|f| f.name != "Ebene neu");
        s
    };
    for s in [&snap, &only_axis] {
        match encode_version(s) {
            Err(e) => assert!(e.to_string().contains(&unsupported), "{e}"),
            Ok(_) => panic!("ein Punktbezug darf nicht still wegfallen"),
        }
    }
}
