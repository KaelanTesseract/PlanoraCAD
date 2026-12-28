//! Dateiformat 41 (TP 7 Etappe 3 Task 3): Benutzerkoordinatensysteme (BKS), die Bezüge auf ihre
//! Kinder (O, X, Y, Z, XY, XZ, YZ) und die Augen dieser Kinder. Nur ein Dokument mit einem BKS
//! oder einem Bezug darauf wird mit Format 41 geschrieben; alle anderen bleiben bytegleich.

use planora_drawing::BodyKey;
use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis,
    UvDirection,
};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::*;
use planora_i18n::tr;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_project::{
    FORMAT_VERSION, ProjectError, decode_version, encode_version, required_format,
};
use planora_sketch::helpers::Included;
use planora_sketch::model::Sketch;
use planora_sketch::{CurveId, PieceRef, PointId, ProfileRef};
use std::collections::BTreeSet;

/// Die Nummer dieses Formats (steht nur hier).
const UCS_FORMAT: u32 = 41;

/// Probe im Format davor mit Ebenen, Achsen, Punkten, einer Skizze auf einer Ebene, einem
/// eingezogenen Punkt und eigenen Augen, geschrieben vom Stand vor Format 41.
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

fn axis(def: AxisDef) -> FeatureKind {
    FeatureKind::Axis(AxisFeature { def })
}

fn point(def: PointDef) -> FeatureKind {
    FeatureKind::Point(PointFeature { def })
}

fn xy() -> PlaneBase {
    PlaneBase::Standard(StandardPlane::XY)
}

/// Skizze auf `plane` mit einem Rechteck und den Kopien `copies` (Ziel je ein eingezogener Punkt).
fn sketch_on(plane: SketchPlane, copies: Vec<CopySource>) -> FeatureKind {
    let mut sketch = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    sketch
        .add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(5.0, 4.0))
        .unwrap();
    let copies = copies
        .into_iter()
        .enumerate()
        .map(|(k, source)| {
            let at = Included::Point(DVec3::new(k as f64, 60.0, 0.0));
            EdgeCopy {
                target: CopyTarget::Point(sketch.add_included(&at).unwrap().points[0]),
                source,
                piece: 0,
                of: 1,
            }
        })
        .collect();
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies,
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

fn world_sketch(copies: Vec<CopySource>) -> FeatureKind {
    sketch_on(SketchPlane::Standard(StandardPlane::XY), copies)
}

/// Quader (1), Zylinder (2) und Skizze mit einem Rechteck auf XY (3).
fn base() -> (Document, FeatureId, FeatureId, FeatureId) {
    let mut d = Document::new();
    let cube = d
        .add_feature(
            "Quader 1",
            FeatureKind::Box {
                size: DVec3::splat(10.0),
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
    let sketch = d.add_feature("Skizze 1", world_sketch(vec![])).unwrap();
    (d, cube, cyl, sketch)
}

fn probe_39() -> Document {
    let (mut d, cube, _, sketch) = base();
    let p = d
        .add_feature("Punkt 1", point(PointDef::AtPoint(PointRef::Origin)))
        .unwrap();
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::TwoPoints(
                PointRef::Construction(p),
                PointRef::SketchPoint {
                    sketch,
                    point: PointId::from_index(1),
                },
            )),
        )
        .unwrap();
    let mut versatz = PlaneFeature::new(PlaneDef::Offset {
        base: xy(),
        distance: 3.0,
        to: None,
    });
    versatz.offset = 1.5;
    let e = d
        .add_feature("Ebene 1", FeatureKind::Plane(versatz))
        .unwrap();
    d.add_feature(
        "Ebene 2",
        plane(PlaneDef::Angle {
            axis: AxisRef::Construction(a),
            angle: 30.0,
        }),
    )
    .unwrap();
    d.add_feature(
        "Punkt 2",
        point(PointDef::EdgePlane(
            AxisRef::Edge(edge(cube.0)),
            PlaneBase::Plane(e),
        )),
    )
    .unwrap();
    d.add_feature(
        "Skizze 2",
        sketch_on(
            SketchPlane::OnPlane(e),
            vec![
                CopySource::Include(IncludeRef::ConstructionPoint(p)),
                CopySource::Include(IncludeRef::Axis(StdAxis::Y)),
                CopySource::Include(IncludeRef::Plane(PlaneId::Feature(e))),
            ],
        ),
    )
    .unwrap();
    let mut v = d.visibility().clone();
    v.features.insert(a);
    v.set_origin_shown(StandardPlane::XZ, true);
    d.set_visibility(v);
    d
}

#[test]
fn format39_probe_stays_byte_identical() {
    // Laden und Speichern lässt die alte Datei Byte für Byte stehen.
    let snap = decode_version(PROBE_39, "x.json").unwrap();
    assert_eq!(format_of(PROBE_39), 39);
    assert_eq!(required_format(&snap), 39);
    assert_eq!(encode_version(&snap).unwrap(), PROBE_39);
    // Der gleiche Stand, heute gebaut, ergibt dieselbe Datei.
    let built = probe_39().snapshot();
    assert_eq!(snap.features.len(), built.features.len());
    for (a, b) in snap.features.iter().zip(&built.features) {
        assert!(same_kind(&a.kind, &b.kind), "{}", b.name);
    }
    assert_eq!(encode_version(&built).unwrap(), PROBE_39);
}

fn origin_ucs() -> UcsFeature {
    UcsFeature::new(SnapRef::Point(PointRef::Origin))
}

/// [`base`] mit einem BKS am Ursprung (Feature 4).
fn with_ucs() -> (Document, FeatureId) {
    let (mut d, _, _, _) = base();
    let u = d
        .add_feature("BKS 1", FeatureKind::Ucs(origin_ucs()))
        .unwrap();
    (d, u)
}

/// Schreibt den Stand mit Format 41, liest ihn zurück und vergleicht alles, was dieses Format
/// neu enthält; der zweite Schreibvorgang muss bytegleich sein. Liefert die Datei.
fn assert_41_roundtrip(snap: &Snapshot) -> serde_json::Value {
    assert_eq!(required_format(snap), UCS_FORMAT);
    let text = encode_version(snap).unwrap();
    assert_eq!(format_of(&text), u64::from(UCS_FORMAT));
    let back = decode_version(&text, "x.json").unwrap();
    assert_eq!(back.features.len(), snap.features.len());
    for (a, b) in back.features.iter().zip(&snap.features) {
        assert_eq!(a.id, b.id);
        assert!(same_kind(&a.kind, &b.kind), "{}: {:?}", b.name, a.kind);
        assert_eq!(a.formulas, b.formulas);
    }
    assert_eq!(back.materials.analyses, snap.materials.analyses);
    assert_eq!(back.visibility, snap.visibility);
    assert_eq!(encode_version(&back).unwrap(), text);
    value(&text)
}

#[test]
fn a_ucs_needs_format_41() {
    // Format 42 (Achsstrecken, TP 7 Nachtrag) und 43 (Sperre und Isolierung, TP 8 Etappe 3)
    // kamen danach.
    const { assert!(FORMAT_VERSION >= UCS_FORMAT) };
    let (d, _, _, _) = base();
    assert!(required_format(&d.snapshot()) < UCS_FORMAT);
    let (mut d, u) = with_ucs();
    d.update(u, |k| {
        if let FeatureKind::Ucs(f) = k {
            f.angles = [10.0, 20.0, 30.0];
            f.offsets = [1.0, -2.0, 3.0];
        }
    })
    .unwrap();
    let v = assert_41_roundtrip(&d.snapshot());
    let art = &v["features"][3]["art"];
    assert_eq!(art["typ"], "benutzerkoordinatensystem");
    assert_eq!(art["fang"]["typ"], "punkt");
    assert_eq!(art["fang"]["punkt"]["typ"], "ursprung");
    assert!(art.get("z_achse").is_none() && art.get("x_achse").is_none());
    for (key, want) in [
        ("winkel_x", 10.0),
        ("winkel_y", 20.0),
        ("winkel_z", 30.0),
        ("versatz_x", 1.0),
        ("versatz_y", -2.0),
        ("versatz_z", 3.0),
    ] {
        assert_eq!(art[key], want, "{key}");
    }
}

/// Ein unterdrücktes oder zurückgerolltes BKS steht weiter in der Datei.
#[test]
fn a_suppressed_or_rolled_back_ucs_still_needs_41() {
    let (mut d, u) = with_ucs();
    d.set_suppressed(u, true).unwrap();
    assert_41_roundtrip(&d.snapshot());
    d.set_suppressed(u, false).unwrap();
    d.set_marker(3).unwrap();
    assert_41_roundtrip(&d.snapshot());
}

/// Der Stand von [`base`] und dahinter `kind` als Feature 4 ohne Berechnung: So lassen sich auch
/// Bezüge prüfen, die sich hier nicht auflösen lassen.
fn raw(kind: FeatureKind) -> Snapshot {
    let (d, _, _, _) = base();
    let mut s = d.snapshot();
    if let FeatureKind::Canvas(c) = &kind {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(3, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let bytes: std::sync::Arc<[u8]> = png.into_inner().into();
        let image = CanvasImage {
            hash: image_hash(&bytes),
            bytes,
            format: planora_exchange::ImageFormat::Png,
            width: 3,
            height: 2,
        };
        s.images.insert(c.image, std::sync::Arc::new(image));
    }
    push(s, "Nutzer", kind)
}

fn push(mut s: Snapshot, name: &str, kind: FeatureKind) -> Snapshot {
    s.features.push(SnapshotFeature {
        id: FeatureId(s.next_id),
        name: name.into(),
        suppressed: false,
        kind,
        formulas: Formulas::new(),
        body_keys: vec![],
    });
    s.next_id += 1;
    s.marker = s.features.len();
    s
}

const CURVE_SPOTS: [CurveAt; 4] = [
    CurveAt::Start,
    CurveAt::Middle,
    CurveAt::End,
    CurveAt::Center,
];

fn snaps() -> Vec<SnapRef> {
    let (cube, sketch) = (1, FeatureId(3));
    let mut out = vec![
        SnapRef::Point(PointRef::Origin),
        SnapRef::Point(PointRef::EdgeEnd {
            edge: edge(cube),
            end: true,
        }),
        SnapRef::Point(PointRef::SketchPoint {
            sketch,
            point: PointId::from_index(1),
        }),
        SnapRef::Point(PointRef::Construction(FeatureId(99))),
    ];
    for at in CURVE_SPOTS {
        for curve in [
            AxisEdgeRef::Body(edge(cube)),
            AxisEdgeRef::Sketch {
                sketch,
                curve: CurveId::from_index(2),
            },
        ] {
            out.push(SnapRef::Curve { curve, at });
        }
    }
    let mut spots = vec![
        FaceAt::Center,
        FaceAt::AxisStart,
        FaceAt::AxisMiddle,
        FaceAt::AxisEnd,
    ];
    spots.extend(CURVE_SPOTS.map(|at| FaceAt::OnEdge {
        edge: edge(cube),
        at,
    }));
    out.extend(spots.into_iter().map(|at| SnapRef::Face {
        face: face(2, "side"),
        at,
    }));
    let piece = |curve| PieceRef {
        curve: CurveId::from_index(curve),
        u0: 0.0,
        u1: 1.0,
        left: true,
        len: 5.0,
    };
    out.extend(
        [
            ProfileSel::Index(0),
            ProfileSel::Refs(vec![ProfileRef {
                outer: vec![piece(0), piece(1)],
                holes: vec![piece(2)],
            }]),
            ProfileSel::Faces(vec![face(cube, "top")]),
            ProfileSel::Curves(vec![CurveId::from_index(3)]),
        ]
        .map(|profile| SnapRef::Profile { sketch, profile }),
    );
    out
}

#[test]
fn every_snap_and_direction_roundtrips() {
    for snap in snaps() {
        assert_41_roundtrip(&raw(FeatureKind::Ucs(UcsFeature::new(snap))));
    }
    let dirs = [
        DirRef::Axis(AxisRef::Standard(StdAxis::Y)),
        DirRef::Axis(AxisRef::Edge(edge(1))),
        DirRef::Axis(AxisRef::SketchLine {
            sketch: FeatureId(3),
            curve: CurveId::from_index(0),
        }),
        DirRef::Axis(AxisRef::Construction(FeatureId(99))),
        DirRef::Plane(xy()),
        DirRef::Plane(PlaneBase::Face(face(1, "top"))),
        DirRef::Plane(PlaneBase::Plane(FeatureId(99))),
        DirRef::Revolved(face(2, "side")),
    ];
    for dir in dirs {
        // Z und X stehen getrennt in der Datei; jeweils nur eine gesetzt fällt ein Tausch auf.
        let mut z = origin_ucs();
        z.z_axis = Some(dir.clone());
        assert_41_roundtrip(&raw(FeatureKind::Ucs(z)));
        let mut x = origin_ucs();
        x.x_axis = Some(dir);
        assert_41_roundtrip(&raw(FeatureKind::Ucs(x)));
    }
}

/// Ein Profil, wie es die App wählt: nach dem Laden rechnet das BKS dieselbe Lage.
#[test]
fn a_profile_snap_computes_after_loading() {
    let (mut d, _, _, sketch) = base();
    let sk = match &d.feature(sketch).unwrap().kind {
        FeatureKind::Sketch(s) => &s.sketch,
        _ => unreachable!(),
    };
    let refs = sk.legacy_migration().resolvable(0).unwrap().to_vec();
    let u = d
        .add_feature(
            "BKS 1",
            FeatureKind::Ucs(UcsFeature::new(SnapRef::Profile {
                sketch,
                profile: ProfileSel::Refs(refs),
            })),
        )
        .unwrap();
    let want = d.ucs_frame(u).unwrap();
    assert!(want.origin.distance(DVec3::new(2.5, 2.0, 0.0)) < 1e-9);
    let text = assert_41_roundtrip(&d.snapshot()).to_string();
    let back = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.1).unwrap();
    assert_eq!(back.ucs_frame(u).unwrap(), want);
}

#[test]
fn formulas_of_all_six_numbers_roundtrip() {
    let (mut d, _, _, _) = base();
    let texts = [
        (FieldKey::WinkelX, "2*15"),
        (FieldKey::WinkelY, "10+1"),
        (FieldKey::WinkelZ, "-45"),
        (FieldKey::VersatzX, "1/2"),
        (FieldKey::VersatzY, "3*4"),
        (FieldKey::VersatzZ, "7-9"),
    ];
    let u = d
        .add_feature_with_formulas(
            "BKS 1",
            FeatureKind::Ucs(origin_ucs()),
            texts.map(|(k, t)| (k, t.to_string())).into(),
        )
        .unwrap();
    let v = assert_41_roundtrip(&d.snapshot());
    let feature = &v["features"][3];
    assert_eq!(feature["formeln"]["winkel_x"], "2*15");
    assert_eq!(feature["formeln"]["versatz_z"], "7-9");
    let back =
        Document::from_snapshot(decode_version(&v.to_string(), "x.json").unwrap(), 0.1).unwrap();
    let f = back.feature(u).unwrap();
    assert_eq!(f.formulas().len(), 6);
    let FeatureKind::Ucs(ucs) = &f.kind else {
        panic!("{:?}", f.kind)
    };
    assert_eq!(ucs.angles, [30.0, 11.0, -45.0]);
    assert_eq!(ucs.offsets, [0.5, 12.0, -2.0]);
}

/// Eine Skizzenkurve als Profil: Anders als eine alte Profilnummer kommt sie unverändert zurück.
fn curve_profile() -> ProfileSel {
    ProfileSel::Curves(vec![CurveId::from_index(0)])
}

/// Jede Stelle, an der eine Ebene als Bezug steht.
fn plane_users(b: PlaneBase) -> Vec<FeatureKind> {
    let sketch = FeatureId(3);
    let target = || ExtentTarget::Base(b.clone());
    let to_plane = || Extent::ToObject {
        target: target(),
        extend: ExtendMode::SelectedFace,
        offset: 0.0,
    };
    let extrude = |options: ExtrudeOptions| FeatureKind::Extrude {
        sketch,
        profiles: curve_profile(),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let mut ucs = origin_ucs();
    ucs.x_axis = Some(DirRef::Plane(b.clone()));
    vec![
        plane(PlaneDef::Offset {
            base: b.clone(),
            distance: 2.0,
            to: None,
        }),
        plane(PlaneDef::Mid {
            a: b.clone(),
            b: xy(),
        }),
        plane(PlaneDef::Mid {
            a: xy(),
            b: b.clone(),
        }),
        plane(PlaneDef::Tangent {
            face: face(2, "side"),
            base: b.clone(),
            angle: 0.0,
        }),
        plane(PlaneDef::Perpendicular {
            base: PerpBase::Flat(b.clone()),
            direction: UvDirection::U,
            distance: 1.0,
            reference: None,
        }),
        axis(AxisDef::TwoPlanes(b.clone(), xy())),
        axis(AxisDef::TwoPlanes(xy(), b.clone())),
        axis(AxisDef::PerpToFace {
            plane: b.clone(),
            point: PointRef::Origin,
        }),
        point(PointDef::ThreePlanes([xy(), b.clone(), xy()])),
        point(PointDef::EdgePlane(
            AxisRef::Standard(StdAxis::X),
            b.clone(),
        )),
        extrude(ExtrudeOptions {
            start: ExtrudeStart::Object(b.clone()),
            ..Default::default()
        }),
        extrude(ExtrudeOptions {
            extent: to_plane(),
            ..Default::default()
        }),
        extrude(ExtrudeOptions {
            direction: ExtrudeDirection2::TwoSides(Side2 {
                extent: to_plane(),
                distance: 0.0,
                taper: 0.0,
            }),
            ..Default::default()
        }),
        revolve(|o| o.extent = RevolveExtent::ToObject(target())),
        revolve(|o| {
            o.extent = RevolveExtent::Angle;
            o.angle = 90.0;
            o.direction = RevolveDirection::TwoSides(RevolveSide2 {
                extent: RevolveExtent::ToObject(target()),
                angle: 0.0,
            });
        }),
        FeatureKind::Ucs(ucs),
    ]
}

fn revolve(set: impl FnOnce(&mut RevolveOptions)) -> FeatureKind {
    let mut options = RevolveOptions::default();
    set(&mut options);
    FeatureKind::Revolve {
        sketch: FeatureId(3),
        profiles: curve_profile(),
        axis: CurveId::from_index(0),
        options: Some(Box::new(options)),
    }
}

/// Jede Stelle, an der eine Achse als Bezug steht.
fn axis_users(a: AxisRef) -> Vec<FeatureKind> {
    let x = || AxisRef::Standard(StdAxis::X);
    let mut ucs = origin_ucs();
    ucs.z_axis = Some(DirRef::Axis(a.clone()));
    let spun = SpunSpec {
        selection: SpunSelection::Elements(vec![CurveSource::Edge(edge(1))]),
        axis: SpunAxis::Ref(a.clone()),
        tolerance: 0.01,
        flip: false,
        project: false,
    };
    vec![
        plane(PlaneDef::Angle {
            axis: a.clone(),
            angle: 30.0,
        }),
        plane(PlaneDef::TwoEdges {
            a: a.clone(),
            b: x(),
        }),
        plane(PlaneDef::TwoEdges {
            a: x(),
            b: a.clone(),
        }),
        plane(PlaneDef::AlongPath {
            path: PathRef::Axis(a.clone()),
            extent: PathExtent::Absolute,
            value: 1.0,
            tangent_chain: false,
        }),
        point(PointDef::TwoEdges(a.clone(), x())),
        point(PointDef::TwoEdges(x(), a.clone())),
        point(PointDef::EdgePlane(a.clone(), xy())),
        point(PointDef::AlongPath {
            path: PathRef::Axis(a.clone()),
            mode: PathExtent::Absolute,
            value: 1.0,
        }),
        revolve(|o| o.axis = Some(RevolveAxisRef::Axis(a.clone()))),
        world_sketch(vec![CopySource::SpunProfile(spun)]),
        FeatureKind::Ucs(ucs),
    ]
}

/// Jede Stelle, an der ein Punkt als Bezug steht.
fn point_users(p: PointRef) -> Vec<FeatureKind> {
    let o = || PointRef::Origin;
    vec![
        plane(PlaneDef::Offset {
            base: xy(),
            distance: 2.0,
            to: Some(p.clone()),
        }),
        plane(PlaneDef::ThreePoints([o(), p.clone(), o()])),
        plane(PlaneDef::Perpendicular {
            base: PerpBase::Flat(xy()),
            direction: UvDirection::U,
            distance: 1.0,
            reference: Some(p.clone()),
        }),
        plane(PlaneDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(StdAxis::Y)),
            extent: PathExtent::ToObject(p.clone()),
            value: 0.0,
            tangent_chain: false,
        }),
        axis(AxisDef::TwoPoints(p.clone(), o())),
        axis(AxisDef::TwoPoints(o(), p.clone())),
        axis(AxisDef::PerpToFace {
            plane: xy(),
            point: p.clone(),
        }),
        point(PointDef::AtPoint(p.clone())),
        point(PointDef::AlongPath {
            path: PathRef::Axis(AxisRef::Standard(StdAxis::Y)),
            mode: PathExtent::ToObject(p.clone()),
            value: 0.0,
        }),
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(p))),
    ]
}

/// Jede Projektion auf eine Ebene.
fn projection_users(p: PlaneId) -> Vec<FeatureKind> {
    [
        CopySource::Include(IncludeRef::Plane(p.clone())),
        CopySource::OnSurface(SurfaceProjection {
            sources: vec![CurveSource::Edge(edge(1))],
            faces: vec![
                FaceTarget::Face(face(1, "top")),
                FaceTarget::Plane(p.clone()),
            ],
            kind: ProjectType::ClosestPoint,
            exact: false,
        }),
        CopySource::Intersection(IntersectionSpec {
            curves: vec![CurveSource::SketchCurve {
                sketch: FeatureId(3),
                curve: CurveId::from_index(0),
            }],
            targets: vec![IntersectTarget::Plane(p)],
        }),
    ]
    .into_iter()
    .map(|c| world_sketch(vec![c]))
    .collect()
}

const PLANES: [StandardPlane; 3] = [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ];
const AXES: [StdAxis; 3] = [StdAxis::X, StdAxis::Y, StdAxis::Z];

/// Jede Stelle mit einem Bezug auf ein Kind des BKS `u`.
fn child_users(u: FeatureId) -> Vec<FeatureKind> {
    let mut out = vec![world_sketch(vec![CopySource::Include(
        IncludeRef::UcsOrigin(u),
    )])];
    for p in PLANES {
        out.push(sketch_on(SketchPlane::OnUcs(u, p), vec![]));
        out.extend(plane_users(PlaneBase::Ucs(u, p)));
        out.extend(projection_users(PlaneId::Ucs(u, p)));
        out.push(canvas_on(CanvasBase::Ucs(u, p)));
    }
    for a in AXES {
        out.extend(axis_users(AxisRef::Ucs(u, a)));
        out.push(world_sketch(vec![CopySource::Include(
            IncludeRef::UcsAxis(u, a),
        )]));
    }
    out.extend(point_users(PointRef::Ucs(u)));
    out.push(world_sketch(vec![CopySource::OnSurface(
        SurfaceProjection {
            sources: vec![CurveSource::UcsOrigin(u)],
            faces: vec![FaceTarget::Face(face(1, "top"))],
            kind: ProjectType::ClosestPoint,
            exact: false,
        },
    )]));
    out.push(world_sketch(vec![CopySource::Intersection(
        IntersectionSpec {
            curves: vec![CurveSource::UcsOrigin(u)],
            targets: vec![IntersectTarget::Face(face(1, "top"))],
        },
    )]));
    out.push(world_sketch(vec![CopySource::SpunProfile(SpunSpec {
        selection: SpunSelection::Elements(vec![CurveSource::UcsOrigin(u)]),
        axis: SpunAxis::Ref(AxisRef::Standard(StdAxis::Z)),
        tolerance: 0.1,
        flip: false,
        project: false,
    })]));
    out
}

/// Leinwand auf `base` (Bild 7, siehe [`raw`]).
fn canvas_on(base: CanvasBase) -> FeatureKind {
    FeatureKind::Canvas(CanvasFeature::new(ImageId(7), base))
}

/// Analysen mit einer Kinderebene als Bezugsebene bzw. Richtung, ab `k == 3` mit einer
/// Kinderachse als Richtung.
fn child_analyses(d: &mut Document, u: FeatureId, k: usize) {
    let b = PlaneBase::Ucs(u, StandardPlane::XZ);
    let reference = if k < 3 {
        DirectionRef::Plane(b.clone())
    } else {
        DirectionRef::UcsAxis(u, StdAxis::Y)
    };
    let bodies = vec![BodyKey {
        feature: 1,
        index: 0,
    }];
    let id = match k {
        0 => d.add_section(SectionDef::new(b)),
        1 | 3 => d.add_draft(DraftDef::new(
            bodies,
            PullDirection {
                reference,
                flip: true,
            },
        )),
        _ => d.add_accessibility(AccessibilityDef::new(bodies, reference)),
    };
    assert_ne!(id, 0);
}

/// Jeder Bezug allein, ohne das BKS selbst (etwa verloren nach dem Löschen), braucht Format 41,
/// kommt unverändert zurück und wird in einer älteren Datei abgelehnt.
#[test]
fn every_reference_needs_41_and_roundtrips() {
    let u = FeatureId(99);
    let mut snaps: Vec<Snapshot> = child_users(u).into_iter().map(raw).collect();
    for k in 0..5 {
        let (mut d, _, _, _) = base();
        child_analyses(&mut d, u, k);
        snaps.push(d.snapshot());
    }
    for snap in snaps {
        let v = assert_41_roundtrip(&snap);
        assert_rejected_in_40(v);
    }
}

/// Dieselben Stellen ohne BKS bleiben bei der alten Nummer.
#[test]
fn the_same_places_without_a_ucs_stay_old() {
    let old = plane_users(PlaneBase::Plane(FeatureId(99)))
        .into_iter()
        .chain(projection_users(PlaneId::Feature(FeatureId(99))))
        .chain(axis_users(AxisRef::Standard(StdAxis::Z)))
        .chain(point_users(PointRef::Origin))
        .chain([canvas_on(CanvasBase::Plane(FeatureId(99)))])
        .filter(|k| !matches!(k, FeatureKind::Ucs(_)));
    for kind in old {
        let snap = raw(kind);
        assert!(required_format(&snap) < UCS_FORMAT);
        let text = encode_version(&snap).unwrap();
        assert!(!text.contains("bks"), "{text}");
    }
}

fn assert_rejected_in_40(mut v: serde_json::Value) {
    let expected = tr!(
        "proj-since-format",
        what = tr!("proj-l-ucs"),
        format = UCS_FORMAT.to_string()
    );
    v["format"] = (UCS_FORMAT - 1).into();
    let e = load_err(&v).to_string();
    assert!(e.contains(&expected), "{e}");
}

#[test]
fn a_ucs_or_its_eyes_in_an_older_file_are_rejected() {
    let (d, u) = with_ucs();
    assert_rejected_in_40(value(&encode_version(&d.snapshot()).unwrap()));
    // Nur die Augen.
    let (d, _, _, _) = base();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["sichtbarkeit"] = serde_json::json!({"bks_teile": [{"bks": u.0, "teil": "x"}]});
    assert_rejected_in_40(v);
}

#[test]
fn a_file_from_the_future_is_too_new() {
    let (d, _) = with_ucs();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["format"] = (FORMAT_VERSION + 1).into();
    match load_err(&v) {
        ProjectError::TooNew { found, .. } => assert_eq!(found, FORMAT_VERSION + 1),
        e => panic!("{e:?}"),
    }
}

/// Eingezogene Kinder überleben das Löschen des BKS als verlorener Bezug mit Warnung, auch über
/// Speichern und Laden.
#[test]
fn a_lost_included_child_keeps_its_warning() {
    let (mut d, u) = with_ucs();
    let s = d
        .add_feature(
            "Skizze 2",
            world_sketch(vec![
                CopySource::Include(IncludeRef::UcsOrigin(u)),
                CopySource::Include(IncludeRef::UcsAxis(u, StdAxis::X)),
                CopySource::Include(IncludeRef::Plane(PlaneId::Ucs(u, StandardPlane::XY))),
            ]),
        )
        .unwrap();
    assert_41_roundtrip(&d.snapshot());
    d.delete(u).unwrap();
    assert!(d.feature(u).is_none());
    let before = d.feature(s).unwrap();
    assert_eq!(before.status, FeatureStatus::Ok);
    let warning = before.warning().map(str::to_string);
    assert!(warning.is_some());
    let v = assert_41_roundtrip(&d.snapshot());
    let back =
        Document::from_snapshot(decode_version(&v.to_string(), "x.json").unwrap(), 0.1).unwrap();
    let after = back.feature(s).unwrap();
    assert_eq!(after.status, FeatureStatus::Ok);
    assert_eq!(after.warning().map(str::to_string), warning);
}

#[test]
fn eyes_of_the_children_roundtrip() {
    let (mut d, u) = with_ucs();
    let w = d
        .add_feature("BKS 2", FeatureKind::Ucs(origin_ucs()))
        .unwrap();
    // Grundzustand: alle Kinder aus, das Feld fehlt.
    let v = assert_41_roundtrip(&d.snapshot());
    assert!(v.get("sichtbarkeit").is_none());

    // Jedes Kind einzeln und alle zusammen.
    for part in UcsPart::ALL {
        let mut vis = Visibility::default();
        vis.ucs_parts.insert((w, part));
        d.set_visibility(vis);
        assert_41_roundtrip(&d.snapshot());
    }
    let mut vis = Visibility {
        ucs_parts: UcsPart::ALL.map(|p| (u, p)).into(),
        ..Default::default()
    };
    vis.ucs_parts.insert((w, UcsPart::Plane(StandardPlane::YZ)));
    d.set_visibility(vis.clone());
    let v = assert_41_roundtrip(&d.snapshot());
    let names: Vec<_> = v["sichtbarkeit"]["bks_teile"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["bks"].as_u64().unwrap(), t["teil"].as_str().unwrap()))
        .collect();
    let mut want: Vec<_> = ["ursprung", "x", "y", "z", "xy", "xz", "yz"]
        .map(|t| (u.0, t))
        .into();
    want.push((w.0, "yz"));
    assert_eq!(names, want);
    let back =
        Document::from_snapshot(decode_version(&v.to_string(), "x.json").unwrap(), 0.1).unwrap();
    assert_eq!(back.visibility(), &vis);

    // Mit dem letzten BKS gehen die Augen und die neue Nummer.
    d.delete(u).unwrap();
    assert_eq!(
        d.visibility().ucs_parts,
        BTreeSet::from([(w, UcsPart::Plane(StandardPlane::YZ))])
    );
    d.delete(w).unwrap();
    let snap = d.snapshot();
    assert!(snap.visibility.is_default());
    assert!(required_format(&snap) < UCS_FORMAT);
}

/// Augen für ein Feature, das es nicht gibt oder das kein BKS ist, fallen beim Laden weg.
#[test]
fn eyes_of_other_features_are_dropped() {
    let (d, u) = with_ucs();
    let mut v = value(&encode_version(&d.snapshot()).unwrap());
    v["sichtbarkeit"] = serde_json::json!({"bks_teile": [
        {"bks": 1, "teil": "x"},
        {"bks": u.0, "teil": "xy"},
        {"bks": 99, "teil": "ursprung"},
    ]});
    let back =
        Document::from_snapshot(decode_version(&v.to_string(), "x.json").unwrap(), 0.1).unwrap();
    assert_eq!(
        back.visibility().ucs_parts,
        BTreeSet::from([(u, UcsPart::Plane(StandardPlane::XY))])
    );
}

/// Ein Bezug auf ein Feature, das kein BKS ist: Die Datei lädt, das Feature trägt den Fehler.
#[test]
fn a_reference_to_another_feature_is_reported() {
    let other = FeatureId(1);
    let message = tr!("feature-ucs-not-ucs", name = "Quader 1");
    for kind in [
        plane(PlaneDef::Offset {
            base: PlaneBase::Ucs(other, StandardPlane::XY),
            distance: 1.0,
            to: None,
        }),
        plane(PlaneDef::Angle {
            axis: AxisRef::Ucs(other, StdAxis::X),
            angle: 30.0,
        }),
        point(PointDef::AtPoint(PointRef::Ucs(other))),
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Ucs(other)))),
        sketch_on(SketchPlane::OnUcs(other, StandardPlane::XY), vec![]),
    ] {
        let text = encode_version(&raw(kind)).unwrap();
        let d = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.1).unwrap();
        match &d.features().last().unwrap().status {
            FeatureStatus::Error(e) => assert!(e.to_string().contains(&message), "{e}"),
            other => panic!("{other:?}"),
        }
    }
    // Kein Bezug lässt das Laden abstürzen, auch nicht auf ein Feature, das es nicht gibt.
    for u in [other, FeatureId(99)] {
        for kind in child_users(u) {
            let text = encode_version(&raw(kind)).unwrap();
            let _ = Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.1);
        }
    }
}

/// Ein BKS mit dem eigenen Ursprung oder einem späteren BKS als Fangpunkt lädt nicht
/// (`ForwardReference`); ein harter Bezug auf ein Feature, das es nicht gibt, auch nicht
/// (`UnknownFeature`).
#[test]
fn self_later_and_missing_references_are_refused_on_load() {
    let load = |s: &Snapshot| {
        let text = encode_version(s).unwrap();
        Document::from_snapshot(decode_version(&text, "x.json").unwrap(), 0.1).map(|_| ())
    };
    let snap_on =
        |u: FeatureId| FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Ucs(u))));
    // Feature 4 fängt am eigenen Ursprung.
    let own = raw(snap_on(FeatureId(4)));
    assert_eq!(own.features.last().unwrap().id, FeatureId(4));
    assert_eq!(load(&own), Err(FeatureError::ForwardReference));
    // Feature 4 fängt am Ursprung des späteren BKS 5.
    let later = push(
        raw(snap_on(FeatureId(5))),
        "BKS 2",
        FeatureKind::Ucs(origin_ucs()),
    );
    assert_eq!(later.features.last().unwrap().id, FeatureId(5));
    assert_eq!(load(&later), Err(FeatureError::ForwardReference));
    // Harte Bezüge auf ein fehlendes Feature 99.
    let missing = FeatureId(99);
    for kind in [
        snap_on(missing),
        sketch_on(SketchPlane::OnUcs(missing, StandardPlane::XY), vec![]),
        plane(PlaneDef::Offset {
            base: PlaneBase::Ucs(missing, StandardPlane::XY),
            distance: 1.0,
            to: None,
        }),
        point(PointDef::AtPoint(PointRef::Ucs(missing))),
    ] {
        assert_eq!(
            load(&raw(kind.clone())),
            Err(FeatureError::UnknownFeature),
            "{kind:?}"
        );
    }
}

#[test]
fn unknown_children_and_bad_values_are_refused() {
    // Unbekanntes Kind in jeder Schreibweise eines Bezugs.
    let u = FeatureId(99);
    for (kind, path, field) in [
        (
            plane(PlaneDef::Offset {
                base: PlaneBase::Ucs(u, StandardPlane::XY),
                distance: 1.0,
                to: None,
            }),
            "/features/3/art/basis",
            "ebene",
        ),
        (
            plane(PlaneDef::Angle {
                axis: AxisRef::Ucs(u, StdAxis::X),
                angle: 30.0,
            }),
            "/features/3/art/achse",
            "achse",
        ),
        (
            world_sketch(vec![CopySource::Include(IncludeRef::UcsAxis(
                u,
                StdAxis::X,
            ))]),
            "/features/3/art/kopien/0/einbezug",
            "achse",
        ),
    ] {
        let mut v = value(&encode_version(&raw(kind)).unwrap());
        let r = v.pointer_mut(path).unwrap();
        assert_eq!(r["bks"], 99);
        r[field] = "w".into();
        let e = load_err(&v).to_string();
        assert!(e.contains("„w“"), "{e}");
    }

    let mut f = UcsFeature::new(SnapRef::Curve {
        curve: AxisEdgeRef::Body(edge(1)),
        at: CurveAt::End,
    });
    f.z_axis = Some(DirRef::Plane(xy()));
    let good = value(&encode_version(&raw(FeatureKind::Ucs(f))).unwrap());
    let edited = |path: &str, x: serde_json::Value| {
        let mut v = good.clone();
        *v.pointer_mut(path).unwrap() = x;
        v
    };
    for v in [
        edited("/features/3/art/fang/stelle", "irgendwo".into()),
        edited("/features/3/art/fang/typ", "irgendwas".into()),
        edited("/features/3/art/z_achse/typ", "irgendwas".into()),
        edited("/features/3/art/winkel_x", "schief".into()),
        edited("/features/3/art/versatz_z", serde_json::Value::Null),
    ] {
        assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    }
    let mut v = good.clone();
    v["sichtbarkeit"] = serde_json::json!({"bks_teile": [{"bks": 4, "teil": "w"}]});
    assert!(matches!(load_err(&v), ProjectError::Corrupt { .. }));
    // Zahl außerhalb des Bereichs.
    for key in ["winkel_y", "versatz_x"] {
        let text = edited(&format!("/features/3/art/{key}"), 1e300.into())
            .to_string()
            .replace("1e300", "1e999")
            .replace("1e+300", "1e999");
        assert!(text.contains("1e999"));
        assert!(decode_version(&text, "x.json").is_err());
    }
}

/// Beim Schreiben ist eine nicht endliche Zahl ein Fehler, ebenso beim Lesen eine Kurve eines
/// Profils, die es in der Skizze nicht gibt.
#[test]
fn non_finite_numbers_and_unknown_profile_curves_are_refused() {
    let mut f = origin_ucs();
    f.offsets[1] = f64::NAN;
    assert!(encode_version(&raw(FeatureKind::Ucs(f))).is_err());

    let profile = ProfileSel::Refs(vec![ProfileRef {
        outer: vec![PieceRef {
            curve: CurveId::from_index(1),
            u0: 0.0,
            u1: 1.0,
            left: true,
            len: 5.0,
        }],
        holes: vec![],
    }]);
    let snap = SnapRef::Profile {
        sketch: FeatureId(3),
        profile,
    };
    let mut v = value(&encode_version(&raw(FeatureKind::Ucs(UcsFeature::new(snap)))).unwrap());
    v["features"][3]["art"]["fang"]["profile"][0]["aussen"][0][0] = 77.into();
    let e = load_err(&v).to_string();
    let want = tr!("proj-profile-curve-unknown", curve = "77");
    assert!(e.contains(&want), "{e}");
    // Genau eine Schreibweise des Profils.
    v["features"][3]["art"]["fang"]["profil"] = 0.into();
    let e = load_err(&v).to_string();
    assert!(e.contains(&tr!("proj-err-profile-field")), "{e}");
}

/// BKS und benannte Ansicht (Format 40, TP 8 Etappe 2) zusammen: Die höhere Nummer gewinnt, beides
/// kommt unverändert zurück, der zweite Schreibvorgang ist bytegleich.
#[test]
fn a_ucs_with_a_named_view_needs_format_41_and_roundtrips() {
    let cam = ViewCam {
        target: DVec3::new(10.5, -2.25, 3.0),
        distance: 80.0,
        rotation: planora_math::DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7),
        mode: CameraMode::Orthographic,
    };
    // Nur die Ansicht: Format 40, das BKS fehlt.
    let (mut only_view, _, _, _) = base();
    only_view.create_named_view("Seitlich", cam).unwrap();
    assert_eq!(required_format(&only_view.snapshot()), 40);
    let (mut d, u) = with_ucs();
    d.create_named_view("Seitlich", cam).unwrap();
    d.set_home_view(Some(HomeView { cam, fit: true })).unwrap();
    let snap = d.snapshot();
    let file = assert_41_roundtrip(&snap);
    assert!(file.get("benannte_ansichten").is_some(), "{file}");
    let back = decode_version(&encode_version(&snap).unwrap(), "x.json").unwrap();
    assert!(matches!(
        back.features.iter().find(|f| f.id == u).map(|f| &f.kind),
        Some(FeatureKind::Ucs(_))
    ));
    let (a, b) = (&snap.views, &back.views);
    assert_eq!(a.next_id, b.next_id);
    assert_eq!(a.user.len(), 1);
    assert_eq!(b.user.len(), 1);
    assert_eq!(a.user[0].name, b.user[0].name);
    assert_eq!(a.user[0].cam.target, b.user[0].cam.target);
    assert_eq!(a.user[0].cam.mode, b.user[0].cam.mode);
    assert_eq!(a.home.map(|h| h.fit), b.home.map(|h| h.fit));
}
