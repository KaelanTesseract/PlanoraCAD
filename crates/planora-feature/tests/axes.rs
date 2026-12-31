//! Konstruktionsachsen (TP 5c, Task 6): je Art ein Rechentest, Folgen bei geänderten Körpern,
//! harte Bezüge, verlorene Bezüge und die Nutzer (Ebene unter Winkel, Zugrichtung).

use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature, AxisLine, display_segment};
use planora_feature::planes::{
    self, AxisRef, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis,
};
use planora_feature::*;
use planora_kernel::{Curve, Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::{CurveId, PointId, Sketch};

const EPS: f64 = 1e-9;

fn axis(def: AxisDef) -> FeatureKind {
    FeatureKind::Axis(AxisFeature { def })
}

fn add_box(d: &mut Document, size: DVec3, origin: DVec3) -> FeatureId {
    d.add_feature("Quader1", FeatureKind::Box { size, origin })
        .unwrap()
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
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

fn face_of(s: &Solid, want: impl Fn(&Surface) -> bool) -> FaceRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| want(&f.surface))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &tol).unwrap()
}

/// Gerade Kante zwischen `p` und `q` und ob `p` ihr Ende ist (dann läuft sie von `q` nach `p`).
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

fn circle_edge_at_z(s: &Solid, z: f64) -> EdgeRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .edges
        .iter()
        .find(|(_, e)| matches!(&e.curve, Curve::Circle { frame, .. } if (frame.origin.z - z).abs() < 1e-9))
        .expect("Kreiskante fehlt");
    EdgeRef::from_edge(s, id, &tol).unwrap()
}

/// Skizze auf XY mit den Punkten `pts`; liefert Kennung und Punkte.
fn add_sketch(d: &mut Document, pts: &[(f64, f64)]) -> (FeatureId, Vec<PointId>) {
    let (s, ids, _) = add_sketch_with_line(d, pts);
    (s, ids)
}

/// Wie [`add_sketch`], dazu eine Linie durch die ersten beiden Punkte (falls es zwei gibt).
fn add_sketch_with_line(
    d: &mut Document,
    pts: &[(f64, f64)],
) -> (FeatureId, Vec<PointId>, Option<CurveId>) {
    let tol = Tolerance::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", tol);
    let ids: Vec<PointId> = pts
        .iter()
        .map(|(x, y)| sk.add_point(*x, *y).unwrap())
        .collect();
    let line = (ids.len() >= 2).then(|| sk.add_line(ids[0], ids[1]).unwrap());
    let s = d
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
    (s, ids, line)
}

fn line_of(d: &Document, id: FeatureId) -> AxisLine {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    d.axis_line(id).expect("keine Achse")
}

/// Meldung des Fehlerstatus, so wie die Eingabemeldung des Features sie ausgibt (ohne Vorspann).
fn error_of(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m
            .strip_prefix(&FeatureError::InvalidInput(String::new()).to_string())
            .unwrap_or(m)
            .to_string(),
        st => panic!("{st:?}"),
    }
}

fn assert_near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-9, "{a} ≠ {b}");
}

/// Richtung bis auf das Vorzeichen gleich.
fn assert_parallel(a: DVec3, b: DVec3) {
    assert!(
        a.cross(b).length() < 1e-9 && a.dot(b).abs() > 0.999,
        "{a} ∦ {b}"
    );
}

fn span_len(l: &AxisLine) -> f64 {
    let (lo, hi) = l.span.expect("kein Bereich");
    hi - lo
}

#[test]
fn through_cylinder_gives_its_axis_and_span() {
    let mut d = Document::new();
    let c = d
        .add_feature(
            "Zylinder1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let face = face_of(solid(&d, c), |s| matches!(s, Surface::Cylinder { .. }));
    let a = d
        .add_feature("Achse 1", axis(AxisDef::Revolved(face)))
        .unwrap();
    let l = line_of(&d, a);
    assert!(
        l.point.x.abs() < EPS && l.point.y.abs() < EPS,
        "{}",
        l.point
    );
    assert_parallel(l.dir, DVec3::Z);
    assert!((l.dir.length() - 1.0).abs() < EPS);
    // Höhe 20 mm, je Ende um die Hälfte verlängert.
    assert!((span_len(&l) - 40.0).abs() < 1e-6, "{:?}", l.span);
    assert_eq!(d.feature(a).unwrap().kind.label(), "Achse");
    assert!(d.visible_bodies().len() == 1, "eine Achse ist kein Körper");
    d.check_invariants().unwrap();
}

#[test]
fn through_sphere_is_refused() {
    let mut d = Document::new();
    let sph = d
        .add_feature(
            "Kugel1",
            FeatureKind::Sphere {
                radius: 5.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let face = face_of(solid(&d, sph), |s| matches!(s, Surface::Sphere { .. }));
    let a = d
        .add_feature("Achse 1", axis(AxisDef::Revolved(face)))
        .unwrap();
    assert_eq!(error_of(&d, a), planora_i18n::tr!("feature-axis-face-kind"));
    assert_eq!(d.axis_line(a), None);
}

#[test]
fn perpendicular_at_point_follows_the_face() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(20.0, 20.0, 20.0), DVec3::ZERO);
    let top = face_with_normal(solid(&d, q), DVec3::Z);
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::PerpAtPoint {
                face: top,
                at: DVec3::new(5.0, 5.0, 20.0),
            }),
        )
        .unwrap();
    let l = line_of(&d, a);
    assert_near(l.point, DVec3::new(5.0, 5.0, 20.0));
    assert_near(l.dir, DVec3::Z);
    // Körper 20 mm hoch unter dem Punkt, je Ende um 20 % verlängert.
    assert!((span_len(&l) - 28.0).abs() < 1e-6, "{:?}", l.span);
    d.update(q, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = 30.0;
        }
    })
    .unwrap();
    let l = line_of(&d, a);
    assert_near(l.point, DVec3::new(5.0, 5.0, 30.0));
    assert_near(l.dir, DVec3::Z);
    d.check_invariants().unwrap();
}

#[test]
fn perpendicular_at_point_off_the_face_is_an_error() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(20.0, 20.0, 20.0), DVec3::ZERO);
    let top = face_with_normal(solid(&d, q), DVec3::Z);
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::PerpAtPoint {
                face: top,
                at: DVec3::new(5.0, 5.0, 20.0),
            }),
        )
        .unwrap();
    line_of(&d, a);
    d.update(q, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.x = 4.0;
            size.y = 4.0;
        }
    })
    .unwrap();
    assert_eq!(
        error_of(&d, a),
        planora_i18n::tr!("feature-axis-point-off-face")
    );
    assert_eq!(d.axis_line(a), None);
}

#[test]
fn two_planes_meet_in_a_line() {
    let mut d = Document::new();
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::TwoPlanes(
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::YZ),
            )),
        )
        .unwrap();
    let l = line_of(&d, a);
    assert_near(l.dir, DVec3::Y);
    assert_near(l.point, DVec3::ZERO);
    // Zwei Grundebenen: feste Strecke entlang der positiven Weltachse.
    assert_eq!(l.span, Some((-1.0, 23.5)));

    // Versetzte Ebene: Der Punkt der Geraden, der dem Ursprung am nächsten liegt.
    let off = d
        .add_feature(
            "Ebene1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 10.0,
                to: None,
            })),
        )
        .unwrap();
    let b = d
        .add_feature(
            "Achse 2",
            axis(AxisDef::TwoPlanes(
                PlaneBase::Plane(off),
                PlaneBase::Standard(StandardPlane::YZ),
            )),
        )
        .unwrap();
    let l = line_of(&d, b);
    assert_near(l.point, DVec3::new(0.0, 0.0, 10.0));
    assert_near(l.dir, DVec3::Y);
}

#[test]
fn parallel_planes_are_refused() {
    let mut d = Document::new();
    let off = d
        .add_feature(
            "Ebene1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 10.0,
                to: None,
            })),
        )
        .unwrap();
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::TwoPlanes(
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Plane(off),
            )),
        )
        .unwrap();
    assert_eq!(
        error_of(&d, a),
        planora_i18n::tr!("feature-axis-parallel-planes")
    );
}

#[test]
fn two_points_give_direction_and_span() {
    let mut d = Document::new();
    let (s, pts) = add_sketch(&mut d, &[(10.0, 0.0)]);
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::TwoPoints(
                PointRef::Origin,
                PointRef::SketchPoint {
                    sketch: s,
                    point: pts[0],
                },
            )),
        )
        .unwrap();
    let l = line_of(&d, a);
    assert_near(l.point, DVec3::ZERO);
    assert_near(l.dir, DVec3::X);
    let (lo, hi) = l.span.unwrap();
    // Je Ende um 20 % der Länge verlängert.
    assert!(
        (lo + 2.0).abs() < EPS && (hi - 12.0).abs() < EPS,
        "{:?}",
        l.span
    );

    let b = d
        .add_feature(
            "Achse 2",
            axis(AxisDef::TwoPoints(PointRef::Origin, PointRef::Origin)),
        )
        .unwrap();
    assert_eq!(
        error_of(&d, b),
        planora_i18n::tr!("feature-axis-same-point")
    );
}

#[test]
fn edge_line_and_circle() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(20.0, 20.0, 20.0), DVec3::ZERO);
    let (p, e) = (DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0));
    let (edge, swapped) = edge_between(solid(&d, q), p, e);
    let a = d
        .add_feature("Achse 1", axis(AxisDef::Edge(AxisEdgeRef::Body(edge))))
        .unwrap();
    let l = line_of(&d, a);
    // Anfang → Ende der Kante, nicht die Reihenfolge der Abfrage.
    let (from, to) = if swapped { (e, p) } else { (p, e) };
    assert_near(l.point, from);
    assert_near(l.dir, (to - from).normalize());
    let (lo, hi) = l.span.unwrap();
    // Je Ende um 10 % der Länge verlängert.
    assert!(
        (lo + 2.0).abs() < EPS && (hi - 22.0).abs() < EPS,
        "{:?}",
        l.span
    );

    // Obere Kreiskante eines Zylinders.
    let c = d
        .add_feature(
            "Zylinder1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let circle = circle_edge_at_z(solid(&d, c), 20.0);
    let b = d
        .add_feature("Achse 2", axis(AxisDef::Edge(AxisEdgeRef::Body(circle))))
        .unwrap();
    let l = line_of(&d, b);
    assert_near(l.point, DVec3::new(100.0, 0.0, 20.0));
    assert_parallel(l.dir, DVec3::Z);
    assert_eq!(l.span, Some((-5.0, 5.0))); // Kreis: (−r, r)

    // Skizzenlinie, -bogen, -kreis, Ellipse und Spline.
    let tol = Tolerance::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze2", tol);
    let (p0, p1) = (
        sk.add_point(0.0, 0.0).unwrap(),
        sk.add_point(6.0, 8.0).unwrap(),
    );
    let line = sk.add_line(p0, p1).unwrap();
    let ctr = sk.add_point(3.0, 4.0).unwrap();
    let (s0, s1) = (
        sk.add_point(8.0, 4.0).unwrap(),
        sk.add_point(3.0, 9.0).unwrap(),
    );
    let arc = sk.add_arc(ctr, s0, s1).unwrap();
    let circ_c = sk.add_point(-5.0, 2.0).unwrap();
    let circle = sk.add_circle(circ_c, 2.0).unwrap();
    let ell_c = sk.add_point(0.0, -10.0).unwrap();
    let ellipse = sk
        .add_ellipse(ell_c, planora_math::DVec2::new(4.0, 0.0), 2.0)
        .unwrap();
    let sp: Vec<PointId> = [(20.0, 0.0), (22.0, 3.0), (25.0, 1.0)]
        .iter()
        .map(|(x, y)| sk.add_point(*x, *y).unwrap())
        .collect();
    let spline = sk.add_spline(&sp).unwrap();
    let s = d
        .add_feature(
            "Skizze2",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let sketch_axis = |d: &mut Document, name: &str, curve: CurveId| {
        d.add_feature(
            name,
            axis(AxisDef::Edge(AxisEdgeRef::Sketch { sketch: s, curve })),
        )
        .unwrap()
    };
    let id = sketch_axis(&mut d, "A3", line);
    let l = line_of(&d, id);
    assert_near(l.point, DVec3::ZERO);
    assert_near(l.dir, DVec3::new(0.6, 0.8, 0.0));
    assert!((span_len(&l) - 12.0).abs() < EPS);
    for (name, curve, center) in [
        ("A4", arc, DVec3::new(3.0, 4.0, 0.0)),
        ("A5", circle, DVec3::new(-5.0, 2.0, 0.0)),
    ] {
        let id = sketch_axis(&mut d, name, curve);
        let l = line_of(&d, id);
        assert_near(l.point, center);
        // Skizze auf XY: Fusion-Skizzennormale +Z (mit Vorzeichen).
        assert_near(l.dir, DVec3::Z);
        // Kreis und Bogen: (−r, r) um den Mittelpunkt.
        let (lo, hi) = l.span.unwrap();
        assert!(hi > 0.0 && (lo + hi).abs() < EPS, "{:?}", l.span);
    }
    for (name, curve) in [("A6", ellipse), ("A7", spline)] {
        let id = sketch_axis(&mut d, name, curve);
        assert_eq!(
            error_of(&d, id),
            planora_i18n::tr!("feature-axis-edge-kind")
        );
    }
}

#[test]
fn perpendicular_to_face_at_point_projects_the_point() {
    let mut d = Document::new();
    let q = add_box(
        &mut d,
        DVec3::new(10.0, 10.0, 7.0),
        DVec3::new(3.0, 4.0, 0.0),
    );
    let (edge, is_end) = edge_between(
        solid(&d, q),
        DVec3::new(3.0, 4.0, 7.0),
        DVec3::new(13.0, 4.0, 7.0),
    );
    let corner = PointRef::EdgeEnd { edge, end: is_end };
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::PerpToFace {
                plane: PlaneBase::Standard(StandardPlane::XY),
                point: corner.clone(),
            }),
        )
        .unwrap();
    let l = line_of(&d, a);
    assert_near(l.point, DVec3::new(3.0, 4.0, 0.0));
    assert_near(l.dir, DVec3::Z);
    // An einer Ursprungsebene: Fußpunkt ± halbe Kante des Ebenenrechtecks (kleiner Quader:
    // Mindestmaß 25 mm), fest als Strecke (Gesamtreview, Minor 2).
    assert_eq!(l.span, Some((-25.0, 25.0)));

    // Eine gewölbte Fläche ist keine Ebene.
    let c = d
        .add_feature(
            "Zylinder1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let curved = face_of(solid(&d, c), |s| matches!(s, Surface::Cylinder { .. }));
    let b = d
        .add_feature(
            "Achse 2",
            axis(AxisDef::PerpToFace {
                plane: PlaneBase::Face(curved),
                point: corner,
            }),
        )
        .unwrap();
    assert_eq!(
        error_of(&d, b),
        planora_i18n::tr!("feature-plane-face-not-flat")
    );
}

#[test]
fn dependencies_are_hard_like_planes() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(20.0, 20.0, 20.0), DVec3::ZERO);
    let (s, pts, line) = add_sketch_with_line(&mut d, &[(1.0, 1.0), (5.0, 5.0)]);
    let p = d
        .add_feature(
            "Ebene1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 3.0,
                to: None,
            })),
        )
        .unwrap();
    let top = face_with_normal(solid(&d, q), DVec3::Z);
    let (edge, _) = edge_between(solid(&d, q), DVec3::ZERO, DVec3::new(20.0, 0.0, 0.0));
    let sp = |i: usize| PointRef::SketchPoint {
        sketch: s,
        point: pts[i],
    };
    let ee = PointRef::EdgeEnd {
        edge: edge.clone(),
        end: false,
    };
    let deps = |def: AxisDef| {
        let a = AxisFeature { def };
        let from_feature = FeatureKind::Axis(a.clone()).dependencies();
        let mut raw = a.dependencies();
        raw.sort();
        raw.dedup();
        assert_eq!(from_feature, raw, "Feature und Achse müssen übereinstimmen");
        from_feature
    };
    assert_eq!(deps(AxisDef::Revolved(top.clone())), vec![q]);
    assert_eq!(
        deps(AxisDef::PerpAtPoint {
            face: top.clone(),
            at: DVec3::ZERO
        }),
        vec![q]
    );
    assert_eq!(
        deps(AxisDef::TwoPlanes(
            PlaneBase::Plane(p),
            PlaneBase::Face(top.clone())
        )),
        vec![q, p]
    );
    assert_eq!(
        deps(AxisDef::TwoPlanes(
            PlaneBase::Standard(StandardPlane::XY),
            PlaneBase::Standard(StandardPlane::YZ)
        )),
        vec![]
    );
    assert_eq!(deps(AxisDef::TwoPoints(sp(0), sp(1))), vec![s]);
    assert_eq!(
        deps(AxisDef::TwoPoints(PointRef::Origin, ee.clone())),
        vec![q]
    );
    assert_eq!(deps(AxisDef::Edge(AxisEdgeRef::Body(edge))), vec![q]);
    assert_eq!(
        deps(AxisDef::Edge(AxisEdgeRef::Sketch {
            sketch: s,
            curve: line.unwrap()
        })),
        vec![s]
    );
    assert_eq!(
        deps(AxisDef::PerpToFace {
            plane: PlaneBase::Plane(p),
            point: sp(0)
        }),
        vec![s, p]
    );
    // Das Feature, auf das die Achse verweist, lässt sich nicht still entfernen.
    let a = d
        .add_feature("Achse 1", axis(AxisDef::TwoPoints(sp(0), sp(1))))
        .unwrap();
    assert_eq!(d.feature(a).unwrap().kind.dependencies(), vec![s]);
}

#[test]
fn lost_reference_is_an_error_not_a_replacement() {
    let mut d = Document::new();
    let (s, pts) = add_sketch(&mut d, &[(10.0, 0.0)]);
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::TwoPoints(
                PointRef::Origin,
                PointRef::SketchPoint {
                    sketch: s,
                    point: pts[0],
                },
            )),
        )
        .unwrap();
    line_of(&d, a);
    d.update(s, |k| {
        if let FeatureKind::Sketch(sf) = k {
            sf.sketch.remove_point(pts[0]).unwrap();
        }
    })
    .unwrap();
    assert_eq!(
        error_of(&d, a),
        planora_i18n::tr!("feature-plane-point-missing")
    );
    assert_eq!(d.axis_line(a), None);
}

#[test]
fn display_segment_draws_the_finished_span() {
    let line = |span| AxisLine {
        point: DVec3::ZERO,
        dir: DVec3::X,
        span,
    };
    // Der Überstand steckt schon im Bereich: `display_segment` fügt nichts hinzu.
    let (a, b) = display_segment(&line(Some((-2.0, 12.0))), 50.0);
    assert_near(a, DVec3::new(-2.0, 0.0, 0.0));
    assert_near(b, DVec3::new(12.0, 0.0, 0.0));
    let (a, b) = display_segment(&line(Some((-10.0, 110.0))), 50.0);
    assert_near(a, DVec3::new(-10.0, 0.0, 0.0));
    assert_near(b, DVec3::new(110.0, 0.0, 0.0));
    let (a, b) = display_segment(&line(None), 50.0);
    assert_near(a, DVec3::new(-50.0, 0.0, 0.0));
    assert_near(b, DVec3::new(50.0, 0.0, 0.0));
    // Der Bereich zählt ab dem Punkt der Achse, auch verschoben.
    let shifted = AxisLine {
        point: DVec3::new(0.0, 5.0, 0.0),
        dir: DVec3::Y,
        span: Some((-12.0, 20.0)),
    };
    let (a, b) = display_segment(&shifted, 50.0);
    assert_near(a, DVec3::new(0.0, -7.0, 0.0));
    assert_near(b, DVec3::new(0.0, 25.0, 0.0));
}

/// Achse Ursprung → (0, 10, 0) aus zwei Punkten.
fn y_axis(d: &mut Document) -> FeatureId {
    let (s, pts) = add_sketch(d, &[(0.0, 10.0)]);
    d.add_feature(
        "Achse 1",
        axis(AxisDef::TwoPoints(
            PointRef::Origin,
            PointRef::SketchPoint {
                sketch: s,
                point: pts[0],
            },
        )),
    )
    .unwrap()
}

#[test]
fn plane_at_angle_about_a_construction_axis() {
    let mut d = Document::new();
    let a = y_axis(&mut d);
    let about = |axis| FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle { axis, angle: 90.0 }));
    let p = d
        .add_feature("Ebene1", about(AxisRef::Construction(a)))
        .unwrap();
    let r = d
        .add_feature("Ebene2", about(AxisRef::Standard(StdAxis::Y)))
        .unwrap();
    let (fp, fr) = (d.plane_frame(p).unwrap(), d.plane_frame(r).unwrap());
    assert_near(fp.z, fr.z);
    assert_near(fp.x, fr.x);
    assert_near(fp.origin, fr.origin);
    // Die Ebene hängt von der Achse ab.
    assert_eq!(d.feature(p).unwrap().kind.dependencies(), vec![a]);
    // Fusion-Normale wie bei der Ursprungsachse.
    let tol = Tolerance::default();
    let (np, nr) = (
        planes::fusion_normal(&d, &PlaneBase::Plane(p), &[], &tol).unwrap(),
        planes::fusion_normal(&d, &PlaneBase::Plane(r), &[], &tol).unwrap(),
    );
    assert_near(np, nr);
    d.check_invariants().unwrap();
}

#[test]
fn a_sketch_on_a_plane_about_a_construction_axis_turns_like_its_plane() {
    let mut d = Document::new();
    let a = y_axis(&mut d);
    let p = d
        .add_feature(
            "Ebene1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
                axis: AxisRef::Construction(a),
                angle: 30.0,
            })),
        )
        .unwrap();
    let frame = d.plane_frame(p).unwrap();
    let tol = Tolerance::default();
    let sk = Sketch::new(frame, "Skizze2", tol);
    let s = d
        .add_feature(
            "Skizze2",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnPlane(p),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let n = planes::sketch_turn_normal(&d, s, &frame, &[], &tol);
    assert_near(n, frame.z);
    // Fusion-Normale der Skizze ist die der Ebene, ohne Achsschritt gäbe es hier keinen Zweig.
    let fusion = planes::fusion_normal(&d, &PlaneBase::Plane(p), &[], &tol).unwrap();
    assert!(fusion.dot(frame.z) > 0.999, "{fusion} vs {}", frame.z);
}

#[test]
fn a_missing_axis_is_an_error_for_the_plane() {
    let mut d = Document::new();
    let (s, _) = add_sketch(&mut d, &[(0.0, 10.0)]);
    let p = d
        .add_feature(
            "Ebene1",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
                axis: AxisRef::Construction(s),
                angle: 90.0,
            })),
        )
        .unwrap();
    assert_eq!(
        error_of(&d, p),
        planora_i18n::tr!("feature-axis-not-axis", name = "Skizze1")
    );
}

#[test]
fn pull_direction_from_a_construction_axis() {
    let mut d = Document::new();
    let (s, pts) = add_sketch(&mut d, &[(10.0, 0.0)]);
    let a = d
        .add_feature(
            "Achse 1",
            axis(AxisDef::TwoPoints(
                PointRef::Origin,
                PointRef::SketchPoint {
                    sketch: s,
                    point: pts[0],
                },
            )),
        )
        .unwrap();
    let tol = Tolerance::default();
    let dir = resolve_direction(&d, &DirectionRef::ConstructionAxis(a), &[], &tol).unwrap();
    assert_near(dir, DVec3::X);
    // Kein Achsfeature: die bekannte Meldung.
    let bad = resolve_direction(&d, &DirectionRef::ConstructionAxis(s), &[], &tol);
    assert!(
        matches!(bad, Err(FeatureError::InvalidInput(m)) if m == planora_i18n::tr!("pull-direction-bad"))
    );
}

fn std(p: StandardPlane) -> PlaneBase {
    PlaneBase::Standard(p)
}

#[test]
fn two_planes_directions_match_fusion() {
    use StandardPlane::{XY, XZ, YZ};
    let mut d = Document::new();
    // Fusion-Messung: Richtung = Normale der ersten × Normale der zweiten Ebene (Fusion-Normalen).
    let cases = [
        (XY, XZ, -DVec3::X),
        (XZ, XY, DVec3::X),
        (XY, YZ, DVec3::Y),
        (YZ, XY, -DVec3::Y),
        (XZ, YZ, -DVec3::Z),
        (YZ, XZ, DVec3::Z),
    ];
    for (i, (a, b, want)) in cases.into_iter().enumerate() {
        let id = d
            .add_feature(
                format!("Achse {i}"),
                axis(AxisDef::TwoPlanes(std(a), std(b))),
            )
            .unwrap();
        let l = line_of(&d, id);
        assert_near(l.dir, want);
        assert_near(l.point, DVec3::ZERO);
    }
}

#[test]
fn perpendicular_directions_are_the_outward_normals() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(2.0, 2.0, 2.0), DVec3::ZERO);
    let normals = [
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        -DVec3::Y,
        DVec3::Z,
        -DVec3::Z,
    ];
    for (i, n) in normals.into_iter().enumerate() {
        let face = face_with_normal(solid(&d, q), n);
        let center = DVec3::splat(1.0) + n;
        let a = d
            .add_feature(
                format!("Achse {i}"),
                axis(AxisDef::PerpAtPoint {
                    face: face.clone(),
                    at: center,
                }),
            )
            .unwrap();
        let l = line_of(&d, a);
        assert_near(l.dir, n);
        assert_near(l.point, center);
        // Normal zur Fläche an einem Punkt (ebene Fläche als Bezug): ebenfalls die Außennormale.
        let b = d
            .add_feature(
                format!("Achse b{i}"),
                axis(AxisDef::PerpToFace {
                    plane: PlaneBase::Face(face),
                    point: PointRef::Origin,
                }),
            )
            .unwrap();
        assert_near(line_of(&d, b).dir, n);
    }
    // Grundebenen: XZ zeigt wie die Fusion-Normale nach +Y.
    let c = d
        .add_feature(
            "Achse xz",
            axis(AxisDef::PerpToFace {
                plane: std(StandardPlane::XZ),
                point: PointRef::Origin,
            }),
        )
        .unwrap();
    assert_near(line_of(&d, c).dir, DVec3::Y);
}

/// Zylinder aus einem Kreis auf `plane`, um `height` extrudiert: die Achsrichtung der Mantelfläche.
fn extruded_circle_axis(plane: StandardPlane, height: f64) -> DVec3 {
    let mut d = Document::new();
    let mut sk = Sketch::new(plane.frame(), "Skizze", Tolerance::default());
    let c = sk.add_point(0.0, 0.0).unwrap();
    sk.add_circle(c, 3.0).unwrap();
    let refs = sk.profiles().refs;
    let s = d
        .add_feature(
            "Skizze 1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(plane),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let e = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch: s,
                profiles: ProfileSel::Refs(refs),
                height,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let face = face_of(solid(&d, e), |s| matches!(s, Surface::Cylinder { .. }));
    let a = d
        .add_feature("Achse 1", axis(AxisDef::Revolved(face)))
        .unwrap();
    line_of(&d, a).dir
}

#[test]
fn revolved_axis_direction_follows_the_extrusion_like_fusion() {
    assert_near(extruded_circle_axis(StandardPlane::XY, 2.0), DVec3::Z);
    // Bekannte Abweichung (offene-punkte): Die Zylinderfläche kennt die Extrusionsrichtung nicht,
    // ihr Rahmen-z folgt dem Rahmen der Skizzenebene. Fusion: −2 auf XY → −Z, +2 auf XZ → +Y.
    assert_near(extruded_circle_axis(StandardPlane::XY, -2.0), DVec3::Z);
    assert_near(extruded_circle_axis(StandardPlane::XZ, 2.0), -DVec3::Y);
}

/// Achse aus zwei Grundebenen.
fn plane_axis(d: &mut Document, a: StandardPlane, b: StandardPlane) -> FeatureId {
    d.add_feature("Achse 1", axis(AxisDef::TwoPlanes(std(a), std(b))))
        .unwrap()
}

#[test]
fn plane_at_angle_turns_right_handed_about_the_axis_direction() {
    use StandardPlane::{XY, XZ};
    let c = 3.0_f64.sqrt() / 2.0;
    let mut d = Document::new();
    let minus_x = plane_axis(&mut d, XY, XZ);
    let plus_x = plane_axis(&mut d, XZ, XY);
    let angle = |d: &mut Document, name: &str, a| {
        d.add_feature(
            name,
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Angle {
                axis: AxisRef::Construction(a),
                angle: 30.0,
            })),
        )
        .unwrap()
    };
    let p = angle(&mut d, "Ebene1", minus_x);
    assert_near(d.plane_frame(p).unwrap().z, DVec3::new(0.0, 0.5, c));
    let q = angle(&mut d, "Ebene2", plus_x);
    assert_near(d.plane_frame(q).unwrap().z, DVec3::new(0.0, -0.5, c));
}

fn revolve_about(axis: AxisRef) -> FeatureKind {
    FeatureKind::Revolve {
        sketch: FeatureId(1),
        profiles: ProfileSel::Index(0),
        axis: CurveId::from_index(0),
        options: Some(Box::new(RevolveOptions {
            axis: Some(RevolveAxisRef::Axis(axis)),
            ..Default::default()
        })),
    }
}

#[test]
fn revolve_options_depend_on_the_construction_axis() {
    let k = revolve_about(AxisRef::Construction(FeatureId(7)));
    let deps = k.dependencies();
    assert!(deps.contains(&FeatureId(7)), "{deps:?}");
    // Reihenfolge: Die Achse muss vor der Drehung stehen, sonst lässt sich nicht umordnen.
    let mut d = Document::new();
    let a = plane_axis(&mut d, StandardPlane::XY, StandardPlane::YZ);
    let (s, _) = add_sketch(&mut d, &[(1.0, 1.0)]);
    let r = d
        .add_feature(
            "Rotation 1",
            FeatureKind::Revolve {
                sketch: s,
                profiles: ProfileSel::Index(0),
                axis: CurveId::from_index(0),
                options: Some(Box::new(RevolveOptions {
                    axis: Some(RevolveAxisRef::Axis(AxisRef::Construction(a))),
                    ..Default::default()
                })),
            },
        )
        .ok();
    if let Some(r) = r {
        assert!(d.feature(r).unwrap().kind.dependencies().contains(&a));
        assert!(
            d.delete(a).is_err() || d.feature(r).is_none(),
            "Löschen der Achse darf die Drehung nicht still weiterlaufen lassen"
        );
    }
}

#[test]
fn spun_profile_depends_on_the_construction_axis_and_its_order() {
    let mut d = Document::new();
    let a = plane_axis(&mut d, StandardPlane::XY, StandardPlane::YZ);
    let spec = SpunSpec {
        selection: SpunSelection::Bodies(vec![]),
        axis: SpunAxis::Ref(AxisRef::Construction(a)),
        tolerance: 0.01,
        flip: false,
        project: false,
    };
    let out = CopySource::SpunProfile(spec.clone()).origins();
    assert!(out.contains(&a), "{out:?}");
    // Die Achse steht nach der Ansichtsstelle (hier: 0): verloren.
    let r = spun_profile(
        &DocView::new(&d, 0, Frame::WORLD),
        &spec,
        None,
        &Tolerance::default(),
    );
    assert_eq!(r.err(), Some(SpunError::Lost));
}

/// Klick am Lochrand (Restpunkte M-B11): Das Netz der Ansicht hat Sehnen statt Kreisen, der
/// Klickpunkt liegt darum bis zur Sehnentoleranz im Loch. Er gilt als Punkt auf dem Rand; ein
/// Punkt klar im Loch bleibt daneben.
#[test]
fn perpendicular_at_a_click_on_the_hole_rim_sits_on_the_rim() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(20.0, 20.0, 20.0), DVec3::ZERO);
    let tool = d
        .add_feature(
            "Zylinder1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 40.0,
                origin: DVec3::new(10.0, 10.0, -10.0),
            },
        )
        .unwrap();
    let body = |feature| BodyRef { feature, index: 0 };
    let cut = d
        .add_feature(
            "Schnitt1",
            FeatureKind::Boolean {
                op: planora_kernel::BoolOp::Difference,
                target: body(q),
                tool: body(tool),
            },
        )
        .unwrap();
    let top = face_with_normal(solid(&d, cut), DVec3::Z);
    let at = |x: f64| {
        axis(AxisDef::PerpAtPoint {
            face: top.clone(),
            at: DVec3::new(10.0 + x, 10.0, 20.0),
        })
    };
    let a = d.add_feature("Achse 1", at(4.96)).unwrap();
    let l = line_of(&d, a);
    assert_near(l.point, DVec3::new(15.0, 10.0, 20.0));
    assert_near(l.dir, DVec3::Z);
    // Neben dem Rand auf der Fläche bleibt der Punkt, wo er ist.
    let b = d.add_feature("Achse 2", at(5.04)).unwrap();
    assert_near(line_of(&d, b).point, DVec3::new(15.04, 10.0, 20.0));
    for x in [4.9, 0.0] {
        let c = d.add_feature("Achse 3", at(x)).unwrap();
        assert_eq!(
            error_of(&d, c),
            planora_i18n::tr!("feature-axis-point-off-face"),
            "{x}"
        );
    }
}
