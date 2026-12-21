//! Konstruktionspunkte (TP 7 E2, Task 2): je Methode die Fälle P1–P15 aus dem Fusion-Abgleich
//! E2.3 (gerechnet, nicht gemessen), die Fehlerfälle, Abhängigkeiten und Bezeichnung.

use planora_feature::axes::AxisEdgeRef;
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis,
};
use planora_feature::points::{CenterRef, PointDef, PointFeature};
use planora_feature::*;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, PointId, Sketch};

/// Lagegenauigkeit der Tests (mm).
const EPS: f64 = 1e-6;

fn point(def: PointDef) -> FeatureKind {
    FeatureKind::Point(PointFeature { def })
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
}

/// Der Testquader aus dem Fusion-Abgleich: (0, 0, 0)–(40, 30, 20).
fn fusion_box(d: &mut Document) -> FeatureId {
    d.add_feature(
        "Quader1",
        FeatureKind::Box {
            size: DVec3::new(40.0, 30.0, 20.0),
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

/// Der Testzylinder aus dem Fusion-Abgleich: r = 10, h = 30, Boden bei (80, 0, 0), Achse +Z.
fn fusion_cylinder(d: &mut Document) -> FeatureId {
    d.add_feature(
        "Zylinder1",
        FeatureKind::Cylinder {
            radius: 10.0,
            height: 30.0,
            origin: DVec3::new(80.0, 0.0, 0.0),
        },
    )
    .unwrap()
}

/// Testskizze auf XY: Kreis um (80, 0) mit Radius 10, Skizzenpunkt (10, 10) und eine Linie
/// (0, 50)–(40, 50).
struct TestSketch {
    sketch: FeatureId,
    circle: CurveId,
    point: PointId,
    line: CurveId,
}

fn fusion_sketch(d: &mut Document) -> TestSketch {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
    let c = sk.add_point(80.0, 0.0).unwrap();
    let circle = sk.add_circle(c, 10.0).unwrap();
    let p = sk.add_point(10.0, 10.0).unwrap();
    let a = sk.add_point(0.0, 50.0).unwrap();
    let b = sk.add_point(40.0, 50.0).unwrap();
    let line = sk.add_line(a, b).unwrap();
    let sketch = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    TestSketch {
        sketch,
        circle,
        point: p,
        line,
    }
}

fn face_with_normal(s: &Solid, n: DVec3) -> FaceRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(f, _)| planora_sketch::plane_of_face(s, *f).is_some_and(|fr| fr.z.dot(n) > 0.999))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &tol).unwrap()
}

fn face_of(s: &Solid, want: impl Fn(&Surface) -> bool) -> (FaceRef, Surface) {
    let tol = Tolerance::default();
    let (id, f) = s
        .faces
        .iter()
        .find(|(_, f)| want(&f.surface))
        .expect("Fläche fehlt");
    (FaceRef::from_face(s, id, &tol).unwrap(), f.surface.clone())
}

/// Gerade Kante zwischen `p` und `q` und ob `p` ihr Ende ist.
fn edge_between(s: &Solid, p: DVec3, q: DVec3) -> (EdgeRef, bool) {
    let tol = Tolerance::default();
    for (id, e) in s.edges.iter() {
        let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
        let same = |x: DVec3, y: DVec3| x.distance(y) < 1e-9;
        if same(a, p) && same(b, q) {
            return (EdgeRef::from_edge(s, id, &tol).unwrap(), false);
        }
        if same(a, q) && same(b, p) {
            return (EdgeRef::from_edge(s, id, &tol).unwrap(), true);
        }
    }
    panic!("Kante {p} – {q} fehlt");
}

fn box_edge(d: &Document, q: FeatureId, p: [f64; 3], r: [f64; 3]) -> AxisRef {
    AxisRef::Edge(edge_between(solid(d, q), DVec3::from_array(p), DVec3::from_array(r)).0)
}

fn circle_edge_at_z(s: &Solid, z: f64) -> EdgeRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(&e.curve, Curve::Circle { frame, .. } if (frame.origin.z - z).abs() < 1e-9))
        .expect("Kreiskante fehlt");
    EdgeRef::from_edge(s, id, &tol).unwrap()
}

/// Konstruktionsebene parallel zu `base` im Abstand `distance`.
fn offset_plane(d: &mut Document, base: StandardPlane, distance: f64) -> FeatureId {
    d.add_feature(
        "Ebene",
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
            base: PlaneBase::Standard(base),
            distance,
            to: None,
        })),
    )
    .unwrap()
}

/// Legt den Punkt an und liefert seine Lage (der Status muss `Ok` sein).
fn pos_of(d: &mut Document, def: PointDef) -> DVec3 {
    let id = d.add_feature("Punkt 1", point(def)).unwrap();
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    d.point_pos(id).expect("kein Punkt")
}

/// Legt den Punkt an und liefert die Fehlermeldung (ohne Vorspann); der Punkt hat keine Lage.
fn error_for(d: &mut Document, def: PointDef) -> String {
    let id = d.add_feature("Punkt 1", point(def)).unwrap();
    assert_eq!(d.point_pos(id), None, "ein Fehler hat keine Lage");
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m
            .strip_prefix(&FeatureError::InvalidInput(String::new()).to_string())
            .unwrap_or(m)
            .to_string(),
        st => panic!("{st:?}"),
    }
}

fn assert_at(p: DVec3, want: [f64; 3]) {
    assert!(p.distance(DVec3::from_array(want)) < EPS, "{p} ≠ {want:?}");
}

// --- P1, P2: An Scheitelpunkt ---------------------------------------------------------------

#[test]
fn p1_at_vertex_of_the_box() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let (edge, end) = edge_between(
        solid(&d, q),
        DVec3::new(40.0, 30.0, 20.0),
        DVec3::new(40.0, 30.0, 0.0),
    );
    let p = pos_of(&mut d, PointDef::AtPoint(PointRef::EdgeEnd { edge, end }));
    assert_at(p, [40.0, 30.0, 20.0]);
    assert!(d.visible_bodies().len() == 1, "ein Punkt ist kein Körper");
    d.check_invariants().unwrap();
}

#[test]
fn p2_at_sketch_point() {
    let mut d = Document::new();
    let ts = fusion_sketch(&mut d);
    let p = pos_of(
        &mut d,
        PointDef::AtPoint(PointRef::SketchPoint {
            sketch: ts.sketch,
            point: ts.point,
        }),
    );
    assert_at(p, [10.0, 10.0, 0.0]);
}

#[test]
fn p3_at_construction_point_from_p1() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let (edge, end) = edge_between(
        solid(&d, q),
        DVec3::new(40.0, 30.0, 20.0),
        DVec3::new(40.0, 30.0, 0.0),
    );
    let p1 = d
        .add_feature(
            "Punkt 1",
            point(PointDef::AtPoint(PointRef::EdgeEnd { edge, end })),
        )
        .unwrap();
    let id = d
        .add_feature(
            "Punkt 2",
            point(PointDef::AtPoint(PointRef::Construction(p1))),
        )
        .unwrap();
    assert_at(d.point_pos(id).expect("P3"), [40.0, 30.0, 20.0]);
    assert_eq!(d.feature(id).unwrap().kind.dependencies(), vec![p1]);
}

#[test]
fn at_origin() {
    let mut d = Document::new();
    assert_at(
        pos_of(&mut d, PointDef::AtPoint(PointRef::Origin)),
        [0.0; 3],
    );
}

// --- P4, P5: Durch zwei Kanten --------------------------------------------------------------

#[test]
fn p4_two_edges_meet_in_the_corner() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let a = box_edge(&d, q, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    let b = box_edge(&d, q, [0.0, 0.0, 0.0], [0.0, 30.0, 0.0]);
    assert_at(pos_of(&mut d, PointDef::TwoEdges(a, b)), [0.0, 0.0, 0.0]);
    // Ein anderer Schnittpunkt, über das Ende einer Kante hinaus nicht nötig: (40, 0, 20).
    let a = box_edge(&d, q, [0.0, 0.0, 20.0], [40.0, 0.0, 20.0]);
    let b = box_edge(&d, q, [40.0, 0.0, 0.0], [40.0, 0.0, 20.0]);
    assert_at(pos_of(&mut d, PointDef::TwoEdges(a, b)), [40.0, 0.0, 20.0]);
}

#[test]
fn two_edges_with_axes_and_sketch_lines() {
    let mut d = Document::new();
    let ts = fusion_sketch(&mut d);
    // Skizzenlinie y = 50 und Ursprungsachse Y schneiden sich in (0, 50, 0).
    let p = pos_of(
        &mut d,
        PointDef::TwoEdges(
            AxisRef::SketchLine {
                sketch: ts.sketch,
                curve: ts.line,
            },
            AxisRef::Standard(StdAxis::Y),
        ),
    );
    assert_at(p, [0.0, 50.0, 0.0]);
}

#[test]
fn p5_skew_edges_are_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let a = box_edge(&d, q, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    let b = box_edge(&d, q, [0.0, 30.0, 0.0], [0.0, 30.0, 20.0]);
    assert_eq!(
        error_for(&mut d, PointDef::TwoEdges(a, b)),
        planora_i18n::tr!("point-error-skew-edges")
    );
}

#[test]
fn parallel_edges_are_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let a = box_edge(&d, q, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    let b = box_edge(&d, q, [0.0, 30.0, 0.0], [40.0, 30.0, 0.0]);
    assert_eq!(
        error_for(&mut d, PointDef::TwoEdges(a, b)),
        planora_i18n::tr!("point-error-parallel-edges")
    );
}

#[test]
fn a_curved_edge_is_not_a_line() {
    let mut d = Document::new();
    let c = fusion_cylinder(&mut d);
    let circle = AxisRef::Edge(circle_edge_at_z(solid(&d, c), 0.0));
    assert_eq!(
        error_for(
            &mut d,
            PointDef::TwoEdges(circle, AxisRef::Standard(StdAxis::X))
        ),
        planora_i18n::tr!("point-error-not-line")
    );
}

// --- P6, P7: Durch drei Ebenen --------------------------------------------------------------

#[test]
fn p6_three_box_faces() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let f = |n: DVec3| PlaneBase::Face(face_with_normal(solid(&d, q), n));
    let planes = [f(DVec3::X), f(DVec3::Y), f(DVec3::Z)];
    assert_at(
        pos_of(&mut d, PointDef::ThreePlanes(planes)),
        [40.0, 30.0, 20.0],
    );
}

#[test]
fn p7_three_origin_planes() {
    let mut d = Document::new();
    let planes = [
        PlaneBase::Standard(StandardPlane::YZ),
        PlaneBase::Standard(StandardPlane::XZ),
        PlaneBase::Standard(StandardPlane::XY),
    ];
    assert_at(pos_of(&mut d, PointDef::ThreePlanes(planes)), [0.0; 3]);
}

#[test]
fn three_planes_with_construction_planes() {
    let mut d = Document::new();
    let x = offset_plane(&mut d, StandardPlane::YZ, 7.0);
    let z = offset_plane(&mut d, StandardPlane::XY, -3.0);
    let planes = [
        PlaneBase::Plane(x),
        PlaneBase::Standard(StandardPlane::XZ),
        PlaneBase::Plane(z),
    ];
    assert_at(
        pos_of(&mut d, PointDef::ThreePlanes(planes)),
        [7.0, 0.0, -3.0],
    );
}

#[test]
fn three_planes_without_a_common_point_are_an_error() {
    let mut d = Document::new();
    // Zwei parallele Ebenen.
    let z = offset_plane(&mut d, StandardPlane::XY, 5.0);
    let planes = [
        PlaneBase::Standard(StandardPlane::XY),
        PlaneBase::Plane(z),
        PlaneBase::Standard(StandardPlane::YZ),
    ];
    assert_eq!(
        error_for(&mut d, PointDef::ThreePlanes(planes)),
        planora_i18n::tr!("point-error-planes-no-point")
    );
    // Drei Ebenen durch eine gemeinsame Gerade (die Z-Achse).
    let tilted = d
        .add_feature(
            "Ebene",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
                axis: AxisRef::Standard(StdAxis::Z),
                angle: 30.0,
            })),
        )
        .unwrap();
    let planes = [
        PlaneBase::Standard(StandardPlane::YZ),
        PlaneBase::Standard(StandardPlane::XZ),
        PlaneBase::Plane(tilted),
    ];
    assert_eq!(
        error_for(&mut d, PointDef::ThreePlanes(planes)),
        planora_i18n::tr!("point-error-planes-no-point")
    );
}

// --- P8–P11: Punkt in der Mitte des Kreises, der Kugel, des Torus ---------------------------

#[test]
fn p8_p9_center_of_cylinder_circles() {
    let mut d = Document::new();
    let c = fusion_cylinder(&mut d);
    let top = circle_edge_at_z(solid(&d, c), 30.0);
    let bottom = circle_edge_at_z(solid(&d, c), 0.0);
    assert_at(
        pos_of(&mut d, PointDef::Center(CenterRef::Edge(top))),
        [80.0, 0.0, 30.0],
    );
    assert_at(
        pos_of(&mut d, PointDef::Center(CenterRef::Edge(bottom))),
        [80.0, 0.0, 0.0],
    );
}

#[test]
fn p10_center_of_sketch_circle() {
    let mut d = Document::new();
    let ts = fusion_sketch(&mut d);
    let p = pos_of(
        &mut d,
        PointDef::Center(CenterRef::SketchCurve {
            sketch: ts.sketch,
            curve: ts.circle,
        }),
    );
    assert_at(p, [80.0, 0.0, 0.0]);
}

#[test]
fn p11_center_of_sphere() {
    let mut d = Document::new();
    let k = d
        .add_feature(
            "Kugel1",
            FeatureKind::Sphere {
                radius: 5.0,
                origin: DVec3::new(10.0, 20.0, 30.0),
            },
        )
        .unwrap();
    let (face, surface) = face_of(solid(&d, k), |s| matches!(s, Surface::Sphere { .. }));
    assert_at(surface.frame().origin, [10.0, 20.0, 30.0]);
    let p = pos_of(&mut d, PointDef::Center(CenterRef::Face(face)));
    assert_at(p, [10.0, 20.0, 30.0]);
}

#[test]
fn p11_center_of_torus() {
    // Torus: obere Kreiskante des Testzylinders mit R 2 verrundet (Torus R 8, r 2 um die Achse
    // des Zylinders, Mittelkreis in z = 28).
    let mut d = Document::new();
    let c = fusion_cylinder(&mut d);
    let edge = circle_edge_at_z(solid(&d, c), 30.0);
    let t = d
        .add_feature(
            "Rundung",
            FeatureKind::Verrunden {
                body: BodyRef {
                    feature: c,
                    index: 0,
                },
                edges: vec![edge],
                art: BlendArt::Rundung { radius: 2.0 },
                tangentenkette: true,
            },
        )
        .unwrap();
    let (face, surface) = face_of(solid(&d, t), |s| matches!(s, Surface::Torus { .. }));
    assert_at(surface.frame().origin, [80.0, 0.0, 28.0]);
    let p = pos_of(&mut d, PointDef::Center(CenterRef::Face(face)));
    assert_at(p, [80.0, 0.0, 28.0]);
}

#[test]
fn center_of_a_straight_edge_is_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let (edge, _) = edge_between(solid(&d, q), DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0));
    assert_eq!(
        error_for(&mut d, PointDef::Center(CenterRef::Edge(edge))),
        planora_i18n::tr!("point-error-not-circular")
    );
    let ts = fusion_sketch(&mut d);
    assert_eq!(
        error_for(
            &mut d,
            PointDef::Center(CenterRef::SketchCurve {
                sketch: ts.sketch,
                curve: ts.line,
            })
        ),
        planora_i18n::tr!("point-error-not-circular")
    );
}

#[test]
fn center_of_a_plane_face_is_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let top = face_with_normal(solid(&d, q), DVec3::Z);
    assert_eq!(
        error_for(&mut d, PointDef::Center(CenterRef::Face(top))),
        planora_i18n::tr!("point-error-face-kind")
    );
}

// --- P12–P14: Kante und Ebene ---------------------------------------------------------------

#[test]
fn p12_edge_and_plane_inside_the_edge() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let x20 = offset_plane(&mut d, StandardPlane::YZ, 20.0);
    let e = box_edge(&d, q, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    assert_at(
        pos_of(&mut d, PointDef::EdgePlane(e, PlaneBase::Plane(x20))),
        [20.0, 0.0, 0.0],
    );
}

#[test]
fn p13_edge_and_plane_beyond_the_edge() {
    // Entscheidung: die unbegrenzte Gerade der Kante zählt (vorläufig, Abgleich E2.4 Nr. 3).
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let x60 = offset_plane(&mut d, StandardPlane::YZ, 60.0);
    let e = box_edge(&d, q, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    assert_at(
        pos_of(&mut d, PointDef::EdgePlane(e, PlaneBase::Plane(x60))),
        [60.0, 0.0, 0.0],
    );
}

#[test]
fn edge_and_box_face() {
    // Senkrechte Kante (40, 0, 0)–(40, 0, 20) mit der Deckfläche z = 20.
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let e = box_edge(&d, q, [40.0, 0.0, 0.0], [40.0, 0.0, 20.0]);
    let top = PlaneBase::Face(face_with_normal(solid(&d, q), DVec3::Z));
    assert_at(
        pos_of(&mut d, PointDef::EdgePlane(e, top)),
        [40.0, 0.0, 20.0],
    );
}

#[test]
fn p14_edge_parallel_to_plane_is_an_error() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let y10 = offset_plane(&mut d, StandardPlane::XZ, -10.0);
    let e = box_edge(&d, q, [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]);
    assert_eq!(
        error_for(&mut d, PointDef::EdgePlane(e, PlaneBase::Plane(y10))),
        planora_i18n::tr!("point-error-edge-parallel-plane")
    );
}

// --- P15: Entlang Pfad ----------------------------------------------------------------------

/// Pfad aus dem Fusion-Abgleich 6.1: L1 (0,0,0)→(30,40,0), L2 (30,40,0)→(60,40,0), Länge 80.
fn fusion_path(d: &mut Document) -> PathRef {
    let mut sk = Sketch::new(StandardPlane::XY.frame(), "S", Tolerance::default());
    let a = sk.add_point(0.0, 0.0).unwrap();
    let b = sk.add_point(30.0, 40.0).unwrap();
    let c = sk.add_point(60.0, 40.0).unwrap();
    let l1 = sk.add_line(a, b).unwrap();
    let l2 = sk.add_line(b, c).unwrap();
    let sketch = d
        .add_feature(
            "Pfad",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    PathRef::Edges(
        [l1, l2]
            .into_iter()
            .map(|curve| AxisEdgeRef::Sketch { sketch, curve })
            .collect(),
    )
}

#[test]
fn p15_along_path() {
    let mut d = Document::new();
    let path = fusion_path(&mut d);
    let along = |mode: PathExtent, value: f64| PointDef::AlongPath {
        path: path.clone(),
        mode,
        value,
    };
    // Proportional 0,5 = Bogenlänge 40 auf L1 (Länge 50): (24, 32, 0) wie die Ebene.
    assert_at(
        pos_of(&mut d, along(PathExtent::Proportional, 0.5)),
        [24.0, 32.0, 0.0],
    );
    // Absolut 60 liegt auf L2, absolut 100 hinter dem Ende gerade verlängert.
    assert_at(
        pos_of(&mut d, along(PathExtent::Absolute, 60.0)),
        [40.0, 40.0, 0.0],
    );
    assert_at(
        pos_of(&mut d, along(PathExtent::Absolute, 100.0)),
        [80.0, 40.0, 0.0],
    );
    // Proportional 0 und 1: Anfang und Ende.
    assert_at(
        pos_of(&mut d, along(PathExtent::Proportional, 0.0)),
        [0.0, 0.0, 0.0],
    );
    assert_at(
        pos_of(&mut d, along(PathExtent::Proportional, 1.0)),
        [60.0, 40.0, 0.0],
    );
}

#[test]
fn along_path_matches_the_plane_along_path() {
    let mut d = Document::new();
    let path = fusion_path(&mut d);
    for (extent, value) in [
        (PathExtent::Proportional, 0.3),
        (PathExtent::Absolute, 70.0),
        (PathExtent::Absolute, -5.0),
        (PathExtent::ToObject(PointRef::Origin), 12.0),
    ] {
        let plane = d
            .add_feature(
                "Ebene",
                FeatureKind::Plane(PlaneFeature::new(PlaneDef::AlongPath {
                    path: path.clone(),
                    extent: extent.clone(),
                    value,
                    tangent_chain: true,
                })),
            )
            .unwrap();
        let origin = d.plane_frame(plane).expect("Ebene").origin;
        let p = pos_of(
            &mut d,
            PointDef::AlongPath {
                path: path.clone(),
                mode: extent,
                value,
            },
        );
        assert!(p.distance(origin) < EPS, "{p} ≠ {origin}");
    }
}

#[test]
fn an_empty_path_is_an_error() {
    let mut d = Document::new();
    assert_eq!(
        error_for(
            &mut d,
            PointDef::AlongPath {
                path: PathRef::Edges(vec![]),
                mode: PathExtent::Proportional,
                value: 0.5,
            }
        ),
        planora_i18n::tr!("feature-plane-path-empty")
    );
}

// --- Bezeichnung, Abhängigkeiten, Folgen ----------------------------------------------------

#[test]
fn label_is_point() {
    let kind = point(PointDef::AtPoint(PointRef::Origin));
    assert_eq!(kind.label(), "Punkt");
}

#[test]
fn dependencies_name_the_source_features() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let c = fusion_cylinder(&mut d);
    let ts = fusion_sketch(&mut d);
    let pl = offset_plane(&mut d, StandardPlane::XY, 3.0);
    let path = fusion_path(&mut d);
    let path_sketch = match &path {
        PathRef::Edges(e) => match e[0] {
            AxisEdgeRef::Sketch { sketch, .. } => sketch,
            _ => unreachable!(),
        },
        PathRef::Axis(_) => unreachable!(),
    };
    let (edge, end) = edge_between(solid(&d, q), DVec3::ZERO, DVec3::new(40.0, 0.0, 0.0));
    let top = face_with_normal(solid(&d, q), DVec3::Z);
    let circle = circle_edge_at_z(solid(&d, c), 30.0);
    let deps = |def: PointDef| {
        let p = PointFeature { def };
        let from_feature = FeatureKind::Point(p.clone()).dependencies();
        let mut raw = p.dependencies();
        raw.sort();
        raw.dedup();
        assert_eq!(from_feature, raw, "Feature und Punkt müssen übereinstimmen");
        from_feature
    };
    let want = |v: &[FeatureId]| {
        let mut v = v.to_vec();
        v.sort();
        v
    };
    assert_eq!(deps(PointDef::AtPoint(PointRef::Origin)), want(&[]));
    assert_eq!(
        deps(PointDef::AtPoint(PointRef::EdgeEnd {
            edge: edge.clone(),
            end
        })),
        want(&[q])
    );
    assert_eq!(
        deps(PointDef::AtPoint(PointRef::SketchPoint {
            sketch: ts.sketch,
            point: ts.point
        })),
        want(&[ts.sketch])
    );
    assert_eq!(
        deps(PointDef::TwoEdges(
            AxisRef::Edge(edge.clone()),
            AxisRef::SketchLine {
                sketch: ts.sketch,
                curve: ts.line
            }
        )),
        want(&[q, ts.sketch])
    );
    assert_eq!(
        deps(PointDef::ThreePlanes([
            PlaneBase::Plane(pl),
            PlaneBase::Face(top.clone()),
            PlaneBase::Standard(StandardPlane::YZ)
        ])),
        want(&[q, pl])
    );
    assert_eq!(deps(PointDef::Center(CenterRef::Edge(circle))), want(&[c]));
    assert_eq!(
        deps(PointDef::Center(CenterRef::SketchCurve {
            sketch: ts.sketch,
            curve: ts.circle
        })),
        want(&[ts.sketch])
    );
    assert_eq!(deps(PointDef::Center(CenterRef::Face(top))), want(&[q]));
    assert_eq!(
        deps(PointDef::EdgePlane(
            AxisRef::Standard(StdAxis::X),
            PlaneBase::Plane(pl)
        )),
        want(&[pl])
    );
    assert_eq!(
        deps(PointDef::AlongPath {
            path: path.clone(),
            mode: PathExtent::ToObject(PointRef::SketchPoint {
                sketch: ts.sketch,
                point: ts.point
            }),
            value: 0.0
        }),
        want(&[path_sketch, ts.sketch])
    );
}

#[test]
fn a_changed_body_moves_the_point() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    let (edge, end) = edge_between(
        solid(&d, q),
        DVec3::new(40.0, 30.0, 20.0),
        DVec3::new(40.0, 30.0, 0.0),
    );
    let id = d
        .add_feature(
            "Punkt 1",
            point(PointDef::AtPoint(PointRef::EdgeEnd { edge, end })),
        )
        .unwrap();
    assert_at(d.point_pos(id).unwrap(), [40.0, 30.0, 20.0]);
    d.update(q, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = 25.0;
        }
    })
    .unwrap();
    assert_at(d.point_pos(id).expect("Punkt"), [40.0, 30.0, 25.0]);
}

#[test]
fn a_lost_reference_is_an_error() {
    let mut d = Document::new();
    let ts = fusion_sketch(&mut d);
    let id = d
        .add_feature(
            "Punkt 1",
            point(PointDef::AtPoint(PointRef::SketchPoint {
                sketch: ts.sketch,
                point: ts.point,
            })),
        )
        .unwrap();
    assert!(d.point_pos(id).is_some());
    d.update(ts.sketch, |k| {
        if let FeatureKind::Sketch(sf) = k {
            sf.sketch.remove_point(ts.point).unwrap();
        }
    })
    .unwrap();
    assert_eq!(d.point_pos(id), None);
    assert!(matches!(
        d.feature(id).unwrap().status,
        FeatureStatus::Error(_)
    ));
}

#[test]
fn point_pos_of_other_features_is_none() {
    let mut d = Document::new();
    let q = fusion_box(&mut d);
    assert_eq!(d.point_pos(q), None);
    assert_eq!(d.point_pos(FeatureId(9999)), None);
}

/// TP 7 E2, Task 6: Der Wert entlang Pfad ist ein Formelfeld wie bei der Ebene entlang Pfad
/// (Proportional als Anteil, Absolut als Abstand); „Auf Objekt“ und die übrigen Punkte haben
/// keines.
#[test]
fn along_path_value_takes_a_formula_like_the_plane() {
    let path = PathRef::Axis(AxisRef::Standard(StdAxis::X));
    let along = |mode| {
        point(PointDef::AlongPath {
            path: path.clone(),
            mode,
            value: 0.0,
        })
    };
    assert_eq!(
        field_keys(&along(PathExtent::Proportional)),
        [FieldKey::Anteil]
    );
    assert_eq!(
        field_keys(&along(PathExtent::Absolute)),
        [FieldKey::Abstand]
    );
    assert!(field_keys(&along(PathExtent::ToObject(PointRef::Origin))).is_empty());
    assert!(field_keys(&point(PointDef::AtPoint(PointRef::Origin))).is_empty());
    // Die Formel rechnet den Wert, auch negativ (vor dem Anfang, gerade verlängert).
    let mut d = Document::new();
    let mut formulas = Formulas::new();
    formulas.insert(FieldKey::Abstand, "-2*3".to_string());
    let id = d
        .add_feature_with_formulas("Punkt 1", along(PathExtent::Absolute), formulas)
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    assert_at(d.point_pos(id).unwrap(), [-6.0, 0.0, 0.0]);
}

/// Skizze mit einem 3D-Punkt (10, 0, 7) und einem 2D-Punkt (0, 10) auf XY.
fn sketch_3d_point(d: &mut Document) -> (FeatureId, PointId, PointId) {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze3D", Tolerance::default());
    let p3 = sk.add_point3(DVec3::new(10.0, 0.0, 7.0)).unwrap();
    let p2 = sk.add_point(0.0, 10.0).unwrap();
    let sketch = d
        .add_feature(
            "Skizze3D",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (sketch, p3, p2)
}

#[test]
fn at_point_of_3d_sketch_keeps_height() {
    let mut d = Document::new();
    let (sketch, p3, _) = sketch_3d_point(&mut d);
    let p = pos_of(
        &mut d,
        PointDef::AtPoint(PointRef::SketchPoint { sketch, point: p3 }),
    );
    assert_at(p, [10.0, 0.0, 7.0]);
}

#[test]
fn plane_through_3d_sketch_point_uses_height() {
    let mut d = Document::new();
    let (sketch, p3, p2) = sketch_3d_point(&mut d);
    let f = d
        .add_feature(
            "Ebene1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::ThreePoints([
                PointRef::Origin,
                PointRef::SketchPoint { sketch, point: p3 },
                PointRef::SketchPoint { sketch, point: p2 },
            ]))),
        )
        .unwrap();
    let frame = d.plane_frame(f).expect("Ebene fehlt");
    // Normale = (10, 0, 7) x (0, 10, 0) = (-70, 0, 100), normiert (bis aufs Vorzeichen).
    let n = DVec3::new(-70.0, 0.0, 100.0).normalize();
    assert!(frame.z.dot(n).abs() > 1.0 - 1e-9, "{:?}", frame.z);
}
