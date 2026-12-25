//! Dateiformat 46 (TP 11 Task 9): Bohrung. Nur ein Dokument mit einer Bohrung wird mit Format 46
//! geschrieben; alle anderen bleiben bytegleich im alten Format. Die Datei trägt Bezeichnung,
//! Klasse und gerechnete Maße; beim Laden gelten die Maße, die Bibliothek wird nicht befragt.

use planora_drawing::BodyKey;
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::planes::{PlaneBase, PointRef};
use planora_feature::points::CenterRef;
use planora_feature::thread_library::{TaperDims, ThreadDims, ThreadStandard};
use planora_feature::*;
use planora_i18n::{english, german, tr, with_lang};
use planora_kernel::Surface;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, needs_format_46, required_format,
};
use planora_sketch::{CurveId, PointId, Sketch};

#[path = "common/old_files.rs"]
mod old_files;
use old_files::old_files;

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

/// Eine nach oben gerichtete ebene Fläche des ersten Körpers von `feature`.
fn top_face(d: &Document, feature: FeatureId) -> FaceRef {
    let solid = d.body(BodyRef { feature, index: 0 }).unwrap();
    let top = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f).is_some_and(|fr| fr.z.dot(DVec3::Z) > 0.999)
        })
        .unwrap()
        .0;
    FaceRef::from_face(solid, top, &Tolerance::default()).unwrap()
}

/// Quader 60×60×40, Skizze mit zwei Punkten auf der Oberseite; noch ohne Bohrung.
fn base() -> (Document, FeatureId, FeatureId, Vec<PointId>) {
    let mut d = Document::new();
    let q = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(60.0, 60.0, 40.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let face = top_face(&d, q);
    let mut frame = Frame::WORLD;
    frame.origin.z = 40.0;
    let mut sk = Sketch::new(frame, "Skizze", Tolerance::default());
    let ids = [(15.0, 30.0), (45.0, 30.0)]
        .iter()
        .map(|(x, y)| sk.add_point(*x, *y).unwrap())
        .collect();
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnFace(face),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (d, q, s, ids)
}

fn simple(s: FeatureId, ids: &[PointId]) -> HoleFeature {
    HoleFeature {
        placement: HolePlacement::FromSketch(ids.iter().map(|p| (s, *p)).collect()),
        shape: HoleShape::Simple,
        tap: HoleTap::None,
        diameter: 10.0,
        tip_angle: Some(118.0),
        extent: HoleExtent::Distance(25.0),
        flip: false,
        participants: Participants::Auto,
    }
}

/// Stand mit Quader, Skizze und der einfachen Bohrung (Feature 2).
fn with_hole() -> (Snapshot, HoleFeature) {
    let (mut d, _, s, ids) = base();
    let h = simple(s, &ids);
    d.add_feature("Bohrung 1", FeatureKind::Hole(Box::new(h.clone())))
        .unwrap();
    (d.snapshot(), h)
}

fn hole_of(s: &Snapshot) -> &HoleFeature {
    match &s.features[2].kind {
        FeatureKind::Hole(h) => h,
        other => panic!("Bohrung erwartet, aber {other:?}"),
    }
}

/// Derselbe Stand mit der Bohrung `h` (ohne Neuberechnung; die Bezüge müssen nicht treffen).
fn swapped(s: &Snapshot, h: HoleFeature) -> Snapshot {
    let mut s = s.clone();
    s.features[2].kind = FeatureKind::Hole(Box::new(h));
    s
}

fn face(role: &str) -> FaceRef {
    FaceRef {
        origin: 1,
        role: role.into(),
        hint: DVec3::new(1.5, -2.25, 40.0),
    }
}

fn edge() -> EdgeRef {
    EdgeRef {
        a: face("oben"),
        b: face("vorn"),
        hint: DVec3::new(30.0, 0.1, 40.0),
    }
}

fn dims() -> ThreadDims {
    ThreadDims {
        major: 10.125,
        pitch_diameter: 9.0625,
        minor: 8.5,
        pitch: 1.5,
    }
}

fn tapped(standard: ThreadStandard, right_handed: bool, range: Option<ThreadRange>) -> HoleTap {
    HoleTap::Tapped {
        thread: ThreadSpec {
            standard,
            designation: "M10x1.5".into(),
            class: "6H".into(),
            right_handed,
            dims: dims(),
        },
        range,
    }
}

fn round_trip(s: &Snapshot, h: HoleFeature) {
    let s = swapped(s, h.clone());
    let text = encode_version(&s).unwrap_or_else(|e| panic!("{h:?}: {e}"));
    assert_eq!(format_of(&text), 46);
    let back = decode_version(&text, "test").unwrap();
    assert_eq!(hole_of(&back), &h);
    assert_eq!(encode_version(&back).unwrap(), text);
}

#[test]
fn old_file_bytes_unchanged() {
    assert_eq!(FORMAT_VERSION, 46);
    for (name, text, exact) in old_files() {
        let text = text.trim_end_matches('\n');
        let snap = decode_version(text, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!needs_format_46(&snap), "{name}");
        let back = encode_version(&snap).unwrap();
        assert!(format_of(&back) <= 43, "{name}");
        assert!(!back.contains("\"bohrung\""), "{name}");
        if exact {
            assert_eq!(back, text, "{name}");
        }
    }
}

#[test]
fn every_placement_round_trips() {
    let (s, h) = with_hole();
    let (sketch, curve) = (s.features[1].id, CurveId::from_index(3));
    let id = FeatureId(7);
    let points = [
        HolePoint::Free(DVec2::new(-12.5, 7.25)),
        HolePoint::At(PointRef::Origin),
        HolePoint::At(PointRef::EdgeEnd {
            edge: edge(),
            end: true,
        }),
        HolePoint::At(PointRef::SketchPoint {
            sketch,
            point: PointId::from_index(1),
        }),
        HolePoint::At(PointRef::Construction(id)),
        HolePoint::At(PointRef::Ucs(id)),
        HolePoint::Center(CenterRef::Edge(edge())),
        HolePoint::Center(CenterRef::SketchCurve { sketch, curve }),
        HolePoint::Center(CenterRef::Face(face("seite"))),
        HolePoint::EdgeMid(edge()),
    ];
    let planes = [
        PlaneBase::Standard(StandardPlane::XZ),
        PlaneBase::Face(face("oben")),
        PlaneBase::Plane(id),
        PlaneBase::Ucs(id, StandardPlane::YZ),
    ];
    let edge_at = |distance, opposite| HoleEdge {
        edge: edge(),
        distance,
        opposite,
    };
    let edges = [
        vec![],
        vec![edge_at(12.0, false)],
        vec![edge_at(12.0, true), edge_at(-3.5, false)],
    ];
    for point in &points {
        for plane in &planes {
            for edges in &edges {
                round_trip(
                    &s,
                    HoleFeature {
                        placement: HolePlacement::AtPoint {
                            plane: plane.clone(),
                            point: point.clone(),
                            edges: edges.clone(),
                        },
                        ..h.clone()
                    },
                );
            }
        }
    }
    // Skizzenpunkte: Skizze und Punkt je Eintrag, die Reihenfolge bleibt.
    let list = vec![
        (sketch, PointId::from_index(1)),
        (FeatureId(9), PointId::from_index(4)),
        (sketch, PointId::from_index(0)),
    ];
    for list in [vec![], list] {
        round_trip(
            &s,
            HoleFeature {
                placement: HolePlacement::FromSketch(list),
                ..h.clone()
            },
        );
    }
}

#[test]
fn every_shape_tap_and_extent_round_trips() {
    let (s, h) = with_hole();
    for shape in [
        HoleShape::Simple,
        HoleShape::Counterbore {
            diameter: 18.0,
            depth: 6.5,
        },
        HoleShape::Countersink {
            diameter: 20.0,
            angle: 82.0,
        },
    ] {
        for tip_angle in [None, Some(118.0)] {
            round_trip(
                &s,
                HoleFeature {
                    shape,
                    tip_angle,
                    ..h.clone()
                },
            );
        }
    }

    let mut taps = vec![HoleTap::None];
    for standard in [ClearanceStandard::Iso, ClearanceStandard::Asme] {
        for fastener in [
            Fastener::SocketHead,
            Fastener::Countersunk,
            Fastener::HexHead,
        ] {
            for fit in [Fit::Close, Fit::Normal, Fit::Loose] {
                taps.push(HoleTap::Clearance {
                    standard,
                    fastener,
                    size: "1/4".into(),
                    fit,
                });
            }
        }
    }
    let range = Some(ThreadRange {
        length: 18.0,
        offset: 1.25,
    });
    for standard in [
        ThreadStandard::IsoMetric,
        ThreadStandard::Unified,
        ThreadStandard::PipeParallel,
    ] {
        taps.push(tapped(standard, true, None));
        taps.push(tapped(standard, false, range));
    }
    for standard in [ThreadStandard::Npt, ThreadStandard::RcTaper] {
        taps.push(HoleTap::Tapered {
            standard,
            designation: "1/4 - 18 NPT".into(),
            dims: TaperDims {
                drill: 11.125,
                useful_length: 10.2,
                pitch: 1.4111,
                half_angle: 1.7899,
            },
        });
    }
    for tap in taps {
        round_trip(&s, HoleFeature { tap, ..h.clone() });
    }

    let mut extents = vec![HoleExtent::Distance(12.5), HoleExtent::All];
    for target in [
        HoleTarget::Base(PlaneBase::Face(face("unten"))),
        HoleTarget::Base(PlaneBase::Plane(FeatureId(7))),
        HoleTarget::Point(PointRef::Origin),
        HoleTarget::Point(PointRef::EdgeEnd {
            edge: edge(),
            end: false,
        }),
    ] {
        extents.push(HoleExtent::To { target });
    }
    for extent in extents {
        for flip in [false, true] {
            round_trip(
                &s,
                HoleFeature {
                    extent: extent.clone(),
                    flip,
                    ..h.clone()
                },
            );
        }
    }

    let body = |feature, index| BodyRef {
        feature: FeatureId(feature),
        index,
    };
    for participants in [
        Participants::Auto,
        Participants::Fixed(vec![]),
        Participants::Fixed(vec![body(1, 0), body(4, 2)]),
    ] {
        round_trip(
            &s,
            HoleFeature {
                participants,
                ..h.clone()
            },
        );
    }
}

/// Jedes formelfähige Feld der Bohrung kommt mit seinem Schlüssel zurück.
#[test]
fn formulas_round_trip() {
    let (s, h) = with_hole();
    let at_point = HolePlacement::AtPoint {
        plane: PlaneBase::Face(face("oben")),
        point: HolePoint::Free(DVec2::ZERO),
        edges: vec![
            HoleEdge {
                edge: edge(),
                distance: 5.0,
                opposite: false,
            };
            2
        ],
    };
    let variants = [
        HoleFeature {
            placement: at_point,
            shape: HoleShape::Counterbore {
                diameter: 18.0,
                depth: 6.0,
            },
            ..h.clone()
        },
        HoleFeature {
            shape: HoleShape::Countersink {
                diameter: 20.0,
                angle: 90.0,
            },
            tap: tapped(
                ThreadStandard::IsoMetric,
                true,
                Some(ThreadRange {
                    length: 20.0,
                    offset: 0.0,
                }),
            ),
            extent: HoleExtent::To {
                target: HoleTarget::Point(PointRef::Origin),
            },
            ..h.clone()
        },
    ];
    let mut seen = std::collections::BTreeSet::new();
    for h in variants {
        let mut s = swapped(&s, h);
        let keys = field_keys(&s.features[2].kind);
        for (i, k) in keys.iter().enumerate() {
            seen.insert(k.file_key());
            s.features[2].formulas.insert(*k, format!("{} + 1", i + 1));
        }
        let text = encode_version(&s).unwrap();
        let back = decode_version(&text, "test").unwrap();
        assert_eq!(back.features[2].formulas, s.features[2].formulas);
    }
    assert_eq!(
        seen.into_iter().collect::<Vec<_>>(),
        [
            "abstand1",
            "abstand2",
            "durchmesser",
            "gewindelaenge",
            "gewindeversatz",
            "senkdurchmesser",
            "senktiefe",
            "senkwinkel",
            "spitzenwinkel",
            "tiefe",
        ]
    );
}

#[test]
fn only_a_hole_needs_46() {
    let (mut d, q, s, ids) = base();
    let before = encode_version(&d.snapshot()).unwrap();
    assert!(format_of(&before) < 43);
    let id = d
        .add_feature("Bohrung 1", FeatureKind::Hole(Box::new(simple(s, &ids))))
        .unwrap();
    assert!(needs_format_46(&d.snapshot()));
    assert_eq!(required_format(&d.snapshot()), 46);
    // Auch unterdrückt steht sie in der Datei.
    d.set_suppressed(id, true).unwrap();
    let text = encode_version(&d.snapshot()).unwrap();
    assert_eq!(format_of(&text), 46);
    assert!(decode_version(&text, "test").unwrap().features[2].suppressed);
    // Die höchste Regel gewinnt: Sperre (43) und Bohrung zusammen brauchen 46.
    let mut v = d.visibility().clone();
    v.locked.bodies.insert(BodyKey {
        feature: q.0,
        index: 0,
    });
    d.set_visibility(v);
    assert_eq!(required_format(&d.snapshot()), 46);
    let mut v = d.visibility().clone();
    v.locked.bodies.clear();
    d.set_visibility(v);
    // Nach dem Löschen wieder das alte Format; nur der Zähler der Kennungen ist weiter.
    d.delete(id).unwrap();
    let mut after = value(&encode_version(&d.snapshot()).unwrap());
    let mut old = value(&before);
    for v in [&mut after, &mut old] {
        let v = v.as_object_mut().unwrap();
        v.remove("naechste_id");
        v.remove("marker");
    }
    assert_eq!(after, old);
}

#[test]
fn a_hole_in_an_older_file_is_refused() {
    let (s, _) = with_hole();
    let mut v = value(&encode_version(&s).unwrap());
    for format in [1, 41, 43, 44, 45] {
        v["format"] = format.into();
        let e = decode_version(&v.to_string(), "alt.json").unwrap_err();
        assert!(matches!(e, ProjectError::Corrupt { .. }), "{format}: {e}");
        let msg = tr!(
            "proj-since-format",
            what = tr!("proj-feat-holes"),
            format = "46"
        );
        assert!(e.to_string().contains(&msg), "{format}: {e}");
    }
    v["format"] = (FORMAT_VERSION + 1).into();
    assert!(matches!(
        decode_version(&v.to_string(), "neu.json"),
        Err(ProjectError::TooNew { .. })
    ));
}

/// Halbmesser aller Zylinderflächen des Körpers der Bohrung.
fn radii(d: &Document) -> Vec<f64> {
    let id = d.snapshot().features[2].id;
    let solid = d
        .body(BodyRef {
            feature: id,
            index: 0,
        })
        .unwrap();
    solid
        .faces
        .iter()
        .filter_map(|(_, f)| match &f.surface {
            Surface::Cylinder { radius, .. } => Some(*radius),
            _ => None,
        })
        .collect()
}

/// Andere Bibliothek, anderer Rechner, andere Sprache: Es gelten die Maße der Datei.
#[test]
fn dims_come_from_the_file_not_from_the_library() {
    let (s, h) = with_hole();
    let odd = ThreadDims {
        major: 10.4,
        pitch_diameter: 9.7,
        minor: 9.1,
        pitch: 0.9,
    };
    // Bekannte Bezeichnung mit anderen Maßen als in dieser Bibliothek und eine unbekannte.
    for (designation, class) in [("M10x1.5", "6H"), ("M10x9", "99Z")] {
        let library = thread_library::dims(ThreadStandard::IsoMetric, designation, class, true);
        assert_ne!(library, Some(odd));
        assert_eq!(library.is_some(), designation == "M10x1.5");
        let spec = ThreadSpec {
            standard: ThreadStandard::IsoMetric,
            designation: designation.into(),
            class: class.into(),
            right_handed: true,
            dims: odd,
        };
        let s = swapped(
            &s,
            HoleFeature {
                tap: HoleTap::Tapped {
                    thread: spec,
                    range: None,
                },
                ..h.clone()
            },
        );
        let text = with_lang(&german(), || encode_version(&s).unwrap());
        assert_eq!(with_lang(&english(), || encode_version(&s).unwrap()), text);
        for lang in [german(), english()] {
            with_lang(&lang, || {
                let back = decode_version(&text, "test").unwrap();
                assert_eq!(hole_of(&back), hole_of(&s));
                let d = Document::from_snapshot(back, 0.1).unwrap();
                assert_eq!(d.features()[2].status, FeatureStatus::Ok);
                let r = radii(&d);
                assert_eq!(r.len(), 2, "{r:?}");
                assert!(r.iter().all(|r| (r - 4.55).abs() < 1e-9), "{r:?}");
            });
        }
    }
}

/// Alle Zahlen im Baum `v` unter dem Pfad `at`.
fn numbers(v: &serde_json::Value, at: String, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Number(n) if n.is_f64() => out.push(at),
        serde_json::Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                numbers(x, format!("{at}/{i}"), out);
            }
        }
        serde_json::Value::Object(o) => {
            for (k, x) in o {
                numbers(x, format!("{at}/{k}"), out);
            }
        }
        _ => {}
    }
}

/// Bohrungen, die zusammen jede Zahl des Formats enthalten.
fn full_holes(h: &HoleFeature) -> Vec<HoleFeature> {
    let range = Some(ThreadRange {
        length: 20.5,
        offset: 0.5,
    });
    vec![
        HoleFeature {
            placement: HolePlacement::AtPoint {
                plane: PlaneBase::Face(face("oben")),
                point: HolePoint::Free(DVec2::new(1.5, 2.5)),
                edges: vec![HoleEdge {
                    edge: edge(),
                    distance: 5.5,
                    opposite: true,
                }],
            },
            shape: HoleShape::Counterbore {
                diameter: 18.5,
                depth: 6.5,
            },
            tap: tapped(ThreadStandard::IsoMetric, true, range),
            ..h.clone()
        },
        HoleFeature {
            shape: HoleShape::Countersink {
                diameter: 20.5,
                angle: 90.5,
            },
            tap: HoleTap::Tapered {
                standard: ThreadStandard::Npt,
                designation: "x".into(),
                dims: TaperDims {
                    drill: 11.5,
                    useful_length: 10.5,
                    pitch: 1.5,
                    half_angle: 1.5,
                },
            },
            extent: HoleExtent::To {
                target: HoleTarget::Point(PointRef::Origin),
            },
            ..h.clone()
        },
    ]
}

#[test]
fn bad_numbers_in_the_file_are_an_error() {
    let (s, h) = with_hole();
    let mut count = 0;
    for h in full_holes(&h) {
        let text = encode_version(&swapped(&s, h)).unwrap();
        let v = value(&text);
        let mut paths = Vec::new();
        numbers(
            &v["features"][2]["art"],
            "/features/2/art".into(),
            &mut paths,
        );
        count += paths.len();
        for p in paths {
            // `null` schreibt serde_json für NaN; `MARKE` wird zu einer Zahl jenseits von f64.
            for bad in [
                serde_json::Value::Null,
                serde_json::json!(1e300),
                serde_json::json!("MARKE"),
            ] {
                let mut v = v.clone();
                *v.pointer_mut(&p).unwrap() = bad.clone();
                let text = v.to_string().replace("\"MARKE\"", "1e999");
                assert!(
                    matches!(
                        decode_version(&text, "test"),
                        Err(ProjectError::Corrupt { .. })
                    ),
                    "{p} = {bad}"
                );
            }
        }
    }
    assert_eq!(count, 34);
}

#[test]
fn non_finite_values_are_never_written() {
    let (s, h) = with_hole();
    let nan = f64::NAN;
    let bad = [
        HoleFeature {
            diameter: nan,
            ..h.clone()
        },
        HoleFeature {
            // Darf nicht still zu „Flach“ werden.
            tip_angle: Some(nan),
            ..h.clone()
        },
        HoleFeature {
            extent: HoleExtent::Distance(f64::INFINITY),
            ..h.clone()
        },
        HoleFeature {
            tap: tapped(
                ThreadStandard::IsoMetric,
                true,
                Some(ThreadRange {
                    length: nan,
                    offset: 0.0,
                }),
            ),
            ..h.clone()
        },
    ];
    for h in bad {
        assert!(
            matches!(
                encode_version(&swapped(&s, h.clone())),
                Err(ProjectError::Invalid(_))
            ),
            "{h:?}"
        );
    }
}

#[test]
fn impossible_structure_is_an_error() {
    let (s, h) = with_hole();
    let full = full_holes(&h).remove(0);
    let good = value(&encode_version(&swapped(&s, full)).unwrap());
    let art = &good["features"][2]["art"];
    let refused = |art: serde_json::Value| {
        let mut v = good.clone();
        v["features"][2]["art"] = art;
        match decode_version(&v.to_string(), "test") {
            Err(e @ ProjectError::Corrupt { .. }) => e.to_string(),
            other => panic!("Fehler erwartet, aber {:?}", other.map(|_| ())),
        }
    };

    // Mehr als zwei Bezugskanten.
    let mut a = art.clone();
    let e = a["platzierung"]["kanten"][0].clone();
    a["platzierung"]["kanten"] = serde_json::json!([e, e, e]);
    let text = refused(a);
    assert!(text.contains(&tr!("hole-error-edges-count")), "{text}");
    assert!(text.contains("Bohrung 1"), "{text}");

    // Unbekannte Namen.
    for p in ["/form/typ", "/gewindetyp/norm", "/platzierung/typ"] {
        let mut a = art.clone();
        *a.pointer_mut(p).unwrap() = "gibt_es_nicht".into();
        refused(a);
    }

    // Punktnummer jenseits jeder Liste.
    let mut v = value(&encode_version(&s).unwrap());
    v["features"][2]["art"]["platzierung"]["punkte"][0]["punkt"] = (u64::from(u32::MAX) + 1).into();
    assert!(matches!(
        decode_version(&v.to_string(), "test"),
        Err(ProjectError::Corrupt { .. })
    ));
}

/// Endliche Werte außerhalb des Erlaubten laden; die Bohrung meldet ihren Fehler selbst.
#[test]
fn out_of_range_values_load_and_the_feature_reports_them() {
    let (s, h) = with_hole();
    for h in [
        HoleFeature {
            diameter: -4.0,
            ..h.clone()
        },
        HoleFeature {
            tip_angle: Some(400.0),
            ..h.clone()
        },
        HoleFeature {
            placement: HolePlacement::FromSketch(vec![]),
            ..h.clone()
        },
    ] {
        let text = encode_version(&swapped(&s, h.clone())).unwrap();
        let back = decode_version(&text, "test").unwrap();
        assert_eq!(hole_of(&back), &h);
        let d = Document::from_snapshot(back, 0.1).unwrap();
        assert!(
            matches!(d.features()[2].status, FeatureStatus::Error(_)),
            "{h:?}: {:?}",
            d.features()[2].status
        );
    }
}

/// Die Nummer 44 gehört der Schale (TP 13): Eine Datei mit dieser Nummer ohne Schale lädt trotzdem.
#[test]
fn number_44_without_unknown_content_loads() {
    let (d, ..) = base();
    let text = encode_version(&d.snapshot()).unwrap();
    let mut v = value(&text);
    v["format"] = 44.into();
    let back = decode_version(&v.to_string(), "test").unwrap();
    assert_eq!(encode_version(&back).unwrap(), text);
}

/// Frühere Stände schrieben zur grauen Spitze bei „Alle“ eine Formel in die Datei: Sie geht weiter
/// auf, ohne die Formel und mit dem Winkel.
#[test]
fn a_tip_formula_at_all_still_loads() {
    let (s, h) = with_hole();
    let mut s = swapped(
        &s,
        HoleFeature {
            tip_angle: Some(118.0),
            extent: HoleExtent::Distance(20.0),
            ..h
        },
    );
    let tip = FieldKey::SpitzenWinkel;
    s.features[2].formulas.insert(tip, "236/2".into());
    let mut file = value(&encode_version(&s).unwrap());
    fn set_all(v: &mut serde_json::Value) -> usize {
        match v {
            serde_json::Value::Object(o) => {
                let mut n = 0;
                for (k, v) in o.iter_mut() {
                    if k == "grenze" {
                        *v = serde_json::json!({ "typ": "alle" });
                        n += 1;
                    } else {
                        n += set_all(v);
                    }
                }
                n
            }
            serde_json::Value::Array(a) => a.iter_mut().map(set_all).sum(),
            _ => 0,
        }
    }
    assert_eq!(set_all(&mut file), 1);
    let back = decode_version(&file.to_string(), "test").unwrap();
    let hole = hole_of(&back);
    assert_eq!(
        (&hole.extent, hole.tip_angle),
        (&HoleExtent::All, Some(118.0))
    );
    assert!(back.features[2].formulas.is_empty());
}

/// Schale (44), versetzte Fläche (45) und Bohrung (46) in einem Dokument: 46, und alle kommen unverändert zurück. Die
/// Schale allein braucht nur 44.
#[test]
fn a_shell_and_a_hole_share_a_file() {
    let (mut d, q, s, ids) = base();
    let hole = d
        .add_feature("Bohrung 1", FeatureKind::Hole(Box::new(simple(s, &ids))))
        .unwrap();
    let body = BodyRef {
        feature: hole,
        index: 0,
    };
    let shell = |body| {
        FeatureKind::Shell(ShellSpec {
            targets: vec![ShellTarget {
                body,
                faces: Vec::new(),
            }],
            tangent_chain: true,
            kind: ShellKind::Sharp,
            direction: ShellDirection::Inside,
            inside: 1.0,
            outside: 0.0,
        })
    };
    let hollow = d.add_feature("Schale 1", shell(body)).unwrap();
    // Dazu eine versetzte Fläche (45).
    let offset = FeatureKind::OffsetFaces(OffsetFacesSpec {
        picks: vec![FacePick {
            body: BodyRef {
                feature: hollow,
                index: 0,
            },
            faces: vec![top_face(&d, hollow)],
        }],
        distance: 1.0,
    });
    d.add_feature("Versetzen 1", offset).unwrap();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), 46);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), 46);
    let back = decode_version(&text, "test").unwrap();
    for (a, b) in back.features[2..].iter().zip(&snap.features[2..]) {
        assert_eq!(a.kind, b.kind);
    }
    assert_eq!(encode_version(&back).unwrap(), text);

    let (mut d, _, _, _) = base();
    d.add_feature(
        "Schale 1",
        shell(BodyRef {
            feature: q,
            index: 0,
        }),
    )
    .unwrap();
    assert_eq!(format_of(&encode_version(&d.snapshot()).unwrap()), 44);
}

/// Eigene Gewinde kennt das Dateiformat noch nicht: Speichern lehnt ab, statt sie zu verlieren.
#[test]
fn a_custom_thread_refuses_to_save() {
    let (s, h) = with_hole();
    let tapered = HoleTap::Tapered {
        standard: ThreadStandard::Custom,
        designation: "Test".into(),
        dims: TaperDims {
            drill: 8.5,
            useful_length: 10.0,
            pitch: 1.5,
            half_angle: 1.8,
        },
    };
    for lang in [german(), english()] {
        with_lang(&lang, || {
            for tap in [tapped(ThreadStandard::Custom, true, None), tapered.clone()] {
                let h = HoleFeature { tap, ..h.clone() };
                match encode_version(&swapped(&s, h)) {
                    Err(ProjectError::Invalid(m)) => {
                        assert_eq!(m, tr!("proj-custom-thread-not-storable"));
                    }
                    r => panic!("{r:?}"),
                }
            }
        });
    }
    encode_version(&s).unwrap();
}
