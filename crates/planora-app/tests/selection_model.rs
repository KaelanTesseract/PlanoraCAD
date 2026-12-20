//! Auswahlmodell (TP 8 Task 1).
use planora_app::selection::{SelectMode, Selection};
use planora_render::Pick;

fn a() -> Pick {
    Pick::Body(0)
}
fn b() -> Pick {
    Pick::Body(1)
}
fn c() -> Pick {
    Pick::Body(2)
}

#[test]
fn add_keeps_order_without_duplicates() {
    let mut s = Selection::new();
    s.add(a());
    s.add(b());
    s.add(a());
    assert_eq!(s.items(), &[a(), b()]);
    assert_eq!(s.primary(), Some(b()));
}

#[test]
fn toggle_removes_present_item() {
    let mut s = Selection::new();
    s.add(a());
    s.add(b());
    s.toggle(a());
    assert_eq!(s.items(), &[b()]);
    s.toggle(a());
    assert_eq!(s.items(), &[b(), a()]);
}

#[test]
fn shift_add_never_removes() {
    let mut s = Selection::new();
    s.apply(&[a()], SelectMode::Add);
    s.apply(&[a()], SelectMode::Add);
    assert_eq!(s.items(), &[a()]);
}

#[test]
fn ctrl_toggle_on_window_result() {
    let mut s = Selection::new();
    s.add(a());
    s.add(b());
    s.apply(&[b(), c()], SelectMode::Toggle);
    assert_eq!(s.items(), &[a(), c()]);
}

#[test]
fn replace_with_empty_clears() {
    let mut s = Selection::new();
    s.add(a());
    s.apply(&[], SelectMode::Replace);
    assert!(s.items().is_empty());
    assert_eq!(s.primary(), None);
}

#[test]
fn from_modifiers_ctrl_wins_over_shift() {
    assert_eq!(SelectMode::from_modifiers(true, true), SelectMode::Toggle);
    assert_eq!(SelectMode::from_modifiers(false, true), SelectMode::Add);
    assert_eq!(
        SelectMode::from_modifiers(false, false),
        SelectMode::Replace
    );
}
