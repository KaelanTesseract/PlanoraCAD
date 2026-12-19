//! Konstruktionsebenen (Skizzen 6, Task 5): je Art ein Frame-Test, Folgen bei geänderten Körpern,
//! Formeln und Löschen samt Abhängigen.

use planora_feature::planes::{AxisRef, PlaneBase, PlaneDef, PlaneFeature, PointRef, StdAxis};
use planora_feature::*;
use planora_kernel::{Solid, Surface};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

const EPS: f64 = 1e-9;

fn plane(def: PlaneDef) -> FeatureKind {
    FeatureKind::Plane(PlaneFeature::new(def))
}

fn add_box(d: &mut Document, size: DVec3) -> FeatureId {
    d.add_feature(
        "Quader1",
        FeatureKind::Box {
            size,
            origin: DVec3::ZERO,
        },
    )
    .unwrap()
}

fn solid(d: &Document, f: FeatureId) -> &Solid {
    d.body(BodyRef {
        feature: f,
        index: 0,
    })
    .unwrap()
}

/// Ebene Fläche mit der äußeren Normale `n`.
fn face_with_normal(s: &Solid, n: DVec3) -> FaceRef {
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(f, _)| planora_sketch::plane_of_face(s, *f).is_some_and(|fr| fr.z.dot(n) > 0.999))
        .expect("Fläche fehlt");
    FaceRef::from_face(s, id, &tol).unwrap()
}

/// Gerade Kante zwischen den Punkten `p` und `q` (Reihenfolge beliebig) und ob `p` ihr Ende ist.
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

fn frame_of(d: &Document, id: FeatureId) -> Frame {
    let f = d.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    d.plane_frame(id).expect("kein Frame")
}

fn assert_near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-9, "{a} ≠ {b}");
}

#[test]
fn offset_from_xy_is_parallel_at_distance() {
    let mut d = Document::new();
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 12.5,
                to: None,
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    assert!((f.origin.z - 12.5).abs() < EPS);
    assert_near(f.z, DVec3::Z);
    assert!(d.visible_bodies().is_empty(), "eine Ebene ist kein Körper");
    assert_eq!(d.feature(p).unwrap().kind.label(), "Ebene");
    d.check_invariants().unwrap();
}

#[test]
fn offset_follows_face_when_box_grows() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(10.0, 20.0, 30.0));
    let top = face_with_normal(solid(&d, q), DVec3::Z);
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Face(top),
                distance: 5.0,
                to: None,
            }),
        )
        .unwrap();
    assert!((frame_of(&d, p).origin.z - 35.0).abs() < EPS);
    d.update(q, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = 40.0;
        }
    })
    .unwrap();
    let f = frame_of(&d, p);
    assert!((f.origin.z - 45.0).abs() < EPS, "{}", f.origin);
    assert_near(f.z, DVec3::Z);
    // Ohne den Quader ist die Ebene übersprungen und liefert keinen Frame.
    d.set_suppressed(q, true).unwrap();
    assert!(matches!(
        d.feature(p).unwrap().status,
        FeatureStatus::Skipped(_)
    ));
    assert_eq!(d.plane_frame(p), None);
    d.check_invariants().unwrap();
}

#[test]
fn angle_about_x_axis_45() {
    let mut d = Document::new();
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Angle {
                axis: AxisRef::Standard(StdAxis::X),
                angle: 45.0,
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    let c = std::f64::consts::FRAC_1_SQRT_2;
    assert_near(f.z, DVec3::new(0.0, -c, c));
    assert_near(f.x, DVec3::X);
    assert_near(f.origin, DVec3::ZERO);
    assert!(f.is_orthonormal(1e-12));
}

#[test]
fn angle_about_box_edge_uses_adjacent_face() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(10.0, 20.0, 30.0));
    // Obere Kante entlang X bei y = 0, z = 30.
    let (edge, _) = edge_between(
        solid(&d, q),
        DVec3::new(0.0, 0.0, 30.0),
        DVec3::new(10.0, 0.0, 30.0),
    );
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Angle {
                axis: AxisRef::Edge(edge),
                angle: 0.0,
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    // Bei 0° liegt die Ebene in einer der angrenzenden Flächen (Deckel oder Vorderseite).
    assert!(f.z.dot(DVec3::Z).abs() > 0.999 || f.z.dot(DVec3::Y).abs() > 0.999);
    assert!(f.x.dot(DVec3::X).abs() > 0.999);
    assert!((f.origin.z - 30.0).abs() < EPS && f.origin.y.abs() < EPS);
}

#[test]
fn angle_about_sketch_line_uses_sketch_plane() {
    let mut d = Document::new();
    let tol = Tolerance::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", tol);
    let a = sk.add_point(0.0, 5.0).unwrap();
    let b = sk.add_point(10.0, 5.0).unwrap();
    let line = sk.add_line(a, b).unwrap();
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
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Angle {
                axis: AxisRef::SketchLine {
                    sketch: s,
                    curve: line,
                },
                angle: 90.0,
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    // Skizzenebene XY um 90° um die Linie (Richtung +X) gedreht: Normale −Y.
    assert_near(f.z, -DVec3::Y);
    assert!((f.origin.y - 5.0).abs() < EPS);
}

#[test]
fn mid_of_two_box_faces() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(10.0, 20.0, 30.0));
    let s = solid(&d, q);
    let (left, right) = (
        face_with_normal(s, -DVec3::X),
        face_with_normal(s, DVec3::X),
    );
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Mid {
                a: PlaneBase::Face(left),
                b: PlaneBase::Face(right),
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    assert!((f.origin.x - 5.0).abs() < EPS, "{}", f.origin);
    assert_near(f.z, -DVec3::X);
}

#[test]
fn mid_of_non_parallel_is_bisector() {
    let mut d = Document::new();
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Mid {
                a: PlaneBase::Standard(StandardPlane::XY),
                b: PlaneBase::Standard(StandardPlane::YZ),
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    let c = std::f64::consts::FRAC_1_SQRT_2;
    assert_near(f.z, DVec3::new(-c, 0.0, c));
    assert!(
        f.x.dot(DVec3::Y).abs() > 1.0 - EPS,
        "Schnittgerade = Y-Achse"
    );
    assert!(f.origin.x.abs() < EPS && f.origin.z.abs() < EPS);
    assert!(f.is_orthonormal(1e-12));
}

#[test]
fn mid_of_the_same_plane_is_an_error() {
    let mut d = Document::new();
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Mid {
                a: PlaneBase::Standard(StandardPlane::XY),
                b: PlaneBase::Standard(StandardPlane::XY),
            }),
        )
        .unwrap();
    match &d.feature(p).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains("fallen zusammen"), "{m}"),
        s => panic!("{s:?}"),
    }
    assert_eq!(d.plane_frame(p), None);
}

#[test]
fn three_points_from_box_corners() {
    let mut d = Document::new();
    let q = add_box(&mut d, DVec3::new(10.0, 20.0, 30.0));
    let s = solid(&d, q);
    let (o, px, py) = (
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(0.0, 20.0, 0.0),
    );
    let (ex, o_is_end) = edge_between(s, o, px);
    let (ey, o_is_end_y) = edge_between(s, o, py);
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::ThreePoints([
                PointRef::EdgeEnd {
                    edge: ex.clone(),
                    end: o_is_end,
                },
                PointRef::EdgeEnd {
                    edge: ex,
                    end: !o_is_end,
                },
                PointRef::EdgeEnd {
                    edge: ey,
                    end: !o_is_end_y,
                },
            ])),
        )
        .unwrap();
    let f = frame_of(&d, p);
    assert_near(f.origin, o);
    assert_near(f.x, DVec3::X);
    assert_near(f.z, DVec3::Z);
}

#[test]
fn collinear_points_error() {
    let mut d = Document::new();
    let tol = Tolerance::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", tol);
    let a = sk.add_point(5.0, 0.0).unwrap();
    let b = sk.add_point(10.0, 0.0).unwrap();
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
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::ThreePoints([
                PointRef::Origin,
                PointRef::SketchPoint {
                    sketch: s,
                    point: a,
                },
                PointRef::SketchPoint {
                    sketch: s,
                    point: b,
                },
            ])),
        )
        .unwrap();
    match &d.feature(p).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains("auf einer Geraden"), "{m}"),
        st => panic!("{st:?}"),
    }
    assert_eq!(d.plane_frame(p), None);
}

#[test]
fn tangent_to_cylinder_at_90() {
    let mut d = Document::new();
    let c = d
        .add_feature(
            "Zylinder1",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 10.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let s = solid(&d, c);
    let tol = Tolerance::default();
    let (id, _) = s
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, Surface::Cylinder { .. }))
        .unwrap();
    let face = FaceRef::from_face(s, id, &tol).unwrap();
    let top = face_with_normal(s, DVec3::Z);
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Tangent {
                face,
                base: PlaneBase::Standard(StandardPlane::XZ),
                angle: 90.0,
            }),
        )
        .unwrap();
    let f = frame_of(&d, p);
    // Normale von XZ ist −Y; um 90° um Z gedreht: +X. Berührpunkt bei x = 5.
    assert_near(f.z, DVec3::X);
    assert!((f.origin.x - 5.0).abs() < EPS && f.origin.y.abs() < EPS);
    assert!(f.x.dot(DVec3::Z).abs() > 1.0 - EPS, "x entlang der Achse");

    // Eine ebene Fläche ist keine gültige Tangentialfläche.
    let bad = d
        .add_feature(
            "Ebene2",
            plane(PlaneDef::Tangent {
                face: top,
                base: PlaneBase::Standard(StandardPlane::XZ),
                angle: 0.0,
            }),
        )
        .unwrap();
    match &d.feature(bad).unwrap().status {
        FeatureStatus::Error(m) => assert!(m.contains("Zylinder"), "{m}"),
        st => panic!("{st:?}"),
    }
}

#[test]
fn formula_drives_offset() {
    let mut d = Document::new();
    d.add_parameter("a", "7", ParamUnit::Length, "").unwrap();
    let def = plane(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 1.0,
        to: None,
    });
    assert_eq!(field_keys(&def), vec![FieldKey::Abstand]);
    let p = d
        .add_feature_with_formulas(
            "Ebene1",
            def,
            [(FieldKey::Abstand, "a*2".to_string())]
                .into_iter()
                .collect(),
        )
        .unwrap();
    assert!((frame_of(&d, p).origin.z - 14.0).abs() < EPS);
    // Negative Abstände sind erlaubt (Ebene auf der anderen Seite).
    d.add_parameter("b", "-3", ParamUnit::Length, "").unwrap();
    d.update_with_formulas(
        p,
        |_| {},
        [(FieldKey::Abstand, "b".to_string())].into_iter().collect(),
    )
    .unwrap();
    assert!((frame_of(&d, p).origin.z + 3.0).abs() < EPS);
    // Winkel als Formelfeld der Ebene unter Winkel.
    let angle = plane(PlaneDef::Angle {
        axis: AxisRef::Standard(StdAxis::Z),
        angle: 0.0,
    });
    assert_eq!(field_keys(&angle), vec![FieldKey::Winkel]);
    assert_eq!(field_value(&angle, FieldKey::Winkel), Some(0.0));
}

/// Review Focus 4: Löschen nimmt Abhängige mit. Skizzen auf Ebenen (`OnPlane`) prüft
/// `redefine.rs` (`deleting_plane_with_sketch_and_extrusion`); hier hängen eine zweite Ebene und eine Mittelebene an der ersten, und eine Ebene
/// durch Skizzenpunkte hängt an der Skizze.
#[test]
fn deleting_plane_lists_dependents() {
    let mut d = Document::new();
    let p1 = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 10.0,
                to: None,
            }),
        )
        .unwrap();
    let p2 = d
        .add_feature(
            "Ebene2",
            plane(PlaneDef::Offset {
                base: PlaneBase::Plane(p1),
                distance: 5.0,
                to: None,
            }),
        )
        .unwrap();
    assert!((frame_of(&d, p2).origin.z - 15.0).abs() < EPS);
    let p3 = d
        .add_feature(
            "Ebene3",
            plane(PlaneDef::Mid {
                a: PlaneBase::Plane(p2),
                b: PlaneBase::Standard(StandardPlane::XY),
            }),
        )
        .unwrap();
    assert!((frame_of(&d, p3).origin.z - 7.5).abs() < EPS);
    assert_eq!(
        d.delete(p1),
        Err(FeatureError::HasDependents(vec![p2.0, p3.0]))
    );
    assert_eq!(d.features().len(), 3, "nichts gelöscht");
    assert_eq!(d.delete_with_dependents(p1).unwrap(), vec![p1, p2, p3]);
    assert!(d.features().is_empty());
    d.check_invariants().unwrap();

    // Skizze → Ebene durch Skizzenpunkte → Löschen der Skizze nennt die Ebene.
    let tol = Tolerance::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", tol);
    let a = sk.add_point(5.0, 0.0).unwrap();
    let b = sk.add_point(0.0, 5.0).unwrap();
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
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::ThreePoints([
                PointRef::Origin,
                PointRef::SketchPoint {
                    sketch: s,
                    point: a,
                },
                PointRef::SketchPoint {
                    sketch: s,
                    point: b,
                },
            ])),
        )
        .unwrap();
    assert_near(frame_of(&d, p).z, DVec3::Z);
    assert_eq!(d.delete(s), Err(FeatureError::HasDependents(vec![p.0])));
    assert_eq!(d.delete_with_dependents(s).unwrap(), vec![s, p]);
    d.check_invariants().unwrap();
}

#[test]
fn a_plane_never_becomes_a_body_tip() {
    let mut d = Document::new();
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 1.0,
                to: None,
            }),
        )
        .unwrap();
    assert!(!d.body_tips().contains(&p));
}

// --- Fusion-Skizzennormalen (TP 5c, Task 1): Messwerte der Fusion-API, n = xDirection × yDirection.

fn fusion_n(d: &Document, base: PlaneBase) -> DVec3 {
    planes::fusion_normal(d, &base, &[], &Tolerance::default()).expect("Fusion-Normale")
}

/// Skizze auf `on` mit einer Linie (0,5)–(10,5) in Skizzenkoordinaten; liefert Skizze und Linie.
fn line_sketch(d: &mut Document, on: StandardPlane) -> (FeatureId, planora_sketch::CurveId) {
    let mut sk = Sketch::new(on.frame(), "S", Tolerance::default());
    let a = sk.add_point(0.0, 5.0).unwrap();
    let b = sk.add_point(10.0, 5.0).unwrap();
    let line = sk.add_line(a, b).unwrap();
    let s = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(on),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (s, line)
}

fn angle_plane_about(d: &mut Document, axis: AxisRef, angle: f64) -> FeatureId {
    d.add_feature("Ebene1", plane(PlaneDef::Angle { axis, angle }))
        .unwrap()
}

#[test]
fn fusion_normal_of_the_standard_planes() {
    let d = Document::new();
    assert_near(
        fusion_n(&d, PlaneBase::Standard(StandardPlane::XY)),
        DVec3::Z,
    );
    assert_near(
        fusion_n(&d, PlaneBase::Standard(StandardPlane::XZ)),
        DVec3::Y,
    );
    assert_near(
        fusion_n(&d, PlaneBase::Standard(StandardPlane::YZ)),
        DVec3::X,
    );
}

#[test]
fn fusion_normal_of_offset_planes_is_the_base_normal() {
    let mut d = Document::new();
    for (p, want) in [
        (StandardPlane::XY, DVec3::Z),
        (StandardPlane::XZ, DVec3::Y),
        (StandardPlane::YZ, DVec3::X),
    ] {
        let id = d
            .add_feature(
                "Ebene1",
                plane(PlaneDef::Offset {
                    base: PlaneBase::Standard(p),
                    distance: 10.0,
                    to: None,
                }),
            )
            .unwrap();
        assert_near(fusion_n(&d, PlaneBase::Plane(id)), want);
    }
}

#[test]
fn fusion_normal_of_angle_planes() {
    let (s30, c) = (0.5, 3.0_f64.sqrt() / 2.0);
    let mut d = Document::new();
    // 30° um X ab XZ (Skizzenlinie entlang X in einer Skizze auf XZ).
    let (sx, lx) = line_sketch(&mut d, StandardPlane::XZ);
    let p = angle_plane_about(
        &mut d,
        AxisRef::SketchLine {
            sketch: sx,
            curve: lx,
        },
        30.0,
    );
    assert_near(fusion_n(&d, PlaneBase::Plane(p)), DVec3::new(0.0, c, s30));
    // 30° um Z (Bezug XZ).
    let p = angle_plane_about(&mut d, AxisRef::Standard(StdAxis::Z), 30.0);
    assert_near(fusion_n(&d, PlaneBase::Plane(p)), DVec3::new(-s30, c, 0.0));
    // 30° um X (Bezug XY).
    let p = angle_plane_about(&mut d, AxisRef::Standard(StdAxis::X), 30.0);
    assert_near(fusion_n(&d, PlaneBase::Plane(p)), DVec3::new(0.0, -s30, c));
    // 30° um Y ab YZ (Skizzenlinie entlang Welt-Y in einer Skizze auf YZ).
    let (sy, ly) = line_sketch(&mut d, StandardPlane::YZ);
    let p = angle_plane_about(
        &mut d,
        AxisRef::SketchLine {
            sketch: sy,
            curve: ly,
        },
        30.0,
    );
    assert_near(fusion_n(&d, PlaneBase::Plane(p)), DVec3::new(c, 0.0, -s30));
}

#[test]
fn fusion_normal_of_a_midplane_is_the_first_normal() {
    let mut d = Document::new();
    let off = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XZ),
                distance: 20.0,
                to: None,
            }),
        )
        .unwrap();
    let mid = d
        .add_feature(
            "Ebene2",
            plane(PlaneDef::Mid {
                a: PlaneBase::Standard(StandardPlane::XZ),
                b: PlaneBase::Plane(off),
            }),
        )
        .unwrap();
    assert_near(fusion_n(&d, PlaneBase::Plane(mid)), DVec3::Y);
}

#[test]
fn fusion_normal_of_three_points() {
    let mut d = Document::new();
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "S", Tolerance::default());
    let p1 = sk.add_point(0.0, 0.0).unwrap();
    let p2 = sk.add_point(10.0, 0.0).unwrap();
    let p3 = sk.add_point(0.0, 10.0).unwrap();
    let s = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XZ),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let at = |point| PointRef::SketchPoint { sketch: s, point };
    // (0,0,0), (10,0,0), (0,0,10)
    let id = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::ThreePoints([at(p1), at(p2), at(p3)])),
        )
        .unwrap();
    assert_near(fusion_n(&d, PlaneBase::Plane(id)), -DVec3::Y);
}

#[test]
fn fusion_normal_of_intersecting_midplanes_matches_the_fusion_measurements() {
    // Gemessen in Fusion (n = xDirection × yDirection); Mittelebene (a, b) = normalize(n_a − n_b)
    // mit den Fusion-Normalen der Grundebenen (XY z, XZ y, YZ x), nicht mit unseren Rahmen.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let cases = [
        (StandardPlane::XZ, StandardPlane::XY, DVec3::new(0.0, s, -s)),
        (StandardPlane::XY, StandardPlane::XZ, DVec3::new(0.0, -s, s)),
        (StandardPlane::XY, StandardPlane::YZ, DVec3::new(-s, 0.0, s)),
        (StandardPlane::YZ, StandardPlane::XZ, DVec3::new(s, -s, 0.0)),
    ];
    for (a, b, want) in cases {
        let mut d = Document::new();
        let id = d
            .add_feature(
                "Ebene1",
                plane(PlaneDef::Mid {
                    a: PlaneBase::Standard(a),
                    b: PlaneBase::Standard(b),
                }),
            )
            .unwrap();
        assert_near(fusion_n(&d, PlaneBase::Plane(id)), want);
    }
}

#[test]
fn sketch_on_a_box_face_has_the_outer_normal_on_all_six_faces() {
    let mut d = Document::new();
    let cube = add_box(&mut d, DVec3::new(10.0, 20.0, 30.0));
    for n in [
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        -DVec3::Y,
        DVec3::Z,
        -DVec3::Z,
    ] {
        let face = face_with_normal(solid(&d, cube), n);
        let sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
        let s = d
            .add_feature(
                "Skizze1",
                FeatureKind::Sketch(SketchFeature {
                    sketch: sk,
                    plane: SketchPlane::OnFace(face.clone()),
                    copies: vec![],
                    formulas: Default::default(),
                    text_formulas: Default::default(),
                }),
            )
            .unwrap();
        assert_near(d.sketch_of(s).unwrap().frame().z, n);
        let solids = [solid(&d, cube)];
        let got = planes::fusion_normal(&d, &PlaneBase::Face(face), &solids, &Tolerance::default())
            .unwrap();
        assert_near(got, n);
    }
}

/// Drehnormale einer Skizze auf der Ebene `base`; liefert sie samt Skizzenrahmen und Fusion-Normale.
fn turn_of(d: &mut Document, base: SketchPlane) -> (DVec3, DVec3, DVec3) {
    let sk = Sketch::new(Frame::WORLD, "S", Tolerance::default());
    let s = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: base.clone(),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let frame = *d.sketch_of(s).unwrap().frame();
    let tol = Tolerance::default();
    let turn = planes::sketch_turn_normal(d, s, &frame, &[], &tol);
    let fusion = match base {
        SketchPlane::Standard(p) => PlaneBase::Standard(p),
        SketchPlane::OnPlane(id) => PlaneBase::Plane(id),
        SketchPlane::OnFace(_) => unreachable!(),
    };
    let fusion = planes::fusion_normal(d, &fusion, &[], &tol).unwrap();
    (turn, frame.z, fusion)
}

#[test]
fn turn_normal_is_always_parallel_to_the_sketch_frame() {
    let mut d = Document::new();
    let (sx, lx) = line_sketch(&mut d, StandardPlane::XZ);
    let mut planes_list: Vec<(FeatureId, bool)> = Vec::new();
    let mut add = |d: &mut Document, def: PlaneDef, matches: bool| {
        let id = d.add_feature("Ebene", plane(def)).unwrap();
        planes_list.push((id, matches));
    };
    add(
        &mut d,
        PlaneDef::Offset {
            base: PlaneBase::Standard(StandardPlane::XZ),
            distance: 10.0,
            to: None,
        },
        true,
    );
    for axis in [AxisRef::Standard(StdAxis::X), AxisRef::Standard(StdAxis::Z)] {
        add(&mut d, PlaneDef::Angle { axis, angle: 30.0 }, true);
    }
    add(
        &mut d,
        PlaneDef::Angle {
            axis: AxisRef::SketchLine {
                sketch: sx,
                curve: lx,
            },
            angle: 30.0,
        },
        true,
    );
    // Mittelebenen: Die drei mit XZ legt `mid_frame` auf die andere Winkelhalbierende als Fusion.
    use StandardPlane::{XY, XZ, YZ};
    for (a, b, matches) in [
        (XZ, XY, false),
        (XY, XZ, false),
        (XY, YZ, true),
        (YZ, XZ, false),
    ] {
        add(
            &mut d,
            PlaneDef::Mid {
                a: PlaneBase::Standard(a),
                b: PlaneBase::Standard(b),
            },
            matches,
        );
    }
    for (id, matches) in planes_list {
        let (turn, z, fusion) = turn_of(&mut d, SketchPlane::OnPlane(id));
        assert!(
            (turn.dot(z).abs() - 1.0).abs() < 1e-9,
            "{turn} nicht parallel zu {z}"
        );
        if matches {
            assert_near(turn, fusion);
        }
    }
    for p in [XY, XZ, YZ] {
        let (turn, z, fusion) = turn_of(&mut d, SketchPlane::Standard(p));
        assert!((turn.dot(z).abs() - 1.0).abs() < 1e-9);
        assert_near(turn, fusion);
    }
}

fn sketch_with_point(
    d: &mut Document,
    x: f64,
    y: f64,
    z: f64,
) -> (FeatureId, planora_sketch::PointId) {
    let tol = Tolerance::default();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze1", tol);
    let a = sk.add_point(x, y).unwrap();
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
    let _ = z;
    (s, a)
}

#[test]
fn offset_applies_after_method() {
    let mut d = Document::new();
    let def = PlaneDef::Angle {
        axis: AxisRef::Standard(StdAxis::X),
        angle: 30.0,
    };
    let p0 = d.add_feature("Ebene1", plane(def.clone())).unwrap();
    let f0 = frame_of(&d, p0);
    let mut pf = PlaneFeature::new(def);
    pf.offset = 5.0;
    let p1 = d.add_feature("Ebene2", FeatureKind::Plane(pf)).unwrap();
    let f1 = frame_of(&d, p1);
    assert_near(f1.origin, f0.origin + f0.z * 5.0);
    assert_near(f1.z, f0.z);
}

#[test]
fn offset_plane_to_object_passes_through_point() {
    let mut d = Document::new();
    // Skizze auf einer Ebene bei z = 12, Punkt bei (3, 4) -> (3, 4, 12).
    let off = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 12.0,
                to: None,
            }),
        )
        .unwrap();
    let tol = Tolerance::default();
    let mut sk = Sketch::new(frame_of(&d, off), "Skizze1", tol);
    let a = sk.add_point(3.0, 4.0).unwrap();
    let s = d
        .add_feature(
            "Skizze1",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnPlane(off),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let to = Some(PointRef::SketchPoint {
        sketch: s,
        point: a,
    });
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 99.0,
        to,
    };
    let p = d.add_feature("Ebene2", plane(def.clone())).unwrap();
    let f = frame_of(&d, p);
    assert!((f.origin.z - 12.0).abs() < EPS, "{}", f.origin);
    assert_near(f.z, DVec3::Z);
    let mut pf = PlaneFeature::new(def);
    pf.offset = 2.0;
    let q = d.add_feature("Ebene3", FeatureKind::Plane(pf)).unwrap();
    assert!((frame_of(&d, q).origin.z - 14.0).abs() < EPS);
}

#[test]
fn offset_plane_to_object_lost_point_is_error() {
    let mut d = Document::new();
    let (s, a) = sketch_with_point(&mut d, 3.0, 4.0, 0.0);
    let p = d
        .add_feature(
            "Ebene1",
            plane(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XY),
                distance: 0.0,
                to: Some(PointRef::SketchPoint {
                    sketch: s,
                    point: a,
                }),
            }),
        )
        .unwrap();
    // Eine Skizze verwendet die Ebene; sie wird übersprungen, wenn die Ebene ausfällt.
    let dep = d
        .add_feature(
            "Skizze2",
            FeatureKind::Sketch(SketchFeature {
                sketch: Sketch::new(Frame::WORLD, "Skizze2", Tolerance::default()),
                plane: SketchPlane::OnPlane(p),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(d.feature(p).unwrap().status, FeatureStatus::Ok);
    // Der Punkt geht verloren: die Skizze wird durch eine leere ersetzt.
    d.update(s, |k| {
        if let FeatureKind::Sketch(sf) = k {
            sf.sketch = Sketch::new(Frame::WORLD, "Skizze1", Tolerance::default());
        }
    })
    .unwrap();
    assert!(matches!(
        d.feature(p).unwrap().status,
        FeatureStatus::Error(_)
    ));
    assert!(matches!(
        d.feature(dep).unwrap().status,
        FeatureStatus::Skipped(_)
    ));
    assert_eq!(d.plane_frame(p), None);
}

#[test]
fn to_object_counts_as_dependency() {
    let mut d = Document::new();
    let (s, a) = sketch_with_point(&mut d, 3.0, 4.0, 0.0);
    let pf = PlaneFeature::new(PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 0.0,
        to: Some(PointRef::SketchPoint {
            sketch: s,
            point: a,
        }),
    });
    assert!(pf.dependencies().contains(&s));
}
