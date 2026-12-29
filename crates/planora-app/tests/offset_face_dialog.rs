//! Fenster „Fläche versetzen“ (TP 13 Etappe 2, Task 6): Felder und Vorgaben wie in Fusion, Wahl,
//! Griff, Vorschau, ein Rückgängig-Schritt, Bearbeiten.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::command_catalog::availability;
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::offset_face_dialog::OffsetFaceForm;
use planora_feature::{BodyRef, FeatureId, FeatureKind, FeatureStatus, FieldKey, OffsetFacesSpec};
use planora_i18n::{DisplayUnit, with_unit};
use planora_math::DVec3;
use planora_render::{FaceRef, Pick};

const TITLE: &str = "Fläche versetzen";
const D: FieldKey = FieldKey::Abstand;

trait OffsetRig {
    fn form(&mut self) -> &mut OffsetFaceForm;
    fn step(&mut self) -> (FeatureId, OffsetFacesSpec);
}

impl OffsetRig for Rig {
    fn form(&mut self) -> &mut OffsetFaceForm {
        let tab = self.tab();
        if let Some(CreateDialog::OffsetFace(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.offset_face_form_mut().expect("Fläche versetzen")
    }

    fn step(&mut self) -> (FeatureId, OffsetFacesSpec) {
        let f = self.st().document.features().last().unwrap().clone();
        assert_eq!(f.status, FeatureStatus::Ok);
        match f.kind {
            FeatureKind::OffsetFaces(s) => (f.id, s),
            k => panic!("{k:?}"),
        }
    }
}

fn open_rig() -> (Rig, BodyRef) {
    let (mut rig, b) = box_rig();
    run_action(&mut rig, Action::OffsetFace);
    (rig, b)
}

/// Schritt „oben +5“ samt offenem Fenster zum Bearbeiten.
fn edit_rig() -> (Rig, FeatureId) {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "5");
    rig.press(Key::Enter);
    let (id, _) = rig.step();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    (rig, id)
}

#[test]
fn fields_in_order_with_defaults() {
    let (mut rig, _) = open_rig();
    let seen = rig.settle();
    assert!(has(&seen, TITLE), "{}", all(&seen));
    let (faces, distance) = (label_of(&seen, "Flächen"), label_of(&seen, "Abstand"));
    assert!(faces.top() < distance.top());
    // Aus dem Menü geöffnet fragt Fusion nicht nach dem Versatztyp.
    assert!(!has(&seen, "Versatztyp") && !has(&seen, "Tangentenkette"));
    assert_eq!((rig.form().value(D), rig.form().pick_count()), (0.0, 0));
}

#[test]
fn preselection_is_taken() {
    let (mut rig, b) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.st()
        .set_selection(Some(Pick::Face(FaceRef { body: 0, face: top })));
    run_action(&mut rig, Action::OffsetFace);
    let picks = rig.form().picks();
    assert_eq!(
        (picks.len(), picks[0].body, picks[0].faces.len()),
        (1, b, 1)
    );
    assert_eq!(marked(&mut rig), 1);
}

#[test]
fn click_again_removes() {
    let (mut rig, _) = open_rig();
    let (top, side) = (face(rig.st(), 0, DVec3::Z), face(rig.st(), 0, DVec3::X));
    rig.pick(0, top);
    rig.pick(0, side);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (2, 2));
    rig.pick(0, top);
    rig.pick(0, side);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (0, 0));
}

#[test]
fn ok_blocked_at_zero() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some(), "Abstand 0 legt nichts an");
    assert_eq!(rig.st().document.features().len(), 1);
    // Negativ geht in den Körper hinein.
    rig.type_beside(TITLE, "Abstand", "-5");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(rig.step().1.distance, -5.0);
    let (_, hi) = bounds(rig.st(), 0);
    assert!((hi.z - 15.0).abs() < 1e-9, "{hi:?}");
}

#[test]
fn ok_blocked_without_pick() {
    let (mut rig, _) = open_rig();
    rig.form().set_text(D, "2");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 1);
}

#[test]
fn error_shows_in_window() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "-25");
    wait_ready(&mut rig);
    rig.settle();
    let why = rig.st().extrude_preview.as_ref().and_then(|p| p.error());
    let why = why.expect("Meldung").to_string();
    let seen = rig.settle();
    assert!(all(&seen).contains(&why), "{why}: {}", all(&seen));
    assert_eq!(rig.st().document.features().len(), 1);
}

#[test]
fn escape_leaves_nothing() {
    let (mut rig, _) = open_rig();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "2");
    rig.settle();
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
}

#[test]
fn one_undo_step() {
    let (mut rig, b) = open_rig();
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "2");
    rig.press(Key::Enter);
    let (id, _) = rig.step();
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some(TITLE));
    assert_eq!(rig.st().bodies[0].source.feature, id);
    run_action(&mut rig, Action::Undo);
    assert_eq!(rig.st().bodies[0].source, b);
}

#[test]
fn edit_restores_all_fields() {
    let (mut rig, id) = edit_rig();
    let steps = rig.tab().history().undo_len();
    assert_eq!((rig.form().value(D), rig.form().pick_count()), (5.0, 1));
    rig.form().set_text(D, "3");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    let (same, spec) = rig.step();
    assert_eq!((same, spec.distance), (id, 3.0));
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
}

#[test]
fn edit_shows_original_faces() {
    let (mut rig, _) = edit_rig();
    // Sobald die Vorschau steht, zeigt sie die gewählte Fläche statt der Markierung.
    wait_ready(&mut rig);
    rig.settle();
    let s = rig.st();
    assert_eq!(s.dialog_marks, []);
    let marks = s.extrude_preview.as_ref().unwrap().marks();
    assert!(marks.iter().any(|m| !m.indices.is_empty()));
    assert!(
        (bounds(s, 0).1.z - 20.0).abs() < 1e-9,
        "Körper vor dem Schritt"
    );
    // Abbrechen: Schritt und Marker wie zuvor.
    rig.press(Key::Escape);
    assert_eq!(rig.step().1.distance, 5.0);
    let s = rig.st();
    assert_eq!(s.document.marker(), s.document.features().len());
}

#[test]
fn formula_is_kept() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "2 * 3");
    rig.press(Key::Enter);
    let (id, spec) = rig.step();
    assert_eq!(spec.distance, 6.0);
    let f = rig.st().document.feature(id).unwrap();
    assert_eq!(f.formulas().get(&D).map(String::as_str), Some("2 * 3"));
}

#[test]
fn reason_without_body() {
    let w = ws();
    let why = availability(&w, Action::OffsetFace).unwrap_err();
    assert_eq!(why, "Dafür wird mindestens ein Körper benötigt.");
}

/// Die Vorschau zeigt den Körper, den OK anlegt; die versetzte Fläche bleibt hervorgehoben.
#[test]
fn preview_matches_result() {
    let (mut rig, b) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "5");
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.hidden(), [b]);
    assert!((mesh_top(pv.marks()) - 25.0).abs() < 1e-6, "oben bei 25");
    let marks: usize = pv.marks().iter().map(|m| m.indices.len()).sum();
    // Sie steht nicht doppelt da: Der Körper lässt sie aus.
    assert_eq!((marks, 3 * pv.result_triangles()), (6, 30));
    rig.press(Key::Enter);
    assert!((bounds(rig.st(), 0).1.z - 25.0).abs() < 1e-9);
}

/// Ein Zug am Pfeil setzt den Abstand längs der Außennormalen; Esc im Zug stellt ihn zurück.
#[test]
fn grip_drag_sets_distance() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    let g = rig.st().extrude_grip.expect("Pfeil");
    assert!((g.spec.dir - DVec3::Z).length() < 1e-9);
    assert!((g.spec.origin.z - 20.0).abs() < 1e-9);
    // Schritt an diesem Zoom: 2 mm.
    drag_grip(&mut rig, &[6.0]);
    assert_eq!(rig.form().value(D), 6.0);
    drag_grip(&mut rig, &[-4.0]);
    assert_eq!(rig.form().value(D), -4.0);
}

/// Schnell gezogen zählt der letzte Wert, auch ohne Zwischenbild.
#[test]
fn fast_drag_shows_last_value() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    drag_grip(&mut rig, &[3.0, 8.0]);
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert!((mesh_top(pv.marks()) - 28.0).abs() < 1e-6);
}

#[test]
fn finished_preview_is_drawn_without_mouse() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.form().set_text(D, "2");
    rig.press(Key::Tab);
    wait_ready(&mut rig);
    for _ in 0..60 {
        rig.frame(vec![]);
    }
    rig.form().set_text(D, "3");
    rig.frame(vec![]);
    let busy = |rig: &mut Rig| rig.st().extrude_preview.as_ref().is_some_and(|p| p.busy());
    assert!(busy(&mut rig), "die neue Vorschau rechnet");
    let start = std::time::Instant::now();
    while busy(&mut rig) {
        assert!(start.elapsed().as_secs() < 30, "Vorschau wird nicht fertig");
        std::thread::sleep(std::time::Duration::from_millis(5));
        rig.frame(vec![]);
    }
    assert_eq!(rig.repaint, std::time::Duration::ZERO);
}

#[test]
fn another_command_leaves_no_marks() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    commands::run_action_from(rig.app.ws_mut(), Action::Fillet, commands::Origin::Menu);
    rig.settle();
    assert!(rig.tab().dialog.is_none(), "ein Befehl zur Zeit");
    assert_eq!(marked(&mut rig), 0);
}

/// Die Einheit wechselt bei offenem Fenster: Die Länge bleibt, der Text folgt.
#[test]
fn changing_the_unit_keeps_the_length() {
    for (typed, formula) in [("5", None), ("2 mm + 3 mm", Some("2 mm + 3 mm"))] {
        let (mut rig, _) = open_rig();
        let top = face(rig.st(), 0, DVec3::Z);
        rig.pick(0, top);
        rig.form().set_text(D, typed);
        rig.settle();
        with_unit(DisplayUnit::Zoll, || {
            rig.settle();
            rig.press(Key::Enter);
        });
        let (id, spec) = rig.step();
        assert!((spec.distance - 5.0).abs() < 1e-9, "{}", spec.distance);
        let f = rig.st().document.feature(id).unwrap();
        assert_eq!(f.formulas().get(&D).map(String::as_str), formula);
    }
}
