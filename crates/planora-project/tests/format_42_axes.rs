//! Dateiformat 42 (TP 7 Nachtrag Achsstrecken): Achsen als Quelle. Eine eingezogene
//! Konstruktionsachse und jede Achse als Quelle von „Auf Fläche projizieren“ (auch in Schnittkurve
//! und Drehprofil) brauchen Format 42; alle anderen Dokumente bleiben bytegleich, auch alte mit
//! eingezogenen Ursprungs- oder BKS-Achsen (deren Linie beim Neuberechnen die feste
//! Fusion-Strecke wird).

use planora_feature::axes::{AxisDef, AxisFeature};
use planora_feature::planes::{AxisRef, PlaneBase, PointRef, StdAxis};
use planora_feature::*;
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::helpers::Included;
use planora_sketch::model::{CurveKind, Sketch};

/// Die Nummer dieses Formats (steht nur hier).
const AXIS_FORMAT: u32 = 42;

/// Probe im Format 39, geschrieben vom Stand vor Format 41.
const PROBE_39: &str = include_str!("probe_format39/ebenen_achsen_punkte.json");

fn value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

fn format_of(text: &str) -> u64 {
    value(text)["format"].as_u64().unwrap()
}

fn load_err(v: &serde_json::Value) -> ProjectError {
    decode_version(&v.to_string(), "x.json").unwrap_err()
}

fn close3(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-7
}

/// Skizze auf XY mit je einer eingezogenen Linie (Verweis, Enden) als Ziel einer Kopie.
fn line_sketch(copies: Vec<(IncludeRef, (DVec3, DVec3))>) -> FeatureKind {
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let copies = copies
        .into_iter()
        .map(|(r, (a, b))| {
            let ids = sketch.add_included(&Included::Line(a, b)).unwrap();
            EdgeCopy {
                target: CopyTarget::Curve(ids.curves[0]),
                source: CopySource::Include(r),
                piece: 0,
                of: 1,
            }
        })
        .collect();
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies,
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

/// Achse aus den Grundebenen XY und YZ (Feature 1).
fn axis_doc() -> (Document, FeatureId) {
    let mut d = Document::new();
    let a = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPlanes(
                    PlaneBase::Standard(StandardPlane::XY),
                    PlaneBase::Standard(StandardPlane::YZ),
                ),
            }),
        )
        .unwrap();
    (d, a)
}

/// [`axis_doc`] mit einer Skizze, die die Achse einzieht (Feature 2).
fn included_axis() -> (Document, FeatureId, FeatureId) {
    let (mut d, a) = axis_doc();
    let s = d
        .add_feature(
            "Skizze 1",
            line_sketch(vec![(
                IncludeRef::ConstructionAxis(a),
                (DVec3::new(-5.0, 0.0, 0.0), DVec3::new(5.0, 0.0, 0.0)),
            )]),
        )
        .unwrap();
    assert_eq!(d.feature(s).unwrap().status, FeatureStatus::Ok);
    (d, a, s)
}

/// Kopien der Skizze `s` im Stand.
fn copies_of(snap: &Snapshot, s: FeatureId) -> Vec<EdgeCopy> {
    let f = snap.features.iter().find(|f| f.id == s).unwrap();
    let FeatureKind::Sketch(sf) = &f.kind else {
        panic!("keine Skizze")
    };
    sf.copies.clone()
}

#[test]
fn an_included_construction_axis_needs_42_and_roundtrips() {
    // Format 43 (Sperre und Isolierung, TP 8 Etappe 3) kam danach.
    const { assert!(FORMAT_VERSION >= AXIS_FORMAT) };
    let (d, a) = axis_doc();
    assert!(required_format(&d.snapshot()) < AXIS_FORMAT);
    let (d, _, s) = included_axis();
    let snap = d.snapshot();
    assert_eq!(required_format(&snap), AXIS_FORMAT);
    let text = encode_version(&snap).unwrap();
    assert_eq!(format_of(&text), u64::from(AXIS_FORMAT));
    assert!(text.contains("\"konstruktionsachse\""), "{text}");
    let back = decode_version(&text, "x.json").unwrap();
    let copies = copies_of(&back, s);
    assert_eq!(copies, copies_of(&snap, s));
    assert_eq!(
        copies[0].source,
        CopySource::Include(IncludeRef::ConstructionAxis(a))
    );
    assert_eq!(encode_version(&back).unwrap(), text);
    // Auch gelöscht bleibt der Bezug (verlorener Bezug mit Warnung) und braucht Format 42.
    let mut d = d;
    d.delete(a).unwrap();
    assert!(d.feature(s).unwrap().warning().is_some());
    assert_eq!(required_format(&d.snapshot()), AXIS_FORMAT);
    let text = encode_version(&d.snapshot()).unwrap();
    let back = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.1).unwrap();
    assert!(back.feature(s).unwrap().warning().is_some());
}

/// Die drei Achsen als Quelle (Task 3) in jeder Herkunft, die eine Quelle trägt: „Auf Fläche
/// projizieren“, „Schnittkurve“ und die Elemente des Drehprofils.
fn axis_source_copies(source: CurveSource) -> Vec<CopySource> {
    vec![
        CopySource::OnSurface(SurfaceProjection {
            sources: vec![source.clone()],
            faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
            kind: ProjectType::ClosestPoint,
            exact: false,
        }),
        CopySource::Intersection(IntersectionSpec {
            curves: vec![source.clone()],
            targets: vec![IntersectTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
        }),
        CopySource::SpunProfile(SpunSpec {
            selection: SpunSelection::Elements(vec![source]),
            axis: SpunAxis::Ref(AxisRef::Standard(StdAxis::Z)),
            tolerance: 0.1,
            flip: false,
            project: false,
        }),
    ]
}

#[test]
fn every_axis_source_needs_42_and_roundtrips() {
    let (base, a) = axis_doc();
    let mut with_ucs = base.clone();
    let u = with_ucs
        .add_feature(
            "BKS 1",
            FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin))),
        )
        .unwrap();
    let cases = [
        (base.clone(), CurveSource::OriginAxis(StdAxis::X), "achse"),
        (base, CurveSource::ConstructionAxis(a), "konstruktionsachse"),
        (with_ucs, CurveSource::UcsAxis(u, StdAxis::Y), "bks_achse"),
    ];
    for (d, source, typ) in cases {
        let before = required_format(&d.snapshot());
        assert!(before < AXIS_FORMAT, "{source:?}");
        for copy in axis_source_copies(source.clone()) {
            let mut d = d.clone();
            let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
            let ids = sketch
                .add_included(&Included::Line(DVec3::ZERO, DVec3::X))
                .unwrap();
            let s = d
                .add_feature(
                    "Skizze 1",
                    FeatureKind::Sketch(SketchFeature {
                        sketch,
                        plane: SketchPlane::Standard(StandardPlane::XY),
                        copies: vec![EdgeCopy {
                            target: CopyTarget::Curve(ids.curves[0]),
                            source: copy.clone(),
                            piece: 0,
                            of: 1,
                        }],
                        formulas: Default::default(),
                        text_formulas: Default::default(),
                    }),
                )
                .unwrap();
            let snap = d.snapshot();
            assert_eq!(required_format(&snap), AXIS_FORMAT, "{copy:?}");
            let text = encode_version(&snap).unwrap();
            assert_eq!(format_of(&text), u64::from(AXIS_FORMAT));
            assert!(text.contains(&format!("\"{typ}\"")), "{text}");
            let back = decode_version(&text, "x.json").unwrap();
            assert_eq!(copies_of(&back, s)[0].source, copy);
            assert_eq!(encode_version(&back).unwrap(), text);
            // In einer älteren Datei gibt es die Quelle nicht.
            let mut v = value(&text);
            v["format"] = before.into();
            let expected = tr!(
                "proj-since-format",
                what = tr!("proj-l-axis-source"),
                format = AXIS_FORMAT.to_string()
            );
            let e = load_err(&v).to_string();
            assert!(e.contains(&expected), "{copy:?}: {e}");
        }
    }
}

/// Ein Stand im Format 41: ein BKS am Ursprung und eine Skizze mit eingezogener Ursprungsachse X
/// und BKS-Achse Y in alter Länge (±30 mm),
/// ohne Berechnung gebaut wie eine alte Datei.
fn old_41_file() -> (String, FeatureId) {
    let mut s = Document::new().snapshot();
    let mut push = |name: &str, kind: FeatureKind| {
        let id = FeatureId(s.next_id);
        s.features.push(SnapshotFeature {
            id,
            name: name.into(),
            suppressed: false,
            kind,
            formulas: Formulas::new(),
            body_keys: vec![],
        });
        s.next_id += 1;
        s.marker = s.features.len();
        id
    };
    let u = push(
        "BKS 1",
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin))),
    );
    let sketch = push(
        "Skizze 1",
        line_sketch(vec![
            (
                IncludeRef::Axis(StdAxis::X),
                (DVec3::new(-30.0, 0.0, 0.0), DVec3::new(30.0, 0.0, 0.0)),
            ),
            (
                IncludeRef::UcsAxis(u, StdAxis::Y),
                (DVec3::new(0.0, -30.0, 0.0), DVec3::new(0.0, 30.0, 0.0)),
            ),
        ]),
    );
    let text = encode_version(&s).unwrap();
    assert_eq!(format_of(&text), 41);
    (text, sketch)
}

/// Spec-Entscheidung 7: Eine alte Datei mit eingezogener Ursprungsachse lädt; beim Neuberechnen
/// wird die Linie die feste Fusion-Strecke, und erneut gespeichert bleibt die alte Formatnummer.
#[test]
fn an_old_origin_axis_include_loads_and_stays_old() {
    let (text, s) = old_41_file();
    let doc = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.1).unwrap();
    let f = doc.feature(s).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert!(f.warning().is_none(), "{:?}", f.warning());
    let sk = doc.sketch_of(s).unwrap();
    let copies = copies_of(&doc.snapshot(), s);
    assert_eq!(copies.len(), 2);
    let ends = |c: &EdgeCopy| {
        let CopyTarget::Curve(id) = c.target else {
            panic!("{c:?}")
        };
        let CurveKind::Line { a, b } = sk.curve(id).unwrap().kind else {
            panic!("keine Linie")
        };
        (sk.point_xyz(a).unwrap(), sk.point_xyz(b).unwrap())
    };
    let (a, b) = ends(&copies[0]);
    assert!(close3(a, DVec3::new(1.75, 0.0, 0.0)), "{a}");
    assert!(close3(b, DVec3::new(22.5, 0.0, 0.0)), "{b}");
    let (a, b) = ends(&copies[1]);
    assert!(close3(a, DVec3::new(0.0, 11.75, 0.0)), "{a}");
    assert!(close3(b, DVec3::new(0.0, 22.5, 0.0)), "{b}");
    let again = encode_version(&doc.snapshot()).unwrap();
    assert_eq!(format_of(&again), 41);
    assert_eq!(required_format(&doc.snapshot()), 41);
}

#[test]
fn documents_without_new_axis_sources_stay_byte_identical() {
    // Alte Achsquellen (eingezogene Ursprungs- und BKS-Achsen) brauchen kein neues Format: Die
    // alte Probe (Format 39, eingezogene Ursprungsachse) bleibt Byte für Byte stehen.
    let snap = decode_version(PROBE_39, "x.json").unwrap();
    assert_eq!(format_of(PROBE_39), 39);
    assert_eq!(required_format(&snap), 39);
    assert_eq!(encode_version(&snap).unwrap(), PROBE_39);
    // Ebenso eine Datei im Format 41 mit Ursprungs- und BKS-Achse als Quelle.
    let (text, _) = old_41_file();
    let snap = decode_version(&text, "x.json").unwrap();
    assert_eq!(required_format(&snap), 41);
    assert_eq!(encode_version(&snap).unwrap(), text);
}

#[test]
fn an_axis_source_in_an_older_file_is_rejected() {
    let (d, _, _) = included_axis();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = (AXIS_FORMAT - 1).into();
    let expected = tr!(
        "proj-since-format",
        what = tr!("proj-l-axis-source"),
        format = AXIS_FORMAT.to_string()
    );
    let e = load_err(&v).to_string();
    assert!(e.contains(&expected), "{e}");
}

#[test]
fn a_file_from_the_future_is_too_new() {
    let (d, _, _) = included_axis();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = (FORMAT_VERSION + 1).into();
    match load_err(&v) {
        ProjectError::TooNew { found, .. } => assert_eq!(found, FORMAT_VERSION + 1),
        e => panic!("{e:?}"),
    }
}
