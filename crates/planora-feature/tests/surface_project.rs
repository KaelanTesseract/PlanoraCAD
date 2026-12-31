//! Skizzen 10, Task 17: Rechnung „Auf Fläche projizieren“ (Spec 6). Kurven, Kanten und Ecken
//! werden auf Körperflächen oder Konstruktionsebenen geworfen, nach dem nächsten Punkt oder
//! entlang eines Vektors; das Ergebnis steht in Skizzenkoordinaten.

use planora_feature::surface_project::ProjectError;
use planora_feature::*;
use planora_kernel::{BoolOp, Solid, SurfaceKind};
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::helpers::Included;
use planora_sketch::model::{CurveId, Sketch};
use std::time::Duration;

fn tol() -> Tolerance {
    Tolerance {
        linear: 1e-4,
        ..Tolerance::default()
    }
}

fn body(d: &Document, feature: FeatureId) -> Solid {
    d.body(BodyRef { feature, index: 0 }).unwrap().clone()
}

/// Skizze auf XY mit einer Linie von `a` nach `b`.
fn line_sketch(d: &mut Document, a: (f64, f64), b: (f64, f64)) -> (FeatureId, CurveId) {
    let mut sk = Sketch::new(Frame::WORLD, "Quelle", Tolerance::default());
    let p = sk.add_point(a.0, a.1).unwrap();
    let q = sk.add_point(b.0, b.1).unwrap();
    let c = sk.add_line(p, q).unwrap();
    (add_sketch(d, sk), c)
}

fn add_sketch(d: &mut Document, sk: Sketch) -> FeatureId {
    d.add_feature(
        "Quelle",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(StandardPlane::XY),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

/// Alle Flächen der Art `kind` des Körpers als Ziele.
fn faces_of(solid: &Solid, kind: SurfaceKind) -> Vec<FaceTarget> {
    solid
        .faces
        .iter()
        .filter(|(_, f)| f.surface.kind() == kind)
        .map(|(id, _)| {
            FaceTarget::Face(FaceRef::from_face(solid, id, &Tolerance::default()).unwrap())
        })
        .collect()
}

fn run(d: &Document, spec: &SurfaceProjection) -> Result<Vec<Included>, ProjectError> {
    project_to_surface(
        &DocView::new(d, d.features().len(), Frame::WORLD),
        spec,
        &tol(),
        SURFACE_PROJECT_BUDGET,
    )
}

/// Punkte entlang eines Ergebnisstücks (Spline oder Linie).
fn samples(g: &Included) -> Vec<DVec3> {
    match g {
        Included::Spline { curve } => {
            let (a, b) = curve.domain();
            (0..=200)
                .map(|i| curve.point(a + (b - a) * i as f64 / 200.0))
                .collect()
        }
        Included::Line(a, b) => (0..=20).map(|i| a.lerp(*b, i as f64 / 20.0)).collect(),
        Included::Point(p) => vec![*p],
        g => panic!("unerwartet: {g:?}"),
    }
}

fn ends(g: &Included) -> (DVec3, DVec3) {
    let s = samples(g);
    (s[0], s[s.len() - 1])
}

#[test]
fn line_closest_onto_cylinder_follows_radius() {
    let mut d = Document::new();
    let cyl = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(0.0, 0.0, -10.0),
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (-3.0, 8.0), (3.0, 8.0));
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        faces: faces_of(&body(&d, cyl), SurfaceKind::Cylinder),
        kind: ProjectType::ClosestPoint,
        exact: false,
    };
    let got = run(&d, &spec).unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(matches!(got[0], Included::Spline { .. }), "{got:?}");
    for p in samples(&got[0]) {
        let r = (p.x * p.x + p.y * p.y).sqrt();
        assert!((r - 5.0).abs() <= tol().linear, "Radius {r} bei {p:?}");
        assert!(p.z.abs() <= tol().linear, "Höhe {p:?}");
    }
    let (a, b) = ends(&got[0]);
    let want = |x: f64| DVec3::new(x, 8.0, 0.0).normalize() * 5.0;
    assert!(a.distance(want(-3.0)) < 1e-6, "{a:?}");
    assert!(b.distance(want(3.0)) < 1e-6, "{b:?}");
}

#[test]
fn along_vector_onto_sphere() {
    let mut d = Document::new();
    let sph = d
        .add_feature(
            "Kugel",
            FeatureKind::Sphere {
                radius: 10.0,
                origin: DVec3::new(0.0, 0.0, -3.0),
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Quelle", Tolerance::default());
    let m = sk.add_point(0.0, 0.0).unwrap();
    let circle = sk.add_circle(m, 5.0).unwrap();
    let s = add_sketch(&mut d, sk);
    let solid = body(&d, sph);
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: circle,
        }],
        faces: faces_of(&solid, SurfaceKind::Sphere),
        kind: ProjectType::AlongVector(DVec3::Z),
        exact: false,
    };
    let got = run(&d, &spec).unwrap();
    assert!(!got.is_empty());
    let h = -3.0 + 75f64.sqrt();
    for g in &got {
        for p in samples(g) {
            let r = (p.x * p.x + p.y * p.y).sqrt();
            assert!((r - 5.0).abs() <= tol().linear, "Radius {r} bei {p:?}");
            assert!((p.z - h).abs() <= tol().linear, "Höhe {p:?}");
        }
    }
    // Der ganze Kreis trifft die obere Kugelhälfte: ein geschlossenes Stück.
    assert_eq!(got.len(), 1, "{got:?}");
    let (a, b) = ends(&got[0]);
    assert!(a.distance(b) < 1e-6, "geschlossen: {a:?} {b:?}");
}

#[test]
fn plane_target_along_normal_is_exact_line() {
    let mut d = Document::new();
    let (s, c) = line_sketch(&mut d, (2.0, 1.0), (10.0, 5.0));
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::YZ))],
        kind: ProjectType::AlongVector(DVec3::X),
        exact: false,
    };
    let got = run(&d, &spec).unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    let Included::Line(a, b) = got[0] else {
        panic!("keine Linie: {got:?}");
    };
    assert!(a.distance(DVec3::new(0.0, 1.0, 0.0)) < 1e-12, "{a:?}");
    assert!(b.distance(DVec3::new(0.0, 5.0, 0.0)) < 1e-12, "{b:?}");
}

#[test]
fn face_with_hole_splits_curve() {
    let mut d = Document::new();
    let bx = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(20.0, 20.0, 5.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let cyl = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 3.0,
                height: 9.0,
                origin: DVec3::new(10.0, 10.0, -2.0),
            },
        )
        .unwrap();
    let cut = d
        .add_feature(
            "Loch",
            FeatureKind::Boolean {
                target: BodyRef {
                    feature: bx,
                    index: 0,
                },
                tool: BodyRef {
                    feature: cyl,
                    index: 0,
                },
                op: BoolOp::Difference,
            },
        )
        .unwrap();
    let solid = body(&d, cut);
    let (top, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(&solid, *f)
                .is_some_and(|fr| fr.z.z > 0.5 && (fr.origin.z - 5.0).abs() < 1e-9)
        })
        .unwrap();
    let top = FaceRef::from_face(&solid, top, &Tolerance::default()).unwrap();
    let (s, c) = line_sketch(&mut d, (1.0, 10.0), (19.0, 10.0));
    for kind in [
        ProjectType::ClosestPoint,
        ProjectType::AlongVector(DVec3::Z),
    ] {
        let spec = SurfaceProjection {
            sources: vec![CurveSource::SketchCurve {
                sketch: s,
                curve: c,
            }],
            faces: vec![FaceTarget::Face(top.clone())],
            kind,
            exact: false,
        };
        let got = run(&d, &spec).unwrap();
        assert_eq!(got.len(), 2, "{got:?}");
        let (a0, a1) = ends(&got[0]);
        let (b0, b1) = ends(&got[1]);
        assert!(a0.distance(DVec3::new(1.0, 10.0, 5.0)) < 1e-6, "{a0:?}");
        assert!(a1.distance(DVec3::new(7.0, 10.0, 5.0)) < 1e-3, "{a1:?}");
        assert!(b0.distance(DVec3::new(13.0, 10.0, 5.0)) < 1e-3, "{b0:?}");
        assert!(b1.distance(DVec3::new(19.0, 10.0, 5.0)) < 1e-6, "{b1:?}");
        for p in samples(&got[0]).into_iter().chain(samples(&got[1])) {
            assert!((p.z - 5.0).abs() <= tol().linear, "{p:?}");
            assert!((p.y - 10.0).abs() <= tol().linear, "{p:?}");
        }
    }
}

#[test]
fn curve_missing_face_is_nohit() {
    let mut d = Document::new();
    let cyl = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (20.0, 0.0), (30.0, 0.0));
    let solid = body(&d, cyl);
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        faces: faces_of(&solid, SurfaceKind::Cylinder)
            .into_iter()
            .chain(faces_of(&solid, SurfaceKind::Plane))
            .collect(),
        kind: ProjectType::AlongVector(DVec3::Z),
        exact: false,
    };
    assert_eq!(run(&d, &spec), Err(ProjectError::NoHit));
}

#[test]
fn budget_exceeded_is_tooslow_and_returns_nothing() {
    let mut d = Document::new();
    let sph = d
        .add_feature(
            "Kugel",
            FeatureKind::Sphere {
                radius: 10.0,
                origin: DVec3::new(0.0, 0.0, -3.0),
            },
        )
        .unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Quelle", Tolerance::default());
    let m = sk.add_point(0.0, 0.0).unwrap();
    let circle = sk.add_circle(m, 5.0).unwrap();
    let s = add_sketch(&mut d, sk);
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: circle,
        }],
        faces: faces_of(&body(&d, sph), SurfaceKind::Sphere),
        kind: ProjectType::ClosestPoint,
        exact: false,
    };
    let got = project_to_surface(
        &DocView::new(&d, d.features().len(), Frame::WORLD),
        &spec,
        &Tolerance::default(),
        Duration::from_millis(1),
    );
    assert_eq!(got, Err(ProjectError::TooSlow));
    assert_eq!(SURFACE_PROJECT_BUDGET, Duration::from_secs(2));
    assert_eq!(MAX_SURFACE_SAMPLES, 2000);
}

/// Drehkörper aus einem Spline-Profil um die y-Achse (Freiformfläche), wie in den
/// NURBS-Feature-Tests.
fn spline_revolve(d: &mut Document) -> FeatureId {
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let ap = sk.add_point(0.0, -2.0).unwrap();
    let aq = sk.add_point(0.0, 8.0).unwrap();
    let axis = sk.add_line(ap, aq).unwrap();
    sk.set_construction(axis, true).unwrap();
    let p: Vec<_> = [
        (0.0, 0.0),
        (0.0, 5.0),
        (2.0, 5.0),
        (3.0, 3.0),
        (2.5, 1.0),
        (2.0, 0.0),
    ]
    .iter()
    .map(|&(x, y)| sk.add_point(x, y).unwrap())
    .collect();
    sk.add_line(p[0], p[1]).unwrap();
    sk.add_line(p[1], p[2]).unwrap();
    sk.add_spline(&p[2..6]).unwrap();
    sk.add_line(p[5], p[0]).unwrap();
    let s = add_sketch(d, sk);
    d.add_feature(
        "Rotation",
        FeatureKind::Revolve {
            sketch: s,
            profiles: ProfileSel::Index(0),
            axis,
            options: None,
        },
    )
    .unwrap()
}

#[test]
fn freeform_face_no_panic() {
    let mut d = Document::new();
    let rev = spline_revolve(&mut d);
    let solid = body(&d, rev);
    let faces = faces_of(&solid, SurfaceKind::Nurbs);
    assert!(!faces.is_empty());
    let (s, c) = line_sketch(&mut d, (5.0, 1.0), (5.0, 4.0));
    for kind in [
        ProjectType::ClosestPoint,
        ProjectType::AlongVector(-DVec3::X),
    ] {
        let spec = SurfaceProjection {
            sources: vec![CurveSource::SketchCurve {
                sketch: s,
                curve: c,
            }],
            faces: faces.clone(),
            kind,
            exact: false,
        };
        match run(&d, &spec) {
            Ok(got) => {
                for g in &got {
                    for p in samples(g) {
                        assert!(p.is_finite(), "{p:?}");
                        // Die Treffer liegen auf einer der Freiformflächen.
                        let gap = solid
                            .faces
                            .iter()
                            .filter(|(_, f)| f.surface.kind() == SurfaceKind::Nurbs)
                            .map(|(_, f)| f.surface.implicit(p).abs())
                            .fold(f64::INFINITY, f64::min);
                        assert!(gap <= tol().linear, "Abstand {gap} bei {p:?}");
                    }
                }
            }
            Err(e) => assert_eq!(e, ProjectError::NoHit),
        }
    }
}

#[test]
fn point_source_gives_point() {
    let mut d = Document::new();
    let bx = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(2.0, 3.0, 4.0),
                origin: DVec3::new(1.0, 1.0, 5.0),
            },
        )
        .unwrap();
    let solid = body(&d, bx);
    let (edge, e) = solid.edges.iter().next().unwrap();
    let corner = solid.vertices[e.end].point;
    let spec = SurfaceProjection {
        sources: vec![CurveSource::Vertex(VertexRef {
            edge: EdgeRef::from_edge(&solid, edge, &Tolerance::default()).unwrap(),
            end: true,
        })],
        faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
        kind: ProjectType::ClosestPoint,
        exact: false,
    };
    let got = run(&d, &spec).unwrap();
    assert_eq!(
        got,
        vec![Included::Point(DVec3::new(corner.x, corner.y, 0.0))]
    );
}

/// Ein Konstruktionspunkt als Quelle (TP 7 E2): Fehlt er oder steht er nicht vor der Ansicht,
/// ist der Bezug verloren; sonst wird er wie eine Körperecke geworfen.
#[test]
fn lost_source_is_lost() {
    let mut d = Document::new();
    let missing = SurfaceProjection {
        sources: vec![CurveSource::ConstructionPoint(FeatureId(99))],
        faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
        kind: ProjectType::ClosestPoint,
        exact: false,
    };
    assert_eq!(run(&d, &missing), Err(ProjectError::Lost));
    let pt = construction_point(&mut d);
    let spec = SurfaceProjection {
        sources: vec![CurveSource::ConstructionPoint(pt)],
        ..missing
    };
    assert_eq!(
        run(&d, &spec),
        Ok(vec![Included::Point(DVec3::new(7.0, 0.0, 0.0))])
    );
    let before = project_to_surface(
        &DocView::new(&d, 0, Frame::WORLD),
        &spec,
        &tol(),
        SURFACE_PROJECT_BUDGET,
    );
    assert_eq!(before, Err(ProjectError::Lost));
}

/// Konstruktionspunkt (7, 0, 5): Schnitt zweier versetzter Ebenen mit XZ.
fn construction_point(d: &mut Document) -> FeatureId {
    use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
    use planora_feature::points::{PointDef, PointFeature};
    let mut offset = |base: StandardPlane, distance: f64| {
        PlaneBase::Plane(
            d.add_feature(
                "Ebene",
                FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                    base: PlaneBase::Standard(base),
                    distance,
                    to: None,
                })),
            )
            .unwrap(),
        )
    };
    let x = offset(StandardPlane::YZ, 7.0);
    let z = offset(StandardPlane::XY, 5.0);
    d.add_feature(
        "Punkt 1",
        FeatureKind::Point(PointFeature {
            def: PointDef::ThreePlanes([x, PlaneBase::Standard(StandardPlane::XZ), z]),
        }),
    )
    .unwrap()
}

/// Fix-Runde 1: Auch eine Annäherung, die die Zeitgrenze überschreitet, ergibt `TooSlow` und
/// nichts (der Test verlangsamt jede Annäherung künstlich).
#[test]
fn budget_exceeded_in_fit_is_tooslow() {
    let mut d = Document::new();
    let cyl = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(0.0, 0.0, -10.0),
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (-3.0, 8.0), (3.0, 8.0));
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        faces: faces_of(&body(&d, cyl), SurfaceKind::Cylinder),
        kind: ProjectType::ClosestPoint,
        exact: false,
    };
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    // Ohne Verzögerung reicht eine Sekunde sicher.
    assert!(project_to_surface(&view, &spec, &tol(), Duration::from_secs(1)).is_ok());
    let _slow = surface_project::slow_fit_for_tests(Duration::from_millis(1200));
    assert_eq!(
        project_to_surface(&view, &spec, &tol(), Duration::from_secs(1)),
        Err(ProjectError::TooSlow)
    );
}

/// Fix-Runde 1: Treffer jenseits des Rechenbereichs (Richtung fast parallel zur Ebene) zählen
/// nicht, im allgemeinen Weg wie im exakten Sonderfall.
#[test]
fn far_hits_are_dropped() {
    let mut d = Document::new();
    let bx = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(2.0, 3.0, 4.0),
                origin: DVec3::new(1.0, 1.0, 5.0),
            },
        )
        .unwrap();
    let solid = body(&d, bx);
    let (edge, _) = solid
        .edges
        .iter()
        .find(|(_, e)| solid.vertices[e.start].point.z > 8.9 && solid.vertices[e.end].point.z > 8.9)
        .unwrap();
    let edge = EdgeRef::from_edge(&solid, edge, &Tolerance::default()).unwrap();
    let along = ProjectType::AlongVector(DVec3::new(1.0, 0.0, 2e-9));
    for source in [
        CurveSource::Vertex(VertexRef {
            edge: edge.clone(),
            end: true,
        }),
        CurveSource::Edge(edge.clone()),
    ] {
        let spec = SurfaceProjection {
            sources: vec![source],
            faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
            kind: along.clone(),
            exact: false,
        };
        assert_eq!(run(&d, &spec), Err(ProjectError::NoHit));
    }
}

// --- Task 18: Schnittkurve (Spec 7) und Neuberechnung beider (Spec 10) ---

fn add_sketch_on(d: &mut Document, sk: Sketch, plane: StandardPlane) -> FeatureId {
    d.add_feature(
        "Skizze",
        FeatureKind::Sketch(SketchFeature {
            sketch: sk,
            plane: SketchPlane::Standard(plane),
            copies: vec![],
            formulas: Default::default(),
            text_formulas: Default::default(),
        }),
    )
    .unwrap()
}

fn run_intersection(d: &Document, spec: &IntersectionSpec) -> Result<Vec<Included>, ProjectError> {
    intersection_curve(
        &DocView::new(d, d.features().len(), Frame::WORLD),
        spec,
        &tol(),
        SURFACE_PROJECT_BUDGET,
    )
}

/// Die Deckfläche (Normale +z, oben) des Körpers.
fn top_face(solid: &Solid) -> FaceRef {
    let hi = solid
        .vertices
        .iter()
        .map(|(_, v)| v.point.z)
        .fold(f64::MIN, f64::max);
    let (id, _) = solid
        .faces
        .iter()
        .find(|(f, _)| {
            planora_sketch::plane_of_face(solid, *f)
                .is_some_and(|fr| fr.z.z > 0.5 && (fr.origin.z - hi).abs() < 1e-9)
        })
        .unwrap();
    FaceRef::from_face(solid, id, &Tolerance::default()).unwrap()
}

#[test]
fn intersection_with_face_equals_along_sketch_normal() {
    let mut d = Document::new();
    let sph = d
        .add_feature(
            "Kugel",
            FeatureKind::Sphere {
                radius: 10.0,
                origin: DVec3::new(0.0, 0.0, -3.0),
            },
        )
        .unwrap();
    // Quelle auf der Vorderebene (Normale -y): Linie quer durch die Kugel.
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Quelle", Tolerance::default());
    let p = sk.add_point(-4.0, -2.0).unwrap();
    let q = sk.add_point(5.0, 1.0).unwrap();
    let line = sk.add_line(p, q).unwrap();
    let s = add_sketch_on(&mut d, sk, StandardPlane::XZ);
    let faces = faces_of(&body(&d, sph), SurfaceKind::Sphere);
    let FaceTarget::Face(face) = faces[0].clone() else {
        unreachable!()
    };
    let source = CurveSource::SketchCurve {
        sketch: s,
        curve: line,
    };
    let got = run_intersection(
        &d,
        &IntersectionSpec {
            curves: vec![source.clone()],
            targets: vec![IntersectTarget::Face(face)],
        },
    )
    .unwrap();
    let normal = StandardPlane::XZ.frame().z;
    let want = run(
        &d,
        &SurfaceProjection {
            sources: vec![source],
            faces,
            kind: ProjectType::AlongVector(normal),
            exact: false,
        },
    )
    .unwrap();
    // Die Linie durchstößt die Kugel vorn und hinten gleich weit: zwei ganze Äste, wo der
    // nächste Treffer allein nur Teile davon ergibt.
    assert!(!want.is_empty());
    assert_eq!(got.len(), 2, "{got:?}");
    let side = |g: &Included| samples(g).iter().all(|p| p.y > 0.0);
    assert_ne!(side(&got[0]), side(&got[1]));
    for p in got.iter().flat_map(samples) {
        let r = p.distance(DVec3::new(0.0, 0.0, -3.0));
        assert!((r - 10.0).abs() <= tol().linear, "Kugel: {p:?}");
    }
    // Gegen eine Ebene quer zur Normale: die exakte Linie wie „Entlang Vektor“ (hier die Ebene
    // der Quelle selbst, also die Linie an ihrer Stelle).
    let plane = |p: StandardPlane| IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: line,
        }],
        targets: vec![IntersectTarget::Plane(PlaneId::Standard(p))],
    };
    let got = run_intersection(&d, &plane(StandardPlane::XZ)).unwrap();
    let [Included::Line(a, b)] = got.as_slice() else {
        panic!("keine Linie: {got:?}");
    };
    assert!(a.distance(DVec3::new(-4.0, 0.0, -2.0)) < 1e-12, "{a:?}");
    assert!(b.distance(DVec3::new(5.0, 0.0, 1.0)) < 1e-12, "{b:?}");
    // Eine Ebene, die die Normale enthält, trifft der Auszug nicht eindeutig.
    assert_eq!(
        run_intersection(&d, &plane(StandardPlane::XY)),
        Err(ProjectError::NoHit)
    );
}

#[test]
fn two_sketch_curves_from_top_and_front_make_3d_curve() {
    let mut d = Document::new();
    let mut top = Sketch::new(Frame::WORLD, "Oben", Tolerance::default());
    let m = top.add_point(0.0, 0.0).unwrap();
    let circle = top.add_circle(m, 10.0).unwrap();
    let s_top = add_sketch_on(&mut d, top, StandardPlane::XY);
    // Vorn (XZ: x nach X, y nach Z): die Linie z = x.
    let mut front = Sketch::new(StandardPlane::XZ.frame(), "Vorn", Tolerance::default());
    let a = front.add_point(-20.0, -20.0).unwrap();
    let b = front.add_point(20.0, 20.0).unwrap();
    let line = front.add_line(a, b).unwrap();
    let s_front = add_sketch_on(&mut d, front, StandardPlane::XZ);
    let spec = IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: s_top,
            curve: circle,
        }],
        targets: vec![IntersectTarget::SketchCurve {
            sketch: s_front,
            curve: line,
        }],
    };
    let got = run_intersection(&d, &spec).unwrap();
    // Der ganze Kreis trifft: ein geschlossenes Stück, eine Ellipse im Raum.
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(matches!(got[0], Included::Spline { .. }), "{got:?}");
    let pts = samples(&got[0]);
    for p in &pts {
        let r = (p.x * p.x + p.y * p.y).sqrt();
        assert!((r - 10.0).abs() <= tol().linear, "Radius {r} bei {p:?}");
        assert!((p.z - p.x).abs() <= tol().linear, "z = x verletzt: {p:?}");
    }
    let (s, e) = ends(&got[0]);
    assert!(s.distance(e) < 1e-6, "geschlossen: {s:?} {e:?}");
    let zmax = pts.iter().map(|p| p.z).fold(f64::MIN, f64::max);
    assert!((zmax - 10.0).abs() < 1e-2, "{zmax}");
}

/// Kreis mit Radius `r1` auf XY und Kreis mit `r2` auf XZ, gleiche Mitte bei (400, 0, 0).
fn crossing_circles(d: &mut Document, r1: f64, r2: f64) -> IntersectionSpec {
    let mut circle = |plane: StandardPlane, r: f64| {
        let mut sk = Sketch::new(plane.frame(), "Kreis", Tolerance::default());
        let at = plane.frame().to_local(DVec3::new(400.0, 0.0, 0.0));
        let m = sk.add_point(at.x, at.y).unwrap();
        let c = sk.add_circle(m, r).unwrap();
        (add_sketch_on(d, sk, plane), c)
    };
    let (s1, c1) = circle(StandardPlane::XY, r1);
    let (s2, c2) = circle(StandardPlane::XZ, r2);
    IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: s1,
            curve: c1,
        }],
        targets: vec![IntersectTarget::SketchCurve {
            sketch: s2,
            curve: c2,
        }],
    }
}

/// Alle Punkte von `got` liegen auf beiden Zylindern der Kreise.
fn assert_on_both(got: &[Included], r1: f64, r2: f64) {
    for p in got.iter().flat_map(samples) {
        let x = p.x - 400.0;
        assert!((x.hypot(p.y) - r1).abs() <= tol().linear, "Quelle: {p:?}");
        assert!((x.hypot(p.z) - r2).abs() <= tol().linear, "Ziel: {p:?}");
    }
}

/// Gemessen in Fusion 2707.1.38 (2026-12-30): Kreis r = 10 auf XY gegen Kreis r = 15 auf XZ ergibt
/// beide geschlossenen Schlaufen, oben und unten.
#[test]
fn crossing_circles_give_both_loops() {
    let mut d = Document::new();
    let spec = crossing_circles(&mut d, 10.0, 15.0);
    let got = run_intersection(&d, &spec).unwrap();
    assert_eq!(got.len(), 2, "{got:?}");
    assert_on_both(&got, 10.0, 15.0);
    let mut sides = Vec::new();
    for g in &got {
        let (s, e) = ends(g);
        assert!(s.distance(e) < 1e-6, "geschlossen: {s:?} {e:?}");
        let zs: Vec<f64> = samples(g).iter().map(|p| p.z).collect();
        let (lo, hi) = zs
            .iter()
            .fold((f64::MAX, f64::MIN), |(l, h), z| (l.min(*z), h.max(*z)));
        assert_eq!(lo.signum(), hi.signum(), "bleibt auf einer Seite");
        assert!((lo.abs().max(hi.abs()) - 15.0).abs() < 1e-3, "{lo} {hi}");
        sides.push(lo.signum());
    }
    assert_ne!(sides[0], sides[1], "eine oben, eine unten");
}

/// Umgekehrt groß: Die Quelle ragt über das Ziel hinaus. Zwei Schlaufen (vorn und hinten), jede
/// aus einer oberen und einer unteren Hälfte mit gemeinsamen Enden.
#[test]
fn branches_meet_where_the_direction_only_touches() {
    let mut d = Document::new();
    let spec = crossing_circles(&mut d, 15.0, 10.0);
    let got = run_intersection(&d, &spec).unwrap();
    assert_eq!(got.len(), 4);
    assert_on_both(&got, 15.0, 10.0);
    let all: Vec<DVec3> = got
        .iter()
        .flat_map(|g| {
            let (a, b) = ends(g);
            [a, b]
        })
        .collect();
    for (i, p) in all.iter().enumerate() {
        let off = (p.x - 400.0).abs() - 10.0;
        assert!(off.abs() <= tol().linear, "Ende {p:?}");
        let mates = (0..all.len()).filter(|&j| j != i && all[j].distance(*p) < 1e-9);
        assert_eq!(mates.count(), 1, "Ende {p:?} in {all:?}");
    }
    let quarter = |y: bool, z: bool| {
        got.iter().filter(move |g| {
            let p = samples(g);
            let m = p[p.len() / 2];
            (m.y > 0.0) == y && (m.z > 0.0) == z
        })
    };
    for (y, z) in [(true, true), (true, false), (false, true), (false, false)] {
        assert_eq!(quarter(y, z).count(), 1);
    }
}

/// Gleich große Kreise: Die Äste kreuzen sich an zwei Stellen und laufen dort glatt durch, es sind
/// zwei ganze Ellipsen, auch mit der Toleranz des Dokuments.
#[test]
fn equal_circles_give_two_ellipses() {
    let mut d = Document::new();
    let spec = crossing_circles(&mut d, 10.0, 10.0);
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    for tol in [tol(), Tolerance::default()] {
        let got = intersection_curve(&view, &spec, &tol, SURFACE_PROJECT_BUDGET).unwrap();
        for g in &got {
            // Jede liegt in einer Ebene durch die X-Achse: z = y oder z = −y.
            let side = |p: &DVec3| p.z * p.y > 0.0;
            let mut off = samples(g).into_iter().filter(|p| p.y.abs() > 0.1);
            let first = side(&off.next().unwrap());
            assert!(off.all(|p| side(&p) == first), "{:?}", ends(g));
        }
        assert_eq!(got.len(), 2);
        assert_on_both(&got, 10.0, 10.0);
        let zs: Vec<f64> = got.iter().flat_map(samples).map(|p| p.z).collect();
        assert!(zs.iter().any(|z| *z > 9.9) && zs.iter().any(|z| *z < -9.9));
    }
}

/// Zwei Zielgeraden in V-Form und eine dritte dahinter: Der vordere Ast knickt an der Spitze und
/// wird dort geteilt, der hintere bleibt ganz.
#[test]
fn branches_split_at_a_sharp_corner() {
    let mut d = Document::new();
    let mut top = Sketch::new(Frame::WORLD, "Oben", Tolerance::default());
    let mut at = |x: f64, y: f64| top.add_point(x, y).unwrap();
    let (left, tip, right) = (at(-20.0, 23.0), at(1.0, 2.0), at(20.0, 21.0));
    let (far_a, far_b) = (at(-20.0, 40.0), at(20.0, 40.0));
    let lines = [(left, tip), (tip, right), (far_a, far_b)].map(|(a, b)| top.add_line(a, b));
    let sketch = add_sketch(&mut d, top);
    let targets = lines
        .into_iter()
        .map(|c| IntersectTarget::SketchCurve {
            sketch,
            curve: c.unwrap(),
        })
        .collect();
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Quelle", Tolerance::default());
    let p = sk.add_point(-10.0, 1.0).unwrap();
    let q = sk.add_point(9.0, 4.0).unwrap();
    let curve = sk.add_line(p, q).unwrap();
    let source = add_sketch_on(&mut d, sk, StandardPlane::XZ);
    let spec = IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: source,
            curve,
        }],
        targets,
    };
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    for tol in [tol(), Tolerance::default()] {
        let got = intersection_curve(&view, &spec, &tol, SURFACE_PROJECT_BUDGET).unwrap();
        assert_eq!(got.len(), 3, "{got:?}");
        for p in got.iter().flat_map(samples) {
            let near = (p.y - 2.0 - (p.x - 1.0).abs()).abs();
            assert!(near.min((p.y - 40.0).abs()) <= 2.0 * tol.linear, "{p:?}");
        }
    }
}

/// Dieselben Fälle halten die Zeitgrenze auch mit der feineren Toleranz des Dokuments ein.
#[test]
fn all_branches_fit_the_budget_with_document_tolerance() {
    for (r1, r2, n) in [(10.0, 15.0, 2), (15.0, 10.0, 4)] {
        let mut d = Document::new();
        let spec = crossing_circles(&mut d, r1, r2);
        let view = DocView::new(&d, d.features().len(), Frame::WORLD);
        let got = intersection_curve(&view, &spec, &Tolerance::default(), SURFACE_PROJECT_BUDGET)
            .unwrap();
        assert_eq!(got.len(), n);
        assert_on_both(&got, r1, r2);
    }
}

/// Mehr als zwei Äste: Linie quer durch zwei Kugeln hintereinander (zwei Körperflächen als Ziele).
#[test]
fn a_line_through_two_spheres_gives_four_branches() {
    let mut d = Document::new();
    let targets: Vec<_> = [0.0, 40.0]
        .into_iter()
        .map(|y| {
            let origin = DVec3::new(0.0, y, 0.0);
            let id = d
                .add_feature(
                    "Kugel",
                    FeatureKind::Sphere {
                        radius: 10.0,
                        origin,
                    },
                )
                .unwrap();
            let faces = faces_of(&body(&d, id), SurfaceKind::Sphere);
            let FaceTarget::Face(face) = faces[0].clone() else {
                unreachable!()
            };
            IntersectTarget::Face(face)
        })
        .collect();
    let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Quelle", Tolerance::default());
    let p = sk.add_point(-4.0, 1.0).unwrap();
    let q = sk.add_point(5.0, 2.0).unwrap();
    let curve = sk.add_line(p, q).unwrap();
    let sketch = add_sketch_on(&mut d, sk, StandardPlane::XZ);
    let spec = IntersectionSpec {
        curves: vec![CurveSource::SketchCurve { sketch, curve }],
        targets,
    };
    let got = run_intersection(&d, &spec).unwrap();
    assert_eq!(got.len(), 4, "{got:?}");
    let mut ys: Vec<i32> = got
        .iter()
        .map(|g| (samples(g)[3].y / 10.0).round() as i32)
        .collect();
    ys.sort_unstable();
    assert_eq!(ys, [-1, 1, 3, 5]);
}

/// Eine Schnittkurve aus einer älteren Datei hat nur eine der beiden Schlaufen (Stückzahl 1): Sie
/// folgt ihrem Ast weiter, ohne Warnung.
#[test]
fn a_stored_single_branch_keeps_following() {
    let mut d = Document::new();
    let spec = crossing_circles(&mut d, 10.0, 15.0);
    let got = run_intersection(&d, &spec).unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Ziel", Tolerance::default());
    let curve = sk.add_included(&got[0]).unwrap().curves[0];
    let copy = EdgeCopy {
        target: CopyTarget::Curve(curve),
        source: CopySource::Intersection(spec.clone()),
        piece: 0,
        of: 1,
    };
    let t = d
        .add_feature(
            "Ziel",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![copy],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(warning_of(&d, t), "");
    let h = heights(&d, t, curve);
    let max = h.iter().fold(0.0f64, |m, z| m.max(z.abs()));
    assert!((max - 15.0).abs() < 1e-3, "{max}");
}

/// Alte Datei, in der der nächste Treffer mitten auf der Quelle das Ziel wechselt: zwei halbe
/// Stücke. Alle Äste sind ebenfalls zwei Stücke, aber ganze. Die gespeicherten Hälften bleiben.
#[test]
fn stored_halves_are_not_replaced_by_whole_branches() {
    let mut d = Document::new();
    let mut top = Sketch::new(Frame::WORLD, "Oben", Tolerance::default());
    let mut at = |x: f64, y: f64| top.add_point(x, y).unwrap();
    let ends_of = [
        (at(-20.0, 23.0), at(20.0, 27.0)),
        (at(-20.0, -27.0), at(20.0, -23.0)),
    ];
    let lines = ends_of.map(|(a, b)| top.add_line(a, b).unwrap());
    let targets = add_sketch(&mut d, top);
    let mut source = |a: f64, b: f64| {
        let mut sk = Sketch::new(StandardPlane::XZ.frame(), "Quelle", Tolerance::default());
        let p = sk.add_point(a, 1.0).unwrap();
        let q = sk.add_point(b, 1.0).unwrap();
        let curve = sk.add_line(p, q).unwrap();
        let sketch = add_sketch_on(&mut d, sk, StandardPlane::XZ);
        CurveSource::SketchCurve { sketch, curve }
    };
    let (whole, left, right) = (source(-10.0, 10.0), source(-10.0, 0.0), source(0.0, 10.0));
    let spec = |c: &CurveSource, lines: &[CurveId]| IntersectionSpec {
        curves: vec![c.clone()],
        targets: lines
            .iter()
            .map(|l| IntersectTarget::SketchCurve {
                sketch: targets,
                curve: *l,
            })
            .collect(),
    };
    let mut halves = run_intersection(&d, &spec(&left, &lines[..1])).unwrap();
    halves.extend(run_intersection(&d, &spec(&right, &lines[1..])).unwrap());
    assert_eq!(halves.len(), 2);
    let whole = spec(&whole, &lines);
    assert_eq!(run_intersection(&d, &whole).unwrap().len(), 2);
    let mut sk = Sketch::new(Frame::WORLD, "Ziel", Tolerance::default());
    let mut copies = Vec::new();
    for (piece, g) in (0..).zip(&halves) {
        copies.push(EdgeCopy {
            target: CopyTarget::Curve(sk.add_included(g).unwrap().curves[0]),
            source: CopySource::Intersection(whole.clone()),
            piece,
            of: 2,
        });
    }
    let t = d
        .add_feature(
            "Ziel",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: copies.clone(),
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(warning_of(&d, t), "");
    let sk = d.sketch_of(t).unwrap();
    for (copy, g) in copies.iter().zip(&halves) {
        let CopyTarget::Curve(c) = copy.target else {
            unreachable!()
        };
        let (curve, t0, t1) = sk.curve_world(c).unwrap();
        let (a, b) = ends(g);
        let (from, to) = (curve.point(t0), curve.point(t1));
        assert!(from.distance(a) < 1e-3, "{from:?} statt {a:?}");
        assert!(to.distance(b) < 1e-3, "{to:?} statt {b:?}");
    }
}

#[test]
fn curve_from_active_sketch_refused() {
    let mut d = Document::new();
    let mut top = Sketch::new(Frame::WORLD, "Oben", Tolerance::default());
    let m = top.add_point(0.0, 0.0).unwrap();
    let circle = top.add_circle(m, 10.0).unwrap();
    let s_top = add_sketch_on(&mut d, top, StandardPlane::XY);
    let mut front = Sketch::new(StandardPlane::XZ.frame(), "Vorn", Tolerance::default());
    let a = front.add_point(-20.0, -20.0).unwrap();
    let b = front.add_point(20.0, 20.0).unwrap();
    let line = front.add_line(a, b).unwrap();
    let s_front = add_sketch_on(&mut d, front, StandardPlane::XZ);
    let spec = IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: s_top,
            curve: circle,
        }],
        targets: vec![IntersectTarget::SketchCurve {
            sketch: s_front,
            curve: line,
        }],
    };
    let at = |i: usize| {
        intersection_curve(
            &DocView::new(&d, i, Frame::WORLD),
            &spec,
            &tol(),
            SURFACE_PROJECT_BUDGET,
        )
    };
    // Aktiv ist die Skizze „Vorn“ (Stelle 1): Ihre Kurve ist kein Ziel.
    assert_eq!(at(1), Err(ProjectError::Lost));
    // Aktiv ist „Oben“ (Stelle 0): Ihre Kurve ist keine Quelle.
    assert_eq!(at(0), Err(ProjectError::Lost));
    assert!(at(2).is_ok());
    // Nur Skizzenkurven sind Quellen der Schnittkurve, auch kein vorhandener Konstruktionspunkt.
    let pt = construction_point(&mut d);
    let not_a_curve = IntersectionSpec {
        curves: vec![CurveSource::ConstructionPoint(pt)],
        targets: vec![IntersectTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
    };
    assert_eq!(run_intersection(&d, &not_a_curve), Err(ProjectError::Lost));
}

/// Quader 20 × 20 × 5, Quellskizze mit der Linie (1, 10) – (19, 10) auf XY, Zielskizze auf XY mit
/// den Kopien der Quellen von `make` (je eine Gruppe). Liefert Dokument, Quader, Zielskizze und
/// die Kurven der Kopien.
fn recompute_doc(
    make: impl Fn(FeatureId, CurveId, FaceRef) -> Vec<CopySource>,
) -> (Document, FeatureId, FeatureId, Vec<CurveId>) {
    let mut d = Document::new();
    let bx = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(20.0, 20.0, 5.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (1.0, 10.0), (19.0, 10.0));
    let face = top_face(&body(&d, bx));
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    let doc_tol = d.kernel().tolerance;
    let mut sk = Sketch::new(Frame::WORLD, "Ziel", Tolerance::default());
    let mut copies = Vec::new();
    let mut curves = Vec::new();
    for source in make(s, c, face) {
        let pieces = match &source {
            CopySource::OnSurface(p) => {
                project_to_surface(&view, p, &doc_tol, SURFACE_PROJECT_BUDGET).unwrap()
            }
            CopySource::Intersection(p) => {
                intersection_curve(&view, p, &doc_tol, SURFACE_PROJECT_BUDGET).unwrap()
            }
            other => panic!("{other:?}"),
        };
        for (k, g) in pieces.iter().enumerate() {
            let ids = sk.add_included(g).unwrap();
            curves.push(ids.curves[0]);
            copies.push(EdgeCopy {
                target: CopyTarget::Curve(ids.curves[0]),
                source: source.clone(),
                piece: k as u32,
                of: pieces.len() as u32,
            });
        }
    }
    let t = d
        .add_feature(
            "Ziel",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies,
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    (d, bx, t, curves)
}

fn on_top(s: FeatureId, c: CurveId, face: FaceRef) -> CopySource {
    CopySource::OnSurface(SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        faces: vec![FaceTarget::Face(face)],
        kind: ProjectType::AlongVector(DVec3::Z),
        exact: false,
    })
}

fn cut_on_top(s: FeatureId, c: CurveId, face: FaceRef) -> CopySource {
    CopySource::Intersection(IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        targets: vec![IntersectTarget::Face(face)],
    })
}

/// Höhen (z) entlang der berechneten Kurve `c` der Skizze `s`.
fn heights(d: &Document, s: FeatureId, c: CurveId) -> Vec<f64> {
    let (curve, t0, t1) = d.sketch_of(s).unwrap().curve_world(c).unwrap();
    (0..=20)
        .map(|i| curve.point(t0 + (t1 - t0) * i as f64 / 20.0).z)
        .collect()
}

fn set_box_height(d: &mut Document, b: FeatureId, z: f64) {
    d.update(b, |k| {
        if let FeatureKind::Box { size, .. } = k {
            size.z = z;
        }
    })
    .unwrap();
}

fn warning_of(d: &Document, s: FeatureId) -> String {
    let f = d.feature(s).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok, "{:?}", f.status);
    f.warning().unwrap_or_default().to_string()
}

#[test]
fn recompute_follows_body_change() {
    let (mut d, bx, t, curves) =
        recompute_doc(|s, c, face| vec![on_top(s, c, face.clone()), cut_on_top(s, c, face)]);
    assert_eq!(curves.len(), 2);
    assert_eq!(warning_of(&d, t), "");
    for &c in &curves {
        assert!(heights(&d, t, c).iter().all(|z| (z - 5.0).abs() < 1e-6));
    }
    set_box_height(&mut d, bx, 8.0);
    assert_eq!(warning_of(&d, t), "");
    for &c in &curves {
        let h = heights(&d, t, c);
        assert!(h.iter().all(|z| (z - 8.0).abs() < 1e-6), "{h:?}");
    }
    d.check_invariants().unwrap();
}

#[test]
fn recompute_piece_change_warns() {
    let (mut d, bx, t, curves) = recompute_doc(|s, c, face| vec![on_top(s, c, face)]);
    assert_eq!(curves.len(), 1);
    assert_eq!(warning_of(&d, t), "");
    let before = heights(&d, t, curves[0]);
    // Vor die Skizzen ein Loch in den Quader: Die Linie zerfällt in zwei Stücke.
    d.set_marker(1).unwrap();
    let cyl = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 3.0,
                height: 9.0,
                origin: DVec3::new(10.0, 10.0, -2.0),
            },
        )
        .unwrap();
    d.add_feature(
        "Loch",
        FeatureKind::Boolean {
            target: BodyRef {
                feature: bx,
                index: 0,
            },
            tool: BodyRef {
                feature: cyl,
                index: 0,
            },
            op: BoolOp::Difference,
        },
    )
    .unwrap();
    d.set_marker(d.features().len()).unwrap();
    let w = warning_of(&d, t);
    assert!(
        w.contains(&planora_i18n::tr!(
            "feature-sketch-reference-mismatch",
            count = 1
        )),
        "{w}"
    );
    assert_eq!(heights(&d, t, curves[0]), before);
    d.check_invariants().unwrap();
}

#[test]
fn recompute_tooslow_keeps_position_and_warns() {
    let (mut d, bx, t, curves) =
        recompute_doc(|s, c, face| vec![on_top(s, c, face.clone()), cut_on_top(s, c, face)]);
    assert_eq!(warning_of(&d, t), "");
    let before: Vec<Vec<f64>> = curves.iter().map(|&c| heights(&d, t, c)).collect();
    {
        let _budget = surface_project::recompute_budget_for_tests(Duration::from_millis(1));
        let _slow = surface_project::slow_fit_for_tests(Duration::from_millis(5));
        set_box_height(&mut d, bx, 8.0);
    }
    let w = warning_of(&d, t);
    assert!(
        w.contains(&planora_i18n::tr!(
            "feature-sketch-too-slow",
            count = 2,
            seconds = 2
        )),
        "{w}"
    );
    for (k, &c) in curves.iter().enumerate() {
        assert_eq!(heights(&d, t, c), before[k]);
    }
    // Mit der normalen Zeitgrenze folgt die Kurve wieder.
    set_box_height(&mut d, bx, 9.0);
    assert_eq!(warning_of(&d, t), "");
    assert!(
        heights(&d, t, curves[0])
            .iter()
            .all(|z| (z - 9.0).abs() < 1e-6)
    );
}

/// Task 19, Fix-Runde 1: Mit der Toleranz des Dokuments (1e-6) und der echten Zeitgrenze
/// `SURFACE_PROJECT_BUDGET` gelingen die einfachen Fälle: Kreis oben gegen Linie vorn
/// (Schnittkurve) und eine Linie auf einen Zylinder (beide Projektionsarten). Vorher kostete die
/// Prüfung der Annäherung (globaler Abstand je Mittelpunkt) allein über 3 s im Release.
#[test]
fn simple_cases_fit_budget_with_document_tolerance() {
    let doc_tol = Tolerance::default();
    let mut d = Document::new();
    let mut top = Sketch::new(Frame::WORLD, "Oben", Tolerance::default());
    let m = top.add_point(0.0, 0.0).unwrap();
    let circle = top.add_circle(m, 10.0).unwrap();
    let s_top = add_sketch_on(&mut d, top, StandardPlane::XY);
    let mut front = Sketch::new(StandardPlane::XZ.frame(), "Vorn", Tolerance::default());
    let a = front.add_point(-15.0, -15.0).unwrap();
    let b = front.add_point(15.0, 15.0).unwrap();
    let line = front.add_line(a, b).unwrap();
    let s_front = add_sketch_on(&mut d, front, StandardPlane::XZ);
    let spec = IntersectionSpec {
        curves: vec![CurveSource::SketchCurve {
            sketch: s_top,
            curve: circle,
        }],
        targets: vec![IntersectTarget::SketchCurve {
            sketch: s_front,
            curve: line,
        }],
    };
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    let got = intersection_curve(&view, &spec, &doc_tol, SURFACE_PROJECT_BUDGET).unwrap();
    for p in samples(&got[0]) {
        assert!((p.x.hypot(p.y) - 10.0).abs() <= doc_tol.linear, "{p:?}");
        assert!((p.z - p.x).abs() <= doc_tol.linear, "{p:?}");
    }
    let mut d = Document::new();
    let cyl = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 5.0,
                height: 20.0,
                origin: DVec3::new(0.0, 0.0, -10.0),
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (-3.0, 8.0), (3.0, 8.0));
    for kind in [
        ProjectType::ClosestPoint,
        ProjectType::AlongVector(DVec3::Y),
    ] {
        let spec = SurfaceProjection {
            sources: vec![CurveSource::SketchCurve {
                sketch: s,
                curve: c,
            }],
            faces: faces_of(&body(&d, cyl), SurfaceKind::Cylinder),
            kind: kind.clone(),
            exact: false,
        };
        let view = DocView::new(&d, d.features().len(), Frame::WORLD);
        let got = project_to_surface(&view, &spec, &doc_tol, SURFACE_PROJECT_BUDGET)
            .unwrap_or_else(|e| panic!("{kind:?}: {e:?}"));
        for p in samples(&got[0]) {
            assert!(
                (p.x.hypot(p.y) - 5.0).abs() <= doc_tol.linear,
                "{kind:?} {p:?}"
            );
        }
    }
}

/// Gesamtprüfung: Eine Projektion mit einer Kurve und einer Ecke als Quellen ist eine Gruppe
/// (eine Rechnung); Kurve und Punkt folgen dem Körper, ohne Warnung.
#[test]
fn recompute_curve_and_vertex_projection_follows_as_one_group() {
    let mut d = Document::new();
    let bx = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(20.0, 20.0, 5.0),
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let small = d
        .add_feature(
            "Klotz",
            FeatureKind::Box {
                size: DVec3::new(2.0, 2.0, 2.0),
                origin: DVec3::new(5.0, 5.0, -10.0),
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (1.0, 10.0), (19.0, 10.0));
    let face = top_face(&body(&d, bx));
    let klotz = body(&d, small);
    let (edge, e) = klotz
        .edges
        .iter()
        .find(|(_, e)| klotz.vertices[e.end].point.z < -9.0)
        .unwrap();
    let corner = klotz.vertices[e.end].point;
    let source = CopySource::OnSurface(SurfaceProjection {
        sources: vec![
            CurveSource::SketchCurve {
                sketch: s,
                curve: c,
            },
            CurveSource::Vertex(VertexRef {
                edge: EdgeRef::from_edge(&klotz, edge, &Tolerance::default()).unwrap(),
                end: true,
            }),
        ],
        faces: vec![FaceTarget::Face(face)],
        kind: ProjectType::AlongVector(DVec3::Z),
        exact: false,
    });
    let CopySource::OnSurface(spec) = &source else {
        unreachable!()
    };
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    let pieces =
        project_to_surface(&view, spec, &d.kernel().tolerance, SURFACE_PROJECT_BUDGET).unwrap();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    let mut sk = Sketch::new(Frame::WORLD, "Ziel", Tolerance::default());
    let mut copies = Vec::new();
    let (mut curve, mut point) = (None, None);
    for (k, g) in pieces.iter().enumerate() {
        let ids = sk.add_included(g).unwrap();
        let target = match g {
            Included::Point(_) => {
                point = Some(ids.points[0]);
                CopyTarget::Point(ids.points[0])
            }
            _ => {
                curve = Some(ids.curves[0]);
                CopyTarget::Curve(ids.curves[0])
            }
        };
        copies.push(EdgeCopy {
            target,
            source: source.clone(),
            piece: k as u32,
            of: pieces.len() as u32,
        });
    }
    let (curve, point) = (curve.unwrap(), point.unwrap());
    let t = d
        .add_feature(
            "Ziel",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies,
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(warning_of(&d, t), "");
    set_box_height(&mut d, bx, 8.0);
    assert_eq!(warning_of(&d, t), "");
    let h = heights(&d, t, curve);
    assert!(h.iter().all(|z| (z - 8.0).abs() < 1e-6), "{h:?}");
    let p = d.sketch_of(t).unwrap().point_xyz(point).unwrap();
    assert!(
        p.distance(DVec3::new(corner.x, corner.y, 8.0)) < 1e-6,
        "{p:?}"
    );
    d.check_invariants().unwrap();
}

/// Gesamtprüfung: Quelle in der Symmetrieebene des Ziels (Kugel im Ursprung, Linie auf XY durch
/// die Mitte): Die beiden Treffer je Punkt sind gleich weit; das Ergebnis ist trotzdem genau ein
/// zusammenhängendes Stück auf einer Seite.
#[test]
fn source_in_symmetry_plane_gives_one_piece() {
    let mut d = Document::new();
    let sph = d
        .add_feature(
            "Kugel",
            FeatureKind::Sphere {
                radius: 10.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let (s, c) = line_sketch(&mut d, (-5.0, 0.0), (5.0, 0.0));
    let spec = SurfaceProjection {
        sources: vec![CurveSource::SketchCurve {
            sketch: s,
            curve: c,
        }],
        faces: faces_of(&body(&d, sph), SurfaceKind::Sphere),
        kind: ProjectType::AlongVector(DVec3::Z),
        exact: false,
    };
    let got = run(&d, &spec).unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    let pts = samples(&got[0]);
    let side = pts[pts.len() / 2].z.signum();
    for p in pts {
        assert!(
            (p.length() - 10.0).abs() <= tol().linear,
            "nicht auf der Kugel: {p:?}"
        );
        assert_eq!(p.z.signum(), side, "Seitenwechsel bei {p:?}");
        assert!(p.y.abs() <= tol().linear, "{p:?}");
    }
}

// --- TP 7 Nachtrag Achsstrecken, Task 3: Achsen als Quelle ---

/// Quader (−50, −50, 0)–(50, 50, 20); liefert ihn und seine Deckfläche (z = 20) als Ziel.
fn big_box(d: &mut Document) -> (FeatureId, FaceTarget) {
    let bx = d
        .add_feature(
            "Quader",
            FeatureKind::Box {
                size: DVec3::new(100.0, 100.0, 20.0),
                origin: DVec3::new(-50.0, -50.0, 0.0),
            },
        )
        .unwrap();
    let face = FaceTarget::Face(top_face(&body(d, bx)));
    (bx, face)
}

/// Die Quelle `source` nach dem nächsten Punkt auf `face`.
fn axis_spec(source: CurveSource, face: FaceTarget) -> SurfaceProjection {
    SurfaceProjection {
        sources: vec![source],
        faces: vec![face],
        kind: ProjectType::ClosestPoint,
        exact: false,
    }
}

/// Genau ein Stück, gerade von `a` nach `b` (Linie oder Spline entlang der Geraden).
fn assert_segment(got: &[Included], a: DVec3, b: DVec3) {
    assert_eq!(got.len(), 1, "{got:?}");
    let (p0, p1) = ends(&got[0]);
    let eps = 1e-3;
    assert!(p0.distance(a) < eps, "Anfang {p0} statt {a}");
    assert!(p1.distance(b) < eps, "Ende {p1} statt {b}");
    for p in samples(&got[0]) {
        let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
        assert!(p.distance(a.lerp(b, t)) < eps, "nicht auf der Strecke: {p}");
    }
}

/// Konstruktionsachse durch die Skizzenlinie (0, 10, 0)–(30, 10, 0) (Überstand 10 % je Ende);
/// liefert die Quellskizze und die Achse.
fn sketch_line_axis(d: &mut Document) -> (FeatureId, FeatureId) {
    use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
    let (s, curve) = line_sketch(d, (0.0, 10.0), (30.0, 10.0));
    let a = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::Edge(AxisEdgeRef::Sketch { sketch: s, curve }),
            }),
        )
        .unwrap();
    assert_eq!(d.feature(a).unwrap().status, FeatureStatus::Ok);
    (s, a)
}

/// BKS ohne Drehung mit dem Ursprung (0, 10, 0).
fn shifted_ucs(d: &mut Document) -> FeatureId {
    let mut u = UcsFeature::new(SnapRef::Point(planora_feature::planes::PointRef::Origin));
    u.offsets = [0.0, 10.0, 0.0];
    let id = d.add_feature("BKS 1", FeatureKind::Ucs(u)).unwrap();
    let f = d.ucs_frame(id).unwrap();
    assert!(
        f.origin.distance(DVec3::new(0.0, 10.0, 0.0)) < 1e-9,
        "{f:?}"
    );
    id
}

/// Fusion-Messung: Die X-Achse des Ursprungs ist als Quelle die feste Strecke 1,75…22,5 mm.
#[test]
fn an_origin_axis_projects_onto_a_face() {
    let mut d = Document::new();
    let (_, face) = big_box(&mut d);
    let spec = axis_spec(
        CurveSource::OriginAxis(planora_feature::planes::StdAxis::X),
        face,
    );
    assert_segment(
        &run(&d, &spec).unwrap(),
        DVec3::new(1.75, 0.0, 20.0),
        DVec3::new(22.5, 0.0, 20.0),
    );
}

/// Die X-Achse eines BKS ist die feste Strecke 11,75…22,5 mm ab seinem Ursprung.
#[test]
fn a_ucs_axis_projects_onto_a_face() {
    let mut d = Document::new();
    let (_, face) = big_box(&mut d);
    let u = shifted_ucs(&mut d);
    let spec = axis_spec(
        CurveSource::UcsAxis(u, planora_feature::planes::StdAxis::X),
        face,
    );
    assert_segment(
        &run(&d, &spec).unwrap(),
        DVec3::new(11.75, 10.0, 20.0),
        DVec3::new(22.5, 10.0, 20.0),
    );
    // Vor dem BKS im Verlauf gibt es die Achse nicht.
    let early = project_to_surface(
        &DocView::new(&d, d.index_of(u).unwrap(), Frame::WORLD),
        &spec,
        &tol(),
        SURFACE_PROJECT_BUDGET,
    );
    assert_eq!(early, Err(ProjectError::Lost));
}

/// Eine Konstruktionsachse ist ihre angezeigte Strecke samt Überstand.
#[test]
fn a_construction_axis_projects_onto_a_face() {
    let mut d = Document::new();
    let (_, face) = big_box(&mut d);
    let (_, a) = sketch_line_axis(&mut d);
    let spec = axis_spec(CurveSource::ConstructionAxis(a), face);
    assert_segment(
        &run(&d, &spec).unwrap(),
        DVec3::new(-3.0, 10.0, 20.0),
        DVec3::new(33.0, 10.0, 20.0),
    );
    // Vor der Achse im Verlauf ist der Bezug verloren.
    let early = project_to_surface(
        &DocView::new(&d, d.index_of(a).unwrap(), Frame::WORLD),
        &spec,
        &tol(),
        SURFACE_PROJECT_BUDGET,
    );
    assert_eq!(early, Err(ProjectError::Lost));
}

/// Gelöscht ist die Konstruktionsachse ein verlorener Bezug: Die Skizze bleibt ohne Fehler mit
/// Warnung, die Kurve bleibt liegen, und eine Skizze, die die Kurve einzieht, rechnet weiter.
#[test]
fn a_deleted_construction_axis_source_is_lost_not_an_error() {
    let mut d = Document::new();
    let (_, face) = big_box(&mut d);
    let (_, a) = sketch_line_axis(&mut d);
    let spec = axis_spec(CurveSource::ConstructionAxis(a), face);
    let pieces = run(&d, &spec).unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Ziel", Tolerance::default());
    let ids = sk.add_included(&pieces[0]).unwrap();
    let c = ids.curves[0];
    let copy = EdgeCopy {
        target: CopyTarget::Curve(c),
        source: CopySource::OnSurface(spec),
        piece: 0,
        of: 1,
    };
    let t = d
        .add_feature(
            "Ziel",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![copy],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(warning_of(&d, t), "");
    // Abhängig: eine Skizze, die die projizierte Kurve einzieht.
    let r = IncludeRef::SketchCurve {
        sketch: t,
        curve: c,
    };
    let got = included_pieces(&d, d.features().len(), &Frame::WORLD, &r).unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Folge", Tolerance::default());
    let follow = sk.add_included(&got[0]).unwrap().curves[0];
    let dep = d
        .add_feature(
            "Folge",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![EdgeCopy {
                    target: CopyTarget::Curve(follow),
                    source: CopySource::Include(r),
                    piece: 0,
                    of: 1,
                }],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(warning_of(&d, dep), "");
    let line = |d: &Document, s: FeatureId, c: CurveId| {
        let (curve, t0, t1) = d.sketch_of(s).unwrap().curve_world(c).unwrap();
        (curve.point(t0), curve.point(t1))
    };
    let before = line(&d, t, c);
    d.delete(a).unwrap();
    let w = warning_of(&d, t);
    assert!(
        w.contains(&planora_i18n::tr!(
            "feature-sketch-projection-lost",
            count = 1
        )),
        "{w}"
    );
    let after = line(&d, t, c);
    assert!(after.0.distance(before.0) < 1e-9 && after.1.distance(before.1) < 1e-9);
    assert_eq!(warning_of(&d, dep), "");
    let (f0, f1) = line(&d, dep, follow);
    assert!(f0.distance(before.0) < 1e-6 && f1.distance(before.1) < 1e-6);
    d.check_invariants().unwrap();
}

/// Unterdrückt oder fehlerhaft ist die Konstruktionsachse ebenso ein verlorener Bezug: Warnung
/// an der Skizze, kein Fehler, die Kurve bleibt liegen; wieder gültig rechnet sie ohne Warnung.
#[test]
fn a_suppressed_or_failed_construction_axis_source_is_lost_not_an_error() {
    use planora_feature::axes::AxisDef;
    use planora_feature::planes::PointRef;
    let mut d = Document::new();
    let (_, face) = big_box(&mut d);
    let (_, a) = sketch_line_axis(&mut d);
    let spec = axis_spec(CurveSource::ConstructionAxis(a), face);
    let pieces = run(&d, &spec).unwrap();
    let mut sk = Sketch::new(Frame::WORLD, "Ziel", Tolerance::default());
    let c = sk.add_included(&pieces[0]).unwrap().curves[0];
    let t = d
        .add_feature(
            "Ziel",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::Standard(StandardPlane::XY),
                copies: vec![EdgeCopy {
                    target: CopyTarget::Curve(c),
                    source: CopySource::OnSurface(spec),
                    piece: 0,
                    of: 1,
                }],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    assert_eq!(warning_of(&d, t), "");
    let line = |d: &Document| {
        let (curve, t0, t1) = d.sketch_of(t).unwrap().curve_world(c).unwrap();
        (curve.point(t0), curve.point(t1))
    };
    let before = line(&d);
    let lost = planora_i18n::tr!("feature-sketch-projection-lost", count = 1);
    let assert_lost = |d: &Document, wie: &str| {
        assert_eq!(d.feature(t).unwrap().status, FeatureStatus::Ok, "{wie}");
        let w = warning_of(d, t);
        assert!(w.contains(&lost), "{wie}: {w}");
        let after = line(d);
        assert!(
            after.0.distance(before.0) < 1e-9 && after.1.distance(before.1) < 1e-9,
            "{wie}: {after:?}"
        );
    };
    // Unterdrückt.
    d.set_suppressed(a, true).unwrap();
    assert_lost(&d, "unterdrückt");
    d.set_suppressed(a, false).unwrap();
    assert_eq!(warning_of(&d, t), "");
    // Fehlerhaft: zwei gleiche Punkte geben keine Gerade.
    let _ = d.update(a, |k| {
        if let FeatureKind::Axis(af) = k {
            af.def = AxisDef::TwoPoints(PointRef::Origin, PointRef::Origin);
        }
    });
    assert!(
        matches!(d.feature(a).unwrap().status, FeatureStatus::Error(_)),
        "{:?}",
        d.feature(a).unwrap().status
    );
    assert_lost(&d, "fehlerhaft");
    d.check_invariants().unwrap();
}

/// Die Achse eines BKS ist ein fester Verweis wie sein Ursprung, die Konstruktionsachse ein
/// loser (schwacher) wie der Konstruktionspunkt; Ursprungsachsen haben keinen Verweis.
#[test]
fn a_ucs_axis_source_is_a_hard_reference() {
    use planora_feature::planes::StdAxis;
    use planora_feature::spun_profile::{SpunAxis, SpunSelection, SpunSpec};
    let mut d = Document::new();
    let u = shifted_ucs(&mut d);
    let (_, a) = sketch_line_axis(&mut d);
    let sources = vec![
        CurveSource::UcsAxis(u, StdAxis::X),
        CurveSource::ConstructionAxis(a),
        CurveSource::OriginAxis(StdAxis::Y),
    ];
    let all = [
        CopySource::OnSurface(SurfaceProjection {
            sources: sources.clone(),
            faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
            kind: ProjectType::ClosestPoint,
            exact: false,
        }),
        CopySource::Intersection(IntersectionSpec {
            curves: sources.clone(),
            targets: vec![],
        }),
        CopySource::SpunProfile(SpunSpec {
            selection: SpunSelection::Elements(sources),
            axis: SpunAxis::Ref(planora_feature::planes::AxisRef::Standard(StdAxis::Z)),
            tolerance: 0.1,
            flip: false,
            project: false,
        }),
    ];
    for source in all {
        assert_eq!(source.origins(), vec![u], "{source:?}");
        assert_eq!(source.loose_origins(), vec![a], "{source:?}");
        assert_eq!(source.weak_sources(), vec![a], "{source:?}");
    }
}

// --- M-B7: Achsen auf Mantelflächen, gemessen an Zylinder r 20 und Kegel r 20 → 5 bei z 60 ---

/// Konstruktionsachse in der Ebene y = −40 über einer Linie (x, z) → (x, z) samt je 10 % Überstand.
fn axis_in_front(d: &mut Document, a: (f64, f64), b: (f64, f64)) -> CurveSource {
    use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
    use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
    let plane = d
        .add_feature(
            "Ebene",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::XZ),
                distance: 40.0,
                to: None,
            })),
        )
        .unwrap();
    let frame = d.plane_frame(plane).unwrap();
    assert!((frame.origin.y + 40.0).abs() < 1e-9, "{frame:?}");
    let mut sk = Sketch::new(frame, "Quelle", Tolerance::default());
    let [p, q] = [a, b].map(|(x, z)| {
        let l = frame.to_local(DVec3::new(x, -40.0, z));
        sk.add_point(l.x, l.y).unwrap()
    });
    let curve = sk.add_line(p, q).unwrap();
    let sketch = d
        .add_feature(
            "Quelle",
            FeatureKind::Sketch(SketchFeature {
                sketch: sk,
                plane: SketchPlane::OnPlane(plane),
                copies: vec![],
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let axis = d
        .add_feature(
            "Achse",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::Edge(AxisEdgeRef::Sketch { sketch, curve }),
            }),
        )
        .unwrap();
    assert_eq!(d.feature(axis).unwrap().status, FeatureStatus::Ok);
    CurveSource::ConstructionAxis(axis)
}

/// Zylinder um die Z-Achse und Kegel um x = 100 mit ihren Mantelflächen.
fn mantles(d: &mut Document) -> (FaceTarget, FaceTarget) {
    let cylinder = d
        .add_feature(
            "Zylinder",
            FeatureKind::Cylinder {
                radius: 20.0,
                height: 60.0,
                origin: DVec3::ZERO,
            },
        )
        .unwrap();
    let cone = d
        .add_feature(
            "Kegel",
            FeatureKind::Cone {
                radius: 20.0,
                height: 80.0,
                origin: DVec3::new(100.0, 0.0, 0.0),
            },
        )
        .unwrap();
    let only = |f: FeatureId, kind| {
        let mut all = faces_of(&body(d, f), kind);
        assert_eq!(all.len(), 1);
        all.remove(0)
    };
    (
        only(cylinder, SurfaceKind::Cylinder),
        only(cone, SurfaceKind::Cone),
    )
}

fn exact_axis(d: &Document, axis: &CurveSource, face: &FaceTarget, vector: bool) -> Vec<Included> {
    let spec = SurfaceProjection {
        sources: vec![axis.clone()],
        faces: vec![face.clone()],
        kind: if vector {
            ProjectType::AlongVector(DVec3::Y)
        } else {
            ProjectType::ClosestPoint
        },
        exact: true,
    };
    run(d, &spec).unwrap()
}

/// Entspricht die Linie der Strecke `a … b` (Richtung egal)?
fn is_segment(g: &Included, a: DVec3, b: DVec3) -> bool {
    let Included::Line(p, q) = g else {
        return false;
    };
    let near = |x: DVec3, y: DVec3| x.distance(y) < 1e-3;
    (near(*p, a) && near(*q, b)) || (near(*p, b) && near(*q, a))
}

/// „Entlang Vektor“ (Y): quer wird ein voller Kreis (vorn und hinten), längs zwei Linien, schräg
/// eine Ellipse.
#[test]
fn an_axis_along_a_vector_is_exact_on_both_sides_of_a_mantle() {
    let mut d = Document::new();
    let (cylinder, cone) = mantles(&mut d);
    for (face, x, r) in [(&cylinder, 0.0, 20.0), (&cone, 100.0, 12.5)] {
        let across = axis_in_front(&mut d, (x - 35.0, 30.0), (x + 35.0, 30.0));
        let got = exact_axis(&d, &across, face, true);
        let [Included::Circle { c, r: got_r, .. }] = got.as_slice() else {
            panic!("ein Kreis erwartet: {got:?}")
        };
        assert!((got_r - r).abs() < 1e-3, "{got_r} statt {r}");
        assert!(c.distance(DVec3::new(x, 0.0, 30.0)) < 1e-3, "{c}");
    }

    // z 4…46 samt Überstand, 5 mm neben der Mitte: y ±√(400 − 25) = ±19,365.
    let along = axis_in_front(&mut d, (5.0, 7.5), (5.0, 42.5));
    let got = exact_axis(&d, &along, &cylinder, true);
    assert_eq!(got.len(), 2, "{got:?}");
    for y in [-19.365, 19.365] {
        let (a, b) = (DVec3::new(5.0, y, 4.0), DVec3::new(5.0, y, 46.0));
        assert!(got.iter().any(|g| is_segment(g, a, b)), "y {y}: {got:?}");
    }
    let along = axis_in_front(&mut d, (100.0, 7.5), (100.0, 42.5));
    let got = exact_axis(&d, &along, &cone, true);
    assert_eq!(got.len(), 2, "{got:?}");
    for s in [-1.0, 1.0] {
        let at = |z: f64| DVec3::new(100.0, s * (20.0 - 0.25 * z), z);
        assert!(
            got.iter().any(|g| is_segment(g, at(4.0), at(46.0))),
            "{got:?}"
        );
    }

    let slanted = axis_in_front(&mut d, (-35.0, 15.0), (35.0, 45.0));
    let got = exact_axis(&d, &slanted, &cylinder, true);
    let [Included::Ellipse { .. }] = got.as_slice() else {
        panic!("eine Ellipse erwartet: {got:?}")
    };
}

/// „Nächster Punkt“: längs wird genau eine Linie auf der Seite der Achse, quer und schräg bleibt es
/// ein Spline.
#[test]
fn an_axis_to_the_closest_point_is_exact_only_along_the_mantle() {
    let mut d = Document::new();
    let (cylinder, cone) = mantles(&mut d);
    let along = axis_in_front(&mut d, (5.0, 7.5), (5.0, 42.5));
    let got = exact_axis(&d, &along, &cylinder, false);
    let at = |z: f64| DVec3::new(2.481, -19.846, z);
    assert!(
        got.len() == 1 && is_segment(&got[0], at(4.0), at(46.0)),
        "{got:?}"
    );
    let along = axis_in_front(&mut d, (100.0, 7.5), (100.0, 42.5));
    let got = exact_axis(&d, &along, &cone, false);
    let (a, b) = (
        DVec3::new(100.0, -20.0, 0.0),
        DVec3::new(100.0, -10.353, 38.588),
    );
    assert!(got.len() == 1 && is_segment(&got[0], a, b), "{got:?}");

    for (a, b) in [((-35.0, 30.0), (35.0, 30.0)), ((-35.0, 15.0), (35.0, 45.0))] {
        let axis = axis_in_front(&mut d, a, b);
        let got = exact_axis(&d, &axis, &cylinder, false);
        assert!(
            matches!(got.as_slice(), [Included::Spline { .. }]),
            "{got:?}"
        );
    }
}

/// Auf der ebenen Fläche bleibt es bei beiden Arten eine Linie; ohne `exact` (ältere Dateien)
/// rechnet der Mantel wie bisher nur die Vorderseite als Spline.
#[test]
fn an_exact_axis_on_a_plane_is_a_line_and_old_projections_keep_their_curves() {
    let mut d = Document::new();
    let (cylinder, _) = mantles(&mut d);
    let (_, top) = big_box(&mut d);
    let axis = CurveSource::OriginAxis(planora_feature::planes::StdAxis::X);
    let mut spec = axis_spec(axis, top);
    spec.exact = true;
    let (a, b) = (DVec3::new(1.75, 0.0, 20.0), DVec3::new(22.5, 0.0, 20.0));
    for kind in [
        ProjectType::ClosestPoint,
        ProjectType::AlongVector(DVec3::Z),
    ] {
        spec.kind = kind;
        let got = run(&d, &spec).unwrap();
        assert!(got.len() == 1 && is_segment(&got[0], a, b), "{got:?}");
    }

    let across = axis_in_front(&mut d, (-35.0, 30.0), (35.0, 30.0));
    let spec = SurfaceProjection {
        kind: ProjectType::AlongVector(DVec3::Y),
        ..axis_spec(across, cylinder)
    };
    let got = run(&d, &spec).unwrap();
    let [Included::Spline { .. }] = got.as_slice() else {
        panic!("ein Spline erwartet: {got:?}")
    };
    assert!(samples(&got[0]).iter().all(|p| p.y < 1e-3), "nur vorn");
}
