//! Konstruktionspunkte als Bezug (TP 7 E2, Task 3): `PointRef::Construction` in Ebenen, Achsen
//! und Punkten ist ein harter Bezug; eingezogen („3D-Geometrie einbeziehen“) oder projiziert
//! („Auf Fläche projizieren“) ist der Punkt ein loser, schwacher Bezug.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature, PointRef};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::*;
use planora_i18n::tr;
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::helpers::Included;
use planora_sketch::model::Sketch;

const EPS: f64 = 1e-6;

fn assert_at(p: DVec3, want: [f64; 3]) {
    assert!(p.distance(DVec3::from_array(want)) < EPS, "{p} ≠ {want:?}");
}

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

fn add_point(d: &mut Document, name: &str, def: PointDef) -> FeatureId {
    let id = d
        .add_feature(name, FeatureKind::Point(PointFeature { def }))
        .unwrap();
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    id
}

/// Drei Konstruktionspunkte A = (0, 0, 20), B = (40, 0, 20) und C = (0, ±30, 20), je Schnitt
/// dreier Ebenen.
fn three_points(d: &mut Document) -> [FeatureId; 3] {
    let z20 = PlaneBase::Plane(offset_plane(d, StandardPlane::XY, 20.0));
    let x40 = PlaneBase::Plane(offset_plane(d, StandardPlane::YZ, 40.0));
    let y30 = PlaneBase::Plane(offset_plane(d, StandardPlane::XZ, 30.0));
    let yz = PlaneBase::Standard(StandardPlane::YZ);
    let xz = PlaneBase::Standard(StandardPlane::XZ);
    let a = add_point(
        d,
        "Punkt 1",
        PointDef::ThreePlanes([z20.clone(), yz.clone(), xz.clone()]),
    );
    let b = add_point(d, "Punkt 2", PointDef::ThreePlanes([z20.clone(), x40, xz]));
    let c = add_point(d, "Punkt 3", PointDef::ThreePlanes([z20, yz, y30]));
    assert_at(d.point_pos(a).unwrap(), [0.0, 0.0, 20.0]);
    assert_at(d.point_pos(b).unwrap(), [40.0, 0.0, 20.0]);
    let pc = d.point_pos(c).unwrap();
    assert!((pc.y.abs() - 30.0).abs() < EPS && pc.x.abs() < EPS && (pc.z - 20.0).abs() < EPS);
    [a, b, c]
}

fn status_text(d: &Document, id: FeatureId) -> FeatureStatus {
    d.feature(id).unwrap().status.clone()
}

#[test]
fn plane_through_three_construction_points() {
    let mut d = Document::new();
    let [a, b, c] = three_points(&mut d);
    let def = PlaneDef::ThreePoints([
        PointRef::Construction(a),
        PointRef::Construction(b),
        PointRef::Construction(c),
    ]);
    let pf = PlaneFeature::new(def.clone());
    let deps = pf.dependencies();
    assert!([a, b, c].iter().all(|p| deps.contains(p)), "{deps:?}");
    let p = d
        .add_feature("Ebene 4", FeatureKind::Plane(PlaneFeature::new(def)))
        .unwrap();
    assert_eq!(status_text(&d, p), FeatureStatus::Ok);
    let f = d.plane_frame(p).unwrap();
    assert_at(f.origin, [0.0, 0.0, 20.0]);
    assert!(f.x.distance(DVec3::X) < EPS, "{}", f.x);
    assert!((f.z.z.abs() - 1.0).abs() < EPS, "{}", f.z);
}

#[test]
fn axis_through_two_construction_points() {
    let mut d = Document::new();
    let [a, b, _] = three_points(&mut d);
    let ax = d
        .add_feature(
            "Achse 1",
            FeatureKind::Axis(AxisFeature {
                def: AxisDef::TwoPoints(PointRef::Construction(a), PointRef::Construction(b)),
            }),
        )
        .unwrap();
    assert_eq!(status_text(&d, ax), FeatureStatus::Ok);
    let deps = d.feature(ax).unwrap().kind.dependencies();
    assert!(deps.contains(&a) && deps.contains(&b), "{deps:?}");
    let line = d.axis_line(ax).unwrap();
    assert_at(line.point, [0.0, 0.0, 20.0]);
    assert!(line.dir.distance(DVec3::X) < EPS, "{}", line.dir);
}

#[test]
fn offset_plane_to_a_construction_point() {
    let mut d = Document::new();
    let [_, b, _] = three_points(&mut d);
    let p = d
        .add_feature(
            "Ebene 4",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::Offset {
                base: PlaneBase::Standard(StandardPlane::YZ),
                distance: 0.0,
                to: Some(PointRef::Construction(b)),
            })),
        )
        .unwrap();
    assert_eq!(status_text(&d, p), FeatureStatus::Ok);
    let f = d.plane_frame(p).unwrap();
    assert!((f.origin.x - 40.0).abs() < EPS, "{}", f.origin);
}

#[test]
fn point_at_a_construction_point() {
    // P3 aus dem Fusion-Abgleich: Punkt „An Scheitelpunkt“ auf einem anderen Konstruktionspunkt.
    let mut d = Document::new();
    let [_, b, _] = three_points(&mut d);
    let p = add_point(
        &mut d,
        "Punkt 4",
        PointDef::AtPoint(PointRef::Construction(b)),
    );
    assert_at(d.point_pos(p).unwrap(), [40.0, 0.0, 20.0]);
    assert_eq!(d.feature(p).unwrap().kind.dependencies(), vec![b]);
}

/// Review Focus 1: Gelöschter, unterdrückter oder fehlerhafter Punkt als Bezug einer Ebene durch
/// drei Punkte. Der Bezug ist hart: Löschen wird verweigert (oder nimmt die Ebene mit),
/// unterdrückt bzw. fehlerhaft wird die Ebene mit dem Namen des Punkts übersprungen.
#[test]
fn a_lost_construction_point_stops_the_dependent_feature() {
    let mut d = Document::new();
    let [a, b, c] = three_points(&mut d);
    let p = d
        .add_feature(
            "Ebene 4",
            FeatureKind::Plane(PlaneFeature::new(PlaneDef::ThreePoints([
                PointRef::Construction(a),
                PointRef::Construction(b),
                PointRef::Construction(c),
            ]))),
        )
        .unwrap();
    assert!(matches!(d.delete(b), Err(FeatureError::HasDependents(_))));
    d.set_suppressed(b, true).unwrap();
    assert_eq!(
        status_text(&d, p),
        FeatureStatus::Skipped(tr!("feature-dep-suppressed", name = "Punkt 2"))
    );
    assert_eq!(d.plane_frame(p), None);
    d.set_suppressed(b, false).unwrap();
    assert_eq!(status_text(&d, p), FeatureStatus::Ok);
    // Der Punkt selbst fällt aus (seine Ebene wird parallel zu einer anderen).
    d.update(b, |k| {
        if let FeatureKind::Point(pf) = k {
            pf.def = PointDef::ThreePlanes([
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::XY),
                PlaneBase::Standard(StandardPlane::XZ),
            ]);
        }
    })
    .unwrap();
    assert!(matches!(status_text(&d, b), FeatureStatus::Error(_)));
    assert_eq!(
        status_text(&d, p),
        FeatureStatus::Skipped(tr!("feature-dep-error", name = "Punkt 2"))
    );
    // Löschen samt Abhängigen nimmt die Ebene mit, ohne Panik.
    let removed = d.delete_with_dependents(b).unwrap();
    assert_eq!(removed, vec![b, p]);
    d.check_invariants().unwrap();
}

/// Eine Kennung, die zu keinem Konstruktionspunkt gehört, ist ein Fehler mit Namen.
#[test]
fn a_construction_ref_to_another_feature_is_an_error() {
    let mut d = Document::new();
    let e = offset_plane(&mut d, StandardPlane::XY, 5.0);
    let p = d
        .add_feature(
            "Punkt 1",
            FeatureKind::Point(PointFeature {
                def: PointDef::AtPoint(PointRef::Construction(e)),
            }),
        )
        .unwrap();
    assert_eq!(d.point_pos(p), None);
    match status_text(&d, p) {
        FeatureStatus::Error(m) => {
            assert!(
                m.contains(&tr!("feature-point-not-point", name = "Ebene")),
                "{m}"
            )
        }
        s => panic!("{s:?}"),
    }
}

fn sketch_kind(sketch: Sketch, copies: Vec<EdgeCopy>) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies,
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

/// Review Focus 4 (Modellseite): Ein einbezogener Konstruktionspunkt liegt richtig und folgt dem
/// Punkt; gelöscht bleibt die Skizze mit Warnung, der Punkt an seiner letzten Lage.
#[test]
fn an_included_construction_point_is_a_weak_reference() {
    let mut d = Document::new();
    let [_, b, _] = three_points(&mut d);
    let r = IncludeRef::ConstructionPoint(b);
    let pieces = included_pieces(&d, d.features().len(), &Frame::WORLD, &r).unwrap();
    assert_eq!(pieces, vec![Included::Point(DVec3::new(40.0, 0.0, 20.0))]);
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let ids = sk.add_included(&pieces[0]).unwrap();
    let copy = EdgeCopy {
        target: CopyTarget::Point(ids.points[0]),
        source: CopySource::Include(r),
        piece: 0,
        of: 1,
    };
    let s = d
        .add_feature("Skizze1", sketch_kind(sk, vec![copy]))
        .unwrap();
    let f = d.feature(s).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert!(f.warning().is_none(), "{:?}", f.warning());
    // Kein harter Bezug: Der Punkt lässt sich löschen, ohne die Skizze mitzunehmen.
    assert!(!f.kind.dependencies().contains(&b));
    // Aber ein schwacher Bezug: Verlauf (Kette der Skizze) und Hervorhebung sehen den Punkt.
    assert!(f.kind.weak_dependencies().contains(&b));
    assert!(f.kind.all_dependencies().contains(&b));
    assert!(d.chain(s).contains(&b), "{:?}", d.chain(s));
    // Der Punkt wandert mit: Punkt 2 neu auf (0, 0, 20) statt (40, 0, 20).
    d.update(b, |k| {
        if let FeatureKind::Point(pf) = k
            && let PointDef::ThreePlanes(planes) = &mut pf.def
        {
            planes[1] = PlaneBase::Standard(StandardPlane::YZ);
        }
    })
    .unwrap();
    let at = |d: &Document| d.sketch_of(s).unwrap().point_xyz(ids.points[0]).unwrap();
    assert_at(at(&d), [0.0, 0.0, 20.0]);
    d.delete(b).unwrap();
    let f = d.feature(s).expect("die Skizze bleibt");
    assert_eq!(f.status, FeatureStatus::Ok);
    let w = f.warning().unwrap_or_default().to_string();
    assert!(
        w.contains(&tr!("feature-sketch-projection-lost", count = 1)),
        "{w}"
    );
    assert_at(at(&d), [0.0, 0.0, 20.0]);
}

/// „Auf Fläche projizieren“ nimmt einen Konstruktionspunkt als Quelle (wie eine Körperecke).
#[test]
fn a_construction_point_projects_onto_a_plane() {
    let mut d = Document::new();
    let [_, b, _] = three_points(&mut d);
    let spec = SurfaceProjection {
        sources: vec![CurveSource::ConstructionPoint(b)],
        faces: vec![FaceTarget::Plane(PlaneId::Standard(StandardPlane::XY))],
        kind: ProjectType::ClosestPoint,
        exact: false,
    };
    let view = DocView::new(&d, d.features().len(), Frame::WORLD);
    let got =
        project_to_surface(&view, &spec, &Tolerance::default(), SURFACE_PROJECT_BUDGET).unwrap();
    assert_eq!(got, vec![Included::Point(DVec3::new(40.0, 0.0, 0.0))]);
    // Als Herkunft einer Kopie ist der Punkt ein schwacher Bezug der Skizze, kein harter.
    let source = CopySource::OnSurface(spec.clone());
    assert_eq!(source.weak_sources(), vec![b]);
    assert!(!source.origins().contains(&b));
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let ids = sk.add_included(&got[0]).unwrap();
    let copy = EdgeCopy {
        target: CopyTarget::Point(ids.points[0]),
        source,
        piece: 0,
        of: 1,
    };
    let kind = sketch_kind(sk, vec![copy]);
    assert!(kind.weak_dependencies().contains(&b));
    assert!(!kind.dependencies().contains(&b));
    let s = d.add_feature("Skizze1", kind).unwrap();
    assert!(d.chain(s).contains(&b));
    // Vor dem Punkt im Verlauf (Stelle 0) ist der Bezug verloren.
    let early = DocView::new(&d, 0, Frame::WORLD);
    assert_eq!(
        project_to_surface(&early, &spec, &Tolerance::default(), SURFACE_PROJECT_BUDGET),
        Err(planora_feature::surface_project::ProjectError::Lost)
    );
}
