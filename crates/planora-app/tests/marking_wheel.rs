//! Rad und Geste des Markierungsmenüs (reine Logik).

use egui::{pos2, vec2};
use planora_app::keymap::Action;
use planora_app::marking_menu::*;

const ALL_SLOTS: [Slot; 18] = [
    Slot::Repeat,
    Slot::PressPull,
    Slot::Redo,
    Slot::Hole,
    Slot::SketchMenu,
    Slot::MoveCopy,
    Slot::Undo,
    Slot::Delete,
    Slot::Ok,
    Slot::Cancel,
    Slot::FinishSketch,
    Slot::Rectangle,
    Slot::Spline,
    Slot::Project,
    Slot::Line,
    Slot::Offset,
    Slot::Dimension,
    Slot::Circle,
];

#[test]
fn eight_directions() {
    let cases = [
        (vec2(0.0, -30.0), Dir::N),
        (vec2(30.0, -30.0), Dir::NE),
        (vec2(30.0, 0.0), Dir::E),
        (vec2(30.0, 30.0), Dir::SE),
        (vec2(0.0, 30.0), Dir::S),
        (vec2(-30.0, 30.0), Dir::SW),
        (vec2(-30.0, 0.0), Dir::W),
        (vec2(-30.0, -30.0), Dir::NW),
    ];
    for (v, d) in cases {
        assert_eq!(dir_of(v), Some(d), "{v:?}");
    }
}

#[test]
fn direction_limits_at_22_5_degrees() {
    // 20° von N Richtung O ist noch N, 25° schon NO.
    let at = |deg: f32| {
        let r = deg.to_radians();
        vec2(40.0 * r.sin(), -40.0 * r.cos())
    };
    assert_eq!(dir_of(at(20.0)), Some(Dir::N));
    assert_eq!(dir_of(at(25.0)), Some(Dir::NE));
    assert_eq!(dir_of(at(-20.0)), Some(Dir::N));
    assert_eq!(dir_of(at(-25.0)), Some(Dir::NW));
}

#[test]
fn under_24px_is_click() {
    assert_eq!(dir_of(vec2(23.0, 0.0)), None);
    assert_eq!(dir_of(vec2(24.0, 0.0)), Some(Dir::E));
}

#[test]
fn main_wheel_layout() {
    let want = [
        Slot::Repeat,
        Slot::PressPull,
        Slot::Redo,
        Slot::Hole,
        Slot::SketchMenu,
        Slot::MoveCopy,
        Slot::Undo,
        Slot::Delete,
    ];
    for (d, s) in Dir::ALL.into_iter().zip(want) {
        assert_eq!(slot(Wheel::Main, d, false), s, "{d:?}");
    }
}

#[test]
fn running_swaps_ok_cancel() {
    assert_eq!(slot(Wheel::Main, Dir::E, true), Slot::Ok);
    assert_eq!(slot(Wheel::Main, Dir::W, true), Slot::Cancel);
    assert_eq!(slot(Wheel::Main, Dir::N, true), Slot::Repeat);
}

#[test]
fn sketch_wheel_layout() {
    let want = [
        Slot::FinishSketch,
        Slot::Rectangle,
        Slot::Spline,
        Slot::Project,
        Slot::Line,
        Slot::Offset,
        Slot::Dimension,
        Slot::Circle,
    ];
    for (d, s) in Dir::ALL.into_iter().zip(want) {
        assert_eq!(slot(Wheel::Sketch, d, false), s, "{d:?}");
    }
}

#[test]
fn every_slot_has_an_action() {
    // SketchMenu ist kein Befehl.
    for s in ALL_SLOTS {
        for in_sketch in [false, true] {
            let a = slot_action(s, in_sketch);
            match s {
                Slot::SketchMenu => assert_eq!(a, None, "{s:?}"),
                _ => assert!(a.is_some(), "{s:?} in_sketch={in_sketch}"),
            }
        }
    }
}

#[test]
fn finish_sketch_slot_has_its_action() {
    for in_sketch in [false, true] {
        assert_eq!(
            slot_action(Slot::FinishSketch, in_sketch),
            Some(Action::FinishSketch)
        );
    }
}

#[test]
fn sketch_versions_in_sketch() {
    assert_eq!(slot_action(Slot::MoveCopy, false), Some(Action::MoveCopy));
    assert_eq!(
        slot_action(Slot::MoveCopy, true),
        Some(Action::SketchMoveCopy)
    );
    assert_eq!(slot_action(Slot::Repeat, false), Some(Action::RepeatLast));
    assert_eq!(
        slot_action(Slot::Repeat, true),
        Some(Action::SketchRepeatLast)
    );
    assert_eq!(slot_action(Slot::Ok, true), Some(Action::MarkingOk));
    assert_eq!(
        slot_action(Slot::Cancel, false),
        Some(Action::MarkingCancel)
    );
}

#[test]
fn straight_down_is_line() {
    let mut g = Gesture::new(pos2(0.0, 0.0), 0.0);
    g.update(pos2(0.0, 40.0), 0.1);
    assert_eq!(g.wheel(), Wheel::Sketch);
    g.update(pos2(0.0, 80.0), 0.2);
    assert_eq!(
        g.release(pos2(0.0, 80.0), 0.3),
        GestureEnd::Chose(Wheel::Sketch, Dir::S)
    );
    assert_eq!(slot(Wheel::Sketch, Dir::S, false), Slot::Line);
}

#[test]
fn down_then_left_is_offset() {
    let mut g = Gesture::new(pos2(0.0, 0.0), 0.0);
    g.update(pos2(0.0, 40.0), 0.1);
    // Von (0,40) nach (-40,40) ist genau W; Offset liegt SW.
    g.update(pos2(-40.0, 80.0), 0.2);
    assert_eq!(
        g.release(pos2(-40.0, 80.0), 0.3),
        GestureEnd::Chose(Wheel::Sketch, Dir::SW)
    );
    assert_eq!(slot(Wheel::Sketch, Dir::SW, false), Slot::Offset);
}

#[test]
fn down_then_left_is_dimension() {
    let mut g = Gesture::new(pos2(0.0, 0.0), 0.0);
    g.update(pos2(0.0, 40.0), 0.1);
    assert_eq!(
        g.release(pos2(-40.0, 40.0), 0.3),
        GestureEnd::Chose(Wheel::Sketch, Dir::W)
    );
}

#[test]
fn down_then_back_up_is_finish_sketch() {
    let mut g = Gesture::new(pos2(0.0, 0.0), 0.0);
    g.update(pos2(0.0, 40.0), 0.1);
    let end = g.release(pos2(0.0, 0.0), 0.3);
    assert_eq!(end, GestureEnd::Chose(Wheel::Sketch, Dir::N));
    assert_eq!(slot(Wheel::Sketch, Dir::N, false), Slot::FinishSketch);
}

#[test]
fn sketch_wheel_without_move_is_nothing() {
    let mut g = Gesture::new(pos2(0.0, 0.0), 0.0);
    g.update(pos2(0.0, 40.0), 0.1);
    assert_eq!(g.release(pos2(5.0, 45.0), 0.3), GestureEnd::Nothing);
}

#[test]
fn main_wheel_choice_on_release() {
    let mut g = Gesture::new(pos2(100.0, 100.0), 0.0);
    assert_eq!(
        g.release(pos2(70.0, 70.0), 0.4),
        GestureEnd::Chose(Wheel::Main, Dir::NW)
    );
}

#[test]
fn wheel_hidden_before_250ms() {
    let g = Gesture::new(pos2(0.0, 0.0), 10.0);
    assert!(!g.wheel_visible(10.0));
    assert!(!g.wheel_visible(10.24));
    assert!(g.wheel_visible(10.25));
}

#[test]
fn quick_right_click_is_click() {
    let mut g = Gesture::new(pos2(50.0, 50.0), 1.0);
    assert_eq!(g.release(pos2(52.0, 51.0), 1.05), GestureEnd::Click);
}
