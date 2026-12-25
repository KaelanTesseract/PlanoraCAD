//! Fenster „Verschieben/Kopieren“ mit „Objekt verschieben: Flächen“ (TP 13): Wahl, Triade,
//! Vorschau am verformten Körper, ein Rückgängig-Schritt, Bearbeiten.

mod common;

use common::window_rig::*;
use egui::{Event, Key, Pos2, Rect, vec2};
use planora_app::keymap::Action;
use planora_app::move_dialog::{
    MoveDialog, MoveDirection, MoveField, MoveObject, MoveSlot, MoveType,
};
use planora_app::move_triad::grip_point;
use planora_app::plane_dialog::PlaneClick;
use planora_app::sketch_triad::{TriadAxis, TriadPart};
use planora_app::state::{AppState, mesh_locked_hint};
use planora_exchange::ExchangeMesh;
use planora_feature::{
    BodyRef, FeatureId, FeatureKind, FeatureStatus, FieldKey, Motion, MoveFacesSpec,
};
use planora_i18n::{DisplayUnit, tr, with_unit};
use planora_kernel::{BoolOp, Face, Id, Surface};
use planora_math::DVec3;
use planora_render::{FaceRef, Pick};

const Z: FieldKey = FieldKey::Z;

trait MoveRig {
    fn d(&mut self) -> &MoveDialog;
    fn edit(&mut self, change: impl FnOnce(&mut MoveDialog, &AppState));
    fn set(&mut self, key: FieldKey, text: &str);
    fn click_at(&mut self, body: usize, face: Id<Face>, at: DVec3);
    fn step(&mut self) -> (FeatureId, MoveFacesSpec);
}

impl MoveRig for Rig {
    fn d(&mut self) -> &MoveDialog {
        self.st().move_dialog.as_ref().expect("Fenster offen")
    }

    fn edit(&mut self, change: impl FnOnce(&mut MoveDialog, &AppState)) {
        let mut d = self.st().move_dialog.take().expect("Fenster offen");
        change(&mut d, self.st());
        self.st().move_dialog = Some(d);
        self.settle();
    }

    fn set(&mut self, key: FieldKey, text: &str) {
        self.edit(|d, s| d.set_text(s, key, text));
    }

    fn click_at(&mut self, body: usize, face: Id<Face>, at: DVec3) {
        let wahl = self.st().plane_pick.as_mut().expect("Wahlmodus");
        wahl.clicked = Some(PlaneClick::View(Pick::Face(FaceRef { body, face })));
        wahl.hit = Some(at);
        self.settle();
    }

    fn step(&mut self) -> (FeatureId, MoveFacesSpec) {
        let f = self.st().document.features().last().unwrap().clone();
        assert_eq!(f.status, FeatureStatus::Ok);
        match f.kind {
            FeatureKind::MoveFaces(s) => (f.id, s),
            k => panic!("{k:?}"),
        }
    }
}

fn faces(rig: &mut Rig) {
    rig.edit(|d, s| d.set_object(s, MoveObject::Faces));
}

fn open_rig() -> (Rig, BodyRef) {
    let (mut rig, b) = box_rig();
    run_action(&mut rig, Action::MoveCopy);
    faces(&mut rig);
    (rig, b)
}

/// Fenster mit gewähltem Deckel, Typ „Maßlich“.
fn lid_rig() -> (Rig, BodyRef) {
    let (mut rig, b) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.edit(|d, s| d.set_type(s, MoveType::Translate));
    (rig, b)
}

/// Schritt „Deckel +5“ samt offenem Fenster zum Bearbeiten.
fn edit_rig() -> (Rig, BodyRef, FeatureId) {
    let (mut rig, b) = lid_rig();
    rig.set(Z, "5");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let (id, _) = rig.step();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    (rig, b, id)
}

fn top_of(rig: &mut Rig, body: usize) -> f64 {
    bounds(rig.st(), body).1.z
}

fn undo_len(rig: &mut Rig) -> usize {
    rig.tab().history().undo_len()
}

fn preview_top(rig: &mut Rig) -> f64 {
    wait_ready(rig);
    let p = rig.st().extrude_preview.as_ref().expect("Vorschau");
    assert_eq!(p.error(), None);
    mesh_top(p.marks())
}

#[test]
fn object_row_offers_bodies_and_faces() {
    assert_eq!(MoveObject::ALL, [MoveObject::Bodies, MoveObject::Faces]);
    let (mut rig, _) = box_rig();
    run_action(&mut rig, Action::MoveCopy);
    assert_eq!(rig.d().object(), MoveObject::Bodies);
    assert_eq!(rig.d().fields()[0], MoveField::Object);
    let seen = rig.settle();
    assert!(has(&seen, "Objekt verschieben") && has(&seen, "Körper"));
    faces(&mut rig);
    let seen = rig.settle();
    assert!(
        has(&seen, "Flächen") && has(&seen, "Flächen anklicken"),
        "{}",
        all(&seen)
    );
}

#[test]
fn switching_the_object_clears_the_choice() {
    let (mut rig, _) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.st().set_body_selection(vec![0]);
    run_action(&mut rig, Action::MoveCopy);
    rig.edit(|d, _| d.set_copy(true));
    rig.set(Z, "5");
    assert!(rig.st().move_preview.is_some());
    faces(&mut rig);
    assert!(rig.d().bodies().is_empty() && !rig.d().copy());
    assert!(rig.st().move_preview.is_none());
    let part = TriadPart::Axis(TriadAxis::Z);
    let area = |rig: &mut Rig| rig.st().panes().active().rect;
    let rect = area(&mut rig);
    assert_eq!(grip_point(rig.st(), rect, part), None);

    rig.pick(0, top);
    rig.set(Z, "5");
    assert!((preview_top(&mut rig) - 25.0).abs() < 1e-6);
    rig.edit(|d, s| d.set_object(s, MoveObject::Bodies));
    assert_eq!(rig.d().face_count(), 0);
    assert!(rig.st().extrude_preview.is_none() && rig.st().move_preview.is_none());
    assert_eq!(marked(&mut rig), 0);
    assert_eq!(grip_point(rig.st(), rect, part), None);
}

#[test]
fn faces_have_no_copy_field() {
    let (mut rig, _) = lid_rig();
    assert!(!rig.d().fields().contains(&MoveField::Copy));
    rig.edit(|d, _| d.set_copy(true));
    assert!(!rig.d().copy());
}

#[test]
fn click_adds_and_removes_a_face() {
    let (mut rig, _) = open_rig();
    quader(rig.st(), "Quader 2", DVec3::new(60.0, 0.0, 0.0));
    let (top, side) = (face(rig.st(), 0, DVec3::Z), face(rig.st(), 1, DVec3::X));
    rig.pick(0, top);
    rig.pick(1, side);
    assert_eq!((rig.d().face_count(), marked(&mut rig)), (2, 2));
    rig.pick(0, top);
    assert_eq!((rig.d().face_count(), marked(&mut rig)), (1, 1));
}

#[test]
fn a_mesh_face_is_refused() {
    let (mut rig, _) = open_rig();
    let mesh = std::sync::Arc::new(ExchangeMesh {
        positions: vec![[0.0; 3], [9.0, 0.0, 0.0], [0.0, 9.0, 0.0], [0.0, 0.0, 9.0]],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
    });
    rig.st().import_mesh("Netz", mesh, 1.0).unwrap();
    rig.settle();
    let j = (0..2).find(|j| rig.st().is_mesh(*j)).unwrap();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(j, top);
    assert_eq!(rig.d().face_count(), 0);
    assert_eq!(rig.d().error(), Some(mesh_locked_hint()));
}

#[test]
fn first_click_places_the_triad() {
    let (mut rig, _) = open_rig();
    let side = face(rig.st(), 0, DVec3::X);
    let at = DVec3::new(40.0, 7.0, 12.0);
    rig.click_at(0, side, at);
    let t = rig.d().triad().shown();
    assert!(t.origin.distance(at) < 1e-9, "{t:?}");
    assert!(t.axis(TriadAxis::Z).distance(DVec3::X) < 1e-9, "{t:?}");
}

#[test]
fn preview_deforms_the_body() {
    let (mut rig, b) = lid_rig();
    let before = rig.st().document.snapshot();
    rig.set(Z, "5");
    assert!((preview_top(&mut rig) - 25.0).abs() < 1e-6);
    let s = rig.st();
    assert!(s.move_preview.is_none(), "kein Körper an anderer Stelle");
    assert!(s.extrude_preview.as_ref().unwrap().hides(b));
    assert!(s.document.snapshot().same_content(&before));
}

#[test]
fn triad_drag_moves_the_face() {
    let (mut rig, _) = open_rig();
    let steps = undo_len(&mut rig);
    let top = face(rig.st(), 0, DVec3::Z);
    rig.click_at(0, top, DVec3::new(20.0, 15.0, 20.0));
    let rect: Rect = rig.st().panes().active().rect;
    let grip = |rig: &mut Rig| -> Pos2 {
        grip_point(rig.st(), rect, TriadPart::Axis(TriadAxis::Z)).expect("Griff im Bild")
    };
    let from = grip(&mut rig);
    let to = from - vec2(0.0, 40.0);
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![button(from, true)]);
    rig.frame(vec![Event::PointerMoved(to)]);
    rig.frame(vec![button(to, false)]);
    let (Motion::Free { translation, .. }, _) = ({
        let d = rig.st().move_dialog.take().unwrap();
        let m = d.motion(rig.st()).unwrap();
        rig.st().move_dialog = Some(d);
        m
    }) else {
        panic!("freie Verschiebung");
    };
    assert!(translation.z.abs() > 0.5, "{translation}");
    assert!((preview_top(&mut rig) - 20.0 - translation.z).abs() < 1e-6);
    rig.press(Key::Enter);
    let (_, spec) = rig.step();
    assert_eq!(spec.picks.len(), 1);
    assert!((top_of(&mut rig, 0) - 20.0 - translation.z).abs() < 1e-6);
    assert_eq!(undo_len(&mut rig), steps + 1);
    rig.app.ws_mut().active_tab_mut().undo().unwrap();
    rig.settle();
    assert!((top_of(&mut rig, 0) - 20.0).abs() < 1e-9);
}

#[test]
fn escape_leaves_nothing() {
    let (mut rig, _) = lid_rig();
    let (before, steps) = (rig.st().document.snapshot(), undo_len(&mut rig));
    rig.set(Z, "5");
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert!(rig.st().move_dialog.is_none());
    assert_clean(&mut rig, &before, steps);
}

#[test]
fn impossible_move_locks_ok() {
    let (mut rig, _) = lid_rig();
    let before = rig.st().document.snapshot();
    rig.set(Z, "-25");
    wait_ready(&mut rig);
    let error = rig.st().extrude_preview.as_ref().unwrap().error();
    let error = error.expect("Meldung").to_string();
    let seen = rig.settle();
    let start: String = error.chars().take(12).collect();
    assert!(all(&seen).contains(&start), "{error}: {}", all(&seen));
    rig.press(Key::Enter);
    assert!(rig.st().move_dialog.is_some(), "OK ist gesperrt");
    assert!(rig.st().document.snapshot().same_content(&before));
}

#[test]
fn no_motion_locks_ok() {
    let (mut rig, _) = lid_rig();
    wait_ready(&mut rig);
    let d = rig.d().clone();
    assert!(!d.ready(rig.st()));
    assert_eq!(d.idle_reason(rig.st()), Some(tr!("move-no-motion-faces")));
}

#[test]
fn edit_reopens_the_step() {
    let (mut rig, b, id) = edit_rig();
    let d = rig.d();
    assert_eq!(d.editing(), Some(id));
    assert_eq!((d.object(), d.face_count()), (MoveObject::Faces, 1));
    assert_eq!(d.move_type(), MoveType::Translate);
    assert_eq!(d.direction(), MoveDirection::Component);
    assert!(d.object_locked());
    let d = d.clone();
    assert!(d.text(rig.st(), Z).starts_with('5'));
    assert!((top_of(&mut rig, 0) - 20.0).abs() < 1e-9, "Stand davor");
    rig.edit(|d, s| d.set_object(s, MoveObject::Bodies));
    assert_eq!(rig.d().object(), MoveObject::Faces);

    let steps = undo_len(&mut rig);
    rig.set(Z, "8");
    assert!((preview_top(&mut rig) - 28.0).abs() < 1e-6);
    rig.press(Key::Enter);
    assert!(rig.st().move_dialog.is_none());
    let (same, spec) = rig.step();
    assert_eq!((same, spec.picks[0].body), (id, b));
    assert!((top_of(&mut rig, 0) - 28.0).abs() < 1e-9);
    assert_eq!(undo_len(&mut rig), steps + 1);
}

/// Enter, bevor die Vorschau fertig ist: Das Unmögliche kommt auch dann nicht ins Dokument.
#[test]
fn edit_refuses_an_impossible_move_at_once() {
    let (mut rig, _, id) = edit_rig();
    let steps = undo_len(&mut rig);
    let mut d = rig.st().move_dialog.take().unwrap();
    d.set_text(rig.st(), Z, "-25");
    assert!(d.ok(rig.st()).is_err());
    assert!(d.error().is_some());
    rig.st().move_dialog = Some(d);
    rig.settle();
    assert_eq!(undo_len(&mut rig), steps);
    // Danach geht es mit einem möglichen Wert weiter.
    rig.set(Z, "8");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.st().move_dialog.is_none());
    assert_eq!(rig.step().0, id);
    assert!((top_of(&mut rig, 0) - 28.0).abs() < 1e-9);
}

/// „OK“ ohne Änderung schließt nur das Fenster.
#[test]
fn edit_without_a_change_is_no_step() {
    let (mut rig, _, _) = edit_rig();
    let steps = undo_len(&mut rig);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.st().move_dialog.is_none());
    assert_eq!(undo_len(&mut rig), steps);
    assert!((top_of(&mut rig, 0) - 25.0).abs() < 1e-9, "Marker zurück");
}

/// Das Werkzeug füllt sein Loch wieder: Dessen Wand gibt es danach nicht mehr.
#[test]
fn lost_face_is_named() {
    let (mut rig, target) = box_rig();
    let bore = FeatureKind::Cylinder {
        radius: 5.0,
        height: 10.0,
        origin: DVec3::new(20.0, 15.0, 10.0),
    };
    let doc = &mut rig.st().document;
    let feature = doc.add_feature("Werkzeug", bore).unwrap();
    let tool = BodyRef { feature, index: 0 };
    let op = BoolOp::Difference;
    let cut = FeatureKind::Boolean { op, target, tool };
    let cut = doc.add_feature("Abziehen", cut).unwrap();
    rig.st().refresh();
    run_action(&mut rig, Action::MoveCopy);
    faces(&mut rig);
    let wall = {
        let solid = &rig.st().bodies[0].solid;
        let round = |f: &Face| matches!(f.surface, Surface::Cylinder { .. });
        solid.faces.iter().find(|(_, f)| round(f)).unwrap().0
    };
    rig.pick(0, wall);
    rig.edit(|d, s| d.set_type(s, MoveType::Translate));
    rig.set(FieldKey::X, "5");
    rig.press(Key::Enter);
    let (id, _) = rig.step();
    let union = |k: &mut FeatureKind| {
        if let FeatureKind::Boolean { op, .. } = k {
            *op = BoolOp::Union;
        }
    };
    rig.st().document.update(cut, union).unwrap();
    rig.st().refresh();
    planora_app::browser::open_editor(rig.st(), id);
    wait_ready(&mut rig);
    let error = rig.st().extrude_preview.as_ref().unwrap().error();
    let error = error.expect("Meldung").to_string();
    assert!(error.contains("Fläche"), "{error}");
    let d = rig.d().clone();
    assert!(!d.ready(rig.st()));
    // Eine neue Wahl ersetzt die verlorene.
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    assert_eq!(rig.d().face_count(), 1);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.st().move_dialog.is_none());
    rig.step();
    assert!((bounds(rig.st(), 0).1.x - 45.0).abs() < 1e-9);
}

/// Die Einheit wechselt bei offenem Fenster: Die Länge bleibt, bei Flächen wie bei Körpern.
#[test]
fn unit_change_keeps_the_length() {
    for object in MoveObject::ALL {
        for (typed, formula) in [("5", None), ("2 mm + 3 mm", Some("2 mm + 3 mm"))] {
            let (mut rig, _) = lid_rig();
            if object == MoveObject::Bodies {
                rig.edit(|d, s| d.set_object(s, object));
                let top = face(rig.st(), 0, DVec3::Z);
                rig.pick(0, top);
            }
            rig.set(Z, typed);
            with_unit(DisplayUnit::Zoll, || {
                wait_ready(&mut rig);
                rig.press(Key::Enter);
            });
            let f = rig.st().document.features().last().unwrap().clone();
            assert_eq!(f.formulas().get(&Z).map(String::as_str), formula);
            assert!((top_of(&mut rig, 0) - 25.0).abs() < 1e-9, "{object:?}");
        }
    }
}

/// Bezug auf der bewegten Fläche selbst: Es gilt der Stand direkt vor dem Schritt.
#[test]
fn an_edge_of_the_moved_face_is_the_axis() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.edit(|d, s| d.set_type(s, MoveType::Rotate));
    assert_eq!(rig.d().active(), MoveSlot::Axis);
    let edge = {
        let solid = &rig.st().bodies[0].solid;
        let on = |v| {
            let p: DVec3 = solid.vertices[v].point;
            p.z > 19.9 && p.x < 0.1
        };
        let mut edges = solid.edges.iter();
        let hit = edges.find(|(_, e)| on(e.start) && on(e.end));
        hit.unwrap().0
    };
    let click = PlaneClick::View(Pick::Edge(planora_render::EdgeRef { body: 0, edge }));
    rig.edit(|d, s| assert!(d.take_click(s, click)));
    rig.set(FieldKey::Winkel, "10");
    let rise = 40.0 * 10f64.to_radians().tan();
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    rig.step();
    // Die Kante bei x = 0 bleibt, die gegenüberliegende steigt oder sinkt.
    let solid = &rig.st().bodies[0].solid;
    let points = solid.vertices.iter().map(|(_, v)| v.point);
    for p in points.filter(|p| p.z > 1.0) {
        let want = if p.x < 0.1 { 0.0 } else { rise };
        assert!(((p.z - 20.0).abs() - want).abs() < 1e-6, "{p}");
    }
}

#[test]
fn body_move_is_unchanged() {
    let (mut rig, _) = box_rig();
    rig.st().set_body_selection(vec![0]);
    run_action(&mut rig, Action::MoveCopy);
    assert!(rig.d().fields().contains(&MoveField::Copy));
    rig.edit(|d, _| d.set_copy(true));
    rig.set(Z, "50");
    assert!(rig.st().move_preview.as_ref().unwrap().keep_original);
    assert!(rig.st().extrude_preview.is_none());
    rig.press(Key::Enter);
    assert_eq!(rig.st().bodies.len(), 2);
    assert!((top_of(&mut rig, 1) - 70.0).abs() < 1e-9);
}
