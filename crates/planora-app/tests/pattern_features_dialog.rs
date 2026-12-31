//! Objekttyp „Arbeitsschritte“ in den Fenstern „Anordnung“ und „Spiegeln“ (TP 12 E3): Wahl in
//! Zeitleiste und Ansicht, „Berechnen“, Vorschau, Bearbeiten und Abbrechen.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::create_dialog::CreateDialog;
use planora_app::history_bar::{SelectMods, click_step};
use planora_app::keymap::Action;
use planora_app::mirror_dialog::MirrorForm;
use planora_app::pattern_dialog::{ObjectType, PatternForm, PatternSlot};
use planora_app::plane_dialog::PlaneClick;
use planora_app::properties::parameter_rows;
use planora_feature::extrude_options::{BodyOp, ExtrudeOptions, Participants};
use planora_feature::pattern::features::Compute;
use planora_feature::{
    FeatureId, FeatureKind, FeatureStatus, FieldKey, ProfileSel, SketchFeature, SketchPlane,
    StandardPlane,
};
use planora_math::{DVec3, Frame, Tolerance};
use planora_render::{EdgeRef, Pick};
use planora_sketch::Sketch;

const TITLE: &str = "Anordnung";

fn pattern(rig: &mut Rig) -> &mut PatternForm {
    let tab = rig.tab();
    if let Some(CreateDialog::Pattern(f)) = tab.dialog.as_mut() {
        return f;
    }
    let d = tab.feature_dialog.as_mut().expect("Fenster offen");
    d.pattern_form_mut().expect("Anordnung")
}

fn mirror(rig: &mut Rig) -> &mut MirrorForm {
    match rig.tab().dialog.as_mut() {
        Some(CreateDialog::Mirror(f)) => f,
        _ => panic!("Spiegeln nicht offen"),
    }
}

/// Quader 40×30×20 mit einem Loch r = 2 bei (20|15); geliefert werden Skizze und Loch.
fn hole_rig() -> (Rig, FeatureId, FeatureId) {
    let (mut rig, _) = box_rig();
    let s = rig.st();
    let mut sk = Sketch::new(Frame::WORLD, "Skizze", Tolerance::default());
    let c = sk.add_point(20.0, 15.0).unwrap();
    sk.add_circle(c, 2.0).unwrap();
    let refs = sk.profiles().refs;
    let kind = FeatureKind::Sketch(SketchFeature {
        sketch: sk,
        plane: SketchPlane::Standard(StandardPlane::XY),
        copies: vec![],
        formulas: Default::default(),
        text_formulas: Default::default(),
    });
    let sketch = s.document.add_feature("Skizze 1", kind).unwrap();
    let options = ExtrudeOptions {
        op: BodyOp::Cut,
        merge_faces: true,
        merge_whole: false,
        participants: Participants::Auto,
        ..Default::default()
    };
    let kind = FeatureKind::Extrude {
        sketch,
        profiles: ProfileSel::Refs(refs),
        height: 20.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let hole = s.document.add_feature("Loch 1", kind).unwrap();
    s.refresh();
    rig.settle();
    (rig, sketch, hole)
}

fn choose(rig: &mut Rig, step: FeatureId) {
    click_step(rig.st(), step, SelectMods::default());
    rig.settle();
}

fn take_x_edge(rig: &mut Rig) {
    let solid = &rig.st().bodies[0].solid;
    let found = solid.edges.iter().find(|(_, e)| {
        let ends = [e.start, e.end].map(|v| solid.vertices.get(v).unwrap().point);
        let way = ends[1] - ends[0];
        way.length() > 1.0 && way.normalize().dot(DVec3::X).abs() > 0.999
    });
    let edge = found.expect("Kante").0;
    let pick = Pick::Edge(EdgeRef { body: 0, edge });
    rig.st().plane_pick.as_mut().expect("wählt").clicked = Some(PlaneClick::View(pick));
    rig.settle();
}

/// Offenes Fenster mit dem gewählten Loch, zwei Exemplare im Abstand 10 längs x.
fn open() -> (Rig, FeatureId) {
    let (mut rig, _, hole) = hole_rig();
    run_action(&mut rig, Action::PatternRect);
    pattern(&mut rig).set_object_type(ObjectType::Features);
    rig.settle();
    choose(&mut rig, hole);
    pattern(&mut rig).activate(PatternSlot::Axes);
    take_x_edge(&mut rig);
    pattern(&mut rig).set_text(FieldKey::Anzahl1, "2");
    pattern(&mut rig).set_text(FieldKey::Abstand1, "10");
    rig.settle();
    (rig, hole)
}

fn faces(rig: &mut Rig) -> Vec<usize> {
    let bodies = rig.st().bodies.iter();
    bodies.map(|b| b.solid.faces.len()).collect()
}

#[test]
fn a_hole_from_the_timeline_is_repeated_in_one_undo_step() {
    let (mut rig, hole) = open();
    assert_eq!(pattern(&mut rig).steps(), [hole]);
    assert!(rig.st().pattern_grip.is_some(), "Griffe am Loch");
    wait_ready(&mut rig);
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(preview.error(), None);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    let f = rig.st().document.features().last().unwrap().clone();
    assert_eq!(f.status, FeatureStatus::Ok);
    let FeatureKind::Pattern(p) = &f.kind else {
        panic!()
    };
    let set = p.objects.features().unwrap();
    assert_eq!(
        (&set.steps[..], set.compute),
        (&[hole][..], Compute::Adjusted)
    );
    assert_eq!(faces(&mut rig), [8], "ein Körper mit zwei Löchern");
    let rows = parameter_rows(rig.st(), &f.kind);
    for want in [("Objekte", "Loch 1"), ("Berechnen", "Angepasst")] {
        assert!(rows.contains(&(want.0.into(), want.1.into())), "{rows:?}");
    }
}

#[test]
fn a_second_click_removes_and_a_face_stands_for_its_step() {
    let (mut rig, _, hole) = hole_rig();
    run_action(&mut rig, Action::PatternRect);
    pattern(&mut rig).set_object_type(ObjectType::Features);
    rig.settle();
    for want in [&[hole][..], &[], &[hole]] {
        choose(&mut rig, hole);
        assert_eq!(pattern(&mut rig).steps(), want);
    }
    let solid = &rig.st().bodies[0].solid;
    let wall = solid.faces.iter().find(|(_, f)| {
        let tag = f.tag.as_ref();
        tag.is_some_and(|t| t.origin == hole.0)
    });
    let wall = wall.unwrap().0;
    rig.pick(0, wall);
    assert!(pattern(&mut rig).steps().is_empty());
    rig.pick(0, wall);
    assert_eq!(pattern(&mut rig).steps(), [hole]);
    assert_eq!(marked(&mut rig), 1, "die Lochwand leuchtet");
}

#[test]
fn a_sketch_is_refused_with_a_reason() {
    let (mut rig, sketch, _) = hole_rig();
    run_action(&mut rig, Action::PatternRect);
    pattern(&mut rig).set_object_type(ObjectType::Features);
    rig.settle();
    choose(&mut rig, sketch);
    let f = pattern(&mut rig);
    assert!(f.steps().is_empty());
    assert!(f.error().unwrap().contains("nicht anordnen"));
}

#[test]
fn a_step_chosen_before_opening_is_taken_over() {
    let (mut rig, _, hole) = hole_rig();
    choose(&mut rig, hole);
    run_action(&mut rig, Action::PatternCircle);
    let f = pattern(&mut rig);
    assert_eq!(
        (f.object_type(), f.steps()),
        (ObjectType::Features, &[hole][..])
    );
    assert_eq!(f.active(), PatternSlot::Axes);
}

#[test]
fn switching_the_type_clears_and_shows_the_compute_row_only_for_steps() {
    let (mut rig, _) = open();
    let seen = rig.settle();
    assert!(has(&seen, "Berechnen") && has(&seen, "Loch 1"));
    rig.choose(TITLE, "Angepasst", "Identisch");
    assert_eq!(pattern(&mut rig).compute(), Compute::Identical);
    rig.choose(TITLE, "Arbeitsschritte", "Körper");
    let seen = rig.settle();
    assert!(!has(&seen, "Berechnen"));
    assert!(pattern(&mut rig).steps().is_empty());
}

#[test]
fn editing_keeps_the_choice_and_refuses_the_step_itself() {
    let (mut rig, hole) = open();
    pattern(&mut rig).set_compute(Compute::Identical);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let id = rig.st().document.features().last().unwrap().id;
    planora_app::browser::edit(rig.st(), id);
    rig.settle();
    let f = pattern(&mut rig);
    assert_eq!((f.steps(), f.compute()), (&[hole][..], Compute::Identical));
    assert_eq!(f.error(), None);
    assert_eq!(faces(&mut rig), [7], "der Stand vor dem Schritt");
    choose(&mut rig, id);
    let f = pattern(&mut rig);
    assert_eq!(f.steps(), [hole]);
    assert!(f.error().unwrap().contains("davor"));
    pattern(&mut rig).set_text(FieldKey::Anzahl1, "1");
    pattern(&mut rig).set_text(FieldKey::Anzahl1, "2");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(faces(&mut rig), [8]);
}

#[test]
fn changing_the_type_while_editing_ignores_the_edited_step() {
    let (mut rig, _) = box_rig();
    rig.st().selection.add(Pick::Body(0));
    run_action(&mut rig, Action::PatternRect);
    pattern(&mut rig).activate(PatternSlot::Axes);
    take_x_edge(&mut rig);
    pattern(&mut rig).set_text(FieldKey::Abstand1, "60");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let id = rig.st().document.features().last().unwrap().id;
    choose(&mut rig, id);
    planora_app::browser::edit(rig.st(), id);
    rig.settle();
    let title = "„Rechteckige Anordnung 1“ bearbeiten";
    rig.choose(title, "Körper", "Arbeitsschritte");
    rig.settle();
    let f = pattern(&mut rig);
    assert_eq!((f.steps(), f.error()), (&[][..], None));
}

#[test]
fn cancel_leaves_nothing() {
    let (mut rig, _, hole) = hole_rig();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    run_action(&mut rig, Action::PatternRect);
    pattern(&mut rig).set_object_type(ObjectType::Features);
    rig.settle();
    choose(&mut rig, hole);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
}

#[test]
fn mirroring_a_step_has_no_operation() {
    let (mut rig, _, hole) = hole_rig();
    run_action(&mut rig, Action::MirrorBodies);
    mirror(&mut rig).set_object_type(ObjectType::Features);
    rig.settle();
    choose(&mut rig, hole);
    let seen = rig.settle();
    assert!(has(&seen, "Berechnen") && !has(&seen, "Operation"));
    assert_eq!(mirror(&mut rig).steps(), [hole]);
    mirror(&mut rig).activate(planora_app::mirror_dialog::MirrorSlot::Plane);
    // Spiegelebene: die Seite x = 0; das Loch fiele daneben, das meldet die Vorschau.
    let side = face(rig.st(), 0, -DVec3::X);
    rig.pick(0, side);
    for _ in 0..50 {
        rig.settle();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert!(preview.error().is_some(), "keine Kopie trifft");
}

fn wall_of(rig: &mut Rig, step: FeatureId) -> planora_kernel::Id<planora_kernel::Face> {
    let faces = &rig.st().bodies[0].solid.faces;
    let own = |f: &planora_kernel::Face| f.tag.as_ref().is_some_and(|t| t.origin == step.0);
    faces.iter().find(|(_, f)| own(f)).expect("Lochwand").0
}

/// Fenster „Anordnung“ mit der Lochwand als Fläche, zwei Exemplare im Abstand 10 längs x.
fn open_faces() -> Rig {
    let (mut rig, _, hole) = hole_rig();
    run_action(&mut rig, Action::PatternRect);
    pattern(&mut rig).set_object_type(ObjectType::Faces);
    rig.settle();
    let wall = wall_of(&mut rig, hole);
    for want in [1, 0, 1] {
        rig.pick(0, wall);
        let n: usize = pattern(&mut rig)
            .faces()
            .iter()
            .map(|p| p.faces.len())
            .sum();
        assert_eq!(n, want, "ein zweiter Klick nimmt sie heraus");
    }
    rig.settle();
    assert_eq!(marked(&mut rig), 1);
    pattern(&mut rig).activate(PatternSlot::Axes);
    take_x_edge(&mut rig);
    pattern(&mut rig).set_text(FieldKey::Anzahl1, "2");
    pattern(&mut rig).set_text(FieldKey::Abstand1, "10");
    rig.settle();
    rig
}

#[test]
fn a_face_is_repeated_and_can_be_edited() {
    let mut rig = open_faces();
    let seen = rig.settle();
    assert!(has(&seen, "1 Fläche") && !has(&seen, "Berechnen"));
    assert!(rig.st().pattern_grip.is_some(), "Griffe am Loch");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let f = rig.st().document.features().last().unwrap().clone();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert_eq!(faces(&mut rig), [8], "derselbe Körper mit zwei Löchern");
    let rows = parameter_rows(rig.st(), &f.kind);
    assert!(
        rows.contains(&("Objekte".into(), "1 Fläche".into())),
        "{rows:?}"
    );
    planora_app::browser::edit(rig.st(), f.id);
    rig.settle();
    assert_eq!(faces(&mut rig), [7], "der Stand vor dem Schritt");
    let form = pattern(&mut rig);
    assert_eq!(
        (form.object_type(), form.error()),
        (ObjectType::Faces, None)
    );
    form.set_text(FieldKey::Anzahl1, "1");
    pattern(&mut rig).set_text(FieldKey::Abstand1, "8");
    pattern(&mut rig).set_text(FieldKey::Anzahl1, "2");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(faces(&mut rig), [8]);
}

#[test]
fn all_three_compute_options_are_offered_for_steps() {
    let (mut rig, _) = open();
    rig.choose(TITLE, "Angepasst", "Optimiert");
    assert_eq!(pattern(&mut rig).compute(), Compute::Optimized);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let f = rig.st().document.features().last().unwrap().clone();
    assert_eq!(f.status, FeatureStatus::Ok);
    assert_eq!(faces(&mut rig), [8]);
    let rows = parameter_rows(rig.st(), &f.kind);
    assert!(rows.contains(&("Berechnen".into(), "Optimiert".into())));
}

#[test]
fn faces_in_the_mirror_window() {
    let (mut rig, _, hole) = hole_rig();
    run_action(&mut rig, Action::MirrorBodies);
    rig.settle();
    rig.choose("Spiegeln", "Körper", "Flächen");
    let wall = wall_of(&mut rig, hole);
    rig.pick(0, wall);
    let seen = rig.settle();
    assert!(!has(&seen, "Berechnen") && !has(&seen, "Operation"));
    assert_eq!(mirror(&mut rig).faces().len(), 1);
    rig.choose("Spiegeln", "Flächen", "Arbeitsschritte");
    assert!(mirror(&mut rig).faces().is_empty());
}

/// Fehlt der Körper der Flächen, heilt eine neue Wahl den Schritt.
#[test]
fn picking_the_faces_again_heals_a_lost_body() {
    use planora_feature::pattern::layout::{Spread, Way};
    use planora_feature::pattern::step::*;
    use planora_feature::planes::{AxisRef, StdAxis};
    use planora_feature::{BodyRef, FacePick, FaceRef};
    let (mut rig, _) = box_rig();
    let doc = &mut rig.st().document;
    let row = |axis, count, value| Row {
        axis,
        count,
        value,
        spread: Spread::Spacing,
        way: Way::One,
    };
    let step = |objects, axis, count, value| {
        FeatureKind::Pattern(Box::new(PatternStep {
            objects,
            layout: PatternLayout::Rect {
                first: row(Some(AxisRef::Standard(axis)), count, value),
                second: row(None, 1.0, 0.0),
            },
            suppressed: vec![],
            names: Default::default(),
        }))
    };
    let cube = BodyRef {
        feature: doc.features()[0].id,
        index: 0,
    };
    let kind = step(vec![cube].into(), StdAxis::X, 3.0, 100.0);
    let copies = doc.add_feature("Reihe", kind).unwrap();
    let body = BodyRef {
        feature: copies,
        index: 0,
    };
    let solid = doc.body(body).unwrap();
    let tol = Tolerance::default();
    let all = solid.faces.iter();
    let picks = vec![FacePick {
        body,
        faces: all
            .map(|(f, _)| FaceRef::from_face(solid, f, &tol).unwrap())
            .collect(),
    }];
    let kind = step(PlacedObjects::Faces(picks), StdAxis::Y, 2.0, 100.0);
    let id = doc.add_feature("Flächen", kind).unwrap();
    assert_eq!(doc.feature(id).unwrap().status, FeatureStatus::Ok);
    doc.update(copies, |k| {
        if let FeatureKind::Pattern(p) = k {
            p.suppressed = vec![[1, 0]];
        }
    })
    .unwrap();
    let status = |rig: &mut Rig| rig.st().document.feature(id).unwrap().status.clone();
    assert!(matches!(status(&mut rig), FeatureStatus::Error(_)));
    rig.st().refresh();
    rig.settle();
    planora_app::browser::edit(rig.st(), id);
    rig.settle();
    // Typ hin und her: leert die Wahl.
    pattern(&mut rig).set_object_type(ObjectType::Bodies);
    pattern(&mut rig).set_object_type(ObjectType::Faces);
    rig.settle();
    let bodies = &rig.st().bodies;
    let at = bodies.iter().position(|b| b.source.feature == copies);
    let at = at.expect("die übrige Kopie");
    let ids: Vec<_> = rig.st().bodies[at]
        .solid
        .faces
        .iter()
        .map(|(f, _)| f)
        .collect();
    for f in ids {
        rig.pick(at, f);
    }
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(status(&mut rig), FeatureStatus::Ok);
}
