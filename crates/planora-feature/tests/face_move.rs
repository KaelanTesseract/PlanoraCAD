//! Schritt „Flächen verschieben“ (TP 13). Sollwerte: Messung in Fusion vom 2026-12-25.

use planora_feature::planes::{AxisRef, PointRef, StdAxis};

use planora_feature::*;
use planora_kernel::Solid;
use planora_kernel::blend::topo::face_name;
use planora_math::{DQuat, DVec3, Frame, Tolerance};
use planora_sketch::Sketch;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn volume(s: &Solid) -> f64 {
    planora_measure::mass_properties(s, 1e-9, &|| false)
        .unwrap()
        .volume
}

fn block(d: &mut Document, name: &str, size: DVec3, x: f64) -> BodyRef {
    let origin = v(x, 0.0, 0.0);
    let kind = FeatureKind::Box { size, origin };
    let feature = d.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

fn quader(d: &mut Document) -> BodyRef {
    block(d, "Quader 1", v(40.0, 30.0, 20.0), 0.0)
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

/// Die Kante des Körpers, auf der beide Punkte liegen.
fn edge(d: &Document, body: BodyRef, p: DVec3, q: DVec3) -> EdgeRef {
    let s = d.body(body).unwrap();
    let ends = |e: &planora_kernel::Edge| (s.vertices[e.start].point, s.vertices[e.end].point);
    let hit = |(a, b): (DVec3, DVec3)| {
        a.distance(p) + b.distance(q) < 1e-6 || a.distance(q) + b.distance(p) < 1e-6
    };
    let (id, _) = s.edges.iter().find(|(_, e)| hit(ends(e))).unwrap();
    EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap()
}

fn corner(d: &Document, body: BodyRef, p: DVec3) -> SnapRef {
    let s = d.body(body).unwrap();
    let hit = |i| s.vertices[i].point.distance(p) < 1e-6;
    let found = s.edges.iter().find(|(_, e)| hit(e.start) || hit(e.end));
    let (id, e) = found.unwrap();
    SnapRef::Point(PointRef::EdgeEnd {
        edge: EdgeRef::from_edge(s, id, &Tolerance::default()).unwrap(),
        end: hit(e.end),
    })
}

fn by(x: f64, y: f64, z: f64) -> Motion {
    Motion::Translate {
        space: Space::Component,
        delta: v(x, y, z),
    }
}

fn moving(picks: Vec<FacePick>, motion: Motion) -> FeatureKind {
    FeatureKind::MoveFaces(MoveFacesSpec { picks, motion })
}

fn add(d: &mut Document, picks: Vec<FacePick>, motion: Motion) -> FeatureId {
    d.add_feature("Verschieben 1", moving(picks, motion))
        .unwrap()
}

fn volumes(d: &Document, id: FeatureId) -> Vec<f64> {
    let status = &d.feature(id).unwrap().status;
    assert_eq!(*status, FeatureStatus::Ok);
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

fn visible(d: &Document) -> Vec<BodyRef> {
    d.visible_bodies().iter().map(|b| b.body).collect()
}

fn failed(d: &Document, id: FeatureId) -> String {
    match &d.feature(id).unwrap().status {
        FeatureStatus::Error(m) => m.clone(),
        s => panic!("kein Fehler: {s:?}"),
    }
}

#[test]
fn top_moves_up() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Deckel")];
    assert_eq!(
        moving(picks.clone(), by(0.0, 0.0, 5.0)).label(),
        "Verschieben"
    );
    let f = add(&mut d, picks, by(0.0, 0.0, 5.0));
    assert_close(&volumes(&d, f), &[30000.0]);
    // In der eigenen Ebene ändert sich der Körper nicht, und es ist kein Fehler (W1b, Z10).
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Deckel")];
    let f = add(&mut d, picks, by(5.0, 0.0, 0.0));
    assert_close(&volumes(&d, f), &[24000.0]);
}

#[test]
fn faces_of_two_bodies() {
    let mut d = Document::new();
    let a = quader(&mut d);
    let b = block(&mut d, "Quader 2", v(40.0, 30.0, 10.0), 100.0);
    let picks = vec![pick(&d, b, "Deckel"), pick(&d, a, "Deckel")];
    let f = add(&mut d, picks, by(0.0, 0.0, 5.0));
    assert_close(&volumes(&d, f), &[18000.0, 30000.0]);
}

#[test]
fn one_impossible_body_fails_the_step() {
    let mut d = Document::new();
    let a = quader(&mut d);
    let b = block(&mut d, "Quader 2", v(40.0, 30.0, 10.0), 100.0);
    let picks = vec![pick(&d, a, "Deckel"), pick(&d, b, "Deckel")];
    let f = add(&mut d, picks, by(0.0, 0.0, -15.0));
    failed(&d, f);
    assert_eq!(visible(&d), vec![a, b]);
    for (r, want) in [(a, 24000.0), (b, 12000.0)] {
        assert_close(&[volume(d.body(r).unwrap())], &[want]);
    }
}

#[test]
fn every_motion_moves_a_face() {
    let turned = 24000.0 + 1200.0 * 20.0 * 10f64.to_radians().tan();
    type Make = fn(&Document, BodyRef) -> Motion;
    let cases: Vec<(&str, Make, f64)> = vec![
        (
            "Frei",
            |_, _| Motion::Free {
                rotation: DQuat::IDENTITY,
                translation: v(1.0, 2.0, 5.0),
            },
            30000.0,
        ),
        (
            "Entlang",
            |d, b| {
                let e = edge(d, b, v(0.0, 0.0, 0.0), v(0.0, 0.0, 20.0));
                let line = LineRef::Axis(AxisRef::Edge(e.clone()));
                let s = d.body(b).unwrap();
                let up = line.resolve(d, &[s], &Tolerance::default()).unwrap().1.z;
                Motion::Along {
                    dir: DirRef::Axis(AxisRef::Edge(e)),
                    distance: 4.0 * up,
                }
            },
            28800.0,
        ),
        (
            "Drehen",
            |_, _| Motion::Rotate {
                axis: LineRef::Axis(AxisRef::Standard(StdAxis::Y)),
                angle_deg: 0.0,
            },
            0.0,
        ),
        (
            "Punkt zu Punkt",
            |d, b| Motion::PointToPoint {
                from: corner(d, b, DVec3::ZERO),
                to: corner(d, b, v(0.0, 0.0, 20.0)),
            },
            48000.0,
        ),
        (
            "Punkt zu Position",
            |d, b| Motion::PointToPosition {
                point: corner(d, b, v(0.0, 0.0, 20.0)),
                space: Space::Component,
                position: v(0.0, 0.0, 26.0),
            },
            31200.0,
        ),
    ];
    for (name, make, want) in cases {
        let mut d = Document::new();
        let b = quader(&mut d);
        let picks = vec![pick(&d, b, "Deckel")];
        let mut motion = make(&d, b);
        let mut want = want;
        if let Motion::Rotate { axis, angle_deg } = &mut motion {
            // Um die Oberkante bei x = 0: Der Deckel kippt, das Volumen wächst oder schrumpft.
            let e = edge(&d, b, v(0.0, 0.0, 20.0), v(0.0, 30.0, 20.0));
            let s = d.body(b).unwrap();
            let line = LineRef::Axis(AxisRef::Edge(e));
            let (_, dir) = line.resolve(&d, &[s], &Tolerance::default()).unwrap();
            *axis = line;
            *angle_deg = -10.0 * dir.y;
            want = turned;
        }
        let f = add(&mut d, picks, motion);
        let got = volumes(&d, f);
        assert!((got[0] - want).abs() < 1e-6 * want, "{name}: {got:?}");
    }
}

#[test]
fn motion_reads_the_state_before_the_step() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Deckel")];
    let axis = edge(&d, b, v(0.0, 0.0, 20.0), v(0.0, 30.0, 20.0));
    let motion = Motion::Rotate {
        axis: LineRef::Axis(AxisRef::Edge(axis)),
        angle_deg: 10.0,
    };
    let f = add(&mut d, picks, motion);
    let first = volumes(&d, f);
    for _ in 0..2 {
        d.update(f, |_| {}).unwrap();
        d.recompute();
        assert_eq!(volumes(&d, f), first);
    }
}

#[test]
fn align_and_no_motion_are_refused() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Deckel")];
    let align = Motion::Align {
        from: AlignRef::Face(face(&d, b, "Deckel")),
        to: AlignRef::Face(face(&d, b, "Boden")),
        flip: false,
        quarter_turns: 0,
    };
    for (motion, key) in [
        (align, "feature-move-faces-align"),
        (by(0.0, 0.0, 0.0), "feature-move-faces-still"),
    ] {
        let f = add(&mut d, picks.clone(), motion);
        assert!(failed(&d, f).contains(&planora_i18n::t(key)));
        d.delete(f).unwrap();
    }
    let f = add(&mut d, vec![], by(0.0, 0.0, 5.0));
    assert!(failed(&d, f).contains(&planora_i18n::t("feature-face-edit-no-face")));
    d.delete(f).unwrap();
    let f = add(&mut d, picks, by(0.0, 0.0, 1e12));
    failed(&d, f);
}

/// Skizze auf der verschobenen Fläche und Rundung an ihrer Kante gehen mit.
#[test]
fn later_steps_follow() {
    let mut d = Document::new();
    let b = quader(&mut d);
    let picks = vec![pick(&d, b, "Deckel")];
    let f = add(&mut d, picks, by(0.0, 0.0, 5.0));
    let body = BodyRef {
        feature: f,
        index: 0,
    };
    let sketch = FeatureKind::Sketch(SketchFeature {
        sketch: Sketch::new(Frame::WORLD, "Skizze", Tolerance::default()),
        plane: SketchPlane::OnFace(face(&d, body, "Deckel")),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = d.add_feature("Skizze 1", sketch).unwrap();
    let kind = FeatureKind::Verrunden {
        body,
        edges: vec![edge(&d, body, v(0.0, 0.0, 25.0), v(40.0, 0.0, 25.0))],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: true,
    };
    let r = d.add_feature("Rundung 1", kind).unwrap();
    let cut = (1.0 - std::f64::consts::FRAC_PI_4) * 4.0 * 40.0;
    let z = |d: &Document| d.sketch_of(sketch).unwrap().frame().origin.z;
    assert_close(&volumes(&d, r), &[30000.0 - cut]);
    assert!((z(&d) - 25.0).abs() < 1e-9);
    d.update(f, |k| {
        let FeatureKind::MoveFaces(s) = k else {
            unreachable!()
        };
        s.motion = by(0.0, 0.0, 8.0);
    })
    .unwrap();
    assert!((z(&d) - 28.0).abs() < 1e-9, "{}", z(&d));
    assert_close(&volumes(&d, r), &[33600.0 - cut]);
}

/// Name und Kennung des Körpers bleiben, und das Ende der einen Kette braucht den anderen nicht.
#[test]
fn body_keeps_its_place() {
    let mut d = Document::new();
    let a = quader(&mut d);
    let b = block(&mut d, "Quader 2", v(40.0, 30.0, 10.0), 100.0);
    let (keys, names) = (
        [d.body_key(a), d.body_key(b)],
        [d.body_display_name(a), d.body_display_name(b)],
    );
    let picks = vec![pick(&d, a, "Deckel"), pick(&d, b, "Deckel")];
    let f = add(&mut d, picks, by(0.0, 0.0, 5.0));
    let of = |index| BodyRef { feature: f, index };
    assert_eq!(keys, [d.body_key(of(0)), d.body_key(of(1))]);
    assert_eq!(
        names,
        [d.body_display_name(of(0)), d.body_display_name(of(1))]
    );
    assert_eq!(visible(&d), vec![of(0), of(1)]);
}

/// Der Bezug an einem anderen Körper zählt als Vorgänger: Er lässt sich nicht dahinter schieben.
#[test]
fn a_reference_on_another_body_is_a_parent() {
    let mut d = Document::new();
    let a = quader(&mut d);
    let b = block(&mut d, "Quader 2", v(40.0, 30.0, 10.0), 100.0);
    let picks = vec![pick(&d, a, "Deckel")];
    let motion = Motion::PointToPoint {
        from: corner(&d, b, v(100.0, 0.0, 0.0)),
        to: corner(&d, b, v(100.0, 0.0, 10.0)),
    };
    let f = add(&mut d, picks, motion);
    assert_close(&volumes(&d, f), &[36000.0]);
    assert!(
        d.feature(f)
            .unwrap()
            .kind
            .dependencies()
            .contains(&b.feature)
    );
    let e = d.check_move(&[b.feature], DropTarget::End, DropGroup::Outside);
    assert!(e.is_err());
    d.update(b.feature, |k| {
        let FeatureKind::Box { size, .. } = k else {
            unreachable!()
        };
        size.z = 5.0;
    })
    .unwrap();
    assert_close(&volumes(&d, f), &[30000.0]);
}

/// Formeln dürfen jedes Vorzeichen haben, bei Flächen wie bei Körpern.
#[test]
fn formulas_drive_the_motion() {
    use FieldKey::{Abstand, Winkel, Z};
    let along = |distance| Motion::Along {
        dir: DirRef::Axis(AxisRef::Standard(StdAxis::Z)),
        distance,
    };
    let about = |angle_deg| Motion::Rotate {
        axis: LineRef::Axis(AxisRef::Standard(StdAxis::Z)),
        angle_deg,
    };
    let steps = [
        (by(0.0, 0.0, 1.0), Z, "weg", 18000.0),
        (along(1.0), Abstand, "weg", 18000.0),
        (about(1.0), Winkel, "w", 24000.0),
    ];
    for (motion, key, text, want) in steps {
        let mut d = Document::new();
        d.add_parameter("weg", "-5 mm", ParamUnit::Length, "")
            .unwrap();
        d.add_parameter("w", "-0,5", ParamUnit::Angle, "").unwrap();
        let b = quader(&mut d);
        let whole = FeatureKind::MoveBodies(BodyMove {
            bodies: vec![b],
            motion: motion.clone(),
        });
        let faces = moving(vec![pick(&d, b, "Deckel")], motion);
        for (kind, want) in [(faces, want), (whole, 24000.0)] {
            assert_eq!(field_keys(&kind).last(), Some(&key));
            let formulas = [(key, text.to_string())].into();
            let f = d.add_feature_with_formulas("V", kind, formulas).unwrap();
            assert_close(&volumes(&d, f), &[want]);
            d.delete(f).unwrap();
        }
    }
}
