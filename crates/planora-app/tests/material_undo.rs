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

/// Spec 15: „Aus Bibliothek aktualisieren“ holt die Werte des eigenen Materials aus
/// `config.json` zurück in die Kopie im Entwurf: ein Schritt „Material bearbeiten“, Rückgängig
/// stellt die Kopie wieder her. Ohne Eintrag in der Bibliothek gibt es den Menüeintrag nicht.
#[test]
fn refresh_from_library_is_one_undo_step() {
    use planora_app::material_dialog::library_source;
    use planora_project::config::CustomMaterial;
    let mut w = ws();
    w.config.materials.custom.push(CustomMaterial {
        id: "user-harz".into(),
        name: "Mein Harz".into(),
        density: 1100.0,
        color: [0x9a, 0xa3, 0xad],
        gloss: planora_material::Gloss::Satin,
    });
    let lib = w.config.materials.custom_material("user-harz").unwrap();
    st(&mut w).create_box(DVec3::splat(10.0)).unwrap();
    w.observe_history(false);
    let key = st(&mut w).document.parts_rows()[0].keys[0];
    st(&mut w).document.assign_material(&[key], &lib);
    w.observe_history(false);
    st(&mut w)
        .document
        .edit_design_material("user-harz", "Mein Harz".into(), 1500.0);
    w.observe_history(false);
    let edited = st(&mut w).document.body_material(key).unwrap();
    assert_eq!(edited.density, 1500.0);
    let steps = w.active_tab().history().undo_len();

    let src = library_source(&edited, &w.config.materials).expect("Bibliothekseintrag");
    assert!(st(&mut w).document.refresh_design_material(&src));
    w.observe_history(false);
    assert_eq!(st(&mut w).document.body_material(key).unwrap(), lib);
    assert_eq!(
        w.active_tab().history().undo_len(),
        steps + 1,
        "ein Schritt"
    );
    assert_eq!(
        w.active_tab_mut().undo_label(),
        Some(planora_i18n::t("undo-material-edit"))
    );
    w.active_tab_mut().undo().unwrap();
    assert_eq!(st(&mut w).document.body_material(key).unwrap(), edited);

    // Eingebautes Material: Eintrag vorhanden; gelöschtes eigenes Material: keiner.
    assert!(library_source(builtin("pla").unwrap(), &w.config.materials).is_some());
    w.config.materials.custom.clear();
    assert_eq!(library_source(&edited, &w.config.materials), None);
}

/// P1-35: Beim Laden umbenannte eigene Materialien meldet der Start einmal in der Statuszeile.
#[test]
fn renamed_custom_materials_are_reported_at_start() {
    let root = common::temp_root("planora-material-umbenannt");
    let mut cfg = Config::default();
    cfg.materials.renamed = vec![("PLA rot".into(), "PLA rot (2)".into())];
    let w = Workspace::new(Some(Library::open(&root).unwrap()), cfg);
    assert_eq!(
        w.active_tab().state.info,
        Some(planora_i18n::tr!(
            "material-config-renamed",
            old = "PLA rot",
            new = "PLA rot (2)"
        ))
    );
    assert!(w.config.materials.renamed.is_empty(), "nur einmal");
}

/// Drei Würfel 10 nebeneinander (x = 0, 25, 50), nichts gewählt.
fn three_cubes(w: &mut Workspace) {
    for i in 0..3 {
        let s = st(w);
        s.create_box(DVec3::splat(10.0)).unwrap();
        let x = s.bodies[i].bounds.0.x;
        s.move_body(i, DVec3::new(25.0 * i as f64 - x, 0.0, 0.0))
            .unwrap();
        w.observe_history(false);
    }
    st(w).select_single_body(None);
}

/// Ruling P1-35: Wählt ein Befehl seinen Ergebniskörper direkt, endet die Strg-Liste, auch
/// wenn derselbe Index wieder gewählt ist (offene-punkte.md:3755).
#[test]
fn direct_body_assignment_ends_the_ctrl_list() {
    let mut w = ws();
    three_cubes(&mut w);
    let s = st(&mut w);
    // Strg-Wahl A, B (Anker B = Körper 0), dann eine Boolesche Operation auf Körper 0.
    s.toggle_body_selected(1, None);
    s.toggle_body_selected(0, None);
    assert_eq!(s.body_selection(), vec![1, 0]);
    s.add_boolean(0, 2, planora_kernel::BoolOp::Union).unwrap();
    assert_eq!(s.selected_body, Some(0));
    assert_eq!(s.body_selection(), vec![0], "nur das Ergebnis");
    // Derselbe Index wie der Anker: Die Liste lebt nicht wieder auf.
    s.set_body_selection(vec![1, 0]);
    s.select_single_body(Some(0));
    assert_eq!(s.body_selection(), vec![0]);
    assert!(
        !s.selection
            .items()
            .iter()
            .any(|p| matches!(p, planora_render::Pick::Body(_))),
        "keine Körperliste mehr"
    );
}

/// Bestätigt eine offene Lösch-Rückfrage (falls eine nötig war).
fn confirm_delete(w: &mut Workspace) {
    let s = st(w);
    if let Some(plan) = s.pending_delete.clone() {
        planora_app::browser::apply_delete(s, &plan).unwrap();
    }
    w.observe_history(false);
}

/// P1-10: Entf mit zwei per Strg gewählten Körpern löscht beide in einem Schritt.
#[test]
fn delete_removes_all_ctrl_selected_bodies_in_one_undo_step() {
    let mut w = ws();
    three_cubes(&mut w);
    let s = st(&mut w);
    s.toggle_body_selected(0, None);
    s.toggle_body_selected(2, None);
    assert_eq!(s.body_selection(), vec![0, 2]);
    let steps = w.active_tab().history().undo_len();
    planora_app::commands::run_action(&mut w, planora_app::keymap::Action::DeleteSelection);
    confirm_delete(&mut w);
    assert_eq!(st(&mut w).bodies.len(), 1, "ein Körper bleibt");
    assert_eq!(st(&mut w).bodies[0].bounds.0.x, 25.0, "der nicht gewählte");
    assert_eq!(
        w.active_tab().history().undo_len(),
        steps + 1,
        "ein Schritt"
    );
    w.active_tab_mut().undo().unwrap();
    assert_eq!(st(&mut w).bodies.len(), 3);
}

/// P1-10 (Review Focus 5): Netzkörper, im Browser per Strg gewählter ausgeblendeter Körper und
/// Würfel gehen zusammen weg; ein Rückgängig bringt alle drei zurück.
#[test]
fn delete_multi_selection_with_mesh_and_hidden_bodies() {
    let mut w = ws();
    let s = st(&mut w);
    s.create_box(DVec3::splat(10.0)).unwrap();
    w.observe_history(false);
    let mesh = planora_exchange::ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    };
    st(&mut w)
        .import_mesh("Netz", std::sync::Arc::new(mesh), 10.0)
        .unwrap();
    w.observe_history(false);
    st(&mut w).create_box(DVec3::splat(5.0)).unwrap();
    w.observe_history(false);
    // Indizes nach Art und Größe (die Reihenfolge der Körperliste ist hier nicht Gegenstand).
    let s = st(&mut w);
    assert_eq!(s.bodies.len(), 3);
    let size = |s: &AppState, i: usize| s.bodies[i].bounds.1.x - s.bodies[i].bounds.0.x;
    let mesh = (0..3).find(|&i| s.is_mesh(i)).unwrap();
    let small = (0..3).find(|&i| !s.is_mesh(i) && size(s, i) < 6.0).unwrap();
    let cube = (0..3).find(|&i| i != mesh && i != small).unwrap();
    s.set_body_hidden(small, true);
    w.observe_history(false);
    let s = st(&mut w);
    assert!(s.is_body_hidden(small));
    s.select_single_body(None);
    s.toggle_body_selected(mesh, None);
    s.toggle_body_selected(small, None);
    s.toggle_body_selected(cube, None);
    assert_eq!(s.body_selection(), vec![mesh, small, cube]);
    let steps = w.active_tab().history().undo_len();
    planora_app::commands::run_action(&mut w, planora_app::keymap::Action::DeleteSelection);
    confirm_delete(&mut w);
    assert!(st(&mut w).bodies.is_empty(), "alle drei weg");
    assert_eq!(
        w.active_tab().history().undo_len(),
        steps + 1,
        "ein Schritt"
    );
    w.active_tab_mut().undo().unwrap();
    assert_eq!(st(&mut w).bodies.len(), 3, "alle drei zurück");
}
