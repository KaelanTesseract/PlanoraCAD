//! Material im Dokument und Rückgängig (Material 10b, Aufgabe 3): Zuweisen, Standardmaterial
//! ändern und Bearbeiten sind je genau ein Schritt mit eigenem Namen; das Standardmaterial eines
//! neuen Dokuments (Anfangszustand) ist keiner.

mod common;

use planora_app::state::*;
use planora_app::workspace::*;
use planora_material::builtin;
use planora_math::DVec3;
use planora_project::config::Config;
use planora_project::library::Library;

fn ws() -> Workspace {
    let root = common::temp_root("planora-material-undo");
    Workspace::new(Some(Library::open(&root).unwrap()), Config::default())
}

fn st(w: &mut Workspace) -> &mut AppState {
    &mut w.active_tab_mut().state
}

#[test]
fn material_steps_undo_and_redo_one_by_one() {
    let mut w = ws();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    w.observe_history(false);
    let key = st(&mut w).document.parts_rows()[0].keys[0];
    let pla = builtin("pla").unwrap().clone();
    let steps = w.active_tab().history().undo_len();

    st(&mut w).document.assign_material(&[key], &pla);
    w.observe_history(false);
    st(&mut w)
        .document
        .set_default_material(builtin("abs").unwrap());
    w.observe_history(false);
    assert_eq!(w.active_tab().history().undo_len(), steps + 2);
    assert_eq!(
        w.active_tab_mut().undo_label().as_deref(),
        Some("Standardmaterial ändern")
    );

    w.active_tab_mut().undo().unwrap();
    // Zurück: kein Standardmaterial (ab Werk keines, Spec §6).
    assert_eq!(st(&mut w).document.default_material(), None);
    assert_eq!(st(&mut w).document.body_material(key).unwrap().id, "pla");
    assert_eq!(
        w.active_tab_mut().undo_label().as_deref(),
        Some("Material zuweisen")
    );
    w.active_tab_mut().undo().unwrap();
    assert_eq!(st(&mut w).document.body_material(key), None);
    assert!(st(&mut w).document.materials().is_default());
    w.active_tab_mut().redo().unwrap();
    w.active_tab_mut().redo().unwrap();
    assert_eq!(st(&mut w).document.body_material(key).unwrap().id, "pla");
    assert_eq!(st(&mut w).document.default_material().unwrap().id, "abs");
}

/// Das Standardmaterial eines neuen Dokuments (Anfangszustand) zählt nicht als Änderung: Der
/// Aufrufer setzt es auf dem `AppState`, bevor daraus der Tab mit seinem Anfangsbild entsteht.
#[test]
fn initial_default_is_no_edit() {
    let mut state = AppState::new();
    let edits = state.document.edit_count();
    state
        .document
        .init_default_material(builtin("pla").unwrap());
    assert_eq!(state.document.edit_count(), edits);
    assert_eq!(state.snapshot().materials.default.as_deref(), Some("pla"));
    state.document.set_default_material(builtin("abs").unwrap());
    assert_eq!(state.document.edit_count(), edits + 1);
}
