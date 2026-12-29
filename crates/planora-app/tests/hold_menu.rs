//! Klicken und Halten in der Ansicht (4831): Fenster mit den Reitern „Tiefe“ und „Übergeordnete
//! Objekte“, in der normalen Auswahl und im Auswahlfeld eines Fensters.

mod common;

use common::window_rig::*;
use egui::{Event, Key, Pos2, Rect, pos2};
use planora_app::hold_menu::HoldTab;
use planora_app::keymap::Action;
use planora_math::DVec3;
use planora_render::{OrbitCamera, Pick};

/// Quader mit Blick von schräg oben, links im Bild (die Fenster öffnen in der Mitte); dazu der
/// Bildpunkt auf der Deckfläche.
fn rig() -> (Rig, Pos2) {
    let (mut rig, _) = box_rig();
    let size = glam::Vec2::new(SIZE.x, SIZE.y);
    let top = glam::Vec3::new(20.0, 15.0, 20.0);
    let camera = |shift: f32| {
        let side = glam::Vec3::new(0.9_f32.sin(), 0.9_f32.cos(), 0.0);
        let mut c = OrbitCamera::from_yaw_pitch(top + side * shift, 200.0, -0.9, 0.9);
        c.set_viewport(SIZE.x, SIZE.y);
        c
    };
    let place = |shift: f32| camera(shift).project(top, size).unwrap();
    let shift = [50.0, -50.0].into_iter().find(|s| place(*s).x < 700.0);
    let shift = shift.expect("links im Bild");
    *rig.st().camera_mut() = camera(shift);
    rig.settle();
    let p = place(shift);
    (rig, pos2(p.x, p.y))
}

/// Drückt die linke Taste bei `p`, hält sie `seconds` lang und lässt sie los.
fn hold(rig: &mut Rig, p: Pos2, seconds: f64) -> Vec<Seen> {
    rig.frame(vec![Event::PointerMoved(p)]);
    rig.frame(vec![button(p, true)]);
    rig.time += seconds;
    rig.frame(vec![]);
    rig.frame(vec![button(p, false)]);
    rig.settle()
}

fn rows(seen: &[Seen]) -> Vec<Rect> {
    let faces = seen.iter().filter(|s| s.text == "Fläche");
    faces.map(|s| s.rect).collect()
}

#[test]
fn holding_lists_the_faces_from_front_to_back() {
    let (mut rig, p) = rig();
    let top = face(rig.st(), 0, DVec3::Z);
    let seen = hold(&mut rig, p, 1.1);
    assert!(
        has(&seen, "Tiefe") && has(&seen, "Übergeordnete Objekte"),
        "{}",
        all(&seen)
    );
    let menu = rig.st().hold_menu.clone().expect("offen");
    assert_eq!(menu.depth.len(), 2, "vorn und dahinter");
    assert_eq!(menu.depth[0].face.face, top);
    assert!((menu.depth[0].at.z - 20.0).abs() < 1e-3);
    assert_ne!(menu.depth[1].face.face, top);
    assert!(rig.st().selection.is_empty(), "noch nichts gewählt");
    // Die zweite Zeile hebt die hintere Fläche hervor und wählt sie.
    let rows = rows(&seen);
    assert_eq!(rows.len(), 2);
    let behind = Pick::Face(menu.depth[1].face);
    rig.frame(vec![Event::PointerMoved(rows[1].center())]);
    rig.frame(vec![]);
    assert_eq!(rig.st().hover, Some(behind));
    rig.click(rows[1].center());
    assert_eq!(rig.st().selection.items(), [behind]);
    assert!(rig.st().hold_menu.is_none());
}

#[test]
fn the_parent_is_the_body() {
    let (mut rig, p) = rig();
    let seen = hold(&mut rig, p, 1.1);
    rig.click(label_of(&seen, "Übergeordnete Objekte").center());
    let menu = rig.st().hold_menu.clone().expect("offen");
    assert_eq!(menu.picks(HoldTab::Parents), [Pick::Body(0)]);
    assert_eq!(menu.tab, HoldTab::Parents);
}

#[test]
fn a_short_click_or_a_drag_opens_nothing() {
    let (mut rig, p) = rig();
    hold(&mut rig, p, 0.2);
    assert!(rig.st().hold_menu.is_none());
    rig.frame(vec![button(p, true)]);
    let far = p + egui::vec2(60.0, 0.0);
    rig.frame(vec![Event::PointerMoved(far)]);
    rig.time += 1.5;
    rig.frame(vec![]);
    assert!(rig.st().hold_menu.is_none(), "das ist eine Ziehauswahl");
    rig.frame(vec![button(far, false)]);
}

#[test]
fn escape_and_a_click_beside_close_it() {
    let (mut rig, p) = rig();
    hold(&mut rig, p, 1.1);
    rig.press(Key::Escape);
    assert!(rig.st().hold_menu.is_none());
    assert!(rig.st().selection.is_empty());
    hold(&mut rig, p, 1.1);
    assert!(rig.st().hold_menu.is_some());
    rig.click(p - egui::vec2(120.0, 60.0));
    assert!(rig.st().hold_menu.is_none());
    assert!(rig.st().selection.is_empty());
}

/// Auch im Auswahlfeld eines Fensters; Esc schließt nur die Liste, nicht das Fenster.
#[test]
fn it_fills_the_field_of_an_open_window() {
    for action in [Action::Shell, Action::ExtrudeSketch] {
        let (mut rig, _) = rig();
        let top = face(rig.st(), 0, DVec3::Z);
        let pick = planora_render::FaceRef { body: 0, face: top };
        rig.st().set_selection(Some(Pick::Face(pick)));
        run_action(&mut rig, action);
        assert!(rig.tab().dialog.is_some(), "{action:?}");
        // Neben dem Pfeil in der Mitte der Fläche.
        let size = glam::Vec2::new(SIZE.x, SIZE.y);
        let corner = glam::Vec3::new(6.0, 6.0, 20.0);
        let p = rig.st().camera().project(corner, size).unwrap();
        hold(&mut rig, pos2(p.x, p.y), 1.1);
        assert!(rig.st().hold_menu.is_some(), "{action:?}");
        rig.press(Key::Escape);
        assert!(rig.st().hold_menu.is_none());
        assert!(rig.tab().dialog.is_some(), "{action:?}");
    }
    let (mut rig, p) = rig();
    run_action(&mut rig, Action::Shell);
    let seen = hold(&mut rig, p, 1.1);
    assert_eq!(marked(&mut rig), 0);
    rig.click(rows(&seen)[1].center());
    assert_eq!(marked(&mut rig), 1);
    assert!(rig.st().selection.is_empty());
}
