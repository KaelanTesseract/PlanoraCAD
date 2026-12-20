//! TP 8 Task 2: `AppState` hält eine Auswahlliste (`Selection`) statt eines einzelnen Treffers,
//! getrennter Körperliste und getrennter Grundebenenwahl (Spec §5.1, §5.7).

mod common;

use planora_app::selection::SelectMode;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::StandardPlane;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;
use planora_render::{FaceRef, Pick};

fn ws(prefix: &str) -> Workspace {
    let root = common::temp_root(prefix);
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

/// Zwei getrennte Quader, je ein Rückgängig-Schritt.
fn two_boxes(w: &mut Workspace) {
    let tab = w.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let x = tab.state.bodies[1].bounds.0.x;
    tab.state
        .move_body(1, DVec3::new(25.0 - x, 0.0, 0.0))
        .unwrap();
    tab.observe_history(false);
}

/// Irgendeine Fläche des Körpers `b`.
fn face_of(s: &AppState, b: usize) -> Pick {
    let (face, _) = s.bodies[b].solid.faces.iter().next().expect("Fläche");
    Pick::Face(FaceRef { body: b, face })
}

#[test]
fn ctrl_click_faces_of_two_bodies_gives_both_bodies() {
    let mut w = ws("planora-sel-two");
    two_boxes(&mut w);
    let s = st(&mut w);
    let f0 = face_of(s, 0);
    let f1 = face_of(s, 1);
    s.apply_selection(&[f0], SelectMode::Replace);
    s.apply_selection(&[f1], SelectMode::Toggle);
    assert_eq!(s.body_selection(), vec![0, 1]);
    assert_eq!(s.selection.items(), &[f0, f1]);
    assert_eq!(s.primary_pick(), Some(f1));
    assert_eq!(s.selected_body, Some(1), "Körper des Hauptelements");
}

#[test]
fn undo_drops_picks_of_vanished_bodies() {
    let mut w = ws("planora-sel-undo");
    let tab = w.active_tab_mut();
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    tab.state.create_box(DVec3::splat(10.0)).unwrap();
    tab.observe_history(false);
    let s = st(&mut w);
    assert_eq!(s.bodies.len(), 2);
    let f1 = face_of(s, 1);
    s.apply_selection(&[Pick::Body(1), f1], SelectMode::Replace);
    assert_eq!(s.body_selection(), vec![1]);
    w.active_tab_mut().undo().unwrap();
    let s = st(&mut w);
    assert_eq!(s.bodies.len(), 1);
    assert!(s.selection.is_empty(), "Auswahl leer: {:?}", s.selection);
    assert!(s.body_selection().iter().all(|&b| b < s.bodies.len()));
}

#[test]
fn origin_plane_and_body_are_one_list() {
    let mut w = ws("planora-sel-origin");
    two_boxes(&mut w);
    let s = st(&mut w);
    s.select_origin_plane(StandardPlane::XY);
    assert_eq!(s.selected_origin_plane(), Some(StandardPlane::XY));
    assert_eq!(s.selection.items(), &[Pick::OriginPlane(StandardPlane::XY)]);
    // Umschalt+Klick auf einen Körper fügt hinzu.
    s.apply_selection(&[Pick::Body(0)], SelectMode::Add);
    assert_eq!(
        s.selection.items(),
        &[Pick::OriginPlane(StandardPlane::XY), Pick::Body(0)]
    );
    assert_eq!(s.selected_body, Some(0));
    assert_eq!(s.body_selection(), vec![0]);
    // Der Körper ist jetzt das Hauptelement; die Grundebene allein ist nicht mehr „die Wahl“.
    assert_eq!(s.selected_origin_plane(), None);
}

#[test]
fn plain_set_selection_replaces_all() {
    let mut w = ws("planora-sel-replace");
    two_boxes(&mut w);
    let s = st(&mut w);
    let f0 = face_of(s, 0);
    let f1 = face_of(s, 1);
    s.apply_selection(
        &[Pick::OriginPlane(StandardPlane::YZ), Pick::Body(0), f1],
        SelectMode::Replace,
    );
    assert_eq!(s.selection.len(), 3);
    s.set_selection(Some(f0));
    assert_eq!(s.selection.items(), &[f0]);
    assert_eq!(s.body_selection(), vec![0]);
    assert_eq!(s.selected_body, Some(0));
    s.set_selection(None);
    assert!(s.selection.is_empty());
}

#[test]
fn canvas_selection_is_in_the_list() {
    let mut s = AppState::new();
    // `select_canvas` prüft die Art des Features nicht; geprüft wird nur, dass die Wahl in der
    // Liste steht und das Feature wählt.
    let id = s.create_box(DVec3::splat(10.0)).unwrap();
    s.select_canvas(id);
    assert_eq!(s.selection.items(), &[Pick::Canvas(id)]);
    assert_eq!(s.selected_feature, Some(id));
    assert_eq!(s.selected_body, None);
}

#[test]
fn faces_of_two_bodies_do_not_mark_whole_bodies() {
    let mut w = ws("planora-sel-marks");
    two_boxes(&mut w);
    let s = st(&mut w);
    let f0 = face_of(s, 0);
    let f1 = face_of(s, 1);
    s.apply_selection(&[f0], SelectMode::Replace);
    s.apply_selection(&[f1], SelectMode::Toggle);
    assert_eq!(s.body_selection(), vec![0, 1]);
    let (highlight, marked) = s.scene_marks();
    assert!(marked.is_empty(), "keine Ganzkörper-Markierung: {marked:?}");
    assert!(highlight.is_selected(&f0) && highlight.is_selected(&f1));
    // Zwei ganz gewählte Körper färben dagegen alle ihre Flächen (Z-10b-3).
    s.set_selection(None);
    s.toggle_body_selected(0, None);
    assert_eq!(s.body_selection(), vec![1, 0]);
    let (_, marked) = s.scene_marks();
    assert!(!marked.is_empty(), "ganze Körper markiert");
}
