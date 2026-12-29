//! Fenster „Kombinieren“ (TP 13 Etappe 3, Task 6): Ziel, mehrere Werkzeuge, Vorgang und
//! „Werkzeuge beibehalten“ wie in Fusion; Vorschau, ein Rückgängig-Schritt, alte Schritte.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::combine_dialog::{CombineForm, CombineSlot};
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_feature::{BodyRef, FeatureId, FeatureKind, FeatureStatus};
use planora_kernel::BoolOp;
use planora_math::DVec3;
use planora_project::encode_version;
use planora_render::Pick;

const TITLE: &str = "Kombinieren";

trait CombineRig {
    fn form(&mut self) -> &mut CombineForm;
    fn volumes(&mut self) -> Vec<f64>;
    fn last(&mut self) -> (FeatureId, FeatureKind);
}

impl CombineRig for Rig {
    fn form(&mut self) -> &mut CombineForm {
        let tab = self.tab();
        if let Some(CreateDialog::Combine(f)) = tab.dialog.as_mut() {
            return f;
        }
        let d = tab.feature_dialog.as_mut().expect("Fenster offen");
        d.combine_form_mut().expect("Kombinieren")
    }

    fn volumes(&mut self) -> Vec<f64> {
        let options = planora_mesh::TessellationOptions {
            chord_tolerance: 0.1,
        };
        let bodies = self.st().bodies.iter();
        let mut out: Vec<f64> = bodies
            .map(|b| planora_mesh::tessellate(&b.solid, &options).unwrap())
            .map(|m| planora_mesh::mass_properties(&m).volume)
            .collect();
        out.sort_by(f64::total_cmp);
        out
    }

    fn last(&mut self) -> (FeatureId, FeatureKind) {
        let f = self.st().document.features().last().unwrap().clone();
        assert_eq!(f.status, FeatureStatus::Ok);
        (f.id, f.kind)
    }
}

fn near(got: &[f64], want: &[f64]) {
    let same = got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(same, "{got:?} statt {want:?}");
}

fn post(rig: &mut Rig, name: &str, origin: DVec3) -> BodyRef {
    let kind = FeatureKind::Box {
        size: DVec3::new(10.0, 10.0, 30.0),
        origin,
    };
    let feature = rig.st().document.add_feature(name, kind).unwrap();
    BodyRef { feature, index: 0 }
}

/// Fall C der Messungen: Quader 40×30×20 mit zwei Eckpfosten 10×10×30, die je 500 mm³ hineinragen.
fn three_bodies() -> (Rig, [BodyRef; 3]) {
    let (mut rig, a) = box_rig();
    let b = post(&mut rig, "Pfosten 1", DVec3::new(-5.0, -5.0, 0.0));
    let c = post(&mut rig, "Pfosten 2", DVec3::new(35.0, 25.0, 0.0));
    let s = rig.st();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    rig.settle();
    (rig, [a, b, c])
}

fn click_view(rig: &mut Rig, body: usize) {
    let top = face(rig.st(), body, DVec3::Z);
    rig.pick(body, top);
}

fn picked(action: Action) -> (Rig, [BodyRef; 3]) {
    let (mut rig, r) = three_bodies();
    run_action(&mut rig, action);
    for i in 0..3 {
        click_view(&mut rig, i);
    }
    (rig, r)
}

#[test]
fn fields_in_order_with_defaults() {
    let (mut rig, _) = three_bodies();
    run_action(&mut rig, Action::BooleanUnion);
    let seen = rig.settle();
    let order = [
        "Zielkörper",
        "Werkzeugkörper",
        "Vorgang",
        "Werkzeuge beibehalten",
    ];
    let tops: Vec<f32> = order.iter().map(|t| label_of(&seen, t).top()).collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    assert!(has(&seen, "Verbinden"));
    let f = rig.form();
    assert!(f.target().is_none() && f.tools().is_empty() && !f.keep_tools);
    assert_eq!(f.active(), CombineSlot::Target);
}

#[test]
fn buttons_preselect_the_operation() {
    for (action, op) in [
        (Action::BooleanUnion, BoolOp::Union),
        (Action::BooleanSubtract, BoolOp::Difference),
        (Action::BooleanIntersect, BoolOp::Intersection),
    ] {
        let (mut rig, _) = three_bodies();
        run_action(&mut rig, action);
        assert_eq!(rig.form().op, op);
    }
}

#[test]
fn clicks_fill_target_then_tools_and_toggle() {
    let (mut rig, [a, b, c]) = picked(Action::BooleanUnion);
    assert_eq!(rig.form().target(), Some(a));
    assert_eq!(rig.form().tools(), [b, c]);
    click_view(&mut rig, 1);
    assert_eq!(rig.form().tools(), [c]);
    // Das Ziel nochmals: Es fällt heraus, der nächste Klick füllt es wieder.
    click_view(&mut rig, 0);
    assert_eq!(rig.form().target(), None);
    click_view(&mut rig, 2);
    assert_eq!(rig.form().target(), Some(c));
    assert!(rig.form().tools().is_empty(), "ein Körper hat eine Rolle");
}

#[test]
fn bodies_come_from_the_browser_too() {
    let (mut rig, [a, b, _]) = three_bodies();
    run_action(&mut rig, Action::BooleanUnion);
    rig.pick_body(0);
    rig.pick_body(1);
    assert_eq!(rig.form().target(), Some(a));
    assert_eq!(rig.form().tools(), [b]);
    rig.pick_body(1);
    assert!(rig.form().tools().is_empty());
}

#[test]
fn preselection_first_is_the_target() {
    let (mut rig, [a, b, c]) = three_bodies();
    for i in [2, 0, 1] {
        rig.st().selection.add(Pick::Body(i));
    }
    run_action(&mut rig, Action::BooleanUnion);
    assert_eq!(rig.form().target(), Some(c));
    assert_eq!(rig.form().tools(), [a, b]);
    assert!(rig.st().selection.items().is_empty());
}

#[test]
fn preview_and_one_undo_step() {
    let (mut rig, [a, b, c]) = picked(Action::BooleanSubtract);
    wait_ready(&mut rig);
    let preview = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(preview.error(), None);
    assert_eq!(preview.result_count(), 1);
    let v = planora_mesh::mass_properties(&preview.result()[0]).volume;
    assert!((v - 23000.0).abs() < 1e-3, "{v}");
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    near(&rig.volumes(), &[23000.0]);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    let FeatureKind::Combine(s) = rig.last().1 else {
        panic!()
    };
    assert_eq!(
        (s.target, s.tools, s.op, s.keep_tools),
        (a, vec![b, c], BoolOp::Difference, false)
    );
}

/// Wie viele Ecken der Szene die Farbe eines abgezogenen Körpers haben.
fn red_corners(rig: &mut Rig) -> usize {
    let s = rig.st();
    let red = planora_app::theme::sketch_colors(s.dark).cut_tool;
    let red = planora_app::sketch_view::stroke_rgba(red);
    let corners = s.scene.face_vertices.iter();
    corners.filter(|v| v.color == red).count()
}

/// T-A20: Beim Ausschneiden sind die Werkzeuge rot, auch neben der Vorschau; das Ziel und die
/// übrigen Vorgänge behalten ihre Farbe. Nach dem Fenster ist nichts mehr rot.
#[test]
fn cutting_tools_are_red() {
    let (mut rig, [a, b, c]) = picked(Action::BooleanSubtract);
    wait_ready(&mut rig);
    assert_eq!(rig.st().tool_marks.bodies, [b, c]);
    let two = red_corners(&mut rig);
    assert_eq!(two, 48, "zwei Quader");
    click_view(&mut rig, 2);
    rig.settle();
    assert_eq!(rig.st().tool_marks.bodies, [b]);
    assert_eq!(red_corners(&mut rig), 24);
    assert_eq!(rig.form().target(), Some(a));
    rig.press(Key::Escape);
    assert_eq!(red_corners(&mut rig), 0);

    for action in [Action::BooleanUnion, Action::BooleanIntersect] {
        let (mut rig, _) = picked(action);
        wait_ready(&mut rig);
        assert_eq!(red_corners(&mut rig), 0);
    }
}

#[test]
fn kept_tools_stay() {
    let (mut rig, _) = picked(Action::BooleanSubtract);
    rig.form().keep_tools = true;
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    near(&rig.volumes(), &[3000.0, 3000.0, 23000.0]);
}

#[test]
fn create_is_blocked_without_a_tool() {
    let (mut rig, _) = three_bodies();
    run_action(&mut rig, Action::BooleanUnion);
    let steps = rig.st().document.features().len();
    for text in ["Zielkörper wählen", "Mindestens einen Werkzeugkörper"] {
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_some());
        assert_eq!(rig.st().document.features().len(), steps);
        let seen = rig.settle();
        assert!(all(&seen).contains(text), "{}", all(&seen));
        click_view(&mut rig, 0);
    }
}

#[test]
fn a_failing_step_changes_nothing() {
    let (mut rig, _) = three_bodies();
    run_action(&mut rig, Action::BooleanIntersect);
    // Die zwei Pfosten berühren sich nicht: Die Schnittmenge ist leer.
    click_view(&mut rig, 1);
    click_view(&mut rig, 2);
    wait_ready(&mut rig);
    assert!(rig.st().extrude_preview.as_ref().unwrap().error().is_some());
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(rig.st().document.features().len(), 3);
}

#[test]
fn escape_leaves_nothing() {
    let (mut rig, _) = three_bodies();
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    run_action(&mut rig, Action::BooleanUnion);
    click_view(&mut rig, 0);
    click_view(&mut rig, 1);
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
}

/// Ein Schritt aus einer alten Datei, mit offenem Fenster zum Bearbeiten.
fn old_step() -> (Rig, FeatureId, String) {
    let (mut rig, _) = three_bodies();
    let id = rig.st().add_boolean(0, 1, BoolOp::Difference).unwrap();
    let text = encode_version(&rig.st().document.snapshot()).unwrap();
    rig.settle();
    planora_app::browser::open_editor(rig.st(), id);
    rig.settle();
    assert_eq!(rig.form().tools().len(), 1);
    (rig, id, text)
}

#[test]
fn an_old_step_stays_the_same_in_the_file() {
    let (mut rig, _, text) = old_step();
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none());
    let now = encode_version(&rig.st().document.snapshot()).unwrap();
    assert_eq!(now, text);
}

#[test]
fn an_old_step_with_a_new_operation_keeps_its_kind() {
    let (mut rig, id, _) = old_step();
    rig.form().op = BoolOp::Union;
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    let kind = &rig.st().document.feature(id).unwrap().kind;
    assert!(matches!(
        kind,
        FeatureKind::Boolean {
            op: BoolOp::Union,
            ..
        }
    ));
}

#[test]
fn an_old_step_takes_more_tools() {
    let (mut rig, id, _) = old_step();
    let steps = rig.tab().history().undo_len();
    // Vor dem Schritt stehen wieder alle drei Körper.
    rig.pick_body(2);
    assert_eq!(rig.form().tools().len(), 2);
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().feature_dialog.is_none(), "{:?}", rig.st().message);
    let (last, kind) = rig.last();
    assert_eq!(last, id);
    assert!(matches!(kind, FeatureKind::Combine(s) if s.tools.len() == 2));
    near(&rig.volumes(), &[23000.0]);
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
}

#[test]
fn the_window_is_called_like_fusion() {
    let (mut rig, _) = three_bodies();
    run_action(&mut rig, Action::BooleanUnion);
    let seen = rig.settle();
    assert!(has(&seen, TITLE));
}

#[test]
fn repeating_reopens_the_used_operation() {
    let (mut rig, _) = picked(Action::BooleanUnion);
    rig.form().op = BoolOp::Difference;
    rig.settle();
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none(), "{:?}", rig.st().message);
    rig.settle();
    let last = rig.app.ws_mut().last_command.last();
    assert_eq!(last, Some(Action::BooleanSubtract));
}
