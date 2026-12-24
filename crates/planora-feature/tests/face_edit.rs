//! Schritte „Fläche versetzen“ und „Fläche ersetzen“ (TP 13 Etappe 2). Sollwerte: Entwurf §9.

use planora_feature::planes::{PlaneBase, PlaneDef, PlaneFeature};
use planora_feature::*;
use planora_kernel::Solid;
use planora_kernel::blend::topo::face_name;
use planora_math::{DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn block(d: &mut Document, name: &str, size: DVec3, x: f64) -> BodyRef {
    let origin = DVec3::new(x, 0.0, 0.0);
    let kind = FeatureKind::Box { size, origin };
    let feature = d.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

fn quader(d: &mut Document) -> BodyRef {
    block(d, "Quader 1", DVec3::new(40.0, 30.0, 20.0), 0.0)
}

fn face(d: &Document, body: BodyRef, role: &str) -> FaceRef {
    let s = d.body(body).unwrap();
    let found = s.faces.iter().find(|(id, _)| face_name(s, *id) == role);
    let (id, _) = found.unwrap_or_else(|| panic!("keine Fläche {role}"));
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

fn pick(d: &Document, body: BodyRef, role: &str) -> FacePick {
    FacePick {
        body,
        faces: vec![face(d, body, role)],
    }
}

fn offset(picks: Vec<FacePick>, distance: f64) -> FeatureKind {
    FeatureKind::OffsetFaces(OffsetFacesSpec { picks, distance })
}

fn replace(picks: Vec<FacePick>, target: ReplaceWith) -> FeatureKind {
    FeatureKind::ReplaceFaces(ReplaceFacesSpec {
        picks,
        tangent_chain: true,
        target,
    })
}

fn result(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn volumes(d: &Document, id: FeatureId) -> Vec<f64> {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    (0..)
        .map_while(|index| d.body(BodyRef { feature: id, index }))
        .map(volume)
        .collect()
}

fn assert_close(got: &[f64], want: &[f64]) {
    assert_eq!(got.len(), want.len(), "{got:?}, erwartet {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= 1e-6 * w, "{got:?}, erwartet {want:?}");
    }
}

fn failed(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

/// Eine waagrechte Konstruktionsebene bei z = h.
fn level(d: &mut Document, h: f64) -> FeatureId {
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: h,
        to: None,
    };
    d.add_feature("Ebene 1", FeatureKind::Plane(PlaneFeature::new(def)))
        .unwrap()
}

#[test]
fn two_bodies_one_step() {
    let mut d = Document::new();
    let cube = DVec3::splat(10.0);
    let a = block(&mut d, "A", cube, 0.0);
    let b = block(&mut d, "B", cube, 30.0);
    let kind = offset(vec![pick(&d, a, "Deckel"), pick(&d, b, "Deckel")], 2.0);
    let f = d.add_feature("Fläche versetzen 1", kind).unwrap();
    assert_close(&volumes(&d, f), &[1200.0, 1200.0]);
    assert_eq!(d.visible_bodies().len(), 2);
    assert_eq!(d.feature(f).unwrap().kind.label(), "Fläche versetzen");
}

#[test]
fn zero_is_rejected() {
    let mut d = Document::new();
    let b = quader(&mut d);
    for bad in [
        offset(vec![pick(&d, b, "Deckel")], 0.0),
        offset(vec![], 2.0),
        offset(
            vec![FacePick {
                body: b,
                faces: vec![],
            }],
            2.0,
        ),
        offset(vec![pick(&d, b, "Deckel"), pick(&d, b, "Boden")], 2.0),
    ] {
        let before = d.features().len();
        let f = d.add_feature("Fläche versetzen 1", bad);
        let error = f.is_err()
            || matches!(
                d.feature(f.unwrap()).unwrap().status,
                FeatureStatus::Error(_)
            );
        assert!(error, "Schritt {before}");
    }
}

#[test]
fn formula_to_error_and_back() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let f = d
        .add_feature(
            "Fläche versetzen 1",
            offset(vec![pick(&d, b, "Deckel")], 5.0),
        )
        .unwrap();
    assert_close(&volumes(&d, f), &[30000.0]);
    let set = |d: &mut Document, v: f64| {
        d.update(f, |k| {
            let FeatureKind::OffsetFaces(s) = k else {
                unreachable!()
            };
            s.distance = v;
        })
        .unwrap();
    };
    set(&mut d, -25.0);
    assert!(failed(&d, f).contains(&planora_i18n::t("kernel-face-op-vanished")));
    set(&mut d, -5.0);
    assert_close(&volumes(&d, f), &[18000.0]);
    assert_eq!(
        field_keys(&d.feature(f).unwrap().kind),
        vec![FieldKey::Abstand]
    );
}

#[test]
fn later_step_stays_on_the_offset_face() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let f = d
        .add_feature(
            "Fläche versetzen 1",
            offset(vec![pick(&d, b, "Deckel")], 5.0),
        )
        .unwrap();
    let body = result(f);
    let on_top = offset(vec![pick(&d, body, "Deckel")], 1.0);
    let g = d.add_feature("Fläche versetzen 2", on_top).unwrap();
    assert_close(&volumes(&d, g), &[31200.0]);
    let kind = offset(vec![pick(&d, b, "Deckel")], 8.0);
    d.update(f, |k| *k = kind).unwrap();
    assert_close(&volumes(&d, g), &[34800.0]);
}

#[test]
fn lost_face_is_an_error() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let mut p = pick(&d, b, "Deckel");
    p.faces[0].origin = 999;
    let f = d.add_feature("Fläche versetzen 1", offset(vec![p], 5.0));
    assert!(f.is_err() || !failed(&d, f.unwrap()).is_empty());
}

#[test]
fn target_plane_moves_result_follows() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let e = level(&mut d, 28.0);
    let target = ReplaceWith::Plane(PlaneBase::Plane(e));
    let f = d
        .add_feature(
            "Fläche ersetzen 1",
            replace(vec![pick(&d, b, "Deckel")], target),
        )
        .unwrap();
    assert_close(&volumes(&d, f), &[33600.0]);
    assert_eq!(d.feature(f).unwrap().kind.label(), "Fläche ersetzen");
    assert_eq!(
        d.feature(f).unwrap().kind.dependencies(),
        vec![b.feature, e]
    );
    let def = PlaneDef::Offset {
        base: PlaneBase::Standard(StandardPlane::XY),
        distance: 12.0,
        to: None,
    };
    d.update(e, |k| *k = FeatureKind::Plane(PlaneFeature::new(def)))
        .unwrap();
    assert_close(&volumes(&d, f), &[14400.0]);
}

/// Die Deckfläche eines zweiten Körpers als Ziel; er selbst bleibt, wie er ist.
#[test]
fn target_face_of_another_body() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let plate = d
        .add_feature(
            "Platte",
            FeatureKind::Box {
                size: DVec3::new(60.0, 50.0, 5.0),
                origin: DVec3::new(-5.0, -5.0, 30.0),
            },
        )
        .unwrap();
    let small = block(&mut d, "Klein", DVec3::new(10.0, 10.0, 50.0), 100.0);
    let top = |d: &Document, r| ReplaceWith::Face(face(d, r, "Deckel"));
    let kind = replace(vec![pick(&d, b, "Deckel")], top(&d, result(plate)));
    let f = d.add_feature("Fläche ersetzen 1", kind).unwrap();
    assert_close(&volumes(&d, f), &[42000.0]);
    assert_eq!(d.visible_bodies().len(), 3);
    let kind = replace(vec![pick(&d, b, "Deckel")], top(&d, small));
    d.update(f, |k| *k = kind).unwrap();
    assert!(failed(&d, f).contains(&planora_i18n::t("kernel-face-op-target-too-small")));
}

#[test]
fn undo_is_one_step() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let (before, edits) = (d.snapshot(), d.model_edit_count());
    let f = d
        .add_feature(
            "Fläche versetzen 1",
            offset(vec![pick(&d, b, "Deckel")], 5.0),
        )
        .unwrap();
    assert_eq!(d.model_edit_count(), edits + 1);
    let after = d.snapshot();
    d.restore(before).unwrap();
    assert!(d.feature(f).is_none() && d.visible_bodies()[0].body == b);
    d.restore(after).unwrap();
    assert_close(&volumes(&d, f), &[30000.0]);
}

/// Kommt ein Körper nachträglich in den Schritt, folgt ein späterer Schritt seinem neuen Platz.
#[test]
fn body_references_follow_when_step_edited() {
    let mut d = Document::new();
    let a = quader(&mut d);
    let b = block(&mut d, "B", DVec3::splat(10.0), 60.0);
    let f = d
        .add_feature(
            "Fläche versetzen 1",
            offset(vec![pick(&d, a, "Deckel")], 5.0),
        )
        .unwrap();
    let delta = DVec3::new(0.0, 0.0, 100.0);
    let m = d
        .add_feature("Verschieben 1", FeatureKind::Move { body: b, delta })
        .unwrap();
    let kind = offset(vec![pick(&d, a, "Deckel"), pick(&d, b, "Deckel")], 5.0);
    d.update(f, |k| *k = kind).unwrap();
    let FeatureKind::Move { body, .. } = d.feature(m).unwrap().kind else {
        unreachable!()
    };
    assert_eq!(
        body,
        BodyRef {
            feature: f,
            index: 1
        }
    );
    assert_close(&volumes(&d, m), &[1500.0]);
}

/// Skizze auf der versetzten Fläche und Rundung an ihrer Kante gehen mit (Abstand 5 → 8).
#[test]
fn sketch_and_fillet_stay_on_offset_face() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let kind = offset(vec![pick(&d, b, "Deckel")], 5.0);
    let f = d.add_feature("Fläche versetzen 1", kind).unwrap();
    let body = result(f);
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch: Sketch::new(Frame::WORLD, "Skizze", Tolerance::default()),
        plane: SketchPlane::OnFace(face(&d, body, "Deckel")),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze 1", sketch).unwrap();
    let s = d.body(body).unwrap();
    // Die obere Kante bei y = 0, 40 mm lang.
    let on_edge = |p: DVec3| p.y.abs() < 1e-9 && (p.z - 25.0).abs() < 1e-9;
    let (edge, _) = s
        .edges
        .iter()
        .find(|(_, e)| on_edge(e.curve.point(e.t0)) && on_edge(e.curve.point(e.t1)))
        .unwrap();
    let kind = FeatureKind::Verrunden {
        body,
        edges: vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 1", kind).unwrap();
    let cut = (1.0 - std::f64::consts::FRAC_PI_4) * 4.0 * 40.0;
    let z = |d: &Document| d.sketch_of(sketch).unwrap().frame().origin.z;
    assert_close(&volumes(&d, r), &[30000.0 - cut]);
    assert!((z(&d) - 25.0).abs() < 1e-9);
    d.update(f, |k| {
        let FeatureKind::OffsetFaces(s) = k else {
            unreachable!()
        };
        s.distance = 8.0;
    })
    .unwrap();
    assert_eq!(d.feature(sketch).unwrap().status, FeatureStatus::Ok);
    assert!((z(&d) - 28.0).abs() < 1e-9, "{}", z(&d));
    assert_close(&volumes(&d, r), &[33600.0 - cut]);
}

/// Der Abstand hängt an einem Parameter: zu weit hinein ist ein Fehler, zurück geht es wieder.
#[test]
fn parameter_drives_the_distance() {
    let mut d = Document::new();
    let unit = ParamUnit::Length;
    let p = d.add_parameter("weg", "5 mm", unit, "").unwrap();
    let b = quader(&mut d);
    let kind = offset(vec![pick(&d, b, "Deckel")], 5.0);
    let formulas = [(FieldKey::Abstand, "weg".to_string())].into();
    let f = d
        .add_feature_with_formulas("Fläche versetzen 1", kind, formulas)
        .unwrap();
    let set = |d: &mut Document, text: &str| {
        let edit = ParamEdit {
            name: "weg".into(),
            formula: text.into(),
            unit,
            comment: String::new(),
        };
        d.set_parameter(p, edit).unwrap();
    };
    set(&mut d, "-25 mm");
    assert!(failed(&d, f).contains(&planora_i18n::t("kernel-face-op-vanished")));
    set(&mut d, "-5 mm");
    assert_close(&volumes(&d, f), &[18000.0]);
}
