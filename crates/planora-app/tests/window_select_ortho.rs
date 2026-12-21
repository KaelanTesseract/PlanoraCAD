//! TP 8 Etappe 2 Task 8: Auswahl bei Parallelprojektion. Die Fälle aus `window_select.rs`
//! (gemeinsam in `window_common`) laufen hier parallel; dazu ein Körper hinter dem virtuellen
//! Auge, der parallel zu sehen ist und darum wählbar sein muss.

use glam::Vec3;
use planora_app::select_filter::{Priority, SelectFilter, SelectTool};
use planora_app::window_select::Region;
use planora_render::{Pick, Projection};

mod window_common;
use window_common::*;

const O: Projection = Projection::Orthographic;

#[test]
fn ortho_window_encloses_body() {
    window_left_to_right_takes_enclosed_body_only(O);
}

#[test]
fn ortho_crossing_selects_partial() {
    crossing_takes_touched_bodies(O);
}

#[test]
fn ortho_occluded_face_not_selected() {
    hidden_faces_need_select_through(O);
    face_priority_window_gives_faces_not_body(O);
    handtest_partly_hidden_face_in_window_is_selected(O);
}

#[test]
fn ortho_window_takes_only_visible_box_edges() {
    handtest_window_takes_only_visible_box_edges(O);
}

#[test]
fn ortho_narrow_band_of_curved_face_is_visible() {
    narrow_band_of_curved_face_is_visible(O);
}

#[test]
fn ortho_lasso_and_paint_select() {
    lasso_same_rules_as_rect(O);
    paint_collects_faces_under_path(O);
}

#[test]
fn ortho_click_selects_front_face() {
    click_selects_front_face(O);
}

#[test]
fn ortho_sketch_curves_and_planes_by_window() {
    sketch_curves_and_planes_by_window(O);
}

#[test]
fn ortho_nan_camera_returns_empty() {
    nan_camera_returns_empty(O);
}

/// Körper 0 liegt bei `target + back()·1.5·distance`, also hinter dem virtuellen Auge. Parallel
/// ist er zu sehen: Fenster, Klick und Flächenwahl finden ihn wie vor dem Auge, und er verdeckt
/// seine abgewandten Flächen.
#[test]
fn ortho_body_behind_virtual_eye_selectable() {
    let mut s = scene(O);
    let centre = Vec3::splat(10.0);
    {
        let cam = s.camera_mut();
        cam.target = centre - cam.back() * (1.5 * cam.distance);
    }
    let cam = *s.camera();
    let depth = (centre - cam.eye()).dot(cam.view_dir());
    assert!(depth < -0.4 * cam.distance, "hinter dem Auge: {depth}");

    // Fenster von links nach rechts um Körper 0: umschlossen.
    let (lo, hi) = screen_box(&s, 0);
    let window = Region::Rect {
        a: lo - glam::Vec2::splat(10.0),
        b: hi + glam::Vec2::splat(10.0),
    };
    assert_eq!(
        find(&s, &window, &SelectFilter::default()),
        vec![Pick::Body(0)]
    );
    // Flächen: die drei zugewandten, keine verdeckte.
    let faces = find(&s, &window, &priority(Priority::Face));
    assert_eq!(faces.len(), 3, "{faces:?}");
    for hidden in [
        face_at(&s, 0, 1, 20.0),
        face_at(&s, 0, 2, 0.0),
        face_at(&s, 0, 0, 0.0),
    ] {
        assert!(!faces.contains(&hidden), "verdeckt {hidden:?}: {faces:?}");
    }

    // Klick auf die Mitte der Vorderseite (y = 0) und des Deckels.
    let mut tools = s.tools.clone();
    tools.select_tool(SelectTool::Window);
    tools.set_priority(Some(Priority::Face));
    s.set_tools(tools);
    for (p, axis, v) in [
        (Vec3::new(10.0, 0.0, 10.0), 1, 0.0),
        (Vec3::new(10.0, 10.0, 20.0), 2, 20.0),
    ] {
        let at = s.camera().project(p, VIEW).unwrap();
        assert_eq!(
            s.select_pick_at(at, VIEW),
            Some(face_at(&s, 0, axis, v)),
            "Klick {p}"
        );
    }
}
