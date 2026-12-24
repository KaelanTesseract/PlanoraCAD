//! „Drücken/Ziehen“ (Q, TP 13 Etappe 2, Task 7): Die Auswahl entscheidet, welches Fenster sich
//! öffnet. Bei Flächen ändert „Automatisch“ wie in Fusion die Extrusion bzw. Rundung, aus der die
//! Fläche stammt, ohne neuen Schritt; „Neuer Versatz“ legt einen Schritt an.

mod common;

use common::window_rig::*;
use egui::Key;
use planora_app::command_catalog::availability;
use planora_app::commands;
use planora_app::create_dialog::CreateDialog;
use planora_app::keymap::Action;
use planora_app::offset_face_dialog::{OffsetFaceForm, OffsetType};
use planora_feature::{
    BlendArt, BodyRef, ExtrudeOptions, FeatureId, FeatureKind, FeatureStatus, FieldKey, ProfileSel,
    SketchPlane, StandardPlane,
};
use planora_kernel::{Face, Id};
use planora_math::{DVec2, DVec3};
use planora_render::{EdgeRef, FaceRef, Pick};

const D: FieldKey = FieldKey::Abstand;

fn form(rig: &mut Rig) -> &mut OffsetFaceForm {
    match rig.tab().dialog.as_mut() {
        Some(CreateDialog::OffsetFace(f)) => f,
        d => panic!("„Fläche versetzen“ ist nicht offen: {d:?}"),
    }
}

fn select(rig: &mut Rig, body: usize, face: Id<Face>) {
    rig.st()
        .set_selection(Some(Pick::Face(FaceRef { body, face })));
}

/// Skizze 40×30 auf XY, `height` hoch extrudiert.
fn extruded(height: f64) -> (Rig, FeatureId) {
    let mut w = ws();
    let s = &mut w.active_tab_mut().state;
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::ZERO, DVec2::new(40.0, 30.0))
        .unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    let id = s.document.add_feature("Extrusion 1", kind).unwrap();
    s.refresh();
    s.set_selection(None);
    s.selected_body = None;
    s.selected_feature = None;
    w.observe_history(false);
    (Rig::new(w), id)
}

fn height(rig: &mut Rig, id: FeatureId) -> f64 {
    let f = rig.st().document.feature(id).unwrap();
    assert_eq!(f.status, FeatureStatus::Ok);
    match &f.kind {
        FeatureKind::Extrude { height, .. } => *height,
        k => panic!("{k:?}"),
    }
}

/// Quader mit gerundeter Kante (r 5) und seine Rundungsfläche.
fn rounded() -> (Rig, FeatureId, Id<Face>) {
    let (mut rig, _) = box_rig();
    let s = rig.st();
    let solid = &s.bodies[0].solid;
    let up =
        |a: DVec3, b: DVec3| (a - b).length() > 1.0 && (a - b).x.abs() + (a - b).y.abs() < 1e-9;
    let edge = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let p = |v| solid.vertices.get(v).unwrap().point;
            up(p(e.start), p(e.end))
        })
        .unwrap()
        .0;
    s.add_blend(0, &[edge], BlendArt::Rundung { radius: 5.0 }, false)
        .unwrap();
    s.set_selection(None);
    s.selected_body = None;
    let id = s.document.features().last().unwrap().id;
    let solid = &s.bodies[0].solid;
    let round = solid
        .faces
        .iter()
        .find(|(_, f)| matches!(f.surface, planora_kernel::Surface::Cylinder { .. }))
        .unwrap()
        .0;
    rig.settle();
    (rig, id, round)
}

fn radius(rig: &mut Rig, id: FeatureId) -> f64 {
    match &rig.st().document.feature(id).unwrap().kind {
        FeatureKind::Verrunden {
            art: BlendArt::Rundung { radius },
            ..
        } => *radius,
        k => panic!("{k:?}"),
    }
}

// ---- Flächen --------------------------------------------------------------------------------

/// Quader ohne Skizze: Es gibt nichts Vorhandenes zu ändern, also ein neuer Versatz.
#[test]
fn face_opens_offset() {
    let (mut rig, _) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    let f = form(&mut rig);
    assert_eq!((f.pick_count(), f.value(D)), (1, 0.0));
    assert_eq!(f.offset_type(), Some(OffsetType::Automatic));
    let seen = rig.settle();
    let tops: Vec<f32> = ["Flächen", "Versatztyp", "Abstand"]
        .iter()
        .map(|t| label_of(&seen, t).top())
        .collect();
    assert!(tops.windows(2).all(|w| w[0] < w[1]), "{tops:?}");
    form(&mut rig).set_text(D, "5");
    rig.press(Key::Enter);
    let last = rig.st().document.features().last().unwrap().kind.clone();
    assert!(matches!(last, FeatureKind::OffsetFaces(s) if s.distance == 5.0));
}

/// Fusion: Q auf die Oberseite zeigt den Abstand der Extrusion und ändert ihn.
#[test]
fn end_face_changes_the_extrusion() {
    let (mut rig, id) = extruded(20.0);
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    // Der Pfeil sitzt auf der Fläche, gemessen ab der Skizze.
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!((g.origin.z).abs() < 1e-9 && (g.dir - DVec3::Z).length() < 1e-9);
    assert_eq!(g.side1, 20.0);
    drag_grip(&mut rig, &[27.0]);
    assert_eq!(form(&mut rig).value(D), 27.0);
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert!((mesh_top(pv.marks()) - 27.0).abs() < 1e-6);
    assert_eq!(height(&mut rig, id), 20.0, "die Vorschau ändert nichts");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    assert_eq!(height(&mut rig, id), 27.0);
    assert_eq!(rig.st().document.features().len(), 2, "kein neuer Schritt");
    assert_eq!(rig.tab().history().undo_len(), steps + 1);
    run_action(&mut rig, Action::Undo);
    assert_eq!(height(&mut rig, id), 20.0);
}

/// Andere Flächen der Extrusion haben keinen Wert, der sie bewegt.
#[test]
fn side_and_start_faces_get_a_new_offset() {
    for n in [DVec3::X, -DVec3::Z] {
        let (mut rig, _) = extruded(20.0);
        let side = face(rig.st(), 0, n);
        select(&mut rig, 0, side);
        rig.press(Key::Q);
        assert_eq!(form(&mut rig).value(D), 0.0, "{n:?}");
        // „Vorhandenes Element ändern“ sagt, dass es keines gibt.
        form(&mut rig).set_offset_type(OffsetType::Existing);
        form(&mut rig).set_text(D, "3");
        rig.press(Key::Enter);
        assert!(rig.tab().dialog.is_some());
        assert_eq!(rig.st().document.features().len(), 2);
    }
}

/// Nach unten extrudiert ist die Unterseite das Ende.
#[test]
fn negative_extrusion_ends_below() {
    let (mut rig, id) = extruded(-20.0);
    let bottom = face(rig.st(), 0, -DVec3::Z);
    select(&mut rig, 0, bottom);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), -20.0);
    drag_grip(&mut rig, &[-12.0]);
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), -12.0);
}

#[test]
fn new_offset_adds_a_step() {
    let (mut rig, id) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    rig.choose("Fläche versetzen", "Automatisch", "Neuer Versatz");
    assert_eq!(form(&mut rig).value(D), 0.0, "Fusion: beginnt bei 0");
    form(&mut rig).set_text(D, "5");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 20.0);
    assert_eq!(rig.st().document.features().len(), 3);
    assert!((bounds(rig.st(), 0).1.z - 25.0).abs() < 1e-9);
    // Die versetzte Fläche steht nicht mehr am Ende der Extrusion: wieder ein neuer Versatz.
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 0.0);
}

/// Fusion: Q auf eine Rundung zeigt ihren Radius; OK ändert ihn ohne neuen Schritt.
#[test]
fn fillet_face_edits_fillet() {
    let (mut rig, id, round) = rounded();
    let count = rig.st().document.features().len();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    let seen = rig.settle();
    assert!(
        has(&seen, "Radius") && !has(&seen, "Abstand"),
        "{}",
        all(&seen)
    );
    assert_eq!(form(&mut rig).value(FieldKey::Radius), 5.0);
    form(&mut rig).set_text(FieldKey::Radius, "3");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert_eq!(radius(&mut rig, id), 3.0);
    assert_eq!(rig.st().document.features().len(), count);
}

/// Geht der Wert nicht, bleibt das Modell, wie es war, und die Meldung steht im Fenster.
#[test]
fn impossible_radius_changes_nothing() {
    let (mut rig, id, round) = rounded();
    select(&mut rig, 0, round);
    rig.press(Key::Q);
    form(&mut rig).set_text(FieldKey::Radius, "500");
    wait_ready(&mut rig);
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_some());
    assert_eq!(radius(&mut rig, id), 5.0);
    assert_eq!(
        rig.st().document.feature(id).unwrap().status,
        FeatureStatus::Ok
    );
}

/// Die Formel der Extrusion steht im Feld und bleibt ohne Änderung erhalten.
#[test]
fn formula_of_the_extrusion_is_kept() {
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let kind = s.document.feature(id).unwrap().kind.clone();
    let formulas = [(FieldKey::Hoehe, "4 * 5".to_string())]
        .into_iter()
        .collect();
    s.document
        .update_with_formulas(id, |k| *k = kind, formulas)
        .unwrap();
    s.refresh();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "4 * 6");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 24.0);
    let f = rig.st().document.feature(id).unwrap();
    let text = f.formulas().get(&FieldKey::Hoehe).map(String::as_str);
    assert_eq!(text, Some("4 * 6"));
}

/// Flächen, die nicht alle aus demselben Wert stammen, versetzt „Automatisch“ neu.
#[test]
fn several_faces_get_a_new_offset() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    let side = face(rig.st(), 0, DVec3::X);
    rig.pick(0, side);
    assert_eq!(form(&mut rig).value(D), 0.0);
}

// ---- Kanten, Skizzen, nichts ----------------------------------------------------------------

fn first_edge(rig: &mut Rig) -> Pick {
    let edge = rig.st().bodies[0].solid.edges.iter().next().unwrap().0;
    Pick::Edge(EdgeRef { body: 0, edge })
}

#[test]
fn edge_opens_fillet() {
    let (mut rig, _) = box_rig();
    let edge = first_edge(&mut rig);
    rig.st().set_selection(Some(edge));
    rig.press(Key::Q);
    assert!(rig.tab().blend_dialog.is_some() && rig.tab().dialog.is_none());
}

#[test]
fn profile_opens_extrude() {
    let (mut rig, id) = extruded(20.0);
    let sketch = match rig.st().document.feature(id).unwrap().kind {
        FeatureKind::Extrude { sketch, .. } => sketch,
        _ => unreachable!(),
    };
    rig.st().selected_feature = Some(sketch);
    rig.press(Key::Q);
    let d = rig.tab().dialog.as_ref();
    assert!(
        matches!(
            d,
            Some(CreateDialog::Extrude(_) | CreateDialog::ExtrudeSketch { .. })
        ),
        "{d:?}"
    );
}

fn asks(rig: &mut Rig) -> bool {
    matches!(rig.tab().dialog, Some(CreateDialog::PressPull))
}

/// Ohne Auswahl fragt das Fenster „Drücken/Ziehen“; die erste Wahl entscheidet.
#[test]
fn empty_asks_and_first_pick_decides() {
    let (mut rig, _) = box_rig();
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    let seen = rig.settle();
    assert!(has(&seen, "Drücken/Ziehen"), "{}", all(&seen));
    let top = face(rig.st(), 0, DVec3::Z);
    rig.pick(0, top);
    assert_eq!(form(&mut rig).pick_count(), 1);

    let (mut rig, _) = box_rig();
    rig.press(Key::Q);
    let edge = first_edge(&mut rig);
    let pick = rig.st().plane_pick.as_mut().expect("Wahlmodus");
    pick.clicked = Some(planora_app::plane_dialog::PlaneClick::View(edge));
    rig.settle();
    assert!(rig.tab().blend_dialog.is_some() && rig.tab().dialog.is_none());
}

#[test]
fn mixed_asks_and_keeps_selection() {
    let (mut rig, _) = box_rig();
    let top = face(rig.st(), 0, DVec3::Z);
    let edge = first_edge(&mut rig);
    let both = vec![Pick::Face(FaceRef { body: 0, face: top }), edge];
    both.iter().for_each(|p| rig.st().selection.add(*p));
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    rig.press(Key::Q);
    assert!(asks(&mut rig));
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert_eq!(rig.st().selection.items(), both);
}

#[test]
fn cancel_leaves_nothing() {
    let (mut rig, id) = extruded(20.0);
    let before = rig.st().document.snapshot();
    let steps = rig.tab().history().undo_len();
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "30");
    wait_ready(&mut rig);
    rig.press(Key::Escape);
    assert_clean(&mut rig, &before, steps);
    assert_eq!(height(&mut rig, id), 20.0);
}

/// Ausgeschnittene Tasche: Ihr Boden zeigt gegen die Extrusion, der Pfeil trotzdem mit ihr.
#[test]
fn pocket_floor_changes_its_depth() {
    let (mut rig, _) = extruded(20.0);
    let s = rig.st();
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::splat(10.0), DVec2::splat(20.0))
        .unwrap();
    s.close_sketch();
    let options = ExtrudeOptions {
        op: planora_feature::BodyOp::Cut,
        participants: planora_feature::Participants::Auto,
        ..ExtrudeOptions::default()
    };
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 5.0,
        taper: 0.0,
        options: Some(Box::new(options)),
    };
    let cut = s.document.add_feature("Tasche", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    let solid = &s.bodies[0].solid;
    let floor = solid
        .faces
        .iter()
        .find(|(_, f)| {
            let tag = f.tag.as_ref();
            tag.is_some_and(|t| t.origin == cut.0 && t.role == "Deckel")
        })
        .unwrap()
        .0;
    select(&mut rig, 0, floor);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 5.0);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!(g.origin.z.abs() < 1e-9 && (g.dir - DVec3::Z).length() < 1e-9);
    form(&mut rig).set_text(D, "8");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, cut), 8.0);
}

/// Liegt der Schritt weiter zurück, zeigt die Vorschau den heutigen Körper samt dem, was danach
/// kam, und die Zeitleiste bleibt am Ende.
#[test]
fn later_steps_stay_in_the_preview() {
    let (mut rig, id) = extruded(20.0);
    let side = face(rig.st(), 0, DVec3::X);
    select(&mut rig, 0, side);
    run_action(&mut rig, Action::OffsetFace);
    form(&mut rig).set_text(D, "10");
    rig.press(Key::Enter);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 20.0);
    form(&mut rig).set_text(D, "25");
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    let used = pv
        .marks()
        .iter()
        .flat_map(|m| m.indices.iter().map(|i| m.positions[*i as usize].x));
    let wide = used.fold(0.0, f64::max);
    assert!((wide - 50.0).abs() < 1e-3, "{wide}");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 25.0);
    let doc = &rig.st().document;
    assert_eq!((doc.features().len(), doc.marker()), (3, 3));
    let (_, max) = bounds(rig.st(), 0);
    assert!((max - DVec3::new(50.0, 30.0, 25.0)).length() < 1e-9);
}

/// „Letzten Befehl wiederholen“ merkt sich Drücken/Ziehen, auch ohne neuen Schritt.
#[test]
fn repeat_last() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "25");
    rig.press(Key::Enter);
    assert!(rig.tab().dialog.is_none());
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    commands::run_action(rig.app.ws_mut(), Action::RepeatLast);
    rig.settle();
    assert_eq!(form(&mut rig).value(D), 25.0);
}

#[test]
fn q_is_default_and_active() {
    let (rig, _) = box_rig();
    assert_eq!(availability(rig.app.ws(), Action::PressPull), Ok(()));
    let keys = planora_app::keymap::shortcut_hint(&rig.app.ws().keymap, Action::PressPull);
    assert_eq!(keys, "Q");
    // Ohne Körper und Skizze gibt es nichts zu ziehen.
    assert!(availability(&ws(), Action::PressPull).is_err());
}

#[test]
fn grey_in_old_version() {
    let (mut rig, _) = box_rig();
    rig.tab().read_only = true;
    let why = availability(rig.app.ws(), Action::PressPull).unwrap_err();
    assert_eq!(why, "In einer alten Version lässt sich nichts ändern.");
}

/// Die Menüfassung fragt nicht nach dem Versatztyp und ändert nie ein vorhandenes Element.
#[test]
fn menu_command_always_offsets() {
    let (mut rig, _) = extruded(20.0);
    let top = face(rig.st(), 0, DVec3::Z);
    select(&mut rig, 0, top);
    run_action(&mut rig, Action::OffsetFace);
    assert_eq!(form(&mut rig).offset_type(), None);
    assert_eq!(form(&mut rig).value(D), 0.0);
}

/// Rechteck auf XY, `height` hoch als eigener Körper.
fn block(s: &mut planora_app::state::AppState, a: DVec2, b: DVec2, height: f64) -> FeatureId {
    let sk = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch.add_rectangle(a, b).unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    let id = s.document.add_feature("Werkzeug", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    id
}

/// Die Tasche entstand über „Abziehen“ eines eigenen Körpers: Der Pfeil zeigt trotzdem in die
/// Richtung, in der der Abstand wächst.
#[test]
fn subtracted_tool_keeps_the_arrow_direction() {
    let (mut rig, base) = extruded(20.0);
    let s = rig.st();
    let tool = block(s, DVec2::splat(10.0), DVec2::splat(20.0), 5.0);
    let body = |feature| BodyRef { feature, index: 0 };
    let kind = FeatureKind::Boolean {
        op: planora_kernel::boolean::BoolOp::Difference,
        target: body(base),
        tool: body(tool),
    };
    s.document.add_feature("Abziehen", kind).unwrap();
    s.refresh();
    let faces = &s.bodies[0].solid.faces;
    let floor = faces.iter().find(|(_, f)| {
        let tag = f.tag.as_ref();
        tag.is_some_and(|t| t.origin == tool.0 && t.role == "Deckel")
    });
    let floor = floor.unwrap().0;
    select(&mut rig, 0, floor);
    rig.press(Key::Q);
    assert_eq!(form(&mut rig).value(D), 5.0);
    let g = rig.st().extrude_grip.expect("Pfeil").spec;
    assert!(g.origin.z.abs() < 1e-9 && (g.dir - DVec3::Z).length() < 1e-9);
}

/// Ein ausgeblendeter Körper, der sich mit ändert, bleibt in der Vorschau weg.
#[test]
fn preview_leaves_hidden_bodies_out() {
    let (mut rig, _) = extruded(20.0);
    let s = rig.st();
    let top = face(s, 0, DVec3::Z);
    let at = FaceRef { body: 0, face: top };
    let r = planora_feature::FaceRef::from_face(&s.bodies[0].solid, top, &s.kernel.tolerance);
    let on_top = SketchPlane::OnFace(r.unwrap());
    let sk = s.add_sketch(on_top).unwrap();
    s.open_sketch(sk).unwrap();
    let (_, sketch) = s.session_sketch_mut().unwrap();
    sketch
        .add_rectangle(DVec2::splat(1.0), DVec2::splat(5.0))
        .unwrap();
    s.close_sketch();
    let kind = FeatureKind::Extrude {
        sketch: sk,
        profiles: ProfileSel::Index(0),
        height: 50.0,
        taper: 0.0,
        options: Some(Box::new(ExtrudeOptions::default())),
    };
    s.document.add_feature("Aufsatz", kind).unwrap();
    s.refresh();
    s.selected_feature = None;
    s.set_selection(None);
    s.selected_body = Some(1);
    s.toggle_selected_visibility();
    s.selected_body = None;
    assert!(!s.body_ref_shown(s.bodies[1].source));
    s.set_selection(Some(Pick::Face(at)));
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "25");
    wait_ready(&mut rig);
    rig.settle();
    let pv = rig.st().extrude_preview.as_ref().unwrap();
    assert_eq!(pv.error(), None);
    assert!((mesh_top(pv.marks()) - 25.0).abs() < 1e-6);
    assert!(mesh_top(pv.result()) < 25.1, "{}", mesh_top(pv.result()));
}

/// Geht ein späterer Schritt durch die Änderung kaputt, sagt das die Statuszeile.
#[test]
fn broken_later_step_is_reported() {
    let (mut rig, id) = extruded(20.0);
    let s = rig.st();
    let solid = &s.bodies[0].solid;
    let edge = solid
        .edges
        .iter()
        .find(|(_, e)| {
            let z = |v| solid.vertices.get(v).unwrap().point.z;
            z(e.start) == 20.0 && z(e.end) == 20.0
        })
        .unwrap()
        .0;
    s.add_blend(0, &[edge], BlendArt::Rundung { radius: 5.0 }, false)
        .unwrap();
    s.selected_body = None;
    s.selected_feature = None;
    let top = face(s, 0, DVec3::Z);
    select(&mut rig, 0, top);
    rig.press(Key::Q);
    form(&mut rig).set_text(D, "3");
    rig.press(Key::Enter);
    assert_eq!(height(&mut rig, id), 3.0);
    let said = rig.st().message.clone().unwrap_or_default();
    assert!(said.contains("späterer Schritt"), "{said}");
}
