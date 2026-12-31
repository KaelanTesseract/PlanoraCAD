//! Kurven einer 3D-Skizze behalten ihre Höhe (Restpunkte O-A1): Punkt in der Kreismitte, Ebene und
//! Achse an einer Skizzenlinie, Achse und BKS an einem gekippten Kreis, Kurven als Pfad. Vorher
//! landeten sie alle auf der Skizzenebene (z = 0).

use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature, AxisLine};
use planora_feature::planes::{AxisRef, PathExtent, PathRef, PlaneDef, PlaneFeature};
use planora_feature::points::{CenterRef, PointDef, PointFeature};
use planora_feature::*;
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, Sketch};

const EPS: f64 = 1e-6;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

#[track_caller]
fn near(got: DVec3, want: DVec3) {
    assert!(got.distance(want) < EPS, "{got} statt {want}");
}

fn add(d: &mut Document, kind: FeatureKind) -> FeatureId {
    let id = d.add_feature("F 1", kind).unwrap();
    let status = &d.feature(id).unwrap().status;
    assert_eq!(*status, FeatureStatus::Ok);
    id
}

/// Dokument mit einer Skizze auf `plane`, die `build` füllt.
fn sketch_on(
    d: &mut Document,
    plane: StandardPlane,
    build: impl FnOnce(&mut Sketch) -> CurveId,
) -> (FeatureId, CurveId) {
    let mut sketch = Sketch::new(plane.frame(), "Skizze1", Tolerance::default());
    let curve = build(&mut sketch);
    let id = add(
        d,
        FeatureKind::Sketch(SketchFeature {
            sketch,
            plane: SketchPlane::Standard(plane),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    );
    (id, curve)
}

fn line(a: DVec3, b: DVec3) -> impl FnOnce(&mut Sketch) -> CurveId {
    move |s| {
        let (a, b) = (s.add_point3(a).unwrap(), s.add_point3(b).unwrap());
        s.add_line(a, b).unwrap()
    }
}

fn tilt() -> DVec3 {
    v(0.0, 1.0, 1.0).normalize()
}

/// Kreis um (10 | 5 | 7), um die x-Achse um 45° gekippt.
fn tilted_circle(s: &mut Sketch) -> CurveId {
    let m = s.add_point3(v(10.0, 5.0, 7.0)).unwrap();
    s.add_circle3(m, 3.0, tilt()).unwrap()
}

/// Der Punkt bei `share` der Pfadlänge.
fn on_path(d: &mut Document, (sketch, curve): (FeatureId, CurveId), share: f64) -> DVec3 {
    let id = add(
        d,
        FeatureKind::Point(PointFeature {
            def: PointDef::AlongPath {
                path: PathRef::Edges(vec![AxisEdgeRef::Sketch { sketch, curve }]),
                mode: PathExtent::Proportional,
                value: share,
            },
        }),
    );
    d.point_pos(id).unwrap()
}

fn axis_at(d: &mut Document, (sketch, curve): (FeatureId, CurveId)) -> AxisLine {
    let id = add(
        d,
        FeatureKind::Axis(AxisFeature {
            def: AxisDef::Edge(AxisEdgeRef::Sketch { sketch, curve }),
        }),
    );
    d.axis_line(id).unwrap()
}

fn plane_at(d: &mut Document, (sketch, curve): (FeatureId, CurveId), angle: f64) -> Frame {
    let axis = AxisRef::SketchLine { sketch, curve };
    let id = add(
        d,
        FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle { axis, angle })),
    );
    d.plane_frame(id).unwrap()
}

#[test]
fn point_in_the_circle_centre_keeps_the_height() {
    for (plane, want) in [
        (StandardPlane::XY, v(10.0, 5.0, 7.0)),
        // Rahmen der XZ-Ebene: x, z, -y.
        (StandardPlane::XZ, v(10.0, -7.0, 5.0)),
    ] {
        let mut d = Document::new();
        let (sketch, curve) = sketch_on(&mut d, plane, tilted_circle);
        let id = add(
            &mut d,
            FeatureKind::Point(PointFeature {
                def: PointDef::Center(CenterRef::SketchCurve { sketch, curve }),
            }),
        );
        near(d.point_pos(id).unwrap(), want);
    }
}

#[test]
fn plane_through_a_sketch_line_keeps_the_height() {
    let mut d = Document::new();
    let (a, b) = (v(1.0, 2.0, 6.0), v(11.0, 2.0, 16.0));
    let s = sketch_on(&mut d, StandardPlane::XY, line(a, b));
    let f = plane_at(&mut d, s, 0.0);
    near(f.origin, a);
    near(f.x, (b - a).normalize());
    // Bezug ist die Skizzennormale, senkrecht zur Linie gestellt.
    near(f.z, v(-1.0, 0.0, 1.0).normalize());
}

/// Steht die Linie senkrecht auf der Skizze, taugt die Skizzennormale nicht als Bezug: Dann gilt
/// wie bei der z-Achse des Ursprungs die XZ-Ebene.
#[test]
fn plane_through_an_upright_sketch_line() {
    let mut d = Document::new();
    let (a, b) = (v(4.0, 2.0, 1.0), v(4.0, 2.0, 9.0));
    let s = sketch_on(&mut d, StandardPlane::XY, line(a, b));
    let f = plane_at(&mut d, s, 0.0);
    near(f.origin, a);
    near(f.z, StandardPlane::XZ.frame().z);
    // Eine Ebene an dieser Ebene braucht auch die Fusion-Normale.
    let turned = plane_at(&mut d, s, 90.0);
    assert!(turned.is_orthonormal(1e-9), "{turned:?}");
}

#[test]
fn axis_on_a_sketch_line_keeps_the_height() {
    let mut d = Document::new();
    let (a, b) = (v(1.0, 2.0, 6.0), v(11.0, 2.0, 16.0));
    let s = sketch_on(&mut d, StandardPlane::XY, line(a, b));
    let axis = axis_at(&mut d, s);
    near(axis.dir, (b - a).normalize());
    near(axis.point + axis.dir * (a - axis.point).dot(axis.dir), a);
}

#[test]
fn axis_of_a_tilted_circle_stands_on_the_circle() {
    let mut d = Document::new();
    let s = sketch_on(&mut d, StandardPlane::XY, tilted_circle);
    let axis = axis_at(&mut d, s);
    near(axis.point, v(10.0, 5.0, 7.0));
    near(axis.dir, tilt());
}

#[test]
fn ucs_in_a_tilted_circle_stands_on_the_circle() {
    let mut d = Document::new();
    let (sketch, curve) = sketch_on(&mut d, StandardPlane::XY, tilted_circle);
    let id = add(
        &mut d,
        FeatureKind::Ucs(UcsFeature::new(SnapRef::Curve {
            curve: AxisEdgeRef::Sketch { sketch, curve },
            at: CurveAt::Center,
        })),
    );
    let f = d.ucs_frame(id).unwrap();
    near(f.origin, v(10.0, 5.0, 7.0));
    near(f.z, tilt());
}

#[test]
fn a_tilted_circle_as_path_keeps_the_height() {
    let mut d = Document::new();
    let s = sketch_on(&mut d, StandardPlane::XY, tilted_circle);
    let m = v(10.0, 5.0, 7.0);
    for k in 0..8 {
        let p = on_path(&mut d, s, k as f64 / 8.0);
        assert!((p.distance(m) - 3.0).abs() < EPS, "{p}");
        assert!((p - m).dot(tilt()).abs() < EPS, "{p}");
    }
}

#[test]
fn a_lifted_arc_as_path_runs_from_start_to_end() {
    let mut d = Document::new();
    // Viertelbogen auf halber Höhe, um die gekippte Normale gegen den Uhrzeigersinn.
    let (m, r) = (v(10.0, 5.0, 7.0), 3.0);
    let (x, y) = (DVec3::X, tilt().cross(DVec3::X));
    let s = sketch_on(&mut d, StandardPlane::XY, |s| {
        let c = s.add_point3(m).unwrap();
        let a = s.add_point3(m + x * r).unwrap();
        let b = s.add_point3(m + y * r).unwrap();
        s.add_arc3(c, a, b, tilt()).unwrap()
    });
    near(on_path(&mut d, s, 0.0), m + x * r);
    near(on_path(&mut d, s, 1.0), m + y * r);
    near(on_path(&mut d, s, 0.5), m + (x + y).normalize() * r);
}

#[test]
fn a_3d_spline_as_path_goes_through_its_points() {
    let mut d = Document::new();
    let pts = [
        v(0.0, 0.0, 2.0),
        v(10.0, 5.0, 8.0),
        v(20.0, 0.0, 14.0),
        v(30.0, 5.0, 3.0),
    ];
    let s = sketch_on(&mut d, StandardPlane::XY, |s| {
        let ids = pts.map(|p| s.add_point3(p).unwrap());
        s.add_spline(&ids).unwrap()
    });
    near(on_path(&mut d, s, 0.0), pts[0]);
    near(on_path(&mut d, s, 1.0), pts[3]);
    // Der Linienzug liegt auf der Kurve.
    let sk = d.sketch_of(s.0).unwrap();
    let (curve, t0, t1) = sk.curve_world(s.1).unwrap();
    let samples: Vec<DVec3> = (0..=6000)
        .map(|k| curve.point(t0 + (t1 - t0) * k as f64 / 6000.0))
        .collect();
    for share in [0.2, 0.41, 0.77] {
        let p = on_path(&mut d, s, share);
        let off = samples
            .iter()
            .map(|q| q.distance(p))
            .fold(f64::INFINITY, f64::min);
        assert!(off < 5e-3, "{p}: {off}");
    }
}

#[test]
fn a_lifted_ellipse_as_path_keeps_the_height() {
    let mut d = Document::new();
    let m = v(10.0, 5.0, 7.0);
    let s = sketch_on(&mut d, StandardPlane::XY, |s| {
        let c = s.add_point3(m).unwrap();
        s.add_ellipse3(c, v(6.0, 0.0, 0.0), 2.0, tilt()).unwrap()
    });
    near(on_path(&mut d, s, 0.0), m + DVec3::X * 6.0);
    near(on_path(&mut d, s, 0.5), m - DVec3::X * 6.0);
}

/// Eine Linie senkrecht auf ihrer Skizze ist eine gültige Drehachse, keine Linie der Länge 0.
#[test]
fn revolve_around_an_upright_sketch_line() {
    let mut d = Document::new();
    let upright = line(DVec3::ZERO, v(0.0, 0.0, 10.0));
    let (axis_sketch, axis_line) = sketch_on(&mut d, StandardPlane::XY, upright);
    let (profile, own) = sketch_on(&mut d, StandardPlane::XZ, |s| {
        let (a, b) = (
            s.add_point(30.0, 0.0).unwrap(),
            s.add_point(30.0, 5.0).unwrap(),
        );
        let l = s.add_line(a, b).unwrap();
        s.set_construction(l, true).unwrap();
        s.add_rectangle(DVec2::new(10.0, 0.0), DVec2::new(20.0, 10.0))
            .unwrap();
        l
    });
    let r = add(
        &mut d,
        FeatureKind::Revolve {
            sketch: profile,
            profiles: ProfileSel::Index(0),
            axis: own,
            options: Some(Box::new(RevolveOptions {
                axis: Some(RevolveAxisRef::Axis(AxisRef::SketchLine {
                    sketch: axis_sketch,
                    curve: axis_line,
                })),
                extent: RevolveExtent::Angle,
                angle: 90.0,
                ..Default::default()
            })),
        },
    );
    let body = d.body(BodyRef {
        feature: r,
        index: 0,
    });
    let far = body
        .unwrap()
        .vertices
        .iter()
        .map(|(_, p)| p.point.truncate().length())
        .fold(0.0, f64::max);
    assert!((far - 20.0).abs() < EPS, "{far}");
}
