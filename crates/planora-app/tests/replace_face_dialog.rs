//! Fenster „Fläche ersetzen“ (TP 13 Etappe 2, Task 6): Quellflächen, Tangentenkette, Zielfläche
//! wie in Fusion; Ziele, Vorschau, ein Rückgängig-Schritt, Bearbeiten.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::command_catalog::availability;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::plane_dialog::PlaneClick;
use planora_app::replace_face_dialog::{ReplaceFaceForm, ReplaceSlot};
use planora_feature::planes::PlaneBase;
use planora_feature::{
    BodyRef, FeatureId, FeatureKind, FeatureStatus, ReplaceFacesSpec, ReplaceWith, StandardPlane,
};
use planora_math::DVec3;
use planora_render::{FaceRef, Pick};

const TITLE: &str = "Fläche ersetzen";

trait ReplaceRig {
    fn form(&mut self) -> &mut ReplaceFaceForm;
    fn step(&mut self) -> (FeatureId, ReplaceFacesSpec);
    fn standard(&mut self, p: StandardPlane);
}

impl ReplaceRig for Rig {
    fn form(&mut self) -> &mut ReplaceFaceForm {
        let tab = self.tab();
        if let Some(CreateDialog::ReplaceFace(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.replace_face_form_mut().expect("Fläche ersetzen")
    }

    fn step(&mut self) -> (FeatureId, ReplaceFacesSpec) {
        let f = self.st().document.features().last().unwrap().clone();
        assert_eq!(f.status, FeatureStatus::Ok);
        match f.kind {
            FeatureKind::ReplaceFaces(s) => (f.id, s),
            k => panic!("{k:?}"),
        }
    }

    /// Klick auf eine Grundebene.
    fn standard(&mut self, p: StandardPlane) {
        let pick = self.st().plane_pick.as_mut().expect("kein Wahlmodus");
        pick.clicked = Some(PlaneClick::Standard(p));
        self.settle();
    }
}

/// Zwei Quader 40×30×20 (der zweite 50 daneben und 5 höher) und das offene Fenster.
fn open_rig() -> (Rig, BodyRef) {
    let (mut rig, b) = box_rig();
    quader(rig.st(), "Quader 2", DVec3::new(50.0, 0.0, 5.0));
    rig.st().set_selection(None);
    rig.st().selected_body = None;
    rig.settle();
    run_action(&mut rig, Action::ReplaceFace);
    (rig, b)
}

/// Quelle: Oberseite des ersten Quaders; danach ist das Zielfeld aktiv.
fn top_picked() -> (Rig, BodyRef) {
    let (mut rig, b) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    rig.click_text(TITLE, "Auswählen …");
    assert_eq!(rig.form().active(), ReplaceSlot::Target);
    (rig, b)
}

#[test]
fn fields_in_order_with_defaults() {
    let (mut rig, _) = open_rig();
    let seen = rig.settle();
    let order = ["Quellflächen", "Tangentenkette", "Zielflächen"];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    let f = rig.form();
    assert!(!f.tangent_chain, "Fusion: aus");
    assert_eq!((f.pick_count(), f.active()), (0, ReplaceSlot::Source));
    assert!(f.target().is_none());
}

#[test]
fn face_of_another_body_is_a_target() {
    let (mut rig, b) = top_picked();
    let other = face(rig.st(), 1, DVec3::Z);
    // Die Fläche des anderen Körpers muss die neue ganz überdecken; hier tut sie es nicht.
    rig.pick(1, other);
    assert!(matches!(rig.form().target(), Some(ReplaceWith::Face(_))));
    wait_ready(&mut rig);
    assert!(rig.st().extrude_preview.as_ref().unwrap().error().is_some());
    // Eine Fläche desselben Körpers ist nicht wählbar.
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    assert!(rig.form().error().is_some());
    assert!(matches!(rig.form().target(), Some(ReplaceWith::Face(r)) if r.origin != b.feature.0));
}

/// T-A12: Wählt man erst das Ziel (Fläche eines Körpers) und danach eine Quellfläche an demselben
/// Körper, weist schon diese Wahl sie ab, nicht erst der Schritt mit „Zielfläche zu klein“.
#[test]
fn source_on_the_body_of_the_target_is_refused_when_picked() {
    let (mut rig, _) = top_picked();
    let other = face(rig.st(), 1, DVec3::Z);
    rig.pick(1, other);
    assert!(matches!(rig.form().target(), Some(ReplaceWith::Face(_))));
    // Zurück ins Quellfeld und eine Fläche des Zielkörpers dazuwählen.
    rig.click_text(TITLE, "1 Fläche");
    assert_eq!(rig.form().active(), ReplaceSlot::Source);
    let side = face(rig.st(), 1, DVec3::X);
    rig.pick(1, side);
    assert_eq!(
        rig.form().error().as_deref(),
        Some("Das Ziel darf nicht zum selben Körper gehören wie die Quellflächen.")
    );
    assert_eq!(rig.form().pick_count(), 1, "die Fläche wurde nicht gewählt");
}

#[test]
fn origin_plane_is_a_target() {
    let (mut rig, _) = open_rig();
    let bottom = face(rig.st(), 1, -DVec3::Z);
    rig.pick(1, bottom);
    rig.click_text(TITLE, "Auswählen …");
    rig.standard(StandardPlane::XY);
    let want = ReplaceWith::Plane(PlaneBase::Standard(StandardPlane::XY));
    assert_eq!(rig.form().target(), Some(&want));
    wait_ready(&mut rig);
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    let (id, spec) = rig.step();
    assert_eq!(spec.target, want);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    assert_eq!(rig.tab().undo_label().as_deref(), Some(TITLE));
    let s = rig.st();
    let at = s
        .bodies
        .iter()
        .position(|b| b.source.feature == id)
        .unwrap();
    assert!(bounds(s, at).0.z.abs() < 1e-9, "Unterseite auf z = 0");
}

#[test]
fn ok_blocked_without_target() {
    let (mut rig, _) = top_picked();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 2);
}

#[test]
fn click_again_removes() {
    let (mut rig, _) = open_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (1, 1));
    rig.pick(0, top);
    assert_eq!((rig.form().pick_count(), marked(&mut rig)), (0, 0));
}

#[test]
fn preselection_is_taken() {
    let (mut rig, b) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    rig.st()
        .set_selection(Some(Pick::Face(FaceRef { body: 0, face: top })));
    run_action(&mut rig, Action::ReplaceFace);
    let picks = rig.form().picks();
    assert_eq!((picks.len(), picks[0].body), (1, b));
    assert_eq!(rig.form().active(), ReplaceSlot::Target, "das Ziel fehlt");
}

#[test]
fn escape_leaves_nothing() {
    let (mut rig, _) = open_rig();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    let bottom = face(rig.st(), 1, -DVec3::Z);
    rig.pick(1, bottom);
    rig.click_text(TITLE, "Auswählen …");
    rig.standard(StandardPlane::XY);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
}

#[test]
fn edit_restores_all_fields() {
    let (mut rig, _) = open_rig();
    let bottom = face(rig.st(), 1, -DVec3::Z);
    rig.pick(1, bottom);
    rig.form().tangent_chain = true;
    rig.click_text(TITLE, "Auswählen …");
    rig.standard(StandardPlane::XY);
    rig.press(Key::Enter);
    let (id, spec) = rig.step();
    let steps = rig.tab().history().undo_len();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    let f = rig.form();
    assert!(f.tangent_chain);
    assert_eq!((f.pick_count(), f.target()), (1, Some(&spec.target)));
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    assert_eq!(rig.step(), (id, spec));
    assert_eq!(rig.tab().history().undo_len(), steps, "nichts geändert");
}

#[test]
fn reason_without_body() {
    let w = ws();
    let why = availability(&w, Action::ReplaceFace).unwrap_err();
    assert_eq!(why, "Dafür wird mindestens ein Körper benötigt.");
}
