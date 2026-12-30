//! Rückgängig bei offener Skizze (Handtest dev.10, Teil 3): Umbenennen und andere Änderungen am
//! Dokument, die die Skizze offen lassen, sind eigene Schritte in der Reihenfolge, in der sie
//! geschahen. „Entfernen“ und „Umbenennen“ teilen sich nie einen Schritt.

mod common;

use planora_app::sketch_state::Tool;
use planora_app::state::*;
use planora_app::workspace::*;
use planora_feature::{FeatureId, SketchPlane, StandardPlane};
use planora_math::{DVec2, DVec3};
use planora_project::config::Config;
use planora_project::library::Library;

fn ws() -> Workspace {
    let root = common::temp_root("planora-sketch-doc-undo");
    let mut w = Workspace::new(Some(Library::open(&root).unwrap()), Config::default());
    st(&mut w).create_box(DVec3::splat(20.0)).unwrap();
    w.observe_history(false);
    w
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

fn observe(w: &mut Workspace) {
    w.observe_history(false);
}

fn undo(w: &mut Workspace) {
    w.active_tab_mut().undo().unwrap();
    observe(w);
}

fn redo(w: &mut Workspace) {
    w.active_tab_mut().redo().unwrap();
    observe(w);
}

fn new_sketch(w: &mut Workspace) -> FeatureId {
    let id = st(w)
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    observe(w);
    id
}

fn line(w: &mut Workspace, y: f64) {
    let (se, sk) = st(w).session_sketch_mut().unwrap();
    se.set_tool(sk, Tool::Line);
    se.click(sk, DVec2::new(30.0, y), 0.5, false).unwrap();
    se.click(sk, DVec2::new(60.0, y), 0.5, false).unwrap();
    se.cancel(sk);
    observe(w);
}

fn curves(w: &Workspace) -> usize {
    let s = &w.active_tab().state;
    s.session_sketch().expect("Skizze offen").curves().count()
}

fn body_name(w: &Workspace) -> String {
    w.active_tab().state.bodies[0].name.clone()
}

/// Linie, Umbenennen, Linie: dreimal Rückgängig und Wiederholen in genau dieser Reihenfolge.
fn order_of(w: &mut Workspace, sketch: FeatureId) {
    st(w).open_sketch(sketch).unwrap();
    observe(w);
    let old = body_name(w);
    line(w, 30.0);
    st(w).rename_body(0, "Platte").unwrap();
    observe(w);
    line(w, 40.0);
    assert_eq!((curves(w), body_name(w)), (2, "Platte".into()));

    undo(w);
    assert_eq!((curves(w), body_name(w)), (1, "Platte".into()));
    undo(w);
    assert_eq!((curves(w), body_name(w)), (1, old.clone()), "nur der Name");
    undo(w);
    assert_eq!((curves(w), body_name(w)), (0, old.clone()));
    assert!(w.active_tab_mut().undo().is_err(), "nichts mehr");

    redo(w);
    assert_eq!((curves(w), body_name(w)), (1, old));
    redo(w);
    assert_eq!((curves(w), body_name(w)), (1, "Platte".into()));
    redo(w);
    assert_eq!((curves(w), body_name(w)), (2, "Platte".into()));
    assert!(w.active_tab_mut().redo().is_err(), "nichts mehr");
}

#[test]
fn a_rename_during_a_new_sketch_is_a_step_of_its_own() {
    let mut w = ws();
    let sk = new_sketch(&mut w);
    order_of(&mut w, sk);
}

/// Bearbeiten einer Skizze, nach der noch Schritte kommen (Markersprung): Das Umbenennen
/// verschmolz mit der Änderung der Skizze.
#[test]
fn a_rename_during_an_edit_with_a_marker_jump_is_a_step_of_its_own() {
    let mut w = ws();
    let sk = new_sketch(&mut w);
    st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    st(&mut w).begin_edit_marker(sk).unwrap();
    order_of(&mut w, sk);

    // Fertigstellen: genau ein Schritt mehr, und er nimmt den Namen nicht mit.
    st(&mut w).try_close_sketch().unwrap();
    observe(&mut w);
    assert_eq!(body_name(&w), "Platte");
    assert_eq!(st(&mut w).bodies.len(), 2, "alle Schritte wieder da");
    undo(&mut w);
    assert_eq!(body_name(&w), "Platte", "Name bleibt");
    undo(&mut w);
    assert_ne!(body_name(&w), "Platte");
    assert_eq!(st(&mut w).bodies.len(), 2);
}

/// Abbrechen ohne Änderung an der Skizze behält den neuen Namen.
#[test]
fn a_rename_survives_an_untouched_edit() {
    let mut w = ws();
    let sk = new_sketch(&mut w);
    st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    observe(&mut w);
    let steps = w.active_tab().history().undo_len();
    st(&mut w).begin_edit_marker(sk).unwrap();
    st(&mut w).open_sketch(sk).unwrap();
    observe(&mut w);
    assert_eq!(
        w.active_tab().history().undo_len(),
        steps,
        "Öffnen ist kein Schritt"
    );
    st(&mut w).rename_body(0, "Platte").unwrap();
    observe(&mut w);
    st(&mut w).try_close_sketch().unwrap();
    observe(&mut w);
    assert_eq!(body_name(&w), "Platte");
    assert_eq!(w.active_tab().history().undo_len(), steps + 1);
}

/// Der Name der offenen Skizze selbst: ein Schritt am Dokument, keiner in der Skizze.
#[test]
fn renaming_the_open_sketch_is_one_step_and_survives_sketch_undo() {
    let mut w = ws();
    let sk = new_sketch(&mut w);
    st(&mut w).open_sketch(sk).unwrap();
    observe(&mut w);
    line(&mut w, 30.0);
    st(&mut w).rename_feature(sk, "Umriss").unwrap();
    observe(&mut w);
    line(&mut w, 40.0);
    let names = |w: &Workspace| {
        let s = &w.active_tab().state;
        (
            s.document.object_name(sk).to_string(),
            s.session_sketch().unwrap().name.clone(),
        )
    };
    let both = |n: &str| (n.to_string(), n.to_string());
    undo(&mut w);
    assert_eq!((curves(&w), names(&w)), (1, both("Umriss")));
    undo(&mut w);
    assert_eq!((curves(&w), names(&w)), (1, both("Skizze 1")));
    undo(&mut w);
    assert_eq!((curves(&w), names(&w)), (0, both("Skizze 1")));
    redo(&mut w);
    redo(&mut w);
    redo(&mut w);
    assert_eq!((curves(&w), names(&w)), (2, both("Umriss")));
}

/// Nach Rückgängig beginnt eine neue Handlung einen neuen Ast: Was zurückgenommen war, kommt
/// nicht mehr wieder.
#[test]
fn a_new_action_after_undo_drops_the_undone_ones() {
    let mut w = ws();
    let sk = new_sketch(&mut w);
    st(&mut w).open_sketch(sk).unwrap();
    observe(&mut w);
    line(&mut w, 30.0);
    undo(&mut w);
    st(&mut w).rename_body(0, "Platte").unwrap();
    observe(&mut w);
    assert!(w.active_tab_mut().redo().is_err(), "die Linie ist fort");
    undo(&mut w);
    assert_ne!(body_name(&w), "Platte");
    line(&mut w, 40.0);
    assert!(w.active_tab_mut().redo().is_err(), "der Name ist fort");
}

/// Umbenennen und Entfernen im selben Zug (die Maustaste ist dazwischen nie ein Bild lang oben)
/// bleiben zwei Schritte, auch bei offener Skizze; das Fertigstellen ist der dritte.
#[test]
fn rename_and_remove_never_share_a_step() {
    let mut w = ws();
    let sk = new_sketch(&mut w);
    st(&mut w).open_sketch(sk).unwrap();
    observe(&mut w);
    line(&mut w, 30.0);
    let old = body_name(&w);
    st(&mut w).rename_body(0, "Platte").unwrap();
    w.observe_history(true);
    st(&mut w).delete_body(0).unwrap();
    observe(&mut w);
    assert!(st(&mut w).bodies.is_empty());
    let sketch_curves = |w: &mut Workspace| match &st(w).document.feature(sk).unwrap().kind {
        planora_feature::FeatureKind::Sketch(s) => s.sketch.curves().count(),
        _ => unreachable!(),
    };
    undo(&mut w);
    assert_eq!(body_name(&w), "Platte", "nur das Entfernen");
    assert_eq!(sketch_curves(&mut w), 1, "die Skizze bleibt");
    undo(&mut w);
    assert_eq!(sketch_curves(&mut w), 0, "das Fertigstellen");
    assert_eq!(body_name(&w), "Platte");
    undo(&mut w);
    assert_eq!(body_name(&w), old, "das Umbenennen");
}
