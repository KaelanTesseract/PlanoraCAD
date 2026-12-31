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

/// Der echte Ablauf bis zum Bild nach dem Klick: Die Wahl der Liste bleibt, die Ansicht nimmt den
/// Klick nicht noch einmal. Einmal Bild für Bild, einmal Drücken und Loslassen in einem Bild (so
/// kommt ein schneller Klick bei langsamem Zeichnen an), beides auch aus einer Vorauswahl.
#[test]
fn the_view_does_not_take_the_click_on_a_row_again() {
    for (one_frame, before) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut rig, p) = rig();
        if before {
            rig.click(p);
            rig.settle();
            assert_eq!(rig.st().selection.len(), 1);
        }
        let seen = hold(&mut rig, p, 1.1);
        let menu = rig.st().hold_menu.clone().expect("offen");
        let behind = Pick::Face(menu.depth[1].face);
        let at = rows(&seen)[1].center();
        if one_frame {
            let (down, up) = (button(at, true), button(at, false));
            rig.frame(vec![Event::PointerMoved(at), down, up]);
        } else {
            rig.click(at);
        }
        for _ in 0..4 {
            rig.settle();
            let what = format!("ein Bild: {one_frame}, Vorauswahl: {before}");
            assert_eq!(rig.st().selection.items(), [behind], "{what}");
        }
        assert!(rig.st().hold_menu.is_none());
    }
}

/// Über der zweiten Zeile zeigt die Ansicht den Umriss der hinteren Fläche über dem Modell; der
/// Körper verdeckt sie sonst, und beide Zeilen heißen „Fläche“ (wie in Fusion).
#[test]
fn the_face_behind_is_outlined_over_the_model() {
    let (mut rig, p) = rig();
    let seen = hold(&mut rig, p, 1.1);
    let (lo, hi) = bounds(rig.st(), 0);
    let size = glam::Vec2::new(SIZE.x, SIZE.y);
    let camera = *rig.st().camera();
    let at = |x: f64, y: f64, z: f64| {
        let q = camera.project(glam::Vec3::new(x as f32, y as f32, z as f32), size);
        let q = q.unwrap();
        pos2(q.x, q.y)
    };
    let menu = rig.st().hold_menu.clone().expect("offen");
    let behind = menu.depth[1].face.face;
    let ring: Vec<Pos2> = {
        let solid = &rig.st().bodies[0].solid;
        let all = solid.vertices.iter().map(|(_, v)| v.point);
        let n = planora_kernel::blend::topo::outward_normal(&solid.faces[behind], menu.depth[1].at);
        let far = |q: &DVec3| (*q - menu.depth[1].at).dot(n).abs() < 1e-3;
        all.filter(far).map(|q| at(q.x, q.y, q.z)).collect()
    };
    assert_eq!(ring.len(), 4, "{lo} {hi}");
    let drawn = |rig: &mut Rig| {
        let mut points = Vec::new();
        rig.shapes()
            .iter()
            .for_each(|s| line_points(s, &mut points));
        let near = |q: &Pos2| points.iter().any(|p: &Pos2| p.distance(*q) < 0.5);
        ring.iter().filter(|q| near(q)).count()
    };
    rig.frame(vec![Event::PointerMoved(rows(&seen)[1].center())]);
    rig.frame(vec![]);
    assert_eq!(drawn(&mut rig), 4);
    rig.press(Key::Escape);
    assert_eq!(drawn(&mut rig), 0, "nach dem Schließen weg");
}

fn line_points(shape: &egui::epaint::Shape, out: &mut Vec<Pos2>) {
    match shape {
        egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| line_points(s, out)),
        egui::epaint::Shape::LineSegment { points, .. } => out.extend(points),
        egui::epaint::Shape::Path(p) => out.extend(&p.points),
        _ => {}
    }
}

/// Dasselbe im Reiter „Übergeordnete Objekte“, und ein schneller Klick neben die Liste wählt
/// nichts (Drücken und Loslassen je in einem Bild).
#[test]
fn a_quick_click_on_the_parent_or_beside_counts_once() {
    let (mut rig, p) = rig();
    let quick = |rig: &mut Rig, at: Pos2| {
        let (down, up) = (button(at, true), button(at, false));
        rig.frame(vec![Event::PointerMoved(at), down, up]);
        rig.settle()
    };
    let seen = hold(&mut rig, p, 1.1);
    let seen = quick(&mut rig, label_of(&seen, "Übergeordnete Objekte").center());
    let tab = label_of(&seen, "Übergeordnete Objekte");
    let name = rig.st().bodies[0].name.clone();
    let row = seen.iter().filter(|s| s.text == name);
    let row = row.map(|s| s.rect).find(|r| {
        r.top() > tab.bottom() && r.top() < tab.bottom() + 40.0 && r.left() < tab.right()
    });
    quick(&mut rig, row.expect("Zeile des Körpers").center());
    assert_eq!(rig.st().selection.items(), [Pick::Body(0)]);
    assert!(rig.st().hold_menu.is_none());
    rig.st().set_selection(None);
    hold(&mut rig, p, 1.1);
    quick(&mut rig, p - egui::vec2(20.0, 10.0));
    assert!(rig.st().hold_menu.is_none());
    assert!(rig.st().selection.is_empty());
}

/// Alle Blickrichtungen, auch mit der hinteren Fläche unten statt gegenüber: Die zweite Zeile wählt
/// die zweite Fläche, und nur sie leuchtet als gewählt.
#[test]
fn the_second_row_takes_the_face_behind_from_every_side() {
    let size = glam::Vec2::new(SIZE.x, SIZE.y);
    for (yaw, pitch) in [(-0.785, 0.615), (-0.6, 0.3), (0.0, 0.0), (0.7, 0.5)] {
        let (mut rig, _) = box_rig();
        let center = glam::Vec3::new(20.0, 15.0, 10.0);
        let mut camera = OrbitCamera::from_yaw_pitch(center, 200.0, yaw, pitch);
        camera.set_viewport(SIZE.x, SIZE.y);
        *rig.st().camera_mut() = camera;
        rig.settle();
        let p = camera.project(glam::Vec3::new(20.0, 0.0, 10.0), size);
        let p = p.map(|p| pos2(p.x, p.y)).unwrap();
        let seen = hold(&mut rig, p, 1.1);
        let menu = rig.st().hold_menu.clone().expect("offen");
        let at = rows(&seen)[1].center();
        let (down, up) = (button(at, true), button(at, false));
        rig.frame(vec![Event::PointerMoved(at), down, up]);
        rig.settle();
        let behind = menu.depth[1].face;
        assert_eq!(rig.st().selection.items(), [Pick::Face(behind)]);
        let s = rig.st();
        let chosen = s.palette().face_selected;
        let lit = s.scene.face_vertices.iter().filter(|v| v.color == chosen);
        let n = planora_kernel::blend::topo::outward_normal(
            &s.bodies[0].solid.faces[behind.face],
            menu.depth[1].at,
        );
        let off = |v: [f32; 3]| {
            let q = DVec3::new(v[0].into(), v[1].into(), v[2].into());
            (q - menu.depth[1].at).dot(n).abs()
        };
        let lit: Vec<f64> = lit.map(|v| off(v.position)).collect();
        assert!(!lit.is_empty() && lit.iter().all(|d| *d < 0.01), "{lit:?}");
    }
}

/// Nach der Wahl liegt unter dem ruhenden Zeiger wieder eine vordere Fläche. Sie leuchtet erst auf,
/// wenn er sich bewegt; sonst sähe es aus, als wäre sie gewählt (Handtest dev.10).
#[test]
fn the_front_face_stays_dark_until_the_pointer_moves() {
    let (mut rig, p) = rig();
    let seen = hold(&mut rig, p, 1.1);
    let behind = Pick::Face(rig.st().hold_menu.clone().expect("offen").depth[1].face);
    let at = rows(&seen)[1].center();
    rig.click(at);
    rig.settle();
    assert_eq!(rig.st().hover, None);
    rig.frame(vec![Event::PointerMoved(at + egui::vec2(3.0, 0.0))]);
    rig.settle();
    let front = rig.st().hover.expect("eine sichtbare Fläche");
    assert_ne!(front, behind);
    // Ein neuer Klick ohne Bewegung zählt sofort.
    let seen = hold(&mut rig, p, 1.1);
    let at = rows(&seen)[1].center();
    rig.click(at);
    rig.settle();
    rig.frame(vec![button(at, true)]);
    rig.frame(vec![button(at, false)]);
    rig.settle();
    let picks = rig.st().selection.items();
    assert!(picks.len() == 1 && picks != [behind], "{picks:?}");
}

/// Öffnet sich über der Liste eine Skizze, ist die Liste weg und nimmt kein Esc mehr.
#[test]
fn an_opened_sketch_drops_the_list() {
    let (mut rig, p) = rig();
    hold(&mut rig, p, 1.1);
    let s = rig.st();
    assert!(s.hold_menu.is_some());
    let plane = planora_feature::SketchPlane::Standard(planora_feature::StandardPlane::XY);
    let id = s.add_sketch(plane).unwrap();
    s.open_sketch(id).unwrap();
    rig.settle();
    assert!(rig.st().hold_menu.is_none());
}
