//! „Verschieben“ nachträglich ändern (TP 9 E1, O11): Spätere Schritte folgen dem Körper, nicht
//! seinem Platz; ein alter Schritt bleibt ein alter, solange er das Ergebnis schreiben kann.

use planora_feature::planes::{AxisRef, StdAxis};
use planora_feature::spun_profile::{SpunAxis, SpunSelection, SpunSpec};
use planora_feature::*;
use planora_kernel::{BoolOp, Curve};
use planora_material::builtin_appearance;
use planora_math::{DQuat, DVec3, Tolerance};
use planora_sketch::{CurveId, Sketch};

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn body(feature: FeatureId, index: usize) -> BodyRef {
    BodyRef { feature, index }
}

fn add_box(d: &mut Document, name: &str, x: f64) -> BodyRef {
    let kind = FeatureKind::Box {
        size: v(40.0, 30.0, 20.0),
        origin: v(x, 0.0, 0.0),
    };
    body(d.add_feature(name, kind).unwrap(), 0)
}

/// „A“, „B“ und „C“ nebeneinander, je 100 weiter in X.
fn three_boxes() -> (Document, [BodyRef; 3]) {
    let mut d = Document::new();
    let bodies = [("A", 0.0), ("B", 100.0), ("C", 200.0)].map(|(n, x)| add_box(&mut d, n, x));
    (d, bodies)
}

fn by_x(bodies: &[BodyRef], x: f64) -> BodyMove {
    BodyMove {
        bodies: bodies.to_vec(),
        motion: Motion::Translate {
            space: Space::Component,
            delta: v(x, 0.0, 0.0),
        },
    }
}

fn add_move(d: &mut Document, bodies: &[BodyRef]) -> FeatureId {
    let kind = FeatureKind::MoveBodies(by_x(bodies, 5.0));
    d.add_feature("Verschieben 1", kind).unwrap()
}

fn edit(d: &mut Document, id: FeatureId, new: BodyMove) {
    d.edit_move(id, new, Formulas::new(), &[]).unwrap();
    d.check_invariants().unwrap();
}

fn fillet(d: &mut Document, r: BodyRef) -> FeatureId {
    let s = d.body(r).unwrap();
    let line = s
        .edges
        .iter()
        .find(|(_, e)| matches!(e.curve, Curve::Line { .. }));
    let edge = EdgeRef::from_edge(s, line.unwrap().0, &Tolerance::default()).unwrap();
    let kind = FeatureKind::Verrunden {
        body: r,
        edges: vec![edge],
        art: BlendArt::Rundung { radius: 2.0 },
        tangentenkette: false,
    };
    d.add_feature("Rundung", kind).unwrap()
}

/// Der eine Körper, den der Schritt `id` bearbeitet.
fn input(d: &Document, id: FeatureId) -> BodyRef {
    d.body_refs_of(id)[0]
}

fn lo_x(d: &Document, r: BodyRef) -> f64 {
    let s = d.body(r).unwrap();
    s.vertices
        .iter()
        .fold(f64::INFINITY, |m, (_, p)| m.min(p.point.x))
}

#[track_caller]
fn all_ok(d: &Document) {
    for f in d.features() {
        assert_eq!(f.status, FeatureStatus::Ok, "{}", f.name);
        assert_eq!(f.warning(), None, "{}", f.name);
    }
}

#[test]
fn later_steps_follow_the_body_when_another_leaves() {
    let (mut d, [a, b, _]) = three_boxes();
    let m = add_move(&mut d, &[a, b]);
    let on_a = fillet(&mut d, body(m, 0));
    let on_b = fillet(&mut d, body(m, 1));
    edit(&mut d, m, by_x(&[b], 5.0));
    // B rückt auf den ersten Platz, A liegt wieder wie vor dem Schritt.
    assert_eq!(input(&d, on_b), body(m, 0));
    assert_eq!(input(&d, on_a), a);
    all_ok(&d);
    assert_eq!(d.body_display_name(body(on_a, 0)).as_deref(), Some("A"));
    assert_eq!(d.body_display_name(body(on_b, 0)).as_deref(), Some("B"));
    assert!((lo_x(&d, body(on_a, 0)) - 0.0).abs() < 1e-9);
    assert!((lo_x(&d, body(on_b, 0)) - 105.0).abs() < 1e-9);
}

#[test]
fn a_new_order_changes_no_body() {
    let (mut d, [a, b, _]) = three_boxes();
    let m = add_move(&mut d, &[a, b]);
    let (on_a, on_b) = (fillet(&mut d, body(m, 0)), fillet(&mut d, body(m, 1)));
    edit(&mut d, m, by_x(&[b, a], 5.0));
    assert_eq!((input(&d, on_a), input(&d, on_b)), (body(m, 1), body(m, 0)));
    all_ok(&d);
}

#[test]
fn a_new_body_takes_its_later_steps_along() {
    let (mut d, [a, _, c]) = three_boxes();
    let m = add_move(&mut d, &[a]);
    let on_c = fillet(&mut d, c);
    edit(&mut d, m, by_x(&[c, a], 5.0));
    assert_eq!(input(&d, on_c), body(m, 0));
    all_ok(&d);
    assert!((lo_x(&d, body(on_c, 0)) - 205.0).abs() < 1e-9);
}

/// Ausgetauscht: A geht, C kommt auf seinen Platz.
#[test]
fn a_swapped_body_does_not_inherit_the_steps() {
    let (mut d, [a, _, c]) = three_boxes();
    let m = add_move(&mut d, &[a]);
    let (on_a, on_c) = (fillet(&mut d, body(m, 0)), fillet(&mut d, c));
    edit(&mut d, m, by_x(&[c], 5.0));
    assert_eq!((input(&d, on_a), input(&d, on_c)), (a, body(m, 0)));
    all_ok(&d);
}

/// Boolesche Operation, Kopie, zweites Verschieben und Entfernen tragen je Körperbezüge.
#[test]
fn every_kind_with_a_body_reference_follows() {
    let (mut d, [a, b, c]) = three_boxes();
    let m = add_move(&mut d, &[a, b, c]);
    let copy = d.add_body_copy("Kopie", &[body(m, 1), body(m, 2)]).unwrap();
    let union = FeatureKind::Boolean {
        target: body(m, 1),
        tool: body(copy, 0),
        op: BoolOp::Union,
    };
    let union = d.add_feature("Vereinigen", union).unwrap();
    let second = add_move(&mut d, &[body(m, 2), body(m, 0)]);
    let gone = FeatureKind::RemoveBody {
        body: body(second, 1),
    };
    let gone = d.add_feature("Entfernen", gone).unwrap();
    edit(&mut d, m, by_x(&[c, b], 5.0));
    assert_eq!(d.body_refs_of(copy), [body(m, 1), body(m, 0)]);
    assert_eq!(d.body_refs_of(union), [body(m, 1), body(copy, 0)]);
    assert_eq!(d.body_refs_of(second), [body(m, 0), a]);
    assert_eq!(input(&d, gone), body(second, 1));
    all_ok(&d);
}

/// Schritte hinter dem Marker und unterdrückte Schritte sind nicht berechnet und folgen trotzdem.
#[test]
fn steps_behind_the_marker_and_suppressed_steps_follow() {
    let (mut d, [a, b, _]) = three_boxes();
    let m = add_move(&mut d, &[a, b]);
    let on_a = fillet(&mut d, body(m, 0));
    let on_b = fillet(&mut d, body(m, 1));
    d.set_suppressed(on_a, true).unwrap();
    d.set_marker(3).unwrap();
    edit(&mut d, m, by_x(&[b], 5.0));
    assert_eq!((input(&d, on_a), input(&d, on_b)), (a, body(m, 0)));
    d.set_marker(d.features().len()).unwrap();
    d.set_suppressed(on_a, false).unwrap();
    all_ok(&d);
}

#[test]
fn faces_looks_visibility_and_sets_stay_with_their_body() {
    let (mut d, [a, b, _]) = three_boxes();
    let m = add_move(&mut d, &[a, b]);
    let keys = [d.body_key(body(m, 0)), d.body_key(body(m, 1))];
    let red = builtin_appearance("paint-red").unwrap().clone();
    d.assign_appearance(&[keys[1]], &red);
    let mut eyes = d.visibility().clone();
    eyes.bodies.insert(keys[0]);
    d.set_visibility(eyes);
    // Skizze auf einer Fläche von B.
    let solid = d.body(body(m, 1)).unwrap();
    let tag = solid.faces.iter().find_map(|(id, f)| {
        let up = f.tag.as_ref().is_some_and(|t| t.role.starts_with("Deckel"));
        up.then_some(id)
    });
    let face = FaceRef::from_face(solid, tag.unwrap(), &Tolerance::default()).unwrap();
    let plane = SketchPlane::OnFace(face);
    let sketch = Sketch::new(StandardPlane::XY.frame(), "S", Tolerance::default());
    let sketch = d
        .add_feature(
            "Skizze",
            FeatureKind::Sketch(SketchFeature {
                sketch,
                plane,
                copies: Vec::new(),
                formulas: Default::default(),
                text_formulas: Default::default(),
            }),
        )
        .unwrap();
    let origin = |d: &Document| d.sketch_of(sketch).unwrap().frame().origin;
    let before = origin(&d);
    let items = vec![SetItem::Body(body(m, 0)), SetItem::Body(body(m, 1))];
    let set = d.create_selection_set("Satz", items).unwrap();

    edit(&mut d, m, by_x(&[b], 9.0));
    let (na, nb) = (a, body(m, 0));
    assert_eq!([d.body_key(na), d.body_key(nb)], keys);
    assert_eq!(d.body_appearance(d.body_key(nb)).unwrap().id, red.id);
    assert!(d.body_appearance(d.body_key(na)).is_none());
    assert_eq!((d.body_shown(na), d.body_shown(nb)), (false, true));
    assert_eq!(
        d.selection_sets().get(set).unwrap().items,
        [SetItem::Body(na), SetItem::Body(nb)]
    );
    all_ok(&d);
    assert!((origin(&d) - before - v(4.0, 0.0, 0.0)).length() < 1e-9);
}

/// Ein Drehprofil ganzer Körper hält sie über ihren Körperbezug fest.
#[test]
fn a_spun_profile_follows_its_body() {
    let mut d = Document::new();
    let a = add_box(&mut d, "A", 100.0);
    let shaft = FeatureKind::Cylinder {
        radius: 10.0,
        height: 30.0,
        origin: DVec3::ZERO,
    };
    let b = body(d.add_feature("Welle", shaft).unwrap(), 0);
    let up = |bodies: &[BodyRef]| BodyMove {
        bodies: bodies.to_vec(),
        motion: Motion::Translate {
            space: Space::Component,
            delta: v(0.0, 0.0, 5.0),
        },
    };
    let m = FeatureKind::MoveBodies(up(&[a, b]));
    let m = d.add_feature("Verschieben 1", m).unwrap();
    let spec = SpunSpec {
        selection: SpunSelection::Bodies(vec![body(m, 1)]),
        axis: SpunAxis::Ref(AxisRef::Standard(StdAxis::Z)),
        tolerance: 0.01,
        flip: false,
        project: false,
    };
    let frame = StandardPlane::XZ.frame();
    let mut sketch = Sketch::new(frame, "S", Tolerance::default());
    let p = [0.0, 1.0].map(|x| sketch.add_point(x, 0.0).unwrap());
    let curve: CurveId = sketch.add_line(p[0], p[1]).unwrap();
    let copies = vec![EdgeCopy {
        target: CopyTarget::Curve(curve),
        source: CopySource::SpunProfile(spec),
        piece: 0,
        of: 1,
    }];
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch,
        plane: SketchPlane::Standard(StandardPlane::XZ),
        copies,
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let s = d.add_feature("Profil", kind).unwrap();
    edit(&mut d, m, up(&[b]));
    let FeatureKind::Sketch(sf) = &d.feature(s).unwrap().kind else {
        unreachable!()
    };
    let CopySource::SpunProfile(spec) = &sf.copies[0].source else {
        unreachable!()
    };
    assert_eq!(spec.selection, SpunSelection::Bodies(vec![body(m, 0)]));
}

fn old_move(d: &mut Document, r: BodyRef) -> FeatureId {
    let kind = FeatureKind::Move {
        body: r,
        delta: DVec3::X,
    };
    d.add_feature("Verschieben 1", kind).unwrap()
}

#[test]
fn an_old_step_stays_old_while_it_can_say_the_result() {
    let (mut d, [a, b, _]) = three_boxes();
    let m = old_move(&mut d, a);
    let free = |rotation| BodyMove {
        bodies: vec![b],
        motion: Motion::Free {
            rotation,
            translation: v(1.0, 2.0, 3.0),
        },
    };
    for (new, delta) in [
        (by_x(&[a], 7.0), v(7.0, 0.0, 0.0)),
        (by_x(&[b], 7.0), v(7.0, 0.0, 0.0)),
        (free(DQuat::IDENTITY), v(1.0, 2.0, 3.0)),
        (free(-DQuat::IDENTITY), v(1.0, 2.0, 3.0)),
    ] {
        let r = new.bodies[0];
        edit(&mut d, m, new);
        let want = FeatureKind::Move { body: r, delta };
        assert_eq!(d.feature(m).unwrap().kind, want);
        all_ok(&d);
    }
}

#[test]
fn an_old_step_becomes_a_new_one_in_place() {
    let turn = Motion::Rotate {
        axis: LineRef::Axis(AxisRef::Standard(StdAxis::Z)),
        angle_deg: 90.0,
    };
    let (mut d, [a, b, _]) = three_boxes();
    let m = old_move(&mut d, a);
    let on_a = fillet(&mut d, body(m, 0));
    let new = BodyMove {
        bodies: vec![b, a],
        motion: turn,
    };
    edit(&mut d, m, new.clone());
    let f = &d.features()[3];
    assert_eq!((f.id, f.name.as_str()), (m, "Verschieben 1"));
    assert_eq!(f.kind, FeatureKind::MoveBodies(new));
    assert_eq!(input(&d, on_a), body(m, 1));
    all_ok(&d);
}

#[test]
fn a_rejected_change_leaves_the_document() {
    let (mut d, [a, b, c]) = three_boxes();
    let m = add_move(&mut d, &[a, b]);
    let f = fillet(&mut d, body(m, 1));
    let before = d.snapshot();
    // Ein Körper von hinten, eine kaputte Formel, eine Formel ohne Feld.
    let broken = Formulas::from([(FieldKey::X, "gibtsnicht + 1".to_string())]);
    let foreign = Formulas::from([(FieldKey::Winkel, "90".to_string())]);
    assert_eq!(
        d.edit_move(m, by_x(&[body(f, 0)], 1.0), Formulas::new(), &[])
            .unwrap_err(),
        FeatureError::ForwardReference
    );
    assert!(d.edit_move(m, by_x(&[b], 1.0), broken, &[]).is_err());
    assert!(d.edit_move(m, by_x(&[b], 1.0), foreign, &[]).is_err());
    assert!(
        d.edit_move(f, by_x(&[c], 1.0), Formulas::new(), &[])
            .is_err()
    );
    assert!(d.snapshot().same_content(&before));
}

/// Abwählen und Zurückwählen ergibt wieder dasselbe Dokument.
#[test]
fn leaving_and_coming_back_restores_the_references() {
    let (mut d, [a, b, _]) = three_boxes();
    let m = add_move(&mut d, &[a, b]);
    fillet(&mut d, body(m, 0));
    fillet(&mut d, body(m, 1));
    let before = d.snapshot();
    edit(&mut d, m, by_x(&[b], 5.0));
    assert!(!d.snapshot().same_content(&before));
    edit(&mut d, m, by_x(&[a, b], 5.0));
    assert!(d.snapshot().same_content(&before));
}
