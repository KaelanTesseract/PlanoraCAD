//! Größe der Konstruktionsebenen und der Achse durch zwei Ebenen wie in Fusion (M-B3, M-B4).
//! Zielwerte aus `docs/superpowers/specs/2026-12-28-restpunkte-messung.md`: Quader 100 × 60 × 20
//! mit einer Ecke im Ursprung, Zylinder r 10 h 40. Gemessen wird das Rechteck, das „3D-Geometrie
//! einbeziehen“ einzieht (dasselbe wie in der Ansicht).

use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature, display_segment};
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis,
};
use planora_feature::*;
use planora_kernel::{Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::helpers::Included;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn solid(d: &Document, feature: FeatureId) -> &Solid {
    d.body(BodyRef { feature, index: 0 }).unwrap()
}

/// Dokument mit dem Quader 100 × 60 × 20 der Messung.
fn with_box() -> (Document, FeatureId) {
    let mut d = Document::new();
    let b = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: v(100.0, 60.0, 20.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, b)
}

/// Dokument mit dem Zylinder r 10 h 40 der Messung.
fn with_cylinder() -> (Document, FeatureId) {
    let mut d = Document::new();
    let c = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 10.0,
                height: 40.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    (d, c)
}

fn flat(d: &Document, b: FeatureId, n: DVec3) -> FaceRef {
    let s = solid(d, b);
    let (id, _) = s
        .faces
        .iter()
        .find(|(f, _)| planora_sketch::plane_of_face(s, *f).is_some_and(|f| f.z.dot(n) > 0.999))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn edge(d: &Document, b: FeatureId, p: DVec3, q: DVec3) -> EdgeRef {
    let s = solid(d, b);
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| {
            let (a, b) = (s.vertices[e.start].point, s.vertices[e.end].point);
            a.distance(p) + b.distance(q) < 1e-9 || a.distance(q) + b.distance(p) < 1e-9
        })
        .expect("Kante fehlt");
    EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
}

fn plane(d: &mut Document, def: PlaneDef) -> FeatureId {
    let id = d
        .add_feature("Ebene", FeatureKind::Plane(PlaneFeature::new(def)))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    id
}

fn offset(base: PlaneBase, distance: f64) -> PlaneDef {
    PlaneDef::Offset {
        base,
        distance,
        to: None,
    }
}

/// Hülle des Rechtecks der Ebene `id` in Weltkoordinaten.
fn rect(d: &Document, id: PlaneId) -> (DVec3, DVec3) {
    let at = d.features().len();
    let pieces = included_pieces(d, at, &Frame::WORLD, &IncludeRef::Plane(id)).unwrap();
    assert_eq!(pieces.len(), 4);
    pieces.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| {
            let Included::Line(a, b) = p else {
                panic!("{p:?}")
            };
            (lo.min(*a).min(*b), hi.max(*a).max(*b))
        },
    )
}

#[track_caller]
fn assert_rect(d: &Document, id: FeatureId, lo: DVec3, hi: DVec3) {
    let got = rect(d, PlaneId::Feature(id));
    assert!(
        got.0.distance(lo) < 1e-6 && got.1.distance(hi) < 1e-6,
        "{got:?} statt {lo} … {hi}"
    );
}

#[test]
fn origin_planes_are_a_fixed_square_in_the_positive_quadrant() {
    for d in [Document::new(), with_box().0] {
        for (p, x, y) in [
            (StandardPlane::XY, DVec3::X, DVec3::Y),
            (StandardPlane::XZ, DVec3::X, DVec3::Z),
            (StandardPlane::YZ, DVec3::Y, DVec3::Z),
        ] {
            let (lo, hi) = rect(&d, PlaneId::Standard(p));
            let (want_lo, want_hi) = ((x + y) * 2.5, (x + y) * 20.0);
            assert!(
                lo.distance(want_lo) < 1e-9 && hi.distance(want_hi) < 1e-9,
                "{p:?}: {lo} … {hi}"
            );
        }
    }
}

#[test]
fn an_offset_plane_grows_by_ten_percent_per_side() {
    let (mut d, b) = with_box();
    let p = plane(&mut d, offset(PlaneBase::Standard(StandardPlane::XY), 30.0));
    assert_rect(&d, p, v(0.75, 0.75, 30.0), v(21.75, 21.75, 30.0));
    let top = flat(&d, b, DVec3::Z);
    let p = plane(&mut d, offset(PlaneBase::Face(top), 10.0));
    assert_rect(&d, p, v(-10.0, -6.0, 30.0), v(110.0, 66.0, 30.0));
    // Versatz von der Fläche 60 × 20, und davon noch einmal.
    let side = flat(&d, b, DVec3::X);
    let p = plane(&mut d, offset(PlaneBase::Face(side), 10.0));
    assert_rect(&d, p, v(110.0, -6.0, -2.0), v(110.0, 66.0, 22.0));
    let p = plane(&mut d, offset(PlaneBase::Plane(p), 10.0));
    assert_rect(&d, p, v(120.0, -13.2, -4.4), v(120.0, 73.2, 24.4));
}

#[test]
fn an_offset_plane_on_a_circle_uses_its_bounding_square() {
    let (mut d, c) = with_cylinder();
    let top = flat(&d, c, DVec3::Z);
    let p = plane(&mut d, offset(PlaneBase::Face(top), 5.0));
    assert_rect(&d, p, v(-12.0, -12.0, 45.0), v(12.0, 12.0, 45.0));
}

#[test]
fn a_middle_plane_is_as_large_as_an_offset_of_its_faces() {
    let (mut d, b) = with_box();
    let ends = [DVec3::X, -DVec3::X].map(|n| PlaneBase::Face(flat(&d, b, n)));
    let [a, z] = ends;
    let p = plane(&mut d, PlaneDef::Mid { a, b: z });
    assert_rect(&d, p, v(50.0, -6.0, -2.0), v(50.0, 66.0, 22.0));
    let [a, z] = [DVec3::Z, -DVec3::Z].map(|n| PlaneBase::Face(flat(&d, b, n)));
    let p = plane(&mut d, PlaneDef::Mid { a, b: z });
    assert_rect(&d, p, v(-10.0, -6.0, 10.0), v(110.0, 66.0, 10.0));
}

#[test]
fn a_tangent_plane_is_diameter_by_height() {
    let (mut d, c) = with_cylinder();
    let s = solid(&d, c);
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    let face = FaceRef::from_face(s, id, &Tolerance::default()).unwrap();
    let p = plane(
        &mut d,
        PlaneDef::Tangent {
            face,
            base: PlaneBase::Standard(StandardPlane::YZ),
            angle: 0.0,
        },
    );
    assert_rect(&d, p, v(10.0, -12.0, -4.0), v(10.0, 12.0, 44.0));
}

#[test]
fn planes_through_points_and_edges_use_their_hull() {
    let (mut d, b) = with_box();
    let front = edge(&d, b, v(0.0, 0.0, 0.0), v(100.0, 0.0, 0.0));
    let above = edge(&d, b, v(0.0, 0.0, 20.0), v(100.0, 0.0, 20.0));
    let start_low = {
        let s = solid(&d, b);
        let e = resolve_edge(&[s], &front, &Tolerance::default()).unwrap();
        s.vertices[s.edges[e.edge].start].point.x < 1.0
    };
    let end = |edge: &EdgeRef, end| PointRef::EdgeEnd {
        edge: edge.clone(),
        end,
    };
    // (0, 0, 0), (100, 0, 0) und ein Ende der oberen Kante.
    let points = [
        end(&front, !start_low),
        end(&front, start_low),
        end(&above, false),
    ];
    let want = (v(-10.0, 0.0, -2.0), v(110.0, 0.0, 22.0));
    let p = plane(&mut d, PlaneDef::ThreePoints(points));
    assert_rect(&d, p, want.0, want.1);
    let p = plane(
        &mut d,
        PlaneDef::TwoEdges {
            a: AxisRef::Edge(front),
            b: AxisRef::Edge(above),
        },
    );
    assert_rect(&d, p, want.0, want.1);
}

#[test]
fn an_angle_plane_is_a_square_as_long_as_its_axis() {
    let (mut d, b) = with_box();
    for (p, q, half) in [
        (v(0.0, 0.0, 0.0), v(100.0, 0.0, 0.0), 60.0),
        (v(0.0, 0.0, 0.0), v(0.0, 0.0, 20.0), 12.0),
    ] {
        let e = edge(&d, b, p, q);
        let id = plane(
            &mut d,
            PlaneDef::Angle {
                axis: AxisRef::Edge(e),
                angle: 0.0,
            },
        );
        let (lo, hi) = rect(&d, PlaneId::Feature(id));
        let (mid, along) = ((p + q) * 0.5, (q - p).normalize());
        assert!(((lo + hi) * 0.5).distance(mid) < 1e-6, "{lo} … {hi}");
        assert!(((hi - lo).dot(along) - 2.0 * half).abs() < 1e-6);
        // Quadratisch: quer zur Kante gleich lang.
        assert!(((hi - lo).length() - 2.0 * half * 2f64.sqrt()).abs() < 1e-6);
    }
    // Um die Ursprungsachse X: ±12,45 um x = 12,125.
    let id = plane(
        &mut d,
        PlaneDef::Angle {
            axis: AxisRef::Standard(StdAxis::X),
            angle: 0.0,
        },
    );
    let (lo, hi) = rect(&d, PlaneId::Feature(id));
    assert!((lo.x + 0.325).abs() < 1e-9 && (hi.x - 24.575).abs() < 1e-9);
    assert!(((lo + hi) * 0.5).distance(v(12.125, 0.0, 0.0)) < 1e-9);
}

#[test]
fn a_plane_along_a_path_is_the_measured_square() {
    let (mut d, b) = with_box();
    let e = edge(&d, b, v(0.0, 0.0, 0.0), v(100.0, 0.0, 0.0));
    let id = plane(
        &mut d,
        PlaneDef::AlongPath {
            path: PathRef::Edges(vec![AxisEdgeRef::Body(e)]),
            extent: PathExtent::Proportional,
            value: 0.5,
            tangent_chain: false,
        },
    );
    assert_rect(&d, id, v(50.0, -20.0, -20.0), v(50.0, 20.0, 20.0));
}

/// Anfang und Ende der Achse durch die Ebenen `a` und `b` entlang X.
fn axis_x(d: &mut Document, a: PlaneBase, b: PlaneBase) -> (f64, f64) {
    let id = d
        .add_feature(
            "Achse",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPlanes(a, b),
            }),
        )
        .unwrap();
    let (p, q) = display_segment(&d.axis_line(id).expect("Achse"), 999.0);
    (p.x.min(q.x), p.x.max(q.x))
}

#[track_caller]
fn assert_span(got: (f64, f64), want: (f64, f64)) {
    assert!(
        (got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6,
        "{got:?} statt {want:?}"
    );
}

#[test]
fn the_axis_of_two_planes_is_the_mean_of_both_plus_twenty_percent() {
    use StandardPlane::{XY, XZ};
    let mut d = Document::new();
    let xy = plane(&mut d, offset(PlaneBase::Standard(XY), 10.0));
    let xz = plane(&mut d, offset(PlaneBase::Standard(XZ), 10.0));
    let got = axis_x(&mut d, PlaneBase::Plane(xy), PlaneBase::Plane(xz));
    assert_span(got, (-3.45, 25.95));
    // Zwei Grundebenen.
    let got = axis_x(&mut d, PlaneBase::Standard(XY), PlaneBase::Standard(XZ));
    assert_span(got, (-1.0, 23.5));
}

#[test]
fn the_axis_of_two_planes_with_different_ranges_uses_the_mean_ends() {
    // Die Rechtecke der Messung (von Hand gesetzt) als Flächen: Bereiche in X.
    let cases = [
        ((-80.0, 80.0), (-40.0, 40.0), (-84.0, 84.0)),
        ((0.0, 60.0), (0.0, 20.0), (-8.0, 48.0)),
        ((0.0, 60.0), (0.0, 40.0), (-10.0, 60.0)),
        ((0.0, 60.0), (-40.0, 0.0), (-30.0, 40.0)),
    ];
    for (a, b, want) in cases {
        let mut d = Document::new();
        let mut block = |x: (f64, f64), y: f64, z: f64| {
            d.add_feature(
                "Quader",
                FeatureKind::Box {
                    size: v(x.1 - x.0, 5.0, 5.0),
                    origin: v(x.0, y, z),
                },
            )
            .unwrap()
        };
        let (low, side) = (block(a, 0.0, 0.0), block(b, 50.0, 50.0));
        let fa = PlaneBase::Face(flat(&d, low, DVec3::Z));
        let fb = PlaneBase::Face(flat(&d, side, DVec3::Y));
        assert_span(axis_x(&mut d, fa, fb), want);
    }
    // Ältere Messung: Deckfläche 0…40 und Grundebene XZ.
    let mut d = Document::new();
    let b = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: v(40.0, 30.0, 20.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let top = PlaneBase::Face(flat(&d, b, DVec3::Z));
    let got = axis_x(&mut d, top, PlaneBase::Standard(StandardPlane::XZ));
    assert_span(got, (-4.5, 35.75));
}
