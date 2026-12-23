//! Schritt „Schale“ im Zusammenspiel (TP 13 Etappe 1): Formeln, verlorene und nachgeführte
//! Bezüge, Folgeschritte, Rückgängig. Sollwerte: Entwurf TP 13 §9.

use planora_feature::*;
use planora_kernel::blend::topo::{edge_uses, face_name};
use planora_kernel::{BoolOp, Solid, Surface, validate};
use planora_math::{DVec2, DVec3, Frame, Tolerance};
use planora_sketch::model::Sketch;

fn volume(s: &Solid) -> f64 {
    validate(s).unwrap();
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn result(feature: FeatureId) -> BodyRef {
    BodyRef { feature, index: 0 }
}

fn volume_of(d: &Document, id: FeatureId) -> f64 {
    assert_eq!(d.feature(id).unwrap().status, FeatureStatus::Ok);
    volume(d.body(result(id)).unwrap())
}

fn assert_close(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want, "{got}, erwartet {want}");
}

/// Quader 40×30×20.
fn quader(d: &mut Document) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(40.0, 30.0, 20.0),
        origin: DVec3::ZERO,
    };
    result(d.add_feature("Quader 1", kind).unwrap())
}

/// Bezug auf die Fläche mit `test(Herkunftsname, Trägerfläche)`.
fn face(d: &Document, body: BodyRef, test: impl Fn(&str, &Surface) -> bool) -> FaceRef {
    let s = d.body(body).unwrap();
    let mut hits = s
        .faces
        .iter()
        .filter(|(id, f)| test(&face_name(s, *id), &f.surface));
    let (id, _) = hits.next().expect("keine Fläche");
    assert!(hits.next().is_none(), "nicht eindeutig");
    FaceRef::from_face(s, id, &Tolerance::default()).unwrap()
}

/// Bezug auf die ebene Fläche bei `x`.
fn face_at_x(d: &Document, body: BodyRef, x: f64) -> FaceRef {
    face(d, body, |_, s| {
        let n = s.normal(0.0, 0.0);
        matches!(s, Surface::Plane { .. })
            && n.x.abs() > 0.999
            && (s.point(0.0, 0.0).x - x).abs() < 1e-9
    })
}

fn shell(targets: Vec<(BodyRef, Vec<FaceRef>)>, t: f64) -> FeatureKind {
    let target = |(body, faces)| ShellTarget { body, faces };
    FeatureKind::Shell(ShellSpec {
        targets: targets.into_iter().map(target).collect(),
        tangent_chain: true,
        kind: ShellKind::Sharp,
        direction: ShellDirection::Inside,
        inside: t,
        outside: 0.0,
    })
}

/// S1: Quader, oben offen, innen 2 (V 7152).
fn open_box(d: &mut Document) -> (BodyRef, FeatureId) {
    let b = quader(d);
    let top = face(d, b, |n, _| n == "Deckel");
    let f = d
        .add_feature("Schale 1", shell(vec![(b, vec![top])], 2.0))
        .unwrap();
    (b, f)
}

#[test]
fn formula_too_thick_and_back() {
    let mut d = Document::new();
    let wall = d
        .add_parameter("wand", "2 mm", ParamUnit::Length, "")
        .unwrap();
    let b = quader(&mut d);
    let top = face(&d, b, |n, _| n == "Deckel");
    let formulas = [(FieldKey::InnereDicke, "wand".to_string())].into();
    let kind = shell(vec![(b, vec![top])], 2.0);
    let f = d
        .add_feature_with_formulas("Schale 1", kind, formulas)
        .unwrap();
    assert_close(volume_of(&d, f), 7152.0);
    let set = |d: &mut Document, text: &str| {
        let edit = ParamEdit {
            name: "wand".into(),
            formula: text.into(),
            unit: ParamUnit::Length,
            comment: String::new(),
        };
        d.set_parameter(wall, edit).unwrap();
    };
    set(&mut d, "16 mm");
    let too_thick = "Die Wand ist zu dick für „Quader 1“.";
    let status = &d.feature(f).unwrap().status;
    assert!(
        matches!(status, FeatureStatus::Error(m) if m.contains(too_thick)),
        "{status:?}"
    );
    assert_eq!(d.visible_bodies()[0].body, b);
    set(&mut d, "3 mm");
    assert_close(volume_of(&d, f), 24000.0 - 34.0 * 24.0 * 17.0);
    set(&mut d, "2 mm");
    assert_close(volume_of(&d, f), 7152.0);
}

fn sketch_feature(sketch: Sketch, plane: SketchPlane) -> FeatureKind {
    FeatureKind::Sketch(SketchFeature {
        sketch,
        plane,
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    })
}

fn empty_sketch() -> Sketch {
    Sketch::new(Frame::WORLD, "Skizze", Tolerance::default())
}

fn polygon(points: &[(f64, f64)]) -> Sketch {
    let mut s = empty_sketch();
    let ids: Vec<_> = points
        .iter()
        .map(|p| s.add_point(p.0, p.1).unwrap())
        .collect();
    for (i, a) in ids.iter().enumerate() {
        s.add_line(*a, ids[(i + 1) % ids.len()]).unwrap();
    }
    s
}

#[test]
fn lost_face_is_an_error() {
    let mut d = Document::new();
    let square = polygon(&[(60.0, 0.0), (80.0, 0.0), (80.0, 20.0), (60.0, 20.0)]);
    let plane = SketchPlane::Standard(StandardPlane::XY);
    let sketch = d
        .add_feature("Skizze 1", sketch_feature(square, plane.clone()))
        .unwrap();
    let block = d
        .add_feature(
            "Extrusion 1",
            FeatureKind::Extrude {
                sketch,
                profiles: ProfileSel::Index(0),
                height: 20.0,
                taper: 0.0,
                options: None,
            },
        )
        .unwrap();
    let other = quader(&mut d);
    let side = face(&d, result(block), |n, _| n == "Wand 4");
    let kind = shell(vec![(result(block), vec![side]), (other, vec![])], 2.0);
    let f = d.add_feature("Schale 1", kind).unwrap();
    assert_eq!(d.feature(f).unwrap().status, FeatureStatus::Ok);

    // Aus dem Quadrat wird ein Dreieck: „Wand 4“ gibt es nicht mehr.
    let triangle = polygon(&[(60.0, 0.0), (80.0, 0.0), (80.0, 20.0)]);
    d.update(sketch, |k| *k = sketch_feature(triangle, plane))
        .unwrap();
    let status = &d.feature(f).unwrap().status;
    assert!(
        matches!(status, FeatureStatus::Error(m) if m.contains("Wand 4")),
        "{status:?}"
    );
    let mut visible: Vec<_> = d.visible_bodies().iter().map(|v| v.body).collect();
    visible.sort_by_key(|b| b.feature.0);
    assert_eq!(visible, vec![result(block), other]);
    assert_close(volume(d.body(other).unwrap()), 24000.0);
}

#[test]
fn sketch_on_inner_wall_stays() {
    let mut d = Document::new();
    let (_, f) = open_box(&mut d);
    let inner = face_at_x(&d, result(f), 2.0);
    let sketch = d
        .add_feature(
            "Skizze 1",
            sketch_feature(empty_sketch(), SketchPlane::OnFace(inner)),
        )
        .unwrap();
    let x = |d: &Document| d.sketch_of(sketch).unwrap().frame().origin.x;
    assert!((x(&d) - 2.0).abs() < 1e-9);
    d.update(f, |k| {
        let FeatureKind::Shell(s) = k else { panic!() };
        s.inside = 3.0;
    })
    .unwrap();
    assert_eq!(d.feature(sketch).unwrap().status, FeatureStatus::Ok);
    assert!((x(&d) - 3.0).abs() < 1e-9, "{}", x(&d));
}

#[test]
fn fillet_on_open_shell() {
    let mut d = Document::new();
    let (_, f) = open_box(&mut d);
    let body = result(f);
    let s = d.body(body).unwrap();
    let edge = s
        .edges
        .iter()
        .find(|(id, e)| {
            let (a, b) = (e.curve.point(e.t0), e.curve.point(e.t1));
            let corner = |p: DVec3| p.truncate().distance(DVec2::ZERO) < 1e-9;
            corner(a) && corner(b) && edge_uses(s, *id).len() == 2
        })
        .unwrap()
        .0;
    let kind = FeatureKind::Verrunden {
        body,
        edges: vec![EdgeRef::from_edge(s, edge, &Tolerance::default()).unwrap()],
        art: BlendArt::Rundung { radius: 1.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 1", kind).unwrap();
    // Eine Viertelrundung nimmt (1 − π/4)·r² auf 20 mm Höhe weg.
    let cut = (1.0 - std::f64::consts::FRAC_PI_4) * 20.0;
    assert_close(volume_of(&d, r), 7152.0 - cut);
}

/// S19: innen 4, oben offen; danach 1 mit der Seite x = 40.
#[test]
fn second_shell() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let top = face(&d, b, |n, _| n == "Deckel");
    let first = d
        .add_feature("Schale 1", shell(vec![(b, vec![top])], 4.0))
        .unwrap();
    let side = face_at_x(&d, result(first), 40.0);
    let second = d
        .add_feature("Schale 2", shell(vec![(result(first), vec![side])], 1.0))
        .unwrap();
    assert_close(volume_of(&d, second), 6136.0);
    assert_eq!(d.body(result(second)).unwrap().faces.len(), 21);
    assert_eq!(
        d.body_display_name(result(second)).as_deref(),
        Some("Quader 1")
    );
}

#[test]
fn cut_through_wall() {
    let mut d = Document::new();
    let (_, f) = open_box(&mut d);
    let tool = d
        .add_feature(
            "Zylinder 1",
            FeatureKind::Cylinder {
                radius: 3.0,
                height: 10.0,
                origin: DVec3::new(20.0, 15.0, -5.0),
            },
        )
        .unwrap();
    let kind = FeatureKind::Boolean {
        target: result(f),
        tool: result(tool),
        op: BoolOp::Difference,
    };
    let cut = d.add_feature("Abziehen 1", kind).unwrap();
    let hole = std::f64::consts::PI * 9.0 * 2.0;
    assert_close(volume_of(&d, cut), 7152.0 - hole);
}

#[test]
fn undo_redo() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let before = d.snapshot();
    let top = face(&d, b, |n, _| n == "Deckel");
    let f = d
        .add_feature("Schale 1", shell(vec![(b, vec![top])], 2.0))
        .unwrap();
    let after = d.snapshot();
    d.restore(before.clone()).unwrap();
    assert!(d.snapshot().same_model(&before));
    assert_eq!(d.visible_bodies()[0].body, b);
    assert_close(volume(d.body(b).unwrap()), 24000.0);
    d.restore(after.clone()).unwrap();
    assert!(d.snapshot().same_model(&after));
    assert_close(volume_of(&d, f), 7152.0);
}

/// Nimmt man einen Körper nachträglich in die Schale auf, folgt ein späteres Verschieben seinem
/// neuen Platz; nach dem Herausnehmen hängt es wieder am Körper selbst. Je eine Änderung.
#[test]
fn body_taken_in_later_keeps_its_later_move() {
    let mut d = Document::new();
    let kind = FeatureKind::Box {
        size: DVec3::splat(20.0),
        origin: DVec3::new(100.0, 0.0, 0.0),
    };
    let b = result(d.add_feature("Quader 2", kind).unwrap());
    let (_, f) = open_box(&mut d);
    let delta = DVec3::new(0.0, 0.0, 100.0);
    let m = d
        .add_feature("Verschieben 1", FeatureKind::Move { body: b, delta })
        .unwrap();
    let start = d.snapshot();
    let edits = d.model_edit_count();
    let moved = |d: &Document| match d.feature(m).unwrap().kind {
        FeatureKind::Move { body, .. } => body,
        _ => unreachable!(),
    };
    let set = |d: &mut Document, with_b: bool| {
        d.update(f, |k| {
            let FeatureKind::Shell(s) = k else {
                unreachable!()
            };
            s.targets.truncate(1);
            if with_b {
                s.targets.push(ShellTarget {
                    body: b,
                    faces: vec![],
                });
            }
        })
        .unwrap();
    };
    set(&mut d, true);
    assert_eq!(d.model_edit_count(), edits + 1, "ein Rückgängig-Schritt");
    assert_eq!(
        moved(&d),
        BodyRef {
            feature: f,
            index: 1
        }
    );
    assert_close(volume_of(&d, m), 8000.0 - 16.0_f64.powi(3));
    let taken = d.snapshot();
    d.restore(start.clone()).unwrap();
    assert_eq!(moved(&d), b);
    assert_close(volume_of(&d, m), 8000.0);
    d.restore(taken.clone()).unwrap();
    assert_close(volume_of(&d, m), 8000.0 - 16.0_f64.powi(3));
    for mut d in [d, Document::from_snapshot(taken, 0.05).unwrap()] {
        set(&mut d, false);
        assert_eq!(moved(&d), b);
        assert_close(volume_of(&d, m), 8000.0);
        assert_close(volume_of(&d, f), 7152.0);
        assert!(d.snapshot().same_content(&start), "wie vor dem Aufnehmen");
    }
}
